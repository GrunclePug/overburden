//! The rules, without a window.

use overburden::base::{FLIGHT, FUEL, IN, LANDING, Machine, Order, Page, Station};
use overburden::game::{Act, EMPTY, Held, KIT, Mine, Noise, TOOLS};
use overburden::heads::{self, HEADS};
use overburden::items::{Group, Product, Section};
use overburden::trouble::Trouble;
use oxel_core::{Command, InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Stack};
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Body, Kind, TilePos};

type Runner = SimRunner<Mine>;

/// A new game with the robot on the ground, a little way from its pod, and
/// with every tool.
fn start() -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    runner.game.tools = [true; TOOLS];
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
        "[(from: 0, to: 0, press: [Drill]), (from: 1, to: 59, hold: [Dig])]",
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

/// A save as version 2 wrote it: no pod, and pieces counted by kind of tile.
fn before_the_pod(runner: &Runner) -> String {
    let text = runner.save().unwrap();
    let cut = |text: String, name: &str, new: &str| {
        let from = text.find(&format!("(\"{name}\",")).unwrap();
        let to = text[from..]
            .find("),\n")
            .map_or(text.len(), |to| from + to + 3);
        format!("{}{new}{}", &text[..from], &text[to..])
    };
    let text = cut(text, "items", "");
    let text = cut(text, "base", "");
    let text = cut(text, "tools", "");
    let text = cut(text, "heads", "");
    let text = cut(text, "studied", "");
    let text = cut(text, "charges", "");
    let kind = |name: &str| runner.game.tiles.find(name).unwrap().0;
    let [dirt, gold] = ["dirt", "gold"].map(kind);
    let hold = format!("(\"hold\", {{({dirt}): 54, ({gold}): 2}}),\n");
    cut(text, "hold", &hold).replace("version: 7", "version: 2")
}

#[test]
fn a_world_from_before_the_pod_gets_one() {
    let runner = start();
    let old = Runner::load(&before_the_pod(&runner)).unwrap();
    let count = |name: &str| old.game.hold.count(item(&old, name));
    assert_eq!((count("dirt"), count("gold")), (54, 2));
    assert_eq!(old.game.kg(), 70);
    assert_eq!(old.game.body, runner.game.body);
    assert!(!old.game.landing());
    assert_eq!(old.game.tools, [true; TOOLS]);
    assert_eq!(old.game.base.stations, runner.game.base.stations);
}

#[test]
fn a_world_from_before_the_winches_loads() {
    let runner = start();
    let mut text = runner.save().unwrap();
    // What version 3 wrote, which didn't count what machines make.
    let (from, to) = (
        text.find(", flow: (").unwrap(),
        text.find(", overview: ").unwrap(),
    );
    text.replace_range(from..to, "");
    for (new, old) in [
        ("version: 7", "version: 3"),
        ("(\"heads\", [\"plain\", \"plain\", \"plain\"]),", ""),
        ("(\"charges\", []),", ""),
        ("(\"studied\", []),", ""),
        (", lift: None, way: Right)", ")"),
        (", sorter: None", ""),
        (
            ", riding: None, keeps: {}, belts: [], way: Right, block: None, precise: false, \
             sorts: {}, ducts: [], clip: None, stamps: false, overview: false)",
            ")",
        ),
    ] {
        assert!(text.contains(new), "{new}");
        text = text.replace(new, old);
    }
    let mut old = Runner::load(&text).unwrap();
    old.game.base.flow = runner.game.base.flow.clone();
    assert_eq!(old.game.base, runner.game.base);
}

#[test]
fn a_world_from_before_the_treads_loads_without_its_ladders() {
    let mut runner = start();
    runner.game.held = 4;
    let spot = TilePos::at(runner.game.body.pos).offset(3, 0);
    let torch = runner.game.tiles.find("torch").unwrap();
    runner.game.grid.set_front(spot, torch);
    // What version 1 wrote, with a ladder where the torch is.
    let mut text = before_the_pod(&runner);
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
    // It goes on over the edge, and downhill from there.
    let out = |runner: &mut Runner| {
        play(runner, 10, "[(from: 0, to: 9, hold: [Right])]");
        runner.game.body.feet().y <= top
    };
    assert!((0..16).any(|_| out(&mut runner)), "over the top");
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
    let room = runner.game.capacity();
    give(&mut runner, "dirt", room);
    assert_eq!(runner.game.kg(), room, "a piece of dirt weighs a kilogram");
    bury(&mut runner, "gold");
    let dig = "[(from: 0, to: 0, look: (-32, 64), press: [Drill]), (from: 1, to: 29, hold: [Dig])]";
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
fn the_last_piece_goes_in_as_long_as_there_is_any_room() {
    let mut runner = start();
    let gold = item(&runner, "gold");
    let most = runner.game.capacity();
    give(&mut runner, "dirt", most - 1);
    assert_eq!(runner.game.room(gold), 1);
    bury(&mut runner, "gold");
    let dig = "[(from: 0, to: 0, look: (-32, 64), press: [Drill]), (from: 1, to: 59, hold: [Dig])]";
    let noises = play(&mut runner, 60, dig);
    let collected = noises.iter().filter(|&&n| n == Noise::Collect).count();
    assert_eq!(
        (collected, runner.game.hold.count(gold)),
        (1, 1),
        "just one"
    );
    assert!(runner.game.full && runner.game.kg() > most);
    assert_eq!(runner.game.capacity(), most);

    // Out of storage, too. A machine has to fit, though.
    let mut runner = at_the_pod();
    let [stone, furnace] = ["stone", "furnace"].map(|name| item(&runner, name));
    give(&mut runner, "stone", 200);
    give(&mut runner, "furnace", 1);
    ask(&mut runner, Order::PutAll);
    ask(&mut runner, Order::PutAll);
    for order in [Order::Take(stone, 50), Order::Take(stone, u32::MAX)] {
        give(&mut runner, "dirt", most - 21);
        ask(&mut runner, Order::Take(furnace, 1));
        assert_eq!(
            (runner.game.room(furnace), runner.game.kg()),
            (0, most - 21)
        );
        assert_eq!(runner.game.room(stone), 11);
        assert_eq!(ask(&mut runner, order), [Noise::Move]);
        assert_eq!(count(&runner, "stone"), 11);
        assert_eq!(runner.game.stored(stone), 189);
        assert_eq!(runner.game.kg(), most + 1);
        assert_eq!(ask(&mut runner, order), [Noise::Refuse], "it is full now");
        play(&mut runner, 1, "[(from: 0, to: 0, press: [Dump])]");
        ask(&mut runner, Order::Put(stone));
    }
}

#[test]
fn storage_takes_resources_first_and_gives_them_back_by_the_handful() {
    let mut runner = at_the_pod();
    let [stone, belt, loader, brick] =
        ["stone", "belt", "loader", "brick"].map(|name| item(&runner, name));
    for (name, count) in [("stone", 60), ("belt", 30), ("loader", 2), ("brick", 5)] {
        give(&mut runner, name, count);
    }
    give(&mut runner, "furnace", 1);
    let held = |runner: &Runner| {
        let names = ["stone", "brick", "belt", "loader", "furnace"];
        names.map(|name| count(runner, name))
    };
    // First goes what isn't there to build with, and then the rest.
    assert_eq!(ask(&mut runner, Order::PutAll), [Noise::Move]);
    assert_eq!(held(&runner), [0, 5, 30, 2, 1]);
    assert_eq!(ask(&mut runner, Order::PutAll), [Noise::Move]);
    assert_eq!(held(&runner), [0; 5]);
    assert_eq!(ask(&mut runner, Order::PutAll), [Noise::Refuse]);

    // The light parts come back in one go, without the bricks.
    assert_eq!(ask(&mut runner, Order::TakeAll), [Noise::Move]);
    assert_eq!(held(&runner), [0, 0, 30, 2, 0]);
    assert_eq!(ask(&mut runner, Order::TakeAll), [Noise::Refuse]);

    let handful = |runner: &Runner| [stone, belt, loader].map(|item| runner.game.handful(item));
    assert_eq!(handful(&runner), [10, 10, 1]);
    ask(&mut runner, Order::Take(stone, 10));
    ask(&mut runner, Order::Take(brick, 10));
    assert_eq!(held(&runner), [10, 5, 30, 2, 0], "no more than there are");
    play(&mut runner, 1, "[(from: 0, to: 0, hold: [Whole])]");
    assert_eq!(handful(&runner), [100; 3]);
    let precise = runner.game.base.precise;
    play(&mut runner, 1, "[(from: 0, to: 0, hold: [Precise])]");
    assert_eq!(handful(&runner), [u64::MAX; 3]);
    assert_eq!(runner.game.base.precise, precise, "that is for digging");
}

#[test]
fn the_key_of_what_is_in_hand_empties_it() {
    let mut runner = start();
    bury(&mut runner, "dirt");
    give(&mut runner, "dirt", 5);
    let hand = |runner: &Runner| KIT[runner.game.held].1;
    let press = |runner: &mut Runner, key: &str| {
        let script = format!("[(from: 0, to: 0, press: [{key}])]");
        play(runner, 1, &script)
    };
    let before = runner.game.grid.edits();
    for key in ["Pick", "Drill", "Third", "Fourth", "Fifth"] {
        runner.game.held = EMPTY;
        press(&mut runner, key);
        assert_ne!(hand(&runner), Held::Nothing, "{key}");
        press(&mut runner, key);
        assert_eq!(hand(&runner), Held::Nothing, "{key}");
    }
    // It neither digs nor places anything, and stays empty.
    let both = "[(from: 0, to: 0, look: (-32, 64)), (from: 1, to: 119, hold: [Dig, Torch])]";
    assert_eq!(play(&mut runner, 120, both), []);
    assert_eq!(runner.game.grid.edits(), before);
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(hand(&runner), Held::Nothing);
    for (key, name) in [("Next", "Pickaxe"), ("Back", "Block")] {
        runner.game.held = EMPTY;
        press(&mut runner, key);
        assert_eq!(KIT[runner.game.held].0, name);
    }
    // So does a click on it, in the toolbar and in the hold.
    let dirt = item(&runner, "dirt");
    for order in [Order::Wield(dirt), Order::Hand(4)] {
        assert_eq!(hand(&runner), Held::Block);
        ask(&mut runner, order);
        assert_eq!(hand(&runner), Held::Nothing);
        ask(&mut runner, order);
    }
}

#[test]
fn what_is_in_hand_is_placed_instead_of_dug() {
    let mut runner = start();
    let torch = runner.game.tiles.find("torch").unwrap();
    let noises = play(
        &mut runner,
        30,
        "[(from: 0, to: 0, look: (-32, 12), press: [Fourth]), (from: 1, to: 29, hold: [Dig])]",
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

/// A new game with the robot at its pod and the window open.
fn at_the_pod() -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING) + 5, "[]");
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    runner
}

fn press(runner: &mut Runner, act: &str) -> Vec<Noise> {
    play(runner, 2, &format!("[(from: 0, to: 0, press: [{act}])]"))
}

fn ask(runner: &mut Runner, order: Order) -> Vec<Noise> {
    let Command { kind, a, b } = order.into();
    let command = format!("Some((kind: {kind}, a: {a}, b: {b}))");
    play(
        runner,
        2,
        &format!("[(from: 0, to: 0, command: {command})]"),
    )
}

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
}

#[test]
fn a_new_game_begins_with_the_landing() {
    let mut runner = Runner::new(7).unwrap();
    let held = "[(from: 0, to: 299, hold: [Right, Dig, Use, Jump])]";
    let noises = play(&mut runner, 300, held);
    assert_eq!(noises, [Noise::Land], "nothing can be done in the pod");
    assert!(runner.game.landing());
    play(&mut runner, 60, "[]");
    assert!(!runner.game.landing() && runner.game.body.grounded);
    assert_eq!(runner.game.nearby(), Some(0));
}

#[test]
fn every_order_survives_the_input() {
    let item = ItemId(3);
    for order in [
        Order::Close,
        Order::Turn(Page::Sell),
        Order::Turn(Page::Store),
        Order::Turn(Page::Build),
        Order::Turn(Page::Limits),
        Order::Put(item),
        Order::PutAll,
        Order::Take(item, 10),
        Order::TakeAll,
        Order::Sell(item),
        Order::SellAll,
        Order::SellHold(None),
        Order::SellHold(Some(item)),
        Order::Keep(item, Some(0)),
        Order::Keep(item, Some(100)),
        Order::Keep(item, None),
        Order::Stop(item, Some(500)),
        Order::Stop(item, None),
        Order::Pick(2),
        Order::Build(1),
        Order::PackUp,
        Order::Go(57),
        Order::Study(9),
        Order::Lock(Some(item)),
        Order::Lock(None),
        Order::Twist,
        Order::Overview,
        Order::Mute(TilePos::new(104, 194)),
        Order::Drain(true),
        Order::Drain(false),
    ] {
        assert_eq!(Order::read(order.into()), Some(order));
    }
}

#[test]
fn goods_are_paid_when_the_rocket_is_gone() {
    let mut runner = at_the_pod();
    for (name, count) in [("dirt", 10), ("stone", 20), ("copper", 5)] {
        give(&mut runner, name, count);
    }
    let copper = item(&runner, "copper");
    assert_eq!(ask(&mut runner, Order::Sell(copper)), [Noise::Launch]);
    assert_eq!(press(&mut runner, "Use"), [Noise::Launch]);
    assert_eq!(runner.game.base.desk, None, "the rocket is worth a look");
    assert_eq!(runner.game.money, 0);
    assert_eq!(count(&runner, "dirt"), 10, "nobody buys dirt");
    assert_eq!(count(&runner, "stone"), 0);
    let noises = play(&mut runner, u64::from(FLIGHT), "[]");
    assert_eq!(noises, [Noise::Paid]);
    assert_eq!(runner.game.money, 20);
    play(&mut runner, u64::from(FLIGHT), "[]");
    assert_eq!(runner.game.money, 40, "the next one took the rest");
    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Use"), [Noise::Refuse]);
}

#[test]
fn nobody_buys_bricks() {
    let mut runner = at_the_pod();
    let bricks: Vec<ItemId> = (runner.game.items.iter())
        .filter(|(_, item)| item.kind.group == Some(Group::Brick))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(bricks.len(), 9);
    for &brick in &bricks {
        let game = &mut runner.game;
        game.hold.put(&game.items, Stack::new(brick, 3)).unwrap();
        // Not even with a number to keep from before that.
        game.base.keeps.insert(brick, 0);
        assert_eq!(game.surplus(brick), 0);
        assert_eq!(ask(&mut runner, Order::Sell(brick)), [Noise::Refuse]);
    }
    assert_eq!(ask(&mut runner, Order::SellAll), [Noise::Refuse]);
    assert_eq!(ask(&mut runner, Order::SellHold(None)), [Noise::Refuse]);
    assert!(bricks.iter().all(|&id| runner.game.hold.count(id) == 3));
}

#[test]
fn storage_sells_what_is_above_the_number_to_keep() {
    let mut runner = at_the_pod();
    let [copper, coal, dirt] = ["copper", "coal", "dirt"].map(|name| item(&runner, name));
    let stored = |runner: &Runner| runner.game.stored(copper);
    give(&mut runner, "copper", 90);
    ask(&mut runner, Order::PutAll);
    give(&mut runner, "copper", 10);
    give(&mut runner, "coal", 5);
    give(&mut runner, "dirt", 5);
    let sells = |runner: &Runner| [copper, coal, dirt].map(|item| runner.game.surplus(item));
    assert_eq!(sells(&runner), [10, 5, 0], "only the hold at first");
    for (keep, left) in [(Some(250), 0), (Some(95), 5), (Some(40), 60), (None, 10)] {
        ask(&mut runner, Order::Keep(copper, keep));
        assert_eq!(sells(&runner), [left, 5, 0], "{keep:?}");
    }
    ask(&mut runner, Order::Keep(copper, Some(40)));
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(runner.game.price(), 60 * 4 + 5 * 2);
    assert_eq!(ask(&mut runner, Order::SellAll), [Noise::Launch]);
    assert_eq!((stored(&runner), count(&runner, "copper")), (40, 0));
    assert_eq!(count(&runner, "dirt"), 5);
    play(&mut runner, 2 * u64::from(FLIGHT), "[]");
    assert_eq!(runner.game.money, 250);
}

#[test]
fn one_key_sells_the_hold_and_the_other_what_storage_has_too_much_of_as_well() {
    let mut runner = at_the_pod();
    let [copper, coal] = ["copper", "coal"].map(|name| item(&runner, name));
    let has = |runner: &Runner, item| (runner.game.stored(item), runner.game.hold.count(item));
    give(&mut runner, "copper", 90);
    give(&mut runner, "coal", 30);
    ask(&mut runner, Order::PutAll);
    ask(&mut runner, Order::Keep(copper, Some(40)));
    ask(&mut runner, Order::Keep(coal, Some(100)));
    give(&mut runner, "copper", 10);
    give(&mut runner, "coal", 5);
    let game = &runner.game;
    assert_eq!((game.hold_price(), game.price()), (10 * 4 + 5 * 2, 60 * 4));

    // One item of the hold, and then the rest of it, whatever is to be kept.
    let order = Order::SellHold(Some(coal));
    assert_eq!(ask(&mut runner, order), [Noise::Launch]);
    assert_eq!(
        (has(&runner, coal), has(&runner, copper)),
        ((30, 0), (90, 10))
    );
    assert_eq!(press(&mut runner, "Use"), [Noise::Launch]);
    assert_eq!(has(&runner, copper), (90, 0), "storage keeps what it has");
    assert_eq!(runner.game.hold_price(), 0);

    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Use"), [Noise::Refuse], "it is empty");
    give(&mut runner, "copper", 10);
    assert_eq!(press(&mut runner, "Other"), [Noise::Launch]);
    assert_eq!(
        (has(&runner, coal), has(&runner, copper)),
        ((30, 0), (40, 0))
    );
    play(&mut runner, 3 * u64::from(FLIGHT), "[]");
    assert_eq!(runner.game.money, 5 * 2 + 10 * 4 + 60 * 4);
}

#[test]
fn the_window_closes_when_the_robot_leaves() {
    let mut runner = at_the_pod();
    let noises = play(&mut runner, 60, "[(from: 0, to: 59, hold: [Right])]");
    assert_eq!(noises, [Noise::Close]);
    assert_eq!(runner.game.base.desk, None);
}

#[test]
fn a_furnace_is_built_placed_run_and_packed_up() {
    let mut runner = at_the_pod();
    ask(&mut runner, Order::Turn(Page::Build));
    assert_eq!(press(&mut runner, "Use"), [Noise::Refuse], "it costs");
    // Part of what it takes is in the pod.
    give(&mut runner, "stone", 50);
    ask(&mut runner, Order::PutAll);
    give(&mut runner, "stone", 15);
    give(&mut runner, "coal", 14);
    assert_eq!(press(&mut runner, "Use"), [Noise::Build]);
    let left = ["furnace", "stone", "coal"].map(|name| count(&runner, name));
    assert_eq!(left, [1, 0, 4]);
    assert_eq!(runner.game.supply(item(&runner, "stone")), 5);
    ask(&mut runner, Order::Close);

    // On the grass to the right, after a walk.
    play(&mut runner, 60, "[(from: 0, to: 24, hold: [Right])]");
    let place = "[(from: 0, to: 0, look: (16, 0), press: [Sixth]), (from: 1, to: 1, press: [Dig])]";
    assert_eq!(play(&mut runner, 5, place), [Noise::Build]);
    assert_eq!(count(&runner, "furnace"), 0);
    let ground = runner.game.base.stations[1].at.offset(0, 3);
    for (x, held) in [(-1, false), (0, true), (1, false), (2, true), (3, false)] {
        let up = runner.game.holds_up(ground.offset(x, 0));
        assert_eq!(up, held, "its edges carry it, {x}");
    }

    // Two bars need four pieces of ore and two of coal. The dirt can wait.
    give(&mut runner, "dirt", 8);
    give(&mut runner, "copper", 5);
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    let left = ["dirt", "copper", "coal"].map(|name| count(&runner, name));
    assert_eq!(left, [8, 0, 0]);
    let noises = play(&mut runner, 800, "[]");
    assert_eq!(noises, [Noise::Made, Noise::Made]);
    assert_eq!(press(&mut runner, "Other"), [Noise::Move]);
    assert_eq!(count(&runner, "copper_bar"), 2);

    assert_eq!(ask(&mut runner, Order::PackUp), [Noise::Build]);
    let back = ["furnace", "copper", "coal"].map(|name| count(&runner, name));
    assert_eq!(back, [1, 1, 2]);
    assert_eq!(runner.game.base.stations.len(), 1);
}

#[test]
fn a_tool_is_built_once() {
    let mut runner = at_the_pod();
    assert_eq!(press(&mut runner, "Drill"), [Noise::Refuse]);
    assert_eq!(press(&mut runner, "Next"), []);
    assert_eq!(runner.game.held, 3, "past the tools it doesn't have");
    give(&mut runner, "copper_bar", 9);
    give(&mut runner, "brick", 4);
    let drill = plan(&runner, Product::Tool(1));
    runner.game.money = 249;
    assert_eq!(ask(&mut runner, Order::Build(drill)), [Noise::Refuse]);
    runner.game.money = 300;
    assert!(runner.game.can_build(drill) && !runner.game.built(drill));
    assert_eq!(ask(&mut runner, Order::Build(drill)), [Noise::Build]);
    assert_eq!((runner.game.money, runner.game.held), (50, 1));
    assert_eq!(count(&runner, "copper_bar"), 1);
    assert!(runner.game.built(drill) && !runner.game.can_build(drill));
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(again.game.tools, [true, true, false]);
}

fn plan(runner: &Runner, makes: Product) -> usize {
    let mut plans = runner.game.plans.iter();
    plans.position(|plan| plan.makes == makes).unwrap()
}

#[test]
fn what_runs_out_keeps_its_place_in_storage() {
    let mut runner = at_the_pod();
    let names = |runner: &Runner, section| {
        let kept = runner.game.kept(section).into_iter();
        let name = |id| runner.game.items.get(id).unwrap().name.clone();
        kept.map(name).collect::<Vec<_>>()
    };
    assert_eq!(names(&runner, Section::Raw), [""; 0]);
    // In whichever order they come, they stand in the same one.
    for name in ["iron", "coal", "steel_belt", "belt", "stone"] {
        give(&mut runner, name, 2);
        play(&mut runner, 1, "[]");
    }
    let raw = ["stone", "coal", "iron"];
    assert_eq!(names(&runner, Section::Raw), raw);
    assert_eq!(names(&runner, Section::Belts), ["belt", "steel_belt"]);
    assert_eq!(names(&runner, Section::Made), [""; 0]);
    runner.game.hold = Container::loose(Some(500));
    play(&mut runner, 5, "[]");
    assert_eq!(names(&runner, Section::Raw), raw, "none are left");
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(names(&again, Section::Raw), raw);
}

#[test]
fn the_build_page_opens_where_it_was() {
    let mut runner = at_the_pod();
    let at = |runner: &Runner| runner.game.base.desk.unwrap().plan;
    let open = |runner: &mut Runner| {
        runner.game.base.desk = None;
        assert_eq!(press(runner, "Use"), [Noise::Open]);
    };
    open(&mut runner);
    assert_eq!(at(&runner), plan(&runner, furnace(&runner)));
    let belt = plan(&runner, Product::Item(item(&runner, "belt")));
    ask(&mut runner, Order::Pick(belt));
    open(&mut runner);
    assert_eq!(at(&runner), belt);
    // A head that was built makes way for the next one.
    let copper = plan(&runner, Product::Head(0, 1));
    ask(&mut runner, Order::Pick(copper));
    open(&mut runner);
    assert_eq!(at(&runner), copper);
    runner.game.heads[0] = 1;
    open(&mut runner);
    assert_eq!(at(&runner), plan(&runner, Product::Head(0, 2)));
}

fn furnace(runner: &Runner) -> Product {
    Product::Item(item(runner, "furnace"))
}

#[test]
fn a_better_tool_takes_the_place_of_the_last_one() {
    let mut runner = start();
    let held = |runner: &Runner| KIT[runner.game.held].0;
    runner.game.tools = [true, true, false];
    assert_eq!(press(&mut runner, "Drill"), []);
    assert_eq!(held(&runner), "Drill");
    runner.game.tools[2] = true;
    play(&mut runner, 1, "[]");
    assert_eq!(held(&runner), "Laser", "right away");
    let mut around = Vec::new();
    for _ in 0..4 {
        press(&mut runner, "Next");
        around.push(held(&runner));
    }
    assert_eq!(around, ["Wrench", "Torch", "Pickaxe", "Laser"]);
    press(&mut runner, "Pick");
    press(&mut runner, "Drill");
    assert_eq!(held(&runner), "Laser");
}

/// A game with a furnace beside the robot, its window open, and `stored` in
/// the pod.
fn at_a_furnace(stored: &[(&str, u64)]) -> Runner {
    let mut runner = start();
    let at = TilePos::at(runner.game.body.feet()).offset(0, -3);
    let game = &mut runner.game;
    let furnace = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
    game.base.stations.push(furnace);
    for &(name, count) in stored {
        let item = game.items.find(name).unwrap();
        let store = &mut game.base.stations[0].store;
        store.put(&game.items, Stack::new(item, count)).unwrap();
    }
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    assert_eq!(runner.game.base.desk.unwrap().station, 1);
    runner
}

/// What is in a slot of the furnace.
fn inside(runner: &Runner, slot: usize) -> Option<(&str, u64)> {
    let stack = runner.game.base.stations[1].store.slots()[slot].stack?;
    Some((&runner.game.items.get(stack.item)?.name, stack.count))
}

#[test]
fn storage_keeps_any_number_and_fills_machines_after_the_hold() {
    let many = 5_000_000;
    let mut runner = at_a_furnace(&[("dirt", many), ("copper", 500), ("coal", 500)]);
    let copper = item(&runner, "copper");
    give(&mut runner, "copper", 30);
    let loads = runner.game.filling(1);
    assert_eq!((loads[0].item, loads[0].hold), (copper, 30));
    let all: Vec<u64> = loads.iter().map(|load| load.count()).collect();
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    assert_eq!(inside(&runner, IN), Some(("copper", all[0])));
    let (coal, left) = inside(&runner, FUEL).unwrap();
    assert!(coal == "coal" && left + 1 >= all[1], "one of them may burn");
    assert_eq!(count(&runner, "copper"), 0, "the hold goes first");
    assert_eq!(runner.game.stored(copper), 530 - all[0]);
    let dirt = item(&runner, "dirt");
    assert_eq!(runner.game.supply(dirt), many);
}

#[test]
fn a_locked_furnace_takes_one_kind_of_ore() {
    let mut runner = at_a_furnace(&[("copper", 200), ("iron", 200), ("coal", 200)]);
    let [copper, iron] = ["copper", "iron"].map(|name| item(&runner, name));
    let first = |runner: &Runner| runner.game.filling(1)[0].item;
    assert_eq!(first(&runner), iron, "the best that there is");
    assert_eq!(ask(&mut runner, Order::PutAll), [Noise::Move]);
    assert_eq!(inside(&runner, IN).unwrap().0, "iron");

    assert_eq!(ask(&mut runner, Order::Lock(Some(copper))), [Noise::Move]);
    assert_eq!(inside(&runner, IN), None);
    assert_eq!(runner.game.supply(iron), 200, "it went back to storage");
    assert_eq!(first(&runner), copper);
    assert_eq!(ask(&mut runner, Order::Put(iron)), [Noise::Refuse]);
    assert_eq!(ask(&mut runner, Order::Lock(Some(copper))), [Noise::Refuse]);

    let mut again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(first(&again), copper, "it stays locked");
    assert_eq!(ask(&mut again, Order::PutAll), [Noise::Move]);
    assert_eq!(inside(&again, IN).unwrap().0, "copper");

    assert_eq!(ask(&mut runner, Order::Lock(None)), [Noise::Move]);
    assert_eq!(first(&runner), iron);
}

#[test]
fn the_pod_charges_the_battery() {
    let mut runner = at_the_pod();
    (runner.game.power, runner.game.low) = (0.0, true);
    play(&mut runner, 270, "[]");
    assert!(runner.game.power >= 1.0 && !runner.game.low);
    assert!(!runner.game.base.charging);
}

#[test]
fn tools_get_one_better_head_after_the_other() {
    let mut runner = at_the_pod();
    runner.game.money = 1_000_000;
    let plan = |runner: &Runner, tool: usize, metal: &str| {
        let head = HEADS[tool].iter().position(|head| head.name == metal);
        let makes = Product::Head(tool, head.unwrap());
        let mut plans = runner.game.plans.iter();
        plans.position(|plan| plan.makes == makes).unwrap()
    };
    let [copper, iron, steel] = ["copper", "iron", "steel"].map(|metal| plan(&runner, 0, metal));
    let drill = plan(&runner, 1, "iron");
    give(&mut runner, "copper_bar", 6);
    give(&mut runner, "iron_bar", 28);
    let offers = |runner: &Runner| [copper, iron, steel, drill].map(|i| runner.game.offers(i));
    assert_eq!(
        offers(&runner),
        [true, false, false, false],
        "there is no drill"
    );
    let before = runner.game.tool(0).unwrap();
    assert_eq!(ask(&mut runner, Order::Build(iron)), [Noise::Refuse]);
    assert_eq!(ask(&mut runner, Order::Build(copper)), [Noise::Build]);
    assert_eq!(offers(&runner), [false, true, false, false]);
    assert!(runner.game.built(copper) && !runner.game.can_build(copper));
    let after = runner.game.tool(0).unwrap();
    assert!(after.power > before.power && after.tier > before.tier);
    assert_eq!((runner.game.heads, runner.game.held), ([1, 0, 0], 0));
    assert_eq!(ask(&mut runner, Order::Build(iron)), [Noise::Build]);

    // Steel has to be found out before anything is made of it.
    assert!(runner.game.offers(steel) && runner.game.secret(steel).is_some());
    runner.game.tools[1] = true;
    assert_eq!(ask(&mut runner, Order::Build(drill)), [Noise::Build]);
    assert_eq!((runner.game.heads, runner.game.held), ([2, 1, 0], 1));
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(again.game.heads, [2, 1, 0]);
    // Who has the laser has no use for a better drill.
    runner.game.tools[2] = true;
    assert!(!runner.game.offers(plan(&runner, 1, "steel")));
    assert!(runner.game.offers(steel));
}

#[test]
fn heads_get_better_and_the_pod_builds_all_of_them() {
    let game = start().game;
    for (tool, heads) in HEADS.iter().enumerate() {
        for (i, pair) in heads.windows(2).enumerate() {
            assert!(pair[0].power < pair[1].power && pair[0].tier <= pair[1].tier);
            let makes = Product::Head(tool, i + 1);
            let plans = game.plans.iter().filter(|plan| plan.makes == makes);
            assert_eq!(plans.count(), 1, "{}", heads::label(tool, i + 1));
        }
    }
    assert_eq!(heads::label(0, 0), "Pickaxe");
    assert_eq!(heads::label(1, 2), "Steel drill");
}

#[test]
fn a_fire_waits_while_there_is_nothing_to_smelt() {
    let mut runner = at_a_furnace(&[]);
    give(&mut runner, "coal", 1);
    give(&mut runner, "copper", 2);
    press(&mut runner, "Use");
    let noises = play(&mut runner, 400, "[]");
    assert_eq!(noises, [Noise::Made]);
    let heat = |runner: &Runner| runner.game.base.stations[1].heat;
    let left = heat(&runner);
    assert!(left > 60);
    play(&mut runner, 600, "[]");
    assert_eq!(heat(&runner), left, "as warm as before");
}

#[test]
fn a_sprint_is_fast_and_takes_less_than_the_jets() {
    // How far it comes, and what the last tick takes.
    let go = |ticks: u64, hold: &str| {
        let mut runner = start();
        let from = runner.game.body.pos.x;
        let last = ticks - 1;
        play(
            &mut runner,
            ticks,
            &format!("[(from: 0, to: {last}, hold: {hold})]"),
        );
        let before = runner.game.power;
        play(&mut runner, 1, &format!("[(from: 0, to: 0, hold: {hold})]"));
        let game = &runner.game;
        (game.body.pos.x - from, before - game.power, game.sprints)
    };
    let (walk, walked, _) = go(20, "[Right]");
    let (dash, dashed, sprints) = go(20, "[Right, Sprint]");
    assert!(sprints && dash > walk * 1.25, "{dash} against {walk}");
    let (_, flown, _) = go(40, "[Jump]");
    assert!(
        walked <= 0.0 && dashed > 0.0 && dashed < flown,
        "{dashed} {flown}"
    );
    let (still, idle, sprints) = go(20, "[Sprint]");
    assert!(
        !sprints && still == 0.0 && idle <= 0.0,
        "it takes nothing to stand"
    );
}

/// Puts an auto drill with some coal on the first node of an ore.
fn drill(runner: &mut Runner, ore: &str, coal: u64) -> TilePos {
    let fuel = item(runner, "coal");
    let game = &mut runner.game;
    let kind = game.tiles.find(ore).unwrap();
    let node = game.nodes.iter().find(|node| node.ore == kind).unwrap();
    let mut rig = Station::new(Machine::Rig, node.seat(), &game.items, &game.recipes);
    if coal > 0 {
        let stack = Stack::new(fuel, coal);
        rig.store.put(&game.items, stack).unwrap();
    }
    game.base.stations.push(rig);
    node.seat()
}

#[test]
fn a_drill_that_stops_sounds_an_alarm_and_says_what_it_costs() {
    let mut runner = start();
    let at = drill(&mut runner, "copper", 1);
    let noises = play(&mut runner, 1200, "[]");
    assert!(!noises.contains(&Noise::Alarm) && runner.game.reports().is_empty());
    let [copper, coal] = ["copper", "coal"].map(|name| item(&runner, name));
    let flow = &runner.game.base.flow;
    assert!(flow.total(copper)[0] > 0);
    assert_eq!(flow.total(coal), [0, 1]);
    let noises = play(&mut runner, 3000, "[]");
    let alarms = noises.iter().filter(|&&noise| noise == Noise::Alarm);
    assert_eq!(alarms.count(), 1, "it says so once");
    let [report] = runner.game.reports()[..] else {
        panic!("one drill has stopped");
    };
    assert_eq!((report.at, report.what), (at, Trouble::Cold));
    assert!(report.urgent && !report.muted);
    assert!(
        report
            .cost
            .is_some_and(|(item, rate)| item == copper && rate > 1.0)
    );
    assert_eq!(runner.game.base.flow.breaks[0].item, copper);

    // Muted, it stays quiet, also after a save.
    assert_eq!(ask(&mut runner, Order::Mute(at)), [], "no window is open");
    assert_eq!(press(&mut runner, "Overview"), [Noise::Open]);
    assert_eq!(ask(&mut runner, Order::Mute(at)), [Noise::Move]);
    assert!(runner.game.reports()[0].muted);
    let saved = runner.save().unwrap();
    let mut runner = Runner::load(&saved).unwrap();
    assert!(runner.game.reports()[0].muted);
    // With coal it is over.
    let fuel = Stack::new(coal, 5);
    let game = &mut runner.game;
    let rig = game.base.stations.last_mut().unwrap();
    rig.store.put(&game.items, fuel).unwrap();
    play(&mut runner, 60, "[]");
    assert!(runner.game.reports().is_empty());
}

#[test]
fn a_furnace_without_ore_only_waits() {
    let mut runner = start();
    let game = &mut runner.game;
    let at = game.base.stations[0].at.offset(-8, 0);
    let furnace = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
    game.base.stations.push(furnace);
    let noises = play(&mut runner, 3700, "[]");
    assert!(!noises.contains(&Noise::Alarm));
    let [report] = runner.game.reports()[..] else {
        panic!("one furnace has nothing to do");
    };
    assert_eq!((report.what, report.urgent), (Trouble::Idle, false));
}

#[test]
fn the_overview_opens_anywhere_and_closes_like_any_window() {
    let mut runner = start();
    for close in ["Overview", "Use"] {
        assert_eq!(press(&mut runner, "Overview"), [Noise::Open]);
        assert!(runner.game.base.overview && runner.game.base.has_window());
        assert_eq!(press(&mut runner, close), [Noise::Close]);
        assert!(!runner.game.base.has_window(), "{close}");
    }
    assert_eq!(ask(&mut runner, Order::Overview), [Noise::Open]);
    assert_eq!(ask(&mut runner, Order::Close), [Noise::Close]);
    // It takes the place of the pod's window.
    let mut runner = at_the_pod();
    press(&mut runner, "Overview");
    assert!(runner.game.base.overview && runner.game.base.desk.is_none());
}
