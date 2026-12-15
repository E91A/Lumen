#include <stddef.h>
#include <stdint.h>
#include <intrin.h>
#pragma intrinsic(__movsb, __movsq, __stosb, __stosq)

static void copy_forward(unsigned char *dst, const unsigned char *src, size_t count) {
    if (count >= 64) {
        const size_t body = count & ~(size_t)7;
        __movsq((uint64_t *)dst, (const uint64_t *)src, body / 8);
        dst += body;
        src += body;
        count -= body;
    }
    if (count)
        __movsb(dst, src, count);
}

void *memcpy(void *restrict dst, const void *restrict src, size_t count) {
    copy_forward(dst, src, count);
    return dst;
}

void *memmove(void *dst, const void *src, size_t count) {
    if (dst == src)
        return dst;
    if ((uintptr_t)dst < (uintptr_t)src || (uintptr_t)dst - (uintptr_t)src >= count) {
        copy_forward(dst, src, count);
    } else {
        unsigned char *out = dst;
        const unsigned char *in = src;
        while (count) {
            --count;
            out[count] = in[count];
        }
    }
    return dst;
}

void *memset(void *dst, int value, size_t count) {
    unsigned char *out = dst;
    if (count >= 64) {
        const size_t body = count & ~(size_t)7;
        const uint64_t word = (unsigned char)value * UINT64_C(0x0101010101010101);
        __stosq((uint64_t *)out, word, body / 8);
        out += body;
        count -= body;
    }
    if (count)
        __stosb(out, (unsigned char)value, count);
    return dst;
}

int memcmp(const void *a, const void *b, size_t count) {
    const unsigned char *left = a, *right = b;
    for (size_t n = 0; n < count; ++n) {
        if (left[n] != right[n])
            return (int)left[n] - (int)right[n];
    }
    return 0;
}

void *memchr(const void *src, int value, size_t count) {
    const unsigned char *bytes = src;
    for (size_t n = 0; n < count; ++n) {
        if (bytes[n] == (unsigned char)value)
            return (void *)(bytes + n);
    }
    return NULL;
}

size_t strlen(const char *text) {
    const char *end = text;
    while (*end)
        ++end;
    return (size_t)(end - text);
}

int strcmp(const char *a, const char *b) {
    while (*a && *a == *b) {
        ++a;
        ++b;
    }
    return (int)(unsigned char)*a - (int)(unsigned char)*b;
}

char *strchr(const char *text, int ch) {
    for (;;) {
        if (*text == (char)ch)
            return (char *)text;
        if (!*text)
            return NULL;
        ++text;
    }
}

char *strrchr(const char *text, int ch) {
    const char *last = NULL;
    do {
        if (*text == (char)ch)
            last = text;
    } while (*text++);
    return (char *)last;
}

char *strstr(const char *text, const char *needle) {
    if (!*needle)
        return (char *)text;
    for (; *text; ++text) {
        size_t i = 0;
        while (needle[i] && text[i] == needle[i])
            ++i;
        if (!needle[i])
            return (char *)text;
    }
    return NULL;
}
