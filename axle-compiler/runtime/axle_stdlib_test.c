#include "axle_stdlib.h"

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void capture_log(void *context, axle_log_level level,
                        const char *message) {
    unsigned *calls = context;
    assert(level == AXLE_LOG_INFO);
    assert(strcmp(message, "runtime 4") == 0);
    ++*calls;
}

static void test_json(void) {
    const char input[] =
        "{\"name\":\"Axle\\nLang\",\"n\":-12.5e2,\"items\":[true,null,"
        "\"\\ud83d\\ude80\"],\"n\":3}";
    axle_json_error error;
    axle_json *value = axle_json_parse(input, sizeof(input) - 1, &error);
    if (value == NULL) {
        fprintf(stderr, "JSON parse error at %zu: %s\n", error.offset,
                error.message);
    }
    assert(value != NULL);
    assert(axle_json_get_type(value) == AXLE_JSON_OBJECT);
    assert(axle_json_object_size(value) == 3);

    const char *name;
    size_t name_length;
    assert(axle_json_get_string(axle_json_object_get(value, "name"), &name,
                                &name_length));
    assert(name_length == 9 && memcmp(name, "Axle\nLang", 9) == 0);
    double number;
    assert(axle_json_get_number(axle_json_object_get(value, "n"), &number));
    assert(number == 3.0);
    const axle_json *items = axle_json_object_get(value, "items");
    assert(axle_json_array_size(items) == 3);

    size_t serialized_length;
    char *serialized = axle_json_serialize(value, &serialized_length);
    assert(serialized != NULL && serialized_length > 0);
    axle_json *round_trip =
        axle_json_parse(serialized, serialized_length, &error);
    assert(round_trip != NULL);
    assert(axle_json_object_size(round_trip) == 3);
    assert(axle_json_array_size(axle_json_object_get(round_trip, "items")) ==
           3);
    free(serialized);
    axle_json_free(round_trip);
    axle_json_free(value);

    static const char *const invalid[] = {
        "", "[1,]", "{\"x\":}", "01", "\"\\q\"", "\"\\ud800\"",
        "true false", "1e", "NaN"};
    for (size_t i = 0; i < sizeof(invalid) / sizeof(invalid[0]); ++i) {
        assert(axle_json_parse(invalid[i], strlen(invalid[i]), &error) == NULL);
        assert(error.message[0] != '\0');
    }
    const char invalid_utf8[] = {'"', (char)0xc0, (char)0xaf, '"'};
    assert(axle_json_parse(invalid_utf8, sizeof(invalid_utf8), &error) == NULL);

    value = axle_json_new_object();
    axle_json *string = axle_json_new_string("x\0y", 3);
    assert(value != NULL && string != NULL);
    assert(axle_json_object_set_n(value, "k\0z", 3, string));
    assert(!axle_json_object_set(value, "self", value));
    assert(axle_json_object_get_n(value, "k\0z", 3) != NULL);
    serialized = axle_json_serialize(value, &serialized_length);
    assert(serialized != NULL);
    round_trip = axle_json_parse(serialized, serialized_length, &error);
    assert(round_trip != NULL);
    assert(axle_json_object_get_n(round_trip, "k\0z", 3) != NULL);
    free(serialized);
    axle_json_free(round_trip);
    axle_json_free(value);
}

static void test_map_set(void) {
    axle_map *map = axle_map_new();
    assert(map != NULL);
    assert(axle_map_set(map, "alpha", (void *)2));
    assert(axle_map_set(map, "beta", NULL));
    assert(axle_map_size(map) == 2);
    void *value = NULL;
    assert(axle_map_get(map, "alpha", &value) && value == (void *)2);
    assert(axle_map_get(map, "beta", &value) && value == NULL);
    assert(!axle_map_get(map, "missing", &value));
    assert(axle_map_set(map, "alpha", (void *)3));
    assert(axle_map_get(map, "alpha", &value) && value == (void *)3);
    for (int i = 0; i < 100; ++i) {
        char key[24];
        (void)snprintf(key, sizeof(key), "item-%d", i);
        assert(axle_map_set(map, key, (void *)(uintptr_t)(i + 1)));
    }
    for (int i = 0; i < 100; i += 2) {
        char key[24];
        (void)snprintf(key, sizeof(key), "item-%d", i);
        assert(axle_map_remove(map, key));
    }
    assert(!axle_map_remove(map, "missing"));
    assert(axle_map_size(map) == 52);
    axle_map_free(map);

    axle_set *set = axle_set_new();
    assert(set != NULL && axle_set_size(set) == 0);
    assert(axle_set_add(set, "one"));
    assert(axle_set_add(set, "one"));
    assert(axle_set_add(set, "two"));
    assert(axle_set_size(set) == 2);
    assert(axle_set_contains(set, "one"));
    assert(!axle_set_contains(set, "absent"));
    assert(axle_set_remove(set, "one"));
    assert(!axle_set_contains(set, "one"));
    assert(axle_set_size(set) == 1);
    axle_set_free(set);
}

static void test_log_time(void) {
    unsigned calls = 0;
    axle_log_set_handler(capture_log, &calls);
    axle_log_write(AXLE_LOG_INFO, "runtime %d", 4);
    axle_log_set_handler(NULL, NULL);
    assert(calls == 1);

    int64_t monotonic_before;
    int64_t monotonic_after;
    int64_t unix_ms;
    assert(axle_time_monotonic_ms(&monotonic_before));
    assert(axle_time_unix_ms(&unix_ms));
    assert(unix_ms > INT64_C(1600000000000));
    assert(axle_time_sleep_ms(2));
    assert(axle_time_monotonic_ms(&monotonic_after));
    assert(monotonic_after >= monotonic_before + 1);
    assert(!axle_time_monotonic_ms(NULL));
}

int main(void) {
    test_json();
    test_map_set();
    test_log_time();
    puts("axle stdlib tests passed");
    return 0;
}
