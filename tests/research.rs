//! What the research station finds out, and what comes of it.

use overburden::base::{CARBON, FUEL, IN, LANDING, Machine, OUT, Order, Page, Station};
use overburden::blast::{Charge, FUSE};
use overburden::game::{Act, KIT, Mine, Noise};
use overburden::items::Product;
use overburden::node::Node;
use overburden::research::{Branch, Gift, Standing, Topic};
use overburden::rig::{Bore, STASH, TANK};
use oxel_core::{Command, InputScript, SimRunner};
use oxel_inventory::ItemId;
use oxel_inventory::container::{Container, Rule, Stack};
use oxel_tiles::glam::DVec2;
use oxel_tiles::{Aim, Body, Kind, TilePos, Way};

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
    let mut chain = vec![topic(runner, name)];
    let mut next = 0;
    while let Some(&index) = chain.get(next) {
        chain.extend(&runner.game.topics[index].after);
        next += 1;
    }
    // From the top down, for what comes first stands above.
    chain.sort_unstable();
    chain.dedup();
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
    for index in chain {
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

/// Everything that has to be known before a topic, from the top down.
fn before(game: &Mine, topic: usize) -> Vec<usize> {
    let mut all = game.topics[topic].after.clone();
    let mut next = 0;
    while let Some(&index) = all.get(next) {
        all.extend(&game.topics[index].after);
        next += 1;
    }
    all.sort_unstable();
    all.dedup();
    all
}

#[test]
fn topics_lead_deeper_and_keep_out_of_each_others_way() {
    let game = Runner::new(7).unwrap().game;
    for (index, topic) in game.topics.iter().enumerate() {
        let name = &topic.name;
        let sample = game.items.get(topic.takes[0].0).unwrap();
        assert!(sample.kind.rock && sample.kind.layer == Some(topic.layer));
        assert_eq!(topic.after.is_empty(), topic.row == 0, "{name}");
        for above in topic.after.iter().map(|&above| &game.topics[above]) {
            assert!(above.row < topic.row && above.layer <= topic.layer);
            assert!(above.coins < topic.coins, "{name}");
            // The line goes straight down to the row above this one.
            let between = above.row + 1..topic.row;
            let mut others = game.topics.iter();
            let blocks = |other: &Topic| between.contains(&other.row) && other.at == above.at;
            assert!(!others.any(blocks), "{name}");
        }
        for other in &game.topics[..index] {
            let near = other.row == topic.row && other.at.abs_diff(topic.at) < 2;
            assert!(!near, "{name} is on top of {}", other.name);
        }
    }
    for layer in 0..game.strata.len() {
        let topics = game.topics.iter().filter(|topic| topic.layer == layer);
        assert!(topics.count() >= 4, "{layer}");
    }
    for branch in Branch::ALL {
        let mut topics = game.topics.iter();
        assert!(topics.any(|topic| topic.row == 0 && topic.branch == branch));
    }
}

#[test]
fn nothing_needs_what_only_comes_after_it() {
    let game = Runner::new(7).unwrap().game;
    let made = [
        ("dirt", "brick"),
        ("copper", "copper_bar"),
        ("iron", "iron_bar"),
        ("gold", "gold_bar"),
        ("iron_bar", "steel"),
        ("crystal", "lens"),
    ];
    for (index, topic) in game.topics.iter().enumerate() {
        // What there is down to the layer of a topic, and what is made of it with
        // what has to be known by then.
        let known = before(&game, index);
        let mut have: Vec<ItemId> = game.items.iter().map(|(id, _)| id).collect();
        have.retain(|&id| {
            let layer = game.items.get(id).unwrap().kind.layer;
            layer.is_some_and(|layer| layer <= topic.layer.max(1))
        });
        for (from, to) in made {
            let gift = Gift::Recipe(to.to_owned());
            let mut topics = game.topics.iter().enumerate();
            let secret = topics.any(|(i, topic)| topic.gives == gift && !known.contains(&i));
            let [from, to] = [from, to].map(|name| game.items.find(name).unwrap());
            if have.contains(&from) && !secret {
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
fn a_topic_with_two_above_it_waits_for_both() {
    let mut runner = at_a(Machine::Lab, 0);
    let [hammer, steel, pistons] = ["hammer", "steel", "pistons"].map(|name| topic(&runner, name));
    assert_eq!(runner.game.standing(pistons), Standing::After(hammer));
    know(&mut runner, "hammer");
    assert_eq!(runner.game.standing(pistons), Standing::After(steel));
    know(&mut runner, "steel");
    assert_eq!(runner.game.standing(pistons), Standing::Open);
    assert_eq!(runner.game.perks.rig.power, 1.1);
    know(&mut runner, "pistons");
    assert_eq!(runner.game.perks.rig.power, 2.2);
    know(&mut runner, "overdrive");
    let rig = runner.game.perks.rig;
    assert_eq!((rig.power, rig.tier), (4.4, 2));
}

#[test]
fn studying_takes_money_and_goods_and_opens_the_next_topic() {
    let mut runner = at_a(Machine::Lab, 0);
    let [racks, frame] = ["racks", "frame"].map(|name| topic(&runner, name));
    assert_eq!(runner.game.standing(racks), Standing::Open);
    assert_eq!(runner.game.standing(frame), Standing::After(racks));
    // Part of it is in the pod.
    give(&mut runner, "dirt", 100);
    store(&mut runner, "copper_bar", 7);
    runner.game.money = 199;
    assert_eq!(press(&mut runner, "Use"), [Noise::Open]);
    assert_eq!(runner.game.base.desk.unwrap().plan, racks);
    assert_eq!(press(&mut runner, "Use"), [Noise::Refuse], "it costs 200");
    runner.game.money = 250;
    assert!(runner.game.can_study(racks) && !runner.game.can_study(frame));
    assert_eq!(ask(&mut runner, Order::Study(frame)), [Noise::Refuse]);
    assert_eq!(press(&mut runner, "Use"), [Noise::Study]);
    assert_eq!((runner.game.money, count(&runner, "dirt")), (50, 40));
    let bars = item(&runner, "copper_bar");
    assert_eq!(runner.game.supply(bars), 1);
    assert_eq!(runner.game.capacity(), 800);
    assert_eq!(runner.game.standing(racks), Standing::Known);
    assert_eq!(runner.game.standing(frame), Standing::Open);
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
        ("version: 7", "version: 4"),
        ("(\"heads\", [\"plain\", \"plain\", \"plain\"]),", ""),
        ("(\"charges\", []),", ""),
        ("(\"studied\", []),", ""),
        (
            ", \"steel\", \"lens\", \"charge\", \"stone_platform\", \"belt\", \"steel_belt\", \"loader\", \"steel_loader\", \"splitter\", \"hatch\", \"duct\", \"furnace\", \"blast_furnace\", \"winch\", \"lab\", \"rig\", \"door\", \"post\"",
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
    let secrets = |game: &Mine| -> Vec<(usize, usize)> {
        let plans = 0..game.plans.len();
        plans
            .filter_map(|plan| Some((plan, game.secret(plan)?)))
            .filter(|&(_, topic)| matches!(game.topics[topic].gives, Gift::Plans(_)))
            // Those of steel wait for the furnace that makes it.
            .filter(|&(plan, _)| !matches!(game.plans[plan].makes, Product::Head(..)))
            .collect()
    };
    let mut all = secrets(&runner.game);
    assert_eq!(
        all.len(),
        8,
        "charges, posts, auto drills, blast furnaces, two things of steel, ducts and the laser"
    );
    // One topic comes after the other.
    all.sort_by_key(|&(_, topic)| runner.game.topics[topic].row);
    for (plan, secret) in all {
        let takes = runner.game.plans[plan].takes.clone();
        for &(item, count) in &takes {
            let game = &mut runner.game;
            let pod = &mut game.base.stations[0].store;
            pod.put(&game.items, Stack::new(item, count)).unwrap();
        }
        let known = runner.game.studied[secret];
        assert_eq!(runner.game.can_build(plan), known);
        let name = runner.game.topics[secret].name.clone();
        know(&mut runner, &name);
        assert!(runner.game.can_build(plan), "{name}");
        let has = |runner: &Runner| match runner.game.plans[plan].makes {
            Product::Item(item) => runner.game.hold.count(item),
            Product::Tool(tool) => u64::from(runner.game.tools[tool]),
            Product::Head(..) => unreachable!("{name} gives a tool or an item"),
        };
        press(&mut runner, "Use");
        assert_eq!(ask(&mut runner, Order::Build(plan)), [Noise::Build]);
        ask(&mut runner, Order::Close);
        assert_eq!(has(&runner), runner.game.plans[plan].count, "{name}");
    }
    assert_eq!(secrets(&runner.game), []);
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
    assert_eq!(count(&runner, "iron_bar"), 5, "it makes no steel");
    // Four pieces in the time of two, twice over.
    let noises = play(&mut runner, 722, "[]");
    assert_eq!(noises, [Noise::Made, Noise::Made]);
    press(&mut runner, "Other");
    assert_eq!(
        (count(&runner, "copper_bar"), count(&runner, "copper")),
        (6, 0)
    );
}

#[test]
fn a_blast_furnace_makes_steel_from_bars_and_coal() {
    let mut runner = at_a(Machine::BlastFurnace, 0);
    know(&mut runner, "steel");
    give(&mut runner, "coal", 11);
    give(&mut runner, "iron_bar", 12);
    press(&mut runner, "Use");
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    let there = |runner: &Runner, slot: usize| {
        let stack = runner.game.base.stations[1].store.get(slot);
        stack.map_or(0, |stack| stack.count)
    };
    play(&mut runner, 30, "[]");
    // One burns already.
    assert_eq!([FUEL, CARBON].map(|slot| there(&runner, slot)), [5, 5]);
    // A piece burns for as long as steel takes, which takes another.
    let noises = play(&mut runner, 5 * 1200, "[]");
    assert_eq!(noises, [Noise::Made; 5]);
    assert_eq!(there(&runner, OUT), 5);
    let left = there(&runner, FUEL) + there(&runner, CARBON);
    assert_eq!(left, 1, "that isn't enough for another");
    let noises = play(&mut runner, 1300, "[]");
    assert_eq!(noises, [Noise::Alarm], "it says so");
    assert_eq!((there(&runner, IN), there(&runner, OUT)), (2, 5));
    give(&mut runner, "coal", 1);
    press(&mut runner, "Use");
    assert_eq!(play(&mut runner, 1210, "[]"), [Noise::Made]);
    press(&mut runner, "Other");
    assert_eq!(count(&runner, "steel"), 6);
    assert!((IN..=CARBON).all(|slot| there(&runner, slot) == 0));
}

#[test]
fn a_furnace_that_made_steel_gives_its_bars_back() {
    let mut runner = at_a(Machine::Furnace, 0);
    let bars = item(&runner, "iron_bar");
    know(&mut runner, "steel");
    // As it was before there were blast furnaces.
    let furnace = &mut runner.game.base.stations[1];
    let mut slots = furnace.store.slots().to_vec();
    slots[IN].stack = Some(Stack::new(bars, 7));
    slots[IN].filter = Some(Rule::Only(vec![bars]));
    furnace.store = Container::fixed(slots);
    furnace
        .melt
        .put(&runner.game.items, Stack::new(bars, 1))
        .unwrap();
    let new = Runner::load(&runner.save().unwrap()).unwrap();
    let [pod, furnace] = &new.game.base.stations[..] else {
        panic!("a pod and a furnace");
    };
    assert_eq!(pod.store.count(bars), 8);
    assert!(furnace.store.is_empty() && furnace.melt.is_empty());
    assert_eq!(furnace.store.slots()[IN].filter, None);
}

/// Puts the robot on top of a node of an ore, in a cave of its own.
fn at_a_node(ore: &str) -> (Runner, Node) {
    let mut runner = Runner::new(7).unwrap();
    play(&mut runner, u64::from(LANDING), "[]");
    let game = &mut runner.game;
    let kind = game.tiles.find(ore).unwrap();
    let node = *game.nodes.iter().find(|node| node.ore == kind).unwrap();
    for x in -8..11 {
        for y in -9..0 {
            game.grid.set_front(node.at.offset(x, y), Kind::AIR);
        }
        for y in 0..2 {
            let pos = node.at.offset(x, y);
            if !node.covers(pos) {
                game.grid.set_front(pos, kind);
            }
        }
    }
    let feet = DVec2::new(f64::from(node.at.x) - 1.5, f64::from(node.at.y) - 0.01);
    game.body = Body::standing(feet, DVec2::new(1.25, 2.4));
    play(&mut runner, 10, "[]");
    (runner, node)
}

/// Aims at a point and places the auto drill in the hold.
fn place_a_rig(runner: &mut Runner, to: DVec2) -> Vec<Noise> {
    let game = &mut runner.game;
    let bar = game.bar();
    let rig = (KIT.iter()).position(|(name, _)| *name == "Auto drill");
    assert!(rig.is_some_and(|rig| bar.contains(&rig)), "it is at hand");
    game.held = rig.unwrap();
    game.aim = Aim::from_offset(to - game.body.pos);
    press(runner, "Dig")
}

#[test]
fn an_auto_drill_goes_on_a_node_and_nowhere_else() {
    let (mut runner, node) = at_a_node("copper");
    give(&mut runner, "rig", 2);
    // The ground eight tiles away is no good.
    let away = node.middle() + DVec2::new(-8.0, -1.0);
    assert_eq!(place_a_rig(&mut runner, away), [Noise::Refuse]);
    // Under a roof that is too low it doesn't fit.
    let stone = runner.game.tiles.find("stone").unwrap();
    let roof = node.at.offset(1, -4);
    runner.game.grid.set_front(roof, stone);
    let near = node.middle() + DVec2::new(1.0, -2.0);
    let site = (node.seat(), false);
    assert_eq!(place_a_rig(&mut runner, near), [Noise::Refuse]);
    assert_eq!(runner.game.site(Machine::Rig), site);
    runner.game.grid.set_front(roof, Kind::AIR);
    assert_eq!(place_a_rig(&mut runner, near), [Noise::Build]);
    let station = &runner.game.base.stations[1];
    assert_eq!((station.at, count(&runner, "rig")), (node.seat(), 1));
    assert_eq!(runner.game.node_under(station), Some(&node));
    assert_eq!(
        place_a_rig(&mut runner, near),
        [Noise::Refuse],
        "one to a node"
    );
    // A node in the middle of the rock has to be dug free first.
    let hidden = runner.game.nodes.iter().find(|other| **other != node);
    let hidden = *hidden.unwrap();
    let feet = hidden.middle() + DVec2::new(0.0, -6.0);
    runner.game.body = Body::standing(feet, DVec2::new(1.25, 2.4));
    runner.game.aim = Aim::from_offset(hidden.middle() - runner.game.body.pos);
    assert_eq!(runner.game.site(Machine::Rig), (hidden.seat(), false));
}

/// Digs at something with a tool for so many ticks.
fn dig_at(runner: &mut Runner, tool: usize, to: DVec2, ticks: u64) -> Vec<Noise> {
    runner.game.held = tool;
    runner.game.aim = Aim::from_offset(to - runner.game.body.pos);
    let hold = format!("[(from: 0, to: {}, hold: [Dig])]", ticks - 1);
    play(runner, ticks, &hold)
}

#[test]
fn a_node_is_slow_by_hand_and_stays_whole() {
    // For each tool the least and the most pieces in a minute.
    let ores = [
        ("coal", [(4, 6), (14, 15), (28, 30)]),
        ("iron", [(0, 0), (7, 9), (15, 17)]),
        ("crystal", [(0, 0), (0, 0), (2, 3)]),
    ];
    for (ore, paces) in ores {
        for (tool, (least, most)) in paces.into_iter().enumerate() {
            let (mut runner, node) = at_a_node(ore);
            // A better tool takes the place of the drill.
            runner.game.tools = [true, tool == 1, tool == 2];
            runner.game.body.pos.x = node.middle().x;
            let before = count(&runner, ore);
            let noises = dig_at(&mut runner, tool, node.middle(), 60 * 60);
            let got = count(&runner, ore) - before;
            assert!((least..=most).contains(&got), "{got} {ore} with {tool}");
            assert_eq!(noises.contains(&Noise::TooHard), most == 0);
            assert!(node.tiles().all(|pos| front(&runner, pos) == node.tile));
        }
    }
}

#[test]
fn a_node_is_left_alone_unless_the_player_points_at_it() {
    let (mut runner, node) = at_a_node("coal");
    runner.game.tools = [true; 3];
    // Pointing at the lower half from the side is good enough.
    // So is the far end of it while the near one is in reach.
    let low = node.middle() + DVec2::new(1.3, 0.5);
    for away in [1.5, 4.0] {
        runner.game.body.pos.x = f64::from(node.at.x) - away;
        let noises = dig_at(&mut runner, 1, low, 200);
        assert!(noises.contains(&Noise::Break), "{away}");
        for x in 1..5 {
            assert_ne!(front(&runner, node.at.offset(-x, 0)), Kind::AIR);
        }
    }
    runner.game.body.pos.x = node.middle().x;
    // It is what the robot hits on the way to what is below it.
    let below = node.middle() + DVec2::new(0.0, 1.5);
    let noises = dig_at(&mut runner, 1, below, 200);
    assert!(noises.contains(&Noise::TooHard) && !noises.contains(&Noise::Break));
    // An auto drill has it for itself.
    drill_at(&mut runner, node);
    press(&mut runner, "Use");
    let noises = dig_at(&mut runner, 1, node.middle(), 200);
    assert!(noises.contains(&Noise::TooHard) && !noises.contains(&Noise::Break));
    // And blasts do nothing to it.
    let at = node.at.offset(1, -1);
    runner.game.charges.push(Charge { at, left: 1 });
    play(&mut runner, 10, "[]");
    let whole = node.tiles().all(|pos| runner.game.node_at(pos).is_some());
    assert!(whole && node.tiles().all(|pos| front(&runner, pos) == node.tile));
}

/// Puts an auto drill on the node and opens it.
fn drill_at(runner: &mut Runner, node: Node) {
    let game = &mut runner.game;
    let station = Station::new(Machine::Rig, node.seat(), &game.items, &game.recipes);
    game.base.stations.push(station);
    assert_eq!(press(runner, "Use"), [Noise::Open]);
}

fn bore(runner: &Runner) -> Bore {
    runner.game.bore(&runner.game.base.stations[1])
}

#[test]
fn an_auto_drill_digs_for_as_long_as_it_has_coal() {
    let (mut runner, node) = at_a_node("copper");
    drill_at(&mut runner, node);
    let copper = item(&runner, "copper");
    let rig = |runner: &Runner| runner.game.base.stations[1].clone();
    let ticks = runner.game.yields(&rig(&runner)).unwrap();
    assert_eq!(ticks, (copper, 284));
    assert_eq!(bore(&runner), Bore::Cold);
    play(&mut runner, 600, "[]");
    assert_eq!(rig(&runner).store.count(copper), 0, "it needs coal");
    give(&mut runner, "coal", 2);
    assert_eq!(press(&mut runner, "Use"), [Noise::Move]);
    assert_eq!(bore(&runner), Bore::Digging);
    // Two pieces of coal last forty seconds.
    play(&mut runner, 1200, "[]");
    assert!(rig(&runner).works());
    play(&mut runner, 1800, "[]");
    assert_eq!(rig(&runner).store.count(copper), 8);
    assert_eq!(bore(&runner), Bore::Cold);
    assert!(!rig(&runner).works());
    // It takes what came up, and the node is as good as ever.
    assert_eq!(press(&mut runner, "Other"), [Noise::Move]);
    assert_eq!(count(&runner, "copper"), 8);
    assert_eq!(ask(&mut runner, Order::PackUp), [Noise::Build]);
    assert_eq!(count(&runner, "rig"), 1);
    assert_eq!(runner.game.site(Machine::Rig).0, node.seat());
}

#[test]
fn an_auto_drill_on_coal_feeds_itself() {
    let (mut runner, node) = at_a_node("coal");
    drill_at(&mut runner, node);
    play(&mut runner, 600, "[]");
    assert_eq!(bore(&runner), Bore::Cold, "not without a first piece");
    give(&mut runner, "coal", 1);
    press(&mut runner, "Use");
    play(&mut runner, 240 * 100, "[]");
    let store = &runner.game.base.stations[1].store;
    assert_eq!(bore(&runner), Bore::Digging);
    let (tank, stash) = (store.get(TANK).unwrap(), store.get(STASH).unwrap());
    // It burnt 20 of a hundred, and keeps a few for later.
    assert!((9..=10).contains(&tank.count), "{tank:?}");
    assert!((69..=72).contains(&stash.count), "{stash:?}");
    // It rests once there is no room, and burns nothing.
    play(&mut runner, 240 * 250, "[]");
    assert_eq!(bore(&runner), Bore::Full);
    let before = runner.game.base.stations[1].clone();
    assert_eq!(before.store.get(STASH).unwrap().count, 200);
    play(&mut runner, 2400, "[]");
    assert_eq!(runner.game.base.stations[1], before);
}

#[test]
fn dirt_and_stone_have_nodes_too() {
    for (rock, pace) in [("dirt", 40), ("stone", 20)] {
        let (mut runner, node) = at_a_node(rock);
        let game = &mut runner.game;
        let mut rig = Station::new(Machine::Rig, node.seat(), &game.items, &game.recipes);
        let coal = Stack::new(game.items.find("coal").unwrap(), 3);
        assert_eq!(rig.store.put_in(&game.items, TANK, coal), 3);
        game.base.stations.push(rig);
        let last = game.base.stations.len() - 1;
        // For a minute.
        play(&mut runner, 60 * 60, "[]");
        let game = &runner.game;
        let stash = game.base.stations[last].store.get(STASH).unwrap();
        assert_eq!(stash.item, game.items.find(rock).unwrap());
        // The last piece may still be on its way.
        assert!(stash.count.abs_diff(pace) <= 1, "{} {rock}", stash.count);
        assert!(node.tiles().all(|pos| game.node_at(pos).is_some()));
    }
}

#[test]
fn crystal_nodes_take_better_drills() {
    let (mut runner, node) = at_a_node("crystal");
    drill_at(&mut runner, node);
    give(&mut runner, "coal", 5);
    press(&mut runner, "Use");
    assert_eq!(bore(&runner), Bore::Hard);
    play(&mut runner, 600, "[]");
    assert_eq!(count(&runner, "coal"), 0);
    let coal = item(&runner, "coal");
    let left = runner.game.base.stations[1].store.count(coal);
    assert_eq!(left, 5, "it burns nothing");
    know(&mut runner, "overdrive");
    assert_eq!(bore(&runner), Bore::Digging);
    play(&mut runner, 720, "[]");
    let crystal = item(&runner, "crystal");
    assert_eq!(runner.game.base.stations[1].store.count(crystal), 2);
}

#[test]
fn a_node_that_an_older_world_has_no_room_for_moves_to_untouched_rock() {
    let (mut runner, node) = at_a_node("iron");
    let all = runner.game.nodes.clone();
    drill_at(&mut runner, node);
    give(&mut runner, "coal", 3);
    press(&mut runner, "Use");
    let same = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(same.game.nodes, all);
    assert_eq!(same.game.base.stations.len(), 2);
    // A tunnel went through here, and the drill just stood on the ground.
    runner.game.grid.set_front(node.at.offset(2, 1), Kind::AIR);
    let old = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(front(&old, node.at), node.ore);
    assert_eq!(old.game.base.stations.len(), 1);
    let pod = &old.game.base.stations[0].store;
    let back = ["rig", "coal"].map(|name| pod.count(item(&old, name)));
    assert_eq!(back, [1, 2], "one piece was burning");

    let nodes = &old.game.nodes;
    assert_eq!(nodes.len(), all.len());
    let new: Vec<_> = nodes.iter().filter(|node| !all.contains(node)).collect();
    let [new] = new[..] else {
        panic!("{new:?}");
    };
    assert_eq!(new.ore, node.ore);
    assert!(new.middle().distance(node.middle()) < 40.0, "{new:?}");
    assert!(new.tiles().all(|pos| front(&old, pos) == node.tile));
    let mut others = nodes.iter().filter(|other| *other != new);
    assert!(others.all(|other| other.middle().distance(new.middle()) >= 24.0));
    let around = (-6..=6).flat_map(|y| (-6..=6).map(move |x| new.at.offset(x, y)));
    assert!(around.filter(|&pos| front(&old, pos) == new.ore).count() >= 30);
    // It stays there.
    let mut again = Runner::load(&old.save().unwrap()).unwrap();
    assert_eq!(again.game.nodes, *nodes);
    assert_eq!(again.game.grid, old.game.grid);
    // Until that spot is needed too.
    again.game.grid.set_front(new.at, Kind::AIR);
    let last = Runner::load(&again.save().unwrap()).unwrap();
    assert_eq!(last.game.nodes.len(), all.len());
    assert!(!last.game.nodes.contains(new));
}

#[test]
fn a_node_does_not_take_the_place_of_what_was_built_there() {
    let (mut runner, node) = at_a_node("copper");
    let all = runner.game.nodes.len();
    let at = node.at.offset(1, 0);
    assert!(runner.game.base.belts.lay(at, Way::Right));
    let old = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(old.game.nodes.len(), all);
    assert!(!old.game.nodes.contains(&node));
    assert!(old.game.base.belts.has(at));
    assert_ne!(front(&old, at), node.tile);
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
    assert_eq!(runner.game.bar().get(5).copied(), charge);
    assert_eq!(press(&mut runner, "Sixth"), []);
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
