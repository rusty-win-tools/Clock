use crate::{
    display,
    model::{Now, Phase, State},
    screens::{TIMERS, WATCH},
    zone::Zone,
};
use pulse_ui::{Shell, egui::*, primary, small};

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Time(Zone),
    Timer(u32),
    Stopwatch,
}

pub struct Compact {
    face: Face,
    previous: Vec2,
    maximized: bool,
}

impl Compact {
    pub fn enter(ctx: &Context, state: &State, page: usize) -> Self {
        let previous = ctx.content_rect().size();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let timer = state
            .timers
            .iter()
            .rev()
            .find(|t| matches!(t.phase, Phase::Running { .. }))
            .or_else(|| state.timers.last());
        let face = match (page, timer) {
            (TIMERS, Some(timer)) => Face::Timer(timer.id),
            (WATCH, _) => Face::Stopwatch,
            _ => Face::Time(state.primary),
        };
        if maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(350., 220.)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(410., 238.)));
        if state.settings.always_on_top {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
        }
        Self {
            face,
            previous,
            maximized,
        }
    }

    pub fn exit(self, ctx: &Context) {
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(820., 540.)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.previous));
        if self.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        shell: &mut Shell,
        state: &mut State,
        now: Now,
        review: &mut bool,
    ) -> bool {
        let t = shell.t;
        let mut exit = false;
        ui.spacing_mut().item_spacing.y = 6.;
        let caption = match self.face {
            Face::Time(zone) => zone.city(),
            Face::Timer(id) => state
                .source(id)
                .map(|(_, label)| label.to_owned())
                .unwrap_or_default(),
            Face::Stopwatch => "Stopwatch".into(),
        };
        ui.horizontal(|ui| {
            let margin = if state.alerts.is_empty() { 109. } else { 163. };
            ComboBox::from_id_salt("mini-face")
                .width((ui.available_width() - margin).max(114.))
                .truncate()
                .selected_text(caption)
                .show_ui(ui, |ui| {
                    for zone in std::iter::once(Zone::Local)
                        .chain(state.zones.iter().copied().map(Zone::Named))
                    {
                        ui.selectable_value(&mut self.face, Face::Time(zone), zone.name());
                    }
                    ui.separator();
                    ui.selectable_value(&mut self.face, Face::Stopwatch, "Stopwatch");
                    for timer in &state.timers {
                        ui.selectable_value(
                            &mut self.face,
                            Face::Timer(timer.id),
                            format!("Timer • {}", timer.label),
                        );
                    }
                });
            if !state.alerts.is_empty()
                && ui
                    .button(format!("{}", state.alerts.len()))
                    .on_hover_text("Review alerts")
                    .clicked()
            {
                *review = true;
            }
            exit = ui
                .button("Full view")
                .on_hover_text("Esc or Ctrl+M")
                .clicked();
        });
        ui.vertical_centered(|ui| {
            let height = ui.available_height();
            let font = (height * 0.48).clamp(40., 135.);
            match self.face {
                Face::Time(zone) => {
                    let moment = zone.at(now.utc);
                    display::digits(ui, &display::time(moment, state.settings), font, t.accent);
                    ui.label(moment.format("%A, %d %B %Y").to_string());
                    ui.add(Label::new(small(t, zone.offset(now.utc))).truncate());
                }
                Face::Timer(id) => {
                    if let Some(timer) = state.timers.iter().find(|t| t.id == id) {
                        let remaining = timer.remaining(now.ms);
                        let fraction = remaining as f32 / timer.length() as f32;
                        display::digits(ui, &display::countdown(remaining), font, t.ink);
                        pulse_ui::meter(ui, t, fraction, t.accent);
                        if primary(ui, t, timer.button()).clicked() {
                            state.toggle_timer(id, now);
                        }
                    }
                }
                Face::Stopwatch => {
                    let watch = &mut state.stopwatch;
                    display::digits(ui, &display::stopwatch(watch.elapsed(now.ms)), font, t.ink);
                    ui.horizontal(|ui| {
                        let label = if watch.running() {
                            "Pause"
                        } else if watch.elapsed(now.ms) == 0 {
                            "Start"
                        } else {
                            "Resume"
                        };
                        if primary(ui, t, label).clicked() {
                            watch.toggle(now.ms);
                        }
                        if ui
                            .add_enabled(watch.running(), Button::new("Lap"))
                            .clicked()
                            && let Err(e) = watch.lap(now.ms)
                        {
                            shell.notice(e);
                        }
                        ui.label(small(t, format!("{} laps", watch.laps.len())));
                    });
                }
            }
        });
        exit
    }

    pub fn watch(&self) -> bool {
        self.face == Face::Stopwatch
    }
}
