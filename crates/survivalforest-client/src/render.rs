//! Material de bloques: array de texturas, AO, luz de cielo/bloque y niebla.

use crate::textures::T;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension, VertexFormat,
};
use bevy::shader::ShaderRef;
use survivalforest_world::MeshData;

pub const ATTRIBUTE_LAYER: MeshVertexAttribute =
    MeshVertexAttribute::new("BlockLayer", 917_331_201, VertexFormat::Uint32);
pub const ATTRIBUTE_LIGHT: MeshVertexAttribute =
    MeshVertexAttribute::new("BlockLight", 917_331_202, VertexFormat::Float32x2);
pub const ATTRIBUTE_AO: MeshVertexAttribute =
    MeshVertexAttribute::new("BlockAo", 917_331_203, VertexFormat::Float32);

const SHADER: &str = "shaders/blocks.wesl";

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct BlockParams {
    /// Color de la niebla (lineal).
    pub fog_color: Vec4,
    /// Dirección hacia el sol (para el brillo del agua).
    pub sun_dir: Vec4,
    pub sun_light: f32,
    pub fog_near: f32,
    pub fog_far: f32,
    /// 0 opaco, 1 recortado (hojas), 2 agua.
    pub mode: u32,
    /// Bits de `effects.rs`.
    pub effects: u32,
    /// Capas de textura que se mecen (64 bits).
    pub sway_lo: u32,
    pub sway_hi: u32,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct BlockMaterial {
    #[texture(0, dimension = "2d_array")]
    #[sampler(1)]
    pub tiles: Handle<Image>,
    #[uniform(2)]
    pub params: BlockParams,
}

impl Material for BlockMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        match self.params.mode {
            2 => AlphaMode::Blend,
            1 => AlphaMode::Mask(0.5),
            _ => AlphaMode::Opaque,
        }
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let vertex_layout = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            ATTRIBUTE_LAYER.at_shader_location(3),
            ATTRIBUTE_LIGHT.at_shader_location(4),
            ATTRIBUTE_AO.at_shader_location(5),
        ])?;
        descriptor.vertex.buffers = vec![vertex_layout];
        Ok(())
    }
}

/// Los tres materiales de bloques, que comparten el array de texturas.
#[derive(Resource)]
pub struct BlockMaterials {
    /// Array de texturas compartido (se reemplaza al cambiar de TexturePack).
    pub tiles: Handle<Image>,
    pub opaque: Handle<BlockMaterial>,
    pub cutout: Handle<BlockMaterial>,
    pub water: Handle<BlockMaterial>,
}

/// Crea la imagen del array de texturas (una capa por nombre de `TILE_NAMES`), con el
/// TexturePack indicado encima de las texturas originales.
pub fn tiles_image(pack: Option<&std::path::Path>) -> Image {
    let tiles = crate::texture_pack::tiles_for(pack);
    let mut img = Image::new(
        Extent3d {
            width: T as u32,
            height: T as u32,
            depth_or_array_layers: tiles.len() as u32,
        },
        TextureDimension::D2,
        tiles.concat(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    img.sampler = ImageSampler::nearest();
    img
}

/// Color del horizonte (niebla y fondo) de día.
pub const HORIZON: Color = Color::srgb(0.843, 0.929, 0.965);

/// Niebla según la distancia de visión: empieza al 55 % y cubre el borde de lo cargado.
/// Distancias de la niebla. `fog` (0..1) la acerca: lluvia o niebla de montaña.
pub fn fog_range(view_distance: u32, fog: f32) -> (f32, f32) {
    let far = (view_distance as f32 * 16.0 - 10.0).max(24.0);
    let far = (far * (1.0 - 0.82 * fog.clamp(0.0, 1.0))).max(14.0);
    (far * (0.55 - 0.45 * fog.clamp(0.0, 1.0)), far)
}

pub fn setup_materials(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut mats: ResMut<Assets<BlockMaterial>>,
    vd: Res<crate::streaming::ViewDistance>,
    settings: Option<Res<crate::settings::Settings>>,
) {
    let (near, far) = fog_range(vd.0, 0.0);
    let pack = settings
        .as_ref()
        .and_then(|s| crate::texture_pack::pack_path(s.texture_pack.as_deref()));
    let tiles = images.add(tiles_image(pack.as_deref()));
    let effects = crate::effects::effect_bits(settings.as_ref().map(|s| s.effects).unwrap_or(1));
    let (sway_lo, sway_hi) = crate::effects::sway_mask();
    let p = |mode| BlockParams {
        fog_color: LinearRgba::from(HORIZON).to_vec4(),
        sun_dir: Vec4::new(0.0, 1.0, 0.0, 0.0),
        sun_light: 1.0,
        fog_near: near,
        fog_far: far,
        mode,
        effects,
        sway_lo,
        sway_hi,
    };
    commands.insert_resource(BlockMaterials {
        tiles: tiles.clone(),
        opaque: mats.add(BlockMaterial {
            tiles: tiles.clone(),
            params: p(0),
        }),
        cutout: mats.add(BlockMaterial {
            tiles: tiles.clone(),
            params: p(1),
        }),
        water: mats.add(BlockMaterial {
            tiles,
            params: p(2),
        }),
    });
}

/// Convierte el mallado del mundo en un `Mesh` de Bevy.
pub fn build_mesh(d: &MeshData) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, d.positions.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, d.normals.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, d.uvs.clone())
    .with_inserted_attribute(ATTRIBUTE_LAYER, d.layer.clone())
    .with_inserted_attribute(ATTRIBUTE_LIGHT, d.light.clone())
    .with_inserted_attribute(ATTRIBUTE_AO, d.ao.clone())
    .with_inserted_indices(Indices::U32(d.indices.clone()))
}
