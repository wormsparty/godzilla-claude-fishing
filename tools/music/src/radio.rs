//! What the little radio of the pier receives.

use std::f32::consts::TAU;

use crate::{
    sound::{
        Random, Stereo, add, band, draw, hertz, high, low, shape, silence, strike, string, tine,
    },
    theme::{BARS, BEATS_PER_BAR, CALM_BPM, CHORDS, MAJOR, MELODY, note},
};

/// Small loudspeaker, tired batteries, distant transmitter.
fn received(sound: &[f32], hiss: f32, seed: u32) -> Stereo {
    let mut random = Random::new(seed);
    let top = sound.iter().fold(1e-6f32, |a, b| a.max(b.abs()));
    let seconds = sound.len() as f32 / crate::sound::RATE;
    let noise = band(&random.noise(seconds + 0.1), 2400.0, 0.5);
    let fading = |t: f32| 0.85 + 0.15 * (TAU * t * 3.0 / seconds).sin();
    let driven: Vec<f32> = (sound.iter().zip(&noise).enumerate())
        .map(|(i, (s, n))| {
            let t = i as f32 / crate::sound::RATE;
            (s / top * 2.2 * fading(t)).tanh() + n * hiss * (1.6 - fading(t))
        })
        .collect();
    let out = low(&high(&high(&driven, 380.0), 300.0), 3100.0);
    Stereo::mono(out).crossfaded(0.02).level(0.5)
}

/// Reed organ note.
fn reed(midi: f32, seconds: f32) -> Vec<f32> {
    let f = hertz(midi);
    draw(seconds, |t| {
        let envelope = (t / 0.06).min(1.0) * ((seconds - t) / 0.08).clamp(0.0, 1.0);
        let beat = 1.0 + 0.12 * (TAU * 5.2 * t).sin();
        let voice = |f: f32| {
            (1..=7)
                .map(|k| (TAU * f * k as f32 * t).sin() / k as f32)
                .sum::<f32>()
        };
        envelope * beat * (voice(f) + voice(f * 1.006)) * 0.3
    })
}

/// Slow waltz for an accordion, in G minor.
pub fn waltz() -> Stereo {
    const BEAT: f32 = 60.0 / 104.0;
    // Root and third of each bar.
    const CHORDS: [(f32, [f32; 2]); 16] = [
        (43., [58., 62.]),
        (43., [58., 62.]),
        (48., [60., 63.]),
        (48., [60., 63.]),
        (50., [57., 60.]),
        (50., [57., 60.]),
        (43., [58., 62.]),
        (43., [58., 62.]),
        (51., [58., 63.]),
        (51., [58., 63.]),
        (46., [58., 62.]),
        (46., [58., 62.]),
        (48., [60., 63.]),
        (50., [57., 60.]),
        (43., [58., 62.]),
        (43., [58., 62.]),
    ];
    // Beat, length, note.
    const MELODY: [(f32, f32, f32); 30] = [
        (0., 2., 67.),
        (2., 1., 70.),
        (3., 2.5, 74.),
        (6., 2., 72.),
        (8., 1., 70.),
        (9., 2.5, 67.),
        (12., 1., 66.),
        (13., 1., 69.),
        (14., 1., 72.),
        (15., 2.5, 74.),
        (18., 2., 70.),
        (20., 1., 69.),
        (21., 2.5, 67.),
        (24., 2., 75.),
        (26., 1., 74.),
        (27., 1.5, 72.),
        (28.5, 1.5, 70.),
        (30., 2., 74.),
        (32., 1., 72.),
        (33., 2.5, 70.),
        (36., 1., 72.),
        (37., 1., 70.),
        (38., 1., 67.),
        (39., 1., 69.),
        (40., 1., 70.),
        (41., 1., 66.),
        (42., 4., 67.),
        (46.5, 0.5, 62.),
        (47., 0.5, 66.),
        (47.5, 0.5, 69.),
    ];
    let mut out = silence(48.0 * BEAT + 0.02);
    for (beat, length, midi) in MELODY {
        add(&mut out, beat * BEAT, &reed(midi, length * BEAT), 0.55);
    }
    for (bar, (root, thirds)) in CHORDS.into_iter().enumerate() {
        let at = bar as f32 * 3.0 * BEAT;
        add(&mut out, at, &reed(root, 0.8 * BEAT), 0.5);
        for beat in [1.0, 2.0] {
            for midi in thirds {
                add(&mut out, at + beat * BEAT, &reed(midi, 0.45 * BEAT), 0.2);
            }
        }
    }
    received(&out, 0.10, 21)
}

/// Late evening guitar, with a lot of echo, in A minor.
pub fn evening() -> Stereo {
    const BEAT: f32 = 60.0 / 84.0;
    const BARS: [[f32; 6]; 8] = [
        [45., 52., 57., 60., 64., 60.],
        [45., 52., 57., 60., 64., 60.],
        [41., 48., 57., 60., 65., 60.],
        [41., 48., 57., 60., 65., 60.],
        [43., 50., 55., 59., 62., 59.],
        [43., 50., 55., 59., 62., 59.],
        [40., 47., 56., 59., 64., 59.],
        [40., 47., 56., 59., 62., 56.],
    ];
    const LEAD: [(f32, f32); 14] = [
        (1., 76.),
        (2., 72.),
        (3., 71.),
        (5., 69.),
        (9., 77.),
        (10., 76.),
        (11., 72.),
        (13., 69.),
        (17., 74.),
        (18., 71.),
        (19., 67.),
        (25., 71.),
        (26., 68.),
        (28., 64.),
    ];
    let mut out = silence(32.0 * BEAT + 0.02);
    let length = out.len();
    for (bar, notes) in BARS.into_iter().enumerate() {
        for (i, midi) in notes.into_iter().enumerate() {
            let at = (bar as f32 * 4.0 + i as f32 * 2.0 / 3.0) * BEAT;
            add(&mut out, at, &string(midi, 1.4, 0.4), 0.4);
        }
    }
    for (beat, midi) in LEAD {
        for echo in 0..4 {
            let at = (beat + echo as f32 * 0.66) * BEAT;
            let gain = 0.8 * 0.45f32.powi(echo);
            add(&mut out, at, &string(midi, 1.8, 0.3), gain);
        }
    }
    out.truncate(length);
    received(&out, 0.14, 22)
}

/// Coast station: three pips, then a voice too far to be understood.
pub fn coast() -> Stereo {
    let mut random = Random::new(23);
    let mut out = silence(34.0);
    for i in 0..3 {
        let pip = draw(0.16, |t| {
            (TAU * 1000.0 * t).sin() * ((0.16 - t) / 0.01).min(1.0)
        });
        add(&mut out, 0.6 + i as f32 * 0.9, &pip, 0.35);
    }
    let mut at = 4.2;
    while at < 31.0 {
        // A sentence: its pitch goes down, then it breathes.
        let syllables = random.range(7.0, 15.0) as u32;
        for i in 0..syllables {
            let length = random.range(0.11, 0.24);
            let pitch = 118.0 - 26.0 * i as f32 / syllables as f32 + random.range(-7.0, 9.0);
            let formants = [
                (random.range(300.0, 720.0), 1.0),
                (random.range(900.0, 2100.0), 0.6),
                (2500.0, 0.25),
            ];
            let buzz = draw(length, |t| 2.0 * (pitch * t).fract() - 1.0);
            let mut syllable = silence(length);
            for (formant, gain) in formants {
                add(&mut syllable, 0.0, &band(&buzz, formant, 7.0), gain);
            }
            let peak = length * 0.35;
            let syllable = shape(syllable, crate::sound::bump(peak, length));
            add(&mut out, at, &syllable, 1.1);
            if random.unit() < 0.35 {
                let hiss = high(&random.noise(0.07), 2500.0);
                add(&mut out, at - 0.05, &shape(hiss, strike(0.02, 0.03)), 0.25);
            }
            at += length * random.range(0.85, 1.1);
        }
        at += random.range(0.5, 1.3);
    }
    out.truncate(crate::sound::samples(34.0));
    received(&out, 0.22, 24)
}

/// Between two stations.
pub fn tuning() -> Stereo {
    let mut random = Random::new(25);
    let noise = random.noise(0.7);
    let whistle = crate::sound::sweep(0.7, |t| 900.0 + 1500.0 * (TAU * 1.7 * t).sin().abs());
    let mut out = band(&noise, 1900.0, 0.6);
    add(&mut out, 0.0, &whistle, 0.12);
    // The knob.
    let click = shape(random.noise(0.03), strike(0.001, 0.004));
    add(&mut out, 0.0, &click, 1.5);
    Stereo::mono(shape(low(&out, 3200.0), |t| ((0.7 - t) / 0.25).min(1.0))).level(0.5)
}

/// The calm theme, as the radio receives it when something else begins to speak. Lasts 100 s:
/// intact at first, then slower, out of tune, torn.
pub fn omen() -> Stereo {
    const BEAT: f32 = 60.0 / CALM_BPM;
    const LENGTH: f32 = 100.0;
    let mut random = Random::new(27);
    // The theme, twice: the second time is never heard whole.
    let mut theme = silence(1.0);
    let whole = (BARS * BEATS_PER_BAR) as f32 * BEAT;
    for start in [0.0, whole] {
        for (beat, length, degree) in MELODY {
            let sound = tine(note(&MAJOR, degree) as f32, length * BEAT, 0.6);
            add(&mut theme, start + beat * BEAT, &sound, 0.6);
        }
        for (bar, root) in CHORDS.into_iter().enumerate() {
            let root = if root > 3 { root - 7 } else { root };
            for (i, step) in [0, 4, 7, 9].into_iter().enumerate() {
                let at = start + (bar * BEATS_PER_BAR + i) as f32 * BEAT;
                let sound = string(note(&MAJOR, root + step + 7) as f32, 1.6, 0.6);
                add(&mut theme, at, &sound, 0.35);
            }
        }
    }
    let wrong = |t: f32| (t / LENGTH).clamp(0.0, 1.0);
    let mut read = 0.0f64;
    let mut warped = draw(LENGTH, |t| {
        let w = wrong(t);
        let wow = (TAU * 0.7 * t).sin() + 0.5 * (TAU * 2.9 * t + 1.0).sin();
        let speed = 1.0 - 0.42 * w * w + 0.07 * w * wow;
        read += f64::from(speed);
        let (index, part) = (read as usize, read.fract() as f32);
        let at = |i: usize| theme.get(i).copied().unwrap_or(0.0);
        at(index) + (at(index + 1) - at(index)) * part
    });
    // Holes, more and more often, then bursts of static.
    let mut at = 14.0;
    while at < LENGTH - 2.0 {
        let hole = random.range(0.08, 0.2 + 0.9 * wrong(at));
        let first = crate::sound::samples(at);
        let last = crate::sound::samples(at + hole).min(warped.len());
        for sample in &mut warped[first..last] {
            *sample *= 0.08;
        }
        let burst = band(&random.noise(hole), random.range(900.0, 2600.0), 0.8);
        let gain = 0.5 + 1.1 * wrong(at);
        add(
            &mut warped,
            at,
            &shape(burst, strike(0.004, hole * 0.6)),
            gain,
        );
        at += random.range(1.0, 7.0 - 5.4 * wrong(at));
    }
    // Under the music, a slow pulse that does not belong to it.
    let pulse = draw(LENGTH, |t| {
        let w = ((t - 30.0) / 50.0).clamp(0.0, 1.0);
        let beat = (0.5 + 0.5 * (TAU * 0.45 * t).sin()).powi(6);
        w * beat * (TAU * 410.0 * t + 3.0 * (TAU * 31.0 * t).sin()).sin()
    });
    add(&mut warped, 0.0, &pulse, 0.35);
    warped.truncate(crate::sound::samples(LENGTH));
    received(&warped, 0.2, 28)
}
