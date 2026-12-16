//! Tunable values in `assets/config/*.ron`, reloaded when the files change (native only).

use std::{collections::BTreeMap, marker::PhantomData, str::FromStr};

use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    prelude::*,
};
use render_ink::{InkStyle, Palette};
use serde::{Deserialize, de::DeserializeOwned};
use sim::SimConfig;

use crate::GameState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteName {
    Calm,
    Omens,
    Danger,
}

impl FromStr for PaletteName {
    type Err = ();

    fn from_str(name: &str) -> Result<Self, ()> {
        match name {
            "calm" => Ok(Self::Calm),
            "omens" => Ok(Self::Omens),
            "danger" => Ok(Self::Danger),
            _ => Err(()),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct InkConfig {
    pub style: InkStyle,
    pub wave_seconds: f32,
    pub calm: Palette,
    pub omens: Palette,
    pub danger: Palette,
}

impl InkConfig {
    pub fn palette(&self, name: PaletteName) -> &Palette {
        match name {
            PaletteName::Calm => &self.calm,
            PaletteName::Omens => &self.omens,
            PaletteName::Danger => &self.danger,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Run,
    Interact,
    Primary,
    Secondary,
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum Binding {
    Key(KeyCode),
    Mouse(MouseButton),
}

#[derive(Clone, Debug, Deserialize)]
pub struct Controls {
    /// Radians per pixel.
    pub look_sensitivity: f32,
    pub bindings: BTreeMap<Action, Vec<Binding>>,
}

/// A RON file read as `T`.
#[derive(Asset, TypePath, Debug)]
pub struct Ron<T: TypePath + Send + Sync + 'static>(pub T);

#[derive(TypePath)]
struct RonLoader<T: TypePath + Send + Sync + 'static>(PhantomData<T>);

impl<T: DeserializeOwned + TypePath + Send + Sync + 'static> AssetLoader for RonLoader<T> {
    type Asset = Ron<T>;
    type Settings = ();
    type Error = BevyError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _context: &mut LoadContext<'_>,
    ) -> Result<Ron<T>, BevyError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(Ron(ron::de::from_bytes(&bytes)?))
    }
}

// `TypePath` wrappers: each file has its own asset type, hence its own loader.
#[derive(TypePath, Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct SimFile(pub SimConfig);
#[derive(TypePath, Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct InkFile(pub InkConfig);
#[derive(TypePath, Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct ControlsFile(pub Controls);

#[derive(Resource)]
struct Files {
    sim: Handle<Ron<SimFile>>,
    ink: Handle<Ron<InkFile>>,
    controls: Handle<Ron<ControlsFile>>,
}

/// The current configuration. Changes when a file is edited.
#[derive(Resource, Clone, Debug)]
pub struct Config {
    pub sim: SimConfig,
    pub ink: InkConfig,
    pub controls: Controls,
}

pub struct ConfigPlugin;

impl Plugin for ConfigPlugin {
    fn build(&self, app: &mut App) {
        register::<SimFile>(app);
        register::<InkFile>(app);
        register::<ControlsFile>(app);
        app.add_systems(Startup, load)
            .add_systems(PreUpdate, refresh);
    }
}

fn register<T: DeserializeOwned + TypePath + Send + Sync + 'static>(app: &mut App) {
    app.init_asset::<Ron<T>>()
        .register_asset_loader(RonLoader::<T>(PhantomData));
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Files {
        sim: assets.load("config/sim.ron"),
        ink: assets.load("config/ink.ron"),
        controls: assets.load("config/controls.ron"),
    });
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    mut commands: Commands,
    files: Option<Res<Files>>,
    sim: Res<Assets<Ron<SimFile>>>,
    ink: Res<Assets<Ron<InkFile>>>,
    controls: Res<Assets<Ron<ControlsFile>>>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
) {
    if !(sim.is_changed() || ink.is_changed() || controls.is_changed()) {
        return;
    }
    let Some(files) = files else { return };
    let (Some(sim), Some(ink), Some(controls)) = (
        sim.get(&files.sim),
        ink.get(&files.ink),
        controls.get(&files.controls),
    ) else {
        return;
    };
    commands.insert_resource(Config {
        sim: sim.0.0.clone(),
        ink: ink.0.0.clone(),
        controls: controls.0.0.clone(),
    });
    if *state.get() == GameState::Loading {
        next.set(GameState::Playing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_files_are_valid() {
        let read = |name: &str| {
            let path = format!("{}/../../assets/config/{name}", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(path).unwrap()
        };
        let _: SimFile = ron::from_str(&read("sim.ron")).unwrap();
        let controls: ControlsFile = ron::from_str(&read("controls.ron")).unwrap();
        assert!(controls.0.bindings.contains_key(&Action::Pause));
        let ink: InkFile = ron::from_str(&read("ink.ron")).unwrap();
        for name in [PaletteName::Calm, PaletteName::Omens, PaletteName::Danger] {
            ink.0.palette(name).colors().unwrap();
        }
    }
}
