//! Private line-oriented JSON connection to the WinUI window. The scheduler
//! outlives individual views and stops when the window closes its input pipe.
mod appearance;
use appearance::{Appearance, appearance};
use chrono::{Duration, Timelike};
use chrono_tz::{TZ_VARIANTS, Tz};
use clock::{
    format,
    model::{MAX_ZONES, Now, Phase, Settings, State, Status, Stopwatch},
    runtime::Runtime,
    store::{self, Set},
    zone::{Schedule, Zone},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, BufRead, Write},
    path::Path,
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    View {
        shift: i32,
    },
    Cities,
    AddCity {
        zone: Tz,
    },
    RemoveCity {
        zone: Tz,
    },
    Primary {
        zone: String,
    },
    Timer {
        id: Option<u32>,
        label: String,
        seconds: u32,
        start: bool,
    },
    ToggleTimer {
        id: u32,
    },
    ResetTimer {
        id: u32,
    },
    PreviewAlarm {
        zone: String,
        hour: u8,
        minute: u8,
        days: u8,
    },
    Alarm {
        id: Option<u32>,
        label: String,
        zone: String,
        hour: u8,
        minute: u8,
        days: u8,
        enabled: bool,
    },
    Enable {
        id: u32,
        enabled: bool,
    },
    Remove {
        id: u32,
    },
    Dismiss {
        id: u32,
    },
    Snooze {
        id: u32,
    },
    ToggleWatch,
    Lap,
    ResetWatch,
    Settings {
        settings: Settings,
    },
    Retry,
    Appearance {
        save: Option<Appearance>,
    },
    Worksets,
    SaveSet {
        name: String,
        pages: Vec<String>,
    },
    RemoveSet {
        name: String,
    },
    Guide,
}

fn zone_id(zone: Zone) -> &'static str {
    match zone {
        Zone::Local => "local",
        Zone::Named(tz) => tz.name(),
    }
}

fn parse_zone(id: &str) -> Result<Zone, String> {
    match id {
        "local" => Ok(Zone::Local),
        _ => id
            .parse()
            .map(Zone::Named)
            .map_err(|_| "Unknown time zone.".into()),
    }
}

fn edit(request: Request, state: &mut State, now: Now) -> Result<(), String> {
    match request {
        Request::AddCity { zone } => {
            if state.zones.contains(&zone) {
                return Err("That time zone is already saved.".into());
            }
            if state.zones.len() >= MAX_ZONES {
                return Err("Remove a city before adding another (32 maximum).".into());
            }
            state.zones.push(zone);
        }
        Request::RemoveCity { zone } => state.remove_zone(zone),
        Request::Primary { zone } => state.primary = parse_zone(&zone)?,
        Request::Timer {
            id,
            label,
            seconds,
            start,
        } => {
            state.save_timer(id, label.trim().to_owned(), seconds, start, now)?;
        }
        Request::ToggleTimer { id } => state.toggle_timer(id, now),
        Request::ResetTimer { id } => state.reset_timer(id),
        Request::Alarm {
            id,
            label,
            zone,
            hour,
            minute,
            days,
            enabled,
        } => {
            let schedule = Schedule {
                zone: parse_zone(&zone)?,
                hour,
                minute,
                days,
            };
            state.save_alarm(id, label.trim().to_owned(), schedule, enabled, now)?;
        }
        Request::Enable { id, enabled } => state.enable(id, enabled, now)?,
        Request::Remove { id } => state.remove(id),
        Request::Dismiss { id } => state.dismiss(id),
        Request::Snooze { id } => state.snooze(id, now),
        Request::ToggleWatch => state.stopwatch.toggle(now.ms),
        Request::Lap => state.stopwatch.lap(now.ms)?,
        Request::ResetWatch => state.stopwatch = Stopwatch::default(),
        Request::Settings { settings } => state.settings = settings,
        _ => return Err("Not an edit.".into()),
    }
    state.validate()
}

fn city(zone: Zone, now: Now, shift: i32, settings: Settings) -> Value {
    let utc = now.utc + Duration::hours(shift.into());
    let moment = zone.at(utc);
    json!({
        "id": zone_id(zone), "name": zone.city(), "offset": zone.offset(utc),
        "time": format::time(moment, settings), "day": moment.format("%A, %B %-d").to_string(),
        "second": moment.num_seconds_from_midnight(), "difference": zone.difference(Zone::Local, utc)
    })
}

fn local_date(utc: chrono::DateTime<chrono::Utc>, settings: Settings) -> String {
    let local = Zone::Local.at(utc);
    let time = format::time(
        local,
        Settings {
            seconds: false,
            ..settings
        },
    );
    format!("{} {time} local", local.format("%a, %b %-d"))
}

fn snapshot(state: &State, now: Now, shift: i32) -> Value {
    let settings = state.settings;
    let zones: Vec<_> = std::iter::once(Zone::Local)
        .chain(state.zones.iter().copied().map(Zone::Named))
        .map(|z| city(z, now, shift, settings))
        .collect();
    let timers: Vec<_> = state
        .timers
        .iter()
        .rev()
        .map(|t| {
            let remaining = t.remaining(now.ms);
            let detail = match t.phase {
                Phase::Running { deadline } => format!(
                    "Ends {}",
                    format::time(Zone::Local.at(now.wall_time(deadline)), settings)
                ),
                Phase::Ready => "Ready".into(),
                Phase::Paused { .. } => "Paused".into(),
                Phase::Finished => "Finished".into(),
            };
            json!({
                "id": t.id, "label": t.label, "seconds": t.seconds, "remaining": remaining,
                "time": format::countdown(remaining), "button": t.button(), "detail": detail
            })
        })
        .collect();
    let alarms: Vec<_> = state.alarms.iter().rev().map(|a| {
        let s = a.schedule;
        json!({
            "id": a.id, "label": a.label, "zone": zone_id(s.zone), "hour": s.hour,
            "minute": s.minute, "days": s.days, "time": format::alarm(s.hour,s.minute,settings.hour24),
            "repeat": s.days_label(), "next": a.next.map(|next| local_date(next, settings))
        })
    }).collect();
    let alerts: Vec<_> = state.alerts.iter().map(|a| {
        let (kind, label) = state.source(a.id).unwrap_or(("Alert", "Time is up"));
        let (status, at) = match a.status {
            Status::Ringing => ("Due", a.due),
            Status::Missed => ("Missed", a.due),
            Status::Snoozed { until } => ("Snoozed until", now.wall_time(until)),
        };
        json!({"id": a.id, "label": label, "kind": kind, "status": status, "when": local_date(at, settings)})
    }).collect();
    json!({
        "primary": city(state.primary, now, 0, settings), "zones": zones, "shift": shift,
        "timers": timers, "alarms": alarms, "alerts": alerts, "scheduled": state.scheduled(),
        "elapsed": state.stopwatch.elapsed(now.ms), "running": state.stopwatch.running(),
        "laps": state.stopwatch.laps, "settings": settings
    })
}

fn handle(runtime: &Runtime, worksets: &Path, request: Request) -> Result<Value, String> {
    match request {
        Request::Cities => Ok(json!(
            TZ_VARIANTS.iter().map(|tz| tz.name()).collect::<Vec<_>>()
        )),
        Request::Guide => Ok(json!(store::guide(include_str!(r"..\README.md")))),
        Request::Appearance { save } => {
            appearance(&worksets.with_file_name("window-appearance.json"), save)
                .map(|settings| json!(settings))
                .map_err(|error| error.to_string())
        }
        Request::Worksets | Request::SaveSet { .. } | Request::RemoveSet { .. } => {
            let old = store::load(worksets).map_err(|e| e.to_string())?;
            let mut next = old.clone();
            match request {
                Request::SaveSet { name, pages } => {
                    next.insert(
                        name.trim().to_owned(),
                        Set {
                            pages,
                            paths: vec![],
                        },
                    );
                }
                Request::RemoveSet { name } => {
                    next.remove(&name);
                }
                _ => {}
            }
            if next != old {
                store::write(worksets, &old, &next).map_err(|e| e.to_string())?;
            }
            Ok(json!(
                next.iter()
                    .map(|(name, set)| json!({"name": name, "pages": set.pages}))
                    .collect::<Vec<_>>()
            ))
        }
        Request::PreviewAlarm {
            zone,
            hour,
            minute,
            days,
        } => {
            let (session, now) = runtime.frame();
            let schedule = Schedule {
                zone: parse_zone(&zone)?,
                hour,
                minute,
                days,
            };
            let next = schedule.next(now.utc).ok_or("Enter a valid alarm time.")?;
            Ok(json!(local_date(next, session.engine.state.settings)))
        }
        Request::View { shift } => {
            let (mut session, now) = runtime.frame();
            let mut view = snapshot(&session.engine.state, now, shift.clamp(-24, 24));
            view["saving"] = json!(session.dirty || session.writing);
            view["save_error"] = json!(session.save_error);
            view["alert_error"] = json!(session.alert_error.take());
            Ok(view)
        }
        edit_request => {
            let (mut session, now) = runtime.frame();
            if matches!(edit_request, Request::Retry) {
                session.save_error = None;
            } else {
                let mut next = session.engine.state.clone();
                edit(edit_request, &mut next, now)?;
                session.engine.state = next;
            }
            session.dirty = true;
            runtime.wake();
            Ok(json!(true))
        }
    }
}

fn run() -> Result<(), String> {
    let hwnd = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .ok_or("Local app data is unavailable.")?
        .join("Rusty")
        .join("Clock.WinUI");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = File::create(dir.join("session.lock")).map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|_| "Rusty Clock Preview is already open.")?;
    let file = dir.join("clock.json");
    let first = !file.try_exists().map_err(|e| e.to_string())?;
    let runtime = Runtime::start(file, hwnd, || {})?;
    if first {
        let (mut session, _) = runtime.frame();
        session.engine.state.zones = vec![
            chrono_tz::America::New_York,
            chrono_tz::Europe::London,
            chrono_tz::Asia::Tokyo,
        ];
        session.dirty = true;
        runtime.wake();
    }
    let worksets = dir.join(store::DATA);
    let mut output = io::stdout().lock();
    writeln!(output, "{}", json!({ "data": true }))
        .and_then(|_| output.flush())
        .map_err(|e| e.to_string())?;
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let result = serde_json::from_str(&line)
            .map_err(|e| e.to_string())
            .and_then(|request| handle(&runtime, &worksets, request));
        let reply = match result {
            Ok(value) => json!({ "data": value }),
            Err(error) => json!({ "error": error }),
        };
        writeln!(output, "{reply}")
            .and_then(|_| output.flush())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        println!("{}", json!({ "error": error }));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now {
            utc: "2026-02-08T23:55:00Z".parse().unwrap(),
            ms: 100_000,
        }
    }

    #[test]
    fn preview_crosses_midnight_without_moving_the_live_dial_or_timer() {
        let mut state = State {
            primary: Zone::Named(chrono_tz::UTC),
            ..State::default()
        };
        let request =
            serde_json::from_str(r#"{"op":"timer","label":"Tea","seconds":90,"start":true}"#)
                .unwrap();
        edit(request, &mut state, now()).unwrap();
        let view = snapshot(&state, now(), 2);
        assert_eq!(view["primary"]["time"], "23:55:00");
        assert_eq!(view["zones"][1]["time"], "01:55:00");
        assert_eq!(view["timers"][0]["time"], "00:01:30");
    }

    #[test]
    fn zone_removal_keeps_the_alarm_and_resets_the_dial() {
        let mut state = State::default();
        for command in [
            r#"{"op":"primary","zone":"UTC"}"#,
            r#"{"op":"alarm","zone":"UTC","hour":0,"minute":5,"label":"Tea","days":0,"enabled":true}"#,
            r#"{"op":"remove_city","zone":"UTC"}"#,
        ] {
            edit(serde_json::from_str(command).unwrap(), &mut state, now()).unwrap();
        }
        assert_eq!(state.primary, Zone::Local);
        assert_eq!(
            state.alarms[0].next,
            Some(now().utc + Duration::minutes(10))
        );
    }
}
