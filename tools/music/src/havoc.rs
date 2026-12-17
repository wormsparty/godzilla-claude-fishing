//! What breaks: stone, glass, steel, water. Deep first, details later, like anything large.

use std::f32::consts::TAU;

use crate::sound::{
    Mono, Random, Stereo, add, band, bump, draw, high, low, shape, silence, strike, sweep,
};

pub fn drive(sound: &[f32], amount: f32) -> Mono {
    sound.iter().map(|x| (x * amount).tanh()).collect()
}

/// Stones that fall one after the other: how many are left at each moment is given by `crowd`.
pub fn stones(
    random: &mut Random,
    seconds: f32,
    count: usize,
    pitch: (f32, f32),
    crowd: impl Fn(f32) -> f32,
) -> Stereo {
    let mut sound = Stereo::default();
    for _ in 0..count {
        let t = random.unit().abs().min(1.0);
        if random.range(0.0, 1.0) > crowd(t) {
            continue;
        }
        let size = random.range(0.0, 1.0);
        let center = pitch.0 * (pitch.1 / pitch.0).powf(size);
        let stone = band(&random.noise(0.35), center, 1.6);
        let stone = shape(stone, strike(0.002, 0.10 - 0.07 * size));
        let gain = (1.3 - size) * random.range(0.3, 1.0);
        sound.add(t * seconds, &stone, gain, random.range(-0.8, 0.8));
    }
    sound
}

pub fn mixed(mut sound: Stereo, other: &Stereo, gain: f32) -> Stereo {
    sound.add(0.0, &other.0, gain, -0.8);
    sound.add(0.0, &other.1, gain, 0.8);
    sound
}

/// Walls give way: dry cracks, closer and closer, in a long groan.
pub fn crack() -> Stereo {
    let mut random = Random::new(71);
    let mut out = silence(2.8);
    for at in [0.0, 0.16, 0.9, 1.5, 1.85, 2.05, 2.2, 2.3] {
        let snap = high(&random.noise(0.3), 500.0);
        let body = band(&random.noise(0.4), random.range(180.0, 420.0), 1.4);
        let gain = random.range(0.6, 1.0);
        add(&mut out, at, &shape(snap, strike(0.001, 0.016)), 0.5 * gain);
        add(&mut out, at, &shape(body, strike(0.002, 0.07)), 1.5 * gain);
    }
    let groan = sweep(2.6, |t| 58.0 - 9.0 * t + 5.0 * (TAU * 1.7 * t).sin());
    let groan = shape(drive(&groan, 4.0), bump(1.6, 2.6));
    add(&mut out, 0.0, &low(&groan, 420.0), 0.5);
    Stereo::mono(out).room(40.0, 2.6, 0.4).level(0.85)
}

/// A building tips over: steel that bends, a roar that grows, then the street takes the blow.
pub fn collapse() -> Stereo {
    /// When the top hits, in seconds after the fall began.
    const HIT: f32 = 2.42;
    let mut random = Random::new(72);
    let mut sound = Stereo::default();
    for (pitch, pan) in [(96.0, -0.4), (143.0, 0.3), (211.0, 0.1)] {
        let steel = sweep(2.4, |t| {
            pitch * (1.0 - 0.13 * t) + 9.0 * (TAU * 3.1 * t).sin()
        });
        let steel = shape(drive(&steel, 5.0), bump(1.5, 2.4));
        sound.add(0.1, &band(&steel, pitch * 3.0, 1.5), 0.22, pan);
    }
    let roar = low(&random.noise(5.2), 620.0);
    let roar = shape(roar, |t| {
        (t / HIT).min(1.0).powf(2.2) * (-(t - HIT).max(0.0) / 0.9).exp()
    });
    sound.add(0.0, &drive(&roar, 5.0), 0.6, 0.0);
    let hit = sweep(2.6, |t| 27.0 + 58.0 * (-t / 0.07).exp());
    sound.add(HIT, &drive(&shape(hit, strike(0.005, 0.7)), 3.0), 1.0, 0.0);
    let falling = stones(&mut random, 5.0, 520, (140.0, 1900.0), |t| {
        let t = t * 5.0;
        (t / HIT).min(1.0).powi(2) * (-(t - HIT).max(0.0) / 0.7).exp()
    });
    let sound = mixed(sound, &falling, 0.5);
    sound.room(60.0, 4.5, 0.5).level(0.95)
}

/// What still rolls down, and dust that settles.
pub fn rubble() -> Stereo {
    let mut random = Random::new(73);
    let rolling = stones(&mut random, 4.2, 260, (260.0, 2600.0), |t| {
        (1.0 - t).powi(2)
    });
    let mut sound = Stereo::default();
    for pan in [-0.7, 0.7] {
        let dust = low(&high(&random.noise(4.2), 500.0), 2600.0);
        sound.add(0.0, &shape(dust, bump(0.4, 4.2)), 0.16, pan);
    }
    mixed(sound, &rolling, 0.8).room(30.0, 2.2, 0.35).level(0.7)
}

/// Its arm comes down on the sea: one blow, a void, then the water that falls back.
pub fn strike_down() -> Stereo {
    let mut random = Random::new(74);
    let mut sound = Stereo::default();
    let blow = sweep(4.0, |t| 22.0 + 70.0 * (-t / 0.09).exp());
    sound.add(0.0, &drive(&shape(blow, strike(0.004, 1.1)), 3.4), 1.0, 0.0);
    let slap = low(&random.noise(1.2), 1500.0);
    sound.add(
        0.0,
        &drive(&shape(slap, strike(0.002, 0.11)), 3.0),
        0.8,
        0.0,
    );
    let growl = low(&random.noise(4.0), 300.0);
    sound.add(
        0.05,
        &drive(&shape(growl, strike(0.05, 0.9)), 4.0),
        0.5,
        0.0,
    );
    for (pan, at) in [(-0.8, 0.35), (0.8, 0.42), (0.0, 0.9)] {
        let water = low(&high(&random.noise(5.0), 300.0), 3600.0);
        sound.add(at, &shape(water, bump(1.1, 5.0)), 0.36, pan);
    }
    sound.room(90.0, 5.5, 0.6).level(0.97)
}

/// Light gathers in a horn, for 2.2 s. Never quite in tune with itself.
pub fn charge() -> Stereo {
    const LENGTH: f32 = 2.2;
    let mut sound = Stereo::default();
    for (detune, pan) in [(1.0, -0.5), (1.026, 0.5), (1.498, 0.0)] {
        let tone = sweep(LENGTH, |t| {
            detune * 92.0 * 2.0f32.powf(1.5 * (t / LENGTH).powi(2))
        });
        let buzz = drive(&tone, 3.0);
        let flutter = shape(buzz, |t| {
            let t = t / LENGTH;
            let beat = 0.65 + 0.35 * (TAU * (3.0 + 11.0 * t) * t * LENGTH).sin();
            t.powf(1.6) * beat * ((1.0 - t) * 40.0).min(1.0)
        });
        sound.add(0.0, &low(&flutter, 2400.0), 0.4, pan);
    }
    sound.room(40.0, 2.0, 0.4).level(0.6)
}

/// The ground burns along a line.
pub fn scorch() -> Stereo {
    let mut random = Random::new(75);
    let mut sound = Stereo::default();
    let tear = drive(&band(&random.noise(1.6), 900.0, 0.7), 4.0);
    let tear = shape(tear, |t| {
        (t / 0.02).min(1.0) * (1.0 - t / 1.6).max(0.0).powf(0.7)
    });
    sound.add(0.0, &low(&tear, 4200.0), 0.5, -0.3);
    let deep = draw(1.7, |t| {
        let wave = (TAU * 41.0 * t).sin() + 0.6 * (TAU * 61.7 * t).sin();
        wave * (t / 0.02).min(1.0) * (1.0 - t / 1.7)
    });
    sound.add(0.0, &drive(&deep, 3.0), 0.7, 0.0);
    let sparks = stones(&mut random, 2.2, 130, (900.0, 5200.0), |t| 1.0 - t);
    mixed(sound, &sparks, 0.4).room(35.0, 2.4, 0.4).level(0.9)
}

/// A block of basalt hits the ground.
pub fn impact() -> Stereo {
    let mut random = Random::new(76);
    let mut sound = Stereo::default();
    let thud = sweep(1.4, |t| 36.0 + 80.0 * (-t / 0.04).exp());
    sound.add(
        0.0,
        &drive(&shape(thud, strike(0.002, 0.28)), 3.0),
        1.0,
        0.0,
    );
    let rock = low(&random.noise(0.7), 1100.0);
    sound.add(
        0.0,
        &drive(&shape(rock, strike(0.001, 0.09)), 3.0),
        0.6,
        0.0,
    );
    let bits = stones(&mut random, 1.5, 70, (300.0, 2400.0), |t| (1.0 - t).powi(2));
    mixed(sound, &bits, 0.5).room(30.0, 2.0, 0.35).level(0.9)
}

/// The same, in the sea.
pub fn great_splash() -> Stereo {
    let mut random = Random::new(77);
    let mut sound = Stereo::default();
    let gulp = sweep(0.9, |t| 130.0 - 70.0 * (t / 0.3).min(1.0));
    sound.add(0.0, &shape(gulp, strike(0.006, 0.2)), 0.8, 0.0);
    for pan in [-0.6, 0.6] {
        let burst = low(&high(&random.noise(2.6), 260.0), 4200.0);
        sound.add(0.0, &shape(burst, strike(0.012, 0.26)), 0.7, pan);
        let rain = high(&random.noise(2.6), 1100.0);
        sound.add(0.25, &shape(rain, bump(0.5, 2.3)), 0.16, pan);
    }
    sound.room(35.0, 2.4, 0.3).level(0.85)
}

/// Windows of a whole street, one after the other.
pub fn glass() -> Stereo {
    let mut random = Random::new(78);
    let mut sound = Stereo::default();
    for i in 0..150 {
        let late = (i as f32 / 150.0).powf(1.7) * 2.4;
        let pitch = random.range(1700.0, 6400.0);
        let ring = sweep(0.5, |_| pitch);
        let gain = random.range(0.05, 0.22) * (1.0 - late / 2.6);
        let pan = random.range(-0.9, 0.9);
        sound.add(late, &shape(ring, strike(0.001, 0.05)), gain, pan);
        let chip = high(&random.noise(0.12), 2600.0);
        sound.add(late, &shape(chip, strike(0.001, 0.02)), 2.0 * gain, pan);
    }
    let gust = band(&random.noise(1.6), 240.0, 0.8);
    sound.add(0.0, &shape(gust, bump(0.2, 1.5)), 0.6, 0.0);
    sound.room(35.0, 2.0, 0.35).level(0.65)
}

/// Everything becomes muffled, for a moment.
pub fn down() -> Stereo {
    let mut random = Random::new(79);
    let mut sound = Stereo::default();
    let blow = sweep(1.4, |t| 30.0 + 45.0 * (-t / 0.05).exp());
    sound.add(
        0.0,
        &drive(&shape(blow, strike(0.004, 0.35)), 2.5),
        0.9,
        0.0,
    );
    let cloth = low(&random.noise(1.3), 240.0);
    sound.add(0.0, &shape(cloth, strike(0.01, 0.3)), 1.4, 0.0);
    sound.room(15.0, 1.5, 0.3).level(0.8)
}
