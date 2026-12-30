/* The memory functions a compiler may call, for a mod that has none of its own. */
#include <stddef.h>

#define WEAK __attribute__((weak))

WEAK void *memcpy(void *to, const void *from, size_t n)
{
    unsigned char *d = to;
    const unsigned char *s = from;

    while (n--) {
        *d++ = *s++;
    }
    return to;
}

WEAK void *memmove(void *to, const void *from, size_t n)
{
    unsigned char *d = to;
    const unsigned char *s = from;

    if (d < s) {
        return memcpy(to, from, n);
    }
    while (n--) {
        d[n] = s[n];
    }
    return to;
}

WEAK void *memset(void *to, int value, size_t n)
{
    unsigned char *d = to;

    while (n--) {
        *d++ = value;
    }
    return to;
}

WEAK int memcmp(const void *a, const void *b, size_t n)
{
    const unsigned char *x = a, *y = b;

    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return *x - *y;
        }
    }
    return 0;
}
