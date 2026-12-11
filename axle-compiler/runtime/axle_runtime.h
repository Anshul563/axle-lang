#ifndef AXLE_RUNTIME_H
#define AXLE_RUNTIME_H

#include <stdint.h>

typedef struct axle_arena axle_arena;
typedef struct axle_task axle_task;
/* Return zero to yield, positive when complete, or negative on failure. */
typedef int32_t (*axle_task_poll_fn)(axle_task *task);

axle_arena *axle_arena_create(void);
void *axle_arena_alloc(axle_arena *arena, uint64_t size);
void axle_arena_reset(axle_arena *arena);
void axle_arena_destroy(axle_arena *arena);
axle_arena *axle_arena_enter(axle_arena *arena);
void axle_arena_leave(axle_arena *previous);

void *axle_alloc(uint64_t size);
void *axle_realloc(void *pointer, uint64_t old_size, uint64_t new_size);
void axle_free(void *pointer);

axle_task *axle_task_create(axle_task_poll_fn poll, uint64_t frame_size,
                            uint64_t result_size);
void *axle_task_frame(axle_task *task);
/* The result storage is writable while polling; result is available after completion. */
void *axle_task_result(axle_task *task);
void *axle_task_result_storage(axle_task *task);
int32_t axle_task_ready(axle_task *task);
int32_t axle_task_status(axle_task *task);
void axle_task_spawn(axle_task *task);
int32_t axle_task_run(axle_task *task);
void *axle_task_run_result(axle_task *task);
axle_task *axle_sleep_task(int64_t milliseconds);

#endif
