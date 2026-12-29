//! Plays `tour.input.ron` offscreen with the real binary on lavapipe, and
//! compares a picture with `golden/tour.png`. `make golden` rewrites it.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::process::Command;

/// A tick at which the goods of the first trip leave.
const TICK: &str = "3720";

/// How far a channel may be off, for other versions of Mesa.
const NEAR: u8 = 8;

struct Picture {
    size: (u32, u32),
    rgba: Vec<u8>,
}

fn read(path: &Path) -> Picture {
    let decoder = png::Decoder::new(BufReader::new(File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    Picture {
        size: (info.width, info.height),
        rgba,
    }
}

#[test]
fn the_tour_looks_and_ends_as_expected() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("render");
    let run = Command::new(env!("CARGO_BIN_EXE_overburden"))
        .arg("headless")
        .arg("--script")
        .arg(tests.join("tour.input.ron"))
        .arg("--out")
        .arg(&out)
        .args([
            "--shots",
            TICK,
            "--size",
            "640x360",
            "--adapter",
            "software",
        ])
        // Names the adapter and its Mesa version.
        .env("RUST_LOG", "warn,oxel_2d=info")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&run.stderr);
    println!("{log}");
    assert!(run.status.success());
    assert!(log.contains("llvmpipe"), "not drawn by lavapipe");

    // Drawing leaves the rules alone: the state is the one from `tour.rs`.
    let state = |path: &Path| std::fs::read_to_string(path).unwrap();
    assert!(state(&out.join("dump.ron")) == state(&tests.join("golden/tour.ron")));

    let shot = out.join(format!("shot-{TICK:0>6}.png"));
    let golden = tests.join("golden/tour.png");
    if std::env::var_os("OVERBURDEN_BLESS").is_some() {
        std::fs::copy(&shot, &golden).unwrap();
    }
    let (new, old) = (read(&shot), read(&golden));
    assert_eq!(new.size, old.size);
    let pixels = new.rgba.chunks(4).zip(old.rgba.chunks(4));
    let off = pixels
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > NEAR))
        .count();
    // A few pixels may fall on the other side of an edge.
    assert!(
        off <= new.rgba.len() / 4 / 1000,
        "{off} pixels differ from golden/tour.png in {}; if that is meant, run `make golden`",
        shot.display()
    );
}
