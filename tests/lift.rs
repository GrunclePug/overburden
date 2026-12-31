//! Winches: placing them, riding their cars and making them longer.

use overburden::base::{LANDING, Machine, Order, Station};
use overburden::game::{Act, KIT, Mine, Noise};
use overburden::lift::Trip;
use overburden::world::SURFACE;
use oxel_core::{Command, InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Body, Kind, TilePos};

type Runner = SimRunner<Mine>;

/// Plays `ticks` ticks of input and returns the noises made.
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

fn hold(runner: &mut Runner, act: &str, ticks: u64) -> Vec<Noise> {
    let last = ticks - 1;
    play(
        runner,
        ticks,
        &format!("[(from: 0, to: {last}, hold: [{act}])]"),
    )
}

fn press(runner: &mut Runner, act: &str) -> Vec<Noise> {
    play(runner, 2, &format!("[(from: 0, to: 0, press: [{act}])]"))
}

fn ask(runner: &mut Runner, order: Order) -> Vec<Noise> {
    let Command { kind, a, b } = order.into();
    let command = format!("Some((kind: {kind}, a: {a}, b: {b}))");
    let segments = format!("[(from: 0, to: 0, command: {command})]");
    play(runner, 2, &segments)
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

/// Clears `wide` by `deep` tiles from `at` down.
fn dig(runner: &mut Runner, at: TilePos, wide: i32, deep: i32) {
    for y in 0..deep {
        for x in 0..wide {
            runner.game.grid.set_front(at.offset(x, y), Kind::AIR);
        }
    }
}

/// Puts the robot's feet in the middle of the top edge of a tile.
fn stand(runner: &mut Runner, at: TilePos) {
    let feet = DVec2::new(f64::from(at.x) + 0.5, f64::from(at.y) - 0.01);
    runner.game.body = Body::standing(feet, DVec2::new(1.25, 2.4));
    play(runner, 20, "[]");
}

/// Flat ground beside the pod, 20 tiles wide: its first tile below the grass.
fn field(runner: &mut Runner) -> TilePos {
    let pod = runner.game.base.stations[0].at.offset(10, 7);
    let stone = runner.game.tiles.find("stone").unwrap();
    dig(runner, pod.offset(0, -12), 20, 12);
    for x in 0..20 {
        for y in 0..60 {
            runner.game.grid.set_front(pod.offset(x, y), stone);
        }
    }
    pod
}

/// A game with a winch over a shaft `deep` tiles deep and the robot in its car
/// at the top.
fn riding(deep: i32) -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    let ground = field(&mut runner);
    dig(&mut runner, ground.offset(5, 0), 2, deep);
    let winch = Station::winch(ground.offset(4, -5), &runner.game.lengths);
    runner.game.base.stations.push(winch);
    let middle = f64::from(ground.x) + 6.0;
    let feet = DVec2::new(middle, f64::from(ground.y) - 0.01);
    runner.game.body = Body::standing(feet, DVec2::new(1.25, 2.4));
    play(&mut runner, 10, "[]");
    assert_eq!(runner.game.base.riding, Some(1));
    runner
}

fn car(runner: &Runner) -> f64 {
    runner.game.base.stations[1].lift.unwrap().y
}

/// How far the robot's feet are from the car's floor.
fn off(runner: &Runner) -> f64 {
    let floor = runner.game.base.stations[1].car(1.0).unwrap();
    runner.game.body.feet().y - floor.y
}

#[test]
fn a_winch_goes_over_the_shaft_that_is_pointed_at() {
    // How wide the shaft is, what the pointer is off by, and where the winch
    // goes from the shaft's left edge.
    for (wide, off, left) in [(2, 0, -1), (2, 1, -1), (3, 1, -1), (4, 2, 0), (1, 0, -2)] {
        let mut runner = Runner::new(7).unwrap();
        play(&mut runner, u64::from(LANDING), "[]");
        let ground = field(&mut runner);
        dig(&mut runner, ground.offset(6, 0), wide, 30);
        stand(&mut runner, ground.offset(3, 0));
        give(&mut runner, "winch", 1);
        runner.game.held = KIT.iter().position(|(name, _)| *name == "Winch").unwrap();
        let to = ground.offset(6 + off, 0).center() - runner.game.body.pos;
        runner.game.aim.x = (to.x * 16.0) as i32;
        runner.game.aim.y = (to.y * 16.0) as i32;
        let (at, fits) = runner.game.site(Machine::Winch);
        assert!(fits, "over {wide} tiles");
        assert_eq!(press(&mut runner, "Dig"), [Noise::Build]);
        assert_eq!(count(&runner, "winch"), 0);
        let winch = &runner.game.base.stations[1];
        assert_eq!(winch.at, at);
        assert_eq!(at, ground.offset(6 + left, -5), "over {wide} tiles");
        // It stands on something, whatever the shaft's mouth was like.
        for x in [0, 3] {
            let leg = at.offset(x, 5);
            assert!(runner.game.grid.solid(&runner.game.tiles, leg));
            assert!(runner.game.holds_up(leg));
        }
        assert!(!runner.game.holds_up(at.offset(1, 5)), "the shaft is open");
        if wide > 1 {
            assert_eq!(runner.game.bottom(winch), 30);
        }
    }
}

#[test]
fn the_car_goes_where_the_robot_drives_it() {
    let mut runner = riding(30);
    let start = runner.game.body.pos;
    // It takes the robot along, all the way down and no farther.
    for _ in 0..60 {
        hold(&mut runner, "Down", 1);
        assert_eq!(off(&runner), 0.0, "at {}", car(&runner));
    }
    assert!((7.0..14.0).contains(&car(&runner)), "{}", car(&runner));
    // Let go of, it stops at a whole tile.
    let noises = play(&mut runner, 60, "[]");
    assert_eq!(noises, [Noise::Stop]);
    assert_eq!(car(&runner).fract(), 0.0);
    // Nobody jumps or drives out of a car on its way.
    let segments = "[(from: 0, to: 399, hold: [Down, Right], press: [Jump])]";
    let noises = play(&mut runner, 400, segments);
    assert_eq!(noises, [Noise::Stop]);
    assert_eq!((car(&runner), off(&runner)), (30.0, 0.0));
    assert_eq!(runner.game.base.riding, Some(1));
    let noises = hold(&mut runner, "Up", 400);
    assert_eq!(noises, [Noise::Stop]);
    assert_eq!((car(&runner), runner.game.body.pos.y), (0.0, start.y));
    assert_eq!(runner.game.power, 1.0, "it is free");
}

#[test]
fn a_tunnel_leads_out_of_the_shaft() {
    let mut runner = riding(30);
    let shaft = runner.game.base.stations[1].at.offset(1, 5);
    dig(&mut runner, shaft.offset(2, 11), 10, 3);
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    assert_eq!(ask(&mut runner, Order::Go(14)), [Noise::Move]);
    ask(&mut runner, Order::Close);
    play(&mut runner, 200, "[]");
    assert_eq!((car(&runner), off(&runner)), (14.0, 0.0));
    hold(&mut runner, "Right", 40);
    assert_eq!(runner.game.base.riding, None);
    assert!(runner.game.body.pos.x > f64::from(shaft.x) + 4.0);
    assert!(runner.game.body.grounded);

    // Sent away and called back from there. The way up is not through rock.
    runner.game.base.stations[1].lift.as_mut().unwrap().to = Some(0.0);
    play(&mut runner, 200, "[]");
    assert_eq!(car(&runner), 0.0);
    assert_eq!(runner.game.nearby(), None);
    hold(&mut runner, "Left", 22);
    play(&mut runner, 20, "[]");
    assert_eq!(runner.game.callable(), Some(1));
    assert_eq!(runner.game.trip(1), Some(Trip::Here(14)));
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    let noises = play(&mut runner, 200, "[]");
    assert_eq!(noises, [Noise::Stop]);
    assert_eq!(car(&runner), 14.0);
    // Now the same key opens its window.
    assert_eq!(runner.game.callable(), None);
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
}

#[test]
fn a_robot_half_way_out_of_the_car_is_taken_in_before_it_goes() {
    let mut runner = riding(30);
    let shaft = runner.game.base.stations[1].at.offset(1, 5);
    dig(&mut runner, shaft.offset(2, 11), 10, 3);
    hold(&mut runner, "Down", 30);
    ask(&mut runner, Order::Go(14));
    runner.game.base.stations[1].lift.as_mut().unwrap().to = Some(14.0);
    play(&mut runner, 200, "[]");
    runner.game.body.pos.x = f64::from(shaft.x) + 1.9;
    play(&mut runner, 2, "[]");
    assert_eq!(runner.game.base.riding, Some(1));
    hold(&mut runner, "Down", 200);
    assert_eq!((car(&runner), off(&runner)), (30.0, 0.0));
}

#[test]
fn a_car_goes_as_deep_as_its_shaft_is_dug() {
    let mut runner = riding(30);
    let shaft = runner.game.base.stations[1].at.offset(1, 5);
    let stone = runner.game.tiles.find("stone").unwrap();
    runner.game.grid.set_front(shaft.offset(1, 20), stone);
    let bottom = |runner: &Runner| {
        let winch = &runner.game.base.stations[1];
        (runner.game.bottom(winch), runner.game.blocked(winch))
    };
    assert_eq!(bottom(&runner), (20, true));
    hold(&mut runner, "Down", 200);
    assert_eq!(car(&runner), 20.0);
    dig(&mut runner, shaft, 2, 55);
    assert_eq!(bottom(&runner), (40, false), "that is all its cable");
    hold(&mut runner, "Down", 200);
    assert_eq!((car(&runner), off(&runner)), (40.0, 0.0));
}

#[test]
fn putting_materials_in_makes_it_longer() {
    let mut runner = riding(58);
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    assert_eq!(press(&mut runner, "Use"), [Noise::Refuse], "nothing to add");
    let next = runner.game.next_length(&runner.game.base.stations[1]);
    let takes = next.unwrap().takes.clone();
    let names = takes
        .iter()
        .map(|&(item, n)| (&*runner.game.items.get(item).unwrap().name, n));
    assert_eq!(
        names.collect::<Vec<_>>(),
        [("copper_bar", 12), ("brick", 10)]
    );
    give(&mut runner, "copper_bar", 20);
    give(&mut runner, "brick", 4);
    give(&mut runner, "dirt", 7);
    // It takes what it needs and no more, and gives it back.
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    let left = ["copper_bar", "brick", "dirt"].map(|name| count(&runner, name));
    assert_eq!(left, [8, 0, 7]);
    let bar = item(&runner, "copper_bar");
    assert_eq!(ask(&mut runner, Order::Take(bar, u32::MAX)), [Noise::Move]);
    assert_eq!(count(&runner, "copper_bar"), 20);
    assert_eq!(ask(&mut runner, Order::Put(bar)), [Noise::Move]);
    give(&mut runner, "brick", 9);
    assert_eq!(press(&mut runner, "Use"), [Noise::Extend]);
    assert_eq!(count(&runner, "brick"), 3);
    let winch = &runner.game.base.stations[1];
    assert_eq!(runner.game.length(winch).unwrap().reach, 80);
    assert_eq!(runner.game.bottom(winch), 58);
    assert!(winch.store.is_empty());

    // The rest of the way, until there is no more.
    for _ in 0..4 {
        let next = runner.game.next_length(&runner.game.base.stations[1]);
        let store = next.unwrap().takes.clone();
        let game = &mut runner.game;
        for (item, n) in store {
            let stack = Stack::new(item, n);
            let _ = game.base.stations[1].store.put_some(&game.items, stack);
        }
        // One order looks at what is in.
        give(&mut runner, "dirt", 1);
        ask(&mut runner, Order::PutAll);
    }
    let winch = &runner.game.base.stations[1];
    assert_eq!(runner.game.next_length(winch), None);
    assert!(winch.store.slots().is_empty());
}

#[test]
fn a_winch_gives_back_all_that_went_into_it() {
    let mut runner = riding(30);
    give(&mut runner, "copper_bar", 14);
    give(&mut runner, "brick", 10);
    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Use"), [Noise::Extend]);
    press(&mut runner, "Use");
    assert_eq!(count(&runner, "copper_bar"), 0);
    assert_eq!(
        ask(&mut runner, Order::PackUp),
        [Noise::Refuse],
        "from inside"
    );
    hold(&mut runner, "Left", 25);
    if runner.game.base.desk.is_none() {
        press(&mut runner, "Use");
    }
    assert_eq!(runner.game.base.riding, None);
    assert_eq!(ask(&mut runner, Order::PackUp), [Noise::Build]);
    let back = ["winch", "copper_bar", "brick"].map(|name| count(&runner, name));
    assert_eq!(back, [1, 14, 10]);
    assert_eq!(runner.game.base.stations.len(), 1);
}

#[test]
fn stops_are_where_the_layers_begin() {
    let mut runner = riding(30);
    let winch = &runner.game.base.stations[1];
    let foot = winch.at.y + 5;
    let stops = runner.game.stops(winch);
    let layers: Vec<_> = stops.iter().map(|stop| (stop.layer, stop.open)).collect();
    let stone = u32::try_from(SURFACE + runner.game.strata[1].from - foot).unwrap();
    assert!(stone < 40, "{stone}");
    let deep = [(Some(2), false), (Some(3), false)];
    let near = (Some(1), stone <= 30);
    let mut want = vec![(None, true)];
    if stone < 30 {
        want.extend([near, (None, true)]);
    } else {
        want.extend([(None, true), near]);
    }
    want.extend(deep);
    assert_eq!(layers, want);
    assert_eq!(stops[0].depth, 0);
    assert!(stops.is_sorted_by_key(|stop| stop.to));
    // A longer shaft, and it stops at the layer and at the end.
    let shaft = runner.game.base.stations[1].at.offset(1, 5);
    dig(&mut runner, shaft, 2, 39);
    let winch = &runner.game.base.stations[1];
    let stops = runner.game.stops(winch);
    assert_eq!((stops[1].to, stops[1].layer), (stone, Some(1)));
    assert_eq!(stops[1].depth, runner.game.strata[1].from);
    assert_eq!((stops[2].to, stops[2].layer), (39, None));
}

#[test]
fn a_ride_goes_on_after_loading() {
    let mut runner = riding(30);
    hold(&mut runner, "Down", 40);
    let mut again = Runner::load(&runner.save().unwrap()).unwrap();
    for runner in [&mut runner, &mut again] {
        hold(runner, "Down", 20);
        play(runner, 60, "[]");
    }
    assert_eq!(runner.dump().unwrap(), again.dump().unwrap());
    assert_eq!(again.game.base.riding, Some(1));
}
