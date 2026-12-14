use cliamp_plugin::Value;

pub const RESET: &str = "\x1b[0m";

// Red, green and blue from 0 to 255. A mix of two colors lies between them.
pub type Rgb = [f64; 3];

// A color packed into 6 bits per channel, so close shades share one escape
// sequence.
pub type Key = u32;

pub fn key(c: Rgb) -> Key {
    // 255 / 4 rounds up to 64, which would spill into the next channel.
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 255.0) / 4.0 + 0.5).floor().min(63.0) as Key);
    (r * 64 + g) * 64 + b
}

pub fn channels(k: Key) -> [u32; 3] {
    [k >> 12, k >> 6 & 63, k & 63].map(|v| ((f64::from(v) * 4.05) as u32).min(255))
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn mix_key(a: Rgb, b: Rgb, t: f64) -> Key {
    key(mix(a, b, t))
}

// The config section of the plugin. cliamp hands over every value as a
// string.
pub struct Config(Value);

impl From<Value> for Config {
    fn from(value: Value) -> Config {
        Config(value)
    }
}

impl Config {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0[key].as_str()
    }
}

// Whitespace as config values know it, the vertical tab included.
pub fn space(c: char) -> bool {
    matches!(c, ' ' | '\t'..='\r')
}

// Splits text behind its leading chars of that kind.
pub fn leading(text: &str, kind: fn(char) -> bool) -> (&str, &str) {
    text.split_at(text.find(|c| !kind(c)).unwrap_or(text.len()))
}

// cliamp only strips a trailing "# comment" from quoted values, so config
// values are read by their leading part and the rest is ignored.
pub fn conf_num(config: &Config, key: &str, default: f64, lo: f64, hi: f64) -> f64 {
    let (_, value) = leading(config.get(key).unwrap_or_default(), space);
    let (n, _) = leading(value, |c| c.is_ascii_digit() || c == '.');
    n.parse().unwrap_or(default).clamp(lo, hi)
}

pub struct Theme {
    pub name: &'static str,
    pub title: &'static str,
}

// The themes, in the order the theme key cycles through.
pub static THEMES: [Theme; 7] = [
    Theme::new("classic", "Classic"),
    Theme::new("frost", "Frost"),
    Theme::new("candy", "Candy"),
    Theme::new("tokyonight", "Tokyo Night"),
    Theme::new("catppuccin", "Catppuccin"),
    Theme::new("gruvbox", "Gruvbox"),
    Theme::new("kode", "Kode"),
];

// What a color is called in the config, and what it is in each theme. back
// is the terminal background the theme is made for.
#[rustfmt::skip]
pub const COLORS: [(&str, [u32; 7]); 17] = [
    //          classic   frost     candy     tokyo     catppuccin gruvbox  kode
    ("sky",     [0x060d24, 0x071a2e, 0x1a0a24, 0x16161e, 0x181825, 0x1d2021, 0x0b0718]),
    ("horizon", [0x24406e, 0x2f6f95, 0x6b2c5c, 0x3b4261, 0x45475a, 0x504945, 0x2a1f52]),
    ("ground",  [0x7c97c4, 0x8fc3dc, 0xc9a3c4, 0x565f89, 0x6c7086, 0x928374, 0x5a4a8f]),
    ("needle",  [0x1f8f4e, 0x2f7ea3, 0x15805f, 0x2c7a80, 0x4f8a5c, 0x5f6f28, 0x157a5d]),
    ("tip",     [0x8ee08a, 0xb4e6ff, 0x8fe6bb, 0x9ece6a, 0xa6e3a1, 0xb8bb26, 0x7ff0cb]),
    ("trunk",   [0x8a5a34, 0x6f7f93, 0x8c5a4a, 0x8c6b4f, 0x8a6a5c, 0xa0643a, 0x6a4f7a]),
    ("snow",    [0xeef5ff, 0xf4fcff, 0xfff2f8, 0xc0caf5, 0xcdd6f4, 0xebdbb2, 0xf0fff9]),
    ("light1",  [0xff4d4d, 0x7fd8ff, 0xff3355, 0xf7768e, 0xf38ba8, 0xfb4934, 0xee75d2]),
    ("light2",  [0xffc94d, 0xe8f9ff, 0xffffff, 0xe0af68, 0xf9e2af, 0xfabd2f, 0xdeee75]),
    ("light3",  [0x4db8ff, 0x8aa8ff, 0xff8fb0, 0x7aa2f7, 0x89b4fa, 0x83a598, 0x9375ee]),
    ("light4",  [0xff7ad9, 0xb5fff0, 0xffe0ea, 0xbb9af7, 0xf5c2e7, 0xd3869b, 0x58c6a2]),
    ("star",    [0xffe27a, 0xffffff, 0xffd1dc, 0xe0af68, 0xf9e2af, 0xfabd2f, 0xdeee75]),
    ("aurora",  [0x3dffa8, 0x5ae4ff, 0xff7ac8, 0x73daca, 0x94e2d5, 0x8ec07c, 0x58c6a2]),
    ("aurora2", [0x8a6bff, 0x5a7dff, 0x9a5cff, 0xbb9af7, 0xcba6f7, 0xb16286, 0x9375ee]),
    ("hot",     [0xffffff, 0xffffff, 0xffffff, 0xffffff, 0xffffff, 0xfbf1c7, 0xffffff]),
    ("drop",    [0x62f7ff, 0xffffff, 0xff5f8f, 0xff9e64, 0xfab387, 0xfe8019, 0xdeee75]),
    ("back",    [0x03060f, 0x020a12, 0x0b0410, 0x1a1b26, 0x1e1e2e, 0x282828, 0x000000]),
];

impl Theme {
    const fn new(name: &'static str, title: &'static str) -> Theme {
        Theme { name, title }
    }

    // Its color of that key.
    fn color(&self, key: &str) -> Rgb {
        let column = THEMES.iter().position(|theme| theme.name == self.name);
        let row = COLORS.iter().find(|(known, _)| *known == key);
        rgb(row.expect("a color key").1[column.expect("one of the themes")])
    }
}

// The theme of that exact name.
pub fn known(name: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|theme| theme.name == name)
}

// "Tokyo Night", "tokyo-night" and "tokyonight" all match, and so does a
// name with a suffix like "catppuccin-mocha". Without a match it returns the
// normalized name.
pub fn find_theme(name: &str) -> Result<&'static Theme, String> {
    let name = name.to_ascii_lowercase();
    let (name, _) = leading(&name, |c| {
        c.is_ascii_alphanumeric() || space(c) || c == '_' || c == '-'
    });
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    if let Some(theme) = known(&name) {
        return Ok(theme);
    }
    for theme in &THEMES {
        if theme.name.len() < name.len() && name.starts_with(theme.name) {
            return Ok(theme);
        }
    }
    Err(name)
}

// The colors the picture is drawn in: those of a theme, or of the config
// where it sets one.
pub struct Colors {
    pub sky: Rgb,     // top of the sky
    pub horizon: Rgb, // sky above the hills
    pub ground: Rgb,  // the snow on the hills
    pub needle: Rgb,
    pub tip: Rgb, // tips of the boughs
    pub trunk: Rgb,
    pub snow: Rgb,        // flakes and the snow on the boughs
    pub lights: [Rgb; 4], // lights and baubles
    pub star: Rgb,
    pub aurora: Rgb,
    pub aurora2: Rgb, // top of it
    pub hot: Rgb,     // highlights
    pub drop: Rgb,    // the aurora and the sparks in a drop
    pub back: Rgb,
}

fn rgb(hex: u32) -> Rgb {
    [hex >> 16, hex >> 8 & 255, hex & 255].map(f64::from)
}

// Six hex digits are a color, with or without #. Anything else is none,
// like the "off" of the aurora.
fn parse_color(value: &str) -> Option<Rgb> {
    let (_, value) = leading(value, space);
    let digits = value.strip_prefix('#').unwrap_or(value);
    let (hex, _) = leading(digits, |c| c.is_ascii_hexdigit());
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().map(rgb)
}

// A color of the config, "#rrggbb" with the # optional, wins over the one
// of the theme.
pub fn apply_theme(theme: &Theme, config: &Config) -> Colors {
    let color = |key: &str| {
        parse_color(config.get(key).unwrap_or_default()).unwrap_or_else(|| theme.color(key))
    };
    Colors {
        sky: color("sky"),
        horizon: color("horizon"),
        ground: color("ground"),
        needle: color("needle"),
        tip: color("tip"),
        trunk: color("trunk"),
        snow: color("snow"),
        lights: ["light1", "light2", "light3", "light4"].map(color),
        star: color("star"),
        aurora: color("aurora"),
        aurora2: color("aurora2"),
        hot: color("hot"),
        drop: color("drop"),
        back: color("back"),
    }
}
