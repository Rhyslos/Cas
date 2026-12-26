//! Writing values as Luau.
//!
//! A value that might be `nothing` is checked where it's used (`V.n(value, message)`), with a
//! message naming it: "lives is nothing, so 1 can't be taken from it." Values that can't be
//! `nothing` (written numbers, sums, text) aren't checked, so they cost nothing extra.

use super::{luau_text, Writer, ROOM_LINKS, ROOM_VALUES};
use crate::ast::{shown, Arg, Callee, Expr, ExprKind, TextPiece, Type};

impl Writer {
    pub(super) fn value(&mut self, e: &Expr) -> String {
        if let Some((at, _)) = &self.preset {
            if std::ptr::eq(*at, e) {
                return self.preset.take().map(|(_, name)| name).unwrap_or_default();
            }
        }
        self.value_depth += 1;
        let text = self.value_here(e);
        self.value_depth -= 1;
        // A value this deep inside others gets a function of its own, with room of its own.
        if self.value_depth > 0
            && self.value_depth.is_multiple_of(ROOM_VALUES)
            && !text.starts_with("do ")
        {
            return format!("({}function() return {text} end)()", self.native_if_hot());
        }
        text
    }

    /// A long chain of values joined by signs (`a + b + c + …`), written a step at a time so
    /// Luau never holds more than one step: `(function() local _t = a; _t = V.whole(_t + b);
    /// … return _t end)()`. Each step is written as it would be on its own, with its own
    /// checks, its value so far in `_t`. Each value is still worked out in order, and `&&`,
    /// `||` and `??` still skip what they would skip.
    fn chain(&mut self, e: &Expr) -> String {
        let mut steps = Vec::new();
        let mut first = e;
        while let ExprKind::Binary { left, .. } = &first.kind {
            steps.push(first);
            first = left;
        }
        let t = self.hidden("t");
        let native = self.native_if_hot();
        let mut out = format!("({native}function() local {t} = {};", self.value(first));
        for step in steps.into_iter().rev() {
            let ExprKind::Binary { sign, left, right } = &step.kind else {
                unreachable!("only signs are kept as steps");
            };
            self.preset = Some((&**left as *const Expr, t.clone()));
            let text = self.binary(step, sign, left, right);
            self.preset = None;
            out.push_str(&format!(" {t} = {text};"));
        }
        out.push_str(&format!(" return {t} end)()"));
        out
    }

    fn value_here(&mut self, e: &Expr) -> String {
        if let Some(text) = self.module_kinds(e) {
            return text;
        }
        if let Some(text) = self.data_kinds(e) {
            return text;
        }
        if let Some(text) = self.time_kinds(e) {
            return text;
        }
        match &e.kind {
            ExprKind::Int(digits) => {
                if e.ty == Type::BigInt {
                    format!("V.big_written({})", luau_text(digits))
                } else {
                    let digits = digits.trim_start_matches('0');
                    if digits.is_empty() { "0" } else { digits }.to_string()
                }
            }
            // Rust writes a float so it reads back as exactly the same number: `1.5`, `1e20`.
            ExprKind::Float(f) => format!("{f:?}"),
            ExprKind::Text(t) => luau_text(t),
            ExprKind::Template(pieces) => {
                let parts: Vec<String> = pieces
                    .iter()
                    .map(|p| match p {
                        TextPiece::Text(t) => luau_text(t),
                        TextPiece::Value(v, None) => self.joined_text(v),
                        TextPiece::Value(v, Some(p)) => self.patterned_text(v, p),
                    })
                    .collect();
                if parts.len() > ROOM_LINKS {
                    // Luau's `..` holds every piece at once; a list of them doesn't.
                    format!("table.concat({{{}}})", parts.join(", "))
                } else {
                    format!("({})", parts.join(" .. "))
                }
            }
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Nothing => "nil".to_string(),
            ExprKind::Name(name) => self.name(name),
            ExprKind::Call {
                name,
                args,
                written_order,
                callee,
                alongside: true,
            } => {
                let (owner, method) = match callee {
                    Callee::Own => ("self".to_string(), luau_text(&format!("v_{name}"))),
                    Callee::Value | Callee::OwnValue => {
                        // An `async` method kept as a value.
                        let held = if *callee == Callee::Value {
                            self.name(name)
                        } else {
                            format!("self.v_{name}")
                        };
                        let message = format!(
                            "{name} is nothing, so it can't be called. Give it a method first, \
                             or ask before calling it: `is {name} != nothing? then {{ … }}`."
                        );
                        let f = or_miss(&held, &luau_text(&message));
                        return self.call_with(None, "V.go_value", vec![f], args, written_order);
                    }
                    Callee::Method => ("nil".to_string(), self.name(name)),
                };
                self.go(owner, method, args, written_order)
            }
            ExprKind::Call {
                name,
                args,
                written_order,
                callee,
                ..
            } => match callee {
                Callee::Method => {
                    let method = self.name(name);
                    self.call_to(None, &method, args, written_order)
                }
                Callee::Own => self.call_to(
                    Some("self".to_string()),
                    &format!("v_{name}"),
                    args,
                    written_order,
                ),
                Callee::Value | Callee::OwnValue => {
                    let held = if *callee == Callee::Value {
                        self.name(name)
                    } else {
                        format!("self.v_{name}")
                    };
                    let message = format!(
                        "{name} is nothing, so it can't be called. Give it a method first, or ask \
                         before calling it: `is {name} != nothing? then {{ … }}`."
                    );
                    let callee = or_miss(&held, &luau_text(&message));
                    self.call_to(None, &callee, args, written_order)
                }
            },
            ExprKind::CallValue {
                of,
                args,
                alongside,
            } => {
                let s = shown(of);
                let message = format!(
                    "{s} is nothing, so it can't be called. Give it a method first, or ask \
                     before calling it: `is {s} != nothing? then {{ … }}`."
                );
                let f = self.checked(of, &message);
                if *alongside {
                    self.call_with(None, "V.go_value", vec![f], args, &[])
                } else {
                    self.call_to(None, &f, args, &[])
                }
            }
            ExprKind::Tool { of, name, args } => self.tool(e, of, name, args),
            ExprKind::Unary { sign: "not", value } => {
                format!("(not {})", self.yes_or_no(value))
            }
            ExprKind::Unary { value, .. } => {
                let message = format!("{} is nothing, so it can't be made negative.", shown(value));
                let v = self.checked(value, &message);
                if value.ty == Type::BigInt {
                    format!("V.big_negative({v})")
                } else if value.ty.is_vector() {
                    let helper = super::maths::sized_helper(&value.ty, "neg");
                    format!(
                        "{}({v}, {})",
                        helper.as_deref().unwrap_or("V.vneg"),
                        luau_text(&shown(value))
                    )
                } else {
                    format!("(-{v})")
                }
            }
            ExprKind::Brackets(inner) => format!("({})", self.value(inner)),
            ExprKind::Binary { .. } if links(e) > ROOM_LINKS => self.chain(e),
            ExprKind::Binary { sign, left, right } => self.binary(e, sign, left, right),
            ExprKind::Either { question, yes, no } => {
                let q = self.yes_or_no(question);
                let yes = self.value(yes);
                let no = self.value(no);
                format!("(if {q} then {yes} else {no})")
            }
            ExprKind::In { value, range } if !matches!(range.kind, ExprKind::Range { .. }) => {
                let (v, o) = (shown(value), shown(range));
                let message = format!(
                    "{v} is nothing, so it isn't any option, and can't be inside {o}. Ask first: \
                     `is {v} != nothing && {v} in {o}?`."
                );
                let a = self.checked(value, &message);
                let message = format!("{o} is nothing, so no option can be inside it.");
                let b = self.checked(range, &message);
                format!("V.inside({a}, {b})")
            }
            ExprKind::In { value, range } => {
                let message = format!(
                    "{} is nothing, so it can't be compared with {}.",
                    shown(value),
                    shown(range)
                );
                let v = self.checked(value, &message);
                let (from, to, by) = self.range_parts(range);
                let by = by.unwrap_or_else(|| "1".to_string());
                format!("V.within({v}, {from}, {to}, {by})")
            }
            ExprKind::ToBig(inner) => format!("V.big({})", self.value(inner)),
            ExprKind::Range { .. } => unreachable!("ranges are written by the loop or `in`"),
            ExprKind::StateOption { state, path, .. } => {
                format!("{}[{}]", self.name(state), luau_text(path))
            }
            ExprKind::Pick { subject, branches } => self.pick(subject, branches),
            ExprKind::Choose { subject, cases, or } => {
                self.choose_value(subject.as_deref(), cases, or.as_ref())
            }
            ExprKind::List(items) => self.list(e, items),
            ExprKind::Index { of, keys } => self.index(of, keys),
            ExprKind::LibValue { lib, name } => self.library_value(lib, name),
            ExprKind::Convert(inner) => self.convert(e, inner),
            ExprKind::Part { of, name } => self.part(of, name),
            ExprKind::Library(_) => unreachable!("tool boxes are written with their tools"),
            ExprKind::Field { .. } => unreachable!("the checker makes fields into options"),
            _ => unreachable!("module values are written by module_kinds()"),
        }
    }

    /// `target = value;`, for a variable or field. A sum of whole numbers set this way is
    /// checked to fit in an int by the statement itself rather than by a call to `V.whole`,
    /// and only set once it's known to fit, as before: `do local _w = a + b; if not (_w >=
    /// -M and _w <= M) then V.too_big() end; target = _w; end;`.
    pub(super) fn set_to(&mut self, target: &str, value: &Expr) -> String {
        if !whole_sum(value) || super::checks_as_calls() {
            return format!("{target} = {};", self.value(value));
        }
        self.bare_whole = Some(value as *const Expr);
        let v = self.value(value);
        if self.bare_whole.take().is_some() {
            // Written some other way, with its own check.
            return format!("{target} = {v};");
        }
        let w = self.hidden("w");
        format!(
            "do local {w} = {v}; if not ({w} >= -{MOST} and {w} <= {MOST}) then V.too_big() end; \
             {target} = {w}; end;"
        )
    }

    /// A value, stopping the program with `message` when it's `nothing`. Only values that
    /// might be `nothing` are checked.
    pub(super) fn checked(&mut self, e: &Expr, message: &str) -> String {
        let v = self.value(e);
        if !e.maybe_nothing {
            return v;
        }
        // Every message offers a way forward; those without one of their own get this.
        let message = if message.contains('`') {
            message.to_string()
        } else {
            format!("{message}{}", nothing_fix(e))
        };
        let message = luau_text(&message);
        if super::checks_as_calls() {
            let helper = if matches!(e.ty, Type::Module(_)) {
                "V.m"
            } else {
                "V.n"
            };
            return format!("{helper}({v}, {message})");
        }
        // The question is asked here, in the program's own code, so a value that's there
        // costs no call (decision 197). The message is only handed over when it's needed.
        let again = self.read_twice(e);
        if matches!(e.ty, Type::Module(_)) {
            // A module also counts as nothing once it's destroyed.
            if again {
                return format!("(if {v} == nil or {v}.__gone then V.miss({message}) else {v})");
            }
            return format!("V.m({v}, {message})");
        }
        if never_false(&e.ty) {
            // Only nothing (nil) and `false` fail `or`, and a value of this type is never
            // `false`.
            return or_miss(&v, &message);
        }
        if again {
            return format!("(if {v} == nil then V.miss({message}) else {v})");
        }
        format!("V.n({v}, {message})")
    }

    /// Whether a value can be read twice over in Luau, giving the same both times and doing
    /// nothing else: a variable, or a field of the module whose code is running (never a
    /// host's stand-in), but not one the host fills in, which it may work out each time.
    pub(super) fn read_twice(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Name(_) => true,
            ExprKind::FieldOf { of, name } => {
                matches!(of.kind, ExprKind::Me | ExprKind::SelfWord)
                    && !self.host_fields.contains(name)
            }
            _ => false,
        }
    }

    /// A question's value: `nothing` isn't a yes or a no, so it stops the program.
    pub(super) fn yes_or_no(&mut self, e: &Expr) -> String {
        let message = format!("{} is nothing, not true or false.", shown(e));
        self.checked(e, &message)
    }

    /// A value as Cas shows it as text: `3.0` for a float, `nothing` for nothing.
    pub(super) fn text_of(&mut self, e: &Expr) -> String {
        let v = self.value(e);
        match e.ty {
            Type::Int => format!("V.int_text({v})"),
            Type::Float => format!("V.float_text({v})"),
            Type::Bool => format!("V.bool_text({v})"),
            Type::BigInt => format!("V.big_text({v})"),
            Type::State(_) => format!("V.option_text({v})"),
            Type::Module(_) => format!("V.module_text({v})"),
            Type::Text if !e.maybe_nothing => v,
            Type::Text => format!("V.text({v})"),
            _ => format!("V.show({v})"),
        }
    }

    /// A value as text for joining into other text: the same as [`Self::text_of`], except that
    /// `nothing` (or a destroyed module) gives no text at all.
    /// A number shown with its pattern: `{price:0.00}`. `nothing` shows as no text, as it does
    /// joined without one.
    fn patterned_text(&mut self, e: &Expr, p: &crate::ast::Pattern) -> String {
        if e.ty == Type::Nothing {
            return "\"\"".to_string();
        }
        let v = self.value(e);
        let decimals = p
            .decimals
            .map_or_else(|| "nil".to_string(), |d| d.to_string());
        format!(
            "V.patterned({v}, {}, {}, {}, {decimals}, {}, {})",
            p.plus,
            p.zeros,
            p.width,
            luau_text(&shown(e)),
            luau_text(&p.written)
        )
    }

    pub(super) fn joined_text(&mut self, e: &Expr) -> String {
        let module = matches!(e.ty, Type::Module(_));
        if e.ty == Type::Nothing {
            return "\"\"".to_string();
        }
        if !e.maybe_nothing && !module {
            return self.text_of(e);
        }
        if e.ty == Type::Text {
            let v = self.value(e);
            return format!("({v} or \"\")");
        }
        let v = self.value(e);
        let helper = match e.ty {
            Type::Int => "V.int_text",
            Type::Float => "V.float_text",
            Type::Bool => "V.bool_text",
            Type::BigInt => "V.big_text",
            Type::State(_) => "V.option_text",
            Type::Module(_) => "V.module_text",
            _ => "V.show",
        };
        format!("V.join({helper}, {v})")
    }

    /// The start, end and step of a range, checked: none may be `nothing`, and the step can't
    /// be 0.
    pub(super) fn range_parts(&mut self, range: &Expr) -> (String, String, Option<String>) {
        let ExprKind::Range { from, to, by } = &range.kind else {
            unreachable!("the checker lets only ranges through here");
        };
        let from_message = format!(
            "{} is nothing, so the range can't start from it.",
            shown(from)
        );
        let to_message = format!("{} is nothing, so the range can't go up to it.", shown(to));
        let from = self.checked(from, &from_message);
        let to = self.checked(to, &to_message);
        let by = by.as_ref().map(|by| {
            let message = format!("{} is nothing, so the range can't step by it.", shown(by));
            format!("V.step({})", self.checked(by, &message))
        });
        (from, to, by)
    }

    /// The one-line check: `(if c == A then a elseif c == B then b else z)`, with the value
    /// worked out once. Every option is covered, so the last one needs no question.
    fn pick(&mut self, subject: &Expr, branches: &[crate::ast::Branch]) -> String {
        let s = shown(subject);
        let message = format!(
            "{s} is nothing, so the one-line check has no option to go to. Give it an option \
             first, or give a value for nothing with `??`: `({s} ?? …) is? …`."
        );
        let state = match &subject.ty {
            Type::State(state) => state.to_string(),
            _ => unreachable!("the checker lets only states' options through"),
        };
        let checked = self.checked(subject, &message);
        let simple = matches!(subject.kind, ExprKind::Name(_));
        let c = if simple {
            self.value(subject)
        } else {
            self.hidden("c")
        };
        let mut out = String::from("(");
        for (i, b) in branches.iter().enumerate() {
            let value = self.value(&b.value);
            if i + 1 == branches.len() && i > 0 {
                out.push_str(&format!(" else {value}"));
                break;
            }
            // The first question checks the value isn't nothing.
            let first = if i == 0 && simple {
                checked.clone()
            } else {
                c.clone()
            };
            let asks = self.is_one_of(&first, &state, &b.covers);
            let asks = if i == 0 && simple && b.covers.len() > 1 {
                // Only the first comparison needs the check.
                let rest = self.is_one_of(&c, &state, &b.covers[1..]);
                let one = self.is_one_of(&first, &state, &b.covers[..1]);
                format!("{one} or {rest}")
            } else {
                asks
            };
            let word = if i == 0 { "if" } else { " elseif" };
            out.push_str(&format!("{word} {asks} then {value}"));
            if branches.len() == 1 {
                out.push_str(" else nil");
            }
        }
        out.push(')');
        if simple {
            out
        } else {
            format!(
                "({}function({c}) return {out} end)({checked})",
                self.native_if_hot()
            )
        }
    }

    fn tool(&mut self, e: &Expr, of: &Expr, name: &str, args: &[Arg]) -> String {
        if let ExprKind::Library("Save") = of.kind {
            return self.save_tool(e, name, args);
        }
        if let ExprKind::Library("Json") = of.kind {
            return self.json_tool(e, name, args);
        }
        if let ExprKind::Library(lib) = of.kind {
            return self.library_tool(e, lib, name, args);
        }
        if let (ExprKind::Name(state), Type::State(_), "from") = (&of.kind, &of.ty, name) {
            let which = match args[0].value.ty {
                Type::Int => "the option at that place",
                _ => "the option it names",
            };
            let message = format!(
                "{} is nothing, so {}.from() can't find {which}.",
                shown(&args[0].value),
                shown(of)
            );
            let text = self.checked(&args[0].value, &message);
            return format!("V.option_from({}, {text})", self.name(state));
        }
        match of.ty {
            Type::Random => return self.own_random_tool(of, name, args),
            Type::Spring if name == "follow" => return self.spring_follow(of, args),
            _ => {}
        }
        if let Some(text) = self.time_tool(of, name) {
            return text;
        }
        match of.ty {
            Type::Array(_) => return self.array_tool(of, name, args),
            Type::Grid(_) => return self.grid_tool(of, name, args),
            Type::Vector2 | Type::Vector3 | Type::Rotation | Type::Colour => {
                return self.vector_tool(of, name, args)
            }
            _ => {}
        }
        let message = format!("{} is nothing, so {name}() can't be used on it.", shown(of));
        let v = self.checked(of, &message);
        let arg = |w: &mut Writer, i: usize| {
            let message = format!(
                "{} is nothing, so {name}() can't use it.",
                shown(&args[i].value)
            );
            w.checked(&args[i].value, &message)
        };
        match name {
            "round" | "floor" | "ceil" if of.ty == Type::Int => v,
            "round" => format!("V.whole(math.round({v}))"),
            "floor" => format!("V.whole(math.floor({v}))"),
            "ceil" => format!("V.whole(math.ceil({v}))"),
            "decimals" => format!("V.decimals({v}, {})", arg(self, 0)),
            "padded" => format!("V.padded({v}, {})", arg(self, 0)),
            "count" => format!("V.count({v})"),
            "upper" => format!("V.upper({v})"),
            "lower" => format!("V.lower({v})"),
            "trim" => format!("V.trim({v})"),
            "contains" => format!("V.contains({v}, {})", arg(self, 0)),
            "int" => format!("V.read_int({v})"),
            "float" => format!("V.read_float({v})"),
            "split" => format!("V.split({v}, {})", arg(self, 0)),
            "replace" => format!("V.replace({v}, {}, {})", arg(self, 0), arg(self, 1)),
            "replaceAll" => format!("V.replace_all({v}, {}, {})", arg(self, 0), arg(self, 1)),
            "startsWith" => format!("V.starts_with({v}, {})", arg(self, 0)),
            "endsWith" => format!("V.ends_with({v}, {})", arg(self, 0)),
            "indexOf" => format!("V.index_of({v}, {})", arg(self, 0)),
            "slice" => format!(
                "V.text_slice({v}, {}, {}, {})",
                arg(self, 0),
                arg(self, 1),
                luau_text(&shown(of))
            ),
            "repeat" => format!(
                "V.repeat_text({v}, {}, {})",
                arg(self, 0),
                luau_text(&shown(of))
            ),
            _ => unreachable!("the checker lets only known tools through"),
        }
    }

    fn binary(&mut self, e: &Expr, sign: &str, left: &Expr, right: &Expr) -> String {
        let (l, r) = (shown(left), shown(right));
        match sign {
            "??" if matches!(left.ty, Type::Module(_) | Type::Any) => {
                // A destroyed module counts as nothing here too.
                let a = self.value(left);
                let b = self.value(right);
                if matches!(left.kind, ExprKind::Name(_)) {
                    format!("(if V.gone({a}) then {b} else {a})")
                } else {
                    format!(
                        "V.fallback_module({a}, {}function() return {b} end)",
                        self.native_if_hot()
                    )
                }
            }
            "??" => {
                let a = self.value(left);
                let b = self.value(right);
                if matches!(left.kind, ExprKind::Name(_)) {
                    format!("(if {a} == nil then {b} else {a})")
                } else if has_call(right) {
                    format!(
                        "V.fallback_later({a}, {}function() return {b} end)",
                        self.native_if_hot()
                    )
                } else {
                    format!("V.fallback({a}, {b})")
                }
            }
            "&&" | "||" => {
                let a = self.yes_or_no(left);
                let b = self.yes_or_no(right);
                let word = if sign == "&&" { "and" } else { "or" };
                format!("({a} {word} {b})")
            }
            "==" | "!=" if is_module(left) || is_module(right) => {
                // A destroyed module counts as nothing: `== nothing` says yes for it.
                let same = match (&left.kind, &right.kind) {
                    (_, ExprKind::Nothing) => format!("V.gone({})", self.value(left)),
                    (ExprKind::Nothing, _) => format!("V.gone({})", self.value(right)),
                    _ => {
                        let a = self.value(left);
                        let b = self.value(right);
                        format!("V.same({a}, {b})")
                    }
                };
                if sign == "==" {
                    same
                } else {
                    format!("(not {same})")
                }
            }
            "==" | "!=" if by_value(left) || by_value(right) => {
                let a = self.value(left);
                let b = self.value(right);
                if sign == "==" {
                    format!("V.equal({a}, {b})")
                } else {
                    format!("(not V.equal({a}, {b}))")
                }
            }
            "==" | "!=" => {
                let a = self.value(left);
                let b = self.value(right);
                let big = left.ty == Type::BigInt || right.ty == Type::BigInt;
                match (big, sign) {
                    (true, "==") => format!("V.big_same({a}, {b})"),
                    (true, _) => format!("(not V.big_same({a}, {b}))"),
                    (false, "==") => format!("({a} == {b})"),
                    (false, _) => format!("({a} ~= {b})"),
                }
            }
            "<" | ">" | "<=" | ">=" => {
                let a = self.checked(
                    left,
                    &format!("{l} is nothing, so it can't be compared with {r}."),
                );
                let b = self.checked(
                    right,
                    &format!("{r} is nothing, so {l} can't be compared with it."),
                );
                if left.ty == Type::BigInt {
                    format!("(V.big_compare({a}, {b}) {sign} 0)")
                } else if left.ty == Type::Text {
                    format!("(V.text_compare({a}, {b}) {sign} 0)")
                } else {
                    format!("({a} {sign} {b})")
                }
            }
            "+" if e.ty == Type::Text => {
                let a = self.joined_text(left);
                let b = self.joined_text(right);
                format!("({a} .. {b})")
            }
            "*" if left.ty == Type::Rotation => {
                let a = self.checked(
                    left,
                    &format!("{l} is nothing, so it can't be used with *."),
                );
                let b = self.checked(
                    right,
                    &format!("{r} is nothing, so it can't be used with *."),
                );
                if right.ty == Type::Rotation {
                    format!("V.rot_then({a}, {b})")
                } else {
                    format!("V.turn({a}, {b}, {})", luau_text(&r))
                }
            }
            _ if e.ty.is_vector() => self.vector_maths(&e.ty, sign, left, right),
            _ => {
                let (left_message, right_message) = nothing_in_maths(sign, &l, &r);
                let a = self.checked(left, &left_message);
                let b = self.checked(right, &right_message);
                let zero = luau_text(&format!(
                    "{r} is 0, and numbers can't be divided by 0. Ask first: \
                     `is {r} != 0? then {{ … }}`."
                ));
                let big = left.ty == Type::BigInt || right.ty == Type::BigInt;
                // A number written as itself that isn't 0 can always be divided by.
                if !big
                    && matches!(sign, "/" | "%")
                    && written_not_zero(right)
                    && !super::checks_as_calls()
                {
                    return format!("({a} {sign} {b})");
                }
                match (sign, big, &e.ty) {
                    ("/", true, _) => format!("V.big_divide({a}, {b}, {zero})"),
                    ("/", false, _) => format!("V.divide({a}, {b}, {zero})"),
                    ("%", true, _) => format!("V.big_remainder({a}, {b}, {zero})"),
                    ("%", false, _) => format!("V.remainder({a}, {b}, {zero})"),
                    ("+", true, _) => format!("V.big_add({a}, {b})"),
                    ("-", true, _) => format!("V.big_take({a}, {b})"),
                    ("*", true, _) => format!("V.big_times({a}, {b})"),
                    (_, false, Type::Int) if self.bare_whole == Some(e as *const Expr) => {
                        self.bare_whole = None;
                        format!("({a} {sign} {b})")
                    }
                    (_, false, Type::Int) => format!("V.whole({a} {sign} {b})"),
                    _ => format!("({a} {sign} {b})"),
                }
            }
        }
    }
}

/// How many signs join the values of a chain like `a + b - c`, counting along its left side,
/// up to one more than [`ROOM_LINKS`].
pub(super) fn links(e: &Expr) -> usize {
    let mut count = 0;
    let mut at = e;
    while let ExprKind::Binary { left, .. } = &at.kind {
        count += 1;
        if count > ROOM_LINKS {
            break;
        }
        at = left;
    }
    count
}

/// How to keep a value from being `nothing` where it's used: ask first, or give a fallback.
fn nothing_fix(e: &Expr) -> String {
    let s = shown(e);
    if let ExprKind::Name(_)
    | ExprKind::FieldOf { .. }
    | ExprKind::Index { .. }
    | ExprKind::DataField { .. } = &e.kind
    {
        return format!(
            " Give {s} a value first, or ask before using it: `is {s} != nothing? then {{ … }}`."
        );
    }
    let example = match e.ty {
        Type::Int | Type::BigInt => "0",
        Type::Float => "0.0",
        Type::Text => "\"\"",
        Type::Bool => "false",
        _ => "…",
    };
    format!(" Give a value to use instead of nothing with `??`: `{s} ?? {example}`.")
}

/// `value`, which mustn't be nothing and is never `false`, stopping the program with
/// `message` (already Luau text) when it's nothing: `(value or V.miss("…"))`, which calls
/// nothing when it's there.
pub(super) fn or_miss(value: &str, message: &str) -> String {
    if super::checks_as_calls() {
        return format!("V.n({value}, {message})");
    }
    format!("({value} or V.miss({message}))")
}

/// The biggest whole number an int holds, as the runtime's `MOST`.
const MOST: &str = "9007199254740991";

/// Whether a value is a sum, difference or product of whole numbers (not bigInts), which
/// `V.whole` checks still fits in an int.
fn whole_sum(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Binary { sign, left, right } => {
            e.ty == Type::Int
                && matches!(*sign, "+" | "-" | "*")
                && left.ty != Type::BigInt
                && right.ty != Type::BigInt
        }
        _ => false,
    }
}

/// Whether a value is a number written as itself (`7`, `0.5`) that isn't 0.
fn written_not_zero(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(digits) => {
            e.ty != Type::BigInt && digits.bytes().any(|b| matches!(b, b'1'..=b'9'))
        }
        ExprKind::Float(f) => *f != 0.0,
        _ => false,
    }
}

/// Whether a value of this type, when it's there, is never Luau's `false`, so `value or …`
/// only goes on to the `…` when the value is nothing. A `bool` can be `false`, and a value
/// whose type isn't known while translating (a plain `Array`'s item, a key) might be one.
fn never_false(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Int
            | Type::Float
            | Type::BigInt
            | Type::Text
            | Type::Module(_)
            | Type::Array(_)
            | Type::Grid(_)
            | Type::Vector2
            | Type::Vector3
            | Type::Rotation
            | Type::Colour
            | Type::Data(_)
    )
}

/// What to say when one side of a sum is `nothing`: for the left side, then the right.
fn nothing_in_maths(sign: &str, l: &str, r: &str) -> (String, String) {
    match sign {
        "+" => (
            format!("{l} is nothing, so {r} can't be added to it."),
            format!("{r} is nothing, so it can't be added to {l}."),
        ),
        "-" => (
            format!("{l} is nothing, so {r} can't be taken from it."),
            format!("{r} is nothing, so it can't be taken from {l}."),
        ),
        "*" => (
            format!("{l} is nothing, so it can't be multiplied by {r}."),
            format!("{r} is nothing, so {l} can't be multiplied by it."),
        ),
        _ => (
            format!("{l} is nothing, so it can't be divided by {r}."),
            format!("{r} is nothing, so {l} can't be divided by it."),
        ),
    }
}

/// Whether a value is a module (or `nothing` beside one).
fn is_module(e: &Expr) -> bool {
    matches!(e.ty, Type::Module(_))
}

/// Whether `==` compares a value by what's in it, while running: values from a plain `Array`
/// and keys (whose type isn't known before), vectors, rotations, colours and data blocks.
fn by_value(e: &Expr) -> bool {
    matches!(
        e.ty,
        Type::Any
            | Type::Key
            | Type::Vector2
            | Type::Vector3
            | Type::Rotation
            | Type::Colour
            | Type::Data(_)
    )
}

/// Items of a type, in words: "`int`s", "text".
pub(super) fn plural(ty: &Type) -> String {
    match ty {
        Type::Text => "text".to_string(),
        other => format!("`{}`s", other.word()),
    }
}

/// Whether a value calls a method anywhere inside it.
pub(super) fn has_call(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call { .. } | ExprKind::ModuleCall { .. } | ExprKind::CallValue { .. } => true,
        ExprKind::Me
        | ExprKind::SelfWord
        | ExprKind::Held(_)
        | ExprKind::ModuleName(_)
        | ExprKind::BlueprintValue(_)
        | ExprKind::Block { .. }
        | ExprKind::MethodValue { of: None, .. } => false,
        ExprKind::MethodValue { of: Some(of), .. } | ExprKind::FieldOf { of, .. } => has_call(of),
        ExprKind::Like { value, .. } => has_call(value),
        ExprKind::New { fields, kind, .. } => {
            kind.as_deref().is_some_and(has_call) || fields.iter().any(|(_, _, v)| has_call(v))
        }
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Text(_)
        | ExprKind::Bool(_)
        | ExprKind::Nothing
        | ExprKind::Name(_) => false,
        ExprKind::Template(pieces) => pieces.iter().any(|p| match p {
            TextPiece::Value(v, _) => has_call(v),
            TextPiece::Text(_) => false,
        }),
        ExprKind::Tool { of, args, .. } => has_call(of) || args.iter().any(|a| has_call(&a.value)),
        ExprKind::Unary { value, .. } | ExprKind::Brackets(value) | ExprKind::ToBig(value) => {
            has_call(value)
        }
        ExprKind::Binary { left, right, .. } => has_call(left) || has_call(right),
        ExprKind::Either { question, yes, no } => {
            has_call(question) || has_call(yes) || has_call(no)
        }
        ExprKind::Range { from, to, by } => {
            has_call(from) || has_call(to) || by.as_deref().is_some_and(has_call)
        }
        ExprKind::In { value, range } => has_call(value) || has_call(range),
        ExprKind::StateOption { .. } => false,
        ExprKind::Field { of, .. } => has_call(of),
        ExprKind::Pick { subject, branches } => {
            has_call(subject) || branches.iter().any(|b| has_call(&b.value))
        }
        ExprKind::Choose { subject, cases, or } => {
            subject.as_deref().is_some_and(has_call)
                || cases
                    .iter()
                    .any(|c| c.tests.iter().any(has_call) || has_call(&c.then))
                || or.as_ref().is_some_and(|(_, v)| has_call(v))
        }
        ExprKind::List(items) => items
            .iter()
            .any(|i| has_call(&i.value) || i.key.as_ref().is_some_and(has_call)),
        ExprKind::Index { of, keys } => has_call(of) || keys.iter().any(has_call),
        ExprKind::Library(_) | ExprKind::LibValue { .. } => false,
        ExprKind::Convert(inner)
        | ExprKind::Part { of: inner, .. }
        | ExprKind::DataField { of: inner, .. }
        | ExprKind::Attached { of: inner, .. } => has_call(inner),
        ExprKind::DataValue(fields) => fields.iter().any(|(_, _, v)| has_call(v)),
        // Waiting and making a timer do things, like a call.
        ExprKind::Await(_) | ExprKind::Timer { .. } | ExprKind::Tween(_) => true,
        ExprKind::Together { tasks, .. } => tasks.iter().any(has_call),
        ExprKind::Delta => false,
    }
}
