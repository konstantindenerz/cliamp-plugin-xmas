use crate::state::{State, TIERS, Tier, Way};
use crate::theme::{Colors, Key, RESET, Rgb, channels, key, mix, mix_key};
use std::fmt::Write;

mod scene;
mod tree;

pub const MAX_LOD: usize = 4;

// Braille bit of each dot in a cell, row by row.
pub const DOT: [u8; 8] = [1, 8, 2, 16, 4, 32, 64, 128];

// What a dot is drawn at decides which one gives its cell the color, and
// what it hides. 1 to LIT are the shades of the tree, from faint to full
// and LIT lightened towards white. Ornaments lie above that, the scenery
// at 0 and below.
pub type Level = i8;
pub const LIT: Level = 7;
const BARE: Level = -9; // a cell nothing was drawn into

// Shades as the share of the way from the background to the color.
const SHADES: [f64; 7] = [0.22, 0.36, 0.52, 0.7, 0.86, 1.0, 1.0];

// The keys of a color by level, from 1.
type Ramp = [Key; LIT as usize + 1];

fn shade(ramp: &Ramp, level: Level) -> Key {
    ramp[level as usize]
}

// The backgrounds are shades of the aurora and of the light on the snow,
// the snow in a color per sector around the tree.
const SHADE: usize = 16;
const HUES: usize = 8;
const UNSET: Key = Key::MAX;

const PITCH: f64 = 0.2; // the camera looks down a little
const FOCAL: f64 = 4.0; // distance of the camera from the trunk, in tree heights

const STAR_LIGHT: usize = 4; // the star as a fifth color of the lights

// The color ramps, which only depend on the theme.
#[derive(Default)]
struct Palette {
    hot: Ramp,
    snow: Ramp,
    star: Ramp,
    trunk: Ramp,
    needle: Ramp,
    tip: Ramp,
    spark: Ramp,
    fir: Ramp,
    far_snow: Ramp,
    body: Key, // what a cell of the tree has behind its dots
    lit_firs: [Ramp; HUES],
    light: [Ramp; STAR_LIGHT + 1],
    // The body in the light of a bulb, by its color and an amount of 1 to 4.
    glow: [[Key; 5]; STAR_LIGHT + 1],
}

pub struct Canvas {
    pub lod: usize, // level of detail: 1 draws everything, higher numbers less
    aurora: bool,
    tiers: [Tier; TIERS],
    cp: f64, // cosine and sine of PITCH
    sp: f64,

    // Per cell: its dots, the color and level of the brightest, the
    // background of the scenery and what covers that, if anything.
    dots: Vec<u8>,
    inks: Vec<Key>,
    levels: Vec<Level>,
    backs: Vec<Key>,
    cover: Vec<Key>,

    cols: usize,
    rows: usize,
    w: f64, // panel size in dots
    h: f64,
    unit: f64,   // dots per height of the tree
    foot_x: f64, // where it stands
    foot_y: f64,
    // How small the tree is, 0..1. A small one has few cells with a color
    // each, so it is a dense green shape with only a few ornaments.
    small: f64,

    hill: Vec<f64>, // height of the ground in dots, per column of dots
    hill_top: f64,  // its least and most
    hill_low: f64,
    far: Vec<scene::FarCell>,
    planting: Option<scene::Planting>, // while the firs are not all up
    stars: Vec<scene::Star>,
    flakes: Vec<scene::Flake>,
    // Per cell from the row ground_row down: where it lies around the tree,
    // 0..8.
    sector: Vec<f64>,
    ground_row: usize,
    wave: Vec<f64>,   // per column: the light the beats sent out, 0..1
    lit_at: Vec<f64>, // per column: how far the star has lit the aurora
    curtain: Vec<[scene::Curtain; 2]>,

    p: Palette,
    painted: bool,
    hues: [Rgb; HUES], // the colors of the sectors
    // Backgrounds by row and shade. They are mixed as they are needed, for
    // one strength of the drop and one hue of the lights.
    sky_of: Vec<[Key; SHADE + 1]>,
    snow_of: Vec<[Key; (SHADE + 1) * HUES]>,
    shaded_drop: u32,
    shaded_hue: usize,

    boughs: Vec<tree::Bough>,
    // A beat squashes the tree and the wind bends it.
    squash: f64,
    bend: f64,
    // Beats and s since the tree came apart, and how.
    beats_in: f64,
    secs_in: f64,
    way: Way,
    // Per tier: how far its needles are out, the share of them that has
    // grown and for how long it has been shedding.
    grown: [f64; TIERS],
    leafy: [f64; TIERS],
    shed: [Option<f64>; TIERS],

    bytes: usize, // of the last frame
}

// The count of the last hi-hat for secs s after it, then 0.
fn hat_flash(s: &State, secs: f64) -> f64 {
    if s.clock - s.hat_at < secs {
        f64::from(s.hat_count)
    } else {
        0.0
    }
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Canvas {
    pub fn new(aurora: bool) -> Canvas {
        Canvas {
            lod: 1,
            aurora,
            tiers: std::array::from_fn(Tier::new),
            cp: libm::cos(PITCH),
            sp: libm::sin(PITCH),
            dots: Vec::new(),
            inks: Vec::new(),
            levels: Vec::new(),
            backs: Vec::new(),
            cover: Vec::new(),
            cols: 0,
            rows: 0,
            w: 0.0,
            h: 0.0,
            unit: 0.0,
            foot_x: 0.0,
            foot_y: 0.0,
            small: 0.0,
            hill: Vec::new(),
            hill_top: 0.0,
            hill_low: 0.0,
            far: Vec::new(),
            planting: None,
            stars: Vec::new(),
            flakes: scene::flakes(),
            sector: Vec::new(),
            ground_row: 0,
            wave: Vec::new(),
            lit_at: Vec::new(),
            curtain: Vec::new(),
            p: Palette::default(),
            painted: false,
            hues: [[0.0; 3]; HUES],
            sky_of: Vec::new(),
            snow_of: Vec::new(),
            shaded_drop: 0,
            shaded_hue: 0,
            boughs: Vec::new(),
            squash: 1.0,
            bend: 0.0,
            beats_in: 0.0,
            secs_in: 0.0,
            way: Way::Burst,
            grown: [0.0; TIERS],
            leafy: [0.0; TIERS],
            shed: [None; TIERS],
            bytes: 0,
        }
    }

    pub fn resize(&mut self, rows: usize, cols: usize) {
        let cells = rows * cols;
        self.cols = cols;
        self.rows = rows;
        self.w = (2 * cols) as f64;
        self.h = (4 * rows) as f64;
        self.dots = vec![0; cells];
        self.inks = vec![0; cells];
        self.levels = vec![BARE; cells];
        self.backs = vec![0; cells];
        self.cover = vec![UNSET; cells];
        self.wave = vec![0.0; cols];
        self.lit_at = vec![0.0; cols];
        self.curtain = vec![Default::default(); cols];
        self.sky_of.clear();
        self.bytes = 4 * cells;
        // A large panel starts with less detail, or its first frames take
        // too long.
        let least = match cells {
            20001.. => 3,
            10001.. => 2,
            _ => 1,
        };
        self.lod = self.lod.max(least);
        self.foot_x = self.w / 2.0;
        self.foot_y = 0.93 * self.h;
        self.unit = f64::max(4.0, f64::min(0.84 * self.h / self.cp, 0.95 * self.w));
        self.small = ((45.0 - self.unit) / 15.0).clamp(0.0, 1.0);
        self.painted = false; // the colors depend on it
        self.build();
        self.lay_out();
    }

    // The theme changed.
    pub fn repaint(&mut self) {
        self.painted = false;
    }

    // Sets the dot at x, y in dots. A cell takes the color of its brightest
    // dot. Returns the cell if the dot is on the panel.
    fn put(&mut self, x: f64, y: f64, k: Key, level: Level) -> Option<usize> {
        if !(0.0..self.w).contains(&x) || !(0.0..self.h).contains(&y) {
            return None;
        }
        let (xi, yi) = (x as usize, y as usize);
        let c = yi / 4 * self.cols + xi / 2;
        let old = self.levels[c];
        // An ornament hides the needles behind it and a needle the scenery,
        // or they would take its color.
        if level > LIT && old <= LIT || level > 0 && old <= 0 {
            self.dots[c] = 0;
        }
        self.dots[c] |= DOT[yi % 4 * 2 + xi % 2];
        if level >= old {
            self.inks[c] = k;
            self.levels[c] = level;
        }
        Some(c)
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, k: Key, level: Level) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        // Nothing is longer than the tree, so a line off the panel costs
        // little. The limit is for a wild projection, which would hang the
        // plugin.
        let n = f64::max(dx.abs(), dy.abs()).floor() + 1.0;
        let n = n.min(2.0 * (self.w + self.h));
        for i in 0..=n as usize {
            let i = i as f64;
            self.put(x0 + dx * i / n, y0 + dy * i / n, k, level);
        }
    }

    // Where a point of the tree is on the panel.
    fn project(&self, x: f64, y: f64, z: f64) -> (f64, f64) {
        let k = self.unit * FOCAL / (FOCAL - z);
        (
            self.foot_x + (x * (2.0 - self.squash) + self.bend * y * y) * k,
            self.foot_y - (y * self.squash * self.cp - z * self.sp) * k,
        )
    }

    // Colored light on the cell at x, y. amount is 0 to 4.
    fn shine(&mut self, x: f64, y: f64, color: usize, amount: f64) {
        if (0.0..self.w).contains(&x) && (0.0..self.h).contains(&y) && amount >= 1.0 {
            let c = y as usize / 4 * self.cols + x as usize / 2;
            self.cover[c] = self.p.glow[color][f64::min(4.0, amount) as usize];
        }
    }

    // The key of color c at a level.
    fn ink(back: Rgb, c: Rgb, level: Level) -> Key {
        let mut c = mix(back, c, SHADES[level as usize - 1]);
        if level == LIT {
            c = mix(c, [255.0; 3], 0.5);
        }
        key(c)
    }

    fn paint(&mut self, colors: &Colors) {
        let ramp = |c: Rgb| -> Ramp {
            std::array::from_fn(|level| match level {
                0 => 0,
                _ => Canvas::ink(colors.back, c, level as Level),
            })
        };
        let lights = colors.lights;
        for (i, hue) in self.hues.iter_mut().enumerate() {
            let at = (i * lights.len()) as f64 / HUES as f64;
            let lo = at as usize;
            *hue = mix(lights[lo], lights[(lo + 1) % lights.len()], at - lo as f64);
        }
        let body = mix(colors.back, colors.needle, 0.22 + 0.3 * self.small);
        let leaf = mix(colors.needle, colors.snow, 0.3);
        let bulbs = [lights[0], lights[1], lights[2], lights[3], colors.star];
        self.p = Palette {
            hot: ramp(colors.hot),
            snow: ramp(colors.snow),
            star: ramp(colors.star),
            trunk: ramp(colors.trunk),
            needle: ramp(colors.needle),
            tip: ramp(mix(colors.needle, colors.tip, 0.6)),
            spark: ramp(mix(colors.tip, colors.drop, 0.6)),
            fir: ramp(mix(colors.needle, colors.horizon, 0.45)),
            far_snow: ramp(mix(colors.snow, colors.horizon, 0.4)),
            body: key(body),
            lit_firs: self.hues.map(|hue| ramp(mix(leaf, hue, 0.6))),
            light: bulbs.map(ramp),
            glow: bulbs
                .map(|c| std::array::from_fn(|amount| mix_key(body, c, 0.13 * amount as f64))),
        };
    }

    fn palette(&mut self, s: &State, colors: &Colors) {
        let drop = (6.0 * s.drop + 0.5) as u32;
        let hue = (2 * (s.beats / 4)) as usize % HUES;
        if !self.painted {
            self.painted = true;
            self.paint(colors);
            self.sky_of.clear();
        }
        if drop != self.shaded_drop || hue != self.shaded_hue || self.sky_of.len() != self.rows {
            self.shaded_drop = drop;
            self.shaded_hue = hue;
            self.sky_of.clear();
            self.sky_of.resize(self.rows, [UNSET; SHADE + 1]);
            self.snow_of.clear();
            self.snow_of.resize(self.rows, [UNSET; (SHADE + 1) * HUES]);
        }
    }

    // Turns the cells into lines of colored Braille and clears them.
    fn encode(&mut self) -> String {
        let fringe = if self.unit > 200.0 { 2 } else { 3 };
        // In a small tree an ornament would leave a hole.
        let solid = if self.small > 0.5 { LIT } else { Level::MAX };
        let mut out = String::with_capacity(self.bytes + self.bytes / 8);
        let mut c = 0;
        for row in 0..self.rows {
            let (mut cur_back, mut cur_ink) = (UNSET, UNSET);
            for _ in 0..self.cols {
                let m = self.dots[c];
                let mut b = self.backs[c];
                let over = std::mem::replace(&mut self.cover[c], UNSET);
                if over != UNSET {
                    // The fringe of the tree stays see-through.
                    let fringed = over == self.p.body && m.count_ones() < fringe;
                    if !fringed || self.levels[c] >= solid {
                        b = over;
                    }
                }
                if b != cur_back {
                    let [red, green, blue] = channels(b);
                    let _ = write!(out, "\x1b[48;2;{red};{green};{blue}m");
                    cur_back = b;
                }
                if m != 0 {
                    let i = self.inks[c];
                    if i != cur_ink {
                        let [red, green, blue] = channels(i);
                        let _ = write!(out, "\x1b[38;2;{red};{green};{blue}m");
                        cur_ink = i;
                    }
                    self.dots[c] = 0;
                    self.levels[c] = BARE;
                }
                // The dots of a cell are the low byte of its character.
                out.push(char::from_u32(0x2800 + u32::from(m)).expect("a Braille character"));
                c += 1;
            }
            out.push_str(RESET);
            if row + 1 < self.rows {
                out.push('\n');
            }
        }
        self.bytes = out.len();
        out
    }

    pub fn draw(&mut self, s: &State, colors: &Colors) -> String {
        self.plant();
        self.palette(s, colors);
        self.grow(s);
        self.draw_backs(s, colors);
        self.draw_scenery(s);
        self.draw_trunk();
        self.draw_needles(s);
        self.draw_chain(s);
        self.draw_baubles(s);
        self.draw_star(s);
        self.draw_ring(s);
        self.draw_powder(s);
        self.draw_whirl(s);
        self.draw_snow(s);
        self.encode()
    }
}
