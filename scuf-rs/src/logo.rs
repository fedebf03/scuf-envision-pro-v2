// App logo: dark rounded badge with an accent "S", rasterized with 4x4 supersampling.
// Pure std so build.rs can `include!` it to generate the .exe icon.

const BADGE: [u8; 3] = [15, 17, 21];

fn s_path() -> Vec<(f32, f32)> {
    let mut pts = Vec::new();
    let r = 0.155;
    // Upper bowl: from the right tip, over the top, down the left, into the middle.
    for i in 0..=48 {
        let a = (-30.0 - 240.0 * i as f32 / 48.0).to_radians();
        pts.push((0.5 + r * a.cos(), 0.375 + r * a.sin()));
    }
    // Lower bowl: from the middle, down the right, under the bottom, to the left tip.
    for i in 0..=48 {
        let a = (-90.0 + 240.0 * i as f32 / 48.0).to_radians();
        pts.push((0.5 + r * a.cos(), 0.685 + r * a.sin()));
    }
    pts
}

fn dist_to_path(p: (f32, f32), path: &[(f32, f32)]) -> f32 {
    let mut best = f32::MAX;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (cx, cy) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
        best = best.min((cx * cx + cy * cy).sqrt());
    }
    best
}

fn in_rounded_square(x: f32, y: f32, margin: f32, radius: f32) -> bool {
    let (lo, hi) = (margin + radius, 1.0 - margin - radius);
    let cx = x.clamp(lo, hi);
    let cy = y.clamp(lo, hi);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

/// RGBA pixels of the logo at `size`x`size`, with `accent` as the S and border color.
pub fn logo_rgba(size: u32, accent: [u8; 3]) -> Vec<u8> {
    let path = s_path();
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    const SS: u32 = 4;
    for y in 0..size {
        for x in 0..size {
            let (mut cover, mut s_cover, mut border_cover) = (0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if !in_rounded_square(u, v, 0.02, 0.22) {
                        continue;
                    }
                    cover += 1.0;
                    if !in_rounded_square(u, v, 0.065, 0.18) {
                        border_cover += 1.0;
                    } else if dist_to_path((u, v), &path) < 0.068 {
                        s_cover += 1.0;
                    }
                }
            }
            let n = (SS * SS) as f32;
            let total = cover / n;
            if total == 0.0 {
                px.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let accent_share = (s_cover + border_cover * 0.55) / cover;
            let mix = |i: usize| (BADGE[i] as f32 * (1.0 - accent_share) + accent[i] as f32 * accent_share) as u8;
            px.extend_from_slice(&[mix(0), mix(1), mix(2), (total * 255.0) as u8]);
        }
    }
    px
}
