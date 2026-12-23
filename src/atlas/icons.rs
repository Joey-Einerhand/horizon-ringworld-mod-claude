//! How a marker looks: an icon from a small set on a pin in one of the 16 dye colours, the pin's
//! faces, and the panel to choose them in. The icons are drawn here, pixel by pixel, so they need
//! no texture and stay sharp: a pin is as many GUI pixels big at every zoom.

use mod_api::GuiVertex;

/// An icon's side, in GUI pixels.
const ICON: usize = 9;

/// The icons by the name they are saved and sent under. The first is every marker's until another
/// is chosen. Names stay as they are: worlds keep them.
const ICONS: [(&str, [&str; ICON]); 10] = [
    (
        "dot",
        [
            ".........",
            "...###...",
            "..#####..",
            ".#######.",
            ".#######.",
            ".#######.",
            "..#####..",
            "...###...",
            ".........",
        ],
    ),
    (
        "house",
        [
            "....#....",
            "...###...",
            "..#####..",
            ".#######.",
            "#########",
            ".#######.",
            ".###.###.",
            ".###.###.",
            ".###.###.",
        ],
    ),
    (
        "pickaxe",
        [
            "..####...",
            ".....###.",
            "......##.",
            ".....#.##",
            "....#..##",
            "...#....#",
            "..#.....#",
            ".#.......",
            "#........",
        ],
    ),
    (
        "sword",
        [
            ".......##",
            "......###",
            ".....###.",
            "....###..",
            "#..###...",
            "##.##....",
            ".###.....",
            "..###....",
            "##..#....",
        ],
    ),
    (
        "chest",
        [
            ".........",
            ".#######.",
            "#########",
            "#########",
            ".........",
            "####.####",
            "####.####",
            "#########",
            "#########",
        ],
    ),
    (
        "portal",
        [
            "#########",
            "#########",
            "##.....##",
            "##..#..##",
            "##.#...##",
            "##...#.##",
            "##..#..##",
            "##.....##",
            "#########",
        ],
    ),
    (
        "crop",
        [
            "....#....",
            "..#.#.#..",
            "..##.##..",
            "..#.#.#..",
            "..##.##..",
            "..#.#.#..",
            "...###...",
            "....#....",
            "....#....",
        ],
    ),
    (
        "skull",
        [
            "..#####..",
            ".#######.",
            "#########",
            "#..###..#",
            "#..###..#",
            "####.####",
            ".#######.",
            "..#.#.#..",
            "..#.#.#..",
        ],
    ),
    (
        "star",
        [
            "....#....",
            "....#....",
            "...###...",
            "#########",
            ".#######.",
            "..#####..",
            "..#####..",
            ".##...##.",
            ".#.....#.",
        ],
    ),
    (
        "flag",
        [
            ".##......",
            ".#####...",
            ".#######.",
            ".########",
            ".#######.",
            ".#####...",
            ".##......",
            ".#.......",
            ".#.......",
        ],
    ),
];

/// The game's 16 dyes, by the names they are saved and sent under, and their colours.
const DYES: [(&str, u32); 16] = [
    ("white", 0xF9FFFE),
    ("light_gray", 0x9D9D97),
    ("gray", 0x474F52),
    ("black", 0x1D1D21),
    ("brown", 0x835432),
    ("red", 0xB02E26),
    ("orange", 0xF9801D),
    ("yellow", 0xFED83D),
    ("lime", 0x80C71F),
    ("green", 0x5E7C16),
    ("cyan", 0x169C9C),
    ("light_blue", 0x3AB3DA),
    ("blue", 0x3C44AA),
    ("purple", 0x8932B8),
    ("magenta", 0xC74EBD),
    ("pink", 0xF38BAA),
];

/// One of `ICONS`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Icon(u8);

/// One of `DYES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dye(u8);

impl Default for Dye {
    /// Pink, the nearest dye to what every pin was before they had colours.
    fn default() -> Self {
        Self(15)
    }
}

impl Icon {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..ICONS.len() as u8).map(Self)
    }
    pub fn name(self) -> &'static str {
        ICONS[self.0 as usize].0
    }
    /// The icon called `name`; the default for a name this version doesn't know.
    pub fn parse(name: &str) -> Self {
        Self::all().find(|i| i.name() == name).unwrap_or_default()
    }
}

impl Dye {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..DYES.len() as u8).map(Self)
    }
    pub fn name(self) -> &'static str {
        DYES[self.0 as usize].0
    }
    pub fn argb(self) -> u32 {
        0xFF00_0000 | DYES[self.0 as usize].1
    }
    /// The dye called `name`; the default for a name this version doesn't know.
    pub fn parse(name: &str) -> Self {
        Self::all().find(|d| d.name() == name).unwrap_or_default()
    }
}

/// A marker's icon and colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub icon: Icon,
    pub colour: Dye,
}

impl Style {
    /// The style saved or sent as these names; the default for what is missing.
    pub fn parse(icon: Option<&str>, colour: Option<&str>) -> Self {
        Self {
            icon: icon.map(Icon::parse).unwrap_or_default(),
            colour: colour.map(Dye::parse).unwrap_or_default(),
        }
    }
}

/// Coloured triangles, gathered so every pin goes to the game in one call.
pub type Mesh = Vec<[GuiVertex; 3]>;

fn triangle(mesh: &mut Mesh, points: [[f32; 2]; 3], argb: u32) {
    mesh.push(points.map(|pos| GuiVertex { pos, argb }));
}

fn rect(mesh: &mut Mesh, [x, y, w, h]: [f32; 4], argb: u32) {
    triangle(mesh, [[x, y], [x + w, y], [x + w, y + h]], argb);
    triangle(mesh, [[x, y], [x + w, y + h], [x, y + h]], argb);
}

/// Icon `icon` with its top left at `at`: a rectangle for each run of pixels in a row.
fn icon_mesh(mesh: &mut Mesh, icon: Icon, at: [f32; 2], argb: u32) {
    for (y, row) in ICONS[icon.0 as usize].1.iter().enumerate() {
        let row = row.as_bytes();
        let mut x = 0;
        while x < ICON {
            let run = row[x..].iter().take_while(|p| **p == b'#').count();
            if run > 0 {
                rect(mesh, [at[0] + x as f32, at[1] + y as f32, run as f32, 1.0], argb);
            }
            x += run.max(1);
        }
    }
}

/// How bright a colour looks, 0 to 255.
fn luma(argb: u32) -> f32 {
    let c = |s: u32| ((argb >> s) & 0xFF) as f32;
    0.299 * c(16) + 0.587 * c(8) + 0.114 * c(0)
}

/// The icon's colour on a pin of `colour`: dark on the light dyes, white on the others.
fn ink(colour: Dye) -> u32 {
    if luma(colour.argb()) > 140.0 { 0xFF20_2024 } else { 0xFFFF_FFFF }
}

/// How a pin stands on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Placed,
    /// On the ring's far side, behind its hull: fainter.
    Behind,
    /// Being edited: a gold rim.
    Chosen,
    /// Not placed yet.
    Ghost,
}

/// A pin's height over its spot, its rim included.
pub const PIN_H: f32 = 20.0;

/// The box a pin standing on `at` covers.
pub fn pin_box(at: [f32; 2]) -> [f32; 4] {
    [at[0].floor() - 7.0, at[1].floor() - PIN_H, 15.0, PIN_H + 1.0]
}

/// A map pin standing on `at`: a rounded head with the icon on it, over a point.
pub fn pin_mesh(mesh: &mut Mesh, at: [f32; 2], style: Style, look: Look) {
    let alpha = match look {
        Look::Placed | Look::Chosen => 0xFF00_0000,
        Look::Behind => 0x8000_0000,
        Look::Ghost => 0x9000_0000,
    };
    let with_alpha = |c: u32| (c & 0x00FF_FFFF) | alpha;
    let body = style.colour.argb();
    let rim = match look {
        Look::Chosen => 0xFFFF_D34A,
        // A dark pin's rim is lighter than it, so it shows against space and dark ground.
        _ if luma(body) < 60.0 => 0xFF7A_7A86,
        _ => super::client::shade(body, 0.45),
    };
    let (body, rim) = (with_alpha(body), with_alpha(rim));
    let [x, y] = [at[0].floor(), at[1].floor()];
    let mid = x + 0.5;
    // Rim, one pixel out.
    triangle(mesh, [[x - 4.0, y - 5.0], [x + 5.0, y - 5.0], [mid, y + 1.0]], rim);
    rect(mesh, [x - 6.0, y - PIN_H, 13.0, 1.0], rim);
    rect(mesh, [x - 7.0, y - PIN_H + 1.0, 15.0, 13.0], rim);
    rect(mesh, [x - 6.0, y - 6.0, 13.0, 1.0], rim);
    // Body.
    rect(mesh, [x - 5.0, y - PIN_H + 1.0, 11.0, 13.0], body);
    rect(mesh, [x - 6.0, y - PIN_H + 2.0, 13.0, 11.0], body);
    triangle(mesh, [[x - 3.0, y - 6.0], [x + 4.0, y - 6.0], [mid, y]], body);
    icon_mesh(mesh, style.icon, [x - 4.0, y - PIN_H + 3.0], with_alpha(ink(style.colour)));
}

/// A button's side for a kind of structure, its frame included.
pub const CHIP: f32 = 13.0;

/// The button at `r` that shows or hides the markers of `style`: faded while they are hidden.
pub fn chip_mesh(mesh: &mut Mesh, r: [f32; 4], style: Style, on: bool, hover: bool) {
    let body = if on { style.colour.argb() } else { 0xFF2A_2A30 };
    let icon = if on { ink(style.colour) } else { 0xFF6A_6A74 };
    rect(mesh, r, if hover { 0xFFFF_FFFF } else { 0xFF40_4048 });
    rect(mesh, [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], body);
    icon_mesh(mesh, style.icon, [r[0] + 2.0, r[1] + 2.0], icon);
}

// --- The panel to choose an icon and a colour in ---

const PAD: f32 = 4.0;
const PICKER_W: f32 = 160.0;
const ICON_CELL: f32 = PICKER_W / ICONS.len() as f32;
const DYE_CELL: f32 = PICKER_W / DYES.len() as f32;
/// Between the icons' row and the colours'.
const GAP: f32 = 3.0;
const PICKER_H: f32 = ICON_CELL + GAP + DYE_CELL;

/// What the pointer is on in the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Icon(Icon),
    Colour(Dye),
}

pub fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Where the panel shows on a map `w` by `h`: along the bottom, or along the top when that would
/// cover `avoid`, the marker being edited and its name field.
pub fn picker_rect(w: f32, h: f32, avoid: [f32; 4]) -> [f32; 4] {
    let (pw, ph) = (PICKER_W + 2.0 * PAD, PICKER_H + 2.0 * PAD);
    let x = ((w - pw) / 2.0).floor();
    let low = [x, h - ph - 4.0, pw, ph];
    // Under the line at the top that says whom the atlas is linked with.
    if overlaps(low, avoid) { [x, 20.0, pw, ph] } else { low }
}

/// The boxes of the panel at `r`, and what each picks.
fn cells(r: [f32; 4]) -> impl Iterator<Item = ([f32; 4], Pick)> {
    let (x, y) = (r[0] + PAD, r[1] + PAD);
    let icons = Icon::all().map(move |i| {
        ([x + i.0 as f32 * ICON_CELL, y, ICON_CELL, ICON_CELL], Pick::Icon(i))
    });
    let dyes = Dye::all().map(move |d| {
        let y = y + ICON_CELL + GAP;
        ([x + d.0 as f32 * DYE_CELL, y, DYE_CELL, DYE_CELL], Pick::Colour(d))
    });
    icons.chain(dyes)
}

pub fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

/// What point `at` picks in the panel at `r`, if anything.
pub fn pick_at(r: [f32; 4], at: [f32; 2]) -> Option<Pick> {
    cells(r).find(|(c, _)| inside(*c, at)).map(|(_, p)| p)
}

/// The panel's choices at `r`, with `style`'s framed: the icons in the chosen colour.
pub fn picker_mesh(mesh: &mut Mesh, r: [f32; 4], style: Style, mouse: [f32; 2]) {
    for (c, pick) in cells(r) {
        let chosen = pick == Pick::Icon(style.icon) || pick == Pick::Colour(style.colour);
        let frame = if chosen {
            0xFFFF_D34A
        } else if inside(c, mouse) {
            0xFFFF_FFFF
        } else {
            0xFF40_4048
        };
        rect(mesh, c, frame);
        let within = [c[0] + 1.0, c[1] + 1.0, c[2] - 2.0, c[3] - 2.0];
        match pick {
            Pick::Icon(icon) => {
                rect(mesh, within, style.colour.argb());
                let d = ((ICON_CELL - ICON as f32) / 2.0).floor();
                icon_mesh(mesh, icon, [c[0] + d, c[1] + d], ink(style.colour));
            }
            Pick::Colour(dye) => rect(mesh, within, dye.argb()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_and_dye_reads_back_by_its_name() {
        for icon in Icon::all() {
            assert_eq!(Icon::parse(icon.name()), icon);
            let rows = ICONS[icon.0 as usize].1;
            assert!(rows.iter().all(|r| r.len() == ICON && r.bytes().all(|b| b == b'#' || b == b'.')));
        }
        for dye in Dye::all() {
            assert_eq!(Dye::parse(dye.name()), dye);
        }
    }

    #[test]
    fn what_is_missing_or_unknown_is_the_default() {
        assert_eq!(Style::parse(None, None), Style::default());
        assert_eq!(Style::parse(Some("spaceship"), Some("")), Style::default());
        assert_eq!((Icon::default().name(), Dye::default().name()), ("dot", "pink"));
        let half = Style::parse(Some("house"), None);
        assert_eq!((half.icon.name(), half.colour), ("house", Dye::default()));
    }

    #[test]
    fn a_pin_stays_in_its_box() {
        let at = [100.6, 80.2];
        let b = pin_box(at);
        for icon in Icon::all() {
            let mut mesh = Mesh::new();
            pin_mesh(&mut mesh, at, Style { icon, colour: Dye::default() }, Look::Placed);
            for v in mesh.iter().flatten() {
                assert!(v.pos[0] >= b[0] && v.pos[0] <= b[0] + b[2], "{v:?}");
                assert!(v.pos[1] >= b[1] && v.pos[1] <= b[1] + b[3], "{v:?}");
            }
        }
    }

    #[test]
    fn the_panel_picks_what_is_under_the_pointer() {
        let r = picker_rect(480.0, 238.0, [0.0; 4]);
        for (c, pick) in cells(r) {
            assert_eq!(pick_at(r, [c[0] + c[2] / 2.0, c[1] + c[3] / 2.0]), Some(pick));
        }
        assert_eq!(pick_at(r, [r[0] + 1.0, r[1] + 1.0]), None, "its margin picks nothing");
    }

    #[test]
    fn the_panel_keeps_off_the_marker_being_edited() {
        for y in 0..5 {
            let avoid = [150.0, y as f32 * 45.0, 180.0, 50.0];
            assert!(!overlaps(picker_rect(480.0, 238.0, avoid), avoid), "{avoid:?}");
        }
    }
}
