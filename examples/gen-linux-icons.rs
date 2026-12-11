//! Renders the app icon into the sizes the Linux icon theme expects, and into
//! `packaging/windows/sharpener.ico`, which `build.rs` embeds in the Windows executable.
//!
//! The brand icon in `site/scripts/brand/icon.svg` is the source, the same one the macOS
//! release script turns into an `.icns` file. Run this after changing it:
//!
//! ```sh
//! cargo run --example gen-linux-icons
//! ```

use resvg::{tiny_skia, usvg};

/// Sizes the freedesktop icon theme spec lists for apps.
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("site/scripts/brand/icon.svg");
    let svg = std::fs::read_to_string(&source).expect("read the brand icon");
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("parse the brand icon");

    // Each size as PNG bytes, for the .ico file.
    let mut pngs = Vec::new();
    for size in SIZES {
        let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("pixmap");
        let scale = size as f32 / tree.size().width();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let image = image::RgbaImage::from_raw(size, size, pixmap.data().to_vec()).expect("pixels");
        let dir = root.join(format!("packaging/linux/icons/hicolor/{size}x{size}/apps"));
        std::fs::create_dir_all(&dir).expect("create the icon folder");
        image
            .save(dir.join("sharpener.png"))
            .expect("write the icon");
        println!("wrote {}", dir.join("sharpener.png").display());
        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode the icon");
        pngs.push((size, png));
    }

    let dir = root.join("packaging/windows");
    std::fs::create_dir_all(&dir).expect("create the icon folder");
    std::fs::write(dir.join("sharpener.ico"), ico(&pngs)).expect("write the .ico");
    println!("wrote {}", dir.join("sharpener.ico").display());

    // The scalable copy is the source itself, so the theme can scale it to any size.
    let dir = root.join("packaging/linux/icons/hicolor/scalable/apps");
    std::fs::create_dir_all(&dir).expect("create the icon folder");
    std::fs::copy(&source, dir.join("sharpener.svg")).expect("copy the scalable icon");
    println!("wrote {}", dir.join("sharpener.svg").display());
}

/// An .ico file holding each size as a PNG, which Windows Vista and later read. The header and
/// directory layout is the one in Microsoft's "Icons" documentation (ICONDIR, ICONDIRENTRY).
fn ico(pngs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(pngs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (size, png) in pngs {
        // A width or height of 0 means 256.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]); // width, height, palette size, reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // color planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in pngs {
        out.extend_from_slice(png);
    }
    out
}
