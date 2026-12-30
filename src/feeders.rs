//! The windows of auto drills and charging posts.

use overburden::rig::TANK;

use crate::panel::{CREAM, Panel};
use crate::windows::{Sight, Touch};

/// The size that an auto drill's window wants.
pub const RIG: [i32; 2] = [330, 168];
/// And that of a charging post.
pub const POST: [i32; 2] = [240, 130];

pub fn rig(panel: &mut Panel<'_>, sight: Sight<'_>, _: &mut Touch, [x, y, ..]: [i32; 4]) {
    let state = format!("{:?}", sight.game.bore(sight.station));
    panel.text(x + 12, y + 40, &state, CREAM);
}

pub fn post(panel: &mut Panel<'_>, sight: Sight<'_>, _: &mut Touch, [x, y, ..]: [i32; 4]) {
    let coal = sight.station.store.get(TANK).map_or(0, |stack| stack.count);
    panel.text(x + 12, y + 40, &sight.goods.number(coal), CREAM);
}
