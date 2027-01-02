//! Trial of emela-lang/spec#202: the sets in the type of a local fn, and of an anonymous function
//! bound to a variable, are decided at each use, as those of a top-level fn are. Its value types
//! stay monomorphic (`[fn.block]`).
//!
//! The declaration opens a scope of its own ([`crate::scopes`]). The set variables made in it, and
//! not moved out of it by a type fixed outside, are its own. A reference gets the type with a copy
//! of each of its own set variables, and before the sets are solved, the inclusion constraints on
//! those variables are copied with them. A constraint between an own variable and one from outside
//! (`kept.set([t])`) is copied with the outside variable as it is, so what the function keeps
//! still goes into the one set outside.
//!
//! Once everything is checked, each variable also gets the solutions of its copies: the types
//! recorded for the body are those that one set for all uses gives.
//!
//! What the trial does not do:
//!
//! - Core and lowering give such a function one calling convention for failing. When one use fails
//!   and another does not, the compiler panics: for js and wasm with a bound anonymous function, for
//!   wasm with a local fn. Native was not tried.
//! - The sets in a value type that is undetermined at the declaration (`f = |c| c`) are decided
//!   together with that type, once for all uses.
//! - A local fn that calls itself has one set inside its own body.
//! - The constraints are copied before they are solved, so a chain of functions that each use the
//!   previous one twice takes time exponential in its length.
//! - A function that uses an effect with a type parameter by name can be rejected with E4301 where
//!   one shared set is accepted.
//! - The joined R of a body can name the same effect twice.

use emela_resolve::hir::{ExprId, LocalId};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{BodyInfer, InstanceSet, RowDiff, SetObligation};
use crate::infer::Subset;
use crate::scopes::ScopeId;
use crate::ty::{Row, RowElem, RowVar, Ty};

/// One reference to a local fn or a bound anonymous function.
struct SetUse {
    /// The scope of the declaration.
    decl: ScopeId,
    /// The scope of the reference.
    at: ScopeId,
    /// Its own set variables in its type, and their copies.
    copies: FxHashMap<RowVar, RowVar>,
}

#[derive(Default)]
pub(super) struct PerUse {
    /// The scopes of the declarations whose bodies are inferred. A reference inside the body has
    /// the type being inferred.
    decls: FxHashMap<LocalId, ScopeId>,
    /// The same by the anonymous function or the body of the local fn, for computing R.
    by_body: FxHashMap<ExprId, ScopeId>,
    uses: Vec<SetUse>,
    /// Each copied variable and its copy, in the order they were made.
    copied: Vec<(RowVar, RowVar)>,
}

/// Something that the solving of the sets reads.
enum Item {
    Subset(Subset),
    Diff(RowDiff),
    Instance(InstanceSet),
    Immediate(SetObligation),
    Pure(SetObligation),
}

impl BodyInfer<'_> {
    /// Opens the scope of a declaration whose function is `body`. Ends with
    /// [`Self::exit_declaration`].
    pub(super) fn enter_declaration(&mut self, body: ExprId) -> ScopeId {
        let scope = self.ctx.enter_new_scope();
        self.per_use.by_body.insert(body, scope);
        scope
    }

    pub(super) fn exit_declaration(&mut self, local: LocalId, scope: ScopeId) {
        self.ctx.exit_scope();
        self.per_use.decls.insert(local, scope);
    }

    /// Enters the scope of the declaration of `body` again, while R is computed. Returns whether
    /// there is one to leave.
    pub(super) fn reenter_declaration(&mut self, body: ExprId) -> bool {
        let scope = self.per_use.by_body.get(&body).copied();
        if let Some(scope) = scope {
            self.ctx.reenter_scope(scope);
        }
        scope.is_some()
    }

    /// The type of a reference to `local`, whose type is `ty`.
    pub(super) fn type_at_use(&mut self, local: LocalId, ty: Ty) -> Ty {
        let Some(&decl) = self.per_use.decls.get(&local) else {
            return ty;
        };
        let at = self.ctx.current_scope();
        // What a local fn captures is computed once its body is inferred, and it captures its own
        // name when it calls itself.
        if self.ctx.is_inside(at, decl) {
            return ty;
        }
        let ty = self.ctx.resolve(&ty);
        let mut copies = FxHashMap::default();
        let ty = map_ty(&ty, &mut |v| {
            if !self.ctx.made_in(v, decl) {
                return v;
            }
            *copies
                .entry(v)
                .or_insert_with(|| self.ctx.copy_row_var(v, None))
        });
        if !copies.is_empty() {
            self.per_use.uses.push(SetUse { decl, at, copies });
        }
        ty
    }

    /// Copies what constrains the own set variables of each declaration, once for each use. Call
    /// when all constraints are collected, before they are solved.
    pub(super) fn copy_constraints(&mut self) {
        if self.per_use.uses.is_empty() {
            return;
        }
        let mut items: Vec<(Item, Vec<RowVar>)> = Vec::new();
        for c in self.ctx.start_round() {
            self.keep_item(&mut items, Item::Subset(c));
        }
        for d in self.row_diffs.clone() {
            self.keep_item(&mut items, Item::Diff(d));
        }
        for i in self.instance_sets.clone() {
            self.keep_item(&mut items, Item::Instance(i));
        }
        for o in self.immediates.clone() {
            self.keep_item(&mut items, Item::Immediate(o));
        }
        for o in self.pures.clone() {
            self.keep_item(&mut items, Item::Pure(o));
        }
        let mut by_var: FxHashMap<RowVar, Vec<usize>> = FxHashMap::default();
        for (i, (_, vars)) in items.iter().enumerate() {
            for &v in vars {
                by_var.entry(v).or_default().push(i);
            }
        }

        for SetUse {
            decl,
            at,
            mut copies,
        } in self.uses_inside_out()
        {
            let mut queue: Vec<RowVar> = copies.keys().copied().collect();
            queue.sort();
            let mut found = FxHashSet::default();
            let mut order = Vec::new();
            while let Some(v) = queue.pop() {
                for &i in by_var.get(&v).into_iter().flatten() {
                    if !found.insert(i) {
                        continue;
                    }
                    order.push(i);
                    for &w in &items[i].1 {
                        if !copies.contains_key(&w) && self.ctx.made_in(w, decl) {
                            copies.insert(w, self.ctx.copy_row_var(w, Some(at)));
                            queue.push(w);
                        }
                    }
                }
            }
            order.sort_unstable();
            for i in order {
                let item = copy_item(&items[i].0, &mut |v| copies.get(&v).copied().unwrap_or(v));
                match &item {
                    Item::Subset(c) => {
                        (self.ctx).add_subset_of(
                            c.kind,
                            c.sub.clone(),
                            c.sup.clone(),
                            c.origin.clone(),
                        );
                    }
                    Item::Diff(d) => self.row_diffs.push(d.clone()),
                    Item::Instance(i) => self.instance_sets.push(i.clone()),
                    Item::Immediate(o) => self.immediates.push(o.clone()),
                    Item::Pure(o) => self.pures.push(o.clone()),
                }
                let at = items.len();
                self.keep_item(&mut items, item);
                for &v in &items[at].1 {
                    by_var.entry(v).or_default().push(at);
                }
            }
            let mut copies: Vec<_> = copies.into_iter().collect();
            copies.sort();
            for &(v, copy) in &copies {
                if let Some(&item) = self.item_set_vars.get(&v) {
                    self.item_set_vars.insert(copy, item);
                }
            }
            self.per_use.copied.extend(copies);
        }
    }

    /// The references, those inside the body of a declaration before those to that declaration, so
    /// that what the former copy is there to be copied. There is such an order, since a reference to
    /// a function inside its own body is not one of them.
    fn uses_inside_out(&mut self) -> Vec<SetUse> {
        let mut left = std::mem::take(&mut self.per_use.uses);
        let mut out = Vec::new();
        while !left.is_empty() {
            let waiting: FxHashSet<ScopeId> = left
                .iter()
                .map(|u| u.decl)
                .filter(|&decl| left.iter().any(|u| self.ctx.is_inside(u.at, decl)))
                .collect();
            let (later, now): (Vec<_>, Vec<_>) =
                left.into_iter().partition(|u| waiting.contains(&u.decl));
            assert!(
                !now.is_empty(),
                "the references to local functions have an order"
            );
            out.extend(now);
            left = later;
        }
        out
    }

    /// Adds `item` with the types in its sets followed, and the set variables in it.
    fn keep_item(&mut self, items: &mut Vec<(Item, Vec<RowVar>)>, mut item: Item) {
        let mut vars = Vec::new();
        for_each_row(&mut item, &mut |row| {
            *row = self.ctx.resolve_row(row);
            row_vars(row, &mut vars);
        });
        match &item {
            Item::Diff(d) => vars.extend([d.dst, d.src]),
            Item::Instance(i) => vars.push(i.instance),
            _ => {}
        }
        vars.sort();
        vars.dedup();
        items.push((item, vars));
    }

    /// Gives each variable the solutions of its copies too, and drops the diagnostics that copies
    /// repeat. Call after the checks that read the solutions.
    pub(super) fn join_copies(&mut self) {
        let copied = std::mem::take(&mut self.per_use.copied);
        if copied.is_empty() {
            return;
        }
        // A copy of a copy was made after it.
        self.ctx.join_solutions(copied.into_iter().rev());
        let mut kept: Vec<crate::Diagnostic> = Vec::new();
        for d in std::mem::take(&mut self.diags) {
            if !kept.contains(&d) {
                kept.push(d);
            }
        }
        self.diags = kept;
    }
}

fn for_each_row(item: &mut Item, f: &mut dyn FnMut(&mut Row)) {
    match item {
        Item::Subset(c) => {
            f(&mut c.sub);
            f(&mut c.sup);
        }
        Item::Diff(d) => {
            let mut minus = Row::from_elems(std::mem::take(&mut d.minus));
            f(&mut minus);
            d.minus = minus.elems().to_vec();
        }
        Item::Instance(i) => {
            f(&mut i.inferred);
            i.rows.iter_mut().for_each(&mut *f);
            for ty in &mut i.args {
                // As an element, so that the sets inside the type are seen.
                let mut row = Row::from_elems([RowElem::Of(ty.clone())]);
                f(&mut row);
                if let [RowElem::Of(new)] = row.elems() {
                    *ty = new.clone();
                }
            }
        }
        Item::Immediate(o) | Item::Pure(o) => f(&mut o.row),
    }
}

fn copy_item(item: &Item, copy: &mut dyn FnMut(RowVar) -> RowVar) -> Item {
    let mut new = match item {
        Item::Subset(c) => Item::Subset(c.clone()),
        Item::Diff(d) => Item::Diff(RowDiff {
            dst: copy(d.dst),
            src: copy(d.src),
            ..d.clone()
        }),
        Item::Instance(i) => Item::Instance(InstanceSet {
            instance: copy(i.instance),
            ..i.clone()
        }),
        Item::Immediate(o) => Item::Immediate(o.clone()),
        Item::Pure(o) => Item::Pure(o.clone()),
    };
    for_each_row(&mut new, &mut |row| *row = map_row(row, copy));
    new
}

/// The set variables in `row`, those inside the types of its elements included.
fn row_vars(row: &Row, out: &mut Vec<RowVar>) {
    map_row(row, &mut |v| {
        out.push(v);
        v
    });
}

fn map_row(row: &Row, f: &mut dyn FnMut(RowVar) -> RowVar) -> Row {
    map_vars(&row.map_tys(|ty| map_ty(ty, f)), f)
}

fn map_vars(row: &Row, f: &mut dyn FnMut(RowVar) -> RowVar) -> Row {
    Row::from_elems(row.elems().iter().map(|e| match e {
        RowElem::Var(v) => RowElem::Var(f(*v)),
        e => e.clone(),
    }))
}

fn map_ty(ty: &Ty, f: &mut dyn FnMut(RowVar) -> RowVar) -> Ty {
    match ty.map_children(|c| map_ty(c, f)) {
        Ty::Fn(mut t) => {
            t.fails = map_vars(&t.fails, f);
            t.uses = map_vars(&t.uses, f);
            Ty::Fn(t)
        }
        Ty::Set(kind, row) => Ty::Set(kind, map_vars(&row, f)),
        Ty::Cap(tags, row) => Ty::Cap(tags, map_vars(&row, f)),
        ty => ty,
    }
}
