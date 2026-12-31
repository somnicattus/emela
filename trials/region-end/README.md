# Trial: reclaiming cycles of states at the end of a with

A trial for [emela-lang/spec#194](https://github.com/emela-lang/spec/pull/194) (`newable` and `new`). It is not meant to be merged. It answers one question: when states can hold each other, can the native target give their memory back without a new rule in the language?

## What it does

- The first commit lets one with make any number of states. It has its own spelling: `with state = Stateful()` stands for `with state = newable State`, and `state.State(v)` for `new state(v)`.
- The second commit keeps the cells of these states in a list that belongs to the with. A cell takes itself out of the list when it is freed. When the with ends (also with a failure or a defect), the cells that are left are emptied, which breaks the cycles.
- A cell whose content can reach neither a function nor a capability cannot be in a cycle, and is not put in the list.

- The last commit makes a handler one object on native, for every handler and not only for these states. A handler used to hold one closure for each operation, and each closure held what the operation captures: a state was a cell, three closures and a handler. Now a handler holds the captures and a constant table of functions, and is the environment of its operations: a state is a cell and a handler.

## What it does not do

- Cycles stay in memory until their with ends, so they accumulate in a with that stays open.
- States inside a `dyn handler` are not in the list.
- Only native is done. JS leaves memory to the host, and compiling these states to WASM is an internal error.
- It relies on no state leaving its with, so emela-lang/emela#1783 has to be fixed first.

## Types that hold a state of themselves

A type such as `type Node(id: Int, next: use State[Option[Node]])` meets emela-lang/emela#1784, and most programs with it are E4405. Set the environment variable `EXP2=1` when running the compiler to try them:

```sh
EXP2=1 target/debug/emela run --target native path/to/program.emel
```

`EXP2=1` turns on an experimental change for that defect. It is not a fix: some programs that are accepted today, with `with a = State(None)` and such a type, become E4405.

## How to run it

The scripts need bash, a C compiler and Python 3. They were run on Ubuntu.

```sh
cargo build -p emela-cli
bash trials/region-end/run.sh "$PWD/target/debug/emela" "$PWD/trials/region-end" e0_ring e1_ring_fail
```

`run.sh` runs each program with the leak check in four ways: `off` (no list), `refs` (every cell that holds a reference is in the list), `types` (the default) and `asan` (the default with AddressSanitizer). Exit code 99 means that allocations are left. `e2_ring_defect` ends with a defect on purpose (exit code 101).

`perf.sh` compares times and peak memory with a compiler built from the first commit.

`perf-objects.sh` compares the two ways of holding a handler with one compiler: `EMELA_TRIAL_HANDLER=closures` keeps the closures. Set it for `perf.sh` too, to measure the list alone. `EMELA_TRIAL_HANDLER=callers` sends every operation through the path for an operation that is not a closure made for the handler alone; no program here takes that path by itself.

The `e*` programs make cycles, except `e3_release_early` and `e7_self_overwrite`, which leave nothing. The `p*` programs are for `perf.sh`. `p8_plain_state` uses only `with st = State(...)`: the C emitted for it does not change, and neither does its time. `p9_open_handlers` and `p10_call_handlers` use only ordinary handlers, opened to a depth that is known at run time, so that the handlers are not optimised away.
