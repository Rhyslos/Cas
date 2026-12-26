//! A program's shape, as the parser builds it and the checker and Luau writer read it.
//!
//! The checker fills in what the parser can't know: each value's type, whether it might be
//! `nothing`, and where each name was made.

use std::rc::Rc;

use crate::mistake::Pos;

pub struct Program {
    pub statements: Vec<Statement>,
    /// The line of the file's `end`.
    pub end_line: usize,
    /// `import Goblin, Mood from "enemies";`, in the order written.
    pub imports: Vec<Import>,
    /// The names written with `export` in front, and where.
    pub exports: Vec<(String, Pos)>,
    /// Where `export all;` is written, if it is.
    pub export_all: Option<Pos>,
    /// For a program joined from several files: the variables each file (by its number)
    /// imports from others. Filled in when the files are joined.
    pub imported_vars: std::collections::HashMap<usize, Vec<String>>,
    /// Whether `strict;` may be written: the program starts from `main.cas`. Set before checking.
    pub strict_allowed: bool,
    /// Whether the first file starts with `strict;`: any problem while running stops the whole
    /// program. Set by the checker.
    pub strict: bool,
    /// The fields a host gives every module it puts on its things (section 18), each with its
    /// type: `entity`, an `Entity` from the host's library. Set before checking.
    pub host_fields: Vec<(String, Type)>,
    /// The number of the host's library's file, when a host gives one: its `lock` fields can
    /// only be read by game code, as the host keeps them. Set before checking.
    pub host_library: Option<usize>,
    /// The numbers of the files that belong to a library in the project's `libraries/` folder
    /// (section 17): their `strict;` has no effect. Set before checking.
    pub library_files: Vec<usize>,
}

/// `import Goblin, Mood from "enemies";` or `import all from "tools/paths";`.
#[derive(Clone)]
pub struct Import {
    pub pos: Pos,
    /// The names brought in, and where each is written; empty for `import all`.
    pub names: Vec<(String, Pos)>,
    pub all: bool,
    /// The file, as written: named from the project folder, without `.cas`.
    pub file: String,
    pub file_pos: Pos,
}

/// Statements between `{` and `}`.
#[derive(Clone)]
pub struct Block {
    pub statements: Vec<Statement>,
    /// Where the `}` is, so the Luau that closes the block goes on its line.
    pub close: Pos,
}

#[derive(Clone)]
pub enum Statement {
    /// `print(…);`: shows its values on one line, split by spaces.
    Print {
        pos: Pos,
        values: Vec<Expr>,
    },
    /// `lock int lives: 3;`
    Declare(Declare),
    /// `lives: 2;`, and `lives +: 1;` or `lives -: 1;`, which the parser writes out in full as
    /// `lives: lives + 1;`.
    Set {
        pos: Pos,
        name: String,
        value: Expr,
        /// `+:` or `-:`, when that's how it was written.
        short: Option<&'static str>,
    },
    /// A method called for what it does: `greet("Ada");`.
    Call(Expr),
    /// `is … ? then { } or is … ? then { } or { }`.
    Question {
        pos: Pos,
        asks: Vec<(Expr, Block)>,
        otherwise: Option<Block>,
    },
    Loop {
        pos: Pos,
        kind: LoopKind,
        body: Block,
    },
    Stop(Pos),
    Skip(Pos),
    Return {
        pos: Pos,
        value: Option<Expr>,
    },
    Method(Method),
    /// `state GameState = [MainMenu, ActiveGame [Exploration, Combat]];`
    State(StateDef),
    /// `check mood { when Calm { … } when Angry { … } }`
    Check {
        pos: Pos,
        subject: Expr,
        whens: Vec<When>,
    },
    /// A `check` on a value (`check lives { when 0 => gameOver(); or => { } }`), or with
    /// questions and no value (`check { when hp <= 0 => die(); or => { } }`): decision 174.
    /// The first `when` that answers yes runs; `or` runs when none does.
    Choose {
        pos: Pos,
        /// The value checked, or `None` for questions.
        subject: Option<Expr>,
        cases: Vec<Case<Block>>,
        /// `or => …`, with where `or` is written.
        or: Option<(Pos, Block)>,
    },
    /// `module Dog { int hp: 10; method … }`, or `assembly House { … }`.
    Module(ModuleDef),
    /// `ability Hittable { method hit(int damage); }`: a list of methods a module promises to
    /// have when it says `can Hittable`.
    Ability(AbilityDef),
    /// `pet.name: "Bo";` or `pet.hp +: 1;`: a module's field given a value. The checker also
    /// makes a [`Statement::Set`] of a field inside a module's own method into one of these.
    SetField {
        pos: Pos,
        /// An [`ExprKind::Field`] as the parser reads it, which the checker makes an
        /// [`ExprKind::FieldOf`].
        target: Expr,
        /// The value. For `+:` and `-:` it's written out in full, with the field on its left
        /// as an [`ExprKind::Held`], so the module is only worked out once.
        value: Expr,
        short: Option<&'static str>,
    },
    /// `destroy goblin;`
    Destroy {
        pos: Pos,
        value: Expr,
    },
    /// `data Move { float speed; string clip; }`
    Data(DataDef),
    /// `attach Move: Pose { Idle: { … }; Run: { … }; }`
    Attach(AttachDef),
    /// `prices["shield"]: 25;`, `ammo[Gun.Pistol] -: 1;` or `tiles[3, 4]: 1;`: an item of an
    /// array or a grid given a value.
    SetIndex {
        pos: Pos,
        /// An [`ExprKind::Index`].
        target: Expr,
        /// The value. For `+:` and `-:` it's written out in full, with the item on its left as
        /// an [`ExprKind::Held`], so the array and key are only worked out once.
        value: Expr,
        short: Option<&'static str>,
    },
    /// `event Paused();` at the top of the file: a game-wide event. A module's own events are
    /// kept with the module.
    Event(EventDef),
    /// `send Opened();` or `send Hit(5);`
    Send {
        pos: Pos,
        name: String,
        name_pos: Pos,
        args: Vec<Arg>,
        /// Filled in by the checker: whether it's a game-wide event, rather than the module's
        /// own.
        wide: bool,
    },
    /// `link front.Opened: alarm.ring;`, or `unlink …;` when `unlink` is set.
    Link(LinkDef),
    /// `wait 2;`, or `wait { is hp <= 0? } or after 5;`
    Wait {
        pos: Pos,
        kind: WaitKind,
    },
    /// `tween hp: 0 over 2 ease Ease.Out;`, or `await tween …;`
    Tween(TweenDef),
    /// `try { … } error (string message) { … }`
    Try(TryDef),
    /// `assert hp >= 0;` or `assert lives <= 3, "too many lives";`
    Assert {
        pos: Pos,
        value: Expr,
        message: Option<Expr>,
    },
    /// `test "a hero can't go below 0 hp" { … }`: runs only with `cas test`.
    Test(TestDef),
    /// `quit;`: ends the program.
    Quit(Pos),
    /// `strict;` at the top of `main.cas`: any problem while running stops the whole program.
    Strict(Pos),
}

/// `try { … } error (string message) { … }`
#[derive(Clone)]
pub struct TryDef {
    pub pos: Pos,
    pub body: Block,
    /// Where `error` is written.
    pub error_pos: Pos,
    /// The message's variable: its type as written (only `string` fits), and its name.
    pub ty: Type,
    pub ty_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    pub handler: Block,
}

/// `test "what it shows" { … }`
#[derive(Clone)]
pub struct TestDef {
    pub pos: Pos,
    pub name: String,
    pub body: Block,
}

/// What `wait` waits for.
#[derive(Clone)]
pub enum WaitKind {
    /// `wait 2;`: a number of seconds.
    Seconds(Expr),
    /// `wait { is hp <= 0? }`, with `or after 5` as `limit`.
    Until {
        question: Expr,
        limit: Option<Expr>,
        /// Filled in by the checker: the question calls nothing and doesn't read `delta`, so
        /// only other code running can change its answer.
        timeless: bool,
    },
}

/// An event, as declared: `event Hit(int damage);`.
#[derive(Clone)]
pub struct EventDef {
    pub pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    pub params: Vec<Param>,
}

/// `link front.Opened: alarm.ring;` or `unlink front.Opened: alarm.ring;`.
#[derive(Clone)]
pub struct LinkDef {
    pub pos: Pos,
    pub unlink: bool,
    /// The event as written: `front.Opened`, or `Paused` for a game-wide one (or the module's
    /// own, inside a module).
    pub event: Expr,
    /// The method as written: `alarm.ring`, `freeze` or `showMenu`.
    pub method: Expr,
    /// Filled in by the checker.
    pub found: Option<LinkFound>,
}

/// What a link connects, as the checker worked it out.
#[derive(Clone)]
pub struct LinkFound {
    /// The module whose event it is, or `None` for a game-wide event.
    pub source: Option<Expr>,
    pub event: String,
    /// The module whose method it is, or `None` for a method at the top of the file.
    pub target: Option<Expr>,
    pub method: String,
    pub async_method: bool,
}

/// `tween door.at: [0, 5, 0] over 1.5 ease Ease.Out;`
#[derive(Clone)]
pub struct TweenDef {
    pub pos: Pos,
    /// `await tween …`: waits until the value has arrived.
    pub wait: bool,
    /// The value that slides: a variable at the top of the file or a module's field.
    pub target: Expr,
    pub value: Expr,
    pub over: Expr,
    /// `Ease.Out`'s option name, and where it's written.
    pub ease: Option<(String, Pos)>,
    /// `back and forth`: each time slides there and back again, and where it's written.
    pub back: Option<Pos>,
    /// How many times it slides: once, `repeat 3`, or `forever`.
    pub times: TweenTimes,
}

impl TweenDef {
    /// `repeat`'s count, if it has one.
    pub fn count(&self) -> Option<&Expr> {
        match &self.times {
            TweenTimes::Repeat(count, _) => Some(count),
            _ => None,
        }
    }

    /// `repeat`'s count, if it has one, to change.
    pub fn count_mut(&mut self) -> Option<&mut Expr> {
        match &mut self.times {
            TweenTimes::Repeat(count, _) => Some(count),
            _ => None,
        }
    }
}

/// How many times a tween slides.
#[derive(Clone)]
pub enum TweenTimes {
    Once,
    /// `repeat 3`: that many times in all, and where `repeat` is written.
    Repeat(Expr, Pos),
    /// `forever`, and where it's written.
    Forever(Pos),
}

/// `update Calm { }`, `enter Fighting { }` or `exit Fighting { }` in a module.
#[derive(Clone)]
pub struct Reaction {
    pub pos: Pos,
    pub kind: ReactionKind,
    /// The option's path from the state, as written; empty for `update { }`.
    pub path: Vec<String>,
    pub path_pos: Pos,
    pub body: Block,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReactionKind {
    Update,
    Enter,
    Exit,
}

impl ReactionKind {
    pub fn word(self) -> &'static str {
        match self {
            ReactionKind::Update => "update",
            ReactionKind::Enter => "enter",
            ReactionKind::Exit => "exit",
        }
    }
}

impl Reaction {
    /// As written at its start: `update Battle.Melee`, or `update`.
    pub fn head(&self) -> String {
        if self.path.is_empty() {
            self.kind.word().to_string()
        } else {
            format!("{} {}", self.kind.word(), self.path.join("."))
        }
    }
}

/// A data block's shape, as written: `data Move { float speed; string clip; }`.
#[derive(Clone)]
pub struct DataDef {
    pub pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    pub values: Vec<DataValueDef>,
}

/// One value in a data block's shape: `float speed;`.
#[derive(Clone)]
pub struct DataValueDef {
    pub ty: Type,
    pub ty_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
}

/// `attach Move: Pose { Idle: { … }; Run: { … }; }`: values for each of a state's options.
#[derive(Clone)]
pub struct AttachDef {
    pub pos: Pos,
    pub data: String,
    pub data_pos: Pos,
    pub state: String,
    pub state_pos: Pos,
    pub entries: Vec<AttachEntry>,
    pub close: Pos,
}

/// One option's values in an `attach`: `Run: { speed: 6.5, clip: "run" };`.
#[derive(Clone)]
pub struct AttachEntry {
    /// The option's path from its state, as written: `["Run", "Fast"]`.
    pub path: Vec<String>,
    pub pos: Pos,
    pub value: Expr,
    /// Filled in by the checker: every option these values go to (its own, and those inside
    /// it that aren't given their own), as paths.
    pub covers: Vec<String>,
}

/// A module (or an assembly) as written.
#[derive(Clone)]
pub struct ModuleDef {
    pub pos: Pos,
    /// Written `assembly`: its module fields without a value are parts.
    pub assembly: bool,
    pub name: String,
    pub name_pos: Pos,
    /// `like Hero`: the module it builds on, and where that's written.
    pub like: Option<(String, Pos)>,
    /// `can Hittable, Burnable`: the abilities it has, and where each is written.
    pub can: Vec<(String, Pos)>,
    /// Its fields and its own state, if it has any.
    pub has: Option<Has>,
    pub methods: Vec<Method>,
    /// Its `update`, `enter` and `exit` blocks.
    pub reactions: Vec<Reaction>,
    /// Its own events: `event Opened();`.
    pub events: Vec<EventDef>,
    /// Links written in it, made for every one of it as soon as it exists.
    pub links: Vec<LinkDef>,
    /// `init { … }`: runs once when one is made, right after its fields are set.
    pub init: Option<(Pos, Block)>,
    /// Where its `}` is.
    pub close: Pos,
    /// Written `single module Game`: where `single` is written. A single module is one
    /// ready-made thing, used by its name; any other module is a template, made with `new`.
    pub single: Option<Pos>,
    /// Whether it's single: one ready-made thing, made before the top of the file runs.
    pub one_of_a_kind: bool,
    /// `module Pool(T)`: the types it takes, filled in where it's used (`Pool(Bullet)`).
    pub takes: Vec<TypeParam>,
    /// `like List(T)`: the types filled in to the module it's built on, as written.
    pub like_with: Vec<Type>,
    /// For a module made by filling in one that takes types (`Pool(Bullet)`, made by the
    /// checker): where it came from.
    pub filled: Option<Filled>,
}

/// One type a module takes: `T`, `T like Card` or `T can Hittable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeParam {
    pub name: String,
    pub pos: Pos,
    /// The limit after `like` or `can`, and where it's written.
    pub limit: Option<(String, Pos)>,
    /// Whether the limit is written with `can` (an ability) rather than `like` (a module).
    pub can: bool,
}

/// A module that takes types, filled in: `Pool(Bullet)`, made by the checker from `Pool(T)`.
#[derive(Clone, Debug)]
pub struct Filled {
    /// The module it was filled in from, by its name: `Pool`.
    pub from: String,
    /// The types filled in, in order.
    pub with: Vec<Type>,
    /// What's wrong with the types filled in (a limit they don't keep, a type Cas doesn't
    /// know), said wherever it's used. Its insides are left empty, so it causes no other
    /// mistakes.
    pub problem: Option<String>,
    /// Made only for checking a module that takes types (it's filled with one of their
    /// types): never written as Luau.
    pub checking_only: bool,
}

/// An ability as written: `ability Burnable can Hittable { method burn(); }`.
#[derive(Clone)]
pub struct AbilityDef {
    pub pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    /// `can Hittable`: the abilities it builds on, whose methods it has too.
    pub can: Vec<(String, Pos)>,
    /// Its methods' heads, each with an empty body.
    pub methods: Vec<Method>,
    /// Where its `}` is.
    pub close: Pos,
}

/// A module's fields and its own state, written straight in it, in the order written (until
/// Cas 0.28 they went in a `has { }`, which gave this its name).
#[derive(Clone)]
pub struct Has {
    pub fields: Vec<FieldDef>,
    /// `state: DoorState.Locked;`, and where it's written.
    pub state: Option<(Pos, Expr)>,
}

/// One field of a module: `int hp: 10;`, or `Door front;` (a part, in an assembly).
#[derive(Clone)]
pub struct FieldDef {
    pub pos: Pos,
    pub lock: bool,
    /// Written `private`: only the module's own code (and modules built on it) can use it.
    pub private: bool,
    /// Written `static`: one value, belonging to the template and shared by every copy.
    pub is_static: bool,
    pub ty: Type,
    pub ty_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    /// `None` for a part.
    pub value: Option<Expr>,
    /// What a Properties panel shows beside it, in brackets after its value:
    /// `(0..10, "How fast it walks")`. Cas only checks them (decision 163).
    pub hints: Hints,
    /// The `group "Movement";` heading above it in its module, if any, and where that's written.
    pub group: Option<(String, Pos)>,
    /// Written without its type, `cost: 7;`: a field the module it's built on with `like`
    /// already has, given a new starting value (decision 176). The checker fills in its type,
    /// and its marks, from that field.
    pub short: bool,
    /// For a short field: the hints it keeps from the field it gives a new starting value,
    /// where it doesn't write its own (the checker copies them into `hints` and `group`), so
    /// they're only checked where they're written.
    pub kept_hints: Option<KeptHints>,
}

/// Which of a short field's hints are kept from the module it's built on (decision 176).
#[derive(Clone, Debug)]
pub struct KeptHints {
    /// The module its range is written in, when the range is kept.
    pub range_from: Option<String>,
    /// Whether its tip is kept.
    pub tip: bool,
}

/// A field's hints for a Properties panel, both optional, in this order: a range its number
/// stays in, and a tip saying what it's for. Cas checks them before running and never clamps.
#[derive(Clone, Default)]
pub struct Hints {
    /// Where the `(` is.
    pub pos: Option<Pos>,
    /// `0..10`.
    pub range: Option<HintRange>,
    /// `"How fast it walks"`. `true` when it was written with values in it (`"{x}"`), which a
    /// tip can't have.
    pub tip: Option<(String, Pos, bool)>,
}

/// A hint's range, its ends written out as plain numbers.
#[derive(Clone)]
pub struct HintRange {
    pub pos: Pos,
    pub low: HintNumber,
    pub high: HintNumber,
}

/// One end of a hint's range: `0`, `-5`, `2.5`.
#[derive(Clone)]
pub struct HintNumber {
    pub pos: Pos,
    /// As written, with `-` in front for one below 0: `"10"`, `"-0.5"`.
    pub text: String,
    pub value: f64,
    /// Written as a whole number, without a point.
    pub whole: bool,
}

/// Who a call goes to, worked out by the checker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callee {
    /// A method written at the top of the file.
    Method,
    /// A variable holding a method: `rule(5)`.
    Value,
    /// One of the module's own methods, called inside another of its methods: `bark()`.
    Own,
    /// One of the module's own fields holding a method, called inside its methods.
    OwnValue,
}

/// A state and its options, as written.
#[derive(Clone)]
pub struct StateDef {
    pub pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    pub options: Vec<OptionDef>,
}

/// One of a state's options, with the options inside it.
#[derive(Clone)]
pub struct OptionDef {
    pub name: String,
    pub pos: Pos,
    pub inner: Vec<OptionDef>,
}

/// `when ActiveGame.Combat { … }` in a `check`.
#[derive(Clone)]
pub struct When {
    pub pos: Pos,
    /// The option's path from its state, as written: `["ActiveGame", "Combat"]`.
    pub path: Vec<String>,
    pub path_pos: Pos,
    /// More options after a `,`: `when Calm, Busy { … }`, each with where it's written.
    pub also: Vec<(Vec<String>, Pos)>,
    pub body: Block,
    /// Filled in by the checker: every option this `when` runs for (its own, and those inside
    /// it with no `when` of their own), as paths: `"ActiveGame.Combat"`.
    pub covers: Vec<String>,
}

/// One `when` of a [`Statement::Choose`] or an [`ExprKind::Choose`]: what it answers to, and
/// what it runs (a block) or gives (a value).
#[derive(Clone)]
pub struct Case<T> {
    pub pos: Pos,
    /// For a check on a value, each fixed value or range written after `when`, split by `,`
    /// (`when 1, 2`, `when 3..9`); with questions, the one question.
    pub tests: Vec<Expr>,
    pub then: T,
}

impl Statement {
    /// The blocks of a [`Statement::Choose`], each `when`'s and its `or`'s, in order; none
    /// for any other statement.
    pub fn choose_blocks(&self) -> Vec<&Block> {
        match self {
            Statement::Choose { cases, or, .. } => cases
                .iter()
                .map(|c| &c.then)
                .chain(or.iter().map(|(_, b)| b))
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl When {
    /// A `when` that couldn't be read, already pointed out: it keeps the `check` from
    /// pointing out options as missing because of it.
    pub fn broken(pos: Pos) -> When {
        When {
            pos,
            path: Vec::new(),
            path_pos: pos,
            also: Vec::new(),
            body: Block {
                statements: Vec::new(),
                close: pos,
            },
            covers: Vec::new(),
        }
    }
}

impl Statement {
    pub fn pos(&self) -> Pos {
        match self {
            Statement::Print { pos, .. }
            | Statement::Set { pos, .. }
            | Statement::Question { pos, .. }
            | Statement::Loop { pos, .. }
            | Statement::Stop(pos)
            | Statement::Skip(pos)
            | Statement::Return { pos, .. } => *pos,
            Statement::Declare(d) => d.pos,
            Statement::Call(e) => e.pos,
            Statement::Method(m) => m.pos,
            Statement::State(d) => d.pos,
            Statement::Check { pos, .. }
            | Statement::Choose { pos, .. }
            | Statement::SetField { pos, .. }
            | Statement::SetIndex { pos, .. }
            | Statement::Destroy { pos, .. } => *pos,
            Statement::Module(m) => m.pos,
            Statement::Ability(a) => a.pos,
            Statement::Data(d) => d.pos,
            Statement::Attach(a) => a.pos,
            Statement::Event(d) => d.pos,
            Statement::Send { pos, .. } | Statement::Wait { pos, .. } => *pos,
            Statement::Link(l) => l.pos,
            Statement::Tween(t) => t.pos,
            Statement::Try(t) => t.pos,
            Statement::Assert { pos, .. } => *pos,
            Statement::Test(t) => t.pos,
            Statement::Quit(pos) | Statement::Strict(pos) => *pos,
        }
    }
}

#[derive(Clone)]
pub struct Declare {
    pub pos: Pos,
    pub lock: bool,
    pub ty: Type,
    pub ty_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    pub value: Expr,
}

/// The `lock`s at the top of a program that are ready before single modules are made (0.44,
/// decision 217; 0.48, decision 223): those whose value is written out plainly (a number, text
/// without values in it, `true` or `false`), or worked out from numbers and other such locks
/// holding numbers with `+`, `-`, `*`, `/`, `%`, `-` in front and brackets
/// (`lock int size: tile * 4;`). They can never be anything else, so they're given their values
/// before single modules and static fields. Given in an order where each comes after the locks
/// its value uses, whatever order they're written in; a lock using itself, or in a loop, is
/// never ready.
pub fn ready_locks<'a>(statements: impl IntoIterator<Item = &'a Statement>) -> Vec<&'a Declare> {
    use std::collections::{BTreeSet, HashMap};
    let locks: Vec<&Declare> = statements
        .into_iter()
        .filter_map(|s| match s {
            Statement::Declare(d) if d.lock => Some(d),
            _ => None,
        })
        .collect();
    let mut by_name = HashMap::new();
    for (i, d) in locks.iter().enumerate() {
        by_name.entry(d.name.as_str()).or_insert(i);
    }
    // For each lock: how many locks it still waits for (`None`: never ready), and which wait
    // for it.
    let mut waiting: Vec<Option<usize>> = vec![None; locks.len()];
    let mut waited_by: Vec<Vec<usize>> = vec![Vec::new(); locks.len()];
    let mut go = BTreeSet::new();
    for (i, d) in locks.iter().enumerate() {
        let mut names = Vec::new();
        if !is_plain(&d.value) && !is_sum(&d.value, &mut names) {
            continue;
        }
        names.sort_unstable();
        names.dedup();
        let uses: Option<Vec<usize>> = names.iter().map(|n| by_name.get(n).copied()).collect();
        let Some(uses) = uses else {
            continue;
        };
        waiting[i] = Some(uses.len());
        for &u in &uses {
            waited_by[u].push(i);
        }
        if uses.is_empty() {
            go.insert(i);
        }
    }
    let mut ready = Vec::new();
    while let Some(i) = go.pop_first() {
        ready.push(locks[i]);
        // Only a lock holding a number can be worked out with: text and `true` stay alone.
        if !holds_number(&locks[i].value) {
            continue;
        }
        for &j in &waited_by[i] {
            if let Some(left) = &mut waiting[j] {
                *left -= 1;
                if *left == 0 {
                    go.insert(j);
                }
            }
        }
    }
    ready
}

/// Whether a value is worked out from numbers and names with `+`, `-`, `*`, `/`, `%`, `-` in
/// front and brackets, gathering the names: what a lock is ready with when every name is a
/// ready lock holding a number ([`ready_locks`]).
pub fn is_sum<'a>(e: &'a Expr, names: &mut Vec<&'a str>) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) => true,
        ExprKind::Name(name) => {
            names.push(name);
            true
        }
        ExprKind::Brackets(inner) | ExprKind::ToBig(inner) => is_sum(inner, names),
        ExprKind::Unary { sign: "-", value } => is_sum(value, names),
        ExprKind::Binary {
            sign: "+" | "-" | "*" | "/" | "%",
            left,
            right,
        } => is_sum(left, names) && is_sum(right, names),
        _ => false,
    }
}

/// Whether a ready lock's value is a number: anything but text, `true` or `false`.
pub fn holds_number(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Text(_) | ExprKind::Bool(_) => false,
        ExprKind::Brackets(inner) => holds_number(inner),
        _ => true,
    }
}

/// Whether a value is a number, text without values in it, `true` or `false`, written out.
pub fn is_plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Text(_) | ExprKind::Bool(_) => true,
        ExprKind::Brackets(inner) | ExprKind::ToBig(inner) => is_plain(inner),
        ExprKind::Unary { sign: "-", value } => is_plain(value),
        _ => false,
    }
}

#[derive(Clone)]
pub enum LoopKind {
    /// `loop { }`: until `stop`.
    Forever,
    /// `loop 3 { }`
    Times(Expr),
    /// `loop (hp > 0) { }`
    While(Expr),
    /// `loop (int i: 0; i < 10; i +: 1) { }`
    Count {
        start: Box<Declare>,
        keep_going: Expr,
        change: Box<Statement>,
    },
    /// `loop (int i in 0..9 by 2) { }`, over an [`ExprKind::Range`];
    /// `loop (Mood m in Mood) { }`, over a state's options (then `over` is the state's name,
    /// given the state's type by the checker); `loop (key k, int v in prices) { }` over an
    /// array; or `loop (int x, int y, int tile in tiles) { }` over a grid.
    In { vars: Vec<LoopVar>, over: Expr },
}

/// One of a loop's own variables: `int s` in `loop (int s in scores)`.
#[derive(Clone)]
pub struct LoopVar {
    pub ty: Type,
    pub ty_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    /// Filled in by the checker for a loop over a plain `Array`: the item is checked to be of
    /// the variable's type as it's taken out.
    pub checked: bool,
}

#[derive(Clone)]
pub struct Method {
    pub pos: Pos,
    /// Marked `async`: it waits, so a call runs it alongside, or waits for it with `await`.
    pub is_async: bool,
    /// Written `private` in a module: only the module's own code (and modules built on it)
    /// can call it.
    pub private: bool,
    /// Written `static` in a module: it belongs to the template, not to one copy.
    pub is_static: bool,
    pub name: String,
    pub name_pos: Pos,
    /// What it gives back, and where its type is written; `None` when it gives nothing back.
    pub gives: Option<(Type, Pos)>,
    pub params: Vec<Param>,
    pub body: Block,
}

#[derive(Clone)]
pub struct Param {
    pub ty: Type,
    pub ty_pos: Pos,
    pub name: String,
    pub pos: Pos,
    /// The value used when a call leaves it out.
    pub default: Option<Expr>,
}

#[derive(Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
    /// Filled in by the checker.
    pub ty: Type,
    /// Whether it might be `nothing` while running. Filled in by the checker.
    pub maybe_nothing: bool,
    /// Where the name it ends with is written: the field, tool or method after its last `.`
    /// (`bark` in `pet.bark()`), or else where it starts. For editors (`cas info`), which
    /// point at each name.
    pub name_at: Pos,
}

impl Expr {
    pub fn new(kind: ExprKind, pos: Pos) -> Expr {
        Expr {
            kind,
            pos,
            ty: Type::Unknown,
            maybe_nothing: false,
            name_at: pos,
        }
    }

    /// The same, for a value ending with a name written at `name_at`: `pet.bark()`.
    pub fn named(kind: ExprKind, pos: Pos, name_at: Pos) -> Expr {
        Expr {
            name_at,
            ..Expr::new(kind, pos)
        }
    }
}

/// One value in a call: `5`, or `damage: 5` when named.
#[derive(Clone)]
pub struct Arg {
    pub name: Option<(String, Pos)>,
    pub value: Expr,
    /// The name it was written with, kept for editors (`cas info`) after the checker has put
    /// the values in the method's order and let go of `name`.
    pub written_name: Option<(String, Pos)>,
}

#[derive(Clone)]
pub enum ExprKind {
    /// A whole number, with its digits as written.
    Int(String),
    Float(f64),
    Text(String),
    /// Text with values in it: plain pieces and values, in order.
    Template(Vec<TextPiece>),
    Bool(bool),
    Nothing,
    /// A variable.
    Name(String),
    /// A method called by its name: `greet("Ada")`.
    Call {
        name: String,
        args: Vec<Arg>,
        /// Filled in by the checker: for each value as written, which of the method's values it
        /// is. The checker also puts the values in the method's order, with defaults filled in.
        written_order: Vec<usize>,
        /// Filled in by the checker.
        callee: Callee,
        /// Filled in by the checker: the method is `async`, so the call runs it alongside and
        /// gives a `Task` (or, after `await`, waits for it).
        alongside: bool,
    },
    /// A method held by a value, called: `steps[i]()`, `actions["jump"](2)`, or `maker()(3)`.
    /// Methods kept in a variable or a field are called by name instead, as an
    /// [`ExprKind::Call`] or [`ExprKind::ModuleCall`].
    CallValue {
        of: Box<Expr>,
        args: Vec<Arg>,
        /// Filled in by the checker: the method is `async`, so the call runs it alongside and
        /// gives a `Task` (or, after `await`, waits for it).
        alongside: bool,
    },
    /// A tool used on a value: `hp.round()`, `name.contains("Ad")`. Also how the parser reads
    /// a module's method called with `.` (`pet.bark()`), which the checker makes into an
    /// [`ExprKind::ModuleCall`].
    Tool {
        of: Box<Expr>,
        name: String,
        args: Vec<Arg>,
    },
    /// A module's method called with `.`: `pet.bark()`, `Game.addPoint()`. Made by the checker.
    ModuleCall {
        of: Box<Expr>,
        name: String,
        args: Vec<Arg>,
        written_order: Vec<usize>,
        /// A field holding a method (`pet.rule(5)`), rather than one of the module's methods.
        field: bool,
        /// Filled in by the checker: an `async` method, run alongside.
        alongside: bool,
        /// `base.attack()`: the version in this module (by its inside name) and the modules
        /// it's built on, rather than the one the module running has. `of` is then
        /// [`ExprKind::Me`].
        base: Option<String>,
    },
    /// `new Dog { name: "Bo" }`: a new module made from a template, with fields set.
    New {
        /// The module's name, as written. For a module made from a blueprint, the module every
        /// module the blueprint names is built on, once the checker knows it (empty when it can't
        /// tell: a plain `Blueprint`).
        module: String,
        module_pos: Pos,
        fields: Vec<(String, Pos, Expr)>,
        /// `new pool[n]`, `new k`, `new (pick())`: the blueprint the module is made from, when it
        /// isn't a module's name written out (decision 175). The parser reads a lone name as a
        /// module's; the checker moves it here when it's a value holding a blueprint.
        kind: Option<Box<Expr>>,
    },
    /// A module's field read: `pet.name`, or `name` inside one of its own methods (then `of`
    /// is [`ExprKind::Me`]). Made by the checker.
    FieldOf {
        of: Box<Expr>,
        name: String,
    },
    /// The module whose method is running. Never written in Cas: the checker puts it in for
    /// a field or method named on its own inside a module's method.
    Me,
    /// `self`, written: the module whose code is running, as a value (`World.foes.add(self)`)
    /// or before a `.` (`self.hp`). Like [`ExprKind::Me`], but written, so messages show it
    /// and a static field reached through it is a mistake.
    SelfWord,
    /// A value already worked out by the statement around it, so it isn't worked out twice:
    /// the module in `pet.hp +: 1;`, the item in `scores[0] +: 1;`, or the vector in
    /// `at.y +: 1;`. Holds how it was written, for messages.
    Held(String),
    /// A module used by its name: a single module (`Game`), or a template whose static field
    /// or method follows (`Goblin` in `Goblin.count`). Made by the checker.
    ModuleName(String),
    /// A module's name written where a `Blueprint` goes (`get(Health)`): the module itself, as a
    /// value. Made by the checker.
    BlueprintValue(String),
    /// An existing method used as a value: `doubleIt`, `pet.bark`, or `bark` inside one of the
    /// module's own methods. Made by the checker.
    MethodValue {
        of: Option<Box<Expr>>,
        name: String,
    },
    /// `hero like Wizard`: whether a module is a Wizard, or built on one; or, with `can` set,
    /// `thing can Hittable`: whether it has that ability.
    Like {
        value: Box<Expr>,
        module: String,
        module_pos: Pos,
        can: bool,
        /// `is c like K?`: `module` is a value holding a blueprint (decision 162), filled in by the
        /// checker, rather than a module's name.
        kind: bool,
    },
    /// A block made on the spot, kept as a value: `(int n) { return n * 3; }`, or the one-line
    /// `int n => n * 3`.
    Block {
        params: Vec<Param>,
        body: BlockBody,
    },
    /// `-x` or `not x`.
    Unary {
        sign: &'static str,
        value: Box<Expr>,
    },
    /// `a + b`, `a == b`, `a && b`, `a ?? b` and the like.
    Binary {
        sign: &'static str,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `(…)`, kept so a mistake can show the value as it was written.
    Brackets(Box<Expr>),
    /// `either question? yes or no`
    Either {
        question: Box<Expr>,
        yes: Box<Expr>,
        no: Box<Expr>,
    },
    /// `1..6 by 2`, only in loops and after `in`.
    Range {
        from: Box<Expr>,
        to: Box<Expr>,
        by: Option<Box<Expr>>,
    },
    /// `hp in 1..5`
    In {
        value: Box<Expr>,
        range: Box<Expr>,
    },
    /// A whole number made into a `bigInt` where one is needed. Added by the checker.
    ToBig(Box<Expr>),
    /// `a.b` without brackets: the parser can't tell what it is, so the checker works it out.
    /// Today that's a state's option (`GameState.ActiveGame`), which the checker makes into
    /// an [`ExprKind::StateOption`].
    Field {
        of: Box<Expr>,
        name: String,
        name_pos: Pos,
    },
    /// One of a state's options: `GameState.ActiveGame.Combat` is state `GameState`, path
    /// `ActiveGame.Combat`. Made by the checker, also from an option written without its
    /// state's name where Cas knows the state (`mood: Busy;`, decision 192): then `bare`.
    StateOption {
        state: String,
        path: String,
        bare: bool,
    },
    /// A `check` giving a value (decision 174): on a value, `check lives { when 0 => "out"; or
    /// => "in"; }`, or with questions, `check { when hp <= 0 => Mood.Dead; or => Mood.Calm; }`.
    Choose {
        subject: Option<Box<Expr>>,
        cases: Vec<Case<Expr>>,
        or: Option<(Pos, Box<Expr>)>,
    },
    /// A one-line check: `mood is? Calm: "relaxed" | Angry: "furious"`.
    Pick {
        subject: Box<Expr>,
        branches: Vec<Branch>,
    },
    /// `[10, 20, 30]` or `["sword": 10, "apple": 2]`: an array, or a vector, rotation or
    /// colour, as the type it goes into says.
    List(Vec<ListItem>),
    /// `scores[0]`, `prices["sword"]` or `tiles[3, 4]`.
    Index {
        of: Box<Expr>,
        keys: Vec<Expr>,
    },
    /// One of Cas's ready-made tool boxes, before its `.`: `Maths`, `Random`, `Vector3`,
    /// `Rotation`, `Grid`.
    Library(&'static str),
    /// A ready-made value from a tool box: `Maths.pi`, `Vector3.up`. Made by the checker.
    LibValue {
        lib: &'static str,
        name: String,
    },
    /// A value changed to the type this value has (its `ty`): a `float` going into a plain
    /// `Array` (kept so it still shows as a `float`), or a value taken out of a plain `Array`
    /// into a typed place, checked while running. Made by the checker.
    Convert(Box<Expr>),
    /// A part of a vector: `at.y`. Made by the checker.
    Part {
        of: Box<Expr>,
        name: String,
    },
    /// A data block's values written out: `{ speed: 9, clip: "sprint" }`. It takes its shape
    /// (its `ty`) from where it goes.
    DataValue(Vec<(String, Pos, Expr)>),
    /// One value of a data block read: `sprint.speed`. Made by the checker.
    DataField {
        of: Box<Expr>,
        name: String,
    },
    /// A value attached to a state's options, read from an option: `pose.speed` or
    /// `Pose.Run.speed`. `data` is the data block attached that has it. Made by the checker.
    Attached {
        of: Box<Expr>,
        state: String,
        data: String,
        name: String,
    },
    /// `delta` or `dt`: the seconds since the last frame.
    Delta,
    /// `await gate.open()`, `await opening`, `await all(a, b)`: waits for it to finish.
    Await(Box<Expr>),
    /// `all(a, b, c)` or `first(a, b)`, only after `await`.
    Together {
        first: bool,
        tasks: Vec<Expr>,
    },
    /// `tween door.at: [0, 5, 0] over 1.5` as a value, kept in a `Tween`.
    Tween(Box<TweenDef>),
    /// `after 2 { … }` or `every 0.5 { … }`: a timer, which runs its block later.
    Timer {
        every: bool,
        seconds: Box<Expr>,
        body: Block,
    },
}

/// One item of an array as written: `10`, or `"sword": 10` with its key.
#[derive(Clone)]
pub struct ListItem {
    pub key: Option<Expr>,
    pub value: Expr,
}

/// What a block made on the spot does.
#[derive(Clone)]
pub enum BlockBody {
    /// `{ … return …; }`
    Statements(Block),
    /// `=> value`
    Value(Box<Expr>),
}

/// One option of a one-line check, and its value: `Calm: "relaxed"`.
#[derive(Clone)]
pub struct Branch {
    pub path: Vec<String>,
    pub pos: Pos,
    /// More options after a `,`: `Calm, Busy: "fine"`, each with where it's written.
    pub also: Vec<(Vec<String>, Pos)>,
    pub value: Expr,
    /// Filled in by the checker, as for [`When::covers`].
    pub covers: Vec<String>,
}

#[derive(Clone)]
pub enum TextPiece {
    Text(String),
    /// A value in braces, with a number's pattern when a `:` gives one: `{price:0.00}`.
    Value(Expr, Option<Box<Pattern>>),
}

/// How a number is shown in text, from the pattern after a `:` in braces (`"{gold:000}"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// `+` first: a `+` in front of 0 and numbers above it.
    pub plus: bool,
    /// `000`: at least this many digits before the point, zeros in front.
    pub zeros: usize,
    /// `3`: at least this wide, spaces in front (the sign and decimals counted).
    pub width: usize,
    /// `.00`: this many decimals, rounded as `.decimals` rounds; `None` for a whole number.
    pub decimals: Option<usize>,
    /// As written, for messages: `0.00`.
    pub written: String,
    pub pos: Pos,
}

/// The type of a method kept as a value: `method int(int n)`.
#[derive(Clone, Debug, Eq)]
pub struct MethodType {
    /// `async method()`: a method that waits, so calling it runs it alongside, or waits for it
    /// with `await`.
    pub is_async: bool,
    pub params: Vec<Type>,
    /// The values' names, as written: only there to explain the type, so two method types with
    /// different names are still the same type.
    pub names: Vec<String>,
    pub gives: Option<Type>,
}

impl PartialEq for MethodType {
    fn eq(&self, other: &MethodType) -> bool {
        self.is_async == other.is_async && self.params == other.params && self.gives == other.gives
    }
}

impl MethodType {
    /// As written in Cas: `method int(int n)`.
    pub fn word(&self) -> String {
        let params: Vec<String> = self
            .params
            .iter()
            .zip(&self.names)
            .map(|(t, n)| format!("{} {n}", t.word()))
            .collect();
        let a = if self.is_async { "async " } else { "" };
        match &self.gives {
            Some(ty) => format!("{a}method {}({})", ty.word(), params.join(", ")),
            None => format!("{a}method({})", params.join(", ")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// Not worked out, because of a mistake already reported: fits anywhere, so one mistake
    /// doesn't cause others.
    Unknown,
    Int,
    BigInt,
    Float,
    Bool,
    Text,
    /// The value `nothing` written on its own, which fits any type.
    Nothing,
    /// A range, `1..6`, which only goes in loops and after `in`.
    Range,
    /// A name written as a type (`Mood`, `Dog`), before the checker has found what it is.
    Named(Rc<str>),
    /// One of the options of the state with this name.
    State(Rc<str>),
    /// A module (or assembly) with this name, or one built on it with `like`.
    Module(Rc<str>),
    /// A method kept as a value.
    Method(Rc<MethodType>),
    /// An array of items of this type; [`Type::Any`] for a plain `Array`.
    Array(Rc<Type>),
    /// A grid of squares of this type.
    Grid(Rc<Type>),
    /// A value from a plain `Array`, which could be of any type until it's taken out.
    Any,
    /// An array's key: text, a state's option or a whole number.
    Key,
    Vector2,
    Vector3,
    Rotation,
    Colour,
    /// A data block with this name.
    Data(Rc<str>),
    /// Waiting code running alongside: what an `async` method gives when called without
    /// `await`.
    Task,
    /// A timer from `after` or `every`.
    Timer,
    /// A wait-before-again: `Cooldown reload: 0.3;`.
    Cooldown,
    /// A game's own random numbers, from a seed: `Random dice: 42;`.
    Random,
    /// A smooth follower, which keeps its speed between frames: `Spring cam: 0.3;`.
    Spring,
    /// A tween kept as a value: `Tween t: tween door.at: [0, 5, 0] over 1.5;`.
    Tween,
    /// The name of a module, as a value: `Blueprint` for any module, `Blueprint(Component)` for one that
    /// fits `Component` (built on it with `like`, or, for an ability, able to do it). A module's
    /// name written where a blueprint goes (`get(Health)`) is a `Blueprint(Health)`, its exact blueprint.
    Blueprint(Option<Rc<str>>),
    /// Inside a method whose head takes a `Blueprint K`: the module `K` names, whichever it is
    /// when the method is called, with what every such module fits (`Component` for a
    /// `Blueprint(Component) K`). A call works out which module it is from the blueprint given.
    BlueprintOf(Rc<BlueprintParam>),
    /// A module that takes types, with them filled in, as written: `Pool(Bullet)`. The checker
    /// makes each one a module of its own, named so.
    Typed(Rc<TypedUse>),
}

/// `Pool(Bullet)`, `Map(string, int)`: a module that takes types, and the types given it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedUse {
    pub name: Rc<str>,
    pub args: Vec<Type>,
}

impl TypedUse {
    /// As written: `Pool(Bullet)`, and the name of the module the checker makes for it.
    pub fn word(&self) -> String {
        let args: Vec<String> = self.args.iter().map(Type::word).collect();
        format!("{}({})", self.name, args.join(", "))
    }
}

/// The `K` of a method's `Blueprint K` (see [`Type::BlueprintOf`]): its name, and what every module it
/// names fits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlueprintParam {
    pub name: Rc<str>,
    pub bound: Option<Rc<str>>,
    /// A type a module takes (`module Pool(T)`), rather than a method's `Blueprint K`: the
    /// same while checking, but said differently in messages.
    pub given: bool,
}

impl Type {
    /// The `K` of a method's `Blueprint K`, fitting `bound`.
    pub fn kind_of(name: Rc<str>, bound: Option<Rc<str>>) -> Type {
        Type::BlueprintOf(Rc::new(BlueprintParam {
            name,
            bound,
            given: false,
        }))
    }

    /// From a type's word: `int` → `Int`.
    pub fn from_word(word: &str) -> Option<Type> {
        Some(match word {
            "int" => Type::Int,
            "bigInt" => Type::BigInt,
            "float" => Type::Float,
            "bool" => Type::Bool,
            "string" => Type::Text,
            "Array" => Type::Array(Rc::new(Type::Any)),
            "Grid" => Type::Grid(Rc::new(Type::Unknown)),
            "key" => Type::Key,
            "Vector2" => Type::Vector2,
            "Vector3" => Type::Vector3,
            "Rotation" => Type::Rotation,
            "Colour" | "Color" => Type::Colour,
            "Task" => Type::Task,
            "Timer" => Type::Timer,
            "Cooldown" => Type::Cooldown,
            "Random" => Type::Random,
            "Spring" => Type::Spring,
            "Tween" => Type::Tween,
            "Blueprint" => Type::Blueprint(None),
            _ => return None,
        })
    }

    /// The type of an array's or grid's items, as the runtime names it: `int`, `Dog`, or
    /// `any` for a plain `Array`.
    pub fn tag(&self) -> String {
        match self {
            Type::Any => "any".to_string(),
            Type::BlueprintOf(k) => k.bound.as_deref().unwrap_or("any").to_string(),
            other => other.word(),
        }
    }

    /// Whether it's a `Vector2` or a `Vector3`.
    pub fn is_vector(&self) -> bool {
        matches!(self, Type::Vector2 | Type::Vector3)
    }

    /// The type as written in Cas, for mistakes: `int`, `string`, `Mood`.
    pub fn word(&self) -> String {
        match self {
            Type::State(name) | Type::Named(name) | Type::Module(name) | Type::Data(name) => {
                name.to_string()
            }
            Type::Method(m) => m.word(),
            Type::Array(of) if **of == Type::Any => "Array".to_string(),
            Type::Array(of) => format!("Array({})", of.word()),
            Type::Grid(of) => format!("Grid({})", of.word()),
            Type::Blueprint(Some(of)) => format!("Blueprint({of})"),
            Type::BlueprintOf(k) => k.name.to_string(),
            Type::Typed(t) => t.word(),
            other => other.builtin_word().to_string(),
        }
    }

    fn builtin_word(&self) -> &'static str {
        match self {
            Type::State(_) => "state",
            Type::Named(_) => "name",
            Type::Module(_) => "module",
            Type::Data(_) => "data",
            Type::Method(_) => "method",
            Type::Array(_) => "Array",
            Type::Grid(_) => "Grid",
            Type::Any => "value",
            Type::Key => "key",
            Type::Vector2 => "Vector2",
            Type::Vector3 => "Vector3",
            Type::Rotation => "Rotation",
            Type::Colour => "Colour",
            Type::Task => "Task",
            Type::Timer => "Timer",
            Type::Cooldown => "Cooldown",
            Type::Random => "Random",
            Type::Spring => "Spring",
            Type::Tween => "Tween",
            Type::Blueprint(_) => "Blueprint",
            Type::BlueprintOf(..) | Type::Typed(_) => "module",
            Type::Unknown => "value",
            Type::Int => "int",
            Type::BigInt => "bigInt",
            Type::Float => "float",
            Type::Bool => "bool",
            Type::Text => "string",
            Type::Nothing => "nothing",
            Type::Range => "range",
        }
    }

    /// The type in plain words, with "a" or "an": "an `int`", "text".
    pub fn plain(&self) -> String {
        match self {
            Type::Unknown => "a value".to_string(),
            Type::Int => "an `int`".to_string(),
            Type::Text => "text".to_string(),
            Type::Nothing => "`nothing`".to_string(),
            Type::Range => "a range".to_string(),
            Type::State(name) | Type::Named(name) | Type::Module(name) | Type::Data(name) => {
                a(name)
            }
            Type::Method(m) => format!("a method (`{}`)", m.word()),
            Type::Any => "a value from a plain `Array`, which could be of any type".to_string(),
            Type::Array(_) => format!("an `{}`", self.word()),
            Type::Blueprint(None) => "a `Blueprint`, a module's name".to_string(),
            Type::Blueprint(Some(of)) => {
                format!("a `Blueprint({of})`, the name of a module that fits `{of}`")
            }
            Type::BlueprintOf(k) if k.given => {
                format!("a `{}`, the type given where its module is used", k.name)
            }
            Type::BlueprintOf(k) => format!("the module `{}` names", k.name),
            other => a(&other.word()),
        }
    }

    /// A type a module takes (`T` in `module Pool(T)`), as itself; anything else as `Unknown`.
    pub fn filter_given(self) -> Type {
        match self {
            Type::BlueprintOf(k) if k.given => Type::BlueprintOf(k),
            _ => Type::Unknown,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(self, Type::Int | Type::BigInt | Type::Float)
    }

    pub fn is_whole(&self) -> bool {
        matches!(self, Type::Int | Type::BigInt)
    }
}

/// A value written back as Cas, for mistakes and for messages while running:
/// "lives is nothing, so 1 can't be taken from it."
/// A word in backticks with "a" or "an" before it, as it's said: "a `Dog`", "an `Owl`",
/// "an `int`", "a `Unicorn`".
pub fn a(word: &str) -> String {
    format!("{} `{word}`", a_or_an(word))
}

/// "A" or "An" with a word in backticks, to start a sentence: "An `Owl` must fit…".
pub fn capital_a(word: &str) -> String {
    let small = a(word);
    format!("A{}", &small[1..])
}

/// "a" or "an", for the sound a word starts with: "an" before a vowel's sound ("an `int`",
/// "an hour"), "a" before a consonant's, even when it's written with a vowel ("a `Unit`",
/// "a `one`").
pub fn a_or_an(word: &str) -> &'static str {
    let lower = word.to_lowercase();
    const SAID_LIKE_YOU: &[&str] = &[
        "uni", "use", "usu", "uti", "ure", "uri", "eu", "one", "once",
    ];
    const SILENT_H: &[&str] = &["hour", "honest", "honour", "honor", "heir"];
    if SAID_LIKE_YOU.iter().any(|p| lower.starts_with(p)) {
        return "a";
    }
    if SILENT_H.iter().any(|p| lower.starts_with(p)) {
        return "an";
    }
    match lower.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

pub fn shown(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int(digits) => digits.clone(),
        ExprKind::Float(f) => {
            let s = format!("{f}");
            if s.contains('.') || s.contains('e') || s.contains("inf") {
                s
            } else {
                format!("{s}.0")
            }
        }
        ExprKind::Text(t) => format!("\"{t}\""),
        ExprKind::Template(_) => "the text".to_string(),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Nothing => "nothing".to_string(),
        ExprKind::Name(name) => name.clone(),
        ExprKind::Call { name, args, .. } => {
            if args.is_empty() {
                format!("{name}()")
            } else {
                format!("{name}(…)")
            }
        }
        ExprKind::Tool { of, name, args } => {
            let dots = if args.is_empty() { "" } else { "…" };
            format!("{}.{name}({dots})", shown_of(of))
        }
        ExprKind::CallValue { of, args, .. } => {
            let dots = if args.is_empty() { "" } else { "…" };
            format!("{}({dots})", shown_of(of))
        }
        ExprKind::Unary { sign: "not", value } => format!("not {}", shown(value)),
        ExprKind::Unary { sign, value } => format!("{sign}{}", shown(value)),
        ExprKind::Binary { sign, left, right } => {
            format!("{} {sign} {}", shown_left(left), shown(right))
        }
        ExprKind::Brackets(inner) => format!("({})", shown(inner)),
        ExprKind::Either { .. } => "the either".to_string(),
        ExprKind::Range { from, to, by } => match by {
            Some(by) => format!("{}..{} by {}", shown(from), shown(to), shown(by)),
            None => format!("{}..{}", shown(from), shown(to)),
        },
        ExprKind::In { value, range } => format!("{} in {}", shown(value), shown(range)),
        ExprKind::ToBig(inner) => shown(inner),
        ExprKind::Field { of, name, .. } => format!("{}.{name}", shown_of(of)),
        ExprKind::StateOption {
            path, bare: true, ..
        } => path.clone(),
        ExprKind::StateOption { state, path, .. } => format!("{state}.{path}"),
        ExprKind::Pick { subject, .. } => format!("{} is? …", shown(subject)),
        ExprKind::Choose { subject, .. } => match subject {
            Some(subject) => format!("check {} {{ … }}", shown(subject)),
            None => "check { … }".to_string(),
        },
        ExprKind::ModuleCall { of, name, args, .. } => {
            let dots = if args.is_empty() { "" } else { "…" };
            format!("{}.{name}({dots})", shown_of(of))
        }
        ExprKind::New {
            kind: Some(kind), ..
        } => format!("new {}", shown(kind)),
        ExprKind::New { module, .. } => format!("new {module}"),
        ExprKind::FieldOf { of, name } => match &of.kind {
            ExprKind::Me => name.clone(),
            ExprKind::Held(written) if written.is_empty() => name.clone(),
            _ => format!("{}.{name}", shown_of(of)),
        },
        ExprKind::Me => "it".to_string(),
        ExprKind::SelfWord => "self".to_string(),
        ExprKind::Held(written) => written.clone(),
        ExprKind::ModuleName(name) | ExprKind::BlueprintValue(name) => name.clone(),
        ExprKind::MethodValue { of, name } => match of.as_deref() {
            Some(Expr {
                kind: ExprKind::Me, ..
            })
            | None => name.clone(),
            Some(of) => format!("{}.{name}", shown(of)),
        },
        ExprKind::Like {
            value, module, can, ..
        } => {
            let word = if *can { "can" } else { "like" };
            format!("{} {word} {module}", shown(value))
        }
        ExprKind::Block { .. } => "the block".to_string(),
        ExprKind::List(items) if items.is_empty() => "[]".to_string(),
        ExprKind::List(_) => "[…]".to_string(),
        ExprKind::Index { of, keys } => {
            let keys: Vec<String> = keys.iter().map(shown).collect();
            format!("{}[{}]", shown_of(of), keys.join(", "))
        }
        ExprKind::Library(name) => name.to_string(),
        ExprKind::LibValue { lib, name } => format!("{lib}.{name}"),
        ExprKind::Convert(inner) => shown(inner),
        ExprKind::Part { of, name }
        | ExprKind::DataField { of, name }
        | ExprKind::Attached { of, name, .. } => format!("{}.{name}", shown_of(of)),
        ExprKind::DataValue(_) => "{ … }".to_string(),
        ExprKind::Delta => "delta".to_string(),
        ExprKind::Await(inner) => format!("await {}", shown(inner)),
        ExprKind::Together { first, .. } => {
            if *first {
                "first(…)".to_string()
            } else {
                "all(…)".to_string()
            }
        }
        ExprKind::Timer { every, seconds, .. } => {
            let word = if *every { "every" } else { "after" };
            format!("{word} {} {{ … }}", shown(seconds))
        }
        ExprKind::Tween(t) => format!("tween {}: …", shown(&t.target)),
    }
}

/// How many signs a value shows before the rest of a long sum is shown as `…`, and how many
/// `.`s and `[ ]`s before a long chain of them is: a message names a value so it can be found,
/// and a whole long line in it would only hide what matters.
const SHOWN_LINKS: usize = 6;

/// The left side of a sum (or any values joined by signs): in full when short, or its first
/// value and `…` when long, as in `a + … + y + z`.
fn shown_left(left: &Expr) -> String {
    let mut links = 0;
    let mut first = left;
    let mut sign = "";
    while let ExprKind::Binary { left, sign: s, .. } = &first.kind {
        links += 1;
        sign = s;
        first = left;
    }
    if links < SHOWN_LINKS {
        return shown(left);
    }
    format!("{} {sign} …", shown(first))
}

/// What a `.` or `[ ]` comes after: in full when short, or its first value and `…` when it's
/// a long chain of them, as in `rows.….last[0]`.
fn shown_of(of: &Expr) -> String {
    let mut links = 0;
    let mut first = of;
    while let Some(inner) = inside_of(first) {
        links += 1;
        first = inner;
    }
    if links < SHOWN_LINKS {
        return shown(of);
    }
    format!("{}.…", shown(first))
}

/// The value a `.` or `[ ]` comes after, for the values written with one.
fn inside_of(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Tool { of, .. }
        | ExprKind::CallValue { of, .. }
        | ExprKind::Field { of, .. }
        | ExprKind::ModuleCall { of, .. }
        | ExprKind::FieldOf { of, .. }
        | ExprKind::Index { of, .. }
        | ExprKind::Part { of, .. }
        | ExprKind::DataField { of, .. }
        | ExprKind::Attached { of, .. } => Some(of),
        _ => None,
    }
}

/// Whether a value is an array or grid kept inside a data block (`bag.items`, or an array
/// inside one, `bag.rows[0]`), or attached to a state's options. Such an array is never changed
/// in place, since the data block's copies share it: it's copied as it's taken out to be kept,
/// and before it's changed.
pub fn owned_by_data(e: &Expr) -> bool {
    if !matches!(e.ty, Type::Array(_) | Type::Grid(_)) {
        return false;
    }
    match &e.kind {
        ExprKind::DataField { .. } | ExprKind::Attached { .. } => true,
        ExprKind::Index { of, .. } => owned_by_data(of),
        ExprKind::Brackets(inner) => owned_by_data(inner),
        _ => false,
    }
}

/// The sign a short change works with: `+` for `+:`, `-` for `-:`, `*` for `*:` and `/` for
/// `/:`.
pub fn short_sign(sign: &str) -> &'static str {
    match sign {
        "+:" => "+",
        "-:" => "-",
        "*:" => "*",
        _ => "/",
    }
}

#[cfg(test)]
mod tests {
    use super::{a, a_or_an, capital_a};

    #[test]
    fn a_or_an_follows_the_sound() {
        assert_eq!(a("Owl"), "an `Owl`");
        assert_eq!(a("int"), "an `int`");
        assert_eq!(a("Eagle"), "an `Eagle`");
        assert_eq!(a("Dog"), "a `Dog`");
        assert_eq!(a("Unicorn"), "a `Unicorn`");
        assert_eq!(a("Umbrella"), "an `Umbrella`");
        assert_eq!(a_or_an("hour"), "an");
        assert_eq!(a_or_an("Hero"), "a");
        assert_eq!(a_or_an("OneShot"), "a");
        assert_eq!(a_or_an(""), "a");
        assert_eq!(capital_a("Inn"), "An `Inn`");
        assert_eq!(capital_a("Den"), "A `Den`");
    }
}
