// SPDX-License-Identifier: GPL-3.0-only
// Cross-platform WGSL tile renderer supporting Bilinear, Bicubic (Catmull-Rom), Lanczos3,
// GPU-side D4 orientation transforms, and optional transparent checkerboard backing.

struct TileUniforms {
    // NDC rect: (left, top, right, bottom) in [-1, 1]
    ndc_rect: vec4<f32>,
    // (tex_w, tex_h, filter_mode, d4_transform_code)
    // filter_mode: 0 = Bilinear, 1 = Bicubic, 2 = Lanczos3
    // d4_transform_code: rotation_steps (0..3) | (flip_h << 2) | (flip_v << 3)
    params: vec4<f32>,
    // (checkerboard_enabled, checkerboard_cell_px, 0.0, 0.0)
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_tile: TileUniforms;
@group(0) @binding(1) var t_tile: texture_2d<f32>;
@group(0) @binding(2) var s_linear: sampler;

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertexOut {
    var pos_uv = array<vec4<f32>, 6>(
        vec4<f32>(0.0, 0.0, 0.0, 0.0),
        vec4<f32>(1.0, 0.0, 1.0, 0.0),
        vec4<f32>(0.0, 1.0, 0.0, 1.0),
        vec4<f32>(0.0, 1.0, 0.0, 1.0),
        vec4<f32>(1.0, 0.0, 1.0, 0.0),
        vec4<f32>(1.0, 1.0, 1.0, 1.0),
    );
    let p = pos_uv[vid];
    let x = mix(u_tile.ndc_rect.x, u_tile.ndc_rect.z, p.x);
    let y = mix(u_tile.ndc_rect.y, u_tile.ndc_rect.w, p.y);
    var out: VertexOut;
    out.clip_pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = p.zw;
    return out;
}

fn catmull_rom(x: f32) -> f32 {
    let ax = abs(x);
    if ax < 1.0 {
        return (1.5 * ax - 2.5) * ax * ax + 1.0;
    }
    if ax < 2.0 {
        return ((-0.5 * ax + 2.5) * ax - 4.0) * ax + 2.0;
    }
    return 0.0;
}

fn sinc(x: f32) -> f32 {
    if abs(x) < 1e-5 {
        return 1.0;
    }
    let px = 3.14159265359 * x;
    return sin(px) / px;
}

fn lanczos3(x: f32) -> f32 {
    let ax = abs(x);
    if ax >= 3.0 {
        return 0.0;
    }
    return sinc(ax) * sinc(ax / 3.0);
}

fn load_clamped(coord: vec2<i32>, dims: vec2<i32>) -> vec4<f32> {
    let c = clamp(coord, vec2<i32>(0, 0), dims - vec2<i32>(1, 1));
    return textureLoad(t_tile, c, 0);
}

fn sample_bicubic(uv: vec2<f32>, tex_size: vec2<f32>) -> vec4<f32> {
    let dims = vec2<i32>(tex_size);
    let p = uv * tex_size - vec2<f32>(0.5, 0.5);
    let base = vec2<i32>(floor(p));
    let frac = p - floor(p);

    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var dy = -1; dy <= 2; dy = dy + 1) {
        let wy = catmull_rom(f32(dy) - frac.y);
        for (var dx = -1; dx <= 2; dx = dx + 1) {
            let w = wy * catmull_rom(f32(dx) - frac.x);
            acc = acc + load_clamped(base + vec2<i32>(dx, dy), dims) * w;
            wsum = wsum + w;
        }
    }
    return clamp(acc / max(wsum, 1e-5), vec4<f32>(0.0), vec4<f32>(1.0));
}

fn sample_lanczos3(uv: vec2<f32>, tex_size: vec2<f32>) -> vec4<f32> {
    let dims = vec2<i32>(tex_size);
    let p = uv * tex_size - vec2<f32>(0.5, 0.5);
    let base = vec2<i32>(floor(p));
    let frac = p - floor(p);

    var acc = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var dy = -2; dy <= 3; dy = dy + 1) {
        let wy = lanczos3(f32(dy) - frac.y);
        for (var dx = -2; dx <= 3; dx = dx + 1) {
            let w = wy * lanczos3(f32(dx) - frac.x);
            acc = acc + load_clamped(base + vec2<i32>(dx, dy), dims) * w;
            wsum = wsum + w;
        }
    }
    return clamp(acc / max(wsum, 1e-5), vec4<f32>(0.0), vec4<f32>(1.0));
}

fn apply_d4_uv(uv: vec2<f32>, code: u32) -> vec2<f32> {
    var out = uv;
    let rot = code & 3u;
    if rot == 1u {
        out = vec2<f32>(uv.y, 1.0 - uv.x);
    } else if rot == 2u {
        out = vec2<f32>(1.0 - uv.x, 1.0 - uv.y);
    } else if rot == 3u {
        out = vec2<f32>(1.0 - uv.y, uv.x);
    }
    let flip_h = (code & 4u) != 0u;
    let flip_v = (code & 8u) != 0u;
    if flip_h {
        out.x = 1.0 - out.x;
    }
    if flip_v {
        out.y = 1.0 - out.y;
    }
    return out;
}

fn checker_color(frag_pos: vec2<f32>, cell_px: f32) -> vec3<f32> {
    let size = max(cell_px, 2.0);
    let cell = vec2<u32>(floor(frag_pos / size));
    let is_light = ((cell.x + cell.y) & 1u) == 0u;
    if is_light {
        return vec3<f32>(0.76, 0.76, 0.76);
    }
    return vec3<f32>(0.56, 0.56, 0.56);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let tex_size = u_tile.params.xy;
    let filter_mode = u32(u_tile.params.z + 0.5);
    let d4_code = u32(u_tile.params.w + 0.5);
    let uv = apply_d4_uv(in.uv, d4_code);

    var color: vec4<f32>;
    if filter_mode == 1u {
        color = sample_bicubic(uv, tex_size);
    } else if filter_mode == 2u {
        color = sample_lanczos3(uv, tex_size);
    } else {
        color = textureSample(t_tile, s_linear, uv);
    }

    if u_tile.extra.x > 0.5 {
        let bg = checker_color(in.clip_pos.xy, u_tile.extra.y);
        return vec4<f32>(mix(bg, color.rgb, color.a), 1.0);
    }
    return color;
}
