---
title: error enum, a named set of errors that is also a type
authors: [somnicattus]
status: draft
issue:
touches: [error.decl, error.fail, error.escape, error.fails, data.enum, grammar.decl, trait.derive, diag.list]
requires: []
related: []
---

# error enum, a named set of errors that is also a type

## Summary

Adds the `error enum` declaration, which names a set of existing errors:

```emel
error enum DbFailure = Timeout | Closed | QueryFailed
```

The name stands for the set in a `fails` clause (`fails DbFailure` is `fails Timeout | Closed | QueryFailed`), and it is also a type: a value of `DbFailure` is a value of one of its member errors. An escape arm `DbFailure(f)` handles every member error at once and binds it as one value, `fail f` raises the member error that `f` holds, and `match` on `f` takes it apart with the constructors of the member errors. No new tag is introduced: the tags in E are still those of the member errors, so handling one of them (`Timeout(_)`) removes exactly that tag.

A value of "one of several errors" has no type today (`[error.decl]`), which is why an escape arm cannot bind a variable (`[error.escape]`). An error enum gives that value a type, for the sets of errors that a program names, and only for those.

## Motivation

### 1. Holding and collecting errors of several kinds

Collecting the failures of several steps needs a value for each failure. Today there are two ways, and neither is short or gives a value that can be matched, compared, encoded and decoded. (The examples hold a failure in `Result`, which `option-error-operators`, #1034, adds to the Prelude.)

A local enum that wraps each error, with one escape arm per error that rebuilds the value to put it into the enum, and the reverse `match` to raise it again:

```emel
enum Failure {
  Missing(NotFound)
  Db(DbError)
} derive Show

fn attempt(i: Int) -> Result[(), Failure] {
  {
    _ = step(i)
    Ok(())
  } escape {
    NotFound(id:)     -> Err(Missing(NotFound(id:)))
    DbError(message:) -> Err(Db(DbError(message:)))
  }
}

fn raise(f: Failure) -> Never fails NotFound | DbError {
  f match {
    Missing(e) -> fail e
    Db(e)      -> fail e
  }
}
```

Or `Cause` values from `Std.Exit.attempt` (`[api.std.cause]`), as in `error Aggregate(causes: List[Cause[NotFound | DbError]])`. A `Cause` does not give out its error: it can be shown as text, asked for its kind, or raised again and caught with escape. It has no Eq, Encode or Decode, an error holding it cannot derive Show, and it also holds defects.

With an error enum:

```emel
error enum Failure = NotFound | DbError derive Show, Encode, Decode

error Aggregate(errors: List[Failure]) derive Show, Encode, Decode

fn attempt(i: Int) -> Result[(), Failure] {
  {
    _ = step(i)
    Ok(())
  } escape {
    Failure(f) -> Err(f)
  }
}

fn raise(f: Failure) -> Never fails Failure {
  fail f
}
```

### 2. The failures of one module, under one name

A module whose operations can fail in several ways lists its errors in every signature (`fails Timeout | Closed | QueryFailed`), and a caller that wants to keep "whichever of these happened" has no type for it. Making one error with a field for the kind gives one name, but then every kind carries the same fields, and handling one kind is a guard or a nested pattern instead of a constructor. An error enum gives the set a name and a type, and keeps each error a tag of its own:

```emel
error Timeout(ms: Int)
error Closed
error QueryFailed(sql: String, message: String)

pub error enum DbFailure = Timeout | Closed | QueryFailed derive Show

pub fn query(sql: String) -> Rows fails DbFailure { ... }

rows = query(sql) escape {
  Timeout(_) -> retry(sql)
} # fails Closed | QueryFailed
```

## Proposal

### Syntax

Add `error_enum_decl` to `item` in `[grammar.decl]`:

```ebnf
item            = fn_decl | type_decl | enum_decl | error_decl | error_enum_decl | const_decl
                | effect_decl | handler_decl | layer_decl | trait_decl
error_enum_decl = "error" "enum" type_name "=" type_ref { "|" type_ref } [ derive ]
```

- `error` followed by `enum` is not an `error_decl`, because `enum` is a reserved word and cannot be a `type_name`. No program that parses today changes meaning.
- Each `type_ref` names an error or another error enum (a member). An error enum has no type parameters, no `uses` clause, and no variants of its own.
- The escape arm `F(f)` and the expression `F(e)` use the existing grammar of patterns (`type_ref "(" pat_args ")"`, `[grammar.pattern]`) and calls.

### Meaning

#### Members

- The members of an error enum are the errors it names, with each error enum among them replaced by its members. The members form a set: order and duplicates have no meaning, except for the order of Ord (below).
- A member that is neither an error nor an error enum is a compile error. An error enum that names itself, directly or through other error enums, is a compile error.
- Two members with the same name (errors of the same name from two modules) are a compile error, because the name of a member identifies it in Show, Encode and Decode.

#### As a set in `fails`

- In a `fails` clause, and wherever an error set is written, the name of an error enum stands for its members (`[error.fails]`). `fails DbFailure | NotFound` is `fails Timeout | Closed | QueryFailed | NotFound`.
- An error enum adds no tag. Escape removes and keeps the tags of its members as it does today.

#### As a type

- An error enum is a type. A value of it is a value of one of its members, and it knows which one.
- `F(e)` makes a value of `F` from `e`, whose type is a member of `F` or an error enum whose members are all members of `F`.
- `fail f` with `f : F` raises the member error that `f` holds. Its E gets every member of `F`, because which member `f` holds is not known statically (`[error.fail]`).
- `match` on a value of `F` takes it apart with the constructors of its members: `f match { Timeout(ms:) -> ..., Closed -> ..., QueryFailed(..) -> ... }`. The arms are checked for exhaustiveness over the members. A constructor pattern destructures the member; binding the member itself as a value of its own type needs a pattern that binds a whole value, which concerns the patterns of every error and is left to a separate proposal. A pattern `G(g)`, where `G` is an error enum whose members are all members of `F`, matches when the member is one of `G`'s and binds it as a value of `G`.
- A type parameter that stands for a single error type (`[error.fail]`) MAY be instantiated with an error enum. In a `fails` clause the parameter then stands for the members, and `fail` of a value of it raises the member the value holds: `Option.or_fail(opt, Failure(e))` has `fails Failure`. This is the reading of an error enum in each place, so no rule changes for generic code: an escape inside it still removes nothing from the parameter, which is opaque.

#### Visibility

- An error enum adds no rule of visibility. A `pub` function MAY already fail with an error that is not `pub`; a `pub` error enum MAY likewise name members that are not `pub`. Outside the module such a member cannot be written in a pattern (E2104), so a `match` there on the error enum needs `_` for it, and an arm `F(f)` still handles it.

#### escape

- An escape arm `F(f)`, where `F` is an error enum, handles every member of `F` that reaches it and binds the error as a value of `F` (`[error.escape]`). Because the value has one type, this does not need a type for "one of several errors".
- `F(_)` handles the same errors without binding them.
- The arm removes from E the members of `F`, exactly as arms for each member would: a member in E is removed when the arms without guards handle all its values, and nothing is removed from an opaque set variable. An arm `F(f)` with a guard removes nothing.
- An arm `F(f)` handles at run time any member error that reaches it, including one inside an opaque set variable. This is sound because a member error has one type, and the value is a value of `F` whichever member it is.
- W3201: an arm `F(..)` when the original expression can raise no member of `F`. W3101: an arm `F(..)` all of whose members are handled by the arms above it, and an arm for a member below an arm `F(f)` without a guard.

#### derive

- An error enum MAY derive Eq, Ord, Show, Encode, Decode and Shaped (`[trait.derive]`). Deriving a trait requires it of every member, as deriving for an enum requires it of every field.
  - Eq: the same member and equal values of it.
  - Ord: members in the order they are written, with error enums among them replaced by their members in place; then the values of the same member.
  - Show: the Show of the member value (`Timeout(ms: 1)`). The name of the error enum is not written, as the Show of an enum does not write the enum's name.
  - Encode: `Std.Dynamic.variant(name, contents)`, where `name` is the name of the member and `contents` is the encoded member value. Decode reads the member named by the tag.
  - Shaped: Variants, one for each member, named by the member.

#### Display of an error that reaches main or a test

- Unchanged. An error enum adds no tag, so what reaches main is a member error and is shown as it is today (`[dyn.error]`).

### Typing rules

Let `members(F)` be the members of the error enum `F`.

1. In an error set, `F` is `members(F)`.
2. `F(e)` has type `F` when `e : T` and `T ∈ members(F)`, or `T` is an error enum with `members(T) ⊆ members(F)`.
3. `fail f` with `f : F` has type `Never`, and adds `members(F)` to E.
4. A type parameter `T` for a single error type MAY be instantiated with `F`; `fails T` then becomes `fails members(F)`.
5. In `expr escape { arms }` with `expr : A fails E`, an arm `F(p)` without a guard removes `members(F) ∩ E` from the concrete tags of E, and binds `p` against the value at type `F`.
6. In `f match { arms }` with `f : F`, an arm whose pattern is a constructor of `T ∈ members(F)` matches the values of `T`, and an arm `G(p)` with `members(G) ⊆ members(F)` matches the values of `members(G)` at type `G`. The arms are exhaustive when they cover every member.

## Diagnostics

- [ ] `E3xxx`: a member of an error enum is not an error or an error enum
- [ ] `E3xxx`: an error enum that names itself, directly or through other error enums
- [ ] `E3xxx`: two members of an error enum with the same name
- [ ] `E3xxx`: `F(e)` where the type of `e` is not a member of `F` or an error enum within `F`
- [ ] `E2106` (existing): the text "a constructor that is not an error" accepts an error enum in an escape arm
- [ ] `W3201`, `W3101` (existing): arms `F(..)`

## Compatibility

- `error enum` does not parse today, so no existing program changes meaning.
- `[error.decl]` states that a type for a value of "either NotFound or DbError" cannot be made, and `[error.escape]` gives that as the reason an arm cannot bind a variable. Both are revised: such a type can be made by naming the set with an error enum, and an arm `F(f)` binds a value of it. An arm that is a bare variable stays a compile error (E3203).
- The error set stays the only place where a union appears (`[data.enum]`): an error enum is a name for an error set.
- No standard library error changes in this proposal.

## Implementation

- Syntax: parse `error enum F = A | B` and the members.
- Resolution: resolve members; `F` is a type, a name of an error set, a pattern head in escape and match, and a function from a member to `F`.
- Type checking: expand `F` in error sets; check members (cycles, names); `F(e)`; `fail f`; escape arms `F(p)` remove `members(F) ∩ E`; `match` on `F` by member constructors, with exhaustiveness over members.
- Run time: a value of `F` is the member error value itself. Every target already gives an error value a descriptor that says which error it is (JS: `$tag` holds the descriptor, `emela-codegen-js/src/emit/errors.rs`; native: the descriptor holds the error's enum id, `emela-codegen-c/src/emit/value.rs`), which is what `fail err` of a type parameter relies on. So `F(e)` is the identity, `fail f` raises `f` as it is, an arm `F(f)` tests the descriptor against the members of `F`, and `match` on `F` tests the descriptor as an escape arm does.

## Alternatives

1. **A local enum that wraps each error** (Motivation 1): works today, with an arm per error to wrap and a `match` to unwrap.
2. **A list of `Cause` values** (Motivation 1): works today, but a `Cause` cannot be matched, compared, encoded or decoded, and it also holds defects.
3. **An error enum with variants of its own, which is one new tag** (`error enum DbFailure { Timeout(ms: Int), Closed }`): handling one variant would not remove anything from E until every variant is handled, raising a value would not give back the original errors, and a variant that wraps an error needs a name of its own. Naming existing errors keeps every error a tag and makes the wrapping implicit.
4. **Every error as a member of one open `Error` type**, with `e -> ...` binding a value of it in escape: taking a value of it apart needs `match` with `_`, which is never exhaustive, Decode cannot be given to an open type, and raising it would make E "any error". Rejected.
5. **A built-in generic `Aggregate[E]` in the standard library**, an error holding `List[E]` for an error or error enum `E`: errors are identified by their tag names (`[error.decl]`), so an escape arm for `Aggregate[A]` could catch an `Aggregate[B]` hidden in an opaque set variable and bind its list at the wrong type. Making it sound needs a rule for generic errors in general, such as allowing at most one instantiation of a generic error in one error set. A program writes its own `error Aggregate(errors: List[Failure])` in one line instead (Motivation 1).
6. **Built-in generic errors `Failed[F]` and `Aggregate[F]` that wrap an ordinary enum**: errors are identified by their tag names (`[error.decl]`), so `Failed[A]` and `Failed[B]` could not be told apart by an escape arm when one is hidden in an opaque set variable. Rejected.

## Prior art

- **Sum types of error cases** (Rust enums with a conversion for each wrapped error, Swift typed throws with an enum): a failure of several kinds is a value of one closed type. Here the closed type is a name for a set of existing errors, and its cases are those errors rather than new constructors.
- **Polymorphic variants and open unions of exceptions** (OCaml polymorphic variants, effect rows of errors): unions of tags that need no declaration. An error enum is declared, and only declared unions are types.

## Open questions

- **Formatting**: the `|` list of an error enum is not broken, as the `|` list of `fails` is not (`[fmt.signature]`), and `derive` moves to the next line when it does not fit (`[fmt.decl]`). Whether a long list needs a broken form.
- **Converting with `?`** (after `option-error-operators`, #1034): with this proposal, `Result[A, F]` and `r!` already work there, because the second type parameter of `Result` stands for a single error type, which `F` MAY instantiate (typing rule 4), and `r!` raises the member as it is. #1034 states that requirement of `Result` with E3202, which would then accept an error enum. Only `expr?` has no rule for several tags (E3206), and `Ok(expr) escape { F(f) -> Err(f) }` is one line. Three choices:
  - Leave it to escape.
  - Choose `Result[A, F]` when the convertible tags are all members of one error enum in scope. This needs a lookup of the error enums visible where `?` is written, and every member would need to be convertible.
  - Name the target at the use site in #1034 instead of the marker trait `EscapeToResult`: a bare `?` converts only `AbsentError` (to `Option`) and `AssertionError` (to `Bool`), and `expr?T`, where `T` is an error or an error enum, catches `T` or its members as `Result[A, T]` and lets every other error propagate (`step(i)?Failure`, `Int.parse(s)?ParseError`). Errors that were not named are not caught, which is what the marker was for, so the marker, its diagnostics (E3312, E3313, E3314) and the count of convertible tags (E3206) are no longer needed, and `Json.decode(text)?JsonFailure` becomes possible. The cost is a longer form for the common case of one error, and a new form `?T` (a type right after a postfix `?`) that has to be told apart from what follows it (`x?ParseError.ok()`). This is a change to #1034, not to this proposal.
- **Standard library errors**: whether the standard library names its sets of errors with error enums (`Std.Json.decode` raises `SyntaxError | DecodeError`). Naming a set changes no signature's meaning, because `fails F` is the members of `F`, so it can be added without breaking programs. Left to a separate proposal.

## Decision
