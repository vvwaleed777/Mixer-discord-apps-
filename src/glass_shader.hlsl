// ============================================================================
//  Windows Audio Balancer — Liquid Glass HLSL Shader (SM 4.0)
//
//  Ported from the measured optical model in liquidglass-1.0.0:
//    docs/research/synthesised-shader.agsl
//    docs/research/optical-model.md
//    docs/research/parameters.md
//
//  Pipeline per glass panel:
//    0  geometry        sdRoundRect + wide-epsilon gradient + axisFade
//    1  refraction      superellipse bevel -> exact Snell deviation (n = 1.5)
//    2  dispersion      RGB chromatic split (uDispersion = 0.018)
//    3  scatter         19-tap rotated disc blur (0 at rim, full in interior)
//    4  echo            mirrored edge band over outer ~third
//    5  adaptation      per-pixel tone-mapped tint
//    6  legibility      local contrast lifts tint strength
//    7  lighting        inner shadow, 2-lobe bevel specular, Fresnel, edge line
//    8  interaction     hover/press Gaussian magnifier (-0.17) & glow (+0.06)
// ============================================================================

struct VSOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

VSOut vs_fullscreen(uint id : SV_VertexID) {
    VSOut o;
    float2 p = float2((id << 1) & 2, id & 2);
    o.uv = p;
    o.pos = float4(p * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

// ------------------------------------------------------------ backdrop pass --

cbuffer BackdropCB : register(b0) {
    float2 uResolution;
    float  uTime;
    float  uDark;       // 1 = dark aurora, 0 = light luminous pearl
};

float2 hash2(float2 p) {
    return frac(sin(float2(dot(p, float2(127.1, 311.7)), dot(p, float2(269.5, 183.3)))) * 43758.5453);
}

float4 ps_backdrop(VSOut i) : SV_Target {
    float2 uv = i.uv;
    float aspect = uResolution.x / max(uResolution.y, 1.0);
    float2 p = float2((uv.x - 0.5) * aspect, uv.y - 0.5);
    float t = uTime * 0.22;

    // Fluid slow-moving light orbs so glass panels visibly refract & bend light
    float2 c1 = float2(sin(t * 0.9) * 0.42, cos(t * 0.7) * 0.26) + float2(-0.34, -0.18);
    float2 c2 = float2(cos(t * 0.65) * 0.40, sin(t * 0.85) * 0.28) + float2(0.36, -0.14);
    float2 c3 = float2(sin(t * 0.55 + 2.1) * 0.35, cos(t * 0.6 + 1.2) * 0.22) + float2(0.05, 0.32);
    float2 c4 = float2(cos(t * 0.5 + 4.0) * 0.32, sin(t * 0.75 + 0.5) * 0.24) + float2(-0.18, 0.22);

    float o1 = exp(-dot(p - c1, p - c1) * 3.8);
    float o2 = exp(-dot(p - c2, p - c2) * 3.4);
    float o3 = exp(-dot(p - c3, p - c3) * 4.2);
    float o4 = exp(-dot(p - c4, p - c4) * 5.0);

    // Subtle crisp diagonal refraction ribbons behind the glass (classic iOS 26 showcase cue)
    float diag = p.x * 0.85 + p.y * 0.52;
    float rib1 = exp(-pow((diag - sin(t * 0.4) * 0.25) * 3.5, 2.0));
    float rib2 = exp(-pow((diag + 0.38 + cos(t * 0.35) * 0.15) * 5.2, 2.0));

    // Fine architectural grid lines softened radially so Snell rim lensing is clearly visible
    float2 g = abs(frac(uv * float2(18.0, 14.0) + float2(t * 0.03, 0.0)) - 0.5);
    float grid = smoothstep(0.485, 0.498, max(g.x, g.y)) * 0.08;

    float3 darkBase = lerp(float3(0.045, 0.052, 0.075), float3(0.025, 0.028, 0.045), uv.y);
    float3 darkCol = darkBase
        + float3(0.11, 0.62, 0.34) * o1 * 0.55   // emerald (Apps accent)
        + float3(0.28, 0.36, 0.92) * o2 * 0.62   // indigo (Discord accent)
        + float3(0.14, 0.52, 0.78) * o3 * 0.38   // cyan mist
        + float3(0.55, 0.22, 0.68) * o4 * 0.26   // violet aura
        + float3(0.32, 0.58, 0.78) * rib1 * 0.12
        + float3(0.42, 0.85, 0.58) * rib2 * 0.09
        + float3(0.65, 0.78, 1.0) * grid;

    float3 lightBase = lerp(float3(0.91, 0.94, 0.98), float3(0.84, 0.88, 0.95), uv.y);
    float3 lightCol = lightBase
        + float3(0.28, 0.82, 0.52) * o1 * 0.36
        + float3(0.40, 0.48, 0.98) * o2 * 0.40
        + float3(0.35, 0.72, 0.98) * o3 * 0.30
        + float3(0.82, 0.58, 0.96) * o4 * 0.22
        + float3(1.0, 1.0, 1.0) * (rib1 * 0.22 + rib2 * 0.14)
        - float3(0.25, 0.28, 0.36) * grid * 0.65;

    float3 col = lerp(lightCol, darkCol, uDark);

    // Subtle film dither to prevent gradient banding
    float grain = (hash2(uv * uResolution).x - 0.5) / 255.0;
    return float4(saturate(col + grain), 1.0);
}

// --------------------------------------------------------------- glass pass --

Texture2D    uBackdropTex : register(t0);
SamplerState uLinearClamp : register(s0);

cbuffer GlassCB : register(b0) {
    float2 uGlassRes;      // viewport size in px
    float2 uRectPos;       // panel top-left in px
    float2 uRectSize;      // panel size in px
    float2 uTouch;         // mouse/touch position in panel-local px
    float4 uRadii;         // TL, TR, BR, BL corner radii in px
    float4 uTint;          // rgb + alpha
    float  uBand;          // refraction band width in px
    float  uDepth;         // peak rim displacement in px
    float  uBlur;          // interior scatter radius in px
    float  uBevel;         // lit bevel width in px
    float  uTouchAmt;      // 0..1 hover/press intensity
    float  uSpecular;      // specular gain
    float  uMirror;        // mirrored edge echo gain
    float  uShadowAlpha;   // drop shadow strength
};

float sdRoundRect(float2 p, float2 halfSize, float4 r) {
    float2 rr = (p.x > 0.0) ? r.yz : r.xw;
    float radius = (p.y > 0.0) ? rr.y : rr.x;
    radius = min(radius, min(halfSize.x, halfSize.y));
    float2 q = abs(p) - halfSize + radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - radius;
}

float2 rotVec(float2 v, float2 rot) {
    return float2(v.x * rot.x - v.y * rot.y, v.x * rot.y + v.y * rot.x);
}

float2 tapRotation(float2 coord) {
    float3 q = frac(float3(coord.x, coord.y, coord.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    float a = frac((q.x + q.y) * q.z) * 6.2831853;
    return float2(cos(a), sin(a));
}

float3 sampleBackdrop(float2 px) {
    float2 uv = clamp(px / max(uGlassRes, 1.0), 0.001, 0.999);
    return uBackdropTex.SampleLevel(uLinearClamp, uv, 0.0).rgb;
}

float3 blurredAt(float2 p, float radius, float2 rot) {
    if (radius < 0.5) {
        return sampleBackdrop(p);
    }
    float inner = radius * 0.55;
    float mid = radius * 0.80;
    float3 sum = sampleBackdrop(p);
    sum += sampleBackdrop(p + inner * rotVec(float2( 1.000,  0.000), rot));
    sum += sampleBackdrop(p + inner * rotVec(float2( 0.500,  0.866), rot));
    sum += sampleBackdrop(p + inner * rotVec(float2(-0.500,  0.866), rot));
    sum += sampleBackdrop(p + inner * rotVec(float2(-1.000,  0.000), rot));
    sum += sampleBackdrop(p + inner * rotVec(float2(-0.500, -0.866), rot));
    sum += sampleBackdrop(p + inner * rotVec(float2( 0.500, -0.866), rot));
    sum += sampleBackdrop(p + mid   * rotVec(float2( 0.966,  0.259), rot));
    sum += sampleBackdrop(p + mid   * rotVec(float2( 0.259,  0.966), rot));
    sum += sampleBackdrop(p + mid   * rotVec(float2(-0.707,  0.707), rot));
    sum += sampleBackdrop(p + mid   * rotVec(float2(-0.966, -0.259), rot));
    sum += sampleBackdrop(p + mid   * rotVec(float2(-0.259, -0.966), rot));
    sum += sampleBackdrop(p + mid   * rotVec(float2( 0.707, -0.707), rot));
    sum += sampleBackdrop(p + radius * rotVec(float2( 0.866,  0.500), rot));
    sum += sampleBackdrop(p + radius * rotVec(float2( 0.000,  1.000), rot));
    sum += sampleBackdrop(p + radius * rotVec(float2(-0.866,  0.500), rot));
    sum += sampleBackdrop(p + radius * rotVec(float2(-0.866, -0.500), rot));
    sum += sampleBackdrop(p + radius * rotVec(float2( 0.000, -1.000), rot));
    sum += sampleBackdrop(p + radius * rotVec(float2( 0.866, -0.500), rot));
    return sum * (1.0 / 19.0);
}

float luma(float3 c) {
    return dot(c, float3(0.2126, 0.7152, 0.0722));
}

float bevelSlope(float e, float p) {
    float u = 1.0 - clamp(e, 0.002, 0.998);
    float up = pow(u, p);
    return pow(u, p - 1.0) / pow(max(1.0 - up, 1e-4), 1.0 - 1.0 / p);
}

float snellShift(float slope, float ior) {
    float inv = rsqrt(1.0 + slope * slope);
    float si = slope * inv;
    float ci = inv;
    float st = si / max(ior, 1.0001);
    float ct = sqrt(max(1.0 - st * st, 0.0));
    return (si * ct - ci * st) / max(ci * ct + si * st, 1e-4);
}

float3 toneMappedTint(float3 tint, float bgLuma, float adapt) {
    float g = saturate(bgLuma);
    float value = lerp(1.0, lerp(1.10, 0.88, g), adapt);
    float sat = lerp(1.0, lerp(0.88, 1.06, g), adapt);
    float mean = dot(tint, float3(1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0));
    float3 shifted = mean + (tint - mean) * sat;
    return saturate(shifted * value);
}

float4 ps_glass(VSOut i) : SV_Target {
    float2 coord = i.pos.xy;
    float2 local = coord - uRectPos;
    float2 halfSize = uRectSize * 0.5;
    float2 p = local - halfSize;

    // Soft drop shadow outside the glass panel
    float sdShadow = sdRoundRect(p - float2(0.0, 6.0), halfSize, uRadii);
    float shadow = (1.0 - smoothstep(-2.0, 20.0, sdShadow)) * uShadowAlpha;

    float d = sdRoundRect(p, halfSize, uRadii);
    float coverage = 1.0 - smoothstep(-0.75, 0.75, d);
    if (coverage <= 0.001) {
        if (shadow <= 0.001) discard;
        return float4(0.0, 0.0, 0.0, shadow);
    }

    // 0. Geometry: wide-epsilon gradient eliminates the medial-axis seam.
    float eps = clamp(uBand * 0.3, 1.0, 16.0);
    float2 g = float2(
        sdRoundRect(p + float2(eps, 0.0), halfSize, uRadii) - sdRoundRect(p - float2(eps, 0.0), halfSize, uRadii),
        sdRoundRect(p + float2(0.0, eps), halfSize, uRadii) - sdRoundRect(p - float2(0.0, eps), halfSize, uRadii));
    float gLen = length(g);
    float2 n = g / max(gLen, 1e-5);
    float axisFade = smoothstep(0.15, 0.80, gLen / (2.0 * eps));

    float depth = max(-d, 0.0);
    float e = saturate(depth / max(uBand, 0.001));
    float ior = 1.5;
    float pw = 2.0;
    float slope = bevelSlope(e, pw);

    // 1. Refraction: exact Snell deviation, normalized at the rim, C1 seam fade.
    float bend = snellShift(slope, ior) / max(snellShift(bevelSlope(0.0, pw), ior), 1e-4);
    bend *= smoothstep(1.0, 0.75, e) * axisFade * smoothstep(0.0, 1.5, depth);
    bend = saturate(bend);

    float scale = saturate((min(uRectSize.x, uRectSize.y) - 56.0) / (320.0 - 56.0));
    float lens = uDepth * lerp(0.85, 1.25, scale);

    // 8a. Interactive hover/press Gaussian magnifier.
    float2 td = local - uTouch;
    float tr = max(min(uRectSize.x, uRectSize.y), 1.0);
    float tFall = exp(-dot(td, td) / (tr * tr)) * saturate(uTouchAmt);
    float2 baseCoord = coord - td * (tFall * 0.17);

    float2 push = n * bend * lens;

    // 2. Dispersion (measured 0.018 default).
    float split = 0.018 * bend;
    float3 sharp = float3(
        sampleBackdrop(baseCoord + push * (1.0 - split)).r,
        sampleBackdrop(baseCoord + push).g,
        sampleBackdrop(baseCoord + push * (1.0 + split)).b);

    // 3. Scatter: crisp at rim, frosted in interior.
    float3 soft = blurredAt(baseCoord + push, uBlur * e, tapRotation(coord));
    float rimSharp = (1.0 - e) * (1.0 - e);
    float3 bg = lerp(soft, sharp, rimSharp);

    // 4. Mirrored edge band echo.
    float mirrorW = max(14.0, min(halfSize.x, halfSize.y) * 0.7);
    float mBand = 1.0 - saturate(depth / mirrorW);
    float mirrorMask = mBand * mBand * axisFade * smoothstep(0.0, 1.5, depth);
    float3 echo = sampleBackdrop(baseCoord - n * (mirrorMask * lens * 3.0));
    bg = lerp(bg, echo, saturate(mirrorMask * uMirror));

    float bgLuma = luma(bg);

    // 6. Local contrast legibility lift.
    float contrast = saturate(abs(luma(sharp) - luma(soft)) * 4.0);

    // 5. Tone-mapped tint.
    float3 tinted = toneMappedTint(uTint.rgb, bgLuma, 0.65);
    float strength = saturate(uTint.a * lerp(0.9, 1.25, scale) + 0.6 * contrast * 0.25);
    strength = min(strength, 0.95);
    float3 col = lerp(bg, tinted, strength);

    // 7. Two-sided bevel lighting + Schlick Fresnel + edge line.
    float2 lightDir = normalize(float2(-0.35, -0.94));
    float facing = dot(n, lightDir);
    float bevelBand = smoothstep(uBevel, 0.0, depth);
    float innerLine = max(smoothstep(uBevel * 2.2, 0.0, depth) - bevelBand, 0.0);
    col -= innerLine * 0.07 * lerp(0.9, 1.15, scale);

    float cosI = rsqrt(1.0 + slope * slope);
    float f0 = 0.04;
    float fres = f0 + (1.0 - f0) * pow(max(1.0 - cosI, 0.0), 5.0);

    float keyLobe = pow(max(facing, 0.0), 6.0) * bevelBand;
    float counterLobe = pow(max(-facing, 0.0), 9.6) * bevelBand * 0.35;
    float edge = smoothstep(2.0, 0.0, depth);
    float edgeLine = edge * (0.07 + 0.5 * max(facing, 0.0));
    col += (keyLobe + counterLobe + edgeLine) * uSpecular + fres * 0.10 * bevelBand;

    // 8b. Interactive peak luminance lift (+0.06 measured iOS 26 value).
    col += tFall * 0.06;

    // Composite premultiplied glass over shadow.
    float outAlpha = max(coverage, shadow);
    float3 outRgb = lerp(float3(0.0, 0.0, 0.0), saturate(col), coverage);
    return float4(outRgb, outAlpha);
}
