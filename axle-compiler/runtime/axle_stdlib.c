#define _POSIX_C_SOURCE 200809L
#include "axle_stdlib.h"

#include <errno.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

struct axle_json {
    axle_json_type type;
    union {
        bool boolean;
        double number;
        struct {
            char *data;
            size_t length;
        } string;
        struct {
            struct axle_json **items;
            size_t length;
            size_t capacity;
        } array;
        struct {
            struct json_entry *items;
            size_t length;
            size_t capacity;
        } object;
    } as;
};

struct json_entry {
    char *key;
    size_t key_length;
    struct axle_json *value;
};

static axle_log_handler log_handler;
static void *log_context;

static bool valid_utf8(const char *text, size_t length) {
    size_t i = 0;
    while (i < length) {
        unsigned char first = (unsigned char)text[i++];
        if (first <= 0x7f) continue;

        unsigned count;
        unsigned codepoint;
        if (first >= 0xc2 && first <= 0xdf) {
            count = 1;
            codepoint = first & 0x1f;
        } else if (first >= 0xe0 && first <= 0xef) {
            count = 2;
            codepoint = first & 0x0f;
        } else if (first >= 0xf0 && first <= 0xf4) {
            count = 3;
            codepoint = first & 0x07;
        } else {
            return false;
        }
        if (length - i < count) return false;
        for (unsigned j = 0; j < count; ++j) {
            unsigned char next = (unsigned char)text[i++];
            if ((next & 0xc0) != 0x80) return false;
            codepoint = (codepoint << 6) | (next & 0x3f);
        }
        if ((count == 2 && codepoint < 0x800) ||
            (count == 3 && codepoint < 0x10000) ||
            (codepoint >= 0xd800 && codepoint <= 0xdfff) ||
            codepoint > 0x10ffff) {
            return false;
        }
    }
    return true;
}

void axle_log_set_handler(axle_log_handler handler, void *context) {
    log_handler = handler;
    log_context = context;
}

void axle_log_write(axle_log_level level, const char *format, ...) {
    static const char *const names[] = {"TRACE", "DEBUG", "INFO", "WARN",
                                         "ERROR"};
    if (format == NULL || level < AXLE_LOG_TRACE || level > AXLE_LOG_ERROR) {
        return;
    }

    va_list args;
    va_start(args, format);
    va_list copy;
    va_copy(copy, args);
    int needed = vsnprintf(NULL, 0, format, copy);
    va_end(copy);
    if (needed < 0) {
        va_end(args);
        return;
    }
    size_t allocation = (size_t)needed + 1;
    char local[512];
    char *message = allocation <= sizeof(local) ? local : malloc(allocation);
    if (message == NULL) {
        va_end(args);
        return;
    }
    (void)vsnprintf(message, allocation, format, args);
    va_end(args);
    if (log_handler != NULL) {
        log_handler(log_context, level, message);
    } else {
        (void)fprintf(stderr, "[%s] %s\n", names[level], message);
    }
    if (message != local) {
        free(message);
    }
}

static struct axle_json *json_alloc(axle_json_type type) {
    struct axle_json *value = calloc(1, sizeof(*value));
    if (value != NULL) {
        value->type = type;
    }
    return value;
}

axle_json *axle_json_new_null(void) { return json_alloc(AXLE_JSON_NULL); }

axle_json *axle_json_new_bool(bool value) {
    struct axle_json *result = json_alloc(AXLE_JSON_BOOL);
    if (result != NULL) {
        result->as.boolean = value;
    }
    return result;
}

axle_json *axle_json_new_number(double value) {
    if (!isfinite(value)) {
        return NULL;
    }
    struct axle_json *result = json_alloc(AXLE_JSON_NUMBER);
    if (result != NULL) {
        result->as.number = value;
    }
    return result;
}

axle_json *axle_json_new_string(const char *value, size_t length) {
    if ((value == NULL && length != 0) || length == SIZE_MAX ||
        !valid_utf8(value == NULL ? "" : value, length)) {
        return NULL;
    }
    struct axle_json *result = json_alloc(AXLE_JSON_STRING);
    if (result == NULL) {
        return NULL;
    }
    result->as.string.data = malloc(length + 1);
    if (result->as.string.data == NULL) {
        free(result);
        return NULL;
    }
    if (length != 0) {
        memcpy(result->as.string.data, value, length);
    }
    result->as.string.data[length] = '\0';
    result->as.string.length = length;
    return result;
}

axle_json *axle_json_new_array(void) { return json_alloc(AXLE_JSON_ARRAY); }
axle_json *axle_json_new_object(void) { return json_alloc(AXLE_JSON_OBJECT); }

void axle_json_free(axle_json *value) {
    if (value == NULL) {
        return;
    }
    if (value->type == AXLE_JSON_STRING) {
        free(value->as.string.data);
    } else if (value->type == AXLE_JSON_ARRAY) {
        for (size_t i = 0; i < value->as.array.length; ++i) {
            axle_json_free(value->as.array.items[i]);
        }
        free(value->as.array.items);
    } else if (value->type == AXLE_JSON_OBJECT) {
        for (size_t i = 0; i < value->as.object.length; ++i) {
            free(value->as.object.items[i].key);
            axle_json_free(value->as.object.items[i].value);
        }
        free(value->as.object.items);
    }
    free(value);
}

axle_json_type axle_json_get_type(const axle_json *value) {
    return value == NULL ? AXLE_JSON_NULL : value->type;
}

bool axle_json_get_bool(const axle_json *value, bool *out) {
    if (value == NULL || value->type != AXLE_JSON_BOOL || out == NULL) {
        return false;
    }
    *out = value->as.boolean;
    return true;
}

bool axle_json_get_number(const axle_json *value, double *out) {
    if (value == NULL || value->type != AXLE_JSON_NUMBER || out == NULL) {
        return false;
    }
    *out = value->as.number;
    return true;
}

bool axle_json_get_string(const axle_json *value, const char **out,
                          size_t *length) {
    if (value == NULL || value->type != AXLE_JSON_STRING || out == NULL) {
        return false;
    }
    *out = value->as.string.data;
    if (length != NULL) {
        *length = value->as.string.length;
    }
    return true;
}

static bool grow_array(void **items, size_t *capacity, size_t needed,
                       size_t element_size) {
    if (needed <= *capacity) {
        return true;
    }
    size_t next = *capacity == 0 ? 8 : *capacity;
    while (next < needed) {
        if (next > SIZE_MAX / 2) {
            return false;
        }
        next *= 2;
    }
    if (next > SIZE_MAX / element_size) {
        return false;
    }
    void *grown = realloc(*items, next * element_size);
    if (grown == NULL) {
        return false;
    }
    *items = grown;
    *capacity = next;
    return true;
}

size_t axle_json_array_size(const axle_json *array) {
    return array != NULL && array->type == AXLE_JSON_ARRAY
               ? array->as.array.length
               : 0;
}

const axle_json *axle_json_array_get(const axle_json *array, size_t index) {
    return array != NULL && array->type == AXLE_JSON_ARRAY &&
                   index < array->as.array.length
               ? array->as.array.items[index]
               : NULL;
}

bool axle_json_array_append(axle_json *array, axle_json *child) {
    if (array == NULL || array->type != AXLE_JSON_ARRAY || child == NULL ||
        array == child ||
        !grow_array((void **)&array->as.array.items,
                    &array->as.array.capacity, array->as.array.length + 1,
                    sizeof(*array->as.array.items))) {
        return false;
    }
    array->as.array.items[array->as.array.length++] = child;
    return true;
}

size_t axle_json_object_size(const axle_json *object) {
    return object != NULL && object->type == AXLE_JSON_OBJECT
               ? object->as.object.length
               : 0;
}

const axle_json *axle_json_object_get_n(const axle_json *object,
                                        const char *key, size_t key_length) {
    if (object == NULL || object->type != AXLE_JSON_OBJECT ||
        (key == NULL && key_length != 0)) {
        return NULL;
    }
    for (size_t i = 0; i < object->as.object.length; ++i) {
        const struct json_entry *entry = &object->as.object.items[i];
        if (entry->key_length == key_length &&
            (key_length == 0 || memcmp(entry->key, key, key_length) == 0)) {
            return entry->value;
        }
    }
    return NULL;
}

const axle_json *axle_json_object_get(const axle_json *object,
                                     const char *key) {
    return key == NULL ? NULL
                       : axle_json_object_get_n(object, key, strlen(key));
}

bool axle_json_object_set_n(axle_json *object, const char *key,
                            size_t key_length, axle_json *child) {
    if (object == NULL || object->type != AXLE_JSON_OBJECT || child == NULL ||
        object == child || (key == NULL && key_length != 0) ||
        !valid_utf8(key == NULL ? "" : key, key_length)) {
        return false;
    }
    for (size_t i = 0; i < object->as.object.length; ++i) {
        struct json_entry *entry = &object->as.object.items[i];
        if (entry->key_length == key_length &&
            (key_length == 0 || memcmp(entry->key, key, key_length) == 0)) {
            if (entry->value == child) return true;
            axle_json_free(entry->value);
            entry->value = child;
            return true;
        }
    }
    if (key_length == SIZE_MAX ||
        !grow_array((void **)&object->as.object.items,
                    &object->as.object.capacity, object->as.object.length + 1,
                    sizeof(*object->as.object.items))) {
        return false;
    }
    char *key_copy = malloc(key_length + 1);
    if (key_copy == NULL) {
        return false;
    }
    if (key_length != 0) {
        memcpy(key_copy, key, key_length);
    }
    key_copy[key_length] = '\0';
    struct json_entry *entry =
        &object->as.object.items[object->as.object.length++];
    entry->key = key_copy;
    entry->key_length = key_length;
    entry->value = child;
    return true;
}

bool axle_json_object_set(axle_json *object, const char *key,
                          axle_json *child) {
    return key != NULL &&
           axle_json_object_set_n(object, key, strlen(key), child);
}

struct parser {
    const char *text;
    size_t length;
    size_t offset;
    unsigned depth;
    axle_json_error *error;
};

static void parse_error(struct parser *parser, const char *message) {
    if (parser->error != NULL && parser->error->message[0] == '\0') {
        parser->error->offset = parser->offset;
        (void)snprintf(parser->error->message,
                       sizeof(parser->error->message), "%s", message);
    }
}

static void skip_space(struct parser *parser) {
    while (parser->offset < parser->length) {
        char c = parser->text[parser->offset];
        if (c != ' ' && c != '\t' && c != '\n' && c != '\r') {
            break;
        }
        ++parser->offset;
    }
}

static int hex_value(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

struct byte_buffer {
    char *data;
    size_t length;
    size_t capacity;
};

static bool buffer_append(struct byte_buffer *buffer, const char *data,
                          size_t length) {
    if (length > SIZE_MAX - buffer->length - 1 ||
        !grow_array((void **)&buffer->data, &buffer->capacity,
                    buffer->length + length + 1, 1)) {
        return false;
    }
    if (length != 0) {
        memcpy(buffer->data + buffer->length, data, length);
    }
    buffer->length += length;
    buffer->data[buffer->length] = '\0';
    return true;
}

static bool append_utf8(struct byte_buffer *buffer, unsigned codepoint) {
    char encoded[4];
    size_t length;
    if (codepoint <= 0x7f) {
        encoded[0] = (char)codepoint;
        length = 1;
    } else if (codepoint <= 0x7ff) {
        encoded[0] = (char)(0xc0 | (codepoint >> 6));
        encoded[1] = (char)(0x80 | (codepoint & 0x3f));
        length = 2;
    } else if (codepoint <= 0xffff) {
        encoded[0] = (char)(0xe0 | (codepoint >> 12));
        encoded[1] = (char)(0x80 | ((codepoint >> 6) & 0x3f));
        encoded[2] = (char)(0x80 | (codepoint & 0x3f));
        length = 3;
    } else {
        encoded[0] = (char)(0xf0 | (codepoint >> 18));
        encoded[1] = (char)(0x80 | ((codepoint >> 12) & 0x3f));
        encoded[2] = (char)(0x80 | ((codepoint >> 6) & 0x3f));
        encoded[3] = (char)(0x80 | (codepoint & 0x3f));
        length = 4;
    }
    return buffer_append(buffer, encoded, length);
}

static bool parse_hex_quad(struct parser *parser, unsigned *out) {
    if (parser->length - parser->offset < 4) {
        parse_error(parser, "incomplete Unicode escape");
        return false;
    }
    unsigned value = 0;
    for (unsigned i = 0; i < 4; ++i) {
        int digit = hex_value(parser->text[parser->offset++]);
        if (digit < 0) {
            parse_error(parser, "invalid Unicode escape");
            return false;
        }
        value = (value << 4) | (unsigned)digit;
    }
    *out = value;
    return true;
}

static bool parse_string_bytes(struct parser *parser, struct byte_buffer *out) {
    if (parser->offset >= parser->length ||
        parser->text[parser->offset++] != '"') {
        parse_error(parser, "expected string");
        return false;
    }
    while (parser->offset < parser->length) {
        unsigned char c = (unsigned char)parser->text[parser->offset++];
        if (c == '"') {
            if (!valid_utf8(out->data == NULL ? "" : out->data, out->length)) {
                parse_error(parser, "invalid UTF-8");
                return false;
            }
            return true;
        }
        if (c < 0x20) {
            parse_error(parser, "unescaped control character");
            return false;
        }
        if (c != '\\') {
            if (!buffer_append(out, (const char *)&parser->text[parser->offset - 1],
                               1)) {
                parse_error(parser, "out of memory");
                return false;
            }
            continue;
        }
        if (parser->offset >= parser->length) {
            parse_error(parser, "incomplete escape");
            return false;
        }
        char escaped = parser->text[parser->offset++];
        const char *simple = "\"\\/bfnrt";
        const char *decoded = "\"\\/\b\f\n\r\t";
        const char *found = strchr(simple, escaped);
        if (found != NULL) {
            char decoded_char = decoded[found - simple];
            if (!buffer_append(out, &decoded_char, 1)) {
                parse_error(parser, "out of memory");
                return false;
            }
        } else if (escaped == 'u') {
            unsigned codepoint;
            if (!parse_hex_quad(parser, &codepoint)) {
                return false;
            }
            if (codepoint >= 0xd800 && codepoint <= 0xdbff) {
                if (parser->length - parser->offset < 6 ||
                    parser->text[parser->offset] != '\\' ||
                    parser->text[parser->offset + 1] != 'u') {
                    parse_error(parser, "missing low surrogate");
                    return false;
                }
                parser->offset += 2;
                unsigned low;
                if (!parse_hex_quad(parser, &low)) {
                    return false;
                }
                if (low < 0xdc00 || low > 0xdfff) {
                    parse_error(parser, "invalid low surrogate");
                    return false;
                }
                codepoint = 0x10000 + ((codepoint - 0xd800) << 10) +
                            (low - 0xdc00);
            } else if (codepoint >= 0xdc00 && codepoint <= 0xdfff) {
                parse_error(parser, "unexpected low surrogate");
                return false;
            }
            if (!append_utf8(out, codepoint)) {
                parse_error(parser, "out of memory");
                return false;
            }
        } else {
            parse_error(parser, "invalid escape");
            return false;
        }
    }
    parse_error(parser, "unterminated string");
    return false;
}

static axle_json *parse_value(struct parser *parser);

static axle_json *parse_array(struct parser *parser) {
    ++parser->offset;
    axle_json *array = axle_json_new_array();
    if (array == NULL) {
        parse_error(parser, "out of memory");
        return NULL;
    }
    skip_space(parser);
    if (parser->offset < parser->length &&
        parser->text[parser->offset] == ']') {
        ++parser->offset;
        return array;
    }
    for (;;) {
        axle_json *child = parse_value(parser);
        if (child == NULL || !axle_json_array_append(array, child)) {
            axle_json_free(child);
            if (child != NULL) parse_error(parser, "out of memory");
            axle_json_free(array);
            return NULL;
        }
        skip_space(parser);
        if (parser->offset >= parser->length) break;
        char separator = parser->text[parser->offset++];
        if (separator == ']') return array;
        if (separator != ',') {
            parse_error(parser, "expected ',' or ']'");
            axle_json_free(array);
            return NULL;
        }
        skip_space(parser);
    }
    parse_error(parser, "unterminated array");
    axle_json_free(array);
    return NULL;
}

static axle_json *parse_object(struct parser *parser) {
    ++parser->offset;
    axle_json *object = axle_json_new_object();
    if (object == NULL) {
        parse_error(parser, "out of memory");
        return NULL;
    }
    skip_space(parser);
    if (parser->offset < parser->length &&
        parser->text[parser->offset] == '}') {
        ++parser->offset;
        return object;
    }
    for (;;) {
        struct byte_buffer key = {0};
        if (!parse_string_bytes(parser, &key)) {
            free(key.data);
            axle_json_free(object);
            return NULL;
        }
        skip_space(parser);
        if (parser->offset >= parser->length ||
            parser->text[parser->offset++] != ':') {
            free(key.data);
            parse_error(parser, "expected ':'");
            axle_json_free(object);
            return NULL;
        }
        skip_space(parser);
        axle_json *child = parse_value(parser);
        bool inserted = child != NULL &&
                        axle_json_object_set_n(object, key.data, key.length,
                                               child);
        free(key.data);
        if (!inserted) {
            axle_json_free(child);
            if (child != NULL) parse_error(parser, "out of memory");
            axle_json_free(object);
            return NULL;
        }
        skip_space(parser);
        if (parser->offset >= parser->length) break;
        char separator = parser->text[parser->offset++];
        if (separator == '}') return object;
        if (separator != ',') {
            parse_error(parser, "expected ',' or '}'");
            axle_json_free(object);
            return NULL;
        }
        skip_space(parser);
    }
    parse_error(parser, "unterminated object");
    axle_json_free(object);
    return NULL;
}

static axle_json *parse_number(struct parser *parser) {
    size_t start = parser->offset;
    if (parser->text[parser->offset] == '-') ++parser->offset;
    if (parser->offset >= parser->length) goto invalid;
    if (parser->text[parser->offset] == '0') {
        ++parser->offset;
        if (parser->offset < parser->length &&
            parser->text[parser->offset] >= '0' &&
            parser->text[parser->offset] <= '9') {
            goto invalid;
        }
    } else if (parser->text[parser->offset] >= '1' &&
               parser->text[parser->offset] <= '9') {
        while (parser->offset < parser->length &&
               parser->text[parser->offset] >= '0' &&
               parser->text[parser->offset] <= '9') {
            ++parser->offset;
        }
    } else {
        goto invalid;
    }
    if (parser->offset < parser->length &&
        parser->text[parser->offset] == '.') {
        ++parser->offset;
        if (parser->offset >= parser->length ||
            parser->text[parser->offset] < '0' ||
            parser->text[parser->offset] > '9') {
            goto invalid;
        }
        while (parser->offset < parser->length &&
               parser->text[parser->offset] >= '0' &&
               parser->text[parser->offset] <= '9') {
            ++parser->offset;
        }
    }
    if (parser->offset < parser->length &&
        (parser->text[parser->offset] == 'e' ||
         parser->text[parser->offset] == 'E')) {
        ++parser->offset;
        if (parser->offset < parser->length &&
            (parser->text[parser->offset] == '+' ||
             parser->text[parser->offset] == '-')) {
            ++parser->offset;
        }
        if (parser->offset >= parser->length ||
            parser->text[parser->offset] < '0' ||
            parser->text[parser->offset] > '9') {
            goto invalid;
        }
        while (parser->offset < parser->length &&
               parser->text[parser->offset] >= '0' &&
               parser->text[parser->offset] <= '9') {
            ++parser->offset;
        }
    }
    {
        size_t length = parser->offset - start;
        char *token = malloc(length + 1);
        if (token == NULL) {
            parse_error(parser, "out of memory");
            return NULL;
        }
        memcpy(token, parser->text + start, length);
        token[length] = '\0';
        char *end;
        double number = strtod(token, &end);
        bool valid = end == token + length && isfinite(number);
        free(token);
        if (!valid) {
            parse_error(parser, "number out of range");
            return NULL;
        }
        axle_json *result = axle_json_new_number(number);
        if (result == NULL) parse_error(parser, "out of memory");
        return result;
    }
invalid:
    parse_error(parser, "invalid number");
    return NULL;
}

static bool consume_literal(struct parser *parser, const char *literal) {
    size_t length = strlen(literal);
    if (parser->length - parser->offset < length ||
        memcmp(parser->text + parser->offset, literal, length) != 0) {
        return false;
    }
    parser->offset += length;
    return true;
}

static axle_json *parse_value(struct parser *parser) {
    skip_space(parser);
    if (parser->offset >= parser->length) {
        parse_error(parser, "expected value");
        return NULL;
    }
    if (parser->depth >= 256) {
        parse_error(parser, "maximum nesting depth exceeded");
        return NULL;
    }
    char c = parser->text[parser->offset];
    if (c == '[' || c == '{') {
        ++parser->depth;
        axle_json *result = c == '[' ? parse_array(parser) : parse_object(parser);
        --parser->depth;
        return result;
    }
    if (c == '"') {
        struct byte_buffer string = {0};
        if (!parse_string_bytes(parser, &string)) {
            free(string.data);
            return NULL;
        }
        axle_json *result = axle_json_new_string(string.data, string.length);
        free(string.data);
        if (result == NULL) parse_error(parser, "out of memory");
        return result;
    }
    if (c == 'n' && consume_literal(parser, "null")) {
        axle_json *result = axle_json_new_null();
        if (result == NULL) parse_error(parser, "out of memory");
        return result;
    }
    if (c == 't' && consume_literal(parser, "true")) {
        axle_json *result = axle_json_new_bool(true);
        if (result == NULL) parse_error(parser, "out of memory");
        return result;
    }
    if (c == 'f' && consume_literal(parser, "false")) {
        axle_json *result = axle_json_new_bool(false);
        if (result == NULL) parse_error(parser, "out of memory");
        return result;
    }
    if (c == '-' || (c >= '0' && c <= '9')) {
        return parse_number(parser);
    }
    parse_error(parser, "invalid value");
    return NULL;
}

axle_json *axle_json_parse(const char *text, size_t length,
                           axle_json_error *error) {
    if (error != NULL) {
        error->offset = 0;
        error->message[0] = '\0';
    }
    if (text == NULL) {
        if (error != NULL) (void)snprintf(error->message,
                                          sizeof(error->message),
                                          "input is NULL");
        return NULL;
    }
    struct parser parser = {text, length, 0, 0, error};
    axle_json *result = parse_value(&parser);
    if (result == NULL) return NULL;
    skip_space(&parser);
    if (parser.offset != length) {
        parse_error(&parser, "trailing characters");
        axle_json_free(result);
        return NULL;
    }
    return result;
}

static bool serialize_value(const axle_json *value, struct byte_buffer *out,
                            unsigned depth);

static bool serialize_string(const char *string, size_t length,
                             struct byte_buffer *out) {
    if (!buffer_append(out, "\"", 1)) return false;
    static const char hex[] = "0123456789abcdef";
    for (size_t i = 0; i < length; ++i) {
        unsigned char c = (unsigned char)string[i];
        const char *escape = NULL;
        switch (c) {
        case '"': escape = "\\\""; break;
        case '\\': escape = "\\\\"; break;
        case '\b': escape = "\\b"; break;
        case '\f': escape = "\\f"; break;
        case '\n': escape = "\\n"; break;
        case '\r': escape = "\\r"; break;
        case '\t': escape = "\\t"; break;
        default: break;
        }
        if (escape != NULL) {
            if (!buffer_append(out, escape, 2)) return false;
        } else if (c < 0x20) {
            char encoded[6] = {'\\', 'u', '0', '0', hex[c >> 4],
                               hex[c & 0x0f]};
            if (!buffer_append(out, encoded, sizeof(encoded))) return false;
        } else if (!buffer_append(out, (const char *)&string[i], 1)) {
            return false;
        }
    }
    return buffer_append(out, "\"", 1);
}

static bool serialize_value(const axle_json *value, struct byte_buffer *out,
                            unsigned depth) {
    if (value == NULL || depth > 256) return false;
    char number[32];
    switch (value->type) {
    case AXLE_JSON_NULL:
        return buffer_append(out, "null", 4);
    case AXLE_JSON_BOOL:
        return value->as.boolean ? buffer_append(out, "true", 4)
                                 : buffer_append(out, "false", 5);
    case AXLE_JSON_NUMBER: {
        int length = snprintf(number, sizeof(number), "%.17g",
                              value->as.number);
        return length > 0 && (size_t)length < sizeof(number) &&
               buffer_append(out, number, (size_t)length);
    }
    case AXLE_JSON_STRING:
        return serialize_string(value->as.string.data,
                                value->as.string.length, out);
    case AXLE_JSON_ARRAY:
        if (!buffer_append(out, "[", 1)) return false;
        for (size_t i = 0; i < value->as.array.length; ++i) {
            if (i != 0 && !buffer_append(out, ",", 1)) return false;
            if (!serialize_value(value->as.array.items[i], out, depth + 1))
                return false;
        }
        return buffer_append(out, "]", 1);
    case AXLE_JSON_OBJECT:
        if (!buffer_append(out, "{", 1)) return false;
        for (size_t i = 0; i < value->as.object.length; ++i) {
            const struct json_entry *entry = &value->as.object.items[i];
            if (i != 0 && !buffer_append(out, ",", 1)) return false;
            if (!serialize_string(entry->key, entry->key_length, out) ||
                !buffer_append(out, ":", 1) ||
                !serialize_value(entry->value, out, depth + 1)) {
                return false;
            }
        }
        return buffer_append(out, "}", 1);
    }
    return false;
}

char *axle_json_serialize(const axle_json *value, size_t *length) {
    struct byte_buffer output = {0};
    if (!serialize_value(value, &output, 0)) {
        free(output.data);
        return NULL;
    }
    if (length != NULL) *length = output.length;
    return output.data;
}

struct map_entry {
    char *key;
    void *value;
    unsigned char state;
};

struct axle_map {
    struct map_entry *entries;
    size_t capacity;
    size_t size;
    size_t tombstones;
};

struct axle_set {
    axle_map *map;
};

static uint64_t hash_key(const char *key) {
    uint64_t hash = UINT64_C(14695981039346656037);
    while (*key != '\0') {
        hash ^= (unsigned char)*key++;
        hash *= UINT64_C(1099511628211);
    }
    return hash;
}

static size_t map_find(const axle_map *map, const char *key, bool *found) {
    size_t mask = map->capacity - 1;
    size_t index = (size_t)hash_key(key) & mask;
    size_t first_tombstone = SIZE_MAX;
    for (;;) {
        const struct map_entry *entry = &map->entries[index];
        if (entry->state == 0) {
            *found = false;
            return first_tombstone == SIZE_MAX ? index : first_tombstone;
        }
        if (entry->state == 2) {
            if (first_tombstone == SIZE_MAX) first_tombstone = index;
        } else if (strcmp(entry->key, key) == 0) {
            *found = true;
            return index;
        }
        index = (index + 1) & mask;
    }
}

static bool map_rehash(axle_map *map, size_t capacity) {
    struct map_entry *entries = calloc(capacity, sizeof(*entries));
    if (entries == NULL) return false;
    struct map_entry *old = map->entries;
    size_t old_capacity = map->capacity;
    map->entries = entries;
    map->capacity = capacity;
    map->tombstones = 0;
    for (size_t i = 0; i < old_capacity; ++i) {
        if (old[i].state == 1) {
            bool found;
            size_t index = map_find(map, old[i].key, &found);
            map->entries[index] = old[i];
        }
    }
    free(old);
    return true;
}

axle_map *axle_map_new(void) {
    axle_map *map = calloc(1, sizeof(*map));
    if (map == NULL) return NULL;
    if (!map_rehash(map, 16)) {
        free(map);
        return NULL;
    }
    return map;
}

void axle_map_free(axle_map *map) {
    if (map == NULL) return;
    for (size_t i = 0; i < map->capacity; ++i) {
        if (map->entries[i].state == 1) free(map->entries[i].key);
    }
    free(map->entries);
    free(map);
}

size_t axle_map_size(const axle_map *map) { return map == NULL ? 0 : map->size; }

bool axle_map_set(axle_map *map, const char *key, void *value) {
    if (map == NULL || key == NULL) return false;
    if ((map->size + map->tombstones + 1) * 10 >= map->capacity * 7) {
        if (map->capacity > SIZE_MAX / 2 ||
            !map_rehash(map, map->capacity * 2)) {
            return false;
        }
    }
    bool found;
    size_t index = map_find(map, key, &found);
    if (found) {
        map->entries[index].value = value;
        return true;
    }
    char *copy = strdup(key);
    if (copy == NULL) return false;
    if (map->entries[index].state == 2) --map->tombstones;
    map->entries[index].key = copy;
    map->entries[index].value = value;
    map->entries[index].state = 1;
    ++map->size;
    return true;
}

bool axle_map_get(const axle_map *map, const char *key, void **value) {
    if (map == NULL || key == NULL || value == NULL) return false;
    bool found;
    size_t index = map_find(map, key, &found);
    if (!found) return false;
    *value = map->entries[index].value;
    return true;
}

bool axle_map_remove(axle_map *map, const char *key) {
    if (map == NULL || key == NULL) return false;
    bool found;
    size_t index = map_find(map, key, &found);
    if (!found) return false;
    free(map->entries[index].key);
    map->entries[index].key = NULL;
    map->entries[index].value = NULL;
    map->entries[index].state = 2;
    --map->size;
    ++map->tombstones;
    return true;
}

axle_set *axle_set_new(void) {
    axle_set *set = malloc(sizeof(*set));
    if (set == NULL) return NULL;
    set->map = axle_map_new();
    if (set->map == NULL) {
        free(set);
        return NULL;
    }
    return set;
}

void axle_set_free(axle_set *set) {
    if (set != NULL) {
        axle_map_free(set->map);
        free(set);
    }
}

size_t axle_set_size(const axle_set *set) {
    return set == NULL ? 0 : axle_map_size(set->map);
}

bool axle_set_add(axle_set *set, const char *key) {
    return set != NULL && axle_map_set(set->map, key, (void *)1);
}

bool axle_set_contains(const axle_set *set, const char *key) {
    void *ignored;
    return set != NULL && axle_map_get(set->map, key, &ignored);
}

bool axle_set_remove(axle_set *set, const char *key) {
    return set != NULL && axle_map_remove(set->map, key);
}

static bool clock_milliseconds(clockid_t clock_id, int64_t *milliseconds) {
    if (milliseconds == NULL) return false;
    struct timespec time;
    if (clock_gettime(clock_id, &time) != 0 ||
        time.tv_sec > INT64_MAX / 1000 ||
        time.tv_sec < INT64_MIN / 1000) {
        return false;
    }
    *milliseconds = (int64_t)time.tv_sec * 1000 + time.tv_nsec / 1000000;
    return true;
}

bool axle_time_monotonic_ms(int64_t *milliseconds) {
    return clock_milliseconds(CLOCK_MONOTONIC, milliseconds);
}

bool axle_time_unix_ms(int64_t *milliseconds) {
    return clock_milliseconds(CLOCK_REALTIME, milliseconds);
}

bool axle_time_sleep_ms(uint64_t milliseconds) {
    struct timespec request;
    request.tv_sec = (time_t)(milliseconds / 1000);
    request.tv_nsec = (long)((milliseconds % 1000) * 1000000);
    if ((uint64_t)request.tv_sec != milliseconds / 1000) return false;
    while (nanosleep(&request, &request) != 0) {
        if (errno != EINTR) return false;
    }
    return true;
}
