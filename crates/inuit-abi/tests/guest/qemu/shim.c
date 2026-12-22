// Only the library calls made by harness.c. Each boot runs one case file.
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

#define PRIu64 "lu"
#define PRId64 "ld"
#define PRIx64 "lx"

static _Noreturn void exit(int status) {
    __asm__ volatile("outl %0, $0xf4" : : "a"(status));
    for (;;) __asm__ volatile("hlt");
}

void *memcpy(void *dst, const void *src, size_t n) {
    void *begin = dst;
    __asm__ volatile("rep movsb" : "+D"(dst), "+S"(src), "+c"(n) : : "memory");
    return begin;
}

void *memset(void *dst, int value, size_t n) {
    void *begin = dst;
    __asm__ volatile("rep stosb" : "+D"(dst), "+c"(n) : "a"(value) : "memory");
    return begin;
}

static int memcmp(const void *a, const void *b, size_t n) {
    const uint8_t *left = a, *right = b;
    for (size_t i = 0; i < n; ++i)
        if (left[i] != right[i]) return left[i] - right[i];
    return 0;
}

static size_t strlen(const char *s) {
    size_t n = 0;
    while (s[n]) ++n;
    return n;
}

// The heap grows from the end of the image, leaving 15 MiB for the stack.
static uintptr_t next;
static void *malloc(size_t n) {
    uintptr_t at = (next + 63) & ~(uintptr_t)63;
    const size_t limit = 496 << 20;
    if (at > limit || n > limit - at) return NULL;
    next = at + n;
    return (void *)at;
}
static void free(void *p) {}
#define posix_memalign(p, align, n) ((*(p) = malloc(n)) == NULL)
#define mmap(addr, n, prot, flags, fd, offset) malloc(n)
#define MAP_FAILED NULL

typedef struct {
    const uint8_t *data;
    size_t size, position;
} FILE;
static FILE object_file, case_file;
static FILE *fopen(const char *name, const char *mode) {
    return *name == 'o' ? &object_file : &case_file;
}
#define SEEK_SET 0
#define SEEK_END 2
static int fseek(FILE *file, long offset, int from) {
    file->position = (from == SEEK_END ? file->size : 0) + offset;
    return file->position > file->size;
}
static long ftell(FILE *file) { return file->position; }
static size_t fread(void *dst, size_t size, size_t count, FILE *file) {
    if (size != 1 || count > file->size - file->position) return 0;
    memcpy(dst, file->data + file->position, count);
    file->position += count;
    return count;
}
static void fclose(FILE *file) {}

static void put(char c) { __asm__ volatile("outb %0, $0xe9" : : "a"(c)); }
#define fputc(c, stream) put(c)
#define fputs(s, stream) printf("%s", s)
#define fprintf(stream, ...) printf(__VA_ARGS__)
#define printf(...) snprintf(NULL, 0, __VA_ARGS__)

static void emit(char **buffer, size_t *room, char c) {
    if (!*buffer) put(c);
    else if (*room > 1) {
        *(*buffer)++ = c;
        --*room;
    }
}

static void snprintf(char *buffer, size_t room, const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    for (; *fmt; ++fmt) {
        if (*fmt != '%') {
            emit(&buffer, &room, *fmt);
            continue;
        }
        if (*++fmt == 's') {
            const char *s = va_arg(args, const char *);
            while (*s) emit(&buffer, &room, *s++);
            continue;
        }
        unsigned width = 0;
        while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        int wide = *fmt == 'l' || *fmt == 'z';
        if (wide) ++fmt;
        uint64_t value = wide ? va_arg(args, uint64_t) : va_arg(args, unsigned);
        if (*fmt == 'd' && (int64_t)value < 0) {
            emit(&buffer, &room, '-');
            value = -value;
        }
        unsigned base = *fmt == 'x' ? 16 : 10;
        char digits[20];
        unsigned n = 0;
        do {
            digits[n++] = "0123456789abcdef"[value % base];
            value /= base;
        } while (value);
        while (width > n) {
            emit(&buffer, &room, '0');
            --width;
        }
        while (n) emit(&buffer, &room, digits[--n]);
    }
    va_end(args);
    if (room) *buffer = 0;
}

#include "../harness.c"

__attribute__((section(".entry")))
int boot(uintptr_t object, uintptr_t cases, uintptr_t end) {
    object_file = (FILE){(const uint8_t *)object, cases - object, 0};
    case_file = (FILE){(const uint8_t *)cases, end - cases, 0};
    next = end;
    char *argv[] = {"harness", "object", "cases", NULL};
    return main(3, argv);
}
