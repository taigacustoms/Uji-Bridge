//! The window: the top bar with the tabs, the job and customer screens, the
//! status bar, and the state they share.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};
use egui_phosphor::regular as ph;
use shop_job::catalog::JobFilter;
use shop_job::{Catalog, Customer, Error, Job, JobServer};

use crate::settings::{self, Settings};
use crate::sync::{Msg, Sync};
use crate::theme;

/// What to open at the start (from the command line).
#[derive(Debug, Clone, Default)]
pub struct Start {
    pub job: Option<u32>,
    pub page: Option<JobView>,
    pub shop_settings: bool,
}

/// The page of the open job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobView {
    Details,
    Parts,
    Mockups,
    Quotes,
    Invoices,
    Files,
    Notes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Jobs,
    Customers,
}

/// A job that the user changes; it goes to the server on Save.
pub struct JobDraft {
    pub job: Job,
    /// The due date as the user types it.
    pub due_text: String,
    pub dirty: bool,
}

impl JobDraft {
    pub fn new(job: Job) -> Self {
        let due_text = job
            .due
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        JobDraft {
            job,
            due_text,
            dirty: false,
        }
    }
}

/// A customer that the user changes; it goes to the server on Save.
pub struct CustomerDraft {
    pub customer: Customer,
    pub dirty: bool,
}

/// A short message in the status bar.
pub struct Note {
    pub text: String,
    pub error: bool,
    at: Instant,
}

pub struct UjiApp {
    pub settings: Settings,
    pub server: Option<JobServer>,
    sync: Option<Sync>,
    pub online: bool,
    pub catalog: Catalog,
    pub last_update: Option<Instant>,
    pub tab: Tab,
    pub job_filter: JobFilter,
    pub customer_query: String,
    pub job: Option<JobDraft>,
    pub customer: Option<CustomerDraft>,
    pub forms: crate::forms::Forms,
    pub setup: crate::setup::SetupForm,
    pub show_settings: bool,
    pub note: Option<Note>,
    /// A save failed because another computer changed the record.
    pub conflict: Option<String>,
    /// Put the focus in the search field on the next frame.
    pub focus_search: bool,
    /// Done when the first records arrive.
    start: Option<Start>,
    pub job_view: JobView,
    /// The shop settings of the server (prices, tax, email).
    pub shop: Option<shop_job::ShopSettings>,
    /// The shop logo (PNG bytes) and its texture for the settings window.
    pub logo: Option<Vec<u8>>,
    pub logo_texture: Option<egui::TextureHandle>,
    pub quotes: Option<crate::quotes::QuoteView>,
    pub job_files: Option<crate::job_files::FilesView>,
    pub send: Option<crate::quotes::SendForm>,
    pub shop_draft: Option<crate::shop_settings::ShopDraft>,
    /// The floor status and sheets of the parts of the open job.
    pub parts: Option<crate::parts::PartsView>,
    /// The Mockups page of the open job.
    pub mockups: Option<crate::mockups::MockupView>,
    /// The repeat items of the open customer.
    pub repeat: Option<crate::repeat::RepeatView>,
    pub repeat_form: Option<crate::repeat::RepeatForm>,
    pub file_form: Option<crate::job_files::FileForm>,
    /// The requests from the floor programs.
    pub requests: Vec<shop_job::requests::FloorRequest>,
    pub requests_view: crate::requests::RequestsView,
    /// The invoices of the open job, and their windows.
    pub invoices: Option<crate::invoices::InvoiceView>,
    pub invoice_dialog: Option<crate::invoices::Dialog>,
    /// A PayPal call that is running.
    pub paypal_work: Option<crate::invoices::Work>,
    /// The last time PayPal was asked about unpaid invoices.
    pub paypal_checked: Option<Instant>,
    /// The sheet window: a job sheet or label with Print (`sheet_view`).
    pub sheet: Option<crate::sheet_view::SheetView>,
    /// The title of the window now.
    title: String,
    ctx: egui::Context,
}

impl UjiApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        server_arg: Option<PathBuf>,
        start: Start,
    ) -> Self {
        let mut settings = settings::load();
        if let Some(p) = server_arg {
            settings.server = p.to_string_lossy().to_string();
        }
        let mut app = Self::with_context(cc.egui_ctx.clone(), settings);
        app.start = Some(start);
        app
    }

    pub fn with_context(ctx: egui::Context, settings: Settings) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        ctx.set_fonts(fonts);
        let tab = if settings.tab == "customers" {
            Tab::Customers
        } else {
            Tab::Jobs
        };
        let mut app = UjiApp {
            setup: crate::setup::SetupForm::new(&settings.server),
            settings,
            server: None,
            sync: None,
            online: false,
            catalog: Catalog::default(),
            last_update: None,
            tab,
            job_filter: JobFilter::default(),
            customer_query: String::new(),
            job: None,
            customer: None,
            forms: Default::default(),
            show_settings: false,
            note: None,
            conflict: None,
            focus_search: false,
            start: None,
            job_view: JobView::Details,
            shop: None,
            logo: None,
            logo_texture: None,
            quotes: None,
            job_files: None,
            send: None,
            shop_draft: None,
            parts: None,
            mockups: None,
            repeat: None,
            repeat_form: None,
            file_form: None,
            requests: Vec::new(),
            requests_view: Default::default(),
            invoices: None,
            invoice_dialog: None,
            paypal_work: None,
            paypal_checked: None,
            sheet: None,
            title: String::new(),
            ctx,
        };
        let path = app.settings.server.trim().to_string();
        if !path.is_empty() && JobServer::is_server(std::path::Path::new(&path)) {
            app.connect_existing(PathBuf::from(path));
        }
        app
    }

    /// Opens a job server folder and starts the sync.
    pub fn connect_existing(&mut self, path: PathBuf) {
        match JobServer::open(&path) {
            Ok(s) => self.connect(s),
            Err(e) => self.error(e.to_string()),
        }
    }

    pub fn connect(&mut self, server: JobServer) {
        self.settings.server = server.root().to_string_lossy().to_string();
        settings::save(&self.settings);
        self.catalog = Catalog::default();
        self.job = None;
        self.customer = None;
        self.sync = Some(Sync::start(server.clone(), self.ctx.clone()));
        self.online = true;
        self.server = Some(server);
        self.quotes = None;
        self.job_files = None;
        self.parts = None;
        self.repeat = None;
        self.invoices = None;
        crate::shop_settings::load(self);
    }

    pub fn disconnect(&mut self) {
        self.save_drafts();
        self.server = None;
        self.sync = None;
        self.catalog = Catalog::default();
        self.job = None;
        self.customer = None;
        self.quotes = None;
        self.job_files = None;
        self.shop = None;
        self.shop_draft = None;
        self.parts = None;
        self.repeat = None;
        self.repeat_form = None;
        self.file_form = None;
        self.invoices = None;
        self.invoice_dialog = None;
        self.setup = crate::setup::SetupForm::new(&self.settings.server);
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.note = Some(Note {
            text: text.into(),
            error: false,
            at: Instant::now(),
        });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.note = Some(Note {
            text: text.into(),
            error: true,
            at: Instant::now(),
        });
    }

    pub fn today() -> chrono::NaiveDate {
        chrono::Local::now().date_naive()
    }

    fn after_save(&mut self) {
        self.refresh_now();
    }

    /// Read the job server again now (after a save on this computer).
    pub fn refresh_now(&self) {
        if let Some(s) = &self.sync {
            s.refresh_now();
        }
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    /// Opens a web page in the browser.
    pub fn open_url(&mut self, url: &str) {
        if cfg!(test) {
            return;
        }
        self.ctx.open_url(egui::OpenUrl::new_tab(url));
    }

    // ---------- records ----------

    /// Opens a job in the editor (saves the open one first).
    pub fn open_job(&mut self, number: u32) {
        if !crate::quotes::save(self) || !crate::invoices::save(self) {
            return;
        }
        if self.job.as_ref().is_some_and(|d| d.job.number == number) {
            return;
        }
        if !self.save_job() {
            return;
        }
        if let Some(j) = self.catalog.jobs.get(&number) {
            self.job = Some(JobDraft::new(j.clone()));
            self.conflict = None;
        }
    }

    pub fn open_customer(&mut self, id: &str) {
        if self.customer.as_ref().is_some_and(|d| d.customer.id == id) {
            return;
        }
        if !self.save_customer() {
            return;
        }
        if let Some(c) = self.catalog.customers.get(id) {
            self.customer = Some(CustomerDraft {
                customer: c.clone(),
                dirty: false,
            });
            self.conflict = None;
        }
    }

    /// Saves the open job if it has changes. False if the save failed.
    pub fn save_job(&mut self) -> bool {
        let Some(server) = self.server.clone() else {
            return true;
        };
        let Some(job) = self.job.as_ref().filter(|d| d.dirty).map(|d| d.job.clone()) else {
            return true;
        };
        match server.save_job(&job) {
            Ok(saved) => {
                self.catalog.jobs.insert(saved.number, saved.clone());
                let n = saved.number;
                self.job = Some(JobDraft::new(saved));
                self.conflict = None;
                self.info(format!("Job {n} is saved."));
                self.after_save();
                true
            }
            Err(e) => {
                if matches!(e, Error::Conflict { .. }) {
                    self.conflict = Some(e.to_string());
                }
                self.error(format!("Job {} is not saved: {e}", job.number));
                false
            }
        }
    }

    /// Saves the open customer if it has changes. False if the save failed.
    pub fn save_customer(&mut self) -> bool {
        let Some(server) = self.server.clone() else {
            return true;
        };
        let Some(c) = self
            .customer
            .as_ref()
            .filter(|d| d.dirty)
            .map(|d| d.customer.clone())
        else {
            return true;
        };
        match server.save_customer(&c) {
            Ok(saved) => {
                self.catalog
                    .customers
                    .insert(saved.id.clone(), saved.clone());
                let name = saved.display_name();
                self.customer = Some(CustomerDraft {
                    customer: saved,
                    dirty: false,
                });
                self.conflict = None;
                self.info(format!("{name} is saved."));
                self.after_save();
                true
            }
            Err(e) => {
                if matches!(e, Error::Conflict { .. }) {
                    self.conflict = Some(e.to_string());
                }
                self.error(format!("{} is not saved: {e}", c.display_name()));
                false
            }
        }
    }

    pub fn save_drafts(&mut self) -> bool {
        let q = crate::quotes::save(self) && crate::invoices::save(self);
        let a = self.save_job() && q;
        let b = self.save_customer();
        a && b
    }

    /// Loads the open job again from the server (drops its changes).
    pub fn reload_open_job(&mut self) {
        let Some(server) = self.server.clone() else {
            return;
        };
        let Some(n) = self.job.as_ref().map(|d| d.job.number) else {
            return;
        };
        match server.load_job(n) {
            Ok(j) => {
                self.catalog.jobs.insert(n, j.clone());
                self.job = Some(JobDraft::new(j));
                self.conflict = None;
                crate::quotes::load(self, n);
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    /// Loads the open customer again from the server (drops its changes).
    pub fn reload_open_customer(&mut self) {
        let Some(server) = self.server.clone() else {
            return;
        };
        let Some(id) = self.customer.as_ref().map(|d| d.customer.id.clone()) else {
            return;
        };
        match server.load_customer(&id) {
            Ok(c) => {
                self.catalog.customers.insert(id, c.clone());
                self.customer = Some(CustomerDraft {
                    customer: c,
                    dirty: false,
                });
                self.conflict = None;
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    pub fn create_customer(&mut self, c: Customer) -> Option<Customer> {
        let server = self.server.clone()?;
        match server.new_customer(c) {
            Ok(c) => {
                self.catalog.customers.insert(c.id.clone(), c.clone());
                self.info(format!("{} is added ({}).", c.display_name(), c.id));
                self.after_save();
                Some(c)
            }
            Err(e) => {
                self.error(format!("The customer is not added: {e}"));
                None
            }
        }
    }

    pub fn create_job(&mut self, job: Job) -> Option<Job> {
        let server = self.server.clone()?;
        if !self.save_job() {
            return None;
        }
        match server.new_job(job) {
            Ok(j) => {
                self.catalog.jobs.insert(j.number, j.clone());
                self.job = Some(JobDraft::new(j.clone()));
                self.info(format!("Job {} is made.", j.number));
                self.after_save();
                Some(j)
            }
            Err(e) => {
                self.error(format!("The job is not made: {e}"));
                None
            }
        }
    }

    /// Opens a folder in Explorer, or a file with its program.
    pub fn open_folder(&mut self, path: PathBuf) {
        if cfg!(test) {
            return;
        }
        if let Err(e) = std::process::Command::new("explorer").arg(&path).spawn() {
            self.error(format!("{}: {e}", path.display()));
        }
    }

    /// Opens the folder of a file in Explorer with the file selected (from
    /// there it can be dragged into another program).
    pub fn show_in_folder(&mut self, path: &std::path::Path) {
        if cfg!(test) {
            return;
        }
        let mut cmd = std::process::Command::new("explorer");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        }
        #[cfg(not(windows))]
        cmd.arg(path.parent().unwrap_or(path));
        if let Err(e) = cmd.spawn() {
            self.error(format!("{}: {e}", path.display()));
        }
    }

    /// Opens another Uji-Bridge window on the same job server, with a job
    /// (or the job list) open. Each window works on its own; a change in one
    /// shows in the others within 2 seconds.
    pub fn open_new_window(&mut self, job: Option<u32>) {
        let Some(root) = self.server.as_ref().map(|s| s.root().to_path_buf()) else {
            return;
        };
        if !self.save_drafts() {
            return;
        }
        if cfg!(test) {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(e) => {
                self.error(format!("The new window cannot start: {e}"));
                return;
            }
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("--server").arg(root);
        if let Some(n) = job {
            cmd.arg("--job").arg(n.to_string());
        }
        match cmd.spawn() {
            Ok(_) => self.info(match job {
                Some(n) => format!("Job {n} opens in a new window."),
                None => "A new window opens.".into(),
            }),
            Err(e) => self.error(format!("The new window cannot start: {e}")),
        }
    }

    pub fn go_to_job(&mut self, number: u32) {
        self.tab = Tab::Jobs;
        // Show it also if the filter hides it.
        if let Some(j) = self.catalog.jobs.get(&number)
            && !self
                .job_filter
                .keeps(j, self.catalog.customer(&j.customer), Self::today())
        {
            self.job_filter = JobFilter {
                show: shop_job::catalog::Show::All,
                ..Default::default()
            };
        }
        self.open_job(number);
    }

    pub fn go_to_customer(&mut self, id: &str) {
        self.tab = Tab::Customers;
        self.customer_query.clear();
        self.open_customer(id);
    }

    // ---------- frame ----------

    fn receive(&mut self) {
        let Some(sync) = &self.sync else { return };
        let mut latest = None;
        let mut online = None;
        while let Ok(m) = sync.rx.try_recv() {
            match m {
                Msg::Catalog(c) => latest = Some(c),
                Msg::Online(o) => online = Some(o),
            }
        }
        if let Some(o) = online {
            self.online = o;
        }
        if let Some(c) = latest {
            self.catalog = *c;
            self.last_update = Some(Instant::now());
            if let Some(st) = self.start.take() {
                if let Some(n) = st.job {
                    self.go_to_job(n);
                    if let Some(p) = st.page {
                        self.job_view = p;
                    }
                }
                if st.shop_settings {
                    let s = self.shop.clone().unwrap_or_default();
                    self.shop_draft = Some(crate::shop_settings::ShopDraft::new(s));
                }
            }
            // The quotes of the open job and the shop settings may have
            // changed on another computer.
            if let Some(n) = self.quotes.as_ref().filter(|v| !v.dirty).map(|v| v.job) {
                crate::quotes::load(self, n);
            }
            if self.shop_draft.is_none() {
                crate::shop_settings::load(self);
            }
            if let Some(n) = self.job_files.as_ref().map(|v| v.job) {
                crate::job_files::load(self, n);
            }
            if let Some(n) = self.parts.as_ref().map(|v| v.job) {
                crate::parts::load(self, n);
            }
            if let Some(c) = self.repeat.as_ref().map(|v| v.customer.clone()) {
                crate::repeat::load(self, &c);
            }
            crate::requests::load(self);
            // The open records: take the new copy if this computer has no
            // changes in them, and the copy is not older than the open one
            // (a catalog read just before a save on this computer can come
            // after the save: it must not put the old record back).
            if let Some(d) = &mut self.job
                && !d.dirty
                && let Some(j) = self.catalog.jobs.get(&d.job.number)
                && *j != d.job
                && j.stamp.revision >= d.job.stamp.revision
            {
                *d = JobDraft::new(j.clone());
            }
            if let Some(d) = &mut self.customer
                && !d.dirty
                && let Some(c) = self.catalog.customers.get(&d.customer.id)
                && *c != d.customer
                && c.stamp.revision >= d.customer.stamp.revision
            {
                d.customer = c.clone();
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let shortcut = |m: Modifiers, k: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)))
        };
        if self.server.is_none() {
            return;
        }
        if shortcut(Modifiers::COMMAND, Key::S) {
            self.save_drafts();
        }
        if shortcut(Modifiers::COMMAND | Modifiers::SHIFT, Key::N) {
            self.forms.new_customer(None);
        } else if shortcut(Modifiers::COMMAND, Key::N) {
            self.forms.new_job(self.tab_customer());
        }
        if shortcut(Modifiers::COMMAND, Key::F) {
            self.focus_search = true;
        }
        if shortcut(Modifiers::NONE, Key::F5) {
            self.after_save();
        }
        if shortcut(Modifiers::COMMAND | Modifiers::SHIFT, Key::W) {
            let job = (self.tab == Tab::Jobs)
                .then(|| self.job.as_ref().map(|d| d.job.number))
                .flatten();
            self.open_new_window(job);
        }
    }

    /// The customer of the customers tab, for a new job.
    fn tab_customer(&self) -> Option<String> {
        if self.tab == Tab::Customers {
            self.customer.as_ref().map(|d| d.customer.id.clone())
        } else {
            None
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::Image::new(&theme::logo(ui.ctx())).fit_to_exact_size(egui::vec2(30.0, 30.0)),
            );
            ui.label(
                RichText::new("Uji-Bridge")
                    .size(20.0)
                    .strong()
                    .color(theme::ACCENT),
            );
            ui.add_space(16.0);
            if self.server.is_some() {
                for (tab, icon, name) in [
                    (Tab::Jobs, ph::CLIPBOARD_TEXT, "Jobs"),
                    (Tab::Customers, ph::USERS, "Customers"),
                ] {
                    let text = RichText::new(format!("{icon}  {name}")).size(16.0);
                    if ui.selectable_label(self.tab == tab, text).clicked() && self.tab != tab {
                        self.tab = tab;
                        self.settings.tab = if tab == Tab::Jobs {
                            "jobs"
                        } else {
                            "customers"
                        }
                        .into();
                        settings::save(&self.settings);
                    }
                }
                ui.add_space(16.0);
                if ui
                    .button(format!("{}  New Job", ph::PLUS))
                    .on_hover_text("Make a new job (Ctrl+N).")
                    .clicked()
                {
                    let c = self.tab_customer();
                    self.forms.new_job(c);
                }
                if ui
                    .button(format!("{}  New Customer", ph::USER_PLUS))
                    .on_hover_text("Add a customer (Ctrl+Shift+N).")
                    .clicked()
                {
                    self.forms.new_customer(None);
                }
                if ui
                    .button(format!("{}  New Window", ph::APP_WINDOW))
                    .on_hover_text("Open another Uji-Bridge window (Ctrl+Shift+W). Right-click a job to open it in its own window.")
                    .clicked()
                {
                    self.open_new_window(None);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(ph::GEAR)
                    .on_hover_text("Settings of this computer")
                    .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                if self.server.is_some()
                    && ui
                        .button(format!("{}  Shop Settings", ph::STOREFRONT))
                        .on_hover_text("Prices, tax, the logo and the email account of the shop.")
                        .clicked()
                    && self.shop_draft.is_none()
                {
                    let s = self.shop.clone().unwrap_or_default();
                    self.shop_draft = Some(crate::shop_settings::ShopDraft::new(s));
                }
                if self.server.is_some() {
                    crate::requests::button(ui, self);
                }
                if let Some(s) = &self.server {
                    let root = s.root().display().to_string();
                    if self.online {
                        ui.label(RichText::new(ph::CLOUD_CHECK).color(theme::OK))
                            .on_hover_text(format!("Connected to the job server {root}"));
                    } else {
                        ui.label(
                            RichText::new(format!("{}  Job server not found", ph::CLOUD_SLASH))
                                .color(theme::LATE),
                        )
                        .on_hover_text(format!(
                            "{root} cannot be reached. Changes cannot be saved until it is back."
                        ));
                    }
                    // The name in Shop Settings, else the name of the server.
                    let shop = self
                        .shop
                        .as_ref()
                        .map(|x| x.shop_name.trim().to_string())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| s.info().shop_name.trim().to_string());
                    if !shop.is_empty() {
                        ui.label(RichText::new(shop).weak());
                    }
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(n) = &self.note {
                let color = if n.error {
                    theme::LATE
                } else {
                    ui.visuals().text_color()
                };
                let icon = if n.error {
                    ph::WARNING
                } else {
                    ph::CHECK_CIRCLE
                };
                ui.label(RichText::new(format!("{icon}  {}", n.text)).color(color));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.server.is_some() {
                    let open = self
                        .catalog
                        .jobs
                        .values()
                        .filter(|j| j.status.is_open())
                        .count();
                    ui.label(
                        RichText::new(format!(
                            "{} customers · {} jobs, {} open",
                            self.catalog.customers.len(),
                            self.catalog.jobs.len(),
                            open
                        ))
                        .weak(),
                    );
                    if !self.catalog.problems.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{}  {} files cannot be read",
                                ph::WARNING,
                                self.catalog.problems.len()
                            ))
                            .color(theme::LATE),
                        )
                        .on_hover_text(self.catalog.problems.join("\n"));
                    }
                }
            });
        });
        // Old messages go away after 8 seconds.
        if self
            .note
            .as_ref()
            .is_some_and(|n| !n.error && n.at.elapsed() > Duration::from_secs(8))
        {
            self.note = None;
        }
        if self.note.is_some() {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        egui::Window::new(format!("{}  Settings", ph::GEAR))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label("Theme");
                    changed |= ui
                        .selectable_value(&mut self.settings.dark_mode, true, "Dark")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut self.settings.dark_mode, false, "Light")
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Text size");
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.settings.text_scale, 0.75..=2.0)
                                .step_by(0.05),
                        )
                        .changed();
                });
                if changed {
                    settings::save(&self.settings);
                }
                ui.separator();
                ui.label(RichText::new("Job server").strong());
                match &self.server {
                    Some(s) => {
                        ui.label(s.root().display().to_string());
                        ui.label(format!("This computer: {}", s.computer()));
                        let disconnect = ui
                            .button(format!("{}  Use Another Job Server…", ph::HARD_DRIVES))
                            .clicked();
                        let root = s.root().to_path_buf();
                        if ui
                            .button(format!("{}  Open the Server Folder", ph::FOLDER_OPEN))
                            .clicked()
                        {
                            self.open_folder(root);
                        }
                        if disconnect {
                            self.disconnect();
                        }
                    }
                    None => {
                        ui.label("No job server is selected.");
                    }
                }
            });
        self.show_settings = open;
    }
}

impl eframe::App for UjiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::apply(&ctx, self.settings.dark_mode, self.settings.text_scale);
        self.receive();
        if self.server.is_some() {
            crate::invoices::poll(self);
        }
        // Save the open changes before the window closes.
        if ctx.input(|i| i.viewport().close_requested()) && !self.save_drafts() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        // Files dropped on the window go into the open job.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if !dropped.is_empty() && self.server.is_some() {
            crate::job_files::add(self, dropped);
        }
        self.shortcuts(&ctx);

        egui::Panel::top("top_bar")
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .inner_margin(egui::Margin::symmetric(10, 6)),
            )
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.server.is_none() {
            egui::CentralPanel::default_margins().show(ui, |ui| crate::setup::show(ui, self));
        } else {
            match self.tab {
                Tab::Jobs => crate::jobs::show(ui, self),
                Tab::Customers => crate::customers::show(ui, self),
            }
        }
        if self.server.is_some() && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let text = match &self.job {
                Some(d) => format!(
                    "{}  Drop to add the files to job {}",
                    ph::UPLOAD_SIMPLE,
                    d.job.number
                ),
                None => format!("{}  Open a job first", ph::WARNING),
            };
            let screen = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop"),
            ));
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(170));
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(26.0),
                egui::Color32::WHITE,
            );
        }
        // A file of a job that is dragged: say where it can go.
        if let Some(drag) = egui::DragAndDrop::payload::<crate::job_files::FileDrag>(&ctx)
            && let Some(pos) = ctx.pointer_latest_pos()
        {
            let copy = ctx.input(|i| i.modifiers.command);
            let text = format!(
                "{}  {} {}: drop it on a job at the left{}",
                if copy {
                    ph::COPY
                } else {
                    ph::ARROW_FAT_LINES_RIGHT
                },
                if copy { "Copy" } else { "Move" },
                drag.name,
                if copy { "" } else { " (Ctrl: copy)" }
            );
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::new("file_drag"),
            ));
            let galley = painter.layout_no_wrap(
                text,
                egui::FontId::proportional(14.0),
                egui::Color32::WHITE,
            );
            let rect = egui::Rect::from_min_size(
                pos + egui::vec2(16.0, 12.0),
                galley.size() + egui::vec2(16.0, 10.0),
            );
            painter.rect_filled(rect, 6.0, egui::Color32::from_black_alpha(220));
            painter.galley(
                rect.min + egui::vec2(8.0, 5.0),
                galley,
                egui::Color32::WHITE,
            );
        }
        // The title of the window: the open job, so the windows are easy
        // to tell apart on the taskbar.
        let title = match (&self.job, self.tab) {
            (Some(d), Tab::Jobs) => format!(
                "Job {} · {} — Uji-Bridge",
                d.job.number,
                self.catalog.customer_name(&d.job.customer)
            ),
            _ => format!("Uji-Bridge {}", env!("CARGO_PKG_VERSION")),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        crate::forms::show(&ctx, self);
        crate::quotes::send_window(&ctx, self);
        crate::invoices::window(&ctx, self);
        crate::shop_settings::window(&ctx, self);
        crate::repeat::window(&ctx, self);
        crate::job_files::window(&ctx, self);
        crate::requests::window(&ctx, self);
        crate::sheet_view::window(&ctx, self);
        if self.show_settings {
            self.settings_window(&ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::App;
    use shop_job::ServerInfo;

    /// Draws some frames of the app.
    fn frames(app: &mut UjiApp, ctx: &egui::Context, n: usize) {
        for _ in 0..n {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let mut frame = eframe::Frame::_new_kittest();
                app.ui(ui, &mut frame);
            });
            out.textures_delta.clear();
        }
    }

    fn temp_folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("uji-bridge-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn every_screen_draws() {
        let ctx = egui::Context::default();
        let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
        // The setup screen: no folder, a missing folder, an empty folder.
        frames(&mut app, &ctx, 2);
        let root = temp_folder("screens");
        app.setup.path = root.join("missing").to_string_lossy().to_string();
        frames(&mut app, &ctx, 2);
        app.setup.path = root.to_string_lossy().to_string();
        frames(&mut app, &ctx, 2);

        let server = JobServer::create(&root, ServerInfo::default()).unwrap();
        app.connect(server);
        frames(&mut app, &ctx, 2);
        let c = app.create_customer(Customer::new("Ana Ruiz")).unwrap();
        let mut j = Job::new(&c.id, "Team shirts");
        j.rush = true;
        j.due = Some(UjiApp::today());
        let j = app.create_job(j).unwrap();
        assert_eq!(j.number, 1001);
        frames(&mut app, &ctx, 3);

        // An edit, then a save.
        app.job.as_mut().unwrap().job.notes = "Left chest".into();
        app.job.as_mut().unwrap().dirty = true;
        assert!(app.save_job());
        assert_eq!(app.catalog.jobs[&1001].notes, "Left chest");
        assert_eq!(app.catalog.jobs[&1001].stamp.revision, 2);

        // The forms.
        app.forms.new_job(None);
        frames(&mut app, &ctx, 2);
        app.forms = Default::default();
        app.forms.new_customer(Some("Ben".into()));
        frames(&mut app, &ctx, 2);
        app.forms = Default::default();
        app.forms.pick_customer(None);
        frames(&mut app, &ctx, 2);
        app.forms = Default::default();

        // The customers tab.
        app.go_to_customer(&c.id);
        assert_eq!(app.tab, Tab::Customers);
        frames(&mut app, &ctx, 2);
        app.show_settings = true;
        frames(&mut app, &ctx, 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quotes_draw_save_make_a_pdf_and_accept() {
        let ctx = egui::Context::default();
        let root = temp_folder("quotes");
        let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
        app.connect(JobServer::create(&root, ServerInfo::default()).unwrap());
        assert_eq!(app.shop.as_ref().unwrap().tax_rate, 9.25);
        let c = app.create_customer(Customer::new("Ana Ruiz")).unwrap();
        let j = app.create_job(Job::new(&c.id, "Team shirts")).unwrap();
        app.job_view = JobView::Quotes;
        frames(&mut app, &ctx, 2);
        assert!(app.quotes.as_ref().unwrap().list.is_empty());

        // A quote with a line.
        crate::quotes::tests_new_quote(&mut app, j.number);
        let v = app.quotes.as_mut().unwrap();
        assert_eq!(v.list.len(), 1);
        v.list[0].lines.push(shop_job::QuoteLine {
            description: "Names and numbers".into(),
            quantity: 24.0,
            unit_price: 8.0,
            ..Default::default()
        });
        v.dirty = true;
        frames(&mut app, &ctx, 3);
        assert!(crate::quotes::save(&mut app));
        let server = app.server.clone().unwrap();
        assert_eq!(server.load_quotes(j.number).unwrap()[0].lines.len(), 1);

        // The PDF, then Accepted: the job becomes Approved.
        let pdf = crate::quotes::tests_make_pdf(&mut app).unwrap();
        assert!(pdf.is_file());
        crate::quotes::tests_accept(&mut app);
        assert_eq!(
            server.load_quotes(j.number).unwrap()[0].status,
            shop_job::QuoteStatus::Accepted
        );
        assert_eq!(
            server.load_job(j.number).unwrap().status,
            shop_job::JobStatus::Approved
        );
        frames(&mut app, &ctx, 2);

        // The other windows draw.
        crate::quotes::tests_open_send(&mut app);
        frames(&mut app, &ctx, 2);
        app.send = None;
        app.shop_draft = Some(crate::shop_settings::ShopDraft::new(
            app.shop.clone().unwrap(),
        ));
        frames(&mut app, &ctx, 2);
        crate::shop_settings::tests_show_every_page(&mut app, |app| frames(app, &ctx, 2));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn files_and_notes_of_a_job() {
        let ctx = egui::Context::default();
        let root = temp_folder("files");
        let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
        app.connect(JobServer::create(&root, ServerInfo::default()).unwrap());
        let c = app.create_customer(Customer::new("Ana")).unwrap();
        let j = app.create_job(Job::new(&c.id, "Banner")).unwrap();

        // Two files "dropped" on the window, one a real picture.
        let src = temp_folder("files-src");
        let png = src.join("logo.png");
        image::RgbaImage::from_pixel(300, 100, image::Rgba([200, 30, 40, 255]))
            .save(&png)
            .unwrap();
        std::fs::write(src.join("order.eml"), b"Subject: order").unwrap();
        crate::job_files::add(&mut app, vec![png, src.join("order.eml")]);
        assert_eq!(app.job_view, JobView::Files);
        assert_eq!(app.job_files.as_ref().unwrap().files.len(), 2);
        frames(&mut app, &ctx, 3);

        // A note.
        app.job_view = JobView::Notes;
        frames(&mut app, &ctx, 1);
        let server = app.server.clone().unwrap();
        server
            .add_note(j.number, "Customer wants it by Friday.")
            .unwrap();
        crate::job_files::load(&mut app, j.number);
        assert_eq!(app.job_files.as_ref().unwrap().notes.len(), 1);
        frames(&mut app, &ctx, 2);

        // Files dropped with no open job are refused with a message.
        app.job = None;
        crate::job_files::add(&mut app, vec![src.join("order.eml")]);
        assert!(app.note.as_ref().is_some_and(|n| n.error));
        assert_eq!(server.list_files(j.number).len(), 2);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&src);
    }

    #[test]
    fn a_save_over_a_newer_copy_shows_the_conflict() {
        let ctx = egui::Context::default();
        let root = temp_folder("conflict");
        let other = JobServer::create(&root, ServerInfo::default())
            .unwrap()
            .with_name("OTHER-PC");
        let mut app = UjiApp::with_context(ctx.clone(), Settings::default());
        app.connect(JobServer::open(&root).unwrap());
        let c = app.create_customer(Customer::new("Ana")).unwrap();
        let j = app.create_job(Job::new(&c.id, "Decals")).unwrap();
        // The other computer changes the job.
        let mut theirs = other.load_job(j.number).unwrap();
        theirs.title = "Decals, 2 colors".into();
        other.save_job(&theirs).unwrap();
        // This computer changes its old copy.
        let d = app.job.as_mut().unwrap();
        d.job.notes = "Mine".into();
        d.dirty = true;
        assert!(!app.save_job());
        assert!(app.conflict.as_deref().unwrap().contains("OTHER-PC"));
        frames(&mut app, &ctx, 2);
        // Opening another job is refused until the conflict is solved.
        app.reload_open_job();
        assert!(app.conflict.is_none());
        assert_eq!(app.job.as_ref().unwrap().job.title, "Decals, 2 colors");
        let _ = std::fs::remove_dir_all(&root);
    }
}
