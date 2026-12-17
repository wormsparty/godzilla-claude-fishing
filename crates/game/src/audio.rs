//! Everything that is heard. Files are composed by `tools/music`.

use std::{collections::HashMap, time::Duration};

use bevy::prelude::*;
use bevy_kira_audio::prelude::{Audio, AudioSource, *};
use sim::{Act, BPM, Cable, Rod, SimEvent, SimRng, TICK_RATE, bay::SolidKind};

use crate::{
    GameState,
    camera::CameraSystems,
    config::{AudioConfig, Config},
    input::LocalPlayer,
    ruin,
    scene::Obstacles,
    simulation::{Happened, View},
    ui::Page,
};

/// Sounds that never stop: only their volume changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Loop {
    Guitar,
    Piano,
    Warmth,
    Waltz,
    Evening,
    Coast,
    Sea,
    Wind,
    Glow,
    Motor,
    Reel,
    Drag,
    Creak,
    Breath,
    /// A winch that brings a cable in.
    Winch,
    /// The calm theme, torn little by little.
    Omen,
    Bass,
    Drums,
    Pulse,
    Horns,
    Choir,
}

/// What a sound follows.
#[derive(Clone, Copy, PartialEq)]
enum Clock {
    Free,
    /// Seconds since the omens began, and length of the file.
    Omens(f64),
    /// Seconds since the first beat of the danger, and length of the file.
    Danger(f64),
}

impl Loop {
    fn clock(self) -> Clock {
        match self {
            Loop::Omen => Clock::Omens(100.0),
            Loop::Bass | Loop::Drums | Loop::Pulse | Loop::Horns | Loop::Choir => {
                Clock::Danger(BARS * BAR)
            }
            _ => Clock::Free,
        }
    }
}

/// Length of a bar of the danger theme, in seconds, and number of bars.
const BAR: f64 = 4.0 * 60.0 / BPM as f64;
const BARS: f64 = 24.0;
/// Further than this from the simulation, a layer is put back in time, in seconds.
const DRIFT: f64 = 0.15;

const LOOPS: [(Loop, &str); 21] = [
    (Loop::Guitar, "calm_guitar"),
    (Loop::Piano, "calm_piano"),
    (Loop::Warmth, "calm_warmth"),
    (Loop::Waltz, "radio_waltz"),
    (Loop::Evening, "radio_evening"),
    (Loop::Coast, "radio_coast"),
    (Loop::Sea, "sea"),
    (Loop::Wind, "wind"),
    (Loop::Glow, "glow"),
    (Loop::Motor, "motor"),
    (Loop::Reel, "reel"),
    (Loop::Drag, "drag"),
    (Loop::Creak, "creak"),
    (Loop::Breath, "giant_breath"),
    (Loop::Winch, "winch"),
    (Loop::Omen, "radio_omen"),
    (Loop::Bass, "danger_bass"),
    (Loop::Drums, "danger_drums"),
    (Loop::Pulse, "danger_pulse"),
    (Loop::Horns, "danger_horns"),
    (Loop::Choir, "danger_choir"),
];

const SHOTS: [&str; 45] = [
    "radio_tuning",
    "gull_1",
    "gull_2",
    "gull_3",
    "cast",
    "plop",
    "nibble",
    "bite",
    "splash",
    "snap",
    "caught",
    "coffee",
    "page",
    "giant_step_1",
    "giant_step_2",
    "giant_cry",
    "giant_call",
    "giant_rise",
    "lance",
    "wall_crack",
    "collapse",
    "rubble",
    "giant_strike",
    "lance_charge",
    "scorch",
    "rock_impact",
    "rock_splash",
    "glass",
    "down",
    "flock",
    "danger_drop",
    "harpoon",
    "harpoon_bite",
    "cable_pull",
    "cable_snap",
    "cable_lock",
    "tank_blast",
    "great_blast",
    "step_wood_1",
    "step_wood_2",
    "step_wood_3",
    "step_wood_4",
    "step_ground_1",
    "step_ground_2",
    "step_ground_3",
];

/// Below this, nothing is heard.
const SILENCE: f32 = -60.0;
/// m/s. What is far is seen before it is heard.
const SPEED_OF_SOUND: f32 = 343.0;

/// A sound on its way to the camera.
struct Coming {
    name: &'static str,
    /// Seconds before it arrives.
    late: f32,
    gain: f32,
    from: Vec3,
    /// Distance at which it has lost half of its strength.
    near: f32,
}

struct Playing {
    name: Loop,
    file: Handle<AudioSource>,
    /// Absent until its clock starts.
    instance: Option<Handle<AudioInstance>>,
    /// Seconds before its place in time is checked again.
    until_check: f32,
    /// 0 to 1, as asked last.
    gain: f32,
    rate: f64,
}

#[derive(Resource)]
struct Sounds {
    files: HashMap<&'static str, Handle<AudioSource>>,
    /// Empty until every file has been read: the layers of the music start together.
    loops: Vec<Playing>,
    random: SimRng,
    /// Distance walked since the last step, in metres.
    walked: f32,
    /// Seconds before a gull calls.
    until_gull: f32,
    /// Seconds of the cycle of music and silence.
    music: f32,
    page_open: bool,
    coming: Vec<Coming>,
    /// Tick at which the omens began, before 0 when the game starts later.
    omens: Option<i64>,
    called: bool,
    /// The calm theme has begun again, after everything.
    closing: bool,
    /// Announcement of the last lance heard.
    marked: Option<u64>,
}

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(AudioPlugin)
            .add_systems(OnEnter(GameState::Playing), load)
            .add_systems(
                Update,
                (begin, react, arrive, wander, mix)
                    .chain()
                    .after(CameraSystems)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let names = LOOPS.iter().map(|(_, name)| *name).chain(SHOTS);
    commands.insert_resource(Sounds {
        files: names
            .map(|name| (name, assets.load(format!("audio/{name}.ogg"))))
            .collect(),
        loops: Vec::new(),
        random: SimRng::new(99),
        walked: 0.0,
        until_gull: 6.0,
        music: 0.0,
        page_open: false,
        coming: Vec::new(),
        omens: None,
        called: false,
        closing: false,
        marked: None,
    });
}

/// Volumes are easier to think of from 0 to 1; loudness is heard in decibels.
fn decibels(gain: f32) -> f32 {
    if gain > 0.001 {
        (20.0 * gain.log10()).max(SILENCE)
    } else {
        SILENCE
    }
}

impl Sounds {
    fn play(&mut self, audio: &Audio, name: &str, gain: f32, pan: f32) {
        let Some(file) = self.files.get(name) else {
            return;
        };
        if gain < 0.01 {
            return;
        }
        // Never twice exactly the same, except for what is in tune.
        let rate = if name == "danger_drop" {
            1.0
        } else {
            f64::from(self.random.range(0.95, 1.05))
        };
        audio
            .play(file.clone())
            .with_volume(decibels(gain))
            .with_panning(pan.clamp(-1.0, 1.0))
            .with_playback_rate(rate);
    }
}

fn begin(
    assets: Res<AssetServer>,
    audio: Res<Audio>,
    mut sounds: ResMut<Sounds>,
    mut warned: Local<bool>,
) {
    if !sounds.loops.is_empty() {
        return;
    }
    let files: Vec<_> = LOOPS
        .iter()
        .filter_map(|(name, file)| Some((*name, sounds.files.get(file)?.clone())))
        .collect();
    if files
        .iter()
        .any(|(_, file)| assets.load_state(file).is_failed())
    {
        if !*warned {
            error!("assets/audio is incomplete: run `cargo run --release -p music`");
            *warned = true;
        }
        return;
    }
    if !files.iter().all(|(_, file)| assets.is_loaded(file)) {
        return;
    }
    sounds.loops = files
        .into_iter()
        .map(|(name, file)| Playing {
            name,
            // Layers of the calm theme start together.
            instance: (name.clock() == Clock::Free).then(|| {
                let file = file.clone();
                audio.play(file).looped().with_volume(SILENCE).handle()
            }),
            file,
            until_check: 1.0,
            gain: 0.0,
            rate: 1.0,
        })
        .collect();
}

/// How loud and from which side something is heard by the camera.
struct Ear {
    at: Vec3,
    right: Vec3,
}

impl Ear {
    /// `near`: distance at which the sound has lost half of its strength.
    fn hear(&self, from: Vec3, near: f32) -> (f32, f32) {
        let d = from - self.at;
        let distance = d.length();
        let gain = 1.0 / (1.0 + (distance / near).powi(2));
        (gain, d.normalize_or_zero().dot(self.right) * 0.7)
    }
}

fn ear(camera: &Query<&Transform, With<Camera3d>>) -> Ear {
    camera.single().map_or(
        Ear {
            at: Vec3::ZERO,
            right: Vec3::X,
        },
        |camera| Ear {
            at: camera.translation,
            right: camera.right().as_vec3(),
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn react(
    config: Res<Config>,
    audio: Res<Audio>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    page: Res<Page>,
    camera: Query<&Transform, With<Camera3d>>,
    mut events: MessageReader<Happened>,
    mut sounds: ResMut<Sounds>,
) {
    let ear = ear(&camera);
    let volume = config.audio.master * config.audio.effects;
    let body = |id: &sim::PlayerId| {
        (view.current.players.get(usize::from(id.0))).map_or(Vec3::ZERO, |player| player.position)
    };
    // The float is heard almost as if one were leaning over it.
    let float = |id: &sim::PlayerId| {
        (view.current.players.get(usize::from(id.0)))
            .and_then(|player| player.rod.float())
            .map_or_else(|| body(id), |at| Vec3::new(at.x, 0.0, at.y))
    };
    let place = |solid: u16| {
        let solid = obstacles.0.solids.get(usize::from(solid))?;
        Some(Vec3::new(solid.center.x, 6.0, solid.center.y))
    };
    let winch = |index: u8| {
        let winches = &obstacles.0.winches;
        winches[usize::from(index) % winches.len()].0 + Vec3::Y
    };
    let trunk = (view.current.creature.as_ref()).map_or(Vec3::ZERO, |creature| creature.trunk());
    // One hears where the light gathers, before it burns.
    if let Some(creature) = &view.current.creature {
        let marked = creature.rakes.iter().map(|rake| rake.mark_tick).max();
        if let Some(marked) = marked.filter(|marked| sounds.marked.is_none_or(|at| *marked > at)) {
            sounds.marked = Some(marked);
            let from = Vec3::new(creature.position.x, 110.0, creature.position.y);
            let (heard, pan) = ear.hear(from, 600.0);
            sounds.play(&audio, "lance_charge", 0.6 * heard * volume, pan);
        }
    }
    for Happened(event) in events.read() {
        let giant = match event {
            SimEvent::FootFell { foot, at } => Some(match foot {
                0 => ("giant_step_1", 1.0, *at, 420.0),
                1 => ("giant_step_2", 1.0, *at, 420.0),
                _ => ("giant_step_2", 0.5, *at, 300.0),
            }),
            SimEvent::CriedOut(at) => Some(("giant_cry", 1.0, *at, 900.0)),
            SimEvent::Rose(at) => Some(("giant_rise", 1.0, *at, 900.0)),
            // Heard from where it passes closest.
            SimEvent::Lanced { towards, .. } => view.current.creature.as_ref().map(|creature| {
                let from = Vec3::new(creature.position.x, 110.0, creature.position.y);
                let along = (ear.at - from).dot(*towards).max(0.0);
                ("lance", 0.65, from + *towards * along, 420.0)
            }),
            SimEvent::Struck(at) => Some(("giant_strike", 1.0, *at, 700.0)),
            SimEvent::Harpooned(_) => Some(("harpoon_bite", 0.9, trunk, 320.0)),
            SimEvent::HarpoonLost(at) => Some(("rock_splash", 0.5, *at, 60.0)),
            SimEvent::Burst { at, great: false } => Some(("tank_blast", 1.0, *at, 500.0)),
            SimEvent::Burst { at, great: true } => Some(("great_blast", 1.0, *at, 1200.0)),
            SimEvent::Raked { from, to } => {
                // Heard from where it passes closest.
                let along = *to - *from;
                let share = (ear.at.xz() - *from).dot(along) / along.length_squared().max(1.0);
                let at = *from + along * share.clamp(0.0, 1.0);
                Some(("scorch", 0.9, Vec3::new(at.x, 0.0, at.y), 90.0))
            }
            SimEvent::Cracked(solid) => place(*solid).map(|at| ("wall_crack", 0.8, at, 70.0)),
            SimEvent::Toppled(solid) => place(*solid).map(|at| ("collapse", 1.0, at, 130.0)),
            SimEvent::Crumbled { at, .. } => Some(("rubble", 0.8, *at, 70.0)),
            SimEvent::Crashed { at, afloat: true } => Some(("rock_splash", 0.9, *at, 60.0)),
            SimEvent::Crashed { at, .. } => Some(("rock_impact", 1.0, *at, 50.0)),
            _ => None,
        };
        // The cry goes through the town, and takes its windows.
        if let SimEvent::CriedOut(from) = event
            && view.current.act.act >= Act::Devastation
            && let Some(at) = (view.current.havoc.buildings.iter())
                .filter_map(|building| place(building.solid))
                .min_by(|a, b| a.distance(ear.at).total_cmp(&b.distance(ear.at)))
        {
            let late = ruin::GLASS_DELAY + at.distance(*from).max(1.0) / SPEED_OF_SOUND;
            sounds.coming.push(Coming {
                name: "glass",
                late,
                gain: 0.8,
                from: at,
                near: 60.0,
            });
        }
        if let Some((name, gain, from, near)) = giant {
            let mut late = from.distance(ear.at) / SPEED_OF_SOUND;
            // One watches its mouth open: a late cry looks like a mistake.
            if name == "giant_cry" {
                late = 0.0;
            }
            if name == "lance"
                && let Some(drop) = view.current.story.drop_tick
            {
                // Late as any sound, but on the next sixteenth.
                let now = (view.current.tick - drop) as f32 / TICK_RATE as f32;
                let step = BAR as f32 / 16.0;
                late = ((now + late) / step).ceil() * step - now;
            }
            sounds.coming.push(Coming {
                name,
                late,
                gain,
                from,
                near,
            });
            continue;
        }
        let (name, gain, from, near) = match event {
            SimEvent::Cast(id) => ("cast", 0.7, body(id), 14.0),
            SimEvent::FloatLanded(id) => ("plop", 0.7, float(id), 26.0),
            SimEvent::Tugged(id) => ("nibble", 0.35, float(id), 26.0),
            SimEvent::Nibbled(id) => ("nibble", 0.8, float(id), 40.0),
            SimEvent::Bit(id) => ("bite", 1.0, float(id), 60.0),
            SimEvent::Hooked(id) => ("splash", 0.8, float(id), 32.0),
            SimEvent::Spooked(id) => ("splash", 0.25, float(id), 26.0),
            SimEvent::LineBroke(id) => ("snap", 1.0, body(id), 20.0),
            SimEvent::Caught { player, .. } => {
                sounds.play(&audio, "splash", 0.5 * volume, 0.0);
                ("caught", 0.8, body(player), 20.0)
            }
            SimEvent::LineTaken(id) => ("snap", 1.0, body(id), 20.0),
            SimEvent::ActStarted(Act::Omens) => {
                let at = Vec3::new(-70.0, 9.0, 30.0);
                ("flock", 0.9, at, 60.0)
            }
            SimEvent::Unleashed => {
                let gain = 0.95 * config.audio.music * config.audio.master;
                sounds.play(&audio, "danger_drop", gain, 0.0);
                continue;
            }
            SimEvent::Manned(id, _) => ("step_wood_2", 0.8, body(id), 12.0),
            SimEvent::Fired(index) => ("harpoon", 1.0, winch(*index), 30.0),
            SimEvent::Pulled(index) => ("cable_pull", 0.8, winch(*index), 26.0),
            SimEvent::CableBroke(index) => ("cable_snap", 1.0, winch(*index), 30.0),
            SimEvent::Anchored(index) => ("cable_lock", 1.0, winch(*index), 40.0),
            SimEvent::Downed(id, _) => ("down", 1.0, body(id), 12.0),
            SimEvent::Sipped(id) => ("coffee", 0.7, body(id), 10.0),
            SimEvent::RadioTuned(..) => ("radio_tuning", 0.6, obstacles.0.comforts.radio, 8.0),
            SimEvent::Sat(id) | SimEvent::Stood(id) => ("step_wood_1", 0.5, body(id), 10.0),
            SimEvent::Boarded(id, _) | SimEvent::Landed(id, _) => {
                ("step_wood_2", 1.0, body(id), 12.0)
            }
            _ => continue,
        };
        let (heard, pan) = ear.hear(from, near);
        sounds.play(&audio, name, gain * heard * volume, pan);
    }
    if page.open != sounds.page_open {
        sounds.page_open = page.open;
        sounds.play(&audio, "page", 0.8 * volume, 0.0);
    }
}

/// Plays the sounds that have crossed the bay.
fn arrive(
    time: Res<Time>,
    config: Res<Config>,
    audio: Res<Audio>,
    camera: Query<&Transform, With<Camera3d>>,
    mut sounds: ResMut<Sounds>,
) {
    let dt = time.delta_secs();
    let ear = ear(&camera);
    let volume = config.audio.master * config.audio.effects;
    for coming in &mut sounds.coming {
        coming.late -= dt;
    }
    while let Some(index) = sounds.coming.iter().position(|sound| sound.late <= 0.0) {
        let sound = sounds.coming.swap_remove(index);
        let (heard, pan) = ear.hear(sound.from, sound.near);
        sounds.play(&audio, sound.name, sound.gain * heard * volume, pan);
    }
}

/// Steps and gulls.
fn wander(
    time: Res<Time>,
    config: Res<Config>,
    audio: Res<Audio>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    obstacles: Res<Obstacles>,
    mut sounds: ResMut<Sounds>,
) {
    let dt = time.delta_secs();
    let volume = config.audio.master;
    if let Some(player) = view.current.players.get(usize::from(local.id.0)) {
        let speed = player.velocity.xz().length();
        if player.aboard.is_none() && player.seat.is_none() && speed > 0.3 {
            sounds.walked += speed * dt;
            // Same stride as the legs.
            let stride = std::f32::consts::PI / (4.4 - 0.35 * speed.min(5.0));
            if sounds.walked > stride {
                sounds.walked = 0.0;
                let at = player.position.xz();
                let wood = obstacles
                    .0
                    .solids
                    .iter()
                    .any(|solid| solid.kind == SolidKind::Pier && solid.contains(at));
                let (kind, count) = if wood {
                    ("wood", 4.99)
                } else {
                    ("ground", 3.99)
                };
                let name = format!("step_{kind}_{}", sounds.random.range(1.0, count) as u32);
                let gain = (0.07 + 0.02 * speed) * config.audio.effects * volume;
                sounds.play(&audio, &name, gain, 0.0);
            }
        }
    }
    let act = view.current.act.act;
    let since = view.act_seconds();
    if act == Act::Omens && since > 37.0 && !sounds.called {
        sounds.called = true;
        let gain = 0.75 * config.audio.effects * volume;
        sounds.play(&audio, "giant_call", gain, 0.1);
    }
    // They all shout when they leave, and are never heard again.
    let leaving = act == Act::Omens && since < 11.0;
    if leaving {
        sounds.until_gull = sounds.until_gull.min(0.5);
    } else if act != Act::Calm {
        return;
    }
    sounds.until_gull -= dt;
    if sounds.until_gull < 0.0 {
        sounds.until_gull = if leaving {
            sounds.random.range(0.12, 0.5)
        } else {
            sounds.random.range(9.0, 32.0)
        };
        let name = format!("gull_{}", sounds.random.range(1.0, 3.99) as u32);
        let gain = sounds.random.range(0.08, 0.35) * config.audio.ambience * volume;
        let pan = sounds.random.range(-0.8, 0.8);
        sounds.play(&audio, &name, gain, pan);
    }
}

/// Volume of each loop, from what the player is doing.
#[allow(clippy::too_many_arguments)]
fn mix(
    time: Res<Time<Real>>,
    clock: Res<Time<Virtual>>,
    config: Res<Config>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    obstacles: Res<Obstacles>,
    camera: Query<&Transform, With<Camera3d>>,
    audio: Res<Audio>,
    fixed: Res<Time<Fixed>>,
    mut sounds: ResMut<Sounds>,
    mut instances: ResMut<Assets<AudioInstance>>,
) {
    let Some(player) = view.current.players.get(usize::from(local.id.0)) else {
        return;
    };
    let dt = time.delta_secs();
    let AudioConfig {
        master,
        music,
        ambience,
        effects,
        radio,
        music_plays,
        music_rests,
    } = config.audio;
    let ear = ear(&camera);
    let playing = !clock.is_paused();
    if playing {
        sounds.music = (sounds.music + dt) % (music_plays + music_rests).max(1.0);
    }

    let (radio_gain, _) = ear.hear(obstacles.0.comforts.radio, 7.0);
    // The radio of the pier replaces the theme nearby.
    let covered = if view.current.radio > 0 {
        1.0 - (radio_gain * 2.0).min(1.0)
    } else {
        1.0
    };
    let act = view.current.act;
    let calm = act.act == Act::Calm;
    match act.act {
        Act::Calm => {}
        Act::Omens => sounds.omens = Some(act.since_tick as i64),
        // Started there: the radio has already been torn for a while.
        _ if sounds.omens.is_none() => {
            sounds.omens = Some(act.since_tick as i64 - 70 * i64::from(TICK_RATE));
        }
        _ => {}
    }
    let story = &view.current.story;
    // Even the sea holds its breath.
    let hushed = view.is_hushed();
    let hush = if hushed { 0.05 } else { 1.0 };
    let unleashed = story.drop_tick.is_some();
    let ambience = ambience * hush * if unleashed { 0.7 } else { 1.0 };
    let now = view.current.tick as f64 + f64::from(fixed.overstep_fraction()) - 1.0;
    let seconds_since = |tick: i64| (now - tick as f64) / f64::from(TICK_RATE);
    let bar = story
        .drop_tick
        .map_or(0.0, |drop| seconds_since(drop as i64) / BAR);
    let resting = sounds.music > music_plays;
    let over = story.over_tick.is_some();
    // The last blast takes the music away. Much later, the first one comes back.
    let unleashed = unleashed && story.blast_tick.is_none();
    let theme = if over {
        music
    } else if calm && !resting {
        music * covered
    } else {
        0.0
    };
    if over && !sounds.closing && !sounds.loops.is_empty() {
        sounds.closing = true;
        for playing in &sounds.loops {
            if matches!(playing.name, Loop::Guitar | Loop::Piano | Loop::Warmth)
                && let Some(mut instance) =
                    (playing.instance.as_ref()).and_then(|handle| instances.get_mut(handle))
            {
                instance.seek_to(0.0);
            }
        }
    }
    let fishing = player.rod.float().is_some() || player.seat.is_some() || over;
    let cable = view
        .current
        .riposte
        .winches
        .iter()
        .zip(&obstacles.0.winches);
    let (wound, taut) = cable.fold((0.0f32, 0.0f32), |(wound, taut), (winch, (foot, _))| {
        let Cable::Hooked {
            winding, tension, ..
        } = winch.cable
        else {
            return (wound, taut);
        };
        let heard = ear.hear(*foot, 18.0).0;
        let wound = wound.max(if winding { heard } else { 0.0 });
        (wound, taut.max(tension * heard))
    });
    let boat = player.aboard.and_then(|aboard| {
        view.current
            .boats
            .iter()
            .find(|boat| boat.id == aboard.boat)
    });
    let sailing = boat.is_some_and(|boat| boat.velocity.length() > 2.0);
    let fight = match player.rod {
        Rod::Fighting(fight) => Some(fight),
        _ => None,
    };
    let held = local.command.buttons.contains(sim::Buttons::PRIMARY);
    let reeling = match player.rod {
        Rod::Waiting { reeling, .. } => reeling,
        Rod::Fighting(_) | Rod::Snagged { .. } => held,
        _ => false,
    };
    // Louder at sea than between the houses.
    let shore = smooth(40.0, -60.0, -sim::bay::inland(ear.at.xz()));
    let open = smooth(-60.0, -260.0, ear.at.z);
    let snag = match player.rod {
        Rod::Snagged { tension, .. } => Some(tension),
        _ => None,
    };
    let glow = sim::glow(act, story, view.current.tick as f64).map_or(0.0, |glow| {
        let at = Vec3::new(glow.at.x, 0.0, glow.at.y);
        ear.hear(at, 9.0 + 2.0 * (glow.reach - 8.0).max(0.0)).0
    });
    let omens = sounds.omens;
    let motor = view.current.boats.iter().find(|boat| {
        // It only runs with someone at the tiller.
        (view.current.players.iter()).any(|p| {
            p.aboard
                .is_some_and(|aboard| aboard.boat == boat.id && aboard.seat == 0)
        })
    });

    for index in 0..sounds.loops.len() {
        let name = sounds.loops[index].name;
        let on = |condition: bool| f32::from(u8::from(condition));
        // Gain, speed of the sound, seconds to get there.
        let (gain, rate, ease) = match name {
            Loop::Guitar => (theme * 0.9, 1.0, 3.0),
            Loop::Piano => (theme * on(fishing), 1.0, 4.0),
            Loop::Warmth => (
                theme * 0.8 * on(sailing || fight.is_some() || player.calm > 0.7),
                1.0,
                5.0,
            ),
            Loop::Waltz | Loop::Evening | Loop::Coast => {
                let station = match name {
                    Loop::Waltz => 1,
                    Loop::Evening => 2,
                    _ => 3,
                };
                (
                    radio * radio_gain * on(calm && view.current.radio == station),
                    1.0,
                    0.4,
                )
            }
            Loop::Sea => (ambience * (0.15 + 0.85 * shore), 1.0, 1.0),
            Loop::Wind => (ambience * (0.12 + 0.6 * open), 1.0, 2.0),
            Loop::Glow => (ambience * if calm { 0.5 } else { 1.0 } * glow, 1.0, 1.0),
            Loop::Motor => motor.map_or((0.0, 0.8, 0.5), |boat| {
                let push = boat.throttle.abs();
                let (heard, _) = ear.hear(boat.position, 22.0);
                (
                    effects * heard * (0.25 + 0.45 * push),
                    f64::from(0.75 + 0.9 * push),
                    0.2,
                )
            }),
            Loop::Reel => (
                effects * 0.8 * on(reeling),
                1.0 + 0.5 * f64::from(on(fight.is_some())),
                0.06,
            ),
            Loop::Drag => {
                let pulled = (fight.filter(|fight| fight.running && !held))
                    .map(|fight| fight.tension)
                    .or(snag);
                let rate = pulled.map_or(1.0, |tension| 0.7 + 0.7 * tension);
                (effects * 0.6 * on(pulled.is_some()), f64::from(rate), 0.1)
            }
            Loop::Breath => {
                let heard = view.current.creature.as_ref().map_or(0.0, |creature| {
                    let head = Vec3::new(creature.position.x, 80.0, creature.position.y);
                    ear.hear(head, 190.0).0
                });
                (ambience * heard, 1.0, 1.0)
            }
            Loop::Winch => (effects * 0.7 * wound, f64::from(1.15 - 0.45 * taut), 0.08),
            Loop::Creak => {
                let tension = fight.map(|fight| fight.tension).or(snag).unwrap_or(taut);
                let danger = ((tension - 0.62) / 0.4).clamp(0.0, 1.0);
                (effects * danger, 0.8 + 0.5 * f64::from(danger), 0.08)
            }
            // Heard from everywhere, more than the little radio could.
            Loop::Omen => (
                radio * (0.3 + 0.7 * radio_gain) * on(!calm && story.hush_tick.is_none()),
                1.0,
                if hushed { 0.03 } else { 2.0 },
            ),
            // Layers come one after the other, on the bar.
            Loop::Bass => (music * on(unleashed), 1.0, 0.03),
            Loop::Drums => (music * 0.8 * on(unleashed && bar >= 2.0), 1.0, 0.03),
            Loop::Pulse => (music * 0.5 * on(unleashed && bar >= 2.0), 1.0, 0.6),
            Loop::Choir => (music * 0.5 * on(unleashed && bar >= 4.0), 1.0, 3.0),
            // Their rests are written in the file.
            Loop::Horns => (music * 0.7 * on(unleashed && bar >= 8.0), 1.0, 0.3),
        };
        let ease = if hushed { f32::min(ease, 0.12) } else { ease };
        // What has a clock starts with it, wherever it already is.
        let place = match name.clock() {
            Clock::Free => None,
            Clock::Omens(length) => omens.map(|tick| (tick, length)),
            Clock::Danger(length) => story.drop_tick.map(|tick| (tick as i64, length)),
        }
        .map(|(tick, length)| (seconds_since(tick).rem_euclid(length), length));
        let gain = gain * master * on(playing);
        let ease = if playing { ease } else { 0.3 };
        let playing = &mut sounds.loops[index];
        let next = playing.gain + (gain - playing.gain) * (dt / ease).min(1.0);
        playing.gain = if next.abs() < 1e-4 { 0.0 } else { next };
        let gain = playing.gain;
        let tween = AudioTween::linear(Duration::from_millis(40));
        let Some(handle) = &playing.instance else {
            if let Some((at, _)) = place {
                let started = audio
                    .play(playing.file.clone())
                    .looped()
                    .start_from(at)
                    .with_volume(decibels(gain))
                    .handle();
                playing.instance = Some(started);
            }
            continue;
        };
        let Some(mut instance) = instances.get_mut(handle) else {
            continue;
        };
        if let Some((at, length)) = place {
            match instance.state() {
                PlaybackState::Playing { .. } if clock.is_paused() => {
                    instance.pause(AudioTween::linear(Duration::from_millis(150)));
                }
                PlaybackState::Paused { .. } if !clock.is_paused() => {
                    instance.seek_to(at);
                    instance.resume(tween);
                }
                PlaybackState::Playing { position } => {
                    playing.until_check -= dt;
                    let late = (position - at + length / 2.0).rem_euclid(length) - length / 2.0;
                    if playing.until_check < 0.0 {
                        playing.until_check = 1.0;
                        if late.abs() > DRIFT {
                            instance.seek_to(at);
                        }
                    }
                }
                _ => {}
            }
        }
        instance.set_decibels(decibels(gain), tween);
        if (rate - playing.rate).abs() > 0.01 {
            playing.rate = rate;
            instance.set_playback_rate(rate, tween);
        }
    }
}

/// 0 at `from`, 1 at `to`.
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layers that follow a clock last what the code says, or they would drift at each turn.
    #[test]
    fn layers_have_the_length_of_their_clock() {
        for (name, file) in LOOPS {
            let (Clock::Omens(length) | Clock::Danger(length)) = name.clock() else {
                continue;
            };
            let path = format!(
                "{}/../../assets/audio/{file}.ogg",
                env!("CARGO_MANIFEST_DIR")
            );
            let bytes = std::fs::read(path).unwrap();
            // The last page of the file tells how many samples came before its end.
            let page = bytes.windows(4).rposition(|word| word == b"OggS").unwrap();
            let count = u64::from_le_bytes(bytes[page + 6..page + 14].try_into().unwrap());
            let seconds = count as f64 / 32_000.0;
            assert!((seconds - length).abs() < 0.03, "{file}: {seconds} s");
        }
    }

    #[test]
    fn every_sound_exists() {
        for name in LOOPS.iter().map(|(_, name)| *name).chain(SHOTS) {
            let root = env!("CARGO_MANIFEST_DIR");
            let path = format!("{root}/../../assets/audio/{name}.ogg");
            assert!(std::path::Path::new(&path).exists(), "{path}");
        }
    }
}
