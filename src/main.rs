//! The game's window, controls and sounds.

mod alerts;
mod chart;
mod doors;
mod elevator;
mod feeders;
mod furnace;
mod graph;
mod hud;
mod lines;
mod menu;
mod necks;
mod options;
mod overview;
mod panel;
mod picker;
mod pod;
mod scene;
mod sides;
mod smoke;
mod spout;
mod steps;
mod stock;
mod tree;
mod widgets;
mod winch;
mod windows;
mod works;

use std::process::ExitCode;

use overburden::game::Act;
use overburden::world;
use oxel_2d::{Client, Input, KeyCode, MouseButton};
use oxel_audio::{AudioError, SoundBank, synth::Synth};

const BINDINGS: &[(Input, Act)] = &[
    (Input::Key(KeyCode::KeyA), Act::Left),
    (Input::Key(KeyCode::ArrowLeft), Act::Left),
    (Input::Key(KeyCode::KeyD), Act::Right),
    (Input::Key(KeyCode::ArrowRight), Act::Right),
    (Input::Key(KeyCode::KeyW), Act::Up),
    (Input::Key(KeyCode::ArrowUp), Act::Up),
    (Input::Key(KeyCode::KeyS), Act::Down),
    (Input::Key(KeyCode::ArrowDown), Act::Down),
    (Input::Key(KeyCode::Space), Act::Jump),
    (Input::Mouse(MouseButton::Left), Act::Dig),
    (Input::Mouse(MouseButton::Right), Act::Torch),
    (Input::Key(KeyCode::KeyF), Act::Torch),
    (Input::Key(KeyCode::Digit1), Act::Pick),
    (Input::Key(KeyCode::Digit2), Act::Drill),
    (Input::Key(KeyCode::Digit3), Act::Third),
    (Input::Key(KeyCode::Digit4), Act::Fourth),
    (Input::Key(KeyCode::Digit5), Act::Fifth),
    (Input::Key(KeyCode::Digit6), Act::Sixth),
    (Input::Key(KeyCode::Digit7), Act::Seventh),
    (Input::Key(KeyCode::Digit8), Act::Eighth),
    (Input::Key(KeyCode::Digit9), Act::Ninth),
    (Input::Key(KeyCode::Digit0), Act::Tenth),
    (Input::Key(KeyCode::KeyX), Act::Dump),
    (Input::Key(KeyCode::KeyE), Act::Use),
    (Input::Key(KeyCode::KeyR), Act::Other),
    (Input::Key(KeyCode::Tab), Act::Page),
    (Input::Key(KeyCode::ControlLeft), Act::Precise),
    (Input::Key(KeyCode::ControlRight), Act::Precise),
    (Input::Key(KeyCode::ShiftLeft), Act::Whole),
    (Input::Key(KeyCode::ShiftRight), Act::Whole),
    (Input::Key(KeyCode::ShiftLeft), Act::Sprint),
    (Input::Key(KeyCode::ShiftRight), Act::Sprint),
    (Input::Key(KeyCode::KeyC), Act::Copy),
    (Input::Key(KeyCode::KeyV), Act::Paste),
    (Input::Key(KeyCode::KeyM), Act::Overview),
    (Input::Key(KeyCode::KeyH), Act::Hide),
    (Input::Wheel(false), Act::Next),
    (Input::Wheel(true), Act::Back),
];

/// Sounds as recipes: those of [`overburden::game::Noise`], the loops that
/// follow them there, and the menu's.
const SOUNDS: [&str; 33] = [
    // Hit
    "Synth(seconds: 0.07, gain: 0.35, layers: [
        Layer(source: Noise(seed: 3), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.06), lowpass: Some(1500.0)),
        Layer(source: Sine(hz: 190.0, end_hz: Some(90.0)), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.05), gain: 0.6),
    ])",
    // Break
    "Synth(seconds: 0.2, gain: 0.6, layers: [
        Layer(source: Noise(seed: 9), envelope: Envelope(attack: 0.002, hold: 0.02, release: 0.17), lowpass: Some(900.0)),
        Layer(source: Sine(hz: 130.0, end_hz: Some(45.0)), envelope: Envelope(attack: 0.002, hold: 0.0, release: 0.15), gain: 0.9),
    ])",
    // TooHard
    "Synth(seconds: 0.12, gain: 0.3, layers: [
        Layer(source: Sine(hz: 1900.0, end_hz: Some(1500.0)), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.11)),
        Layer(source: Sine(hz: 2740.0), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.07), gain: 0.5),
    ])",
    // Collect
    "Synth(seconds: 0.11, gain: 0.22, layers: [
        Layer(source: Sine(hz: 660.0, end_hz: Some(1180.0)), envelope: Envelope(attack: 0.004, hold: 0.02, release: 0.08)),
    ])",
    // Jump
    "Synth(seconds: 0.13, gain: 0.2, layers: [
        Layer(source: Sine(hz: 210.0, end_hz: Some(430.0)), envelope: Envelope(attack: 0.004, hold: 0.02, release: 0.1)),
    ])",
    // Place
    "Synth(seconds: 0.08, gain: 0.35, layers: [
        Layer(source: Sine(hz: 320.0, end_hz: Some(220.0)), envelope: Envelope(attack: 0.001, hold: 0.01, release: 0.06)),
        Layer(source: Noise(seed: 5), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.03), gain: 0.4, lowpass: Some(2600.0)),
    ])",
    // Dump
    "Synth(seconds: 0.42, gain: 0.5, layers: [
        Layer(source: Noise(seed: 12), envelope: Envelope(attack: 0.03, hold: 0.1, release: 0.28), lowpass: Some(700.0)),
        Layer(source: Noise(seed: 4), envelope: Envelope(attack: 0.01, hold: 0.04, release: 0.3), gain: 0.35, lowpass: Some(2200.0)),
        Layer(source: Sine(hz: 110.0, end_hz: Some(50.0)), envelope: Envelope(attack: 0.01, hold: 0.02, release: 0.2), gain: 0.7),
    ])",
    // Empty
    "Synth(seconds: 0.5, gain: 0.4, layers: [
        Layer(source: Sine(hz: 330.0, end_hz: Some(70.0)), envelope: Envelope(attack: 0.004, hold: 0.08, release: 0.4)),
        Layer(source: Noise(seed: 21), envelope: Envelope(attack: 0.002, hold: 0.02, release: 0.2), gain: 0.4, lowpass: Some(1200.0)),
    ])",
    // Open
    "Synth(seconds: 0.16, gain: 0.3, layers: [
        Layer(source: Sine(hz: 300.0, end_hz: Some(520.0)), envelope: Envelope(attack: 0.004, hold: 0.03, release: 0.12)),
        Layer(source: Noise(seed: 51), envelope: Envelope(attack: 0.002, hold: 0.01, release: 0.1), gain: 0.4, lowpass: Some(1800.0)),
    ])",
    // Close
    "Synth(seconds: 0.14, gain: 0.28, layers: [
        Layer(source: Sine(hz: 500.0, end_hz: Some(260.0)), envelope: Envelope(attack: 0.003, hold: 0.02, release: 0.11)),
        Layer(source: Noise(seed: 52), envelope: Envelope(attack: 0.002, hold: 0.01, release: 0.08), gain: 0.4, lowpass: Some(1500.0)),
    ])",
    // Move
    "Synth(seconds: 0.12, gain: 0.32, layers: [
        Layer(source: Noise(seed: 53), envelope: Envelope(attack: 0.002, hold: 0.02, release: 0.09), lowpass: Some(2400.0)),
        Layer(source: Sine(hz: 240.0, end_hz: Some(300.0)), envelope: Envelope(attack: 0.002, hold: 0.02, release: 0.08), gain: 0.6),
    ])",
    // Build
    "Synth(seconds: 0.4, gain: 0.45, layers: [
        Layer(source: Sine(hz: 150.0, end_hz: Some(70.0)), envelope: Envelope(attack: 0.001, hold: 0.03, release: 0.2)),
        Layer(source: Sine(hz: 980.0, end_hz: Some(940.0)), envelope: Envelope(attack: 0.001, hold: 0.02, release: 0.3), gain: 0.35),
        Layer(source: Noise(seed: 54), envelope: Envelope(attack: 0.001, hold: 0.02, release: 0.12), gain: 0.7, lowpass: Some(2600.0)),
    ])",
    // Launch
    "Synth(seconds: 2.2, gain: 0.5, layers: [
        Layer(source: Noise(seed: 55), envelope: Envelope(attack: 0.12, hold: 0.5, release: 1.5), lowpass: Some(800.0)),
        Layer(source: Noise(seed: 56), envelope: Envelope(attack: 0.05, hold: 0.3, release: 1.2), gain: 0.3, lowpass: Some(3400.0)),
        Layer(source: Sine(hz: 70.0, end_hz: Some(180.0)), envelope: Envelope(attack: 0.1, hold: 0.6, release: 1.4), gain: 0.5),
    ])",
    // Paid
    "Synth(seconds: 0.5, gain: 0.3, layers: [
        Layer(source: Sine(hz: 1318.0), envelope: Envelope(attack: 0.002, hold: 0.03, release: 0.16)),
        Layer(source: Sine(hz: 1975.0), envelope: Envelope(attack: 0.09, hold: 0.03, release: 0.36), gain: 0.9),
    ])",
    // Land
    "Synth(seconds: 1.3, gain: 0.85, layers: [
        Layer(source: Noise(seed: 57), envelope: Envelope(attack: 0.002, hold: 0.08, release: 1.1), lowpass: Some(420.0)),
        Layer(source: Sine(hz: 74.0, end_hz: Some(28.0)), envelope: Envelope(attack: 0.002, hold: 0.1, release: 0.8), gain: 1.0),
        Layer(source: Noise(seed: 58), envelope: Envelope(attack: 0.001, hold: 0.02, release: 0.3), gain: 0.5, lowpass: Some(2600.0)),
    ])",
    // Made
    "Synth(seconds: 0.35, gain: 0.26, layers: [
        Layer(source: Sine(hz: 880.0, end_hz: Some(860.0)), envelope: Envelope(attack: 0.001, hold: 0.01, release: 0.32)),
        Layer(source: Sine(hz: 2230.0), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.18), gain: 0.4),
    ])",
    // Refuse
    "Synth(seconds: 0.2, gain: 0.3, layers: [
        Layer(source: Sine(hz: 170.0, end_hz: Some(140.0)), envelope: Envelope(attack: 0.004, hold: 0.08, release: 0.1)),
        Layer(source: Sine(hz: 255.0, end_hz: Some(210.0)), envelope: Envelope(attack: 0.004, hold: 0.08, release: 0.1), gain: 0.5),
    ])",
    // Stop
    "Synth(seconds: 0.34, gain: 0.42, layers: [
        Layer(source: Sine(hz: 120.0, end_hz: Some(62.0)), envelope: Envelope(attack: 0.001, hold: 0.02, release: 0.2)),
        Layer(source: Sine(hz: 610.0, end_hz: Some(590.0)), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.3), gain: 0.22),
        Layer(source: Noise(seed: 71), envelope: Envelope(attack: 0.001, hold: 0.01, release: 0.08), gain: 0.6, lowpass: Some(1500.0)),
    ])",
    // Extend
    "Synth(seconds: 0.9, gain: 0.42, layers: [
        Layer(source: Noise(seed: 72), envelope: Envelope(attack: 0.02, hold: 0.4, release: 0.3), gain: 0.5, lowpass: Some(1900.0)),
        Layer(source: Sine(hz: 190.0, end_hz: Some(420.0)), envelope: Envelope(attack: 0.02, hold: 0.4, release: 0.3), gain: 0.5),
        Layer(source: Sine(hz: 1174.0), envelope: Envelope(attack: 0.5, hold: 0.02, release: 0.36), gain: 0.4),
    ])",
    // Study
    "Synth(seconds: 1.3, gain: 0.34, layers: [
        Layer(source: Sine(hz: 523.0), envelope: Envelope(attack: 0.004, hold: 0.05, release: 0.5)),
        Layer(source: Sine(hz: 784.0), envelope: Envelope(attack: 0.12, hold: 0.05, release: 0.6), gain: 0.8),
        Layer(source: Sine(hz: 1046.0), envelope: Envelope(attack: 0.26, hold: 0.08, release: 0.9), gain: 0.7),
        Layer(source: Sine(hz: 2093.0), envelope: Envelope(attack: 0.3, hold: 0.02, release: 0.5), gain: 0.14),
    ])",
    // Blast
    "Synth(seconds: 1.8, gain: 0.95, layers: [
        Layer(source: Noise(seed: 81), envelope: Envelope(attack: 0.001, hold: 0.09, release: 1.5), lowpass: Some(520.0)),
        Layer(source: Sine(hz: 96.0, end_hz: Some(24.0)), envelope: Envelope(attack: 0.001, hold: 0.12, release: 1.0), gain: 1.0),
        Layer(source: Noise(seed: 82), envelope: Envelope(attack: 0.001, hold: 0.03, release: 0.32), gain: 0.55, lowpass: Some(3600.0)),
    ])",
    // Alarm
    "Synth(seconds: 0.62, gain: 0.26, layers: [
        Layer(source: Sine(hz: 988.0), envelope: Envelope(attack: 0.003, hold: 0.05, release: 0.2)),
        Layer(source: Sine(hz: 740.0), envelope: Envelope(attack: 0.16, hold: 0.05, release: 0.36), gain: 0.9),
        Layer(source: Sine(hz: 1976.0), envelope: Envelope(attack: 0.003, hold: 0.01, release: 0.1), gain: 0.2),
    ])",
    // The jets, for as long as they burn
    "Synth(seconds: 1.6, loop_fade: 0.3, gain: 0.42, layers: [
        Layer(source: Noise(seed: 31), envelope: Envelope(attack: 0.0, hold: 1.6, release: 0.0), lowpass: Some(620.0)),
        Layer(source: Noise(seed: 32), envelope: Envelope(attack: 0.0, hold: 1.6, release: 0.0), gain: 0.18, lowpass: Some(3200.0)),
        Layer(source: Sine(hz: 62.0), envelope: Envelope(attack: 0.0, hold: 1.6, release: 0.0), gain: 0.35),
    ])",
    // The treads on a wall
    "Synth(seconds: 1.0, loop_fade: 0.1, gain: 0.13, layers: [
        Layer(source: Sine(hz: 96.0), envelope: Envelope(attack: 0.0, hold: 1.0, release: 0.0)),
        Layer(source: Sine(hz: 193.0), envelope: Envelope(attack: 0.0, hold: 1.0, release: 0.0), gain: 0.4),
        Layer(source: Noise(seed: 41), envelope: Envelope(attack: 0.0, hold: 1.0, release: 0.0), gain: 0.5, lowpass: Some(500.0)),
    ])",
    // A furnace at work
    "Synth(seconds: 2.0, loop_fade: 0.4, gain: 0.2, layers: [
        Layer(source: Noise(seed: 61), envelope: Envelope(attack: 0.0, hold: 2.0, release: 0.0), lowpass: Some(340.0)),
        Layer(source: Noise(seed: 62), envelope: Envelope(attack: 0.0, hold: 2.0, release: 0.0), gain: 0.12, lowpass: Some(2400.0)),
    ])",
    // The pod charging the battery
    "Synth(seconds: 1.0, loop_fade: 0.2, gain: 0.12, layers: [
        Layer(source: Sine(hz: 220.0), envelope: Envelope(attack: 0.0, hold: 1.0, release: 0.0)),
        Layer(source: Sine(hz: 441.0), envelope: Envelope(attack: 0.0, hold: 1.0, release: 0.0), gain: 0.5),
        Layer(source: Sine(hz: 663.0), envelope: Envelope(attack: 0.0, hold: 1.0, release: 0.0), gain: 0.2),
    ])",
    // The pod falling from the sky
    "Synth(seconds: 1.6, loop_fade: 0.3, gain: 0.7, layers: [
        Layer(source: Noise(seed: 63), envelope: Envelope(attack: 0.0, hold: 1.6, release: 0.0), lowpass: Some(900.0)),
        Layer(source: Noise(seed: 64), envelope: Envelope(attack: 0.0, hold: 1.6, release: 0.0), gain: 0.3, lowpass: Some(4200.0)),
        Layer(source: Sine(hz: 54.0), envelope: Envelope(attack: 0.0, hold: 1.6, release: 0.0), gain: 0.5),
    ])",
    // A winch at work
    "Synth(seconds: 1.2, loop_fade: 0.2, gain: 0.2, layers: [
        Layer(source: Sine(hz: 84.0), envelope: Envelope(attack: 0.0, hold: 1.2, release: 0.0)),
        Layer(source: Sine(hz: 169.0), envelope: Envelope(attack: 0.0, hold: 1.2, release: 0.0), gain: 0.45),
        Layer(source: Noise(seed: 73), envelope: Envelope(attack: 0.0, hold: 1.2, release: 0.0), gain: 0.45, lowpass: Some(760.0)),
    ])",
    // An auto drill at work
    "Synth(seconds: 0.8, loop_fade: 0.12, gain: 0.2, layers: [
        Layer(source: Sine(hz: 112.0), envelope: Envelope(attack: 0.0, hold: 0.8, release: 0.0)),
        Layer(source: Sine(hz: 227.0), envelope: Envelope(attack: 0.0, hold: 0.8, release: 0.0), gain: 0.4),
        Layer(source: Noise(seed: 83), envelope: Envelope(attack: 0.0, hold: 0.8, release: 0.0), gain: 0.7, lowpass: Some(1400.0)),
    ])",
    // A burning fuse
    "Synth(seconds: 0.7, loop_fade: 0.1, gain: 0.2, layers: [
        Layer(source: Noise(seed: 84), envelope: Envelope(attack: 0.0, hold: 0.7, release: 0.0), lowpass: Some(5200.0)),
        Layer(source: Noise(seed: 85), envelope: Envelope(attack: 0.0, hold: 0.7, release: 0.0), gain: 0.5, lowpass: Some(1100.0)),
    ])",
    // The menu: move, pick, go back
    "Synth(seconds: 0.03, gain: 0.12, layers: [
        Layer(source: Sine(hz: 720.0, end_hz: Some(560.0)), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.028)),
    ])",
    "Synth(seconds: 0.09, gain: 0.24, layers: [
        Layer(source: Sine(hz: 440.0, end_hz: Some(760.0)), envelope: Envelope(attack: 0.002, hold: 0.015, release: 0.07)),
        Layer(source: Noise(seed: 8), envelope: Envelope(attack: 0.001, hold: 0.0, release: 0.02), gain: 0.35, lowpass: Some(3000.0)),
    ])",
    "Synth(seconds: 0.09, gain: 0.22, layers: [
        Layer(source: Sine(hz: 560.0, end_hz: Some(320.0)), envelope: Envelope(attack: 0.002, hold: 0.015, release: 0.07)),
    ])",
];

fn sounds() -> Result<SoundBank, AudioError> {
    let mut bank = SoundBank::default();
    for recipe in SOUNDS {
        bank.add(Synth::from_ron(recipe)?.render()?);
    }
    Ok(bank)
}

fn main() -> ExitCode {
    let tiles = match world::tiles() {
        Ok(tiles) => tiles,
        Err(e) => {
            eprintln!("overburden: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let client = Client::new(
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        include_str!("../assets/sheet.ron"),
        tiles,
    )
    .about(env!("CARGO_PKG_DESCRIPTION"))
    .font(include_str!("../assets/font.ron"))
    .bindings(BINDINGS)
    .sounds(sounds);
    oxel_2d::run::<scene::MineScene>(&client)
}
