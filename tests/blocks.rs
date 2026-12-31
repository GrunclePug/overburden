//! Building with blocks out of the hold, without a window.

use overburden::base::{Desk, LANDING, Machine, Order, Page, Station};
use overburden::game::{Act, Held, KIT, Mine, Noise};
use oxel_core::{InputFrame, InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::{Aim, Kind, TilePos, Way};

type Runner = SimRunner<Mine>;

/// A new game with the robot on flat ground beside its pod, and that ground's
/// first free tile to the robot's right.
fn start() -> (Runner, TilePos) {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING));
    let game = &mut runner.game;
    let pod = game.base.stations[0].at;
    let stone = game.tiles.find("stone").unwrap();
    for (x, y) in (-4..40).flat_map(|x| (-12..12).map(move |y| (x, y))) {
        let kind = if y < 7 { Kind::AIR } else { stone };
        game.grid.set_front(pod.offset(x, y), kind);
    }
    game.body.pos.x = f64::from(pod.x) + 12.5;
    play(&mut runner, 60);
    (runner, pod.offset(14, 6))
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

fn give(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
}

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
}

fn front(runner: &Runner, at: TilePos) -> String {
    let kind = runner.game.grid.get(at).unwrap().front;
    runner.game.tiles.get(kind).name.clone()
}

fn noises(runner: &Runner) -> Vec<Noise> {
    runner.game.events.iter().map(|event| event.noise).collect()
}

/// Clicks on an item in the hold.
fn click(runner: &mut Runner, name: &str) -> Vec<Noise> {
    let order = Order::Wield(item(runner, name));
    let frame = InputFrame::default().with_command(Some(order.into()));
    runner.step(&frame).unwrap();
    noises(runner)
}

/// Holds the button down while the pointer goes over these tiles.
fn drag(runner: &mut Runner, act: Act, over: &[TilePos]) -> Vec<Noise> {
    let bit = 1 << act as u64;
    let mut heard = Vec::new();
    for (tick, at) in over.iter().enumerate() {
        runner.game.aim = Aim::from_offset(at.center() - runner.game.body.pos);
        let pressed = if tick == 0 { bit } else { 0 };
        let frame = InputFrame::new(bit, pressed, [0, 0]);
        runner.step(&frame).unwrap();
        heard.extend(noises(runner));
    }
    runner.step(&InputFrame::default()).unwrap();
    heard
}

#[test]
fn a_click_on_the_hold_takes_in_hand_what_can_be_put_down() {
    let (mut runner, _) = start();
    for name in ["stone", "brick", "belt", "furnace", "iron_bar"] {
        give(&mut runner, name, 2);
    }
    for (name, held) in [
        ("stone", Held::Block),
        ("belt", Held::Belt(0)),
        ("furnace", Held::Machine(Machine::Furnace)),
        ("brick", Held::Block),
    ] {
        assert_eq!(click(&mut runner, name), [Noise::Move]);
        assert_eq!(KIT[runner.game.held].1, held, "{name}");
    }
    assert_eq!(runner.game.block(), item(&runner, "brick"));
    // Bars are nothing to build with, and there is no dirt.
    for name in ["iron_bar", "dirt"] {
        assert_eq!(click(&mut runner, name), [Noise::Refuse], "{name}");
        assert_eq!(runner.game.block(), item(&runner, "brick"));
    }
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(again.game.base, runner.game.base);
    assert_eq!(again.game.held, runner.game.held);

    // The toolbar does the same by its places, with one that stays for blocks.
    for (at, held) in [(0, "Pickaxe"), (2, "Wrench"), (4, "Block"), (5, "Conveyor")] {
        let frame = InputFrame::default().with_command(Some(Order::Hand(at).into()));
        runner.step(&frame).unwrap();
        assert_eq!(KIT[runner.game.held].0, held);
    }
}

#[test]
fn blocks_are_placed_along_a_stroke_and_dug_up_again() {
    let (mut runner, at) = start();
    give(&mut runner, "dirt", 4);
    give(&mut runner, "brick", 3);
    click(&mut runner, "dirt");
    // Only what is next to something holds.
    let far = at.offset(1, -3);
    assert_eq!(drag(&mut runner, Act::Dig, &[far]), [Noise::Refuse]);
    assert_eq!(
        (front(&runner, far), count(&runner, "dirt")),
        ("air".into(), 4)
    );

    // The pointer skips a tile, and the stroke doesn't.
    drag(&mut runner, Act::Dig, &[at, at.offset(2, 0)]);
    for x in 0..3 {
        assert_eq!(front(&runner, at.offset(x, 0)), "dirt", "{x}");
    }
    assert_eq!(count(&runner, "dirt"), 1);

    // The last one goes, and blocks stay in hand: a tool would dig them up.
    let up = [at.offset(0, -1), at.offset(0, -2), at.offset(0, -2)];
    let heard = drag(&mut runner, Act::Dig, &up);
    assert!(heard.contains(&Noise::Refuse));
    assert_eq!(front(&runner, up[0]), "dirt");
    assert_eq!(front(&runner, up[1]), "air");
    assert_eq!(KIT[runner.game.held].1, Held::Block);
    assert_eq!(count(&runner, "dirt"), 0);

    // Bricks come back as bricks.
    click(&mut runner, "brick");
    drag(&mut runner, Act::Dig, &[up[1]]);
    assert_eq!(
        (front(&runner, up[1]).as_str(), count(&runner, "brick")),
        ("brick", 2)
    );
    runner.game.held = 0;
    drag(&mut runner, Act::Dig, &[up[1]; 90]);
    play(&mut runner, 60);
    assert_eq!(
        (front(&runner, up[1]).as_str(), count(&runner, "brick")),
        ("air", 3)
    );
}

#[test]
fn blocks_go_nowhere_that_something_is() {
    let (mut runner, at) = start();
    give(&mut runner, "dirt", 20);
    click(&mut runner, "dirt");
    let game = &mut runner.game;
    let feet = TilePos::at(game.body.feet() - oxel_tiles::glam::DVec2::new(0.0, 0.5));
    game.base.belts.lay(at.offset(1, 0), Way::Right);
    let post = Station::new(Machine::Post, at.offset(2, -2), &game.items, &game.recipes);
    game.base.stations.push(post);
    for (place, what) in [
        (feet, "the robot"),
        (feet.offset(0, -1), "the robot"),
        (at.offset(1, 0), "a conveyor"),
        (at.offset(2, 0), "a machine"),
    ] {
        assert_eq!(
            drag(&mut runner, Act::Dig, &[place]),
            [Noise::Refuse],
            "{what}"
        );
        assert_eq!(front(&runner, place), "air", "{what}");
    }
    // Beyond its reach nothing happens at all.
    assert_eq!(drag(&mut runner, Act::Dig, &[at.offset(17, 0)]), []);
    assert_eq!(count(&runner, "dirt"), 20);
    drag(&mut runner, Act::Dig, &[at]);
    assert_eq!(count(&runner, "dirt"), 19);
}

#[test]
fn an_elevator_keeps_the_way_to_its_car_clear() {
    let (mut runner, at) = start();
    give(&mut runner, "dirt", 20);
    click(&mut runner, "dirt");
    let game = &mut runner.game;
    let winch = Station::winch(at.offset(0, -4), &game.lengths);
    game.base.stations.push(winch);
    for (x, y) in (1..3).flat_map(|x| (1..5).map(move |y| (x, y))) {
        game.grid.set_front(at.offset(x, y), Kind::AIR);
    }
    let lift = game.base.stations[1].lift.as_mut().unwrap();
    (lift.y, lift.prev) = (2.0, 2.0);
    let [above, below] = [at.offset(1, 2), at.offset(1, 3)];
    assert_eq!(drag(&mut runner, Act::Dig, &[above]), [Noise::Refuse]);
    assert_eq!(drag(&mut runner, Act::Dig, &[below]), [Noise::Place]);
    let winch = &runner.game.base.stations[1];
    assert_eq!(runner.game.bottom(winch), 2, "its way ends there now");
}

#[test]
fn the_ground_under_a_machine_is_dug_from_beside_it() {
    let (mut runner, at) = start();
    let game = &mut runner.game;
    let feet = TilePos::at(game.body.feet() - oxel_tiles::glam::DVec2::new(0.0, 0.5));
    let place = feet.offset(1, -2);
    let furnace = Station::new(Machine::Furnace, place, &game.items, &game.recipes);
    game.base.stations.push(furnace);
    let [edge, middle] = [place.offset(0, 3), place.offset(1, 3)];
    assert_eq!(middle.y, at.y + 1);
    drag(&mut runner, Act::Dig, &[edge; 120]);
    assert_eq!(front(&runner, edge), "stone", "it stands on that");
    drag(&mut runner, Act::Dig, &[middle; 120]);
    assert_eq!(front(&runner, middle), "air");
    assert_eq!(
        front(&runner, feet.offset(0, 1)),
        "stone",
        "and nothing else"
    );
}

#[test]
fn precise_digging_takes_only_the_tile_under_the_pointer() {
    let (mut runner, at) = start();
    let feet = TilePos::at(runner.game.body.feet() - oxel_tiles::glam::DVec2::new(0.0, 0.5));
    assert_eq!(at.y, feet.y);
    let press = |runner: &mut Runner| {
        let bit = 1 << Act::Precise as u64;
        runner.step(&InputFrame::new(bit, bit, [0, 0])).unwrap();
    };
    // Down in the ground, with more of it all around.
    let deep = feet.offset(2, 3);
    let dug = |runner: &Runner| {
        let tiles = (-5..8).flat_map(|x| (1..6).map(move |y| feet.offset(x, y)));
        tiles
            .filter(|&pos| front(runner, pos) == "air")
            .collect::<Vec<_>>()
    };
    press(&mut runner);
    assert!(runner.game.base.precise);
    drag(&mut runner, Act::Dig, &[deep; 200]);
    assert_eq!(dug(&runner), [deep]);
    // Along with the pointer, and never anything beside its way.
    let next = deep.offset(1, 0);
    drag(&mut runner, Act::Dig, &[next; 200]);
    assert_eq!(dug(&runner), [deep, next]);
    let far = feet.offset(20, 1);
    drag(&mut runner, Act::Dig, &[far; 100]);
    assert_eq!(dug(&runner), [deep, next], "it is out of reach");

    // The other way it digs what is in the way there.
    press(&mut runner);
    drag(&mut runner, Act::Dig, &[feet.offset(0, 5); 90]);
    assert_eq!(front(&runner, feet.offset(0, 1)), "air");
}

#[test]
fn a_key_hides_labels_and_a_save_keeps_that() {
    let (mut runner, _) = start();
    let press = |runner: &mut Runner| {
        let bit = 1 << Act::Page as u64;
        runner.step(&InputFrame::new(bit, bit, [0, 0])).unwrap();
        runner.step(&InputFrame::default()).unwrap();
    };
    assert!(!runner.game.base.unlabelled);
    press(&mut runner);
    assert!(runner.game.base.unlabelled);
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    assert!(runner.game.base.unlabelled);
    // In the pod's window the same key turns the page.
    let pod = runner.game.base.stations[0].middle();
    runner.game.body.pos = pod;
    runner.game.base.desk = Some(Desk {
        station: 0,
        page: Page::Sell,
        plan: 0,
    });
    press(&mut runner);
    assert_eq!(runner.game.base.desk.unwrap().page, Page::Store);
    assert!(runner.game.base.unlabelled);
    runner.game.base.desk = None;
    press(&mut runner);
    assert!(!runner.game.base.unlabelled);
}

#[test]
fn a_key_hides_the_interface_until_the_next_game() {
    let (mut runner, _) = start();
    let press = |runner: &mut Runner| {
        let bit = 1 << Act::Hide as u64;
        runner.step(&InputFrame::new(bit, bit, [0, 0])).unwrap();
        runner.step(&InputFrame::default()).unwrap();
    };
    let close = |runner: &mut Runner| {
        let mut frame = InputFrame::default();
        frame.command = Some(Order::Close.into());
        runner.step(&frame).unwrap();
    };
    press(&mut runner);
    assert!(runner.game.is_plain());
    let loaded = Runner::load(&runner.save().unwrap()).unwrap();
    assert!(
        !loaded.game.is_plain(),
        "nobody starts without an interface"
    );
    // A window shows all the same, and the key does nothing there.
    runner.game.body.pos = runner.game.base.stations[0].middle();
    runner.game.base.desk = Some(Desk {
        station: 0,
        page: Page::Sell,
        plan: 0,
    });
    assert!(!runner.game.is_plain());
    press(&mut runner);
    close(&mut runner);
    assert!(runner.game.base.desk.is_none() && runner.game.is_plain());
    // Escape brings the interface back like the key does.
    close(&mut runner);
    assert!(!runner.game.is_plain());
    press(&mut runner);
    press(&mut runner);
    assert!(!runner.game.is_plain());
}
