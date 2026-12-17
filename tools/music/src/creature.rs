//! The creature: its steps, its cry, its breath. Low, slow, with the echo of the whole bay.

use crate::sound::{
    Mono, RATE, Random, Stereo, add, band, bump, draw, hertz, high, low, shape, silence, strike,
    sweep,
};
use std::f32::consts::{PI, TAU};

/// When the cry bursts out, in seconds: the mouth opens at the same time in the game.
const BURST: f32 = 1.3;

/// Soft clipping: gives audible harmonics to what is too low for small speakers.
fn drive(sound: &[f32], amount: f32) -> Mono {
    sound.iter().map(|s| (s * amount).tanh()).collect()
}

/// A mass of water and stone falls on the sea bed.
pub fn step(seed: u32) -> Stereo {
    let mut random = Random::new(seed);
    let mut hit = silence(0.1);
    let deep = random.range(0.92, 1.08);
    let thud = sweep(2.6, |t| deep * (26.0 + 46.0 * (-t / 0.07).exp()));
    add(
        &mut hit,
        0.0,
        &drive(&shape(thud, strike(0.008, 0.6)), 2.6),
        0.9,
    );
    // The ground answers, a little later.
    let ground = sweep(2.2, |t| deep * (38.0 - 5.0 * t));
    add(
        &mut hit,
        0.14,
        &drive(&shape(ground, strike(0.05, 0.5)), 1.8),
        0.4,
    );
    let rock = low(&random.noise(1.8), 260.0);
    add(&mut hit, 0.0, &shape(rock, strike(0.006, 0.22)), 2.6);
    for _ in 0..9 {
        let at = random.range(0.05, 0.8);
        let crack = band(&random.noise(0.25), random.range(180.0, 700.0), 2.0);
        add(
            &mut hit,
            at,
            &shape(crack, strike(0.002, 0.04)),
            0.9 * (1.0 - at),
        );
    }
    let mut sound = Stereo::default();
    sound.add(0.0, &hit, 1.0, 0.0);
    // Sheets of water fall back on both sides.
    for pan in [-0.7, 0.7] {
        let water = low(&high(&random.noise(3.6), 350.0), 3200.0);
        sound.add(0.12, &shape(water, bump(0.5, 3.4)), 0.34, pan);
    }
    sound.room(60.0, 4.0, 0.5).level(0.95)
}

/// One throat among several: a buzzing voice sliding along its own curve.
fn voice(random: &mut Random, seconds: f32, pitch: impl Fn(f32) -> f32, roughness: f32) -> Mono {
    let (drift, rattle) = (random.range(0.0, TAU), random.range(17.0, 23.0));
    let mut phase = 0.0f32;
    draw(seconds, |t| {
        let wander = 1.0 + 0.012 * (TAU * 0.9 * t + drift).sin();
        phase = (phase + pitch(t) * wander / RATE).fract();
        // Folds of flesh beating against each other.
        let flutter = 1.0 - roughness * (0.5 + 0.5 * (TAU * rattle * t + drift).sin()).powi(3);
        let saw = 2.0 * phase - 1.0;
        (saw * 0.6 + (phase * TAU).sin() * 0.7) * flutter
    })
}

/// An inhalation, then a call in three parts: hull under strain, horn, abyss.
pub fn cry() -> Stereo {
    let mut random = Random::new(31);
    let mut sound = Stereo::default();
    let air = band(&random.noise(1.5), 300.0, 0.8);
    sound.add(0.0, &shape(air, bump(1.05, 1.4)), 0.35, 0.0);

    // Rises, holds, then collapses.
    const LENGTH: f32 = 5.6;
    let curve = |t: f32| {
        let rise = 1.0 - 0.42 * (-t / 0.35).exp();
        let fall = ((t - 3.4) / 2.2).clamp(0.0, 1.0);
        rise * (1.0 - 0.5 * fall * fall) * (1.0 + 0.05 * (TAU * 0.55 * t).sin())
    };
    let loudness = |t: f32| (t / 0.12).min(1.0) * ((LENGTH - t) / 1.6).clamp(0.0, 1.0);
    // Root, a fifth a little too low, a minor ninth: never at rest.
    for (midi, detune, gain, pan, roughness) in [
        (26.0, 1.0, 1.0, 0.0, 0.55),
        (32.9, 1.004, 0.75, -0.35, 0.7),
        (38.0, 0.996, 0.7, 0.35, 0.6),
        (51.0, 1.0, 0.34, -0.6, 0.4),
        (57.8, 1.003, 0.22, 0.6, 0.3),
    ] {
        let base = hertz(midi) * detune;
        let raw = voice(&mut random, LENGTH, |t| base * curve(t), roughness);
        let raw = drive(&raw, 1.9);
        // The mouth opens, then closes: two resonances move together.
        let mut mouth = silence(LENGTH);
        add(&mut mouth, 0.0, &band(&raw, 190.0, 1.1), 1.0);
        add(&mut mouth, 0.0, &band(&raw, 520.0, 2.2), 0.85);
        add(&mut mouth, 0.0, &band(&raw, 1150.0, 3.0), 0.4);
        add(&mut mouth, 0.0, &low(&raw, 130.0), 0.8);
        sound.add(BURST, &shape(mouth, loudness), gain, pan);
    }
    // Steel under strain: partials that are not harmonic, gliding.
    for (k, ratio) in [1.0f32, 1.47, 2.09, 2.83, 3.71].into_iter().enumerate() {
        let glide = move |t: f32| 208.0 * ratio * (1.0 + 0.16 * (PI * t / 4.2).sin() - 0.03 * t);
        let metal = shape(sweep(4.6, glide), bump(0.9 + 0.3 * k as f32, 4.5));
        sound.add(
            BURST + 0.25,
            &metal,
            0.13 / (1.0 + k as f32 * 0.5),
            0.5 - 0.25 * k as f32,
        );
    }
    let breath = low(&high(&random.noise(LENGTH), 240.0), 1900.0);
    sound.add(BURST, &shape(breath, loudness), 0.28, 0.0);
    let floor = sweep(LENGTH, |t| 27.0 * curve(t));
    sound.add(BURST, &shape(drive(&floor, 2.2), loudness), 0.8, 0.0);
    sound.room(90.0, 6.5, 0.75).level(0.97)
}

/// Loop of 16 s: two breaths, as slow as the swell.
pub fn breath() -> Stereo {
    const LENGTH: f32 = 16.0;
    let mut random = Random::new(47);
    let mut sound = Stereo::default();
    for (pan, center) in [(-0.4, 120.0), (0.4, 150.0)] {
        let air = low(&band(&random.noise(LENGTH + 2.0), center, 0.6), 600.0);
        let swell = |t: f32| 0.12 + 0.88 * (0.5 - 0.5 * (TAU * t / 8.0).cos()).powi(2);
        sound.add(0.0, &shape(air, swell), 1.0, pan);
    }
    let hum = draw(LENGTH + 2.0, |t| {
        (TAU * 41.0 * t).sin() * (0.6 + 0.4 * (TAU * t / 8.0).sin()) + 0.5 * (TAU * 61.5 * t).sin()
    });
    sound.add(0.0, &hum, 0.12, 0.0);
    sound.crossfaded(2.0).level(0.7)
}
