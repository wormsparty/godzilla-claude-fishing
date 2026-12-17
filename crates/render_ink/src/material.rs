use bevy::{
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat},
    pbr::{MaterialPipeline, MaterialPipelineKey, MeshPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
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

    /// Makes the surface dark through the haze, which only hides its foot.
    pub fn looming(mut self) -> Self {
        self.params.w = 1.0;
        self
    }

    /// Makes the surface shine by itself, from 0 (not at all) to 1 (the lightest colour).
    pub fn shine(&mut self, strength: f32) {
        self.params.z = strength.clamp(0.0, 1.0);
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
        // The pipeline of Bevy does the rest for skinned meshes: joints and shader definition.
        if layout.0.contains(Mesh::ATTRIBUTE_JOINT_INDEX)
            && layout.0.contains(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        {
            attributes.push(Mesh::ATTRIBUTE_JOINT_INDEX.at_shader_location(9));
            attributes.push(Mesh::ATTRIBUTE_JOINT_WEIGHT.at_shader_location(10));
        }
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}

/// The sea at one instant, as `waves.wesl` reads it.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct SeaUniform {
    /// Direction times wave number, amplitude, phase.
    pub waves: [Vec4; 6],
    /// Origin, radius, height.
    pub shocks: [Vec4; 8],
    /// Mean level, choppiness, half width of shock waves. `w` is [`InkStyle::drawing_clock`](crate::InkStyle::drawing_clock).
    pub shape: Vec4,
    /// Outer z, inner z, share of the waves kept inside. `w`: 0 for a sea without dark strokes, 1 with.
    pub shelter: Vec4,
}

/// Material of the sea, for a flat grid that only needs positions.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct SeaMaterial {
    #[uniform(0)]
    pub sea: SeaUniform,
}

impl Material for SeaMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://render_ink/sea.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://render_ink/sea.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let attributes = [Mesh::ATTRIBUTE_POSITION.at_shader_location(0)];
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}
