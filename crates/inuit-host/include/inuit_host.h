#ifndef INUIT_HOST_H
#define INUIT_HOST_H
#include <stddef.h>
#include <stdint.h>

#define INUIT_HOST_VERSION 1
enum { INUIT_HOST_TEMPLATE = 0, INUIT_HOST_VIEW_IR = 1 };
enum { INUIT_HOST_OK = 0, INUIT_HOST_INVALID = 1, INUIT_HOST_NO_ROOM = 4 };

/* 64-bit Mac, natural alignment 8. Comments give byte offset : size. */
typedef struct {                    /* 16 bytes */
    const uint8_t *data;            /* 0 : 8 */
    size_t len;                     /* 8 : 8 */
} InuitHostBytes;

typedef struct {                    /* 24 bytes */
    InuitHostBytes bytes;           /* 0 : 16 */
    uint32_t index;                 /* 16 : 4 */
} InuitHostFont;

typedef struct {                    /* 16 bytes */
    uint8_t *data;                  /* 0 : 8 */
    size_t capacity;                /* 8 : 8 */
} InuitHostBuffer;

typedef struct {                    /* 216 bytes */
    uint32_t version;               /* 0 : 4 */
    uint32_t kind;                  /* 4 : 4 */
    InuitHostBytes screen;          /* 8 : 16 */
    InuitHostBytes context;         /* 24 : 16 */
    InuitHostBytes folder;          /* 40 : 16 */
    InuitHostFont fonts[4];         /* 56 : 96 (sans, bold, mono, fallback) */
    float width;                    /* 152 : 4 */
    float height;                   /* 156 : 4 */
    float scale;                    /* 160 : 4 */
    InuitHostBuffer png;            /* 168 : 16 */
    InuitHostBuffer tree;           /* 184 : 16 */
    InuitHostBuffer message;        /* 200 : 16 */
} InuitHostRequest;

typedef struct {                    /* 32 bytes */
    uint32_t code;                  /* 0 : 4 */
    size_t png_len;                 /* 8 : 8 */
    size_t tree_len;                /* 16 : 8 */
    size_t message_len;             /* 24 : 8 */
} InuitHostReport;

typedef struct {                    /* 248 bytes */
    InuitHostRequest frame;         /* 0 : 216 */
    InuitHostBytes steps;           /* 216 : 16 */
    InuitHostBuffer events;         /* 232 : 16 */
} InuitHostReplayRequest;

typedef struct {                    /* 40 bytes */
    InuitHostReport frame;          /* 0 : 32 */
    size_t events_len;              /* 32 : 8 */
} InuitHostReplayReport;

/* Initialize the request to zero, then set version, kind, screen, context
 * (JSON object), width and height in points, and scale in pixels per point.
 * Empty sans selects the system font. Strings are UTF-8 without a terminator.
 * All lengths are bytes. Null is allowed for zero bytes. Keep writable regions
 * separate from each other and all inputs. No pointer survives the call.
 * NO_ROOM writes neither output; retry with png_len and tree_len bytes.
 * On error message_len is the full length, even if only a prefix fits. */
#ifdef __cplusplus
extern "C" {
#endif
uint32_t inuit_host_render(const InuitHostRequest *request, InuitHostReport *report);

/* Same borrowing rules. steps is a UTF-8 JSON array, for example
 * [{"x":12,"y":8},{"type":"hello"},{"press":"backspace"}]. Points, not pixels.
 * Returns all event lines and the final PNG and tree. NO_ROOM writes none
 * of the three. Each call starts fresh; include earlier steps to replay them. */
uint32_t inuit_host_replay(const InuitHostReplayRequest *request, InuitHostReplayReport *report);
#ifdef __cplusplus
}
#endif
#endif
