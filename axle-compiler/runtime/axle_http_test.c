#include "axle_http.h"

#include <assert.h>
#include <arpa/inet.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static int hello_handler(const axle_http_request *request,
                         axle_http_response *response, void *context) {
    const char *expected_method = (const char *)context;
    assert(strcmp(axle_http_request_method(request), expected_method) == 0);
    assert(strcmp(axle_http_request_path(request), "/hello") == 0);
    assert(axle_http_response_set_header(response, "Content-Type",
                                         "text/plain") == 0);
    return axle_http_response_set_body(response, "hello", 5);
}

static axle_http_request *parse_ok(const char *text, size_t *consumed) {
    axle_http_request *request = NULL;
    axle_http_parse_result result =
        axle_http_request_parse(text, strlen(text), consumed, &request);
    assert(result == AXLE_HTTP_PARSE_COMPLETE);
    assert(request != NULL);
    return request;
}

static void assert_parse_result(const void *data, size_t length,
                                axle_http_parse_result expected) {
    axle_http_request *request = NULL;
    size_t consumed = 99;
    axle_http_parse_result result =
        axle_http_request_parse(data, length, &consumed, &request);
    assert(result == expected);
    if (expected != AXLE_HTTP_PARSE_COMPLETE) {
        assert(request == NULL);
        assert(consumed == 0);
    } else {
        axle_http_request_destroy(request);
    }
}

static void test_route_selection(void) {
    static const char request_text[] =
        "GET /hello?from=test HTTP/1.1\r\n"
        "Host: example.test\r\n"
        "\r\n";
    size_t consumed = 0;
    axle_http_request *request = parse_ok(request_text, &consumed);
    assert(consumed == sizeof(request_text) - 1U);
    assert(strcmp(axle_http_request_target(request), "/hello?from=test") == 0);
    assert(strcmp(axle_http_request_header(request, "hOsT"),
                  "example.test") == 0);

    axle_http_router *router = axle_http_router_create();
    axle_http_response *response = axle_http_response_create();
    assert(router != NULL && response != NULL);
    assert(axle_http_router_add(router, "GET", "/hello", hello_handler,
                                (void *)"GET") == 0);
    assert(axle_http_router_add(router, "GET", "/hello", hello_handler,
                                (void *)"GET") == -1);
    assert(axle_http_router_dispatch(router, request, response) == 1);
    assert(axle_http_router_add(router, "POST", "/hello", hello_handler,
                                (void *)"POST") == 0);

    axle_http_request_destroy(request);
    static const char wrong_method[] =
        "POST /hello HTTP/1.1\r\nHost: example.test\r\n\r\n";
    request = parse_ok(wrong_method, &consumed);
    assert(axle_http_router_dispatch(router, request, response) == 1);
    axle_http_request_destroy(request);

    static const char wrong_path[] =
        "GET /hello/ HTTP/1.1\r\nHost: example.test\r\n\r\n";
    request = parse_ok(wrong_path, &consumed);
    assert(axle_http_router_dispatch(router, request, response) == 0);
    axle_http_request_destroy(request);
    axle_http_response_destroy(response);
    axle_http_router_destroy(router);
}

static void test_malformed_requests(void) {
    static const char body_request[] =
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\n\r\nabc";
    static const char missing_host[] =
        "GET / HTTP/1.1\r\nUser-Agent: test\r\n\r\n";
    static const char duplicate_length[] =
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n"
        "Content-Length: 0\r\n\r\n";
    static const char transfer_encoding[] =
        "POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n";
    static const char bad_line_ending[] = "GET / HTTP/1.1\nHost: x\n\n";
    static const char folded_header[] =
        "GET / HTTP/1.1\r\nHost: x\r\n X-Folded: no\r\n\r\n";
    static const char invalid_length[] =
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: +1\r\n\r\n";
    static const char incomplete[] =
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 3\r\n\r\nab";
    static const char oversized[] =
        "POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 1048577\r\n\r\n";

    size_t body_consumed = 0;
    axle_http_request *parsed_body = parse_ok(body_request, &body_consumed);
    size_t body_length = 0;
    const unsigned char *body =
        axle_http_request_body(parsed_body, &body_length);
    assert(body_consumed == sizeof(body_request) - 1U);
    assert(body_length == 3 && memcmp(body, "abc", 3) == 0);
    axle_http_request_destroy(parsed_body);

    assert_parse_result(missing_host, sizeof(missing_host) - 1U,
                        AXLE_HTTP_PARSE_INVALID);
    assert_parse_result(duplicate_length, sizeof(duplicate_length) - 1U,
                        AXLE_HTTP_PARSE_INVALID);
    assert_parse_result(transfer_encoding, sizeof(transfer_encoding) - 1U,
                        AXLE_HTTP_PARSE_INVALID);
    assert_parse_result(bad_line_ending, sizeof(bad_line_ending) - 1U,
                        AXLE_HTTP_PARSE_INVALID);
    assert_parse_result(folded_header, sizeof(folded_header) - 1U,
                        AXLE_HTTP_PARSE_INVALID);
    assert_parse_result(invalid_length, sizeof(invalid_length) - 1U,
                        AXLE_HTTP_PARSE_INVALID);
    assert_parse_result(incomplete, sizeof(incomplete) - 1U,
                        AXLE_HTTP_PARSE_INCOMPLETE);
    assert_parse_result(oversized, sizeof(oversized) - 1U,
                        AXLE_HTTP_PARSE_TOO_LARGE);

    size_t header_size = AXLE_HTTP_MAX_HEADER_BYTES + 1U;
    char *large_header = (char *)malloc(header_size);
    assert(large_header != NULL);
    memset(large_header, 'A', header_size);
    assert_parse_result(large_header, header_size, AXLE_HTTP_PARSE_TOO_LARGE);
    free(large_header);
}

static void test_response_formatting(void) {
    axle_http_response *response = axle_http_response_create();
    assert(response != NULL);
    assert(axle_http_response_set_status(response, 201) == 0);
    assert(axle_http_response_set_header(response, "Content-Type",
                                         "text/plain") == 0);
    assert(axle_http_response_set_header(response, "X-Trace", "safe") == 0);
    assert(axle_http_response_set_header(response, "X-Bad", "ok\r\nInjected: x") ==
           -1);
    assert(axle_http_response_set_header(response, "Content-Length", "100") ==
           -1);
    assert(axle_http_response_set_body(response, "hello", 5) == 0);

    size_t expected_size = axle_http_response_size(response);
    unsigned char *output = (unsigned char *)malloc(expected_size + 1U);
    assert(output != NULL);
    size_t written = 0;
    assert(axle_http_response_emit(response, output, expected_size, &written) ==
           0);
    assert(written == expected_size);
    output[written] = '\0';
    assert(strcmp((const char *)output,
                  "HTTP/1.1 201 Created\r\n"
                  "Content-Type: text/plain\r\n"
                  "X-Trace: safe\r\n"
                  "Content-Length: 5\r\n"
                  "Connection: close\r\n"
                  "\r\n"
                  "hello") == 0);
    assert(axle_http_response_emit(response, output, expected_size - 1U,
                                   &written) == -1);
    free(output);
    axle_http_response_destroy(response);
}

static int server_handler(const axle_http_request *request,
                          axle_http_response *response, void *context) {
    (void)context;
    assert(strcmp(axle_http_request_method(request), "GET") == 0);
    return axle_http_response_set_body(response, "ok", 2);
}

static void test_nonblocking_server(void) {
    axle_http_router *router = axle_http_router_create();
    assert(router != NULL);
    assert(axle_http_router_add(router, "GET", "/", server_handler, NULL) == 0);
    axle_http_server *server =
        axle_http_server_create(router, "127.0.0.1", 0, 8);
    assert(server != NULL && axle_http_server_port(server) != 0);

    int client = socket(AF_INET, SOCK_STREAM, 0);
    assert(client >= 0);
    struct sockaddr_in address;
    memset(&address, 0, sizeof(address));
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    address.sin_port = htons(axle_http_server_port(server));
    assert(connect(client, (struct sockaddr *)&address, sizeof(address)) == 0);
    static const char request[] =
        "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n";
    assert(send(client, request, sizeof(request) - 1U, 0) ==
           (ssize_t)(sizeof(request) - 1U));

    assert(axle_http_server_step(server, 100) == 0);
    assert(axle_http_server_step(server, 100) == 0);
    char response[256];
    size_t response_length = 0;
    for (;;) {
        ssize_t received =
            recv(client, response + response_length,
                 sizeof(response) - 1U - response_length, 0);
        assert(received >= 0);
        if (received == 0) {
            break;
        }
        response_length += (size_t)received;
        assert(response_length < sizeof(response));
    }
    assert(response_length != 0);
    response[response_length] = '\0';
    assert(strstr(response, "HTTP/1.1 200 OK\r\n") == response);
    assert(strstr(response, "Content-Length: 2\r\n") != NULL);
    assert(strstr(response, "\r\n\r\nok") != NULL);

    close(client);
    axle_http_server_destroy(server);
    axle_http_router_destroy(router);
}

int main(void) {
    test_route_selection();
    test_malformed_requests();
    test_response_formatting();
    test_nonblocking_server();
    puts("axle_http tests passed");
    return 0;
}
