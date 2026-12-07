//! The Ringworld options screen: Create New World → World Type: Ringworld → Customize. Drawn over
//! Horizon's preset editor (`world_preset_editor`, which supplies Done and Cancel in the bottom 33 GUI
//! pixels). Every change is written straight into the editor's working dimension stems, so Done keeps
//! it and Cancel throws it away.

use super::catalog::{self, Catalog};
use super::options::{
    self, CIRCUMFERENCE_RANGE, DEFAULT_CIRCUMFERENCE, DEFAULT_WALL_HEIGHT, DEFAULT_WIDTH, RingOptions,
    Size, Tri, WALL_HEIGHT_RANGE, WIDTH_RANGE,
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
enum Tab {
    Ring,
    Biomes,
    Structures,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Ring, Tab::Biomes, Tab::Structures];
    fn label(self) -> &'static str {
        match self {
            Tab::Ring => "Ring",
            Tab::Biomes => "Spawn biomes",
            Tab::Structures => "Spawn structures",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Biome,
    Structure,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Hit {
    Tab(Tab),
    Size(Size),
    Slider(Slider),
    Spawn,
    River,
    Reset,
    Preview,
    /// A biome's or structure's box (or its name).
    Entry(Kind, String),
    /// A group's "set all" box.
    SetAll(Kind, &'static str, Tri),
}

struct Editor {
    opts: RingOptions,
    drag: Option<Slider>,
    /// The spawn biome list is open, scrolled this many rows.
    dropdown: Option<usize>,
    tab: Tab,
    /// How far the biome or structure list is scrolled, in GUI pixels.
    scroll: f32,
    /// The seed preview, when it is open.
    preview: Option<PreviewView>,
}

/// How the seed preview is turned, and its faces as last drawn.
struct PreviewView {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// The pointer when a drag last moved the view.
    last: Option<[f32; 2]>,
    drawn: Option<(PreviewKey, Vec<mod_api::SceneTexturedQuad>)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct PreviewKey {
    view: [f32; 7],
    version: u64,
}

impl PreviewView {
    fn new() -> Self {
        Self {
            yaw: crate::atlas::view::START_YAW,
            pitch: crate::atlas::view::START_PITCH,
            zoom: 0.0,
            last: None,
            drawn: None,
        }
    }
}

static EDITOR: Mutex<Option<Editor>> = Mutex::new(None);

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
        tab: Tab::Ring,
        scroll: 0.0,
        preview: None,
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
            top: 32.0,
        }
    }

    fn tab(&self, t: Tab) -> [f32; 4] {
        let k = Tab::ALL.iter().position(|x| *x == t).unwrap_or(0) as f32;
        let tw = 100.0;
        let x0 = (self.w - 3.0 * tw - 4.0) / 2.0;
        [(x0 + k * (tw + 2.0)).round(), 6.0, tw, ROW]
    }

    /// The biome or structure list: both columns wide, under the legend, down to the Done/Cancel band.
    fn list(&self) -> [f32; 4] {
        let x = self.left[0];
        let right = self.right[0] + self.right[1];
        [x, self.top + LEGEND, right - x, self.h - 36.0 - self.top - LEGEND]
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

    fn hits(&self, tab: Tab, scroll: f32, cat: &Catalog) -> Vec<([f32; 4], Hit)> {
        let mut v: Vec<([f32; 4], Hit)> = Tab::ALL.iter().map(|t| (self.tab(*t), Hit::Tab(*t))).collect();
        match tab {
            Tab::Ring => {
                v.extend(Size::ALL.iter().enumerate().map(|(k, s)| (self.size_button(k), Hit::Size(*s))));
                for s in [Slider::Circumference, Slider::Width, Slider::WallHeight] {
                    v.push((self.slider(s), Hit::Slider(s)));
                }
                v.push((self.row(4), Hit::Spawn));
                v.push((self.row(5), Hit::River));
                v.push((self.row(6), Hit::Reset));
                v.push((self.row(7), Hit::Preview));
            }
            Tab::Biomes | Tab::Structures => {
                let kind = if tab == Tab::Biomes { Kind::Biome } else { Kind::Structure };
                let list = self.list();
                let (items, _) = list_items(list, kind, cat);
                for item in items {
                    let y = item.rect[1] - scroll;
                    if y < list[1] || y + item.rect[3] > list[1] + list[3] {
                        continue;
                    }
                    match item.what {
                        Item::Header(group) => {
                            for (k, t) in [Tri::Always, Tri::Chance, Tri::Never].into_iter().enumerate() {
                                let b = set_all_box(item.rect, k);
                                v.push(([b[0], b[1] - scroll, b[2], b[3]], Hit::SetAll(kind, group, t)));
                            }
                        }
                        Item::Entry(id) => {
                            v.push(([item.rect[0], y, item.rect[2], item.rect[3]], Hit::Entry(kind, id)));
                        }
                    }
                }
            }
        }
        v
    }

    /// Horizon's Done and Cancel buttons at the bottom of the preset editor.
    fn done(&self) -> [f32; 4] {
        [self.w / 2.0 - 155.0, self.h - 28.0, 150.0, 20.0]
    }
    fn cancel(&self) -> [f32; 4] {
        [self.w / 2.0 + 5.0, self.h - 28.0, 150.0, 20.0]
    }

    /// The box the seed preview draws the ring in.
    fn preview_area(&self) -> [f32; 4] {
        let x = self.left[0];
        let right = self.right[0] + self.right[1];
        [x, 30.0, right - x, self.h - 36.0 - 30.0 - 4.0]
    }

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

// --- The biome and structure lists ---

/// The legend line above a list.
const LEGEND: f32 = 14.0;
const HEADER: f32 = 14.0;
const ENTRY: f32 = 12.0;
const BOX: f32 = 9.0;
const COLUMN: f32 = 140.0;

enum Item {
    Header(&'static str),
    Entry(String),
}

struct Placed {
    /// In list coordinates: y as if the list were not scrolled.
    rect: [f32; 4],
    what: Item,
}

fn groups(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Biome => &catalog::BIOME_GROUPS,
        Kind::Structure => &catalog::STRUCTURE_GROUPS,
    }
}

fn ids(kind: Kind, cat: &Catalog) -> &[String] {
    match kind {
        Kind::Biome => &cat.biomes,
        Kind::Structure => &cat.structures,
    }
}

fn group_of(kind: Kind, id: &str) -> &'static str {
    match kind {
        Kind::Biome => catalog::biome_group(id),
        Kind::Structure => catalog::structure_group(id),
    }
}

/// Every header and entry of a list, and the list's full height.
fn list_items(list: [f32; 4], kind: Kind, cat: &Catalog) -> (Vec<Placed>, f32) {
    let width = list[2] - 6.0;
    let cols = ((width / COLUMN).floor() as usize).clamp(1, 4);
    let col_w = width / cols as f32;
    let mut out = Vec::new();
    let mut y = list[1];
    for group in groups(kind) {
        let members: Vec<&String> = ids(kind, cat).iter().filter(|id| group_of(kind, id) == *group).collect();
        if members.is_empty() {
            continue;
        }
        out.push(Placed { rect: [list[0], y, width, HEADER], what: Item::Header(group) });
        y += HEADER;
        for (i, id) in members.iter().enumerate() {
            let (r, c) = (i / cols, i % cols);
            out.push(Placed {
                rect: [list[0] + c as f32 * col_w, y + r as f32 * ENTRY, col_w - 4.0, ENTRY],
                what: Item::Entry((*id).clone()),
            });
        }
        y += members.len().div_ceil(cols) as f32 * ENTRY + 4.0;
    }
    (out, y - list[1])
}

/// A header's three "set all" boxes, right-aligned.
fn set_all_box(header: [f32; 4], k: usize) -> [f32; 4] {
    let x = header[0] + header[2] - (3 - k) as f32 * (BOX + 3.0);
    [x, header[1] + 2.0, BOX, BOX]
}

fn max_scroll(l: &Layout, kind: Kind, cat: &Catalog) -> f32 {
    let list = l.list();
    let (_, height) = list_items(list, kind, cat);
    (height - list[3]).max(0.0)
}

/// A three-way box: a green check, a white die, or a red cross.
fn draw_tri(draw: &mut dyn DrawContext, r: [f32; 4], t: Tri, dim: bool) {
    let [x, y, ..] = r;
    draw.fill(r, if dim { 0xFF606060 } else { 0xFFA0A0A0 });
    draw.fill([x + 1.0, y + 1.0, BOX - 2.0, BOX - 2.0], 0xFF000000);
    let px = |draw: &mut dyn DrawContext, i: f32, j: f32, c: u32| draw.fill([x + 1.0 + i, y + 1.0 + j, 1.0, 1.0], c);
    match t {
        Tri::Always => {
            let c = if dim { 0xFF4A7A4A } else { 0xFF50E050 };
            for (i, j) in [(0, 3), (1, 4), (2, 5), (3, 4), (4, 3), (5, 2), (6, 1)] {
                px(draw, i as f32, j as f32, c);
                px(draw, i as f32, j as f32 - 1.0, c);
            }
        }
        Tri::Chance => {
            let face = if dim { 0xFF909090 } else { 0xFFF0F0F0 };
            draw.fill([x + 1.0, y + 1.0, BOX - 2.0, BOX - 2.0], face);
            for (i, j) in [(1, 1), (5, 1), (3, 3), (1, 5), (5, 5)] {
                px(draw, i as f32, j as f32, 0xFF202020);
            }
        }
        Tri::Never => {
            let c = if dim { 0xFF804040 } else { 0xFFFF5050 };
            for i in 0..7 {
                px(draw, i as f32, i as f32, c);
                px(draw, i as f32, 6.0 - i as f32, c);
            }
        }
    }
}

fn tri_word(t: Tri) -> &'static str {
    match t {
        Tri::Always => "Always",
        Tri::Chance => "By chance",
        Tri::Never => "Never",
    }
}

fn entry_tri(o: &RingOptions, kind: Kind, id: &str) -> Tri {
    match kind {
        Kind::Biome => o.effective_biome(id),
        Kind::Structure => o.structure(id),
    }
}

/// A ✓ structure none of whose biomes can be on the ring.
fn homeless(o: &RingOptions, cat: &Catalog, id: &str) -> bool {
    o.structure(id) == Tri::Always
        && cat
            .structure_biomes
            .get(id)
            .is_some_and(|b| !b.is_empty() && b.iter().all(|b| o.effective_biome(b) == Tri::Never))
}

fn draw_list(draw: &mut dyn DrawContext, l: &Layout, e: &Editor, kind: Kind, cat: &Catalog, mouse: [f32; 2]) {
    let o = &e.opts;
    // Legend.
    let mut x = l.left[0];
    let y = l.top;
    for t in [Tri::Always, Tri::Chance, Tri::Never] {
        draw_tri(draw, [x, y + 1.0, BOX, BOX], t, false);
        draw.text(tri_word(t), [x + BOX + 3.0, y + 2.0], GREY, false);
        x += BOX + 3.0 + draw.text_width(tri_word(t)) + 10.0;
    }
    let help = "Click a box to change it";
    draw.text(help, [l.right[0] + l.right[1] - draw.text_width(help), y + 2.0], GREY, false);

    let list = l.list();
    draw.fill(list, 0x60000000);
    let (items, height) = list_items(list, kind, cat);
    if items.is_empty() {
        draw.text("Loading the game's list…", [list[0] + 4.0, list[1] + 4.0], GREY, false);
        return;
    }
    for item in &items {
        let y = item.rect[1] - e.scroll;
        if y < list[1] || y + item.rect[3] > list[1] + list[3] {
            continue;
        }
        match &item.what {
            Item::Header(group) => {
                draw.text(group, [item.rect[0] + 2.0, y + 3.0], MARK, true);
                for (k, t) in [Tri::Always, Tri::Chance, Tri::Never].into_iter().enumerate() {
                    let b = set_all_box(item.rect, k);
                    let b = [b[0], b[1] - e.scroll, b[2], b[3]];
                    draw_tri(draw, b, t, false);
                    if inside(b, mouse) {
                        frame(draw, [b[0] - 1.0, b[1] - 1.0, b[2] + 2.0, b[3] + 2.0], WHITE);
                    }
                }
                let label = "Set all:";
                let b0 = set_all_box(item.rect, 0);
                draw.text(label, [b0[0] - 4.0 - draw.text_width(label), y + 3.0], GREY, false);
            }
            Item::Entry(id) => {
                let r = [item.rect[0], y, item.rect[2], item.rect[3]];
                let forced = kind == Kind::Biome && o.forced_by(id).is_some();
                let hover = inside(r, mouse);
                if hover && !forced {
                    draw.fill(r, 0x40FFFFFF);
                }
                draw_tri(draw, [r[0] + 2.0, y + 1.5, BOX, BOX], entry_tri(o, kind, id), forced);
                let colour = if forced {
                    0xFF707070
                } else if kind == Kind::Structure && homeless(o, cat, id) {
                    WARN
                } else {
                    WHITE
                };
                let mut name = short_name(id);
                let room = r[2] - BOX - 6.0;
                if draw.text_width(&name) > room {
                    while name.len() > 3 && draw.text_width(&format!("{name}..")) > room {
                        name.pop();
                    }
                    name = format!("{}..", name.trim_end());
                }
                draw.text(&name, [r[0] + BOX + 5.0, y + 2.0], colour, false);
            }
        }
    }
    if height > list[3] {
        let bar = (list[3] * list[3] / height).max(8.0);
        let by = list[1] + (list[3] - bar) * e.scroll / (height - list[3]);
        draw.fill([list[0] + list[2] - 3.0, by, 3.0, bar], GREY);
    }
}

/// The name shown in a list: without the prefix its group header already says.
fn short_name(id: &str) -> String {
    let name = options::pretty(id);
    for prefix in ["Abandoned Camp ", "Village ", "Ruined Portal "] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.to_owned();
        }
    }
    name
}

fn entry_tooltip(o: &RingOptions, cat: &Catalog, kind: Kind, id: &str) -> Vec<String> {
    let mut lines = vec![options::pretty(id)];
    match kind {
        Kind::Biome => {
            if let Some(cave) = o.forced_by(id) {
                lines.push(format!("Always: needed by {}", options::pretty(cave)));
                lines.push(format!("(set {} to something else to change this)", options::pretty(cave)));
            } else {
                lines.push(o.biome(id).label().to_owned());
            }
            lines.push(format!("Default: {}", tri_word(options::default_biome(id))));
        }
        Kind::Structure => {
            lines.push(o.structure(id).label().to_owned());
            lines.push(format!("Default: {}", tri_word(options::default_structure(id))));
            if homeless(o, cat, id) {
                lines.push("Warning: none of its biomes are on the ring, so it can't be placed.".to_owned());
            }
        }
    }
    lines
}

fn set_entry(o: &mut RingOptions, kind: Kind, id: &str, t: Tri) {
    match kind {
        Kind::Biome => o.set_biome(id, t),
        Kind::Structure => o.set_structure(id, t),
    }
    // The spawn biome must stay one that's guaranteed.
    if let Some(b) = o.spawn_biome.clone()
        && o.effective_biome(&b) != Tri::Always
    {
        o.spawn_biome = None;
    }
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

fn tooltip(o: &RingOptions, cat: &Catalog, hit: &Hit) -> Vec<String> {
    match hit {
        Hit::Tab(t) => vec![match t {
            Tab::Ring => "The ring's size, walls and spawn.",
            Tab::Biomes => "Which biomes the ring always has, may have, or never has.",
            Tab::Structures => "Which structures the ring always has, may have, or never has.",
        }
        .to_owned()],
        Hit::Entry(kind, id) => entry_tooltip(o, cat, *kind, id),
        Hit::SetAll(_, group, t) => vec![format!("Set every {group} entry to {}", tri_word(*t))],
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
        Hit::Preview => vec![
            "Draws the ring this seed and these options make, without making the world.".to_owned(),
            "With the seed box empty it shows a random seed; Use seed puts it in the box.".to_owned(),
        ],
    }
}

// --- Hooks ---

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, id: &str, rect: [f32; 4], mouse: [f32; 2]) {
    if id != EDITOR_ID || !open(host) {
        if id != EDITOR_ID {
            *EDITOR.lock().unwrap() = None;
            super::seed_preview::stop_unfinished();
        }
        return;
    }
    let first = EDITOR.lock().unwrap().is_none();
    with(host, |e| {
        if first {
            // Make the options part of the stems from the start, so Done always carries them.
            write(host, &e.opts);
        }
        if e.preview.is_some() {
            draw_preview(draw, &Layout::new(rect), e, mouse);
        } else {
            draw_editor(draw, &Layout::new(rect), e, mouse);
        }
    });
}

fn draw_editor(draw: &mut dyn DrawContext, l: &Layout, e: &Editor, mouse: [f32; 2]) {
    let o = &e.opts;
    let cat = catalog::get();
    for t in Tab::ALL {
        let r = l.tab(t);
        let _ = draw.widget_button(r, &Text::literal(t.label()), true, inside(r, mouse) && e.dropdown.is_none());
        if e.tab == t {
            frame(draw, [r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], WHITE);
        }
    }
    match e.tab {
        Tab::Ring => draw_ring(draw, l, e, &cat, mouse),
        Tab::Biomes => draw_list(draw, l, e, Kind::Biome, &cat, mouse),
        Tab::Structures => draw_list(draw, l, e, Kind::Structure, &cat, mouse),
    }
    if let Some(scroll) = e.dropdown {
        draw_dropdown(draw, l, o, &cat, scroll, mouse);
    } else if let Some((_, hit)) = l.hits(e.tab, e.scroll, &cat).into_iter().find(|(r, _)| inside(*r, mouse)) {
        let lines: Vec<Text> = tooltip(o, &cat, &hit).into_iter().map(Text::literal).collect();
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}

fn draw_ring(draw: &mut dyn DrawContext, l: &Layout, e: &Editor, cat: &Catalog, mouse: [f32; 2]) {
    let o = &e.opts;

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

    let r7 = l.row(7);
    let _ = draw.widget_button(r7, &Text::literal("Preview seed"), true, inside(r7, mouse) && e.dropdown.is_none());

    let guaranteed = cat.biomes.iter().filter(|b| o.effective_biome(b) == Tri::Always).count();
    super::preview::draw(draw, l.right, l.top, l.h - 36.0, o, guaranteed);
}

/// The seed preview: the ring for the seed box's seed and these options, drawn like the Atlas, with
/// a progress bar while it is sampled. Asks for a new one whenever the seed or a terrain option
/// differs from what it shows.
fn draw_preview(draw: &mut dyn DrawContext, l: &Layout, e: &mut Editor, mouse: [f32; 2]) {
    use super::seed_preview::{self, Status};
    let (seed, stand_in) = seed_preview::seed();
    seed_preview::want(seed, &e.opts);
    let caption = if stand_in {
        format!("Seed box empty: a random seed {seed}. Use seed puts it in the box.")
    } else {
        format!("Seed {seed}")
    };
    draw.text(&caption, [l.left[0], 12.0], WHITE, true);
    // Over Horizon's Done: with the box empty it takes the previewed seed too. Cancel goes back to
    // the options.
    if stand_in {
        let done = l.done();
        let _ = draw.widget_button(done, &Text::literal("Use seed"), true, inside(done, mouse));
    }
    let a = l.preview_area();
    draw.fill(a, 0xFF101014);
    frame(draw, a, 0xFF404048);
    let centre = |draw: &mut dyn DrawContext, text: &str, y: f32, colour: u32| {
        let tw = draw.text_width(text);
        draw.text(text, [(a[0] + (a[2] - tw) / 2.0).round(), y], colour, true);
    };
    let bar = |draw: &mut dyn DrawContext, f: f32| {
        let w = (a[2] * 0.6).min(240.0);
        let r = [(a[0] + (a[2] - w) / 2.0).round(), a[1] + a[3] / 2.0 + 6.0, w, 6.0];
        draw.fill(r, 0xFF303038);
        draw.fill([r[0], r[1], r[2] * f.clamp(0.0, 1.0), r[3]], 0xFF7FB238);
    };
    let mid = a[1] + a[3] / 2.0 - 10.0;
    match seed_preview::status() {
        Status::Idle | Status::Building => {
            centre(draw, "Putting the generator together...", mid, GREY);
            bar(draw, 0.0);
        }
        Status::Sampling(done, total) => {
            let f = done as f32 / total.max(1) as f32;
            centre(draw, &format!("Sampling the ring... {:.0}%", f * 100.0), mid, GREY);
            bar(draw, f);
        }
        Status::Failed(err) => {
            centre(draw, "No preview:", mid, WARN);
            centre(draw, &err.chars().take(70).collect::<String>(), mid + 12.0, WARN);
        }
        Status::Ready => {
            let Some(v) = e.preview.as_mut() else { return };
            let Some((ring, terrain, _)) = seed_preview::ready() else { return };
            let corners = [a[0] + 1.0, a[1] + 1.0, a[0] + a[2] - 1.0, a[1] + a[3] - 1.0];
            let focus = crate::atlas::view::focus_for(v.yaw, v.pitch);
            let cam = crate::atlas::view::camera(&ring, corners, v.yaw, v.pitch, v.zoom, focus, [0.0; 2], [0.0; 2]);
            let key = PreviewKey {
                view: [v.yaw, v.pitch, v.zoom, corners[0], corners[1], corners[2], corners[3]],
                version: seed_preview::version(),
            };
            if v.drawn.as_ref().is_none_or(|d| d.0 != key) {
                let cell = terrain.cell;
                v.drawn = Some((key, crate::atlas::client::ring_quads(&ring, &cam, 0.0, &terrain, cell)));
            }
            crate::atlas::client::draw_quads(draw, &cam, &v.drawn.as_ref().unwrap().1);
            draw.text(
                "Drag to turn, scroll to zoom. Structures are not shown.",
                [a[0] + 4.0, a[1] + a[3] - 11.0],
                GREY,
                false,
            );
        }
    }
}

fn frame(draw: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
    draw.fill([r[0], r[1], r[2], 1.0], argb);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], argb);
    draw.fill([r[0], r[1], 1.0, r[3]], argb);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], argb);
}

/// Random, then every biome set to ✓.
fn dropdown_entries(o: &RingOptions, cat: &Catalog) -> Vec<Option<String>> {
    std::iter::once(None)
        .chain(cat.biomes.iter().filter(|b| o.effective_biome(b) == Tri::Always).cloned().map(Some))
        .collect()
}

fn draw_dropdown(draw: &mut dyn DrawContext, l: &Layout, o: &RingOptions, cat: &Catalog, scroll: usize, mouse: [f32; 2]) {
    let entries = dropdown_entries(o, cat);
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
    let cat = catalog::get();
    let flow = with(host, |e| {
        if let Some(v) = e.preview.as_mut() {
            if inside(l.done(), at) {
                // Horizon's Done closes the editor with these options; Use seed (an empty box)
                // also types the previewed seed in.
                super::seed_preview::use_stand_in();
                e.preview = None;
                return Flow::Continue;
            }
            if inside(l.cancel(), at) {
                e.preview = None;
                click(host);
            } else if inside(l.preview_area(), at) {
                v.last = Some(at);
            }
            return Flow::Cancel;
        }
        if let Some(scroll) = e.dropdown {
            let entries = dropdown_entries(&e.opts, &cat);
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
        let Some((r, hit)) = l.hits(e.tab, e.scroll, &cat).into_iter().find(|(r, _)| inside(*r, at)) else {
            return Flow::Continue;
        };
        match hit {
            Hit::Tab(t) => {
                if e.tab != t {
                    e.tab = t;
                    e.scroll = 0.0;
                }
            }
            Hit::Entry(kind, id) => {
                if kind == Kind::Biome && e.opts.forced_by(&id).is_some() {
                    return Flow::Cancel;
                }
                let next = match kind {
                    Kind::Biome => e.opts.biome(&id).next(),
                    Kind::Structure => e.opts.structure(&id).next(),
                };
                set_entry(&mut e.opts, kind, &id, next);
            }
            Hit::SetAll(kind, group, t) => {
                let members: Vec<String> =
                    ids(kind, &cat).iter().filter(|id| group_of(kind, id) == group).cloned().collect();
                for id in members {
                    set_entry(&mut e.opts, kind, &id, t);
                }
            }
            Hit::Size(s) => e.opts.set_size(s),
            Hit::Slider(s) => {
                if !slider_enabled(&e.opts, s) {
                    return Flow::Cancel;
                }
                e.drag = Some(s);
                set_slider(&mut e.opts, s, r, at[0]);
            }
            Hit::Spawn => {
                let entries = dropdown_entries(&e.opts, &cat);
                let (_, visible) = l.dropdown(entries.len());
                let current = entries.iter().position(|x| *x == e.opts.spawn_biome).unwrap_or(0);
                e.dropdown = Some(current.saturating_sub(visible / 2).min(entries.len().saturating_sub(visible)));
            }
            Hit::River => e.opts.ring_river = !e.opts.ring_river,
            Hit::Reset => e.opts = RingOptions::default(),
            Hit::Preview => e.preview = Some(PreviewView::new()),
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
    with(host, |e| {
        if let Some(v) = e.preview.as_mut() {
            if let Some(last) = v.last {
                v.yaw = (v.yaw + (at[0] - last[0]) * 0.5).rem_euclid(360.0);
                v.pitch = (v.pitch + (at[1] - last[1]) * 0.5).clamp(-89.0, 89.0);
                v.last = Some(at);
            }
            return Flow::Cancel;
        }
        match e.drag {
            Some(s) => {
                set_slider(&mut e.opts, s, l.slider(s), at[0]);
                write(host, &e.opts);
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    })
    .unwrap_or(Flow::Continue)
}

pub fn mouse_released(host: &dyn ClientHost, id: &str) -> Flow {
    if id != EDITOR_ID {
        return Flow::Continue;
    }
    with(host, |e| {
        if let Some(v) = e.preview.as_mut() {
            v.last = None;
            return Flow::Cancel;
        }
        if e.drag.take().is_some() { Flow::Cancel } else { Flow::Continue }
    })
    .unwrap_or(Flow::Continue)
}

pub fn mouse_scrolled(host: &dyn ClientHost, id: &str, rect: [f32; 4], scroll: [f64; 2]) -> Flow {
    if id != EDITOR_ID {
        return Flow::Continue;
    }
    let l = Layout::new(rect);
    let cat = catalog::get();
    with(host, |e| {
        if let Some(v) = e.preview.as_mut() {
            v.zoom = (v.zoom + scroll[1] as f32 * 0.08).clamp(0.0, 1.5);
            return Flow::Cancel;
        }
        if e.dropdown.is_none() && e.tab != Tab::Ring && scroll[1] != 0.0 {
            let kind = if e.tab == Tab::Biomes { Kind::Biome } else { Kind::Structure };
            let step = (scroll[1] as f32).signum() * ENTRY * 3.0;
            e.scroll = (e.scroll - step).clamp(0.0, max_scroll(&l, kind, &cat));
            return Flow::Cancel;
        }
        let Some(at) = e.dropdown else { return Flow::Continue };
        let entries = dropdown_entries(&e.opts, &cat);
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
    with(host, |e| {
        if e.preview.take().is_some() || e.dropdown.take().is_some() { Flow::Cancel } else { Flow::Continue }
    })
        .unwrap_or(Flow::Continue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_names_drop_their_group_prefix() {
        assert_eq!(short_name("minecraft:abandoned_camp_birch_forest"), "Birch Forest");
        assert_eq!(short_name("minecraft:village_plains"), "Plains");
        assert_eq!(short_name("minecraft:ruined_portal"), "Ruined Portal");
        assert_eq!(short_name("minecraft:igloo"), "Igloo");
    }

    #[test]
    fn a_structure_without_any_biome_left_is_flagged() {
        let mut cat = Catalog::default();
        cat.structure_biomes.insert(
            "minecraft:desert_pyramid".into(),
            ["minecraft:desert".to_owned()].into_iter().collect(),
        );
        let mut o = RingOptions::default();
        assert!(!homeless(&o, &cat, "minecraft:desert_pyramid"));
        o.set_biome("minecraft:desert", Tri::Chance);
        assert!(!homeless(&o, &cat, "minecraft:desert_pyramid"));
        o.set_biome("minecraft:desert", Tri::Never);
        assert!(homeless(&o, &cat, "minecraft:desert_pyramid"));
        o.set_structure("minecraft:desert_pyramid", Tri::Chance);
        assert!(!homeless(&o, &cat, "minecraft:desert_pyramid"));
    }

    #[test]
    fn the_spawn_biome_follows_the_boxes() {
        let mut o = RingOptions { spawn_biome: Some("minecraft:jungle".into()), ..RingOptions::default() };
        // Lush Caves keeps the jungle guaranteed.
        set_entry(&mut o, Kind::Biome, "minecraft:jungle", Tri::Never);
        assert_eq!(o.spawn_biome.as_deref(), Some("minecraft:jungle"));
        set_entry(&mut o, Kind::Biome, "minecraft:lush_caves", Tri::Chance);
        assert_eq!(o.spawn_biome, None);
    }
}
