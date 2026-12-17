# cliamp-plugin-xmas

A Christmas tree visualizer for [cliamp](https://github.com/bjarneo/cliamp), drawn with Braille dots.

https://github.com/user-attachments/assets/95b1e4d7-1dc7-4517-9b97-d8952be120b9

## Features

- The tree hops to the beat, kicks and snares light up the bulbs
- Every bauble reacts to one band of the spectrum
- In a break the tree loses its star, baubles, lights and needles, and grows back when the music returns
- On a drop it flies apart (galaxy, twister or blizzard) and builds itself again
- Snow, wind and an aurora in the background
- 7 themes, or your own colors

## Requirements

- cliamp 3 or newer
- A font with Braille characters and a terminal with true color

## Install

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-xmas
```

This downloads the prebuilt `xmas.wasm`, no Rust needed. Remove it with `cliamp plugins remove xmas`.

## Usage

| Key      | Action                       |
| -------- | ---------------------------- |
| `v`      | Next visualizer              |
| `Ctrl+V` | Pick a visualizer            |
| `V`      | Full screen                  |
| `Ctrl+T` | Next theme, while it's shown |

Press `v` until you get to `Xmas`. It looks best in full screen. To start with it, set `visualizer = "Xmas"` in `~/.config/cliamp/config.toml`.

`Ctrl+T` needs the `keymap` permission, which cliamp asks you about on install. It's the only one the plugin uses.

## Themes

| `classic` | `frost` | `candy` |
| --- | --- | --- |
| ![classic](assets/themes/classic.png) | ![frost](assets/themes/frost.png) | ![candy](assets/themes/candy.png) |
| **`tokyo-night`** | **`catppuccin`** | **`gruvbox`** |
| ![tokyo-night](assets/themes/tokyonight.png) | ![catppuccin](assets/themes/catppuccin.png) | ![gruvbox](assets/themes/gruvbox.png) |
| **`kode`** | | |
| ![kode](assets/themes/kode.png) | | |

## Configuration

Run `cliamp setup xmas`, or edit `~/.config/cliamp/config.toml`:

```toml
[plugins.xmas]
theme = "classic"
theme_key = "ctrl+t"  # "off" to disable
pulse = 1             # beat reaction, 0 to 2
snowfall = 1          # 0 to 2
```

<details>
<summary>Custom colors</summary>

Any of these override the theme. The values are the ones of `classic`.

```toml
[plugins.xmas]
sky = "#060d24"
horizon = "#24406e"
ground = "#7c97c4"
needle = "#1f8f4e"
tip = "#8ee08a"
trunk = "#8a5a34"
snow = "#eef5ff"
light1 = "#ff4d4d"
light2 = "#ffc94d"
light3 = "#4db8ff"
light4 = "#ff7ad9"
star = "#ffe27a"
aurora = "#3dffa8"   # "off" for a plain sky
aurora2 = "#8a6bff"
hot = "#ffffff"
drop = "#62f7ff"
back = "#03060f"     # terminal background
```

</details>

## Building

You need Rust and the cliamp 3 CLI.

```sh
cargo test
make check     # tests, build xmas.wasm, run it in the cliamp test host
make install
```

Errors go to `~/.config/cliamp/plugins.log`.

## License

MIT
