//! `stateTime` and `stateOrigin`: every module with a state of its own has them, kept by Cas
//! as its state changes (how long it has been in its option, and the option it was in before),
//! read like any field and never set. Here are the mistakes for them.

use super::Checker;
use crate::mistake::Pos;

/// Whether `name` is one of the fields Cas keeps for a module's state.
pub(super) fn is_kept(name: &str) -> bool {
    name == "stateTime" || name == "stateOrigin"
}

/// What a kept field is, in words, for mistakes.
fn what_it_is(name: &str, module: &str) -> String {
    if name == "stateTime" {
        format!(
            "how many seconds `{module}` has been in its state's option, counted as the frames go \
             and started again at 0 when its state changes"
        )
    } else {
        format!("the option `{module}` was in before its current one")
    }
}

impl Checker<'_> {
    /// The mistake for a module's own field or method called `stateTime` or `stateOrigin`.
    pub(super) fn kept_taken(&mut self, name: &str, pos: Pos, module: &str, what: &str) {
        let lower = module[..1].to_lowercase() + &module[1..];
        let other = if name == "stateTime" {
            "Time"
        } else {
            "Before"
        };
        self.mistakes.add(
            pos,
            format!(
                "Cas keeps `{name}` for every module with a state of its own, so {what} can't \
                 be called that in any module, and a state can always be added later. Give it \
                 another name, like `{lower}{other}`."
            ),
        );
    }

    /// The mistake for giving `stateTime` or `stateOrigin` a value (`s` as written).
    pub(super) fn kept_set(&self, s: &str, name: &str, module: &str) -> String {
        let field = if name == "stateTime" {
            "float waited: 0;".to_string()
        } else {
            let state = self
                .field_of(module, "state")
                .map(|f| f.ty.word())
                .unwrap_or_else(|| "Mood".to_string());
            format!("{state} remembered: nothing;")
        };
        format!(
            "`{s}` is kept by Cas: {}. It can't be given a value. To keep a value of your own, \
             give `{module}` a field: `{field}`.",
            what_it_is(name, module)
        )
    }

    /// The mistake for `stateTime` or `stateOrigin` on a module without a state of its own.
    pub(super) fn kept_without_state(&self, name: &str, module: &str) -> String {
        let example = self
            .states
            .keys()
            .min()
            .map_or("DoorState.Locked".to_string(), |s| self.first_option(s));
        format!(
            "`{module}` has no state of its own, so it has no `{name}`. To give it a state, \
             write the option it starts in straight in the module: `state: {example};`."
        )
    }

    /// The mistake for `stateTime` or `stateOrigin` on its own, outside any module.
    pub(super) fn kept_outside_module(&self, name: &str) -> String {
        match &self.module {
            Some(module) => self.kept_without_state(name, module),
            None => format!(
                "`{name}` on its own means a module's own, inside its code: \
                 `update {{ print({name}); }}`. From outside, write the module first: \
                 `goblin.{name}`."
            ),
        }
    }
}
