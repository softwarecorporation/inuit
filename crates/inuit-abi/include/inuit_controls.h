#ifndef INUIT_CONTROLS_H
#define INUIT_CONTROLS_H

#include <stdint.h>

typedef struct RenderRequest {
    const uint8_t *view_ir;
    uint32_t view_ir_len;
    const uint8_t *context;
    uint32_t context_len;
    float width, height, scale;
    const uint8_t *font;
    uint32_t font_len, font_index;
    uint8_t *scratch;
    uint32_t scratch_len;
    uint8_t *pixels;
    uint32_t stride;
} RenderRequest;

enum {
    INUIT_ROLE_BUTTON = 1,
    INUIT_ROLE_INPUT = 2,
};

enum {
    INUIT_CONTROL_FOCUSED = 1,
    INUIT_CONTROL_DISABLED = 2,
    INUIT_CONTROL_PRESSED = 4,
    INUIT_CONTROL_VISIBLE = 8,
};

enum {
    INUIT_FOCUS_FORWARD = 0,
    INUIT_FOCUS_BACKWARD = 1,
};

/* Both offsets count bytes from scratch. Reusing scratch invalidates the export. */
typedef struct ControlExport {
    uint32_t size, version, code, node, needed;
    uint32_t records, record_offset, record_size;
    uint32_t text_offset, text_len, used;
} ControlExport;

/* String offsets count bytes from scratch + text_offset. Zero length means absent. */
typedef struct ControlRecord {
    uint32_t version, id;
    uint32_t path_offset, path_len, key_offset, key_len;
    uint32_t role, name_offset, name_len, flags;
    float x, y, w, h;
    uint32_t action_offset, action_len;
} ControlRecord;

typedef struct FocusReport {
    uint32_t code, node, needed, handled, id;
} FocusReport;

/* IDs are node indices. Zero means no focus or, for scope, the whole screen. */
uint32_t inuit_controls(const RenderRequest *request, ControlExport *out, uint32_t focused);
uint32_t inuit_focus_next(const RenderRequest *request, FocusReport *out,
                         uint32_t current, uint32_t direction, uint32_t scope);

#endif
