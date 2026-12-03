//! The options screen's size preview: the ring drawn to scale in 2D (face on, edge on, and the band's
//! cross-section), with its figures. Nothing is generated or rendered in 3D.

use super::options::{self, RingOptions};
use mod_api::DrawContext;
use std::f32::consts::TAU;

const WHITE: u32 = 0xFFFFFFFF;
const GREY: u32 = 0xFFA0A0A0;
const WALL: u32 = 0xFF6E6E78;
const HULL: u32 = 0xFF4A4A52;
const LAND: u32 = 0xFF5E9A3A;
const SEA: u32 = 0xFF3F76E4;
const WARN: u32 = 0xFFFF6060;
const CAUTION: u32 = 0xFFFFD040;
/// Fewer blocks than this along the ring per surface biome and the belt gets cramped.
const BLOCKS_PER_BIOME: i32 = 256;
/// Sea level above the world's bottom (Y 63 − Y −64).
const SEA_ABOVE_BOTTOM: f32 = 127.0;

/// `col` is `[x, width]`; draws between `top` and `bottom`.
pub fn draw(
    draw: &mut dyn DrawContext,
    col: [f32; 2],
    top: f32,
    bottom: f32,
    o: &RingOptions,
    biome_count: usize,
) {
    let [x, w] = col;
    let r = o.radius() as f32;
    let wall = o.wall_height as f32;
    let width = o.width as f32;
    let t = options::wall_thickness() as f32;

    // Face on: the ring's floor at radius r, the walls reaching in to r − wall height.
    let d = (w * 0.42).min((bottom - top) * 0.4).max(30.0);
    let cx = x + d / 2.0 + 4.0;
    let cy = top + d / 2.0 + 2.0;
    let outer = d / 2.0;
    let inner = outer * (1.0 - wall / r).max(0.0);
    let land = outer * (1.0 - SEA_ABOVE_BOTTOM / r).max(0.0);
    annulus(draw, cx, cy, outer + 1.0, outer, HULL);
    annulus(draw, cx, cy, outer, inner, WALL);
    annulus(draw, cx, cy, outer, land, LAND);
    caption(draw, &format!("{} around", o.circumference), cx, cy + outer + 3.0);

    // Edge on, to the same scale: as tall as the ring, as wide as the band.
    let ex = x + d + 18.0;
    let ew = (d * width / (2.0 * r)).max(1.0);
    draw.fill([ex, cy - outer, ew, d], WALL);
    draw.text("edge on,", [ex + ew + 4.0, cy - 9.0], GREY, false);
    draw.text(&format!("{} wide", o.width), [ex + ew + 4.0, cy + 1.0], GREY, false);

    // The band's cross-section: floor, walls, land up to the sea.
    let sy = cy + outer + 30.0;
    let avail_h = 46.0f32.min(bottom - sy - 50.0).max(20.0);
    let scale = (w - 8.0) / (width + 2.0 * t);
    let scale = scale.min(avail_h / wall);
    let sw = (width + 2.0 * t) * scale;
    let sx = x + (w - sw) / 2.0;
    let base = sy + wall * scale;
    let wt = (t * scale).max(1.0);
    draw.fill([sx, sy, wt, wall * scale], WALL);
    draw.fill([sx + sw - wt, sy, wt, wall * scale], WALL);
    let land_h = (SEA_ABOVE_BOTTOM * scale).min(wall * scale);
    draw.fill([sx + wt, base - land_h, sw - 2.0 * wt, land_h], LAND);
    draw.fill([sx + wt, base - land_h, sw - 2.0 * wt, 1.0], SEA);
    draw.fill([sx, base, sw, 1.0], HULL);
    draw.text(
        &format!("Across the band: {} wide, walls {} high", o.width, o.wall_height),
        [x, sy - 14.0],
        GREY,
        false,
    );

    // Figures.
    let mut y = base + 6.0;
    let mut line = |draw: &mut dyn DrawContext, text: &str, colour: u32| {
        draw.text(text, [x, y], colour, false);
        y += 10.0;
    };
    line(draw, &format!("Radius {:.0} · diameter {:.0} blocks", r, 2.0 * r), WHITE);
    line(draw, &format!("A walking lap takes {:.0} min", o.lap_minutes()), WHITE);
    let area = f64::from(o.circumference) * f64::from(o.width) / 1.0e6;
    line(draw, &format!("Band: {area:.1} million blocks of land"), WHITE);
    line(draw, &format!("Wall top block at Y {}", o.wall_top_y()), WHITE);
    if let Some(problem) = o.problem() {
        line(draw, &short(&problem), WARN);
    } else if biome_count > 0 && o.circumference / (biome_count as i32) < BLOCKS_PER_BIOME {
        line(draw, "Small for every biome: they will be cramped", CAUTION);
    }
}

fn caption(draw: &mut dyn DrawContext, text: &str, cx: f32, y: f32) {
    let tw = draw.text_width(text);
    draw.text(text, [(cx - tw / 2.0).round(), y], GREY, false);
}

fn short(text: &str) -> String {
    let mut s: String = text.chars().take(48).collect();
    if text.chars().count() > 48 {
        s.push('…');
    }
    s
}

/// A ring between radii `ro` and `ri`, of quads.
fn annulus(draw: &mut dyn DrawContext, cx: f32, cy: f32, ro: f32, ri: f32, argb: u32) {
    const N: usize = 96;
    for i in 0..N {
        let a0 = i as f32 / N as f32 * TAU;
        let a1 = (i + 1) as f32 / N as f32 * TAU;
        let p = |a: f32, r: f32| [cx + a.cos() * r, cy + a.sin() * r];
        draw.quad([p(a0, ro), p(a1, ro), p(a1, ri), p(a0, ri)], argb);
    }
}
