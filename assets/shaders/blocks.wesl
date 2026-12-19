// Bloques de SurvivalForest: textura del array, oclusión ambiental,
// luz de cielo (por la hora del día) y de bloque (cálida), sombreado por cara y niebla.
// Efectos (bits de `effects.rs`): 1 hojas que se mecen, 2 agua que ondula,
// 4 brillo del sol en el agua, 8 colores algo más vivos.
import bevy_pbr::render::mesh_functions::{get_world_from_local};
import bevy_pbr::render::mesh_view_bindings::{view, globals};

struct BlockParams {
    fog_color: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_light: f32,
    fog_near: f32,
    fog_far: f32,
    mode: u32,
    effects: u32,
    sway_lo: u32,
    sway_hi: u32,
};

fn sways(layer: u32) -> bool {
    if (layer < 32u) { return ((params.sway_lo >> layer) & 1u) == 1u; }
    if (layer < 64u) { return ((params.sway_hi >> (layer - 32u)) & 1u) == 1u; }
    return false;
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var tiles: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var tiles_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> params: BlockParams;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) layer: u32,
    @location(4) light: vec2<f32>,
    @location(5) ao: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) layer: u32,
    @location(4) light: vec2<f32>,
    @location(5) ao: f32,
};

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = get_world_from_local(v.instance_index);
    var world = (world_from_local * vec4<f32>(v.position, 1.0)).xyz;
    let t = globals.time;
    // Hojas y plantas: vaivén pequeño que depende del sitio, así los bloques vecinos
    // se mueven igual y no se abren rendijas.
    if ((params.effects & 1u) != 0u && sways(v.layer)) {
        let s = sin(t * 1.6 + world.x * 0.7 + world.z * 0.5) * 0.045
            + sin(t * 2.9 + world.z * 1.3 + world.y * 0.4) * 0.02;
        world.x += s;
        world.z += s * 0.6;
    }
    // Agua: la cara de arriba sube y baja con olas suaves.
    if ((params.effects & 2u) != 0u && params.mode == 2u && v.normal.y > 0.5) {
        world.y += (sin(t * 1.8 + world.x * 0.9) + sin(t * 1.3 + world.z * 1.1)) * 0.025 - 0.05;
    }
    out.clip_position = view.clip_from_world * vec4<f32>(world, 1.0);
    out.world_position = world;
    out.normal = v.normal;
    out.uv = v.uv;
    out.layer = v.layer;
    out.light = v.light;
    out.ao = v.ao;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(tiles, tiles_sampler, in.uv, in.layer);
    if (params.mode == 1u && tex.a < 0.5) {
        discard;
    }
    // Sombreado por cara, como un sol alto y algo lateral.
    var face = 0.8;
    if (in.normal.y > 0.5) { face = 1.0; }
    else if (in.normal.y < -0.5) { face = 0.55; }
    else if (abs(in.normal.z) > 0.5) { face = 0.68; }
    let sky = pow(in.light.x, 1.4) * params.sun_light;
    let blk = pow(in.light.y, 1.4);
    let warm = vec3<f32>(1.0, 0.82, 0.58) * blk;
    let lit = max(vec3<f32>(sky), warm) + vec3<f32>(0.035);
    var color = tex.rgb * lit * face * in.ao * vec3<f32>(1.04, 1.0, 0.94);
    let t = globals.time;
    var shine = 0.0;
    if (params.mode == 2u && in.normal.y > 0.5) {
        let w = in.world_position;
        if ((params.effects & 2u) != 0u) {
            color *= 0.94 + 0.06 * sin(t * 2.1 + w.x * 1.7 + w.z * 1.3);
        }
        // Brillo del sol: reflejo sobre una superficie con olas.
        if ((params.effects & 4u) != 0u) {
            let n = normalize(vec3<f32>(
                cos(t * 1.8 + w.x * 0.9) * 0.08,
                1.0,
                cos(t * 1.3 + w.z * 1.1) * 0.08,
            ));
            let to_eye = normalize(view.world_position - w);
            let r = reflect(-to_eye, n);
            let sun = normalize(params.sun_dir.xyz);
            shine = pow(max(dot(r, sun), 0.0), 48.0) * clamp(params.sun_light, 0.0, 1.0)
                * smoothstep(-0.05, 0.15, sun.y);
            color += vec3<f32>(1.0, 0.95, 0.8) * shine * 0.9;
        }
    }
    // Colores algo más vivos: un poco más de saturación y contraste.
    if ((params.effects & 8u) != 0u) {
        let l = dot(color, vec3<f32>(0.299, 0.587, 0.114));
        color = mix(vec3<f32>(l), color, 1.1);
        color = clamp((color - 0.5) * 1.04 + 0.5, vec3<f32>(0.0), vec3<f32>(4.0));
    }
    let d = distance(in.world_position, view.world_position);
    let fog = smoothstep(params.fog_near, params.fog_far, d);
    color = mix(color, params.fog_color.rgb, fog);
    var alpha = 1.0;
    if (params.mode == 2u) { alpha = min(0.74 + shine * 0.5, 1.0); }
    return vec4<f32>(color, alpha);
}
