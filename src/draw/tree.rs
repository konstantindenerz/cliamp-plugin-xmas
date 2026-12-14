use super::{Canvas, FOCAL, LIT, Level, STAR_LIGHT, hat_flash, shade, smooth};
use crate::state::{BULBS, Kind, STAR, State, TIERS, Way, chain_at, hash};
use std::f64::consts::{PI, TAU};

const MAX_NEEDLES: f64 = 7000.0;

// When a tier sheds, its needles let go within SHED s and fall for up to
// FALL s.
const SHED: f64 = 1.2;
const FALL: f64 = 1.6;
const GRAVITY: f64 = 0.55;

// A needle as a dot: r along its bough, side across it and y below the
// root of the bough.
struct Needle {
    r: f64,
    side: f64,
    y: f64,
    light: f64,
    cap: f64,   // how much snow it takes until it is white
    order: f64, // 0..1, in which the needles grow
}

// A bough is a spine with needles to both sides that point out and down.
pub struct Bough {
    tier: usize,
    angle: f64,
    needles: Vec<Needle>,
}

// Height of a bauble fell s after it let go at height y. It bounces a few
// times and lies still.
fn bounce_y(y: f64, mut fell: f64) -> f64 {
    let g = 2.0 * GRAVITY * 1.6;
    let flight = (2.0 * y / g).sqrt();
    if fell < flight {
        return y - 0.5 * g * fell * fell;
    }
    fell -= flight;
    let mut v = g * flight;
    for _ in 0..3 {
        v *= 0.45;
        let hop = 2.0 * v / g;
        if fell < hop {
            return v * fell - 0.5 * g * fell * fell;
        }
        fell -= hop;
    }
    0.0
}

impl Canvas {
    // The needles of every bough, for the size of the panel.
    pub(super) fn build(&mut self) {
        let size = |t: &crate::state::Tier| t.reach * (t.reach + t.hang);
        let area: f64 = self.tiers.iter().map(size).sum();
        let total = f64::min(
            MAX_NEEDLES,
            0.5 * self.unit * self.unit * (1.0 + 2.5 * self.small),
        );
        self.boughs.clear();
        let mut seed = 0.0;
        for (i, t) in self.tiers.iter().enumerate() {
            let count = usize::max(6, (total * (size(t) / area) / t.boughs as f64) as usize);
            let spread = 0.62 * TAU / t.boughs as f64;
            for j in 1..=t.boughs {
                let j = j as f64;
                let turn = (j + 0.5 * ((i + 1) % 2) as f64) / t.boughs as f64 * TAU;
                let mut b = Bough {
                    tier: i,
                    angle: turn + 0.2 * (hash(seed + j, 4.0) - 0.5),
                    needles: Vec::with_capacity(count),
                };
                for _ in 0..count {
                    seed += 1.0;
                    // More of them further out, where they show.
                    let f = 0.12 + 0.88 * libm::pow(hash(seed, 1.0), 0.6);
                    let off = 2.0 * hash(seed, 2.0) - 1.0;
                    // Wide in the middle of a bough, a point at its end.
                    let wide = spread * f * f64::min(1.0, 2.6 * (1.0 - f) + 0.12);
                    let below = 0.04 * hash(seed, 3.0) * (0.4 + f) + 0.05 * off.abs() * f;
                    b.needles.push(Needle {
                        r: t.reach * f * libm::cos(off * wide),
                        side: t.reach * f * libm::sin(off * wide),
                        y: t.bough_y(f) - t.root - below,
                        light: 0.3 + 4.0 * f * f + 1.2 * hash(seed, 5.0)
                            - 0.6 * off.abs()
                            - 18.0 * below * hash(seed, 6.0),
                        // Snow lies on the upper side, further out.
                        cap: if below < 0.02 && f > 0.35 {
                            0.1 + 1.3 * hash(seed, 8.0)
                        } else {
                            2.0
                        },
                        order: hash(seed, 7.0),
                    });
                }
                self.boughs.push(b);
            }
        }
    }

    // How the tree stands in this frame.
    pub(super) fn grow(&mut self, s: &State) {
        self.beats_in = 0.0;
        self.secs_in = 0.0;
        if let Some(apart) = &s.apart {
            self.secs_in = s.time - apart.at;
            self.beats_in = self.secs_in / apart.beat;
            self.way = apart.way;
        }
        // Squashed on the beat, stretched in between.
        self.squash = 1.02 - 0.07 * s.hop;
        self.bend = 0.02 * libm::sin(0.9 * s.time) + 0.2 * s.wind.clamp(-0.7, 0.7);
        for i in 0..TIERS {
            let age = match (s.off_at[i], s.up_at[i]) {
                (None, Some(up)) => s.time - up,
                _ => -1.0,
            };
            // The needles shoot out and swing back a little.
            self.grown[i] = if age > 0.0 {
                1.0 - libm::exp(-9.0 * age) * libm::cos(11.0 * age)
            } else {
                0.0
            };
            self.leafy[i] = (age / 0.4).clamp(0.0, 1.0);
            self.shed[i] = s.shed_at[i]
                .map(|at| s.time - at)
                .filter(|since| *since <= FALL + SHED);
        }
    }

    // Where a dot that belongs at x, y, z is while the tree is apart, and
    // how far it is from home, 0..1. The dot leaves and comes back on its
    // own time; q1 and q2 are its random numbers. It comes home from the
    // bottom of the tree up.
    fn warp(&self, s: &State, x: f64, y: f64, z: f64, q1: f64, q2: f64) -> (f64, f64, f64, f64) {
        let (beats, secs) = (self.beats_in, self.secs_in);
        let wait = match self.way {
            Way::Twister => 1.6 * (1.0 - y),
            Way::Blizzard => 1.5 * q1,
            Way::Burst => 0.25 * q1,
        };
        let gone = smooth((beats - wait) / 0.7);
        let back = smooth(beats - 3.8 - 2.6 * y - 0.5 * q2);
        let m = gone * (1.0 - back);
        if m <= 0.0 {
            return (x, y, z, 0.0);
        }
        let (tx, ty, tz);
        match self.way {
            Way::Twister => {
                // A funnel, in which the tip of the tree stays on top.
                let up = (y + 0.3 * (q2 - 0.5)).clamp(0.0, 1.0);
                let rad = (0.04 + 0.5 * libm::pow(up, 1.6)) * (0.75 + 0.4 * q1 + 0.12 * s.kick);
                let a = q2 * TAU + (7.0 - 3.5 * up) * secs + 5.0 * up;
                tx = rad * libm::cos(a)
                    + 0.1 * up * libm::sin(2.1 * secs - 2.5 * up)
                    + 0.12 * libm::sin(1.1 * secs);
                ty = 0.02 + up;
                tz = rad * libm::sin(a);
            }
            Way::Blizzard => {
                // Snow that the wind drives across the panel.
                let wide = self.w / self.unit;
                tx = ((q1 + secs * (0.25 + 0.45 * q2)).rem_euclid(1.0) - 0.5) * (wide + 0.2);
                ty = (q2 * 13.0 - secs * (0.12 + 0.1 * q1)).rem_euclid(1.0) * 1.25 - 0.1
                    + 0.05 * libm::sin(3.0 * secs + 9.0 * q1 + 4.0 * tx);
                tz = 0.6 * (q1 * 5.0).rem_euclid(1.0) - 0.3;
            }
            Way::Burst => {
                // A galaxy of three arms, flung out too far at first.
                let off = 0.12 + 0.75 * q1.sqrt();
                let a = (q2 * 3.0).floor() * TAU / 3.0
                    + 2.6 * off
                    + 1.3 * (q2 * 3.0).rem_euclid(1.0)
                    + secs * 1.1 / (0.3 + off);
                let rad = off * (1.0 + 0.7 * libm::exp(-1.2 * secs) + 0.12 * s.kick);
                tx = rad * libm::cos(a);
                tz = rad * libm::sin(a);
                ty = 0.52
                    + 0.16 * ((q1 * 7.0).rem_euclid(1.0) - 0.5) * (1.1 - off)
                    + 0.14 * tx
                    + 0.3 * tz;
            }
        }
        (x + (tx - x) * m, y + (ty - y) * m, z + (tz - z) * m, m)
    }

    pub(super) fn draw_trunk(&mut self) {
        let (x0, y0) = self.project(0.0, 0.0, 0.0);
        let (_, y1) = self.project(0.0, self.tiers[TIERS - 1].root + 0.03, 0.0);
        let unit = self.unit;
        for y in y1.floor() as i32..=y0.floor() as i32 {
            let y = f64::from(y);
            let flare = f64::max(0.0, (y - y0) / (0.05 * unit) + 1.0);
            let wide = (0.022 * (y - y1) / (y0 - y1 + 1.0) + 0.012 * flare) * unit;
            let up = (y0 - y) / unit;
            let lean = self.bend * up * up * unit;
            let half = wide.floor() as i32;
            for x in -half..=half {
                let level = if x < 0 { 3 } else { 2 };
                self.put(
                    x0 + lean + f64::from(x),
                    y,
                    shade(&self.p.trunk, level),
                    level,
                );
            }
        }
    }

    // The wood of a bough at angle a, with some snow on it.
    fn draw_bough(&mut self, b: &Bough, a: f64) {
        let t = self.tiers[b.tier];
        let (ca, sa) = (libm::cos(a), libm::sin(a));
        let wood = shade(&self.p.trunk, 3 + (sa + 0.5).floor() as Level);
        let snow = shade(&self.p.snow, 3 + (1.5 * sa + 0.5).floor() as Level);
        let snowy = b.angle.rem_euclid(1.0) < 0.6;
        let (mut x0, mut y0) = (0.0, 0.0);
        for q in 0..=5 {
            let f = f64::from(q) / 5.0;
            let r = t.reach * f;
            let (x1, y1) = self.project(r * ca, t.bough_y(f), r * sa);
            if q > 0 {
                self.line(x0, y0, x1, y1, wood, 1);
                if q > 2 && snowy {
                    self.line(x0, y0 - 1.0, x1, y1 - 1.0, snow, 2);
                }
            }
            (x0, y0) = (x1, y1);
        }
    }

    // A bough while the tree is apart, all around. Some of its needles glow
    // in the colors of the lights.
    fn fly(&mut self, s: &State, b: &Bough) {
        let t = self.tiers[b.tier];
        let a = b.angle + s.spin;
        let (ca, sa) = (libm::cos(a), libm::sin(a));
        if sa > -0.5 && self.beats_in < 4.0 + 3.0 * t.root {
            self.draw_bough(b, a);
        }
        let leaves = self.leafy[b.tier];
        for i in (0..b.needles.len()).step_by(self.lod + 1) {
            let n = &b.needles[i];
            let (r, sd, q1) = (n.r, n.side, n.order);
            let q2 = (q1 * 97.0).rem_euclid(1.0);
            let (x, y, z, m) =
                self.warp(s, r * ca - sd * sa, t.root + n.y, r * sa + sd * ca, q1, q2);
            let (sx, sy) = self.project(x, y, z);
            // It may have yet to grow.
            if q1 > leaves {
                continue;
            }
            if m < 0.2 {
                let level = ((n.light + 0.5 + 0.9 * sa).floor() as Level).clamp(1, 6);
                let ramp = if level > 4 { self.p.tip } else { self.p.needle };
                let k = shade(&ramp, level);
                if sa > -0.3 {
                    if let Some(c) = self.put(sx, sy, k, level) {
                        self.cover[c] = self.p.body;
                    }
                    let out = if x > 0.0 { 1.0 } else { -1.0 };
                    self.put(sx + out, sy + 1.0, k, level);
                    self.put(sx - out, sy + 1.0, k, level);
                }
            } else {
                let level = ((3.5 + 1.8 * z + 2.0 * s.kick * q2).floor() as Level).clamp(2, LIT);
                let ramp = if i % 3 == 0 {
                    self.p.light[(q2 * 4.0) as usize]
                } else if self.way == Way::Blizzard {
                    self.p.snow
                } else {
                    self.p.spark
                };
                let k = shade(&ramp, level);
                self.put(sx, sy, k, level);
                if m > 0.95 && q2 < 0.15 {
                    self.put(sx + 1.0, sy, k, level);
                }
            }
        }
    }

    // The needles on the near side, and some of the far one at the edges.
    // They are dark close to the trunk and bright at the tips, so every
    // tier stands out from the one above it.
    fn draw_bough_needles(&mut self, s: &State, b: &Bough) {
        let (unit, lod, body) = (self.unit, self.lod, self.p.body);
        let (shades, tip, snow) = (self.p.needle, self.p.tip, self.p.snow);
        // Length of a needle: a large panel has no more of them, only
        // longer.
        let long = ((unit / 90.0).floor() as i32 + lod as i32 - 1).clamp(1, 4);
        let glitter = hat_flash(s, 0.1);
        let a = b.angle + s.spin;
        let (ca, sa) = (libm::cos(a), libm::sin(a));
        let (mut g, leaves, since) = (self.grown[b.tier], self.leafy[b.tier], self.shed[b.tier]);
        if leaves < 0.5 && sa > -0.5 {
            self.draw_bough(b, a);
        }
        if sa <= -0.3 || g <= 0.02 && since.is_none() {
            return;
        }
        let t = self.tiers[b.tier];
        if since.is_some() {
            g = f64::max(g, if leaves < 1.0 { 1.0 } else { 0.0 });
        }
        let k = unit * FOCAL / (FOCAL - 0.6 * t.reach * sa);
        let base_x = self.foot_x + self.bend * t.root * t.root * k;
        let base_y = self.foot_y - t.root * self.squash * self.cp * k;
        let yk = self.cp * k * g * (1.0 + 0.28 * s.hop);
        let g = g * (2.0 - self.squash);
        let (xr, xs) = (ca * k * g, -sa * k * g);
        let (yr, ys) = (sa * self.sp * k * g, ca * self.sp * k * g);
        let depth = 0.5 + 0.9 * sa;
        for i in (0..b.needles.len()).step_by(lod) {
            let n = &b.needles[i];
            // A needle has grown, or is an old one that still falls.
            let mut fell = 0.0;
            let mut there = n.order <= leaves;
            if !there && let Some(since) = since {
                fell = since - SHED * n.order;
                there = fell < FALL;
            }
            if !there {
                continue;
            }
            let (r, sd) = (n.r, n.side);
            let mut x = base_x + r * xr + sd * xs;
            let mut y = base_y + r * yr + sd * ys - n.y * yk;
            if fell > 0.0 {
                // They tumble down to the snow and stay there.
                let low = self.foot_y + r * yr + sd * ys;
                y = f64::min(low, y + GRAVITY * fell * fell * unit);
                x = x
                    + 0.02 * unit * libm::sin(9.0 * fell + (i + 1) as f64) * fell
                    + s.wind * fell * 0.2 * unit;
            }
            let mut level = ((n.light + depth).floor() as Level).clamp(1, 6);
            if glitter > 0.0 && (n.order * 31.0 + glitter * 0.137).rem_euclid(1.0) < 0.05 {
                level = 6;
            }
            let ink = if n.cap < s.snowed {
                level = Level::min(5, level + 1);
                shade(&snow, level)
            } else {
                shade(if level > 4 { &tip } else { &shades }, level)
            };
            if let Some(c) = self.put(x, y, ink, level)
                && fell <= 0.0
            {
                self.cover[c] = body;
            }
            // A needle points out and down.
            let way = if sd * xs + 0.3 * r * xr > 0.0 {
                1.0
            } else {
                -1.0
            };
            for q in 1..=long {
                let q = f64::from(q);
                self.put(x + way * q, y + q, ink, level);
            }
        }
    }

    // While the tree is apart, a tier that hasn't left yet or is back is
    // drawn as usual. The times are those of warp.
    pub(super) fn draw_needles(&mut self, s: &State) {
        let boughs = std::mem::take(&mut self.boughs);
        for b in &boughs {
            let top = self.tiers[b.tier].root;
            let leaves = if self.way == Way::Twister {
                1.6 * (1.0 - top)
            } else {
                0.0
            };
            if s.apart.is_some() && self.beats_in > leaves && self.beats_in < 5.3 + 2.6 * top {
                self.fly(s, b);
            } else {
                self.draw_bough_needles(s, b);
            }
        }
        self.boughs = boughs;
    }

    // Where an ornament is on the panel, also while the tree is apart.
    fn place(&self, s: &State, x: f64, y: f64, z: f64, q1: f64, q2: f64) -> (f64, f64) {
        if s.apart.is_none() {
            return self.project(x, y, z);
        }
        let (x, y, z, _) = self.warp(s, x, y, z, q1, q2);
        self.project(x, y, z)
    }

    // The string of lights. A kick runs up it, a snare lights every other
    // bulb, and the colors move on by one with each bar.
    pub(super) fn draw_chain(&mut self, s: &State) {
        let run = (s.clock - s.kick_at) / 0.4;
        let bar = (s.beats / 4) as usize;
        let snare = s.snap > 0.15;
        // The light run: a comet that climbs the lights twice.
        let comet = match &s.event {
            Some(e) if e.kind == Kind::Lights => Some((2.0 * e.u).rem_euclid(1.0) * 1.05),
            _ => None,
        };
        let wide = if self.small > 0.5 {
            0
        } else {
            i32::max(1, (self.unit / 110.0) as i32)
        };
        // A small panel has no room for all of them. An odd step keeps all
        // colors and both sides of the snare.
        let every = usize::max(1, ((70.0 + 50.0 * self.small) / self.unit).ceil() as usize);
        let every = every + 1 - every % 2;
        for i in (1..=(s.chain * BULBS as f64) as usize).step_by(every) {
            let q = i as f64;
            let u = (q - 0.5) / BULBS as f64;
            let (a, rad, y) = chain_at(u);
            let a = a + s.spin;
            let sa = libm::sin(a);
            if sa <= -0.12 && s.apart.is_none() {
                continue;
            }
            let (x, sy) = self.place(
                s,
                rad * libm::cos(a),
                y,
                rad * sa,
                hash(q, 11.0),
                hash(q, 12.0),
            );
            let mut color = (i + bar) % 4;
            let mut level = 4 + (1.4 * sa + 0.4).floor() as Level;
            let mut amount = 1.0 + 1.2 * sa;
            let head = comet.map(|comet| comet - u);
            if hash(q, 9.0) >= s.lit {
                (level, amount) = (1, 0.0);
            } else if let Some(head) = head
                && (0.0..0.22).contains(&head)
            {
                (level, amount) = (LIT, 4.0);
                if head < 0.06 {
                    color = STAR_LIGHT;
                }
            } else if (run - u).abs() < 0.07 {
                (level, amount) = (LIT, 4.0);
            } else if snare && i % 2 == s.snare_side {
                (level, amount) = (LIT, 3.0);
            }
            let k = shade(&self.p.light[color], level);
            for dx in 0..=wide {
                for dy in 0..=wide {
                    self.put(x + f64::from(dx), sy + f64::from(dy), k, LIT);
                }
            }
            self.shine(x, sy, color, amount);
        }
    }

    pub(super) fn draw_powder(&mut self, s: &State) {
        for d in s.powder.iter().flatten() {
            let (x, y) = self.project(d.x, d.y, d.z);
            let level = ((4.0 + 4.0 * d.z).floor() as Level).clamp(2, 6);
            self.put(x, y, shade(&self.p.snow, level), level);
        }
    }

    fn draw_bauble(
        &mut self,
        x: f64,
        y: f64,
        radius: f64,
        color: usize,
        level: Level,
        amount: f64,
    ) {
        let ramp = self.p.light[color];
        let reach = radius.ceil() as i32;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (dx, dy) = (f64::from(dx), f64::from(dy));
                if dx * dx + dy * dy <= radius * radius + 0.4 {
                    // Round: lit from the top left.
                    let l = level - ((dx + dy) / radius * 1.1 + 0.5).floor() as Level;
                    self.put(x + dx, y + dy, shade(&ramp, l.clamp(2, LIT)), LIT + 1);
                }
            }
        }
        if radius > 1.5 {
            let hot = shade(&self.p.hot, 6);
            self.put(x - 0.4 * radius, y - 0.4 * radius, hot, LIT + 2);
        }
        self.shine(x, y, color, amount);
        if amount > 2.5 && self.small < 0.5 {
            self.shine(x - 2.0, y, color, amount - 2.0);
            self.shine(x + 2.0, y, color, amount - 2.0);
        }
    }

    pub(super) fn draw_baubles(&mut self, s: &State) {
        // Not a step of 4, or they would all have the same color.
        let every = if self.small > 0.5 {
            5
        } else if self.unit > 50.0 {
            1
        } else {
            2
        };
        for (i, b) in s.baubles.iter().enumerate() {
            let i = i + 1;
            let a = b.angle + s.spin;
            let (mut ca, mut sa) = (libm::cos(a), libm::sin(a));
            let off = s.off_at[b.part].or(s.apart.as_ref().and_then(|apart| apart.fallen[b.part]));
            let age = s.up_at[b.part].map_or(-1.0, |up| s.time - up - b.wait);
            let fell = off.map_or(-1.0, |off| s.time - off - b.wait);
            // On the ground it doesn't turn with the tree, and a drop picks
            // it up from there.
            let down = if fell > 0.0 {
                1.0 - smooth(self.beats_in)
            } else {
                0.0
            };
            if down > 0.0 {
                let lie = b.angle + s.off_spin[b.part];
                ca += (libm::cos(lie) - ca) * down;
                sa += (libm::sin(lie) - sa) * down;
            }
            let seen = sa > -0.15 || fell > 0.0 || s.apart.is_some();
            if !seen || age <= 0.0 || i % every != 0 {
                continue;
            }
            let mut loud = s.level[b.band] * s.lit;
            let pop = 1.0 - libm::exp(-9.0 * age) * libm::cos(14.0 * age);
            let (mut reach, mut high) = (b.reach, b.y);
            if down > 0.0 {
                loud *= 1.0 - 0.6 * down;
                reach += b.roll * (1.0 - libm::exp(-1.2 * fell)) * down;
                high += (bounce_y(high, fell) - high) * down;
            }
            let q = i as f64;
            let (x, y) = self.place(
                s,
                reach * ca,
                high,
                reach * sa,
                hash(q, 13.0),
                hash(q, 14.0),
            );
            let sway = (1.0 - down) * (0.006 + 0.03 * s.wind.abs()) * self.unit;
            let x = x + sway * libm::sin(4.0 * s.time + 2.4 * q);
            let y = f64::min(y, self.h - 2.0);
            let radius = f64::max(
                1.0,
                b.size * self.unit * (0.85 + 0.3 * loud + 0.15 * sa) * pop,
            );
            let color = ((b.color + s.hue[b.part]) % 4) as usize;
            let level = 3 + (s.lit + 2.0 * loud + 0.5).floor() as Level;
            self.draw_bauble(x, y, radius, color, level, s.lit + 3.0 * loud);
        }
    }

    // The star: five points that turn with the tree, and rays on the beat.
    pub(super) fn draw_star(&mut self, s: &State) {
        let Some(up) = s.up_at[STAR] else { return };
        // It comes down from above and lands with a bounce.
        let mut age = s.time - up;
        if let Some(off) = s.off_at[STAR] {
            // It leaves the way it came.
            let gone = s.time - off;
            if gone > 1.0 {
                return;
            }
            age = f64::max(0.0, 0.5 - gone);
        }
        let high = 1.02 + 0.6 * libm::exp(-5.0 * age) * libm::cos(7.0 * age).abs();
        let (x, y) = self.place(s, 0.0, high, 0.0, 0.02, 0.5);
        let radius = f64::max(2.5, 0.05 * self.unit * (1.0 + 0.25 * s.kick));
        let flat = 0.55 + 0.45 * libm::cos(s.spin).abs();
        let gold = self.p.star;
        for i in 0..10 {
            let q = f64::from(i);
            let (a0, a1) = (q * PI / 5.0 - PI / 2.0, (q + 1.0) * PI / 5.0 - PI / 2.0);
            let (r0, r1) = if i % 2 == 0 {
                (radius, 0.45 * radius)
            } else {
                (0.45 * radius, radius)
            };
            let (x0, y0) = (libm::cos(a0) * r0 * flat, libm::sin(a0) * r0);
            let (x1, y1) = (libm::cos(a1) * r1 * flat, libm::sin(a1) * r1);
            // Filled from the middle out.
            let steps = radius.ceil();
            for q in 0..=steps as usize {
                let f = q as f64 / steps;
                let (ex, ey) = (x + x0 + (x1 - x0) * f, y + y0 + (y1 - y0) * f);
                self.line(x, y, ex, ey, shade(&gold, 6), LIT + 2);
            }
        }
        self.put(x, y, shade(&self.p.hot, 6), LIT + 3);
        let glow = (s.kick + s.snap) * s.lit;
        for i in 0..8 {
            let a = f64::from(i) * PI / 4.0 + 0.3 * s.spin;
            let (ca, sa) = (libm::cos(a), libm::sin(a));
            let from = radius * 1.35;
            let long = if i % 2 == 0 { 0.035 } else { 0.02 };
            let to = from + self.unit * long * (0.4 + glow);
            self.line(
                x + ca * from,
                y + sa * from,
                x + ca * to,
                y + sa * to,
                shade(&gold, 4),
                4,
            );
        }
        let around: i32 = if self.small > 0.5 { 0 } else { 1 };
        for dx in -around..=around {
            for dy in -around..=around {
                // Less of it to the sides.
                let amount = 2.0 * s.lit + 2.0 * glow - f64::from(dx.abs()) - f64::from(dy.abs());
                let (dx, dy) = (f64::from(2 * dx), f64::from(4 * dy));
                self.shine(x + dx, y + dy, STAR_LIGHT, amount);
            }
        }
    }

    // When the star is back, a ring of light runs out from it.
    pub(super) fn draw_ring(&mut self, s: &State) {
        let u = (s.time - s.landed_at) / 0.9;
        if u >= 1.0 {
            return;
        }
        let (x, y) = self.project(0.0, 1.02, 0.0);
        let rad = (0.1 + 1.6 * u) * self.unit;
        let level = ((f64::from(LIT) * (1.0 - u)).floor() as Level + 1).clamp(1, LIT);
        let k = shade(&self.p.spark, level);
        for i in 0..120 {
            let a = f64::from(i) / 120.0 * TAU;
            self.put(x + rad * libm::cos(a), y + 0.45 * rad * libm::sin(a), k, 5);
        }
    }
}
