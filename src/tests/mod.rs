// The tests run the plugin natively against a fake of cliamp.
use crate::draw::DOT;
use crate::state::{BANDS, Kind};
use crate::theme::Config;
use crate::xmas::{Host, Status, Xmas};
use Status::Paused;
use cliamp_plugin::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

mod frames;
mod look;
mod music;
mod plugin;
mod theme;
mod tree;

pub const TICK: f64 = 0.05; // seconds per cliamp tick
pub const GROOVE: f64 = 124.0; // BPM of the track most tests play

// Fake is a fake cliamp.
#[derive(Default)]
pub struct Fake {
    pub clock: f64, // s
    // What the clock moves on every look at it, to make a render slow. 0 in
    // most tests, so it only moves when the test moves it.
    pub lag: f64,
    pub store: HashMap<String, Value>, // survives a restart
    pub said: Vec<String>,             // status messages
    pub warned: Vec<String>,           // warnings in the log
    pub keys: HashMap<String, String>, // bound keys and their descriptions
    pub taken: Vec<String>,            // keys cliamp reserves for itself
}

impl Host for Fake {
    fn now(&mut self) -> f64 {
        self.clock += self.lag;
        self.clock
    }

    fn recall(&mut self, key: &str) -> Value {
        self.store.get(key).cloned().unwrap_or(Value::Null)
    }

    fn remember(&mut self, key: &str, value: &str) {
        self.store.insert(key.to_string(), json!(value));
    }

    fn forget(&mut self) {
        self.store.clear();
    }

    // Like cliamp it lowercases the key and refuses reserved ones.
    fn bind(&mut self, key: &str, about: &str) -> Result<(), String> {
        let key = key.trim().to_lowercase();
        if self.taken.contains(&key) {
            return Err(format!("key reserved by cliamp: {key}"));
        }
        self.keys.insert(key, about.to_string());
        Ok(())
    }

    fn say(&mut self, text: &str) {
        self.said.push(text.to_string());
    }

    fn warn(&mut self, text: &str) {
        self.warned.push(text.to_string());
    }
}

// Harness is the plugin loaded into a fake cliamp.
pub struct Harness {
    pub host: Fake,
    pub xmas: Xmas,
    pub frame: u64,
}

// load starts the plugin with an empty store. config is its section of
// config.toml, as a JSON object of strings, or null.
pub fn load(config: Value) -> Harness {
    start(config, HashMap::new(), &[])
}

// start loads the plugin the way cliamp does on startup. store is what
// earlier runs left behind, taken are the keys cliamp reserves for itself.
pub fn start(config: Value, store: HashMap<String, Value>, taken: &[&str]) -> Harness {
    let mut host = Fake {
        store,
        taken: taken.iter().map(|key| key.to_string()).collect(),
        ..Fake::default()
    };
    let xmas = Xmas::new(&mut host, Config::from(config));
    Harness {
        host,
        xmas,
        frame: 0,
    }
}

// Tree is how far the tree is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tree {
    pub built: usize, // parts that are up
    pub apart: bool,  // a drop took it apart
    pub moves: u32,   // drops so far that did
    pub seed: u32,
    pub lit: f64,            // share of the lights that are on
    pub events: u32,         // so far
    pub event: Option<Kind>, // the one going on
}

impl Harness {
    pub fn draw(&mut self, bands: [f64; BANDS], rows: usize, cols: usize) -> String {
        self.xmas
            .render(&mut self.host, &bands, self.frame, rows, cols)
            .to_string()
    }

    // tick advances the clock by dt and renders. Like in cliamp, the frame
    // number goes up unless playback is paused.
    pub fn tick(&mut self, bands: [f64; BANDS], rows: usize, cols: usize, dt: f64) -> String {
        self.host.clock += dt;
        if self.xmas.status != Paused {
            self.frame += 1;
        }
        self.draw(bands, rows, cols)
    }

    pub fn status(&mut self, status: Status) {
        self.xmas.status = status;
    }

    // press triggers a key. Like cliamp it only delivers the keys the plugin
    // bound.
    pub fn press(&mut self, key: &str) {
        let bound = &self.host.keys;
        assert!(
            bound.contains_key(key),
            "key {key:?} is not bound; bound: {bound:?}"
        );
        self.xmas.next_theme(&mut self.host);
    }

    // call runs a command of the plugin, like `cliamp plugins call`.
    pub fn call(&mut self, name: &str, args: &[&str]) -> String {
        assert!(name == "theme", "no command {name:?}");
        self.xmas.theme_command(&mut self.host, args)
    }

    // next_track is what cliamp reports when another track starts.
    pub fn next_track(&mut self) {
        self.xmas.new_track();
    }

    // restart calls init, as cliamp does when the visualizer is selected
    // again.
    pub fn restart(&mut self) {
        self.xmas.init();
    }

    // leave is what cliamp does when it switches to another visualizer.
    pub fn leave(&mut self) {
        self.xmas.leave();
    }

    pub fn tree(&self) -> Tree {
        let s = &self.xmas.s;
        Tree {
            built: s.built,
            apart: s.apart.is_some(),
            moves: s.moves,
            seed: s.seed,
            lit: s.lit,
            events: s.events,
            event: s.event.as_ref().map(|e| e.kind),
        }
    }

    // play runs bands through a small panel and returns the tree after each
    // tick.
    pub fn play(&mut self, bands: &[[f64; BANDS]]) -> Vec<Tree> {
        let mut out = Vec::with_capacity(bands.len());
        for b in bands {
            self.tick(*b, 12, 60, TICK);
            out.push(self.tree());
        }
        out
    }

    // warm_up plays three seconds of music.
    pub fn warm_up(&mut self) {
        for i in 0..60 {
            self.tick(music(GROOVE, i as f64 * TICK, 1.0), 12, 60, TICK);
        }
    }

    // next_frame returns the frame of the tick after warm_up.
    pub fn next_frame(&mut self) -> String {
        self.tick(music(GROOVE, 3.0, 1.0), 12, 60, TICK)
    }
}

// frame returns the frame after three seconds of music with a config.
pub fn frame(config: Value) -> String {
    let mut h = load(config);
    h.warm_up();
    h.next_frame()
}

// music fakes the bands of a track at time sec: a kick on every beat, a
// snare on every other one, hats on the off-eighths. gain scales all of it.
pub fn music(bpm: f64, sec: f64, gain: f64) -> [f64; BANDS] {
    let beat = 60.0 / bpm;
    let since = |period: f64, offset: f64| libm::fmod(sec - offset + 100.0 * period, period);
    let kick = libm::exp(-since(beat, 0.0) / 0.08);
    let snare = libm::exp(-since(2.0 * beat, beat) / 0.06);
    let hat = libm::exp(-since(beat / 2.0, beat / 4.0) / 0.03);
    let swing = 0.85 + 0.15 * libm::sin(sec * 0.3);
    let tilt = 0.5 + 0.5 * libm::sin(sec * 0.11);
    let mut bands = [0.0; BANDS];
    for (i, band) in bands.iter_mut().enumerate() {
        let level = match i {
            0..3 => 0.3 + 0.55 * kick,
            3..6 => 0.25 + 0.5 * snare,
            _ => 0.15 + 0.2 * tilt + 0.45 * hat,
        };
        *band = f64::min(1.0, level * swing * gain);
    }
    bands
}

// song turns parts into the bands of each cliamp tick, at the groove tempo.
// A part is secs of music at a gain. Gain 0 is silence.
pub fn song(parts: &[(f64, f64)]) -> Vec<[f64; BANDS]> {
    let mut out = Vec::new();
    let mut sec = 0.0;
    for &(secs, gain) in parts {
        let end = sec + secs;
        while sec < end - 1e-9 {
            out.push(music(GROOVE, sec, gain));
            sec += TICK;
        }
    }
    out
}

// The track most tests play: a groove, a quiet break, then the drop at 28 s.
pub const DROP_SEC: f64 = 28.0;

pub fn with_drop(after: f64) -> Vec<[f64; BANDS]> {
    song(&[(20.0, 1.0), (8.0, 0.3), (after, 1.0)])
}

// A track from tests/data/bands: the bands cliamp produced for each tick,
// and the times of its drum hits in seconds.
#[derive(Default)]
pub struct Recording {
    pub bpm: f64,
    pub kicks: Vec<f64>,
    pub snares: Vec<f64>,
    pub hats: Vec<f64>,
    pub bands: Vec<[f64; BANDS]>,
}

pub fn read_bands(path: &Path) -> Recording {
    let mut r = Recording::default();
    for line in fs::read_to_string(path).unwrap().lines() {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        let times = || -> Vec<f64> {
            let fields = rest.split_whitespace();
            fields.map(|field| field.parse().unwrap()).collect()
        };
        match key {
            _ if line.starts_with('#') => {}
            "bpm" => r.bpm = times()[0],
            "kicks" => r.kicks = times(),
            "snares" => r.snares = times(),
            "hats" => r.hats = times(),
            _ => {
                let mut bands = [0.0; BANDS];
                for (i, band) in bands.iter_mut().enumerate() {
                    let v = u16::from_str_radix(&line[3 * i..3 * i + 3], 16).unwrap();
                    *band = f64::from(v) / 4095.0;
                }
                r.bands.push(bands);
            }
        }
    }
    r
}

pub fn recording(name: &str) -> Recording {
    read_bands(&Path::new("tests/data/bands").join(format!("{name}.txt")))
}

// plain returns a frame without its color codes.
pub fn plain(out: &str) -> String {
    let mut text = String::new();
    let mut rest = out;
    while let Some((before, after)) = rest.split_once("\x1b[") {
        text.push_str(before);
        let code = after.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
        rest = match code.strip_prefix('m') {
            Some(behind) => behind,
            None => {
                text.push('\x1b');
                after
            }
        };
    }
    text + rest
}

// check_frame fails unless out is rows lines of cols Braille cells with
// nothing but color codes in between.
pub fn check_frame(out: &str, rows: usize, cols: usize) {
    let text = plain(out);
    let lines: Vec<&str> = text.split('\n').collect();
    assert!(lines.len() == rows, "{} lines, want {rows}", lines.len());
    for line in lines {
        let cells = line.chars().count();
        assert!(cells == cols, "line has {cells} cells, want {cols}");
        for cell in line.chars() {
            assert!(
                ('\u{2800}'..='\u{28FF}').contains(&cell),
                "{cell:?} in the frame, want only Braille"
            );
        }
    }
}

pub type Rgb = [u8; 3];

// One character of a frame as a terminal shows it.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Cell {
    pub dots: u8,
    pub fg: Rgb,
    pub bg: Rgb,
}

// parse reads a frame the way a terminal would, on a background of ground.
pub fn parse(out: &str, rows: usize, cols: usize, ground: Rgb) -> Vec<Vec<Cell>> {
    const TEXT: Rgb = [0xc0, 0xca, 0xf5];
    let mut grid = vec![vec![Cell::default(); cols]; rows];
    let (mut fg, mut bg) = (TEXT, ground);
    let (mut x, mut y) = (0, 0);
    let mut rest = out;
    while let Some(cell) = rest.chars().next() {
        if let Some(code) = rest.strip_prefix("\x1b[") {
            let (args, behind) = code.split_once('m').unwrap();
            rest = behind;
            let args: Vec<usize> = args
                .split(';')
                .map(|field| field.parse().unwrap_or(0))
                .collect();
            match args[..] {
                [0] => (fg, bg) = (TEXT, ground),
                [38, 2, r, g, b] => fg = [r as u8, g as u8, b as u8],
                [48, 2, r, g, b] => bg = [r as u8, g as u8, b as u8],
                _ => panic!("the color code {args:?} in the frame"),
            }
            continue;
        }
        rest = &rest[cell.len_utf8()..];
        if cell == '\n' {
            (x, y) = (0, y + 1);
            continue;
        }
        if y < rows && x < cols {
            grid[y][x] = Cell {
                dots: (cell as u32 - 0x2800) as u8,
                fg,
                bg,
            };
        }
        x += 1;
    }
    grid
}

pub const PX: usize = 4; // pixels per Braille dot

// picture renders a frame as rows of RGB pixels.
pub fn picture(out: &str, rows: usize, cols: usize, ground: Rgb) -> Vec<u8> {
    let width = cols * 2 * PX;
    let mut img = vec![0; width * rows * 4 * PX * 3];
    let mut set = |x: usize, y: usize, c: Rgb| {
        img[(y * width + x) * 3..][..3].copy_from_slice(&c);
    };
    for (y, line) in parse(out, rows, cols, ground).into_iter().enumerate() {
        for (x, c) in line.into_iter().enumerate() {
            for i in 0..8 * PX * PX {
                set(x * 2 * PX + i % (2 * PX), y * 4 * PX + i / (2 * PX), c.bg);
            }
            for (k, bit) in DOT.into_iter().enumerate() {
                if c.dots & bit != 0 {
                    for i in 0..(PX - 1) * (PX - 1) {
                        let (px, py) = (i % (PX - 1), i / (PX - 1));
                        set((x * 2 + k % 2) * PX + px, (y * 4 + k / 2) * PX + py, c.fg);
                    }
                }
            }
        }
    }
    img
}

// save writes the pixels of a picture as a PNG.
pub fn save(file: &Path, pixels: &[u8], width: usize) {
    let height = pixels.len() / 3 / width;
    let out = BufWriter::new(File::create(file).unwrap());
    let mut encoder = png::Encoder::new(out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
}
