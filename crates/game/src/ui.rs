//! Words on screen: few, small, in the four colours of the palette.

use std::collections::BTreeMap;

use bevy::prelude::*;
use render_ink::InkPalette;
use sim::{Act, Cable, Catch, Cause, Lure, Offer, Rod, SimEvent, Species, TICK_SECONDS};

use crate::{
    GameState,
    config::{Action, Config},
    fish,
    input::LocalPlayer,
    options::Options,
    scene::SceneSystems,
    simulation::{Happened, SimulationStart, View},
    touch::TouchControls,
};

/// Times a reminder is shown before being considered known.
const LEARNT: u32 = 2;
/// Seconds an explanation stays after losing a fish.
const REGRET: f32 = 4.5;
/// Seconds the way to go is shown.
const WAY: f32 = 12.0;
/// Share of the image closed by ink during the last shot, at the top and at the bottom.
/// First while it burns, then around the title.
const BANDS: (f32, f32) = (0.30, 0.44);
/// Title, then each line of the credits, after the end. In seconds.
const ENDING: (f32, f32, f32) = (2.5, 4.0, 4.0);
/// Seconds before ink closes over everything but the title.
const CURTAIN: f32 = 21.0;
/// A great wave is announced when it is closer than this, in seconds, and higher, in metres.
const WAVE: (f32, f32) = (2.6, 1.2);

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>()
            .init_resource::<Memory>()
            .add_systems(OnEnter(GameState::Playing), spawn.after(SimulationStart))
            .add_systems(
                Update,
                (
                    learn,
                    turn_page,
                    (
                        show_offer,
                        show_message,
                        show_catch,
                        show_gauge,
                        show_pause,
                        close_shutter,
                        show_sight,
                        show_end,
                        write_page,
                    ),
                    paint,
                )
                    .chain()
                    .after(SceneSystems)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

/// Whether the notebook is open.
#[derive(Resource, Default)]
pub struct Page {
    pub open: bool,
}

/// Seconds without moving the bait before the reminder: while learning, then later.
const STILL: (f32, f32) = (4.0, 8.0);

/// What the player already knows how to do, and the latest disappointment.
#[derive(Resource, Default)]
struct Memory {
    cast: u32,
    tugged: u32,
    /// Seconds since the bait last moved.
    still: f32,
    struck: u32,
    caught: u32,
    read: bool,
    regret: Option<(Regret, f32)>,
    /// Seconds during which the way to go is still said.
    way: f32,
}

#[derive(Clone, Copy)]
enum Regret {
    Broke,
    Unhooked,
    Missed,
    Spooked,
    Lost(Cause),
    Cable,
}

/// Colour of the palette, as an index: ink, shadow, main, light.
#[derive(Component, Clone, Copy)]
pub enum Tint {
    Text(usize),
    Back(usize),
    Picture(usize),
}

/// Colour of the border.
#[derive(Component, Clone, Copy)]
pub struct Frame(pub usize);

#[derive(Component)]
struct OfferBox;
#[derive(Component)]
struct OfferKey;
#[derive(Component)]
struct OfferText;
#[derive(Component)]
struct HintBox;
#[derive(Component)]
struct HintKey;
#[derive(Component)]
struct HintText;
#[derive(Component)]
struct CatchBox;
#[derive(Component)]
struct CatchName;
#[derive(Component)]
struct CatchLength;
#[derive(Component)]
struct CatchNote;
#[derive(Component)]
struct GaugeBox;
#[derive(Component)]
struct GaugeFill;
#[derive(Component)]
struct PauseBox;
/// Where the harpoon goes.
#[derive(Component)]
struct Sight;
/// Line of the end: the title, then the credits. Seconds between which it is seen.
#[derive(Component)]
struct Ending(f32, f32);
/// Ink that closes over the image, from above or from below.
#[derive(Component)]
struct Shutter;
#[derive(Component)]
struct PageBox;
#[derive(Component)]
struct Entry(Species, EntryPart);

#[derive(Clone, Copy, PartialEq)]
enum EntryPart {
    Picture,
    Name,
    Record,
}

pub struct Fonts {
    regular: Handle<Font>,
    bold: Handle<Font>,
}

impl Fonts {
    pub fn load(assets: &AssetServer) -> Self {
        Self {
            regular: assets.load("fonts/Cantarell-Regular.otf"),
            bold: assets.load("fonts/Cantarell-Bold.otf"),
        }
    }

    /// Sizes follow the height of the window, as the drawing does.
    pub fn text(&self, bold: bool, size: f32) -> TextFont {
        TextFont {
            font: if bold { &self.bold } else { &self.regular }.clone().into(),
            font_size: FontSize::Vh(size),
            ..default()
        }
    }
}

fn hidden(node: Node) -> Node {
    Node {
        display: Display::None,
        ..node
    }
}

/// Paper label with an inked edge.
fn paper() -> impl Bundle {
    (Tint::Back(3), BackgroundColor::default())
}

fn spawn(
    mut commands: Commands,
    config: Res<Config>,
    touch: Res<TouchControls>,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    let fonts = Fonts::load(&assets);
    let scale = if touch.active {
        config.ui.touch_scale
    } else {
        config.ui.scale
    };
    let vh = |value: f32| Val::Vh(value * scale);
    // What already fills the image grows less.
    let wide = scale.min(config.ui.widest_scale.max(config.ui.scale));
    let wide_vh = |value: f32| Val::Vh(value * wide);
    let sized = |bold: bool, size: f32, tint: usize, scale: f32| {
        (
            Text::default(),
            fonts.text(bold, size * scale),
            TextColor::default(),
            Tint::Text(tint),
        )
    };
    let text = |bold, size, tint| sized(bold, size, tint, scale);
    let wide_text = |bold, size, tint| sized(bold, size, tint, wide);
    let key_cap = || {
        (
            Node {
                padding: UiRect::axes(vh(0.9), vh(0.25)),
                ..default()
            },
            Tint::Back(0),
            BackgroundColor::default(),
        )
    };

    // Edge of the image: what can be done here, then how to do it.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            // Thumbs hide the bottom of a touch screen.
            top: if touch.active { vh(2.5) } else { Val::Auto },
            bottom: if touch.active { Val::Auto } else { vh(5.0) },
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: vh(1.2),
            ..default()
        })
        .with_children(|column| {
            let label = || {
                (
                    hidden(Node {
                        align_items: AlignItems::Center,
                        column_gap: vh(1.2),
                        padding: UiRect::new(vh(0.7), vh(1.2), vh(0.6), vh(0.6)),
                        border: UiRect::all(vh(0.25)),
                        ..default()
                    }),
                    paper(),
                    Frame(0),
                    BorderColor::default(),
                )
            };
            column.spawn((label(), HintBox)).with_children(|row| {
                row.spawn(key_cap()).with_children(|cap| {
                    cap.spawn((text(true, 1.9, 3), HintKey));
                });
                row.spawn((text(false, 2.1, 0), HintText));
            });
            column.spawn((label(), OfferBox)).with_children(|row| {
                row.spawn(key_cap()).with_children(|cap| {
                    cap.spawn((text(true, 1.9, 3), OfferKey));
                });
                row.spawn((text(true, 2.1, 0), OfferText));
            });
            column
                .spawn((
                    hidden(Node {
                        width: vh(34.0),
                        height: vh(1.4),
                        border: UiRect::all(vh(0.25)),
                        ..default()
                    }),
                    GaugeBox,
                    Tint::Back(3),
                    BackgroundColor::default(),
                    Frame(0),
                    BorderColor::default(),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        Node {
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        GaugeFill,
                        Tint::Back(1),
                        BackgroundColor::default(),
                    ));
                });
        });

    // The catch, beside the fish held up.
    commands
        .spawn((
            hidden(Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(61.0),
                // Under the buttons of a touch screen.
                top: Val::Percent(if touch.active { 25.0 } else { 16.0 }),
                max_width: vh(58.0),
                flex_direction: FlexDirection::Column,
                row_gap: vh(0.3),
                padding: UiRect::axes(vh(2.4), vh(1.6)),
                border: UiRect::new(vh(0.8), vh(0.25), vh(0.25), vh(0.25)),
                ..default()
            }),
            CatchBox,
            paper(),
            Frame(0),
            BorderColor::default(),
        ))
        .with_children(|card| {
            card.spawn((text(true, 4.6, 0), CatchName));
            card.spawn((text(true, 2.6, 1), CatchLength));
            card.spawn((text(false, 2.1, 0), CatchNote));
        });

    commands
        .spawn((
            hidden(Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            }),
            Sight,
        ))
        .with_children(|center| {
            // Ink around light: seen on the sky and on the creature.
            for (size, edge, slot) in [
                (4.4, 0.75, 0),
                (4.0, 0.35, 3),
                (0.9, 0.45, 0),
                (0.5, 0.25, 3),
            ] {
                center.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: vh(size),
                        height: vh(size),
                        border: UiRect::all(vh(edge)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    Frame(slot),
                    BorderColor::default(),
                ));
            }
        });

    // Light on the ink of the bands, above and below the last image.
    let lines = std::iter::once((&config.texts.title, true, ENDING.0, f32::MAX)).chain(
        (config.texts.credits.iter().enumerate()).map(|(i, line)| {
            let from = ENDING.0 + ENDING.1 + ENDING.2 * i as f32;
            (line, false, from, from + ENDING.2 - 0.5)
        }),
    );
    for (line, bold, from, until) in lines {
        let (top, bottom) = if bold {
            (Val::ZERO, Val::Auto)
        } else {
            (Val::Auto, Val::ZERO)
        };
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(50.5 * ease(BANDS.1)),
                    top,
                    bottom,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                GlobalZIndex(1),
            ))
            .with_children(|band| {
                let size = if bold { 11.0 } else { 3.4 };
                let mut words = band.spawn((wide_text(bold, size, 3), Ending(from, until)));
                words.insert((Text::new(line), Visibility::Hidden));
            });
    }

    for (top, bottom) in [(Val::ZERO, Val::Auto), (Val::Auto, Val::ZERO)] {
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                top,
                bottom,
                width: Val::Percent(100.0),
                height: Val::ZERO,
                ..default()
            },
            // Under every text.
            GlobalZIndex(-1),
            Shutter,
            Tint::Back(0),
            BackgroundColor::default(),
        ));
    }

    commands
        .spawn((
            hidden(Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(40.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            }),
            PauseBox,
        ))
        .with_children(|center| {
            center
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(vh(4.0), vh(2.4)),
                        ..default()
                    },
                    paper(),
                ))
                .with_children(|card| {
                    let mut title = card.spawn(text(true, 5.0, 0));
                    title.insert(Text::new(&config.texts.paused));
                    let mut line = card.spawn(text(false, 2.1, 1));
                    line.insert(Text::new(if touch.active {
                        &config.texts.touch.resume
                    } else {
                        &config.texts.resume
                    }));
                });
        });

    commands
        .spawn((
            hidden(Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            }),
            PageBox,
        ))
        .with_children(|center| {
            center
                .spawn((
                    Node {
                        width: wide_vh(112.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(wide_vh(4.0)),
                        row_gap: wide_vh(2.0),
                        border: UiRect::all(wide_vh(0.35)),
                        ..default()
                    },
                    paper(),
                    Frame(0),
                    BorderColor::default(),
                ))
                .with_children(|page| {
                    let mut title = page.spawn(wide_text(true, 4.2, 0));
                    title.insert(Text::new(&config.texts.notebook));
                    if touch.active {
                        // Away from the button of the corner.
                        title.insert(Node {
                            align_self: AlignSelf::Center,
                            ..default()
                        });
                    }
                    page.spawn(Node {
                        display: Display::Grid,
                        grid_template_columns: RepeatedGridTrack::flex(2, 1.0),
                        column_gap: wide_vh(5.0),
                        row_gap: wide_vh(2.2),
                        ..default()
                    })
                    .with_children(|grid| {
                        for species in Species::ALL {
                            grid.spawn(Node {
                                align_items: AlignItems::Center,
                                column_gap: wide_vh(2.0),
                                ..default()
                            })
                            .with_children(|row| {
                                row.spawn((
                                    Node {
                                        width: wide_vh(27.0),
                                        height: wide_vh(11.0),
                                        flex_shrink: 0.0,
                                        ..default()
                                    },
                                    ImageNode::new(images.add(fish::drawing(species))),
                                    Tint::Picture(0),
                                    Entry(species, EntryPart::Picture),
                                ));
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    ..default()
                                })
                                .with_children(|lines| {
                                    lines.spawn((
                                        wide_text(true, 2.6, 0),
                                        Entry(species, EntryPart::Name),
                                    ));
                                    lines.spawn((
                                        wide_text(false, 1.9, 1),
                                        Entry(species, EntryPart::Record),
                                    ));
                                });
                            });
                        }
                    });
                });
        });
}

fn color(palette: &InkPalette, slot: usize) -> Color {
    LinearRgba::from_vec4(palette.shown().slots[slot.min(3)]).into()
}

/// The interface follows the palette of the scene.
pub fn paint(
    palette: Res<InkPalette>,
    mut texts: Query<(&Tint, &mut TextColor)>,
    mut backs: Query<(&Tint, &mut BackgroundColor)>,
    mut frames: Query<(&Frame, &mut BorderColor)>,
    mut pictures: Query<(&Tint, &mut ImageNode)>,
) {
    for (tint, mut text) in &mut texts {
        if let Tint::Text(slot) = tint {
            text.set_if_neq(TextColor(color(&palette, *slot)));
        }
    }
    for (tint, mut back) in &mut backs {
        if let Tint::Back(slot) = tint {
            back.set_if_neq(BackgroundColor(color(&palette, *slot)));
        }
    }
    for (Frame(slot), mut frame) in &mut frames {
        frame.set_if_neq(BorderColor::all(color(&palette, *slot)));
    }
    for (tint, mut picture) in &mut pictures {
        if let Tint::Picture(slot) = tint {
            let color = color(&palette, *slot);
            if picture.color != color {
                picture.color = color;
            }
        }
    }
}

fn learn(
    time: Res<Time>,
    local: Res<LocalPlayer>,
    mut events: MessageReader<Happened>,
    mut memory: ResMut<Memory>,
) {
    memory.still += time.delta_secs();
    memory.way -= time.delta_secs();
    if let Some((_, left)) = &mut memory.regret {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            memory.regret = None;
        }
    }
    for Happened(event) in events.read() {
        let regret = match event {
            SimEvent::LineBroke(id) if *id == local.id => Regret::Broke,
            SimEvent::Unhooked(id) if *id == local.id => Regret::Unhooked,
            SimEvent::MissedBite(id) if *id == local.id => Regret::Missed,
            SimEvent::Spooked(id) if *id == local.id => Regret::Spooked,
            SimEvent::Downed(id, cause) if *id == local.id => Regret::Lost(*cause),
            SimEvent::CableBroke(_) => Regret::Cable,
            SimEvent::ActStarted(Act::Devastation | Act::Counterattack) | SimEvent::Anchored(_) => {
                memory.way = WAY;
                continue;
            }
            SimEvent::FloatLanded(id) if *id == local.id => {
                memory.cast += 1;
                memory.still = 0.0;
                continue;
            }
            SimEvent::Tugged(id) if *id == local.id => {
                memory.tugged += 1;
                memory.still = 0.0;
                continue;
            }
            SimEvent::Hooked(id) if *id == local.id => {
                memory.struck += 1;
                continue;
            }
            SimEvent::Caught { player, .. } if *player == local.id => {
                memory.caught += 1;
                continue;
            }
            _ => continue,
        };
        memory.regret = Some((regret, REGRET));
    }
}

fn turn_page(
    config: Res<Config>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touch: Res<TouchControls>,
    options: Res<Options>,
    mut memory: ResMut<Memory>,
    mut page: ResMut<Page>,
) {
    if config.just_pressed(Action::Notebook, &keys, &mouse) || touch.just_pressed(Action::Notebook)
    {
        page.open = !page.open;
        memory.read = true;
    }
    if options.notebook {
        page.open = true;
    }
}

pub fn display(node: &mut Mut<Node>, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

fn write(text: &mut Mut<Text>, value: &str) {
    if text.0 != value {
        text.0 = value.to_owned();
    }
}

/// What can be done here, if it is worth saying.
pub fn offer(view: &View, local: &LocalPlayer, page: &Page) -> Option<Offer> {
    let player = view.current.players.get(usize::from(local.id.0));
    // Nobody reads while waiting for the float to go down.
    player
        .filter(|player| player.rod.is_idle() || player.rod.float().is_some())
        .and_then(|player| player.offer)
        .filter(|_| !page.open)
        // No words while it rises.
        .filter(|_| {
            view.current.act.act != sim::Act::Emergence || view.current.story.drop_tick.is_some()
        })
        // Nobody sits down for a coffee under fire.
        .filter(|offer| {
            view.current.act.act < Act::Devastation
                || matches!(offer, Offer::Board(_) | Offer::Land | Offer::Winch(_))
        })
        // Walking is enough.
        .filter(|offer| *offer != Offer::Leave)
        .filter(|_| view.current.story.burn_tick.is_none())
        // Walking is enough to get up: no need to repeat it all along.
        .filter(|offer| player.is_some_and(|p| *offer != Offer::Stand || p.rod.is_idle()))
}

#[allow(clippy::too_many_arguments)]
fn show_offer(
    config: Res<Config>,
    local: Res<LocalPlayer>,
    touch: Res<TouchControls>,
    view: Res<View>,
    page: Res<Page>,
    mut boxes: Query<&mut Node, With<OfferBox>>,
    mut keys: Query<&mut Text, (With<OfferKey>, Without<OfferText>)>,
    mut texts: Query<&mut Text, (With<OfferText>, Without<OfferKey>)>,
) {
    let offer = offer(&view, &local, &page);
    for mut node in &mut boxes {
        display(&mut node, offer.is_some());
    }
    if let Some(offer) = offer {
        for mut text in &mut keys {
            write(&mut text, &config.label(Action::Interact, touch.active));
        }
        for mut text in &mut texts {
            write(&mut text, config.texts.offer(offer));
        }
    }
}

/// A disappointment, or a reminder of what to do now.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show_message(
    config: Res<Config>,
    local: Res<LocalPlayer>,
    view: Res<View>,
    page: Res<Page>,
    touch: Res<TouchControls>,
    memory: Res<Memory>,
    obstacles: Res<crate::scene::Obstacles>,
    mut boxes: Query<&mut Node, With<HintBox>>,
    mut keys: Query<(&mut Text, &ChildOf), (With<HintKey>, Without<HintText>)>,
    mut caps: Query<&mut Node, Without<HintBox>>,
    mut texts: Query<&mut Text, (With<HintText>, Without<HintKey>)>,
) {
    let texts_of = &config.texts;
    let hints = &texts_of.hints;
    let player = view.current.players.get(usize::from(local.id.0));
    let regret = memory.regret.map(|(regret, _)| match regret {
        Regret::Broke => &texts_of.lost.broke,
        Regret::Unhooked => &texts_of.lost.unhooked,
        Regret::Missed => &texts_of.lost.missed,
        Regret::Spooked => &texts_of.lost.spooked,
        Regret::Cable => &texts_of.lost.cable,
        Regret::Lost(Cause::Burned) => &texts_of.lost.burned,
        Regret::Lost(Cause::Crushed) => &texts_of.lost.crushed,
        Regret::Lost(Cause::Swept) => &texts_of.lost.swept,
        Regret::Lost(Cause::Capsized) => &texts_of.lost.capsized,
    });
    let hint = || -> Option<(Option<Action>, &String)> {
        let player = player?;
        let act = view.current.act.act;
        if act == Act::Exit {
            return (view.current.story.burn_tick.is_none()).then_some((None, &hints.away));
        }
        if act >= Act::Devastation && player.downed.is_none() {
            if let Some(post) = player.post {
                return Some(winding(&config, &view, player, post));
            }
            let at = player.position.xz();
            let aboard = player.aboard.is_some();
            // What stays under the feet is no danger.
            let height = if aboard {
                WAVE.1
            } else {
                WAVE.1.max(player.position.y - 0.3)
            };
            let coming = (view.current.sea).next_wave(view.current.tick, at, height);
            // High above the water, nothing passes.
            let low = player.position.y < 3.5;
            if low && coming.is_some_and(|seconds| seconds < WAVE.0) {
                let text = if aboard { &hints.face } else { &hints.hold };
                return Some((None, text));
            }
            if act == Act::Devastation {
                return (memory.way > 0.0).then_some((None, &hints.lighthouse));
            }
            let riposte = &view.current.riposte;
            let next = riposte.next()?;
            if riposte.winches[next].gunner.is_some() {
                return None;
            }
            if riposte.is_hooked() {
                return Some((None, &hints.back));
            }
            return (memory.way > 0.0).then_some((None, &hints.winches[next]));
        }
        // Later, the world speaks for itself.
        let calm = view.current.act.act == sim::Act::Calm;
        match player.rod {
            Rod::Fighting(_) => {}
            _ if !calm => return None,
            _ => {}
        }
        match player.rod {
            Rod::Idle if memory.cast < LEARNT => {
                // Only where there is water to cast to.
                let look = local.command.yaw;
                let ahead = Vec2::new(-look.sin(), -look.cos()) * 14.0;
                let water = obstacles.0.is_water(player.position.xz() + ahead, 0.0);
                (water
                    && player
                        .aboard
                        .is_none_or(|aboard| aboard.seat != 0 || is_still(&view)))
                .then_some((Some(Action::Primary), &hints.cast))
            }
            Rod::Idle if memory.caught > 0 && !memory.read => {
                Some((Some(Action::Notebook), &hints.notebook))
            }
            Rod::Waiting {
                lure: Lure::Nibble { .. },
                ..
            } if memory.struck < LEARNT => Some((None, &hints.nibble)),
            Rod::Waiting {
                lure: Lure::Bite { .. },
                ..
            } if memory.struck < LEARNT => Some((Some(Action::Primary), &hints.bite)),
            Rod::Waiting {
                at,
                lure: Lure::Quiet { age, .. },
                ..
            } if age > 1.0
                && view
                    .current
                    .shoals
                    .iter()
                    .all(|shoal| shoal.interest(at) == 0.0) =>
            {
                Some((Some(Action::Primary), &hints.empty))
            }
            // Never forgotten: nothing else tells that the bait can be moved.
            Rod::Waiting {
                lure: Lure::Quiet { .. },
                reeling: false,
                ..
            } if memory.still
                > if memory.tugged < LEARNT {
                    STILL.0
                } else {
                    STILL.1
                } =>
            {
                Some((Some(Action::Secondary), &hints.tug))
            }
            // Told before the bite: there is no time to read when it comes.
            Rod::Waiting {
                lure: Lure::Quiet { .. },
                ..
            } if memory.struck < LEARNT => Some((Some(Action::Primary), &hints.strike)),
            Rod::Fighting(fight) if fight.strain > 0.0 => {
                Some((Some(Action::Primary), &hints.release))
            }
            Rod::Fighting(fight) if fight.slack > 1.0 => {
                Some((Some(Action::Primary), &hints.slack))
            }
            Rod::Fighting(fight) if memory.caught < LEARNT => {
                if fight.running && fight.tension > 0.5 {
                    let lean = if touch.active {
                        &texts_of.touch.lean
                    } else {
                        &hints.lean
                    };
                    Some((None, lean))
                } else {
                    Some((Some(Action::Primary), &hints.reel))
                }
            }
            _ => None,
        }
    };
    let shown = match regret {
        _ if page.open => None,
        Some(text) => Some((None, text)),
        None if config.ui.hints => hint(),
        None => None,
    };
    for mut node in &mut boxes {
        display(&mut node, shown.is_some());
    }
    let Some((action, sentence)) = shown else {
        return;
    };
    for (mut text, cap) in &mut keys {
        if let Some(action) = action {
            write(&mut text, &config.label(action, touch.active));
        }
        if let Ok(mut node) = caps.get_mut(cap.parent()) {
            display(&mut node, action.is_some());
        }
    }
    for mut text in &mut texts {
        write(&mut text, sentence);
    }
}

/// What to do with a harpoon winch now.
fn winding<'a>(
    config: &'a Config,
    view: &View,
    player: &sim::PlayerState,
    post: u8,
) -> (Option<Action>, &'a String) {
    let hints = &config.texts.hints;
    match view.current.riposte.winches[usize::from(post)].cable {
        Cable::Hooked {
            pulling,
            winding,
            strain,
            ..
        } => {
            if strain > 0.0 && winding {
                (Some(Action::Primary), &hints.cable)
            } else if pulling {
                (None, &hints.give)
            } else {
                (Some(Action::Primary), &hints.wind)
            }
        }
        _ => {
            let near = (view.current.creature.as_ref()).is_none_or(|creature| {
                creature.trunk().distance(player.position) < config.sim.riposte.range
            });
            if near {
                (Some(Action::Primary), &hints.harpoon)
            } else {
                (None, &hints.far)
            }
        }
    }
}

fn show_sight(local: Res<LocalPlayer>, view: Res<View>, mut sights: Query<&mut Node, With<Sight>>) {
    let loaded = (view.current.players.get(usize::from(local.id.0)))
        .and_then(|player| player.post)
        .is_some_and(|post| {
            view.current.riposte.winches[usize::from(post)].is_loaded(view.current.tick)
        });
    for mut node in &mut sights {
        display(&mut node, loaded);
    }
}

/// Title and credits, once the sea is closed again.
fn show_end(view: Res<View>, mut lines: Query<(&Ending, &mut Visibility)>) {
    let Some(over) = view.current.story.over_tick else {
        return;
    };
    let since = (view.current.tick - over) as f32 * TICK_SECONDS;
    for (Ending(from, until), mut visibility) in &mut lines {
        visibility.set_if_neq(if (*from..*until).contains(&since) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// What happens to the body is not shown. The last shot is framed like a film.
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn close_shutter(
    time: Res<Time>,
    local: Res<LocalPlayer>,
    view: Res<View>,
    mut closed: Local<f32>,
    mut shutters: Query<&mut Node, With<Shutter>>,
) {
    let down = (view.current.players.get(usize::from(local.id.0)))
        .is_some_and(|player| player.downed.is_some());
    let story = &view.current.story;
    let over = (story.over_tick).map(|over| (view.current.tick - over) as f32 * TICK_SECONDS);
    let (wanted, seconds) = match (down, over) {
        (true, _) => (1.0, 0.45),
        (_, Some(since)) if since > CURTAIN => (1.0, 8.0),
        (_, Some(_)) => (BANDS.1, 12.0),
        _ if story.burn_tick.is_some() => (BANDS.0, 1.2),
        _ => (0.0, 0.6),
    };
    let step = time.delta_secs() / seconds;
    *closed += (wanted - *closed).clamp(-step, step);
    let height = Val::Percent(50.5 * ease(*closed));
    for mut node in &mut shutters {
        if node.height != height {
            node.height = height;
        }
    }
}

fn is_still(view: &View) -> bool {
    view.current
        .boats
        .iter()
        .all(|boat| boat.velocity.length() < 1.0)
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show_catch(
    config: Res<Config>,
    local: Res<LocalPlayer>,
    view: Res<View>,
    page: Res<Page>,
    mut boxes: Query<&mut Node, With<CatchBox>>,
    mut names: Query<&mut Text, (With<CatchName>, Without<CatchLength>, Without<CatchNote>)>,
    mut lengths: Query<&mut Text, (With<CatchLength>, Without<CatchName>, Without<CatchNote>)>,
    mut notes: Query<&mut Text, (With<CatchNote>, Without<CatchName>, Without<CatchLength>)>,
) {
    let catch =
        (view.current.players.get(usize::from(local.id.0))).and_then(|player| match player.rod {
            Rod::Showing {
                species, length, ..
            } => Some((species, length)),
            _ => None,
        });
    for mut node in &mut boxes {
        display(&mut node, catch.is_some() && !page.open);
    }
    let Some((species, length)) = catch else {
        return;
    };
    let Some(words) = config.texts.species.get(&species) else {
        return;
    };
    for mut text in &mut names {
        write(&mut text, &words.name);
    }
    for mut text in &mut lengths {
        write(
            &mut text,
            &format!("{length:.0} {}", config.texts.centimetres),
        );
    }
    for mut text in &mut notes {
        write(&mut text, &words.note);
    }
}

fn show_gauge(
    config: Res<Config>,
    local: Res<LocalPlayer>,
    view: Res<View>,
    mut boxes: Query<&mut Node, (With<GaugeBox>, Without<GaugeFill>)>,
    mut fills: Query<(&mut Node, &mut Tint, &mut BackgroundColor), With<GaugeFill>>,
    palette: Res<InkPalette>,
) {
    let tension = (view.current.players.get(usize::from(local.id.0)))
        .filter(|_| config.ui.tension_gauge)
        .and_then(|player| match player.rod {
            Rod::Fighting(fight) => Some(fight.tension),
            _ => None,
        });
    for mut node in &mut boxes {
        display(&mut node, tension.is_some());
    }
    if let Some(tension) = tension {
        for (mut node, mut tint, mut back) in &mut fills {
            node.width = Val::Percent((tension * 90.0).clamp(0.0, 100.0));
            // Ink when the line is about to give way.
            let slot = if tension > 0.85 { 0 } else { 1 };
            *tint = Tint::Back(slot);
            back.set_if_neq(BackgroundColor(color(&palette, slot)));
        }
    }
}

fn show_pause(time: Res<Time<Virtual>>, mut boxes: Query<&mut Node, With<PauseBox>>) {
    for mut node in &mut boxes {
        display(&mut node, time.is_paused());
    }
}

fn write_page(
    config: Res<Config>,
    page: Res<Page>,
    view: Res<View>,
    mut boxes: Query<&mut Node, With<PageBox>>,
    mut entries: Query<(&Entry, &mut Tint, Option<&mut Text>, Option<&mut ImageNode>)>,
    palette: Res<InkPalette>,
) {
    for mut node in &mut boxes {
        display(&mut node, page.open);
    }
    if !page.open {
        return;
    }
    let texts = &config.texts;
    let mut caught: BTreeMap<Species, (u32, f32)> = BTreeMap::new();
    for Catch {
        species, length, ..
    } in &view.current.notebook
    {
        let entry = caught.entry(*species).or_default();
        entry.0 += 1;
        entry.1 = entry.1.max(*length);
    }
    for (Entry(species, part), mut tint, text, picture) in &mut entries {
        let known = caught.get(species);
        if let Some(mut text) = text {
            let value = match (part, known, texts.species.get(species)) {
                (EntryPart::Name, Some(_), Some(words)) => words.name.clone(),
                (EntryPart::Name, ..) => texts.unknown.clone(),
                (_, Some((count, length)), _) => {
                    let noun = if *count > 1 {
                        &texts.caught
                    } else {
                        &texts.caught_one
                    };
                    format!(
                        "{count} {noun}, {} {length:.0} {}",
                        texts.largest, texts.centimetres
                    )
                }
                _ => String::new(),
            };
            write(&mut text, &value);
        }
        // Species still to be met are only a pale shape.
        if let Some(mut picture) = picture {
            let slot = if known.is_some() { 0 } else { 2 };
            *tint = Tint::Picture(slot);
            let color = color(&palette, slot);
            if picture.color != color {
                picture.color = color;
            }
        }
    }
}
