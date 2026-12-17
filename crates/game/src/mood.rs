//! Links the acts of the simulation to palettes.

use bevy::prelude::*;
use render_ink::{Colors, InkPalette, InkStyle};
use sim::{Act, SimEvent};

use crate::{
    GameState,
    config::{Config, PaletteName},
    options::Options,
    scene::WAVE_ORIGIN,
    simulation::{Happened, View},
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

/// Palette of an act. The danger comes with the cry.
fn palette_of(act: Act, unleashed: bool) -> PaletteName {
    match act {
        Act::Calm => PaletteName::Calm,
        Act::Omens => PaletteName::Omens,
        Act::Emergence if !unleashed => PaletteName::Omens,
        _ => PaletteName::Danger,
    }
}

fn follow_acts(
    config: Res<Config>,
    options: Res<Options>,
    view: Res<View>,
    mut events: MessageReader<Happened>,
    mut shown: ResMut<Shown>,
    mut palette: ResMut<InkPalette>,
) {
    if shown.0.is_none() {
        // First image: whatever came before is over.
        let now = &view.current;
        let name = match now.story.over_tick {
            Some(_) => PaletteName::Omens,
            None => palette_of(now.act.act, now.story.drop_tick.is_some()),
        };
        let name = options.palette.unwrap_or(name);
        if let Some(colors) = colors(&config, name) {
            palette.set(colors);
        }
        shown.0 = Some(name);
        if let Some(name) = options.wave
            && let Some(colors) = colors(&config, name)
        {
            palette.wave_from(WAVE_ORIGIN, colors, config.ink.wave_seconds);
            shown.0 = Some(name);
        }
    }
    for Happened(event) in events.read() {
        let story = &view.current.story;
        let (name, seconds) = match event {
            SimEvent::ActStarted(act) => (
                palette_of(*act, story.drop_tick.is_some()),
                config.ink.fade_seconds,
            ),
            // The sky has finished turning on the first beat of the music.
            SimEvent::CriedOut(_) if story.drop_tick.is_none() => {
                (PaletteName::Danger, config.sim.story.drop_after)
            }
            SimEvent::Unleashed => (PaletteName::Danger, 1.0),
            // The evening comes back, slowly.
            SimEvent::Ended => (PaletteName::Omens, 9.0),
            _ => continue,
        };
        if options.palette.is_some() || options.wave.is_some() || shown.0 == Some(name) {
            continue;
        }
        if let Some(colors) = colors(&config, name) {
            palette.fade_to(colors, seconds);
            shown.0 = Some(name);
        }
    }
}

/// Style test: 1, 2, 3 fade, Maj + 1, 2, 3 send the wave.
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
