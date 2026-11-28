struct CameraUniform {
    view_proj: mat4x4<f32>,
    eye_pos: vec4<f32>,
    workplane_origin: vec4<f32>,
    workplane_x: vec4<f32>,
    workplane_y: vec4<f32>,
    workplane_n: vec4<f32>,
    grid_params: vec4<f32>, // width, length, is_custom (0 or 1), show_shadows (0 or 1)
};

@group(0) @binding(0)
var<uniform> cam: CameraUniform;

struct MeshUniform {
    model: mat4x4<f32>,
    color_override: vec4<f32>, // rgb unused if a<0, w = selected flag (0 or 1)
};

@group(1) @binding(0)
var<uniform> mesh_u: MeshUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn mesh_vs(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    let wp = mesh_u.model * vec4<f32>(in.position, 1.0);
    out.clip_pos = cam.view_proj * wp;
    out.world_pos = wp.xyz;
    let n = (mesh_u.model * vec4<f32>(in.normal, 0.0)).xyz;
    out.world_normal = normalize(n);
    out.color = in.color;
    return out;
}

@fragment
fn solid_fs(in: VertexOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let view_dir = normalize(cam.eye_pos.xyz - in.world_pos);
    let key_dir = normalize(vec3<f32>(0.48, -0.52, 0.71));
    let fill_dir = normalize(vec3<f32>(-0.55, 0.45, 0.35));

    let diff_key = max(dot(n, key_dir), 0.0);
    let diff_fill = max(dot(n, fill_dir), 0.0);
    let hemi = 0.5 + 0.5 * n.z;
    let ambient = mix(0.28, 0.46, hemi);

    // Soft plastic specular highlight
    let half_v = normalize(key_dir + view_dir);
    let spec = pow(max(dot(n, half_v), 0.0), 36.0) * 0.14;

    var lit = in.color.rgb * (ambient + diff_key * 0.62 + diff_fill * 0.22) + vec3<f32>(spec);

    // Subtle Tinkercad selection rim tint
    if (mesh_u.color_override.w > 0.5) {
        let fresnel = pow(1.0 - max(dot(abs(n), view_dir), 0.0), 2.4);
        lit = mix(lit, vec3<f32>(0.15, 0.58, 1.0), fresnel * 0.42 + 0.06);
    }

    return vec4<f32>(clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0)), in.color.a);
}

@fragment
fn hole_fs(in: VertexOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let key_dir = normalize(vec3<f32>(0.48, -0.52, 0.71));
    let diff = 0.48 + 0.35 * max(dot(n, key_dir), 0.0);

    // Iconic Tinkercad 45-degree diagonal translucent stripe hatch
    let s = in.clip_pos.x + in.clip_pos.y;
    let stripe = fract(s / 11.0);
    let is_band = smoothstep(0.42, 0.50, stripe) * (1.0 - smoothstep(0.90, 0.98, stripe));

    var base = vec3<f32>(0.56, 0.62, 0.68) * diff;
    var alpha = mix(0.26, 0.54, is_band);

    if (mesh_u.color_override.w > 0.5) {
        base = mix(base, vec3<f32>(0.20, 0.62, 1.0), 0.22);
        alpha = mix(0.32, 0.62, is_band);
    }

    return vec4<f32>(base, alpha);
}

@vertex
fn shadow_vs(in: VertexIn) -> @builtin(position) vec4<f32> {
    let wp = (mesh_u.model * vec4<f32>(in.position, 1.0)).xyz;
    // Project onto Z = 0.02 plane along key light direction
    let light_dir = normalize(vec3<f32>(0.22, -0.20, 1.0));
    let t = max(wp.z, 0.0) / max(light_dir.z, 0.1);
    let sp = vec3<f32>(wp.x - light_dir.x * t * 0.35, wp.y - light_dir.y * t * 0.35, 0.02);
    return cam.view_proj * vec4<f32>(sp, 1.0);
}

@fragment
fn shadow_fs() -> @location(0) vec4<f32> {
    return vec4<f32>(0.15, 0.25, 0.38, 0.14);
}

// Procedural anti-aliased Workplane Grid
struct GridOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_xy: vec2<f32>,
};

@vertex
fn grid_vs(@builtin(vertex_index) vid: u32) -> GridOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5,  0.5),
    );
    let c = corners[vid];
    let hw = cam.grid_params.x;
    let hl = cam.grid_params.y;
    let lx = c.x * hw;
    let ly = c.y * hl;
    let wp = cam.workplane_origin.xyz + cam.workplane_x.xyz * lx + cam.workplane_y.xyz * ly;
    var out: GridOut;
    out.clip_pos = cam.view_proj * vec4<f32>(wp, 1.0);
    out.local_xy = vec2<f32>(lx, ly);
    return out;
}

fn grid_line(coord: vec2<f32>, spacing: f32) -> f32 {
    let p = coord / spacing;
    let grid = abs(fract(p - 0.5) - 0.5) / max(fwidth(p), vec2<f32>(1e-4));
    let line = min(grid.x, grid.y);
    return 1.0 - clamp(line, 0.0, 1.0);
}

@fragment
fn grid_fs(in: GridOut) -> @location(0) vec4<f32> {
    let minor = grid_line(in.local_xy, 1.0);
    let major = grid_line(in.local_xy, 10.0);

    let hw = cam.grid_params.x * 0.5;
    let hl = cam.grid_params.y * 0.5;
    let dx = hw - abs(in.local_xy.x);
    let dy = hl - abs(in.local_xy.y);
    let edge_dist = min(dx, dy);
    let border = 1.0 - smoothstep(0.0, max(fwidth(edge_dist) * 1.6, 0.35), edge_dist);

    let is_custom = cam.grid_params.z > 0.5;
    let fill_col = select(vec3<f32>(0.863, 0.918, 0.969), vec3<f32>(0.988, 0.890, 0.722), is_custom);
    let minor_col = select(vec3<f32>(0.710, 0.831, 0.941), vec3<f32>(0.965, 0.765, 0.440), is_custom);
    let major_col = select(vec3<f32>(0.498, 0.702, 0.902), vec3<f32>(0.961, 0.651, 0.137), is_custom);
    let border_col = select(vec3<f32>(0.169, 0.486, 0.827), vec3<f32>(0.902, 0.510, 0.050), is_custom);

    var col = fill_col;
    col = mix(col, minor_col, minor * 0.72);
    col = mix(col, major_col, major * 0.92);
    col = mix(col, border_col, border);

    let alpha = select(0.92, 0.58, is_custom);
    return vec4<f32>(col, max(alpha, border));
}

// 3D Line Shader
struct LineIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn line_vs(in: LineIn) -> LineOut {
    var out: LineOut;
    out.clip_pos = cam.view_proj * vec4<f32>(in.pos, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn line_fs(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}

// Fullscreen Composite Quad Shader
@group(0) @binding(0)
var resolve_tex: texture_2d<f32>;
@group(0) @binding(1)
var resolve_samp: sampler;

struct BlitOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn blit_vs(@builtin(vertex_index) vid: u32) -> BlitOut {
    var pos = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    var uv = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 0.0),
    );
    var out: BlitOut;
    out.clip_pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

@fragment
fn blit_fs(in: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(resolve_tex, resolve_samp, in.uv);
}
