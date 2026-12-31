//! Conveyors and loaders of steel, and how they take the place of the first ones.

use overburden::base::{Desk, LANDING, Machine, Order, Page, Station};
use overburden::belts::SWING;
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::wrench::Part;
use oxel_core::{InputFrame, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::{Aim, Kind, TilePos, Way};

type Runner = SimRunner<Mine>;

const STEEL: Held = Held::Belt(1);
const FAST: Held = Held::Machine(Machine::SteelLoader);

/// A new game with open air around the pod and the robot beside it.
fn start() -> Runner {
    let mut runner = Runner::new(7).unwrap();
    wait(&mut runner, u64::from(LANDING));
    let game = &mut runner.game;
    let pod = game.base.stations[0].at;
    for (x, y) in (-24..30).flat_map(|x| (-12..7).map(move |y| (x, y))) {
        game.grid.set_front(pod.offset(x, y), Kind::AIR);
    }
    game.body.pos.x = f64::from(pod.x) + 12.5;
    wait(&mut runner, 60);
    runner
}

fn wait(runner: &mut Runner, ticks: u64) {
    for _ in 0..ticks {
        runner.step(&InputFrame::default()).unwrap();
    }
}

fn item(runner: &Runner, name: &str) -> ItemId {
    runner.game.items.find(name).unwrap()
}

/// How many of these the robot has.
fn count(runner: &Runner, names: [&str; 2]) -> [u64; 2] {
    names.map(|name| runner.game.hold.count(item(runner, name)))
}

fn belts(runner: &Runner) -> [u64; 2] {
    count(runner, ["belt", "steel_belt"])
}

/// Takes so many of something in hand.
fn hold(runner: &mut Runner, held: Held, many: u64) {
    let index = KIT.iter().position(|kit| kit.1 == held).unwrap();
    let game = &mut runner.game;
    if let Some(item) = game.item_of(index).filter(|_| many > 0) {
        game.hold.put(&game.items, Stack::new(item, many)).unwrap();
    }
    game.held = index;
}

/// Plays a tick with these held down, of which some are `new`.
fn press(runner: &mut Runner, held: &[Act], new: &[Act]) -> Vec<Noise> {
    let bits = |acts: &[Act]| acts.iter().fold(0, |bits, &act| bits | 1 << act as u64);
    let frame = InputFrame::new(bits(held), bits(new), [0, 0]);
    runner.step(&frame).unwrap();
    runner.game.events.iter().map(|event| event.noise).collect()
}

fn point(runner: &mut Runner, at: TilePos) {
    let way = (at.center() - runner.game.body.pos) * 16.0;
    runner.game.aim = Aim {
        x: way.x.round() as i32,
        y: way.y.round() as i32,
    };
}

/// Presses the button over the first tile and lets go over the last.
fn drag(runner: &mut Runner, over: &[TilePos]) -> Vec<Noise> {
    let mut noises = Vec::new();
    for (tick, &at) in over.iter().enumerate() {
        point(runner, at);
        let new: &[Act] = if tick == 0 { &[Act::Dig] } else { &[] };
        noises.extend(press(runner, &[Act::Dig], new));
    }
    press(runner, &[], &[]);
    noises
}

/// Points at a tile with the key for whole lines down. Returns how many are marked.
fn mark(runner: &mut Runner, at: TilePos) -> usize {
    point(runner, at);
    press(runner, &[Act::Whole], &[]);
    runner.game.marks.len()
}

/// Clicks on it, too.
fn whole(runner: &mut Runner, at: TilePos) -> Vec<Noise> {
    point(runner, at);
    let noises = press(runner, &[Act::Whole, Act::Dig], &[Act::Dig]);
    press(runner, &[], &[]);
    noises
}

/// Lays belts of the first grade one after the other.
fn lay(runner: &mut Runner, from: TilePos, way: Way, long: i32) {
    for i in 0..long {
        runner.game.base.belts.lay(along(from, way, i), way);
    }
}

fn along(from: TilePos, way: Way, far: i32) -> TilePos {
    let (dx, dy) = way.step();
    from.offset(dx * far, dy * far)
}

/// The grades of so many belts in a row, with none for those that aren't there.
fn grades(runner: &Runner, from: TilePos, way: Way, long: i32) -> Vec<Option<u8>> {
    let grade = |pos| {
        let mut lanes = runner.game.base.belts.lanes(pos);
        let lane = lanes.find(|lane| lane.way.upright() == way.upright());
        lane.map(|lane| lane.grade)
    };
    (0..long).map(|i| grade(along(from, way, i))).collect()
}

fn put(runner: &mut Runner, machine: Machine, at: TilePos, way: Way) -> usize {
    let game = &mut runner.game;
    let mut station = Station::new(machine, at, &game.items, &game.recipes);
    station.way = way;
    game.base.stations.push(station);
    game.base.stations.len() - 1
}

/// A tile in the open, to the right of the pod and over the robot.
fn sky(runner: &Runner) -> TilePos {
    runner.game.base.stations[0].at.offset(9, -3)
}

#[test]
fn steel_is_twice_as_fast() {
    let mut runner = start();
    let from = sky(&runner);
    let stone = item(&runner, "stone");
    for (row, grade) in [(0, 0), (2, 1)] {
        let from = from.offset(0, row);
        lay(&mut runner, from, Way::Right, 9);
        for x in 0..9 {
            let belts = &mut runner.game.base.belts;
            belts.set_grade(from.offset(x, 0), false, grade);
        }
        assert!(runner.game.base.belts.put(from, stone));
    }
    let there = |runner: &Runner, x: i32, row: i32| {
        let mut lanes = runner.game.base.belts.lanes(from.offset(x, row));
        lanes.any(|lane| lane.ride.is_some())
    };
    while !there(&runner, 4, 0) {
        wait(&mut runner, 1);
    }
    let far = (0..9).find(|&x| there(&runner, x, 2));
    assert!(matches!(far, Some(7 | 8)), "{far:?}");

    // Out of storage and back, a full arm at a time.
    let mut moved = Vec::new();
    for machine in [Machine::Loader, Machine::SteelLoader] {
        let mut runner = start();
        let pod = runner.game.base.stations[0].at;
        let game = &mut runner.game;
        let rock = Stack::new(stone, 1000);
        game.base.stations[0].store.put(&game.items, rock).unwrap();
        let at = pod.offset(6, 2);
        let loader = put(&mut runner, machine, at, Way::Right);
        runner.game.body.pos = at.center();
        runner.game.base.desk = Some(Desk {
            station: loader,
            page: Page::default(),
            plan: 0,
        });
        let pick = InputFrame::default().with_command(Some(Order::Name(stone).into()));
        runner.step(&pick).unwrap();
        runner.game.base.desk = None;
        lay(&mut runner, at.offset(1, 0), Way::Right, 12);
        for x in 1..=12 {
            let belts = &mut runner.game.base.belts;
            belts.set_grade(at.offset(x, 0), false, 1);
        }
        wait(&mut runner, u64::from(SWING) * 10);
        let left = runner.game.base.stations[0].store.count(stone);
        moved.push(1000 - left);
    }
    assert_eq!(moved, [5, 10]);
}

#[test]
fn a_drag_puts_steel_in_the_place_of_a_line() {
    let mut runner = start();
    let from = sky(&runner);
    // Around a corner, with a splitter and something on its way.
    lay(&mut runner, from, Way::Right, 5);
    let down = from.offset(5, 0);
    lay(&mut runner, down, Way::Down, 4);
    runner.game.base.belts.split(from.offset(2, 0));
    let coal = item(&runner, "coal");
    runner.game.base.belts.put(down.offset(0, 3), coal);
    let ways = |runner: &Runner| {
        let belts = runner.game.base.belts.iter();
        belts
            .map(|(pos, lane)| (pos, lane.way, lane.splits, lane.ride.is_some()))
            .collect::<Vec<_>>()
    };
    let before = ways(&runner);
    hold(&mut runner, STEEL, 9);
    runner.game.base.way = Way::Up;
    // Against the way that it runs, and past its corner.
    let over: Vec<TilePos> = (0..4)
        .rev()
        .map(|y| down.offset(0, y))
        .chain((0..5).rev().map(|x| from.offset(x, 0)))
        .collect();
    let noises = drag(&mut runner, &over);
    assert!(!noises.contains(&Noise::Refuse));
    assert_eq!(ways(&runner), before, "nothing else changes");
    let splitter = [Some(1), Some(1), Some(0), Some(1), Some(1)];
    assert_eq!(grades(&runner, from, Way::Right, 5), splitter);
    assert_eq!(grades(&runner, down, Way::Down, 4), [Some(1); 4]);
    assert_eq!(belts(&runner), [8, 1], "and the old ones come back");

    // It never gets worse, and going over it again takes none.
    drag(&mut runner, &over);
    assert_eq!(belts(&runner), [8, 1]);
    hold(&mut runner, Held::Belt(0), 0);
    drag(&mut runner, &over[..3]);
    assert_eq!(grades(&runner, down, Way::Down, 4), [Some(1); 4]);
}

#[test]
fn a_drag_ends_with_the_last_one() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 5);
    hold(&mut runner, STEEL, 3);
    let over: Vec<TilePos> = (0..5).map(|x| from.offset(x, 0)).collect();
    drag(&mut runner, &over);
    let want = [Some(1), Some(1), Some(1), Some(0), Some(0)];
    assert_eq!(grades(&runner, from, Way::Right, 5), want);
    assert_eq!(belts(&runner), [3, 0]);
}

#[test]
fn with_the_key_a_whole_line_gets_better_at_once() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 6);
    lay(&mut runner, from.offset(6, 0), Way::Down, 3);
    // Another one that has nothing to do with it.
    lay(&mut runner, from.offset(0, 2), Way::Right, 4);
    runner
        .game
        .base
        .belts
        .set_grade(from.offset(1, 0), false, 1);
    hold(&mut runner, STEEL, 5);

    assert_eq!(mark(&mut runner, from.offset(3, 0)), 8);
    // One of steel tells as well what the rest of its line takes.
    assert_eq!(mark(&mut runner, from.offset(1, 0)), 8);
    let noises = whole(&mut runner, from.offset(3, 0));
    assert!(noises.contains(&Noise::Refuse), "there aren't enough");
    assert_eq!(belts(&runner), [0, 5]);

    hold(&mut runner, STEEL, 5);
    let noises = whole(&mut runner, from.offset(3, 0));
    assert!(noises.contains(&Noise::Build));
    assert_eq!(belts(&runner), [8, 2]);
    assert_eq!(grades(&runner, from, Way::Right, 6), [Some(1); 6]);
    let down = from.offset(6, 0);
    assert_eq!(grades(&runner, down, Way::Down, 3), [Some(1); 3]);
    let other = from.offset(0, 2);
    assert_eq!(grades(&runner, other, Way::Right, 4), [Some(0); 4]);
    assert_eq!(mark(&mut runner, from.offset(3, 0)), 0);

    // Without the key it is only one, and one of steel is as good as it gets.
    point(&mut runner, other);
    press(&mut runner, &[], &[]);
    let part = Part::Belt {
        pos: other,
        upright: false,
    };
    assert_eq!(runner.game.marks, [part]);
    point(&mut runner, from);
    press(&mut runner, &[], &[]);
    assert_eq!(runner.game.marks, []);
}

#[test]
fn from_the_end_of_a_line_it_goes_on() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 3);
    hold(&mut runner, STEEL, 9);
    // From before the end it stops there.
    let over: Vec<TilePos> = (1..5).map(|x| from.offset(x, 0)).collect();
    drag(&mut runner, &over);
    let want = [Some(0), Some(1), Some(1), None, None];
    assert_eq!(grades(&runner, from, Way::Right, 5), want);
    assert_eq!(belts(&runner), [2, 7]);

    let from = from.offset(0, 2);
    lay(&mut runner, from, Way::Right, 3);
    let over: Vec<TilePos> = (2..5).map(|x| from.offset(x, 0)).collect();
    drag(&mut runner, &over);
    let want = [Some(0), Some(0), Some(1), Some(1), Some(1)];
    assert_eq!(grades(&runner, from, Way::Right, 5), want);
    assert_eq!(belts(&runner), [3, 4]);
}

#[test]
fn a_new_line_makes_what_it_goes_along_better_and_can_go_back() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from.offset(2, 0), Way::Right, 3);
    hold(&mut runner, STEEL, 9);
    runner.game.base.way = Way::Right;
    let over: Vec<TilePos> = (0..5).map(|x| from.offset(x, 0)).collect();
    drag(&mut runner, &over);
    assert_eq!(grades(&runner, from, Way::Right, 5), [Some(1); 5]);
    assert_eq!(belts(&runner), [3, 4]);

    let from = from.offset(0, 2);
    lay(&mut runner, from.offset(2, 0), Way::Right, 3);
    let mut over: Vec<TilePos> = (0..5).map(|x| from.offset(x, 0)).collect();
    over.extend([from.offset(1, 0)]);
    drag(&mut runner, &over);
    let want = [Some(1), Some(1), Some(0), Some(0), Some(0)];
    assert_eq!(grades(&runner, from, Way::Right, 5), want);
    assert_eq!(belts(&runner), [3, 2]);
}

#[test]
fn where_lines_cross_only_the_one_that_is_meant_gets_better() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 5);
    let top = from.offset(2, -2);
    lay(&mut runner, top, Way::Down, 5);
    hold(&mut runner, STEEL, 20);
    let over: Vec<TilePos> = (0..5).map(|x| from.offset(x, 0)).collect();
    drag(&mut runner, &over);
    assert_eq!(grades(&runner, from, Way::Right, 5), [Some(1); 5]);
    assert_eq!(grades(&runner, top, Way::Down, 5), [Some(0); 5]);

    // A new line of steel across the old one is its own. Going back leaves the other.
    let across = from.offset(4, -2);
    lay(&mut runner, across.offset(2, 0), Way::Down, 5);
    let from = from.offset(4, 2);
    runner.game.base.way = Way::Right;
    let mut over: Vec<TilePos> = (0..5).map(|x| from.offset(x, -1)).collect();
    drag(&mut runner, &over);
    let cross = from.offset(2, -1);
    assert_eq!(grades(&runner, cross, Way::Right, 1), [Some(1)]);
    assert_eq!(grades(&runner, cross, Way::Down, 1), [Some(0)]);
    over = (0..5).map(|x| from.offset(x, 0)).collect();
    over.extend([from]);
    let before = belts(&runner);
    drag(&mut runner, &over);
    let cross = from.offset(2, 0);
    assert_eq!(grades(&runner, cross, Way::Right, 1), [None]);
    assert_eq!(grades(&runner, cross, Way::Down, 1), [Some(0)]);
    assert_eq!(belts(&runner), [before[0], before[1] - 1]);
}

#[test]
fn what_comes_off_is_what_was_there() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 4);
    for x in [1, 3] {
        let belts = &mut runner.game.base.belts;
        belts.set_grade(from.offset(x, 0), false, 1);
    }
    // A splitter on one of steel gives that back.
    hold(&mut runner, Held::Splitter, 1);
    drag(&mut runner, &[from.offset(1, 0)]);
    assert_eq!(belts(&runner), [0, 1]);

    // The wrench takes the whole line, whatever it is made of.
    hold(&mut runner, Held::Wrench, 0);
    let over: Vec<TilePos> = (2..4).map(|x| from.offset(x, 0)).collect();
    drag(&mut runner, &over);
    assert_eq!(belts(&runner), [1, 2]);
    drag(&mut runner, &[from]);
    assert_eq!(belts(&runner), [2, 2]);
}

#[test]
fn a_better_loader_goes_on_as_the_old_one_did() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 8);
    let coal = item(&runner, "coal");
    let first = put(&mut runner, Machine::Loader, from.offset(1, 1), Way::Down);
    for x in [3, 5] {
        put(&mut runner, Machine::Loader, from.offset(x, 1), Way::Down);
    }
    let away = put(&mut runner, Machine::Loader, from.offset(3, 3), Way::Down);
    let game = &mut runner.game;
    let arm = Stack::new(coal, 1);
    game.base.stations[first]
        .store
        .put(&game.items, arm)
        .unwrap();
    let loaders = |runner: &Runner| count(runner, ["loader", "steel_loader"]);

    hold(&mut runner, FAST, 2);
    point(&mut runner, from.offset(1, 1));
    press(&mut runner, &[], &[]);
    assert_eq!(runner.game.marks, [Part::Station(first)]);
    let noises = press(&mut runner, &[Act::Dig], &[Act::Dig]);
    press(&mut runner, &[], &[]);
    assert!(noises.contains(&Noise::Build) && !noises.contains(&Noise::Refuse));
    let station = &runner.game.base.stations[first];
    assert_eq!(station.machine, Machine::SteelLoader);
    assert_eq!((station.way, station.grips()), (Way::Down, Some(coal)));
    assert_eq!(loaders(&runner), [1, 1]);

    // The two others on that conveyor.
    assert_eq!(mark(&mut runner, from.offset(3, 1)), 2);
    let noises = whole(&mut runner, from.offset(3, 1));
    assert!(noises.contains(&Noise::Refuse));
    hold(&mut runner, FAST, 1);
    whole(&mut runner, from.offset(3, 1));
    assert_eq!(loaders(&runner), [3, 0]);
    assert_eq!(runner.game.base.stations[away].machine, Machine::Loader);

    // Copying one takes one like it in hand, and it goes on any.
    hold(&mut runner, FAST, 1);
    hold(&mut runner, Held::Nothing, 0);
    point(&mut runner, from.offset(1, 1));
    press(&mut runner, &[Act::Copy], &[Act::Copy]);
    assert_eq!(KIT[runner.game.held].1, FAST);
    point(&mut runner, from.offset(3, 3));
    press(&mut runner, &[Act::Copy], &[Act::Copy]);
    assert_eq!(KIT[runner.game.held].1, Held::Machine(Machine::Loader));

    let bytes = runner.save().unwrap();
    let back = Runner::load(&bytes).unwrap();
    assert_eq!(back.game.base.stations, runner.game.base.stations);
    let grade = |runner: &Runner| grades(runner, from, Way::Right, 8);
    assert_eq!(grade(&back), grade(&runner));
}
