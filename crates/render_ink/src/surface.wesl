// Lit surfaces and water: light, hatching and identity, packed for the composite pass.
import bevy_pbr::render::{
    mesh_functions::{get_tag, get_world_from_local, mesh_normal_local_to_world, mesh_position_local_to_world},
    mesh_view_bindings::{lights, view},
    shadows::fetch_directional_shadow,
    view_transformations::{position_world_to_clip, position_world_to_view},
};
import render_ink::packing::{ID_COUNT, Surface, noise, pack};

const KIND_WATER: f32 = 1.0;
// Side of the stroke texture on screen, in texels (one texel is about one pixel).
const STROKE_TILE: f32 = 256.0;

struct InkMaterial {
    // x: brightness, y: hatch amount, z: kind, w: water clock
    params: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: InkMaterial;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var strokes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var strokes_sampler: sampler;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @if(INK_FLOW)
    @location(8) flow: vec2<f32>,
}

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) local_position: vec3<f32>,
    @location(3) local_normal: vec3<f32>,
    @location(4) @interpolate(flat) tag: u32,
    @if(INK_FLOW)
    @location(5) flow: vec2<f32>,
}

@vertex
fn vertex(vertex: Vertex) -> Varyings {
    let world_from_local = get_world_from_local(vertex.instance_index);
    // Hatching is anchored to the object, in metres.
    let scale = vec3(
        length(world_from_local[0].xyz),
        length(world_from_local[1].xyz),
        length(world_from_local[2].xyz),
    );
    var out: Varyings;
    out.world_position = mesh_position_local_to_world(world_from_local, vec4(vertex.position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
    out.local_position = vertex.position * scale;
    out.local_normal = vertex.normal;
    out.tag = get_tag(vertex.instance_index);
    @if(INK_FLOW)
    out.flow = vertex.flow;
    return out;
}

// Coordinates on the surface in metres, strokes running along x.
fn stroke_coordinates(in: Varyings) -> vec2<f32> {
    @if(INK_FLOW) {
        return in.flow;
    }
    @if(!INK_FLOW) {
        let p = in.local_position;
        let a = abs(in.local_normal);
        var uv = p.xz;
        if a.x > a.y && a.x > a.z {
            uv = p.zy;
        } else if a.z > a.y {
            uv = p.xy;
        }
        // About 35 degrees, the natural slant of a hand.
        return vec2(0.819 * uv.x + 0.574 * uv.y, -0.574 * uv.x + 0.819 * uv.y);
    }
}

// Two zoom levels of the same strokes, so that they stay on the object and keep their size on screen.
fn sample_strokes(uv: vec2<f32>, metres_per_tile: f32) -> f32 {
    let level = log2(metres_per_tile);
    let near = exp2(floor(level));
    let f = fract(level);
    let fine = textureSampleLevel(strokes, strokes_sampler, uv / near, 0.0).r;
    let coarse = textureSampleLevel(strokes, strokes_sampler, uv / (near * 2.0) + 0.37, 0.0).r;
    return max(fine * saturate(2.0 - 2.0 * f), coarse * saturate(2.0 * f));
}

fn hatch(in: Varyings, light: f32, metres_per_pixel: f32) -> f32 {
    let uv = stroke_coordinates(in) + f32(in.tag % 17u) * 0.31;
    let tile = STROKE_TILE * metres_per_pixel;
    let darkness = saturate((0.56 - light) / 0.5);
    let along = sample_strokes(uv, tile);
    let first = smoothstep(0.92 - darkness, 1.08 - darkness, along);
    let crossed = saturate(darkness * 1.7 - 0.95);
    let across = sample_strokes(vec2(uv.y * 0.94 + uv.x * 0.34, uv.x * 0.94 - uv.y * 0.34), tile);
    let second = smoothstep(0.92 - crossed, 1.08 - crossed, across);
    return max(first, second) * step(0.001, darkness);
}

fn water(p: vec2<f32>, distance: f32, clock: f32, metres_per_pixel: f32) -> vec2<f32> {
    // Strokes double in size each time they would become too small on screen.
    let level = max(log2(metres_per_pixel * 46.0), -0.5);
    let size = exp2(floor(level));
    let f = smoothstep(0.35, 0.65, fract(level));
    let drift = vec2(clock * 0.35, clock * 0.22);
    let warp = vec2(noise(p * 0.21 + drift * 0.3), noise(p * 0.21 + 19.0 - drift * 0.2)) * 2.4;
    let fine = noise((p + warp + drift) / size) * 0.65
        + noise((p - warp * 0.7 - drift * 1.3) / size * 2.1 + 7.0) * 0.35;
    let coarse = noise((p + warp + drift) / (size * 2.0)) * 0.65
        + noise((p - warp * 0.7 - drift * 1.3) / size * 1.05 + 7.0) * 0.35;
    let waves = mix(fine, coarse, f);
    // Large calm and rippled patches.
    let patches = noise(p * 0.035 + drift * 0.05) * 0.6 + noise(p * 0.011) * 0.4;
    let spread = mix(0.10, 0.24, patches) ;
    var light = 0.55;
    light += 0.45 * step(0.83 - spread * 0.55, waves);
    light -= 0.28 * step(waves, 0.12 + spread * 0.75);
    let ink = step(waves, 0.10 + spread * 0.42);
    // Too far to tell strokes apart.
    let far = smoothstep(350.0, 900.0, distance);
    return vec2(mix(light, 0.55, step(0.5, far)), ink * (1.0 - far));
}

@fragment
fn fragment(in: Varyings) -> @location(0) vec4<f32> {
    let normal = normalize(in.world_normal);
    let view_z = position_world_to_view(in.world_position.xyz).z;
    let depth = -view_z;
    // World size of a pixel of a 1080-line image: strokes keep the same share of any screen.
    let metres_per_pixel = 2.0 * depth / (view.clip_from_view[1][1] * 1080.0);

    var sun = 0.0;
    if lights.n_directional_lights > 0u {
        let facing = dot(normal, lights.directional_lights[0].direction_to_light);
        if facing > 0.0 {
            sun = facing * fetch_directional_shadow(0u, in.world_position, normal, view_z, in.position.xy);
        }
    }

    var surface: Surface;
    if material.params.z == KIND_WATER {
        let drawn = water(in.world_position.xz, depth, material.params.w, metres_per_pixel);
        let shaded = 1.0 - step(0.02, sun);
        surface.light = drawn.x - 0.24 * shaded;
        surface.ink = drawn.y;
    } else {
        let sky = normal.y * 0.5 + 0.5;
        surface.light = saturate(material.params.x * (0.10 + 0.24 * sky + 0.80 * sqrt(sun) * step(0.02, sun)));
        surface.ink = hatch(in, surface.light, metres_per_pixel) * material.params.y;
    }
    surface.id = f32(1u + (in.tag * 37u) % ID_COUNT);
    surface.depth = depth;
    surface.normal = normal;
    return pack(surface);
}
