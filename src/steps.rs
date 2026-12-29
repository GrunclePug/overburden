//! The first steps: what to do next, until the robot has built its first tool.

use oxel_inventory::container::Stack;

use overburden::base::{FUEL, Machine, Page, Station};
use overburden::game::{Act, KIT, Mine};
use overburden::items::Product;

use crate::stock::Goods;
use crate::windows::{State, lacks};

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
    /// Take the furnace in hand.
    Hold,
    /// Put it down.
    Place,
    /// Fill the furnace.
    Fill,
}

/// Whether a furnace is waiting for what the robot has with it.
fn hungry(station: &Station, game: &Mine) -> bool {
    if station.machine != Machine::Furnace || State::of(station, game) == State::Working {
        return false;
    }
    let has = |slot: usize| {
        let there = station.store.get(slot).is_some();
        there || {
            let rule = &station.store.slots()[slot].rule;
            game.hold.stacks().any(|stack| rule.takes(stack.item))
        }
    };
    let fits = |stack: &Stack| station.store.room(&game.items, stack) > 0;
    has(overburden::base::IN) && has(FUEL) && game.hold.stacks().any(fits)
}

/// The next step, or `None` once the robot has built its first tool. `dug` is
/// whether the player has dug anything.
pub fn next(game: &Mine, dug: bool) -> Option<Step> {
    let plan = |makes: &dyn Fn(Product) -> bool| {
        let mut plans = game.plans.iter();
        plans.position(|plan| makes(plan.makes))
    };
    let tool = plan(&|makes| matches!(makes, Product::Tool(_)))?;
    if game.built(tool) {
        return None;
    }
    let open = game.base.opened().map(|station| station.machine);
    let page = game.base.desk.map(|desk| desk.page);
    let pod = open == Some(Machine::Pod);
    // Which page it takes, if the pod's window is open at another.
    let at = |want: Page, step: Step| match page {
        Some(page) if pod && page != want => Some(Step::Turn(want)),
        Some(_) if pod => None,
        _ => Some(step),
    };
    let kit = game.kit(Machine::Furnace);
    let furnace = plan(&|makes| matches!(makes, Product::Item(item) if Some(item) == kit));
    let placed = |station: &Station| station.machine == Machine::Furnace;
    let short = |plan: usize| {
        let mut takes = game.plans[plan].takes.iter();
        takes.any(|&(item, count)| game.supply(item) < count)
    };
    if !game.base.stations.iter().any(placed) {
        let furnace = furnace?;
        if kit.is_some_and(|kit| game.hold.count(kit) > 0) {
            let held = matches!(KIT[game.held].1, overburden::game::Held::Machine(_));
            return Some(if held { Step::Place } else { Step::Hold });
        }
        if game.can_build(furnace) {
            return at(Page::Build, Step::Build(furnace));
        }
        if !dug {
            return Some(Step::Dig);
        }
        let rock = game.strata.get(1).map_or(0, |layer| layer.from);
        if game.deepest < rock {
            return Some(Step::Reach(rock));
        }
        return if short(furnace) {
            Some(Step::Bring(furnace))
        } else {
            at(Page::Sell, Step::Earn(furnace))
        };
    }
    if game.can_build(tool) {
        return at(Page::Build, Step::Build(tool));
    }
    if game.base.stations.iter().any(|s| hungry(s, game)) {
        // Its window says the rest.
        return (open != Some(Machine::Furnace)).then_some(Step::Fill);
    }
    if short(tool) {
        Some(Step::Bring(tool))
    } else {
        at(Page::Sell, Step::Earn(tool))
    }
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
            Self::Earn(plan) => {
                let coins = goods.number(game.plans[plan].coins);
                format!("Sell at the pod. The {} costs {coins} coins.", name(plan))
            }
            Self::Build(plan) => {
                let name = name(plan);
                format!("Go to the pod, press {} and build the {name}", use_key?)
            }
            // The window itself points at the page.
            Self::Turn(_) => return None,
            Self::Hold => format!("Press {} to take the furnace", goods.key(Act::Furnace)?),
            Self::Place => {
                let key = goods.key(Act::Dig)?;
                format!("Point at the ground near you. {key} puts the furnace there.")
            }
            Self::Fill => format!("Go to the furnace and press {} twice to fill it", use_key?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use overburden::base::Desk;
    use oxel_core::SimRunner;

    /// Puts what a plan takes in the pod.
    fn pay(game: &mut Mine, plan: usize) {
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
        assert_eq!(next(&game, false), Some(Step::Dig));
        let rock = game.strata[1].from;
        assert_eq!(next(&game, true), Some(Step::Reach(rock)));
        game.deepest = rock;
        assert_eq!(next(&game, true), Some(Step::Bring(furnace)));
        pay(&mut game, furnace);
        assert_eq!(next(&game, true), Some(Step::Build(furnace)));
        let mut desk = Desk {
            station: 0,
            page: Page::Sell,
            plan: 0,
        };
        game.base.desk = Some(desk);
        assert_eq!(next(&game, true), Some(Step::Turn(Page::Build)));
        desk.page = Page::Build;
        game.base.desk = Some(desk);
        assert_eq!(next(&game, true), None, "the button is right there");
        game.base.desk = None;

        let kit = game.kit(Machine::Furnace).unwrap();
        game.hold.put(&game.items, Stack::new(kit, 1)).unwrap();
        assert_eq!(next(&game, true), Some(Step::Hold));
        game.held = KIT.len() - 1;
        assert_eq!(next(&game, true), Some(Step::Place));
        game.hold.take(kit, 1).unwrap();
        let at = game.base.stations[0].at;
        let station = Station::new(Machine::Furnace, at, &game.items, &game.recipes);
        game.base.stations.push(station);
        game.base.stations[0].store = game.hold.clone();
        assert_eq!(next(&game, true), Some(Step::Bring(tool)));
        for name in ["copper", "coal"] {
            let item = game.items.find(name).unwrap();
            game.hold.put(&game.items, Stack::new(item, 9)).unwrap();
        }
        assert_eq!(next(&game, true), Some(Step::Fill));
        for name in ["copper", "coal"] {
            let item = game.items.find(name).unwrap();
            let store = &mut game.base.stations[1].store;
            game.hold.move_to(&game.items, store, item, 9);
        }
        assert_eq!(next(&game, true), Some(Step::Bring(tool)), "it works");

        pay(&mut game, tool);
        assert_eq!(next(&game, true), Some(Step::Earn(tool)));
        game.money = game.plans[tool].coins;
        assert_eq!(next(&game, true), Some(Step::Build(tool)));
        game.tools[index] = true;
        assert_eq!(next(&game, true), None, "and it knows the rest");
    }
}
