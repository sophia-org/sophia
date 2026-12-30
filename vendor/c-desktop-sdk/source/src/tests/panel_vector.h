#include <assert.h>
#include <stdint.h>
#include <stdio.h>

/* Check the independent C literals against the pinned Session examples. */
static void vector(FILE *file, const uint8_t *bytes, size_t len)
{
    static const char digits[] = "0123456789abcdef";
    size_t i;
    for (i = 0; i < 4; ++i)
        assert(fgetc(file) == bytes[i]);
    assert(fgetc(file) == '\t');
    for (i = 0; i < len; ++i) {
        assert(fgetc(file) == digits[bytes[i] >> 4]);
        assert(fgetc(file) == digits[bytes[i] & 15]);
    }
    assert(fgetc(file) == '\n');
}
