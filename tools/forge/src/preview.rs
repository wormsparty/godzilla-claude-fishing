//! Quick look at the model without the game: shaded views above, silhouettes below.

use crate::thalgrun::Model;
use bevy_math::{Vec2, Vec3};
use std::{fs::File, io::BufWriter, path::Path};

const SIDE: usize = 900;
/// Metres across a view.
const SPAN: f32 = 180.0;

pub fn save(model: &Model, path: &Path) -> Result<(), String> {
    // Directions one looks from.
    let eyes = [
        Vec3::new(0.0, 0.06, -1.0),
        Vec3::new(-0.75, 0.1, -0.75),
        Vec3::new(-1.0, 0.06, 0.0),
        Vec3::new(0.6, 0.25, 0.8),
    ];
    let width = SIDE * eyes.len();
    let mut image = vec![236u8; width * SIDE * 2 * 3];
    for (view, eye) in eyes.iter().enumerate() {
        let eye = eye.normalize();
        let right = Vec3::Y.cross(eye).normalize();
        let up = eye.cross(right);
        let mut depths = vec![f32::MIN; SIDE * SIDE];
        let center = Vec3::new(0.0, 70.0, 4.0);
        for skin in &model.skins {
            let tone = match skin.name {
                "hide" => 0.5,
                "basalt" => 0.8,
                "horn" => 1.0,
                "wreck" => 0.9,
                _ => -1.0,
            };
            for triangle in &skin.triangles {
                let world = triangle.map(|i| skin.positions[i as usize] - center);
                let normal = (world[1] - world[0]).cross(world[2] - world[0]);
                if normal.dot(eye) <= 0.0 {
                    continue;
                }
                let scale = SIDE as f32 / SPAN;
                let p =
                    world.map(|w| Vec2::new(w.dot(right), -w.dot(up)) * scale + SIDE as f32 / 2.0);
                let z = world.map(|w| w.dot(eye));
                let light = normal
                    .normalize_or_zero()
                    .dot(Vec3::new(-0.6, 0.6, -0.45).normalize());
                let shade = if tone < 0.0 {
                    [255, 70, 130]
                } else {
                    [((0.22 + 0.78 * light.max(0.0)) * tone * 255.0) as u8; 3]
                };
                let low = p[0].min(p[1]).min(p[2]).max(Vec2::ZERO);
                let high = p[0].max(p[1]).max(p[2]).min(Vec2::splat(SIDE as f32 - 1.0));
                let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
                if area == 0.0 {
                    continue;
                }
                for y in low.y as usize..=high.y.max(0.0) as usize {
                    for x in low.x as usize..=high.x.max(0.0) as usize {
                        let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                        let b = (at - p[0]).perp_dot(p[2] - p[0]) / area;
                        let c = (p[1] - p[0]).perp_dot(at - p[0]) / area;
                        if b < 0.0 || c < 0.0 || b + c > 1.0 {
                            continue;
                        }
                        let depth = z[0] + (z[1] - z[0]) * b + (z[2] - z[0]) * c;
                        let known = &mut depths[y * SIDE + x];
                        if depth > *known {
                            *known = depth;
                            let shaded = (y * width + view * SIDE + x) * 3;
                            image[shaded..shaded + 3].copy_from_slice(&shade);
                            let flat = ((y + SIDE) * width + view * SIDE + x) * 3;
                            image[flat..flat + 3].copy_from_slice(&[12; 3]);
                        }
                    }
                }
            }
        }
    }
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let file = File::create(path).map_err(|e| failed(&e))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, SIDE as u32 * 2);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().map_err(|e| failed(&e))?;
    writer.write_image_data(&image).map_err(|e| failed(&e))
}
