// Deepbind icon artwork, shared by the application and build.rs. Plain Rust
// with no dependencies so it can be included from the build script.

/// Accent colour of the brand.
pub const BRAND: [u8; 3] = [224, 144, 122];
pub const BRAND_TOP: [u8; 3] = [46, 35, 34];
pub const BRAND_BOTTOM: [u8; 3] = [12, 15, 18];

/// Draws the tray icon in the current status colour with a contrasting glyph.
/// Returns straight-alpha RGBA rows, top to bottom.
pub fn draw_icon(size: u32, bg: [u8; 3]) -> Vec<u8> {
    let luma = 0.299 * bg[0] as f32 + 0.587 * bg[1] as f32 + 0.114 * bg[2] as f32;
    let fg = if luma > 150.0 {
        [10, 22, 38]
    } else {
        [255, 255, 255]
    };
    render_icon(size, bg, bg, fg)
}

/// Draws the brand icon with a salmon glyph on the dark app palette.
pub fn draw_brand_icon(size: u32) -> Vec<u8> {
    render_icon(size, BRAND_TOP, BRAND_BOTTOM, BRAND)
}

fn render_icon(size: u32, top: [u8; 3], bottom: [u8; 3], fg: [u8; 3]) -> Vec<u8> {
    const SS: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut covered, mut rgb) = (0u32, [0.0; 3]);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if !in_rounded_square(x, y) {
                        continue;
                    }
                    covered += 1;
                    let glyph = in_glyph(x, y);
                    let t = 0.25 * x + 0.75 * y;
                    for (i, channel) in rgb.iter_mut().enumerate() {
                        *channel += if glyph {
                            fg[i] as f32
                        } else {
                            top[i] as f32 * (1.0 - t) + bottom[i] as f32 * t
                        };
                    }
                }
            }
            if covered == 0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            out.extend(rgb.map(|channel| (channel / covered as f32).round() as u8));
            out.push((255.0 * covered as f32 / (SS * SS) as f32).round() as u8);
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

// An angular D with chamfered corners on the right, drawn using two nested
// outlines. The wide stroke survives scaling to a 16 px tray icon.
fn in_glyph(x: f32, y: f32) -> bool {
    let dy = (y - 0.5).abs();
    let outer = (0.25..=0.76).contains(&x) && dy <= 0.29 && x + dy <= 0.91;
    let inner = (0.391..=0.62).contains(&x) && dy < 0.15 && x + dy < 0.71;
    outer && !inner
}
