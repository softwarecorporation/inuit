#include <metal_stdlib>
using namespace metal;

// A drawing record, as the vertex descriptor lays it out: 64 bytes.
struct RecordIn {
    uint op [[attribute(0)]];
    uint color [[attribute(1)]];
    float4 rect [[attribute(2)]];
    float4 clip [[attribute(3)]];
    float4 detail [[attribute(4)]];
    uint extra [[attribute(5)]];
    float border [[attribute(6)]];
};

// A validated 64-byte slot in the table following the draws.
struct Effect {
    uint tag;
    uint kind;
    float2 start;
    float2 end;
    uint2 colours;
    uint4 reserved[2];
};

// The same 64-byte table, as read by the fragment function.
struct Clip {
    uint tag;
    uint shape;
    float2 origin;
    float2 size;
    float2 top;
    float2 bottom;
    uint reserved[4];
    uint parent;
    uint padding;
};

struct Map {
    float2 rowX;
    float2 rowY;
    float2 offset;
};

struct Mapping {
    Map toLocal;
    Map toScreen;
    uint transformed;
    uint padding;
};

float2 mapped(constant Map& m, float2 p) {
    // Keep the scene's binary32 evaluation order at texel and clip boundaries.
    #pragma clang fp contract(off) reassociate(off)
    return (float2(m.rowX.x, m.rowY.x) * p.x + float2(m.rowX.y, m.rowY.y) * p.y) + m.offset;
}

// What the vertex function passes on for each pixel of a quad.
struct VertexOut {
    float4 position [[position]];
    float4 rect [[user(locn0), flat]];
    float4 clip [[user(locn1), flat]];
    float4 detail [[user(locn2), flat]];
    uint op [[user(locn3)]];
    uint color [[user(locn4)]];
    uint extra [[user(locn5)]];
    float border [[user(locn6), flat]];
    float4 segment [[user(locn7), flat]];
    uint2 colours [[user(locn8), flat]];
    uint kind [[user(locn9), flat]];
    uint clipIndex [[user(locn10), flat]];
};

vertex VertexOut inuit_vertex(
    uint corner [[vertex_id]],
    const RecordIn record [[stage_in]],
    constant float2& viewport [[buffer(1)]],
    const device Effect* effects [[buffer(2)]],
    constant Mapping& mapping [[buffer(3)]]
) {
    float2 edge = float2(corner & 1u, (corner >> 1u) & 1u);
    float2 point;
    uint op = record.op & 255u;
    if (op == 7u) {
        point = record.color == 2u || mapping.transformed != 0u ? edge * viewport
            : mix(floor(record.rect.xy), ceil(record.rect.xy + record.rect.zw), edge);
    } else if (mapping.transformed != 0u) {
        // Half the Frobenius norm bounds the local fringe for every normal,
        // including at corners under unequal scales. Pad textures too: the
        // fragment, not the rasterizer's top-left rule, owns their edges.
        float fringe = 0.5 * length(float4(mapping.toLocal.rowX, mapping.toLocal.rowY));
        point = mapped(mapping.toScreen, record.rect.xy - fringe + edge * (record.rect.zw + 2.0 * fringe));
    } else if (op == 2u || op == 3u) {
        // Round before testing for an empty span, as in software. A reversed
        // quad would otherwise rasterize backwards instead of drawing nothing.
        float2 start = floor(record.rect.xy);
        float2 end = ceil(record.rect.xy + record.rect.zw);
        point = mix(start, max(start, end), edge);
    } else if (op == 1u || op == 4u || op == 9u) {
        // A rectangle is drawn half a pixel larger on every side, so that its
        // antialiased edge or a mesh's half-open boundary is not cut off.
        point = record.rect.xy - 0.5 + edge * (record.rect.zw + 1.0);
    } else {
        point = record.rect.xy + edge * record.rect.zw;
    }
    VertexOut out;
    out.position = float4(point.x / viewport.x * 2.0 - 1.0, 1.0 - point.y / viewport.y * 2.0, 0.0, 1.0);
    out.rect = record.rect;
    out.clip = record.clip;
    out.detail = record.detail;
    out.op = op;
    out.clipIndex = record.op >> 8u;
    out.color = record.color;
    out.extra = record.extra;
    out.border = record.border;
    out.segment = float4(0.0);
    out.colours = uint2(0u);
    out.kind = 0u;
    if (op == 4u) {
        const device Effect& effect = effects[record.color];
        out.kind = effect.kind;
        out.segment = float4(effect.start, effect.end);
        out.colours = effect.colours;
    }
    return out;
}

bool insideClips(float2 pixel, uint index, const device Clip* clips) {
    while (index != 0u) {
        const device Clip& clip = clips[index - 1u];
        float2 end = clip.origin + clip.size;
        if (any(pixel < clip.origin) || any(pixel >= end)) return false;
        float2 half_size = clip.size * 0.5;
        float2 middle = clip.origin + half_size;
        float2 pair = pixel.y < middle.y ? clip.top : clip.bottom.yx;
        float r = clamp(pixel.x < middle.x ? pair.x : pair.y, 0.0, min(half_size.x, half_size.y));
        float2 centre = clamp(pixel, clip.origin + r, end - r);
        float2 delta = pixel - centre;
        if (dot(delta, delta) > r * r) return false;
        index = clip.parent;
    }
    return true;
}

struct Triangle {
    uint tag;
    uint color;
    packed_float3 a;
    packed_float3 b;
    packed_float3 c;
    uint objectID;
    uint reserved[4];
};

float3 faceCross(float3 a, float3 b) {
    #pragma clang fp contract(off) reassociate(off)
    return a.yzx * b.zxy - a.zxy * b.yzx;
}

float faceDot(float3 a, float3 b) {
    #pragma clang fp contract(off) reassociate(off)
    return (a.x * b.x + a.y * b.y) + a.z * b.z;
}

// Zero is a miss: every face has opaque RRGGBBAA colour.
uint meshColor(float2 p, float4 rect, float radius, float4 camera, const device Triangle* faces) {
    #pragma clang fp contract(off) reassociate(off)
    float2 end = rect.xy + rect.zw;
    if (any(p < rect.xy) || any(p >= end)) return 0u;
    float size = min(rect.z, rect.w);
    float r = min(radius, size * 0.5);
    float2 delta = p - clamp(p, rect.xy + r, end - r);
    if (delta.x * delta.x + delta.y * delta.y > r * r) return 0u;
    float2 centre = rect.xy + rect.zw * 0.5;
    float3 d = float3(2.0 * (p - centre), camera.x * size);
    uint winner = 0u;
    float bestT = 0.0, bestDet = 0.0;
    for (uint i = 0u; i < uint(camera.w); ++i) {
        const device Triangle& face = faces[i];
        float3 a = float3(face.a);
        float3 b = float3(face.b);
        float3 c = float3(face.c);
        float low = min(min(a.z, b.z), c.z);
        float high = max(max(a.z, b.z), c.z);
        if (high < camera.y || low > camera.z) continue;
        float3 e = b - a;
        float3 f = c - a;
        float3 h = faceCross(d, f);
        float det = faceDot(e, h);
        if (det == 0.0) continue;
        float3 q = faceCross(-a, e);
        float side = det < 0.0 ? -1.0 : 1.0;
        det = abs(det);
        float u = faceDot(-a, h) * side;
        float v = faceDot(d, q) * side;
        if (u < 0.0 || v < 0.0 || u + v > det) continue;
        float t = faceDot(f, q) * side;
        float z = t * d.z;
        if ((low < camera.y && z < camera.y * det) || (high > camera.z && z > camera.z * det)) continue;
        if (winner == 0u || t * bestDet < bestT * det) {
            winner = face.color;
            bestT = t;
            bestDet = det;
        }
    }
    return winner;
}

// Local signed distance and its rate of change per device pixel.
float2 rounded(float2 point, float4 rect, float4 radii, constant Mapping& mapping) {
    float2 half_size = rect.zw * 0.5;
    float2 middle = rect.xy + half_size;
    float radius = point.x < middle.x ? (point.y < middle.y ? radii.x : radii.w)
                                      : (point.y < middle.y ? radii.y : radii.z);
    radius = clamp(radius, 0.0, min(half_size.x, half_size.y));
    float2 q = abs(point - middle) - (half_size - radius);
    float2 positive = max(q, 0.0);
    float outside = precise::sqrt(dot(positive, positive));
    float d = outside + min(max(q.x, q.y), 0.0) - radius;
    if (mapping.transformed == 0u) return float2(d, 1.0);
    float2 n = outside > 0.0 ? max(q, 0.0) / outside
                            : (q.x >= q.y ? float2(1, 0) : float2(0, 1));
    n *= select(float2(1.0), float2(-1.0), point < middle);
    return float2(d, length(n.x * mapping.toLocal.rowX + n.y * mapping.toLocal.rowY));
}

float coverage_of(float distance) {
    return clamp(0.5 - distance, 0.0, 1.0);
}

float4 channels(uint color) {
    return float4((color >> 24) & 0xffu, (color >> 16) & 0xffu, (color >> 8) & 0xffu, color & 0xffu);
}

float4 rgba(uint color) {
    return channels(color) / 255.0;
}

// Software and Vulkan round coverage to a byte before truncating the alpha product.
float4 covered(float4 colour, uint coverage) {
    uint alpha = uint(colour.a * 255.0 + 0.5) * coverage / 255u;
    return float4(colour.rgb, float(alpha) / 255.0);
}

uint coverage_byte(float strength) {
    return uint(strength * 255.0 + 0.5);
}

float4 gradient(float2 point, float4 segment, uint2 colours, uint kind) {
    float t;
    if (kind == 3u) {
        float2 delta = point - segment.xy;
        t = segment.z > 0.0 ? clamp(precise::sqrt(dot(delta, delta)) / segment.z, 0.0, 1.0) : 0.0;
    } else {
        float2 axis = segment.zw - segment.xy;
        float squared = dot(axis, axis);
        t = squared > 0.0 ? clamp(dot(point - segment.xy, axis) / squared, 0.0, 1.0) : 0.0;
    }
    return round(mix(channels(colours.x), channels(colours.y), t)) / 255.0;
}

vertex float4 inuit_fullscreen(uint corner [[vertex_id]]) {
    float2 edge = float2(corner & 1u, (corner >> 1u) & 1u);
    return float4(edge * 2.0 - 1.0, 0.0, 1.0);
}

struct BoxParams {
    uint radius;
    uint axis;
    uint2 lo;
    uint2 hi;
};

fragment float4 inuit_box(float4 position [[position]],
                          constant BoxParams& params [[buffer(0)]],
                          texture2d<float, access::read> source [[texture(0)]]) {
    uint radius = params.radius;
    uint axis = params.axis;
    uint2 pixel = uint2(position.xy);
    if (any(pixel < params.lo) || any(pixel >= params.hi)) return float4(0.0);
    uint first = max(pixel[axis], params.lo[axis] + radius) - radius;
    uint end = min(pixel[axis] + radius + 1u, params.hi[axis]);
    uint4 sum = uint4(0u);
    for (uint i = first; i < end; ++i) {
        pixel[axis] = i;
        sum += uint4(round(source.read(pixel) * 255.0));
    }
    // Keep the full divisor at the edges: missing pixels are transparent.
    // The odd width makes adding radius before integer division round to nearest.
    return float4((sum + radius) / (2u * radius + 1u)) / 255.0;
}

template<bool plain>
inline float2 clippedPixel(VertexOut in, const device Clip* clips, constant Mapping& mapping) {
    float2 pixel = mapping.transformed != 0u ? mapped(mapping.toLocal, in.position.xy) : in.position.xy;
    if (pixel.x < in.clip.x || pixel.y < in.clip.y ||
        pixel.x >= in.clip.x + in.clip.z || pixel.y >= in.clip.y + in.clip.w ||
        (!plain && !insideClips(pixel, in.clipIndex, clips))) {
        discard_fragment();
    }
    return pixel;
}

template<bool plain>
inline float4 paint(VertexOut in, const device Clip* clips, constant Mapping& mapping,
                    texture2d<float> masks, texture2d<float> pictures) {
    float2 pixel = clippedPixel<plain>(in, clips, mapping);
    if (!plain && in.op == 7u) {
        // Round premultiplied bytes before blending so the parent uses the
        // same rounded alpha as software and Vulkan, even at half opacity.
        #pragma clang fp contract(off) reassociate(off)
        float4 layer = round(pictures.read(uint2(in.position.xy)) * 255.0);
        return floor(layer * in.border + 0.5) / 255.0;
    }
    if (!plain && in.op == 9u) {
        const device Triangle* faces = reinterpret_cast<const device Triangle*>(clips);
        uint color = meshColor(pixel, in.rect, in.border, in.detail, faces + in.color);
        if (color == 0u) discard_fragment();
        return rgba(color);
    }
    if (!plain && in.kind == 2u) {
        float blur = in.segment.z;
        float4 rect = float4(in.rect.xy + blur, in.rect.zw - 2.0 * blur);
        float2 edge = rounded(pixel, rect, in.detail, mapping);
        float strength = coverage_of(edge.x / edge.y);
        if (blur > 0.0) {
            float t = clamp(0.5 - edge.x / (2.0 * blur), 0.0, 1.0);
            strength = t * t * (3.0 - 2.0 * t);
        }
        return covered(rgba(in.colours.x), coverage_byte(strength));
    }
    if (in.op == 1u || in.op == 4u) {
        float4 fill_colour = !plain && in.op == 4u ? gradient(pixel - in.rect.xy, in.segment, in.colours, in.kind) : rgba(in.color);
        float2 edge = rounded(pixel, in.rect, in.detail, mapping);
        uint fill = coverage_byte(coverage_of(edge.x / edge.y));
        if (in.border <= 0.0) return covered(fill_colour, fill);
        float4 edge_colour = rgba(in.extra);
        uint inset = coverage_byte(coverage_of((edge.x + in.border) / edge.y));
        float inner = covered(fill_colour, inset).a;
        float ring = covered(edge_colour, fill - inset).a;
        float alpha = ring + inner * (1.0 - ring);
        float3 rgb = edge_colour.rgb * ring + fill_colour.rgb * inner * (1.0 - ring);
        return alpha > 0.0 ? float4(rgb / alpha, alpha) : float4(0.0);
    }
    bool copy = mapping.transformed == 0u;
    if (!copy && (any(pixel < in.rect.xy) || any(pixel >= in.rect.xy + in.rect.zw))) discard_fragment();
    // Match paint_blit's conversion order and skip samples outside the page.
    float2 texel = copy ? trunc(in.detail.xy) + floor(pixel) - trunc(in.rect.xy)
                        : trunc(in.detail.xy + floor(pixel - in.rect.xy));
    if (any(texel < 0.0) || any(texel >= float2(masks.get_width(), masks.get_height()))) discard_fragment();
    return covered(rgba(in.color), coverage_byte(masks.read(uint2(texel)).r));
}

fragment float4 inuit_picture(VertexOut in [[stage_in]],
                              const device Clip* clips [[buffer(2)]],
                              constant Mapping& mapping [[buffer(3)]],
                              texture2d<float> pictures [[texture(1)]]) {
    // The unblended replacement pipeline also clears damage with a zero fill.
    if (in.op == 1u) return float4(0.0);
    float2 pixel = clippedPixel<false>(in, clips, mapping);
    // Unmapped pictures can cover a pixel whose centre misses the rectangle.
    if (mapping.transformed != 0u && (any(pixel < in.rect.xy) || any(pixel >= in.rect.xy + in.rect.zw))) discard_fragment();
    if (any(in.rect.zw <= 0.0) || any(in.detail.zw <= 0.0)) discard_fragment();
    float2 within = (pixel - in.rect.xy) / in.rect.zw * in.detail.zw;
    float2 texel = trunc(in.detail.xy + within);
    if (any(texel < 0.0) || any(texel >= float2(pictures.get_width(), pictures.get_height()))) discard_fragment();
    float4 colour = pictures.read(uint2(texel));
    float2 edge = rounded(pixel, in.rect, float4(in.border), mapping);
    return covered(colour, coverage_byte(coverage_of(edge.x / edge.y)));
}

fragment float4 inuit_fragment(VertexOut in [[stage_in]],
                               const device Clip* clips [[buffer(2)]],
                               constant Mapping& mapping [[buffer(3)]],
                               texture2d<float> masks [[texture(0)]],
                               texture2d<float> pictures [[texture(1)]]) {
    return paint<false>(in, clips, mapping, masks, pictures);
}

constant Mapping identity = {};

fragment float4 inuit_plain(VertexOut in [[stage_in]],
                           texture2d<float> masks [[texture(0)]],
                           texture2d<float> pictures [[texture(1)]]) {
    return paint<true>(in, nullptr, identity, masks, pictures);
}
