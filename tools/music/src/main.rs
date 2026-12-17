//! Composes every sound of the game and writes them in `assets/audio`.
//!
//! cargo run --release -p music                 # everything
//! cargo run --release -p music -- calm sea     # only files whose name contains these words

mod calm;
mod creature;
mod danger;
mod effects;
mod havoc;
mod radio;
mod riposte;
mod sound;
mod theme;

use std::{path::Path, process::ExitCode};

use sound::Stereo;

/// A file name, its Vorbis quality, and how to make it.
type Piece = (&'static str, f32, fn() -> Stereo);

const PIECES: [Piece; 66] = [
    ("calm_guitar", 3.0, calm::guitar),
    ("calm_piano", 3.0, calm::piano),
    ("calm_warmth", 2.0, calm::warmth),
    ("radio_waltz", 0.0, radio::waltz),
    ("radio_evening", 0.0, radio::evening),
    ("radio_coast", 0.0, radio::coast),
    ("radio_tuning", 0.0, radio::tuning),
    ("radio_omen", 0.0, radio::omen),
    ("danger_bass", 3.0, danger::bass),
    ("danger_drums", 3.0, danger::drums),
    ("danger_pulse", 2.0, danger::pulse),
    ("danger_horns", 3.0, danger::horns),
    ("danger_choir", 2.0, danger::choir),
    ("danger_drop", 3.0, danger::drop),
    ("sea", 1.0, effects::sea),
    ("wind", 1.0, effects::wind),
    ("glow", 0.0, effects::glow),
    ("gull_1", 1.0, || effects::gull(1)),
    ("gull_2", 1.0, || effects::gull(2)),
    ("gull_3", 1.0, || effects::gull(3)),
    ("motor", 1.0, effects::motor),
    ("cast", 2.0, effects::cast),
    ("plop", 2.0, effects::plop),
    ("nibble", 2.0, effects::nibble),
    ("bite", 3.0, effects::bite),
    ("splash", 2.0, effects::splash),
    ("reel", 2.0, effects::reel),
    ("drag", 2.0, effects::drag),
    ("creak", 2.0, effects::creak),
    ("snap", 2.0, effects::snap),
    ("caught", 3.0, effects::caught),
    ("coffee", 2.0, effects::coffee),
    ("page", 2.0, effects::page),
    ("giant_step_1", 2.0, || creature::step(3)),
    ("giant_step_2", 2.0, || creature::step(8)),
    ("giant_cry", 4.0, creature::cry),
    ("giant_breath", 1.0, creature::breath),
    ("giant_call", 1.0, creature::call),
    ("giant_rise", 3.0, creature::rise),
    ("lance", 3.0, creature::lance),
    ("wall_crack", 2.0, havoc::crack),
    ("collapse", 3.0, havoc::collapse),
    ("rubble", 1.0, havoc::rubble),
    ("giant_strike", 3.0, havoc::strike_down),
    ("lance_charge", 2.0, havoc::charge),
    ("scorch", 2.0, havoc::scorch),
    ("rock_impact", 2.0, havoc::impact),
    ("rock_splash", 2.0, havoc::great_splash),
    ("glass", 2.0, havoc::glass),
    ("down", 2.0, havoc::down),
    ("harpoon", 2.0, riposte::harpoon),
    ("harpoon_bite", 2.0, riposte::bite),
    ("winch", 2.0, riposte::winch),
    ("cable_pull", 2.0, riposte::pull),
    ("cable_snap", 2.0, riposte::snap),
    ("cable_lock", 2.0, riposte::lock),
    ("tank_blast", 3.0, riposte::tank),
    ("great_blast", 4.0, riposte::great_blast),
    ("flock", 1.0, effects::flock),
    ("step_wood_1", 1.0, || effects::step(true, 1)),
    ("step_wood_2", 1.0, || effects::step(true, 2)),
    ("step_wood_3", 1.0, || effects::step(true, 3)),
    ("step_wood_4", 1.0, || effects::step(true, 4)),
    ("step_ground_1", 1.0, || effects::step(false, 5)),
    ("step_ground_2", 1.0, || effects::step(false, 6)),
    ("step_ground_3", 1.0, || effects::step(false, 7)),
];

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let folder = Path::new("assets/audio");
    if let Err(error) = std::fs::create_dir_all(folder) {
        eprintln!("{}: {error}", folder.display());
        return ExitCode::FAILURE;
    }
    for (name, quality, make) in PIECES {
        if !words.is_empty() && !words.iter().any(|word| name.contains(word.as_str())) {
            continue;
        }
        if let Err(error) = make().save(&folder.join(format!("{name}.ogg")), quality) {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
