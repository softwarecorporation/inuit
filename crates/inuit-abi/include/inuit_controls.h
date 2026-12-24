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
    INUIT_CONTROL_VERSION_V2 = 2,
    INUIT_ROLE_BUTTON = 1,
    INUIT_ROLE_INPUT = 2,
    INUIT_ROLE_IMAGE = 3,
    INUIT_ROLE_TEXT = 4,
};

enum {
    INUIT_CONTROL_FOCUSED = 1,
    INUIT_CONTROL_DISABLED = 2,
    INUIT_CONTROL_PRESSED = 4,
    INUIT_CONTROL_VISIBLE = 8,
    INUIT_CONTROL_REQUIRED = 16,
    INUIT_CONTROL_INVALID = 32,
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

/* The numeric role is in base. The optional role string comes from the screen.
   Input values are display text (masked when secure), never placeholders.
   label_for and labelled_by are node IDs, zero when absent. */
typedef struct ControlRecordV2 {
    ControlRecord base;
    uint32_t role_offset, role_len, form_name_offset, form_name_len;
    uint32_t input_type_offset, input_type_len, value_offset, value_len;
    uint32_t min_offset, min_len, max_offset, max_len, step_offset, step_len;
    uint32_t html_for_offset, html_for_len, label_for, labelled_by;
} ControlRecordV2;

typedef struct FocusReport {
    uint32_t code, node, needed, handled, id;
} FocusReport;

/* Absolute UTF-8 byte ranges in request->scratch, valid until scratch reuse.
   Read only on success with handled == 1. A miss returns success with handled == 0. */
typedef struct ActionReport {
    uint32_t code, node, needed, handled;
    uint32_t key_offset, key_len, path_offset, path_len, action_offset, action_len, used;
} ActionReport;

/* Resolve a tap in device pixels without changing focus or dispatching the event. */
uint32_t inuit_action_at(const RenderRequest *request, ActionReport *out, const float point[2]);

#define INUIT_ACCESSIBILITY (UINT32_C(1) << 31)
/* IDs are node indices. Zero means no focus or, for scope, the whole screen.
   For accessibility pass focused | INUIT_ACCESSIBILITY to inuit_controls.
   Check returned version and record_size before reading ControlRecordV2. */
uint32_t inuit_controls(const RenderRequest *request, ControlExport *out, uint32_t focused);
uint32_t inuit_focus_next(const RenderRequest *request, FocusReport *out,
                         uint32_t current, uint32_t direction, uint32_t scope);

#endif
