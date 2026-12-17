use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// The four colours of a scene, from darkest to lightest, and the sky that goes with them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// sRGB hexadecimal, such as `#14202B`.
    pub ink: String,
    pub shadow: String,
    pub main: String,
    pub light: String,
    /// 0 (clear) to 1 (overcast).
    pub cloud_cover: f32,
    /// 0 for fair weather clouds, 1 for storm clouds.
    pub cloud_darkness: f32,
}

/// A palette ready for the GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colors {
    pub slots: [Vec4; 4],
    pub weather: Vec2,
}

impl Palette {
    pub fn colors(&self) -> Result<Colors, HexColorError> {
        let slot = |hex: &str| Srgba::hex(hex).map(|color| LinearRgba::from(color).to_vec4());
        Ok(Colors {
            slots: [
                slot(&self.ink)?,
                slot(&self.shadow)?,
                slot(&self.main)?,
                slot(&self.light)?,
            ],
            weather: Vec2::new(self.cloud_cover, self.cloud_darkness),
        })
    }
}

impl Colors {
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            slots: std::array::from_fn(|i| self.slots[i].lerp(other.slots[i], t)),
            weather: self.weather.lerp(other.weather, t),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Transition {
    Fade { seconds: f32 },
    Wave { origin: Vec3, seconds: f32 },
}

/// Colours currently on screen. Change them with [`InkPalette::set`], [`fade_to`](Self::fade_to)
/// or [`wave_from`](Self::wave_from).
#[derive(Resource, Debug, Default)]
pub struct InkPalette {
    from: Colors,
    to: Colors,
    transition: Option<(Transition, f32)>,
}

impl InkPalette {
    pub fn set(&mut self, colors: Colors) {
        *self = Self {
            from: colors,
            to: colors,
            transition: None,
        };
    }

    /// Every colour drifts to the new one.
    pub fn fade_to(&mut self, colors: Colors, seconds: f32) {
        self.start(colors, Transition::Fade { seconds });
    }

    /// The new colours sweep the image from a point of the world.
    pub fn wave_from(&mut self, origin: Vec3, colors: Colors, seconds: f32) {
        self.start(colors, Transition::Wave { origin, seconds });
    }

    fn start(&mut self, colors: Colors, transition: Transition) {
        self.from = self.shown();
        self.to = colors;
        self.transition = Some((transition, 0.0));
    }

    /// Plain colours on screen, as if any wave had finished.
    pub fn shown(&self) -> Colors {
        match self.transition {
            Some((Transition::Fade { seconds }, elapsed)) => {
                // Starts and ends gently: one should not see when.
                let t = progress(elapsed, seconds);
                self.from.lerp(self.to, t * t * (3.0 - 2.0 * t))
            }
            _ => self.to,
        }
    }

    pub(crate) fn advance(&mut self, delta: f32) {
        if let Some((transition, elapsed)) = &mut self.transition {
            *elapsed += delta;
            let (Transition::Fade { seconds } | Transition::Wave { seconds, .. }) = *transition;
            if *elapsed >= seconds {
                self.set(self.to);
            }
        }
    }

    /// `from`, `to`, and the origin and progress of the wave, if any.
    pub(crate) fn frame(&self) -> (Colors, Colors, Option<(Vec3, f32)>) {
        match self.transition {
            Some((Transition::Wave { origin, seconds }, elapsed)) => (
                self.from,
                self.to,
                Some((origin, progress(elapsed, seconds))),
            ),
            _ => (self.shown(), self.shown(), None),
        }
    }
}

fn progress(elapsed: f32, seconds: f32) -> f32 {
    if seconds > 0.0 {
        (elapsed / seconds).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(value: f32) -> Colors {
        Colors {
            slots: [Vec4::splat(value); 4],
            weather: Vec2::splat(value),
        }
    }

    #[test]
    fn fade_reaches_its_target_and_can_be_interrupted() {
        let mut palette = InkPalette::default();
        palette.set(plain(0.0));
        palette.fade_to(plain(1.0), 2.0);
        palette.advance(1.0);
        assert_eq!(palette.frame().0, plain(0.5));
        palette.fade_to(plain(0.0), 1.0);
        assert_eq!(palette.frame().0, plain(0.5));
        palette.advance(5.0);
        assert_eq!(palette.frame(), (plain(0.0), plain(0.0), None));
    }

    #[test]
    fn wave_keeps_both_palettes_until_it_ends() {
        let mut palette = InkPalette::default();
        palette.set(plain(0.0));
        palette.wave_from(Vec3::X, plain(1.0), 2.0);
        palette.advance(0.5);
        assert_eq!(
            palette.frame(),
            (plain(0.0), plain(1.0), Some((Vec3::X, 0.25)))
        );
        palette.advance(2.0);
        assert_eq!(palette.frame(), (plain(1.0), plain(1.0), None));
    }
}
