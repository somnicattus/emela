# Trial: reclaiming cycles of states at the end of a with

A trial for [emela-lang/spec#194](https://github.com/emela-lang/spec/pull/194) (`newable` and `new`). It is not meant to be merged. It answers one question: when states can hold each other, can the native target give their memory back without a new rule in the language?

## What it does

- The first commit lets one with make any number of states. It has its own spelling: `with state = Stateful()` stands for `with state = newable State`, and `state.State(v)` for `new state(v)`.
- The second commit keeps the cells of these states in a list that belongs to the with. A cell takes itself out of the list when it is freed. When the with ends (also with a failure or a defect), the cells that are left are emptied, which breaks the cycles.
- A cell whose content can reach neither a function nor a capability cannot be in a cycle, and is not put in the list.

## What it does not do

- Cycles stay in memory until their with ends, so they accumulate in a with that stays open.
- States inside a `dyn handler` are not in the list.
- Only native is done. JS leaves memory to the host, and compiling these states to WASM is an internal error.
- It relies on no state leaving its with, so emela-lang/emela#1783 has to be fixed first.

## How to run it

The scripts need bash, a C compiler and Python 3. They were run on Ubuntu.

```sh
cargo build -p emela-cli
bash trials/region-end/run.sh "$PWD/target/debug/emela" "$PWD/trials/region-end" e0_ring e1_ring_fail
```

`run.sh` runs each program with the leak check in four ways: `off` (no list), `refs` (every cell that holds a reference is in the list), `types` (the default) and `asan` (the default with AddressSanitizer). Exit code 99 means that allocations are left. `e2_ring_defect` ends with a defect on purpose (exit code 101).

`perf.sh` compares times and peak memory with a compiler built from the first commit.

The `e*` programs make cycles, except `e3_release_early` and `e7_self_overwrite`, which leave nothing. The `p*` programs are for `perf.sh`. `p8_plain_state` uses only `with st = State(...)`: the C emitted for it does not change, and neither does its time.
