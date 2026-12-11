#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    unsigned char *data;
    uint64_t length;
} axle_string;

void axle_check_bounds(int64_t index, uint64_t length) {
    if (index < 0 || (uint64_t)index >= length) {
        fprintf(stderr, "axle: index out of bounds: %" PRId64 " (length %" PRIu64 ")\n",
                index, length);
        exit(1);
    }
}

void axle_check_divisor(int64_t divisor) {
    if (divisor == 0) {
        fputs("axle: division or remainder by zero\n", stderr);
        exit(1);
    }
}

static axle_string *axle_alloc_string(uint64_t length) {
    axle_string *value = malloc(sizeof(axle_string));
    unsigned char *data = malloc(length == 0 ? 1 : (size_t)length);
    if (value == NULL || data == NULL) {
        fputs("axle: out of memory\n", stderr);
        abort();
    }
    value->data = data;
    value->length = length;
    return value;
}

void *axle_alloc(uint64_t size) {
    void *pointer = malloc(size == 0 ? 1 : (size_t)size);
    if (pointer == NULL) {
        fputs("axle: out of memory\n", stderr);
        abort();
    }
    return pointer;
}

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

unsigned char *axle_string_concat(
    const unsigned char *left,
    uint64_t left_length,
    const unsigned char *right,
    uint64_t right_length
) {
    axle_string *result = axle_alloc_string(left_length + right_length);
    if (left_length != 0) {
        memcpy(result->data, left, (size_t)left_length);
    }
    if (right_length != 0) {
        memcpy(result->data + left_length, right, (size_t)right_length);
    }
    return (unsigned char *)result;
}
