// Call both entries in the freestanding guest.
#include "../../../include/inuit_keys.h"

typedef struct {
    const uint8_t *text;
    uint32_t text_len, caret, anchor, op;
    const uint8_t *inserted;
    uint32_t inserted_len, extend;
    uint8_t *out;
    uint32_t out_len;
} EditRequest;
typedef struct { uint32_t code, needed, caret, anchor; } EditReport;
extern uint32_t inuit_edit(const EditRequest *, EditReport *);

#define CHECK(test) do { if (!(test)) return __LINE__; } while (0)

__attribute__((section(".entry")))
int boot(void) {
    static const struct { const char *text; uint32_t inside, end, forward; } cases[] = {
        {"e\u0301!", 1, 3, 79}, {"👍🏽!", 4, 8, 79}, {"🇨🇦!", 4, 8, 79}, {"👨‍👩‍👧‍👦!", 4, 25, 79},
        {"بِ!", 2, 4, 80}, {"שׁ!", 2, 4, 80},
    };
    uint8_t out[32];
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; ++i) {
        const uint8_t *text = (const uint8_t *)cases[i].text;
        uint32_t end = cases[i].end, forward = cases[i].forward;
        KeyRequest k = {
            sizeof k, INUIT_KEY_VERSION, INUIT_KEY_DOWN, 7, forward, INUIT_KEY_NAMED, forward,
            INUIT_LEFT_SHIFT, 0, 0, 0, 0, 1, 0, end + 1, 0, 0, text, out, sizeof out,
        };
        KeyReport r;
        CHECK(inuit_key(&k, &r) == 0 && r.effect == INUIT_KEY_EDIT && r.op == 5);
        CHECK(r.caret == end && r.anchor == 0 && r.needed == end + 1);
        k.caret = k.anchor = end;
        k.logical = k.usage = forward == 79 ? 80 : 79;
        CHECK(inuit_key(&k, &r) == 0 && r.op == 4 && r.caret == 0 && r.anchor == end);
        k.logical = k.usage = 77; // Shift+End keeps the anchor before '!'.
        CHECK(inuit_key(&k, &r) == 0 && r.op == 7 && r.caret == end + 1 && r.anchor == end);
        k.logical = k.usage = 74; // Shift+Home uses logical start even in RTL.
        k.caret = r.caret;
        CHECK(inuit_key(&k, &r) == 0 && r.op == 6 && r.caret == 0 && r.anchor == end);
        EditRequest e = {text, end + 1, end, end, 2, 0, 0, 0, out, sizeof out};
        EditReport report;
        CHECK(inuit_edit(&e, &report) == 0 && report.needed == 1 && out[0] == '!');
        CHECK(report.caret == 0 && report.anchor == 0);
        k.logical = k.usage = 76; // Delete at the start, not Backspace at the end.
        k.caret = k.anchor = k.modifiers = 0;
        out[0] = 0;
        CHECK(inuit_key(&k, &r) == 0 && r.needed == 1 && out[0] == '!');
        CHECK(r.caret == 0 && r.anchor == 0);
        // A selection ending inside the first grapheme collapses to the same caret.
        k.anchor = cases[i].inside;
        out[0] = 0;
        CHECK(inuit_key(&k, &r) == 0 && r.needed == 1 && out[0] == '!');
        CHECK(r.caret == 0 && r.anchor == 0);
    }
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'O'));
    __asm__ volatile("outb %0, $0xe9" : : "a"((uint8_t)'K'));
    return 0;
}
