//! Theme of the danger at 108 BPM, felt at half that speed: an enormous bass that hardly moves,
//! blows far apart, and the calm melody, twice as slow, two octaves lower.
//! Five layers of the same length, started together on the first beat.

use std::f32::consts::{PI, TAU};

use crate::{
    sound::{
        Mono, Random, Stereo, add, band, bump, draw, hertz, low, shape, silence, strike, sweep,
    },
    theme::{BARS, BEATS_PER_BAR, DANGER_BPM, DANGER_ROOTS, DARK, MELODY, note},
};

const BEAT: f32 = 60.0 / DANGER_BPM;
const BAR: f32 = BEATS_PER_BAR as f32 * BEAT;
const LENGTH: f32 = BARS as f32 * BAR;
const STEP: f32 = BEAT / 4.0;

fn drive(sound: &[f32], amount: f32) -> Mono {
    sound.iter().map(|s| (s * amount).tanh()).collect()
}

/// Two saws slightly apart, with their corners rounded so that they do not fold back.
fn saws(f: f32, seconds: f32, spread: f32) -> Mono {
    let step = f / crate::sound::RATE;
    let saw = move |phase: f32| {
        let p = phase.rem_euclid(1.0);
        let corner = if p < step {
            let x = p / step;
            2.0 * x - x * x - 1.0
        } else if p > 1.0 - step {
            let x = (p - 1.0) / step;
            x * x + 2.0 * x + 1.0
        } else {
            0.0
        };
        2.0 * p - 1.0 - corner
    };
    draw(seconds, |t| {
        0.5 * (saw(f * (1.0 + spread) * t) + saw(f * (1.0 - spread) * t + 0.37))
    })
}

/// The lowest D, as a MIDI note: 37 Hz.
const ABYSS: i32 = 26;

/// Root under a bar, near the lowest D.
fn root(bar: usize) -> f32 {
    (ABYSS + DANGER_ROOTS[bar / 2]) as f32
}

/// A growl held for a time: saws whose throat opens slowly, then closes.
fn growl(midi: f32, seconds: f32, open: f32, random: &mut Random) -> Mono {
    let f = hertz(midi);
    let end = move |t: f32| (t / 0.012).min(1.0) * ((seconds - t) / 0.18).clamp(0.0, 1.0);
    // Three voices that rub against each other.
    let mut raw = saws(f, seconds, 0.0045);
    add(&mut raw, 0.0, &saws(f * 2.0, seconds, 0.007), 0.5);
    let dark = low(&raw, 190.0);
    let throat = low(&raw, open);
    let swell = move |t: f32| 0.25 + 0.75 * (PI * (t / seconds).clamp(0.0, 1.0)).sin();
    let mut sound = shape(drive(&dark, 2.2), |_| 0.8);
    add(&mut sound, 0.0, &shape(drive(&throat, 4.0), swell), 0.62);
    // Gravel: what one hears of it on small speakers.
    let gravel = band(&random.noise(seconds), 420.0, 1.2);
    let teeth = move |t: f32| swell(t) * (0.5 + 0.5 * (TAU * f * 0.5 * t).sin()).powi(3);
    add(&mut sound, 0.0, &shape(gravel, teeth), 0.4);
    let sub = draw(seconds, |t| (TAU * f * t).sin());
    add(&mut sound, 0.0, &sub, 0.55);
    // It strikes, then holds back, so that the blows have room.
    let weight = move |t: f32| end(t) * (0.5 + 0.5 * (-t / 0.45).exp());
    shape(drive(&sound, 0.9), weight)
}

/// The weight of the whole theme: one long growl, then two blows that pull to the next bar.
pub fn bass() -> Stereo {
    let mut random = Random::new(67);
    let mut out = Stereo::default();
    for bar in 0..BARS {
        let at = bar as f32 * BAR;
        let here = root(bar);
        let notes: &[(f32, f32, f32, f32)] = match bar % 4 {
            // Beat, length, semitones above the root, opening of the throat.
            0 | 2 => &[(0.0, 3.9, 0.0, 700.0)],
            1 => &[(0.0, 2.4, 0.0, 480.0), (2.5, 1.4, 0.0, 950.0)],
            _ => &[
                (0.0, 1.4, 0.0, 600.0),
                (1.5, 0.9, 0.0, 800.0),
                (2.5, 1.4, 1.0, 1200.0),
            ],
        };
        for &(beat, length, above, open) in notes {
            let sound = growl(here + above, length * BEAT, open, &mut random);
            out.add(at + beat * BEAT, &sound, 1.0, 0.0);
        }
    }
    out.looped(LENGTH).level(0.8)
}

/// Skins as large as a room, and iron. Never in a hurry.
pub fn drums() -> Stereo {
    let mut random = Random::new(71);
    let mut skin = |f: f32, force: f32| {
        let body = sweep(1.4, move |t| f * (1.0 + 0.9 * (-t / 0.035).exp()));
        let mut sound = drive(&shape(body, strike(0.003, 0.34)), 2.4);
        let slap = shape(low(&random.noise(0.3), 900.0), strike(0.002, 0.035));
        add(&mut sound, 0.0, &slap, 2.2 * force);
        Stereo::mono(sound).room(70.0, 2.6, 0.35)
    };
    let deep = skin(41.0, 1.0);
    let toms = [skin(62.0, 0.7), skin(74.0, 0.7), skin(88.0, 0.7)];
    // A hull struck with a hammer, at the other end of the harbour.
    let iron = {
        let mut hit = shape(low(&random.noise(0.4), 1400.0), strike(0.002, 0.07));
        for (f, gain, decay) in [
            (113.0f32, 0.9, 0.7),
            (187.0, 0.6, 0.5),
            (311.0, 0.35, 0.4),
            (496.0, 0.2, 0.28),
            (823.0, 0.1, 0.16),
        ] {
            add(
                &mut hit,
                0.0,
                &shape(sweep(2.0, move |_| f), strike(0.002, decay)),
                gain,
            );
        }
        Stereo::mono(drive(&hit, 1.4)).room(80.0, 4.0, 0.8)
    };
    let mut out = Stereo::default();
    let mut play = |at: f32, sound: &Stereo, gain: f32, lean: f32| {
        out.add(at, &sound.0, gain * (1.0 - lean), -1.0);
        out.add(at, &sound.1, gain * (1.0 + lean), 1.0);
    };
    for bar in 0..BARS {
        let at = bar as f32 * BAR;
        play(at, &deep, 1.0, 0.0);
        // The second heartbeat.
        play(at + 0.5 * BEAT, &deep, 0.45, 0.0);
        play(at + 2.0 * BEAT, &iron, 0.85, 0.15);
        if bar % 2 == 1 {
            play(at + 2.5 * BEAT, &deep, 0.7, 0.0);
            play(at + 3.5 * BEAT, &toms[0], 0.45, -0.3);
        }
        if bar % 8 == 7 {
            for i in 0..8 {
                let gain = 0.25 + 0.07 * i as f32;
                let which = [2, 2, 1, 1, 2, 1, 0, 0][i];
                let lean = 0.35 - 0.1 * i as f32;
                play(at + 2.0 * BEAT + i as f32 * STEP, &toms[which], gain, lean);
            }
        }
    }
    out.looped(LENGTH).level(0.85)
}

/// One low note that never stops: a machine, or an alarm too deep to be one.
pub fn pulse() -> Stereo {
    let mut out = Stereo::default();
    for i in 0..BARS * 8 {
        let bar = i / 8;
        // Pedal on the tonic, whatever the bass does.
        let f = hertz((ABYSS + 12) as f32);
        let t = i as f32 / 8.0;
        // The filter opens over eight bars, then falls back.
        let open = 260.0 + 620.0 * (t % 8.0 / 8.0).powi(2);
        let raw = low(&saws(f, BEAT * 0.5, 0.006), open);
        let force = [1.0, 0.5, 0.6, 0.85, 0.5, 0.6, 0.9, 0.55][i % 8];
        let sound = drive(&shape(raw, strike(0.006, 0.11)), 2.0);
        let at = t * BAR;
        out.add(at, &sound, force, 0.0);
        let side = if i % 2 == 0 { -0.7 } else { 0.7 };
        out.add(at + 3.0 * STEP, &sound, 0.3 * force, side);
        // Every other phrase, the semitone above answers.
        if bar % 4 == 3 && i % 8 >= 6 {
            let raw = low(&saws(f * 1.0595, BEAT * 0.5, 0.006), open);
            out.add(at, &shape(raw, strike(0.006, 0.11)), 0.7, -side);
        }
    }
    out.room(40.0, 2.0, 0.25).looped(LENGTH).level(0.6)
}

/// The melody one hummed while fishing, so slow and low that one does not know it at once.
/// Silent for the last eight bars.
pub fn horns() -> Stereo {
    const SLOWER: f32 = 2.0;
    let mut out = Stereo::default();
    for (beat, length, degree) in MELODY {
        if beat >= 32.0 {
            break;
        }
        let midi = note(&DARK, degree - 14) as f32;
        let seconds = length * SLOWER * BEAT + 0.5;
        for (above, gain, pan) in [(0.0, 1.0, -0.35), (0.0, 1.0, 0.35), (-12.0, 0.8, 0.0)] {
            let raw = saws(hertz(midi + above + 0.12 * pan), seconds, 0.004);
            // Brass: brighter as it gets louder.
            let soft = low(&raw, 330.0);
            let loud = low(&raw, 1700.0);
            let breath =
                move |t: f32| (t / 0.22).min(1.0).powi(2) * ((seconds - t) / 0.45).clamp(0.0, 1.0);
            let blare = move |t: f32| breath(t) * (0.2 + 0.8 * (t / (0.7 * seconds)).min(1.0));
            let mut sound = shape(soft, breath);
            add(&mut sound, 0.0, &shape(loud, blare), 1.0);
            out.add(beat * SLOWER * BEAT, &drive(&sound, 1.7), 0.5 * gain, pan);
        }
    }
    // The last note dies before the end.
    out.room(80.0, 4.5, 0.6).looped(LENGTH).level(0.7)
}

/// Men's voices on an empty chord, and above them two that do not agree.
pub fn choir() -> Stereo {
    let mut random = Random::new(73);
    let mut out = Stereo::default();
    let voices: [(f32, f32); 5] = [
        (24.0, 1.0),
        (31.0, 0.8),
        (36.0, 0.5),
        // A semitone apart.
        (43.0, 0.22),
        (44.0, 0.22),
    ];
    for pair in 0..BARS / 2 {
        let here = root(pair * 2);
        let seconds = 2.0 * BAR + 1.6;
        for (above, loud) in voices {
            // The high ones do not follow the bass.
            let midi = if above > 40.0 {
                ABYSS as f32 + above
            } else {
                here + above
            };
            for pan in [-0.7, 0.7] {
                let drift = 1.0 + random.range(-0.006, 0.006);
                let f = hertz(midi) * drift;
                let shiver = random.range(3.8, 4.8);
                let mut phase = 0.0f32;
                let throat = draw(seconds, |t| {
                    let pitch = f * (1.0 + 0.004 * (TAU * shiver * t).sin());
                    phase = (phase + pitch / crate::sound::RATE).fract();
                    2.0 * phase - 1.0
                });
                let mut voice = silence(seconds);
                // A closed "oh".
                for (formant, gain) in [(380.0, 1.0), (720.0, 0.45), (2300.0, 0.05)] {
                    add(&mut voice, 0.0, &band(&throat, formant, 4.0), gain);
                }
                let swell =
                    |t: f32| (t / 1.5).min(1.0).powi(2) * ((seconds - t) / 1.6).clamp(0.0, 1.0);
                out.add(
                    pair as f32 * 2.0 * BAR,
                    &shape(voice, swell),
                    loud * 0.3,
                    pan,
                );
            }
        }
    }
    out.room(90.0, 5.0, 0.8).looped(LENGTH).level(0.6)
}

/// The first beat: the ground gives way under an enormous horn.
pub fn drop() -> Stereo {
    let mut random = Random::new(79);
    let mut out = Stereo::default();
    let fall = sweep(3.6, |t| 30.0 + 55.0 * (-t / 0.14).exp());
    out.add(0.0, &drive(&shape(fall, strike(0.003, 1.1)), 2.6), 1.0, 0.0);
    for pan in [-0.8, 0.8] {
        let dust = low(&random.noise(3.2), 900.0);
        out.add(0.0, &shape(dust, strike(0.004, 0.7)), 0.5, pan);
    }
    // Tonic, fifth, and the semitone that spoils them.
    for (i, above) in [0, 7, 12, 13, 24].into_iter().enumerate() {
        let f = hertz((ABYSS + above) as f32);
        let raw = low(&saws(f, 3.8, 0.006), 820.0);
        let pan = -0.5 + 0.25 * i as f32;
        let horn = drive(&shape(raw, bump(0.12, 3.7)), 2.2);
        out.add(0.0, &horn, [0.5, 0.35, 0.35, 0.2, 0.12][i], pan);
    }
    out.room(90.0, 5.0, 0.6).level(0.95)
}
