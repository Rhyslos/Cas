//! `self`: the module whose code is running (decision 171). Where it can be used, its type,
//! and `destroy self;`, which ends the code it's written in.

use super::modules::lower_first;
use super::Checker;
use crate::ast::{Block, Expr, ExprKind, Statement, Type};
use crate::mistake::Pos;

impl Checker<'_> {
    /// `self` written as a value: the module whose code is being checked, or a mistake where
    /// there's no module of its own (outside a module, or in a static method or field).
    pub(super) fn self_word(&mut self, pos: Pos) -> (Type, bool) {
        let Some(module) = self.module.clone() else {
            self.mistakes.add(
                pos,
                "`self` only means something inside a module's own code (its methods, `init`, \
                 `update`, `enter` and `exit`), where it's the module whose code is running. \
                 Out here, use a variable that holds the module you mean, like `goblin.hp` \
                 rather than `self.hp`.",
            );
            return (Type::Unknown, true);
        };
        if let Some((method, what)) = self.in_static.clone() {
            let lower = lower_first(&module);
            let message = if method {
                format!(
                    "`{what}` is static: it belongs to {module}, not to one {lower}, so it has no \
                     `self`. Give it {} to work on: `static method {what}({module} {lower})`, \
                     then use `{lower}`.",
                    crate::ast::a(&module).replace('`', "")
                )
            } else {
                format!(
                    "`{what}` is static: one value shared by every {lower}, so its starting \
                     value can't use `self`, which is one {lower}. Start it with a value of its \
                     own, or with another static one."
                )
            };
            self.mistakes.add(pos, message);
            return (Type::Unknown, true);
        }
        // After `is self like Wizard? then`, it counts as a Wizard in that block.
        if let Some((_, ty)) = self.narrowed.iter().rev().find(|(n, _)| n == SELF) {
            return (ty.clone(), false);
        }
        (Type::Module(module.as_str().into()), false)
    }

    /// A hint on the first statement after `destroy self;` in a block: it never runs.
    pub(super) fn after_destroy_self(&mut self, block: &Block) {
        let statements = &block.statements;
        let Some(at) = statements.iter().position(destroys_self) else {
            return;
        };
        let Some(next) = statements.get(at + 1) else {
            return;
        };
        let line = statements[at].pos().line;
        self.mistakes.hint(
            next.pos(),
            format!(
                "This line never runs: `destroy self;` above it (line {line}) ends this code. \
                 Move it above `destroy self;`, or take it out."
            ),
        );
    }
}

/// The name `self` is narrowed under, in the lists of variables that count as another module
/// for now: never a variable's name, since `self` is one of Cas's words.
pub(super) const SELF: &str = "self";

/// The name a question's value is narrowed under: a variable's, or `self`.
pub(super) fn narrowed_name(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Name(name) => Some(name),
        ExprKind::SelfWord => Some(SELF),
        _ => None,
    }
}

/// Whether a statement is `destroy self;`, which ends the code it's in.
pub(crate) fn destroys_self(s: &Statement) -> bool {
    matches!(
        s,
        Statement::Destroy {
            value: Expr {
                kind: ExprKind::SelfWord,
                ..
            },
            ..
        }
    )
}
