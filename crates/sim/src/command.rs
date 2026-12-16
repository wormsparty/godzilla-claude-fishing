use bevy_math::Vec2;
use serde::{Deserialize, Serialize};

/// Stable player identifier, shared by every machine of a game.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct PlayerId(pub u8);

/// Buttons held during a tick. The simulation detects presses itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Buttons(pub u8);

impl Buttons {
    pub const PRIMARY: Self = Self(1 << 0);
    pub const SECONDARY: Self = Self(1 << 1);
    pub const RUN: Self = Self(1 << 2);
    pub const INTERACT: Self = Self(1 << 3);

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn set(&mut self, other: Self, held: bool) {
        if held {
            self.0 |= other.0;
        } else {
            self.0 &= !other.0;
        }
    }
}

/// Everything one player asks for during one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerCommand {
    pub player: PlayerId,
    /// Walk direction relative to the view: `x` right, `y` forward.
    pub movement: Vec2,
    /// View heading in radians around +Y. Zero looks along -Z.
    pub yaw: f32,
    /// View elevation in radians, positive upwards.
    pub pitch: f32,
    pub buttons: Buttons,
}

impl PlayerCommand {
    /// Commands may come from another machine: drop non-finite values and cap the walk direction.
    pub(crate) fn sanitized(mut self) -> Self {
        let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
        self.movement = if self.movement.is_finite() {
            self.movement.clamp_length_max(1.0)
        } else {
            Vec2::ZERO
        };
        self.yaw = finite(self.yaw);
        self.pitch = finite(self.pitch).clamp(-1.5, 1.5);
        self
    }
}
