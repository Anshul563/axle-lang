#include "axle_runtime.h"

#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

int main(void) {
    axle_arena *request = axle_arena_create();
    axle_arena *nested = axle_arena_create();

    axle_arena *previous = axle_arena_enter(request);
    assert(previous == NULL);

    char *message = axle_alloc(6);
    assert((uintptr_t)message % _Alignof(max_align_t) == 0);
    memcpy(message, "axle", 5);
    char *expanded = axle_realloc(message, 6, 12);
    assert(strcmp(expanded, "axle") == 0);
    axle_free(expanded);
    char *large = axle_alloc(5000);
    large[4999] = '!';
    assert(large[4999] == '!');

    axle_arena *outer = axle_arena_enter(nested);
    assert(outer == request);
    uint64_t *nested_value = axle_alloc(sizeof(*nested_value));
    *nested_value = 42;
    axle_arena_leave(outer);
    uint64_t *outer_value = axle_alloc(sizeof(*outer_value));
    *outer_value = 17;
    assert(*outer_value == 17);
    assert(*nested_value == 42);

    axle_arena_reset(request);
    void *first = axle_alloc(8);
    axle_arena_reset(request);
    void *reused = axle_alloc(8);
    assert(first == reused);

    axle_arena_leave(previous);
    axle_arena_destroy(nested);
    axle_arena_destroy(request);
    return 0;
}
