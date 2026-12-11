## Define a handler

HTTP route handlers are named functions with this signature:

```axl
fn handler(request: HttpRequest, response: HttpResponse) -> int {
    return 0;
}
```

Use the request accessors to read method, path, body, or a header. Set a status,
headers, and response body with the matching response functions:

```axl
fn hello(request: HttpRequest, response: HttpResponse) -> int {
    http_response_status(response, 200);
    http_response_header(response, "Content-Type", "text/plain");
    http_response_body(response, "Hello from Axle");
    return 0;
}
```

The arguments are opaque runtime values. The named handler must return `int`.

## Register a route and start the server

```axl
fn hello(request: HttpRequest, response: HttpResponse) -> int {
    http_response_status(response, 200);
    http_response_header(response, "Content-Type", "text/plain");
    http_response_body(response, "Hello from Axle");
    return 0;
}

fn main() -> int {
    let router = http_router_new();
    http_router_add(router, "GET", "/", hello);
    return http_serve(router, "127.0.0.1", 8080);
}
```

Build and run it with:

```sh
axle check src/main.axl
axle build src/main.axl -o ./service
./service
```

The server blocks while it serves connections. The included sample is
[`examples/services.axl`](https://github.com/Anshul563/axle-lang/blob/main/examples/services.axl).

## Available HTTP functions

| Function | Purpose |
|---|---|
| `http_router_new()` | Create a router |
| `http_router_add(router, method, path, handler)` | Register a named handler for an exact method and path |
| `http_serve(router, address, port)` | Start the server |
| `http_request_method(request)` | Read the request method |
| `http_request_path(request)` | Read the request path |
| `http_request_body(request)` | Read the request body |
| `http_request_header(request, name)` | Read a request header |
| `http_response_status(response, status)` | Set the response status |
| `http_response_header(response, name, value)` | Set a response header |
| `http_response_body(response, body)` | Set the response body |

JSON helpers and map/set collections are described in the language
specification. They can be used to construct response data, but Axle does not
currently provide an automatic JSON-to-HTTP response layer.

## Runtime constraints

The current server is a small POSIX HTTP/1.1 implementation: IPv4 only,
bounded request sizes, and one response per connection. Keep-alive and chunked
transfer encoding are not supported. It is an early prototype, not a
production-ready general-purpose web server.
