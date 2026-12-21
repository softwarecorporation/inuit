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

// What the vertex function passes on for each pixel of a quad.
struct VertexOut {
    float4 position [[position]];
    float4 rect [[user(locn0)]];
    float4 clip [[user(locn1)]];
    float4 detail [[user(locn2)]];
    uint op [[user(locn3)]];
    uint color [[user(locn4)]];
    uint extra [[user(locn5)]];
    float border [[user(locn6)]];
};

vertex VertexOut inuit_vertex(
    uint corner [[vertex_id]],
    const RecordIn record [[stage_in]],
    constant float2& viewport [[buffer(1)]]
) {
    float2 edge = float2(corner & 1u, (corner >> 1u) & 1u);
    float2 point;
    if (record.op == 1u) {
        // A rectangle is drawn half a pixel larger on every side, so that its
        // antialiased edge is not cut off.
        point = record.rect.xy - 0.5 + edge * (record.rect.zw + 1.0);
    } else {
        point = record.rect.xy + edge * record.rect.zw;
    }
    VertexOut out;
    out.position = float4(point.x / viewport.x * 2.0 - 1.0, 1.0 - point.y / viewport.y * 2.0, 0.0, 1.0);
    out.rect = record.rect;
    out.clip = record.clip;
    out.detail = record.detail;
    out.op = record.op;
    out.color = record.color;
    out.extra = record.extra;
    out.border = record.border;
    return out;
}

float rounded(float2 point, float4 rect, float4 radii) {
    float2 half_size = rect.zw * 0.5;
    float2 middle = rect.xy + half_size;
    float radius = point.x < middle.x ? (point.y < middle.y ? radii.x : radii.w)
                                      : (point.y < middle.y ? radii.y : radii.z);
    radius = clamp(radius, 0.0, min(half_size.x, half_size.y));
    float2 q = abs(point - middle) - (half_size - radius);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

float coverage_of(float distance) {
    return clamp(0.5 - distance, 0.0, 1.0);
}

float4 rgba(uint color) {
    return float4((color >> 24) & 0xffu, (color >> 16) & 0xffu, (color >> 8) & 0xffu, color & 0xffu) / 255.0;
}

fragment float4 inuit_fragment(
    VertexOut in [[stage_in]],
    texture2d<float> masks [[texture(0)]],
    texture2d<float> pictures [[texture(1)]],
    sampler nearest [[sampler(0)]]
) {
    float2 pixel = in.position.xy;
    if (pixel.x < in.clip.x || pixel.y < in.clip.y ||
        pixel.x >= in.clip.x + in.clip.z || pixel.y >= in.clip.y + in.clip.w) {
        discard_fragment();
    }
    if (in.op == 1u) {
        float4 fill_colour = rgba(in.color);
        float distance = rounded(pixel, in.rect, in.detail);
        float fill = coverage_of(distance);
        if (in.border <= 0.0) {
            return float4(fill_colour.rgb, fill_colour.a * fill);
        }
        float4 edge_colour = rgba(in.extra);
        float inner = fill_colour.a * (fill - coverage_of(distance + in.border));
        float ring = edge_colour.a * (fill - coverage_of(distance + in.border));
        float alpha = ring + inner * (1.0 - ring);
        float3 rgb = edge_colour.rgb * ring + fill_colour.rgb * inner * (1.0 - ring);
        return alpha > 0.0 ? float4(rgb / alpha, alpha) : float4(0.0);
    }
    if (in.op == 2u) {
        float2 size = float2(masks.get_width(), masks.get_height());
        float2 texel = in.detail.xy + floor(pixel) - in.rect.xy;
        float mask = masks.sample(nearest, (texel + 0.5) / size).r;
        float4 colour = rgba(in.color);
        return float4(colour.rgb, colour.a * mask);
    }
    float2 size = float2(pictures.get_width(), pictures.get_height());
    float2 within = (pixel - in.rect.xy) / in.rect.zw * in.detail.zw;
    float4 colour = pictures.sample(nearest, (in.detail.xy + floor(within) + 0.5) / size);
    return float4(colour.rgb, colour.a * coverage_of(rounded(pixel, in.rect, float4(in.border))));
}
