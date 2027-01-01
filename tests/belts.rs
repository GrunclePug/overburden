//! Conveyors, splitters and loaders, without a window.

use overburden::base::{BURN, Base, Desk, FUEL, IN, LANDING, Machine, OUT, Order, Page, Station};
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::rig::{STASH, TANK};
use overburden::setup::{Copied, Fixture, Sides, Sort};
use oxel_core::{InputFrame, InputScript, SimRunner};
use oxel_inventory::container::Stack;
use oxel_inventory::{Filter, ItemId};
use oxel_tiles::{Aim, Joint, Kind, Lane, Rank, TilePos, Way};

type Runner = SimRunner<Mine>;

/// A new game with the robot on the ground beside its pod, high enough under
/// open sky for conveyors anywhere around it.
fn start() -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    let game = &mut runner.game;
    let pod = game.base.stations[0].at;
    for (x, y) in (-24..30).flat_map(|x| (-12..7).map(move |y| (x, y))) {
        game.grid.set_front(pod.offset(x, y), Kind::AIR);
    }
    game.body.pos.x = f64::from(pod.x) + 12.5;
    play(&mut runner, 60, "[]");
    runner
}

fn play(runner: &mut Runner, ticks: u64, segments: &str) -> Vec<Noise> {
    let script = format!("(seed: 0, ticks: {ticks}, segments: {segments})");
    let script = InputScript::<Act>::parse(&script).unwrap();
    let mut noises = Vec::new();
    for frame in script.compile().unwrap() {
        runner.step(&frame).unwrap();
        noises.extend(runner.game.events.iter().map(|event| event.noise));
    }
    noises
}

fn item(runner: &Runner, name: &str) -> ItemId {
    runner.game.items.find(name).unwrap()
}

fn give(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
}

fn store(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    let pod = &mut game.base.stations[0].store;
    pod.put(&game.items, stack).unwrap();
}

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
}

fn stored(runner: &Runner, name: &str) -> u64 {
    runner.game.stored(item(runner, name))
}

/// Takes something in hand.
fn hold(runner: &mut Runner, held: Held) {
    runner.game.held = KIT.iter().position(|kit| kit.1 == held).unwrap();
}

/// Points at a tile.
fn point(runner: &mut Runner, at: TilePos) {
    let way = (at.center() - runner.game.body.pos) * 16.0;
    runner.game.aim = Aim {
        x: way.x.round() as i32,
        y: way.y.round() as i32,
    };
}

/// Holds a button down while the pointer goes over these tiles.
fn drag(runner: &mut Runner, act: Act, over: &[TilePos]) -> Vec<Noise> {
    let mut noises = Vec::new();
    for (tick, &at) in over.iter().enumerate() {
        point(runner, at);
        let bit = 1 << act as u64;
        let pressed = if tick == 0 { bit } else { 0 };
        noises.extend(tell(runner, &InputFrame::new(bit, pressed, [0, 0])));
    }
    noises.extend(step(runner, None));
    noises
}

/// Plays a tick in which this is pressed.
fn step(runner: &mut Runner, act: Option<Act>) -> Vec<Noise> {
    let bits = act.map_or(0, |act| 1 << act as u64);
    tell(runner, &InputFrame::new(bits, bits, [0, 0]))
}

fn tell(runner: &mut Runner, frame: &InputFrame<Act>) -> Vec<Noise> {
    runner.step(frame).unwrap();
    runner.game.events.iter().map(|event| event.noise).collect()
}

/// The ways of the belts on a tile.
fn ways(runner: &Runner, at: TilePos) -> Vec<Way> {
    runner.game.base.belts.lanes(at).map(|l| l.way).collect()
}

/// A free tile up in the air, a little way from the robot.
fn sky(runner: &Runner) -> TilePos {
    TilePos::at(runner.game.body.pos).offset(0, -5)
}

/// Sets a station up on a tile, whatever is below it.
fn put(runner: &mut Runner, machine: Machine, at: TilePos) -> usize {
    let game = &mut runner.game;
    let station = Station::new(machine, at, &game.items, &game.recipes);
    game.base.stations.push(station);
    game.base.stations.len() - 1
}

/// Sets a loader up that takes only this, if anything.
fn load(runner: &mut Runner, at: TilePos, way: Way, only: Option<&str>) -> usize {
    let index = put(runner, Machine::Loader, at);
    let only = only.map(|name| item(runner, name));
    runner.game.base.stations[index].way = way;
    ask(runner, index, Order::Lock(only));
    index
}

/// Sends an order to a station's window.
fn ask(runner: &mut Runner, station: usize, order: Order) {
    let game = &mut runner.game;
    let far = game.body.pos;
    game.body.pos = game.base.stations[station].middle();
    game.base.desk = Some(Desk {
        station,
        page: Page::default(),
        plan: 0,
    });
    let frame = InputFrame::default().with_command(Some(order.into()));
    runner.step(&frame).unwrap();
    runner.game.base.desk = None;
    runner.game.body.pos = far;
}

fn inside(runner: &Runner, station: usize, slot: usize) -> u64 {
    let store = &runner.game.base.stations[station].store;
    store.get(slot).map_or(0, |stack| stack.count)
}

/// Lays a level belt with one of an item on every other tile.
fn line(runner: &mut Runner, from: TilePos, long: i32, on: &[&str]) {
    let on: Vec<ItemId> = on.iter().map(|name| item(runner, name)).collect();
    let belts = &mut runner.game.base.belts;
    for x in 0..long {
        belts.lay(from.offset(x, 0), Way::Right);
        if x % 2 == 0 && !on.is_empty() {
            belts.put(from.offset(x, 0), on[(x / 2) as usize % on.len()]);
        }
    }
}

/// Goes on with a drag to a tile, and presses this as well.
fn draw(runner: &mut Runner, to: TilePos, act: Option<Act>) {
    point(runner, to);
    let bit = act.map_or(0, |act| 1 << act as u64);
    let held = 1 << Act::Dig as u64 | bit;
    tell(runner, &InputFrame::new(held, bit, [0, 0]));
}

#[test]
fn a_drag_keeps_the_way_that_is_set() {
    for way in Way::ALL {
        for back in [false, true] {
            let mut runner = start();
            give(&mut runner, "belt", 20);
            hold(&mut runner, Held::Belt(0));
            runner.game.base.way = way;
            let from = sky(&runner);
            let step = if back { way.back() } else { way }.step();
            let at = |n: i32| from.offset(step.0 * n, step.1 * n);
            let aside = at(4).offset(step.1 * 2, step.0 * 2);
            let noises = drag(&mut runner, Act::Dig, &[from, at(2), aside]);
            assert!(noises.contains(&Noise::Place) && !noises.contains(&Noise::Refuse));
            for n in 0..=4 {
                assert_eq!(ways(&runner, at(n)), [way], "{n} {back}");
            }
            assert_eq!(runner.game.base.belts.len(), 5, "and none aside");
            assert_eq!(count(&runner, "belt"), 15);
            assert_eq!(runner.game.base.way, way);

            // Going back takes up what was too much.
            let line = from.offset(-6, -4);
            let at = |n: i32| line.offset(step.0 * n, step.1 * n);
            drag(&mut runner, Act::Dig, &[line, at(3), at(1)]);
            assert_eq!(count(&runner, "belt"), 13);
            assert_eq!(ways(&runner, at(1)), [way]);
            assert!(!runner.game.base.belts.has(at(2)));
        }
    }
}

#[test]
fn a_key_turns_a_corner_in_a_drag() {
    // From the start or from the end, and up or down from there.
    for (back, y) in [(false, 3), (false, -3), (true, 3), (true, -3)] {
        let mut runner = start();
        give(&mut runner, "belt", 20);
        hold(&mut runner, Held::Belt(0));
        let from = sky(&runner);
        let corner = from.offset(if back { -4 } else { 4 }, 0);
        let end = corner.offset(0, y);
        let bit = 1 << Act::Dig as u64;
        point(&mut runner, from);
        tell(&mut runner, &InputFrame::new(bit, bit, [0, 0]));
        draw(&mut runner, corner, None);
        assert!(!runner.game.strays());
        draw(&mut runner, end, None);
        assert!(runner.game.strays());
        assert_eq!(runner.game.base.belts.len(), 5);
        draw(&mut runner, end, Some(Act::Other));
        assert_eq!(runner.game.base.belts.len(), 8);
        let line = runner.game.base.belts.line(corner);
        let ends = if back { [end, from] } else { [from, end] };
        assert_eq!([line[0], line[7]], ends, "it is one line {back} {y}");

        // Back around the corner it is what it was before.
        draw(&mut runner, from.offset(if back { -2 } else { 2 }, 0), None);
        assert_eq!(runner.game.base.belts.len(), 3);
        assert_eq!(runner.game.base.way, Way::Right);
        draw(&mut runner, corner, None);
        assert_eq!(ways(&runner, corner), [Way::Right]);

        // The key before the pointer moves on does the same.
        draw(&mut runner, corner, Some(Act::Other));
        draw(&mut runner, end, None);
        assert_eq!(runner.game.base.belts.line(corner), line);
        assert_eq!(count(&runner, "belt"), 12);
    }
}

#[test]
fn a_drag_turns_belts_around_that_run_against_it() {
    let mut runner = start();
    give(&mut runner, "belt", 20);
    hold(&mut runner, Held::Belt(0));
    let from = sky(&runner);
    line(&mut runner, from, 5, &["coal"]);
    runner.game.base.way = Way::Left;
    let bit = 1 << Act::Dig as u64;
    point(&mut runner, from);
    tell(&mut runner, &InputFrame::new(bit, bit, [0, 0]));
    draw(&mut runner, from.offset(6, 0), None);
    for x in 0..7 {
        assert_eq!(ways(&runner, from.offset(x, 0)), [Way::Left], "{x}");
    }
    assert_eq!(count(&runner, "belt"), 18);
    // Going back, they run as they did.
    draw(&mut runner, from.offset(1, 0), None);
    let now: Vec<_> = (0..5)
        .flat_map(|x| ways(&runner, from.offset(x, 0)))
        .collect();
    let [left, right] = [Way::Left, Way::Right];
    assert_eq!(now, [left, left, right, right, right]);
    assert_eq!(count(&runner, "belt"), 20);
}

#[test]
fn a_key_turns_a_whole_line_around() {
    let mut runner = start();
    let from = sky(&runner);
    line(&mut runner, from, 5, &["coal"]);
    for y in 0..3 {
        runner.game.base.belts.lay(from.offset(5, y), Way::Down);
    }
    // With a tool in hand, and with a conveyor, whose way it takes on.
    for held in [KIT[0].1, Held::Belt(0)] {
        give(&mut runner, "belt", 1);
        hold(&mut runner, held);
        point(&mut runner, from.offset(2, 0));
        step(&mut runner, Some(Act::Other));
        step(&mut runner, None);
        let back = held != Held::Belt(0);
        let [level, upright] = if back {
            [Way::Left, Way::Up]
        } else {
            [Way::Right, Way::Down]
        };
        for x in 0..5 {
            assert_eq!(ways(&runner, from.offset(x, 0)), [level], "{x}");
        }
        for y in 1..3 {
            assert_eq!(ways(&runner, from.offset(5, y)), [upright], "{y}");
        }
        assert_eq!(runner.game.base.way, Way::Right);
    }
    let rides = runner.game.base.belts.iter();
    assert_eq!(rides.filter(|(_, lane)| lane.ride.is_some()).count(), 3);
}

#[test]
fn a_drag_from_a_machine_to_another_joins_them() {
    let mut runner = start();
    give(&mut runner, "belt", 20);
    hold(&mut runner, Held::Belt(0));
    let from = sky(&runner).offset(-4, 0);
    put(&mut runner, Machine::Furnace, from);
    put(&mut runner, Machine::Furnace, from.offset(8, 0));
    let over = [from.offset(1, 1), from.offset(5, 1), from.offset(9, 1)];
    let noises = drag(&mut runner, Act::Dig, &over);
    assert!(!noises.contains(&Noise::Refuse));
    for x in 3..8 {
        assert_eq!(ways(&runner, from.offset(x, 1)), [Way::Right], "{x}");
    }
    assert_eq!(runner.game.base.belts.len(), 5);

    // From above it turns into the machine at the end.
    drag(
        &mut runner,
        Act::Dig,
        &[from.offset(3, -2), from.offset(9, -2)],
    );
    runner.game.base.way = Way::Down;
    let over = [from.offset(9, -2), from.offset(9, 1)];
    drag(&mut runner, Act::Dig, &over);
    assert_eq!(ways(&runner, from.offset(8, -2)), [Way::Right]);
    assert_eq!(ways(&runner, from.offset(9, -2)), [Way::Down]);
    assert_eq!(ways(&runner, from.offset(9, -1)), [Way::Down]);
}

#[test]
fn a_drag_joins_a_belt_from_the_side_or_crosses_it() {
    let mut runner = start();
    give(&mut runner, "belt", 20);
    hold(&mut runner, Held::Belt(0));
    let from = sky(&runner);
    line(&mut runner, from, 7, &[]);

    runner.game.base.way = Way::Down;
    let side = from.offset(1, -3);
    drag(&mut runner, Act::Dig, &[side, from.offset(1, 0)]);
    assert_eq!(ways(&runner, from.offset(1, -1)), [Way::Down]);
    assert_eq!(ways(&runner, from.offset(1, 0)), [Way::Right], "it joins");
    assert_eq!(count(&runner, "belt"), 17);

    // On from there it goes along with the line, and doesn't change it.
    let bit = 1 << Act::Dig as u64;
    point(&mut runner, from.offset(3, -1));
    tell(&mut runner, &InputFrame::new(bit, bit, [0, 0]));
    draw(&mut runner, from.offset(3, 0), None);
    draw(&mut runner, from.offset(5, 0), Some(Act::Other));
    step(&mut runner, None);
    for x in 0..7 {
        assert_eq!(ways(&runner, from.offset(x, 0)), [Way::Right], "{x}");
    }
    assert_eq!(count(&runner, "belt"), 16);

    runner.game.base.way = Way::Down;
    drag(
        &mut runner,
        Act::Dig,
        &[from.offset(6, -1), from.offset(6, 2)],
    );
    assert_eq!(ways(&runner, from.offset(6, 0)), [Way::Right, Way::Down]);
    assert_eq!(count(&runner, "belt"), 12, "a crossing takes one, too");

    // The end of a line goes on wherever a drag leads it.
    let end = from.offset(6, 2);
    runner.game.base.way = Way::Left;
    drag(&mut runner, Act::Dig, &[end, end.offset(-2, 0)]);
    assert_eq!(ways(&runner, end), [Way::Left]);
}

#[test]
fn a_shaky_hand_still_crosses_a_belt() {
    let mut runner = start();
    give(&mut runner, "belt", 40);
    hold(&mut runner, Held::Belt(0));
    let from = sky(&runner);
    line(&mut runner, from, 7, &[]);
    let up = |x, y| from.offset(x, y);

    // Up from below, along the other belt for two tiles, and on up.
    runner.game.base.way = Way::Up;
    let over = [up(2, 3), up(2, 0), up(4, 0)];
    let bit = 1 << Act::Dig as u64;
    for (tick, &at) in over.iter().enumerate() {
        point(&mut runner, at);
        let pressed = if tick == 0 { bit } else { 0 };
        tell(&mut runner, &InputFrame::new(bit, pressed, [0, 0]));
    }
    assert!(runner.game.joins(), "it could end there");
    assert_eq!(ways(&runner, up(2, 0)), [Way::Right]);
    assert_eq!(count(&runner, "belt"), 37);
    point(&mut runner, up(4, -2));
    tell(&mut runner, &InputFrame::new(bit, 0, [0, 0]));
    assert!(!runner.game.joins());
    assert_eq!(
        ways(&runner, up(2, 0)),
        [Way::Right, Way::Up],
        "straight on"
    );
    assert_eq!(ways(&runner, up(2, -2)), [Way::Up]);
    let laid = 40 - count(&runner, "belt");

    // Back to the other belt, and it doesn't cross any more.
    point(&mut runner, up(2, 0));
    tell(&mut runner, &InputFrame::new(bit, 0, [0, 0]));
    assert_eq!(ways(&runner, up(2, 0)), [Way::Right]);
    assert_eq!((laid, count(&runner, "belt")), (6, 37));
}

#[test]
fn a_line_crosses_right_behind_a_loader_and_not_at_a_corner() {
    let mut runner = start();
    give(&mut runner, "belt", 40);
    hold(&mut runner, Held::Belt(0));
    let at = sky(&runner);
    // What a furnace makes goes up and to the left.
    put(&mut runner, Machine::Furnace, at.offset(-1, 1));
    load(&mut runner, at, Way::Up, None);
    let belts = &mut runner.game.base.belts;
    for (x, y, way) in [(0, -1, Way::Up), (0, -2, Way::Up), (0, -3, Way::Left)] {
        belts.lay(at.offset(x, y), way);
    }
    belts.lay(at.offset(-1, -3), Way::Left);
    drag(
        &mut runner,
        Act::Dig,
        &[at.offset(-3, -1), at.offset(3, -1)],
    );
    let crossing = at.offset(0, -1);
    assert_eq!(ways(&runner, crossing), [Way::Right, Way::Up]);
    assert_eq!(count(&runner, "belt"), 33);
    let bar = Stack::new(item(&runner, "copper_bar"), 1);
    let game = &mut runner.game;
    let furnace = game.base.stations.len() - 2;
    let store = &mut game.base.stations[furnace].store;
    store.make(&game.items, bar).unwrap();
    play(&mut runner, 300, "[]");
    let carries = |(pos, lane): (TilePos, &Lane<ItemId>)| lane.ride.is_some().then_some(pos);
    let bar = runner.game.base.belts.iter().find_map(carries);
    assert_eq!(bar, Some(at.offset(-1, -3)), "it got through");

    // Going against what comes round a corner would cut that off.
    let corner = at.offset(0, -3);
    runner.game.base.way = Way::Down;
    drag(
        &mut runner,
        Act::Dig,
        &[at.offset(-1, -6), at.offset(-1, -3), at.offset(-1, 0)],
    );
    assert_eq!(ways(&runner, at.offset(-1, -3)), [Way::Left, Way::Down]);
    drag(
        &mut runner,
        Act::Dig,
        &[corner.offset(0, -2), corner.offset(0, 1)],
    );
    assert_eq!(ways(&runner, corner), [Way::Left], "it joins");
}

#[test]
fn lines_that_cross_dont_mix() {
    let mut runner = start();
    let at = sky(&runner);
    line(&mut runner, at.offset(-3, 0), 6, &["coal"]);
    for y in -3..4 {
        runner.game.base.belts.lay(at.offset(0, y), Way::Up);
    }
    for y in [1, 3] {
        let ore = item(&runner, "copper");
        runner.game.base.belts.put(at.offset(0, y), ore);
    }
    play(&mut runner, 600, "[]");
    let on = |pos: TilePos| {
        let mut lanes = runner.game.base.belts.lanes(pos);
        lanes.find_map(|lane| Some(lane.ride?.item))
    };
    assert_eq!(on(at.offset(2, 0)), Some(item(&runner, "coal")));
    assert_eq!(on(at.offset(1, 0)), Some(item(&runner, "coal")));
    assert_eq!(on(at.offset(0, -3)), Some(item(&runner, "copper")));
    assert_eq!(on(at.offset(0, -2)), Some(item(&runner, "copper")));
}

#[test]
fn a_line_goes_on_below_a_loader_and_they_dont_mix() {
    let mut runner = start();
    let at = sky(&runner);
    // A loader lifts ore from one level line to the next.
    line(&mut runner, at.offset(-6, 0), 6, &["copper"]);
    line(&mut runner, at.offset(1, 0), 6, &[]);
    let loader = load(&mut runner, at, Way::Right, None);
    give(&mut runner, "belt", 10);
    hold(&mut runner, Held::Belt(0));
    runner.game.base.way = Way::Down;
    point(&mut runner, at);
    assert_eq!(runner.game.belt_spot(), Some((at, true)));
    drag(&mut runner, Act::Dig, &[at.offset(0, -3), at.offset(0, 3)]);
    for y in -3..4 {
        assert_eq!(ways(&runner, at.offset(0, y)), [Way::Down], "{y}");
    }
    assert_eq!(count(&runner, "belt"), 3);
    let coal = item(&runner, "coal");
    let copper = item(&runner, "copper");
    for y in [-3, -2, -1] {
        assert!(runner.game.base.belts.put(at.offset(0, y), coal));
    }
    play(&mut runner, 1200, "[]");
    let on = |pos: TilePos| {
        let mut lanes = runner.game.base.belts.lanes(pos);
        lanes.find_map(|lane| Some(lane.ride?.item))
    };
    assert_eq!([1, 2, 3].map(|y| on(at.offset(0, y))), [Some(coal); 3]);
    assert_eq!([4, 5, 6].map(|x| on(at.offset(x, 0))), [Some(copper); 3]);

    // A line along the arm still ends at the loader.
    runner.game.base.belts.take_up(at.offset(-1, 0));
    runner.game.base.way = Way::Right;
    drag(&mut runner, Act::Dig, &[at.offset(-1, 0), at.offset(3, 0)]);
    assert_eq!(ways(&runner, at), [Way::Down]);
    assert_eq!(count(&runner, "belt"), 2);

    // Turning the loader keeps it across, and there are no corners below it.
    point(&mut runner, at);
    step(&mut runner, Some(Act::Other));
    step(&mut runner, None);
    assert_eq!(runner.game.base.stations[loader].way, Way::Left);
    assert_eq!(ways(&runner, at), [Way::Down]);
    hold(&mut runner, Held::Splitter);
    assert_eq!(runner.game.belt_spot(), Some((at, false)));

    // With either in hand, the button takes up that one.
    hold(&mut runner, Held::Belt(0));
    drag(&mut runner, Act::Torch, &[at]);
    assert!(ways(&runner, at).is_empty());
    assert_eq!(runner.game.base.stations[loader].machine, Machine::Loader);
    runner.game.base.way = Way::Up;
    drag(&mut runner, Act::Dig, &[at]);
    assert_eq!(ways(&runner, at), [Way::Up]);
    give(&mut runner, "loader", 1);
    hold(&mut runner, Held::Machine(Machine::Loader));
    drag(&mut runner, Act::Torch, &[at]);
    assert_eq!(ways(&runner, at), [Way::Up]);
    assert_eq!(count(&runner, "loader"), 2);
    // Without it the line from the side joins again.
    assert!(runner.game.base.belts.lanes(at).all(|lane| !lane.closed));
}

#[test]
fn a_loader_goes_on_a_line_that_runs_across() {
    let mut runner = start();
    let at = sky(&runner);
    give(&mut runner, "loader", 3);
    hold(&mut runner, Held::Machine(Machine::Loader));
    line(&mut runner, at, 5, &[]);
    runner.game.base.belts.lay(at.offset(5, 0), Way::Down);
    runner.game.base.belts.split(at.offset(3, 0));
    for (x, way, fits) in [
        (1, Way::Right, false),
        (1, Way::Down, true),
        // A splitter and a corner need all of their tile.
        (3, Way::Down, false),
        (5, Way::Down, false),
        (5, Way::Right, false),
    ] {
        runner.game.base.way = way;
        let spot = at.offset(x, 0);
        let noises = drag(&mut runner, Act::Dig, &[spot]);
        assert_eq!(noises.contains(&Noise::Build), fits, "{x} {way:?}");
        let stations = &runner.game.base.stations;
        assert_eq!(stations.iter().any(|s| s.at == spot), fits, "{x} {way:?}");
    }
    let mut lanes = runner.game.base.belts.lanes(at.offset(1, 0));
    assert!(lanes.all(|lane| lane.closed));
}

#[test]
fn a_furnace_is_fed_from_below_through_the_ground_under_its_middle() {
    let mut runner = start();
    let feet = TilePos::at(runner.game.body.feet());
    let (dirt, at) = (runner.game.tiles.find("dirt").unwrap(), feet.offset(6, -4));
    for (x, y) in (-4..8).flat_map(|x| (3..6).map(move |y| (x, y))) {
        runner.game.grid.set_front(at.offset(x, y), dirt);
    }
    let furnace = put(&mut runner, Machine::Furnace, at);
    let under = at.offset(1, 3);
    assert!(!runner.game.holds_up(under));
    // The coal runs along below, and one splitter sends it up.
    for y in 3..5 {
        runner.game.grid.set_front(at.offset(1, y), Kind::AIR);
    }
    for x in -4..8 {
        runner.game.grid.set_front(at.offset(x, 4), Kind::AIR);
    }
    line(&mut runner, at.offset(-4, 4), 12, &["coal"]);
    runner.game.base.belts.lay(under, Way::Up);
    runner.game.base.belts.split(at.offset(1, 4));
    // The ore comes in at the side.
    line(&mut runner, at.offset(-4, 2), 4, &["copper"]);
    play(&mut runner, 400, "[]");
    assert!(inside(&runner, furnace, FUEL) + inside(&runner, furnace, OUT) > 1);
    assert_eq!(inside(&runner, furnace, OUT), 1, "of two pieces of ore");
}

#[test]
fn the_last_belt_ends_a_drag_and_nothing_is_dug() {
    let mut runner = start();
    give(&mut runner, "belt", 2);
    hold(&mut runner, Held::Belt(0));
    let from = sky(&runner);
    let ground = TilePos::at(runner.game.body.feet()).offset(1, 0);
    let dirt = runner.game.tiles.find("dirt").unwrap();
    runner.game.grid.set_front(ground, dirt);
    let noises = drag(&mut runner, Act::Dig, &[from, from.offset(4, 0)]);
    assert!(noises.contains(&Noise::Refuse));
    assert_eq!(runner.game.base.belts.len(), 2);

    // The button is still down over the ground, with a tool in hand now.
    give(&mut runner, "belt", 1);
    hold(&mut runner, Held::Belt(0));
    let mut over = vec![from.offset(0, -2)];
    over.extend([ground; 90]);
    drag(&mut runner, Act::Dig, &over);
    assert!(matches!(KIT[runner.game.held].1, Held::Tool));
    assert_eq!(runner.game.grid.get(ground).unwrap().front, dirt);
}

#[test]
fn belts_are_taken_up_with_what_is_on_them() {
    let mut runner = start();
    let from = sky(&runner);
    line(&mut runner, from, 6, &["coal"]);
    runner.game.base.belts.split(from.offset(1, 0));
    // Tools leave them alone.
    runner.game.tools[1] = true;
    for tool in [0, 1] {
        runner.game.held = tool;
        drag(&mut runner, Act::Dig, &[from]);
        assert_eq!(runner.game.base.belts.len(), 6);
    }

    // The other button takes them up with a belt in hand.
    give(&mut runner, "belt", 1);
    hold(&mut runner, Held::Belt(0));
    drag(&mut runner, Act::Torch, &[from.offset(5, 0), from]);
    assert!(runner.game.base.belts.is_empty());
    let got = ["belt", "splitter", "coal"].map(|name| count(&runner, name));
    assert_eq!(got, [6, 1, 3]);
}

#[test]
fn a_key_turns_what_is_pointed_at_or_in_hand() {
    let mut runner = start();
    give(&mut runner, "belt", 5);
    hold(&mut runner, Held::Belt(0));
    let from = sky(&runner);
    point(&mut runner, from);
    assert_eq!(runner.game.base.way, Way::Right);
    step(&mut runner, Some(Act::Other));
    step(&mut runner, None);
    assert_eq!(runner.game.base.way, Way::Down);
    drag(&mut runner, Act::Dig, &[from]);
    assert_eq!(ways(&runner, from), [Way::Down]);
    step(&mut runner, Some(Act::Other));
    step(&mut runner, None);
    assert_eq!(ways(&runner, from), [Way::Left]);
}

#[test]
fn belts_and_machines_dont_share_a_tile() {
    let mut runner = start();
    for name in ["belt", "loader", "furnace", "splitter"] {
        give(&mut runner, name, 1);
    }
    let from = sky(&runner);
    line(&mut runner, from, 1, &[]);
    let loader = Held::Machine(Machine::Loader);
    hold(&mut runner, loader);
    let noises = drag(&mut runner, Act::Dig, &[from]);
    assert!(noises.contains(&Noise::Refuse));
    let noises = drag(&mut runner, Act::Dig, &[from.offset(2, 0)]);
    assert!(noises.contains(&Noise::Build), "a loader hangs anywhere");
    for held in [Held::Belt(0), Held::Splitter] {
        hold(&mut runner, held);
        drag(&mut runner, Act::Dig, &[from.offset(2, 0)]);
    }
    assert_eq!(runner.game.base.belts.len(), 1);
}

#[test]
fn a_belt_puts_things_into_what_it_ends_at() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    line(&mut runner, pod.offset(-8, 2), 8, &["copper", "brick"]);
    play(&mut runner, 400, "[]");
    assert_eq!(
        (stored(&runner, "copper"), stored(&runner, "brick")),
        (2, 2)
    );

    // A furnace takes what it can use. Anything else holds up the line.
    let at = sky(&runner).offset(4, -2);
    let furnace = put(&mut runner, Machine::Furnace, at);
    line(
        &mut runner,
        at.offset(-8, 1),
        8,
        &["copper", "coal", "copper", "coal"],
    );
    play(&mut runner, 300, "[]");
    let used = u64::from(runner.game.base.stations[furnace].heat > 0);
    assert_eq!(inside(&runner, furnace, FUEL) + used, 2);
    assert!(inside(&runner, furnace, IN) + 2 * inside(&runner, furnace, OUT) >= 1);
    let stone = item(&runner, "stone");
    assert!(runner.game.base.belts.put(at.offset(-1, 1), stone));
    play(&mut runner, 200, "[]");
    let ride = |runner: &Runner| {
        let mut lanes = runner.game.base.belts.lanes(at.offset(-1, 1));
        lanes.next().unwrap().ride.map(|ride| ride.item)
    };
    assert_eq!(ride(&runner), Some(stone));
}

#[test]
fn a_coal_line_feeds_every_furnace_along_it() {
    let mut runner = start();
    let from = sky(&runner).offset(-6, -4);
    let mut furnaces = Vec::new();
    for x in [2, 7, 12] {
        let at = from.offset(x, 2);
        furnaces.push(put(&mut runner, Machine::Furnace, at));
        load(&mut runner, at.offset(1, -1), Way::Down, None);
    }
    line(&mut runner, from, 18, &[]);
    let coal = item(&runner, "coal");
    let dirt = item(&runner, "dirt");
    for tick in 0..3000 {
        let kind = if tick % 5 == 0 { dirt } else { coal };
        runner.game.base.belts.put(from, kind);
        step(&mut runner, None);
        // Whatever gets to the end is out of the way.
        runner.game.base.belts.pick(from.offset(17, 0), |_| true);
    }
    for furnace in furnaces {
        assert_eq!(inside(&runner, furnace, FUEL), 10, "and no more than that");
    }
}

#[test]
fn a_splitter_feeds_the_machine_above_it() {
    let mut runner = start();
    // Two furnaces right on a line of coal, with a splitter under the first and the end
    // of the line under the other.
    let from = sky(&runner);
    let small = put(&mut runner, Machine::Furnace, from.offset(1, -3));
    let blast = put(&mut runner, Machine::BlastFurnace, from.offset(5, -6));
    line(&mut runner, from, 7, &[]);
    runner.game.base.belts.turn(from.offset(6, 0), Way::Up);
    let splitter = from.offset(2, 0);
    runner.game.base.belts.split(splitter);
    assert_eq!(runner.game.joint(splitter, Way::Up), Some(Joint::Out));
    assert_eq!(runner.game.joint(splitter, Way::Right), Some(Joint::Out));
    assert_eq!(runner.game.joint(splitter, Way::Left), Some(Joint::In));
    assert_eq!(runner.game.joint(splitter, Way::Down), None);
    let coal = item(&runner, "coal");
    let feed = |runner: &mut Runner, ticks: usize| {
        for _ in 0..ticks {
            runner.game.base.belts.put(from, coal);
            step(runner, None);
        }
    };
    feed(&mut runner, 400);
    let (first, second) = (inside(&runner, small, FUEL), inside(&runner, blast, FUEL));
    assert!(first > 0 && second > 0, "{first} {second}");
    // The coal for the steel has a slot of its own, and both fill up.
    feed(&mut runner, 6000);
    let full = |index: usize| {
        let slots = runner.game.base.stations[index].store.slots();
        let mut coals = slots
            .iter()
            .filter(|slot| slot.takes(&runner.game.items, coal));
        coals.all(|slot| {
            slot.stack
                .is_some_and(|stack| Some(stack.count) == slot.most)
        })
    };
    assert!(full(small) && full(blast));
}

#[test]
fn a_loader_takes_out_of_storage_only_what_is_picked() {
    let mut runner = start();
    store(&mut runner, "coal", 30);
    store(&mut runner, "copper", 30);
    let pod = runner.game.base.stations[0].at;
    // The pod is six tiles wide, with a loader beside it and a furnace after it.
    let furnace = put(&mut runner, Machine::Furnace, pod.offset(7, 3));
    let loader = load(&mut runner, pod.offset(6, 4), Way::Right, None);
    play(&mut runner, 300, "[]");
    assert_eq!(stored(&runner, "coal"), 30, "nothing is picked");
    let coal = item(&runner, "coal");
    ask(&mut runner, loader, Order::Lock(Some(coal)));
    play(&mut runner, 600, "[]");
    assert_eq!(inside(&runner, furnace, FUEL), 10);
    assert_eq!(
        (stored(&runner, "coal"), stored(&runner, "copper")),
        (20, 30)
    );
}

#[test]
fn loaders_make_a_furnace_work_by_itself() {
    let mut runner = start();
    store(&mut runner, "coal", 30);
    store(&mut runner, "copper", 40);
    let pod = runner.game.base.stations[0].at;
    let furnace = put(&mut runner, Machine::Furnace, pod.offset(7, 0));
    load(&mut runner, pod.offset(6, 0), Way::Right, Some("coal"));
    load(&mut runner, pod.offset(6, 1), Way::Right, Some("copper"));
    // The bars go back into storage.
    load(&mut runner, pod.offset(6, 2), Way::Left, None);
    play(&mut runner, u64::from(BURN) * 16, "[]");
    assert_eq!(inside(&runner, furnace, OUT), 0);
    assert_eq!(stored(&runner, "copper"), 0);
    assert_eq!(stored(&runner, "copper_bar"), 20);
}

#[test]
fn a_little_of_one_ore_never_keeps_another_out() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let at = pod.offset(8, 4);
    let furnace = put(&mut runner, Machine::Furnace, at);
    let give = |runner: &mut Runner, name: &str, count| {
        let stack = Stack::new(item(runner, name), count);
        let game = &mut runner.game;
        let store = &mut game.base.stations[furnace].store;
        store.put(&game.items, stack).is_ok()
    };
    let made = |runner: &Runner| {
        let bars = runner.game.base.stations[furnace].store.get(OUT);
        bars.map(|stack| (stack.item, stack.count))
    };
    let bars = |runner: &mut Runner| {
        let store = &mut runner.game.base.stations[furnace].store;
        store.take_from(OUT, 100);
    };
    let [copper, gold] = ["copper", "gold"].map(|name| item(&runner, name));
    assert!(give(&mut runner, "coal", 9) && give(&mut runner, "copper", 3));
    let recipe = *runner.game.base.stations[furnace]
        .recipe(&runner.game.recipes)
        .unwrap();
    assert!(!give(&mut runner, "gold", 1), "one kind at a time");
    // Two of them take as long as ever.
    play(&mut runner, u64::from(recipe.ticks) - 1, "[]");
    assert_eq!(made(&runner), None);
    play(&mut runner, 1, "[]");
    assert_eq!(made(&runner), Some((recipe.makes.0, 1)));
    bars(&mut runner);
    // The third one melts and leaves room for gold.
    play(&mut runner, u64::from(recipe.ticks), "[]");
    assert_eq!(inside(&runner, furnace, IN), 0);
    let melted = |runner: &Runner, ore| runner.game.base.stations[furnace].melt.count(ore);
    assert_eq!((melted(&runner, copper), made(&runner)), (1, None));
    assert!(give(&mut runner, "gold", 3));
    play(&mut runner, 1200, "[]");
    assert_eq!(made(&runner), Some((item(&runner, "gold_bar"), 1)));
    assert_eq!((melted(&runner, copper), melted(&runner, gold)), (1, 1));

    // It is all still there in a save, and in one from before there is nothing.
    let saved = &runner.game.base.stations[furnace];
    let text = ron::to_string(saved).unwrap();
    assert_eq!(&ron::from_str::<Station>(&text).unwrap().melt, &saved.melt);
    let empty = Station::new(
        Machine::Furnace,
        at,
        &runner.game.items,
        &runner.game.recipes,
    );
    let text = ron::to_string(&empty).unwrap();
    assert!(!text.contains("melt"));
    assert_eq!(ron::from_str::<Station>(&text).unwrap(), empty);

    // Another piece makes a bar of it, once there is room for one.
    assert!(give(&mut runner, "copper", 1));
    play(&mut runner, 1000, "[]");
    assert_eq!(
        inside(&runner, furnace, IN),
        1,
        "the bars of gold are in the way"
    );
    bars(&mut runner);
    play(&mut runner, 1000, "[]");
    assert_eq!(made(&runner), Some((recipe.makes.0, 1)));
    assert_eq!((melted(&runner, copper), melted(&runner, gold)), (0, 1));

    // Packed up, it gives back what it had melted.
    let game = &mut runner.game;
    game.body.pos = at.offset(1, 1).center();
    game.base.desk = Some(Desk {
        station: furnace,
        page: Page::default(),
        plan: 0,
    });
    click(&mut runner, Order::PackUp);
    let has = |item| runner.game.hold.count(item) + runner.game.stored(item);
    assert_eq!((has(copper), has(gold), has(recipe.makes.0)), (0, 1, 1));
}

/// An auto drill on a node of copper with three pieces of coal, and room around it.
fn drill(runner: &mut Runner) -> (usize, TilePos) {
    let game = &mut runner.game;
    let copper = game.tiles.find("copper").unwrap();
    let node = game.nodes.iter().find(|node| node.ore == copper).unwrap();
    let at = node.seat();
    for (x, y) in (-8..4).flat_map(|x| (0..4).map(move |y| (x, y))) {
        game.grid.set_front(at.offset(x, y), Kind::AIR);
    }
    let rig = put(runner, Machine::Rig, at);
    let coal = Stack::new(item(runner, "coal"), 3);
    let game = &mut runner.game;
    let store = &mut game.base.stations[rig].store;
    assert_eq!(store.put_in(&game.items, TANK, coal), 3);
    (rig, at)
}

/// What rides on belts in a row, from the left.
fn row(runner: &Runner, y: i32) -> Vec<ItemId> {
    let on = runner.game.base.belts.iter();
    let on = on.filter(|(pos, _)| pos.y == y);
    on.filter_map(|(_, lane)| Some(lane.ride?.item)).collect()
}

#[test]
fn an_auto_drill_needs_a_loader_or_a_hatch_to_fill_a_belt() {
    for through in [None, Some(Machine::Loader), Some(Machine::Hatch)] {
        let mut runner = start();
        let (rig, at) = drill(&mut runner);
        // One belt leads in, with coal, and the other one leads away.
        line(&mut runner, at.offset(-6, 1), 6, &["coal"]);
        let first = 1 + i32::from(through.is_some());
        for x in first..first + 5 {
            runner.game.base.belts.lay(at.offset(-x, 3), Way::Left);
        }
        match through {
            Some(Machine::Loader) => _ = load(&mut runner, at.offset(-1, 3), Way::Left, None),
            Some(_) => {
                give(&mut runner, "hatch", 1);
                hold(&mut runner, Held::Machine(Machine::Hatch));
                runner.game.body.pos = at.offset(-5, 2).center();
                let noises = drag(&mut runner, Act::Dig, &[at.offset(-1, 3)]);
                assert!(noises.contains(&Noise::Build));
                assert_eq!(runner.game.base.stations.last().unwrap().host, Some(rig));
                hold(&mut runner, Held::Nothing);
            }
            None => {}
        }
        play(&mut runner, 3000, "[]");
        let copper = item(&runner, "copper");
        let full: &[ItemId] = if through.is_some() { &[copper; 5] } else { &[] };
        assert_eq!(row(&runner, at.y + 3), full, "{through:?}");
        assert!(inside(&runner, rig, STASH) > 0, "the rest stays there");
        // Three pieces of the six have burned.
        assert_eq!(inside(&runner, rig, TANK), 3, "the coal went in");
        runner.game.body.pos = at.offset(-3, 2).center();
        assert_eq!(runner.game.is_dry(), through.is_none());
    }
}

#[test]
fn auto_drills_of_older_worlds_get_a_loader() {
    let mut runner = start();
    let (rig, at) = drill(&mut runner);
    let stone = item(&runner, "stone");
    for x in 1..6 {
        runner.game.base.belts.lay(at.offset(-x, 3), Way::Left);
    }
    // One that leads in, and one that only passes, stay as they are.
    line(&mut runner, at.offset(-6, 1), 6, &[]);
    runner.game.base.belts.put(at.offset(-1, 3), stone);
    let mut text = runner.save().unwrap();
    for (new, old) in [
        ("version: 7", "version: 5"),
        ("(\"heads\", [\"plain\", \"plain\", \"plain\"]),", ""),
    ] {
        assert!(text.contains(new), "{new}");
        text = text.replacen(new, old, 1);
    }
    let mut old = Runner::load(&text).unwrap();
    let stations = &old.game.base.stations;
    assert_eq!(stations.len(), 3);
    let loader = &stations[2];
    assert_eq!(
        (loader.machine, loader.at),
        (Machine::Loader, at.offset(-1, 3))
    );
    assert_eq!((loader.way, loader.grips()), (Way::Left, Some(stone)));
    assert!(!old.game.base.belts.has(at.offset(-1, 3)));
    assert!(old.game.base.belts.has(at.offset(-1, 1)));
    play(&mut old, 3000, "[]");
    let copper = item(&old, "copper");
    assert_eq!(row(&old, at.y + 3), [stone, copper, copper, copper]);
    assert!(inside(&old, rig, STASH) > 0);
    // Once is enough.
    let again = Runner::load(&old.save().unwrap()).unwrap();
    assert_eq!(again.game.base.stations.len(), 3);
}

#[test]
fn a_splitter_takes_the_place_of_a_belt_and_shares_things_out() {
    let mut runner = start();
    give(&mut runner, "splitter", 1);
    hold(&mut runner, Held::Splitter);
    let from = sky(&runner);
    line(&mut runner, from, 6, &[]);
    for y in 1..4 {
        runner.game.base.belts.lay(from.offset(3, y), Way::Down);
    }
    let noises = drag(&mut runner, Act::Dig, &[from.offset(3, 0)]);
    assert!(noises.contains(&Noise::Build));
    assert_eq!((count(&runner, "splitter"), count(&runner, "belt")), (0, 1));
    let coal = item(&runner, "coal");
    let mut ends = [0, 0];
    for _ in 0..1200 {
        runner.game.base.belts.put(from, coal);
        step(&mut runner, None);
        for (end, at) in ends.iter_mut().zip([from.offset(5, 0), from.offset(3, 3)]) {
            *end += u32::from(runner.game.base.belts.pick(at, |_| true).is_some());
        }
    }
    assert!(ends[0] > 20 && ends[0].abs_diff(ends[1]) <= 1, "{ends:?}");
}

#[test]
fn everything_on_the_belts_survives_a_save() {
    let mut runner = start();
    let from = sky(&runner);
    line(&mut runner, from, 6, &["coal", "copper"]);
    runner.game.base.belts.split(from.offset(2, 0));
    let mut sides = Sides::default();
    sides[0].rank = Rank::Last;
    sides[1].only = Filter::items([item(&runner, "coal")]);
    runner.game.set_sides(from.offset(2, 0), sides.clone());
    runner.game.base.clip = Some(Copied::Splitter(sides));
    load(&mut runner, from.offset(3, 1), Way::Down, Some("copper"));
    play(&mut runner, 20, "[]");
    let text = ron::to_string(&runner.game.base).unwrap();
    let base: Base = ron::from_str(&text).unwrap();
    assert_eq!(base, runner.game.base);
}

/// Puts a splitter on a line of belts, with a way up and one down.
fn sorter(runner: &mut Runner, at: TilePos) {
    line(runner, at.offset(-3, 0), 7, &[]);
    let belts = &mut runner.game.base.belts;
    for y in 1..4 {
        belts.lay(at.offset(0, y), Way::Down);
        belts.lay(at.offset(0, -y), Way::Up);
    }
    belts.split(at);
}

/// Follows an order as if it was clicked on.
fn click(runner: &mut Runner, order: Order) -> Vec<Noise> {
    tell(
        runner,
        &InputFrame::new(0, 0, [0, 0]).with_command(Some(order.into())),
    )
}

#[test]
fn a_click_with_an_empty_hand_opens_loaders_and_splitters() {
    let mut runner = start();
    let here = TilePos::at(runner.game.body.pos);
    let loader = load(&mut runner, here.offset(3, 0), Way::Up, None);
    let split = here.offset(0, -5);
    sorter(&mut runner, split);
    // Use is for what the robot stands at, and not for what it points at.
    point(&mut runner, here.offset(3, 0));
    assert_ne!(runner.game.nearby(), Some(loader));
    assert_eq!(runner.game.fixture(), Some(Fixture::Loader(loader)));
    step(&mut runner, Some(Act::Use));
    assert!(
        runner
            .game
            .base
            .desk
            .is_none_or(|desk| desk.station != loader)
    );
    runner.game.base.desk = None;
    // With a torch in hand a click places that.
    hold(&mut runner, Held::Torch);
    step(&mut runner, Some(Act::Dig));
    assert!(!runner.game.base.has_window());

    hold(&mut runner, Held::Nothing);
    step(&mut runner, Some(Act::Dig));
    assert_eq!(runner.game.base.desk.unwrap().station, loader);
    // A key turns it, and another is done with it.
    step(&mut runner, Some(Act::Other));
    assert_eq!(runner.game.base.stations[loader].way, Way::Right);
    // A click on another goes on to that.
    point(&mut runner, split);
    step(&mut runner, Some(Act::Dig));
    assert_eq!(
        (runner.game.base.desk, runner.game.base.sorter.map(|s| s.at)),
        (None, Some(split))
    );
    point(&mut runner, here.offset(3, 0));
    step(&mut runner, Some(Act::Dig));
    assert!(runner.game.base.sorter.is_none() && runner.game.base.desk.is_some());
    step(&mut runner, Some(Act::Use));
    assert!(!runner.game.base.has_window());
    // It closes when the splitter is gone.
    point(&mut runner, split);
    step(&mut runner, Some(Act::Dig));
    assert!(runner.game.base.sorter.is_some());
    runner.game.base.belts.take_up(split);
    step(&mut runner, None);
    assert!(!runner.game.base.has_window());
}

#[test]
fn a_loader_lets_go_when_it_is_turned() {
    let mut runner = start();
    let at = sky(&runner);
    let loader = load(&mut runner, at, Way::Up, None);
    let steel = item(&runner, "steel");
    let has = |runner: &Runner| runner.game.hold.count(steel);
    // In its window, and then with the key outside.
    for (turn, want) in [(Some(Order::Twist), 1), (None, 2)] {
        let game = &mut runner.game;
        let store = &mut game.base.stations[loader].store;
        store.put(&game.items, Stack::new(steel, 1)).unwrap();
        let way = game.base.stations[loader].way;
        if let Some(turn) = turn {
            ask(&mut runner, loader, turn);
        } else {
            runner.game.base.desk = None;
            hold(&mut runner, Held::Nothing);
            point(&mut runner, at);
            step(&mut runner, Some(Act::Other));
        }
        let station = &runner.game.base.stations[loader];
        assert!(station.way != way && station.grips().is_none(), "{want}");
        assert_eq!(has(&runner), want);
    }
}

#[test]
fn a_splitter_sorts_as_its_window_says() {
    let mut runner = start();
    let at = sky(&runner);
    sorter(&mut runner, at);
    let [coal, copper, iron] = ["coal", "copper", "iron"].map(|name| item(&runner, name));
    hold(&mut runner, Held::Nothing);
    point(&mut runner, at);
    step(&mut runner, Some(Act::Dig));
    // Up where it leads out comes first, and coal goes straight on. What is left
    // goes up, and down when there is no room.
    assert_eq!(runner.game.base.sorter.unwrap().side, Way::Up);
    for order in [
        Order::Side(Way::Right),
        Order::Name(coal),
        Order::Name(iron),
        Order::Name(iron),
        Order::Alone(true),
        Order::Side(Way::Up),
        Order::Rank(Rank::First),
        Order::Side(Way::Down),
        Order::Rank(Rank::Last),
    ] {
        assert_eq!(click(&mut runner, order), [Noise::Move], "{order:?}");
    }
    let sides = runner.game.base.sides(at).unwrap();
    assert_eq!(sides[Way::Right as usize].only, Filter::items([coal]));
    assert_eq!(
        sides.each_ref().map(|side| side.rank),
        [Rank::First, Rank::Even, Rank::Last, Rank::Even]
    );
    assert_eq!(click(&mut runner, Order::Build(0)), [Noise::Refuse]);
    // There is nothing to keep on a side that takes anything.
    assert_eq!(click(&mut runner, Order::Alone(true)), [Noise::Refuse]);
    step(&mut runner, Some(Act::Use));
    let mut turns = [coal, copper, iron].into_iter().cycle().peekable();
    let mut ends = [[0; 3]; 3];
    for _ in 0..2400 {
        turns.next_if(|&item| runner.game.base.belts.put(at.offset(-3, 0), item));
        step(&mut runner, None);
        let stops = [at.offset(3, 0), at.offset(0, -3), at.offset(0, 3)];
        for (end, stop) in ends.iter_mut().zip(stops) {
            if let Some(item) = runner.game.base.belts.pick(stop, |_| true) {
                *end.each_mut()[[coal, copper, iron]
                    .iter()
                    .position(|i| *i == item)
                    .unwrap()] += 1;
            }
        }
    }
    let [right, up, down] = ends;
    assert!(right[0] > 30 && right[1..] == [0, 0], "{ends:?}");
    assert!(up[0] == 0 && up[1] > 30 && up[2] > 30, "{ends:?}");
    assert_eq!(down, [0; 3], "nothing was clogged");
    // Any again, and all of it turns.
    step(&mut runner, Some(Act::Dig));
    click(&mut runner, Order::Side(Way::Right));
    click(&mut runner, Order::Lock(None));
    step(&mut runner, Some(Act::Other));
    let sides = runner.game.base.sides(at).unwrap();
    assert!(sides.iter().all(|side| side.only.is_empty() && !side.keeps));
    assert_eq!(sides[Way::Right as usize].rank, Rank::First);
    assert_eq!(runner.game.base.sorter.unwrap().side, Way::Down);
}

#[test]
fn a_side_for_coal_shares_it_with_one_for_anything() {
    let mut runner = start();
    let at = sky(&runner);
    sorter(&mut runner, at);
    let [coal, copper] = ["coal", "copper"].map(|name| item(&runner, name));
    let mut sides = Sides::default();
    sides[Way::Right as usize].only = Filter::items([coal]);
    sides[Way::Down as usize].rank = Rank::Never;
    assert!(runner.game.set_sides(at, sides));
    // They come in step with the two ways out.
    let mut turns = [coal, copper].into_iter().cycle().peekable();
    let mut ends = [[0_u32; 2]; 2];
    // First both ends take all that comes, and then the right one is full.
    for full in [false, true] {
        let before = ends;
        for _ in 0..1600 {
            turns.next_if(|&item| runner.game.base.belts.put(at.offset(-3, 0), item));
            step(&mut runner, None);
            let stops = [at.offset(3, 0), at.offset(0, -3)];
            for (i, stop) in stops.into_iter().enumerate().skip(usize::from(full)) {
                if let Some(item) = runner.game.base.belts.pick(stop, |_| true) {
                    ends[i][usize::from(item == copper)] += 1;
                }
            }
        }
        let [right, up] = [0, 1].map(|i| [0, 1].map(|j| ends[i][j] - before[i][j]));
        let [half, all] = if full { [0, 45] } else { [22, 22] };
        assert_eq!(right[1], 0, "{right:?} {up:?}");
        assert!(
            right[0] >= half && up[0] >= all && up[1] >= 45,
            "{right:?} {up:?}"
        );
        assert!(full || right[0].abs_diff(up[0]) <= 1, "{right:?} {up:?}");
    }
}

#[test]
fn a_splitter_leaves_a_line_beside_it_alone() {
    let mut runner = start();
    let at = sky(&runner);
    sorter(&mut runner, at);
    // Another line runs up past its right side.
    let coal = item(&runner, "coal");
    let beside = at.offset(1, 0);
    let past = |runner: &mut Runner| {
        let mut on = 0;
        for _ in 0..300 {
            runner.game.base.belts.put(at.offset(-3, 0), coal);
            step(runner, None);
            on += u32::from(runner.game.base.belts.pick(beside, |_| true).is_some());
        }
        on
    };
    runner.game.base.belts.take_up(beside);
    for y in -1..=1 {
        assert!(runner.game.base.belts.lay(at.offset(1, y), Way::Up));
    }
    assert!(past(&mut runner) > 0);

    hold(&mut runner, Held::Nothing);
    point(&mut runner, at);
    step(&mut runner, Some(Act::Dig));
    for order in [Order::Side(Way::Right), Order::Rank(Rank::Never)] {
        assert_eq!(click(&mut runner, order), [Noise::Move], "{order:?}");
    }
    past(&mut runner);
    assert_eq!(past(&mut runner), 0);
    // It stays that way in a save, and opens again.
    let sides = runner.game.base.sides(at).unwrap();
    let text = ron::to_string(&sides).unwrap();
    assert_eq!(ron::from_str::<Sides>(&text).unwrap(), sides);
    click(&mut runner, Order::Rank(Rank::Even));
    assert!(past(&mut runner) > 0);
}

#[test]
fn settings_go_from_one_to_another() {
    let mut runner = start();
    let at = sky(&runner);
    let (first, second, third) = (at.offset(-6, 0), at, at.offset(6, 0));
    for at in [first, second] {
        sorter(&mut runner, at);
    }
    let coal = item(&runner, "coal");
    let mut sides: Sides = Default::default();
    sides[Way::Right as usize] = Sort {
        rank: Rank::First,
        only: Filter::items([coal]),
        keeps: true,
    };
    runner.game.set_sides(first, sides.clone());
    let set = |runner: &Runner, at| runner.game.base.sides(at);

    // There is nothing to paste yet, nor to copy here.
    hold(&mut runner, Held::Nothing);
    point(&mut runner, second);
    assert_eq!(step(&mut runner, Some(Act::Paste)), [Noise::Refuse]);
    point(&mut runner, at.offset(0, -6));
    assert_eq!(step(&mut runner, Some(Act::Copy)), [Noise::Refuse]);

    // Without a splitter in the hold the hand stays as it is.
    point(&mut runner, first);
    assert_eq!(step(&mut runner, Some(Act::Copy)), [Noise::Move]);
    assert_eq!(
        (KIT[runner.game.held].1, runner.game.base.stamps),
        (Held::Nothing, false)
    );
    point(&mut runner, second);
    assert_eq!(step(&mut runner, Some(Act::Paste)), [Noise::Move]);
    assert_eq!(set(&runner, second), Some(sides.clone()));

    // With one it is in hand, and gets them too. It turns on the way.
    give(&mut runner, "splitter", 2);
    point(&mut runner, first);
    step(&mut runner, Some(Act::Copy));
    assert_eq!(
        (KIT[runner.game.held].1, runner.game.base.stamps),
        (Held::Splitter, true)
    );
    point(&mut runner, third);
    step(&mut runner, Some(Act::Other));
    step(&mut runner, Some(Act::Dig));
    sides.rotate_right(1);
    assert_eq!(set(&runner, third), Some(sides.clone()));
    // One that is taken in hand by itself is a plain one.
    let bar = runner.game.bar();
    let place = bar.iter().position(|&i| i == runner.game.held).unwrap();
    click(&mut runner, Order::Hand(place));
    click(&mut runner, Order::Hand(place));
    assert_eq!(KIT[runner.game.held].1, Held::Splitter);
    point(&mut runner, third.offset(0, 2));
    step(&mut runner, None);
    step(&mut runner, Some(Act::Dig));
    assert_eq!(set(&runner, third.offset(0, 2)), Some(Sides::default()));

    // Loaders have theirs, which don't go on splitters.
    let from = load(&mut runner, at.offset(-2, -5), Way::Left, Some("copper"));
    let tos = [0, 1, 2].map(|x| load(&mut runner, at.offset(x, -5), Way::Up, None));
    give(&mut runner, "loader", 1);
    point(&mut runner, at.offset(-2, -5));
    step(&mut runner, Some(Act::Copy));
    assert_eq!(KIT[runner.game.held].1, Held::Machine(Machine::Loader));
    point(&mut runner, second);
    assert_eq!(step(&mut runner, Some(Act::Paste)), [Noise::Refuse]);
    // The key held down goes over all of a row.
    let row: Vec<_> = (0..3).map(|x| at.offset(x, -5)).collect();
    let noises = drag(&mut runner, Act::Paste, &row);
    assert_eq!(noises, [Noise::Move; 3]);
    let game = &runner.game;
    let picks = |station: usize| game.base.stations[station].filter();
    assert!(
        tos.iter()
            .all(|&to| picks(to) == picks(from) && !picks(to).is_empty())
    );
    assert_eq!(
        game.base.stations[tos[0]].way,
        Way::Up,
        "which way stays its own"
    );
    point(&mut runner, at.offset(4, -5));
    step(&mut runner, Some(Act::Dig));
    let game = &runner.game;
    let new = game.base.stations.last().unwrap();
    assert_eq!((new.at, new.way), (at.offset(4, -5), Way::Left));
    assert_eq!(new.filter(), Filter::items([item(&runner, "copper")]));
}
