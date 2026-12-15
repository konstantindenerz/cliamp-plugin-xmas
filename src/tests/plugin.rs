use super::{TICK, check_frame, frame, load, with_drop};
use crate::state::BANDS;
use cliamp_plugin::{Frame, Value, json};
use std::thread;
use std::time::Instant;

#[test]
fn registers() {
    let meta: Value = include_str!("../../plugin.json").parse().unwrap();
    for (key, want) in [("name", "Xmas"), ("id", "xmas")] {
        assert_eq!(meta[key], want, "{key}");
    }
    assert_eq!(meta["visualizer"], true, "visualizer");
    // The crate and the manifest each name the version.
    assert_eq!(meta["version"], env!("CARGO_PKG_VERSION"), "version");
    // keymap is for the theme key. Nothing else should be requested.
    let permissions = &meta["permissions"];
    assert_eq!(
        *permissions,
        json!(["keymap"]),
        "permissions = {permissions}, want only keymap"
    );
    assert_eq!(meta["commands"], json!(["theme"]), "commands");
    // A new track plants a new tree, and the player says when it pauses.
    let events = meta["events"].as_array().unwrap();
    for event in ["track.change", "playback.state"] {
        assert!(
            events.contains(&json!(event)),
            "events = {events:?}, want {event}"
        );
    }
}

// The setup form asks for what the plugin reads, and shows the values it
// uses without a config.
#[test]
fn setup_defaults() {
    let setup: Value = include_str!("../../setup.json").parse().unwrap();
    let fields = setup["fields"].as_object().unwrap();
    let mut defaults = json!({});
    for (key, field) in fields {
        defaults[key] = field["default"].clone();
    }
    let meta: Value = include_str!("../../plugin.json").parse().unwrap();
    let mut want: Vec<&str> = meta["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["key"].as_str().unwrap())
        .collect();
    want.sort_unstable();
    let mut set: Vec<&str> = fields.keys().map(String::as_str).collect();
    set.sort_unstable();
    assert_eq!(set, want, "setup.json fields");
    assert!(frame(defaults) == frame(json!({})), "the defaults differ");

    // Every theme the form offers is one.
    for name in fields["theme"]["choices"].as_array().unwrap() {
        let warned = load(json!({"theme": name})).host.warned;
        assert!(warned.is_empty(), "theme {name}: {warned:?}");
    }
}

// The entry points, without a cliamp behind them: every host call fails,
// as most of them do in the diagnostic host.
#[test]
fn entry_points() {
    fn frame(number: u64, bands: &[f32]) -> Frame {
        Frame {
            rows: 10,
            cols: 80,
            number,
            bands: bands.to_vec(),
        }
    }
    fn text(out: Vec<u8>) -> String {
        String::from_utf8(out).unwrap()
    }
    // The plugin lives in its thread, so a new thread is a new instance.
    fn played(bands: Vec<f32>) -> String {
        let run = move || {
            let mut out = String::new();
            for number in 1..=40 {
                out = text(crate::draw(&frame(number, &bands)));
            }
            out
        };
        thread::spawn(run).join().unwrap()
    }

    // A frame may be the first call.
    check_frame(&text(crate::draw(&frame(1, &[0.5; BANDS]))), 10, 80);
    let init = crate::handle("vis.init", &json!({"rows": 10, "cols": 80}));
    assert_eq!(init, Ok(Value::Null), "vis.init");
    check_frame(&text(crate::draw(&frame(2, &[]))), 10, 80);

    let theme = |args: Value| crate::handle("command.theme", &args);
    assert_eq!(theme(json!(["tokyo", "night"])), Ok(json!("Tokyo Night")));
    crate::handle("key", &json!({"key": "ctrl+t"})).unwrap();
    let list = theme(json!([])).unwrap();
    let list = list.as_str().unwrap();
    assert!(list.contains("* Catppuccin"), "after the key:\n{list}");
    // Not while another visualizer is on screen.
    crate::handle("vis.destroy", &Value::Null).unwrap();
    crate::handle("key", &json!({"key": "ctrl+t"})).unwrap();
    let list = theme(json!([])).unwrap();
    let list = list.as_str().unwrap();
    assert!(list.contains("* Catppuccin"), "after leaving:\n{list}");

    for (event, params) in [
        ("playback.state", json!({"status": "paused"})),
        ("track.change", json!({"title": "x"})),
        ("app.start", json!({})),
    ] {
        assert_eq!(crate::handle(event, &params), Ok(Value::Null), "{event}");
    }

    // A band that is no number counts as silent.
    let mut bands = vec![0.6_f32; BANDS];
    bands[3] = 0.0;
    let silent = played(bands.clone());
    bands[3] = f32::NAN;
    assert!(played(bands) == silent, "a NaN band changes the frame");
}

// A draw that takes too long drops a level of detail, and fast ones bring
// it back.
#[test]
fn adapts_the_detail() {
    let track = with_drop(4.0);
    let mut h = load(Value::Null);
    h.host.lag = 0.03; // every look at the clock takes this long
    for bands in &track[..40] {
        h.tick(*bands, 24, 100, TICK);
    }
    let coarse = h.xmas.canvas.lod;
    assert!(coarse > 1, "detail {coarse} after slow draws");
    h.host.lag = 0.0;
    for bands in &track[40..120] {
        h.tick(*bands, 24, 100, TICK);
    }
    let fine = h.xmas.canvas.lod;
    assert!(fine == 1, "detail {fine} after fast draws");
    // A large panel starts with less.
    let mut h = load(Value::Null);
    h.tick(track[0], 90, 300, TICK);
    assert_eq!(h.xmas.canvas.lod, 3, "detail of a new 300x90 panel");
}

// With `cargo test --release speed -- --ignored --nocapture` this prints
// the time of a frame in the groove and of one while the tree is apart,
// and the slowest of the ten seconds around a drop. cliamp gives a frame
// 50 ms.
#[test]
#[ignore]
fn speed() {
    let track = with_drop(7.0);
    for (rows, cols) in [
        (7, 80),
        (12, 80),
        (24, 120),
        (40, 140),
        (60, 200),
        (90, 300),
    ] {
        let mut took = [0.0; 2];
        for (which, sec) in [19.0, 29.5].into_iter().enumerate() {
            let mut h = load(Value::Null);
            let first = (sec / TICK) as usize;
            for bands in &track[..first] {
                h.tick(*bands, 1, 1, TICK);
            }
            h.tick(track[first], rows, cols, TICK);
            let began = Instant::now();
            for bands in &track[first + 1..first + 31] {
                h.tick(*bands, rows, cols, TICK);
            }
            took[which] = began.elapsed().as_secs_f64() * 1000.0 / 30.0;
        }
        let mut h = load(Value::Null);
        let mut slowest = 0.0;
        for (i, bands) in track.iter().enumerate() {
            let large = i >= (25.0 / TICK) as usize;
            let (rows, cols) = if large { (rows, cols) } else { (1, 1) };
            let began = Instant::now();
            h.tick(*bands, rows, cols, TICK);
            // The first frame also builds the tree for the size.
            if i > (25.0 / TICK) as usize {
                slowest = f64::max(slowest, began.elapsed().as_secs_f64() * 1000.0);
            }
        }
        println!(
            "{cols}x{rows}: groove {:.2} ms, drop {:.2} ms, slowest {slowest:.2} ms",
            took[0], took[1]
        );
    }
}
