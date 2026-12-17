//! Builds the models of the game and writes them in `assets/models`.
//!
//! cargo run --release -p forge                    # writes the model
//! cargo run --release -p forge -- preview.png     # also draws it, to judge the silhouette

mod field;
mod glb;
mod mesh;
mod preview;
mod rig;
mod thalgrun;

use std::{path::Path, process::ExitCode};

fn run() -> Result<(), String> {
    let model = thalgrun::model();
    for skin in &model.skins {
        println!(
            "{:<8} {:>7} vertices {:>7} triangles",
            skin.name,
            skin.positions.len(),
            skin.triangles.len()
        );
    }
    if let Some(path) = std::env::args().nth(1) {
        preview::save(&model, Path::new(&path))?;
    }
    let folder = Path::new("assets/models");
    let path = folder.join("thalgrun.glb");
    let bytes = glb::encode(&model);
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

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
