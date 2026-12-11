## Tasks are cooperative

An `async fn` returns a `task<T>` value. Calling the function creates a task;
the body is advanced when the task is run by the cooperative scheduler. This
is not a thread pool and does not make CPU-bound work run in parallel.

Use `await` inside an async function to wait for another task. `spawn(task)`
places a task on the scheduler queue. `run(task)` drives scheduling until the
requested task completes and returns its value. `sleep(milliseconds)` creates
a timer task.

## A minimal example

```axl
async fn delayed_value() -> int {
    let value = await sleep(1);
    return value;
}

fn main() -> int {
    let task = delayed_value();
    let value = run(task);
    print(value);
    return 0;
}
```

The repository version is available at
[`examples/async.axl`](https://github.com/Anshul563/axle-lang/blob/main/examples/async.axl).

## Scheduling model and limitations

The current runtime scheduler is cooperative and single-threaded. A task yields
when it awaits work that is not ready; the scheduler polls runnable tasks until
the requested task completes. `await` is valid only inside `async fn`.

Tasks and their frames are allocated in the active arena. Resetting or
destroying that arena discards tasks owned by it. Keep the arena alive until
all tasks that use its values have finished.

Use `await` for task composition, `spawn` when other queued tasks should make
progress, and `run` at a synchronous boundary such as `main`. Async does not
currently provide parallel execution or a general-purpose OS event-loop API.
