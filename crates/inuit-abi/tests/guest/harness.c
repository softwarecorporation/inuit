// Run the trusted x86_64-unknown-none object produced by Inauguration, not
// a host build. All calls inside .text are relative to their original sites.
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>

typedef const uint8_t *Bytes;
typedef struct {
    Bytes data;
    size_t size;
} Span;

static _Noreturn void fail(const char *message) {
    fprintf(stderr, "harness: %s\n", message);
    exit(2);
}

static Span read_file(const char *path) {
    FILE *file = fopen(path, "rb");
    if (!file || fseek(file, 0, SEEK_END)) fail(path);
    long size = ftell(file);
    if (size <= 0 || fseek(file, 0, SEEK_SET)) fail(path);
    uint8_t *data = malloc(size);
    if (!data || fread(data, 1, size, file) != (size_t)size) fail(path);
    fclose(file);
    return (Span){data, size};
}

static Bytes slice(Span file, size_t offset, size_t size) {
    if (offset > file.size || size > file.size - offset) fail("truncated input");
    return file.data + offset;
}

static Bytes take(Span *file, size_t size) {
    Bytes start = slice(*file, 0, size);
    file->data += size;
    file->size -= size;
    return start;
}

// macOS has no <elf.h>. The harness and both files are little-endian.
enum { SHT_SYMTAB = 2, SHT_STRTAB = 3 };
typedef struct {
    uint8_t ident[16];
    uint16_t type, machine;
    uint32_t version;
    uint64_t entry, phoff, shoff;
    uint32_t flags;
    uint16_t ehsize, phentsize, phnum, shentsize, shnum, shstrndx;
} Elf;
typedef struct {
    uint32_t name, type;
    uint64_t flags, addr, offset, size;
    uint32_t link, info;
    uint64_t align, entsize;
} Section;
typedef struct {
    uint32_t name;
    uint8_t info, other;
    uint16_t section;
    uint64_t value, size;
} Symbol;

static Span contents(Span object, Section section) {
    return (Span){slice(object, section.offset, section.size), section.size};
}

static int named(Span strings, uint32_t offset, const char *name) {
    size_t length = strlen(name) + 1;
    return offset < strings.size && length <= strings.size - offset &&
           !memcmp(strings.data + offset, name, length);
}

static void *load(Span object, const char *name) {
    const Elf *elf = (const Elf *)slice(object, 0, sizeof(Elf));
    if (memcmp(elf->ident, "\177ELF\2\1", 6) || (elf->type != 1 && elf->type != 2) || elf->machine != 62 ||
        elf->shentsize != sizeof(Section) || elf->shstrndx >= elf->shnum || elf->shoff % 8)
        fail("expected an x86_64 ELF object or linked image");
    const Section *sections = (const Section *)slice(object, elf->shoff, elf->shnum * sizeof(Section));
    Span names = contents(object, sections[elf->shstrndx]);
    for (unsigned i = 0; i < elf->shnum; ++i) {
        Section table = sections[i];
        if (table.type != SHT_SYMTAB) continue;
        if (table.link >= elf->shnum || sections[table.link].type != SHT_STRTAB ||
            table.entsize != sizeof(Symbol) || table.size % sizeof(Symbol))
            fail("invalid symbol table");
        Span strings = contents(object, sections[table.link]);
        Span symbols = contents(object, table);
        while (symbols.size) {
            Symbol sym;
            memcpy(&sym, take(&symbols, sizeof sym), sizeof sym);
            if (!named(strings, sym.name, name) || sym.section >= elf->shnum) continue;
            Section section = sections[sym.section];
            if (!named(names, section.name, ".text")) continue;
            if (section.addr != 0) fail("guest text must be linked at zero");
            Span text = contents(object, section);
            if (sym.value >= text.size || sym.size > text.size - sym.value) fail("invalid function range");
            uint8_t *code = mmap(NULL, text.size, PROT_READ | PROT_WRITE | PROT_EXEC,
                                 MAP_PRIVATE | MAP_ANON, -1, 0);
            if (code == MAP_FAILED) fail("cannot map guest code");
            memcpy(code, text.data, text.size);
            return code + sym.value;
        }
    }
    fail(name);
}

typedef struct {
    Bytes text;
    uint32_t len, caret, anchor, op;
    Bytes inserted;
    uint32_t inserted_len, extend;
    uint8_t *out;
    uint32_t room;
} Request;
_Static_assert(sizeof(Request) == 56, "guest request layout");

typedef uint64_t Word;
typedef Word Insert(Bytes, Word, Word, Word, Bytes, Word, uint8_t *, Word, Word *, Word *);
typedef Word Delete(Bytes, Word, Word, Word, uint8_t *, Word, Word *, Word *);
typedef Word Move(Bytes, Word, Word, Word, Word, Word, Word *, Word *);
typedef Word Select(Bytes, Word, Word, Word, Word *, Word *);
typedef Word Boundary(Bytes, Word, Word);
typedef uint32_t Entry(const Request *, Word *);
typedef Word JsonString(Bytes, Word, Word, Word *, Word *, Word *);
typedef Word ScratchStart(Word *, uint8_t *, Word);
typedef uint8_t *ScratchAlloc(Word *, Word, Word, Word *);
typedef size_t KeyName(size_t, uint8_t *, size_t);
typedef size_t ParseStep(Bytes, size_t, size_t *, size_t *);
typedef size_t IsPath(Bytes, size_t);
typedef size_t BindingHole(Bytes, size_t, size_t *);
typedef size_t BindingCompare(Bytes, size_t, Bytes, size_t);
typedef size_t AddressDecimal(size_t *, size_t, size_t *);
typedef size_t AddressConcat(size_t *, const size_t *, size_t, size_t *);
typedef size_t AddressItem(size_t *, const uint8_t *, size_t, size_t, size_t *);
typedef size_t AddressUnnamed(size_t *, size_t, size_t, const uint8_t *, size_t, size_t, size_t,
                              size_t *);
typedef size_t MaskText(size_t *, const uint8_t *, size_t, size_t *);
typedef size_t MaskCaret(const uint8_t *, size_t, size_t, size_t, size_t, size_t, size_t, size_t *);
typedef size_t ListOpen(size_t *, size_t *, size_t, size_t, size_t, size_t *);
typedef size_t ListPush(size_t *, size_t *, const uint8_t *, size_t *);
typedef Word FloatBits(Word);
typedef Word Math1(Word);
typedef Word Math2(Word, Word);
typedef Word Math3(Word, Word, Word);
typedef Word Math6(Word, Word, Word, Word, Word, Word);
typedef Word MathMeet(Word, Word, Word, Word, Word, Word, Word, Word, Word *);
typedef Word MathInflate(Word, Word, Word, Word, Word, Word, Word *);
typedef size_t Hidden(uint32_t *records, size_t count, size_t *starts, size_t runs);
typedef int64_t Decimal(const uint8_t *text, size_t len, Word *work, size_t room);
typedef int64_t Style(const uint8_t *text, size_t len, Word *out, Word *work, size_t room);
typedef Word Soft(Word left, Word right);
typedef Word Sized(Word kind, Word bits, Word fixed, Word fixed_bits, Word limit, Word limit_bits, Word content);
typedef Word Count(Word count);
typedef Word Sides(Word top, Word right, Word bottom, Word left);
typedef Word Distance(Word px, Word py, const Word *rect, const Word *radii, Word *out);

static const char *functions[] = {
    "inuit-edit-insert", "inuit-edit-delete-backward", "inuit-edit-delete-forward",
    "inuit-edit-move-caret", "inuit-edit-select-all", "inuit-edit-boundary", "inuit-edit-entry",
    "inuit-json-string", "inuit-key-place", "inuit-binding-parse-step", "inuit-address-decimal",
    "inuit-mask-text", "inuit-list-open", "inuit-float-from-word", "inuit-math-clamp-bits",
    "inuit-scene-hidden", "inuit-decimal-read", "inuit-style-leading", "inuit-soft-add",
    "inuit-layout-fixed", "inuit-scene-even", "inuit-paint-distance",
    "inuit-edge-distance-bits", "inuit-number-make", "inuit-layout-shrink", "inuit-spring-sqrt",
    "inuit-scene-offscreen", "inuit-path-mask", "inuit-path-read", "inuit-path-scale",
    "inuit-scene-rounded", "inuit-scene-clip-row",
    "inuit-scroll-delta", "inuit-scroll-axis", "inuit-scroll-band", "inuit-layout-grow",
    "inuit-scene-scroll-interior", "inuit-scroll-clip", "inuit-number-read", "inuit-svg-view",
    "inuit-svg-compose", "inuit-svg-gradient", "inuit-svg-spread", "inuit-svg-inherit",
    "inuit-svg-stop", "inuit-svg-row", "inuit-base64", "inuit-svg-color", "inuit-svg-columns",
    "inuit-svg-edges", "inuit-svg-visible", "inuit-svg-properties", "inuit-svg-ink",
    "inuit-scene-project-faces"
};

// Kind 7 reads one string of JSON in an arena that the harness lends. Its case
// does not fit `Case`, so it has a loop of its own.
enum { JSON = 7 };

// Kind 8 writes the name of a key with one of two functions, which the case
// names. Its case has a loop of its own too, and `functions` holds only the
// first of its names, so that the kind passes the check.
enum { KEYS = 8 };
static const char *key_functions[] = {"inuit-key-place", "inuit-key-modifier"};

// Kind 9 reads one step of a binding and says whether the text is a path, with
// two functions that the harness calls one after the other. Its case has a
// loop of its own too, and `functions` holds only the first of its names, so
// that the kind passes the check.
enum { BINDING = 9 };
static const char *binding_functions[] = {"inuit-binding-parse-step", "inuit-binding-is-path"};

// Kind 10 writes the address of an item of a list into an arena that the harness
// lends, with one of four functions, which the case names. Its case has a loop
// of its own too, and `functions` holds only the first of its names, so that
// the kind passes the check.
enum { ADDRESS = 10 };
static const char *address_functions[] = {
    "inuit-address-decimal", "inuit-address-concat", "inuit-address-item", "inuit-address-unnamed"
};

// Kind 11 writes the hidden text of a field into an arena that the harness
// lends, or places a caret among its bullets, with one of two functions, which
// the case names. Its case has a loop of its own too, and `functions` holds
// only the first of its names, so that the kind passes the check.
enum { MASK = 11 };
static const char *mask_functions[] = {"inuit-mask-text", "inuit-mask-caret"};

// Kind 12 opens a list in an arena that the harness lends and pushes items into
// it, with one of two functions, which the case names. Its case has a loop of
// its own too, and `functions` holds only the first of its names, so that the
// kind passes the check.
enum { LIST = 12 };
static const char *list_functions[] = {"inuit-list-open", "inuit-list-push"};

// Kind 13 works on the bits of a number with one of four functions, which the
// case names, and lends nothing. Its case has a loop of its own too, and
// `functions` holds only the first of its names, so that the kind passes the
// check.
enum { FLOAT = 13 };
static const char *float_functions[] = {
    "inuit-float-from-word", "inuit-float-times-ten", "inuit-float-over-ten", "inuit-float-lives"
};

// Kind 14 works on the 32 bits of numbers with one of twelve functions, which
// the case names; three of them write a rectangle to four words the harness
// lends. Its case has a loop of its own too, and `functions` holds only the
// first of its names, so that the kind passes the check.
enum { MATH = 14 };
static const char *math_functions[] = {
    "inuit-math-clamp-bits",   "inuit-math-floor-bits",  "inuit-math-ceil-bits",
    "inuit-math-round-bits",   "inuit-math-sqrt-bits",   "inuit-math-right-bits",
    "inuit-math-bottom-bits",  "inuit-math-is-empty-bits", "inuit-math-contains-bits",
    "inuit-math-intersect-bits", "inuit-math-inflated-bits", "inuit-math-device-bits"
};

// Kind 15 takes out of a list of records that the harness lends the draws that
// a later solid rectangle hides, and rewrites the starts of the runs of
// records. Its case has a loop of its own too.
enum { HIDDEN = 15 };

// Kind 16 reads a decimal as the Rust does and gives the 32 bits of the nearest
// number, or -1 when the Rust refuses the text. The harness lends it the text
// in a block that begins at a multiple of eight bytes and 40 words of work. Its
// case has a loop of its own too.
enum { DECIMAL = 16 };

// Kind 17 reads a class that names a leading, a border or a radius with one of
// four functions, which the case names. The harness lends it the class, two
// words and 40 words of work. Its case has a loop of its own too, and
// `functions` holds only the first of its names, so that the kind passes the
// check.
enum { STYLE = 17 };
static const char *style_functions[] = {
    "inuit-style-leading", "inuit-style-border-width", "inuit-style-border", "inuit-style-rounding"
};

// Kind 18 works on the bits of two numbers of 32 bits with one of eight
// functions, which the case names; the last two take the root of one number. Its case has a loop of its own too, and
// `functions` holds only the first of its names, so that the kind passes the
// check.
enum { SOFT = 18 };
static const char *soft_functions[] = {
    "inuit-soft-add", "inuit-soft-take", "inuit-soft-times", "inuit-soft-over", "inuit-soft-larger",
    "inuit-soft-smaller", "inuit-soft-root"
};

// Each kind 19 case names its layout helper. The dispatch table lists only
// the first name because layout_cases loads the rest.
enum { LAYOUT = 19 };

// Kind 20 reads border widths, samples a dash or places a picture, with one
// of four functions, which the case names. Its case has a loop of its own too,
// and `functions` holds only the first of its names, so that the kind passes the
// check.
enum { FIT = 20 };
static const char *fit_functions[] = {"inuit-scene-even", "inuit-scene-ring-count", "inuit-scene-place", "inuit-scene-dash"};

// Kind 21 reads the distance of a point from the edge of a rounded rectangle,
// or the coverage of a pixel at a distance, with one of two functions, which
// the case names. Its case has a loop of its own too, and `functions` holds only
// the first of its names, so that the kind passes the check.
enum { PAINT = 21 };

// Kind 22 reads the same cases as kind 21 from the functions written with
// numbers of 32 bits, which the harness calls with the bits of each number.
enum { EDGE = 22 };

// Kind 23 reads a number of JSON as the Rust keeps it: a mantissa, a scale and
// a sign, and lends nothing but one word.
enum { NUMBER = 23 };

// Kind 38 scans a number from text and lends one word for its bits.
enum { NUMBER_READ = 38 };

// Kind 24 divides a shortage among the children of a stack. A case gives the
// count of children, the shortage, and for each child three words: its size,
// its minimum and its factor. The file then gives the shortage the Rust says is
// left and the three words of every child afterwards.
enum { SHRINK = 24 };

// Kind 35 uses the same records for growth: maximum instead of minimum,
// available room instead of shortage, and unused room in the result.
enum { GROW = 35 };

// Kind 25 is the arithmetic of the springs, including construction. A case
// gives seven numbers and two words of result. The words lent hold the largest
// word before the call.
enum { SPRING = 25 };
static const char *spring_functions[] = {"inuit-spring-sqrt", "inuit-spring-decay", "inuit-spring-sin-cos",
                                         "inuit-spring-basis", "inuit-spring-value",
                                         "inuit-spring-physical", "inuit-spring-duration", "inuit-spring-sample"};

// A flag of 1 passes a null output. For kind 6, 2 passes a null request,
// 4 a null report, 8 null text and 16 null text to insert. A flag of 32 names
// the text and the inserted text as two spans of 2 GiB at an address far above
// the memory of the guest, where nothing is mapped.
typedef struct {
    uint32_t op, extend, caret, anchor, len, inserted_len, room, flags;
} Case;
typedef struct {
    int64_t returned;
    Word first, second;
} Result;

static int64_t call(void *fn, uint32_t kind, Case c, Bytes text, Bytes inserted,
                    uint8_t *out, Word *first, Word *second) {
    if (c.flags & 1) out = NULL;
    switch (kind) {
    case 0:
        return ((Insert *)fn)(text, c.len, c.caret, c.anchor, inserted, c.inserted_len,
                              out, c.room, first, second);
    case 1:
    case 2:
        return ((Delete *)fn)(text, c.len, c.caret, c.anchor, out, c.room, first, second);
    case 3:
        return ((Move *)fn)(text, c.len, c.caret, c.anchor, c.op, c.extend, first, second);
    case 4:
        return ((Select *)fn)(text, c.len, c.caret, c.anchor, first, second);
    case 5:
        return ((Boundary *)fn)(text, c.len, c.caret);
    case 6: {
        int huge = c.flags & 32;
        Bytes nothing = (Bytes)0x400000000000;
        Request request = {c.flags & 8 ? NULL : huge ? nothing : text, huge ? 0x80000000u : c.len, c.caret, c.anchor, c.op,
                           c.flags & 16 ? NULL : huge ? nothing : inserted, huge ? 0x80000000u : c.inserted_len, c.extend, out, c.room};
        Word report[2] = {0};
        uint32_t code = ((Entry *)fn)(c.flags & 2 ? NULL : &request, c.flags & 4 ? NULL : report);
        *first = report[0];
        *second = report[1];
        return code;
    }
    default: fail("unknown kind");
    }
}

// A case of kind 7. The string is read at `at` of the document, in an arena of
// `room` bytes that holds the same bytes as the file gives, after `before_count`
// blocks of `before_len` bytes, aligned to `before_align`, are taken from it.
// The last two words of the header are 0.
typedef struct {
    uint32_t at, source_len, room, before_count, before_len, before_align, reserved, reserved2;
} JsonCase;
_Static_assert(sizeof(JsonCase) == 32, "guest json case layout");

// What the call must give. `base` says where the string lies: 0 nowhere, with
// a size in `length`; 1 in the document at `offset`; 2 in the arena at `offset`;
// 3 nothing written to `out` at all.
typedef struct {
    int64_t returned;
    Word base, offset, length, after, used;
} JsonResult;
_Static_assert(sizeof(JsonResult) == 48, "guest json result layout");

// Runs the cases of kind 7 and returns 1 when any of them differs. The arena is
// a block of `room` bytes, as malloc aligns it, under the three words that
// inuit-scratch-start sets up.
static int json_cases(Span object, Span cases, uint32_t count) {
    ScratchStart *start = (ScratchStart *)load(object, "inuit-scratch-start");
    ScratchAlloc *alloc = (ScratchAlloc *)load(object, "inuit-scratch-alloc");
    JsonString *string = (JsonString *)load(object, functions[JSON]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        JsonCase c;
        JsonResult expected;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        Bytes source = take(&cases, c.source_len);
        Bytes before = take(&cases, c.room);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        Bytes after = take(&cases, c.room);
        uint8_t *block = malloc(c.room ? c.room : 1);
        if (!block) fail("cannot allocate the arena");
        if (c.room) memcpy(block, before, c.room);
        Word arena[3];
        start(arena, block, c.room);
        for (uint32_t taken = 0; taken < c.before_count; ++taken) {
            Word needed = 0;
            if (!alloc(arena, c.before_len, c.before_align, &needed)) {
                char message[160];
                snprintf(message, sizeof message, "inuit-json-string case %u: an arena of %u bytes lacks "
                         "block %u of %u that the Rust took", i + 1, c.room, taken + 1, c.before_count);
                fail(message);
            }
        }
        Word out[2] = {UINT64_MAX, UINT64_MAX}, named = UINT64_MAX;
        Word returned = string(source, c.source_len, c.at, arena, &named, out);
        Word used = arena[2] - arena[0];
        int same = returned == (Word)expected.returned && named == expected.after && used == expected.used;
        switch (expected.base) {
        case 0: same = same && out[0] == 0 && out[1] == expected.length; break;
        case 1: same = same && out[0] == (Word)source + expected.offset && out[1] == expected.length; break;
        case 2: same = same && out[0] == (Word)block + expected.offset && out[1] == expected.length; break;
        case 3: same = same && out[0] == UINT64_MAX && out[1] == UINT64_MAX; break;
        default: fail("a case of kind 7 gives a base that is not 0 to 3");
        }
        size_t at = 0;
        while (at < c.room && block[at] == after[at]) ++at;
        if (!same || at != c.room) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (at %u, source_len %u, room %u, before %u of %u aligned %u): "
                        "got (%" PRIu64 ", out %" PRIu64 " and %" PRIu64 ", after %" PRIu64 ", used %" PRIu64 "), "
                        "expected (%" PRId64 ", base %" PRIu64 " offset %" PRIu64 " length %" PRIu64 ", "
                        "after %" PRIu64 ", used %" PRIu64 ")\n",
                        functions[JSON], i + 1, c.at, c.source_len, c.room, c.before_count, c.before_len,
                        c.before_align, returned, out[0], out[1], named, used, expected.returned,
                        expected.base, expected.offset, expected.length, expected.after, expected.used);
                if (at < c.room) fprintf(stderr, "arena[%zu] was %02x, expected %02x\n", at, block[at], after[at]);
            }
        }
        free(block);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, JSON, differed);
    return differed ? 1 : 0;
}

// How many bytes a case of kind 8 lends, which is more than any name is long.
enum { LENT = 24 };

// A case of kind 8. The function that `modifier` names, 0 for inuit-key-place
// and 1 for inuit-key-modifier, writes the name of the key `code` into memory
// of `room` bytes. The last word of the header is 0.
typedef struct {
    uint32_t modifier, code, room, reserved;
} KeyCase;
_Static_assert(sizeof(KeyCase) == 16, "guest key case layout");

// Runs the cases of kind 8 and returns 1 when any of them differs. Every case
// lends `LENT` bytes that hold 0xa5 before the call.
static int key_cases(Span object, Span cases, uint32_t count) {
    KeyName *place = (KeyName *)load(object, key_functions[0]);
    KeyName *modifier = (KeyName *)load(object, key_functions[1]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        KeyCase c;
        int64_t expected;
        uint8_t after[LENT];
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        memcpy(after, take(&cases, sizeof after), sizeof after);
        if (c.modifier > 1) fail("a case of kind 8 names a modifier that is not 0 or 1");
        uint8_t out[LENT];
        memset(out, 0xa5, sizeof out);
        size_t returned = c.modifier ? modifier(c.code, out, c.room) : place(c.code, out, c.room);
        size_t at = 0;
        while (at < LENT && out[at] == after[at]) ++at;
        if ((int64_t)returned != expected || at < LENT) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (modifier %u, code %u, room %u): got %zu, expected %" PRId64 "\n",
                        key_functions[c.modifier], i + 1, c.modifier, c.code, c.room, returned, expected);
                if (at < LENT) fprintf(stderr, "out[%zu] was %02x, expected %02x\n", at, out[at], after[at]);
            }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, KEYS, differed);
    return differed ? 1 : 0;
}

// A case of kind 9. The `len` bytes of text are read as one step of a binding
// and then checked as a path. The last three words of the header are 0.
typedef struct {
    uint32_t len, reserved, reserved2, reserved3;
} BindingCase;
_Static_assert(sizeof(BindingCase) == 16, "guest binding case layout");

// What the two calls must give: the kind of the step, the length of its name,
// its position and whether the text is a plain path. A word of UINT64_MAX is
// one that nothing was written to.
typedef struct {
    int64_t kind;
    Word name, position, path;
} BindingResult;
_Static_assert(sizeof(BindingResult) == 32, "guest binding result layout");

// Prints a text in a readable form: between quotes, with a backslash before a
// quote, a backslash and the three controls of whitespace, as \xNN for the other
// controls and as the bytes they are otherwise. The first 128 bytes are shown.
static void show_text(Bytes text, size_t len) {
    fputc('"', stderr);
    for (size_t at = 0; at < len && at < 128; ++at) {
        uint8_t byte = text[at];
        switch (byte) {
        case '"': fputs("\\\"", stderr); break;
        case '\\': fputs("\\\\", stderr); break;
        case '\n': fputs("\\n", stderr); break;
        case '\r': fputs("\\r", stderr); break;
        case '\t': fputs("\\t", stderr); break;
        default:
            if (byte < 0x20) fprintf(stderr, "\\x%02x", byte);
            else fputc(byte, stderr);
        }
    }
    if (len > 128) fputs("...", stderr);
    fputc('"', stderr);
}

// Runs the cases of kind 9 and returns 1 when any of them differs. The two
// words lent to the reading of a step hold SIZE_MAX before the call, which
// is what the file gives for a word that nothing was written to.
static int binding_cases(Span object, Span cases, uint32_t count) {
    ParseStep *step = (ParseStep *)load(object, binding_functions[0]);
    IsPath *path = (IsPath *)load(object, binding_functions[1]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        BindingCase c;
        BindingResult expected;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        Bytes text = take(&cases, c.len);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        size_t name = SIZE_MAX, position = SIZE_MAX;
        size_t kind = step(text, c.len, &name, &position);
        size_t plain = path(text, c.len);
        if ((int64_t)kind != expected.kind || name != expected.name ||
            position != expected.position || plain != expected.path) {
            if (++differed == 1) {
                fprintf(stderr, "%s and %s case %u (len %u, text ", binding_functions[0], binding_functions[1],
                        i + 1, c.len);
                show_text(text, c.len);
                fprintf(stderr, "): got (kind %zu, name %zu, position %zu, path %zu), "
                        "expected (kind %" PRId64 ", name %" PRIu64 ", position %" PRIu64 ", path %" PRIu64 ")\n",
                        kind, name, position, plain, expected.kind, expected.name, expected.position,
                        expected.path);
            }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, BINDING, differed);
    BindingHole *hole = (BindingHole *)load(object, "inuit-binding-hole");
    typedef size_t ListSource(Bytes, size_t, Bytes);
    ListSource *source = (ListSource *)load(object, "inuit-binding-list-source");
    typedef size_t LoopSource(Bytes, size_t, Bytes, Bytes, Bytes, size_t *);
    LoopSource *loop = (LoopSource *)load(object, "inuit-binding-loop");
    const uint8_t chain[] = "rows.enumerate()\xe3\x80\x80. iter().iter()";
    const uint8_t method[] = "iter()";
    const uint8_t enumerate[] = "enumerate()";
    const uint8_t unwrap[] = "unwrap_or_default()";
    for (size_t n = 0; n <= sizeof chain - 1; ++n) {
        if (n > 16 && n < 19) continue; // Interior of U+3000.
        size_t expected = n == sizeof chain - 1 || n == sizeof chain - 8 ? 16 : n;
        if (source(chain, n, method) != expected) fail("wrong list source");
        size_t pairs = SIZE_MAX;
        if (loop(chain, n, method, enumerate, unwrap, &pairs) != (expected == 16 ? 4 : expected) ||
            pairs != (expected == 16)) fail("wrong enumeration source");
    }
    const uint8_t nested[] = "rows.lines().unwrap_or_default().enumerate().iter().enumerate().unwrap_or_default()";
    size_t depth = 0;
    if (loop(nested, sizeof nested - 1, method, enumerate, unwrap, &depth) != 12 || depth != 2)
        fail("enumeration crossed a derived list");
    typedef size_t BindingValues(Bytes, size_t, size_t);
    BindingValues *values = (BindingValues *)load(object, "inuit-binding-values");
    // Stop before the next dot, even when its suffix is not a value step.
    // Slide the length through leading zeros, digits and separators at each depth.
    const uint8_t value_chain[] = "001.01.1.tail";
    const size_t value_ends[] = {0, 3, 6, 8};
    for (size_t n = 0; n < sizeof value_chain; ++n) {
        for (size_t pairs = 0; pairs <= 4; ++pairs) {
            size_t expected = pairs < 4 && n >= value_ends[pairs] ? value_ends[pairs] : SIZE_MAX;
            if (values(value_chain, n, pairs) != expected) fail("wrong binding values truncation");
        }
    }
    const struct {
        const char *text;
        size_t len, pairs, expected;
    } value_cases[] = {
        {"junk", 4, 0, 0},
        {"1", 1, 1, 1},
        {"1.", 2, 1, 1},
        {"1.1", 3, 2, 3},
        {"1.1.", 4, 2, 3},
        {"", 0, 1, SIZE_MAX},
        {".1", 2, 1, SIZE_MAX},
        {"0", 1, 1, SIZE_MAX},
        {"2", 1, 1, SIZE_MAX},
        {"10", 2, 1, SIZE_MAX},
        {"1x.1", 4, 1, SIZE_MAX},
        {"1\0.1", 4, 1, SIZE_MAX},
        {"1.", 2, 2, SIZE_MAX},
        {"1..1", 4, 2, SIZE_MAX},
        {"1.0", 3, 2, SIZE_MAX},
        {"1.2", 3, 2, SIZE_MAX},
        {"1.10", 4, 2, SIZE_MAX},
        {"1.1x", 4, 2, SIZE_MAX},
        {"1.1.", 4, 3, SIZE_MAX},
    };
    for (size_t i = 0; i < sizeof value_cases / sizeof value_cases[0]; ++i) {
        if (values((Bytes)value_cases[i].text, value_cases[i].len, value_cases[i].pairs) !=
            value_cases[i].expected) fail("wrong binding values");
    }
    // Slide both ends across a stray close, a zero, adjacent holes and an unmatched open.
    const uint8_t action[] = "}\0{one}{}{two}tail{";
    for (size_t start = 0; start < sizeof action; ++start) {
        for (size_t len = 0; len < sizeof action - start; ++len) {
            Bytes text = action + start;
            size_t open = 0, end = SIZE_MAX;
            while (open < len && text[open] != '{') ++open;
            if (open < len) {
                end = open + 1;
                while (end < len && text[end] != '}') ++end;
            }
            size_t got = SIZE_MAX;
            if (hole(text, len, &got) != open || got != end) fail("wrong action hole");
        }
    }
    // Run the linked comparison after moving the image. Both tails contain
    // embedded zeros, and the first differing byte can have either sign.
    BindingCompare *replacement = (BindingCompare *)load(object, "inuit-binding-replacement");
    uint8_t suffix[257] = {'"'}, data[260] = {'c', 'a', 't', '"'};
    for (size_t len = 1; len <= sizeof suffix; ++len) {
        if (replacement(suffix, len, data, len + 3) != 3) fail("equal binding suffix");
        data[len + 2] ^= 0x80;
        if (replacement(suffix, len, data, len + 3)) fail("changed new suffix");
        data[len + 2] ^= 0x80;
        suffix[len - 1] ^= 0x80;
        if (replacement(suffix, len, data, len + 3)) fail("changed old suffix");
        suffix[len - 1] ^= 0x80;
    }
    printf("%u binding suffix comparisons matched.\n", (unsigned)(3 * sizeof suffix));
    // Crossing the last Unicode scalar must fail before offsets move.
    uint8_t scalar[] = {0xf4, 0x8f, 0xbf, 0xbf, '"'};
    if (replacement(suffix, 1, scalar, sizeof scalar) != 4) fail("valid binding scalar");
    scalar[1] = 0x90;
    if (replacement(suffix, 1, scalar, sizeof scalar)) fail("invalid binding scalar");
    BindingCompare *prefix = (BindingCompare *)load(object, "inuit-binding-prefix");
    uint8_t old[1025] = {0}, changed[1026] = {0};
    for (size_t i = 0; i < sizeof old; ++i) {
        changed[i + 1] = 1;
        if (prefix(old, sizeof old, changed + 1, sizeof old) != i) fail("wrong binding offset");
        if (prefix(old, i, changed + 1, sizeof old) != i) fail("short old binding");
        if (prefix(old, sizeof old, changed + 1, i) != i) fail("short new binding");
        changed[i + 1] = 0;
    }
    printf("%u binding prefix comparisons matched.\n", (unsigned)(3 * sizeof old));
    typedef Word Candidate(Bytes, size_t, size_t);
    Candidate *candidate = (Candidate *)load(object, "inuit-binding-candidate");
    const uint8_t sample[] = "{\"\xc3\xa9\":\"\xc3\xa0\",\"k\" \t:0}";
    size_t len = sizeof sample - 1;
    if (candidate(sample, len, 3) || !candidate(sample, len, 8) || !candidate(sample, len, 9)
        || candidate(sample, len, 12) || candidate(sample, len, len) || candidate(sample, len, SIZE_MAX))
        fail("wrong object edit candidate");
    // A leading literal, two uses of the same id and a later label.
    typedef int64_t Edit(Bytes, size_t, Bytes, size_t, Word *, size_t);
    typedef Word HasKey(Bytes, size_t, const Word *, size_t);
    Edit *edit = (Edit *)load(object, "inuit-binding-edit");
    HasKey *has_key = (HasKey *)load(object, "inuit-binding-has-key");
    const uint8_t a[] = "{\"id\":\"a\",\"label\":\"X\"}";
    const uint8_t b[] = "{\"id\":\"abc\",\"label\":\"X\"}";
    const uint8_t c[] = "{\"id\":\"abc\",\"label\":\"Y\"}";
    const uint8_t k[] = "{\"key\":\"b\"}";
    Word pairs[] = {0, 0, 7, 1, 7, 1, 19, 1}, key[] = {8, 1}, bad[] = {UINT64_MAX, 1, 99, 1};
    if (!has_key(a, sizeof a - 1, pairs, 4) || !has_key(k, sizeof k - 1, key, 1)
        || has_key(a, sizeof a - 1, pairs + 6, 1) || has_key(a, sizeof a - 1, bad, 2)) fail("bound row key");
    if (edit(a, sizeof a - 1, c, sizeof c - 1, pairs, 4) || pairs[3] != 1 || pairs[6] != 19) fail("multiple edits");
    if (edit(a, sizeof a - 1, b, sizeof b - 1, pairs, 4) != -2 || pairs[3] != 3 || pairs[5] != 3 || pairs[6] != 21) fail("id edit");
    if (edit(b, sizeof b - 1, c, sizeof c - 1, pairs, 4) != 4) fail("label edit");
    return differed ? 1 : 0;
}

// A case of kind 10. The header names the call and what it takes: `a` and `b`
// are its two numbers, bit 0 of `flags` says whether an unnamed node is in a
// loop and bit 1 whether it is the only child of the body. Then come `pieces`
// pieces of text, each as its length and its bytes.
typedef struct {
    Word call, before, room, pieces, a, b, flags;
} AddressCase;
_Static_assert(sizeof(AddressCase) == 56, "guest address case layout");

// What the call must give: 0 for a text or 3 when the arena has not the room,
// where the text lies in the arena, its length or the size needed, and the
// bytes handed out when it has returned.
typedef struct {
    int64_t status;
    Word place, length, used;
} AddressResult;
_Static_assert(sizeof(AddressResult) == 32, "guest address result layout");

// Runs the cases of kind 10 and returns 1 when any of them differs. The arena is
// a block of `room` bytes, as malloc aligns it, filled with 0xa5, under three
// words that the harness sets up itself: its first byte, the byte after its
// last, and the first byte not handed out yet, `before` bytes into the block.
static int address_cases(Span object, Span cases, uint32_t count) {
    AddressDecimal *decimal = (AddressDecimal *)load(object, address_functions[0]);
    AddressConcat *concat = (AddressConcat *)load(object, address_functions[1]);
    AddressItem *item = (AddressItem *)load(object, address_functions[2]);
    AddressUnnamed *unnamed = (AddressUnnamed *)load(object, address_functions[3]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        AddressCase c;
        AddressResult expected;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        if (c.call > 3) fail("a case of kind 10 names a call that is above 3");
        // Each piece is two words: its address and its length. A piece that
        // would reach past the end of the file fails in `take`.
        size_t pairs_size = (c.pieces ? 2 * c.pieces : 1) * sizeof(size_t);
        size_t *pairs = malloc(pairs_size);
        if (!pairs) fail("cannot allocate the pieces");
        Bytes list = NULL;
        size_t list_len = 0;
        for (Word p = 0; p < c.pieces; ++p) {
            size_t len;
            memcpy(&len, take(&cases, sizeof len), sizeof len);
            Bytes text = take(&cases, len);
            pairs[2 * p] = (size_t)text;
            pairs[2 * p + 1] = len;
            if (p == 0) {
                list = text;
                list_len = len;
            }
        }
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        Bytes after = take(&cases, c.room);
        uint8_t *block = malloc(c.room ? c.room : 1);
        if (!block) fail("cannot allocate the arena");
        memset(block, 0xa5, c.room ? c.room : 1);
        size_t arena[3] = {(size_t)block, (size_t)block + c.room, (size_t)block + c.before};
        size_t out[2] = {UINT64_MAX, UINT64_MAX};
        size_t status;
        switch (c.call) {
        case 0: status = decimal(arena, c.a, out); break;
        case 1: status = concat(arena, pairs, c.pieces, out); break;
        case 2: status = item(arena, list, list_len, c.a, out); break;
        default: {
            // Outside a loop an unnamed node has no list.
            int turned = c.flags & 1, alone = (c.flags >> 1) & 1;
            status = unnamed(arena, c.a, turned, turned ? list : NULL, turned ? list_len : 0, c.b,
                             alone, out);
        }
        }
        size_t used = arena[2] - arena[0];
        size_t place = expected.status == 0 ? (size_t)block + expected.place : 0;
        size_t at = 0;
        while (at < c.room && block[at] == after[at]) ++at;
        if (status != (size_t)expected.status || out[0] != place || out[1] != expected.length ||
            used != expected.used || at < c.room) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (call %" PRIu64 ", before %" PRIu64 ", room %" PRIu64
                        ", pieces %" PRIu64 ", a %" PRIu64 ", b %" PRIu64 ", flags %" PRIu64 "): "
                        "got (%zu, out %zu and %zu, used %zu), "
                        "expected (%" PRId64 ", place %" PRIu64 ", length %" PRIu64 ", used %" PRIu64 ")\n",
                        address_functions[c.call], i + 1, c.call, c.before, c.room, c.pieces, c.a,
                        c.b, c.flags, status, out[0], out[1], used, expected.status, expected.place,
                        expected.length, expected.used);
                if (at < c.room) fprintf(stderr, "arena[%zu] was %02x, expected %02x\n", at, block[at], after[at]);
            }
        }
        free(pairs);
        free(block);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, ADDRESS, differed);
    return differed ? 1 : 0;
}

// A case of kind 11. `which` names the call: 0 for inuit-mask-text, which writes
// the hidden text of the `len` bytes of text into an arena of `room` bytes, and
// 1 for inuit-mask-caret, which places a caret and an anchor among the bullets
// of the text, and a range being composed when `marked` is 1. The numbers a
// call does not take are 0.
typedef struct {
    Word which, room, len, caret, anchor, marked, start, end;
} MaskCase;
_Static_assert(sizeof(MaskCase) == 64, "guest mask case layout");

// What the call must give: 0 or 3, where the text lies in the arena, its length
// or the size needed, and the bytes handed out. Then what the four words lent
// to the call must hold, a word of UINT64_MAX being one that nothing was
// written to.
typedef struct {
    int64_t status;
    Word place, length, used;
    Word words[4];
} MaskResult;
_Static_assert(sizeof(MaskResult) == 64, "guest mask result layout");

// Runs the cases of kind 11 and returns 1 when any of them differs. The four
// words lent to a call hold UINT64_MAX before it. An arena is a block of `room`
// bytes, as malloc aligns it, filled with 0xa5, under three words that the
// harness sets up itself: its first byte, the byte after its last, and its
// first byte, since nothing was handed out before the call.
static int mask_cases(Span object, Span cases, uint32_t count) {
    MaskText *mask_text = (MaskText *)load(object, mask_functions[0]);
    MaskCaret *mask_caret = (MaskCaret *)load(object, mask_functions[1]);
    size_t (*source_byte)(Bytes, size_t, size_t) = load(object, "inuit-mask-source");
    static const uint8_t mixed[] = "abcdé😀文efgh";
    static const size_t offsets[] = {0, 1, 2, 3, 4, 6, 6, 10, 13, 14, 15, 16, 17};
    for (size_t i = 0; i < sizeof offsets / sizeof *offsets; ++i)
        if (source_byte(mixed, sizeof mixed - 1, i) != offsets[i]) fail("UTF-16 keyboard offset");
    if (source_byte(mixed, sizeof mixed - 1, SIZE_MAX) != sizeof mixed - 1) fail("oversized keyboard offset");
    uint8_t boundary[72];
    memset(boundary, 'a', 63);
    memcpy(boundary + 63, "😀文é", 9);
    if (source_byte(boundary, sizeof boundary, 64) != 63 || source_byte(boundary, sizeof boundary, 66) != 70)
        fail("keyboard offset across UTF-8 block boundary");
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        MaskCase c;
        MaskResult expected;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        Bytes source = take(&cases, c.len);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        Bytes after = take(&cases, c.room);
        if (c.which > 1) fail("a case of kind 11 names a call that is above 1");
        size_t out[4] = {UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX};
        size_t status = 0, used = 0, at = 0;
        uint8_t *block = NULL;
        int same;
        if (c.which == 0) {
            block = malloc(c.room ? c.room : 1);
            if (!block) fail("cannot allocate the arena");
            memset(block, 0xa5, c.room ? c.room : 1);
            size_t arena[3] = {(size_t)block, (size_t)block + c.room, (size_t)block};
            status = mask_text(arena, source, c.len, out);
            used = arena[2] - arena[0];
            size_t place = expected.status == 0 ? (size_t)block + expected.place : 0;
            while (at < c.room && block[at] == after[at]) ++at;
            // Only the two words of the address and the length are written.
            same = status == (size_t)expected.status && out[0] == place &&
                   out[1] == expected.length && out[2] == UINT64_MAX && out[3] == UINT64_MAX &&
                   used == expected.used && at == c.room;
        } else {
            if (expected.place || expected.length || expected.used)
                fail("a case of kind 11 for a caret gives a place, a length or bytes handed out that are not 0");
            status = mask_caret(source, c.len, c.caret, c.anchor, c.marked, c.start, c.end, out);
            same = status == 0 && out[0] == expected.words[0] && out[1] == expected.words[1] &&
                   out[2] == expected.words[2] && out[3] == expected.words[3];
        }
        if (!same) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (which %" PRIu64 ", room %" PRIu64 ", len %" PRIu64
                        ", caret %" PRIu64 ", anchor %" PRIu64 ", marked %" PRIu64 ", start %" PRIu64
                        ", end %" PRIu64 ", text ",
                        mask_functions[c.which], i + 1, c.which, c.room, c.len, c.caret, c.anchor,
                        c.marked, c.start, c.end);
                show_text(source, c.len);
                fprintf(stderr, "): got (%zu, out %zu, %zu, %zu and %zu, used %zu), expected (%" PRId64
                        ", place %" PRIu64 ", length %" PRIu64 ", used %" PRIu64 ", words %" PRIu64
                        ", %" PRIu64 ", %" PRIu64 " and %" PRIu64 ")\n",
                        status, out[0], out[1], out[2], out[3], used, expected.status, expected.place,
                        expected.length, expected.used, expected.words[0], expected.words[1],
                        expected.words[2], expected.words[3]);
                if (at < c.room) fprintf(stderr, "arena[%zu] was %02x, expected %02x\n", at, block[at], after[at]);
            }
        }
        free(block);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, MASK, differed);
    return differed ? 1 : 0;
}

// A case of kind 12 is one step of one list. An item is of `size` bytes, each
// aligned to `align`. When `opens` is 1 the step opens a list with room for
// `count` items in an arena of `room` bytes of which `before` bytes were handed
// out; otherwise it pushes the item of `value_len` bytes into the open list.
typedef struct {
    Word size, align, before, room, opens, count, status, needed, used, value_len;
} ListCase;
_Static_assert(sizeof(ListCase) == 80, "guest list case layout");

// What the five words of the list must hold after the step: the block, named by
// its offset from the first byte of the arena, the room for items, the number
// of items, the size of one item and its alignment. A word of UINT64_MAX is one
// that nothing was written to.
typedef struct {
    Word words[5];
} ListWords;
_Static_assert(sizeof(ListWords) == 40, "guest list words layout");

// The largest arena a case of kind 12 lends. The harness keeps one block of
// this size, aligned to 64 bytes, for the whole run and lends the first `room`
// bytes of it to each list. The Rust's cases are read over a block aligned the
// same way, so an arena starts on every alignment an item has on both sides.
enum { LARGEST_ARENA = 4096 };

// Runs the cases of kind 12 and returns 1 when any of them differs. The steps of
// one list come one after another: an opening fills the `room` bytes lent of
// the block with 0xa5 and sets three words up over them itself, and a push goes
// on in the arena and the list that are open.
static int list_cases(Span object, Span cases, uint32_t count) {
    ListOpen *open = (ListOpen *)load(object, list_functions[0]);
    ListPush *push = (ListPush *)load(object, list_functions[1]);
    uint32_t differed = 0;
    uint8_t *block = NULL;
    if (posix_memalign((void **)&block, 64, LARGEST_ARENA)) fail("cannot allocate the arena");
    size_t room = 0, arena[3] = {0, 0, 0};
    size_t list[5] = {UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX};
    int open_list = 0;
    for (uint32_t i = 0; i < count; ++i) {
        ListCase c;
        ListWords expected;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        if (c.size > 64) fail("a case of kind 12 gives a size of an item that is above 64");
        if (c.value_len != 0 && c.value_len != c.size)
            fail("a case of kind 12 pushes an item whose length is neither 0 nor the size of an item");
        if (c.room > LARGEST_ARENA) fail("a case of kind 12 lends an arena larger than the block the harness keeps");
        Bytes value = take(&cases, c.value_len);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        Bytes after = take(&cases, c.room);
        if (c.opens == 1) {
            memset(block, 0xa5, c.room ? c.room : 1);
            room = c.room;
            arena[0] = (size_t)block;
            arena[1] = (size_t)block + room;
            arena[2] = (size_t)block + c.before;
            for (int w = 0; w < 5; ++w) list[w] = UINT64_MAX;
            open_list = 0;
        } else if (!open_list) {
            fail("a case of kind 12 pushes into a list that was not opened");
        } else if (c.room != room) {
            fail("a case of kind 12 pushes in an arena of another size than the one the list was opened in");
        }
        size_t needed = UINT64_MAX;
        size_t status = c.opens == 1 ? open(arena, list, c.count, c.size, c.align, &needed)
                                     : push(arena, list, value, &needed);
        if (status == 0 && c.opens == 1) open_list = 1;
        size_t used = arena[2] - arena[0];
        // The first word names the block by its offset from the first byte of
        // the arena, except for an item of no bytes, which has no block to
        // place, and for a list that was not opened, whose words were not
        // written.
        size_t first = list[0];
        if (expected.words[0] != UINT64_MAX) first = c.size > 0 ? list[0] - (size_t)block : 0;
        int same = status == (size_t)c.status && list[1] == expected.words[1] &&
                   list[2] == expected.words[2] && list[3] == expected.words[3] &&
                   list[4] == expected.words[4] && first == expected.words[0] &&
                   used == c.used;
        if (status == 3) same = same && needed == c.needed;
        size_t at = 0;
        while (at < room && block[at] == after[at]) ++at;
        if (!same || at < room) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (size %" PRIu64 ", align %" PRIu64 ", before %" PRIu64
                        ", room %" PRIu64 ", opens %" PRIu64 ", count %" PRIu64 ", value_len %" PRIu64
                        "): got (%zu, needed %zu, list %zu, %zu, %zu, %zu, %zu, used %zu), "
                        "expected (%" PRId64 ", %" PRIu64 ", %" PRIu64 ", %" PRIu64 ", %" PRIu64
                        ", %" PRIu64 ", %" PRIu64 ", used %" PRIu64 ")\n",
                        list_functions[c.opens == 1 ? 0 : 1], i + 1, c.size, c.align, c.before, c.room,
                        c.opens, c.count, c.value_len, status, needed, first, list[1], list[2], list[3],
                        list[4], used, c.status, c.needed, expected.words[0], expected.words[1],
                        expected.words[2], expected.words[3], expected.words[4], c.used);
                if (at < room) fprintf(stderr, "arena[%zu] was %02x, expected %02x\n", at, block[at], after[at]);
            }
        }
    }
    free(block);
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, LIST, differed);
    return differed ? 1 : 0;
}

// A case of kind 13. `ask` names one of the four functions, which takes the bits
// of a number of 64 bits in `input` and gives the bits of its result. The other
// seven bytes of the header are 0.
typedef struct {
    uint8_t ask, reserved[7];
    Word input, expected;
} FloatCase;
_Static_assert(sizeof(FloatCase) == 24, "guest float case layout");

// Runs the cases of kind 13 and returns 1 when any of them differs. Nothing is
// lent: every call takes and returns the bits of a number.
static int float_cases(Span object, Span cases, uint32_t count) {
    FloatBits *asked[4];
    for (int ask = 0; ask < 4; ++ask) asked[ask] = (FloatBits *)load(object, float_functions[ask]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        FloatCase c;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        if (c.ask > 3) fail("a case of kind 13 names a function that is above 3");
        Word got = asked[c.ask](c.input);
        if (got != c.expected) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u: the bits %016" PRIx64 " in, got %016" PRIx64
                        ", expected %016" PRIx64 "\n",
                        float_functions[c.ask], i + 1, c.input, got, c.expected);
            }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, FLOAT, differed);
    return differed ? 1 : 0;
}

// A case of kind 14. `ask` names one of the math functions, which take the 32
// bits of their numbers in the first of `inputs` and nothing in the others. The
// file then gives `count` results: one number or flag, or the flag of a meeting
// and the four words it writes, or the four words of a grown or projected rectangle. The
// other seven bytes of the header are 0.
typedef struct {
    uint8_t ask, reserved[7];
    Word inputs[8], count;
} MathCase;
_Static_assert(sizeof(MathCase) == 80, "guest math case layout");

// Runs the cases of kind 14 and returns 1 when any of them differs. The four words
// lent to calls that write a rectangle hold UINT64_MAX - 1 before the
// call, and must still hold it when two rectangles do not meet.
static int math_cases(Span object, Span cases, uint32_t count) {
    enum { calls = sizeof math_functions / sizeof math_functions[0] };
    void *asked[calls];
    for (int ask = 0; ask < calls; ++ask) asked[ask] = load(object, math_functions[ask]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        MathCase c;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        if (c.ask >= calls) fail("a case of kind 14 names an unknown call");
        if (c.count > 5) fail("a case of kind 14 gives more results than a call gives");
        Word expected[5] = {0, 0, 0, 0, 0};
        memcpy(expected, take(&cases, c.count * sizeof(Word)), c.count * sizeof(Word));
        // One result for a number or a flag, five when two rectangles meet and
        // four for a grown or projected rectangle.
        size_t gives = c.ask >= 10 ? 4 : c.ask == 9 && expected[0] == 1 ? 5 : 1;
        if (c.count != gives) fail("a case of kind 14 gives a count that is not what its call gives");
        const Word *in = c.inputs;
        Word words[4] = {UINT64_MAX - 1, UINT64_MAX - 1, UINT64_MAX - 1, UINT64_MAX - 1};
        Word got = 0;
        switch (c.ask) {
        case 0: got = ((Math3 *)asked[0])(in[0], in[1], in[2]); break;
        case 1:
        case 2:
        case 3:
        case 4: got = ((Math1 *)asked[c.ask])(in[0]); break;
        case 5:
        case 6:
        case 7: got = ((Math2 *)asked[c.ask])(in[0], in[1]); break;
        case 8: got = ((Math6 *)asked[8])(in[0], in[1], in[2], in[3], in[4], in[5]); break;
        case 9:
        case 11:
            got = ((MathMeet *)asked[c.ask])(in[0], in[1], in[2], in[3], in[4], in[5], in[6], in[7], words);
            break;
        default:
            got = ((MathInflate *)asked[10])(in[0], in[1], in[2], in[3], in[4], in[5], words);
            break;
        }
        int same = got == expected[0];
        if (c.ask == 9) {
            // The words are written only when the rectangles meet.
            for (int w = 0; w < 4; ++w) {
                same = same && words[w] == (got == 1 ? expected[w + 1] : UINT64_MAX - 1);
            }
        } else if (c.ask >= 10) {
            same = got == 0;
            for (int w = 0; w < 4; ++w) same = same && words[w] == expected[w];
        }
        if (!same) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (ask %u, inputs", math_functions[c.ask], i + 1, c.ask);
                for (int k = 0; k < 8; ++k) fprintf(stderr, " %016" PRIx64, in[k]);
                fprintf(stderr, "): got %016" PRIx64, got);
                if (c.ask >= 9) {
                    for (int w = 0; w < 4; ++w) fprintf(stderr, " %016" PRIx64, words[w]);
                }
                fprintf(stderr, ", expected");
                for (Word k = 0; k < c.count; ++k) fprintf(stderr, " %016" PRIx64, expected[k]);
                fputc('\n', stderr);
            }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, MATH, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 15 and returns 1 when any of them differs. A case gives
// how many records and how many starts there are, the sixteen words of 32 bits
// of every record and every start before the call, then how many records the
// Rust leaves, the words of every record and every start after the call. The
// records that are left are the first ones, and those beyond them keep the mark
// of a hidden draw, so every record is compared and not only those left.
static int hidden_cases(Span object, Span cases, uint32_t count) {
    Hidden *hide = load(object, functions[HIDDEN]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word records, runs, kept;
        memcpy(&records, take(&cases, sizeof records), sizeof records);
        memcpy(&runs, take(&cases, sizeof runs), sizeof runs);
        size_t words = records * 16;
        Bytes before = take(&cases, words * sizeof(uint32_t));
        Bytes starts_before = take(&cases, runs * sizeof(Word));
        memcpy(&kept, take(&cases, sizeof kept), sizeof kept);
        Bytes after = take(&cases, words * sizeof(uint32_t));
        Bytes starts_after = take(&cases, runs * sizeof(Word));
        uint32_t *out = malloc(words ? words * sizeof *out : sizeof *out);
        size_t *at = malloc(runs ? runs * sizeof *at : sizeof *at);
        if (!out || !at) fail("cannot allocate the records");
        memcpy(out, before, words * sizeof *out);
        memcpy(at, starts_before, runs * sizeof *at);
        size_t left = hide(out, records, at, runs);
        int same = left == kept && !memcmp(out, after, words * sizeof *out) &&
                   !memcmp(at, starts_after, runs * sizeof *at);
        if (!same && ++differed == 1) {
            fprintf(stderr, "inuit-scene-hidden case %u (%zu records, %zu runs): left %zu, expected %zu\n",
                    i + 1, (size_t)records, (size_t)runs, left, (size_t)kept);
        }
        free(out);
        free(at);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, HIDDEN, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 16 and returns 1 when any of them differs. A case
// gives the length of the text, the text in a block whose size is a multiple of
// eight bytes, and what the Rust gives: the 32 bits of the number or -1. The
// words of work beyond the 40 lent hold a mark before the call and must still
// hold it after.
static int decimal_cases(Span object, Span cases, uint32_t count) {
    Decimal *read = load(object, functions[DECIMAL]);
    const Word MARK = UINT64_C(0x5a5a5a5a5a5a5a5a);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word len, expected;
        memcpy(&len, take(&cases, sizeof len), sizeof len);
        size_t block = ((size_t)len + 7) & ~(size_t)7;
        Bytes text = take(&cases, block);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        uint8_t *copy = malloc(block ? block : 8);
        static Word work[64];
        if (!copy) fail("cannot allocate the text");
        memset(copy, 0, block ? block : 8);
        memcpy(copy, text, len);
        for (int w = 0; w < 64; ++w) work[w] = MARK;
        int64_t got = read(copy, len, work, 40);
        int same = got == (int64_t)expected;
        for (int w = 40; same && w < 64; ++w) same = work[w] == MARK;
        if (!same && ++differed == 1) {
            fprintf(stderr, "inuit-decimal-read case %u (%zu bytes): got %" PRId64 ", expected %" PRId64 "\n",
                    i + 1, (size_t)len, got, (int64_t)expected);
        }
        free(copy);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, DECIMAL, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 17 and returns 1 when any of them differs. A case
// gives the reader asked, the length of the class, the class in a block whose
// size is a multiple of eight bytes, and what the Rust gives: 1 and the two
// words written, or 0 and nothing. A width is one word, and the second stays as
// it was. The two words and the words of work beyond the 40 lent hold a mark
// before the call and must still hold it after, unless the reader writes them.
static int style_cases(Span object, Span cases, uint32_t count) {
    int64_t (*limit)(const uint8_t *, Word) = load(object, "inuit-style-line-limit");
    const uint8_t clamp[] = "_line-clamp-+2147483647";
    if (limit((const uint8_t *)"truncate", 8) != 0 ||
        limit(clamp + 1, sizeof clamp - 2) != INT32_MAX ||
        limit(clamp + 1, 12) != -1 ||
        limit((const uint8_t *)"line-clamp-2147483648", 21) != -1)
        fail("guest line limits disagree at the signed boundary");
    int64_t (*origin)(const uint8_t *, Word, Word *) = load(object, "inuit-style-origin");
    int64_t (*blur)(const uint8_t *, Word) = load(object, "inuit-style-blur");
    Word pivot[2];
    if (origin((const uint8_t *)"origin-bottom-left", 18, pivot) != 1 || pivot[0] || pivot[1] != 0x3f800000 ||
        origin((const uint8_t *)"origin-top-center", 17, pivot) != 0 ||
        blur((const uint8_t *)"blur-2xl", 8) != 40 || blur((const uint8_t *)"blur-none", 9) != 0 ||
        blur((const uint8_t *)"blur-mdx", 8) != -1)
        fail("guest group effects disagree");
    Style *asked[4];
    for (int ask = 0; ask < 4; ++ask) asked[ask] = load(object, style_functions[ask]);
    const Word MARK = UINT64_C(0xa5a5a5a5a5a5a5a5);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word reader, len, code, first, second;
        memcpy(&reader, take(&cases, sizeof reader), sizeof reader);
        memcpy(&len, take(&cases, sizeof len), sizeof len);
        size_t block = ((size_t)len + 7) & ~(size_t)7;
        Bytes text = take(&cases, block);
        memcpy(&code, take(&cases, sizeof code), sizeof code);
        memcpy(&first, take(&cases, sizeof first), sizeof first);
        memcpy(&second, take(&cases, sizeof second), sizeof second);
        if (reader > 3) fail("a case of kind 17 names a reader that is above 3");
        uint8_t *copy = malloc(block ? block : 8);
        static Word work[64], out[2];
        if (!copy) fail("cannot allocate the class");
        memset(copy, 0, block ? block : 8);
        memcpy(copy, text, len);
        for (int w = 0; w < 64; ++w) work[w] = MARK;
        out[0] = MARK;
        out[1] = MARK;
        int64_t got = asked[reader](copy, len, out, work, 40);
        size_t words = reader == 1 ? 1 : 2;
        int same = got == (int64_t)code;
        for (int w = 0; same && w < 2; ++w) {
            same = out[w] == (code == 1 && (size_t)w < words ? (w == 0 ? first : second) : MARK);
        }
        for (int w = 40; same && w < 64; ++w) same = work[w] == MARK;
        if (!same && ++differed == 1) {
            fprintf(stderr, "%s case %u (%zu bytes): got %" PRId64 " and %" PRIx64 " %" PRIx64
                    ", expected %" PRIx64 " and %" PRIx64 " %" PRIx64 "\n",
                    style_functions[reader], i + 1, (size_t)len, got, out[0], out[1],
                    (int64_t)code, first, second);
        }
        free(copy);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, STYLE, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 18 and returns 1 when any of them differs. A case
// gives the operation asked, the bits of two numbers and the bits of the result
// the Rust gives.
static int soft_cases(Span object, Span cases, uint32_t count) {
    Soft *asked[8];
    for (int ask = 0; ask < 6; ++ask) asked[ask] = load(object, soft_functions[ask]);
    asked[6] = load(object, soft_functions[6]);
    asked[7] = asked[6];
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word operation, left, right, expected;
        memcpy(&operation, take(&cases, sizeof operation), sizeof operation);
        memcpy(&left, take(&cases, sizeof left), sizeof left);
        memcpy(&right, take(&cases, sizeof right), sizeof right);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        if (operation > 7) fail("a case of kind 18 names an operation that is above 7");
        // The two last operations take the root of one of the numbers.
        Word got = operation == 6 ? asked[operation](left, left) : asked[operation](right, right);
        if (operation < 6) got = asked[operation](left, right);
        if (got != expected && ++differed == 1) {
            fprintf(stderr, "%s case %u (%" PRIx64 " and %" PRIx64 "): got %" PRIx64 ", expected %" PRIx64 "\n",
                    soft_functions[operation], i + 1, left, right, got, expected);
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SOFT, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 19 and returns 1 when any of them differs. A case
// gives the helper asked, its numbers as words, and what the Rust gives: a code
// of 1 and then the words written, or 0 and nothing. The words lent hold a mark
// before the call and must still hold it where nothing is written.
//
//   0 fixed      a kind and the bits of a number
//   1 sized      a kind, bits, whether a size is fixed and its bits, whether
//                there is a limit and its bits, and the bits of the content
//   2 along, 3 across   the bits of two sizes and an axis
//   4 width_of, 5 height_of   an axis and two constraints, each a kind and bits
//   6 limit_of   a kind and the bits of a number
//   7 gaps       a count
//   8 clipped    whether there is a clip, four words of clip and four of a
//                rectangle
//   9 gap        the length of a token and the token in a block whose size is
//                a multiple of eight bytes
//  10 stack      spacing, scale and one length per class, followed by the
//                padded class blocks in order. Returns a code and both gaps.
//  14 justify    room, used length and minimum gap as f32 bits, count and mode.
//                Returns the cursor and gap as f32 bits in two words.
//  15 cross      size kind and bits, stretch, presence and bits for each of
//                fixed and limit, margins. Returns status, constraint kind and bits.
//  16 align      width, height, axis, room, near and far margins, alignment.
//  17 grid space five totals, fixed, limit and wrap. Returns spare, ratio and extra.
//  19 font axis  f64 bits and slant flag. Returns sign-extended 16.16 or +2^31.
//  20 mark origin x, baseline, parent x/y, mark x/y and scale as f32 bits.
//                 Returns x and baseline as f32 bits in two words.
//  25 grid contribution: size, gap count, gap length, used, fractions flag, auto count.
static int layout_cases(Span object, Span cases, uint32_t count) {
    Word (*fixed)(Word, Word, Word *) = load(object, "inuit-layout-fixed");
    Sized *sized = load(object, "inuit-layout-sized");
    Word (*along)(Word, Word, Word) = load(object, "inuit-layout-along");
    Word (*across)(Word, Word, Word) = load(object, "inuit-layout-across");
    Word (*width_of)(Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-width-of");
    Word (*height_of)(Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-height-of");
    Word (*limit_of)(Word, Word, Word *) = load(object, "inuit-layout-limit-of");
    Count *gaps = load(object, "inuit-layout-gaps");
    Word (*caret_shift)(Word, Word, Word, Word, Word) = load(object, "inuit-layout-caret-shift");
    Word (*row_shift)(Word, Word, Word, Word, Word, Word) = load(object, "inuit-layout-row-shift");
    Word (*text_origin)(Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-text-origin");
    Word (*inline_row)(Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-inline-row");
    Word (*line_end)(Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-line-end");
    Word (*gap_rows)(const Word *, Word, Word, Word, Word, const Word *) = load(object, "inuit-layout-gap-rows");
    Word (*gap_script)(Word, Word, Word) = load(object, "inuit-layout-gap-script");
    Word (*child_room)(Word, Word, Word, Word, Word, Word, Word, Word) = load(object, "inuit-layout-child-room");
    Word (*balance)(Word, Word, Word, Word) = load(object, "inuit-layout-balance");
    Word (*extent)(Word, Word, Word) = load(object, "inuit-layout-extent");
    Word (*cross_extent)(Word, Word, Word, Word, Word) = load(object, "inuit-layout-cross-extent");
    Word (*main_extent)(Word, Word, Word, Word, Word) = load(object, "inuit-layout-main-extent");
    Word (*advance)(Word, Word, Word, Word, Word, Word, Word) = load(object, "inuit-layout-advance");
    Word (*outer)(Word, Word, Word) = load(object, "inuit-layout-outer");
    Word (*scroll_bounds)(Word, Word, Word, Word *) = load(object, "inuit-layout-scroll");
    Word (*overflows)(Word, Word) = load(object, "inuit-layout-overflows");
    Word (*inner_room)(Word, Word) = load(object, "inuit-layout-inner-room");
    Word (*box_size)(Word, Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-box");
    Word (*inset)(Word *, const Word *) = load(object, "inuit-layout-inset");
    Word (*stack_bounds)(Word, Word, Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-stack-bounds");
    Word (*wrap_room)(Word, Word, Word, Word) = load(object, "inuit-layout-wrap-room");
    Word (*font_axis)(Word, Word) = load(object, "inuit-layout-font-axis");
    Word (*hebrew_class)(Word) = load(object, "inuit-layout-hebrew-class");
    Word (*number_run)(const uint8_t *, Word, Word) = load(object, "inuit-layout-number-run");
    Word (*ink_count)(const uint8_t *, Word) = load(object, "inuit-layout-ink-count");
    Word (*free_mark)(Word, Word, Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-free-mark");
    Word (*mark_origin)(Word, Word, Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-mark-origin");
    Word (*justify)(Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-justify");
    Word (*cross)(Word, Word, Word, Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-cross");
    Word (*align_child)(Word, Word, Word, Word, Word, Word, Word) = load(object, "inuit-layout-align");
    Word (*clipped)(Word, const Word *, const Word *, Word *) = load(object, "inuit-layout-clipped");
    Word (*grid_lines)(Word, Word, Word, Word, Word *) = load(object, "inuit-layout-grid-lines");
    Word (*grid_flow)(Word, Word, Word, Word, Word *) = load(object, "inuit-layout-grid-flow");
    Word (*grid_rows)(int32_t *, Word, int64_t) = load(object, "inuit-layout-grid-rows");
    Word (*grid_place)(int32_t *, Word, int64_t, int64_t, Word *, int64_t *) = load(object, "inuit-layout-grid-place");
    Word (*grid_order)(const int32_t *, uint32_t *, Word, Word) = load(object, "inuit-layout-grid-order");
    int64_t (*grid_sparse)(int32_t *, Word, int64_t, int64_t, int64_t, int64_t) = load(object, "inuit-layout-grid-sparse");
    int64_t (*grid_expiry)(int32_t *, Word, int64_t, int64_t, int64_t, int64_t, Word *) = load(object, "inuit-layout-grid-expiry");
    Word (*grid_single)(Word, Word, Word) = load(object, "inuit-layout-grid-single");
    Word (*checkpoints)(uint32_t *, Word, Word, Word, Word) = load(object, "inuit-layout-grid-checkpoints");
    Word (*grid_advance)(Word, Word, Word) = load(object, "inuit-layout-grid-advance");
    Word (*grid_contribution)(Word, Word, Word, Word, Word, Word) = load(object, "inuit-layout-grid-contribution");
    Word (*grid_space)(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-grid-space");
    Style *gap_points = load(object, "inuit-style-gap-points");
    Word (*stack_gaps)(const Word *, Word, Word, Word, Word *, Word *, Word) = load(object, "inuit-style-stack-gaps");
    const Word MARK = UINT64_C(0xa5a5a5a5a5a5a5a5);
    uint32_t stacks = 0;
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word helper, words, results;
        memcpy(&helper, take(&cases, sizeof helper), sizeof helper);
        memcpy(&words, take(&cases, sizeof words), sizeof words);
        if (helper > 43 || words > 9) fail("a case of kind 19 names a helper or a count of words that is too large");
        if (helper == 43 && words != 3) fail("expected fit flag, optional fixed length and padded length");
        if (helper == 42 && words != 7) fail("expected width, height, axis, two margins, gap and cursor");
        if (helper == 41 && words != 5) fail("expected width, height, axis, margins and used length");
        if (helper == 40 && words != 5) fail("expected width, height, axis, margins and current cross extent");
        if (helper == 39 && words != 3) fail("expected measured length, gap and count");
        if (helper == 38 && words != 2) fail("expected outer length and inset");
        if (helper == 37 && words != 4) fail("expected four wrapping width arguments");
        if (helper == 36 && words != 7) fail("expected seven stack bounds arguments");
        if (helper == 35 && words != 8) fail("expected four padding and four border lengths");
        if (helper == 34 && words != 6) fail("expected two dimensions and four limits");
        if (helper == 33 && words != 2) fail("expected content and room");
        if (helper == 32 && words != 3) fail("expected three scroll arguments");
        if (helper == 31 && words != 4) fail("expected four stack balance arguments");
        if (helper == 30 && words != 8) fail("expected eight child room arguments");
        if (helper == 29 && words != 3) fail("expected three gap script arguments");
        if (helper == 28 && words != 8) fail("expected eight gap retry arguments");
        if (helper == 27 && words != 7) fail("expected seven unanchored mark arguments");
        if (helper == 26 && words != 3) fail("expected three single track arguments");
        if (helper == 25 && words != 6) fail("expected six grid contribution arguments");
        if (helper == 24 && words != 5) fail("expected five line end arguments");
        if (helper == 23 && words != 1) fail("expected one text length");
        if (helper == 22 && words != 2) fail("expected number text length and position");
        if (helper == 21 && words != 1) fail("expected one Hebrew mark");
        if (helper == 20 && words != 7) fail("expected seven mark origin arguments");
        if (helper == 19 && words != 2) fail("expected two font axis arguments");
        if (helper == 18 && words != 5) fail("expected five inline row arguments");
        if (helper == 17 && words != 9) fail("expected nine grid space arguments");
        if (helper == 16 && words != 7) fail("expected seven alignment arguments");
        if (helper == 14 && words != 5) fail("expected five justify arguments");
        if (helper == 15 && words != 8) fail("expected eight cross arguments");
        Word in[9] = {0};
        Word classes[2 * (9 - 2)];
        memcpy(in, take(&cases, words * sizeof(Word)), words * sizeof(Word));
        if (helper == 28) {
            if (!in[5] || in[7] > 17) fail("invalid gap row count");
            in[8] = (Word)(uintptr_t)take(&cases, in[7] * sizeof(Word));
        } else if (helper == 9 || helper == 22 || helper == 23) {
            size_t block = ((size_t)in[0] + 7) & ~(size_t)7;
            in[8] = (Word)(uintptr_t)take(&cases, block);
        } else if (helper == 10) {
            if (words < 2) fail("missing stack spacing or scale");
            for (Word c = 0; c < words - 2; ++c) {
                Word len = in[c + 2];
                classes[2 * c] = (Word)(uintptr_t)take(&cases, len);
                classes[2 * c + 1] = len;
                take(&cases, (8 - len % 8) % 8);
            }
        }
        memcpy(&results, take(&cases, sizeof results), sizeof results);
        if (helper == 10 && results != 3) fail("expected a stack status and two gaps");
        if (helper == 14 && results != 2) fail("expected a justify cursor and gap");
        if (helper == 15 && results != 3) fail("expected a cross status, constraint kind and bits");
        if (helper == 16 && results != 1) fail("expected a cross-axis offset");
        if (results > 5) fail("a case of kind 19 gives more than five results");
        Word expected[5] = {MARK, MARK, MARK, MARK, MARK};
        memcpy(expected, take(&cases, results * sizeof(Word)), results * sizeof(Word));
        static Word work[64], out[4];
        uint8_t *copy = NULL;
        if (helper == 9) {
            copy = malloc(((size_t)in[0] + 7) & ~(size_t)7);
            if (!copy) fail("cannot allocate the token");
            memset(copy, 0, ((size_t)in[0] + 7) & ~(size_t)7);
            memcpy(copy, (const void *)(uintptr_t)in[8], in[0]);
        }
        for (int w = 0; w < 64; ++w) work[w] = MARK;
        for (int w = 0; w < 4; ++w) out[w] = MARK;
        Word got[5] = {MARK, MARK, MARK, MARK, MARK};
        switch (helper) {
        case 0:
            got[0] = fixed(in[0], in[1], out);
            got[1] = out[0];
            break;
        case 1: got[0] = sized(in[0], in[1], in[2], in[3], in[4], in[5], in[6]); break;
        case 2: got[0] = along(in[0], in[1], in[2]); break;
        case 3: got[0] = across(in[0], in[1], in[2]); break;
        case 4: width_of(in[0], in[1], in[2], in[3], in[4], out); got[0] = out[0]; got[1] = out[1]; break;
        case 5: height_of(in[0], in[1], in[2], in[3], in[4], out); got[0] = out[0]; got[1] = out[1]; break;
        case 6:
            got[0] = limit_of(in[0], in[1], out);
            got[1] = out[0];
            break;
        case 7: got[0] = gaps(in[0]); break;
        case 8: clipped(in[0], in + 1, in + 5, out); memcpy(got, out, 4 * sizeof(Word)); break;
        case 9:
            got[0] = gap_points(copy, in[0], out, work, 40);
            got[1] = out[0];
            break;
        case 10:
            got[0] = stack_gaps(classes, words - 2, in[0], in[1], out, work, 40);
            ++stacks;
            got[1] = out[0];
            got[2] = out[1];
            if (out[3] != MARK) fail("stack gaps wrote beyond the three lent words");
            break;
        case 11: got[0] = caret_shift(in[0], in[1], in[2], in[3], in[4]); break;
        case 12: got[0] = row_shift(in[0], in[1], in[2], in[3], in[4], in[5]); break;
        case 13:
            text_origin(in[0], in[1], in[2], in[3], in[4], out);
            if (out[2] != MARK || out[3] != MARK) fail("text origin wrote beyond two words");
            memcpy(got, out, 2 * sizeof(Word));
            break;
        case 14:
            justify(in[0], in[1], in[2], in[3], in[4], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("justify wrote outside the two lent words");
            memcpy(got, out + 1, 2 * sizeof(Word));
            break;
        case 15:
            got[0] = cross(in[0], in[1], in[2], in[3], in[4], in[5], in[6], in[7], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("cross wrote outside the two lent words");
            memcpy(got + 1, out + 1, 2 * sizeof(Word));
            break;
        case 16:
            got[0] = align_child(in[0], in[1], in[2], in[3], in[4], in[5], in[6]);
            break;
        case 17:
            if (results != 3) fail("expected three grid space results");
            got[0] = grid_space(in[0], in[1], in[2], in[3], in[4], in[5], in[6], in[7], in[8], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("grid space wrote outside the two lent words");
            memcpy(got + 1, out + 1, 2 * sizeof(Word));
            break;
        case 18:
            if (results != 2) fail("expected two inline row results");
            inline_row(in[0], in[1], in[2], in[3], in[4], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("inline row wrote outside the two lent words");
            memcpy(got, out + 1, 2 * sizeof(Word));
            break;
        case 19:
            if (results != 1) fail("expected one font axis result");
            got[0] = font_axis(in[0], in[1]);
            break;
        case 20:
            if (results != 2) fail("expected two mark origin results");
            mark_origin(in[0], in[1], in[2], in[3], in[4], in[5], in[6], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("mark origin wrote outside the two lent words");
            memcpy(got, out + 1, 2 * sizeof(Word));
            break;
        case 21:
            if (results != 1) fail("expected one Hebrew combining class");
            got[0] = hebrew_class(in[0]);
            break;
        case 22:
            if (results != 1) fail("expected one signed number run length");
            got[0] = number_run((const uint8_t *)(uintptr_t)in[8], in[0], in[1]);
            break;
        case 23:
            if (results != 1) fail("expected one ink count");
            got[0] = ink_count((const uint8_t *)(uintptr_t)in[8], in[0]);
            break;
        case 24:
            if (results != 2) fail("expected a line end and fit decision");
            got[1] = line_end(in[0], in[1], in[2], in[3], in[4], out + 1);
            if (out[0] != MARK || out[2] != MARK) fail("line end wrote outside the lent word");
            got[0] = out[1];
            break;
        case 25:
            if (results != 1) fail("expected one grid contribution");
            got[0] = grid_contribution(in[0], in[1], in[2], in[3], in[4], in[5]);
            break;
        case 26:
            if (results != 1) fail("expected one track size");
            got[0] = grid_single(in[0], in[1], in[2]);
            break;
        case 27:
            if (results != 2) fail("expected two unanchored mark offsets");
            free_mark(in[0], in[1], in[2], in[3], in[4], in[5], in[6], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("unanchored mark wrote outside the two lent words");
            memcpy(got, out + 1, 2 * sizeof(Word));
            break;
        case 28:
            if (results != 1) fail("expected one gap retry decision");
            got[0] = gap_rows((const Word *)(uintptr_t)in[8], sizeof(Word), in[7], in[5], in[6], in);
            break;
        case 29:
            if (results != 1) fail("expected one gap script decision");
            got[0] = gap_script(in[0], in[1], in[2]);
            break;
        case 30:
            if (results != 1) fail("expected one child room result");
            got[0] = child_room(in[0], in[1], in[2], in[3], in[4], in[5], in[6], in[7]);
            break;
        case 31:
            if (results != 1) fail("expected one stack balance");
            got[0] = balance(in[0], in[1], in[2], in[3]);
            break;
        case 32:
            if (results != 2) fail("expected scroll offset and limit");
            scroll_bounds(in[0], in[1], in[2], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("scroll wrote outside the two lent words");
            memcpy(got, out + 1, 2 * sizeof(Word));
            break;
        case 33:
            if (results != 1) fail("expected one overflow flag");
            got[0] = overflows(in[0], in[1]);
            break;
        case 34:
            if (results != 2) fail("expected width and height");
            box_size(in[0], in[1], in[2], in[3], in[4], in[5], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("box wrote outside the two lent words");
            memcpy(got, out + 1, 2 * sizeof(Word));
            break;
        case 35:
            if (results != 4) fail("expected four insets");
            memcpy(work + 1, in, 4 * sizeof(Word));
            inset(work + 1, in + 4);
            if (work[0] != MARK || work[5] != MARK) fail("inset wrote outside the four lent words");
            memcpy(got, work + 1, 4 * sizeof(Word));
            break;
        case 36:
            if (results != 3) fail("expected stack bounds status, outer and inner");
            got[0] = stack_bounds(in[0], in[1], in[2], in[3], in[4], in[5], in[6], out + 1);
            if (out[0] != MARK || out[3] != MARK) fail("stack bounds wrote outside the two lent words");
            memcpy(got + 1, out + 1, 2 * sizeof(Word));
            break;
        case 37:
            if (results != 1) fail("expected one optional wrapping width");
            got[0] = wrap_room(in[0], in[1], in[2], in[3]);
            break;
        case 38:
            if (results != 1) fail("expected one inner length");
            got[0] = inner_room(in[0], in[1]);
            break;
        case 39:
            if (results != 1) fail("expected one stack extent");
            got[0] = extent(in[0], in[1], in[2]);
            break;
        case 40:
            if (results != 1) fail("expected one cross extent");
            got[0] = cross_extent(in[0], in[1], in[2], in[3], in[4]);
            break;
        case 41:
            if (results != 1) fail("expected one main extent");
            got[0] = main_extent(in[0], in[1], in[2], in[3], in[4]);
            break;
        case 42:
            if (results != 1) fail("expected one cursor position");
            got[0] = advance(in[0], in[1], in[2], in[3], in[4], in[5], in[6]);
            break;
        case 43:
            if (results != 1) fail("expected one outer length");
            got[0] = outer(in[0], in[1], in[2]);
            break;
        }
        // A code of 0 wrote nothing: the word lent keeps its mark.
        if ((helper == 0 || helper == 6 || helper == 9) && got[0] == 0) got[1] = MARK;
        int same = 1;
        for (Word w = 0; same && w < results; ++w) same = got[w] == expected[w];
        for (int w = 40; same && w < 64; ++w) same = work[w] == MARK;
        if (!same && ++differed == 1) {
            fprintf(stderr, "layout case %u (helper %" PRIu64 "): got %" PRIx64 " %" PRIx64 " %" PRIx64
                    ", expected %" PRIx64 " %" PRIx64 " %" PRIx64 "\n",
                    i + 1, helper, got[0], got[1], got[2], expected[0], expected[1], expected[2]);
        }
        free(copy);
    }
    if (cases.size) fail("trailing case data");
    if (!stacks) fail("no stack gaps compared");
    const int64_t AUTO = INT32_MIN;
    const struct {
        int64_t start, end, start_span, end_span, expected_start, expected_span;
    } lines[] = {
        {-4, 2, 1, 1, -4, 6},
        {5, -2, 1, 1, -2, 7},
        {-3, -3, 1, 1, -3, 1},
        {-2, AUTO, 1, 4, -2, 4},
        {AUTO, 2, 5, 1, -3, 5},
        {AUTO, AUTO, 4, 2, AUTO, 4},
        {AUTO, AUTO, 2, 4, AUTO, 4},
    };
    const size_t grid_count = sizeof lines / sizeof lines[0];
    uint32_t grid_differed = 0;
    for (size_t i = 0; i < grid_count; ++i) {
        Word out[4] = {MARK, MARK, MARK, MARK};
        Word status = grid_lines(lines[i].start, lines[i].end, lines[i].start_span, lines[i].end_span, out + 1);
        if (out[0] != MARK || out[3] != MARK) fail("grid lines wrote outside the two lent words");
        if (status != 1 || out[1] != (Word)lines[i].expected_start || out[2] != (Word)lines[i].expected_span) {
            fprintf(stderr, "grid lines case %zu: status %" PRIu64 ", got (%" PRId64 ", %" PRId64
                    "), expected (%" PRId64 ", %" PRId64 ")\n", i + 1, status, (int64_t)out[1], (int64_t)out[2],
                    lines[i].expected_start, lines[i].expected_span);
            ++grid_differed;
        }
    }
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, LAYOUT, differed);
    printf("%u stack gap cases.\n", stacks);
    printf("%zu additional grid line cases and %u differed.\n", grid_count, grid_differed);
    const struct { Word count, span, cols, rows, across, width, height; } flows[] = {
        {200, 1, 12, 0, 12, 12, 17},
        {5, 2, 5, 0, 2, 5, 3},
        {4, 3, 6, 7, 2, 6, 7},
        {2, 17, 12, 0, 1, 17, 2},
        {1, 65535, 0, 0, 1, 65535, 1},
        {2147483647, 1, 1, 0, 1, 1, 2147483647},
        {2147483648, 1, 1, 0, 0, MARK, MARK},
    };
    for (size_t i = 0; i < sizeof flows / sizeof flows[0]; ++i) {
        Word out[4] = {MARK, MARK, MARK, MARK};
        Word across = grid_flow(flows[i].count, flows[i].span, flows[i].cols, flows[i].rows, out + 1);
        if (out[0] != MARK || out[3] != MARK) fail("grid flow wrote outside the two lent words");
        if (across != flows[i].across || out[1] != flows[i].width || out[2] != flows[i].height)
            fail("grid flow returned the wrong row capacity or grid bounds");
    }
    // Source indices break span ties, even when presented in reverse order.
    const int32_t spans[][4] = {{0, 3, 0, 8}, {0, 1, 0, 1}, {0, 2, 0, 8}, {0, 3, 0, 5}, {0, 2, 0, 2}};
    const uint32_t sorted[][6] = {{99, 2, 4, 0, 3, 98}, {99, 4, 3, 0, 2, 98}};
    for (Word rows = 0; rows < 2; ++rows) {
        uint32_t order[] = {99, 4, 3, 2, 0, 98};
        grid_order(spans[0], order + 1, 4, rows);
        if (memcmp(order, sorted[rows], sizeof order)) fail("grid order changed a guard or sorted the wrong index");
    }
    // A literal first-fit search, one column at a time, against reversed
    // reservations. Compare every field, including untouched automatic rows.
    const int32_t widths[] = {1, 2, 63, 64, 65, 127, 128, 129};
    for (size_t i = 0; i < sizeof widths / sizeof widths[0]; ++i) {
        for (size_t j = 0; j < sizeof widths / sizeof widths[0]; ++j) {
            int32_t cells[][4] = {
                {11, 12, 13, 14}, {INT32_MIN, widths[i], -2, 2}, {INT32_MIN, 1, -1, 1},
                {INT32_MIN, widths[j], -2, 2}, {INT32_MIN, 1, -2, 2}, {1, 1, INT32_MIN, 1},
                {120 + widths[j] * 2, 64, -1, 3}, {56 + widths[j], 64, -1, 1},
                {-8, 64, -2, 2}, {21, 22, 23, 24},
            };
            int32_t expected[10][4];
            memcpy(expected, cells, sizeof cells);
            for (int a = 1; a <= 4; ++a) {
                for (int x = -8; ; ++x) {
                    int b = 1;
                    for (; b <= 8; ++b) {
                        int32_t *p = expected[b];
                        if (p[0] != INT32_MIN && p[2] != INT32_MIN &&
                            p[2] < expected[a][2] + expected[a][3] && p[2] + p[3] > expected[a][2] &&
                            x < p[0] + p[1] && x + expected[a][1] > p[0]) break;
                    }
                    if (b == 9) { expected[a][0] = x; break; }
                }
            }
            if (grid_rows(cells[1], 8, -8) != 1 || memcmp(cells, expected, sizeof cells))
                fail("grid rows changed a guard, a reservation or the first available column");
        }
    }
    int32_t full[] = {0, INT32_MAX, 0, 1, INT32_MIN, 1, 0, 1};
    if (grid_rows(full, 2, 0) != 0 || full[4] != INT32_MIN) fail("grid row overflow");
    for (int disjoint = 0; disjoint <= 1; ++disjoint) {
        int32_t table[] = {INT32_MIN, 2, 0, 1, INT32_MIN, 3, 0, 1,
                           INT32_MIN, disjoint ? 1 : 4, disjoint, 1};
        int32_t original[12];
        memcpy(original, table, sizeof table);
        if (grid_rows(table, 3, 0) != 2 || memcmp(table, original, sizeof table))
            fail("grid row preflight did not decline before writing");
    }
    printf("67 grid row checks matched, including overflow and both preflight exits.\n");
    // Disjoint definite rows force the general search. Fill the one-column
    // hole, wrap the tall span, then move a fixed column behind the cursor.
    int32_t holes[][4] = {
        {11,12,13,14}, {INT32_MIN,2,-1,1}, {INT32_MIN,1,-1,1}, {INT32_MIN,1,3,1},
        {INT32_MIN,2,INT32_MIN,2}, {0,1,INT32_MIN,2}, {INT32_MIN,3,INT32_MIN,1},
        {-1,1,-1,2}, {1,1,-1,2}, {21,22,23,24},
    };
    const int32_t filled[][4] = {
        {11,12,13,14}, {2,2,-1,1}, {0,1,-1,1}, {-1,1,3,1},
        {2,2,0,2}, {0,1,1,2}, {1,3,2,1}, {-1,1,-1,2}, {1,1,-1,2}, {21,22,23,24},
    };
    Word workspace[74] = {77, [73] = 88};
    int64_t bounds[6] = {99, [5] = 98};
    const int64_t expected_bounds[] = {99, -1, 6, -1, 5, 98};
    if (grid_place(holes[1], 8, 5, 0, workspace + 1, bounds + 1) != 1 ||
        memcmp(holes, filled, sizeof holes) || memcmp(bounds, expected_bounds, sizeof bounds) ||
        workspace[0] != 77 || workspace[73] != 88) fail("general grid spans, holes or guards");
    if (grid_place(full, 2, 1, 0, workspace + 1, bounds + 1) != 0) fail("general grid overflow");
    for (int w = 60; w <= 61; ++w) {
        int32_t late[][4] = {{INT32_MIN,2,71,1}, {INT32_MIN,2,0,1}, {INT32_MIN,w,71,1}, {1,1,0,72}};
        const int32_t placed_late[][4] = {{2,2,71,1}, {2,2,0,1}, {4,w,71,1}, {1,1,0,72}};
        if (grid_place(late[0], 4, 1, 0, workspace + 1, bounds + 1) != 1 ||
            memcmp(late, placed_late, sizeof late) || bounds[1] != 0 || bounds[2] != w + 4 ||
            bounds[3] != 0 || bounds[4] != 72 || workspace[0] != 77 || workspace[73] != 88)
            fail("late grid band decline changed an earlier placement");
    }
    // Cross the word boundary on the first row, then recycle both rows
    // repeatedly. A stale bit in either word blocks a full-width span.
    int32_t band[51][4] = {{0,63,0,1}, {INT32_MIN,3,0,1}, {65,1,1,1}};
    for (int i = 3; i < 51; ++i) {
        band[i][0] = band[i][2] = INT32_MIN;
        band[i][1] = 66;
        band[i][3] = 2;
    }
    if (grid_place(band[0], 51, 66, 0, workspace + 1, bounds + 1) != 1 ||
        band[1][0] != 63 || bounds[2] != 66 || bounds[4] != 98 ||
        workspace[0] != 77 || workspace[73] != 88) fail("general grid word boundary");
    for (int i = 3; i < 51; ++i) {
        if (band[i][0] != 0 || band[i][2] != 2 * (i - 2)) fail("general grid row recycling");
    }
    printf("General grid spans, holes, bounds, recycled rows and overflow matched.\n");
    uint32_t tracks[2 * 1024 + 2];
    const uint32_t counts[] = {1, 63, 64, 65, 127, 128, 129, 2048, 65535};
    for (size_t k = 0; k < sizeof counts / sizeof counts[0]; ++k) {
        uint32_t n = counts[k], slots = (n + 63) / 64;
        float size = 1234.5f / n, gap = 0.1f, offset = 0;
        uint32_t size_bits, gap_bits, bits;
        memcpy(&size_bits, &size, 4);
        memcpy(&gap_bits, &gap, 4);
        memset(tracks, 0xa5, sizeof tracks);
        if (checkpoints(tracks + 1, slots - 1, n, size_bits, gap_bits) != UINT64_C(0x100000000))
            fail("short checkpoint loan accepted");
        for (size_t i = 0; i < 2 * slots + 2; ++i)
            if (tracks[i] != (uint32_t)MARK) fail("short checkpoint loan changed");
        Word end = checkpoints(tracks + 1, slots, n, size_bits, gap_bits);
        for (uint32_t i = 0; i < n; ++i) {
            if (i % 64 == 0) {
                memcpy(&bits, &offset, 4);
                if (tracks[1 + 2 * (i / 64)] != size_bits || tracks[2 + 2 * (i / 64)] != bits)
                    fail("grid checkpoint rounding");
            }
            offset += size + gap;
        }
        memcpy(&bits, &offset, 4);
        if (end != bits || tracks[0] != (uint32_t)MARK || tracks[1 + 2 * slots] != (uint32_t)MARK)
            fail("grid checkpoint tail or guard");
        Word advanced = grid_advance(bits, gap_bits, n);
        for (uint32_t i = 0; i < n; ++i) offset += gap;
        memcpy(&bits, &offset, 4);
        if (advanced != bits) fail("grid run rounding from checkpoint tail");
    }
    if (grid_advance(0, 0, 0) != UINT64_C(0x100000000) ||
        grid_advance(0x7f800000, 0, 1024) != UINT64_C(0x100000000) ||
        grid_advance(0, 0xbf800000, 1024) != UINT64_C(0x100000000))
        fail("unsupported grid run accepted");
    printf("9 grid checkpoint fills matched, including guard words and short loans.\n");
    // Two reservations fill 32,000 rows. The last column stays occupied for
    // one more row. Exercise both ends of the mask and a negative origin.
    int32_t sparse[][4] = {
        {1, 2, 3, 4}, {61, 1, 31998, 1}, {INT32_MIN, 63, INT32_MIN, 1},
        {-2, 32, -2, 32000}, {INT32_MIN, 1, INT32_MIN, 1}, {30, 32, -2, 32000}, {5, 6, 7, 8},
    };
    int32_t expected_sparse[7][4];
    memcpy(expected_sparse, sparse, sizeof sparse);
    if (grid_sparse(sparse[1], 5, -2, -2, 127, 0) != -2 || memcmp(sparse, expected_sparse, sizeof sparse))
        fail("sparse search changed a grid wider than two words");
    expected_sparse[2][0] = expected_sparse[4][0] = -2;
    expected_sparse[2][2] = 31998;
    expected_sparse[4][2] = 31999;
    if (grid_sparse(sparse[1], 5, -2, -2, 62, 0) != 32000 || memcmp(sparse, expected_sparse, sizeof sparse))
        fail("sparse grid misplaced a cell or changed a reservation or guard");
    // Overlapping reservations cross the word boundary. Bit 127 forces a wrap.
    int32_t wide[][4] = {
        {60, 5, 0, 2}, {INT32_MIN, 61, INT32_MIN, 1}, {64, 6, 0, 3}, {INT32_MIN, 2, INT32_MIN, 1},
        {INT32_MIN, 53, INT32_MIN, 1}, {125, 1, 0, 1}, {INT32_MIN, 1, INT32_MIN, 1},
    };
    const int32_t placed[][4] = {
        {60, 5, 0, 2}, {-2, 61, 0, 1}, {64, 6, 0, 3}, {70, 2, 0, 1},
        {72, 53, 0, 1}, {125, 1, 0, 1}, {-2, 1, 1, 1},
    };
    if (grid_sparse(wide[0], 7, -2, 0, 126, 0) != 3 || memcmp(wide, placed, sizeof wide))
        fail("sparse search lost a blocker across the word boundary");
    int32_t wall[] = {0, 1, 0, INT32_MAX, INT32_MIN, 1, INT32_MIN, 1};
    if (grid_sparse(wall, 2, 0, 0, 1, 0) != -1 || wall[6] != INT32_MIN) fail("sparse grid row overflow");
    Word expiry[74] = {77};
    expiry[73] = 88;
    int32_t mixed[][4] = {
        {INT32_MIN, 64, INT32_MIN, 3}, {63, 2, 2, 2}, {INT32_MIN, 63, INT32_MIN, 2},
    };
    const int32_t expected_mixed[][4] = {{0, 64, 4, 3}, {63, 2, 2, 2}, {64, 63, 4, 2}};
    if (grid_expiry(mixed[0], 3, 0, 0, 128, 0, expiry + 1) != 7 || memcmp(mixed, expected_mixed, sizeof mixed))
        fail("multi-row grid missed a future reservation");
    int32_t columns[][4] = {
        {62, 3, INT32_MIN, 3}, {63, 1, INT32_MIN, 2}, {63, 1, 4, 2},
        {61, 1, INT32_MIN, 1}, {INT32_MIN, 1, INT32_MIN, 1}, {63, 1, 2, 2},
    };
    const int32_t expected_columns[][4] = {
        {62, 3, 6, 3}, {63, 1, 9, 2}, {63, 1, 4, 2}, {61, 1, 10, 1}, {62, 1, 10, 1}, {63, 1, 2, 2},
    };
    if (grid_expiry(columns[0], 6, 0, 0, 65, 0, expiry + 1) != 11 || memcmp(columns, expected_columns, sizeof columns))
        fail("fixed column skipped a gap or lost the row cursor");
    int32_t fixed_wall[] = {0, 1, 0, INT32_MAX, 0, 1, INT32_MIN, 1};
    if (grid_expiry(fixed_wall, 2, 0, 0, 1, 0, expiry + 1) != -1 || fixed_wall[6] != INT32_MIN)
        fail("fixed column overflow after expiry");
    int32_t singles[][4] = {
        {-2, 1, INT32_MIN, 4}, {125, 1, INT32_MIN, 2}, {-2, 1, INT32_MIN, 3}, {-1, 1, INT32_MIN, 1},
    };
    if (grid_expiry(singles[0], 4, -2, -3, 125, 0, expiry + 1) != -1 || singles[0][2] != INT32_MIN)
        fail("out-of-bounds column changed a preceding cell");
    const int32_t expected_singles[][4] = {{-2, 1, -3, 4}, {125, 1, -3, 2}, {-2, 1, 1, 3}, {-1, 1, 1, 1}};
    if (grid_expiry(singles[0], 4, -2, -3, 126, 0, expiry + 1) != 4 || memcmp(singles, expected_singles, sizeof singles))
        fail("single columns lost a signed offset or an earlier expiry");
    if (grid_expiry(wall, 2, 0, 0, 1, 0, expiry + 1) != -1 || wall[6] != INT32_MIN || expiry[0] != 77 || expiry[73] != 88)
        fail("grid expiry overflow or guard");
    return differed || grid_differed;
}

// Runs the cases of kind 20 and returns 1 when any of them differs. A case
// gives the function asked, thirteen numbers as words and what the Rust gives:
// one word for the widths of a border, and the sixteen words of a record for a
// picture. For a picture the words are the way of placing, the four words of
// the box, the four words of the clip, the width and the height of the
// picture, the page and the radius.
// A binary32 NaN has all exponent bits set and a nonzero fraction, either sign.
static int is_nan(Word bits) {
    return bits <= UINT32_MAX && (bits & 0x7fffffffu) > 0x7f800000u;
}

static int same_number(Word first, Word second) {
    return first == second || (is_nan(first) && is_nan(second));
}

static int fit_cases(Span object, Span cases, uint32_t count) {
    Sides *asked[2];
    Word (*dash)(Word *, Word, Word, uint8_t *, Word) = load(object, fit_functions[3]);
    Word (*place)(Word, const Word *, Word, Word, const Word *, Word, Word, Word *) = load(object, fit_functions[2]);
    for (int ask = 0; ask < 2; ++ask) asked[ask] = load(object, fit_functions[ask]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word function, in[13], results;
        memcpy(&function, take(&cases, sizeof function), sizeof function);
        memcpy(in, take(&cases, sizeof in), sizeof in);
        memcpy(&results, take(&cases, sizeof results), sizeof results);
        if (function > 3 || results != (function >= 2 ? 16 : 1)) fail("a case of kind 20 is not well formed");
        Word expected[16], got[16] = {0};
        memcpy(expected, take(&cases, results * sizeof(Word)), results * sizeof(Word));
        if (function == 2) {
            // The box is at the second word, the clip at the sixth, and the
            // width, the height, the page and the radius follow them.
            place(in[0], in + 1, in[9], in[10], in + 5, in[11], in[12], got);
        } else if (function == 3) {
            Word spec[24] = {0};
            memcpy(spec, in, 12 * sizeof(Word));
            uint8_t pixels[18];
            memset(pixels, 0xa5, sizeof pixels);
            if (dash(spec, 8, 2, pixels + 1, 15)) fail("short dash strip accepted");
            for (int j = 0; j < 18; ++j) if (pixels[j] != 0xa5) fail("short dash strip modified");
            if (!dash(spec, 8, 2, pixels + 1, 16) || pixels[0] != 0xa5 || pixels[17] != 0xa5) fail("bad dash strip");
            for (int j = 0; j < 16; ++j) got[j] = pixels[j + 1];
        } else {
            got[0] = asked[function](in[0], in[1], in[2], in[3]);
        }
        // The record of a picture holds numbers of 32 bits in every word but the
        // first two, the page and the count of rings. The Rust does not say which
        // NaN an operation makes, and its sign and its payload change with the
        // order of the operands a release build chooses. So a NaN is accepted
        // where the Rust gives one, and every other word must be the same.
        Word w = 0;
        while (w < results) {
            int number = function == 2 && w >= 2 && w != 14;
            if (got[w] != expected[w] && !(number && is_nan(expected[w]) && is_nan(got[w]))) break;
            ++w;
        }
        if (w < results && ++differed <= 8) {
            fprintf(stderr, "%s case %u: word %u: got %" PRIx64 ", expected %" PRIx64 "; in:", fit_functions[function],
                    i + 1, (unsigned)w, got[w], expected[w]);
            for (Word j = 0; j < 13; ++j) fprintf(stderr, " %" PRIx64, in[j]);
            fprintf(stderr, "\n");
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, FIT, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 21 and returns 1 when any of them differs. A case
// gives the function asked, ten numbers as words and what the Rust gives. For a
// distance the words are the point, the four words of the rectangle and the
// four radii of its corners; for a coverage only the first is read, the
// distance from the edge.
static int paint_cases(Span object, Span cases, uint32_t count) {
    Distance *distance = load(object, "inuit-paint-distance");
    Word (*coverage)(Word, Word *) = load(object, "inuit-paint-coverage");
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word function, in[10], expected, got;
        memcpy(&function, take(&cases, sizeof function), sizeof function);
        memcpy(in, take(&cases, sizeof in), sizeof in);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        if (function > 1) fail("a case of kind 21 names a function that is above 1");
        Word out = UINT64_MAX;
        if (function == 0) {
            distance(in[0], in[1], in + 2, in + 6, &out);
        } else {
            coverage(in[0], &out);
        }
        got = out;
        int same = function == 0 ? same_number(got, expected) : got == expected;
        if (!same && ++differed == 1) {
            fprintf(stderr, "paint case %u (function %" PRIu64 "): got %" PRIx64 ", expected %" PRIx64 "\n",
                    i + 1, function, got, expected);
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, PAINT, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 22 as `paint_cases` runs those of kind 21, with the
// two functions of `inaug/scene/edge.in` that take the bits of the numbers.
//
// The Rust does not say which NaN an operation makes: it depends on the
// processor. The Rust that is the measure runs on this Mac, and the code of
// the guest computes its numbers in software for another kind. So a case
// passes when the code of the guest gives a NaN where the Rust gives one, and
// every other case must give the same bits.
static int edge_cases(Span object, Span cases, uint32_t count) {
    Word (*distance)(Word, Word, const Word *, const Word *) = load(object, "inuit-edge-distance-bits");
    Word (*coverage)(Word) = load(object, "inuit-edge-coverage-bits");
    uint32_t differed = 0, not_numbers = 0, other_nan = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word function, in[10], expected, got;
        memcpy(&function, take(&cases, sizeof function), sizeof function);
        memcpy(in, take(&cases, sizeof in), sizeof in);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        if (function > 1) fail("a case of kind 22 names a function that is above 1");
        if (function == 0) {
            got = distance(in[0], in[1], in + 2, in + 6);
        } else {
            got = coverage(in[0]);
        }
        int same = got == expected;
        if (is_nan(expected)) {
            ++not_numbers;
            same = is_nan(got);
            other_nan += got != expected;
        }
        if (!same && ++differed == 1) {
            fprintf(stderr, "edge case %u (function %" PRIu64 "): got %" PRIx64 ", expected %" PRIx64 "\n", i + 1, function,
                    got, expected);
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, EDGE, differed);
    printf("%u of them give a NaN in the Rust and a NaN in the guest, and in %u of those the two are not the same bits.\n",
           not_numbers, other_nan);
    return differed ? 1 : 0;
}

// A case of kind 23: what the call takes, then whether the Rust keeps the
// number and the bits of the number when it does.
typedef struct {
    Word mantissa, scale, negative, kept, bits;
} NumberCase;

// Runs the cases of kind 23 and returns 1 when any of them differs. The word
// lent for the number holds the largest word before the call, and must still
// hold it when the number cannot be kept.
static int number_cases(Span object, Span cases, uint32_t count) {
    Word (*make)(Word, Word, Word, Word *) = load(object, functions[NUMBER]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        NumberCase c;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        Word out = UINT64_MAX;
        Word got = make(c.mantissa, c.scale, c.negative, &out);
        if (got != c.kept || out != (got ? c.bits : UINT64_MAX)) {
            if (++differed <= 8) {
                fprintf(stderr, "inuit-number-make case %u: mantissa %" PRIx64 ", scale %" PRId64 ", negative %" PRIu64 ": got (%" PRIu64 ", %" PRIx64 "), expected (%" PRIu64 ", %" PRIx64 ")\n",
                        i + 1, c.mantissa, c.scale, c.negative, got, out, c.kept, c.bits);
            }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, NUMBER, differed);
    return differed ? 1 : 0;
}

// Source length, visible length, returned word and output bits precede source
// bytes padded to eight. An error must leave the output at UINT64_MAX.
static int number_read_cases(Span object, Span cases, uint32_t count) {
    Word (*read)(const unsigned char *, Word, Word *) = load(object, functions[NUMBER_READ]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word c[4];
        memcpy(c, take(&cases, sizeof c), sizeof c);
        if (c[1] > c[0]) fail("number text shorter than visible length");
        Bytes source = take(&cases, c[0]);
        take(&cases, (8 - c[0] % 8) % 8);
        Word out[3] = {UINT64_MAX, UINT64_MAX, UINT64_MAX};
        Word got = read(source, c[1], out + 1);
        if (out[0] != UINT64_MAX || out[2] != UINT64_MAX)
            fail("number reader wrote outside the lent word");
        if ((c[2] >> 63) && out[1] != UINT64_MAX)
            fail("number reader changed output on error");
        if ((got != c[2] || out[1] != c[3]) && ++differed <= 8) {
            fprintf(stderr, "inuit-number-read case %u (length %" PRIu64 "): got (%" PRIx64
                    ", %" PRIx64 "), expected (%" PRIx64 ", %" PRIx64 ")\n",
                    i + 1, c[1], got, out[1], c[2], c[3]);
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, NUMBER_READ, differed);
    return differed ? 1 : 0;
}

// True when a word holds the bits of a NaN of 64 bits. The sign and what such
// a number carries are not fixed by IEEE 754.
static int is_not_number(Word bits) {
    return (bits & 0x7fffffffffffffffULL) > 0x7ff0000000000000ULL;
}

// True when two numbers of 64 bits are the same, a NaN being the same as any NaN.
static int same_double(Word first, Word second) {
    return first == second || (is_not_number(first) && is_not_number(second));
}

static Word share_bits(float value) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof bits);
    return bits;
}

// Runs the shrink/grow triples and returns 1 when any of them differs.
static int shrink_cases(Span object, Span cases, uint32_t count, uint32_t kind) {
    Word (*resize)(Word *, Word, Word, Word *) = load(object, functions[kind]);
    uint32_t differed = 0;
    if (kind == GROW) {
        Word (*share)(Word *, Word, Word) = load(object, "inuit-layout-share");
        // Room, first floor and ceiling, second floor, expected shares.
        const float pairs[][6] = {
            {320, 30, 400, 110, 160, 160}, {180, 30, 400, 110, 70, 110},
            {180, 110, 400, 30, 110, 70}, {120, 30, 400, 110, 30, 110},
            {180, 30, 80, 110, 70, 110}, {180, 30, 50, 110, 50, 130}
        };
        for (size_t i = 0; i < sizeof pairs / sizeof pairs[0]; ++i) {
            const float *p = pairs[i];
            Word w[] = {UINT64_MAX, share_bits(p[1]), share_bits(p[2]), share_bits(1),
                        share_bits(p[3]), share_bits(400), share_bits(1), UINT64_MAX};
            if (share(w + 1, 2, share_bits(p[0])) != 1 || w[0] != UINT64_MAX || w[7] != UINT64_MAX ||
                w[1] != share_bits(p[4]) || w[4] != share_bits(p[5])) fail("wrong zero-basis shares");
        }
    }
    for (uint32_t i = 0; i < count; ++i) {
        Word children, deficit;
        memcpy(&children, take(&cases, sizeof children), sizeof children);
        memcpy(&deficit, take(&cases, sizeof deficit), sizeof deficit);
        if (children > 4096) fail("a resize case names too many children");
        Word *lent = malloc(children ? children * 3 * sizeof(Word) : sizeof(Word));
        if (!lent) fail("cannot allocate the words of the children");
        memcpy(lent, take(&cases, children * 3 * sizeof(Word)), children * 3 * sizeof(Word));
        Word expected_left, out = UINT64_MAX;
        memcpy(&expected_left, take(&cases, sizeof expected_left), sizeof expected_left);
        Word *expected = malloc(children ? children * 3 * sizeof(Word) : sizeof(Word));
        if (!expected) fail("cannot allocate the words of the children");
        memcpy(expected, take(&cases, children * 3 * sizeof(Word)), children * 3 * sizeof(Word));
        Word code = resize(lent, children, deficit, &out);
        int same = code == 1 && same_number(out, expected_left);
        Word word = 0;
        if (same) {
            while (word < children * 3 && same_number(lent[word], expected[word])) ++word;
            same = word == children * 3;
        }
        if (!same && ++differed <= 4) {
            fprintf(stderr, "%s case %u: got code %" PRIu64 " and %" PRIx64 " left, expected %" PRIx64 "; in: %" PRIu64 " children, room/shortage %" PRIx64,
                    functions[kind], i + 1, code, out, expected_left, children, deficit);
            // The room/shortage is the same, so name the first child word that differs.
            if (code == 1 && same_number(out, expected_left)) {
                fprintf(stderr, "; word %" PRIu64 " of %" PRIu64 ": got %" PRIx64 ", expected %" PRIx64, word, children * 3, lent[word], expected[word]);
            }
            fprintf(stderr, "\n");
        }
        free(lent);
        free(expected);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, kind, differed);
    return differed ? 1 : 0;
}

// Runs the cases of kind 25 and returns 1 when any of them differs. A NaN is
// the same as any NaN, since the Rust does not say which one an operation makes.
static int spring_cases(Span object, Span cases, uint32_t count) {
    Word (*one)(Word) = load(object, spring_functions[0]);
    Word (*decay)(Word) = load(object, spring_functions[1]);
    Word (*pair)(Word, Word *) = load(object, spring_functions[2]);
    Word (*basis)(Word, Word, Word, Word, Word *) = load(object, spring_functions[3]);
    Word (*value)(Word, Word, Word, Word, Word, Word, Word, Word *) = load(object, spring_functions[4]);
    Word (*physical)(Word, Word, Word *) = load(object, spring_functions[5]);
    Word (*duration)(Word, Word, Word *) = load(object, spring_functions[6]);
    Word (*sample)(const Word *, Word, Word *, Word *) = load(object, spring_functions[7]);
    Word (*retarget)(const Word *, const Word *, Word *, Word *) = load(object, "inuit-spring-retarget");
    Word frame[15] = {0};
    frame[13] = frame[14] = UINT64_MAX;
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word function, in[7], expected[2];
        // A function is lent four words at the most. The guard stands in the
        // two words after them, which no function may write.
        Word out[6] = {UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX};
        memcpy(&function, take(&cases, sizeof function), sizeof function);
        memcpy(in, take(&cases, sizeof in), sizeof in);
        memcpy(expected, take(&cases, sizeof expected), sizeof expected);
        if (function > 6) fail("unknown spring function");
        switch (function) {
        case 0: out[0] = one(in[0]); break;
        case 1: out[0] = decay(in[0]); break;
        case 2: pair(in[0], out); break;
        case 3: basis(in[0], in[1], in[2], in[3], out); break;
        case 4: value(in[0], in[1], in[2], in[3], in[4], in[5], in[6], out); break;
        default: {
            Word valid = (function == 5 ? physical : duration)(in[0], in[1], out);
            if (valid != in[2] || (valid && out[3] != in[3])) fail("spring validity or settling time differed");
            if (!valid) {
                for (int j = 0; j < 6; ++j) if (out[j] != UINT64_MAX) fail("invalid spring wrote output");
                continue;
            }
            Word segment[] = {0, 0, UINT64_C(0x3ff0000000000000), out[0], out[1], out[2], out[3], 0};
            Word proposed[] = {0, 0, segment[2], out[0], out[1], out[2], out[3], in[4]};
            out[2] = out[3] = UINT64_MAX;
            // A repeat at the deadline must leave the cache for moving tracks.
            Word settled[13] = {0};
            proposed[7] = segment[6];
            if (retarget(segment, proposed, settled, out) != 0) fail("settled goal restarted motion");
            for (int j = 0; j < 13; ++j) if (settled[j]) fail("settled goal cached a basis");
            proposed[7] = in[4];
            if (retarget(segment, proposed, frame, out) != 0) fail("repeated goal restarted motion");
            proposed[2] = 0;
            if (retarget(segment, proposed, frame, out) != 1) fail("reversal rejected");
            if (out[0] != expected[0] || out[1] != expected[1]) fail("reversal lost position or velocity");
            for (int pass = 0; pass < 2; ++pass) {
                out[0] = out[1] = UINT64_MAX;
                if (!sample(segment, in[4], frame, out)) fail("spring rejected valid time");
                if (frame[13] != UINT64_MAX || frame[14] != UINT64_MAX) fail("spring wrote past frame");
                if (out[0] != expected[0] || out[1] != expected[1]) break;
            }
            break;
        }
        }
        // Only constructors use four words. Sampling writes one pair in place.
        int kept = out[2] == UINT64_MAX && out[3] == UINT64_MAX && out[4] == UINT64_MAX && out[5] == UINT64_MAX;
        int same = kept && same_double(out[0], expected[0]);
        // The first two functions give one number and the others give two.
        same = same && (function < 2 || same_double(out[1], expected[1]));
        if (!same && ++differed <= 4) {
            if (kept) {
                fprintf(stderr, "%s case %u: got (%" PRIx64 ", %" PRIx64 "), expected (%" PRIx64 ", %" PRIx64 ")\n",
                        spring_functions[function], i + 1, out[0], out[1], expected[0], expected[1]);
            } else {
                fprintf(stderr, "%s case %u: wrote past its output\n", spring_functions[function], i + 1);
            }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SPRING, differed);
    return differed ? 1 : 0;
}

// A rectangle, viewport and effects, followed by two decisions and two
// intersections. A miss must leave all four output words untouched.
enum { VIEWPORT = 26 };
static int viewport_cases(Span object, Span cases, uint32_t count) {
    Word (*pen)(const void *, const void *, const void *, Word, Word, Word) = load(object, "inuit-scene-mixed-pen");
    // A compact borrowed layout with an embedded number and asymmetric edges.
    struct PenCell { Word start, level; uint32_t left, right; } line[] = {
        {0, 0, 1, 2}, {5, 1, 3, 4}, {3, 2, 5, 6}, {4, 2, 7, 8}, {1, 1, 9, 10}
    };
    const Word edges[] = {1, 4, 8, 7, 3, 10};
    const Word first[] = {0, 1, 2, 2, 1, 0}, last[] = {0, 4, 3, 3, 4, 4};
    for (Word i = 0; i <= 5; ++i)
        if (pen(i == 5 ? NULL : line + i, line + first[i], line + last[i], 1, 8, 16) != edges[i])
            fail("mixed field edge differed");
    line[4].start = 5;
    if (pen(line + 1, line + 1, line + 4, 1, 8, 16) != 3 || pen(NULL, line, line + 4, 0, 8, 16) != 1)
        fail("repeated or terminal field edge differed");
    Word (*offscreen)(const Word *, const Word *, const Word *) = load(object, functions[VIEWPORT]);
    Word (*outside)(Word, Word, Word, Word, Word) = load(object, "inuit-scene-outside");
    Word (*visible)(const Word *, const Word *, const Word *, Word *) = load(object, "inuit-scene-visible");
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word rect[4], view[4], effects[4], expected[12], got[13];
        memcpy(rect, take(&cases, sizeof rect), sizeof rect);
        memcpy(view, take(&cases, sizeof view), sizeof view);
        memcpy(effects, take(&cases, sizeof effects), sizeof effects);
        memcpy(expected, take(&cases, sizeof expected), sizeof expected);
        memset(got, 0xff, sizeof got);
        got[0] = offscreen(rect, view, effects);
        got[1] = outside(rect[1], rect[3], effects[0], view[1], view[3]);
        got[2] = visible(rect, view, NULL, got + 3);
        if (got[7] != UINT64_MAX) fail("clip wrote past its rectangle");
        got[7] = visible(rect, view, effects, got + 8);
        if (got[12] != UINT64_MAX) fail("box wrote past its rectangle");
        if (memcmp(got, expected, sizeof expected) && ++differed <= 4)
            fprintf(stderr, "viewport case %u differed\n", i + 1);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, VIEWPORT, differed);
    return differed ? 1 : 0;
}

enum { PROJECT_FACE = 53 };
static int project_cases(Span object, Span cases, uint32_t count) {
    void (*project)(const uint32_t *, const uint32_t *, const uint32_t *, Word, uint32_t *) = load(object, functions[PROJECT_FACE]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        uint32_t data[4 + 3 + 9 + 4];
        memcpy(data, take(&cases, sizeof data), sizeof data);
        // Put the test face between a culled face and a near-plane crossing.
        uint32_t vertices[3][9] = {0};
        memcpy(vertices[1], data + 7, sizeof vertices[1]);
        vertices[2][8] = data[5];
        uint32_t full[] = {0xff800000, 0xff800000, 0x7f800000, 0x7f800000};
        uint32_t edges[14] = {UINT32_MAX, [13] = UINT32_MAX};
        for (int j = 1; j < 13; j += 4) memcpy(edges + j, full, sizeof full);
        project(data, data + 4, vertices[0], 3, edges + 1);
        if (edges[0] != UINT32_MAX || edges[13] != UINT32_MAX) fail("projection overrun");
        for (size_t j = 0; j < 4; ++j) {
            if (edges[j + 1] == 0 && edges[j + 5] == data[16 + j] && edges[j + 9] == full[j]) continue;
            if (++differed <= 4) fprintf(stderr, "projection case %u differed\n", i + 1);
            break;
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, PROJECT_FACE, differed);
    return differed ? 1 : 0;
}

enum { ROUNDED = 30 };
static int rounded_cases(Span object, Span cases, uint32_t count) {
    Word (*rounded)(const Word *, const Word *, Word, Word) = load(object, functions[ROUNDED]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word rect[4], radii[4], point[2], expected;
        memcpy(rect, take(&cases, sizeof rect), sizeof rect);
        memcpy(radii, take(&cases, sizeof radii), sizeof radii);
        memcpy(point, take(&cases, sizeof point), sizeof point);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        if (rounded(rect, radii, point[0], point[1]) != expected && ++differed <= 4)
            fprintf(stderr, "rounded clip case %u differed\n", i + 1);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, ROUNDED, differed);
    return differed ? 1 : 0;
}

enum { CLIP_RADII = 55 };
static int clip_radii_cases(Span object, Span cases, uint32_t count) {
    Word (*resolve)(Word, const uint32_t *, Word, uint32_t *) = load(object, "inuit-scene-clip-radii");
    uint32_t differed = 0;
    const uint32_t untouched[4] = {0xa5a5a5a5u, 0xa5a5a5a5u, 0xa5a5a5a5u, 0xa5a5a5a5u};
    for (uint32_t i = 0; i < count; ++i) {
        Word clip, has_corners, fallback, expected_hit;
        uint32_t corners[4], expected_out[4];
        memcpy(&clip, take(&cases, sizeof clip), sizeof clip);
        memcpy(&has_corners, take(&cases, sizeof has_corners), sizeof has_corners);
        memcpy(corners, take(&cases, sizeof corners), sizeof corners);
        memcpy(&fallback, take(&cases, sizeof fallback), sizeof fallback);
        memcpy(&expected_hit, take(&cases, sizeof expected_hit), sizeof expected_hit);
        memcpy(expected_out, take(&cases, sizeof expected_out), sizeof expected_out);
        uint32_t out[6] = {UINT32_MAX, 0xa5a5a5a5u, 0xa5a5a5a5u, 0xa5a5a5a5u, 0xa5a5a5a5u, UINT32_MAX};
        Word hit = resolve(clip, has_corners ? corners : NULL, fallback, out + 1);
        if (out[0] != UINT32_MAX || out[5] != UINT32_MAX) fail("clip radii overrun");
        const uint32_t *want = expected_hit ? expected_out : untouched;
        if ((hit != expected_hit || memcmp(out + 1, want, sizeof expected_out)) && ++differed <= 4)
            fprintf(stderr, "clip radii case %u differed\n", i + 1);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, CLIP_RADII, differed);
    return differed ? 1 : 0;
}

enum { CLIP_ROW = 31, SCROLL_INTERIOR = 36 };
static int clip_cases(Span object, Span cases, uint32_t count, uint32_t kind) {
    void *entry = load(object, functions[kind]);
    size_t n = kind == CLIP_ROW ? 2 : 4;
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word rect[4], radii[4], arg, span[6], expected[5];
        span[0] = span[n + 1] = UINT64_MAX;
        memcpy(rect, take(&cases, sizeof rect), sizeof rect);
        memcpy(radii, take(&cases, sizeof radii), sizeof radii);
        memcpy(&arg, take(&cases, sizeof arg), sizeof arg);
        memcpy(span + 1, take(&cases, n * sizeof(Word)), n * sizeof(Word));
        memcpy(expected, take(&cases, (n + 1) * sizeof(Word)), (n + 1) * sizeof(Word));
        Word hit;
        if (kind == SCROLL_INTERIOR) {
            // Keep kind 36's word fixtures independent of the packed native inputs.
            Word (*interior)(const uint32_t *, const uint32_t *, int64_t, int64_t, Word *) = entry;
            uint32_t box[4], corners[4];
            for (size_t j = 0; j < 4; ++j) {
                box[j] = (uint32_t)rect[j];
                corners[j] = (uint32_t)radii[j];
            }
            hit = interior(box, corners, (arg & 1) ? -128 : 0, (arg & 2) ? -256 : 0, span + 1);
        } else {
            Word (*clip)(const Word *, const Word *, Word, Word *) = entry;
            hit = clip(rect, radii, arg, span + 1);
        }
        if (span[0] != UINT64_MAX || span[n + 1] != UINT64_MAX) fail("clip overrun");
        if (hit != expected[0] || memcmp(span + 1, expected + 1, n * sizeof(Word))) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, kind, differed);
    return differed ? 1 : 0;
}

// Kind 27 compares every coverage byte, including unwritten bytes on failure.
enum { PATH_MASK = 27 };
static int path_cases(Span object, Span cases, uint32_t count) {
    Word (*mask)(const Word *, Word, const Word *, Word *, Word, uint8_t *, Word) = load(object, functions[PATH_MASK]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word header[9];
        memcpy(header, take(&cases, sizeof header), sizeof header);
        Word n = header[5], room = header[6], bytes = header[7];
        if (n > 4097 || room > 4096 || bytes > 65536) fail("invalid path fixture");
        Word *commands = malloc((7 * n + 1) * sizeof(Word));
        Word *edges = malloc((room * 4 + 2) * sizeof(Word));
        uint8_t *out = malloc(bytes + 2);
        if (!commands || !edges || !out) fail("path fixture allocation");
        memcpy(commands, take(&cases, 7 * n * sizeof(Word)), 7 * n * sizeof(Word));
        Bytes expected = take(&cases, bytes);
        edges[0] = edges[room * 4 + 1] = UINT64_MAX;
        memset(out, 0xa5, bytes + 2);
        Word status = mask(commands, n, header, edges + 1, room, out + 1, bytes);
        if (edges[0] != UINT64_MAX || edges[room * 4 + 1] != UINT64_MAX ||
            out[0] != 0xa5 || out[bytes + 1] != 0xa5) fail("path wrote outside caller memory");
        if ((status != header[8] || memcmp(out + 1, expected, bytes)) && ++differed <= 4)
            fprintf(stderr, "path case %u differed, status %u\n", i + 1, (unsigned)status);
        free(commands);
        free(edges);
        free(out);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, PATH_MASK, differed);
    return differed ? 1 : 0;
}

enum { PATH_READ = 28 };
static int path_read_cases(Span object, Span cases, uint32_t count) {
    int64_t (*parse)(Bytes, Word, Word *, Word) = load(object, functions[PATH_READ]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        int64_t header[3];
        memcpy(header, take(&cases, sizeof header), sizeof header);
        Word len = header[0], room = header[1];
        int64_t expected = header[2];
        if (room > 4096 || expected > (int64_t)room) fail("invalid path reader fixture");
        Bytes text = take(&cases, len);
        size_t size = expected > 0 ? expected * 7 * sizeof(Word) : 0;
        Bytes commands = take(&cases, size);
        Word *out = malloc((room * 7 + 2) * sizeof(Word));
        if (!out) fail("path reader allocation");
        memset(out, 0xff, (room * 7 + 2) * sizeof(Word));
        int64_t result = parse(text, len, out + 1, room);
        if (out[0] != UINT64_MAX || out[room * 7 + 1] != UINT64_MAX) fail("path reader overrun");
        if (result != expected || memcmp(out + 1, commands, size)) ++differed;
        free(out);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, PATH_READ, differed);
    return differed ? 1 : 0;
}

enum { PATH_SCALE = 29 };
static int path_scale_cases(Span object, Span cases, uint32_t count) {
    Word (*scale)(Word *, Word) = load(object, functions[PATH_SCALE]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word bits, expected, cmd[9] = {UINT64_MAX};
        cmd[8] = UINT64_MAX;
        memcpy(&bits, take(&cases, sizeof bits), sizeof bits);
        memcpy(cmd + 1, take(&cases, 7 * sizeof(Word)), 7 * sizeof(Word));
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        Bytes words = take(&cases, 7 * sizeof(Word));
        Word result = scale(cmd + 1, bits);
        if (cmd[0] != UINT64_MAX || cmd[8] != UINT64_MAX) fail("path scale overrun");
        if (result != expected || (expected && memcmp(cmd + 1, words, 7 * sizeof(Word)))) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, PATH_SCALE, differed);
    return differed ? 1 : 0;
}

enum { BASE64 = 46 };
static int base64_cases(Span object, Span cases, uint32_t count) {
    Word (*decode)(const void *, Word, void *, void *) = load(object, functions[BASE64]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        uint32_t length, expected;
        memcpy(&length, take(&cases, 4), 4);
        memcpy(&expected, take(&cases, 4), 4);
        if (length > 256 || expected > length * 3 / 4) fail("invalid base64 case");
        unsigned char out[194], digits[258];
        memset(out, 0xa5, sizeof out);
        memset(digits, 255, sizeof digits);
        Word n = decode(take(&cases, length), length, out + 1, digits + 1);
        const void *bytes = take(&cases, expected);
        if (n != expected || memcmp(out + 1, bytes, expected)) ++differed;
        if (out[0] != 0xa5 || out[expected + 1] != 0xa5 || digits[0] != 255 || digits[257] != 255)
            fail("base64 guard");
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, BASE64, differed);
    return differed ? 1 : 0;
}

enum { SVG_VIEW = 39, SVG_COMPOSE = 40, SVG_GRADIENT = 41, SVG_SPREAD = 42,
       SVG_INHERIT = 43, SVG_STOP = 44, SVG_ROW = 45, SVG_COLOR = 47, SVG_COLUMNS = 48,
       SVG_EDGES = 49, SVG_VISIBLE = 50, SVG_PROPERTY = 51, SVG_INK = 52 };
static int svg_ink(Span object, Span cases, uint32_t count) {
    void (*ink)(const uint8_t *, Word, Word, Word *) = load(object, functions[SVG_INK]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word bounds[6] = {1, 0, 0, 0, 0, 1};
        Word width = *take(&cases, 1);
        Word height = *take(&cases, 1);
        ink(take(&cases, width * height * 4), width, height, bounds + 1);
        if (bounds[0] != 1 || bounds[5] != 1) fail("ink bounds overrun");
        if (memcmp(bounds + 1, take(&cases, 32), 32)) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_INK, differed);
    return differed ? 1 : 0;
}

static int svg_properties(Span object, Span cases, uint32_t count) {
    void (*resolve)(const uint8_t *, Word, const Word *, Word, const char *, Word *) = load(object, functions[SVG_PROPERTY]);
    const Word keys[] = {(Word)"fill", 4, (Word)"fill-opacity", 12, (Word)"stroke", 6};
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word size = *take(&cases, 1);
        const uint8_t *text = take(&cases, size);
        const uint8_t *expected = take(&cases, 6);
        Word spans[6] = {0};
        resolve(text, size, keys, 3, "important", spans);
        for (unsigned j = 0; j < 6; ++j) {
            if (spans[j] != expected[j]) { ++differed; break; }
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_PROPERTY, differed);
    return differed ? 1 : 0;
}

static int svg_visibility(Span object, Span cases, uint32_t count) {
    Word (*visible)(const uint8_t *, Word, Word, const char *) = load(object, functions[SVG_VISIBLE]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word parent = *take(&cases, 1);
        Word size = *take(&cases, 1);
        const uint8_t *value = take(&cases, size);
        if (visible(value, size, parent, "hiddencollapsevisibleinitial") != *take(&cases, 1)) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_VISIBLE, differed);
    return differed ? 1 : 0;
}

static int svg_edges(Span object, Span cases, uint32_t count) {
    void (*sweep)(Word *, Word, Word, Word, Word *) = load(object, functions[SVG_EDGES]);
    Word (*sparse)(const Word *, Word, Word) = load(object, "inuit-svg-sparse");
    Word edges[12][5], window[3] = {0};
    const uint8_t *original = take(&cases, sizeof edges);
    memcpy(edges, original, sizeof edges);
    if (!sparse(&edges[0][0], 12, count) || sparse(&edges[0][0], 11, count) ||
        sparse(&edges[0][0], 12, 1)) fail("SVG sweep choice");
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word row[3];
        memcpy(row, take(&cases, sizeof row), sizeof row);
        sweep(&edges[0][0], 12, row[0], row[1], window);
        if (window[0] > window[1] || window[1] > 12) fail("invalid SVG edge window");
        Word remaining = row[2];
        for (Word j = window[0]; j < window[1]; ++j) {
            unsigned k = 0;
            while (k < 12 && memcmp(edges[j], original + k * sizeof edges[0], sizeof edges[0])) ++k;
            if (!(remaining & (1u << k))) fail("unexpected or duplicate SVG edge");
            remaining &= ~(1u << k);
        }
        if (remaining) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_EDGES, differed);
    return differed ? 1 : 0;
}

static int svg_columns(Span object, Span cases, uint32_t count) {
    void (*columns)(const Word *, Word, Word, Word *) = load(object, functions[SVG_COLUMNS]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word coverage[18], spans[6] = {UINT64_MAX, 3, 14, 0, 0, UINT64_MAX};
        memcpy(coverage, take(&cases, sizeof coverage), sizeof coverage);
        columns(coverage, 1, 17, spans + 1);
        if (spans[0] != UINT64_MAX || spans[5] != UINT64_MAX) fail("SVG column overrun");
        if (memcmp(spans + 1, take(&cases, 32), 32)) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_COLUMNS, differed);
    return differed ? 1 : 0;
}

static int svg_colors(Span object, Span cases, uint32_t count) {
    Word (*resolve)(const Word *, const char *) = load(object, functions[SVG_COLOR]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word spans[8];
        for (int j = 0; j < 8; j += 2) {
            spans[j + 1] = *take(&cases, 1);
            spans[j] = (uintptr_t)take(&cases, spans[j + 1]);
        }
        if (resolve(spans, "inheritunsetinitialcurrentcolor") != *take(&cases, 1)) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_COLOR, differed);
    return differed ? 1 : 0;
}

static int svg_rows(Span object, Span cases, uint32_t count) {
    void (*paint)(void *, Word *, Word, Word) = load(object, functions[SVG_ROW]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word colour, coverage[10] = {UINT64_MAX};
        uint32_t pixels[10] = {UINT32_MAX};
        coverage[9] = UINT64_MAX;
        pixels[9] = UINT32_MAX;
        memcpy(&colour, take(&cases, 8), 8);
        memcpy(coverage + 1, take(&cases, 64), 64);
        memcpy(pixels + 1, take(&cases, 32), 32);
        paint(pixels + 1, coverage + 1, 8, colour);
        if (coverage[0] != UINT64_MAX || coverage[9] != UINT64_MAX ||
            pixels[0] != UINT32_MAX || pixels[9] != UINT32_MAX) fail("SVG row overrun");
        for (int j = 1; j <= 8; ++j) if (coverage[j]) fail("uncleared SVG coverage");
        if (memcmp(pixels + 1, take(&cases, 32), 32)) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_ROW, differed);
    return differed ? 1 : 0;
}

static int stop_cases(Span object, Span cases, uint32_t count) {
    Word (*sample)(const void *, Word, Word) = load(object, functions[SVG_STOP]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word args[3];
        memcpy(args, take(&cases, sizeof args), sizeof args);
        if (!args[0] || args[0] > 8) fail("invalid SVG stop count");
        const void *stops = take(&cases, 16 * args[0]);
        if ((uint32_t)sample(stops, args[0], args[1]) != args[2]) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_STOP, differed);
    return differed ? 1 : 0;
}

static int inherit_cases(Span object, Span cases, uint32_t count) {
    void (*inherit)(const void *, Word, void *) = load(object, functions[SVG_INHERIT]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        uint8_t depth = *(const uint8_t *)take(&cases, 1);
        if (!depth || depth > 64) fail("invalid SVG template depth");
        Word out[3] = {UINT64_MAX, 0, UINT64_MAX};
        inherit(take(&cases, 2 * depth), depth, out + 1);
        if (out[0] != UINT64_MAX || out[2] != UINT64_MAX) fail("SVG template overrun");
        if (memcmp(out + 1, take(&cases, 8), 8)) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_INHERIT, differed);
    return differed ? 1 : 0;
}

static int spread_cases(Span object, Span cases, uint32_t count) {
    Word (*spread)(Word, Word) = load(object, functions[SVG_SPREAD]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word row[3];
        memcpy(row, take(&cases, sizeof row), sizeof row);
        if (spread(row[0], row[1]) != row[2]) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_SPREAD, differed);
    return differed ? 1 : 0;
}

static int gradient_cases(Span object, Span cases, uint32_t count) {
    void (*gradient)(const Word *, const Word *, Word, Word *) = load(object, functions[SVG_GRADIENT]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word input[11], out[8] = {UINT64_MAX, 0, 0, 0, 0, 0, 0, UINT64_MAX};
        memcpy(input, take(&cases, sizeof input), sizeof input);
        gradient(input, input + 6, input[10], out + 1);
        if (out[0] != UINT64_MAX || out[7] != UINT64_MAX) fail("SVG gradient overrun");
        const void *expected = take(&cases, 6 * sizeof(Word));
        if (memcmp(out + 1, expected, 6 * sizeof(Word))) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_GRADIENT, differed);
    return differed ? 1 : 0;
}

static int compose_cases(Span object, Span cases, uint32_t count) {
    void (*compose)(const Word *, const Word *, Word *) = load(object, functions[SVG_COMPOSE]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word input[12], out[8] = {UINT64_MAX, 0, 0, 0, 0, 0, 0, UINT64_MAX};
        memcpy(input, take(&cases, sizeof input), sizeof input);
        compose(input, input + 6, out + 1);
        if (out[0] != UINT64_MAX || out[7] != UINT64_MAX) fail("SVG composition overrun");
        if (memcmp(out + 1, take(&cases, 6 * sizeof(Word)), 6 * sizeof(Word))) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_COMPOSE, differed);
    return differed ? 1 : 0;
}

static int svg_cases(Span object, Span cases, uint32_t count) {
    void (*view)(const Word *, Word, Word *) = load(object, functions[SVG_VIEW]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word input[9], out[6] = {UINT64_MAX, 0, 0, 0, 0, UINT64_MAX};
        memcpy(input, take(&cases, sizeof input), sizeof input);
        view(input, input[8], out + 1);
        if (out[0] != UINT64_MAX || out[5] != UINT64_MAX) fail("SVG view overrun");
        if (memcmp(out + 1, take(&cases, 4 * sizeof(Word)), 4 * sizeof(Word))) ++differed;
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, SVG_VIEW, differed);
    return differed ? 1 : 0;
}

enum { SCROLL_DELTA = 32, SCROLL_AXIS, SCROLL_BAND, SCROLL_CLIP = 37 };
static int scroll_cases(Span object, Span cases, uint32_t count, uint32_t kind) {
    void *fn = load(object, functions[kind]);
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word args[5], expected, actual;
        uint32_t geometry[12];
        if (kind == SCROLL_CLIP) memcpy(geometry, take(&cases, sizeof geometry), sizeof geometry);
        size_t size = kind == SCROLL_CLIP ? 2 * sizeof(Word) : sizeof args;
        memcpy(args, take(&cases, size), size);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        if (kind == SCROLL_CLIP) {
            Word (*clip)(const uint32_t *, const uint32_t *, const uint32_t *, Word, Word) = fn;
            actual = clip(geometry, geometry + 4, geometry + 8, args[0], args[1]);
        } else if (kind == SCROLL_DELTA) {
            Word (*delta)(Word, Word, Word) = fn;
            actual = delta(args[0], args[1], args[2]);
        } else if (kind == SCROLL_AXIS) {
            Word (*axis)(Word, Word, Word, Word, Word) = fn;
            actual = axis(args[0], args[1], args[2], args[3], args[4]);
        } else {
            Word (*band)(Word, Word, Word, Word) = fn;
            actual = band(args[0], args[1], args[2], args[3]);
        }
        if (actual != expected && ++differed <= 4)
            fprintf(stderr, "scroll case %u: got %" PRId64 ", expected %" PRId64 "\n", i + 1, (int64_t)actual, (int64_t)expected);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, kind, differed);
    return differed ? 1 : 0;
}

static int wrap_cases(Span object, Span cases, uint32_t count) {
    Word (*wrap)(Word *, Word, Word, Word, Word, Word *) = load(object, "inuit-layout-wrap");
    uint32_t differed = 0;
    for (uint32_t i = 0; i < count; ++i) {
        Word args[4], items[16 * 3 + 1], state[6], expected;
        memcpy(args, take(&cases, sizeof args), sizeof args);
        if (args[0] > 16) fail("oversized wrap batch");
        size_t size = (args[0] * 3 + 1) * sizeof(Word);
        memcpy(items, take(&cases, size), size);
        memcpy(state, take(&cases, sizeof state), sizeof state);
        Word closed = wrap(items, args[0], args[1], args[2], args[3], state);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        const void *lines = take(&cases, size);
        const void *carry = take(&cases, sizeof state);
        if (closed != expected || memcmp(items, lines, size) || memcmp(state, carry, sizeof state)) {
            if (++differed <= 4) fprintf(stderr, "wrap batch %u differed\n", i + 1);
        }
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind 54 ran in the code of the guest and %u differed.\n", count, differed);
    return differed ? 1 : 0;
}

int main(int argc, char **argv) {
    if (argc != 3) fail("usage: harness <object> <cases>");
    Span cases = read_file(argv[2]);
    if (memcmp(take(&cases, 8), "INUITCG1", 8)) fail("invalid cases header");
    uint32_t kind, count, differed = 0;
    memcpy(&kind, take(&cases, 4), 4);
    memcpy(&count, take(&cases, 4), 4);
    if (kind == 54) return wrap_cases(read_file(argv[1]), cases, count);
    if (kind == CLIP_RADII) return clip_radii_cases(read_file(argv[1]), cases, count);
    if (kind >= sizeof functions / sizeof *functions) fail("unknown kind");
    if ((kind >= SCROLL_DELTA && kind <= SCROLL_BAND) || kind == SCROLL_CLIP) return scroll_cases(read_file(argv[1]), cases, count, kind);
    if (kind == JSON) return json_cases(read_file(argv[1]), cases, count);
    if (kind == KEYS) return key_cases(read_file(argv[1]), cases, count);
    if (kind == BINDING) return binding_cases(read_file(argv[1]), cases, count);
    if (kind == ADDRESS) return address_cases(read_file(argv[1]), cases, count);
    if (kind == MASK) return mask_cases(read_file(argv[1]), cases, count);
    if (kind == LIST) return list_cases(read_file(argv[1]), cases, count);
    if (kind == FLOAT) return float_cases(read_file(argv[1]), cases, count);
    if (kind == MATH) return math_cases(read_file(argv[1]), cases, count);
    if (kind == HIDDEN) return hidden_cases(read_file(argv[1]), cases, count);
    if (kind == DECIMAL) return decimal_cases(read_file(argv[1]), cases, count);
    if (kind == STYLE) return style_cases(read_file(argv[1]), cases, count);
    if (kind == SOFT) return soft_cases(read_file(argv[1]), cases, count);
    if (kind == LAYOUT) return layout_cases(read_file(argv[1]), cases, count);
    if (kind == FIT) return fit_cases(read_file(argv[1]), cases, count);
    if (kind == PAINT) return paint_cases(read_file(argv[1]), cases, count);
    if (kind == EDGE) return edge_cases(read_file(argv[1]), cases, count);
    if (kind == NUMBER) return number_cases(read_file(argv[1]), cases, count);
    if (kind == NUMBER_READ) return number_read_cases(read_file(argv[1]), cases, count);
    if (kind == SHRINK || kind == GROW) return shrink_cases(read_file(argv[1]), cases, count, kind);
    if (kind == SPRING) return spring_cases(read_file(argv[1]), cases, count);
    if (kind == VIEWPORT) return viewport_cases(read_file(argv[1]), cases, count);
    if (kind == PROJECT_FACE) return project_cases(read_file(argv[1]), cases, count);
    if (kind == ROUNDED) return rounded_cases(read_file(argv[1]), cases, count);
    if (kind == CLIP_ROW || kind == SCROLL_INTERIOR) return clip_cases(read_file(argv[1]), cases, count, kind);
    if (kind == PATH_MASK) return path_cases(read_file(argv[1]), cases, count);
    if (kind == PATH_READ) return path_read_cases(read_file(argv[1]), cases, count);
    if (kind == PATH_SCALE) return path_scale_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_VIEW) return svg_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_COMPOSE) return compose_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_GRADIENT) return gradient_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_SPREAD) return spread_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_INHERIT) return inherit_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_STOP) return stop_cases(read_file(argv[1]), cases, count);
    if (kind == SVG_ROW) return svg_rows(read_file(argv[1]), cases, count);
    if (kind == SVG_COLOR) return svg_colors(read_file(argv[1]), cases, count);
    if (kind == SVG_COLUMNS) return svg_columns(read_file(argv[1]), cases, count);
    if (kind == SVG_EDGES) return svg_edges(read_file(argv[1]), cases, count);
    if (kind == SVG_VISIBLE) return svg_visibility(read_file(argv[1]), cases, count);
    if (kind == SVG_PROPERTY) return svg_properties(read_file(argv[1]), cases, count);
    if (kind == SVG_INK) return svg_ink(read_file(argv[1]), cases, count);
    if (kind == BASE64) return base64_cases(read_file(argv[1]), cases, count);
    void *fn = load(read_file(argv[1]), functions[kind]);
    for (uint32_t i = 0; i < count; ++i) {
        Case c;
        Result expected;
        memcpy(&c, take(&cases, sizeof c), sizeof c);
        Bytes text = take(&cases, c.len);
        Bytes inserted = take(&cases, c.inserted_len);
        Bytes before = take(&cases, c.room);
        memcpy(&expected, take(&cases, sizeof expected), sizeof expected);
        Bytes after = take(&cases, c.room);
        uint8_t *out = malloc(c.room ? c.room : 1);
        if (!out) fail("cannot allocate output");
        if (c.room) memcpy(out, before, c.room);
        Word initial = kind < 5 ? UINT64_MAX : 0;
        Result got = {0, initial, initial};
        got.returned = call(fn, kind, c, text, inserted, out, &got.first, &got.second);
        size_t at = 0;
        while (at < c.room && out[at] == after[at]) ++at;
        if (got.returned != expected.returned || got.first != expected.first ||
            got.second != expected.second || at != c.room) {
            if (++differed == 1) {
                fprintf(stderr, "%s case %u (op %u, extend %u, caret %u, anchor %u, room %u): "
                        "got (%" PRId64 ", %" PRIu64 ", %" PRIu64 "), expected (%" PRId64
                        ", %" PRIu64 ", %" PRIu64 ")\n", functions[kind], i + 1, c.op, c.extend,
                        c.caret, c.anchor, c.room, got.returned, got.first, got.second,
                        expected.returned, expected.first, expected.second);
                if (at < c.room) fprintf(stderr, "out[%zu] was %02x, expected %02x\n", at, out[at], after[at]);
            }
        }
        free(out);
    }
    if (cases.size) fail("trailing case data");
    printf("%u cases of kind %u ran in the code of the guest and %u differed.\n", count, kind, differed);
    return differed ? 1 : 0;
}
