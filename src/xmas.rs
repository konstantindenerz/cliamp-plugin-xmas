use crate::draw::{Canvas, MAX_LOD};
use crate::state::{BANDS, NEVER, State, TICK};
use crate::theme::{self, Colors, Config, THEMES, Theme};
use cliamp_plugin::Value;

pub const FRAME: f64 = 0.05; // s between two frames, when the clock is no help
const MAX_GAP: f64 = 0.25; // a longer wait is a pause, not a slow frame
const MAX_STEPS: usize = 4;
// A paused cliamp renders every 200 ms, later every 1.5 s. The picture
// slows to a stop in that time, at most this far per frame.
const PAUSE_GAP: f64 = 0.25;
const PAUSE_STEPS: usize = 10;
const DRAW_GAP: f64 = 0.04; // cliamp shows 20 frames a second

// cliamp gives a frame 50 ms and closes the plugin if it takes longer. Two
// draws in a row slower than SLOW drop a level of detail, leaving room for
// a busy moment and for cliamp. A level comes back only after a second of
// draws far below that, or the picture would flicker between two.
const SLOW: f64 = 0.025;
const FAST: f64 = 0.4 * SLOW;
const FAST_DRAWS: u32 = 20;

// What the plugin asks of cliamp. The tests bring their own.
pub trait Host {
    fn now(&mut self) -> f64; // s
    fn recall(&mut self, key: &str) -> Value;
    fn remember(&mut self, key: &str, value: &str);
    fn forget(&mut self);
    fn bind(&mut self, key: &str, about: &str) -> Result<(), String>;
    fn say(&mut self, text: &str);
    fn warn(&mut self, text: &str);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

pub struct Xmas {
    pub status: Status,
    pub s: State,
    pub canvas: Canvas,
    config: Config,
    colors: Colors,

    // The theme key saves its pick in the store, together with the theme
    // the config named at that time. On the next start the pick wins as
    // long as the config still names the same theme, so whichever changed
    // last counts.
    theme: &'static Theme,
    cfg_theme: String,

    // Time of the last render. Other visualizers may bind the same key, so
    // it only counts while the tree is on screen. leave runs when cliamp
    // switches to another visualizer and clears it.
    shown_at: f64,

    last_at: Option<f64>,
    last_frame: Option<u64>,
    backlog: f64,         // s of playback not yet run as ticks
    text: Option<String>, // the last frame drawn
    text_rows: usize,
    text_cols: usize,
    dirty: bool,
    drawn_at: f64,
    slow_draws: u32,
    fast_draws: u32,
}

impl Xmas {
    pub fn new(host: &mut impl Host, config: Config) -> Xmas {
        let cfg_theme = config.get("theme").unwrap_or_default().to_string();
        let mut theme = &THEMES[0];
        let saved = host.recall("theme");
        if let Some(pick) = saved.as_str().and_then(theme::known)
            && host.recall("config").as_str() == Some(&cfg_theme)
        {
            theme = pick;
        } else {
            if !saved.is_null() {
                // Or the pick comes back once the config names the old theme
                // again.
                host.forget();
            }
            match theme::find_theme(&cfg_theme) {
                Ok(found) => theme = found,
                Err(unknown) if !unknown.is_empty() => {
                    host.warn(&format!("unknown theme {unknown}, using {}", theme.name));
                }
                Err(_) => {}
            }
        }

        // theme_key = "off" leaves the key unbound. The key is the first
        // word, so a comment after it is dropped and "ctrl+]" stays whole.
        let key = config.get("theme_key").unwrap_or("ctrl+t").to_lowercase();
        let (_, key) = theme::leading(&key, theme::space);
        let (key, _) = theme::leading(key, |c| !theme::space(c));
        if !key.is_empty()
            && key != "off"
            && let Err(err) = host.bind(key, "Next theme")
        {
            host.warn(&format!("can't bind {key}: {err}"));
        }

        // aurora = "off" leaves the sky plain. Otherwise it is a color.
        let (_, aurora) = theme::leading(config.get("aurora").unwrap_or_default(), theme::space);
        let pulse = theme::conf_num(&config, "pulse", 1.0, 0.0, 2.0);
        let snowfall = theme::conf_num(&config, "snowfall", 1.0, 0.0, 2.0);
        Xmas {
            status: Status::Playing,
            s: State::new(pulse, snowfall),
            canvas: Canvas::new(!aurora.to_lowercase().starts_with("off")),
            colors: theme::apply_theme(theme, &config),
            config,
            theme,
            cfg_theme,
            shown_at: NEVER,
            last_at: None,
            last_frame: None,
            backlog: 0.0,
            text: None,
            text_rows: 0,
            text_cols: 0,
            dirty: true,
            drawn_at: 0.0,
            slow_draws: 0,
            fast_draws: 0,
        }
    }

    fn set_theme(&mut self, host: &mut impl Host, theme: &'static Theme) {
        self.theme = theme;
        self.colors = theme::apply_theme(theme, &self.config);
        self.canvas.repaint();
        self.text = None;
        host.remember("theme", theme.name);
        host.remember("config", &self.cfg_theme);
        host.say(&format!("Xmas: {}", theme.title));
    }

    pub fn next_theme(&mut self, host: &mut impl Host) {
        // A paused player renders every 1.5 s, so one missing frame doesn't
        // mean the tree is gone.
        if host.now() - self.shown_at > 3.0 {
            return;
        }
        if let Some(i) = THEMES.iter().position(|one| one.name == self.theme.name) {
            self.set_theme(host, &THEMES[(i + 1) % THEMES.len()]);
        }
    }

    // cliamp plugins call xmas theme [name]. The shell splits "Tokyo Night"
    // into two arguments.
    pub fn theme_command(&mut self, host: &mut impl Host, args: &[&str]) -> String {
        let asked = args.join(" ");
        if let Ok(theme) = theme::find_theme(&asked) {
            self.set_theme(host, theme);
            return theme.title.to_string();
        }
        let mut lines = Vec::new();
        if !asked.chars().all(theme::space) {
            lines.push(format!("unknown theme: {asked}"));
        }
        for known in &THEMES {
            let mark = if known.name == self.theme.name {
                "* "
            } else {
                "  "
            };
            lines.push(format!("{mark}{}", known.title));
        }
        lines.join("\n")
    }

    // A new track plants a new tree.
    pub fn new_track(&mut self) {
        self.s.new_track = true;
    }

    // init keeps the level of detail: the terminal is still as fast or slow.
    pub fn init(&mut self) {
        let new_track = self.s.new_track;
        self.s = State::new(self.s.pulse, self.s.snowfall);
        self.s.new_track = new_track;
        self.text_rows = 0;
        self.text_cols = 0;
        self.last_at = None;
        self.last_frame = None;
        self.backlog = 0.0;
        self.dirty = true;
        self.slow_draws = 0;
        self.fast_draws = 0;
    }

    pub fn leave(&mut self) {
        self.shown_at = NEVER;
    }

    pub fn render(
        &mut self,
        host: &mut impl Host,
        bands: &[f64; BANDS],
        frame: u64,
        rows: usize,
        cols: usize,
    ) -> &str {
        if rows == 0 || cols == 0 {
            return "";
        }

        let now = host.now();
        self.shown_at = now;
        if rows != self.text_rows || cols != self.text_cols {
            self.canvas.resize(rows, cols);
            self.text = None;
            self.text_rows = rows;
            self.text_cols = cols;
        }
        let paused = self.status == Status::Paused;
        if self.status == Status::Stopped {
            self.s.playing = false;
            self.last_at = None;
        } else if paused || self.last_frame != Some(frame) {
            // cliamp also renders between its ticks, on a key press for
            // example. The bands are only new with a new frame number, which
            // a pause holds.
            // The clock of cliamp counts whole milliseconds, so two renders
            // can share one. That is no time, not a break.
            let mut dt = self.last_at.map_or(FRAME, |at| now - at);
            let mut most = MAX_STEPS;
            if paused {
                dt = if dt > 0.0 { dt.min(PAUSE_GAP) } else { FRAME };
                most = PAUSE_STEPS;
            } else if !(0.0..=MAX_GAP).contains(&dt) {
                dt = FRAME;
                self.s.playing = false;
            }
            self.last_at = Some(now);
            self.last_frame = Some(frame);
            self.backlog += dt;
            let steps = usize::min(most, ((self.backlog + 1e-6) / TICK) as usize);
            self.backlog -= steps as f64 * TICK;
            if self.backlog > TICK {
                self.backlog = 0.0;
            }
            let mut moved = false;
            if paused {
                for _ in 0..steps {
                    moved |= self.s.rest();
                }
            } else if steps > 0 {
                self.s.play(bands, steps);
                moved = true;
            }
            self.dirty |= moved;
        }

        if self.text.is_none() || self.dirty && now - self.drawn_at >= DRAW_GAP {
            self.text = Some(self.canvas.draw(&self.s, &self.colors));
            let took = host.now() - now;
            self.slow_draws = if took > SLOW { self.slow_draws + 1 } else { 0 };
            self.fast_draws = if took < FAST { self.fast_draws + 1 } else { 0 };
            let lod = &mut self.canvas.lod;
            if self.slow_draws > 1 && *lod < MAX_LOD {
                *lod += 1;
                self.slow_draws = 0;
                self.fast_draws = 0;
            } else if self.fast_draws > FAST_DRAWS && *lod > 1 {
                *lod -= 1;
                self.fast_draws = 0;
            }
            self.dirty = false;
            self.drawn_at = now;
        }
        self.text.as_deref().expect("drawn above")
    }
}
