//! Height of the sea: a pure function of the tick and of past events.
//!
//! [`SeaFrame`] is the sea at one instant. `render_ink/src/waves.wesl` evaluates the same numbers
//! with the same formulas, and a test of the `game` crate compares both.

use bevy_ecs::prelude::Resource;
use bevy_math::{Vec2, Vec3, Vec4, ops};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

use crate::{SeaConfig, TICK_RATE};

pub const MAX_WAVES: usize = 6;
pub const MAX_SHOCKS: usize = 8;
/// Half width of the crest of a shock wave, in metres.
const SHOCK_WIDTH: f32 = 16.0;
/// Distance at which a shock wave has lost half of its height, in metres.
const SHOCK_REACH: f32 = 250.0;
/// Radius at which a shock wave is forgotten, in metres.
const SHOCK_END: f32 = 1500.0;
const GRAVITY: f64 = 9.81;

/// Ring of water leaving a point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shock {
    pub origin: Vec2,
    pub start_tick: u64,
    /// Height at the origin, in metres.
    pub amplitude: f32,
    /// m/s
    pub speed: f32,
}

/// What the sea remembers.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SeaState {
    /// Mean level, in metres. Goes down when the sea withdraws.
    pub level: f32,
    /// Oldest first, at most [`MAX_SHOCKS`].
    pub shocks: Vec<Shock>,
}

impl SeaState {
    /// Adds a shock wave; the oldest gives way when there are too many.
    pub fn strike(&mut self, shock: Shock) {
        if self.shocks.len() >= MAX_SHOCKS {
            self.shocks.remove(0);
        }
        self.shocks.push(shock);
    }

    /// Seconds before the next great wave passes here, for those still higher than `height`.
    pub fn next_wave(&self, tick: u64, at: Vec2, height: f32) -> Option<f32> {
        (self.shocks.iter())
            .filter(|shock| {
                let distance = at.distance(shock.origin);
                shore(at) * shock.amplitude / (1.0 + distance / SHOCK_REACH) > height
            })
            .map(|shock| {
                let left = at.distance(shock.origin) - shock.radius(tick as f64);
                left / shock.speed.max(1.0)
            })
            .filter(|seconds| *seconds > -0.3)
            .min_by(f32::total_cmp)
    }

    pub(crate) fn forget(&mut self, tick: u64) {
        self.shocks
            .retain(|shock| shock.radius(tick as f64) < SHOCK_END);
    }

    /// The sea at `tick`, which is fractional between two steps.
    pub fn frame(&self, config: &SeaConfig, tick: f64) -> SeaFrame {
        let seconds = tick / f64::from(TICK_RATE);
        let mut frame = SeaFrame {
            waves: [Vec4::ZERO; MAX_WAVES],
            shocks: [Vec4::ZERO; MAX_SHOCKS],
            shape: Vec4::new(self.level, config.choppiness, SHOCK_WIDTH, 0.0),
            shelter: Vec4::new(
                config.shelter_outer,
                config.shelter_inner,
                config.shelter,
                0.0,
            ),
        };
        for (slot, wave) in frame.waves.iter_mut().zip(&config.waves) {
            let number = TAU / f64::from(wave.length.max(0.5));
            // Deep water. Wrapped here, in double precision: the phase stays exact for hours.
            let phase = (f64::sqrt(GRAVITY * number) * seconds).rem_euclid(TAU);
            let (sin, cos) = ops::sin_cos(wave.heading.to_radians());
            *slot = Vec4::new(
                sin * number as f32,
                -cos * number as f32,
                wave.amplitude,
                phase as f32,
            );
        }
        for (slot, shock) in frame.shocks.iter_mut().zip(&self.shocks) {
            let radius = shock.radius(tick);
            // Grows out of the surface instead of appearing at once.
            let birth = (radius / SHOCK_WIDTH).clamp(0.0, 1.0);
            let amplitude = shock.amplitude * birth / (1.0 + radius / SHOCK_REACH);
            *slot = Vec4::new(shock.origin.x, shock.origin.y, radius, amplitude);
        }
        frame
    }
}

impl Shock {
    fn radius(&self, tick: f64) -> f32 {
        let seconds = (tick - self.start_tick as f64) / f64::from(TICK_RATE);
        seconds.max(0.0) as f32 * self.speed
    }
}

/// The sea at one instant, in the layout of the shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeaFrame {
    /// Direction times wave number, amplitude, phase.
    pub waves: [Vec4; MAX_WAVES],
    /// Origin, radius, height. Unused ones have no height.
    pub shocks: [Vec4; MAX_SHOCKS],
    /// Mean level, choppiness, half width of shock waves.
    pub shape: Vec4,
    /// Outer z, inner z, share of the waves kept inside.
    pub shelter: Vec4,
}

impl SeaFrame {
    /// Where the water that rests at `(x, 0, z)` is now, relative to that point.
    pub fn displacement(&self, rest: Vec2) -> Vec3 {
        let t = ((rest.y - self.shelter.x) / (self.shelter.y - self.shelter.x)).clamp(0.0, 1.0);
        let strength = 1.0 + (self.shelter.z - 1.0) * (t * t * (3.0 - 2.0 * t));
        let mut moved = Vec3::new(0.0, self.shape.x, 0.0);
        for wave in &self.waves {
            if wave.z == 0.0 {
                continue;
            }
            let number = Vec2::new(wave.x, wave.y);
            let (sin, cos) = ops::sin_cos(number.dot(rest) - wave.w);
            let amplitude = wave.z * strength;
            let along = number.normalize_or_zero() * (cos * amplitude * self.shape.y);
            moved += Vec3::new(along.x, sin * amplitude, along.y);
        }
        let shore = shore(rest);
        for shock in &self.shocks {
            if shock.w == 0.0 {
                continue;
            }
            let distance = (rest - Vec2::new(shock.x, shock.y)).length();
            moved.y += shore * shock.w * shock_profile((distance - shock.z) / self.shape.z);
        }
        moved
    }

    /// Downhill slope of the shock waves at this point: where they push, and how hard.
    pub fn surge(&self, at: Vec2) -> Vec2 {
        const STEP: f32 = 0.5;
        let mut push = Vec2::ZERO;
        for shock in &self.shocks {
            if shock.w == 0.0 {
                continue;
            }
            let d = at - Vec2::new(shock.x, shock.y);
            let profile = |step: f32| shock_profile((d.length() + step - shock.z) / self.shape.z);
            let fall = (profile(-STEP) - profile(STEP)) * shock.w / (2.0 * STEP);
            push += d.normalize_or_zero() * fall;
        }
        push * shore(at)
    }

    /// Height of the surface above the point `(x, z)` of the world.
    pub fn height(&self, at: Vec2) -> f32 {
        // Which water is here? Waves are gentle enough for a few corrections to find it.
        let mut rest = at;
        for _ in 0..4 {
            let moved = self.displacement(rest);
            rest = at - Vec2::new(moved.x, moved.z);
        }
        self.displacement(rest).y
    }
}

/// What is left of a shock wave near the shore, 1 to 0: it breaks before the streets.
fn shore(rest: Vec2) -> f32 {
    let t = ((rest.length() - 135.0).min(rest.y + 100.0) + 22.0) / 44.0;
    let t = t.clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// A crest, then a shallower and longer trough behind it.
fn shock_profile(s: f32) -> f32 {
    let bump = |s: f32| {
        let inside = (1.0 - s * s).max(0.0);
        inside * inside
    };
    bump(s) - 0.35 * bump((s + 2.2) / 1.4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WaveConfig;

    fn config() -> SeaConfig {
        SeaConfig {
            waves: vec![
                WaveConfig {
                    heading: 165.0,
                    length: 40.0,
                    amplitude: 0.4,
                },
                WaveConfig {
                    heading: 210.0,
                    length: 12.0,
                    amplitude: 0.1,
                },
            ],
            choppiness: 0.8,
            shelter: 0.3,
            shelter_outer: -270.0,
            shelter_inner: -90.0,
        }
    }

    #[test]
    fn height_matches_the_displaced_surface() {
        let frame = SeaState::default().frame(&config(), 1234.5);
        for i in 0..200 {
            let rest = Vec2::new(i as f32 * 3.7 - 300.0, i as f32 * -2.9);
            let moved = frame.displacement(rest);
            let height = frame.height(rest + Vec2::new(moved.x, moved.z));
            assert!((height - moved.y).abs() < 2e-3, "{height} {}", moved.y);
        }
    }

    #[test]
    fn the_bay_is_calmer_than_the_open_sea() {
        let frame = SeaState::default().frame(&config(), 0.0);
        let highest = |z: f32| {
            (0..400)
                .map(|i| frame.height(Vec2::new(i as f32, z)))
                .fold(0.0, f32::max)
        };
        assert!(highest(0.0) < 0.4 * highest(-400.0));
    }

    #[test]
    fn shock_waves_travel_and_fade() {
        let mut sea = SeaState::default();
        let mut still = config();
        still.waves.clear();
        sea.strike(Shock {
            origin: Vec2::new(0.0, -600.0),
            start_tick: 60,
            amplitude: 6.0,
            speed: 25.0,
        });
        let at = |sea: &SeaState, tick: f64, x: f32| {
            let frame = sea.frame(&still, tick);
            frame.height(Vec2::new(x, -600.0))
        };
        assert_eq!(at(&sea, 60.0, 0.0), 0.0);
        // 4 s later, the crest is 100 m away.
        assert!(at(&sea, 300.0, 100.0) > 4.0);
        assert_eq!(at(&sea, 300.0, 130.0), 0.0);
        assert!(at(&sea, 300.0, 65.0) < 0.0);
        assert!(at(&sea, 1260.0, 500.0) < at(&sea, 300.0, 100.0));
        // In front of the crest, it pushes outwards; behind, it draws back.
        let frame = sea.frame(&still, 300.0);
        assert!(frame.surge(Vec2::new(108.0, -600.0)).x > 0.3);
        assert!(frame.surge(Vec2::new(92.0, -600.0)).x < -0.3);
        sea.forget(60 * 60 * 5);
        assert!(sea.shocks.is_empty());
    }
}
