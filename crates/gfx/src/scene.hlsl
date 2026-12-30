// A studio with one main light, a bluish one behind and soft light from every side.

cbuffer Frame : register(b0) {
    float4x4 screen;    // world to screen
    float4x4 lamp;      // world to shadow map
    float3 eye;
    float unused;
    float2 size;        // of the picture, in pixels
    float2 corner;      // of the piece being drawn
};

cbuffer Part : register(b1) {
    float4x4 world;
    float3 color;
    float roughness;
    float3 glow;
    float metal;
    float3 place;
    float skin;         // 1: rows of dots; 2: leather
};

Texture2D shadow : register(t0);
SamplerComparisonState compare : register(s0);

struct Pixel {
    float4 at : SV_Position;
    centroid float3 world : TEXCOORD0;
    centroid float3 normal : TEXCOORD1;
    centroid float3 local : TEXCOORD2;  // in the model, before it turns over
};

static const float PI = 3.14159265;
static const float3 KEY = normalize(float3(-9, 20, 7));
static const float3 RIM = normalize(float3(12, 6, -14));
static const float3 KEY_LIGHT = 1.55;
static const float3 RIM_LIGHT = float3(0.337, 0.479, 1.0) * 1.3;

// The room of the studio (three.js' RoomEnvironment): light panels as direction, power and solid angle,
// everything else as spherical harmonics.
static const float ROOM = 0.42;
static const float4 PANELS[6] = {
    float4(-0.765, 0.514, 0.388, 0.598), float4(-0.696, 0.625, -0.353, 0.456), float4(0.863, 0.494, -0.102, 1.323),
    float4(-0.029, 0.336, 0.941, 3.970), float4(0.211, 0.523, -0.826, 0.369), float4(0.0, 1.0, 0.001, 0.364),
};
static const float PANEL_SIZE[6] = { 0.0120, 0.0091, 0.0778, 0.0923, 0.0185, 0.0036 };

float harmonics(float3 d, float a, float4 b, float4 c) {
    return a + dot(b, float4(d.y, d.z, d.x, d.x * d.y)) + dot(c, float4(d.y * d.z, 3 * d.y * d.y - 1, d.x * d.z, d.x * d.x - d.z * d.z));
}

/// Light that reaches a matte surface facing `n`.
float around(float3 n) {
    return max(harmonics(n, 3.3249, float4(1.7610, 1.6293, 0.2634, 0.1662), float4(0.8936, -0.0168, -0.2936, -0.5797)), 0);
}

/// What a surface of this roughness mirrors in direction `r`.
float mirrored(float3 r, float rough) {
    float light = max(harmonics(r, 0.4949, float4(0.0957, -0.0198, 0.0488, 0.0632), float4(-0.0799, 0.2068, 0.0444, -0.0503)), 0);
    float blur = 0.5 / max(pow(rough, 4), 1e-4);
    for (int i = 0; i < 6; i++) {
        float sharp = 2 * PI / PANEL_SIZE[i];
        sharp = sharp * blur / (sharp + blur);
        light += PANELS[i].w * sharp / (2 * PI * (1 - exp(-2 * sharp))) * exp(sharp * (dot(r, PANELS[i].xyz) - 1));
    }
    return light;
}

/// Share of light mirrored from all around (Karis' approximation).
float3 mirror_share(float3 base, float rough, float facing) {
    float4 r = rough * float4(-1, -0.0275, -0.572, 0.022) + float4(1, 0.0425, 1.04, -0.04);
    float2 ab = float2(-1.04, 1.04) * (min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y) + r.zw;
    return base * ab.x + ab.y;
}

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

/// How much of the main light reaches a point.
float key_reaches(float3 at) {
    float4 p = mul(float4(at, 1), lamp);
    float2 uv = p.xy * float2(0.5, -0.5) + 0.5;
    float lit = 0;
    for (int x = -2; x <= 2; x++)
        for (int y = -2; y <= 2; y++)
            lit += shadow.SampleCmpLevelZero(compare, uv + float2(x, y) * 1.3 / 1024, p.z - 0.0008);
    return lit / 25;
}

/// Hides the steps between dark tones.
float grain(float2 at) {
    return (frac(52.9829189 * frac(dot(at, float2(0.06711056, 0.00583715)))) - 0.5) / 255;
}

/// Light to screen color (ACES film curve, as in three.js).
float3 film(float3 c) {
    c = mul(float3x3(0.59719, 0.35458, 0.04823, 0.07600, 0.90834, 0.01566, 0.02840, 0.13383, 0.83777), c * 0.88 / 0.6);
    c = (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729 * c + 0.4329510) + 0.238081);
    c = saturate(mul(float3x3(1.60475, -0.53108, -0.07367, -0.10208, 1.10813, -0.00605, -0.00327, -0.07276, 1.07602), c));
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1 / 2.4) - 0.055;
}

/// A direction that changes smoothly from place to place, without a pattern.
float3 wander(float3 at) {
    float3 cell = floor(at), f = at - cell, sum = 0;
    f = f * f * (3 - 2 * f);
    for (int i = 0; i < 8; i++) {
        float3 corner = float3(i & 1, i >> 1 & 1, i >> 2), share = lerp(1 - f, f, corner), p = cell + corner;
        float3 mixed = frac(p * float3(0.1031, 0.1030, 0.0973));
        mixed += dot(mixed, mixed.yxz + 33.33);
        sum += share.x * share.y * share.z * (frac((mixed.xxy + mixed.yxx) * mixed.zyx) * 2 - 1);
    }
    return sum;
}

/// How the relief of the plastic bends the normal at a point of the model. It fades before it gets smaller than a pixel.
float3 relief(float3 n, float3 at) {
    static const float STEP = 0.08; // centimeters from one dot to the next
    float pixel = max(length(ddx(at)), length(ddy(at))) / STEP;
    float3 bend = skin > 1.5 ? wander((at + at.yzx * 0.6 - at.zxy * 0.35) * 1.5 / STEP) * 0.13 : sin(at * 2 * PI / STEP) * (1 - n * n) * 0.17;
    return bend * saturate(1.6 - 2.6 * pixel);
}

Pixel part(float4 at : POSITION, float4 normal : NORMAL) {
    Pixel o;
    float4 p = mul(float4(at.xyz, 1), world);
    o.at = mul(p, screen);
    o.world = p.xyz;
    o.normal = mul(normal.xyz, (float3x3)world);
    o.local = at.xyz * length(world[0].xyz) + place;
    return o;
}

float4 caster(float4 at : POSITION) : SV_Position {
    return mul(mul(float4(at.xyz, 1), world), lamp);
}

float4 paint(Pixel i, bool front : SV_IsFrontFace) : SV_Target {
    float3 n = normalize(i.normal);
    if (skin > 0) {
        float3x3 turn = (float3x3)world / length(world[0].xyz);
        n = normalize(n + mul(relief(mul(turn, n), i.local), turn));
    }
    n *= front ? 1 : -1;
    float3 v = normalize(eye - i.world);
    float3 bend = max(abs(ddx(i.normal)), abs(ddy(i.normal))); // sharp folds get duller, or they would sparkle
    float facing = max(dot(n, v), 1e-3), rough = min(max(roughness, 0.0525) + max(bend.x, max(bend.y, bend.z)) / length(i.normal), 1);
    float3 matte = color * (1 - metal), base = lerp(0.04, color, metal);
    float3 c = glow;
    c += lamp_light(n, v, KEY, facing, matte, base, rough) * KEY_LIGHT * key_reaches(i.world + n * 0.04);
    c += lamp_light(n, v, RIM, facing, matte, base, rough) * RIM_LIGHT;
    c += ROOM * (matte / PI * around(n) + mirror_share(base, rough, facing) * mirrored(reflect(-v, n), rough));
    return float4(film(c) + grain(i.at.xy + corner), 1);
}

Pixel ground(uint corner : SV_VertexID) {
    Pixel o;
    o.world = float3(corner & 1 ? 17 : -17, -0.05, corner & 2 ? 17 : -17);
    o.at = mul(float4(o.world, 1), screen);
    o.normal = float3(0, 1, 0);
    o.local = 0;
    return o;
}

/// A pool of light under the model, with its shadow.
float4 paint_ground(Pixel i) : SV_Target {
    float2 at = i.at.xy + corner;
    float fade = smoothstep(1, 0.3, length(at / size * 2 - 1)); // gone before the picture ends
    float pool = 0.16 * saturate(1 - length(i.world.xz) / 17) * fade;
    float open = (1 - 0.85 * saturate(1 - length(i.world.xz / float2(5.5, 9)))) * (1 - 0.38 * (1 - key_reaches(i.world)));
    return float4(max(float3(0.588, 0.608, 0.667) * pool * open + grain(at), 0), 1 - (1 - pool) * open);
}
