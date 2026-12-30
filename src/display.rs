use crate::model::Settings;
use chrono::{DateTime, FixedOffset, Timelike};
use pulse_ui::{Palette, bold, egui::*};
use std::f32::consts::TAU;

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

pub fn digits(ui: &mut Ui, value: &str, max_size: f32, color: Color32) {
    let nominal = ui
        .painter()
        .layout_no_wrap(value.into(), bold(max_size), color);
    let scale = ((ui.available_width() - 4.) / nominal.size().x.max(1.)).clamp(0.1, 1.);
    ui.add(
        Label::new(
            RichText::new(value)
                .font(bold(max_size * scale))
                .color(color),
        )
        .truncate(),
    );
}

fn direction(turns: f32) -> Vec2 {
    Vec2::angled((turns - 0.25) * TAU)
}

fn ring(p: &Painter, center: Pos2, radius: f32, fraction: f32, width: f32, color: Color32) {
    if fraction <= 0. {
        return;
    }
    let fraction = fraction.min(1.);
    let steps = (fraction * 128.).ceil() as usize;
    let points = (0..=steps)
        .map(|n| center + direction(n as f32 / steps as f32 * fraction) * radius)
        .collect();
    p.add(Shape::line(points, Stroke::new(width, color)));
}

pub fn dial(ui: &mut Ui, t: Palette, local: DateTime<FixedOffset>, seconds: bool, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = rect.center();
    let r = size * 0.48;
    let p = ui.painter();
    p.circle_filled(c, r, t.surface);
    p.circle_stroke(c, r, Stroke::new(1_f32, t.line));
    let second = local.second() as f32 / 60.;
    let minute = (local.minute() as f32 + second) / 60.;
    let hour = (local.hour() as f32 % 12. + minute) / 12.;
    for i in 0..60 {
        let dir = direction(i as f32 / 60.);
        let strong = i % 5 == 0;
        let inner = if strong { 0.82 } else { 0.88 };
        let width: f32 = if strong { 2. } else { 1. };
        let color = if strong { t.sub } else { t.line };
        p.line_segment(
            [c + dir * r * inner, c + dir * r * 0.93],
            Stroke::new(width, color),
        );
    }
    for n in [12, 3, 6, 9] {
        let pos = c + direction(n as f32 / 12.) * r * 0.67;
        p.text(pos, Align2::CENTER_CENTER, n, bold(r * 0.17), t.sub);
    }
    let hand = |fraction, length, thickness: f32, color| {
        let tip = c + direction(fraction) * r * length;
        p.line_segment(
            [c - direction(fraction) * r * 0.08, tip],
            Stroke::new(thickness, color),
        );
        p.circle_filled(tip, thickness * 0.5, color);
    };
    hand(hour, 0.44, r * 0.068, t.ink);
    hand(minute, 0.76, r * 0.044, t.ink);
    if seconds {
        ring(p, c, r, second, 2., t.accent);
        hand(second, 0.85, 1.6, t.accent);
    }
    p.circle_filled(c, 5., t.accent);
    p.circle_filled(c, 2., t.panel);
}

pub fn progress(ui: &mut Ui, t: Palette, color: Color32, side: f32, fraction: f32, label: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let p = ui.painter();
    let radius = side * 0.44;
    let c = rect.center();
    p.circle_stroke(c, radius, Stroke::new(5_f32, t.line));
    ring(p, c, radius, fraction, 5., color);
    p.text(
        c,
        Align2::CENTER_CENTER,
        label,
        bold((side * 0.18).min(22.)),
        t.ink,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_handle_noon_midnight_and_subsecond_rounding() {
        assert_eq!(alarm(0, 0, false), "12:00 AM");
        assert_eq!(alarm(12, 0, false), "12:00 PM");
        assert_eq!(alarm(23, 5, false), "11:05 PM");
        assert_eq!(countdown(1), "00:00:01");
        assert_eq!(countdown(59_999), "00:01:00");
        assert_eq!(stopwatch(59_999), "00:00:59.99");
        assert_eq!(stopwatch(360_001_230), "100:00:01.23");
    }
}
