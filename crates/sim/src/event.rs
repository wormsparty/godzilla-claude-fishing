use bevy_math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::{Act, BoatId, Cause, PlayerId, Species};

/// Something that happened during a tick, for rendering, sound and camera.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SimEvent {
    ActStarted(Act),
    /// The button was pressed with nothing in reach.
    Interacted(PlayerId),
    Boarded(PlayerId, BoatId),
    Landed(PlayerId, BoatId),
    Sat(PlayerId),
    Stood(PlayerId),
    Sipped(PlayerId),
    /// New station; 0 is silence.
    RadioTuned(PlayerId, u8),
    Cast(PlayerId),
    FloatLanded(PlayerId),
    /// The line is in, or fell on land.
    Retrieved(PlayerId),
    /// A small pull on the bait.
    Tugged(PlayerId),
    /// A false touch: the float shivers.
    Nibbled(PlayerId),
    /// The float goes under.
    Bit(PlayerId),
    /// The bite was not answered in time.
    MissedBite(PlayerId),
    /// Pulled too early or too often.
    Spooked(PlayerId),
    Hooked(PlayerId),
    LineBroke(PlayerId),
    Unhooked(PlayerId),
    Caught {
        player: PlayerId,
        species: Species,
        /// In centimetres.
        length: f32,
    },
    /// What pulled on the line took it.
    LineTaken(PlayerId),
    /// Everything falls silent.
    Hushed,
    /// The creature comes out of the sea.
    Rose(Vec3),
    /// First beat of the music of danger.
    Unleashed,
    /// The creature throws a lance of light from one of its horns, 0 to 5.
    Lanced {
        horn: u8,
        towards: Vec3,
    },
    /// A hand (0, 1) or a foot (2, 3) of the creature hits the ground.
    FootFell {
        foot: u8,
        at: Vec3,
    },
    /// The creature cries out; the place is that of its head, more or less.
    CriedOut(Vec3),
    /// A hand comes down as a blow.
    Struck(Vec3),
    /// A lance begins to burn a line on the ground or on the sea.
    Raked {
        from: Vec2,
        to: Vec2,
    },
    /// A building cracks, then falls, then its top hits the street. Index in [`crate::Bay::solids`].
    Cracked(u16),
    Toppled(u16),
    Crumbled {
        solid: u16,
        at: Vec3,
    },
    /// A stone lands, or wreckage that will float.
    Crashed {
        at: Vec3,
        afloat: bool,
    },
    Downed(PlayerId, Cause),
    /// Someone takes the handles of a harpoon winch.
    Manned(PlayerId, u8),
    /// A harpoon leaves this winch, bites, or falls.
    Fired(u8),
    Harpooned(u8),
    HarpoonLost(Vec3),
    /// The creature pulls on the cable of this winch.
    Pulled(u8),
    CableBroke(u8),
    /// The cable is in: it holds.
    Anchored(u8),
    /// A tank of the depot explodes, then everything.
    Burst {
        at: Vec3,
        great: bool,
    },
    /// The sea is closed again.
    Ended,
    /// Back at the last safe place, looking that way.
    Recovered(PlayerId, f32),
}
