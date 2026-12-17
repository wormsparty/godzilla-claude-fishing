//! Binary glTF: one skinned mesh, one primitive for each material.

use crate::thalgrun::Model;
use bevy_math::Vec3;
use serde_json::{Value, json};

const FLOAT: u32 = 5126;
const BYTE: u32 = 5121;
const SHORT: u32 = 5123;
const INT: u32 = 5125;

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn push(
        &mut self,
        bytes: Vec<u8>,
        count: usize,
        component: u32,
        kind: &str,
        vertex: Option<bool>,
    ) -> usize {
        let mut view =
            json!({"buffer": 0, "byteOffset": self.bytes.len(), "byteLength": bytes.len()});
        if let Some(vertex) = vertex {
            view["target"] = json!(if vertex { 34962 } else { 34963 });
        }
        self.views.push(view);
        self.bytes.extend(bytes);
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        self.accessors.push(json!({
            "bufferView": self.views.len() - 1, "componentType": component, "count": count, "type": kind,
        }));
        self.accessors.len() - 1
    }

    fn floats(
        &mut self,
        values: impl Iterator<Item = f32>,
        width: usize,
        kind: &str,
        vertex: Option<bool>,
    ) -> usize {
        let bytes: Vec<u8> = values.flat_map(f32::to_le_bytes).collect();
        let count = bytes.len() / 4 / width;
        self.push(bytes, count, FLOAT, kind, vertex)
    }
}

/// Weights in 255ths that add up exactly.
fn shares(binding: &crate::rig::Binding) -> [u8; 4] {
    let mut shares = binding.map(|(_, weight)| (weight * 255.0).round() as i32);
    shares[0] += 255 - shares.iter().sum::<i32>();
    shares.map(|share| share.clamp(0, 255) as u8)
}

pub fn encode(model: &Model) -> Vec<u8> {
    let mut buffer = Buffer::default();
    let mut primitives = Vec::new();
    for (material, skin) in model.skins.iter().enumerate() {
        let flat = |v: &Vec3| v.to_array();
        let position = buffer.floats(skin.positions.iter().flat_map(flat), 3, "VEC3", Some(true));
        let low = skin.positions.iter().fold(Vec3::MAX, |a, b| a.min(*b));
        let high = skin.positions.iter().fold(Vec3::MIN, |a, b| a.max(*b));
        buffer.accessors[position]["min"] = json!(low.to_array());
        buffer.accessors[position]["max"] = json!(high.to_array());
        let normal = buffer.floats(skin.normals.iter().flat_map(flat), 3, "VEC3", Some(true));
        let flow = buffer.floats(
            skin.flow.iter().flat_map(|v| v.to_array()),
            2,
            "VEC2",
            Some(true),
        );
        let count = skin.positions.len();
        let joints = skin
            .bindings
            .iter()
            .flat_map(|b| b.map(|(bone, _)| bone))
            .collect();
        let joints = buffer.push(joints, count, BYTE, "VEC4", Some(true));
        let weights = skin.bindings.iter().flat_map(shares).collect();
        let weights = buffer.push(weights, count, BYTE, "VEC4", Some(true));
        buffer.accessors[weights]["normalized"] = json!(true);
        let indices = skin.triangles.iter().flatten();
        let (bytes, component): (Vec<u8>, u32) = if count < 65_535 {
            (
                indices.flat_map(|i| (*i as u16).to_le_bytes()).collect(),
                SHORT,
            )
        } else {
            (indices.flat_map(|i| i.to_le_bytes()).collect(), INT)
        };
        let indices = buffer.push(
            bytes,
            skin.triangles.len() * 3,
            component,
            "SCALAR",
            Some(false),
        );
        primitives.push(json!({
            "attributes": {
                "POSITION": position, "NORMAL": normal, "_FLOW": flow,
                "JOINTS_0": joints, "WEIGHTS_0": weights,
            },
            "indices": indices,
            "material": material,
        }));
    }

    let bones = &model.rig.bones;
    let inverse = bones.iter().flat_map(|bone| {
        let p = -bone.at;
        [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., p.x, p.y, p.z, 1.,
        ]
    });
    let inverse = buffer.floats(inverse, 16, "MAT4", None);
    let mut nodes: Vec<Value> = bones
        .iter()
        .enumerate()
        .map(|(i, bone)| {
            let from = bone.parent.map_or(Vec3::ZERO, |parent| bones[parent].at);
            let children: Vec<_> = (0..bones.len())
                .filter(|c| bones[*c].parent == Some(i))
                .collect();
            let mut node = json!({"name": bone.name, "translation": (bone.at - from).to_array()});
            if !children.is_empty() {
                node["children"] = json!(children);
            }
            node
        })
        .collect();
    let body = nodes.len();
    nodes.push(json!({"name": "thalgrun", "mesh": 0, "skin": 0}));
    let document = json!({
        "asset": {"version": "2.0", "generator": "forge"},
        "scene": 0,
        "scenes": [{"nodes": [0, body]}],
        "nodes": nodes,
        "meshes": [{"name": "thalgrun", "primitives": primitives}],
        "skins": [{"joints": (0..bones.len()).collect::<Vec<_>>(), "inverseBindMatrices": inverse, "skeleton": 0}],
        "materials": model.skins.iter().map(|skin| json!({"name": skin.name})).collect::<Vec<_>>(),
        "buffers": [{"byteLength": buffer.bytes.len()}],
        "bufferViews": buffer.views,
        "accessors": buffer.accessors,
    });

    let mut text = document.to_string().into_bytes();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + buffer.bytes.len();
    let mut file = Vec::with_capacity(total);
    file.extend(b"glTF");
    file.extend(2u32.to_le_bytes());
    file.extend((total as u32).to_le_bytes());
    file.extend((text.len() as u32).to_le_bytes());
    file.extend(b"JSON");
    file.extend(text);
    file.extend((buffer.bytes.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(buffer.bytes);
    file
}
