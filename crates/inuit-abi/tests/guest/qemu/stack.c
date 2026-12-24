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
int boot(const uint8_t *font, const uint8_t *ir, const uint8_t *end) {
    uint8_t scratch[1 << 20], storage[1 << 20] = {0}, pixels[128 * 32 * 4];
    static const uint8_t context[] = "{\"s\":\"אב ffi ffl גד\","
        "\"inuit\":{\"fields\":{\"#0\":{\"caret\":17,\"anchor\":0}}}}";
    RenderRequest req = {
        .view_ir = ir, .view_ir_len = end - ir, .width = 128, .height = 32, .scale = 1,
        .context = context, .context_len = sizeof context - 1,
        .font = font, .font_len = ir - font, .scratch = scratch, .scratch_len = sizeof scratch,
        .pixels = pixels, .stride = 128 * 4,
    };
    RenderCache cache = {.data = storage, .len = sizeof storage, .font_revision = 1};
    RenderReport report;
    if (guarded(&req, &report, &cache) || report.warnings || !cache.rasterized) return 1;
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'O'));
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'K'));
    return 0;
}
