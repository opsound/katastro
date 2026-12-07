use super::{ACCENT, Action, VARIATION_COLOR, command};
use crate::worker::{Command, Snapshot};
use eframe::egui::{self, Color32, WidgetInfo, WidgetType};
use egui_plot::{AxisHints, Line, Plot, PlotUi, Points, uniform_grid_spacer};

/// Played positions in score points or winrate advantage (Black minus White, in percentage points).
pub fn chart_points(snapshot: &Snapshot, score: bool) -> Vec<Option<[f64; 2]>> {
    let Some(doc) = &snapshot.document else {
        return Vec::new();
    };
    doc.mainline
        .iter()
        .enumerate()
        .map(|(index, id)| assessment(snapshot, *id, score).map(|value| [index as f64, value]))
        .collect()
}

fn assessment(snapshot: &Snapshot, node: usize, score: bool) -> Option<f64> {
    snapshot.values.get(&node).map(|value| {
        if score {
            value.score_lead
        } else {
            (value.winrate - 0.5) * 200.0
        }
    })
}

pub(crate) fn score_axis<'a>(ui: &egui::Ui, plot: Plot<'a>, axis: AxisHints<'a>) -> Plot<'a> {
    let label_height = ui.text_style_height(&egui::TextStyle::Body);
    let spacing = label_height + 2.0;
    let axis = axis
        .label_spacing(label_height..=spacing)
        .formatter(|mark, _| {
            if mark.value == 0.0 {
                return "0".into();
            }
            let decimals = (-mark.step_size.log10().floor()).clamp(0.0, 15.0) as usize;
            let value =
                egui::emath::format_with_decimals_in_range(mark.value, decimals..=decimals + 1);
            if mark.value > 0.0 {
                format!("+{value}")
            } else {
                value
            }
        });
    plot.custom_y_axes(vec![axis])
        .y_grid_spacer(uniform_grid_spacer(move |grid| {
            // egui_plot's base step spans 8 screen points at the default grid spacing.
            let minimum = grid.base_step_size * f64::from(spacing / 8.0);
            let decade = 10.0_f64.powf(minimum.log10().floor());
            let multiple = [1.0, 2.0, 2.5, 5.0]
                .into_iter()
                .find(|multiple| multiple * decade >= minimum)
                .unwrap_or(10.0);
            let step = multiple * decade;
            [step, 2.0 * step, 10.0 * step]
        }))
}

fn paint_chart_series(
    plot: &mut PlotUi<'_>,
    name: &str,
    points: &[Option<[f64; 2]>],
    color: Color32,
    width: f32,
) {
    for segment in points.split(Option::is_none).filter(|run| run.len() >= 2) {
        let line: Vec<_> = segment.iter().flatten().copied().collect();
        plot.line(Line::new(name, line).color(color).width(width));
    }
    plot.points(
        Points::new(name, points.iter().flatten().copied().collect::<Vec<_>>())
            .color(color)
            .radius(1.4),
    );
}

pub(super) fn chart(ui: &mut egui::Ui, snapshot: &Snapshot, score: bool, out: &mut Vec<Action>) {
    let Some(doc) = &snapshot.document else {
        return;
    };
    let all = chart_points(snapshot, score);
    let branch = (!doc.mainline.contains(&doc.selected)).then(|| {
        let mut path = doc.path(doc.selected).unwrap_or_default();
        while let Some(child) = path.last().and_then(|id| doc.continuation(*id)) {
            path.push(child);
        }
        path
    });
    let path = branch.as_deref().unwrap_or(&doc.mainline);
    let game_color = if score {
        ACCENT
    } else {
        Color32::from_rgb(126, 167, 244)
    };
    let plot = Plot::new(if score { "score" } else { "winrate" })
        .height(110.0)
        .include_x(0.0)
        .include_x(doc.mainline.len().max(path.len()).saturating_sub(1).max(1) as f64)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false);
    // Use the widest winrate label and the plot axis's four-point margins on both charts.
    let text_color = ui.visuals().text_color();
    let label = ui.painter().layout_no_wrap(
        "White 100%".into(),
        egui::TextStyle::Body.resolve(ui.style()),
        text_color,
    );
    let axis = AxisHints::new_y()
        .min_thickness(label.size().x.ceil() + 8.0)
        .tick_label_color(text_color);
    let plot = if score {
        score_axis(ui, plot.include_y(-5.0).include_y(5.0), axis)
    } else {
        plot.include_y(-100.0)
            .include_y(100.0)
            .allow_axis_zoom_drag([true, false])
            .y_grid_spacer(uniform_grid_spacer(|_| [25.0, 50.0, 100.0]))
            .custom_y_axes(vec![axis.label_spacing(12.0..=18.0).formatter(
                |mark, _| {
                    if mark.value == 0.0 {
                        return "0".into();
                    }
                    let side = if mark.value > 0.0 { "Black" } else { "White" };
                    format!("{side} {:.0}%", mark.value.abs())
                },
            )])
    };
    let response = plot.show(ui, |plot_ui| {
        if let Some(branch) = &branch {
            let fork = branch
                .iter()
                .zip(&doc.mainline)
                .take_while(|(a, b)| a == b)
                .count()
                .saturating_sub(1);
            let variation: Vec<_> = branch
                .iter()
                .enumerate()
                .skip(fork)
                .map(|(index, id)| {
                    assessment(snapshot, *id, score).map(|value| [index as f64, value])
                })
                .collect();
            paint_chart_series(
                plot_ui,
                "Played continuation",
                &all[fork..],
                game_color.gamma_multiply(0.3),
                1.0,
            );
            paint_chart_series(plot_ui, "Shared game", &all[..=fork], game_color, 1.5);
            paint_chart_series(plot_ui, "Variation", &variation, VARIATION_COLOR, 2.0);
        } else {
            paint_chart_series(plot_ui, "Played game", &all, game_color, 1.5);
        }
        if let Some(index) = path.iter().position(|id| *id == doc.selected)
            && let Some(value) = assessment(snapshot, doc.selected, score)
        {
            plot_ui.points(
                Points::new("Selected", vec![[index as f64, value]])
                    .radius(4.0)
                    .color(Color32::WHITE),
            );
        }
        plot_ui.pointer_coordinate()
    });
    response.response.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Other,
            true,
            if score {
                "Score lead chart"
            } else {
                "Winrate chart"
            },
        )
    });
    if response.response.clicked()
        && let Some(point) = response.inner
    {
        let index = (point.x.round().max(0.0) as usize).min(doc.mainline.len().max(path.len()) - 1);
        let distance = |node| {
            assessment(snapshot, node, score)
                .map(|value| (value - point.y).abs())
                .unwrap_or(f64::INFINITY)
        };
        let node = match (path.get(index), doc.mainline.get(index)) {
            (Some(active), Some(played)) if distance(*played) < distance(*active) => *played,
            (Some(active), _) => *active,
            (_, Some(played)) => *played,
            _ => return,
        };
        command(out, Command::Select(node));
    }
}
