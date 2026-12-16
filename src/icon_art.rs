// Deepbind icon artwork, shared by the application (window and
// notification-area icons) and by build.rs (the .exe icon). Plain Rust with
// no dependencies so it can be `include!`d from the build script.

/// Background of the application icon (teal).
pub const BRAND: [u8; 3] = [15, 118, 110];

/// Draws the icon: a rounded square in `bg` with a white "D". Returns
/// straight-alpha RGBA rows, top to bottom.
pub fn draw_icon(size: u32, bg: [u8; 3]) -> Vec<u8> {
    const SS: u32 = 4; // supersampling per axis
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
            let mix = |c: u8| (c as f32 * (1.0 - t) + 255.0 * t).round() as u8;
            out.extend_from_slice(&[
                mix(bg[0]),
                mix(bg[1]),
                mix(bg[2]),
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
