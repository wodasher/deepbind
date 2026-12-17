// Deepbind icon artwork, shared by the application (window and
// notification-area icons) and by build.rs (the .exe icon). Plain Rust with
// no dependencies so it can be `include!`d from the build script.

/// Accent colour of the brand (DL-style salmon).
pub const BRAND: [u8; 3] = [224, 144, 122];

/// Draws the icon: a rounded square in `bg` with a "D" (near-black on light
/// backgrounds, white on dark ones). Returns straight-alpha RGBA rows, top to
/// bottom.
pub fn draw_icon(size: u32, bg: [u8; 3]) -> Vec<u8> {
    const SS: u32 = 4; // supersampling per axis
    let luma = 0.299 * bg[0] as f32 + 0.587 * bg[1] as f32 + 0.114 * bg[2] as f32;
    let fg: [u8; 3] = if luma > 150.0 {
        [16, 19, 23]
    } else {
        [255, 255, 255]
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut cover_bg, mut cover_fg) = (0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if in_rounded_square(x, y) {
                        cover_bg += 1;
                        if in_glyph(x, y) {
                            cover_fg += 1;
                        }
                    }
                }
            }
            let total = (SS * SS) as f32;
            let a_bg = cover_bg as f32 / total;
            let a_fg = cover_fg as f32 / total;
            if a_bg <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            // Foreground over background, both inside the square.
            let t = a_fg / a_bg;
            let mix = |c: u8, f: u8| (c as f32 * (1.0 - t) + f as f32 * t).round() as u8;
            out.extend_from_slice(&[
                mix(bg[0], fg[0]),
                mix(bg[1], fg[1]),
                mix(bg[2], fg[2]),
                (a_bg * 255.0).round() as u8,
            ]);
        }
    }
    out
}

fn in_rounded_square(x: f32, y: f32) -> bool {
    let r = 0.22;
    let (cx, cy) = ((x - 0.5).abs(), (y - 0.5).abs());
    let (qx, qy) = (cx - (0.5 - r), cy - (0.5 - r));
    if qx <= 0.0 || qy <= 0.0 {
        return cx <= 0.5 && cy <= 0.5;
    }
    qx * qx + qy * qy <= r * r
}

fn in_glyph(x: f32, y: f32) -> bool {
    // Stem of the "D".
    let stem = (0.28..=0.41).contains(&x) && (0.22..=0.78).contains(&y);
    // Bowl: half ring to the right of the stem.
    let (dx, dy) = (x - 0.41, y - 0.5);
    let d2 = dx * dx + dy * dy;
    let bowl = dx >= 0.0 && (0.15 * 0.15..=0.28 * 0.28).contains(&d2);
    stem || bowl
}

/// Top and bottom colours of the application icon's gradient.
pub const BRAND_TOP: [u8; 3] = [246, 190, 168];
pub const BRAND_BOTTOM: [u8; 3] = [196, 86, 106];

/// Draws the application icon: a rounded square with a peach-to-rose
/// gradient, a glossy highlight on the upper half and a white "DB" monogram.
/// Returns straight-alpha RGBA rows, top to bottom.
pub fn draw_brand_icon(size: u32) -> Vec<u8> {
    const SS: u32 = 4; // supersampling per axis
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut n, mut acc) = (0u32, [0f32; 3]);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if !in_rounded_square(x, y) {
                        continue;
                    }
                    n += 1;
                    // Diagonal gradient, lighter at the top left.
                    let t = ((y * 0.8 + x * 0.2) * 1.05).clamp(0.0, 1.0);
                    let mut c = [0f32; 3];
                    for (i, ci) in c.iter_mut().enumerate() {
                        *ci = BRAND_TOP[i] as f32 * (1.0 - t) + BRAND_BOTTOM[i] as f32 * t;
                    }
                    // Glossy sheen: a wide ellipse over the upper half.
                    let (ex, ey) = ((x - 0.5) / 0.75, (y + 0.08) / 0.55);
                    let e = ex * ex + ey * ey;
                    if e <= 1.0 {
                        let k = 0.24 * (1.0 - e).sqrt() * (1.0 - y / 0.55).clamp(0.0, 1.0);
                        for ci in c.iter_mut() {
                            *ci += (255.0 - *ci) * k;
                        }
                    }
                    // Soft shadow under the letters, then the white letters.
                    if in_monogram(x - 0.012, y - 0.022) && !in_monogram(x, y) {
                        for ci in c.iter_mut() {
                            *ci *= 0.82;
                        }
                    }
                    if in_monogram(x, y) {
                        c = [255.0, 255.0, 255.0];
                    }
                    for i in 0..3 {
                        acc[i] += c[i];
                    }
                }
            }
            if n == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let a = n as f32 / (SS * SS) as f32;
            out.extend_from_slice(&[
                (acc[0] / n as f32).round() as u8,
                (acc[1] / n as f32).round() as u8,
                (acc[2] / n as f32).round() as u8,
                (a * 255.0).round() as u8,
            ]);
        }
    }
    out
}

/// "DB" monogram in a unit square.
fn in_monogram(x: f32, y: f32) -> bool {
    const TOP: f32 = 0.27;
    const BOT: f32 = 0.73;
    const S: f32 = 0.082; // stroke width
    let ring = |x: f32, y: f32, cx: f32, cy: f32, r: f32| {
        let (dx, dy) = (x - cx, y - cy);
        let d2 = dx * dx + dy * dy;
        dx >= 0.0 && d2 <= r * r && d2 >= (r - S) * (r - S)
    };
    let bar = |x: f32, y: f32, x0: f32, x1: f32, y0: f32, y1: f32| {
        (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
    };
    // D: stem, top and bottom bars, right half-ring.
    let (d0, dr) = (0.17, (BOT - TOP) / 2.0);
    let dcx = 0.47 - dr;
    let d = bar(x, y, d0, d0 + S, TOP, BOT)
        || bar(x, y, d0, dcx, TOP, TOP + S)
        || bar(x, y, d0, dcx, BOT - S, BOT)
        || ring(x, y, dcx, 0.5, dr);
    // B: stem and two stacked bowls sharing the middle bar.
    let b0 = 0.535;
    let mid = 0.5 + S * 0.08;
    let r1 = (mid + S / 2.0 - TOP) / 2.0;
    let r2 = (BOT - (mid - S / 2.0)) / 2.0;
    let (c1, c2) = (0.80 - r1 - 0.025, 0.83 - r2);
    let b = bar(x, y, b0, b0 + S, TOP, BOT)
        || bar(x, y, b0, c1, TOP, TOP + S)
        || bar(x, y, b0, c2.max(c1), mid - S / 2.0, mid + S / 2.0)
        || bar(x, y, b0, c2, BOT - S, BOT)
        || ring(x, y, c1, TOP + r1, r1)
        || ring(x, y, c2, BOT - r2, r2);
    d || b
}
