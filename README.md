# Cas

**The Cascade Scripting Language**

Cas is the programming language for making games in **Cascade Engine**. The engine draws the world, runs the physics and plays the sound. Cas is where you write what the game *does*: how an enemy thinks, what happens when the player opens a door, when a timer runs out or a level is won.

It's built around **states**, because games are full of them: a goblin is calm, alert or angry; a door is locked, shut or open; a game is in its menu, playing or paused. In Cas you name those states and say what happens in each one, and Cas keeps track of the rest.

```
state Mood = [Calm, Angry];

module Goblin {
    int hp: 10;
    state: Mood.Calm;

    method hit(int damage) {
        hp -: damage;
        state: Angry;
        print("Ouch! {hp} hp left");
    }

    enter Angry {
        print("The goblin is angry!");
    }
}

Goblin goblin: new Goblin;
goblin.hit(3);
end
```

### What it's like

- **Made for games first.** Timers, tweens, cooldowns, vectors, random numbers, saving and smooth following are part of the language, not extras to find.
- **Plain and readable.** Code reads close to how you'd say it: `is hp > 0? then { … }`, `loop 3 { … }`, `wait 2;`.
- **Mistakes that help.** Every mistake says what's wrong in plain words, names the line, and shows how to write it right.
- **Quick to work with.** Save a file while the game runs and the change goes in straight away, keeping the game where it was. [Ledger](https://github.com/Rhyslos/Ledger), the code editor, knows Cas: colours, suggestions, hover, a debugger and the Cas guide.
- **Fast enough for games.** Cas is translated into [Luau](https://luau.org), the fast Lua made by Roblox, which runs it. A frame with 300 enemies thinking takes about half a millisecond.

### Where it comes from

Cas is designed by Rhyslos with Claude's help, and is a slightly matured version of [Lust](https://github.com/Rhyslos/Lust): the same spirit, tidier. It was called "Lust 3" while it had no name, and Veer until version 0.35. Only what's written in this repository's rulebook ([RULEBOOK.md](RULEBOOK.md)) is part of the language. The translator is written in Rust, and Cascade Engine runs Cas through it.

## What works today (version 0.35.0)

Version 0.35 renames the language **Cas**, the scripting language for **Cascade Engine** (decision 202, and the [changelog](CHANGELOG.md)): files end in `.cas`, a game starts from `main.cas`, and the command is `cas`. Nothing else changes. A project from before renames its `.vr` files to `.cas`.

Version 0.34 lets **a host hold a module still** (decision 201, and the [changelog](CHANGELOG.md)): `Hosted::hold` stops a module's `update`, tweens, timers and waiting code until it's let go, when they carry on as if no time had passed, while the rest of the program goes on. Cascade Engine uses it to hold the game still during a conversation. No new words in the language.

Version 0.33 makes **big programs start and reload quicker, doing exactly the same** (decision 200, and the [changelog](CHANGELOG.md)): only the code that runs often (methods, `update`, `enter`, `exit`, timers, blocks made on the spot) is made native code, not the setting up, and a reload makes again only the files that changed. A 14,000-line game starts about a tenth quicker, and a changed method goes in in about 160 ms rather than 420, from the second reload on. Every method keeps its own guard, and nothing a program does or prints changes.

Version 0.32 makes **Cas faster again, doing exactly the same**, from the speed review (decision 199, and the [changelog](CHANGELOG.md)): the runtime is made ready when Cas is built and its busiest helpers run as native code, loops read their arrays in the program's own code, destroying a module kept in a big array goes straight to it, `has` and `remove` by value compare plainly, `cas check` writes no Luau, and numbers and text are shown and compared quicker. A game's frame of 300 enemies went from 0.71 to 0.52 ms, and forty tests from 3.4 seconds to a quarter of one. It also **fixes a bug:** maths on a vector with `nothing` in a part now stops with a plain message naming the part and the line ("at's y is nothing, so at can't be added to. Give y a number first: `at.y: 0;`.") rather than Luau's own.

Version 0.31 makes **vectors, events and states faster, doing exactly the same** (decision 198, and the [changelog](CHANGELOG.md)): vector maths uses a helper for each size, Luau finds its own tools once, finished tasks hand their coroutine on, events are heard without copying their links, and frames make no new lists when nothing has ended. Events ran in about two thirds of the time, states in three quarters, and vector-heavy programs in less than half. Nothing a program prints or stops with changes.

Version 0.30 makes **programs run faster, doing exactly the same** (decision 197, and the [changelog](CHANGELOG.md)): checks for `nothing` are asked in place rather than by calling a helper, checks that can't fail are left out, loops copy their array only when it changes during the loop, and the program runs as Luau's native code. A program mixing a thousand modules' method calls with a long sum went from about 1.1 seconds to under half a second. Nothing a program prints or stops with changes. `tools/speed/speed.sh` times the speed programs in `tests/speed`.

Version 0.29 adds **comments over several lines** and **text in single quotes** (decisions 194 and 195, and the [changelog](CHANGELOG.md)), both from the review of the early decisions: `--[[ … ]]` is a comment however many lines it takes, and `'like this'` works exactly as `"like this"`. Nothing that worked before changes meaning.

Version 0.28 writes **a module's fields straight in it** (decision 193, and the [changelog](CHANGELOG.md)): `module Goblin { int hp: 10; method hit() { … } }`, with no `has { }` around them, in any order with its `init` and methods. `init { }` stays optional and is the one place for setup code; code written straight in a module, and an old `has { }`, are mistakes that show how to write them now. Programs written for 0.27 need each `has {` and its `}` taken out (see the changelog's "Changing your code").

Version 0.27 lets **a state's option be written on its own** where Cas already knows the state (decision 192, and the [changelog](CHANGELOG.md)): `mood: Busy;` for `mood: Mood.Busy;`, `state: Angry;` inside a module, `is mood == Calm?`, `mood in Awake`, `setMood(Busy)`. The full form keeps working.

Version 0.26 adds **game extras** (decisions 182 to 191, and the [changelog](CHANGELOG.md)): a **`Spring`** that follows a value smoothly (`Spring cam: 0.3;`, then `at: cam.follow(at, target, delta);`), **easing as a tool** (`Ease.Out(t)`) and `Maths.smoothStep`, **angles** the short way round (`Maths.deltaAngle`, `Maths.moveTowardsAngle`, `Maths.lerpAngle`), **vector extras** (`v.rotated(90)`, `v.reflect(normal)`, `v.perpendicular()`, `Vector3.down`, `Vector2.up` …), **looping tweens** (`… back and forth forever;`, `… repeat 3;`), **a tween as a value** (`Tween t: tween … ;`, then `t.stop();`, `t.done()`, `await t;`), **random extras** (`Random.range(2.5, 7.5)`, `Random.insideCircle()`, `Random.insideSphere()`), **random numbers of the game's own** (`Random dice: 42;`, then `dice.int(1, 6)`, saved where it's got to), **curves** (`Maths.bezier(start, bend, end, t)`) and **colour extras** (`c.r`, `a.lerp(b, t)`, `c.withAlpha(0.5)`, `Colour.fromHSV(h, s, v)`).

Version 0.25 adds **libraries** copied into a game's `libraries/` folder and used by name (`import Button, Window from "cas-kit";`), **modules that take a type** (`module Pool(T) { … }`, made as `Pool(Bullet) bullets: new Pool;`) and **number patterns in text** (`"{gold:000}"`, `"{price:0.00}"`): decisions 178 to 180, and the [changelog](CHANGELOG.md). Version 0.24 renames **`Kind` to `Blueprint`** (decision 177): a module's name as a value is written `Blueprint`, `Blueprint(Card)`, `method K get(Blueprint K)`, and `Kind` is a name again, with a plain mistake for the old word; Rust hosts change `Value::Kind` to `Value::Blueprint`. See the [changelog](CHANGELOG.md)'s "Changing your code". Version 0.23 adds **`new` from a kept blueprint** (`Card c: new pool[Random.int(0, pool.count() - 1)];` from an `Array(Blueprint(Card))`, or `new k`, giving the broad type, `Card`) and **short re-given fields** in a module built on another (`module LichKing like Card { cost: 7; attack: 5; }`, keeping each field's type, marks and hints): decisions 175 and 176, and the [changelog](CHANGELOG.md). Version 0.22.1 fixes events sent just before a module is destroyed (`send Died(self); destroy self;`, the rulebook's own example): they're now heard first, with the module still whole, rather than getting `nothing`; see the [changelog](CHANGELOG.md). Version 0.22 adds **saving modules** (`Save.write("hero", hero);`, then `Hero h: Save.read("hero");`, which makes a new one without running `init` or `enter`; a single module is put back with `Save.read("game", Game);`), **modules as array keys** (`loot[goblin]: 3;`, the item leaving with the module when it's destroyed) and **`check` on values and questions** (`check lives { when 0 => gameOver(); when 1..3 => warn(); or => { } }`, `Mood m: check { when hp <= 0 => Mood.Dead; or => Mood.Calm; };`): decisions 172 to 174, and the [changelog](CHANGELOG.md). Version 0.21 adds **`self`** (decision 171, and the [changelog](CHANGELOG.md)): inside a module's own code, `self` is the module whose code is running, so it can hand itself on (`World.foes.add(self);`, `send Died(self);`), compare itself (`other == self`), reach a field a method's value hides (`method setHp(int hp) { self.hp: hp; }`) and remove itself: `destroy self;` ends the rest of its own code running, quietly. `self` can no longer be a name. Version 0.21.1 changes `cas format`'s layout: every block with something inside now opens onto lines of its own, so `cas format --check` will report most existing files once.

Version 0.20 readies the language for Cascade Engine (decisions 162 to 165, and the [changelog](CHANGELOG.md)). Version 0.20.1 moves Cas to mlua 0.12, the engine's, and gives it to hosts as `cas::mlua` (decision 166). Version 0.20.2 adds three tools the engine asked for (decision 167): starting values for a module's fields from Rust (`Hosted::attach_with`), stable Luau helpers for a host's own Luau (`V.vector2`, `V.option`, …), and `cas info` for a program run inside a host (`cas::info::gather_hosted`).

- **Comments over several lines** (0.29): `--[[ three tents and a fire ]]`, from `--[[` to the next `]]` across lines; `cas format` keeps them exactly as written.
- **Text in single quotes** (0.29): `'Ada'`, `'{name} has {hp} hp'`, `'She said "hi"'` and `"it's"`, with `\'` for a `'` inside single quotes.
- **Fields straight in the module** (0.28): `int hp: 10;`, `private int rage: 0;`, `group "Body";`, `state: Mood.Calm;` and `cost: 7;` (in a module built on another) written straight in a module, in any order with its methods; setup code goes in `init`.
- **Options without the state's name** (0.27): `mood: Busy;`, `mood: Awake.Wary;`, `state: Angry;` in a module's methods, `return Calm;`, `Array(Mood) moods: [Calm, Busy];`, `is mood == Calm?` and `mood in Awake`, wherever Cas knows the state; where it can't (`print(Busy)`), a mistake shows the full form.
- **Game extras** (0.26): `Spring` for smooth following; every `Ease.` a tool (`Ease.Out(0.5)`); `Maths.smoothStep`, `deltaAngle`, `moveTowardsAngle`, `lerpAngle` and `bezier`; `rotated`, `reflect` and `perpendicular` on vectors, with `Vector3.down`, `.left`, `.back` and `Vector2.up`, `.down`, `.left`, `.right`; tweens that go `back and forth`, `repeat 3` or `forever`, and kept in a `Tween` to `stop()`, ask `done()` or `await`; `Random.range`, `insideCircle` and `insideSphere`; a game's own seeded `Random` with the same tools, apart from the shared one and saved where it's got to; and a colour's `r`, `g`, `b`, `a`, `lerp`, `withAlpha` and `Colour.fromHSV`.
- **Libraries** (0.25): a game keeps other people's Cas in a `libraries` folder next to its `main.cas`, each library a folder with its own `main.cas`, and uses one by its name: `import Button, Window from "cas-kit";`. A library's files name each other from its folder, and one library can use another from the game's folder.
- **Modules that take a type** (0.25): `module Pool(T) { Array(T) free: []; … }`, used as `Pool(Bullet) bullets: new Pool;`, the type given on the variable; `module Pair(K, V)`, limits (`module Deck(T like Card)`, `(T can Hittable)`), `Array(Pool(Bullet))`, and `module BulletPool like Pool(Bullet)`.
- **Number patterns in text** (0.25): `"{gold:000}"` gives `007`, `"{price:0.00}"` gives `3.50`, `"{hp:3}"` gives `  7`, and `"{d:+0}"` gives `+3`.
- **`Blueprint`, a module's name as a value** (called `Kind` until 0.24): `method K get(Blueprint(Component) K)` takes the name of a module, and `K` is that module's type in the method's head and insides, so `Health h: other.get(Health);` is known to be a Health before running. Blueprints can be kept (`Blueprint(Component) b: Health;`, `Array(Blueprint(Component))`) and asked about (`is part like K?`), and a host's methods receive them. Since 0.23, `new` makes a module from a kept blueprint: `Card c: new pool[n];`, `new b`, `new (blueprints.first())`, giving the broad type (`Card`), and `new K` inside the method taking `K`.
- **Field hints for a Properties panel:** `float speed: 5 (0..10, "How fast it walks");` and `group "Movement";`, checked before running, never clamping; `cas info` and the host's field API give them.
- **A key that isn't there is a problem while running:** `scores[9]` stops that piece of code with a message offering `scores.get(9)` (the item or `nothing`) and `scores.get(9, 0)` (a fallback); a square outside a grid too, with `tiles.get(x, y)`.
- **Words with a job in only one place are names everywhere else:** `int first: 1;`, `string error: "";`, `method bool has(Blueprint K)`; `from`, `by`, `over`, `ease`, `then`, `when`, `error`, `all`, `first`, `strict`, `can`, `group` and `has`.

Version 0.10 builds the project lead's answers to the choices made while building (decisions 118 to 134, and the [changelog](CHANGELOG.md)):

- **Modules set themselves up:** starting values can be worked out (`Sword weapon: new Sword;`, `int hp: Random.int(8, 12);`), in order, and `init { … }` runs once when one is made.
- **`is hero like Wizard? then { hero.cast(); }`:** in the `then` block, `hero` counts as a Wizard.
- **`destroy` runs `exit`** for the option the module is in, inner first; **`quit;`** ends the program.
- **Data blocks hold arrays and grids,** copied along with them.
- **States:** one `when` names several options (`when Calm, Busy { }`, `Calm, Busy: "fine"` in a one-line check); an option with options inside it is a group, never a value of its own, so a `check` needs no `when` for it; an inner option can give only some attached values.
- **Problems while running stop only the piece of code they happen in** (a method, that frame's `update`, a timer, a linked method, waiting code), shown once for each line, and the game carries on; **`strict;`** at the top of `main.cas` stops the whole program at the first problem instead.
- **Tweens slide anything that can be set with `:`** (`tween hero.at.y: 2 over 1;`, `tween scores[0]: 100 over 1;`), and rotations turn the short way round.
- **Text:** `\n` is a new line; `.upper()` and `.lower()` handle every letter; text sorts and compares alphabetically, with æ, ø and å after z; `nothing` joined into text is empty.
- **`async` methods can be kept as values** (`Array(async method()) steps`), **`Random.seed(42);`** makes random numbers repeat, and **ranges written with plain numbers count either way** (`10..1` counts down), with a hint for a worked-out one that might be meant to.

Version 0.11 runs Cas inside a host (the rulebook's section 18, decision 144), such as Cascade Engine. The language stays the same: the host adds what it needs as its own library. A host gives the translator its library, a Cas file brought in with `import` like any other, and fields every module gets; the engine, for one, gives every module `entity`, and a library holding `Input` and the game's `Action`s:

```
import Input, Action from "game";

module Walker {
    update {
        entity.position +: Input.axis(Action.Move) * 4 * delta;
    }
}
end
```

- **A host's fields are used like any other field,** filled in by the host when it puts the module on one of its things, and `nothing` until then. A module whose own code uses one is a template, which the host makes one of for each thing (since 0.17, a single module can't use one).
- **A host fills in its library's methods,** so `Input.isHeld(Action.Jump)` asks the engine, while the library's own version stands in outside it.
- **Where a vector is wanted, a list written out in a sum is one:** `at +: [1, 0] * delta;`.

Version 0.12 makes `has` and `remove` on an array say whether they mean a key or a value (decision 145), since in a list the keys are numbers too: `scores.has(key: 2)` asks about a key, `scores.has(value: 20)` about a value, `scores.remove(key: 1)` removes key 1, and `scores.remove(value: 20)` the first item that is 20. Leaving the name out is a mistake that shows both ways, and `scores.contains(20)` is now `scores.has(value: 20)` (text keeps `name.contains("Ad")`). Code written for 0.11 needs these changes: see the [changelog](CHANGELOG.md).

Version 0.13 lets a module know how long it has been in its state (`stateTime`) and where it came from (`stateOrigin`), shows modules and data blocks as they're written when printed (`Goblin { state: Calm, hp: 10, name: "Grub" }`), and adds `*:` and `/:`, smooth noise (`Maths.noise(x, y)`), weighted random picks (`Random.weighted(["sword": 1, "apple": 5])`), `Maths.inverseLerp` and `Maths.remap` (decisions 146 to 152):

```
state Mood = [Asleep, Awake [Alert, Angry]];

module Guard {
    state: Mood.Asleep;

    update Awake.Alert {
        is stateTime > 3? then { state: Mood.Awake.Angry; }
    }

    enter Awake {
        is stateOrigin == Mood.Asleep? then { print("*yawn*"); }
    }
}
end
```

Version 0.18 adds abilities (decision 160): an ability lists methods, and a module that says `can` promises to have them, so very different modules can be used the same way:

```
ability Hittable {
    method hit(int damage);
}

module Crate can Hittable {
    int strength: 3;
    method hit(int damage) { strength -: 1; }
}

module Goblin like Enemy can Hittable, Burnable { … }

Array(Hittable) things: [crate, goblin];
loop (Hittable h in things) { h.hit(3); }
is x can Hittable? then { x.hit(1); }
end
```

- **An ability lists methods' heads only** (with `async` and default values), no insides and no fields; it can build on other abilities (`ability Burnable can Hittable`).
- **A module that says `can Hittable` must have every method Hittable lists, with the same head,** written itself or got through `like`; each one missing or written differently is a mistake that shows the head to write. A module built on it with `like` can everything it can, and a single module can have abilities too.
- **An ability is a type,** for variables, fields, arrays, events and methods' values: only its methods can be used through it, and `is x can Hittable?` asks whether something has it, after which `x` can use Hittable's methods in the `then` block.
- `interface`, `trait`, `protocol` and `implements` from other languages now point to `ability` and `can`; `cas info` lists abilities and what each module can; abilities are shared between files with `export` and `import`; and reloading turns down new code in which a module no longer keeps an ability's promise.

Version 0.17 fills gaps in modules, which stay Cas's one way to describe things (decisions 156 to 159):

```
single module Game {
    int score: 0;
    method addPoint() { score +: 1; }
}

module Goblin {
    static int count: 0;      -- one value, shared by every goblin
    private int rage: 0;      -- only Goblin's own code uses it
    init { count +: 1; }
    method attack() { rage +: 1; }
}

module Orc like Goblin {
    method attack() {
        base.attack();            -- Goblin's attack, then more
        Game.addPoint();
    }
}
end
```

- **`single module`** is one of a kind, used by its name; **a plain `module` is always a template,** made with `new`. Code written for 0.16 adds `single` in front of each module it uses by its name (see the [changelog](CHANGELOG.md)).
- **`private`** keeps a field or method to the module's own code, and to modules built on it with `like`.
- **`static`** makes a field or method the template's, shared by every copy: `Goblin.count`, `Goblin.spawnWave()`.
- **A field given a new starting value in a module built on another** can be written short, `cost: 7;`, keeping the field's type, marks and hints (since 0.23); written with its type, it works as before.
- **`base.attack()`** runs the version a module built with `like` replaced, and `base.init();` the `init` it replaced.
- `cas info` marks private and static parts and single modules; the debugger shows static fields; reloading keeps their values; and a debugger's `problem` message says whether it stopped the whole program.

Version 0.16 lets an editor such as Ledger change a game's code while it runs (decision 155); the language is as in 0.15:

- **`cas run --reload`** runs a program so an editor can put new code into it while it plays, keeping its values (see [docs/reload-json.md](docs/reload-json.md)); `cas run --debug` can reload too. The editor sends `reload`, with any files not saved yet, and Cas translates the program again: with mistakes, the game goes on with the code it had, and the editor is told them. Otherwise, between two frames, every module already made uses its module's new methods and blocks from the next frame, keeping its fields, state, `stateTime`, links, timers and waiting code; new fields and variables get their starting values, ones whose type changed start again, and ones taken out go; a module in an option taken out of its state goes back to the state's first option. The top of the file doesn't run again. Cas then says what happened in plain words: what changed, was kept, started again or was taken out. Breakpoints move to the new code's lines.

Version 0.15 adds a debugger for editors such as Ledger (decision 154); the language is as in 0.14:

- **`cas run --debug`** runs a program while an editor watches and steers it, one JSON message to a line on standard input and output (see [docs/debug-json.md](docs/debug-json.md)): breakpoints in any file, pausing at any time (even in a loop that never ends, or between frames while the game waits), stepping over, into and out of methods, and the call stack and values at a pause, in Cas's names and types (`Goblin.hit`, `Goblin { state: Calm, hp: 10 }`), with huge arrays looked at a page at a time. A problem pauses the program before it's reported, so the values can be looked at as they were. Stepping over an `await` or a `wait` lets the game run on until that code goes on. Plain `cas run` is as fast as before.

Version 0.14 adds tools for editors such as Ledger (decision 153); the language is as in 0.13:

- **`cas format`** lays out Cas code in one standard way, the rulebook's own: 4 spaces for each block, `{` on the same line, one statement per line, spaces after `:` and `,` and around signs, comments kept exactly where they are, and an `attach`'s values lined up in columns. It never changes what a program does, and leaves a file with mistakes as it is. `cas format --stdin` is for an editor's format-on-save.
- **`cas info`** tells an editor what every name in a program is: where it's defined, its type, every place it's used, and what can follow its `.`, as JSON (see [docs/editor-json.md](docs/editor-json.md)). It's how an editor jumps to a definition, shows a value's type, renames a name everywhere, and suggests `goblin.hp` after `goblin.`.

Version 0.10.5 lets an engine give Cas its own seeded random numbers.

Version 0.10.4 fixes what a health check of 0.10.3 found: each round of a counting loop has its own copy of its counter, so a method or timer made in a round keeps that round's value; sums and joined text of any length, and values and blocks nested up to 200 deep, run (anything deeper is a plain mistake, never a crash); `destroy` takes a module out of every array holding it (decision 138); and a few mistakes say more plainly how to fix them (`1e3`, `-7.padded(3)`, `1 < x < 5`, "an `Owl`"). See the [changelog](CHANGELOG.md).

Version 0.10.3 makes words from other languages teach the Cas way: `class Pet { }` says Cas has no `class`, a module does that job, and shows `module Pet { … }`; the same for `object`, `struct`, `enum`, `interface`, `extends`, `else`, `switch`, `this`, `void`, `catch`, `===`, `new Pet()` and more (see the [changelog](CHANGELOG.md)). Those words can still be names.

Version 0.10.2 allows a `;` straight after any block's closing `}` (`wait { is ticks >= 3? };`), so `};` can be written everywhere; lines that set a value, like `Timer t: every 0.5 { … };`, still need theirs, and the mistake now says so.

Version 0.10.1 fixes methods kept in an array: a loop can go through them (`loop (async method() step in steps) { await step(); }`), and an item can be called straight from the array (`await steps[i]();`, `actions["jump"]();`).

Version 0.9.1 makes Cas's mistakes better at offering a fix that works as written, and corrects a few of the rulebook's examples (see the [changelog](CHANGELOG.md)). Version 0.9 makes Cas ready to download (see [Getting Cas](#getting-cas)); the language is as in 0.8. Version 0.8 brought the rest of the rulebook: saving and loading with `Save`, catching problems with `try`, `assert`, tests run with `cas test`, and programs made of several files with `export` and `import`. With it, everything in the rulebook is built. It builds on reacting over time from 0.7, the data blocks from 0.6, the arrays and game maths from 0.5, the modules from 0.4, the states from 0.3 and the basics from 0.2.

```
-- enemies.cas
export data Progress { int level; int coins; }
export module Goblin {
    int hp: 3;
    method hit(int damage) { hp: Maths.max(hp - damage, 0); }
}
end

-- main.cas
import Goblin, Progress from "enemies";

Progress p: Save.read("slot1") ?? { level: 1, coins: 0 };
p.coins +: 10;
Save.write("slot1", p);

try {
    Goblin g: nothing;
    g.hit(1);
} error (string message) {
    print("Couldn't hit: " + message);
}

test "a goblin can't go below 0 hp" {
    Goblin g: new Goblin;
    g.hit(99);
    assert g.hp == 0;
}
end
```

**The rest (new in 0.8):**

- **Saving:** `Save.write("slot1", progress);`, `Progress p: Save.read("slot1");`, `Save.has("slot1")` and `Save.delete("slot1");`. Numbers, text, `true`/`false`, vectors, rotations, colours, states' options, keys, kinds, data blocks, and arrays and grids of them can be saved, and since 0.22 modules: their fields, parts and state, read back as a new module without `init` or `enter` (`Hero h: Save.read("hero");`), or into one already there (`Save.read("game", Game);`), with fields holding other modules coming back as `nothing` (a hint names them); methods, timers, tasks and cooldowns can't, and the message says what to save instead. `Save.read` gives the save as the type of the place it goes, or `nothing` when there's no such save or it doesn't fit that type: never half a value. `cas run` keeps each save as a small JSON file in the `saves` folder of the project, written so it's never left half written.
- **`try { … } error (string message) { … }`** catches a problem while running, even one inside a method it calls or awaits, and the rest of the `try` block is skipped. A `try` can wait, and `return`, `stop` and `skip` work inside it as anywhere.
- **`assert hp >= 0;`** and **`assert lives <= 3, "too many lives";`** stop the program when what they say isn't true. Without a message, it shows the values compared: "`hp >= 0` should be true here, but hp is -3."
- **`test "what it shows" { … }`** is a check of your own code. `cas run` leaves tests out; **`cas test hero.cas`** (or a folder) runs each one in a fresh copy of the program, frame after frame when it waits, and lists it as passed or failed, with the line and the message.
- **Sharing between files:** `export` in front of a module, assembly, state, data block, event, method or variable shares it; `export all;` shares everything in a file. `import Goblin, Mood from "enemies";` and `import all from "tools/paths";` bring them in, by the file's name from the project folder without `.cas`. An exported variable is one value every file sees. Two files can each keep something of their own with the same name. Using something from another file without importing it says which file it's in and how to bring it in, and importing something that isn't exported says which file to add `export` to.
- **The project folder** is the nearest folder holding a `main.cas`, from the file's own folder upwards (or the file's own folder when there's none), so `cas check` on any file in a project, as an editor does, finds the same files `cas run main.cas` would. Mistakes and problems name their own file.

**Reacting over time (from 0.7):**

- **The frame loop:** `cas run` runs the top of the file, then frame after frame, and ends when nothing is left to happen: no `update` that runs, no timer, tween or waiting code. A game whose `update` always runs goes on until it's closed, or until it runs `quit;`. `delta` (or `dt`) is the seconds since the last frame: real time, about 60 frames a second, unless `--step` gives every frame the same length.
- **`update Calm { }`** runs every frame for a module in that option, the most precise one winning (`update Battle` covers `Battle.Melee` unless it has its own); `update { }` covers the rest, or runs every frame in a module without a state.
- **`enter Fighting { }` and `exit Fighting { }`** run once as the state changes: `exit` of the old option first, then `enter` of the new, outer options entered before inner ones, and never for an option the module stays in. A new module enters the option it starts in.
- **Events:** `event Opened();` in a module (or `event Paused();` at the top of the file, for the whole game), `send Opened();`, values (`event Hit(int damage);`), and `link door.Opened: alarm.ring;` / `unlink …`. Linked methods run right after the method that sent the event ends, in the order the events were sent. A `link` written in a module is made for every one of it. A destroyed module's links go with it, both ways; events it sent, or that carry it, still waiting are heard first, while it's whole (since 0.22.1).
- **Waiting:** `async method`, `wait 2;`, `wait { is hp <= 0? }`, `or after 5`, `await gate.open();`, calling an `async` method without `await` to run it alongside and get its `Task` (`.stop()`, `await task`), `await all(…)` and `await first(…)`, and `await` at the top of the file. `enter` and `exit` can wait without a mark; `update` can't wait.
- **States and `destroy` stop work:** what's started in an option's `enter` or `update` (waiting code, timers, tweens, and what they start) stops for good when the module leaves that option, and everything a module started stops when it's destroyed.
- **Timers:** `after 2 { … }` and `every 0.5 { … }`, kept in a `Timer` to `.stop()` or ask `.left()`.
- **Cooldowns:** `Cooldown reload: 0.3;` with `ready()`, `start()` and `left()`, ready to begin with.
- **Tweens:** `tween hp: 0 over 2 ease Ease.Out;` and `await tween …`, for `int`s (rounded each step), `float`s, vectors, rotations and colours, with `Ease.Linear`, `In`, `Out`, `InOut`, `Bounce`, `Elastic` and `Back`. A new tween on the same value replaces the old one.
- **Waiting for something nothing can change** (`wait { is door.open? }` when nothing is left running that could open it) stops the program with a plain message, instead of waiting for ever.

**Data blocks (from 0.6):**

- **A shape, written once:** `data Move { float speed; string clip; }`. A data block holds plain values: numbers, text, `true`/`false`, keys, vectors, rotations, colours, state options, `nothing`, and other data blocks, and (since 0.10) arrays and grids of them. Not modules or methods.
- **Values written in braces take their shape from where they go:** `Move sprint: { speed: 9, clip: "sprint" };`, in a variable, a field's starting value, a method's value, an array or `==`. Every value is given (`clip: nothing` for none yet).
- **Reading and changing:** `sprint.speed`, `sprint.speed: 3;`, `hero.move.speed +: 1;`, `bag["apple"].amount -: 1;`.
- **Copied when handed over:** to a variable, a field, a method or what it gives back, or an array. Changing a copy never changes the original; modules are what's shared.
- **`==` compares every value,** and a data block shows as it's written: `Move { speed: 9.0, clip: "sprint" }` (with its name since 0.13).
- **Tables:** `Array(Item)` holds rows, with every array tool (`find`, `sortBy`, `count` …) and loops, and `Grid(Tile)` holds data blocks too.
- **`attach Move: Pose { … }`** gives each of a state's options its own values, read as `pose.speed` or `Pose.Run.speed`. Every option is covered, options inside options take their outer option's values unless given their own, several blocks can be attached to one state, and attached values are fixed: a change for one character lives on that character.

**Arrays (from 0.5):**

- **One type, `Array`, for lists and maps.** `Array(int)` holds only `int`s, checked before running; a plain `Array` holds anything, and what's taken out of it is checked while running (`int x: stuff[1];` stops with a plain message if it isn't an `int`).
- **Every item has a key:** positions from 0 when written as a list (`[10, 20, 30]`), or keys you choose with `:` (`["sword": 10]`, `[Gun.Pistol: 12]`, `[1: 100, 50: 900]`, and since 0.22 modules, `[goblin: 3]`, whose item leaves with the module when it's destroyed), mixed freely. **Keys never change by themselves**, and items stay in the order they were added.
- **Reading and changing:** `scores[0]`, `prices["shield"]: 25;`, `ammo[Gun.Pistol] -: 1;`. Reading a key that isn't there stops that piece of code (since 0.20); `prices.get("pear")` gives the item or `nothing`, and `prices.get("pear", 0)` a fallback.
- **The array tools:** `add`, `remove` and `has` (each naming a `key:` or a `value:`, since 0.12), `count`, `get`, `clear`, `find`, `first`, `any`, `all`, `count(rule)`, `sort`, `sortBy`, `sum`, `min`, `max`, `first()`, `last()` and `shuffle`. Tools that give a list give a new one, numbered from 0.
- **Loops:** `loop (int s in scores)` and `loop (key k, int price in prices)`, with the `key` type for keys, or a module's type when every key is one (`loop (Goblin g, int n in loot)`).
- **Arrays of modules** (`Array(Enemy)`) work like tables of data blocks. **A destroyed module leaves every array holding it** (since 0.10.4), as `remove` would, and a grid square holding it holds `nothing`.
- **`line.split(",")`** gives the pieces of text as an `Array(string)`.
- **Grids:** `Grid(int) tiles: Grid.filled(20, 10, 0);`, `tiles[3, 4]`, `tiles.width()`, `tiles.height()`, and `loop (int x, int y, int tile in tiles)`. Reading outside the grid stops that piece of code (since 0.20); `tiles.get(x, y)` gives `nothing` there, and `tiles.get(x, y, 0)` a fallback.

**Game maths (from 0.5):**

- **Vectors:** `Vector2` and `Vector3`, written `[0, 1, 5]`, with parts `.x`, `.y` and `.z` to read and set, `+` and `-` between them, `*` and `/` by a number, the tools `length`, `normalized`, `distanceTo`, `dot`, `cross`, `lerp`, `moveTowards` and `angleTo`, and `Vector3.up`, `Vector3.forward` and `Vector3.right`.
- **Rotations** in degrees (`Rotation facing: [0, 90, 0];`), with `facing.forward()` and `Rotation.lookAt(at, target)`.
- **Colours:** `Colour orange: [1, 0.5, 0];` or `Colour sky: "#87ceeb";` (`Color` is the same type).
- **`Maths`:** `sqrt`, `pow`, `abs`, `sign`, `min`, `max`, `clamp`, `lerp`, `inverseLerp` and `remap` (since 0.13), `moveTowards`, `wrap`, `sin`, `cos`, `atan2` (angles in degrees), `noise` (smooth noise, since 0.13) and `pi`.
- **`Random`:** `int`, `float`, `chance`, `pick`, `weighted` (since 0.13), `direction` and `seed`.

Version 0.19 gives hosts, such as Cascade Engine, tools of their own, with no change to the language ([docs/host-api.md](docs/host-api.md)): a host written in Rust runs a program on its own frame loop (`cas::host::Hosted`), **puts new code in while the game runs** at a frame boundary it picks, getting back the same report an editor gets, **debugs it from Rust** (breakpoints, pausing, stepping, the call stack and values, with the game paused between frames while the host keeps drawing), and **reads and writes a module's fields by name**, with Cas's types, every write checked first and refused in plain words when it doesn't fit: for a Properties panel, and for saving a module and loading it back (`snapshot` and `restore`). `cas info` now gives each field's and variable's starting value when it's written out plainly (`"start": {"kind": "float", "value": 1.5}`).

**Modules (from 0.4):** `module Dog { … method bark() { … } }`, templates made with `new` and one-of-a-kind modules used by their names (written `single module` since 0.17), fields and methods with `.`, a module's own state that only its own methods change (with `stateTime` and `stateOrigin` since 0.13), `like`, methods kept as values (`int n => n * 3`), assemblies with parts, and `destroy`, after which a module counts as `nothing` everywhere (and since 0.10.4 leaves every array holding it). Since 0.18, abilities: `ability Hittable { method hit(int damage); }` and `module Crate can Hittable { … }`.

**States (from 0.3):** `state GameState = [MainMenu, ActiveGame [Exploration, Combat]];`, states as types, `check` and `when` covering every option (since 0.22 also `when Calm => …;`, and `check` on a whole number, text or `true`/`false` with fixed values, ranges and a required `or =>`, or with questions, the first yes winning, as a statement or giving a value), the one-line check (`mood is? Calm: "relaxed" | Angry: "furious"`), `==` for exactly an option and `in` for an option or any inside it, and loops through a state's options.

**The basics (from 0.2):**

- **Statements end with `;`,** `--` starts a comment, and **every file ends with `end`** on its last line.
- **Variables** with a type, a name and a value, set with `:`: `int`, `bigInt` (whole numbers of any size), `float`, `bool`, `string`, and states. A variable keeps its type, and `lock` keeps its value. Any variable can hold `nothing`.
- **Questions:** `is … ? then { }`, with more answers after `or is … ? then { }` and a last `or { }`.
- **Maths and comparing:** `+ - * / %` (`/` always gives a `float`), `== != < > <= >=`, `&&`, `||` and `not`, rounding with `.round()`, `.floor()` and `.ceil()`, and `+:`, `-:`, `*:` and `/:` (the last two since 0.13).
- **Text:** joining with `+`, values in text (`"{name} has {hp} hp"`), `\{` and `\}` for plain braces, and the text tools: `count`, `upper`, `lower`, `contains`, `trim`, `int`, `float`, `decimals` and `padded`.
- **`??`** for a fallback when a value is `nothing`, **`either … ? … or …`** to pick one of two values, and **ranges** (`1..6`, `10..0 by -2`) in loops and after `in`.
- **Loops:** forever, a number of times, while a question says yes, counting, through a range, and through a state's options, with `stop` and `skip`.
- **Methods on their own:** typed values, the type they give back, `return`, default values (`int damage: 1`), and named values in calls (`spawn(x: 3, y: 5)`).
- **`print( … )`** shows any value; a `float` always shows its point (`3.0`), `nothing` shows as `nothing`, and (since 0.13) a module shows its state and fields: `Goblin { state: Calm, hp: 10 }`.
- **Mistakes are found before anything runs,** every one of them at once, each with its line, in plain words, and each says how to put it right. Then: "Nothing was run." **Problems while running** (maths with `nothing`, an `int` going past its limit, dividing by 0, a `check` on `nothing`) are shown with the line, a plain message and a way forward: "lives is nothing, so 1 can't be taken from it", then how to ask about it first. Only the piece of code they happen in stops (with `strict;`, the whole program).

## Getting Cas

**The easy way: let Ledger install it.** Ledger, the editor, downloads Cas, checks it and keeps it up to date for you.

**By hand:** from [Cas's releases](https://github.com/Rhyslos/Cas/releases), download the zip for your computer: `cas-0.35.0-windows-x64.zip` for Windows, or `cas-0.35.0-linux-x64.zip` for Linux (both 64-bit). Unpack it anywhere: it holds `cas` (`cas.exe` on Windows), this README and the licence. Then run it from a terminal in that folder (`cas --version` says which version you have), or add the folder to your `PATH` to run `cas` from anywhere.

Every release comes with `SHA256SUMS`, the checksum of each zip. A checksum is a long number worked out from every byte of the file: if your download's number is the same, the file arrived whole and unchanged. On Windows, `certutil -hashfile cas-0.35.0-windows-x64.zip SHA256` shows it; on Linux, `sha256sum -c SHA256SUMS --ignore-missing`.

Versions below 1.0 are marked as pre-releases: Cas is new, and may still change.

## Using it

```
cas run hello.cas                runs a program, in real time, until nothing is left to happen
cas run --step 0.016 hello.cas   every frame lasts exactly 0.016 seconds, so a run repeats exactly
cas run --frames 600 hello.cas   stops after 600 frames at most
cas run --debug hello.cas        runs it for an editor's debugger (JSON on standard input and output)
cas run --reload hello.cas       runs it so an editor can change its code while it runs (JSON too)
cas check hello.cas              looks for mistakes, without running
cas check --json hello.cas       the same, written as JSON for editors such as Ledger
cas test hero.cas                runs the tests in a file
cas test tests                   runs the tests in every file in a folder, and the folders in it
cas format hero.cas              lays out the code in the standard way (a folder: every file in it)
cas format --check hero.cas      lists the files that would change, without changing them
cas format --stdin               lays out the code given on standard input, onto standard output
cas info hero.cas                what every name in a program is, as JSON for editors
cas info --stdin hero.cas        the same, with hero.cas's text given on standard input
cas --version                    shows which version of Cas this is
```

`--step` and `--frames` can be used together, before or after the file. With `--step`, frames don't wait for real time: a run of ten game minutes takes a moment, and gives the same result every time, which is what tests want.

`cas check --json` writes a list, one entry per mistake or hint, with `kind` (`"mistake"`, or `"hint"` for something that might be wrong but doesn't stop the program from running), `file`, `line`, `column` (both counted from 1, the column in letters) and `message`. With none it writes `[]`. Plain `cas check` shows hints as `hero.cas, line 4: Hint: …`. Checking a file checks the files it imports too, and each mistake names its own file: the file given as it was written, the others by their path from the project folder.

`cas test` runs each test in a fresh copy of the program: the top of every file runs first, as `cas run` starts it, then the test, frame after frame while it waits, every frame 1/64 of a second (`--step` changes it). Saves made in a test are kept in memory and gone after it. It lists each test as passed or failed, with what the test printed and, for a failed one, the file, the line and what went wrong:

```
hero.cas:
  passed: a hero can't go below 0 hp (line 6)
  failed: a hit takes hp away (line 11)
    | hp is 7
    hero.cas, line 15: `h.hp == 6` should be true here, but h.hp is 7.

2 tests: 1 passed, 1 failed.
```

`cas run` shows each problem while running as it happens, on its error output (`hero.cas, line 3: …`), once for each line, and the game carries on; with `strict;` at the top of `main.cas`, the first problem stops it, followed by "The program stopped." `cas test` stops a test at its first problem either way.

`cas format` lays out each file in Cas's one standard layout, taken from the rulebook's examples: 4 spaces for each block (and 4 more for a statement carried on to the next line), `{` at the end of the line it belongs to, `} or {` and `} error (…) {` together, each `when` of a `check` and its `or =>` on a line of their own, one statement per line, **every block with something inside opened onto lines of its own** (since 0.21.1: `is hp < 5? then { print("Low"); }` becomes `is hp < 5? then {`, then `    print("Low");` on the next line, then `}` on a line of its own; a block made on the spot, `fs.add(() { print(i); });`, and a timer, `Timer t: every 0.5 { … };`, open the same way, ending `});` and `};`), a space before every `{`, a space after `:`, `,`, `?` and `;` and around signs (`a + b`, `x == 1`, `=>`, `|`), none inside brackets, around `.` and `..` or after a `-` in front of a value (`-1`), an empty block as `{ }` on its line, a data block's values (`{ speed: 0, clip: "idle" }`, `new Dog { name: "Bo" }`) and `[ … ]` lists kept on their line, no spaces at line ends, never two blank lines in a row, and a new line after `end`. An `attach`'s values, one option to a line, are lined up in columns as the rulebook writes them. **Comments stay exactly where they were,** on their line, with the spaces before them; text stays exactly as written; long lines are left long. It only ever changes spaces and line breaks, never what the program does, and checks that by reading the result again: a file with mistakes that stop it being read is left as it is, with its mistakes listed. `--check` changes nothing and lists the files that would change (ending with 1 if any would); `--stdin` reads code from standard input and writes it laid out to standard output, or, when it has mistakes, writes them to the error output, nothing else, and ends with 1, so an editor keeps the text as it was.

`cas info` writes, as JSON, what every name in a program is, for editors: every name defined, with its kind, type, place and where it can be seen; every use of a name, pointing at its definition; what can follow the `.` after each module, data block and state; Cas's ready-made tools by type; and the program's mistakes, since it works even while there are some. [docs/editor-json.md](docs/editor-json.md) describes it. With `--stdin`, the file's text comes from standard input, what's in the editor before it's saved.

`cas run --debug` runs a program for an editor's debugger: the editor sets breakpoints and starts it, and Cas pauses it at a breakpoint, after a step, when asked, or when a problem is about to stop a piece of code, telling the editor the call stack; the editor asks for the values there, and says go on, step over, into or out, or stop. Everything goes over standard input and output, one JSON message to a line, and what the program prints comes as a message too. [docs/debug-json.md](docs/debug-json.md) describes it. Only the debugger's runs have the marks that make this possible, so `cas run` is as fast as ever; a debugger's run takes about 1.5 times as long.

`cas run --reload` runs a program so an editor can change its code while it runs, keeping its values; the debugger takes the same `reload` message. The editor says `reload` (with the text of any files not saved yet), and Cas translates the program again: with mistakes, the game goes on with the code it had; otherwise the new code goes in between two frames. Modules already made use the new code from the next frame and keep their fields and state; new fields and variables get their starting values; the top of the file doesn't run again; code already under way (a timer's block, a `wait`) finishes with the code it started with, calling the new. Cas tells the editor what changed, was kept, started again or was taken out, in plain words. [docs/reload-json.md](docs/reload-json.md) describes it. A `--reload` run has no debugger's marks, so code in methods and modules runs as fast as with `cas run`; only variables at the top of a file are a little slower to reach (a tight loop there about 12%).

`cas` ends with 0 when all went well, 1 when the program has mistakes, showed or stopped with a problem, a test failed, or `cas format` found a file with mistakes (or, with `--check`, a file that would change), and 2 when the command itself couldn't be carried out (no such file, or a misspelt command).

## Building it

You need [Rust](https://rustup.rs) and a C++ compiler (Visual Studio's Build Tools on Windows; `g++` or `clang` on Linux), since Luau is built along with Cas.

```
cargo build --release        makes target/release/cas (cas.exe on Windows)
cargo test                   runs every test
```

The tests are described in [tests/README.md](tests/README.md), and how the code fits together in [src/README.md](src/README.md).

**For engines:** the translator is also a Rust library. Without its default `run` feature (`cas = { …, default-features = false }`) it needs nothing but Rust's own library: `cas::translate` turns a program into Luau, which the engine runs with its own Luau after `cas::luau::RUNTIME`. Running the program runs its top of the file; then the engine calls the runtime's `V.frame(delta)` once for every frame it draws, the same step `cas run` takes, and `V.status()` says whether anything is left to happen. With the `run` feature, `cas::run::Game` does this from Rust: `Game::start`, then `game.frame(delta)` each frame, and `game.take_problems()` for the problems shown while the game carried on (a program without `strict;`). The runtime takes a third value, a function told of each such problem, and a fourth, `chance`, the engine's own random numbers (a table with `float()` and `seed(n)`), so a game plays the same every run without Cas touching the computer's clock; `V.status()` gives `"quit"` once the program has run `quit;`. **A host** (section 18) translates with `cas::project::translate_hosted`, giving a `Host`: its library (a file read through `Files`, even when nothing imports it) and the fields every module gets, each typed by a module in that library (`("entity", "Entity")`). Before running the program it may set `V.hosted`, its own versions of its library's methods, by module and method; `V.attach("Walker", { entity = … })` then puts a new module of that template on one of its things, its fields given before its `init` runs (see `src/luau/host.luau`). A program of several files is translated with `cas::project::translate`, given its files through `cas::project::Files` (from memory with `InMemory`, or the disk with `Disk`), and comes as pieces of Luau run in turn (see `src/luau/mod.rs`); `Game::start_translated` runs them. The runtime is given a store for `Save` as its second value (read, write, has and delete, by a save's name), so an engine can keep saves wherever it likes. **Since 0.19, `cas::host::Hosted` does all of this for a host from Rust,** on the host's own Luau and frame loop, and also reloads and debugs the program while it runs and reads and writes modules' fields by name: see [docs/host-api.md](docs/host-api.md). **Since 0.20.2,** a host gives starting values from Rust with `Hosted::attach_with`, makes Cas's values in its own Luau with the stable helpers (`V.vector2`, `V.vector3`, `V.rotation`, `V.colour`, `V.web_colour`, `V.option`), and gets `cas info` for a program run inside it with `cas::info::gather_hosted`. **A host uses Luau through `cas::mlua`** (mlua 0.12 since 0.20.1), never a `mlua` of its own in its Cargo.toml: one program can hold only one copy of Luau. It also sets `LUAU_CXXFLAGS = "-DNDEBUG"` in its own `.cargo/config.toml`, as Cas does, so Luau runs at full speed.

## What's here

| File or folder | What it holds |
| --- | --- |
| [RULEBOOK.md](RULEBOOK.md) | The language as decided so far. The one source of truth. |
| [DECISIONS.md](DECISIONS.md) | Every decision in one list, each with its date and reason. |
| [OPEN.md](OPEN.md) | Questions still to decide, each with a recommendation, and choices made while building. |
| [CHANGELOG.md](CHANGELOG.md) | What each version added. |
| [docs/editor-json.md](docs/editor-json.md) | What `cas info` writes, for editors. |
| [docs/debug-json.md](docs/debug-json.md) | How an editor debugs a program with `cas run --debug`. |
| [docs/reload-json.md](docs/reload-json.md) | How an editor changes a program's code while it runs, with `cas run --reload`. |
| [docs/host-api.md](docs/host-api.md) | How a host, such as a game engine, runs, reloads and debugs a program from Rust, and reads and writes its modules' fields. |
| [RELEASING.md](RELEASING.md) | How a release of Cas is made. |
| [src/](src/README.md) | The translator and the `cas` command. |
| [tests/](tests/README.md) | Test programs and the tests that run them. |
| [tools/speed/](tools/speed/README.md) | `speed.sh`, which times the speed programs in `tests/speed`, before and after a change. |
| [build.rs](build.rs) | Joins the runtime's Luau files into one before Cas is built, and turns it into Luau's bytecode once, so starting a program doesn't. |
| [.cargo/config.toml](.cargo/config.toml) | Builds Luau without its self-checks in release builds, so it runs at full speed. |
| [.github/](.github/workflows/README.md) | The checks GitHub runs on every change, and the workflow that makes a release. |
| [CLAUDE.md](CLAUDE.md) | Working notes for Claude sessions. |
| [LICENSE](LICENSE) | The MIT licence. |

## Licence

Cas is open source under the [MIT licence](LICENSE): anyone may use, change, share and sell it, as long as the copyright notice comes along with Cas's own code.

**Games and programs made with Cas belong to whoever made them,** under any licence they like, paid or free, open or closed.
