#ifndef INUIT_KEYS_H
#define INUIT_KEYS_H
#include <stdint.h>

enum { INUIT_KEY_VERSION = 1 };
enum { INUIT_KEY_DOWN = 1, INUIT_KEY_UP, INUIT_KEY_REPEAT };
enum { INUIT_KEY_NAMED = 1, INUIT_KEY_SCALAR };
enum {
    INUIT_LEFT_CTRL = 1, INUIT_LEFT_SHIFT = 2, INUIT_LEFT_ALT = 4, INUIT_LEFT_META = 8,
    INUIT_RIGHT_CTRL = 16, INUIT_RIGHT_SHIFT = 32, INUIT_RIGHT_ALT = 64, INUIT_RIGHT_META = 128,
    INUIT_CAPS_LOCK = 256, INUIT_NUM_LOCK = 512, INUIT_SCROLL_LOCK = 1024
};
enum {
    INUIT_KEY_NONE, INUIT_KEY_REPORT, INUIT_KEY_EDIT, INUIT_KEY_CAPTURED, INUIT_KEY_CANCELLED
};

/* logical is a keyboard-page HID name (Tab 43, Space 44, Escape 41, etc.)
   or a Unicode scalar. Only the indicated bytes of buffer are committed.
   caret and anchor are UTF-8 byte offsets. Edits use extended graphemes;
   Left and Right follow the field's first strong direction (default LTR). */
typedef struct KeyRequest {
    uint32_t size, version, phase, usage_page, usage, kind, logical, modifiers;
    uint32_t commit_offset, commit_len;
    const uint8_t *buffer;
    uint32_t buffer_len, focused, capture;
    uint32_t text_len, caret, anchor;
    const uint8_t *text;
    uint8_t *out;
    uint32_t out_len;
} KeyRequest;

/* For a textarea pass &request.key, size = sizeof(MultilineKeyRequest),
   version = 2. Up/Down measure the bound screen using its exclusive scratch. */
typedef struct MultilineKeyRequest {
    KeyRequest key;
    const struct RenderRequest *screen;
} MultilineKeyRequest;
enum { INUIT_MULTILINE_VERSION = 2, INUIT_MOVE_UP = 9, INUIT_MOVE_DOWN = 10 };

/* Feed capture back on success. Read out only for EDIT; op is an inuit_edit
   operation in logical order. line holds line_len UTF-8 bytes without a
   newline or NUL. */
typedef struct KeyReport {
    uint32_t size, version, code, handled, effect, suppress_text, capture;
    uint32_t op, needed, caret, anchor, line_len;
    uint8_t line[128];
} KeyReport;

#ifdef __cplusplus
extern "C" {
#endif
uint32_t inuit_key(const KeyRequest *request, KeyReport *report);
#ifdef __cplusplus
}
#endif
#endif
