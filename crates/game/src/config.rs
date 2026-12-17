//! Tunable values in `assets/config/*.ron`, reloaded when the files change (native only).

use std::{collections::BTreeMap, marker::PhantomData, str::FromStr};

use bevy::{
    asset::{AssetLoader, LoadContext, io::Reader},
    prelude::*,
};
use render_ink::{InkStyle, Palette};
use serde::{Deserialize, de::DeserializeOwned};
use sim::{Offer, SimConfig, Species};

use crate::{GameState, rigged::Models};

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
    /// Colour wave of the style tests.
    pub wave_seconds: f32,
    /// How long the sky takes to change when the omens begin.
    pub fade_seconds: f32,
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
    Notebook,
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
    /// Share of the distance for each notch of the wheel, closest and furthest view.
    pub zoom: (f32, f32, f32),
    pub bindings: BTreeMap<Action, Vec<Binding>>,
    pub touch: TouchConfig,
}

/// Touch screens. Lengths are shares of the height of the image.
#[derive(Clone, Debug, Deserialize)]
pub struct TouchConfig {
    /// Radians for a finger that crosses the height of the image.
    pub look: f32,
    /// Share of the width, from the left, where a finger walks instead of looking.
    pub walk_side: f32,
    /// Radius of the stick.
    pub stick: f32,
    /// Shares of that radius under which nothing moves, and beyond which one runs.
    pub dead: f32,
    pub run: f32,
    /// Size of a button under the finger, relative to the one drawn.
    pub reach: f32,
    /// Height of the names of the buttons.
    pub text: f32,
    pub buttons: BTreeMap<Action, Corner>,
}

/// A round button, placed from a corner of the image to its centre.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Corner {
    pub right: bool,
    pub bottom: bool,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UiConfig {
    /// Accessibility: the tension of the line as a bar.
    pub tension_gauge: bool,
    /// Reminders of the controls, until each has been used.
    pub hints: bool,
    pub scale: f32,
    /// The same on a touch screen, which is small.
    pub touch_scale: f32,
    /// Most that the widest panels can take.
    pub widest_scale: f32,
}

/// Volumes, 0 to 1.
#[derive(Clone, Debug, Deserialize)]
pub struct AudioConfig {
    pub master: f32,
    pub music: f32,
    pub ambience: f32,
    pub effects: f32,
    pub radio: f32,
    /// Seconds of music, then of silence.
    pub music_plays: f32,
    pub music_rests: f32,
}

/// Every text of the game, in one language.
#[derive(Clone, Debug, Deserialize)]
pub struct Texts {
    pub mouse_left: String,
    pub mouse_right: String,
    pub mouse_other: String,
    pub touch: TouchTexts,
    pub offers: OfferTexts,
    pub hints: HintTexts,
    pub lost: LostTexts,
    pub paused: String,
    pub resume: String,
    pub notebook: String,
    pub unknown: String,
    pub centimetres: String,
    pub largest: String,
    pub caught: String,
    pub caught_one: String,
    pub species: BTreeMap<Species, SpeciesText>,
    pub title: String,
    pub credits: Vec<String>,
}

/// What replaces the words about keyboard and mouse on a touch screen.
#[derive(Clone, Debug, Deserialize)]
pub struct TouchTexts {
    primary: String,
    secondary: String,
    interact: String,
    notebook: String,
    pause: String,
    pub lean: String,
    pub resume: String,
}

impl TouchTexts {
    /// Name written on a button.
    pub fn name(&self, action: Action) -> &str {
        match action {
            Action::Primary => &self.primary,
            Action::Secondary => &self.secondary,
            Action::Interact => &self.interact,
            Action::Notebook => &self.notebook,
            Action::Pause => &self.pause,
            // Without a button.
            _ => "",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct OfferTexts {
    board: String,
    land: String,
    sit: String,
    stand: String,
    radio: String,
    coffee: String,
    winch: String,
    leave: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct HintTexts {
    pub cast: String,
    pub empty: String,
    pub tug: String,
    pub strike: String,
    pub nibble: String,
    pub bite: String,
    pub reel: String,
    pub release: String,
    pub slack: String,
    pub lean: String,
    pub notebook: String,
    pub lighthouse: String,
    pub hold: String,
    pub face: String,
    /// The way to each winch, in order.
    pub winches: [String; sim::riposte::WINCHES],
    pub harpoon: String,
    pub far: String,
    pub wind: String,
    pub give: String,
    pub cable: String,
    pub back: String,
    pub away: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LostTexts {
    pub broke: String,
    pub unhooked: String,
    pub missed: String,
    pub spooked: String,
    pub burned: String,
    pub crushed: String,
    pub swept: String,
    pub capsized: String,
    pub cable: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SpeciesText {
    pub name: String,
    pub note: String,
}

impl Texts {
    pub fn offer(&self, offer: Offer) -> &str {
        match offer {
            Offer::Board(_) => &self.offers.board,
            Offer::Land => &self.offers.land,
            Offer::Sit(_) => &self.offers.sit,
            Offer::Stand => &self.offers.stand,
            Offer::Radio => &self.offers.radio,
            Offer::Coffee => &self.offers.coffee,
            Offer::Winch(_) => &self.offers.winch,
            Offer::Leave => &self.offers.leave,
        }
    }

    /// Name of a key or button, as printed on a US or QWERTZ keyboard (except Y and Z).
    pub fn binding(&self, binding: Binding) -> String {
        match binding {
            Binding::Key(key) => {
                let name = format!("{key:?}");
                name.strip_prefix("Key")
                    .or_else(|| name.strip_prefix("Digit"))
                    .unwrap_or(&name)
                    .to_owned()
            }
            Binding::Mouse(MouseButton::Left) => self.mouse_left.clone(),
            Binding::Mouse(MouseButton::Right) => self.mouse_right.clone(),
            Binding::Mouse(_) => self.mouse_other.clone(),
        }
    }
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
#[derive(TypePath, Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct UiFile(pub UiConfig);
#[derive(TypePath, Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct AudioFile(pub AudioConfig);
#[derive(TypePath, Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct TextFile(pub Texts);

#[derive(Resource)]
struct Files {
    sim: Handle<Ron<SimFile>>,
    ink: Handle<Ron<InkFile>>,
    controls: Handle<Ron<ControlsFile>>,
    ui: Handle<Ron<UiFile>>,
    audio: Handle<Ron<AudioFile>>,
    texts: Handle<Ron<TextFile>>,
}

/// The current configuration. Changes when a file is edited.
#[derive(Resource, Clone, Debug)]
pub struct Config {
    pub sim: SimConfig,
    pub ink: InkConfig,
    pub controls: Controls,
    pub ui: UiConfig,
    pub audio: AudioConfig,
    pub texts: Texts,
}

impl Config {
    /// The files of the repository, for tests.
    #[cfg(test)]
    pub fn shipped() -> Self {
        fn read<T: DeserializeOwned>(name: &str) -> T {
            let path = format!("{}/../../assets/{name}", env!("CARGO_MANIFEST_DIR"));
            ron::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        }
        Self {
            sim: read("config/sim.ron"),
            ink: read("config/ink.ron"),
            controls: read("config/controls.ron"),
            ui: read("config/ui.ron"),
            audio: read("config/audio.ron"),
            texts: read("text/fr.ron"),
        }
    }

    pub fn bindings(&self, action: Action) -> impl Iterator<Item = &Binding> {
        self.controls.bindings.get(&action).into_iter().flatten()
    }

    pub fn just_pressed(
        &self,
        action: Action,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
    ) -> bool {
        self.bindings(action).any(|binding| match binding {
            Binding::Key(key) => keys.just_pressed(*key),
            Binding::Mouse(button) => mouse.just_pressed(*button),
        })
    }

    /// What to press, as written on the keyboard, on the screen or in the language of the game.
    pub fn label(&self, action: Action, touch: bool) -> String {
        if touch {
            return self.texts.touch.name(action).to_owned();
        }
        self.bindings(action)
            .next()
            .map(|binding| self.texts.binding(*binding))
            .unwrap_or_default()
    }
}

pub struct ConfigPlugin;

impl Plugin for ConfigPlugin {
    fn build(&self, app: &mut App) {
        register::<SimFile>(app);
        register::<InkFile>(app);
        register::<ControlsFile>(app);
        register::<UiFile>(app);
        register::<AudioFile>(app);
        register::<TextFile>(app);
        app.add_systems(Startup, load).add_systems(
            PreUpdate,
            (refresh, begin.run_if(in_state(GameState::Loading))).chain(),
        );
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
        ui: assets.load("config/ui.ron"),
        audio: assets.load("config/audio.ron"),
        texts: assets.load("text/fr.ron"),
    });
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    mut commands: Commands,
    files: Option<Res<Files>>,
    sim: Res<Assets<Ron<SimFile>>>,
    ink: Res<Assets<Ron<InkFile>>>,
    controls: Res<Assets<Ron<ControlsFile>>>,
    ui: Res<Assets<Ron<UiFile>>>,
    audio: Res<Assets<Ron<AudioFile>>>,
    texts: Res<Assets<Ron<TextFile>>>,
) {
    if !(sim.is_changed()
        || ink.is_changed()
        || controls.is_changed()
        || ui.is_changed()
        || audio.is_changed()
        || texts.is_changed())
    {
        return;
    }
    let Some(files) = files else { return };
    let (Some(sim), Some(ink), Some(controls), Some(ui), Some(audio), Some(texts)) = (
        sim.get(&files.sim),
        ink.get(&files.ink),
        controls.get(&files.controls),
        ui.get(&files.ui),
        audio.get(&files.audio),
        texts.get(&files.texts),
    ) else {
        return;
    };
    commands.insert_resource(Config {
        sim: sim.0.0.clone(),
        ink: ink.0.0.clone(),
        controls: controls.0.0.clone(),
        ui: ui.0.0.clone(),
        audio: audio.0.0.clone(),
        texts: texts.0.0.clone(),
    });
}

/// The game starts once everything it needs is there.
fn begin(
    config: Option<Res<Config>>,
    models: Option<Res<Models>>,
    assets: Res<AssetServer>,
    mut next: ResMut<NextState<GameState>>,
) {
    if config.is_some() && models.is_some_and(|models| models.are_ready(&assets)) {
        next.set(GameState::Playing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_files_are_valid() {
        let read = |name: &str| {
            let path = format!("{}/../../assets/{name}", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(path).unwrap()
        };
        let _: SimFile = ron::from_str(&read("config/sim.ron")).unwrap();
        let controls: ControlsFile = ron::from_str(&read("config/controls.ron")).unwrap();
        assert!(controls.0.bindings.contains_key(&Action::Pause));
        let ink: InkFile = ron::from_str(&read("config/ink.ron")).unwrap();
        let _: UiFile = ron::from_str(&read("config/ui.ron")).unwrap();
        let _: AudioFile = ron::from_str(&read("config/audio.ron")).unwrap();
        let texts: TextFile = ron::from_str(&read("text/fr.ron")).unwrap();
        for species in Species::ALL {
            assert!(texts.0.species.contains_key(&species), "{species:?}");
        }
        for name in [PaletteName::Calm, PaletteName::Omens, PaletteName::Danger] {
            ink.0.palette(name).colors().unwrap();
        }
    }
}
