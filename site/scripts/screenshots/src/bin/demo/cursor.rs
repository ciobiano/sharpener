//! The pointer drawn over each frame. Headless frames have no system cursor, so these stand in
//! for the macOS arrow, crosshair and I-beam the app sets per tool.

use egui::Pos2;
use image::RgbaImage;
use resvg::{tiny_skia, usvg};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cursor {
    Arrow,
    Cross,
    Text,
}

/// An SVG in a 32 x 32 point box and the point in it that is the pointer's hot spot.
const ARROW: (&str, [f32; 2]) = (
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
<path d="M9 5.5 V25 L13.6 20.6 L16.9 27.6 L20 26.2 L16.8 19.3 L23 19.3 Z" fill="#000" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/>
</svg>"##,
    [9.0, 5.5],
);
const CROSS: (&str, [f32; 2]) = (
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
<path d="M16 6 V26 M6 16 H26" stroke="#fff" stroke-width="3.4" stroke-linecap="round"/>
<path d="M16 6 V26 M6 16 H26" stroke="#000" stroke-width="1.4" stroke-linecap="round"/>
</svg>"##,
    [16.0, 16.0],
);
const TEXT: (&str, [f32; 2]) = (
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">
<path d="M12.5 7 H14.5 Q16 7 16 8.5 V23.5 Q16 25 14.5 25 H12.5 M19.5 7 H17.5 Q16 7 16 8.5 M19.5 25 H17.5 Q16 25 16 23.5" fill="none" stroke="#fff" stroke-width="3.4" stroke-linecap="round"/>
<path d="M12.5 7 H14.5 Q16 7 16 8.5 V23.5 Q16 25 14.5 25 H12.5 M19.5 7 H17.5 Q16 7 16 8.5 M19.5 25 H17.5 Q16 25 16 23.5" fill="none" stroke="#000" stroke-width="1.4" stroke-linecap="round"/>
</svg>"##,
    [16.0, 16.0],
);

struct Sprite {
    img: RgbaImage,
    hot: [f32; 2],
}

pub struct Sprites {
    ppp: f32,
    arrow: [Sprite; 2],
    cross: [Sprite; 2],
    text: [Sprite; 2],
}

fn raster((svg, hot): (&str, [f32; 2]), ppp: f32, scale: f32) -> Sprite {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("cursor svg");
    let k = ppp * scale;
    let px = (32.0 * k).ceil() as u32;
    let mut pm = tiny_skia::Pixmap::new(px, px).unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut pm.as_mut(),
    );
    // tiny-skia stores premultiplied alpha; blend() below expects straight alpha.
    let mut img = RgbaImage::new(px, px);
    for (d, s) in img.pixels_mut().zip(pm.pixels()) {
        let c = s.demultiply();
        *d = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Sprite {
        img,
        hot: [hot[0] * k, hot[1] * k],
    }
}

impl Sprites {
    pub fn new(ppp: f32) -> Sprites {
        // The pressed sprite is a touch smaller, the way a click reads on screen recordings.
        let both = |s| [raster(s, ppp, 1.0), raster(s, ppp, 0.86)];
        Sprites {
            ppp,
            arrow: both(ARROW),
            cross: both(CROSS),
            text: both(TEXT),
        }
    }

    pub fn draw(&self, frame: &mut RgbaImage, kind: Cursor, at: Pos2, pressed: bool) {
        let set = match kind {
            Cursor::Arrow => &self.arrow,
            Cursor::Cross => &self.cross,
            Cursor::Text => &self.text,
        };
        let s = &set[usize::from(pressed)];
        let x0 = (at.x * self.ppp - s.hot[0]).round() as i64;
        let y0 = (at.y * self.ppp - s.hot[1]).round() as i64;
        for (x, y, p) in s.img.enumerate_pixels() {
            let a = u32::from(p[3]);
            if a == 0 {
                continue;
            }
            let (fx, fy) = (x0 + i64::from(x), y0 + i64::from(y));
            if fx < 0 || fy < 0 || fx >= i64::from(frame.width()) || fy >= i64::from(frame.height())
            {
                continue;
            }
            let d = frame.get_pixel_mut(fx as u32, fy as u32);
            for c in 0..3 {
                d[c] = ((u32::from(p[c]) * a + u32::from(d[c]) * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The window's traffic lights. The app leaves room for them in its title bar and macOS draws
/// them, so a headless frame has none.
pub fn traffic_lights(frame: &mut RgbaImage, ppp: f32) {
    let colors: [[u8; 3]; 3] = [[0xff, 0x5f, 0x57], [0xfe, 0xbc, 0x2e], [0x28, 0xc8, 0x40]];
    let r = 6.0 * ppp;
    for (i, c) in colors.iter().enumerate() {
        let (cx, cy) = ((20.0 + 20.0 * i as f32) * ppp, 19.0 * ppp);
        let (x0, x1) = ((cx - r - 1.0) as u32, (cx + r + 1.0) as u32);
        let (y0, y1) = ((cy - r - 1.0) as u32, (cy + r + 1.0) as u32);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let a = (r + 0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    let p = frame.get_pixel_mut(x, y);
                    for k in 0..3 {
                        p[k] = (f32::from(c[k]) * a + f32::from(p[k]) * (1.0 - a)) as u8;
                    }
                }
            }
        }
    }
}

/// Draw `src` onto `dst` with its top-left at `at` (pixels), at `opacity`.
pub fn blend(dst: &mut RgbaImage, src: &RgbaImage, at: Pos2, opacity: f32) {
    let (ox, oy) = (at.x.round() as i64, at.y.round() as i64);
    for (x, y, p) in src.enumerate_pixels() {
        let (fx, fy) = (ox + i64::from(x), oy + i64::from(y));
        if fx < 0 || fy < 0 || fx >= i64::from(dst.width()) || fy >= i64::from(dst.height()) {
            continue;
        }
        let a = f32::from(p[3]) / 255.0 * opacity;
        let d = dst.get_pixel_mut(fx as u32, fy as u32);
        for c in 0..3 {
            d[c] = (f32::from(p[c]) * a + f32::from(d[c]) * (1.0 - a)) as u8;
        }
    }
}
