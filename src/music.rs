use crate::state::{BANDS, Cue, FLUX_LEN, NEVER, SILENCE_STOP, State, TICK, per_tick};

// The tempo is read every TEMPO_EVERY ticks. Hi-hats count half in the flux,
// or the eighths pass for the beat.
const TEMPO_EVERY: u32 = 20;
const FLUX_WEIGHT: [f64; 3] = [1.0, 1.0, 0.5];
// The drums, in the order of the onsets.
const KICK: usize = 0;
const SNARE: usize = 1;

const KICK_GAP: f64 = 0.5; // s between steps on kicks, while there is no tempo
const IDLE_GAP: f64 = 0.6; // s between steps to music without a beat

// A drop: the short energy average jumps above the long one.
const DROP_RATIO: f64 = 1.5;
const DROP_FLOOR: f64 = 0.12;
const DROP_GAP: f64 = 8.0; // s between drops
const DROP_WARMUP: f64 = 4.0; // s of music before a drop counts
const DROP_RISE: f64 = 0.15;
const DROP_FADE: f64 = 2.0;
const DROP_LIFE: f64 = 5.0;
pub(crate) const SILENCE: f64 = 0.02;
const MUTE: f64 = 0.3; // s without hits after a pause, while the bands rise again
// A lift is a drop too: the music comes back to LIFT_BACK of its long
// average after LIFT_BREAK s below LIFT_LOW of it, or a part is LIFT_LOUD
// times as loud. A chorus after a verse, a drop after a break.
const LIFT_BREAK: f64 = 1.5;
const LIFT_LOW: f64 = 0.6;
const LIFT_BACK: f64 = 0.8;
const LIFT_LOUD: f64 = 1.25;

const LEAD: f64 = 0.03; // s a predicted beat comes early, as the bands lag the sound
const SURE: f64 = 0.75; // confidence from which a predicted beat thumps in full
const OFF_GRID: f64 = 0.35; // a kick off the beat thumps this much, once the beat is sure
const HIT_TYPICAL: f64 = 0.6; // strength of a hit as strong as the recent ones
const HAT_WAIT: u32 = 2; // ticks after a snare without hi-hats

const BAND_RELAX: f64 = 0.08; // how fast the range of a band closes in, per second
const BAND_SPAN: f64 = 0.12; // its least width

// The rates per second. They go through per_tick where they are used.
const K_LOUD: f64 = 1.5;
const K_LEVEL_UP: f64 = 12.0;
const K_LEVEL_DOWN: f64 = 6.0;
const K_FAST: f64 = 4.0;
pub(crate) const K_SLOW: f64 = 0.15;
const K_MID: f64 = 0.5;
const K_LONG: f64 = 0.05;
const K_THUMP: f64 = 8.0;
const K_SNAP: f64 = 11.0;
const K_OWED: f64 = 6.0;

// The clock runs on its own and is only steered by the readings, so one
// that is off can't make it stumble. It takes on a new tempo that was read
// HOP times in a row, or FLIP times for half or double its own. A reading
// off the beat SNAP times in a row moves it there.
const SLOW_BEAT: f64 = 0.7; // s
const HOP: u32 = 4;
const FLIP: u32 = 10;
const SNAP: u32 = 3;
const PULL: f64 = 0.25;
const PULL_PERIOD: f64 = 0.2;

// cliamp smooths the bands with a faster attack than release and hands them
// over at the end of a frame. These are its two rates.
const EASE_UP: f64 = 34.0;
const EASE_DOWN: f64 = 10.0;

// In a pause everything slows to a stop within HUSH s, then the picture
// stands still: cliamp redraws a paused plugin only every 1.5 s, so anything
// still moving would jump.
const HUSH: f64 = 1.0;

// How far x is from the nearest whole number, -0.5..0.5.
fn off_grid(x: f64) -> f64 {
    x - (x + 0.5).floor()
}

impl State {
    // Tracks each band within its recent range. Returns the overall level.
    fn track_levels(&mut self, bands: &[f64; BANDS]) -> f64 {
        let (lo, hi, level) = (&mut self.band_min, &mut self.band_max, &mut self.level);
        let mut loud = 0.0;
        for i in 0..BANDS {
            let b = bands[i];
            hi[i] = f64::max(b, hi[i] - BAND_RELAX * TICK);
            lo[i] = f64::min(b, lo[i] + BAND_RELAX * TICK);
            let v = (b - lo[i]) / f64::max(hi[i] - lo[i], BAND_SPAN);
            let old = level[i];
            level[i] = old + (v - old) * per_tick(if v > old { K_LEVEL_UP } else { K_LEVEL_DOWN });
            loud += v / BANDS as f64;
        }
        loud
    }

    fn thump(&mut self, strength: f64) {
        self.thump = f64::max(self.thump, strength);
    }

    // A beat the tree bounces on, period s before the next.
    fn pulse(&mut self, amp: f64, period: f64) {
        if self.quiet < SILENCE_STOP {
            self.pulse_at = self.time;
            self.pulse_amp = amp;
            self.pulse_p = period;
            self.waves[self.wave_n] = self.time;
            self.wave_n = (self.wave_n + 1) % self.waves.len();
        }
    }

    // A step of the tree, which world takes up.
    fn cue_step(&mut self) {
        if self.quiet < SILENCE_STOP {
            self.step_at = self.time;
            self.cues.push(Cue::Step);
        }
    }

    // Steers the clock by the tempo that was just read.
    fn steer(&mut self) {
        let clock = &mut self.ticker;
        if self.beat <= 0.0 || self.confidence < 0.5 {
            clock.unsure += 1;
            if clock.unsure > 16 {
                clock.period = 0.0; // eight seconds without a beat
            }
            return;
        }
        clock.unsure = 0;
        let now = (self.clock + LEAD - self.beat_at) / self.beat;
        if clock.period == 0.0 {
            clock.period = self.beat;
            clock.pos = now - now.floor();
            return;
        }
        let ratio = self.beat / clock.period;
        if (ratio - 1.0).abs() < 0.07 {
            clock.period += (self.beat - clock.period) * PULL_PERIOD;
            clock.rival_count = 0;
            let off = off_grid(now - clock.pos);
            if off.abs() < 0.25 {
                clock.owed = off * PULL;
                clock.off_count = 0;
            } else {
                // The off-beat reads as a beat now and then.
                clock.off_count += 1;
                if clock.off_count >= SNAP {
                    clock.owed = off;
                    clock.off_count = 0;
                }
            }
            return;
        }
        if (self.beat - clock.rival).abs() < 0.07 * clock.rival {
            clock.rival_count += 1;
        } else {
            clock.rival = self.beat;
            clock.rival_count = 1;
        }
        let octave = (ratio - 2.0).abs() < 0.14 || (ratio - 0.5).abs() < 0.04;
        if clock.rival_count >= if octave { FLIP } else { HOP } {
            clock.period = self.beat;
            clock.rival_count = 0;
            clock.pos = clock.pos.floor() + now - now.floor();
        }
    }

    // Moves the clock by a tick. A beat bounces the tree and steps it.
    fn run_clock(&mut self) {
        let clock = &mut self.ticker;
        if clock.period == 0.0 {
            return;
        }
        let period = clock.period;
        let paid = clock.owed * per_tick(K_OWED);
        clock.owed -= paid;
        let was = clock.pos;
        let before = was.floor();
        // It may fall back a little, but never below the beat it is in.
        clock.pos = f64::max(before, was + TICK / period + paid);
        let pos = clock.pos;
        // After a jump the next beat may come right away. It waits for its
        // turn.
        if pos.floor() > before && self.time - self.pulse_at > 0.55 * period {
            self.thump(f64::min(1.0, self.confidence / SURE));
            self.pulse(1.0, period);
            self.beats += 1;
            self.cue_step();
        } else if period > SLOW_BEAT && before + 0.5 > was && pos >= before + 0.5 {
            // Slow music steps on the half beat, too.
            self.cue_step();
        }
    }

    // To music without drums it steps on its own.
    fn free_steps(&mut self) {
        if !self.locked() && self.time - self.step_at >= IDLE_GAP {
            self.cue_step();
        }
    }

    // A drum was hit, `over` times as hard as it takes.
    fn on_hit(&mut self, part: usize, over: f64) {
        // Rated against the recent hits, or every kick looks hard.
        let usual = self.typical[part];
        let mut strength = HIT_TYPICAL;
        if usual > 0.0 {
            strength = f64::min(1.0, HIT_TYPICAL * over / usual);
            self.typical[part] = usual + (over - usual) * 0.2;
        } else {
            self.typical[part] = over;
        }
        match part {
            KICK => {
                // While the tempo is unsure the tree bounces on the kicks.
                let gap = self.clock - self.kick_at;
                if !self.locked() && self.time - self.pulse_at > 0.25 {
                    let period = if gap < 1.0 { gap.clamp(0.3, 0.9) } else { 0.5 };
                    self.pulse(0.6 + 0.4 * strength, period);
                }
                self.kick_at = self.clock;
                if self.locked() && off_grid(self.ticker.pos).abs() > 0.2 {
                    strength *= OFF_GRID;
                }
                self.thump(strength);
                if !self.locked() && self.time - self.step_at >= KICK_GAP {
                    self.cue_step();
                }
            }
            SNARE => {
                self.snare_side = 1 - self.snare_side;
                self.snap = f64::max(self.snap, strength);
                // The highs of a snare may rise a tick before its mids. Take
                // that hi-hat back.
                if self.clock - self.hat_at < (f64::from(HAT_WAIT) + 0.5) * TICK {
                    self.hat_count -= 1;
                    self.hat_at = NEVER;
                }
            }
            _ => {
                self.hat_count += 1;
                self.hat_at = self.clock;
            }
        }
    }

    // Kick, snare and hi-hat are rises, not levels, so a loud bass line
    // doesn't hide the kicks.
    fn detect_hits(&mut self, bands: &[f64; BANDS]) {
        let mut flux = 0.0;
        if self.has_prev {
            for part in 0..self.onsets.len() {
                // A snare is noise from the mids up: highs right after it
                // are no hi-hat.
                let free = part <= SNARE || self.onsets[SNARE].since > HAT_WAIT;
                let o = &mut self.onsets[part];
                let mut rise = 0.0;
                for i in o.from..=o.to {
                    rise += f64::max(0.0, bands[i] - self.prev[i]);
                }
                flux += rise * FLUX_WEIGHT[part];
                o.over = rise / f64::max(o.mean + o.k * o.dev, o.floor);
                o.mean = o.mean * 0.92 + rise * 0.08;
                o.dev = o.dev * 0.92 + (rise - o.mean).abs() * 0.08;
                let hit = o.over > 1.0 && o.since + 1 >= o.gap && free;
                o.since = if hit { 0 } else { o.since + 1 };
                let over = o.over;
                if hit && self.mute <= 0.0 {
                    self.on_hit(part, over);
                }
            }
        }
        self.has_prev = true;
        self.prev = *bands;
        self.flux_head = (self.flux_head + 1) % FLUX_LEN;
        self.flux[self.flux_head] = flux;
        self.kflux[self.flux_head] = f64::min(3.0, self.onsets[KICK].over);
    }

    // Drops in the raw energy. On a drop the tree comes apart.
    fn detect_drop(&mut self, energy: f64) {
        if energy < SILENCE {
            self.heard = 0.0;
            self.quiet += TICK;
        } else {
            self.quiet = 0.0;
            if self.heard == 0.0 {
                // A track that starts out of silence is no drop.
                self.energy_fast = energy;
                self.energy_slow = energy;
                self.energy_mid = energy;
                self.energy_long = energy;
                self.low = 0.0;
                self.loud_part = false;
            }
            self.heard += TICK;
        }
        // During warm-up the long averages follow as fast as the short one.
        let warm = self.heard < DROP_WARMUP;
        let rate = |slow| per_tick(if warm { K_FAST } else { slow });
        self.energy_fast += (energy - self.energy_fast) * per_tick(K_FAST);
        self.energy_slow += (energy - self.energy_slow) * rate(K_SLOW);
        self.energy_mid += (energy - self.energy_mid) * rate(K_MID);
        self.energy_long += (energy - self.energy_long) * rate(K_LONG);
        let long = f64::max(self.energy_long, SILENCE);
        self.swell = ((self.energy_mid / long - 1.0) * 2.5).clamp(-1.0, 1.0);
        // Only the start of a loud part counts.
        let mut lift = !self.loud_part && self.energy_mid > LIFT_LOUD * long;
        if lift {
            self.loud_part = true;
        } else if self.energy_mid < long {
            self.loud_part = false;
        }
        if self.energy_fast < LIFT_LOW * long {
            self.low += TICK;
        } else if self.energy_fast > LIFT_BACK * long {
            lift = lift || self.low >= LIFT_BREAK;
            self.low = 0.0;
        }
        let jump = (self.energy_fast > DROP_RATIO * self.energy_slow || lift)
            && self.energy_fast > DROP_FLOOR;
        if jump && !warm && self.clock - self.drop_at > DROP_GAP {
            self.drop_at = self.clock;
            self.cues.push(Cue::Drop);
        }
        let age = self.clock - self.drop_at;
        self.drop = if !(0.0..=DROP_LIFE).contains(&age) {
            0.0
        } else if age < DROP_RISE {
            age / DROP_RISE
        } else {
            libm::exp(-(age - DROP_RISE) / DROP_FADE)
        };
    }

    // The bands at share `after` of the way through a frame of span s.
    fn between(&self, bands: &[f64; BANDS], after: f64, span: f64) -> [f64; BANDS] {
        let eased =
            |rate: f64| (1.0 - libm::exp(-rate * after * span)) / (1.0 - libm::exp(-rate * span));
        let (up, down) = (eased(EASE_UP), eased(EASE_DOWN));
        let from = &self.last_bands;
        let mut mid = [0.0; BANDS];
        for i in 0..BANDS {
            let change = bands[i] - from[i];
            mid[i] = from[i] + change * if change > 0.0 { up } else { down };
        }
        mid
    }

    // One tick of playback.
    fn step(&mut self, bands: &[f64; BANDS]) {
        self.hush = 1.0;
        self.slow = 0.0;
        self.loud += (self.track_levels(bands) - self.loud) * per_tick(K_LOUD);
        self.clock += TICK;
        self.time += TICK;
        if !self.playing {
            // The bands rise out of the pause. That is no drum hit.
            self.has_prev = false;
            self.mute = MUTE;
            self.playing = true;
        }
        self.mute = f64::max(0.0, self.mute - TICK);
        self.thump -= self.thump * per_tick(K_THUMP);
        self.snap -= self.snap * per_tick(K_SNAP);
        self.detect_hits(bands);
        self.since_tempo += 1;
        if self.since_tempo >= TEMPO_EVERY {
            self.since_tempo = 0;
            self.estimate_tempo();
            self.steer();
        }
        self.run_clock();
        let mut sum = 0.0;
        for b in bands {
            sum += b;
        }
        self.detect_drop(sum / BANDS as f64);
        self.update_calm(
            (bands[BANDS - 3] + bands[BANDS - 2] + bands[BANDS - 1]) / 3.0,
            sum / BANDS as f64,
        );
        self.free_steps();
        self.world(true);
    }

    // The ticks of one frame of playback. The last one gets the bands as
    // cliamp gave them, the ticks before it the bands on the way there.
    pub fn play(&mut self, bands: &[f64; BANDS], steps: usize) {
        // A NaN or an infinity would spread through the levels into every
        // color.
        let bands = &bands.map(|b| {
            if b.is_finite() {
                b.clamp(0.0, 4.0)
            } else {
                0.0
            }
        });
        if !self.playing {
            // Nothing to ease from after a pause.
            self.last_bands = *bands;
        }
        for i in 1..steps {
            let mid = self.between(bands, i as f64 / steps as f64, steps as f64 * TICK);
            self.step(&mid);
        }
        self.step(bands);
        self.last_bands = *bands;
    }

    // One tick of a pause. Returns whether anything moved.
    pub fn rest(&mut self) -> bool {
        self.playing = false;
        if self.hush <= 0.0 {
            return false;
        }
        self.hush = f64::max(0.0, self.hush - TICK / HUSH);
        self.slow += TICK * self.hush * self.hush;
        if self.slow < TICK {
            return true;
        }
        self.slow -= TICK;
        self.time += TICK;
        self.thump -= self.thump * per_tick(K_THUMP);
        self.snap -= self.snap * per_tick(K_SNAP);
        self.pulse_amp -= self.pulse_amp * per_tick(K_THUMP);
        self.world(false);
        true
    }
}
