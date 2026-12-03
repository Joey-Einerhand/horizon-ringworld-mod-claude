//! The Atlas screen (docs/design/Atlas-wireframe*): the ring seen from space, drawn as a scene of
//! coloured faces, with stars behind it, the player's face on their spot, markers, and the button
//! band along the bottom. Opened with the Atlas key (M) or the button on the inventory screen.

use super::map::{self, Grid};
use super::view::{self, Camera, Ring};
use super::{markers, net};
use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{
    ClientHost, DrawContext, Flow, GuiEntity, GuiEntityLook, GuiEntityView, Scene,
    SceneTexturedQuad, SceneView, Text,
};
use std::f32::consts::{PI, TAU};
use std::sync::Mutex;

pub const KEY: &str = "atlas";
const SCREEN: &str = crate::MOD_ID;
/// The sprite every face is drawn with, tinted by its colour.
const SPRITE: &str = "minecraft:block/white_concrete";
/// The walls' panels and the hull's ribs (`assets/ringworld/textures/block/`), laid over them in
/// tiles sized so a texel is about a GUI pixel (`WALL_TEXELS`).
const WALL_SPRITE: &str = "ringworld:block/atlas_wall";
const HULL_SPRITE: &str = "ringworld:block/atlas_hull";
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

/// A marker being made: where it is and its name so far.
struct Ghost {
    pos: [i32; 3],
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
    confirming: bool,
    width: f32,
    height: f32,
    /// The last frame's camera, for clicks.
    camera: Option<Camera>,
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
            confirming: false,
            width,
            height,
            camera: None,
        };
        if let Some(v) = *SAVED_VIEW.lock().unwrap() {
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

    /// The camera back to its standard aim (the zoom and the band's turn stay): the opening turn
    /// zoomed out, nearly face on zoomed in.
    fn reset_view(&mut self) {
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
        let label = if self.ghost.is_some() {
            "Place marker"
        } else if self.selected.is_some() {
            "Remove marker"
        } else {
            "Add marker"
        };
        let (w, h) = (self.width, self.height);
        let y = h - BAND_H + (BAND_H - BUTTON_H) / 2.0;
        let mid = (w / 2.0).floor();
        let show = |shown: bool, rect: [f32; 4]| if shown { rect } else { HIDDEN };
        let c = self.confirming || self.merge.is_some();
        let linked = LINKED.lock().unwrap().len() > 1;
        if let Some(b) = self.widgets.button_mut(self.unlink) {
            b.rect = show(!c && linked, [w - 150.0, y, 60.0, BUTTON_H]);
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
            b.rect = show(!c, [mid - 104.0, y, 100.0, BUTTON_H]);
        }
        if let Some(b) = self.widgets.button_mut(self.find) {
            b.rect = show(!c, [mid + 4.0, y, 100.0, BUTTON_H]);
        }
        if let Some(b) = self.widgets.button_mut(self.reset) {
            b.rect = show(!c, [mid + 108.0, y, 64.0, BUTTON_H]);
        }
        if let Some(b) = self.widgets.button_mut(self.exit) {
            b.rect = show(!c, [8.0, y, 60.0, BUTTON_H]);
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
        view::camera(ring, self.rect(), self.yaw, self.pitch, self.zoom, self.focus, self.pan)
    }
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
                    net::request_map(host);
                }
            }
        }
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
            if button == 0 && !s.confirming && s.merge.is_none() && toggle_hit(s.width, s.height, at) {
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
            if let Some(p) = s.press
                && ((at[0] - p[0]).abs() + (at[1] - p[1]).abs()) > 3.0
            {
                s.moved = true;
            }
            if !s.moved {
                return Flow::Cancel;
            }
            match drag {
                Drag::Pan => {
                    s.pan[0] += delta[0];
                    s.pan[1] += delta[1];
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
            s.zoom = (s.zoom + scroll[1] as f32 * 0.08).clamp(0.0, 1.0);
            Flow::Cancel
        });
        out.unwrap_or(Flow::Continue)
    }

    pub fn key_pressed(&self, host: &dyn ClientHost, key: &str, mods: u32) -> Flow {
        let out = self.with(host, |s| {
            let outcome = s.widgets.key_pressed(host, key, mods);
            if outcome.handled() {
                if let Some(id) = s.selected
                    && let Some(f) = s.widgets.text_field(s.name)
                {
                    rename(id, f.value());
                }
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
                if let Some(id) = s.selected
                    && let Some(f) = s.widgets.text_field(s.name)
                {
                    rename(id, f.value());
                }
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
            s.reset_view();
        } else if id == s.add {
            if let Some(ghost) = s.ghost.take() {
                let name = s
                    .widgets
                    .text_field(s.name)
                    .map(|f| f.value().to_owned())
                    .unwrap_or_default();
                markers::client_place(ghost.pos, &name);
            } else if s.selected.is_some() {
                s.confirming = true;
            } else if let Some(pos) = player_block(host) {
                s.ghost = Some(Ghost { pos });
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

fn rename(id: i64, name: &str) {
    markers::client_rename(id, name);
}

/// A click that didn't drag: select a marker, or start one on the band.
fn click(host: &dyn ClientHost, s: &mut Screen, at: [f32; 2]) {
    let (Some(ring), Some(cam)) = (map::ring(), s.camera) else {
        return;
    };
    // A placed marker under the pointer?
    for m in markers::client_markers() {
        if let Some(p) = marker_screen(&ring, &cam, s.spin, m.pos)
            && (p[0] - at[0]).abs() < 6.0
            && (p[1] - 6.0 - at[1]).abs() < 8.0
        {
            s.ghost = None;
            s.selected = Some(m.id);
            s.confirming = false;
            set_name(host, s, &m.name);
            s.layout();
            return;
        }
    }
    if let Some(mut pos) = band_at(&ring, &cam, s.spin, at) {
        // The copy of that column nearest the player, as their coordinates show it.
        if let Some(p) = player_pos(host) {
            let c = ring.circumference as i32;
            let k = ((p[0] as f32 - pos[0] as f32) / c as f32).round() as i32;
            pos[0] += k * c;
        }
        s.selected = None;
        s.ghost = Some(Ghost { pos });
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
static SHOW_MARKERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static SHOW_PLAYER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The two checkboxes in the band's right corner: their boxes and labels.
fn toggle_rects(w: f32, h: f32) -> [([f32; 4], &'static str, &'static std::sync::atomic::AtomicBool); 2] {
    let x = w - 80.0;
    let y = h - BAND_H + 4.0;
    [
        ([x, y, 9.0, 9.0], "Markers", &SHOW_MARKERS),
        ([x, y + 13.0, 9.0, 9.0], "Player", &SHOW_PLAYER),
    ]
}

fn draw_toggles(draw: &mut dyn DrawContext, w: f32, h: f32, mouse: [f32; 2]) {
    use std::sync::atomic::Ordering;
    for (r, label, flag) in toggle_rects(w, h) {
        let hover = mouse[0] >= r[0] && mouse[0] < r[0] + 70.0 && mouse[1] >= r[1] && mouse[1] < r[1] + r[3];
        draw.fill([r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], if hover { 0xFFFFFFFF } else { 0xFF404048 });
        draw.fill(r, 0xFF16161A);
        if flag.load(Ordering::Relaxed) {
            draw.fill([r[0] + 2.0, r[1] + 2.0, r[2] - 4.0, r[3] - 4.0], 0xFF7FE8A0);
        }
        draw.text(label, [r[0] + 13.0, r[1] + 1.0], 0xFF202024, false);
    }
}

/// A click on a corner checkbox (its box or label) flips it.
fn toggle_hit(w: f32, h: f32, at: [f32; 2]) -> bool {
    use std::sync::atomic::Ordering;
    for (r, _, flag) in toggle_rects(w, h) {
        if at[0] >= r[0] - 1.0 && at[0] < r[0] + 70.0 && at[1] >= r[1] - 2.0 && at[1] < r[1] + r[3] + 2.0 {
            flag.fetch_xor(true, Ordering::Relaxed);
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
    s.reset_view();
    s.spin = (s.focus - ring.angle(pos[0] as f32 + 0.5)).rem_euclid(TAU);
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

fn shade(argb: u32, f: f32) -> u32 {
    let c = |s: u32| ((((argb >> s) & 0xFF) as f32 * f).clamp(0.0, 255.0) as u32) << s;
    (argb & 0xFF00_0000) | c(16) | c(8) | c(0)
}

/// The ring's faces for this view: the hull, the walls (a panelled texture over them, so they read
/// as detailed as the real wall without a face per block) and the band's columns at a step fit for
/// the zoom.
fn faces(ring: &Ring, cam: &Camera, spin: f32, grid: Option<&Grid>) -> Vec<Face> {
    let mut out = Vec::new();
    let r = ring.radius();
    let c = ring.circumference;
    // Column step: about a GUI pixel and a half, never finer than the map's cells.
    let cell = grid.map_or(map::CELL as f32, |g| g.cell as f32);
    let px = cam.scale * cell;
    let step_x = (cell * (1.5 / px).max(1.0).log2().ceil().exp2()).min(c / 256.0);
    let z0 = ring.min_z;
    let z1 = ring.max_z + 1.0;
    let width = z1 - z0;
    let px_z = cam.scale * cell * view::Z_SCALE;
    let step_z = (cell * (1.5 / px_z).max(1.0).log2().ceil().exp2()).min(width / 4.0);
    let n = (c / step_x).round().max(8.0) as usize;
    let rows = (width / step_z).ceil().max(1.0) as usize;
    let dz = width / rows as f32;
    let half_view = if cam.scale * c > 4.0 * (cam.rect[2] - cam.rect[0]) {
        // Zoomed in: only the stretch round the far side can show.
        PI * 0.45
    } else {
        PI
    };
    let far = cam.far_angle();
    let in_view = |a: f32| {
        let d = (a - far + PI).rem_euclid(TAU) - PI;
        d.abs() <= half_view
    };
    let height = |x: f32, z: f32| grid.map_or(64.0, |g| g.height_at(x, z) as f32);
    let colour = |x: f32, z: f32| grid.map_or(0xFF7FB238, |g| g.colour_at(x, z));
    let ro = r + view::HULL_DEPTH;
    let radius_of = |y: f32| r - (y + 1.0 - view::FLOOR_Y);
    // The wall texture's tile, in blocks each way, by the zoom: its panels stay a handful of pixels
    // across (busier zoomed out, calmer zoomed in), a power of two so tiles meet at every zoom.
    // About one texel a GUI pixel, so the bricks stay crisp pixel art at every zoom.
    let tile = (WALL_TEXELS / cam.scale)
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
    for i in 0..n {
        let xa = i as f32 * step_x;
        let xb = xa + step_x;
        let a0 = ring.angle(xa) + spin;
        let a1 = ring.angle(xb) + spin;
        let mid = (a0 + a1) / 2.0;
        if !in_view(mid) {
            continue;
        }
        let (u0, u1) = u_of(xa);
        // Hull: the outer face, ribbed.
        out.push(Face {
            corners: [
                ring.polar(a0, ro, z0),
                ring.polar(a1, ro, z0),
                ring.polar(a1, ro, z1),
                ring.polar(a0, ro, z1),
            ],
            argb: 0xFFFFFFFF,
            angle: mid,
            sprite: HULL_SPRITE,
            uv: [[u0, 0.0], [u1, 0.0], [u1, 1.0], [u0, 1.0]],
        });
        let xc = xa + step_x / 2.0;
        // The walls' outer faces: from the hull up to the edge column's top.
        for (z, zc) in [(z0, z0 + dz / 2.0), (z1, z1 - dz / 2.0)] {
            let top = radius_of(height(xc, zc));
            strip(&mut out, a0, a1, top, ro, z, (u0, u1), 0xFFC8C8CC, mid);
        }
        if !cam.inner_faces_viewer(mid) {
            continue;
        }
        for j in 0..rows {
            let za = z0 + j as f32 * dz;
            let zb = za + dz;
            let zc = (za + zb) / 2.0;
            let y = height(xc, zc);
            let ry = radius_of(y);
            let wall = is_wall(zc);
            let argb = colour(xc, zc);
            out.push(if wall {
                // A wall's top: the same panels, seen from above.
                let (va, vb) = (
                    (za - z0).rem_euclid(tile) / tile,
                    ((za - z0).rem_euclid(tile) + dz) / tile,
                );
                Face {
                    corners: [
                        ring.polar(a0, ry, za),
                        ring.polar(a1, ry, za),
                        ring.polar(a1, ry, zb),
                        ring.polar(a0, ry, zb),
                    ],
                    argb: 0xFFE6E6EA,
                    angle: mid,
                    sprite: WALL_SPRITE,
                    uv: [[u0, va], [u1, va], [u1, vb.min(1.0)], [u0, vb.min(1.0)]],
                }
            } else {
                // Hill shading: lighter where the ground rises from its neighbours, darker where it
                // falls, as a map's relief reads.
                let rise = y - height(xc - step_x, zc) + (y - height(xc, zc - dz)) * 0.5;
                Face::plain(
                    [
                        ring.polar(a0, ry, za),
                        ring.polar(a1, ry, za),
                        ring.polar(a1, ry, zb),
                        ring.polar(a0, ry, zb),
                    ],
                    shade(argb, 1.0 + (rise * 0.035).clamp(-0.28, 0.22)),
                    mid,
                )
            });
            // Sides where the next column along X or Z is lower.
            for (xn, a) in [(xc + step_x, a1), (xc - step_x, a0)] {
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
                        shade(argb, 0.7),
                        mid,
                    ));
                }
            }
            for (zn, ze) in [(zc + dz, zb), (zc - dz, za)] {
                if zn < z0 || zn > z1 {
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
    }
    out
}

/// Pixel-art stars on a far sphere, turned with the view so they drift as the ring turns.
fn draw_stars(draw: &mut dyn DrawContext, cam: &Camera, w: f32, h: f32) {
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

/// A map pin: a rounded head over a point, in `colour`, standing on `at`.
fn draw_pin(draw: &mut dyn DrawContext, at: [f32; 2], colour: u32, ghost: bool) {
    let alpha = if ghost { 0x9000_0000 } else { colour & 0xFF00_0000 };
    let c = (colour & 0x00FF_FFFF) | alpha;
    let edge = (shade(colour, 0.45) & 0x00FF_FFFF) | alpha;
    let [x, y] = [at[0].floor(), at[1].floor()];
    // Outline, one pixel out.
    draw.quad([[x - 4.0, y - 8.0], [x + 4.0, y - 8.0], [x, y + 1.0], [x, y + 1.0]], edge);
    draw.fill([x - 5.0, y - 13.0, 10.0, 7.0], edge);
    draw.fill([x - 4.0, y - 15.0, 8.0, 2.0], edge);
    // Body.
    draw.quad([[x - 3.0, y - 7.0], [x + 3.0, y - 7.0], [x, y], [x, y]], c);
    draw.fill([x - 4.0, y - 13.0, 8.0, 7.0], c);
    draw.fill([x - 3.0, y - 14.0, 6.0, 1.0], c);
    draw.fill([x - 3.0, y - 13.0, 2.0, 1.0], (0x00FF_FFFF) | (alpha & 0x8000_0000));
    draw.fill([x - 1.0, y - 11.0, 2.0, 2.0], 0x00FF_FFFF | alpha);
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
    let grid = map::grid();
    let mut faces = faces(&ring, &cam, s.spin, grid.as_ref());
    // Scenes far to near: each has a depth of its own, so a nearer one is drawn over the farther.
    let depth = |a: f32| cam.project(ring.polar(a, ring.radius(), ring.center_z()))[2];
    faces.sort_by(|a, b| depth(a.angle).total_cmp(&depth(b.angle)));
    let view = SceneView::new(cam.center, cam.yaw, cam.pitch, cam.scale);
    let scene = Scene::new(Vec::new());
    let rect = cam.rect;
    for chunk in faces.chunks(PER_SCENE) {
        let quads: Vec<SceneTexturedQuad> = chunk
            .iter()
            .map(|f| {
                SceneTexturedQuad::new(f.sprite, f.corners, f.uv, f.argb)
            })
            .collect();
        if let Err(e) = draw.draw_scene_with_quads(rect, &scene, view, &quads) {
            eprintln!("ringworld atlas: ring not drawn: {e:?}");
            break;
        }
    }
    // The player first, so markers and their names stay readable over the pointer.
    if SHOW_PLAYER.load(std::sync::atomic::Ordering::Relaxed) {
        draw_player(host, draw, &ring, &cam, s.spin);
    }
    let show = SHOW_MARKERS.load(std::sync::atomic::Ordering::Relaxed);
    let shown: Vec<_> = markers::client_markers()
        .into_iter()
        .filter(|_| show)
        .filter_map(|m| marker_screen(&ring, &cam, s.spin, m.pos).map(|p| (m, p)))
        .collect();
    for (m, p) in &shown {
        let chosen = s.selected == Some(m.id);
        let front = facing(&ring, &cam, s.spin, m.pos[0] as f32 + 0.5);
        let colour = if chosen { 0xFFFFD34A } else { 0xFFE05C9A };
        draw_pin(draw, *p, if front { colour } else { (colour & 0x00FF_FFFF) | 0x8000_0000 }, false);
    }
    // Labels nearest the bottom first; one that would cover another stands higher.
    let mut order: Vec<usize> = (0..shown.len()).collect();
    order.sort_by(|a, b| shown[*b].1[1].total_cmp(&shown[*a].1[1]));
    let mut taken: Vec<[f32; 4]> = Vec::new();
    let mut placed: Vec<(usize, f32)> = Vec::new();
    for i in order {
        let (m, p) = &shown[i];
        if s.selected == Some(m.id) {
            place_name_field(s, *p, m.pos, draw);
            continue;
        }
        let w = 90.0f32;
        let mut lift = 0.0;
        loop {
            let r = [p[0] - w / 2.0, p[1] - 38.0 - lift, w, 24.0];
            let hit = taken.iter().any(|t| {
                r[0] < t[0] + t[2] && t[0] < r[0] + r[2] && r[1] < t[1] + t[3] && t[1] < r[1] + r[3]
            });
            if !hit || lift > 120.0 {
                taken.push(r);
                break;
            }
            lift += 25.0;
        }
        placed.push((i, lift));
    }
    // Leader lines under every label, then the labels.
    for (i, lift) in &placed {
        let p = shown[*i].1;
        if *lift > 0.0 {
            draw.fill([p[0].floor(), p[1] - 16.0 - lift, 1.0, *lift], 0x90FFFFFF);
        }
    }
    for (i, lift) in &placed {
        let (m, p) = &shown[*i];
        label(draw, [p[0], p[1] - lift], &m.name, m.pos);
    }
    if let Some(g) = &s.ghost {
        let pos = g.pos;
        if let Some(p) = marker_screen(&ring, &cam, s.spin, pos) {
            draw_pin(draw, p, 0xFFFFFFFF, true);
            place_name_field(s, p, pos, draw);
        } else if let Some(f) = s.widgets.text_field_mut(s.name) {
            f.rect = HIDDEN;
        }
    }
    draw_band(host, draw, s, mouse);
}

/// A placed marker's name over its coordinates, above the pin.
fn label(draw: &mut dyn DrawContext, p: [f32; 2], name: &str, pos: [i32; 3]) {
    let coords = format!("{} {} {}", pos[0], pos[1], pos[2]);
    let cw = draw.text_width(&coords);
    let nw = if name.is_empty() { 0.0 } else { draw.text_width(name) };
    let y = p[1] - 16.0;
    // A dark backdrop behind both lines.
    let w = cw.max(nw) + 6.0;
    let top = if name.is_empty() { y - 11.0 } else { y - 22.0 };
    draw.fill([(p[0] - w / 2.0).floor(), top, w.ceil(), y - top + 1.0], 0x90000000);
    draw.text(&coords, [p[0] - cw / 2.0, y - 9.0], 0xFFB8B8C0, false);
    if !name.is_empty() {
        draw.text(name, [p[0] - nw / 2.0, y - 20.0], 0xFFFFFFFF, false);
    }
}

/// The name field above the marker being made or edited, with its coordinates under it.
fn place_name_field(s: &mut Screen, p: [f32; 2], pos: [i32; 3], draw: &mut dyn DrawContext) {
    let coords = format!("{} {} {}", pos[0], pos[1], pos[2]);
    let cw = draw.text_width(&coords);
    let y = p[1] - 16.0;
    draw.fill([(p[0] - cw / 2.0 - 3.0).floor(), y - 11.0, (cw + 6.0).ceil(), 12.0], 0x90000000);
    draw.text(&coords, [p[0] - cw / 2.0, y - 9.0], 0xFFB8B8C0, false);
    if !s.confirming
        && let Some(f) = s.widgets.text_field_mut(s.name)
    {
        f.rect = [p[0] - 50.0, y - 26.0, 100.0, 14.0];
    }
}

/// The player's red dot on the band and their face over it, with a V pointing down at it.
fn draw_player(host: &dyn ClientHost, draw: &mut dyn DrawContext, ring: &Ring, cam: &Camera, spin: f32) {
    let Some(pos) = player_pos(host) else {
        return;
    };
    let x = pos[0] as f32;
    let p = cam.project(ring.point(x, pos[1] as f32, pos[2] as f32, spin));
    let [px, py] = [p[0].floor(), p[1].floor()];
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

fn draw_band(host: &dyn ClientHost, draw: &mut dyn DrawContext, s: &mut Screen, mouse: [f32; 2]) {
    let (w, h) = (s.width, s.height);
    draw.fill([0.0, h - BAND_H, w, BAND_H], 0x58DCDCE4);
    draw.fill([0.0, h - BAND_H, w, 1.0], 0x90FFFFFF);
    draw_toggles(draw, w, h, mouse);
    let linked = LINKED.lock().unwrap().clone();
    if linked.len() > 1 {
        // Over the map's top left corner, clear of the buttons.
        let line = format!("Atlas linked: {}", linked.join(", "));
        let tw = draw.text_width(&line);
        draw.fill([4.0, 4.0, tw + 8.0, 13.0], 0x90000000);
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
