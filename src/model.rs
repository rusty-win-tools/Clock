use crate::zone::{Schedule, Zone};
use chrono::{DateTime, Timelike, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const LABEL_LIMIT: usize = 60;
pub const MAX_ZONES: usize = 32;
pub const MAX_LAPS: usize = 1000;
pub const SNOOZE_MINUTES: [u8; 6] = [1, 3, 5, 10, 15, 30];
const MAX_ITEMS: usize = 64;
const MAX_SECONDS: u32 = 100 * 3600 - 1;
const MAX_MS: i64 = 253_402_300_799_999; // Last millisecond of year 9999

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub utc: DateTime<Utc>,
    pub monotonic_ms: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub utc: DateTime<Utc>,
    pub ms: i64,
}

impl Now {
    pub fn wall_time(self, deadline: i64) -> DateTime<Utc> {
        self.utc + chrono::Duration::milliseconds(deadline - self.ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub hour24: bool,
    pub seconds: bool,
    pub always_on_top: bool,
    pub sound: bool,
    pub flash: bool,
    pub restore: bool,
    pub snooze: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hour24: true,
            seconds: true,
            always_on_top: false,
            sound: false,
            flash: false,
            restore: false,
            snooze: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alarm {
    pub id: u32,
    pub label: String,
    pub schedule: Schedule,
    pub next: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Ready,
    Running { deadline: i64 },
    Paused { remaining: i64 },
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timer {
    pub id: u32,
    pub label: String,
    pub seconds: u32,
    pub phase: Phase,
}

impl Timer {
    pub fn length(&self) -> i64 {
        i64::from(self.seconds) * 1000
    }

    pub fn remaining(&self, now: i64) -> i64 {
        match self.phase {
            Phase::Ready => self.length(),
            Phase::Running { deadline } => (deadline - now).clamp(0, self.length()),
            Phase::Paused { remaining } => remaining,
            Phase::Finished => 0,
        }
    }

    pub fn button(&self) -> &'static str {
        match self.phase {
            Phase::Ready => "Start",
            Phase::Running { .. } => "Pause",
            Phase::Paused { .. } => "Resume",
            Phase::Finished => "Again",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stopwatch {
    accrued: i64,
    started: Option<i64>,
    pub laps: Vec<i64>,
}

impl Stopwatch {
    pub fn running(&self) -> bool {
        self.started.is_some()
    }

    pub fn elapsed(&self, ms: i64) -> i64 {
        let live = self.started.map_or(0, |start| (ms - start).max(0));
        (self.accrued + live).max(self.laps.last().copied().unwrap_or(0))
    }

    pub fn toggle(&mut self, ms: i64) {
        if self.running() {
            self.accrued = self.elapsed(ms);
            self.started = None;
        } else {
            self.started = Some(ms);
        }
    }

    pub fn lap(&mut self, ms: i64) -> Result<(), String> {
        if !self.running() {
            return Err("Start the stopwatch to record a lap.".into());
        }
        if self.laps.len() >= MAX_LAPS {
            return Err("1,000 laps recorded. Copy them before resetting.".into());
        }
        let elapsed = self.elapsed(ms);
        if elapsed > self.laps.last().copied().unwrap_or(0) {
            self.laps.push(elapsed);
        }
        Ok(())
    }

    pub fn split(&self, index: usize) -> i64 {
        self.laps[index] - if index == 0 { 0 } else { self.laps[index - 1] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Ringing,
    Snoozed { until: i64 },
    Missed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alert {
    pub id: u32,
    pub due: DateTime<Utc>,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub version: u32,
    pub settings: Settings,
    pub zones: Vec<Tz>,
    pub primary: Zone,
    pub alarms: Vec<Alarm>,
    pub timers: Vec<Timer>,
    pub stopwatch: Stopwatch,
    pub alerts: Vec<Alert>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            version: 1,
            settings: Settings::default(),
            zones: vec![chrono_tz::UTC],
            primary: Zone::Local,
            alarms: Vec::new(),
            timers: Vec::new(),
            stopwatch: Stopwatch::default(),
            alerts: Vec::new(),
        }
    }
}

fn label_valid(value: &str) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= LABEL_LIMIT
        && !value.chars().any(char::is_control)
}

fn valid_ms(ms: i64) -> bool {
    (0..=MAX_MS).contains(&ms)
}

impl State {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("This file needs a different version of Rusty Clock.".into());
        }
        if !SNOOZE_MINUTES.contains(&self.settings.snooze)
            || self.zones.len() > MAX_ZONES
            || self.zones.iter().collect::<HashSet<_>>().len() != self.zones.len()
            || matches!(self.primary, Zone::Named(zone) if !self.zones.contains(&zone))
        {
            return Err("Invalid settings or saved time zones.".into());
        }
        let mut sources = HashSet::new();
        if self.alarms.len() > MAX_ITEMS
            || self.alarms.iter().any(|alarm| {
                !sources.insert(alarm.id)
                    || !label_valid(&alarm.label)
                    || !alarm.schedule.valid()
                    || alarm.next.is_some_and(|t| !valid_ms(t.timestamp_millis()))
            })
        {
            return Err("Invalid or duplicate alarm.".into());
        }
        if self.timers.len() > MAX_ITEMS
            || self.timers.iter().any(|timer| {
                !sources.insert(timer.id)
                    || !label_valid(&timer.label)
                    || !(1..=MAX_SECONDS).contains(&timer.seconds)
                    || match timer.phase {
                        Phase::Running { deadline } => !valid_ms(deadline),
                        Phase::Paused { remaining } => !(1..=timer.length()).contains(&remaining),
                        _ => false,
                    }
            })
        {
            return Err("Invalid or duplicate timer.".into());
        }
        if self.alerts.iter().any(|alert| {
            !sources.remove(&alert.id)
                || !valid_ms(alert.due.timestamp_millis())
                || matches!(alert.status, Status::Snoozed { until } if !valid_ms(until))
                || self
                    .timers
                    .iter()
                    .any(|t| t.id == alert.id && t.phase != Phase::Finished)
        }) {
            return Err("An alert has no matching alarm or finished timer.".into());
        }
        let watch = &self.stopwatch;
        if !valid_ms(watch.accrued)
            || watch.started.is_some_and(|t| !valid_ms(t))
            || watch.laps.len() > MAX_LAPS
            || watch.laps.iter().any(|&n| n <= 0 || !valid_ms(n))
            || watch.laps.windows(2).any(|pair| pair[0] >= pair[1])
            || (!watch.running() && watch.laps.last().is_some_and(|&n| n > watch.accrued))
        {
            return Err("Invalid stopwatch or lap history.".into());
        }
        Ok(())
    }

    pub fn remove_zone(&mut self, tz: Tz) {
        self.zones.retain(|&z| z != tz);
        if self.primary == Zone::Named(tz) {
            self.primary = Zone::Local;
        }
    }

    fn next_id(&self) -> u32 {
        (1..).find(|&id| self.source(id).is_none()).unwrap()
    }

    pub fn source(&self, id: u32) -> Option<(&'static str, &str)> {
        self.alarms
            .iter()
            .find(|a| a.id == id)
            .map(|a| ("Alarm", a.label.as_str()))
            .or_else(|| {
                self.timers
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| ("Timer", t.label.as_str()))
            })
    }

    pub fn save_alarm(
        &mut self,
        id: Option<u32>,
        label: String,
        schedule: Schedule,
        enabled: bool,
        now: Now,
    ) -> Result<(), String> {
        if !label_valid(&label) || !schedule.valid() {
            return Err("Enter a label and a valid time.".into());
        }
        let next = if enabled {
            Some(
                schedule
                    .next(now.utc)
                    .ok_or("No valid upcoming time was found.")?,
            )
        } else {
            None
        };
        let alarm = Alarm {
            id: id.unwrap_or_else(|| self.next_id()),
            label,
            schedule,
            next,
        };
        if let Some(id) = id {
            let alarm_slot = self
                .alarms
                .iter_mut()
                .find(|a| a.id == id)
                .ok_or("Alarm not found.")?;
            *alarm_slot = alarm;
            self.dismiss(id);
        } else {
            if self.alarms.len() >= MAX_ITEMS {
                return Err("Up to 64 alarms can be saved.".into());
            }
            self.alarms.push(alarm);
        }
        Ok(())
    }

    pub fn enable(&mut self, id: u32, enabled: bool, now: Now) -> Result<(), String> {
        let alarm = self
            .alarms
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("Alarm not found.")?;
        alarm.next = if enabled {
            Some(
                alarm
                    .schedule
                    .next(now.utc)
                    .ok_or("No valid upcoming time was found.")?,
            )
        } else {
            None
        };
        self.dismiss(id);
        Ok(())
    }

    pub fn save_timer(
        &mut self,
        id: Option<u32>,
        label: String,
        seconds: u32,
        start: bool,
        now: Now,
    ) -> Result<u32, String> {
        if !label_valid(&label) {
            return Err("Give the timer a short label.".into());
        }
        if !(1..=MAX_SECONDS).contains(&seconds) {
            return Err("Choose a duration from 1 second to 99:59:59.".into());
        }
        let key = id.unwrap_or_else(|| self.next_id());
        let phase = if start {
            Phase::Running {
                deadline: now.ms + i64::from(seconds) * 1000,
            }
        } else {
            Phase::Ready
        };
        let timer = Timer {
            id: key,
            label,
            seconds,
            phase,
        };
        if let Some(id) = id {
            let timer_slot = self
                .timers
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or("Timer not found.")?;
            *timer_slot = timer;
            self.dismiss(id);
        } else {
            if self.timers.len() >= MAX_ITEMS {
                return Err("Up to 64 timers can be saved.".into());
            }
            self.timers.push(timer);
        }
        Ok(key)
    }

    pub fn toggle_timer(&mut self, id: u32, now: Now) {
        if let Some(timer) = self.timers.iter_mut().find(|t| t.id == id) {
            timer.phase = match timer.phase {
                Phase::Running { .. } => Phase::Paused {
                    remaining: timer.remaining(now.ms).max(1),
                },
                Phase::Paused { remaining } => Phase::Running {
                    deadline: now.ms + remaining,
                },
                Phase::Ready | Phase::Finished => Phase::Running {
                    deadline: now.ms + timer.length(),
                },
            };
            self.dismiss(id);
        }
    }

    pub fn reset_timer(&mut self, id: u32) {
        if let Some(timer) = self.timers.iter_mut().find(|t| t.id == id) {
            timer.phase = Phase::Ready;
            self.dismiss(id);
        }
    }

    pub fn remove(&mut self, id: u32) {
        self.alarms.retain(|a| a.id != id);
        self.timers.retain(|t| t.id != id);
        self.dismiss(id);
    }

    pub fn dismiss(&mut self, id: u32) {
        self.alerts.retain(|a| a.id != id);
    }

    pub fn snooze(&mut self, id: u32, now: Now) {
        if let Some(alert) = self.alerts.iter_mut().find(|a| a.id == id) {
            let until = now.ms + i64::from(self.settings.snooze) * 60_000;
            alert.status = Status::Snoozed { until };
        }
    }

    pub fn scheduled(&self) -> bool {
        self.alarms.iter().any(|a| a.next.is_some())
            || self
                .timers
                .iter()
                .any(|t| matches!(t.phase, Phase::Running { .. }))
            || self
                .alerts
                .iter()
                .any(|a| matches!(a.status, Status::Snoozed { .. }))
    }

    pub fn next_delay(&self, now: Now) -> Option<u64> {
        let alarms = self
            .alarms
            .iter()
            .filter_map(|a| a.next.map(|t| (t - now.utc).num_milliseconds()));
        let timers = self.timers.iter().filter_map(|t| {
            if let Phase::Running { deadline } = t.phase {
                Some(deadline - now.ms)
            } else {
                None
            }
        });
        let snoozes = self.alerts.iter().filter_map(|a| {
            if let Status::Snoozed { until } = a.status {
                Some(until - now.ms)
            } else {
                None
            }
        });
        alarms
            .chain(timers)
            .chain(snoozes)
            .min()
            .map(|ms| ms.clamp(5, 1000) as u64)
            .or_else(|| self.stopwatch.running().then_some(1000))
    }

    fn shift_anchors(&mut self, difference: i64) -> bool {
        let mut changed = false;
        for timer in &mut self.timers {
            if let Phase::Running { deadline } = &mut timer.phase {
                *deadline += difference;
                changed = true;
            }
        }
        for alert in &mut self.alerts {
            if let Status::Snoozed { until } = &mut alert.status {
                *until += difference;
                changed = true;
            }
        }
        if let Some(started) = &mut self.stopwatch.started {
            *started += difference;
            changed = true;
        }
        changed
    }
}

pub struct Engine {
    pub state: State,
    anchor: Sample,
    last_zone_check: i64,
}

pub struct Update {
    pub now: Now,
    pub changed: bool,
    pub notify: bool,
}

impl Engine {
    pub fn start(state: State, sample: Sample) -> (Self, Update) {
        let mut engine = Self {
            state,
            anchor: sample,
            last_zone_check: i64::MIN,
        };
        let update = engine.step(sample, true);
        (engine, update)
    }

    pub fn advance(&mut self, sample: Sample) -> Update {
        self.step(sample, false)
    }

    fn step(&mut self, sample: Sample, startup: bool) -> Update {
        let mut changed = false;
        let mut notify = false;
        // Keep elapsed clocks monotonic while open. Rebase their persisted UTC anchors
        // together after wall-clock corrections, without moving calendar alarms.
        let mut logical =
            self.anchor.utc.timestamp_millis() + sample.monotonic_ms - self.anchor.monotonic_ms;
        let jump = sample.utc.timestamp_millis() - logical;
        if jump.abs() >= 500 {
            changed |= self.state.shift_anchors(jump);
            logical += jump;
            self.anchor = sample;
        }
        let now = Now {
            utc: sample.utc,
            ms: logical,
        };
        let mut due = Vec::new();
        let check = self.last_zone_check != sample.utc.timestamp();
        self.last_zone_check = sample.utc.timestamp();
        for alarm in &mut self.state.alarms {
            let Some(next) = alarm.next else { continue };
            if next <= now.utc {
                due.push((alarm.id, next));
                alarm.next = if alarm.schedule.days == 0 {
                    None
                } else {
                    alarm.schedule.next(now.utc)
                };
            } else if check && (startup || alarm.schedule.zone == Zone::Local) {
                let wall = alarm.schedule.zone.at(next);
                if wall.hour() != u32::from(alarm.schedule.hour)
                    || wall.minute() != u32::from(alarm.schedule.minute)
                {
                    alarm.next = alarm.schedule.next(now.utc);
                    changed = true;
                }
            }
        }
        for timer in &mut self.state.timers {
            if let Phase::Running { deadline } = timer.phase {
                if deadline <= now.ms {
                    timer.phase = Phase::Finished;
                    due.push((timer.id, now.wall_time(deadline)));
                } else if startup && deadline - now.ms > timer.length() {
                    timer.phase = Phase::Running {
                        deadline: now.ms + timer.length(),
                    };
                    changed = true;
                }
            }
        }
        if startup
            && self
                .state
                .stopwatch
                .started
                .is_some_and(|start| start > now.ms)
        {
            let watch = &mut self.state.stopwatch;
            watch.accrued = watch.elapsed(now.ms);
            watch.started = Some(now.ms);
            changed = true;
        }
        for alert in &mut self.state.alerts {
            match alert.status {
                Status::Ringing if startup => {
                    alert.status = Status::Missed;
                    changed = true;
                }
                Status::Snoozed { until } if until <= now.ms => {
                    due.push((alert.id, now.wall_time(until)))
                }
                _ => {}
            }
        }
        for (id, when) in due {
            self.state.dismiss(id);
            let status = if startup {
                Status::Missed
            } else {
                Status::Ringing
            };
            self.state.alerts.push(Alert {
                id,
                due: when,
                status,
            });
            changed = true;
            notify = !startup;
        }
        Update {
            now,
            changed,
            notify,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zone::EVERY_DAY;

    fn sample(ms: i64) -> Sample {
        let start: DateTime<Utc> = "2025-01-01T00:00:00Z".parse().unwrap();
        Sample {
            utc: start + chrono::Duration::milliseconds(ms),
            monotonic_ms: ms,
        }
    }

    fn boot() -> (Engine, Now) {
        let (engine, update) = Engine::start(State::default(), sample(0));
        (engine, update.now)
    }

    fn restart(engine: &Engine, ms: i64) -> (Engine, Update) {
        let encoded = serde_json::to_vec(&engine.state).unwrap();
        let saved: State = serde_json::from_slice(&encoded).unwrap();
        saved.validate().unwrap();
        Engine::start(
            saved,
            Sample {
                monotonic_ms: 0,
                ..sample(ms)
            },
        )
    }

    fn utc_alarm(days: u8) -> Schedule {
        Schedule {
            zone: Zone::Named(chrono_tz::UTC),
            hour: 0,
            minute: 1,
            days,
        }
    }

    #[test]
    fn paused_countdown_survives_restart_and_snooze_only_rings_once() {
        let (mut clock, start) = boot();
        let id = clock
            .state
            .save_timer(None, "Break".into(), 15, true, start)
            .unwrap();
        let tick = clock.advance(sample(3260));
        clock.state.toggle_timer(id, tick.now);
        assert_eq!(clock.state.timers[0].remaining(tick.now.ms), 11740);
        let (mut restored, ready) = restart(&clock, 90_000);
        assert!(!ready.notify);
        assert_eq!(restored.state.timers[0].remaining(ready.now.ms), 11740);
        restored.state.toggle_timer(id, ready.now);
        let tick = |delta| Sample {
            monotonic_ms: delta,
            ..sample(90_000 + delta)
        };
        assert!(!restored.advance(tick(11739)).notify);
        let end = restored.advance(tick(11740));
        assert!(end.notify);
        assert_eq!(restored.state.timers[0].phase, Phase::Finished);
        assert!(!restored.advance(tick(12000)).notify);
        restored.state.snooze(id, end.now);
        assert!(!restored.advance(tick(311739)).notify);
        assert!(restored.advance(tick(311740)).notify);
        assert_eq!(restored.state.alerts.len(), 1);
        restored.state.dismiss(id);
        assert!(!restored.advance(tick(1_000_000)).notify);
        restored.state.reset_timer(id);
        assert_eq!(restored.state.timers[0].remaining(0), 15000);
    }

    #[test]
    fn skipped_frames_catch_multiple_sources_but_not_already_acknowledged_ones() {
        let (mut engine, now) = boot();
        engine
            .state
            .save_alarm(None, "One shot".into(), utc_alarm(0), true, now)
            .unwrap();
        engine
            .state
            .save_alarm(None, "Repeat".into(), utc_alarm(EVERY_DAY), true, now)
            .unwrap();
        let timer = engine
            .state
            .save_timer(None, "Tea".into(), 30, true, now)
            .unwrap();
        let update = engine.advance(sample(160_000));
        assert!(update.notify);
        assert_eq!(engine.state.alerts.len(), 3);
        assert_eq!(engine.state.alarms[0].next, None);
        assert_eq!(engine.state.alarms[1].next, Some(sample(86_460_000).utc));
        engine.state.snooze(timer, update.now);
        engine.state.remove(timer);
        let repeat = engine.state.alarms[1].id;
        engine.state.enable(repeat, false, update.now).unwrap();
        assert_eq!(engine.state.alerts.len(), 1);
        assert!(!engine.advance(sample(2 * 86_400_000)).notify);
        assert!(!engine.state.scheduled());
    }

    #[test]
    fn reopening_is_silent_and_coalesces_missed_repeats() {
        let (mut engine, now) = boot();
        engine.state.settings.sound = true;
        engine
            .state
            .save_alarm(None, "Daily".into(), utc_alarm(EVERY_DAY), true, now)
            .unwrap();
        engine
            .state
            .save_timer(None, "Tea".into(), 30, true, now)
            .unwrap();
        let timer = engine
            .state
            .save_timer(None, "Meal".into(), 900, true, now)
            .unwrap();
        let fired = engine.advance(sample(900_000));
        engine.state.snooze(timer, fired.now);
        let (mut reopened, update) = restart(&engine, 10 * 86_400_000);
        assert!(update.changed && !update.notify);
        assert_eq!(reopened.state.alerts.len(), 3);
        assert!(
            reopened
                .state
                .alerts
                .iter()
                .all(|a| a.status == Status::Missed)
        );
        assert_eq!(
            reopened.state.alarms[0].next,
            Some(update.now.utc + chrono::Duration::minutes(1))
        );
        assert!(
            !reopened
                .advance(Sample {
                    monotonic_ms: 0,
                    ..sample(10 * 86_400_000)
                })
                .notify
        );
    }

    #[test]
    fn elapsed_clocks_ignore_wall_corrections_while_calendar_alarms_follow_them() {
        let (mut e, start) = boot();
        e.state.stopwatch.toggle(start.ms);
        e.state
            .save_timer(None, "Rest".into(), 10, true, start)
            .unwrap();
        e.state
            .save_alarm(None, "Calendar".into(), utc_alarm(0), true, start)
            .unwrap();
        let adjusted = e.advance(Sample {
            monotonic_ms: 1200,
            ..sample(3_601_200)
        });
        assert!(adjusted.notify);
        assert_eq!(e.state.stopwatch.elapsed(adjusted.now.ms), 1200);
        assert_eq!(e.state.timers[0].remaining(adjusted.now.ms), 8800);
        let back = e.advance(Sample {
            monotonic_ms: 3000,
            ..sample(-3_597_000)
        });
        assert!(!back.notify);
        assert_eq!(e.state.stopwatch.elapsed(back.now.ms), 3000);
        let (e, current) = restart(&e, -3_596_000);
        assert_eq!(e.state.timers[0].remaining(current.now.ms), 6000);
        assert_eq!(e.state.stopwatch.elapsed(current.now.ms), 4000);
    }

    #[test]
    fn stopwatch_splits_exclude_pauses_and_include_time_across_restart() {
        let (mut clock, now) = boot();
        let watch = &mut clock.state.stopwatch;
        assert!(watch.lap(now.ms).is_err());
        watch.toggle(now.ms);
        watch.lap(now.ms + 2050).unwrap();
        watch.toggle(now.ms + 3300);
        let (mut paused, update) = restart(&clock, 33_300);
        assert_eq!(paused.state.stopwatch.elapsed(update.now.ms), 3300);
        paused.state.stopwatch.toggle(update.now.ms);
        let (mut running, update) = restart(&paused, 35_000);
        let watch = &mut running.state.stopwatch;
        watch.lap(update.now.ms).unwrap();
        assert_eq!(watch.laps, [2050, 5000]);
        assert_eq!(watch.split(1), 2950);
    }

    #[test]
    fn invalid_duration_corrupt_laps_and_dangling_alerts_are_rejected() {
        let (mut engine, now) = boot();
        let s = &mut engine.state;
        assert!(s.save_timer(None, "Zero".into(), 0, true, now).is_err());
        assert!(
            s.save_timer(None, "Long".into(), 360_000, true, now)
                .is_err()
        );
        assert!(s.timers.is_empty());
        s.stopwatch.laps = vec![2000, 1500];
        assert!(s.validate().is_err());
        s.stopwatch.laps.clear();
        s.alerts.push(Alert {
            id: 67,
            due: now.utc,
            status: Status::Ringing,
        });
        assert!(s.validate().is_err());
    }
}
