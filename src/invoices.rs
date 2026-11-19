//! The Invoices page of a job: make an invoice from a quote, send it with
//! PayPal (PayPal emails it with a Pay button), print it, record payments
//! taken in the shop, and see what is paid.
//!
//! PayPal calls run on a thread of their own ([`Work`]); they write the
//! invoice on the job server themselves, so a slow answer never stops the
//! window and a closed window loses nothing.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use chrono::{Local, Utc};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::invoice::{InvoiceLine, PayMethod};
use shop_job::quote::{ShopSettings, money, number};
use shop_job::text::parse_date;
use shop_job::{Customer, Error, Invoice, InvoiceState, JobServer, Payment};

use crate::app::{JobView, UjiApp};
use crate::invoice_pdf::{InvoiceDoc, build, pay_url};
use crate::paypal::{self, Client};
use crate::theme;

/// How often the window asks PayPal about unpaid invoices.
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

/// The invoices of the open job.
pub struct InvoiceView {
    pub job: u32,
    /// The number of the selected invoice.
    pub sel: u32,
    /// A changed copy of the selected draft.
    pub draft: Option<Invoice>,
    pub due_text: String,
}

/// A PayPal call that runs on a thread.
pub struct Work {
    pub what: String,
    rx: Receiver<Result<String, String>>,
}

pub enum Dialog {
    Send(SendForm),
    Pay(PayForm),
    Cancel { job: u32, number: u32 },
}

pub struct SendForm {
    job: u32,
    number: u32,
    to: String,
    subject: String,
    note: String,
    deposit: bool,
}

pub struct PayForm {
    job: u32,
    number: u32,
    amount: f64,
    method: PayMethod,
    date_text: String,
    note: String,
}

pub fn state_color(s: InvoiceState) -> egui::Color32 {
    match s {
        InvoiceState::Draft => egui::Color32::from_rgb(140, 140, 150),
        InvoiceState::Sent => crate::requests::ORANGE,
        InvoiceState::PartlyPaid => egui::Color32::from_rgb(82, 150, 242),
        InvoiceState::Paid => theme::OK,
        InvoiceState::Cancelled => egui::Color32::from_rgb(110, 110, 118),
    }
}

fn chip(ui: &mut egui::Ui, s: InvoiceState) {
    let c = state_color(s);
    egui::Frame::new()
        .fill(c.gamma_multiply(0.25))
        .stroke(egui::Stroke::new(1.0, c))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(RichText::new(s.name()).small()));
}

// ---------- the work on a thread ----------

fn spawn(
    app: &mut UjiApp,
    what: &str,
    f: impl FnOnce() -> Result<String, String> + Send + 'static,
) {
    if app.paypal_work.is_some() {
        app.error("Wait: PayPal is still working on the last step.");
        return;
    }
    let (tx, rx) = mpsc::channel();
    let ctx = app.ctx().clone();
    std::thread::spawn(move || {
        let _ = tx.send(f());
        ctx.request_repaint();
    });
    app.paypal_work = Some(Work {
        what: what.to_string(),
        rx,
    });
}

/// Each frame: the answer of a PayPal call, and the check for payments
/// every 10 minutes.
pub fn poll(app: &mut UjiApp) {
    if let Some(w) = &app.paypal_work
        && let Ok(r) = w.rx.try_recv()
    {
        app.paypal_work = None;
        match r {
            Ok(text) if text.is_empty() => {}
            Ok(text) => app.info(text),
            Err(e) => app.error(e),
        }
        app.refresh_now();
    }
    if cfg!(test) || app.paypal_work.is_some() {
        return;
    }
    let due = app
        .paypal_checked
        .is_none_or(|t| t.elapsed() >= CHECK_EVERY);
    if due {
        app.paypal_checked = Some(Instant::now());
        check(app, None, true);
    }
}

fn err(e: Error) -> String {
    e.to_string()
}

/// Asks PayPal about the invoices that are not paid yet (all of them, or
/// those of one job). `quiet`: no message if nothing changed.
pub fn check(app: &mut UjiApp, job: Option<u32>, quiet: bool) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let shop = app.shop.clone().unwrap_or_default();
    let list: Vec<(u32, u32)> = app
        .catalog
        .invoices
        .values()
        .filter(|i| job.is_none_or(|j| i.job == j))
        .filter(|i| {
            i.cancelled_at.is_none()
                && i.paypal.as_ref().is_some_and(|l| {
                    l.sandbox != shop.paypal_live && !matches!(l.status.as_str(), "DRAFT")
                })
                && (i.balance() > 0.0 || job.is_some())
        })
        .map(|i| (i.job, i.number))
        .collect();
    if list.is_empty() {
        if !quiet {
            app.info("No invoice of this job is at PayPal.");
        }
        return;
    }
    let mut client = match paypal::client_for(&shop) {
        Ok(c) => c,
        Err(e) => {
            if !quiet {
                app.error(e);
            }
            return;
        }
    };
    spawn(app, "Checking PayPal…", move || {
        let mut came = 0.0;
        let mut changed = 0;
        for (j, n) in list {
            let mut inv = server.load_invoice(j, n).map_err(err)?;
            let Some(id) = inv.paypal.as_ref().map(|l| l.id.clone()) else {
                continue;
            };
            let r = client.fetch(&id)?;
            let before = inv.paid();
            if paypal::merge(&mut inv, &r) {
                server.save_invoice(&inv).map_err(err)?;
                changed += 1;
                came += inv.paid() - before;
            }
        }
        Ok(if came > 0.0 {
            format!("PayPal: {} came in.", money(came))
        } else if changed > 0 {
            "PayPal: the invoices are up to date.".into()
        } else if quiet {
            String::new()
        } else {
            "PayPal: nothing new.".into()
        })
    });
}

// ---------- records ----------

/// The invoices of `job` from the catalog, with the changed draft.
fn list(app: &UjiApp, job: u32) -> Vec<Invoice> {
    let draft = app
        .invoices
        .as_ref()
        .filter(|v| v.job == job)
        .and_then(|v| v.draft.clone());
    app.catalog
        .invoices_of(job)
        .into_iter()
        .map(|i| match &draft {
            Some(d) if d.number == i.number => d.clone(),
            _ => i.clone(),
        })
        .collect()
}

fn current(app: &UjiApp, job: u32) -> Option<Invoice> {
    let sel = app.invoices.as_ref().filter(|v| v.job == job)?.sel;
    list(app, job).into_iter().find(|i| i.number == sel)
}

fn select(app: &mut UjiApp, job: u32, number: u32) {
    let due_text = app
        .catalog
        .invoices
        .get(&(job, number))
        .and_then(|i| i.due)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    app.invoices = Some(InvoiceView {
        job,
        sel: number,
        draft: None,
        due_text,
    });
}

/// Saves the changed draft. False if the save failed.
pub fn save(app: &mut UjiApp) -> bool {
    let Some(server) = app.server.clone() else {
        return true;
    };
    let Some(d) = app.invoices.as_ref().and_then(|v| v.draft.clone()) else {
        return true;
    };
    match server.save_invoice(&d) {
        Ok(saved) => {
            app.catalog
                .invoices
                .insert((saved.job, saved.number), saved.clone());
            if let Some(v) = &mut app.invoices {
                v.draft = None;
            }
            app.info(format!("{} is saved.", saved.name()));
            app.refresh_now();
            true
        }
        Err(e) => {
            if matches!(e, Error::Conflict { .. }) {
                app.conflict = Some(e.to_string());
            }
            app.error(format!("{} is not saved: {e}", d.name()));
            false
        }
    }
}

fn add(app: &mut UjiApp, inv: Invoice) {
    let Some(server) = app.server.clone() else {
        return;
    };
    match server.new_invoice(inv) {
        Ok(inv) => {
            let (job, n) = (inv.job, inv.number);
            app.info(format!("{} is made.", inv.name()));
            app.catalog.invoices.insert((job, n), inv);
            select(app, job, n);
            app.job_view = JobView::Invoices;
            app.refresh_now();
        }
        Err(e) => app.error(format!("The invoice is not made: {e}")),
    }
}

/// Makes an invoice from a quote of the open job.
pub fn from_quote(app: &mut UjiApp, job: u32, version: u32) {
    if !save(app) {
        return;
    }
    let Some(server) = app.server.clone() else {
        return;
    };
    let quotes = match server.load_quotes(job) {
        Ok(q) => q,
        Err(e) => return app.error(format!("The quotes cannot be read: {e}")),
    };
    let Some(q) = quotes.into_iter().find(|q| q.version == version) else {
        return;
    };
    let customer = app
        .catalog
        .jobs
        .get(&job)
        .map(|j| j.customer.clone())
        .unwrap_or_default();
    add(app, Invoice::from_quote(&q, &customer));
}

/// An empty invoice (a walk-in sale without a quote).
fn blank(app: &mut UjiApp, job: u32) {
    if !save(app) {
        return;
    }
    let shop = app.shop.clone().unwrap_or_default();
    let customer = app
        .catalog
        .jobs
        .get(&job)
        .map(|j| j.customer.clone())
        .unwrap_or_default();
    let exempt = app
        .catalog
        .customer(&customer)
        .is_some_and(|c| c.tax_exempt);
    let title = app
        .catalog
        .jobs
        .get(&job)
        .map(|j| j.title.trim().to_string())
        .unwrap_or_default();
    add(
        app,
        Invoice {
            job,
            customer,
            lines: vec![InvoiceLine {
                description: title,
                ..Default::default()
            }],
            tax_exempt: exempt,
            tax_rate: shop.tax_rate,
            tax_label: shop.tax_label.clone(),
            ..Default::default()
        },
    );
}

/// The PDF of an invoice, saved in the job folder.
fn make_pdf(app: &mut UjiApp, inv: &Invoice) -> Option<PathBuf> {
    let server = app.server.clone()?;
    let job = app.catalog.jobs.get(&inv.job)?.clone();
    let customer = app.catalog.customer(&job.customer).cloned();
    let shop = app.shop.clone().unwrap_or_default();
    let logo = app.logo.clone();
    let bytes = build(&InvoiceDoc {
        invoice: inv,
        job: &job,
        customer: customer.as_ref(),
        shop: &shop,
        logo: logo.as_deref(),
    });
    let path = server.invoice_pdf(inv.job, inv.number);
    if let Err(e) = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, &bytes))
    {
        app.error(format!("{}: {e}", path.display()));
        return None;
    }
    Some(path)
}

/// Saves a change on the newest copy of an invoice.
fn change(app: &mut UjiApp, job: u32, number: u32, f: impl FnOnce(&mut Invoice)) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let r = server.load_invoice(job, number).and_then(|mut inv| {
        f(&mut inv);
        server.save_invoice(&inv)
    });
    match r {
        Ok(inv) => {
            app.catalog.invoices.insert((job, number), inv);
            app.refresh_now();
        }
        Err(e) => app.error(format!("The invoice is not saved: {e}")),
    }
}

// ---------- PayPal steps ----------

#[allow(clippy::too_many_arguments)]
fn send_with_paypal(
    server: &JobServer,
    client: &mut Client,
    shop: &ShopSettings,
    customer: Option<&Customer>,
    job: u32,
    number: u32,
    to: &str,
    subject: &str,
    note: &str,
) -> Result<String, String> {
    let mut inv = server.load_invoice(job, number).map_err(err)?;
    let today = Local::now().date_naive();
    if inv.paypal.is_none() {
        if inv.due.is_none() {
            inv.due = paypal::due_date(shop, today);
        }
        let body = paypal::invoice_body(&inv, customer, to, shop, today);
        let check = paypal::body_total(&body);
        if (check - inv.total()).abs() > 0.004 {
            return Err(format!(
                "the PayPal lines make {} but the invoice is {}; nothing was sent",
                money(check),
                money(inv.total())
            ));
        }
        let link = client.create(&body)?;
        inv.paypal = Some(link);
        // Keep the PayPal id at once, so a second try does not make it again.
        inv = server.save_invoice(&inv).map_err(err)?;
    }
    let id = inv
        .paypal
        .as_ref()
        .map(|l| l.id.clone())
        .unwrap_or_default();
    client.send(&id, subject, note)?;
    inv.sent_at = Some(Utc::now());
    inv.sent_to = to.trim().to_string();
    if let Ok(r) = client.fetch(&id) {
        paypal::merge(&mut inv, &r);
    }
    let inv = server.save_invoice(&inv).map_err(err)?;
    Ok(format!(
        "{} is sent with PayPal to {}.",
        inv.name(),
        to.trim()
    ))
}

fn open_send(app: &mut UjiApp, inv: &Invoice) {
    let shop = app.shop.clone().unwrap_or_default();
    let customer = app.catalog.customer(&inv.customer).cloned();
    let job_title = app
        .catalog
        .jobs
        .get(&inv.job)
        .map(|j| j.title.trim().to_string())
        .unwrap_or_default();
    let subject = format!(
        "Invoice {} from {}{}",
        inv.paypal_number(),
        shop.shop_name.trim(),
        if job_title.is_empty() {
            String::new()
        } else {
            format!(": {job_title}")
        }
    );
    app.invoice_dialog = Some(Dialog::Send(SendForm {
        job: inv.job,
        number: inv.number,
        to: customer.map(|c| c.email).unwrap_or_default(),
        subject,
        note: String::new(),
        deposit: shop.invoice_deposit,
    }));
}

fn open_pay(app: &mut UjiApp, inv: &Invoice) {
    app.invoice_dialog = Some(Dialog::Pay(PayForm {
        job: inv.job,
        number: inv.number,
        amount: inv.balance(),
        method: PayMethod::Cash,
        date_text: "today".into(),
        note: String::new(),
    }));
}

fn record_payment(app: &mut UjiApp, f: &PayForm) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let inv = match server.load_invoice(f.job, f.number) {
        Ok(i) => i,
        Err(e) => return app.error(format!("The payment is not recorded: {e}")),
    };
    let p = Payment {
        date: parse_date(&f.date_text, UjiApp::today()),
        amount: shop_job::quote::cents(f.amount),
        method: f.method,
        note: f.note.trim().to_string(),
        by: server.computer().to_string(),
        paypal_id: String::new(),
    };
    let at_paypal = inv
        .paypal
        .as_ref()
        .filter(|l| l.status != "DRAFT")
        .map(|l| l.id.clone());
    let (job, number) = (f.job, f.number);
    match at_paypal {
        Some(id) => {
            let shop = app.shop.clone().unwrap_or_default();
            let mut client = match paypal::client_for(&shop) {
                Ok(c) => c,
                Err(e) => return app.error(format!("The payment is not recorded: {e}")),
            };
            spawn(app, "Recording the payment at PayPal…", move || {
                let mut p = p;
                p.paypal_id = client.record_payment(&id, &p)?;
                let amount = p.amount;
                let inv = server.add_payment(job, number, p).map_err(err)?;
                Ok(format!(
                    "{} paid on {} (PayPal knows it too). Still owed: {}.",
                    money(amount),
                    inv.name(),
                    money(inv.balance())
                ))
            });
        }
        None => match server.add_payment(job, number, p) {
            Ok(inv) => {
                app.info(format!(
                    "The payment is recorded on {}. Still owed: {}.",
                    inv.name(),
                    money(inv.balance())
                ));
                app.catalog.invoices.insert((job, number), inv);
                app.refresh_now();
            }
            Err(e) => app.error(format!("The payment is not recorded: {e}")),
        },
    }
}

fn cancel(app: &mut UjiApp, job: u32, number: u32) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let inv = match server.load_invoice(job, number) {
        Ok(i) => i,
        Err(e) => return app.error(format!("The invoice cannot be read: {e}")),
    };
    match inv.paypal.clone() {
        Some(link) => {
            let shop = app.shop.clone().unwrap_or_default();
            let mut client = match paypal::client_for(&shop) {
                Ok(c) => c,
                Err(e) => return app.error(e),
            };
            spawn(app, "Cancelling at PayPal…", move || {
                let mut inv = server.load_invoice(job, number).map_err(err)?;
                let text = if link.status == "DRAFT" {
                    // Never sent: take it off PayPal, it is a draft again.
                    client.delete(&link.id)?;
                    inv.paypal = None;
                    format!("{} is off PayPal and can change again.", inv.name())
                } else {
                    client.cancel(&link.id)?;
                    inv.cancelled_at = Some(Utc::now());
                    if let Some(l) = &mut inv.paypal {
                        l.status = "CANCELLED".into();
                    }
                    format!("{} is cancelled; PayPal told the customer.", inv.name())
                };
                server.save_invoice(&inv).map_err(err)?;
                Ok(text)
            });
        }
        None => {
            change(app, job, number, |i| i.cancelled_at = Some(Utc::now()));
            app.info(format!("{} is cancelled.", inv.name()));
        }
    }
}

// ---------- the page ----------

pub fn show(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    if app.invoices.as_ref().is_none_or(|v| v.job != job) {
        let last = app.catalog.invoices_of(job).last().map_or(0, |i| i.number);
        select(app, job, last);
    }
    let all = list(app, job);
    let quotes: Vec<(u32, &'static str)> = app
        .quotes
        .as_ref()
        .filter(|v| v.job == job)
        .map(|v| {
            v.list
                .iter()
                .rev()
                .map(|q| (q.version, q.status.name()))
                .collect()
        })
        .unwrap_or_default();
    if app.quotes.as_ref().is_none_or(|v| v.job != job) {
        crate::quotes::load(app, job);
    }
    let mut make_from: Option<u32> = None;
    let mut make_blank = false;
    let new_menu = |ui: &mut egui::Ui, make_from: &mut Option<u32>, make_blank: &mut bool| {
        for (v, status) in &quotes {
            if ui
                .button(format!(
                    "From {} ({})",
                    shop_job::quote::quote_name(job, *v),
                    status.to_lowercase()
                ))
                .clicked()
            {
                *make_from = Some(*v);
                ui.close();
            }
        }
        if ui
            .button("Empty invoice")
            .on_hover_text("A sale without a quote: type the lines.")
            .clicked()
        {
            *make_blank = true;
            ui.close();
        }
    };

    if all.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ph::INVOICE).size(44.0).weak());
            ui.label(RichText::new("This job has no invoice yet.").weak());
            ui.add_space(8.0);
            ui.menu_button(
                RichText::new(format!("{}  New Invoice", ph::PLUS)).strong(),
                |ui| new_menu(ui, &mut make_from, &mut make_blank),
            );
            if quotes.is_empty() {
                ui.label(
                    RichText::new("Tip: make the quote first; the invoice gets its lines.")
                        .small()
                        .weak(),
                );
            }
        });
        if let Some(v) = make_from {
            from_quote(app, job, v);
        }
        if make_blank {
            blank(app, job);
        }
        return;
    }

    let sel = app.invoices.as_ref().map_or(0, |v| v.sel);
    let Some(inv) = all.iter().find(|i| i.number == sel).or(all.last()).cloned() else {
        return;
    };
    let dirty = app.invoices.as_ref().is_some_and(|v| v.draft.is_some());
    let shop = app.shop.clone().unwrap_or_default();
    let paypal_ready = paypal::ready(&shop);
    let busy = app.paypal_work.as_ref().map(|w| w.what.clone());

    // The invoices and New.
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        for i in &all {
            let text = RichText::new(format!("{}  {}", i.name(), i.state().name()));
            if ui.selectable_label(i.number == inv.number, text).clicked() && i.number != inv.number
            {
                pick = Some(i.number);
            }
        }
        ui.add_space(8.0);
        ui.menu_button(format!("{}  New Invoice", ph::PLUS), |ui| {
            new_menu(ui, &mut make_from, &mut make_blank)
        });
    });

    // The heading and the money.
    let state = inv.state();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(inv.name()).heading().strong());
        chip(ui, state);
        if inv.quote_version > 0 {
            ui.label(
                RichText::new(format!(
                    "from {}",
                    shop_job::quote::quote_name(inv.job, inv.quote_version)
                ))
                .weak(),
            );
        }
        if let Some(l) = &inv.paypal {
            let text = format!(
                "{}  PayPal {}{}",
                ph::PAYPAL_LOGO,
                l.status.to_lowercase().replace('_', " "),
                if l.sandbox {
                    " (sandbox: test money)"
                } else {
                    ""
                }
            );
            ui.label(RichText::new(text).weak());
        }
        if let Some(t) = inv.sent_at {
            let to = if inv.sent_to.is_empty() {
                String::new()
            } else {
                format!(" to {}", inv.sent_to)
            };
            ui.label(
                RichText::new(format!(
                    "sent {}{to}",
                    t.with_timezone(&Local).format("%b %-d %H:%M")
                ))
                .weak(),
            );
        }
    });
    ui.horizontal_wrapped(|ui| {
        let big = |ui: &mut egui::Ui, label: &str, v: f64, c: Option<egui::Color32>| {
            ui.label(RichText::new(label).weak());
            let t = RichText::new(money(v)).strong().size(17.0);
            ui.label(match c {
                Some(c) => t.color(c),
                None => t,
            });
            ui.add_space(14.0);
        };
        big(ui, "Total", inv.total(), None);
        big(ui, "Paid", inv.paid(), Some(theme::OK));
        let owed_color = if inv.balance() > 0.0 {
            crate::requests::ORANGE
        } else {
            theme::OK
        };
        big(ui, "Owed", inv.balance(), Some(owed_color));
        if let Some(d) = inv.due {
            let late = d < UjiApp::today() && inv.balance() > 0.0 && state != InvoiceState::Draft;
            let t = RichText::new(format!("{}  due {}", ph::CALENDAR, d.format("%b %-d")));
            ui.label(if late { t.color(theme::LATE) } else { t.weak() });
        }
    });

    // The commands.
    let mut cmd_save = false;
    let mut cmd_pdf = false;
    let mut cmd_send = false;
    let mut cmd_mark_sent = false;
    let mut cmd_pay = false;
    let mut cmd_check = false;
    let mut cmd_cancel = false;
    let mut cmd_open: Option<String> = None;
    let editable = inv.editable();
    ui.horizontal_wrapped(|ui| {
        if editable {
            let b = egui::Button::new(
                RichText::new(format!("{}  Save Invoice", ph::FLOPPY_DISK)).strong(),
            );
            let b = if dirty {
                b.fill(theme::ACCENT.gamma_multiply(0.6))
            } else {
                b
            };
            if ui
                .add_enabled(dirty, b)
                .on_hover_text("Save the invoice (Ctrl+S).")
                .clicked()
            {
                cmd_save = true;
            }
        }
        let open_state = !matches!(state, InvoiceState::Paid | InvoiceState::Cancelled);
        let can_send = open_state && inv.total() > 0.0 && busy.is_none();
        if (inv.paypal.is_none() || inv.paypal.as_ref().is_some_and(|l| l.status == "DRAFT"))
            && open_state
        {
            let resp = ui
                .add_enabled(
                    can_send,
                    egui::Button::new(
                        RichText::new(format!("{}  Send with PayPal…", ph::PAYPAL_LOGO)).strong(),
                    ),
                )
                .on_hover_text(
                    "PayPal emails the invoice to the customer with a Pay button \
                     (card or PayPal) and tells Uji-Bridge when it is paid.",
                );
            if resp.clicked() {
                cmd_send = true;
            }
        }
        if ui
            .button(format!("{}  Open PDF", ph::FILE_PDF))
            .on_hover_text(
                "The invoice to print or hand over, with a code to pay by phone. \
                 It is saved in the job folder.",
            )
            .clicked()
        {
            cmd_pdf = true;
        }
        if state == InvoiceState::Draft
            && inv.paypal.is_none()
            && ui
                .button("Mark Sent")
                .on_hover_text("You gave the invoice another way (printed, by email yourself).")
                .clicked()
        {
            cmd_mark_sent = true;
        }
        ui.separator();
        if inv.balance() > 0.0
            && state != InvoiceState::Cancelled
            && ui
                .add_enabled(
                    busy.is_none(),
                    egui::Button::new(
                        RichText::new(format!("{}  Record Payment…", ph::HAND_COINS))
                            .color(theme::OK),
                    ),
                )
                .on_hover_text("Cash, check or card taken in the shop.")
                .clicked()
        {
            cmd_pay = true;
        }
        if let Some(l) = &inv.paypal {
            if ui
                .add_enabled(
                    busy.is_none() && paypal_ready,
                    egui::Button::new(format!("{}  Check PayPal", ph::ARROWS_CLOCKWISE)),
                )
                .on_hover_text("Ask PayPal now if it is paid (it is asked every 10 minutes too).")
                .clicked()
            {
                cmd_check = true;
            }
            let url = if l.invoicer_url.is_empty() {
                l.payer_url.clone()
            } else {
                l.invoicer_url.clone()
            };
            if !url.is_empty()
                && ui
                    .button(format!("{}  Open in PayPal", ph::ARROW_SQUARE_OUT))
                    .clicked()
            {
                cmd_open = Some(url);
            }
            if !l.payer_url.is_empty()
                && ui
                    .button(format!("{}  Copy Pay Link", ph::LINK))
                    .on_hover_text("The page where the customer pays, to paste in a text or email.")
                    .clicked()
            {
                ui.ctx().copy_text(l.payer_url.clone());
            }
        }
        if state != InvoiceState::Cancelled && state != InvoiceState::Paid {
            ui.menu_button(ph::DOTS_THREE_VERTICAL, |ui| {
                if ui
                    .add_enabled(
                        busy.is_none(),
                        egui::Button::new(format!("{}  Cancel Invoice…", ph::X_CIRCLE)),
                    )
                    .clicked()
                {
                    cmd_cancel = true;
                    ui.close();
                }
            });
        }
    });
    if let Some(what) = &busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(what);
        });
    }
    if !paypal_ready && inv.paypal.is_none() && state != InvoiceState::Cancelled {
        ui.label(
            RichText::new(format!(
                "{}  To send with PayPal, set up PayPal once: Shop Settings, PayPal.",
                ph::INFO
            ))
            .small()
            .weak(),
        );
    } else if inv.paypal.is_some() && !editable && state == InvoiceState::Draft {
        ui.label(
            RichText::new(format!(
                "{}  This invoice is at PayPal but not sent yet. Send it, or Cancel to change it.",
                ph::INFO
            ))
            .small()
            .weak(),
        );
    }
    ui.add_space(6.0);

    // Act on the clicks (after the drawing of the buttons).
    if let Some(n) = pick {
        if save(app) {
            select(app, job, n);
        }
        return;
    }
    if let Some(v) = make_from {
        from_quote(app, job, v);
        return;
    }
    if make_blank {
        blank(app, job);
        return;
    }
    if cmd_save {
        save(app);
    }
    if cmd_pdf && save(app) {
        let fresh = current(app, job).unwrap_or(inv.clone());
        if let Some(p) = make_pdf(app, &fresh) {
            app.open_folder(p);
        }
    }
    if cmd_send && save(app) {
        open_send(app, &inv);
    }
    if cmd_mark_sent && save(app) {
        change(app, job, inv.number, |i| {
            i.sent_at = Some(Utc::now());
            i.sent_to = "given in the shop".into();
        });
    }
    if cmd_pay && save(app) {
        open_pay(app, &inv);
    }
    if cmd_check {
        check(app, Some(job), false);
    }
    if cmd_cancel && save(app) {
        app.invoice_dialog = Some(Dialog::Cancel {
            job,
            number: inv.number,
        });
    }
    if let Some(url) = cmd_open {
        app.open_url(&url);
    }

    editor(ui, app, inv);
}

/// The lines, the totals, the dates and the payments.
fn editor(ui: &mut egui::Ui, app: &mut UjiApp, inv: Invoice) {
    let editable = inv.editable();
    let mut d = inv;
    let mut changed = false;
    let mut due_text = app
        .invoices
        .as_ref()
        .map(|v| v.due_text.clone())
        .unwrap_or_default();
    let today = UjiApp::today();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_enabled_ui(editable, |ui| {
                let mut remove = None;
                egui::Grid::new("invoice_lines")
                    .num_columns(6)
                    .striped(true)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        for h in ["Description", "Qty", "Unit price", "Tax", "Amount", ""] {
                            ui.label(RichText::new(h).small().strong());
                        }
                        ui.end_row();
                        for (i, l) in d.lines.iter_mut().enumerate() {
                            changed |= ui
                                .add_sized(
                                    [360.0, ui.spacing().interact_size.y],
                                    egui::TextEdit::singleline(&mut l.description),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut l.quantity)
                                        .speed(1.0)
                                        .range(0.0..=100_000.0)
                                        .max_decimals(2),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut l.unit_price)
                                        .speed(0.25)
                                        .range(-1_000_000.0..=1_000_000.0)
                                        .prefix("$")
                                        .fixed_decimals(2),
                                )
                                .changed();
                            changed |= ui.checkbox(&mut l.taxable, "").changed();
                            ui.label(RichText::new(money(l.amount())).strong());
                            if ui
                                .small_button(ph::TRASH)
                                .on_hover_text("Remove this line.")
                                .clicked()
                            {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                if let Some(i) = remove {
                    d.lines.remove(i);
                    changed = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(format!("{}  Add Line", ph::PLUS)).clicked() {
                        d.lines.push(InvoiceLine::default());
                        changed = true;
                    }
                    ui.add_space(12.0);
                    changed |= ui
                        .checkbox(&mut d.tax_exempt, "Tax exempt")
                        .on_hover_text("No sales tax.")
                        .changed();
                });
            });

            ui.add_space(8.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::Grid::new("invoice_totals")
                    .num_columns(2)
                    .spacing([24.0, 4.0])
                    .show(ui, |ui| {
                        let row = |ui: &mut egui::Ui, l: String, v: f64, strong: bool| {
                            if strong {
                                ui.label(RichText::new(l).strong().size(16.0));
                                ui.label(
                                    RichText::new(money(v))
                                        .strong()
                                        .size(16.0)
                                        .color(theme::ACCENT),
                                );
                            } else {
                                ui.label(l);
                                ui.label(money(v));
                            }
                            ui.end_row();
                        };
                        row(ui, "Subtotal".into(), d.subtotal(), false);
                        let tax_label = if d.tax_exempt {
                            "Sales tax (exempt)".to_string()
                        } else {
                            format!("{} ({}%)", d.tax_label.trim(), number(d.tax_rate))
                        };
                        row(
                            ui,
                            tax_label,
                            if d.tax_exempt { 0.0 } else { d.tax },
                            false,
                        );
                        row(ui, "Total".into(), d.total(), true);
                        if d.deposit_percent > 0.0 {
                            row(
                                ui,
                                format!("Deposit ({}%)", number(d.deposit_percent)),
                                d.deposit(),
                                false,
                            );
                        }
                    });
            });

            ui.add_space(8.0);
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Due");
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut due_text)
                            .hint_text("on receipt, or 11/30, +14…")
                            .desired_width(160.0),
                    );
                    if r.changed() {
                        let new = if due_text.trim().is_empty() {
                            None
                        } else {
                            parse_date(&due_text, today)
                        };
                        if new != d.due && (new.is_some() || due_text.trim().is_empty()) {
                            d.due = new;
                            changed = true;
                        }
                    }
                    if let Some(due) = d.due {
                        ui.label(RichText::new(due.format("%a %b %-d, %Y").to_string()).weak());
                    } else {
                        ui.label(RichText::new("on receipt").weak());
                    }
                    ui.add_space(12.0);
                    ui.label("Deposit %");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut d.deposit_percent)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        )
                        .on_hover_text(
                            "PayPal lets the customer pay this part first. 0: the whole amount at once.",
                        )
                        .changed();
                });
                ui.label("Message to the customer");
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut d.message)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                egui::CollapsingHeader::new("Terms")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::multiline(&mut d.terms)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY),
                            )
                            .changed();
                    });
            });

            // The payments.
            ui.add_space(10.0);
            ui.label(RichText::new(format!("{}  Payments", ph::HAND_COINS)).strong());
            if d.payments.is_empty() {
                ui.label(RichText::new("No payment yet.").weak());
            } else {
                egui::Grid::new("invoice_payments")
                    .num_columns(5)
                    .striped(true)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for p in &d.payments {
                            ui.label(
                                p.date
                                    .map(|x| x.format("%b %-d, %Y").to_string())
                                    .unwrap_or_default(),
                            );
                            let t = RichText::new(money(p.amount)).strong();
                            ui.label(if p.amount < 0.0 {
                                t.color(theme::LATE)
                            } else {
                                t.color(theme::OK)
                            });
                            ui.label(p.method.name());
                            ui.label(RichText::new(&p.note).weak());
                            ui.label(RichText::new(&p.by).small().weak());
                            ui.end_row();
                        }
                    });
            }
            if let Some(url) = pay_url(&d, &app.shop.clone().unwrap_or_default())
                && d.balance() > 0.0
            {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{}  Pay link: {url}", ph::LINK))
                        .small()
                        .weak(),
                );
            }
        });
    if let Some(v) = &mut app.invoices {
        v.due_text = due_text;
        if changed {
            d.update_tax();
            v.draft = Some(d);
        }
    }
}

/// The windows of the page: Send with PayPal, Record Payment, Cancel.
pub fn window(ctx: &egui::Context, app: &mut UjiApp) {
    let Some(dialog) = app.invoice_dialog.take() else {
        return;
    };
    match dialog {
        Dialog::Send(mut f) => {
            let shop = app.shop.clone().unwrap_or_default();
            let ready = paypal::ready(&shop);
            let mut keep = true;
            let mut go = false;
            let inv = app.catalog.invoices.get(&(f.job, f.number)).cloned();
            let m = egui::Modal::new(egui::Id::new("send_invoice")).show(ctx, |ui| {
                ui.set_width(520.0);
                ui.heading(format!(
                    "{}  Send {} with PayPal",
                    ph::PAYPAL_LOGO,
                    shop_job::invoice::invoice_name(f.job, f.number)
                ));
                if !shop.paypal_live {
                    ui.label(
                        RichText::new(format!(
                            "{}  Sandbox: this is a test with test money. Turn on Live in Shop Settings, PayPal for real invoices.",
                            ph::WARNING
                        ))
                        .color(crate::requests::ORANGE),
                    );
                }
                if !ready {
                    ui.label(
                        RichText::new(format!(
                            "{}  Set up PayPal first: Shop Settings, PayPal (the Client ID, and the secret on this computer).",
                            ph::WARNING
                        ))
                        .color(theme::LATE),
                    );
                }
                egui::Grid::new("send_inv").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("To");
                    ui.add(egui::TextEdit::singleline(&mut f.to).hint_text("customer@example.com").desired_width(400.0));
                    ui.end_row();
                    ui.label("Subject");
                    ui.add(egui::TextEdit::singleline(&mut f.subject).desired_width(400.0));
                    ui.end_row();
                });
                ui.label("Note in the email (optional)");
                ui.add(egui::TextEdit::multiline(&mut f.note).desired_rows(3).desired_width(f32::INFINITY));
                if let Some(inv) = &inv {
                    if inv.paypal.is_none() && inv.deposit_percent > 0.0 {
                        ui.checkbox(
                            &mut f.deposit,
                            format!(
                                "The customer can pay the deposit first ({} of {})",
                                money(inv.deposit()),
                                money(inv.total())
                            ),
                        );
                    }
                    ui.label(
                        RichText::new(format!(
                            "PayPal emails the invoice ({}) with a Pay button. The customer pays by card or PayPal; no account is needed.",
                            money(inv.total())
                        ))
                        .small()
                        .weak(),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ok = ready && crate::email::addresses(&f.to).is_ok();
                    if ui
                        .add_enabled(ok, egui::Button::new(RichText::new(format!("{}  Send", ph::PAPER_PLANE_TILT)).strong()))
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
            if m.should_close() {
                keep = false;
            }
            if go {
                let Some(server) = app.server.clone() else {
                    return;
                };
                let mut client = match paypal::client_for(&shop) {
                    Ok(c) => c,
                    Err(e) => return app.error(e),
                };
                let customer = inv
                    .as_ref()
                    .and_then(|i| app.catalog.customer(&i.customer).cloned());
                let shop = ShopSettings {
                    invoice_deposit: f.deposit,
                    ..shop
                };
                let SendForm {
                    job,
                    number,
                    to,
                    subject,
                    note,
                    ..
                } = f;
                spawn(app, "Sending with PayPal…", move || {
                    send_with_paypal(
                        &server,
                        &mut client,
                        &shop,
                        customer.as_ref(),
                        job,
                        number,
                        &to,
                        &subject,
                        &note,
                    )
                });
                return;
            }
            if keep {
                app.invoice_dialog = Some(Dialog::Send(f));
            }
        }
        Dialog::Pay(mut f) => {
            let mut keep = true;
            let mut go = false;
            let inv = app.catalog.invoices.get(&(f.job, f.number)).cloned();
            let date = parse_date(&f.date_text, UjiApp::today());
            let m = egui::Modal::new(egui::Id::new("record_payment")).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading(format!("{}  Record a Payment", ph::HAND_COINS));
                if let Some(inv) = &inv {
                    ui.label(
                        RichText::new(format!("{} · owed {}", inv.name(), money(inv.balance())))
                            .weak(),
                    );
                }
                egui::Grid::new("pay_fields")
                    .num_columns(2)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Amount");
                        ui.add(
                            egui::DragValue::new(&mut f.amount)
                                .speed(0.5)
                                .range(0.0..=1_000_000.0)
                                .prefix("$")
                                .fixed_decimals(2),
                        );
                        ui.end_row();
                        ui.label("How");
                        ui.horizontal_wrapped(|ui| {
                            for m in PayMethod::IN_SHOP {
                                ui.selectable_value(&mut f.method, m, m.name());
                            }
                        });
                        ui.end_row();
                        ui.label("Date");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut f.date_text).desired_width(110.0),
                            );
                            match date {
                                Some(d) => ui
                                    .label(RichText::new(d.format("%a %b %-d").to_string()).weak()),
                                None => ui.label(RichText::new("not a date").color(theme::LATE)),
                            };
                        });
                        ui.end_row();
                        ui.label("Note");
                        ui.add(
                            egui::TextEdit::singleline(&mut f.note)
                                .hint_text("check #1234")
                                .desired_width(260.0),
                        );
                        ui.end_row();
                    });
                if inv
                    .as_ref()
                    .is_some_and(|i| i.paypal.as_ref().is_some_and(|l| l.status != "DRAFT"))
                {
                    ui.label(
                        RichText::new(
                            "It is recorded at PayPal too, so the PayPal invoice shows it.",
                        )
                        .small()
                        .weak(),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            f.amount > 0.0 && date.is_some(),
                            egui::Button::new(
                                RichText::new(format!("{}  Record", ph::CHECK)).strong(),
                            ),
                        )
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
            if m.should_close() {
                keep = false;
            }
            if go {
                record_payment(app, &f);
                return;
            }
            if keep {
                app.invoice_dialog = Some(Dialog::Pay(f));
            }
        }
        Dialog::Cancel { job, number } => {
            let mut keep = true;
            let inv = app.catalog.invoices.get(&(job, number)).cloned();
            let mut go = false;
            let m = egui::Modal::new(egui::Id::new("cancel_invoice")).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading(format!("{}  Cancel {}?", ph::X_CIRCLE, shop_job::invoice::invoice_name(job, number)));
                let text = match inv.as_ref().and_then(|i| i.paypal.as_ref()) {
                    Some(l) if l.status == "DRAFT" => {
                        "It was not sent. It is taken off PayPal and you can change it again."
                    }
                    Some(_) => "PayPal cancels it and tells the customer. The customer cannot pay it any more.",
                    None => "The invoice stays in the list as Cancelled.",
                };
                ui.label(text);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Cancel the Invoice").color(theme::LATE)).clicked() {
                        go = true;
                    }
                    if ui.button("Keep It").clicked() {
                        keep = false;
                    }
                });
            });
            if m.should_close() {
                keep = false;
            }
            if go {
                cancel(app, job, number);
                return;
            }
            if keep {
                app.invoice_dialog = Some(Dialog::Cancel { job, number });
            }
        }
    }
}

#[cfg(test)]
pub fn tests_record_payment(app: &mut UjiApp, job: u32, number: u32, amount: f64) {
    record_payment(
        app,
        &PayForm {
            job,
            number,
            amount,
            method: PayMethod::Cash,
            date_text: "today".into(),
            note: String::new(),
        },
    );
}

#[cfg(test)]
pub fn tests_send(
    server: &JobServer,
    client: &mut Client,
    job: u32,
    number: u32,
) -> Result<String, String> {
    send_with_paypal(
        server,
        client,
        &ShopSettings::default(),
        None,
        job,
        number,
        "ana@example.com",
        "Invoice",
        "",
    )
}

#[cfg(test)]
pub fn tests_open_pay_and_send(app: &mut UjiApp, job: u32) {
    if let Some(inv) = current(app, job) {
        open_pay(app, &inv);
    }
}

#[cfg(test)]
pub fn tests_open_send(app: &mut UjiApp, job: u32) {
    if let Some(inv) = current(app, job) {
        open_send(app, &inv);
    }
}

#[cfg(test)]
pub fn tests_cancel(app: &mut UjiApp, job: u32, number: u32) {
    cancel(app, job, number);
}
