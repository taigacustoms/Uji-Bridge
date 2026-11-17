//! The Files and Notes pages of a job: art, references and photos in the job
//! folder (drag them onto the window), a preview of the selected file, and
//! a log of dated notes. A file can be renamed, or copied or moved to
//! another job (drag it onto a job of the job list, or Copy/Move to Job).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::SystemTime;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use shop_job::files::{FileKind, JobFile, Note};

use crate::app::{JobView, UjiApp};
use crate::preview::{self, Preview};
use crate::theme;

/// The largest side of a preview picture, pixels.
const PREVIEW_PX: u32 = 1400;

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
    /// The selected file.
    pub selected: Option<PathBuf>,
    shown: Option<Shown>,
    loading: Option<(PathBuf, Option<SystemTime>, Receiver<Preview>)>,
}

/// The preview of the selected file.
struct Shown {
    path: PathBuf,
    modified: Option<SystemTime>,
    what: Shown2,
}

enum Shown2 {
    Picture(egui::TextureHandle),
    Text(String),
    None(String),
}

/// A file that is dragged onto a job of the job list.
#[derive(Debug, Clone)]
pub struct FileDrag {
    pub job: u32,
    pub path: PathBuf,
    pub name: String,
}

/// The Copy to Job, Move to Job and Rename windows.
pub enum FileForm {
    Transfer {
        from: u32,
        path: PathBuf,
        copy: bool,
        query: String,
        focus: bool,
    },
    Rename {
        job: u32,
        path: PathBuf,
        name: String,
        focus: bool,
    },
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
            if v.selected
                .as_ref()
                .is_some_and(|s| !files.iter().any(|f| &f.path == s))
            {
                v.selected = None;
            }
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
                selected: None,
                shown: None,
                loading: None,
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
    let svg = preview::is_svg(&f.path);
    if (f.kind() != FileKind::Picture && !svg) || f.size > THUMB_MAX_BYTES {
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
    let t = preview::picture(&f.path, THUMB_PX).map(|small| {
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

/// The name of a file in the art folder (`logo.png`, `proofs\v1.pdf`).
fn art_name(app: &UjiApp, job: u32, path: &Path) -> String {
    app.server
        .as_ref()
        .and_then(|s| path.strip_prefix(s.files_folder(job)).ok())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Copies or moves a file of job `from` to job `to`.
pub fn transfer(app: &mut UjiApp, from: u32, path: &Path, to: u32, copy: bool) -> bool {
    let Some(server) = app.server.clone() else {
        return false;
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match server.transfer_files(from, &[path.to_path_buf()], to, copy) {
        Ok(out) if !out.is_empty() => {
            load(app, from);
            let new_name = out[0]
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let renamed = if new_name != name {
                format!(" as {new_name}")
            } else {
                String::new()
            };
            app.info(format!(
                "{name} is {} job {to}{renamed}.",
                if copy { "copied to" } else { "moved to" }
            ));
            true
        }
        Ok(_) => false,
        Err(e) => {
            app.error(format!(
                "{name} is not {}: {e}",
                if copy { "copied" } else { "moved" }
            ));
            false
        }
    }
}

/// Gives a file a new name; the parts of the open job that use it follow.
pub fn rename(app: &mut UjiApp, job: u32, path: &Path, new_name: &str) -> bool {
    let Some(server) = app.server.clone() else {
        return false;
    };
    let old = art_name(app, job, path);
    match server.rename_file(job, path, new_name) {
        Ok(dest) => {
            let new = art_name(app, job, &dest);
            if let Some(d) = app.job.as_mut()
                && d.job.number == job
            {
                for p in &mut d.job.parts {
                    for a in &mut p.art {
                        if *a == old {
                            *a = new.clone();
                            d.dirty = true;
                        }
                    }
                }
            }
            if let Some(v) = &mut app.job_files
                && v.selected.as_deref() == Some(path)
            {
                v.selected = Some(dest.clone());
            }
            load(app, job);
            app.info(format!("{old} is now {new}."));
            true
        }
        Err(e) => {
            app.error(format!("The file is not renamed: {e}"));
            false
        }
    }
}

fn kind_name(f: &JobFile) -> String {
    let ext = f.extension().to_uppercase();
    let kind = match f.kind() {
        FileKind::Picture => "picture",
        FileKind::Vector => "drawing",
        FileKind::Pdf => "document",
        FileKind::Design => "design",
        FileKind::Email => "email",
        FileKind::Document => "document",
        FileKind::Other => "file",
    };
    if ext.is_empty() {
        kind.to_string()
    } else {
        format!("{ext} {kind}")
    }
}

/// Starts or finishes the preview of the selected file.
fn update_preview(ctx: &egui::Context, v: &mut FilesView) {
    let Some(sel) = v.selected.clone() else {
        v.shown = None;
        v.loading = None;
        return;
    };
    let modified = v
        .files
        .iter()
        .find(|f| f.path == sel)
        .and_then(|f| f.modified);
    // A preview that arrived.
    if let Some((p, m, rx)) = &v.loading {
        match rx.try_recv() {
            Ok(pre) => {
                let what = match pre {
                    Preview::Picture(img) => {
                        let ci = egui::ColorImage::from_rgba_unmultiplied(
                            [img.width() as usize, img.height() as usize],
                            img.as_raw(),
                        );
                        Shown2::Picture(ctx.load_texture(
                            format!("preview:{}", p.display()),
                            ci,
                            egui::TextureOptions::LINEAR,
                        ))
                    }
                    Preview::Text(t) => Shown2::Text(t),
                    Preview::None(why) => Shown2::None(why),
                };
                v.shown = Some(Shown {
                    path: p.clone(),
                    modified: *m,
                    what,
                });
                v.loading = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            Err(_) => v.loading = None,
        }
    }
    let current = v
        .shown
        .as_ref()
        .is_some_and(|s| s.path == sel && s.modified == modified);
    let busy = v
        .loading
        .as_ref()
        .is_some_and(|(p, m, _)| *p == sel && *m == modified);
    if !current && !busy {
        // Read it in the background: a big picture on the NAS is slow.
        let (tx, rx) = std::sync::mpsc::channel();
        let path = sel.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(preview::load(&path, PREVIEW_PX));
            repaint.request_repaint();
        });
        v.loading = Some((sel, modified, rx));
    }
}

enum FCmd {
    Pick,
    Open(PathBuf),
    Show(PathBuf),
    Remove(PathBuf),
    Transfer(PathBuf, bool),
    Rename(PathBuf),
    UsePart(u32, String, bool),
}

/// The menu of a file (right click, and the buttons of the preview).
fn file_menu(ui: &mut egui::Ui, path: &Path, cmds: &mut Vec<FCmd>) {
    if ui
        .button(format!("{}  Open", ph::ARROW_SQUARE_OUT))
        .clicked()
    {
        cmds.push(FCmd::Open(path.to_path_buf()));
        ui.close();
    }
    if ui
        .button(format!("{}  Show in Folder", ph::FOLDER_OPEN))
        .clicked()
    {
        cmds.push(FCmd::Show(path.to_path_buf()));
        ui.close();
    }
    ui.separator();
    if ui
        .button(format!("{}  Rename…", ph::PENCIL_SIMPLE))
        .clicked()
    {
        cmds.push(FCmd::Rename(path.to_path_buf()));
        ui.close();
    }
    if ui.button(format!("{}  Copy to Job…", ph::COPY)).clicked() {
        cmds.push(FCmd::Transfer(path.to_path_buf(), true));
        ui.close();
    }
    if ui
        .button(format!("{}  Move to Job…", ph::ARROW_FAT_LINES_RIGHT))
        .clicked()
    {
        cmds.push(FCmd::Transfer(path.to_path_buf(), false));
        ui.close();
    }
    ui.separator();
    if ui
        .button(format!("{}  Remove", ph::TRASH))
        .on_hover_text("Move the file to the \"removed\" folder of the job (it is not deleted).")
        .clicked()
    {
        cmds.push(FCmd::Remove(path.to_path_buf()));
        ui.close();
    }
}

pub fn files_page(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    ensure(app, job);
    let folder = app.server.as_ref().map(|s| s.files_folder(job));
    let parts: Vec<(u32, String, Vec<String>)> = app
        .job
        .as_ref()
        .filter(|d| d.job.number == job)
        .map(|d| {
            d.job
                .parts
                .iter()
                .map(|p| (p.number, p.work.name().to_string(), p.art.clone()))
                .collect()
        })
        .unwrap_or_default();
    let mut cmds: Vec<FCmd> = Vec::new();
    let mut open_folder = false;
    ui.horizontal(|ui| {
        if ui
            .button(RichText::new(format!("{}  Add Files…", ph::PLUS)).strong())
            .on_hover_text("Copy files into this job. You can also drag files onto the window.")
            .clicked()
        {
            cmds.push(FCmd::Pick);
        }
        if folder.is_some()
            && ui
                .button(format!("{}  Open Files Folder", ph::FOLDER_OPEN))
                .clicked()
        {
            open_folder = true;
        }
    });
    ui.label(
        RichText::new(
            "Drag files from Explorer onto this window. Drag a file onto a job at the left to move it \
             (hold Ctrl to copy). Right-click a file for more.",
        )
        .small()
        .weak(),
    );
    ui.add_space(6.0);
    let ctx = ui.ctx().clone();
    let Some(v) = &mut app.job_files else { return };
    // The newest file is shown first.
    if v.selected.is_none() {
        v.selected = v.files.first().map(|f| f.path.clone());
    }
    update_preview(&ctx, v);

    // The preview at the right.
    let selected = v.selected.clone();
    let sel_file = selected
        .as_ref()
        .and_then(|s| v.files.iter().find(|f| &f.path == s))
        .cloned();
    egui::Panel::right("file_preview")
        .resizable(true)
        .default_size(380.0)
        .min_size(240.0)
        .show(ui, |ui| {
            let Some(f) = &sel_file else {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(ph::EYE).size(36.0).weak());
                    ui.label(RichText::new("Click a file to see it here.").weak());
                });
                return;
            };
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(&f.name).strong().size(15.0)).wrap());
            ui.label(
                RichText::new(format!(
                    "{}  ·  {}  ·  {}",
                    kind_name(f),
                    size_text(f.size),
                    time_text(f.modified)
                ))
                .small()
                .weak(),
            );
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(format!("{}  Open", ph::ARROW_SQUARE_OUT))
                    .clicked()
                {
                    cmds.push(FCmd::Open(f.path.clone()));
                }
                ui.menu_button(format!("{}  More", ph::DOTS_THREE), |ui| {
                    file_menu(ui, &f.path, &mut cmds);
                });
                if !parts.is_empty() {
                    let name = f.name.clone();
                    let users: Vec<String> = parts
                        .iter()
                        .filter(|(_, _, art)| art.contains(&name))
                        .map(|(n, _, _)| format!("{n:02}"))
                        .collect();
                    let label = if users.is_empty() {
                        format!("{}  Use in Part", ph::PUZZLE_PIECE)
                    } else {
                        format!("{}  Part {}", ph::PUZZLE_PIECE, users.join(", "))
                    };
                    ui.menu_button(label, |ui| {
                        for (n, work, art) in &parts {
                            let mut on = art.contains(&name);
                            if ui
                                .checkbox(&mut on, format!("Part {n:02} · {work}"))
                                .changed()
                            {
                                cmds.push(FCmd::UsePart(*n, name.clone(), on));
                            }
                        }
                    });
                }
            });
            ui.separator();
            let busy = v.loading.as_ref().is_some_and(|(p, _, _)| *p == f.path);
            match v.shown.as_ref().filter(|s| s.path == f.path) {
                _ if busy && v.shown.as_ref().is_none_or(|s| s.path != f.path) => {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| ui.spinner());
                }
                Some(Shown {
                    what: Shown2::Picture(t),
                    ..
                }) => {
                    let s = t.size_vec2();
                    let avail = ui.available_size() - egui::vec2(8.0, 8.0);
                    let k = (avail.x / s.x).min(avail.y / s.y).clamp(0.01, 2.0);
                    let size = s * k;
                    let (rect, resp) =
                        ui.allocate_exact_size(size + egui::vec2(8.0, 8.0), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rect, 4.0, egui::Color32::from_gray(235));
                    egui::Image::new(t)
                        .paint_at(ui, egui::Rect::from_center_size(rect.center(), size));
                    if resp.on_hover_text("Double-click to open").double_clicked() {
                        cmds.push(FCmd::Open(f.path.clone()));
                    }
                    ui.label(
                        RichText::new(format!("{} × {} px preview", s.x as u32, s.y as u32))
                            .small()
                            .weak(),
                    );
                }
                Some(Shown {
                    what: Shown2::Text(t),
                    ..
                }) => {
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(t).monospace().small()).wrap());
                        });
                }
                Some(Shown {
                    what: Shown2::None(why),
                    ..
                }) => {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(icon(f.kind())).size(48.0).weak());
                        ui.add(egui::Label::new(RichText::new(why).weak()).wrap());
                    });
                }
                None => {}
            }
        });

    // The list of files.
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
    let mut select = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for f in &v.files {
                let t = thumb(&ctx, &mut v.thumbs, f, &mut budget);
                let is_sel = selected.as_ref() == Some(&f.path);
                let fill = if is_sel {
                    ui.visuals().widgets.active.weak_bg_fill
                } else {
                    egui::Color32::TRANSPARENT
                };
                let row = egui::Frame::new()
                    .fill(fill)
                    .corner_radius(4.0)
                    .inner_margin(4)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let size = egui::vec2(48.0, 48.0);
                            match &t {
                                Some(t) => {
                                    let s = t.size_vec2();
                                    let k = (size.x / s.x).min(size.y / s.y);
                                    // A light tile, so pictures with a clear
                                    // background (logos) show on the dark theme.
                                    let (rect, _) =
                                        ui.allocate_exact_size(size, egui::Sense::hover());
                                    ui.painter().rect_filled(
                                        rect,
                                        4.0,
                                        egui::Color32::from_gray(235),
                                    );
                                    let img =
                                        egui::Rect::from_center_size(rect.center(), s * k * 0.92);
                                    egui::Image::new(t).paint_at(ui, img);
                                }
                                None => {
                                    ui.add_sized(
                                        size,
                                        egui::Label::new(
                                            RichText::new(icon(f.kind())).size(26.0).weak(),
                                        ),
                                    );
                                }
                            }
                            ui.vertical(|ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(&f.name).strong())
                                        .truncate()
                                        .selectable(false),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}  ·  {}",
                                        size_text(f.size),
                                        time_text(f.modified)
                                    ))
                                    .small()
                                    .weak(),
                                );
                            });
                        });
                    });
                let rect = row.response.rect;
                let resp = ui.interact(
                    rect,
                    ui.id().with(("file_row", &f.path)),
                    egui::Sense::click_and_drag(),
                );
                resp.dnd_set_drag_payload(FileDrag {
                    job,
                    path: f.path.clone(),
                    name: f.name.clone(),
                });
                if resp.hovered() && !is_sel {
                    ui.painter().rect_stroke(
                        rect,
                        4.0,
                        egui::Stroke::new(1.0, ui.visuals().weak_text_color()),
                        egui::StrokeKind::Inside,
                    );
                }
                if resp.clicked() || resp.drag_started() {
                    select = Some(f.path.clone());
                }
                if resp.double_clicked() {
                    cmds.push(FCmd::Open(f.path.clone()));
                }
                resp.context_menu(|ui| file_menu(ui, &f.path, &mut cmds));
                ui.add_space(2.0);
            }
        });
    if let Some(p) = select {
        v.selected = Some(p);
    }

    if open_folder && let Some(f) = folder {
        let _ = std::fs::create_dir_all(&f);
        app.open_folder(f);
    }
    for c in cmds {
        match c {
            FCmd::Pick => {
                if let Some(paths) = rfd::FileDialog::new()
                    .set_title("Add files to the job")
                    .pick_files()
                {
                    add(app, paths);
                }
            }
            FCmd::Open(p) => app.open_folder(p),
            FCmd::Show(p) => app.show_in_folder(&p),
            FCmd::Remove(p) => {
                let Some(server) = app.server.clone() else {
                    continue;
                };
                match server.remove_file(job, &p) {
                    Ok(_) => {
                        load(app, job);
                        app.info("The file is moved to the \"removed\" folder of the job.");
                    }
                    Err(e) => app.error(format!("The file is not removed: {e}")),
                }
            }
            FCmd::Transfer(p, copy) => {
                app.file_form = Some(FileForm::Transfer {
                    from: job,
                    path: p,
                    copy,
                    query: String::new(),
                    focus: true,
                });
            }
            FCmd::Rename(p) => {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                app.file_form = Some(FileForm::Rename {
                    job,
                    path: p,
                    name,
                    focus: true,
                });
            }
            FCmd::UsePart(n, name, on) => {
                if let Some(d) = app.job.as_mut()
                    && let Some(p) = d.job.parts.iter_mut().find(|p| p.number == n)
                {
                    if on && !p.art.contains(&name) {
                        p.art.push(name);
                    } else if !on {
                        p.art.retain(|a| *a != name);
                    }
                    d.dirty = true;
                }
            }
        }
    }
}

/// The Copy to Job, Move to Job and Rename windows.
pub fn window(ctx: &egui::Context, app: &mut UjiApp) {
    let Some(mut form) = app.file_form.take() else {
        return;
    };
    let mut keep = true;
    let mut go: Option<u32> = None;
    let modal = egui::Modal::new(egui::Id::new("file_form")).show(ctx, |ui| {
        ui.set_width(460.0);
        match &mut form {
            FileForm::Transfer {
                from,
                path,
                copy,
                query,
                focus,
            } => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                ui.heading(if *copy {
                    format!("{}  Copy to Job", ph::COPY)
                } else {
                    format!("{}  Move to Job", ph::ARROW_FAT_LINES_RIGHT)
                });
                ui.label(RichText::new(format!("{name} from job {from}")).weak());
                ui.horizontal(|ui| {
                    ui.selectable_value(copy, true, "Copy (both jobs keep it)");
                    ui.selectable_value(copy, false, "Move");
                });
                let r = ui.add(
                    egui::TextEdit::singleline(query)
                        .hint_text(format!(
                            "{}  Job number, customer or title",
                            ph::MAGNIFYING_GLASS
                        ))
                        .desired_width(f32::INFINITY),
                );
                if *focus {
                    r.request_focus();
                    *focus = false;
                }
                let filter = shop_job::catalog::JobFilter {
                    query: query.clone(),
                    show: shop_job::catalog::Show::All,
                };
                let today = UjiApp::today();
                let jobs: Vec<shop_job::Job> = app
                    .catalog
                    .find_jobs(&filter, today)
                    .into_iter()
                    .filter(|j| j.number != *from)
                    .take(10)
                    .cloned()
                    .collect();
                if r.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && let Some(j) = query
                        .trim()
                        .parse::<u32>()
                        .ok()
                        .filter(|n| app.catalog.jobs.contains_key(n) && n != from)
                        .or(jobs.first().map(|j| j.number))
                {
                    go = Some(j);
                }
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        if jobs.is_empty() {
                            ui.label(RichText::new("No job matches.").weak());
                        }
                        for j in &jobs {
                            let row = crate::list::Row {
                                top: vec![
                                    crate::list::Span::strong(j.number.to_string()),
                                    crate::list::Span::plain(
                                        app.catalog.customer_name(&j.customer),
                                    ),
                                ],
                                top_right: None,
                                bottom: Some(crate::list::Span::weak(j.title.clone())),
                                chip: Some((
                                    j.status.name().to_string(),
                                    theme::status_color(j.status),
                                )),
                            };
                            if crate::list::show(ui, &row, false).clicked() {
                                go = Some(j.number);
                            }
                        }
                    });
                ui.add_space(6.0);
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            }
            FileForm::Rename {
                name, focus, path, ..
            } => {
                ui.heading(format!("{}  Rename", ph::PENCIL_SIMPLE));
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                if *focus {
                    r.request_focus();
                    // Select the name without the extension.
                    *focus = false;
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.label(
                    RichText::new("The parts of the job that use the file follow the new name.")
                        .small()
                        .weak(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let changed = path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy() != name.trim());
                    if (ui
                        .add_enabled(
                            changed && !name.trim().is_empty(),
                            egui::Button::new(RichText::new("Rename").strong()),
                        )
                        .clicked()
                        || (enter && changed))
                        && !name.trim().is_empty()
                    {
                        go = Some(0);
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            }
        }
    });
    if modal.should_close() {
        keep = false;
    }
    if let Some(to) = go {
        let done = match &form {
            FileForm::Transfer {
                from, path, copy, ..
            } => transfer(app, *from, path, to, *copy),
            FileForm::Rename {
                job, path, name, ..
            } => rename(app, *job, path, name),
        };
        if done {
            keep = false;
        }
    }
    if keep {
        app.file_form = Some(form);
    }
}

/// A file dropped on job `to` of the job list (Ctrl: copy).
pub fn dropped_on_job(app: &mut UjiApp, drag: &FileDrag, to: u32, copy: bool) {
    if drag.job == to {
        return;
    }
    transfer(app, drag.job, &drag.path, to, copy);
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
