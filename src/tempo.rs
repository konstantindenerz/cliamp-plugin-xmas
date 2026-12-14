use crate::music::{K_SLOW, SILENCE};
use crate::state::{FLUX_LEN, State, TICK, per_tick};
use std::f64::consts::SQRT_2;

// The tempo is read as a period of LAG_MIN to LAG_MAX ticks (60 to 185 BPM).
const LAG_MIN: usize = 13;
const LAG_MAX: usize = 40;
const PRIOR_WIDTH: f64 = 1.0; // octaves
// The bands can't tell a beat from half or double of it, so the period is
// folded into FOLD to 2 * FOLD s (85 to 170 BPM), 55 to 110 BPM for calm
// music. Music is calm when the top bands hold less than MUFFLED of the
// level, lively again above BRIGHT.
const FOLD: f64 = 0.5 / SQRT_2;
const FOLD_CALM: f64 = 0.55;
const MUFFLED: f64 = 0.045;
const BRIGHT: f64 = 0.06;
const FOLD_SLACK: f64 = 1.08; // how far outside the octave the beat may get before it is refolded
const SALIENT: f64 = 1.5; // best score against the mean, to count as a beat
const SAME: f64 = 0.06; // periods this close are the same tempo
// A tempo that fits this much better takes over after this many checks, and
// one that fits a bit better if it lasts longer.
const MARGIN: f64 = 1.3;
const RIVAL_WINS: u32 = 3;
const SWAY: f64 = 1.05;
const SWAY_WINS: u32 = 6;
const HOLD: f64 = 0.35; // below this share of its usual score the tempo holds
const CONF_STEP: f64 = 0.25;
const PHASES: usize = 16;

const ACF_MAX: usize = 4 * LAG_MAX + 3; // refining at four beats looks 3 ticks further
const SCORES: usize = (LAG_MAX - LAG_MIN) * 4 + 1; // periods in quarter ticks from LAG_MIN
const PAD: usize = 2; // zeros on either side of the flux

// A beat also repeats at its multiples, so half and double tempo fit the
// music just as well. The prior prefers periods close to 0.5 s.
fn prior(lag: f64) -> f64 {
    let octaves = libm::log2(lag * TICK / 0.5) / PRIOR_WIDTH;
    libm::exp(-0.5 * (octaves * octaves))
}

// Autocorrelation at a fractional lag.
fn acf_at(acf: &[f64], lag: f64) -> f64 {
    let whole = lag as usize;
    acf[whole] + (acf[whole + 1] - acf[whole]) * (lag - whole as f64)
}

// Offset of the top of a peak from its middle sample, -0.5..0.5.
fn peak_offset(before: f64, top: f64, after: f64) -> f64 {
    let bend = before - 2.0 * top + after;
    if bend < 0.0 {
        (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
    } else {
        0.0
    }
}

// How well the beat still fits: the best score near its period, near half
// of it and near double.
fn current_score(beat: f64, scores: &[f64; SCORES]) -> f64 {
    let mut best = 0.0;
    for octave in [0.5, 1.0, 2.0] {
        let ticks = beat * octave / TICK;
        let from = ((ticks * (1.0 - SAME) - LAG_MIN as f64) * 4.0).ceil();
        let to = ((ticks * (1.0 + SAME) - LAG_MIN as f64) * 4.0).floor();
        if to < 0.0 {
            continue;
        }
        let from = f64::max(0.0, from) as usize;
        let to = f64::min((SCORES - 1) as f64, to) as usize;
        for &score in scores.iter().take(to + 1).skip(from) {
            best = f64::max(best, score);
        }
    }
    best
}

// Counts a check that period won. Returns whether it has won `wins` in a
// row and takes over.
fn challenge(rival: &mut f64, count: &mut u32, period: f64, wins: u32) -> bool {
    if (period - *rival).abs() < SAME * *rival {
        *count += 1;
    } else {
        *rival = period;
        *count = 1;
    }
    if *count < wins {
        return false;
    }
    *count = 0;
    true
}

impl State {
    fn least_period(&self) -> f64 {
        if self.calm { FOLD_CALM } else { FOLD }
    }

    // Moves a period into the octave of the mood.
    fn fold_period(&self, mut period: f64) -> f64 {
        let least = self.least_period();
        if !period.is_finite() || period <= 0.0 {
            return least;
        }
        while period >= 2.0 * least {
            period /= 2.0;
        }
        while period < least {
            period *= 2.0;
        }
        period
    }

    // Calm or lively, from the share of the top bands. A change refolds the
    // beat.
    pub(crate) fn update_calm(&mut self, top: f64, all: f64) {
        if all < SILENCE {
            return;
        }
        if self.avg_all == 0.0 {
            self.avg_top = top;
            self.avg_all = all;
        }
        self.avg_top += (top - self.avg_top) * per_tick(K_SLOW);
        self.avg_all += (all - self.avg_all) * per_tick(K_SLOW);
        let share = self.avg_top / self.avg_all;
        let mut calm = self.calm;
        if share < MUFFLED {
            calm = true;
        } else if share > BRIGHT {
            calm = false;
        }
        if calm != self.calm {
            self.calm = calm;
            if self.beat > 0.0 {
                self.beat = self.fold_period(self.beat);
            }
        }
    }

    // Reads the beat from the rises of all bands, not the kicks alone: a
    // breakbeat has its kicks off the beat. The beat is the lag at which the
    // flux repeats, at its multiples too.
    pub(crate) fn estimate_tempo(&mut self) {
        // cliamp analyzes the audio every other tick, so a rise shows up a
        // tick early or late. Without smoothing those don't correlate.
        let oldest = self.flux_head + 1;
        let mut raw = [0.0; FLUX_LEN + 2 * PAD];
        let mut mean = 0.0;
        for i in 0..FLUX_LEN {
            raw[PAD + i] = self.flux[(oldest + i) % FLUX_LEN];
            mean += raw[PAD + i] / FLUX_LEN as f64;
        }
        let mut wave = [0.0; FLUX_LEN];
        let mut power = 0.0;
        for i in 0..FLUX_LEN {
            let v = (raw[i] + 2.0 * raw[i + 1] + 3.0 * raw[i + 2] + 2.0 * raw[i + 3] + raw[i + 4])
                / 9.0;
            let v = f64::max(0.0, v - mean);
            wave[i] = v;
            power += v * v;
        }
        let mut acf = [0.0; ACF_MAX + 1];
        let mut scores = [0.0; SCORES];
        let (mut best, mut lag, mut total) = (0.0, 0.0, 0.0);
        if power > 1e-6 {
            for l in LAG_MIN..=ACF_MAX {
                let mut sum = 0.0;
                for t in l..FLUX_LEN {
                    sum += wave[t] * wave[t - l];
                }
                acf[l] = sum / (FLUX_LEN - l) as f64;
            }
            for (i, score) in scores.iter_mut().enumerate() {
                let l = LAG_MIN as f64 + i as f64 / 4.0;
                *score = (acf_at(&acf, l)
                    + acf_at(&acf, 2.0 * l)
                    + acf_at(&acf, 3.0 * l)
                    + acf_at(&acf, 4.0 * l))
                    * prior(l);
                total += *score;
                if *score > best {
                    (best, lag) = (*score, l);
                }
            }
        }
        if best <= 0.0 || best * (SCORES as f64) < SALIENT * total {
            self.confidence = f64::max(0.0, self.confidence - CONF_STEP / 2.0);
            return;
        }
        // In a break the beat is far weaker than before. What repeats there
        // is no reason to change the tempo; forget the loud part slowly, or
        // a quiet track never re-reads.
        if self.beat > 0.0 && best < HOLD * self.tempo_level {
            self.tempo_level *= 0.97;
            return;
        }
        let pull = if best > self.tempo_level { 0.5 } else { 0.1 };
        self.tempo_level += (best - self.tempo_level) * pull;

        // Refine the period at four beats, where it's four times as precise.
        let mut at = (4.0 * lag + 0.5) as usize;
        let mut peak = acf[at];
        for (l, &v) in acf.iter().enumerate().take(at + 3).skip(at - 2) {
            if v > peak {
                (peak, at) = (v, l);
            }
        }
        let top = at as f64 + peak_offset(acf[at - 1], peak, acf[at + 1]);
        let mut period = self.fold_period(top / 4.0 * TICK);
        // A period at the edge of the octave lands on the other side at the
        // next check, which would double the steps. So the current beat
        // stays unless it left the octave for good.
        let least = self.least_period();
        if self.beat > 0.0
            && (self.beat < least / FOLD_SLACK || self.beat >= 2.0 * least * FOLD_SLACK)
        {
            self.beat = self.fold_period(self.beat);
        }
        if (2.0 * period - self.beat).abs() < SAME * self.beat {
            period *= 2.0;
        } else if (period / 2.0 - self.beat).abs() < SAME * self.beat {
            period /= 2.0;
        }

        if self.beat == 0.0 || (period - self.beat).abs() < SAME * self.beat {
            self.beat = if self.beat == 0.0 {
                period
            } else {
                self.beat + (period - self.beat) * 0.4
            };
            self.confidence = f64::min(1.0, self.confidence + CONF_STEP);
            self.rival_count = 0;
        } else if best > MARGIN * current_score(self.beat, &scores) {
            self.confidence = f64::max(0.0, self.confidence - CONF_STEP / 2.0);
            if challenge(&mut self.rival, &mut self.rival_count, period, RIVAL_WINS) {
                self.beat = period;
            }
        } else {
            // Dense music has many periods that fit about as well; don't hop
            // between them. The 808s of trap repeat every one and a half
            // beats, so one that keeps fitting better wins all the same.
            self.confidence = f64::min(1.0, self.confidence + CONF_STEP);
            self.rival_count = 0;
            if best <= SWAY * current_score(self.beat, &scores) {
                self.slow_count = 0;
            } else if challenge(&mut self.rival, &mut self.slow_count, period, SWAY_WINS) {
                self.beat = period;
            }
        }

        // Phase: the part of the beat that collects the most flux. The kicks
        // have a say: under a loud bass they hardly add to the flux, and the
        // hats and claps between the beats would win.
        let ticks = self.beat / TICK;
        let mut phases = [0.0; PHASES];
        let mut kicks = [0.0; PHASES];
        for t in 0..FLUX_LEN {
            let ago = (FLUX_LEN - 1 - t) as f64;
            let part = (ago.rem_euclid(ticks) / ticks * PHASES as f64) as usize % PHASES;
            phases[part] += wave[t];
            let k = self.kflux[(oldest + t) % FLUX_LEN];
            kicks[part] += k * k;
        }
        let top = phases.iter().copied().fold(0.0, f64::max);
        let kick_top = kicks.iter().copied().fold(0.0, f64::max);
        if top > 0.0 && kick_top > 0.0 {
            for (phase, kick) in phases.iter_mut().zip(kicks) {
                *phase = *phase / top + kick / kick_top;
            }
        }
        let (mut most, mut part) = (0.0, 0);
        for (i, &phase) in phases.iter().enumerate() {
            if phase > most {
                (most, part) = (phase, i);
            }
        }
        let shift = peak_offset(
            phases[(part + PHASES - 1) % PHASES],
            most,
            phases[(part + 1) % PHASES],
        );
        let ago = (part as f64 + 0.5 + shift) / PHASES as f64 * ticks;
        self.beat_at = self.clock - ago * TICK;
    }
}
