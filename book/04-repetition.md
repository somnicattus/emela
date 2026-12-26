# 4. Repetition without changing values

Emela has no `while`, and no loop that mutates a variable on each pass (`[intro.premises]`, `[fn.loop]`). A mutating loop works by changing a counter or a running total, and Emela variables do not change. In Part I, repetition is written in one of two ways instead:

- with a function that goes over a collection, such as `List.map` or `List.fold`, when the work is "do this for each element";
- with a function that calls itself — or a `loop` expression, which writes a tail-recursive one in place — when the work decides for itself when to stop.

Emela also has `for`, which iterates over values yielded by a generator with a fresh binding on each step. Because `for` produces `()` and is built on effects and handlers, Part II covers `for`, `Std.Seq`, and generators in chapter 12. This chapter covers collection functions, the rule that lets a function call itself a million times without running out of stack, and the `loop` expression that enforces that rule.

## Going over a list

The `List` module has a function for each common kind of pass over a list:

```emel
fn longest(words: List[String]) -> String {
  List.fold(words, from: "", f: |best, word| {
    if String.length(word) > String.length(best) { word } else { best }
  })
}

fn main() {
  xs = List.range(1, 11)
  dbg(xs)
  dbg(List.map(xs, |n| n * n))
  dbg(List.filter(xs, |n| n % 3 == 0))
  dbg(List.fold(xs, from: 0, f: |sum, n| sum + n))
  dbg(List.any(xs, |n| n > 9))
  dbg(List.find(xs, |n| n * n > 20))
  dbg(longest(["fig", "banana", "kiwi"]))
  ()
}
```

```console
$ emela run
[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
[1, 4, 9, 16, 25, 36, 49, 64, 81, 100]
[3, 6, 9]
55
True
Some(5)
"banana"
```

| Function | Gives |
|---|---|
| `List.range(from, to)` | The integers from `from` up to, but not including, `to` |
| `List.map(xs, f)` | A list of `f` applied to each element |
| `List.filter(xs, f)` | The elements for which `f` is `True` |
| `List.fold(xs, from: v, f: f)` | One value, combined from all the elements |
| `List.any(xs, f)` | Whether `f` is `True` for some element |
| `List.find(xs, f)` | The first element for which `f` is `True`, as an `Option` |
| `List.each(xs, f)` | Nothing; it calls `f` on each element for what `f` does |

`List.fold` is the general one: the results of most of the others can be computed with it. It starts from the value `from`, and for each element in order, it calls `f` with the value so far and the element, and keeps the result as the new value so far. In `longest`, the value so far is the longest word seen yet. What a loop would keep in a variable that changes, `fold` passes from one call of `f` to the next.

The functions call `f` on the elements in order, from the first, at most once each. `List.any` and `List.find` stop at the first element that answers the question; `Map` and `Set` provide `any` and `all` with the same short-circuiting rule (`[api.std.map]`, `[api.std.set]`). `List.each` is for functions with effects, such as printing, which chapter 6 introduces.

## Functions that call themselves

When the steps do not follow the elements of a list, a function calls itself. A list is either empty or a first element followed by the rest, and a function over a list can follow that shape:

```emel
fn sum(xs: List[Int]) -> Int {
  xs match {
    []          -> 0
    [x, ..rest] -> x + sum(rest)
  }
}

fn main() {
  dbg(sum([1, 2, 3]))
  ()
}
```

```console
$ emela run
6
```

The sum of an empty list is `0`, and the sum of any other list is its first element plus the sum of the rest. Each call works on a shorter list, so the calls end.

### Tail calls

`sum` has a cost. `x + sum(rest)` has to wait for `sum(rest)` before it can add `x`, so every call stays open until the calls after it finish, and each open call takes room on the stack. On a long enough list, the stack runs out. What happens then is up to the implementation (`[dyn.memory]`); with the current compiler, the program stops with the error of the host, such as `RangeError: Maximum call stack size exceeded` on JS.

A call that is the last thing its function does is a *tail call*, and Emela guarantees that a tail call of a function to itself takes no stack (`[fn.loop]`). It repeats in the space of one call, however many times it repeats. To use the guarantee, give the function a parameter that carries the result so far, and make the call to itself the last thing it does:

```emel
fn length[A](xs: List[A]) -> Int {
  fn go(rest: List[A], count: Int) -> Int {
    rest match {
      []           -> count
      [_, ..later] -> go(later, count + 1)
    }
  }
  go(xs, 0)
}

fn main() {
  dbg(length(List.range(0, 1000000)))
  ()
}
```

```console
$ emela run
1000000
```

`go(later, count + 1)` is the whole value of its arm, so nothing in `go` waits for it. `count` plays the part of the running total in a loop, and the local function `go` keeps that extra parameter out of the signature of `length`.

A call is in tail position when it is:

- the last expression of the function body;
- the last expression of a block that is itself in tail position;
- the body of a `match` arm, or a branch of an `if`, when the `match` or `if` is in tail position;
- the right side of `&&` or `||` in tail position.

(When the experimental `ensure` feature is enabled, the last expressions of both the rest of the block and the `instead` block are also tail positions when the enclosing block is, `[fn.loop]`, `[fn.ensure]`.)

So `x + sum(rest)` is not a tail call (the addition comes after it), and neither is a call inside an anonymous function, which runs as part of some other call. A call inside the body of a `with` (chapter 6) is not a tail call either, because the `with` still has work to do after its body ends (chapter 11), and neither is a call inside an `escape` (chapter 5).

The guarantee covers a function that calls itself, including a local function that calls its own name and a `loop` expression (below). Tail calls between two functions that call each other are not guaranteed.

### The `loop` expression

A local function like `go` above has two small drawbacks: its parameter types have to be written out, and nothing stops a mistake from putting a recursive call outside tail position. A `loop` expression writes that pattern in place (`[fn.loop]`):

```emel
fn length[A](xs: List[A]) -> Int {
  loop go(rest: xs, count: 0) {
    rest match {
      []           -> count
      [_, ..later] -> go(later, count + 1)
    }
  }
}

fn main() {
  dbg(length(List.range(0, 1000000)))
  ()
}
```

```console
$ emela run
1000000
```

`loop go(rest: xs, count: 0) { ... }` defines a function named `go` that calls itself only in tail position, and immediately calls it with `xs` and `0`:

- Each entry in the parentheses names a parameter and gives its initial value, in the form of a named argument (`rest: xs`, or `xs:` as shorthand for `xs: xs`). The initial values are evaluated from left to right in the outer scope before the body runs.
- Parameter types are not written; they are inferred from the initial values, how the parameters are used in the body, and the calls to `go`. When a type is still left open or is needed before inference determines it (such as a field access), give it through a return type or a typed binding before the `loop` (`empty: List[Int] = []`, then `acc: empty`).
- Inside the body, `go` can be called with positional or named arguments to run the body again with new values, taking no stack. `go` is visible only inside the body, and cannot be used as a value (`List.map(xs, go)` is a compile error, E3112).
- Every call to `go` *must* be in tail position. Writing a call that is not in tail position — such as `x + go(more)`, or a call inside an `escape`, a `with`, or an anonymous function inside the body — is a compile error (E3111) rather than silently using stack. An `escape` or `with` *around* the whole `loop` expression is fine.
- Unlike a local `fn`, a `loop` expression runs where it is written: its errors and effects belong to the enclosing function, and any `with` around it provides its handlers (`[effect.with]`).

### Building a list

A list is read from the front and built a little at a time (`[api.list]`). On every target, building `[n, ..steps]` and matching `[x, ..rest]` take O(1) time and share `steps` or `rest` without copying it; `List.head`, `List.tail`, and `List.is_empty` are O(1); `List.append(xs, ys)` takes O(length of `xs`) and shares `ys`; `List.reverse`, `List.map`, `List.filter`, `List.fold`, and `List.length` take O(n); and none of them uses deeper stack as the list grows. Because prepending is O(1) and reversing once is O(n), a function that builds a list puts each new element in front, `[n, ..steps]`, and when the order matters, it reverses the list once at the end:

```emel
fn collatz(start: Int) -> List[Int] {
  loop go(n: start, steps: []) {
    if n == 1 {
      List.reverse([1, ..steps])
    } else if n % 2 == 0 {
      go(n / 2, [n, ..steps])
    } else {
      go(3 * n + 1, [n, ..steps])
    }
  }
}

fn main() {
  dbg(collatz(6))
  ()
}
```

```console
$ emela run
[6, 3, 10, 5, 16, 8, 4, 2, 1]
```

Both calls of `go` are branches of an `if` in tail position, so the `loop` expression accepts them and runs in constant stack space. Even though `steps` starts as `[]`, its type `List[Int]` is inferred from `[1, ..steps]` and `[n, ..steps]`.

## Choosing between them

- To transform, select, or combine the elements of a list, use the `List` functions. The name says what the code does, and there is no stopping condition to get wrong.
- To repeat until some condition holds, use a `loop` expression when the repetition should run in constant stack space, or write a function that calls itself when the work follows a tree or other structure that needs non-tail recursion.

## Values that do not change

Repetition is the place where a language with variables that change most often uses them, and Emela does without them there as everywhere else. What it gains is that a value means the same thing wherever it is used: a list passed to a function is the same list after the call, and a value captured by a function (chapter 3) is never changed behind its back.

Some programs do need state that changes over time, such as a counter shared by several parts of a program. In Emela that is an effect, State, which chapter 10 covers. A value itself never changes (`[dyn.memory]`).

## Summary

- There is no `while` and no loop that mutates a variable. Pure repetition is a collection function, a `loop` expression, or a function that calls itself; `for` over generators is covered in chapter 12.
- `List.fold` carries a value from one element to the next, in place of a variable that a loop would change.
- A call of a function to itself in tail position takes no stack, so it can repeat any number of times. Other calls use stack, and deep enough recursion runs out of it.
- `loop name(p: initial, ...) { body }` writes a tail-recursive repetition in place with inferred parameter types, and rejects any non-tail call to `name` at compile time.
- State that changes over time is an effect, not a variable.

Chapter 5 is about errors: how a function says that it can fail, and how its caller handles the failure.
