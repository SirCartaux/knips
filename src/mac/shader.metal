#include <metal_stdlib>
using namespace metal;
struct Inst { float4 rect, radii, c1, c2, p, uv, clip, x; };
struct U { float2 size; float scale; float pad; };
struct V { float4 pos [[position]]; float2 lp; float2 wp; uint id [[flat]]; };

vertex V vs(uint vid [[vertex_id]], uint iid [[instance_id]], const device Inst* insts [[buffer(0)]], constant U& u [[buffer(1)]]) {
    const device Inst& i = insts[iid];
    float2 q = float2(vid & 1, vid >> 1) * 2.0 - 1.0;
    float pad = 1.5 / u.scale + i.x.w;
    float2 half_ = i.rect.zw * 0.5;
    float2 lp = q * (half_ + pad);
    float c = cos(i.x.z), s = sin(i.x.z);
    float2 wp = i.rect.xy + half_ + float2(lp.x * c - lp.y * s, lp.x * s + lp.y * c);
    V o; o.lp = lp; o.wp = wp; o.id = iid;
    o.pos = float4(wp / u.size * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}
static float sd_rr(float2 p, float2 b, float4 r) {
    float rr = p.x > 0 ? (p.y > 0 ? r.z : r.y) : (p.y > 0 ? r.w : r.x);
    float2 q = abs(p) - b + rr;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rr;
}
static float blob_r(float th, float n, float a) { return n < 0.5 ? 1.0 : (1.0 - abs(a)) + a * cos(n * th); }
// Abstand zu einer Wellenform-Rundung (Cookie, Kleeblatt, Sonne …), zwischen zwei Formen überblendet.
static float sd_blob(float2 p, float R, float4 sh, float t) {
    float th = atan2(p.y, p.x), l = length(p);
    float r = R * mix(blob_r(th, sh.x, sh.y), blob_r(th, sh.z, sh.w), t);
    float e = 0.01;
    float r2 = R * mix(blob_r(th + e, sh.x, sh.y), blob_r(th + e, sh.z, sh.w), t);
    float dr = (r2 - r) / e / max(l, 1e-3);
    return (l - r) / sqrt(1.0 + dr * dr);
}
static float sd_seg(float2 p, float2 a, float2 b, thread float& h) {
    float2 pa = p - a, ba = b - a; h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}
static float erf_(float x) { float s = sign(x), a = abs(x); float t = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a; t *= t; return s - s / (t * t); }

fragment float4 fs(V v [[stage_in]], const device Inst* insts [[buffer(0)]], constant U& u [[buffer(1)]],
                   texture2d<float> atlas [[texture(0)]], texture2d<float> img [[texture(1)]]) {
    constexpr sampler sl(filter::linear, mip_filter::linear, address::clamp_to_edge);
    const device Inst& i = insts[v.id];
    float px = 1.0 / u.scale;
    int kind = int(i.x.y);
    float2 hs = i.rect.zw * 0.5, p = v.lp;
    float4 col = i.c1; float cov = 1.0;
    switch (kind) {
    case 0: { // Rechteck mit Rand / Verlauf
        float d = sd_rr(p, hs, i.radii);
        cov = saturate(0.5 - d / px);
        if (i.p.y > 0) { float t = i.p.y < 1.5 ? (p.y / hs.y) * .5 + .5 : (i.p.y < 2.5 ? (p.x / hs.x) * .5 + .5 : saturate(length(p / hs))); col = mix(i.c1, i.c2, saturate(t)); }
        else if (i.p.x > 0) { float in_ = saturate(0.5 - (d + i.p.x) / px); float4 b = i.c2;
            float a = mix(b.a, i.c1.a, in_); float3 rgb = a > 0 ? (mix(b.rgb * b.a, i.c1.rgb * i.c1.a, in_) / a) : float3(0); col = float4(rgb, a); }
        break; }
    case 1: { float d = sd_rr(p, hs, i.radii); float s = max(i.x.w * 0.42, 0.01); cov = 0.5 - 0.5 * erf_(d / (s * 1.4142)); break; }
    case 2: { float2 t = (p / i.rect.zw) + 0.5; if (any(t < 0.0) || any(t > 1.0)) discard_fragment(); cov = atlas.sample(sl, mix(i.uv.xy, i.uv.zw, t)).r; break; }
    case 3: { // Bild, wahlweise mit Form-Maske
        float2 t = (p / i.rect.zw) + 0.5;
        float4 s = img.sample(sl, mix(i.uv.xy, i.uv.zw, saturate(t)));
        float d = i.p.x > 0.5 ? sd_blob(p, min(hs.x, hs.y), float4(i.p.x, i.p.y, i.p.x, i.p.y), 0) : sd_rr(p, hs, i.radii);
        float m = saturate(0.5 - d / px) * i.c1.a;
        if (i.p.z > 0.5) { cov = s.a * m; col = float4(i.c1.rgb, 1); break; } // als Maske eingefärbt
        float ca = 1.0; { float2 h = i.clip.zw * .5; ca = saturate(0.5 - sd_rr(v.wp - i.clip.xy - h, h, float4(i.x.x)) / px); }
        return s * m * ca; }
    case 9: { // Schatten entlang der Bildtransparenz: 40 gewichtete Proben auf einer Spirale
        float s = max(i.x.w * 0.42, 0.01), sum = 0.0, wt = 0.0;
        for (int k = 0; k < 40; k++) {
            float r = 2.3 * s * sqrt((float(k) + 0.5) / 40.0), a = float(k) * 2.3999632; float w = exp(-r * r / (2.0 * s * s));
            float2 q = p + r * float2(cos(a), sin(a)); float2 e = hs - abs(q); float in_ = saturate(0.5 + min(e.x, e.y) / (0.35 * s));
            sum += w * in_ * img.sample(sl, mix(i.uv.xy, i.uv.zw, saturate(q / i.rect.zw + 0.5)), level(0)).a; wt += w;
        }
        cov = sum / wt; break; }
    case 4: cov = saturate(0.5 - sd_blob(p, min(hs.x, hs.y), i.p, i.uv.x) / px); break;
    case 5: { // Wellenlinie: p = (Amplitude, Wellenlänge, Phase, Stärke), uv.xy = Bereich in Punkten
        float k = 6.2831853 / i.p.y; float x = p.x + hs.x;
        float x0 = i.uv.x + i.p.w * .5, x1 = max(x0, i.uv.y - i.p.w * .5);
        float cx = clamp(x, x0, x1);
        float f = i.p.x * sin(k * cx + i.p.z), df = i.p.x * k * cos(k * cx + i.p.z);
        float d = (x == cx) ? abs(p.y - f) / sqrt(1.0 + df * df) : length(float2(x - cx, p.y - f));
        cov = saturate(0.5 - (d - i.p.w * .5) / px); break; }
    case 6: { // Bogen: p = (Stärke, Start, Spanne, Wellen-Amplitude), uv = (Wellenzahl, Phase)
        float R = min(hs.x, hs.y) - i.p.x * .5 - abs(i.p.w); float th = atan2(p.y, p.x) - i.p.y; th = th - 6.2831853 * floor(th / 6.2831853);
        float sw = i.p.z; float wr = R + i.p.w * sin(i.uv.x * (th + i.p.y) + i.uv.y);
        float d;
        if (th <= sw) d = abs(length(p) - wr);
        else { float a0 = i.p.y, a1 = i.p.y + sw; float r0 = R + i.p.w * sin(i.uv.x * a0 + i.uv.y), r1 = R + i.p.w * sin(i.uv.x * a1 + i.uv.y);
            d = min(length(p - r0 * float2(cos(a0), sin(a0))), length(p - r1 * float2(cos(a1), sin(a1)))); }
        cov = saturate(0.5 - (d - i.p.x * .5) / px); break; }
    case 7: { // Strecke, optional gestrichelt
        float h; float d = sd_seg(p, i.uv.xy, i.uv.zw, h); cov = saturate(0.5 - (d - i.p.x * .5) / px);
        if (i.p.y > 0) { float L = length(i.uv.zw - i.uv.xy) * h + i.p.z; float m = fmod(L, i.p.y * 2.0); if (m < 0) m += i.p.y * 2.0; cov *= saturate(0.5 + (i.p.y - m) / px) * saturate(0.5 + m / px); }
        break; }
    case 8: { // Druckwelle: Kreis (uv.xy, Radius uv.z) innerhalb der Form
        float d = max(sd_rr(p, hs, i.radii), (length(p - i.uv.xy) - i.uv.z)); float soft = max(px, i.uv.w);
        cov = saturate(0.5 - sd_rr(p, hs, i.radii) / px) * saturate(0.5 - (length(p - i.uv.xy) - i.uv.z) / soft); (void)d; break; }
    }
    float2 h = i.clip.zw * .5;
    cov *= saturate(0.5 - sd_rr(v.wp - i.clip.xy - h, h, float4(i.x.x)) / px);
    float a = col.a * cov;
    return float4(col.rgb * a, a);
}
