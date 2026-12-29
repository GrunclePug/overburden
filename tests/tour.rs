//! Plays `tour.input.ron` without a window and compares the state it ends in
//! with `golden/tour.ron`. `make golden` rewrites that file.

use overburden::game::{Act, Mine};
use overburden::map::Seen;
use oxel_core::{InputScript, SimRunner};

/// Plays the tour, saving and loading the game before each of `breaks`. Returns
/// how it ends and what the robot has seen, which isn't part of the dump.
fn play(breaks: &[usize]) -> (String, Seen) {
    let script = InputScript::<Act>::parse(include_str!("tour.input.ron")).unwrap();
    let mut runner = SimRunner::<Mine>::new(script.seed).unwrap();
    for (tick, frame) in script.compile().unwrap().iter().enumerate() {
        if breaks.contains(&tick) {
            runner = SimRunner::load(&runner.save().unwrap()).unwrap();
        }
        runner.step(frame).unwrap();
    }
    (runner.dump().unwrap(), runner.game.seen.clone())
}

#[test]
fn the_tour_always_ends_in_the_same_state() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/tour.ron");
    let (end, seen) = play(&[]);
    assert!(
        (end.clone(), seen) == play(&[]),
        "two runs in a row end differently"
    );
    if std::env::var_os("OVERBURDEN_BLESS").is_some() {
        std::fs::write(path, &end).unwrap();
    }
    let golden = std::fs::read_to_string(path).unwrap();
    assert!(
        end == golden,
        "the tour ends differently from golden/tour.ron; if that is meant, run `make golden`"
    );
}

#[test]
fn a_loaded_game_goes_on_as_if_it_had_not_stopped() {
    // In the falling pod, with its window open, with tiles half dug, on the wall
    // and with goods on their way.
    assert!(play(&[50, 370, 700, 1555, 3300, 3560]) == play(&[]));
}
