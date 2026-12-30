use crate::{
    display,
    model::{Alarm, LABEL_LIMIT, MAX_ZONES, Now, State, Timer},
    zone::{DAYS, EVERY_DAY, Schedule, WEEKEND, WORK_DAYS, Zone},
};
use chrono::Timelike;
use chrono_tz::{TZ_VARIANTS, Tz};
use pulse_ui::{Palette, card, egui::*, primary, section, small};

#[derive(Clone, PartialEq)]
pub struct AlarmForm {
    id: Option<u32>,
    label: String,
    schedule: Schedule,
    enabled: bool,
}

impl AlarmForm {
    pub fn new(now: Now, zone: Zone) -> Self {
        let soon = zone.at(now.utc + chrono::Duration::minutes(5));
        Self {
            id: None,
            label: String::new(),
            enabled: true,
            schedule: Schedule {
                zone,
                hour: soon.hour() as u8,
                minute: soon.minute() as u8,
                days: 0,
            },
        }
    }

    pub fn from_alarm(alarm: &Alarm) -> Self {
        Self {
            id: Some(alarm.id),
            label: alarm.label.clone(),
            schedule: alarm.schedule,
            enabled: alarm.next.is_some(),
        }
    }

    fn show(&mut self, ui: &mut Ui, t: Palette, state: &State, now: Now, focus: bool) {
        label_field(ui, &mut self.label, "Alarm label", focus);
        ui.horizontal_wrapped(|ui| {
            let twelve = !state.settings.hour24;
            let mut pm = self.schedule.hour >= 12;
            let mut hour = if twelve {
                (self.schedule.hour + 11) % 12 + 1
            } else {
                self.schedule.hour
            };
            number(ui, &mut hour, if twelve { 1..=12 } else { 0..=23 }, "h");
            number(ui, &mut self.schedule.minute, 0..=59, "min");
            if twelve {
                ui.selectable_value(&mut pm, false, "AM");
                ui.selectable_value(&mut pm, true, "PM");
                self.schedule.hour = hour % 12 + if pm { 12 } else { 0 };
            } else {
                self.schedule.hour = hour;
            }
            ui.checkbox(&mut self.enabled, "Enabled");
        });
        ui.horizontal(|ui| {
            ui.label("Time zone");
            ComboBox::from_id_salt("alarm-zone")
                .width(ui.available_width() - 4.)
                .selected_text(self.schedule.zone.name())
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.schedule.zone, Zone::Local, Zone::Local.name());
                    let mut zones = state.zones.clone();
                    if let Zone::Named(zone) = self.schedule.zone
                        && !zones.contains(&zone)
                    {
                        zones.push(zone);
                    }
                    for zone in zones {
                        ui.selectable_value(
                            &mut self.schedule.zone,
                            Zone::Named(zone),
                            Zone::Named(zone).name(),
                        );
                    }
                });
        });
        ui.label(small(t, "Repeat • no selected days means once"));
        ui.horizontal(|ui| {
            for (title, days) in [
                ("Once", 0),
                ("Every day", EVERY_DAY),
                ("Weekdays", WORK_DAYS),
                ("Weekends", WEEKEND),
            ] {
                ui.selectable_value(&mut self.schedule.days, days, title);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 9.;
            for (n, day) in DAYS.iter().enumerate() {
                let bit = 1 << n;
                if ui
                    .selectable_label(self.schedule.days & bit != 0, *day)
                    .clicked()
                {
                    self.schedule.days ^= bit;
                }
            }
        });
        if self.enabled
            && let Some(next) = self.schedule.next(now.utc)
        {
            let local = Zone::Local.at(next);
            let time = display::time(
                local,
                crate::model::Settings {
                    seconds: false,
                    ..state.settings
                },
            );
            ui.colored_label(
                t.accent,
                format!(
                    "Next: {} {time} local • {}",
                    local.format("%a %d %b"),
                    display::until((next - now.utc).num_milliseconds())
                ),
            );
        } else {
            ui.label(small(t, "This alarm will stay off until enabled."));
        }
        ui.label(small(
            t,
            "Add other zones in World clock. Skipped hours are omitted; repeated hours ring once.",
        ));
    }
}

#[derive(Clone, PartialEq)]
pub struct TimerForm {
    id: Option<u32>,
    label: String,
    hours: u8,
    minutes: u8,
    seconds: u8,
    start: bool,
}

impl TimerForm {
    pub fn new() -> Self {
        Self {
            id: None,
            label: String::new(),
            hours: 0,
            minutes: 5,
            seconds: 0,
            start: true,
        }
    }

    pub fn from_timer(timer: &Timer) -> Self {
        Self {
            id: Some(timer.id),
            label: timer.label.clone(),
            hours: (timer.seconds / 3600) as u8,
            minutes: (timer.seconds / 60 % 60) as u8,
            seconds: (timer.seconds % 60) as u8,
            start: false,
        }
    }

    fn length(&self) -> u32 {
        u32::from(self.hours) * 3600 + u32::from(self.minutes) * 60 + u32::from(self.seconds)
    }

    fn show(&mut self, ui: &mut Ui, t: Palette, focus: bool) {
        label_field(ui, &mut self.label, "Timer label", focus);
        ui.label(small(t, "Duration • click to type or drag to adjust"));
        ui.horizontal(|ui| {
            number(ui, &mut self.hours, 0..=99, "hours");
            number(ui, &mut self.minutes, 0..=59, "minutes");
            number(ui, &mut self.seconds, 0..=59, "seconds");
        });
        ui.horizontal_wrapped(|ui| {
            for minutes in [1, 5, 10, 15, 25, 45] {
                if ui.button(format!("{minutes}m")).clicked() {
                    self.hours = 0;
                    self.minutes = minutes;
                    self.seconds = 0;
                }
            }
        });
        ui.checkbox(&mut self.start, "Start when saved");
        if self.id.is_some() {
            ui.colored_label(
                t.warning,
                "Saving resets this countdown and clears any pending alert.",
            );
        }
    }
}

fn number(ui: &mut Ui, value: &mut u8, range: std::ops::RangeInclusive<u8>, unit: &str) {
    let input = DragValue::new(value)
        .range(range)
        .speed(0.25)
        .custom_formatter(|n, _| format!("{n:02.0}"));
    ui.add_sized([56., 40.], input);
    ui.label(unit);
}

fn label_field(ui: &mut Ui, label: &mut String, hint: &str, focus: bool) {
    let edit = TextEdit::singleline(label)
        .char_limit(LABEL_LIMIT)
        .hint_text(hint);
    let field = ui.add_sized([ui.available_width(), 34.], edit);
    if focus {
        field.request_focus();
    }
}

pub enum Dialog {
    Zone { query: String },
    Alarm(AlarmForm),
    Timer(TimerForm),
    Remove(u32),
    ResetTimer(u32),
    ResetWatch,
}

impl Dialog {
    fn titles(&self) -> (&'static str, &'static str) {
        match self {
            Self::Zone { .. } => ("Add a world clock", ""),
            Self::Alarm(form) => (
                if form.id.is_none() {
                    "New alarm"
                } else {
                    "Edit alarm"
                },
                "Save alarm",
            ),
            Self::Timer(form) => (
                if form.id.is_none() {
                    "New timer"
                } else {
                    "Edit timer"
                },
                "Save timer",
            ),
            Self::Remove(_) => ("Delete this item?", "Delete"),
            Self::ResetTimer(_) => ("Reset countdown?", "Reset timer"),
            Self::ResetWatch => ("Reset stopwatch and clear every lap?", "Reset stopwatch"),
        }
    }

    fn apply(&self, state: &mut State, now: Now) -> Result<(), String> {
        match self {
            Self::Zone { .. } => {}
            Self::Alarm(f) => {
                state.save_alarm(f.id, f.label.trim().into(), f.schedule, f.enabled, now)?
            }
            Self::Timer(f) => {
                state.save_timer(f.id, f.label.trim().into(), f.length(), f.start, now)?;
            }
            Self::Remove(id) => state.remove(*id),
            Self::ResetTimer(id) => state.reset_timer(*id),
            Self::ResetWatch => state.stopwatch = Default::default(),
        }
        Ok(())
    }
}

pub struct Editor {
    dialog: Dialog,
    first: bool,
    dirty: bool,
    discard: bool,
    error: Option<String>,
}

impl Editor {
    pub fn new(dialog: Dialog) -> Self {
        Self {
            dialog,
            first: true,
            dirty: false,
            discard: false,
            error: None,
        }
    }

    pub fn show(&mut self, ctx: &Context, t: Palette, state: &mut State, now: Now) -> bool {
        let mut close = false;
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        Modal::new("clock-editor".into())
            .frame(card(t))
            .show(ctx, |ui| {
                ui.set_width(494.);
                if self.discard {
                    ui.label(section("Discard unsaved edits?"));
                    ui.horizontal(|ui| {
                        if primary(ui, t, "Keep editing").clicked() || escape {
                            self.discard = false;
                        }
                        close = ui.button("Discard changes").clicked();
                    });
                    return;
                }
                let (title, action) = self.dialog.titles();
                ui.label(section(title));
                if let Dialog::Zone { query } = &mut self.dialog {
                    if let Some(zone) = zone_picker(ui, t, state, now, query, self.first) {
                        state.zones.push(zone);
                        close = true;
                    }
                    close |= ui.button("Cancel").clicked() || escape;
                    self.first = false;
                    return;
                }
                ScrollArea::vertical()
                    .id_salt("clock-form")
                    .max_height((ctx.content_rect().height() - 175.).max(150.))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 7.;
                        ui.set_min_width(ui.available_width());
                        match &mut self.dialog {
                            Dialog::Alarm(form) => {
                                let before = form.clone();
                                form.show(ui, t, state, now, self.first);
                                self.dirty |= before != *form;
                            }
                            Dialog::Timer(form) => {
                                let before = form.clone();
                                form.show(ui, t, self.first);
                                self.dirty |= before != *form;
                            }
                            Dialog::Remove(id) | Dialog::ResetTimer(id) => {
                                if let Some((kind, label)) = state.source(*id) {
                                    ui.label(format!("{kind} • {label}"));
                                }
                                ui.label(
                                    "This stops the current run and clears its pending alert.",
                                );
                            }
                            Dialog::ResetWatch => {
                                ui.label(format!(
                                    "Elapsed {} • {} laps",
                                    display::stopwatch(state.stopwatch.elapsed(now.ms)),
                                    state.stopwatch.laps.len()
                                ));
                                ui.label(
                                    "This cannot be undone. Copy the laps first if you need them.",
                                );
                            }
                            Dialog::Zone { .. } => {}
                        }
                    });
                self.first = false;
                if let Some(message) = &self.error {
                    ui.colored_label(t.danger, message);
                }
                let edit = matches!(self.dialog, Dialog::Timer(_) | Dialog::Alarm(_));
                ui.horizontal(|ui| {
                    let save = if edit {
                        primary(ui, t, action).clicked()
                            || ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter))
                    } else {
                        ui.button(RichText::new(action).color(t.danger)).clicked()
                    };
                    if ui.button("Cancel").clicked() || escape {
                        self.discard = self.dirty;
                        close = !self.dirty;
                    } else if save {
                        match self.dialog.apply(state, now) {
                            Ok(()) => close = true,
                            Err(message) => self.error = Some(message),
                        }
                    }
                    if edit {
                        ui.label(small(t, "Ctrl+Enter to save"));
                    }
                });
            });
        close
    }
}

fn zone_picker(
    ui: &mut Ui,
    t: Palette,
    state: &State,
    now: Now,
    query: &mut String,
    focus: bool,
) -> Option<Tz> {
    let field = pulse_ui::search(
        ui,
        query,
        "Search IANA city or region, e.g. New York or Asia",
        ui.available_width() - 24.,
    );
    if focus {
        field.request_focus();
    }
    let normalized = query.trim().replace('_', " ");
    let mut filter = pulse_ui::TextFilter::new(&normalized);
    let zones: Vec<_> = TZ_VARIANTS
        .iter()
        .copied()
        .filter(|&tz| filter.matches(&Zone::Named(tz).name()))
        .collect();
    if state.zones.len() >= MAX_ZONES {
        ui.label("Remove a saved clock before adding another (32 maximum).");
        return None;
    }
    if zones.is_empty() {
        ui.label("No match. Try a nearby city or an IANA region, such as Europe.");
        return None;
    }
    let mut selected = None;
    let height = (ui.ctx().content_rect().height() - 220.).clamp(110., 390.);
    ScrollArea::vertical()
        .id_salt(("pick-zone", query.as_str()))
        .max_height(height)
        .auto_shrink([false, false])
        .show_rows(ui, 52., zones.len(), |ui, range| {
            for &tz in &zones[range] {
                let zone = Zone::Named(tz);
                let pinned = state.zones.contains(&tz);
                let detail = format!(
                    "{}  •  {}",
                    display::time(zone.at(now.utc), state.settings),
                    zone.offset(now.utc)
                );
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 95.;
                    ui.allocate_ui_with_layout(
                        vec2(width, 52.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 2.;
                            ui.add(Label::new(RichText::new(zone.name()).strong()).truncate());
                            ui.add(Label::new(small(t, detail)).truncate());
                        },
                    );
                    if ui
                        .add_enabled(!pinned, Button::new(if pinned { "Added" } else { "Add" }))
                        .clicked()
                    {
                        selected = Some(tz);
                    }
                });
            }
        });
    selected
}
