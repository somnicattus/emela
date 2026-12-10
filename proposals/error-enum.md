---
title: error enum, an error with several variants
authors: [somnicattus]
status: draft
issue:
touches: [error.decl, error.fail, error.escape, data.enum, grammar.decl, trait.derive, dyn.error, test.constraints, diag.list]
requires: []
related: []
---

# error enum, an error with several variants

## Summary

Adds the `error enum` declaration: an error whose values are made by one of several variants, written as the variants of an enum are. An error enum is one error type and one tag. Its variants are values of that error, not tags of their own, in the way that `NotFound(id: 1)` and `NotFound(id: 2)` are values of one error. `fail` with any variant adds the tag of the error enum to E, and an escape removes the tag only when its arms handle every value of every variant (`[error.escape]`). Because an error enum is a single error type, a value of it can be bound, stored, compared and collected, which a value of "one of several errors" cannot be (`[error.decl]`).

## Motivation

### 1. The failures of one module, as one type

A module whose operations can fail in several ways has two ways to write that today:

```emel
# Several errors: the set says exactly what can happen
error Timeout(ms: Int)
error Closed
error QueryFailed(sql: String, message: String)

fn query(sql: String) -> Rows fails Timeout | Closed | QueryFailed { ... }

# One error with a field for the kind: one tag, but the kinds are not constructors
enum DbFailureKind { Timeout, Closed, Query }
error DbFailure(kind: DbFailureKind, message: String)
```

With several errors, the failures cannot be held as one value: a caller that wants to keep, log or return "whichever of these happened" has no type for it (`[error.decl]`). With one error and a kind field, every kind carries the same fields, and an escape arm for one kind is a guard or a nested pattern on a field rather than a constructor.

An error enum keeps the constructors and makes one type:

```emel
error enum DbFailure {
  Timeout(ms: Int)
  Closed
  Query(sql: String, message: String)
} derive Show, Eq

fn query(sql: String) -> Rows fails DbFailure { ... }

rows = query(sql) escape {
  Timeout(_) -> retry(sql)
} # DbFailure stays in E: Closed and Query are not handled
```

### 2. Holding and collecting errors of several kinds

Collecting the failures of several steps (an aggregate error) needs a value for each failure. Today there are two ways, and neither gives a value that can be matched, compared, encoded and decoded.

A local enum and a wrapping error, with one escape arm per error to put each failure into the enum:

```emel
enum Failure {
  Missing(NotFound)
  Db(DbFailure)
} derive Show

error Aggregate(errors: List[Failure]) derive Show

fn attempt(i: Int) -> Option[Failure] {
  {
    _ = step(i)
    None
  } escape {
    NotFound(id:) -> Some(Missing(NotFound(id:)))
    DbFailure(..) -> ... # one arm per variant of the failure, rebuilding each value
  }
}
```

Or `Cause` values from `Std.Exit.attempt` (`[api.std.cause]`):

```emel
error Aggregate(causes: List[Cause[NotFound | DbFailure]])
```

A `Cause` does not give out its error. It can only be shown as text, asked for its kind, or raised again and caught with escape; it has no Eq, Encode or Decode, and an error holding it cannot derive Show. It also holds defects.

With an error enum, the enum that collects the failures is itself an error. It can be raised as it is, and a value of it is an ordinary value of one type:

```emel
error enum Failure {
  Missing(NotFound)
  Db(DbFailure)
} derive Show, Encode, Decode

error Aggregate(errors: List[Failure]) derive Show, Encode, Decode
```

Putting a failure into the error enum still takes one escape arm per error in this proposal. Converting into an error enum without those arms is left to a later proposal (see Open questions).

### 3. Encoding keeps the kind

A derived Encode of an error writes an object of its fields, as for a type (`[trait.derive]`), so the name of the error is not in the result: `NotFound(id: 1)` and `Gone(id: 1)` both encode as `{"id": 1}`. A derived Encode of an error enum writes `Std.Dynamic.variant(name, contents)`, as for an enum, so the variant is kept and a derived Decode can read it back.

## Proposal

### Syntax

Add `error_enum_decl` to `item` in `[grammar.decl]`:

```ebnf
item           = fn_decl | type_decl | enum_decl | error_decl | error_enum_decl | const_decl
               | effect_decl | handler_decl | layer_decl | trait_decl
error_enum_decl = "error" "enum" type_name "{" variant { sep variant } "}" [ derive ]
```

- `variant` is the variant of an enum (`[data.enum]`): annotations, no contents, positional contents or named contents, and one variant cannot mix named and positional fields (E1202).
- An error enum has no type parameters and no `uses` clause. An error declaration has neither (`error_decl`), and the grammar does not allow them here either.
- An error enum has at least one variant (the grammar requires one).
- `error` followed by `enum` is not an `error_decl`, because `enum` is a reserved word and cannot be a `type_name`. No program that parses today changes meaning.

### Meaning

#### Declaration and names

- An error enum defines a type with the name of the declaration and a constructor for each variant. The type is an error type (`[error.decl]`): it MAY be the type of `e` in `fail e`, and a type parameter used both as the type of a value and as an error set MAY be instantiated with it (`[error.fail]`).
- The variants are names in the scope of the error enum and can be written qualified by it (`DbFailure.Timeout(ms: 1)`), and the rules of `[module.resolution]` for the variants of an enum apply unchanged: a variant does not collide with a variant of another enum, and collides with any other constructor of the module and with a type of the same name (E2103). In particular, a variant cannot have the name of an error declared in the same module, so a variant that holds an error is named for its role (`Missing(NotFound)`).
- A value of an error enum is an ordinary value of its type, as a value of an error is (`[error.decl]`). It MAY be bound, passed, stored in a data structure, and matched with `match`. `match` on it is checked for exhaustiveness as `match` on an enum is.

#### Identification

- An error enum is identified by its name, as an error is identified by its tag name (`[error.decl]`). Its variants are values of that error and play no part in identification, in the same way that fields do not: `Timeout(ms: 1)` and `Closed` are the same error `DbFailure`.
- `fail e`, where `e` is a value of an error enum, adds the tag of the error enum to E (`[error.fail]`). A `fails` clause names the error enum (`fails DbFailure`); a variant cannot be written there.

#### escape

- The variants of an error enum are error constructors for the pattern of an escape arm (`[error.escape]`). A pattern MAY nest: `Missing(NotFound(id:)) -> ...`.
- The tag of an error enum is removed from E only when the arms without guards for it together handle all its values, which for an error enum means all the values of all its variants. This is the existing rule of `[error.escape]`: an arm `Timeout(_)` alone handles some values of `DbFailure`, so `DbFailure` stays in E and the other values propagate, and the arms `Timeout(_)`, `Closed` and `Query(..)` together remove it.
- W3201 and W3101 apply as they do now: an arm for a variant of an error enum that the original expression cannot raise is W3201, and an arm covered by the arms above it is W3101.
- `_` is unchanged.

#### derive

- An error enum MAY derive the traits an enum MAY derive (`[trait.derive]`), and the derived implementations are those of an enum: Show writes the variant as for an enum (`Timeout(ms: 1)`, `Missing(NotFound(id: 1))`), Encode writes `Std.Dynamic.variant(name, contents)`, Decode reads it, Shaped gives Variants.

#### Display of an error that reaches main or a test

- `[dyn.error]` shows an error that reaches main with the Show of its type when it has one, and otherwise only the name of the error. For an error enum without Show, the name shown is the name of the error enum and the variant, qualified as they can be written: `error: DbFailure.Timeout`. A test shows errors the same way (`[test.constraints]`).

### Typing rules

1. An error enum declaration `error enum F { V1 ..., Vn ... }` defines the type `F`, which is an error type, and constructors `Vi` whose result type is `F`.
2. `fail e` with `e : F` adds the tag `F` to E.
3. In `expr escape { arms }`, an arm whose pattern is a constructor `Vi` of an error enum `F` handles values of `F`. The tag `F` is removed from the E of `expr` exactly when the arms without guards whose patterns are constructors of `F` are exhaustive for `F`, as `match` arms would be.

## Diagnostics

- [ ] No new diagnostic. Existing ones that now also cover error enums:
  - `E2103`: a variant of an error enum with the name of another constructor or a type of the module
  - `E2106`: the text "a constructor that is not an error" counts the variants of an error enum as errors
  - `E3202`: `fail` accepts a value of an error enum
  - `W3201`, `W3101`: arms for variants of an error enum

## Compatibility

- `error enum` does not parse today (`enum` is a reserved word and cannot follow `error` in `error_decl`), so no existing program changes meaning.
- `[error.decl]` keeps "only a single error type can be handled as a value": an error enum is a single error type. The sentence "the error set is the only place in the language where a union appears" also stays: an error enum is a closed sum, as an enum is (`[data.enum]`), not a union.
- No standard library error changes in this proposal.

## Implementation

- Syntax: parse `error enum` into a declaration with variants, as an enum, marked as an error.
- Resolution: the variants are error constructors for escape arms (E2106).
- Type checking: the error enum is one tag in error sets. For escape, remove the tag when the arms for it are exhaustive, using the exhaustiveness check of `match`.
- Core IR: an error is already an enum marked as an error (`enums[id].error`), with one variant. An error enum is such an enum with several variants.
- JS: an error value carries a descriptor in `$tag`, compared by identity, and patterns of an error never look at the variant because an error has one constructor (`emela-codegen-js/src/emit/errors.rs`). An error enum gets one descriptor per variant; an arm compares the descriptor of its variant, and `fail err` of a type parameter keeps working because the value carries its descriptor.
- Native: an error value's descriptor already holds both the variant tag and the error's enum id (`emela-codegen-c/src/emit/value.rs`). WASM is to be checked.

## Alternatives

1. **A local enum and a wrapping error** (Motivation 2): works today. Every failure needs an escape arm that rebuilds the error to put it into the enum, and the enum is not an error, so it cannot be raised as it is.
2. **A list of `Cause` values** (Motivation 2): works today, but a `Cause` cannot be matched, compared, encoded or decoded, and it also holds defects.
3. **Every error as a variant of one open `Error` type**, with `e -> ...` binding a value of it in escape: a value of `Error` has lost which error it is. Taking it apart needs `match` with `_`, which is not checked for exhaustiveness, and Eq, Encode and Decode cannot be given to every error (Decode cannot be given to an open type at all). Raising a value of `Error` would make E "any error". Rejected.
4. **An ordinary enum that lists errors, with built-in generic errors `Failed[F]` and `Aggregate[F]` that wrap it**: errors are identified by their tag names, and the fields are values (`[error.decl]`), so an escape arm of a generic error could not tell `Failed[A]` from `Failed[B]` when the other is hidden in an opaque set variable. Identifying it by its name and type argument is a new rule just for these two errors, while an error enum keeps identification by name. Rejected.
5. **Writing a variant in a `fails` clause** (`fails DbFailure.Timeout`): would make variants tags and refine sets below the level of an error. Where a finer set is wanted, separate errors already give it.

## Prior art

- **Closed sums as error types** (Rust enums used as the error of `Result`, Swift typed throws with an enum, Haskell sum types in `Either`): a failure is a value of one closed type whose cases are constructors. Here the closed sum is also a tag of `fails` and is caught by `escape`.
- **Exception class hierarchies** (Java, Kotlin, C#): a handler for a superclass catches every subclass. An error enum is closed and an escape arm handles one variant at a time; there is no subtyping between errors.

## Open questions

- **Display without Show**: `error: DbFailure.Timeout` (the qualified name) is proposed. The alternatives are the variant alone (`error: Timeout`, which does not say which error), or the error enum alone (`error: DbFailure`, which does not say which variant).
- **Converting into an error enum with `?`** (a later proposal, after `option-error-operators`, #1034): a variant whose contents are exactly one positional field of an error type (`Missing(NotFound)`) wraps that error. When the convertible errors of an expression are all wrapped by one error enum that derives `EscapeToResult` and is in scope unqualified, `expr?` gives `Result[A, F]`, and `expr?!` raises them as `F`. The single-tag rule of #1034 is tried first, so adding an error enum never changes the meaning of an existing `?`. Whether this belongs in a separate proposal (proposed) or in #1034.
- **A variant named after an error in scope**: whether a variant written as the name of an error in scope (`error enum Failure { NotFound, DbError }`) stands for a variant with that name whose one positional field has that error type (`NotFound(NotFound)`). It saves naming each variant and makes the variants that wrap an error explicit. As written it would make a fieldless variant (`Closed`) change meaning when an error `Closed` comes into scope, and the variant would collide with the error's constructor (E2103), so it needs its own form, such as `error enum Failure = NotFound | DbError`, with variants written qualified (`Failure.NotFound(e)`).
- **Standard library errors as error enums** (for example `Std.Json.decode`, which raises `SyntaxError | DecodeError`): left to a separate proposal, because it changes APIs.

## Decision
