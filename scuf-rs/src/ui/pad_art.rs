//! Vector drawing of the controller seen from the back (paddles + side buttons) and the front G-key strip.
//! Built only from convex pieces so egui's tessellator fills them correctly.

use super::theme;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

/// How a button should look.
#[derive(Clone, Copy)]
pub struct Look {
    pub pressed: bool,
    pub selected: bool,
    pub assigned: bool,
}

const BODY: Color32 = Color32::from_rgb(30, 35, 45);
const BODY_EDGE: Color32 = Color32::from_rgb(50, 58, 74);
const TRIGGER: Color32 = Color32::from_rgb(24, 28, 36);

fn ellipse(center: Pos2, radii: Vec2, angle_deg: f32) -> Vec<Pos2> {
    let a = angle_deg.to_radians();
    (0..40)
        .map(|i| {
            let t = i as f32 / 40.0 * std::f32::consts::TAU;
            let (x, y) = (radii.x * t.cos(), radii.y * t.sin());
            center + vec2(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos())
        })
        .collect()
}

fn capsule(a: Pos2, b: Pos2, r: f32) -> Vec<Pos2> {
    let d = (b - a).normalized();
    let n = vec2(-d.y, d.x);
    let mut pts = Vec::new();
    for i in 0..=12 {
        let t = std::f32::consts::PI * i as f32 / 12.0;
        pts.push(b + (n * t.cos() + d * t.sin()) * r);
    }
    for i in 0..=12 {
        let t = std::f32::consts::PI * i as f32 / 12.0;
        pts.push(a - (n * t.cos() + d * t.sin()) * r);
    }
    pts
}

fn grow(points: &[Pos2], by: f32) -> Vec<Pos2> {
    let c = points.iter().fold(Vec2::ZERO, |acc, p| acc + p.to_vec2()) / points.len() as f32;
    let c = c.to_pos2();
    points.iter().map(|p| *p + (*p - c).normalized() * by).collect()
}

fn fill(points: Vec<Pos2>, color: Color32) -> Shape {
    Shape::convex_polygon(points, color, Stroke::NONE)
}

fn button_fill(look: Look) -> (Color32, Stroke) {
    if look.pressed {
        (theme::ACCENT, Stroke::new(2.0, theme::ACCENT))
    } else if look.selected {
        (theme::ACCENT_DIM, Stroke::new(2.0, theme::ACCENT))
    } else if look.assigned {
        (
            Color32::from_rgb(44, 54, 70),
            Stroke::new(1.0, Color32::from_rgb(70, 84, 106)),
        )
    } else {
        (Color32::from_rgb(36, 41, 52), Stroke::new(1.0, BODY_EDGE))
    }
}

struct Spot {
    name: &'static str,
    a: Pos2,
    b: Pos2,
    label: Pos2,
    align: Align2,
}

/// Draws the back view and returns the name of a clicked button.
pub fn back_view(
    ui: &mut Ui,
    width: f32,
    look: impl Fn(&str) -> Look,
    summary: impl Fn(&str) -> String,
) -> Option<&'static str> {
    let height = width * 0.66;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = |x: f32, y: f32| pos2(rect.left() + x * width, rect.top() + y * height);
    let s = width; // scale for radii
    let painter = ui.painter_at(rect.expand(4.0));

    // Silhouette pieces (back view: RT on the left, LT on the right).
    let body = vec![
        ellipse(p(0.29, 0.60), vec2(0.095 * s, 0.33 * height), 18.0),
        ellipse(p(0.71, 0.60), vec2(0.095 * s, 0.33 * height), -18.0),
        ellipse(p(0.50, 0.34), vec2(0.27 * s, 0.22 * height), 0.0),
        ellipse(p(0.37, 0.42), vec2(0.15 * s, 0.20 * height), 8.0),
        ellipse(p(0.63, 0.42), vec2(0.15 * s, 0.20 * height), -8.0),
    ];
    let triggers = [
        ellipse(p(0.33, 0.13), vec2(0.075 * s, 0.07 * height), -8.0),
        ellipse(p(0.67, 0.13), vec2(0.075 * s, 0.07 * height), 8.0),
    ];
    let small = FontId::proportional(11.0);

    let spots = [
        Spot {
            name: "S2",
            a: p(0.235, 0.27),
            b: p(0.225, 0.37),
            label: p(0.0, 0.30),
            align: Align2::LEFT_CENTER,
        },
        Spot {
            name: "P2",
            a: p(0.375, 0.44),
            b: p(0.340, 0.63),
            label: p(0.0, 0.52),
            align: Align2::LEFT_CENTER,
        },
        Spot {
            name: "P1",
            a: p(0.265, 0.62),
            b: p(0.215, 0.82),
            label: p(0.0, 0.78),
            align: Align2::LEFT_CENTER,
        },
        Spot {
            name: "S1",
            a: p(0.765, 0.27),
            b: p(0.775, 0.37),
            label: p(1.0, 0.30),
            align: Align2::RIGHT_CENTER,
        },
        Spot {
            name: "P3",
            a: p(0.625, 0.44),
            b: p(0.660, 0.63),
            label: p(1.0, 0.52),
            align: Align2::RIGHT_CENTER,
        },
        Spot {
            name: "P4",
            a: p(0.735, 0.62),
            b: p(0.785, 0.82),
            label: p(1.0, 0.78),
            align: Align2::RIGHT_CENTER,
        },
    ];
    // Leader lines go first so the body covers their inner part.
    for spot in &spots {
        let mid = spot.a + (spot.b - spot.a) * 0.5;
        let toward_left = spot.align == Align2::LEFT_CENTER;
        let elbow = pos2(
            if toward_left {
                rect.left() + 0.15 * width
            } else {
                rect.right() - 0.15 * width
            },
            spot.label.y,
        );
        let l = look(spot.name);
        let line_color = if l.selected || l.pressed {
            theme::ACCENT
        } else {
            BODY_EDGE
        };
        painter.line_segment([mid, elbow], Stroke::new(1.0, line_color));
    }
    for t in &triggers {
        painter.add(fill(grow(t, 1.5), BODY_EDGE));
        painter.add(fill(t.clone(), TRIGGER));
    }
    for piece in &body {
        painter.add(fill(grow(piece, 2.0), BODY_EDGE));
    }
    for piece in &body {
        painter.add(fill(piece.clone(), BODY));
    }
    painter.text(p(0.33, 0.085), Align2::CENTER_CENTER, "RT", small.clone(), theme::WEAK);
    painter.text(p(0.67, 0.085), Align2::CENTER_CENTER, "LT", small.clone(), theme::WEAK);
    painter.text(
        p(0.50, 0.25),
        Align2::CENTER_CENTER,
        "VISTA TRASERA",
        FontId::proportional(10.5),
        BODY_EDGE,
    );
    let mut clicked = None;
    for spot in &spots {
        let l = look(spot.name);
        let (fill_color, stroke) = button_fill(l);
        let r = if spot.name.starts_with('S') {
            0.016 * s
        } else {
            0.021 * s
        };
        let shape = capsule(spot.a, spot.b, r);
        let toward_left = spot.align == Align2::LEFT_CENTER;
        painter.add(Shape::convex_polygon(shape.clone(), fill_color, stroke));

        let name_color = if l.pressed || l.selected {
            theme::ACCENT
        } else {
            theme::TEXT
        };
        let name_pos = spot.label + vec2(0.0, -8.0);
        let text = summary(spot.name);
        let galley_w = 0.15 * width;
        painter.text(
            name_pos,
            spot.align,
            spot.name,
            FontId::new(15.0, egui::FontFamily::Name("bold".into())),
            name_color,
        );
        let detail = truncate(&text, galley_w, ui);
        painter.text(
            spot.label + vec2(0.0, 9.0),
            spot.align,
            detail,
            small.clone(),
            theme::WEAK,
        );

        let hit_shape = Rect::from_points(&shape).expand(6.0);
        let label_rect = Rect::from_min_size(
            if toward_left {
                pos2(spot.label.x, spot.label.y - 18.0)
            } else {
                pos2(spot.label.x - galley_w, spot.label.y - 18.0)
            },
            vec2(galley_w, 36.0),
        );
        for (k, area) in [hit_shape, label_rect].into_iter().enumerate() {
            let resp = ui
                .interact(area, ui.scope_id().with((spot.name, k)), Sense::click())
                .on_hover_text(&text);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                clicked = Some(spot.name);
            }
        }
    }
    clicked
}

fn truncate(text: &str, max_w: f32, ui: &Ui) -> String {
    let font = FontId::proportional(11.0);
    let fits =
        |t: &str| ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x) <= max_w;
    if fits(text) {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>() + "…";
        if fits(&t) {
            return t;
        }
    }
    String::new()
}

/// Front G-key strip. Returns the clicked key.
pub fn g_strip(ui: &mut Ui, width: f32, look: impl Fn(&str) -> Look) -> Option<&'static str> {
    const KEYS: [&str; 5] = ["G1", "G2", "G3", "G4", "G5"];
    let (rect, _) = ui.allocate_exact_size(vec2(width, 58.0), Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    let strip = Rect::from_center_size(rect.center(), vec2(width * 0.72, 40.0));
    painter.rect_filled(strip.expand(2.0), CornerRadius::same(20), BODY_EDGE);
    painter.rect_filled(strip, CornerRadius::same(20), BODY);
    painter.text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        "FRENTE",
        FontId::proportional(10.5),
        theme::WEAK,
    );
    let key_w = (strip.width() - 24.0) / 5.0;
    let mut clicked = None;
    for (i, name) in KEYS.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(strip.left() + 12.0 + i as f32 * key_w + 3.0, strip.top() + 7.0),
            vec2(key_w - 6.0, 26.0),
        );
        let l = look(name);
        let (fill_color, stroke) = button_fill(l);
        painter.rect(r, CornerRadius::same(13), fill_color, stroke, egui::StrokeKind::Inside);
        let text_color = if l.pressed {
            theme::BG
        } else if l.selected {
            theme::ACCENT
        } else {
            theme::TEXT
        };
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            *name,
            FontId::proportional(12.5),
            text_color,
        );
        let resp = ui.interact(r, ui.scope_id().with(("gkey", i)), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            clicked = Some(*name);
        }
    }
    clicked
}
