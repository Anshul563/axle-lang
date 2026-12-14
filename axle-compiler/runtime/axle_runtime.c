#define _POSIX_C_SOURCE 200809L

#include <inttypes.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "axle_runtime.h"
#include "axle_stdlib.h"
#include "axle_http.h"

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

struct axle_task {
    axle_task_poll_fn poll;
    struct axle_task *next;
    axle_arena *owner;
    unsigned char *frame;
    unsigned char *result;
    int32_t status;
    int32_t queued;
};

static _Thread_local axle_arena *axle_current_arena;
static _Thread_local axle_task *axle_task_queue_head;
static _Thread_local axle_task *axle_task_queue_tail;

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

static const char *axle_string_data(axle_string *text) {
    return text == NULL ? "" : (const char *)text->data;
}

static uint64_t axle_string_length(axle_string *text) {
    return text == NULL ? 0 : text->length;
}

void axle_log_builtin(int64_t level, axle_string *message) {
    if (level < AXLE_LOG_TRACE || level > AXLE_LOG_ERROR) {
        level = AXLE_LOG_INFO;
    }
    axle_log_write((axle_log_level)level, "%.*s",
                   (int)axle_string_length(message),
                   axle_string_data(message));
}

int32_t axle_time_monotonic_builtin(void) {
    int64_t value;
    return axle_time_monotonic_ms(&value) ? (int32_t)value : -1;
}

int32_t axle_time_unix_builtin(void) {
    int64_t value;
    return axle_time_unix_ms(&value) ? (int32_t)value : -1;
}

int32_t axle_time_sleep_builtin(int64_t milliseconds) {
    return axle_time_sleep_ms((uint64_t)(milliseconds < 0 ? 0 : milliseconds))
               ? 0
               : -1;
}

void *axle_json_parse_builtin(axle_string *text) {
    axle_json_error error;
    return axle_json_parse(axle_string_data(text), axle_string_length(text),
                           &error);
}

axle_string *axle_json_serialize_builtin(void *value) {
    size_t length = 0;
    char *text = axle_json_serialize((const axle_json *)value, &length);
    if (text == NULL) {
        return NULL;
    }
    axle_string *result = axle_alloc_string(length);
    memcpy(result->data, text, length);
    free(text);
    return result;
}

void *axle_json_object_builtin(void) { return axle_json_new_object(); }
void *axle_json_array_builtin(void) { return axle_json_new_array(); }
void *axle_json_string_builtin(axle_string *text) {
    return axle_json_new_string(axle_string_data(text), axle_string_length(text));
}
void *axle_json_number_builtin(int64_t value) {
    return axle_json_new_number((double)value);
}
void *axle_json_bool_builtin(int32_t value) {
    return axle_json_new_bool(value != 0);
}
int32_t axle_json_object_set_builtin(void *object, axle_string *key, void *child) {
    return axle_json_object_set((axle_json *)object,
                                axle_string_data(key),
                                (axle_json *)child)
               ? 1
               : 0;
}
void *axle_json_object_get_builtin(void *object, axle_string *key) {
    return (void *)axle_json_object_get((const axle_json *)object,
                                        axle_string_data(key));
}
int32_t axle_json_array_append_builtin(void *array, void *child) {
    return axle_json_array_append((axle_json *)array, (axle_json *)child)
               ? 1
               : 0;
}
void *axle_json_array_get_builtin(void *array, int64_t index) {
    if (index < 0) {
        return NULL;
    }
    return (void *)axle_json_array_get((const axle_json *)array,
                                       (size_t)index);
}

void *axle_map_new_builtin(void) { return axle_map_new(); }
int32_t axle_map_set_builtin(void *map, axle_string *key, int64_t value) {
    return axle_map_set((axle_map *)map, axle_string_data(key),
                        (void *)(uintptr_t)value)
               ? 1
               : 0;
}
int64_t axle_map_get_builtin(void *map, axle_string *key) {
    void *value = NULL;
    return axle_map_get((const axle_map *)map, axle_string_data(key), &value)
               ? (int64_t)(uintptr_t)value
               : 0;
}
int32_t axle_map_remove_builtin(void *map, axle_string *key) {
    return axle_map_remove((axle_map *)map, axle_string_data(key)) ? 1 : 0;
}
int64_t axle_map_size_builtin(void *map) {
    return (int64_t)axle_map_size((const axle_map *)map);
}

typedef struct axle_builder {
    unsigned char *data;
    uint64_t length;
    uint64_t capacity;
} axle_builder;

void *axle_builder_new_builtin(void) {
    axle_builder *builder = axle_alloc(sizeof(axle_builder));
    builder->data = NULL;
    builder->length = 0;
    builder->capacity = 0;
    return builder;
}

void *axle_builder_append_builtin(void *handle, axle_string *text) {
    axle_builder *builder = (axle_builder *)handle;
    uint64_t length = axle_string_length(text);
    if (length == 0) {
        return builder;
    }
    if (builder->length > UINT64_MAX - length) {
        axle_runtime_fatal("string builder length overflow");
    }
    uint64_t required = builder->length + length;
    if (required > builder->capacity) {
        uint64_t capacity = builder->capacity == 0 ? 32 : builder->capacity;
        while (capacity < required) {
            if (capacity > UINT64_MAX / 2) {
                capacity = required;
                break;
            }
            capacity *= 2;
        }
        builder->data = axle_realloc(builder->data, builder->capacity, capacity);
        builder->capacity = capacity;
    }
    memcpy(builder->data + builder->length, axle_string_data(text),
           (size_t)length);
    builder->length = required;
    return builder;
}

axle_string *axle_builder_to_string_builtin(void *handle) {
    axle_builder *builder = (axle_builder *)handle;
    axle_string *result = axle_alloc_string(builder->length);
    if (builder->length != 0) {
        memcpy(result->data, builder->data, (size_t)builder->length);
    }
    return result;
}

void *axle_set_new_builtin(void) { return axle_set_new(); }
int32_t axle_set_add_builtin(void *set, axle_string *key) {
    return axle_set_add((axle_set *)set, axle_string_data(key)) ? 1 : 0;
}
int32_t axle_set_contains_builtin(void *set, axle_string *key) {
    return axle_set_contains((const axle_set *)set, axle_string_data(key))
               ? 1
               : 0;
}
int32_t axle_set_remove_builtin(void *set, axle_string *key) {
    return axle_set_remove((axle_set *)set, axle_string_data(key)) ? 1 : 0;
}
int64_t axle_set_size_builtin(void *set) {
    return (int64_t)axle_set_size((const axle_set *)set);
}

int32_t axle_http_router_add_named_builtin(void *router,
                                           axle_string *method,
                                           axle_string *path,
                                           int64_t handler_id) {
    return axle_http_router_add_named((axle_http_router *)router,
                                      axle_string_data(method),
                                      axle_string_data(path),
                                      (uint64_t)(handler_id < 0 ? 0
                                                                : handler_id));
}

int32_t axle_http_server_run_builtin(void *router,
                                     axle_string *address,
                                     int64_t port) {
    return axle_http_server_run((axle_http_router *)router,
                                address == NULL ? NULL : axle_string_data(address),
                                port);
}

static axle_string *axle_string_from_bytes(const void *data, uint64_t length) {
    axle_string *text = axle_alloc_string(length);
    if (length != 0) {
        memcpy(text->data, data, (size_t)length);
    }
    return text;
}

axle_string *axle_http_request_method_builtin(void *request) {
    return axle_string_from_bytes(
        axle_http_request_method((const axle_http_request *)request),
        strlen(axle_http_request_method((const axle_http_request *)request)));
}

axle_string *axle_http_request_path_builtin(void *request) {
    return axle_string_from_bytes(
        axle_http_request_path((const axle_http_request *)request),
        strlen(axle_http_request_path((const axle_http_request *)request)));
}

axle_string *axle_http_request_body_builtin(void *request) {
    size_t length = 0;
    const unsigned char *body =
        axle_http_request_body((const axle_http_request *)request, &length);
    return axle_string_from_bytes(body, (uint64_t)length);
}

axle_string *axle_http_request_header_builtin(void *request,
                                               axle_string *name) {
    const char *value =
        axle_http_request_header((const axle_http_request *)request,
                                 axle_string_data(name));
    return axle_string_from_bytes(value == NULL ? "" : value,
                                  value == NULL ? 0 : strlen(value));
}

int32_t axle_http_response_status_builtin(void *response, int64_t status) {
    return axle_http_response_set_status((axle_http_response *)response,
                                         (unsigned)status);
}

int32_t axle_http_response_body_builtin(void *response, axle_string *body) {
    return axle_http_response_set_body((axle_http_response *)response,
                                       axle_string_data(body),
                                       axle_string_length(body));
}

int32_t axle_http_response_header_builtin(void *response,
                                           axle_string *name,
                                           axle_string *value) {
    return axle_http_response_set_header((axle_http_response *)response,
                                         axle_string_data(name),
                                         axle_string_data(value));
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

axle_task *axle_task_create(axle_task_poll_fn poll, uint64_t frame_size,
                            uint64_t result_size) {
    if (poll == NULL) {
        axle_runtime_fatal("task poll function cannot be null");
    }
    axle_task *task = axle_alloc(sizeof(*task));
    task->poll = poll;
    task->next = NULL;
    task->owner = axle_current_arena;
    task->frame = axle_alloc(frame_size);
    task->result = axle_alloc(result_size);
    memset(task->frame, 0, (size_t)frame_size);
    memset(task->result, 0, (size_t)result_size);
    task->status = 0;
    task->queued = 0;
    return task;
}

void *axle_task_frame(axle_task *task) {
    if (task == NULL) {
        axle_runtime_fatal("cannot access a null task");
    }
    return task->frame;
}

void *axle_task_result(axle_task *task) {
    if (task == NULL || task->status != 1) {
        return NULL;
    }
    return task->result;
}

void *axle_task_result_storage(axle_task *task) {
    if (task == NULL) {
        axle_runtime_fatal("cannot access a null task");
    }
    return task->result;
}

int32_t axle_task_ready(axle_task *task) {
    return task != NULL && task->status != 0;
}

int32_t axle_task_status(axle_task *task) {
    if (task == NULL) {
        return -1;
    }
    return task->status;
}

static void axle_task_enqueue(axle_task *task) {
    if (task->queued || task->status != 0) {
        return;
    }
    task->next = NULL;
    if (axle_task_queue_tail == NULL) {
        axle_task_queue_head = task;
    } else {
        axle_task_queue_tail->next = task;
    }
    axle_task_queue_tail = task;
    task->queued = 1;
}

void axle_task_spawn(axle_task *task) {
    if (task == NULL) {
        axle_runtime_fatal("cannot spawn a null task");
    }
    axle_task_enqueue(task);
}

static axle_task *axle_task_dequeue(void) {
    axle_task *task = axle_task_queue_head;
    if (task == NULL) {
        return NULL;
    }
    axle_task_queue_head = task->next;
    if (axle_task_queue_head == NULL) {
        axle_task_queue_tail = NULL;
    }
    task->next = NULL;
    task->queued = 0;
    return task;
}

static void axle_task_discard_arena(axle_arena *arena) {
    axle_task *previous = NULL;
    axle_task *task = axle_task_queue_head;
    axle_task_queue_tail = NULL;
    while (task != NULL) {
        axle_task *next = task->next;
        if (task->owner == arena) {
            task->queued = 0;
        } else {
            if (previous == NULL) {
                axle_task_queue_head = task;
            } else {
                previous->next = task;
            }
            previous = task;
            axle_task_queue_tail = task;
        }
        task->next = NULL;
        task = next;
    }
    if (previous == NULL) {
        axle_task_queue_head = NULL;
    }
}

int32_t axle_task_run(axle_task *target) {
    if (target == NULL) {
        return -1;
    }
    if (target->status != 0) {
        return target->status;
    }
    axle_task_enqueue(target);

    while (target->status == 0) {
        axle_task *task = axle_task_dequeue();
        if (task == NULL) {
            return -1;
        }
        if (task->status != 0) {
            continue;
        }
        int32_t poll_result = task->poll(task);
        if (poll_result > 0) {
            task->status = 1;
        } else if (poll_result < 0) {
            task->status = -1;
        } else {
            axle_task_enqueue(task);
        }
        if (target->status == 0 && axle_task_queue_head == NULL) {
            return -1;
        }
        if (target->status == 0) {
            const struct timespec delay = {.tv_sec = 0, .tv_nsec = 1000000};
            nanosleep(&delay, NULL);
        }
    }
    return target->status;
}

void *axle_task_run_result(axle_task *task) {
    if (axle_task_run(task) != 1) {
        axle_runtime_fatal("task failed or could not make progress");
    }
    return axle_task_result(task);
}

typedef struct {
    int64_t deadline_ms;
} axle_sleep_frame;

static int64_t axle_monotonic_milliseconds(void) {
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0) {
        axle_runtime_fatal("could not read monotonic clock");
    }
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

static int32_t axle_sleep_poll(axle_task *task) {
    axle_sleep_frame *frame = axle_task_frame(task);
    if (axle_monotonic_milliseconds() < frame->deadline_ms) {
        return 0;
    }
    *(int64_t *)axle_task_result_storage(task) = 0;
    return 1;
}

axle_task *axle_sleep_task(int64_t milliseconds) {
    if (milliseconds < 0) {
        axle_runtime_fatal("sleep duration cannot be negative");
    }
    axle_task *task = axle_task_create(axle_sleep_poll, sizeof(axle_sleep_frame),
                                       sizeof(int64_t));
    axle_sleep_frame *frame = axle_task_frame(task);
    int64_t now = axle_monotonic_milliseconds();
    frame->deadline_ms = milliseconds > INT64_MAX - now ? INT64_MAX : now + milliseconds;
    return task;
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
    axle_task_discard_arena(arena);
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
    axle_task_discard_arena(arena);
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

/* Newline-free variants used to print aggregate fields and elements inline. */
void axle_print_int_raw(int64_t value) {
    printf("%" PRId64, value);
}

void axle_print_bool_raw(int32_t value) {
    fputs(value ? "true" : "false", stdout);
}

void axle_print_string_raw(const unsigned char *data, uint64_t length) {
    if (length != 0) {
        fwrite(data, 1, (size_t)length, stdout);
    }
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

int64_t axle_string_index_of(
    const unsigned char *data,
    uint64_t text_length,
    const unsigned char *needle,
    uint64_t needle_length
) {
    if (needle_length == 0) {
        return 0;
    }
    if (needle_length > text_length) {
        return -1;
    }
    uint64_t last = text_length - needle_length;
    for (uint64_t index = 0; index <= last; index++) {
        if (memcmp(data + index, needle, (size_t)needle_length) == 0) {
            return (int64_t)index;
        }
    }
    return -1;
}
