// Turns the packed 3D pass into the final drawing: palette, halftone, outlines, haze and sky.
// The only colours written are those of the two palettes, blended over a pixel to soften edges.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import render_ink::packing::{LOOMING, Surface, hash, noise, unpack};

const INK: i32 = 0;
const SHADOW: i32 = 1;
const MAIN: i32 = 2;
const LIGHT: i32 = 3;

struct InkComposite {
    palette_from: array<vec4<f32>, 4>,
    palette_to: array<vec4<f32>, 4>,
    // Cloud cover, cloud darkness; `from` in xy, `to` in zw.
    weather: vec4<f32>,
    // View ray basis: the ray is forward + ndc.x * right + ndc.y * up.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    sun: vec4<f32>,
    // xyz: direction of the origin of the colour wave, w: angle reached by its front
    wave: vec4<f32>,
    // Start of the three haze planes, in metres.
    haze: vec4<f32>,
    // x: outline radius (px), y: line wobble (px), z: halftone cell (px), w: pixels per 1080th of height
    style: vec4<f32>,
    // x: line boiling step, y: clouds clock, z: height of the eye
    clock: vec4<f32>,
}

@group(0) @binding(0) var surfaces: texture_2d<f32>;
@group(0) @binding(1) var surfaces_sampler: sampler;
@group(0) @binding(2) var<uniform> ink: InkComposite;

fn load(pixel: vec2<f32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(surfaces));
    return textureLoad(surfaces, clamp(vec2<i32>(pixel), vec2(0), size - 1), 0);
}

// 0 to 1, high at the centre of the dots of a 45 degree screen.
fn dots(pixel: vec2<f32>) -> f32 {
    let p = vec2(pixel.x + pixel.y, pixel.x - pixel.y) * 0.7071 / ink.style.z;
    return 1.0 - length(fract(p) - 0.5) * 1.4142;
}

// Three flat tones, with dots only in the half-tone between shadow and main.
fn tone(light: f32, pixel: vec2<f32>) -> i32 {
    if light > 0.70 {
        return LIGHT;
    }
    if light < 0.07 {
        return INK;
    }
    let half_tone = (light - 0.30) / 0.11;
    if half_tone >= 1.0 || (half_tone > 0.0 && 1.0 - dots(pixel) < half_tone) {
        return MAIN;
    }
    return SHADOW;
}

struct Cloud {
    // How far inside the cloud, in radians; negative outside.
    inside: f32,
    // Light on the puff drawn here, -1 to 1.
    lit: f32,
}

// Clouds are drawn from the side, like stage scenery: puffs side by side on a flat base.
fn cloud(heading: f32, height: f32, weather: vec2<f32>) -> Cloud {
    let turn = 6.283185;
    var best = Cloud(-1.0, 0.0);
    let sun_side = sign(sin(atan2(ink.sun.x, -ink.sun.z) - heading));
    for (var layer = 0; layer < 3; layer++) {
        let l = f32(layer);
        let count = 9.0 - 2.0 * l;
        let width = turn / count;
        // Higher clouds are closer, hence larger and faster.
        let x = heading + turn + ink.clock.y * (0.5 + 0.5 * l) + l * 1.3;
        let base = 0.085 + 0.17 * l;
        if height < base - 0.01 || height > base + 0.36 {
            continue;
        }
        let cell = floor(x / width);
        for (var side = -1.0; side <= 1.0; side += 1.0) {
            let index = cell + side;
            let seed = vec2((index + count) % count, l * 17.0 + 3.0);
            // Clouds grow when the sky changes, instead of appearing.
            let grown = saturate((weather.x - hash(seed)) / 0.05);
            if grown <= 0.0 {
                continue;
            }
            let centre = (index + 0.5 + (hash(seed + 5.0) - 0.5) * 0.5) * width;
            let span = width * mix(0.26, 0.5, hash(seed + 9.0)) * (0.75 + 0.5 * weather.y) * grown;
            let ground = base + (hash(seed + 2.0) - 0.5) * 0.05;
            if abs(x - centre) > span * 1.6 || height < ground {
                continue;
            }
            for (var puff = 0.0; puff < 9.0; puff += 1.0) {
                let roll = hash(seed + puff * 1.7 + 20.0);
                // Two rows: a wide foot, then domes piled up near the middle.
                let dome = step(5.0, puff);
                let t = mix(puff * 0.34 - 0.85, (puff - 6.5) * 0.28, dome) + (roll - 0.5) * 0.2;
                let swell = 1.0 - t * t * 0.55;
                let r = span * mix(0.20, 0.24, dome) * swell * (0.65 + 0.75 * hash(seed + puff * 2.9 + 31.0));
                let rise = mix(0.35 * r, span * (0.18 + 0.16 * roll), dome);
                let at = vec2(centre + t * span, ground + rise);
                let offset = vec2(x, height) - at;
                let inside = r - length(offset);
                if inside > max(best.inside, 0.0) || (best.inside <= 0.0 && inside > best.inside) {
                    best = Cloud(inside, dot(offset / r, normalize(vec2(sun_side, 0.9))));
                }
            }
        }
    }
    return best;
}

// For each weather: a palette index, and whether the pen draws here.
struct Sky {
    fair: vec2<i32>,
    storm: vec2<i32>,
}

fn sky(ray: vec3<f32>, pixel: vec2<f32>, weather: vec2<f32>) -> Sky {
    let height = asin(clamp(ray.y, -1.0, 1.0));
    if dot(ray, ink.sun.xyz) > 0.9988 {
        return Sky(vec2(LIGHT, 0), vec2(LIGHT, 0));
    }
    var base = MAIN;
    let glow = (0.36 - height) / 0.20;
    if glow > 1.0 || (glow > 0.0 && dots(pixel) > 1.0 - glow) {
        base = LIGHT;
    }
    let here = cloud(atan2(ray.x, -ray.z), height, weather);
    if here.inside <= 0.0 {
        return Sky(vec2(base, 0), vec2(base, 0));
    }
    let outline = here.inside < mix(0.0016, 0.0032, weather.y);
    // Storm: dark masses with a lit rim and hatched hollows.
    let slant = fract((pixel.x * 0.45 + pixel.y) / (8.0 * ink.style.w) + noise(pixel / 60.0) * 0.5);
    let hollow = saturate(0.25 - here.lit);
    let storm = vec2(select(SHADOW, MAIN, here.lit > 0.62), select(0, 1, outline || slant < hollow * 0.8));
    let shade = saturate((0.12 - here.lit) * 1.6);
    let fair = select(LIGHT, MAIN, dots(pixel) > 1.0 - shade * 0.8);
    return Sky(vec2(select(fair, SHADOW, outline), 0), storm);
}

fn haze_level(distance: f32, pixel: vec2<f32>) -> i32 {
    let ragged = distance * (0.94 + 0.12 * noise(pixel * vec2(0.006, 0.05) / ink.style.w));
    return i32(ragged > ink.haze.x) + i32(ragged > ink.haze.y) + i32(ragged > ink.haze.z);
}

struct Lines {
    ink: f32,
    // 1 for a silhouette, 0 for a crease.
    edge: f32,
    distance: f32,
}

// Joints of a flat surface (planks, slabs) so close to each other that they would fill it with ink.
fn crowded(pixel: vec2<f32>, reach: vec2<f32>, a: Surface, b: Surface) -> bool {
    let after = unpack(load(pixel + reach * 3.5));
    let before = unpack(load(pixel - reach * 3.5));
    return (after.id != a.id && dot(after.normal, a.normal) > 0.95)
        || (before.id != b.id && dot(before.normal, b.normal) > 0.95);
}

// Outlines: thick where the depth jumps, thin on creases and contacts.
fn outlines(pixel: vec2<f32>, here: Surface) -> Lines {
    let pressure = 0.55 + 0.9 * noise(pixel / (46.0 * ink.style.w) + ink.clock.x * 3.7);
    let outer = max(ink.style.x * pressure, 1.0);
    let inner = max(ink.style.x * 0.42 * pressure, 0.75);
    // 1 / depth is linear in screen space on a plane: its second difference ignores slanted planes.
    let here_inverse = select(0.0, 1.0 / here.depth, here.id > 0.0);

    var found = 0.0;
    var nearest = here_inverse;
    let axes = array<vec2<f32>, 4>(
        vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.7071, 0.7071), vec2(0.7071, -0.7071),
    );
    for (var i = 0; i < 4; i++) {
        let a = load(pixel + axes[i] * outer);
        let b = load(pixel - axes[i] * outer);
        let ia = select(0.0, 1.0 / a.b, a.g >= 1.0);
        let ib = select(0.0, 1.0 / b.b, b.g >= 1.0);
        let top = max(max(ia, ib), here_inverse);
        if top > 0.0 && abs(ia + ib - 2.0 * here_inverse) / top > 0.12 {
            found = 1.0;
        }
        nearest = max(nearest, top);
    }
    let edge = found;
    if found == 0.0 && here.id > 0.0 {
        for (var i = 0; i < 2; i++) {
            let a = unpack(load(pixel + axes[i] * inner));
            let b = unpack(load(pixel - axes[i] * inner));
            if a.id == 0.0 || b.id == 0.0 {
                continue;
            }
            let crease = dot(a.normal, b.normal) < 0.80;
            if crease || (a.id != b.id && !crowded(pixel, axes[i] * inner, a, b)) {
                // The pen lifts now and then.
                found = step(0.16, noise(pixel / (17.0 * ink.style.w) + 40.0));
            }
        }
    }
    return Lines(found, edge, select(1e6, 1.0 / max(nearest, 1e-6), nearest > 0.0));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(surfaces));
    let scale = ink.style.w;
    var pixel = floor(in.position.xy);

    // Boiling line: the whole drawing shifts by a fraction of a stroke, 8 times per second.
    let boil = pixel / (38.0 * scale) + ink.clock.x * 11.3;
    pixel += (vec2(noise(boil), noise(boil + 57.0)) - 0.5) * 2.0 * ink.style.y;

    let ndc = vec2(pixel.x / size.x * 2.0 - 1.0, 1.0 - pixel.y / size.y * 2.0);
    let ray = normalize(ink.forward.xyz + ink.right.xyz * ndc.x + ink.up.xyz * ndc.y);

    // Colour wave: an angular front around the direction of its origin.
    var after = false;
    var crest = 0;
    if ink.wave.w > 0.0 {
        let angle = acos(clamp(dot(ray, ink.wave.xyz), -1.0, 1.0));
        let torn = (noise(ray.xy * 9.0 + ray.z * 7.0) - 0.5) * 0.16 + (noise(pixel / (9.0 * scale)) - 0.5) * 0.03;
        let behind = ink.wave.w - angle + torn;
        after = behind > 0.0;
        crest = select(0, 1, behind > 0.0 && behind < 0.030) + select(0, 2, behind <= 0.0 && behind > -0.012);
    }
    let weather = select(ink.weather.xy, ink.weather.zw, after);

    let here = unpack(load(pixel));
    let lines = outlines(pixel, here);

    let looming = here.id == LOOMING;
    var color = LIGHT;
    var drawn = 0.0;
    var drawn_color = INK;
    var storm = vec2(LIGHT, 0);
    // How much of the stormy drawing shows: it soaks through the fair one while the weather turns.
    var soaked = 0.0;
    if here.id == 0.0 {
        let painted = sky(ray, pixel, weather);
        color = painted.fair.x;
        drawn = f32(painted.fair.y);
        storm = painted.storm;
        soaked = smoothstep(0.1, 0.9, weather.y);
    } else {
        color = tone(here.light, pixel);
        drawn = smoothstep(0.3, 0.7, here.ink);
        var level = haze_level(here.depth, pixel);
        if looming {
            level = 0;
        }
        if level >= 1 {
            drawn_color = SHADOW;
            color = max(color, SHADOW);
        }
        if level >= 2 {
            drawn = 0.0;
            color = min(color, MAIN);
        }
        if level >= 3 {
            color = MAIN;
        }
    }
    let line_level = haze_level(lines.distance, pixel);
    let shines = here.id > 0.0 && here.light > 1.5;
    if shines {
        color = select(MAIN, LIGHT, dots(pixel) > 3.0 - here.light);
        drawn = 0.0;
    }
    if !shines && lines.ink > 0.0 && line_level < 3 {
        drawn = 1.0;
        soaked = 0.0;
        drawn_color = select(INK, SHADOW, line_level >= 2 && !looming);
        if looming && lines.edge == 0.0 && color == INK {
            // White lines of a black drawing.
            drawn_color = SHADOW;
        }
    }
    if looming && here.depth > ink.haze.y {
        // Mist on the sea, at its feet.
        let offset = ink.forward.xyz + ink.right.xyz * ndc.x + ink.up.xyz * ndc.y;
        let height = ink.clock.z + offset.y * here.depth;
        let mist = saturate((here.depth - ink.haze.y) / 120.0) * (1.0 - height / 30.0);
        if dots(pixel) < mist * 1.15 {
            color = MAIN;
            drawn = 0.0;
        }
    }
    if crest == 1 {
        color = LIGHT;
        drawn = 0.0;
        soaked = 0.0;
    } else if crest == 2 {
        color = INK;
        drawn = 0.0;
        soaked = 0.0;
    }

    let paint = select(ink.palette_from[color], ink.palette_to[color], after);
    let pen = select(ink.palette_from[drawn_color], ink.palette_to[drawn_color], after);
    var shown = mix(paint.rgb, pen.rgb, drawn);
    if soaked > 0.0 {
        let index = select(storm.x, INK, storm.y == 1);
        let stormy = select(ink.palette_from[index], ink.palette_to[index], after);
        shown = mix(shown, stormy.rgb, soaked);
    }
    return vec4(shown, 1.0);
}
