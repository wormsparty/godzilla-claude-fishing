//! Reproducible captures: no window, one simulation tick per frame, shaders compiled up front.

use std::path::{Path, PathBuf};

use bevy::{
    app::ScheduleRunnerPlugin,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    time::TimeUpdateStrategy,
};

use crate::{
    GameState,
    options::Options,
    simulation::{Playback, View},
};

/// Image the camera draws to instead of a window.
#[derive(Resource)]
pub struct ShotTarget(pub Handle<Image>);

#[derive(Resource, Default)]
struct Progress {
    requested: u64,
    saved: u64,
}

pub struct ShotPlugin;

impl Plugin for ShotPlugin {
    fn build(&self, app: &mut App) {
        let size = app.world().resource::<Options>().size;
        let image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(ShotTarget(image))
            .init_resource::<Progress>()
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
            .add_plugins(ScheduleRunnerPlugin::default())
            .add_systems(PostUpdate, request.run_if(in_state(GameState::Playing)));
    }
}

fn request(
    mut commands: Commands,
    options: Res<Options>,
    playback: Option<Res<Playback>>,
    view: Res<View>,
    target: Res<ShotTarget>,
    mut progress: ResMut<Progress>,
) {
    let Some(path) = &options.shot else { return };
    let first = options
        .shot_tick
        .or(playback.map(|playback| playback.0.ticks))
        .unwrap_or(60);
    let index = progress.requested;
    if index >= options.shot_count || view.current.tick < first + index * options.shot_every {
        return;
    }
    progress.requested += 1;
    let path = if options.shot_count > 1 {
        numbered(path, index)
    } else {
        path.clone()
    };
    commands.spawn(Screenshot::image(target.0.clone())).observe(
        move |captured: On<ScreenshotCaptured>,
              options: Res<Options>,
              mut progress: ResMut<Progress>,
              mut exit: MessageWriter<AppExit>| {
            if let Err(error) = save(&captured.image, &path) {
                error!("{}: {error}", path.display());
                exit.write(AppExit::error());
                return;
            }
            progress.saved += 1;
            if progress.saved == options.shot_count {
                exit.write(AppExit::Success);
            }
        },
    );
}

fn save(image: &Image, path: &Path) -> Result<(), String> {
    let image = image
        .clone()
        .try_into_dynamic()
        .map_err(|error| error.to_string())?;
    image
        .to_rgb8()
        .save(path)
        .map_err(|error| error.to_string())
}

fn numbered(path: &Path, index: u64) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{stem}_{index:04}.png"))
}
