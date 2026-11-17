//! Previews of the files of a job: pictures (PNG, JPG, GIF, BMP, WebP,
//! TIFF), SVG drawings and text files (notes, CSV, emails). PDF, AI and the
//! design files have no preview: Open shows them in their program.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use image::RgbaImage;
use resvg::{tiny_skia, usvg};

/// Larger files get no preview (a big file on the NAS is slow to read).
pub const MAX_BYTES: u64 = 40 * 1024 * 1024;
/// The first part of a text file that the preview shows.
const MAX_TEXT: usize = 24 * 1024;

pub enum Preview {
    Picture(RgbaImage),
    Text(String),
    /// No preview, with the reason.
    None(String),
}

fn ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn is_picture(path: &Path) -> bool {
    matches!(
        ext(path).as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff"
    )
}

pub fn is_svg(path: &Path) -> bool {
    matches!(ext(path).as_str(), "svg" | "svgz")
}

fn is_text(path: &Path) -> bool {
    matches!(
        ext(path).as_str(),
        "txt" | "csv" | "eml" | "json" | "md" | "log" | "ini" | "xml"
    )
}

/// The fonts of Windows for the text in SVG files (read once).
fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

/// An SVG drawing as a picture at most `max_px` wide or high.
fn svg(path: &Path, max_px: u32) -> Result<RgbaImage, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let opt = usvg::Options {
        resources_dir: path.parent().map(Path::to_path_buf),
        fontdb: fonts(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(&data, &opt).map_err(|e| e.to_string())?;
    let size = tree.size();
    let k = max_px as f32 / size.width().max(size.height()).max(1.0);
    let w = ((size.width() * k).round() as u32).max(1);
    let h = ((size.height() * k).round() as u32).max(1);
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("the drawing is empty")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage::from_raw(w, h, rgba).ok_or_else(|| "the drawing cannot be shown".into())
}

/// A picture of the file at most `max_px` wide or high (pictures and
/// SVG), or None.
pub fn picture(path: &Path, max_px: u32) -> Option<RgbaImage> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_BYTES {
        return None;
    }
    if is_svg(path) {
        return svg(path, max_px).ok();
    }
    if !is_picture(path) {
        return None;
    }
    let img = image::open(path).ok()?;
    Some(if img.width() > max_px || img.height() > max_px {
        img.thumbnail(max_px, max_px).into_rgba8()
    } else {
        img.into_rgba8()
    })
}

/// The preview of a file.
pub fn load(path: &Path, max_px: u32) -> Preview {
    let Ok(meta) = std::fs::metadata(path) else {
        return Preview::None("The file cannot be read.".into());
    };
    if meta.len() > MAX_BYTES {
        return Preview::None("The file is too large for a preview. Click Open.".into());
    }
    if is_svg(path) {
        return match svg(path, max_px) {
            Ok(p) => Preview::Picture(p),
            Err(e) => Preview::None(format!("The drawing cannot be shown: {e}")),
        };
    }
    if is_picture(path) {
        return match picture(path, max_px) {
            Some(p) => Preview::Picture(p),
            None => Preview::None("The picture cannot be read.".into()),
        };
    }
    if is_text(path) {
        return match std::fs::read(path) {
            Ok(bytes) => {
                let cut = bytes.len() > MAX_TEXT;
                let mut t =
                    String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_TEXT)]).to_string();
                if cut {
                    t.push_str("\n…");
                }
                Preview::Text(t)
            }
            Err(e) => Preview::None(e.to_string()),
        };
    }
    Preview::None("No preview for this kind of file. Click Open to see it in its program.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_pictures_and_text() {
        let dir = std::env::temp_dir().join(format!("uji-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg_file = dir.join("logo.svg");
        std::fs::write(
            &svg_file,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="200" height="100" fill="#e2343a"/></svg>"##,
        )
        .unwrap();
        let Preview::Picture(p) = load(&svg_file, 400) else {
            panic!("no picture")
        };
        assert_eq!((p.width(), p.height()), (400, 200));
        assert_eq!(p.get_pixel(10, 10).0, [226, 52, 58, 255]);

        let png = dir.join("a.png");
        RgbaImage::from_pixel(1000, 500, image::Rgba([1, 2, 3, 255]))
            .save(&png)
            .unwrap();
        let small = picture(&png, 300).unwrap();
        assert_eq!((small.width(), small.height()), (300, 150));

        let eml = dir.join("order.eml");
        std::fs::write(&eml, "Subject: 20 more decals").unwrap();
        assert!(matches!(load(&eml, 100), Preview::Text(t) if t.contains("20 more")));
        let ai = dir.join("art.ai");
        std::fs::write(&ai, "x").unwrap();
        assert!(matches!(load(&ai, 100), Preview::None(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
