//! Better blocks in the place of others, walls and pillars behind everything, and doors.

use overburden::base::{LANDING, Machine, Station};
use overburden::blocks::{Form, PIECES};
use overburden::door::OPEN;
use overburden::game::{Act, KIT, Mine, Noise};
use oxel_core::{InputFrame, InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Aim, Kind, TilePos, Way};

type Runner = SimRunner<Mine>;

/// A new game with the robot on flat dirt beside its pod, and that ground's first tile
/// to the robot's right. There is nothing but sky behind it.
fn start() -> (Runner, TilePos) {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING));
    let game = &mut runner.game;
    let pod = game.base.stations[0].at;
    let dirt = game.tiles.find("dirt").unwrap();
    for (x, y) in (-4..40).flat_map(|x| (-12..12).map(move |y| (x, y))) {
        let kind = if y < 7 { Kind::AIR } else { dirt };
        game.grid.set_front(pod.offset(x, y), kind);
        game.grid.set_back(pod.offset(x, y), kind);
    }
    game.body.pos.x = f64::from(pod.x) + 12.5;
    play(&mut runner, 60);
    (runner, pod.offset(14, 7))
}

fn play(runner: &mut Runner, ticks: u64) {
    let script = format!("(seed: 0, ticks: {ticks}, segments: [])");
    let script = InputScript::<Act>::parse(&script).unwrap();
    for frame in script.compile().unwrap() {
        runner.step(&frame).unwrap();
    }
}

fn item(runner: &Runner, name: &str) -> ItemId {
    runner.game.items.find(name).unwrap()
}

/// Puts blocks in the hold and in hand.
fn wield(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
    game.base.block = Some(stack.item);
    game.held = KIT.iter().position(|(name, _)| *name == "Block").unwrap();
}

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
}

fn name(runner: &Runner, kind: Kind) -> String {
    runner.game.tiles.get(kind).name.clone()
}

fn front(runner: &Runner, at: TilePos) -> String {
    name(runner, runner.game.grid.get(at).unwrap().front)
}

fn back(runner: &Runner, at: TilePos) -> String {
    name(runner, runner.game.grid.get(at).unwrap().back)
}

/// Presses a key for a tick.
fn press(runner: &mut Runner, act: Act) {
    let bit = 1 << act as u64;
    let frame = InputFrame::new(bit, bit, [0, 0]);
    runner.step(&frame).unwrap();
    runner.step(&InputFrame::default()).unwrap();
}

/// Holds a button down while the pointer goes over these tiles, with these keys held.
fn drag(runner: &mut Runner, act: Act, over: &[TilePos], keys: &[Act]) {
    let bit = 1 << act as u64;
    let keys = keys.iter().fold(0, |all, &act| all | 1 << act as u64);
    for (tick, at) in over.iter().enumerate() {
        runner.game.aim = Aim::from_offset(at.center() - runner.game.body.pos);
        let pressed = if tick == 0 { bit } else { 0 };
        let frame = InputFrame::new(bit | keys, pressed, [0, 0]);
        runner.step(&frame).unwrap();
    }
    runner.step(&InputFrame::default()).unwrap();
}

#[test]
fn harder_blocks_take_the_place_of_softer_ones() {
    let (mut runner, at) = start();
    let coal = runner.game.tiles.find("coal").unwrap();
    runner.game.grid.set_front(at.offset(2, 0), coal);
    wield(&mut runner, "stone", 20);
    let row: Vec<TilePos> = (0..5).map(|x| at.offset(x, 0)).collect();
    drag(&mut runner, Act::Dig, &row, &[]);
    let now: Vec<String> = row.iter().map(|&at| front(&runner, at)).collect();
    assert_eq!(now, ["stone", "stone", "coal", "stone", "stone"]);
    assert_eq!((count(&runner, "stone"), count(&runner, "dirt")), (16, 4));
    // Not again, and not the other way round.
    drag(&mut runner, Act::Dig, &row, &[]);
    assert_eq!(count(&runner, "stone"), 16);
    wield(&mut runner, "dirt", 1);
    drag(&mut runner, Act::Dig, &row, &[]);
    assert_eq!((count(&runner, "stone"), count(&runner, "dirt")), (16, 5));
    // Bricks go over what they are made of.
    wield(&mut runner, "stone_brick", 1);
    drag(&mut runner, Act::Dig, &row[..2], &[]);
    assert_eq!(front(&runner, row[0]), "stone_brick");
    assert_eq!(front(&runner, row[1]), "stone", "there was only one");
}

#[test]
fn a_stroke_stays_with_what_it_began_on() {
    let (mut runner, at) = start();
    wield(&mut runner, "stone", 20);
    let (up, down) = (at.offset(0, -1), at);
    let over = [up, down, down.offset(1, 0), up.offset(1, 0)];
    drag(&mut runner, Act::Dig, &over, &[]);
    assert_eq!(front(&runner, up), "stone");
    assert_eq!(front(&runner, up.offset(1, 0)), "stone");
    assert_eq!(front(&runner, down), "dirt", "it began in the open");
    let over = [
        down.offset(3, 0),
        up.offset(3, 0),
        up.offset(4, 0),
        down.offset(4, 0),
    ];
    drag(&mut runner, Act::Dig, &over, &[]);
    assert_eq!(front(&runner, down.offset(3, 0)), "stone");
    assert_eq!(front(&runner, down.offset(4, 0)), "stone");
    assert_eq!(
        front(&runner, up.offset(3, 0)),
        "air",
        "it began on the ground"
    );
}

#[test]
fn the_ground_below_a_machine_can_be_replaced_and_nodes_cannot() {
    let (mut runner, at) = start();
    let game = &mut runner.game;
    let furnace = Station::new(
        Machine::Furnace,
        at.offset(0, -3),
        &game.items,
        &game.recipes,
    );
    game.base.stations.push(furnace);
    game.nodes[0].at = at.offset(4, 0);
    let node = game.nodes[0];
    let kind = game.tiles.find("dirt_node").unwrap();
    for (x, y) in (0..8).flat_map(|x| (0..8).map(move |y| (x, y))) {
        let pos = at.offset(4 + x, y);
        if node.covers(pos) {
            game.grid.set_front(pos, kind);
        }
    }
    wield(&mut runner, "deepstone", 20);
    let row: Vec<TilePos> = (0..5).map(|x| at.offset(x, 0)).collect();
    drag(&mut runner, Act::Dig, &row, &[]);
    let now: Vec<String> = row.iter().map(|&at| front(&runner, at)).collect();
    let deep = "deepstone";
    assert_eq!(now, [deep, deep, deep, deep, "dirt_node"]);
    assert_eq!(runner.game.base.stations.len(), 2);
}

#[test]
fn bricks_make_walls_and_pillars_that_the_wrench_takes_off() {
    let (mut runner, at) = start();
    wield(&mut runner, "stone_brick", 3);
    assert_eq!(runner.game.form(), Form::Block);
    press(&mut runner, Act::Other);
    assert_eq!(runner.game.form(), Form::Wall);
    // One tile after the other from the ground up. One in the sky holds on to nothing.
    let up = |x: i32| (1..4).map(move |y| at.offset(x, -y)).collect::<Vec<_>>();
    drag(&mut runner, Act::Dig, &[at.offset(1, -7)], &[]);
    assert_eq!(back(&runner, at.offset(1, -7)), "air");
    drag(&mut runner, Act::Dig, &up(0), &[]);
    drag(&mut runner, Act::Dig, &up(1), &[]);
    for pos in up(0).into_iter().chain(up(1)) {
        assert_eq!(
            (back(&runner, pos), front(&runner, pos)),
            ("stone_brick".into(), "air".into())
        );
    }
    let brick = item(&runner, "stone_brick");
    assert_eq!(
        count(&runner, "stone_brick"),
        1,
        "a brick is {PIECES} pieces"
    );
    assert_eq!(runner.game.pieces(brick), 6);
    // A pillar goes over the wall, straight up, and the pieces of that come back.
    press(&mut runner, Act::Other);
    assert_eq!(runner.game.form(), Form::Beam);
    let crooked = [at.offset(0, -1), at.offset(0, -2), at.offset(1, -3)];
    drag(&mut runner, Act::Dig, &crooked, &[]);
    for pos in up(0) {
        assert_eq!(back(&runner, pos), "stone_beam");
    }
    assert_eq!(back(&runner, at.offset(1, -3)), "stone_brick");
    assert_eq!(runner.game.pieces(brick), 6);
    // Walls go past it.
    press(&mut runner, Act::Other);
    press(&mut runner, Act::Other);
    drag(&mut runner, Act::Dig, &up(0), &[]);
    assert_eq!(back(&runner, at.offset(0, -1)), "stone_beam");
    // They survive a save, with what is left of the last brick.
    let loaded = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(loaded.game.base, runner.game.base);
    assert_eq!(loaded.game.grid, runner.game.grid);
    assert_eq!(loaded.game.pieces(brick), 6);
    // The other button takes walls off again, and the wrench all pillars at once.
    drag(
        &mut runner,
        Act::Torch,
        &[at.offset(0, -2), at.offset(1, -2)],
        &[],
    );
    assert_eq!(back(&runner, at.offset(1, -2)), "air");
    assert_eq!(back(&runner, at.offset(0, -2)), "stone_beam");
    assert_eq!(
        front(&runner, at.offset(0, -2)),
        "air",
        "and hangs up no torch"
    );
    runner.game.held = KIT.iter().position(|(name, _)| *name == "Wrench").unwrap();
    drag(&mut runner, Act::Dig, &[at.offset(0, -1)], &[Act::Whole]);
    for pos in up(0) {
        assert_eq!(back(&runner, pos), "air");
    }
    assert_eq!(back(&runner, at.offset(1, -1)), "stone_brick");
    drag(
        &mut runner,
        Act::Dig,
        &[at.offset(1, -1), at.offset(1, -3)],
        &[],
    );
    assert_eq!(count(&runner, "stone_brick"), 3);
    assert!(runner.game.base.spare.is_empty());
}

#[test]
fn a_roof_rests_on_pillars_and_beams() {
    let (mut runner, at) = start();
    wield(&mut runner, "stone_brick", 20);
    runner.game.base.form = Form::Beam;
    let post = |x: i32| [at.offset(x, -1), at.offset(x, -4)];
    drag(&mut runner, Act::Dig, &post(0), &[]);
    drag(&mut runner, Act::Dig, &post(6), &[]);
    // Not beside a pillar, and not in the air above it.
    runner.game.base.form = Form::Block;
    drag(&mut runner, Act::Dig, &[at.offset(1, -3)], &[]);
    drag(&mut runner, Act::Dig, &[at.offset(0, -6)], &[]);
    assert_eq!(front(&runner, at.offset(1, -3)), "air");
    assert_eq!(front(&runner, at.offset(0, -6)), "air");
    // On top of it, and from there all the way to the other one.
    let roof: Vec<TilePos> = (0..7).map(|x| at.offset(x, -5)).collect();
    drag(&mut runner, Act::Dig, &roof, &[]);
    for &pos in &roof {
        assert_eq!(front(&runner, pos), "stone_brick");
    }
    // A beam carries blocks anywhere along it.
    runner.game.base.form = Form::Beam;
    drag(
        &mut runner,
        Act::Dig,
        &[at.offset(0, -3), at.offset(6, -3)],
        &[],
    );
    runner.game.base.form = Form::Block;
    drag(&mut runner, Act::Dig, &[at.offset(3, -4)], &[]);
    assert_eq!(front(&runner, at.offset(3, -4)), "stone_brick");
    // Walls carry none, and torches still need something behind or beside them.
    runner.game.base.form = Form::Wall;
    drag(&mut runner, Act::Dig, &[at.offset(9, -1)], &[]);
    runner.game.base.form = Form::Block;
    drag(&mut runner, Act::Dig, &[at.offset(9, -2)], &[]);
    assert_eq!(front(&runner, at.offset(9, -2)), "air");
    drag(&mut runner, Act::Torch, &[at.offset(2, -4)], &[]);
    assert_eq!(front(&runner, at.offset(2, -4)), "torch", "below the roof");
}

#[test]
fn walls_bring_the_ground_behind_them_back() {
    let (mut runner, _) = start();
    // The ground as it was made, a little below the grass.
    let pod = runner.game.base.stations[0].at;
    let hole = pod.offset(9, 14);
    let made = runner.game.grid.made(hole).unwrap().back;
    for y in -8..1 {
        runner.game.grid.set_front(hole.offset(0, y), Kind::AIR);
    }
    runner.game.grid.set_back(hole, made);
    assert_ne!(made, Kind::AIR);
    wield(&mut runner, "gold_brick", 1);
    runner.game.base.form = Form::Wall;
    drag(&mut runner, Act::Dig, &[hole], &[]);
    assert_eq!(back(&runner, hole), "gold_brick");
    drag(&mut runner, Act::Torch, &[hole], &[]);
    assert_eq!(runner.game.grid.get(hole).unwrap().back, made);
    assert_eq!(count(&runner, "gold_brick"), 1);
}

#[test]
fn only_bricks_make_walls() {
    let (mut runner, at) = start();
    wield(&mut runner, "stone", 5);
    runner.game.base.form = Form::Wall;
    assert_eq!(runner.game.form(), Form::Block);
    drag(&mut runner, Act::Dig, &[at.offset(0, -1)], &[]);
    assert_eq!(front(&runner, at.offset(0, -1)), "stone");
    let items = &runner.game.items;
    let bricks = items.iter().filter(|(_, item)| item.kind.beam.is_some());
    // One of everything that can be dug up.
    let ground = items.iter().filter(|(_, item)| item.kind.tile.is_some());
    assert_eq!(bricks.count(), ground.count());
}

#[test]
fn a_door_opens_for_the_robot_and_closes_behind_it() {
    let (mut runner, at) = start();
    let game = &mut runner.game;
    let door = Station::new(Machine::Door, at.offset(6, -3), &game.items, &game.recipes);
    let beside = door.middle();
    game.base.stations.push(door);
    let open = |runner: &Runner| runner.game.base.stations[1].open();
    play(&mut runner, 30);
    assert_eq!(open(&runner), 0.0);
    runner.game.body.pos.x = beside.x - 1.0;
    runner.step(&InputFrame::default()).unwrap();
    let heard = runner
        .game
        .events
        .iter()
        .any(|event| event.noise == Noise::Open);
    assert!(heard);
    play(&mut runner, u64::from(OPEN));
    assert_eq!(open(&runner), 1.0);
    assert_eq!(runner.game.nearby(), None, "it has no window");
    // It is never in the way.
    let right = 1 << Act::Right as u64;
    for _ in 0..60 {
        runner.step(&InputFrame::new(right, 0, [0, 0])).unwrap();
    }
    assert!(runner.game.body.pos.x > beside.x + 3.0);
    play(&mut runner, u64::from(OPEN) + 1);
    assert_eq!(open(&runner), 0.0);
    assert!(runner.game.body.pos.distance(beside + DVec2::X) > 2.0);
    assert!(
        Way::ALL
            .iter()
            .all(|way| !runner.game.base.belts.has(way.after(at)))
    );
}
