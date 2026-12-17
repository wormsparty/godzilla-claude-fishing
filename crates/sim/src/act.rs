use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

use crate::SimEvent;

/// The six acts of a game, in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Act {
    #[default]
    Calm,
    Omens,
    Emergence,
    Devastation,
    Counterattack,
    Exit,
}

impl Act {
    pub const ALL: [Act; 6] = [
        Act::Calm,
        Act::Omens,
        Act::Emergence,
        Act::Devastation,
        Act::Counterattack,
        Act::Exit,
    ];

    /// From the 1-based number used in the design document and on the command line.
    pub fn from_number(number: u32) -> Option<Self> {
        Self::ALL.get(number.checked_sub(1)? as usize).copied()
    }

    /// 1-based number, the inverse of [`Act::from_number`].
    pub fn number(self) -> u32 {
        self as u32 + 1
    }
}

/// Current act and the tick at which it began.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActState {
    pub act: Act,
    pub since_tick: u64,
}

impl ActState {
    pub(crate) fn begin(&mut self, act: Act, tick: u64) -> SimEvent {
        *self = Self {
            act,
            since_tick: tick,
        };
        SimEvent::ActStarted(act)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip() {
        for act in Act::ALL {
            assert_eq!(Act::from_number(act.number()), Some(act));
        }
        assert_eq!(Act::from_number(0), None);
        assert_eq!(Act::from_number(7), None);
    }
}
