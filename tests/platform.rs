//! Platforms: laying them, walking on them and what goes through them, without a
//! window.

use overburden::base::{Desk, LANDING, Machine, Page, Station};
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::items::Product;
use overburden::wrench::Part;
use oxel_core::{InputFrame, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Aim, Body, Kind, TilePos, Way};

type Runner = SimRunner<Mine>;

/// A new game with open air around the pod, the robot on the ground beside it and
/// so many platforms in its hold and hand.
fn start(platforms: u64) -> Runner {
    let mut runner = Runner::new(7).unwrap();
    run(&mut runner, u64::from(LANDING), &[]);
    let game = &mut runner.game;
    let pod = game.base.stations[0].at;
    for (x, y) in (-24..30).flat_map(|x| (-14..7).map(move |y| (x, y))) {
        game.grid.set_front(pod.offset(x, y), Kind::AIR);
    }
    game.body.pos.x = f64::from(pod.x) + 12.5;
    run(&mut runner, 60, &[]);
    if platforms > 0 {
        give(&mut runner, "stone_platform", platforms);
        hold(&mut runner, Held::Platform);
    }
    runner
}

/// Plays so many ticks with these held down.
fn run(runner: &mut Runner, ticks: u64, held: &[Act]) {
    for _ in 0..ticks {
        press(runner, held, &[]);
    }
}

/// Plays a tick with these held down, of which some are `new`.
fn press(runner: &mut Runner, held: &[Act], new: &[Act]) -> Vec<Noise> {
    let bits = |acts: &[Act]| acts.iter().fold(0, |bits, &act| bits | 1 << act as u64);
    let frame = InputFrame::new(bits(held), bits(new), [0, 0]);
    runner.step(&frame).unwrap();
    runner.game.events.iter().map(|event| event.noise).collect()
}

fn item(runner: &Runner, name: &str) -> ItemId {
    runner.game.items.find(name).unwrap()
}

fn give(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
}

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
}

fn hold(runner: &mut Runner, held: Held) {
    runner.game.held = KIT.iter().position(|kit| kit.1 == held).unwrap();
}

fn point(runner: &mut Runner, at: TilePos) {
    let way = (at.center() - runner.game.body.pos) * 16.0;
    runner.game.aim = Aim {
        x: way.x.round() as i32,
        y: way.y.round() as i32,
    };
}

/// Presses a button over the first tile and lets go over the last.
fn drag(runner: &mut Runner, act: Act, over: &[TilePos]) -> Vec<Noise> {
    let mut noises = Vec::new();
    for (tick, &at) in over.iter().enumerate() {
        point(runner, at);
        let new: &[Act] = if tick == 0 { &[act] } else { &[] };
        noises.extend(press(runner, &[act], new));
    }
    press(runner, &[], &[]);
    noises
}

/// The tile that the robot's feet are in.
fn feet(runner: &Runner) -> TilePos {
    TilePos::at(runner.game.body.feet() - DVec2::new(0.0, 0.01))
}

/// The top of what the robot stands on.
fn floor(runner: &Runner) -> i32 {
    assert!(runner.game.body.grounded);
    runner.game.body.feet().y.round() as i32
}

/// Lays platforms from here to the right, without any from the hold.
fn lay(runner: &mut Runner, from: TilePos, long: i32) {
    let kind = runner.game.tiles.find("stone_platform").unwrap();
    for x in 0..long {
        assert!(runner.game.grid.set_front(from.offset(x, 0), kind));
    }
}

#[test]
fn they_are_made_of_stone_from_the_start() {
    let mut runner = start(0);
    let stone = item(&runner, "stone");
    let makes = Product::Item(item(&runner, "stone_platform"));
    let mut plans = runner.game.plans.iter();
    let plan = plans.position(|plan| plan.makes == makes).unwrap();
    assert_eq!(runner.game.plans[plan].takes, [(stone, 1)]);
    assert_eq!(runner.game.plans[plan].count, 2);
    assert!(!runner.game.can_build(plan));
    give(&mut runner, "stone", 1);
    assert!(runner.game.can_build(plan));
}

#[test]
fn a_drag_lays_a_level_floor() {
    let mut runner = start(12);
    let from = feet(&runner).offset(-3, -4);
    let rock = runner.game.tiles.find("stone").unwrap();
    runner.game.grid.set_front(from.offset(4, 0), rock);
    // The pointer strays up and down, and there is a rock in the way.
    let over = [from, from.offset(3, 2), from.offset(7, -1)];
    drag(&mut runner, Act::Dig, &over);
    for x in 0..8 {
        let there = runner.game.has_platform(from.offset(x, 0));
        assert_eq!(there, x != 4, "{x}");
    }
    assert_eq!(count(&runner, "stone_platform"), 5);
    // It can begin on the rock, and over those that are there it only goes on.
    let over = [from.offset(4, 0), from.offset(16, 0)];
    let noises = drag(&mut runner, Act::Dig, &over);
    assert_eq!(noises[0], Noise::Refuse);
    assert_eq!(noises.last(), Some(&Noise::Refuse), "there are none left");
    assert!(runner.game.has_platform(from.offset(12, 0)));
    assert!(!runner.game.has_platform(from.offset(13, 0)));
    assert!(matches!(KIT[runner.game.held].1, Held::Tool));

    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert!(again.game.has_platform(from) && !again.game.has_platform(from.offset(4, 0)));
}

#[test]
fn the_robot_jumps_up_through_them_and_drops_down() {
    let mut runner = start(0);
    let ground = floor(&runner);
    let first = feet(&runner).offset(-4, -2);
    let second = first.offset(0, -3);
    lay(&mut runner, first, 9);
    lay(&mut runner, second, 9);
    let jump = |runner: &mut Runner| {
        press(runner, &[Act::Jump], &[Act::Jump]);
        run(runner, 11, &[Act::Jump]);
        run(runner, 90, &[]);
    };
    jump(&mut runner);
    assert_eq!(floor(&runner), first.y);
    jump(&mut runner);
    assert_eq!(floor(&runner), second.y);
    run(&mut runner, 20, &[Act::Right]);
    run(&mut runner, 20, &[]);
    assert_eq!(floor(&runner), second.y, "it walks on it");
    // A tap goes through one, and holding on through all.
    run(&mut runner, 5, &[Act::Down]);
    run(&mut runner, 60, &[]);
    assert_eq!(floor(&runner), first.y);
    run(&mut runner, 5, &[Act::Down]);
    run(&mut runner, 60, &[]);
    assert_eq!(floor(&runner), ground);
    runner.game.body.pos.y = f64::from(second.y) - runner.game.body.half.y - 0.5;
    runner.game.body.vel = DVec2::ZERO;
    run(&mut runner, 90, &[Act::Down]);
    assert_eq!(floor(&runner), ground);
}

#[test]
fn conveyors_ducts_loaders_and_hatches_go_through() {
    let mut runner = start(9);
    let from = feet(&runner).offset(-4, -5);
    lay(&mut runner, from, 5);
    for (name, held, count) in [
        ("belt", Held::Belt(0), 3),
        ("duct", Held::Duct, 3),
        ("loader", Held::Machine(Machine::Loader), 1),
        ("hatch", Held::Machine(Machine::Hatch), 1),
    ] {
        give(&mut runner, name, count);
        hold(&mut runner, held);
        runner.game.base.way = Way::Down;
        let x = match held {
            Held::Belt(0) => 0,
            Held::Duct => 1,
            Held::Machine(Machine::Loader) => 2,
            _ => 3,
        };
        let over = [from.offset(x, -1), from.offset(x, 1)];
        let over = if count == 1 {
            &[from.offset(x, 0)][..]
        } else {
            &over
        };
        drag(&mut runner, Act::Dig, over);
        assert_eq!(runner.game.hold.count(item(&runner, name)), 0, "{name}");
    }
    assert!(runner.game.base.belts.has(from) && runner.game.base.ducts.has(from.offset(1, 0)));
    assert_eq!(runner.game.base.stations.len(), 3);
    assert_eq!(runner.game.floor_of(from).len(), 5);

    // The other way round it is the same.
    let row = from.offset(0, 1);
    hold(&mut runner, Held::Platform);
    drag(&mut runner, Act::Dig, &[row, row.offset(4, 0)]);
    assert_eq!(runner.game.floor_of(row).len(), 5);
    let coal = item(&runner, "coal");
    let top = from.offset(0, -1);
    assert!(runner.game.base.belts.put(top, coal));
    run(&mut runner, 60, &[]);
    let rides = runner.game.base.belts.iter();
    let mut rides = rides.filter(|(_, lane)| lane.ride.is_some());
    assert_eq!(rides.next().unwrap().0, from.offset(0, 1));
}

#[test]
fn machines_stand_on_them() {
    let mut runner = start(0);
    let row = feet(&runner).offset(-6, -3);
    lay(&mut runner, row, 13);
    give(&mut runner, "furnace", 1);
    hold(&mut runner, Held::Machine(Machine::Furnace));
    point(&mut runner, row.offset(3, -1));
    assert_eq!(press(&mut runner, &[], &[Act::Dig]), [Noise::Build]);
    let at = runner.game.base.stations[1].at;
    assert_eq!(at.y + Machine::Furnace.size()[1], row.y);
    // What carries it stays, and the rest of the floor comes off.
    hold(&mut runner, Held::Wrench);
    let leg = TilePos { x: at.x, ..row };
    assert_eq!(drag(&mut runner, Act::Dig, &[leg]), [Noise::Refuse]);
    point(&mut runner, row);
    press(&mut runner, &[Act::Whole], &[]);
    assert_eq!(runner.game.marks.len(), 11);
    assert_eq!(runner.game.marks[0], Part::Platform(row));
    press(&mut runner, &[Act::Whole, Act::Dig], &[Act::Dig]);
    assert_eq!(count(&runner, "stone_platform"), 11);
    assert!(runner.game.has_platform(leg));
    press(&mut runner, &[], &[]);
    drag(&mut runner, Act::Dig, &[at]);
    drag(&mut runner, Act::Dig, &[leg]);
    assert!(!runner.game.has_platform(leg));
}

#[test]
fn only_the_wrench_and_the_other_button_take_them_up() {
    let mut runner = start(3);
    let row = feet(&runner).offset(-1, -2);
    lay(&mut runner, row, 4);
    for precise in [false, true] {
        runner.game.base.precise = precise;
        runner.game.tools = [true; 3];
        for tool in 0..3 {
            runner.game.held = tool;
            point(&mut runner, row);
            run(&mut runner, 30, &[Act::Dig]);
            assert_ne!(runner.game.target, Some(row));
        }
    }
    give(&mut runner, "charge", 1);
    hold(&mut runner, Held::Charge);
    drag(&mut runner, Act::Dig, &[row.offset(0, 1)]);
    run(&mut runner, 400, &[]);
    assert!(runner.game.charges.is_empty());
    assert_eq!(runner.game.floor_of(row).len(), 4);

    runner.game.body.vel = DVec2::ZERO;
    runner.game.body.pos = row.center() - DVec2::new(3.0, 0.0);
    hold(&mut runner, Held::Platform);
    drag(&mut runner, Act::Torch, &[row, row.offset(1, 0)]);
    assert_eq!(runner.game.floor_of(row.offset(2, 0)).len(), 2);
    assert_eq!(count(&runner, "stone_platform"), 5);
}

#[test]
fn an_elevator_carries_the_robot_through_them() {
    let mut runner = start(0);
    let pod = runner.game.base.stations[0].at;
    let ground = pod.offset(12, 7);
    let stone = runner.game.tiles.find("stone").unwrap();
    for (x, y) in (-6..8).flat_map(|x| (0..24).map(move |y| (x, y))) {
        let open = (1..3).contains(&x) && y < 20;
        let kind = if open { Kind::AIR } else { stone };
        runner.game.grid.set_front(ground.offset(x, y), kind);
    }
    let winch = Station::winch(ground.offset(0, -5), &runner.game.lengths);
    runner.game.base.stations.push(winch);
    for y in [0, 6, 12] {
        lay(&mut runner, ground.offset(1, y), 2);
    }
    let top = DVec2::new(f64::from(ground.x) + 2.0, f64::from(ground.y) - 0.01);
    runner.game.body = Body::standing(top, runner.game.body.half * 2.0);
    run(&mut runner, 10, &[]);
    assert_eq!(runner.game.base.riding, Some(1));
    let car = |runner: &Runner| runner.game.base.stations[1].lift.unwrap().y;
    run(&mut runner, 600, &[Act::Down]);
    assert_eq!(runner.game.base.riding, Some(1), "it isn't left on the way");
    let deep = car(&runner);
    assert!(deep >= 19.0, "{deep}");
    run(&mut runner, 600, &[Act::Up]);
    assert_eq!((runner.game.base.riding, car(&runner)), (Some(1), 0.0));
    // Out of the car it stands on the platform at the top, over the shaft.
    runner.game.base.stations.remove(1);
    run(&mut runner, 30, &[]);
    assert_eq!(floor(&runner), ground.y);
    let half = [Act::Down];
    run(&mut runner, 4, &half);
    run(&mut runner, 60, &[]);
    assert_eq!(floor(&runner), ground.y + 6);
}

#[test]
fn holding_the_button_builds_more_and_faster() {
    let mut runner = start(0);
    let pod = &runner.game.base.stations[0];
    let mut at = pod.middle();
    at.y = runner.game.body.pos.y;
    runner.game.body.pos = at;
    let plan = |runner: &Runner, name| {
        let makes = Product::Item(item(runner, name));
        let mut plans = runner.game.plans.iter();
        plans.position(|plan| plan.makes == makes).unwrap()
    };
    let desk = |runner: &mut Runner, name| {
        let plan = plan(runner, name);
        let page = Page::Build;
        runner.game.base.desk = Some(Desk {
            station: 0,
            page,
            plan,
        });
    };
    give(&mut runner, "stone", 60);
    desk(&mut runner, "stone_platform");
    // Held down from before the window was open it does nothing.
    run(&mut runner, 60, &[Act::Use]);
    assert_eq!(count(&runner, "stone_platform"), 0);
    // A tap builds two.
    assert_eq!(press(&mut runner, &[Act::Use], &[Act::Use]), [Noise::Build]);
    run(&mut runner, 10, &[Act::Use]);
    run(&mut runner, 60, &[]);
    assert_eq!(count(&runner, "stone_platform"), 2);
    press(&mut runner, &[Act::Use], &[Act::Use]);
    run(&mut runner, 60, &[Act::Use]);
    let slow = count(&runner, "stone_platform");
    assert!((14..=20).contains(&slow), "{slow}");
    // It ends with the stone, without a sound.
    run(&mut runner, 240, &[Act::Use]);
    assert_eq!(count(&runner, "stone_platform"), 120);
    assert_eq!(press(&mut runner, &[Act::Use], &[]), []);

    // What costs money takes a press each.
    runner.game.money = 5000;
    for name in ["copper_bar", "brick"] {
        let stack = Stack::new(item(&runner, name), 200);
        let game = &mut runner.game;
        game.base.stations[0].store.put(&game.items, stack).unwrap();
    }
    desk(&mut runner, "winch");
    press(&mut runner, &[Act::Use], &[Act::Use]);
    run(&mut runner, 120, &[Act::Use]);
    assert_eq!(count(&runner, "winch"), 1);
}
