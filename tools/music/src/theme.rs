//! The theme of the game, as scale degrees: calm in major, and later slow and dark for the danger.

/// Beats per minute of the calm theme.
pub const CALM_BPM: f32 = 72.0;
pub const BEATS_PER_BAR: usize = 4;
pub const BARS: usize = 24;

/// Semitones above the tonic, one octave from degree 0.
pub const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Minor with a second degree that leans on the tonic, for the danger.
pub const DARK: [i32; 7] = [0, 1, 3, 5, 7, 8, 10];
/// Beats per minute of the danger theme: `sim::BPM`, which times the lances.
pub const DANGER_BPM: f32 = 108.0;

/// D3.
pub const TONIC: i32 = 50;

/// MIDI note of a scale degree; 7 is the octave.
pub fn note(scale: &[i32; 7], degree: i32) -> i32 {
    TONIC + scale[degree.rem_euclid(7) as usize] + 12 * degree.div_euclid(7)
}

/// Root of the chord of each bar, as a degree. Three phrases of eight bars.
pub const CHORDS: [i32; BARS] = [
    0, 5, 3, 4, 0, 1, 3, 4, //
    0, 5, 3, 4, 2, 5, 1, 4, //
    5, 2, 3, 0, 1, 3, 4, 4,
];

/// Root under each pair of bars of the danger, in semitones above the lowest D.
/// Almost still: it only leaves the tonic for what grates against it.
pub const DANGER_ROOTS: [i32; BARS / 2] = [0, 5, 0, 1, 0, 5, 1, 7, 0, 1, 0, 6];

/// The melody: beat from the start, length in beats, degree above the tonic.
/// Two calls that rise, one long answer that comes back down. Silence is part of it.
pub const MELODY: [(f32, f32, i32); 41] = [
    // First phrase.
    (1.0, 1.0, 9),
    (2.0, 2.0, 11),
    (5.0, 1.0, 11),
    (6.0, 0.5, 12),
    (6.5, 2.5, 9),
    (13.0, 1.0, 8),
    (14.0, 2.0, 10),
    (17.0, 1.0, 9),
    (18.0, 1.0, 11),
    (19.0, 2.5, 14),
    (22.0, 2.0, 12),
    (25.0, 1.0, 11),
    (26.0, 0.5, 10),
    (26.5, 3.5, 8),
    // Second phrase, the same call, higher.
    (33.0, 1.0, 9),
    (34.0, 2.0, 11),
    (37.0, 1.0, 11),
    (38.0, 0.5, 12),
    (38.5, 2.5, 14),
    (42.0, 1.0, 13),
    (43.0, 1.0, 12),
    (45.0, 2.5, 11),
    (49.0, 1.0, 9),
    (50.0, 1.0, 11),
    (51.0, 1.5, 13),
    (53.0, 2.5, 12),
    (57.0, 1.0, 10),
    (58.0, 1.0, 8),
    (59.0, 3.5, 7),
    // The answer.
    (64.5, 1.0, 12),
    (65.5, 1.5, 11),
    (67.5, 2.5, 9),
    (72.5, 1.0, 10),
    (73.5, 1.5, 9),
    (75.5, 2.5, 7),
    (80.5, 1.0, 8),
    (81.5, 1.0, 10),
    (82.5, 1.5, 12),
    (84.5, 2.0, 10),
    (88.0, 2.0, 8),
    (90.0, 4.0, 11),
];
