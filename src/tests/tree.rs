use super::{
    DROP_SEC, GROOVE, TICK, Tree, check_frame, load, music, parse, recording, song, with_drop,
};
use crate::state::{BANDS, Kind, PARTS};
use crate::xmas::Status::{Paused, Playing, Stopped};
use cliamp_plugin::{Value, json};
use std::f64::consts::TAU;

// The tree starts with a few parts, only grows, and is complete within a
// few seconds, also to music without a beat and in silence.
#[test]
fn grows() {
    let ticks = (8.0 / TICK) as usize;
    let tracks = [
        ("groove", song(&[(8.0, 1.0)])),
        ("quiet", song(&[(8.0, 0.08)])),
        ("silence", song(&[(8.0, 0.0)])),
        ("lofi", recording("lofi").bands[..ticks].to_vec()),
        ("nodrums", recording("nodrums").bands[..ticks].to_vec()),
    ];
    for (name, bands) in tracks {
        let mut h = load(Value::Null);
        let first = h.tree().built;
        assert!(first >= 2, "{name}: starts with {first} parts");
        let (mut last, mut done) = (first, None);
        for (i, tr) in h.play(&bands).into_iter().enumerate() {
            let sec = i as f64 * TICK;
            let built = tr.built;
            assert!(
                built >= last,
                "{name}: {sec:.2} s: {built} parts after {last}"
            );
            last = built;
            if done.is_none() && built == PARTS {
                done = Some(sec);
            }
        }
        assert!(
            done.is_some_and(|sec| sec <= 7.0),
            "{name}: complete after {done:?} s"
        );
    }
}

// A magenta trunk and green needles, and nothing else is.
fn wood_theme() -> Value {
    json!({
        "trunk": "#ff00ff", "light1": "#ffff00", "light2": "#ffff00", "light3": "#ffff00",
        "light4": "#ffff00", "needle": "#00ff00", "tip": "#00ff00", "aurora": "off",
        "aurora2": "#000000", "sky": "#000000", "horizon": "#000000",
    })
}

fn green(c: [u8; 3]) -> bool {
    c[1] > c[0].saturating_add(25) && c[1] > c[2].saturating_add(25)
}

// shown counts the cells of the wood and the needles in a frame.
fn shown(out: &str, rows: usize, cols: usize) -> usize {
    let cells = parse(out, rows, cols, [0; 3]).into_iter().flatten();
    cells
        .filter(|c| {
            let [r, g, b] = c.fg;
            let wood = r > g.saturating_add(25) && b > g.saturating_add(25);
            c.dots != 0 && (wood || green(c.fg))
        })
        .count()
}

// greens counts the dots of the needles in a frame.
fn greens(out: &str, rows: usize, cols: usize) -> u32 {
    let cells = parse(out, rows, cols, [0; 3]).into_iter().flatten();
    cells
        .filter(|c| green(c.fg))
        .map(|c| c.dots.count_ones())
        .sum()
}

// There is a tree in every frame: at the start, in quiet parts and silence,
// in a break, in a drop, and when a quieter track follows.
#[test]
fn always_a_tree() {
    let (rows, cols) = (24, 80);
    let mut h = load(wood_theme());
    h.status(Stopped);
    let n = shown(&h.tick([0.0; BANDS], rows, cols, TICK), rows, cols);
    assert!(n >= 20, "stopped: {n} cells");
    for moves in 0..3 {
        let mut h = load(wood_theme());
        h.xmas.s.moves = moves;
        let mut track = with_drop(10.0);
        track.extend(song(&[(10.0, 0.15), (3.0, 0.0), (6.0, 0.5)]));
        let (mut least, mut at) = (usize::MAX, 0.0);
        for (i, bands) in track.into_iter().enumerate() {
            if i == (38.0 / TICK) as usize || i == (48.0 / TICK) as usize {
                h.next_track();
            }
            let n = shown(&h.tick(bands, rows, cols, TICK), rows, cols);
            if n < least {
                (least, at) = (n, i as f64 * TICK);
            }
        }
        assert!(
            least >= 20,
            "move {moves}: only {least} cells of the tree at {at:.2} s"
        );
    }
}

// A quieter track that follows without a pause is no break.
#[test]
fn quieter_track() {
    let mut h = load(Value::Null);
    h.play(&song(&[(30.0, 1.0)]));
    h.next_track();
    for (i, tr) in h.play(&song(&[(12.0, 0.35)])).into_iter().enumerate() {
        let sec = i as f64 * TICK;
        assert!(
            sec <= 9.0 || tr.built == PARTS,
            "{sec:.1} s into the quiet track: {} of {PARTS} parts",
            tr.built
        );
    }
}

// A break takes parts down, and a drop after it brings all of them back.
#[test]
fn break_and_drop() {
    for moves in 0..3 {
        let mut h = load(Value::Null);
        h.xmas.s.moves = moves;
        let run = h.play(&with_drop(12.0));
        let (mut least, mut apart, mut whole) = (usize::MAX, None, None);
        for (i, tr) in run.iter().enumerate() {
            let sec = i as f64 * TICK;
            if sec > 20.0 && sec < DROP_SEC {
                least = least.min(tr.built);
            } else if sec >= DROP_SEC && tr.apart && apart.is_none() {
                apart = Some(sec);
            } else if apart.is_some() && !tr.apart && whole.is_none() {
                whole = Some(sec);
            }
        }
        let end = run[run.len() - 1];
        assert!(
            least <= PARTS - 6,
            "move {moves}: only down to {least} of {PARTS} parts in the break"
        );
        let apart = apart.expect("a drop");
        assert!(
            apart <= DROP_SEC + 1.5,
            "move {moves}: came apart at {apart:.2} s, the drop is at {DROP_SEC:.2} s"
        );
        let secs = whole.expect("the tree back") - apart;
        let beats = secs * GROOVE / 60.0;
        assert!(
            (7.0..=9.0).contains(&beats) && secs <= 4.5,
            "move {moves}: apart for {beats:.1} beats, want 8"
        );
        assert!(
            end.built == PARTS,
            "move {moves}: {} of {PARTS} parts after the drop",
            end.built
        );
        assert_eq!(end.moves, moves + 1, "move {moves}: drops so far");
    }
}

// In the groove there is a whirl, a gust and a run of lights, one every 16
// beats while the tree is complete, and the tree turns both ways. None of
// them takes it apart.
#[test]
fn events() {
    let mut h = load(Value::Null);
    let beat = 60.0 / GROOVE;
    let mut starts: Vec<f64> = Vec::new();
    let mut whole = true; // since the last event
    let mut seen = Vec::new();
    let (mut wind, mut least, mut most) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut last = 0;
    for (i, bands) in song(&[(50.0, 1.0)]).into_iter().enumerate() {
        h.tick(bands, 12, 60, TICK);
        let at = i as f64 * TICK;
        let s = &h.xmas.s;
        if s.events != last {
            last = s.events;
            if let Some(before) = starts.last()
                && whole
            {
                let gap = (at - before) / beat;
                assert!(
                    (15.0..=17.5).contains(&gap),
                    "{at:.2} s: {gap:.1} beats after the event before"
                );
            }
            starts.push(at);
            whole = true;
        }
        if let Some(e) = &s.event {
            if !seen.contains(&e.kind) {
                seen.push(e.kind);
            }
            if e.kind == Kind::Gust {
                wind = wind.max(s.wind.abs());
            }
        }
        (least, most) = (least.min(s.turn), most.max(s.turn));
        // A quiet spell of the track takes parts down, and the events wait.
        whole = whole && s.built == PARTS;
        assert!(s.apart.is_none(), "{at:.2} s: apart without a drop");
    }
    assert!(seen.len() == 3, "saw the events {seen:?}, want all three");
    assert!(wind >= 0.4, "wind of {wind:.2} in a gust");
    assert!(
        least <= -0.8 && most >= 0.8,
        "turns from {least:.2} to {most:.2}, want both ways"
    );
}

// A whirl spins the tree once more, always the same way.
#[test]
fn whirl() {
    let mut h = load(Value::Null);
    let (mut from, mut way, mut whirls) = (0.0, 0.0, 0);
    let mut inside = false;
    for (i, bands) in song(&[(80.0, 1.0)]).into_iter().enumerate() {
        h.tick(bands, 12, 60, TICK);
        let at = i as f64 * TICK;
        let s = &h.xmas.s;
        let whirl = s.event.as_ref().is_some_and(|e| e.kind == Kind::Whirl);
        if whirl == inside {
            assert!(
                !inside || way * s.turn >= 0.5,
                "{at:.1} s: turns the other way in a whirl"
            );
            continue;
        }
        inside = whirl;
        if whirl {
            (from, way) = (s.spin, 1.0_f64.copysign(s.turn));
            continue;
        }
        whirls += 1;
        let turns = way * (s.spin - from) / TAU;
        assert!(
            (1.2..=1.8).contains(&turns),
            "{at:.1} s: the tree turned {turns:.2} times in a whirl, want 1.5"
        );
    }
    assert!(whirls >= 2, "{whirls} whirls");
}

// Events need a complete tree: none starts before it is, or while baubles
// lie in the snow after a break, and nothing falls during one. After the
// tree is complete again it takes about 16 beats to the next.
#[test]
fn events_need_a_tree() {
    let beat = 60.0 / GROOVE;
    for gain in [0.3, 0.5, 0.65, 0.7] {
        for back in [0.75, 1.0] {
            let mut h = load(Value::Null);
            let (mut events, mut whole) = (0, 0.0);
            let mut last = Tree::default();
            let track = song(&[(40.0, 1.0), (8.0, gain), (20.0, back)]);
            for (i, tr) in h.play(&track).into_iter().enumerate() {
                let sec = i as f64 * TICK;
                let complete = tr.built == PARTS;
                if complete && (last.built < PARTS || last.apart && !tr.apart) {
                    whole = sec;
                }
                assert!(
                    tr.event.is_none() || complete,
                    "gain {gain}, back {back}: event at {sec:.2} s with {} of {PARTS} parts",
                    tr.built
                );
                if tr.events != events {
                    events = tr.events;
                    let beats = (sec - whole) / beat;
                    assert!(
                        beats >= 14.5,
                        "gain {gain}, back {back}: event at {sec:.2} s, {beats:.1} beats after the tree was whole"
                    );
                }
                last = tr;
            }
        }
    }
}

// The tree doesn't jump when it comes apart, nor when it is back: the
// needles of the frame before and the one after are about the same.
#[test]
fn drop_is_smooth() {
    let (rows, cols) = (40, 140);
    for moves in 0..3 {
        let mut h = load(wood_theme());
        h.xmas.s.moves = moves;
        // Straight into a loud part, so the tree is whole when it comes
        // apart.
        let track = song(&[(16.0, 0.6), (10.0, 1.0)]);
        let (mut last, mut apart, mut joints) = (0, false, 0);
        for (i, bands) in track.into_iter().enumerate() {
            let n = greens(&h.tick(bands, rows, cols, TICK), rows, cols);
            if h.tree().apart != apart {
                apart = !apart;
                joints += 1;
                let change = (f64::from(n) / f64::from(last) - 1.0).abs();
                assert!(
                    change <= 0.25,
                    "move {moves}, {:.2} s: {:.0}% of the needles at once",
                    i as f64 * TICK,
                    100.0 * change
                );
            }
            last = n;
        }
        assert!(joints >= 2, "move {moves}: {joints} joints, want 2");
    }
}

// After a break the drop picks the baubles up from the snow: they are still
// there as it begins, and in the air two beats later.
#[test]
fn drop_picks_up_the_baubles() {
    let (rows, cols) = (40, 140);
    for moves in 0..3 {
        let mut h = load(wood_theme());
        h.xmas.s.moves = moves;
        let (mut last, mut lying, mut drop_at) = (0, 0, None);
        for (i, bands) in with_drop(3.0).into_iter().enumerate() {
            let out = h.tick(bands, rows, cols, TICK);
            let ground = parse(&out, rows, cols, [0; 3]).split_off(rows - 3);
            let yellow = |c: &super::Cell| {
                let [r, g, b] = c.fg;
                r > b.saturating_add(60) && g > b.saturating_add(60)
            };
            let cells = ground.into_iter().flatten().filter(yellow);
            let n: u32 = cells.map(|c| c.dots.count_ones()).sum();
            if drop_at.is_none() && h.tree().apart {
                (drop_at, lying) = (Some(i), last);
                assert!(
                    lying >= 50 && n >= lying * 3 / 4,
                    "move {moves}: {lying} dots on the snow, {n} as the drop begins"
                );
            }
            let later = drop_at.is_some_and(|at| i == at + 20);
            assert!(
                !later || n <= lying / 2,
                "move {moves}: {n} of {lying} dots on the snow two beats later"
            );
            last = n;
        }
        assert!(drop_at.is_some(), "move {moves}: no drop");
    }
}

// The lights go out in silence and come back on with the music.
#[test]
fn lights() {
    let mut h = load(Value::Null);
    let run = h.play(&song(&[(10.0, 1.0), (5.0, 0.0), (3.0, 1.0)]));
    let at = |sec: f64| run[(sec / TICK) as usize];
    assert!(at(9.9).lit >= 1.0, "{:.2} lit in the music", at(9.9).lit);
    assert!(at(14.9).lit <= 0.0, "{:.2} lit in silence", at(14.9).lit);
    assert!(at(14.9).built >= at(9.9).built, "silence took parts down");
    let end = run[run.len() - 1].lit;
    assert!(end >= 1.0, "{end:.2} lit after the silence");
}

// A new track plants a new tree. The event for the first one finds nothing
// to take down.
#[test]
fn new_track() {
    let mut h = load(Value::Null);
    h.next_track();
    h.play(&song(&[(8.0, 1.0)]));
    let before = h.tree();
    assert!(
        before.seed == 1 && before.built == PARTS,
        "before the change: {before:?}"
    );
    h.next_track();
    h.play(&song(&[(0.5, 1.0)]));
    let tr = h.tree();
    assert!(
        tr.built == 0 && tr.seed == 1,
        "right after the change: {tr:?}"
    );
    h.play(&song(&[(6.0, 1.0)]));
    let tr = h.tree();
    assert!(
        tr.seed == 2 && tr.built == PARTS,
        "a few seconds after the change: {tr:?}"
    );

    // Also while it is apart.
    let mut h = load(Value::Null);
    h.play(&with_drop(2.0));
    assert!(h.tree().apart, "not apart");
    h.next_track();
    h.play(&song(&[(5.0, 1.0)]));
    let tr = h.tree();
    assert!(
        tr.seed == 2 && !tr.apart,
        "a track change in a drop: {tr:?}"
    );
}

// Every phase fits every panel, and nothing but Braille gets into a frame.
#[test]
fn sizes() {
    let sizes = [
        (1, 1),
        (1, 80),
        (2, 3),
        (40, 1),
        (5, 60),
        (12, 300),
        (60, 20),
        (40, 140),
    ];
    for size in sizes {
        for moves in 0..3 {
            let mut h = load(Value::Null);
            h.xmas.s.moves = moves;
            for (i, bands) in with_drop(5.0).into_iter().enumerate() {
                // Most of the track only has to play, not to be drawn large.
                let (rows, cols) = if i % 10 == 0 { size } else { (1, 1) };
                check_frame(&h.tick(bands, rows, cols, TICK), rows, cols);
            }
        }
    }
    let mut h = load(Value::Null);
    for (rows, cols) in [(0, 0), (0, 80), (24, 0)] {
        let out = h.tick(music(GROOVE, 0.0, 1.0), rows, cols, TICK);
        assert!(out.is_empty(), "{rows}x{cols}: {out:?}");
    }
}

// A panel of a million cells, the most cliamp allows, gets its firs over
// the first frames, so that none of them takes too long.
#[test]
fn largest_panel() {
    let (rows, cols) = (256, 4096);
    // Green firs, and on the left of the panel nothing else is.
    let mut h = load(json!({"needle": "#00ff00", "horizon": "#00ff00"}));
    let firs = |out: &str| {
        let lines = parse(out, rows, cols, [0; 3]);
        let left = lines.iter().flat_map(|line| &line[..cols / 4]);
        left.filter(|c| c.dots != 0 && green(c.fg)).count()
    };
    let track = song(&[(0.75, 1.0)]);
    let mut frames = track
        .into_iter()
        .map(|bands| h.tick(bands, rows, cols, TICK));
    let first = frames.next().unwrap();
    check_frame(&first, rows, cols);
    assert!(
        firs(&first) == 0,
        "{} cells of firs in the first frame",
        firs(&first)
    );
    let last = frames.last().unwrap();
    check_frame(&last, rows, cols);
    assert!(
        firs(&last) > 500,
        "{} cells of firs after 15 frames",
        firs(&last)
    );
}

// In the panel of the player, which is seven rows high, the tree is still a
// green one that gets wider from the top down.
#[test]
fn small() {
    const ROWS: usize = 7;
    let cols = 80;
    let mut h = load(wood_theme());
    let mut wide = [0; ROWS]; // cells of needles per row, over all frames
    let (mut needles, mut ornaments) = (0, 0);
    for (i, bands) in song(&[(20.0, 1.0)]).into_iter().enumerate() {
        if i as f64 * TICK < 10.0 || i % 4 != 0 {
            h.tick(bands, 1, 1, TICK);
            continue;
        }
        let out = h.tick(bands, ROWS, cols, TICK);
        for (row, line) in parse(&out, ROWS, cols, [0; 3]).into_iter().enumerate() {
            for c in line.into_iter().filter(|c| c.dots != 0) {
                let [r, g, b] = c.fg;
                if green(c.fg) {
                    needles += 1;
                    wide[row] += 1;
                } else if r > b.saturating_add(25) && g > b.saturating_add(25) {
                    ornaments += 1;
                }
            }
        }
    }
    assert!(
        needles >= 2 * ornaments,
        "{needles} green cells, but {ornaments} of the ornaments"
    );
    assert!(
        wide[ROWS - 2] >= 2 * wide[1],
        "not wider at the bottom: {wide:?}"
    );
}

// Broken bands don't break the picture.
#[test]
fn odd_bands() {
    for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0, 1e300] {
        let mut h = load(Value::Null);
        h.warm_up();
        for _ in 0..20 {
            let out = h.tick([odd; BANDS], 12, 60, TICK);
            check_frame(&out, 12, 60);
            assert!(
                !out.to_lowercase().contains("nan"),
                "{odd} made it into a color"
            );
        }
        h.play(&song(&[(3.0, 1.0)]));
        check_frame(&h.next_frame(), 12, 60);
    }
}

// A paused picture comes to rest within a second and then stands still, a
// stopped one right away.
#[test]
fn pause() {
    let silent = [0.0; BANDS];
    let mut h = load(Value::Null);
    h.warm_up();
    h.status(Paused);
    for _ in 0..30 {
        h.tick(silent, 12, 60, TICK);
    }
    let mut still = String::new();
    for _ in 0..5 {
        still = h.tick(silent, 12, 60, 1.5);
    }
    assert!(
        h.tick(silent, 12, 60, 1.5) == still,
        "the paused picture moves"
    );
    h.status(Playing);
    assert!(
        h.next_frame() != still,
        "the picture stands still after the pause"
    );
    h.status(Stopped);
    let still = h.tick(silent, 12, 60, TICK);
    assert!(
        h.tick(silent, 12, 60, TICK) == still,
        "the stopped picture moves"
    );
}
