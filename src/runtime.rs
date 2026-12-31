use crate::model::{Engine, Now, Sample, Settings, State, Status};
use chrono::Utc;
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    System::Diagnostics::Debug::MessageBeep,
    UI::WindowsAndMessaging::{
        FLASHW_TRAY, FLASHWINFO, FlashWindowEx, IsIconic, MB_ICONASTERISK, SW_RESTORE,
        ShowWindowAsync,
    },
};

const LIMIT: u64 = 256 * 1024;

fn load(path: &Path) -> Result<State, String> {
    if path
        .with_added_extension("pending")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        return Err("An interrupted save remains. Move clock.json.pending to a safe location before retrying. Keep a copy of both files before restoring either as clock.json.".into());
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(State::default()),
        Err(e) => return Err(e.to_string()),
    };
    let mut data = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err("Saved data exceeds 256 KiB.".into());
    }
    let state: State = serde_json::from_slice(&data)
        .map_err(|e| e.to_string().chars().take(400).collect::<String>())?;
    state.validate()?;
    Ok(state)
}

fn persist(path: &Path, state: &State) -> Result<(), String> {
    state.validate()?;
    let data = serde_json::to_vec(state).map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err("Saved data exceeds 256 KiB.".into());
    }
    crate::store::save(path, data).map_err(|e| e.to_string())
}

fn signal(hwnd: isize, settings: Settings) -> Result<(), String> {
    // Only use this app's window. No notification registration or system settings changes.
    unsafe {
        if hwnd != 0 {
            let window = hwnd as *mut _;
            if settings.restore && IsIconic(window) != 0 {
                ShowWindowAsync(window, SW_RESTORE);
            }
            if settings.flash {
                let info = FLASHWINFO {
                    cbSize: size_of::<FLASHWINFO>() as u32,
                    hwnd: window,
                    dwFlags: FLASHW_TRAY,
                    uCount: 5,
                    dwTimeout: 0,
                };
                FlashWindowEx(&info);
            }
        }
        if settings.sound && MessageBeep(MB_ICONASTERISK) == 0 {
            return Err("Windows couldn't play the alert sound. Check your sound scheme.".into());
        }
    }
    Ok(())
}

fn sample(origin: Instant) -> Sample {
    Sample {
        utc: Utc::now(),
        monotonic_ms: origin.elapsed().as_millis() as i64,
    }
}

pub struct Session {
    pub engine: Engine,
    pub dirty: bool,
    pub writing: bool,
    pub save_error: Option<String>,
    pub alert_error: Option<String>,
    pending: bool,
}

impl Session {
    fn step(&mut self, tick: Sample) -> (Now, bool) {
        let update = self.engine.advance(tick);
        self.dirty |= update.changed;
        self.pending |= update.notify;
        (update.now, update.changed)
    }
}

pub struct Runtime {
    origin: Instant,
    session: Arc<Mutex<Session>>,
    wake: mpsc::SyncSender<()>,
    closed: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Runtime {
    pub fn start(
        path: PathBuf,
        hwnd: isize,
        repaint: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let state = load(&path)?;
        let origin = Instant::now();
        let (engine, update) = Engine::start(state, sample(origin));
        let session = Arc::new(Mutex::new(Session {
            engine,
            dirty: update.changed,
            writing: false,
            save_error: None,
            alert_error: None,
            pending: false,
        }));
        let closed = Arc::new(AtomicBool::new(false));
        let stop = closed.clone();
        let data = session.clone();
        let (wake, events) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("Clock scheduler".into())
            .spawn(move || {
                // The native event loop may suspend rendering while minimized. This worker
                // advances the same state as the UI, and sleeps indefinitely when idle.
                loop {
                    // Drain any last edits when a front end closes its connection.
                    let closing = stop.load(Ordering::Acquire);
                    let (wait, notify, snapshot, changed) = {
                        let mut session = data.lock().unwrap();
                        let (now, changed) = session.step(sample(origin));
                        let wait = session.engine.state.next_delay(now);
                        let notify = if std::mem::take(&mut session.pending)
                            && session
                                .engine
                                .state
                                .alerts
                                .iter()
                                .any(|a| a.status == Status::Ringing)
                        {
                            Some(session.engine.state.settings)
                        } else {
                            None
                        };
                        let snapshot = if session.dirty && session.save_error.is_none() {
                            session.dirty = false;
                            session.writing = true;
                            Some(session.engine.state.clone())
                        } else {
                            None
                        };
                        (wait, notify, snapshot, changed)
                    };
                    if let Some(settings) = notify
                        && !stop.load(Ordering::Acquire)
                        && let Err(error) = signal(hwnd, settings)
                    {
                        data.lock().unwrap().alert_error = Some(error);
                    }
                    if changed || notify.is_some() {
                        repaint();
                    }
                    let saved = snapshot.is_some();
                    if let Some(snapshot) = snapshot {
                        let result = persist(&path, &snapshot);
                        {
                            let mut session = data.lock().unwrap();
                            session.writing = false;
                            if let Err(error) = result {
                                session.save_error = Some(error);
                                session.dirty = true;
                            }
                        }
                        repaint();
                    }
                    if closing {
                        break;
                    }
                    if saved {
                        continue;
                    }
                    match wait {
                        Some(ms) => {
                            if matches!(
                                events.recv_timeout(Duration::from_millis(ms)),
                                Err(mpsc::RecvTimeoutError::Disconnected)
                            ) {
                                break;
                            }
                        }
                        None => {
                            if events.recv().is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .map_err(|e| format!("Could not start the in-app scheduler: {e}"))?;
        Ok(Self {
            origin,
            session,
            wake,
            closed,
            thread: Some(worker),
        })
    }

    pub fn frame(&self) -> (MutexGuard<'_, Session>, Now) {
        let mut session = self.session.lock().unwrap();
        let (now, changed) = session.step(sample(self.origin));
        if changed {
            self.wake();
        }
        (session, now)
    }

    pub fn wake(&self) {
        let _ = self.wake.try_send(());
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        self.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
