#include "../../../include/inuit_controls.h"

typedef struct { uint32_t code, node, needed, records, warnings; } RenderReport;
typedef struct {
    uint8_t *data;
    uint32_t len;
    uint64_t font_revision, repainted;
    uint32_t reused, needed, rasterized, measured;
} RenderCache;

// Lend only the renderer 64 KiB above the guard in boot.asm. Keep the
// caller's buffers and return address on the original stack.
extern uint32_t guarded(const RenderRequest *, RenderReport *, RenderCache *);
__asm__(".text\nguarded:\n"
        "push %r12\nmov %rsp, %r12\nmov $(256 << 20) + 65536, %esp\n"
        "call inuit_render_cached\nmov %r12, %rsp\npop %r12\nret\n");

__attribute__((section(".entry")))
int boot(const uint8_t *font, const uint8_t *input, const uint8_t *end) {
    uint8_t scratch[1 << 20], storage[1 << 20] = {0}, pixels[300 * 100 * 4];
    if (end - input < 4) return 2;
    unsigned width = input[0] | input[1] << 8, height = input[2] | input[3] << 8;
    if (width > 300 || height > 100) return 2;
    const uint8_t *ir = input + 4, *separator = ir;
    while (separator < end && *separator) ++separator;
    if (separator == end) return 2;
    RenderRequest req = {
        .view_ir = ir, .view_ir_len = separator - ir, .width = width, .height = height, .scale = 1,
        .context = separator + 1, .context_len = end - separator - 1,
        .font = font, .font_len = input - font, .scratch = scratch, .scratch_len = sizeof scratch,
        .pixels = pixels, .stride = width * 4,
    };
    RenderCache cache = {.data = storage, .len = sizeof storage, .font_revision = 1};
    RenderReport report;
    if (guarded(&req, &report, &cache) || report.warnings || !report.records || !cache.measured) return 1;
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)(cache.rasterized != 0)));
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'O'));
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'K'));
    return 0;
}
