//! The Jobs tab: the job list at the left, the open job at the right.

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::catalog::Show;
use shop_job::text::{date_text, parse_date};
use shop_job::{Job, JobStatus};

use crate::app::{JobView, UjiApp};
use crate::list::{self, Row, Span};
use crate::theme;

pub fn show(ui: &mut egui::Ui, app: &mut UjiApp) {
    egui::Panel::left("job_list")
        .resizable(true)
        .default_size(440.0)
        .min_size(300.0)
        .show(ui, |ui| job_list(ui, app));
    egui::CentralPanel::default_margins().show(ui, |ui| editor(ui, app));
}

fn job_list(ui: &mut egui::Ui, app: &mut UjiApp) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("job_show")
            .selected_text(app.job_filter.show.name())
            .show_ui(ui, |ui| {
                for s in Show::ALL {
                    ui.selectable_value(&mut app.job_filter.show, s, s.name());
                }
            });
        let search = ui.add(
            egui::TextEdit::singleline(&mut app.job_filter.query)
                .hint_text(format!("{}  Search jobs (Ctrl+F)", ph::MAGNIFYING_GLASS))
                .desired_width(f32::INFINITY),
        );
        if app.focus_search {
            search.request_focus();
            app.focus_search = false;
        }
    });
    ui.add_space(4.0);
    let today = UjiApp::today();
    let jobs: Vec<Job> = app
        .catalog
        .find_jobs(&app.job_filter, today)
        .into_iter()
        .cloned()
        .collect();
    let selected = app.job.as_ref().map(|d| d.job.number);
    let mut clicked = None;
    let mut new_window = None;
    let mut dropped: Option<(crate::job_files::FileDrag, u32)> = None;
    let dragging = egui::DragAndDrop::has_payload_of_type::<crate::job_files::FileDrag>(ui.ctx());
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if jobs.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    let text = if app.catalog.jobs.is_empty() {
                        "No jobs yet. Click New Job to make the first one."
                    } else {
                        "No job matches. Change the search or show All jobs."
                    };
                    ui.label(RichText::new(text).weak());
                });
            }
            for j in &jobs {
                let late = j.is_late(today);
                let mut top = vec![Span::strong(j.number.to_string())];
                if j.rush && j.status.is_open() {
                    top.push(Span::colored(
                        format!("{} RUSH", ph::LIGHTNING),
                        theme::ACCENT,
                    ));
                }
                top.push(Span::plain(app.catalog.customer_name(&j.customer)));
                match app.catalog.job_money(j.number) {
                    Some((_, owed)) if owed > 0.0 => top.push(Span::colored(
                        format!("owes {}", shop_job::quote::money(owed)),
                        crate::requests::ORANGE,
                    )),
                    Some(_) => top.push(Span::colored(format!("{} paid", ph::CHECK), theme::OK)),
                    None => {}
                }
                let top_right = j.due.map(|d| {
                    let text = format!("{}  {}", ph::CALENDAR, date_text(d, today));
                    if late {
                        Span::colored(format!("{text} (late)"), theme::LATE)
                    } else {
                        Span::weak(text)
                    }
                });
                let row = Row {
                    top,
                    top_right,
                    bottom: Some(Span::weak(if j.title.trim().is_empty() {
                        "(no title)".to_string()
                    } else {
                        j.title.clone()
                    })),
                    chip: Some((j.status.name().to_string(), theme::status_color(j.status))),
                };
                let resp = list::show(ui, &row, selected == Some(j.number));
                if resp.clicked() {
                    clicked = Some(j.number);
                }
                resp.context_menu(|ui| {
                    if ui
                        .button(format!("{}  Open in New Window", ph::APP_WINDOW))
                        .clicked()
                    {
                        new_window = Some(j.number);
                        ui.close();
                    }
                });
                // A file of another job dragged onto this job.
                if dragging
                    && let Some(d) = resp.dnd_hover_payload::<crate::job_files::FileDrag>()
                    && d.job != j.number
                {
                    ui.painter().rect_stroke(
                        resp.rect,
                        4.0,
                        egui::Stroke::new(2.0, theme::ACCENT),
                        egui::StrokeKind::Inside,
                    );
                }
                if let Some(d) = resp.dnd_release_payload::<crate::job_files::FileDrag>() {
                    dropped = Some(((*d).clone(), j.number));
                }
            }
        });
    if let Some(n) = clicked {
        app.open_job(n);
    }
    if let Some(n) = new_window {
        app.open_new_window(Some(n));
    }
    if let Some((d, to)) = dropped {
        let copy = ui.input(|i| i.modifiers.command);
        crate::job_files::dropped_on_job(app, &d, to, copy);
    }
}

fn editor(ui: &mut egui::Ui, app: &mut UjiApp) {
    if app.job.is_none() {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ph::CLIPBOARD_TEXT).size(48.0).weak());
            ui.label(RichText::new("Select a job at the left, or make a new one (Ctrl+N).").weak());
        });
        return;
    }
    let today = UjiApp::today();
    let mut save = false;
    let mut revert = false;
    let mut open_folder = false;
    let mut new_window = false;
    let mut save_repeat = false;
    let mut pick_customer = false;
    let mut go_customer: Option<String> = None;
    let server_folder = app
        .server
        .as_ref()
        .map(|s| s.job_folder(app.job.as_ref().map_or(0, |d| d.job.number)));
    let conflict = app.conflict.clone();
    let catalog = &app.catalog;
    let Some(d) = app.job.as_mut() else { return };

    // The heading and the commands.
    ui.horizontal(|ui| {
        ui.heading(RichText::new(format!("Job {}", d.job.number)).strong());
        theme::status_chip(ui, d.job.status);
        if d.job.rush && d.job.status.is_open() {
            ui.label(
                RichText::new(format!("{} RUSH", ph::LIGHTNING))
                    .color(theme::ACCENT)
                    .strong(),
            );
        }
        if d.job.is_late(today) {
            ui.label(RichText::new("Late").color(theme::LATE).strong());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.menu_button(ph::DOTS_THREE_VERTICAL, |ui| {
                if ui
                    .button(format!("{}  Open in New Window", ph::APP_WINDOW))
                    .on_hover_text("This job in a window of its own (Ctrl+Shift+W).")
                    .clicked()
                {
                    new_window = true;
                    ui.close();
                }
                if ui
                    .button(format!("{}  Open Folder", ph::FOLDER_OPEN))
                    .on_hover_text(
                        "Open the folder of this job on the job server: art, files and parts.",
                    )
                    .clicked()
                {
                    open_folder = true;
                    ui.close();
                }
            });
            if ui
                .button(format!("{}  Save as Repeat Item", ph::ARROWS_CLOCKWISE))
                .on_hover_text(
                    "Keep this job with the customer to reorder it later in one step: \
                     the title, instructions, parts, files and quote prices.",
                )
                .clicked()
            {
                save_repeat = true;
            }
            if ui
                .add_enabled(
                    d.dirty,
                    egui::Button::new(format!("{}  Undo Changes", ph::ARROW_COUNTER_CLOCKWISE)),
                )
                .on_hover_text("Load the job again from the job server.")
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
                .on_hover_text("Save the job (Ctrl+S).")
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
    let number = d.job.number;
    let file_counts = app
        .job_files
        .as_ref()
        .filter(|v| v.job == number)
        .map(|v| (v.files.len(), v.notes.len()));
    let quote_count = app
        .quotes
        .as_ref()
        .filter(|v| v.job == number)
        .map(|v| v.list.len());
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut app.job_view,
            JobView::Details,
            RichText::new(format!("{}  Details", ph::NOTE_PENCIL)).size(15.0),
        );
        let np = d.job.parts.len();
        let parts = if np > 0 {
            format!("{}  Parts ({np})", ph::PUZZLE_PIECE)
        } else {
            format!("{}  Parts", ph::PUZZLE_PIECE)
        };
        ui.selectable_value(
            &mut app.job_view,
            JobView::Parts,
            RichText::new(parts).size(15.0),
        );
        let nm = d.job.mockups.len();
        let mockups = if nm > 0 {
            format!("{}  Mockups ({nm})", ph::T_SHIRT)
        } else {
            format!("{}  Mockups", ph::T_SHIRT)
        };
        ui.selectable_value(
            &mut app.job_view,
            JobView::Mockups,
            RichText::new(mockups).size(15.0),
        );
        let quotes = match quote_count {
            Some(n) if n > 0 => format!("{}  Quotes ({n})", ph::RECEIPT),
            _ => format!("{}  Quotes", ph::RECEIPT),
        };
        ui.selectable_value(
            &mut app.job_view,
            JobView::Quotes,
            RichText::new(quotes).size(15.0),
        );
        let ni = app.catalog.invoices_of(number).len();
        let money_due = app.catalog.job_money(number);
        let invoices = if ni > 0 {
            format!("{}  Invoices ({ni})", ph::INVOICE)
        } else {
            format!("{}  Invoices", ph::INVOICE)
        };
        let mut text = RichText::new(invoices).size(15.0);
        if let Some((_, owed)) = money_due {
            text = text.color(if owed > 0.0 {
                crate::requests::ORANGE
            } else {
                theme::OK
            });
        }
        ui.selectable_value(&mut app.job_view, JobView::Invoices, text);
        let (nf, nn) = file_counts.unwrap_or((0, 0));
        let files = if nf > 0 {
            format!("{}  Files ({nf})", ph::FOLDER)
        } else {
            format!("{}  Files", ph::FOLDER)
        };
        ui.selectable_value(
            &mut app.job_view,
            JobView::Files,
            RichText::new(files).size(15.0),
        );
        let notes = if nn > 0 {
            format!("{}  Notes ({nn})", ph::CHAT_TEXT)
        } else {
            format!("{}  Notes", ph::CHAT_TEXT)
        };
        ui.selectable_value(
            &mut app.job_view,
            JobView::Notes,
            RichText::new(notes).size(15.0),
        );
    });
    ui.separator();
    let view = app.job_view;
    if view == JobView::Details {
        let mut changed = false;
        egui::Grid::new("job_fields")
            .num_columns(2)
            .spacing([12.0, 10.0])
            .min_col_width(80.0)
            .show(ui, |ui| {
                ui.label("Customer");
                ui.horizontal(|ui| {
                    match catalog.customer(&d.job.customer) {
                        Some(c) => {
                            ui.label(RichText::new(c.display_name()).strong());
                            let contact = c.contact();
                            if !contact.is_empty() {
                                ui.label(RichText::new(contact).weak());
                            }
                            if ui
                                .small_button("Open")
                                .on_hover_text("Open this customer.")
                                .clicked()
                            {
                                go_customer = Some(c.id.clone());
                            }
                        }
                        None if d.job.customer.is_empty() => {
                            ui.label(RichText::new("No customer").weak());
                        }
                        None => {
                            ui.label(
                                RichText::new(format!("{} (not found)", d.job.customer))
                                    .color(theme::LATE),
                            );
                        }
                    }
                    if ui.small_button("Change…").clicked() {
                        pick_customer = true;
                    }
                });
                ui.end_row();

                ui.label("Title");
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut d.job.title)
                            .hint_text("For example: Team shirts, front and back")
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                ui.end_row();

                ui.label("Status");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("job_status")
                        .selected_text(d.job.status.name())
                        .show_ui(ui, |ui| {
                            for s in JobStatus::ALL {
                                changed |= ui
                                    .selectable_value(&mut d.job.status, s, s.name())
                                    .changed();
                            }
                        });
                    ui.add_space(12.0);
                    changed |= ui
                        .checkbox(&mut d.job.rush, format!("{} Rush", ph::LIGHTNING))
                        .on_hover_text("A rush job shows at the top of the job list.")
                        .changed();
                });
                ui.end_row();

                ui.label("Due");
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut d.due_text)
                            .hint_text("11/20, fri, +3, +2w")
                            .desired_width(120.0),
                    );
                    let mut quick = None;
                    if r.changed() {
                        let t = d.due_text.trim();
                        if t.is_empty() {
                            d.job.due = None;
                            changed = true;
                        } else if let Some(day) = parse_date(t, today) {
                            d.job.due = Some(day);
                            changed = true;
                        }
                    }
                    let valid =
                        d.due_text.trim().is_empty() || parse_date(&d.due_text, today).is_some();
                    if !valid {
                        ui.label(RichText::new("Not a date").color(theme::LATE));
                    } else if let Some(day) = d.job.due {
                        let days = (day - today).num_days();
                        let when = match days {
                            0 => "today".to_string(),
                            1 => "tomorrow".to_string(),
                            n if n < 0 => format!("{} days ago", -n),
                            n => format!("in {n} days"),
                        };
                        ui.label(
                            RichText::new(format!("{}  ({when})", date_text(day, today))).weak(),
                        );
                    }
                    if ui.small_button("Today").clicked() {
                        quick = Some(Some(today));
                    }
                    if ui.small_button("+1 Week").clicked() {
                        quick = Some(Some(d.job.due.unwrap_or(today) + chrono::Days::new(7)));
                    }
                    if ui.small_button("Clear").clicked() {
                        quick = Some(None);
                    }
                    if let Some(q) = quick {
                        d.job.due = q;
                        d.due_text = q
                            .map(|x| x.format("%Y-%m-%d").to_string())
                            .unwrap_or_default();
                        changed = true;
                    }
                });
                ui.end_row();
            });

        ui.add_space(10.0);
        ui.label("Instructions");
        changed |= ui
            .add(
                egui::TextEdit::multiline(&mut d.job.notes)
                    .hint_text("Sizes, colors, placement, what the customer said…")
                    .desired_rows(10)
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if changed {
            d.dirty = true;
        }

        ui.add_space(10.0);
        ui.separator();
        let st = &d.job.stamp;
        let local = |t: chrono::DateTime<chrono::Utc>| {
            t.with_timezone(&chrono::Local)
                .format("%b %-d %Y %H:%M")
                .to_string()
        };
        ui.label(
            RichText::new(format!(
                "Made {} · saved {} by {} · revision {}",
                local(st.created),
                local(st.updated),
                if st.updated_by.is_empty() {
                    "?"
                } else {
                    &st.updated_by
                },
                st.revision
            ))
            .weak()
            .small(),
        );
        if let Some(f) = &server_folder {
            ui.label(
                RichText::new(format!("Folder: {}", f.display()))
                    .weak()
                    .small(),
            );
        }
    }

    if pick_customer {
        let current = Some(d.job.customer.clone()).filter(|c| !c.is_empty());
        app.forms.pick_customer(current);
    }
    if let Some(id) = go_customer {
        app.go_to_customer(&id);
    }
    if save {
        app.save_job();
    }
    if revert {
        app.reload_open_job();
    }
    if open_folder && let Some(f) = server_folder {
        app.open_folder(f);
    }
    if new_window {
        app.open_new_window(Some(number));
    }
    if save_repeat {
        crate::repeat::open_save(app);
    }
    if view == JobView::Parts && app.job.is_some() {
        crate::parts::page(ui, app, number);
    }
    if view == JobView::Mockups && app.job.is_some() {
        crate::mockups::page(ui, app, number);
    }
    if view == JobView::Quotes && app.job.is_some() {
        crate::quotes::show(ui, app, number);
    }
    if view == JobView::Invoices && app.job.is_some() {
        crate::invoices::show(ui, app, number);
    }
    if view == JobView::Files && app.job.is_some() {
        crate::job_files::files_page(ui, app, number);
    }
    if view == JobView::Notes && app.job.is_some() {
        crate::job_files::notes_page(ui, app, number);
    }
}
