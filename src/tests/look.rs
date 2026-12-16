// These write pictures and recordings to look at, instead of checking
// anything. Each needs its environment variable.
use super::{PX, Rgb, TICK, load, parse, picture, save, song, with_drop};
use crate::theme::{COLORS, THEMES};
use cliamp_plugin::{Value, json};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

// The terminal background a theme is made for.
fn back(theme: usize) -> Rgb {
    let (_, colors) = COLORS[COLORS.len() - 1];
    let c = colors[theme];
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

// With SHOTS=dir this writes PNGs of a few frames, to check the picture
// without cliamp: the tree as it grows, in the break and after the drop,
// and the groove at a few sizes.
#[test]
#[ignore]
fn shots() {
    let Some(dir) = env::var_os("SHOTS").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    // The size of the panel, the drops before the track and the seconds
    // into it.
    let runs: [(usize, usize, u32, &[f64]); 8] = [
        (
            40,
            140,
            0,
            &[
                0.1, 1.5, 3.0, 6.0, 9.0, 10.0, 11.0, 12.0, 13.0, 18.0, 18.6, 19.0, 19.5, 24.0,
                27.5, 28.6, 29.2, 30.0, 31.0, 32.0, 36.0,
            ],
        ),
        (40, 140, 1, &[28.8, 29.5, 30.2, 31.0]),
        (40, 140, 2, &[28.8, 29.5, 30.2, 31.0]),
        (5, 60, 0, &[19.0, 29.5]),
        (7, 80, 0, &[0.1, 3.0, 19.0, 26.0, 29.5]),
        (8, 200, 0, &[19.0]),
        (20, 120, 0, &[19.0, 29.5]),
        (90, 300, 0, &[19.0, 29.5]),
    ];
    for (rows, cols, moves, at) in runs {
        let mut h = load(Value::Null);
        h.xmas.s.moves = moves;
        let mut next = 0;
        for (i, bands) in with_drop(10.0).into_iter().enumerate() {
            let out = h.tick(bands, rows, cols, TICK);
            if next < at.len() && i as f64 * TICK >= at[next] - 1e-9 {
                let name = format!("{rows}x{cols}-{moves}-{:04.1}.png", at[next]);
                let pixels = picture(&out, rows, cols, back(0));
                save(&dir.join(name), &pixels, cols * 2 * PX);
                next += 1;
            }
        }
    }
}

// With THEMES=dir this writes the theme screenshots of the README.
#[test]
#[ignore]
fn gallery() {
    let Some(dir) = env::var_os("THEMES").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let (rows, cols) = (34, 100);
    for (i, theme) in THEMES.iter().enumerate() {
        let mut h = load(json!({"theme": theme.name}));
        let mut out = String::new();
        for bands in song(&[(26.1, 1.0)]) {
            out = h.tick(bands, rows, cols, TICK);
        }
        let pixels = picture(&out, rows, cols, back(i));
        save(
            &dir.join(format!("{}.png", theme.name)),
            &pixels,
            cols * 2 * PX,
        );
    }
}

// With RECORD=dir this plays a few scenes and writes every frame of them,
// to play them back in a browser. frames holds five bytes per cell: its
// dots, and its foreground and background as 16-bit indexes into colors.
// Each frame is XORed with the one before, which packs much better, then
// it is all gzipped and in base64.
#[test]
#[ignore]
fn record() {
    let Some(dir) = env::var_os("RECORD").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let (rows, cols) = (34, 110);
    // The name, the config, the drops before the track and the part of it
    // in seconds.
    let mut scenes = vec![
        ("classic", Value::Null, 0, 25.5, 34.0),
        ("grow", Value::Null, 0, 0.0, 8.0),
        ("whirl", Value::Null, 0, 11.4, 15.0),
        ("gust", Value::Null, 0, 19.2, 22.8),
        ("lights", Value::Null, 0, 26.9, 31.0),
        ("break", Value::Null, 0, 18.0, 28.0),
        ("burst", Value::Null, 0, 27.0, 34.0),
        ("twister", Value::Null, 1, 27.0, 34.0),
        ("blizzard", Value::Null, 2, 27.0, 34.0),
        ("deep-snow", json!({"snowfall": "2"}), 0, 14.0, 20.0),
        ("plain-sky", json!({"aurora": "off"}), 0, 14.0, 20.0),
    ];
    for (i, theme) in THEMES.iter().enumerate().skip(1) {
        let moves = i as u32 - 1;
        scenes.push((theme.name, json!({"theme": theme.name}), moves, 25.5, 34.0));
    }
    for (name, config, moves, from, to) in scenes {
        let mut h = load(config);
        h.xmas.s.moves = moves;
        let mut colors = Vec::new();
        let mut known = HashMap::new();
        let mut index = |c: Rgb| -> u16 {
            *known.entry(c).or_insert_with(|| {
                colors.push(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]));
                colors.len() as u16 - 1
            })
        };
        // The break of the other track would be in the way.
        let track = match name {
            "gust" | "lights" => song(&[(32.0, 1.0)]),
            _ => with_drop(8.0),
        };
        let mut prev = vec![0; rows * cols * 5];
        let mut raw = Vec::new();
        let mut count = 0;
        for (i, bands) in track.into_iter().enumerate() {
            let sec = i as f64 * TICK;
            if sec >= to {
                break;
            }
            let out = h.tick(bands, rows, cols, TICK);
            if sec < from {
                continue;
            }
            let mut frame = Vec::with_capacity(prev.len());
            for c in parse(&out, rows, cols, [0; 3]).into_iter().flatten() {
                frame.push(c.dots);
                frame.extend(index(c.fg).to_le_bytes());
                frame.extend(index(c.bg).to_le_bytes());
            }
            raw.extend(frame.iter().zip(&prev).map(|(a, b)| a ^ b));
            prev = frame;
            count += 1;
        }
        let mut packer = GzEncoder::new(Vec::new(), Compression::best());
        packer.write_all(&raw).unwrap();
        let recorded = json!({
            "cols": cols,
            "rows": rows,
            "count": count,
            "colors": colors,
            "frames": base64(&packer.finish().unwrap()),
        });
        fs::write(dir.join(format!("{name}.json")), recorded.to_string()).unwrap();
    }
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - chunk.len()));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
