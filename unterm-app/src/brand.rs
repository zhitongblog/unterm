//! The Unterm mark (Plan B — High-Contrast Twin Panes × Warm Ember),
//! rasterized cleanly from geometric primitives for Windows/Linux titlebars
//! and the sidebar brand header.

use unterm_engine::next_core::font_raster::RasterizedGlyph;

// Geometry in a 64x64 box matching `assets/icon/unterm-icon.svg`:
// solid warm-ember back pane + `_` cursor bar (`dot` channel) paired with a
// crisp foreground front pane frame + bold `>` prompt (`chevron` channel).
const CONTENT_LEFT: f32 = 8.0;
const CONTENT_TOP: f32 = 9.0;
const CONTENT_RIGHT: f32 = 56.0;
const CONTENT_BOTTOM: f32 = 55.0;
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

/// Signed distance to a line segment `a -> b`.
fn segment_sdf(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let pax = p.0 - a.0;
    let pay = p.1 - a.1;
    let bax = b.0 - a.0;
    let bay = b.1 - a.1;
    let denom = bax * bax + bay * bay;
    let h = if denom > 0.0 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (pax - bax * h).hypot(pay - bay * h)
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

/// Rasterize High-Contrast Twin Panes into two anti-aliased coverage bitmaps:
/// - `chevron`: foreground front pane frame + bold `>` chevron
/// - `dot`: warm-ember solid back pane (masked around the front pane) + `_` bar
pub fn rasterize(width: usize, height: usize) -> Mark {
    let mut chevron = vec![0u8; width * height];
    let mut dot = vec![0u8; width * height];

    let scale = (height as f32 / CONTENT_HEIGHT).max(f32::EPSILON);
    let stroke_half = 2.15;
    for y in 0..height {
        for x in 0..width {
            let u = CONTENT_LEFT + (x as f32 + 0.5) / scale;
            let v = CONTENT_TOP + (y as f32 + 0.5) / scale;
            let p = (u, v);
            let at = y * width + x;

            // Back pane (upper-right, solid warm ember, cleanly cut around front pane)
            let d_back = rounded_rect_sdf(p, 38.5, 24.0, 14.5, 13.0, 6.0);
            // Front pane (lower-left, crisp outline + bold `>` prompt)
            let d_front = rounded_rect_sdf(p, 26.5, 38.5, 16.0, 13.8, 6.2);
            let d_cut = rounded_rect_sdf(p, 26.5, 38.5, 18.2, 16.0, 7.8);

            let front_ring = ((stroke_half - d_front.abs()) * scale + 0.5).clamp(0.0, 1.0);
            let d_c1 = segment_sdf(p, (17.5, 33.2), (23.8, 38.2)) - 2.35;
            let d_c2 = segment_sdf(p, (23.8, 38.2), (17.5, 43.2)) - 2.35;
            let chev_alpha = (-d_c1.min(d_c2) * scale + 0.5).clamp(0.0, 1.0);
            chevron[at] = (front_ring.max(chev_alpha) * 255.0) as u8;

            // Solid back pane outside the front pane's cutout margin
            let back_fill = ((-d_back).min(d_cut) * scale + 0.5).clamp(0.0, 1.0);
            // Warm ember `_` cursor bar inside the front pane
            let d_bar = rounded_rect_sdf(p, 32.0, 42.6, 5.4, 2.2, 2.2);
            let bar_alpha = (-d_bar * scale + 0.5).clamp(0.0, 1.0);
            dot[at] = (back_fill.max(bar_alpha) * 255.0) as u8;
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

    /// The parts sit where the icon puts them: the front terminal pane at the
    /// lower-left and the warm-ember back pane at the upper-right.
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
        let front = centroid(&mark.chevron);
        assert!(
            front.0 < 0.50 && front.1 > 0.52,
            "the front terminal pane should sit at the lower-left: {front:?}"
        );
        let ember = centroid(&mark.dot);
        assert!(
            ember.0 > 0.55 && ember.1 < 0.52,
            "the warm ember back pane + cursor should sit upper-right of the front pane: {ember:?}"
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
