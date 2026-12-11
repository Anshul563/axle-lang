#ifndef AXLE_RUNTIME_H
#define AXLE_RUNTIME_H

#include <stdint.h>

typedef struct axle_arena axle_arena;

axle_arena *axle_arena_create(void);
void *axle_arena_alloc(axle_arena *arena, uint64_t size);
void axle_arena_reset(axle_arena *arena);
void axle_arena_destroy(axle_arena *arena);
axle_arena *axle_arena_enter(axle_arena *arena);
void axle_arena_leave(axle_arena *previous);

void *axle_alloc(uint64_t size);
void *axle_realloc(void *pointer, uint64_t old_size, uint64_t new_size);
void axle_free(void *pointer);

#endif
