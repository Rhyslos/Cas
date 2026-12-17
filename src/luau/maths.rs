//! Writing game maths as Luau: vectors, their parts and tools, rotations, colours, and the
//! tool boxes `Maths`, `Random`, `Rotation`, `Grid` and `Vector3`. The helpers are in
//! `maths.luau`.

use super::values::links;
use super::{luau_text, Writer};
use crate::ast::{shown, Arg, Expr, ExprKind, Type};

impl Writer {
    /// The values given to a tool, each checked not to be `nothing`.
    fn tool_args(&mut self, tool: &str, args: &[Arg]) -> Vec<String> {
        args.iter()
            .map(|a| {
                let message = format!("{} is nothing, so {tool} can't use it.", shown(&a.value));
                self.checked(&a.value, &message)
            })
            .collect()
    }

    /// A tool used on a vector or a rotation: `at.length()`, `facing.forward()`.
    pub(super) fn vector_tool(&mut self, of: &Expr, name: &str, args: &[Arg]) -> String {
        let message = format!("{} is nothing, so {name}() can't be used on it.", shown(of));
        let v = self.checked(of, &message);
        let values = self.tool_args(&format!("{name}()"), args);
        // The vectors' names as written, for a message when one holds nothing in a part (0.32).
        let mut names = Vec::new();
        if of.ty.is_vector() {
            names.push(luau_text(&shown(of)));
            if let Some(other) = args.first().filter(|a| a.value.ty.is_vector()) {
                names.push(luau_text(&shown(&other.value)));
            }
        }
        let sized = match name {
            "length" => Some("length"),
            "lengthSquared" => Some("lengthsq"),
            "normalized" => Some("normalized"),
            "distanceTo" => Some("distance"),
            "distanceSquared" => Some("distsq"),
            "dot" => Some("dot"),
            "lerp" if of.ty.is_vector() => Some("lerp"),
            _ => None,
        };
        if let Some(size) = sized.and_then(|tool| sized_helper(&of.ty, tool)) {
            let mut all = vec![v];
            all.extend(values);
            all.extend(names);
            return format!("{size}({})", all.join(", "));
        }
        if of.ty == Type::Rotation {
            let helper = match name {
                "forward" => "V.forward",
                "right" => "V.right",
                "up" => "V.up",
                "lerp" => "V.rot_lerp",
                "rotateTowards" => "V.rot_move",
                "angleTo" => "V.rot_angle",
                "inverse" => "V.rot_inverse",
                _ => unreachable!("the checker lets only known tools through"),
            };
            let mut all = vec![v];
            all.extend(values);
            return format!("{helper}({})", all.join(", "));
        }
        if name == "signedAngleTo" {
            // The axis (nil for a `Vector2`) comes before the vectors' names.
            let mut all = vec![v];
            all.extend(values);
            if all.len() == 2 {
                all.push("nil".to_string());
            }
            all.extend(names);
            if let Some(axis) = args.get(1) {
                all.push(luau_text(&shown(&axis.value)));
            }
            return format!("V.signed_angle({})", all.join(", "));
        }
        let helper = match name {
            "length" => "V.length",
            "lengthSquared" => "V.lengthsq",
            "distanceSquared" => "V.distsq",
            "limitLength" => "V.limit_length",
            "planeProjection" => "V.plane_projection",
            "normalized" => "V.normalized",
            "distanceTo" => "V.distance",
            "dot" => "V.dot",
            "cross" => "V.cross",
            "lerp" if of.ty == Type::Colour => "V.colour_lerp",
            "lerp" => "V.vlerp",
            "moveTowards" => "V.vmove",
            "angleTo" => "V.angle",
            "forward" => "V.forward",
            "reflect" => "V.reflect",
            "rotated" => "V.rotated",
            "perpendicular" => "V.perpendicular",
            "withAlpha" => "V.with_alpha",
            _ => unreachable!("the checker lets only known tools through"),
        };
        let mut all = vec![v];
        all.extend(values);
        if helper != "V.colour_lerp" && helper != "V.forward" && helper != "V.with_alpha" {
            all.extend(names);
        }
        format!("{helper}({})", all.join(", "))
    }

    /// A tool from a tool box: `Maths.sqrt(16)`, `Random.int(1, 6)`.
    pub(super) fn library_tool(&mut self, e: &Expr, lib: &str, name: &str, args: &[Arg]) -> String {
        let call = format!("{lib}.{name}()");
        let v = self.tool_args(&call, args);
        let s = args.first().map(|a| shown(&a.value)).unwrap_or_default();
        match (lib, name) {
            ("Maths", "sqrt") => {
                let message = format!(
                    "{s} is below 0, and Maths.sqrt() has no answer for a number below 0. Ask \
                     first: `is {s} >= 0? then {{ … }}`, or use `Maths.sqrt(Maths.abs({s}))`."
                );
                format!("V.sqrt({}, {})", v[0], luau_text(&message))
            }
            ("Maths", "pow") if e.ty == Type::Int => format!("V.ipow({}, {})", v[0], v[1]),
            ("Maths", "pow") => format!("V.fpow({}, {})", v[0], v[1]),
            ("Maths", "abs") => format!("math.abs({})", v[0]),
            ("Maths", "sign") => format!("math.sign({})", v[0]),
            ("Maths", "snap") if args[0].value.ty.is_vector() => {
                let helper = "V.vsnap";
                let mut all = v;
                all.extend(
                    args.iter()
                        .filter(|a| a.value.ty.is_vector())
                        .map(|a| luau_text(&shown(&a.value))),
                );
                format!("{helper}({})", all.join(", "))
            }
            ("Maths", "min") => format!("math.min({}, {})", v[0], v[1]),
            ("Maths", "max") => format!("math.max({}, {})", v[0], v[1]),
            ("Maths", "snap") => format!("V.snap({}, {})", v[0], v[1]),
            ("Maths", "tan") => format!("V.tan({})", v[0]),
            ("Maths", "asin") => format!("V.asin({})", v[0]),
            ("Maths", "acos") => format!("V.acos({})", v[0]),
            ("Maths", "atan") => format!("V.atan({})", v[0]),
            ("Maths", "exp") => format!("V.exp({})", v[0]),
            ("Maths", "log") => format!("V.log({})", v.join(", ")),
            ("Maths", "clamp") => format!("V.clamp({})", v.join(", ")),
            ("Maths", "lerp") => format!("V.lerp({})", v.join(", ")),
            ("Maths", "inverseLerp") => format!("V.inverse_lerp({})", v.join(", ")),
            ("Maths", "remap") => format!("V.remap({})", v.join(", ")),
            ("Maths", "noise") => format!("V.noise({})", v.join(", ")),
            ("Maths", "moveTowards") => format!("V.move_towards({})", v.join(", ")),
            ("Maths", "wrap") => format!("V.wrap({}, {})", v[0], v[1]),
            ("Maths", "sin") => format!("V.sin({})", v[0]),
            ("Maths", "cos") => format!("V.cos({})", v[0]),
            ("Maths", "atan2") => format!("V.atan2({}, {})", v[0], v[1]),
            ("Maths", "smoothStep") => format!("V.smooth_step({})", v.join(", ")),
            ("Maths", "deltaAngle") => format!("V.delta_angle({}, {})", v[0], v[1]),
            ("Maths", "moveTowardsAngle") => format!("V.move_towards_angle({})", v.join(", ")),
            ("Maths", "lerpAngle") => format!("V.lerp_angle({})", v.join(", ")),
            ("Maths", "bezier") => {
                // With nothing for `e` when there are four values, so the vectors' names follow.
                let mut all = v;
                if all.len() == 4 {
                    all.push("nil".to_string());
                }
                if args[0].value.ty.is_vector() {
                    all.extend(
                        args.iter()
                            .filter(|a| a.value.ty.is_vector())
                            .map(|a| luau_text(&shown(&a.value))),
                    );
                }
                format!("V.bezier({})", all.join(", "))
            }
            ("Random", "range") => format!("V.random_range(nil, {}, {})", v[0], v[1]),
            ("Random", "insideCircle") => "V.inside_circle(nil)".to_string(),
            ("Random", "insideSphere") => "V.inside_sphere(nil)".to_string(),
            ("Colour" | "Color", "fromHSV") => format!("V.from_hsv({})", v.join(", ")),
            ("Ease", _) => format!("V.ease({}, {})", luau_text(name), v[0]),
            ("Random", "int") => format!("V.random_int({}, {})", v[0], v[1]),
            ("Random", "float") => "V.random_float()".to_string(),
            ("Random", "chance") => format!("V.chance({})", v[0]),
            ("Random", "pick") => format!("V.pick({})", v[0]),
            ("Random", "weighted") => format!("V.weighted({})", v[0]),
            ("Random", "direction") => "V.direction()".to_string(),
            ("Random", "seed") => format!("V.seed({})", v[0]),
            ("Rotation", "lookAt") if args.len() == 3 => format!(
                "V.look_at_up({}, {}, {}, {}, {}, {})",
                v[0],
                v[1],
                v[2],
                luau_text(&shown(&args[0].value)),
                luau_text(&shown(&args[1].value)),
                luau_text(&shown(&args[2].value))
            ),
            ("Rotation", "around") => format!(
                "V.rot_around({}, {}, {})",
                v[0],
                v[1],
                luau_text(&shown(&args[0].value))
            ),
            ("Rotation", "between") => format!(
                "V.rot_from_to({}, {}, {}, {})",
                v[0],
                v[1],
                luau_text(&shown(&args[0].value)),
                luau_text(&shown(&args[1].value))
            ),
            ("Rotation", "lookAt") => format!(
                "V.look_at({}, {}, {}, {})",
                v[0],
                v[1],
                luau_text(&shown(&args[0].value)),
                luau_text(&shown(&args[1].value))
            ),
            ("Grid", "filled") => {
                let tag = match &e.ty {
                    Type::Grid(item) => item.tag(),
                    _ => "any".to_string(),
                };
                // The start value may be nothing: every square then holds nothing.
                let start = self.value(&args[2].value);
                format!("V.grid({}, {}, {start}, {})", v[0], v[1], luau_text(&tag))
            }
            _ => unreachable!("the checker lets only known tools through"),
        }
    }

    /// A tool on a game's own generator: `dice.int(1, 6)`, `dice.pick(loot)`. Each is
    /// `Random`'s, given the generator.
    pub(super) fn own_random_tool(&mut self, of: &Expr, name: &str, args: &[Arg]) -> String {
        let message = format!(
            "{} is nothing, so {name}() can't be used on it. Give it a generator first, like \
             `Random dice: 42;`.",
            shown(of)
        );
        let g = self.checked(of, &message);
        let v = self.tool_args(&format!("{name}()"), args);
        let tool = luau_text(&format!("{}.{name}", shown(of)));
        match name {
            "int" => format!("V.random_int({}, {}, {g}, {tool})", v[0], v[1]),
            "float" => format!("V.random_float({g})"),
            "range" => format!("V.random_range({g}, {}, {}, {tool})", v[0], v[1]),
            "chance" => format!("V.chance({}, {g})", v[0]),
            "pick" => format!("V.pick({}, {g})", v[0]),
            "weighted" => format!("V.weighted({}, {g})", v[0]),
            "direction" => format!("V.direction({g})"),
            "insideCircle" => format!("V.inside_circle({g})"),
            "insideSphere" => format!("V.inside_sphere({g})"),
            _ => unreachable!("the checker lets only known tools through"),
        }
    }

    /// `cam.follow(at, target, delta)`: the spring's next value, its speed kept in it.
    pub(super) fn spring_follow(&mut self, of: &Expr, args: &[Arg]) -> String {
        let message = format!(
            "{} is nothing, so it can't follow. Give it a spring first, like `Spring cam: 0.3;`.",
            shown(of)
        );
        let spring = self.checked(of, &message);
        let v = self.tool_args("follow()", args);
        if args[0].value.ty.is_vector() {
            let (now, target) = (shown(&args[0].value), shown(&args[1].value));
            return format!(
                "V.spring_follow({spring}, {}, {}, {}, {}, {})",
                v[0],
                v[1],
                v[2],
                luau_text(&now),
                luau_text(&target)
            );
        }
        format!("V.spring_follow({spring}, {}, {}, {})", v[0], v[1], v[2])
    }

    /// `Maths.pi`, `Vector3.up`.
    pub(super) fn library_value(&self, lib: &str, name: &str) -> String {
        match (lib, name) {
            ("Vector3", "up") => "V.v3(0, 1, 0)".to_string(),
            ("Vector3", "forward") => "V.v3(0, 0, 1)".to_string(),
            ("Vector3", "right") => "V.v3(1, 0, 0)".to_string(),
            ("Vector3", "down") => "V.v3(0, -1, 0)".to_string(),
            ("Vector3", "left") => "V.v3(-1, 0, 0)".to_string(),
            ("Vector3", "back") => "V.v3(0, 0, -1)".to_string(),
            ("Vector2", "up") => "V.v2(0, 1)".to_string(),
            ("Vector2", "down") => "V.v2(0, -1)".to_string(),
            ("Vector2", "left") => "V.v2(-1, 0)".to_string(),
            ("Vector2", "right") => "V.v2(1, 0)".to_string(),
            ("Maths", "infinity") => "math.huge".to_string(),
            _ => "math.pi".to_string(),
        }
    }

    /// `at.y`
    pub(super) fn part(&mut self, of: &Expr, name: &str) -> String {
        let message = format!("{} is nothing, so its {name} can't be read.", shown(of));
        let v = self.checked(of, &message);
        format!("{v}.{name}")
    }

    /// `a + b`, `heading * 20`, `v / 2` and the like, between vectors and numbers. `ty` is
    /// the answer's type: a vector of a size known before running takes that size's helper
    /// (`V.v3add`), and `a + b * n` or `a - b * n` takes one helper for both signs (0.31).
    pub(super) fn vector_maths(
        &mut self,
        ty: &Type,
        sign: &str,
        left: &Expr,
        right: &Expr,
    ) -> String {
        let (l, r) = (shown(left), shown(right));
        let a = self.checked(
            left,
            &format!("{l} is nothing, so it can't be used with {sign}."),
        );
        let sized = |tool: &str| sized_helper(ty, tool);
        if let (
            Some(helper),
            ExprKind::Binary {
                sign: "*",
                left: bl,
                right: br,
            },
        ) = (
            sized(if sign == "+" { "addmul" } else { "submul" }),
            &right.kind,
        ) {
            // `a + facing * v` turns `v` first: that `*` isn't a vector scaled by a number.
            let turned = bl.ty == Type::Rotation || br.ty == Type::Rotation;
            if matches!(sign, "+" | "-") && links(right) <= 1 && !turned {
                let (v, n) = self.product(bl, br);
                let named_v = if bl.ty.is_vector() { bl } else { br };
                return format!(
                    "{helper}({a}, {v}, {n}, {}, {})",
                    luau_text(&l),
                    luau_text(&shown(named_v))
                );
            }
        }
        let b = self.checked(
            right,
            &format!("{r} is nothing, so it can't be used with {sign}."),
        );
        let named = |general: &str, tool: &str| sized(tool).unwrap_or_else(|| general.to_string());
        // The vectors' names as written, for a message when one holds nothing in a part (0.32).
        let (nl, nr) = (luau_text(&l), luau_text(&r));
        match sign {
            "+" => format!("{}({a}, {b}, {nl}, {nr})", named("V.vadd", "add")),
            "-" => format!("{}({a}, {b}, {nl}, {nr})", named("V.vsub", "sub")),
            "*" if left.ty.is_vector() => format!("{}({a}, {b}, {nl})", named("V.vmul", "mul")),
            "*" => format!("{}({b}, {a}, {nr})", named("V.vmul", "mul")),
            _ => {
                let zero = format!(
                    "{r} is 0, and vectors can't be divided by 0. Ask first: \
                     `is {r} != 0? then {{ … }}`."
                );
                format!(
                    "{}({a}, {b}, {}, {nl})",
                    named("V.vdiv", "div"),
                    luau_text(&zero)
                )
            }
        }
    }

    /// `b * n` or `n * b` inside `a + b * n`: the vector and the number, each checked in the
    /// order `V.vmul` would have them checked (the vector first, the way it's written).
    fn product(&mut self, left: &Expr, right: &Expr) -> (String, String) {
        let (l, r) = (shown(left), shown(right));
        let a = self.checked(
            left,
            &format!("{l} is nothing, so it can't be used with *."),
        );
        let b = self.checked(
            right,
            &format!("{r} is nothing, so it can't be used with *."),
        );
        if left.ty.is_vector() {
            (a, b)
        } else {
            (b, a)
        }
    }
}

/// The helper for `tool` on a vector of type `ty` known before running (`V.v3add`), or
/// nothing when the size isn't known, or when writing the old way (tests/speed.rs), which
/// uses the general helper that asks the size while running, as before 0.31.
pub(super) fn sized_helper(ty: &Type, tool: &str) -> Option<String> {
    if super::checks_as_calls() {
        return None;
    }
    let size = match ty {
        Type::Vector2 => "v2",
        Type::Vector3 => "v3",
        _ => return None,
    };
    Some(format!("V.{size}{tool}"))
}
