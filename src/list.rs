//! The rows of the job and customer lists: one click target with two lines
//! of text that are cut with "…" when the list is narrow.

use eframe::egui::{self, Color32, FontId, Sense, text::LayoutJob, text::TextWrapping};

/// A piece of text in a row.
pub struct Span {
    pub text: String,
    /// None: the normal text color.
    pub color: Option<Color32>,
    pub strong: bool,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Span {
            text: text.into(),
            color: None,
            strong: false,
        }
    }

    pub fn strong(text: impl Into<String>) -> Self {
        Span {
            strong: true,
            ..Span::plain(text)
        }
    }

    pub fn colored(text: impl Into<String>, color: Color32) -> Self {
        Span {
            color: Some(color),
            ..Span::plain(text)
        }
    }

    pub fn weak(text: impl Into<String>) -> Self {
        Span {
            color: Some(Color32::TRANSPARENT),
            ..Span::plain(text)
        }
    }
}

#[derive(Default)]
pub struct Row {
    pub top: Vec<Span>,
    pub top_right: Option<Span>,
    pub bottom: Option<Span>,
    /// A colored label at the right of the second line.
    pub chip: Option<(String, Color32)>,
}

pub fn show(ui: &mut egui::Ui, row: &Row, selected: bool) -> egui::Response {
    let two_lines = row.bottom.is_some() || row.chip.is_some();
    let h = if two_lines { 48.0 } else { 30.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let vis = ui.visuals().clone();
    // The selected row: a light fill and a bar of the accent color at the
    // left, so red text (late, rush) stays easy to read.
    let fill = if selected {
        vis.widgets.active.weak_bg_fill
    } else if resp.hovered() {
        vis.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, fill);
    if selected {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(4.0, rect.height()));
        painter.rect_filled(bar, 2.0, crate::theme::ACCENT);
    }
    let inner = rect.shrink2(egui::vec2(8.0, 6.0));
    let font = FontId::proportional(14.5);
    let small = FontId::proportional(12.5);
    let color_of = |s: &Span| match s.color {
        Some(c) if c == Color32::TRANSPARENT => vis.weak_text_color(),
        Some(c) => c,
        None if s.strong => vis.strong_text_color(),
        None => vis.text_color(),
    };
    let galley = |s: &Span, font: &FontId, max: f32| {
        let mut job = LayoutJob::simple_singleline(s.text.clone(), font.clone(), color_of(s));
        job.wrap = TextWrapping::truncate_at_width(max.max(1.0));
        painter.layout_job(job)
    };

    // The first line.
    let mut right = inner.right();
    if let Some(s) = &row.top_right {
        let g = galley(s, &small, inner.width() * 0.5);
        right -= g.size().x;
        painter.galley(egui::pos2(right, inner.top() + 2.0), g, vis.text_color());
        right -= 10.0;
    }
    let mut x = inner.left();
    for s in &row.top {
        if x >= right {
            break;
        }
        let g = galley(s, &font, right - x);
        let w = g.size().x;
        painter.galley(egui::pos2(x, inner.top()), g, vis.text_color());
        x += w + 8.0;
    }

    // The second line.
    if two_lines {
        let y = inner.top() + 19.0;
        let mut right = inner.right();
        if let Some((text, color)) = &row.chip {
            let g = painter.layout_no_wrap(text.clone(), small.clone(), vis.strong_text_color());
            let chip = egui::Rect::from_min_size(
                egui::pos2(right - g.size().x - 12.0, y),
                egui::vec2(g.size().x + 12.0, g.size().y + 2.0),
            );
            painter.rect_filled(chip, 8.0, color.gamma_multiply(0.3));
            painter.rect_stroke(
                chip,
                8.0,
                egui::Stroke::new(1.0, *color),
                egui::StrokeKind::Inside,
            );
            painter.galley(chip.min + egui::vec2(6.0, 1.0), g, vis.text_color());
            right = chip.left() - 10.0;
        }
        if let Some(s) = &row.bottom {
            let g = galley(s, &small, right - inner.left());
            painter.galley(egui::pos2(inner.left(), y + 1.0), g, vis.text_color());
        }
    }
    resp
}
