// boot.asm passes the font followed by pairs of NUL-terminated JSON documents.
#include "../../../include/inuit_controls.h"

typedef struct { uint32_t code, node, needed, records, warnings; } RenderReport;
extern uint32_t inuit_render(const RenderRequest *, RenderReport *);

#ifdef CONTROL_FRAMES
#include "../../../include/inuit_keys.h"
#define CHECK(test) do { if (!(test)) return __LINE__; } while (0)

static void send(const void *data, uint32_t len) {
    const uint8_t *bytes = data;
    for (uint32_t i = 0; i < len; ++i)
        __asm__ volatile("outb %0, $0xe9" : : "a"(bytes[i]));
}

static int key(uint32_t usage, uint32_t modifiers) {
    KeyRequest k = {
        .size = sizeof k, .version = INUIT_KEY_VERSION, .phase = INUIT_KEY_DOWN,
        .usage_page = 7, .usage = usage, .kind = INUIT_KEY_NAMED, .logical = usage, .modifiers = modifiers,
    };
    KeyReport r;
    if (inuit_key(&k, &r) || r.code || r.size != sizeof r || r.version != INUIT_KEY_VERSION ||
        r.effect != INUIT_KEY_REPORT || r.handled || r.suppress_text != 1 || r.line_len > sizeof r.line) return 0;
    send(&r.line_len, sizeof r.line_len);
    send(r.line, r.line_len);
    return 1;
}

static int controls(RenderRequest req) {
    enum { NO_ROOM = 4, ENTER = 40, TAB = 43 };
    const uint32_t capacity = req.scratch_len;
    // Tab from the start (v1), Shift+Tab from the end (v2). The caller, not
    // inuit_key, routes Enter to the focused button's exported action.
    for (unsigned v2 = 0; v2 <= 1; ++v2) {
        CHECK(key(TAB, v2 ? INUIT_LEFT_SHIFT : 0));
        FocusReport focus;
        CHECK(!inuit_focus_next(&req, &focus, 0, v2 ? INUIT_FOCUS_BACKWARD : INUIT_FOCUS_FORWARD, 0));
        CHECK(!focus.code && focus.handled == (focus.id != 0));
        send(&focus.id, sizeof focus.id);
        CHECK(key(ENTER, 0));

        ControlExport out;
        uint32_t flags = focus.id | (v2 ? INUIT_ACCESSIBILITY : 0);
        if (v2) {
            // needed reports the first failed allocation, not peak temporary space.
            req.scratch_len = 1;
            req.scratch[req.scratch_len] = 0xa5;
            CHECK(inuit_controls(&req, &out, flags) == NO_ROOM && out.code == NO_ROOM);
            CHECK(!out.records && out.needed > req.scratch_len && req.scratch[req.scratch_len] == 0xa5);
            req.scratch_len = capacity;
        }
        CHECK(!inuit_controls(&req, &out, flags) && !out.code && !out.needed);
        CHECK(out.size == sizeof out && out.version == (v2 ? INUIT_CONTROL_VERSION_V2 : 1));
        CHECK(out.record_size == (v2 ? sizeof(ControlRecordV2) : sizeof(ControlRecord)));
        CHECK(out.used <= capacity);
        CHECK(out.record_offset <= out.used && out.records <= (out.used - out.record_offset) / out.record_size);
        CHECK(out.text_offset <= out.used && out.text_len <= out.used - out.text_offset);
        // Send the two public spans before any other query reuses scratch.
        send(&out.records, sizeof out.records);
        send(&out.text_len, sizeof out.text_len);
        send(req.scratch + out.record_offset, out.records * out.record_size);
        send(req.scratch + out.text_offset, out.text_len);
    }

    const float taps[][2] = {{24, 4}, {72, 16}, {48, 96}};
    for (unsigned i = 0; i < sizeof taps / sizeof *taps; ++i) {
        const float point[] = {taps[i][0] * req.scale, taps[i][1] * req.scale};
        ActionReport hit;
        CHECK(!inuit_action_at(&req, &hit, point) && !hit.code && !hit.needed && hit.handled <= 1);
        send(&hit.handled, sizeof hit.handled);
        if (!hit.handled) continue;
        CHECK(hit.used <= req.scratch_len);
        const uint32_t offsets[] = {hit.key_offset, hit.path_offset, hit.action_offset};
        const uint32_t lengths[] = {hit.key_len, hit.path_len, hit.action_len};
        for (unsigned j = 0; j < 3; ++j) {
            CHECK(offsets[j] <= hit.used && lengths[j] <= hit.used - offsets[j]);
            send(&lengths[j], sizeof lengths[j]);
            send(req.scratch + offsets[j], lengths[j]);
        }
    }
    return 0;
}
#endif

__attribute__((section(".entry")))
int boot(const uint8_t *font, const uint8_t *cases, const uint8_t *end) {
#ifdef CONTROL_FRAMES
    enum { height = 120, max_width = 97, max_scale = 2 }; // Include the panel below the tab row.
#else
    enum { height = 32, max_width = 96, max_scale = 1 };
#endif
    uint8_t scratch[1 << 20], pixels[max_width * height * max_scale * max_scale * 4];
    RenderRequest req = {
        .width = 96, .height = height, .scale = 1, .font = font, .font_len = cases - font,
        .scratch = scratch, .scratch_len = sizeof scratch, .pixels = pixels, .stride = 96 * 4,
    };
    while (cases < end) {
#ifdef CONTROL_FRAMES
        // Each --controls pair starts with its width in points and device scale.
        CHECK(end - cases >= 2);
        unsigned width = *cases++, scale = *cases++;
        CHECK(width >= 96 && width <= max_width && scale && scale <= max_scale);
        req.width = width;
        req.scale = scale;
        req.stride = width * scale * 4;
#endif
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
#ifdef CONTROL_FRAMES
        send(pixels, req.stride * height * scale);
        int status = controls(req);
        if (status) return status;
#else
        for (unsigned i = 0; i < sizeof pixels; ++i)
            __asm__ volatile("outb %0, $0xe9" : : "a"(pixels[i]));
#endif
    }
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'O'));
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'K'));
    return 0;
}
