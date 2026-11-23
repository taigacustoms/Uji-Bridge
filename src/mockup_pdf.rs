//! The mockup sheet: one Letter page for each mockup of a job, with the
//! front and the back of the product, a table of where each piece of art
//! goes and its size, and a line for the customer's approval.

use std::path::Path;

use chrono::Local;
use shop_job::mockup::{Garment, Mockup, Side};
use shop_job::{Customer, Job, ShopSettings};

use crate::garments;
use crate::mockup_render::{self, ArtCache};
use crate::pdf::{self, Image, Page, Rgb, wrap};

const BLACK: Rgb = (0, 0, 0);
const DARK: Rgb = (43, 42, 51);
const GRAY: Rgb = (110, 110, 118);
const LIGHT: Rgb = (238, 238, 242);

/// Pixels for each inch of the product in the pictures of the sheet.
const PX_PER_IN: f32 = 36.0;

pub struct MockupDoc<'a> {
    pub job: &'a Job,
    pub customer: Option<&'a Customer>,
    pub shop: &'a ShopSettings,
    pub logo: Option<&'a [u8]>,
    /// The art folder of the job.
    pub folder: &'a Path,
}

fn image_of(img: &image::RgbaImage) -> Image {
    Image {
        width: img.width(),
        height: img.height(),
        rgba: img.as_raw().clone(),
    }
}

/// The PDF of the mockups of the job (one page each).
pub fn build(d: &MockupDoc, cache: &mut ArtCache) -> Vec<u8> {
    let mut images = Vec::new();
    let logo = d.logo.and_then(crate::quote_pdf::logo_image);
    let logo_size = logo.as_ref().map(|l| (l.width, l.height));
    if let Some(l) = logo {
        images.push(l);
    }
    let total = d.job.mockups.len();
    let mut pages = Vec::new();
    for (i, m) in d.job.mockups.iter().enumerate() {
        let mut pics = Vec::new();
        for side in Side::ALL {
            if let Some(p) = mockup_render::side_picture(m, side, d.folder, cache, PX_PER_IN) {
                images.push(image_of(&p));
                pics.push((side, images.len() - 1, p.width(), p.height()));
            }
        }
        let lines = mockup_render::lines(m, d.folder, cache, None);
        pages.push(page(d, m, &pics, &lines, logo_size, i + 1, total));
    }
    pdf::write(
        &pages,
        &images,
        &format!("Job {} mockups", d.job.number),
        "Uji-Bridge",
    )
}

fn product_text(m: &Mockup) -> String {
    match m.garment {
        Garment::Picture => "Photo of the product".to_string(),
        g => format!("{}, {}", g.name(), garments::color_name(m.color)),
    }
}

fn page(
    d: &MockupDoc,
    m: &Mockup,
    pics: &[(Side, usize, u32, u32)],
    lines: &[String],
    logo: Option<(u32, u32)>,
    n: usize,
    total: usize,
) -> Page {
    const L: f64 = 14.0;
    const R: f64 = 215.9 - 14.0;
    let mut p = Page::letter();

    // The heading: the logo or the shop name; "Mockup" and the job.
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
    p.text_right(R, 18.0, 20.0, true, BLACK, "MOCKUP");
    p.text_right(
        R,
        25.0,
        10.0,
        false,
        GRAY,
        &format!("Job {}  ·  {n} of {total}", d.job.number),
    );
    p.line(L, 30.0, R, 30.0, DARK, 0.5);

    let name = if m.name.trim().is_empty() {
        m.garment.name()
    } else {
        m.name.trim()
    };
    p.text_fit(L, 40.0, 18.0, true, BLACK, name, R - L);
    let customer = d.customer.map(|c| c.display_name()).unwrap_or_default();
    let facts = [
        ("Customer", customer),
        ("Job", d.job.title.clone()),
        ("Product", product_text(m)),
    ];
    let mut y = 48.0;
    for (label, value) in &facts {
        p.text(L, y, 8.0, false, GRAY, label);
        p.text_fit(L + 22.0, y, 11.0, true, BLACK, value, R - L - 22.0);
        y += 6.5;
    }
    y += 2.0;

    // The front and the back, next to each other, at the same scale.
    if pics.is_empty() {
        p.text(
            L,
            y + 6.0,
            11.0,
            false,
            GRAY,
            "No picture of the product yet.",
        );
        y += 14.0;
    } else {
        let gap = 8.0;
        let box_w = (R - L - gap * (pics.len() as f64 - 1.0)) / pics.len() as f64;
        let box_h = 110.0;
        // One scale for both sides: the widest and the tallest fit.
        let max_w = pics.iter().map(|x| f64::from(x.2)).fold(1.0, f64::max);
        let max_h = pics.iter().map(|x| f64::from(x.3)).fold(1.0, f64::max);
        let k = (box_w / max_w).min(box_h / max_h);
        // The height that the pictures use at this scale.
        let used_h = max_h * k;
        let mut x = L;
        for (side, index, w, h) in pics {
            let (pw, ph) = (f64::from(*w) * k, f64::from(*h) * k);
            p.image(
                *index,
                x + (box_w - pw) / 2.0,
                y + (used_h - ph) / 2.0,
                pw,
                ph,
            );
            let label = side.name().to_uppercase();
            let lw = pdf::text_width(&label, 10.0, true);
            p.text(
                x + (box_w - lw) / 2.0,
                y + used_h + 6.0,
                10.0,
                true,
                DARK,
                &label,
            );
            x += box_w + gap;
        }
        y += used_h + 13.0;
    }

    // Where each piece of art goes.
    p.rect(L, y, R - L, 6.0, Some(LIGHT), None);
    p.text(L + 2.0, y + 4.3, 9.0, true, DARK, "Art: size and place");
    y += 11.0;
    if lines.is_empty() {
        p.text(L + 2.0, y, 10.0, false, GRAY, "No art on this mockup yet.");
        y += 6.0;
    }
    let footer = 279.4 - 30.0;
    for line in lines {
        for (i, l) in wrap(line, 10.0, false, R - L - 4.0).into_iter().enumerate() {
            if y > footer - 6.0 {
                break;
            }
            p.text(
                L + 2.0 + if i > 0 { 4.0 } else { 0.0 },
                y,
                10.0,
                false,
                BLACK,
                &l,
            );
            y += 4.8;
        }
        y += 1.2;
    }

    // The approval line and who printed it.
    let mut fy = footer + 6.0;
    p.text(
        L,
        fy,
        10.0,
        false,
        BLACK,
        "Approved by: ______________________",
    );
    p.text(L + 100.0, fy, 10.0, false, BLACK, "Date: ____________");
    fy += 7.0;
    p.text(
        L,
        fy,
        8.0,
        false,
        GRAY,
        "The colors on paper and on a screen are close to the real colors, not exact.",
    );
    fy += 5.0;
    p.text(
        L,
        fy,
        8.0,
        false,
        GRAY,
        &format!("Printed {}", Local::now().format("%b %-d %Y %-I:%M %p")),
    );
    p.text_right(R, fy, 8.0, false, GRAY, d.shop.shop_name.trim());
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use shop_job::mockup::Placement;

    #[test]
    fn a_page_for_each_mockup() {
        let dir = std::env::temp_dir().join(format!("uji-mockup-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        RgbaImage::from_pixel(200, 100, Rgba([226, 52, 58, 255]))
            .save(dir.join("logo.png"))
            .unwrap();
        let mut job = Job::new("C1001", "Team shirts");
        job.number = 1042;
        let mut tee = Mockup::new(Garment::TShirt);
        tee.placements.push(Placement {
            art: "logo.png".into(),
            width: 1100,
            top: 300,
            ..Default::default()
        });
        job.mockups.push(tee);
        job.mockups.push(Mockup::new(Garment::Cap));
        let shop = ShopSettings::default();
        let d = MockupDoc {
            job: &job,
            customer: None,
            shop: &shop,
            logo: None,
            folder: &dir,
        };
        let bytes = build(&d, &mut ArtCache::new());
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.starts_with("%PDF"));
        assert_eq!(text.matches("/Type /Page ").count(), 2, "one page each");
        // The pages draw in the sheet window.
        let pages = crate::sheet_view::render_pages(bytes, 40.0, false).unwrap();
        assert_eq!(pages.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
