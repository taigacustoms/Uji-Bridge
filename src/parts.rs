//! The Parts page of a job (U4): break the job into parts, one for each
//! machine; send a part to its design program; see the status that the
//! floor programs set; print the sheets of all parts or of one machine, on
//! Letter or on 4 × 6 labels.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::{Part, PartState, PartStatus, PartTicket, WorkType};

use crate::app::UjiApp;
use crate::sheet_pdf::{self, SheetDoc, SheetPart, SheetSize};
use crate::theme;

/// The floor data of the parts of the open job.
pub struct PartsView {
    pub job: u32,
    pub status: HashMap<u32, PartStatus>,
    pub sent: HashMap<u32, PartTicket>,
    pub sheets: HashMap<u32, PathBuf>,
    /// The sheets of one machine only (None: all parts).
    pub machine: Option<String>,
}

pub fn state_color(s: PartState) -> egui::Color32 {
    match s {
        PartState::Waiting => egui::Color32::from_rgb(140, 140, 150),
        PartState::InProduction => egui::Color32::from_rgb(82, 150, 242),
        PartState::Done => theme::OK,
        PartState::Problem => theme::LATE,
        PartState::Request => crate::requests::ORANGE,
    }
}

fn open_parts(app: &UjiApp, job: u32) -> Vec<Part> {
    match &app.job {
        Some(d) if d.job.number == job => d.job.parts.clone(),
        _ => app
            .catalog
            .jobs
            .get(&job)
            .map(|j| j.parts.clone())
            .unwrap_or_default(),
    }
}

/// Reads the status, the ticket and the nest sheet of each part.
pub fn load(app: &mut UjiApp, job: u32) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let parts = open_parts(app, job);
    let mut status = HashMap::new();
    let mut sent = HashMap::new();
    let mut sheets = HashMap::new();
    for p in &parts {
        status.insert(p.number, server.part_status(job, p));
        if let Some(t) = server.part_ticket(job, p) {
            sent.insert(p.number, t);
        }
        if let Some(s) = server.part_sheet(job, p) {
            sheets.insert(p.number, s);
        }
    }
    let machine = app
        .parts
        .as_ref()
        .filter(|v| v.job == job)
        .and_then(|v| v.machine.clone());
    app.parts = Some(PartsView {
        job,
        status,
        sent,
        sheets,
        machine,
    });
}

/// The installed program of the suite (`%LOCALAPPDATA%\Programs\<name>`).
fn program_exe(name: &str) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    let exe = PathBuf::from(base)
        .join("Programs")
        .join(name)
        .join(format!("{name}.exe"));
    exe.is_file().then_some(exe)
}

/// Sends part `number` of the open job to its design program: saves the
/// job, writes the part folder (ticket and art) and opens the program with
/// the art.
pub fn send(app: &mut UjiApp, number: u32) {
    let Some(server) = app.server.clone() else {
        return;
    };
    if !app.save_job() {
        return;
    }
    let Some(job) = app.job.as_ref().map(|d| d.job.clone()) else {
        return;
    };
    let Some(part) = job.parts.iter().find(|p| p.number == number).cloned() else {
        return;
    };
    let customer = app.catalog.customer(&job.customer).cloned();
    match server.send_part(&job, &part, customer.as_ref()) {
        Ok(ticket) => {
            load(app, job.number);
            let folder = ticket.parent().map(PathBuf::from).unwrap_or_default();
            let program = part.work.program();
            let first_art = app
                .parts
                .as_ref()
                .and_then(|v| v.sent.get(&number))
                .and_then(|t| t.art.first().cloned())
                .map(|a| folder.join("art").join(a));
            match program.and_then(program_exe) {
                Some(exe) => {
                    let mut cmd = std::process::Command::new(&exe);
                    // GinkgoCut opens the part itself (part.json): its
                    // saved design or all its art, with the job details.
                    let whole_part = program == Some("GinkgoCut");
                    if whole_part {
                        cmd.arg(&ticket);
                    } else if let Some(a) = &first_art {
                        cmd.arg(a);
                    }
                    match cmd.spawn() {
                        Ok(_) => app.info(if whole_part {
                            format!("Part {number:02} is sent. GinkgoCut opens the part.")
                        } else {
                            format!(
                                "Part {number:02} is sent. {} opens with its art.",
                                program.unwrap_or_default()
                            )
                        }),
                        Err(e) => app.error(format!("{}: {e}", exe.display())),
                    }
                }
                None => {
                    let what = match program {
                        Some(p) => format!("{p} is not installed on this computer, so"),
                        None => "This kind of work has no program, so".to_string(),
                    };
                    app.info(format!(
                        "Part {number:02} is ready in its folder. {what} the folder opens."
                    ));
                    app.open_folder(folder);
                }
            }
        }
        Err(e) => app.error(format!("Part {number:02} is not sent: {e}")),
    }
}

fn set_status(app: &mut UjiApp, number: u32, state: PartState) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let Some((job, part)) = app.job.as_ref().and_then(|d| {
        d.job
            .parts
            .iter()
            .find(|p| p.number == number)
            .map(|p| (d.job.number, p.clone()))
    }) else {
        return;
    };
    match server.set_part_status(job, &part, state, "") {
        Ok(_) => {
            load(app, job);
            app.info(format!("Part {number:02}: {}.", state.name()));
        }
        Err(e) => app.error(format!("The status is not saved: {e}")),
    }
}

/// Makes the sheets PDF of the open job (all parts, or the parts of one
/// machine) in `jobs\<n>\sheets\` and opens it. Returns its path.
pub fn make_sheets(app: &mut UjiApp, size: SheetSize, machine: Option<&str>) -> Option<PathBuf> {
    let server = app.server.clone()?;
    let job = app.job.as_ref()?.job.clone();
    let parts: Vec<&Part> = job
        .parts
        .iter()
        .filter(|p| machine.is_none_or(|m| p.machine == m))
        .collect();
    if parts.is_empty() {
        app.error("This job has no parts to print. Add a part first.");
        return None;
    }
    let art = server.files_folder(job.number);
    let mut cache = crate::mockup_render::ArtCache::new();
    let sheet_parts: Vec<SheetPart> = parts
        .iter()
        .map(|p| SheetPart {
            part: p,
            picture: if size == SheetSize::Letter {
                p.art
                    .iter()
                    .find_map(|a| crate::preview::picture(&art.join(a), 900))
            } else {
                None
            },
            nest_sheet: server.part_sheet(job.number, p),
            mockup: if size == SheetSize::Letter {
                sheet_mockup(&job, p.number, &art, &mut cache)
            } else {
                None
            },
        })
        .collect();
    let customer = app.catalog.customer(&job.customer).cloned();
    let shop = app.shop.clone().unwrap_or_default();
    let logo = app.logo.clone();
    let doc = SheetDoc {
        job: &job,
        customer: customer.as_ref(),
        shop: &shop,
        logo: logo.as_deref(),
        parts: sheet_parts,
        by: server.computer(),
    };
    let bytes = sheet_pdf::build(&doc, size);
    let folder = server.job_folder(job.number).join("sheets");
    let suffix = machine
        .map(|m| {
            let slug: String = m
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();
            format!("-{}", slug.trim_matches('-'))
        })
        .unwrap_or_default();
    let path = folder.join(format!("J{}-{}{suffix}.pdf", job.number, size.slug()));
    if let Err(e) = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&path, &bytes)) {
        app.error(format!("{}: {e}", path.display()));
        return None;
    }
    app.info(format!(
        "{} sheet{} for {} ({}) are made.",
        parts.len(),
        if parts.len() == 1 { "" } else { "s" },
        machine.unwrap_or("all machines"),
        size.name()
    ));
    // In the sheet window of Uji-Bridge, with Print (no PDF program).
    crate::sheet_view::show(app, path.clone());
    Some(path)
}

/// The first mockup of the job with art of part `number`, for its sheet.
fn sheet_mockup(
    job: &shop_job::Job,
    number: u32,
    art: &std::path::Path,
    cache: &mut crate::mockup_render::ArtCache,
) -> Option<sheet_pdf::SheetMockup> {
    let m = job.mockups.iter().find(|m| m.shows_part(number))?;
    let (picture, sides) = crate::mockup_render::both_sides(m, art, cache, 30.0)?;
    Some(sheet_pdf::SheetMockup {
        name: m.name.clone(),
        picture,
        sides,
        lines: crate::mockup_render::lines(m, art, cache, Some(number)),
    })
}

enum Cmd {
    Add(WorkType),
    Remove(u32),
    Send(u32),
    Status(u32, PartState),
    Folder(u32),
    NestSheet(PathBuf),
    Sheets(SheetSize),
    PartsFolder,
}

pub fn page(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    if app.parts.as_ref().is_none_or(|v| v.job != job) {
        load(app, job);
    }
    if app.job_files.as_ref().is_none_or(|v| v.job != job) {
        crate::job_files::load(app, job);
    }
    let files: Vec<String> = app
        .job_files
        .as_ref()
        .map(|v| v.files.iter().map(|f| f.name.clone()).collect())
        .unwrap_or_default();
    let machines = app
        .shop
        .as_ref()
        .map(|s| s.machines.clone())
        .unwrap_or_default();
    let mut cmds: Vec<Cmd> = Vec::new();
    let Some(view) = app.parts.as_mut() else {
        return;
    };
    let Some(d) = app.job.as_mut() else { return };

    // The commands of the page.
    ui.horizontal_wrapped(|ui| {
        ui.menu_button(
            RichText::new(format!("{}  Add Part", ph::PLUS)).strong(),
            |ui| {
                for w in WorkType::ALL {
                    let label = match w.program() {
                        Some(p) => format!("{}  ({p})", w.name()),
                        None => w.name().to_string(),
                    };
                    if ui.button(label).clicked() {
                        cmds.push(Cmd::Add(w));
                        ui.close();
                    }
                }
            },
        );
        ui.separator();
        ui.label("Sheets:");
        let mut used: Vec<String> = d
            .job
            .parts
            .iter()
            .map(|p| p.machine.clone())
            .filter(|m| !m.trim().is_empty())
            .collect();
        used.sort();
        used.dedup();
        if view.machine.as_ref().is_some_and(|m| !used.contains(m)) {
            view.machine = None;
        }
        egui::ComboBox::from_id_salt("sheet_machine")
            .selected_text(view.machine.clone().unwrap_or_else(|| "All parts".into()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut view.machine, None, "All parts");
                for m in &used {
                    ui.selectable_value(&mut view.machine, Some(m.clone()), m);
                }
            });
        if ui
            .button(format!("{}  Letter", ph::PRINTER))
            .on_hover_text(
                "One page for each part on 8.5 × 11 paper, with the art and the barcode.",
            )
            .clicked()
        {
            cmds.push(Cmd::Sheets(SheetSize::Letter));
        }
        if ui
            .button(format!("{}  4×6 Labels", ph::TAG))
            .on_hover_text("One black 4 × 6 in label for each part, for the thermal printer.")
            .clicked()
        {
            cmds.push(Cmd::Sheets(SheetSize::Label4x6));
        }
        ui.separator();
        if ui
            .button(format!("{}  Parts Folder", ph::FOLDER_OPEN))
            .clicked()
        {
            cmds.push(Cmd::PartsFolder);
        }
    });
    ui.add_space(4.0);

    if d.job.parts.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ph::PUZZLE_PIECE).size(44.0).weak());
            ui.label(
                RichText::new("No parts yet. Add a part for each machine: vinyl, DTF, embroidery…")
                    .weak(),
            );
        });
    }

    let mut changed = false;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for part in &mut d.job.parts {
                let n = part.number;
                let status = view.status.get(&n).cloned().unwrap_or_default();
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // The heading of the part.
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Part {n:02}")).size(17.0).strong());
                        ui.label(RichText::new(part.barcode(d.job.number)).monospace().weak())
                            .on_hover_text("The barcode of the part on its sheet.");
                        let c = state_color(status.state);
                        egui::ComboBox::from_id_salt(("part_state", n))
                            .selected_text(RichText::new(status.state.name()).color(c).strong())
                            .show_ui(ui, |ui| {
                                for s in PartState::ALL {
                                    if ui
                                        .selectable_label(s == status.state, s.name())
                                        .clicked()
                                        && s != status.state
                                    {
                                        cmds.push(Cmd::Status(n, s));
                                    }
                                }
                            })
                            .response
                            .on_hover_text("The floor program sets it; you can set it here too.");
                        if let Some(at) = status.at {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    status.by,
                                    at.with_timezone(&chrono::Local).format("%b %-d %-I:%M %p")
                                ))
                                .small()
                                .weak(),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(ph::TRASH)
                                .on_hover_text("Remove the part from the job (its folder stays).")
                                .clicked()
                            {
                                cmds.push(Cmd::Remove(n));
                            }
                            if let Some(s) = view.sheets.get(&n) {
                                if ui
                                    .small_button(format!("{}  Nest Sheet", ph::FILE_PDF))
                                    .on_hover_text("The sheet (Letter) that the design program saved with Save to Job.")
                                    .clicked()
                                {
                                    cmds.push(Cmd::NestSheet(s.clone()));
                                }
                                let label = s.with_file_name("sheet-4x6.pdf");
                                if label.is_file()
                                    && ui
                                        .small_button(format!("{}  4×6 Label", ph::TAG))
                                        .on_hover_text("The 4 × 6 label for the thermal printer that the design program saved.")
                                        .clicked()
                                {
                                    cmds.push(Cmd::NestSheet(label));
                                }
                            }
                            if ui.small_button(ph::FOLDER_OPEN).on_hover_text("Open the folder of the part.").clicked() {
                                cmds.push(Cmd::Folder(n));
                            }
                            let label = match part.work.program() {
                                Some(p) => format!("{}  Send to {p}", ph::PAPER_PLANE_TILT),
                                None => format!("{}  Make Folder", ph::PAPER_PLANE_TILT),
                            };
                            if ui
                                .button(RichText::new(label).strong())
                                .on_hover_text("Save the job, copy the art of this part to its folder and open it in its program.")
                                .clicked()
                            {
                                cmds.push(Cmd::Send(n));
                            }
                        });
                    });
                    if let Some(t) = view.sent.get(&n)
                        && let Some(at) = t.sent_at
                    {
                        ui.label(
                            RichText::new(format!(
                                "Sent {} by {}",
                                at.with_timezone(&chrono::Local).format("%b %-d %-I:%M %p"),
                                t.sent_by
                            ))
                            .small()
                            .weak(),
                        );
                    }

                    if !status.note.trim().is_empty() {
                        ui.label(
                            RichText::new(format!("{}  {}", ph::CHAT_CIRCLE_TEXT, status.note))
                                .color(state_color(status.state))
                                .strong(),
                        );
                    }
                    // The fields.
                    egui::Grid::new(("part_fields", n))
                        .num_columns(4)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Work");
                            egui::ComboBox::from_id_salt(("part_work", n))
                                .selected_text(part.work.name())
                                .show_ui(ui, |ui| {
                                    for w in WorkType::ALL {
                                        changed |= ui.selectable_value(&mut part.work, w, w.name()).changed();
                                    }
                                });
                            ui.label("Quantity");
                            changed |= ui
                                .add(egui::DragValue::new(&mut part.quantity).range(0..=100_000))
                                .changed();
                            ui.end_row();
                            ui.label("Machine");
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt(("part_machine", n))
                                    .width(190.0)
                                    .selected_text(if part.machine.is_empty() {
                                        "Choose…".to_string()
                                    } else {
                                        part.machine.clone()
                                    })
                                    .show_ui(ui, |ui| {
                                        let mut list: Vec<&shop_job::Machine> =
                                            machines.iter().filter(|m| m.work == part.work).collect();
                                        list.extend(machines.iter().filter(|m| m.work != part.work));
                                        for m in list {
                                            changed |= ui
                                                .selectable_value(&mut part.machine, m.name.clone(), &m.name)
                                                .changed();
                                        }
                                        changed |= ui
                                            .selectable_value(&mut part.machine, String::new(), "(none)")
                                            .changed();
                                    });
                            });
                            ui.label("Material");
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut part.material)
                                        .hint_text("Oracal 651 white, Gildan 5000 black…")
                                        .desired_width(220.0),
                                )
                                .changed();
                            ui.end_row();
                        });
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut part.description)
                                .hint_text("What to make: 2 in round decals, left chest logo…")
                                .desired_width(f32::INFINITY),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::multiline(&mut part.notes)
                                .hint_text("Notes for the operator of this part")
                                .desired_rows(1)
                                .desired_width(f32::INFINITY),
                        )
                        .changed();

                    // The art of the part: files of the job.
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}  Art:", ph::IMAGE)).weak());
                        if files.is_empty() {
                            ui.label(RichText::new("the job has no files (Files page).").weak());
                        }
                        for name in &files {
                            let mut on = part.art.contains(name);
                            if ui.checkbox(&mut on, name).changed() {
                                if on {
                                    part.art.push(name.clone());
                                } else {
                                    part.art.retain(|a| a != name);
                                }
                                changed = true;
                            }
                        }
                        let missing: Vec<String> = part
                            .art
                            .iter()
                            .filter(|a| !files.contains(a))
                            .cloned()
                            .collect();
                        for m in missing {
                            if ui
                                .small_button(RichText::new(format!("{}  {m} (missing)", ph::X)).color(theme::LATE))
                                .on_hover_text("This file is not in the job any more. Click to take it off the part.")
                                .clicked()
                            {
                                part.art.retain(|a| *a != m);
                                changed = true;
                            }
                        }
                    });
                });
                ui.add_space(6.0);
            }
        });
    if changed {
        d.dirty = true;
    }
    let machine = view.machine.clone();
    let number = d.job.number;

    for c in cmds {
        match c {
            Cmd::Add(w) => {
                if let Some(d) = app.job.as_mut() {
                    let mut p = Part::new(d.job.next_part_number(), w);
                    // The first machine of this work type.
                    if let Some(m) = machines.iter().find(|m| m.work == w) {
                        p.machine = m.name.clone();
                    }
                    d.job.parts.push(p);
                    d.dirty = true;
                }
            }
            Cmd::Remove(n) => {
                if let Some(d) = app.job.as_mut() {
                    d.job.parts.retain(|p| p.number != n);
                    d.dirty = true;
                }
            }
            Cmd::Send(n) => send(app, n),
            Cmd::Status(n, s) => set_status(app, n, s),
            Cmd::Folder(n) => {
                if let Some(server) = app.server.clone()
                    && let Some(p) = app
                        .job
                        .as_ref()
                        .and_then(|d| d.job.parts.iter().find(|p| p.number == n).cloned())
                {
                    let f = server.part_folder(number, &p);
                    let _ = std::fs::create_dir_all(&f);
                    app.open_folder(f);
                }
            }
            Cmd::NestSheet(p) => crate::sheet_view::show(app, p),
            Cmd::Sheets(size) => {
                make_sheets(app, size, machine.as_deref());
            }
            Cmd::PartsFolder => {
                if let Some(server) = app.server.clone() {
                    let f = server.job_folder(number).join("parts");
                    let _ = std::fs::create_dir_all(&f);
                    app.open_folder(f);
                }
            }
        }
    }
}

#[cfg(test)]
pub fn tests_add(app: &mut UjiApp, w: WorkType) {
    if let Some(d) = app.job.as_mut() {
        let p = Part::new(d.job.next_part_number(), w);
        d.job.parts.push(p);
        d.dirty = true;
    }
}

#[cfg(test)]
pub fn tests_set_status(app: &mut UjiApp, n: u32, s: PartState) {
    set_status(app, n, s);
}
