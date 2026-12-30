use chrono::{DateTime, Datelike, FixedOffset, Local, TimeZone, Utc};
use chrono_tz::{OffsetComponents, Tz};
use serde::{Deserialize, Serialize};

pub const EVERY_DAY: u8 = 0b111_1111;
pub const WORK_DAYS: u8 = 0b001_1111;
pub const WEEKEND: u8 = 0b110_0000;
pub const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    #[default]
    Local,
    Named(Tz),
}

impl Zone {
    pub fn city(self) -> String {
        match self {
            Self::Local => "Local time".into(),
            Self::Named(zone) => zone.name().rsplit('/').next().unwrap().replace('_', " "),
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::Local => "Local • Windows".into(),
            Self::Named(zone) => zone.name().replace('_', " "),
        }
    }

    pub fn at(self, utc: DateTime<Utc>) -> DateTime<FixedOffset> {
        match self {
            Self::Local => utc.with_timezone(&Local).fixed_offset(),
            Self::Named(zone) => utc.with_timezone(&zone).fixed_offset(),
        }
    }

    pub fn offset(self, utc: DateTime<Utc>) -> String {
        let offset = self.at(utc).format("UTC%:z").to_string();
        if let Self::Named(zone) = self {
            let named = utc.with_timezone(&zone);
            let dst = if named.offset().dst_offset().num_seconds() != 0 {
                " • DST"
            } else {
                ""
            };
            let abbr = named.format("%Z").to_string();
            if abbr != "UTC" {
                return format!("{abbr} • {offset}{dst}");
            }
        }
        offset
    }

    pub fn difference(self, reference: Zone, utc: DateTime<Utc>) -> String {
        let current = self.at(utc);
        let home = reference.at(utc);
        let offset = (current.offset().local_minus_utc() - home.offset().local_minus_utc()) / 60;
        let change = (current.date_naive() - home.date_naive()).num_days();
        let day = match change {
            -1 => "Yesterday".into(),
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            _ => format!("{change:+} days"),
        };
        let amount = offset.abs();
        let difference = if offset == 0 {
            "Same time".into()
        } else {
            let sign = if offset > 0 { "+" } else { "−" };
            format!("{sign}{:02}:{:02}", amount / 60, amount % 60)
        };
        format!("{day} • {difference}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub zone: Zone,
    pub hour: u8,
    pub minute: u8,
    pub days: u8,
}

impl Schedule {
    pub fn days_label(self) -> String {
        match self.days {
            0 => "Once".into(),
            EVERY_DAY => "Every day".into(),
            WORK_DAYS => "Weekdays".into(),
            WEEKEND => "Weekends".into(),
            mask => DAYS
                .iter()
                .enumerate()
                .filter_map(|(i, &label)| (mask & (1 << i) != 0).then_some(label))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    pub fn valid(self) -> bool {
        self.hour < 24 && self.minute < 60 && self.days <= EVERY_DAY
    }

    pub fn next(self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if !self.valid() {
            return None;
        }
        match self.zone {
            Zone::Local => self.next_in(after, Local),
            Zone::Named(zone) => self.next_in(after, zone),
        }
    }

    fn next_in<T: TimeZone>(self, after: DateTime<Utc>, zone: T) -> Option<DateTime<Utc>> {
        let mut date = after.with_timezone(&zone).date_naive();
        // Search a second week if the only eligible day falls in a spring-forward gap.
        for _ in 0..=14 {
            let bit = 1 << date.weekday().num_days_from_monday();
            if self.days == 0 || self.days & bit != 0 {
                let wall = date.and_hms_opt(self.hour.into(), self.minute.into(), 0)?;
                // Nonexistent wall times are skipped; a repeated wall time rings only once.
                if let Some(local) = zone.from_local_datetime(&wall).earliest() {
                    let instant = local.with_timezone(&Utc);
                    if instant > after {
                        return Some(instant);
                    }
                }
            }
            date = date.succ_opt()?;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::{America::New_York, Asia::Kathmandu, UTC};

    fn at(value: &str) -> DateTime<Utc> {
        value.parse().unwrap()
    }

    #[test]
    fn sunday_alarm_skips_the_missing_hour_and_fires_once_in_the_repeated_hour() {
        let mut schedule = Schedule {
            zone: Zone::Named(New_York),
            hour: 2,
            minute: 30,
            days: 64,
        };
        assert_eq!(
            schedule.next(at("2024-03-10T00:00:00Z")),
            Some(at("2024-03-17T06:30:00Z"))
        );
        schedule.hour = 1;
        let first = schedule.next(at("2024-11-03T04:00:00Z")).unwrap();
        assert_eq!(first, at("2024-11-03T05:30:00Z"));
        assert_eq!(schedule.next(first), Some(at("2024-11-10T06:30:00Z")));
    }

    #[test]
    fn named_clocks_include_seasonal_and_fractional_offsets_and_date_rollover() {
        let summer = at("2024-07-01T20:00:00Z");
        let winter = at("2024-01-01T20:00:00Z");
        let ny = Zone::Named(New_York);
        assert!(ny.offset(summer).contains("DST"));
        assert!(!ny.offset(winter).contains("DST"));
        assert!(ny.offset(winter).contains("-05:00"));
        assert_eq!(
            Zone::Named(Kathmandu).difference(Zone::Named(UTC), summer),
            "Tomorrow • +05:45"
        );
        let plan = Schedule {
            zone: Zone::Named(Kathmandu),
            hour: 6,
            minute: 15,
            days: WORK_DAYS,
        };
        assert_eq!(
            plan.next(at("2024-07-05T23:00:00Z")),
            Some(at("2024-07-08T00:30:00Z"))
        );
    }
}
