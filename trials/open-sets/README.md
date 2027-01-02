# Trial: which set type parameter an element goes into

A trial for [emela-lang/spec#103](https://github.com/emela-lang/spec/pull/103) and the rule of `[type.rules]` that chooses between set type parameters. It is not meant to be merged.

When a set has two set type parameters (`uses { M, R }`, `Box[{ M, R }]`), an effect that is not written out goes into the first one, in the order of declaration, whose limits allow it. Correct programs are rejected because of this, and more of them with emela-lang/spec#103. The trial changes the order and asks:

1. Which programs does another order accept, and which does it reject that are accepted today?
2. Does the answer depend on emela-lang/spec#103?

## What is in the branch

- The first commit, by Allianaab2m, is the inference of emela-lang/spec#103 (commit b7332eaf of bea4dev/emela), put on top of main 91343f42.
- The others add the environment variable `EMELA_OPEN` and this directory.

Only the type checker is changed. Each letter in `EMELA_OPEN` is a switch:

| Letter | What it does |
|---|---|
| `c` | Leaves out the inference of emela-lang/spec#103. `c` alone is the type checker of main |
| `r` | A parameter that is contained in one that has to be `Immediate` comes after the others, as that one does |
| `g` | Among those of the same rank, a parameter that appears in the type of the definition being inferred (its result or its `uses`) comes after the others |
| `s`, `a` | Given up: the parameter that emela-lang/spec#103 adds counts as empty at first (`s`), or a written one in a result too (`a`). `s` rejects a program again once its inferred types are written out. `a` rejects programs that are accepted today |

## How to try it

```sh
cargo build -p emela-cli
trials/open-sets/run.sh target/debug/emela
EMELA_OPEN=crg target/debug/emela check trials/open-sets/programs/part_fn.emel
```

`random_programs.py` compares two builds on random programs. To count what is accepted by main and rejected with both changes, give it a build of main and one of this branch:

```sh
EMELA_OPEN=rg python trials/open-sets/random_programs.py <emela of main> target/debug/emela 400 1000
```

## Results

Every program is correct: some choice for each effect satisfies all constraints, or passing the value would do no harm.

| Program | What it does | main (`c`) | Order only (`crg`) | emela-lang/spec#103 only (not set) | Both (`rg`) |
|---|---|---|---|---|---|
| `part_fn` | Passes a function without effects that went through an fn without a return type | E4301 | ok | E4301 | ok |
| `part_fn_immediate` | `part_fn` with `R: Immediate` | E4301 | E4301 | E4301 | E4301 |
| `part_needs_none` | `part_fn` with `Box` in place of a function | E4301 | ok | E4301 | ok |
| `part_needs_tick` | Passes the same `Box` where `Box[Tick]` is expected | ok | E4301 | ok | ok |
| `part_inferred` | `part_needs_none`, where the empty `Box` comes from an fn without a return type | ok | ok | E4301 | ok |
| `part_inferred_immediate` | `part_inferred` with `R: Immediate` | ok | ok | E4301 | E4301 |
| `still_written` | Puts a part that waits next to one that is `Immediate`, with the type written | E4302 | ok | E4302 | ok |
| `still_inferred` | The same without the type | ok | ok | E4302 | ok |
| `nested_beside` | Puts parts from fns without a return type next to each other, nested | E4301 | E4301 | ok | ok |
| `both_inferred` | The example of emela-lang/spec#103 | E4301 | E4301 | ok | ok |
| `both_written` | The same with `-> Box[Tick]` written | E4301 | E4301 | E4301 | E4301 |
| `both_parameter` | The same with a parameter of type `Box[Tick]` | E4301 | E4301 | E4301 | E4301 |

Of 700 random programs that main accepts (seeds 1000 to 1399 and 2000 to 2299), these are rejected:

| Order only (`crg`) | emela-lang/spec#103 only (not set) | Both (`rg`) |
|---|---|---|
| 2 | 5 | 1 |

`part_needs_none` and `part_needs_tick` show why the order alone is not enough. Set type arguments of a named type are compared for equality, so without emela-lang/spec#103 the type of `part` is either `Box[{}]` or `Box[Tick]`, and only one of the two programs can be accepted.

## What was not checked

- The time that inference takes. `g` looks at all constraints again for each choice.
- The native target and the tests of `emela-driver`.
