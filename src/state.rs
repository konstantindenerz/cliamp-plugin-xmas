use std::f64::consts::TAU;

pub const BANDS: usize = 10;

// Simulation step in seconds, whatever the frame rate of cliamp.
pub const TICK: f64 = 0.025;

pub const SILENCE_STOP: f64 = 0.5; // s of silence before the lights go out
pub const FLUX_LEN: usize = 360; // ticks of onset history the tempo is read from (9 s)

pub const NEVER: f64 = f64::NEG_INFINITY;

// Smoothing factor of one tick, for a rate per second.
pub fn per_tick(rate: f64) -> f64 {
    1.0 - libm::exp(-rate * TICK)
}

// Moves x towards goal for a tick.
pub fn toward(x: f64, goal: f64, rate: f64) -> f64 {
    x + (goal - x) * per_tick(rate)
}

// Stable pseudo-random number in [0, 1) for item i. slot selects the stream.
pub fn hash(i: f64, slot: f64) -> f64 {
    let x = libm::sin(i * 12.9898 + slot * 78.233) * 43758.5453;
    x - x.floor()
}

// The tree stands on the ground at y = 0, its tip is at y = 1. It has tiers
// of boughs: root is how high they leave the trunk, reach how far they go
// out and hang how far their tips are below the root.
pub const TIERS: usize = 7;

#[derive(Clone, Copy)]
pub struct Tier {
    pub root: f64,
    pub reach: f64,
    pub hang: f64,
    pub boughs: usize,
}

impl Tier {
    // Tier i, the lowest first.
    pub fn new(i: usize) -> Tier {
        let t = i as f64 / (TIERS - 1) as f64;
        Tier {
            root: 0.34 + 0.63 * libm::pow(t, 0.95),
            reach: 0.075 + 0.345 * libm::pow(1.0 - t, 0.9),
            hang: 0.19 - 0.1 * t,
            boughs: (15.0 - 8.0 * t) as usize,
        }
    }

    // Height of a bough at share f of the way out. The tip lifts a little.
    pub fn bough_y(&self, f: f64) -> f64 {
        let f2 = f * f;
        self.root - self.hang * libm::pow(f, 1.25) + 0.03 * (f2 * (f2 * f2))
    }
}

// Radius of the tree at height y, a bit outside the needles.
pub fn girth(y: f64) -> f64 {
    0.43 * libm::pow(f64::max(0.0, 1.03 - y), 0.95) + 0.015
}

// The lights hang on a spiral that climbs from u = 0 to 1. Returns the
// angle, the radius and the height.
pub const BULBS: usize = 84;
const TURNS: f64 = 5.5;

pub fn chain_at(u: f64) -> (f64, f64, f64) {
    let y = 0.19 + 0.74 * u;
    (u * TURNS * TAU, girth(y) * 0.97, y)
}

// The tree goes up in parts: the needles of its tiers from the bottom up,
// the string of lights in four lengths, the baubles in groups, the star.
pub const LENGTHS: usize = 4;
pub const GROUPS: usize = 8;
pub const FIRST_GROUP: usize = TIERS + LENGTHS;
pub const STAR: usize = FIRST_GROUP + GROUPS;
pub const PARTS: usize = STAR + 1;

// The trunk and its boughs are always there. A new tree starts with the
// needles of its lowest tiers.
pub const FIRST_PARTS: usize = 3;

// A bauble hangs from the tip of a bough and listens to one band.
pub struct Bauble {
    pub angle: f64,
    pub reach: f64,
    pub y: f64,
    pub size: f64,
    pub band: usize,
    pub part: usize, // its group
    pub wait: f64,   // s it goes up and comes off after its group
    pub roll: f64,   // how far it rolls in the snow
    pub color: u32,
}

fn baubles() -> Vec<Bauble> {
    let mut baubles = Vec::new();
    for i in 0..TIERS - 1 {
        let t = Tier::new(i);
        // The lowest tiers are wide enough for every third bough.
        for j in (1..=t.boughs).step_by(if i < 2 { 3 } else { 2 }) {
            let n = baubles.len() + 1;
            let q = n as f64;
            baubles.push(Bauble {
                angle: (j as f64 + 0.5 * ((i + 1) % 2) as f64) / t.boughs as f64 * TAU,
                reach: t.reach * 0.98,
                y: t.bough_y(1.0) - 0.035,
                size: 0.017 + 0.009 * hash(q, 8.0),
                band: n * 3 % BANDS,
                part: FIRST_GROUP + n * 5 % GROUPS,
                wait: 0.25 * hash(q, 9.0),
                roll: 0.12 + 0.2 * hash(q, 10.0),
                color: n as u32 % 4,
            });
        }
    }
    baubles
}

// Kick, snare, hi-hat. A hit is a rise over bands from..=to that tops
// mean + k * deviation of the recent rises, and floor. gap is the least
// distance between two hits in ticks.
pub struct Onset {
    pub from: usize,
    pub to: usize,
    pub k: f64,
    pub floor: f64,
    pub gap: u32,
    pub mean: f64,
    pub dev: f64,
    pub since: u32,
    pub over: f64,
}

impl Onset {
    fn new(from: usize, to: usize, k: f64, floor: f64, gap: u32) -> Onset {
        Onset {
            from,
            to,
            k,
            floor,
            gap,
            mean: 0.03,
            dev: 0.02,
            since: gap,
            over: 0.0,
        }
    }
}

// The clock of the tree. pos counts its beats, owed is what it still has to
// make up, rival a period that may take over.
#[derive(Default)]
pub struct Ticker {
    pub period: f64, // s, 0 while it doesn't run
    pub pos: f64,
    pub owed: f64,
    pub unsure: u32,
    pub rival: f64,
    pub rival_count: u32,
    pub off_count: u32,
}

// What happens in the groove every few beats.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Whirl,
    Gust,
    Lights,
}

pub struct Event {
    pub kind: Kind,
    pub at: f64,
    pub beat: f64, // s
    pub u: f64,    // how far it is through, 0..1
}

// How the tree comes apart on a drop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Burst,
    Twister,
    Blizzard,
}

pub struct Apart {
    pub way: Way,
    pub at: f64,
    pub beat: f64,
    // When the parts that were down already had come off.
    pub fallen: [Option<f64>; PARTS],
}

// A bit of snow that was shaken off a bough, in tree heights.
#[derive(Clone, Copy)]
pub struct Powder {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub v: f64,
    pub sway: f64,
}

pub const POWDER: usize = 120;

// What the music asks of the tree in a tick.
#[derive(Clone, Copy, PartialEq)]
pub enum Cue {
    Step,
    Drop,
}

pub struct State {
    pub pulse: f64,    // how much of the beat shows: 0 off, 2 double
    pub snowfall: f64, // how much snow falls
    pub baubles: Vec<Bauble>,
    pub new_track: bool, // the track changed since the last tick

    pub clock: f64, // s of playback
    pub time: f64,  // s of animation; runs on for a moment in a pause

    // The tree.
    pub seed: u32,             // shifts the colors of the baubles
    pub leave_at: Option<f64>, // when it began to make room for the next one
    pub built: usize,          // parts that are up
    pub whole: bool,           // all of them were
    pub grow_step: usize,      // steps it has been growing
    // Per part when it went up, when it came off if it did, the seed it went
    // up with and how far the tree had turned when it came off.
    pub up_at: [Option<f64>; PARTS],
    pub off_at: [Option<f64>; PARTS],
    pub hue: [u32; PARTS],
    pub off_spin: [f64; PARTS],
    pub shed_at: [Option<f64>; TIERS], // when the needles of a tier last began to fall
    pub chain: f64,                    // how far up the lights hang

    pub loud: f64, // overall level, smoothed, 0..1
    pub playing: bool,
    pub hush: f64, // how fast time still runs in a pause, 1 down to 0
    pub slow: f64, // time it still has to run
    pub mute: f64, // s left in which hits are ignored
    pub has_prev: bool,

    // Tempo: flux is a ring of onset strength per tick, newest at
    // flux_head, kflux the same for the kicks alone. beat is the period in
    // s, 0 for none yet, beat_at the time of one. rival is a period that may
    // take over.
    pub flux: [f64; FLUX_LEN],
    pub flux_head: usize,
    pub kflux: [f64; FLUX_LEN],
    pub since_tempo: u32, // ticks
    pub beat: f64,
    pub beat_at: f64,
    pub confidence: f64, // 0..1
    pub rival: f64,
    pub rival_count: u32,
    pub slow_count: u32,
    pub tempo_level: f64,
    pub beats: u32,
    pub ticker: Ticker,

    // Music with hardly any highs, like lo-fi, counts as calm.
    pub avg_top: f64,
    pub avg_all: f64,
    pub calm: bool,

    // Drops: a short energy average against a long one. swell is how loud
    // this part of the track is, -1..1, low how long it has been quiet.
    pub energy_fast: f64,
    pub energy_slow: f64,
    pub energy_mid: f64,
    pub energy_long: f64,
    pub drop_at: f64,
    pub drop: f64, // envelope, 0..1
    pub swell: f64,
    pub low: f64,
    pub loud_part: bool,
    pub heard: f64, // s of sound since the last silence
    pub quiet: f64, // s of silence

    // thump and snap jump on a kick and a snare and decay right away.
    pub thump: f64,
    pub snap: f64,
    pub pulse_at: f64, // the last beat the tree bounced on
    pub pulse_amp: f64,
    pub pulse_p: f64, // s to the next one
    pub step_at: f64,
    pub env: f64, // punch of the last beat
    pub event: Option<Event>,
    pub events: u32,
    pub event_beat: u32, // count of the beats at the last one
    pub event_at: f64,
    pub turn_to: f64, // which way the tree turns, and wants to
    pub turn: f64,
    pub waves: [f64; 3], // when the last beats sent light through the scene
    pub wave_n: usize,
    pub hop: f64,  // how far the tree is squashed, 0..1 or more with a high pulse
    pub kick: f64, // the beat as the picture shows it, 0..1.5
    pub sheen: [f64; BANDS], // the levels as the aurora shows them
    pub flow: f64, // time of the aurora and the wind
    pub apart: Option<Apart>,
    pub moves: u32,
    pub snowed: f64, // how much snow lies on the boughs, 0..1
    pub shaken: u32, // bits of it so far
    pub shaken_at: f64,
    pub powder: [Option<Powder>; POWDER],
    pub landed_at: f64, // when the star was last put back
    pub brk: f64,       // 0..1, how deep into a break
    pub wind: f64,      // panel heights per second sideways
    pub drift: f64,     // how far the snow has blown, and fallen
    pub fall: f64,
    pub lit: f64,  // how many of the lights are on, 0..1
    pub spin: f64, // how far the tree has turned
    pub spin_v: f64,
    pub cues: Vec<Cue>,

    pub kick_at: f64,
    pub snare_side: usize,
    pub hat_count: u32,
    pub hat_at: f64,

    // Range of each band, inverted so the first frame sets it.
    pub band_min: [f64; BANDS],
    pub band_max: [f64; BANDS],
    pub level: [f64; BANDS], // each band within its range, smoothed
    pub prev: [f64; BANDS],
    pub typical: [f64; 3], // usual hit strength per drum
    pub last_bands: [f64; BANDS],
    pub onsets: [Onset; 3],
}

impl State {
    pub fn new(pulse: f64, snowfall: f64) -> State {
        let mut up_at = [None; PARTS];
        up_at[..FIRST_PARTS].fill(Some(-1.0));
        State {
            pulse,
            snowfall,
            baubles: baubles(),
            new_track: false,
            clock: 0.0,
            time: 0.0,
            seed: 1,
            leave_at: None,
            built: FIRST_PARTS,
            whole: false,
            grow_step: 0,
            up_at,
            off_at: [None; PARTS],
            hue: [1; PARTS],
            off_spin: [0.0; PARTS],
            shed_at: [None; TIERS],
            chain: 0.0,
            loud: 0.0,
            playing: false,
            hush: 1.0,
            slow: 0.0,
            mute: 0.0,
            has_prev: false,
            flux: [0.0; FLUX_LEN],
            flux_head: FLUX_LEN - 1,
            kflux: [0.0; FLUX_LEN],
            since_tempo: 0,
            beat: 0.0,
            beat_at: 0.0,
            confidence: 0.0,
            rival: 0.0,
            rival_count: 0,
            slow_count: 0,
            tempo_level: 0.0,
            beats: 0,
            ticker: Ticker::default(),
            avg_top: 0.0,
            avg_all: 0.0,
            calm: false,
            energy_fast: 0.0,
            energy_slow: 0.0,
            energy_mid: 0.0,
            energy_long: 0.0,
            drop_at: NEVER,
            drop: 0.0,
            swell: 0.0,
            low: 0.0,
            loud_part: false,
            heard: 0.0,
            quiet: SILENCE_STOP,
            thump: 0.0,
            snap: 0.0,
            pulse_at: NEVER,
            pulse_amp: 0.0,
            pulse_p: 0.5,
            step_at: NEVER,
            env: 0.0,
            event: None,
            events: 0,
            event_beat: 0,
            event_at: 0.0,
            turn_to: 1.0,
            turn: 1.0,
            waves: [NEVER; 3],
            wave_n: 0,
            hop: 0.0,
            kick: 0.0,
            sheen: [0.0; BANDS],
            flow: 0.0,
            apart: None,
            moves: 0,
            snowed: 0.0,
            shaken: 0,
            shaken_at: NEVER,
            powder: [None; POWDER],
            landed_at: NEVER,
            brk: 0.0,
            wind: 0.1,
            drift: 0.0,
            fall: 0.0,
            lit: 0.0,
            spin: 0.0,
            spin_v: 0.0,
            cues: Vec::new(),
            kick_at: NEVER,
            snare_side: 0,
            hat_count: 0,
            hat_at: NEVER,
            band_min: [1.0; BANDS],
            band_max: [0.0; BANDS],
            level: [0.0; BANDS],
            prev: [0.0; BANDS],
            typical: [0.0; 3],
            last_bands: [0.0; BANDS],
            onsets: [
                Onset::new(0, 2, 2.0, 0.05, 10),
                Onset::new(3, 5, 2.0, 0.04, 8),
                Onset::new(6, 9, 1.8, 0.025, 6),
            ],
        }
    }

    // Whether the clock runs.
    pub fn locked(&self) -> bool {
        self.ticker.period > 0.0
    }

    // How long a beat of the clock is, or free while it doesn't run.
    pub fn beat_len(&self, free: f64) -> f64 {
        if self.locked() {
            self.ticker.period
        } else {
            free
        }
    }
}
