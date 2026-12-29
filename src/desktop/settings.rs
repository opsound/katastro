//! Engine settings edit a local draft; the worker validates and saves it.
use super::*;
use crate::engine::AnalysisSettings;
use std::ops::RangeInclusive;
#[derive(Default)]
pub(super) struct Settings {
    pub open: bool,
    pub executable: String,
    pub model: String,
    analysis: AnalysisSettings,
    // The numbers to offer while their limits are off.
    visit_limit: u64,
    away_limit: u64,
}
/// A limit that can be turned off without forgetting its number.
fn optional_limit(
    ui: &mut egui::Ui,
    limit: &mut Option<u64>,
    number: &mut u64,
    (toggle, label): (&str, &str),
    range: RangeInclusive<u64>,
    speed: f32,
) {
    let mut limited = limit.is_some();
    ui.checkbox(&mut limited, toggle);
    ui.add_enabled_ui(limited, |ui| {
        ui.horizontal(|ui| {
            let label = ui.label(label);
            ui.add(egui::DragValue::new(number).range(range).speed(speed))
                .labelled_by(label.id);
        });
    });
    *limit = limited.then_some(*number);
}
impl Settings {
    pub fn show(&mut self, config: &EngineConfig) {
        self.executable = config.executable.to_string_lossy().into_owned();
        self.model = config.model.to_string_lossy().into_owned();
        self.edit(config.analysis.clone());
        self.open = true;
    }
    fn edit(&mut self, analysis: AnalysisSettings) {
        self.visit_limit = analysis.max_visits.unwrap_or(1024);
        self.away_limit = analysis
            .away_minutes
            .unwrap_or(AnalysisSettings::DEFAULT_AWAY_MINUTES);
        self.analysis = analysis;
    }
}
impl DesktopApp {
    pub(super) fn settings(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let mut open = self.settings.open;
        let mut save = false;
        let mut choose = None;
        egui::Window::new("KataGo engine")
            .open(&mut open)
            .resizable(true)
            .vscroll(true)
            .default_width(580.0)
            .default_height(750.0)
            .show(ui.ctx(), |ui| {
                ui.label("Analysis runs locally. Your SGFs and reviews stay on this Mac.");
                ui.add_space(12.0);
                for (label, text, button, request) in [
                    ("KataGo executable", &mut self.settings.executable, "Choose executable", DialogRequest::EngineExecutable),
                    ("Neural network model (.bin.gz)", &mut self.settings.model, "Choose model", DialogRequest::EngineModel),
                ] {
                    ui.label(label);
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(text).desired_width(410.0));
                        if ui.button(button).clicked() { choose = Some(request); }
                    });
                }
                ui.add_space(12.0);
                ui.strong("Review depth");
                optional_limit(
                    ui,
                    &mut self.settings.analysis.max_visits,
                    &mut self.settings.visit_limit,
                    ("Limit review analysis", "Visits per position"),
                    AnalysisSettings::VISITS,
                    16.0,
                );
                ui.label("More visits allow a deeper search and take longer. The chart fills quickly before refinement. Unlimited analysis continues until paused.");
                ui.add_space(12.0);
                ui.strong("Compute use");
                egui::Grid::new("engine-compute").spacing([20.0,8.0]).show(ui, |ui| {
                    let label = ui.label("Parallel positions");
                    ui.add(egui::DragValue::new(&mut self.settings.analysis.parallel_positions).range(AnalysisSettings::POSITIONS)).labelled_by(label.id);
                    ui.end_row();
                    let label = ui.label("Threads per position");
                    ui.add(egui::DragValue::new(&mut self.settings.analysis.threads_per_position).range(AnalysisSettings::THREADS)).labelled_by(label.id);
                    ui.end_row();
                });
                ui.label("Parallel positions spreads work across the game. Threads per position assigns more CPU work to each search. Higher settings are not always faster.");
                ui.label(format!("Up to {} search threads; GPU batch size adjusts automatically.", self.settings.analysis.parallel_positions * self.settings.analysis.threads_per_position));
                ui.label("Training shares these compute settings and keeps its fixed grading depth.");
                optional_limit(
                    ui,
                    &mut self.settings.analysis.away_minutes,
                    &mut self.settings.away_limit,
                    ("Pause analysis while you are away", "Minutes away before pausing"),
                    AnalysisSettings::AWAY_MINUTES,
                    0.2,
                );
                ui.label("You are away while another app is in front. Review and library analysis continue when you return.");
                ui.add_space(12.0);
                if ui.button("Restore analysis defaults").clicked() {
                    self.settings.edit(Default::default());
                }
                ui.label("Saving pauses review analysis. Choose Analyze to resume. Compatible cached results are retained.");
                ui.add_space(12.0);
                if ui.button("Save engine settings").clicked() {
                    save = true;
                }
                if let Some(diagnostic) = &self.state.diagnostic {
                    ui.collapsing("Latest engine message", |ui| { ui.label(diagnostic); });
                }
            });
        self.settings.open = open;
        if let Some(request) = choose {
            self.begin_dialog(request, frame);
        }
        if save {
            self.action(
                Action::Review(Command::Configure(EngineConfig {
                    analysis: self.settings.analysis.clone(),
                    executable: self.settings.executable.trim().into(),
                    model: self.settings.model.trim().into(),
                })),
                frame,
            );
            self.settings.open = false;
        }
    }
}
