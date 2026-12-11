#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

void axle_print_int(int64_t value) {
    printf("%" PRId64 "\n", value);
}

void axle_print_bool(int32_t value) {
    fputs(value ? "true\n" : "false\n", stdout);
}

void axle_print_string(const unsigned char *data, uint64_t length) {
    if (length != 0) {
        fwrite(data, 1, (size_t)length, stdout);
    }
    fputc('\n', stdout);
}

int32_t axle_string_equal(
    const unsigned char *left,
    uint64_t left_length,
    const unsigned char *right,
    uint64_t right_length
) {
    return left_length == right_length
        && (left_length == 0 || memcmp(left, right, (size_t)left_length) == 0);
}
