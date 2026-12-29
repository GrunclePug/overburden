# overburden

A side-on mining game in pixel art, where a robot digs down through ever harder layers.

![A small orange robot cuts through stone under a layer of dirt with a blue laser, between veins of coal and copper](docs/screenshot.png)

## Overview

Overburden is a 2D mining game for Linux in the spirit of Terraria. It is an early sandbox: one world of dirt, stone, deepstone and granite, a robot, three tools and a bag that never fills up. The game is a single binary with its art and data built in. It runs on [Oxel](https://github.com/GrunclePug/oxel), which draws the tiles and light and replays recorded games.

## Features

* **Layers**: Dig through four kinds of ground, each with its own ores and each harder than the one above.
* **Tools**: Switch between a pickaxe, a drill and a laser. Hard rock needs a better tool.
* **Caves and light**: Daylight fades as you go down, so bring torches, and ladders for the way back.
* **Seeds**: The same seed always makes the same world.
* **Recordings**: Record a game as text and play it back to exactly the same state, in a window or offscreen.
* **Rules without a window**: The simulation is a library that builds and tests with no window, GPU or sound.

## Installation

### Requirements

* Rust 1.100 or newer and Make
* pkg-config and ALSA development files for sound (`pkgconf` and `alsa-lib` on Arch, `pkg-config` and `libasound2-dev` on Debian and Ubuntu)
* A Vulkan driver, and Wayland or X11
* Mesa lavapipe for the tests (`vulkan-swrast` on Arch, `mesa-vulkan-drivers` on Debian and Ubuntu)

### Build

```sh
git clone https://github.com/GrunclePug/overburden
cd overburden
make build
sudo make install    # optional
```

`make build FEATURES=` builds a silent game that doesn't need ALSA.

## Usage

```sh
make play                                 # build and play
make play ARGS='play --seed 3 --zoom 2'   # another world, closer to the pixels
```

An installed game starts with `overburden`.

| Input | Action |
| --- | --- |
| A, D or the arrow keys | Move |
| Space | Jump |
| W, S | Climb a ladder up or down |
| Mouse | Aim |
| Left button | Dig |
| Right button | Place a ladder |
| F | Place a torch |
| 1, 2, 3 or the wheel | Pickaxe, drill or laser |
| -, = | Zoom |
| Escape | Pause |

### Configuration

These are the options of `overburden play`. `overburden --help` lists the other commands.

| Flag | Default | Description |
| --- | --- | --- |
| `--seed` | `0` | World seed |
| `--zoom` | by window height | Screen pixels per art pixel, from 1 to 16 |
| `--record` | off | Write the game's input to this file on exit |
| `--dump` | off | Write the final state to this file on exit |
| `--ticks` | no limit | Quit after this many ticks, 60 to a second |
| `--adapter` | `auto` | `auto`, `software` for lavapipe, or part of a graphics card's name |

Set `RUST_LOG=info` for more messages.

## Recordings

```sh
overburden play --record run.ron --dump live.ron
overburden replay run.ron
overburden headless --script run.ron --out replay --shots 60,600
cmp live.ron replay/dump.ron
```

`headless` needs no window. It writes a picture after each tick in `--shots`, and the final state to `dump.ron`. [`tests/tour.input.ron`](tests/tour.input.ron) is a script written by hand.

## Development

```sh
make play       # optimized build that is quick to rebuild
make run        # debug build
make test       # rules, a replay and a picture drawn by lavapipe
make golden     # accept how the replay ends and looks now
make lint       # clippy, with and without the client
make fmt        # format the code
make build      # release build
make clean      # remove build output
```

The rules are in `src/game.rs` and `src/world.rs`, and the picture is in `src/scene.rs`. Tiles, layers and art are RON files in `assets/`.

### With a local Oxel

Cargo fetches Oxel from GitHub at the version pinned in `Cargo.toml`. To change both at once, name a checkout:

```sh
make play OXEL=../oxel
```

This works with `build`, `run`, `play`, `test`, `golden` and `lint`. It leaves `Cargo.toml` and `Cargo.lock` as they are and applies to that one command.

## Contributing

Fork the repository and open a pull request.

## License

MIT. See [LICENSE](LICENSE).

## Author

Chad Humphries | [Website](https://grunclepug.com/) | [GitHub](https://github.com/GrunclePug) | [More projects](https://github.com/GrunclePug?tab=repositories)
