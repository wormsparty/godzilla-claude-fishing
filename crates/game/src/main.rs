#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod angler;
mod audio;
mod birds;
mod blast;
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
mod ruin;
mod scene;
mod shapes;
mod shot;
mod simulation;
mod tackle;
mod touch;
mod ui;
mod water;
mod winch;

use bevy::{
    gltf::GltfPlugin,
    prelude::*,
    render::RenderPlugin,
    window::{ExitCondition, PresentMode},
    winit::WinitPlugin,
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
        resolution: if options.pace {
            (options.size.x, options.size.y).into()
        } else {
            default()
        },
        present_mode: if options.pace {
            PresentMode::AutoNoVsync
        } else {
            default()
        },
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
            (input::InputPlugin, touch::TouchPlugin),
            simulation::SimulationPlugin,
            mood::MoodPlugin,
            scene::ScenePlugin,
            camera::CameraPlugin,
            creature::CreaturePlugin,
            ruin::RuinPlugin,
            (winch::WinchPlugin, blast::BlastPlugin),
            board::BoardPlugin,
            ui::UiPlugin,
        ));
    if let Some(replay) = playback {
        app.insert_resource(simulation::Playback(replay));
    }
    if app.world().resource::<Options>().pace {
        app.add_systems(Last, log_pace);
    }
    if capture {
        app.add_plugins(shot::ShotPlugin);
    } else {
        app.add_plugins(audio::SoundPlugin);
    }
    app.run()
}

/// Time between images: what a worst moment costs is in the slowest ones.
fn log_pace(
    time: Res<Time<Real>>,
    view: Option<Res<simulation::View>>,
    mut images: Local<Vec<f32>>,
) {
    images.push(time.delta_secs() * 1000.0);
    let total: f32 = images.iter().sum();
    if total < 5000.0 {
        return;
    }
    images.sort_by(f32::total_cmp);
    let at = |share: f32| images[(share * (images.len() - 1) as f32) as usize];
    info!(
        "tick {}: {:.1} ms on average, 99 % under {:.1} ms, worst {:.1} ms",
        view.map_or(0, |view| view.current.tick),
        total / images.len() as f32,
        at(0.99),
        at(1.0)
    );
    images.clear();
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
