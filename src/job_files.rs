//! The Files and Notes pages of a job: art, references and photos in the job
//! folder (drag them onto the window), and a log of dated notes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::files::{FileKind, JobFile, Note};

use crate::app::{JobView, UjiApp};
use crate::theme;

/// Pictures larger than this get no thumbnail (a big photo on the NAS is
/// slow to read).
const THUMB_MAX_BYTES: u64 = 15 * 1024 * 1024;
const THUMB_PX: u32 = 96;

type Thumb = (Option<SystemTime>, Option<egui::TextureHandle>);

/// The files and notes of the open job.
pub struct FilesView {
    pub job: u32,
    pub files: Vec<JobFile>,
    pub notes: Vec<Note>,
    pub note_text: String,
    thumbs: HashMap<PathBuf, Thumb>,
}

/// Reads the files and the notes of `job` (keeps the thumbnails and the
/// note being typed).
pub fn load(app: &mut UjiApp, job: u32) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let files = server.list_files(job);
    let notes = server.load_notes(job);
    match &mut app.job_files {
        Some(v) if v.job == job => {
            v.files = files;
            v.notes = notes;
        }
        _ => {
            app.job_files = Some(FilesView {
                job,
                files,
                notes,
                note_text: String::new(),
                thumbs: HashMap::new(),
            });
        }
    }
}

fn ensure(app: &mut UjiApp, job: u32) {
    if app.job_files.as_ref().is_none_or(|v| v.job != job) {
        load(app, job);
    }
}

/// Copies files into the open job (Add Files, or files dropped on the window).
pub fn add(app: &mut UjiApp, paths: Vec<PathBuf>) {
    let Some(server) = app.server.clone() else {
        return;
    };
    let Some(job) = app.job.as_ref().map(|d| d.job.number) else {
        app.error("Open a job first, then drop the files on it.");
        return;
    };
    match server.add_files(job, &paths) {
        Ok(added) => {
            let n = added.len();
            load(app, job);
            app.job_view = JobView::Files;
            app.info(format!(
                "{n} file{} added to job {job}.",
                if n == 1 { "" } else { "s" }
            ));
        }
        Err(e) => app.error(format!("The files are not added: {e}")),
    }
}

fn size_text(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / f64::from(1 << 20)),
        b if b >= 1 << 10 => format!("{:.0} KB", b as f64 / 1024.0),
        b => format!("{b} bytes"),
    }
}

fn time_text(t: Option<SystemTime>) -> String {
    t.map(|t| {
        chrono::DateTime::<chrono::Local>::from(t)
            .format("%b %-d %Y, %-I:%M %p")
            .to_string()
    })
    .unwrap_or_default()
}

fn icon(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Picture => ph::IMAGE,
        FileKind::Vector => ph::PEN_NIB,
        FileKind::Pdf => ph::FILE_PDF,
        FileKind::Design => ph::SCISSORS,
        FileKind::Email => ph::ENVELOPE,
        FileKind::Document => ph::FILE_TEXT,
        FileKind::Other => ph::FILE,
    }
}

/// The thumbnail of a picture, made on first use (at most a few a frame).
fn thumb(
    ctx: &egui::Context,
    thumbs: &mut HashMap<PathBuf, Thumb>,
    f: &JobFile,
    budget: &mut u32,
) -> Option<egui::TextureHandle> {
    if f.kind() != FileKind::Picture || f.size > THUMB_MAX_BYTES {
        return None;
    }
    if let Some((m, t)) = thumbs.get(&f.path)
        && *m == f.modified
    {
        return t.clone();
    }
    if *budget == 0 {
        ctx.request_repaint();
        return None;
    }
    *budget -= 1;
    let t = image::open(&f.path).ok().map(|img| {
        let small = img.thumbnail(THUMB_PX, THUMB_PX).into_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied(
            [small.width() as usize, small.height() as usize],
            small.as_raw(),
        );
        ctx.load_texture(
            format!("thumb:{}", f.path.display()),
            ci,
            egui::TextureOptions::LINEAR,
        )
    });
    thumbs.insert(f.path.clone(), (f.modified, t.clone()));
    t
}

pub fn files_page(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    ensure(app, job);
    let folder = app.server.as_ref().map(|s| s.files_folder(job));
    let mut pick = false;
    let mut open: Option<PathBuf> = None;
    let mut remove: Option<PathBuf> = None;
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new(format!("{}  Add Files…", ph::PLUS)).strong())
            .on_hover_text("Copy files into this job. You can also drag files onto the window.")
            .clicked()
        {
            pick = true;
        }
        if let Some(f) = &folder
            && ui
                .button(format!("{}  Open Files Folder", ph::FOLDER_OPEN))
                .clicked()
        {
            let _ = std::fs::create_dir_all(f);
            open = Some(f.clone());
        }
    });
    ui.label(
        RichText::new("Drag art, references, photos or emails saved as files (.eml) from Explorer onto this window.")
            .small()
            .weak(),
    );
    ui.add_space(6.0);
    let ctx = ui.ctx().clone();
    let Some(v) = &mut app.job_files else { return };
    if v.files.is_empty() {
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.5, ui.visuals().weak_text_color()))
            .corner_radius(8.0)
            .inner_margin(30)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(ph::UPLOAD_SIMPLE).size(40.0).weak());
                    ui.label(RichText::new("No files yet. Drop files here.").weak());
                });
            });
    }
    let mut budget = 3;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for f in &v.files {
            let t = thumb(&ctx, &mut v.thumbs, f, &mut budget);
            egui::Frame::new().inner_margin(4).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let size = egui::vec2(56.0, 56.0);
                    match t {
                        Some(t) => {
                            let s = t.size_vec2();
                            let k = (size.x / s.x).min(size.y / s.y);
                            // A light tile, so pictures with a clear background
                            // (logos) show on the dark theme.
                            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            ui.painter().rect_filled(rect, 4.0, egui::Color32::from_gray(235));
                            let img = egui::Rect::from_center_size(rect.center(), s * k * 0.92);
                            egui::Image::new(&t).paint_at(ui, img);
                        }
                        None => {
                            ui.add_sized(size, egui::Label::new(RichText::new(icon(f.kind())).size(30.0).weak()));
                        }
                    }
                    ui.vertical(|ui| {
                        let name = ui.add(
                            egui::Label::new(RichText::new(&f.name).strong())
                                .truncate()
                                .sense(egui::Sense::click()),
                        );
                        if name.on_hover_text("Double-click to open").double_clicked() {
                            open = Some(f.path.clone());
                        }
                        ui.label(RichText::new(format!("{}  ·  {}", size_text(f.size), time_text(f.modified))).small().weak());
                        ui.horizontal(|ui| {
                            if ui.small_button(format!("{}  Open", ph::ARROW_SQUARE_OUT)).clicked() {
                                open = Some(f.path.clone());
                            }
                            if ui
                                .small_button(format!("{}  Remove", ph::TRASH))
                                .on_hover_text("Move the file to the \"removed\" folder of the job (it is not deleted).")
                                .clicked()
                            {
                                remove = Some(f.path.clone());
                            }
                        });
                    });
                });
            });
            ui.separator();
        }
    });
    if pick
        && let Some(paths) = rfd::FileDialog::new()
            .set_title("Add files to the job")
            .pick_files()
    {
        add(app, paths);
    }
    if let Some(p) = open {
        app.open_folder(p);
    }
    if let Some(p) = remove
        && let Some(server) = app.server.clone()
    {
        match server.remove_file(job, &p) {
            Ok(_) => {
                load(app, job);
                app.info("The file is moved to the \"removed\" folder of the job.");
            }
            Err(e) => app.error(format!("The file is not removed: {e}")),
        }
    }
}

pub fn notes_page(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    ensure(app, job);
    let mut post = false;
    {
        let Some(v) = &mut app.job_files else { return };
        let r = ui.add(
            egui::TextEdit::multiline(&mut v.note_text)
                .hint_text("Add a note: a call, a change, what the customer said… (Ctrl+Enter)")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        let ctrl_enter =
            r.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !v.note_text.trim().is_empty(),
                    egui::Button::new(
                        RichText::new(format!("{}  Add Note", ph::NOTE_PENCIL)).strong(),
                    ),
                )
                .clicked()
            {
                post = true;
            }
            ui.label(
                RichText::new("Each note keeps the date and the computer.")
                    .small()
                    .weak(),
            );
        });
        if ctrl_enter && !v.note_text.trim().is_empty() {
            post = true;
        }
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if v.notes.is_empty() {
                    ui.label(RichText::new("No notes yet.").weak());
                }
                for n in &v.notes {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let when =
                            n.at.with_timezone(&chrono::Local)
                                .format("%a %b %-d %Y, %-I:%M %p");
                        ui.label(
                            RichText::new(format!("{when}  ·  {}", n.by))
                                .small()
                                .color(theme::ACCENT),
                        );
                        ui.label(&n.text);
                    });
                    ui.add_space(4.0);
                }
            });
    }
    if post && let Some(server) = app.server.clone() {
        let text = app
            .job_files
            .as_ref()
            .map(|v| v.note_text.clone())
            .unwrap_or_default();
        match server.add_note(job, &text) {
            Ok(_) => {
                if let Some(v) = &mut app.job_files {
                    v.note_text.clear();
                }
                load(app, job);
            }
            Err(e) => app.error(format!("The note is not added: {e}")),
        }
    }
}
