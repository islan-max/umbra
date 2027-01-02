// A keyboard on a dark desk, lit by its own lights too, and one of its keys taken apart in front of it.

cbuffer Frame : register(b0) {
    float4x4 screen;    // world to screen
    float4x4 lamp;      // world to shadow map
    float4x4 board;     // world to keyboard
    float3 eye;
    float room;         // power of the light from all around
    float3 key_at;      // where each light comes from
    float reach;        // how fast the light of the LEDs fades up the side of a key
    float3 key_light;
    float cap_light;    // how much of it a key takes
    float3 rim_at;
    float power;        // of the LEDs
    float3 rim_light;
    float contact;      // how dark it is right under the keyboard
    float3 fill_at;
    float contact_size;
    float3 fill_light;
    float contact_turn;
    float3 spot_at;     // the LED of the open key
    float veil;         // how much of the keyboard is hidden behind it
    float3 spot_way;
    float unused;
    float3 spot_light;
    float unused_too;
};

cbuffer Tile : register(b1) {
    float2 size;        // of the picture, in pixels
    float2 corner;      // of the piece being drawn
};

Texture2D shadow : register(t0);
Texture2D leds : register(t1);      // seen from above the keyboard
Texture2D bumps : register(t2);     // height of the plastic (red) and of the fabric (green)
Texture2D behind : register(t3);    // what is seen through the clear pieces
// The room of the studio (three.js' RoomEnvironment), a square for each of 8 roughnesses and the last one for what is
// matte. Each square is every direction, folded from a sphere.
Texture2D<float> room_light : register(t4);
Texture2D<float2> shares : register(t5); // of light mirrored from all around, by roughness and angle
SamplerComparisonState compare : register(s0);
SamplerState smooth : register(s1);
SamplerState tiled : register(s2);

// What changes the way a piece is painted.
static const float BURIED = 1;  // no shadow falls on it
static const float CASE = 2;
static const float CAP = 3;
static const float CLOTH = 4;
static const float CORD = 5;

struct Look {
    float3 x : PLACE0;
    float3 y : PLACE1;
    float3 z : PLACE2;
    float3 at : PLACE3;
    float4 color : LOOK0;   // and roughness
    float4 glow : LOOK1;    // and metal
    float4 spill : LOOK2;   // how much LED light it takes, and how much of the other lights
    float4 about : LOOK3;   // kind, size of the piece in centimeters, relief, height over what is under it
};

struct Pixel {
    float4 at : SV_Position;
    centroid float3 world : TEXCOORD0;
    centroid float3 normal : TEXCOORD1;
    centroid float3 local : TEXCOORD2;
    centroid float3 facing : TEXCOORD3; // the normal before the piece moves
    centroid float2 cloth : TEXCOORD4;
    nointerpolation float4 color : LOOK0;
    nointerpolation float4 glow : LOOK1;
    nointerpolation float4 spill : LOOK2;
    nointerpolation float4 about : LOOK3;
};

float3 placed(float3 at, Look k) {
    return at.x * k.x + at.y * k.y + at.z * k.z + k.at;
}

Pixel seen(float3 at, float3 normal, float2 cloth, Look k) {
    Pixel o;
    o.world = placed(at, k);
    o.at = mul(float4(o.world + normalize(eye - o.world) * k.about.w, 1), screen);
    o.normal = normal.x * cross(k.y, k.z) + normal.y * cross(k.z, k.x) + normal.z * cross(k.x, k.y);
    o.local = at * k.about.y;
    o.facing = normal;
    o.cloth = cloth;
    o.color = k.color;
    o.glow = k.glow;
    o.spill = k.spill;
    o.about = k.about;
    return o;
}

Pixel part(float4 at : POSITION, float4 normal : NORMAL, Look k) {
    return seen(at.xyz, normal.xyz, 0, k);
}

/// Something that bends: its points are already where they should be.
Pixel soft(float3 at : POSITION, float3 normal : NORMAL, float2 cloth : CLOTH, Look k) {
    return seen(at, normal, cloth, k);
}

// These take what they do not use: the card finds each value by its position among the others.
float4 caster(float4 at : POSITION, float4 normal : NORMAL, Look k) : SV_Position {
    return mul(float4(placed(at.xyz, k), 1), lamp);
}

float4 soft_caster(float3 at : POSITION, float3 normal : NORMAL, float2 cloth : CLOTH, Look k) : SV_Position {
    return mul(float4(placed(at, k), 1), lamp);
}

/// A square of the room, in direction `d`.
float square(float3 d, float index) {
    d /= abs(d.x) + abs(d.y) + abs(d.z);
    float2 at = d.y < 0 ? (1 - abs(d.zx)) * (d.xz < 0 ? -1 : 1) : d.xz;
    at = clamp(at * 24 + 24, 0.5, 47.5);
    return room_light.SampleLevel(smooth, float2(at.x / 48, (index + at.y / 48) / 9), 0);
}

/// What a surface of this roughness mirrors in direction `d`.
float mirrored(float3 d, float rough) {
    float level = saturate((rough - 0.2) / 0.8) * 7, low = min(floor(level), 6);
    return lerp(square(d, low), square(d, low + 1), level - low);
}

/// How much of the main light reaches a point.
float key_reaches(float3 at) {
    float4 p = mul(float4(at, 1), lamp);
    float2 uv = p.xy * float2(0.5, -0.5) + 0.5;
    float lit = 0;
    for (int x = -2; x <= 2; x++)
        for (int y = -2; y <= 2; y++)
            lit += shadow.SampleCmpLevelZero(compare, uv + float2(x, y) * 1.5 / 2048, p.z - 0.0004);
    return lit / 25;
}

/// Light to screen color, true to the color of the plastic and of the LEDs (the Khronos neutral curve, as in three.js).
float3 film(float3 c) {
    c *= 0.9;
    float low = min(c.r, min(c.g, c.b));
    c -= low < 0.08 ? low - 6.25 * low * low : 0.04;
    float peak = max(c.r, max(c.g, c.b));
    if (peak >= 0.76) {
        float top = 1 - 0.24 * 0.24 / (peak + 0.24 - 0.76);
        c = lerp(c * top / peak, top, 1 - 1 / (0.15 * (peak - top) + 1));
    }
    return encoded(c);
}

/// The light that would come out of `film` with this color, when it is not too bright.
float3 unfilmed(float3 c) {
    c = c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4);
    float low = min(c.r, min(c.g, c.b));
    return (c + (low < 0.04 ? sqrt(low / 6.25) - low : 0.04)) / 0.9;
}

/// The normal with the fine relief of the surface.
float3 worn(float3 n, Pixel i) {
    if (i.about.z == 0)
        return n;
    float3 f = abs(i.facing);
    float2 at = f.y > 0.6 ? i.local.xz : f.x > f.z ? i.local.zy : i.local.xy;
    float height = i.about.x == CLOTH ? bumps.Sample(tiled, i.cloth * 2.4).g : bumps.Sample(tiled, at * 0.62).r;
    float2 slope = float2(ddx(height), ddy(height)) * i.about.z;
    float3 sx = ddx(i.world), sy = ddy(i.world), rx = cross(sy, n), ry = cross(n, sx);
    float area = dot(sx, rx);
    return normalize(abs(area) * n - sign(area) * (slope.x * rx + slope.y * ry));
}

/// The soft edge of fabric seen from the side.
float3 sheen(float3 n, float3 v, float3 l, float facing) {
    float lit = saturate(dot(n, l)), nh = saturate(dot(n, normalize(l + v)));
    float spread = (2 + 1 / 0.36) * pow(max(1 - nh * nh, 0.0078), 0.5 / 0.36) / (2 * PI);
    return lit * spread * saturate(0.25 / (lit + facing - lit * facing));
}

struct Light {
    float3 matte;
    float3 shine;
    float shade;
    float3 glow;
    float3 n;
    float3 v;
    float rough;
    float facing;
    float3 color;   // of what is matte
    float3 base;    // of what shines
    float2 share;   // of light mirrored from all around
};

/// One more lamp.
void add(inout Light o, float3 way, float3 light) {
    float edge = 0.04 + 0.96 * pow(1 - saturate(dot(o.v, normalize(way + o.v))), 5);
    o.matte += saturate(dot(o.n, way)) * light * o.color / PI * (1 - edge);
    // Rough metal throws light from one of its bumps to another.
    o.shine += lamp_light(o.n, o.v, way, o.facing, 0, o.base, o.rough) * light * (1 + o.base * (1 / (o.share.x + o.share.y) - 1));
}

/// Light mirrored by a surface of this color: at once, and after going from bump to bump.
void mirror(float3 base, float2 share, out float3 once, out float3 more) {
    once = base * share.x + share.y;
    float lost = 1 - share.x - share.y;
    float3 mean = base + (1 - base) * 0.047619;
    more = once * mean / (1 - lost * mean) * lost;
}

/// Everything that lights a point.
Light lit(Pixel i, bool front) {
    Light o;
    float kind = i.about.x, metal = i.glow.a;
    float3 color = i.color.rgb;
    float3 bend = max(abs(ddx(i.normal)), abs(ddy(i.normal))) / length(i.normal); // sharp folds get duller, or they would sparkle
    o.n = worn(normalize(i.normal) * (front ? 1 : -1), i);
    o.v = normalize(eye - i.world);
    o.facing = max(dot(o.n, o.v), 1e-3);
    o.rough = min(max(i.color.a, 0.0525) + max(bend.x, max(bend.y, bend.z)), 1);
    o.base = lerp(0.04, color, metal);
    o.color = color * (1 - metal);
    o.share = shares.SampleLevel(smooth, float2(o.rough, o.facing), 0);

    float3 on = mul(float4(i.world, 1), board).xyz, light = i.spill.rgb;
    o.shade = i.spill.a;
    if (kind == CASE) { // dark and lit where the keys are
        float inside = step(abs(on.x), 15.31) * step(abs(on.z), 4.87) * step(abs(on.y + 0.5), 0.63);
        light = inside * 0.8 * exp(-(on.y + 0.6) * 1.1);
        o.shade = lerp(1, 0.35, inside);
    } else if (kind == CAP) {
        float side = 1 - smoothstep(0.55, 0.9, abs(i.facing.y));
        light = cap_light * exp(-max(on.y, 0) * reach) * side;
        o.shade = lerp(1, smoothstep(-0.35, 0.85, on.y) * 0.8 + 0.2, side);
    }
    else if (kind == CLOTH) // this one has the color of its edge there
        light = 0;
    o.glow = i.glow.rgb + leds.Sample(smooth, float2(on.x / 32 + 0.5, on.z / 11 + 0.5)).rgb * power * light;

    float open = kind == BURIED ? 1 : key_reaches(i.world + normalize(i.normal) * (front ? 0.03 : -0.03));
    float3 way = spot_at - i.world;
    float far = length(way);
    way /= max(far, 1e-3);
    float fade = saturate(1 - pow(far / 6, 4));
    float3 spot = spot_light * fade * fade / max(pow(far, 1.4), 0.01) * smoothstep(0.4536, 1, dot(-way, spot_way));
    // What is matte and what shines are kept apart: light goes through clear plastic instead of the first one.
    o.matte = o.shine = 0;
    add(o, key_at, key_light * open);
    add(o, rim_at, rim_light);
    add(o, fill_at, fill_light);
    add(o, way, spot);
    float3 once, more, metal_once, metal_more;
    mirror(0.04, o.share, once, more);
    mirror(color, o.share, metal_once, metal_more);
    float3 to = normalize(lerp(reflect(-o.v, o.n), o.n, pow(o.rough, 4)));
    float all = room * square(o.n, 8);
    o.matte += all * o.color * (1 - once - more);
    o.shine += room * mirrored(to, o.rough) * lerp(once, metal_once, metal) + all * lerp(more, metal_more, metal);
    if (kind == CLOTH) {
        float3 edge = i.spill.rgb;
        float taken = exp(-2.3408 * o.facing - 0.6165);
        float left = 1 - max(edge.r, max(edge.g, edge.b)) * taken;
        o.matte *= left;
        o.shine = o.shine * left + edge * (sheen(o.n, o.v, key_at, o.facing) * key_light * open
            + sheen(o.n, o.v, rim_at, o.facing) * rim_light + sheen(o.n, o.v, fill_at, o.facing) * fill_light + all * taken);
    }
    return o;
}

float4 paint(Pixel i, bool front : SV_IsFrontFace) : SV_Target {
    Light o = lit(i, front);
    float alpha = i.about.x == CORD ? i.cloth.x : 1;
    return float4(film((o.matte + o.shine) * o.shade + o.glow) + grain(i.at.xy + corner), 1) * alpha;
}

/// Clear plastic: half of it is what is behind, tinted and a little blurred.
float4 paint_clear(Pixel i, bool front : SV_IsFrontFace) : SV_Target {
    Light o = lit(i, front);
    static const float THICK = 0.16;
    float3 way = refract(-o.v, o.n, 1 / 1.46) * THICK;
    float4 to = mul(float4(i.world + way, 1), screen);
    float2 at = to.xy / to.w * float2(0.5, -0.5) + 0.5;
    float3 through = 0;
    for (int k = 0; k < 16; k++) {
        float turn = k * 2.3999632, far = sqrt((k + 0.5) / 16) * 9;
        through += unfilmed(behind.SampleLevel(smooth, at + float2(cos(turn), sin(turn)) * far / size, 0).rgb) / 16;
    }
    static const float3 TINT = float3(1, 0.332, 0.238); // #ff9c86, half a centimeter in
    through *= i.color.rgb * pow(TINT, THICK / 0.5) * (1 - 0.04 * o.share.x - o.share.y);
    return float4(film(lerp(o.matte, through, 0.5) + o.shine + o.glow) + grain(i.at.xy + corner), 1);
}

/// 0 at the lower border of the picture, where the desk would end in a straight line.
float inner(float2 at) {
    return smoothstep(0, 0.08, 1 - at.y / size.y);
}

Pixel ground(uint corner : SV_VertexID) {
    Pixel o = (Pixel)0;
    o.world = float3(corner & 1 ? 70 : -70, 0, corner & 2 ? 55 : -55);
    o.at = mul(float4(o.world, 1), screen);
    return o;
}

/// The light on the desk, the dark under the keyboard and its shadow.
float4 paint_ground(Pixel i) : SV_Target {
    float2 at = i.at.xy + corner, p = i.world.xz;
    float pool = 0.15 * saturate(1 - length(p / float2(50, 37))) * inner(at);
    float s, c;
    sincos(contact_turn, s, c);
    p = float2(p.x * c - p.y * s, p.x * s + p.y * c) / contact_size;
    float open = 1 - 0.95 * contact * saturate(1 - length(p / float2(19.5, 8.5)));
    open *= 1 - 0.42 * (1 - key_reaches(i.world));
    return float4(max(float3(0.588, 0.608, 0.667) * pool * open + grain(at), 0), 1 - (1 - pool) * open);
}

float4 whole(uint corner : SV_VertexID) : SV_Position {
    return float4(corner & 1 ? 3 : -1, corner & 2 ? 3 : -1, 0, 1);
}

/// Hides the keyboard behind an open key, with a soft light in the middle so that black plastic stands out.
float4 paint_veil(float4 p : SV_Position) : SV_Target {
    float2 at = p.xy + corner;
    float far = length((at / size - float2(0.5, 0.46)) / 0.586);
    float3 c = far < 0.55 ? lerp(float3(0.227, 0.231, 0.259), float3(0.129, 0.133, 0.153), far / 0.55)
                          : lerp(float3(0.129, 0.133, 0.153), float3(0.067, 0.067, 0.078), saturate((far - 0.55) / 0.45));
    float a = 0.93 * veil;
    return float4(max(c * inner(at) + grain(at), 0) * a, a);
}

