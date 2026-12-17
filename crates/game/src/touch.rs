//! Touch screens: a stick under the left thumb, and the view under the right one, with a few
//! buttons drawn in the palette. Everything ends in the same [`PlayerCommand`](sim::PlayerCommand).

use std::f32::consts::{PI, TAU};

use bevy::{
    input::touch::{TouchInput, TouchPhase},
    prelude::*,
    window::PrimaryWindow,
};
use sim::{Act, Buttons, Rod};

use crate::{
    GameState,
    config::{Action, Config, Corner, TouchConfig},
    input::{self, LocalPlayer, Zoom},
    options::Options,
    scene::SceneSystems,
    simulation::View,
    ui::{self, Fonts, Frame, Page, Tint},
};

/// Every button, in the order they are drawn.
const BUTTONS: [Action; 5] = [
    Action::Primary,
    Action::Secondary,
    Action::Interact,
    Action::Notebook,
    Action::Pause,
];

/// What a finger does, from the moment it is put down until it is lifted.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    /// Walks, from where it was put down.
    Walk { from: Vec2 },
    /// Turns the view.
    Look,
    /// Holds a button. The main one also turns the view: one aims while casting.
    Hold(Action),
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    task: Task,
    at: Vec2,
}

/// Fingers on the screen. Lengths are shares of the height of the image.
#[derive(Resource, Debug, Default)]
pub struct TouchControls {
    /// Someone plays with their fingers: buttons are shown, and words speak of them.
    pub active: bool,
    fingers: Vec<Finger>,
    /// Buttons of the moment: the others are neither drawn nor felt.
    shown: Vec<Action>,
    /// Since the last image.
    pressed: Vec<Action>,
    tapped: bool,
    turn: Vec2,
    /// Change of the distance between two fingers, as a ratio.
    pinch: f32,
    /// Paused because the screen is upright.
    upright: bool,
}

impl TouchControls {
    pub fn just_pressed(&self, action: Action) -> bool {
        self.pressed.contains(&action)
    }

    fn held(&self, action: Action) -> bool {
        (self.fingers.iter()).any(|finger| finger.task == Task::Hold(action))
    }

    fn begin_image(&mut self) {
        self.pressed.clear();
        self.tapped = false;
        self.turn = Vec2::ZERO;
        self.pinch = 1.0;
    }

    /// Distance between the two fingers that turn the view, if there are two.
    fn spread(&self) -> Option<f32> {
        let mut looking = (self.fingers.iter()).filter(|finger| finger.task == Task::Look);
        match (looking.next(), looking.next(), looking.next()) {
            (Some(a), Some(b), None) => Some(a.at.distance(b.at).max(0.01)),
            _ => None,
        }
    }

    /// `at` goes from the upper left corner, `width` is that of the image.
    fn feel(&mut self, phase: TouchPhase, id: u64, at: Vec2, width: f32, config: &TouchConfig) {
        match phase {
            TouchPhase::Started => {
                self.fingers.retain(|finger| finger.id != id);
                self.tapped = true;
                let button = self.shown.iter().copied().find(|action| {
                    (config.buttons.get(action)).is_some_and(|button| {
                        // Thumbs are not precise.
                        at.distance(button.center(width)) < button.radius * config.reach
                    })
                });
                let walking =
                    || (self.fingers.iter()).any(|finger| matches!(finger.task, Task::Walk { .. }));
                let task = match button {
                    Some(action) => {
                        self.pressed.push(action);
                        Task::Hold(action)
                    }
                    None if at.x < width * config.walk_side && !walking() => {
                        Task::Walk { from: at }
                    }
                    None => Task::Look,
                };
                self.fingers.push(Finger { id, task, at });
            }
            TouchPhase::Moved => {
                let before = self.spread();
                let Some(finger) = self.fingers.iter_mut().find(|finger| finger.id == id) else {
                    return;
                };
                let moved = at - finger.at;
                finger.at = at;
                let task = finger.task;
                match (task, before, self.spread()) {
                    (Task::Look, Some(before), Some(after)) => self.pinch *= after / before,
                    (Task::Look | Task::Hold(Action::Primary), ..) => self.turn += moved,
                    _ => {}
                }
            }
            TouchPhase::Ended | TouchPhase::Canceled => {
                self.fingers.retain(|finger| finger.id != id);
            }
        }
    }

    /// Where the stick is, and the knob.
    fn stick(&self) -> Option<(Vec2, Vec2)> {
        self.fingers.iter().find_map(|finger| match finger.task {
            Task::Walk { from } => Some((from, finger.at)),
            _ => None,
        })
    }

    /// Walk direction, `y` forward, and whether the finger is far enough to run.
    fn walk(&self, config: &TouchConfig) -> (Vec2, bool) {
        let Some((from, at)) = self.stick() else {
            return (Vec2::ZERO, false);
        };
        let push = (at - from) / config.stick;
        let length = push.length();
        if length < config.dead {
            return (Vec2::ZERO, false);
        }
        let strength = ((length - config.dead) / (1.0 - config.dead)).min(1.0);
        let direction = push / length * strength;
        (Vec2::new(direction.x, -direction.y), length > config.run)
    }
}

impl Corner {
    /// Centre of the button, from the upper left corner.
    fn center(&self, width: f32) -> Vec2 {
        Vec2::new(
            if self.right { width - self.x } else { self.x },
            if self.bottom { 1.0 - self.y } else { self.y },
        )
    }
}

#[derive(Component)]
struct Button(Action);
#[derive(Component)]
struct ButtonText(Action);
#[derive(Component)]
struct Ring;
#[derive(Component)]
struct Knob;

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        let active = (app.world().get_resource::<Options>()).is_some_and(|options| options.touch);
        app.insert_resource(TouchControls {
            active,
            ..default()
        })
        .add_systems(
            PreUpdate,
            read.after(input::InputRead)
                .run_if(in_state(GameState::Playing)),
        )
        .add_systems(
            Update,
            (choose, spawn, show)
                .chain()
                .after(SceneSystems)
                .before(ui::paint)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

fn read(
    config: Res<Config>,
    mut touches: MessageReader<TouchInput>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut controls: ResMut<TouchControls>,
    mut player: ResMut<LocalPlayer>,
    mut zoom: ResMut<Zoom>,
    mut time: ResMut<Time<Virtual>>,
) {
    let controls = &mut *controls;
    controls.begin_image();
    let Ok(window) = window.single() else {
        return;
    };
    let size = window.size();
    if size.min_element() <= 0.0 {
        return;
    }
    let settings = &config.controls.touch;
    let width = size.x / size.y;
    for touch in touches.read() {
        controls.active = true;
        controls.feel(
            touch.phase,
            touch.id,
            touch.position / size.y,
            width,
            settings,
        );
    }
    if !controls.active {
        return;
    }

    // The game is only played lying down. Turned back, it goes on by itself.
    if size.y > size.x {
        controls.upright |= !time.is_paused();
        time.pause();
    } else if controls.upright {
        controls.upright = false;
        time.unpause();
    } else if time.is_paused() {
        if controls.tapped {
            time.unpause();
            // This touch is not an action in the game.
            controls.fingers.clear();
            controls.pressed.clear();
        }
    } else if controls.just_pressed(Action::Pause) {
        controls.fingers.clear();
        time.pause();
    }
    if time.is_paused() {
        return;
    }

    let (movement, run) = controls.walk(settings);
    let command = &mut player.command;
    // A keyboard may be plugged in too.
    command.movement = (command.movement + movement).clamp_length_max(1.0);
    let turn = controls.turn * settings.look;
    command.yaw = (command.yaw - turn.x + PI).rem_euclid(TAU) - PI;
    command.pitch = (command.pitch - turn.y).clamp(-1.2, 1.2);
    for (held, button) in [
        (controls.held(Action::Primary), Buttons::PRIMARY),
        (controls.held(Action::Secondary), Buttons::SECONDARY),
        (controls.held(Action::Interact), Buttons::INTERACT),
        (run, Buttons::RUN),
    ] {
        if held {
            command.buttons.set(button, true);
        }
    }
    if controls.pinch != 1.0 {
        let (_, closest, furthest) = config.controls.zoom;
        zoom.0 = (zoom.0 / controls.pinch).clamp(closest, furthest);
    }
}

/// Only the buttons that do something now.
fn choose(
    time: Res<Time<Virtual>>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    page: Res<Page>,
    mut controls: ResMut<TouchControls>,
) {
    if !controls.active {
        return;
    }
    let mut shown = Vec::new();
    let player = view.current.players.get(usize::from(local.id.0));
    let over = view.current.story.burn_tick.is_some();
    if let Some(player) = player.filter(|_| !time.is_paused()) {
        if !page.open && !over && player.downed.is_none() {
            // Nobody begins to fish under fire, but a fight may be going on.
            if view.current.act.act < Act::Devastation
                || player.post.is_some()
                || !player.rod.is_idle()
            {
                shown.push(Action::Primary);
            }
            if matches!(player.rod, Rod::Waiting { .. }) {
                shown.push(Action::Secondary);
            }
            if ui::offer(&view, &local, &page).is_some() {
                shown.push(Action::Interact);
            }
        }
        if !over {
            shown.push(Action::Notebook);
        }
        shown.push(Action::Pause);
    }
    if controls.shown != shown {
        controls.shown = shown;
    }
}

fn spawn(
    mut commands: Commands,
    config: Res<Config>,
    assets: Res<AssetServer>,
    controls: Res<TouchControls>,
    drawn: Query<(), With<Button>>,
) {
    if !controls.active || !drawn.is_empty() {
        return;
    }
    let fonts = Fonts::load(&assets);
    let settings = &config.controls.touch;
    let vh = |share: f32| Val::Vh(share * 100.0);
    let disc = |radius: f32| Node {
        position_type: PositionType::Absolute,
        display: Display::None,
        width: vh(radius * 2.0),
        height: vh(radius * 2.0),
        border: UiRect::all(Val::Vh(0.6)),
        border_radius: BorderRadius::MAX,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };

    commands.spawn((disc(settings.stick), Ring, Frame(0), BorderColor::default()));
    commands.spawn((
        disc(settings.stick * 0.42),
        Knob,
        Tint::Back(3),
        BackgroundColor::default(),
        Frame(0),
        BorderColor::default(),
    ));
    for action in BUTTONS {
        let Some(button) = settings.buttons.get(&action) else {
            continue;
        };
        let mut node = disc(button.radius);
        let (x, y) = (vh(button.x - button.radius), vh(button.y - button.radius));
        *(if button.right {
            &mut node.right
        } else {
            &mut node.left
        }) = x;
        *(if button.bottom {
            &mut node.bottom
        } else {
            &mut node.top
        }) = y;
        commands
            .spawn((
                node,
                Button(action),
                // The notebook is closed with the button that opened it.
                GlobalZIndex(2),
                Tint::Back(3),
                BackgroundColor::default(),
                Frame(0),
                BorderColor::default(),
            ))
            .with_children(|disc| {
                disc.spawn((
                    Text::new(config.texts.touch.name(action)),
                    fonts.text(true, settings.text * 100.0),
                    TextColor::default(),
                    Tint::Text(0),
                    ButtonText(action),
                ));
            });
    }
}

#[allow(clippy::type_complexity)]
fn show(
    config: Res<Config>,
    controls: Res<TouchControls>,
    view: Res<View>,
    mut buttons: Query<(&Button, &mut Node, &mut Tint), (Without<Ring>, Without<Knob>)>,
    mut texts: Query<(&ButtonText, &mut Tint), Without<Button>>,
    mut ring: Query<&mut Node, (With<Ring>, Without<Knob>)>,
    mut knob: Query<&mut Node, (With<Knob>, Without<Ring>)>,
) {
    for (Button(action), mut node, mut tint) in &mut buttons {
        ui::display(&mut node, controls.shown.contains(action));
        // Ink under the finger.
        *tint = Tint::Back(if controls.held(*action) { 0 } else { 3 });
    }
    for (ButtonText(action), mut tint) in &mut texts {
        *tint = Tint::Text(if controls.held(*action) { 3 } else { 0 });
    }

    let stick = (controls.stick()).filter(|_| view.current.story.burn_tick.is_none());
    let radius = config.controls.touch.stick;
    let put = |node: &mut Mut<Node>, center: Option<Vec2>, radius: f32| {
        ui::display(node, center.is_some());
        if let Some(corner) = center.map(|center| (center - radius) * 100.0) {
            node.left = Val::Vh(corner.x);
            node.top = Val::Vh(corner.y);
        }
    };
    for mut node in &mut ring {
        put(&mut node, stick.map(|(from, _)| from), radius);
    }
    for mut node in &mut knob {
        let at = stick.map(|(from, at)| from + (at - from).clamp_length_max(radius));
        put(&mut node, at, radius * 0.42);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::{Ended, Moved, Started};

    const WIDTH: f32 = 2.0;

    fn settings() -> TouchConfig {
        Config::shipped().controls.touch
    }

    fn controls() -> TouchControls {
        TouchControls {
            shown: BUTTONS.to_vec(),
            ..default()
        }
    }

    #[test]
    fn left_thumb_walks_then_runs() {
        let (config, mut controls) = (settings(), controls());
        let from = Vec2::new(0.4, 0.6);
        controls.feel(Started, 1, from, WIDTH, &config);
        assert_eq!(controls.walk(&config), (Vec2::ZERO, false));
        controls.feel(Moved, 1, from - Vec2::Y * config.stick, WIDTH, &config);
        let (movement, run) = controls.walk(&config);
        assert!(movement.distance(Vec2::Y) < 1e-4 && !run, "{movement}");
        let far = from + Vec2::X * config.stick * (config.run + 0.1);
        controls.feel(Moved, 1, far, WIDTH, &config);
        let (movement, run) = controls.walk(&config);
        assert!(movement.distance(Vec2::X) < 1e-4 && run, "{movement}");
        controls.feel(Ended, 1, far, WIDTH, &config);
        assert_eq!(controls.walk(&config), (Vec2::ZERO, false));
    }

    #[test]
    fn one_aims_while_holding_the_line_and_walking() {
        let (config, mut controls) = (settings(), controls());
        let button = config.buttons[&Action::Primary].center(WIDTH);
        controls.feel(Started, 1, Vec2::new(0.3, 0.7), WIDTH, &config);
        controls.feel(Started, 2, button, WIDTH, &config);
        assert!(controls.held(Action::Primary) && controls.just_pressed(Action::Primary));
        controls.begin_image();
        // Even far from the button.
        controls.feel(Moved, 2, button - Vec2::X * 0.5, WIDTH, &config);
        assert!(controls.held(Action::Primary) && !controls.just_pressed(Action::Primary));
        assert!(controls.turn.distance(Vec2::X * -0.5) < 1e-4);
        controls.feel(Ended, 2, button, WIDTH, &config);
        assert!(!controls.held(Action::Primary) && controls.stick().is_some());
    }

    #[test]
    fn two_fingers_change_the_distance_without_turning() {
        let (config, mut controls) = (settings(), controls());
        controls.shown.clear();
        controls.begin_image();
        controls.feel(Started, 1, Vec2::new(1.4, 0.5), WIDTH, &config);
        controls.feel(Started, 2, Vec2::new(1.6, 0.5), WIDTH, &config);
        controls.feel(Moved, 2, Vec2::new(1.8, 0.5), WIDTH, &config);
        assert!((controls.pinch - 2.0).abs() < 1e-4);
        assert_eq!(controls.turn, Vec2::ZERO);
    }

    #[test]
    fn hidden_buttons_are_not_felt() {
        let (config, mut controls) = (settings(), controls());
        controls.shown.clear();
        let button = config.buttons[&Action::Primary].center(WIDTH);
        controls.feel(Started, 1, button, WIDTH, &config);
        assert!(!controls.held(Action::Primary));
    }

    /// On the narrowest screen held sideways, 16:9.
    #[test]
    fn buttons_are_apart_and_inside() {
        let config = settings();
        let width = 16.0 / 9.0;
        for (i, a) in BUTTONS.iter().enumerate() {
            let one = &config.buttons[a];
            let at = one.center(width);
            assert!(
                at.min_element() > one.radius && 1.0 - at.y > one.radius,
                "{a:?}"
            );
            assert!(width - at.x > one.radius, "{a:?}");
            for b in &BUTTONS[i + 1..] {
                let other = &config.buttons[b];
                let gap = at.distance(other.center(width)) - one.radius - other.radius;
                assert!(gap > 0.015, "{a:?} {b:?}");
            }
        }
    }

    /// From fingers to the command, through the whole system.
    #[test]
    fn fingers_command_the_player() {
        let mut app = App::new();
        app.add_message::<TouchInput>()
            .insert_resource(Config::shipped())
            .init_resource::<TouchControls>()
            .init_resource::<LocalPlayer>()
            .init_resource::<Time<Virtual>>()
            .insert_resource(Zoom(1.0))
            .add_systems(Update, read);
        let mut window = Window::default();
        window.resolution.set(800.0, 400.0);
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let finger = |app: &mut App, phase, id, x, y| {
            // The keyboard says nothing.
            app.world_mut()
                .resource_mut::<LocalPlayer>()
                .command
                .movement = Vec2::ZERO;
            app.world_mut().write_message(TouchInput {
                phase,
                position: Vec2::new(x, y),
                window,
                force: None,
                id,
            });
            app.update();
        };
        let paused = |app: &App| app.world().resource::<Time<Virtual>>().is_paused();

        finger(&mut app, Started, 1, 150.0, 250.0);
        finger(&mut app, Moved, 1, 150.0, 100.0);
        let command = app.world().resource::<LocalPlayer>().command;
        assert!(command.movement.distance(Vec2::Y) < 1e-4);
        assert!(command.buttons.contains(Buttons::RUN));
        finger(&mut app, Started, 2, 600.0, 100.0);
        finger(&mut app, Moved, 2, 700.0, 100.0);
        let command = app.world().resource::<LocalPlayer>().command;
        // To the right, as with the mouse.
        assert!(command.yaw < -0.1 && command.movement.y > 0.9);

        // Upright, the game waits; then it goes on by itself.
        let turn = |app: &mut App, width, height| {
            let mut window = app.world_mut().get_mut::<Window>(window).unwrap();
            window.resolution.set(width, height);
            app.update();
        };
        turn(&mut app, 400.0, 800.0);
        assert!(paused(&app));
        turn(&mut app, 800.0, 400.0);
        assert!(!paused(&app));

        // The button stops, any touch resumes.
        app.world_mut().resource_mut::<TouchControls>().shown = vec![Action::Pause];
        let pause = settings().buttons[&Action::Pause].center(WIDTH) * 400.0;
        finger(&mut app, Started, 3, pause.x, pause.y);
        assert!(paused(&app));
        finger(&mut app, Ended, 3, pause.x, pause.y);
        assert!(paused(&app));
        finger(&mut app, Started, 4, 400.0, 200.0);
        assert!(!paused(&app));
    }
}
