//! Cas's own words, from the rulebook. A word that isn't built yet is pointed out as such,
//! rather than as a name Cas doesn't know.

/// Words that have a job in Cas, built or not.
#[rustfmt::skip]
pub const CAS_WORDS: &[&str] = &[
    // Types.
    "int", "bigInt", "float", "bool", "string", "Array", "key", "Timer", "Cooldown", "Task",
    "Grid", "Vector2", "Vector3", "Rotation", "Colour", "Color",
    "Blueprint", "Spring", "Tween",
    // Values.
    "true", "false", "nothing", "delta", "dt",
    // Statements and the words inside them.
    "print", "end",
    "lock", "is", "then", "or", "not", "check", "when", "state", "loop", "stop", "skip", "return",
    "in", "by", "either", "module", "assembly", "has", "method", "new", "like", "destroy", "data",
    "attach", "update", "enter", "exit", "event", "send", "link", "unlink", "async", "await",
    "wait", "after", "every", "all", "first", "tween", "over", "ease", "try", "error", "assert",
    "test", "export", "import", "from", "init", "quit", "strict", "single", "private", "static",
    "base", "can", "ability", "group", "self",
    // Ready-made tools.
    "Maths", "Random", "Save", "Ease", "Json",
];

/// Words this version of Cas can already use. Every other word in [`CAS_WORDS`] comes in a
/// later version, and using it says so.
#[rustfmt::skip]
const BUILT: &[&str] = &[
    "int", "bigInt", "float", "bool", "string", "true", "false", "nothing", "print", "end", "lock",
    "is", "then", "or", "not", "loop", "stop", "skip", "return", "in", "by", "either", "method",
    "state", "check", "when", "module", "assembly", "has", "new", "like", "destroy",
    "Array", "key", "Grid", "Vector2", "Vector3", "Rotation", "Colour", "Color", "Maths",
    "Random", "data", "attach",
    // 0.7: reacting over time.
    "Timer", "Cooldown", "Task", "delta", "dt", "update", "enter", "exit", "event", "send",
    "link", "unlink", "async", "await", "wait", "after", "every", "all", "first", "tween", "over",
    "ease", "Ease",
    // 0.8: the rest.
    "try", "error", "assert", "test", "export", "import", "from", "Save",
    // 0.10: the project lead's answers.
    "init", "quit", "strict",
    // 0.17: filling modules' gaps.
    "single", "private", "static", "base",
    // 0.18: abilities.
    "can", "ability",
    // 0.20: field hints (and kinds, called blueprints since 0.24).
    "group",
    // 0.21: a module's own code naming the module.
    "self",
    // 0.24: `Blueprint`, the old `Kind` (which is a name again).
    "Blueprint",
    // 0.26: game extras.
    "Spring", "Tween",
    // 0.36: values as JSON text.
    "Json",
];

/// Cas's words that have a job in only one place, and are names everywhere else (decision
/// 165): `int first: 1;`, `string error: "";`, `bool can: true;`. Each is read as Cas's word
/// only where its job is: `from` in an `import`, `by` after a range, `over` and `ease` in a
/// `tween`, `then` after a question, `when` in a `check`, `error` after a `try`, `all` and
/// `first` after `await` (and `all` after `export` and `import`), `strict` on its own as a
/// statement, `can` after a module's or ability's name or a value in a question, `group`
/// inside a `has`, and `has` before a module's `{ … }` of fields, so a method can be called
/// `has` (`method bool has(Blueprint K)`, decision 162).
#[rustfmt::skip]
pub const PLACE_WORDS: &[&str] = &[
    "from", "by", "over", "ease", "then", "when", "error", "all", "first", "strict", "can",
    "group", "has",
];

/// Tools that can follow a `.`, so `hp.round` without brackets gets a plain mistake.
#[rustfmt::skip]
pub const TOOLS: &[&str] = &[
    "round", "floor", "ceil", "decimals", "padded", "count", "upper", "lower", "contains", "split",
    "trim", "int", "float",
    // Arrays and grids.
    "add", "remove", "has", "get", "clear", "find", "first", "any", "all", "sort", "sortBy", "sum",
    "min", "max", "last", "shuffle", "width", "height",
    // Vectors and rotations.
    "length", "normalized", "distanceTo", "dot", "cross", "lerp", "moveTowards", "angleTo",
    "forward", "rotated", "reflect", "perpendicular", "withAlpha",
    // 0.38: more tools for vectors, rotations, text and lists.
    "distanceSquared", "lengthSquared", "limitLength", "planeProjection", "signedAngleTo",
    "right", "up", "rotateTowards", "inverse", "replace", "replaceAll", "startsWith", "endsWith",
    "indexOf", "slice", "repeat", "reverse", "convert", "keyOf", "join",
    // Tasks, timers, cooldowns, tweens and springs.
    "stop", "left", "ready", "start", "done", "follow", "reset",
];

/// Whether a word has a job in Cas.
pub fn is_cas_word(word: &str) -> bool {
    CAS_WORDS.contains(&word)
}

/// Whether a word is kept for Cas everywhere, so it can never be a name: one of Cas's words
/// that isn't in [`PLACE_WORDS`].
pub fn is_reserved(word: &str) -> bool {
    is_cas_word(word) && !PLACE_WORDS.contains(&word)
}

/// Whether a word has a job in Cas that isn't built yet.
pub fn is_later_word(word: &str) -> bool {
    is_cas_word(word) && !BUILT.contains(&word)
}

/// Cas's word with the same letters in other capitals: `print` for `Print`.
pub fn capitals_of_cas_word(word: &str) -> Option<&'static str> {
    CAS_WORDS
        .iter()
        .copied()
        .find(|known| known.eq_ignore_ascii_case(word) && *known != word)
}

/// The plain mistake for a word that comes in a later version, saying which.
pub fn not_ready(word: &str) -> String {
    match coming_in(word) {
        Some(version) => format!(
            "`{word}` isn't ready yet in this version of Cas: it comes in version {version}. \
             Leave it out for now."
        ),
        None => format!("`{word}` isn't ready yet in this version of Cas. Leave it out for now."),
    }
}

/// The version a word that isn't built yet comes in, from the plan in the brief. Every word
/// is built as of 0.18; a word added to the rulebook later gets its version here.
fn coming_in(_word: &str) -> Option<&'static str> {
    None
}

/// Words other languages use that Cas writes differently, with how Cas says them. Used where
/// the word is clearly meant as the other language's word: at the start of a statement shaped
/// like that language's, or as a name nothing in the program has. A name the program has made
/// itself (a variable called `match`) is never pointed at.
pub fn other_languages_word(word: &str) -> Option<String> {
    Some(match word {
        "if" => "Cas has no `if`: questions are written `is lives == 0? then { … }`, with more \
                 answers after `or`."
            .to_string(),
        "else" => "Cas has no `else`: after a question's `}`, write `or { … }` for when every \
                   question said no, or `or is … ? then { … }` to ask another: \
                   `is hp > 5? then { … } or { … }`."
            .to_string(),
        "elif" | "elseif" | "elsif" => format!(
            "Cas has no `{word}`: after a question's `}}`, ask another with `or is`: \
             `is hp > 5? then {{ … }} or is hp > 0? then {{ … }}`."
        ),
        "while" | "for" | "foreach" | "repeat" => {
            "Cas repeats with `loop`: `loop 3 { … }`, `loop (hp > 0) { … }` or \
             `loop (int i in 0..9) { … }`."
                .to_string()
        }
        "break" => "To leave a loop, write `stop;`.".to_string(),
        "continue" => "To jump to a loop's next round, write `skip;`.".to_string(),
        "function" | "func" | "fn" | "def" => {
            "Methods are written `method greet(string who) { … }`, with the type they give \
             back after `method` when they give one."
                .to_string()
        }
        "void" => "Cas has no `void`: a method that gives nothing back has no type in front of \
                   its name: `method greet() { … }`."
            .to_string(),
        "null" | "nil" | "None" | "undefined" | "NULL" => {
            "Cas writes \"no value\" as `nothing`: `Enemy target: nothing;`.".to_string()
        }
        "var" | "let" | "const" | "local" | "val" => {
            "A variable starts with its type: `int lives: 3;`. For one that never changes, \
             write `lock` in front."
                .to_string()
        }
        "switch" | "match" => format!(
            "Cas has no `{word}`: `check` goes through a state's options, with a `when` for \
             each: `check mood {{ when Calm {{ … }} when Angry {{ … }} }}`. For other values, ask \
             with `is … ? then {{ … }} or is … ? then {{ … }}`."
        ),
        "case" => "Cas has no `case`: inside a `check`, each option gets a `when`: \
                   `check mood { when Calm { … } when Angry { … } }`."
            .to_string(),
        "this" => "Cas writes `this` as `self`: inside a module's own code, `self` is the module \
                   whose code is running, as in `self.hp -: 1;` or `World.foes.add(self);`. Its \
                   own fields and methods can also be used by name alone: `hp -: 1;`."
            .to_string(),
        "super" => "Cas writes `super` as `base`: inside a module built on another with `like`, \
                    `base.attack();` runs the version of `attack` it replaced."
            .to_string(),
        "throw" | "raise" => format!(
            "Cas has no `{word}`. To stop with a problem of your own when something must be \
             true, write `assert`: `assert hp >= 0, \"hp went below 0\";`."
        ),
        "implements" | "impl" => "Cas has no `implements`: a module that has an ability says \
                                   so with `can` after its name: \
                                   `module Crate can Hittable { … }`."
            .to_string(),
        "public" | "protected" | "pub" => format!(
            "Cas has no `{word}`: a module's fields and methods can be used by anyone unless \
             they're `private` (`private int rage: 0;`), and `export` in front shares something \
             with other files: `export module Pet {{ … }}`."
        ),
        "println" | "printf" | "puts" | "echo" | "console" => {
            "Cas shows values with `print`: `print(\"Hello\");`.".to_string()
        }
        "len" => {
            "Cas counts with the tool `.count()`: `name.count()`, `scores.count()`.".to_string()
        }
        "List" | "Map" | "Dictionary" | "Dict" | "HashMap" | "Vec" => format!(
            "Cas has no `{word}`: one type, `Array`, is both a list and a map, with the items' \
             type in brackets: `Array(int) scores: [10, 20];`."
        ),
        _ => return None,
    })
}

/// Words other languages use for a kind of thing (`class`, `struct`…), with the Cas way to
/// write `name` as one.
pub fn other_languages_kind(word: &str, name: &str) -> Option<String> {
    Some(match word {
        "class" => format!(
            "Cas has no `class`: a module does that job. Write `module {name} {{ … }}`, and \
             make one with `new {name}`."
        ),
        "object" => format!(
            "Cas has no `object`: a single module is one of a kind. Write \
             `single module {name} {{ … }}`, and use it by its name, as `{name}` itself."
        ),
        "struct" | "record" => format!(
            "Cas has no `{word}`: a data block holds plain values. Write \
             `data {name} {{ int hp; string name; }}`."
        ),
        "enum" => format!(
            "Cas has no `enum`: a state lists the options. Write \
             `state {name} = [Calm, Angry];`."
        ),
        "interface" | "trait" | "protocol" => format!(
            "Cas has no `{word}`: an ability lists the methods a module promises to have. \
             Write `ability {name} {{ method hit(int damage); }}`, then \
             `module Crate can {name} {{ … }}` for each module that has it."
        ),
        _ => return None,
    })
}

/// Whether a word is another language's word for a kind of thing: `class`, `struct`…
pub fn is_other_languages_kind(word: &str) -> bool {
    other_languages_kind(word, "").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words from other languages Cas gives help for.
    const OTHERS: &[&str] = &[
        "if",
        "else",
        "elif",
        "while",
        "for",
        "function",
        "def",
        "void",
        "null",
        "None",
        "let",
        "switch",
        "match",
        "case",
        "this",
        "super",
        "implements",
        "throw",
        "public",
        "protected",
        "println",
        "len",
        "List",
        "class",
        "object",
        "struct",
        "record",
        "enum",
        "interface",
        "trait",
        "protocol",
    ];

    #[test]
    fn other_languages_words_are_never_cas_words() {
        // A word Cas uses itself would be read as Cas's before its help could show.
        for word in OTHERS {
            assert!(!is_cas_word(word), "`{word}` is one of Cas's own words");
            let help = other_languages_word(word).or_else(|| other_languages_kind(word, "Pet"));
            assert!(help.is_some(), "`{word}` has no help");
        }
    }

    #[test]
    fn kinds_name_the_thing_and_show_the_cas_way() {
        let class = other_languages_kind("class", "Pet").unwrap();
        assert!(class.contains("module Pet { … }") && class.contains("new Pet"));
        assert!(other_languages_kind("struct", "Item")
            .unwrap()
            .contains("data Item"));
        assert!(other_languages_kind("enum", "Mood")
            .unwrap()
            .contains("state Mood ="));
        assert!(other_languages_kind("module", "Pet").is_none());
        assert!(other_languages_kind("interface", "Hittable")
            .unwrap()
            .contains("ability Hittable"));
        assert!(is_other_languages_kind("object"));
        assert!(!is_other_languages_kind("Pet"));
    }
}
