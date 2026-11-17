//! The first screen: choose the job server folder (the shared folder on the
//! NAS), or make a new job server in a folder.

use std::path::PathBuf;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::{JobServer, ServerInfo};

use crate::app::UjiApp;
use crate::theme;

pub struct SetupForm {
    pub path: String,
    pub shop_name: String,
    pub first_job: String,
}

impl SetupForm {
    pub fn new(path: &str) -> Self {
        SetupForm {
            path: path.to_string(),
            shop_name: String::new(),
            first_job: "1001".into(),
        }
    }
}

enum Folder {
    Empty,
    Missing,
    Server,
    NotServer,
}

fn folder_state(path: &str) -> Folder {
    let p = path.trim();
    if p.is_empty() {
        return Folder::Empty;
    }
    let p = std::path::Path::new(p);
    if JobServer::is_server(p) {
        Folder::Server
    } else if p.is_dir() {
        Folder::NotServer
    } else {
        Folder::Missing
    }
}

pub fn show(ui: &mut egui::Ui, app: &mut UjiApp) {
    let mut connect = None;
    let mut create = None;
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.add(egui::Image::new(&theme::logo(ui.ctx())).fit_to_exact_size(egui::vec2(96.0, 96.0)));
        ui.label(
            RichText::new("Uji-Bridge")
                .size(28.0)
                .strong()
                .color(theme::ACCENT),
        );
        ui.label(RichText::new("Jobs, customers and quotes for the whole shop.").weak());
        ui.add_space(24.0);
    });
    let width = 560.0_f32.min(ui.available_width());
    ui.vertical_centered(|ui| {
        ui.set_max_width(width);
        egui::Frame::group(ui.style()).inner_margin(16).show(ui, |ui| {
            ui.set_width(width - 32.0);
            ui.label(RichText::new(format!("{}  Job server folder", ph::HARD_DRIVES)).strong().size(16.0));
            ui.label(
                "The shared folder on the NAS where all computers keep the jobs, for example \\\\nas\\jobs. \
                 Use the same folder on every computer.",
            );
            ui.add_space(6.0);
            let f = &mut app.setup;
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut f.path).hint_text(r"\\nas\jobs").desired_width(width - 150.0));
                if ui.button(format!("{}  Browse…", ph::FOLDER_OPEN)).clicked()
                    && let Some(p) = rfd::FileDialog::new().set_title("Job server folder").pick_folder()
                {
                    f.path = p.to_string_lossy().to_string();
                }
            });
            ui.add_space(8.0);
            match folder_state(&f.path) {
                Folder::Empty => {
                    ui.label(RichText::new("Type the folder or click Browse.").weak());
                }
                Folder::Missing => {
                    ui.label(
                        RichText::new(format!(
                            "{}  This folder cannot be found. Check the name, the network and that the NAS is on.",
                            ph::WARNING
                        ))
                        .color(theme::LATE),
                    );
                }
                Folder::Server => {
                    ui.label(RichText::new(format!("{}  This folder is a job server.", ph::CHECK_CIRCLE)).color(theme::OK));
                    ui.add_space(4.0);
                    if ui.button(RichText::new(format!("{}  Connect", ph::CLOUD_CHECK)).strong()).clicked() {
                        connect = Some(PathBuf::from(f.path.trim()));
                    }
                }
                Folder::NotServer => {
                    ui.label("This folder is not a job server yet. Make one here (do this only once, on one computer):");
                    egui::Grid::new("new_server").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("Shop name");
                        ui.add(egui::TextEdit::singleline(&mut f.shop_name).hint_text("Lucky Star Printing"));
                        ui.end_row();
                        ui.label("First job number");
                        ui.add(egui::TextEdit::singleline(&mut f.first_job).desired_width(80.0));
                        ui.end_row();
                    });
                    let first: Option<u32> = f.first_job.trim().parse().ok().filter(|n| *n > 0);
                    if first.is_none() {
                        ui.label(RichText::new("The first job number must be a number, for example 1001.").color(theme::LATE));
                    }
                    ui.add_space(4.0);
                    if ui
                        .add_enabled(
                            first.is_some(),
                            egui::Button::new(RichText::new(format!("{}  Make a Job Server Here", ph::PLUS)).strong()),
                        )
                        .clicked()
                    {
                        create = Some((
                            PathBuf::from(f.path.trim()),
                            ServerInfo {
                                shop_name: f.shop_name.trim().to_string(),
                                first_job_number: first.unwrap_or(1001),
                                ..Default::default()
                            },
                        ));
                    }
                }
            }
        });
    });
    if let Some(p) = connect {
        app.connect_existing(p);
    }
    if let Some((p, info)) = create {
        match JobServer::create(&p, info) {
            Ok(s) => {
                app.connect(s);
                app.info("The job server is ready. Use the same folder on the other computers.");
            }
            Err(e) => app.error(format!("The job server is not made: {e}")),
        }
    }
}
