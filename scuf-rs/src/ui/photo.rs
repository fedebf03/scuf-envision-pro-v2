//! Real controller photo (front + back) taken from the user's own iCUE install at runtime
//! (`devices\envision_pro.rcc`, a Qt resource file), with clickable hotspots on top.

use super::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Ui, pos2, vec2};

const RCC: &str = r"C:\Program Files\Corsair\Corsair iCUE5 Software\devices\envision_pro.rcc";
const IMAGE: &str = "scuf_mappings.jpg";
pub const SIZE: [f32; 2] = [2965.0, 1120.0];

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn be16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

/// Finds a file by name in a Qt .rcc (v2/v3) and returns its (decompressed) bytes.
fn rcc_file(d: &[u8], wanted: &str) -> Option<Vec<u8>> {
    if d.get(..4)? != b"qres" {
        return None;
    }
    let (version, tree, data, names) = (
        be32(d, 4)?,
        be32(d, 8)? as usize,
        be32(d, 12)? as usize,
        be32(d, 16)? as usize,
    );
    let node = if version >= 2 { 22 } else { 14 };
    let name = |off: usize| -> Option<String> {
        let len = be16(d, names + off)? as usize;
        let raw = d.get(names + off + 6..names + off + 6 + len * 2)?;
        Some(String::from_utf16_lossy(
            &raw.chunks(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        ))
    };
    let mut stack = vec![0usize];
    while let Some(idx) = stack.pop() {
        let base = tree + idx * node;
        let flags = be16(d, base + 4)?;
        if flags & 2 != 0 {
            let (count, first) = (be32(d, base + 6)? as usize, be32(d, base + 10)? as usize);
            stack.extend(first..first + count);
        } else if name(be32(d, base)? as usize)? == wanted {
            let off = data + be32(d, base + 10)? as usize;
            let size = be32(d, off)? as usize;
            let blob = d.get(off + 4..off + 4 + size)?;
            return if flags & 1 != 0 {
                miniz_oxide::inflate::decompress_to_vec_zlib(blob.get(4..)?).ok()
            } else {
                Some(blob.to_vec())
            };
        }
    }
    None
}

pub fn load(ctx: &egui::Context) -> Option<TextureHandle> {
    let rcc = std::fs::read(RCC).ok()?;
    let jpg = rcc_file(&rcc, IMAGE)?;
    let img = image::load_from_memory_with_format(&jpg, image::ImageFormat::Jpeg)
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("controller_photo", color, egui::TextureOptions::LINEAR))
}

/// Hotspot centers in photo pixels. Back view (right half) is mirrored: the player's left is on the right.
pub const BACK: [(&str, [f32; 2]); 6] = [
    ("P1", [1673.0, 552.0]),
    ("P2", [1788.0, 612.0]),
    ("P3", [2262.0, 612.0]),
    ("P4", [2401.0, 552.0]),
    ("S2", [1520.0, 380.0]),
    ("S1", [2548.0, 380.0]),
];
pub const GKEYS: [(&str, [f32; 2]); 5] = [
    ("G1", [661.0, 726.0]),
    ("G2", [785.0, 726.0]),
    ("G3", [909.0, 726.0]),
    ("G4", [1033.0, 726.0]),
    ("G5", [1157.0, 726.0]),
];
/// Front buttons for the live monitor: (XUSB bit, center).
pub const FRONT: [(u16, [f32; 2]); 15] = [
    (0x0200, [1386.0, 120.0]),
    (0x1000, [1311.0, 431.0]),
    (0x2000, [1401.0, 343.0]),
    (0x4000, [1227.0, 343.0]),
    (0x8000, [1311.0, 256.0]),
    (0x0001, [497.0, 290.0]),
    (0x0002, [497.0, 400.0]),
    (0x0004, [442.0, 345.0]),
    (0x0008, [552.0, 345.0]),
    (0x0040, [699.0, 503.0]),
    (0x0080, [1102.0, 503.0]),
    (0x0020, [662.0, 246.0]),
    (0x0010, [1175.0, 246.0]),
    (0x0400, [929.0, 522.0]),
    (0x0100, [520.0, 120.0]),
];

#[derive(Clone, Copy)]
pub struct Look {
    pub pressed: bool,
    pub selected: bool,
    pub assigned: bool,
    /// Icon of the assigned action, drawn as a small medal on the marker.
    pub badge: Option<&'static str>,
}

/// Draws the photo at `width` and returns its screen rect and a mapper from photo pixels to screen.
pub fn draw(ui: &mut Ui, tex: &TextureHandle, width: f32) -> (Rect, impl Fn([f32; 2]) -> Pos2 + use<>) {
    let h = width * SIZE[1] / SIZE[0];
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let scale = width / SIZE[0];
    let origin = rect.min;
    (rect, move |p: [f32; 2]| origin + vec2(p[0], p[1]) * scale)
}

/// Clickable round marker with the button name. Returns true when clicked.
pub fn hotspot(ui: &mut Ui, center: Pos2, radius: f32, name: &str, look: Look, tooltip: &str) -> bool {
    let rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
    let resp = ui.interact(rect, ui.scope_id().with(("hotspot", name)), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    let (fill, stroke) = if look.pressed {
        (theme::ACCENT.gamma_multiply(0.85), Stroke::new(2.0, theme::ACCENT))
    } else if look.selected {
        (theme::ACCENT.gamma_multiply(0.25), Stroke::new(2.5, theme::ACCENT))
    } else if hovered {
        (Color32::from_white_alpha(30), Stroke::new(1.5, theme::TEXT))
    } else if look.assigned {
        (
            Color32::from_black_alpha(110),
            Stroke::new(1.5, theme::ACCENT.gamma_multiply(0.7)),
        )
    } else {
        (
            Color32::from_black_alpha(110),
            Stroke::new(1.0, Color32::from_white_alpha(90)),
        )
    };
    p.circle(center, radius, fill, stroke);
    let text_color = if look.pressed {
        theme::BG
    } else if look.assigned || look.selected || hovered {
        theme::TEXT
    } else {
        theme::TEXT.gamma_multiply(0.7)
    };
    p.text(
        center,
        Align2::CENTER_CENTER,
        name,
        FontId::new(radius * 0.8, egui::FontFamily::Name("bold".into())),
        text_color,
    );
    if let Some(icon) = look.badge {
        // Medal at the top right with the action icon.
        let c = center + vec2(radius * 0.78, -radius * 0.78);
        let br = (radius * 0.55).max(7.0);
        p.circle(c, br, theme::ACCENT, Stroke::new(1.5, theme::BG));
        p.text(c, Align2::CENTER_CENTER, icon, theme::icon_font(br * 1.1), theme::BG);
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let resp = if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    };
    resp.clicked()
}

/// Soft glow used by the monitor for pressed front buttons.
pub fn glow(ui: &Ui, center: Pos2, radius: f32, color: Color32) {
    let p = ui.painter();
    p.circle_filled(center, radius * 1.4, color.gamma_multiply(0.18));
    p.circle(center, radius, color.gamma_multiply(0.55), Stroke::new(2.0, color));
}
