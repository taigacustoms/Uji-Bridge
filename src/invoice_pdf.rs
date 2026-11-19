//! The printed invoice: the shop, the customer, the lines, the totals, what
//! is paid and what is due, and where to pay (the PayPal page of the
//! invoice or the shop's pay link, with a code to scan with a phone).

use chrono::Local;
use shop_job::quote::{ShopSettings, money, number};
use shop_job::{Customer, Invoice, InvoiceState, Job};

use crate::pdf::{self, Page, Rgb, text_width, wrap};
use crate::quote_pdf::logo_image;

const LEFT: f64 = 16.0;
const RIGHT: f64 = 215.9 - 16.0;
const BOTTOM: f64 = 279.4 - 22.0;
const DARK: Rgb = (43, 42, 51);
const GRAY: Rgb = (110, 110, 118);
const LIGHT: Rgb = (238, 238, 242);
const WHITE: Rgb = (255, 255, 255);
const GREEN: Rgb = (40, 140, 60);
const QTY_R: f64 = 140.0;
const UNIT_R: f64 = 170.0;

pub struct InvoiceDoc<'a> {
    pub invoice: &'a Invoice,
    pub job: &'a Job,
    pub customer: Option<&'a Customer>,
    pub shop: &'a ShopSettings,
    pub logo: Option<&'a [u8]>,
}

fn table_head(p: &mut Page, y: f64) -> f64 {
    p.rect(LEFT, y, RIGHT - LEFT, 7.0, Some(DARK), None);
    p.text(LEFT + 2.0, y + 4.8, 9.0, true, WHITE, "Description");
    p.text_right(QTY_R, y + 4.8, 9.0, true, WHITE, "Qty");
    p.text_right(UNIT_R, y + 4.8, 9.0, true, WHITE, "Unit price");
    p.text_right(RIGHT - 2.0, y + 4.8, 9.0, true, WHITE, "Amount");
    y + 7.0
}

/// The link where the customer pays: the PayPal page of this invoice, or
/// the pay link of the shop.
pub fn pay_url(inv: &Invoice, shop: &ShopSettings) -> Option<String> {
    inv.paypal
        .as_ref()
        .map(|l| l.payer_url.trim().to_string())
        .filter(|u| !u.is_empty())
        .or_else(|| Some(shop.pay_link.trim().to_string()).filter(|u| !u.is_empty()))
}

/// A QR code of `text` as black squares, `size` mm wide, at `x`, `y`.
fn qr(p: &mut Page, x: f64, y: f64, size: f64, text: &str) -> bool {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        return false;
    };
    let w = code.width();
    let m = size / w as f64;
    let colors = code.to_colors();
    for row in 0..w {
        // Runs of dark modules in a row make fewer rectangles.
        let mut col = 0;
        while col < w {
            if colors[row * w + col] == qrcode::Color::Dark {
                let start = col;
                while col < w && colors[row * w + col] == qrcode::Color::Dark {
                    col += 1;
                }
                p.rect(
                    x + start as f64 * m,
                    y + row as f64 * m,
                    (col - start) as f64 * m,
                    m,
                    Some(pdf::BLACK),
                    None,
                );
            } else {
                col += 1;
            }
        }
    }
    true
}

pub fn build(d: &InvoiceDoc) -> Vec<u8> {
    let inv = d.invoice;
    let mut images = Vec::new();
    let logo = d.logo.and_then(logo_image);
    let mut pages = vec![Page::letter()];
    let p = pages.last_mut().expect("a page");

    // The heading.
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
    p.text_right(RIGHT, 22.0, 24.0, true, DARK, "INVOICE");
    let date = inv
        .sent_at
        .unwrap_or(inv.stamp.created)
        .with_timezone(&Local)
        .date_naive();
    let mut rows = vec![
        ("Invoice", inv.name()),
        ("Date", date.format("%b %-d, %Y").to_string()),
    ];
    rows.push((
        "Due",
        inv.due.map_or_else(
            || "On receipt".to_string(),
            |d| d.format("%b %-d, %Y").to_string(),
        ),
    ));
    rows.push(("Job", d.job.number.to_string()));
    let mut yr = 30.0;
    for (label, value) in rows {
        p.text_right(RIGHT - 34.0, yr, 9.0, false, GRAY, label);
        p.text_right(RIGHT, yr, 9.0, true, DARK, &value);
        yr += 5.0;
    }

    // The shop and the customer.
    let mut y = y_left;
    let shop_lines: Vec<String> = [
        d.shop.shop_name.trim(),
        d.shop.address.trim(),
        d.shop.phone.trim(),
        d.shop.email.trim(),
        d.shop.website.trim(),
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
    p.text(120.0, yc, 8.0, true, GRAY, "BILL TO");
    yc += 5.0;
    if let Some(c) = d.customer {
        let lines: Vec<&str> = [
            c.name.trim(),
            c.company.trim(),
            c.phone.trim(),
            c.email.trim(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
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
        if inv.tax_exempt && !c.tax_id.trim().is_empty() {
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
    y = y.max(yc) + 6.0;
    p.text_fit(LEFT, y, 11.0, true, DARK, d.job.title.trim(), RIGHT - LEFT);
    y += 5.0;

    // The lines.
    y = table_head(p, y);
    let desc_w = QTY_R - 24.0 - LEFT;
    let mut shade = false;
    for l in &inv.lines {
        let desc = wrap(l.description.trim(), 9.5, false, desc_w);
        let h = 2.5 + 4.6 * desc.len().max(1) as f64 + 1.5;
        if y + h > BOTTOM {
            pages.push(Page::letter());
            y = table_head(pages.last_mut().expect("a page"), 16.0);
        }
        let p = pages.last_mut().expect("a page");
        if shade {
            p.rect(LEFT, y, RIGHT - LEFT, h, Some(LIGHT), None);
        }
        shade = !shade;
        for (i, dl) in desc.iter().enumerate() {
            p.text(
                LEFT + 2.0,
                y + 5.6 + 4.6 * i as f64,
                9.5,
                false,
                pdf::BLACK,
                dl,
            );
        }
        let row_y = y + 5.6;
        p.text_right(QTY_R, row_y, 9.5, false, pdf::BLACK, &number(l.quantity));
        p.text_right(UNIT_R, row_y, 9.5, false, pdf::BLACK, &money(l.unit_price));
        p.text_right(
            RIGHT - 2.0,
            row_y,
            9.5,
            true,
            pdf::BLACK,
            &money(l.amount()),
        );
        y += h;
    }

    // The totals.
    let mut rows: Vec<(String, String, bool)> =
        vec![("Subtotal".into(), money(inv.subtotal()), false)];
    if inv.tax_exempt {
        rows.push(("Sales tax (exempt)".into(), money(0.0), false));
    } else {
        let label = if inv.tax_label.trim().is_empty() {
            "Sales tax"
        } else {
            inv.tax_label.trim()
        };
        rows.push((
            format!("{label} ({}%)", number(inv.tax_rate)),
            money(inv.tax),
            false,
        ));
    }
    rows.push(("Total".into(), money(inv.total()), false));
    if inv.paid() != 0.0 {
        rows.push(("Paid".into(), money(-inv.paid()), false));
    }
    let state = inv.state();
    rows.push((
        if state == InvoiceState::Paid {
            "PAID IN FULL".into()
        } else {
            "Balance due".into()
        },
        money(inv.balance()),
        true,
    ));
    let pay = pay_url(inv, d.shop).filter(|_| inv.balance() > 0.0);
    let need = rows.len() as f64 * 6.0 + 14.0 + if pay.is_some() { 40.0 } else { 0.0 };
    if y + need > BOTTOM {
        pages.push(Page::letter());
        y = 16.0;
    }
    let p = pages.last_mut().expect("a page");
    y += 3.0;
    p.line(110.0, y, RIGHT, y, DARK, 0.3);
    y += 6.0;
    let totals_top = y;
    for (label, value, strong) in &rows {
        if *strong {
            let fill = if state == InvoiceState::Paid {
                GREEN
            } else {
                DARK
            };
            p.rect(110.0, y - 4.6, RIGHT - 110.0, 7.4, Some(fill), None);
            p.text(112.0, y + 0.4, 11.0, true, WHITE, label);
            p.text_right(RIGHT - 2.0, y + 0.4, 11.0, true, WHITE, value);
            y += 8.0;
        } else {
            p.text(112.0, y, 9.5, false, GRAY, label);
            p.text_right(RIGHT - 2.0, y, 9.5, false, DARK, value);
            y += 6.0;
        }
    }
    if state != InvoiceState::Paid && inv.deposit_percent > 0.0 && inv.paid() == 0.0 {
        p.text(
            112.0,
            y + 1.0,
            9.0,
            false,
            GRAY,
            &format!(
                "Deposit to start ({}%): {}",
                number(inv.deposit_percent),
                money(inv.deposit())
            ),
        );
        y += 6.0;
    }

    // Where to pay, at the left of the totals.
    if let Some(url) = &pay {
        let p = pages.last_mut().expect("a page");
        p.text(LEFT, totals_top, 8.0, true, GRAY, "PAY ONLINE");
        if qr(p, LEFT, totals_top + 3.0, 30.0, url) {
            let lines = wrap(url, 7.5, false, 105.0 - LEFT - 34.0);
            for (i, l) in lines.iter().take(5).enumerate() {
                p.text(
                    LEFT + 34.0,
                    totals_top + 7.0 + 4.0 * i as f64,
                    7.5,
                    false,
                    DARK,
                    l,
                );
            }
            p.text(
                LEFT + 34.0,
                totals_top + 30.0,
                8.0,
                false,
                GRAY,
                "Scan with a phone camera.",
            );
        }
        y = y.max(totals_top + 37.0);
    }

    // The message and the terms.
    y += 4.0;
    for (title, text) in [("Notes", inv.message.trim()), ("Terms", inv.terms.trim())] {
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
    pdf::write(&pages, &images, &inv.name(), "Uji-Bridge")
}

#[cfg(test)]
mod tests {
    use super::*;
    use shop_job::invoice::{InvoiceLine, PayPalLink};

    #[test]
    fn an_invoice_pdf_with_a_pay_code() {
        let shop = ShopSettings {
            shop_name: "Lucky Star Printing".into(),
            ..Default::default()
        };
        let inv = Invoice {
            job: 1042,
            number: 1,
            lines: (0..30)
                .map(|i| InvoiceLine {
                    description: format!("Line {i}"),
                    quantity: 2.0,
                    unit_price: 5.0,
                    taxable: true,
                })
                .collect(),
            tax_rate: 9.25,
            tax: 27.75,
            deposit_percent: 50.0,
            paypal: Some(PayPalLink {
                payer_url: "https://www.sandbox.paypal.com/invoice/p/#ABCD".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let job = Job::new("C1001", "Decals");
        let data = build(&InvoiceDoc {
            invoice: &inv,
            job: &job,
            customer: None,
            shop: &shop,
            logo: None,
        });
        let text = String::from_utf8_lossy(&data);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.matches("/Type /Page ").count() >= 1);
        assert_eq!(
            pay_url(&inv, &shop).as_deref(),
            Some("https://www.sandbox.paypal.com/invoice/p/#ABCD")
        );
        let mut p = Page::letter();
        assert!(qr(&mut p, 0.0, 0.0, 30.0, "https://example.com"));
    }
}

/// Writes a sample invoice PDF for a look: `UJI_SAMPLE_OUT=<pdf> cargo test
/// sample_invoice -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn sample_invoice() {
    use shop_job::invoice::InvoiceLine;
    let out = std::env::var("UJI_SAMPLE_OUT").unwrap_or_else(|_| "sample-invoice.pdf".into());
    let shop = ShopSettings {
        shop_name: "Lucky Star Printing".into(),
        address: "Salina, KS 67401".into(),
        pay_link: "https://paypal.me/example".into(),
        ..Default::default()
    };
    let mut inv = Invoice {
        job: 1002,
        number: 1,
        lines: vec![
            InvoiceLine {
                description: "Jersey numbers, front and back, white HTV (24 pieces)".into(),
                quantity: 1.0,
                unit_price: 247.0,
                taxable: true,
            },
            InvoiceLine {
                description: "Logo clean-up".into(),
                quantity: 1.0,
                unit_price: 35.0,
                taxable: false,
            },
        ],
        tax_rate: 9.25,
        deposit_percent: 50.0,
        message: "Thank you, coach!".into(),
        ..Default::default()
    };
    inv.update_tax();
    let mut job = Job::new("C1002", "Team jerseys");
    job.number = 1002;
    std::fs::write(
        out,
        build(&InvoiceDoc {
            invoice: &inv,
            job: &job,
            customer: None,
            shop: &shop,
            logo: None,
        }),
    )
    .unwrap();
}
