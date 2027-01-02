// How surfaces answer to light. It goes before every other shader.

static const float PI = 3.14159265;

/// Matte and mirrored light of one lamp (GGX).
float3 lamp_light(float3 n, float3 v, float3 l, float facing, float3 matte, float3 base, float rough) {
    float lit = saturate(dot(n, l));
    float3 h = normalize(l + v);
    float a = rough * rough, a2 = a * a, nh = saturate(dot(n, h));
    float d = nh * nh * (a2 - 1) + 1;
    float spread = a2 / (PI * d * d);
    float seen = 0.5 / max(lit * sqrt(a2 + (1 - a2) * facing * facing) + facing * sqrt(a2 + (1 - a2) * lit * lit), 1e-4);
    float3 edge = base + (1 - base) * pow(1 - saturate(dot(v, h)), 5);
    return lit * (matte / PI + edge * spread * seen);
}

/// Hides the steps between dark tones.
float grain(float2 at) {
    return (frac(52.9829189 * frac(dot(at, float2(0.06711056, 0.00583715)))) - 0.5) / 255;
}

/// Light to screen color, without any film curve.
float3 encoded(float3 c) {
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1 / 2.4) - 0.055;
}
