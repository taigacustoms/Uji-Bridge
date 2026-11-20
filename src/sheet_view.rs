//! The sheet window: a job sheet or label (a PDF) in Uji-Bridge, with Print.
//!
//! The pages are drawn with hayro (PDF in pure Rust, the standard PDF fonts
//! built in), so no PDF program opens. Print draws each page again at the
//! resolution of the paper and gives the pictures to the printing of
//! Windows (.NET, `print_pages.ps1`) in a process without a window, on its
//! own thread: the window never waits for the printer.
//!
//! A 4 × 6 label is drawn at 203 dpi (the Nelko), black and white with no
//! gray edges, so the bars of the barcode stay sharp on a thermal printer.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, RichText};
use egui_phosphor::regular as ph;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

use crate::app::UjiApp;

/// The resolution of the preview on the screen.
const SCREEN_DPI: f32 = 150.0;
/// The resolution of a Letter page for the printer.
const LETTER_DPI: f32 = 300.0;
/// The resolution of the thermal label printer (Nelko: 203 dpi).
const LABEL_DPI: f32 = 203.0;

/// A page drawn as a picture.
pub struct PagePicture {
    pub width: u32,
    pub height: u32,
    /// RGBA, 4 bytes per pixel, not premultiplied.
    pub rgba: Vec<u8>,
    /// The size of the page, 1/100 in.
    pub size_hundredths: (u32, u32),
}

/// A label (4 × 6 in or smaller) or a sheet (Letter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    Letter,
    Label,
}

impl Paper {
    /// By the size of the first page: up to 4.5 × 6.5 in is a label.
    pub fn of(size_hundredths: (u32, u32)) -> Self {
        let (w, h) = size_hundredths;
        if w.min(h) <= 450 && w.max(h) <= 650 {
            Paper::Label
        } else {
            Paper::Letter
        }
    }

    fn dpi(self) -> f32 {
        match self {
            Paper::Letter => LETTER_DPI,
            Paper::Label => LABEL_DPI,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Paper::Letter => "Letter sheet",
            Paper::Label => "4 × 6 label",
        }
    }
}

/// Draws every page of a PDF at `dpi`. `crisp`: black and white, no gray
/// edges (thermal labels).
pub fn render_pages(pdf_bytes: Vec<u8>, dpi: f32, crisp: bool) -> Result<Vec<PagePicture>, String> {
    let pdf = Pdf::new(pdf_bytes).map_err(|e| format!("not a PDF that can be read ({e:?})"))?;
    let cache = RenderCache::new();
    let scale = dpi / 72.0;
    let settings = RenderSettings {
        aliasing_threshold: crisp.then_some(128),
        ..Default::default()
    };
    let mut out = Vec::new();
    for page in pdf.pages().iter() {
        let (w_pt, h_pt) = page.render_dimensions();
        let pix = render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &settings,
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                // White paper: hayro's default is transparent, and the
                // empty parts of a page then showed the dark window.
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let (width, height) = (u32::from(pix.width()), u32::from(pix.height()));
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        // The pixels are premultiplied; the page is on opaque white, so
        // this is exact (alpha 255) and only matters for odd pages.
        for p in pix.data() {
            let un = |c: u8| {
                if p.a == 0 {
                    0
                } else {
                    (u16::from(c) * 255 / u16::from(p.a)).min(255) as u8
                }
            };
            rgba.extend_from_slice(&[un(p.r), un(p.g), un(p.b), p.a]);
        }
        if crisp {
            // Pure black or white: a thermal printer has no gray.
            for px in rgba.as_chunks_mut::<4>().0 {
                let dark = (u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2])) < 3 * 128
                    && px[3] > 127;
                let v = if dark { 0 } else { 255 };
                px.copy_from_slice(&[v, v, v, 255]);
            }
        }
        let hundredths = |pt: f32| (pt / 72.0 * 100.0).round() as u32;
        out.push(PagePicture {
            width,
            height,
            rgba,
            size_hundredths: (hundredths(w_pt), hundredths(h_pt)),
        });
    }
    if out.is_empty() {
        return Err("the PDF has no pages".into());
    }
    Ok(out)
}

/// The names of the printers of this computer, and the default one.
pub fn printers() -> (Vec<String>, Option<String>) {
    #[cfg(windows)]
    {
        let mut names: Vec<String> = printers::get_printers()
            .into_iter()
            .map(|p| p.system_name)
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        let default = printers::get_default_printer().map(|p| p.system_name);
        (names, default)
    }
    #[cfg(not(windows))]
    {
        (Vec::new(), None)
    }
}

/// What the print thread says when it ends.
type PrintResult = Arc<Mutex<Option<Result<String, String>>>>;

/// An open sheet window.
pub struct SheetView {
    pub path: PathBuf,
    pub paper: Paper,
    pages: Vec<PagePicture>,
    textures: Vec<egui::TextureHandle>,
    /// 1.0: the page fits the width of the window.
    zoom: f32,
    printers: Vec<String>,
    pub printer: String,
    pub copies: u32,
    printing: Option<PrintResult>,
    pub error: Option<String>,
}

impl SheetView {
    /// Reads and draws the PDF.
    pub fn open(path: &Path, settings: &crate::settings::Settings) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let pages = render_pages(bytes, SCREEN_DPI, false)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let paper = Paper::of(pages[0].size_hundredths);
        let (names, default) = printers();
        let remembered = match paper {
            Paper::Letter => &settings.printer_letter,
            Paper::Label => &settings.printer_label,
        };
        let printer = if names.iter().any(|n| n == remembered) {
            remembered.clone()
        } else {
            default.unwrap_or_default()
        };
        Ok(SheetView {
            path: path.to_path_buf(),
            paper,
            pages,
            textures: Vec::new(),
            zoom: 1.0,
            printers: names,
            printer,
            copies: 1,
            printing: None,
            error: None,
        })
    }

    /// Starts printing on its own thread.
    fn print(&mut self) {
        let printer = self.printer.clone();
        let copies = self.copies.max(1);
        let path = self.path.clone();
        let paper = self.paper;
        let result: PrintResult = Arc::new(Mutex::new(None));
        self.printing = Some(result.clone());
        self.error = None;
        std::thread::spawn(move || {
            let r = print_pdf(&path, paper, &printer, copies, None)
                .map(|n| format!("{n} page(s) sent to {printer}."));
            if let Ok(mut slot) = result.lock() {
                *slot = Some(r);
            }
        });
    }
}

/// Prints the PDF at `path` on `printer` (Windows). `to_file`: print into
/// that file (a test with a PDF printer). Returns the number of pages.
pub fn print_pdf(
    path: &Path,
    paper: Paper,
    printer: &str,
    copies: u32,
    to_file: Option<&Path>,
) -> Result<usize, String> {
    if printer.trim().is_empty() {
        return Err("Choose a printer.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let crisp = paper == Paper::Label;
    let pages = render_pages(bytes, paper.dpi(), crisp)?;
    let dir = std::env::temp_dir().join(format!(
        "uji-bridge-print-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let result = (|| {
        for (i, p) in pages.iter().enumerate() {
            let img = image::RgbaImage::from_raw(p.width, p.height, p.rgba.clone())
                .ok_or("a page picture has the wrong size")?;
            let f = dir.join(format!("page-{:03}.png", i + 1));
            img.save_with_format(&f, image::ImageFormat::Png)
                .map_err(|e| format!("{}: {e}", f.display()))?;
        }
        let script = dir.join("print_pages.ps1");
        std::fs::write(&script, include_str!("print_pages.ps1")).map_err(|e| e.to_string())?;
        let (w, h) = pages[0].size_hundredths;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Uji-Bridge".into());
        let args = print_args(
            &script,
            &dir,
            printer,
            (w, h),
            copies,
            crisp,
            &name,
            to_file,
        );
        run_hidden("powershell", &args)?;
        Ok(pages.len())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// The arguments of `powershell` for `print_pages.ps1`.
#[allow(clippy::too_many_arguments)]
pub fn print_args(
    script: &Path,
    folder: &Path,
    printer: &str,
    size_hundredths: (u32, u32),
    copies: u32,
    crisp: bool,
    name: &str,
    to_file: Option<&Path>,
) -> Vec<String> {
    let mut a = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-File".into(),
        script.display().to_string(),
        "-Printer".into(),
        printer.to_string(),
        "-Folder".into(),
        folder.display().to_string(),
        "-Width".into(),
        size_hundredths.0.to_string(),
        "-Height".into(),
        size_hundredths.1.to_string(),
        "-Copies".into(),
        copies.max(1).to_string(),
        "-Crisp".into(),
        if crisp { "1" } else { "0" }.into(),
        "-Name".into(),
        name.to_string(),
    ];
    if let Some(f) = to_file {
        a.push("-ToFile".into());
        a.push(f.display().to_string());
    }
    a
}

/// Runs a program without a window and returns its error text if it fails.
fn run_hidden(program: &str, args: &[String]) -> Result<(), String> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes.
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    // The first line of PowerShell's error is the message.
    let line = err
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("the printing of Windows failed");
    Err(line
        .trim_start_matches("Exception calling \"Print\" with \"0\" argument(s): ")
        .to_string())
}

/// Opens a sheet or label in the sheet window (instead of a PDF program).
pub fn show(app: &mut UjiApp, path: PathBuf) {
    match SheetView::open(&path, &app.settings) {
        Ok(v) => app.sheet = Some(v),
        Err(e) => app.error(format!("The sheet cannot be shown: {e}")),
    }
}

/// The sheet window.
pub fn window(ctx: &egui::Context, app: &mut UjiApp) {
    let Some(v) = &mut app.sheet else { return };
    // The end of a print.
    let mut done: Option<Result<String, String>> = None;
    if let Some(r) = &v.printing {
        if let Some(x) = r.lock().ok().and_then(|mut s| s.take()) {
            done = Some(x);
            v.printing = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    if v.textures.is_empty() {
        for (i, p) in v.pages.iter().enumerate() {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [p.width as usize, p.height as usize],
                &p.rgba,
            );
            v.textures.push(ctx.load_texture(
                format!("sheet-page-{i}"),
                img,
                egui::TextureOptions::LINEAR,
            ));
        }
    }
    let mut open = true;
    let mut print = false;
    let mut open_pdf = false;
    let title = v
        .path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let job_part = v
        .path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    egui::Window::new(format!(
        "{}  {} — {}",
        ph::PRINTER,
        v.paper.name(),
        job_part
    ))
    .id(egui::Id::new("sheet_view"))
    .open(&mut open)
    .default_width(if v.paper == Paper::Label {
        460.0
    } else {
        720.0
    })
    .default_height(820.0)
    .collapsible(false)
    .resizable(true)
    .show(ctx, |ui| {
        // The print row.
        ui.horizontal_wrapped(|ui| {
            ui.label("Printer");
            egui::ComboBox::from_id_salt("sheet_printer")
                .width(220.0)
                .selected_text(if v.printer.is_empty() {
                    "Choose a printer"
                } else {
                    &v.printer
                })
                .show_ui(ui, |ui| {
                    for n in &v.printers {
                        ui.selectable_value(&mut v.printer, n.clone(), n);
                    }
                });
            ui.label("Copies");
            ui.add(egui::DragValue::new(&mut v.copies).range(1..=99));
            let busy = v.printing.is_some();
            let label = if busy {
                format!("{}  Printing…", ph::HOURGLASS)
            } else {
                format!("{}  Print", ph::PRINTER)
            };
            if ui
                .add_enabled(
                    !busy && !v.printer.is_empty(),
                    egui::Button::new(RichText::new(label).strong()),
                )
                .on_hover_text("Print at the real size, with no margins.")
                .clicked()
            {
                print = true;
            }
            if ui
                .button(format!("{}  Open in PDF program", ph::ARROW_SQUARE_OUT))
                .on_hover_text("Open the PDF in the PDF program of Windows instead.")
                .clicked()
            {
                open_pdf = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{title} · {} page(s)", v.pages.len()))
                    .small()
                    .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Fit").clicked() {
                    v.zoom = 1.0;
                }
                ui.add(
                    egui::Slider::new(&mut v.zoom, 0.5..=3.0)
                        .show_value(false)
                        .text("Zoom"),
                );
            });
        });
        if let Some(e) = &v.error {
            ui.colored_label(egui::Color32::from_rgb(226, 52, 58), e);
        }
        ui.separator();
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail = ui.available_width().max(100.0) - 8.0;
                for (i, t) in v.textures.iter().enumerate() {
                    let p = &v.pages[i];
                    let w = avail * v.zoom;
                    let h = w * p.height as f32 / p.width.max(1) as f32;
                    egui::Frame::NONE
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(120)))
                        .show(ui, |ui| {
                            ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(w, h)));
                        });
                    if v.pages.len() > 1 {
                        ui.label(
                            RichText::new(format!("Page {} of {}", i + 1, v.pages.len()))
                                .small()
                                .weak(),
                        );
                    }
                    ui.add_space(8.0);
                }
            });
    });
    if print {
        // Remember the printer of this kind of paper.
        match v.paper {
            Paper::Letter => app.settings.printer_letter = v.printer.clone(),
            Paper::Label => app.settings.printer_label = v.printer.clone(),
        }
        crate::settings::save(&app.settings);
        if let Some(v) = &mut app.sheet {
            v.print();
        }
    }
    if open_pdf {
        let p = app.sheet.as_ref().map(|v| v.path.clone());
        if let Some(p) = p {
            app.open_folder(p);
        }
    }
    match done {
        Some(Ok(m)) => app.info(m),
        Some(Err(e)) => {
            if let Some(v) = &mut app.sheet {
                v.error = Some(format!("Not printed: {e}"));
            }
            app.error(format!("Not printed: {e}"));
        }
        None => {}
    }
    if !open {
        app.sheet = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF from Uji-Bridge's own writer.
    fn pdf(size: (f64, f64)) -> Vec<u8> {
        let mut page = crate::pdf::Page::new(size.0, size.1);
        page.rect(10.0, 10.0, 20.0, 20.0, Some(crate::pdf::BLACK), None);
        page.text(12.0, 50.0, 12.0, false, crate::pdf::BLACK, "1001-01");
        crate::pdf::write(&[page], &[], "test", "test")
    }

    #[test]
    fn a_letter_page_is_drawn_at_its_size() {
        let pages = render_pages(pdf(crate::pdf::LETTER), 100.0, false).unwrap();
        assert_eq!(pages.len(), 1);
        let p = &pages[0];
        // 8.5 × 11 in at 100 dpi (hayro cuts a part pixel off).
        assert!(
            p.width.abs_diff(850) <= 1 && p.height.abs_diff(1100) <= 1,
            "{} x {}",
            p.width,
            p.height
        );
        assert_eq!(p.size_hundredths, (850, 1100));
        assert_eq!(Paper::of(p.size_hundredths), Paper::Letter);
        // The page is white paper: an empty corner is opaque white (it was
        // transparent, and the window showed through).
        let corner = &p.rgba[..4];
        assert_eq!(corner, &[255, 255, 255, 255]);
        let last = &p.rgba[p.rgba.len() - 4..];
        assert_eq!(last, &[255, 255, 255, 255]);
        // The black square is there (not a white page).
        let dark = p
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 64)
            .count();
        assert!(dark > 1000, "{dark} dark pixels");
    }

    /// A label: 203 dpi, black and white only, so the barcode stays sharp.
    #[test]
    fn a_label_is_black_and_white_at_203_dpi() {
        let pages = render_pages(pdf(crate::pdf::LABEL_4X6), LABEL_DPI, true).unwrap();
        let p = &pages[0];
        assert_eq!(p.size_hundredths, (400, 600));
        assert_eq!(Paper::of(p.size_hundredths), Paper::Label);
        assert!(
            p.width.abs_diff(812) <= 1 && p.height.abs_diff(1218) <= 1,
            "{} x {}",
            p.width,
            p.height
        );
        assert!(
            p.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| (px[0] == 0 || px[0] == 255) && px[0] == px[1] && px[1] == px[2])
        );
    }

    #[test]
    fn not_a_pdf_is_an_error() {
        assert!(render_pages(b"hello".to_vec(), 100.0, false).is_err());
    }

    #[test]
    fn the_print_arguments() {
        let a = print_args(
            Path::new("s.ps1"),
            Path::new("pages"),
            "Nelko Label Printer",
            (400, 600),
            0,
            true,
            "sheet-4x6.pdf",
            None,
        );
        let at = |k: &str| a[a.iter().position(|x| x == k).unwrap() + 1].clone();
        assert_eq!(at("-Printer"), "Nelko Label Printer");
        assert_eq!(at("-Width"), "400");
        assert_eq!(at("-Height"), "600");
        assert_eq!(at("-Copies"), "1");
        assert_eq!(at("-Crisp"), "1");
        assert!(!a.contains(&"-ToFile".to_string()));
    }

    /// A real print on this computer, into a PDF file, with "Microsoft
    /// Print to PDF" (no paper). Run it by hand: `cargo test -- --ignored`.
    /// `UJI_PRINT_PDF` = a PDF to print too (a real sheet); `UJI_PRINT_OUT` =
    /// a folder that keeps the printed files to look at.
    #[test]
    #[ignore]
    fn print_to_the_pdf_printer() {
        let dir = std::env::temp_dir().join(format!("uji-print-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let label = dir.join("sheet-4x6.pdf");
        std::fs::write(&label, pdf(crate::pdf::LABEL_4X6)).unwrap();
        let mut jobs = vec![(label, Paper::Label, (400, 600))];
        if let Ok(p) = std::env::var("UJI_PRINT_PDF") {
            let p = PathBuf::from(p);
            let first = render_pages(std::fs::read(&p).unwrap(), 72.0, false).unwrap();
            let size = first[0].size_hundredths;
            jobs.push((p, Paper::of(size), size));
        }
        for (i, (src, paper, (w0, h0))) in jobs.into_iter().enumerate() {
            let out = dir.join(format!("printed-{i}.pdf"));
            let n = print_pdf(&src, paper, "Microsoft Print to PDF", 1, Some(&out)).unwrap();
            assert!(n >= 1);
            let printed = render_pages(std::fs::read(&out).unwrap(), 100.0, false).unwrap();
            // The page has the size of the paper, and the drawing is on it.
            let (w, h) = printed[0].size_hundredths;
            assert!(
                w.abs_diff(w0) <= 2 && h.abs_diff(h0) <= 2,
                "{w} x {h}, not {w0} x {h0}"
            );
            assert!(
                printed[0]
                    .rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|px| px[0] < 64)
                    .count()
                    > 100
            );
            if let Ok(keep) = std::env::var("UJI_PRINT_OUT") {
                std::fs::copy(&out, PathBuf::from(keep).join(format!("printed-{i}.pdf"))).unwrap();
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
