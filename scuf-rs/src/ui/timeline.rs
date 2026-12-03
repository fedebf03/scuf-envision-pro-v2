//! Macro timeline: one block per step, width proportional to duration.
//! Click to select, drag the right edge to change the duration, drag a block to reorder.

use super::theme;
use crate::config::{PAD_BUTTONS, Step};
use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};

const HEIGHT: f32 = 66.0;
const MIN_BLOCK: f32 = 26.0;
const HANDLE: f32 = 7.0;

/// Drag state kept by the caller between frames.
#[derive(Default)]
pub struct TimelineState {
    pub moving: Option<usize>,
    /// (step, ms at start, pointer x at start, px per ms at start)
    pub resizing: Option<(usize, u32, f32, f32)>,
}

fn block_color(step: &Step) -> Color32 {
    if step.out.is_empty() {
        return theme::BORDER;
    }
    PAD_BUTTONS
        .iter()
        .find(|(_, b)| step.out.buttons & b != 0)
        .map(|(n, _)| theme::button_color(n))
        .unwrap_or(theme::ACCENT)
}

fn short_label(step: &Step) -> String {
    if step.out.is_empty() {
        return "espera".into();
    }
    let names: Vec<&str> = PAD_BUTTONS
        .iter()
        .filter(|(_, b)| step.out.buttons & b != 0)
        .map(|(n, _)| *n)
        .collect();
    let mut s = names.join("+");
    let analog = step.out.lt.is_some() || step.out.rt.is_some() || step.out.lx.is_some() || step.out.rx.is_some();
    if analog {
        if !s.is_empty() {
            s.push('+');
        }
        s.push('~');
    }
    s
}

/// Draws the timeline. `selected` is the highlighted step, `playhead` an optional time in ms.
/// Returns true if steps changed. `editable` is false while recording.
pub fn show(
    ui: &mut Ui,
    steps: &mut Vec<Step>,
    selected: &mut Option<usize>,
    state: &mut TimelineState,
    playhead: Option<u32>,
    editable: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT + 18.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(10), theme::PANEL);
    if steps.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Sin pasos todavía",
            FontId::proportional(13.0),
            theme::WEAK,
        );
        return false;
    }
    let total: u32 = steps.iter().map(|s| s.ms.max(1)).sum();
    let inner = rect.shrink2(vec2(8.0, 8.0));
    let gaps = 3.0 * (steps.len() as f32 - 1.0);
    // Blocks get at least MIN_BLOCK px; the rest is shared proportionally.
    let free = (inner.width() - gaps - MIN_BLOCK * steps.len() as f32).max(0.0);
    let per_ms = free / total as f32;
    let mut rects = Vec::with_capacity(steps.len());
    let mut x = inner.left();
    for s in steps.iter() {
        let w = MIN_BLOCK + s.ms.max(1) as f32 * per_ms;
        rects.push(Rect::from_min_size(pos2(x, inner.top()), vec2(w, HEIGHT - 6.0)));
        x += w + 3.0;
    }

    let mut changed = false;
    let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
    let down = ui.ctx().input(|i| i.pointer.primary_down());

    for (i, (s, r)) in steps.iter().zip(&rects).enumerate() {
        let sel = *selected == Some(i);
        let color = block_color(s);
        let fill = if s.out.is_empty() {
            theme::CARD
        } else {
            color.gamma_multiply(if sel { 0.95 } else { 0.55 })
        };
        painter.rect(
            *r,
            CornerRadius::same(7),
            fill,
            Stroke::new(
                if sel { 2.0 } else { 1.0 },
                if sel { theme::TEXT } else { color.gamma_multiply(0.8) },
            ),
            egui::StrokeKind::Inside,
        );
        if s.ramp {
            painter.line_segment(
                [r.left_bottom() + vec2(4.0, -4.0), r.right_top() + vec2(-4.0, 4.0)],
                Stroke::new(1.5, theme::TEXT.gamma_multiply(0.35)),
            );
        }
        if s.until_release {
            painter.text(
                r.right_top() + vec2(-5.0, 3.0),
                Align2::RIGHT_TOP,
                "∞",
                FontId::proportional(13.0),
                theme::TEXT,
            );
        }
        if r.width() > 30.0 {
            let text_color = if s.out.is_empty() { theme::WEAK } else { theme::BG };
            painter.text(
                r.center() - vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                short_label(s),
                FontId::proportional(12.5),
                text_color,
            );
            painter.text(
                r.center() + vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                format!("{} ms", s.ms),
                FontId::proportional(10.5),
                text_color,
            );
        }
        if !editable {
            continue;
        }
        let handle = Rect::from_min_max(pos2(r.right() - HANDLE, r.top()), r.max);
        let h = ui.interact(handle, ui.scope_id().with(("tl_handle", i)), Sense::drag());
        if h.hovered() || state.resizing.is_some_and(|(k, ..)| k == i) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            painter.rect_filled(
                handle.shrink2(vec2(2.0, 14.0)),
                CornerRadius::same(2),
                theme::TEXT.gamma_multiply(0.7),
            );
        }
        if h.drag_started() {
            state.resizing = Some((i, s.ms, pointer.map_or(r.right(), |p| p.x), per_ms.max(0.05)));
        }
        let body = Rect::from_min_max(r.min, pos2(r.right() - HANDLE, r.bottom()));
        let b = ui.interact(body, ui.scope_id().with(("tl_block", i)), Sense::click_and_drag());
        if b.clicked() {
            *selected = if sel { None } else { Some(i) };
        }
        if b.drag_started() {
            state.moving = Some(i);
            *selected = Some(i);
        }
        if b.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }

    // Ruler with total duration.
    painter.text(
        pos2(rect.right() - 8.0, rect.bottom() - 4.0),
        Align2::RIGHT_BOTTOM,
        format!("{total} ms"),
        FontId::proportional(10.5),
        theme::WEAK,
    );

    if let Some(t) = playhead {
        let mut acc = 0u32;
        for (s, r) in steps.iter().zip(&rects) {
            let ms = s.ms.max(1);
            if t < acc + ms {
                let x = r.left() + r.width() * (t - acc) as f32 / ms as f32;
                painter.line_segment(
                    [pos2(x, rect.top() + 2.0), pos2(x, rect.bottom() - 2.0)],
                    Stroke::new(2.0, theme::TEXT),
                );
                break;
            }
            acc += ms;
        }
    }

    if !down {
        state.moving = None;
        state.resizing = None;
    }
    if let (Some((i, start_ms, start_x, scale)), Some(p)) = (state.resizing, pointer)
        && i < steps.len()
    {
        let ms = (start_ms as f32 + (p.x - start_x) / scale).round().clamp(1.0, 10000.0);
        let ms = ((ms / 5.0).round() * 5.0).max(5.0) as u32;
        if steps[i].ms != ms {
            steps[i].ms = ms;
            changed = true;
        }
    }
    if let (Some(i), Some(p)) = (state.moving, pointer)
        && i < steps.len()
    {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if i + 1 < steps.len() && p.x > rects[i + 1].center().x {
            steps.swap(i, i + 1);
            state.moving = Some(i + 1);
            *selected = Some(i + 1);
            changed = true;
        } else if i > 0 && p.x < rects[i - 1].center().x {
            steps.swap(i, i - 1);
            state.moving = Some(i - 1);
            *selected = Some(i - 1);
            changed = true;
        }
    }
    changed
}
