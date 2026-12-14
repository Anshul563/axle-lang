## Strings and vectors

The `len(value)` builtin returns the byte length of a string or the element
count of an array or vector. String indexing reads one UTF-8 byte as an `int`;
it is not a Unicode code-point operation. `substring(text, start, length)`
copies a bounded string segment, and `index_of(text, needle)` reports the byte
offset of the first occurrence (`-1` when absent).

For text assembled from many pieces, use an arena-backed builder:

```axl
fn main() -> int {
    let builder = builder_new();
    builder_append(builder, "Hello");
    builder_append(builder, ", world");
    print(builder_to_string(builder));
    return 0;
}
```

`builder_append` returns the same builder so calls can chain, and
`builder_to_string` copies the accumulated bytes into a new string.

Create a growable vector with one or more values of the same type:

```axl
fn main() -> int {
    let numbers = vec(10, 20);
    push(numbers, 30);
    print(len(numbers));
    print(pop(numbers));
    return 0;
}
```

Vectors are arena-backed. Assigning a vector copies its handle, so changes
through either handle affect the same storage. Fixed-size arrays have different
value-copy semantics; see the [language reference](/docs/language).

## JSON

Axle exposes an opaque `Json` type with constructors, parsing, serialization,
and container operations:

```axl
fn main() -> int {
    let payload = json_object();
    json_object_set(payload, "service", json_string("axle"));
    json_object_set(payload, "ready", json_bool(true));
    json_object_set(payload, "workers", json_number(4));
    print(json_serialize(payload));
    return 0;
}
```

| Builtin | Result | Purpose |
|---|---|---|
| `json_parse(text)` | `Json` | Parse a JSON string |
| `json_serialize(value)` | `string` | Serialize a JSON value |
| `json_object()` / `json_array()` | `Json` | Create an empty object or array |
| `json_string(text)` | `Json` | Construct a JSON string |
| `json_number(value)` | `Json` | Construct a JSON number from an `int` |
| `json_bool(value)` | `Json` | Construct a JSON boolean |
| `json_object_set(object, key, value)` | `bool` | Set a JSON object field |
| `json_object_get(object, key)` | `Json` | Read a JSON object field |
| `json_array_append(array, value)` | `bool` | Append a JSON array item |
| `json_array_get(array, index)` | `Json` | Read an array item by integer index |

JSON constructor values and nested values belong to the runtime host; Axle does
not expose an explicit free operation. The current language surface is
intentionally small and does not provide typed JSON field-extraction helpers.

## Maps and sets

`Map` and `Set` are opaque runtime collection types. Keys are strings; map
values are integers:

```axl
fn main() -> int {
    let counts = map_new();
    map_set(counts, "requests", 12);
    print(map_get(counts, "requests"));
    print(map_size(counts));

    let methods = set_new();
    set_add(methods, "GET");
    print(set_contains(methods, "GET"));
    return 0;
}
```

`map_get` returns `0` when a key is absent, so use `map_size` or track
membership in your application when zero is a meaningful stored value.
`map_remove`, `set_remove`, and `set_contains` return booleans. Collection
storage is owned by the active runtime host.

## Logging and time

The logging builtin accepts a numeric level and a string message. Levels are
`0` trace, `1` debug, `2` info, `3` warn, and `4` error:

```axl
fn main() -> int {
    log(2, "service started");
    let started = time_monotonic_ms();
    let now = time_unix_ms();
    print(started);
    print(now);
    time_sleep_ms(10);
    return 0;
}
```

`time_monotonic_ms()` is for elapsed-duration measurements;
`time_unix_ms()` reports wall-clock time. `time_sleep_ms(milliseconds)` blocks
the current task. For asynchronous scheduling, use `sleep(milliseconds)` and
`await` instead; see [Async and tasks](/docs/async).
