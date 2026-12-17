//! What happens on the surface: shoals, rings, splashes, and the light underneath.

use std::f32::consts::TAU;

use bevy::prelude::*;
use sim::{Fight, Glow, Lure, Rod, SeaFrame, SimEvent, SimRng};

use crate::{
    input::LocalPlayer,
    scene::{Paints, SEA_TAG, Stage},
    shapes::{Shape, redraw},
    simulation::{Happened, View},
};

/// No detail is drawn further than this from the camera, in metres.
const FAR: f32 = 140.0;

struct Ring {
    at: Vec2,
    age: f32,
    life: f32,
    /// Final radius.
    reach: f32,
}

struct Drop {
    at: Vec3,
    velocity: Vec3,
    size: f32,
}

#[derive(Component)]
pub enum Sheet {
    /// Fish seen through the water.
    Shadows,
    Rings,
    /// The light that comes from below: neither shade nor haze hides it.
    Glow,
    /// Drops in the air.
    Spray,
}

/// Decoration only: nothing here goes back to the simulation.
#[derive(Component)]
pub struct Surface {
    rings: Vec<Ring>,
    drops: Vec<Drop>,
    random: SimRng,
    /// Seconds before the next ring of each shoal.
    rises: Vec<f32>,
    until_trail: f32,
}

pub fn spawn(stage: &mut Stage, paints: &Paints) {
    stage.commands.spawn(Surface {
        rings: Vec::new(),
        drops: Vec::new(),
        random: SimRng::new(77),
        rises: Vec::new(),
        until_trail: 0.0,
    });
    stage
        .sheet(&paints.black, Some(SEA_TAG))
        .insert(Sheet::Shadows);
    stage
        .sheet(&paints.plain, Some(SEA_TAG))
        .insert(Sheet::Rings);
    stage.sheet(&paints.lit, Some(SEA_TAG)).insert(Sheet::Glow);
    stage.sheet(&paints.plain, None).insert(Sheet::Spray);
}

impl Surface {
    fn ring(&mut self, at: Vec2, reach: f32, life: f32, delay: f32) {
        self.rings.push(Ring {
            at,
            age: -delay,
            life,
            reach,
        });
    }

    fn splash(&mut self, at: Vec3, count: u32, speed: f32) {
        for _ in 0..count {
            let angle = self.random.range(0.0, TAU);
            let out = self.random.range(0.15, 0.55) * speed;
            let up = self.random.range(0.5, 1.0) * speed;
            self.drops.push(Drop {
                at,
                velocity: Vec3::new(angle.cos() * out, up, angle.sin() * out),
                size: self.random.range(0.02, 0.06) * (0.5 + speed * 0.15),
            });
        }
        let reach = 0.5 + speed * 0.35;
        self.ring(at.xz(), reach, 1.6, 0.0);
        self.ring(at.xz(), reach * 0.65, 1.5, 0.25);
    }
}

pub fn live(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut events: MessageReader<Happened>,
    mut surfaces: Query<&mut Surface>,
) {
    let dt = time.delta_secs();
    let fraction = fixed.overstep_fraction();
    let sea = view.sea(fraction);
    let Ok(mut surface) = surfaces.single_mut() else {
        return;
    };
    let surface = &mut *surface;
    let place = |index: usize| {
        let at = view.player(index, fraction)?.rod.float()?;
        Some(Vec3::new(at.x, sea.height(at), at.y))
    };
    for Happened(event) in events.read() {
        // Players are sorted by identifier, without gaps.
        match event {
            SimEvent::FloatLanded(id) => {
                if let Some(at) = place(usize::from(id.0)) {
                    surface.splash(at, 9, 2.2);
                }
            }
            SimEvent::Nibbled(id) | SimEvent::Tugged(id) => {
                if let Some(at) = place(usize::from(id.0)) {
                    surface.ring(at.xz(), 1.5, 1.5, 0.0);
                }
            }
            SimEvent::Bit(id) => {
                if let Some(at) = place(usize::from(id.0)) {
                    surface.splash(at, 14, 3.2);
                    surface.ring(at.xz(), 3.4, 2.2, 0.1);
                }
            }
            SimEvent::Hooked(id) => {
                if let Some(at) = place(usize::from(id.0)) {
                    surface.splash(at, 26, 4.2);
                }
            }
            _ => {}
        }
    }

    // A hooked fish tears the surface; a float pulled in leaves a trail.
    surface.until_trail -= dt;
    if surface.until_trail <= 0.0 {
        surface.until_trail = 0.16;
        for index in 0..view.current.players.len() {
            let (Some(player), Some(at)) = (view.player(index, fraction), place(index)) else {
                continue;
            };
            match player.rod {
                Rod::Fighting(Fight {
                    running: true,
                    stamina,
                    ..
                }) => {
                    surface.ring(at.xz(), 1.1, 1.2, 0.0);
                    if surface.random.unit() < 0.25 + 0.3 * stamina {
                        surface.splash(at, 6, 1.8 + 1.4 * stamina);
                    }
                }
                Rod::Snagged { .. } => {
                    surface.ring(at.xz(), 1.8, 1.4, 0.0);
                    surface.splash(at, 3, 2.4);
                }
                Rod::Fighting(_) | Rod::Waiting { reeling: true, .. } => {
                    surface.ring(at.xz(), 0.6, 0.9, 0.0);
                }
                _ => {}
            }
        }
    }

    // Fish that come up to breathe betray their shoal.
    surface.rises.resize(view.current.shoals.len(), 1.0);
    for (index, shoal) in view.current.shoals.iter().enumerate() {
        surface.rises[index] -= dt;
        if surface.rises[index] > 0.0 {
            continue;
        }
        surface.rises[index] = surface.random.range(1.2, 4.5) / shoal.size;
        let (angle, out) = (
            surface.random.range(0.0, TAU),
            surface.random.range(0.0, 3.0),
        );
        let at = shoal.at + Vec2::from_angle(angle) * out;
        surface.ring(at, 2.4, 3.0, 0.0);
        surface.ring(at, 1.5, 2.8, 0.5);
    }

    for ring in &mut surface.rings {
        ring.age += dt;
    }
    surface.rings.retain(|ring| ring.age < ring.life);
    for drop in &mut surface.drops {
        drop.velocity.y -= 9.81 * dt;
        drop.at += drop.velocity * dt;
    }
    surface
        .drops
        .retain(|drop| drop.velocity.y > 0.0 || drop.at.y > sea.height(drop.at.xz()));
}

/// The surface as seen from a place.
struct Skin<'a> {
    sea: &'a SeaFrame,
    eye: Vec2,
}

impl Skin<'_> {
    /// A little above the waves: the sea is drawn with a grid, coarser from afar.
    fn on(&self, at: Vec2) -> Vec3 {
        let lift = 0.05 + 0.004 * at.distance(self.eye);
        Vec3::new(at.x, self.sea.height(at) + lift, at.y)
    }
}

/// Circle drawn with a few strokes of the pen, thinner as it fades.
fn draw_ring(shape: &mut Shape, skin: &Skin, ring: &Ring) {
    if ring.age <= 0.0 {
        return;
    }
    const SIDES: u32 = 22;
    let t = ring.age / ring.life;
    let radius = ring.reach * (1.0 - (1.0 - t) * (1.0 - t));
    // Never thinner than a pixel or two on screen.
    let distance = ring.at.distance(skin.eye);
    let width = (0.07 + 0.06 * ring.reach).max(distance * 0.007) * (1.0 - t);
    for i in 0..SIDES {
        let pressure = |i: u32| {
            let angle = TAU * (i % SIDES) as f32 / SIDES as f32;
            (0.75 + 0.6 * (angle * 2.0 + ring.at.x * 3.0).sin()).clamp(0.0, 1.0)
        };
        let corner = |i: u32, side: f32| {
            let out = Vec2::from_angle(TAU * i as f32 / SIDES as f32);
            skin.on(ring.at + out * (radius + side * width * pressure(i)))
        };
        if pressure(i) + pressure(i + 1) > 0.15 {
            shape.face_towards(
                &[
                    corner(i, -0.5),
                    corner(i, 0.5),
                    corner(i + 1, 0.5),
                    corner(i + 1, -0.5),
                ],
                Vec3::Y,
                Vec3::X,
            );
        }
    }
}

fn draw_glow(shape: &mut Shape, skin: &Skin, light: &Glow) {
    let count = ((260.0 * light.reach / 8.5) as u32).min(620);
    // Dots touch each other in the middle, once it has swollen.
    let full = ((light.reach - 10.0) / 12.0).clamp(0.0, 1.0);
    // Distance between two dots.
    let gap = light.reach * (std::f32::consts::PI / count as f32).sqrt();
    for i in 0..count {
        // Sunflower seeds: even, without rows.
        let out = (i as f32 / count as f32).sqrt();
        let at = light.at + Vec2::from_angle(i as f32 * 2.399_963) * out * light.reach;
        let size = (0.45 + 0.5 * full) * gap * (1.0 - out * out) * light.strength;
        if size < 0.03 {
            continue;
        }
        let center = skin.on(at);
        let corner = |x: f32, z: f32| center + Vec3::new(x, 0.0, z) * size;
        shape.face_towards(
            &[
                corner(1.0, 0.0),
                corner(0.0, 1.0),
                corner(-1.0, 0.0),
                corner(0.0, -1.0),
            ],
            Vec3::Y,
            Vec3::X,
        );
    }
}

/// A fish from above: a leaf and a tail.
fn draw_shadow(shape: &mut Shape, skin: &Skin, at: Vec2, ahead: Vec2, length: f32, swim: f32) {
    let side = ahead.perp();
    let point = |along: f32, across: f32| {
        // The body waves from side to side, more towards the tail.
        let sway = swim * (0.5 - along).max(0.0) * 0.28;
        skin.on(at + (ahead * along + side * (across + sway)) * length)
    };
    shape.face_towards(
        &[
            point(0.5, 0.0),
            point(0.22, 0.13),
            point(-0.1, 0.1),
            point(-0.36, 0.015),
            point(-0.36, -0.015),
            point(-0.1, -0.1),
            point(0.22, -0.13),
        ],
        Vec3::Y,
        Vec3::X,
    );
    shape.face_towards(
        &[point(-0.34, 0.0), point(-0.52, 0.11), point(-0.52, -0.11)],
        Vec3::Y,
        Vec3::X,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    time: Res<Time>,
    local: Res<LocalPlayer>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Query<&Transform, With<Camera3d>>,
    surfaces: Query<&Surface>,
    mut sheets: Query<(&Sheet, &Mesh3d, &mut Visibility)>,
) {
    let (Ok(surface), Ok(camera)) = (surfaces.single(), camera.single()) else {
        return;
    };
    let fraction = fixed.overstep_fraction();
    let sea = view.sea(fraction);
    let eye = camera.translation.xz();
    let skin = Skin { sea: &sea, eye };
    let tick = view.current.tick as f64 + f64::from(fraction);
    let seconds = time.elapsed_secs();

    for (sheet, mesh, mut visibility) in &mut sheets {
        let mut shape = Shape::default();
        match sheet {
            Sheet::Shadows => {
                for (index, shoal) in view.current.shoals.iter().enumerate() {
                    if shoal.at.distance(eye) > FAR {
                        continue;
                    }
                    // They turn around something nobody sees.
                    let count = (4.0 + 6.0 * shoal.size) as u32;
                    for i in 0..count {
                        let seed = (index as u32 * 16 + i) as f32;
                        let radius = 0.9 + 2.4 * (seed * 0.618).fract();
                        // Those that flee do not turn any more.
                        let calm = f32::from(u8::from(!shoal.fleeing));
                        let pace = 0.34 * (1.5 - radius * 0.2) * calm;
                        let angle = seed * 2.4 + seconds * pace;
                        let out = Vec2::from_angle(angle);
                        let spread = Vec2::new(radius, radius * 0.75) * (2.0 - calm);
                        let at = shoal.at + out * spread;
                        let ahead = (out.perp() * Vec2::new(1.0, 0.75) * pace * radius
                            + shoal.velocity)
                            .normalize_or(Vec2::X);
                        let length = 1.3 + 0.7 * (seed * 0.37).fract();
                        // Now and then one goes too deep to be seen.
                        let depth = (seconds * 0.23 + seed * 1.9).sin();
                        if depth > -0.55 || shoal.fleeing {
                            let swim = (seconds * (14.0 - 9.0 * calm) + seed).sin();
                            draw_shadow(&mut shape, &skin, at, ahead, length, swim);
                        }
                    }
                }
                // What is on the hook.
                for index in 0..view.current.players.len() {
                    let Some(player) = view.player(index, fraction) else {
                        continue;
                    };
                    match player.rod {
                        Rod::Fighting(fight) => {
                            let out = (fight.at - player.position.xz()).normalize_or(Vec2::Y);
                            let left = Vec2::new(out.y, -out.x);
                            let ahead = if fight.running {
                                (out + left * fight.side * 1.6).normalize()
                            } else {
                                out
                            };
                            let length = (fight.length / 100.0).max(0.45) * 1.15;
                            let swim = (seconds * if fight.running { 17.0 } else { 7.0 }).sin();
                            let at = fight.at + ahead * length * 0.3;
                            draw_shadow(&mut shape, &skin, at, ahead, length, swim);
                        }
                        // A visitor circles the bait.
                        Rod::Waiting {
                            at,
                            lure: Lure::Nibble { .. },
                            ..
                        } => {
                            let out = Vec2::from_angle(seconds * 1.7);
                            let swim = (seconds * 6.0).sin();
                            draw_shadow(&mut shape, &skin, at + out * 0.8, out.perp(), 0.7, swim);
                        }
                        _ => {}
                    }
                }
            }
            Sheet::Rings => {
                for ring in &surface.rings {
                    if ring.at.distance(eye) < FAR {
                        draw_ring(&mut shape, &skin, ring);
                    }
                }
                // Where the float would fall.
                {
                    if let Some(player) = view.player(usize::from(local.id.0), fraction)
                        && let Rod::Charging { power } = player.rod
                    {
                        let at = sim::aim(
                            &view.fishing,
                            player.position,
                            local.command.yaw,
                            power,
                            sea.height(player.position.xz()),
                        );
                        for reach in [0.9, 3.2] {
                            draw_ring(
                                &mut shape,
                                &skin,
                                &Ring {
                                    at,
                                    age: 0.3,
                                    life: 1.0,
                                    reach,
                                },
                            );
                        }
                    }
                }
            }
            Sheet::Glow => {
                // A patch of dots that breathes: never explained.
                let light = sim::glow(view.current.act, &view.current.story, tick);
                if let Some(light) = light
                    && light.at.distance(eye) < 5.0 * FAR
                {
                    draw_glow(&mut shape, &skin, &light);
                }
            }
            Sheet::Spray => {
                for drop in &surface.drops {
                    // Like the float, it keeps a legible size from afar.
                    let size = drop.size * (drop.at.distance(camera.translation) / 6.5).max(1.0);
                    shape.diamond(drop.at, size);
                }
            }
        }
        redraw(shape, mesh, &mut visibility, &mut meshes);
    }
}
