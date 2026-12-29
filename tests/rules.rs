//! The rules, without a window.

use overburden::base::LANDING;
use overburden::game::{Act, KIT, Mine, Noise};
use oxel_core::{InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Body, Kind, TilePos};

type Runner = SimRunner<Mine>;

/// A new game with the robot on the ground, a little way from its pod.
fn start() -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    let pod = runner.game.base.stations[0].foot();
    runner.game.body = Body::standing(pod + DVec2::new(12.0, -6.0), DVec2::new(1.25, 2.4));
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

fn item(runner: &Runner, name: &str) -> ItemId {
    runner.game.items.find(name).unwrap()
}

/// Puts items in the hold.
fn give(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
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
    let hold: u64 = runner.game.hold.stacks().map(|stack| stack.count).sum();
    assert!(collected > 3, "{collected}");
    assert_eq!(collected as u64, hold);
    let names: Vec<_> = runner
        .game
        .hold
        .stacks()
        .map(|stack| &*runner.game.items.get(stack.item).unwrap().name)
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
fn torches_need_something_to_hang_on() {
    let mut runner = start();
    // Straight up is open sky, with nothing beside it.
    let noises = play(
        &mut runner,
        2,
        "[(from: 0, to: 0, look: (-32, -64)), (from: 1, to: 1, press: [Torch])]",
    );
    assert_eq!(noises, []);

    // The robot's middle is just over a tile above its feet, so this points
    // at the tile that the robot stands in, right above the ground.
    let noises = play(
        &mut runner,
        2,
        "[(from: 0, to: 0, look: (0, 76)), (from: 1, to: 1, press: [Torch])]",
    );
    assert_eq!(noises, [Noise::Place]);
}

#[test]
fn a_world_from_before_the_treads_loads_without_its_ladders() {
    let mut runner = start();
    runner.game.held = 3;
    let spot = TilePos::at(runner.game.body.pos).offset(3, 0);
    let torch = runner.game.tiles.find("torch").unwrap();
    runner.game.grid.set_front(spot, torch);
    // What version 1 wrote, with a ladder where the torch is.
    let mut text = runner.save().unwrap();
    for (new, old) in [
        ("version: 2", "version: 1"),
        ("\"torch\"", "\"ladder\""),
        ("\"Torch\"", "4"),
        (", wall: 0, flying: false", ""),
        ("(\"low\", false),", ""),
    ] {
        assert!(text.contains(new), "{new}");
        text = text.replace(new, old);
    }
    let old = Runner::load(&text).unwrap();
    assert_eq!(front(&old, spot), Kind::AIR);
    assert_eq!(KIT[old.game.held].0, "Torch");
    assert_eq!(old.game.body, runner.game.body);
}

/// Digs `deep` tiles down under the robot, `wide` tiles to each side, and lets
/// it drop in.
fn pit(runner: &mut Runner, wide: i32, deep: i32) {
    let feet = TilePos::at(runner.game.body.feet());
    for y in -6..deep {
        for x in -wide..wide {
            runner.game.grid.set_front(feet.offset(x, y), Kind::AIR);
        }
    }
    play(runner, 120, "[]");
    assert!(runner.game.body.grounded);
}

#[test]
fn treads_climb_out_of_a_pit_for_free_even_on_an_empty_battery() {
    let mut runner = start();
    let top = runner.game.body.feet().y;
    pit(&mut runner, 2, 20);
    (runner.game.power, runner.game.low) = (0.0, true);
    play(&mut runner, 240, "[(from: 0, to: 239, hold: [Right])]");
    assert!(runner.game.low && runner.game.stride.wall == 1);
    assert!(runner.game.body.feet().y < top + 10.0, "slow, but halfway");
    play(&mut runner, 140, "[(from: 0, to: 139, hold: [Right])]");
    assert!(runner.game.body.feet().y <= top, "over the top");
    assert!(!runner.game.low, "the RTG charged a cell on the way");
}

#[test]
fn jets_use_the_battery_and_a_full_hold_makes_them_use_more() {
    let fly = |kg: u64| {
        let mut runner = start();
        if kg > 0 {
            give(&mut runner, "dirt", kg);
        }
        let from = runner.game.body.pos.y;
        let up = "[(from: 0, to: 0, press: [Jump]), (from: 0, to: 179, hold: [Jump])]";
        play(&mut runner, 180, up);
        assert!(runner.game.stride.flying);
        assert!(runner.game.body.pos.y < from - 20.0);
        1.0 - runner.game.power
    };
    let (empty, full) = (fly(0), fly(500));
    assert!(empty > 0.1 && full > empty * 1.5, "{empty} against {full}");
}

#[test]
fn an_empty_battery_ends_a_flight_until_a_cell_is_charged() {
    let mut runner = start();
    runner.game.power = 0.05;
    let up = "[(from: 0, to: 0, press: [Jump]), (from: 0, to: 119, hold: [Jump])]";
    let noises = play(&mut runner, 120, up);
    assert!(noises.contains(&Noise::Empty));
    assert!(runner.game.low && !runner.game.stride.flying);
    play(&mut runner, 400, "[]");
    assert!(!runner.game.low && runner.game.power >= 0.1);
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
    let [dirt, gold] = ["dirt", "gold"].map(|name| item(&runner, name));
    let room = runner.game.capacity() - 4;
    give(&mut runner, "dirt", room);
    assert_eq!(runner.game.kg(), room, "a piece of dirt weighs a kilogram");
    bury(&mut runner, "gold");
    let dig = "[(from: 0, to: 0, look: (-32, 64), press: [Laser]), (from: 1, to: 29, hold: [Dig])]";
    let noises = play(&mut runner, 30, dig);
    assert!(noises.contains(&Noise::Break) && !noises.contains(&Noise::Collect));
    assert!(runner.game.full && !runner.game.drops.is_empty());

    let noises = play(&mut runner, 60, "[(from: 0, to: 0, press: [Dump])]");
    let dumps = noises.iter().filter(|&&n| n == Noise::Dump).count();
    assert_eq!(dumps, 1);
    assert!(runner.game.hold.count(dirt) == 0);
    assert!(runner.game.hold.count(gold) > 0 && !runner.game.full);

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
