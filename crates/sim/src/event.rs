use serde::{Deserialize, Serialize};

use crate::{Act, BoatId, PlayerId};

/// Something that happened during a tick, for rendering, sound and camera.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SimEvent {
    ActStarted(Act),
    /// The button was pressed with nothing in reach.
    Interacted(PlayerId),
    Boarded(PlayerId, BoatId),
    Landed(PlayerId, BoatId),
}
