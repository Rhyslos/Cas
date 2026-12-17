//! Checking game maths: vectors and their parts and tools, rotations, colours, and the tool
//! boxes `Maths`, `Random`, `Rotation`, `Grid` and `Vector3`.

use std::rc::Rc;

use super::values::{in_words, is_zero};
use super::Checker;
use crate::ast::{shown, Arg, Expr, ExprKind, Type};
use crate::mistake::Pos;

/// What each tool box holds, for mistakes.
fn library_holds(lib: &str) -> &'static str {
    match lib {
        "Maths" => {
            "`sqrt`, `pow`, `abs`, `sign`, `min`, `max`, `clamp`, `lerp`, `inverseLerp`, `remap`, \
             `moveTowards`, `wrap`, `smoothStep`, `deltaAngle`, `moveTowardsAngle`, `lerpAngle`, \
             `bezier`, `snap`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `log`, \
             `exp`, `noise`, `pi` and `infinity`"
        }
        "Random" => {
            "`int`, `float`, `range`, `chance`, `pick`, `weighted`, `direction`, `insideCircle`, \
             `insideSphere` and `seed`"
        }
        "Vector3" => "the directions `up`, `down`, `left`, `right`, `forward` and `back`",
        "Vector2" => "the directions `up`, `down`, `left` and `right`",
        "Colour" | "Color" => "`fromHSV`",
        "Ease" => {
            "the ways to slide, each a tool too: `Linear`, `In`, `Out`, `InOut`, `Bounce`, \
             `Elastic` and `Back`"
        }
        "Rotation" => "`lookAt`, `around` and `between`",
        "Grid" => "`filled`",
        _ => "no ready-made values: write the one you need, like `[0, 1]`",
    }
}

impl Checker<'_> {
    /// `a + b`, `a - b`, `v * 2`, `2 * v` and `v / 2`, where one side is a vector.
    pub(super) fn vector_maths(&mut self, sign: &str, left: &Expr, right: &Expr) -> (Type, bool) {
        let (l, r) = (shown(left), shown(right));
        let number = |t: &Type| matches!(t, Type::Int | Type::Float | Type::Unknown);
        let message = match (&left.ty, &right.ty) {
            (a, b) if a.is_vector() && b.is_vector() => {
                if a != b {
                    format!(
                        "`{l}` is {} and `{r}` is {}: `{sign}` works between two vectors of the \
                         same size.",
                        a.plain(),
                        b.plain()
                    )
                } else if sign == "+" || sign == "-" {
                    return (a.clone(), false);
                } else {
                    format!(
                        "`{sign}` scales a vector by a number, like `{l} {sign} 2`. To see how \
                         alike two directions are, write `{l}.dot({r})`."
                    )
                }
            }
            (a, b) if sign == "%" && (a.is_vector() || b.is_vector()) => {
                let v = if a.is_vector() { &l } else { &r };
                format!(
                    "`%` works on numbers, not vectors. To count round in a circle, use it on a \
                     part: `{v}.x % 2`."
                )
            }
            (v, n) if v.is_vector() && number(n) => {
                if sign == "*" || sign == "/" {
                    if sign == "/" && is_zero(right) {
                        self.mistakes.add(
                            right.pos,
                            "Vectors can't be divided by 0. Divide by another number.",
                        );
                    }
                    return (v.clone(), false);
                }
                format!(
                    "`{sign}` works between two vectors, and `{r}` is a number. To move along one \
                     direction, use a vector: `{l} {sign} [0, {r}, 0]`, or scale with `*`."
                )
            }
            (n, v) if v.is_vector() && number(n) => {
                if sign == "*" {
                    return (v.clone(), false);
                }
                format!(
                    "A number and a vector only go together with `*`, to scale it: `{r} * {l}`."
                )
            }
            (Type::Unknown, _) | (_, Type::Unknown) => return (Type::Unknown, false),
            (a, b) => {
                let (other, ty) = if a.is_vector() { (&r, b) } else { (&l, a) };
                format!(
                    "Vectors go with other vectors in `+` and `-`, and with numbers in `*` and \
                     `/`, and `{other}` is {}.",
                    ty.plain()
                )
            }
        };
        self.mistakes.add(left.pos, message);
        (Type::Unknown, false)
    }

    /// `at.y`: a vector's part, as a `float`. `None` when `of` isn't a vector, rotation or
    /// colour, so something else can look at it.
    pub(super) fn vector_part(
        &mut self,
        e: &mut Expr,
        name: &str,
        name_pos: Pos,
    ) -> Option<(Type, bool)> {
        let ExprKind::Field { of, .. } = &mut e.kind else {
            return None;
        };
        let s = shown(of);
        let parts: &[&str] = match of.ty {
            Type::Vector2 => &["x", "y"],
            Type::Vector3 => &["x", "y", "z"],
            Type::Colour => &["r", "g", "b", "a"],
            Type::Rotation if crate::words::TOOLS.contains(&name) => {
                self.mistakes.add(
                    name_pos,
                    format!("`{name}` is a tool, used with brackets: `{s}.{name}()`."),
                );
                return Some((Type::Unknown, false));
            }
            Type::Rotation => {
                self.mistakes.add(
                    name_pos,
                    "A rotation's degrees can't be read one by one in this version of Cas. To \
                     keep them at hand, keep them in a `Vector3` as well.",
                );
                return Some((Type::Unknown, false));
            }
            _ => return None,
        };
        if !parts.contains(&name) {
            let list: Vec<String> = parts.iter().map(|p| format!("`{p}`")).collect();
            let message = if crate::words::TOOLS.contains(&name) {
                format!("`{name}` is a tool, used with brackets: `{s}.{name}()`.")
            } else if of.ty == Type::Colour {
                format!(
                    "A colour has the parts `r` (red), `g` (green), `b` (blue) and `a` (how \
                     see-through), each from 0 to 1: `{s}.r`."
                )
            } else {
                format!(
                    "{} has the parts {}: `{s}.{}`.",
                    a_vector(&of.ty),
                    in_words(&list, "and"),
                    parts[0]
                )
            };
            self.mistakes.add(name_pos, message);
            return Some((Type::Unknown, false));
        }
        let of = std::mem::replace(of, Box::new(Expr::new(ExprKind::Nothing, e.pos)));
        e.kind = ExprKind::Part {
            of,
            name: name.to_string(),
        };
        Some((Type::Float, false))
    }

    /// `at.y: 0;` or `at.y +: 1;`: the vector's holder (a variable, a field or an item) gets
    /// a new vector with that part changed, since a vector is a value like a number.
    pub(super) fn set_part(
        &mut self,
        pos: Pos,
        target: &mut Expr,
        value: &mut Expr,
        short: Option<&'static str>,
    ) {
        let ExprKind::Part { of: holder, name } = &target.kind else {
            unreachable!("set_part() is only given a vector's part");
        };
        let s = shown(target);
        let h = shown(holder);
        if holder.ty == Type::Colour {
            self.mistakes.add(pos, colour_part_set(&h, name));
            self.expr(value, None);
            return;
        }
        let problem = self.holder_problem(holder, &s, name, "a vector", "a part");
        if let Some(problem) = problem {
            self.mistakes.add(pos, problem);
        }
        if let Some(sign) = short {
            let held = Expr {
                kind: ExprKind::Part {
                    of: Box::new(Expr {
                        kind: ExprKind::Held(h.clone()),
                        pos,
                        ty: holder.ty.clone(),
                        maybe_nothing: false,
                        name_at: pos,
                    }),
                    name: name.clone(),
                },
                pos,
                ty: Type::Float,
                maybe_nothing: false,
                name_at: pos,
            };
            let right = std::mem::replace(value, Expr::new(ExprKind::Nothing, pos));
            *value = Expr::new(
                ExprKind::Binary {
                    sign: crate::ast::short_sign(sign),
                    left: Box::new(held),
                    right: Box::new(right),
                },
                pos,
            );
        }
        self.expr(value, Some(Type::Float));
        self.not_a_range(value);
        self.fit(&Type::Float, value, &format!("`{s}`"));
    }

    /// A tool used on a vector: `at.length()`, `a.distanceTo(b)`.
    pub(super) fn vector_tool(
        &mut self,
        of: &mut Expr,
        name: &str,
        args: &mut [Expr],
        pos: Pos,
    ) -> (Type, bool) {
        let ty = of.ty.clone();
        let s = shown(of);
        // The values each tool takes (`V` for a vector of the same size, `N` for a number),
        // and what it gives back (`V` for a vector of the same size).
        let (takes, gives): (&str, Type) = match name {
            "length" | "lengthSquared" => ("", Type::Float),
            "normalized" => ("", ty.clone()),
            "distanceTo" | "distanceSquared" | "dot" | "angleTo" => ("V", Type::Float),
            "limitLength" => ("N", ty.clone()),
            "planeProjection" => ("V", ty.clone()),
            "signedAngleTo" if ty == Type::Vector3 => ("VV", Type::Float),
            "signedAngleTo" => ("V", Type::Float),
            "cross" if ty == Type::Vector3 => ("V", Type::Vector3),
            "lerp" | "moveTowards" => ("VN", ty.clone()),
            "reflect" => ("V", ty.clone()),
            "rotated" if ty == Type::Vector2 => ("N", Type::Vector2),
            "perpendicular" if ty == Type::Vector2 => ("", Type::Vector2),
            "rotated" | "perpendicular" => {
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                let message = if name == "rotated" {
                    format!(
                        "`.rotated()` turns a `Vector2` by some degrees, and `{s}` is a \
                         `Vector3`, which can turn about three ways. A `Rotation` turns a \
                         `Vector3` with `*`: `Rotation.around(Vector3.up, 90) * {s}`, or \
                         `facing * {s}` with a rotation you have."
                    )
                } else {
                    format!(
                        "`.perpendicular()` gives a `Vector2`'s direction at right angles, and \
                         `{s}` is a `Vector3`, which has many. For one at right angles to two \
                         directions, use `.cross()`: `{s}.cross(Vector3.up)`."
                    )
                };
                self.mistakes.add(pos, message);
                return (Type::Unknown, false);
            }
            "cross" => {
                self.mistakes.add(
                    pos,
                    format!(
                        "`.cross()` gives the direction at right angles to two directions, which \
                         needs three parts: use `Vector3`s. `{s}` is a `Vector2`."
                    ),
                );
                return (Type::Unknown, false);
            }
            _ => {
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                let other = match name {
                    "flattened" | "flatten" | "projectOnPlane" | "slide" => Some(format!(
                        "To lay it flat, write `{s}.planeProjection([0, 1, 0])`: on the ground, \
                         or on any surface facing the direction given."
                    )),
                    "distanceSquaredTo" | "sqrDistance" | "distanceToSquared" => Some(format!(
                        "The distance squared is `{s}.distanceSquared(other)`."
                    )),
                    "sqrMagnitude" | "lengthSq" | "magnitudeSquared" => {
                        Some(format!("The length squared is `{s}.lengthSquared()`."))
                    }
                    "clampLength" | "clampMagnitude" | "limit" => Some(format!(
                        "To keep it no longer than a length, write `{s}.limitLength(5)`."
                    )),
                    "magnitude" | "size" | "len" => Some(format!("Its length is `{s}.length()`.")),
                    _ => None,
                };
                let message = if ["x", "y", "z"].contains(&name) {
                    format!("A vector's parts are read without brackets: `{s}.{name}`.")
                } else if let Some(other) = other {
                    format!("Cas has no tool called `.{name}()` for vectors. {other}")
                } else {
                    format!(
                        "Cas has no tool called `.{name}()` for vectors. Their tools: \
                         `length`, `lengthSquared`, `normalized`, `distanceTo`, \
                         `distanceSquared`, `dot`, `cross`, `lerp`, `moveTowards`, `angleTo`, \
                         `signedAngleTo`, `reflect`, `limitLength`, `planeProjection`, and for a \
                         `Vector2`, `rotated` and `perpendicular`; their parts are `x`, `y` and \
                         `z`."
                    )
                };
                self.mistakes.add(pos, message);
                return (Type::Unknown, false);
            }
        };
        let example = match name {
            "lerp" => format!("`{s}.lerp(target, 0.5)`"),
            "moveTowards" => format!("`{s}.moveTowards(target, 2)`"),
            "rotated" => format!("`{s}.rotated(90)`"),
            "reflect" => format!("`{s}.reflect(normal)`"),
            "limitLength" => format!("`{s}.limitLength(5)`"),
            "planeProjection" => format!("`{s}.planeProjection([0, 1, 0])`"),
            "signedAngleTo" if ty == Type::Vector3 => {
                format!("`{s}.signedAngleTo(other, Vector3.up)`")
            }
            _ if takes.is_empty() => format!("`{s}.{name}()`"),
            _ => format!("`{s}.{name}(other)`"),
        };
        self.tool_values(&format!(".{name}"), takes, &ty, args, pos, &example);
        (gives, false)
    }

    /// The values given to a vector's tool, or to a tool box's: `V` a vector of type `vector`,
    /// `N` a number, `I` a whole number, `3` a `Vector3`. `name` is the tool as written
    /// without its brackets: `.length`, `Maths.sqrt`.
    fn tool_values(
        &mut self,
        name: &str,
        takes: &str,
        vector: &Type,
        args: &mut [Expr],
        pos: Pos,
        example: &str,
    ) -> bool {
        let wanted = takes.chars().count();
        if args.len() != wanted {
            let message = match wanted {
                0 => format!("`{name}()` takes no values: write {example}."),
                1 => format!("`{name}()` takes one value, as in {example}."),
                n => format!("`{name}()` takes {n} values, as in {example}."),
            };
            self.mistakes.add(pos, message);
            for arg in args.iter_mut() {
                self.expr(arg, None);
            }
            return false;
        }
        for (arg, kind) in args.iter_mut().zip(takes.chars()) {
            let want = match kind {
                'V' => vector.clone(),
                '3' => Type::Vector3,
                'I' => Type::Int,
                _ => Type::Float,
            };
            self.expr(arg, Some(want.clone()));
            self.not_a_range(arg);
            if kind == 'N' && matches!(arg.ty, Type::Int | Type::Float) {
                continue;
            }
            self.fit(&want, arg, &format!("The value in `{name}()`"));
        }
        true
    }

    /// A tool used on a rotation or a colour: `facing.forward()`.
    pub(super) fn rotation_tool(
        &mut self,
        of: &mut Expr,
        name: &str,
        args: &mut [Expr],
        pos: Pos,
    ) -> (Type, bool) {
        let s = shown(of);
        if of.ty == Type::Rotation {
            // What each tool takes (`V` another rotation, `3` a `Vector3`, `N` a number), what
            // it gives, and how it's written, for mistakes.
            let shape: Option<(&str, Type, String)> = match name {
                "forward" | "right" | "up" => Some(("", Type::Vector3, format!("`{s}.{name}()`"))),
                "lerp" => Some(("VN", Type::Rotation, format!("`{s}.lerp(other, 0.5)`"))),
                "rotateTowards" => Some((
                    "VN",
                    Type::Rotation,
                    format!("`{s}.rotateTowards(target, 90 * delta)`"),
                )),
                "angleTo" => Some(("V", Type::Float, format!("`{s}.angleTo(other)`"))),
                "inverse" => Some(("", Type::Rotation, format!("`{s}.inverse()`"))),
                _ => None,
            };
            if let Some((takes, gives, example)) = shape {
                self.tool_values(
                    &format!(".{name}"),
                    takes,
                    &Type::Rotation,
                    args,
                    pos,
                    &example,
                );
                return (gives, false);
            }
        }
        if of.ty == Type::Colour && (name == "lerp" || name == "withAlpha") {
            let (takes, example) = if name == "lerp" {
                ("VN", format!("`{s}.lerp(other, 0.5)`"))
            } else {
                ("N", format!("`{s}.withAlpha(0.5)`"))
            };
            self.tool_values(
                &format!(".{name}"),
                takes,
                &Type::Colour,
                args,
                pos,
                &example,
            );
            return (Type::Colour, false);
        }
        for arg in args.iter_mut() {
            self.expr(arg, None);
        }
        let message = if of.ty == Type::Rotation && matches!(name, "turn" | "rotate") {
            format!(
                "A rotation turns a direction with `*`, the rotation first: `{s} * direction`, \
                 as in `{s} * Vector3.forward`."
            )
        } else if of.ty == Type::Rotation && matches!(name, "then" | "combine" | "multiply") {
            format!(
                "One turn after another is written with `*`: `{s} * spin` is turned by `{s}`, \
                 then by `spin`."
            )
        } else if of.ty == Type::Rotation && name == "moveTowards" {
            format!(
                "A rotation turns towards another with `rotateTowards`: \
                 `{s}.rotateTowards(target, 90 * delta)` turns at most 90 degrees a second."
            )
        } else if of.ty == Type::Rotation {
            format!(
                "Cas has no tool called `.{name}()` for rotations. A rotation has `forward`, \
                 `right` and `up` (the directions it turns those to), `lerp`, `rotateTowards`, \
                 `angleTo` and `inverse`; one turn after another is `tilt * spin`, and a \
                 direction turned is `{s} * direction`: `{s}.forward()`."
            )
        } else {
            format!(
                "Cas has no tool called `.{name}()` for colours. A colour has `.lerp(other, t)`, \
                 a colour between two, and `.withAlpha(a)`, the same colour as see-through as \
                 `a` says: `{s}.withAlpha(0.5)`. Its parts `r`, `g`, `b` and `a` are read \
                 without brackets."
            )
        };
        self.mistakes.add(pos, message);
        (Type::Unknown, false)
    }

    /// A tool from a tool box: `Maths.sqrt(16)`, `Random.int(1, 6)`, `Grid.filled(20, 10, 0)`,
    /// `Rotation.lookAt(at, target)`.
    pub(super) fn library_call(
        &mut self,
        e: &mut Expr,
        lib: &'static str,
        expect: Option<Type>,
        as_value: bool,
    ) -> (Type, bool) {
        let pos = e.pos;
        let ExprKind::Tool { name, args, .. } = &mut e.kind else {
            unreachable!("library_call() is only given tools");
        };
        let name = name.clone();
        if let Some((arg_name, at)) = args.iter().find_map(|a| a.name.clone()) {
            self.mistakes.add(
                at,
                format!("`{lib}.{name}()` doesn't take named values: leave out `{arg_name}:`."),
            );
            for arg in args.iter_mut() {
                self.expr(&mut arg.value, None);
            }
            return (Type::Unknown, false);
        }
        let mut values: Vec<Expr> = args.iter().map(|a| a.value.clone()).collect();
        let result = if (lib, name.as_str()) == ("Random", "seed") {
            self.random_seed(&mut values, pos, as_value)
        } else {
            self.library_tool(lib, &name, &mut values, pos, expect)
        };
        for (arg, checked) in args.iter_mut().zip(values) {
            *arg = Arg {
                name: None,
                written_name: arg.written_name.take(),
                value: checked,
            };
        }
        result
    }

    /// `Random.seed(42);`: random numbers repeat from there on. It gives nothing back.
    fn random_seed(&mut self, args: &mut [Expr], pos: Pos, as_value: bool) -> (Type, bool) {
        let example = "`Random.seed(42);`".to_string();
        self.tool_values("Random.seed", "I", &Type::Vector3, args, pos, &example);
        if as_value {
            self.mistakes.add(
                pos,
                "`Random.seed( … )` gives nothing back, so it can't be used as a value: write it \
                 on a line of its own, like `Random.seed(42);`.",
            );
        }
        (Type::Unknown, false)
    }

    pub(super) fn library_tool(
        &mut self,
        lib: &'static str,
        name: &str,
        args: &mut [Expr],
        pos: Pos,
        expect: Option<Type>,
    ) -> (Type, bool) {
        let call = format!("{lib}.{name}");
        // Numbers in, and a number out: an `int` when every value is an `int`.
        let maths = |takes: &'static str, whole_if_all_int: bool, gives: Type| {
            (takes, whole_if_all_int, gives)
        };
        if (lib, name) == ("Maths", "snap") {
            return self.numbers_or_vectors(name, args, pos);
        }
        let shape = match (lib, name) {
            ("Maths", "sqrt") => Some(maths("N", false, Type::Float)),
            ("Maths", "pow") => Some(maths("NN", true, Type::Float)),
            ("Maths", "min" | "max") => Some(maths("NN", true, Type::Float)),
            ("Maths", "abs") => Some(maths("N", true, Type::Float)),
            ("Maths", "sign") => Some(maths("N", false, Type::Int)),
            ("Maths", "clamp") => Some(maths("NNN", true, Type::Float)),
            ("Maths", "lerp") => Some(maths("NNN", false, Type::Float)),
            ("Maths", "inverseLerp") => Some(maths("NNN", false, Type::Float)),
            ("Maths", "remap") => Some(maths("NNNNN", false, Type::Float)),
            // One, two or three numbers: smooth noise along a line, across a plane, or through
            // a space.
            ("Maths", "noise") if (1..=3).contains(&args.len()) => {
                Some(maths(&"NNN"[..args.len()], false, Type::Float))
            }
            ("Maths", "moveTowards") => Some(maths("NNN", true, Type::Float)),
            ("Maths", "wrap") => Some(maths("II", false, Type::Int)),
            ("Maths", "sin" | "cos") => Some(maths("N", false, Type::Float)),
            ("Maths", "atan2") => Some(maths("NN", false, Type::Float)),
            ("Maths", "smoothStep") => Some(maths("NNN", false, Type::Float)),
            ("Maths", "deltaAngle") => Some(maths("NN", false, Type::Float)),
            ("Maths", "moveTowardsAngle" | "lerpAngle") => Some(maths("NNN", false, Type::Float)),
            ("Random", "range") => Some(maths("NN", false, Type::Float)),
            ("Random", "insideCircle") => Some(maths("", false, Type::Vector2)),
            ("Random", "insideSphere") => Some(maths("", false, Type::Vector3)),
            ("Colour" | "Color", "fromHSV") => Some(maths("NNN", false, Type::Colour)),
            ("Ease", _) if crate::parser::EASES.contains(&name) => {
                Some(maths("N", false, Type::Float))
            }
            ("Random", "int") => Some(maths("II", false, Type::Int)),
            ("Random", "float") => Some(maths("", false, Type::Float)),
            ("Random", "chance") => Some(maths("N", false, Type::Bool)),
            ("Random", "direction") => Some(maths("", false, Type::Vector3)),
            ("Rotation", "lookAt") if args.len() == 3 => Some(maths("333", false, Type::Rotation)),
            ("Rotation", "lookAt") => Some(maths("33", false, Type::Rotation)),
            ("Rotation", "around") => Some(maths("3N", false, Type::Rotation)),
            ("Rotation", "between") => Some(maths("33", false, Type::Rotation)),
            ("Maths", "tan" | "asin" | "acos" | "atan" | "exp") => {
                Some(maths("N", false, Type::Float))
            }
            ("Maths", "log") if args.len() == 2 => Some(maths("NN", false, Type::Float)),
            ("Maths", "log") => Some(maths("N", false, Type::Float)),
            _ => None,
        };
        if let Some((takes, whole_if_all_int, gives)) = shape {
            let example = library_example(lib, name);
            let ok = self.tool_values(&call, takes, &Type::Vector3, args, pos, &example);
            let all_int = args.iter().all(|a| a.ty == Type::Int);
            if ok && whole_if_all_int && all_int {
                return (Type::Int, false);
            }
            return (gives, false);
        }
        match (lib, name) {
            ("Maths", "bezier") => self.bezier(args, pos),
            ("Maths", "noise") => {
                self.mistakes.add(
                    pos,
                    "`Maths.noise()` takes one, two or three numbers: where along a line \
                     (`Maths.noise(x)`), across a plane (`Maths.noise(x, y)`) or through a space \
                     (`Maths.noise(x, y, z)`).",
                );
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                (Type::Unknown, false)
            }
            ("Random", "weighted") => self.random_weighted(args, pos),
            ("Random", "pick") => {
                if args.len() != 1 {
                    self.mistakes.add(
                        pos,
                        "`Random.pick()` takes one array, and picks one of its items: \
                         `Random.pick(loot)`.",
                    );
                    for arg in args.iter_mut() {
                        self.expr(arg, None);
                    }
                    return (Type::Unknown, true);
                }
                self.expr(&mut args[0], None);
                self.not_a_range(&args[0]);
                match &args[0].ty {
                    Type::Array(item) => ((**item).clone(), true),
                    Type::Unknown => (Type::Unknown, true),
                    other => {
                        self.mistakes.add(
                            args[0].pos,
                            format!(
                                "`Random.pick()` picks one item from an array, and `{}` is {}. \
                                 Give it an array, like `Random.pick(loot)`.",
                                shown(&args[0]),
                                other.plain()
                            ),
                        );
                        (Type::Unknown, true)
                    }
                }
            }
            ("Grid", "filled") => {
                let example = "`Grid(int) tiles: Grid.filled(20, 10, 0);`";
                if args.len() != 3 {
                    self.mistakes.add(
                        pos,
                        format!(
                            "`Grid.filled()` takes the grid's width, its height and the value \
                             every square starts with: {example}"
                        ),
                    );
                    for arg in args.iter_mut() {
                        self.expr(arg, None);
                    }
                    return (Type::Unknown, false);
                }
                for (size, what) in args.iter_mut().zip(["A grid's width", "A grid's height"]) {
                    self.expr(size, Some(Type::Int));
                    self.not_a_range(size);
                    self.fit(&Type::Int, size, what);
                }
                let item = match expect {
                    Some(Type::Grid(item)) if *item != Type::Unknown => Some((*item).clone()),
                    _ => None,
                };
                let start = &mut args[2];
                self.expr(start, item.clone());
                self.not_a_range(start);
                let item = match item {
                    Some(item) => {
                        self.fit(&item, start, "What every square starts with");
                        item
                    }
                    None if start.ty == Type::Nothing => {
                        self.mistakes.add(
                            start.pos,
                            format!(
                                "`Grid.filled()` with `nothing` in every square needs to know \
                                 what its squares will hold: make a variable with its type, like \
                                 {example}."
                            ),
                        );
                        Type::Unknown
                    }
                    None if start.ty == Type::Any => {
                        self.mistakes.add(
                            start.pos,
                            format!(
                                "`{}` could be of any type, so the grid can't know what its \
                                 squares hold. Make a variable with its type, like {example}.",
                                shown(start)
                            ),
                        );
                        Type::Unknown
                    }
                    None => start.ty.clone(),
                };
                (Type::Grid(Rc::new(item)), false)
            }
            _ => {
                for arg in args.iter_mut() {
                    self.expr(arg, None);
                }
                let holds = library_holds(lib);
                let message = if is_library_value(lib, name) {
                    format!("`{lib}.{name}` is a value, used without brackets: `{lib}.{name}`.")
                } else if matches!(lib, "Vector2" | "Vector3") {
                    format!("`{lib}` has no tools: it has {holds}.")
                } else if lib == "Ease" {
                    let close = crate::parser::EASES
                        .iter()
                        .find(|e| e.eq_ignore_ascii_case(name));
                    match close {
                        Some(close) => format!(
                            "There's no `Ease.{name}`. Capitals matter in names: write \
                             `Ease.{close}`."
                        ),
                        None => format!("There's no `Ease.{name}`. `Ease` has {holds}."),
                    }
                } else {
                    format!("`{lib}` has no tool called `{name}`. It holds {holds}.")
                };
                self.mistakes.add(pos, message);
                (Type::Unknown, false)
            }
        }
    }

    /// `Maths.pi`, `Vector3.up`: a ready-made value from a tool box.
    pub(super) fn library_value(
        &mut self,
        e: &mut Expr,
        lib: &'static str,
        name: &str,
        name_pos: Pos,
    ) -> (Type, bool) {
        let ty = match (lib, name) {
            ("Maths", "pi" | "infinity") => Type::Float,
            ("Vector3", _) if is_library_value(lib, name) => Type::Vector3,
            ("Vector2", _) if is_library_value(lib, name) => Type::Vector2,
            ("Ease", _) if crate::parser::EASES.contains(&name) => {
                self.mistakes.add(
                    name_pos,
                    format!(
                        "`Ease.{name}` says how a tween slides, after `ease`: `tween hp: 0 over 2 \
                         ease Ease.{name};`. As a tool, it takes how far through, from 0 to 1, \
                         and gives how far along: `Ease.{name}(0.5)`."
                    ),
                );
                return (Type::Unknown, false);
            }
            _ => {
                let holds = library_holds(lib);
                let message = if holds.contains(&format!("`{name}`")) {
                    format!(
                        "`{lib}.{name}` is a tool, used with brackets: {}.",
                        library_example(lib, name)
                    )
                } else if matches!(lib, "Vector2" | "Vector3") {
                    format!("`{lib}` has no `{name}`: it has {holds}.")
                } else {
                    format!("`{lib}` has no `{name}`. It holds {holds}.")
                };
                self.mistakes.add(name_pos, message);
                return (Type::Unknown, false);
            }
        };
        e.kind = ExprKind::LibValue {
            lib,
            name: name.to_string(),
        };
        (ty, false)
    }
}

impl Checker<'_> {
    /// `Random.weighted(["sword": 1, "apple": 5])`: one of the array's keys, each as likely as
    /// its number says. The numbers can't be below 0; one written out below 0 is a mistake.
    fn random_weighted(&mut self, args: &mut [Expr], pos: Pos) -> (Type, bool) {
        let example = "`Random.weighted([\"sword\": 1, \"apple\": 5])`";
        if args.len() != 1 {
            self.mistakes.add(
                pos,
                format!(
                    "`Random.weighted()` takes one array of numbers, and picks one of its keys, \
                     as likely as its number says: {example}."
                ),
            );
            for arg in args.iter_mut() {
                self.expr(arg, None);
            }
            return (Type::Key, true);
        }
        let numbers = Type::Array(Rc::new(Type::Float));
        let wanted = match &args[0].kind {
            ExprKind::List(_) => Some(numbers),
            _ => None,
        };
        self.expr(&mut args[0], wanted);
        self.not_a_range(&args[0]);
        let s = shown(&args[0]);
        match &args[0].ty {
            Type::Array(item) if matches!(**item, Type::Int | Type::Float) => {
                if let Some(at) = written_below_zero(&args[0]) {
                    self.mistakes.add(
                        at,
                        format!(
                            "`Random.weighted()` picks each key as likely as its number says, \
                             and a number below 0 can't say that. Give each a number of 0 or \
                             more (0 is never picked): {example}."
                        ),
                    );
                }
            }
            Type::Unknown => {}
            other => {
                let what = match other {
                    Type::Array(_) => format!("an `{}`", other.word()),
                    _ => other.plain(),
                };
                self.mistakes.add(
                    args[0].pos,
                    format!(
                        "`Random.weighted()` picks one key from an array of numbers, each as \
                         likely as its number says, and `{s}` is {what}. Give it an \
                         `Array(int)` or `Array(float)`: {example}."
                    ),
                );
            }
        }
        (Type::Key, true)
    }
}

/// Where a number written out below 0 is, in an array written out.
fn written_below_zero(array: &Expr) -> Option<Pos> {
    let below = |e: &Expr| match &e.kind {
        ExprKind::Unary { sign: "-", value } => {
            matches!(value.kind, ExprKind::Int(_) | ExprKind::Float(_)) && !is_zero(value)
        }
        _ => false,
    };
    match &array.kind {
        ExprKind::List(items) => items.iter().find(|i| below(&i.value)).map(|i| i.value.pos),
        _ => None,
    }
}

/// "A `Vector2`" or "A `Vector3`".
fn a_vector(ty: &Type) -> String {
    format!("A `{}`", ty.word())
}

/// How a tool from a tool box is used, for mistakes.
fn library_example(lib: &str, name: &str) -> String {
    let example = match (lib, name) {
        ("Maths", "sqrt") => "Maths.sqrt(16)",
        ("Maths", "pow") => "Maths.pow(2, 3)",
        ("Maths", "abs") => "Maths.abs(-3)",
        ("Maths", "sign") => "Maths.sign(-3)",
        ("Maths", "min") => "Maths.min(a, b)",
        ("Maths", "max") => "Maths.max(a, b)",
        ("Maths", "clamp") => "Maths.clamp(x, 0, 10)",
        ("Maths", "lerp") => "Maths.lerp(a, b, 0.5)",
        ("Maths", "inverseLerp") => "Maths.inverseLerp(0, 100, hp)",
        ("Maths", "remap") => "Maths.remap(hp, 0, 100, 0, 1)",
        ("Maths", "noise") => "Maths.noise(x, y)",
        ("Random", "weighted") => "Random.weighted([\"sword\": 1, \"apple\": 5])",
        ("Maths", "moveTowards") => "Maths.moveTowards(now, target, 2)",
        ("Maths", "wrap") => "Maths.wrap(i, 5)",
        ("Maths", "sin") => "Maths.sin(30)",
        ("Maths", "cos") => "Maths.cos(60)",
        ("Maths", "atan2") => "Maths.atan2(y, x)",
        ("Random", "int") => "Random.int(1, 6)",
        ("Random", "float") => "Random.float()",
        ("Random", "chance") => "Random.chance(0.25)",
        ("Random", "pick") => "Random.pick(loot)",
        ("Random", "direction") => "Random.direction()",
        ("Random", "seed") => "Random.seed(42)",
        ("Rotation", "lookAt") => "Rotation.lookAt(at, target)",
        ("Rotation", "around") => "Rotation.around(Vector3.up, 90)",
        ("Rotation", "between") => "Rotation.between(Vector3.forward, heading)",
        ("Maths", "tan") => "Maths.tan(45)",
        ("Maths", "asin") => "Maths.asin(0.5)",
        ("Maths", "acos") => "Maths.acos(0.5)",
        ("Maths", "atan") => "Maths.atan(1)",
        ("Maths", "log") => "Maths.log(x)",
        ("Maths", "exp") => "Maths.exp(x)",
        ("Maths", "snap") => "Maths.snap(x, 0.5)",
        ("Grid", "filled") => "Grid.filled(20, 10, 0)",
        ("Maths", "smoothStep") => "Maths.smoothStep(0, 10, x)",
        ("Maths", "deltaAngle") => "Maths.deltaAngle(facing, target)",
        ("Maths", "moveTowardsAngle") => "Maths.moveTowardsAngle(facing, target, 90 * delta)",
        ("Maths", "lerpAngle") => "Maths.lerpAngle(a, b, 0.5)",
        ("Maths", "bezier") => "Maths.bezier(start, bend, end, t)",
        ("Random", "range") => "Random.range(2.5, 7.5)",
        ("Random", "insideCircle") => "Random.insideCircle()",
        ("Random", "insideSphere") => "Random.insideSphere()",
        ("Colour" | "Color", "fromHSV") => "Colour.fromHSV(120, 1, 1)",
        ("Ease", _) => return format!("`Ease.{name}(0.5)`"),
        _ => return format!("`{lib}.{name}( … )`"),
    };
    format!("`{example}`")
}

/// Whether `Lib.name` is a ready-made value, used without brackets: `Maths.pi`, `Vector3.up`.
pub(super) fn is_library_value(lib: &str, name: &str) -> bool {
    matches!(
        (lib, name),
        ("Maths", "pi" | "infinity")
            | (
                "Vector3",
                "up" | "down" | "left" | "right" | "forward" | "back"
            )
            | ("Vector2", "up" | "down" | "left" | "right")
    )
}

/// The mistake for setting one of a colour's parts: they're read, not set one by one.
fn colour_part_set(colour: &str, part: &str) -> String {
    if part == "a" {
        format!(
            "A colour's parts can be read but not set one by one. To change how see-through it \
             is, give it the same colour with a new `a`: `{colour}: {colour}.withAlpha(0.5);`."
        )
    } else {
        format!(
            "A colour's parts can be read but not set one by one. Give it a whole new colour: \
             `{colour}: [{colour}.r, 0.5, {colour}.b];`."
        )
    }
}

impl Checker<'_> {
    /// `Maths.bezier(start, bend, end, t)` or with two bends, `Maths.bezier(start, bendA,
    /// bendB, end, t)`: numbers or vectors, all of one kind, and how far along as a number.
    fn bezier(&mut self, args: &mut [Expr], pos: Pos) -> (Type, bool) {
        let example = "`Maths.bezier(start, bend, end, t)`, or with two bends, \
                       `Maths.bezier(start, bendA, bendB, end, t)`";
        if args.len() != 4 && args.len() != 5 {
            self.mistakes.add(
                pos,
                format!(
                    "`Maths.bezier()` takes the start, one or two bends, the end, and how far \
                     along from 0 to 1: {example}."
                ),
            );
            for arg in args.iter_mut() {
                self.expr(arg, None);
            }
            return (Type::Unknown, false);
        }
        self.expr(&mut args[0], None);
        self.not_a_range(&args[0]);
        let kind = args[0].ty.clone();
        let points = args.len() - 1;
        let gives = match &kind {
            Type::Int | Type::Float => Type::Float,
            Type::Vector2 | Type::Vector3 | Type::Unknown => kind.clone(),
            other => {
                self.mistakes.add(
                    args[0].pos,
                    format!(
                        "`Maths.bezier()` bends a path between numbers or vectors, and `{}` is \
                         {}. Give it numbers or vectors: {example}.",
                        shown(&args[0]),
                        other.plain()
                    ),
                );
                for arg in args[1..].iter_mut() {
                    self.expr(arg, None);
                }
                return (Type::Unknown, false);
            }
        };
        for (i, arg) in args.iter_mut().enumerate().skip(1) {
            let want = if i == points || !kind.is_vector() {
                Type::Float
            } else {
                kind.clone()
            };
            self.expr(arg, Some(want.clone()));
            self.not_a_range(arg);
            if want == Type::Float && matches!(arg.ty, Type::Int | Type::Float) {
                continue;
            }
            self.fit(&want, arg, "The value in `Maths.bezier()`");
        }
        (gives, false)
    }
}

impl Checker<'_> {
    /// `Maths.snap(x, step)`: a number, or a vector, each part on its own, rounded to the
    /// nearest step, which is a number. Between two `int`s, an `int`.
    fn numbers_or_vectors(&mut self, name: &str, args: &mut [Expr], pos: Pos) -> (Type, bool) {
        let example = "`Maths.snap(x, 0.5)`, or for a vector, `Maths.snap(at, 0.5)`";
        let call = format!("Maths.{name}");
        if args.len() != 2 {
            self.mistakes
                .add(pos, format!("`{call}()` takes two values: {example}."));
            for arg in args.iter_mut() {
                self.expr(arg, None);
            }
            return (Type::Unknown, false);
        }
        self.expr(&mut args[0], None);
        self.not_a_range(&args[0]);
        let first = args[0].ty.clone();
        if !first.is_vector() && !matches!(first, Type::Int | Type::Float | Type::Unknown) {
            self.mistakes.add(
                args[0].pos,
                format!(
                    "`{call}()` works on numbers and vectors, and `{}` is {}: {example}.",
                    shown(&args[0]),
                    first.plain()
                ),
            );
            self.expr(&mut args[1], None);
            return (Type::Unknown, false);
        }
        if !first.is_vector() {
            self.fit(
                &Type::Float,
                &mut args[0],
                &format!("The value in `{call}()`"),
            );
        }
        self.expr(&mut args[1], Some(Type::Float));
        self.not_a_range(&args[1]);
        if args[1].ty.is_vector() {
            self.mistakes.add(
                args[1].pos,
                format!(
                    "`{call}()` rounds to a step that's a number, and `{}` is {}: the same step \
                     goes for every part of a vector, as in {example}.",
                    shown(&args[1]),
                    args[1].ty.plain()
                ),
            );
            return (Type::Unknown, false);
        }
        if !matches!(args[1].ty, Type::Int | Type::Float) {
            self.fit(
                &Type::Float,
                &mut args[1],
                &format!("The value in `{call}()`"),
            );
        }
        if first.is_vector() {
            return (first, false);
        }
        if args[0].ty == Type::Int && args[1].ty == Type::Int {
            return (Type::Int, false);
        }
        (Type::Float, false)
    }
}

impl Checker<'_> {
    /// `tilt * spin`, one turn after another (turned by `tilt`, then by `spin`), and
    /// `facing * v`, a `Vector3` turned (0.38). Any other sign or value with a rotation is a
    /// mistake showing what's meant.
    pub(super) fn rotation_maths(&mut self, sign: &str, left: &Expr, right: &Expr) -> (Type, bool) {
        let (l, r) = (shown(left), shown(right));
        let message =
            match (&left.ty, &right.ty) {
                (Type::Rotation, Type::Array(_)) if matches!(right.kind, ExprKind::List(_)) => {
                    let r = match &right.kind {
                        ExprKind::List(items) => {
                            let parts: Vec<String> =
                                items.iter().map(|i| shown(&i.value)).collect();
                            format!("[{}]", parts.join(", "))
                        }
                        _ => r,
                    };
                    format!(
                        "`{l} * {r}` could turn a direction or add a turn, and `{r}` doesn't say \
                         which. Put it in a variable first: `Vector3 ahead: {r};` then \
                         `{l} * ahead`, or `Rotation turn: {r};` then `{l} * turn`."
                    )
                }
                (Type::Rotation, Type::Rotation) if sign == "*" => return (Type::Rotation, false),
                (Type::Rotation, Type::Vector3) if sign == "*" => return (Type::Vector3, false),
                (Type::Unknown, _) | (_, Type::Unknown) => return (Type::Unknown, false),
                (Type::Rotation, Type::Rotation) => format!(
                    "Rotations are put together with `*`, one turn after another: `{l} * {r}` is \
                 turned by `{l}`, then by `{r}`. To undo a turn, use `{r}.inverse()`: \
                 `{l} * {r}.inverse()`."
                ),
                (Type::Vector3, Type::Rotation) if sign == "*" => {
                    format!("A rotation turns a direction when it's written first: `{r} * {l}`.")
                }
                (Type::Vector2, _) | (_, Type::Vector2) => {
                    let v = if left.ty == Type::Vector2 { &l } else { &r };
                    format!(
                    "A `Rotation` turns `Vector3`s, and `{v}` is a `Vector2`, which turns with \
                     `.rotated(degrees)`: `{v}.rotated(90)`."
                )
                }
                (Type::Rotation, Type::Int | Type::Float)
                | (Type::Int | Type::Float, Type::Rotation) => {
                    let rot = if left.ty == Type::Rotation { &l } else { &r };
                    format!(
                    "A rotation can't be {} by a number. To turn part of the way, slide towards \
                     it from no turn: `Rotation none: [0, 0, 0];` then `none.lerp({rot}, 0.5)` \
                     turns half as far.",
                    if sign == "*" { "multiplied" } else { "used with a number in maths" }
                )
                }
                (a, b) => {
                    let (other, ty) = if *a == Type::Rotation {
                        (&r, b)
                    } else {
                        (&l, a)
                    };
                    format!(
                    "A rotation goes with `*` only: `tilt * spin` (one turn after another) and \
                     `facing * direction` (a `Vector3` turned), and `{other}` is {}.",
                    ty.plain()
                )
                }
            };
        self.mistakes.add(left.pos, message);
        (Type::Unknown, false)
    }
}
