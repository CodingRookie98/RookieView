// SPDX-License-Identifier: GPL-3.0-only
// Cross-platform WGSL tile renderer: Bilinear/Bicubic(Catmull-Rom)/Lanczos3 resampling,
// GPU D4 orientation, Soften/SoftenAndSharpen spatial filters, exact sRGB input linearization,
// linear-light color adjustments, HDR->SDR tone mapping (BT.2408/Reinhard/Clip + exposure EV),
// OutputColorSpace seam, and optional transparent checkerboard backing.

struct TileUniforms {
    // NDC rect: (left, top, right, bottom) in [-1, 1]
    ndc_rect: vec4<f32>,
    // (tex_w, tex_h, resample_filter_mode, d4_transform_code)
    // resample_filter_mode: 0 = Bilinear, 1 = Bicubic, 2 = Lanczos3
    // d4_transform_code: rotation_steps (0..3) | (flip_h << 2) | (flip_v << 3)
    params: vec4<f32>,
    // (backdrop_mode, checkerboard_cell_px, lut_size, lut_enabled)
    // backdrop_mode: 0 = disabled, 1 = Checkerboard, 2 = Black, 3 = White, 4 = ThemeBg
    extra: vec4<f32>,
    // (brightness/100, contrast/100, saturation/100, gamma)
    adjustments: vec4<f32>,
    // (image_filter_code, tone_map_code, output_color_space_code, flags)
    // image_filter: 0 = None, 1 = Soften, 2 = SoftenAndSharpen
    // tone_map: 0 = BT.2408, 1 = Reinhard, 2 = Clip
    // output: 0 = SdrSrgb (active), 1 = Hdr10Pq (BT.2020 + ST.2084), 2 = ScRgbLinear (1.0 = 80 nits)
    // flags: 1 invert, 2 grayscale, 4 sepia, 8 HDR source, 16 float/texture linear input,
    //        32 fast path, 64 apply monitor LUT, 128 has non-identity gamut matrix
    effects: vec4<f32>,
    // (exposure_ev, display_headroom [reserved], sdr_white_scale [sdr_white_nits / 80.0], channel_view)
    // channel_view: 0 = Rgb, 1 = Red, 2 = Green, 3 = Blue, 4 = Alpha
    hdr: vec4<f32>,
    // Scene clear color used by TransparencyBgMode::ThemeBg
    bg_color: vec4<f32>,
    // Row-major optional 3x3 linear gamut matrix (row0.w = 1.0 when active)
    gamut_row0: vec4<f32>,
    gamut_row1: vec4<f32>,
    gamut_row2: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_tile: TileUniforms;
@group(0) @binding(1) var t_tile: texture_2d<f32>;
@group(0) @binding(2) var s_linear: sampler;
@group(0) @binding(3) var t_lut3d: texture_3d<f32>;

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
    // Only clamp negative ringing: upper HDR highlights stay unclipped for linear processing.
    return max(acc / max(wsum, 1e-5), vec4<f32>(0.0));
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
    // Only clamp negative ringing: upper HDR highlights stay unclipped for linear processing.
    return max(acc / max(wsum, 1e-5), vec4<f32>(0.0));
}

fn sample_raw(uv: vec2<f32>, tex_size: vec2<f32>, filter_mode: u32) -> vec4<f32> {
    if filter_mode == 1u {
        return sample_bicubic(uv, tex_size);
    }
    if filter_mode == 2u {
        return sample_lanczos3(uv, tex_size);
    }
    return textureSampleLevel(t_tile, s_linear, uv, 0.0);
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

// ---------------------------------------------------------------------------
// Spatial filters (3x3 Gaussian soften; unsharp mask after soften)
// ---------------------------------------------------------------------------

// Spatial filter neighbors use cheap bilinear taps; the expensive Lanczos3/Catmull-Rom
// kernel runs once for the center sample. This decouples 3x3/5x5 filter cost from the
// resampling kernel (68 texture loads instead of 1224 for Lanczos3 + SoftenAndSharpen).
fn sample_neighbor_bilinear(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(t_tile, s_linear, uv, 0.0);
}

fn softened_with_center(center: vec4<f32>, uv: vec2<f32>, tex_size: vec2<f32>) -> vec4<f32> {
    let texel = vec2<f32>(1.0) / max(tex_size, vec2<f32>(1.0));
    let left = sample_neighbor_bilinear(uv - vec2<f32>(texel.x, 0.0));
    let right = sample_neighbor_bilinear(uv + vec2<f32>(texel.x, 0.0));
    let up = sample_neighbor_bilinear(uv - vec2<f32>(0.0, texel.y));
    let down = sample_neighbor_bilinear(uv + vec2<f32>(0.0, texel.y));
    let tl = sample_neighbor_bilinear(uv - texel);
    let tr = sample_neighbor_bilinear(uv + vec2<f32>(texel.x, -texel.y));
    let bl = sample_neighbor_bilinear(uv + vec2<f32>(-texel.x, texel.y));
    let br = sample_neighbor_bilinear(uv + texel);
    let rgb = (center.rgb * 4.0
        + (left.rgb + right.rgb + up.rgb + down.rgb) * 2.0
        + tl.rgb + tr.rgb + bl.rgb + br.rgb) / 16.0;
    return vec4<f32>(max(rgb, vec3<f32>(0.0)), center.a);
}

fn binomial5(k: i32) -> f32 {
    let a = abs(k);
    if a == 0 {
        return 6.0;
    }
    if a == 1 {
        return 4.0;
    }
    if a == 2 {
        return 1.0;
    }
    return 0.0;
}

fn wide_blur_with_center(center: vec4<f32>, uv: vec2<f32>, tex_size: vec2<f32>) -> vec4<f32> {
    let texel = vec2<f32>(1.0) / max(tex_size, vec2<f32>(1.0));
    var acc = center.rgb * 36.0;
    for (var dy = -2; dy <= 2; dy = dy + 1) {
        for (var dx = -2; dx <= 2; dx = dx + 1) {
            if dx == 0 && dy == 0 {
                continue;
            }
            let w = binomial5(dx) * binomial5(dy);
            let p = uv + vec2<f32>(f32(dx), f32(dy)) * texel;
            acc = acc + sample_neighbor_bilinear(p).rgb * w;
        }
    }
    return vec4<f32>(max(acc / 256.0, vec3<f32>(0.0)), center.a);
}

fn apply_spatial_filter(
    uv: vec2<f32>,
    tex_size: vec2<f32>,
    filter_mode: u32,
    filter_code: u32,
) -> vec4<f32> {
    let center = sample_raw(uv, tex_size, filter_mode);
    if filter_code == 0u {
        return center;
    }
    let soft = softened_with_center(center, uv, tex_size);
    if filter_code == 1u {
        return soft;
    }
    let wide = wide_blur_with_center(center, uv, tex_size);
    let sharp = soft.rgb + 0.5 * (soft.rgb - wide.rgb);
    return vec4<f32>(max(sharp, vec3<f32>(0.0)), soft.a);
}

// ---------------------------------------------------------------------------
// Input EOTF and linear-light adjustments
// ---------------------------------------------------------------------------

fn srgb_to_linear_channel(encoded: f32) -> f32 {
    let x = max(encoded, 0.0);
    if x <= 0.04045 {
        return x / 12.92;
    }
    return pow((x + 0.055) / 1.055, 2.4);
}

fn srgb_oetf_channel(linear: f32) -> f32 {
    let x = clamp(linear, 0.0, 1.0);
    if x <= 0.0031308 {
        return 12.92 * x;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn apply_adjustments(rgb_in: vec3<f32>, adjustments: vec4<f32>, flags: u32) -> vec3<f32> {
    var rgb = max(rgb_in, vec3<f32>(0.0));
    // Linear brightness offset (brightness / 100 already normalized in the uniform).
    rgb = rgb + vec3<f32>(adjustments.x);
    // Contrast around linear mid-gray 0.5, factor 1 + contrast/100.
    rgb = (rgb - vec3<f32>(0.5)) * (1.0 + adjustments.y) + vec3<f32>(0.5);
    // Saturation around Rec.709 luma, factor 1 + saturation/100.
    let luma = dot(max(rgb, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = mix(vec3<f32>(luma), rgb, 1.0 + adjustments.z);
    // Gamma: linear value ^ (1/gamma), gamma 1.0 is identity.
    // Skip pow() at identity so 0.0 avoids undefined pow(0, 1) and HDR values stay exact.
    let gamma = max(adjustments.w, 0.2);
    if abs(gamma - 1.0) > 1e-6 {
        rgb = pow(max(rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / gamma));
    }
    if (flags & 1u) != 0u {
        rgb = vec3<f32>(1.0) - rgb;
    }
    if (flags & 2u) != 0u {
        let y = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        rgb = vec3<f32>(y);
    } else if (flags & 4u) != 0u {
        let r = rgb.x;
        let g = rgb.y;
        let b = rgb.z;
        rgb = vec3<f32>(
            0.393 * r + 0.769 * g + 0.189 * b,
            0.349 * r + 0.686 * g + 0.168 * b,
            0.272 * r + 0.534 * g + 0.131 * b,
        );
    }
    return rgb;
}

// ---------------------------------------------------------------------------
// Output segment: HDR->SDR tone mapping and OutputColorSpace seam
// ---------------------------------------------------------------------------

fn bt2408_channel(x: f32) -> f32 {
    let v = max(x, 0.0);
    if v <= 0.75 {
        return v;
    }
    // Reference knee at 0.75 with a 0.75-stop shoulder asymptotically rolling into 1.0.
    return 0.75 + 0.25 * (1.0 - exp(-(v - 0.75) / 0.75));
}

fn tone_map(rgb: vec3<f32>, operator_code: u32) -> vec3<f32> {
    let x = max(rgb, vec3<f32>(0.0));
    if operator_code == 1u {
        // Reinhard: preserves highlight differences for >1.0 scene-linear values.
        return x / (vec3<f32>(1.0) + x);
    }
    if operator_code == 2u {
        return clamp(x, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec3<f32>(bt2408_channel(x.r), bt2408_channel(x.g), bt2408_channel(x.b));
}

const SCRGB_REFERENCE_WHITE_NITS: f32 = 80.0;
const PQ_MAX_LUMINANCE_NITS: f32 = 10000.0;
const F16_MAX_FINITE: f32 = 65504.0;

fn bt709_to_bt2020(rgb: vec3<f32>) -> vec3<f32> {
    // WGSL mat3x3<f32> is column-major: each vec3 is one basis column (BT.2020 image of
    // Rec.709 R, G, B primaries). Derived from D65 CIE 1931 xy primaries; each row sums to 1.0.
    let m = mat3x3<f32>(
        vec3<f32>(0.6274039, 0.0690973, 0.0163914),
        vec3<f32>(0.3292830, 0.9195404, 0.0880133),
        vec3<f32>(0.0433131, 0.0113623, 0.8955953),
    );
    return m * rgb;
}

fn pq_oetf_channel(linear: f32) -> f32 {
    let x = clamp(linear, 0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    let m1 = 2610.0 / 16384.0;
    let m2 = (2523.0 / 4096.0) * 128.0;
    let c1 = 3424.0 / 4096.0;
    let c2 = (2413.0 / 4096.0) * 32.0;
    let c3 = (2392.0 / 4096.0) * 32.0;
    let xm1 = pow(x, m1);
    let numerator = c1 + c2 * xm1;
    let denominator = 1.0 + c3 * xm1;
    return pow(clamp(numerator / denominator, 0.0, 1.0), m2);
}

fn encode_output(
    linear_rgb: vec3<f32>,
    is_hdr: bool,
    tone_code: u32,
    output_code: u32,
    display_headroom: f32,
    sdr_white_scale: f32,
) -> vec3<f32> {
    let safe_rgb = max(linear_rgb, vec3<f32>(0.0));
    if output_code == 1u {
        // Hdr10Pq (BT.2100 PQ, ST.2084): convert Rec.709 -> Rec.2020 linear primaries, then
        // encode absolute luminance ((bt2020 * sdr_white_nits) / 10000.0).
        // `sdr_white_scale` is `sdr_white_nits / 80.0`; `display_headroom` is reserved for
        // future display-referred tone mapping and must not divide absolute PQ luminance.
        let sdr_white_nits = sdr_white_scale * SCRGB_REFERENCE_WHITE_NITS;
        let bt2020 = max(bt709_to_bt2020(safe_rgb), vec3<f32>(0.0));
        let normalized = clamp(
            (bt2020 * sdr_white_nits) / PQ_MAX_LUMINANCE_NITS,
            vec3<f32>(0.0),
            vec3<f32>(1.0),
        );
        return vec3<f32>(
            pq_oetf_channel(normalized.r),
            pq_oetf_channel(normalized.g),
            pq_oetf_channel(normalized.b),
        );
    }
    if output_code == 2u {
        // ScRgbLinear (DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709): 1.0 == 80 nits, so linear
        // SDR white 1.0 scales by sdr_white_scale (= sdr_white_nits / 80.0). Keep highlights
        // unclipped above 1.0, bounded only by [0.0, 65504.0] (max finite binary16).
        let scaled = safe_rgb * sdr_white_scale;
        return clamp(scaled, vec3<f32>(0.0), vec3<f32>(F16_MAX_FINITE));
    }
    var rgb = linear_rgb;
    if is_hdr {
        rgb = tone_map(rgb, tone_code);
    }
    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec3<f32>(
        srgb_oetf_channel(rgb.r),
        srgb_oetf_channel(rgb.g),
        srgb_oetf_channel(rgb.b),
    );
}

fn apply_gamut_matrix(rgb: vec3<f32>, row0: vec4<f32>, row1: vec4<f32>, row2: vec4<f32>) -> vec3<f32> {
    // Convert row-major uniform rows into WGSL column-major mat3x3<f32>.
    let m = mat3x3<f32>(
        vec3<f32>(row0.x, row1.x, row2.x),
        vec3<f32>(row0.y, row1.y, row2.y),
        vec3<f32>(row0.z, row1.z, row2.z),
    );
    return max(m * rgb, vec3<f32>(0.0));
}

fn sample_monitor_lut(srgb: vec3<f32>, lut_size: f32) -> vec3<f32> {
    let n = max(lut_size, 1.0);
    // Exact half-voxel shift maps [0, 1] directly onto voxel centers [0.5/N, (N-0.5)/N].
    let uvw = clamp(srgb, vec3<f32>(0.0), vec3<f32>(1.0)) * ((n - 1.0) / n) + vec3<f32>(0.5 / n);
    return textureSampleLevel(t_lut3d, s_linear, uvw, 0.0).rgb;
}

fn extract_channel(rgb: vec3<f32>, channel_code: u32) -> vec3<f32> {
    if channel_code == 1u {
        return vec3<f32>(rgb.r);
    }
    if channel_code == 2u {
        return vec3<f32>(rgb.g);
    }
    if channel_code == 3u {
        return vec3<f32>(rgb.b);
    }
    return rgb;
}

fn srgb_vec_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(srgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec3<f32>(
        srgb_to_linear_channel(clamped.r),
        srgb_to_linear_channel(clamped.g),
        srgb_to_linear_channel(clamped.b),
    );
}

fn backdrop_srgb(mode: u32, frag_pos: vec2<f32>, cell_px: f32) -> vec3<f32> {
    if mode == 1u {
        return checker_color(frag_pos, cell_px);
    }
    if mode == 3u {
        return vec3<f32>(1.0);
    }
    if mode == 4u {
        return clamp(u_tile.bg_color.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec3<f32>(0.0);
}

fn composite_backdrop(
    fg_rgb: vec3<f32>,
    alpha: f32,
    frag_pos: vec2<f32>,
    output_code: u32,
) -> vec4<f32> {
    let mode = u32(u_tile.extra.x + 0.5);
    if mode == 0u {
        return vec4<f32>(fg_rgb, alpha);
    }
    let bg_srgb = backdrop_srgb(mode, frag_pos, u_tile.extra.y);
    var bg = bg_srgb;
    if output_code != 0u {
        // Non-SDR paths convert sRGB backdrop colors through EOTF into the output color space
        // without passing through the monitor 3D LUT.
        bg = encode_output(
            srgb_vec_to_linear(bg_srgb),
            false,
            0u,
            output_code,
            1.0,
            u_tile.hdr.z,
        );
    }
    return vec4<f32>(mix(bg, fg_rgb, alpha), 1.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let tex_size = u_tile.params.xy;
    let filter_mode = u32(u_tile.params.z + 0.5);
    let d4_code = u32(u_tile.params.w + 0.5);
    let uv = apply_d4_uv(in.uv, d4_code);

    let filter_code = u32(u_tile.effects.x + 0.5);
    let tone_code = u32(u_tile.effects.y + 0.5);
    let output_code = u32(u_tile.effects.z + 0.5);
    let flags = u32(u_tile.effects.w + 0.5);
    let is_hdr = (flags & 8u) != 0u;
    let is_float_input = (flags & 16u) != 0u;
    let fast_path = (flags & 32u) != 0u;
    let has_gamut = (flags & 128u) != 0u;
    let channel_code = u32(u_tile.hdr.w + 0.5);

    if channel_code == 4u {
        // Alpha mask bypasses EOTF, adjustments, tone mapping, OETF, LUT, and backdrops.
        let raw = sample_raw(uv, tex_size, filter_mode);
        let a = clamp(raw.a, 0.0, 1.0);
        return vec4<f32>(a, a, a, 1.0);
    }

    if fast_path {
        // Identity SDR fast path: Rgba8 keeps the legacy raw path byte-for-byte; linear
        // Rgba16Float SDR only needs the exact sRGB OETF and skips filters/adjustments/tone map.
        let raw = sample_raw(uv, tex_size, filter_mode);
        var rgb = raw.rgb;
        if is_float_input {
            rgb = vec3<f32>(
                srgb_oetf_channel(raw.r),
                srgb_oetf_channel(raw.g),
                srgb_oetf_channel(raw.b),
            );
        }
        return composite_backdrop(rgb, raw.a, in.clip_pos.xy, output_code);
    }

    let filtered = apply_spatial_filter(uv, tex_size, filter_mode, filter_code);
    var linear_in = filtered.rgb;
    if !is_float_input {
        linear_in = vec3<f32>(
            srgb_to_linear_channel(filtered.r),
            srgb_to_linear_channel(filtered.g),
            srgb_to_linear_channel(filtered.b),
        );
    }
    if has_gamut {
        linear_in = apply_gamut_matrix(
            linear_in,
            u_tile.gamut_row0,
            u_tile.gamut_row1,
            u_tile.gamut_row2,
        );
    }
    let adjusted = apply_adjustments(linear_in, u_tile.adjustments, flags);
    let exposed = adjusted * exp2(u_tile.hdr.x);
    let channel_rgb = extract_channel(exposed, channel_code);
    let backdrop_mode = u32(u_tile.extra.x + 0.5);
    if output_code != 0u && channel_code == 0u && backdrop_mode != 0u {
        // Composite translucent foreground against linearized sRGB backdrop in linear Rec.709
        // light before PQ/scRGB output encoding (and never through the monitor 3D LUT).
        let linear_bg = srgb_vec_to_linear(backdrop_srgb(backdrop_mode, in.clip_pos.xy, u_tile.extra.y));
        let blended = mix(linear_bg, max(channel_rgb, vec3<f32>(0.0)), filtered.a);
        let hdr_rgb = encode_output(
            blended,
            is_hdr,
            tone_code,
            output_code,
            u_tile.hdr.y,
            u_tile.hdr.z,
        );
        return vec4<f32>(hdr_rgb, 1.0);
    }
    var out_rgb = encode_output(
        channel_rgb,
        is_hdr,
        tone_code,
        output_code,
        u_tile.hdr.y,
        u_tile.hdr.z,
    );
    if output_code == 0u && u_tile.extra.w > 0.5 {
        // Apply monitor 3D LUT strictly to the foreground after sRGB OETF, never to the backdrop.
        out_rgb = sample_monitor_lut(out_rgb, u_tile.extra.z);
    }
    if channel_code != 0u {
        // Isolated R/G/B channels render as opaque grayscale so alpha blending never attenuates them.
        return vec4<f32>(out_rgb, 1.0);
    }
    return composite_backdrop(out_rgb, filtered.a, in.clip_pos.xy, output_code);
}
