//! The rules, without a window.

use overburden::game::{Act, KIT, Mine, Noise};
use oxel_core::{InputScript, SimRunner};
use oxel_tiles::{Kind, TilePos};

type Runner = SimRunner<Mine>;

/// A new game with the robot on the ground.
fn start() -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, 60, "[]");
    assert!(runner.game.body.grounded);
    runner
}

/// Plays `ticks` ticks of input and returns the noises made.
fn play(runner: &mut Runner, ticks: u64, segments: &str) -> Vec<Noise> {
    let script = format!("(seed: 0, ticks: {ticks}, segments: {segments})");
    let mut noises = Vec::new();
    for frame in InputScript::<Act>::parse(&script)
        .unwrap()
        .compile()
        .unwrap()
    {
        runner.step(&frame).unwrap();
        noises.extend(runner.game.events.iter().map(|event| event.noise));
    }
    noises
}

fn front(runner: &Runner, pos: TilePos) -> Kind {
    runner.game.grid.get(pos).unwrap().front
}

#[test]
fn digging_down_fills_the_hold() {
    let mut runner = start();
    let top = runner.game.body.feet().y;
    // The aim starts two tiles to the right. This turns it straight down.
    let noises = play(
        &mut runner,
        240,
        "[(from: 0, to: 0, look: (-32, 64)), (from: 1, to: 239, hold: [Dig])]",
    );
    assert!(runner.game.body.feet().y > top + 3.0);
    let collected = noises.iter().filter(|&&n| n == Noise::Collect).count();
    let hold: u32 = runner.game.hold.values().sum();
    assert!(collected > 3, "{collected}");
    assert_eq!(collected, hold as usize);
    let names: Vec<_> = runner
        .game
        .hold
        .keys()
        .map(|&kind| &runner.game.tiles.get(kind).name)
        .collect();
    assert_eq!(names, ["dirt"], "grass breaks into dirt");
}

#[test]
fn hard_rock_needs_a_better_tool() {
    let mut runner = start();
    play(&mut runner, 1, "[(from: 0, to: 0, look: (-32, 64))]");
    let pos = runner.game.target.unwrap();
    let granite = runner.game.tiles.find("granite").unwrap();
    runner.game.grid.set_front(pos, granite);

    let noises = play(&mut runner, 300, "[(from: 0, to: 299, hold: [Dig])]");
    assert_eq!(KIT[runner.game.held].0, "Pickaxe");
    assert!(noises.contains(&Noise::TooHard) && !noises.contains(&Noise::Break));
    assert_eq!(front(&runner, pos), granite);

    let noises = play(
        &mut runner,
        60,
        "[(from: 0, to: 0, press: [Laser]), (from: 1, to: 59, hold: [Dig])]",
    );
    assert_eq!(KIT[runner.game.held].0, "Laser");
    assert!(noises.contains(&Noise::Break));
    assert_eq!(front(&runner, pos), Kind::AIR);
}

#[test]
fn ladders_need_something_to_hang_on() {
    let mut runner = start();
    // Straight up is open sky, with nothing beside it.
    let noises = play(
        &mut runner,
        2,
        "[(from: 0, to: 0, look: (-32, -64)), (from: 1, to: 1, hold: [Ladder])]",
    );
    assert_eq!(noises, []);

    // The robot's middle is just over a tile above its feet, so this points
    // at the tile that the robot stands in, right above the ground.
    let noises = play(
        &mut runner,
        2,
        "[(from: 0, to: 0, look: (0, 76)), (from: 1, to: 1, hold: [Ladder])]",
    );
    assert_eq!(noises, [Noise::Place]);
}

/// Turns the ground around the robot into `kind`, 9 tiles wide and deep.
fn bury(runner: &mut Runner, kind: &str) {
    let game = &mut runner.game;
    let kind = game.tiles.find(kind).unwrap();
    let feet = TilePos::at(game.body.feet());
    for y in 0..9 {
        for x in -4..=4 {
            game.grid.set_front(feet.offset(x, y), kind);
        }
    }
}

#[test]
fn a_full_hold_leaves_the_rest_on_the_ground_until_dirt_is_dumped() {
    let mut runner = start();
    let [dirt, gold] = ["dirt", "gold"].map(|name| runner.game.tiles.find(name).unwrap());
    let room = runner.game.capacity() - 4;
    runner.game.hold.insert(dirt, room);
    assert_eq!(runner.game.kg(), room, "a piece of dirt weighs a kilogram");
    bury(&mut runner, "gold");
    let dig = "[(from: 0, to: 0, look: (-32, 64), press: [Laser]), (from: 1, to: 29, hold: [Dig])]";
    let noises = play(&mut runner, 30, dig);
    assert!(noises.contains(&Noise::Break) && !noises.contains(&Noise::Collect));
    assert!(runner.game.full && !runner.game.drops.is_empty());

    let noises = play(&mut runner, 60, "[(from: 0, to: 0, press: [Dump])]");
    let dumps = noises.iter().filter(|&&n| n == Noise::Dump).count();
    assert_eq!(dumps, 1);
    assert!(!runner.game.hold.contains_key(&dirt));
    assert!(runner.game.hold[&gold] > 0 && !runner.game.full);

    let noises = play(&mut runner, 1, "[(from: 0, to: 0, press: [Dump])]");
    assert!(!noises.contains(&Noise::Dump), "there is no dirt left");
}

#[test]
fn what_is_in_hand_is_placed_instead_of_dug() {
    let mut runner = start();
    let torch = runner.game.tiles.find("torch").unwrap();
    let noises = play(
        &mut runner,
        30,
        "[(from: 0, to: 0, look: (-32, 12), press: [Torches]), (from: 1, to: 29, hold: [Dig])]",
    );
    assert_eq!(noises, [Noise::Place], "one press places one torch");
    let pos = TilePos::at(runner.game.body.pos + runner.game.aim.offset());
    assert_eq!(front(&runner, pos), torch);
    assert_eq!(runner.game.target, None);
}

#[test]
fn depth_starts_at_the_grass() {
    let mut runner = start();
    assert_eq!((runner.game.depth(), runner.game.deepest), (0, 0));
    play(
        &mut runner,
        240,
        "[(from: 0, to: 0, look: (-32, 64), press: [Drill]), (from: 1, to: 239, hold: [Dig])]",
    );
    assert!(runner.game.depth() > 5);
    assert_eq!(runner.game.deepest, runner.game.depth());
}
