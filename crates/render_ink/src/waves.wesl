// Movement of the sea at one instant. Same formulas as `sim/src/sea.rs`: change both together,
// a test of the `game` crate compares them. Plain WGSL without imports, so that the test can run it.

const MAX_WAVES: i32 = 6;
const MAX_SHOCKS: i32 = 8;

struct Sea {
    // Direction times wave number, amplitude, phase.
    waves: array<vec4<f32>, 6>,
    // Origin, radius, height.
    shocks: array<vec4<f32>, 8>,
    // Mean level, choppiness, half width of shock waves, clock of the drawing.
    shape: vec4<f32>,
    // Outer z, inner z, share of the waves kept inside.
    shelter: vec4<f32>,
}

// Gerstner waves: how far the water resting at (x, 0, z) has moved.
fn swell(sea: Sea, rest: vec2<f32>) -> vec3<f32> {
    let t = clamp((rest.y - sea.shelter.x) / (sea.shelter.y - sea.shelter.x), 0.0, 1.0);
    let strength = 1.0 + (sea.shelter.z - 1.0) * (t * t * (3.0 - 2.0 * t));
    var moved = vec3(0.0);
    for (var i = 0; i < MAX_WAVES; i++) {
        let wave = sea.waves[i];
        if wave.z == 0.0 {
            continue;
        }
        let angle = dot(wave.xy, rest) - wave.w;
        let amplitude = wave.z * strength;
        let along = normalize(wave.xy) * (cos(angle) * amplitude * sea.shape.y);
        moved += vec3(along.x, sin(angle) * amplitude, along.y);
    }
    return moved;
}

fn bump(s: f32) -> f32 {
    let inside = max(1.0 - s * s, 0.0);
    return inside * inside;
}

// What is left of a ring of water near the shore, 1 to 0: it breaks before the streets.
fn shore(rest: vec2<f32>) -> f32 {
    let t = clamp((min(length(rest) - 135.0, rest.y + 100.0) + 22.0) / 44.0, 0.0, 1.0);
    return 1.0 - t * t * (3.0 - 2.0 * t);
}

// Height added by the rings of water: a crest, then a shallower and longer trough behind it.
fn shocks(sea: Sea, rest: vec2<f32>) -> f32 {
    var height = 0.0;
    for (var i = 0; i < MAX_SHOCKS; i++) {
        let shock = sea.shocks[i];
        if shock.w == 0.0 {
            continue;
        }
        let s = (length(rest - shock.xy) - shock.z) / sea.shape.z;
        height += shock.w * (bump(s) - 0.35 * bump((s + 2.2) / 1.4));
    }
    return height * shore(rest);
}
