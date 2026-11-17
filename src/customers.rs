//! The Customers tab: the customer list at the left, the open customer and
//! their jobs at the right.

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::Customer;
use shop_job::text::date_text;

use crate::app::UjiApp;
use crate::list::{self, Row, Span};
use crate::theme;

pub fn show(ui: &mut egui::Ui, app: &mut UjiApp) {
    egui::Panel::left("customer_list")
        .resizable(true)
        .default_size(380.0)
        .min_size(260.0)
        .show(ui, |ui| customer_list(ui, app));
    egui::CentralPanel::default_margins().show(ui, |ui| editor(ui, app));
}

fn customer_list(ui: &mut egui::Ui, app: &mut UjiApp) {
    ui.add_space(6.0);
    let search = ui.add(
        egui::TextEdit::singleline(&mut app.customer_query)
            .hint_text(format!(
                "{}  Search customers (Ctrl+F)",
                ph::MAGNIFYING_GLASS
            ))
            .desired_width(f32::INFINITY),
    );
    if app.focus_search {
        search.request_focus();
        app.focus_search = false;
    }
    ui.add_space(4.0);
    let found: Vec<Customer> = app
        .catalog
        .find_customers(&app.customer_query)
        .into_iter()
        .cloned()
        .collect();
    let selected = app.customer.as_ref().map(|d| d.customer.id.clone());
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if found.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    let text = if app.catalog.customers.is_empty() {
                        "No customers yet. Click New Customer to add the first one."
                    } else {
                        "No customer matches."
                    };
                    ui.label(RichText::new(text).weak());
                });
            }
            for c in &found {
                let open = app
                    .catalog
                    .jobs_of(&c.id)
                    .iter()
                    .filter(|j| j.status.is_open())
                    .count();
                let row = Row {
                    top: vec![Span::plain(c.display_name())],
                    top_right: (open > 0).then(|| Span::weak(format!("{open} open"))),
                    bottom: Some(Span::weak(c.contact().to_string())),
                    chip: None,
                };
                if list::show(ui, &row, selected.as_deref() == Some(c.id.as_str())).clicked() {
                    clicked = Some(c.id.clone());
                }
            }
        });
    if let Some(id) = clicked {
        app.open_customer(&id);
    }
}

fn editor(ui: &mut egui::Ui, app: &mut UjiApp) {
    if app.customer.is_none() {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ph::USERS).size(48.0).weak());
            ui.label(
                RichText::new("Select a customer at the left, or add one (Ctrl+Shift+N).").weak(),
            );
        });
        return;
    }
    let today = UjiApp::today();
    let mut save = false;
    let mut revert = false;
    let mut new_job = false;
    let mut go_job = None;
    let conflict = app.conflict.clone();
    let catalog = &app.catalog;
    let Some(d) = app.customer.as_mut() else {
        return;
    };

    ui.horizontal(|ui| {
        ui.heading(RichText::new(d.customer.display_name()).strong());
        ui.label(RichText::new(&d.customer.id).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(format!("{}  New Job", ph::PLUS))
                .on_hover_text("Make a new job for this customer.")
                .clicked()
            {
                new_job = true;
            }
            if ui
                .add_enabled(
                    d.dirty,
                    egui::Button::new(format!("{}  Undo Changes", ph::ARROW_COUNTER_CLOCKWISE)),
                )
                .clicked()
            {
                revert = true;
            }
            let save_text = RichText::new(format!("{}  Save", ph::FLOPPY_DISK));
            let save_btn = if d.dirty {
                egui::Button::new(save_text.strong()).fill(theme::ACCENT.gamma_multiply(0.6))
            } else {
                egui::Button::new(save_text)
            };
            if ui
                .add_enabled(d.dirty, save_btn)
                .on_hover_text("Save the customer (Ctrl+S).")
                .clicked()
            {
                save = true;
            }
            if d.dirty {
                ui.label(RichText::new("Not saved").italics().weak());
            }
        });
    });
    if let Some(c) = &conflict {
        egui::Frame::new()
            .fill(theme::LATE.gamma_multiply(0.2))
            .stroke(egui::Stroke::new(1.0, theme::LATE))
            .corner_radius(4.0)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}  {c}", ph::WARNING)).color(theme::LATE));
                    if ui.button("Load Again").clicked() {
                        revert = true;
                    }
                });
            });
    }
    ui.add_space(8.0);

    let mut changed = false;
    egui::Grid::new("customer_fields")
        .num_columns(2)
        .spacing([12.0, 10.0])
        .min_col_width(80.0)
        .show(ui, |ui| {
            let c = &mut d.customer;
            for (label, value, hint) in [
                ("Name", &mut c.name, "First and last name"),
                ("Company", &mut c.company, "If it is a business"),
                ("Phone", &mut c.phone, ""),
                ("Email", &mut c.email, ""),
            ] {
                ui.label(label);
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(value)
                            .hint_text(hint)
                            .desired_width(360.0),
                    )
                    .changed();
                ui.end_row();
            }
            ui.label("Address");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut c.address)
                        .desired_rows(2)
                        .desired_width(360.0),
                )
                .changed();
            ui.end_row();
            ui.label("Sales tax");
            ui.horizontal(|ui| {
                changed |= ui
                    .checkbox(&mut c.tax_exempt, "Tax exempt")
                    .on_hover_text("New quotes for this customer have no sales tax.")
                    .changed();
                if c.tax_exempt {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut c.tax_id)
                                .hint_text("Exemption or resale certificate number")
                                .desired_width(240.0),
                        )
                        .changed();
                }
            });
            ui.end_row();
            ui.label("Notes");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut c.notes)
                        .hint_text("Preferences, tax exempt, how they like to be contacted…")
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                )
                .changed();
            ui.end_row();
        });
    if changed {
        d.dirty = true;
    }

    let id = d.customer.id.clone();
    let jobs: Vec<shop_job::Job> = catalog.jobs_of(&id).into_iter().cloned().collect();

    ui.add_space(12.0);
    crate::repeat::section(ui, app, &id);

    ui.add_space(12.0);
    ui.label(RichText::new(format!("Jobs ({})", jobs.len())).strong());
    ui.separator();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if jobs.is_empty() {
                ui.label(RichText::new("No jobs yet.").weak());
            }
            for j in &jobs {
                let row = Row {
                    top: vec![
                        Span::strong(j.number.to_string()),
                        Span::plain(if j.title.trim().is_empty() {
                            "(no title)".to_string()
                        } else {
                            j.title.clone()
                        }),
                    ],
                    top_right: j.due.map(|d| {
                        let t = date_text(d, today);
                        if j.is_late(today) {
                            Span::colored(format!("{t} (late)"), theme::LATE)
                        } else {
                            Span::weak(t)
                        }
                    }),
                    bottom: None,
                    chip: Some((j.status.name().to_string(), theme::status_color(j.status))),
                };
                if list::show(ui, &row, false).clicked() {
                    go_job = Some(j.number);
                }
            }
        });

    if save {
        app.save_customer();
    }
    if revert {
        app.reload_open_customer();
    }
    if new_job {
        app.forms.new_job(Some(id));
    }
    if let Some(n) = go_job {
        app.go_to_job(n);
    }
}
