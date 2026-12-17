//! Harpoon, cables, and the end of the depot.

use std::f32::consts::TAU;

use crate::{
    havoc::{drive, mixed, stones},
    sound::{
        Mono, Random, Stereo, add, band, bump, draw, high, low, shape, silence, strike, sweep,
    },
};

/// Struck metal: partials that do not agree with each other.
fn metal(pitch: f32, seconds: f32, decay: f32) -> Mono {
    let mut sound = silence(seconds);
    for (ratio, gain) in [
        (1.0, 1.0),
        (1.52, 0.7),
        (2.31, 0.55),
        (3.47, 0.35),
        (5.12, 0.2),
    ] {
        let tone = sweep(seconds, |_| pitch * ratio);
        add(
            &mut sound,
            0.0,
            &shape(tone, strike(0.001, decay / ratio)),
            gain,
        );
    }
    sound
}

/// The charge goes off, then the cable runs out.
pub fn harpoon() -> Stereo {
    let mut random = Random::new(91);
    let mut sound = Stereo::default();
    let kick = sweep(0.9, |t| 46.0 + 130.0 * (-t / 0.03).exp());
    sound.add(
        0.0,
        &drive(&shape(kick, strike(0.001, 0.16)), 4.0),
        1.0,
        0.0,
    );
    let crack = high(&random.noise(0.25), 700.0);
    sound.add(0.0, &shape(crack, strike(0.001, 0.03)), 0.9, 0.0);
    sound.add(0.0, &metal(310.0, 1.0, 0.16), 0.25, 0.1);
    for pan in [-0.4, 0.4] {
        let run = band(&random.noise(1.7), 1500.0, 0.9);
        let run = shape(run, |t| {
            let beat = 0.6 + 0.4 * (TAU * (38.0 - 9.0 * t) * t).sin();
            (t / 0.08).min(1.0) * (1.0 - t / 1.7).max(0.0) * beat
        });
        sound.add(0.04, &run, 0.5, pan);
    }
    sound.room(45.0, 2.6, 0.35).level(0.92)
}

/// Far away, steel goes through stone, and something answers.
pub fn bite() -> Stereo {
    let mut random = Random::new(92);
    let mut sound = Stereo::default();
    let blow = sweep(1.2, |t| 40.0 + 90.0 * (-t / 0.03).exp());
    sound.add(0.0, &drive(&shape(blow, strike(0.001, 0.2)), 3.0), 1.0, 0.0);
    sound.add(0.0, &metal(188.0, 2.4, 0.5), 0.4, 0.2);
    let growl = sweep(2.2, |t| 52.0 - 11.0 * t + 6.0 * (TAU * 5.3 * t).sin());
    let growl = low(&drive(&shape(growl, bump(0.5, 2.2)), 6.0), 500.0);
    sound.add(0.25, &growl, 0.6, -0.1);
    let bits = stones(&mut random, 1.6, 60, (400.0, 2600.0), |t| (1.0 - t).powi(2));
    mixed(sound, &bits, 0.4).room(90.0, 4.0, 0.5).level(0.9)
}

/// Loop of one second: a pawl on its wheel, above a motor that forces.
pub fn winch() -> Stereo {
    const LENGTH: f32 = 1.0;
    const TEETH: usize = 9;
    let mut random = Random::new(93);
    let mut sound = Stereo::default();
    for i in 0..TEETH {
        let at = i as f32 / TEETH as f32 * LENGTH;
        let click = shape(high(&random.noise(0.06), 1200.0), strike(0.001, 0.008));
        sound.add(at, &click, 0.55, 0.15);
        sound.add(
            at,
            &metal(430.0 + 12.0 * (i % 3) as f32, 0.3, 0.05),
            0.22,
            -0.1,
        );
    }
    // Whole numbers of turns in a second: no seam.
    let motor = draw(LENGTH, |t| {
        let wave =
            (TAU * 54.0 * t).sin() + 0.6 * (TAU * 108.0 * t).sin() + 0.4 * (TAU * 162.0 * t).sin();
        wave * (0.8 + 0.2 * (TAU * 9.0 * t).sin())
    });
    sound.add(0.0, &drive(&motor, 1.8), 0.35, 0.0);
    sound.looped(LENGTH).level(0.7)
}

/// It pulls: the cable takes its whole weight at once.
pub fn pull() -> Stereo {
    let mut sound = Stereo::default();
    let twang = sweep(1.6, |t| {
        74.0 + 16.0 * (t / 0.5).min(1.0) + 3.0 * (TAU * 7.0 * t).sin()
    });
    sound.add(0.0, &drive(&shape(twang, strike(0.01, 0.5)), 5.0), 0.6, 0.0);
    sound.add(0.0, &metal(141.0, 1.6, 0.4), 0.5, 0.2);
    let groan = sweep(1.5, |t| 212.0 + 60.0 * t + 9.0 * (TAU * 11.0 * t).sin());
    let groan = band(&drive(&shape(groan, bump(0.5, 1.5)), 6.0), 640.0, 1.2);
    sound.add(0.05, &groan, 0.5, -0.2);
    sound.room(30.0, 2.0, 0.35).level(0.8)
}

pub fn snap() -> Stereo {
    let mut random = Random::new(95);
    let mut sound = Stereo::default();
    let crack = high(&random.noise(0.3), 400.0);
    sound.add(
        0.0,
        &drive(&shape(crack, strike(0.001, 0.035)), 3.0),
        1.0,
        0.0,
    );
    // It whistles over the head.
    let whip = band(&random.noise(0.9), 1900.0, 2.5);
    sound.add(0.03, &shape(whip, bump(0.16, 0.6)), 1.6, 0.6);
    sound.add(0.0, &metal(260.0, 1.4, 0.25), 0.5, -0.2);
    let end = low(&random.noise(0.5), 900.0);
    sound.add(0.55, &shape(end, strike(0.002, 0.06)), 1.0, 0.4);
    sound.room(40.0, 2.4, 0.4).level(0.9)
}

/// The brake falls into place: it holds.
pub fn lock() -> Stereo {
    let mut sound = Stereo::default();
    for (at, pitch, gain) in [(0.0, 205.0, 0.6), (0.17, 138.0, 1.0)] {
        let thud = sweep(0.8, |t| 48.0 + 60.0 * (-t / 0.03).exp());
        sound.add(
            at,
            &drive(&shape(thud, strike(0.001, 0.12)), 3.0),
            gain,
            0.0,
        );
        sound.add(at, &metal(pitch, 2.4, 0.6), 0.5 * gain, 0.1);
    }
    sound.room(60.0, 3.4, 0.5).level(0.92)
}

/// A roar that begins at once and takes its time to leave.
fn roar(random: &mut Random, seconds: f32, cutoff: f32, decay: f32) -> Mono {
    let body = low(&random.noise(seconds), cutoff);
    let flutter = shape(body, |t| {
        (t / 0.006).min(1.0) * (-t / decay).exp() * (0.8 + 0.2 * (TAU * 6.3 * t).sin())
    });
    drive(&flutter, 5.0)
}

pub fn tank() -> Stereo {
    let mut random = Random::new(96);
    let mut sound = Stereo::default();
    let blow = sweep(2.4, |t| 31.0 + 95.0 * (-t / 0.05).exp());
    sound.add(
        0.0,
        &drive(&shape(blow, strike(0.002, 0.55)), 4.0),
        1.0,
        0.0,
    );
    for pan in [-0.6, 0.6] {
        sound.add(0.0, &roar(&mut random, 3.4, 900.0, 0.7), 0.5, pan);
    }
    sound.add(0.06, &metal(97.0, 2.8, 0.9), 0.4, 0.0);
    let bits = stones(&mut random, 3.2, 120, (350.0, 3200.0), |t| {
        (1.0 - t).powi(2)
    });
    mixed(sound, &bits, 0.4).room(90.0, 4.5, 0.5).level(0.95)
}

/// Everything. Two blows so close that they make one, a long roar, then what falls back.
pub fn great_blast() -> Stereo {
    let mut random = Random::new(97);
    let mut sound = Stereo::default();
    for (at, low_end, gain) in [(0.0, 24.0, 1.0), (0.16, 19.0, 1.0)] {
        let blow = sweep(6.0, |t| low_end + 85.0 * (-t / 0.08).exp());
        sound.add(at, &drive(&shape(blow, strike(0.002, 1.7)), 4.0), gain, 0.0);
    }
    for (pan, cutoff, decay) in [(-0.8, 1500.0, 1.1), (0.8, 1300.0, 1.2), (0.0, 480.0, 2.8)] {
        sound.add(0.0, &roar(&mut random, 9.0, cutoff, decay), 0.5, pan);
    }
    // Its voice, under the fire.
    let voice = sweep(5.5, |t| {
        118.0 * 2f32.powf(-0.24 * t) + 7.0 * (TAU * 4.1 * t).sin()
    });
    let voice = band(&drive(&shape(voice, bump(1.2, 5.5)), 7.0), 420.0, 0.8);
    sound.add(1.1, &voice, 0.55, -0.15);
    let bits = stones(&mut random, 8.0, 420, (200.0, 3000.0), |t| {
        (t * 6.0).min(1.0) * (1.0 - t).powi(2)
    });
    mixed(sound, &bits, 0.4).room(100.0, 7.0, 0.65).level(0.98)
}
