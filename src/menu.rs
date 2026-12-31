//! The menu over a paused game: where the player is, and every setting.

use overburden::game::{Act, Mine};
use overburden::world;
use oxel_2d::glam::Vec2;
use oxel_2d::{Art, ArtError, Canvas, Hud, Input, KeyCode, MouseButton, Saved, SpriteId};
use oxel_core::{Sim, SoundEvent, SoundId};

use crate::chart::Chart;
use crate::hud::{LEAST, ease};
use crate::options::{Frame, Options};
use crate::panel::{CREAM, GOLD, LOOKS, Panel, Stuff, WHITE, ground};
use crate::widgets::{DIM, Hand, ITEM, SLIDE, percent, slide_from, wrap};

type Shell<'a> = oxel_2d::Shell<'a, Act, Options>;

/// The settings panel's size, which every window has room for.
const WIDE: i32 = 516;
const TALL: i32 = 296;
/// How wide a picker is.
const PICK: i32 = 132;
/// How tall a key's row is, and how many show at once.
const KEY_ROW: i32 = 19;
const KEY_ROWS: usize = 10;
/// Seconds the player has to keep a new window mode.
const TRIAL: f32 = 10.0;
/// Seconds the menu takes to settle.
const SETTLE: f32 = 0.14;
/// The minutes between autosaves to pick from.
const AUTOSAVES: [u32; 5] = [0, 1, 5, 10, 30];

/// The menu's sounds, which follow the game's in the sound bank.
#[derive(Clone, Copy)]
enum Noise {
    Move = overburden::game::HISS.0 as isize + 1,
    Pick,
    Back,
}
/// What a volume is tried out with.
const SAMPLE: u32 = overburden::game::Noise::Break as u32;

/// The actions in the order the player reads them.
const ACTS: [(Act, &str); 30] = [
    (Act::Left, "Move left"),
    (Act::Right, "Move right"),
    (Act::Up, "Climb up a wall"),
    (Act::Down, "Climb or drop down"),
    (Act::Jump, "Jump, hold to fly"),
    (Act::Sprint, "Sprint"),
    (Act::Dig, "Dig or place"),
    (Act::Precise, "Precise digging, or take all"),
    (Act::Torch, "Place a torch"),
    (Act::Dump, "Dump dirt"),
    (Act::Use, "Open, or the main button"),
    (Act::Other, "Turn, or the second button"),
    (Act::Page, "Hide labels, or next page"),
    (Act::Overview, "Overview of the mine"),
    (Act::Hide, "Hide the interface"),
    (Act::Whole, "Whole line, or take 100"),
    (Act::Copy, "Copy how it is set up"),
    (Act::Paste, "Paste onto another"),
    (Act::Pick, "Take the pickaxe"),
    (Act::Drill, "Take the mining tool"),
    (Act::Third, "Take the wrench"),
    (Act::Fourth, "Take the fourth thing"),
    (Act::Fifth, "Take the fifth thing"),
    (Act::Sixth, "Take the sixth thing"),
    (Act::Seventh, "Take the seventh thing"),
    (Act::Eighth, "Take the eighth thing"),
    (Act::Ninth, "Take the ninth thing"),
    (Act::Tenth, "Take the tenth thing"),
    (Act::Next, "Next tool"),
    (Act::Back, "Previous tool"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Pause,
    Game,
    Interface,
    Video,
    Sound,
    Controls,
}

const TABS: [(Page, &str); 5] = [
    (Page::Game, "Game"),
    (Page::Interface, "Interface"),
    (Page::Video, "Video"),
    (Page::Sound, "Sound"),
    (Page::Controls, "Controls"),
];

impl Page {
    fn sets(self) -> &'static [Set] {
        match self {
            Self::Pause | Self::Controls => &[],
            Self::Game => &[
                Set::Click,
                Set::Tips,
                Set::Warnings,
                Set::PauseAway,
                Set::Autosave,
            ],
            Self::Interface => &[
                Set::Frame,
                Set::Size,
                Set::Names,
                Set::Short,
                Set::Strip,
                Set::Pickups,
            ],
            Self::Video => &[Set::Window, Set::Zoom, Set::Vsync, Set::Jolts, Set::Bright],
            Self::Sound => &[Set::Volume, Set::Effects, Set::MuteAway],
        }
    }
}

/// A setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Set {
    Click,
    Tips,
    Warnings,
    PauseAway,
    Autosave,
    Frame,
    Size,
    Names,
    Short,
    Strip,
    Pickups,
    Window,
    Zoom,
    Vsync,
    Jolts,
    Bright,
    Volume,
    Effects,
    MuteAway,
}

/// How a setting shows.
enum Widget {
    Switch(bool),
    Pick(String),
    Slide(f32),
    Frames,
}

/// Moves `by` steps through `all` values, around the ends.
fn cycle(at: usize, by: i32, all: usize) -> usize {
    (at as i32 + by).rem_euclid(all as i32) as usize
}

/// Steps through no size and sizes from 1 to `most`.
fn cycle_size(size: Option<u32>, by: i32, most: u32) -> Option<u32> {
    let at = size.map_or(0, |size| size.min(most)) as usize;
    let next = cycle(at, by, most as usize + 1) as u32;
    (next > 0).then_some(next)
}

impl Set {
    fn label(self) -> &'static str {
        match self {
            Self::Click => "Dig button",
            Self::Tips => "Tips",
            Self::Warnings => "Warnings",
            Self::PauseAway => "Pause when I switch windows",
            Self::Autosave => "Autosave",
            Self::Frame => "Frame",
            Self::Size => "Size",
            Self::Names => "Hold list",
            Self::Short => "Big numbers",
            Self::Strip => "Depth strip",
            Self::Pickups => "Item pickup text",
            Self::Window => "Window",
            Self::Zoom => "Zoom",
            Self::Vsync => "V-sync",
            Self::Jolts => "Shakes and flashes",
            Self::Bright => "Cave brightness",
            Self::Volume => "Everything",
            Self::Effects => "Digging and machines",
            Self::MuteAway => "Mute when I switch windows",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::Click => "Click once to start digging and again to stop. Easier on your hand.",
            Self::Tips => "A line above the hotbar on how to get going.",
            Self::Warnings => "Signs by the hotbar and on machines that stopped.",
            Self::PauseAway => "The mine waits while you are somewhere else.",
            Self::Autosave => "It also saves whenever you pause or quit.",
            Self::Frame => "The frame around every panel, and this menu too.",
            Self::Size => "How big the panels are. Auto makes them as big as fits.",
            Self::Names => "Icons alone take less room.",
            Self::Short => "How the hold and your money are written from 10,000 up.",
            Self::Strip => "The strip on the left that shows how deep you are.",
            Self::Pickups => "Names what you found above the robot.",
            Self::Window => "Borderless covers the whole screen.",
            Self::Zoom => "How big the world is. - and = change it while you play.",
            Self::Vsync => "Stops the picture from tearing. Off can feel quicker.",
            Self::Jolts => "What a blast does to the whole picture.",
            Self::Bright => "Turn this up until you can just make out the coal on the left.",
            Self::Volume | Self::Effects => {
                "Plays a short sound when you let go, so you can hear the level."
            }
            Self::MuteAway => "Silence while another window is in front.",
        }
    }

    fn height(self) -> i32 {
        match self {
            Self::Frame => 80,
            Self::Bright => 86,
            _ => 24,
        }
    }

    fn widget(self, shell: &Shell<'_>, fit: u32) -> Widget {
        let (game, runner) = (&*shell.game, &*shell.runner);
        let pick = |text: &str| Widget::Pick(text.to_owned());
        match self {
            Self::Click => pick(if game.click { "Click on, off" } else { "Hold" }),
            Self::Tips => Widget::Switch(game.tips),
            Self::Warnings => Widget::Switch(game.warnings),
            Self::PauseAway => Widget::Switch(runner.pause_away),
            Self::Autosave => match runner.autosave {
                0 => pick("Off"),
                1 => pick("Every minute"),
                n => Widget::Pick(format!("Every {n} min")),
            },
            Self::Frame => Widget::Frames,
            Self::Size => Widget::Pick(match game.size {
                None => format!("Auto, {fit}x"),
                Some(_) => format!("{}x", game.scale(fit)),
            }),
            Self::Names => pick(if game.names { "Names" } else { "Icons only" }),
            Self::Short => Widget::Pick(game.number(12_480)),
            Self::Strip => Widget::Switch(game.strip),
            Self::Pickups => Widget::Switch(game.pickups),
            Self::Window => pick(if runner.fullscreen {
                "Borderless"
            } else {
                "Windowed"
            }),
            Self::Zoom => Widget::Pick(match runner.zoom {
                None => format!("Auto, {}x", shell.zoom),
                Some(zoom) => format!("{zoom}x"),
            }),
            Self::Vsync => Widget::Switch(runner.vsync),
            Self::Jolts => Widget::Switch(game.jolts),
            Self::Bright => Widget::Slide(game.bright),
            Self::Volume => Widget::Slide(runner.volume),
            Self::Effects => Widget::Slide(runner.effects),
            Self::MuteAway => Widget::Switch(runner.mute_away),
        }
    }

    /// Goes to the next value, or the one before for a negative `by`.
    fn turn(self, shell: &mut Shell<'_>, fit: u32, by: i32) {
        let (game, runner) = (&mut *shell.game, &mut *shell.runner);
        match self {
            Self::Click => game.click = !game.click,
            Self::Tips => game.tips = !game.tips,
            Self::Warnings => game.warnings = !game.warnings,
            Self::PauseAway => runner.pause_away = !runner.pause_away,
            Self::Autosave => {
                let at = AUTOSAVES.iter().rposition(|&n| n <= runner.autosave);
                runner.autosave = AUTOSAVES[cycle(at.unwrap_or(0), by, AUTOSAVES.len())];
            }
            Self::Frame => {
                let at = cycle(game.frame as usize, by, Frame::ALL.len());
                game.frame = Frame::ALL[at].0;
            }
            Self::Size => game.size = cycle_size(game.size, by, fit),
            Self::Names => game.names = !game.names,
            Self::Short => game.short = !game.short,
            Self::Strip => game.strip = !game.strip,
            Self::Pickups => game.pickups = !game.pickups,
            Self::Jolts => game.jolts = !game.jolts,
            Self::Window => runner.fullscreen = !runner.fullscreen,
            Self::Zoom => runner.zoom = cycle_size(runner.zoom, by, 8),
            Self::Vsync => runner.vsync = !runner.vsync,
            Self::Bright | Self::Volume | Self::Effects => {
                if let Some(share) = self.share(shell) {
                    // Onto the next multiple of 5%.
                    *share = ((*share * 20.0).round() + by as f32).clamp(0.0, 20.0) / 20.0;
                }
            }
            Self::MuteAway => runner.mute_away = !runner.mute_away,
        }
    }

    /// What a slider moves.
    fn share<'a>(self, shell: &'a mut Shell<'_>) -> Option<&'a mut f32> {
        match self {
            Self::Bright => Some(&mut shell.game.bright),
            Self::Volume => Some(&mut shell.runner.volume),
            Self::Effects => Some(&mut shell.runner.effects),
            _ => None,
        }
    }

    fn reset(self, shell: &mut Shell<'_>) {
        let (game, runner) = (&mut *shell.game, &mut *shell.runner);
        let fresh = Options::default();
        let plain = oxel_2d::Options::<Act>::default();
        match self {
            Self::Click => game.click = fresh.click,
            Self::Tips => game.tips = fresh.tips,
            Self::Warnings => game.warnings = fresh.warnings,
            Self::PauseAway => runner.pause_away = plain.pause_away,
            Self::Autosave => runner.autosave = plain.autosave,
            Self::Frame => game.frame = fresh.frame,
            Self::Size => game.size = fresh.size,
            Self::Names => game.names = fresh.names,
            Self::Short => game.short = fresh.short,
            Self::Strip => game.strip = fresh.strip,
            Self::Pickups => game.pickups = fresh.pickups,
            Self::Jolts => game.jolts = fresh.jolts,
            Self::Window => runner.fullscreen = plain.fullscreen,
            Self::Zoom => runner.zoom = plain.zoom,
            Self::Vsync => runner.vsync = plain.vsync,
            Self::Bright => game.bright = fresh.bright,
            Self::Volume => runner.volume = plain.volume,
            Self::Effects => runner.effects = plain.effects,
            Self::MuteAway => runner.mute_away = plain.mute_away,
        }
    }
}

/// Puts `input` in one of the two columns of `act`, or empties it.
fn bind(shell: &mut Shell<'_>, act: Act, column: usize, input: Option<Input>) {
    let mut inputs = shell.inputs(act);
    let old = inputs.iter().position(|&i| Some(i) == input);
    match (input, old) {
        // It is in the other column, so the two change places.
        (Some(_), Some(old)) if column < inputs.len() => inputs.swap(old, column),
        (Some(_), Some(_)) => {}
        (Some(input), None) if column < inputs.len() => inputs[column] = input,
        (Some(input), None) => inputs.push(input),
        (None, _) if column < inputs.len() => {
            inputs.remove(column);
        }
        (None, _) => {}
    }
    shell.runner.keys.remove(&act);
    if shell.inputs(act) != inputs {
        shell.runner.keys.insert(act, inputs);
    }
}

/// What else `input` does, besides `act`.
fn clash(shell: &Shell<'_>, act: Act, input: Input) -> Option<&'static str> {
    // The robot drives on while it takes up a whole line.
    let friends = [Act::Sprint, Act::Whole];
    let other = |(other, _): &&(Act, &str)| {
        let both = friends.contains(&act) && friends.contains(other);
        *other != act && !both && shell.inputs(*other).contains(&input)
    };
    ACTS.iter().find(other).map(|&(_, name)| name)
}

/// How long `ticks` are, for the player.
fn time(ticks: u64) -> String {
    let minutes = ticks / 3600;
    match (minutes / 60, minutes % 60) {
        (0, 0) => format!("{} s", ticks / 60),
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// What the player asks for with the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Back,
    NextTab,
    LastTab,
    Clear,
    Reset,
}

fn ask(input: Input) -> Option<Ask> {
    let Input::Key(key) = input else {
        return None;
    };
    Some(match key {
        KeyCode::ArrowUp | KeyCode::KeyW => Ask::Up,
        KeyCode::ArrowDown | KeyCode::KeyS => Ask::Down,
        KeyCode::ArrowLeft | KeyCode::KeyA => Ask::Left,
        KeyCode::ArrowRight | KeyCode::KeyD => Ask::Right,
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Ask::Enter,
        KeyCode::Escape => Ask::Back,
        KeyCode::Tab | KeyCode::KeyE | KeyCode::PageDown => Ask::NextTab,
        KeyCode::KeyQ | KeyCode::PageUp => Ask::LastTab,
        KeyCode::Backspace => Ask::Clear,
        KeyCode::Delete => Ask::Reset,
        _ => return None,
    })
}

pub struct Menu {
    stuff: Stuff,
    play: SpriteId,
    gear: SpriteId,
    keys: SpriteId,
    door: SpriteId,
    tabs: [SpriteId; 5],
    bolt: SpriteId,
    coin: SpriteId,
    mini: SpriteId,
    /// What the brightness is tried out on, from dark to bright.
    ores: Vec<SpriteId>,
    page: Page,
    /// The row the player is at, and the column among the keys.
    row: usize,
    column: usize,
    /// The first key's row that shows.
    top: usize,
    /// The slider the mouse holds.
    slide: Option<Set>,
    /// Whether the mouse holds the scrollbar.
    scroll: bool,
    /// Whether the next press is a key for the row the player is at.
    waiting: bool,
    /// Seconds left to keep a new window mode.
    trial: Option<f32>,
    /// Seconds since the menu opened.
    age: f32,
    cursor: [i32; 2],
    chart: Option<Chart>,
}

impl Menu {
    pub fn new(art: &Art) -> Result<Self, ArtError> {
        let ores = [
            "coal", "copper", "iron", "coal", "gold", "copper", "crystal",
        ];
        let icon = |name: &str| art.sprite(&format!("menu_{name}"));
        Ok(Self {
            stuff: Stuff::new(art)?,
            play: icon("play")?,
            gear: icon("gear")?,
            keys: icon("keys")?,
            door: icon("door")?,
            tabs: [
                art.sprite("icon_pick_plain")?,
                icon("frame")?,
                icon("screen")?,
                icon("sound")?,
                icon("keys")?,
            ],
            bolt: art.sprite("bolt")?,
            coin: art.sprite("coin")?,
            mini: art.sprite("mini")?,
            ores: ores
                .iter()
                .map(|name| art.sprite(&format!("item_{name}")))
                .collect::<Result<_, _>>()?,
            page: Page::Pause,
            row: 0,
            column: 0,
            top: 0,
            slide: None,
            scroll: false,
            waiting: false,
            trial: None,
            age: 0.0,
            cursor: [-1, -1],
            chart: None,
        })
    }

    pub fn draw(&mut self, game: &Mine, sim: &Sim, hud: &mut Hud<'_>, shell: &mut Shell<'_>) {
        if shell.opened {
            self.go(Page::Pause, 0);
            self.trial = None;
            self.age = 0.0;
            self.chart = Some(Chart::new(game, [176, 116]));
        }
        self.age += shell.elapsed;
        let let_go = hud.ui.mouse_released();
        let cursor = hud.ui.cursor_pos();
        let fit = Canvas::fit(hud.view.size, LEAST);
        let canvas = hud.canvas(shell.game.scale(fit));
        let at = cursor.map_or(self.cursor, |at| canvas.at(Vec2::from(at)));
        let clicked = shell.pressed.contains(&Input::Mouse(MouseButton::Left));
        let hand = Hand {
            at,
            moved: at != self.cursor || clicked,
            clicked,
            let_go,
            again: false,
        };
        self.cursor = at;
        let look = &LOOKS[shell.game.frame as usize];
        let mut panel = Panel::new(canvas, look, self.stuff);
        // It drops into place while the mine goes dark.
        let part = ease(self.age / SETTLE);
        panel.shade(0.7 * part);
        let drop = -((1.0 - part) * 14.0).round() as i32;

        if self.page == Page::Pause {
            self.pause(&mut panel, game, sim, shell, hand, drop);
            return;
        }
        let mut quiet = hand;
        let mut asks: Vec<Ask> = Vec::new();
        if self.waiting {
            quiet = hand.away();
            if let Some(&input) = shell.pressed.first() {
                self.answer(shell, input);
            }
        } else if self.trial.is_some() {
            quiet = hand.away();
        } else {
            asks = shell.pressed.iter().copied().filter_map(ask).collect();
        }
        self.settings(&mut panel, shell, quiet, &asks, fit);
        self.try_window(&mut panel, shell, hand);
    }

    fn go(&mut self, page: Page, row: usize) {
        self.page = page;
        self.row = row;
        self.column = 0;
        self.top = 0;
        self.slide = None;
        self.scroll = false;
        self.waiting = false;
    }

    /// The first page: go on, or see how far the mine got.
    fn pause(
        &mut self,
        panel: &mut Panel<'_>,
        game: &Mine,
        sim: &Sim,
        shell: &mut Shell<'_>,
        hand: Hand,
        drop: i32,
    ) {
        let (w, h) = (364, 246);
        let [width, height] = panel.canvas().size();
        let (x, y) = ((width - w) / 2, (height - h) / 2 + drop);
        panel.frame(x, y, w, h);
        panel.text(x + 14, y + 12, "Paused", CREAM);
        let (saved, lamp) = match shell.saved {
            Saved::Yes => ("Game saved", [0x9dff8a, 0x3fae4a]),
            Saved::Failed => ("Saving failed", [0xffb09a, 0xc43c33]),
            Saved::Never => ("Not saved", [0x8d8496, 0x5f5a6c]),
        };
        panel.text_to(x + w - 14, y + 12, saved, DIM);
        let wide = panel.canvas().width(saved);
        panel.lamp(x + w - 26 - wide, y + 14, lamp);
        panel.groove(x + 8, y + 28, w - 16);

        let quit = match shell.saved {
            Saved::Never => "Quit",
            _ => "Save and quit",
        };
        let items = [
            (self.play, "Resume", 40),
            (self.gear, "Settings", 75),
            (self.keys, "Controls", 110),
            (self.door, quit, 206),
        ];
        let (left, wide) = (x + 12, 150);
        let mut chosen = None;
        for (i, &(_, _, down)) in items.iter().enumerate() {
            if hand.over([left, y + down, wide, ITEM]) {
                if hand.moved && self.row != i {
                    self.row = i;
                    say(shell, Noise::Move);
                }
                if hand.clicked {
                    chosen = Some(i);
                }
            }
        }
        for ask in shell.pressed.iter().copied().filter_map(ask) {
            match ask {
                Ask::Up | Ask::Down => {
                    let by = if ask == Ask::Up { -1 } else { 1 };
                    self.row = cycle(self.row, by, items.len());
                    say(shell, Noise::Move);
                }
                Ask::Enter => chosen = Some(self.row),
                Ask::Back => chosen = Some(0),
                _ => {}
            }
        }
        for (i, &(icon, text, down)) in items.iter().enumerate() {
            panel.item(left, y + down, wide, icon, text, self.row == i);
        }
        let esc = panel.canvas().width("Esc") + 17;
        panel.key(left + wide - esc, y + 47, "Esc", false);
        panel.groove(left, y + 193, wide);

        let (from, room) = (x + 176, w - 188);
        self.mine(panel, from, y + 40);
        let depth = format!("{} m", game.deepest);
        for (i, (what, value)) in (0..).zip([
            ("World", world::name(sim.seed())),
            ("Time played", time(sim.tick.0)),
            ("Deepest", depth),
            ("Seed", sim.seed().to_string()),
        ]) {
            let y = y + 168 + i * 17;
            panel.text(from + 2, y, what, DIM);
            panel.text_to(from + room - 2, y, &value, CREAM);
        }

        match chosen {
            Some(0) => {
                say(shell, Noise::Back);
                shell.resume();
            }
            Some(1) => self.turn_to(shell, Page::Game),
            Some(2) => self.turn_to(shell, Page::Controls),
            Some(_) => shell.quit(),
            None => {}
        }
    }

    fn turn_to(&mut self, shell: &mut Shell<'_>, page: Page) {
        say(shell, Noise::Pick);
        self.go(page, 0);
    }

    /// The map of the mine.
    fn mine(&self, panel: &mut Panel<'_>, x: i32, y: i32) {
        let Some(chart) = &self.chart else {
            return;
        };
        let [w, h] = chart.size();
        panel.well(x, y, w, h, 0);
        for &([across, down, wide], color) in chart.runs() {
            panel.rect(x + across, y + down, wide, 1, color);
        }
        if let Some((down, depth)) = chart.next {
            for at in (0..w).step_by(6) {
                panel.veil(x + at, y + down, 3.min(w - at), 1, GOLD, 0.8);
            }
            // Under the line, or over it at the bottom.
            let text = if down + 16 < h { down + 4 } else { down - 13 };
            let label = format!("Next stop {depth} m");
            panel.text_to(x + w - 5, y + text, &label, GOLD);
        }
        let [across, down] = chart.robot;
        panel.sprite(self.mini, x + (across - 5).clamp(0, w - 10), y + down - 4);
        panel.inset(x, y, w, h);
    }

    /// A page of settings.
    fn settings(
        &mut self,
        panel: &mut Panel<'_>,
        shell: &mut Shell<'_>,
        hand: Hand,
        asks: &[Ask],
        fit: u32,
    ) {
        let [width, height] = panel.canvas().size();
        let (x, y) = ((width - WIDE) / 2, (height - TALL) / 2);
        panel.frame(x, y, WIDE, TALL);
        panel.sprite(self.gear, x + 13, y + 11);
        panel.text(x + 31, y + 12, "Settings", CREAM);
        let esc = panel.canvas().width("Esc");
        let back = hand.over([x + WIDE - 70, y + 6, 62, 20]);
        panel.key(x + WIDE - 20 - esc, y + 10, "Esc", back);
        let color = if back { CREAM } else { DIM };
        panel.text_to(x + WIDE - 26 - esc, y + 12, "Back", color);
        panel.groove(x + 8, y + 28, WIDE - 16);

        let mut page = self.page;
        for (i, (&(tab, name), &icon)) in (0..).zip(TABS.iter().zip(&self.tabs)) {
            let rect = [x + 11, y + 38 + i * 31, 118, ITEM];
            let near = hand.over(rect);
            panel.tab([rect[0], rect[1], rect[2]], name, tab == self.page, near);
            // The tool is a little bigger than the menu's own icons.
            let inset = if tab == Page::Game { 6 } else { 8 };
            panel.sprite(icon, rect[0] + inset, rect[1] + inset);
            if near && hand.clicked {
                page = tab;
            }
        }
        for ask in asks {
            let at = TABS.iter().position(|&(tab, _)| tab == page).unwrap_or(0);
            match ask {
                Ask::NextTab => page = TABS[cycle(at, 1, TABS.len())].0,
                Ask::LastTab => page = TABS[cycle(at, -1, TABS.len())].0,
                _ => {}
            }
        }

        let (cx, cy, cw, ch) = (x + 139, y + 38, WIDE - 150, TALL - 84);
        panel.well(cx, cy, cw, ch, 0x17131e);
        let help = if self.page == Page::Controls {
            self.controls(panel, shell, hand, asks, [cx, cy, cw, ch])
        } else {
            self.rows(panel, shell, hand, asks, [cx, cy, cw, ch], fit)
        };
        panel.inset(cx, cy, cw, ch);
        let lines = wrap(panel.canvas(), &help, cw - 4);
        let top = if lines.len() == 1 { 5 } else { 0 };
        for (i, line) in (0..).zip(&lines) {
            panel.text(x + 141, y + TALL - 38 + i * 15 + top, line, 0xd8c9b4);
        }

        let reset = [x + 11, y + TALL - 37, 118, 19];
        let near = hand.over(reset);
        let at = panel.key(x + 13, y + TALL - 35, "Del", near);
        let color = if near { CREAM } else { DIM };
        panel.text(at + 2, y + TALL - 33, "Reset page", color);
        if asks.contains(&Ask::Reset) || near && hand.clicked {
            self.reset(shell);
        }
        if page != self.page {
            self.turn_to(shell, page);
        }
        if asks.contains(&Ask::Back) || back && hand.clicked {
            let row = if self.page == Page::Controls { 2 } else { 1 };
            say(shell, Noise::Back);
            self.go(Page::Pause, row);
        }
    }

    fn reset(&mut self, shell: &mut Shell<'_>) {
        say(shell, Noise::Pick);
        let before = shell.runner.fullscreen;
        for set in self.page.sets() {
            set.reset(shell);
        }
        if self.page == Page::Controls {
            shell.runner.keys.clear();
        }
        self.watch(shell, before);
    }

    /// Asks whether to keep the window mode if it isn't what it was.
    fn watch(&mut self, shell: &Shell<'_>, before: bool) {
        if shell.runner.fullscreen != before {
            self.trial = Some(TRIAL);
        }
    }

    /// The settings of a page. Returns what the picked one does.
    fn rows(
        &mut self,
        panel: &mut Panel<'_>,
        shell: &mut Shell<'_>,
        hand: Hand,
        asks: &[Ask],
        [x, y, w, _]: [i32; 4],
        fit: u32,
    ) -> String {
        let sets = self.page.sets();
        let before = shell.runner.fullscreen;
        for &ask in asks {
            let set = sets[self.row.min(sets.len() - 1)];
            match ask {
                Ask::Up | Ask::Down => {
                    let by = if ask == Ask::Up { -1 } else { 1 };
                    self.row = cycle(self.row, by, sets.len());
                    say(shell, Noise::Move);
                }
                Ask::Left | Ask::Right | Ask::Enter => {
                    let slides = matches!(set.widget(shell, fit), Widget::Slide(_));
                    if ask == Ask::Enter && slides {
                        continue;
                    }
                    set.turn(shell, fit, if ask == Ask::Left { -1 } else { 1 });
                    say_set(shell, set);
                }
                _ => {}
            }
        }
        if let Some(set) = self.slide {
            let share = (hand.at[0] - slide_from(x + w - 9)) as f32 / SLIDE as f32;
            if let Some(to) = set.share(shell) {
                *to = percent(share.clamp(0.0, 1.0)) as f32 / 100.0;
            }
            if hand.let_go {
                self.slide = None;
                say_set(shell, set);
            }
        }
        let mut top = y + 5;
        for (i, &set) in sets.iter().enumerate() {
            let rect = [x, top, w, set.height() - 2];
            if hand.over(rect) && hand.moved && self.slide.is_none() && self.row != i {
                self.row = i;
                say(shell, Noise::Move);
            }
            let picked = self.row == i;
            if picked {
                panel.picked(rect[0], rect[1], rect[2], rect[3]);
            }
            let color = if picked { WHITE } else { CREAM };
            panel.text(x + 9, top + 6, set.label(), color);
            self.widget(panel, shell, hand, set, rect, fit);
            top += set.height();
        }
        self.watch(shell, before);
        sets[self.row.min(sets.len() - 1)].help().to_owned()
    }

    /// One setting's switch, picker or slider.
    fn widget(
        &mut self,
        panel: &mut Panel<'_>,
        shell: &mut Shell<'_>,
        hand: Hand,
        set: Set,
        rect: [i32; 4],
        fit: u32,
    ) {
        let [x, y, w, _] = rect;
        let right = x + w - 9;
        let near = hand.over(rect) && self.slide.is_none();
        match set.widget(shell, fit) {
            Widget::Switch(on) => {
                panel.switch(right, y + 4, on);
                if near && hand.clicked {
                    set.turn(shell, fit, 1);
                    say_set(shell, set);
                }
            }
            Widget::Pick(text) => {
                // Its left half goes back and its right half on.
                let half = PICK / 2;
                let sides = [right - PICK, right - half];
                let near = sides.map(|from| hand.over([from, y, half, 22]) && near);
                panel.picker(right, y + 3, PICK, &text, near);
                if hand.clicked && (near[0] || near[1]) {
                    set.turn(shell, fit, if near[0] { -1 } else { 1 });
                    say_set(shell, set);
                }
            }
            Widget::Slide(share) => {
                panel.slider(right, y + 3, share);
                let from = slide_from(right);
                if near && hand.clicked && hand.over([from - 5, y, SLIDE + 10, 22]) {
                    self.slide = Some(set);
                }
                if set == Set::Bright {
                    self.dark(panel, shell.game, [x + 9, y + 26, w - 18, 50]);
                }
            }
            Widget::Frames => self.frames(panel, shell, hand, x, y),
        }
    }

    /// The three frames, as they would look.
    fn frames(&self, panel: &mut Panel<'_>, shell: &mut Shell<'_>, hand: Hand, x: i32, y: i32) {
        for (i, (frame, name)) in (0..).zip(Frame::ALL) {
            let (fx, fy) = (x + 66 + i * 98, y + 6);
            let on = shell.game.frame == frame;
            let near = hand.over([fx - 3, fy - 3, 92, 66]);
            if on {
                panel.round([fx - 4, fy - 4, 94, 53], 4, crate::panel::over(GOLD, 0.35));
                panel.round([fx - 3, fy - 3, 92, 51], 3, crate::panel::ink(0x120e16));
                panel.round([fx - 2, fy - 2, 90, 49], 2, crate::panel::ink(GOLD));
            }
            panel.set_look(&LOOKS[frame as usize]);
            panel.frame(fx, fy, 86, 43);
            panel.set_look(&LOOKS[shell.game.frame as usize]);
            panel.sprite(self.bolt, fx + 12, fy + 10);
            for cell in 0..6 {
                let [light, dark] = if cell < 4 {
                    [0x6cecff, 0x2fa9cf]
                } else {
                    [0x2a2533, 0x2a2533]
                };
                panel.rect(fx + 24 + cell * 8, fy + 10, 6, 8, light);
                panel.rect(fx + 24 + cell * 8, fy + 14, 6, 4, dark);
            }
            panel.sprite(self.coin, fx + 11, fy + 24);
            panel.text(fx + 24, fy + 24, &shell.game.number(1240), GOLD);
            let color = match (on, near) {
                (true, _) => GOLD,
                (false, true) => WHITE,
                (false, false) => CREAM,
            };
            panel.text_mid(fx + 43, fy + 53, name, color);
            if near && hand.clicked && !on {
                shell.game.frame = frame;
                say(shell, Noise::Pick);
            }
        }
    }

    /// Ores from the dark into the light, to find the right brightness.
    fn dark(&self, panel: &mut Panel<'_>, options: &Options, [x, y, w, h]: [i32; 4]) {
        panel.well(x, y, w, h, 0);
        let ambient = options.ambient();
        // As bright as a torch leaves it at that distance.
        let light = |across: i32| {
            let near = across as f32 / w as f32;
            ambient * 4.0 + 0.45 * near * near * near
        };
        for at in (0..w).step_by(6) {
            let bright = light(at).sqrt();
            let slice = [x + at, y, 6.min(w - at), h];
            panel.ground(slice, ground("stone"), 60, bright);
        }
        for (i, &ore) in (0..).zip(&self.ores) {
            let at = 20 + i * 49;
            panel.lit_sprite(ore, x + at, y + 17, (light(at + 8) * 2.4).min(1.0));
        }
        panel.inset(x, y, w, h);
    }

    /// Every action and its keys. Returns what to do about the picked one.
    fn controls(
        &mut self,
        panel: &mut Panel<'_>,
        shell: &mut Shell<'_>,
        hand: Hand,
        asks: &[Ask],
        [x, y, w, h]: [i32; 4],
    ) -> String {
        let most = ACTS.len() - KEY_ROWS;
        for &ask in asks {
            match ask {
                Ask::Up | Ask::Down => {
                    let by = if ask == Ask::Up { -1 } else { 1 };
                    self.row = cycle(self.row, by, ACTS.len());
                    // Scrolls no farther than it has to.
                    let least = (self.row + 1).saturating_sub(KEY_ROWS);
                    self.top = self.top.clamp(least, self.row);
                    say(shell, Noise::Move);
                }
                Ask::Left | Ask::Right => {
                    self.column = usize::from(ask == Ask::Right);
                    say(shell, Noise::Move);
                }
                Ask::Enter => {
                    self.waiting = true;
                    say(shell, Noise::Pick);
                }
                Ask::Clear => {
                    bind(shell, ACTS[self.row].0, self.column, None);
                    say(shell, Noise::Back);
                }
                _ => {}
            }
        }
        let mut wheeled = false;
        if !self.waiting {
            for input in shell.pressed {
                if let Input::Wheel(up) = input {
                    self.top = if *up {
                        self.top.saturating_sub(1)
                    } else {
                        (self.top + 1).min(most)
                    };
                    wheeled = true;
                }
            }
        }

        // The scrollbar.
        let (bar, long) = ([x + w - 6, y + 2, 4, h - 4], h - 4);
        let knob = long * KEY_ROWS as i32 / ACTS.len() as i32;
        let wide = [x + w - 9, y, 9, h];
        if hand.clicked && hand.over(wide) {
            self.scroll = true;
        }
        if hand.let_go {
            self.scroll = false;
        }
        if self.scroll {
            let along = (hand.at[1] - bar[1] - knob / 2) as f32 / (long - knob) as f32;
            self.top = (along.clamp(0.0, 1.0) * most as f32).round() as usize;
        }
        panel.rect(bar[0], bar[1], bar[2], bar[3], 0x0d0a12);
        let down = (long - knob) * self.top as i32 / most as i32;
        let lit = self.scroll || hand.over(wide);
        let color = if lit { 0xb9c4d0 } else { 0x7c86a0 };
        panel.rect(bar[0], bar[1] + down, 4, knob, color);
        panel.rect(bar[0], bar[1] + down, 1, knob, 0xb9c4d0);

        let w = w - 8;
        let columns = [x + w - 114, x + w - 43];
        for (at, name) in columns.into_iter().zip(["Key", "Second"]) {
            panel.text_mid(at, y + 7, name, DIM);
        }
        let mut help = String::from("Click a key to change it. A key used twice turns red.");
        for (line, i) in (0..).zip(self.top..(self.top + KEY_ROWS).min(ACTS.len())) {
            let (act, name) = ACTS[i];
            let top = y + 21 + line * KEY_ROW;
            let rect = [x, top, w, KEY_ROW];
            let near = hand.over(rect) && !self.scroll;
            let column = usize::from(hand.at[0] > (columns[0] + columns[1]) / 2);
            if near && (hand.moved || wheeled) {
                if self.row != i || self.column != column && hand.at[0] > columns[0] - 36 {
                    say(shell, Noise::Move);
                }
                self.row = i;
                self.column = column;
            }
            let picked = self.row == i;
            if picked {
                panel.picked(x, top, w, KEY_ROW);
            } else if i % 2 == 1 {
                panel.veil(x, top, w, KEY_ROW, WHITE, 0.035);
            }
            let color = if picked { WHITE } else { CREAM };
            panel.text(x + 9, top + 4, name, color);
            let inputs = shell.inputs(act);
            for (side, &at) in columns.iter().enumerate() {
                let here = picked && self.column == side;
                if here && self.waiting {
                    panel.waiting(at, top + 1, "Press a key");
                } else if let Some(&input) = inputs.get(side) {
                    let other = clash(shell, act, input);
                    panel.cap(at, top + 3, &input.to_string(), here, other.is_some());
                    if let Some(other) = other.filter(|_| here) {
                        help = format!("{input} is also set for \"{other}\".");
                    }
                } else {
                    let color = if here { GOLD } else { 0x5f5a6c };
                    panel.rect(at - 4, top + 9, 8, 1, color);
                }
            }
            if near && hand.clicked && hand.at[0] > columns[0] - 36 {
                self.waiting = true;
                say(shell, Noise::Pick);
            }
        }
        if self.waiting {
            "Press the new key, or Esc to keep the old one. Backspace leaves it empty.".to_owned()
        } else {
            help
        }
    }

    /// Takes the key the player pressed for the action they are at.
    fn answer(&mut self, shell: &mut Shell<'_>, input: Input) {
        self.waiting = false;
        let act = ACTS[self.row].0;
        match input {
            Input::Key(KeyCode::Escape) => {
                say(shell, Noise::Back);
                return;
            }
            Input::Key(KeyCode::Backspace) => bind(shell, act, self.column, None),
            _ => bind(shell, act, self.column, Some(input)),
        }
        say(shell, Noise::Pick);
    }

    /// Asks whether the new window mode works, and goes back if nobody answers.
    fn try_window(&mut self, panel: &mut Panel<'_>, shell: &mut Shell<'_>, hand: Hand) {
        let Some(left) = self.trial else {
            return;
        };
        panel.shade(0.6);
        let (w, h) = (260, 112);
        let [width, height] = panel.canvas().size();
        let (x, y) = ((width - w) / 2, (height - h) / 2);
        panel.frame(x, y, w, h);
        panel.text_mid(x + w / 2, y + 14, "Keep this window mode?", CREAM);
        panel.groove(x + 8, y + 30, w - 16);
        let seconds = left.ceil() as i32;
        let unit = if seconds == 1 { "second" } else { "seconds" };
        let text = format!("Goes back by itself in {seconds} {unit}.");
        panel.text_mid(x + w / 2, y + 42, &text, DIM);
        panel.countdown(x + 20, y + 58, w - 40, left / TRIAL);
        let (keep, back) = (
            [x + 11, y + h - 34, 116, 23],
            [x + 133, y + h - 34, 116, 23],
        );
        panel.button(keep[0], keep[1], keep[2], "Keep it", "E", true);
        panel.button(back[0], back[1], back[2], "Go back", "Esc", false);

        let left = left - shell.elapsed;
        // The press that changed the mode is still among this picture's.
        let new = left > TRIAL - shell.elapsed * 1.5;
        let pressed = |keys: &[KeyCode]| !new && keys.iter().any(|&key| shell.key(key));
        let clicked = hand.clicked && !new;
        if pressed(&[KeyCode::KeyE, KeyCode::Enter]) || clicked && hand.over(keep) {
            self.trial = None;
            say(shell, Noise::Pick);
        } else if pressed(&[KeyCode::Escape]) || clicked && hand.over(back) || left <= 0.0 {
            self.trial = None;
            shell.runner.fullscreen = !shell.runner.fullscreen;
            say(shell, Noise::Back);
        } else {
            self.trial = Some(left);
        }
    }
}

fn say(shell: &mut Shell<'_>, noise: Noise) {
    play(shell, noise as u32);
}

/// The sound of changing a setting: for a volume, one to judge it by.
fn say_set(shell: &mut Shell<'_>, set: Set) {
    match set {
        Set::Volume | Set::Effects => play(shell, SAMPLE),
        Set::Bright => {}
        _ => say(shell, Noise::Pick),
    }
}

fn play(shell: &mut Shell<'_>, sound: u32) {
    shell.sounds.push(SoundEvent {
        sound: SoundId(sound),
        pos: None,
        volume: 1.0,
        pitch: 1.0,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_sounds_are_the_last_in_the_bank() {
        assert_eq!(Noise::Back as usize + 1, crate::SOUNDS.len());
    }
}
