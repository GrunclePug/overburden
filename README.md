# overburden

A side-on mining game in pixel art, where a robot digs down through ever harder layers.

![The robot stands at its research station on a hill, between an orange drop pod on the left and a charging post and a burning furnace on the right. Timber-framed panels show the battery, the depth, the hold and the tools](docs/screenshot.png)

## Overview

Overburden is a 2D mining game for Linux in the spirit of Terraria. A robot lands on a planet in a drop pod with a pickaxe, sells what it digs up, and builds furnaces and better tools to get deeper. It is early: there are worlds of dirt, stone, deepstone and granite, three tools, furnaces, elevators, conveyors and a research station with 18 things to find out. The game is a single binary with its art and data built in. It runs on [Oxel](https://github.com/GrunclePug/oxel), which draws the tiles and light and replays recorded games.

## Features

* **Layers**: Dig through four kinds of ground, each with its own ores and each harder than the one above.
* **Drop pod**: Home. It charges the battery, sells your goods to the ship in orbit by rocket, and has a workshop. Sell just your hold, or your hold and storage together down to how many of each you want to keep.
* **Storage**: The pod keeps any amount of anything. Whatever you build, study or fill takes from your hold first and then from storage, wherever you are. E puts your resources away and leaves you your bricks, conveyors and other parts, unless you press it again. R brings the parts back, but not the bricks.
* **Limits**: Say how many of an item always stay in storage, and at how many of what your machines make to stop. Hatches then hold back the last of your dirt, or all of it once you have enough bricks. A switch lets a hatch ignore that.
* **Steady lists**: The pod's pages are sorted into sections, such as conveyors, machines and blocks. Everything you ever had keeps its row, also when you run out of it, so nothing moves while your mine is running.
* **Furnaces**: Burn coal to turn ore into bars, which are worth more, and dirt into bricks. Build as many as you like, anywhere there is level ground, and lock one to a single ore if you want. Each piece melts by itself, so a little of one ore never holds up the next.
* **Blast furnaces**: Turn iron bars into steel. It takes coal for the fire and some more for the steel itself, and shares out what one conveyor brings.
* **Tools**: Keep the pickaxe for careful work, and build a drill to go fast. Both get better heads one after the other, from copper to crystal, which dig faster and get through harder rock. Far down the line there is a laser.
* **Smart or precise digging**: Dig whatever is in the way towards the pointer, or switch to only the block right under it.
* **Elevators**: Build a winch over a shaft you dug and ride its car up and down. Open the winch and put in bars to make it go deeper.
* **Research**: Build a research station and pick your way down a tree that grows through the layers and is about the robot, power, machines and processing. Each topic takes money, things you made and pieces of its layer, and opens those that grow from it.
* **Nodes and auto drills**: The richest veins grow around a node, which never runs out. Put an auto drill on it with some coal, and it brings up ore while you do something else. You can dig a node by hand too, but slowly. Clay and stone have nodes as well, for all the dirt and stone you need without digging up your base. When an update adds nodes, an older world gets them too, away from what you dug and built.
* **Building**: Click dirt, stone, bricks or ore in your hold and place it as blocks. A harder block takes the place of a softer one, so you can draw a stone floor right over the dirt below your furnaces. Machines stand on their edges, so you can dig out the middle and feed them from below.
* **Bricks, walls and pillars**: Make bricks of every rock and metal. They are for building and nobody buys them. Turn them into walls, pillars and beams that stand behind everything, rest roofs and floors on those, and hang doors that open by themselves.
* **Platforms**: Lay thin stone floors to walk on. Jump up through them, or tap down to drop to the next one. Conveyors, ducts, loaders, hatches and elevators go right through, and machines can stand on them.
* **Conveyors**: Set which way it runs, draw a line from either end, and it carries things up, down and sideways without any power. Draw straight over another line to cross it, or across a loader to pass below it, and nothing mixes. Whatever it ends at takes what it can use. To get things out of a machine again, put a hatch or a loader on it.
* **Loaders and splitters**: Loaders lift things between conveyors, machines and storage, so one line of coal can feed a row of furnaces. A splitter shares a conveyor out over several and over the machines right beside it, or joins several into one. Put splitters side by side across parallel lines to even them out: what one has no room for goes on to the next.
* **Steel conveyors and loaders**: Twice as fast as the first ones. Draw them over an old line, or hold Shift to see how many the whole line takes and replace it with a click. It runs on just as it did, and you get the old ones back.
* **Hatches**: One part to get conveyors in and out of anything: the pod, furnaces and auto drills. Conveyors that end at a hatch go in, and each one that leads away or begins beside it is filled, and so are splitters beside it. Machines let out all that they made, and storage the things you line up, in that order. One loop past a row of furnaces and back feeds them all from storage.
* **Ducts**: Later on, ducts take storage along to hatches anywhere, even down beside the elevator. They run behind everything else, need no power, and only work as long as they are joined to the pod.
* **Sorting**: Each side of a splitter can go first, take turns, only take what is left over or be shut, and can take nothing but the things you pick. One switch keeps those off the other sides. Everything is shared evenly kind by kind, however mixed the line is, and lights on the splitter show how it is set.
* **Groups in every filter**: Loaders, splitters, hatches and furnaces take single items or whole groups of them: ground, ore, fuel, bars and goods.
* **Wrench**: Always at hand to take up what you built. What a click would take shines red, and with Shift held that is the whole line: every conveyor of it, but not the loaders beside it. Nothing is lost, and what doesn't fit in your hold goes to storage.
* **Copied settings**: Copy how one loader, splitter or hatch is set up, place more like it, or paste it onto those that stand already.
* **Charging posts**: Burn coal underground to charge the battery far from the pod.
* **Mine overview**: One window with a map of all your machines and a light on each, a graph of what they make, and how much of everything comes and goes in a minute. It also lists what needs you and how much that costs.
* **Warnings**: When a machine runs dry, fills up or something gets stuck on a conveyor, a sign beside the toolbar says so, an arrow leads there, and the machine shows what is missing. Mute those you don't care about.
* **Blasting charges**: Place one, light it and get away. It breaks everything within a few tiles.
* **Hold**: Everything you dig up has a weight, and what doesn't fit stays on the ground. Dump your dirt to make room.
* **Interface in pixel art**: The hold lists items on the ground they come from, a strip shows how deep you are, and new finds fly to their row.
* **Treads and jets**: Drive into a wall to climb it, slowly and for free, or fly on battery power. A heavy hold drains the battery faster.
* **Battery**: It charges slowly by itself, and faster in daylight once you have solar panels. When it runs out, the robot moves at half speed until a cell is full, and nothing is lost.
* **Caves and light**: Daylight fades as you go down, so bring torches.
* **Saved worlds**: The game saves when you pause, when you quit and every few minutes, and goes on where you left it.
* **Settings**: Pause to change keys, sound, brightness, the zoom and the look of the panels, which come in timber, steel and robot shell.
* **Map**: The pause menu shows how far your tunnels got, which nodes you found and where the next layer begins.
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
make play                           # build, and go on with the last world
make play ARGS='play --new'         # start a new world
make play ARGS='play --seed 3'      # go to the world with seed 3, saved or new
```

An installed game starts with `overburden`.

| Input | Action |
| --- | --- |
| A, D or the arrow keys | Move, and climb the wall you drive into |
| Shift while moving | Sprint. It takes some of the battery, but less than the jets |
| Space | Jump, also off a wall. Hold it to fly |
| W, S | Climb up or down the wall beside you |
| S on a platform | Drop through it. Hold it to go on through the ones below |
| Mouse | Aim |
| W, S in an elevator | Drive it up or down. It stops where you let go |
| Left button | Dig, or place what is in hand. Hold it to draw a line of blocks, platforms, conveyors or ducts |
| Left button with the wrench | Take up what shines red. Hold it to take more of the same kind |
| Shift with the wrench | Take the whole line: conveyors up to the next splitter, a duct up to its next branch, a row of platforms, a wall, or all the loaders along a conveyor |
| Shift with a steel conveyor or loader | Replace the whole line, or all the loaders along a conveyor |
| Left button with an empty hand | Open the loader, splitter or hatch under the pointer |
| Left button on the hold or the toolbar | Take that in hand |
| Left button in storage | Take 10 of something, or one machine. Hold it to take more and more. Shift takes up to 100, and Ctrl all of it |
| R with bricks in hand | Make blocks, walls or pillars of them |
| Right button or F | Place a torch, or take up walls, platforms, conveyors, loaders, hatches and ducts with one of those in hand |
| 1, 2, 3, 4 or the wheel | Take the pickaxe, your best mining tool, the wrench or torches |
| 5 or the wheel | Take blocks to build with: dirt, or what you last clicked in the hold |
| 6 to 0 or the wheel | Take what else there is to put down: platforms, blasting charges, conveyors and machines, as the toolbar shows them |
| The key of what is in hand | Put it away. With an empty hand nothing gets dug or placed |
| E | Open the pod or a machine, then the orange button. In a shaft, call the elevator |
| Hold E or the orange button | Go on building the same thing, faster and faster, unless it costs money |
| Ctrl | Switch between smart digging and precise digging, which takes only the block under the pointer |
| R | The blue button in a window. Outside, turn around the line of conveyors you point at, or turn a loader, a splitter's settings or what is in hand. While you draw a line, turn a corner |
| C | Copy how the loader, splitter or hatch under the pointer is set up, and take one like it in hand if you have any |
| V | Paste that onto the one of its kind under the pointer. Hold it to go over many |
| Tab | Hide the labels over machines, nodes and the elevator while you build, or show them again. In the pod, the next page |
| M | Open the overview of the mine, anywhere |
| H | Hide the whole interface, for a picture of your base. H or Escape brings it back |
| X | Dump all the dirt you carry |
| -, = | Zoom |
| Escape | Close a window, pause, and go back in the menu |

All of these except Escape can be changed under Controls in the pause menu. `-` and `=` zoom unless you bind them to something else. The menu works with the mouse, or with the arrow keys, Enter, and Tab for the next page.

### Files

| Path | Contents |
| --- | --- |
| `~/.config/overburden/settings.ron` | Everything set in the menu |
| `~/.local/share/overburden/saves/` | One world for each seed |

`$XDG_CONFIG_HOME` and `$XDG_DATA_HOME` replace `~/.config` and `~/.local/share` when they are set.

### Configuration

These are the options of `overburden play`. `overburden --help` lists the other commands.

| Flag | Default | Description |
| --- | --- | --- |
| `--seed` | the last world | Play the world with this seed, saved or new |
| `--new` | off | Start a new world, over again if `--seed` names a saved one |
| `--zoom` | from the settings | Screen pixels per art pixel, from 1 to 16 |
| `--record` | off | Write the game's input to this file on exit |
| `--dump` | off | Write the final state to this file on exit |
| `--ticks` | no limit | Quit after this many ticks, 60 to a second |
| `--adapter` | `auto` | `auto`, `software` for lavapipe, or part of a graphics card's name |

Games with `--record`, `--dump` or `--ticks` start a new world and don't save it. Set `RUST_LOG=info` for more messages.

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

The rules are in `src/game.rs` and `src/world.rs`, the picture is in `src/scene.rs`, the pod and the machines are in `src/base.rs`, `src/camp.rs`, `src/stores.rs`, `src/lift.rs`, `src/rig.rs`, `src/node.rs`, `src/blocks.rs`, `src/door.rs`, `src/platform.rs`, `src/belts.rs`, `src/hatch.rs`, `src/setup.rs` and `src/wrench.rs`, research is in `src/research.rs`, and the interface is in `src/hud.rs`, `src/windows.rs`, `src/tree.rs`, `src/menu.rs` and `src/panel.rs`. Tiles, layers, items, art and the font are RON files in `assets/`.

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

The font in `assets/font.ron` is Jersey 10 by the Soft Type Project Authors, under the [SIL Open Font License 1.1](assets/font-license.txt).

## Author

Chad Humphries | [Website](https://grunclepug.com/) | [GitHub](https://github.com/GrunclePug) | [More projects](https://github.com/GrunclePug?tab=repositories)
