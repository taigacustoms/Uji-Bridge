//! The job sheets of the parts of a job (ROADMAP "Two sheet sizes"): one
//! page for each part with the barcode `<job>-<part>` that the floor
//! programs scan.
//!
//! - **Letter:** the job, the customer, the part, the machine, the
//!   material, the instructions, a picture of the art and check boxes.
//! - **4 × 6 in label** (Nelko thermal printer, 203 dpi): black only, no
//!   gray, no pictures; a barcode module of 3 printer dots.

use std::path::PathBuf;

use chrono::Local;
use shop_job::code128;
use shop_job::{Customer, Job, Part, ShopSettings};

use crate::pdf::{self, Image, LABEL_4X6, Page, Rgb, wrap};

const BLACK: Rgb = (0, 0, 0);
const DARK: Rgb = (43, 42, 51);
const GRAY: Rgb = (110, 110, 118);
const LIGHT: Rgb = (238, 238, 242);
const WHITE: Rgb = (255, 255, 255);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetSize {
    Letter,
    Label4x6,
}

impl SheetSize {
    pub fn name(self) -> &'static str {
        match self {
            SheetSize::Letter => "Letter",
            SheetSize::Label4x6 => "4x6 label",
        }
    }

    /// For the file name: `letter`, `4x6`.
    pub fn slug(self) -> &'static str {
        match self {
            SheetSize::Letter => "letter",
            SheetSize::Label4x6 => "4x6",
        }
    }
}

/// One part on a sheet.
pub struct SheetPart<'a> {
    pub part: &'a Part,
    /// The art picture of the part (a picture or an SVG of its art), if any.
    pub picture: Option<image::RgbaImage>,
    /// The nest sheet of the design program, if it made one.
    pub nest_sheet: Option<PathBuf>,
    /// A mockup with art of this part (Letter only): it shows where the
    /// art goes, in place of the picture of the art.
    pub mockup: Option<SheetMockup>,
}

/// A mockup on the job sheet of a part.
pub struct SheetMockup {
    pub name: String,
    /// The front and the back next to each other.
    pub picture: image::RgbaImage,
    /// The sides and the middle of each (0 to 1 of the width).
    pub sides: Vec<(shop_job::mockup::Side, f32)>,
    /// The size and place of each piece of art of the part.
    pub lines: Vec<String>,
}

pub struct SheetDoc<'a> {
    pub job: &'a Job,
    pub customer: Option<&'a Customer>,
    pub shop: &'a ShopSettings,
    pub logo: Option<&'a [u8]>,
    pub parts: Vec<SheetPart<'a>>,
    /// The computer that prints, for the footer.
    pub by: &'a str,
}

/// Draws the barcode of `text`: the left of the quiet zone at `x`, the top
/// at `y`, `module` mm for each module. Returns the width with the quiet
/// zones.
fn barcode(p: &mut Page, text: &str, x: f64, y: f64, module: f64, height: f64) -> f64 {
    let Some(bars) = code128::bars(text) else {
        return 0.0;
    };
    let left = x + f64::from(code128::QUIET) * module;
    for (start, w) in bars {
        p.rect(
            left + f64::from(start) * module,
            y,
            f64::from(w) * module,
            height,
            Some(BLACK),
            None,
        );
    }
    let total = code128::modules(text).unwrap_or(0) + 2 * code128::QUIET;
    f64::from(total) * module
}

/// The width of the barcode of `text` with its quiet zones, mm.
fn barcode_width(text: &str, module: f64) -> f64 {
    f64::from(code128::modules(text).unwrap_or(0) + 2 * code128::QUIET) * module
}

fn due_text(job: &Job) -> String {
    job.due
        .map(|d| d.format("%a %b %-d, %Y").to_string())
        .unwrap_or_else(|| "—".into())
}

fn work_text(part: &Part) -> String {
    match part.work.program() {
        Some(p) => format!("{} ({p})", part.work.name()),
        None => part.work.name().to_string(),
    }
}

fn picture_image(img: &image::RgbaImage) -> Image {
    Image {
        width: img.width(),
        height: img.height(),
        rgba: img.as_raw().clone(),
    }
}

/// The PDF with one page for each part of `d`.
pub fn build(d: &SheetDoc, size: SheetSize) -> Vec<u8> {
    let mut pages = Vec::new();
    let mut images = Vec::new();
    // The logo is image 0 on the Letter pages.
    let logo = match size {
        SheetSize::Letter => d.logo.and_then(crate::quote_pdf::logo_image),
        SheetSize::Label4x6 => None,
    };
    let logo_size = logo.as_ref().map(|l| (l.width, l.height));
    if let Some(l) = logo {
        images.push(l);
    }
    let total = d.parts.len();
    for (i, sp) in d.parts.iter().enumerate() {
        let page = match size {
            SheetSize::Letter => {
                let shown = sp
                    .mockup
                    .as_ref()
                    .map(|m| &m.picture)
                    .or(sp.picture.as_ref());
                let pic = shown.map(|img| {
                    images.push(picture_image(img));
                    (images.len() - 1, img.width(), img.height())
                });
                letter_page(d, sp, i + 1, total, logo_size, pic)
            }
            SheetSize::Label4x6 => label_page(d, sp, i + 1, total),
        };
        pages.push(page);
    }
    let title = format!("Job {} sheets", d.job.number);
    pdf::write(&pages, &images, &title, "Uji-Bridge")
}

fn letter_page(
    d: &SheetDoc,
    sp: &SheetPart,
    n: usize,
    total: usize,
    logo: Option<(u32, u32)>,
    picture: Option<(usize, u32, u32)>,
) -> Page {
    const L: f64 = 14.0;
    const R: f64 = 215.9 - 14.0;
    let part = sp.part;
    let job = d.job;
    let code = part.barcode(job.number);
    let mut p = Page::letter();

    // The heading: the logo or the shop name, and the barcode at the right.
    if let Some((w, h)) = logo {
        let aspect = f64::from(h) / f64::from(w).max(1.0);
        let (mut lw, mut lh) = (55.0, 55.0 * aspect);
        if lh > 16.0 {
            lh = 16.0;
            lw = lh / aspect;
        }
        p.image(0, L, 10.0, lw, lh);
    } else {
        p.text(L, 18.0, 14.0, true, DARK, d.shop.shop_name.trim());
    }
    let module = 0.42;
    let bw = barcode_width(&code, module);
    barcode(&mut p, &code, R - bw, 9.0, module, 15.0);
    p.text_right(R - 10.0 * module, 29.0, 12.0, true, BLACK, &code);

    // The job and the part, big.
    p.text(L, 40.0, 26.0, true, BLACK, &format!("Job {}", job.number));
    p.text(
        L,
        50.0,
        15.0,
        true,
        DARK,
        &format!(
            "Part {:02} of {}  ·  {}",
            part.number,
            job.parts.len().max(1),
            work_text(part)
        ),
    );
    if job.rush {
        p.rect(R - 32.0, 33.0, 32.0, 10.0, Some(BLACK), None);
        p.text(R - 27.5, 40.5, 16.0, true, WHITE, "RUSH");
    }
    p.line(L, 55.0, R, 55.0, DARK, 0.5);

    // The facts, in two columns.
    let customer = d.customer.map(|c| c.display_name()).unwrap_or_default();
    let contact = d
        .customer
        .map(|c| c.contact().to_string())
        .unwrap_or_default();
    let left: [(&str, String); 4] = [
        ("Customer", customer),
        ("Contact", contact),
        ("Job", job.title.clone()),
        ("Due", due_text(job)),
    ];
    let right: [(&str, String); 3] = [
        ("Quantity", part.quantity.to_string()),
        ("Machine", part.machine.clone()),
        ("Material", part.material.clone()),
    ];
    let mut y = 62.0;
    for (label, value) in &left {
        p.text(L, y, 8.0, false, GRAY, label);
        p.text_fit(L + 22.0, y, 11.0, true, BLACK, value, 80.0);
        y += 7.0;
    }
    let mut y2 = 62.0;
    for (label, value) in &right {
        p.text(L + 108.0, y2, 8.0, false, GRAY, label);
        p.text_fit(L + 128.0, y2, 11.0, true, BLACK, value, R - L - 128.0);
        y2 += 7.0;
    }
    y = y.max(y2) + 2.0;

    // The description, the notes of the part and the instructions.
    let block = |p: &mut Page, y: &mut f64, title: &str, text: &str, max_lines: usize| {
        if text.trim().is_empty() {
            return;
        }
        p.rect(L, *y, R - L, 6.0, Some(LIGHT), None);
        p.text(L + 2.0, *y + 4.3, 9.0, true, DARK, title);
        *y += 10.5;
        let lines = wrap(text.trim(), 10.5, false, R - L - 4.0);
        let n = lines.len();
        for l in lines.into_iter().take(max_lines) {
            p.text(L + 2.0, *y, 10.5, false, BLACK, &l);
            *y += 5.0;
        }
        if n > max_lines {
            p.text(L + 2.0, *y, 9.0, false, GRAY, "(more in Uji-Bridge)");
            *y += 5.0;
        }
        *y += 2.0;
    };
    block(&mut p, &mut y, "What to make", &part.description, 6);
    block(&mut p, &mut y, "Notes for this part", &part.notes, 6);
    block(&mut p, &mut y, "Job instructions", &job.notes, 10);

    // The art: a picture and the file names, or the mockup.
    let footer_top = 279.4 - 34.0;
    if let Some(m) = &sp.mockup {
        mockup_block(&mut p, &mut y, m, picture, footer_top);
    } else if !part.art.is_empty() || picture.is_some() {
        p.rect(L, y, R - L, 6.0, Some(LIGHT), None);
        p.text(L + 2.0, y + 4.3, 9.0, true, DARK, "Art");
        y += 9.0;
        let names: Vec<String> = part.art.iter().take(6).cloned().collect();
        let mut yn = y + 1.5;
        let names_x = if picture.is_some() {
            L + 122.0
        } else {
            L + 2.0
        };
        for name in &names {
            p.text_fit(names_x, yn, 9.0, false, BLACK, name, R - names_x);
            yn += 4.6;
        }
        if part.art.len() > names.len() {
            p.text(
                names_x,
                yn,
                9.0,
                false,
                GRAY,
                &format!("and {} more", part.art.len() - names.len()),
            );
        }
        if let Some((index, w, h)) = picture {
            let max_w = 115.0;
            let max_h = (footer_top - y - 4.0).clamp(20.0, 95.0);
            let aspect = f64::from(h) / f64::from(w).max(1.0);
            let (mut pw, mut ph) = (max_w, max_w * aspect);
            if ph > max_h {
                ph = max_h;
                pw = ph / aspect;
            }
            p.rect(L, y, pw + 4.0, ph + 4.0, None, Some((LIGHT, 0.3)));
            p.image(index, L + 2.0, y + 2.0, pw, ph);
        }
    }

    // The footer: the nest sheet of the design program, check boxes, who
    // printed it.
    let mut fy = footer_top + 4.0;
    if let Some(ns) = &sp.nest_sheet {
        let program = part.work.program().unwrap_or("the design program");
        p.text_fit(
            L,
            fy,
            9.0,
            false,
            GRAY,
            &format!("Nest sheet from {program}: {}", ns.display()),
            R - L,
        );
    }
    fy += 7.0;
    let mut x = L;
    for label in ["Made", "Checked", "Packed"] {
        p.rect(x, fy - 4.0, 4.5, 4.5, None, Some((BLACK, 0.3)));
        p.text(x + 6.5, fy, 10.0, false, BLACK, label);
        x += 32.0;
    }
    p.text(x + 4.0, fy, 10.0, false, BLACK, "By: ____________");
    fy += 9.0;
    p.text(
        L,
        fy,
        8.0,
        false,
        GRAY,
        &format!(
            "Printed {} on {}  ·  page {n} of {total}",
            Local::now().format("%b %-d %Y %-I:%M %p"),
            d.by
        ),
    );
    p.text_right(R, fy, 8.0, false, GRAY, d.shop.shop_name.trim());
    p
}

/// The mockup of a part: the front and the back across the page, then
/// where each piece of art goes.
fn mockup_block(
    p: &mut Page,
    y: &mut f64,
    m: &SheetMockup,
    picture: Option<(usize, u32, u32)>,
    footer_top: f64,
) {
    const L: f64 = 14.0;
    const R: f64 = 215.9 - 14.0;
    p.rect(L, *y, R - L, 6.0, Some(LIGHT), None);
    p.text_fit(
        L + 2.0,
        *y + 4.3,
        9.0,
        true,
        DARK,
        &format!("Mockup: {}", m.name),
        R - L - 4.0,
    );
    *y += 8.0;
    // The lines under the picture: at most 5, two rows each.
    let lines: Vec<Vec<String>> = m
        .lines
        .iter()
        .take(5)
        .map(|l| {
            wrap(l, 9.5, false, R - L - 4.0)
                .into_iter()
                .take(2)
                .collect()
        })
        .collect();
    let text_h: f64 = lines
        .iter()
        .map(|l| l.len() as f64 * 4.4 + 1.0)
        .sum::<f64>()
        + 8.0;
    if let Some((index, w, h)) = picture {
        let max_w = R - L - 4.0;
        let max_h = (footer_top - *y - text_h - 8.0).clamp(30.0, 110.0);
        let aspect = f64::from(h) / f64::from(w).max(1.0);
        let (mut pw, mut ph) = (max_w, max_w * aspect);
        if ph > max_h {
            ph = max_h;
            pw = ph / aspect;
        }
        let x = L + (R - L - pw) / 2.0;
        p.image(index, x, *y, pw, ph);
        *y += ph + 4.5;
        for (side, middle) in &m.sides {
            let label = side.name().to_uppercase();
            let lw = pdf::text_width(&label, 9.0, true);
            p.text(
                x + pw * f64::from(*middle) - lw / 2.0,
                *y,
                9.0,
                true,
                DARK,
                &label,
            );
        }
        *y += 6.0;
    }
    for l in lines {
        for (i, row) in l.iter().enumerate() {
            if *y > footer_top - 2.0 {
                return;
            }
            p.text(
                L + 2.0 + if i > 0 { 4.0 } else { 0.0 },
                *y,
                9.5,
                false,
                BLACK,
                row,
            );
            *y += 4.4;
        }
        *y += 1.0;
    }
}

fn label_page(d: &SheetDoc, sp: &SheetPart, n: usize, total: usize) -> Page {
    const L: f64 = 5.0;
    let (w, h) = LABEL_4X6;
    let r = w - 5.0;
    let part = sp.part;
    let job = d.job;
    let code = part.barcode(job.number);
    let mut p = Page::new(w, h);

    p.text(L, 15.0, 26.0, true, BLACK, &format!("JOB {}", job.number));
    if job.rush {
        p.rect(r - 24.0, 6.0, 24.0, 10.0, Some(BLACK), None);
        p.text(r - 21.0, 13.5, 15.0, true, WHITE, "RUSH");
    }
    p.text(
        L,
        24.0,
        13.0,
        true,
        BLACK,
        &format!(
            "PART {:02}  ·  {}",
            part.number,
            part.work.name().to_uppercase()
        ),
    );

    // The barcode: 3 dots of a 203 dpi printer for each module.
    let module = 3.0 * 25.4 / 203.0;
    let bw = barcode_width(&code, module);
    let bx = ((w - bw) / 2.0).max(0.0);
    barcode(&mut p, &code, bx, 29.0, module, 16.0);
    let tw = pdf::text_width(&code, 12.0, true);
    p.text((w - tw) / 2.0, 50.5, 12.0, true, BLACK, &code);
    p.line(L, 54.0, r, 54.0, BLACK, 0.4);

    let customer = d.customer.map(|c| c.display_name()).unwrap_or_default();
    let mut y = 60.5;
    p.text_fit(L, y, 12.0, true, BLACK, &customer, r - L);
    y += 6.0;
    p.text_fit(L, y, 10.0, false, BLACK, &job.title, r - L);
    y += 7.0;
    for (label, value) in [
        ("Due", due_text(job)),
        ("Qty", part.quantity.to_string()),
        ("Machine", part.machine.clone()),
        ("Material", part.material.clone()),
    ] {
        p.text(L, y, 9.0, false, BLACK, label);
        p.text_fit(L + 18.0, y, 10.0, true, BLACK, &value, r - L - 18.0);
        y += 5.5;
    }
    y += 1.0;
    p.line(L, y, r, y, BLACK, 0.3);
    y += 5.0;
    let mut text = part.description.trim().to_string();
    if !part.notes.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(part.notes.trim());
    }
    if !job.notes.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(job.notes.trim());
    }
    let lines = wrap(&text, 9.0, false, r - L);
    let room = ((h - 12.0 - y) / 4.2).floor().max(0.0) as usize;
    let n_lines = lines.len();
    for l in lines.into_iter().take(room) {
        p.text(L, y, 9.0, false, BLACK, &l);
        y += 4.2;
    }
    if n_lines > room {
        p.text(L, y, 8.0, false, BLACK, "(more in Uji-Bridge)");
    }
    p.text(
        L,
        h - 5.0,
        7.0,
        false,
        BLACK,
        &format!("{n} of {total}  ·  {}", Local::now().format("%b %-d %Y")),
    );
    p.text_right(r, h - 5.0, 7.0, true, BLACK, d.shop.shop_name.trim());
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use shop_job::WorkType;

    fn doc_parts(parts: &[Part]) -> Vec<SheetPart<'_>> {
        parts
            .iter()
            .map(|p| SheetPart {
                part: p,
                picture: Some(image::RgbaImage::from_pixel(
                    40,
                    20,
                    image::Rgba([200, 0, 0, 255]),
                )),
                nest_sheet: None,
                mockup: None,
            })
            .collect()
    }

    #[test]
    fn letter_and_label_sheets() {
        let mut job = Job::new("C1001", "Truck doors");
        job.number = 1042;
        job.rush = true;
        job.notes = "White vinyl, both doors. ".repeat(40);
        let mut a = Part::new(1, WorkType::Vinyl);
        a.art = vec!["logo.svg".into()];
        a.machine = "Vevor 56\"".into();
        let b = Part::new(2, WorkType::Embroidery);
        job.parts = vec![a, b];
        let shop = ShopSettings::default();
        let c = Customer::new("Ana Ruiz");
        let d = SheetDoc {
            job: &job,
            customer: Some(&c),
            shop: &shop,
            logo: None,
            parts: doc_parts(&job.parts),
            by: "PC1",
        };
        for size in [SheetSize::Letter, SheetSize::Label4x6] {
            let pdf = build(&d, size);
            let text = String::from_utf8_lossy(&pdf);
            assert!(text.contains("/Count 2"), "{size:?}");
            assert!(text.ends_with("%%EOF\n"));
            if size == SheetSize::Label4x6 {
                // 101.6 × 152.4 mm = 288 × 432 pt; no pictures on labels.
                assert!(text.contains("/MediaBox [0 0 288 432]"));
                assert!(!text.contains("/Subtype /Image"));
            } else {
                assert!(text.contains("/Subtype /Image"));
            }
        }
        // A part with a mockup shows it in place of its art picture.
        let mut parts = doc_parts(&job.parts);
        parts[1].mockup = Some(SheetMockup {
            name: "Black tee".into(),
            picture: image::RgbaImage::from_pixel(300, 120, image::Rgba([30, 30, 34, 255])),
            sides: vec![
                (shop_job::mockup::Side::Front, 0.25),
                (shop_job::mockup::Side::Back, 0.75),
            ],
            lines: vec![
                "Front: logo.png (Part 02), 3.5 × 2 in, top 2.5 in below the collar".into(),
            ],
        });
        let d2 = SheetDoc { parts, ..d };
        let pdf = build(&d2, SheetSize::Letter);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("(Mockup: Black tee)"));
        assert!(text.contains("(FRONT)") && text.contains("(BACK)"));

        // The barcode is wide enough to scan and fits on the label.
        let module = 3.0 * 25.4 / 203.0;
        let w = barcode_width("1042-01", module);
        assert!(w > 30.0 && w < 101.6 - 4.0, "{w}");
    }

    /// Writes the sheets of a sample job to look at:
    /// `UJI_SAMPLE_OUT=<folder> cargo test sample_sheets -- --ignored`.
    #[test]
    #[ignore]
    fn sample_sheets() {
        let out = PathBuf::from(std::env::var("UJI_SAMPLE_OUT").expect("UJI_SAMPLE_OUT"));
        let mut job = Job::new("C1001", "Hard hat decals and shop shirts");
        job.number = 1042;
        job.rush = true;
        job.due = chrono::NaiveDate::from_ymd_opt(2026, 11, 20);
        job.notes = "Logo in white on the red hats. Proof approved by email on Nov 16.".into();
        let mut a = Part::new(1, WorkType::Vinyl);
        a.description = "2 in round hard hat decals, white".into();
        a.quantity = 40;
        a.machine = "Silhouette Cameo 4 (roll)".into();
        a.material = "Oracal 651 white".into();
        a.art = vec!["hat-logo.svg".into()];
        let mut b = Part::new(2, WorkType::Embroidery);
        b.description = "Left chest logo on 12 shirts".into();
        b.quantity = 12;
        b.machine = "Tajima TMEX-C1201".into();
        job.parts = vec![a, b];
        let shop = ShopSettings {
            shop_name: "Lucky Star Printing".into(),
            ..Default::default()
        };
        let mut c = Customer::new("Ana Ruiz");
        c.company = "Ruiz Roofing".into();
        c.phone = "785-555-0100".into();
        let logo = std::env::var("UJI_SAMPLE_LOGO")
            .ok()
            .and_then(|p| std::fs::read(p).ok());
        let d = SheetDoc {
            job: &job,
            customer: Some(&c),
            shop: &shop,
            logo: logo.as_deref(),
            parts: doc_parts(&job.parts),
            by: "DESIGN-1",
        };
        std::fs::write(out.join("sheets-letter.pdf"), build(&d, SheetSize::Letter)).unwrap();
        std::fs::write(out.join("sheets-4x6.pdf"), build(&d, SheetSize::Label4x6)).unwrap();
    }
}
