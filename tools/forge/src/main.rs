//! Builds the models of the game and writes them in `assets/models`.
//!
//! cargo run --release -p forge                    # writes the models
//! cargo run --release -p forge -- captures        # also draws them in this folder, to judge the silhouettes

mod angler;
mod field;
mod glb;
mod mesh;
mod preview;
mod rig;
mod thalgrun;

use bevy_math::Vec3;
use mesh::Model;
use std::{path::Path, process::ExitCode};

fn write(model: &Model) -> Result<(), String> {
    for skin in &model.skins {
        println!(
            "{:<16} {:>7} vertices {:>7} triangles",
            skin.name,
            skin.positions.len(),
            skin.triangles.len()
        );
    }
    let folder = Path::new("assets/models");
    let path = folder.join(format!("{}.glb", model.name));
    let bytes = glb::encode(model);
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&path, &bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    println!(
        "{}: {} bones, {} KiB",
        path.display(),
        model.rig.bones.len(),
        bytes.len() / 1024
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let preview = std::env::args().nth(1);
    let models = [
        (thalgrun::model(), Vec3::new(0.0, 70.0, 4.0), 180.0),
        (angler::model(), Vec3::new(0.0, 0.9, 0.0), 2.0),
    ];
    for (model, center, span) in &models {
        write(model)?;
        if let Some(folder) = &preview {
            let path = Path::new(folder).join(format!("{}.png", model.name));
            preview::save(model, *center, *span, &path)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
