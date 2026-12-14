//! Xmas: a Christmas tree that grows to the beat and comes apart on a drop,
//! drawn with Braille dots.
mod draw;
mod music;
mod state;
mod tempo;
mod theme;
mod tree;

use cliamp_plugin::{Frame, Reply, Value, plugin};

fn handle(_: &str, _: &Value) -> Reply {
    Ok(Value::Null)
}

// An empty panel for now.
fn draw(frame: &Frame) -> Vec<u8> {
    let line = "\u{2800}".repeat(frame.cols);
    vec![line; frame.rows].join("\n").into_bytes()
}

plugin!(handle, draw);
