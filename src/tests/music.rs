use super::{TICK, load, recording};
use crate::state::BANDS;
use cliamp_plugin::Value;
use std::f64::consts::SQRT_2;

// fold mirrors fold_period in the plugin: the beat it should settle on for
// a true beat period in seconds. The bands can't tell a beat from half or
// double of it, so the plugin takes the one between 0.35 and 0.71 s (85 to
// 170 BPM).
fn fold(mut period: f64) -> f64 {
    let least = SQRT_2 / 4.0;
    while period >= 2.0 * least {
        period /= 2.0;
    }
    while period < least {
        period *= 2.0;
    }
    period
}

// The tree hears the tempo of a recorded track, looped to a minute.
#[test]
fn hears_the_tempo() {
    for name in ["house", "techno"] {
        let r = recording(name);
        let mut h = load(Value::Null);
        for i in 0..(60.0 / TICK) as usize {
            h.tick(r.bands[i % r.bands.len()], 12, 60, TICK);
        }
        let (beat, want) = (h.xmas.s.beat, fold(60.0 / r.bpm));
        assert!(
            (beat - want).abs() <= 0.06 * want,
            "{name}: beat {beat:.3} s, want {want:.3} s ({} BPM)",
            r.bpm
        );
    }
}

// Noise that is the same in every run.
struct Noise(u64);

impl Noise {
    // The next number in [0, 1), from a xorshift generator.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

// dense buries the drums under pads, a bass across the beat and noise.
fn dense(mut bands: [f64; BANDS], sec: f64, noise: &mut Noise) -> [f64; BANDS] {
    for (i, band) in bands.iter_mut().enumerate() {
        let q = i as f64;
        let mut pad = 0.35 + 0.1 * libm::sin(sec * (0.7 + 0.2 * q) + q);
        if i < 4 {
            pad += 0.12 * libm::exp(-libm::fmod(sec, 0.31) / 0.12);
        } else if libm::fmod(sec, 1.7) < 0.05 {
            pad += 0.25;
        }
        *band = f64::min(1.0, 0.775 * *band + 0.275 * pad + 0.035 * noise.next());
    }
    bands
}

// The tree bounces on the beat of the recorded tracks, as they are and
// under a dense mix, and keeps its tempo. Drum and bass counts in half.
#[test]
fn bounces_on_the_beat() {
    // The track, the beats per bounce and whether the mix is dense.
    let cases = [
        ("rock", 1.0, false),
        ("techno", 1.0, false),
        ("house", 1.0, false),
        ("dnb", 2.0, false),
        ("trap", 1.0, false),
        ("lofi", 1.0, false),
        ("rock", 1.0, true),
        ("techno", 1.0, true),
        ("house", 1.0, true),
        ("dnb", 2.0, true),
        ("trap", 1.0, true),
    ];
    for (name, every, thick) in cases {
        let r = recording(name);
        let beat = 60.0 / r.bpm;
        let mut noise = Noise(0x9e37_79b9_7f4a_7c15);
        let mut h = load(Value::Null);
        let (mut off, mut gaps) = (Vec::new(), Vec::new());
        let mut last = f64::NEG_INFINITY;
        // One loop, so the beat stays on its grid.
        for (i, bands) in r.bands.iter().enumerate().take((29.0 / TICK) as usize) {
            let mut bands = *bands;
            if thick {
                bands = dense(bands, i as f64 * TICK, &mut noise);
            }
            h.tick(bands, 2, 10, TICK);
            let at = h.xmas.s.pulse_at;
            if at == last {
                continue;
            }
            if at > 15.0 {
                let d = libm::fmod(at, beat);
                off.push(f64::min(d, beat - d));
                gaps.push(at - last);
            }
            last = at;
        }
        off.sort_by(f64::total_cmp);
        gaps.sort_by(f64::total_cmp);
        let (half, want) = (off[off.len() / 2], beat * every);
        let (least, most) = (gaps[0], gaps[gaps.len() - 1]);
        assert!(
            half <= 0.06,
            "{name}, dense {thick}: half of the bounces are more than {half:.3} s off the beat"
        );
        assert!(
            least >= 0.7 * want && most <= 1.3 * want,
            "{name}, dense {thick}: bounces {least:.2} to {most:.2} s apart, want {want:.2} s"
        );
    }
}
