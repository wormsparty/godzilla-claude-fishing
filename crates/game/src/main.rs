#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod angler;
mod audio;
mod birds;
mod board;
mod boat;
mod camera;
mod config;
mod creature;
mod figure;
mod fish;
mod furniture;
mod ground;
mod input;
mod mood;
mod options;
mod rigged;
mod scene;
mod shapes;
mod shot;
mod simulation;
mod tackle;
mod ui;
mod water;

use bevy::{
    gltf::GltfPlugin, prelude::*, render::RenderPlugin, window::ExitCondition, winit::WinitPlugin,
};
use options::Options;

#[derive(States, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum GameState {
    #[default]
    Loading,
    Playing,
}

fn main() -> AppExit {
    let options = match read_options() {
        Ok(options) => options,
        Err(message) => {
            report(&format!("{message}\n\n{}", options::USAGE));
            return AppExit::error();
        }
    };
    let playback = match options.replay.as_deref().map(read_replay).transpose() {
        Ok(playback) => playback,
        Err(message) => {
            report(&message);
            return AppExit::error();
        }
    };

    let capture = options.shot.is_some();
    let window = (!capture).then(|| Window {
        title: "Ligne de fond".into(),
        canvas: Some("#game".into()),
        fit_canvas_to_parent: true,
        ..default()
    });
    let mut plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: window,
            exit_condition: if capture {
                ExitCondition::DontExit
            } else {
                ExitCondition::OnPrimaryClosed
            },
            ..default()
        })
        .set(AssetPlugin {
            // No `.meta` files in this project: avoids a failed web request per asset.
            meta_check: bevy::asset::AssetMetaCheck::Never,
            ..default()
        })
        .set(GltfPlugin::default().add_custom_vertex_attribute("FLOW", render_ink::ATTRIBUTE_FLOW))
        .set(RenderPlugin {
            synchronous_pipeline_compilation: capture,
            ..default()
        });
    if capture {
        plugins = plugins.disable::<WinitPlugin>();
    }

    let mut app = App::new();
    app.add_plugins(plugins)
        .add_systems(Startup, rigged::Models::load)
        .insert_resource(options)
        .init_state::<GameState>()
        .add_plugins((
            render_ink::InkPlugin,
            config::ConfigPlugin,
            input::InputPlugin,
            simulation::SimulationPlugin,
            mood::MoodPlugin,
            scene::ScenePlugin,
            camera::CameraPlugin,
            creature::CreaturePlugin,
            board::BoardPlugin,
            ui::UiPlugin,
        ));
    if let Some(replay) = playback {
        app.insert_resource(simulation::Playback(replay));
    }
    if capture {
        app.add_plugins(shot::ShotPlugin);
    } else {
        app.add_plugins(audio::SoundPlugin);
    }
    app.run()
}

fn read_replay(path: &std::path::Path) -> Result<sim::Replay, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    ron::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_options() -> Result<Options, String> {
    Options::parse(std::env::args().skip(1))
}

#[cfg(target_arch = "wasm32")]
fn read_options() -> Result<Options, String> {
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    let options = Options::parse_query(&query)?;
    if options.shot.is_some() || options.replay.is_some() || options.record.is_some() {
        return Err("captures and replays need the native version".into());
    }
    Ok(options)
}

/// Before the app exists, so before any log.
#[cfg(not(target_arch = "wasm32"))]
fn report(message: &str) {
    eprintln!("{message}");
}

#[cfg(target_arch = "wasm32")]
fn report(message: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.alert_with_message(message);
    }
}
