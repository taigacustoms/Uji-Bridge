//! The pictures of a mockup: the product with its art, for the mockup
//! sheet and the job sheets of the parts.

use std::collections::HashMap;
use std::path::Path;

use image::{Rgba, RgbaImage, imageops};
use shop_job::mockup::{self, Garment, Mockup, Side};

use crate::garments::{self, Area};

/// The art of a job, read once (None: the file cannot be shown).
pub type ArtCache = HashMap<String, Option<RgbaImage>>;

/// The largest size of an art picture that a mockup reads.
pub const ART_PX: u32 = 1400;

/// The picture of a file of the job (read once).
pub fn art<'a>(cache: &'a mut ArtCache, folder: &Path, name: &str) -> Option<&'a RgbaImage> {
    if name.is_empty() {
        return None;
    }
    cache
        .entry(name.to_string())
        .or_insert_with(|| crate::preview::picture(&folder.join(name), ART_PX))
        .as_ref()
}

/// The photo of a side, for [`Garment::Picture`].
fn photo_name(m: &Mockup, side: Side) -> &str {
    match side {
        Side::Front => &m.front_picture,
        Side::Back => &m.back_picture,
    }
}

/// The area of a side in inches (a photo: its own size).
pub fn side_area(m: &Mockup, side: Side, photo_px: Option<(u32, u32)>) -> Area {
    match m.garment {
        Garment::Picture => {
            garments::picture_area(mockup::inches(m.picture_width), photo_px.unwrap_or((1, 1)))
        }
        g => garments::area(g, side),
    }
}

/// One side of the mockup, `px_per_in` pixels for each inch, on white.
/// None when the side has no product picture (a photo not chosen).
pub fn side_picture(
    m: &Mockup,
    side: Side,
    folder: &Path,
    cache: &mut ArtCache,
    px_per_in: f32,
) -> Option<RgbaImage> {
    let (area, product) = match m.garment {
        Garment::Picture => {
            let photo = art(cache, folder, photo_name(m, side))?.clone();
            let a = side_area(m, side, Some(photo.dimensions()));
            let w = (a.w * px_per_in).round().max(1.0) as u32;
            let h = (a.h * px_per_in).round().max(1.0) as u32;
            (
                a,
                imageops::resize(&photo, w, h, imageops::FilterType::Triangle),
            )
        }
        g => (
            garments::area(g, side),
            garments::render(g, side, m.color, px_per_in)?,
        ),
    };
    let mut out = RgbaImage::from_pixel(product.width(), product.height(), Rgba([255; 4]));
    imageops::overlay(&mut out, &product, 0, 0);
    for pl in m.on(side) {
        let Some(pic) = art(cache, folder, &pl.art) else {
            continue;
        };
        let (w, h) = garments::art_size(pl, pic.dimensions());
        let pw = (w * px_per_in).round().max(1.0) as u32;
        let ph = (h * px_per_in).round().max(1.0) as u32;
        let scaled = imageops::resize(pic, pw, ph, imageops::FilterType::Triangle);
        let left = ((mockup::inches(pl.x) - w / 2.0 - area.x) * px_per_in).round() as i64;
        let top = ((mockup::inches(pl.top) - area.y) * px_per_in).round() as i64;
        imageops::overlay(&mut out, &scaled, left, top);
    }
    Some(out)
}

/// Both sides next to each other (the front at the left) on white, for the
/// job sheet of a part. Returns the picture and, for each side, its name
/// and the middle of it (0 to 1 of the width).
pub fn both_sides(
    m: &Mockup,
    folder: &Path,
    cache: &mut ArtCache,
    px_per_in: f32,
) -> Option<(RgbaImage, Vec<(Side, f32)>)> {
    let sides: Vec<(Side, RgbaImage)> = Side::ALL
        .iter()
        .filter_map(|s| side_picture(m, *s, folder, cache, px_per_in).map(|p| (*s, p)))
        .collect();
    if sides.is_empty() {
        return None;
    }
    let gap = (px_per_in * 1.5).round() as u32;
    let w: u32 = sides.iter().map(|(_, p)| p.width()).sum::<u32>() + gap * (sides.len() as u32 - 1);
    let h = sides.iter().map(|(_, p)| p.height()).max().unwrap_or(1);
    let mut out = RgbaImage::from_pixel(w, h, Rgba([255; 4]));
    let mut x = 0u32;
    let mut middles = Vec::new();
    for (side, p) in &sides {
        imageops::overlay(&mut out, p, i64::from(x), i64::from((h - p.height()) / 2));
        middles.push((*side, (x as f32 + p.width() as f32 / 2.0) / w as f32));
        x += p.width() + gap;
    }
    Some((out, middles))
}

/// The lines of a mockup for the floor: "Front: logo.png (Part 01),
/// 3.5 × 2.1 in, top 2.5 in below the collar, centered".
pub fn lines(
    m: &Mockup,
    folder: &Path,
    cache: &mut ArtCache,
    only_part: Option<u32>,
) -> Vec<String> {
    let mut out = Vec::new();
    for side in Side::ALL {
        for pl in m.on(side) {
            if only_part.is_some_and(|n| pl.part != n) {
                continue;
            }
            let px = art(cache, folder, &pl.art)
                .map(|p| p.dimensions())
                .unwrap_or((1, 1));
            let (w, h) = garments::art_size(pl, px);
            let part = if pl.part > 0 {
                format!(" (Part {:02})", pl.part)
            } else {
                String::new()
            };
            out.push(format!(
                "{}: {}{part}, {} × {} in, {}",
                side.name(),
                pl.art,
                inch(w),
                inch(h),
                garments::describe(m.garment, side, pl, h)
            ));
        }
    }
    out
}

fn inch(v: f32) -> String {
    mockup::inch_text(mockup::hundredths(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shop_job::mockup::Placement;

    #[test]
    fn the_art_is_on_the_shirt_where_it_goes() {
        let dir = std::env::temp_dir().join(format!("uji-mockup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A blue square logo, 100 × 100 px.
        RgbaImage::from_pixel(100, 100, Rgba([20, 60, 230, 255]))
            .save(dir.join("logo.png"))
            .unwrap();
        let mut m = Mockup::new(Garment::TShirt);
        m.color = [250, 250, 250];
        m.placements.push(Placement {
            art: "logo.png".into(),
            side: Side::Front,
            part: 1,
            x: 400,
            top: 250,
            width: 350,
        });
        let mut cache = ArtCache::new();
        let k = 10.0;
        let front = side_picture(&m, Side::Front, &dir, &mut cache, k).unwrap();
        let a = garments::area(Garment::TShirt, Side::Front);
        // The middle of the logo: 4 in right, 2.5 + 1.75 in down.
        let px = ((4.0 - a.x) * k) as u32;
        let py = ((2.5 + 1.75 - a.y) * k) as u32;
        assert_eq!(front.get_pixel(px, py).0, [20, 60, 230, 255]);
        // Outside of the shirt it is white paper.
        assert_eq!(front.get_pixel(0, 0).0, [255, 255, 255, 255]);

        let (both, middles) = both_sides(&m, &dir, &mut cache, k).unwrap();
        assert_eq!(middles.len(), 2);
        assert!(both.width() > front.width() * 2);
        let l = lines(&m, &dir, &mut cache, Some(1));
        assert_eq!(
            l,
            [
                "Front: logo.png (Part 01), 3.5 × 3.5 in, top 2.5 in below the collar, center 4 in to the wearer's left"
            ]
        );
        assert!(lines(&m, &dir, &mut cache, Some(2)).is_empty());

        // A photo of the product that is not chosen has no picture.
        let photo = Mockup::new(Garment::Picture);
        assert!(side_picture(&photo, Side::Front, &dir, &mut cache, k).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
