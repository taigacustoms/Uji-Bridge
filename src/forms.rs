//! The small windows: New Job, New Customer, and the customer picker.

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::text::{date_text, parse_date};
use shop_job::{Catalog, Customer, Job};

use crate::app::{Tab, UjiApp};
use crate::list::{self, Row, Span};
use crate::theme;

#[derive(Default)]
pub struct Forms {
    new_job: Option<NewJob>,
    new_customer: Option<NewCustomer>,
    pick: Option<Pick>,
}

struct NewJob {
    customer: Option<String>,
    query: String,
    title: String,
    due_text: String,
    rush: bool,
    focus: bool,
}

struct NewCustomer {
    c: Customer,
    /// Where the new customer goes.
    target: Target,
    focus: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Open it in the Customers tab.
    Tab,
    /// The New Job window that is open.
    NewJob,
    /// The open job.
    OpenJob,
}

struct Pick {
    query: String,
    focus: bool,
}

impl Forms {
    pub fn new_job(&mut self, customer: Option<String>) {
        self.new_job = Some(NewJob {
            customer,
            query: String::new(),
            title: String::new(),
            due_text: String::new(),
            rush: false,
            focus: true,
        });
    }

    pub fn new_customer(&mut self, name: Option<String>) {
        self.new_customer = Some(NewCustomer {
            c: Customer::new(name.as_deref().unwrap_or_default()),
            target: Target::Tab,
            focus: true,
        });
    }

    /// Choose another customer for the open job.
    pub fn pick_customer(&mut self, _current: Option<String>) {
        self.pick = Some(Pick {
            query: String::new(),
            focus: true,
        });
    }
}

/// A search field and the customers that match. Returns the clicked
/// customer, and true if the user wants a new customer.
fn customer_search(
    ui: &mut egui::Ui,
    catalog: &Catalog,
    query: &mut String,
    focus: &mut bool,
) -> (Option<String>, bool) {
    let r = ui.add(
        egui::TextEdit::singleline(query)
            .hint_text(format!(
                "{}  Name, company, phone or email",
                ph::MAGNIFYING_GLASS
            ))
            .desired_width(f32::INFINITY),
    );
    if *focus {
        r.request_focus();
        *focus = false;
    }
    let found = catalog.find_customers(query);
    let mut picked = None;
    egui::ScrollArea::vertical()
        .max_height(220.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if found.is_empty() {
                ui.label(RichText::new("No customer matches.").weak());
            }
            for c in found.iter().take(50) {
                let row = Row {
                    top: vec![Span::plain(c.display_name())],
                    top_right: Some(Span::weak(c.contact().to_string())),
                    ..Default::default()
                };
                if list::show(ui, &row, false).clicked() {
                    picked = Some(c.id.clone());
                }
            }
        });
    // Enter takes the first match.
    if picked.is_none()
        && r.lost_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter))
        && let Some(c) = found.first()
    {
        picked = Some(c.id.clone());
    }
    let text = query.trim();
    let label = if text.is_empty() {
        format!("{}  New Customer…", ph::USER_PLUS)
    } else {
        format!("{}  Add \"{text}\" as a New Customer…", ph::USER_PLUS)
    };
    let add = ui.button(label).clicked();
    (picked, add)
}

pub fn show(ctx: &egui::Context, app: &mut UjiApp) {
    let today = UjiApp::today();

    // New Job.
    if let Some(mut f) = app.forms.new_job.take() {
        let mut keep = true;
        let mut make = false;
        let mut add_customer = None;
        let mut reorder = None;
        let repeat_items = f
            .customer
            .clone()
            .map(|id| crate::repeat::items(app, &id))
            .unwrap_or_default();
        let modal = egui::Modal::new(egui::Id::new("new_job")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(format!("{}  New Job", ph::CLIPBOARD_TEXT));
            ui.add_space(6.0);
            ui.label(RichText::new("Customer").strong());
            match f
                .customer
                .as_deref()
                .and_then(|id| app.catalog.customer(id))
            {
                Some(c) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(c.display_name()).size(16.0));
                        if ui.small_button("Change").clicked() {
                            f.customer = None;
                            f.focus = true;
                        }
                    });
                    if !repeat_items.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Same as before? Reorder a repeat item:").weak());
                        ui.horizontal_wrapped(|ui| {
                            for it in &repeat_items {
                                if ui
                                    .button(format!("{}  {}", ph::ARROWS_CLOCKWISE, it.title))
                                    .on_hover_text(crate::repeat::summary(it))
                                    .clicked()
                                {
                                    reorder = Some(it.clone());
                                }
                            }
                        });
                    }
                }
                None => {
                    let (picked, add) =
                        customer_search(ui, &app.catalog, &mut f.query, &mut f.focus);
                    if let Some(id) = picked {
                        f.customer = Some(id);
                    }
                    if add {
                        add_customer = Some(f.query.trim().to_string());
                    }
                }
            }
            ui.add_space(8.0);
            egui::Grid::new("new_job_fields")
                .num_columns(2)
                .spacing([10.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Title");
                    ui.add(
                        egui::TextEdit::singleline(&mut f.title)
                            .hint_text("For example: Team shirts, front and back")
                            .desired_width(320.0),
                    );
                    ui.end_row();
                    ui.label("Due");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut f.due_text)
                                .hint_text("11/20, fri, +3")
                                .desired_width(110.0),
                        );
                        let t = f.due_text.trim();
                        if !t.is_empty() {
                            match parse_date(t, today) {
                                Some(d) => ui.label(RichText::new(date_text(d, today)).weak()),
                                None => ui.label(RichText::new("Not a date").color(theme::LATE)),
                            };
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut f.rush, format!("{} Rush", ph::LIGHTNING));
                    ui.end_row();
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let date_ok =
                    f.due_text.trim().is_empty() || parse_date(&f.due_text, today).is_some();
                let ready = f.customer.is_some() && date_ok;
                if ui
                    .add_enabled(
                        ready,
                        egui::Button::new(
                            RichText::new(format!("{}  Make Job", ph::PLUS)).strong(),
                        ),
                    )
                    .on_disabled_hover_text("Choose the customer first.")
                    .clicked()
                {
                    make = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if modal.should_close() && app.forms.new_customer.is_none() {
            keep = false;
        }
        if let Some(it) = reorder {
            keep = false;
            crate::repeat::open_reorder(app, it);
        }
        if let Some(name) = add_customer {
            app.forms.new_customer = Some(NewCustomer {
                c: Customer::new(&name),
                target: Target::NewJob,
                focus: true,
            });
        }
        if make && let Some(customer) = f.customer.clone() {
            let mut job = Job::new(&customer, &f.title);
            job.due = parse_date(&f.due_text, today);
            job.rush = f.rush;
            if app.create_job(job).is_some() {
                app.tab = Tab::Jobs;
                keep = false;
            }
        }
        if keep {
            app.forms.new_job = Some(f);
        }
    }

    // New Customer.
    if let Some(mut f) = app.forms.new_customer.take() {
        let mut keep = true;
        let mut add = false;
        let modal = egui::Modal::new(egui::Id::new("new_customer")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.heading(format!("{}  New Customer", ph::USER_PLUS));
            ui.label(RichText::new("Only the name is necessary.").weak());
            ui.add_space(6.0);
            egui::Grid::new("new_customer_fields")
                .num_columns(2)
                .spacing([10.0, 8.0])
                .show(ui, |ui| {
                    let fields: [(&str, &mut String, &str); 4] = [
                        ("Name", &mut f.c.name, "First and last name"),
                        ("Company", &mut f.c.company, "If it is a business"),
                        ("Phone", &mut f.c.phone, ""),
                        ("Email", &mut f.c.email, ""),
                    ];
                    for (i, (label, value, hint)) in fields.into_iter().enumerate() {
                        ui.label(label);
                        let r = ui.add(
                            egui::TextEdit::singleline(value)
                                .hint_text(hint)
                                .desired_width(260.0),
                        );
                        if i == 0 && f.focus {
                            r.request_focus();
                            f.focus = false;
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            let ready = !f.c.name.trim().is_empty() || !f.c.company.trim().is_empty();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        ready,
                        egui::Button::new(
                            RichText::new(format!("{}  Add Customer", ph::USER_PLUS)).strong(),
                        ),
                    )
                    .clicked()
                {
                    add = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
            if ready && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add = true;
            }
        });
        if modal.should_close() {
            keep = false;
        }
        if add {
            let mut c = f.c.clone();
            for s in [&mut c.name, &mut c.company, &mut c.phone, &mut c.email] {
                *s = s.trim().to_string();
            }
            if let Some(c) = app.create_customer(c) {
                keep = false;
                match f.target {
                    Target::NewJob => {
                        if let Some(j) = &mut app.forms.new_job {
                            j.customer = Some(c.id);
                        }
                    }
                    Target::OpenJob => {
                        if let Some(d) = &mut app.job {
                            d.job.customer = c.id;
                            d.dirty = true;
                        }
                    }
                    Target::Tab => app.go_to_customer(&c.id),
                }
            }
        }
        if keep {
            app.forms.new_customer = Some(f);
        }
    }

    // The customer of the open job.
    if let Some(mut f) = app.forms.pick.take() {
        let mut keep = true;
        let mut picked = None;
        let mut add = None;
        let modal = egui::Modal::new(egui::Id::new("pick_customer")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(format!("{}  Customer of the Job", ph::USERS));
            ui.add_space(6.0);
            let (p, a) = customer_search(ui, &app.catalog, &mut f.query, &mut f.focus);
            picked = p;
            if a {
                add = Some(f.query.trim().to_string());
            }
            ui.add_space(6.0);
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        if modal.should_close() {
            keep = false;
        }
        if let Some(id) = picked {
            if let Some(d) = &mut app.job
                && d.job.customer != id
            {
                d.job.customer = id;
                d.dirty = true;
            }
            keep = false;
        }
        if let Some(name) = add {
            // Add the customer; it becomes the customer of the open job.
            app.forms.new_customer = Some(NewCustomer {
                c: Customer::new(&name),
                target: Target::OpenJob,
                focus: true,
            });
            keep = false;
        }
        if keep {
            app.forms.pick = Some(f);
        }
    }
}
