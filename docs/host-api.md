# Tools for hosts: running, reloading, debugging and reading fields from Rust

A **host** is a program that runs Cas inside itself, such as a game engine (the rulebook's section 18). Since 0.19, a host written in Rust can do everything `cas run` and an editor can, from its own code and on its own frame loop:

- **run** a program in its own Luau, calling a frame whenever it draws one;
- **put new code in while the game runs**, keeping every value, at a frame boundary it picks;
- **debug** it: breakpoints, pausing, stepping, and reading the call stack and values, without any JSON;
- **read and write a module's fields by name**, with Cas's types, for a Properties panel and for saving a game and loading it back;
- **stand in for its own things** with fields and methods of its own (since 0.20.4), and **link** one thing's event to another's method from Rust, as an editor's Links tab does;
- **do heavy work on its own threads** (since 0.37), such as finding paths for a thousand units, while the game's code that asked waits for it with `await`: [Work the engine does](#work-the-engine-does-async-methods-answered-later);
- **reach a single module by its name** (since 0.40), such as `Game.money`, to show and change it while the game plays: [Single modules](#single-modules).

Everything here is in the `cas` crate with its default `run` feature: `cas::host`, `cas::debug` and `cas::project`. `cas run --debug` and `cas run --reload` are a thin layer of JSON over the same calls ([debug-json.md](debug-json.md), [reload-json.md](reload-json.md)), so the two always behave the same.

## Use `cas::mlua`, never a mlua of your own

A host hands Cas its Luau and gets Cas's values back as Luau's own: `Lua`, `Table`, `Function`, `Value`. These come from the `mlua` crate, which carries a copy of Luau inside it, and a program can hold only one copy of Luau, so the host must use exactly the `mlua` Cas uses. Cas gives it as **`cas::mlua`** (since 0.20.1, which moved Cas to mlua 0.12): write `cas::mlua::Lua`, `use cas::mlua::{Function, Lua, Table};` and so on, and leave `mlua` out of the host's Cargo.toml.

```toml
[dependencies]
cas = { git = "https://github.com/Rhyslos/Cas" }                     # right: Luau comes with it
# mlua = { version = "0.12", features = ["luau", "vendored"] }       # wrong: a second Luau, which can't be built in
```

Luau's C++ is built by mlua's `luau0-src` crate, which since mlua 0.12 leaves Luau's self-checks (its asserts) on in release builds, about 1.4 to 1.5 times as slow. Cas turns them off in its own `.cargo/config.toml`, but Cargo reads only the top program's, so a host puts the same in its own `.cargo/config.toml`:

```toml
[env]
LUAU_CXXFLAGS = "-DNDEBUG"
```

**Native code** (since 0.30, decision 197): Cas's `run` feature turns on mlua's `luau-jit`, so the Luau Cas brings can turn code into the computer's own native code, which runs faster. Cargo joins features together, so this is the host's Luau too, on Windows and Linux alike. `Hosted::new` loads Cas's runtime ready-made, as Luau's bytecode made when Cas was built, with only its busiest helpers made native code (since 0.32; made native whole, it would take about 86 ms longer to load), then leaves native code on for what's loaded after it: the program, new code from a reload, and the host's own Luau. Of the program, only the code that runs often is made native (since 0.33; see below). When the program was translated for debugging, native code stays off, since the debugger reads each piece of code's place on the call stack, which only plain Luau keeps exactly. A host that wants plain Luau calls `game.lua().enable_jit(false)` after `Hosted::new` and before `start()`: the program and everything loaded after it is then plain Luau, doing exactly the same, only slower. What a host chooses before `Hosted::new` is replaced by it.

**Changed in 0.40** (decisions 215 and 216): one thing a host may need to do, and the rest is added.

- **A field holding one of the host's stand-ins now comes as [`Value::StandIn`](#a-stand-in-as-a-value)** `{ module, handle, thing }`, with the library module's name and the host's own handle for it, where it came as `Value::Module` before. **A host that matches every kind of `Value` adds an arm for it** (Rust says where); one that matches `Value::Module` to show a module's name shows `module` (and `handle`) instead. Writing a `Value::Module` holding a stand-in still works, so snapshots kept from before restore as they did.
- **`V.stand_in(module, is_gone, handle)`** takes the host's own handle for the thing (a number or text, such as the entity's ID), handed back with it; **`V.stand_in_handle(thing)`** reads it in Luau. New in `cas::host`: `Handle`.
- **Single modules by name:** [`Fields::single(name)`](#single-modules) and `Fields::singles()`, and in Luau `V.single(name)` and `V.single_names()`.
- **`is_gone` is asked whenever Cas reads a stand-in,** between frames too, when a host lists fields for its Properties panel: one that can only answer during a frame (because the host's world is lent to Cas only then) makes every stand-in look gone between frames, so the host gets `Nothing`. This was always so; it's said here since it's easy to miss.
- A module's Luau now makes its single modules with `V.made_single(C.Game, V.new(C.Game))`, the runtime's own, so a host can find them.

**Changed in 0.37** (decision 207): nothing a host must do; everything is added. A host can now answer an `async` method of its library **later**, from work done on its own threads: [Work the engine does](#work-the-engine-does-async-methods-answered-later). New in `cas::host`: `Pending`, `Answers`, and on `Hosted` `later`, `finish`, `finish_lua`, `fail`, `take_cancelled`, `is_waiting` and `answers`; in Luau, `V.later`, `V.finish`, `V.fail`, `V.take_cancelled` and `V.is_waiting`. The Luau Cas writes gives each module with `async` methods that give something back an `M.__gives` (the runtime's own, like `M.__methods`). `Options` and every call that was there are unchanged, so hosts written before build and run as they did; a host function given straight in `V.hosted` for an `async` method still answers at once.

**Changed in 0.36** (decision 203): nothing a host must do, but a host now sees **warnings**. A warning is something that went wrong but stopped no code: so far only `Json.read` given text that doesn't fit, which gives `nothing` (RULEBOOK section 15). It comes through the same `problem` in `Options` as a problem shown while the game carries on (or is kept for `take_problems()` without one), as a `Stop::Problem` whose message starts with `Warning: ` (`cas::run::WARNING`): `Stop::Problem { file, line: Some(12), message: "Warning: Json.read gave nothing: `price` should be a whole number (int), but the text has \"ten\". Check the text, or ask `is item != nothing?` before using it." }`. **`stop.is_warning()`** asks. A host written before 0.36 shows it as it shows problems, which reads rightly, since the message says it's a warning. Unlike a problem, a warning never pauses the debugger (no `Steer` call), stops nothing even under `strict;`, and isn't caught by `try`. It's shown once for each line and message, at most ten different ones for a line, then a note that no more from it are shown. `V.warn(message)` is the runtime's own, not one of the stable helpers.

**Changed in 0.33** (decision 200): nothing a host must do. In detail:

- **`Hosted::start` makes only the code that runs often native:** methods, `update`, `enter` and `exit`, timers' and other blocks made on the spot, and pieces of the top of a file with a loop, which Cas marks `@native` in the Luau it writes. Setting up (the rest of the top of a file, `init`, fields' starting values, modules' tables) stays plain Luau, so a big program starts quicker; frames run as fast as before. A piece with nothing marked gets an empty marked function on its first line as it loads, so Luau makes nothing else in it native; lines keep their numbers. Native code is still left on or off as the host had it: a host that turned it off with `game.lua().enable_jit(false)` still gets plain Luau, and when debugging nothing is native, as before.
- **`Hosted::reload` makes again only the files that changed:** Cas keeps the functions Luau made from each piece of the program (in the `Lua`'s app data, under a type of its own), and a piece whose new Luau is exactly what was loaded last time is run again rather than made anew, which does the very same. From the second reload, a changed method in a 14,000-line game goes in in about a third of the time. Not when debugging. The reports, kept values and everything the game does are as before.
- **A host translating with `luau::write_files` or `cas::translate` itself** gets Luau with `@native` marks in it; loaded with native code on, Luau makes only those native. Loaded with native code off, the marks change nothing.

**Changed in 0.32** (decision 199): nothing a host must do. In detail:

- **`Hosted::new` loads the runtime ready-made:** Cas's runtime is turned into Luau's bytecode once, when Cas is built (`build.rs`, using the same `mlua` as a build dependency), at Luau's optimisation level 2, and `Hosted::new` loads that rather than reading the runtime's text, so starting takes a few milliseconds less. Its busiest helpers, marked `@native` in it, are made native code as it loads; the rest stays plain Luau. When debugging, `Hosted::new` reads the runtime's text as before, with the debugger's compiler at level 0 and nothing native. Problems inside the runtime name the same lines as before.
- **A host that loads `luau::RUNTIME` itself** gets the same text as before, joined by `build.rs` now rather than in `luau/mod.rs`, with `@native` marks on its busiest helpers: loaded with native code on, Luau makes only those native, not the whole runtime as before, which took about 86 ms longer.
- **Translated programs call new helpers,** in the 0.32 runtime: loops read arrays through `V.walk`, `V.walk_full` and `V.walk_end`, and `has`/`remove` by value may call `V.has_plain` and `V.remove_plain`. The vector helpers take the vectors' names as written as extra values at the end, for a message when a part is `nothing`; a host's own calls to them, without names, get "this vector" in that message. `V.each`, the stable helper for going through an array, is unchanged.
- **Messages:** maths on a vector with `nothing` in a part now stops that code with Cas's own message, naming the part and the line, rather than Luau's own; a host told of problems (the `problem` it gives in `Options`) gets that message.

**Changed in 0.31** (decision 198): nothing a host must do. In detail:

- **Vectors are the same tables as before**, read with `.x`, `.y` and `.z` and made with `V.vector2` and `V.vector3`; what a host's methods receive and give back, `gather_hosted`, `attach_with` and `Fields` are unchanged. Translated programs now call new helpers for vector maths (`V.v3add`, `V.v2length` …), which are in the 0.31 runtime: a host that loads `luau::RUNTIME` itself always loads the one from the same Cas, so this needs nothing.
- **A host can make its Luau's built-in tools faster:** `cas run` tells Luau that its globals never change (`lua.globals().set_safeenv(true)`, before loading anything), so Luau finds `math.sqrt`, `setmetatable` and the rest once and runs the simplest in place. Events and states ran about a quarter faster with it. `Hosted::new` doesn't do this for a host, since a host's own Luau may change a global it reads, which code already loaded would then not see. A host whose Luau never changes its globals after loading code, other than by adding new ones, can call `lua.globals().set_safeenv(true)` on its `Lua` before `Hosted::new`; leave it off when debugging.

When Cas moves to a newer `mlua`, the host moves with it by taking the newer Cas, and Cas's changelog says what changed for hosts.

## Running a program: `Hosted`

```rust
use cas::host::{Hosted, Options, Status};
use cas::luau::Editing;
use cas::project::{translate_hosted_for_editor, Host};

let host = Host { library: "game".into(), fields: vec![("entity".into(), "Entity".into())] };
// For a session that can be reloaded; `debug: Some(Vec::new())` debugs it too.
let editing = Editing { debug: None, reload: false };
let built = translate_hosted_for_editor("main.cas", "main", &text, &mut files, &host, &editing);
let program = built.result.as_ref().expect("no mistakes");   // or show them

let options = Options { print: Box::new(|text| print!("{text}")), ..Options::default() };
let mut game = Hosted::new(cas::mlua::Lua::new(), program, &built.names, options)?;
// Set up the host's side here, with game.helpers() (`V`): V.hosted, its things…
game.start()?;                                    // runs the top of the file
loop {
    if !game.is_paused() {
        game.frame(delta)?;                       // update blocks, timers, waiting code, tweens
    }
    // draw, read input…
    if game.status()? != Status::Busy { break; }
}
```

- **`Hosted::new(lua, program, names, options)`** loads Cas's runtime into the host's own Luau (it takes the `Lua`), with reloading's side when the program was translated for an editor's session and the debugger's when for debugging, and turns on native code for what's loaded after it unless debugging ([above](#use-casmlua-never-a-mlua-of-your-own)). Nothing of the program runs yet, so the host can set up `V.hosted` and its own Luau first, through **`helpers()`**.
- **`Options`** says where what's printed goes (`print`), where problems and warnings go (`problem`; without it they're kept for `take_problems()`; a warning's `is_warning()` says so, since 0.36), where `Save` keeps saves (`saves`), the host's own random numbers (`chance`, anything with `float()` and `seed(n)`, so a game plays the same every run; it gives the shared `Random`'s numbers and `Random.seed`, while a game's own generators, `Random dice: 42;` since 0.26, are Cas's own and never call it), and the debugger's [`Steer`](#debugging-from-rust).
- **`start()`** runs the top of the file. **`frame(delta)`** runs one frame; it does nothing while the program is paused or stopped. **`status()`** says `Busy`, `Done` or `Quit` (waiting code stuck for good is a problem). **`quit()`** stops the program as `quit;` does.
- **`attach(module, fields)`** puts a module on one of the host's things, as `V.attach` does, and gives it back as a [`Module`](#reading-and-writing-fields).
- **`attach_with(module, fields, values)`** (since 0.20.2) does the same with starting values for the module's own fields, given from Rust as [`Value`s](#reading-and-writing-fields), before its `init` runs, as the host's `fields` are:

```rust
let goblin = game.attach_with("Goblin", host_fields, &[
    ("hp", Value::Int(4)),
    ("mood", Value::Option { state: "Mood".into(), option: "Combat.Melee".into() }),
    ("target", Value::Module(crate_.clone())),
])?;
```

Each value is checked exactly as [`Fields::set`](#reading-and-writing-fields) checks it, in the same words, and every one is checked before anything is made: a field the module doesn't have, a value of the wrong type, a static field, a part, a field given twice, or a module that can't be put on a thing (a single module, one that isn't there) is a `Stop::Problem` naming it, and no module is made and no `init` runs. Fields not given start as written. `Value::Nothing` gives a field `nothing`. A module's own state isn't a field: put it in another option afterwards with `set_state` or `load_state`.

Translating: `translate_hosted` (a plain run), `translate_hosted_for_editor` (a run that can be reloaded, and debugged when `editing.debug` is set) and `translate_hosted_for_debugging` (the same, debugging). Each takes the host's `Host`, as `translate_hosted` always has.

## Libraries

A game keeps libraries in a `libraries` folder next to its `main.cas` (the rulebook's section 17): `import Button from "cas-kit";` reads `libraries/cas-kit/main.cas`. A host finds them the same way, through the `Files` it gives the translator:

- **`Files::is_folder(name)`** (since 0.25) says whether there's a folder of that name from the project folder (`"libraries/cas-kit"`). It has a default, "no", so a host's own `Files` written before 0.25 keeps building, but then its games can't use libraries: answer it to let them. `Disk` and `Edited` look on the disk; `InMemory` says yes when any file's name starts with the folder's name and a `/`.
- **A library's files are read by their names from the project folder,** as any file is: `read("libraries/cas-kit/main")`, `read("libraries/cas-kit/parts/frame")`. Nothing else is new: problems, breakpoints, reloading and `cas info` name them by those names.
- **The host's own library** (`Host::library`, such as `"game"`) is still read by its name, not from `libraries/`. A game with a library folder of the same name (`libraries/game/`) gets a mistake, since `import … from "game"` couldn't tell them apart.

Modules that take a type (`module Pool(T)`) need nothing from a host: each filled-in one is a module like any other, named as written (`Pool(Bullet)`), for `Fields`, `attach` by that name, and saves.

## Stable Luau helpers

A host's own versions of its library's methods (`V.hosted`) give Cas's values back from Luau: Cascade Engine's `position()` gives a `Vector2`, its `lineTrace` a `Vector3`. These helpers, on `V` (`game.helpers()`), make them. **What's documented here keeps working between versions, or the changelog says what changed for hosts;** `tests/host_helpers.rs` pins each one. The runtime's other names (`V.v2`, `V.rot`, `V.hex`, `V.states`, …) are the translator's own and may change; those used before 0.20.2 still work.

| Helper | Gives |
| --- | --- |
| `V.vector2(x, y)` | a `Vector2` |
| `V.vector3(x, y, z)` | a `Vector3` |
| `V.rotation(x, y, z)` | a `Rotation`: its turns about x, y and z, in degrees, as written in Cas |
| `V.colour(r, g, b, a)` | a `Colour`, each number from 0 to 1; leave out `a` (how see-through) for 1, solid |
| `V.web_colour(code)` | a `Colour` from its web code: `"#87ceeb"`, or `"#87ceeb80"` with how see-through |
| `V.option(state, path)` | one of a state's options, by the state's name and the option's path, as written: `V.option("Mood", "Awake.Wary")`. The same option every time, so `==` works on it. It works once the program has started (`start()`), since its states are made as the top of its files runs |
| `V.attach(module, fields)` | a new module put on one of the host's things (see [Running a program](#running-a-program-hosted)); `module` is its name or a blueprint given to the host's method |
| `V.like(m, blueprint)` | whether module `m` is the module a blueprint names, or built on it |
| `V.list(modules, blueprint.__shown)` | an array of modules a blueprint names, for a method that gives back `Array(K)` |
| `V.attach_with(module, fields, values)` | (since 0.20.3) `V.attach` with starting values for the module's own fields, by name, as Cas's values: `V.attach_with("Hit", { entity = e }, { point = V.vector2(1, 2), distance = 2.5 })`. Each is checked as `V.field_set` checks it, every one before anything is made; fields not given start as written. For a call that gives back a module of the host's library, or puts one on a thing |
| `V.each(array)` | (promised since 0.20.3) each key and item of an array given to the host's call, in order, as they were when it started: `for key, item in V.each(list) do … end`. Keys are as Cas has them: positions counted from 0, or the array's own keys. `nothing` items come as `nil` |
| `V.send_from(thing, event, …)` | (since 0.20.3) the thing sends its event, as if its own code had: see [Sending a thing's event](#sending-a-things-event) |
| `V.option_path(value)` | (since 0.20.4) the path of an option a host's call is given, as written: `"Awake.Wary"`. Given anything that isn't an option, it stops plainly |
| `V.option_state(value)` | (since 0.20.4) the name of that option's state, as written: `"Mood"` |
| `V.stand_in(module, is_gone, handle)` | (since 0.20.4; `handle` since 0.40) a new stand-in for one of the host's things, as a module of its library: see [A host's own things](#a-hosts-own-things-stand-ins-and-their-fields) |
| `V.stand_in_handle(thing)` | (since 0.40) the handle given to `V.stand_in` for this stand-in, or `nil` when none was given |
| `V.single(name)` | (since 0.40) the single module called `name`, as written: see [Single modules](#single-modules) |
| `V.single_names()` | (since 0.40) the names of the program's single modules, as written, in alphabetical order |
| `V.destroy(module)` | (promised since 0.25.1) destroys a module as Cas's own `destroy` does: events it sent still waiting are heard first, `exit` runs for its option, its timers and waiting code stop, it leaves every array holding it, its parts go with it, and it counts as `nothing` from then on. Destroying one already gone does nothing. For a host taking away a thing its modules are on |
| `V.stop(message)` | (promised since 0.20.3) stops the code that called the host, with a plain message shown like Cas's own problems, with the caller's file and line: `main.cas, line 12: entity.tileAt( … ) was given nothing: …`. As with Cas's own problems, that piece of code stops and the game goes on (the whole program stops under `strict;`). Write it as Cas's messages are: what's wrong, and how to put it right |

`V.modules` and the runtime's other names aren't promised: find a module by its name (`V.attach("Hit", …)`), or check one against a blueprint with `V.like`.

An option given to a host's call is read with `V.option_path` and `V.option_state`, never by reaching inside it: `engine.play(self, V.option_path(clip))`. `V.option(state, path)` goes the other way, and `Value::Option { state, option }` does both from Rust.

The rest of Cas's values are Luau's own: a number for an `int` or a `float`, a string for text, `true` and `false`, and `nil` for `nothing`. Each helper given something wrong stops with a plain message saying what it takes, with an example: "`V.vector2` takes 2 numbers (x, y), and y was nothing. Give it ordinary numbers, like `V.vector2(1, 2)`."; "`Mood` has no option `Sleepy`. Its options are `Calm`, `Awake.Alert` and `Awake.Wary`, …"; "`Mood.Awake` holds options of its own, and a value is always one of them: give `Awake.Alert` or `Awake.Wary`."

```lua
local V = ...
V.hosted = {
    Entity = {
        position = function(self) local x, y = engine.position(self); return V.vector2(x, y) end,
        lineTrace = function(self, to) local hit = engine.trace(self, to.x, to.y, to.z); return V.vector3(hit.x, hit.y, hit.z) end,
        mood = function(self) return V.option("Mood", engine.mood_path(self)) end,
        play = function(self, clip) engine.play(self, V.option_path(clip)) end,
    },
}
```

Cas checks the game's own code before running, but trusts what the host's methods give back: a method written to give a `Vector2` must give one.

**`V.hosted` is checked against the library as the program starts** (since 0.20.4), and `start()` gives a `Stop::Problem` naming the first thing wrong, so the program doesn't start: a module the library doesn't have (since 0.20.5, a module the library has that the program never loaded, because nothing imports from the library, is passed over quietly, as nothing can call it); for a module given, a method the library doesn't write in it (with those it does), one it writes that isn't given (every method but its private ones must be, so none is left a stand-in by mistake), and a method that isn't a function; and for the fields it's given, those [below](#a-hosts-own-things-stand-ins-and-their-fields). On a reload it's checked again against the new code.

**A game file named like the library** (since 0.20.6) is a plain mistake before anything else: "`game.cas` has the same name as the library it's run with, `game`, so `import … from "game"` couldn't tell them apart. Rename the file, like `main.cas`." A host whose games are files in a folder may want to say the same about any file it's given with that name.

## A host's own things: stand-ins and their fields

A game engine's entities aren't Cas's modules: their place, layers and clip live in the engine. Since 0.20.4, the host gives an entity to Cas as a **stand-in**, made with `V.stand_in`, whose fields and methods are its own, given in `V.hosted` beside the methods, under `fields`:

```lua
local ids = setmetatable({}, { __mode = "k" })
V.hosted = {
    Entity = {
        fields = {
            position = {
                get = function(self) return V.vector2(engine.position(ids[self])) end,
                set = function(self, value) engine.set_position(ids[self], value.x, value.y) end,
            },
            isOnGround = { get = function(self) return engine.on_ground(ids[self]) end },
        },
        lineTrace = function(self, from, to) … end,
    },
}
-- Once the program has started, an entity for each of the engine's, with its ID as the handle:
local e = V.stand_in("Entity", function(e) return not engine.exists(ids[e]) end, id)
ids[e] = id
```

- **Game code uses a stand-in like any module:** `entity.position` runs the field's `get`, given the stand-in; `entity.position: [1, 2];` (and `+:` and the rest) its `set`, given the stand-in and the value; `entity.lineTrace(…)` the host's method. Values are Cas's own, as for methods.
- **A field with only `get` can only be read.** It's written `lock` in the library (`lock bool isOnGround: false;`), and setting it is a mistake before running, wherever the checker can see it: "`entity.isOnGround` can only be read: the host keeps it, so game code reads it but never sets it. To change it, look in the host's documents for a method of `Entity` that does." (Changing a part of one, `entity.velocity.x: 2;`, and tweening one are mistakes too.) Should a set get past the checker, it stops plainly as it happens.
- **Everything given is checked against the library as the program starts:** a field the library's module doesn't have (with those it has), one it has that isn't given (every field but its static ones, parts and private ones), a `set` given for a `lock` field ("Leave its `set` out."), only a `get` for a field that isn't `lock` ("Write it `lock` in `Entity` …, or give it a `set` too."), and a field given anything but `{ get = …, set = … }` functions. Each is a plain problem naming it.
- **`V.stand_in(module, is_gone, handle)`** gives a new, empty table standing for one of the host's things, as a module of its library, by its name as written. The host keeps what it needs about the thing in its own tables, keyed by the stand-in (weakly, as above). `is_gone`, if given, is asked whether the thing is gone; once it says so, the stand-in counts as `nothing` for game code, and what's linked to it no longer hears it, and a host reading it gets `Nothing` too. **`is_gone` is asked whenever Cas reads the stand-in, between frames as well** (a Properties panel listing fields while the game plays): it must answer rightly then too, or the thing looks gone. It works once the program has started (`start()`), and only for a module `V.hosted` gives, with `fields` when the module has any. Each refusal says plainly what it takes.
- **`handle`** (since 0.40), if given, is the host's own handle for the thing: a number or text, such as the entity's ID or its name. Cas keeps it and never uses it; it comes back to the host beside the stand-in, as a [`Value::StandIn`](#a-stand-in-as-a-value) from Rust and with `V.stand_in_handle(thing)` in Luau, so a Properties panel can show which thing a field holds ("Entity 42", or the entity's name). Anything but a number or text is refused: "`V.stand_in`'s third value is the host's own handle for the thing, which Cas keeps and hands back to the host beside the stand-in: a number or text, like `V.stand_in("Entity", gone, 42)`, and it was `true`."
- **A stand-in's own fields are the host's:** `Fields::list` and the rest, given a stand-in, say so ("That's a stand-in for one of the host's own things (`V.stand_in`), so its fields are the host's, kept in the host's own tables: read and change them there. …"), rather than reading them.
- **A stand-in is one of its module's kind** everywhere a module is: `entity like Entity`, a field or variable holding an `Entity`, what an event carries (`V.send_from(zone, "Entered", hero)`), and `V.send_from` and `Hosted::send` sending its events.
- **A stand-in is never `self`** (since 0.21): `self` is always the Cas module whose code is running. In a module put on one of the host's things with `V.attach`, `self` is that module, and `entity` the thing it's on; game code can hand on either (`World.all.add(self);`, `follow(entity);`).
- **Modules Cas makes of the same library module** (`new Entity`, `V.attach("Entity", …)`) keep their fields themselves, as written: `fields` is for the host's stand-ins.
- The keys Cas keeps its fields and methods under are its own, and may change: a host never reads or writes them.

## Linking from the host

An editor's Links tab lists the links each thing is part of (see [`cas info`](#cas-info-for-a-program-run-inside-a-host)), and makes new ones without code. Since 0.20.4:

```rust
let id = game.link(door.table(), "Opened", alarm.table(), "ring")?;   // as `link door.Opened: alarm.ring;`
game.unlink(id);
```

- **`Hosted::link(sender, event, receiver, method) -> Result<LinkId, Stop>`** links `sender`'s event to `receiver`'s method, exactly as `link` written in the receiver's code does: each time the event is sent, by the host or by Cas's own `send`, the method runs on `receiver` with what it carries (alongside, for an `async` method). Each end is one of the program's modules ([`Module::table`](#reading-and-writing-fields)) or one of the host's stand-ins. There's no form in Luau: the host makes these from Rust.
- **Everything is checked first,** and nothing is linked when anything's wrong. The `Stop::Problem` says why, with the fix:
  - an event the sender doesn't have: "`Door` has no event called `Opend`. Its events are `Opened` and `Slammed`.";
  - a method the receiver doesn't have: "`Bell` has no method called `rnig`. Its methods are `ring`, `welcome` and `slowly`.";
  - a method that doesn't take exactly what the event carries: "`Door.open` takes nothing, but `Entered` carries an `Entity`: write `method open(Entity who)`.";
  - an end that isn't one of the game's things, or is gone.
- **`Hosted::unlink(id) -> bool`** cuts it, as `unlink` would, and says whether there was one to cut: a link already cut (by the host, the game's code or a reload), or gone with one of its ends, changes nothing.
- **When either end is destroyed, the link goes,** as written links do.
- **Linking what's linked already changes nothing,** as in Cas, and the id given for it then cuts nothing the game's code made.
- **Through a reload,** each of the host's links is kept while its event and method still fit (a method made `async`, or no longer, is taken up). One that doesn't fit any more is cut, and the reload's [`Report`](#putting-new-code-in-while-the-game-runs) says which and why in **`report.links`**, each a `LinkDropped { id, message }` whose message is the very one `link` would refuse it with now, ready for the engine to show.

## Work the engine does: async methods answered later

Since 0.37 (decision 207), heavy work, such as finding paths for a thousand units in an RTS, can run in the engine, on all its cores, while only the game's code that asked for it waits:

```
Array(Vector3) path: await World.findPath(at, target);
```

Nothing is new for the game's code: `World.findPath` is an `async` method of the host's library, used as any `async` method is, with `await`, kept as a `Task`, in `await all(…)` and `await first(…)`. What's new is on the host's side.

**1. Declare it** in the library as an `async` method, giving back what the work finds:

```
export single module World {
    async method Array(Vector3) findPath(Vector3 from, Vector3 to) {
        return [];          -- what it gives when run without the engine
    }
}
```

**2. Start the work.** In `V.hosted`, put the host's function through **`Hosted::later(f)`** (`V.later(f)` in Luau). Each call then calls `f` with a new **`Pending`** first, then the module (`self`) and what the method takes. `f` starts the work and gives back nothing; the call's code waits. A `Pending` is a small number (`Pending(u64)`), `Send` and `Copy`, so the engine's worker threads carry it.

**3. Answer it, on the host's own thread,** between frames or while one runs, with **`Hosted::finish(pending, &value)`** (a [`Value`](#reading-and-writing-fields) of the type the method gives back, checked and made as `Fields::set` makes one) or **`Hosted::fail(pending, message)`** when the work can't be done. The code waiting goes on **as the next frame begins** (at the start of `Hosted::frame`, before tweens and `update`), the calls answered since the last frame **in the order they were answered**, so a game answered the same way plays the same way.

**4. Drop what Cas stopped waiting for.** **`Hosted::take_cancelled()`** gives the calls Cas no longer waits for since it was last asked, each once, in the order it stopped: the waiting code was stopped (`task.stop()`, or the code that started it was), the state it was started in was left, its module was destroyed, a reload dropped it, or the program quit (`quit;` or `Hosted::quit`). Ask once a frame, and drop their work.

```rust
use std::sync::mpsc;
use cas::host::{Hosted, Pending, Value};
use cas::mlua::{Table, Value as LuaValue};

// The worker threads send back what they found, with the call's Pending.
let (to_main, found) = mpsc::channel::<(Pending, Option<Vec<[f64; 3]>>)>();

let world = game.lua().create_table()?;
let jobs = engine.jobs.clone();                    // the engine's own queue of work
let find_path = game.lua().create_function(move |_, (pending, _world, from, to): (Pending, Table, Table, Table)| {
    let from = [from.get("x")?, from.get("y")?, from.get("z")?];
    let to = [to.get("x")?, to.get("y")?, to.get("z")?];
    let to_main = to_main.clone();
    jobs.spawn(move || {                           // on a worker thread
        let path = pathfinding::find(from, to);    // the heavy part
        let _ = to_main.send((pending, path));
    });
    Ok(())
})?;
world.set("findPath", game.later(find_path)?)?;
let hosted = game.lua().create_table()?;
hosted.set("World", world)?;
game.helpers().set("hosted", hosted)?;
game.start()?;

loop {
    // The engine's frame: answers first, then the game's frame, where their code goes on.
    for (pending, path) in found.try_iter() {
        let value = match path {
            Some(points) => Value::Array(points.iter().enumerate()
                .map(|(i, p)| (Value::Int(i as i64), Value::Vector3(*p))).collect()),
            None => Value::Nothing,                 // no way there: the game gets `nothing`
        };
        game.finish(pending, &value);
    }
    for pending in game.take_cancelled() {
        engine.jobs.drop_work(pending);             // nobody's waiting for it any more
    }
    game.frame(delta)?;
}
```

- **`nothing` is always an answer** (`Value::Nothing`, or `nil` from Luau), as any value can be `nothing` in Cas: a path that doesn't exist, say. For a method that gives nothing back, it's the only answer.
- **A failure** (`fail(pending, "There's no way there: the target is inside a wall.")`) is a problem on the line of the code waiting for it: `main.cas, line 12: `World.findPath` couldn't finish: There's no way there: the target is inside a wall.` That code stops, as it would for any problem in it: without `strict;` the rest of the game goes on, a `try` around the `await` catches it, and under `strict;` the program stops. When no code awaits the call (it was started alongside, `World.findPath(a, b);`, and its `Task` not awaited yet), the problem is shown at the line that called. Write the message as Cas's are: what's wrong, and how to put it right.
- **An answer of the wrong type** is a problem the same way, in `Fields::set`'s words, saying it came from the host: "`World.count`'s answer is an `int`, a whole number, so it can't hold 2.5, a `float`. Give it a whole number, like 3. The answer came from the host (the engine), so it's put right there."
- **Finishing a call that was cancelled, already answered, or never made** changes nothing and gives `false` (`true` when Cas took the answer): races with worker threads are normal, so it's never a problem. **`Hosted::is_waiting(pending)`** asks first, if needed.
- **Answered while it starts:** `f` may call `finish` (from Luau, `V.finish`) before it gives back, for work already done, such as a path kept from before. Then there's no wait at all, as for a method answered at once.
- **The host's function going wrong** as it starts the work (a Luau error, `V.stop`) is a problem at the line that called, and the call is in `take_cancelled()`, in case the work had started.
- **Holding** ([`Hosted::hold`](#holding-a-module-still)): an answer for code of a held module (code awaiting the call, or the module it's called on) is kept, and the code goes on as the first frame after it's let go begins.
- **The debugger:** stepping over a line that awaits the engine's work tells the steer `waiting(file, line)` while it waits, and the step ends on the next line once the answer has come, as for any `await`.
- **Reloading** keeps waiting calls, and their answers come to the new code's waiting code as before; a call whose state the new code takes out is cancelled.
- **`Hosted::status()`** says `Busy` while any call waits for its answer, as the host can still give it.

**Answering from where there's no `Hosted` at hand**, such as the host's own Rust functions called while a frame runs: **`Hosted::answers()`** gives an `Answers`, cheap to clone and keep, with the same `finish`, `finish_lua` and `fail`. Like Cas's values, it isn't `Send`: worker threads carry `Pending`s and their own data, and the host's thread answers.

**Many answers a frame.** A [`Value`](#reading-and-writing-fields) is checked and made into Cas's value in full, which is the safest and costs about 5 microseconds for a path of two points. For thousands of answers a frame, make the value in Luau and give it with **`Hosted::finish_lua(pending, value)`** (or `V.finish` in Luau), about three times as quick: only what the value is gets checked (an array, a `Vector3`, a module of the right kind, a whole number for an `int`), not what's inside, as for what the host's methods give back.

```rust
// Made once: a path from the engine's numbers, three to a point.
let answer: cas::mlua::Function = game.lua().load(r#"
    local V = ...
    local finish, vector3, list = V.finish, V.vector3, V.list
    return function(pending, numbers)
        local points = table.create(#numbers // 3)
        for i = 1, #numbers, 3 do
            points[#points + 1] = vector3(numbers[i], numbers[i + 1], numbers[i + 2])
        end
        return finish(pending, list(points, "Vector3"))
    end
"#).call(game.helpers().clone())?;
answer.call::<bool>((pending, game.lua().create_sequence_from(flat_numbers)?))?;
```

**Speed** (`tests/speed.rs`, `engine_waits_timed`, on a 2-core computer): starting 1,000 waits, each a new unit whose `async` method awaits `World.findPath`, takes about 8 ms (5,000: about 55 ms), less than awaiting a method of Cas's own that waits (about 10 ms); answering 1,000 with a `Value` about 5 ms (5,000: about 23 ms), or about 1.5 ms with `finish_lua` (5,000: about 10 ms); and the frame they all go on in about 1.7 ms (5,000: about 12 ms). A wait takes about 2 KB more memory than `wait 1;` does while it waits, and no coroutine of its own.

**In Luau:**

| Call | Does |
| --- | --- |
| `V.later(f)` | marks `f` as the host's version of an `async` method answered later, for `V.hosted`: `findPath = V.later(function(pending, self, from, to) … end)`. As the program starts, `V.later` on a method that isn't `async` is a problem: "`V.hosted.World.now` is answered later (`V.later`), and only an `async` method can be, since the game's code waits for it with `await`. Write it `async method` in the library's `World`, or give a function that answers at once: …" |
| `V.finish(pending, value)` | answers with Cas's own value (`nil` for `nothing`); `true` when Cas took it |
| `V.fail(pending, message)` | the work couldn't be done; `true` when Cas took it |
| `V.take_cancelled()` | the `Pending`s Cas stopped waiting for since last asked, in order, each once |
| `V.is_waiting(pending)` | whether Cas waits for this answer |

## Holding a module still

Since 0.34 (decision 201), a host can hold one of the program's modules still while the rest goes on: a game holding its world's things still while a conversation, a menu or its screens run.

```rust
game.hold(goblin.table(), true)?;   // its time stands still
game.hold(goblin.table(), false)?;  // it carries on where it stopped
assert!(!game.is_held(goblin.table()));
```

```lua
V.hold(goblin, true)
V.module_held(goblin)
```

- **While held, its time stands still:** its `update` doesn't run, its tweens don't slide, and its timers (`after`, `every`), its waiting code (`wait 2;`, `await`ed tasks' waits) and its `wait { … }` don't come due; a `wait { … }`'s question isn't asked and its time limit doesn't run out.
- **Let go, everything carries on as if no time had passed for it:** a timer due half a second after the hold began fires half a second after it's let go. `timer.left()` stays where it was meanwhile.
- **It still hears events, and its methods still run when called,** by the host or by other code; waiting code they start belongs to it, and stands still with it.
- **Cooldowns aren't held:** they count the game's own time.
- **Holding one already held, or letting go of one that isn't, changes nothing.** Anything but one of the program's modules (a stand-in, a plain table) is a `Stop::Problem`; from Luau, a problem at the caller's line. Holding is per module: a module made by a held one isn't held, and the host holds what it means to.
- Nothing is saved about holds: the host holds again after loading, as it knows why.

## Sending a thing's event

A host often knows first that something happened to one of its things: an entity landed, a clip's frame came. Since 0.20.3 it sends the thing's own event, written in its library (`event Landed();`, `event Frame(FrameEvent which);` in `Entity`), as if the thing's code had sent it, and the game's code hears it through `link entity.Landed: landed;` as any event.

```rust
game.send(&entity, "Frame", &[Value::Option { state: "FrameEvent".into(), option: "Step".into() }])?;
game.send(goblin.table(), "Hurt", &[Value::Int(3)])?;
```

```lua
V.send_from(entity, "Landed")
V.send_from(entity, "Frame", V.option("FrameEvent", "Step"))
```

- **`Hosted::send(thing, event, values)`** from Rust, with each value a [`Value`](#reading-and-writing-fields), and **`V.send_from(thing, event, …)`** from Luau, with Cas's values.
- **The thing** is one of the program's modules ([`Module::table`](#reading-and-writing-fields)), or the host's own stand-in for a module of its library: a table whose metatable's `__shown` names the module, as Cascade Engine's entities are. Its events are those written in its module, and in the modules it's built on.
- **When it's heard:** between frames, at once, before the call gives back, as an event sent at the top of a file is. From inside running code (a host's call made from `update`, say), as that code ends, as Cas's own `send` is: code after the call isn't interrupted. Like Cas's own, an event still waiting when its thing (a Cas module) is destroyed is heard first, with it still whole (since 0.22.1).
- **Everything is checked first,** and nothing is sent when anything's wrong: a thing that isn't one, an event it doesn't have (with the ones it has: "`Entity` has no event called `Fram`. Its events are `Landed`, `Frame` and `Pushed`."), too many or too few values (with the event as written), and a value of the wrong type, in `Fields::set`'s words. From Rust that's a `Stop::Problem`; from Luau, a problem at the caller's line.
- A problem inside a linked method is Cas's own, as for any event: that method stops, and the game goes on.

## `cas info` for a program run inside a host

An editor inside a host (Cascade Engine's) asks what every name is with **`cas::info::gather_hosted(shown, name, text, files, &host)`** (since 0.20.2), or `info_hosted` for the JSON, taking the host's `Host` as `translate_hosted` does. The host's library is read and checked with the program, even when nothing imports it, so a module using the host's fields (`entity.position`, `entity.get(Health)`) has no false mistakes, and the library's modules, methods and fields are in the info, among its `files`, with every use in the game's code pointing at them. The host's fields themselves (`entity`) have no definition, as they're written nowhere in a file; the host knows them. `gather` and `cas info` without a host are as before.

### The `cas` command in a host's project

An editor outside the host (Ledger) asks the `cas` command, which knows a host only by what it leaves in the project's folder (since 0.41): a folder called `.cas-host`. **`cas::project::HostFolder`** writes it:

```rust
let host = HostFolder {
    program: "Cascade Engine".into(),                       // the host's name, for messages
    library: "game".into(),
    fields: vec![("entity".into(), "Entity".into())],
    whole: Some("whole-game".into()),                       // a file importing every file, if there's one
    things: vec![HostThing {                                // states naming the project's own things
        state: "Tag".into(),
        add: "Add it in Project settings › Tags.".into(),   // said after a mistake naming one it lacks
        none_yet: false,
    }],
};
host.write(&project_folder, &[
    ("game".into(), library_text),
    ("whole-game".into(), "import all from \"code/hero\";\nend\n".into()),
])?;
```

- **Write it whenever the library changes** (a sound added, a tag renamed): files that are right already aren't touched, and ones not given any more are removed. It holds its own `.gitignore`, so it stays out of the project's history.
- **The project's folder is the one holding `.cas-host`,** from the file checked upwards, whatever `main.cas` is inside; imports are named from there. A file in `.cas-host` is found before the project's own of that name.
- **`cas check`, `cas info` and `cas test`** then translate as `translate_hosted` does, with mistakes about the library speaking of the host by name. `cas test` runs against the library's own methods, the ones that do nothing. `cas run` says to run it in the host.
- **`whole`** is for an editor: checking that file checks the whole project, and its `cas info` has every use of every name.
- **Comments right above** the library's modules, methods and fields come with them in `cas info` (`"about"`), for an editor to show.
- **`host.json`** in it is read with `HostFolder::read`: `format` (1), `program`, `library`, `fields` (each `name` and `type`), `whole` and `things` (each `state`, `add` and `noneYet`). An editor may read it too, to know the program's name and `whole`.

**Links** (since 0.20.4): `Info::links` (`"links"` in the JSON, [docs/editor-json.md](editor-json.md#a-link)) lists every `link` and `unlink` written in the program, in the order written, each a `LinkInfo`: the event's name; where it's from (`from`: `"host"` for the module's own host field such as `entity`, `"field"` for one of its fields such as `door`, `"part"`, `"self"`, `"game"` for a game-wide event, `"variable"`, `"single"` or `"value"`, with `from_name`, the name as written); the sender's type, as the checker knows it; the method it goes to and the receiver's type; the module it's written in; and its place (file, line and column of `link`). A link the checker can't place says `"unknown"`, never a guess. With [`Hosted::link`](#linking-from-the-host), that's an engine's Links tab.

## Putting new code in while the game runs

```rust
let built = translate_hosted_for_editor("main.cas", "main", &new_text, &mut files, &host,
                                        &game.reload_editing());
match game.reload(&built)? {
    Reload::In { report, breakpoints } => println!("{}", report.summary()),
    Reload::Mistakes { mistakes, message, .. } => println!("{message}"),   // nothing changed
}
```

- **The host picks the frame boundary:** call `reload` between two frames (never from inside one; it says so if it's tried). The new code runs from the next frame; every module keeps its fields and state, new fields and variables get their starting values, and the top of the file doesn't run again, exactly as with `cas run --reload`.
- **`reload_editing()`** says how to translate the new code: as new code for a running program, with the debugger's marks when this one has them.
- **What comes back is the same as the JSON's:** `Reload::In` holds the `Report` (`changed`, `kept`, `reset` and `dropped`, each thing's name, place and what happened, in plain words, and `summary()`; since 0.20.4, `links`: the [host's links](#linking-from-the-host) the reload cut, and why), and, when debugging, where the breakpoints asked for went on the new code's lines. `Reload::Mistakes` holds the mistakes and hints, and the message `reloadMistakes` gives. `Err` only when the new code couldn't be loaded, which leaves the program partly changed.

## Running a program with no source

Since 0.43. A finished game can be shared without its Cas: the engine compiles the program once, keeps the bytes with the game, and runs them later with no translating.

```rust
// As the game is shared. Translate it for a host alone, not for an editor's session.
let built = cas::project::translate_hosted("main.cas", "main", source, &mut files, false, &host);
let program = Compiled::new(&built.result?, &built.names, true)?;
std::fs::write("game.code", program.to_bytes())?;

// As the game starts.
let program = Compiled::from_bytes(&std::fs::read("game.code")?)?;
let mut game = Hosted::from_compiled(lua, &program, options)?;
game.start()?;
```

- **It runs exactly as the program it was made from,** and everything on `Hosted` works, but reloading and debugging.
- **`lines`** (the last of `Compiled::new`'s) keeps each problem's line. Without, a problem says what went wrong but not where, and the program is a little smaller.
- **Names of modules, fields and files are kept,** since the engine and messages use them. The code and its comments aren't.
- **Only the same version of Cas reads it back;** any other is refused, in words. Damaged bytes are refused too, but the bytecode itself isn't looked into, and Luau trusts it: read only a program you made, and check it's unchanged first.
- **`Options::native`** (true unless changed) makes the code that runs often native code as it loads. Turn it off for a quicker start and less memory.

## Debugging from Rust

Translate for debugging, give `Options` a `steer`, and drive the debugger with `game.debugger(|d| …)`:

```rust
use cas::debug::{Debugger, Go, Steer};

struct Panel { /* the host's debugger window */ }

impl Steer for Panel {
    // A pause in the middle of running code: at a breakpoint, after a step, asked for, or
    // before a problem stops a piece of code. The game stays paused until this answers.
    fn paused(&mut self, d: &mut Debugger<'_>) -> Go {
        let pause = d.pause_info().unwrap();          // why, and the call stack
        let values = d.values(Some(0)).unwrap();      // variables, this, top
        // … keep drawing the window here, until the user picks:
        Go::StepOver                                  // Continue, StepOver, StepInto, StepOut, Stop
    }
}

game.debugger(|d| d.set_breakpoints("main.cas", &[12, 30]));
```

**Whose code it is** (since 0.42): `d.module(0)` gives the module whose code is running, `d.module(1)` the one whose code called it, and so on up the call stack; nothing for code that's no module's. It's the very module, so a host can find which of its things it's on, and read or set its fields with `game.fields()`'s kind of [`Fields`], made with `Fields::new(lua, helpers)` from inside `paused`.

**Two kinds of pause.** A pause **between frames** is only a state: `game.is_paused()` is true, `frame()` does nothing, and the host stops calling frames, keeps drawing, and reads values with `game.debugger(|d| d.values(None))`, which gives the names at the top of every file (there's no call stack between frames). It goes on with `d.go(Go::Continue)` (or a step, which pauses on the next line run anywhere, in the next frame). A pause **in the middle of running code** can't hand a half-run frame back to the host, so Cas calls the steer's `paused`, and the program stays paused, inside the frame, until it answers how to go on. That's how debuggers in game engines usually work: the host draws its window and answers its user from inside `paused`.

- **`d.pause()`** pauses at once between frames, or on the next line while code runs (and before `start`, on the first line). **`d.pause_on_next_line()`** always waits for the next line run; if a frame runs none (the game is only waiting, say for a timer), it pauses once that frame ends. **`d.stop()`** stops the program.
- **`d.set_breakpoints(file, lines)`** sets a file's breakpoints all at once (an empty list clears them), each on the line given or the next one below it with code; it says where each went. They're kept, and put on the new code's lines after a reload.
- **`d.is_paused()`, `d.pause_info()`** say whether, why (`Reason`: breakpoint, step, pause or problem, with the problem's message) and where: the call stack, each frame's name as Cas shows it (`Goblin.hit`, `update Calm in Goblin`), its kind, module, file and line.
- **`d.values(frame)`** gives a frame's values in scopes (`variables`, `this`, `top`), each value's name, type, text and a `reference` to look inside it; **`d.expand(reference, from, count)`** gives what's inside, a page at a time. References last only while the program stays paused.
- The steer's **`running(d)`** is called every few thousand statements while code runs, so a host can pause or stop code that never ends; **`waiting(file, line)`** says the code being stepped over is waiting (`await`, `wait`), so the game runs on until it goes on.
- Code the host runs while paused (writing a field, `set_state`) never pauses again.

## Reading and writing fields

`game.fields()` gives a `Fields`, which reads and writes a module's fields by name. A host that loads the runtime itself makes one with `Fields::new(&lua, &helpers)`. A module is a `Module`, the Luau table `V.attach` gives back (`Module(table)`), always by reference.

```rust
let fields = game.fields();
for field in fields.list(&goblin)? {            // name, type, private, static, locked, part, value, hints
    println!("{}: {} = {:?}", field.name, field.ty, field.value);
}
fields.set(&goblin, "hp", &Value::Int(12))?;
fields.check(&goblin, "hp", &Value::Float(2.5))?;   // would it fit? changes nothing
fields.set_state(&goblin, &Value::Option { state: "Mood".into(), option: "Angry".into() })?;
fields.set_static("Goblin", "count", &Value::Int(0))?;
```

**Values** (`cas::host::Value`) are Cas's own, each with its type, so an `int` and a `float` are never mixed up:

| Cas | `Value` |
| --- | --- |
| `nothing` | `Nothing` (any field may hold it) |
| `int`, `bigInt`, `float` | `Int(i64)`, `BigInt(digits)`, `Float(f64)` |
| `bool`, `string` | `Bool`, `Text` |
| `Vector2`, `Vector3`, `Rotation`, `Colour` | `Vector2([x, y])`, `Vector3([x, y, z])`, `Rotation([x, y, z])` in degrees, `Colour([r, g, b, a])`, each from 0 to 1 |
| a state's option | `Option { state: "Mood", option: "Combat.Melee" }` |
| a data block | `Data { name, values }`, every value by name |
| an array | `Array(vec![(key, item), …])`, keys `Int` (0, 1, 2… for a list), `Text` or `Option` |
| a grid | `Grid { width, height, squares }`, row by row |
| a module | `Module(Module)`, by reference: the very one the game holds |
| one of the host's stand-ins (since 0.40) | `StandIn { module, handle, thing }`: [below](#a-stand-in-as-a-value) |
| a `Blueprint` (since 0.20, called `Kind` until 0.24) | `Blueprint("Health")`: the module's name, as written; checked, when written, to be a module that fits the field's `Blueprint(…)`. Until 0.24 this was `Value::Kind("Health")`: see the note below |
| a method kept as a value, `Task`, `Timer`, `Cooldown`, `Tween`, `Spring`, a game's own `Random` | `Other { kind, text }`: read only |

### A stand-in as a value

Since 0.40 (decision 215), a field (or an array's item, an event's value, an answer) holding one of the host's [stand-ins](#a-hosts-own-things-stand-ins-and-their-fields) comes to a host in Rust as **`Value::StandIn`**:

```rust
match fields.get(&guard, "target")? {
    Value::StandIn { module, handle: Some(Handle::Int(id)), thing } => {
        // "Entity", the engine's own ID for it, and the stand-in itself (keys the host's tables)
        show(&format!("{module} {}", engine.name_of(id)));
    }
    Value::StandIn { module, handle: None, .. } => show(&module),
    Value::Nothing => show("nothing"),
    other => show(&format!("{other:?}")),
}
```

- **`module`** is the library module's name as written (`"Entity"`); **`handle`** is what the host gave `V.stand_in` as its third value, as a **`Handle`**: `Int(i64)` for a whole number, `Float(f64)` for any other number, `Text(String)`, or `None` when none was given; **`thing`** is the stand-in itself, by reference (`thing.table()`), so a host that keyed its own tables by the stand-in finds it there.
- **A stand-in whose thing is gone is `Nothing`,** as game code sees it (its `is_gone` said so).
- **Writing one** (`Fields::set`, `check`, `restore`, `attach_with`, `Hosted::send`, `Hosted::finish`) is checked as a module is: a field of another kind refuses it ("`door` is a `Door`, so it can't hold an `Entity`. Give it a `Door`, or a module built on one."), and so does one whose thing is gone ("`seen` can't be given a stand-in whose thing is gone (its `is_gone` says so): it counts as nothing. Give it `nothing`, or a thing still in the game."). The `thing` is what's written: `module` and `handle` only describe it. A `Value::Module` holding a stand-in, as hosts got before 0.40, is still taken.
- **Why a kind of value of its own,** rather than `Value::Module` with a handle: a stand-in isn't a module Cas made (`Fields::list` refuses it, since its fields are the host's), so a `Value::Module` holding one was a trap; the handle comes as a plain value, with nothing to ask of Luau; and a `match` says which is which.
- **A host in Luau** gets the stand-in itself, as before (`V.field_get`, `V.field_list`), and reads its handle with `V.stand_in_handle(thing)`.
- **Saving:** a [`Snapshot`](#saving-and-loading-a-module) keeps a stand-in as a `Value::StandIn`, by reference, with its handle, and `restore` puts it back. A host saving to disk writes the module's name and handle, and when loading finds or makes its stand-in for that handle and gives it back. Cas's own `Save` and `Json` can't make the host's things, so, as for any module a field holds, a field holding a stand-in isn't saved and comes back `nothing` (JSON writes `null`), which `cas check`'s hint about saving modules holding other modules already says.

**Renamed in 0.24:** `Value::Kind` is now `Value::Blueprint`, as the type is now written `Blueprint` in Cas (decision 177). Rust can't keep an old name for one of an enum's variants beside the new one, so a host matching or making `Value::Kind(…)` changes it to `Value::Blueprint(…)`; nothing else about it changes. The Luau helpers keep their names (`V.like`, `V.list`, `V.attach` never had "kind" in them).

**Hints for a Properties panel** (since 0.20). A field written with hints (`float speed: 5 (0..10, "How fast it walks");` under `group "Movement";`) has them in `field.hints`, a `Hints`: `range`, two `Value`s of the field's type (`Float(0.0)` and `Float(10.0)` here; `Int`s for an `int`, `BigInt`s for a `bigInt`), `tip` and `group`, each `None` when it isn't written. Cas never keeps a value inside its range: a host showing a slider keeps it there itself, and `set` takes any value that fits the type. A Properties panel usually leaves out private fields (`field.private`). A host in Luau gets `range` (two numbers), `tip` and `group` in `V.field_list`.

**Writing checks first, and changes nothing when the value doesn't fit.** The `Refused` says why in plain words, and what to give instead:

- an `int` given a `float`: "`hp` is an `int`, a whole number, so it can't hold 2.5, a `float`. Give it a whole number, like 3." (An `int` fits where a `float` or a `bigInt` goes, as in Cas.)
- a field that isn't there: "`Goblin` has no field called `hpp`. Its fields are `hp`, `gold`, …"
- an option of another state, one that isn't there, or a group: "`mood` holds one of `Mood`'s options, so it can't hold `Weather.Rainy`. Give it one of `Mood`'s options: `Calm`, `Angry`, `Combat.Melee` or `Combat.Ranged`."
- a data block missing a value or with one too many, an array given a key twice, a grid given the wrong number of squares, a colour outside 0 to 1, a number Cas can't hold (`NaN`, infinity), a module of the wrong kind or one that was destroyed;
- an assembly's part ("can't be swapped for another. Change the part's own fields instead."), a `Cooldown`, `Timer`, `Task`, `Tween`, `Spring` or method ("only the program's own code can make"), a game's own `Random` ("a generator only the program's own code can make … a save keeps where it's got to in its numbers"), a static field through a copy or a copy's field through the template, and a module that was destroyed.

**Choices made for hosts** (see OPEN.md, "Made in 0.19"):

- **Hosts may read and write `private` and `lock` fields.** A Properties panel shows them (the `Field` says which they are, so it can hide them), and loading a save must put them back.
- **A module's own state is changed on its own, two ways:** `set_state` puts it in another option as its own code would, so `exit` and `enter` run; `load_state` puts it there quietly, as loading a save does: no `exit` or `enter` runs, what the options it leaves had started stops, `stateTime` counts from now and `stateOrigin` stays as it was. Writing `state` as a field is refused, pointing to these.
- **Static fields** are reached by the module's name: `statics("Goblin")`, `get_static`, `set_static`. A module built with `like` shares its static values with the module they're written in.

### Single modules

A `single module` (`single module Game { int money: 0; }`, the rulebook's section 13) is one of a kind, used by its name. Since 0.40 (decision 216), a host reaches one by its name the way it reaches static fields, and then uses it as any module: an editor shows and changes `Game.money` while the game plays.

```rust
let fields = game.fields();
let shop = fields.single("Game")?;                         // the very module game code calls `Game`
fields.set(&shop, "money", &Value::Int(250))?;
for field in fields.list(&shop)? { /* … */ }
fields.set_state(&shop, &Value::Option { state: "Phase".into(), option: "Playing".into() })?;
let saved = fields.snapshot(&shop)?;                       // and fields.restore(&shop, &saved) later
for name in fields.singles()? { /* "Game", "World": for an editor's list */ }
```

```lua
local game = V.single("Game")
V.field_set(game, "money", 250)
```

- **`Fields::single(name) -> Result<Module, Refused>`** gives the single module, by its name as written, the same one every time: [`list`](#reading-and-writing-fields), `get`, `set`, `check`, `state`, `set_state`, `load_state`, `snapshot` and `restore` all work on it, with nothing new for each. **`Fields::singles()`** gives every single module's name, in alphabetical order. A single module from another file or from the host's library is reached the same way, by its name.
- **When it's there:** single modules are made as the program starts (`Hosted::start`), one after another, before its first line runs, and stay for the whole game; through a reload a single module is the same one, keeping its values, and one the new code adds is made then. Before `start()`, every name is refused, saying so: "`Game` can't be reached yet: single modules are made as the program starts (`start()`), before its first line runs. Ask for it after `start()`." While they're being made (a host's method called from the first one's `init`), one not made yet says the same in its own words.
- **Refusals,** each a plain `Refused`: a name that isn't a single module's, with those there are ("There's no single module called `Gaem`. Single modules: `Game` and `World`."), or, in a program with none, how one is written; a template's name ("`Goblin` isn't a single module: it's a template, made with `new` as many times as the game needs, so there's no one `Goblin` to reach. Reach each copy through what holds it, and its static fields by the module's name."); and one game code destroyed ("`Game` was destroyed, so its fields can't be read or changed."). Names are matched as written, capitals and all.
- A single module is never put on the host's things (`attach` refuses it, as before).

### Saving and loading a module

```rust
let saved: Snapshot = fields.snapshot(&goblin)?;     // later…
fields.restore(&fresh_goblin, &saved)?;
```

A **`Snapshot`** is everything one module holds, as plain values: its module's name, its state's option, every field (private and locked ones too), and each of its parts as a snapshot of its own. Methods kept as values, tasks, timers and cooldowns aren't in it, as a save never holds them. Fields holding other modules hold them by reference, so a host saving to disk swaps each for its own name for that thing, and back when loading; a stand-in comes as a [`Value::StandIn`](#a-stand-in-as-a-value) with the host's handle for it (since 0.40), ready to write down. A [single module](#single-modules) is saved and loaded the same way: `fields.snapshot(&fields.single("Game")?)`.

**`restore`** checks everything (every field, every part, the state) before changing anything, so a snapshot that doesn't fit, say a field taken out of the game since, changes nothing; the `Refused` names the first thing that didn't fit. Fields the snapshot doesn't name keep their values, and the state goes in quietly, as with `load_state`. A host loading saves from an older version of its game can take fields out of the snapshot first: it's plain data.

**Cas's own `Save` keeps modules the same way** (since 0.22, decision 172): `Save.write("hero", hero);` in game code holds the same fields as a `Snapshot` (every field but static ones, private and locked ones too, each part inside, and the state's option), from the same list of fields, and `Save.read` puts a module's state in quietly, as `load_state` does. Two differences: a save can't hold other modules by reference, so a field holding one (or an array or grid of them) isn't in it and comes back as `nothing` (or empty); and a save is a JSON file in the store `Save` is given (`{"cas": 1, "value": {"module": "Hero", "state": …, "fields": {…}, "parts": {…}}}`), while a `Snapshot` is plain data the host keeps as it likes. A module read with `Save.read` is a new module, not put on any of the host's things, so the host's own fields (`entity`) are `nothing` in it.

### A host in Luau

A host's own Luau gets the same calls on `V`, with Cas's own Luau values, made with the [stable helpers](#stable-luau-helpers) (an option `V.option("Mood", "Angry")`; a vector `V.vector3(1, 2, 3)`), checked the same way, each refused with a Luau error holding the same message:

| Call | Does |
| --- | --- |
| `V.field_list(m)` | the fields, each `{ name, type, private, static, lock, part, value }` |
| `V.field_get(m, name)`, `V.field_set(m, name, value)` | one field; `field_set` keeps a checked copy of an array or grid given |
| `V.state_get(m)`, `V.state_set(m, option)`, `V.state_load(m, option)` | the module's own state: `state_set` runs `exit` and `enter`, `state_load` doesn't |
| `V.static_list(name)`, `V.static_get(name, field)`, `V.static_set(name, field, value)` | static fields, by the module's name |
| `V.single(name)`, `V.single_names()` | (since 0.40) a [single module](#single-modules) by its name, for the calls above, and the names of them all |
| `V.stand_in_handle(thing)` | (since 0.40) the handle the host gave `V.stand_in` for a stand-in a field holds |

### Blueprints in a host's library

Cascade Engine's library reaches a thing's components with blueprints (since 0.20, called kinds until 0.24; the rulebook's section 13):

```
export module Entity {
    method K get(Blueprint(Component) K) { return nothing; }
    method bool has(Blueprint(Component) K) { return false; }
    method Array(K) all(Blueprint(Component) K) { return []; }
}
```

A game writes `Health h: entity.get(Health);`, known to be a Health before running. The host's own versions, in `V.hosted`, receive the blueprint as the module's template (`C.Health`, a table whose `__shown` is its name as written): `V.like(m, blueprint)` asks whether a module is one, `V.attach(blueprint, fields)` makes one, and the host gives back a module the blueprint names or `nil` (`nothing`). For `all`, it gives an array made with `V.list({ … }, blueprint.__shown)`. Only modules the blueprint names may be given back: Cas checks the game's own code, but trusts the host's.

A number given for an `int` must be whole; one for a `float` may be any.

## The example host

`tests/host_stand_ins.rs` is a host whose entities are stand-ins, with fields read, set and read-only, options read by path and state, and `V.hosted` checked against the library as the program starts, every problem word for word; `tests/host_links.rs` links from the host, refuses every link that can't be, and keeps or cuts links through a reload. `tests/host_attach.rs` puts modules on things with starting values of every kind and checks every refusal against `Fields::set`'s; `tests/host_helpers.rs` pins the stable Luau helpers. `tests/host_session.rs` is a small host, as a game engine would be: a library giving every module `entity`, its own Luau putting modules on things, a frame loop that stops calling frames while paused, new code put in between frames, a `Steer` stepping through an `update`, and a library whose `get`, `has` and `all` take blueprints, filled in by the host. `tests/host_await.rs` answers `async` methods later (0.37): every kind of answer, in the order given, from worker threads, `V.later` from Luau, every way of cancelling, finishing twice and after a cancel, failures and wrong answers word for word, holding, a reload, `all` and `first`, the debugger stepping over, and random orders of all of it. `tests/host_fields.rs` reads and writes every type, gives a field's hints, checks every refusal's message (`tests/host/refusals.txt`), saves a goblin and loads it into another, and writes thousands of random values, none of which may break anything. Since 0.40, `tests/host_stand_ins.rs` also reads stand-ins as `Value::StandIn` with their handles and writes them back, and `tests/host_singles.rs` reaches single modules by name, from Rust and Luau, with every refusal.
