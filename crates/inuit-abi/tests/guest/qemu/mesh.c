// boot.asm passes a font, one NUL-terminated View IR document and byte pairs (x, y).
#include "../../../include/inuit_controls.h"

typedef struct { uint32_t code, node, needed, records, warnings; } RenderReport;
typedef struct {
    uint32_t size, version, code, node, needed, width, height;
    float scale;
    uint32_t records, record_offset, record_size, masks, pictures, page_offset, page_size, used, warnings;
} SceneExport;
typedef struct {
    const uint8_t *records;
    uint32_t records_len;
    const void *pages;
    uint32_t masks, pictures;
    const uint8_t *base;
    uint32_t base_len;
    uint8_t *pixels;
    uint32_t stride, width, height;
} PaintRequest;
extern uint32_t inuit_render(const RenderRequest *, RenderReport *);
extern uint32_t inuit_export_scene(const RenderRequest *, SceneExport *);
extern uint32_t inuit_paint(const PaintRequest *, uint32_t *);

#define CHECK(test) do { if (!(test)) return __LINE__; } while (0)

static void send(const uint8_t *bytes, uint32_t len) {
    for (uint32_t i = 0; i < len; ++i)
        __asm__ volatile("outb %0, $0xe9" : : "a"(bytes[i]));
}

__attribute__((section(".entry")))
int boot(const uint8_t *font, const uint8_t *ir, const uint8_t *end) {
    const uint8_t *tap = ir;
    while (tap < end && *tap) ++tap;
    CHECK(tap < end && (end - tap - 1) % 2 == 0);
    uint8_t scratch[1 << 20], pixels[160 * 140 * 4];
    RenderRequest req = {
        .view_ir = ir, .view_ir_len = tap - ir, .width = 160, .height = 140, .scale = 1,
        .font = font, .font_len = ir - font, .scratch = scratch, .scratch_len = sizeof scratch,
        .pixels = pixels, .stride = 160 * 4,
    };
    RenderReport report;
    CHECK(!inuit_render(&req, &report) && !report.warnings);
    send(pixels, sizeof pixels);

    // Replay before action lookup reuses scratch. Poison the target so a no-op cannot pass.
    SceneExport scene;
    CHECK(!inuit_export_scene(&req, &scene) && !scene.warnings);
    CHECK(scene.size == sizeof scene && scene.scale == req.scale);
    CHECK(scene.width == 160 && scene.height == 140 && !scene.masks && !scene.pictures);
    CHECK(scene.record_size == 64 && scene.records == report.records && scene.used <= sizeof scratch);
    CHECK(scene.record_offset <= scene.used && scene.records <= (scene.used - scene.record_offset) / scene.record_size);
    PaintRequest paint = {
        .records = scratch + scene.record_offset, .records_len = scene.records * scene.record_size,
        .pixels = pixels, .stride = req.stride, .width = scene.width, .height = scene.height,
    };
    for (unsigned i = 0; i < sizeof pixels; ++i) pixels[i] = 0xa5;
    uint32_t count;
    CHECK(!inuit_paint(&paint, &count) && count == scene.records);
    send(pixels, sizeof pixels);
    send((const uint8_t *)&scene.version, sizeof scene.version);

    for (++tap; tap < end; tap += 2) {
        float point[] = {tap[0] + 0.5f, tap[1] + 0.5f};
        ActionReport hit;
        CHECK(!inuit_action_at(&req, &hit, point));
        if (hit.handled) {
            CHECK(hit.handled == 1 && hit.action_len && hit.used <= sizeof scratch);
            CHECK(hit.action_offset <= hit.used && hit.action_len <= hit.used - hit.action_offset);
            send(scratch + hit.action_offset, hit.action_len);
        }
        send((const uint8_t *)"", 1);
    }
    send((const uint8_t *)"OK", 2);
    return 0;
}
