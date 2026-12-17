# cliamp-plugin-xmas



https://github.com/user-attachments/assets/95b1e4d7-1dc7-4517-9b97-d8952be120b9



A music visualizer plugin for [cliamp](https://github.com/bjarneo/cliamp): a Christmas tree that grows to the beat, sheds in a break and comes apart on a drop. It is drawn with Braille dots, the aurora and the light on the snow are a background tint behind them.

The trunk and its boughs are always there. The needles, the string of lights, the baubles and at last the star go up within eight beats. Then the tree turns, one turn in eight beats, and changes direction every now and then. It hops on every beat: it is lowest right on the beat and stretches in between. On top of that:

- a kick runs up the string of lights and shakes snow off the boughs
- a snare lights every other bulb, and the star
- a hi-hat makes the needles, the stars and the snow glitter
- every bauble listens to one band of the spectrum, and so does every column of the aurora

The tree is the lamp of the scene. Every beat sends a ring of light out from it that lights up the firs, the snow and the aurora as it passes. Its lights throw sectors of color on the snow that turn with it, and the aurora hangs from the star. One wind moves the tree, the baubles, the snow and the aurora. In silence the lights go out one by one.

Every 16 beats something happens for four beats, in turn:

- a whirl of snow climbs around the tree, which spins once
- a gust bends the tree and blows the snow sideways
- a run of lights climbs the tree twice and jumps off the star, and the tree turns the other way

In a break the tree comes down one part per beat: the star leaves, the baubles drop into the snow and roll away, the lights go down the tree, and then the needles fall. How far it gets depends on how long the break is. When the music is back, what is missing grows again.

A drop blows everything off the boughs and puts it back within eight beats, or four if they are slow. It does that in three ways, one after the other:

- burst: it flies apart into a galaxy
- twister: it unwinds into a funnel from the top down
- blizzard: it turns to snow that the wind drives across the panel

The music coming back after a break, or a part that is clearly louder than the rest, counts as a drop too. With each track the tree sheds its needles and grows again with its colors in another order.

## Requirements

- cliamp 3 or newer, which runs plugins as WebAssembly.
- A terminal font with the Braille block (U+2800 to U+28FF).
- A terminal with 24-bit color.

## Install

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-xmas
```

Start cliamp and press `v` until you get to `Xmas`, or pick it with `Ctrl+V`. `V` toggles full screen. To start with it, set `visualizer = "Xmas"` in `config.toml`.

The command installs `xmas.wasm` from this repository, so you don't need Rust. To uninstall:

```sh
cliamp plugins remove xmas
```

## Themes

`Ctrl+T` switches to the next theme. The status bar shows its name and the choice is remembered. The key also shows up in the `Ctrl+K` list. It only works while the tree is on screen, so other visualizers can use the same key.

| Theme         |                                               |
| ------------- | --------------------------------------------- |
| `classic`     | ![classic](assets/themes/classic.png)         |
| `frost`       | ![frost](assets/themes/frost.png)             |
| `candy`       | ![candy](assets/themes/candy.png)             |
| `tokyo-night` | ![tokyo-night](assets/themes/tokyonight.png)  |
| `catppuccin`  | ![catppuccin](assets/themes/catppuccin.png)   |
| `gruvbox`     | ![gruvbox](assets/themes/gruvbox.png)         |
| `kode`        | ![kode](assets/themes/kode.png)               |

`classic` is the default. You can also set the theme in `~/.config/cliamp/config.toml`:

```toml
[plugins.xmas]
theme = "frost"
```

Spelling is flexible: `Tokyo Night`, `tokyo_night` and `tokyonight` all work, as do `catppuccin-mocha` and `gruvbox-dark`. An unknown name gives you the default theme and a warning in `~/.config/cliamp/plugins.log`. Between the key and the config, whichever you changed last wins.

From a shell, `cliamp plugins call xmas theme frost` switches the theme in the running player. Without a name it lists the themes.

The key needs the `keymap` permission, which `cliamp plugins install` and `cliamp plugins trust` show you. It is the only permission the plugin asks for.

## Configuration

Nothing is required. `cliamp setup xmas` has a form for the theme, its key, the pulse and the snowfall. These are the optional keys of `config.toml` with their defaults:

```toml
[plugins.xmas]
theme = "classic"
# Key that switches the theme, "off" for none.
theme_key = "ctrl+t"
# How strongly it reacts to the beat: 0 is off, 2 is double.
pulse = 1
# How much snow falls: 0 is none, 2 is double.
snowfall = 1
```

To build your own theme, override any of these colors. The values here are the ones of `classic`:

```toml
[plugins.xmas]
sky = "#060d24"     # top of the sky
horizon = "#24406e" # sky above the hills
ground = "#7c97c4"  # the snow on the hills
needle = "#1f8f4e"  # the tree
tip = "#8ee08a"     # tips of its boughs
trunk = "#8a5a34"
snow = "#eef5ff"    # flakes and the snow on the boughs
light1 = "#ff4d4d"  # lights and baubles
light2 = "#ffc94d"
light3 = "#4db8ff"
light4 = "#ff7ad9"
star = "#ffe27a"
aurora = "#3dffa8"  # the aurora, "off" for a plain sky
aurora2 = "#8a6bff" # top of it
hot = "#ffffff"     # highlights
drop = "#62f7ff"    # the aurora and the sparks in a drop
back = "#03060f"    # terminal background, which faint dots fade into
```

The `#` may be left out.

## Notes

- The tempo comes from how the whole spectrum rises and falls, and it is folded into 85 to 170 BPM, 55 to 110 BPM for calm music, so drum and bass at 174 BPM counts as 87 BPM. A clock of its own keeps the beat and is only steered by what is read, so it needs a few seconds to take on another tempo. Until a tempo is found the tree hops on kicks.
- cliamp gives a plugin 50 ms per frame. A frame takes about 0.2 ms at 140x40 and 0.6 ms at 300x90 on an Apple M4 Max (`cargo test --release speed -- --ignored --nocapture`, run natively), and two to three times that in the Wasm runtime of cliamp. If frames get slow anyway, the plugin draws fewer needles and flakes to keep up.
- A panel of more than 150,000 cells gets its firs over the first frames instead of with the first one. At a million cells, the most cliamp allows, a frame takes about 25 ms.
- In the seven rows of the player panel the tree is a small green one with a few lights. It looks best in full screen.
- When playback is paused everything slows down to a stop within a second, and the picture stands still until you play on.

## Development

The plugin is a Rust crate that compiles to WebAssembly. Besides Rust you need the CLI of cliamp 3, which puts `plugin.json` and `setup.json` into the `.wasm` file:

```sh
make check    # tests, then build xmas.wasm and run it in the diagnostic host of cliamp
make install
```

rustup installs the toolchain and the WebAssembly target that `rust-toolchain.toml` names.

`xmas.wasm` in the repository root is the file `cliamp plugins install` downloads, so it is committed with every release. cliamp wants a new approval for every new build. `sdk/` is the Rust SDK that `cliamp plugins new` generates. Errors end up in `~/.config/cliamp/plugins.log`.

The tests run the plugin natively against a fake of the cliamp host:

```sh
cargo test
```

`tests/data/bands` contains what cliamp's spectrum analysis makes of synthetic drum tracks: the bands for each tick and the times of the drum hits. The tests check that the tree finds the tempo in them and hops on the beat of each. They were recorded with the probe of [cliamp-plugin-jellyfish](https://github.com/konstantindenerz/cliamp-plugin-jellyfish).

After a change that is supposed to alter the picture, `UPDATE=1 cargo test frames` re-records the frame hashes in `tests/data/frames.txt`. The plugin takes sine, exponential and the like from the `libm` crate instead of the system, so the hashes are the same on every CPU and in the Wasm build.

To look at the picture without cliamp:

```sh
SHOTS=/tmp/shots cargo test shots -- --ignored          # a few frames as PNGs
THEMES=assets/themes cargo test gallery -- --ignored    # the theme screenshots
RECORD=/tmp/scenes cargo test record -- --ignored       # every frame of a few scenes, as JSON
```

## License

MIT
