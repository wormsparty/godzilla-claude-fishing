// The sea: displaced by the waves of `waves.wesl`, drawn with strokes, packed for the composite pass.
import bevy_pbr::render::{
    mesh_functions::{get_tag, get_world_from_local, mesh_position_local_to_world},
    mesh_view_bindings::{lights, view},
    shadows::fetch_directional_shadow,
    view_transformations::{position_world_to_clip, position_world_to_view},
};
import render_ink::packing::{ID_COUNT, Surface, noise, pack};
import render_ink::waves::{Sea, shocks, swell};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sea: Sea;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    // Where this water rests: strokes follow it.
    @location(2) rest: vec2<f32>,
    @location(3) @interpolate(flat) tag: u32,
}

// Far away the grid is too coarse for the swell; shock waves are wide enough.
fn moved(rest: vec2<f32>, kept: f32) -> vec3<f32> {
    return vec3(rest.x, sea.shape.x + shocks(sea, rest), rest.y) + swell(sea, rest) * kept;
}

@vertex
fn vertex(@builtin(instance_index) instance_index: u32, @location(0) position: vec3<f32>) -> Varyings {
    let world_from_local = get_world_from_local(instance_index);
    let rest = mesh_position_local_to_world(world_from_local, vec4(position, 1.0)).xz;
    let kept = 1.0 - smoothstep(180.0, 600.0, distance(rest, view.world_position.xz));
    let here = moved(rest, kept);
    let step = 0.5;
    let east = moved(rest + vec2(step, 0.0), kept);
    let south = moved(rest + vec2(0.0, step), kept);

    var out: Varyings;
    out.world_position = vec4(here, 1.0);
    out.position = position_world_to_clip(here);
    out.world_normal = normalize(cross(south - here, east - here));
    out.rest = rest;
    out.tag = get_tag(instance_index);
    return out;
}

// Light and ink. `lift` is how much the slope of the waves turns towards the sun.
// `threat`: 0 for a sea without any dark stroke, where only fish are dark. They grow with it.
fn drawing(p: vec2<f32>, distance: f32, lift: f32, clock: f32, metres_per_pixel: f32, threat: f32) -> vec2<f32> {
    // Strokes double in size each time they would become too small on screen.
    let level = max(log2(metres_per_pixel * 46.0), -1.4);
    let size = exp2(floor(level));
    let f = smoothstep(0.35, 0.65, fract(level));
    let drift = vec2(clock * 0.35, clock * 0.22);
    let warp = vec2(noise(p * 0.21 + drift * 0.3), noise(p * 0.21 + 19.0 - drift * 0.2)) * 2.4;
    let fine = noise((p + warp + drift) / size) * 0.65
        + noise((p - warp * 0.7 - drift * 1.3) / size * 2.1 + 7.0) * 0.35;
    let coarse = noise((p + warp + drift) / (size * 2.0)) * 0.65
        + noise((p - warp * 0.7 - drift * 1.3) / size * 1.05 + 7.0) * 0.35;
    let waves = mix(fine, coarse, f) + lift;
    // Large calm and rippled patches.
    let patches = noise(p * 0.035 + drift * 0.05) * 0.6 + noise(p * 0.011) * 0.4;
    let spread = mix(0.10, 0.24, patches);
    var light = 0.55;
    light += 0.45 * step(0.83 - spread * 0.55, waves);
    let absent = (1.0 - threat) * 0.5 + step(threat, 0.0);
    light -= 0.28 * step(waves, 0.12 + spread * 0.75 - absent);
    let ink = step(waves, 0.10 + spread * 0.42 - absent);
    // Too far to tell strokes apart.
    let far = smoothstep(350.0, 900.0, distance);
    return vec2(mix(light, 0.55, step(0.5, far)), ink * (1.0 - far));
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let normal = normalize(in.world_normal);
    let view_z = position_world_to_view(in.world_position.xyz).z;
    let depth = -view_z;
    let metres_per_pixel = 2.0 * depth / (view.clip_from_view[1][1] * 1080.0);

    var shaded = 0.0;
    var lift = 0.0;
    if lights.n_directional_lights > 0u {
        let up = vec3(0.0, 1.0, 0.0);
        let sun = lights.directional_lights[0].direction_to_light;
        shaded = 1.0 - step(0.02, fetch_directional_shadow(0u, in.world_position, up, view_z, in.position.xy));
        lift = clamp((dot(normal, sun) - sun.y) * 1.6, -0.35, 0.35);
    }
    let drawn = drawing(in.rest, depth, lift, sea.shape.w, metres_per_pixel, sea.shelter.w);

    var surface: Surface;
    surface.light = drawn.x - 0.24 * shaded;
    surface.ink = drawn.y;
    surface.id = f32(1u + (in.tag * 37u) % ID_COUNT);
    surface.depth = depth;
    surface.normal = normal;
    return pack(surface);
}
