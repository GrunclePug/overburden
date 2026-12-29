//! The rules, without a window.

use overburden::game::{Act, Mine, Noise, TOOLS};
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
fn digging_down_fills_the_bag() {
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
    let bag: u32 = runner.game.bag.values().sum();
    assert!(collected > 3, "{collected}");
    assert_eq!(collected, bag as usize);
    let names: Vec<_> = runner
        .game
        .bag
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
    assert_eq!(TOOLS[runner.game.tool].0, "Pickaxe");
    assert!(noises.contains(&Noise::TooHard) && !noises.contains(&Noise::Break));
    assert_eq!(front(&runner, pos), granite);

    let noises = play(
        &mut runner,
        60,
        "[(from: 0, to: 0, press: [Laser]), (from: 1, to: 59, hold: [Dig])]",
    );
    assert_eq!(TOOLS[runner.game.tool].0, "Laser");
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
