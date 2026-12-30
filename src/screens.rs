use crate::{
    display,
    editor::{AlarmForm, Dialog, Editor, TimerForm},
    model::{Now, Phase, SNOOZE_MINUTES, Settings, State, Status, Stopwatch},
    zone::Zone,
};
use chrono::Duration;
use pulse_ui::{Palette, Shell, badge, egui::*, glyph_button, panel, primary, section, small};

pub const WORLD: usize = 0;
pub const ALARMS: usize = 1;
pub const TIMERS: usize = 2;
pub const WATCH: usize = 3;
const SETTINGS: usize = 4;
pub const ITEMS: [(&str, &str); 5] = [
    ("\u{e774}", "World clock"),
    ("\u{e7e7}", "Alarms"),
    ("\u{e916}", "Timers"),
    ("\u{e9d9}", "Stopwatch"),
    ("\u{e713}", "Settings"),
];

#[derive(Default)]
pub struct Screens {
    pub page: usize,
    pub editor: Option<Editor>,
    pub review: bool,
    shift: i32,
}

impl Screens {
    fn open(&mut self, dialog: Dialog) {
        self.editor = Some(Editor::new(dialog));
    }

    fn add(&mut self, state: &State, now: Now) {
        match self.page {
            WORLD => self.open(Dialog::Zone {
                query: String::new(),
            }),
            ALARMS => self.open(Dialog::Alarm(AlarmForm::new(now, state.primary))),
            TIMERS => self.open(Dialog::Timer(TimerForm::new())),
            _ => {}
        }
    }

    pub fn shortcuts(&mut self, ctx: &Context, shell: &mut Shell, state: &mut State, now: Now) {
        let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        for (i, digit) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5]
            .into_iter()
            .enumerate()
        {
            if key(Modifiers::CTRL, digit) {
                self.page = i;
            }
        }
        if key(Modifiers::CTRL, Key::N) {
            self.add(state, now);
        } else if self.page == WATCH && !ctx.wants_keyboard_input() {
            let watch = &mut state.stopwatch;
            if key(Modifiers::NONE, Key::Space) {
                watch.toggle(now.ms);
            } else if key(Modifiers::NONE, Key::L) {
                if let Err(error) = watch.lap(now.ms) {
                    shell.notice(error);
                }
            } else if key(Modifiers::NONE, Key::R) && (watch.elapsed(now.ms) > 0 || watch.running())
            {
                self.open(Dialog::ResetWatch);
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, shell: &mut Shell, state: &mut State, now: Now) -> bool {
        let t = shell.t;
        let mut mini = false;
        pulse_ui::header(ui, ITEMS[self.page].1, |ui| {
            let action = match self.page {
                WORLD => Some("+ Zone"),
                ALARMS => Some("+ Alarm"),
                TIMERS => Some("+ Timer"),
                _ => None,
            };
            if let Some(label) = action
                && primary(ui, t, label).on_hover_text("Ctrl+N").clicked()
            {
                self.add(state, now);
            }
            mini = ui
                .button("Mini")
                .on_hover_text("Compact window (Ctrl+M)")
                .clicked();
            if !state.alerts.is_empty() {
                let missed = state
                    .alerts
                    .iter()
                    .filter(|a| a.status == Status::Missed)
                    .count();
                let text = if missed > 0 {
                    format!("{missed} missed")
                } else if state.alerts.len() == 1 {
                    "1 alert".into()
                } else {
                    format!("{} alerts", state.alerts.len())
                };
                if ui.button(RichText::new(text).color(t.accent)).clicked() {
                    self.review = true;
                }
            }
        });
        match self.page {
            WORLD => self.world(ui, t, state, now),
            ALARMS => self.alarms(ui, shell, state, now),
            TIMERS => self.timers(ui, shell, state, now),
            WATCH => self.stopwatch(ui, shell, &mut state.stopwatch, now),
            _ => settings(ui, shell, &mut state.settings),
        }
        mini
    }

    fn world(&mut self, ui: &mut Ui, t: Palette, state: &mut State, now: Now) {
        ScrollArea::vertical().id_salt("world").show(ui, |ui| {
            let zone = state.primary;
            let moment = zone.at(now.utc);
            let short = ui.ctx().content_rect().height() < 640.;
            panel(ui, t, |ui| {
                let width = ui.available_width();
                let size = if short {
                    156.
                } else {
                    (width * 0.245).clamp(168., 228.)
                };
                ui.horizontal(|ui| {
                    display::dial(ui, t, moment, state.settings.seconds, size);
                    ui.add_space(10.);
                    let room = (width - size - 30.).max(170.);
                    ui.allocate_ui_with_layout(
                        vec2(room, size),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(room);
                            ui.spacing_mut().item_spacing.y = 3.;
                            ui.add(Label::new(section(zone.name()).color(t.accent)).truncate());
                            display::digits(
                                ui,
                                &display::time(moment, state.settings),
                                if short { 62. } else { 86. },
                                t.ink,
                            );
                            ui.label(section(moment.format("%A, %d %B %Y").to_string()));
                            ui.add(Label::new(small(t, zone.offset(now.utc))).truncate());
                        },
                    );
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(section("Compare times"));
                ui.add(
                    Slider::new(&mut self.shift, -24..=24)
                        .suffix(" h")
                        .integer(),
                )
                .on_hover_text(
                    "Preview the same instant in every saved zone. The main clock stays live.",
                );
                if ui.button("Now").clicked() {
                    self.shift = 0;
                }
                if self.shift != 0 {
                    badge(ui, t, &format!("Preview {:+} h", self.shift));
                }
            });
            let preview = now.utc + Duration::hours(i64::from(self.shift));
            let zones = std::iter::once(Zone::Local)
                .chain(state.zones.iter().copied().map(Zone::Named))
                .collect::<Vec<_>>();
            let across = if ui.available_width() > 1120. {
                3
            } else if ui.available_width() > 630. {
                2
            } else {
                1
            };
            for row in zones.chunks(across) {
                ui.columns(across, |columns| {
                    for (&zone, ui) in row.iter().zip(columns.iter_mut()) {
                        ui.push_id(zone.name(), |ui| {
                            let selected = zone == state.primary;
                            let mut frame = pulse_ui::card(t);
                            if selected {
                                frame = frame.stroke(Stroke::new(1_f32, t.accent));
                            }
                            frame.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 4.;
                                ui.horizontal(|ui| {
                                    let room = (ui.available_width() - 112.).max(75.);
                                    ui.add_sized(
                                        [room, 28.],
                                        Label::new(section(zone.city()))
                                            .halign(Align::Min)
                                            .truncate(),
                                    )
                                    .on_hover_text(zone.name());
                                    if ui
                                        .selectable_label(selected, "Main")
                                        .on_hover_text("Show on the main dial")
                                        .clicked()
                                    {
                                        state.primary = zone;
                                    }
                                    if let Zone::Named(tz) = zone
                                        && glyph_button(
                                            ui,
                                            "\u{e711}",
                                            "Remove this clock (alarms are kept)",
                                        )
                                        .clicked()
                                    {
                                        state.remove_zone(tz);
                                    }
                                });
                                let when = zone.at(preview);
                                let color = if self.shift == 0 { t.ink } else { t.series[2] };
                                display::digits(
                                    ui,
                                    &display::time(when, state.settings),
                                    32.,
                                    color,
                                );
                                let line = format!(
                                    "{} • {}",
                                    when.format("%a %d %b"),
                                    zone.offset(preview)
                                );
                                ui.add(Label::new(small(t, &line)).truncate())
                                    .on_hover_text(line);
                                let difference = if zone == Zone::Local {
                                    "Windows • reference time".into()
                                } else {
                                    format!("{} vs local", zone.difference(Zone::Local, preview))
                                };
                                ui.add(Label::new(small(t, difference)).truncate());
                            });
                        });
                    }
                });
            }
            ui.label(small(
                t,
                "Clocks follow Windows time. Named zones use bundled daylight-saving rules.",
            ));
        });
    }

    fn alarm_options(&mut self, ui: &mut Ui, t: Palette, settings: &mut Settings) {
        ui.horizontal_wrapped(|ui| {
            ui.label(small(t, "Alerts while open"));
            alert_options(ui, settings);
            if glyph_button(ui, "\u{e713}", "Alert settings and snooze length").clicked() {
                self.page = SETTINGS;
            }
        });
    }

    fn alarms(&mut self, ui: &mut Ui, shell: &mut Shell, state: &mut State, now: Now) {
        let t = shell.t;
        self.alarm_options(ui, t, &mut state.settings);
        if state.alarms.is_empty() {
            pulse_ui::empty(
                ui,
                t,
                "\u{e7e7}",
                "Set your first alarm",
                "Choose once or repeat on specific days. Use local time or a saved world clock.",
            );
            if primary(ui, t, "Set an alarm").clicked() {
                self.add(state, now);
            }
            return;
        }
        ScrollArea::vertical().id_salt("alarms").show(ui, |ui| {
            for alarm in state.alarms.clone().into_iter().rev() {
                ui.push_id(alarm.id, |ui| {
                    panel(ui, t, |ui| {
                        let plan = alarm.schedule;
                        let mut enabled = alarm.next.is_some();
                        ui.horizontal(|ui| {
                            let width = ui.available_width();
                            ui.allocate_ui_with_layout(
                                vec2(156., 52.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(156.);
                                    let text = display::alarm(
                                        plan.hour,
                                        plan.minute,
                                        state.settings.hour24,
                                    );
                                    display::digits(
                                        ui,
                                        &text,
                                        33.,
                                        if enabled { t.accent } else { t.sub },
                                    );
                                },
                            );
                            let room = (width - 350.).max(100.);
                            ui.allocate_ui_with_layout(
                                vec2(room, 52.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(room);
                                    ui.spacing_mut().item_spacing.y = 3.;
                                    ui.add(Label::new(section(&alarm.label)).truncate())
                                        .on_hover_text(&alarm.label);
                                    let detail =
                                        format!("{} • {}", plan.days_label(), plan.zone.name());
                                    ui.add(Label::new(small(t, &detail)).truncate())
                                        .on_hover_text(detail);
                                },
                            );
                            let toggle = if enabled { "On" } else { "Off" };
                            if ui.checkbox(&mut enabled, toggle).changed()
                                && let Err(e) = state.enable(alarm.id, enabled, now)
                            {
                                shell.notice(e);
                            }
                            if glyph_button(ui, "\u{e70f}", "Edit alarm").clicked() {
                                self.open(Dialog::Alarm(AlarmForm::from_alarm(&alarm)));
                            }
                            if glyph_button(ui, "\u{e74d}", "Delete alarm…").clicked() {
                                self.open(Dialog::Remove(alarm.id));
                            }
                        });
                        if let Some(next) = alarm.next {
                            let local = Zone::Local.at(next);
                            let time = display::time(
                                local,
                                Settings {
                                    seconds: false,
                                    ..state.settings
                                },
                            );
                            let detail = format!(
                                "Next {} {time} local • {} • {}",
                                local.format("%a %d %b"),
                                display::until((next - now.utc).num_milliseconds()),
                                plan.zone.offset(next)
                            );
                            ui.add(Label::new(small(t, &detail)).truncate())
                                .on_hover_text(detail);
                        }
                        pending_line(ui, t, state, alarm.id, now);
                    });
                });
            }
        });
    }

    fn timers(&mut self, ui: &mut Ui, shell: &mut Shell, state: &mut State, now: Now) {
        let t = shell.t;
        self.alarm_options(ui, t, &mut state.settings);
        ui.horizontal_wrapped(|ui| {
            ui.label(small(t, "Start now"));
            for minutes in [1, 5, 10, 15, 25, 45] {
                if ui.button(format!("{minutes} min")).clicked()
                    && let Err(error) = state.save_timer(
                        None,
                        format!("{minutes} min timer"),
                        minutes * 60,
                        true,
                        now,
                    )
                {
                    shell.notice(error);
                }
            }
        });
        if state.timers.is_empty() {
            pulse_ui::empty(
                ui,
                t,
                "\u{e916}",
                "Choose a duration",
                "Start a preset above or give a custom countdown a label. Multiple timers can run together.",
            );
            if primary(ui, t, "Create a timer").clicked() {
                self.add(state, now);
            }
            return;
        }
        ScrollArea::vertical().id_salt("timers").show(ui, |ui| {
            for timer in state.timers.clone().into_iter().rev() {
                ui.push_id(timer.id, |ui| {
                    panel(ui, t, |ui| {
                        let remaining = timer.remaining(now.ms);
                        let fraction = remaining as f32 / timer.length() as f32;
                        let color = match timer.phase {
                            Phase::Paused { .. } => t.warning,
                            Phase::Finished => t.series[0],
                            _ => t.series[timer.id as usize % t.series.len()],
                        };
                        ui.horizontal(|ui| {
                            let room = (ui.available_width() - 351.).max(150.);
                            let label = format!("{:.0}%", (fraction * 100.).ceil());
                            display::progress(ui, t, color, 76., fraction, &label);
                            ui.allocate_ui_with_layout(
                                vec2(room, 82.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(room);
                                    ui.spacing_mut().item_spacing.y = 1.;
                                    ui.add(Label::new(section(&timer.label)).truncate())
                                        .on_hover_text(&timer.label);
                                    display::digits(ui, &display::countdown(remaining), 32., t.ink);
                                    let length = display::countdown(timer.length());
                                    let detail = match timer.phase {
                                        Phase::Running { deadline } => {
                                            let time = display::time(
                                                Zone::Local.at(now.wall_time(deadline)),
                                                Settings {
                                                    seconds: true,
                                                    ..state.settings
                                                },
                                            );
                                            format!("Ends {time} • {length} total")
                                        }
                                        Phase::Paused { .. } => format!("Paused • {length} total"),
                                        Phase::Finished => format!("Finished • {length} total"),
                                        Phase::Ready => "Ready".into(),
                                    };
                                    ui.add(Label::new(small(t, &detail)).truncate())
                                        .on_hover_text(detail);
                                },
                            );
                            if primary(ui, t, timer.button()).clicked() {
                                state.toggle_timer(timer.id, now);
                            }
                            if ui
                                .add_enabled_ui(timer.phase != Phase::Ready, |ui| {
                                    glyph_button(ui, "\u{e72c}", "Reset countdown")
                                })
                                .inner
                                .clicked()
                            {
                                if timer.phase == Phase::Finished {
                                    state.reset_timer(timer.id);
                                } else {
                                    self.open(Dialog::ResetTimer(timer.id));
                                }
                            }
                            if glyph_button(ui, "\u{e70f}", "Edit duration and label").clicked() {
                                self.open(Dialog::Timer(TimerForm::from_timer(&timer)));
                            }
                            if glyph_button(ui, "\u{e74d}", "Delete timer…").clicked() {
                                self.open(Dialog::Remove(timer.id));
                            }
                        });
                        pending_line(ui, t, state, timer.id, now);
                    });
                });
            }
        });
    }

    fn stopwatch(&mut self, ui: &mut Ui, shell: &mut Shell, watch: &mut Stopwatch, now: Now) {
        let t = shell.t;
        let elapsed = watch.elapsed(now.ms);
        let count = watch.laps.len();
        let short = ui.ctx().content_rect().height() < 640.;
        panel(ui, t, |ui| {
            ui.horizontal(|ui| {
                let side = if short { 84. } else { 114. };
                let fraction = (elapsed % 60_000) as f32 / 60_000.;
                display::progress(ui, t, t.accent, side, fraction, &format!("#{}", count + 1));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    display::digits(
                        ui,
                        &display::stopwatch(elapsed),
                        if short { 56. } else { 74. },
                        t.ink,
                    );
                    let last = watch.laps.last().copied().unwrap_or(0);
                    let status = if watch.running() {
                        "Running"
                    } else if elapsed == 0 {
                        "Ready"
                    } else {
                        "Paused"
                    };
                    ui.label(small(
                        t,
                        format!(
                            "{status} • Current lap {}",
                            display::stopwatch(elapsed - last)
                        ),
                    ));
                });
            });
            ui.horizontal_wrapped(|ui| {
                let label = if watch.running() {
                    "Pause"
                } else if elapsed > 0 {
                    "Resume"
                } else {
                    "Start"
                };
                if primary(ui, t, label).on_hover_text("Space").clicked() {
                    watch.toggle(now.ms);
                }
                if ui
                    .add_enabled(watch.running(), Button::new("Lap"))
                    .on_hover_text("L")
                    .clicked()
                    && let Err(error) = watch.lap(now.ms)
                {
                    shell.notice(error);
                }
                if ui
                    .add_enabled(elapsed > 0 || watch.running(), Button::new("Reset…"))
                    .on_hover_text("R")
                    .clicked()
                {
                    self.open(Dialog::ResetWatch);
                }
                if ui
                    .add_enabled(count > 0, Button::new("Copy laps"))
                    .clicked()
                {
                    let mut lines = vec!["Lap\tSplit\tElapsed".into()];
                    for i in 0..count {
                        lines.push(format!(
                            "{}\t{}\t{}",
                            i + 1,
                            display::stopwatch(watch.split(i)),
                            display::stopwatch(watch.laps[i])
                        ));
                    }
                    ui.ctx().copy_text(lines.join("\r\n"));
                    shell.notice(format!("Copied {count} laps as tab-separated text."));
                }
                ui.label(small(t, "Space • Start or pause    L • Lap"));
            });
        });
        if count == 0 {
            pulse_ui::empty(
                ui,
                t,
                "\u{e9d9}",
                "No laps yet",
                "Record a lap while running to compare split times without stopping the clock.",
            );
            return;
        }
        let fastest = (0..count).min_by_key(|&i| watch.split(i)).unwrap();
        let slowest = (0..count).max_by_key(|&i| watch.split(i)).unwrap();
        pulse_ui::row(
            ui,
            t,
            &[
                ("Lap", 0.18, Align::Min),
                ("Split", 0.3, Align::Max),
                ("Total", 0.3, Align::Max),
                ("", 0.22, Align::Max),
            ],
            true,
            false,
        );
        ScrollArea::vertical()
            .id_salt("laps")
            .show_rows(ui, pulse_ui::ROW, count, |ui, range| {
                for row in range {
                    let i = count - row - 1;
                    let rank = if count < 2 {
                        ""
                    } else if i == fastest {
                        "Fastest"
                    } else if i == slowest {
                        "Slowest"
                    } else {
                        ""
                    };
                    pulse_ui::row(
                        ui,
                        t,
                        &[
                            (&(i + 1).to_string(), 0.18, Align::Min),
                            (&display::stopwatch(watch.split(i)), 0.3, Align::Max),
                            (&display::stopwatch(watch.laps[i]), 0.3, Align::Max),
                            (rank, 0.22, Align::Max),
                        ],
                        false,
                        rank == "Fastest",
                    );
                }
            });
    }
}

fn pending_line(ui: &mut Ui, t: Palette, state: &State, id: u32, now: Now) {
    if let Some(alert) = state.alerts.iter().find(|a| a.id == id) {
        match alert.status {
            Status::Snoozed { until } => {
                let text = display::time(
                    Zone::Local.at(now.wall_time(until)),
                    Settings {
                        seconds: true,
                        ..state.settings
                    },
                );
                ui.colored_label(
                    t.accent,
                    format!("Snoozed until {text} local • Open alerts to dismiss"),
                );
            }
            Status::Missed => {
                ui.colored_label(t.warning, "Missed while closed • Review from the header");
            }
            Status::Ringing => {}
        }
    }
}

fn alert_options(ui: &mut Ui, settings: &mut Settings) {
    ui.checkbox(&mut settings.sound, "Sound")
        .on_hover_text("Play one Windows notification sound when due");
    ui.checkbox(&mut settings.flash, "Flash taskbar")
        .on_hover_text("Flash Clock's taskbar button when due");
    ui.checkbox(&mut settings.restore, "Restore window")
        .on_hover_text("Restore Clock if minimized when due");
}

fn settings(ui: &mut Ui, shell: &Shell, settings: &mut Settings) {
    let t = shell.t;
    ScrollArea::vertical().id_salt("settings").show(ui, |ui| {
        panel(ui, t, |ui| {
            ui.label(section("Display"));
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut settings.hour24, "24-hour time");
                ui.checkbox(&mut settings.seconds, "Show seconds");
                ui.checkbox(&mut settings.always_on_top, "Keep Mini on top");
            });
            ui.label(small(t, "Ctrl+M switches to a small clock, countdown or stopwatch. Esc restores the full window."));
        });
        panel(ui, t, |ui| {
            ui.label(section("Alarms and timers"));
            ui.label("Due items appear in Clock until dismissed or snoozed. Choose any extra alerts below.");
            ui.horizontal_wrapped(|ui| alert_options(ui, settings));
            ui.horizontal(|ui| {
                ui.label("Snooze for");
                ComboBox::from_id_salt("snooze").selected_text(format!("{} min", settings.snooze)).show_ui(ui, |ui| {
                    for duration in SNOOZE_MINUTES {
                        ui.selectable_value(&mut settings.snooze, duration, format!("{duration} min"));
                    }
                });
            });
            ui.label(small(t, "These choices apply to every alarm and countdown. Sound uses the Windows sound scheme and volume."));
            ui.colored_label(t.warning, "Only while Clock is open and Windows is awake. Minimize instead of closing to keep alerts active.");
            ui.label(small(t, "Running timers and the stopwatch include time away. When reopened, overdue items are marked missed without playing a sound."));
        });
        panel(ui, t, |ui| {
            ui.label(section("Time and privacy"));
            ui.label("Local time follows Windows. World clocks use offline IANA rules; update Clock to get rule changes. Alarms skip missing wall times and use the first occurrence of a repeated time.");
            ui.label(small(t, "Local data only • No time server, cloud account or startup task"));
            ui.monospace(shell.dir.display().to_string());
        });
    });
}
