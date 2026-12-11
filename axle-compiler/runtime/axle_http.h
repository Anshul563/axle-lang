#ifndef AXLE_HTTP_H
#define AXLE_HTTP_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define AXLE_HTTP_MAX_HEADER_BYTES 16384U
#define AXLE_HTTP_MAX_BODY_BYTES 1048576U
#define AXLE_HTTP_MAX_METHOD_BYTES 16U
#define AXLE_HTTP_MAX_PATH_BYTES 2048U

typedef struct axle_http_request axle_http_request;
typedef struct axle_http_response axle_http_response;
typedef struct axle_http_router axle_http_router;
typedef struct axle_http_server axle_http_server;

typedef enum {
    AXLE_HTTP_PARSE_INVALID = -1,
    AXLE_HTTP_PARSE_TOO_LARGE = -2,
    AXLE_HTTP_PARSE_INCOMPLETE = 0,
    AXLE_HTTP_PARSE_COMPLETE = 1
} axle_http_parse_result;

/* Parse exactly one HTTP/1.1 request; request is set only on COMPLETE. */
axle_http_parse_result axle_http_request_parse(const void *data, size_t length,
                                               size_t *consumed,
                                               axle_http_request **request);
void axle_http_request_destroy(axle_http_request *request);
const char *axle_http_request_method(const axle_http_request *request);
const char *axle_http_request_path(const axle_http_request *request);
const char *axle_http_request_target(const axle_http_request *request);
const unsigned char *axle_http_request_body(const axle_http_request *request,
                                             size_t *length);
const char *axle_http_request_header(const axle_http_request *request,
                                     const char *name);

axle_http_response *axle_http_response_create(void);
void axle_http_response_destroy(axle_http_response *response);
int axle_http_response_set_status(axle_http_response *response, unsigned status);
int axle_http_response_set_body(axle_http_response *response,
                                const void *body, size_t length);
int axle_http_response_set_header(axle_http_response *response,
                                  const char *name, const char *value);
size_t axle_http_response_size(const axle_http_response *response);
/* Returns 0 on success and -1 if arguments are invalid or capacity is short. */
int axle_http_response_emit(const axle_http_response *response, void *buffer,
                            size_t capacity, size_t *written);

typedef int (*axle_http_handler_fn)(const axle_http_request *request,
                                    axle_http_response *response,
                                    void *context);

axle_http_router *axle_http_router_create(void);
void axle_http_router_destroy(axle_http_router *router);
/* Returns 0 on registration, -1 for invalid input, duplicate, or allocation failure. */
int axle_http_router_add(axle_http_router *router, const char *method,
                         const char *path, axle_http_handler_fn handler,
                         void *context);
/* Returns 1 if matched, 0 if not found, and -1 for invalid arguments. */
int axle_http_router_dispatch(const axle_http_router *router,
                              const axle_http_request *request,
                              axle_http_response *response);

/*
 * IPv4-only, nonblocking HTTP/1.1 server. address may be NULL for INADDR_ANY.
 * The server borrows router; each step serves ready connections and returns
 * after timeout_ms (or sooner when activity occurs). Responses close the
 * connection; keep-alive and chunked transfer encoding are not supported.
 */
axle_http_server *axle_http_server_create(axle_http_router *router,
                                         const char *address, uint16_t port,
                                         int backlog);
void axle_http_server_destroy(axle_http_server *server);
uint16_t axle_http_server_port(const axle_http_server *server);
int axle_http_server_step(axle_http_server *server, int timeout_ms);
int axle_http_router_add_named(axle_http_router *router, const char *method,
                               const char *path, uint64_t handler_id);
int axle_http_server_run(axle_http_router *router, const char *address,
                         uint64_t port);

#ifdef __cplusplus
}
#endif

#endif
