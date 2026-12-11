#include <inttypes.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "axle_runtime.h"

typedef struct {
    unsigned char *data;
    uint64_t length;
} axle_string;

typedef struct axle_arena_block {
    struct axle_arena_block *next;
    uint64_t used;
    uint64_t capacity;
    max_align_t alignment;
    unsigned char data[];
} axle_arena_block;

struct axle_arena {
    axle_arena_block *head;
    axle_arena_block *tail;
    axle_arena_block *current;
};

typedef struct {
    uint64_t element_size;
    uint64_t length;
    uint64_t capacity;
    unsigned char *data;
} axle_vector;

static _Thread_local axle_arena *axle_current_arena;

static void axle_runtime_fatal(const char *message) {
    fprintf(stderr, "axle: %s\n", message);
    abort();
}

static uint64_t axle_align_size(uint64_t size) {
    const uint64_t alignment = _Alignof(max_align_t);
    if (size == 0) {
        size = 1;
    }
    if (size > UINT64_MAX - (alignment - 1)) {
        axle_runtime_fatal("allocation size overflow");
    }
    return (size + alignment - 1) & ~(alignment - 1);
}

static axle_arena_block *axle_new_arena_block(uint64_t minimum_capacity) {
    uint64_t capacity = minimum_capacity > 4096 ? minimum_capacity : 4096;
    const size_t header_size = offsetof(axle_arena_block, data);
    if (capacity > SIZE_MAX - header_size) {
        axle_runtime_fatal("allocation size overflow");
    }
    axle_arena_block *block = malloc(header_size + (size_t)capacity);
    if (block == NULL) {
        axle_runtime_fatal("out of memory");
    }
    block->next = NULL;
    block->used = 0;
    block->capacity = capacity;
    return block;
}

static void *axle_arena_allocate_from(axle_arena_block *block, uint64_t size) {
    uint64_t aligned_used = block->used;
    if (aligned_used > block->capacity || size > block->capacity - aligned_used) {
        return NULL;
    }
    block->used = aligned_used + size;
    return block->data + aligned_used;
}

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
    axle_string *value = axle_alloc(sizeof(axle_string));
    unsigned char *data = axle_alloc(length == 0 ? 1 : length);
    value->data = data;
    value->length = length;
    return value;
}

void *axle_alloc(uint64_t size) {
    if (axle_current_arena == NULL) {
        axle_runtime_fatal("allocation requested without an active arena");
    }
    return axle_arena_alloc(axle_current_arena, size);
}

void *axle_realloc(void *pointer, uint64_t old_size, uint64_t new_size) {
    void *replacement = axle_alloc(new_size);
    if (pointer != NULL && old_size != 0 && new_size != 0) {
        uint64_t copy_size = old_size < new_size ? old_size : new_size;
        memcpy(replacement, pointer, (size_t)copy_size);
    }
    return replacement;
}

void axle_free(void *pointer) {
    (void)pointer;
}

axle_arena *axle_arena_create(void) {
    axle_arena *arena = malloc(sizeof(axle_arena));
    if (arena == NULL) {
        axle_runtime_fatal("out of memory");
    }
    arena->head = NULL;
    arena->tail = NULL;
    arena->current = NULL;
    return arena;
}

void *axle_arena_alloc(axle_arena *arena, uint64_t size) {
    if (arena == NULL) {
        axle_runtime_fatal("allocation requested from a null arena");
    }
    size = axle_align_size(size);

    axle_arena_block *block = arena->current == NULL
        ? arena->head
        : arena->current->next;
    while (block != NULL) {
        void *pointer = axle_arena_allocate_from(block, size);
        if (pointer != NULL) {
            arena->current = block;
            return pointer;
        }
        block = block->next;
    }

    block = axle_new_arena_block(size);
    if (arena->tail == NULL) {
        arena->head = block;
    } else {
        arena->tail->next = block;
    }
    arena->tail = block;
    arena->current = block;
    return axle_arena_allocate_from(block, size);
}

axle_arena *axle_arena_enter(axle_arena *arena) {
    axle_arena *previous = axle_current_arena;
    axle_current_arena = arena;
    return previous;
}

void axle_arena_leave(axle_arena *previous) {
    axle_current_arena = previous;
}

void axle_arena_reset(axle_arena *arena) {
    if (arena == NULL) {
        axle_runtime_fatal("cannot reset a null arena");
    }
    axle_arena_block *block = arena->head;
    while (block != NULL) {
        block->used = 0;
        block = block->next;
    }
    arena->current = arena->head;
}

void axle_arena_destroy(axle_arena *arena) {
    if (arena == NULL) {
        return;
    }
    if (axle_current_arena == arena) {
        axle_current_arena = NULL;
    }
    axle_arena_block *block = arena->head;
    while (block != NULL) {
        axle_arena_block *next = block->next;
        free(block);
        block = next;
    }
    free(arena);
}

axle_vector *axle_vec_create(uint64_t element_size, uint64_t initial_capacity) {
    if (element_size == 0) {
        axle_runtime_fatal("vector element size cannot be zero");
    }
    if (initial_capacity != 0 && element_size > UINT64_MAX / initial_capacity) {
        axle_runtime_fatal("vector capacity overflow");
    }
    axle_vector *vector = axle_alloc(sizeof(axle_vector));
    vector->element_size = element_size;
    vector->length = 0;
    vector->capacity = initial_capacity;
    vector->data = axle_alloc(initial_capacity == 0 ? 1 : element_size * initial_capacity);
    return vector;
}

void axle_vec_push(axle_vector *vector, const void *element) {
    if (vector->length == vector->capacity) {
        if (vector->capacity > UINT64_MAX / 2) {
            axle_runtime_fatal("vector capacity overflow");
        }
        uint64_t new_capacity = vector->capacity == 0 ? 4 : vector->capacity * 2;
        if (vector->element_size > UINT64_MAX / new_capacity) {
            axle_runtime_fatal("vector capacity overflow");
        }
        uint64_t old_bytes = vector->element_size * vector->length;
        uint64_t new_bytes = vector->element_size * new_capacity;
        unsigned char *data = axle_realloc(vector->data, old_bytes, new_bytes);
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
    if (left_length > UINT64_MAX - right_length) {
        axle_runtime_fatal("string length overflow");
    }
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
