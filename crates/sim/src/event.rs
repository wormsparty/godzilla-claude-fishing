use serde::{Deserialize, Serialize};

use crate::{Act, PlayerId};

/// Something that happened during a tick, for rendering, sound and camera.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SimEvent {
    ActStarted(Act),
    Interacted(PlayerId),
}
