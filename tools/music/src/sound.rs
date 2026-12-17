//! Small toolbox above `fundsp`: mono and stereo buffers, notes, noise, reverb, files.

use std::{
    f32::consts::TAU,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use fundsp::prelude64::{
    AudioUnit, Wave, bandpass_hz, highpass_hz, lowpass_hz, pluck, reverb_stereo, zero,
};

/// Enough for muffled instruments, and a third lighter than 48 kHz.
pub const RATE: f32 = 32_000.0;

pub type Mono = Vec<f32>;

pub fn samples(seconds: f32) -> usize {
    (seconds * RATE) as usize
}

pub fn silence(seconds: f32) -> Mono {
    vec![0.0; samples(seconds)]
}

pub fn hertz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// Deterministic noise: the same files come out each time.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761).max(1))
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.unit()
    }

    pub fn noise(&mut self, seconds: f32) -> Mono {
        (0..samples(seconds))
            .map(|_| self.range(-1.0, 1.0))
            .collect()
    }
}

/// Samples from a function of the time in seconds.
pub fn draw(seconds: f32, mut f: impl FnMut(f32) -> f32) -> Mono {
    (0..samples(seconds)).map(|i| f(i as f32 / RATE)).collect()
}

/// Sine whose frequency changes with time.
pub fn sweep(seconds: f32, frequency: impl Fn(f32) -> f32) -> Mono {
    let mut phase = 0.0;
    draw(seconds, |t| {
        phase = (phase + frequency(t) / RATE).fract();
        (phase * TAU).sin()
    })
}

pub fn shape(mut sound: Mono, envelope: impl Fn(f32) -> f32) -> Mono {
    for (i, sample) in sound.iter_mut().enumerate() {
        *sample *= envelope(i as f32 / RATE);
    }
    sound
}

/// Rises in `attack` seconds, then loses 63 % every `decay` seconds.
pub fn strike(attack: f32, decay: f32) -> impl Fn(f32) -> f32 {
    move |t| (t / attack).min(1.0) * (-(t - attack).max(0.0) / decay).exp()
}

/// Smooth bump from 0 to `length`, highest at `peak`.
pub fn bump(peak: f32, length: f32) -> impl Fn(f32) -> f32 {
    move |t| {
        let x = if t < peak {
            t / peak
        } else {
            1.0 - (t - peak) / (length - peak)
        }
        .clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }
}

pub fn add(target: &mut Mono, at: f32, sound: &[f32], gain: f32) {
    let first = samples(at.max(0.0));
    if target.len() < first + sound.len() {
        target.resize(first + sound.len(), 0.0);
    }
    for (sample, value) in target[first..].iter_mut().zip(sound) {
        *sample += value * gain;
    }
}

fn through(sound: &[f32], unit: &mut dyn AudioUnit) -> Mono {
    let wave = Wave::from_samples(f64::from(RATE), sound);
    wave.filter(wave.duration(), unit).channel(0).clone()
}

pub fn low(sound: &[f32], cutoff: f32) -> Mono {
    through(sound, &mut lowpass_hz(cutoff, 0.7))
}

pub fn high(sound: &[f32], cutoff: f32) -> Mono {
    through(sound, &mut highpass_hz(cutoff, 0.7))
}

pub fn band(sound: &[f32], center: f32, q: f32) -> Mono {
    through(sound, &mut bandpass_hz(center, q))
}

/// Felted string: a Karplus-Strong loop excited by soft noise.
pub fn string(midi: f32, seconds: f32, softness: f32) -> Mono {
    let wave = Wave::render(
        f64::from(RATE),
        f64::from(seconds),
        &mut (zero() >> pluck(hertz(midi), 0.42, softness)),
    );
    let end = seconds - 0.08;
    let release = move |t: f32| (1.0 - (t - end).max(0.0) / 0.08).clamp(0.0, 1.0);
    let mut sound = low(wave.channel(0), 1900.0);
    let peak = sound.iter().fold(1e-6f32, |a, b| a.max(b.abs()));
    sound.iter_mut().for_each(|s| *s /= peak);
    shape(sound, move |t| (t / 0.004).min(1.0) * release(t))
}

/// Electric piano: a tine that rings briefly above a round body.
pub fn tine(midi: f32, seconds: f32, force: f32) -> Mono {
    let f = hertz(midi);
    draw(seconds + 0.5, |t| {
        let release = (1.0 - (t - seconds).max(0.0) / 0.5).max(0.0);
        let body = (-t / (1.9 - (midi - 60.0) * 0.02).max(0.6)).exp();
        let bark = 1.3 * force * (-t / 0.35).exp() * (TAU * f * t).sin();
        let chime = 0.16 * force * (-t / 0.06).exp() * (TAU * f * 7.0 * t).sin();
        (t / 0.005).min(1.0) * body * release * release * (TAU * f * t + bark + chime).sin()
    })
}

/// Left and right.
#[derive(Default)]
pub struct Stereo(pub Mono, pub Mono);

impl Stereo {
    /// `pan`: -1 left, 1 right, equal power.
    pub fn add(&mut self, at: f32, sound: &[f32], gain: f32, pan: f32) {
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        add(&mut self.0, at, sound, gain * angle.cos());
        add(&mut self.1, at, sound, gain * angle.sin());
        let length = self.0.len().max(self.1.len());
        self.0.resize(length, 0.0);
        self.1.resize(length, 0.0);
    }

    pub fn mono(sound: Mono) -> Self {
        Self(sound.clone(), sound)
    }

    /// Adds a room around the sound. The tail lasts `time` seconds more.
    pub fn room(mut self, size: f32, time: f32, wet: f32) -> Self {
        let length = self.0.len() + samples(time);
        self.0.resize(length, 0.0);
        self.1.resize(length, 0.0);
        let mut wave = Wave::from_samples(f64::from(RATE), &self.0);
        wave.push_channel(&self.1);
        let tail = wave.filter(wave.duration(), &mut reverb_stereo(size, time, 0.65));
        for (dry, channel) in [(&mut self.0, 0), (&mut self.1, 1)] {
            for (sample, echo) in dry.iter_mut().zip(tail.channel(channel)) {
                *sample += echo * wet;
            }
        }
        self
    }

    /// Cuts to `seconds`, what rings after the end being heard at the start: a seamless loop.
    pub fn looped(mut self, seconds: f32) -> Self {
        let length = samples(seconds);
        for channel in [&mut self.0, &mut self.1] {
            channel.resize(channel.len().max(length), 0.0);
            let tail = channel.split_off(length);
            for (i, value) in tail.into_iter().enumerate() {
                channel[i % length] += value;
            }
        }
        self
    }

    /// Loop made of a texture: its end fades into what came before its start.
    pub fn crossfaded(mut self, fade: f32) -> Self {
        let fade = samples(fade);
        for channel in [&mut self.0, &mut self.1] {
            let length = channel.len() - fade;
            for i in 0..fade {
                let x = i as f32 / fade as f32;
                let tail = channel[length + i];
                channel[i] = channel[i] * x.sqrt() + tail * (1.0 - x).sqrt();
            }
            channel.truncate(length);
        }
        self
    }

    /// Peak brought to `peak`, 0 to 1.
    pub fn level(mut self, peak: f32) -> Self {
        let top = (self.0.iter().chain(&self.1)).fold(1e-6f32, |a, b| a.max(b.abs()));
        for sample in self.0.iter_mut().chain(&mut self.1) {
            *sample *= peak / top;
        }
        self
    }

    /// Encodes to Ogg Vorbis with `ffmpeg`.
    pub fn save(&self, path: &Path, quality: f32) -> Result<(), String> {
        let failed = |error: std::io::Error| format!("{}: {error}", path.display());
        let mut encoder = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "f32le", "-ar", "32000"])
            .args(["-ac", "2", "-i", "-", "-map_metadata", "-1"])
            // The same input always gives the same file.
            .args(["-flags:a", "+bitexact", "-fflags", "+bitexact"])
            .args(["-c:a", "libvorbis", "-q:a", &quality.to_string()])
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let bytes: Vec<u8> = (self.0.iter().zip(&self.1))
            .flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()].concat())
            .collect();
        if let Some(mut input) = encoder.stdin.take() {
            input.write_all(&bytes).map_err(failed)?;
        }
        let status = encoder.wait().map_err(failed)?;
        let rms = (self.0.iter().map(|s| s * s).sum::<f32>() / self.0.len() as f32).sqrt();
        println!(
            "{:<28} {:6.2} s  rms {:6.1} dB",
            path.file_name().unwrap_or_default().to_string_lossy(),
            self.0.len() as f32 / RATE,
            20.0 * rms.log10()
        );
        status
            .success()
            .then_some(())
            .ok_or_else(|| format!("{}: ffmpeg failed, is libvorbis available?", path.display()))
    }
}
