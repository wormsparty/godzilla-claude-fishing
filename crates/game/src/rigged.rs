//! Skinned models made by `tools/forge`: their bones are placed by the game, in world space.

use std::collections::HashMap;

use bevy::{
    camera::visibility::NoFrustumCulling,
    ecs::system::SystemParam,
    gltf::{Gltf, GltfMesh, GltfNode, GltfSkin},
    math::Affine3A,
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    prelude::*,
};
use render_ink::InkMaterial;

/// Loaded before the game starts, so that nothing interrupts it later.
#[derive(Resource)]
pub struct Models {
    pub creature: Handle<Gltf>,
    pub angler: Handle<Gltf>,
}

impl Models {
    pub fn load(mut commands: Commands, assets: Res<AssetServer>) {
        commands.insert_resource(Self {
            creature: assets.load("models/thalgrun.glb"),
            angler: assets.load("models/angler.glb"),
        });
    }

    /// A missing model is reported, and the game starts without it.
    pub fn are_ready(&self, assets: &AssetServer) -> bool {
        [&self.creature, &self.angler].into_iter().all(|file| {
            assets.is_loaded_with_dependencies(file) || assets.load_state(file).is_failed()
        })
    }
}

pub struct Joint {
    pub name: String,
    pub entity: Entity,
    pub parent: Option<usize>,
    /// Joint in the bind pose, where no bone is turned.
    pub bind: Vec3,
}

#[derive(SystemParam)]
pub struct Workshop<'w> {
    files: Res<'w, Assets<Gltf>>,
    nodes: Res<'w, Assets<GltfNode>>,
    meshes: Res<'w, Assets<GltfMesh>>,
    skins: Res<'w, Assets<GltfSkin>>,
    poses: Res<'w, Assets<SkinnedMeshInverseBindposes>>,
}

impl Workshop<'_> {
    /// Spawns the parts and the bones of a model. `paint` dresses a part, from its name.
    /// Parents come before their children. `None` until the file is there.
    pub fn assemble(
        &self,
        commands: &mut Commands,
        file: &Handle<Gltf>,
        mut paint: impl FnMut(&str, &mut EntityCommands) -> Handle<InkMaterial>,
    ) -> Option<Vec<Joint>> {
        let file = self.files.get(file)?;
        let body = (file.nodes.iter())
            .filter_map(|node| self.nodes.get(node))
            .find_map(|node| {
                let skin = self.skins.get(node.skin.as_ref()?)?;
                let mesh = self.meshes.get(node.mesh.as_ref()?)?;
                Some((mesh, skin, self.poses.get(&skin.inverse_bind_matrices)?))
            });
        let Some((mesh, skin, inverse)) = body else {
            error_once!("a model has no skinned mesh");
            return None;
        };

        // Bones in the order of the file, then sorted from the root.
        let mut parents = vec![None; skin.joints.len()];
        for (index, joint) in skin.joints.iter().enumerate() {
            for child in self.nodes.get(joint).iter().flat_map(|node| &node.children) {
                let child = (skin.joints.iter()).position(|other| other.id() == child.id());
                if let Some(child) = child {
                    parents[child] = Some(index);
                }
            }
        }
        let depth = |mut index: usize| {
            let mut depth = 0;
            while let Some(parent) = parents[index] {
                index = parent;
                depth += 1;
            }
            depth
        };
        let mut order: Vec<usize> = (0..parents.len()).collect();
        order.sort_by_key(|index| depth(*index));
        let rank: HashMap<usize, usize> = order.iter().enumerate().map(|(i, j)| (*j, i)).collect();
        let entities: Vec<Entity> = (parents.iter())
            .map(|_| commands.spawn(Transform::default()).id())
            .collect();

        for primitive in &mesh.primitives {
            let name = (file.named_materials.iter())
                .find(|(_, material)| primitive.material.as_ref() == Some(*material))
                .map_or("", |(name, _)| &**name);
            let mut part = commands.spawn((
                Mesh3d(primitive.mesh.clone()),
                SkinnedMesh {
                    inverse_bindposes: skin.inverse_bind_matrices.clone(),
                    joints: entities.clone(),
                },
                NoFrustumCulling,
            ));
            let material = paint(name, &mut part);
            part.insert(MeshMaterial3d(material));
        }
        let joints = order.iter().map(|joint| Joint {
            name: (self.nodes.get(&skin.joints[*joint]))
                .map_or_else(String::new, |node| node.name.clone()),
            entity: entities[*joint],
            parent: parents[*joint].map(|parent| rank[&parent]),
            bind: Vec3::from(Affine3A::from_mat4(inverse[*joint]).inverse().translation),
        });
        Some(joints.collect())
    }
}
