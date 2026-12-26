# The rulebook

The language as decided so far, and nothing more. Anything not written here isn't part of the language yet. Questions still being settled are in [OPEN.md](OPEN.md), and why each rule is here is in [DECISIONS.md](DECISIONS.md).


## 1. What the language is

- **Games first.** Apps may come later.
- **A scripting language:** programs run straight away, with no compile step. A compiled version may come once the language holds still.
- **Programs run on Luau,** the fast Lua made by Roblox: Cas is translated into Luau, which runs it.

Cas files end in `.cas`: `hero.cas` (decision 202; the language was called Veer, with `.vr` files, until 0.35). The command that runs them is `cas`.

## 2. Statements, comments and end

A statement ends with `;`. A comment starts with `--` and runs to the end of the line:

```
int lives: 3;      -- how many tries are left
```

**A comment over several lines** starts with `--[[` and runs to the next `]]`, however many lines later:

```
--[[ The goblins' camp:
     three tents and a fire. ]]
int tents: 3;
```

- **They don't nest:** the first `]]` ends the comment, even after a second `--[[`.
- **Only `--[[` written together opens one.** `--[[` and `]]` inside text are text, and `-- see [[`, `---[[` and `--[==[` are comments to the end of their line.
- **A `--[[` with no `]]` after it is a mistake,** naming the line it opens on, with the fix: add `]]` where the comment should end.

A `;` after a block's closing `}` is allowed but not needed. A line that sets a value still ends with `;`, even when the value ends with `}`: `Timer t: every 0.5 { … };`.

Every file ends with the word `end` on its last line:

```
print("Hello");
end
```

## 3. Variables

A variable is declared with its type, its name and a value. It keeps that type forever.

**`:` sets a value,** whenever and wherever one is set: declaring a variable, changing it, a field in a module or in `new`, a key in an array. `=` is only used to define a state's options (section 8), and `==` compares (section 9). Inside a text's braces, `:` gives a number's pattern (section 9). This is a trial: if `:` doesn't work out in practice, it can go back to `=`.

```
int lives: 3;
float speed: 1.5;
string name: "Ada";
bool alive: true;
```

| Type | Holds |
| --- | --- |
| `int` | whole numbers |
| `bigInt` | whole numbers of any size, more slowly |
| `float` | numbers with a point |
| `bool` | `true` or `false` |
| `string` | text, in double quotes or single quotes |
| `Array`, `Array(int)` | many values: any type, or one type (section 10) |
| `key` | an array's key: text, a state's option or a whole number (section 10) |
| a data block's name | a group of plain values, copied when handed over (section 13) |
| `Timer`, `Cooldown`, `Task` | a timer that can be stopped; a wait-before-again; `async` work that can be stopped or waited for (section 14) |
| `Tween`, `Spring` | a tween kept to stop or wait for; a value's smooth follower (section 14) |
| `Random` | random numbers of the game's own, from a seed (section 9) |
| `Grid(int)` | values in rows and columns (section 10) |
| `Vector2`, `Vector3` | two or three numbers together: a place, a direction or a speed (section 9) |
| `Rotation` | how something is turned in 3D, written in degrees (section 9) |
| `Colour` or `Color` | a colour: red, green, blue and see-through (section 9) |
| `Blueprint`, `Blueprint(Component)` | a module's name, as a value: any module, or one that fits `Component` (section 13) |

- **An `int` holds whole numbers up to 9,007,199,254,740,991** (about nine quadrillion), and down to minus that. Going past it stops the program with a plain message, never a wrong number. Use `bigInt` for bigger ones.
- **A `float` holds about 15 to 17 digits.** There's no `double` for now: a `float` already holds as much as one would. `double` may come with a compiled version, if it's needed then.
- There are no sized number types: no `int8`, `uint32` and the like.

**Names** are made of letters, digits and `_`. Cas's own words can't be names, except those with a job in only one place, which are names everywhere else: `from` (in `import`), `by` (after a range), `over` and `ease` (in a `tween`), `then` (after a question), `when` (in a `check`), `error` (after a `try`), `all` and `first` (after `await`, and `all` after `export` and `import`), `strict` (on its own: `strict;`), `can` (after a module's or ability's name, and in `is x can Hittable?`), and `group` (inside a module) and `has` (only in `has {`, which is a mistake since Cas 0.28: section 13). So `int first: 1;`, `string error: "";` and `method bool has(Blueprint K)` are fine, and each word still does its job in its own place:

```
int first: 1;
string error: "none";
loop (int i in first..9 by 2) { … }    -- `first` a name, `by` the step
await first(openA, openB);             -- straight after `await`, waits for the first task
```

- **One of Cas's own words written as a name is one mistake, on its own line,** wherever the name is made (a variable, field, method, a method's value, module, state, option, data block, ability or event) or used, and every line after it is still read, `end` too: `method end() { … }` gives "`end` is one of Cas's own words, so it can't be used as a name. Give it another name, like `myEnd`." and nothing more. (Since 0.40.)
- **Capitals matter, so a word spelt like one of Cas's in other capitals is a name like any other** (since 0.40): `float timer: 0;`, `int cooldown: 3;`, `string json: "";`, `module Base { … }`, set with `timer +: delta;` and read anywhere, as any name is. Only where code is trying to use Cas's own word does Cas point out the capitals: `timer t: 2;` (a type, then a name) says "Cas doesn't know `timer`. Capitals matter in names: write `Timer`.", and so do `Print("hi");`, `random.int(1, 6)` and a word alone on its line, such as `END`. A name of the program's own that was never made (`timer: 0;` with no `timer` made) gets the plain message for an unknown name: "Cas doesn't know `timer`. A variable is made with its type first, as in `int timer: 0;`."

## 4. lock

`lock` makes a variable keep the value it starts with:

```
lock int maxLives: 3;
```

## 5. true and false

A `bool` is `true` or `false`.

## 6. Questions: is … ? then

There's no `if`. A question starts with `is` and ends with `?`, and `then` gives the block that runs when the answer is yes:

```
is lives == 0? then {
    print("Game over");
}
```

More answers follow with `or`: `or is … ? then { }` asks another question when the ones before said no, and a last `or { }` runs when every question said no. The first question that says yes runs, and no other.

```
is lives == 0? then {
    print("Game over");
} or is lives == 1? then {
    print("Last try!");
} or {
    print("Keep going");
}
```

## 7. check and when

`check` goes through a state's options, with a `when` block for each. **Every option must be covered:** leave one out and the program doesn't run, with a message naming the option that's missing. So when a state gets a new option, every `check` that needs a `when` for it is pointed out.

```
check mood {
    when Calm {
        print("relaxed");
    }
    when Angry {
        print("watch out");
    }
}
```

**One `when` can name several options,** split by `,`, when they do the same:

```
check mood {
    when Calm, Busy {
        print("fine");
    }
    when Angry {
        print("watch out");
    }
}
```

**A group** (an option with options inside it, section 8) needs no `when` of its own: something is always in one of the options inside it. A `when` for a group covers the options inside it that have no `when` of their own.

**A one-line check** gives back one value for each option, named, split by `|`:

```
string text: mood is? Calm: "relaxed" | Busy: "busy" | Angry: "furious";
string short: mood is? Calm, Busy: "fine" | Angry: "furious";
```

Like `check`, it must cover every option, and a group covers the options inside it. For values that are always the same per option, attaching a data block to the state says it once instead (section 13).

**A short `when`:** `=>` followed by one statement, or by a block, does the same as a block of its own:

```
check mood {
    when Calm => print("relaxed");
    when Angry => {
        print("watch out");
        hide();
    }
}
```

**`check` on a value** goes by a whole number, text, or `true` and `false`. Each `when` names values written out, split by `,`, or a range of whole numbers (both ends counted), then `=>`:

```
check lives {
    when 0 => gameOver();
    when 1, 2 => warn();
    when 3..9 => {
        music.calm();
        hud.show();
    }
    or => { }
}
```

- **`or => …` comes last and must be written:** it runs for every value no `when` names, and an empty `or => { }` says plainly that nothing needs doing. Only a `true`/`false` check with a `when` for each needs none.
- **Each value is answered once:** a value named twice, or inside two ranges, is a mistake naming both lines.
- **Only values written out:** `when maxLives` is a mistake, since a `check` on a value is the strict choice: what each `when` answers is plain to see. To ask about values worked out while running, ask questions (below).

**`check` with questions** has no value after it. Each `when` asks a question, and **the first one that says yes runs,** top to bottom; `or => …` is required, for when none does:

```
check {
    when hp <= 0 => die();
    when hp < 3 => limp();
    or => walk();
}
```

**A `check` gives a value** wherever a value goes: each `=>` is followed by a value and `;`, and every value is one type (the type of the place it goes).

```
state: check {
    when hp <= 0 => Mood.Dead;
    when hp < 3 => Mood.Angry;
    or => Mood.Calm;
};
string word: check lives { when 0 => "out"; or => "in"; };
```

For a state's options, the one-line check above gives a value; a state's `check` has no `or`, since every option gets its own `when`.

## 8. States

A state is a list of options, and options can hold options of their own:

```
state GameState = [
    MainMenu,
    ActiveGame [
        Exploration,
        Combat
    ]
];

GameState now: GameState.MainMenu;
now: GameState.ActiveGame.Combat;
```

**The state's name can be left out** wherever Cas already knows the place holds that state: `mood: Busy;` instead of `mood: Mood.Busy;`. Both forms work, and mean the same:

```
state Mood = [Calm, Busy, Awake [Wary, Angry]];

Mood mood: Calm;
mood: Awake.Wary;                   -- an option inside another: its path, without `Mood.`
is mood == Calm? then { … }
is mood in Awake? then { … }
setMood(Busy);                      -- when setMood takes a Mood
```

- **Where it works:** setting a variable, field or array item of the state's type (and their starting values), a module's own `state: Angry;` in its methods, a value given to a method or an event that takes the state, `return` from a method giving it, `==`, `!=` and `in` beside a value of the state (on either side of `==`), an array typed with it (`Array(Mood) moods: [Calm, Busy];`), a data block's value of it, and `either`, `??` and `check` giving a value into such a place. `when` and the one-line check have always taken options this way.
- **Where it doesn't:** anywhere Cas can't tell which state is meant, such as `print(Busy)`, a plain `Array`, a key, or a module's `state: Mood.Calm;` written straight in the module (which is where the module's state is chosen). There the state's name goes in front; leaving it out is a mistake that shows the full form.
- **When a name could mean two things:** a variable, field or other name of the same name as the option is used only if it fits the place; when the name and the option both fit, it's a mistake asking for the option in full (`Mood.Busy`) or another name for the variable.

**Text can name an option.** `Item.from(name)` gives the option the text names, or `nothing` if there's none, for names read from a table, a file or a player:

```
state Item = [Oak, Pine, Fruit [Apple, Pear]];

string name: "Oak";
Item item: Item.from(name);            -- Item.Oak
Item other: Item.from(name) ?? Pine;   -- Pine, if no option has that name
```

- **The name is the one shown,** so `Item.from("{item}")` is `item` again: an option inside another is named by its path, `Item.from("Fruit.Apple")`. Capitals matter, and a group (below) is never found.
- **A number gives the option at that place,** counted from 0 in the order they're written, which is the order a loop over the state goes in: `Item.from(1)` is `Item.Pine`. An option inside another counts, its group doesn't, so `Item.from(2)` is `Item.Fruit.Apple`. It's `nothing` past either end.
- **A name written out that no option has** (`Item.from("Oka")`), or a number written out past the last (`Item.from(9)`), is a mistake, since it's always `nothing`.

**An option with options inside it is a group.** Something is always in one of a group's inner options, never in the group itself, so `GameState.ActiveGame` on its own isn't a value: a variable holds `GameState.ActiveGame.Exploration` or `GameState.ActiveGame.Combat`. A group is still named to ask about everything inside it: `now in GameState.ActiveGame` (section 9), `update ActiveGame`, `enter ActiveGame` and `exit ActiveGame` (section 14), and a `when` (section 7).

## 9. Maths, comparing and text

**Maths:** `+`, `-`, `*`, `/`, and `%` for the remainder after dividing.

```
int total: 7 + 2 * 3;      -- 13
int left: 7 % 2;           -- 1
float half: 7 / 2;         -- 3.5
```

- **`/` always gives a `float`,** even between two `int`s: `7 / 2` is `3.5`. Putting it in an `int` (`int half: 7 / 2;`) is a mistake, and the message says to round it.
- Mixing an `int` and a `float` gives a `float`.
- **`%` with a negative number counts round like a circle,** so the remainder has the sign of the number divided by: `-7 % 3` is `2`.

**Rounding:** `.round()` goes to the nearest whole number, `.floor()` always down and `.ceil()` always up, each giving an `int`:

```
float hp: 3.6;
int nearest: hp.round();        -- 4
int hearts: hp.floor();         -- 3 full hearts to draw
int boxes: (23 / 10).ceil();    -- 3 boxes to hold 23 items
```

**Maths tools** are kept together in `Maths`:

| Tool | Gives |
| --- | --- |
| `Maths.sqrt(16)` | the square root: `4.0` |
| `Maths.pow(2, 3)` | a power: `8` |
| `Maths.abs(-3)` | without its sign: `3` |
| `Maths.sign(-3)` | which way: `-1`, `0` or `1` |
| `Maths.min(a, b)`, `Maths.max(a, b)` | the smaller or larger |
| `Maths.clamp(x, low, high)` | `x`, kept between `low` and `high` |
| `Maths.lerp(a, b, t)` | a value between `a` and `b`: halfway when `t` is `0.5` |
| `Maths.inverseLerp(a, b, x)` | how far `x` is from `a` to `b`: `0.25` for `Maths.inverseLerp(0, 200, 50)`; past `b`, more than 1 |
| `Maths.remap(x, fromLow, fromHigh, toLow, toHigh)` | `x` moved from one range to another, as far along: `Maths.remap(50, 0, 100, 0, 1)` is `0.5` |
| `Maths.moveTowards(now, target, step)` | `now` moved towards `target` by at most `step`, never past it |
| `Maths.wrap(i, count)` | `i` counted round in a circle from `0` to `count - 1`: `Maths.wrap(-1, 5)` is `4` |
| `Maths.smoothStep(a, b, x)` | `0` at `a` and before, `1` at `b` and after, and a smooth climb between that starts and ends slow: `Maths.smoothStep(0, 10, 5)` is `0.5` |
| `Maths.deltaAngle(a, b)` | the shortest turn from angle `a` to angle `b`, in degrees, from -180 to 180: `Maths.deltaAngle(350, 10)` is `20.0` |
| `Maths.moveTowardsAngle(now, target, step)` | `now` turned towards `target` the short way, by at most `step` degrees, never past it |
| `Maths.lerpAngle(a, b, t)` | an angle between `a` and `b`, the short way round: `Maths.lerpAngle(350, 10, 0.5)` is `360.0` |
| `Maths.bezier(start, bend, end, t)` | a point along a curve from `start` to `end`, pulled towards `bend`, `t` of the way along; with two bends, `Maths.bezier(start, bendA, bendB, end, t)`. For numbers and vectors |
| `Maths.sin(x)`, `Maths.cos(x)`, `Maths.atan2(y, x)` | angles' maths, in degrees |
| `Maths.tan(x)` | a slope's steepness at an angle in degrees: `Maths.tan(45)` is `1.0` |
| `Maths.asin(x)`, `Maths.acos(x)`, `Maths.atan(x)` | the angle, in degrees, whose sine, cosine or tangent is `x`: `Maths.asin(0.5)` is `30.0`, `Maths.acos(0)` is `90.0`, `Maths.atan(1)` is `45.0` |
| `Maths.log(x)`, `Maths.log(x, base)` | the logarithm: how many times `e` (or `base`) multiplies up to `x`. `Maths.log(1000, 10)` is `3.0`, `Maths.log(8, 2)` is `3.0` |
| `Maths.exp(x)` | `e` (2.71828…) to the power `x`, the other way round from `Maths.log`: `Maths.log(Maths.exp(2))` is `2.0` |
| `Maths.snap(x, step)` | `x` rounded to the nearest step, for grids: `Maths.snap(7.3, 0.5)` is `7.5`, `Maths.snap(23, 10)` is `20`. A vector snaps each part: `at` at `[1.2, 0, 3.8]` snaps to `[1.0, 0.0, 4.0]` with `Maths.snap(at, 1)` |
| `Maths.noise(x)`, `Maths.noise(x, y)`, `Maths.noise(x, y, z)` | smooth noise: a number from -1 to 1 that changes smoothly from place to place, the same for the same place, along a line, across a plane or through a space |
| `Maths.pi` | 3.14159… |
| `Maths.infinity` | a number larger than every other; `-Maths.infinity` is smaller than every other |

- **`Maths.tan` has no answer at 90 degrees,** nor every 180 from there, where a slope is straight up: it stops the program with a message showing how to keep the angle away. **`Maths.asin` and `Maths.acos`** take a number from -1 to 1, and stop the program for any other. **`Maths.log`** is only for numbers above 0, with a base above 0 other than 1, and **`Maths.exp`** stops the program when its answer is too big to be a number (above about 709). Answers in degrees a hair's breadth from a whole degree are made whole: `Maths.asin(0.5)` is `30.0`, not `30.000000000000004`.
- **`Maths.snap`'s step** is a number above 0, for numbers and vectors alike; a step of 0 or below stops the program. Halfway rounds away from 0, as `.round()` does: `Maths.snap(2.5, 1)` is `3.0`. Between two `int`s it gives an `int`.
- **`Maths.infinity`** is for "the closest so far": start with it, and anything found is closer. It's a `float`, shown as `inf` (and `-inf`), and it can't be saved or written as JSON, as any number too big to write down can't: that stops the program with a message.

```
float closest: Maths.infinity;
loop (Vector3 e in enemies) {
    closest: Maths.min(closest, e.distanceSquared(me));
}
```

**Angles** are in degrees, and an angle and that angle plus 360 point the same way. The angle tools always take the short way round: turning from 350 to 10 is 20 degrees, not -340.

```
facing: Maths.moveTowardsAngle(facing, aim, 90 * delta);    -- turns 90 degrees a second, the short way
```

- **`Maths.moveTowardsAngle`** gives `target` itself, as written, once it's there. On the way, it counts on from `now`, so it may pass 360 or go below 0: `Maths.moveTowardsAngle(350, 10, 15)` is `365.0`, the same way as 5.
- **`Maths.lerpAngle`** counts on from `a` the same way, and like `Maths.lerp`, a `t` below 0 or above 1 goes past either end.

**Curves:** `Maths.bezier` gives a point along a smooth path that starts at `start`, bends towards each bend without touching it, and ends at `end`. `t` is how far along, from 0 (the start) to 1 (the end). It works on numbers, `Vector2`s and `Vector3`s, every point of one kind:

```
Vector3 from: [0, 0, 0];
Vector3 over: [5, 8, 0];       -- the path is pulled up towards here
Vector3 to: [10, 0, 0];
loop (int i in 0..10) {
    arrow.at: Maths.bezier(from, over, to, i / 10);    -- an arrow's arc, in ten steps
}
```

**`Maths.smoothStep`** turns a value into a gentle 0 to 1: a light that fades in between 10 and 20 metres away, `Maths.smoothStep(20, 10, distance)`, written with its ends the other way round to fade out instead. With both ends the same it's a plain step: `0` below, `1` from there on.

**Smooth noise** is for hills, clouds, wobbling cameras and wandering enemies: nearby places give nearby numbers, so it never jumps. Smaller steps between places give gentler changes. It follows `Random.seed`, so a seeded world is the same every run; without a seed it differs each run.

```
float height: Maths.noise(x * 0.1, y * 0.1) * 5;    -- hills up to 5 high
float shake: Maths.noise(seconds * 8) * 0.2;         -- a camera's wobble, as seconds go by
```

**Vectors:** a `Vector2` holds two numbers (x and y) and a `Vector3` three (x, y and z), for where something is, which way it points, or how fast it moves. Written with `[ ]`; the type in front says it's a vector, not an `Array`:

```
Vector3 at: [0, 1, 5];
Vector3 heading: [0, 0, 1];
Vector2 aim: [1, 0];

at +: heading * 20 * delta;     -- move 20 a second along heading
print(at.y);                    -- 1.0
at.y: 0;
```

- `.x`, `.y` and `.z` read and set each part.
- `+` and `-` work between two vectors of the same size; `*` and `/` scale a vector by a number.

| Tool | Gives |
| --- | --- |
| `at.length()` | how long it is |
| `heading.normalized()` | the same direction, length 1 |
| `a.distanceTo(b)` | how far apart two places are |
| `a.dot(b)`, `a.cross(b)` | how alike two directions are; the direction at right angles to both |
| `a.lerp(b, t)` | a place between `a` and `b`: halfway when `t` is `0.5` |
| `at.moveTowards(target, step)` | `at` moved towards `target` by at most `step`, never past it |
| `a.angleTo(b)` | the angle between two directions, in degrees |
| `a.signedAngleTo(b)` | for `Vector2`s, the turn from `a` to `b` in degrees, from -180 to 180: above 0 from x towards y, as `rotated` turns. from `[1, 0]` to `[0, -1]` is `-90.0` |
| `a.signedAngleTo(b, axis)` | for `Vector3`s, the angle between, below 0 when it turns the other way round `axis` from `Rotation.around(axis, …)`: `Vector3.forward.signedAngleTo(Vector3.right, Vector3.up)` is `90.0`, and to the left `-90.0` |
| `a.distanceSquared(b)` | how far apart, squared: `25.0` from `[3, 4, 0]` to `[0, 0, 0]` |
| `v.lengthSquared()` | how long it is, squared: `25.0` for `[3, 4, 0]` |
| `speed.limitLength(most)` | the same vector, shortened to `most` long if it's longer: `[6, 0, 8]` limited to 5 is `[3.0, 0.0, 4.0]`, and a shorter one comes back as it is |
| `aim.planeProjection(normal)` | the vector lying flat on a surface facing `normal`, the part going along `normal` taken away: on the ground, `[3, -2, 4]` with `planeProjection([0, 1, 0])` is `[3.0, 0.0, 4.0]`; along a wall, a slide |
| `heading.reflect(normal)` | the direction bounced off a surface facing `normal`, as a ball off a wall: `[1, -1].reflect([0, 1])` is `[1, 1]` |
| `aim.rotated(90)` | a `Vector2` turned by that many degrees, from x towards y: `[1, 0]` turned 90 is `[0, 1]` |
| `aim.perpendicular()` | a `Vector2`'s direction at right angles, turned a quarter from x towards y: the same as `.rotated(90)` |
| `Vector3.up`, `Vector3.down`, `Vector3.left`, `Vector3.right`, `Vector3.forward`, `Vector3.back` | ready-made directions, length 1 |
| `Vector2.up`, `Vector2.down`, `Vector2.left`, `Vector2.right` | ready-made directions, length 1: up is `[0, 1]` |

- **`reflect`'s normal** is the way the surface faces, out from it. It's made length 1 first, so any length will do; one of length 0 faces nowhere, and the direction comes back as it is.
- **`rotated` and `perpendicular` are for `Vector2`s,** which can only turn one way round. A `Vector3` can turn about three ways: a `Rotation` turns it, with `*` (below).
- **`distanceSquared` and `lengthSquared` are the quick range check.** A distance is worked out with a square root, which takes time; the distance squared skips it, and compares the same way, as long as the range is squared too: `a.distanceSquared(b) < 6 * 6` asks whether `a` is within 6 of `b`. A thousand units checking a thousand others is a million checks a frame, so it adds up. For how far apart, as a number to show or move by, `distanceTo` is the one.
- **`limitLength`** keeps a speed under a limit: `velocity: velocity.limitLength(maxSpeed);`. A limit below 0 stops the program.
- **`planeProjection`'s normal** faces out from the surface, as `reflect`'s does, and any length will do; one of length 0 faces nowhere, and the vector comes back as it is.
- **`signedAngleTo` is 0** when either direction has no length.

**Rotations** are written in degrees around x, y and z. The engine stores them in a safer form underneath, so they never get stuck:

```
Rotation facing: [0, 90, 0];
Vector3 ahead: facing.forward();              -- the direction it faces
Rotation aim: Rotation.lookAt(at, target);    -- the turn needed to face target
```

**`*` with rotations** turns things: a rotation times a direction is the direction turned, and a rotation times a rotation is one turn after another:

```
Rotation facing: [0, 90, 0];
Vector3 step: facing * Vector3.forward;       -- [1.0, 0.0, 0.0]: forward, turned to face right
Rotation tilt: [30, 0, 0];
Rotation spin: [0, 90, 0];
Rotation both: tilt * spin;                   -- turned by tilt, then by spin: [30.0, 90.0, 0.0]
at +: facing * Vector3.forward * speed * delta;    -- walk the way it faces
```

- **`facing * dir`** is `dir` turned as `facing` turns things: `facing * Vector3.forward` is the same as `facing.forward()`. The rotation comes first; `dir * facing` is a mistake that shows it the right way round.
- **`tilt * spin`** reads left to right: turned by `tilt`, then by `spin`, each about the world's own directions. **The order matters,** as with turning a box in your hands: `tilt * spin` is `[30.0, 90.0, 0.0]`, while `spin * tilt` is `[0.0, 90.0, 30.0]`. To turn a unit by its own up rather than the world's, put the new turn first: `Rotation.around(Vector3.up, 10) * facing`. A rotation written as degrees is the same as its three turns one after another, z, then x, then y: `[30, 60, 10]` is `Rotation.around(Vector3.forward, 10) * Rotation.around(Vector3.right, 30) * Rotation.around(Vector3.up, 60)`.
- **`facing *: turn;`** adds a turn to a rotation kept in a variable, as `*:` does for numbers.
- **A list written out after a rotation** could be either a direction or a turn, so the place it goes says which: `Vector3 ahead: facing * [0, 0, 5];` turns a direction, `Rotation turned: facing * [0, 90, 0];` adds a turn. Where nothing says (`print(facing * [0, 0, 5])`), it's a mistake showing both ways.
- **Every other sign with a rotation is a mistake,** with what's meant: `+` between rotations shows `*`, and a rotation times a number shows `lerp`, to turn part of the way.

| Tool | Gives |
| --- | --- |
| `facing.forward()`, `facing.right()`, `facing.up()` | the directions it turns forward, right and up to: for `[0, 90, 0]`, `[1.0, 0.0, 0.0]`, `[0.0, 0.0, -1.0]` and `[0.0, 1.0, 0.0]` |
| `from.lerp(to, t)` | a rotation between, the short way round: halfway when `t` is `0.5` |
| `now.rotateTowards(target, degrees)` | `now` turned towards `target` the short way, by at most that many degrees, never past it |
| `a.angleTo(b)` | how far apart two rotations are, in degrees, from 0 to 180 |
| `facing.inverse()` | the turn that undoes it: `facing * facing.inverse()` is no turn at all |
| `Rotation.around(axis, degrees)` | a turn of that many degrees about `axis`, the way a screw goes into the way it points: `Rotation.around(Vector3.up, 90)` is `[0.0, 90.0, 0.0]` |
| `Rotation.between(from, to)` | the shortest turn that takes direction `from` to direction `to` |
| `Rotation.lookAt(at, target)`, `Rotation.lookAt(at, target, up)` | the turn needed to face `target` from `at`; given an `up`, rolled so its own up is as near `up` as it can be |

```
Rotation still: [0, 0, 0];
Rotation facing: [0, 90, 0];
print(still.lerp(facing, 0.5));              -- [0.0, 45.0, 0.0]
print(still.rotateTowards(facing, 30));      -- [0.0, 30.0, 0.0]
print(still.angleTo(facing));                -- 90.0
print(facing.inverse());                     -- [0.0, -90.0, 0.0]
print(Rotation.between(Vector3.forward, Vector3.right));     -- [0.0, 90.0, 0.0]
print(Rotation.lookAt([0, 0, 0], [0, 0, 5], [1, 0, 0]));    -- [0.0, 0.0, -90.0]: rolled onto its side

-- A unit turning to face its target, 90 degrees a second:
facing: facing.rotateTowards(Rotation.lookAt(at, target.at), 90 * delta);
```

- **The degrees a rotation shows** are one way of writing its turn: z, then x, then y. Rotations worked out with these tools show the same turn, but may show it written another way, such as `[0.0, 180.0, 180.0]` for half a turn about up and down; `==` asks whether two turn things the same way, however they're written. A turn that comes out a hair's breadth from a whole degree shows the whole degree.
- **`lerp`** takes the short way round, as a tween of a rotation does; between two rotations exactly half a turn apart, both ways are as short, and it takes one of them. **`rotateTowards`** gives `target` itself once it's there, and a step of 0 or below stays where it is.
- **`Rotation.around`** with an axis of length 0 is no turn; so is **`Rotation.between`** with either direction of length 0. Between opposite directions, `Rotation.between` is half a turn about up (or, for straight up and down, about right).
- **`Rotation.lookAt`'s `up`** says only which way is up for the roll; it needn't be at right angles to the way it faces. An `up` of length 0, or along the way it faces, faces as `Rotation.lookAt(at, target)` does, with no roll.
- **Rotations turn the way game engines do:** y is up and z forward, and `[0, 90, 0]` faces right, x.

**Colours** are red, green, blue and see-through, each from 0 to 1, or written as a web code. `Colour` and `Color` are the same type:

```
Colour orange: [1, 0.5, 0];
Color glass: [0.6, 0.8, 1, 0.3];      -- the fourth number: how see-through
Colour sky: "#87ceeb";
```

| Tool | Gives |
| --- | --- |
| `orange.r`, `.g`, `.b`, `.a` | its red, green, blue, and how solid it is (`a`, from 0, see-through, to 1, solid), each from 0 to 1 |
| `a.lerp(b, t)` | a colour between `a` and `b`: halfway when `t` is `0.5` |
| `glass.withAlpha(0.5)` | the same colour, as see-through as the number says |
| `Colour.fromHSV(hue, strength, brightness)` | a colour from its hue, an angle round the colour wheel in degrees (0 red, 120 green, 240 blue), and how strong and how bright it is, each from 0 to 1 |

```
Colour hurt: healthy.lerp([1, 0, 0], 1 - hp / most);    -- redder as hp goes down
Colour rainbow: Colour.fromHSV(seconds * 90, 1, 1);    -- round the colour wheel every 4 seconds
ghost.tint: ghost.tint.withAlpha(0.3);
```

- **A colour's parts are read, not set one by one:** `sky.r: 0.5;` is a mistake, and the message shows how to give it a whole new colour, or a new `a` with `withAlpha`. Each part must stay from 0 to 1, which a whole colour checks at once.
- **`lerp`** keeps each number from 0 to 1, even with a `t` past either end. **`withAlpha`** and **`fromHSV`** stop the program with a plain message when a number is outside 0 to 1 (the hue can be any angle).

**Random numbers** come from `Random`:

| Tool | Gives |
| --- | --- |
| `Random.int(1, 6)` | a whole number from 1 to 6 |
| `Random.float()` | a number from 0 up to 1 |
| `Random.range(2.5, 7.5)` | a number from 2.5 up to 7.5: always a `float`, even between two `int`s |
| `Random.chance(0.25)` | `true` one time in four |
| `Random.pick(loot)` | one item from an `Array` |
| `Random.weighted(["sword": 1, "apple": 5])` | one key of an array of numbers, each as likely as its number says: here an apple five times as often as a sword |
| `Random.direction()` | a direction, length 1 |
| `Random.insideCircle()` | a `Vector2` somewhere inside a circle of radius 1, every place as likely as any other |
| `Random.insideSphere()` | a `Vector3` somewhere inside a ball of radius 1, every place as likely as any other |
| `Random.seed(42);` | makes the random numbers from here on repeat, the same every run, and the noise too |

- **`Random.range`** is for any number between two: a whole number comes from `Random.int`. A low above the high stops the program, as with `Random.int`.
- **`Random.insideCircle() * 5`** is a place within 5 of the middle: for scattering coins, or picking where to wander next.
- **`Random.weighted`** gives a key, so it goes into a variable of the keys' type: `string item: Random.weighted(loot);`. A number of 0 is never picked; a number below 0 is a mistake (or stops the program, when worked out). With nothing to pick from (empty, or every number 0), it gives `nothing`.

**Random numbers of your own:** a `Random` made from a seed, a whole number, is a generator of the game's own. Its numbers are the same every run, on every computer, from that seed, and it has every tool `Random` has but `seed`:

```
Random dice: 42;
int roll: dice.int(1, 6);
Array(string) deck: cards.shuffle(dice);    -- shuffled by the game's own generator
```

| Tool | Gives |
| --- | --- |
| `dice.int(1, 6)`, `dice.float()`, `dice.range(2.5, 7.5)`, `dice.chance(0.25)` | as `Random`'s, from this generator |
| `dice.pick(loot)`, `dice.weighted(["sword": 1, "apple": 5])` | as `Random`'s, from this generator |
| `dice.direction()`, `dice.insideCircle()`, `dice.insideSphere()` | as `Random`'s, from this generator |
| `list.shuffle(dice)` | a new list in a random order, from this generator |

- **Each generator is apart from every other, and from `Random`:** `Random.seed` and the shared tools never move it on, and it never moves them. So a dungeon built from its own `Random` is the same whatever else the game rolls, and two games can share a dungeon by its seed.
- **Two generators from the same seed give the same numbers.** Giving one a new seed starts it again: `dice: 7;`.
- **A seed is any whole number,** below 0 too; a `float` is a mistake, and the message shows how to round it.
- **Saved, it carries on:** a `Random` in a save (on its own, or as a module's field) keeps where it had got to, so a game loaded from it rolls the same numbers it would have rolled.
- **It's a value that moves on,** shared, not copied, like a `Cooldown`: `Random b: a;` is the same generator, and a data block can't hold one.

**Comparing:** `==` (the same), `!=` (not the same), `<`, `>`, `<=`, `>=`.

For a state's options, `==` asks for exactly that option, and `in` for that option or any option inside it:

```
is now == GameState.MainMenu? then { … }     -- exactly MainMenu
is now in GameState.ActiveGame? then { … }   -- Exploration or Combat, inside ActiveGame
```

A group is never a value, so `now == GameState.ActiveGame` is a mistake, and the message says to use `in`.

**Text compares alphabetically** with `<`, `>`, `<=` and `>=`: capitals don't count, and æ, ø and å come after z, as in Norwegian. `"apple" < "Banana"` is `true`.

For modules, `==` asks whether it's the very same one; for data blocks, whether every value is the same.

**`??` gives a fallback for `nothing`:** the value on its left, unless that's `nothing`, in which case the value on its right.

```
int best: bestLap ?? 0;
string shown: name ?? "Player";
```

**Joining questions:** `&&` (both), `||` (either), and `not` in front of one to turn it round.

```
is hp < 5 || poisoned? then {
    print("Find a healer");
}
is not alive? then {
    print("Game over");
}
```

**Text goes in double quotes or single quotes,** which work exactly the same: `'Ada'` is `"Ada"`, values in braces, patterns and backslashes and all. Inside single quotes a `"` needs nothing before it, and inside double quotes a `'` needs nothing; the quote that ends the text is written with a backslash:

```
print('She said "hi"');       -- She said "hi"
print("it's", 'it\'s');        -- it's it's
print('{name} has {hp} hp');
```

**Joining text:** `+` joins text. When one side is text, the other is turned into text first, so numbers and bools join too:

```
string line: "hp: " + 12;          -- "hp: 12"
string done: "alive: " + true;     -- "alive: true"
```

**`nothing` joined into text is empty:** `"Hi " + name` is `"Hi "` when `name` is `nothing`, and so is `"Hi {name}"`. `print(name)` on its own still shows `nothing` (section 12).

**Values in text:** a value in `{ }` inside text is put into it:

```
int hp: 12;
string name: "Ada";
print("{name} has {hp} hp");          -- Ada has 12 hp
print("Next level: {hp + 1}");        -- Next level: 13
```

Joining goes left to right, so `1 + 2 + " lives"` is `"3 lives"`, while `"lives: " + 1 + 2` is `"lives: 12"`.

**How values look as text:** a `float` always shows its point, so `3.0` shows as `"3.0"` and is never mistaken for an `int`. Long ones show as many digits as needed, up to 15: `1 / 3` shows as `"0.333333333333333"`. For what players see, `decimals` sets it exactly.

**A number's pattern in text:** a `:` after a number in braces says how it's shown, for scores, clocks and prices:

```
int gold: 7;
float price: 3.5;
print("{gold:000}");        -- 007: at least three digits, zeros in front
print("{price:0.00}");      -- 3.50: two decimals
print("[{gold:3}]");        -- [  7]: at least three wide, spaces in front
print("{price:000.0}");     -- 003.5: both
print("{gold:+0}");         -- +7: the sign always shown
print("{mins:00}:{secs:00}");
```

- **Zeros (`000`)** fill the whole part with zeros to that many digits; **a width (`3`)** fills the whole text with spaces in front, the sign and decimals counted. A number longer than its pattern is shown whole.
- **`.` and zeros (`.00`)** give that many decimals, rounded as `.decimals` rounds. Without them, a `float` is rounded to a whole number.
- **The sign comes first,** before the zeros: `-7` with `000` is `-007`, as `.padded(3)` gives. **`+` first** shows a `+` in front of 0 and numbers above it: `+3`, `+0`, `-3`.
- **Only numbers take a pattern.** One on text, a `bool` or a module is a mistake before running ("`name` is text, so `:0.00` can't format it. …"); on a value from a plain `Array` it's checked while running. `nothing` shows as no text, as it does without a pattern.
- **A pattern is made only of those:** anything else after the `:` (`{x:abc}`, thousands split with `,`) is a mistake listing the forms.
- **A one-line check in braces** keeps its own `:`s: `"{mood is? Calm: 1 | Angry: 2}"`. To give one a pattern, put it in brackets: `"{(mood is? Calm: 1 | Angry: 2):00}"`. A `:` is a pattern's only when it's the last one in the braces, outside brackets and texts, and no question comes before it.

**A plain brace in text** is written `\{` and `\}`: `"Use \{ and \} for braces"`. A backslash before any sign means "take this sign as it is".

**`\n` in text is a new line:** `print("one\ntwo");` shows two lines.

**Short ways to change a value:** `+:` adds to a value, `-:` takes away from it, `*:` multiplies it and `/:` divides it.

```
lives -: 1;         -- the same as lives: lives - 1;
score +: 10;
name +: "!";        -- joins text too
speed *: 1.5;       -- the same as speed: speed * 1.5;
at /: 2;            -- vectors too
```

They follow `+`, `-`, `*` and `/`: since `/` always gives a `float`, `/:` on an `int` is a mistake, and the message shows how to round it: `coins: (coins / 2).floor();`.

**Ranges:** `1..6` means every whole number from 1 to 6, both ends included. `by` sets the step:

```
loop (int i in 0..9) { … }              -- 0, 1, 2 … 9
loop (int i in 10..0 by -2) { … }       -- 10, 8, 6, 4, 2, 0
is hp in 1..5? then { print("Low"); }
```

- **Written with plain numbers, a range counts whichever way it's written:** `10..1` counts down, 10, 9 … 1. A `by` going the other way (`10..1 by 2`) is a mistake.
- **Worked out, a range counts up unless it says `by -1`:** `0..count - 1` is empty when `count` is 0, which is usually what's wanted. A range from a worked-out start to a plain end (`hp..0`) gets a hint, since it may be meant to count down: write `by -1` to count down, or `by 1` to say it counts up.

**A one-line choice:** `either` picks one of two values with a question:

```
string mood: either hp > 5? "fine" or "hurt";
```

After `+` or another sign, `either` goes in brackets: `"You feel " + (either hp > 5? "fine" or "hurt")`.

**Text tools:**

| Tool | Gives |
| --- | --- |
| `name.count()` | how many letters |
| `name.upper()`, `name.lower()` | in capitals, in small letters, for every letter: `"blåbær".upper()` is `"BLÅBÆR"` |
| `name.contains("Ad")` | whether that text is in it |
| `name.startsWith("Sir ")`, `file.endsWith(".png")` | whether it starts, or ends, with that text |
| `line.indexOf("cat")` | where that text first is: how many letters come before it, counted from 0, or `nothing` when it isn't there. `"the cat saw the cat".indexOf("cat")` is `4` |
| `line.replace("cat", "dog")` | the first `"cat"` replaced with `"dog"`: `"the dog saw the cat"` |
| `line.replaceAll("cat", "dog")` | every `"cat"` replaced with `"dog"`: `"the dog saw the dog"` |
| `name.slice(start, stop)` | the letters from letter `start` to letter `stop`, both included, counted from 0: `"blåbær".slice(2, 3)` is `"åb"`, letters 2 and 3 |
| `"=".repeat(10)` | the text that many times over: `"=========="` |
| `line.split(",")` | the pieces between the commas, as an `Array(string)` |
| `name.trim()` | without spaces at either end |
| `"42".int()`, `"1.5".float()` | text read as a number, or `nothing` if it isn't one |
| `speed.decimals(2)` | a number as text with that many decimals: `"3.14"` |
| `score.padded(3)` | a whole number as text, filled with zeros in front: `"007"` |

- **Positions and counts are in letters,** as `count()` counts them: æ, ø, å and 😀 are one letter each, as they are for `upper` and `lower`.
- **`slice` cuts from `start` to `stop`, and the stop is included:** `"blåbær".slice(2, 3)` is letters 2 and 3, `"åb"`; `name.slice(0, 2)` is the first three letters, and `name.slice(4, 4)` the one letter at 4. The second number is where to stop, not how many. It runs as far as the text goes: `"blåbær".slice(4, 10)` is `"ær"`. A start past the end, or a stop before the start, gives `""`, even a stop below 0: `name.slice(i, i - 1)` is empty, and `name.slice(0, n - 1)`, the first `n` letters, is `""` when `n` is 0. A start below 0 is a mistake when written out (`name.slice(-1, 2)`), and stops the program when worked out, showing how to write it.
- **`replace`, `replaceAll` and `indexOf` look for the text exactly as written,** capitals and all, never a pattern. Empty text to look for is found nowhere by `replace` and `replaceAll`, which give the text as it is, and at 0 by `indexOf`.
- **`repeat`** a number of times below 0 is a mistake, or stops the program, as a start below 0 does for `slice`.

## 10. Arrays

One type, `Array`, holds many values: as a list, as a map, or both at once.

- **A plain `Array` holds values of any type,** mixed: `Array stuff: [10, "sword", true];`.
- **`Array(int)` only holds `int`s,** and putting anything else in is a mistake caught before the program runs. Any type can go in the brackets: `Array(string)`, `Array(Dog)`.
- **Taking a value out of a plain `Array`** into a typed variable is checked while the program runs: `int x: stuff[1];` stops the program with a clear message if `stuff[1]` isn't an `int`. The same goes for a loop over a plain `Array`. So `Array(int)` and the like are the safer choice for game data, and a plain `Array` is for when a mix is really needed.

Every item has a **key**. Written as a list, the keys are positions, counted from 0. Written with `:`, you choose the keys yourself:

```
Array(int) scores: [10, 20, 30];                    -- keys 0, 1 and 2
Array(int) prices: ["sword": 10, "apple": 2];     -- keys chosen by name
Array(int) ammo: [Gun.Pistol: 12, Gun.Rifle: 30]; -- keys can be state options
Array(int) levels: [1: 100, 50: 900];             -- or whole numbers, gaps allowed

print(scores[0]);           -- 10
print(prices["sword"]);     -- 10
ammo[Gun.Pistol] -: 1;
prices["shield"]: 25;      -- a new key adds an item
```

- **A key can be text, a state's option, a whole number or a module,** and one array can mix them: `loot[goblin]: 3;`, `[goblin: 3, ogre: 5]`.
- **A module's item leaves with it:** when a module is destroyed, its item is taken out of every array that has the module as a key, the other items keeping theirs.
- **Keys never change by themselves.** When an item is removed, every other item keeps its key: removing key 1 from `[10, 20, 30]` leaves `[0: 10, 2: 30]`.
- **Items stay in the order they were added,** and a loop goes through them in that order:

```
loop (int s in scores) { … }    -- each value, in the order added
```

**Working with an array:**

```
Array(int) scores: [10, 20, 30];

scores.add(40);                       -- to the end: gets the next whole-number key, 3
scores.remove(key: 1);                -- removes key 1; the others keep their keys
print(scores.count());                -- 3
is scores.has(key: 2)? then { … }     -- is there a key 2?
is scores.has(value: 40)? then { … }  -- is 40 one of the values?
scores.remove(value: 30);             -- removes the first item that is 30
scores.clear();                       -- removes every item
```

- **`has` and `remove` say whether they mean a key or a value,** by naming it: `key:` or `value:`. In a list the keys are numbers too, so `scores.has(2)` could mean either; leaving the name out is a mistake that shows both ways.
- **`has(key: 2)`** asks whether there's an item with key 2. **`has(value: 20)`** asks whether any item is 20, compared the same way `==` compares: a module only when it's the same one, a data block when every value is the same. `has(value: nothing)` asks whether any item is `nothing`.
- **`remove(key: 1)`** removes the item with key 1. **`remove(value: 20)`** removes the first item, in the order added, that is 20, and only that one. Either way, the other items keep their keys, and removing something that isn't there does nothing. To remove every 20: `loop (scores.has(value: 20)) { scores.remove(value: 20); }`.
- **Reading a key that isn't there is a problem:** `prices["pear"]`, when there's no pear, stops that piece of code (section 16) with a message saying how to ask first: "`prices` has no key `\"pear\"`. Use `prices.get(\"pear\")` when it might be missing, or `prices.get(\"pear\", 0)` for a fallback." So a misspelt key shows itself where it's read, not later as a `nothing` far away. `prices["pear"] -: 1;` reads it too, so it's a problem as well; `prices["pear"]: 2;` gives it a value, adding the item.
- **`get` asks first:** `prices.get("pear")` gives the item, or `nothing` when there's no pear, and `prices.get("pear", 0)` gives `0` instead. An item that holds `nothing` is there: `scores[1]` in `[10, nothing]` is `nothing`, and `??` gives a fallback for it.
- **Going through keys and values together** uses the `key` type, which holds text, a state's option, a whole number or a module:

```
loop (key k, int price in prices) {
    print("{k} costs {price}");
}
```

When every key is a module of one kind, the loop can name it so: `loop (Goblin g, int n in loot) { … }`, each key checked to be a `Goblin` as it's taken out.

**Array tools.** Tools that give a list give a new one, with positions from 0; the original keeps its keys and order:

| Tool | Gives |
| --- | --- |
| `enemies.find(Enemy e => e.hp < 5)` | a new list of the items the rule says yes to |
| `enemies.first(Enemy e => e.hp < 5)` | the first item the rule says yes to, or `nothing` |
| `enemies.any(Enemy e => e.hp < 5)`, `.all(…)` | whether any, or every, item gets a yes |
| `enemies.count(Enemy e => e.hp < 5)` | how many get a yes (`count()` with no rule counts them all) |
| `scores.sort()` | a new list from smallest to largest, or alphabetically: capitals don't count, and æ, ø, å come after z |
| `enemies.sortBy(Enemy a, Enemy b => a.hp < b.hp)` | a new list, `a` before `b` whenever the rule says yes |
| `scores.sum()`, `scores.min()`, `scores.max()` | added up; the smallest; the largest |
| `scores.first()`, `scores.last()` | the first and last item, or `nothing` when it's empty |
| `scores.shuffle()` | a new list in a random order; `scores.shuffle(dice)` with a generator of your own (section 9) |
| `scores.has(value: 20)` | whether any item is that value (`has(key: 2)` asks about a key) |
| `units.convert(Unit u => u.at)` | a new list of what the rule turns each item into, in order: every unit's place |
| `units.sum(Unit u => u.cost)` | what the rule gives for each item, added up |
| `units.min(Unit u => u.at.distanceSquared(me))`, `.max(…)` | the item the rule gives the smallest (or largest) number for: the nearest unit; `nothing` when there are none |
| `scores.reverse()` | a new list, back to front |
| `owners.keyOf(goblin)` | the key of the first item, in the order added, that is that value, as `==` compares, or `nothing` |
| `units.slice(start, stop)` | a new list of the items from position `start` to position `stop`, both included, counted from 0 in the order added: `[10, 20, 30, 40].slice(1, 2)` is `[20, 30]` |
| `names.join(", ")` | every item as text, with `", "` between each two: `"Ann, Bo, Cy"` |

```
Array(Vector3) spots: units.convert(Unit u => u.at);
int total: units.sum(Unit u => u.cost);
Unit nearest: units.min(Unit u => u.at.distanceSquared(me));
print(names.join(", "));          -- Ann, Bo, Cy
print(scores.reverse());          -- [30, 10, 40], and scores is still [40, 10, 30]
print(scores.keyOf(30));          -- 2
print(scores.slice(0, 1));        -- [40, 10]: positions 0 and 1
print(scores.slice(1, 5));        -- [10, 30]: up to the end
```

- **`convert` is what other languages call `map`.** Cas doesn't use that word, because a Cas array is already a map: every item has a key. `convert` says what it does: each item is converted into something else. The new list holds what the rule gives, so its type comes from the rule (`Array(Vector3)` for `u => u.at`), or from the variable it goes into. A rule written in braces doesn't say what it gives, so that list goes into a variable of its type: `Array(Vector3) spots: units.convert((Unit u) { return u.at; });`.
- **Rules skip items that are `nothing`,** as `find` does. A rule that gives `nothing` for an item puts `nothing` in the new list. `sum`, `min` and `max` need a number from the rule for every item: `nothing` stops the program, and the message shows `?? 0`.
- **`min` and `max` with a rule give the item, not the number,** so the nearest enemy is one line; the first of several that tie. Without a rule, they give the smallest and largest item, as before.
- **`reverse` and `slice` move items without looking at them,** so items that are `nothing` stay, as `nothing`. Like `sort`, each gives a new list, and the original keeps its items, keys and order. `slice` includes its stop, as it does for text, and runs as far as the list goes; a start past the end, or a stop before the start (even one below 0), gives an empty list, and a start below 0 is a mistake, or stops the program.
- **`keyOf`** gives a `key`; for a list, it's a whole number: `int at: scores.keyOf(30) ?? -1;`.
- **`join`** puts text in as it is, `nothing` as no text (as joining text does), and anything else as `print` shows it: `[1, 2, 3].join("+")` is `"1+2+3"`. It works on every array, in the order added, whatever its keys.

**Tables** are arrays of data blocks: each item is a row, and each value in the data block a column.

```
data Item {
    string name;
    int amount;
}

Array(Item) bag: [
    "sword": { name: "Sword", amount: 1 },
    "apple": { name: "Apple", amount: 5 },
];

bag["apple"].amount -: 1;
Array(Item) food: bag.find(Item i => i.amount > 2);
```

**Grids** hold values in rows and columns, for tile maps and boards. A grid is made with its width, its height and the value every square starts with:

```
Grid(int) tiles: Grid.filled(20, 10, 0);    -- 20 wide, 10 high, all 0
tiles[3, 4]: 1;
print(tiles.width(), tiles.height());

loop (int x, int y, int tile in tiles) { … }
```

Reading a square outside the grid is a problem, as a key that isn't there is: `tiles[25, 3]` in a grid 20 wide stops that piece of code. `tiles.get(x, y)` gives the square, or `nothing` outside the grid, and `tiles.get(x, y, 0)` gives `0` instead.

## 11. Loops

`loop` does every kind of repeating:

```
loop { … }                                  -- forever, until stop
loop 3 { … }                                -- three times
loop (hp > 0) { … }                         -- while the question says yes
loop (Mood m in Mood) { … }                 -- each option of a state (not groups)
loop (int i: 0; i < 10; i +: 1) { … }      -- counting
```

- `stop;` leaves the loop, and `skip;` jumps to the next round.
- **Counting** has three parts, split by `;`: a new variable to count with, the question that keeps the loop going, and the change after each round.
- **Each round has its own copy of the counting variable,** as of every variable made inside a loop: a method, timer or waiting code made in a round keeps that round's value. The change at the end of a round is made to the next round's copy.
- `loop (int s in scores)` goes through each value of an array (section 10). An array of methods is gone through the same way, with the method's type: `loop (method() step in steps) { step(); }` (section 13).

## 12. print and return

`print( … )` shows a value:

```
print("Hello");
print(lives);
```

`print(lives)` shows `nothing` when there's no value, though `nothing` joined into text is empty (section 9).

**Everything shows as it's written,** so printing is a quick way to look inside: a module shows its name, then its state and fields in braces, and a data block its name and values. Text inside them shows in quotes, a method kept in a field as `method`, and a destroyed module as `nothing`. Values in text (`"{goblin}"`) show the same.

```
print(goblin);      -- Goblin { state: Calm, hp: 10, name: "Grub" }
print(sprint);      -- Move { speed: 9.0, clip: "sprint" }
print(pack);        -- [Goblin { state: Calm, hp: 10, name: "Grub" }, Goblin { … }]
```

- **A module already being shown shows as `…`,** so a goblin whose `friend` is a goblin whose `friend` is the first never goes round for ever.
- **Modules inside modules show three deep;** a fourth one in shows only its name: `Box { inside: Box { inside: Box { inside: Box { … } } } }`.

`return` gives a method's value back and ends the method. A plain `return;` leaves a method that gives nothing back.

## 13. Modules and methods

A `module` describes a thing: its fields, written straight in it, and its methods. Cas has no `class` or `object`: a module is both.

```
module Dog {
    string name: "Rex";
    int hp: 10;

    method bark() {
        print(name + " says woof!");
    }
}
```

**A module is a template, or, written `single`, one of a kind:**

- **`module`: a template.** Each `new` makes a separate thing from it. The braces set fields; any field not mentioned keeps its starting value.

```
Dog pet: new Dog { name: "Bo" };
pet.bark();
print(pet.name);
```

- **`single module`: one ready-made thing, used by its name.** There's only ever one, made before the first line of the file runs.

```
single module Game {
    int score: 0;

    method addPoint() {
        score +: 1;
    }
}

Game.addPoint();
```

- **`new Game` on a single module is a mistake,** pointed out before the program runs: there's only one, used by its name. To make many, take out `single`.
- **`new` can make a module from a blueprint** kept in a value, as well as from a module's name: `new k`, `new pool[n]`, or anything that gives a blueprint, in brackets: `new (blueprints.first())`. See "Blueprints" below.
- **Using a template by its name** (`Dog.bark();`) is a mistake too, except for its static fields and methods (below). The message shows how to make one and use that, or, when nothing makes one with `new`, says to write `single module Dog` if there's only ever one.
- **`single` goes only in front of `module` or `assembly`.**
- **A module a host puts on its things** (section 18) is a template, one for each thing.
- `.` reads a field and calls a method: `pet.name`, `pet.bark()`.

### Fields: written straight in the module

A module's **fields** are written straight in it, one to a line, each with its type, its name and its starting value: `int hp: 10;`. Its fields, `init`, methods, `update`, `enter`, `exit`, events and links can come **in any order**; fields are often written first, but a field below a method works the same.

```
module Goblin {
    int hp: 10;
    private int rage: 0;

    method growl() {
        rage +: 1;
    }

    static int count: 0;
}
```

- **Everything a field can have works here:** hints and `group "…";` headings (below), `private`, `static` and `lock` in front, a part with no value in an assembly, and, in a module built on another, a field given a new starting value written short (`cost: 7;`, below). The module's own state is chosen here too: `state: Mood.Calm;`.
- **Starting values are worked out in the order the fields are written,** each time a module is made, before its `init` runs, wherever `init` is written.
- **Code that does something never goes straight in a module:** setup goes in `init`, and code for another time in a method or an `update` block. A line like `print("a goblin is made");` written straight in a module is a mistake that shows it moved: "`print("a goblin is made");` is code straight inside the module. Code that should run when a goblin is made goes in `init`: `init { print("a goblin is made"); }`. Code that should run at another time goes in a method or an `update` block." Code that waits (`wait 1;`) is shown in an `async` method instead, since `init` can't wait.
- **`hp: 5;` straight in a module** gives a field of the module it's built on a new starting value (below). In a module not built on another, or one whose field it isn't, it's a mistake saying a field needs its type, `int hp: 5;`, or, if it's meant as setup, to put it in `init`: `init { hp: 5; }`.
- **Until Cas 0.28, fields went in a `has { }`.** It's a mistake now that shows the lines to write: "Fields go straight in the module now, with no `has { }` around them (Cas 0.28): take out `has {` and its `}`, and write `int hp: 10;` and `private int rage: 0;` on their own." `cas format` never changes it by itself, since it leaves a file with mistakes as it is.

### self: the module itself

Inside a module's own code, **`self`** is the module whose code is running: this very goblin, not goblins in general. Its fields and methods can be used by name alone (`hp -: 1;`); `self` is for when the module itself is needed, as a value:

```
event Died(Goblin who);

module Goblin {
    int hp: 10;

    init {
        World.foes.add(self);        -- the world keeps a list of every goblin
    }

    method setHp(int hp) {
        self.hp: hp;                 -- the field, set from the value of the same name
    }

    method bool isMe(Goblin other) {
        return other == self;
    }

    method die() {
        send Died(self);             -- whoever hears it knows which goblin died
        destroy self;                -- heard first, with the goblin still whole
    }
}
```

- **It can be used in the module's own code:** its methods, `init`, `update`, `enter` and `exit`, its fields' starting values, its links, and the blocks made on the spot and timers written in any of these, which keep it (`after 2 { destroy self; }`).
- **It works anywhere a module value does:** in arrays (`World.foes.add(self)`), fields of other modules (`World.leader: self;`), events (`send Died(self);`), `==` (`other == self`), methods kept as values, questions (`is self like Wizard? then { … }`, `is self can Hittable? then { … }`, after which it counts as a Wizard, or can Hittable's methods too, in the `then` block) and `link self.Hurt: groan;`. It fits wherever an ability the module can is asked for: `Hittable h: self;`.
- **`self.hp` is the field `hp`,** read or set. Through `self`, the module's private fields and methods can be used too, as its own code can.
- **A method's value may have a field's name,** and then inside that method the name means the value, while `self.hp` still reaches the field: `method setHp(int hp) { self.hp: hp; }`. The same goes for the values of a block made on the spot. A variable made inside a method can't share a field's name: `int hp: 2;` there is a mistake, since it would look like setting the field.
- **Its type is the module it's written in.** In a module built on another with `like`, `self` is that module: a Wizard's `self` is a Wizard. A Hero's method running on a Wizard is checked as a Hero's (the code is written in Hero), and while running, `self` is the Wizard it really is.
- **In a single module,** `self` is the module itself, the same as its name: `self == Game` is true.
- **A static method has no `self`:** it belongs to the template, not to one module made from it, so `self` there is a mistake: "`spawnWave` is static: it belongs to Goblin, not to one goblin, so it has no `self`. Give it a Goblin to work on: `static method spawnWave(Goblin goblin)`, then use `goblin`." A static field's starting value can't use it either. **A static field or method through `self`** (`self.count`) is a mistake too: it's used with the module's name, `Goblin.count`, or by its name alone in the module's own code, `count`.
- **Outside a module's own code** (at the top of a file, in a method at the top of a file, in a `test`), `self` is a mistake: "`self` only means something inside a module's own code …".
- **`self` can't be given a value** (`self: other;` is a mistake): it always means the module whose code is running. Nor can it be a name. A module only sends its own events, so `send self.Died();` is a mistake that says to write `send Died();`.
- **A host's field is something else:** Cascade Engine's `entity` is the engine's thing the module is on, and `self` is the Cas module itself (section 18).

### Setup when a module is made

**`init { }` is optional, and is the one place for code that sets a module up.** A field's starting value can be worked out: a new module, a method's answer, a random number. They're worked out in order, each time a module is made, so a field can use the fields above it. Then `init { }` runs, once:

```
module Hero {
    Sword weapon: new Sword;      -- each hero gets a sword of its own
    int hp: Random.int(8, 12);
    int most: hp;

    init {
        print("A hero with " + hp + " hp");
    }
}
```

- **Values given with `new`** (`new Hero { hp: 5 }`) take the place of the field's own starting value, which then isn't worked out.

### Hints for a Properties panel

An editor's Properties panel shows a module's fields, to see and change them while making a game. **Hints** say how: after a field's starting value, in brackets, a **range** its number should stay in, a **tip** saying what it's for, or both, in that order. **`group "…";`** above fields puts them under a heading, until the next `group` or the module's end:

```
module Hero {
    group "Movement";
    float speed: 5 (0..10, "How fast it walks");
    int jumps: 1 (0..3);
    group "Looks";
    string name: "Ada" ("Shown above its head");
}
```

- **A range is two plain numbers with `..`,** the smaller first, only for an `int`, `float` or `bigInt` field; an `int`'s and a `bigInt`'s ends are whole numbers. A starting value written plainly must be inside it.
- **A tip is plain text,** without values in it.
- **Cas only checks them; it never keeps a value inside its range.** `hero.speed: 50;` is fine: a range is for the panel's slider, and the game's own code decides what happens.
- **A private field can have hints,** but a Properties panel doesn't show private fields, so Cas gives a hint saying so.
- Mistakes, each with the fix: a range on text, a `bool` or anything else that isn't a number; a range the wrong way round (`10..0`); a point in a whole number's range (`0.5..2` on an `int`); a starting value outside the range; a tip with values in it; `group` outside a module, an empty group name, and a group with no fields after it.
- **`init` can't wait,** and a module built on another with `like` gets its `init`, unless it has one of its own, which replaces it, as methods do. Its own `init` can run the one it replaced first, with `base.init();` (below).
- **A single module is made before the first line of the file runs,** so its starting values and its `init` can't use the file's variables yet. That's a mistake, with the fix: make it a field of the module instead. **A `lock` worked out from numbers is the exception:** a `lock` whose value is written out (a number, text without values in it, `true` or `false`), or worked out from numbers and other such locks holding numbers with `+`, `-`, `*`, `/`, `%`, a `-` in front and brackets, can never be anything else, so it's ready from the start, in any file:

  ```cas
  lock int tile: 16;
  lock int size: tile * 4;
  int score: 0;

  single module Bag {
      int width: size;     -- fine: 64
      int best: score;     -- a mistake: `score` has no value here yet
  }
  end
  ```

  - **The locks it uses can be in other files,** in any order: each is worked out after the locks it uses. A lock using itself, or two using each other, is never ready.
  - **Only numbers:** text joined with `+` (`lock string name: "Big " + kind;`) isn't ready, and neither is anything with a call, a list or a variable that isn't such a `lock` in it. Reading one there is a mistake saying why, with the fix: make it a field of the module, or write `lock` in front of the variable it uses if that never changes.
  - **A problem working it out** (dividing by a lock that's 0) is shown on the lock's own line, as at the top of the file: only that stops, unless `strict;`, and the lock is `nothing`.

- **Code that runs later can use them all:** `update`, a method, or a timer's block, even one written in `init`. A method that `init` calls runs at once, before they have their values, so it stops there with a problem saying the variable is nothing.

### A module's own state

A module can have a state of its own, written straight in it with the state's name in front of the option. Its own methods change it with `state: …` (where the state's name can be left out: `state: DoorState.Shut;` or `state: Shut;`, section 8), and anyone can read it:

```
state DoorState = [Locked, Shut, Open];

module Door {
    int strength: 3;
    state: DoorState.Locked;

    method unlock() {
        state: DoorState.Shut;
    }
}

Door front: new Door;
front.unlock();
print(front.state);
```

**`stateTime` and `stateOrigin`:** a module with a state of its own also has these two, kept by Cas as its state changes:

- **`stateTime`** is how many seconds it has been in its current option, a `float`, counted as the frames go (`delta`). It starts again at 0 whenever the state changes, and at 0 when the module is made.
- **`stateOrigin`** is the option it was in before its current one: `nothing` until its state first changes.
- **Setting the option it's already in isn't a change:** `stateTime` keeps counting and `stateOrigin` stays, just as no `exit` or `enter` runs then (section 14).
- **They're read like `state`:** on their own inside the module's code, and from outside with a `.` (`guard.stateTime`). They work wherever a value does: in `check`, `is`, a one-line check, `update`, `enter` and `exit`. `stateOrigin` works with groups: `stateOrigin in Mood.Awake`.
- **They can't be given a value;** a module without a state of its own has neither, and no field or method can be called either name.

```
state Mood = [Asleep, Awake [Alert, Angry]];

module Guard {
    state: Mood.Asleep;

    update Awake.Alert {
        is stateTime > 3? then {
            state: Mood.Awake.Angry;    -- alert for 3 seconds, then angry
        }
    }

    enter Awake {
        is stateOrigin == Mood.Asleep? then {
            print("*yawn*");
        }
    }
}
```

When the state changes, it's changed first, then the `exit`s run, then the `enter`s: so in `exit Asleep`, `state` is already the option it's going to and `stateOrigin` is `Asleep`, and in `enter Awake`, `stateOrigin` is the option just left.

### Who can change what

- **Anyone can read and change a module's fields:** `front.strength: 0;` works from anywhere.
- **Only the module's own methods change its state.** From outside, `front.state` can be read, but `front.state: DoorState.Shut;` is a mistake: call a method that does it, like `front.unlock();`. So whatever has to happen when the state changes can't be skipped.

### Private fields and methods

`private` in front of a field or a method keeps it to the module's own code:

```
module Goblin {
    int hp: 10;
    private int rage: 0;

    private method growl() {
        rage +: 1;
        print("Grr!");
    }

    method taunt() {
        growl();
    }
}

Goblin g: new Goblin;
g.taunt();       -- fine: taunt is Goblin's own code
g.growl();       -- a mistake
print(g.rage);   -- a mistake
```

- **The module's own code** is every method, `init`, `update`, `enter`, `exit` and starting value written in it, and in the modules built on it with `like`: they read, change and call what's private, on any module of that kind (`other.rage`), not only their own.
- **Anyone else** reading, setting or calling it, giving it with `new`, keeping a private method as a value or linking to it, makes a mistake before the program runs: "`rage` is private to Goblin: only Goblin's own methods (and modules built on it with `like`) can use it. Add a method to Goblin that does what you need."
- **A private method can be linked by the module's own code,** like any of its methods: `link Paused: growl;` written in Goblin.
- **A method that replaces a private one is private too,** and a field given a new starting value in a module built on another stays as private as it was: privacy is part of a method's head. Written short (`secret: 9;`, below), it's private without saying so; written with its type, `private` is written again.
- **`private` goes only inside a module.** At the top of a file, everything is that file's own already, and only `export` shares it with other files (section 17), so `private` there is a mistake that says so. A module's state has its own rule (above) and takes no `private`.

### Static fields and methods: shared by every one

`static` in front of a field or a method makes it belong to the template rather than to each module made from it: one value, shared by every copy, used with the module's name.

```
module Goblin {
    static int count: 0;
    int hp: 10;

    init {
        count +: 1;              -- by its name alone inside Goblin's code
    }

    static method spawnWave(int size) {
        loop size {
            Goblin g: new Goblin;
        }
    }
}

Goblin.spawnWave(3);
print(Goblin.count);             -- 3
```

- **From outside, it's used with the module's name:** `Goblin.count`, `Goblin.count +: 1;`, `Goblin.spawnWave(3);`. Through one goblin (`g.count`) is a mistake, so it's always plain that it's shared.
- **Inside the module's own code, it's used by its name alone,** as any field or method is.
- **A static method has no goblin of its own,** so it can't use one goblin's fields, methods, state or events by name alone: "`spawnWave` is static: it belongs to Goblin, not to one goblin, so it has no `hp`. Give it a Goblin to work on: `static method spawnWave(Goblin goblin)`, then use `goblin.hp`." A static field's starting value can't use them either.
- **Starting values are worked out as the program starts,** before the first line of the top of the file runs and before single modules are made (so a single module's starting values can use them), module by module in the order they're written (in a program of several files, the files in the order they run). Like a single module's, they can't use the file's variables yet, except a `lock` worked out from numbers (above).
- **A module built on Goblin with `like` shares Goblin's static fields and methods:** one `count` for both, written in Goblin, so `Orc.count` is `Goblin.count`. It can't write its own field or method of the same name, and can't replace a static method.
- **A static field works wherever a field does:** with `lock` and `private`, in a tween (`tween Goblin.speed: 0 over 1;`) and in text (`"{Goblin.count} goblins"`). `new Goblin { count: 3 }` is a mistake, since `new` gives one goblin's own fields.
- **A static method linked in a module's own `link`** (`link Paused: announce;`) is linked once, however many goblins are made, since linking the same event to the same method twice links it once.
- **A single module has no `static`:** there's only one, so everything in it is shared already, and `static` there is a mistake. A part (a module field with no value in an assembly) can't be static either, since each assembly has its own.

### Building on another module: like

`like` makes a module that builds on another:

```
module Hero {
    int hp: 10;

    method attack() {
        print("Swing!");
    }
}

module Wizard like Hero {
    method attack() {
        print("Fireball!");
    }
}
```

- A Wizard has everything a Hero has: its fields, its state and its methods.
- **A field the module it's built on has can be given a new starting value,** written short, with its name and value only: the field is the same one, so it keeps its type, `private` and `lock` from there.

```
module Card {
    int cost: 1 (0..10, "What it costs to play");
    int attack: 1;
    int health: 1;

    method arrival(Game game) { }
}

module LichKing like Card {
    cost: 7;
    attack: 5;
    health: 7;

    method arrival(Game game) {
        print("The Lich King rises");
    }
}
```

- **It works however far up the field is written** (`module Ghoul like Undead`, where Undead is built on Card), and the nearest module giving it a starting value wins.
- **Its hints are kept** (section "Hints for a Properties panel"): the range, the tip and the group, unless it writes its own (`cost: 7 (5..10);` replaces the range and keeps the tip). Its starting value must be inside whichever range it has.
- **Written with its type** (`int cost: 7;`), it works as before; its type must be the one it has there, and it says everything itself, its hints too.
- **Mistakes, each with the fix:** a short field the module it's built on doesn't have ("`cots` isn't one of Card's fields, so it can't be given a new starting value here. Did you mean `cost`? To add a new field, give its type: `int cots: 7;`."), a short field in a module not built on another (a field needs its type), and one whose name is a static field or a method up the chain, as with the typed form.
- A method with the same name replaces the Hero's: a Wizard's `attack()` casts a fireball.
- A Wizard fits anywhere a Hero is asked for: `Hero h: new Wizard;`.
- **Asking what something really is:** `is hero like Wizard? then { … }` says yes when `hero` is a Wizard, or built on one. **In the `then` block, `hero` counts as a Wizard,** as long as the block doesn't give it another value, so a Wizard's own fields and methods can be used: `hero.cast();`.
- **Each module decides for itself** whether it's a template or single. Building on a template doesn't change that: `single module Boss like Enemy` is one of a kind even though Enemy is a template.
- **Nothing is built on a single module:** it has no copies to share with, so `module Pup like Game`, when Game is single, is a mistake that says to make Game a template first.

### base: the version that was replaced

Inside a module built on another with `like`, `base.attack()` runs the version of `attack` the module replaced: the one written in the module it's built on, or further up if that one didn't write its own.

```
module Wizard like Hero {
    init {
        base.init();             -- Hero's init first
        print("A wizard");
    }

    method attack() {
        base.attack();           -- Swing!
        print("Fireball!");
    }
}
```

- **It works for methods and `init`.** `base.init();` goes inside the module's own `init`, which replaces the one it's built on. `update`, `enter` and `exit` run by themselves, so `base` can't run them: to share their code, put it in a method both call.
- **It takes values and gives back what the method does,** like any call: `return base.armour() + 1;`. An `async` one runs alongside, or is waited for with `await base.rest();`.
- **Mistakes, each with the fix:** `base` in a module not built on another, naming a method the module it's built on doesn't have, `base` in a static method (it has no module of its own), and `base.hp`: fields are never replaced, so a field is used by its name alone.

### Abilities: what a module can do

An `ability` lists methods that very different modules can all have, so they can be used the same way. A crate, a goblin and a door can all be hit, though nothing else about them is alike:

```
ability Hittable {
    method hit(int damage);
}

module Crate can Hittable {
    int strength: 3;

    method hit(int damage) {
        strength -: 1;
    }
}

module Goblin like Enemy can Hittable, Burnable {
    method hit(int damage) { … }
    method burn() { … }
}

Array(Hittable) things: [crate, goblin];
loop (Hittable h in things) {
    h.hit(3);                    -- each one's own hit
}
```

- **An ability lists methods' heads only,** each ending with `;`: their values (with default values, if any), the type they give back, and `async` for one that waits. No insides, no fields and no events: each module that has it keeps its own. For a value every one of them has, list a method that gives it back (`method int health();`).
- **`can` after a module's name promises its methods,** after `like` when there's one: `module Goblin like Enemy can Hittable, Burnable`. The module must have every method the ability lists, **with the same head**: the same values, with the same names, types and defaults, giving back the same type, and `async` if it is there. It can write a method itself or get it from the module it's built on with `like`. Each one missing, or written differently, is a mistake before running that shows the head to write.
- **A private or static method doesn't keep the promise:** an ability's methods are there for anyone to call, on each module that has it.
- **A module built on another with `like` can everything that one can.** A single module can have abilities too, and is used where one is asked for by its name: `Hittable h: Ground;`.
- **An ability can build on others with `can`:** `ability Burnable can Hittable { method burn(); }` lists `hit` and `burn`, and a module that can Burnable can Hittable too.
- **An ability is a type,** like a module's name: for variables, fields, arrays, events, a method's values and what it gives back. Any module that has the ability fits, and `nothing` does too. `==` asks whether two are the very same module.
- **Only the ability's methods can be used through it:** `h.hit(3)`, or `h.hit` kept as a value. Its fields, or other methods of the module inside, are a mistake that says to ask first what it really is.
- **Asking:** `is thing can Hittable? then { thing.hit(1); }` says yes when `thing` has the ability. **In the `then` block, `thing` can use Hittable's methods too,** as well as everything it had already, as long as the block doesn't give it another value. `is h like Goblin? then { … }` asks what a module kept as an ability really is, and in its `then` block `h` counts as a Goblin.
- **An ability isn't a module:** there's nothing in it to make with `new`, to use by its name, to build on with `like`, or to be an assembly's part. Each of these is a mistake that says what to write instead.
- **Abilities are shared between files** with `export` and `import`, like modules.

### Default and named values

A method's value can have a default, used when the call leaves it out:

```
method hit(int damage: 1) { … }

goblin.hit();         -- damage is 1
goblin.hit(5);
```

A call can name its values, in any order, so long calls can't be mixed up. A call names all of them or none:

```
spawn(x: 3, y: 5);
spawn(y: 5, x: 3);    -- the same
```

### Methods kept as values

A method can be kept in a variable and passed around, so one method can be given a rule to follow (a sort order, a filter). Its type is written like a method's head without a name, and it gets a value with `:` like anything else: a block made on the spot, or an existing method.

```
method int(int n) triple: (int n) { return n * 3; };
method int(int n) pick: doubleIt;            -- an existing method

print(triple(5));      -- 15, called like any method
pick: triple;          -- swap what's inside

method int apply(method int(int n) rule, int value) {
    return rule(value);
}
```

**A block made on the spot names its own values,** in brackets before it, so the line explains itself:

```
method int(int n) triple: (int n) { return n * 3; };
Array(Enemy) weak: enemies.find((Enemy e) { return e.hp < 5; });
```

**`async` methods can be kept as values too,** with `async` in front of the type. Called, one runs alongside and gives its `Task`; with `await`, the caller waits for it:

```
async method() step: openGate;
Array(async method()) steps: [openGate, wave, closeGate];
await step();
```

**Methods kept in an array** are called straight from their item, or gone through with a loop whose variable has the method's type:

```
loop (async method() step in steps) {
    await step();
}
await steps[0]();                   -- one item, called
actions["jump"]();                  -- by its key
```

Calling an item that is `nothing` is a problem while the program runs, like any other use of `nothing`.

**A one-line block** gives back a single value with `=>`, with no brackets or braces of its own: its values, `=>`, then what it gives back.

```
Array(Enemy) weak: enemies.find(Enemy e => e.hp < 5);
Array(int) ranked: scores.sortBy(int a, int b => a > b);
method int(int n) triple: int n => n * 3;
```

Anything longer than one value uses a block with `{ }` and `return`.

### Modules that take a type

A module can take a type, written in brackets after its name, so one module works for many: a pool of bullets and a pool of coins, a grid of tiles and a deck of cards. Inside it, the name in the brackets (`T`) stands for the type, anywhere a type goes:

```
module Pool(T) {
    Array(T) free: [];

    method add(T thing) {
        free.add(thing);
    }

    method T take() {
        T last: free.last();
        free.remove(key: free.count() - 1);
        return last;
    }
}

Pool(Bullet) bullets: new Pool;
bullets.add(new Bullet);
Bullet b: bullets.take();        -- known to be a Bullet before running
Pool(int) numbers: new Pool;
```

- **The type is given where it's used,** in brackets after the module's name: `Pool(Bullet)` for a variable, a field, a method's value or what it gives back, `Array(Pool(Bullet))`, `method int(Pool(Card) p)`. Any type fits: `Pool(int)`, `Pool(Array(string))`, a data block, a state.
- **`new Pool` takes the type from where it goes:** the variable (`Pool(Bullet) p: new Pool;`), the field, the method's value it's given to (`fill(new Pool)`), what a method gives back, or an array's items. Where nothing says which, like `print(new Pool)`, it's a mistake with the fix: "write the type on the variable it goes in: `Pool(Bullet) pool: new Pool;`". Braces work as always, with `T` filled in: `Pool(Bullet) p: new Pool { free: [b] };`.
- **More than one type,** split by `,`: `module Pair(K, V) { … }`, used as `Pair(string, Card)`.
- **A limit,** as for a blueprint: `module Deck(T like Card)` takes only `Card` or a module built on it, and `module Targets(T can Hittable)` only one that can `Hittable`. Inside, a `T` then has what every one of them has: `c.cost`, `t.hit(3)`. `Deck(Rock)` is a mistake saying what `T` must be.
- **Inside, a `T` is its own type:** only another `T` or `nothing` fits one, so what the module gives back is always the type it was given. Without a limit, a `T` could be any type, like `int`, so it has no fields or methods to use; the mistake says to give it a limit.
- **`is x like T?`** works inside when `T` has a limit, since it's then always a module.
- **Building on one:** `module BulletPool like Pool(Bullet) { … }` builds on a filled-in one, and `module Stack(T) like Pool(T) { … }` takes a type and builds on the module filled in with it.
- **Shown as text** with its type: `Pool(int) { free: [4] }`. It's saved like any module.
- **Mistakes, each with the fix:** the module used without its type (`Pool p;`), the wrong number of types, a type given to a module that takes none, a limit not kept, `like` with an ability or `can` with a module in the brackets, a type's name already used by a state, module, data block or ability, `single` on a module that takes a type (it's one thing), and an assembly taking one (not yet).

### Blueprints: a module's name as a value

Until Cas 0.24 a blueprint was called a `Kind`; `Kind` is now an ordinary name again, and `Kind(Card)` or a plain `Kind` used as a type, when the program has no state, module or data block called `Kind`, is a mistake that says it's written `Blueprint` now: "`Kind` is now written `Blueprint` (Cas 0.24): `Blueprint(Card) b: …;`."

A **`Blueprint`** holds the name of a module, so a method can be told which module to look for, and a module can be made from it. In a method's head, a `Blueprint K` lets `K` stand for that module's type in the rest of the head and inside the method:

```
ability Component {
    method string label();
}

module Health can Component { int hp: 10; method string label() { return "health"; } }
module Mana can Component { int mp: 5; method string label() { return "mana"; } }

module Entity {
    Array(Component) parts: [];

    method K get(Blueprint(Component) K) {
        loop (Component part in parts) {
            is part like K? then {
                return part;
            }
        }
        return nothing;
    }

    method bool has(Blueprint(Component) K) {
        return get(K) != nothing;
    }

    method Array(K) all(Blueprint(Component) K) { … }
}

Health h: other.get(Health);      -- known to be a Health before running
print(h.hp);
```

- **`Blueprint` takes any module; `Blueprint(Component)` only those that fit `Component`:** for an ability, modules that can it (or are built on one that can); for a module, that module or one built on it with `like`.
- **Called with a module's name written as it is** (`other.get(Health)`), the call gives exactly that module, a `Health`. Written in quotes, a number, or a module that doesn't fit is a mistake with the fix: "`e.get` takes the name of a module, written as it is, with no quotes: `e.get(Health)`.", "`Rock` can't `Component`, so `e.get` can't take it: … Give `Rock` the ability: `module Rock can Component { … }`."
- **Blueprints can be kept:** `Blueprint(Component) k: Health;`, `Array(Blueprint(Component)) blueprints: [Health, Mana];`, `k == Health`, `print(k)` shows `Health`. A call given a kept blueprint gives the broad type, what every module it might name fits: `Component c: other.get(k);` (for a plain `Blueprint`, a value checked when it's put into a typed place, as one from a plain `Array` is).
- **`new` makes a module from a kept blueprint:** `Card c: new pool[Random.int(0, pool.count() - 1)];`, or `Blueprint(Card) k: LichKing; Card c: new k;`. It's made as `new LichKing` makes it (starting values, `init`, `enter` for the option it starts in), and its type is the broad one, as for a call given a kept blueprint: `Card` for a `Blueprint(Card)`. Ask what it really is afterwards: `is c like LichKing? then { … }`. A lone name after `new` is a module's name when there's a module of that name, and otherwise the value of that name; an item of an array of blueprints is written straight after (`new pool[n]`); anything else that gives a blueprint goes in brackets (`new (blueprints.first())`, `new (pick())`), since `new Runner.top` still reads `top` from the new Runner.
- **Fields in braces** (`new k { health: 3 }`) are those of the broad type, `Card`'s, with the same mistakes as `new Card { … }`: a private one from outside, a static one, one it doesn't have. A plain `Blueprint` doesn't say which fields its module has, so braces with one are a mistake: write `Blueprint(Card)`. Neither does a `Blueprint` of an ability, which lists only methods: `Blueprint(Playable) k` gives a `Playable` with `new k`, without braces.
- **A plain `Blueprint`** gives a value checked when it's put into a typed place, as a value from a plain `Array` is: `Card c: new k;` stops plainly while running when `k` names a module that isn't a Card.
- **Inside the method taking it, `new K` gives exactly a `K`:** `method K make(Blueprint(Component) K) { return new K; }`, so `Health h: make(Health);`.
- **What a method gives back may be `nothing`,** as any module value may: `get` finding no Health gives `nothing`, so ask first, `is h != nothing? then { … }`.
- **Inside the method, `K` is its own type:** its fields and methods are those of what it fits (`Component`'s), and it fits where that's asked for. Only another `K`, `nothing`, or a value asked first with `is part like K? then { … }` fits a `K`, so what a call gives back is always the module it named. `is part like k?` works with a blueprint kept in a variable too.
- **Mistakes, each with the fix:** an ability or a single module as a blueprint (a single module is one thing, used by its name; a blueprint names a template), `Blueprint(…)` naming something that isn't a module or ability, a plain `Blueprint` where a `Blueprint(Component)` is asked for, a `Component` returned as a `K` without asking first, `K` written outside its method, `new` given something that isn't a blueprint (`new blueprints`, an array of them: "name the item, `new blueprints[0]`"), and fields in braces after a plain `Blueprint` or a `Blueprint` of an ability.
- **A blueprint is saved by its module's name** (section 15), but isn't kept in a data block: it names one of the program's modules, which only lives while it runs.
- **In a host,** a method of the host's library receives a blueprint as the module's template, and a field holding a blueprint is read and written as the module's name (section 18).

### nothing

`nothing` means "no value here": a target that's gone, a best time not set yet. **Any variable or field can hold `nothing`,** whatever its type. A key that isn't in an array is different: reading it is a problem (section 10), and `get` asks first.

```
Enemy target: nothing;
int bestLap: nothing;

is target != nothing? then {
    target.hit(5);
}
is bestLap == nothing? then {
    print("No lap yet");
}
```

- **Using `nothing` is a problem while the program runs:** maths with it, comparing it with `<` or `>`, reading a field of it or calling a method on it. The message names the variable and the line: "lives is nothing, so 1 can't be taken from it", and the piece of code it happened in stops (section 16).
- **`print` shows the word `nothing`,** so it's easy to spot while looking for a problem, and so do arrays and data blocks shown as text, for their missing items. Joined into text, `nothing` is empty: `"Hi " + name` is `"Hi "`.
- Ask first with `is x == nothing?` or `is x != nothing?`. No mark is needed on a variable that might hold `nothing`.

Everything callable is a method: inside a module, or on its own. The type it gives back comes first, and is left out when nothing comes back. Its values are typed.

```
method int doubleIt(int value) {
    return value * 2;
}

method greet(string who) {
    print("Hello, " + who);
}
```

### Assemblies: modules built from parts

An `assembly` is a module built from other modules, its **parts**, and it owns them. A module field with no value is a part: it's made together with the assembly.

```
assembly House {
    Door front;
    Door back;
    Alarm alarm;
    int visitors: 0;

    link front.Opened: alarm.ring;
    link back.Opened: alarm.ring;
}

House home: new House;      -- makes the house, its two doors and its alarm
home.front.open();          -- the alarm rings
```

- **Parts are made with the assembly,** without `new`, and belong to it.
- **Links written in an assembly** connect its own parts, for every assembly made.
- **An assembly is a kind of module,** so it can have fields, methods and a state of its own too, and assemblies can be parts of other assemblies: a Town with Houses.
- A module field given a value (`Player owner: nothing;`) isn't a part: the assembly only points at it.

### Removing a module: destroy

`destroy` removes a module from the game:

```
destroy goblin;
```

- **Events it sent are heard first,** while it's still whole: an event still waiting that it sent, or that carries it (`send Died(self); destroy self;`, or `send Killed(goblin); destroy goblin;`), is heard as `destroy` happens, in the order sent, so a listener gets the module as it was and can read its fields (`who.hp`). Other events wait for their usual time. After `destroy self;`, every event its own code sent is heard then, in the order sent, as that code ends there.
- **`exit` runs next** for the option it's in, the inner option first, then the outer ones, while it's still whole, and what it sends is heard before the module goes. Its waiting code stops as it goes.
- **Then it's gone for everyone,** listeners too: a listener that kept it (`World.dead.add(who);`, `World.last: who;`) finds it gone afterwards, as below, and a listener's `destroy who;` changes nothing, since it's already going.
- **Everything it owns goes with it:** an assembly's parts, its links (in both directions) and its waiting code.
- **Every variable and field that held it holds `nothing` afterwards,** so nothing can use a module that's gone by mistake: `is goblin == nothing?` says yes.
- **It leaves every array that held it,** as if removed with `remove`: the other items keep their keys, and `count()` and loops no longer find it. Where it's an array's key, its item goes the same way. A grid square that held it holds `nothing`, since a square can't be removed.

**`destroy self;`** removes the module whose code is running, as `destroy` does, and **the rest of its own code running stops there, quietly,** with no message:

- The method it's written in stops, and so do the module's own methods that called it, out to the code that called into the module (another module's code, the top of the file, a timer's block), which carries on: after `goblin.hit(5);` at the top of the file, where `hit` calls `die()`, which destroys it, the next line runs. A method that gives something back gives `nothing`.
- In the module's own `update`, `enter`, `exit`, linked method or timer's block, that whole piece of code stops, as destroying a module always stops its own work.
- In a block made on the spot, that block stops.
- **A line after `destroy self;` in the same block never runs,** and gets a hint before running: "This line never runs: `destroy self;` above it (line 30) ends this code. …"
- **When the module is already being destroyed** (`destroy self;` in an `exit` that runs because it's being destroyed), nothing happens a second time, and the rest of that `exit` still stops. In an `exit` that runs because its state changed, it's destroyed as usual.
- **A `try` doesn't catch it:** it isn't a problem.

### Data blocks

A `data` block is a named group of plain values: no methods, no state, nothing it does. Its shape is written once:

```
data Move {
    float speed;
    string clip;
}
```

It's used like any other value, in variables, fields and events:

```
Move sprint: { speed: 9, clip: "sprint" };

module Hero {
    Move move: { speed: 5, clip: "walk" };
}

event Moved(Move how);
print(sprint.speed);        -- 9.0
```

- **It holds plain values:** numbers, text, `true`/`false`, vectors, rotations, colours, state options, `nothing`, other data blocks, and arrays and grids of them. Not modules, and not methods.
- **It's copied when handed over,** like a number: to a variable, a field, a method, an event, a save, another file or the engine. The arrays and grids it holds are copied along with it. Changing a copy never changes the original. To share one set of values between several places, use a module instead: modules are shared, data is copied.

```
data Bag {
    Array(string) items;
}

Bag mine: { items: ["sword"] };
Bag yours: mine;
yours.items.add("apple");      -- mine still holds only the sword
```

**Attaching data to a state** gives each of its options its own values, while the state itself stays a plain list:

```
state Pose = [Idle, Run, Fighting];

attach Move: Pose {
    Idle:     { speed: 0,   clip: "idle" };
    Run:      { speed: 6.5, clip: "run" };
    Fighting: { speed: 4,   clip: "fight" };
}

sprite.play(pose.clip);     -- the current option's clip
float s: Pose.Run.speed;    -- 6.5
```

- **Every option gets a value,** as every `check` covers every option: one left out is a mistake that names it. A group (section 8) needs no values of its own.
- **Options inside options** take any value they don't give themselves from their outer option, so an inner option can change just one: `Run.Fast: { speed: 10 };` keeps `Run`'s clip.
- **A state can have several data blocks attached** (`Move`, `Sound`…). Two attached blocks with a value of the same name is a mistake, so `pose.speed` always means one thing.
- **Attached values are fixed:** `Pose.Run.speed: 3;` is a mistake. They're the same for everything in that option, so a change would reach every character at once; a change for one character lives on that character instead (`float slow: 1;` in its module).

## 14. Reacting over time

### update: every frame

While the game runs, `update` blocks run once every frame. A module with a state of its own gives each option its own `update`, and only the one for its current state runs:

```
state Phase = [Calm, Fighting];

module Hero {
    float hp: 10;
    float stamina: 5;
    state: Phase.Calm;

    update Calm {
        hp +: 1 * delta;          -- heal slowly
    }

    update Fighting {
        stamina -: 2 * delta;
    }
}
```

- **`delta`** is the time since the last frame (in a host with its own clock, one step: section 18), in seconds, so movement and timers run at the same speed however fast the game draws. `dt` is the same thing, for short.
- **`update { }` without an option** runs every frame for a module without a state of its own. In a module with a state, it covers every option no other `update` covers.
- **Options inside options:** `update Battle` also runs during `Battle.Melee` and `Battle.Ranged`, unless one of them has its own `update` (written with its path: `update Battle.Melee { }`). The most precise one wins.
- An option with no `update` covering it runs nothing every frame.

### enter and exit: once, when the state changes

`enter` runs once when a module comes into an option, and `exit` once when it goes out of one:

```
module Hero {
    enter Fighting {
        print("Draws sword");
    }

    update Fighting {
        stamina -: 2 * delta;
    }

    exit Fighting {
        print("Sheathes sword");
    }
}
```

- **In order:** going from Calm to Fighting, `exit Calm` runs first, then `enter Fighting`, and from the next frame `update Fighting`.
- **Options inside options:** going from `Battle.Melee` to `Battle.Ranged` runs `exit Battle.Melee` and `enter Battle.Ranged`, but not `exit Battle` or `enter Battle`: the module never left Battle. Going from Calm to `Battle.Melee` runs `enter Battle`, then `enter Battle.Melee`.
- An option with no `enter` or `exit` runs nothing when the state changes.
- **Setting the option it's already in changes nothing:** no `exit` or `enter` runs, and `stateTime` keeps counting (section 13).
- **Changing the state ends the `enter` it's in,** where the change is, since the module has left that option. So a line after it could never run, and is a mistake before running that says where to put it: above the change, or in the other option's `enter`.

```
enter Waking {
    save();                -- before the change
    state: Awake;
}
```

  Moving to another option inside its own (`state: Awake.Calm;` in `enter Awake`) isn't leaving, so that `enter` goes on.
- **`destroy`** runs `exit` for the option the module is in, the inner option first (section 13).

### Events: event, send, link and unlink

A module can tell others that something happened: an **event**. It declares its events with `event`, and tells with `send`:

```
module Door {
    event Opened();

    method open() {
        send Opened();
    }
}
```

Who hears it is set up with `link`, which connects one module's event to another module's method. `unlink` cuts that connection:

```
link front.Opened: alarm.ring;      -- when front's Opened happens, alarm.ring() runs
unlink front.Opened: alarm.ring;    -- not any more
```

- **Any method can be linked.** It needs nothing special, so the same alarm works with a door, a window or a tripwire.
- **`:` here means "make this link active".** One event can be linked to several methods: a new `link` adds to the others rather than replacing them. This is a trial, like `:` for values.
- **Linking the same event to the same method twice links it once,** so the method still runs once each time the event is sent.
- **Linked methods run right after the code that sent the event has finished,** never in the middle of it, so nothing changes under the sender's feet. The one exception is a module being destroyed: events it sent, or that carry it, are heard as `destroy` happens, before it goes, so they're heard with it whole (section 13, "Removing a module: destroy").
- **Linking to an event or method that doesn't exist** is a mistake, caught before the program runs.

**Events can carry values,** and are linked to a method that takes the same ones:

```
module Sword {
    event Hit(int damage);
    method swing() {
        send Hit(5);
    }
}

link sword.Hit: goblin.takeDamage;  -- goblin.takeDamage(5) runs
```

**Game-wide events** are written outside any module. Anyone can send one, and links go to the event itself, whoever sent it:

```
event Paused();

send Paused();                      -- from anywhere
link Paused: menu.show;
```

**A `link` written inside a module** is made for every one of that module, as soon as it exists. So hundreds of enemies hear an event without being linked one by one:

```
module Enemy {
    link Paused: freeze;            -- every Enemy freezes when Paused is sent

    method freeze() { … }
}
```

### Waiting: wait, async and await

`wait` lets one piece of code pause while the rest of the game carries on. A method that waits is marked `async`:

```
module Gate {
    async method openForAWhile() {
        print("Gate opens");
        wait 2;                  -- only this method pauses, for 2 seconds
        print("Gate closes");
    }
}
```

**Waiting until something is true** asks a question inside braces, and goes on as soon as the answer is yes:

```
wait { is hp <= 0? }
wait { is door.state == DoorState.Open? }
```

**Calling an `async` method:** with `await`, the caller waits for it to finish; without, it runs alongside and the caller goes straight on.

```
module Lever {
    async method pull() {
        await gate.openForAWhile();    -- waits for the gate
        print("Lever resets");
    }
}

lever.pull();                          -- runs alongside
```

- **A method that waits, or awaits, must be marked `async`.** Leaving the mark out is a mistake, caught before the program runs, and the message names the method and the line that waits. So adding a `wait` to one method points at every method that now needs marking.
- **`await` only works in an `async` method, in `enter` and `exit` (below), and at the top of a file.**
- **`enter` and `exit` can wait without a mark:** nothing calls them by hand, so Cas runs them alongside by itself.
- **States stop waiting code.** Code started in `enter Fighting`, and anything it starts, stops waiting for good when the module leaves Fighting. When a module is gone, all its waiting code stops.
- **`update` can't wait.** It runs every frame, so a `wait` there would pile up a new paused copy each frame; it's a mistake, and the message says to wait in an `async` method, or in `enter`, instead.
- **A linked method that's `async`** runs alongside when its event is sent.

**A time limit on waiting:** `or after` gives up after that many seconds, and the code goes on either way:

```
wait { is door.state == DoorState.Open? } or after 5;
```

**Tasks:** calling an `async` method without `await` gives back a `Task`, which can be kept, stopped, or waited for later:

```
Task opening: gate.openForAWhile();
opening.stop();                    -- stops it where it is
await opening;                     -- or waits for it to finish

await all(openA, openB, openC);    -- until all of them have finished
await first(openA, openB);         -- until the first has; the others keep going
```

**`await` works at the top of a file too,** outside any method, for small scripts and tests.

### Timers: after and every

`after` runs a block once, a number of seconds from now; `every` runs it again and again. Neither pauses the code around it:

```
after 2 {
    door.close();
}

every 0.5 {
    spawnEnemy();
}
```

- **They belong to where they were made,** like waiting code: a timer made in `enter Fighting` stops when the module leaves Fighting, and a module's timers stop when it's destroyed.
- **Kept in a `Timer`, they can be stopped by hand,** and asked how long is left:

```
Timer spawning: every 0.5 { spawnEnemy(); };
print(spawning.left());     -- seconds until it next runs
spawning.stop();
```

### Cooldowns

A `Cooldown` is a wait-before-again: "can fire again in 0.3 seconds".

```
module Gun {
    Cooldown reload: 0.3;

    method fire() {
        is reload.ready()? then {
            shoot();
            reload.start();       -- not ready again for 0.3 seconds
        }
    }
}
```

- `ready()` says whether it's ready, `start()` starts it again, and `left()` gives the seconds left.
- A new cooldown starts out ready.

### Tweens: sliding a value

`tween` slides a value to a new one over a number of seconds, instead of jumping there:

```
tween door.at: [0, 5, 0] over 1.5;
tween hp: 0 over 2 ease Ease.Out;
await tween camera.zoom: 2 over 0.5;     -- waits until it's there
```

- **Works on** `int`, `float`, vectors, rotations and colours. An `int` is rounded at each step, and **a rotation turns the short way round.**
- **Slides anything that can be set with `:`:** a variable at the top of the file, a module's field, an array's item, a vector's part, a data block's value, or one inside those: `tween hero.at.y: 2 over 1;`, `tween scores[0]: 100 over 1;`. Not a variable made inside a block, which is gone when its block ends while the tween goes on.
- **Easing** is optional and shapes the slide: `Ease.Linear` (the default, even speed), `Ease.In` (starts slow), `Ease.Out` (ends slow), `Ease.InOut`, `Ease.Bounce`, `Ease.Elastic` and `Ease.Back` (overshoots a little, then settles).
- **It runs alongside** the code around it; `await tween …` waits until the value has arrived (inside an `async` method, `enter` or `exit`).
- **A new tween on the same value replaces the old one,** and tweens belong to where they were made, like timers.

**Easing as a tool:** each way to slide is a tool too, for code that slides things itself. It takes how far through, from 0 to 1, and gives how far along: mostly 0 to 1 as well, though `Back` and `Elastic` go a little past.

```
float along: Ease.Out(time / 0.5);         -- ends slow
icon.size: Maths.lerp(1, 2, Ease.Back(t));  -- grows, overshoots a little, settles
```

A number below 0 is taken as 0, and above 1 as 1.

**Going round again:** after `over` and `ease`, a tween can say how many times it slides:

```
tween light.glow: 1 over 0.2 repeat 3;                          -- three times, starting over each time
tween door.at.y: 0.5 over 0.3 back and forth;                   -- there and back again
tween bob.y: 1 over 0.8 ease Ease.InOut back and forth forever; -- up and down until stopped
```

- **`repeat 3`** slides three times in all, jumping back to where it started each time, and ends where it was going. The count is a whole number, 1 or more, and can be worked out: `repeat waves + 1`.
- **`back and forth`** makes each time there and back, so it ends where it started. Going back plays the slide backwards, so an `Ease.In` way there is an `Ease.Out` way back. With `repeat 3`, it goes there and back three times.
- **`forever`** never stops by itself: a new tween on the same value replaces it, `stop()` stops it (below), and it ends with the module or state it belongs to. While one slides, `cas run` keeps going, as it does for an `every` timer.
- **The parts go in that order:** `over`, then `ease`, then `back and forth`, then `repeat` or `forever`.
- **`await tween … forever` is a mistake,** since it would wait for ever, and the message says to leave out `await` or give a count. A `forever` tween over 0 seconds is a mistake too.

**A tween as a value:** a tween can be kept in a `Tween`, to stop it or wait for it later, as a `Task` is:

```
Tween opening: tween door.at: [0, 5, 0] over 1.5;
opening.stop();          -- stops it where it is: the door stays where it got to
is opening.done()? then { print("Not moving"); }
await opening;           -- or waits until it's there
```

- `stop()` stops it, leaving the value where it's got to; `done()` says whether it's no longer sliding: it arrived, was stopped, or was replaced by a new tween on the same value.
- `await` waits until it's done, and goes straight on when it already is. `all( … )` and `first( … )` take tweens as well as tasks.
- Waiting for a `Tween` that slides `forever` and hasn't been stopped stops the program with a plain message, since it would never end.
- A `Tween` can't be saved, as a `Task` can't.

### Smooth following: Spring

A `Spring` moves a value smoothly towards a target that may move, as a camera follows a player. It keeps how fast it's going between frames, so a target that jumps or turns gives a smooth chase, never a jump. It's made from about how many seconds it takes to catch up:

```
module Camera {
    Vector3 at: [0, 5, -10];
    Spring smooth: 0.3;       -- catches up in about 0.3 seconds

    update {
        at: smooth.follow(at, hero.at + [0, 5, -10], delta);
    }
}
```

- **`follow(now, target, delta)`** gives where `now` gets to after `delta` seconds: put it back in the value it follows. It works on numbers (giving a `float`) and vectors.
- **It never goes past the target,** and it slows down as it arrives: the quickest it can be without overshooting and coming back.
- **`reset()`** takes away its speed, for when the value jumps somewhere new (a camera cut): the next `follow` starts from rest.
- **0 seconds** follows straight to the target. A number below 0 is a mistake.
- **One spring follows one value:** it keeps that value's speed, so two values need two springs. It's shared, not copied, like a `Cooldown`, and a save can't hold one.

### Ending the program: quit

`quit;` ends the program, from wherever it is: `cas run` ends, and in the engine, the game closes.

```
method leave() {
    Save.write("slot1", progress);
    quit;
}
```

## 15. Saving and loading

`Save` keeps values between plays, each under a name of your choosing:

```
data Progress {
    int level;
    int coins;
}

Save.write("slot1", progress);
Progress p: Save.read("slot1");     -- nothing if there's no such save
is Save.has("slot1")? then { … }
Save.delete("slot1");
```

- **What can be saved:** numbers, text, `true`/`false`, vectors, rotations, colours, state options, blueprints (by their module's name), data blocks and arrays of them, and modules.
- **A save's name** is 1 to 64 letters, digits, spaces, `_` and `-`, in any language, so a player can name their own (`"Day 3"`, `"Åses gård"`). Capitals don't matter: `"Slot1"` and `"slot1"` are one save. A name Windows keeps for itself can't be used, since no file there can have it: `con`, `prn`, `aux`, `nul`, and `com` or `lpt` with one digit after it (`com1`, `lpt9`, and `com¹`, `com²`, `com³`), whatever the capitals and spaces at the end. `"console"` and `"com10"` are fine. A name written out that won't do is a mistake before running; one worked out stops the program, each saying why and showing one that would do.
- **Saves hold values only, never what's happening:** timers, tweens, tasks and waiting code are never saved, so loading a save made in the middle of a cutscene doesn't resume the cutscene.
- **Reading a save whose values don't fit** the type it's read as gives `nothing`, never half a value.

**Saving a module** keeps its fields, its parts inside it, and its state's option:

```
Save.write("hero", hero);
Hero h: Save.read("hero");     -- a new Hero, with the saved values
Save.read("game", Game);       -- a single module, put back in place
```

- **Every field is kept,** private and locked ones too, but not static ones, which belong to the template, not to one module. **Parts** are saved inside it, with their own fields and parts.
- **A field holding another module comes back as `nothing`,** and an array of modules comes back empty (a grid of them the same size, every square `nothing`): a save holds values, and another module is a living thing of its own. The `Save.write` line gets a hint before running naming each such field. To find it again, save a value that names it, like its name.
- **Reading makes a new module without running its `init` or `enter`:** its values are put in as saved, and it's in its saved option as if it had been there all along, `stateTime` counting from 0 and `stateOrigin` `nothing`. A `Cooldown` field starts as written, ready, and a method kept in a field as written; a field holding a `Timer` or a `Task` is `nothing`.
- **A module changed since the save:** a field it gained starts as written, and a saved field it no longer has is left out.
- **A save of another module** read as a `Hero` is a problem while running, naming the module the save holds. A module built on a Hero (`like`) can be read as a Hero.
- **A single module** is never made a second time: `Save.read("game", Game);` puts the save back into it, and works for any module already made (`Save.read("hero", hero);`). A missing save, or one that doesn't fit, changes nothing.
- **An array with a module as a key** can't be saved: key it by something that can, like the module's name.

### Values as JSON text: Json

`Json` turns values into **JSON** text and back: the text most programs and websites use to hand data to each other. It's for data files, settings, mods, and the web. `Json.write(value)` gives the text; `Json.read(text)` reads it back as the type of the place it goes, as `Save.read` does:

```
state Mood = [Calm, Angry];
data Item {
    string name;
    int price;
}

module Shopkeeper {
    string name: "Bo";
    Vector2 at: [3, 4];
    Array(Item) stock: [];
    private int mood: 5;
    state: Mood.Calm;
}

Shopkeeper bo: new Shopkeeper;
bo.stock.add({ name: "rope", price: 3 });
string text: Json.write(bo);
print(text);

Shopkeeper copy: Json.read(text);
print(copy.name, copy.at, copy.stock[0].price);

Item web: Json.read('\{"name": "lamp", "price": 12, "colour": "red"\}');
print(web);

Item broken: Json.read('\{"name": "lamp", "price": "ten"\}');
print(broken);
end
```

```
{"state":"Calm","name":"Bo","at":{"x":3.0,"y":4.0},"stock":[{"name":"rope","price":3}]}
Bo [3.0, 4.0] 3
Item { name: "lamp", price: 12 }
main.cas, line 26: Warning: Json.read gave nothing: `price` should be a whole number (int), but the text has "ten". Check the text, or ask `is broken != nothing?` before using it.
nothing
```

(Braces in text are values, section 9, so JSON written straight in the code puts `\` before each: `'\{"price": 12\}'`. Text read from a file or the web needs nothing.)

**What `Json.write` writes,** with no spaces:

| Value | JSON |
| --- | --- |
| numbers, text, `true` and `false` | as they are: `12`, `2.5`, `"Bo"`, `true` (a `float` always with its point: `3.0`) |
| `bigInt` | text, `"123456789012345678901234567890"`, since most other programs lose digits of numbers that big |
| `nothing` | `null` |
| vectors and rotations | their parts by name: `{"x":3.0,"y":4.0}`, with `"z"` for a `Vector3` or a `Rotation` (in degrees) |
| colours | `{"r":1.0,"g":0.5,"b":0.0,"a":1.0}` |
| a state's option | its name as text: `"Calm"`, and `"Awake.Wary"` for an option inside another |
| a blueprint | its module's name: `"Ogre"` |
| a data block | an object of its values |
| an array keyed 0, 1, 2 … | a list: `[10,20,30]` |
| any other array | an object, each key written as text: `{"sword":3,"apple":5}`, `{"0":10,"2":30}` for whole numbers, `{"Mood.Calm":1}` for an option (its state and name) |
| a grid | a list of rows, top row first: `[[0,0,0],[0,0,5]]` for a grid 3 wide and 2 high |
| a module | an object of its fields, `"state"` first for its own state, and its parts inside, each as an object |

- **A module's private fields aren't written,** nor its static ones, which belong to the template. Timers, tasks and tweens aren't (they're what's happening), nor cooldowns, springs and methods kept as values (they start as written when it's read). Saving still keeps private fields.
- **A field holding another module is written as `null`,** an array of them as `[]`, and a grid of them with every square `null`, as a save keeps them, and the `Json.write` line gets the same hint before running that `Save.write` gets. An array or grid of modules, a plain `Array`, an array with a module as a key, methods and what's happening can't be written at all: each is a mistake with the fix.

**Reading:**

- **The type comes from where it goes:** `Item web: Json.read(text);`, `Array(int) scores: Json.read(text);`, `Hero h: Json.read(text);`. Where there's none, it's a mistake showing the typed form.
- **Reading a module makes a new one without running its `init` or `enter`,** in the option `"state"` names, as reading a save does. A module that's an ability can't be read (the text doesn't say which module to make), and a single module is never made again: `Json.read(text, Game);` puts the text's values into it instead, and works for any module already made (`Json.read(text, bo);`). Put into a module already made, fields holding other modules keep what they hold; a new one has them `nothing` or empty, as from a save.
- **A name the text has that the type doesn't is passed over quietly,** since web data often has more than a game needs. **One the text leaves out keeps its starting value** (`nothing`, in a data block), and `null` gives `nothing`.
- **An object's names become an array's keys:** a whole number written plainly (`"12"`) is that number, a state's option by its state and name (`"Mood.Calm"`) is that option, and anything else is text.
- **When the text doesn't fit,** because it isn't JSON at all, or a value is of the wrong type anywhere in it, `Json.read` **gives `nothing`, never half a value,** and shows a warning (section 16) naming the line and the first thing wrong, with where it is in the text (`items[2].price`). Into a module, nothing in it changes. Ask before using what it gave: `is broken != nothing? then { … }`.

## 16. Finding problems

### When something goes wrong

A mistake Cas can see before running, like a misspelt name or a `check` missing an option, stops the program from starting, with a message for each. A problem that only shows while running, like using `nothing`, reading a key an array doesn't have, or reading the wrong type out of a plain `Array`, shows a message naming the file, the line and what went wrong, and **stops only the piece of code it happened in:** the method, the linked method, that frame's `update`, the timer's block or the waiting code. The message is shown once for each line, and the game carries on.

**`strict;` at the top of `main.cas`** makes any problem stop the whole program, and say why:

```
strict;
import Hero from "hero";
…
```

It goes on the very first line of `main.cas`, the file a game starts from, and counts for every file. `cas test` always stops a test at its first problem, so a problem fails the test either way.

**A warning** is shown the same way, with `Warning:` after the line, when something went wrong that the code can carry on from: `Json.read` given text that doesn't fit, which gives `nothing` (section 15). A warning stops nothing, even with `strict;`, and a `try` doesn't catch it. It's shown once for each line and message, at most ten different ones for a line, and in `cas test` it doesn't fail the test.

`try` catches such a problem, with or without `strict;`, so the rest of the code around it carries on:

```
try {
    Progress p: loadOldSave();
    p.level +: 1;
} error (string message) {
    print("Couldn't load: " + message);
}
```

If anything in the `try` block goes wrong, the rest of it is skipped and the `error` block runs, with the message.

### assert

`assert` says something must be true at that point. If it isn't, that's a problem, shown with the line, or with your own message, like any problem (above):

```
assert hp >= 0;
assert lives <= maxLives, "more lives than the maximum";
```

### Tests

A `test` is a small check of your own code, with a name saying what it shows. Tests don't run in the game; they run with `cas test`, which lists each one as passed or failed:

```
test "a hero can't go below 0 hp" {
    Hero h: new Hero;
    h.hit(99);
    assert h.hp == 0;
}
```

## 17. Sharing between files: export and import

Nothing in a file is shared unless it's exported, and another file uses it only once it's imported. `export` goes in front of anything: a module, an assembly, a state, a data block, an event, a method or a variable.

```
-- file: enemies.cas
export module Goblin { … }
export state Mood = [Calm, Angry];
module Helper { … }               -- not exported: only this file can use it
end

-- file: level.cas
import Goblin, Mood from "enemies";
Goblin g: new Goblin;
end
```

- **`export all;`** at the top of a file exports everything in it.
- **`import all from "enemies";`** imports everything a file exports.
- **A file is named without its ending,** and by its folder when it's in one: `import Path from "tools/paths";`.
- **Libraries** are brought in with the same `import`, by their name (below).
- Importing a name the file already has, or the same name from two files, is a mistake, as is importing something that isn't exported: the message says which file to add `export` to.
- **An exported variable is shared:** every file that imports it sees, and can change, the same value.

**Libraries** are other people's Cas (or your own, shared between games), copied into the game. A library is a folder with its own `main.cas`, which exports what the library shares. A game keeps its libraries in a **`libraries` folder next to its `main.cas`**, and uses one by its name:

```
game/
  main.cas
  enemies.cas
  libraries/
    cas-kit/
      main.cas          -- export module Button { … }
      parts/frame.cas
    maths-kit/
      main.cas

-- file: main.cas
import Button, Window from "cas-kit";
import all from "maths-kit";
```

- **A name with no `/` is a library** when the game has one of that name in `libraries/`; otherwise it's a file, as always. Having both a file and a library of one name (`cas-kit.cas` beside `main.cas`, and `libraries/cas-kit/`) is a mistake saying which is which.
- **A library shares what its `main.cas` exports,** as any file does. Importing anything else from it is a mistake that lists what it shares.
- **A library's own files name each other from the library's folder:** in `libraries/cas-kit/main.cas`, `import Frame from "parts/frame";` is `libraries/cas-kit/parts/frame.cas`. A library can't import the game's files.
- **A library can use another library** by its name, found in the game's `libraries/` folder: each library is there once, however many use it.
- **A library's top-of-the-file code** runs once, when it's first imported, in the order files are imported, as any file's does.
- **`strict;` is the game's to say:** only the game's `main.cas` decides it. A library's `strict;` has no effect, and `cas check` gives a hint saying so.
- **Mistakes, each with the fix:** a library that isn't there ("`cas-kit` isn't in this project's `libraries/` folder, … For a library, copy the library's folder to `libraries/cas-kit/`."), a library folder without a `main.cas`, a library named like the host's own library (section 18), and a library's file named by its path (`import … from "libraries/cas-kit/main"`): a library is brought in by its name.

## 18. Running inside a host

Cas stays small: the language is the same wherever it runs. A program that runs Cas, such as a game engine, is its **host**, and adds what it needs as its own library, never as new words in the language.

- **A host's library is brought in with `import`,** like any other file: `import Input, Action from "game";`. What it holds (modules, states, methods) is described in the host's own documents, not here. A game's own library of the same name (`libraries/game/`) is a mistake: `import … from "game"` couldn't tell them apart.
- **A host can put modules on its own things,** and give those modules fields of their own, filled by the host and named in its documents. They're used like any other field. Those modules are templates, one for each thing, so a single module can't use a host's fields.
- **`self` is always the Cas module,** wherever it runs: in a module a host puts on one of its things, `self` is that module, and the host's own field for the thing (Cascade Engine's `entity`) is the thing it's on. The host's stand-ins for its own things are never `self`.
- **A host's methods can take blueprints** (section 13): Cascade Engine's library writes `method K get(Blueprint K)`, and the host's own version of it receives the module named, as its template, and gives back one of those modules or `nothing`.
- **A host's `async` methods can be answered later** (since 0.37): heavy work, such as finding paths for a thousand units, runs in the engine, on its own threads, and only the code that awaits it waits: `Array(Vector3) path: await World.findPath(at, target);`. Nothing is new for game code: it's an `async` method like any other, with `await`, `Task`, `all` and `first`. The code goes on as the frame after the engine's answer begins, in the order the engine answered. When the engine can't do the work, that's a problem on the `await`'s line, as any problem in that code would be (a `try` catches it). Code that stops waiting (stopped, its state left, its module destroyed) lets the engine drop the work. How a host does it is in its documents and Cas's (docs/host-api.md).
- **A host can run frames on its own clock,** in steps of the same length, so a game plays the same however fast the screen draws. `delta` is then always one step's length.
