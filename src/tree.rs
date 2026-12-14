use crate::state::{
    Apart, BANDS, Cue, Event, FIRST_GROUP, FIRST_PARTS, Kind, LENGTHS, PARTS, POWDER, Powder,
    SILENCE_STOP, STAR, State, TICK, TIERS, Way, girth, hash, per_tick, toward,
};
use std::f64::consts::{PI, TAU};

// The tree puts up as many parts per step as it takes to be done in
// GROW_STEPS.
const GROW_STEPS: usize = 8;
const GROW_WAIT: f64 = 0.75; // s without a step, after which it takes one on its own

// A break takes down one part per step, but leaves the lowest needles.
const LEAST_PARTS: usize = 2;

// A drop takes the whole tree apart and puts it back together within
// MOVE_BEATS. Whatever was missing is there again after it.
pub const MOVE_BEATS: f64 = 8.0;
const LONG_BEAT: f64 = 0.52; // above this many s a beat, half as many
const WAYS: [Way; 3] = [Way::Burst, Way::Twister, Way::Blizzard];

// With a new track the tree sheds everything from the top down, and LEAVE s
// later grows again in other colors, while the last needles still fall.
const LEAVE: f64 = 0.8;

// In the groove something happens every EVENT_EVERY beats, for EVENT_BEATS.
const EVENT_EVERY: u32 = 16;
pub const EVENT_BEATS: f64 = 4.0;
const KINDS: [Kind; 3] = [Kind::Whirl, Kind::Gust, Kind::Lights];

impl State {
    fn build_up(&mut self) {
        if self.built == PARTS {
            return;
        }
        let steps = GROW_STEPS.saturating_sub(self.grow_step).max(1);
        let n = (PARTS - self.built).div_ceil(steps);
        self.grow_step += 1;
        let gap = 0.5 * self.beat_len(0.5) / n as f64;
        for i in 0..n {
            let k = self.built;
            self.built += 1;
            self.up_at[k] = Some(self.time + i as f64 * gap);
            self.off_at[k] = None;
            self.hue[k] = self.seed;
        }
        if self.built == PARTS {
            self.whole = true;
            self.grow_step = 0;
        }
    }

    // Takes part k down, at time at.
    fn take_off(&mut self, k: usize, at: f64) {
        self.off_at[k] = Some(at);
        self.off_spin[k] = self.spin;
        if k < TIERS {
            self.shed_at[k] = Some(at);
        }
    }

    fn take_down(&mut self) {
        if self.built > LEAST_PARTS {
            self.built -= 1;
            self.take_off(self.built, self.time);
        }
    }

    // n bits of powder fall off the boughs.
    fn shake(&mut self, n: usize) {
        for _ in 0..n {
            self.shaken += 1;
            let q = f64::from(self.shaken);
            let y = 0.15 + 0.75 * hash(q, 15.0);
            let a = hash(q, 16.0) * TAU;
            let rad = girth(y) * (0.6 + 0.35 * hash(q, 17.0));
            self.powder[self.shaken as usize % POWDER] = Some(Powder {
                x: rad * libm::cos(a),
                y,
                z: rad * libm::sin(a),
                v: 0.0,
                sway: hash(q, 18.0) * TAU,
            });
        }
    }

    // Snow piles up on the boughs, and a kick shakes some of it off.
    fn settle(&mut self, active: bool) {
        if self.apart.is_some() {
            self.snowed *= 1.0 - per_tick(8.0);
        } else if active && self.brk < 0.5 {
            self.snowed = f64::min(1.0, self.snowed + TICK * self.snowfall / 45.0);
        }
        if self.kick_at > self.shaken_at && self.built >= TIERS && self.snowed > 0.15 {
            self.shaken_at = self.kick_at;
            self.snowed -= 0.006;
            self.shake((1.0 + 5.0 * self.snowed * self.pulse) as usize);
        }
        for slot in &mut self.powder {
            let Some(d) = slot else { continue };
            d.v = f64::min(0.35, d.v + 0.9 * TICK);
            d.y -= d.v * TICK;
            d.x += (self.wind * 0.3 + 0.03 * libm::sin(5.0 * self.time + d.sway)) * TICK;
            if d.y <= 0.0 {
                *slot = None;
            }
        }
    }

    fn come_apart(&mut self) {
        if self.apart.is_some() {
            return;
        }
        let beat = self.beat_len(0.5);
        self.apart = Some(Apart {
            way: WAYS[self.moves as usize % WAYS.len()],
            at: self.time,
            beat: if beat > LONG_BEAT { beat / 2.0 } else { beat },
            fallen: self.off_at,
        });
        self.moves += 1;
        // What was missing comes as if it was put up now, but a bauble in
        // the snow is there already.
        for k in self.built..PARTS {
            let lies = self.off_at[k].is_some() && (FIRST_GROUP..STAR).contains(&k);
            if !lies || self.up_at[k].is_none() {
                self.up_at[k] = Some(self.time);
            }
        }
        self.off_at = [None; PARTS];
        self.brk = 0.0;
        self.built = PARTS;
        self.chain = 1.0;
        self.shake((60.0 * self.snowed) as usize);
        self.whole = true;
        self.grow_step = 0;
        self.hue = [self.seed; PARTS];
    }

    fn leave(&mut self) {
        self.leave_at = Some(self.time);
        for k in (0..self.built).rev() {
            self.take_off(k, self.time + LEAVE * (PARTS - 1 - k) as f64 / PARTS as f64);
        }
        self.built = 0;
        self.whole = false;
        self.grow_step = 0;
        self.shake((40.0 * self.snowed) as usize);
        self.snowed = 0.0;
    }

    // The tree is complete and there is music to it.
    fn in_groove(&self, active: bool) -> bool {
        active && self.built == PARTS && self.apart.is_none() && self.quiet < SILENCE_STOP
    }

    fn run_events(&mut self, active: bool) {
        if let Some(e) = &mut self.event {
            e.u = (self.time - e.at) / (EVENT_BEATS * e.beat);
            if e.u >= 1.0 || self.apart.is_some() || self.leave_at.is_some() {
                if e.kind == Kind::Lights && e.u >= 1.0 {
                    // The light jumps off the star, and the tree turns around.
                    self.landed_at = self.time;
                    self.turn_to = -self.turn_to;
                }
                self.event = None;
            }
            return;
        }
        // Only beats of the groove count towards the next one.
        if !self.in_groove(active) {
            self.event_beat = self.beats;
            self.event_at = self.time;
            return;
        }
        let due = if self.locked() {
            self.beats - self.event_beat >= EVENT_EVERY
        } else {
            self.time - self.event_at > f64::from(EVENT_EVERY) * 0.5
        };
        if !due {
            return;
        }
        self.event = Some(Event {
            kind: KINDS[self.events as usize % KINDS.len()],
            at: self.time,
            beat: self.beat_len(0.5),
            u: 0.0,
        });
        self.events += 1;
        self.event_beat = self.beats;
        self.event_at = self.time;
    }

    // Strength of an event of that kind right now, 0..1.
    pub fn event_of(&self, kind: Kind) -> f64 {
        match &self.event {
            Some(e) if e.kind == kind => libm::sin(PI * e.u.clamp(0.0, 1.0)),
            _ => 0.0,
        }
    }

    // What goes up and what comes down.
    fn direct(&mut self, active: bool) {
        // A tree that is apart comes back together first.
        if self.new_track && self.apart.is_none() {
            self.new_track = false;
            // What the last one was like doesn't count any more, or a quiet
            // start would pass for a break.
            self.heard = 0.0;
            self.low = 0.0;
            self.swell = 0.0;
            self.brk = 0.0;
            self.loud_part = false;
            if self.built > FIRST_PARTS && self.leave_at.is_none() {
                self.leave();
            }
        }
        if self.leave_at.is_some_and(|at| self.time - at > LEAVE) {
            self.leave_at = None;
            self.seed += 1;
            self.build_up();
        }
        // Without a beat it grows all the same, also in silence.
        if active && self.built < PARTS && self.brk <= 0.5 && self.time - self.step_at > GROW_WAIT {
            self.step_at = self.time;
            self.cues.push(Cue::Step);
        }
        for i in 0..self.cues.len() {
            // While it leaves it neither grows nor bursts.
            if self.leave_at.is_some() {
                break;
            }
            if self.cues[i] == Cue::Drop {
                self.come_apart();
            } else if self.apart.is_none() {
                // A break waits for an event to end.
                if self.brk > 0.5 && self.whole && self.event.is_none() {
                    self.take_down();
                } else {
                    self.build_up();
                }
            }
        }
        self.cues.clear();
        self.run_events(active);
        self.settle(active);
        if let Some(apart) = &self.apart
            && self.time - apart.at >= MOVE_BEATS * apart.beat
        {
            self.apart = None;
            self.landed_at = self.time;
        }
        // A break: the music has been quieter than usual for a while.
        let breaks = (self.low > 0.6 || self.swell < -0.6) && self.quiet < SILENCE_STOP;
        let want = if breaks { 1.0 } else { 0.0 };
        self.brk = toward(self.brk, want, if want > self.brk { 1.2 } else { 6.0 });
        let lengths = self.built.saturating_sub(TIERS).min(LENGTHS) as f64 / LENGTHS as f64;
        let pace = TICK / (2.0 * self.beat_len(0.6));
        self.chain += (lengths - self.chain).clamp(-2.0 * pace, pace);
        let on = if active && self.quiet >= SILENCE_STOP {
            0.0
        } else {
            1.0
        };
        self.lit += (on - self.lit).clamp(-TICK / 2.5, TICK / 0.6);
    }

    // The beat as the picture shows it.
    fn follow(&mut self, active: bool) {
        // The hop is a curve over the beat, deepest right on it, so it can't
        // come early or late. Without a clock it follows the kicks.
        let since = f64::max(0.0, self.time - self.pulse_at);
        let mut hop = self.pulse_amp * libm::exp(-since / 0.14);
        if self.locked() {
            let x = self.ticker.pos.rem_euclid(1.0);
            let wave = 0.5 + 0.5 * libm::cos(TAU * x);
            // It drops onto the beat faster than it springs back.
            hop = if x > 0.5 {
                wave * wave * wave
            } else {
                libm::pow(wave, 1.5)
            };
        }
        if !active || self.quiet >= SILENCE_STOP {
            hop = 0.0;
        }
        let amp = f64::min(1.0, 0.55 + 0.6 * self.loud) * self.pulse;
        self.hop = toward(self.hop, hop * amp, if self.locked() { 40.0 } else { 25.0 });
        self.env = self.pulse_amp * libm::exp(-since / (0.3 * self.pulse_p).clamp(0.07, 0.16));
        self.kick = f64::min(1.5, f64::max(self.thump, self.env) * self.pulse);
        for i in 0..BANDS {
            self.sheen[i] = toward(self.sheen[i], self.level[i], 4.0);
        }
    }

    // The wind and the turning.
    fn blow(&mut self, active: bool) {
        // A turn takes 8 beats, pushed on by each of them, and a whirl adds
        // one.
        let mut turn = TAU / (8.0 * self.beat_len(0.625));
        if self.quiet >= SILENCE_STOP || !active {
            turn *= 0.3;
        }
        self.flow += TICK * (0.8 + 0.8 * self.loud + 2.0 * self.drop + 2.0 * self.wind.abs());
        let storm = self.apart.as_ref().is_some_and(|apart| {
            apart.way == Way::Blizzard && self.time - apart.at < 5.0 * apart.beat
        });
        let gust = self.event_of(Kind::Gust);
        if gust > 0.5 && self.snowed > 0.1 && self.time.rem_euclid(0.1) < TICK {
            self.snowed -= 0.004;
            self.shake(2);
        }
        let mut wind = 0.1 * libm::sin(0.31 * self.flow)
            + 0.12 * self.loud * libm::sin(0.13 * self.flow + 1.0)
            + 0.15 * self.swell;
        if storm {
            wind = 0.9;
        } else if gust > 0.0 {
            wind = 0.75 * gust * self.turn_to;
        }
        let rate = if storm || gust > 0.0 { 4.0 } else { 1.2 };
        self.wind = toward(self.wind, wind, rate);
        self.drift += self.wind * TICK;
        self.fall += (0.13 + 0.06 * self.loud + 0.05 * self.env) * TICK;
        self.turn = toward(self.turn, self.turn_to, 0.9);
        turn *= 0.75 + 0.6 * self.env;
        let whirl = self.event_of(Kind::Whirl);
        if whirl > 0.0
            && let Some(e) = &self.event
        {
            // The sine over the event adds up to one turn.
            turn += TAU * PI / 2.0 / (EVENT_BEATS * e.beat) * whirl;
        }
        self.spin_v = toward(self.spin_v, turn * self.turn, 8.0);
        self.spin += self.spin_v * TICK;
    }

    // Moves everything by a tick. active is false in a pause.
    pub fn world(&mut self, active: bool) {
        self.direct(active);
        self.follow(active);
        self.blow(active);
    }
}
