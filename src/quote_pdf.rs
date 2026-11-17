//! The PDF of a quote for the customer: the shop logo and address, the
//! customer, the lines (the price only: the cost, markup and labor stay in
//! the shop), the totals with the tax and the deposit, the message and the
//! terms.

use chrono::{Days, Local};
use shop_job::quote::{Quote, ShopSettings, money, number};
use shop_job::{Customer, Job};

use crate::pdf::{self, Image, Page, Rgb, text_width, wrap};

const LEFT: f64 = 16.0;
const RIGHT: f64 = 215.9 - 16.0;
const BOTTOM: f64 = 279.4 - 22.0;
const DARK: Rgb = (43, 42, 51);
const GRAY: Rgb = (110, 110, 118);
const LIGHT: Rgb = (238, 238, 242);
const WHITE: Rgb = (255, 255, 255);

/// The columns of the table: the right edge of quantity, unit price, amount.
const QTY_R: f64 = 140.0;
const UNIT_R: f64 = 170.0;

pub struct QuoteDoc<'a> {
    pub quote: &'a Quote,
    pub job: &'a Job,
    pub customer: Option<&'a Customer>,
    pub shop: &'a ShopSettings,
    /// The shop logo (PNG bytes).
    pub logo: Option<&'a [u8]>,
}

pub(crate) fn logo_image(png: &[u8]) -> Option<Image> {
    let img = image::load_from_memory(png).ok()?.into_rgba8();
    // Big logos are made smaller: 1200 px is plenty for print.
    let img = if img.width() > 1200 {
        let h = (f64::from(img.height()) * 1200.0 / f64::from(img.width()))
            .round()
            .max(1.0) as u32;
        image::imageops::resize(&img, 1200, h, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    Some(Image {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

/// The table head on a page, at `y`; returns the y of the first row.
fn table_head(p: &mut Page, y: f64) -> f64 {
    p.rect(LEFT, y, RIGHT - LEFT, 7.0, Some(DARK), None);
    p.text(LEFT + 2.0, y + 4.8, 9.0, true, WHITE, "Description");
    p.text_right(QTY_R, y + 4.8, 9.0, true, WHITE, "Qty");
    p.text_right(UNIT_R, y + 4.8, 9.0, true, WHITE, "Unit price");
    p.text_right(RIGHT - 2.0, y + 4.8, 9.0, true, WHITE, "Amount");
    y + 7.0
}

pub fn build(d: &QuoteDoc) -> Vec<u8> {
    let q = d.quote;
    let t = q.totals();
    let mut images = Vec::new();
    let logo = d.logo.and_then(logo_image);
    let mut pages = vec![Page::letter()];
    let p = pages.last_mut().expect("a page");

    // The heading: the logo (or the shop name) at the left, QUOTE at the right.
    let mut y_left = 14.0;
    if let Some(img) = logo {
        let aspect = f64::from(img.height) / f64::from(img.width).max(1.0);
        let (mut w, mut h) = (80.0, 80.0 * aspect);
        if h > 26.0 {
            h = 26.0;
            w = h / aspect;
        }
        p.image(0, LEFT, y_left, w, h);
        images.push(img);
        y_left += h + 5.0;
    } else if !d.shop.shop_name.trim().is_empty() {
        p.text(
            LEFT,
            y_left + 8.0,
            18.0,
            true,
            DARK,
            d.shop.shop_name.trim(),
        );
        y_left += 14.0;
    }
    p.text_right(RIGHT, 22.0, 24.0, true, DARK, "QUOTE");
    let date = q.stamp.created.with_timezone(&Local).date_naive();
    let valid = date + Days::new(u64::from(q.valid_days));
    let mut yr = 30.0;
    for (label, value) in [
        ("Quote", q.name()),
        ("Date", date.format("%b %-d, %Y").to_string()),
        ("Valid until", valid.format("%b %-d, %Y").to_string()),
        ("Job", d.job.number.to_string()),
    ] {
        p.text_right(RIGHT - 34.0, yr, 9.0, false, GRAY, label);
        p.text_right(RIGHT, yr, 9.0, true, DARK, &value);
        yr += 5.0;
    }

    // The shop at the left, the customer at the right.
    let mut y = y_left;
    let shop_lines: Vec<String> = [
        d.shop.shop_name.trim().to_string(),
        d.shop.address.trim().to_string(),
        d.shop.phone.trim().to_string(),
        d.shop.email.trim().to_string(),
        d.shop.website.trim().to_string(),
    ]
    .into_iter()
    .flat_map(|s| s.lines().map(str::to_string).collect::<Vec<_>>())
    .filter(|s| !s.trim().is_empty())
    .collect();
    for (i, line) in shop_lines.iter().enumerate() {
        p.text(
            LEFT,
            y + 4.0,
            9.0,
            i == 0,
            if i == 0 { DARK } else { GRAY },
            line,
        );
        y += 4.6;
    }
    let mut yc = yr + 4.0;
    p.text(120.0, yc, 8.0, true, GRAY, "PREPARED FOR");
    yc += 5.0;
    if let Some(c) = d.customer {
        let lines: Vec<String> = [
            c.name.trim(),
            c.company.trim(),
            c.phone.trim(),
            c.email.trim(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
        for (i, line) in lines.iter().enumerate() {
            p.text_fit(
                120.0,
                yc,
                if i == 0 { 10.0 } else { 9.0 },
                i == 0,
                DARK,
                line,
                RIGHT - 120.0,
            );
            yc += 4.8;
        }
        if q.tax_exempt && !c.tax_id.trim().is_empty() {
            p.text_fit(
                120.0,
                yc,
                8.0,
                false,
                GRAY,
                &format!("Tax exempt: {}", c.tax_id.trim()),
                RIGHT - 120.0,
            );
            yc += 4.8;
        }
    }

    // The job.
    y = y.max(yc) + 6.0;
    let mut job_text = d.job.title.trim().to_string();
    if let Some(due) = d.job.due {
        job_text = format!("{job_text}   ·   Needed by {}", due.format("%b %-d, %Y"));
    }
    if q.rush {
        job_text = format!("{job_text}   ·   RUSH");
    }
    p.text_fit(LEFT, y, 11.0, true, DARK, &job_text, RIGHT - LEFT);
    y += 5.0;

    // The lines.
    y = table_head(p, y);
    let desc_w = QTY_R - 24.0 - LEFT;
    let mut shade = false;
    for (l, amount) in q.lines.iter().zip(&t.lines) {
        let desc = if l.description.trim().is_empty() {
            l.work.name().to_string()
        } else {
            l.description.trim().to_string()
        };
        let desc_lines = wrap(&desc, 9.5, false, desc_w);
        let h = 4.0 + 4.6 * desc_lines.len() as f64 + 1.5;
        if y + h > BOTTOM {
            pages.push(Page::letter());
            let p2 = pages.last_mut().expect("a page");
            y = table_head(p2, 16.0);
        }
        let p = pages.last_mut().expect("a page");
        if shade {
            p.rect(LEFT, y, RIGHT - LEFT, h, Some(LIGHT), None);
        }
        shade = !shade;
        p.text(
            LEFT + 2.0,
            y + 3.6,
            7.0,
            true,
            GRAY,
            &l.work.name().to_uppercase(),
        );
        for (i, dl) in desc_lines.iter().enumerate() {
            p.text(
                LEFT + 2.0,
                y + 7.8 + 4.6 * i as f64,
                9.5,
                false,
                pdf::BLACK,
                dl,
            );
        }
        let row_y = y + 7.8;
        p.text_right(QTY_R, row_y, 9.5, false, pdf::BLACK, &number(l.quantity));
        let unit = if l.quantity > 0.0 {
            amount / l.quantity
        } else {
            *amount
        };
        p.text_right(UNIT_R, row_y, 9.5, false, pdf::BLACK, &money(unit));
        p.text_right(RIGHT - 2.0, row_y, 9.5, true, pdf::BLACK, &money(*amount));
        y += h;
    }
    if q.lines.is_empty() {
        let p = pages.last_mut().expect("a page");
        p.text(LEFT + 2.0, y + 6.0, 9.5, false, GRAY, "(No lines yet.)");
        y += 9.0;
    }

    // The totals.
    let mut rows: Vec<(String, String, bool)> = vec![("Subtotal".into(), money(t.subtotal), false)];
    if t.minimum_charge > 0.0 {
        rows.push((
            "Minimum order charge".into(),
            money(t.minimum_charge),
            false,
        ));
    }
    if t.rush > 0.0 {
        rows.push((
            format!("Rush ({}%)", number(q.rush_percent)),
            money(t.rush),
            false,
        ));
    }
    if q.tax_exempt {
        rows.push(("Sales tax (exempt)".into(), money(0.0), false));
    } else {
        let label = if q.tax_label.trim().is_empty() {
            "Sales tax"
        } else {
            q.tax_label.trim()
        };
        rows.push((
            format!("{label} ({}%)", number(q.tax_rate)),
            money(t.tax),
            false,
        ));
    }
    rows.push(("Total".into(), money(t.total), true));
    let totals_h = rows.len() as f64 * 6.0 + 14.0;
    if y + totals_h > BOTTOM {
        pages.push(Page::letter());
        y = 16.0;
    }
    let p = pages.last_mut().expect("a page");
    y += 3.0;
    p.line(110.0, y, RIGHT, y, DARK, 0.3);
    y += 6.0;
    for (label, value, strong) in &rows {
        if *strong {
            p.rect(110.0, y - 4.6, RIGHT - 110.0, 7.4, Some(DARK), None);
            p.text(112.0, y + 0.4, 11.0, true, WHITE, label);
            p.text_right(RIGHT - 2.0, y + 0.4, 11.0, true, WHITE, value);
            y += 8.0;
        } else {
            p.text(112.0, y, 9.5, false, GRAY, label);
            p.text_right(RIGHT - 2.0, y, 9.5, false, DARK, value);
            y += 6.0;
        }
    }
    if q.deposit_percent > 0.0 && t.total > 0.0 {
        p.text(
            112.0,
            y + 1.0,
            9.5,
            true,
            DARK,
            &format!("Deposit due on approval ({}%)", number(q.deposit_percent)),
        );
        p.text_right(RIGHT - 2.0, y + 1.0, 9.5, true, DARK, &money(t.deposit));
        y += 7.0;
    }

    // The message and the terms.
    y += 4.0;
    for (title, text) in [("Notes", q.message.trim()), ("Terms", q.terms.trim())] {
        if text.is_empty() {
            continue;
        }
        let lines = wrap(text, 9.0, false, RIGHT - LEFT);
        if y + 6.0 + lines.len() as f64 * 4.4 > BOTTOM {
            pages.push(Page::letter());
            y = 16.0;
        }
        let p = pages.last_mut().expect("a page");
        p.text(LEFT, y, 8.0, true, GRAY, &title.to_uppercase());
        y += 5.0;
        for l in &lines {
            p.text(LEFT, y, 9.0, false, DARK, l);
            y += 4.4;
        }
        y += 4.0;
    }

    // The foot of each page.
    let count = pages.len();
    let thanks = "Thank you for your business!";
    for (i, p) in pages.iter_mut().enumerate() {
        p.line(LEFT, BOTTOM + 6.0, RIGHT, BOTTOM + 6.0, LIGHT, 0.3);
        let w = text_width(thanks, 9.0, true);
        p.text((215.9 - w) / 2.0, BOTTOM + 11.0, 9.0, true, DARK, thanks);
        if count > 1 {
            p.text_right(
                RIGHT,
                BOTTOM + 11.0,
                8.0,
                false,
                GRAY,
                &format!("Page {} of {count}", i + 1),
            );
        }
    }
    pdf::write(&pages, &images, &q.name(), "Uji-Bridge")
}

#[cfg(test)]
mod tests {
    use super::*;
    use shop_job::QuoteLine;

    #[test]
    fn a_quote_with_many_lines_makes_pages() {
        let shop = ShopSettings {
            shop_name: "Lucky Star Printing".into(),
            address: "123 Main St\nSalina, KS 67401".into(),
            ..Default::default()
        };
        let mut q = Quote::new(1042, &shop);
        q.version = 1;
        q.rush = true;
        q.message = "Proof by email first.".into();
        for i in 0..40 {
            q.lines.push(QuoteLine {
                description: format!("Line {i}: a long description of the work that wraps onto a second line of the table"),
                quantity: 12.0,
                unit_price: 4.5,
                ..Default::default()
            });
        }
        let job = Job::new("C1001", "Team shirts");
        let customer = Customer::new("Ana Ruiz");
        // A small logo with transparency.
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(60, 20, image::Rgba([60, 70, 160, 128]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let data = build(&QuoteDoc {
            quote: &q,
            job: &job,
            customer: Some(&customer),
            shop: &shop,
            logo: Some(&png),
        });
        let text = String::from_utf8_lossy(&data);
        assert!(text.starts_with("%PDF-1.4"));
        let pages = text.matches("/Type /Page ").count();
        assert!(pages >= 2, "40 lines need more than one page, got {pages}");
        assert!(text.contains("Page 1 of"));
        assert!(text.contains("/Im0"));
    }
}

/// Writes a sample quote PDF for a look: `UJI_SAMPLE_LOGO=<png>
/// UJI_SAMPLE_OUT=<pdf> cargo test sample_quote -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn sample_quote() {
    use shop_job::{QuoteLine, WorkType};
    let logo = std::env::var("UJI_SAMPLE_LOGO")
        .ok()
        .and_then(|p| std::fs::read(p).ok());
    let out = std::env::var("UJI_SAMPLE_OUT").unwrap_or_else(|_| "sample-quote.pdf".into());
    let shop = ShopSettings {
        shop_name: "Lucky Star Printing".into(),
        address: "Salina, KS 67401".into(),
        email: "invoicing@luckystarprinting.com".into(),
        website: "luckystarprinting.com".into(),
        ..Default::default()
    };
    let mut q = Quote::new(1002, &shop);
    q.version = 1;
    q.message = "Price includes one art proof. Shirts supplied by the customer.".into();
    for (work, desc, qty, unit, mat, hours, tax) in [
        (
            WorkType::Vinyl,
            "Jersey numbers, front and back, white HTV",
            24.0,
            6.5,
            18.0,
            1.0,
            true,
        ),
        (
            WorkType::Vinyl,
            "Player names on back, white HTV",
            24.0,
            4.0,
            9.0,
            0.5,
            true,
        ),
        (
            WorkType::Embroidery,
            "Team logo, left chest",
            24.0,
            7.0,
            0.0,
            0.0,
            true,
        ),
        (
            WorkType::Design,
            "Logo clean-up and number layout",
            1.0,
            35.0,
            0.0,
            0.0,
            false,
        ),
    ] {
        q.lines.push(QuoteLine {
            work,
            description: desc.into(),
            quantity: qty,
            unit_price: unit,
            materials: mat,
            labor_hours: hours,
            taxable: tax,
        });
    }
    let mut job = Job::new("C1002", "Team jerseys: numbers and names (24)");
    job.number = 1002;
    job.due = chrono::NaiveDate::from_ymd_opt(2026, 11, 21);
    let customer = Customer {
        name: "Dan Price".into(),
        company: "Westside Youth Soccer".into(),
        phone: "555-0188".into(),
        email: "coach@example.com".into(),
        ..Default::default()
    };
    let data = build(&QuoteDoc {
        quote: &q,
        job: &job,
        customer: Some(&customer),
        shop: &shop,
        logo: logo.as_deref(),
    });
    std::fs::write(out, data).unwrap();
}
