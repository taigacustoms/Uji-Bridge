//! A small PDF writer (PDF 1.4) for quotes and job sheets: rectangles, lines, text in
//! Helvetica (one of the 14 standard fonts, so no font goes in the file) and
//! pictures (the shop logo, with its transparency). After the writer of
//! GinkgoCut's job sheets.
//!
//! Positions are in mm from the top left of the page, Y down.

use std::fmt::Write as _;
use std::io::Write as _;

const PT_PER_MM: f64 = 72.0 / 25.4;

/// US Letter, mm.
pub const LETTER: (f64, f64) = (215.9, 279.4);
/// A 4 × 6 in thermal label, mm.
pub const LABEL_4X6: (f64, f64) = (101.6, 152.4);

pub type Rgb = (u8, u8, u8);
pub const BLACK: Rgb = (0, 0, 0);

/// The width of the characters 32 to 126 of Helvetica, 1/1000 em (the
/// public font metrics of the standard 14 fonts).
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// The width of `s` in Helvetica at `size_pt`, mm. Bold is a little wider.
pub fn text_width(s: &str, size_pt: f64, bold: bool) -> f64 {
    let units: f64 = s
        .chars()
        .map(|c| {
            let i = c as usize;
            if (32..127).contains(&i) {
                f64::from(HELVETICA[i - 32])
            } else {
                556.0
            }
        })
        .sum();
    units / 1000.0 * size_pt / PT_PER_MM * if bold { 1.06 } else { 1.0 }
}

/// The lines of `s` cut to `max_w` mm at spaces (and at the line ends of
/// `s`).
pub fn wrap(s: &str, size_pt: f64, bold: bool, max_w: f64) -> Vec<String> {
    let mut out = Vec::new();
    for para in s.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && text_width(&candidate, size_pt, bold) > max_w {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        out.push(line);
    }
    out
}

/// `s` in the WinAnsi encoding of the standard fonts, as a PDF string.
fn pdf_string(s: &str) -> String {
    let mut out = String::from("(");
    for c in s.chars() {
        let b: u32 = match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                c as u32
            }
            ' '..='~' => c as u32,
            '–' => 0x96,
            '—' => 0x97,
            '•' => 0x95,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '·' => 0xb7,
            c if (c as u32) >= 0xa0 && (c as u32) <= 0xff => c as u32,
            _ => '?' as u32,
        };
        if b < 128 {
            out.push(char::from_u32(b).unwrap_or('?'));
        } else {
            let _ = write!(out, "\\{b:03o}");
        }
    }
    out.push(')');
    out
}

fn n(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A picture for the pages (RGBA pixels).
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One page.
#[derive(Debug, Clone)]
pub struct Page {
    pub w_mm: f64,
    pub h_mm: f64,
    ops: String,
}

impl Page {
    pub fn letter() -> Page {
        Page::new(LETTER.0, LETTER.1)
    }

    /// A page of `w_mm` × `h_mm` (for example a 4 × 6 in label).
    pub fn new(w_mm: f64, h_mm: f64) -> Page {
        Page {
            w_mm,
            h_mm,
            ops: String::new(),
        }
    }

    fn x(&self, mm: f64) -> String {
        n(mm * PT_PER_MM)
    }

    fn y(&self, mm: f64) -> String {
        n((self.h_mm - mm) * PT_PER_MM)
    }

    fn color(&mut self, c: Rgb, stroke: bool) {
        let f = |v: u8| n(f64::from(v) / 255.0);
        let op = if stroke { "RG" } else { "rg" };
        let _ = writeln!(self.ops, "{} {} {} {op}", f(c.0), f(c.1), f(c.2));
    }

    /// A rectangle: filled with `fill`, outlined with `stroke` (color, width mm).
    pub fn rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f64)>,
    ) {
        let r = format!(
            "{} {} {} {} re",
            self.x(x),
            self.y(y + h),
            n(w * PT_PER_MM),
            n(h * PT_PER_MM)
        );
        if let Some(c) = fill {
            self.color(c, false);
            let _ = writeln!(self.ops, "{r} f");
        }
        if let Some((c, wd)) = stroke {
            self.color(c, true);
            let _ = writeln!(self.ops, "{} w {r} S", n(wd * PT_PER_MM));
        }
    }

    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Rgb, width_mm: f64) {
        self.color(c, true);
        let _ = writeln!(
            self.ops,
            "{} w {} {} m {} {} l S",
            n(width_mm * PT_PER_MM),
            self.x(x0),
            self.y(y0),
            self.x(x1),
            self.y(y1)
        );
    }

    /// Text with its baseline at `y` (mm).
    pub fn text(&mut self, x: f64, y: f64, size_pt: f64, bold: bool, c: Rgb, s: &str) {
        self.color(c, false);
        let font = if bold { "F2" } else { "F1" };
        let _ = writeln!(
            self.ops,
            "BT /{font} {} Tf {} {} Td {} Tj ET",
            n(size_pt),
            self.x(x),
            self.y(y),
            pdf_string(s)
        );
    }

    /// Text that ends at `right` (mm).
    pub fn text_right(&mut self, right: f64, y: f64, size_pt: f64, bold: bool, c: Rgb, s: &str) {
        let w = text_width(s, size_pt, bold);
        self.text(right - w, y, size_pt, bold, c, s);
    }

    /// Text cut to `max_w` mm with "...".
    #[allow(clippy::too_many_arguments)]
    pub fn text_fit(
        &mut self,
        x: f64,
        y: f64,
        size_pt: f64,
        bold: bool,
        c: Rgb,
        s: &str,
        max_w: f64,
    ) {
        if text_width(s, size_pt, bold) <= max_w {
            self.text(x, y, size_pt, bold, c, s);
            return;
        }
        let mut t: String = s.to_string();
        while !t.is_empty() && text_width(&format!("{t}..."), size_pt, bold) > max_w {
            t.pop();
        }
        self.text(x, y, size_pt, bold, c, &format!("{t}..."));
    }

    /// Image number `index` (of [`write`]) in the box at `x`, `y` (top
    /// left), `w` × `h` mm.
    pub fn image(&mut self, index: usize, x: f64, y: f64, w: f64, h: f64) {
        let _ = writeln!(
            self.ops,
            "q {} 0 0 {} {} {} cm /Im{index} Do Q",
            n(w * PT_PER_MM),
            n(h * PT_PER_MM),
            self.x(x),
            self.y(y + h)
        );
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// The PDF file of the pages, with the images that the pages show.
pub fn write(pages: &[Page], images: &[Image], title: &str, producer: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        let id = offsets.len();
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
        id
    };
    let stream = |dict: &str, data: &[u8]| {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        body
    };
    // 1 catalog, 2 pages, 3 and 4 fonts, 5 info, then two objects for each
    // image (the colors and the transparency), then a page and its content
    // for each page.
    let first_image = 6;
    let first_page = first_image + 2 * images.len();
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", first_page + 2 * i))
        .collect();
    obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .as_bytes(),
    );
    obj(
        &mut out,
        &mut offsets,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    );
    obj(
        &mut out,
        &mut offsets,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    );
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Title {} /Producer {} >>",
            pdf_string(title),
            pdf_string(producer)
        )
        .as_bytes(),
    );
    let mut xobjects = String::new();
    for (i, img) in images.iter().enumerate() {
        let mut rgb = Vec::with_capacity((img.width * img.height * 3) as usize);
        let mut alpha = Vec::with_capacity((img.width * img.height) as usize);
        for px in img.rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
            alpha.push(px[3]);
        }
        let id = obj(
            &mut out,
            &mut offsets,
            &stream(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /SMask {} 0 R",
                    img.width,
                    img.height,
                    first_image + 2 * i + 1
                ),
                &deflate(&rgb),
            ),
        );
        obj(
            &mut out,
            &mut offsets,
            &stream(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode",
                    img.width, img.height
                ),
                &deflate(&alpha),
            ),
        );
        let _ = write!(xobjects, "/Im{i} {id} 0 R ");
    }
    for (i, p) in pages.iter().enumerate() {
        let content = first_page + 2 * i + 1;
        obj(
            &mut out,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> /XObject << {xobjects}>> >> /Contents {content} 0 R >>",
                n(p.w_mm * PT_PER_MM),
                n(p.h_mm * PT_PER_MM)
            )
            .as_bytes(),
        );
        obj(&mut out, &mut offsets, &stream("", p.ops.as_bytes()));
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_widths_and_wrap() {
        assert_eq!(pdf_string("a(b)\\"), "(a\\(b\\)\\\\)");
        assert_eq!(pdf_string("Q · 1"), "(Q \\267 1)");
        assert!((text_width("Hello", 10.0, false) - 2.278 * 10.0 / PT_PER_MM).abs() < 1e-9);
        let lines = wrap("one two three four five six\nseven", 10.0, false, 20.0);
        assert!(lines.len() >= 3, "{lines:?}");
        assert_eq!(lines.last().unwrap(), "seven");
        assert!(
            lines
                .iter()
                .all(|l| text_width(l, 10.0, false) <= 20.0 || !l.contains(' '))
        );
    }

    #[test]
    fn a_file_with_an_image() {
        let mut p = Page::letter();
        p.rect(10.0, 10.0, 50.0, 8.0, Some((43, 42, 51)), None);
        p.text(12.0, 16.0, 10.0, true, (255, 255, 255), "Quote");
        p.image(0, 10.0, 30.0, 40.0, 13.0);
        let img = Image {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 0],
        };
        let data = write(&[p], &[img], "Q1-v1", "Uji-Bridge");
        assert!(data.starts_with(b"%PDF-1.4"));
        let text = String::from_utf8_lossy(&data);
        assert!(text.contains("/SMask 7 0 R"));
        assert!(text.contains("/Im0 6 0 R"));
        assert!(text.ends_with("%%EOF\n"));
    }
}
