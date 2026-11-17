//! The requests from the floor programs ("need more red vinyl"): a button
//! in the top bar with the number of open requests, and a window to answer
//! them. The floor program shows the answer to the operator.

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::requests::FloorRequest;

use crate::app::UjiApp;
use crate::theme;

pub const ORANGE: egui::Color32 = egui::Color32::from_rgb(240, 150, 40);

/// The requests window.
#[derive(Default)]
pub struct RequestsView {
    pub open: bool,
    /// The answer being typed, for each request id.
    pub answers: std::collections::HashMap<String, String>,
    pub show_done: bool,
}

/// Reads the requests (the open ones, and the answered ones of the last
/// 7 days).
pub fn load(app: &mut UjiApp) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let week = chrono::Utc::now() - chrono::Duration::days(7);
    app.requests = server
        .requests(false)
        .into_iter()
        .filter(|r| r.is_open() || r.done_at.is_some_and(|t| t > week))
        .collect();
}

pub fn open_count(app: &UjiApp) -> usize {
    app.requests.iter().filter(|r| r.is_open()).count()
}

/// The button of the top bar.
pub fn button(ui: &mut egui::Ui, app: &mut UjiApp) {
    let n = open_count(app);
    let text = if n > 0 {
        RichText::new(format!("{}  Requests ({n})", ph::HAND))
            .color(ORANGE)
            .strong()
    } else {
        RichText::new(format!("{}  Requests", ph::HAND))
    };
    if ui
        .button(text)
        .on_hover_text("Requests from the machines: more vinyl, a blade, a question…")
        .clicked()
    {
        app.requests_view.open = !app.requests_view.open;
        load(app);
    }
}

fn answer(app: &mut UjiApp, r: &FloorRequest, text: &str) {
    let Some(server) = app.server.clone() else {
        return;
    };
    match server.answer_request(&r.id, text) {
        Ok(_) => {
            app.requests_view.answers.remove(&r.id);
            load(app);
            app.info(format!("The answer is sent to {}.", r.by));
        }
        Err(e) => app.error(format!("The answer is not saved: {e}")),
    }
}

pub fn window(ctx: &egui::Context, app: &mut UjiApp) {
    if !app.requests_view.open {
        return;
    }
    let mut open = true;
    let mut done: Option<(FloorRequest, String)> = None;
    let mut go_job: Option<u32> = None;
    let list = app.requests.clone();
    egui::Window::new(format!("{}  Requests from the floor", ph::HAND))
        .open(&mut open)
        .default_width(560.0)
        .default_height(480.0)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("The operator sees your answer at the machine.")
                        .small()
                        .weak(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(&mut app.requests_view.show_done, "Answered");
                });
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let shown: Vec<&FloorRequest> = list
                        .iter()
                        .filter(|r| app.requests_view.show_done || r.is_open())
                        .collect();
                    if shown.is_empty() {
                        ui.label(RichText::new("No open requests.").weak());
                    }
                    for r in shown {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let about = r.about();
                                if !about.is_empty()
                                    && let Some(j) = r.job
                                    && ui
                                        .link(RichText::new(&about).strong())
                                        .on_hover_text("Open the job")
                                        .clicked()
                                {
                                    go_job = Some(j);
                                }
                                ui.label(RichText::new(&r.machine).weak());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if let Some(at) = r.at {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    r.by,
                                                    at.with_timezone(&chrono::Local)
                                                        .format("%b %-d %-I:%M %p")
                                                ))
                                                .small()
                                                .weak(),
                                            );
                                        }
                                    },
                                );
                            });
                            ui.label(RichText::new(&r.note).size(16.0).color(ORANGE));
                            if r.is_open() {
                                let text =
                                    app.requests_view.answers.entry(r.id.clone()).or_default();
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(text)
                                            .hint_text(
                                                "Answer (optional): on the shelf, coming at 2…",
                                            )
                                            .desired_width(330.0),
                                    );
                                    if ui
                                        .button(
                                            RichText::new(format!("{}  Done", ph::CHECK)).strong(),
                                        )
                                        .on_hover_text(
                                            "Close the request; the operator sees the answer.",
                                        )
                                        .clicked()
                                    {
                                        done = Some((r.clone(), text.clone()));
                                    }
                                });
                            } else {
                                let a = if r.answer.is_empty() {
                                    "Done.".to_string()
                                } else {
                                    r.answer.clone()
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{}  {a} ({})",
                                        ph::CHECK_CIRCLE,
                                        r.done_by
                                    ))
                                    .color(theme::OK),
                                );
                            }
                        });
                    }
                });
        });
    if !open {
        app.requests_view.open = false;
    }
    if let Some((r, text)) = done {
        answer(app, &r, &text);
    }
    if let Some(j) = go_job {
        app.go_to_job(j);
        app.job_view = crate::app::JobView::Parts;
    }
}

#[cfg(test)]
pub fn tests_answer(app: &mut UjiApp, r: &FloorRequest, text: &str) {
    answer(app, r, text);
}
