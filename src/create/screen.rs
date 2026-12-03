//! The Ringworld options screen: Create New World → World Type: Ringworld → Customize. Drawn over
//! Horizon's preset editor (`world_preset_editor`, which supplies Done and Cancel in the bottom 33 GUI
//! pixels). Every change is written straight into the editor's working dimension stems, so Done keeps
//! it and Cancel throws it away.

use super::options::{
    self, CIRCUMFERENCE_RANGE, DEFAULT_CIRCUMFERENCE, DEFAULT_WALL_HEIGHT, DEFAULT_WIDTH, RingOptions,
    Size, WALL_HEIGHT_RANGE, WIDTH_RANGE,
};
use mod_api::{ClientHost, DrawContext, Flow, Tag, Text};
use std::sync::Mutex;

const EDITOR_ID: &str = "world_preset_editor";
const ROW: f32 = 20.0;
const GAP: f32 = 4.0;
const WHITE: u32 = 0xFFFFFFFF;
const GREY: u32 = 0xFFA0A0A0;
const WARN: u32 = 0xFFFF6060;
const MARK: u32 = 0xFFFFD040;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slider {
    Circumference,
    Width,
    WallHeight,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Size(Size),
    Slider(Slider),
    Spawn,
    River,
    Reset,
}

struct Editor {
    opts: RingOptions,
    drag: Option<Slider>,
    /// The spawn biome list is open, scrolled this many rows.
    dropdown: Option<usize>,
}

static EDITOR: Mutex<Option<Editor>> = Mutex::new(None);
/// The Overworld's biomes, from the game's registry (`ring-default-preset` hands them over).
static BIOMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Biomes that are not the Overworld's.
const NOT_OVERWORLD: [&str; 11] = [
    "minecraft:nether_wastes",
    "minecraft:soul_sand_valley",
    "minecraft:crimson_forest",
    "minecraft:warped_forest",
    "minecraft:basalt_deltas",
    "minecraft:the_end",
    "minecraft:end_highlands",
    "minecraft:end_midlands",
    "minecraft:small_end_islands",
    "minecraft:end_barrens",
    "minecraft:the_void",
];

/// The game's biome names, once (from the title screen's per-frame mixin).
pub fn set_biomes(names: impl IntoIterator<Item = String>) {
    let mut biomes = BIOMES.lock().unwrap();
    if !biomes.is_empty() {
        return;
    }
    let mut list: Vec<String> =
        names.into_iter().filter(|n| !NOT_OVERWORLD.contains(&n.as_str())).collect();
    list.sort_by_key(|n| options::pretty(n));
    *biomes = list;
}

pub fn biomes_known() -> bool {
    !BIOMES.lock().unwrap().is_empty()
}

fn biomes() -> Vec<String> {
    BIOMES.lock().unwrap().clone()
}

fn open(host: &dyn ClientHost) -> bool {
    host.preset_editor().is_some_and(|e| e.screen == options::SCREEN)
}

fn with<R>(host: &dyn ClientHost, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
    if !open(host) {
        return None;
    }
    let mut guard = EDITOR.lock().unwrap();
    let editor = guard.get_or_insert_with(|| Editor {
        opts: read(host).unwrap_or_default(),
        drag: None,
        dropdown: None,
    });
    Some(f(editor))
}

/// The options kept in the editor's working stems.
fn read(host: &dyn ClientHost) -> Option<RingOptions> {
    let dims = host.preset_editor_dimensions()?;
    let Some(Tag::Compound(overworld)) = dims.get(&"minecraft:overworld".into()) else {
        return None;
    };
    match overworld.get(&crate::preset::OPTIONS_KEY.into()) {
        Some(Tag::String(text)) => Some(RingOptions::decode(&text.to_string_lossy())),
        _ => None,
    }
}

fn write(host: &dyn ClientHost, opts: &RingOptions) {
    let Some(mut dims) = host.preset_editor_dimensions() else {
        return;
    };
    if let Some(Tag::Compound(overworld)) = dims.get_mut(&"minecraft:overworld".into()) {
        overworld.insert(
            crate::preset::OPTIONS_KEY.into(),
            Tag::String(opts.encode().as_str().into()),
        );
    }
    host.set_preset_editor_dimensions(dims);
}

struct Layout {
    w: f32,
    h: f32,
    left: [f32; 2],
    right: [f32; 2],
    top: f32,
}

impl Layout {
    fn new(rect: [f32; 4]) -> Self {
        let (w, h) = (rect[2], rect[3]);
        let col = ((w - 30.0) / 2.0).min(210.0);
        let mid = w / 2.0;
        Self {
            w,
            h,
            left: [mid - 5.0 - col, col],
            right: [mid + 5.0, col],
            top: 30.0,
        }
    }

    fn row(&self, i: usize) -> [f32; 4] {
        [self.left[0], self.top + i as f32 * (ROW + GAP), self.left[1], ROW]
    }

    fn size_button(&self, k: usize) -> [f32; 4] {
        let r = self.row(0);
        let bw = (r[2] + 2.0) / 4.0;
        [r[0] + k as f32 * bw, r[1], bw - 2.0, ROW]
    }

    fn slider(&self, s: Slider) -> [f32; 4] {
        self.row(match s {
            Slider::Circumference => 1,
            Slider::Width => 2,
            Slider::WallHeight => 3,
        })
    }

    fn hits(&self) -> Vec<([f32; 4], Hit)> {
        let mut v: Vec<([f32; 4], Hit)> =
            Size::ALL.iter().enumerate().map(|(k, s)| (self.size_button(k), Hit::Size(*s))).collect();
        for s in [Slider::Circumference, Slider::Width, Slider::WallHeight] {
            v.push((self.slider(s), Hit::Slider(s)));
        }
        v.push((self.row(4), Hit::Spawn));
        v.push((self.row(5), Hit::River));
        v.push((self.row(6), Hit::Reset));
        v
    }

    /// The spawn biome list, under its button, down to the Done/Cancel band.
    fn dropdown(&self, rows: usize) -> ([f32; 4], usize) {
        let b = self.row(4);
        let top = b[1] + ROW;
        let visible = (((self.h - 36.0 - top) / 11.0).floor() as usize).clamp(3, rows.max(3));
        ([b[0], top, b[2], visible as f32 * 11.0 + 2.0], visible)
    }
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

fn range_of(s: Slider) -> (i32, i32, i32) {
    match s {
        Slider::Circumference => CIRCUMFERENCE_RANGE,
        Slider::Width => WIDTH_RANGE,
        Slider::WallHeight => WALL_HEIGHT_RANGE,
    }
}

fn value_of(o: &RingOptions, s: Slider) -> i32 {
    match s {
        Slider::Circumference => o.circumference,
        Slider::Width => o.width,
        Slider::WallHeight => o.wall_height,
    }
}

fn default_of(s: Slider) -> i32 {
    match s {
        Slider::Circumference => DEFAULT_CIRCUMFERENCE,
        Slider::Width => DEFAULT_WIDTH,
        Slider::WallHeight => DEFAULT_WALL_HEIGHT,
    }
}

fn slider_enabled(o: &RingOptions, s: Slider) -> bool {
    s == Slider::WallHeight || o.size == Size::Custom
}

/// Where along a slider's track a value sits, 0..1 (the circumference on a log scale, so small rings
/// get room).
fn fraction(s: Slider, v: i32) -> f32 {
    let (lo, hi, _) = range_of(s);
    match s {
        Slider::Circumference => {
            ((v as f32).ln() - (lo as f32).ln()) / ((hi as f32).ln() - (lo as f32).ln())
        }
        _ => (v - lo) as f32 / (hi - lo) as f32,
    }
}

fn value_at(s: Slider, f: f32) -> i32 {
    let (lo, hi, _) = range_of(s);
    let f = f.clamp(0.0, 1.0);
    match s {
        Slider::Circumference => {
            ((lo as f32).ln() + f * ((hi as f32).ln() - (lo as f32).ln())).exp().round() as i32
        }
        _ => (lo as f32 + f * (hi - lo) as f32).round() as i32,
    }
}

fn set_slider(o: &mut RingOptions, s: Slider, rect: [f32; 4], x: f32) {
    let f = (x - rect[0] - 4.0) / (rect[2] - 8.0);
    let v = value_at(s, f);
    match s {
        Slider::Circumference => o.set_circumference(v),
        Slider::Width => o.set_width(v),
        Slider::WallHeight => o.set_wall_height(v),
    }
}

fn slider_label(o: &RingOptions, s: Slider) -> String {
    match s {
        Slider::Circumference => format!("Circumference: {} blocks", o.circumference),
        Slider::Width => format!("Width: {} blocks", o.width),
        Slider::WallHeight => {
            format!("Wall height: {} (top at Y {})", o.wall_height, o.wall_top_y())
        }
    }
}

fn tooltip(o: &RingOptions, hit: Hit) -> Vec<String> {
    match hit {
        Hit::Size(s) => {
            let mut lines = vec![match s.dims() {
                Some((c, w)) => format!("Ring size {}: {c} around × {w} wide", s.label()),
                None => "Ring size Custom: set the circumference and width below".to_owned(),
            }];
            lines.push("Default: Default (16384 × 256)".to_owned());
            lines
        }
        Hit::Slider(Slider::Circumference) => vec![
            "How far it is around the ring, in blocks.".to_owned(),
            format!("Default: {DEFAULT_CIRCUMFERENCE} (pick Custom to change)"),
        ],
        Hit::Slider(Slider::Width) => vec![
            "How wide the band is between its walls.".to_owned(),
            format!(
                "Default: {DEFAULT_WIDTH} (pick Custom to change; at most {} for this circumference)",
                options::max_width_for(o.circumference)
            ),
        ],
        Hit::Slider(Slider::WallHeight) => vec![
            "How tall the rim walls stand, from the world's bottom (Y -64).".to_owned(),
            format!(
                "Default: {DEFAULT_WALL_HEIGHT} (top at Y {})",
                options::WORLD_BOTTOM + DEFAULT_WALL_HEIGHT - 1
            ),
        ],
        Hit::Spawn => vec![
            "Where new players start: a random spot, or in a chosen biome.".to_owned(),
            "Default: Random".to_owned(),
        ],
        Hit::River => vec![
            "One river running all the way round the band.".to_owned(),
            "Default: OFF".to_owned(),
        ],
        Hit::Reset => vec!["Put every option back to its default.".to_owned()],
    }
}

// --- Hooks ---

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, id: &str, rect: [f32; 4], mouse: [f32; 2]) {
    if id != EDITOR_ID || !open(host) {
        if id != EDITOR_ID {
            *EDITOR.lock().unwrap() = None;
        }
        return;
    }
    let first = EDITOR.lock().unwrap().is_none();
    with(host, |e| {
        if first {
            // Make the options part of the stems from the start, so Done always carries them.
            write(host, &e.opts);
        }
        draw_editor(draw, &Layout::new(rect), e, mouse);
    });
}

fn draw_editor(draw: &mut dyn DrawContext, l: &Layout, e: &Editor, mouse: [f32; 2]) {
    let o = &e.opts;
    let title = "Ringworld options";
    let tw = draw.text_width(title);
    draw.text(title, [((l.w - tw) / 2.0).round(), 10.0], WHITE, true);

    // Ring size: the chosen one framed in white.
    for (k, s) in Size::ALL.iter().enumerate() {
        let r = l.size_button(k);
        let _ = draw.widget_button(
            r,
            &Text::literal(s.label()),
            true,
            inside(r, mouse) && e.dropdown.is_none(),
        );
        if o.size == *s {
            frame(draw, [r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], WHITE);
        }
    }
    // Sliders.
    for s in [Slider::Circumference, Slider::Width, Slider::WallHeight] {
        let r = l.slider(s);
        let enabled = slider_enabled(o, s);
        draw.gui_nine_slice(if enabled && inside(r, mouse) { "gui/sprites/widget/slider_highlighted" } else { "gui/sprites/widget/slider" }, r, if enabled { WHITE } else { 0xFF808080 });
        let x = r[0] + 4.0 + fraction(s, default_of(s)) * (r[2] - 8.0);
        // The default's mark: a gold tick above and below the track.
        draw.fill([x - 0.5, r[1] + 1.0, 1.0, 3.0], MARK);
        draw.fill([x - 0.5, r[1] + r[3] - 4.0, 1.0, 3.0], MARK);
        let hx = r[0] + fraction(s, value_of(o, s)).clamp(0.0, 1.0) * (r[2] - 8.0);
        let handle = if enabled && (inside(r, mouse) || e.drag == Some(s)) {
            "gui/sprites/widget/slider_handle_highlighted"
        } else {
            "gui/sprites/widget/slider_handle"
        };
        draw.gui_nine_slice(handle, [hx, r[1], 8.0, r[3]], if enabled { WHITE } else { 0xFF808080 });
        let label = slider_label(o, s);
        let lw = draw.text_width(&label);
        draw.text(&label, [(r[0] + (r[2] - lw) / 2.0).round(), r[1] + 6.0], if enabled { WHITE } else { GREY }, true);
    }
    // Spawn biome, ring river, reset.
    let spawn = format!(
        "Spawn biome: {}",
        o.spawn_biome.as_deref().map_or("Random".to_owned(), options::pretty)
    );
    let r4 = l.row(4);
    let _ = draw.widget_button(r4, &Text::literal(spawn), true, inside(r4, mouse) && e.dropdown.is_none());
    let r5 = l.row(5);
    let river = format!("Ring river: {}", if o.ring_river { "ON" } else { "OFF" });
    let _ = draw.widget_button(r5, &Text::literal(river), true, inside(r5, mouse) && e.dropdown.is_none());
    let r6 = l.row(6);
    let _ = draw.widget_button(
        r6,
        &Text::literal("Reset to defaults"),
        *o != RingOptions::default(),
        inside(r6, mouse) && e.dropdown.is_none(),
    );

    super::preview::draw(draw, l.right, l.top, l.h - 36.0, o, biomes().len());

    if let Some(scroll) = e.dropdown {
        draw_dropdown(draw, l, o, scroll, mouse);
    } else if let Some((_, hit)) = l.hits().into_iter().find(|(r, _)| inside(*r, mouse)) {
        let lines: Vec<Text> = tooltip(o, hit).into_iter().map(Text::literal).collect();
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}

fn frame(draw: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
    draw.fill([r[0], r[1], r[2], 1.0], argb);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], argb);
    draw.fill([r[0], r[1], 1.0, r[3]], argb);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], argb);
}

fn dropdown_entries() -> Vec<Option<String>> {
    std::iter::once(None).chain(biomes().into_iter().map(Some)).collect()
}

fn draw_dropdown(draw: &mut dyn DrawContext, l: &Layout, o: &RingOptions, scroll: usize, mouse: [f32; 2]) {
    let entries = dropdown_entries();
    let (r, visible) = l.dropdown(entries.len());
    draw.fill(r, 0xFF000000);
    draw.fill([r[0], r[1], r[2], 1.0], GREY);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], GREY);
    draw.fill([r[0], r[1], 1.0, r[3]], GREY);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], GREY);
    for (i, entry) in entries.iter().skip(scroll).take(visible).enumerate() {
        let y = r[1] + 1.0 + i as f32 * 11.0;
        let row = [r[0] + 1.0, y, r[2] - 2.0, 11.0];
        if inside(row, mouse) {
            draw.fill(row, 0xFF404048);
        }
        let name = entry.as_deref().map_or("Random".to_owned(), options::pretty);
        let colour = if *entry == o.spawn_biome { MARK } else { WHITE };
        draw.text(&name, [row[0] + 4.0, y + 2.0], colour, false);
    }
    if entries.len() > visible {
        let track = r[3] - 2.0;
        let bar = (track * visible as f32 / entries.len() as f32).max(6.0);
        let y = r[1] + 1.0 + (track - bar) * scroll as f32 / (entries.len() - visible) as f32;
        draw.fill([r[0] + r[2] - 4.0, y, 3.0, bar], GREY);
    }
}

pub fn mouse_pressed(host: &dyn ClientHost, id: &str, rect: [f32; 4], at: [f32; 2], button: i32) -> Flow {
    if id != EDITOR_ID || button != 0 {
        return Flow::Continue;
    }
    let l = Layout::new(rect);
    let flow = with(host, |e| {
        if let Some(scroll) = e.dropdown {
            let entries = dropdown_entries();
            let (r, visible) = l.dropdown(entries.len());
            if inside(r, at) {
                let i = scroll + ((at[1] - r[1] - 1.0) / 11.0).floor().max(0.0) as usize;
                if let Some(entry) = entries.get(i.min(scroll + visible - 1)) {
                    e.opts.spawn_biome = entry.clone();
                    write(host, &e.opts);
                }
            }
            e.dropdown = None;
            return Flow::Cancel;
        }
        let Some((r, hit)) = l.hits().into_iter().find(|(r, _)| inside(*r, at)) else {
            return Flow::Continue;
        };
        match hit {
            Hit::Size(s) => e.opts.set_size(s),
            Hit::Slider(s) => {
                if !slider_enabled(&e.opts, s) {
                    return Flow::Cancel;
                }
                e.drag = Some(s);
                set_slider(&mut e.opts, s, r, at[0]);
            }
            Hit::Spawn => {
                let entries = dropdown_entries();
                let (_, visible) = l.dropdown(entries.len());
                let current = entries.iter().position(|x| *x == e.opts.spawn_biome).unwrap_or(0);
                e.dropdown = Some(current.saturating_sub(visible / 2).min(entries.len().saturating_sub(visible)));
            }
            Hit::River => e.opts.ring_river = !e.opts.ring_river,
            Hit::Reset => e.opts = RingOptions::default(),
        }
        click(host);
        write(host, &e.opts);
        Flow::Cancel
    });
    flow.unwrap_or(Flow::Continue)
}

fn click(host: &dyn ClientHost) {
    host.play_local_sound(&mod_api::SoundPlay::ui("minecraft:ui.button.click"), 0);
}

pub fn mouse_dragged(host: &dyn ClientHost, id: &str, rect: [f32; 4], at: [f32; 2]) -> Flow {
    if id != EDITOR_ID {
        return Flow::Continue;
    }
    let l = Layout::new(rect);
    with(host, |e| match e.drag {
        Some(s) => {
            set_slider(&mut e.opts, s, l.slider(s), at[0]);
            write(host, &e.opts);
            Flow::Cancel
        }
        None => Flow::Continue,
    })
    .unwrap_or(Flow::Continue)
}

pub fn mouse_released(host: &dyn ClientHost, id: &str) -> Flow {
    if id != EDITOR_ID {
        return Flow::Continue;
    }
    with(host, |e| {
        if e.drag.take().is_some() { Flow::Cancel } else { Flow::Continue }
    })
    .unwrap_or(Flow::Continue)
}

pub fn mouse_scrolled(host: &dyn ClientHost, id: &str, rect: [f32; 4], scroll: [f64; 2]) -> Flow {
    if id != EDITOR_ID {
        return Flow::Continue;
    }
    let l = Layout::new(rect);
    with(host, |e| {
        let Some(at) = e.dropdown else { return Flow::Continue };
        let entries = dropdown_entries();
        let (_, visible) = l.dropdown(entries.len());
        let max = entries.len().saturating_sub(visible);
        let step = if scroll[1] > 0.0 { -1 } else if scroll[1] < 0.0 { 1 } else { 0 };
        e.dropdown = Some((at as i64 + step * 3).clamp(0, max as i64) as usize);
        Flow::Cancel
    })
    .unwrap_or(Flow::Continue)
}

pub fn key_pressed(host: &dyn ClientHost, id: &str, key: &str) -> Flow {
    if id != EDITOR_ID || key != "key.keyboard.escape" {
        return Flow::Continue;
    }
    // Escape closes the open list first; with none open, Horizon's Cancel takes it.
    with(host, |e| if e.dropdown.take().is_some() { Flow::Cancel } else { Flow::Continue })
        .unwrap_or(Flow::Continue)
}
