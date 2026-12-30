//! What the research station finds out, and what comes of it.

use overburden::base::{LANDING, Machine, Order, Page, Station};
use overburden::blast::FUSE;
use overburden::game::{Act, KIT, Mine, Noise};
use overburden::items::Product;
use overburden::research::{Branch, Gift, Standing};
use overburden::rig::{Bore, TANK};
use oxel_core::{Command, InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::Stack;
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Body, Kind, TilePos};

type Runner = SimRunner<Mine>;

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

fn press(runner: &mut Runner, act: &str) -> Vec<Noise> {
    play(
        runner,
        1,
        &format!("[(from: 0, to: 0, press: [{act}], look: (0, 0))]"),
    )
}

fn ask(runner: &mut Runner, order: Order) -> Vec<Noise> {
    let Command { kind, a, b } = order.into();
    let command = format!("Some((kind: {kind}, a: {a}, b: {b}))");
    play(
        runner,
        1,
        &format!("[(from: 0, to: 0, command: {command})]"),
    )
}

fn item(runner: &Runner, name: &str) -> ItemId {
    runner.game.items.find(name).unwrap()
}

fn give(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
}

/// Puts items in the pod.
fn store(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    let pod = &mut game.base.stations[0].store;
    pod.put(&game.items, stack).unwrap();
}

fn count(runner: &Runner, name: &str) -> u64 {
    runner.game.hold.count(item(runner, name))
}

fn topic(runner: &Runner, name: &str) -> usize {
    let mut topics = runner.game.topics.iter();
    topics.position(|topic| topic.name == name).unwrap()
}

/// A station of this kind, which goes after the pod, with the robot beside it.
/// They stand on a floor of dirt with a lot of room above, `deep` tiles below
/// the grass.
fn at_a(machine: Machine, deep: i32) -> Runner {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    let game = &mut runner.game;
    let dirt = game.tiles.find("dirt").unwrap();
    let floor = TilePos::at(game.base.stations[0].foot()).offset(30, deep);
    for x in -14..15 {
        for y in -12..4 {
            let kind = if y < 0 { Kind::AIR } else { dirt };
            game.grid.set_front(floor.offset(x, y), kind);
        }
    }
    let [_, h] = machine.size();
    let station = Station::new(machine, floor.offset(0, -h), &game.items, &game.recipes);
    game.base.stations.push(station);
    let feet = DVec2::new(f64::from(floor.x) - 1.5, f64::from(floor.y) - 0.01);
    game.body = Body::standing(feet, DVec2::new(1.25, 2.4));
    play(&mut runner, 10, "[]");
    assert_eq!(runner.game.nearby(), Some(1));
    runner
}

/// Knows a topic and everything before it.
fn know(runner: &mut Runner, name: &str) {
    let mut next = Some(topic(runner, name));
    let mut chain = Vec::new();
    while let Some(index) = next {
        chain.push(index);
        next = runner.game.topics[index].after;
    }
    let desk = runner.game.base.desk;
    let lab = Station::new(
        Machine::Lab,
        TilePos::at(runner.game.body.pos),
        &runner.game.items,
        &runner.game.recipes,
    );
    let (hold, pod, money) = (
        runner.game.hold.clone(),
        runner.game.base.stations[0].store.clone(),
        runner.game.money,
    );
    runner.game.base.stations.push(lab);
    let station = runner.game.base.stations.len() - 1;
    for index in chain.into_iter().rev() {
        if runner.game.studied[index] {
            continue;
        }
        let game = &mut runner.game;
        let store = &mut game.base.stations[0].store;
        store.set_limit(None);
        for &(item, count) in &game.topics[index].takes {
            store.put(&game.items, Stack::new(item, count)).unwrap();
        }
        game.money = game.topics[index].coins;
        game.base.desk = Some(overburden::base::Desk {
            station,
            page: Page::Sell,
            plan: 0,
        });
        let noises = ask(runner, Order::Study(index));
        assert!(noises.contains(&Noise::Study), "{noises:?}");
    }
    let game = &mut runner.game;
    game.base.stations.pop();
    game.base.desk = desk;
    game.base.stations[0].store = pod;
    game.money = money;
    let limit = game.hold.limit();
    game.hold = hold;
    game.hold.set_limit(limit);
}

#[test]
fn every_row_has_one_topic_for_each_branch_and_leads_deeper() {
    let game = Runner::new(7).unwrap().game;
    let rows = game.topics.last().unwrap().row + 1;
    assert_eq!(rows, game.strata.len());
    assert_eq!(game.topics.len(), rows * Branch::ALL.len());
    for (index, topic) in game.topics.iter().enumerate() {
        assert_eq!(topic.layer, topic.row, "{}", topic.name);
        let sample = game.items.get(topic.takes[0].0).unwrap();
        assert!(sample.kind.rock && sample.kind.layer == Some(topic.layer));
        let above = index.checked_sub(Branch::ALL.len());
        assert_eq!(topic.after, above, "{}", topic.name);
    }
}

#[test]
fn nothing_needs_what_only_comes_after_it() {
    let game = Runner::new(7).unwrap().game;
    // What can be had with the first `row` rows known: what is in those
    // layers and the next, and what is made of it.
    for topic in &game.topics {
        let known = |i: usize| game.topics[i].row < topic.row;
        let mut have: Vec<ItemId> = game.items.iter().map(|(id, _)| id).collect();
        have.retain(|&id| {
            let layer = game.items.get(id).unwrap().kind.layer;
            layer.is_some_and(|layer| layer <= topic.layer.max(1))
        });
        let all = Runner::new(7).unwrap();
        let mut all = all.game;
        for (i, flag) in all.studied.iter_mut().enumerate() {
            *flag = known(i);
        }
        let secret = |made: ItemId| {
            let name = &game.items.get(made).unwrap().name;
            let mut topics = game.topics.iter().enumerate();
            topics.any(|(i, t)| !known(i) && t.gives == Gift::Recipe(name.clone()))
        };
        for (from, to) in [
            ("dirt", "brick"),
            ("copper", "copper_bar"),
            ("iron", "iron_bar"),
            ("gold", "gold_bar"),
            ("iron_bar", "steel"),
            ("crystal", "lens"),
        ] {
            let [from, to] = [from, to].map(|name| game.items.find(name).unwrap());
            if have.contains(&from) && !secret(to) {
                have.push(to);
            }
        }
        for (item, _) in &topic.takes {
            let name = &game.items.get(*item).unwrap().name;
            assert!(have.contains(item), "{} takes {name}", topic.name);
        }
    }
}

#[test]
fn studying_takes_money_and_goods_and_opens_the_next_topic() {
    let mut runner = at_a(Machine::Lab, 0);
    let [racks, cells] = ["racks", "cells"].map(|name| topic(&runner, name));
    assert_eq!(runner.game.standing(racks), Standing::Open);
    assert_eq!(runner.game.standing(cells), Standing::After(racks));
    // Part of it is in the pod.
    give(&mut runner, "dirt", 100);
    store(&mut runner, "copper_bar", 7);
    runner.game.money = 199;
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    assert_eq!(runner.game.base.desk.unwrap().plan, racks);
    assert_eq!(press(&mut runner, "Use"), [Noise::Refuse], "it costs 200");
    runner.game.money = 250;
    assert!(runner.game.can_study(racks) && !runner.game.can_study(cells));
    assert_eq!(ask(&mut runner, Order::Study(cells)), [Noise::Refuse]);
    assert_eq!(press(&mut runner, "Use"), [Noise::Study]);
    assert_eq!((runner.game.money, count(&runner, "dirt")), (50, 40));
    let bars = item(&runner, "copper_bar");
    assert_eq!(runner.game.supply(bars), 1);
    assert_eq!(runner.game.capacity(), 800);
    assert_eq!(runner.game.standing(racks), Standing::Known);
    assert_eq!(runner.game.standing(cells), Standing::Open);
    let once = ask(&mut runner, Order::Study(racks));
    assert_eq!(once, [Noise::Refuse], "only once");
    // The same key goes on to what is open next.
    let next = runner.game.next_topic();
    assert_ne!(next, racks);
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    assert_eq!(runner.game.base.desk.unwrap().plan, next);
    // It is still known after a break, and not at other stations' desks.
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(again.game.studied, runner.game.studied);
    assert_eq!(again.game.perks, runner.game.perks);
    assert_eq!(again.game.capacity(), 800);
    ask(&mut runner, Order::Close);
    runner.game.base.stations.remove(1);
    let pod = runner.game.base.stations[0].foot();
    runner.game.body = Body::standing(pod, DVec2::new(1.25, 2.4));
    press(&mut runner, "Use");
    let solar = topic(&runner, "solar");
    runner.game.money = 9999;
    give(&mut runner, "dirt", 90);
    give(&mut runner, "copper_bar", 9);
    assert!(runner.game.can_study(solar));
    assert_eq!(ask(&mut runner, Order::Study(solar)), [Noise::Refuse]);
}

#[test]
fn a_world_from_before_the_research_loads() {
    let mut runner = at_a(Machine::Furnace, 0);
    runner.game.tools = [true; 3];
    let mut text = runner.save().unwrap();
    // What version 4 wrote.
    for (new, old) in [
        ("version: 5", "version: 4"),
        ("(\"charges\", []),", ""),
        ("(\"studied\", []),", ""),
        (", goal: None)", ")"),
        (
            ", \"steel\", \"lens\", \"charge\", \"furnace\", \"winch\", \"lab\", \"rig\", \"post\"",
            ", \"furnace\", \"winch\"",
        ),
    ] {
        assert!(text.contains(new), "{new}");
        text = text.replace(new, old);
    }
    let old = Runner::load(&text).unwrap();
    assert_eq!(old.game.base, runner.game.base);
    assert!(old.game.studied.iter().all(|known| !known));
    assert_eq!(old.game.tools, [true; 3], "who has a laser keeps it");
}

#[test]
fn the_pod_builds_secret_plans_only_once_they_are_known() {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    runner.game.money = 1_000_000;
    let mut secrets = 0;
    for plan in 0..runner.game.plans.len() {
        let Some(secret) = runner.game.secret(plan) else {
            continue;
        };
        secrets += 1;
        let takes = runner.game.plans[plan].takes.clone();
        for &(item, count) in &takes {
            let game = &mut runner.game;
            let pod = &mut game.base.stations[0].store;
            pod.put(&game.items, Stack::new(item, count)).unwrap();
        }
        assert!(!runner.game.can_build(plan));
        let name = runner.game.topics[secret].name.clone();
        know(&mut runner, &name);
        assert!(runner.game.can_build(plan), "{name}");
        let has = |runner: &Runner| match runner.game.plans[plan].makes {
            Product::Item(item) => runner.game.hold.count(item),
            Product::Tool(tool) => u64::from(runner.game.tools[tool]),
        };
        press(&mut runner, "Use");
        assert_eq!(ask(&mut runner, Order::Build(plan)), [Noise::Build]);
        ask(&mut runner, Order::Close);
        assert_eq!(has(&runner), runner.game.plans[plan].count, "{name}");
    }
    assert_eq!(secrets, 4, "charges, posts, auto drills and the laser");
}

#[test]
fn a_better_furnace_makes_more_and_sooner() {
    let mut runner = at_a(Machine::Furnace, 0);
    give(&mut runner, "coal", 20);
    give(&mut runner, "copper", 8);
    give(&mut runner, "iron_bar", 5);
    know(&mut runner, "clean");
    know(&mut runner, "steel");
    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    assert_eq!(count(&runner, "iron_bar"), 5, "steel is made on purpose");
    // Four pieces in the time of two, twice over.
    let noises = play(&mut runner, 362, "[]");
    assert_eq!(noises, [Noise::Made, Noise::Made]);
    press(&mut runner, "Other");
    assert_eq!(
        (count(&runner, "copper_bar"), count(&runner, "copper")),
        (6, 0)
    );
    let bars = item(&runner, "iron_bar");
    assert_eq!(ask(&mut runner, Order::Put(bars)), [Noise::Move]);
    let noises = play(&mut runner, 500, "[]");
    assert_eq!(noises, [Noise::Made, Noise::Made]);
    press(&mut runner, "Other");
    assert_eq!(count(&runner, "steel"), 2);
}

#[test]
fn iron_comes_out_as_bars_even_where_bars_go_in() {
    let mut runner = at_a(Machine::Furnace, 0);
    give(&mut runner, "coal", 20);
    know(&mut runner, "steel");
    // As much as one batch takes, so that the slot it came from is empty.
    give(&mut runner, "iron", 4);
    press(&mut runner, "Use");
    press(&mut runner, "Use");
    play(&mut runner, 1200, "[]");
    press(&mut runner, "Other");
    assert_eq!(
        (count(&runner, "iron_bar"), count(&runner, "steel")),
        (3, 0)
    );
}

#[test]
fn an_auto_drill_digs_up_the_ore_around_it() {
    let mut runner = at_a(Machine::Rig, 60);
    let game = &mut runner.game;
    let mouth = TilePos::at(game.base.stations[1].mouth());
    // A little field of its own: rock all around, and some ore in it.
    let [stone, copper, coal, crystal] =
        ["stone", "copper", "coal", "crystal"].map(|name| game.tiles.find(name).unwrap());
    for x in -18..19 {
        for y in 1..19 {
            game.grid.set_front(mouth.offset(x, y), stone);
        }
        for y in -30..-11 {
            game.grid.set_front(mouth.offset(x, y), stone);
        }
    }
    let near = [(0, 3), (4, 5), (-6, 2)];
    for (x, y) in near {
        game.grid.set_front(mouth.offset(x, y), copper);
    }
    game.grid.set_front(mouth.offset(1, 6), coal);
    game.grid.set_front(mouth.offset(0, 9), crystal);
    game.grid.set_front(mouth.offset(0, 14), copper);
    let bore = |runner: &Runner| runner.game.bore(&runner.game.base.stations[1]);
    let near_it = |runner: &Runner| runner.game.ores_near(&runner.game.base.stations[1]);
    let (copper_ore, coal_ore) = (item(&runner, "copper"), item(&runner, "coal"));
    assert_eq!(near_it(&runner), [(coal_ore, 1), (copper_ore, 3)]);
    assert_eq!(bore(&runner), Bore::Cold);
    play(&mut runner, 60, "[]");
    assert_eq!(near_it(&runner).len(), 2, "it needs coal");
    give(&mut runner, "coal", 2);
    give(&mut runner, "stone", 2);
    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    assert_eq!((count(&runner, "coal"), count(&runner, "stone")), (0, 2));
    assert_eq!(bore(&runner), Bore::Digging);
    let noises = play(&mut runner, 600, "[]");
    assert_eq!(noises.iter().filter(|&&n| n == Noise::Break).count(), 4);
    assert_eq!(
        bore(&runner),
        Bore::Done,
        "crystal is too hard, the rest too far"
    );
    let station = &runner.game.base.stations[1];
    assert_eq!(station.store.get(TANK).unwrap().count, 2, "it found one");
    assert_eq!(station.store.count(copper_ore), 3);
    assert!(!station.works());
    // It takes what it dug up, not the coal.
    assert_eq!(press(&mut runner, "Other"), [Noise::Move]);
    assert_eq!((count(&runner, "copper"), count(&runner, "coal")), (3, 0));

    know(&mut runner, "overdrive");
    let crystals = item(&runner, "crystal");
    assert_eq!(near_it(&runner), [(copper_ore, 1), (crystals, 1)]);
    play(&mut runner, 400, "[]");
    assert_eq!(runner.game.base.stations[1].store.count(crystals), 1);
    assert_eq!(bore(&runner), Bore::Done);
    assert_eq!(ask(&mut runner, Order::PackUp), [Noise::Build]);
    let back = ["rig", "crystal", "copper"].map(|name| count(&runner, name));
    assert_eq!(back, [1, 1, 4]);
}

#[test]
fn a_full_auto_drill_waits_until_it_is_emptied() {
    let mut runner = at_a(Machine::Rig, 60);
    let game = &mut runner.game;
    let mouth = TilePos::at(game.base.stations[1].mouth());
    let copper = game.tiles.find("copper").unwrap();
    game.grid.set_front(mouth.offset(0, 1), copper);
    let ore = game.items.find("copper").unwrap();
    let coal = game.items.find("coal").unwrap();
    let store = &mut game.base.stations[1].store;
    store.put(&game.items, Stack::new(coal, 5)).unwrap();
    store.make(&game.items, Stack::new(ore, 240)).unwrap();
    play(&mut runner, 200, "[]");
    let station = &runner.game.base.stations[1];
    assert_eq!(runner.game.bore(station), Bore::Full);
    assert_eq!(station.store.count(coal), 5, "it burns nothing meanwhile");
    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Other"), [Noise::Move]);
    assert_eq!(count(&runner, "copper"), 166, "as much as the hold takes");
    play(&mut runner, 300, "[]");
    assert_eq!(front(&runner, mouth.offset(0, 1)), Kind::AIR);
}

fn front(runner: &Runner, pos: TilePos) -> Kind {
    runner.game.grid.get(pos).unwrap().front
}

#[test]
fn a_charging_post_burns_coal_only_for_the_robot() {
    let mut runner = at_a(Machine::Post, 60);
    let tank = |runner: &Runner| {
        let coal = runner.game.base.stations[1].store.get(TANK);
        coal.map_or(0, |stack| stack.count)
    };
    runner.game.power = 0.5;
    play(&mut runner, 30, "[]");
    assert!(!runner.game.base.charging, "it has no coal");
    give(&mut runner, "coal", 10);
    press(&mut runner, "Use");
    press(&mut runner, "Use");
    let before = runner.game.power;
    play(&mut runner, 60, "[]");
    assert!(runner.game.base.charging);
    assert!(runner.game.power > before + 0.2);
    play(&mut runner, 120, "[]");
    assert!(runner.game.power >= 1.0 && !runner.game.base.charging);
    let left = tank(&runner);
    assert!(left >= 8);
    play(&mut runner, 300, "[]");
    assert_eq!(tank(&runner), left);
}

#[test]
fn daylight_charges_solar_panels() {
    let gain = |solar: bool, deep: i32| {
        let mut runner = at_a(Machine::Lab, deep);
        if solar {
            know(&mut runner, "solar");
        }
        runner.game.power = 0.2;
        play(&mut runner, 300, "[]");
        (runner.game.power, runner.game.sunned())
    };
    let (alone, _) = gain(false, 0);
    let (sunny, on) = gain(true, 0);
    assert!(on && sunny > alone + 0.25, "{sunny} {alone}");
    let (dark, on) = gain(true, 60);
    assert!(!on && dark < alone + 0.01);
}

#[test]
fn a_better_robot_flies_longer_and_faster() {
    let fly = |known: &[&str]| {
        let mut runner = at_a(Machine::Lab, 0);
        for name in known {
            know(&mut runner, name);
        }
        let from = runner.game.body.pos.y;
        let up = "[(from: 0, to: 0, press: [Jump]), (from: 0, to: 119, hold: [Jump])]";
        play(&mut runner, 120, up);
        (from - runner.game.body.pos.y, 1.0 - runner.game.power)
    };
    let (high, used) = fly(&[]);
    let (same, half) = fly(&["cells"]);
    assert!((same - high).abs() < 1e-9 && half < used * 0.55);
    let (higher, _) = fly(&["jets"]);
    assert!(higher > high * 1.6, "{higher} {high}");
}

#[test]
fn a_charge_goes_towards_the_pointer_and_down_to_the_ground() {
    let mut runner = at_a(Machine::Lab, 0);
    let floor = runner.game.base.stations[1].at.y + 4;
    let feet = TilePos::at(runner.game.body.pos);
    // What it points at, in tiles from the robot, and how far aside it lands.
    for (aim, aside) in [
        ((-3.0, 1.0), 3),
        ((-30.0, 0.0), 5),
        ((-3.0, 6.0), 1),
        ((-3.0, -3.0), 3),
        ((0.0, 9.0), 0),
    ] {
        runner.game.aim.x = (aim.0 * 16.0) as i32;
        runner.game.aim.y = (aim.1 * 16.0) as i32;
        let at = runner.game.charge_spot().unwrap();
        assert_eq!(at.y, floor - 1, "{aim:?}");
        assert!((feet.x - at.x - aside).abs() <= 1, "{aim:?} {at:?}");
    }
}

#[test]
fn a_charge_blows_a_hole_and_sets_off_the_next() {
    let mut runner = at_a(Machine::Lab, 0);
    give(&mut runner, "charge", 2);
    let charge = KIT.iter().position(|(name, _)| *name == "Blasting charge");
    assert_eq!(runner.game.bar().get(4).copied(), charge);
    assert_eq!(press(&mut runner, "Fifth"), []);
    // On the floor two tiles to the left and two more tiles on.
    let lab = runner.game.base.stations[1].at;
    let [first, second] = [lab.offset(-4, 3), lab.offset(-7, 3)];
    for at in [first, second] {
        let to = at.center() - runner.game.body.pos;
        runner.game.aim.x = (to.x * 16.0) as i32;
        runner.game.aim.y = (to.y * 16.0) as i32;
        assert_eq!(press(&mut runner, "Dig"), [Noise::Place]);
        play(&mut runner, 20, "[]");
    }
    assert_eq!(count(&runner, "charge"), 0);
    assert_eq!(KIT[runner.game.held].0, "Pickaxe", "there are none left");
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(again.game.charges, runner.game.charges);

    let noises = play(&mut runner, u64::from(FUSE) - 41, "[]");
    assert_eq!(noises, [Noise::Blast]);
    assert!(runner.game.body.vel.x > 5.0, "it pushes");
    assert!(runner.game.drops.len() > 10);
    let noises = play(&mut runner, 8, "[]");
    assert!(noises.contains(&Noise::Blast), "sooner than its own fuse");
    assert_eq!(front(&runner, first.offset(0, 3)), Kind::AIR);
    assert_eq!(runner.game.base.stations[1].at, lab);
    for x in 0..5 {
        let under = lab.offset(x, 4);
        assert!(runner.game.grid.solid(&runner.game.tiles, under), "{x}");
    }
}
