use super::{Canvas, DOT, HUES, LIT, Level, SHADE, UNSET, hat_flash, shade, smooth};
use crate::state::{BANDS, Kind, STAR, State, girth, hash};
use crate::theme::{Colors, Key, mix, mix_key};
use std::f64::consts::{PI, TAU};

// What stands still in the scenery: a fir, the snow on it or the snow on
// the ground.
#[derive(Clone, Copy, PartialEq)]
enum Far {
    Fir,
    FirSnow,
    Snow,
}

// A cell of it, with its dots.
pub struct FarCell {
    cell: usize,
    mask: u8,
    kind: Far,
    level: Level,
    col: usize,
}

#[derive(Clone, Copy)]
pub struct Star {
    x: f64,
    y: f64,
    q: f64,
}

// A flake at a depth. Those far away are slow and stay behind the tree,
// close ones pass in front of it.
#[derive(Clone, Copy)]
pub struct Flake {
    u: f64,
    v: f64,
    depth: f64,
}

const MAX_FLAKES: usize = 500;

pub fn flakes() -> Vec<Flake> {
    (1..=MAX_FLAKES)
        .map(|i| {
            let i = i as f64;
            Flake {
                u: hash(i, 50.0),
                v: hash(i, 51.0),
                depth: 0.25 + 0.75 * libm::pow(hash(i, 52.0), 1.5),
            }
        })
        .collect()
}

// One of the two curtains of the aurora in a column: its lower edge in
// dots, one over its height and its light.
#[derive(Clone, Copy, Default)]
pub struct Curtain {
    edge: f64,
    per_height: f64,
    light: f64,
}

// The tree is the lamp of the scene: every beat sends a ring of light out
// from it, over the snow, the firs and the aurora.
const WAVE_SPEED: f64 = 1.7; // panel heights per second
const WAVE_WIDE: f64 = 0.22; // half its width

// The whirl: snow that climbs around the tree in two bands.
const WHIRL: f64 = 420.0;

// A panel of up to WHOLE cells gets its firs and the snow on the ground
// with its first frame. A larger one would take longer than the 50 ms that
// cliamp gives a frame, so it gets them over the frames after that, about
// SLICE dots at a time.
const WHOLE: usize = 150_000;
const SLICE: usize = 150_000;

// The scenery that stands still, while it is put up: per cell its dots,
// what it shows and the level of its brightest dot.
pub struct Planting {
    masks: Vec<u8>,
    kinds: Vec<Far>,
    tops: Vec<Level>,
    cols: usize,
    fir: usize,   // firs that stand
    x: usize,     // columns of dots with their snow
    waited: bool, // the frame that gave the panel its size is over
}

impl Planting {
    fn add(&mut self, x: f64, y: f64, kind: Far, level: Level) {
        let (w, h) = (
            (2 * self.cols) as f64,
            (4 * self.masks.len() / self.cols) as f64,
        );
        if (0.0..w).contains(&x) && (0.0..h).contains(&y) {
            let (xi, yi) = (x as usize, y as usize);
            let c = yi / 4 * self.cols + xi / 2;
            self.masks[c] |= DOT[yi % 4 * 2 + xi % 2];
            if level >= self.tops[c] {
                self.kinds[c] = kind;
                self.tops[c] = level;
            }
        }
    }
}

impl Canvas {
    // The hills and the stars, for the size of the panel.
    pub(super) fn lay_out(&mut self) {
        let (w, h) = (self.w, self.h);
        let cells = self.rows * self.cols;
        self.hill.clear();
        for x in 0..2 * self.cols {
            let u = (x as f64 - self.foot_x) / h;
            let y = 0.83 * h - 0.035 * h * libm::sin(1.7 * u + 0.8) - 0.02 * h * libm::sin(4.1 * u);
            self.hill.push(y.clamp(0.0, h - 1.0).floor());
        }
        self.hill_top = self.hill.iter().copied().fold(h, f64::min);
        self.hill_low = self.hill.iter().copied().fold(0.0, f64::max);

        // Only the ground has sectors, and it begins in the row of the
        // highest hill.
        self.ground_row = (self.hill_top / 4.0) as usize;
        self.sector = vec![0.0; (self.rows - self.ground_row) * self.cols];
        for row in self.ground_row + 1..=self.rows {
            let mid = (row as f64 - 0.5) * 4.0;
            for col in 1..=self.cols {
                if mid >= self.hill[2 * col - 2] {
                    let x = (2 * col - 1) as f64 - self.foot_x;
                    let y = (mid - self.foot_y) * 3.5;
                    self.sector[(row - 1 - self.ground_row) * self.cols + col - 1] =
                        (libm::atan2(y, x) / TAU).rem_euclid(1.0) * 8.0;
                }
            }
        }
        self.stars.clear();
        for i in 1..=(w * h / 350.0) as usize {
            let i = i as f64;
            self.stars.push(Star {
                x: (hash(i, 26.0) * w).floor(),
                y: (libm::pow(hash(i, 27.0), 1.5) * self.hill_top * 0.95).floor(),
                q: hash(i, 28.0),
            });
        }
        self.far.clear();
        self.planting = Some(Planting {
            masks: vec![0; cells],
            kinds: vec![Far::Snow; cells],
            tops: vec![0; cells],
            cols: self.cols,
            fir: 0,
            x: 0,
            waited: false,
        });
    }

    // Puts up the firs on the hills and the snow on the ground.
    pub(super) fn plant(&mut self) {
        let Some(mut p) = self.planting.take() else {
            return;
        };
        let (w, h) = (self.w, self.h);
        let mut left = match (self.rows * self.cols > WHOLE, p.waited) {
            (false, _) => usize::MAX,
            (true, false) => 0,
            (true, true) => SLICE,
        };
        p.waited = true;
        let n = (w / f64::max(5.0 + 9.0 * self.small, 0.07 * h)).floor();
        while p.fir < n as usize && left > 0 {
            p.fir += 1;
            let i = p.fir as f64;
            let x = ((i - 1.0 + hash(i, 20.0)) / n * w).floor();
            let q = hash(i, 21.0);
            let tall = f64::max(4.0, (0.07 + 0.13 * (q * q)) * h);
            let foot = self.hill[f64::min(w - 1.0, x) as usize] + 1.0;
            for y in 0..=tall as usize {
                let y = y as f64;
                let f = y / tall; // from the tip down
                // Three skirts, each wider than the one above.
                let skirt = (f * 3.0).rem_euclid(1.0);
                let half = 0.34 * tall * (0.45 * f + 0.55 * skirt * (0.5 + 0.5 * f));
                let reach = half.floor() as i32;
                for dx in -reach..=reach {
                    let dx = f64::from(dx);
                    let q = hash(x + dx * 3.0 + i, y + 40.0);
                    if q < 0.8 {
                        let snowy = dx < 0.0 && dx.abs() > 0.4 * half && q < 0.3;
                        let kind = if snowy { Far::FirSnow } else { Far::Fir };
                        p.add(x + dx, foot - tall + y, kind, if q < 0.4 { 2 } else { 1 });
                    }
                }
                left = left.saturating_sub(2 * reach as usize + 1);
            }
        }
        let deep = usize::max(1, (h / 40.0) as usize);
        while p.fir == n as usize && p.x < self.hill.len() && left > 0 {
            let (x, ground) = (p.x as f64, self.hill[p.x]);
            p.x += 1;
            p.add(x, ground, Far::Snow, 4);
            if hash(x, 22.0) < 0.5 {
                p.add(x, ground + 1.0, Far::Snow, 3);
            }
            for k in 1..=deep {
                let k = k as f64;
                if hash(x * 3.0 + k, 24.0) < 0.3 {
                    let d = hash(x * 5.0 + k, 23.0);
                    let level = 1 + (3.0 * hash(x + k, 25.0)) as Level;
                    p.add(x, ground + 2.0 + d * (h - ground), Far::Snow, level);
                }
            }
            left = left.saturating_sub(deep);
        }
        if p.x < self.hill.len() {
            self.planting = Some(p);
            return;
        }
        self.far
            .reserve_exact(p.masks.iter().filter(|mask| **mask != 0).count());
        for (c, &mask) in p.masks.iter().enumerate() {
            if mask != 0 {
                self.far.push(FarCell {
                    cell: c,
                    mask,
                    kind: p.kinds[c],
                    level: p.tops[c],
                    col: c % p.cols + 1,
                });
            }
        }
    }

    fn spread_light(&mut self, s: &State) {
        // The star lights the aurora from the middle out.
        let since = match (s.off_at[STAR], s.up_at[STAR]) {
            (None, Some(up)) => s.time - up,
            _ => -1.0,
        };
        for col in 1..=self.cols {
            let far_off = ((2 * col - 1) as f64 - self.foot_x).abs() / self.h;
            let mut v = 0.0;
            for at in s.waves {
                let age = s.time - at;
                if age < 1.6 {
                    let d = (far_off - WAVE_SPEED * age).abs() / WAVE_WIDE;
                    if d < 1.0 {
                        v += (1.0 - d) * libm::exp(-1.3 * age);
                    }
                }
            }
            self.wave[col - 1] = f64::min(1.0, v * s.pulse * s.chain * s.lit);
            self.lit_at[col - 1] = 0.35 + 0.65 * smooth(2.0 * since - far_off) * s.lit;
        }
    }

    // How many sectors the colors on the snow have turned by.
    fn turned_by(s: &State) -> f64 {
        (-s.spin * HUES as f64 / TAU).rem_euclid(HUES as f64)
    }

    fn sky_shade(&mut self, s: &State, colors: &Colors, row: usize, v: usize) -> Key {
        let y = (row as f64 - 0.5) * 4.0;
        let u = f64::min(1.0, y / self.hill_low);
        let sky = mix(colors.sky, colors.horizon, u * u * u);
        // Green below, violet above.
        let tint = mix(
            colors.aurora,
            colors.aurora2,
            (1.15 - 1.9 * u).clamp(0.0, 1.0),
        );
        // It takes on some of the color that runs up the lights.
        let tint = mix(tint, self.hues[self.shaded_hue], 0.12);
        let tint = mix(tint, colors.drop, 0.5 * s.drop);
        let k = mix_key(sky, tint, 0.62 * v as f64 / SHADE as f64);
        self.sky_of[row - 1][v] = k;
        k
    }

    // The lights of the tree throw sectors of color on the snow, which turn
    // with it. i is a shade and a sector.
    fn snow_shade(&mut self, s: &State, colors: &Colors, row: usize, i: usize) -> Key {
        let (v, hue) = (i / HUES, i % HUES);
        let below = (row * 4) as f64 - self.hill_top;
        let depth = (below / f64::max(1.0, self.h - self.hill_top)).clamp(0.0, 1.0);
        let snow = mix(colors.back, colors.ground, 0.42 + 0.3 * depth);
        let light = mix(self.hues[hue], colors.drop, s.drop);
        let k = mix_key(snow, light, 0.55 * v as f64 / SHADE as f64);
        self.snow_of[row - 1][i] = k;
        k
    }

    // The sky with the aurora, and the snow with the light of the tree on
    // it. The aurora is two curtains that hang over the hills. Every column
    // of them follows the spectrum, the bass in the middle and the highs at
    // the sides.
    pub(super) fn draw_backs(&mut self, s: &State, colors: &Colors) {
        self.spread_light(s);
        let (cols, rows, h) = (self.cols, self.rows, self.h);
        // Cells that share a color in the sky and on the snow.
        let wide = match cols * rows {
            9001.. => 4,
            4001.. => 2,
            _ => 1,
        };
        let time = s.flow;
        let strength = if self.aurora {
            0.75 + 0.6 * s.loud + 0.6 * s.drop
        } else {
            0.0
        };
        for col in (1..=cols).step_by(wide) {
            let x = (2 * col) as f64;
            let u = x / h; // the same width of curtain at any size
            let band = f64::min(
                (BANDS - 1) as f64,
                (x / cols as f64 - 1.0).abs() * (BANDS - 1) as f64,
            );
            let lo = band as usize;
            let next = usize::min(BANDS - 1, lo + 1);
            let loud = s.sheen[lo] + (s.sheen[next] - s.sheen[lo]) * (band - lo as f64);
            let lit = self.lit_at[col - 1];
            for k in 0..2 {
                let q = k as f64;
                let mut edge = 0.62 - 0.2 * q
                    + 0.1 * libm::sin(1.1 * u + 0.23 * time + 3.0 * q + s.drift)
                    + 0.05 * libm::sin(2.7 * u - 0.4 * time);
                // Both curtains hang from the star like a tent.
                let off = x - 1.0 - self.foot_x;
                let tent = libm::exp(-(off * off) / (0.3 * h * h));
                edge -= 0.2 * tent * lit;
                // Folds in the cloth: rays that wander along it.
                let ray = 0.62
                    + 0.38
                        * libm::sin(
                            9.0 * u
                                + 2.2 * libm::sin(0.9 * u + 0.3 * time)
                                + (0.8 - 1.5 * q) * time,
                        );
                self.curtain[col - 1][k] = Curtain {
                    edge: edge * self.hill_top,
                    per_height: 1.0 / f64::max(1.0, (0.4 + 0.3 * loud) * self.hill_top),
                    light: strength
                        * ray
                        * (0.5 + 0.7 * loud + 0.9 * self.wave[col - 1])
                        * lit
                        * (1.0 - 0.35 * q)
                        * SHADE as f64,
                };
            }
        }

        let turned = Canvas::turned_by(s);
        let blink = s.chain * s.lit * (0.5 + 0.5 * s.kick);
        for row in 1..=rows {
            let y = (row as f64 - 0.5) * 4.0;
            let mut last_sky = None;
            for col in 1..=cols {
                let c = (row - 1) * cols + col - 1;
                let is_sky = y < self.hill[2 * col - 2];
                if last_sky == Some(is_sky) && wide > 1 && col % wide != 1 {
                    self.backs[c] = self.backs[c - 1];
                } else if is_sky {
                    let mut v = 0.0;
                    for curtain in self.curtain[col - 1 - (col - 1) % wide] {
                        let d = (curtain.edge - y) * curtain.per_height;
                        if d >= 0.0 {
                            if d < 1.0 {
                                v += curtain.light * (1.0 - d) * (1.0 - d);
                            }
                        } else if d > -0.15 {
                            v += curtain.light * (1.0 + d / 0.15);
                        }
                    }
                    let v = f64::min(v, SHADE as f64) as usize;
                    self.backs[c] = match self.sky_of[row - 1][v] {
                        UNSET => self.sky_shade(s, colors, row, v),
                        k => k,
                    };
                } else {
                    let dx = ((2 * col) as f64 - self.foot_x) / (0.75 * self.unit);
                    let dy = (y - self.foot_y) / (0.2 * self.unit);
                    let near = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                    let v = near * blink + 0.35 * self.wave[col - 1];
                    let v = (f64::min(1.0, v) * SHADE as f64) as usize;
                    let sector = self.sector[c - self.ground_row * cols];
                    let i = v * HUES + (sector + turned) as usize % HUES;
                    self.backs[c] = match self.snow_of[row - 1][i] {
                        UNSET => self.snow_shade(s, colors, row, i),
                        k => k,
                    };
                }
                last_sky = Some(is_sky);
            }
        }
    }

    // The firs, the snow on the ground and the stars. The first thing
    // drawn, so it can set whole cells.
    pub(super) fn draw_scenery(&mut self, s: &State) {
        let turned = Canvas::turned_by(s);
        let lit_left = self.p.lit_firs[(4.0 + turned) as usize % HUES];
        let lit_right = self.p.lit_firs[turned as usize % HUES];
        for f in &self.far {
            let light = self.wave[f.col - 1];
            let mut level = f.level;
            let mut ramp = match f.kind {
                Far::Fir => &self.p.fir,
                Far::FirSnow => &self.p.far_snow,
                Far::Snow => &self.p.snow,
            };
            if f.kind != Far::Snow && light > 0.12 {
                ramp = if ((2 * f.col) as f64) < self.foot_x {
                    &lit_left
                } else {
                    &lit_right
                };
                level = Level::min(6, level + 1 + (4.0 * light) as Level);
            } else if light > 0.3 {
                level = Level::min(LIT, level + 1);
            }
            self.dots[f.cell] = f.mask;
            self.levels[f.cell] = 0;
            self.inks[f.cell] = shade(ramp, level);
        }
        let flash = hat_flash(s, 0.12);
        for i in 0..self.stars.len() {
            let Star { x, y, q } = self.stars[i];
            let n = (i + 1) as f64;
            let twinkle = 2.0 * q + 1.2 * libm::sin(s.time * (0.6 + q) + n) + 0.5;
            let mut level = 1 + twinkle.floor() as Level;
            if flash > 0.0 && hash(n, flash.rem_euclid(23.0) + 30.0) < 0.2 {
                level += 2;
            }
            if level > 0 {
                self.put(x, y, shade(&self.p.snow, level.min(5)), -2);
            }
        }
    }

    pub(super) fn draw_snow(&mut self, s: &State) {
        let cells = (self.cols * self.rows) as f64;
        let most = f64::min(MAX_FLAKES as f64, cells / 24.0 * s.snowfall);
        let n = (most / self.lod as f64) as usize;
        let pad = 4.0;
        let (h, tw, th) = (self.h, self.w + 2.0 * pad, self.h + 2.0 * pad);
        let flash = hat_flash(s, 0.12);
        let streak = s.wind * 0.05 * h;
        for i in 0..n {
            let Flake { u, v, depth: d } = self.flakes[i];
            let q = (i + 1) as f64;
            let sway = 0.012 * h * libm::sin(s.time * (0.7 + d) + q);
            let x = (u * tw + s.drift * d * h + sway).rem_euclid(tw) - pad;
            let y = (v * th + s.fall * d * h).rem_euclid(th) - pad;
            let mut level = 2 + (3.4 * d) as Level;
            if flash > 0.0 && hash(q, flash.rem_euclid(23.0) + 30.0) < 0.25 {
                level += 1;
            }
            let over = if d > 0.6 { 5 } else { 0 };
            let k = shade(&self.p.snow, level.min(LIT));
            if (streak * d).abs() > 1.5 {
                self.line(x, y, x - streak * d, y - 0.4 * streak.abs() * d, k, over);
            } else {
                self.put(x, y, k, over);
                if d > 0.88 && h > 100.0 {
                    self.put(x + 1.0, y, k, over);
                }
            }
        }
    }

    pub(super) fn draw_whirl(&mut self, s: &State) {
        let force = s.event_of(Kind::Whirl);
        let Some(e) = &s.event else { return };
        if force <= 0.0 {
            return;
        }
        let (u, way) = (e.u, s.turn_to);
        let n = (WHIRL * f64::min(1.0, 1.6 * force) / self.lod as f64) as usize;
        for i in 1..=n {
            let side = (i % 2) as f64;
            let i = i as f64;
            let y = (hash(i, 60.0) + 0.9 * u).rem_euclid(1.05);
            let a = way * (TAU * (1.6 * y - 2.2 * u) + side * PI + 0.5 * (hash(i, 61.0) - 0.5));
            let rad = girth(y) + 0.09 + 0.05 * hash(i, 62.0);
            let z = rad * libm::sin(a);
            let (x, sy) = self.project(rad * libm::cos(a), y, z);
            let level = ((4.0 + 4.0 * z + force).floor() as Level).clamp(2, LIT);
            let snow = self.p.snow;
            self.put(x, sy, shade(&snow, level), if z > 0.0 { LIT } else { 0 });
            if z > 0.0 {
                self.put(x - way, sy, shade(&snow, level - 1), LIT);
                self.put(x - 2.0 * way, sy + 1.0, shade(&snow, level - 1), LIT);
            }
        }
    }
}
