//! Plays `tour.input.ron` without a window and compares the state it ends in
//! with `golden/tour.ron`. `make golden` rewrites that file.

use overburden::game::{Act, Mine};
use oxel_core::{InputScript, SimRunner};

fn play() -> String {
    let script = InputScript::<Act>::parse(include_str!("tour.input.ron")).unwrap();
    let mut runner = SimRunner::<Mine>::new(script.seed).unwrap();
    for frame in script.compile().unwrap() {
        runner.step(&frame).unwrap();
    }
    runner.dump().unwrap()
}

#[test]
fn the_tour_always_ends_in_the_same_state() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/tour.ron");
    let end = play();
    assert!(end == play(), "two runs in a row end differently");
    if std::env::var_os("OVERBURDEN_BLESS").is_some() {
        std::fs::write(path, &end).unwrap();
    }
    let golden = std::fs::read_to_string(path).unwrap();
    assert!(
        end == golden,
        "the tour ends differently from golden/tour.ron; if that is meant, run `make golden`"
    );
}
