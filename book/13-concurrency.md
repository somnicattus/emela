# 13. Suspension and structured concurrency

Chapter 6 showed that `clock.sleep(100)` looks like any other call, even though it waits before the program goes on, and chapter 12 introduced pull-based suspension with generators. This chapter explains how suspension works in general, how the type system tracks whether code can suspend without marking calls or functions, and how structured concurrency builds tasks, combinators, exhaustion detection, and synchronization on top of handlers (`[effect.decl]`, `[effect.async]`, `[type.effect-bound]`, `[task]`, `[dyn.suspend]`).

## `suspend fn`, `Async` and `Immediate`

Only a declaration without a body says that something may suspend: a `suspend fn` operation or `suspend handler` member of an `effect` (`[effect.decl]`), or an `@external suspend fn` (`[ext.decl]`). A handler implements a `suspend fn` operation with plain `fn` and returns its result directly — there is no `resume` parameter and no exposed continuation (`[effect.handler]`):

```emel
import Std.Clock.{Clock}

effect Delay {
  suspend fn pause(ms: Int) -> ()
}

handler InstantDelay: Delay {
  fn pause(_) {
    ()
  }
}

handler RealDelay: Delay {
  fn pause(ms) {
    clock <- Clock
    clock.sleep(ms)
  }
}

fn step(n: Int) -> Int uses { Delay } {
  delay <- Delay
  delay.pause(50)
  n + 1
}

fn run_immediate[R: Immediate](f: fn() -> Int uses { R }) -> Int uses { R } {
  f()
}

fn main() {
  result = run_immediate(|| with InstantDelay { step(41) })
  dbg(result)
  ()
}
```

```console
$ emela run
42
```

- `step` calls `delay.pause(50)` with ordinary call syntax, and its signature writes only `uses { Delay }`. Whether a function can suspend follows from the effects in its `R`.
- In `handler InstantDelay`, `fn pause(_)` returns `()` on the spot. Writing `suspend fn` inside a handler implementation is a compile error (E4017); whether the body may suspend is already fixed by the `effect` declaration.
- The handler decides whether any call actually suspends. `InstantDelay` calls nothing suspending, so when `with InstantDelay { step(41) }` provides `Delay`, `Delay` is removed from `R` and nothing non-`Immediate` is added; the whole expression is `Immediate` and passes `run_immediate`. By contrast, `RealDelay` calls `clock.sleep(ms)`, so `Clock` stays in its requirements, and `with RealDelay { step(41) }` cannot be passed to `run_immediate`.
- `Async` is a host effect that represents waiting on a completion of the host (`[effect.async]`, `[effect.host]`). Users cannot write a handler for `Async` or obtain it with `<-` or `use`; only the host provides it (to `main`, tests, and exports). Only an `@external suspend fn` requires `Async` (and any set containing `Async` also contains `Io`, `[effect.host-access]`). Built-in suspending handlers that coordinate work inside Emela — `Tasks`, `Task.Background`, `Semaphore`, `Queue`, and `Generator` — do **not** require `Async`.
- An ordinary `fn` operation cannot suspend (`[effect.decl]`): its body must either have an `Immediate` `R` or contain no call that may suspend (E4303).

### Enforcing `Immediate`

Some places, notably callbacks passed to host functions (chapter 17), cannot suspend. Instead of marking every function and call in the language, Emela expresses "must not suspend" with the built-in effect-set constraint `R: Immediate` (`[type.effect-bound]`):

- An effect is `Immediate` when it has no `suspend fn`, no `suspend handler` member, and is not `Async`. `Io`, `External`, and host kinds (`ProcessHost`, `PageHost`, `[effect.host-kind]`) are all `Immediate`.
- An effect set is `Immediate` when all of its elements are `Immediate` (the empty set is `Immediate`).

Passing a function that uses `Clock` (whose `sleep` is a `suspend fn`) to `run_immediate` does not compile:

```emel
import Std.Clock.{Clock, SystemClock}

fn wait_and_add(n: Int) -> Int uses { Clock } {
  clock <- Clock
  clock.sleep(10)
  n + 1
}

fn run_immediate[R: Immediate](f: fn() -> Int uses { R }) -> Int uses { R } {
  f()
}

fn main() {
  with SystemClock {
    dbg(run_immediate(|| wait_and_add(41)))
    ()
  }
}
```

```console
$ emela check
error[E4302]: effect `Clock` may suspend, but `R` of `run_immediate` must be `Immediate`
    ╭─[ src/main.emel:15:9 ]
    │
 15 │     dbg(run_immediate(|| wait_and_add(41)))
    │         ──────┬──────
    │               ╰────────
────╯

1 error
```

## Tasks and fibers

Concurrent work runs as *tasks* on *fibers*: lightweight units of execution scheduled cooperatively on a single thread (`[task.basic]`). There are no OS threads, no locks, and no parallel execution in the current specification (`[task.parallel]`): tasks speed up a program when waits overlap (network requests, timers, I/O), not by splitting pure CPU work.

Because fibers switch cooperatively, scheduling is simple and deterministic (`[task.basic]`):

- A task runs until it waits for something that is not ready yet (a `suspend fn` whose result is not there yet, or a completion from the host) or ends. A call that does not wait does not switch tasks, and the runtime inserts **no** yields for fairness.
- Runnable tasks run in FIFO order — the order in which they became able to run:
  - A started task becomes runnable when the task that started it next waits or ends (several started before that become runnable in start order).
  - A waiting task becomes runnable when its wait is answered (when several waits are answered at once, such as closing a `Queue` or finishing a task joined by several waiters, they wake in the order they started waiting).
  - A waiting task that is interrupted becomes runnable at that point.
- When switching tasks, the runtime may take completions delivered by the host (after a bounded number of switches, so tasks that keep waking each other cannot starve the host — except inside a `with` whose `R` is `Immediate`, which runs to completion first).
- A *suspension point* is a call of a `suspend fn` operation, a call of an `@external suspend fn`, or the opening of a `suspend handler` member. Interruptions take effect there.

Any stretch of code with no call that can suspend runs *atomically* with respect to other tasks:

- `st.set(st.get() + 1)` cannot be interleaved by another task.
- An `Immediate` function runs atomically as seen from other tasks; any tasks started inside it switch only among themselves.
- In `x = st.get(); helper(); st.set(x + 1)`, another task can run during `helper()` unless `helper`'s `R` is `Immediate`.

## `Tasks`

Every task belongs to a handler in a `with` that bounds its lifetime (`[task.group]`):

```emel
import Std.Clock.{Clock, TestClock}
import Std.Console.{Console, SystemConsole}
import Std.Instant
import Std.State.{State}
import Std.Task.{Tasks}

fn fetch(name: String, ms: Int) -> String uses { Clock, Console } {
  clock <- Clock
  console <- Console
  clock.sleep(ms)
  console.print_line("done #{name}")
  name
}

fn main() {
  start = Instant.from_unix_milliseconds(0)
  with SystemConsole {
    (pair, end) = State.run(start, || {
      with TestClock {
        with tasks = Tasks() {
          a = tasks.start(|| fetch("user", 100))
          b = tasks.start(|| fetch("orders", 40))
          (a.join(), b.join())
        }
      }
    })
    console <- Console
    console.print_line("pair: #{pair}, elapsed: #{Instant.to_unix_milliseconds(end)}ms")
  }
}
```

```console
$ emela run
done orders
done user
pair: ("user", "orders"), elapsed: 100ms
```

Both fetches overlap: `orders` finishes at 40ms, `user` finishes at 100ms, and the total virtual time is 100ms rather than 140ms. Neither `Tasks()` nor `TestClock` requires `Async`.

- `tasks.start(f)` queues `f` and returns a `Task[A]` immediately without suspending; the new task begins running when the current task next waits or ends. `a.join()` calls `Std.Task.join`, which invokes the `suspend fn join` operation on the `Tasks` capability recorded in `a`'s type (calling `tasks.join(a)` directly on the capability is a compile error, E4409) and returns its value (later `join`s return the remembered value immediately).
- When the body of `with tasks = Tasks()` returns a value, any tasks still running are interrupted in start order, and `Tasks`'s `release` waits until every task has unwound (including its own `release`s).
- If any task fails (with `fail` or a defect), its siblings are interrupted in start order, followed by the body at its next suspension point; the `with` ends with that failure after all tasks have unwound. If multiple tasks fail, the first becomes the result and the rest appear as notes (`note: another task also failed: <cause>`).
- A group closes when its body ends or a task fails. Calling `start` on a closed group is a defect (`tasks were used after they closed`).
- `Task[A]` is declared `@external pub type Task[A] uses Tasks`, a *capability-bound type* (`[type.rules]`): it carries the group's capability in its type, so a `Task[A]` cannot leave the `with` of its group.
- The `E` and `R` of `Tasks()` are inferred from the tasks started in it and fixed *outside* its `with` (`[task.group]`). Because of this:
  - A task cannot use the capability of its own `Tasks()` (nor `Tasks` by name, E4405). A task therefore does not start siblings and does not join a `Task` of its own group: the body joins the tasks, or a task opens a `Tasks()` of its own, communicates with the body through a `Queue`, or uses an outer `Tasks()`.
  - A helper function that starts tasks in a caller's group takes a capability parameter with set type parameters `E` and `R`, listing the effects its own tasks need (`fn crawl[E, R](tasks: use Tasks[E, { Http, R }], url: String) -> ()`). A group with larger `E` or `R` satisfies a requirement for smaller ones.
  - Providing an effect *inside* `with tasks = Tasks()` does not reach its tasks:

```emel
import Std.Console.{Console, SystemConsole}
import Std.Task.{Tasks}

fn main() {
  with tasks = Tasks() {
    with SystemConsole {
      tasks.start(|| {
        console <- Console
        console.print_line("hi")
      })
    }
    ()
  }
}
```

```console
$ emela check
error[E4301]: effect `Console` is not provided in `main`
    ╭─[ src/main.emel:7:7 ]
    │
  7 │ ╭─▶       tasks.start(|| {
    ┆ ┆
 10 │ ├─▶       })
    │ │
    │ ╰───────────────
────╯
   = note: tasks get their handlers from outside the `with` of their group, so `with` inside it does not reach them
   = help: provide it with `with` outside the group

1 error
```

Move `SystemConsole` outside `Tasks()` (or before `tasks = Tasks()` in the same `with`) so that the handler outlives every task in the group.

## Combinators

Most everyday code does not open `Tasks()` directly. `Std.Task` builds five combinators in plain Emela on top of `Tasks` and `Queue` (`[task.combinators]`):

| Function | Behavior |
|---|---|
| `Task.both(f, g)` | Runs two functions of possibly different types concurrently and returns `(A, B)` |
| `Task.all(fs)` | Runs a `List` of functions without parameters concurrently and collects their results in order |
| `Task.map(xs, f)` | Applies `f` to every element concurrently and collects results in order |
| `Task.race(fs)` | Returns the first result (or error) to finish and interrupts the rest |
| `Task.timeout(ms, f)` | Returns `Some(a)` if `f` finishes within `ms` milliseconds on `Clock`, otherwise interrupts `f` and returns `None` |

None of the combinators add `Async` to `R`: `both`, `all`, `map`, and `race` have `uses { R }` (the effects of the functions passed in), and `timeout` has `uses { Clock, R }`.

```emel
import Std.Clock.{Clock, TestClock}
import Std.Instant
import Std.State.{State}
import Std.Task

fn slow(label: String, ms: Int) -> String uses { Clock } {
  clock <- Clock
  clock.sleep(ms)
  label
}

fn main() {
  start = Instant.from_unix_milliseconds(0)
  (summary, _) = State.run(start, || {
    with TestClock {
      pair = Task.both(|| slow("a", 50), || slow("b", 30))
      mapped = Task.map([10, 30, 20], |ms| slow("#{ms}ms", ms))
      winner = Task.race([|| slow("slow", 100), || slow("fast", 20)])
      timed = Task.timeout(50, || slow("late", 200))
      (pair, mapped, winner, timed)
    }
  })
  dbg(summary)
  ()
}
```

```console
$ emela run
(("a", "b"), ["10ms", "30ms", "20ms"], "fast", None)
```

Because `Task.timeout` uses the `Clock` effect, under `TestClock` it runs in virtual time and finishes immediately.

## `Task.Background`

When you want to launch work whose results are not awaited, such as audit logging or background cleanup, use `Task.Background` (`[task.background]`):

- Its capability has type `use Spawn[E, R]`, and `bg.start(f)` takes a function returning `()`.
- Just like `Tasks()`, the `E` and `R` of `Task.Background` are fixed outside its `with`, so a task cannot use its own `Background` capability.
- Unlike `Tasks()`, a background never closes: `bg.start(f)` is allowed anywhere its capability is in scope (in the body, even after another task has failed, and in later items of the same `with` up to the end of their releases), and never produces a defect.
- When the body ends (normally or with an error), `Background` does *not* interrupt its tasks: its `release` waits until all of them finish.
- If a background task fails, its siblings and the body keep running; instead, `on_failure: fn(Cause[E]) -> () uses { R }` is called in that task after it unwinds. `on_failure` must have an empty `E`, and a defect in `on_failure` is treated like a defect in a `release`.
- Only an interruption of the `Task.Background` `with` itself from outside interrupts its tasks (in which case `on_failure` is not called).

## `Exit.attempt` and `Cause`

Failures inside tasks or at boundaries are represented by `Exit[A, E]` (`Success(A)` or `Failure(Cause[E])`) and the opaque type `Cause[E]` (`[task.cause]`):

- A cause has one of two kinds (`Cause.kind`): `Fail` (from `fail`, tracked in `E`) or `Die` (from a defect). Interruption is *not* a cause and is never received as a value.
- `Exit.attempt(f)` runs `f` in place (without starting a task) and captures both `Fail` and `Die` as `Failure(cause)`. It is the boundary where a defect can be observed as a value; it never catches an interruption of its own task, and during unwinding it does not catch `Die` either.
- Because Emela has no union value type for "one of `E`", you cannot extract the error value directly from `Cause[E]`. Inspect it with `Cause.kind` and `Cause.to_string`, or re-raise it with `Cause.raise(cause)` and handle concrete errors with `escape`.

```emel
import Std.Cause
import Std.Console.{Console, SystemConsole}
import Std.Exit
import Std.Exit.{Failure, Success}
import Std.Task

error Missing(key: String) derive Show

fn lookup(key: String) -> String fails Missing {
  if key == "ok" { "found" } else { fail Missing(key:) }
}

fn main() {
  with SystemConsole {
    console <- Console
    with bg = Task.Background(
      on_failure: |cause| console.print_line("bg failed: #{Cause.to_string(cause)}"),
    ) {
      bg.start(|| {
        _ = lookup("nope")
        ()
      })
      console.print_line("main body done")
    }

    Exit.attempt(|| lookup("missing")) match {
      Success(v) -> console.print_line("got #{v}")
      Failure(cause) -> {
        console.print_line("kind=#{Cause.kind(cause)} msg=#{Cause.to_string(cause)}")
        recovered = Cause.raise(cause) escape {
          Missing(key:) -> "fallback for #{key}"
        }
        console.print_line(recovered)
      }
    }

    Exit.attempt(|| panic("bug")) match {
      Success(_) -> ()
      Failure(cause) -> console.print_line(
        "kind=#{Cause.kind(cause)} msg=#{Cause.to_string(cause)}",
      )
    }
  }
}
```

```console
$ emela run
main body done
bg failed: error: Missing(key: "nope")
kind=Fail msg=error: Missing(key: "missing")
fallback for missing
kind=Die msg=defect: bug
```

Notice that `"main body done"` printed before the background task started: `bg.start` queued the task, and it ran when the `with bg = Task.Background` entered its `release` and waited.

## Interruption and exhaustion

Emela draws a sharp line between *closing* code that is no longer needed and *exhaustion*, where nothing can make progress (`[task.interrupt]`, `[dyn.suspend]`):

### Interruption (closing)

There is no function that interrupts a single task by handle. Interruption comes only from structure: the body of `Tasks()` ending, a sibling in `Tasks()` failing, a `Generator` closing (chapter 12), an exhausted `with` closing its contents (below), or an enclosing `with` being interrupted. To stop one task on command, start it in its own `Tasks()` and end that `with`, or close a `Queue` as a stop signal.

- Interruption takes effect at the target task's next suspension point. A wait that has already been answered returns its result first, so a value taken from a `Queue`, an accepted `offer`, or permits of a `Semaphore` are never lost.
- From that point, the task unwinds, running every `release` from the inside out.
- A task is not interrupted while a `release` is running (except by local exhaustion); any pending interruption takes effect once that `release` finishes.
- Neither `escape` nor `Exit.attempt` can swallow an interruption: even if unwinding passes through an `escape`, the interruption resumes at the next suspension point.

### Exhaustion (deadlock and host non-completion)

When nothing can run and nothing can wake what waits, it is *exhaustion*, which is a **defect** (`[dyn.suspend]`, `[dyn.defect]`):

- **Local exhaustion (`deadlock`).** Every `with` watches the code inside it (its inits and releases, its body, the tasks of any `Tasks()` / `Task.Background` made inside it, and the bodies of any `Generator`s made inside it). When all of that code waits, and every wait is for something made by that `with` or a `with` inside it, nothing from outside can ever wake it — because capabilities cannot leave their `with` (`[effect.escape]`). The innermost such `with` immediately closes everything inside it and ends with the defect `deadlock`, regardless of what else is running outside it.
- **Global exhaustion.** When the host reports that it will deliver no more completions while calls to `@external suspend fn` are still waiting, each such call ends with the defect ``the host will not complete `f` `` (naming the external function), in the order they started waiting.
- **Virtual time is not exhausted.** A wait on `TestClock` advances the clock when nothing else can run, rather than triggering exhaustion (`[effect.state]`).

```emel
import Std.Queue.{Queue, QueueClosed}
import Std.Task.{Tasks}

fn main() -> () fails QueueClosed {
  with a = Queue[Int](capacity: 1), b = Queue[Int](capacity: 1), tasks = Tasks() {
    t = tasks.start(|| {
      x = a.take()
      b.offer(x)
    })
    _ = tasks.start(|| {
      y = b.take()
      a.offer(y)
    })
    t.join()
  }
}
```

```console
$ emela run
defect: deadlock
  note: the body waits in `join`
  note: a task waits in `take` of `a`
  note: a task waits in `take` of `b`
$ echo $?
101
```

The defect lists up to 10 waits in the order they started waiting (naming the operation and item, or `` `yield` `` for a stopped generator), so a deadlock points straight at what is stuck. By contrast, if `main` above omitted `t.join()`, the body would end at once, `Tasks()` would close the two tasks, and the program would exit with status 0: that is closing, not exhaustion.

## `Semaphore` and `Queue`

Two built-in handlers coordinate tasks, both scoped to `with` just like `Tasks()` and requiring no `Async` (`[task.semaphore]`, `[task.queue]`):

- `Semaphore(permits: n)` bounds concurrency to `n` permits, served in the order tasks began waiting. Permits are handler members (`Permits(n:)` suspends until available; `TryPermits(n:)` takes permits only when `n` are free and no task is waiting, otherwise failing with `NoPermits`), so permits are automatically returned by `release` on normal exit, error, defect, or interruption. `Semaphore.with_permit` / `with_permits` and `try_with_permit` / `try_with_permits` wrap the `with` for convenience. `available()` counts free permits at that instant and is not atomic with a later acquisition.
- `Queue[A](capacity: c)` is a bounded FIFO channel: `offer(v)` waits while full, `take()` waits while empty, `try_offer` and `try_take` do not suspend, `size()` and `is_closed()` inspect the queue, and `close()` closes it so remaining items drain and further `offer`s (or `take`s once empty) fail with `QueueClosed`. Both waiting senders and waiting receivers are served in FIFO order, and an interrupted `offer` adds nothing. A `Queue(capacity: 1)` also handles one-shot handoff between tasks (the way `Task.race` receives the first finished task).

```emel
import Std.Clock.{Clock, TestClock}
import Std.Console.{Console, SystemConsole}
import Std.Instant
import Std.Queue.{Queue, QueueClosed}
import Std.Semaphore
import Std.Semaphore.{Semaphore}
import Std.State.{State}
import Std.Task
import Std.Task.{Tasks}

fn main() {
  start = Instant.from_unix_milliseconds(0)
  with SystemConsole {
    console <- Console
    (_, _) = State.run(start, || {
      with TestClock {
        # Queue(capacity: 1): one-shot handoff
        with ready = Queue(capacity: 1), tasks = Tasks() {
          _ = tasks.start(|| {
            clock <- Clock
            clock.sleep(10)
            _ = ready.try_offer(8080)
            ()
          })
          port = ready.take() escape {
            QueueClosed -> panic("never closed")
          }
          console.print_line("listening on #{port}")
        }

        # Semaphore: bound concurrency
        with limit = Semaphore(permits: 2) {
          results = Task.map([1, 2, 3, 4], |id| {
            Semaphore.with_permit(limit, || {
              clock <- Clock
              clock.sleep(10)
              id * 10
            })
          })
          console.print_line("results: #{results}")
        }

        # Queue: bounded FIFO with close
        with jobs = Queue(capacity: 2), tasks = Tasks() {
          _ = tasks.start(|| {
            List.each(["a", "b", "c"], |item| jobs.offer(item))
            jobs.close()
          })
          loop drain() {
            item = jobs.take()
            console.print_line("job: #{item}")
            drain()
          } escape {
            QueueClosed -> console.print_line("queue closed")
          }
        }
      }
    })
  }
}
```

```console
$ emela run
listening on 8080
results: [10, 20, 30, 40]
job: a
job: b
job: c
queue closed
```

The type argument of `Queue` is inferred from how its capability is used, or can be written explicitly (`Queue[String](capacity: 2)`). Because `Semaphore` and `Queue` are capabilities of their `with`, any task that uses them must live inside a `Tasks()` or `Task.Background` nested inside their `with` or written after them in the same `with`, so they are never used after their scope ends.

Generators (chapter 12) and tasks also compose directly: tasks started inside a `Generator` body may call `out.yield(v)` on the generator's `Yield` capability, queuing yielded values in order while sibling tasks keep running until the generator closes (`[api.std.generator]`).

## Summary

- Only declarations (`suspend fn`, `suspend handler`, `@external suspend fn`) mark suspension; functions, calls, and handler implementations carry no `suspend` keyword or `resume` parameter.
- `Async` is required only by `@external suspend fn`; `Tasks`, `Task.Background`, `Semaphore`, `Queue`, and `Generator` do not require `Async`. `R: Immediate` statically forbids suspension where it would be wrong.
- Tasks run cooperatively on single-threaded fibers in FIFO order without fairness yields: a task runs until it waits or ends, and stretches without suspending calls run atomically.
- Every task lives inside `Tasks()` (interrupts leftovers on exit, cancels siblings on failure, closes on exit or failure, and forbids tasks from using their own `Tasks` capability) or `Task.Background` (waits for tasks to finish, never closes, and routes failures to `on_failure`).
- `Task.both`, `all`, `map`, `race`, and `timeout` cover common concurrency patterns in plain Emela on top of `Tasks` and `Queue`.
- `Exit.attempt` turns `Fail` and `Die` into `Exit[A, E]` values with an opaque `Cause[E]`, without catching interruption.
- Closing unwanted code interrupts it (`interrupted`); waiting with nothing able to wake it is exhaustion, a defect (`deadlock` locally, or host non-completion globally) listing what waits.
- `Semaphore` and `Queue` are scoped handlers for concurrency limits, bounded FIFO channels, and one-shot handoff.

Chapter 14 brings data, `opaque`, traits, effects, and capabilities together to show how to structure programs by composition.
