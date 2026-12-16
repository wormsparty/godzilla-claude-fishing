//! Links the acts of the simulation to palettes and to the colour wave.

use bevy::prelude::*;
use render_ink::{Colors, InkPalette, InkStyle};
use sim::{Act, SimEvent};

use crate::{
    GameState,
    config::{Config, PaletteName},
    options::Options,
    scene::WAVE_ORIGIN,
    simulation::Happened,
};

pub struct MoodPlugin;

impl Plugin for MoodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shown>().add_systems(
            Update,
            (apply_style, follow_acts, try_palettes)
                .chain()
                .run_if(in_state(GameState::Playing)),
        );
    }
}

/// Palette on screen, or the one the wave is bringing.
#[derive(Resource, Default)]
struct Shown(Option<PaletteName>);

fn colors(config: &Config, name: PaletteName) -> Option<Colors> {
    config
        .ink
        .palette(name)
        .colors()
        .inspect_err(|error| error!("palette {name:?}: {error}"))
        .ok()
}

fn apply_style(
    config: Res<Config>,
    shown: Res<Shown>,
    mut style: ResMut<InkStyle>,
    mut palette: ResMut<InkPalette>,
) {
    if config.is_changed() {
        *style = config.ink.style.clone();
        if let Some(colors) = shown.0.and_then(|name| colors(&config, name)) {
            palette.set(colors);
        }
    }
}

fn follow_acts(
    config: Res<Config>,
    options: Res<Options>,
    mut events: MessageReader<Happened>,
    mut shown: ResMut<Shown>,
    mut palette: ResMut<InkPalette>,
) {
    for Happened(event) in events.read() {
        let SimEvent::ActStarted(act) = event else {
            continue;
        };
        let name = options.palette.unwrap_or(match act {
            Act::Calm => PaletteName::Calm,
            Act::Omens => PaletteName::Omens,
            _ => PaletteName::Danger,
        });
        if let Some(colors) = colors(&config, name) {
            palette.set(colors);
            shown.0 = Some(name);
        }
        if let Some(name) = options.wave
            && let Some(colors) = colors(&config, name)
        {
            palette.wave_from(WAVE_ORIGIN, colors, config.ink.wave_seconds);
            shown.0 = Some(name);
        }
    }
}

/// Style test, until the acts drive the palettes: 1, 2, 3 fade, Maj + 1, 2, 3 send the wave.
fn try_palettes(
    keys: Res<ButtonInput<KeyCode>>,
    config: Res<Config>,
    mut shown: ResMut<Shown>,
    mut palette: ResMut<InkPalette>,
) {
    for (key, name) in [
        (KeyCode::Digit1, PaletteName::Calm),
        (KeyCode::Digit2, PaletteName::Omens),
        (KeyCode::Digit3, PaletteName::Danger),
    ] {
        if !keys.just_pressed(key) {
            continue;
        }
        let Some(colors) = colors(&config, name) else {
            continue;
        };
        if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
            palette.wave_from(WAVE_ORIGIN, colors, config.ink.wave_seconds);
        } else {
            palette.fade_to(colors, 1.0);
        }
        shown.0 = Some(name);
    }
}
