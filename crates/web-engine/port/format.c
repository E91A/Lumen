#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <limits.h>

typedef struct {
    char *data;
    size_t size;
    size_t count;
} Buffer;

static void append(Buffer *b, char c) {
    if (b->size && b->count < b->size - 1)
        b->data[b->count] = c;
    ++b->count;
}

static int width(const char **format) {
    int value = 0;
    while (**format >= '0' && **format <= '9') {
        if (value < 65536)
            value = value * 10 + (**format - '0');
        ++*format;
    }
    return value < 65536 ? value : 65536;
}

int __stdio_common_vsprintf(uint64_t options, char *out, size_t capacity, const char *format,
                            void *locale, va_list args) {
    (void)options;
    (void)locale;
    Buffer b = {out, out ? capacity : 0, 0};
    while (*format) {
        char c = *format++;
        if (c != '%') {
            append(&b, c);
            continue;
        }
        if (*format == '%') {
            ++format;
            append(&b, '%');
            continue;
        }
        int plus = 0, left = 0, zero = 0;
        while (*format == '-' || *format == '0' || *format == '+') {
            plus |= *format == '+';
            left |= *format == '-';
            zero |= *format == '0';
            ++format;
        }
        int pad;
        if (*format == '*') {
            ++format;
            pad = va_arg(args, int);
        } else
            pad = width(&format);
        if (pad > 65536 || pad < 0)
            pad = 0;
        int precision = -1;
        if (*format == '.') {
            ++format;
            if (*format == '*') {
                ++format;
                precision = va_arg(args, int);
            } else
                precision = width(&format);
        }
        int large = 0;
        if (*format == 'l') {
            ++format;
            if (*format == 'l') {
                ++format;
                large = 1;
            }
        } else if (*format == 'z' || *format == 't' || *format == 'j') {
            ++format;
            large = 1;
        } else if (*format == 'I' && format[1] == '6' && format[2] == '4') {
            format += 3;
            large = 1;
        }
        char spec = *format;
        if (!spec)
            break;
        ++format;
        char digits[66], sign = 0;
        const char *s = digits;
        int n = 0;
        if (spec == 's') {
            s = va_arg(args, const char *);
            if (!s)
                s = "(null)";
            while ((precision < 0 || n < precision) && n < 1048576 && s[n])
                ++n;
        } else if (spec == 'c') {
            digits[n++] = (char)va_arg(args, int);
        } else {
            int is_signed = spec == 'd' || spec == 'i';
            unsigned radix = spec == 'x' || spec == 'X' || spec == 'p' ? 16 : spec == 'o' ? 8 : 10;
            uint64_t value;
            if (is_signed) {
                int64_t number = large ? va_arg(args, int64_t) : va_arg(args, int);
                sign = number < 0 ? '-' : plus ? '+' : 0;
                value = number < 0 ? UINT64_C(0) - (uint64_t)number : (uint64_t)number;
            } else if (spec == 'p') {
                value = (uintptr_t)va_arg(args, void *);
            } else if (spec == 'x' || spec == 'X' || spec == 'u' || spec == 'o') {
                value = large ? va_arg(args, uint64_t) : va_arg(args, unsigned);
            } else {
                if (b.size)
                    b.data[0] = 0;
                return -1;
            }
            const char *alphabet = spec == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
            do {
                digits[65 - n++] = alphabet[value % radix];
                value /= radix;
            } while (value);
            s = digits + 66 - n;
        }
        int extra = pad - n - (sign != 0);
        if (!left && !zero)
            while (extra-- > 0)
                append(&b, ' ');
        if (sign)
            append(&b, sign);
        if (!left && zero)
            while (extra-- > 0)
                append(&b, '0');
        for (int i = 0; i < n; ++i)
            append(&b, s[i]);
        if (left)
            while (extra-- > 0)
                append(&b, ' ');
    }
    if (b.size)
        b.data[b.count < b.size ? b.count : b.size - 1] = 0;
    return b.count <= INT_MAX ? (int)b.count : -1;
}

void *__acrt_iob_func(unsigned index) {
    (void)index;
    return NULL;
}

int __stdio_common_vfprintf(uint64_t options, void *file, const char *format, void *locale,
                            va_list args) {
    (void)options;
    (void)file;
    (void)format;
    (void)locale;
    (void)args;
    return -1;
}
