// Lit surfaces: light, hatching and identity, packed for the composite pass.
import bevy_pbr::render::{
    mesh_functions::{get_tag, get_world_from_local, mesh_normal_local_to_world, mesh_position_local_to_world},
    mesh_view_bindings::{lights, view},
    shadows::fetch_directional_shadow,
    view_transformations::{position_world_to_clip, position_world_to_view},
};
@if(SKINNED)
import bevy_pbr::render::skinning::{skin_model, skin_normals};
import render_ink::packing::{ID_COUNT, LOOMING, Surface, pack};

// Side of the stroke texture on screen, in texels (one texel is about one pixel).
const STROKE_TILE: f32 = 256.0;

struct InkMaterial {
    // x: brightness, y: hatch amount, z: own light, 0 for none, w: 1 for what looms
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
    @if(SKINNED)
    @location(9) joints: vec4<u32>,
    @if(SKINNED)
    @location(10) weights: vec4<f32>,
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
    @if(SKINNED)
    let world_from_local = skin_model(vertex.joints, vertex.weights, vertex.instance_index);
    @if(!SKINNED)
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
    @if(SKINNED) {
        out.world_normal = skin_normals(world_from_local, vertex.normal);
    }
    @if(!SKINNED) {
        out.world_normal = mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
    }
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
    let sky = normal.y * 0.5 + 0.5;
    surface.light = saturate(material.params.x * (0.10 + 0.24 * sky + 0.80 * sqrt(sun) * step(0.02, sun)));
    surface.ink = hatch(in, surface.light, metres_per_pixel) * material.params.y;
    if material.params.z > 0.0 {
        surface.light = 2.0 + material.params.z;
        surface.ink = 0.0;
    }
    surface.id = f32(1u + (in.tag * 37u) % ID_COUNT);
    if material.params.w > 0.0 {
        surface.id = LOOMING;
    }
    surface.depth = depth;
    surface.normal = normal;
    return pack(surface);
}
