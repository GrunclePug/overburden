//! Hatches, ducts and what filters pick, without a window.

use overburden::base::{Desk, IN, LANDING, Machine, OUT, Order, Page, Station};
use overburden::game::{Act, Held, KIT, Mine, Noise};
use overburden::hatch::{LINE, Pick, Stays};
use overburden::items::Group;
use overburden::setup::{Copied, Sides, Sort, flip, flip_group};
use oxel_core::{InputFrame, SimRunner};
use oxel_inventory::container::{Container, Stack};
use oxel_inventory::{Filter, ItemId};
use oxel_tiles::{Aim, Joint, Kind, Rank, TilePos, Way};

type Runner = SimRunner<Mine>;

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

fn store(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    let pod = &mut game.base.stations[0].store;
    pod.put(&game.items, stack).unwrap();
}

fn give(runner: &mut Runner, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let game = &mut runner.game;
    game.hold.put(&game.items, stack).unwrap();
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

/// Plays a tick with these held down, and says what was heard.
fn press(runner: &mut Runner, held: &[Act], new: &[Act]) -> Vec<Noise> {
    let bits = |acts: &[Act]| acts.iter().fold(0, |bits, &act| bits | 1 << act as u64);
    let frame = InputFrame::new(bits(held) | bits(new), bits(new), [0, 0]);
    runner.step(&frame).unwrap();
    runner.game.events.iter().map(|event| event.noise).collect()
}

/// Presses a button over the first tile and lets go over the last.
fn drag(runner: &mut Runner, act: Act, over: &[TilePos]) {
    for (tick, &at) in over.iter().enumerate() {
        point(runner, at);
        let new: &[Act] = if tick == 0 { &[act] } else { &[] };
        press(runner, &[act], new);
    }
    press(runner, &[], &[]);
}

fn click(runner: &mut Runner, order: Order) -> Vec<Noise> {
    let frame = InputFrame::new(0, 0, [0, 0]).with_command(Some(order.into()));
    runner.step(&frame).unwrap();
    runner.game.events.iter().map(|event| event.noise).collect()
}

/// Places what is in hand on a tile.
fn place(runner: &mut Runner, at: TilePos) -> Vec<Noise> {
    point(runner, at);
    let noises = press(runner, &[], &[Act::Dig]);
    press(runner, &[], &[]);
    noises
}

/// Places a hatch and lines these up in its window.
fn hatch(runner: &mut Runner, at: TilePos, line: &[Order]) -> usize {
    give(runner, "hatch", 1);
    hold(runner, Held::Machine(Machine::Hatch));
    assert_eq!(place(runner, at), [Noise::Build]);
    let index = runner.game.base.stations.len() - 1;
    hold(runner, Held::Nothing);
    place(runner, at);
    assert_eq!(runner.game.base.desk.unwrap().station, index);
    for &order in line {
        assert_eq!(click(runner, order), [Noise::Move]);
    }
    click(runner, Order::Close);
    index
}

/// Lays belts one after the other.
fn lay(runner: &mut Runner, from: TilePos, way: Way, long: i32) {
    let (dx, dy) = way.step();
    for i in 0..long {
        let at = from.offset(dx * i, dy * i);
        runner.game.base.belts.lay(at, way);
    }
}

/// What comes to the end of a belt in so many ticks.
fn collect(runner: &mut Runner, end: TilePos, ticks: u64) -> Vec<ItemId> {
    let mut all = Vec::new();
    for _ in 0..ticks {
        wait(runner, 1);
        all.extend(runner.game.base.belts.pick(end, |_| true));
    }
    all
}

fn count(all: &[ItemId], one: ItemId) -> usize {
    all.iter().filter(|&&item| item == one).count()
}

fn is_joined(runner: &Runner, index: usize) -> bool {
    runner.game.base.stations[index].host == Some(0)
}

#[test]
fn a_hatch_on_the_pod_fills_conveyors_in_its_order() {
    let mut runner = start();
    let [coal, copper, iron] = ["coal", "copper", "iron"].map(|name| item(&runner, name));
    let at = runner.game.base.stations[0].at.offset(6, 2);
    let line = [coal, copper, copper].map(Order::Name);
    hatch(&mut runner, at, &line);
    lay(&mut runner, at.offset(1, 0), Way::Right, 4);
    lay(&mut runner, at.offset(0, -1), Way::Up, 4);
    // It leads there, but not away from the hatch.
    lay(&mut runner, at.offset(-1, 1), Way::Right, 1);
    store(&mut runner, "coal", 200);
    store(&mut runner, "copper", 200);
    let right = collect(&mut runner, at.offset(4, 0), 600);
    // A full conveyor carries 3.75 a second, and each gets the whole line.
    assert!((34..=38).contains(&right.len()), "{}", right.len());
    let mut threes = right.as_chunks().0.iter();
    assert!(threes.all(|three| *three == [coal, copper, copper]));
    let up = collect(&mut runner, at.offset(0, -4), 60);
    assert!(count(&up, coal) > 0 && count(&up, copper) > 0);

    // What storage has none of is left out.
    let short = &mut runner.game.base.stations[0].store;
    let left = short.count(coal);
    short.take(coal, left).unwrap();
    store(&mut runner, "iron", 50);
    collect(&mut runner, at.offset(4, 0), 100);
    let right = collect(&mut runner, at.offset(4, 0), 200);
    assert!(right.len() > 9 && right.iter().all(|&item| item == copper));
    assert_eq!(runner.game.stored(iron), 50);
}

#[test]
fn a_hatch_leaves_what_is_to_stay_in_storage() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let [iron, coal] = ["iron_bar", "coal"].map(|name| item(&runner, name));
    store(&mut runner, "iron_bar", 20);
    store(&mut runner, "coal", 20);
    runner.game.base.keeps.insert(iron, 15);
    let at = pod.offset(6, 3);
    let index = hatch(&mut runner, at, &[Order::Name(iron), Order::Name(coal)]);
    lay(&mut runner, at.offset(1, 0), Way::Right, 6);
    let end = at.offset(6, 0);
    // Of coal nothing was said, so all of that goes.
    let all = collect(&mut runner, end, 1200);
    assert_eq!((count(&all, iron), count(&all, coal)), (5, 20));
    assert_eq!(runner.game.stored(iron), 15);
    // What comes in on top of that leaves again, and the rest once it is told to.
    store(&mut runner, "iron_bar", 2);
    assert_eq!(collect(&mut runner, end, 600), [iron; 2]);
    runner.game.base.desk = Some(Desk {
        station: index,
        page: Page::Sell,
        plan: 0,
    });
    assert_eq!(click(&mut runner, Order::Drain(true)), [Noise::Move]);
    assert_eq!(click(&mut runner, Order::Drain(true)), [Noise::Refuse]);
    // It stays that way after a save and when the line changes, and can be copied.
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    click(&mut runner, Order::Cut(1));
    press(&mut runner, &[], &[Act::Copy]);
    click(&mut runner, Order::Close);
    assert!(runner.game.base.stations[index].outlet.drains);
    assert_eq!(
        runner.game.base.clip,
        Some(Copied::Drain(vec![Pick::Item(iron)]))
    );
    assert_eq!(collect(&mut runner, end, 1200), [iron; 15]);
    let other = hatch(&mut runner, pod.offset(6, 5), &[]);
    point(&mut runner, pod.offset(6, 5));
    press(&mut runner, &[], &[Act::Paste]);
    assert!(runner.game.base.stations[other].outlet.drains);
}

#[test]
fn a_hatch_holds_back_what_there_is_enough_of_the_product_of() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let [dirt, brick, coal] = ["dirt", "brick", "coal"].map(|name| item(&runner, name));
    store(&mut runner, "dirt", 20);
    store(&mut runner, "brick", 30);
    store(&mut runner, "coal", 5);
    let away = runner.game.body.pos;
    runner.game.body.pos = runner.game.base.stations[0].middle();
    runner.game.base.desk = Some(Desk {
        station: 0,
        page: Page::Limits,
        plan: 0,
    });
    assert_eq!(
        click(&mut runner, Order::Stop(brick, Some(30))),
        [Noise::Move]
    );
    assert_eq!(
        click(&mut runner, Order::Keep(dirt, Some(10))),
        [Noise::Move]
    );
    // The key for the main button ends it here.
    press(&mut runner, &[], &[Act::Use]);
    assert_eq!(runner.game.base.desk, None);
    runner.game.body.pos = away;
    let at = pod.offset(6, 3);
    let index = hatch(&mut runner, at, &[Order::Name(dirt), Order::Name(coal)]);
    lay(&mut runner, at.offset(1, 0), Way::Right, 6);
    let end = at.offset(6, 0);
    assert_eq!(collect(&mut runner, end, 1200), [coal; 5]);
    let stays = |runner: &Runner| {
        let hatch = &runner.game.base.stations[index];
        [dirt, coal].map(|item| runner.game.stays(hatch, item))
    };
    assert_eq!(
        stays(&runner),
        [Some(Stays::Enough(brick)), Some(Stays::Gone)]
    );
    // With one brick less it goes on, down to what is to stay.
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(runner.game.base.stops.get(&brick), Some(&30));
    runner.game.base.stations[0].store.take(brick, 1).unwrap();
    assert_eq!(collect(&mut runner, end, 1200), [dirt; 10]);
    assert_eq!(stays(&runner)[0], Some(Stays::Kept(10)));
    // A hatch that doesn't go by the limits lets all of it out.
    store(&mut runner, "brick", 1);
    runner.game.base.stations[index].outlet.drains = true;
    assert_eq!(collect(&mut runner, end, 1200), [dirt; 10]);
    assert_eq!(stays(&runner)[0], Some(Stays::Gone));
}

#[test]
fn a_group_in_the_line_takes_turns() {
    let mut runner = start();
    let [copper, iron, gold] = ["copper", "iron", "gold"].map(|name| item(&runner, name));
    let at = runner.game.base.stations[0].at.offset(6, 2);
    let line = [Order::Group(Group::Fuel), Order::Group(Group::Ore)];
    let hatch = hatch(&mut runner, at, &line);
    let outlet = &runner.game.base.stations[hatch].outlet;
    assert_eq!(outlet.line, [Pick::Any(Group::Fuel), Pick::Any(Group::Ore)]);
    lay(&mut runner, at.offset(1, 0), Way::Right, 3);
    lay(&mut runner, at.offset(0, 1), Way::Down, 3);
    for name in ["coal", "copper", "gold", "iron", "stone"] {
        store(&mut runner, name, 100);
    }
    let mut ends = [Vec::new(), Vec::new()];
    for _ in 0..800 {
        wait(&mut runner, 1);
        for (end, to) in ends.iter_mut().zip([at.offset(3, 0), at.offset(0, 3)]) {
            end.extend(runner.game.base.belts.pick(to, |_| true));
        }
    }
    // Both conveyors get some of everything.
    for end in &ends {
        let each = [copper, iron, gold].map(|ore| count(end, ore));
        assert!(each.iter().all(|&n| (7..=9).contains(&n)), "{each:?}");
        assert_eq!(count(end, item(&runner, "stone")), 0);
    }
}

#[test]
fn things_go_into_storage_through_a_hatch() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let coal = item(&runner, "coal");
    // One on the pod, and one that isn't joined to anything.
    let here = hatch(&mut runner, pod.offset(6, 3), &[]);
    let away = hatch(&mut runner, pod.offset(14, 3), &[]);
    assert!(is_joined(&runner, here) && !is_joined(&runner, away));
    for at in [pod.offset(9, 3), pod.offset(17, 3)] {
        lay(&mut runner, at, Way::Left, 3);
        for x in 0..3 {
            runner.game.base.belts.put(at.offset(-x, 0), coal);
        }
    }
    wait(&mut runner, 200);
    assert_eq!(runner.game.stored(coal), 3);
    // The robot can put its things in, too.
    give(&mut runner, "coal", 20);
    hold(&mut runner, Held::Nothing);
    place(&mut runner, pod.offset(14, 3));
    assert_eq!(click(&mut runner, Order::PutAll), [Noise::Refuse]);
    place(&mut runner, pod.offset(6, 3));
    assert_eq!(press(&mut runner, &[], &[Act::Other]), [Noise::Move]);
    assert_eq!(runner.game.stored(coal), 23);
    assert_eq!(press(&mut runner, &[], &[Act::Use]), [Noise::Close]);

    // Loaders take out of it and put into it like at the pod.
    let game = &mut runner.game;
    for y in [2, 4] {
        let at = pod.offset(6, y);
        let loader = Station::new(Machine::Loader, at, &game.items, &game.recipes);
        let way = Way::Up;
        game.base.stations.push(Station { way, ..loader });
    }
    lay(&mut runner, pod.offset(6, 1), Way::Up, 3);
    lay(&mut runner, pod.offset(8, 5), Way::Left, 3);
    let iron = item(&runner, "iron");
    runner.game.base.belts.put(pod.offset(8, 5), iron);
    hold(&mut runner, Held::Nothing);
    place(&mut runner, pod.offset(6, 2));
    assert_eq!(click(&mut runner, Order::Name(coal)), [Noise::Move]);
    let out = collect(&mut runner, pod.offset(6, -1), 300);
    assert!(out.len() > 3 && count(&out, coal) == out.len());
    assert_eq!(runner.game.stored(iron), 1);
}

#[test]
fn ducts_take_storage_along() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let coal = item(&runner, "coal");
    store(&mut runner, "coal", 100);
    let far = pod.offset(16, -3);
    let hatch = hatch(&mut runner, far, &[Order::Name(coal)]);
    lay(&mut runner, far.offset(0, -1), Way::Up, 4);
    assert_eq!(collect(&mut runner, far.offset(0, -4), 120), []);

    // Out of the pod to the right, and then up. A drag stays on its line.
    give(&mut runner, "duct", 30);
    hold(&mut runner, Held::Duct);
    drag(
        &mut runner,
        Act::Dig,
        &[pod.offset(5, 1), pod.offset(9, 2), pod.offset(16, 4)],
    );
    let ducts = &runner.game.base.ducts;
    assert_eq!(ducts.len(), 11, "the pod needs none");
    assert!((6..=16).all(|x| ducts.has(pod.offset(x, 1))));
    assert!(!is_joined(&runner, hatch));
    let corner = pod.offset(16, 1);
    drag(&mut runner, Act::Dig, &[corner, corner.offset(0, -3)]);
    assert_eq!(runner.game.base.ducts.len(), 14);
    assert!(is_joined(&runner, hatch));
    assert_eq!(runner.game.hold.count(item(&runner, "duct")), 16);
    assert!(collect(&mut runner, far.offset(0, -4), 300).len() > 9);

    // Conveyors pass before them, and the wrench takes those up first.
    let cross = pod.offset(10, 1);
    lay(&mut runner, cross.offset(0, -1), Way::Down, 3);
    hold(&mut runner, Held::Wrench);
    place(&mut runner, cross);
    assert!(!runner.game.base.belts.has(cross) && runner.game.base.ducts.has(cross));
    assert!(is_joined(&runner, hatch));
    place(&mut runner, cross);
    assert!(!runner.game.base.ducts.has(cross) && !is_joined(&runner, hatch));
    collect(&mut runner, far.offset(0, -4), 200);
    assert_eq!(collect(&mut runner, far.offset(0, -4), 120), []);

    // It is still cut after a save, and joined again once it is mended.
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    assert!(!is_joined(&runner, hatch));
    hold(&mut runner, Held::Duct);
    place(&mut runner, cross);
    assert!(is_joined(&runner, hatch));
    let mut runner = Runner::load(&runner.save().unwrap()).unwrap();
    assert!(is_joined(&runner, hatch));
    assert!(collect(&mut runner, far.offset(0, -4), 300).len() > 9);
    // The other button takes them up, and not what is before them.
    lay(&mut runner, cross.offset(0, -1), Way::Down, 3);
    hold(&mut runner, Held::Duct);
    drag(&mut runner, Act::Torch, &[cross, corner]);
    assert_eq!(runner.game.base.ducts.len(), 7);
    assert!(runner.game.base.belts.has(cross));
}

#[test]
fn a_line_goes_from_one_hatch_to_another() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let [coal, iron] = ["coal", "iron"].map(|name| item(&runner, name));
    let first = hatch(
        &mut runner,
        pod.offset(6, 0),
        &[coal, iron].map(Order::Name),
    );
    // There are only so many places, and each can be cleared.
    hold(&mut runner, Held::Nothing);
    place(&mut runner, pod.offset(6, 0));
    for _ in 2..LINE {
        assert_eq!(click(&mut runner, Order::Name(coal)), [Noise::Move]);
    }
    assert_eq!(click(&mut runner, Order::Name(coal)), [Noise::Refuse]);
    for _ in 2..LINE {
        assert_eq!(click(&mut runner, Order::Cut(2)), [Noise::Move]);
    }
    assert_eq!(click(&mut runner, Order::Cut(2)), [Noise::Refuse]);
    let belt = item(&runner, "belt");
    assert_eq!(click(&mut runner, Order::Name(belt)), [Noise::Refuse]);
    press(&mut runner, &[], &[Act::Copy]);
    click(&mut runner, Order::Close);
    // The next one placed gets it when there is one, and others by a key.
    let second = hatch(&mut runner, pod.offset(6, 3), &[]);
    point(&mut runner, pod.offset(6, 3));
    assert_eq!(press(&mut runner, &[], &[Act::Paste]), [Noise::Move]);
    give(&mut runner, "hatch", 1);
    point(&mut runner, pod.offset(6, 0));
    press(&mut runner, &[], &[Act::Copy]);
    assert_eq!(KIT[runner.game.held].1, Held::Machine(Machine::Hatch));
    place(&mut runner, pod.offset(6, 5));
    let stations = &runner.game.base.stations;
    let line = &stations[first].outlet.line;
    assert_eq!(line, &[Pick::Item(coal), Pick::Item(iron)]);
    assert_eq!(line, &stations[second].outlet.line);
    assert_eq!(line, &stations.last().unwrap().outlet.line);
}

#[test]
fn a_group_and_items_are_picked_together() {
    let runner = start();
    let items = &runner.game.items;
    let find = |name: &str| items.find(name).unwrap();
    let names = |filter: &Filter| -> Vec<&str> {
        let picked = filter.picked(items);
        picked
            .map(|id| &*items.get(id).unwrap().name)
            .collect::<Vec<_>>()
    };
    let mut filter = Filter::default();
    flip(&mut filter, items, find("copper"));
    flip(&mut filter, items, find("coal"));
    flip_group(&mut filter, items, Group::Ore);
    assert_eq!(
        names(&filter),
        ["coal", "copper", "iron", "gold", "crystal"]
    );
    assert!(!filter.has(find("copper")), "it is part of the group");
    // Without one of them the others stay.
    flip(&mut filter, items, find("gold"));
    assert!(!filter.has_tag("ore"));
    assert_eq!(names(&filter), ["coal", "copper", "iron", "crystal"]);
    flip_group(&mut filter, items, Group::Ore);
    flip_group(&mut filter, items, Group::Ore);
    assert_eq!(names(&filter), ["coal"]);
    // Whatever isn't there to be put down is in a group.
    for (_, item) in items.iter() {
        let placed = matches!(
            &*item.name,
            "charge" | "stone_platform" | "belt" | "steel_belt" | "splitter" | "duct"
        ) || item.kind.builds.is_some();
        assert_eq!(item.kind.group.is_none(), placed, "{}", item.name);
    }
}

#[test]
fn groups_sort_and_load() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    // A splitter that sends ore to the right and everything else down.
    let at = pod.offset(12, -3);
    lay(&mut runner, at.offset(-3, 0), Way::Right, 7);
    lay(&mut runner, at.offset(0, 1), Way::Down, 3);
    runner.game.base.belts.split(at);
    let mut sides = Sides::default();
    sides[Way::Right as usize] = Sort {
        only: Filter::tag(Group::Ore.tag()),
        keeps: true,
        ..Sort::default()
    };
    assert!(runner.game.set_sides(at, sides.clone()));
    let ore = ["copper", "iron", "gold"].map(|name| item(&runner, name));
    let rest = ["coal", "stone", "iron_bar"].map(|name| item(&runner, name));
    let mut ends = [Vec::new(), Vec::new()];
    for tick in 0..900 {
        let all = [ore, rest].concat();
        let belts = &mut runner.game.base.belts;
        belts.put(at.offset(-3, 0), all[tick / 16 % 6]);
        for (end, to) in ends.iter_mut().zip([at.offset(3, 0), at.offset(0, 3)]) {
            end.extend(belts.pick(to, |_| true));
        }
        wait(&mut runner, 1);
    }
    assert!(ends.iter().all(|end| end.len() > 15), "{ends:?}");
    assert!(ends[0].iter().all(|item| ore.contains(item)));
    assert!(ends[1].iter().all(|item| rest.contains(item)));
    // It is the same after a save, group and all.
    let again = Runner::load(&runner.save().unwrap()).unwrap();
    assert_eq!(again.game.base.sides(at), Some(sides));
    assert_eq!(again.game.base.belts, runner.game.base.belts);

    // A loader that takes ore out of storage takes all kinds in turn.
    for name in ["copper", "iron", "coal"] {
        store(&mut runner, name, 50);
    }
    let game = &mut runner.game;
    let loader = Station::new(
        Machine::Loader,
        pod.offset(6, 4),
        &game.items,
        &game.recipes,
    );
    game.base.stations.push(Station {
        way: Way::Right,
        ..loader
    });
    lay(&mut runner, pod.offset(7, 4), Way::Right, 3);
    hold(&mut runner, Held::Nothing);
    place(&mut runner, pod.offset(6, 4));
    assert_eq!(click(&mut runner, Order::Group(Group::Ore)), [Noise::Move]);
    let got = collect(&mut runner, pod.offset(9, 4), 600);
    let [copper, iron, _] = ore;
    assert!(got.len() > 8 && count(&got, copper).abs_diff(count(&got, iron)) <= 1);
    assert_eq!(count(&got, copper) + count(&got, iron), got.len());
}

#[test]
fn a_furnace_can_be_kept_for_ore() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let game = &mut runner.game;
    let furnace = Station::new(
        Machine::Furnace,
        pod.offset(10, 4),
        &game.items,
        &game.recipes,
    );
    game.base.stations.push(furnace);
    give(&mut runner, "dirt", 8);
    point(&mut runner, pod.offset(9, 6));
    press(&mut runner, &[], &[Act::Use]);
    assert_eq!(runner.game.base.desk.unwrap().station, 1);
    let dirt = item(&runner, "dirt");
    assert_eq!(click(&mut runner, Order::Put(dirt)), [Noise::Move]);
    // The dirt goes to storage.
    assert_eq!(click(&mut runner, Order::Group(Group::Ore)), [Noise::Move]);
    assert_eq!(runner.game.stored(dirt), 8);
    let slot = &runner.game.base.stations[1].store.slots()[IN];
    let items = &runner.game.items;
    assert!(slot.takes(items, item(&runner, "iron")) && !slot.takes(items, dirt));
    assert!(!slot.takes(items, item(&runner, "iron_bar")));
    // It has no use for fuel in that slot.
    assert_eq!(
        click(&mut runner, Order::Group(Group::Fuel)),
        [Noise::Refuse]
    );
    give(&mut runner, "dirt", 8);
    store(&mut runner, "gold", 8);
    let loads = runner.game.filling(1);
    assert!(loads.iter().any(|load| load.item == item(&runner, "gold")));
    assert!(loads.iter().all(|load| load.item != dirt));
    assert_eq!(click(&mut runner, Order::Lock(None)), [Noise::Move]);
}

#[test]
fn an_older_save_keeps_its_filters() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let at = pod.offset(12, -3);
    let coal = item(&runner, "coal");
    lay(&mut runner, at.offset(-1, 0), Way::Right, 3);
    runner.game.base.belts.split(at);
    let mut sides = Sides::default();
    sides[Way::Right as usize].only = Filter::items([coal]);
    runner.game.set_sides(at, sides.clone());
    let game = &mut runner.game;
    let loader = Station::new(
        Machine::Loader,
        pod.offset(6, 4),
        &game.items,
        &game.recipes,
    );
    game.base.stations.push(loader);
    game.base.desk = None;
    runner.game.base.clip = None;
    let text = runner.save().unwrap();
    // Before 0.18 only the belts knew what a splitter sorts, a loader took one
    // item, and what was copied looked otherwise.
    let start = text.find(", sorts: ").unwrap();
    let end = start + text[start..].find(", clip: ").unwrap();
    let old = text[..start].to_owned() + &text[end..];
    let copied = ", copied: Some(Splitter(((), (only: [(2)]), (), ())))";
    let old = old.replacen(", clip: None", copied, 1);
    let old = old.replacen(
        "(rule: Any, most: Some(1))",
        "(rule: Any, filter: Some(Only([(2)])), most: Some(1))",
        1,
    );
    assert!(old.contains(copied) && old.contains("filter: Some(Only"));
    let game = Runner::load(&old).unwrap().game;
    assert_eq!(game.base.sides(at), Some(sides));
    assert_eq!(game.base.stations[1].filter(), Filter::items([coal]));
    assert_eq!(game.base.clip, None);
}

/// A hatch under the left end of the pod, which lets out coal.
fn below(runner: &mut Runner) -> TilePos {
    let pod = runner.game.base.stations[0].at;
    let at = pod.offset(1, Machine::Pod.size()[1]);
    for (x, y) in (-12..12).flat_map(|x| (0..4).map(move |y| (x, y))) {
        let pos = at.offset(x, y);
        runner.game.grid.set_front(pos, oxel_tiles::Kind::AIR);
    }
    let coal = item(runner, "coal");
    hatch(runner, at, &[Order::Name(coal)]);
    store(runner, "coal", 200);
    at
}

/// How many things are on belts.
fn riding(runner: &Runner) -> usize {
    let lanes = runner.game.base.belts.iter();
    lanes.filter(|(_, lane)| lane.ride.is_some()).count()
}

#[test]
fn a_line_that_begins_beside_a_hatch_is_filled() {
    let coal = |runner: &Runner| item(runner, "coal");
    for (side, way) in [
        (Way::Down, Way::Left),
        (Way::Down, Way::Right),
        (Way::Left, Way::Down),
        (Way::Right, Way::Down),
    ] {
        let mut runner = start();
        let at = below(&mut runner);
        let first = side.after(at);
        assert!(!runner.game.would_fill(at, side));
        lay(&mut runner, first, way, 4);
        assert!(runner.game.would_fill(at, side));
        assert_eq!(runner.game.filled_from(first), Some(side));
        let (dx, dy) = way.step();
        let end = collect(&mut runner, first.offset(dx * 3, dy * 3), 600);
        // It is as full as one that leads straight away.
        assert!((34..=38).contains(&end.len()), "{side:?} {}", end.len());
        assert!(end.iter().all(|&item| item == coal(&runner)));
    }
}

#[test]
fn a_line_that_passes_a_hatch_stays_clean() {
    type Build = fn(&mut Runner, TilePos);
    let cases: [(&str, Build); 7] = [
        ("from behind", |runner, at| {
            lay(runner, at.offset(1, 1), Way::Left, 5);
        }),
        ("around a corner", |runner, at| {
            lay(runner, at.offset(0, 1), Way::Left, 4);
            lay(runner, at.offset(0, 2), Way::Up, 1);
        }),
        ("out of a splitter", |runner, at| {
            lay(runner, at.offset(0, 1), Way::Left, 4);
            runner.game.base.belts.split(at.offset(1, 1));
        }),
        ("a splitter that is shut", |runner, at| {
            lay(runner, at.offset(-1, 1), Way::Left, 3);
            let belts = &mut runner.game.base.belts;
            belts.split(at.offset(0, 1));
            let mut sides = belts.sides(at.offset(0, 1)).unwrap();
            sides[Way::Up as usize].rank = Rank::Never;
            assert!(belts.set_sides(at.offset(0, 1), sides));
        }),
        ("a crossing", |runner, at| {
            lay(runner, at.offset(0, 1), Way::Left, 4);
            runner.game.base.belts.lay(at.offset(0, 1), Way::Up);
        }),
        ("to the hatch", |runner, at| {
            lay(runner, at.offset(0, 1), Way::Up, 1);
        }),
        ("from a loader", |runner, at| {
            lay(runner, at.offset(0, 1), Way::Left, 4);
            give(runner, "loader", 1);
            hold(runner, Held::Machine(Machine::Loader));
            runner.game.base.way = Way::Up;
            assert_eq!(place(runner, at.offset(0, 2)), [Noise::Build]);
        }),
    ];
    for (name, build) in cases {
        let mut runner = start();
        let at = below(&mut runner);
        build(&mut runner, at);
        wait(&mut runner, 120);
        assert_eq!(riding(&runner), 0, "{name}");
        assert_eq!(runner.game.filled_from(at.offset(0, 1)), None, "{name}");
    }
}

#[test]
fn a_splitter_beside_a_hatch_is_filled() {
    let mut runner = start();
    let coal = item(&runner, "coal");
    let at = below(&mut runner);
    let splitter = at.offset(0, 1);
    runner.game.base.belts.split(splitter);
    assert!(runner.game.would_fill(at, Way::Down));
    assert!(runner.game.has_spout(splitter, Way::Up));
    // One line goes to the left and one down, and both are as good as full.
    lay(&mut runner, at.offset(-1, 1), Way::Left, 4);
    lay(&mut runner, at.offset(0, 2), Way::Down, 4);
    let ends = [at.offset(-4, 1), at.offset(0, 5)];
    let mut got = [0, 0];
    for _ in 0..600 {
        wait(&mut runner, 1);
        for (got, end) in got.iter_mut().zip(ends) {
            let item = runner.game.base.belts.pick(end, |_| true);
            assert!(item.is_none_or(|item| item == coal));
            *got += u32::from(item.is_some());
        }
    }
    assert!(got.iter().all(|got| (33..=38).contains(got)), "{got:?}");
    // With nowhere else to go, nothing goes back into the hatch, but it does into another
    // one that lets nothing out.
    wait(&mut runner, 300);
    let coals = |runner: &Runner| (runner.game.stored(coal), riding(runner));
    let before = coals(&runner);
    wait(&mut runner, 200);
    assert_eq!(coals(&runner), before);
    runner.game.base.belts.take_up(at.offset(-1, 1));
    assert_eq!(runner.game.joint(splitter, Way::Left), None);
    wait(&mut runner, 200);
    assert_eq!(coals(&runner), (before.0, before.1 - 1));
    let pod = runner.game.base.stations[0].at;
    let other = pod.offset(-1, 2);
    hatch(&mut runner, other, &[]);
    runner.game.base.belts.split(other.offset(0, 1));
    assert_eq!(
        runner.game.joint(other.offset(0, 1), Way::Up),
        Some(Joint::Out)
    );
    runner
        .game
        .base
        .belts
        .put_along(other.offset(0, 1), Way::Up, coal);
    wait(&mut runner, 60);
    assert_eq!(coals(&runner), (before.0 + 1, before.1 - 1));
}

#[test]
fn a_hatch_only_fills_the_gaps_of_a_line_through_a_splitter() {
    let mut runner = start();
    let [coal, iron] = ["coal", "iron"].map(|name| item(&runner, name));
    let at = below(&mut runner);
    lay(&mut runner, at.offset(3, 1), Way::Left, 7);
    runner.game.base.belts.split(at.offset(0, 1));
    let mut shares = Vec::new();
    // First with a full line and then with one that is half full.
    for each in [1, 32] {
        let mut all = Vec::new();
        for tick in 0..900 {
            if tick % each == 0 {
                runner.game.base.belts.put(at.offset(3, 1), iron);
            }
            wait(&mut runner, 1);
            let item = runner.game.base.belts.pick(at.offset(-3, 1), |_| true);
            all.extend(item.filter(|_| tick > 200));
        }
        shares.push([count(&all, iron), count(&all, coal)]);
    }
    let [[full, none], [half, rest]] = shares[..] else {
        panic!("{shares:?}");
    };
    assert!(full > 38 && none < 3, "{shares:?}");
    assert!(half > 18 && rest > 15, "{shares:?}");
}

#[test]
fn a_line_isnt_filled_while_it_is_drawn_past_a_hatch() {
    let mut runner = start();
    let at = below(&mut runner);
    give(&mut runner, "belt", 9);
    hold(&mut runner, Held::Belt(0));
    runner.game.base.way = Way::Left;
    // From the end to the start, with a rest right under the hatch.
    point(&mut runner, at.offset(-3, 1));
    press(&mut runner, &[Act::Dig], &[Act::Dig]);
    point(&mut runner, at.offset(0, 1));
    for _ in 0..60 {
        press(&mut runner, &[Act::Dig], &[]);
    }
    assert!(runner.game.would_fill(at, Way::Down));
    assert_eq!(riding(&runner), 0);
    point(&mut runner, at.offset(3, 1));
    for _ in 0..5 {
        press(&mut runner, &[Act::Dig], &[]);
    }
    wait(&mut runner, 60);
    assert_eq!(riding(&runner), 0);
    // Without what came before it, the line begins at the hatch.
    runner.game.base.belts.take_up(at.offset(1, 1));
    wait(&mut runner, 60);
    assert!(riding(&runner) > 0);
}

/// Adds a machine without paying for it.
fn put(runner: &mut Runner, machine: Machine, at: TilePos) -> usize {
    let game = &mut runner.game;
    let station = Station::new(machine, at, &game.items, &game.recipes);
    game.base.stations.push(station);
    game.base.stations.len() - 1
}

/// Puts so many of an item in a slot, whatever it is for.
fn fill(runner: &mut Runner, index: usize, slot: usize, name: &str, count: u64) {
    let stack = Stack::new(item(runner, name), count);
    let store = &runner.game.base.stations[index].store;
    let mut slots = store.slots().to_vec();
    slots[slot].stack = Some(stack);
    runner.game.base.stations[index].store = Container::fixed(slots);
}

#[test]
fn a_hatch_opens_a_furnace_both_ways() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    let at = pod.offset(9, 1);
    let furnace = put(&mut runner, Machine::Furnace, at);
    let copper_bar = item(&runner, "copper_bar");
    fill(&mut runner, furnace, OUT, "copper_bar", 40);
    let out = hatch(&mut runner, at.offset(3, 1), &[]);
    assert_eq!(runner.game.base.stations[out].host, Some(furnace));
    // Without a word it lets out all that was made, and nothing that goes in.
    fill(&mut runner, furnace, IN, "iron", 20);
    lay(&mut runner, at.offset(4, 1), Way::Right, 4);
    let bars = collect(&mut runner, at.offset(7, 1), 600);
    assert!((34..=38).contains(&bars.len()), "{}", bars.len());
    assert!(bars.iter().all(|&item| item == copper_bar));

    // Told to let out something else, it keeps them.
    fill(&mut runner, furnace, OUT, "copper_bar", 40);
    collect(&mut runner, at.offset(7, 1), 100);
    let iron_bar = item(&runner, "iron_bar");
    hold(&mut runner, Held::Nothing);
    place(&mut runner, at.offset(3, 1));
    assert_eq!(click(&mut runner, Order::Name(iron_bar)), [Noise::Move]);
    assert_eq!(click(&mut runner, Order::PutAll), [Noise::Refuse]);
    click(&mut runner, Order::Close);
    collect(&mut runner, at.offset(7, 1), 100);
    assert_eq!(collect(&mut runner, at.offset(7, 1), 200), []);
    fill(&mut runner, furnace, OUT, "iron_bar", 40);
    let bars = collect(&mut runner, at.offset(7, 1), 200);
    assert!(bars.len() > 8 && bars.iter().all(|&item| item == iron_bar));

    // What comes in through one goes where it belongs.
    let into = hatch(&mut runner, at.offset(1, -1), &[]);
    assert_eq!(runner.game.base.stations[into].host, Some(furnace));
    lay(&mut runner, at.offset(1, -4), Way::Down, 3);
    let coal = item(&runner, "coal");
    assert!(runner.game.base.belts.put(at.offset(1, -3), coal));
    wait(&mut runner, 100);
    let stored = &runner.game.base.stations[furnace];
    assert!(stored.heat > 0 || stored.store.count(coal) == 1);
}

#[test]
fn a_hatch_is_on_the_pod_first() {
    let mut runner = start();
    let pod = runner.game.base.stations[0].at;
    // Between the pod and a furnace.
    put(&mut runner, Machine::Furnace, pod.offset(7, 2));
    let both = hatch(&mut runner, pod.offset(6, 3), &[]);
    assert_eq!(runner.game.base.stations[both].host, Some(0));
    // Between a post, which only burns coal, and a furnace.
    let post = put(&mut runner, Machine::Post, pod.offset(12, 2));
    let last = put(&mut runner, Machine::Furnace, pod.offset(15, 2));
    let [w, _] = Machine::Post.size();
    let at = pod.offset(12 + w, 3);
    runner.game.base.stations[last].at = pod.offset(13 + w, 2);
    let between = hatch(&mut runner, at, &[]);
    assert_eq!(runner.game.base.stations[between].host, Some(last));
    // Without the furnace it is on the post, and then on nothing.
    for (gone, host) in [(last, Some(post)), (post, None)] {
        hold(&mut runner, Held::Wrench);
        let tile = runner.game.base.stations[gone].at;
        place(&mut runner, tile);
        assert_eq!(runner.game.base.stations.last().unwrap().host, host);
    }
}
