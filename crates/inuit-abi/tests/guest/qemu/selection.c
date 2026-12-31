// boot.asm passes the font followed by pairs of NUL-terminated JSON documents.
#include "../../../include/inuit_controls.h"

typedef struct { uint32_t code, node, needed, records, warnings; } RenderReport;
extern uint32_t inuit_render(const RenderRequest *, RenderReport *);

__attribute__((section(".entry")))
int boot(const uint8_t *font, const uint8_t *cases, const uint8_t *end) {
#ifdef CONTROL_FRAMES
    enum { height = 120 }; // Include the panel below the tab row.
#else
    enum { height = 32 };
#endif
    uint8_t scratch[1 << 20], pixels[96 * height * 4];
    RenderRequest req = {
        .width = 96, .height = height, .scale = 1, .font = font, .font_len = cases - font,
        .scratch = scratch, .scratch_len = sizeof scratch, .pixels = pixels, .stride = 96 * 4,
    };
    while (cases < end) {
        req.view_ir = cases;
        while (cases < end && *cases) ++cases;
        if (cases == end) return 1;
        req.view_ir_len = cases - req.view_ir;
        req.context = ++cases;
        while (cases < end && *cases) ++cases;
        if (cases == end) return 2;
        req.context_len = cases++ - req.context;
        RenderReport report;
        if (inuit_render(&req, &report)) return 3;
#ifdef REPORT_WARNINGS
        for (unsigned i = 0; i < sizeof report.warnings; ++i)
            __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)(report.warnings >> (8 * i))));
#else
        if (report.warnings) return 4;
#endif
        for (unsigned i = 0; i < sizeof pixels; ++i)
            __asm__ volatile("outb %0, $0xe9" : : "a"(pixels[i]));
    }
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'O'));
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'K'));
    return 0;
}
