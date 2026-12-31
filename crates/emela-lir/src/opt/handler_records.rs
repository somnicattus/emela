//! Handler records: a handler holds what its operations capture, and is itself their environment.
//!
//! [`Value::Handler`] holds one closure record per operation, and each closure record holds the
//! captures of its operation: a handler with three operations that capture one cell is four
//! objects. This pass turns each of them into a [`Value::HandlerRecord`]
//! `{operations of the handler, captures…}`, one object: the captures of all the operations, each
//! variable once, and one constant table of functions. Calling an operation passes the handler as
//! the environment, so [`Value::EnvGet`] of an operation reads the handler.
//!
//! - **Preconditions**: `m` is at [`Stage::ClosuresConverted`], after the other passes of
//!   [`run_mid`](super::run_mid), which look for closure records.
//! - **Postconditions**: no [`Value::Handler`] is left, so a backend calls every operation the same
//!   way.
//! - **Preserves**: evaluation order, effects, failure edges, and when a capture is released (with
//!   the handler, as before: the handler held the closure records).
//! - **An operation that is not a closure record made for this handler alone** (its record is used
//!   elsewhere, or comes from a parameter or a join) is captured as a value, and a function that
//!   calls it is the operation.

use emela_core::{Type, TypeId};
use rustc_hash::FxHashMap;

use crate::heap::compact;
use crate::ir::{
    Callee, FnId, Function, Module, OnFail, Operand, Seq, Stage, Stmt, StmtId, Term, Value,
    VarData, VarId,
};
use crate::repr::{Repr, repr_of};

/// Whether the trial uses handler records: `EMELA_TRIAL_HANDLER=closures` keeps the closures.
pub fn enabled() -> bool {
    std::env::var("EMELA_TRIAL_HANDLER").as_deref() != Ok("closures")
}

/// Whether every operation is called through [`caller`], to test it:
/// `EMELA_TRIAL_HANDLER=callers`.
fn only_callers() -> bool {
    std::env::var("EMELA_TRIAL_HANDLER").as_deref() == Ok("callers")
}

/// Replaces every [`Value::Handler`] of the module.
pub fn run(m: &mut Module) {
    assert_eq!(m.stage, Stage::ClosuresConverted);
    let named = times_named(m);
    let ids: Vec<FnId> = m.functions.iter().map(|(id, _)| id).collect();
    for id in ids {
        function(m, id, &named);
    }
}

/// How many times the module names each function, as a value or in a direct call.
fn times_named(m: &Module) -> FxHashMap<FnId, usize> {
    let mut named = FxHashMap::default();
    for (_, f) in m.functions.iter() {
        for (_, stmt) in f.stmts.iter() {
            if let Stmt::Let {
                value:
                    Value::MakeClosure { function: g, .. }
                    | Value::FnRef(g)
                    | Value::Call {
                        callee: Callee::Direct(g),
                        ..
                    },
                ..
            } = stmt
            {
                *named.entry(*g).or_default() += 1;
            }
        }
    }
    named
}

fn function(m: &mut Module, id: FnId, named: &FxHashMap<FnId, usize>) {
    let f = &m.functions[id];
    let handlers: Vec<StmtId> = f
        .stmts
        .iter()
        .filter(|(_, s)| {
            matches!(
                s,
                Stmt::Let {
                    value: Value::Handler { .. },
                    ..
                }
            )
        })
        .map(|(s, _)| s)
        .collect();
    if handlers.is_empty() {
        return;
    }
    let mut records: FxHashMap<VarId, StmtId> = FxHashMap::default();
    for (s, stmt) in f.stmts.iter() {
        if let Stmt::Let {
            dst: Some(d),
            value: Value::MakeClosure { .. },
            ..
        } = stmt
        {
            records.insert(*d, s);
        }
    }
    let uses = uses(f);
    let only_callers = only_callers();
    let mut removed: Vec<StmtId> = Vec::new();
    for h in handlers {
        let Stmt::Let {
            value: Value::Handler { name, effect, ops },
            ..
        } = &m.functions[id].stmts[h]
        else {
            unreachable!("a handler is a let of one");
        };
        let (name, effect, ops) = (name.clone(), *effect, ops.clone());
        let mut captures: Vec<VarId> = Vec::new();
        let mut functions: Vec<FnId> = Vec::new();
        // The functions that read the handler, with the place of each of their captures in it.
        let mut readers: Vec<(FnId, Vec<usize>)> = Vec::new();
        let mut place = |v: VarId| {
            captures.iter().position(|&c| c == v).unwrap_or_else(|| {
                captures.push(v);
                captures.len() - 1
            })
        };
        for op in ops {
            let own = uses.get(&op).copied().unwrap_or(0) == 1;
            let record = records.get(&op).filter(|_| !only_callers).and_then(|&s| {
                match &m.functions[id].stmts[s] {
                    Stmt::Let {
                        value:
                            Value::MakeClosure {
                                function: g,
                                captures: c,
                            },
                        ..
                    } if c.is_empty() || (own && named.get(g) == Some(&1)) => {
                        Some((s, *g, c.clone()))
                    }
                    _ => None,
                }
            });
            if let Some((s, g, c)) = record {
                if own {
                    removed.push(s);
                }
                if !c.is_empty() {
                    readers.push((g, c.into_iter().map(&mut place).collect()));
                }
                functions.push(g);
            } else {
                let ty = m.functions[id].vars[op].ty;
                let g = caller(m, ty, &format!("{name}$op{}", functions.len()));
                let g = m.functions.alloc(g);
                readers.push((g, vec![place(op)]));
                functions.push(g);
            }
        }
        let env: Vec<TypeId> = captures
            .iter()
            .map(|&v| m.functions[id].vars[v].ty)
            .collect();
        for (g, places) in readers {
            let g = &mut m.functions[g];
            g.env = Some(env.clone());
            for (_, stmt) in g.stmts.iter_mut() {
                if let Stmt::Let {
                    value: Value::EnvGet { index, .. },
                    ..
                } = stmt
                {
                    *index = places[*index];
                }
            }
        }
        if let Stmt::Let { value, .. } = &mut m.functions[id].stmts[h] {
            *value = Value::HandlerRecord {
                name,
                effect,
                functions,
                captures,
            };
        }
    }
    let f = &mut m.functions[id];
    for (_, seq) in f.seqs.iter_mut() {
        seq.stmts.retain(|s| !removed.contains(s));
    }
    *f = compact(f);
}

/// How many times the function uses each variable.
fn uses(f: &Function) -> FxHashMap<VarId, usize> {
    let mut uses: FxHashMap<VarId, usize> = FxHashMap::default();
    let mut one = |v: VarId| *uses.entry(v).or_default() += 1;
    let operand = |o: &Operand, one: &mut dyn FnMut(VarId)| {
        if let Operand::Var(v) = o {
            one(*v);
        }
    };
    for (_, stmt) in f.stmts.iter() {
        match stmt {
            Stmt::Let { value, .. } => value.for_each_var(&mut one),
            Stmt::If { cond, .. } => operand(cond, &mut one),
            Stmt::Switch { on, .. } => match on {
                crate::ir::SwitchOn::Tag(v) | crate::ir::SwitchOn::Lit(v) => one(*v),
            },
            Stmt::Loop { inits, .. } => inits.iter().for_each(|o| operand(o, &mut one)),
            Stmt::Dup(v) | Stmt::Drop(v) => one(*v),
            Stmt::Block { .. } | Stmt::Protect { .. } => {}
        }
    }
    for (_, seq) in f.seqs.iter() {
        match &seq.term {
            Term::Yield(Some(o)) | Term::Return(Some(o)) | Term::Fail(o) | Term::Defect(o, _) => {
                operand(o, &mut one);
            }
            Term::Break { value: Some(o), .. } => operand(o, &mut one),
            Term::Recur(args) => args.iter().for_each(|o| operand(o, &mut one)),
            Term::Yield(None)
            | Term::Return(None)
            | Term::Break { value: None, .. }
            | Term::Unwind
            | Term::Unreachable => {}
        }
    }
    uses
}

/// `name(env, params)`, calling the function value that is the only capture, of type `ty`.
fn caller(m: &Module, ty: TypeId, base: &str) -> Function {
    let Type::Fn(ft) = m.core.ty(ty).clone() else {
        unreachable!("an operation of a handler has a function type");
    };
    let taken = |n: &str| m.functions.iter().any(|(_, f)| f.name == n);
    let name = (0..)
        .map(|i| format!("{base}${i}"))
        .find(|n| !taken(n))
        .expect("a free name");
    let mut f = Function::new(&name);
    f.ret = ft.ret;
    f.fails = ft.fails;
    f.suspends = ft.suspends;
    f.env = Some(vec![ty]);
    let var = |f: &mut Function, hint: &str, ty: TypeId| {
        let repr = repr_of(&m.core, ty);
        (repr != Repr::Void).then(|| {
            f.vars.alloc(VarData {
                hint: hint.into(),
                repr,
                ty,
            })
        })
    };
    let env = var(&mut f, "env", ty).expect("a function value has a representation");
    let op = var(&mut f, "op", ty).expect("a function value has a representation");
    f.params.push(env);
    let mut args = Vec::new();
    let evidence = ft.ev.then_some(TypeId::EVIDENCE);
    for &p in ft.params.iter().chain(&evidence) {
        if let Some(v) = var(&mut f, "x", p) {
            f.params.push(v);
            args.push(Operand::Var(v));
        }
    }
    let r = var(&mut f, "r", ft.ret);
    let read = f.stmts.alloc(Stmt::Let {
        dst: Some(op),
        value: Value::EnvGet { env, index: 0 },
        on_defect: None,
        on_suspend: None,
    });
    let call = f.stmts.alloc(Stmt::Let {
        dst: r,
        value: Value::Call {
            callee: Callee::Indirect(op),
            args,
            suspends: ft.suspends,
            on_fail: ft.fails.then_some(OnFail::Propagate),
        },
        on_defect: None,
        on_suspend: None,
    });
    let term = if m.core.ty(ft.ret) == &Type::Never {
        Term::Unreachable
    } else {
        Term::Return(r.map(Operand::Var))
    };
    f.body = Some(f.seqs.alloc(Seq {
        stmts: vec![read, call],
        term,
    }));
    f
}
