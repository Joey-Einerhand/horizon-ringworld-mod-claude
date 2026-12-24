//! The Atlas screen (docs/design/Atlas-wireframe*): the ring seen from space, drawn as a scene of
//! coloured faces, with stars behind it, the player's face on their spot, markers, and the button
//! band along the bottom. Opened with the Atlas key (M) or the button on the inventory screen.

use super::found;
use super::icons::{self, Look, Mesh, Pick, Style};
use super::hud;
use super::labels;
use super::map;
use super::view::{self, Camera, Ring};
use super::{markers, net};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    ClientHost, DrawContext, Flow, GuiEntity, GuiEntityLook, GuiEntityView, Scene,
    SceneTexturedQuad, SceneView, Text,
};
use std::f32::consts::TAU;
use std::sync::Mutex;

pub const KEY: &str = "atlas";
const SCREEN: &str = crate::MOD_ID;
/// The sprite every face is drawn with, tinted by its colour.
const SPRITE: &str = "minecraft:block/white_concrete";
/// The walls' panels and the hull's ribs (`assets/ringworld/textures/block/`), laid over them in
/// tiles sized so a texel is about a GUI pixel (`WALL_TEXELS`).
const WALL_SPRITE: &str = "ringworld:block/atlas_wall";
const HULL_SPRITE: &str = "ringworld:block/atlas_hull";
/// The walls' tops: the wall's brickwork seen from above.
const WALL_TOP_SPRITE: &str = "ringworld:block/atlas_wall_top";
/// The wall texture's size in texels: its tile spans as many GUI pixels.
const WALL_TEXELS: f32 = 256.0;
/// Faces per scene: the game draws at most 4,096 textured faces in one.
const PER_SCENE: usize = 4000;
/// Height of the button band, GUI pixels.
const BAND_H: f32 = 32.0;
const BUTTON_H: f32 = 20.0;
/// Where a widget that doesn't show is put.
const HIDDEN: [f32; 4] = [-1000.0, -1000.0, 1.0, 1.0];

/// What a drag is turning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    /// Started outside the ring: the ring turns about its axis as seen (yaw and tilt).
    View,
    /// Started on the band: the band turns round like a wheel.
    Band,
    /// The middle button: the picture moves with the pointer.
    Pan,
    /// The LOD Detail slider's knob.
    Lod,
}

/// The LOD Detail setting, 1 to 3: each step halves the block cells the map draws at every zoom
/// level (and draws its columns finer), at the cost of more to sample and draw.
pub static LOD_DETAIL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

fn lod_detail() -> i32 {
    LOD_DETAIL.load(std::sync::atomic::Ordering::Relaxed).clamp(1, 3) as i32
}

/// The block cells of the three detail levels at this setting: the whole-ring view (zoom 0 to 1)
/// and the two closer ones past zoom 1 (`view::DETAIL_ZOOMS`).
fn level_cells() -> [i32; 3] {
    let base = map::CELL >> (lod_detail() - 1);
    [base, (base / 2).max(1), (base / 4).max(1)]
}

/// The cell the view at `zoom` draws with.
fn cell_for(zoom: f32) -> i32 {
    let cells = level_cells();
    if zoom > view::DETAIL_ZOOMS[1] {
        cells[2]
    } else if zoom > view::DETAIL_ZOOMS[0] {
        cells[1]
    } else {
        cells[0]
    }
}

/// GUI pixels a drawn column aims for: finer at higher LOD Detail.
fn target_px() -> f32 {
    [1.5, 1.0, 0.6][(lod_detail() - 1) as usize]
}

/// How the view stood when the screen last closed, so it opens the same way again.
#[derive(Clone, Copy)]
struct SavedView {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    spin: f32,
    focus: f32,
    pan: [f32; 2],
}

static SAVED_VIEW: Mutex<Option<SavedView>> = Mutex::new(None);

/// The merge dialog for Atlas Records another player made.
struct MergeDialog {
    offer: net::OpenMerge,
    /// 0 all, 1 waypoints only, 2 structure markers only, 3 none.
    take: u8,
    keep_duplicates: bool,
}

const TAKE_LABELS: [&str; 4] = [
    "Markers: all",
    "Markers: waypoints only",
    "Markers: structure markers only",
    "Markers: none",
];

/// Whom this player's atlas is linked with (them included), as the server last said.
static LINKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn set_link_members(members: Vec<String>) {
    *LINKED.lock().unwrap() = members;
}

/// A marker being made: where it is, and the icon and colour chosen so far.
struct Ghost {
    pos: [i32; 3],
    style: Style,
}

pub struct Screen {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// The band's turn, radians.
    spin: f32,
    /// Where on the band (angle, spin included) the zoomed-in view centres.
    focus: f32,
    /// How far the picture is panned, GUI pixels.
    pan: [f32; 2],
    reset: WidgetId,
    drag: Option<Drag>,
    /// The band's angle (spin included) where a band drag took hold.
    grab: f32,
    /// Where the left button went down, and whether it moved since.
    press: Option<[f32; 2]>,
    moved: bool,
    widgets: Widgets,
    exit: WidgetId,
    add: WidgetId,
    find: WidgetId,
    name: WidgetId,
    confirm_yes: WidgetId,
    confirm_no: WidgetId,
    unlink: WidgetId,
    take: WidgetId,
    duplicates: WidgetId,
    do_merge: WidgetId,
    no_merge: WidgetId,
    /// Atlas Records offered to merge, and the choices so far.
    merge: Option<MergeDialog>,
    ghost: Option<Ghost>,
    /// The placed marker being edited.
    selected: Option<i64>,
    /// The structure's marker clicked: it can be tracked, not edited.
    picked: Option<i64>,
    confirming: bool,
    width: f32,
    height: f32,
    /// The last frame's camera, for clicks.
    camera: Option<Camera>,
    /// The ring's faces as last drawn, and what for.
    drawn: Option<(DrawKey, Vec<SceneTexturedQuad>)>,
    /// The biome names with room on the band, and the view and biomes they are for.
    names: Option<(([f32; 9], u64), Vec<labels::Label>)>,
    /// Where the panel of icons and colours shows, while a marker is being made or edited.
    picker: Option<[f32; 4]>,
}

impl Screen {
    fn new(width: f32, height: f32) -> Self {
        let mut widgets = Widgets::new();
        let y = height - BAND_H + (BAND_H - BUTTON_H) / 2.0;
        let exit = widgets.add_button(Button::new([8.0, y, 60.0, BUTTON_H], Text::literal("Exit")));
        let mid = (width / 2.0).floor();
        let add = widgets.add_button(Button::new(
            [mid - 104.0, y, 100.0, BUTTON_H],
            Text::literal("Add marker"),
        ));
        let find = widgets.add_button(Button::new(
            [mid + 4.0, y, 100.0, BUTTON_H],
            Text::literal("Find self"),
        ));
        let name = widgets.add_text_field(TextField::new([-1000.0, -1000.0, 100.0, 14.0], 32));
        let confirm_yes = widgets.add_button(Button::new(
            [mid - 104.0, height / 2.0, 100.0, BUTTON_H],
            Text::literal("Yes, remove"),
        ));
        let confirm_no = widgets.add_button(Button::new(
            [mid + 4.0, height / 2.0, 100.0, BUTTON_H],
            Text::literal("Cancel"),
        ));
        let unlink = widgets.add_button(Button::new(HIDDEN, Text::literal("Unlink")));
        let reset = widgets.add_button(Button::new(HIDDEN, Text::literal("Reset view")));
        let take = widgets.add_button(Button::new(HIDDEN, Text::literal(TAKE_LABELS[0])));
        let duplicates = widgets.add_button(Button::new(HIDDEN, Text::literal("")));
        let do_merge = widgets.add_button(Button::new(HIDDEN, Text::literal("Merge")));
        let no_merge = widgets.add_button(Button::new(HIDDEN, Text::literal("Cancel")));
        let mut screen = Self {
            yaw: view::START_YAW,
            pitch: view::START_PITCH,
            focus: view::start_focus(),
            pan: [0.0; 2],
            reset,
            zoom: 0.0,
            spin: 0.0,
            drag: None,
            grab: 0.0,
            press: None,
            moved: false,
            widgets,
            exit,
            add,
            find,
            name,
            confirm_yes,
            confirm_no,
            unlink,
            take,
            duplicates,
            do_merge,
            no_merge,
            merge: None,
            ghost: None,
            selected: None,
            picked: None,
            confirming: false,
            width,
            height,
            camera: None,
            drawn: None,
            names: None,
            picker: None,
        };
        let saved = *SAVED_VIEW.lock().unwrap();
        if saved.is_none() {
            screen.reset_view();
        }
        if let Some(v) = saved {
            screen.yaw = v.yaw;
            screen.pitch = v.pitch;
            screen.zoom = v.zoom;
            screen.spin = v.spin;
            screen.focus = v.focus;
            screen.pan = v.pan;
        }
        screen.layout();
        screen
    }

    /// Keep the view for the next opening.
    fn save_view(&self) {
        *SAVED_VIEW.lock().unwrap() = Some(SavedView {
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            spin: self.spin,
            focus: self.focus,
            pan: self.pan,
        });
    }

    /// Reset view: the whole ring, as the screen first opens it (the band's turn stays).
    fn reset_view(&mut self) {
        self.zoom = 0.0;
        self.aim();
    }

    /// The camera's standard aim at its zoom: the opening turn zoomed out, nearly face on zoomed
    /// in, nothing panned.
    fn aim(&mut self) {
        let t = self.zoom.clamp(0.0, 1.0);
        let ease = t * t * (3.0 - 2.0 * t);
        self.yaw = view::START_YAW + (view::ZOOM_YAW - view::START_YAW) * ease;
        self.pitch = view::START_PITCH;
        self.focus = view::focus_for(self.yaw, self.pitch);
        self.pan = [0.0; 2];
    }

    /// Which buttons show, and what the middle one says.
    fn layout(&mut self) {
        let editing = self.ghost.is_some() || self.selected.is_some();
        let label = if self.selected.is_some() {
            "Remove marker"
        } else {
            "Add marker"
        };
        let (w, h) = (self.width, self.height);
        let mid = (w / 2.0).floor();
        let show = |shown: bool, rect: [f32; 4]| if shown { rect } else { HIDDEN };
        let c = self.confirming || self.merge.is_some();
        let linked = LINKED.lock().unwrap().len() > 1;
        if let Some(b) = self.widgets.button_mut(self.unlink) {
            b.rect = show(!c && linked, bar(w, h).unlink);
        }
        let m = self.merge.as_ref().map(|d| (d.take, d.keep_duplicates));
        let (px, py) = (mid - 110.0, (h - BAND_H) / 2.0 - 30.0);
        if let Some(b) = self.widgets.button_mut(self.take) {
            b.rect = show(m.is_some(), [px, py + 24.0, 220.0, BUTTON_H]);
            if let Some((t, _)) = m {
                b.label = Text::literal(TAKE_LABELS[t as usize % 4]);
            }
        }
        if let Some(b) = self.widgets.button_mut(self.duplicates) {
            b.rect = show(m.is_some(), [px, py + 48.0, 220.0, BUTTON_H]);
            if let Some((_, keep)) = m {
                b.label = Text::literal(if keep {
                    "Duplicates: keep both"
                } else {
                    "Duplicates: skip"
                });
            }
        }
        if let Some(b) = self.widgets.button_mut(self.do_merge) {
            b.rect = show(m.is_some(), [px, py + 76.0, 108.0, BUTTON_H]);
        }
        if let Some(b) = self.widgets.button_mut(self.no_merge) {
            b.rect = show(m.is_some(), [px + 112.0, py + 76.0, 108.0, BUTTON_H]);
        }
        if let Some(b) = self.widgets.button_mut(self.add) {
            b.label = Text::literal(label);
            b.rect = show(!c, bar(w, h).add);
        }
        if let Some(b) = self.widgets.button_mut(self.find) {
            b.rect = show(!c, bar(w, h).find);
        }
        if let Some(b) = self.widgets.button_mut(self.reset) {
            b.rect = show(!c, bar(w, h).reset);
            // Beside a marker's own button it is the marker's too: track it.
            b.label = Text::literal(match self.selected.or(self.picked) {
                Some(id) if hud::tracked() == Some(id) => "Untrack",
                Some(_) => "Track",
                None => "Reset view",
            });
        }
        if let Some(b) = self.widgets.button_mut(self.exit) {
            b.rect = show(!c, bar(w, h).exit);
        }
        let confirm = self.confirming;
        if let Some(b) = self.widgets.button_mut(self.confirm_yes) {
            b.rect = show(confirm, [mid - 104.0, h / 2.0, 100.0, BUTTON_H]);
        }
        if let Some(b) = self.widgets.button_mut(self.confirm_no) {
            b.rect = show(confirm, [mid + 4.0, h / 2.0, 100.0, BUTTON_H]);
        }
        if !editing || c {
            if let Some(f) = self.widgets.text_field_mut(self.name) {
                f.rect = HIDDEN;
            }
        }
    }

    fn rect(&self) -> [f32; 4] {
        // The whole screen: the map shows through the button band.
        [0.0, 0.0, self.width, self.height]
    }

    fn camera(&self, ring: &Ring) -> Camera {
        // Fit and centre in the screen above the button band; drawn on the whole screen, so the
        // map shows through the band.
        let area = [0.0, 0.0, self.width, self.height - BAND_H];
        let nudge = [0.0, -BAND_H / 2.0];
        let mut cam =
            view::camera(ring, area, self.yaw, self.pitch, self.zoom, self.focus, self.pan, nudge);
        cam.rect = self.rect();
        cam
    }
}

/// The player left the world: its ring, its markers and what was open are no longer theirs.
pub fn left() {
    crate::generator::set_client_ring(None);
    map::set_ring(None);
    labels::set(Vec::new());
    markers::client_clear();
    hud::set_tracked(0);
    set_link_members(Vec::new());
    net::REQUESTS.lock().unwrap().clear();
    *CLIENT.screen.lock().unwrap() = None;
}

/// The open screen's state, and requests the input hooks leave for the next client tick (they only
/// read the host).
pub struct Client {
    screen: Mutex<Option<Screen>>,
    open: Mutex<bool>,
    close: Mutex<bool>,
    /// Atlas Records the server offered to merge, for the screen to ask about.
    offer: Mutex<Option<net::OpenMerge>>,
}

pub static CLIENT: Client = Client {
    screen: Mutex::new(None),
    open: Mutex::new(false),
    close: Mutex::new(false),
    offer: Mutex::new(None),
};

/// The Atlas button left of the inventory panel `panel` (`[x, y, w, h]`), clear of the creative
/// tabs on its right.
fn inventory_button(panel: [f32; 4]) -> [f32; 4] {
    [panel[0] - 44.0, panel[1] + 4.0, 40.0, 18.0]
}

/// The survival and creative inventory screens, where the Atlas button sits.
pub fn is_inventory(id: &str) -> bool {
    id == "inventory" || id.starts_with("creative")
}

pub fn inventory_button_hit(panel: [f32; 4], at: [f32; 2]) -> bool {
    let r = inventory_button(panel);
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

pub fn draw_inventory_button(host: &dyn ClientHost, draw: &mut dyn DrawContext, panel: [f32; 4], mouse: [f32; 2]) {
    let _ = host;
    let r = inventory_button(panel);
    let _ = draw.widget_button(r, &Text::literal("Atlas"), true, inventory_button_hit(panel, mouse));
}

impl Client {
    /// The server offers Atlas Records to merge: open the screen with the dialog.
    pub fn offer_merge(&self, offer: net::OpenMerge) {
        *self.offer.lock().unwrap() = Some(offer);
        *self.open.lock().unwrap() = true;
    }

    pub fn request_open(&self) {
        *self.open.lock().unwrap() = true;
    }

    /// The client tick: open or close the screen as asked.
    pub fn tick(&self, host: &mut dyn ClientHost) {
        if std::mem::take(&mut *self.close.lock().unwrap()) {
            host.mod_screen_close(SCREEN);
        }
        if host.consume_click(crate::MOD_ID, KEY) && host.mod_screen().is_none() && host.playing()
        {
            *self.open.lock().unwrap() = true;
        }
        if std::mem::take(&mut *self.open.lock().unwrap()) {
            if host.mod_screen() != Some(SCREEN) {
                host.close_screen();
                *self.screen.lock().unwrap() = None;
                if host.mod_screen_open(SCREEN) {
                    map::refresh_details();
                    net::request_map(host);
                }
            }
        }
        want_base(host);
        net::flush(host);
    }

    pub fn render(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        if host.mod_screen() != Some(SCREEN) {
            return;
        }
        let [width, height] = draw.size();
        let mut guard = self.screen.lock().unwrap();
        let screen = guard.get_or_insert_with(|| Screen::new(width, height));
        if screen.width != width || screen.height != height {
            *screen = Screen::new(width, height);
        }
        if let Some(offer) = self.offer.lock().unwrap().take() {
            screen.merge = Some(MergeDialog {
                offer,
                take: 0,
                keep_duplicates: false,
            });
            screen.ghost = None;
            screen.selected = None;
            screen.picked = None;
            screen.confirming = false;
        }
        screen.layout();
        draw_screen(host, draw, screen, mouse);
        screen.save_view();
    }

    fn with<R>(&self, host: &dyn ClientHost, f: impl FnOnce(&mut Screen) -> R) -> Option<R> {
        if host.mod_screen() != Some(SCREEN) {
            return None;
        }
        self.screen.lock().unwrap().as_mut().map(f)
    }

    pub fn mouse_pressed(&self, host: &dyn ClientHost, at: [f32; 2], button: i32, mods: u32) -> Flow {
        let out = self.with(host, |s| {
            // The panel keeps every press on it, and the name field its focus.
            if let Some(r) = s.picker.filter(|r| icons::inside(*r, at)) {
                if button == 0
                    && let Some(pick) = icons::pick_at(r, at)
                {
                    restyle(s, pick);
                }
                return Flow::Cancel;
            }
            if button == 0 && !s.confirming && s.merge.is_none() && toggle_hit(host, s.width, s.height, at) {
                return Flow::Cancel;
            }
            if button == 0 && !s.confirming && s.merge.is_none() && chip_hit(s.width, s.height, at) {
                return Flow::Cancel;
            }
            if button == 0 && !s.confirming && s.merge.is_none() && lod_hit(s.width, s.height, at) {
                set_lod(s.width, s.height, at);
                s.drag = Some(Drag::Lod);
                return Flow::Cancel;
            }
            let outcome = s.widgets.mouse_pressed(host, at, button, mods);
            if outcome.handled() {
                self.act(host, s, outcome);
                return Flow::Cancel;
            }
            // The middle button pans (the right one too).
            if (button == 2 || button == 1) && !s.confirming && s.merge.is_none() {
                s.press = Some(at);
                s.moved = true;
                s.drag = Some(Drag::Pan);
                return Flow::Cancel;
            }
            if button == 0 && !s.confirming && s.merge.is_none() && at[1] < s.height - BAND_H {
                s.press = Some(at);
                s.moved = false;
                let ring = map::ring();
                s.drag = Some(match (ring, s.camera) {
                    (Some(ring), Some(cam)) => match band_at(&ring, &cam, s.spin, at) {
                        Some(pos) => {
                            s.grab = ring.angle(pos[0] as f32 + 0.5) + s.spin;
                            Drag::Band
                        }
                        None => Drag::View,
                    },
                    _ => Drag::View,
                });
                return Flow::Cancel;
            }
            Flow::Continue
        });
        out.unwrap_or(Flow::Continue)
    }

    pub fn mouse_released(&self, host: &dyn ClientHost, at: [f32; 2], button: i32) -> Flow {
        let out = self.with(host, |s| {
            let outcome = s.widgets.mouse_released(button);
            if (button == 2 || button == 1) && s.drag == Some(Drag::Pan) {
                s.press = None;
                s.drag = None;
                return Flow::Cancel;
            }
            if button == 0 && s.drag == Some(Drag::Lod) {
                crate::settings::keep(host);
                s.drag = None;
                return Flow::Cancel;
            }
            if button == 0 && s.press.take().is_some() {
                s.drag = None;
                if !s.moved {
                    click(host, s, at);
                }
                return Flow::Cancel;
            }
            if outcome.handled() { Flow::Cancel } else { Flow::Continue }
        });
        out.unwrap_or(Flow::Continue)
    }

    pub fn mouse_dragged(&self, host: &dyn ClientHost, at: [f32; 2], button: i32, delta: [f32; 2]) -> Flow {
        let out = self.with(host, |s| {
            let outcome = s.widgets.mouse_dragged(host, at, button);
            if outcome.handled() {
                return Flow::Cancel;
            }
            let Some(drag) = s.drag else {
                return Flow::Continue;
            };
            if drag == Drag::Lod {
                // The slider follows the pointer from the press on.
                set_lod(s.width, s.height, at);
                return Flow::Cancel;
            }
            if let Some(p) = s.press
                && ((at[0] - p[0]).abs() + (at[1] - p[1]).abs()) > 3.0
            {
                s.moved = true;
            }
            if !s.moved {
                return Flow::Cancel;
            }
            match drag {
                Drag::Lod => {}
                Drag::Pan => {
                    // In blocks, so zooming out afterwards stays round what was panned to.
                    let scale = s.camera.map_or(1.0, |c| c.scale).max(1e-6);
                    s.pan[0] += delta[0] / scale;
                    s.pan[1] += delta[1] / scale;
                }
                Drag::View => {
                    s.yaw = (s.yaw + delta[0] * 0.4).rem_euclid(360.0);
                    s.pitch = (s.pitch + delta[1] * 0.4).clamp(-89.0, 89.0);
                }
                Drag::Band => {
                    if let (Some(ring), Some(cam)) = (map::ring(), s.camera) {
                        // The band follows the pointer: the drag's part along the band's direction
                        // on screen where it was taken hold of, however the ring is turned.
                        let (r, z) = (ring.radius(), ring.center_z());
                        let eps = 1e-3;
                        let p0 = cam.project(ring.polar(s.grab, r, z));
                        let p1 = cam.project(ring.polar(s.grab + eps, r, z));
                        let t = [(p1[0] - p0[0]) / eps, (p1[1] - p0[1]) / eps];
                        let len2 = t[0] * t[0] + t[1] * t[1];
                        if len2 > 1e-6 {
                            let d = (delta[0] * t[0] + delta[1] * t[1]) / len2;
                            s.spin = (s.spin + d).rem_euclid(TAU);
                            s.grab += d;
                        }
                    }
                }
            }
            Flow::Cancel
        });
        out.unwrap_or(Flow::Continue)
    }

    pub fn mouse_scrolled(&self, host: &dyn ClientHost, scroll: [f64; 2]) -> Flow {
        let out = self.with(host, |s| {
            s.zoom = (s.zoom + scroll[1] as f32 * 0.08).clamp(0.0, view::MAX_ZOOM);
            Flow::Cancel
        });
        out.unwrap_or(Flow::Continue)
    }

    pub fn key_pressed(&self, host: &dyn ClientHost, key: &str, mods: u32) -> Flow {
        let out = self.with(host, |s| {
            let outcome = s.widgets.key_pressed(host, key, mods);
            if outcome.handled() {
                name_changed(s);
                return Flow::Cancel;
            }
            Flow::Continue
        });
        out.unwrap_or(Flow::Continue)
    }

    pub fn char_typed(&self, host: &dyn ClientHost, c: char) -> Flow {
        let out = self.with(host, |s| {
            let outcome = s.widgets.char_typed(host, c);
            if outcome.handled() {
                name_changed(s);
                return Flow::Cancel;
            }
            Flow::Continue
        });
        out.unwrap_or(Flow::Continue)
    }

    /// A button was pressed.
    fn act(&self, host: &dyn ClientHost, s: &mut Screen, outcome: Outcome) {
        let Outcome::Pressed(id) = outcome else {
            return;
        };
        if id == s.exit {
            *self.close.lock().unwrap() = true;
        } else if id == s.find {
            find_self(host, s);
        } else if id == s.reset {
            match s.selected.or(s.picked) {
                Some(id) => hud::track((hud::tracked() != Some(id)).then_some(id)),
                None => s.reset_view(),
            }
        } else if id == s.add {
            if s.selected.is_some() {
                s.confirming = true;
            } else if let Some(pos) = player_block(host) {
                s.picked = None;
                s.ghost = Some(Ghost { pos, style: Style::default() });
                set_name(host, s, "");
            }
        } else if id == s.confirm_yes {
            if let Some(id) = s.selected.take() {
                markers::client_remove(id);
            }
            s.confirming = false;
        } else if id == s.confirm_no {
            s.confirming = false;
        } else if id == s.unlink {
            net::REQUESTS.lock().unwrap().push(net::Request::Unlink);
        } else if id == s.take {
            if let Some(d) = s.merge.as_mut() {
                d.take = (d.take + 1) % 4;
            }
        } else if id == s.duplicates {
            if let Some(d) = s.merge.as_mut() {
                d.keep_duplicates = !d.keep_duplicates;
            }
        } else if id == s.do_merge {
            if let Some(d) = s.merge.take() {
                net::REQUESTS.lock().unwrap().push(net::Request::Merge(net::MergeChoice {
                    records: d.offer.records,
                    take: d.take,
                    keep_duplicates: d.keep_duplicates,
                }));
            }
        } else if id == s.no_merge {
            s.merge = None;
        }
        s.layout();
    }
}

fn set_name(host: &dyn ClientHost, s: &mut Screen, name: &str) {
    if let Some(f) = s.widgets.text_field_mut(s.name) {
        f.set_value(name);
    }
    s.widgets.set_focus(host, Some(s.name));
}

/// The name field changed: rename the selected marker or, at the first letter typed for a new
/// one, place it (it is then selected, so further typing renames it).
fn name_changed(s: &mut Screen) {
    let Some(name) = s.widgets.text_field(s.name).map(|f| f.value().to_owned()) else {
        return;
    };
    if let Some(id) = s.selected {
        markers::client_rename(id, &name);
    } else if !name.trim().is_empty()
        && let Some(ghost) = s.ghost.take()
    {
        s.selected = Some(markers::client_place(ghost.pos, &name, ghost.style));
        s.layout();
    }
}

/// The icon and colour of the marker being made or edited.
fn style_of(s: &Screen) -> Option<Style> {
    match (&s.ghost, s.selected) {
        (Some(g), _) => Some(g.style),
        (None, Some(id)) => markers::client_marker(id).map(|m| m.style),
        _ => None,
    }
}

/// An icon or a colour was chosen for the marker being made or edited.
fn restyle(s: &mut Screen, pick: Pick) {
    let Some(mut style) = style_of(s) else { return };
    match pick {
        Pick::Icon(icon) => style.icon = icon,
        Pick::Colour(colour) => style.colour = colour,
    }
    if let Some(g) = s.ghost.as_mut() {
        g.style = style;
    } else if let Some(id) = s.selected {
        markers::client_restyle(id, style);
    }
}

/// A click that didn't drag: select a marker, or start one on the band.
fn click(host: &dyn ClientHost, s: &mut Screen, at: [f32; 2]) {
    let (Some(ring), Some(cam)) = (map::ring(), s.camera) else {
        return;
    };
    // A placed marker under the pointer? The last drawn is on top.
    for m in markers::client_markers().into_iter().rev().filter(visible) {
        if let Some(p) = marker_screen(&ring, &cam, s.spin, m.pos)
            && icons::inside(icons::pin_box(p), at)
        {
            s.ghost = None;
            // A structure's marker can't be edited.
            s.selected = (!m.auto).then_some(m.id);
            s.picked = m.auto.then_some(m.id);
            s.confirming = false;
            set_name(host, s, &m.name);
            s.layout();
            return;
        }
    }
    s.picked = None;
    if let Some(mut pos) = band_at(&ring, &cam, s.spin, at) {
        // The copy of that column nearest the player, as their coordinates show it.
        if let Some(p) = player_pos(host) {
            let c = ring.circumference as i32;
            let k = ((p[0] as f32 - pos[0] as f32) / c as f32).round() as i32;
            pos[0] += k * c;
        }
        s.selected = None;
        s.ghost = Some(Ghost { pos, style: Style::default() });
        set_name(host, s, "");
    } else {
        s.ghost = None;
        s.selected = None;
    }
    s.layout();
}

/// The block on the band under GUI point `at`, if the band is there: the nearest drawn column whose
/// top lies within a few pixels.
fn band_at(ring: &Ring, cam: &Camera, spin: f32, at: [f32; 2]) -> Option<[i32; 3]> {
    let grid = map::grid();
    let step = 16.0f32;
    let mut best: Option<(f32, [i32; 3], f32)> = None;
    let n = (ring.circumference / step) as i32;
    let rows = ((ring.max_z - ring.min_z + 1.0) / step).ceil() as i32;
    for i in 0..n {
        let x = i as f32 * step + step / 2.0;
        let a = ring.angle(x) + spin;
        if !cam.inner_faces_viewer(a) {
            continue;
        }
        for j in 0..rows {
            let z = ring.min_z + j as f32 * step + step / 2.0;
            let y = grid.as_ref().map_or(64.0, |g| g.height_at(x, z) as f32);
            let p = cam.project(ring.point(x, y, z, spin));
            let d = (p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2);
            let reach = (cam.scale * step).max(4.0);
            if d < reach * reach && best.is_none_or(|(bd, _, bz)| d < bd || (d == bd && p[2] > bz)) {
                best = Some((d, [x as i32, y as i32, z as i32], p[2]));
            }
        }
    }
    let (_, mut pos, _) = best?;
    // Refine within the cell to the column under the pointer.
    let mut fine = f32::MAX;
    let base = pos;
    for dx in -8..8 {
        for dz in -8..8 {
            let x = (base[0] + dx) as f32 + 0.5;
            let z = (base[2] + dz) as f32 + 0.5;
            if z < ring.min_z || z > ring.max_z {
                continue;
            }
            let y = grid.as_ref().map_or(64.0, |g| g.height_at(x, z) as f32);
            let p = cam.project(ring.point(x, y, z, spin));
            let d = (p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2);
            if d < fine {
                fine = d;
                pos = [base[0] + dx, y as i32, base[2] + dz];
            }
        }
    }
    pos[0] = pos[0].rem_euclid(ring.circumference as i32);
    Some(pos)
}

/// A marker's spot on the screen, when its side of the band faces the viewer.
fn marker_screen(ring: &Ring, cam: &Camera, spin: f32, pos: [i32; 3]) -> Option<[f32; 2]> {
    let x = pos[0] as f32 + 0.5;
    let p = cam.project(ring.point(x, pos[1] as f32 + 1.0, pos[2] as f32 + 0.5, spin));
    Some([p[0], p[1]])
}

/// Whether the band at world X faces the viewer (else a marker there is behind the ring's hull,
/// and drawn fainter).
fn facing(ring: &Ring, cam: &Camera, spin: f32, x: f32) -> bool {
    cam.inner_faces_viewer(ring.angle(x) + spin)
}

/// What the screen's corner checkboxes show.
pub static SHOW_MARKERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static SHOW_PLAYER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static SHOW_BIOMES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The kinds of structure hidden: a bit for each of `found::KINDS`.
static HIDDEN_KINDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn kind_hidden(kind: usize) -> bool {
    HIDDEN_KINDS.load(std::sync::atomic::Ordering::Relaxed) >> kind & 1 == 1
}

/// Whether the checkboxes and the structure buttons let a marker show.
fn visible(m: &markers::Marker) -> bool {
    SHOW_MARKERS.load(std::sync::atomic::Ordering::Relaxed)
        && !(m.auto && kind_hidden(found::kind_of_style(m.style)))
}

/// The buttons that show or hide a kind of structure, up the right side from the band: one for each
/// kind the player has found.
fn chips(w: f32, h: f32) -> Vec<([f32; 4], usize)> {
    let mut kinds: Vec<usize> = markers::client_markers()
        .iter()
        .filter(|m| m.auto)
        .map(|m| found::kind_of_style(m.style))
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    let bottom = h - BAND_H - 4.0 - kinds.len() as f32 * icons::CHIP;
    kinds
        .into_iter()
        .enumerate()
        .map(|(i, k)| {
            let y = bottom + i as f32 * icons::CHIP;
            ([w - icons::CHIP - 4.0, y, icons::CHIP, icons::CHIP], k)
        })
        .collect()
}

/// A click on one of the structure buttons flips it.
fn chip_hit(w: f32, h: f32, at: [f32; 2]) -> bool {
    let hit = chips(w, h).into_iter().find(|(r, _)| icons::inside(*r, at));
    if let Some((_, kind)) = hit {
        HIDDEN_KINDS.fetch_xor(1 << kind, std::sync::atomic::Ordering::Relaxed);
    }
    hit.is_some()
}

fn draw_chips(draw: &mut dyn DrawContext, w: f32, h: f32, mouse: [f32; 2]) {
    let mut mesh = Mesh::new();
    let mut hint = None;
    for (r, kind) in chips(w, h) {
        let hover = icons::inside(r, mouse);
        icons::chip_mesh(&mut mesh, r, found::KINDS[kind].style(), !kind_hidden(kind), hover);
        if hover {
            hint = Some((r, kind));
        }
    }
    draw.triangles(&mesh);
    if let Some((r, kind)) = hint {
        let state = if kind_hidden(kind) { "hidden" } else { "shown" };
        let line = format!("{}: {state}", found::KINDS[kind].label);
        let tw = draw.text_width(&line);
        draw.fill([r[0] - tw - 9.0, r[1], tw + 6.0, r[3]], 0xD0000000);
        draw.text(&line, [r[0] - tw - 6.0, r[1] + 3.0], 0xFFFFFFFF, false);
    }
}

/// From one checkbox down to the next, and how wide one is with its label.
const TOGGLE_H: f32 = 10.0;
const TOGGLE_W: f32 = 58.0;

/// The three checkboxes in the band's right corner: their boxes and labels.
fn toggle_rects(w: f32, h: f32) -> [([f32; 4], &'static str, &'static std::sync::atomic::AtomicBool); 3] {
    let x = w - 62.0;
    let y = h - BAND_H + 2.0;
    [
        ([x, y, 7.0, 7.0], "Markers", &SHOW_MARKERS),
        ([x, y + TOGGLE_H, 7.0, 7.0], "Player", &SHOW_PLAYER),
        ([x, y + 2.0 * TOGGLE_H, 7.0, 7.0], "Biomes", &SHOW_BIOMES),
    ]
}

/// Where a checkbox takes a click: its box and label.
fn toggle_area(r: [f32; 4]) -> [f32; 4] {
    [r[0] - 1.0, r[1] - 1.0, TOGGLE_W, TOGGLE_H]
}

fn draw_toggles(draw: &mut dyn DrawContext, w: f32, h: f32, mouse: [f32; 2]) {
    use std::sync::atomic::Ordering;
    for (r, label, flag) in toggle_rects(w, h) {
        let hover = icons::inside(toggle_area(r), mouse);
        draw.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], if hover { 0xFFFFFFFF } else { 0xFF404048 });
        draw.fill(r, 0xFF16161A);
        if flag.load(Ordering::Relaxed) {
            draw.fill([r[0] + 2.0, r[1] + 2.0, r[2] - 4.0, r[3] - 4.0], 0xFF7FE8A0);
        }
        draw.text(label, [r[0] + 11.0, r[1]], 0xFF202024, false);
    }
}

/// A click on a corner checkbox (its box or label) flips it.
fn toggle_hit(host: &dyn ClientHost, w: f32, h: f32, at: [f32; 2]) -> bool {
    use std::sync::atomic::Ordering;
    for (r, _, flag) in toggle_rects(w, h) {
        if icons::inside(toggle_area(r), at) {
            flag.fetch_xor(true, Ordering::Relaxed);
            crate::settings::keep(host);
            return true;
        }
    }
    false
}

fn player_pos(host: &dyn ClientHost) -> Option<[f64; 3]> {
    host.local_player()?.entity().position(host)
}

fn player_block(host: &dyn ClientHost) -> Option<[i32; 3]> {
    let p = player_pos(host)?;
    Some([p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32])
}

/// Turn the band so the player's spot faces the viewer, zoomed in.
fn find_self(host: &dyn ClientHost, s: &mut Screen) {
    let (Some(ring), Some(pos)) = (map::ring(), player_block(host)) else {
        return;
    };
    s.zoom = 1.0;
    s.aim();
    s.spin = (s.focus - ring.angle(pos[0] as f32 + 0.5)).rem_euclid(TAU);
}

/// What the kept faces were built for.
#[derive(Clone, Copy, PartialEq)]
struct DrawKey {
    view: [f32; 9],
    lod: i32,
    map: u64,
}

/// One coloured face of the picture.
struct Face {
    corners: [[f32; 3]; 4],
    argb: u32,
    /// Where it is round the ring, for sorting into scenes.
    angle: f32,
    sprite: &'static str,
    uv: [[f32; 2]; 4],
}

impl Face {
    /// A face of one colour.
    fn plain(corners: [[f32; 3]; 4], argb: u32, angle: f32) -> Self {
        Self {
            corners,
            argb,
            angle,
            sprite: SPRITE,
            uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        }
    }
}

pub(super) fn shade(argb: u32, f: f32) -> u32 {
    let c = |s: u32| ((((argb >> s) & 0xFF) as f32 * f).clamp(0.0, 255.0) as u32) << s;
    (argb & 0xFF00_0000) | c(16) | c(8) | c(0)
}

/// The ring's faces for this view: the hull, the walls (a panelled texture over them, so they read
/// as detailed as the real wall without a face per block) and the band's columns at a step fit for
/// the zoom.
fn faces(ring: &Ring, cam: &Camera, spin: f32, terrain: &map::Terrain, cell: i32) -> Vec<Face> {
    let mut out = Vec::new();
    let r = ring.radius();
    let c = ring.circumference;
    // Column step: about a GUI pixel and a half, never finer than the map's cells.
    // The cells this level draws at, but no finer than the tiles that have arrived.
    let cell = cell.max(terrain.cell.min(map::CELL)) as f32;
    let target = target_px();
    let px = cam.scale * cell;
    let step_x = (cell * (target / px).max(1.0).log2().ceil().exp2()).min(c / 256.0);
    let z0 = ring.min_z;
    let z1 = ring.max_z + 1.0;
    let width = z1 - z0;
    let px_z = cam.scale * cell * view::Z_SCALE;
    let step_z = (cell * (target / px_z).max(1.0).log2().ceil().exp2()).min(width / 4.0);
    let n = (c / step_x).round().max(8.0) as usize;
    // Rows across the band: each wall gets rows of its own, so its top and inner face show at
    // every zoom, even where a row is wider than the wall.
    let t = ring.thickness.min(width / 2.0);
    let mut bands: Vec<(f32, f32)> = Vec::new();
    for (lo, hi) in [(z0, z0 + t), (z0 + t, z1 - t), (z1 - t, z1)] {
        let k = ((hi - lo) / step_z).ceil().max(1.0) as usize;
        let d = (hi - lo) / k as f32;
        if hi - lo > 0.01 {
            bands.extend((0..k).map(|i| (lo + i as f32 * d, lo + (i + 1) as f32 * d)));
        }
    }
    // The walls stand at their full height: finer samples of their ragged tops read as stripes.
    let wall_y = ring.wall_top - 1.0;
    let in_wall = |z: f32| z < z0 + ring.thickness || z > z1 - ring.thickness;
    let height = |x: f32, z: f32| if in_wall(z) { wall_y } else { terrain.height_at(x, z) };
    let colour = |x: f32, z: f32| terrain.colour_at(x, z);
    // Only what can be on screen: a point's picture within a margin of the box (as big as the
    // band's width and the walls' height drawn, so nothing at the edges goes missing).
    let reach = ((z1 - z0) * view::Z_SCALE + view::HULL_DEPTH + ring.wall_top - view::FLOOR_Y)
        * cam.scale
        + 16.0;
    let on_screen = |p: [f32; 3], m: f32| {
        let q = cam.project(p);
        q[0] > cam.rect[0] - m && q[0] < cam.rect[2] + m && q[1] > cam.rect[1] - m && q[1] < cam.rect[3] + m
    };
    let ro = r + view::HULL_DEPTH;
    let radius_of = |y: f32| r - (y + 1.0 - view::FLOOR_Y);
    // The wall and hull textures' tile, in blocks each way: one texel about a GUI pixel at the
    // closest zoom, and the same size at every zoom so the bricks never jump scale.
    let close = (cam.rect[2] - cam.rect[0]).max(1.0) / (c * view::CLOSE_FRACTION);
    let tile = (WALL_TEXELS / close)
        .log2()
        .round()
        .exp2()
        .clamp(128.0, 16384.0)
        .max(step_x);
    let r_top = radius_of(ring.wall_top - 1.0);
    let u_of = |x: f32| {
        let u0 = x.rem_euclid(tile) / tile;
        (u0, (u0 + step_x / tile).min(1.0))
    };
    // A wall face from radius `hi` (higher up) down to `lo`, cut where the texture repeats.
    let strip = |out: &mut Vec<Face>, a0: f32, a1: f32, hi: f32, lo: f32, z: f32, uv: (f32, f32), argb: u32, mid: f32| {
        let (u0, u1) = uv;
        let mut top = hi;
        while top < lo - 0.01 {
            let k = ((top - r_top) / tile).floor();
            let edge = (r_top + (k + 1.0) * tile).min(lo);
            let va = ((top - r_top) / tile - k).clamp(0.0, 1.0);
            let vb = ((edge - r_top) / tile - k).clamp(0.0, 1.0);
            out.push(Face {
                corners: [
                    ring.polar(a0, top, z),
                    ring.polar(a1, top, z),
                    ring.polar(a1, edge, z),
                    ring.polar(a0, edge, z),
                ],
                argb,
                angle: mid,
                sprite: WALL_SPRITE,
                uv: [[u0, va], [u1, va], [u1, vb], [u0, vb]],
            });
            top = edge;
        }
    };
    let is_wall = |z: f32| z < z0 + ring.thickness || z > z1 - ring.thickness;
    // Faces turned away from the viewer are hidden behind others: left out.
    let v = cam.to_viewer();
    let faces_me = |n: [f32; 3]| n[0] * v[0] + n[1] * v[1] + n[2] * v[2] > 0.0;
    for i in 0..n {
        let xa = i as f32 * step_x;
        let xb = xa + step_x;
        let a0 = ring.angle(xa) + spin;
        let a1 = ring.angle(xb) + spin;
        let mid = (a0 + a1) / 2.0;
        // Every column whose picture can reach the screen, wherever the view is panned to.
        if !on_screen(ring.polar(mid, r, ring.center_z()), reach) {
            continue;
        }
        let (u0, u1) = u_of(xa);
        // Hull: the outer face, plated, in tiles as big on screen as the walls' (across the band
        // the picture is Z_SCALE wider), cut where the texture repeats.
        let tile_z = tile / view::Z_SCALE;
        let mut za = if faces_me([mid.cos(), mid.sin(), 0.0]) { z0 } else { z1 };
        while za < z1 - 0.01 {
            let k = ((za - z0) / tile_z).floor();
            let zb = (z0 + (k + 1.0) * tile_z).min(z1);
            let va = ((za - z0) / tile_z - k).clamp(0.0, 1.0);
            let vb = ((zb - z0) / tile_z - k).clamp(0.0, 1.0);
            out.push(Face {
                corners: [
                    ring.polar(a0, ro, za),
                    ring.polar(a1, ro, za),
                    ring.polar(a1, ro, zb),
                    ring.polar(a0, ro, zb),
                ],
                argb: 0xFFFFFFFF,
                angle: mid,
                sprite: HULL_SPRITE,
                uv: [[u0, va], [u1, va], [u1, vb], [u0, vb]],
            });
            za = zb;
        }
        let xc = xa + step_x / 2.0;
        // The walls' outer faces: from the hull up to the edge column's top.
        let edge = |(a, b): (f32, f32)| (a + b) / 2.0;
        for (z, zc, nz) in [(z0, edge(bands[0]), -1.0), (z1, edge(bands[bands.len() - 1]), 1.0)] {
            if !faces_me([0.0, 0.0, nz]) {
                continue;
            }
            let top = radius_of(height(xc, zc));
            strip(&mut out, a0, a1, top, ro, z, (u0, u1), 0xFFC8C8CC, mid);
        }
        if !cam.inner_faces_viewer(mid) {
            continue;
        }
        // Tops of the same height and colour one after another across the band: one face.
        let mut run: Option<(f32, f32, f32, u32)> = None;
        let flush = |out: &mut Vec<Face>, run: &mut Option<(f32, f32, f32, u32)>| {
            if let Some((za, zb, ry, argb)) = run.take() {
                out.push(Face::plain(
                    [
                        ring.polar(a0, ry, za),
                        ring.polar(a1, ry, za),
                        ring.polar(a1, ry, zb),
                        ring.polar(a0, ry, zb),
                    ],
                    argb,
                    mid,
                ));
            }
        };
        for j in 0..bands.len() {
            let (za, zb) = bands[j];
            let zc = (za + zb) / 2.0;
            let prev = j.checked_sub(1).map(|i| edge(bands[i]));
            let next = bands.get(j + 1).map(|&b| edge(b));
            let y = height(xc, zc);
            let ry = radius_of(y);
            // Wall too: a cell just inside the wall that stands at its height (the real wall reaches
            // a little past `thickness`), drawn as wall rather than in its blocks' map colours.
            let near_wall = zc < z0 + ring.thickness + 16.0 || zc > z1 - ring.thickness - 16.0;
            let wall = is_wall(zc) || (near_wall && y >= wall_y - 4.0);
            let rise_max = if wall { ring.wall_top - view::FLOOR_Y } else { 64.0 };
            let m = ((step_x + (zb - za) * view::Z_SCALE) + rise_max) * cam.scale + 8.0;
            if !on_screen(ring.polar(mid, ry, zc), m) {
                continue;
            }
            let argb = colour(xc, zc);
            if wall {
                flush(&mut out, &mut run);
            }
            let top_face = if wall {
                // A wall's top: the wall's blocks seen from above, courses along the ring, at the
                // wall face's scale (across the band the picture is Z_SCALE wider).
                let tile_z = tile / view::Z_SCALE;
                let across = |z: f32| ((z - z0).rem_euclid(tile_z)) / tile_z;
                let va = across(za);
                let vb = (va + (zb - za) / tile_z).min(1.0);
                let (tu0, tu1) = (u0, u1);
                Some(Face {
                    corners: [
                        ring.polar(a0, ry, za),
                        ring.polar(a1, ry, za),
                        ring.polar(a1, ry, zb),
                        ring.polar(a0, ry, zb),
                    ],
                    argb: 0xFFC4C4CA,
                    angle: mid,
                    sprite: WALL_TOP_SPRITE,
                    uv: [[tu0, va], [tu1.min(1.0), va], [tu1.min(1.0), vb], [tu0, vb]],
                })
            } else {
                // Hill shading: lighter where the ground rises from its neighbours, darker where it
                // falls, as a map's relief reads.
                let rise = y - height(xc - step_x, zc) + (y - height(xc, prev.unwrap_or(zc))) * 0.5;
                let shaded = shade(argb, 1.0 + (rise * 0.035).clamp(-0.28, 0.22));
                match run.as_mut() {
                    Some(r) if r.1 == za && r.2 == ry && r.3 == shaded => r.1 = zb,
                    _ => {
                        flush(&mut out, &mut run);
                        run = Some((za, zb, ry, shaded));
                    }
                }
                None
            };
            if let Some(f) = top_face {
                out.push(f);
            }
            // Sides where the next column along X or Z is lower.
            for (xn, a, dir) in [(xc + step_x, a1, 1.0), (xc - step_x, a0, -1.0)] {
                if !faces_me([-a.sin() * dir, a.cos() * dir, 0.0]) {
                    continue;
                }
                let yn = height(xn, zc);
                if yn < y {
                    let rn = radius_of(yn);
                    out.push(Face::plain(
                        [
                            ring.polar(a, ry, za),
                            ring.polar(a, ry, zb),
                            ring.polar(a, rn, zb),
                            ring.polar(a, rn, za),
                        ],
                        // A crumbled wall's steps in the wall's own grey, not its blocks' map colours.
                        if wall { 0xFF3A3A42 } else { shade(argb, 0.7) },
                        mid,
                    ));
                }
            }
            for (zn, ze, nz) in [(next, zb, 1.0), (prev, za, -1.0)] {
                let Some(zn) = zn else {
                    continue;
                };
                if !faces_me([0.0, 0.0, nz]) {
                    continue;
                }
                let yz = height(xc, zn);
                if yz < y {
                    let rn = radius_of(yz);
                    let corners = [
                        ring.polar(a0, ry, ze),
                        ring.polar(a1, ry, ze),
                        ring.polar(a1, rn, ze),
                        ring.polar(a0, rn, ze),
                    ];
                    if wall {
                        // A wall's inner face, over the band: panelled.
                        strip(&mut out, a0, a1, ry, rn, ze, (u0, u1), 0xFFFFFFFF, mid);
                    } else {
                        out.push(Face::plain(corners, shade(argb, 0.82), mid));
                    }
                }
            }
        }
        flush(&mut out, &mut run);
    }
    out
}

/// Pixel-art stars on a far sphere, turned with the view so they drift as the ring turns.
/// The ring's faces as the scene's quads, far to near: each scene has a depth of its own, so a
/// nearer one is drawn over the farther. Each face by its own depth (its middle), so scenes split
/// far to near even where one column spans several of them. The seed preview draws them too.
pub(crate) fn ring_quads(
    ring: &Ring,
    cam: &Camera,
    spin: f32,
    terrain: &map::Terrain,
    cell: i32,
) -> Vec<SceneTexturedQuad> {
    let mut keyed: Vec<(f32, Face)> = faces(ring, cam, spin, terrain, cell)
        .into_iter()
        .map(|f| {
            let m = [0, 1, 2].map(|i| (f.corners[0][i] + f.corners[2][i]) / 2.0);
            (cam.project(m)[2], f)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    keyed
        .into_iter()
        .map(|(_, f)| SceneTexturedQuad::new(f.sprite, f.corners, f.uv, f.argb))
        .collect()
}

/// Draws `ring_quads` in `cam`'s rectangle, a scene per `PER_SCENE` faces.
pub(crate) fn draw_quads(draw: &mut dyn DrawContext, cam: &Camera, quads: &[SceneTexturedQuad]) {
    let view = SceneView::new(cam.center, cam.yaw, cam.pitch, cam.scale);
    let scene = Scene::new(Vec::new());
    for chunk in quads.chunks(PER_SCENE) {
        if let Err(e) = draw.draw_scene_with_quads(cam.rect, &scene, view, chunk) {
            eprintln!("ringworld atlas: ring not drawn: {e:?}");
            break;
        }
    }
}

pub(crate) fn draw_stars(draw: &mut dyn DrawContext, cam: &Camera, w: f32, h: f32) {
    let mut seed: u32 = 0x9E37_79B9;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    let star_cam = Camera {
        center: [0.0; 3],
        scale: w.max(h) * 0.9,
        ..*cam
    };
    for i in 0..900 {
        let u = next() * 2.0 - 1.0;
        let t = next() * TAU;
        let s = (1.0 - u * u).sqrt();
        let p = [s * t.cos(), u, s * t.sin()];
        let q = star_cam.project(p);
        // Only the half of the sky beyond the ring, never between it and the viewer.
        if q[2] > 0.0 {
            continue;
        }
        let (x, y) = (q[0].floor(), q[1].floor());
        if x < 0.0 || y < 0.0 || x > w || y > h {
            continue;
        }
        let colour = if i % 3 == 0 { 0xFFFF7FA8 } else { 0xFF3FA9D8 };
        if i % 9 == 0 {
            draw.fill([x - 2.0, y, 5.0, 1.0], colour);
            draw.fill([x, y - 2.0, 1.0, 5.0], colour);
            draw.fill([x, y, 1.0, 1.0], 0xFFFFFFFF);
        } else {
            draw.fill([x, y, 1.0, 1.0], colour);
        }
    }
}

fn draw_screen(host: &dyn ClientHost, draw: &mut dyn DrawContext, s: &mut Screen, mouse: [f32; 2]) {
    let (w, h) = (s.width, s.height);
    draw.fill([0.0, 0.0, w, h], 0xFF1B1B1B);
    let Some(ring) = map::ring() else {
        let msg = "Waiting for the ring's map...";
        let tw = draw.text_width(msg);
        draw.text(msg, [(w - tw) / 2.0, h / 2.0], 0xFFFFFFFF, true);
        draw_band(host, draw, s, mouse);
        return;
    };
    let cam = s.camera(&ring);
    s.camera = Some(cam);
    draw_stars(draw, &cam, w, h);
    let cell = cell_for(s.zoom);
    want_visible(&ring, &cam, s.spin, cell);
    // The faces only change with the view, the setting or the map: kept between frames.
    let key = DrawKey {
        view: [s.yaw, s.pitch, s.zoom, s.spin, s.focus, s.pan[0], s.pan[1], w, h],
        lod: lod_detail(),
        map: map::version(),
    };
    if s.drawn.as_ref().is_none_or(|d| d.0 != key) {
        let terrain = map::terrain(cell);
        s.drawn = Some((key, ring_quads(&ring, &cam, s.spin, &terrain, cell)));
    }
    draw_quads(draw, &cam, &s.drawn.as_ref().unwrap().1);
    let on = |flag: &std::sync::atomic::AtomicBool| flag.load(std::sync::atomic::Ordering::Relaxed);
    let player = if on(&SHOW_PLAYER) { player_spot(host, &ring, &cam, s.spin) } else { None };
    // Markers off the screen are left out, but for the one being edited.
    let near = |p: [f32; 2]| p[0] > -120.0 && p[0] < w + 120.0 && p[1] > -20.0 && p[1] < h + 180.0;
    let shown: Vec<_> = markers::client_markers()
        .into_iter()
        .filter(visible)
        .filter_map(|m| marker_screen(&ring, &cam, s.spin, m.pos).map(|p| (m, p)))
        .filter(|(m, p)| near(*p) || s.selected == Some(m.id))
        .collect();
    // A structure's name shows only under the pointer: there are too many of them.
    let hovered = shown.iter().rposition(|(_, p)| icons::inside(icons::pin_box(*p), mouse));
    // Labels nearest the bottom first; one that would cover another stands higher.
    let mut order: Vec<usize> = (0..shown.len()).collect();
    order.sort_by(|a, b| shown[*b].1[1].total_cmp(&shown[*a].1[1]));
    let mut taken: Vec<[f32; 4]> = Vec::new();
    let mut placed: Vec<(usize, f32, Tag)> = Vec::new();
    // The marker being made or edited: its spot on the screen and its block.
    let mut editing: Option<([f32; 2], [i32; 3])> = None;
    for i in order {
        let (m, p) = &shown[i];
        if s.selected == Some(m.id) {
            editing = Some((*p, m.pos));
            continue;
        }
        let named = s.picked == Some(m.id) || hud::tracked() == Some(m.id);
        if m.auto && hovered != Some(i) && !named {
            continue;
        }
        let w = 90.0f32;
        let mut lift = 0.0;
        loop {
            let r = [p[0] - w / 2.0, p[1] - icons::PIN_H - 23.0 - lift, w, 24.0];
            if !taken.iter().any(|t| icons::overlaps(r, *t)) || lift > 120.0 {
                taken.push(r);
                break;
            }
            lift += 25.0;
        }
        let mut pos = m.pos;
        // A structure's X is kept as stored: shown as the player's own coordinates count.
        if let Some(own) = player_pos(host).filter(|_| m.auto) {
            pos[0] = crate::structures::in_lap_of(own[0], pos[0], ring.circumference as i32);
        }
        placed.push((i, lift, Tag::new(draw, [p[0], p[1] - lift], &m.name, pos)));
    }
    if let Some(g) = &s.ghost {
        editing = marker_screen(&ring, &cam, s.spin, g.pos).map(|p| (p, g.pos));
    }
    let free = !s.confirming && s.merge.is_none();
    let edit_box = editing.map(|(p, _)| [p[0] - 60.0, p[1] - icons::PIN_H - 28.0, 120.0, icons::PIN_H + 30.0]);
    s.picker = edit_box.filter(|_| free).map(|r| icons::picker_rect(w, h - BAND_H, r));
    if on(&SHOW_BIOMES) {
        // Which names have room on the band only changes with the view: kept between frames, and
        // fitted each frame between what moves.
        let key = (key.view, labels::version());
        if s.names.as_ref().is_none_or(|n| n.0 != key) {
            let area = [0.0, 0.0, w, h - BAND_H];
            let width = |t: &str| draw.text_width(t);
            let names = labels::candidates(&ring, &cam, s.spin, area, &labels::stretches(), width);
            s.names = Some((key, names));
        }
        let names = &s.names.as_ref().unwrap().1;
        if !names.is_empty() {
            let mut taken: Vec<[f32; 4]> = shown.iter().map(|(_, p)| icons::pin_box(*p)).collect();
            for (i, lift, tag) in &placed {
                taken.push(tag.rect);
                let p = shown[*i].1;
                taken.push([p[0].floor(), p[1] - icons::PIN_H - 1.0 - lift, 1.0, *lift]);
            }
            taken.extend(edit_box);
            taken.extend(s.picker);
            taken.extend(player.map(player_box));
            taken.extend(linked_line().map(|line| linked_box(draw, &line)));
            for l in labels::place(names, &taken) {
                draw.fill(l.rect, 0x90000000);
                draw.text(&l.text, [l.rect[0] + labels::MARGIN, l.rect[1] + 2.0], 0xFFF0E0A8, false);
            }
        }
    }
    // The player before the markers, so markers and their names stay readable over the pointer.
    if let Some(p) = player {
        draw_player(host, draw, p);
    }
    let mut pins = Mesh::new();
    for (m, p) in &shown {
        let look = if s.selected.or(s.picked) == Some(m.id) {
            Look::Chosen
        } else if facing(&ring, &cam, s.spin, m.pos[0] as f32 + 0.5) {
            Look::Placed
        } else {
            Look::Behind
        };
        icons::pin_mesh(&mut pins, *p, m.style, look);
    }
    draw.triangles(&pins);
    // Leader lines under every label, then the labels.
    for (i, lift, _) in &placed {
        let p = shown[*i].1;
        if *lift > 0.0 {
            draw.fill([p[0].floor(), p[1] - icons::PIN_H - 1.0 - lift, 1.0, *lift], 0x90FFFFFF);
        }
    }
    for (i, _, tag) in &placed {
        tag.draw(draw, &shown[*i].0.name);
    }
    if let (Some(g), Some((p, _))) = (&s.ghost, editing) {
        let mut pin = Mesh::new();
        icons::pin_mesh(&mut pin, p, g.style, Look::Ghost);
        draw.triangles(&pin);
    }
    if let Some((p, pos)) = editing {
        place_name_field(s, p, pos, draw);
    } else if let Some(f) = s.widgets.text_field_mut(s.name) {
        f.rect = HIDDEN;
    }
    if let (Some(r), Some(style)) = (s.picker, style_of(s)) {
        panel(draw, r);
        let mut mesh = Mesh::new();
        icons::picker_mesh(&mut mesh, r, style, mouse);
        draw.triangles(&mesh);
    }
    draw_chips(draw, w, h, mouse);
    draw_band(host, draw, s, mouse);
}

/// A placed marker's name over its coordinates, above its pin: measured once, so biome names can
/// keep clear of it before it is drawn.
struct Tag {
    rect: [f32; 4],
    /// The middle of its lines.
    x: f32,
    coords: String,
    coords_w: f32,
    /// 0 for a marker without a name.
    name_w: f32,
}

impl Tag {
    /// The label over a pin standing on `p`.
    fn new(draw: &dyn DrawContext, p: [f32; 2], name: &str, pos: [i32; 3]) -> Self {
        let coords = format!("{} {} {}", pos[0], pos[1], pos[2]);
        let coords_w = draw.text_width(&coords);
        let name_w = if name.is_empty() { 0.0 } else { draw.text_width(name) };
        let w = coords_w.max(name_w) + 6.0;
        let h = if name.is_empty() { 12.0 } else { 23.0 };
        let rect = [(p[0] - w / 2.0).floor(), p[1] - icons::PIN_H - h, w.ceil(), h];
        Self { rect, x: p[0], coords, coords_w, name_w }
    }

    fn draw(&self, draw: &mut dyn DrawContext, name: &str) {
        let bottom = self.rect[1] + self.rect[3];
        // A dark backdrop behind both lines.
        draw.fill(self.rect, 0x90000000);
        draw.text(&self.coords, [self.x - self.coords_w / 2.0, bottom - 10.0], 0xFFB8B8C0, false);
        if !name.is_empty() {
            draw.text(name, [self.x - self.name_w / 2.0, bottom - 21.0], 0xFFFFFFFF, false);
        }
    }
}

/// The name field above the marker being made or edited, with its coordinates under it.
fn place_name_field(s: &mut Screen, p: [f32; 2], pos: [i32; 3], draw: &mut dyn DrawContext) {
    let coords = format!("{} {} {}", pos[0], pos[1], pos[2]);
    let cw = draw.text_width(&coords);
    let y = p[1] - icons::PIN_H - 1.0;
    draw.fill([(p[0] - cw / 2.0 - 3.0).floor(), y - 11.0, (cw + 6.0).ceil(), 12.0], 0x90000000);
    draw.text(&coords, [p[0] - cw / 2.0, y - 9.0], 0xFFB8B8C0, false);
    if !s.confirming
        && let Some(f) = s.widgets.text_field_mut(s.name)
    {
        f.rect = [p[0] - 50.0, y - 26.0, 100.0, 14.0];
    }
}

/// The player's spot on the screen.
fn player_spot(host: &dyn ClientHost, ring: &Ring, cam: &Camera, spin: f32) -> Option<[f32; 2]> {
    let pos = player_pos(host)?;
    let p = cam.project(ring.point(pos[0] as f32, pos[1] as f32, pos[2] as f32, spin));
    Some([p[0].floor(), p[1].floor()])
}

/// What `draw_player` covers: the face in its frame, the V and the dot.
fn player_box([px, py]: [f32; 2]) -> [f32; 4] {
    [px - 8.0, py - 31.0, 16.0, 33.0]
}

/// The player's red dot on the band and their face over it, with a V pointing down at it.
fn draw_player(host: &dyn ClientHost, draw: &mut dyn DrawContext, [px, py]: [f32; 2]) {
    draw.fill([px - 1.0, py - 1.0, 3.0, 3.0], 0xFFE02020);
    // The pointer: a face in a frame, a V from it down to the dot.
    let (fw, fy) = (14.0, py - 30.0);
    draw.quad([[px - 4.0, fy + fw], [px + 4.0, fy + fw], [px, py - 3.0], [px, py - 3.0]], 0xFFFFA030);
    draw.fill([px - fw / 2.0 - 1.0, fy - 1.0, fw + 2.0, fw + 2.0], 0xFFFFA030);
    draw.fill([px - fw / 2.0, fy, fw, fw], 0xFF202020);
    if let Some(player) = host.local_player() {
        let rect = [px - fw / 2.0, fy, px + fw / 2.0, fy + fw];
        // The player drawn large, so their head fills the frame.
        // The model's middle sits at the box's middle; its head is 0.72 blocks above that.
        let view = GuiEntityView::new(
            rect,
            fw * 1.8,
            0.72,
            GuiEntityLook::Turned {
                yaw: 0.0,
                pitch: 0.0,
            },
        );
        if let Err(e) = draw.entity(&GuiEntity::Existing(player.entity()), view) {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| eprintln!("ringworld atlas: player face not drawn: {e:?}"));
        }
    }
}

/// A dialog's panel: dark, with a light rim as the game's tooltips have.
fn panel(draw: &mut dyn DrawContext, r: [f32; 4]) {
    draw.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], 0xF0100010);
    draw.fill(r, 0xF0202028);
    draw.fill([r[0], r[1], r[2], 1.0], 0xFF5040A0);
    draw.fill([r[0], r[1] + r[3] - 1.0, r[2], 1.0], 0xFF28207F);
    draw.fill([r[0], r[1], 1.0, r[3]], 0xFF5040A0);
    draw.fill([r[0] + r[2] - 1.0, r[1], 1.0, r[3]], 0xFF28207F);
}

/// The line that says whom the atlas is linked with, when it is.
fn linked_line() -> Option<String> {
    let linked = LINKED.lock().unwrap();
    (linked.len() > 1).then(|| format!("Atlas linked: {}", linked.join(", ")))
}

/// That line's backdrop: over the map's top left corner, clear of the buttons.
fn linked_box(draw: &dyn DrawContext, line: &str) -> [f32; 4] {
    [4.0, 4.0, draw.text_width(line) + 8.0, 13.0]
}

fn draw_band(host: &dyn ClientHost, draw: &mut dyn DrawContext, s: &mut Screen, mouse: [f32; 2]) {
    let (w, h) = (s.width, s.height);
    draw.fill([0.0, h - BAND_H, w, BAND_H], 0x58DCDCE4);
    draw.fill([0.0, h - BAND_H, w, 1.0], 0x90FFFFFF);
    draw_toggles(draw, w, h, mouse);
    draw_lod(draw, w, h, mouse);
    if let Some(line) = linked_line() {
        let r = linked_box(draw, &line);
        draw.fill(r, 0x90000000);
        draw.text(&line, [8.0, 6.0], 0xFF7FE8E8, false);
    }
    if s.confirming {
        draw.fill([0.0, 0.0, w, h - BAND_H], 0x80000000);
        panel(draw, [w / 2.0 - 116.0, h / 2.0 - 30.0, 232.0, 56.0]);
        let msg = "Remove this marker?";
        let tw = draw.text_width(msg);
        draw.text(msg, [(w - tw) / 2.0, h / 2.0 - 20.0], 0xFFFFFFFF, true);
    }
    if let Some(d) = &s.merge {
        let (px, py) = ((w / 2.0).floor() - 110.0, (h - BAND_H) / 2.0 - 30.0);
        draw.fill([0.0, 0.0, w, h - BAND_H], 0x80000000);
        panel(draw, [px - 8.0, py - 26.0, 236.0, 130.0]);
        let title = format!("Atlas Records from {}", d.offer.owner);
        draw.text(&title, [px, py - 18.0], 0xFFFFFFFF, true);
        let info = format!(
            "{} markers ({} structure markers)",
            d.offer.markers, d.offer.structures
        );
        draw.text(&info, [px, py + 4.0], 0xFFC8C8C8, false);
    }
    let _ = s.widgets.draw(draw, host, mouse);
}

/// Ask for the finer tiles of the band the view shows (nearest the middle of the screen first).
fn want_visible(ring: &Ring, cam: &Camera, spin: f32, cell: i32) {
    if cell >= map::CELL {
        return;
    }
    let (_, _, tiles) = map::layout(ring, cell);
    let span = (map::TILE_COLUMNS * cell) as f32;
    let margin = span * cam.scale + 32.0;
    let mid = [(cam.rect[0] + cam.rect[2]) / 2.0, (cam.rect[1] + cam.rect[3]) / 2.0];
    let mut seen: Vec<(f32, i32)> = Vec::new();
    for t in 0..tiles {
        let a = ring.angle((t as f32 + 0.5) * span) + spin;
        if !cam.inner_faces_viewer(a) {
            continue;
        }
        let q = cam.project(ring.polar(a, ring.radius(), ring.center_z()));
        if q[0] > cam.rect[0] - margin
            && q[0] < cam.rect[2] + margin
            && q[1] > cam.rect[1] - margin
            && q[1] < cam.rect[3] + margin
        {
            seen.push(((q[0] - mid[0]).hypot(q[1] - mid[1]), t));
        }
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    let order: Vec<i32> = seen.into_iter().map(|(_, t)| t).collect();
    map::want(cell, &order);
}

/// At LOD Detail above 1 the whole-ring level is finer than the grid the server sends at join:
/// ask for it, round from the player outwards, whether or not the screen is open.
fn want_base(host: &dyn ClientHost) {
    let base = level_cells()[0];
    let Some(ring) = map::ring() else { return };
    if base >= map::CELL {
        return;
    }
    let (_, _, tiles) = map::layout(&ring, base);
    let x = player_pos(host).map_or(0.0, |p| p[0] as f32);
    let first = (ring.x_at(ring.angle(x)) as i32) / base / map::TILE_COLUMNS;
    let order: Vec<i32> = (0..tiles)
        .map(|k| {
            let step = (k + 1) / 2;
            (if k % 2 == 0 { first + step } else { first - step }).rem_euclid(tiles)
        })
        .collect();
    map::want(base, &order);
}

/// The Quality slider: its label above, a track with three stops.
fn lod_rect(w: f32, h: f32) -> [f32; 4] {
    bar(w, h).quality
}

/// Where everything along the bottom goes on a screen `w` by `h`; the checkboxes are `toggle_rects`.
struct Bar {
    exit: [f32; 4],
    unlink: [f32; 4],
    add: [f32; 4],
    find: [f32; 4],
    reset: [f32; 4],
    quality: [f32; 4],
    /// Quality and Unlink stand above the band, for want of room in it.
    above: bool,
}

/// All in the band where it fits: Exit and Unlink left, the three buttons centred, Quality right of them.
/// On a narrower screen (half a split one, a small window, a big GUI scale) Quality and Unlink go above
/// the band's left end, and the three buttons share what Exit and the checkboxes leave.
fn bar(w: f32, h: f32) -> Bar {
    let y = h - BAND_H + (BAND_H - BUTTON_H) / 2.0;
    let mid = (w / 2.0).floor();
    let above = w < 488.0;
    if !above {
        return Bar {
            exit: [8.0, y, 60.0, BUTTON_H],
            unlink: [72.0, y, 54.0, BUTTON_H],
            add: [mid - 110.0, y, 84.0, BUTTON_H],
            find: [mid - 22.0, y, 64.0, BUTTON_H],
            reset: [mid + 46.0, y, 64.0, BUTTON_H],
            quality: [mid + 118.0, h - BAND_H + 14.0, 52.0, 14.0],
            above,
        };
    }
    let (left, right) = (52.0, w - 66.0);
    let all = (right - left).min(220.0);
    let x = (mid - all / 2.0).max(left).min(right - all).floor();
    // Shares of the buttons' own widths, which their labels fit.
    let add = ((all - 8.0) * 0.4).floor();
    let find = ((all - 8.0) * 0.28).floor();
    let reset = all - 8.0 - add - find;
    Bar {
        exit: [8.0, y, 40.0, BUTTON_H],
        unlink: [84.0, h - BAND_H - 24.0, 54.0, BUTTON_H],
        add: [x, y, add, BUTTON_H],
        find: [x + add + 4.0, y, find, BUTTON_H],
        reset: [x + add + find + 8.0, y, reset, BUTTON_H],
        quality: [12.0, h - BAND_H - 18.0, 52.0, 14.0],
        above,
    }
}

fn lod_stop_x(r: [f32; 4], k: i32) -> f32 {
    r[0] + 6.0 + (r[2] - 12.0) * k as f32 / 2.0
}

fn lod_hit(w: f32, h: f32, at: [f32; 2]) -> bool {
    let r = lod_rect(w, h);
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// The stop nearest the pointer becomes the setting.
fn set_lod(w: f32, h: f32, at: [f32; 2]) {
    let r = lod_rect(w, h);
    let k = (0..3)
        .min_by(|a, b| (lod_stop_x(r, *a) - at[0]).abs().total_cmp(&(lod_stop_x(r, *b) - at[0]).abs()))
        .unwrap_or(0);
    LOD_DETAIL.store(k as u8 + 1, std::sync::atomic::Ordering::Relaxed);
}

fn draw_lod(draw: &mut dyn DrawContext, w: f32, h: f32, mouse: [f32; 2]) {
    let r = lod_rect(w, h);
    let hover = lod_hit(w, h, mouse);
    let tw = draw.text_width("Quality");
    let cx = (lod_stop_x(r, 0) + lod_stop_x(r, 2)) / 2.0;
    if bar(w, h).above {
        // On the map, so with the band's colour behind it, laid on thicker to read on any land.
        draw.fill([r[0] - 6.0, r[1] - 13.0, r[2] + 20.0, r[3] + 16.0], 0xC0DCDCE4);
    }
    draw.text("Quality", [(cx - tw / 2.0).round(), r[1] - 10.0], 0xFF202024, false);
    let y = r[1] + r[3] / 2.0;
    let (x0, x1) = (lod_stop_x(r, 0), lod_stop_x(r, 2));
    draw.fill([x0, y - 1.0, x1 - x0, 2.0], 0xFF404048);
    let current = lod_detail() - 1;
    for k in 0..3 {
        let x = lod_stop_x(r, k);
        draw.fill([x - 1.0, y - 3.0, 2.0, 6.0], if k <= current { 0xFF2E7D4F } else { 0xFF404048 });
    }
    let x = lod_stop_x(r, current);
    let edge = if hover { 0xFFFFFFFF } else { 0xFF202024 };
    draw.fill([x - 4.0, y - 6.0, 8.0, 12.0], edge);
    draw.fill([x - 3.0, y - 5.0, 6.0, 10.0], 0xFF7FE8A0);
    let label = format!("{}", current + 1);
    draw.text(&label, [r[0] + r[2] + 2.0, y - 4.0], 0xFF202024, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vanilla never makes a GUI narrower than 320.
    #[test]
    fn nothing_along_the_bottom_overlaps() {
        for w in 320..=1000 {
            let (w, h) = (w as f32, 240.0);
            let b = bar(w, h);
            let checks = toggle_area(toggle_rects(w, h)[0].0);
            let checks = [checks[0], h - BAND_H, w - checks[0], BAND_H];
            // The slider with its label over it and its number behind it.
            let quality = [b.quality[0], b.quality[1] - 10.0, b.quality[2] + 8.0, b.quality[3] + 10.0];
            let all = [b.exit, b.unlink, b.add, b.find, b.reset, quality, checks];
            for (i, p) in all.iter().enumerate() {
                assert!(p[0] >= 0.0 && p[0] + p[2] <= w && p[1] + p[3] <= h, "{w}: {i} off the screen");
                for (j, q) in all.iter().enumerate().skip(i + 1) {
                    let apart = p[0] + p[2] <= q[0]
                        || q[0] + q[2] <= p[0]
                        || p[1] + p[3] <= q[1]
                        || q[1] + q[3] <= p[1];
                    assert!(apart, "{w}: {i} {p:?} and {j} {q:?}");
                }
            }
            // "Remove marker" and "Find self" in the game's font.
            assert!(b.add[2] >= 76.0 && b.find[2] >= 50.0 && b.reset[2] >= 60.0, "{w}: labels");
        }
    }
}
