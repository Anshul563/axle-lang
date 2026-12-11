#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    unsigned char *data;
    uint64_t length;
} axle_string;

typedef struct axle_arena_block {
    struct axle_arena_block *next;
    uint64_t used;
    uint64_t capacity;
    unsigned char data[];
} axle_arena_block;

typedef struct {
    axle_arena_block *head;
} axle_arena;

typedef struct {
    uint64_t element_size;
    uint64_t length;
    uint64_t capacity;
    unsigned char *data;
} axle_vector;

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

axle_arena *axle_arena_create(void) {
    axle_arena *arena = malloc(sizeof(axle_arena));
    if (arena == NULL) {
        fputs("axle: out of memory\n", stderr);
        abort();
    }
    arena->head = NULL;
    return arena;
}

void *axle_arena_alloc(axle_arena *arena, uint64_t size) {
    uint64_t capacity = size > 4096 ? size : 4096;
    axle_arena_block *block = malloc(sizeof(axle_arena_block) + capacity);
    if (block == NULL) {
        fputs("axle: out of memory\n", stderr);
        abort();
    }
    block->next = arena->head;
    block->used = size;
    block->capacity = capacity;
    arena->head = block;
    return block->data;
}

void axle_arena_reset(axle_arena *arena) {
    axle_arena_block *block = arena->head;
    while (block != NULL) {
        block->used = 0;
        block = block->next;
    }
}

void axle_arena_destroy(axle_arena *arena) {
    axle_arena_block *block = arena->head;
    while (block != NULL) {
        axle_arena_block *next = block->next;
        free(block);
        block = next;
    }
    free(arena);
}

axle_vector *axle_vec_create(uint64_t element_size, uint64_t initial_capacity) {
    axle_vector *vector = malloc(sizeof(axle_vector));
    if (vector == NULL) {
        fputs("axle: out of memory\n", stderr);
        abort();
    }
    vector->element_size = element_size;
    vector->length = 0;
    vector->capacity = initial_capacity;
    vector->data = malloc(initial_capacity == 0 ? 1 : element_size * initial_capacity);
    if (vector->data == NULL) {
        fputs("axle: out of memory\n", stderr);
        abort();
    }
    return vector;
}

void axle_vec_push(axle_vector *vector, const void *element) {
    if (vector->length == vector->capacity) {
        uint64_t new_capacity = vector->capacity == 0 ? 4 : vector->capacity * 2;
        unsigned char *data = realloc(vector->data,
                                      vector->element_size * new_capacity);
        if (data == NULL) {
            fputs("axle: out of memory\n", stderr);
            abort();
        }
        vector->data = data;
        vector->capacity = new_capacity;
    }
    memcpy(vector->data + vector->length * vector->element_size,
           element,
           (size_t)vector->element_size);
    vector->length++;
}

void *axle_vec_get(axle_vector *vector, int64_t index) {
    axle_check_bounds(index, vector->length);
    return vector->data + (uint64_t)index * vector->element_size;
}

uint64_t axle_vec_len(axle_vector *vector) {
    return vector->length;
}

void *axle_vec_pop(axle_vector *vector) {
    if (vector->length == 0) {
        fputs("axle: pop from empty vector\n", stderr);
        exit(1);
    }
    vector->length--;
    return vector->data + vector->length * vector->element_size;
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

unsigned char *axle_string_substring(
    const unsigned char *data,
    uint64_t text_length,
    int64_t start,
    int64_t length
) {
    if (start < 0 || length < 0 || (uint64_t)start > text_length
        || (uint64_t)length > text_length - (uint64_t)start) {
        fprintf(stderr, "axle: substring out of bounds\n");
        exit(1);
    }
    axle_string *result = axle_alloc_string((uint64_t)length);
    if (length != 0) {
        memcpy(result->data, data + (uint64_t)start, (size_t)length);
    }
    return (unsigned char *)result;
}
