//! Ink drawing style: flat palette tones, hatching, outlines, halftone and haze.
//!
//! The 3D pass writes light, hatching, identity, distance and normal of each pixel
//! (`packing.wesl`); a single full-screen pass (`composite.wesl`) then draws with the palette.
//! No prepass, compute shader or storage buffer is needed, which keeps WebGL2 possible.

mod material;
mod palette;
mod strokes;

use bevy::{
    anti_alias::smaa::Smaa,
    asset::embedded_asset,
    camera::Hdr,
    core_pipeline::{
        fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin},
        tonemapping::{DebandDither, Tonemapping},
    },
    prelude::*,
    render::{RenderApp, extract_component::ExtractComponent, render_resource::ShaderType},
    shader::{ShaderRef, load_shader_library},
};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub use material::{ATTRIBUTE_FLOW, InkMaterial};
pub use palette::{Colors, InkPalette, Palette};

/// Settings of the drawing, common to every palette.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InkStyle {
    /// Radius of silhouette outlines, in pixels of a 1080-line image.
    pub outline: f32,
    /// Displacement of the boiling line, in pixels of a 1080-line image. 0 disables it.
    pub wobble: f32,
    /// Boiling line drawings per second.
    pub wobble_rate: f32,
    /// Distance between halftone dots, in pixels of a 1080-line image.
    pub halftone_cell: f32,
    /// Where the three haze planes start, in metres.
    pub haze: Vec3,
    /// Drawings per second of water and clouds.
    pub drawing_rate: f32,
}

impl Default for InkStyle {
    fn default() -> Self {
        Self {
            outline: 2.2,
            wobble: 0.8,
            wobble_rate: 8.0,
            halftone_cell: 6.0,
            haze: Vec3::new(90.0, 260.0, 700.0),
            drawing_rate: 12.0,
        }
    }
}

/// Creates ink materials, which all share one stroke texture.
#[derive(Resource)]
pub struct InkStrokes(Handle<Image>);

impl InkStrokes {
    pub fn solid(&self, brightness: f32, hatch: f32) -> InkMaterial {
        InkMaterial::solid(self.0.clone(), brightness, hatch)
    }

    pub fn water(&self) -> InkMaterial {
        InkMaterial::water(self.0.clone())
    }
}

/// Everything a `Camera3d` needs to draw in ink.
///
/// A bundle and not required components: those of `Camera3d` would win, and packed surfaces do
/// not survive multisampling nor tonemapping.
pub fn ink_camera() -> impl Bundle {
    (
        InkComposite::default(),
        Hdr,
        Msaa::Off,
        Smaa::default(),
        Tonemapping::None,
        DebandDither::Disabled,
    )
}

/// Uniforms of `composite.wesl`, on cameras made with [`ink_camera`].
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default)]
#[extract_app(RenderApp)]
pub struct InkComposite {
    palette_from: [Vec4; 4],
    palette_to: [Vec4; 4],
    weather: Vec4,
    right: Vec4,
    up: Vec4,
    forward: Vec4,
    sun: Vec4,
    wave: Vec4,
    haze: Vec4,
    style: Vec4,
    clock: Vec4,
}

impl FullscreenMaterial for InkComposite {
    fn fragment_shader() -> ShaderRef {
        "embedded://render_ink/composite.wesl".into()
    }
}

pub struct InkPlugin;

impl Plugin for InkPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "packing.wesl");
        embedded_asset!(app, "surface.wesl");
        embedded_asset!(app, "composite.wesl");

        let strokes = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(strokes::image());
        app.insert_resource(InkStrokes(strokes))
            .init_resource::<InkStyle>()
            .init_resource::<InkPalette>()
            // Cleared pixels have a null identifier, which means sky.
            .insert_resource(ClearColor(Color::NONE))
            .add_plugins((
                MaterialPlugin::<InkMaterial>::default(),
                FullscreenMaterialPlugin::<InkComposite>::default(),
            ))
            .add_systems(Update, animate_water)
            .add_systems(
                PostUpdate,
                update_composite.after(TransformSystems::Propagate),
            );
    }
}

/// Time held for a whole drawing, as in hand-drawn animation.
fn stepped(seconds: f32, rate: f32) -> f32 {
    if rate > 0.0 {
        (seconds * rate).floor() / rate
    } else {
        seconds
    }
}

fn animate_water(
    time: Res<Time>,
    style: Res<InkStyle>,
    mut last: Local<Option<f32>>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    let clock = stepped(time.elapsed_secs_wrapped(), style.drawing_rate);
    if *last == Some(clock) {
        return;
    }
    *last = Some(clock);
    let water: Vec<_> = materials
        .iter()
        .filter(|(_, material)| material.is_water())
        .map(|(id, _)| id)
        .collect();
    for id in water {
        if let Some(mut material) = materials.get_mut(id) {
            material.set_clock(clock);
        }
    }
}

fn update_composite(
    time: Res<Time>,
    style: Res<InkStyle>,
    mut palette: ResMut<InkPalette>,
    sun: Query<&GlobalTransform, With<DirectionalLight>>,
    mut cameras: Query<(&Camera, &Projection, &GlobalTransform, &mut InkComposite)>,
) {
    palette.advance(time.delta_secs());
    let (from, to, wave) = palette.frame();
    let sun = sun
        .iter()
        .next()
        .map_or(Vec3::Y, |sun| sun.back().as_vec3());
    let seconds = time.elapsed_secs_wrapped();

    for (camera, projection, transform, mut composite) in &mut cameras {
        let (Projection::Perspective(perspective), Some(size)) =
            (projection, camera.physical_viewport_size())
        else {
            continue;
        };
        let half_height = (perspective.fov * 0.5).tan();
        let half_width = half_height * size.x as f32 / size.y.max(1) as f32;
        let scale = size.y as f32 / 1080.0;
        let boiling = if style.wobble > 0.0 {
            (seconds * style.wobble_rate).floor() % 64.0
        } else {
            0.0
        };
        *composite = InkComposite {
            palette_from: from.slots,
            palette_to: to.slots,
            weather: Vec4::new(from.weather.x, from.weather.y, to.weather.x, to.weather.y),
            right: (transform.right() * half_width).extend(0.0),
            up: (transform.up() * half_height).extend(0.0),
            forward: transform.forward().extend(0.0),
            sun: sun.extend(0.0),
            wave: match wave {
                Some((origin, progress)) => (origin - transform.translation())
                    .normalize_or(Vec3::NEG_Z)
                    // A little past the antipode, so that the torn edge leaves the image too.
                    .extend(0.02 + progress * (PI + 0.2)),
                None => Vec4::ZERO,
            },
            haze: style.haze.extend(0.0),
            style: Vec4::new(
                style.outline * scale,
                style.wobble * scale,
                style.halftone_cell * scale,
                scale,
            ),
            clock: Vec4::new(
                boiling,
                stepped(seconds, style.drawing_rate) * 0.006,
                0.0,
                0.0,
            ),
        };
    }
}
