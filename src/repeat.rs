//! Repeat items: the work that a customer orders again (for example 20 of
//! the same decal when they run out). **Save as Repeat Item** on a job keeps
//! its title, instructions, parts, art and quote lines with the customer;
//! **Reorder** makes a new job from it in one step, with a draft quote.

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::quote::{QuoteStatus, money, number};
use shop_job::text::{date_text, parse_date};
use shop_job::{Quote, RepeatItem};

use crate::app::{JobView, Tab, UjiApp};
use crate::theme;

/// The repeat items of one customer.
pub struct RepeatView {
    pub customer: String,
    pub items: Vec<RepeatItem>,
}

/// The windows of the repeat items.
pub enum RepeatForm {
    /// Save the open job as a repeat item.
    Save {
        job: u32,
        title: String,
        /// The quote whose lines go with the item (None: no lines).
        quote: Option<u32>,
        quotes: Vec<Quote>,
    },
    /// Make a new job from an item.
    Reorder {
        item: Box<RepeatItem>,
        due_text: String,
        rush: bool,
        /// The quantities of the lines, as typed.
        quantities: Vec<f64>,
    },
}

/// Reads the repeat items of a customer.
pub fn load(app: &mut UjiApp, customer: &str) {
    let Some(server) = app.server.clone() else {
        return;
    };
    app.repeat = Some(RepeatView {
        customer: customer.to_string(),
        items: server.repeat_items(customer),
    });
}

/// The repeat items of `customer` (read if they are not in memory).
pub fn items(app: &mut UjiApp, customer: &str) -> Vec<RepeatItem> {
    if app.repeat.as_ref().is_none_or(|v| v.customer != customer) {
        load(app, customer);
    }
    app.repeat
        .as_ref()
        .map(|v| v.items.clone())
        .unwrap_or_default()
}

/// Opens the Save as Repeat Item window for the open job.
pub fn open_save(app: &mut UjiApp) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let Some(job) = app.job.as_ref().map(|d| d.job.clone()) else {
        return;
    };
    let quotes = server.load_quotes(job.number).unwrap_or_default();
    // The accepted quote, else the newest.
    let quote = quotes
        .iter()
        .rev()
        .find(|q| q.status == QuoteStatus::Accepted)
        .or(quotes.last())
        .map(|q| q.version);
    app.repeat_form = Some(RepeatForm::Save {
        job: job.number,
        title: job.title.clone(),
        quote,
        quotes,
    });
}

pub fn open_reorder(app: &mut UjiApp, item: RepeatItem) {
    let quantities = item.lines.iter().map(|l| l.quantity).collect();
    let rush = false;
    app.repeat_form = Some(RepeatForm::Reorder {
        item: Box::new(item),
        due_text: String::new(),
        rush,
        quantities,
    });
}

fn save(app: &mut UjiApp, job: u32, title: &str, lines: Vec<shop_job::QuoteLine>) -> bool {
    let Some(server) = app.server.clone() else {
        return false;
    };
    if !app.save_job() {
        return false;
    }
    let Some(j) = app.catalog.jobs.get(&job).cloned() else {
        return false;
    };
    match server.repeat_from_job(&j, title, lines) {
        Ok(item) => {
            load(app, &j.customer);
            let who = app.catalog.customer_name(&j.customer);
            app.info(format!(
                "\"{}\" is a repeat item of {who}. Reorder it from the customer.",
                item.title
            ));
            true
        }
        Err(e) => {
            app.error(format!("The repeat item is not saved: {e}"));
            false
        }
    }
}

/// Makes the job of a reorder and opens it. Returns its number.
pub fn reorder(
    app: &mut UjiApp,
    item: &RepeatItem,
    due: Option<chrono::NaiveDate>,
    rush: bool,
) -> Option<u32> {
    let server = app.server.clone()?;
    if !app.save_drafts() {
        return None;
    }
    let shop = app.shop.clone().unwrap_or_default();
    let exempt = app
        .catalog
        .customer(&item.customer)
        .is_some_and(|c| c.tax_exempt);
    match server.job_from_repeat(item, due, rush, &shop, exempt) {
        Ok((job, quote)) => {
            let n = job.number;
            app.catalog.jobs.insert(n, job);
            load(app, &item.customer);
            app.go_to_job(n);
            app.job_view = JobView::Details;
            app.info(format!(
                "Job {n} is made from \"{}\"{}.",
                item.title,
                if quote.is_some() {
                    " with a draft quote"
                } else {
                    ""
                }
            ));
            Some(n)
        }
        Err(e) => {
            app.error(format!("The reorder is not made: {e}"));
            None
        }
    }
}

fn remove(app: &mut UjiApp, item: &RepeatItem) {
    let Some(server) = app.server.clone() else {
        return;
    };
    match server.remove_repeat_item(&item.customer, item.id) {
        Ok(_) => {
            load(app, &item.customer);
            app.info(format!(
                "\"{}\" is removed (it is in the \"removed\" folder of the customer).",
                item.title
            ));
        }
        Err(e) => app.error(format!("The repeat item is not removed: {e}")),
    }
}

/// A short line about an item: its parts and its price.
pub fn summary(item: &RepeatItem) -> String {
    let mut bits = Vec::new();
    for p in &item.parts {
        bits.push(format!("{} {}", p.quantity, p.work.name().to_lowercase()));
    }
    if !item.lines.is_empty() {
        let mut q = Quote::new(0, &shop_job::ShopSettings::default());
        q.lines = item.lines.clone();
        let sum: f64 = item.lines.iter().map(|l| q.line_total(l)).sum();
        bits.push(format!("about {} before tax", money(sum)));
    }
    if bits.is_empty() {
        "no parts".into()
    } else {
        bits.join(" · ")
    }
}

/// The Repeat Items section of the customer page.
pub fn section(ui: &mut egui::Ui, app: &mut UjiApp, customer: &str) {
    let list = items(app, customer);
    let mut reorder_item = None;
    let mut remove_item = None;
    let mut go_job = None;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{}  Repeat Items ({})",
                ph::ARROWS_CLOCKWISE,
                list.len()
            ))
            .strong(),
        );
        ui.label(
            RichText::new("Work they order again. Make one with Save as Repeat Item on a job.")
                .small()
                .weak(),
        );
    });
    ui.separator();
    if list.is_empty() {
        ui.label(RichText::new("No repeat items yet.").weak());
    }
    for item in &list {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&item.title).strong());
                    ui.label(RichText::new(summary(item)).small().weak());
                    let mut used = format!("Ordered {} time{}", item.jobs.len(), if item.jobs.len() == 1 { "" } else { "s" });
                    if let Some(t) = item.last_used {
                        used.push_str(&format!(
                            ", last {}",
                            t.with_timezone(&chrono::Local).format("%b %-d %Y")
                        ));
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(used).small().weak());
                        if let Some(n) = item.jobs.last().copied().or(item.from_job)
                            && ui.small_button(format!("job {n}")).on_hover_text("Open the last job of this item.").clicked()
                        {
                            go_job = Some(n);
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(ph::TRASH)
                        .on_hover_text("Remove the repeat item (it is moved to a \"removed\" folder).")
                        .clicked()
                    {
                        remove_item = Some(item.clone());
                    }
                    if ui
                        .button(RichText::new(format!("{}  Reorder…", ph::ARROWS_CLOCKWISE)).strong())
                        .on_hover_text("Make a new job from this item: parts, art, instructions and a draft quote.")
                        .clicked()
                    {
                        reorder_item = Some(item.clone());
                    }
                });
            });
        });
    }
    if let Some(i) = reorder_item {
        open_reorder(app, i);
    }
    if let Some(i) = remove_item {
        remove(app, &i);
    }
    if let Some(n) = go_job {
        app.go_to_job(n);
    }
}

/// The Save and Reorder windows.
pub fn window(ctx: &egui::Context, app: &mut UjiApp) {
    let Some(mut form) = app.repeat_form.take() else {
        return;
    };
    let today = UjiApp::today();
    let mut keep = true;
    let mut go = false;
    let modal = egui::Modal::new(egui::Id::new("repeat_form")).show(ctx, |ui| {
        ui.set_width(520.0);
        match &mut form {
            RepeatForm::Save {
                job,
                title,
                quote,
                quotes,
            } => {
                ui.heading(format!("{}  Save as Repeat Item", ph::ARROWS_CLOCKWISE));
                ui.label(
                    RichText::new(format!(
                        "Job {job} is kept with the customer: the title, the instructions, the parts, \
                         all its files and the quote lines. Reorder makes a new job from it."
                    ))
                    .weak(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(title).desired_width(380.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Prices from");
                    let text = match quote {
                        Some(v) => quotes
                            .iter()
                            .find(|q| q.version == *v)
                            .map(|q| format!("{} ({}, {} lines)", q.name(), q.status.name(), q.lines.len()))
                            .unwrap_or_default(),
                        None => "No quote lines".into(),
                    };
                    egui::ComboBox::from_id_salt("repeat_quote")
                        .selected_text(text)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(quote, None, "No quote lines");
                            for q in quotes.iter() {
                                ui.selectable_value(
                                    quote,
                                    Some(q.version),
                                    format!("{} ({}, {} lines)", q.name(), q.status.name(), q.lines.len()),
                                );
                            }
                        });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !title.trim().is_empty(),
                            egui::Button::new(RichText::new(format!("{}  Save Repeat Item", ph::FLOPPY_DISK)).strong()),
                        )
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            }
            RepeatForm::Reorder {
                item,
                due_text,
                rush,
                quantities,
            } => {
                ui.heading(format!("{}  Reorder: {}", ph::ARROWS_CLOCKWISE, item.title));
                ui.label(
                    RichText::new(
                        "A new job with the parts, the art and the instructions of the item, and a draft quote. \
                         Change the quantities for this order here.",
                    )
                    .weak(),
                );
                ui.add_space(6.0);
                if !item.lines.is_empty() {
                    egui::Grid::new("reorder_lines")
                        .num_columns(3)
                        .striped(true)
                        .spacing([10.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("Line").small().strong());
                            ui.label(RichText::new("Quantity").small().strong());
                            ui.label(RichText::new("Price each").small().strong());
                            ui.end_row();
                            for (l, q) in item.lines.iter().zip(quantities.iter_mut()) {
                                ui.label(&l.description);
                                ui.add(egui::DragValue::new(q).range(0.0..=1_000_000.0).max_decimals(2));
                                ui.label(money(l.unit_price));
                                ui.end_row();
                            }
                        });
                }
                if !item.parts.is_empty() {
                    ui.add_space(4.0);
                    egui::Grid::new("reorder_parts")
                        .num_columns(3)
                        .spacing([10.0, 4.0])
                        .show(ui, |ui| {
                            for p in &mut item.parts {
                                ui.label(format!("Part {:02} · {}", p.number, p.work.name()));
                                ui.add(egui::DragValue::new(&mut p.quantity).range(0..=100_000));
                                ui.label(RichText::new(&p.description).weak());
                                ui.end_row();
                            }
                        });
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Due");
                    ui.add(
                        egui::TextEdit::singleline(due_text)
                            .hint_text("11/20, fri, +3")
                            .desired_width(110.0),
                    );
                    let t = due_text.trim();
                    if !t.is_empty() {
                        match parse_date(t, today) {
                            Some(d) => ui.label(RichText::new(date_text(d, today)).weak()),
                            None => ui.label(RichText::new("Not a date").color(theme::LATE)),
                        };
                    }
                    ui.checkbox(rush, format!("{} Rush", ph::LIGHTNING));
                });
                ui.add_space(10.0);
                let date_ok = due_text.trim().is_empty() || parse_date(due_text, today).is_some();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            date_ok,
                            egui::Button::new(RichText::new(format!("{}  Make Job", ph::PLUS)).strong()),
                        )
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                    let n: f64 = quantities.iter().sum();
                    if !quantities.is_empty() {
                        ui.label(RichText::new(format!("{} pieces in the quote", number(n))).weak());
                    }
                });
            }
        }
    });
    if modal.should_close() {
        keep = false;
    }
    if go {
        match &form {
            RepeatForm::Save {
                job,
                title,
                quote,
                quotes,
            } => {
                let lines = quote
                    .and_then(|v| quotes.iter().find(|q| q.version == v))
                    .map(|q| q.lines.clone())
                    .unwrap_or_default();
                if save(app, *job, title, lines) {
                    keep = false;
                }
            }
            RepeatForm::Reorder {
                item,
                due_text,
                rush,
                quantities,
            } => {
                let mut order = item.clone();
                for (l, q) in order.lines.iter_mut().zip(quantities) {
                    *l = l.with_quantity(*q);
                }
                if reorder(app, &order, parse_date(due_text, today), *rush).is_some() {
                    app.tab = Tab::Jobs;
                    keep = false;
                }
            }
        }
    }
    if keep {
        app.repeat_form = Some(form);
    }
}

/// Clicks Save in the Save as Repeat Item window (for the tests).
#[cfg(test)]
pub fn tests_save_form(app: &mut UjiApp) -> bool {
    let Some(RepeatForm::Save {
        job,
        title,
        quote,
        quotes,
    }) = app.repeat_form.take()
    else {
        return false;
    };
    let lines = quote
        .and_then(|v| quotes.iter().find(|q| q.version == v))
        .map(|q| q.lines.clone())
        .unwrap_or_default();
    save(app, job, &title, lines)
}
