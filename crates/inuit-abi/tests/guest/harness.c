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
    if (memcmp(elf->ident, "\177ELF\2\1", 6) || elf->type != 1 || elf->machine != 62 ||
        elf->shentsize != sizeof(Section) || elf->shstrndx >= elf->shnum || elf->shoff % 8)
        fail("expected a relocatable x86_64 ELF object");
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

static const char *functions[] = {
    "inuit-edit-insert", "inuit-edit-delete-backward", "inuit-edit-delete-forward",
    "inuit-edit-move-caret", "inuit-edit-select-all", "inuit-edit-boundary", "inuit-edit-entry"
};

// A flag of 1 passes a null output. For kind 6, 2 passes a null request,
// 4 a null report, 8 null text and 16 null text to insert.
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
        Request request = {c.flags & 8 ? NULL : text, c.len, c.caret, c.anchor, c.op,
                           c.flags & 16 ? NULL : inserted, c.inserted_len, c.extend, out, c.room};
        Word report[2] = {0};
        uint32_t code = ((Entry *)fn)(c.flags & 2 ? NULL : &request, c.flags & 4 ? NULL : report);
        *first = report[0];
        *second = report[1];
        return code;
    }
    default: fail("unknown kind");
    }
}

int main(int argc, char **argv) {
    if (argc != 3) fail("usage: harness <object> <cases>");
    Span cases = read_file(argv[2]);
    if (memcmp(take(&cases, 8), "INUITCG1", 8)) fail("invalid cases header");
    uint32_t kind, count, differed = 0;
    memcpy(&kind, take(&cases, 4), 4);
    memcpy(&count, take(&cases, 4), 4);
    if (kind >= sizeof functions / sizeof *functions) fail("unknown kind");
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
