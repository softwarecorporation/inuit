/*
 * Inuit on Android: a screen drawn onto the surface of another program.
 *
 * Inuit draws a screen that is described in an `.inui` file, with Vulkan, onto
 * a surface that the program owns. It makes a swapchain on that surface and no
 * view of its own: a view on Android is written in Kotlin, and the program's
 * view forwards a touch and the keyboard to the functions below.
 *
 * Every function is called on the main thread. The library is under the ISC
 * licence. `docs/design/phones.md` in the Inuit repository describes the
 * interface in full, and shows the Kotlin view that calls it.
 */
#ifndef INUIT_ANDROID_H
#define INUIT_ANDROID_H

#include <stddef.h>
#include <stdint.h>

/* A surface of Android, as <android/native_window.h> declares it. */
struct ANativeWindow;

#ifdef __cplusplus
extern "C" {
#endif

/* What inuit_android_set_data returns. */
enum {
    /* New data: the screen is laid out and drawn again. */
    INUIT_DRAWN = 0,
    /* The same bytes as before: nothing is laid out again. */
    INUIT_UNCHANGED = 1,
    /* The bytes are not a JSON object. The data the screen had stays. */
    INUIT_BAD_DATA = -1
};

/* A screen that is being drawn on a surface. inuit_android_attach makes it
 * and inuit_android_detach ends it. */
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

/* Called once for each event, on the main thread, before one of the functions
 * of this header returns.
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

/* A key for inuit_android_key. */
enum {
    INUIT_KEY_BACKSPACE = 1,
    INUIT_KEY_DELETE = 2,
    INUIT_KEY_LEFT = 3,
    INUIT_KEY_RIGHT = 4,
    INUIT_KEY_START = 5,
    INUIT_KEY_END = 6,
    INUIT_KEY_SELECT_ALL = 7,
    INUIT_KEY_ENTER = 8,
    INUIT_KEY_ESCAPE = 9,
    INUIT_KEY_TAB = 10,
    INUIT_KEY_UP = 11,
    INUIT_KEY_DOWN = 12,
    /* Add this to a key that moves the caret to keep the start of the
     * selection where it was, as Shift does. */
    INUIT_KEY_EXTEND = 0x100
};

/* Shows a screen on a surface.
 *
 * `window` is the surface of a `SurfaceView`, as `ANativeWindow_fromSurface`
 * gives it in JNI. Inuit makes a Vulkan swapchain on it. It keeps the window
 * alive until inuit_android_detach and then lets go of its own reference. The
 * program keeps its own.
 *
 * `scale` is the device pixels of the surface for each point of the screen,
 * which is the density of the display.
 *
 * `source` is the screen, given once: the bytes of an `.inui` file, which
 * Inuit lowers itself, or View IR as JSON. Inuit keeps a copy.
 *
 * `fonts` is the fonts the screen is drawn with. When it is NULL, Inuit takes
 * the font of the phone: the files the system draws its default text with,
 * Roboto Regular and Roboto Bold. Inuit copies the bytes of every file it is
 * given.
 *
 * `event` is called for each event of the screen, with `user`. It may be NULL.
 *
 * The screen starts with an empty JSON object as its data. The first data that
 * inuit_android_set_data gives it is laid out, unless it is that same object.
 *
 * Returns the screen, or NULL when the device has no Vulkan, when the
 * swapchain could not be made, or when the screen or a font could not be read.
 * On failure the reason is written to `error` as UTF-8 ending with a zero
 * byte, cut to `error_capacity` bytes. `error` may be NULL.
 */
inuit_view *inuit_android_attach(struct ANativeWindow *window, float scale,
                                 const uint8_t *source, size_t source_length,
                                 const inuit_fonts *fonts,
                                 inuit_event_fn event, void *user,
                                 char *error, size_t error_capacity);

/* Gives the surface a new size, in pixels, as `surfaceChanged` reports it. The
 * swapchain is made again and the screen is laid out at the new size. */
void inuit_android_set_frame(inuit_view *view, uint32_t width, uint32_t height);

/* Gives the screen new data: one JSON object, as UTF-8. The bytes are compared
 * with the ones given before, and the screen is laid out again only when they
 * differ. Returns INUIT_DRAWN, INUIT_UNCHANGED or INUIT_BAD_DATA. */
int inuit_android_set_data(inuit_view *view, const uint8_t *data, size_t length);

/* Draws the screen when something changed since it was last drawn. Returns 1
 * when it drew, and 0 when it did not: because nothing changed, or because the
 * graphics processor still has a frame or the surface gave no image at that
 * moment. Then the same screen is drawn on a later call. The event callback is
 * called from here. Call it once for each frame of the display. */
int inuit_android_frame(inuit_view *view);

/* A touch at a point of the screen, in points from its top left corner. It
 * gives the focus to the field it is on, and the next frame reports its event.
 * A touch that moved before it ended is no tap; it scrolls the screen instead. */
void inuit_android_tap(inuit_view *view, float x, float y);

/* A finger moved across the screen, dragging it or flinging it.
 *
 * `x` and `y` are the point the finger is at, in points from the top left corner
 * of the screen. `dx` and `dy` are how far the content of the screen moved with
 * the finger since the last call, in points: a drag up the screen, which shows
 * what lies below, gives a positive `dy`. The box under the point that can
 * scroll scrolls by that amount, as a box does when a wheel turns on a Mac.
 * Call it for each movement of a drag, and then on each frame of a fling with
 * a smaller distance, until the fling ends. A touch that moved is no tap. */
void inuit_android_scroll(inuit_view *view, float x, float y, float dx, float dy);

/* Text that the keyboard or an input method confirmed. It goes into the field
 * that has the focus, in place of what was being composed or of the selection. */
void inuit_android_text(inuit_view *view, const uint8_t *text, size_t length);

/* Text that an input method is composing, in UTF-8, which stands in the place
 * of the selection until it is confirmed or dropped. `cursor` is the caret
 * inside that text, in UTF-16 units, as `setComposingText` receives it. */
void inuit_android_composing(inuit_view *view, const uint8_t *text, size_t length,
                             int32_t cursor);

/* The input method stopped composing without confirming new text. What it was
 * composing stays in the field as it is. */
void inuit_android_unmark(inuit_view *view);

/* A key that gives no text of its own, one of the INUIT_KEY_ values above. */
void inuit_android_key(inuit_view *view, int32_t key);

/* Where the caret of the field that has the focus is, for the input method.
 *
 * Writes to `selection` the caret and the start of the selection, in UTF-16
 * units from the start of the text of the field. When an input method is
 * composing text, writes to `composing` where that text starts and ends, and
 * otherwise -1 to both. Returns 1 when a field has the focus and 0 when none
 * does. Either pointer may be NULL. */
int inuit_android_selection(inuit_view *view, int32_t selection[2], int32_t composing[2]);

/* The rectangle of the caret, for the input method: the left, the top, the
 * width and the height, in points from the top left corner of the screen.
 * Returns 1 when the screen shows a caret and 0 when it shows none. */
int inuit_android_caret(inuit_view *view, float rect[4]);

/* Ends the screen and lets go of the surface. The event callback is not
 * called after this. `view` may be NULL. */
void inuit_android_detach(inuit_view *view);

#ifdef __cplusplus
}
#endif

#endif
