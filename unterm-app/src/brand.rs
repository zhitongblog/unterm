//! The Unterm mark (Logo 9 — Twin Glass Panes × SoloMD Warm Orange),
//! rasterized cleanly from geometric primitives for Windows/Linux titlebars.

use unterm_engine::next_core::font_raster::RasterizedGlyph;

// Geometry in a 64x64 box matching `assets/icon/unterm-icon.svg`:
// two overlapping rounded glass panes (`chevron` channel) + warm orange cursor
// bar (`dot` channel).
const CONTENT_LEFT: f32 = 8.0;
const CONTENT_TOP: f32 = 10.0;
const CONTENT_RIGHT: f32 = 56.0;
const CONTENT_BOTTOM: f32 = 54.0;
const CONTENT_WIDTH: f32 = CONTENT_RIGHT - CONTENT_LEFT;
const CONTENT_HEIGHT: f32 = CONTENT_BOTTOM - CONTENT_TOP;

/// Width over height of the drawn mark, for a box that keeps its shape.
pub const ASPECT: f32 = CONTENT_WIDTH / CONTENT_HEIGHT;

/// SoloMD Warm Ember Orange — signature accent shared across the product family.
pub const DOT_COLOR: [f32; 4] = [
    0xFF as f32 / 255.0,
    0x9F as f32 / 255.0,
    0x40 as f32 / 255.0,
    1.0,
];

/// The mark's two parts, rasterized into one shared box so they overlay.
pub struct Mark {
    pub chevron: RasterizedGlyph,
    pub dot: RasterizedGlyph,
}

/// Signed distance to an axis-aligned rounded rectangle (negative inside).
fn rounded_rect_sdf(p: (f32, f32), cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (p.0 - cx).abs() - (hw - r);
    let qy = (p.1 - cy).abs() - (hh - r);
    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    out + inside - r
}

fn glyph(width: usize, height: usize, coverage: Vec<u8>) -> RasterizedGlyph {
    RasterizedGlyph {
        coverage,
        width,
        height,
        bearing_x: 0,
        bearing_y: height as i32,
        advance_x: width as i32,
    }
}

/// Rasterize Twin Glass Panes into two anti-aliased coverage bitmaps.
pub fn rasterize(width: usize, height: usize) -> Mark {
    let mut chevron = vec![0u8; width * height];
    let mut dot = vec![0u8; width * height];

    let scale = (height as f32 / CONTENT_HEIGHT).max(f32::EPSILON);
    let stroke_half = 2.0;
    for y in 0..height {
        for x in 0..width {
            let u = CONTENT_LEFT + (x as f32 + 0.5) / scale;
            let v = CONTENT_TOP + (y as f32 + 0.5) / scale;
            let p = (u, v);
            let at = y * width + x;

            // Back glass pane outline (upper-right)
            let d_back = rounded_rect_sdf(p, 38.0, 24.5, 14.5, 12.5, 5.0);
            // Front glass pane outline (lower-left)
            let d_front = rounded_rect_sdf(p, 26.5, 37.5, 16.0, 13.5, 5.5);

            // Mask out back pane where front pane covers it
            let back_ring = if d_front < -stroke_half {
                0.0
            } else {
                ((stroke_half - d_back.abs()) * scale + 0.5).clamp(0.0, 1.0) * 0.65
            };
            let front_ring = ((stroke_half - d_front.abs()) * scale + 0.5).clamp(0.0, 1.0);
            chevron[at] = (front_ring.max(back_ring) * 255.0) as u8;

            // SoloMD warm orange cursor bar in lower-left of front pane
            let d_bar = rounded_rect_sdf(p, 23.0, 42.5, 6.8, 2.2, 2.2);
            let bar_alpha = (-d_bar * scale + 0.5).clamp(0.0, 1.0);
            dot[at] = (bar_alpha * 255.0) as u8;
        }
    }
    Mark {
        chevron: glyph(width, height, chevron),
        dot: glyph(width, height, dot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(glyph: &RasterizedGlyph) -> usize {
        glyph.coverage.iter().filter(|&&c| c > 0).count()
    }

    #[test]
    fn the_mark_is_drawn_and_anti_aliased() {
        let mark = rasterize(37, 40);
        for (name, part) in [("chevron", &mark.chevron), ("dot", &mark.dot)] {
            assert!(ink(part) > 10, "{name} has no ink");
            let partial = part.coverage.iter().filter(|&&c| c > 0 && c < 255).count();
            assert!(partial > 10, "{name}'s edges are not anti-aliased");
        }
    }

    /// The parts sit where the icon puts them: the chevron on the left,
    /// the dot at the upper right — exactly the icon's arrangement.
    #[test]
    fn the_parts_keep_the_icons_arrangement() {
        let mark = rasterize(37, 40);
        let centroid = |part: &RasterizedGlyph| {
            let (mut sx, mut sy, mut n) = (0.0f32, 0.0f32, 0.0f32);
            for y in 0..part.height {
                for x in 0..part.width {
                    let c = part.coverage[y * part.width + x] as f32;
                    sx += x as f32 * c;
                    sy += y as f32 * c;
                    n += c;
                }
            }
            (sx / n / part.width as f32, sy / n / part.height as f32)
        };
        let panes = centroid(&mark.chevron);
        assert!(
            (0.35..=0.65).contains(&panes.0) && (0.35..=0.65).contains(&panes.1),
            "the twin glass panes should sit centered: {panes:?}"
        );
        let bar = centroid(&mark.dot);
        assert!(
            bar.0 < 0.50 && bar.1 > 0.60,
            "the warm orange cursor bar should sit in the lower-left of the front pane: {bar:?}"
        );
    }

    /// Empty at the far corners: ink that bleeds to the box's edge smears
    /// into the atlas's neighbouring glyph.
    #[test]
    fn the_mark_keeps_out_of_its_own_corners() {
        let mark = rasterize(37, 44);
        for part in [&mark.chevron, &mark.dot] {
            for (x, y) in [(0, 43), (36, 43)] {
                assert_eq!(part.coverage[y * 37 + x], 0, "ink in the corner {x},{y}");
            }
        }
    }

    /// Size follows the box it is asked for.
    #[test]
    fn the_mark_scales_with_its_box() {
        let small = rasterize(18, 20);
        let large = rasterize(37, 40);
        assert!(ink(&large.chevron) > ink(&small.chevron) * 2);
    }
}
