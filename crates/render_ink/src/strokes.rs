//! Hatching texture, drawn by code at startup.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub(crate) const SIZE: usize = 256;
const STROKES: u32 = 110;

fn hash(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    ((x ^ (x >> 16)) >> 8) as f32 / (1 << 24) as f32
}

/// Van der Corput sequence: each new stroke falls in the widest remaining gap.
fn spread(mut index: u32) -> f32 {
    index = index.reverse_bits();
    index as f32 / u32::MAX as f32
}

/// Each texel holds the light level under which it receives ink, so one texture contains every
/// tone and darker tones always keep the strokes of lighter ones.
pub(crate) fn thresholds() -> Vec<u8> {
    let size = SIZE as f32;
    let mut texels = vec![0.0f32; SIZE * SIZE];
    for index in 0..STROKES {
        let rank = index as f32 / STROKES as f32;
        let random = |salt: u32| hash(index * 8 + salt);
        let y = (spread(index) + (random(0) - 0.5) * 0.02) * size;
        let start = random(1) * size;
        let length = size * (0.45 + 0.5 * random(2));
        let slope = (random(3) - 0.5) * 0.045;
        let bend = (random(4) - 0.5) * 7.0;
        let width = 1.35 + 0.8 * random(5);
        for step in 0..length as usize {
            let t = step as f32 / length;
            // Pressed at the start, lifted at the end.
            let pressure = (t * 9.0).min(1.0) * ((1.0 - t) * 2.6).min(1.0);
            let centre = y + slope * step as f32 + bend * (4.0 * t * (1.0 - t) - 0.5);
            let x = (start as usize + step) % SIZE;
            for offset in -4i32..=4 {
                let row = centre.floor() + offset as f32;
                let falloff = 1.0 - (row - centre).abs() / (width * (0.35 + 0.65 * pressure));
                if falloff > 0.0 {
                    let value = (1.0 - 0.93 * rank) * falloff.powf(0.35);
                    let texel = &mut texels[row.rem_euclid(size) as usize * SIZE + x];
                    *texel = texel.max(value);
                }
            }
        }
    }
    texels
        .iter()
        .map(|value| (value * 255.0).round() as u8)
        .collect()
}

pub(crate) fn image() -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        thresholds(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darker_tones_have_more_ink() {
        let texels = thresholds();
        let coverage = |light: f32| {
            let count = texels
                .iter()
                .filter(|texel| f32::from(**texel) / 255.0 > light)
                .count();
            count as f32 / texels.len() as f32
        };
        let tones = [0.9, 0.7, 0.5, 0.3, 0.1].map(coverage);
        assert!(
            tones.windows(2).all(|pair| pair[1] > pair[0] + 0.03),
            "{tones:?}"
        );
        assert!(tones[0] > 0.005 && tones[4] < 0.95, "{tones:?}");
    }
}
