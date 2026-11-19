//! The Shop Settings window: the shop, the logo, prices and tax, the price
//! list, the email account and PayPal. They are on the job server, so every
//! computer uses the same prices. Only the email password is on each
//! computer (Windows Credential Manager), and so is the PayPal secret.

use std::sync::mpsc::Receiver;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::quote::{PriceItem, ShopSettings, money};
use shop_job::{Error, WorkType};

use crate::app::UjiApp;
use crate::email;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Shop,
    Prices,
    PriceList,
    Machines,
    Email,
    PayPal,
}

pub struct ShopDraft {
    s: ShopSettings,
    dirty: bool,
    page: Page,
    password: String,
    test_to: String,
    test: Option<Receiver<Result<(), String>>>,
    test_result: Option<Result<(), String>>,
    pp_secret: String,
    pp_test: Option<Receiver<Result<(), String>>>,
    pp_result: Option<Result<(), String>>,
}

impl ShopDraft {
    pub fn new(s: ShopSettings) -> Self {
        let test_to = s.email.clone();
        ShopDraft {
            s,
            dirty: false,
            page: Page::Shop,
            password: String::new(),
            test_to,
            test: None,
            test_result: None,
            pp_secret: String::new(),
            pp_test: None,
            pp_result: None,
        }
    }
}

/// Reads the shop settings and the logo from the server.
pub fn load(app: &mut UjiApp) {
    let Some(server) = app.server.clone() else {
        return;
    };
    match server.load_settings() {
        Ok(s) => app.shop = Some(s),
        Err(e) => app.error(format!("The shop settings cannot be read: {e}")),
    }
    app.logo = server.logo_file().and_then(|p| std::fs::read(p).ok());
    app.logo_texture = None;
}

fn money_field(ui: &mut egui::Ui, v: &mut f64) -> bool {
    ui.add(
        egui::DragValue::new(v)
            .speed(0.25)
            .range(0.0..=1_000_000.0)
            .prefix("$")
            .fixed_decimals(2),
    )
    .changed()
}

fn percent_field(ui: &mut egui::Ui, v: &mut f64) -> bool {
    ui.add(
        egui::DragValue::new(v)
            .speed(0.05)
            .range(0.0..=1000.0)
            .suffix("%")
            .max_decimals(3),
    )
    .changed()
}

fn logo_preview(ui: &mut egui::Ui, app: &mut UjiApp) {
    if app.logo_texture.is_none()
        && let Some(bytes) = &app.logo
        && let Ok(img) = image::load_from_memory(bytes)
    {
        let img = img.into_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        );
        app.logo_texture = Some(ui.ctx().load_texture(
            "shop_logo",
            ci,
            egui::TextureOptions::LINEAR,
        ));
    }
    match &app.logo_texture {
        Some(t) => {
            let size = t.size_vec2();
            let scale = (320.0 / size.x).min(90.0 / size.y).min(1.0);
            egui::Frame::new()
                .fill(egui::Color32::WHITE)
                .inner_margin(6)
                .corner_radius(4.0)
                .show(ui, |ui| {
                    ui.add(egui::Image::new(t).fit_to_exact_size(size * scale));
                });
        }
        None => {
            ui.label(RichText::new("No logo yet. The quotes show the shop name.").weak());
        }
    }
}

pub fn window(ctx: &egui::Context, app: &mut UjiApp) {
    let Some(mut d) = app.shop_draft.take() else {
        return;
    };
    let mut open = true;
    let mut save = false;
    let mut pick_logo = false;
    let mut start_test = false;
    if let Some(rx) = &d.test
        && let Ok(r) = rx.try_recv()
    {
        d.test = None;
        d.test_result = Some(r);
    }
    if let Some(rx) = &d.pp_test
        && let Ok(r) = rx.try_recv()
    {
        d.pp_test = None;
        d.pp_result = Some(r);
    }
    let mut start_pp_test = false;
    egui::Window::new(format!("{}  Shop Settings", ph::STOREFRONT))
        .open(&mut open)
        .default_width(620.0)
        .default_height(520.0)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (p, name) in [
                    (Page::Shop, "Shop"),
                    (Page::Prices, "Prices and Tax"),
                    (Page::PriceList, "Price List"),
                    (Page::Machines, "Machines"),
                    (Page::Email, "Email"),
                    (Page::PayPal, "PayPal"),
                ] {
                    ui.selectable_value(&mut d.page, p, name);
                }
            });
            ui.label(
                RichText::new("These settings are on the job server: all computers of the shop use them.")
                    .small()
                    .weak(),
            );
            ui.separator();
            let s = &mut d.s;
            let mut changed = false;
            egui::ScrollArea::vertical().max_height(430.0).show(ui, |ui| match d.page {
                Page::Shop => {
                    egui::Grid::new("shop_fields").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                        ui.label("Shop name");
                        changed |= ui.add(egui::TextEdit::singleline(&mut s.shop_name).desired_width(360.0)).changed();
                        ui.end_row();
                        ui.label("Address");
                        changed |= ui
                            .add(egui::TextEdit::multiline(&mut s.address).desired_rows(2).desired_width(360.0))
                            .changed();
                        ui.end_row();
                        for (label, v) in [("Phone", &mut s.phone), ("Email", &mut s.email), ("Website", &mut s.website)] {
                            ui.label(label);
                            changed |= ui.add(egui::TextEdit::singleline(v).desired_width(360.0)).changed();
                            ui.end_row();
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(RichText::new("Logo (on quotes and sheets)").strong());
                    logo_preview(ui, app);
                    if ui
                        .button(format!("{}  Choose Logo…", ph::IMAGE))
                        .on_hover_text("A PNG file. A wide logo with a clear background is best.")
                        .clicked()
                    {
                        pick_logo = true;
                    }
                }
                Page::Prices => {
                    egui::Grid::new("price_fields").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                        ui.label("Labor rate (per hour)");
                        changed |= money_field(ui, &mut s.shop_rate);
                        ui.end_row();
                        ui.label("Markup on materials");
                        changed |= percent_field(ui, &mut s.markup);
                        ui.end_row();
                        ui.label("Minimum order");
                        changed |= money_field(ui, &mut s.minimum);
                        ui.end_row();
                        ui.label("Rush");
                        changed |= percent_field(ui, &mut s.rush_percent);
                        ui.end_row();
                        ui.label("Deposit on approval");
                        changed |= percent_field(ui, &mut s.deposit_percent);
                        ui.end_row();
                        ui.label("Quote valid for (days)");
                        changed |= ui.add(egui::DragValue::new(&mut s.valid_days).range(1..=365)).changed();
                        ui.end_row();
                        ui.label("Sales tax");
                        changed |= percent_field(ui, &mut s.tax_rate);
                        ui.end_row();
                        ui.label("Tax name on quotes");
                        changed |= ui.add(egui::TextEdit::singleline(&mut s.tax_label).desired_width(260.0)).changed();
                        ui.end_row();
                    });
                    ui.label(
                        RichText::new(
                            "Salina, KS 67401: 9.25% (Kansas 6.5% + Saline County 1.5% + Salina 1.25%). Some addresses \
                             also have a special district tax. Check the rate of the shop address with the Kansas \
                             Department of Revenue rate lookup, and ask your accountant which work is taxable.",
                        )
                        .small()
                        .weak(),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new("Terms (on each new quote)").strong());
                    changed |= ui
                        .add(egui::TextEdit::multiline(&mut s.terms).desired_rows(4).desired_width(f32::INFINITY))
                        .changed();
                    ui.label(
                        RichText::new("Old quotes keep the rates and terms they were made with.").small().weak(),
                    );
                }
                Page::PriceList => {
                    ui.label("Things you sell often. In a quote: Add from Price List.");
                    let mut remove = None;
                    egui::Grid::new("price_items").num_columns(7).striped(true).spacing([8.0, 6.0]).show(ui, |ui| {
                        for h in ["Name", "Work", "Price each", "Materials each", "Labor h each", "Tax", ""] {
                            ui.label(RichText::new(h).small().strong());
                        }
                        ui.end_row();
                        for (i, it) in s.items.iter_mut().enumerate() {
                            changed |= ui.add(egui::TextEdit::singleline(&mut it.name).desired_width(200.0)).changed();
                            egui::ComboBox::from_id_salt(("item_work", i))
                                .width(100.0)
                                .selected_text(it.work.name())
                                .show_ui(ui, |ui| {
                                    for w in WorkType::ALL {
                                        changed |= ui.selectable_value(&mut it.work, w, w.name()).changed();
                                    }
                                });
                            changed |= money_field(ui, &mut it.unit_price);
                            changed |= money_field(ui, &mut it.materials);
                            changed |= ui
                                .add(egui::DragValue::new(&mut it.labor_hours).speed(0.01).range(0.0..=100.0).max_decimals(3))
                                .changed();
                            changed |= ui.checkbox(&mut it.taxable, "").changed();
                            if ui.small_button(ph::TRASH).clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                    if let Some(i) = remove {
                        s.items.remove(i);
                        changed = true;
                    }
                    if ui.button(format!("{}  Add Price", ph::PLUS)).clicked() {
                        s.items.push(PriceItem {
                            taxable: true,
                            ..Default::default()
                        });
                        changed = true;
                    }
                    if !s.items.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "Example: a line of 10 of the first price is {} before tax.",
                                money(
                                    shop_job::Quote::new(0, s)
                                        .line_total(&shop_job::QuoteLine::from_item(&s.items[0], 10.0))
                                )
                            ))
                            .small()
                            .weak(),
                        );
                    }
                }
                Page::Machines => {
                    ui.label("The machines of the shop. A part of a job names its machine, and the sheets can be printed for one machine.");
                    let mut remove = None;
                    egui::Grid::new("machines").num_columns(3).striped(true).spacing([8.0, 6.0]).show(ui, |ui| {
                        for h in ["Name", "Work", ""] {
                            ui.label(RichText::new(h).small().strong());
                        }
                        ui.end_row();
                        for (i, m) in s.machines.iter_mut().enumerate() {
                            changed |= ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(240.0)).changed();
                            egui::ComboBox::from_id_salt(("machine_work", i))
                                .width(110.0)
                                .selected_text(m.work.name())
                                .show_ui(ui, |ui| {
                                    for w in WorkType::ALL {
                                        changed |= ui.selectable_value(&mut m.work, w, w.name()).changed();
                                    }
                                });
                            if ui.small_button(ph::TRASH).clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                    if let Some(i) = remove {
                        s.machines.remove(i);
                        changed = true;
                    }
                    if ui.button(format!("{}  Add Machine", ph::PLUS)).clicked() {
                        s.machines.push(shop_job::Machine::default());
                        changed = true;
                    }
                }
                Page::Email => {
                    egui::Grid::new("email_fields").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                        ui.label("Send from (address)");
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut s.email_from)
                                    .hint_text("invoicing@yourshop.com")
                                    .desired_width(300.0),
                            )
                            .changed();
                        ui.end_row();
                        ui.label("Name the customer sees");
                        changed |= ui.add(egui::TextEdit::singleline(&mut s.email_name).desired_width(300.0)).changed();
                        ui.end_row();
                        ui.label("Mail server");
                        ui.horizontal(|ui| {
                            changed |= ui.add(egui::TextEdit::singleline(&mut s.smtp_host).desired_width(200.0)).changed();
                            ui.label("port");
                            changed |= ui.add(egui::DragValue::new(&mut s.smtp_port).range(1..=65535)).changed();
                        });
                        ui.end_row();
                        ui.label("Subject");
                        changed |= ui.add(egui::TextEdit::singleline(&mut s.email_subject).desired_width(360.0)).changed();
                        ui.end_row();
                    });
                    ui.label("Message");
                    changed |= ui
                        .add(egui::TextEdit::multiline(&mut s.email_body).desired_rows(6).desired_width(f32::INFINITY))
                        .changed();
                    ui.label(
                        RichText::new("{customer}, {quote}, {job}, {total} and {shop} are replaced in each email.")
                            .small()
                            .weak(),
                    );
                    ui.separator();
                    ui.label(RichText::new(format!("{}  Password on this computer", ph::KEY)).strong());
                    ui.label(
                        RichText::new(
                            "For Gmail (Google Workspace): turn on 2-Step Verification for the sending account, then make \
                             an app password at myaccount.google.com/apppasswords and paste it here. It is saved in \
                             Windows Credential Manager on this computer only. Do this once on each computer.",
                        )
                        .small(),
                    );
                    let saved = email::password(&s.email_from).is_some();
                    ui.horizontal(|ui| {
                        if saved {
                            ui.label(RichText::new(format!("{}  A password is saved.", ph::CHECK_CIRCLE)).color(theme::OK));
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut d.password)
                                .password(true)
                                .hint_text("abcd efgh ijkl mnop")
                                .desired_width(180.0),
                        );
                        if ui
                            .add_enabled(
                                !d.password.trim().is_empty() && !s.email_from.trim().is_empty(),
                                egui::Button::new("Save Password"),
                            )
                            .clicked()
                        {
                            match email::set_password(&s.email_from, &d.password) {
                                Ok(()) => d.test_result = None,
                                Err(e) => d.test_result = Some(Err(e)),
                            }
                            d.password.clear();
                        }
                        if saved && ui.button("Remove").clicked() {
                            email::clear_password(&s.email_from);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Send a test to");
                        ui.add(egui::TextEdit::singleline(&mut d.test_to).desired_width(220.0));
                        if d.test.is_some() {
                            ui.spinner();
                        } else if ui.add_enabled(saved, egui::Button::new("Send Test")).clicked() {
                            start_test = true;
                        }
                    });
                    match &d.test_result {
                        Some(Ok(())) => {
                            ui.label(RichText::new(format!("{}  The test email is sent.", ph::CHECK_CIRCLE)).color(theme::OK));
                        }
                        Some(Err(e)) => {
                            ui.label(RichText::new(format!("{}  {e}", ph::WARNING)).color(theme::LATE));
                        }
                        None => {}
                    }
                }
                Page::PayPal => {
                    ui.label(
                        RichText::new(
                            "Uji-Bridge makes the invoice at PayPal and PayPal emails it with a Pay button. \
                             Set up once: log in at developer.paypal.com with the shop's PayPal business \
                             account, Apps & Credentials, Create App (type Merchant). Copy its Client ID \
                             here and its Secret below. Sandbox apps give test money; turn on Live with the \
                             Live app for real invoices.",
                        )
                        .small(),
                    );
                    ui.add_space(4.0);
                    egui::Grid::new("paypal_fields").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                        ui.label("Client ID");
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut s.paypal_client_id).desired_width(380.0))
                            .changed();
                        ui.end_row();
                        ui.label("Money");
                        ui.horizontal(|ui| {
                            changed |= ui.radio_value(&mut s.paypal_live, false, "Sandbox (test)").changed();
                            changed |= ui.radio_value(&mut s.paypal_live, true, "Live (real money)").changed();
                        });
                        ui.end_row();
                        ui.label("Invoices are due");
                        ui.horizontal(|ui| {
                            changed |= ui
                                .add(egui::DragValue::new(&mut s.invoice_due_days).range(0..=120).suffix(" days"))
                                .changed();
                            ui.label(
                                RichText::new(if s.invoice_due_days == 0 { "on receipt" } else { "after sending" })
                                    .weak(),
                            );
                        });
                        ui.end_row();
                        ui.label("Deposit");
                        changed |= ui
                            .checkbox(&mut s.invoice_deposit, "The customer can pay the deposit first, the rest later")
                            .changed();
                        ui.end_row();
                        ui.label("Pay link");
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut s.pay_link)
                                    .hint_text("https://paypal.me/yourshop (optional)")
                                    .desired_width(380.0),
                            )
                            .on_hover_text(
                                "Printed with a scan code on invoices that are not at PayPal. \
                                 It can go on the website too.",
                            )
                            .changed();
                        ui.end_row();
                    });
                    ui.separator();
                    ui.label(RichText::new(format!("{}  Secret on this computer", ph::KEY)).strong());
                    ui.label(
                        RichText::new(
                            "Saved in Windows Credential Manager on this computer only. Do this once on each \
                             computer that sends invoices.",
                        )
                        .small(),
                    );
                    let saved = crate::paypal::secret(&s.paypal_client_id).is_some();
                    ui.horizontal(|ui| {
                        if saved {
                            ui.label(RichText::new(format!("{}  A secret is saved.", ph::CHECK_CIRCLE)).color(theme::OK));
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut d.pp_secret)
                                .password(true)
                                .hint_text("Secret")
                                .desired_width(220.0),
                        );
                        if ui
                            .add_enabled(
                                !d.pp_secret.trim().is_empty() && !s.paypal_client_id.trim().is_empty(),
                                egui::Button::new("Save Secret"),
                            )
                            .clicked()
                        {
                            d.pp_result = crate::paypal::set_secret(&s.paypal_client_id, &d.pp_secret).err().map(Err);
                            d.pp_secret.clear();
                        }
                        if saved && ui.button("Remove").clicked() {
                            crate::paypal::clear_secret(&s.paypal_client_id);
                        }
                    });
                    ui.horizontal(|ui| {
                        if d.pp_test.is_some() {
                            ui.spinner();
                            ui.label("Asking PayPal…");
                        } else if ui
                            .add_enabled(saved, egui::Button::new(format!("{}  Test Connection", ph::PLUGS_CONNECTED)))
                            .clicked()
                        {
                            start_pp_test = true;
                        }
                    });
                    match &d.pp_result {
                        Some(Ok(())) => {
                            ui.label(
                                RichText::new(format!("{}  PayPal accepts the Client ID and the secret.", ph::CHECK_CIRCLE))
                                    .color(theme::OK),
                            );
                        }
                        Some(Err(e)) => {
                            ui.label(RichText::new(format!("{}  {e}", ph::WARNING)).color(theme::LATE));
                        }
                        None => {}
                    }
                }
            });
            if changed {
                d.dirty = true;
            }
            ui.separator();
            ui.horizontal(|ui| {
                let btn = egui::Button::new(RichText::new(format!("{}  Save Settings", ph::FLOPPY_DISK)).strong());
                let btn = if d.dirty { btn.fill(theme::ACCENT.gamma_multiply(0.6)) } else { btn };
                if ui.add_enabled(d.dirty, btn).clicked() {
                    save = true;
                }
                if d.dirty {
                    ui.label(RichText::new("Not saved").italics().weak());
                }
            });
        });
    if start_pp_test {
        let (tx, rx) = std::sync::mpsc::channel();
        let shop = d.s.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let r = crate::paypal::client_for(&shop).and_then(|mut c| c.test());
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
        d.pp_result = None;
        d.pp_test = Some(rx);
    }
    if start_test {
        let s = &d.s;
        let account = email::Account {
            from: s.email_from.clone(),
            name: if s.email_name.trim().is_empty() {
                s.shop_name.clone()
            } else {
                s.email_name.clone()
            },
            host: s.smtp_host.clone(),
            port: s.smtp_port,
        };
        let msg = email::Outgoing {
            to: d.test_to.clone(),
            subject: format!("Uji-Bridge test from {}", s.shop_name.trim()),
            body: "This is a test email from Uji-Bridge. The email settings work.".into(),
            attachment: None,
        };
        d.test_result = None;
        d.test = Some(email::send_in_background(account, msg, ctx.clone()));
    }
    if pick_logo
        && let Some(server) = app.server.clone()
        && let Some(p) = rfd::FileDialog::new()
            .add_filter("PNG picture", &["png"])
            .pick_file()
    {
        match image::open(&p) {
            Ok(_) => match server.set_logo(&p) {
                Ok(()) => {
                    load(app);
                    app.info("The logo is saved on the job server.");
                }
                Err(e) => app.error(format!("The logo is not saved: {e}")),
            },
            Err(e) => app.error(format!(
                "{} is not a picture that Uji-Bridge can read: {e}",
                p.display()
            )),
        }
    }
    if save && let Some(server) = app.server.clone() {
        match server.save_settings(&d.s) {
            Ok(s) => {
                d.s = s.clone();
                d.dirty = false;
                app.shop = Some(s);
                app.info("The shop settings are saved.");
            }
            Err(e) => {
                let hint = if matches!(e, Error::Conflict { .. }) {
                    " Close this window and open it again to load the new settings."
                } else {
                    ""
                };
                app.error(format!("The shop settings are not saved: {e}{hint}"));
            }
        }
    }
    if open {
        app.shop_draft = Some(d);
    } else if d.dirty {
        app.error("The shop settings were closed without Save; the changes are lost.");
    }
}

#[cfg(test)]
pub fn tests_show_every_page(app: &mut UjiApp, mut frames: impl FnMut(&mut UjiApp)) {
    for page in [
        Page::Shop,
        Page::Prices,
        Page::PriceList,
        Page::Machines,
        Page::Email,
        Page::PayPal,
    ] {
        if let Some(d) = &mut app.shop_draft {
            d.page = page;
            d.s.items.push(PriceItem {
                name: "DTF transfer".into(),
                work: WorkType::Dtf,
                unit_price: 6.0,
                taxable: true,
                ..Default::default()
            });
        }
        frames(app);
    }
}
