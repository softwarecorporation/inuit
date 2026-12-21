/*
 * Inuit on iOS and Mac Catalyst: a screen drawn inside a view of another
 * program.
 *
 * Inuit draws a screen that is described in an `.inui` file, with Metal, in a
 * view of its own that it adds to a view of the program. No window is made.
 * The program gives the screen once and then its data, and Inuit calls the
 * program back with one JSON object on one line for each event.
 *
 * Every function is called on the main thread. The library is under the ISC
 * licence. `docs/design/phones.md` in the Inuit repository describes the
 * interface in full.
 */
#ifndef INUIT_IOS_H
#define INUIT_IOS_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What inuit_ios_set_data returns. */
enum {
    /* New data: the screen is laid out and drawn again. */
    INUIT_DRAWN = 0,
    /* The same bytes as before: nothing is laid out again. */
    INUIT_UNCHANGED = 1,
    /* The bytes are not a JSON object. The data the screen had stays. */
    INUIT_BAD_DATA = -1
};

/* A rectangle in the coordinates of the parent view, in points. Its origin is
 * the top left corner of the parent, and y grows downwards. */
typedef struct inuit_rect {
    float x;
    float y;
    float width;
    float height;
} inuit_rect;

/* A screen that is being drawn in a view. inuit_ios_attach makes it and
 * inuit_ios_detach ends it. */
typedef struct inuit_view inuit_view;

/* A font file that Inuit reads itself: a TrueType or OpenType file, and the
 * face of it that draws. The first face of a file is number 0. */
typedef struct inuit_font {
    const uint8_t *file;
    size_t length;
    uint32_t face;
} inuit_font;

/* The fonts a screen is drawn with. */
typedef struct inuit_fonts {
    /* Every text is drawn with it that names no other font. A variable font
     * gives every weight itself. */
    inuit_font sans;
    /* Weights of 600 and above are drawn with it when the sans font is not
     * variable. `file` may be NULL, and then the sans font draws them. */
    inuit_font bold;
    /* Text of the monospace family is drawn with it. `file` may be NULL, and
     * then the sans font draws it. */
    inuit_font mono;
} inuit_fonts;

/* Called once for each event, on the main thread.
 *
 * `line` holds one JSON object on one line, in UTF-8, with its keys sorted and
 * with no newline at the end. It is valid only until the function returns.
 *
 * A tap on a node that reports an event, such as the second row of a list:
 *   {"event":"choose:1","key":"items[1]","path":"...","type":"event"}
 * A tap that hit no such node:
 *   {"hit":false,"key":null,"type":"tap"}
 * A change in the text of a field that has the focus:
 *   {"change":"files","id":"...","key":"#3","path":"screen/#3","type":"change"}
 * A key that gives no text of its own, such as enter, escape, tab, up and down:
 *   {"key":"enter","type":"key"}
 *
 * The line of a change carries an `id` that is new for each change, in the
 * shape of the message the companion of Rover sends.
 */
typedef void (*inuit_event_fn)(void *user, const uint8_t *line, size_t length);

/* Shows a screen in a view of the program.
 *
 * `parent` is a `UIView *` that the program owns. Inuit makes a view of its
 * own, adds it to `parent` over `frame`, and draws into that view with Metal:
 * the layer of the view is the Metal layer.
 *
 * `source` is the screen, given once: the bytes of an `.inui` file, which
 * Inuit lowers itself, or View IR as JSON. Inuit keeps a copy.
 *
 * `fonts` is the fonts the screen is drawn with. When it is NULL, Inuit takes
 * the font of the phone: it asks CoreText for the file of the system font and
 * reads it, and when its outlines do not open it takes the next font file with
 * readable outlines. Inuit copies the bytes of every file it is given.
 *
 * `event` is called for each event of the screen, with `user`. It may be NULL.
 *
 * The screen starts with an empty JSON object as its data. The first data that
 * inuit_ios_set_data gives it is laid out, unless it is that same object.
 *
 * Returns the view, or NULL when the screen or a font could not be read. On
 * failure the reason is written to `error` as UTF-8 ending with a zero byte,
 * cut to `error_capacity` bytes. `error` may be NULL.
 */
inuit_view *inuit_ios_attach(void *parent, inuit_rect frame,
                             const uint8_t *source, size_t source_length,
                             const inuit_fonts *fonts,
                             inuit_event_fn event, void *user,
                             char *error, size_t error_capacity);

/* Moves the screen to another rectangle of the parent view, in points. The
 * screen is laid out again at the new size. */
void inuit_ios_set_frame(inuit_view *view, inuit_rect frame);

/* Gives the screen new data: one JSON object, as UTF-8. The bytes are compared
 * with the ones given before, and the screen is laid out again only when they
 * differ. Returns INUIT_DRAWN, INUIT_UNCHANGED or INUIT_BAD_DATA. */
int inuit_ios_set_data(inuit_view *view, const uint8_t *data, size_t length);

/* Removes the view of the screen from its parent and ends the screen. The
 * event callback is not called after this. `view` may be NULL. */
void inuit_ios_detach(inuit_view *view);

#ifdef __cplusplus
}
#endif

#endif
