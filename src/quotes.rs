//! The Quotes page of a job: the versions, the lines, the totals, the PDF,
//! Send, and Accepted or Declined.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use chrono::Utc;
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::quote::{QuoteLine, QuoteStatus, fill_template, money, number};
use shop_job::{Error, JobStatus, Quote, WorkType};

use crate::app::UjiApp;
use crate::email;
use crate::quote_pdf::{QuoteDoc, build};
use crate::theme;

/// The quotes of the open job.
pub struct QuoteView {
    pub job: u32,
    pub list: Vec<Quote>,
    pub sel: usize,
    pub dirty: bool,
}

impl QuoteView {
    pub fn current(&self) -> Option<&Quote> {
        self.list.get(self.sel)
    }
}

/// The Send window.
pub struct SendForm {
    job: u32,
    version: u32,
    to: String,
    subject: String,
    body: String,
    waiting: Option<Receiver<Result<(), String>>>,
    error: Option<String>,
}

pub fn status_color(s: QuoteStatus) -> egui::Color32 {
    match s {
        QuoteStatus::Draft => egui::Color32::from_rgb(140, 140, 150),
        QuoteStatus::Sent => egui::Color32::from_rgb(82, 150, 242),
        QuoteStatus::Accepted => theme::OK,
        QuoteStatus::Declined => egui::Color32::from_rgb(110, 110, 118),
    }
}

/// Reads the quotes of `job` from the server (keeps the selected version).
pub fn load(app: &mut UjiApp, job: u32) {
    let Some(server) = app.server.clone() else {
        return;
    };
    match server.load_quotes(job) {
        Ok(list) => {
            let keep = app
                .quotes
                .as_ref()
                .filter(|v| v.job == job)
                .and_then(|v| v.current().map(|q| q.version));
            let sel = keep
                .and_then(|ver| list.iter().position(|q| q.version == ver))
                .unwrap_or(list.len().saturating_sub(1));
            app.quotes = Some(QuoteView {
                job,
                list,
                sel,
                dirty: false,
            });
        }
        Err(e) => app.error(format!("The quotes of job {job} cannot be read: {e}")),
    }
}

/// Saves the selected quote if it has changes. False if the save failed.
pub fn save(app: &mut UjiApp) -> bool {
    let Some(server) = app.server.clone() else {
        return true;
    };
    let Some(q) = app
        .quotes
        .as_ref()
        .filter(|v| v.dirty)
        .and_then(|v| v.current().cloned())
    else {
        return true;
    };
    match server.save_quote(&q) {
        Ok(saved) => {
            if let Some(v) = &mut app.quotes {
                v.list[v.sel] = saved;
                v.dirty = false;
            }
            app.info(format!("{} is saved.", q.name()));
            true
        }
        Err(e) => {
            if matches!(e, Error::Conflict { .. }) {
                app.conflict = Some(e.to_string());
            }
            app.error(format!("{} is not saved: {e}", q.name()));
            false
        }
    }
}

fn add_quote(app: &mut UjiApp, q: Quote) {
    let Some(server) = app.server.clone() else {
        return;
    };
    match server.new_quote(q) {
        Ok(q) => {
            let name = q.name();
            let job = q.job;
            load(app, job);
            if let Some(v) = &mut app.quotes {
                v.sel = v
                    .list
                    .iter()
                    .position(|x| x.version == q.version)
                    .unwrap_or(v.sel);
            }
            app.info(format!("{name} is made."));
        }
        Err(e) => app.error(format!("The quote is not made: {e}")),
    }
}

fn new_quote(app: &mut UjiApp, job: u32) {
    let shop = app.shop.clone().unwrap_or_default();
    let mut q = Quote::new(job, &shop);
    if let Some(j) = app.catalog.jobs.get(&job) {
        q.rush = j.rush;
        q.tax_exempt = app
            .catalog
            .customer(&j.customer)
            .is_some_and(|c| c.tax_exempt);
    }
    add_quote(app, q);
}

/// The PDF of the selected quote, saved in the quotes folder of the job.
fn make_pdf(app: &mut UjiApp) -> Option<(PathBuf, Vec<u8>)> {
    let server = app.server.clone()?;
    let q = app.quotes.as_ref()?.current()?.clone();
    let job = app.catalog.jobs.get(&q.job)?.clone();
    let customer = app.catalog.customer(&job.customer).cloned();
    let shop = app.shop.clone().unwrap_or_default();
    let logo = app.logo.clone();
    let bytes = build(&QuoteDoc {
        quote: &q,
        job: &job,
        customer: customer.as_ref(),
        shop: &shop,
        logo: logo.as_deref(),
    });
    let path = server.quote_pdf(q.job, q.version);
    if let Err(e) = std::fs::create_dir_all(server.quotes_folder(q.job))
        .and_then(|_| std::fs::write(&path, &bytes))
    {
        app.error(format!("{}: {e}", path.display()));
        return None;
    }
    Some((path, bytes))
}

/// Sets the status of the selected quote and saves it. Accepted also
/// makes a job in Quote status Approved.
fn set_status(app: &mut UjiApp, status: QuoteStatus, sent_to: Option<String>) {
    let Some(v) = &mut app.quotes else { return };
    let Some(q) = v.list.get_mut(v.sel) else {
        return;
    };
    q.status = status;
    match status {
        QuoteStatus::Sent => {
            q.sent_at = Some(Utc::now());
            if let Some(to) = sent_to {
                q.sent_to = to;
            }
        }
        QuoteStatus::Accepted | QuoteStatus::Declined => q.answered_at = Some(Utc::now()),
        QuoteStatus::Draft => {}
    }
    let job = q.job;
    v.dirty = true;
    if !save(app) {
        return;
    }
    if status == QuoteStatus::Accepted
        && let Some(d) = &mut app.job
        && d.job.number == job
        && d.job.status == JobStatus::Quote
    {
        d.job.status = JobStatus::Approved;
        d.dirty = true;
        app.save_job();
    }
}

fn open_send(app: &mut UjiApp) {
    let Some(q) = app.quotes.as_ref().and_then(|v| v.current()).cloned() else {
        return;
    };
    let shop = app.shop.clone().unwrap_or_default();
    let Some(job) = app.catalog.jobs.get(&q.job).cloned() else {
        return;
    };
    let customer = app.catalog.customer(&job.customer).cloned();
    let first = customer
        .as_ref()
        .map(|c| c.name.split_whitespace().next().unwrap_or("").to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "there".into());
    let total = money(q.totals().total);
    let fill = |t: &str| {
        fill_template(
            t,
            &q.name(),
            shop.shop_name.trim(),
            &first,
            job.title.trim(),
            &total,
        )
    };
    app.send = Some(SendForm {
        job: q.job,
        version: q.version,
        to: customer.map(|c| c.email).unwrap_or_default(),
        subject: fill(&shop.email_subject),
        body: fill(&shop.email_body),
        waiting: None,
        error: None,
    });
}

pub fn show(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    if app.quotes.as_ref().is_none_or(|v| v.job != job) {
        load(app, job);
    }
    let Some(v) = &app.quotes else { return };

    if v.list.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ph::RECEIPT).size(44.0).weak());
            ui.label(RichText::new("This job has no quote yet.").weak());
            ui.add_space(8.0);
            if ui
                .button(RichText::new(format!("{}  New Quote", ph::PLUS)).strong())
                .clicked()
            {
                new_quote(app, job);
            }
        });
        return;
    }

    // The versions and the commands.
    let mut select = None;
    let mut cmd_new_version = false;
    let mut cmd_save = false;
    let mut cmd_pdf = false;
    let mut cmd_send = false;
    let mut status_to: Option<QuoteStatus> = None;
    let mut cmd_invoice = false;
    let mut go_invoice = false;
    ui.horizontal_wrapped(|ui| {
        for (i, q) in v.list.iter().enumerate() {
            let text = RichText::new(format!("v{}  {}", q.version, q.status.name()));
            if ui.selectable_label(i == v.sel, text).clicked() && i != v.sel {
                select = Some(i);
            }
        }
        ui.add_space(8.0);
        if ui
            .button(format!("{}  New Version", ph::COPY))
            .on_hover_text("A new draft from this quote, for changes after it was sent.")
            .clicked()
        {
            cmd_new_version = true;
        }
    });
    let Some(q) = v.current() else { return };
    let (q_job, q_version) = (q.job, q.version);
    let editable = q.editable();
    let dirty = v.dirty;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(q.name()).heading().strong());
        let c = status_color(q.status);
        egui::Frame::new()
            .fill(c.gamma_multiply(0.25))
            .stroke(egui::Stroke::new(1.0, c))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(6, 1))
            .show(ui, |ui| ui.label(RichText::new(q.status.name()).small()));
        let local = |t: chrono::DateTime<Utc>| {
            t.with_timezone(&chrono::Local)
                .format("%b %-d %H:%M")
                .to_string()
        };
        if let Some(t) = q.sent_at {
            let to = if q.sent_to.is_empty() {
                String::new()
            } else {
                format!(" to {}", q.sent_to)
            };
            ui.label(RichText::new(format!("sent {}{to}", local(t))).weak());
        }
        if let Some(t) = q.answered_at {
            ui.label(
                RichText::new(format!("· {} {}", q.status.name().to_lowercase(), local(t))).weak(),
            );
        }
    });
    ui.horizontal_wrapped(|ui| {
        if editable {
            let save_btn = egui::Button::new(
                RichText::new(format!("{}  Save Quote", ph::FLOPPY_DISK)).strong(),
            );
            let save_btn = if dirty {
                save_btn.fill(theme::ACCENT.gamma_multiply(0.6))
            } else {
                save_btn
            };
            if ui
                .add_enabled(dirty, save_btn)
                .on_hover_text("Save the quote (Ctrl+S).")
                .clicked()
            {
                cmd_save = true;
            }
        }
        if ui
            .button(format!("{}  Open PDF", ph::FILE_PDF))
            .on_hover_text("Make the PDF for the customer, save it in the job folder and open it.")
            .clicked()
        {
            cmd_pdf = true;
        }
        if ui
            .button(RichText::new(format!("{}  Send…", ph::PAPER_PLANE_TILT)).strong())
            .on_hover_text("Email the PDF to the customer.")
            .clicked()
        {
            cmd_send = true;
        }
        ui.separator();
        if q.status == QuoteStatus::Draft
            && ui
                .button("Mark Sent")
                .on_hover_text(
                    "You gave the quote to the customer another way (printed, by text…).",
                )
                .clicked()
        {
            status_to = Some(QuoteStatus::Sent);
        }
        if q.status != QuoteStatus::Accepted
            && ui
                .button(RichText::new(format!("{}  Accepted", ph::CHECK_CIRCLE)).color(theme::OK))
                .on_hover_text("The customer said yes. A job in Quote status becomes Approved.")
                .clicked()
        {
            status_to = Some(QuoteStatus::Accepted);
        }
        if q.status != QuoteStatus::Declined
            && ui.button(format!("{}  Declined", ph::X_CIRCLE)).clicked()
        {
            status_to = Some(QuoteStatus::Declined);
        }
        if q.status == QuoteStatus::Accepted {
            ui.separator();
            let made = app
                .catalog
                .invoices_of(q.job)
                .into_iter()
                .any(|i| i.quote_version == q.version && i.cancelled_at.is_none());
            if made {
                if ui
                    .button(format!("{}  See the Invoice", ph::INVOICE))
                    .clicked()
                {
                    go_invoice = true;
                }
            } else if ui
                .button(RichText::new(format!("{}  Make Invoice", ph::INVOICE)).strong())
                .on_hover_text(
                    "An invoice with the lines and the total of this quote.                      Send it with PayPal or print it.",
                )
                .clicked()
            {
                cmd_invoice = true;
            }
        }
    });
    if !editable {
        ui.label(
            RichText::new(format!(
                "{}  This quote is {}. To change it, make a New Version.",
                ph::LOCK,
                q.status.name().to_lowercase()
            ))
            .weak(),
        );
    }
    ui.add_space(6.0);

    if let Some(i) = select {
        if save(app)
            && let Some(v) = &mut app.quotes
        {
            v.sel = i;
        }
        return;
    }
    if cmd_new_version {
        if save(app)
            && let Some(q) = app
                .quotes
                .as_ref()
                .and_then(|v| v.current())
                .map(Quote::next_version)
        {
            add_quote(app, q);
        }
        return;
    }
    if cmd_save {
        save(app);
    }
    if cmd_pdf
        && save(app)
        && let Some((path, _)) = make_pdf(app)
    {
        app.open_folder(path);
    }
    if cmd_send && save(app) {
        open_send(app);
    }
    if let Some(s) = status_to {
        set_status(app, s, None);
    }
    if cmd_invoice && save(app) {
        crate::invoices::from_quote(app, q_job, q_version);
        return;
    }
    if go_invoice {
        app.job_view = crate::app::JobView::Invoices;
        return;
    }

    editor(ui, app);
}

/// The lines, the options, the totals, the message and the terms.
fn editor(ui: &mut egui::Ui, app: &mut UjiApp) {
    let items = app
        .shop
        .as_ref()
        .map(|s| s.items.clone())
        .unwrap_or_default();
    let shop = app.shop.clone().unwrap_or_default();
    let Some(v) = &mut app.quotes else { return };
    let Some(q) = v.list.get_mut(v.sel) else {
        return;
    };
    let editable = q.editable();
    let mut changed = false;
    let totals = q.totals();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_enabled_ui(editable, |ui| {
            let mut remove = None;
            egui::Grid::new("quote_lines")
                .num_columns(9)
                .striped(true)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    for h in ["Work", "Description", "Qty", "Unit price", "Materials", "Labor h", "Tax", "Amount", ""] {
                        ui.label(RichText::new(h).small().strong());
                    }
                    ui.end_row();
                    for (i, (l, amount)) in q.lines.iter_mut().zip(&totals.lines).enumerate() {
                        egui::ComboBox::from_id_salt(("line_work", i))
                            .width(100.0)
                            .selected_text(l.work.name())
                            .show_ui(ui, |ui| {
                                for w in WorkType::ALL {
                                    changed |= ui.selectable_value(&mut l.work, w, w.name()).changed();
                                }
                            });
                        changed |= ui
                            .add_sized(
                                [280.0, ui.spacing().interact_size.y],
                                egui::TextEdit::singleline(&mut l.description).hint_text("What the customer gets"),
                            )
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut l.quantity).speed(1.0).range(0.0..=100_000.0).max_decimals(2))
                            .changed();
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut l.unit_price)
                                    .speed(0.25)
                                    .range(0.0..=1_000_000.0)
                                    .prefix("$")
                                    .fixed_decimals(2),
                            )
                            .on_hover_text("The price of one piece.")
                            .changed();
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut l.materials)
                                    .speed(0.5)
                                    .range(0.0..=1_000_000.0)
                                    .prefix("$")
                                    .fixed_decimals(2),
                            )
                            .on_hover_text(format!(
                                "The cost of the materials of this line. The markup ({}%) is added.",
                                number(q.markup)
                            ))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut l.labor_hours).speed(0.05).range(0.0..=10_000.0).max_decimals(2))
                            .on_hover_text(format!("Hours of work at {}/h.", money(q.shop_rate)))
                            .changed();
                        changed |= ui.checkbox(&mut l.taxable, "").on_hover_text("Sales tax on this line.").changed();
                        ui.label(RichText::new(money(*amount)).strong());
                        if ui.small_button(ph::TRASH).on_hover_text("Remove this line.").clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if let Some(i) = remove {
                q.lines.remove(i);
                changed = true;
            }
            ui.horizontal(|ui| {
                if ui.button(format!("{}  Add Line", ph::PLUS)).clicked() {
                    let work = q.lines.last().map_or(WorkType::Vinyl, |l| l.work);
                    q.lines.push(QuoteLine { work, ..Default::default() });
                    changed = true;
                }
                ui.menu_button(format!("{}  Add from Price List", ph::LIST_BULLETS), |ui| {
                    if items.is_empty() {
                        ui.label("The price list is empty. Add prices in Shop Settings.");
                    }
                    for item in &items {
                        let label = format!("{}  ·  {} each", item.name, money(item.unit_price));
                        if ui.button(label).clicked() {
                            q.lines.push(QuoteLine::from_item(item, 1.0));
                            changed = true;
                            ui.close();
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                changed |= ui
                    .checkbox(&mut q.rush, format!("{} Rush (+{}%)", ph::LIGHTNING, number(q.rush_percent)))
                    .changed();
                ui.add_space(12.0);
                changed |= ui
                    .checkbox(&mut q.tax_exempt, "Tax exempt")
                    .on_hover_text("No sales tax (a school, a church, a reseller with a certificate).")
                    .changed();
            });
        });

        // The totals.
        ui.add_space(8.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::Grid::new("quote_totals").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                let row = |ui: &mut egui::Ui, label: String, value: f64, strong: bool| {
                    let l = RichText::new(label);
                    let v = RichText::new(money(value));
                    if strong {
                        ui.label(l.strong().size(16.0));
                        ui.label(v.strong().size(16.0).color(theme::ACCENT));
                    } else {
                        ui.label(l);
                        ui.label(v);
                    }
                    ui.end_row();
                };
                row(ui, "Subtotal".into(), totals.subtotal, false);
                if totals.minimum_charge > 0.0 {
                    row(ui, format!("Minimum order ({})", money(q.minimum)), totals.minimum_charge, false);
                }
                if totals.rush > 0.0 {
                    row(ui, format!("Rush ({}%)", number(q.rush_percent)), totals.rush, false);
                }
                let tax_label = if q.tax_exempt {
                    "Sales tax (exempt)".to_string()
                } else {
                    format!("{} ({}%)", q.tax_label.trim(), number(q.tax_rate))
                };
                row(ui, tax_label, totals.tax, false);
                row(ui, "Total".into(), totals.total, true);
                if q.deposit_percent > 0.0 {
                    row(ui, format!("Deposit ({}%)", number(q.deposit_percent)), totals.deposit, false);
                }
            });
        });
        ui.label(
            RichText::new(format!(
                "Rates of this quote: labor {}/h · materials +{}% · minimum {} · {} {}%",
                money(q.shop_rate),
                number(q.markup),
                money(q.minimum),
                q.tax_label.trim(),
                number(q.tax_rate)
            ))
            .small()
            .weak(),
        );
        if editable && ui.small_button("Use the Current Shop Rates").clicked() {
            let fresh = Quote::new(q.job, &shop);
            q.tax_rate = fresh.tax_rate;
            q.tax_label = fresh.tax_label;
            q.shop_rate = fresh.shop_rate;
            q.markup = fresh.markup;
            q.minimum = fresh.minimum;
            q.rush_percent = fresh.rush_percent;
            q.deposit_percent = fresh.deposit_percent;
            q.valid_days = fresh.valid_days;
            changed = true;
        }

        ui.add_space(10.0);
        ui.add_enabled_ui(editable, |ui| {
            ui.label("Message to the customer (on the PDF)");
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut q.message)
                        .hint_text("For example: Price includes one proof. Shirts supplied by the customer.")
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                )
                .changed();
            egui::CollapsingHeader::new("Terms").default_open(false).show(ui, |ui| {
                changed |= ui
                    .add(egui::TextEdit::multiline(&mut q.terms).desired_rows(3).desired_width(f32::INFINITY))
                    .changed();
            });
        });
    });
    if changed {
        v.dirty = true;
    }
}

/// The Send window.
pub fn send_window(ctx: &egui::Context, app: &mut UjiApp) {
    let Some(mut f) = app.send.take() else { return };
    let mut keep = true;
    let mut go = false;
    // The answer of the mail thread.
    if let Some(rx) = &f.waiting
        && let Ok(r) = rx.try_recv()
    {
        f.waiting = None;
        match r {
            Ok(()) => {
                if app
                    .quotes
                    .as_ref()
                    .and_then(|v| v.current())
                    .is_some_and(|q| q.job == f.job && q.version == f.version)
                {
                    set_status(app, QuoteStatus::Sent, Some(f.to.trim().to_string()));
                }
                app.info(format!("The quote is sent to {}.", f.to.trim()));
                return;
            }
            Err(e) => f.error = Some(e),
        }
    }
    let shop = app.shop.clone().unwrap_or_default();
    let has_password =
        !shop.email_from.trim().is_empty() && email::password(&shop.email_from).is_some();
    let modal = egui::Modal::new(egui::Id::new("send_quote")).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.heading(format!("{}  Send {}", ph::PAPER_PLANE_TILT, shop_job::quote::quote_name(f.job, f.version)));
        ui.add_space(4.0);
        if shop.email_from.trim().is_empty() || !has_password {
            ui.label(
                RichText::new(format!(
                    "{}  Set the email account first: Shop Settings, Email (the address, and the app password on this computer).",
                    ph::WARNING
                ))
                .color(theme::LATE),
            );
        } else {
            ui.label(RichText::new(format!("From {} <{}>", shop.email_name.trim(), shop.email_from.trim())).weak());
        }
        egui::Grid::new("send_fields").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("To");
            ui.add(egui::TextEdit::singleline(&mut f.to).hint_text("customer@example.com").desired_width(420.0));
            ui.end_row();
            ui.label("Subject");
            ui.add(egui::TextEdit::singleline(&mut f.subject).desired_width(420.0));
            ui.end_row();
        });
        ui.add(egui::TextEdit::multiline(&mut f.body).desired_rows(9).desired_width(f32::INFINITY));
        ui.label(RichText::new(format!("{}  The quote PDF is attached.", ph::PAPERCLIP)).weak());
        if let Some(e) = &f.error {
            ui.label(RichText::new(format!("{}  Not sent: {e}", ph::WARNING)).color(theme::LATE));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if f.waiting.is_some() {
                ui.spinner();
                ui.label("Sending…");
            } else {
                let ok = has_password && email::addresses(&f.to).is_ok();
                if ui
                    .add_enabled(ok, egui::Button::new(RichText::new(format!("{}  Send", ph::PAPER_PLANE_TILT)).strong()))
                    .clicked()
                {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            }
        });
    });
    if modal.should_close() && f.waiting.is_none() {
        keep = false;
    }
    if go {
        f.error = None;
        match make_pdf(app) {
            Some((path, bytes)) => {
                let file = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "quote.pdf".into());
                let account = email::Account {
                    from: shop.email_from.clone(),
                    name: if shop.email_name.trim().is_empty() {
                        shop.shop_name.clone()
                    } else {
                        shop.email_name.clone()
                    },
                    host: shop.smtp_host.clone(),
                    port: shop.smtp_port,
                };
                let msg = email::Outgoing {
                    to: f.to.clone(),
                    subject: f.subject.clone(),
                    body: f.body.clone(),
                    attachment: Some((file, bytes)),
                };
                f.waiting = Some(email::send_in_background(account, msg, ctx.clone()));
            }
            None => f.error = Some("the PDF could not be made".into()),
        }
    }
    if keep {
        app.send = Some(f);
    }
}

#[cfg(test)]
pub fn tests_new_quote(app: &mut UjiApp, job: u32) {
    new_quote(app, job);
}

#[cfg(test)]
pub fn tests_make_pdf(app: &mut UjiApp) -> Option<PathBuf> {
    make_pdf(app).map(|(p, _)| p)
}

#[cfg(test)]
pub fn tests_accept(app: &mut UjiApp) {
    set_status(app, QuoteStatus::Accepted, None);
}

#[cfg(test)]
pub fn tests_open_send(app: &mut UjiApp) {
    open_send(app);
}
