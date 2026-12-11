#include "axle_runtime.h"

#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    int32_t polls;
    int32_t poll_limit;
    int64_t value;
} test_task_frame;

static int32_t poll_test_task(axle_task *task) {
    test_task_frame *frame = axle_task_frame(task);
    frame->polls++;
    if (frame->polls < frame->poll_limit) {
        return 0;
    }
    *(int64_t *)axle_task_result_storage(task) = frame->value;
    return 1;
}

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

    axle_task *first_task = axle_task_create(poll_test_task, sizeof(test_task_frame),
                                             sizeof(int64_t));
    axle_task *second_task = axle_task_create(poll_test_task, sizeof(test_task_frame),
                                              sizeof(int64_t));
    test_task_frame *first_frame = axle_task_frame(first_task);
    first_frame->poll_limit = 4;
    first_frame->value = 100;
    test_task_frame *second_frame = axle_task_frame(second_task);
    second_frame->poll_limit = 2;
    second_frame->value = 200;
    axle_task_spawn(first_task);
    axle_task_spawn(second_task);
    assert(!axle_task_ready(first_task));
    assert(axle_task_run(first_task) == 1);
    assert(axle_task_status(second_task) == 1);
    assert(*(int64_t *)axle_task_result(first_task) == 100);
    assert(*(int64_t *)axle_task_result(second_task) == 200);

    axle_task *pending_task = axle_task_create(poll_test_task, sizeof(test_task_frame),
                                               sizeof(int64_t));
    ((test_task_frame *)axle_task_frame(pending_task))->poll_limit = 100;
    axle_task_spawn(pending_task);
    axle_arena_reset(request);

    axle_task *after_reset = axle_task_create(poll_test_task, sizeof(test_task_frame),
                                              sizeof(int64_t));
    test_task_frame *after_reset_frame = axle_task_frame(after_reset);
    after_reset_frame->poll_limit = 1;
    after_reset_frame->value = 300;
    assert(axle_task_run(after_reset) == 1);
    assert(*(int64_t *)axle_task_result(after_reset) == 300);

    axle_arena_leave(previous);
    axle_arena_destroy(nested);
    axle_arena_destroy(request);
    return 0;
}
