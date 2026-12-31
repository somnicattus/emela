//! The built-in handler `State` (`[effect.state]`).
//!
//! An item of a with that names it makes a cell with the initial value, and binds a handler value
//! whose operations read and write the cell:
//!
//! ```text
//! with st = State(0) { … }
//! ⇒ let cell = $cellNew(0)
//!   let st = State {
//!     get: fn() { $cellGet(cell) },
//!     set: fn(value) { $cellSet(cell, value) },
//!     update: fn(f) { $cellSet(cell, f($cellGet(cell))) },
//!   }
//! ```
//!
//! Unlike those in `lower/builtin_handler.rs`, it implements an ordinary effect, which handlers
//! written in Emela may implement too. Its effect therefore gets no operation that returns the
//! cell, and every operation is called through the handler value. No task waits for a state, so
//! the scheduler does not know it: the with of a State needs no `Scheduler.with_begin`.
//!
//! The state stays in the cell while the body is suspended, so it carries over when the body
//! resumes. The release does nothing.

use emela_resolve::hir::{DefId, DefModule};

use super::Lowerer;
use crate::intrinsics::Builtin;
use crate::ir::{Callee, EffectId, Expr, Lit, Local, TypeId};

impl Lowerer<'_> {
    /// Whether `def` is the effect or the built-in handler `State` of the bundled std: the two
    /// have the same name (`[module.resolution]`).
    pub(super) fn is_state(&self, def: DefId) -> bool {
        let data = &self.hir.defs[def];
        data.name == "State"
            && matches!(data.module, DefModule::Source(m)
                if self.module_names[m] == "Std.State")
    }

    /// TRIAL: whether `def` is the effect or the built-in handler `Stateful`.
    pub(super) fn is_stateful(&self, def: DefId) -> bool {
        let data = &self.hir.defs[def];
        data.name == "Stateful"
            && matches!(data.module, DefModule::Source(m)
                if self.module_names[m] == "Std.State")
    }

    /// TRIAL: `stateful.State(x)`.
    pub(super) fn new_state(
        &mut self,
        region: Expr,
        content: &emela_types::Ty,
    ) -> Option<super::Target> {
        let kind = emela_resolve::hir::DefKind::Effect;
        let state = self.bundled_def("Std.State", "State", kind)?;
        let tag = emela_types::Tag::with_args(state, vec![content.clone()]);
        let effect = self.effect_id(&self.key_here(&tag));
        let ty = self.ty(content);
        let x = self.module.local("x", ty);
        let value = self.state_handler_in(effect, vec![Expr::Var(x)], Some(region))?;
        Some(super::Target::NewState(Box::new((x, value))))
    }

    /// The handler value of a new state for an item that provides `effect` (`State[S]` or a label
    /// of it), whose initial value is the argument in `args`.
    pub(super) fn state_handler(&mut self, effect: EffectId, args: Vec<Expr>) -> Option<Expr> {
        self.state_handler_in(effect, args, None)
    }

    /// TRIAL: [`Self::state_handler`] whose cell is in the list of `region`.
    fn state_handler_in(
        &mut self,
        effect: EffectId,
        args: Vec<Expr>,
        region: Option<Expr>,
    ) -> Option<Expr> {
        let [initial]: [Expr; 1] = args.try_into().ok()?;
        // On the right of `by`, `effect` is the label (`Hits by State(0)`, `[effect.label]`).
        let effect = self.module.handler_effect(effect);
        let ops = self.module.effects[effect].ops.clone();
        let state = ops.iter().find(|o| o.name == "get")?.ret;
        let cell_ty = self.module.cell(state);
        let cell = self.module.local("cell", cell_ty);
        let mut lambdas = Vec::with_capacity(ops.len());
        for op in &ops {
            let params: Vec<Local> = op
                .params
                .iter()
                .map(|&t| self.module.local("x", t))
                .collect();
            let value = match (op.name.as_str(), params.as_slice()) {
                ("get", []) => cell_get(state, cell),
                ("set", &[value]) => cell_set(state, cell, Expr::Var(value)),
                // The function is pure (`[effect.state]`), so read, call and write happen in one
                // step. Being a function value it takes the evidence table, which is empty for it.
                ("update", &[f]) => {
                    let updated = Expr::Call {
                        callee: Callee::Indirect(Box::new(Expr::Var(f))),
                        args: vec![cell_get(state, cell), Expr::Lit(Lit::Unit)],
                        fails: false,
                        suspends: false,
                    };
                    cell_set(state, cell, updated)
                }
                _ => return None,
            };
            lambdas.push(self.op_lambda(op.fails, params, op.ret, value));
        }
        Some(Expr::Let {
            var: cell,
            value: Box::new(Expr::Builtin {
                op: if region.is_some() {
                    Builtin::RegionCell
                } else {
                    Builtin::CellNew
                },
                ty_args: vec![state],
                args: region.into_iter().chain([initial]).collect(),
            }),
            body: Box::new(Expr::Handler {
                name: "State".to_owned(),
                effect,
                ops: lambdas,
            }),
        })
    }
}

fn cell_get(state: TypeId, cell: Local) -> Expr {
    Expr::Builtin {
        op: Builtin::CellGet,
        ty_args: vec![state],
        args: vec![Expr::Var(cell)],
    }
}

fn cell_set(state: TypeId, cell: Local, value: Expr) -> Expr {
    Expr::Builtin {
        op: Builtin::CellSet,
        ty_args: vec![state],
        args: vec![Expr::Var(cell), value],
    }
}
