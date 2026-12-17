// The 3D pass does not write colours: it writes what the composite pass needs to draw.
//   r: light, 0 (no light) to 1; 2 to 3 for what shines by itself, whatever the haze
//   g: object id (1 to ID_COUNT, then LOOMING, 0 for the sky) + hatch ink coverage in the fraction
//   b: distance along the view axis, in metres
//   a: normal, octahedral, 45 x 45 steps
// Every value fits the 11 significant bits of a half float.

const ID_COUNT: u32 = 62u;
// What looms: black through the haze, which only hides its feet.
const LOOMING: f32 = 63.0;
const NORMAL_STEPS: f32 = 45.0;
const COVERAGE_MAX: f32 = 0.9;

struct Surface {
    light: f32,
    ink: f32,
    id: f32,
    depth: f32,
    normal: vec3<f32>,
}

fn pack(surface: Surface) -> vec4<f32> {
    let n = surface.normal / (abs(surface.normal.x) + abs(surface.normal.y) + abs(surface.normal.z));
    let signs = select(vec2(-1.0), vec2(1.0), n.xz >= vec2(0.0));
    let oct = select((1.0 - abs(n.zx)) * signs, n.xz, n.y >= 0.0);
    let steps = round((oct * 0.5 + 0.5) * (NORMAL_STEPS - 1.0));
    return vec4(
        surface.light,
        surface.id + saturate(surface.ink) * COVERAGE_MAX,
        surface.depth,
        steps.x * NORMAL_STEPS + steps.y,
    );
}

fn unpack(texel: vec4<f32>) -> Surface {
    var surface: Surface;
    surface.light = texel.r;
    surface.id = floor(texel.g);
    surface.ink = fract(texel.g) / COVERAGE_MAX;
    surface.depth = texel.b;
    let x = floor((texel.a + 0.5) / NORMAL_STEPS);
    let oct = vec2(x, texel.a - x * NORMAL_STEPS) / (NORMAL_STEPS - 1.0) * 2.0 - 1.0;
    let y = 1.0 - abs(oct.x) - abs(oct.y);
    let signs = select(vec2(-1.0), vec2(1.0), oct >= vec2(0.0));
    let xz = select((1.0 - abs(oct.yx)) * signs, oct, y >= 0.0);
    surface.normal = normalize(vec3(xz.x, y, xz.y));
    return surface;
}

// Stable pseudo-random numbers and value noise, without sin() so that every GPU agrees.
fn hash(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(cell), hash(cell + vec2(1.0, 0.0)), u.x),
        mix(hash(cell + vec2(0.0, 1.0)), hash(cell + vec2(1.0, 1.0)), u.x),
        u.y,
    );
}
