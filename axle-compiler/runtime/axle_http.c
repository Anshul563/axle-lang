#define _POSIX_C_SOURCE 200809L

#include "axle_http.h"

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#define AXLE_HTTP_MAX_HEADERS 64U
#define AXLE_HTTP_MAX_RESPONSE_HEADERS 32U
#define AXLE_HTTP_MAX_ROUTES 1024U
#define AXLE_HTTP_MAX_CONNECTIONS 64U
#define AXLE_HTTP_MAX_HEADER_VALUE_BYTES 8192U
#define AXLE_HTTP_MAX_INPUT_BYTES \
    (AXLE_HTTP_MAX_HEADER_BYTES + AXLE_HTTP_MAX_BODY_BYTES)

typedef struct {
    char *name;
    char *value;
} http_header;

struct axle_http_request {
    char method[AXLE_HTTP_MAX_METHOD_BYTES + 1U];
    char path[AXLE_HTTP_MAX_PATH_BYTES + 1U];
    char target[AXLE_HTTP_MAX_PATH_BYTES + 1U];
    http_header headers[AXLE_HTTP_MAX_HEADERS];
    size_t header_count;
    unsigned char *body;
    size_t body_length;
};

struct axle_http_response {
    unsigned status;
    unsigned char *body;
    size_t body_length;
    http_header headers[AXLE_HTTP_MAX_RESPONSE_HEADERS];
    size_t header_count;
};

typedef struct {
    char *method;
    char *path;
    axle_http_handler_fn handler;
    void *context;
} http_route;

struct axle_http_router {
    http_route *routes;
    size_t route_count;
    size_t route_capacity;
};

typedef struct {
    int fd;
    unsigned char *input;
    size_t input_length;
    size_t input_capacity;
    unsigned char *output;
    size_t output_length;
    size_t output_offset;
} http_connection;

struct axle_http_server {
    int listener;
    axle_http_router *router;
    uint16_t port;
    http_connection connections[AXLE_HTTP_MAX_CONNECTIONS];
};

static int http_is_token(unsigned char ch) {
    if ((ch >= '0' && ch <= '9') || (ch >= 'A' && ch <= 'Z') ||
        (ch >= 'a' && ch <= 'z')) {
        return 1;
    }
    switch (ch) {
    case '!':
    case '#':
    case '$':
    case '%':
    case '&':
    case '\'':
    case '*':
    case '+':
    case '-':
    case '.':
    case '^':
    case '_':
    case '`':
    case '|':
    case '~':
        return 1;
    default:
        return 0;
    }
}

static int http_valid_token_string(const char *text, size_t max_length) {
    size_t length;

    if (text == NULL || (length = strlen(text)) == 0 || length > max_length) {
        return 0;
    }
    for (size_t i = 0; i < length; i++) {
        if (!http_is_token((unsigned char)text[i])) {
            return 0;
        }
    }
    return 1;
}

static int http_ascii_equal(const char *left, const char *right) {
    while (*left != '\0' && *right != '\0') {
        unsigned char a = (unsigned char)*left++;
        unsigned char b = (unsigned char)*right++;
        if (a >= 'A' && a <= 'Z') {
            a = (unsigned char)(a + ('a' - 'A'));
        }
        if (b >= 'A' && b <= 'Z') {
            b = (unsigned char)(b + ('a' - 'A'));
        }
        if (a != b) {
            return 0;
        }
    }
    return *left == '\0' && *right == '\0';
}

static char *http_copy_string(const char *value, size_t length) {
    char *copy = (char *)malloc(length + 1U);
    if (copy == NULL) {
        return NULL;
    }
    memcpy(copy, value, length);
    copy[length] = '\0';
    return copy;
}

static int http_find_header_end(const unsigned char *data, size_t length,
                                size_t *header_end) {
    for (size_t i = 0; i < length; i++) {
        if (data[i] == '\n' && (i == 0 || data[i - 1U] != '\r')) {
            return -1;
        }
        if (data[i] == '\r' && i + 1U < length && data[i + 1U] != '\n') {
            return -1;
        }
        if (i >= 3U && data[i - 3U] == '\r' && data[i - 2U] == '\n' &&
            data[i - 1U] == '\r' && data[i] == '\n') {
            *header_end = i + 1U;
            return 1;
        }
    }
    if (length > AXLE_HTTP_MAX_HEADER_BYTES) {
        return -2;
    }
    if (length != 0 && data[length - 1U] == '\r') {
        return 0;
    }
    return 0;
}

static void http_request_free_headers(axle_http_request *request) {
    for (size_t i = 0; i < request->header_count; i++) {
        free(request->headers[i].name);
        free(request->headers[i].value);
    }
}

static int http_parse_request_line(const unsigned char *data, size_t length,
                                   axle_http_request *request,
                                   size_t *line_end) {
    size_t end = 0;
    while (end + 1U < length &&
           !(data[end] == '\r' && data[end + 1U] == '\n')) {
        end++;
    }
    if (end + 1U >= length || end == 0) {
        return -1;
    }

    size_t first_space = 0;
    while (first_space < end && data[first_space] != ' ') {
        first_space++;
    }
    if (first_space == 0 || first_space > AXLE_HTTP_MAX_METHOD_BYTES ||
        first_space == end) {
        return -1;
    }
    for (size_t i = 0; i < first_space; i++) {
        if (!http_is_token(data[i])) {
            return -1;
        }
    }

    size_t target_start = first_space + 1U;
    size_t second_space = target_start;
    while (second_space < end && data[second_space] != ' ') {
        second_space++;
    }
    if (second_space == target_start || second_space == end ||
        second_space + 1U == end ||
        (end - (second_space + 1U) != sizeof("HTTP/1.1") - 1U) ||
        memcmp(data + second_space + 1U, "HTTP/1.1",
               sizeof("HTTP/1.1") - 1U) != 0) {
        return -1;
    }
    size_t target_length = second_space - target_start;
    if (target_length > AXLE_HTTP_MAX_PATH_BYTES || data[target_start] != '/') {
        return -1;
    }
    for (size_t i = 0; i < target_length; i++) {
        unsigned char ch = data[target_start + i];
        if (ch < 0x21U || ch > 0x7eU || ch == '#') {
            return -1;
        }
    }

    memcpy(request->method, data, first_space);
    request->method[first_space] = '\0';
    memcpy(request->target, data + target_start, target_length);
    request->target[target_length] = '\0';
    size_t path_length = 0;
    while (path_length < target_length &&
           data[target_start + path_length] != '?') {
        path_length++;
    }
    if (path_length == 0) {
        return -1;
    }
    memcpy(request->path, data + target_start, path_length);
    request->path[path_length] = '\0';
    *line_end = end + 2U;
    return 0;
}

static int http_parse_headers(const unsigned char *data, size_t start,
                              size_t header_end, axle_http_request *request,
                              size_t *body_length) {
    size_t cursor = start;
    size_t host_count = 0;
    size_t content_length_count = 0;
    *body_length = 0;

    while (cursor + 1U < header_end &&
           !(data[cursor] == '\r' && data[cursor + 1U] == '\n')) {
        size_t line_end = cursor;
        while (line_end + 1U < header_end &&
               !(data[line_end] == '\r' && data[line_end + 1U] == '\n')) {
            if (data[line_end] == '\n') {
                return -1;
            }
            line_end++;
        }
        if (line_end + 1U >= header_end || line_end == cursor ||
            request->header_count >= AXLE_HTTP_MAX_HEADERS) {
            return -1;
        }

        size_t colon = cursor;
        while (colon < line_end && data[colon] != ':') {
            if (!http_is_token(data[colon])) {
                return -1;
            }
            colon++;
        }
        if (colon == cursor || colon == line_end) {
            return -1;
        }
        for (size_t i = colon + 1U; i < line_end; i++) {
            unsigned char ch = data[i];
            if ((ch < 0x20U && ch != '\t') || ch == 0x7fU) {
                return -1;
            }
        }

        size_t value_start = colon + 1U;
        size_t value_end = line_end;
        while (value_start < value_end &&
               (data[value_start] == ' ' || data[value_start] == '\t')) {
            value_start++;
        }
        while (value_end > value_start &&
               (data[value_end - 1U] == ' ' || data[value_end - 1U] == '\t')) {
            value_end--;
        }

        http_header *header = &request->headers[request->header_count];
        header->name = http_copy_string((const char *)data + cursor,
                                        colon - cursor);
        header->value = http_copy_string((const char *)data + value_start,
                                         value_end - value_start);
        if (header->name == NULL || header->value == NULL) {
            free(header->name);
            free(header->value);
            header->name = NULL;
            header->value = NULL;
            return -3;
        }
        request->header_count++;

        if (http_ascii_equal(header->name, "host")) {
            host_count++;
            if (header->value[0] == '\0') {
                return -1;
            }
        } else if (http_ascii_equal(header->name, "content-length")) {
            content_length_count++;
            if (content_length_count > 1 || header->value[0] == '\0') {
                return -1;
            }
            size_t parsed = 0;
            for (const char *p = header->value; *p != '\0'; p++) {
                if (*p < '0' || *p > '9') {
                    return -1;
                }
                unsigned digit = (unsigned)(*p - '0');
                if (parsed > (SIZE_MAX - digit) / 10U) {
                    return -1;
                }
                parsed = parsed * 10U + digit;
                if (parsed > AXLE_HTTP_MAX_BODY_BYTES) {
                    return -2;
                }
            }
            *body_length = parsed;
        } else if (http_ascii_equal(header->name, "transfer-encoding")) {
            return -1;
        }
        cursor = line_end + 2U;
    }
    if (host_count != 1) {
        return -1;
    }
    return 0;
}

axle_http_parse_result axle_http_request_parse(const void *input, size_t length,
                                               size_t *consumed,
                                               axle_http_request **out_request) {
    if (consumed != NULL) {
        *consumed = 0;
    }
    if (out_request != NULL) {
        *out_request = NULL;
    }
    if ((input == NULL && length != 0) || consumed == NULL ||
        out_request == NULL) {
        return AXLE_HTTP_PARSE_INVALID;
    }

    const unsigned char *data = (const unsigned char *)input;
    size_t header_end = 0;
    int end_result = http_find_header_end(data, length, &header_end);
    if (end_result == -1) {
        return AXLE_HTTP_PARSE_INVALID;
    }
    if (end_result == -2) {
        return AXLE_HTTP_PARSE_TOO_LARGE;
    }
    if (end_result == 0) {
        return AXLE_HTTP_PARSE_INCOMPLETE;
    }
    if (header_end > AXLE_HTTP_MAX_HEADER_BYTES) {
        return AXLE_HTTP_PARSE_TOO_LARGE;
    }

    axle_http_request *request =
        (axle_http_request *)calloc(1, sizeof(*request));
    if (request == NULL) {
        return AXLE_HTTP_PARSE_INVALID;
    }
    size_t request_line_end = 0;
    if (http_parse_request_line(data, header_end, request,
                                &request_line_end) != 0) {
        free(request);
        return AXLE_HTTP_PARSE_INVALID;
    }

    size_t body_length = 0;
    int header_result = http_parse_headers(data, request_line_end, header_end,
                                           request, &body_length);
    if (header_result != 0) {
        http_request_free_headers(request);
        free(request);
        return header_result == -2 ? AXLE_HTTP_PARSE_TOO_LARGE
                                   : AXLE_HTTP_PARSE_INVALID;
    }
    if (length - header_end < body_length) {
        http_request_free_headers(request);
        free(request);
        return AXLE_HTTP_PARSE_INCOMPLETE;
    }

    if (body_length != 0) {
        request->body = (unsigned char *)malloc(body_length);
        if (request->body == NULL) {
            http_request_free_headers(request);
            free(request);
            return AXLE_HTTP_PARSE_INVALID;
        }
        memcpy(request->body, data + header_end, body_length);
    }
    request->body_length = body_length;
    *consumed = header_end + body_length;
    *out_request = request;
    return AXLE_HTTP_PARSE_COMPLETE;
}

void axle_http_request_destroy(axle_http_request *request) {
    if (request == NULL) {
        return;
    }
    http_request_free_headers(request);
    free(request->body);
    free(request);
}

const char *axle_http_request_method(const axle_http_request *request) {
    return request == NULL ? NULL : request->method;
}

const char *axle_http_request_path(const axle_http_request *request) {
    return request == NULL ? NULL : request->path;
}

const char *axle_http_request_target(const axle_http_request *request) {
    return request == NULL ? NULL : request->target;
}

const unsigned char *axle_http_request_body(const axle_http_request *request,
                                             size_t *length) {
    if (length != NULL) {
        *length = request == NULL ? 0 : request->body_length;
    }
    return request == NULL ? NULL : request->body;
}

const char *axle_http_request_header(const axle_http_request *request,
                                     const char *name) {
    if (request == NULL || name == NULL) {
        return NULL;
    }
    for (size_t i = 0; i < request->header_count; i++) {
        if (http_ascii_equal(request->headers[i].name, name)) {
            return request->headers[i].value;
        }
    }
    return NULL;
}

axle_http_response *axle_http_response_create(void) {
    axle_http_response *response =
        (axle_http_response *)calloc(1, sizeof(*response));
    if (response != NULL) {
        response->status = 200;
    }
    return response;
}

void axle_http_response_destroy(axle_http_response *response) {
    if (response == NULL) {
        return;
    }
    for (size_t i = 0; i < response->header_count; i++) {
        free(response->headers[i].name);
        free(response->headers[i].value);
    }
    free(response->body);
    free(response);
}

int axle_http_response_set_status(axle_http_response *response,
                                  unsigned status) {
    if (response == NULL || status < 100 || status > 599) {
        return -1;
    }
    response->status = status;
    return 0;
}

int axle_http_response_set_body(axle_http_response *response,
                                const void *body, size_t length) {
    if (response == NULL || (body == NULL && length != 0) ||
        length > AXLE_HTTP_MAX_BODY_BYTES) {
        return -1;
    }
    unsigned char *copy = NULL;
    if (length != 0) {
        copy = (unsigned char *)malloc(length);
        if (copy == NULL) {
            return -1;
        }
        memcpy(copy, body, length);
    }
    free(response->body);
    response->body = copy;
    response->body_length = length;
    return 0;
}

int axle_http_response_set_header(axle_http_response *response,
                                  const char *name, const char *value) {
    if (response == NULL || value == NULL ||
        !http_valid_token_string(name, AXLE_HTTP_MAX_HEADER_VALUE_BYTES) ||
        http_ascii_equal(name, "content-length") ||
        http_ascii_equal(name, "connection")) {
        return -1;
    }
    size_t value_length = strlen(value);
    if (value_length > AXLE_HTTP_MAX_HEADER_VALUE_BYTES) {
        return -1;
    }
    for (size_t i = 0; i < value_length; i++) {
        unsigned char ch = (unsigned char)value[i];
        if ((ch < 0x20U && ch != '\t') || ch == 0x7fU) {
            return -1;
        }
    }

    size_t index = response->header_count;
    for (size_t i = 0; i < response->header_count; i++) {
        if (http_ascii_equal(response->headers[i].name, name)) {
            index = i;
            break;
        }
    }
    if (index == response->header_count &&
        response->header_count >= AXLE_HTTP_MAX_RESPONSE_HEADERS) {
        return -1;
    }
    char *name_copy = http_copy_string(name, strlen(name));
    char *value_copy = http_copy_string(value, value_length);
    if (name_copy == NULL || value_copy == NULL) {
        free(name_copy);
        free(value_copy);
        return -1;
    }
    if (index < response->header_count) {
        free(response->headers[index].name);
        free(response->headers[index].value);
    } else {
        response->header_count++;
    }
    response->headers[index].name = name_copy;
    response->headers[index].value = value_copy;
    return 0;
}

static const char *http_reason_phrase(unsigned status) {
    switch (status) {
    case 200:
        return "OK";
    case 201:
        return "Created";
    case 204:
        return "No Content";
    case 301:
        return "Moved Permanently";
    case 302:
        return "Found";
    case 304:
        return "Not Modified";
    case 400:
        return "Bad Request";
    case 401:
        return "Unauthorized";
    case 403:
        return "Forbidden";
    case 404:
        return "Not Found";
    case 405:
        return "Method Not Allowed";
    case 413:
        return "Payload Too Large";
    case 415:
        return "Unsupported Media Type";
    case 500:
        return "Internal Server Error";
    case 501:
        return "Not Implemented";
    case 503:
        return "Service Unavailable";
    default:
        return "Unknown";
    }
}

size_t axle_http_response_size(const axle_http_response *response) {
    if (response == NULL) {
        return 0;
    }
    size_t size = 0;
    char status_line[64];
    int status_length = snprintf(status_line, sizeof(status_line),
                                 "HTTP/1.1 %u %s\r\n", response->status,
                                 http_reason_phrase(response->status));
    if (status_length < 0 || (size_t)status_length >= sizeof(status_line)) {
        return 0;
    }
    size = (size_t)status_length +
           sizeof("Content-Length: \r\nConnection: close\r\n\r\n") - 1U +
           response->body_length;
    char length_digits[32];
    int digits = snprintf(length_digits, sizeof(length_digits), "%zu",
                          response->body_length);
    if (digits < 0 || (size_t)digits >= sizeof(length_digits)) {
        return 0;
    }
    size += (size_t)digits;
    for (size_t i = 0; i < response->header_count; i++) {
        size_t name_length = strlen(response->headers[i].name);
        size_t value_length = strlen(response->headers[i].value);
        if (name_length > SIZE_MAX - value_length - 4U ||
            size > SIZE_MAX - name_length - value_length - 4U) {
            return 0;
        }
        size += name_length + value_length + 4U;
    }
    return size;
}

int axle_http_response_emit(const axle_http_response *response, void *buffer,
                            size_t capacity, size_t *written) {
    if (written != NULL) {
        *written = 0;
    }
    if (response == NULL || buffer == NULL || written == NULL) {
        return -1;
    }
    size_t needed = axle_http_response_size(response);
    if (needed == 0 || capacity < needed) {
        return -1;
    }
    unsigned char *out = (unsigned char *)buffer;
    size_t offset = 0;
    int count = snprintf((char *)out, capacity, "HTTP/1.1 %u %s\r\n",
                         response->status,
                         http_reason_phrase(response->status));
    if (count < 0 || (size_t)count >= capacity) {
        return -1;
    }
    offset = (size_t)count;
    for (size_t i = 0; i < response->header_count; i++) {
        count = snprintf((char *)out + offset, capacity - offset, "%s: %s\r\n",
                         response->headers[i].name,
                         response->headers[i].value);
        if (count < 0 || (size_t)count >= capacity - offset) {
            return -1;
        }
        offset += (size_t)count;
    }
    count = snprintf((char *)out + offset, capacity - offset,
                     "Content-Length: %zu\r\nConnection: close\r\n\r\n",
                     response->body_length);
    if (count < 0 || (size_t)count >= capacity - offset) {
        return -1;
    }
    offset += (size_t)count;
    if (response->body_length != 0) {
        memcpy(out + offset, response->body, response->body_length);
        offset += response->body_length;
    }
    *written = offset;
    return 0;
}

axle_http_router *axle_http_router_create(void) {
    return (axle_http_router *)calloc(1, sizeof(axle_http_router));
}

void axle_http_router_destroy(axle_http_router *router) {
    if (router == NULL) {
        return;
    }
    for (size_t i = 0; i < router->route_count; i++) {
        free(router->routes[i].method);
        free(router->routes[i].path);
    }
    free(router->routes);
    free(router);
}

static int http_valid_route_path(const char *path) {
    if (path == NULL || path[0] != '/' ||
        strlen(path) > AXLE_HTTP_MAX_PATH_BYTES ||
        strchr(path, '?') != NULL || strchr(path, '#') != NULL) {
        return 0;
    }
    for (const unsigned char *p = (const unsigned char *)path; *p != '\0'; p++) {
        if (*p < 0x21U || *p > 0x7eU) {
            return 0;
        }
    }
    return 1;
}

int axle_http_router_add(axle_http_router *router, const char *method,
                         const char *path, axle_http_handler_fn handler,
                         void *context) {
    if (router == NULL || !http_valid_token_string(method,
                                                    AXLE_HTTP_MAX_METHOD_BYTES) ||
        !http_valid_route_path(path) || handler == NULL ||
        router->route_count >= AXLE_HTTP_MAX_ROUTES) {
        return -1;
    }
    for (size_t i = 0; i < router->route_count; i++) {
        if (strcmp(router->routes[i].method, method) == 0 &&
            strcmp(router->routes[i].path, path) == 0) {
            return -1;
        }
    }
    if (router->route_count == router->route_capacity) {
        size_t capacity = router->route_capacity == 0 ? 8U
                                                      : router->route_capacity * 2U;
        if (capacity > AXLE_HTTP_MAX_ROUTES) {
            capacity = AXLE_HTTP_MAX_ROUTES;
        }
        http_route *routes =
            (http_route *)realloc(router->routes, capacity * sizeof(*routes));
        if (routes == NULL) {
            return -1;
        }
        router->routes = routes;
        router->route_capacity = capacity;
    }
    char *method_copy = http_copy_string(method, strlen(method));
    char *path_copy = http_copy_string(path, strlen(path));
    if (method_copy == NULL || path_copy == NULL) {
        free(method_copy);
        free(path_copy);
        return -1;
    }
    http_route *route = &router->routes[router->route_count++];
    route->method = method_copy;
    route->path = path_copy;
    route->handler = handler;
    route->context = context;
    return 0;
}

int axle_http_router_dispatch(const axle_http_router *router,
                              const axle_http_request *request,
                              axle_http_response *response) {
    if (router == NULL || request == NULL || response == NULL) {
        return -1;
    }
    for (size_t i = 0; i < router->route_count; i++) {
        const http_route *route = &router->routes[i];
        if (strcmp(route->method, request->method) == 0 &&
            strcmp(route->path, request->path) == 0) {
            return route->handler(request, response, route->context) == 0
                       ? 1
                       : -1;
        }
    }
    return 0;
}

static void http_connection_close(http_connection *connection) {
    if (connection->fd >= 0) {
        (void)close(connection->fd);
    }
    free(connection->input);
    free(connection->output);
    memset(connection, 0, sizeof(*connection));
    connection->fd = -1;
}

static int http_set_nonblocking(int fd) {
    int flags = fcntl(fd, F_GETFL, 0);
    return flags >= 0 && fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0 ? 0 : -1;
}

axle_http_server *axle_http_server_create(axle_http_router *router,
                                         const char *address, uint16_t port,
                                         int backlog) {
    if (router == NULL || backlog <= 0) {
        return NULL;
    }
    int listener = socket(AF_INET, SOCK_STREAM, 0);
    if (listener < 0) {
        return NULL;
    }
    int reuse = 1;
    (void)setsockopt(listener, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof(reuse));
    if (http_set_nonblocking(listener) != 0) {
        close(listener);
        return NULL;
    }

    struct sockaddr_in socket_address;
    memset(&socket_address, 0, sizeof(socket_address));
    socket_address.sin_family = AF_INET;
    socket_address.sin_port = htons(port);
    if (address == NULL) {
        socket_address.sin_addr.s_addr = htonl(INADDR_ANY);
    } else if (inet_pton(AF_INET, address, &socket_address.sin_addr) != 1) {
        close(listener);
        return NULL;
    }
    if (bind(listener, (struct sockaddr *)&socket_address,
             sizeof(socket_address)) != 0 ||
        listen(listener, backlog) != 0) {
        close(listener);
        return NULL;
    }
    socklen_t address_length = sizeof(socket_address);
    if (getsockname(listener, (struct sockaddr *)&socket_address,
                    &address_length) != 0) {
        close(listener);
        return NULL;
    }

    axle_http_server *server =
        (axle_http_server *)calloc(1, sizeof(*server));
    if (server == NULL) {
        close(listener);
        return NULL;
    }
    server->listener = listener;
    server->router = router;
    server->port = ntohs(socket_address.sin_port);
    for (size_t i = 0; i < AXLE_HTTP_MAX_CONNECTIONS; i++) {
        server->connections[i].fd = -1;
    }
    return server;
}

void axle_http_server_destroy(axle_http_server *server) {
    if (server == NULL) {
        return;
    }
    for (size_t i = 0; i < AXLE_HTTP_MAX_CONNECTIONS; i++) {
        http_connection_close(&server->connections[i]);
    }
    close(server->listener);
    free(server);
}

uint16_t axle_http_server_port(const axle_http_server *server) {
    return server == NULL ? 0 : server->port;
}

static int http_connection_reserve(http_connection *connection, size_t needed) {
    if (needed > AXLE_HTTP_MAX_INPUT_BYTES) {
        return -1;
    }
    if (needed <= connection->input_capacity) {
        return 0;
    }
    size_t capacity = connection->input_capacity == 0 ? 4096U
                                                      : connection->input_capacity;
    while (capacity < needed) {
        if (capacity > AXLE_HTTP_MAX_INPUT_BYTES / 2U) {
            capacity = AXLE_HTTP_MAX_INPUT_BYTES;
            break;
        }
        capacity *= 2U;
    }
    unsigned char *input =
        (unsigned char *)realloc(connection->input, capacity);
    if (input == NULL) {
        return -1;
    }
    connection->input = input;
    connection->input_capacity = capacity;
    return 0;
}

static int http_response_set_text(axle_http_response *response,
                                  unsigned status, const char *text) {
    (void)axle_http_response_set_status(response, status);
    return axle_http_response_set_body(response, text, strlen(text));
}

static int http_connection_prepare_response(axle_http_server *server,
                                            http_connection *connection,
                                            axle_http_request *request) {
    axle_http_response *response = axle_http_response_create();
    if (response == NULL) {
        return -1;
    }
    int dispatch_result =
        axle_http_router_dispatch(server->router, request, response);
    if (dispatch_result == 0) {
        (void)http_response_set_text(response, 404, "Not Found\n");
    } else if (dispatch_result < 0) {
        for (size_t i = 0; i < response->header_count; i++) {
            free(response->headers[i].name);
            free(response->headers[i].value);
        }
        response->header_count = 0;
        (void)http_response_set_text(response, 500, "Internal Server Error\n");
    }

    size_t output_length = axle_http_response_size(response);
    if (output_length == 0) {
        axle_http_response_destroy(response);
        return -1;
    }
    connection->output = (unsigned char *)malloc(output_length);
    if (connection->output == NULL ||
        axle_http_response_emit(response, connection->output, output_length,
                                &connection->output_length) != 0) {
        free(connection->output);
        connection->output = NULL;
        axle_http_response_destroy(response);
        return -1;
    }
    connection->output_offset = 0;
    axle_http_response_destroy(response);
    return 0;
}

static int http_connection_prepare_error(http_connection *connection,
                                         unsigned status,
                                         const char *message) {
    axle_http_response *response = axle_http_response_create();
    if (response == NULL) {
        return -1;
    }
    (void)http_response_set_text(response, status, message);
    size_t output_length = axle_http_response_size(response);
    connection->output = output_length == 0
                             ? NULL
                             : (unsigned char *)malloc(output_length);
    if (connection->output == NULL ||
        axle_http_response_emit(response, connection->output, output_length,
                                &connection->output_length) != 0) {
        free(connection->output);
        connection->output = NULL;
        axle_http_response_destroy(response);
        return -1;
    }
    connection->output_offset = 0;
    axle_http_response_destroy(response);
    return 0;
}

static int http_connection_process_input(axle_http_server *server,
                                         http_connection *connection) {
    size_t consumed = 0;
    axle_http_request *request = NULL;
    axle_http_parse_result result =
        axle_http_request_parse(connection->input, connection->input_length,
                                &consumed, &request);
    (void)consumed;
    if (result == AXLE_HTTP_PARSE_INCOMPLETE) {
        return 0;
    }
    if (result == AXLE_HTTP_PARSE_TOO_LARGE) {
        return http_connection_prepare_error(connection, 413,
                                             "Payload Too Large\n") == 0
                   ? 1
                   : -1;
    }
    if (result != AXLE_HTTP_PARSE_COMPLETE) {
        return http_connection_prepare_error(connection, 400,
                                             "Bad Request\n") == 0
                   ? 1
                   : -1;
    }
    int prepared =
        http_connection_prepare_response(server, connection, request);
    axle_http_request_destroy(request);
    return prepared == 0 ? 1 : -1;
}

static int http_connection_read(axle_http_server *server,
                                http_connection *connection) {
    for (;;) {
        if (connection->input_length >= AXLE_HTTP_MAX_INPUT_BYTES) {
            return http_connection_prepare_error(connection, 413,
                                                 "Payload Too Large\n") == 0
                       ? 1
                       : -1;
        }
        size_t remaining = AXLE_HTTP_MAX_INPUT_BYTES - connection->input_length;
        size_t read_size = remaining < 4096U ? remaining : 4096U;
        if (http_connection_reserve(connection,
                                    connection->input_length + read_size) != 0) {
            return -1;
        }
        ssize_t count = recv(connection->fd,
                             connection->input + connection->input_length,
                             read_size, 0);
        if (count > 0) {
            connection->input_length += (size_t)count;
            int processed = http_connection_process_input(server, connection);
            if (processed != 0) {
                return processed;
            }
            continue;
        }
        if (count == 0) {
            return -1;
        }
        if (errno == EINTR) {
            continue;
        }
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            return 0;
        }
        return -1;
    }
}

static int http_connection_write(http_connection *connection) {
    while (connection->output_offset < connection->output_length) {
        ssize_t count = send(connection->fd,
                             connection->output + connection->output_offset,
                             connection->output_length - connection->output_offset,
#ifdef MSG_NOSIGNAL
                             MSG_NOSIGNAL
#else
                             0
#endif
        );
        if (count > 0) {
            connection->output_offset += (size_t)count;
            continue;
        }
        if (count < 0 && errno == EINTR) {
            continue;
        }
        if (count < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            return 0;
        }
        return -1;
    }
    return 1;
}

static void http_server_accept(axle_http_server *server) {
    for (;;) {
        int fd = accept(server->listener, NULL, NULL);
        if (fd < 0) {
            if (errno == EINTR) {
                continue;
            }
            return;
        }
        if (http_set_nonblocking(fd) != 0) {
            close(fd);
            continue;
        }
        size_t slot = AXLE_HTTP_MAX_CONNECTIONS;
        for (size_t i = 0; i < AXLE_HTTP_MAX_CONNECTIONS; i++) {
            if (server->connections[i].fd < 0) {
                slot = i;
                break;
            }
        }
        if (slot == AXLE_HTTP_MAX_CONNECTIONS) {
            close(fd);
            continue;
        }
        server->connections[slot].fd = fd;
    }
}

int axle_http_server_step(axle_http_server *server, int timeout_ms) {
    if (server == NULL || timeout_ms < -1) {
        return -1;
    }
    struct pollfd descriptors[AXLE_HTTP_MAX_CONNECTIONS + 1U];
    size_t connection_indices[AXLE_HTTP_MAX_CONNECTIONS + 1U];
    nfds_t count = 1;
    descriptors[0].fd = server->listener;
    descriptors[0].events = POLLIN;
    descriptors[0].revents = 0;
    connection_indices[0] = AXLE_HTTP_MAX_CONNECTIONS;
    for (size_t i = 0; i < AXLE_HTTP_MAX_CONNECTIONS; i++) {
        http_connection *connection = &server->connections[i];
        if (connection->fd < 0) {
            continue;
        }
        descriptors[count].fd = connection->fd;
        descriptors[count].events =
            connection->output == NULL ? POLLIN : POLLOUT;
        descriptors[count].revents = 0;
        connection_indices[count] = i;
        count++;
    }

    int ready = poll(descriptors, count, timeout_ms);
    if (ready < 0) {
        return errno == EINTR ? 0 : -1;
    }
    if (ready == 0) {
        return 0;
    }


    if ((descriptors[0].revents & POLLIN) != 0) {
        http_server_accept(server);
    }
    for (nfds_t i = 1; i < count; i++) {
        http_connection *connection =
            &server->connections[connection_indices[i]];
        if (connection->fd < 0) {
            continue;
        }
        short events = descriptors[i].revents;
        if ((events & (POLLERR | POLLNVAL)) != 0) {
            http_connection_close(connection);
            continue;
        }
        int prepared = 0;
        if ((events & (POLLIN | POLLHUP)) != 0 &&
            connection->output == NULL) {
            prepared = http_connection_read(server, connection);
            if (prepared < 0) {
                http_connection_close(connection);
                continue;
            }
        }
        if (connection->output != NULL &&
            (prepared > 0 || (events & POLLOUT) != 0)) {
            int written = http_connection_write(connection);
            if (written != 0) {
                http_connection_close(connection);
            }
        } else if ((events & POLLHUP) != 0 && connection->output == NULL) {
            http_connection_close(connection);
        }
    }
    return 0;
}

__attribute__((weak)) int axle_http_handler_0(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_1(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_2(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_3(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_4(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_5(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_6(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_7(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_8(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_9(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_10(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_11(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_12(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_13(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_14(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }
__attribute__((weak)) int axle_http_handler_15(const axle_http_request *r, axle_http_response *w, void *c) { (void)r;(void)w;(void)c;return -1; }

static axle_http_handler_fn axle_named_handler(uint64_t id) {
        switch (id) {
        case 0: return axle_http_handler_0;
        case 1: return axle_http_handler_1;
        case 2: return axle_http_handler_2;
        case 3: return axle_http_handler_3;
        case 4: return axle_http_handler_4;
        case 5: return axle_http_handler_5;
        case 6: return axle_http_handler_6;
        case 7: return axle_http_handler_7;
        case 8: return axle_http_handler_8;
        case 9: return axle_http_handler_9;
        case 10: return axle_http_handler_10;
        case 11: return axle_http_handler_11;
        case 12: return axle_http_handler_12;
        case 13: return axle_http_handler_13;
        case 14: return axle_http_handler_14;
        case 15: return axle_http_handler_15;
        default: return NULL;
        }
}

int axle_http_router_add_named(axle_http_router *router, const char *method,
                                   const char *path, uint64_t handler_id) {
        axle_http_handler_fn handler = axle_named_handler(handler_id);
        return handler == NULL ? -1
                               : axle_http_router_add(router, method, path, handler, NULL);
}

int axle_http_server_run(axle_http_router *router, const char *address,
                             uint64_t port) {
        if (router == NULL || port > 65535U) {
            return -1;
        }
        axle_http_server *server =
            axle_http_server_create(router, address, (uint16_t)port, 128);
        if (server == NULL) {
            return -1;
        }
        for (;;) {
            if (axle_http_server_step(server, 100) != 0) {
                axle_http_server_destroy(server);
                return -1;
            }
        }
}
