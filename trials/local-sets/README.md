# Trial: capability sets of local functions

A trial for [emela-lang/spec#202](https://github.com/emela-lang/spec/issues/202) and [emela-lang/spec#104](https://github.com/emela-lang/spec/pull/104). It is not meant to be merged. It answers two questions about a local fn, or an anonymous function bound to a name, that takes a capability or a value bound to one:

1. Can its sets be decided at each use, as those of a top-level fn are, while its value types stay monomorphic? (emela-lang/spec#202)
2. Can that be combined with quantifying the type of the function itself (emela-lang/spec#104), and can the latter be extended beyond local functions?

The two do different things:

- **Sets for each use**: each place that names the function gets sets of its own. From there on, it is an ordinary function value with one set.
- **Quantified type**: the function value itself takes a value of any capability, also after it was chosen with `if` or put in a list. Its result cannot have what it receives.

## What is in the branch

- The first commit decides the sets for each use. It is also the branch `trial/local-sets-per-use`. How it works and what it does not do is in `crates/emela-types/src/body/per_use.rs`.
- The second commit, by bea4dev, is the implementation of emela-lang/spec#104 (commit 36dc3239 of bea4dev/emela), put on top of the first without its tests and its help for E4405. A function is quantified first. If it lets what it receives leave, it goes back to sets for each use.
- The third commit adds the environment variable below, the two wider settings, and this directory.

Only the type checker is changed. The environment variable `EMELA_QUANTIFY` says what is quantified:

| `EMELA_QUANTIFY` | Quantified |
|---|---|
| not set | nothing: only sets for each use |
| `L` | local fns and bound anonymous functions with a parameter such as `t: Ticket` (`type Ticket(n: Int) uses Desk`), as in emela-lang/spec#104 |
| `LC` | also those with a parameter such as `c: use Desk` |
| `LCT` | also a top-level fn without type parameters, where it is named but not called |

`C` and `T` do nothing without `L`.

## How to try it

```sh
cargo build -p emela-cli
target/debug/emela check path/to/program.emel
EMELA_QUANTIFY=LCT target/debug/emela check path/to/program.emel
```

In PowerShell, set the variable first: `$env:EMELA_QUANTIFY = "LCT"`.

`run.sh` needs bash and checks every program in `programs/` in the four settings:

```sh
bash trials/local-sets/run.sh "$PWD/target/debug/emela"
```

It prints the last four columns of this table. The column "main" is the compiler of emela-lang/emela at 91343f42.

| Program | What it does | main | not set | `L` | `LC` | `LCT` |
|---|---|---|---|---|---|---|
| `name_read` | uses a name with two capabilities | E4405 | ok | ok | ok | ok |
| `name_return` | the same; the result has what it receives | E4405 | ok | ok | ok | ok |
| `name_cap` | the same with a parameter `c: use Desk` | E4405 | ok | ok | ok | ok |
| `name_for` | a local fn as the right side of `for` | E4405 | ok | ok | ok | ok |
| `value_if` | chooses a function with `if`, then uses it with two capabilities | E4405 | E4405 | ok | ok | ok |
| `value_list` | takes the function out of a list | E4405 | E4405 | ok | ok | ok |
| `value_if_written` | `value_if` with the type of the chosen function written | ok | ok | ok | ok | ok |
| `value_if_cap` | `value_if` with a parameter `c: use Desk` | E4405 | E4405 | E4405 | ok | ok |
| `value_if_top` | `value_if` with top-level fns | E4405 | E4405 | E4405 | E4405 | ok |
| `value_list_top` | `value_list` with top-level fns | E4405 | E4405 | E4405 | E4405 | ok |
| `value_from_fn` | a top-level fn without a return type returns the chosen function | E4405 | E4405 | E4405 | E4405 | ok |
| `value_if_return` | `value_if`; the result has what it receives | E4405 | E4405 | E4405 | E4405 | E4405 |
| `value_if_generic` | `value_if_top` with a type parameter | E4405 | E4405 | E4405 | E4405 | E4405 |
| `value_if_and_none` | `value_if` next to two functions that need one type | E4405 | E4405 | E4405 | E4405 | E4405 |
| `self_local` | a local fn calls itself with a capability of its own `with` | E4405 | E4405 | ok | ok | ok |
| `self_top` | the same with a top-level fn without `uses` | E4405 | E4405 | E4405 | E4405 | E4405 |
| `self_top_uses` | the same with `uses {}` written | ok | ok | ok | ok | ok |
| `errors_twice` | passes a function that fails and one that does not | E3201 | ok | ok | ok | ok |
| `leak_*` | four functions that keep or return what they receive | E4405 | E4405 | E4405 | E4405 | E4405 |

The `leak_*` programs have to stay errors: what they receive is used after its `with` has ended.

`random_programs.py` needs Python 3 and a second compiler, built from main. It makes random programs with such functions, and compares what the two compilers accept:

```sh
python trials/local-sets/random_programs.py path/to/main/emela target/debug/emela 1 500
```

The last line says how many programs each accepts, and how many differ. None did in 4,000 programs without `EMELA_QUANTIFY`, nor in 600 with `LC`. The programs have neither `if` nor lists of functions, top-level fns, or errors.

## What it does not do

- `errors_twice` passes `check`, but `run` and `build` panic in the compiler: the later stages give a function one way of being called, failing or not.
- `value_if_return` needs a quantified function type whose result has what it receives (emela-lang/spec#109).
- `value_if_and_none`: each half is accepted in a fn of its own. `chosen` needs `one` and `two` quantified, and the list `[none, both]` needs `none` not quantified. By the rule of emela-lang/spec#104, either every function that lets nothing leave is quantified in a definition, or none is.
- A group of definitions is inferred again when a function in it turns out to let something leave. The time was not measured.
- The tests of the repository pass without `EMELA_QUANTIFY`. With it, four tests of `emela-types` differ in the types that they print.
