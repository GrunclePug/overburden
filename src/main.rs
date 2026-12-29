//! The game's window, controls and sounds.

mod chart;
mod hud;
mod menu;
mod options;
mod panel;
mod scene;
mod widgets;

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
    (Input::Key(KeyCode::Digit3), Act::Laser),
    (Input::Key(KeyCode::Digit4), Act::Torches),
    (Input::Key(KeyCode::KeyX), Act::Dump),
    (Input::Wheel(false), Act::Next),
    (Input::Wheel(true), Act::Back),
];

/// Sounds as recipes: those of [`overburden::game::Noise`], the two loops that
/// follow them there, and the menu's.
const SOUNDS: [&str; 13] = [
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
