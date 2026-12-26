# 12. Generators and `for`

Chapter 4 showed how to repeat pure computations with collection functions, recursion, and `loop`. Sometimes, however, values should be produced lazily one at a time — reading lines from a file, streaming pages from an API, or walking an infinite sequence — and stopped early without computing the rest, while still cleaning up any resources held by the producer.

Emela provides *generators* for pull-based production (`Std.Generator`), sequences built on them (`Std.Seq`), and the `for` expression to walk them (`[fn.loop]`, `[api.std.generator]`, `[api.std.seq]`). Because a generator is a built-in handler opened with `with`, closing it early runs every `release` inside it (chapter 11) — and introduces Emela's suspension model on a single fiber before chapter 13 adds concurrent tasks.

## `for` and `Std.Seq`

A `for` expression runs its body for each value that a sequence yields, binding a fresh variable on every step (`[fn.loop]`):

```emel
import Std.Console.{Console, SystemConsole}
import Std.Seq

fn show_first_long(lines: List[String]) -> () uses { Console } {
  console <- Console
  for line <- Seq.from_list(lines) {
    if String.length(line) > 5 {
      console.print_line(line)
      break
    }
  }
}

fn main() {
  with SystemConsole {
    show_first_long(["hi", "emela", "generator", "ignored"])
  }
}
```

```console
$ emela run
generator
```

- `for pattern <- source { body }` is an expression of type `()`. Because variables never change and `for` returns `()`, `for` is used when the body performs an effect (printing, updating `State`, yielding to another generator, or failing) rather than accumulating a pure value.
- The left side of `<-` is an irrefutable pattern, just like a binding (`for (total, item) <- ...`, E3108).
- `break` is an expression of type `Never` that ends the innermost lexically enclosing `for`. It takes no value and is not an error, so an `escape` does not catch it. Writing `break` outside a `for`, or inside an anonymous function, a local `fn`, or the right side of another `for` inside the body, is a compile error (E3113).

`Std.Seq` provides composable operations over sequences (`[api.std.seq]`). A sequence is a function of type `fn(use Yield[A, ()]) -> () fails E uses { R }` (written `Seq[A, E, R]` in the specification). Transformations return a new sequence without running the source until a consumer pulls from it:

```emel
import Std.Seq

fn main() {
  xs = Seq.from_list([1, 2, 3, 4, 5, 6, 7, 8])
    |> Seq.filter(|n| n % 2 == 0)
    |> Seq.map(|n| n * 10)
    |> Seq.take(3)
    |> Seq.to_list
  dbg(xs)

  running = Seq.from_list([10, 20, 30])
    |> Seq.scan(0, |acc, x| acc + x)
    |> Seq.to_list
  dbg(running)
  ()
}
```

```console
$ emela run
[20, 40, 60]
[(10, 10), (30, 20), (60, 30)]
```

| Function | What it does |
|---|---|
| `Seq.from_list(xs)` | Yields the elements of `xs` in order |
| `Seq.map(seq, f)` | Yields `f(x)` for each element |
| `Seq.filter(seq, keep)` | Yields elements for which `keep(x)` is `True` |
| `Seq.take(seq, n)` | Yields the first `n` elements and closes `seq` (for `n <= 0`, never starts `seq`) |
| `Seq.scan(seq, init, f)` | Yields `(acc, x)` after updating `acc` with `f(acc, x)` for each element |
| `Seq.to_list(seq)` | Collects all yielded elements into a `List` |
| `Seq.find(seq, matches)` | Returns the first matching element as `Option` and closes `seq` |
| `Seq.fold(seq, init, f)` | Folds the elements from the front |

The callback functions `f`, `keep`, and `matches` passed to `Seq` functions are pure (`fails {} uses {}`). When a transformation needs effects or errors, write a generator with `for` that yields the transformed values instead.

## Writing a generator (`Yield` and `Generator`)

Under the hood, every sequence uses two built-in `@intrinsic` effects from `Std.Generator`: `Yield[Y, I]` and `Generator[Y, I, A, E]` (`[api.std.generator]`):

```emel
@intrinsic
pub effect Yield[Y, I] {
  suspend fn yield(value: Y) -> I
}

pub enum Step[Y, A] {
  Yielded(Y)
  Done(A)
}
  derive Eq, Show

@intrinsic
pub effect Generator[Y, I, A, E] {
  suspend fn next(input: I) -> Step[Y, A] fails E
}

@intrinsic
pub handler Generator[Y, I, A, E, R](
  body: fn(use Yield[Y, I], I) -> A fails E uses { R },
): Generator[Y, I, A, E]
```

A producer takes a `use Yield[Y, I]` capability and calls `out.yield(value)` whenever it has a value ready; the consumer opens `Generator` in a `with` and drives it with `g.next(input)`:

```emel
import Std.Generator.{Generator, Yield}

fn count_from(out: use Yield[Int, ()], start: Int) -> () {
  loop step(n: start) {
    out.yield(n)
    step(n + 1)
  }
}

fn main() {
  with g = Generator(|out, _: ()| count_from(out, 1)) {
    dbg(g.next(()))
    dbg(g.next(()))
    dbg(g.next(()))
    ()
  }
}
```

```console
$ emela run
Yielded(1)
Yielded(2)
Yielded(3)
```

- `count_from` is infinite, yet `main` pulls only three values and exits cleanly.
- Nothing provides `Yield` by name: the `Generator` handler hands its body a `use Yield[Y, I]` capability as the first argument. Because capabilities are tracked individually, nested generators never confuse which generator receives a `yield`: each `out.yield(v)` goes to the generator that created `out`.
- The body can pass `out` to helper functions, into handlers, or (in chapter 13) to tasks started inside the generator, while the type system still forbids `out` from escaping the generator body (E4405).
- The second type parameter `I` supports two-way communication: the `input` of the first `g.next(input)` becomes the second argument of `body`, and each later `g.next(input)` becomes the return value of the `out.yield(...)` call where the generator paused:

```emel
import Std.Generator.{Generator, Yield}

fn accumulator(out: use Yield[Int, Int], first: Int) -> Int {
  loop step(total: first) {
    delta = out.yield(total)
    if delta == 0 { total } else { step(total + delta) }
  }
}

fn main() {
  with g = Generator(accumulator) {
    dbg(g.next(10))
    dbg(g.next(5))
    dbg(g.next(3))
    dbg(g.next(0))
    dbg(g.next(99))
    ()
  }
}
```

```console
$ emela run
Yielded(10)
Yielded(15)
Yielded(18)
Done(18)
Done(18)
```

- Once `body` ends, every further call to `g.next(...)` returns the same `Done(a)` (or ends with the same error or defect) without re-running `body`.
- Only `Yield` pauses `next`. Any other effects `R` used by `body` are requirements of `Generator` and are satisfied outside the `with` as usual. Crucially, `Generator` itself does **not** require `Async`: a pure generator like `count_from` or `accumulator` runs synchronously and has an empty (and therefore `Immediate`) `R` outside its `with` (`[effect.async]`, chapter 13).

## How `for` works

A `for` expression is not a separate runtime primitive; it is a shorthand over `Generator` and `loop` (`[fn.loop]`):

```emel
# This:
for x <- e {
  body
}

# Means the same as (with `break` leaving the loop):
with g = Generator(|out, _| e(out)) {
  loop step() {
    g.next(()) match {
      Yielded(x) -> {
        body
        step()
      }
      Done(_) -> ()
    }
  }
}
```

Several practical rules follow directly from this rewrite:

- **Writing the source `e`.** `e` must be a function taking `use Yield[Y, ()]` (its return value `A` is discarded, so a source that ends in `fail` or `panic` needs no dummy return value). A top-level function taking only `out` can be written by name (`for x <- ticks { ... }`); one with extra arguments is wrapped in an anonymous function (`for n <- |out| count_from(out, 10) { ... }`); inline production is the body of one (`for n <- |out| { ... } { ... }`).
- **Errors and effects flow naturally.** The `E` and `R` of `e` (both evaluating `e` and running its body) and of `body` become the `E` and `R` of the `for` expression.
- **No pre-bound closures as `e`.** Each `for` creates a fresh `Yield` capability. Because a local `fn` or an anonymous function bound to a variable is not generalized over a capability parameter (`[fn.block]`), defining `src = |out| count_from(out, 1)` outside a `for` and then writing `for x <- src { ... }` tries to let that `for`'s capability escape its scope (E4405). Write the anonymous function inline at `<-` or use a top-level `fn` (such as `Seq.from_list(xs)`).
- **`for` inside a non-`Immediate` `fn` operation.** Because `g.next(())` is a `suspend fn` operation, writing `for` directly inside the implementation of an ordinary `fn` operation whose `R` is not `Immediate` is rejected (E4303), even if the sequence only walks a `List`. Moving the `for` into a helper function whose own `R` is `Immediate` satisfies the check (`[fn.loop]`, `[effect.decl]`).

## Closing, `release`, and exhaustion

Because a generator lives in a `with`, leaving the `with` — whether normally, through `break`, through `Seq.take`, or through an error or defect — runs `Generator`'s `release` and *closes* the generator (`[api.std.generator]`):

```emel
import Std.Console.{Console, SystemConsole}
import Std.Generator.{Yield}
import Std.Seq

effect Source {
  fn next_line(index: Int) -> Option[String]
}

handler OpenSource: Source {
  init {
    console <- Console
    console.print_line("source opened")
    Self
  }

  release {
    console <- Console
    console.print_line("source closed")
  }

  fn next_line(index) {
    if index < 5 { Some("line #{index}") } else { None }
  }
}

fn stream_lines(out: use Yield[String, ()]) -> () uses { Console } {
  with OpenSource() {
    src <- Source
    loop step(i: 0) {
      src.next_line(i) match {
        Some(line) -> {
          out.yield(line)
          step(i + 1)
        }
        None -> ()
      }
    }
  }
}

fn main() {
  with SystemConsole {
    first_two = stream_lines |> Seq.take(2) |> Seq.to_list
    console <- Console
    console.print_line("got: #{first_two}")
  }
}
```

```console
$ emela run
source opened
source closed
got: ["line 0", "line 1"]
```

- When `Seq.take(2)` stops pulling after `"line 1"`, its `Generator`'s `release` interrupts `stream_lines` at the suspended `out.yield("line 1")` call and unwinds its `with OpenSource()` block, printing `"source closed"` before `to_list` returns.
- If a generator is opened and closed without `next` ever being called (as in `Seq.take(stream_lines, 0)`), `body` never starts, so `OpenSource`'s `init` never runs either.
- A handler's `release` is forbidden from using a `Yield` capability directly (E4016, `[effect.handler]`). While a generator is being closed, no further `next` call can arrive. If a `release` nevertheless reaches a `yield` indirectly — by calling an operation of some other effect whose handler holds the generator's `Yield` capability — that `yield` waits forever with nothing inside the `with` able to wake it. Emela detects this immediately as *local exhaustion* (`deadlock`, `[dyn.suspend]`), which chapter 13 covers in full.

## Summary

- `for pattern <- source { body }` iterates lazily over values yielded by a generator and has type `()`; `break` (type `Never`) leaves the innermost `for`.
- `Std.Seq` provides composable lazy sequence operations (`from_list`, `map`, `filter`, `take`, `scan`, `to_list`, `find`, `fold`) over functions of type `fn(use Yield[A, ()]) -> () fails E uses { R }`.
- `Generator` and `Yield` are built-in `@intrinsic` effects/handlers supporting one-way sequences and two-way `next(input)` / `yield(value)` communication without requiring `Async`.
- `for` desugars directly to `with g = Generator(...)` and a `loop` calling `g.next(())`.
- Closing a generator (via `break`, `Seq.take`, or leaving its `with`) interrupts the stopped body and deterministically runs all of its `release` blocks; `release` itself cannot use a `Yield` capability (E4016).

Chapter 13 extends this same suspension, interruption, and exhaustion model from a single generator to multiple concurrent tasks.
