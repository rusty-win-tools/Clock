#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod compact;
mod display;
mod editor;
mod screens;

use clock::{model, runtime, zone};
use compact::Compact;
use model::{Alert, Now, Phase, Settings, State, Status};
use pulse_ui::{Palette, Shell, card, eframe, egui::*, primary, section, small};
use runtime::Runtime;
use screens::{ITEMS, Screens, TIMERS, WATCH};
use std::{path::PathBuf, time::Duration};
use zone::Zone;

fn main() {
    pulse_ui::run("Clock", |cc, shell| {
        let hwnd = pulse_ui::native::window(cc);
        let path = shell.dir.join("clock.json");
        let ctx = cc.egui_ctx.clone();
        let runtime = Runtime::start(path.clone(), hwnd, move || ctx.request_repaint());
        App {
            shell,
            hwnd,
            path,
            runtime,
            view: View::default(),
        }
    });
}

struct App {
    shell: Shell,
    hwnd: isize,
    path: PathBuf,
    runtime: Result<Runtime, String>,
    view: View,
}

#[derive(Default)]
struct View {
    screens: Screens,
    compact: Option<Compact>,
    confirm_exit: bool,
    closing: bool,
    approved: bool,
}

impl View {
    fn switch_size(&mut self, ctx: &Context, state: &State) {
        if let Some(mini) = self.compact.take() {
            mini.exit(ctx);
        } else {
            self.compact = Some(Compact::enter(ctx, state, self.screens.page));
        }
        ctx.request_repaint();
    }

    fn close_request(&mut self, ctx: &Context, state: &State, saving: bool, error: bool) {
        if self.approved || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let active = state.scheduled()
            || state.stopwatch.running()
            || state.alerts.iter().any(|a| a.status == Status::Ringing);
        if active || error || self.screens.editor.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_exit = true;
        } else if saving {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = true;
        }
    }

    fn show(
        &mut self,
        ctx: &Context,
        shell: &mut Shell,
        state: &mut State,
        now: Now,
        save_error: Option<&str>,
    ) -> bool {
        let ringing = state
            .alerts
            .iter()
            .find(|a| a.status == Status::Ringing)
            .copied();
        let blocked = self.confirm_exit
            || self.closing
            || ringing.is_some()
            || self.screens.editor.is_some()
            || self.screens.review;
        let mut switch = false;
        if !blocked {
            switch = ctx.input_mut(|i| {
                i.consume_key(Modifiers::CTRL, Key::M)
                    || self.compact.is_some() && i.consume_key(Modifiers::NONE, Key::Escape)
            });
            if self.compact.is_none() {
                self.screens.shortcuts(ctx, shell, state, now);
            }
        }
        if self.compact.is_none() {
            shell.nav(
                ctx,
                &mut self.screens.page,
                &ITEMS,
                "Ctrl+M   Mini clock\nCtrl+N   Add new\nCtrl+1–5   Switch view",
            );
        }
        let t = shell.t;
        let body = if self.compact.is_some() {
            CentralPanel::default().frame(Frame::NONE.fill(t.base).inner_margin(Margin::same(12)))
        } else {
            pulse_ui::body(t)
        };
        let mut retry = false;
        body.show(ctx, |ui| {
            if let Some(message) = save_error {
                ui.horizontal(|ui| {
                    retry = ui.button("Retry").clicked();
                    let label = RichText::new(format!("Not saved: {message}")).color(t.danger);
                    ui.add(Label::new(label).truncate()).on_hover_text(message);
                });
            }
            if let Some(mini) = &mut self.compact {
                switch |= mini.show(ui, shell, state, now, &mut self.screens.review);
            } else {
                switch |= self.screens.show(ui, shell, state, now);
            }
        });
        if switch && !blocked && self.screens.editor.is_none() {
            self.switch_size(ctx, state);
        }
        if self.confirm_exit {
            self.exit_modal(ctx, t, save_error.is_some());
        } else if self.closing {
            Modal::new("flushing".into())
                .frame(card(t))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Saving Clock…");
                    });
                });
        } else if let Some(alert) = ringing {
            ring_modal(ctx, t, state, alert, now);
        } else if self.screens.review {
            self.screens.review = review_modal(ctx, t, state, now);
        } else if let Some(editor) = &mut self.screens.editor
            && editor.show(ctx, t, state, now)
        {
            self.screens.editor = None;
        }
        self.refresh(ctx, state, now);
        retry
    }

    fn exit_modal(&mut self, ctx: &Context, t: Palette, failed: bool) {
        Modal::new("quit".into()).frame(card(t)).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 54.).min(476.));
            ui.spacing_mut().item_spacing.y = 6.;
            ui.label(section("Close Clock?"));
            if failed {
                ui.colored_label(t.danger, "Save failed. Closing now loses unsaved changes.");
            } else if self.screens.editor.is_some() {
                ui.label(
                    "Your draft will be discarded and alerts will stop until you reopen Clock.",
                );
            } else {
                ui.label("Alerts stop while closed. Timers and stopwatch keep counting.");
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding.x = 8.;
                if primary(ui, t, "Cancel").clicked()
                    || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                {
                    self.confirm_exit = false;
                }
                if !failed && ui.button("Minimize").clicked() {
                    self.confirm_exit = false;
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                let label = if failed {
                    "Close without saving"
                } else {
                    "Close"
                };
                if ui.button(RichText::new(label).color(t.danger)).clicked() {
                    self.confirm_exit = false;
                    if failed {
                        self.approved = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    } else {
                        self.closing = true;
                    }
                }
            });
        });
    }

    fn refresh(&self, ctx: &Context, state: &State, now: Now) {
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            return;
        }
        let watch = self
            .compact
            .as_ref()
            .map_or(self.screens.page == WATCH, Compact::watch);
        let ms = if watch && state.stopwatch.running() {
            30
        } else if (self.screens.page == TIMERS || self.compact.is_some())
            && state
                .timers
                .iter()
                .any(|t| matches!(t.phase, Phase::Running { .. }))
        {
            100
        } else {
            1002 - u64::from(now.utc.timestamp_subsec_millis())
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }
}

fn ring_modal(ctx: &Context, t: Palette, state: &mut State, alert: Alert, now: Now) {
    Modal::new("ringing".into())
        .frame(card(t).stroke(Stroke::new(2_f32, t.accent)))
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 58.).min(422.));
            ui.spacing_mut().item_spacing.y = 6.;
            let (kind, label) = state.source(alert.id).unwrap_or(("Alert", "Time is up"));
            let count = state
                .alerts
                .iter()
                .filter(|a| a.status == Status::Ringing)
                .count();
            ui.label(
                section(if count == 1 {
                    kind.to_owned()
                } else {
                    format!("{kind} • {count} due")
                })
                .color(t.accent),
            );
            ui.add(Label::new(RichText::new(label).font(pulse_ui::bold(24.))).truncate())
                .on_hover_text(label);
            let due = display::time(
                Zone::Local.at(alert.due),
                Settings {
                    seconds: true,
                    ..state.settings
                },
            );
            ui.label(small(t, format!("Due {due} local")));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().button_padding.x = 8.;
                if primary(ui, t, "Dismiss").clicked() {
                    state.dismiss(alert.id);
                }
                if ui
                    .button(format!("Snooze {} min", state.settings.snooze))
                    .clicked()
                {
                    state.snooze(alert.id, now);
                }
                if count > 1 && ui.button("Dismiss all").clicked() {
                    state.alerts.retain(|a| a.status != Status::Ringing);
                }
            });
        });
}

fn review_modal(ctx: &Context, t: Palette, state: &mut State, now: Now) -> bool {
    let mut close = false;
    Modal::new("alert-center".into())
        .frame(card(t))
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 54.).min(490.));
            ui.spacing_mut().item_spacing.y = 5.;
            ui.label(section("Missed and snoozed"));
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 150.).clamp(60., 386.))
                .show(ui, |ui| {
                    for alert in state.alerts.clone() {
                        ui.push_id(alert.id, |ui| {
                            let (kind, label) = state.source(alert.id).unwrap_or(("Item", ""));
                            ui.add(
                                Label::new(RichText::new(format!("{kind} • {label}")).strong())
                                    .truncate(),
                            );
                            let (status, due) = match alert.status {
                                Status::Snoozed { until } => {
                                    ("Snoozed until", now.wall_time(until))
                                }
                                _ => ("Missed", alert.due),
                            };
                            let local = Zone::Local.at(due);
                            ui.label(small(
                                t,
                                format!(
                                    "{status} {} • {} local",
                                    local.format("%d %b"),
                                    display::time(local, state.settings)
                                ),
                            ));
                            ui.horizontal(|ui| {
                                if ui.button("Dismiss").clicked() {
                                    state.dismiss(alert.id);
                                }
                                if alert.status == Status::Missed
                                    && ui
                                        .button(format!("Snooze {} min", state.settings.snooze))
                                        .clicked()
                                {
                                    state.snooze(alert.id, now);
                                }
                            });
                            ui.separator();
                        });
                    }
                });
            ui.horizontal(|ui| {
                close = primary(ui, t, "Done").clicked()
                    || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                if state.alerts.iter().any(|a| a.status == Status::Missed)
                    && ui.button("Clear missed").clicked()
                {
                    state.alerts.retain(|a| a.status != Status::Missed);
                }
            });
        });
    !close && !state.alerts.is_empty()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let runtime = match &self.runtime {
            Ok(runtime) => runtime,
            Err(reason) => {
                let t = self.shell.t;
                let mut retry = false;
                pulse_ui::body(t).show(ctx, |ui| {
                    ui.heading("Clock couldn’t start");
                    ui.colored_label(t.danger, reason);
                    ui.label("No alerts are active and your data hasn’t been overwritten. Check file access or move damaged data aside before retrying.");
                    ui.monospace(self.path.display().to_string());
                    retry = primary(ui, t, "Retry").clicked();
                });
                if retry {
                    let repaint = ctx.clone();
                    self.runtime = Runtime::start(self.path.clone(), self.hwnd, move || {
                        repaint.request_repaint()
                    });
                    ctx.request_repaint();
                }
                self.shell.finish(ctx);
                return;
            }
        };
        let (mut session, now) = runtime.frame();
        if let Some(error) = session.alert_error.take() {
            self.shell.notice(error);
        }
        let error = session.save_error.clone();
        let before = session.engine.state.clone();
        self.view.close_request(
            ctx,
            &before,
            session.dirty || session.writing,
            error.is_some(),
        );
        let retry = self.view.show(
            ctx,
            &mut self.shell,
            &mut session.engine.state,
            now,
            error.as_deref(),
        );
        if retry {
            session.save_error = None;
        }
        if session.engine.state != before || retry {
            session.dirty = true;
            runtime.wake();
        }
        if self.view.closing {
            if session.save_error.is_some() {
                self.view.closing = false;
                self.view.confirm_exit = true;
            } else if !session.dirty && !session.writing {
                self.view.approved = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        drop(session);
        self.shell.finish(ctx);
    }
}
