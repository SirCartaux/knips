// Dieselben zehn Formen wie im Metal-Shader (mac/shader.metal). Die Instanzdaten kommen als Eckpunktattribute,
// damit auch Grafikkarten ohne Speicherpuffer im Vertex-Shader mitspielen.
struct U { size: vec2f, scale: f32, pad: f32 };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var sl: sampler;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(1) @binding(0) var img: texture_2d<f32>;
struct I { @location(0) rect: vec4f, @location(1) radii: vec4f, @location(2) c1: vec4f, @location(3) c2: vec4f, @location(4) p: vec4f, @location(5) uv: vec4f, @location(6) clip: vec4f, @location(7) x: vec4f };
struct V { @builtin(position) pos: vec4f, @location(0) lw: vec4f, @location(1) @interpolate(flat) hs: vec4f, @location(2) @interpolate(flat) radii: vec4f, @location(3) @interpolate(flat) c1: vec4f, @location(4) @interpolate(flat) c2: vec4f, @location(5) @interpolate(flat) p: vec4f, @location(6) @interpolate(flat) uv: vec4f, @location(7) @interpolate(flat) clip: vec4f, @location(8) @interpolate(flat) x: vec4f };

@vertex fn vs(@builtin(vertex_index) vid: u32, i: I) -> V {
    let q = vec2f(f32(vid & 1u), f32(vid >> 1u)) * 2.0 - 1.0;
    let pad = 1.5 / u.scale + i.x.w; let h = i.rect.zw * 0.5; let lp = q * (h + pad);
    let c = cos(i.x.z); let s = sin(i.x.z);
    let wp = i.rect.xy + h + vec2f(lp.x * c - lp.y * s, lp.x * s + lp.y * c);
    var o: V; o.lw = vec4f(lp, wp); o.hs = vec4f(h, i.rect.zw); o.radii = i.radii; o.c1 = i.c1; o.c2 = i.c2; o.p = i.p; o.uv = i.uv; o.clip = i.clip; o.x = i.x;
    o.pos = vec4f(wp / u.size * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0); return o;
}
fn sd_rr(p: vec2f, b: vec2f, r: vec4f) -> f32 {
    let rr = select(select(r.x, r.w, p.y > 0.0), select(r.y, r.z, p.y > 0.0), p.x > 0.0);
    let q = abs(p) - b + rr; return min(max(q.x, q.y), 0.0) + length(max(q, vec2f(0.0))) - rr;
}
fn blob_r(th: f32, n: f32, a: f32) -> f32 { return select((1.0 - abs(a)) + a * cos(n * th), 1.0, n < 0.5); }
fn sd_blob(p: vec2f, R: f32, sh: vec4f, t: f32) -> f32 {
    let th = atan2(p.y, p.x); let l = length(p); let e = 0.01;
    let r = R * mix(blob_r(th, sh.x, sh.y), blob_r(th, sh.z, sh.w), t);
    let r2 = R * mix(blob_r(th + e, sh.x, sh.y), blob_r(th + e, sh.z, sh.w), t);
    let dr = (r2 - r) / e / max(l, 1e-3); return (l - r) / sqrt(1.0 + dr * dr);
}
fn erf_(x: f32) -> f32 { let s = sign(x); let a = abs(x); var t = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a; t = t * t; return s - s / (t * t); }
fn cover_clip(v: V, px: f32) -> f32 { let h = v.clip.zw * 0.5; return saturate(0.5 - sd_rr(v.lw.zw - v.clip.xy - h, h, vec4f(v.x.x)) / px); }

@fragment fn fs(v: V) -> @location(0) vec4f {
    let px = 1.0 / u.scale; let kind = i32(v.x.y + 0.5); let hs = v.hs.xy; let size = v.hs.zw; let p = v.lw.xy;
    var col = v.c1; var cov = 1.0;
    switch kind {
    case 0: { // Rechteck mit Rand / Verlauf
        let d = sd_rr(p, hs, v.radii); cov = saturate(0.5 - d / px);
        if v.p.y > 0.0 { var t = saturate(length(p / hs)); if v.p.y < 1.5 { t = (p.y / hs.y) * 0.5 + 0.5; } else if v.p.y < 2.5 { t = (p.x / hs.x) * 0.5 + 0.5; } col = mix(v.c1, v.c2, saturate(t)); }
        else if v.p.x > 0.0 { let k = saturate(0.5 - (d + v.p.x) / px); let b = v.c2; let a = mix(b.a, v.c1.a, k); var rgb = vec3f(0.0); if a > 0.0 { rgb = mix(b.rgb * b.a, v.c1.rgb * v.c1.a, k) / a; } col = vec4f(rgb, a); }
    }
    case 1: { let d = sd_rr(p, hs, v.radii); let s = max(v.x.w * 0.42, 0.01); cov = 0.5 - 0.5 * erf_(d / (s * 1.4142)); }
    case 2: { let t = p / size + 0.5; if any(t < vec2f(0.0)) || any(t > vec2f(1.0)) { discard; } cov = textureSampleLevel(atlas, sl, mix(v.uv.xy, v.uv.zw, t), 0.0).r; }
    case 3: { // Bild, wahlweise mit Form-Maske
        let t = p / size + 0.5; let s = textureSampleLevel(img, sl, mix(v.uv.xy, v.uv.zw, saturate(t)), 0.0);
        var d = sd_rr(p, hs, v.radii); if v.p.x > 0.5 { d = sd_blob(p, min(hs.x, hs.y), vec4f(v.p.x, v.p.y, v.p.x, v.p.y), 0.0); }
        let m = saturate(0.5 - d / px) * v.c1.a;
        if v.p.z > 0.5 { cov = s.a * m; col = vec4f(v.c1.rgb, 1.0); } else { return s * m * cover_clip(v, px); }
    }
    case 9: { // Schatten entlang der Bildtransparenz
        let s = max(v.x.w * 0.42, 0.01); var sum = 0.0; var wt = 0.0;
        for (var k = 0; k < 40; k++) {
            let r = 2.3 * s * sqrt((f32(k) + 0.5) / 40.0); let a = f32(k) * 2.3999632; let w = exp(-r * r / (2.0 * s * s));
            let q = p + r * vec2f(cos(a), sin(a)); let e = hs - abs(q); let i = saturate(0.5 + min(e.x, e.y) / (0.35 * s));
            sum += w * i * textureSampleLevel(img, sl, mix(v.uv.xy, v.uv.zw, saturate(q / size + 0.5)), 0.0).a; wt += w;
        }
        cov = sum / wt;
    }
    case 4: { cov = saturate(0.5 - sd_blob(p, min(hs.x, hs.y), v.p, v.uv.x) / px); }
    case 5: { // Wellenlinie
        let k = 6.2831853 / v.p.y; let x = p.x + hs.x; let x0 = v.uv.x + v.p.w * 0.5; let x1 = max(x0, v.uv.y - v.p.w * 0.5); let cx = clamp(x, x0, x1);
        let f = v.p.x * sin(k * cx + v.p.z); let df = v.p.x * k * cos(k * cx + v.p.z);
        var d = length(vec2f(x - cx, p.y - f)); if x == cx { d = abs(p.y - f) / sqrt(1.0 + df * df); } cov = saturate(0.5 - (d - v.p.w * 0.5) / px);
    }
    case 6: { // Bogen
        let R = min(hs.x, hs.y) - v.p.x * 0.5 - abs(v.p.w); var th = atan2(p.y, p.x) - v.p.y; th = th - 6.2831853 * floor(th / 6.2831853);
        let sw = v.p.z; let wr = R + v.p.w * sin(v.uv.x * (th + v.p.y) + v.uv.y); var d = abs(length(p) - wr);
        if th > sw { let a0 = v.p.y; let a1 = v.p.y + sw; let r0 = R + v.p.w * sin(v.uv.x * a0 + v.uv.y); let r1 = R + v.p.w * sin(v.uv.x * a1 + v.uv.y); d = min(length(p - r0 * vec2f(cos(a0), sin(a0))), length(p - r1 * vec2f(cos(a1), sin(a1)))); }
        cov = saturate(0.5 - (d - v.p.x * 0.5) / px);
    }
    case 7: { // Strecke, optional gestrichelt
        let pa = p - v.uv.xy; let ba = v.uv.zw - v.uv.xy; let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0); let d = length(pa - ba * h); cov = saturate(0.5 - (d - v.p.x * 0.5) / px);
        if v.p.y > 0.0 { let L = length(ba) * h + v.p.z; var m = L % (v.p.y * 2.0); if m < 0.0 { m += v.p.y * 2.0; } cov *= saturate(0.5 + (v.p.y - m) / px) * saturate(0.5 + m / px); }
    }
    case 8: { let soft = max(px, v.uv.w); cov = saturate(0.5 - sd_rr(p, hs, v.radii) / px) * saturate(0.5 - (length(p - v.uv.xy) - v.uv.z) / soft); }
    default: {}
    }
    cov *= cover_clip(v, px); let a = col.a * cov; return vec4f(col.rgb * a, a);
}
