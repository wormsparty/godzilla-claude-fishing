//! Calm theme at 72 BPM: three layers of the same length, played together.

use std::f32::consts::TAU;

use crate::{
    sound::{Random, Stereo, band, draw, hertz, high, low, shape, strike, string, tine},
    theme::{BARS, BEATS_PER_BAR, CALM_BPM, CHORDS, MAJOR, MELODY, note},
};

const BEAT: f32 = 60.0 / CALM_BPM;
pub const LENGTH: f32 = (BARS * BEATS_PER_BAR) as f32 * BEAT;

/// Always there: fingers on felted strings.
pub fn guitar() -> Stereo {
    let mut random = Random::new(3);
    let mut out = Stereo::default();
    // Chord tones of the eight quavers, in steps of the scale: thumb, then fingers.
    const PATTERNS: [[Option<i32>; 8]; 3] = [
        [
            Some(0),
            None,
            Some(4),
            Some(8),
            Some(9),
            None,
            Some(8),
            Some(4),
        ],
        [
            Some(0),
            None,
            Some(6),
            Some(9),
            None,
            Some(8),
            Some(6),
            None,
        ],
        [
            Some(0),
            Some(4),
            None,
            Some(9),
            Some(8),
            None,
            Some(11),
            None,
        ],
    ];
    for (bar, root) in CHORDS.into_iter().enumerate() {
        // Low voicings: no root above A2.
        let root = if root > 3 { root - 7 } else { root };
        let pattern = PATTERNS[[0, 0, 1, 2][bar % 4]];
        for (quaver, step) in pattern.into_iter().enumerate() {
            let Some(step) = step else { continue };
            let midi = note(&MAJOR, root + step) as f32;
            let thumb = quaver == 0;
            let at = (bar * BEATS_PER_BAR) as f32 * BEAT
                + quaver as f32 * BEAT / 2.0
                + random.range(0.0, 0.018);
            let gain = if thumb { 0.5 } else { 0.3 } * random.range(0.8, 1.05);
            let sound = string(midi, if thumb { 3.6 } else { 2.2 }, 0.75);
            out.add(at, &sound, gain, (step as f32 - 5.0) * 0.05);
        }
    }
    out.room(14.0, 2.4, 0.35).looped(LENGTH).level(0.5)
}

/// When the player fishes: the melody, and a chord now and then.
pub fn piano() -> Stereo {
    let mut random = Random::new(5);
    let mut out = Stereo::default();
    for (beat, length, degree) in MELODY {
        let at = beat * BEAT + random.range(0.0, 0.02);
        let force = random.range(0.55, 0.85);
        let sound = tine(note(&MAJOR, degree) as f32, length * BEAT, force);
        out.add(at, &sound, 0.5 * force, 0.12);
    }
    for (bar, root) in CHORDS.into_iter().enumerate().skip(1).step_by(2) {
        for (i, step) in [2, 4, 6].into_iter().enumerate() {
            let degree = (root + step).rem_euclid(7);
            let at = (bar * BEATS_PER_BAR) as f32 * BEAT + i as f32 * 0.03;
            let sound = tine(note(&MAJOR, degree) as f32, 3.0 * BEAT, 0.4);
            out.add(at, &sound, 0.14, -0.2);
        }
    }
    // Slow tremolo from side to side. A whole number of turns: the loop stays seamless.
    let turns = (LENGTH * 2.4).round() / LENGTH;
    out.0 = shape(out.0, |t| 1.0 + 0.16 * (TAU * turns * t).sin());
    out.1 = shape(out.1, |t| 1.0 - 0.16 * (TAU * turns * t).sin());
    out.room(20.0, 3.0, 0.5).looped(LENGTH).level(0.5)
}

/// When something moves: round bass, breath of strings, brushes.
pub fn warmth() -> Stereo {
    let mut random = Random::new(7);
    let mut out = Stereo::default();
    let bar_length = BEATS_PER_BAR as f32 * BEAT;
    for (bar, root) in CHORDS.into_iter().enumerate() {
        let at = bar as f32 * bar_length;
        let root = if root > 2 { root - 7 } else { root };
        for (beat, step, length) in [(0.0, 0, 1.6), (2.5, 4, 1.2)] {
            let f = hertz(note(&MAJOR, root + step - 7) as f32);
            let sound = draw(length * BEAT + 0.2, |t| {
                let x = TAU * f * t;
                let end = ((length * BEAT + 0.2 - t) / 0.2).min(1.0);
                (t / 0.012).min(1.0)
                    * end
                    * (-t / 1.1).exp()
                    * (x.sin() + 0.28 * (2.0 * x).sin() + 0.08 * (3.0 * x).sin())
            });
            out.add(
                at + beat * BEAT,
                &sound,
                if step == 0 { 0.5 } else { 0.32 },
                0.0,
            );
        }
        for (i, step) in [0, 4, 9].into_iter().enumerate() {
            let f = hertz(note(&MAJOR, root + step) as f32);
            let length = bar_length + 1.6;
            let voice = draw(length, |t| {
                let swell = (t / 1.5).min(1.0) * ((length - t) / 1.6).clamp(0.0, 1.0);
                // Two slightly detuned saws, built from few harmonics.
                let saw = |f: f32| {
                    (1..=6)
                        .map(|k| (TAU * f * k as f32 * t).sin() / (k * k) as f32)
                        .sum::<f32>()
                };
                swell * swell * (saw(f * 1.002) + saw(f * 0.998))
            });
            out.add(at, &low(&voice, 900.0), 0.055, (i as f32 - 1.0) * 0.7);
        }
        for beat in [1.0, 3.0] {
            let noise = random.noise(0.35);
            let brush = shape(high(&band(&noise, 4200.0, 0.6), 1800.0), strike(0.03, 0.07));
            out.add(at + beat * BEAT, &brush, 0.16, 0.3);
        }
    }
    out.room(16.0, 2.2, 0.3).looped(LENGTH).level(0.5)
}
