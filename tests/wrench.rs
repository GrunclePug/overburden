//! The wrench, without a window.

use overburden::base::{BURN, LANDING, Machine, Order, Station};
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::setup::Sort;
use overburden::wrench::Part;
use oxel_core::{InputFrame, SimRunner};
use oxel_inventory::container::Stack;
use oxel_inventory::{Filter, ItemId};
use oxel_tiles::{Aim, Kind, TilePos, Way};

type Runner = SimRunner<Mine>;

/// A new game with open air around the pod, the robot beside it, and the wrench in
/// its hand.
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
    press(&mut runner, &[Act::Third], &[Act::Third]);
    assert_eq!(KIT[runner.game.held].1, Held::Wrench);
    press(&mut runner, &[], &[]);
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

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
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

/// Points at a tile with the key for whole lines down. Returns what that marks.
fn mark(runner: &mut Runner, at: TilePos) -> Vec<Part> {
    point(runner, at);
    press(runner, &[Act::Whole], &[]);
    runner.game.marks.clone()
}

/// Clicks on it, too.
fn take(runner: &mut Runner, at: TilePos) -> Vec<Noise> {
    point(runner, at);
    let noises = press(runner, &[Act::Whole, Act::Dig], &[Act::Dig]);
    press(runner, &[], &[]);
    noises
}

/// Lays belts one after the other.
fn lay(runner: &mut Runner, from: TilePos, way: Way, long: i32) {
    let (dx, dy) = way.step();
    for i in 0..long {
        let at = from.offset(dx * i, dy * i);
        runner.game.base.belts.lay(at, way);
    }
}

fn put(runner: &mut Runner, machine: Machine, at: TilePos, way: Way) {
    let game = &mut runner.game;
    let mut station = Station::new(machine, at, &game.items, &game.recipes);
    station.way = way;
    game.base.stations.push(station);
}

/// Where the machines of a kind are.
fn all(runner: &Runner, machine: Machine) -> Vec<TilePos> {
    let stations = runner.game.base.stations.iter();
    let all = stations.filter(|station| station.machine == machine);
    all.map(|station| station.at).collect()
}

/// A free tile up in the air, a little way from the robot.
fn sky(runner: &Runner) -> TilePos {
    TilePos::at(runner.game.body.pos).offset(0, -5)
}

#[test]
fn it_is_there_from_the_start_and_in_older_saves() {
    let runner = Runner::new(7).unwrap();
    assert_eq!(KIT[runner.game.bar()[2]].1, Held::Wrench);
    let mut runner = start();
    let text = runner.save().unwrap();
    let again = Runner::load(&text).unwrap();
    assert_eq!(KIT[again.game.held].1, Held::Wrench);
    runner.game.held = 0;
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(KIT[again.game.bar()[2]].1, Held::Wrench);
}

#[test]
fn a_click_takes_what_is_in_front() {
    let mut runner = start();
    let at = sky(&runner);
    let torch = runner.game.tiles.find("torch").unwrap();
    runner.game.grid.set_front(at, torch);
    runner.game.base.ducts.lay(at);
    lay(&mut runner, at.offset(-2, 0), Way::Right, 5);
    lay(&mut runner, at.offset(0, -2), Way::Down, 5);
    let coal = item(&runner, "coal");
    runner.game.base.belts.put_along(at, Way::Right, coal);
    let mut kits = Vec::new();
    loop {
        point(&mut runner, at);
        press(&mut runner, &[], &[]);
        let Some(&part) = runner.game.marks.first() else {
            break;
        };
        assert_eq!(runner.game.marks.len(), 1);
        kits.push(runner.game.kit_of(part));
        if let Part::Belt { upright, .. } = part {
            let first = kits.len() == 1;
            assert_eq!(upright, !first, "the level one is on top");
        }
        assert_eq!(drag(&mut runner, &[at]), [Noise::Place]);
    }
    assert_eq!(
        kits,
        [Held::Belt(0), Held::Belt(0), Held::Duct, Held::Torch]
    );
    assert_eq!((count(&runner, "belt"), count(&runner, "duct")), (2, 1));
    assert_eq!(runner.game.base.belts.len(), 8, "the rest stays");
    assert_eq!(runner.game.grid.get(at).unwrap().front, Kind::AIR);
    assert_eq!(drag(&mut runner, &[at]), [], "there is nothing left");
}

#[test]
fn a_stroke_takes_more_of_the_same_kind() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 8);
    lay(&mut runner, from.offset(4, -2), Way::Down, 5);
    for x in 0..8 {
        runner.game.base.ducts.lay(from.offset(x, 0));
    }
    let loader = from.offset(6, 1);
    put(&mut runner, Machine::Loader, loader, Way::Down);
    // Over a crossing, whose other conveyor stays, and down over the loader.
    let last = from.offset(6, 0);
    drag(&mut runner, &[from, last, from.offset(6, 3)]);
    let mut left: Vec<_> = runner.game.base.belts.iter().map(|lane| lane.0).collect();
    let upright = (-2..3).map(|y| from.offset(4, y));
    let mut stays: Vec<_> = upright.chain([from.offset(7, 0)]).collect();
    stays.sort();
    left.sort();
    assert_eq!(left, stays);
    assert_eq!(all(&runner, Machine::Loader), [loader]);
    assert_eq!(runner.game.base.ducts.len(), 8);
    assert_eq!(count(&runner, "belt"), 7);

    // One that begins beside things takes the first kind that it comes to.
    drag(&mut runner, &[loader.offset(1, 0), loader, from]);
    assert!(all(&runner, Machine::Loader).is_empty());
    assert_eq!(runner.game.base.belts.len(), 6);
}

#[test]
fn with_the_key_it_takes_the_whole_line_and_nothing_else() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 6);
    lay(&mut runner, from.offset(6, 0), Way::Down, 3);
    lay(&mut runner, from.offset(3, -2), Way::Down, 5);
    for x in [1, 5] {
        put(&mut runner, Machine::Loader, from.offset(x, -1), Way::Down);
    }
    let marks = mark(&mut runner, from.offset(1, 0));
    assert_eq!(marks.len(), 9, "around the corner");
    assert_eq!(
        marks[0],
        Part::Belt {
            pos: from.offset(1, 0),
            upright: false
        }
    );
    assert_eq!(runner.game.base.belts.len(), 14, "it only shows them");
    press(&mut runner, &[], &[]);
    assert_eq!(runner.game.marks.len(), 1);
    assert_eq!(take(&mut runner, from.offset(1, 0)), [Noise::Place]);
    let left: Vec<_> = runner.game.base.belts.iter().map(|lane| lane.0).collect();
    assert!(left.iter().all(|pos| pos.x == from.x + 3));
    assert_eq!((left.len(), count(&runner, "belt")), (5, 9));
    assert_eq!(all(&runner, Machine::Loader).len(), 2);

    // No tool does that, whatever is held down.
    runner.game.held = 0;
    assert!(mark(&mut runner, from.offset(3, 0)).is_empty());
    take(&mut runner, from.offset(3, 0));
    assert_eq!(runner.game.base.belts.len(), 5);
}

#[test]
fn loaders_go_with_those_on_the_same_conveyors() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 8);
    lay(&mut runner, from.offset(0, -4), Way::Right, 8);
    let along = [0, 3, 6].map(|x| from.offset(x, 1));
    for at in along {
        put(&mut runner, Machine::Loader, at, Way::Down);
    }
    // One beside those, for the other line.
    let other = from.offset(2, -5);
    put(&mut runner, Machine::Loader, other, Way::Up);
    let splitter = from.offset(4, 0);
    runner.game.base.belts.split(splitter);
    assert_eq!(mark(&mut runner, along[0]).len(), 2, "up to the splitter");
    assert_eq!(mark(&mut runner, other).len(), 1);
    take(&mut runner, along[1]);
    assert_eq!(all(&runner, Machine::Loader), [along[2], other]);
    assert_eq!(count(&runner, "loader"), 2);
    assert_eq!(runner.game.base.belts.len(), 16);

    // What a splitter was told goes with it.
    let mut sides = [(); 4].map(|()| Sort::default());
    sides[0].only = Filter::items([item(&runner, "coal")]);
    assert!(runner.game.set_sides(splitter, sides));
    assert_eq!(take(&mut runner, splitter), [Noise::Place]);
    assert_eq!(count(&runner, "splitter"), 1);
    assert!(runner.game.base.sorts.is_empty());
}

#[test]
fn ducts_go_up_to_the_next_branch_and_hatches_with_their_duct() {
    let mut runner = start();
    let from = sky(&runner);
    for x in 0..9 {
        runner.game.base.ducts.lay(from.offset(x, 0));
    }
    for y in 1..4 {
        runner.game.base.ducts.lay(from.offset(4, y));
    }
    let [near, next, far] = [0, 2, 8].map(|x| from.offset(x, -1));
    for at in [near, next, far] {
        put(&mut runner, Machine::Hatch, at, Way::Right);
    }
    assert_eq!(mark(&mut runner, near).len(), 2);
    take(&mut runner, next);
    assert_eq!(all(&runner, Machine::Hatch), [far]);
    assert_eq!(mark(&mut runner, from).len(), 4);
    take(&mut runner, from);
    assert_eq!(runner.game.base.ducts.len(), 8);
    assert_eq!((count(&runner, "duct"), count(&runner, "hatch")), (4, 2));
}

#[test]
fn machines_come_down_with_what_is_in_them() {
    let mut runner = start();
    let at = sky(&runner).offset(2, 0);
    let wide = Machine::Furnace.size()[0];
    for x in [0, wide, 2 * wide + 1] {
        put(&mut runner, Machine::Furnace, at.offset(x, 0), Way::Right);
    }
    let coal = Stack::new(item(&runner, "coal"), 3);
    let game = &mut runner.game;
    game.base.stations[1].store.put(&game.items, coal).unwrap();
    game.base.stations[1].heat = BURN / 2;
    assert_eq!(
        mark(&mut runner, at.offset(1, 1)).len(),
        2,
        "only if they touch"
    );
    // Going on over the next one doesn't take that down.
    let noises = drag(&mut runner, &[at.offset(1, 1), at.offset(wide + 1, 1)]);
    assert_eq!(noises, [Noise::Build]);
    assert_eq!(all(&runner, Machine::Furnace).len(), 2);
    assert_eq!((count(&runner, "furnace"), count(&runner, "coal")), (1, 3));
    // Neither does a click while a window is open.
    let second = at.offset(wide + 1, 1);
    runner.game.base.desk = Some(overburden::base::Desk {
        station: 1,
        page: overburden::base::Page::default(),
        plan: 0,
    });
    runner.game.body.pos = second.center();
    assert!(mark(&mut runner, second).is_empty());
    drag(&mut runner, &[second]);
    assert_eq!(all(&runner, Machine::Furnace).len(), 2);
}

#[test]
fn the_pod_and_a_winch_in_use_stay() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at.offset(1, 1);
    assert!(mark(&mut runner, pod).is_empty());
    assert_eq!(take(&mut runner, pod), [Noise::Refuse]);
    let feet = runner.game.body.feet() + 0.1;
    let at = TilePos::at(feet).offset(-2, -5);
    let winch = Station::winch(at, &runner.game.lengths);
    runner.game.base.stations.push(winch);
    runner.game.body.pos.x = f64::from(at.x) + 2.0;
    wait(&mut runner, 10);
    assert_eq!(runner.game.base.riding, Some(1));
    assert_eq!(drag(&mut runner, &[at]), [Noise::Refuse]);
    assert_eq!(runner.game.base.stations.len(), 2);
}

#[test]
fn what_the_hold_has_no_room_for_goes_to_storage() {
    let mut runner = start();
    let from = sky(&runner);
    lay(&mut runner, from, Way::Right, 6);
    put(&mut runner, Machine::Furnace, from.offset(2, 1), Way::Right);
    let room = runner.game.room(item(&runner, "dirt"));
    let dirt = Stack::new(item(&runner, "dirt"), room);
    let game = &mut runner.game;
    game.hold.put(&game.items, dirt).unwrap();
    take(&mut runner, from);
    take(&mut runner, from.offset(3, 2));
    assert_eq!(runner.game.base.stations.len(), 1);
    let stored = |name| runner.game.stored(item(&runner, name));
    assert_eq!((stored("belt"), stored("furnace")), (6, 1));
    assert!(runner.game.drops.is_empty());
}

#[test]
fn the_other_button_still_hangs_torches() {
    let mut runner = start();
    let feet = TilePos::at(runner.game.body.feet());
    point(&mut runner, feet.offset(2, -1));
    assert_eq!(
        press(&mut runner, &[Act::Torch], &[Act::Torch]),
        [Noise::Place]
    );
    let order = InputFrame::default().with_command(Some(Order::Hand(2).into()));
    runner.step(&order).unwrap();
    assert_eq!(KIT[runner.game.held].1, Held::Nothing);
}
