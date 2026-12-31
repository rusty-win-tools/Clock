use crate::model::Settings;
use chrono::{DateTime, FixedOffset};

pub fn time(value: DateTime<FixedOffset>, settings: Settings) -> String {
    let pattern = match (settings.hour24, settings.seconds) {
        (true, true) => "%H:%M:%S",
        (true, false) => "%H:%M",
        (false, true) => "%-I:%M:%S %p",
        (false, false) => "%-I:%M %p",
    };
    value.format(pattern).to_string()
}

pub fn alarm(hour: u8, minute: u8, hour24: bool) -> String {
    if hour24 {
        format!("{hour:02}:{minute:02}")
    } else {
        let ampm = if hour < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02} {ampm}", (hour + 11) % 12 + 1)
    }
}

fn hms(seconds: i64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn countdown(ms: i64) -> String {
    hms((ms.max(0) + 999) / 1000)
}

pub fn stopwatch(ms: i64) -> String {
    format!("{}.{:02}", hms(ms / 1000), ms % 1000 / 10)
}

pub fn until(ms: i64) -> String {
    let seconds = (ms.max(0) + 999) / 1000;
    match seconds {
        0..60 => format!("in {seconds}s"),
        60..3600 => format!("in {}m {:02}s", seconds / 60, seconds % 60),
        3600..86400 => format!("in {}h {:02}m", seconds / 3600, seconds / 60 % 60),
        _ => format!("in {}d {}h", seconds / 86400, seconds / 3600 % 24),
    }
}
