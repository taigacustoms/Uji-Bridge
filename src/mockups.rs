//! The Mockups page of a job: the product (a T-shirt, a hoodie, a cap or a
//! photo of it) in its color, front and back, with the art of the job where
//! it goes. Drag the art to move it, drag its corner to size it. The mockup
//! sheet prints all mockups of the job; the job sheet of a part shows the
//! mockup with its art.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use egui_phosphor::regular as ph;
use shop_job::mockup::{self, Garment, Mockup, Placement, Side};

use crate::app::UjiApp;
use crate::garments::{self, Area};
use crate::mockup_pdf::{self, MockupDoc};
use crate::mockup_render::{self, ArtCache};
use crate::theme;

/// Pixels for each inch of the product drawings on the screen.
const SCREEN_PX_PER_IN: f32 = 30.0;
/// The largest art picture on the screen.
const SCREEN_ART_PX: u32 = 900;

#[derive(Clone)]
struct ArtTex {
    tex: egui::TextureHandle,
    px: (u32, u32),
}

struct Drag {
    index: usize,
    resize: bool,
    start: Placement,
    total: Vec2,
}

/// The state of the Mockups page.
pub struct MockupView {
    pub job: u32,
    /// The mockup that is shown.
    pub sel: usize,
    /// The selected art (an index of the placements).
    pub placed: Option<usize>,
    garments: HashMap<(Garment, Side, [u8; 3]), Option<egui::TextureHandle>>,
    art: HashMap<String, Option<ArtTex>>,
    /// The pictures of the job when the art was read (name, time, size):
    /// a changed file is read again.
    seen: Vec<(String, Option<std::time::SystemTime>, u64)>,
    drag: Option<Drag>,
    /// Where the art is on the screen now (an index of the placements).
    pub shown: Vec<(usize, Rect)>,
}

impl MockupView {
    pub fn new(job: u32) -> Self {
        MockupView {
            job,
            sel: 0,
            placed: None,
            garments: HashMap::new(),
            art: HashMap::new(),
            seen: Vec::new(),
            drag: None,
            shown: Vec::new(),
        }
    }

    fn garment_tex(
        &mut self,
        ctx: &egui::Context,
        g: Garment,
        side: Side,
        c: [u8; 3],
    ) -> Option<egui::TextureHandle> {
        // A color picker makes many colors: keep the last ones only.
        if self.garments.len() > 40 {
            self.garments.clear();
        }
        self.garments
            .entry((g, side, c))
            .or_insert_with(|| {
                let img = garments::render(g, side, c, SCREEN_PX_PER_IN)?;
                Some(texture(ctx, &format!("garment_{g:?}_{side:?}"), &img))
            })
            .clone()
    }

    fn art_tex(&mut self, ctx: &egui::Context, folder: &Path, name: &str) -> Option<ArtTex> {
        if name.is_empty() {
            return None;
        }
        self.art
            .entry(name.to_string())
            .or_insert_with(|| {
                let img = crate::preview::picture(&folder.join(name), SCREEN_ART_PX)?;
                Some(ArtTex {
                    px: img.dimensions(),
                    tex: texture(ctx, &format!("mockup_art_{name}"), &img),
                })
            })
            .clone()
    }
}

fn texture(ctx: &egui::Context, name: &str, img: &image::RgbaImage) -> egui::TextureHandle {
    let ci = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    ctx.load_texture(name, ci, egui::TextureOptions::LINEAR)
}

fn color32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The words for `top` on this product.
fn top_label(g: Garment) -> &'static str {
    match g {
        Garment::Cap => "Top from the bill seam",
        Garment::Picture => "Top from the photo's top",
        _ => "Top below the collar",
    }
}

/// A part of the job, for the Part list.
struct PartInfo {
    number: u32,
    label: String,
    art: Vec<String>,
}

/// Draws one side and lets the user move and size its art. Returns true if
/// a placement changed.
#[allow(clippy::too_many_arguments)]
fn canvas(
    ui: &mut egui::Ui,
    view: &mut MockupView,
    m: &mut Mockup,
    side: Side,
    folder: Option<&Path>,
    size: Vec2,
) -> bool {
    let ctx = ui.ctx().clone();
    let mut changed = false;
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_gray(244));

    // The product: its drawing, or the photo of this side.
    let (area, product): (Area, Option<egui::TextureHandle>) = match m.garment {
        Garment::Picture => {
            let name = match side {
                Side::Front => m.front_picture.clone(),
                Side::Back => m.back_picture.clone(),
            };
            let photo = folder.and_then(|f| view.art_tex(&ctx, f, &name));
            (
                mockup_render::side_area(m, side, photo.as_ref().map(|p| p.px)),
                photo.map(|p| p.tex),
            )
        }
        g => (
            garments::area(g, side),
            view.garment_tex(&ctx, g, side, m.color),
        ),
    };
    let s = ((rect.width() - 16.0) / area.w)
        .min((rect.height() - 16.0) / area.h)
        .max(0.1);
    let middle = (area.x + area.w / 2.0, area.y + area.h / 2.0);
    let to_screen = |x: f32, y: f32| -> Pos2 {
        rect.center() + egui::vec2((x - middle.0) * s, (y - middle.1) * s)
    };
    let full = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    match &product {
        Some(t) => {
            painter.image(
                t.id(),
                Rect::from_min_max(
                    to_screen(area.x, area.y),
                    to_screen(area.x + area.w, area.y + area.h),
                ),
                full,
                Color32::WHITE,
            );
        }
        None => {
            let text = if m.garment == Garment::Picture {
                format!(
                    "Choose a photo of the {} (above).",
                    side.name().to_lowercase()
                )
            } else {
                "The product cannot be drawn.".to_string()
            };
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(14.0),
                Color32::from_gray(110),
            );
        }
    }

    // The art of this side, in its order (the last one on top).
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    for (i, pl) in m.placements.iter().enumerate() {
        if pl.side != side {
            continue;
        }
        let tex = folder.and_then(|f| view.art_tex(&ctx, f, &pl.art));
        let (w, h) = garments::art_size(pl, tex.as_ref().map(|t| t.px).unwrap_or((1, 1)));
        let r = Rect::from_min_size(
            to_screen(mockup::inches(pl.x) - w / 2.0, mockup::inches(pl.top)),
            egui::vec2(w * s, h * s),
        );
        match &tex {
            Some(t) => {
                painter.image(t.tex.id(), r, full, Color32::WHITE);
            }
            None => {
                painter.rect_filled(r, 2.0, Color32::from_gray(200));
                painter.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    &pl.art,
                    egui::FontId::proportional(11.0),
                    Color32::from_gray(60),
                );
            }
        }
        rects.push((i, r));
    }
    view.shown.extend(rects.iter().copied());
    let handle_of = |r: Rect| Rect::from_center_size(r.right_bottom(), egui::vec2(12.0, 12.0));
    let hit = |pos: Pos2| -> Option<usize> {
        rects
            .iter()
            .rev()
            .find(|(_, r)| r.expand(2.0).contains(pos))
            .map(|(i, _)| *i)
    };
    let selected = view
        .placed
        .and_then(|i| rects.iter().find(|(j, _)| *j == i).copied());

    // Moving and sizing.
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let target = match selected {
            Some((i, r)) if handle_of(r).contains(pos) => Some((i, true)),
            _ => hit(pos).map(|i| (i, false)),
        };
        view.drag = target.map(|(index, resize)| Drag {
            index,
            resize,
            start: m.placements[index].clone(),
            total: Vec2::ZERO,
        });
        if let Some((i, _)) = target {
            view.placed = Some(i);
        }
    }
    let mut snapped = false;
    if resp.dragged()
        && let Some(dr) = view.drag.as_mut()
        && m.placements.get(dr.index).is_some_and(|p| p.side == side)
    {
        dr.total += resp.drag_delta();
        let (dx, dy) = (dr.total.x / s, dr.total.y / s);
        let pl = &mut m.placements[dr.index];
        if dr.resize {
            // The top left corner stays.
            let w0 = mockup::inches(dr.start.width);
            let w = (w0 + dx).max(0.25);
            pl.width = mockup::hundredths(w);
            pl.x = dr.start.x + mockup::hundredths((w - w0) / 2.0);
        } else {
            let mut x = mockup::inches(dr.start.x) + dx;
            // The center line pulls the art.
            if x.abs() < 0.25 {
                x = 0.0;
                snapped = true;
            }
            pl.x = mockup::hundredths(x);
            pl.top = dr.start.top + mockup::hundredths(dy);
        }
        changed = true;
    }
    if resp.drag_stopped() {
        view.drag = None;
    }
    if resp.clicked() {
        view.placed = resp.interact_pointer_pos().and_then(hit);
    }
    if let Some(pos) = resp.hover_pos() {
        if view.drag.is_some() {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        } else if selected.is_some_and(|(_, r)| handle_of(r).contains(pos)) {
            ctx.set_cursor_icon(CursorIcon::ResizeNwSe);
        } else if hit(pos).is_some() {
            ctx.set_cursor_icon(CursorIcon::Grab);
        }
    }

    // The selected art: its frame, the corner to size it and its size.
    let selected = view
        .placed
        .filter(|i| m.placements.get(*i).is_some_and(|p| p.side == side))
        .map(|i| {
            let pl = &m.placements[i];
            let px = folder
                .and_then(|f| view.art_tex(&ctx, f, &pl.art))
                .map(|t| t.px)
                .unwrap_or((1, 1));
            let (w, h) = garments::art_size(pl, px);
            let r = Rect::from_min_size(
                to_screen(mockup::inches(pl.x) - w / 2.0, mockup::inches(pl.top)),
                egui::vec2(w * s, h * s),
            );
            (r, w, h)
        });
    if snapped || view.drag.as_ref().is_some_and(|d| !d.resize) && selected.is_some() {
        let c = if snapped {
            theme::ACCENT
        } else {
            Color32::from_black_alpha(60)
        };
        painter.extend(egui::Shape::dashed_line(
            &[
                Pos2::new(to_screen(0.0, 0.0).x, rect.top()),
                Pos2::new(to_screen(0.0, 0.0).x, rect.bottom()),
            ],
            Stroke::new(1.0, c),
            6.0,
            4.0,
        ));
    }
    if let Some((r, w, h)) = selected {
        painter.rect_stroke(
            r,
            0.0,
            Stroke::new(2.0, theme::ACCENT),
            egui::StrokeKind::Outside,
        );
        painter.rect_filled(handle_of(r), 2.0, theme::ACCENT);
        let text = format!("{} × {} in", inch(w), inch(h));
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), Color32::WHITE);
        let at = Pos2::new(r.center().x - galley.size().x / 2.0, r.bottom() + 8.0);
        painter.rect_filled(
            Rect::from_min_size(at, galley.size()).expand(3.0),
            3.0,
            theme::ACCENT,
        );
        painter.galley(at, galley, Color32::WHITE);
    }
    changed
}

fn inch(v: f32) -> String {
    mockup::inch_text(mockup::hundredths(v))
}

/// The settings of the selected art, and the list of all art.
fn details(
    ui: &mut egui::Ui,
    view: &mut MockupView,
    m: &mut Mockup,
    files: &[String],
    parts: &[PartInfo],
    folder: Option<&Path>,
) -> bool {
    let ctx = ui.ctx().clone();
    let mut changed = false;
    let g = m.garment;
    if let Some(i) = view.placed.filter(|i| *i < m.placements.len()) {
        let mut remove = false;
        let pl = &mut m.placements[i];
        let px = folder
            .and_then(|f| view.art_tex(&ctx, f, &pl.art))
            .map(|t| t.px)
            .unwrap_or((1, 1));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{}:", pl.side.name())).strong());
            egui::ComboBox::from_id_salt("mockup_art")
                .selected_text(pl.art.clone())
                .width(180.0)
                .show_ui(ui, |ui| {
                    for f in files {
                        changed |= ui.selectable_value(&mut pl.art, f.clone(), f).changed();
                    }
                });
            ui.label("Part");
            let part_text = parts
                .iter()
                .find(|p| p.number == pl.part)
                .map(|p| p.label.clone())
                .unwrap_or_else(|| "(none)".into());
            egui::ComboBox::from_id_salt("mockup_part")
                .selected_text(part_text)
                .show_ui(ui, |ui| {
                    for p in parts {
                        changed |= ui
                            .selectable_value(&mut pl.part, p.number, &p.label)
                            .changed();
                    }
                    changed |= ui.selectable_value(&mut pl.part, 0, "(none)").changed();
                })
                .response
                .on_hover_text("The part that makes this art. Its job sheet shows this mockup.");
            ui.separator();
            let mut w = mockup::inches(pl.width);
            ui.label("Width");
            if ui
                .add(
                    egui::DragValue::new(&mut w)
                        .speed(0.05)
                        .range(0.25..=60.0)
                        .max_decimals(2)
                        .suffix(" in"),
                )
                .changed()
            {
                pl.width = mockup::hundredths(w);
                changed = true;
            }
            let (_, h) = garments::art_size(pl, px);
            ui.label(RichText::new(format!("× {} in high", inch(h))).weak())
                .on_hover_text("The height follows the art.");
            ui.separator();
            let mut x = mockup::inches(pl.x);
            ui.label("Across");
            if ui
                .add(
                    egui::DragValue::new(&mut x)
                        .speed(0.05)
                        .max_decimals(2)
                        .suffix(" in"),
                )
                .on_hover_text(
                    "The center of the art from the center line. Plus is to the right in the picture.",
                )
                .changed()
            {
                pl.x = mockup::hundredths(x);
                changed = true;
            }
            let mut top = mockup::inches(pl.top);
            ui.label(top_label(g));
            if ui
                .add(
                    egui::DragValue::new(&mut top)
                        .speed(0.05)
                        .max_decimals(2)
                        .suffix(" in"),
                )
                .changed()
            {
                pl.top = mockup::hundredths(top);
                changed = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for p in garments::presets(g, pl.side) {
                if ui
                    .small_button(p.name)
                    .on_hover_text(format!(
                        "{} in wide, {}",
                        inch(p.width),
                        garments::describe(
                            g,
                            pl.side,
                            &Placement {
                                x: mockup::hundredths(p.x),
                                top: mockup::hundredths(p.top),
                                ..Default::default()
                            },
                            0.0
                        )
                    ))
                    .clicked()
                {
                    pl.x = mockup::hundredths(p.x);
                    pl.top = mockup::hundredths(p.top);
                    pl.width = mockup::hundredths(p.width);
                    changed = true;
                }
            }
            if ui.small_button("Center").clicked() {
                pl.x = 0;
                changed = true;
            }
            let other = match pl.side {
                Side::Front => Side::Back,
                Side::Back => Side::Front,
            };
            if ui
                .small_button(format!("Move to {}", other.name()))
                .clicked()
            {
                pl.side = other;
                changed = true;
            }
            if ui
                .small_button(RichText::new(format!("{}  Remove", ph::TRASH)).color(theme::LATE))
                .on_hover_text("Take this art off the mockup (Delete key).")
                .clicked()
            {
                remove = true;
            }
        });
        let (_, h) = garments::art_size(pl, px);
        ui.label(RichText::new(garments::describe(g, pl.side, pl, h)).weak());
        let delete = ui.input(|i| i.key_pressed(egui::Key::Delete))
            && ui.memory(|mem| mem.focused().is_none());
        if remove || delete {
            m.placements.remove(i);
            view.placed = None;
            changed = true;
        }
    } else {
        ui.label(
            RichText::new(
                "Add Art puts a file of the job on the front or the back. Click the art to \
                 choose it, drag it to move it, drag its corner to size it.",
            )
            .weak(),
        );
    }

    // All art of the mockup.
    if !m.placements.is_empty() {
        ui.separator();
        let cache = &mut view.art;
        let mut pick = None;
        for (i, pl) in m.placements.iter().enumerate() {
            let px = cache
                .get(&pl.art)
                .and_then(|t| t.as_ref().map(|t| t.px))
                .unwrap_or((1, 1));
            let (w, h) = garments::art_size(pl, px);
            let part = if pl.part > 0 {
                format!("  ·  Part {:02}", pl.part)
            } else {
                String::new()
            };
            let text = format!(
                "{}  ·  {}{part}  ·  {} × {} in  ·  {}",
                pl.side.name(),
                pl.art,
                inch(w),
                inch(h),
                garments::describe(g, pl.side, pl, h)
            );
            if ui
                .add(egui::Button::selectable(view.placed == Some(i), text).truncate())
                .clicked()
            {
                pick = Some(i);
            }
        }
        if pick.is_some() {
            view.placed = pick;
        }
    }
    changed
}

/// A name that no other mockup of the job has: "T-Shirt", "T-Shirt 2"…
fn free_name(list: &[Mockup], base: &str) -> String {
    let taken = |n: &str| list.iter().any(|m| m.name == n);
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|k| format!("{base} {k}"))
        .find(|n| !taken(n))
        .unwrap_or_default()
}

pub fn page(ui: &mut egui::Ui, app: &mut UjiApp, job: u32) {
    if app.mockups.as_ref().is_none_or(|v| v.job != job) {
        app.mockups = Some(MockupView::new(job));
    }
    if app.job_files.as_ref().is_none_or(|v| v.job != job) {
        crate::job_files::load(app, job);
    }
    // The pictures and drawings of the job.
    let seen: Vec<(String, Option<std::time::SystemTime>, u64)> = app
        .job_files
        .as_ref()
        .map(|v| {
            v.files
                .iter()
                .filter(|f| crate::preview::is_picture(&f.path) || crate::preview::is_svg(&f.path))
                .map(|f| (f.name.clone(), f.modified, f.size))
                .collect()
        })
        .unwrap_or_default();
    let files: Vec<String> = seen.iter().map(|f| f.0.clone()).collect();
    let folder: Option<PathBuf> = app.server.as_ref().map(|s| s.files_folder(job));
    let mut make = false;
    let (Some(view), Some(d)) = (app.mockups.as_mut(), app.job.as_mut()) else {
        return;
    };
    if view.seen != seen {
        view.art.clear();
        view.seen = seen;
    }
    let parts: Vec<PartInfo> = d
        .job
        .parts
        .iter()
        .map(|p| PartInfo {
            number: p.number,
            label: format!("Part {:02} · {}", p.number, p.work.name()),
            art: p.art.clone(),
        })
        .collect();
    let mut changed = false;

    // The mockups of the job and the commands.
    ui.horizontal_wrapped(|ui| {
        ui.menu_button(
            RichText::new(format!("{}  Add Mockup", ph::PLUS)).strong(),
            |ui| {
                for g in Garment::ALL {
                    if ui.button(g.name()).clicked() {
                        let mut m = Mockup::new(g);
                        m.name = free_name(&d.job.mockups, g.name());
                        d.job.mockups.push(m);
                        view.sel = d.job.mockups.len() - 1;
                        view.placed = None;
                        changed = true;
                        ui.close();
                    }
                }
            },
        );
        if !d.job.mockups.is_empty() {
            ui.separator();
            for (i, m) in d.job.mockups.iter().enumerate() {
                let name = if m.name.trim().is_empty() {
                    format!("Mockup {}", i + 1)
                } else {
                    m.name.clone()
                };
                if ui
                    .selectable_label(view.sel == i, RichText::new(name).size(15.0))
                    .clicked()
                {
                    view.sel = i;
                    view.placed = None;
                }
            }
            ui.separator();
            if ui
                .button(format!("{}  Mockup Sheet", ph::PRINTER))
                .on_hover_text(
                    "A page for each mockup: the front and the back, the size and the place \
                     of the art, and a line for the customer's approval.",
                )
                .clicked()
            {
                make = true;
            }
            if ui
                .button(ph::COPY)
                .on_hover_text("Make a copy of this mockup (for another color).")
                .clicked()
                && let Some(m) = d.job.mockups.get(view.sel).cloned()
            {
                let mut copy = m;
                copy.name = free_name(&d.job.mockups, &copy.name);
                d.job.mockups.push(copy);
                view.sel = d.job.mockups.len() - 1;
                view.placed = None;
                changed = true;
            }
            if ui
                .button(ph::TRASH)
                .on_hover_text("Remove this mockup from the job.")
                .clicked()
                && view.sel < d.job.mockups.len()
            {
                d.job.mockups.remove(view.sel);
                view.sel = view.sel.saturating_sub(1);
                view.placed = None;
                changed = true;
            }
        }
    });
    ui.add_space(4.0);

    if d.job.mockups.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ph::T_SHIRT).size(44.0).weak());
            ui.label(
                RichText::new(
                    "No mockups yet. Add Mockup: a T-shirt, a hoodie, a cap… then put the art \
                     of the job on the front and the back.",
                )
                .weak(),
            );
        });
        if changed {
            d.dirty = true;
        }
        return;
    }
    view.sel = view.sel.min(d.job.mockups.len() - 1);
    let m = &mut d.job.mockups[view.sel];

    // The product.
    ui.horizontal_wrapped(|ui| {
        ui.label("Name");
        changed |= ui
            .add(
                egui::TextEdit::singleline(&mut m.name)
                    .hint_text("Black tee, coaches' hoodie…")
                    .desired_width(170.0),
            )
            .changed();
        ui.label("Product");
        egui::ComboBox::from_id_salt("mockup_garment")
            .selected_text(m.garment.name())
            .show_ui(ui, |ui| {
                for g in Garment::ALL {
                    changed |= ui.selectable_value(&mut m.garment, g, g.name()).changed();
                }
            });
        ui.separator();
        if m.garment == Garment::Picture {
            for side in Side::ALL {
                ui.label(format!("{} photo", side.name()));
                let pick = match side {
                    Side::Front => &mut m.front_picture,
                    Side::Back => &mut m.back_picture,
                };
                egui::ComboBox::from_id_salt(("mockup_photo", side))
                    .selected_text(if pick.is_empty() {
                        "Choose…".to_string()
                    } else {
                        pick.clone()
                    })
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for f in &files {
                            changed |= ui.selectable_value(pick, f.clone(), f).changed();
                        }
                        changed |= ui.selectable_value(pick, String::new(), "(none)").changed();
                    });
            }
            let mut w = mockup::inches(m.picture_width);
            ui.label("Width in the photo");
            if ui
                .add(
                    egui::DragValue::new(&mut w)
                        .speed(0.1)
                        .range(1.0..=120.0)
                        .max_decimals(1)
                        .suffix(" in"),
                )
                .on_hover_text("How wide the photo is in real life: the art is sized with it.")
                .changed()
            {
                m.picture_width = mockup::hundredths(w);
                changed = true;
            }
        } else {
            ui.label("Color");
            for (name, c) in garments::COLORS {
                let on = m.color == *c;
                let b = egui::Button::new("")
                    .fill(color32(*c))
                    .min_size(egui::vec2(18.0, 18.0))
                    .stroke(if on {
                        Stroke::new(2.5, theme::ACCENT)
                    } else {
                        Stroke::new(1.0, Color32::from_gray(120))
                    });
                if ui.add(b).on_hover_text(*name).clicked() {
                    m.color = *c;
                    changed = true;
                }
            }
            changed |= egui::color_picker::color_edit_button_srgb(ui, &mut m.color)
                .on_hover_text("Another color")
                .changed();
            ui.label(RichText::new(garments::color_name(m.color)).weak());
        }
    });
    ui.add_space(4.0);

    // Front and back.
    view.shown.clear();
    let avail = ui.available_size();
    let cw = ((avail.x - 12.0) / 2.0).max(200.0);
    let ch = (avail.y - 200.0).clamp(240.0, cw * 1.05);
    ui.horizontal(|ui| {
        for side in Side::ALL {
            ui.vertical(|ui| {
                ui.set_width(cw);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(side.name()).size(16.0).strong());
                    ui.menu_button(format!("{}  Add Art", ph::IMAGE), |ui| {
                        if files.is_empty() {
                            ui.label("The job has no pictures. Add them on the Files page.");
                        }
                        for f in &files {
                            if ui.button(f).clicked() {
                                let part = parts
                                    .iter()
                                    .find(|p| p.art.contains(f))
                                    .or(parts.first())
                                    .map(|p| p.number)
                                    .unwrap_or(0);
                                let pl = garments::new_placement(m, side, f, part);
                                m.placements.push(pl);
                                view.placed = Some(m.placements.len() - 1);
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                });
                changed |= canvas(ui, view, m, side, folder.as_deref(), egui::vec2(cw, ch));
            });
        }
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .id_salt("mockup_details")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            changed |= details(ui, view, m, &files, &parts, folder.as_deref());
        });
    if changed {
        d.dirty = true;
    }
    if make {
        make_sheet(app);
    }
}

/// Makes the mockup sheet of the open job (`jobs\<n>\mockups\`) and shows
/// it in the sheet window. Returns its path.
pub fn make_sheet(app: &mut UjiApp) -> Option<PathBuf> {
    let server = app.server.clone()?;
    let job = app.job.as_ref()?.job.clone();
    if job.mockups.is_empty() {
        app.error("This job has no mockups. Add a mockup first.");
        return None;
    }
    let customer = app.catalog.customer(&job.customer).cloned();
    let shop = app.shop.clone().unwrap_or_default();
    let logo = app.logo.clone();
    let folder = server.files_folder(job.number);
    let doc = MockupDoc {
        job: &job,
        customer: customer.as_ref(),
        shop: &shop,
        logo: logo.as_deref(),
        folder: &folder,
    };
    let bytes = mockup_pdf::build(&doc, &mut ArtCache::new());
    let out = server.job_folder(job.number).join("mockups");
    let path = out.join(format!("J{}-mockups.pdf", job.number));
    if let Err(e) = std::fs::create_dir_all(&out).and_then(|_| std::fs::write(&path, &bytes)) {
        app.error(format!("{}: {e}", path.display()));
        return None;
    }
    let n = job.mockups.len();
    app.info(format!(
        "The mockup sheet is made ({n} page{}).",
        if n == 1 { "" } else { "s" }
    ));
    crate::sheet_view::show(app, path.clone());
    Some(path)
}

#[cfg(test)]
pub fn tests_add(app: &mut UjiApp, g: Garment, art: &str, side: Side, part: u32) {
    if let Some(d) = app.job.as_mut() {
        if d.job.mockups.is_empty() || d.job.mockups.last().is_some_and(|m| m.garment != g) {
            d.job.mockups.push(Mockup::new(g));
        }
        let m = d.job.mockups.last_mut().unwrap();
        let pl = garments::new_placement(m, side, art, part);
        m.placements.push(pl);
        d.dirty = true;
    }
}
