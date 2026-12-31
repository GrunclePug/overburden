//! The first steps: what to do next, until the robot has built its first tool,
//! made its first winch longer, studied something and set up an auto drill.

use oxel_inventory::ItemId;

use overburden::base::{FUEL, Machine, Page, Station};
use overburden::game::{Act, Held, KEYS, KIT, Mine};
use overburden::items::Product;
use overburden::node::Node;
use overburden::rig::{Bore, STASH};

use crate::feeders::title;
use crate::stock::{Goods, label};
use crate::windows::{State, count_of, lacks};

/// Something the player hasn't done yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Dig anything at all.
    Dig,
    /// Reach the layer that begins this deep, where there is something to use.
    Reach(i32),
    /// Bring what this plan takes to the pod.
    Bring(usize),
    /// Sell until there are coins enough for this plan.
    Earn(usize),
    /// Build this plan at the pod.
    Build(usize),
    /// Turn to a page of the pod's window.
    Turn(Page),
    /// Pick a plan on the build page.
    Pick(usize),
    /// Take a machine in hand.
    Hold(Machine),
    /// Put it down.
    Place(Machine),
    /// Fill the furnace.
    Fill,
    /// Go down in the car of the winch with this number.
    Ride(usize),
    /// Make it longer.
    Extend(usize),
    /// Find something out at the research station.
    Study,
    /// Place the blasting charge that is in hand.
    Blast,
    /// Take something up with the wrench that is in hand.
    Wrench,
    /// Lay the conveyor that is in hand.
    Lay,
    /// Cross one conveyor with another.
    Cross,
    /// Put the better conveyors or loaders in hand in the place of others.
    Better,
    /// Dig only what is pointed at, under a furnace.
    Precise,
    /// Place the block that is in hand.
    Stack,
    /// Make walls and pillars of the bricks in hand.
    Shape,
    /// Lay the platform that is in hand.
    Floor,
    /// Place the loader that is in hand.
    Load,
    /// Place the splitter that is in hand.
    Split,
    /// Place the hatch that is in hand.
    Hatch,
    /// Lay the duct that is in hand.
    Duct,
    /// Open the window of the loader, splitter or hatch that is pointed at.
    SetUp,
    /// Copy how it is set up.
    Pass,
    /// Look at the node with this number. There is nothing to do.
    Node(usize),
    /// Put something between a machine and the conveyor that is to empty it.
    Dry,
    /// Take the auto drill to a node.
    Seek,
    /// Put coal in the auto drill.
    Stoke,
}

/// What the player has shown to know already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// How to dig.
    pub dug: bool,
    /// How to drive a car.
    pub rode: bool,
    /// What a blasting charge does.
    pub blasted: bool,
    /// What a node is.
    pub nodes: bool,
    /// How to lay conveyors, and turn them and take them up.
    pub laid: bool,
    /// How to cross them.
    pub crossed: bool,
    /// How to take up a whole line of them.
    pub wrenched: bool,
    /// How to make a whole line of them better.
    pub bettered: bool,
    /// How to place blocks.
    pub stacked: bool,
    /// What else bricks are for.
    pub shaped: bool,
    /// What platforms are for.
    pub floored: bool,
    /// What a loader does.
    pub loaded: bool,
    /// What a splitter does.
    pub split: bool,
    /// How to dig only what is pointed at.
    pub precise: bool,
    /// Where a hatch goes.
    pub hatched: bool,
    /// What ducts are for.
    pub ducted: bool,
    /// How to set up loaders, splitters and hatches.
    pub set_up: bool,
    /// How to copy that to others.
    pub passed: bool,
}

/// How deep the robot has been, in tiles, when a winch is worth its price.
const DEEP: i32 = 40;
/// How deep it has been when it is time for research, with or without one.
const DEEPER: i32 = 60;
/// How far from a winch the robot is told to step into its car, in tiles.
const CLOSE: f64 = 16.0;
/// And how far from a node there is something to say about it.
const SIGHT: f64 = 14.0;

/// How close to a furnace the robot is told how to dig under it, in tiles.
const BESIDE: f64 = 5.0;

/// Whether a furnace is waiting for something that there is.
fn hungry(index: usize, game: &Mine) -> bool {
    let station = &game.base.stations[index];
    if station.machine != Machine::Furnace || State::of(station, game) == State::Working {
        return false;
    }
    let loads = game.filling(index);
    let has = |slot: usize| {
        let slot = &station.store.slots()[slot];
        slot.stack.is_some() || loads.iter().any(|load| slot.takes(&game.items, load.item))
    };
    has(overburden::base::IN) && has(FUEL) && !loads.is_empty()
}

/// What is left to do until a machine stands: build it, take it in hand and put
/// it down.
fn raise(game: &Mine, machine: Machine) -> Option<Step> {
    let kit = game.kit(machine)?;
    if game.hold.count(kit) > 0 {
        let held = KIT[game.held].1 == Held::Machine(machine);
        let step = if held { Step::Place } else { Step::Hold };
        return Some(step(machine));
    }
    let mut plans = game.plans.iter();
    let plan = plans.position(|plan| plan.makes == Product::Item(kit))?;
    Some(pay(game, plan))
}

/// What is left to do until a plan is built.
fn pay(game: &Mine, plan: usize) -> Step {
    let mut takes = game.plans[plan].takes.iter();
    if game.can_build(plan) {
        Step::Build(plan)
    } else if takes.any(|&(item, count)| game.supply(item) < count) {
        Step::Bring(plan)
    } else {
        Step::Earn(plan)
    }
}

/// The step itself, or the page that it takes if the pod's window is open. At
/// that page the button says the rest.
fn paged(game: &Mine, step: Step) -> Option<Step> {
    let (want, plan) = match step {
        Step::Build(plan) => (Page::Build, Some(plan)),
        Step::Earn(_) => (Page::Sell, None),
        _ => return Some(step),
    };
    let pod = |station: &&Station| station.machine == Machine::Pod;
    if game.base.opened().filter(pod).is_none() {
        return Some(step);
    }
    let desk = game.base.desk?;
    if desk.page != want {
        return Some(Step::Turn(want));
    }
    plan.filter(|&plan| plan != desk.plan).map(Step::Pick)
}

/// Whether the robot has been near a node.
pub fn shows(game: &Mine, node: &Node) -> bool {
    game.seen.around(node.at.offset(1, 0)) > 0.35
}

/// A node by the robot, by its number.
fn node_near(game: &Mine) -> Option<usize> {
    let near = |node: &Node| node.middle().distance(game.body.pos) <= SIGHT;
    let mut nodes = game.nodes.iter();
    nodes.position(near)
}

/// Whether the robot is right beside a furnace.
fn by_machine(game: &Mine) -> bool {
    let near = |station: &Station| station.middle().distance(game.body.pos) < BESIDE;
    let mut stations = game.base.stations.iter();
    stations.any(|station| station.machine == Machine::Furnace && near(station))
}

/// Whether something built isn't as good as what is in hand, and could be.
fn some_worse(game: &Mine, held: Held) -> bool {
    match held {
        Held::Belt(new) => {
            let mut lanes = game.base.belts.iter();
            lanes.any(|(_, lane)| !lane.splits && lane.grade < new)
        }
        Held::Machine(Machine::SteelLoader) => {
            let mut stations = game.base.stations.iter();
            stations.any(|station| station.machine == Machine::Loader)
        }
        _ => false,
    }
}

/// The next step, or `None` once there is nothing left to show.
pub fn next(game: &Mine, known: Known) -> Option<Step> {
    if KIT[game.held].1 == Held::Charge && !known.blasted {
        return Some(Step::Blast);
    }
    let wrench = KIT[game.held].1 == Held::Wrench;
    if wrench && !known.wrenched {
        return Some(Step::Wrench);
    }
    if game.fixture().is_some() && !wrench && !(known.set_up && known.passed) {
        return Some(if known.set_up {
            Step::Pass
        } else {
            Step::SetUp
        });
    }
    if game.is_dry() {
        return Some(Step::Dry);
    }
    match KIT[game.held].1 {
        held if !known.bettered && some_worse(game, held) => return Some(Step::Better),
        Held::Belt(_) if !known.laid => return Some(Step::Lay),
        Held::Belt(_) if !known.crossed => return Some(Step::Cross),
        Held::Block if !known.stacked => return Some(Step::Stack),
        Held::Block if !known.shaped && game.makes_walls() => return Some(Step::Shape),
        Held::Platform if !known.floored => return Some(Step::Floor),
        Held::Machine(Machine::Loader | Machine::SteelLoader) if !known.loaded => {
            return Some(Step::Load);
        }
        Held::Splitter if !known.split => return Some(Step::Split),
        Held::Machine(Machine::Hatch) if !known.hatched => return Some(Step::Hatch),
        Held::Duct if !known.ducted => return Some(Step::Duct),
        // Conveyors come up to machines from below.
        Held::Tool if known.laid && !known.precise && by_machine(game) => {
            return Some(Step::Precise);
        }
        _ => {}
    }
    let shown = |&node: &usize| !known.nodes && shows(game, &game.nodes[node]);
    if let Some(node) = node_near(game).filter(shown) {
        return Some(Step::Node(node));
    }
    let mut plans = game.plans.iter();
    let tool = plans.position(|plan| matches!(plan.makes, Product::Tool(_)))?;
    if game.built(tool) {
        let mut lifts = game.base.stations.iter().filter_map(|station| station.lift);
        let deep = game.deepest >= DEEPER || lifts.any(|lift| lift.length > 0);
        return if deep && !game.studied.contains(&true) {
            research(game)
        } else {
            drill(game).or_else(|| winch(game, known))
        };
    }
    let furnaces = |station: &Station| station.machine == Machine::Furnace;
    if !game.base.stations.iter().any(furnaces) {
        let step = raise(game, Machine::Furnace)?;
        if let Step::Bring(_) | Step::Earn(_) = step {
            if !known.dug {
                return Some(Step::Dig);
            }
            let rock = game.strata.get(1).map_or(0, |layer| layer.from);
            if game.deepest < rock {
                return Some(Step::Reach(rock));
            }
        }
        return paged(game, step);
    }
    if !game.can_build(tool) && (0..game.base.stations.len()).any(|index| hungry(index, game)) {
        // Its window says the rest.
        let open = game.base.opened().map(|station| station.machine);
        return (open != Some(Machine::Furnace)).then_some(Step::Fill);
    }
    paged(game, pay(game, tool))
}

/// The steps to a research station and to the first thing it finds out.
fn research(game: &Mine) -> Option<Step> {
    let lab = |station: &Station| station.machine == Machine::Lab;
    if !game.base.stations.iter().any(lab) {
        return paged(game, raise(game, Machine::Lab)?);
    }
    // Its window says the rest.
    (!game.base.opened().is_some_and(lab)).then_some(Step::Study)
}

/// The steps to an auto drill that digs, once the pod can build one.
fn drill(game: &Mine) -> Option<Step> {
    let rig = |station: &Station| station.machine == Machine::Rig;
    let mut rigs = (game.base.stations.iter())
        .filter(|station| rig(station))
        .peekable();
    if rigs.peek().is_some() {
        let new = |station: &Station| {
            game.bore(station) == Bore::Cold && station.store.get(STASH).is_none()
        };
        // Its window says the rest.
        let open = game.base.opened().is_some_and(rig);
        return (rigs.all(new) && !open).then_some(Step::Stoke);
    }
    let kit = Product::Item(game.kit(Machine::Rig)?);
    let plan = game.plans.iter().position(|plan| plan.makes == kit)?;
    if game.secret(plan).is_some() {
        return None;
    }
    match raise(game, Machine::Rig)? {
        Step::Hold(_) if node_near(game).is_none() => Some(Step::Seek),
        step => paged(game, step),
    }
}

/// The steps from the first tool to a winch that goes deeper.
fn winch(game: &Mine, known: Known) -> Option<Step> {
    let mut winches = Vec::new();
    for (index, station) in game.base.stations.iter().enumerate() {
        winches.extend(station.lift.map(|lift| (index, lift)));
    }
    let Some(&(first, lift)) = winches.first() else {
        let step = raise(game, Machine::Winch)?;
        // Before that the way up is short.
        let early = !matches!(step, Step::Hold(_) | Step::Place(_)) && game.deepest < DEEP;
        return if early { None } else { paged(game, step) };
    };
    if winches.iter().any(|(_, lift)| lift.length > 0) {
        return None;
    }
    let away = game.base.stations[first].middle().distance(game.body.pos);
    if !known.rode && lift.y == 0.0 && away <= CLOSE {
        return Some(Step::Ride(first));
    }
    // Its window says the rest.
    let open = game.base.opened().map(|station| station.machine);
    (open != Some(Machine::Winch)).then_some(Step::Extend(first))
}

/// What a winch still takes to get longer, and whether there is any of it.
fn wants(game: &Mine, goods: &Goods, index: usize) -> Option<(String, bool)> {
    let station = game.base.stations.get(index)?;
    let takes = &game.next_length(station)?.takes;
    let left = |&(item, count): &(ItemId, u64)| {
        let more = count.saturating_sub(station.store.count(item));
        (more > 0).then_some((item, more))
    };
    let left: Vec<(ItemId, u64)> = takes.iter().filter_map(left).collect();
    let carried = left.iter().any(|&(item, _)| game.supply(item) > 0);
    let named = left
        .iter()
        .map(|&(item, more)| count_of(&goods.number(more), label(game, item)));
    Some((named.collect::<Vec<_>>().join(" and "), carried))
}

impl Step {
    /// How to do it, unless the keys for it are gone.
    pub fn text(self, game: &Mine, goods: &Goods) -> Option<String> {
        let name = |plan: usize| {
            let makes = game.plans[plan].makes;
            goods.product(game, makes).1.to_lowercase()
        };
        let use_key = goods.key(Act::Use);
        Some(match self {
            Self::Dig => {
                let [left, right, jump, dig] = [
                    goods.key(Act::Left)?,
                    goods.key(Act::Right)?,
                    goods.key(Act::Jump)?,
                    goods.key(Act::Dig)?,
                ];
                let hold = if goods.options.click { "click" } else { "hold" };
                format!("{left} and {right} to move, {jump} to jump, {hold} {dig} to dig")
            }
            Self::Reach(depth) => format!("Dig down to {depth} m. Stone and coal are there."),
            Self::Bring(plan) => {
                let lacks = lacks(game, goods, plan).join(" and ");
                format!("For the {}: {lacks}", name(plan))
            }
            Self::Earn(plan) if game.money >= game.plans[plan].coins => {
                format!("Empty the hold at the pod. The {} needs room.", name(plan))
            }
            Self::Earn(plan) => {
                let coins = goods.number(game.plans[plan].coins);
                format!("Sell at the pod. The {} costs {coins} coins.", name(plan))
            }
            Self::Build(plan) => {
                let name = name(plan);
                format!("Go to the pod, press {} and build the {name}", use_key?)
            }
            // The window itself points at the page, and at the plan.
            Self::Turn(_) | Self::Pick(_) => return None,
            Self::Hold(machine) => {
                let held = Held::Machine(machine);
                let mut bar = game.bar().into_iter();
                let act = KEYS[bar.position(|i| KIT[i].1 == held)?];
                let name = machine.label().to_lowercase();
                format!("Press {} to take the {name}", goods.key(act)?)
            }
            Self::Place(machine) => {
                let key = goods.key(Act::Dig)?;
                if machine == Machine::Winch {
                    format!("Point at your shaft. {key} puts the winch over it.")
                } else if machine == Machine::Rig {
                    format!("{key} puts the auto drill on the node")
                } else {
                    let name = machine.label().to_lowercase();
                    format!("Point at the ground near you. {key} puts the {name} there.")
                }
            }
            Self::Fill => format!("Go to the furnace and press {} twice to fill it", use_key?),
            Self::Ride(winch) => {
                let down = goods.key(Act::Down)?;
                let station = game.base.stations.get(winch)?;
                if game.bottom(station) == 0 {
                    "Dig a shaft under the winch, two tiles wide".to_owned()
                } else if game.base.riding == Some(winch) {
                    format!("Hold {down} to go down")
                } else {
                    format!("Step into the car and hold {down} to go down")
                }
            }
            Self::Extend(winch) => match wants(game, goods, winch)? {
                (_, true) => {
                    let key = use_key?;
                    format!("Press {key} at the winch and put in what makes it longer")
                }
                (wants, false) => format!("To go deeper the winch takes {wants}"),
            },
            Self::Study => {
                let key = use_key?;
                format!("Go to the research station, press {key} and pick something to study")
            }
            Self::Blast => {
                let click = match goods.key(Act::Dig)?.as_str() {
                    "Mouse 1" => "Click".to_owned(),
                    key => format!("Press {key}"),
                };
                format!("{click} to place a charge, and get away")
            }
            Self::Wrench => {
                let (click, whole) = (goods.click()?, goods.key(Act::Whole)?);
                format!("{click} what you built to take it up. Hold {whole} for the whole line.")
            }
            Self::Lay => {
                let (lay, turn) = (goods.key(Act::Dig)?, goods.key(Act::Other)?);
                let lift = goods.key(Act::Torch)?;
                format!("{turn} sets the way it runs. Hold {lay} to draw it, from either end. {lift} takes it up.")
            }
            Self::Precise => {
                let key = goods.key(Act::Precise)?;
                format!("{key} switches to precise digging: only the block you point at")
            }
            Self::Cross => "Draw straight over a conveyor to cross it. They don't mix.".to_owned(),
            Self::Stack => {
                let dig = goods.key(Act::Dig)?;
                format!("Hold {dig} to build. Click something in your hold to build with that.")
            }
            Self::Shape => {
                let turn = goods.key(Act::Other)?;
                format!("{turn} makes walls or pillars of them, behind everything")
            }
            Self::Floor => {
                let (dig, down) = (goods.key(Act::Dig)?, goods.key(Act::Down)?);
                format!("Hold {dig} to draw a floor. Jump up through it, and tap {down} to drop down.")
            }
            Self::Better => {
                let (click, whole) = (goods.click()?, goods.key(Act::Whole)?);
                format!("{click} old ones or draw over them to replace them. Hold {whole} for the whole line.")
            }
            Self::Load => {
                let turn = goods.key(Act::Other)?;
                format!("It takes from behind and puts in front. {turn} turns it.")
            }
            Self::Split => "Put it on a conveyor. It shares things out over all that lead away, and joins all that lead in.".to_owned(),
            Self::Hatch => "Put it on a machine, the pod or a duct. Conveyors that end there go in, and those that begin there come out.".to_owned(),
            Self::Dry => "To get things out of a machine, put a hatch or a loader on it.".to_owned(),
            Self::Duct => {
                let take = goods.key(Act::Torch)?;
                format!("Draw it from the pod to where you want a hatch. It runs behind everything. {take} takes it up.")
            }
            Self::SetUp => "Click it with nothing in hand to set it up".to_owned(),
            Self::Pass => {
                let (copy, paste) = (goods.key(Act::Copy)?, goods.key(Act::Paste)?);
                format!("{copy} copies how it is set up. {paste} over another sets that up the same.")
            }
            Self::Node(node) => {
                let name = title(game, game.nodes.get(node)?).to_lowercase();
                let gives = match &*name {
                    "clay node" => "It gives dirt and never runs out",
                    _ => "It never runs out",
                };
                format!("This is a {name}. {gives}. It's slow by hand, so put an auto drill on it.")
            }
            Self::Seek if game.nodes.iter().any(|node| shows(game, node)) => {
                "Take the auto drill to a node. The map in the pause menu shows them.".to_owned()
            }
            Self::Seek => "Find a node for the auto drill, in the middle of a rich vein".to_owned(),
            Self::Stoke => {
                let key = use_key?;
                format!("Go to the auto drill, press {key} and put in coal")
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use oxel_inventory::container::Stack;

    use super::*;
    use crate::options::Options;
    use overburden::base::Desk;
    use oxel_2d::{Input, KeyCode};
    use oxel_core::{InputFrame, SimRunner};
    use oxel_tiles::Kind;
    use oxel_tiles::glam::DVec2;

    const DUG: Known = Known {
        dug: true,
        rode: false,
        blasted: false,
        nodes: false,
        laid: false,
        crossed: false,
        wrenched: false,
        bettered: false,
        stacked: false,
        shaped: false,
        floored: false,
        loaded: false,
        hatched: false,
        ducted: false,
        split: false,
        precise: false,
        set_up: false,
        passed: false,
    };

    /// Takes a machine in hand.
    fn hold(game: &mut Mine, machine: Machine) {
        let held = Held::Machine(machine);
        game.held = KIT.iter().position(|kit| kit.1 == held).unwrap();
    }

    /// The plan that makes a machine.
    fn plan_of(game: &Mine, machine: Machine) -> usize {
        let kit = Product::Item(game.kit(machine).unwrap());
        game.plans
            .iter()
            .position(|plan| plan.makes == kit)
            .unwrap()
    }

    /// Puts what a plan takes in the pod.
    fn supply(game: &mut Mine, plan: usize) {
        for (item, count) in game.plans[plan].takes.clone() {
            let stack = Stack::new(item, count);
            let store = &mut game.base.stations[0].store;
            store.put(&game.items, stack).unwrap();
        }
    }

    #[test]
    fn they_lead_from_the_first_hole_to_the_first_tool() {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        let mut plans = game.plans.iter();
        let furnace = plans
            .position(|p| matches!(p.makes, Product::Item(_)))
            .unwrap();
        let mut plans = game.plans.iter();
        let tool = plans
            .position(|p| matches!(p.makes, Product::Tool(_)))
            .unwrap();
        let Product::Tool(index) = game.plans[tool].makes else {
            unreachable!("it is a tool");
        };
        game.tools[index] = false;
        assert_eq!(next(&game, Known::default()), Some(Step::Dig));
        let rock = game.strata[1].from;
        assert_eq!(next(&game, DUG), Some(Step::Reach(rock)));
        game.deepest = rock;
        assert_eq!(next(&game, DUG), Some(Step::Bring(furnace)));
        supply(&mut game, furnace);
        assert_eq!(next(&game, DUG), Some(Step::Build(furnace)));
        let mut desk = Desk {
            station: 0,
            page: Page::Sell,
            plan: 0,
        };
        game.base.desk = Some(desk);
        assert_eq!(next(&game, DUG), Some(Step::Turn(Page::Build)));
        desk.page = Page::Build;
        game.base.desk = Some(desk);
        assert_eq!(next(&game, DUG), None, "the button is right there");
        desk.plan = furnace + 1;
        game.base.desk = Some(desk);
        assert_eq!(next(&game, DUG), Some(Step::Pick(furnace)));
        game.base.desk = None;

        let kit = game.kit(Machine::Furnace).unwrap();
        game.hold.put(&game.items, Stack::new(kit, 1)).unwrap();
        assert_eq!(next(&game, DUG), Some(Step::Hold(Machine::Furnace)));
        hold(&mut game, Machine::Furnace);
        assert_eq!(next(&game, DUG), Some(Step::Place(Machine::Furnace)));
        game.hold.take(kit, 1).unwrap();
        let at = game.base.stations[0].at;
        let station = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
        game.base.stations.push(station);
        game.base.stations[0].store = game.hold.clone();
        assert_eq!(next(&game, DUG), Some(Step::Bring(tool)));
        for name in ["copper", "coal"] {
            let item = game.items.find(name).unwrap();
            game.hold.put(&game.items, Stack::new(item, 9)).unwrap();
        }
        assert_eq!(next(&game, DUG), Some(Step::Fill));
        for name in ["copper", "coal"] {
            let item = game.items.find(name).unwrap();
            let store = &mut game.base.stations[1].store;
            game.hold.move_to(&game.items, store, item, 9);
        }
        assert_eq!(next(&game, DUG), Some(Step::Bring(tool)), "it works");

        supply(&mut game, tool);
        assert_eq!(next(&game, DUG), Some(Step::Earn(tool)));
        game.money = game.plans[tool].coins;
        assert_eq!(next(&game, DUG), Some(Step::Build(tool)));
        game.tools[index] = true;
        assert_eq!(next(&game, DUG), None, "a winch can wait");
    }

    #[test]
    fn they_go_on_to_a_winch_that_goes_deeper() {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        let sheet = include_str!("../assets/sheet.ron");
        let art = oxel_2d::Art::from_ron(sheet, &overburden::world::tiles().unwrap()).unwrap();
        let goods = Goods::new(&art, &game).unwrap();
        game.base.landing = 0;
        game.base.stations.truncate(1);
        game.hold = oxel_inventory::container::Container::loose(Some(500));
        game.tools = [true; 3];
        let kit = game.kit(Machine::Winch).unwrap();
        let mut plans = game.plans.iter();
        let plan = plans
            .position(|plan| plan.makes == Product::Item(kit))
            .unwrap();
        game.money = 0;
        game.deepest = DEEP;
        assert_eq!(next(&game, DUG), Some(Step::Bring(plan)));
        supply(&mut game, plan);
        assert_eq!(next(&game, DUG), Some(Step::Earn(plan)));
        game.money = game.plans[plan].coins;
        assert_eq!(next(&game, DUG), Some(Step::Build(plan)));
        // A hold with no room for it doesn't call for coins.
        let coal = game.items.find("coal").unwrap();
        let load = Stack::new(coal, game.capacity());
        game.hold.put(&game.items, load).unwrap();
        let text = next(&game, DUG).unwrap().text(&game, &goods);
        assert_eq!(
            text.as_deref(),
            Some("Empty the hold at the pod. The winch needs room.")
        );
        game.hold.take(coal, load.count).unwrap();

        game.hold.put(&game.items, Stack::new(kit, 1)).unwrap();
        hold(&mut game, Machine::Furnace);
        assert_eq!(next(&game, DUG), Some(Step::Hold(Machine::Winch)));
        hold(&mut game, Machine::Winch);
        assert_eq!(next(&game, DUG), Some(Step::Place(Machine::Winch)));
        game.hold.take(kit, 1).unwrap();
        let at = game.base.stations[0].at.offset(10, 0);
        let station = Station::winch(at, &game.lengths);
        game.base.stations.push(station);
        assert_eq!(next(&game, DUG), Some(Step::Ride(1)));
        let here = game.body.pos;
        game.body.pos.y += 40.0;
        assert_eq!(next(&game, DUG), Some(Step::Extend(1)), "it's far away");
        game.body.pos = here;
        let rode = Known { rode: true, ..DUG };
        assert_eq!(next(&game, rode), Some(Step::Extend(1)));
        let (list, carried) = wants(&game, &goods, 1).unwrap();
        assert_eq!(list, "12 copper bars and 10 bricks");
        assert!(carried, "storage has some");
        game.base.stations[0].store = oxel_inventory::container::Container::loose(None);
        assert!(!wants(&game, &goods, 1).unwrap().1);
        let brick = game.items.find("brick").unwrap();
        game.hold.put(&game.items, Stack::new(brick, 3)).unwrap();
        assert!(wants(&game, &goods, 1).unwrap().1);
        game.base.stations[1].lift.as_mut().unwrap().length = 1;
        let lab = plan_of(&game, Machine::Lab);
        assert_eq!(next(&game, rode), Some(Step::Bring(lab)));
        game.studied[0] = true;
        assert_eq!(next(&game, rode), None, "and it knows the rest");
    }

    #[test]
    fn they_end_with_the_first_thing_that_is_studied() {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        let sheet = include_str!("../assets/sheet.ron");
        let art = oxel_2d::Art::from_ron(sheet, &overburden::world::tiles().unwrap()).unwrap();
        let mut goods = Goods::new(&art, &game).unwrap();
        game.base.landing = 0;
        game.hold = oxel_inventory::container::Container::loose(Some(500));
        game.tools = [true; 3];
        game.money = 0;
        game.deepest = DEEPER;
        let lab = plan_of(&game, Machine::Lab);
        assert_eq!(next(&game, DUG), Some(Step::Bring(lab)));
        supply(&mut game, lab);
        assert_eq!(next(&game, DUG), Some(Step::Earn(lab)));
        game.money = game.plans[lab].coins;
        assert_eq!(next(&game, DUG), Some(Step::Build(lab)));
        let kit = game.kit(Machine::Lab).unwrap();
        game.hold.put(&game.items, Stack::new(kit, 1)).unwrap();
        let step = next(&game, DUG).unwrap();
        assert_eq!(step, Step::Hold(Machine::Lab));
        // What there is to put down comes after the torches and the blocks.
        let six = vec![Input::Key(KeyCode::Digit6)];
        let keys = [(Act::Sixth, six)].into_iter().collect();
        goods.set_options(&Options::default(), &keys);
        let text = step.text(&game, &goods);
        assert_eq!(
            text.as_deref(),
            Some("Press 6 to take the research station")
        );
        hold(&mut game, Machine::Lab);
        assert_eq!(next(&game, DUG), Some(Step::Place(Machine::Lab)));
        game.hold.take(kit, 1).unwrap();
        let at = game.base.stations[0].at.offset(10, 0);
        let station = Station::new(Machine::Lab, at, &game.items, &game.recipes);
        game.base.stations.push(station);
        assert_eq!(next(&game, DUG), Some(Step::Study));
        game.base.desk = Some(Desk {
            station: 1,
            page: Page::Sell,
            plan: 0,
        });
        assert_eq!(next(&game, DUG), None, "the window says the rest");
        game.base.desk = None;
        game.studied[0] = true;
        assert!(next(&game, DUG).is_none_or(|step| step != Step::Study));
    }

    #[test]
    fn they_lead_to_an_auto_drill_on_a_node() {
        let mut runner = SimRunner::<Mine>::new(7).unwrap();
        let game = &mut runner.game;
        game.base.landing = 0;
        game.hold = oxel_inventory::container::Container::loose(Some(500));
        game.tools = [true; 3];
        game.money = 0;
        game.deepest = DEEPER;
        game.studied[0] = true;
        let rig = plan_of(game, Machine::Rig);
        assert_ne!(next(game, DUG), Some(Step::Bring(rig)), "it's a secret");
        let topic = game.secret(rig).unwrap();
        game.studied[topic] = true;
        assert_eq!(next(game, DUG), Some(Step::Bring(rig)));
        supply(game, rig);
        game.money = game.plans[rig].coins;
        assert_eq!(next(game, DUG), Some(Step::Build(rig)));
        let kit = game.kit(Machine::Rig).unwrap();
        game.hold.put(&game.items, Stack::new(kit, 1)).unwrap();
        assert_eq!(next(game, DUG), Some(Step::Seek));

        // Far from every node there is nothing to say about them.
        let copper = game.tiles.find("copper");
        let mut nodes = game.nodes.iter();
        let index = nodes.position(|node| Some(node.ore) == copper).unwrap();
        let node = game.nodes[index];
        let known = Known { nodes: true, ..DUG };
        for (away, first, then) in [
            (20.0, Step::Seek, Step::Seek),
            (4.0, Step::Node(index), Step::Hold(Machine::Rig)),
        ] {
            let game = &mut runner.game;
            for x in -5..3 {
                for y in -6..0 {
                    game.grid.set_front(node.at.offset(x, y), Kind::AIR);
                }
            }
            game.body.pos = node.middle() - DVec2::new(away, 4.5);
            runner.step(&InputFrame::default()).unwrap();
            assert_eq!(next(&runner.game, DUG), Some(first), "{away}");
            assert_eq!(next(&runner.game, known), Some(then), "{away}");
        }
        let game = &mut runner.game;
        hold(game, Machine::Rig);
        assert_eq!(next(game, known), Some(Step::Place(Machine::Rig)));
        game.hold.take(kit, 1).unwrap();
        let station = Station::new(Machine::Rig, node.seat(), &game.items, &game.recipes);
        game.base.stations.push(station);
        assert_eq!(next(game, known), Some(Step::Stoke));
        let coal = Stack::new(game.items.find("coal").unwrap(), 2);
        let store = &mut game.base.stations[1].store;
        store.put(&game.items, coal).unwrap();
        assert_ne!(next(game, known), Some(Step::Stoke));
    }

    #[test]
    fn a_first_charge_comes_with_a_warning() {
        let mut game = SimRunner::<Mine>::new(7).unwrap().game;
        game.held = KIT.iter().position(|kit| kit.1 == Held::Charge).unwrap();
        assert_eq!(next(&game, DUG), Some(Step::Blast));
        let known = Known {
            blasted: true,
            ..DUG
        };
        assert_ne!(next(&game, known), Some(Step::Blast));
    }
}
