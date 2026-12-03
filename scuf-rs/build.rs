// Generates the multi-size .ico from src/logo.rs and embeds it with version info into the .exe.

use std::path::PathBuf;

include!("src/logo.rs");

const ACCENT: [u8; 3] = [34, 211, 238];

/// Minimal ICO writer with 32-bit BMP entries.
fn write_ico(path: &std::path::Path) {
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| {
            let rgba = logo_rgba(s, ACCENT);
            let mut bmp = Vec::new();
            let header = [40u32.to_le_bytes(), s.to_le_bytes(), (s * 2).to_le_bytes()].concat();
            bmp.extend_from_slice(&header);
            bmp.extend_from_slice(&1u16.to_le_bytes()); // planes
            bmp.extend_from_slice(&32u16.to_le_bytes()); // bpp
            bmp.extend_from_slice(&[0u8; 24]); // compression, size, resolution, colors
            for y in (0..s).rev() {
                for x in 0..s {
                    let i = ((y * s + x) * 4) as usize;
                    bmp.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
                }
            }
            let mask_row = s.div_ceil(32) * 4;
            bmp.extend(std::iter::repeat_n(0u8, (mask_row * s) as usize));
            bmp
        })
        .collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, img) in sizes.iter().zip(&images) {
        let dim = if *s >= 256 { 0 } else { *s as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(img.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in &images {
        ico.extend_from_slice(img);
    }
    std::fs::write(path, ico).expect("write ico");
}

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let ico = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.ico");
    write_ico(&ico);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico.to_str().unwrap());
        res.set("ProductName", "SCUF ENVISION PRO v2");
        res.set("FileDescription", "SCUF ENVISION PRO v2");
        res.set("OriginalFilename", "SCUF ENVISION PRO v2.exe");
        res.compile().expect("embed resources");
    }
}
