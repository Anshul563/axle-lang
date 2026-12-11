#ifndef AXLE_STDLIB_H
#define AXLE_STDLIB_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    AXLE_LOG_TRACE = 0,
    AXLE_LOG_DEBUG,
    AXLE_LOG_INFO,
    AXLE_LOG_WARN,
    AXLE_LOG_ERROR
} axle_log_level;

typedef void (*axle_log_handler)(void *context, axle_log_level level,
                                 const char *message);

/* The callback and context are borrowed and are not synchronized. */
void axle_log_set_handler(axle_log_handler handler, void *context);
void axle_log_write(axle_log_level level, const char *format, ...);

typedef struct axle_json axle_json;

typedef enum {
    AXLE_JSON_NULL,
    AXLE_JSON_BOOL,
    AXLE_JSON_NUMBER,
    AXLE_JSON_STRING,
    AXLE_JSON_ARRAY,
    AXLE_JSON_OBJECT
} axle_json_type;

typedef struct {
    size_t offset;
    char message[96];
} axle_json_error;

/* Parsed and constructed values are owned by the caller until freed. */
axle_json *axle_json_parse(const char *text, size_t length,
                           axle_json_error *error);
char *axle_json_serialize(const axle_json *value, size_t *length);
void axle_json_free(axle_json *value);

axle_json *axle_json_new_null(void);
axle_json *axle_json_new_bool(bool value);
axle_json *axle_json_new_number(double value);
/* JSON string bytes and object keys must be valid UTF-8. */
axle_json *axle_json_new_string(const char *value, size_t length);
axle_json *axle_json_new_array(void);
axle_json *axle_json_new_object(void);
axle_json_type axle_json_get_type(const axle_json *value);
bool axle_json_get_bool(const axle_json *value, bool *out);
bool axle_json_get_number(const axle_json *value, double *out);
bool axle_json_get_string(const axle_json *value, const char **out,
                          size_t *length);
size_t axle_json_array_size(const axle_json *array);
const axle_json *axle_json_array_get(const axle_json *array, size_t index);
/* On success, array/object insertion takes ownership of child. Values must be
 * acyclic; borrowed child pointers must not be reinserted into their parent. */
bool axle_json_array_append(axle_json *array, axle_json *child);
const axle_json *axle_json_object_get(const axle_json *object, const char *key);
const axle_json *axle_json_object_get_n(const axle_json *object,
                                        const char *key, size_t key_length);
size_t axle_json_object_size(const axle_json *object);
bool axle_json_object_set(axle_json *object, const char *key,
                          axle_json *child);
bool axle_json_object_set_n(axle_json *object, const char *key,
                            size_t key_length, axle_json *child);

typedef struct axle_map axle_map;
typedef struct axle_set axle_set;

/* Map keys are copied. Values are opaque, borrowed pointers (including NULL). */
axle_map *axle_map_new(void);
void axle_map_free(axle_map *map);
size_t axle_map_size(const axle_map *map);
bool axle_map_set(axle_map *map, const char *key, void *value);
bool axle_map_get(const axle_map *map, const char *key, void **value);
bool axle_map_remove(axle_map *map, const char *key);

/* Set keys are copied. */
axle_set *axle_set_new(void);
void axle_set_free(axle_set *set);
size_t axle_set_size(const axle_set *set);
bool axle_set_add(axle_set *set, const char *key);
bool axle_set_contains(const axle_set *set, const char *key);
bool axle_set_remove(axle_set *set, const char *key);

/* Time outputs are milliseconds; return false if the POSIX call fails. */
bool axle_time_monotonic_ms(int64_t *milliseconds);
bool axle_time_unix_ms(int64_t *milliseconds);
bool axle_time_sleep_ms(uint64_t milliseconds);

#ifdef __cplusplus
}
#endif

#endif
