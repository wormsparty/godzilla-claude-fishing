//! Sounds of the bay, of the line and of small gestures.

use std::f32::consts::TAU;

use crate::sound::{
    Mono, Random, Stereo, add, band, bump, draw, hertz, high, low, shape, silence, strike, string,
    sweep,
};

/// Round drop of water.
fn drop(from: f32, to: f32, seconds: f32) -> Mono {
    let sound = sweep(seconds, |t| from + (to - from) * (t / seconds).powf(0.6));
    shape(sound, strike(0.004, seconds * 0.3))
}

/// Water thrown in the air and falling back.
fn spray(random: &mut Random, seconds: f32, cutoff: f32) -> Mono {
    let body = low(&random.noise(seconds), cutoff);
    let mut out = shape(high(&body, 250.0), strike(0.012, seconds * 0.22));
    for _ in 0..(seconds * 26.0) as u32 {
        let at = random.range(0.05, seconds * 0.8);
        let pitch = random.range(700.0, 2200.0);
        let gain = random.range(0.02, 0.12) * (1.0 - at / seconds);
        add(&mut out, at, &drop(pitch, pitch * 1.5, 0.06), gain);
    }
    out
}

pub fn cast() -> Stereo {
    let mut random = Random::new(31);
    let air = random.noise(0.4);
    let mut out = shape(band(&air, 1100.0, 0.9), bump(0.14, 0.34));
    // The line runs off the reel, slower and slower.
    let (mut at, mut gap) = (0.16, 0.012);
    while at < 1.15 {
        let tick = shape(band(&random.noise(0.02), 2600.0, 2.0), strike(0.001, 0.004));
        add(&mut out, at, &tick, 0.5 * (1.3 - at));
        at += gap;
        gap *= 1.022;
    }
    Stereo::mono(out).level(0.45)
}

pub fn plop() -> Stereo {
    let mut random = Random::new(32);
    let mut out = drop(260.0, 620.0, 0.16);
    add(&mut out, 0.02, &spray(&mut random, 0.5, 3000.0), 0.35);
    Stereo::mono(out).room(8.0, 0.8, 0.12).level(0.5)
}

pub fn nibble() -> Stereo {
    let mut out = drop(620.0, 980.0, 0.07);
    add(&mut out, 0.085, &drop(700.0, 1050.0, 0.06), 0.6);
    Stereo::mono(out).level(0.35)
}

/// Clear and unlike anything else: a small bell, and the float goes under.
pub fn bite() -> Stereo {
    let mut random = Random::new(33);
    let mut out = drop(190.0, 560.0, 0.24);
    add(&mut out, 0.03, &spray(&mut random, 0.6, 3600.0), 0.5);
    let bell = draw(1.1, |t| {
        [(1.0, 1.0, 0.35), (2.76, 0.45, 0.16), (5.4, 0.2, 0.07)]
            .iter()
            .map(|(ratio, gain, decay)| {
                gain * (-t / decay).exp() * (TAU * 1318.5 * ratio * t).sin()
            })
            .sum::<f32>()
    });
    add(&mut out, 0.0, &bell, 0.55);
    Stereo::mono(out).room(8.0, 0.8, 0.12).level(0.7)
}

pub fn splash() -> Stereo {
    let mut random = Random::new(34);
    let mut out = spray(&mut random, 1.2, 4200.0);
    add(&mut out, 0.0, &drop(120.0, 260.0, 0.3), 0.6);
    Stereo::mono(out).room(8.0, 0.8, 0.12).level(0.6)
}

/// Loop: the ratchet of the reel, one turn per second.
pub fn reel() -> Stereo {
    let mut random = Random::new(35);
    let mut out = silence(1.0);
    for i in 0..20 {
        let wood = shape(band(&random.noise(0.04), 1700.0, 3.0), strike(0.001, 0.006));
        let gain = 0.7 + 0.3 * (TAU * i as f32 / 20.0).sin();
        add(&mut out, i as f32 / 20.0, &wood, gain);
    }
    Stereo::mono(out).looped(1.0).level(0.35)
}

/// Loop: the fish takes line.
pub fn drag() -> Stereo {
    let mut random = Random::new(36);
    let mut out = silence(1.0);
    for i in 0..56 {
        let tick = shape(band(&random.noise(0.02), 3000.0, 4.0), strike(0.001, 0.003));
        add(&mut out, i as f32 / 56.0, &tick, random.range(0.7, 1.0));
    }
    Stereo::mono(out).looped(1.0).level(0.4)
}

/// Loop: rod and line about to give way.
pub fn creak() -> Stereo {
    let mut random = Random::new(37);
    let mut out = silence(2.4);
    let mut at = 0.0;
    while at < 2.2 {
        let knock = shape(band(&random.noise(0.05), 620.0, 9.0), strike(0.001, 0.012));
        add(&mut out, at, &knock, random.range(0.4, 1.0));
        // Grips and slips.
        at += 0.018 + 0.03 * (0.5 + 0.5 * (TAU * at / 1.2).sin()) * random.range(0.7, 1.3);
    }
    let string = draw(2.4, |t| (TAU * 415.0 * t).sin() * 0.05);
    add(&mut out, 0.0, &string, 1.0);
    Stereo::mono(out).looped(2.4).level(0.4)
}

pub fn snap() -> Stereo {
    let mut random = Random::new(38);
    let mut out = shape(high(&random.noise(0.25), 900.0), strike(0.0005, 0.012));
    add(
        &mut out,
        0.004,
        &shape(
            sweep(0.4, |t| 900.0 * (-t * 7.0).exp() + 90.0),
            strike(0.001, 0.09),
        ),
        0.6,
    );
    Stereo::mono(out).room(8.0, 0.8, 0.15).level(0.65)
}

/// The first notes of the theme on the guitar.
pub fn caught() -> Stereo {
    let mut out = Stereo::default();
    for (i, midi) in [66.0, 69.0, 74.0, 78.0].into_iter().enumerate() {
        out.add(
            i as f32 * 0.14,
            &string(midi, 2.2, 0.6),
            0.6,
            i as f32 * 0.15 - 0.2,
        );
    }
    out.add(0.0, &string(50.0, 2.6, 0.7), 0.5, 0.0);
    out.room(14.0, 2.0, 0.35).level(0.5)
}

pub fn coffee() -> Stereo {
    let mut random = Random::new(39);
    // The cap, the cup that fills, a sip.
    let mut out = silence(3.6);
    for i in 0..5 {
        let squeak = shape(band(&random.noise(0.08), 1500.0, 5.0), bump(0.03, 0.08));
        add(&mut out, i as f32 * 0.09, &squeak, 0.35);
    }
    let water = random.noise(1.5);
    let mut filling = shape(band(&water, 900.0, 1.2), bump(0.2, 1.5));
    for i in 0..34 {
        let t = i as f32 / 34.0;
        let pitch = 500.0 + 700.0 * t + random.range(-80.0, 80.0);
        add(
            &mut filling,
            0.05 + t * 1.3,
            &drop(pitch, pitch * 1.4, 0.07),
            0.35,
        );
    }
    add(&mut out, 0.7, &filling, 0.8);
    let breath = shape(band(&random.noise(0.4), 2600.0, 1.5), bump(0.25, 0.4));
    add(&mut out, 2.9, &breath, 0.3);
    Stereo::mono(out).level(0.4)
}

pub fn page() -> Stereo {
    let mut random = Random::new(40);
    let mut out = shape(band(&random.noise(0.4), 3200.0, 0.8), bump(0.22, 0.38));
    add(
        &mut out,
        0.0,
        &shape(band(&random.noise(0.1), 1800.0, 1.0), strike(0.005, 0.02)),
        0.6,
    );
    Stereo::mono(out).level(0.3)
}

/// Rubber soles, felt more than heard: no pitch, no click.
pub fn step(wood: bool, seed: u32) -> Stereo {
    let mut random = Random::new(50 + seed);
    let mut out = silence(0.3);
    let weight = low(&random.noise(0.2), if wood { 210.0 } else { 150.0 });
    let weight = shape(weight, bump(random.range(0.018, 0.026), 0.15));
    add(&mut out, 0.0, &weight, 1.0);
    let sole = low(&random.noise(0.25), if wood { 600.0 } else { 900.0 });
    let sole = shape(high(&sole, 250.0), bump(random.range(0.04, 0.06), 0.2));
    add(&mut out, 0.01, &sole, if wood { 0.12 } else { 0.25 });
    Stereo::mono(out).level(0.4)
}

/// Loop: small outboard motor, at a walk. Faster by changing its speed.
pub fn motor() -> Stereo {
    let mut random = Random::new(60);
    let mut out = silence(2.0);
    for i in 0..36 {
        let at = i as f32 / 18.0;
        let stroke = shape(sweep(0.12, |t| 85.0 - 180.0 * t), strike(0.003, 0.025));
        add(&mut out, at, &stroke, random.range(0.85, 1.0));
        let exhaust = shape(band(&random.noise(0.06), 420.0, 1.0), strike(0.003, 0.014));
        add(&mut out, at, &exhaust, random.range(0.5, 0.8));
    }
    Stereo::mono(low(&out, 1500.0)).looped(2.0).level(0.45)
}

/// Loop: the sea against the piles, and the swell further away.
pub fn sea() -> Stereo {
    const LENGTH: f32 = 26.0;
    let mut random = Random::new(61);
    let mut out = Stereo::default();
    for side in [-0.8, 0.8] {
        let swell = low(&random.noise(LENGTH + 3.0), 420.0);
        let phase = random.unit() * TAU;
        let swell = shape(swell, |t| 0.55 + 0.45 * (TAU * t / 8.7 + phase).sin());
        out.add(0.0, &swell, 0.55, side);
        let foam = band(&random.noise(LENGTH + 3.0), 1900.0, 0.4);
        let foam = shape(foam, |t| {
            (0.5 + 0.5 * (TAU * t / 6.1 + phase).sin()).powi(3)
        });
        out.add(0.0, &foam, 0.07, side);
    }
    let mut at = 0.4;
    while at < LENGTH + 2.0 {
        // A wave slaps the wood.
        let pitch = random.range(170.0, 420.0);
        let lap = drop(
            pitch,
            pitch * random.range(1.3, 1.9),
            random.range(0.1, 0.22),
        );
        let pan = random.range(-0.8, 0.8);
        out.add(at, &lap, random.range(0.05, 0.2), pan);
        let wash = shape(band(&random.noise(0.7), 800.0, 0.7), bump(0.12, 0.7));
        out.add(at, &wash, random.range(0.05, 0.14), pan);
        at += random.range(0.25, 1.1);
    }
    out.crossfaded(3.0).level(0.4)
}

/// Loop: wind of the open sea.
pub fn wind() -> Stereo {
    const LENGTH: f32 = 19.0;
    let mut random = Random::new(62);
    let mut out = Stereo::default();
    for (center, period, side) in [(340.0, 7.3, -0.6), (520.0, 5.1, 0.6), (760.0, 9.4, 0.0)] {
        let phase = random.unit() * TAU;
        let air = band(&random.noise(LENGTH + 2.0), center, 1.6);
        let air = shape(air, |t| {
            (0.55 + 0.45 * (TAU * t / period + phase).sin()).powi(2)
        });
        out.add(0.0, &air, 0.5, side);
    }
    out.crossfaded(2.0).level(0.35)
}

/// Herring gull: calls that break downwards.
pub fn gull(seed: u32) -> Stereo {
    let mut random = Random::new(70 + seed);
    let mut out = silence(0.1);
    let calls = random.range(2.0, 5.9) as u32;
    let mut at = 0.0;
    for i in 0..calls {
        let length = random.range(0.26, 0.42) * if i == 0 { 1.5 } else { 1.0 };
        let top = random.range(1250.0, 1500.0);
        let mut phase = 0.0f32;
        let call = draw(length, |t| {
            let x = t / length;
            let pitch = top * (0.72 + 0.28 * (x * 3.4).sin().max(0.0) - 0.22 * x);
            phase = (phase + pitch / crate::sound::RATE).fract();
            (1..=4)
                .map(|k| (TAU * phase * k as f32).sin() / k as f32)
                .sum::<f32>()
        });
        add(
            &mut out,
            at,
            &shape(call, bump(length * 0.3, length)),
            random.range(0.6, 1.0),
        );
        at += length + random.range(0.05, 0.16);
    }
    Stereo::mono(low(&high(&out, 900.0), 4200.0))
        .room(30.0, 1.8, 0.5)
        .level(0.4)
}

/// A low note under the water, where the light is.
pub fn glow() -> Stereo {
    const LENGTH: f32 = 14.0;
    let mut out = Stereo::default();
    for (midi, period, pan) in [(38.0, 7.0, -0.4), (38.12, 14.0, 0.4), (45.0, 4.667, 0.0)] {
        let f = (hertz(midi) * LENGTH).round() / LENGTH;
        let voice = draw(LENGTH, |t| {
            (TAU * f * t).sin() * (0.6 + 0.4 * (TAU * t / period).sin())
        });
        out.add(0.0, &voice, 0.4, pan);
    }
    out.looped(LENGTH).level(0.4)
}

/// Many wings leaving at once, then far away.
pub fn flock() -> Stereo {
    let mut random = Random::new(67);
    let mut out = Stereo::default();
    for _ in 0..26 {
        let start = random.range(0.0, 2.2);
        let rate = random.range(5.0, 8.5);
        let beats = random.range(9.0, 24.0) as u32;
        let pan = random.range(-0.9, 0.9);
        let pitch = random.range(500.0, 1300.0);
        for beat in 0..beats {
            let puff = band(&random.noise(0.09), pitch, 0.8);
            let away = 1.0 - beat as f32 / beats as f32;
            out.add(
                start + beat as f32 / rate,
                &shape(puff, strike(0.018, 0.025)),
                0.5 * away,
                pan,
            );
        }
    }
    out.room(40.0, 2.0, 0.25).level(0.7)
}
