use bevy::{
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat},
    pbr::{MaterialPipeline, MaterialPipelineKey, MeshPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

/// Surface coordinates in metres that hatching follows: strokes run along `x`.
/// Meshes without it are hatched by projection along their dominant axis.
pub const ATTRIBUTE_FLOW: MeshVertexAttribute =
    MeshVertexAttribute::new("InkFlow", 0x1A4B_F10E, VertexFormat::Float32x2);

/// Material of everything that is drawn in ink.
///
/// Give each object its own [`MeshTag`](bevy::mesh::MeshTag): outlines separate different tags.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct InkMaterial {
    #[uniform(0)]
    params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    strokes: Handle<Image>,
}

impl InkMaterial {
    /// `brightness` scales the light received, `hatch` the amount of strokes; both are 1 by default.
    pub(crate) fn solid(strokes: Handle<Image>, brightness: f32, hatch: f32) -> Self {
        Self {
            params: Vec4::new(brightness, hatch, 0.0, 0.0),
            strokes,
        }
    }

    pub(crate) fn water(strokes: Handle<Image>) -> Self {
        Self {
            params: Vec4::new(1.0, 1.0, 1.0, 0.0),
            strokes,
        }
    }

    pub(crate) fn is_water(&self) -> bool {
        self.params.z == 1.0
    }

    pub(crate) fn set_clock(&mut self, clock: f32) {
        self.params.w = clock;
    }
}

impl Material for InkMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://render_ink/surface.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://render_ink/surface.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Shadow maps use Bevy's own shader and vertex layout.
        if key.mesh_key.contains(MeshPipelineKey::DEPTH_PREPASS) {
            return Ok(());
        }
        let mut attributes = vec![
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
        ];
        if layout.0.contains(ATTRIBUTE_FLOW) {
            attributes.push(ATTRIBUTE_FLOW.at_shader_location(8));
            descriptor.vertex.shader_defs.push("INK_FLOW".into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push("INK_FLOW".into());
            }
        }
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}
