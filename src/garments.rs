//! The drawings of the products for mockups: flat outlines of a T-shirt, a
//! long sleeve shirt, a hoodie and a cap, front and back, in the color of
//! the product. They are SVG in inches, drawn with resvg.
//!
//! The drawings use the frame of the placements (`shop_job::mockup`): x = 0
//! is the center line, y = 0 is the collar (the bottom of the collar at the
//! center) or, on a cap, the seam of the bill (front) and the bottom edge
//! (back). y grows down.

use image::RgbaImage;
use resvg::{tiny_skia, usvg};
use shop_job::mockup::{self, Garment, Mockup, Placement, Side};

/// A rectangle in inches: left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A place to put art, as shops name it.
pub struct Preset {
    pub name: &'static str,
    /// The center of the art from the center line (in).
    pub x: f32,
    /// The top of the art below the collar (in).
    pub top: f32,
    /// The width of the art (in).
    pub width: f32,
}

const fn p(name: &'static str, x: f32, top: f32, width: f32) -> Preset {
    Preset {
        name,
        x,
        top,
        width,
    }
}

// The front of a shirt is seen from the front: the wearer's left is on the
// right of the picture (+x). On the back it is on the left.
const TEE_FRONT: &[Preset] = &[
    p("Full Front", 0.0, 3.0, 11.0),
    p("Left Chest", 4.0, 2.5, 3.5),
    p("Right Chest", -4.0, 2.5, 3.5),
    p("Center Chest", 0.0, 2.0, 5.0),
];
const TEE_BACK: &[Preset] = &[
    p("Full Back", 0.0, 3.0, 12.0),
    p("Upper Back", 0.0, 1.5, 10.0),
    p("Below the Collar", 0.0, 0.75, 3.0),
];
const HOODIE_FRONT: &[Preset] = &[
    p("Full Front", 0.0, 3.0, 10.0),
    p("Left Chest", 4.0, 1.5, 3.5),
    p("Right Chest", -4.0, 1.5, 3.5),
];
const HOODIE_BACK: &[Preset] = &[
    p("Full Back", 0.0, 3.5, 12.0),
    p("Upper Back", 0.0, 1.5, 10.0),
];
const CAP_FRONT: &[Preset] = &[
    p("Front Center", 0.0, -3.3, 4.0),
    p("Front Small", 0.0, -3.0, 2.5),
];
const CAP_BACK: &[Preset] = &[p("Above the Opening", 0.0, -3.3, 2.5)];

/// The places of a side, the usual one first.
pub fn presets(g: Garment, side: Side) -> &'static [Preset] {
    match (g, side) {
        (Garment::TShirt | Garment::LongSleeve, Side::Front) => TEE_FRONT,
        (Garment::TShirt | Garment::LongSleeve, Side::Back) => TEE_BACK,
        (Garment::Hoodie, Side::Front) => HOODIE_FRONT,
        (Garment::Hoodie, Side::Back) => HOODIE_BACK,
        (Garment::Cap, Side::Front) => CAP_FRONT,
        (Garment::Cap, Side::Back) => CAP_BACK,
        (Garment::Picture, _) => &[],
    }
}

/// The colors of blank shirts and caps, with their names.
pub const COLORS: &[(&str, [u8; 3])] = &[
    ("White", [250, 250, 250]),
    ("Black", [30, 30, 34]),
    ("Heather Gray", [165, 166, 172]),
    ("Charcoal", [72, 73, 80]),
    ("Navy", [31, 40, 68]),
    ("Royal", [36, 76, 160]),
    ("Light Blue", [140, 185, 225]),
    ("Red", [190, 32, 42]),
    ("Maroon", [100, 26, 42]),
    ("Orange", [240, 110, 32]),
    ("Gold", [245, 180, 40]),
    ("Forest", [32, 72, 48]),
    ("Kelly Green", [22, 140, 72]),
    ("Purple", [86, 46, 132]),
    ("Pink", [240, 162, 192]),
    ("Sand", [215, 200, 170]),
];

/// The name of a color of [`COLORS`], or "Custom color".
pub fn color_name(c: [u8; 3]) -> &'static str {
    COLORS
        .iter()
        .find(|(_, v)| *v == c)
        .map(|(n, _)| *n)
        .unwrap_or("Custom color")
}

/// How far the collar (the frame's y = 0) is below the top of the shoulder
/// line of the drawing (in).
fn collar_drop(g: Garment, side: Side) -> f32 {
    match (g, side) {
        (Garment::TShirt | Garment::LongSleeve, Side::Front) => 3.4,
        (Garment::TShirt | Garment::LongSleeve, Side::Back) => 0.9,
        (Garment::Hoodie, Side::Front) => 4.2,
        (Garment::Hoodie, Side::Back) => 0.6,
        _ => 0.0,
    }
}

/// The drawing area of a side, in the frame of the placements.
pub fn area(g: Garment, side: Side) -> Area {
    let (x, y, w, h) = match g {
        Garment::TShirt => (-16.5, -1.0, 33.0, 31.0),
        Garment::LongSleeve => (-18.5, -1.0, 37.0, 31.0),
        Garment::Hoodie => (-18.5, -9.2, 37.0, 38.6),
        Garment::Cap => (-5.6, -5.8, 11.2, 8.9),
        Garment::Picture => (-10.0, 0.0, 20.0, 20.0),
    };
    Area {
        x,
        y: y - collar_drop(g, side),
        w,
        h,
    }
}

/// The area of a photo of the product: `width` in wide, its top at y = 0.
pub fn picture_area(width: f32, px: (u32, u32)) -> Area {
    let w = width.max(1.0);
    Area {
        x: -w / 2.0,
        y: 0.0,
        w,
        h: w * px.1 as f32 / px.0.max(1) as f32,
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn mix(c: [u8; 3], to: [u8; 3], t: f32) -> [u8; 3] {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    [m(c[0], to[0]), m(c[1], to[1]), m(c[2], to[2])]
}

fn is_dark(c: [u8; 3]) -> bool {
    0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32 <= 90.0
}

/// The color of the seams and edges: darker on a light product, lighter on
/// a dark one.
fn seam(c: [u8; 3]) -> [u8; 3] {
    if is_dark(c) {
        mix(c, [255, 255, 255], 0.28)
    } else {
        mix(c, [0, 0, 0], 0.32)
    }
}

/// The inside of the product (the neck opening, the cap opening).
fn inside(c: [u8; 3]) -> [u8; 3] {
    mix(c, [0, 0, 0], if is_dark(c) { 0.45 } else { 0.22 })
}

/// The shapes of a side, in inches with y = 0 at the top of the shoulders
/// (caps: the bill seam). `{F}` is the fill, `{S}` the seams, `{I}` the
/// inside.
fn shapes(g: Garment, side: Side) -> &'static str {
    match (g, side) {
        (Garment::TShirt, Side::Front) => {
            r#"
<path d="M-9.6 1.6 L-3.7 0 Q0 0.2 3.7 0 L9.6 1.6 L15.6 7.4 L12.6 10.2 L11 9.4 L11 28.5 Q0 28.9 -11 28.5 L-11 9.4 L-12.6 10.2 L-15.6 7.4 Z" fill="{F}" stroke="{S}" stroke-width="0.09" stroke-linejoin="round"/>
<path d="M-3 0.3 Q0 1.6 3 0.3 C2.9 2.1 1.6 2.7 0 2.7 C-1.6 2.7 -2.9 2.1 -3 0.3 Z" fill="{I}"/>
<path d="M-3.7 0 C-3.6 2.6 -2 3.4 0 3.4 C2 3.4 3.6 2.6 3.7 0" fill="none" stroke="{S}" stroke-width="0.09"/>
<path d="M-3.25 0.2 C-3.15 2.35 -1.75 3.05 0 3.05 C1.75 3.05 3.15 2.35 3.25 0.2" fill="none" stroke="{S}" stroke-width="0.04" stroke-dasharray="0.15 0.1"/>
<path d="M9.6 1.6 Q10.3 6 11 9.4 M-9.6 1.6 Q-10.3 6 -11 9.4" fill="none" stroke="{S}" stroke-width="0.06"/>
<path d="M15.05 6.85 L12.05 9.65 M-15.05 6.85 L-12.05 9.65 M-11 27.6 Q0 28 11 27.6" fill="none" stroke="{S}" stroke-width="0.04" stroke-dasharray="0.15 0.1"/>
"#
        }
        (Garment::TShirt, Side::Back) => {
            r#"
<path d="M-9.6 1.6 L-3.7 0 Q0 0.2 3.7 0 L9.6 1.6 L15.6 7.4 L12.6 10.2 L11 9.4 L11 28.5 Q0 28.9 -11 28.5 L-11 9.4 L-12.6 10.2 L-15.6 7.4 Z" fill="{F}" stroke="{S}" stroke-width="0.09" stroke-linejoin="round"/>
<path d="M-3.7 0 Q0 1.8 3.7 0" fill="none" stroke="{S}" stroke-width="0.09"/>
<path d="M9.6 1.6 Q10.3 6 11 9.4 M-9.6 1.6 Q-10.3 6 -11 9.4" fill="none" stroke="{S}" stroke-width="0.06"/>
<path d="M15.05 6.85 L12.05 9.65 M-15.05 6.85 L-12.05 9.65 M-11 27.6 Q0 28 11 27.6" fill="none" stroke="{S}" stroke-width="0.04" stroke-dasharray="0.15 0.1"/>
"#
        }
        (Garment::LongSleeve, Side::Front) => {
            r#"
<path d="M-9.6 1.6 L-3.7 0 Q0 0.2 3.7 0 L9.6 1.6 L17.4 22.6 L14.3 23.6 L11 9.6 L11 28.5 Q0 28.9 -11 28.5 L-11 9.6 L-14.3 23.6 L-17.4 22.6 Z" fill="{F}" stroke="{S}" stroke-width="0.09" stroke-linejoin="round"/>
<path d="M-3 0.3 Q0 1.6 3 0.3 C2.9 2.1 1.6 2.7 0 2.7 C-1.6 2.7 -2.9 2.1 -3 0.3 Z" fill="{I}"/>
<path d="M-3.7 0 C-3.6 2.6 -2 3.4 0 3.4 C2 3.4 3.6 2.6 3.7 0" fill="none" stroke="{S}" stroke-width="0.09"/>
<path d="M-3.25 0.2 C-3.15 2.35 -1.75 3.05 0 3.05 C1.75 3.05 3.15 2.35 3.25 0.2" fill="none" stroke="{S}" stroke-width="0.04" stroke-dasharray="0.15 0.1"/>
<path d="M9.6 1.6 Q10.3 6 11 9.6 M-9.6 1.6 Q-10.3 6 -11 9.6 M16.65 20.55 L13.8 21.5 M-16.65 20.55 L-13.8 21.5" fill="none" stroke="{S}" stroke-width="0.06"/>
<path d="M-11 27.6 Q0 28 11 27.6" fill="none" stroke="{S}" stroke-width="0.04" stroke-dasharray="0.15 0.1"/>
"#
        }
        (Garment::LongSleeve, Side::Back) => {
            r#"
<path d="M-9.6 1.6 L-3.7 0 Q0 0.2 3.7 0 L9.6 1.6 L17.4 22.6 L14.3 23.6 L11 9.6 L11 28.5 Q0 28.9 -11 28.5 L-11 9.6 L-14.3 23.6 L-17.4 22.6 Z" fill="{F}" stroke="{S}" stroke-width="0.09" stroke-linejoin="round"/>
<path d="M-3.7 0 Q0 1.8 3.7 0" fill="none" stroke="{S}" stroke-width="0.09"/>
<path d="M9.6 1.6 Q10.3 6 11 9.6 M-9.6 1.6 Q-10.3 6 -11 9.6 M16.65 20.55 L13.8 21.5 M-16.65 20.55 L-13.8 21.5" fill="none" stroke="{S}" stroke-width="0.06"/>
<path d="M-11 27.6 Q0 28 11 27.6" fill="none" stroke="{S}" stroke-width="0.04" stroke-dasharray="0.15 0.1"/>
"#
        }
        (Garment::Hoodie, Side::Front) => {
            r#"
<path d="M-4.4 0.4 C-6.4 -3 -4.6 -8 0 -8.2 C4.6 -8 6.4 -3 4.4 0.4 Z" fill="{F}" stroke="{S}" stroke-width="0.09"/>
<path d="M-10 1.8 L-4.4 0.4 L4.4 0.4 L10 1.8 L17.6 22.4 L14.4 23.4 L11.5 9.8 L11.5 28 L-11.5 28 L-11.5 9.8 L-14.4 23.4 L-17.6 22.4 Z" fill="{F}" stroke="{S}" stroke-width="0.09" stroke-linejoin="round"/>
<path d="M-3.3 0.6 C-4.4 -3 -3 -6.6 0 -6.8 C3 -6.6 4.4 -3 3.3 0.6 L0 4.2 Z" fill="{I}" stroke="{S}" stroke-width="0.07"/>
<path d="M-4.4 0.4 L0 4.2 L4.4 0.4" fill="none" stroke="{S}" stroke-width="0.09"/>
<path d="M-1.5 2.4 Q-1.8 6 -1.5 10.2 M1.5 2.4 Q1.9 6 1.6 10.6" fill="none" stroke="{S}" stroke-width="0.2" stroke-linecap="round"/>
<path d="M-6.6 25.5 L-5 17.6 L5 17.6 L6.6 25.5" fill="none" stroke="{S}" stroke-width="0.07"/>
<path d="M-11.5 25.5 L11.5 25.5 M10 1.8 Q10.8 6 11.5 9.8 M-10 1.8 Q-10.8 6 -11.5 9.8 M16.85 20.4 L13.9 21.3 M-16.85 20.4 L-13.9 21.3" fill="none" stroke="{S}" stroke-width="0.06"/>
"#
        }
        (Garment::Hoodie, Side::Back) => {
            r#"
<path d="M-10 1.8 L-4.4 0.4 L4.4 0.4 L10 1.8 L17.6 22.4 L14.4 23.4 L11.5 9.8 L11.5 28 L-11.5 28 L-11.5 9.8 L-14.4 23.4 L-17.6 22.4 Z" fill="{F}" stroke="{S}" stroke-width="0.09" stroke-linejoin="round"/>
<path d="M-4.6 0.6 C-6.6 -3 -4.8 -8.4 0 -8.6 C4.8 -8.4 6.6 -3 4.6 0.6 Q0 1.2 -4.6 0.6 Z" fill="{F}" stroke="{S}" stroke-width="0.09"/>
<path d="M0 -8.6 L0 0.9" fill="none" stroke="{S}" stroke-width="0.06"/>
<path d="M-11.5 25.5 L11.5 25.5 M10 1.8 Q10.8 6 11.5 9.8 M-10 1.8 Q-10.8 6 -11.5 9.8 M16.85 20.4 L13.9 21.3 M-16.85 20.4 L-13.9 21.3" fill="none" stroke="{S}" stroke-width="0.06"/>
"#
        }
        (Garment::Cap, Side::Front) => {
            r#"
<path d="M-4.7 0 C-4.7 1.6 -2.5 2.5 0 2.5 C2.5 2.5 4.7 1.6 4.7 0 Q0 0.6 -4.7 0 Z" fill="{F}" stroke="{S}" stroke-width="0.06"/>
<path d="M-4.1 0.7 C-3.2 1.7 -1.6 2.05 0 2.05 C1.6 2.05 3.2 1.7 4.1 0.7" fill="none" stroke="{S}" stroke-width="0.03" stroke-dasharray="0.1 0.07"/>
<path d="M-4.4 0.05 C-4.4 -3.4 -2.6 -4.9 0 -4.9 C2.6 -4.9 4.4 -3.4 4.4 0.05 Q0 0.5 -4.4 0.05 Z" fill="{F}" stroke="{S}" stroke-width="0.07"/>
<path d="M0 -4.9 Q-2.9 -3.6 -3.4 0.15 M0 -4.9 Q2.9 -3.6 3.4 0.15" fill="none" stroke="{S}" stroke-width="0.04"/>
<circle cx="-2.35" cy="-3.3" r="0.11" fill="{I}"/>
<circle cx="2.35" cy="-3.3" r="0.11" fill="{I}"/>
<circle cx="0" cy="-4.92" r="0.28" fill="{F}" stroke="{S}" stroke-width="0.04"/>
"#
        }
        (Garment::Cap, Side::Back) => {
            r#"
<path d="M-4.7 0.05 C-4.7 -3.4 -2.8 -5 0 -5 C2.8 -5 4.7 -3.4 4.7 0.05 Z" fill="{F}" stroke="{S}" stroke-width="0.07"/>
<path d="M-1.8 0.05 C-1.8 -1.5 -1.05 -2 0 -2 C1.05 -2 1.8 -1.5 1.8 0.05 Z" fill="{I}"/>
<path d="M0 -5 L0 -2 M0 -5 Q-2.7 -3.6 -3.2 0.05 M0 -5 Q2.7 -3.6 3.2 0.05" fill="none" stroke="{S}" stroke-width="0.04"/>
<rect x="-2.3" y="-0.65" width="4.6" height="0.5" rx="0.1" fill="{S}"/>
<circle cx="-1.2" cy="-0.4" r="0.1" fill="{F}"/>
<circle cx="-0.6" cy="-0.4" r="0.1" fill="{F}"/>
<circle cx="0" cy="-0.4" r="0.1" fill="{F}"/>
<circle cx="0.6" cy="-0.4" r="0.1" fill="{F}"/>
<circle cx="0" cy="-5.02" r="0.28" fill="{F}" stroke="{S}" stroke-width="0.04"/>
"#
        }
        (Garment::Picture, _) => "",
    }
}

/// The SVG of a side in color `c`, `px_per_in` pixels for each inch.
pub fn svg(g: Garment, side: Side, c: [u8; 3], px_per_in: f32) -> String {
    let a = area(g, side);
    let body = shapes(g, side)
        .replace("{F}", &hex(c))
        .replace("{S}", &hex(seam(c)))
        .replace("{I}", &hex(inside(c)));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {} {}"><g transform="translate(0 {})">{body}</g></svg>"#,
        (a.w * px_per_in).round(),
        (a.h * px_per_in).round(),
        a.x,
        a.y,
        a.w,
        a.h,
        -collar_drop(g, side),
    )
}

/// The drawing of a side, `px_per_in` pixels for each inch (transparent
/// around the product).
pub fn render(g: Garment, side: Side, c: [u8; 3], px_per_in: f32) -> Option<RgbaImage> {
    let text = svg(g, side, c, px_per_in);
    let tree = usvg::Tree::from_str(&text, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let (w, h) = (size.width().round() as u32, size.height().round() as u32);
    let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage::from_raw(w.max(1), h.max(1), rgba)
}

/// The size of a placement in inches (width, height) for art of `px`
/// pixels.
pub fn art_size(pl: &Placement, px: (u32, u32)) -> (f32, f32) {
    let w = mockup::inches(pl.width).max(0.1);
    (w, w * px.1 as f32 / px.0.max(1) as f32)
}

/// Where the art goes, in words for the floor: "top 3 in below the collar,
/// 4 in to the wearer's left".
pub fn describe(g: Garment, side: Side, pl: &Placement, height: f32) -> String {
    let top = mockup::inches(pl.top);
    let x = mockup::inches(pl.x);
    let vertical = match g {
        Garment::Cap => {
            let bottom = -(top + height);
            let (from, base) = match side {
                Side::Front => ("the bill", 0.0),
                Side::Back => ("the opening", 2.0),
            };
            let d = bottom - base;
            if d >= 0.0 {
                format!("bottom {} in above {from}", in_text(d))
            } else {
                format!("bottom {} in below the top of {from}", in_text(-d))
            }
        }
        Garment::Picture => format!("top {} in from the top of the photo", in_text(top)),
        _ => {
            if top >= 0.0 {
                format!("top {} in below the collar", in_text(top))
            } else {
                format!("top {} in above the collar", in_text(-top))
            }
        }
    };
    let horizontal = if x.abs() < 0.05 {
        "centered".to_string()
    } else {
        // +x is the wearer's left on the front, the right on the back.
        let left = (x > 0.0) == (side == Side::Front);
        let who = if g == Garment::Picture {
            if x > 0.0 { "right" } else { "left" }
        } else if left {
            "the wearer's left"
        } else {
            "the wearer's right"
        };
        format!("center {} in to {who}", in_text(x.abs()))
    };
    format!("{vertical}, {horizontal}")
}

fn in_text(v: f32) -> String {
    mockup::inch_text(mockup::hundredths(v))
}

/// A new placement of `art` on `side` at the usual place.
pub fn new_placement(m: &Mockup, side: Side, art: &str, part: u32) -> Placement {
    let (x, top, width) = match presets(m.garment, side).first() {
        Some(p) => (p.x, p.top, p.width),
        None => (0.0, 2.0, mockup::inches(m.picture_width) * 0.4),
    };
    Placement {
        art: art.to_string(),
        side,
        part,
        x: mockup::hundredths(x),
        top: mockup::hundredths(top),
        width: mockup::hundredths(width),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_side_draws_in_its_color() {
        for g in Garment::ALL {
            if g == Garment::Picture {
                continue;
            }
            for side in Side::ALL {
                let img = render(g, side, [190, 32, 42], 10.0).unwrap();
                let a = area(g, side);
                assert_eq!(img.width(), (a.w * 10.0).round() as u32, "{g:?} {side:?}");
                // The middle of the product (the usual place of the art) is
                // the product color.
                let pr = &presets(g, side)[0];
                // Beside the center seam of a cap's back.
                let px = ((pr.x + 0.5 - a.x) * 10.0) as u32;
                let py = ((pr.top + 0.6 - a.y) * 10.0) as u32;
                assert_eq!(
                    img.get_pixel(px, py).0,
                    [190, 32, 42, 255],
                    "{g:?} {side:?} at the place of the art"
                );
                // The corners are empty.
                assert_eq!(img.get_pixel(0, 0).0[3], 0);
            }
        }
    }

    #[test]
    fn words_for_the_floor() {
        let pl = Placement {
            x: 400,
            top: 250,
            width: 350,
            ..Default::default()
        };
        assert_eq!(
            describe(Garment::TShirt, Side::Front, &pl, 2.0),
            "top 2.5 in below the collar, center 4 in to the wearer's left"
        );
        assert_eq!(
            describe(Garment::TShirt, Side::Back, &pl, 2.0),
            "top 2.5 in below the collar, center 4 in to the wearer's right"
        );
        let cap = Placement {
            top: -330,
            width: 400,
            ..Default::default()
        };
        assert_eq!(
            describe(Garment::Cap, Side::Front, &cap, 2.0),
            "bottom 1.3 in above the bill, centered"
        );
        assert_eq!(color_name([30, 30, 34]), "Black");
        assert_eq!(color_name([1, 2, 3]), "Custom color");
    }
}
