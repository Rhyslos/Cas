# Changelog

What each version of Cas added, newest first.

The language was called Veer until version 0.35, when it was renamed Cas. The entries before 0.35 keep the name they were written under: there, Veer means Cas, `veer` the `cas` command, `.vr` files `.cas` files, and Veer Game Engine Cascade Engine.

## 0.48.0: locks from locks, and safer save names

Decisions 222 and 223 (2026-12-26), both the project lead's, and three fixes of Claude's.

- **A `lock` worked out from other locks is ready for single modules:** `lock int tile: 16;` then `lock int size: tile * 4;` lets a single module's `int w: size;` be 64, and static fields' starting values too. Numbers and such locks can be joined with `+`, `-`, `*`, `/` and `%`, with a `-` in front and brackets. The locks can be in other files, in any order. Text joined with `+` still isn't ready, and neither is a lock using itself or two using each other.
- **A lock that isn't ready says why:** before, `lock int most: 99 + x;` was told to "write `lock` in front of it", which it already had. Now: "A `lock` is ready by then only when its value is worked out from numbers and other such locks, like `lock int size: tile * 4;`, and `most` uses `x`, which isn't a `lock`." with the fix of making it a field, and "Or, if `x` never changes, write `lock` in front of it too" where that helps.
- **A problem working out such a lock,** like dividing by a lock that's 0, is shown on the lock's own line, as at the top of the file.
- **Saves can't use the names Windows keeps for itself:** `con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9` (and `com0`, `lpt0`, and `com¹`, `com²`, `com³` and the same for `lpt`), whatever the capitals and spaces at the end. No file on Windows can have them, so a game saving as `"con"` broke there. Written out, it's a mistake before running; worked out, it stops with ""con" is a name Windows keeps for itself, so a save can't use it: no file on Windows can have it. Give it another, like "con1"." `"console"` and `"com10"` are fine.
- **A save's name is checked whatever store an engine gives `Save`:** an engine running Cas's runtime with its own store got no check of names at all, so an empty name, `/` or `..` went straight to its files. The runtime now checks them itself, with the same words. Cas's own check is also there for engines in Rust: `cas::checker::good_save_name`, `bad_name_message` and `windows_keeps`.
- **The `game` speed program prints the same every run** (it seeds its random numbers), so `tools/speed/speed.sh` no longer stops at random.
- **Tests:** `tests/run/ready_locks_worked_out.cas`, `tests/run/stops_ready_lock_divided_by_zero.cas`, `tests/run/stops_windows_save_names.cas`, `tests/mistakes/unready_locks.cas`, `tests/mistakes/windows_save_names.cas`, `tests/projects/ready_lock_chain`, `tests/projects/unready_lock_chain`, `tests/projects/lock_loop`, `tests/ready_locks.rs` (random locks over files importing each other) and `tests/save_names.rs` (an engine's own store, and 3,000 random names).

## 0.47.0: options by their place

Decision 221 (2026-12-26), the project lead's.

- **`Item.from(place)` gives the option at a place,** counted from 0 in the order a loop goes in: with `state Item = [Oak, Pine];`, `Item.from(1)` is `Item.Pine`. It's `nothing` past either end. An option inside another counts, its group doesn't. Names work as before.
- **The mistake for an `int` given to a state shows it:** "To find the option at that place, counted from 0, write `Item.from(n)`". A number written out past the last option is a mistake before running.
- **Tests:** `tests/run/options_by_place.cas`, `tests/mistakes/options_by_place_mistakes.cas`.

## 0.46.0: lines that never run

Decision 220 (2026-12-26), the project lead's. Changing the state inside an `enter` ends it there, so what's written after it never happened, and nothing said so. It's now a mistake before running:

```
enter Waking {
    state: Awake;
    save();
}
```

"This line never runs: `state: Awake;` above it (line 2) leaves `Waking`, which ends this `enter`. Move it above `state: Awake;`, or put it in `enter Awake { … }`."

- **Code that has such a line stops checking out** until it's moved or taken out. It never ran, so nothing a game does changes.
- **Tests:** `tests/run/enter_changes_state.cas`, `tests/mistakes/never_runs_mistakes.cas`.

## 0.45.0: options from text, and names for saves

Two things making a farming game showed were missing (decisions 218 and 219, 2026-12-25), both the project lead's.

- **`Item.from(name)` finds the option text names:** with `state Item = [Oak, Pine];`, `Item.from("Oak")` is `Item.Oak`. It's `nothing` when there's no such option, so `Item.from(name) ?? Oak` gives one to fall back on. An option inside another is named by its path, as it's shown: `Item.from("Fruit.Apple")`. Before, the only way was a trick with `Json.read`.
- **The mistake for text given to a state shows it:** "`item` is an `Item`, but `name` is text. To find the option it names, write `Item.from(name)`, which is `nothing` if there's none." A name written out that no option has is a mistake before running.
- **A save's name can have spaces and letters of any language:** `Save.write("Day 3", …)`, `Save.write("Åses gård", …)`. Still 1 to 64 letters, digits, spaces, `_` and `-`, and capitals still don't matter, now in every language. Every save made so far is found as before.
- **Tests:** `tests/run/options_from_text.cas`, `tests/run/save_names.cas`, `tests/mistakes/options_from_text_mistakes.cas`.

## 0.44.0: locks are ready from the start

Decision 217 (2026-12-25), the project lead's. A single module is made before the first line of the file runs, so a value from the top of the file wasn't there yet: `int size: most;` in one silently held `nothing`, and nothing said so.

- **A `lock` with its value written out works there now:** `lock int most: 99;`, then `int size: most;` in a single module, in its `init`, in the methods `init` calls, or in a static field's starting value. Written out means a number, text without values in it, `true` or `false`; the `lock` can be in another file.
- **Anything else is a mistake before running,** once for each variable, with the fix:

```
int most: 99;
single module Bag {
    int size: most;
}
end
```

  `most` has no value here yet: `Bag` is single, so it's made before the first line of the file runs, and `most` is made on line 1. Make it a field of `Bag` instead (`int most: 99;`), above what uses it, and write `Bag.most` outside `Bag`. Or, if it never changes, write `lock` in front of it where it is: `lock int most: 99;`.

- **A program with this mistake no longer starts.** Before, it ran with `nothing` in the field.
- **Tests:** `tests/run/ready_locks.cas`, `tests/mistakes/before_the_top.cas`, `tests/projects/ready_locks`, `tests/projects/ready_lock_mistakes`, and a reload adding a lock with what uses it in `tests/reload.rs`.

## 0.43.0: a game with no source in it

The language is unchanged, and programs run exactly as they did. One addition for engines that share finished games.

- **For engines (docs/host-api.md):** `cas::host::Compiled` turns a translated program into Luau's bytecode, optimised as far as Luau does, and `Hosted::from_compiled` runs it with nothing translated: a game starts sooner, and its source isn't in what's shared. With lines, a problem names its line as before; without, the program is a little smaller. Only the version of Cas that made it reads it back.
- **`Options::native`** says whether code that runs often is made native code as it loads. On, as before, unless an engine turns it off.
- **Tests:** `tests/host_compiled.rs`.

## 0.42.0: an engine knows whose code it stopped in

The language is unchanged, and programs run exactly as they did. One addition for engines that stop game code half way.

- **For engines (docs/host-api.md):** while a program is paused in the middle of running code, `d.module(0)` gives the module whose code is running (and `d.module(1)` the one whose code called it, and so on up the call stack). So an engine can say *which* goblin it stopped in, and set its fields to try something before going on.

## 0.41.0: `cas` knows an engine's library

The language is unchanged, and programs run exactly as they did. The `cas` command, and so an editor using it, can now check the code of a game made in an engine as the engine itself does.

- **An engine leaves its library in the game's folder,** in a hidden folder called `.cas-host`: its library, the fields it gives every module (`entity`), and code it makes up itself. `cas check`, `cas info` and `cas test` read it, so `import Input from "game";` and `entity.position` are no longer mistakes there. The game's folder is then the one holding `.cas-host`, with no need for a `main.cas`.
- **Mistakes speak of the engine:** a name its library doesn't have is said to be missing from "Cascade Engine's library", and one it has but the file hasn't brought in gets the `import` line to write. A thing the game doesn't have yet (a sound, a tag) says where in the engine to add it.
- **`cas run` says where to play it** when a game is run by an engine, instead of running it with stand-ins that do nothing.
- **`cas info` gives the comment above a name** (`"about"`), so an editor can show what a method is for, in an engine's library and in the game's own code alike.
- **For engines (docs/host-api.md):** `cas::project::HostFolder` writes and reads the folder, and `cas::project::check_hosted` looks for mistakes without writing Luau.
- **Tests:** `tests/host_folder.rs`.

## 0.40.0: clearer names, and more for engines

Four things found while people made games with Cascade Engine: two about names in game code, and two the engine needs to show a game's values while it plays (decisions 215 and 216, with Claude's choices in OPEN.md, "Made in 0.40"). Programs that ran before run exactly as they did.

**Cas's own words as names: one clear mistake.** A method, field, variable or anything else named with one of Cas's own words gets exactly one mistake, on its own line, and nothing after it is lost:

```
module Door {
    method end() { print("shut"); }    -- line 2: `end` is one of Cas's own words, so it can't be used
}                                      --         as a name. Give it another name, like `myEnd`.
end
```

Before, `end` as a name also brought a confusing mistake about the module's `{` not being closed, and could hide every mistake after it. This works the same for every word of Cas's, wherever a name is made or used.

**Names spelt like Cas's words in other capitals work.** Capitals matter, so `timer` isn't `Timer`: `float timer: 0;` is a name like any other, and now `timer +: delta;` and `timer: 0;` work too, where before they said "Cas doesn't know `timer`. Capitals matter in names: write `Timer`." even though the field was there. The same for `cooldown`, `task`, `json`, `spring`, `blueprint`, a module called `Base`, and every other spelling of a Cas word that isn't itself one. The hint about capitals stays where the code really means Cas's own word: `timer t: 2;` (the type, then a name), `Print("hi");`, `random.int(1, 6)`, `END`.

**For engines (docs/host-api.md):**

- **A field holding one of the engine's own things** (a stand-in, such as an `Entity`) now comes to the engine as `Value::StandIn`, with the module's name and the engine's own handle for it, such as the entity's ID, given as `V.stand_in`'s new third value. So the editor's live Properties can say which entity a field holds. **An engine that matches every kind of `Value` adds one line for it.** One whose thing is gone is still `nothing`, as the game sees it; and since Cas asks `is_gone` whenever it reads, between frames too, it must answer rightly then.
- **Single modules by name:** `fields.single("Game")` gives a `single module`, so the editor can show and change `Game.money` while the game plays, with every call it already uses on modules. `fields.singles()` lists them. In Luau: `V.single`, `V.single_names` and `V.stand_in_handle`.

- **Saving:** a host's `Snapshot` keeps a stand-in with its handle. Cas's own `Save` and `Json` leave it out, as they do any module a field holds.
- **Speed:** unchanged (`tools/speed/speed.sh`, the pull request has the table).
- **Tests:** `tests/names.rs` (every Cas word as a name, in every place one is made or used, one mistake on its line; every other spelling of a Cas word working as a field, variable and method's value; and 400 random programs mixing both), `tests/mistakes/own_words_as_names.cas`, `tests/mistakes/names_like_types_mistakes.cas`, `tests/run/names_like_types.cas`, `tests/host_singles.rs`, and new tests in `tests/host_stand_ins.rs`.

## 0.39.0: slice from start to stop, the stop included

Decision 214 (2026-12-17), the project lead's, with Claude's choices for the edges (OPEN.md, "Made in 0.39"). `slice`'s second number is now **where to stop, not how many**, and the stop is included, for text and lists alike:

```
print("blåbær".slice(2, 3));          -- åb: letters 2 and 3
print("blåbær".slice(4, 10));         -- ær: up to the end
print([10, 20, 30, 40].slice(1, 2));  -- [20, 30]: positions 1 and 2
```

**Old code gives something different, with no mistake shown.** A `slice(a, b)` written for 0.38 meant "`b` letters (or items) from `a`"; it now means "from `a` to `b`". Check every `slice` in your code: **`x.slice(start, count)` becomes `x.slice(start, start + count - 1)`**, so `name.slice(0, 3)`, the first three letters, becomes `name.slice(0, 2)`, and `name.slice(2, 3)` becomes `name.slice(2, 4)`. A slice that starts at 0 just needs its second number one smaller. Only `slice` changes; every other program prints exactly what it did.

- **Edges:** a stop past the end gives up to the end; a start past the end, or a stop before the start, gives empty text or an empty list, even when the stop is below 0 (so `name.slice(i, i - 1)` is always empty, and `name.slice(0, n - 1)`, the first `n` letters, is `""` when `n` is 0); only a start below 0 is a mistake when written out, and stops the program, with the way to write it, when worked out while running. Letters are counted as before (æ, ø, å and 😀 one each), and lists by position in the order added, keeping items that are `nothing`.
- **Why the stop is included:** `slice(2, 3)` reads as "letters 2 and 3", the plainest reading. JavaScript's and Python's `slice` leave the stop out, C#'s `Substring` and Godot's `substr` take a count, and Lua's `sub` includes the stop but counts from 1, so someone coming from another language should check their slices.
- **Mistakes and hints** say "the stop included" with an example, and other languages' words point to `slice(start, stop)` saying the second number is where to stop: `substring`, `substr`, `Substring`, `sub` and `mid` on text, `sublist`, `take` and `GetRange` on a list.
- **`cas info`** shows `slice(int start, int stop)` for text and lists, with the new help.
- **Speed:** as quick as before (`cargo test --release --test speed new_tools_timed -- --ignored --nocapture`, the slice row).
- **Tests:** `tests/run/tools_text.cas` and `tools_lists.cas` (letters 2 and 3, one letter or item when start and stop are the same, a stop past the end, a start past the end, a stop before the start, `slice(i, i - 1)`, the first `n`, the last three, æøå and emoji, keyed lists and `nothing` items, and a stop below 0 written out and worked out, the first `n` for `n` of 0 to 3, and a start below 0 worked out, caught by `try`); `tests/run/stops_slice_below_zero.cas`; new lines in `tests/mistakes/tools_038_mistakes.cas` (a start below 0 written out on text and on a list, `substr`, `Substring`, `sub`, `sublist`, `substring` on a list); and new slices in `tests/fuzz.rs`.

## 0.38.1: quicker turning, every frame

Decision 213 (2026-12-17), the project lead's. A check of every 0.38 tool against how an RTS uses them found two slow spots, timed with a thousand units for a thousand frames:

- **Turning with a rotation that was just changed** (by `*`, `rotateTowards` or `lerp`), as a unit that turns every frame does, is about **2.5 to 3 times as quick**: such a rotation turns a direction straight from its quaternion, instead of working out its degrees and their sines first. `rotateTowards` works out its angle once instead of twice. A rotation turns a direction the same way whether or not its degrees have been read.
- **`keyOf` in a list of numbers, text, true or false, options or modules** is about **4 times as quick**: it uses Luau's own search.

The last of the 15 digits Cas shows can differ from 0.38.0 for a rotation that was put together, slid or turned towards something: the new answers are the more accurate ones (0.38.0 rounded the degrees on the way). Quarter turns still give whole numbers, and `rotateTowards` gives exactly what `lerp` gives for the same part of the way. Nothing else changes. Tests: `tests/run/tools_rotations_fresh.cas`, and three more pairs in `new_tools_timed`.

## 0.38.0: the missing everyday tools

Decisions 208 to 211 (2026-12-17), the project lead's choices of names, and 212, Claude's choices while building them (OPEN.md, "Made in 0.38"). Cascade Engine moves to 3D, and its first test game is an RTS with about a thousand units turning, aiming, finding the nearest enemy and adding up costs. Four groups of ready-made tools, all new; programs written before print exactly what they did.

**3D turning (RULEBOOK section 9, "Rotations"):**

```
Vector3 step: facing * Vector3.forward;                     -- a direction turned
Rotation both: tilt * spin;                                 -- turned by tilt, then by spin
facing: facing.rotateTowards(Rotation.lookAt(at, target), 90 * delta);
```

- **`*` with rotations:** `facing * dir` turns a `Vector3`; `tilt * spin` is one turn after another (the order matters); `facing *: turn;`. Any other sign with a rotation is a mistake showing what's meant, and so is a list written after one where nothing says whether it's a direction or a turn.
- **On a rotation:** `right()` and `up()` beside `forward()`, `lerp(to, t)` (the short way round), `rotateTowards(target, degrees)`, `angleTo(other)` and `inverse()`.
- **On `Rotation`:** `Rotation.around(axis, degrees)`, `Rotation.between(from, to)`, and `Rotation.lookAt(at, target, up)` with an `up` if you like.

**Vectors (section 9, "Vectors"):** `a.distanceSquared(b)` and `v.lengthSquared()` (the quick range check: `a.distanceSquared(b) < 6 * 6`), `v.limitLength(most)`, `v.planeProjection(normal)` (on the ground: `aim.planeProjection([0, 1, 0])`), and `a.signedAngleTo(b)`, with an axis for a `Vector3`.

**Text (section 9, "Text tools"):** `replace` (the first one), `replaceAll` (every one), `startsWith`, `endsWith`, `indexOf` (letters from 0, or `nothing`), `slice(start, count)` and `repeat(times)`, every position and count in letters: æ, ø, å and 😀 are one each.

**Lists (section 10, "Array tools"):** `units.convert(Unit u => u.at)` (what other languages call `map`), `sum`, `min` and `max` with a rule (`units.min(Unit u => u.at.distanceSquared(me))` is the nearest unit), and new lists from `reverse()` and `slice(start, count)`, `keyOf(value)` and `join(between)`.

**Maths (section 9, "Maths tools"):** `Maths.tan`, `asin`, `acos` and `atan` in degrees, `Maths.log(x)` and `Maths.log(x, base)`, `Maths.exp(x)`, `Maths.snap(x, step)` for numbers and vectors, and `Maths.infinity`.

- **Mistakes** for each, with the fix, and other languages' names pointing to Cas's: `map` shows `convert`, `substring` shows `slice`, `then` on a rotation shows `*`, `flattened` shows `planeProjection([0, 1, 0])`.
- **`cas info`** lists every new tool with its signature and help (docs/editor-json.md).
- **Speed:** the busiest new helpers are native code (eight more, in `tests/speed.rs`'s count); turning a direction works out a rotation's nine numbers once and keeps them; putting turns together works out the degrees only when they're read; and `convert`, `sum`, `min` and `max` with a one-line rule are written straight into the program's own loop, as a loop by hand is. Each is as quick as the loop it replaces, or quicker (`cargo test --release --test speed new_tools_timed -- --ignored --nocapture`): `convert` 1.5 times as quick as a loop with `add`, `join` 70 times as quick as joining in a loop, turning a thousand units each by its own facing 1.8 times as quick as the sines by hand, the nearest unit and a sum a little quicker than their loops, and the squared range check the same as `distanceTo` in a loop (in Luau's native code a square root costs little; the loop around it is most of the time). The speed programs and big programs time the same as 0.37.
- **Tests:** `tests/run/tools_rotations.cas`, `tools_vectors.cas`, `tools_text.cas`, `tools_lists.cas` and `tools_maths.cas` (normal use, every edge: empty lists and text, æøå and emoji, vectors of length 0, opposite directions and turns, `nothing` in lists, destroyed modules, keys of their own, plain `Array`s, a rule that changes its list); `tests/mistakes/tools_038_mistakes.cas`, every mistake word for word; the new tools in `tests/fuzz.rs`'s random values and vector maths with `nothing` in a part, and in `tests/speed.rs`'s random programs, which print the same both ways (the old way calls the runtime's helpers for the rules written in place); and `new_tools_timed`, each tool against its loop.

## 0.37.0: work the engine does, awaited by game code

Decision 207 (2026-12-17), the project lead's, with Claude's choices while building it (OPEN.md, "Made in 0.37"). Cascade Engine moves to 3D, and its first test game is a small RTS, with about a thousand units finding paths at once: work for the engine, on all its cores. Now game code can wait for it like any `async` method, and only that code waits:

```
Array(Vector3) path: await World.findPath(at, target);
```

**Nothing is new for game code,** and nothing changes for a host that doesn't use it. For hosts (docs/host-api.md, "Work the engine does"):

- **`Hosted::later(f)`** (`V.later(f)` in Luau) marks the host's version of an `async` method in `V.hosted` as answered later. Each call gives `f` a new **`Pending`**, a small number the engine's worker threads can carry (`Send + Copy`), then the module and what the method takes; `f` starts the work and gives back nothing. `V.later` on a method that isn't `async` is a problem as the program starts.
- **`Hosted::finish(pending, &value)`** answers with a `Value` of the method's type, checked and made as `Fields::set` does; **`finish_lua`** (`V.finish` in Luau) with Cas's own Luau value, checked only for what it is, about three times as quick; **`fail(pending, message)`** when the work can't be done. Each says whether Cas took it: finishing a call cancelled, already answered or never made is quietly passed over. **`Hosted::answers()`** gives the same three to keep where there's no `Hosted` at hand.
- **The waiting code goes on as the next frame begins,** in the order the host answered; an answer for held code (`Hosted::hold`) waits until it's let go. `nothing` is always an answer. A failure, or an answer of the wrong type, is a problem on the line of the code awaiting it, which `try` catches.
- **`Hosted::take_cancelled()`** (`V.take_cancelled()`) lists, once each, the calls Cas stopped waiting for: the waiting code stopped, its state left, its module destroyed, a reload that took its state away, or `quit`. **`Hosted::is_waiting(pending)`** asks about one.
- `await all(…)`, `await first(…)`, kept `Task`s, the debugger's stepping over (`waiting(file, line)`) and reloading all work with these as with any task. `Hosted::status()` is `Busy` while a call waits.
- **Speed:** starting 1,000 waits takes about 8 ms, less than awaiting a method of Cas's own that waits; answering them about 5 ms with `Value`s or 1.5 ms with `finish_lua`; and the frame they go on in about 1.7 ms (5,000: 55, 23 or 10, and 12 ms). A waiting call has no coroutine of its own.
- **Inside:** the Luau Cas writes gives a module with `async` methods that give something back an `M.__gives` (their types, for checking answers), and `Value`s are made into plain tables a little quicker, for `Fields` and the rest too.
- **Tests:** `tests/host_await.rs` (every kind of answer and its order, worker threads, a host in Luau, every way of cancelling, finishing twice and after a cancel, failures and wrong answers word for word, `strict;`, holding, a reload, `all` and `first`, a stand-in's method, the debugger stepping over, and random orders of starting, answering, failing, stopping and holding that must never leave code stuck or a call ended twice), and in `tests/speed.rs` the memory a wait takes (`tests/speed/host`, a frame where every unit asks at once) and `engine_waits_timed` for the numbers.

## 0.36.0: Json, values as JSON text and back

Decisions 203 to 205 (2026-12-16), the project lead's, and 206, Claude's choices while building it (OPEN.md, "Made in 0.36"). **`Json`** is a new ready-made tool, beside `Save`, `Maths` and `Random`, for data files, settings, mods and, later, the web (RULEBOOK section 15).

- **`Json.write(value)`** gives a `string` of compact JSON: numbers, text and `true`/`false` as they are, `nothing` as `null`, vectors and rotations as `{"x":…,"y":…}` (and `"z"`), colours as `{"r":…,"g":…,"b":…,"a":…}`, options as their name (`"Awake.Wary"`), blueprints as their module's name, `bigInt` as text, data blocks as objects, arrays keyed 0, 1, 2 … as lists and other arrays as objects, grids as lists of rows, and modules as objects of their public fields, with `"state"` first and their parts inside. **Private and static fields are left out.** A field holding another module is written as `null`, with the same hint before running that `Save.write` gives.
- **`Json.read(text)`** reads the text as the type of the place it goes: `Item web: Json.read(text);`, `Hero h: Json.read(text);` (a new one, without running `init` or `enter`), `Array(int) scores: Json.read(text);`; and `Json.read(text, Game);` puts the values into a module already made, such as a single module. Names the type doesn't have are passed over; names the text leaves out keep their starting value.
- **When the text doesn't fit** (it isn't JSON, or a value is of the wrong type anywhere), `Json.read` gives `nothing`, or changes nothing in the module, and shows a **warning**: "main.cas, line 12: Warning: Json.read gave nothing: `items[2].price` should be a whole number (int), but the text has "ten". Check the text, or ask `is shop != nothing?` before using it."
- **Warnings are new.** They're shown where problems are, but stop no code, even with `strict;`, aren't caught by `try`, don't fail a test, and don't make `cas` end with 1. Each is shown once for each line and message, at most ten different ones for a line. `cas test` shows them under what the test printed. The debugger and `--reload` send a new `warning` message (format still 1: docs/debug-json.md). A host gets them through its `problem`, as a `Stop::Problem` whose message starts `Warning: `, which `Stop::is_warning()` asks (docs/host-api.md); `cas::run::TestResult` has a new `warnings` field.
- **Mistakes before running,** each with the fix: no type to read into, a single module or an ability read as a new one, something that isn't text to read, a value that can't be written (a plain `Array`, an array or grid of modules, an array with a module as a key, a method, a timer and the rest of what's happening), `Json.write` on a line of its own, a `Json.read(text, …)` used as a value, and a tool `Json` doesn't have. `Json` is now one of Cas's words, so it can't be a name.
- **`cas info`** lists `Json.write` and `Json.read` among the tools, with their signatures and help (docs/editor-json.md).
- **Saves** are read by the same reader of JSON, which now also takes letters written in two halves (`\ud83d\ude00`) and refuses numbers JSON doesn't allow (`01`, `1.`); saves Cas writes have neither, so nothing changes for them.
- **Tests:** `tests/run/json_write.cas` (every kind of value), `tests/run/json_read.cas` (everything written read back the same, web-style text with extra names, missing names and nulls, and reading into a module), `tests/run/json_warnings.cas` (every way text can fail to fit, each with its warning and line, into a module changing nothing, the ten-a-line limit, and `try`), `tests/projects/strict_json` (a warning under `strict;` in another file stops nothing), `tests/mistakes/json_mistakes.cas`, `tests/json.rs` (warnings as hosts and engines get them; random text, right or broken, read as twenty kinds of value, which never crashes or shows Luau's own words; random values and modules written and read back unchanged), a `warning` message in `tests/debug.rs`, `cas run` and `cas test` with warnings in `tests/cli.rs`, and the speed program `tests/speed/json.cas`.
- **Speed:** a thousand small modules (a few fields, a vector, a data block, an array) are written in about 11 ms and read back in about 22 ms.

## 0.35.0: Veer is renamed Cas

Decision 202 (2026-12-16), the project lead's: the language is now **Cas**, the scripting language for **Cascade Engine** (the engine, called Veer Game Engine until now, is renamed too). It's a clean break: the language itself, and everything a program does, stays exactly the same; only the names change.

- **Files end in `.cas`.** A game starts from `main.cas`, the project folder is the one holding the `main.cas`, and a library lives at `libraries/<name>/main.cas`. A file with any other ending, `.vr` included, is treated as any other non-Cas file: `cas run hero.vr` says it isn't a Cas file. There's no special message for old `.vr` files, since nobody has a project yet.
- **The command is `cas`** (`cas.exe` on Windows): `cas run`, `cas check`, `cas test`, `cas format` and `cas info`. `cas --version` says `Cas 0.35.0`.
- **Every message says Cas,** and names files with `.cas` (`main.cas, line 4: …`).
- **The Rust crate is `cas`:** a host writes `cas = { git = "https://github.com/Rhyslos/Cas" }` in its Cargo.toml, and `cas::host::Hosted`, `cas::mlua` and so on in its code. Nothing else in the host API changed.
- **JSON fields named after the language are renamed** (everything else in the JSON stays exactly the same): `cas info`'s `"veer"` (the version) is now `"cas"` (docs/editor-json.md); the debugger's and hot reload's `ready` event has `"cas"` for its version rather than `"veer"`, and the `breakpoints` event's `veerFile` is now `casFile` (docs/debug-json.md, used by `--reload` too). A save file starts `{"cas": 1, …}` rather than `{"veer": 1, …}`, so a save written by Veer isn't read: as with any file that isn't a save, `Save.read` gives `nothing`.
- **Inside the Luau Cas writes,** the debugger's call number is `_cas` (was `_veer`), and the runtime's tables are named by `__cas` in their metatable (was `__veer`), which a host's Luau can read.
- **Releases** are `cas-<version>-windows-x64.zip` and `cas-<version>-linux-x64.zip`, holding `cas.exe` or `cas`, published on [Cas's releases page](https://github.com/Rhyslos/Cas/releases).
- **0.35 includes 0.34** (a host can hold a module still, below), which was never released on its own.

### Changing your code

- Rename each `.vr` file to `.cas`: `main.vr` becomes `main.cas`, and a library's `main.vr` becomes `main.cas`. What's inside the files stays the same (an `import … from "goblin"` is written without the ending, as before).
- Run `cas` instead of `veer`: `cas run main.cas`.
- A host: change `veer` to `cas` in its Cargo.toml (the address is now `https://github.com/Rhyslos/Cas`) and `veer::` to `cas::` in its code; an editor reading the JSON reads `cas` and `casFile` where it read `veer` and `veerFile`.

## 0.34.0: a host can hold a module still

Decision 201 (2026-12-16), the project lead's, for Veer Game Engine's dialogue: a conversation holds the game still, while the dialogue box, screens and code for the whole game go on. Nothing a program does changes unless its host holds something; no new words in the language.

- **`Hosted::hold(module, true)`** holds one of the program's modules still, and `Hosted::hold(module, false)` lets it go (`V.hold` from a host's Luau; `Hosted::is_held` and `V.module_held` ask). While it's held, its time stands still: its `update` doesn't run, its tweens don't slide, and its timers (`after`, `every`), its waiting code (`wait 2;`, and code waiting in its methods) and its `wait { … }` (neither asked nor timed out) don't come due. Let go, they all carry on as if no time had passed for it: a timer half a second from firing fires half a second later. It still hears events and its methods still run when called; waiting code they start stands still with it. Holding one already held, or letting go of one that isn't, changes nothing; anything but a module is a plain problem.
- `timer.left()` on a held module's timer stays where it was when the hold began.
- Cooldowns aren't held: they count the game's own time, as before.
- **Tests:** `tests/host_hold.rs`: a held module's `update`, tween, timers and waiting stand still for four seconds while another module goes on, then carry on from exactly where they stopped; events and methods while held, and waiting code they start; holding twice; and the refusal.

## 0.33.0: big programs start and reload quicker

Decision 200 (2026-12-16), the project lead's, on two conditions: it causes no issues, and it doesn't touch the method safety net. Nothing a program does or prints changes: the same output, the same mistakes and problems with the same words and lines, every method still guarded on its own (a problem stops only that method), and the debugger, hot reload's reports and kept values, hosts and saves as before.

- **Only the code that runs often is made native code.** Since 0.30, the whole program was turned into the computer's own native code every time it started, setting up included, which took longer the bigger the program got (about 590 ms for 14,000 lines on a slow computer). Now only the code that runs often is: methods, `update`, `enter` and `exit`, timers' blocks and other blocks made on the spot, the question waiting code asks every frame, tweens, and pieces of the top of a file with a loop in them. Setting up (the rest of the top of a file, `init`, fields' starting values, modules' tables, states and data blocks) runs once and stays plain Luau. It's done by marking that code `@native` in the Luau Veer writes, which Luau reads as "make only these native". A program of 14,000 lines starts about a tenth quicker; frames run as fast as before.
- **A reload makes again only the files that changed.** Before, every reload (saving in Ledger with `--reload`, or a host's `Hosted::reload`) turned every file of the project into Luau's bytecode and native code again. Now a file whose new Luau is exactly what was loaded last time runs what was made from it then, which does the very same. From the second reload of a session, changing one method in a 14,000-line game goes in in about 160 ms rather than 420; the first reload of a session still makes every file once, as new code is written a little differently from the code a program starts with. Most of what's left is translating the project again.
- **`veer test`** makes less native code for each test too, as each test loads the program afresh.
- **Tests:** `tests/native.rs` writes big programs (many files of modules with states, methods, `update`, `enter` and `exit`, events, timers and setting up) and runs them, every program in `tests/run` and `tests/projects`, problems in native and plain code, and a session of ten reloads, both ways: as now, and with every piece native and reloaded whole, as before (`veer::luau::native_everywhere`). They must print, stop and report exactly the same. `tests/speed.rs` checks that setting up is never marked, and its random programs written the old way are now also made native whole. `tools/speed/big.sh` times the big programs starting and reloading.

Before and after, on big programs (`tools/speed/big.sh`; the first reload of a session, and the quickest after it; 2-core computer):

| Program | Veer 0.32.0 | Veer 0.33.0 |
| --- | ---: | ---: |
| small (3371 lines): start | 126 ms | 113 ms |
| small: reload one method (first / later) | 107 / 98 ms | 90 / 39 ms |
| small: reload one file (first / later) | 110 / 98 ms | 93 / 40 ms |
| small: a frame | 0.13 ms | 0.12 ms |
| large (13466 lines): start | 502 ms | 454 ms |
| large: reload one method (first / later) | 453 / 426 ms | 386 / 163 ms |
| large: reload one file (first / later) | 423 / 421 ms | 408 / 161 ms |
| large: a frame | 1.00 ms | 0.97 ms |

The speed programs, the quickest of seven runs, with starting Veer:

| Program | Veer 0.32.0 | Veer 0.33.0 |
| --- | ---: | ---: |
| arithmetic | 82 ms | 81 ms |
| arrays | 140 ms | 141 ms |
| events | 371 ms | 374 ms |
| game | 251 ms | 246 ms |
| methods | 211 ms | 213 ms |
| mixed | 256 ms | 258 ms |
| movement | 236 ms | 205 ms |
| states | 416 ms | 414 ms |
| timers | 197 ms | 198 ms |
| vectors | 64 ms | 63 ms |

These differ by no more than the noise between runs (a few milliseconds either way).

**Changing your code:** nothing needs changing. Hosts: nothing needs changing either (docs/host-api.md, "Changed in 0.33").

## 0.32.0: faster again, from the speed review, and plain messages for vectors with nothing in a part

Decision 199 (2026-12-12), the project lead's: the speed review's nine findings, all approved, and one bug fixed. Apart from the bug fix, nothing a program does or prints changes: the same output, the same mistakes and problems with the same words and lines, and the debugger, hot reload, hosts and saves as before.

- **Starting is quicker:** Veer's runtime is turned into Luau's bytecode once, when Veer is built (`build.rs`), rather than every time a program starts, and at Luau's optimisation level 2. Its busiest helpers (loops' and arrays' tools, vector maths, events, `update`, timers, tasks) are marked `@native` and made native code as it loads: only those, as making all of it native added about 86 ms to every start. Its lines are kept, so a problem inside it names the same line. The debugger still reads it as plain Luau at level 0, with nothing native.
- **`veer test` no longer makes the whole runtime native for every test:** forty tests took 3.4 seconds and now take a quarter of one. Each test loads the ready-made runtime, with no native code, as each runs only briefly.
- **Loops through arrays and grids read their items in the program's own code** rather than calling a function for each one, about two and a half times as fast. Everything stays as it was: a loop goes through the items as they were when it started (a copy is made only when something changes the array during the loop), `skip`, `stop` and `return` work as before, waiting code inside a loop waits as before, and a method can still hold as many loops inside each other. `find`, `first`, `any`, `all` and `count` with a rule go through the array the same way, with nothing copied unless the rule changes it.
- **Destroying a module kept in a big array** goes straight to the key it's under, noted as it went in, rather than looking through the whole array (a module in an array more than once is still looked for), and the array's largest key is found from its end: about thirteen times as fast with a thousand items.
- **`has(value: …)` and `remove(value: …)`** on an array of `int`, `float`, `string`, `bool`, options or modules compare each item as it is, without copying the array: about seventeen times as fast. `sum()`, `min()`, `max()` and `Random.pick` copy nothing either.
- **`update`** is found and run with fewer calls in between, and waiting code is let go on only when there is some.
- **`veer check`** (what Ledger runs as you type) checks without writing the program's Luau, finding the very same mistakes and hints: nearly a third quicker.
- **Text:** whole numbers are turned into text three to four times as fast below 1e15 (`tostring`, with the very same digits), and text is compared letter by letter until two differ, rather than working out every letter of both first: about thirty times as fast, in exactly the same order.
- **Speed tests:** a new program, `game` (a game's frame as it might really be: 300 enemies, bullets, a grid, an event and a line about it all). `tests/speed.rs` also counts calls to `V.each`, `V.grid_each` and the general `has`/`remove` in the speed programs, sweeps whole numbers to check they show the same digits as before, compares random text both ways, and writes random programs with loops, destroying, `has`/`remove`, rule tools and text both ways (the old way now also calls `V.each`, compares the general way, copies for every tool, looks through every array when destroying, finds each `update` through the old calls, and shows numbers and compares text the long way).

### Fixed

- **Maths on a vector with `nothing` in a part** (`at.y: maybe;`, then `at + [1, 1]`) showed Luau's own message, like `runtime:2495: attempt to perform arithmetic (mul) on nil`, with no line of the program; such messages from different lines looked the same, so only one was shown. Now it stops with a plain message naming the part, the vector as the program wrote it and the line: "at's y is nothing, so at can't be added to. Give y a number first: `at.y: 0;`." Each says what couldn't be done: added to, taken away, multiplied, divided, made negative, its length found, made length 1, blended, moved, turned, bounced off, and so on. This covers `+`, `-`, `*`, `/`, `-v`, `length`, `normalized`, `dot`, `distanceTo`, `lerp`, `angleTo`, `moveTowards`, `rotated`, `reflect`, `perpendicular`, `cross`, `Spring.follow`, `Rotation.lookAt` and `Maths.bezier`. A vector the runtime itself is using (a tween's) is called "this vector".

**One thing that can move, as before:** how many times a method that calls itself without end gets to call itself before it stops (with the same message) depends on how deep each helper goes, which moved again for some such programs.

Before and after, the quickest of five runs, with starting Veer (2-core computer):

| Program | Veer 0.31.0 | Veer 0.32.0 |
| --- | ---: | ---: |
| arithmetic | 112 ms | 108 ms |
| arrays | 342 ms | 184 ms |
| events | 719 ms | 526 ms |
| game | 481 ms | 341 ms |
| methods | 400 ms | 280 ms |
| mixed | 466 ms | 346 ms |
| movement | 389 ms | 285 ms |
| states | 688 ms | 564 ms |
| timers | 374 ms | 255 ms |
| vectors | 127 ms | 92 ms |

| Also measured | Veer 0.31.0 | Veer 0.32.0 |
| --- | ---: | ---: |
| Starting (`print("hi");`) | 19 ms | 16 ms |
| One frame of `game` | 0.71 ms | 0.52 ms |
| `veer test`, forty tests | 3,430 ms | 232 ms |
| `veer check`, 14,000 lines | 95 ms | 66 ms |

**Changing your code:** nothing needs changing. Hosts: nothing needs changing either (docs/host-api.md, "Changed in 0.32").

## 0.31.0: faster vectors, events and states, doing exactly the same

Decision 198 (2026-12-12), the project lead's, the second part of decision 197's work. Nothing a program does or prints changes: the same output, the same mistakes and problems with the same words and lines, and the debugger, hot reload, hosts and saves as before.

- **Vector sums and tools for a size known before running:** `a + b`, `v * 2`, `-v`, `at.length()`, `normalized()`, `distanceTo`, `dot`, `lerp` and setting a part (`at.y: 0;`) each call a helper for that size (`V.v3add`), which doesn't ask the vector's size while running or call another helper, and `at +: speed * delta;` makes one vector, not two. Each works out the very same numbers in the same order. A vector holding `nothing` in a part goes to the general helper, which stops with the message it always has.
- **Vectors stay as they were underneath,** each a small table that's never changed. Luau has a vector of its own, but it keeps each part in less room than a number, so `0.1` would come back as `0.10000000149011612` and `16777217` as `16777216`: what programs print would change.
- **Luau finds its own tools once:** for a run Veer starts itself (`veer run`, `veer test`, `veer run --reload` and `Game`), Luau is told its built-in tools (`math`, `table`, `setmetatable` …) never change, so it finds each as the code is loaded and runs the simplest in place rather than calling them. Not when debugging, and not in a host's own Luau, whose globals are the host's (docs/host-api.md says how a host can turn it on).
- **`enter`, `exit` and tasks:** a task that ran to its end hands its coroutine on to the next task rather than a new one being made each time; a task, timer or scope makes its lists of what's inside it, who it belongs to and who awaits it only once something goes in them.
- **Events:** hearing an event no longer copies the list of its links (a list being heard is never changed: a link made or cut meanwhile changes a copy), and an event is one table rather than two.
- **Frames:** the lists of modules with `update`, of tweens and of code waiting for a question are made again only when something in them has ended, an `every` timer reuses its place in the queue of timers, and a piece of code that sent no events and wasn't stopped calls nothing more as it ends.
- **Speed tests:** two more programs, `movement` (five hundred modules steering with vectors) and `timers` (timers and tweens). `tests/speed.rs` now also counts calls to the general vector helpers, checks that hearing an event copies nothing, that a frame makes no new lists when nothing ended and that tasks reuse their coroutines, and writes random programs with vectors, events and states both ways (the old way now also asks each vector's size while running, makes each task a new coroutine and copies each event's links).
- **Kept as it was:** an `enter` or `exit` that can't wait still runs as a task of its own, in its own coroutine, with as much room for code inside it as before.
- **One thing that can move, as it could between 0.29 and 0.30:** a method that calls itself without end still stops with the same message, but how many times it gets to call itself before Luau runs out of room depends on how deep each helper it uses goes, so for some such programs it now gets one level further, and the message may name the line it was on rather than no line.

Before and after, the quickest of five runs (with starting Veer; `mixed` is the program first measured for 0.30):

| Program | Veer 0.30.0 | Veer 0.31.0 |
| --- | ---: | ---: |
| arithmetic | 109 ms | 114 ms |
| arrays | 356 ms | 335 ms |
| events | 1215 ms | 765 ms |
| methods | 460 ms | 398 ms |
| mixed | 664 ms | 471 ms |
| movement | 752 ms | 384 ms |
| states | 915 ms | 701 ms |
| timers | 458 ms | 355 ms |
| vectors | 286 ms | 124 ms |

**Changing your code:** nothing needs changing. Hosts: nothing needs changing either (docs/host-api.md, "Changed in 0.31").

## 0.30.0: faster, doing exactly the same

Decision 197 (2026-12-11), the project lead's. Programs run faster; nothing a program does or prints changes: the same output, the same mistakes and problems with the same words and lines, and the debugger, hot reload, hosts and saves as before.

- **Checks for `nothing` cost no call when the value is there:** the program asks in its own Luau (`(lives or V.miss("…"))`, or `if x == nil` for a `bool`, where `false` is a value), and a module held by a variable is asked whether it's destroyed in place too.
- **Checks that can't fail are left out:** numbers written as themselves, loop counters, `self`, dividing by a number written as itself that isn't 0 (`i % 7`), and a local `int`, `float`, `string` or `bool` given a value and never set again in its block.
- **A sum set straight into a variable or field** (`score +: 10;`, `hp: hp - hit;`) is checked to still fit in an int in place, and, as before, only set once it fits.
- **An item taken out of a plain `Array` as a module** is checked in place when it's one of that very module, which it almost always is.
- **Loops copy their array only when it changes during the loop.** A loop still goes through the items as they were when it started, whatever is added, removed or destroyed inside it; the copy is made only then (for grids too).
- **Native code:** the program is run as Luau's native code (mlua's `luau-jit`), except when debugging; Veer's runtime stays plain Luau, which starts about 50 ms sooner. Hosts get it too (docs/host-api.md).
- **Smaller savings in the runtime:** no work after a piece of code when it sent no events, and a state's chain of options worked out once.
- **Speed tests:** seven programs in `tests/speed`, each with its own focus, timed by `tools/speed/speed.sh`; `tests/speed.rs` counts the checking calls in their Luau, so a change that brings needless ones back fails, and runs random programs written the new way and the old, which must print exactly the same.
- **Kept as it was:** each method is still guarded on its own (a problem inside it stops only it, and the code that called it carries on), which needs Luau's `pcall` around every method call; it's the biggest cost left in method calls.

Before and after, the quickest of five runs (with starting Veer):

| Program | Veer 0.29.0 | Veer 0.30.0 |
| --- | ---: | ---: |
| arithmetic | 390 ms | 81 ms |
| arrays | 512 ms | 262 ms |
| events | 1081 ms | 856 ms |
| methods | 462 ms | 329 ms |
| mixed | 1079 ms | 482 ms |
| states | 761 ms | 653 ms |
| vectors | 221 ms | 195 ms |

**Changing your code:** nothing needs changing.

## 0.29.0: comments over several lines, and single quotes

Decisions 194 and 195 (2026-12-11), the project lead's, from the review of the early decisions, which is now finished (decision 196). Nothing that worked before changes meaning.

- **Comments over several lines:** everything from `--[[` to the next `]]` is a comment, however many lines it takes, as in Lua. They don't nest (the first `]]` ends one), only `--[[` written together opens one (`---[[`, `-- see [[` and `--[==[` are comments to the end of their line), and `--[[` inside text is text. A `--[[` with no `]]` is a mistake on the line it opens, saying to add `]]` where the comment should end.
- **Text in single quotes:** `'like this'` works exactly as `"like this"`, values in braces (`'{name} has {hp} hp'`), number patterns (`'{price:0.00}'`) and backslashes alike. A `"` inside single quotes needs no backslash, nor a `'` inside double quotes: `'She said "hi"'`, `"it's"`; `\'` writes a `'` inside single quotes. Imports (`from 'veer-kit'`), saves, tests and hints take either. The old mistake "Text goes in double quotes" is gone; an unclosed text in single quotes says how to write an apostrophe.
- **`veer format`** keeps comments over several lines exactly as written, and one written before code on its line (`print(--[[ hp ]] 3);`) stays with that code. Code written after the `]]` of a comment over several lines can't be laid out, so that file is left as it is, with a mistake saying to start the code on a new line. Quotes are never changed.
- **Tools:** `veer info`, the debugger and hot reload work as before; a line inside a comment has no code, so a breakpoint there moves to the next line with code.

**Changing your code:** nothing needs changing.

## 0.28.0: fields straight in the module

Decision 193 (2026-12-11), the project lead's. A change to how modules are written: programs with `has { }` need changing (below).

- **Fields are written straight in a module:** `int hp: 10;` on its own line inside `module Goblin { … }`, with no `has { }` around it. Everything fields had works the same: hints (`(0..20, "tip")`), `group "…";` headings, `private`, `static`, `lock`, parts in an assembly, the module's own `state: Mood.Calm;`, and fields given a new starting value written short (`cost: 7;`) in a module built on another.
- **Any order:** fields, `init`, methods, `update` and the rest can come in any order. Starting values are still worked out in the order written, all before `init` runs.
- **`init { }` stays optional, and is the one place for setup code.** Code written straight in a module (`print("made");`, `World.foes.add(self);`, `hp +: 1;`) is a mistake showing the line moved into `init`, or into an `async` method for code that waits.
- **`has { }` is a mistake** that shows the lines to write without it. `veer format` doesn't change it by itself, since it leaves files with mistakes as they are.
- **`hp: 5;` straight in a module** without such a field in the module it's built on is a mistake saying a field needs its type (`int hp: 5;`), or showing it in `init` if it's meant as setup.
- **Fixed:** a module built on one filled in with a type Veer doesn't know (`module BulletPool like Pool(Bullett)`) is now a mistake naming the type; before, it could stop the translator.
- **Tools:** `veer info`, a host's field tools and Properties (hints and groups), hot reload (fields added, taken out or retyped anywhere in a module), the debugger, `Save` and `veer format` (which keeps the order as written) work as before.

**Changing your code:** take out each `has {` and its `}`, keeping the fields inside, one to a line: `has { int hp: 10; }` becomes `int hp: 10;`, and

```
module Goblin {
    has {
        int hp: 10;
        private int rage: 0;
    }
}
```

becomes

```
module Goblin {
    int hp: 10;
    private int rage: 0;
}
```

Veer's mistake on each `has` shows the lines to keep. For hosts: a library's own `.vr` files need the same change; nothing in the Rust or Luau tools changes.

## 0.27.0: options without the state's name

Decision 192 (2026-12-11), the project lead's. Nothing that worked before changes meaning.

- **A state's option on its own:** where Veer already knows the place holds a state, `mood: Busy;` works for `mood: Mood.Busy;`, and inside a module `state: Angry;` for `state: Mood.Angry;`. An option inside another keeps its path without the state's name: `mood: Awake.Wary;`. It works for variables, fields, array items, values given to methods and events, `return`, `==`, `!=` (either side), `in`, typed arrays, data blocks, and `either`, `??` and `check` giving a value. The full form keeps working.
- **Mistakes:** an option written short where Veer can't tell the state (`print(Busy)`, a plain `Array`, a module's `state:` in its `has`) shows the full form; one the state doesn't have lists its options with the nearest; a name that could be both a variable and an option asks for the option in full.
- **`veer info`:** an option written short points to the option's definition, so hover and rename work. `veer format` leaves both forms as written.

**Changing your code:** nothing needs changing. A program that used a variable with an option's name where a value of that state goes, with the variable of that state too, is now a mistake asking which is meant.

## 0.26.0: game extras

Decisions 182 to 191 (2026-12-10): additions the project lead approved, their names and shapes filled in by Claude at the project lead's request (OPEN.md, "Made in 0.26"). Nothing that worked before changes meaning.

- **Smooth following:** `Spring cam: 0.3;` (about how many seconds it takes to catch up), then `at: cam.follow(at, target, delta);` for numbers and vectors. It keeps its speed between frames and never goes past the target; `cam.reset();` takes the speed away.
- **Easing as a tool:** every way to slide is a tool too: `Ease.Out(0.5)` gives how far along at half way through. And `Maths.smoothStep(a, b, x)`: 0 at `a`, 1 at `b`, a smooth climb between.
- **Angles the short way round:** `Maths.deltaAngle(a, b)` (from -180 to 180), `Maths.moveTowardsAngle(now, target, step)` and `Maths.lerpAngle(a, b, t)`.
- **Vectors:** `v.reflect(normal)`, and for a `Vector2`, `v.rotated(degrees)` and `v.perpendicular()`. New ready-made directions: `Vector3.down`, `.left`, `.back`, and `Vector2.up`, `.down`, `.left`, `.right`.
- **Tweens that go round again:** `… back and forth`, `… repeat 3`, `… forever`, after `over` and `ease`: `tween bob.y: 1 over 0.8 ease Ease.InOut back and forth forever;`. `await tween … forever` is a mistake.
- **A tween as a value:** `Tween t: tween door.at: [0, 5, 0] over 1.5;`, then `t.stop();` (it stays where it got to), `t.done()`, and `await t;`; `all( … )` and `first( … )` take tweens too.
- **Random extras:** `Random.range(2.5, 7.5)` (always a `float`), `Random.insideCircle()` and `Random.insideSphere()`.
- **Random numbers of the game's own:** `Random dice: 42;` is a generator from a seed with `Random`'s tools (`dice.int(1, 6)`, `dice.pick(loot)` …) and `list.shuffle(dice)`. It's apart from the shared `Random` and `Random.seed`, the same on every computer, and a save keeps where it's got to, so a loaded game rolls what it would have rolled.
- **Curves:** `Maths.bezier(start, bend, end, t)`, and with two bends, `Maths.bezier(start, bendA, bendB, end, t)`, for numbers and vectors.
- **Colours:** `c.r`, `c.g`, `c.b` and `c.a` can be read; `a.lerp(b, t)`, `c.withAlpha(0.5)` and `Colour.fromHSV(hue, strength, brightness)`.
- **`veer info`** lists every new tool for an editor's suggestions (docs/editor-json.md), with a game's own `Random` tools apart from `Random.`'s (no `"box"`).
- **For hosts:** a field holding a `Spring`, a `Tween` or a game's own `Random` is read as `Other` and can't be given by the host, as for a `Cooldown`. A host's `chance` still gives the shared `Random`'s numbers; a game's own generators never ask it (docs/host-api.md).

**Changing your code:** `Spring` and `Tween` are Veer's words now, as types are, so a module, variable or method of either name needs another. Mistakes that said a colour's numbers, `Vector3.left` or `Vector2`'s directions couldn't be used are gone, since they can.

## 0.25.4: plainer mistakes about the host's own modules

Nothing in the language changes.

- **A field or method the host's own module doesn't have** (one from its library, such as a game engine's `Input`) no longer says to add it to that module, which can't be done: it says the module comes ready-made from the program running the code, so nothing can be added to it there. A program's own modules still say how to add one.

## 0.25.3: faster vector sums and stand-ins

A speed fix. Nothing in the language changes, and nothing a program does or says changes.

- **Vector sums:** `+`, `-` and `*` on vectors make their answer in one step, instead of through three small helpers. They're in nearly every line that moves something.
- **For hosts (Luau):** `V.vector2`, `V.vector3` and `V.rotation` check their numbers in one line, without a call. A host's stand-in looks for a field before anything else, since reading one is by far the most common thing asked of it. In Veer Game Engine, a game moving 1,000 units with Veer code spends about 15% less time on it.

## 0.25.2: faster vectors from hosts

A speed fix for hosts only. Nothing in the language changes, and nothing a program does or says changes.

- **For hosts (Luau):** `V.vector2`, `V.vector3` and `V.rotation` let ordinary numbers straight through, and check the long way only when one isn't. Each made two small lists on every call just to check its numbers, which cost about 0.45 µs: far more than the vector itself. Veer Game Engine makes one each time game code reads an entity's place, so a game moving 1,000 units read that much faster. The messages for a value that isn't an ordinary number are word for word as before (`tests/host_helpers.rs`).

## 0.25.1: hosts can destroy a module

Decision 181 (2026-12-09, a fix for hosts only, as the project lead allows). Nothing in the language changes.

- **For hosts (Luau):** `V.destroy(module)` is now a promised helper (docs/host-api.md, "Stable Luau helpers"): it destroys a module as Veer's own `destroy` does, events first, then `exit`, its timers stopped, out of every array, its parts with it. Veer Game Engine uses it to take away the modules on an entity game code removes. `tests/host_helpers.rs` pins it.

## 0.25.0: libraries, modules that take a type, and number patterns in text

Decisions 178 to 180 (the project lead, 2026-12-09); Claude's choices while building are in OPEN.md, "Made in 0.25". This adds to the language; nothing written for 0.24 changes.

- **Libraries (decision 178):** a game keeps libraries in a `libraries` folder next to its `main.vr`, each a folder with its own `main.vr` that exports what it shares, and uses one by its name: `import Button, Window from "veer-kit";`, `import all from "veer-kit";`. A library's own files name each other from its folder, and a library uses another from the game's `libraries/` folder. A library's `strict;` has no effect (a hint says so). Mistakes with the fix: a library that isn't there ("`veer-kit` isn't in this project's `libraries/` folder, … copy the library's folder to `libraries/veer-kit/`"), a library folder without `main.vr`, a name the library doesn't share (listing what it shares), a file and a library of the same name, a library's file named by its path, and a library named like the host's own library. A library's file opened on its own (an editor's `veer check`) is checked as part of the game around it. RULEBOOK.md, section 17.
- **Modules that take a type (decision 179):** `module Pool(T) { has { Array(T) free: []; } method add(T thing) { … } method T take() { … } }`, used as `Pool(Bullet) bullets: new Pool;`, the type given on the variable only. More than one type (`module Pair(K, V)`), limits (`module Deck(T like Card)`, `module Targets(T can Hittable)`), `Array(Pool(Bullet))`, method values, `module BulletPool like Pool(Bullet)` and `module Stack(T) like Pool(T)`. `new Pool` takes its type from where it goes (a variable, field, method's value, return or array). Shown as `Pool(int) { free: [4] }`. Mistakes with the fix for the module used without its type, the wrong number of types, a limit not kept, `new Pool` where nothing says which, a `T` without a limit used as a module, and more. RULEBOOK.md, section 13, "Modules that take a type".
- **Number patterns in text (decision 180):** `"{gold:000}"` → `007`, `"{price:0.00}"` → `3.50`, `"{hp:3}"` → `  7`, `"{x:000.0}"`, `"{d:+0}"` → `+3`; the sign first (`-007`). A pattern on something that isn't a number is a mistake before running (or a problem while running, for a value from a plain `Array`); a bad pattern lists the forms. A one-line check in braces keeps its `:`s. RULEBOOK.md, section 9.
- **Fixed on the way:** names in a module's `init` weren't given their inside names when two files used the same name for different things; they are now.
- **`veer info`:** variables typed `Pool(Bullet)`, a module that takes types listed once with its members typed `T`, and library files like any other.
- **For hosts (Rust):** `veer::project::Files` has a new method, `is_folder(name)`, with a default (no folders), so a host's own `Files` keeps building; give it an answer to let games use libraries. The game's `libraries/` folder is found the same way in a host. A module filled in from one that takes types is a module like any other, named `Pool(Bullet)`, for `Fields`, `attach` and saves. docs/host-api.md, "Libraries".
- **Tests:** `tests/run/number_patterns`, `stops_pattern_on_text`, `typed_modules`; `tests/mistakes/number_patterns`, `typed_modules`; `tests/projects/libraries` (a game with two libraries, one using the other, a library's own folder of files, and the game's own file beside them) and `library_mistakes`; and more in the fuzz, CLI, info and host tests.

## 0.24.0: `Kind` is renamed `Blueprint`

Decision 177 (the project lead, 2026-12-09); Claude's choices while building are in OPEN.md, "Made in 0.24". This changes the language: code using `Kind` needs the new word.

- **`Blueprint` is the new word for a module's name as a value** (decisions 162 and 175): `Blueprint`, `Blueprint(Card)`, `method K get(Blueprint K)`, `Array(Blueprint(Card)) pool: [Skeleton, LichKing];`, `Blueprint(Card) b: LichKing; Card c: new b;`. Nothing else about how it works changes. RULEBOOK.md, section 13, "Blueprints".
- **`Kind` is an ordinary name again,** as it was before 0.20: a state, module, data block or variable can be called `Kind` (`state Kind = [Fire, Ice];`, `Kind k: Kind.Fire;`).
- **The old word gets a plain mistake with the fix:** `Kind(Card)` used as a type, or a plain `Kind` when the program has nothing called `Kind`: "`Kind` is now written `Blueprint` (Veer 0.24): `Blueprint(Card) b: …;`." In a method's head, `Kind K` says it once and the `K` it makes still works, so nothing else is reported.
- **Every message, the runtime's too, says "blueprint"** where it said "kind": "`new` makes a module from a template's name or from a blueprint, …", "… not a blueprint, so no module can be made from it. Keep blueprints in an `Array(Blueprint(…))` …".
- **`veer info`:** types read `Blueprint` and `Blueprint(Component)`, and the list of kept words has `Blueprint` and no longer `Kind`. JSON keys named `kind` (what a definition is: `variable`, `field`, …) are unrelated and unchanged.
- **For hosts (Rust):** `Value::Kind` is renamed **`Value::Blueprint`**. Rust can't keep the old name of an enum's variant working beside the new one, so this one has to change in a host's code (see below). The stable Luau helpers keep their names: `V.like`, `V.list`, `V.attach` and `V.attach_with` never had "kind" in them. A host's library writes `method K get(Blueprint(Component) K)`.
- **Also fixed in the rulebook:** "A kind isn't saved" contradicted decision 172; it now says a blueprint is saved by its module's name, but isn't kept in a data block.
- **Tests:** every test using kinds now uses `Blueprint` and is renamed (`tests/run/blueprints`, `blueprints_new`, `tests/mistakes/blueprint_mistakes`, `blueprints_new_mistakes`, `tests/info/blueprints`, `tests/format/blueprints_new`); new `tests/mistakes/blueprint_old_word_mistakes` (every old form: a field, a variable, a plain `Kind`, an array, a loop, `Kind K` and `Kind(Card) K` in method heads) and `tests/run/kind_is_a_name` and `kind_module_name` (`Kind` as a state, a variable and a module, beside a blueprint); in `tests/fuzz.rs`, the old and new forms among the random pieces.

### Changing your code

| Was (0.20 to 0.23) | Now (0.24) |
| --- | --- |
| `Kind` | `Blueprint` |
| `Kind(Card) k: LichKing;` | `Blueprint(Card) k: LichKing;` |
| `Array(Kind(Card)) pool: [Skeleton, LichKing];` | `Array(Blueprint(Card)) pool: [Skeleton, LichKing];` |
| `method K get(Kind(Component) K)` | `method K get(Blueprint(Component) K)` |
| `method bool has(Kind K)` | `method bool has(Blueprint K)` |
| (Rust host) `Value::Kind("Health".into())` | `Value::Blueprint("Health".into())` |
| (Rust host) `Value::Kind(name) => …` in a `match` | `Value::Blueprint(name) => …` |

- Replacing the whole word `Kind` with `Blueprint` in `.vr` files is all it takes, unless the program uses `Kind` as a name of its own (which it couldn't before 0.24). `veer check` points at every place still written the old way.
- Saves are unchanged: a saved blueprint is still its module's name.

## 0.23.0: `new` from a kept kind, and short re-given fields

Decisions 175 and 176 (the project lead, 2026-12-08); Claude's choices while building are in OPEN.md, "Made in 0.23". This changes the language.

- **`new` from a kept kind (decision 175):** `Card c: new pool[Random.int(0, pool.count() - 1)];` makes a card from a kind picked from an `Array(Kind(Card))`, and `Kind(Card) k: LichKing; Card c: new k;` from one kept in a variable. It's made as `new LichKing` would make it (starting values, `init`, `enter`), and its type is the broad one, `Card`; ask what it really is with `is c like LichKing? then { … }`. A kind given back by a call goes in brackets: `new (kinds.first())`. Fields in braces (`new k { health: 3 }`) are the broad type's. A plain `Kind` gives a value checked when it's put in a typed place; a `Kind(Playable)` (an ability) gives a `Playable`. Inside a method taking `Kind(Component) K`, `new K` now works and gives exactly a `K`. RULEBOOK.md, section 13, "Kinds".
- **Short re-given fields (decision 176):** in a module built on another, `has { cost: 7; attack: 5; }` gives fields it already has new starting values without repeating their types. Each keeps its type, `private` and `lock` from the module it's written in, and its hints for a Properties panel unless it writes its own. RULEBOOK.md, section 13, "Building on another module: like".
- **Mistakes with the fix:** `new` given an array of kinds (`new kinds` or `new kinds.first()`: "name the item, `new kinds[0]`, or put a call that gives one in brackets"), something that isn't a kind, a call without brackets (`new pick()`), braces after a plain `Kind` or a kind of an ability; a short field the module built on doesn't have (with the nearest name: "Did you mean `cost`? To add a new field, give its type: `int cots: 7;`"), a short field in a module not built on another, and a short field's starting value outside the range it keeps.
- **`veer info`:** a short field's name is a use of the field's definition, so renaming works across; the module's member for it carries its own `start`, `startIn` and hints (docs/editor-json.md). Fields given in braces with a kind point at the broad module's fields.
- **`veer format`** puts a space between `new` and `(`: `new (pool.first())`. Short fields are laid out as typed ones are.
- **Fixed:** giving a field of a `K` value a new value (`made.attack +: 2;` in a method taking `Kind K`) crashed the translator, and `veer info` didn't point a `K` value's fields at their definitions.
- **For hosts:** nothing changes; a module with short fields, or one making modules from kinds, is put on a thing as any other.
- **Tests:** `tests/run/kinds_new` (a random deck from `Array(Kind(Card))` with `Random.seed`, `is c like LichKing?`, braces, a plain `Kind`, `Kind(Playable)`, `new K` in a method) and `tests/run/like_short_fields` (short fields along a three-module chain, with hints, private and locked fields, beside a typed one); `tests/mistakes/kinds_new_mistakes` and `short_field_mistakes`; `tests/info/regiven`; `tests/format/kinds_new`; in `tests/host_attach.rs`, both put on a host's thing; in `tests/fuzz.rs`, random chains with short fields made from random kinds against a model, and new pieces in the random programs; and unit tests for finding the nearest name.

### Changing your code

- Nothing written for 0.22 changes meaning. `new K` inside a method taking `Kind K` was a mistake and now works. The message for `new` with nothing usable after it now also shows how to make one from a kind.

## 0.22.1: events sent just before `destroy` are heard

A bug fix, found on 2026-12-08 while writing Ledger's guide, and fixed at the project lead's request. No rule changes, except that the rulebook's own `self` example now works as written. Claude's choices are in OPEN.md, "Made in 0.22.1".

- **The bug:** `send Died(self); destroy self;` (the rulebook's own example in section 13) sent an event that was heard only after the goblin was gone, so it was never heard at all (its links went with it), and a game-wide event carrying it gave the listener `nothing`, often much later than it should have.
- **Now:** when a module is destroyed, the events still waiting that it sent, or that carry it, are heard first, in the order sent, while it's still whole: a listener `method onDied(Goblin who)` gets the goblin and can read `who.hp`. With `destroy self;`, every event its own code sent is heard then, in the order sent, as that code ends there. The same goes for `send Killed(goblin); destroy goblin;` from another module's code, where they're heard at the `destroy` line. Then its `exit` runs (what it sends is heard too), then it goes, for everyone: a listener that kept it in an array or a field finds it gone afterwards.
- **Also fixed:** after `destroy self;`, events its code sent that don't involve it (`send Score(10);`) were heard only when some outer code next finished, sometimes a frame later; they're now heard as that code ends, as section 14 says.
- **For hosts:** nothing changes in the host API; an event a host sends with `Hosted::send` or `V.send_from` from inside running code follows the same rule.
- **Tests:** `tests/run/destroy_after_send` (the rulebook's example with a listener reading `who.hp` and keeping it, several events then `destroy self;` in order, `destroy other` after `send`, `exit` after the events and its own event heard), `tests/run/destroy_after_send_listeners` (an `async` listener seeing it go after a `wait`, a listener destroying it again, one module destroyed by a listener while another's events are heard), `tests/projects/strict_destroy_after_send` (the same under `strict;`, with a problem in a listener stopping the program); `tests/run/destroy_self.out` now shows the mourning right when the goblin dies; in `tests/fuzz.rs`, random goblins sending events and destroyed by their own code or another's, against a model. Every run program also runs under the debugger and reloading, unchanged.

### Changing your code

- Nothing to change. A listener of an event sent just before `destroy` now runs (earlier than before), and gets the module rather than `nothing`.

## 0.22.0: saving modules, modules as keys, and `check` on values

Decisions 172, 173 and 174, decided by the project lead (2026-12-08); Claude's choices while building are in OPEN.md, "Made in 0.22". This changes the language.

- **Saving a module (decision 172):** `Save.write("hero", hero);` keeps its fields (private and locked ones too, not static ones), its parts inside it, and its state's option. `Hero h: Save.read("hero");` makes a new Hero with the saved values, **without running `init` or `enter`**: it's in its saved option as if it had been there all along. A field holding another module comes back as `nothing`, an array of modules empty, and `veer check` gives a hint at the `Save.write` line naming each one. A single module is put back in place: `Save.read("game", Game);` (this works for any module already made). Reading a save of another module as a Hero is a problem while running. Kinds can now be saved too, by their module's name. RULEBOOK.md, section 15.
- **Modules as keys (decision 173):** `loot[goblin]: 3;`, `[goblin: 3]`, `loot.get(goblin, 0)`, `loot.has(key: goblin)`, and a `key` can hold a module. When a module is destroyed, its item leaves every array keyed by it. A loop names the key `key k`, or the module's type when every key is one: `loop (Goblin g, int n in loot)`. An array with a module as a key can't be saved. RULEBOOK.md, section 10.
- **`check` on a value and with questions (decision 174):** `check lives { when 0 => gameOver(); when 1, 2 => warn(); when 3..9 => { … } or => { } }` goes by a whole number, text or `true`/`false`, each `when` naming values written out or ranges; `check { when hp <= 0 => …; or => …; }` asks questions, the first yes winning. `or => …` is required in both. Either gives a value where a value goes: `Mood m: check { when hp <= 0 => Mood.Dead; or => Mood.Calm; };`. A state's `check` can use `=>` too: `when Calm => print("calm");`. RULEBOOK.md, section 7.
- **Mistakes with the fix** for each: a `check` with no `or`, values answered twice, a worked-out value in a `when`, a question that isn't a yes or no, answers of different types, a `check` with nothing after it and no questions, an `or` in a state's `check`, saving an array with a module as a key, reading a save into a single module's type, and `Save.read(name, …)` given something that isn't a module.
- **`veer format`** puts each `when`, and a `check`'s `or =>`, on a line of its own; `} or {` after a question stays together.
- **For hosts:** a module's save in Veer holds the same fields as `Fields::snapshot` (docs/host-api.md). The generated Luau now passes a part's field to `V.part`, and `V.made` takes a second value for a module made quietly; neither is one of the stable helpers.
- **Tests:** `tests/run/save_modules`, `module_keys`, `check_values` and `stops_save_modules`; `tests/mistakes/check_value_mistakes`, `check_value_parse` and `save_module_mistakes`; `tests/format/checks`; in `tests/cli.rs`, the hint naming fields not saved, and a module read from a save made before it gained and lost a field; in `tests/fuzz.rs`, random value checks against a model, random module keys added, removed and destroyed against a model, random modules saved and read back, and the new pieces in the random programs.

### Changing your code

- Nothing written for 0.21 changes meaning. Messages that listed what a key can be now include modules, and a `check` on a state with an `or` now says a state's `check` has no `or`.

## 0.21.1: `veer format` opens every block

The project lead's wish (2026-12-06). The language is as in 0.21: only how `veer format` lays code out has changed. Claude's choices are in OPEN.md, "Made in 0.21.1".

- **Every block with something inside opens onto lines of its own:** the `{` ends its line, the insides go on the lines below, one statement to a line, 4 spaces in, and the `}` goes on a line of its own below them. Before, a short block written on one line stayed on one line; now `is x? then { a(); }` becomes
  ```
  is x? then {
      a();
  }
  ```
  This goes for every kind of block: methods, questions (`} or {` and `} error (…) {` stay together on the `}` line), loops, `check`/`when`, modules, `has`, a data block's shape (`data Move { float speed; string clip; }`), `attach` (each option's values still one to a line, lined up), a block made on the spot (`fs.add(() {`, then `print(i);`, then `});`) and a timer (`Timer t: every 0.5 {`, …, `};`).
- **Always a space before `{`,** and an empty block stays `{ }` on its line: `method HealthCheck() { }`, `is hp <= 0? then { }`.
- **Left as they were:** a data block's values (`{ speed: 0, clip: "idle" }`, `new Dog { name: "Bo" }`), `[ … ]` lists, `=>` (`xs.find(int v => v > 1)`) and the one-line check (`mood is? Calm: "x" | Busy: "y"`), which aren't blocks of code.
- **Every safety rule stays:** only spaces and line breaks change, the result is read again and must have exactly the same tokens, and a file with mistakes is left as it is.
- **Tests:** `tests/format/braces` (every kind of block, empty blocks, data values, a comment after a block), the other `tests/format/` files laid out again, and unit tests in `src/format.rs`. The test that runs every program in `tests/run/` before and after laying it out now traces a problem's line number back to the line it was written on, since one line can now become several.

### Changing your code

- Nothing to change, but **`veer format --check` will report most existing files once,** since almost every program has a short block on one line somewhere. Run `veer format` over them once (or let your editor format on save) and they're back to standard.

## 0.21.0: `self`, a module naming itself

Decision 171, decided by the project lead (2026-12-08); Claude's choices while building are in OPEN.md, "Made in 0.21". This changes the language.

- **`self` is the module whose code is running.** Inside a module's own code (its methods, `init`, `update`, `enter`, `exit`, its fields' starting values and links, and the blocks made on the spot and timers written there, which keep it), it works anywhere a module value does: `World.foes.add(self);`, `send Died(self);`, `other == self`, `World.leader: self;`, `link self.Hurt: groan;`, `Hittable h: self;`, `is self like Wizard? then { self.cast(); }`. Its type is the module it's written in; while running, it's the module it really is (a Wizard running a Hero's method). In a single module it's the module itself. RULEBOOK.md, section 13, "self: the module itself".
- **`self.hp` is the field `hp`,** read and set, private ones included. **A method's value may now share a field's name** (`method setHp(int hp) { self.hp: hp; }`), hiding the field inside that method, where `self.hp` reaches it; so may a block made on the spot's. A variable made inside a method still can't.
- **`destroy self;`** removes the module, as `destroy` does, and quietly ends the rest of its own code running: the method it's in and the module's own methods that called it, out to the code that called into the module, which carries on (its `update`, `enter`, `exit`, timers and linked methods stop whole). A line after it in the same block gets a hint before running: "This line never runs: `destroy self;` above it (line 30) ends this code. Move it above `destroy self;`, or take it out." A `try` doesn't catch it. Inside an `exit` run because the module is already being destroyed, nothing happens a second time.
- **Mistakes, each with the fix:** `self` in a static method ("`spawnWave` is static: it belongs to Goblin, not to one goblin, so it has no `self`. Give it a Goblin to work on: `static method spawnWave(Goblin goblin)`, then use `goblin`.") or a static field's starting value; `self` outside a module's own code; a static field or method through `self` (`self.count`, which is `Goblin.count`, or `count` alone); `self: …;`; `send self.Died();` (write `send Died();`); and `self` as a name.
- **`this` points to `self`:** "Veer writes `this` as `self`: inside a module's own code, `self` is the module whose code is running, as in `self.hp -: 1;` or `World.foes.add(self);`. …" The old message saying Veer has no `self` is gone. `me` stays an ordinary name.
- **Tools:** `veer info` lists the field or method after `self.` as a use (so renaming `hp` renames `self.hp`), never `self` itself, and `"self"` is among `words.kept`; a link written `link self.Hurt: …` is `"from": "self"`. `veer format` lays it out as any value. The debugger's `this` scope, which holds the same module's fields, keeps its name.
- **For hosts:** in a module the host puts on one of its things, `self` is that Veer module and `entity` the host's thing; a host's stand-ins are never `self`. Nothing changes in the host API. A program that writes `destroy self;` has each of its modules' methods wrapped once more as it runs (`V.guard_own`, or `V.own` with `strict;`), the runtime's own names.
- **Tests:** `tests/run/`: `self_values` (lists, events, links, `==`, a field set from a value of its name, like-children, single modules, abilities, `is self like`, blocks and timers keeping it), `destroy_self` (mid-method, from an own method called by another, in a loop inside a `try`, in a method giving a value, in `init`, in a timer, in `exit` both ways), `destroy_self_blocks` (a block made on the spot called from the top of the file and from another module's `update`); `tests/projects/strict_destroy_self` (the same under `strict;`); `tests/mistakes/self_mistakes` word for word; `tests/info/self` (`self.hp` renamed with the field, a value of the same name kept apart); `tests/host.rs`: `self` in a module the host puts on its thing, beside `entity`; `tests/cli.rs`: the hint after `destroy self;`; `tests/fuzz.rs`: `self` in random places, right or wrong, never crashes. `names_from_other_languages` now uses `me` where it used `self` as a name.

### Changing your code

- **`self` is now one of Veer's words,** so it can no longer be a name. A variable, field, method or value called `self` gets the mistake "`self` is one of Veer's own words, so it can't be used as a name. Give it another name, like `mySelf`." Rename it (to `me`, say, which stays a name).
- Before 0.21, writing `self` gave a message saying Veer has no `self`; such code can now use it as above.

## 0.20.7: Three message fixes, and two to-dos

Found in a health check (2026-12-08); the project lead asked for them. The language is as in 0.20: only what mistakes say has changed.

- **`?` after a type is a plain mistake.** Veer has no `?` after a type yet (OPEN.md, "Set aside"), but `module Node { has { Node? next; } }` said "A name is missing after `Node`". Now, anywhere a type is written, it says: "Veer has no `?` after a type yet: every value can already be `nothing`. Write `Node next: nothing;`." The fix fits the place: a field or variable (`int count: 3;`, keeping `lock`), a data block's value (`int x;`), a method's value or an event's (`int n`), what a method gives back (`method Node after( … ) { … }`), an array's or grid's items (`Array(Node)`), a method kept as a value, a `Kind(…)`, a loop's variable and `error (…)`.
- **Asking what a module really is, only when it helps.** For `Hittable h: e; h.roar();`, where `roar` isn't in `ability Hittable`, the mistake suggested `is h like Enemy? then { h.roar( … ); }`, even when `roar` is private to `Enemy`, so that fix was itself a mistake. Now: "`roar` is private to Enemy, so it can't be used from here, even after asking what `h` is. Add a method to Enemy that does what you need." A static one says to use it with the module's name (`Enemy.make( … );`), one no module that can do the ability has says to add it to the ability and each such module, and the module suggested is one that really has it, its call written with `()` when it needs no values. Changing a module's state from outside no longer suggests calling a private or static method of it that does that.
- **No made-up names for modules.** `single module G { }` then `G g: new G;` suggested `G.start();`, and `G` has no `start`. Now the example is one of the module's own methods or fields the code there may use (never a private one), or with none: "`G` is a single module: there's only one, used by its name, as `G` itself." Also: `Game: 3;` names one of `Game`'s real fields (`Game.score: …;`; for a template, a static field, or making one first: `Dog dog: new Dog;`, then `dog.hp: …;`); `object Game` says to use it "as `Game` itself"; and `send door.Opened();` no longer names a made-up `door.open()`.
- **OPEN.md's to-do list** has two new items from the health check, not designed yet: saving modules from Veer code, and modules as array keys.
- **Tests:** `tests/mistakes/`: `type_question_mistakes`, `private_through_ability_mistakes`, `single_example_mistakes`, `module_set_mistakes`, `private_state_changer_mistakes` and `send_from_outside_mistakes`, word for word; `tests/fuzz.rs`: a type with `?` after it, in every place a type is written and followed by anything, never crashes.

## 0.20.6: A game file named like the host's library

Decision 170, decided by Claude at the project lead's request (2026-12-05; OPEN.md, "Made in 0.20.6"). The language is as in 0.20.

- **A program's own file with the host's library's name is a plain mistake,** said before anything else and on its own: "`game.vr` has the same name as the library it's run with, `game`, so `import … from "game"` couldn't tell them apart. Rename the file, like `main.vr`." Before, Veer took the game's own file for the library: the library's real modules were never read, so 0.20.4's start check refused every module the host gave ("`V.hosted` gives `Camera`, and the program has no module called that"), and before 0.20.4 the library's fields went unread without a word. Translating and checking for an editor (`veer info` with a host) both say it; the library is never taken from the program's own file.
- **Tests:** `tests/host_stand_ins.rs`: a hosted game named `game.vr` gets the mistake alone, with and without the host's fields and when it imports from `"game"`, and in `gather_hosted`; the same game named `main.vr` has the library read as the library.

## 0.20.5: The host's start check, for games that import nothing from its library

A fix to 0.20.4, decided by Claude as 0.20.4's choices were (OPEN.md, "Made in 0.20.5"). The language is as in 0.20.

- **A game that imports nothing from the host's library starts again.** 0.20.4 checked `V.hosted` against the modules the program had loaded, and a host's library is only loaded when a file imports from it (or the host gives modules fields of their own), so a game with no `import … from "game"` was refused at `start()`: "`V.hosted` gives `Camera`, and the program has no module called that." Now `V.hosted` is checked against the host's library itself: a module the library has but the program didn't load is passed over quietly, since nothing can call it; a module the library doesn't have is still a plain problem. Every other check is as it was.
- **For hosts:** `Translated` has a new field, `host_modules`, the modules of the host's library by name, filled in by `translate_hosted` and the rest; a host building a `Translated` by hand adds `host_modules: None`.
- **Tests:** `tests/host_stand_ins.rs`: a hosted game that imports nothing from the library starts (and a misspelt module is still refused), and one importing only some of it starts, with what it loaded checked as before.

## 0.20.4: Host tools for stand-ins' fields, options and links

Decision 169: two leftovers where Veer Game Engine still leaned on Veer's insides, and what its Links tab (its step 39) needs; the project lead asked for them and had Claude make every choice (2026-12-04). The language is as in 0.20. The choices are in OPEN.md, "Made in 0.20.4".

- **Reading an option a host's call is given: `V.option_path(value)`** gives its path as written (`"Awake.Wary"`) and **`V.option_state(value)`** its state's name (`"Mood"`). Given anything that isn't an option, each stops plainly, saying what it takes, with an example. A host no longer reads `value.path`.
- **Fields on a host's stand-in: `fields` beside the methods in `V.hosted`,** each `{ get = function(self) … end, set = function(self, value) … end }`, and **`V.stand_in(module, is_gone)`**, which makes a stand-in for one of the host's things as a module of its library. Game code reads and sets its fields as any other (`entity.layers`, `entity.clip: Clip.Run;`, `+:`), and its methods are the host's. A field with only `get` is one the library writes `lock`, and setting it is a mistake before running: "`entity.isOnGround` can only be read: the host keeps it, so game code reads it but never sets it. …" (changing a part of one and tweening one too). A stand-in the host says is gone counts as `nothing`; a stand-in is its module's kind everywhere, and can be what an event carries. The runtime's `v_` keys stay private.
- **`V.hosted` is checked against the library as the program starts:** a module the program doesn't have, a method or field the library's module doesn't have (with those it has), one it has that isn't given, a `set` for a `lock` field, only a `get` for one that isn't, and anything given that isn't a function, each a plain problem naming it; the program doesn't start. On a reload it's checked again.
- **Every link a program writes, in `veer info`:** `Info::links` (`"links"` in the JSON, after `"uses"`) lists each `link` and `unlink` with its event, where the event is from (the module's own host field such as `entity`, one of its fields, a part, `self`, game-wide, a variable, a single module or another value), the sender's type, the method and the receiver's type, the module it's written in, and its file, line and column. A link the checker can't place says `"unknown"`, never a guess. `"format"` stays 1.
- **Making a link from the host: `Hosted::link(sender, event, receiver, method) -> Result<LinkId, Stop>`,** the same as `link` written in the receiver's code, and **`Hosted::unlink(id) -> bool`**. Everything is checked first, refusing plainly with the fix: an event the sender doesn't have (listing those it has), a method the receiver doesn't have (listing its methods), and a method that doesn't take exactly what the event carries ("`Door.open` takes nothing, but `Entered` carries an `Entity`: write `method open(Entity who)`."). Through a reload, a host's link is kept while its event and method still fit; otherwise it's cut, and the report's new `links` says which and why, in the same words. When either end is destroyed, the link goes, as written links do. There's no Luau form.
- **For hosts:** `Report` has a new field, `links`; a host building one by hand adds `links: Vec::new()`. A host whose `V.hosted` leaves out one of a module's methods, or gives one the library doesn't have, now gets a problem at `start()` naming it, where before the library's stand-in ran or the extra was ignored. Each module's Luau now carries its methods for hosts (`M.__methods`).
- **Tests:** `tests/host_stand_ins.rs`: stand-ins' fields read, set and changed by game code, their methods, options read by path and state, a stand-in gone and one carried by an event, read-only fields as mistakes before running, and every refusal and start problem word for word; `tests/host_links.rs`: links from the host heard and cut, every refusal, links going with either end, and kept or cut through a reload; `tests/info.rs`: links in a hosted program and in `info/links.vr`, and links the checker can't place.

## 0.20.3: Host tools for events, modules, arrays and problems

Decision 168: Veer Game Engine's events (its step 37) still reached into Veer's runtime for five things, each kept in one helper on its side; the project lead asked for them as documented, stable host tools (2026-12-04). The language is as in 0.20. Choices made while building are in OPEN.md, "Made in 0.20.3".

- **Sending a thing's event from the host: `Hosted::send(thing, event, values)` from Rust, `V.send_from(thing, event, …)` from Luau.** The thing sends its own event, as if its code had: between frames it's heard at once, as an event sent at the top of a file is; from inside running code (a host's call made from `update`), as that code ends, as Veer's own `send` is. The thing is one of the program's modules, or the host's own stand-in for one of its library's (named by its metatable's `__shown`). The event and every value are checked first, against what the event is written to carry, and nothing is sent when anything's wrong: an event it doesn't have, with the ones it has; too many or too few values, with the event as written; a value of the wrong type, in `Fields::set`'s words. To know them, each module now carries its own events for hosts (`M.__events`), as it carries its fields.
- **A module of the host's library made with values: `V.attach_with(module, fields, values)`,** `V.attach` with starting values for its own fields as Veer's values, each checked as `V.field_set` checks it, every one before anything is made. In place of `V.new`.
- **Going through an array: `V.each(array)`,** the runtime's own, now promised, giving each key and item; given anything but an array, it says so plainly.
- **Stopping with a plain message: `V.stop(message)`,** the runtime's own, now promised: it stops the code that called the host, shown like Veer's own problems, with the caller's file and line. Given anything but text, it says so.
- **`V.modules` stays the translator's own,** not promised: a host finds a module by its name, or checks one with `V.like`.
- **Tests:** `tests/host_tools.rs`: an event sent from Rust and from Luau heard at once between frames, and as `update` ends from inside it; a program's own module sending its events, and those of the module it's built on; every refusal word for word, with nothing heard; a module made with values and an array gone through by a host's call; `V.attach_with`, `V.each` and `V.stop` refusing plainly; and `V.stop` naming the caller's file and line.

## 0.20.2: Host tools, a follow-up

Decision 167: Veer Game Engine runs on `veer::host::Hosted`, and its health review found it leaning on Veer's insides; the project lead asked for three tools in their place (2026-12-04). The language is as in 0.20. Choices made while building are in OPEN.md, "Made in 0.20.2".

- **Starting values from Rust: `Hosted::attach_with(module, fields, values)`** puts a module on one of the host's things, as `attach` does, with starting values for its own fields as `veer::host::Value`s: `&[("hp", Value::Int(4)), ("target", Value::Module(crate_))]`. They're given before its `init` runs, as the host's `fields` are, and each is checked exactly as `Fields::set` checks it, in the same words. Every value is checked before anything is made, so a field it doesn't have, a value of the wrong type, a static field, a part or a field given twice is a plain `Stop::Problem` naming the field, and no module is made. Every kind of `Value` that `Fields::set` takes works: numbers, text, vectors, rotations, colours, options by `Option { state, option }`, data blocks, arrays, grids, kinds, modules by reference and `Nothing`.
- **Stable Luau helpers for a host's own Luau,** so its versions of its library's methods can give Veer's values back without reaching into Veer's insides: `V.vector2(x, y)`, `V.vector3(x, y, z)`, `V.rotation(x, y, z)` (degrees), `V.colour(r, g, b, a)`, `V.web_colour("#87ceeb")` and `V.option("Mood", "Awake.Wary")`, with `V.attach`, `V.like` and `V.list` as before. docs/host-api.md, "Stable Luau helpers", lists them, and **promises that what's documented there keeps working between versions, or this changelog says what changed;** a test pins each one's behaviour. Each given something wrong says so plainly, with an example. The runtime's short names (`V.v2`, `V.v3`, `V.rot`, `V.states`) still work, but aren't promised.
- **`veer info` for a program run inside a host: `veer::info::gather_hosted(…, &host)`** (and `info_hosted` for the JSON) takes the host's `Host`, as `translate_hosted` does. A module using the host's fields (`entity.position`) has no false mistakes, and the host's library, its modules, methods and fields, is in the info with every use pointing at it. The `veer` command has no way in for this: the engine calls the library.
- **Tests:** `tests/host_attach.rs` gives every kind of value before `init` runs, checks every refusal word for word against `Fields::set`'s and that nothing was made, and a module given is the very one; `tests/host_helpers.rs` pins every stable helper (what it makes, read in Veer and in Luau, and every refusal); `tests/info.rs` checks a hosted program's info (`tests/info/hosted/`), with no mistakes, against its JSON.

## 0.20.1: mlua 0.12, for hosts

Decision 166: the project lead asked for Veer to move to mlua 0.12 (2026-12-04), so Veer Game Engine, which uses mlua 0.12, can use `veer::host::Hosted`. The language is as in 0.20. Choices made while building are in OPEN.md, "Made in 0.20.1".

- **For hosts: your mlua must come from Veer.** Veer now runs on mlua 0.12.3 (Luau 0.748), and gives it as **`veer::mlua`**. Write `veer::mlua::Lua`, `use veer::mlua::{Function, Lua, Table};`, and take `mlua` out of your Cargo.toml: one program can hold only one copy of Luau, so a `mlua` of your own, of any version, can't be built in beside Veer's ([docs/host-api.md](docs/host-api.md)). Put `LUAU_CXXFLAGS = "-DNDEBUG"` under `[env]` in your own `.cargo/config.toml` too, or Luau runs with its self-checks on, about 1.4 to 1.5 times as slow.
- **What mlua 0.12 changes for a host's own Rust:** `mlua::String` is now `mlua::LuaString`; the compiler's options are `mlua::chunk::Compiler` and a thread's status `mlua::thread::ThreadStatus` (only the most used names are at the top now); a number with a point handed to a Rust whole number (`u32`, `usize`, `i64`) is now refused, where mlua 0.10 cut it to a whole number. mlua's own changelog has the rest.
- **The debugger shows every variable,** as before: the newer Luau leaves out a variable that never changes from its first value when it optimises, so a debugger's run is no longer optimised.
- **Speed:** measured with release builds, each program run 21 times in turn with 0.20.0 and 0.20.1: a loop of 3 million steps took 493 ms (0.20.0: 490), 2,000 modules updated for 1,875 frames 2,520 ms (2,618), and an array of 400,000 items 249 ms (251). Counting the instructions (with valgrind), the newer Luau does 3 to 7% more of them (the loop 6.8%, the array 3.1%, 3 seconds of the modules 3.0%), which the clock doesn't show. A debugger's run takes 4 to 8% longer than with 0.20.0, as it's no longer optimised.
- **Tests:** every test, with the host tests now using `veer::mlua` as a host should. A debugger test caught the newer Luau hiding a variable that never changes, which is now fixed.

## 0.20.0: Kinds, field hints, keys that must be there, and freed words

The project lead's decisions 162 to 165 (2026-12-03), before Veer Game Engine plugs Veer in for real. Choices made while building are in OPEN.md, "Made in 0.20".

- **`Kind`: a module's name as a value** (decision 162). A method's head can take a `Kind K` (any module) or a `Kind(Component) K` (modules that can the ability `Component`, or are, or are built on, the module `Component`), and `K` is then a type in the rest of the head and inside the method: `method K get(Kind(Component) K)`, `method bool has(Kind(Component) K)`, `method Array(K) all(Kind(Component) K)`. Called with a module's name written as it is, the call gives exactly that module, known before running: `Health h: other.get(Health);`. Kinds can be kept (`Kind(Component) k: Health;`, `Array(Kind(Component))`), compared with `==` and printed (`Health`); a call given a kept kind gives the broad type (`Component`). What such a method gives back may be `nothing`. Inside, `is part like K? then { return part; }` is how a value becomes a `K`; `is part like k?` works with any kind kept in a variable.
- **Mistakes for kinds, each with the fix:** "`e.get` takes the name of a module, written as it is, with no quotes: `e.get(Health)`. `\"Health\"` is text."; "`Rock` can't `Component`, so `e.get` can't take it: it takes modules that can `Component`. Give `Rock` the ability: `module Rock can Component { … }`."; an ability or a single module as a kind; `Kind(…)` naming something that isn't a module or ability, or a single module; a plain `Kind` where a `Kind(Component)` goes; a value returned as a `K` without asking first ("Ask first: `is c like K? then { … }`, and use it inside."); `K` written outside its method ("`K` stands for a module only in the method whose head takes `Kind K` (line 17) …"); `new K`; a kind in a data block or a save.
- **Field hints for a Properties panel** (decision 163): `float speed: 5 (0..10, "How fast it walks");` gives a range and a tip, either alone or both, and `group "Movement";` in `has` puts the fields after it under a heading. Veer checks them before running and never clamps a value. Mistakes, each with the fix: a range on something that isn't a number, a range the wrong way round ("Write `0..3`."), a point in a whole number's range, a start outside the range ("Start it inside the range, or widen the range: `0..12`."), a tip with values in it, `group` outside `has`, an empty group and a group with no fields after it; a hint on a private field says a Properties panel won't show it.
- **`veer info`** gives each field's `"range"`, `"tip"` and `"group"`, beside 0.19's `"start"`, shows kinds' types (`Kind(Component)`, and `K` inside its method, each use of `K` pointing at the method's value so renaming works), and lists Veer's words under `"words"`: `"kept"` (never names) and `"inPlace"` (names outside their place), for Ledger's colours and renaming. `"format"` stays 1.
- **Hosts:** `veer::host::Field` has `hints` (`range`, `tip`, `group`), and `V.field_list` gives them in Luau; a field holding a kind is `Value::Kind("Health")`, read and written by name and checked against what it must fit; a host's own version of a library method receives a kind as the module's template, and `V.attach` takes a template as well as a name (docs/host-api.md).
- **A key that isn't there is a problem while running** (decision 164): `scores[9]` with no key 9 stops that piece of code, or the whole program under `strict;`: "`scores` has no key `9`. Use `scores.get(9)` when it might be missing, or `scores.get(9, 0)` for a fallback." A grid square outside the grid too: "`tiles` has no square at 25, 3: it's 20 wide and 10 high, counted from 0. Use `tiles.get(25, 3)` when it might be outside, or `tiles.get(25, 3, 0)` for a fallback." **`get(k)`** gives the item or `nothing`, `get(k, fallback)` the fallback, and grids have `get(x, y)` and `get(x, y, fallback)`. `prices["pear"] ?? 0` gets a hint showing `prices.get("pear", 0)`.
- **Words with a job in only one place are names everywhere else** (decision 165): `from`, `by`, `over`, `ease`, `then`, `when`, `error`, `all`, `first`, `strict` and `can`, and `group` and `has`: `int first: 1;`, `string error: "";`, `method bool has(Kind K)`. Each still does its job in its place; `await all(…)` and `await first(…)` always wait for tasks. `Kind` is a new word, kept everywhere.

**Changing your code.** Reading a key that isn't there, or a grid square outside the grid, used to give `nothing`; now it stops that piece of code. Where a key might be missing, ask with `get`:

| 0.19 | 0.20 |
| --- | --- |
| `int price: prices["pear"] ?? 0;` | `int price: prices.get("pear", 0);` |
| `is enemies[3] == nothing? then { … }` | `is enemies.get(3) == nothing? then { … }` |
| `Enemy target: enemies[i];` (might be missing) | `Enemy target: enemies.get(i);` |
| `int tile: tiles[x, y] ?? 0;` (might be outside) | `int tile: tiles.get(x, y, 0);` |

`prices["pear"]: 2;` still adds the item, and reading a key that's there, even one holding `nothing`, is as before. A module or data block called `Kind` needs another name. `all(…)` and `first(…)` written without `await` in front are now calls to a method of that name.

- **Tests:** programs for kinds (written and kept, arrays of them, `like` with a kind, a plain `Kind`, a kind that is `nothing`), field hints, freed words and missing keys (in methods, with `+:`, text and option keys, grids, and `strict;` in a project); mistakes for kinds, hints and freed words; `veer info` for kinds and hints, renaming `K` with the rest; `veer format` keeping a space before hints; the host's field API giving hints and reading, writing, refusing and restoring kinds, and a host's library methods taking kinds; random hints checked against a model in Rust, random reads of missing keys against a model, and the new words and forms added to the random pieces. Every test that read a key that isn't there now asks with `get`.

## 0.19.0: Tools for hosts

Decision 161 (2026-12-03), filled in by Claude at the project lead's request, so Veer Game Engine can plug Veer in for real. No change to the language. See [docs/host-api.md](docs/host-api.md).

- **`veer::host::Hosted` runs a program inside a host,** in the host's own Luau and on its own frame loop: `Hosted::new` loads the runtime (with reloading's and the debugger's sides when wanted), the host sets up its side, `start()` runs the top of the file, then `frame(delta)` once a frame; `status()`, `take_problems()`, `attach()` and `quit()` too. `Options` takes where printing, problems and saves go, the host's own random numbers, and the debugger's `Steer`.
- **Reloading inside a host:** `translate_hosted_for_editor` and `translate_hosted_for_debugging` take the host's `Host`; `reload()` puts new code in between two frames, when the host likes, keeping every value, and gives back the same as `reloaded` and `reloadMistakes` as Rust types (`Reload::In { report, breakpoints }`, `Reload::Mistakes { … }`).
- **Debugging from Rust:** `hosted.debugger(|d| …)` sets breakpoints, pauses, stops, goes on and steps, and reads the call stack (`pause_info`) and values (`values`, `expand`) while paused. A pause between frames is a state (`is_paused()`): the host stops calling frames and keeps drawing. A pause in the middle of running code calls the host's `Steer`, which answers how to go on. `veer run --debug` and `--reload` are now a thin layer of JSON over the same calls; their messages are unchanged.
- **Reading and writing fields by name, with Veer's types** (`hosted.fields()`): `list`, `get`, `set`, `check`, `state`, `set_state` (runs `exit` and `enter`), `load_state` (quietly, as loading a save), `statics`, `get_static`, `set_static`, and `snapshot` and `restore` for saving a module, its parts included, and loading it back. Values are `veer::host::Value`. Every write is checked first, and a value that doesn't fit changes nothing: "`hp` is an `int`, a whole number, so it can't hold 2.5, a `float`. Give it a whole number, like 3." Hosts may write private and locked fields. A host in Luau gets the same on `V`: `V.field_get`, `V.field_set`, `V.field_list`, `V.state_set`, `V.state_load`, `V.static_get`, `V.static_set`, …
- **`veer info` gives starting values:** `"start": {"kind": "float", "value": 1.5}` for a field or top-level variable whose starting value is written out plainly (numbers, text, `true`/`false`, `nothing`, vectors, rotations, colours, web codes, states' options), `null` when it's worked out. `"format"` stays 1.

## 0.18.0: Filling modules' gaps, part 2: abilities

The project lead's decision 160 (2026-12-03): "can-do" contracts, called abilities.

- **`ability Hittable { method hit(int damage); }`** lists methods' heads, each ending with `;`, with default values and `async` where wanted. No insides, fields or events: "An ability lists only methods, not fields: each module that can `Hittable` keeps its own. For a value every one of them has, list a method that gives it back: `method int health();`."
- **`module Crate can Hittable { … }`** promises Hittable's methods, after `like` when there is one: `module Goblin like Enemy can Hittable, Burnable`. Each method must be there with the same head (values, names, types, defaults, what it gives back, `async`), written in the module or got through `like`, and not private or static. Missing ones are one mistake listing each head to write: "`Crate` can `Hittable`, so it needs this method, which it doesn't have yet: `method hit(int damage)`. Add it to `module Crate`, with its insides: `method hit(int damage) { … }`." One written differently is pointed out where it's written, with the head it needs.
- **A module built with `like` on one that can Hittable can Hittable too,** and a single module can have abilities, used by its name where one is asked for (`Hittable h: Ground;`).
- **`ability Burnable can Hittable { method burn(); }`** builds on another ability: Burnable lists both methods, and a module that can Burnable can Hittable.
- **An ability is a type:** `Hittable h: crate;`, `Array(Hittable) things: [crate, goblin];`, fields, events, a method's values, `nothing`, `==`, `??`, a method kept as a value (`h.hit`), and `destroy h;`. Only the ability's methods can be used through it; anything else says to ask what it really is: "`k` is a `Hittable`, an ability, so only its methods can be used through it, and it lists `hit` and `armour`. To use `strength`, ask what it really is first: `is k like Crate? then { print(k.strength); }`, or add `strength` to `ability Hittable`."
- **`is x can Hittable? then { x.hit(1); }`** asks whether something has an ability; in the `then` block, `x` keeps its own type and can use Hittable's methods too, and fits where a Hittable is asked for. `is h like Goblin?` asks what a value kept as an ability really is.
- **Mistakes, each with the fix:** an unknown ability after `can` or in `is … can`; one named twice; a module after `can`, an ability after `like`, `is x like Hittable?` and `is x can Goblin?` (each pointing to the other word); `can` before `like`; `new Hittable`; `Hittable.hit()`; an ability as an assembly's part; a method body, `has`, an event, `private` or `static` in an ability; an ability built on itself; two abilities giving one method different heads; an ability inside a method.
- **Words from other languages:** `interface`, `trait` and `protocol` now say to write `ability` and `can`, and `module Fox implements Animal` says to write `can`. `can` and `ability` no longer say they come later.
- **Sharing between files:** abilities are exported and imported like modules; one of the same name kept in each of two files stays each file's own.
- **`veer info`:** an ability's definition has `"kind": "ability"`, its methods as members (with those of the abilities it builds on) and `"can"` for the abilities it builds on; a module's `"can"` lists every ability it has. Both are new fields, so `"format"` stays 1 (docs/editor-json.md).
- **The debugger** shows a value kept as an ability by the module it really is: type `Goblin`, value `Goblin { hp: 7 }`.
- **Reloading:** new code in which a module no longer keeps an ability's promise is turned down like any other mistake, and the game goes on with the code it had; a module given a new ability has it from the next frame (docs/reload-json.md).
- **Tests:** a program using abilities in arrays, loops, fields, events, through `like` and `base`, on a single module, kept as values, awaited, taken out of a plain `Array` and destroyed; mistakes for every rule, in three files; a project sharing abilities across files, with an ability of the same name kept in each; `veer info` for abilities; the debugger showing the real module; a reload that gives a module an ability, then one that takes a method away and is turned down; a random test of abilities built on abilities and modules built on modules against a model in Rust; and ability pieces added to the random pieces.

**Changing your code.** Variables, fields, methods or modules called `can` or `ability` already needed another name in 0.17. Nothing else changes.

## 0.17.0: Filling modules' gaps, part 1

The project lead's decisions 156 to 159 (2026-12-03): modules stay the one way to describe things, with no `class` or `object`, and get what was missing.

- **`single module Game { … }`** is one of a kind: made before the top of the file runs, and used by its name (`Game.addPoint();`). **A plain `module` is now always a template,** made with `new`. This replaces working it out from whether `new` is used anywhere. Mistakes, each with the fix: `new Game` on a single module ("`Game` is a single module: there's only one, used by its name: `Game.addPoint();`. To make many, take out `single`."); a template used by its name ("`Dog` is a template: make one with `new Dog` (`Dog dog: new Dog;`, then `dog.bark()`), or write `single module Dog` if there's only ever one, to use it by its name."); `single` in front of anything but a module; a single module as a part, built on with `like`, or using a host's fields.
- **`private`** in front of a field in `has` or a method keeps it to the module's own code and the modules built on it with `like`: "`rage` is private to Goblin: only Goblin's own methods (and modules built on it with `like`) can use it. Add a method to Goblin that does what you need."
- **`static`** in front of a field in `has` or a method makes it the template's: one value, shared by every copy and by the modules built on it, used as `Goblin.count` and `Goblin.spawnWave()`, and by its name alone in the module's own code. Static starting values are worked out as the program starts, before single modules are made. A static method that uses one copy's fields says to give it one to work on: `static method heal(Goblin g)`.
- **`base.attack()`** runs the version of a method the module replaced, from the module it's built on (or further up), and **`base.init();`** runs the `init` it replaced, from inside its own.
- **`veer info`** marks private and static fields and methods (`"private": true`, `"static": true`) and single modules (`"single": true`), in definitions and members.
- **The debugger** shows static fields in the `top` scope, as `Goblin.count`; **reloading** keeps static values, and gives new ones their starting values.
- **A `problem` message from `veer run --debug` and `--reload` says `"stopped"`:** `true` when it stopped the whole program (with `strict;`), `false` when the game carried on (docs/debug-json.md).
- **"An `Item`":** messages about data blocks, events and modules' states put "an" before a name said with a vowel, where some still said "a".
- **Words:** `single`, `private`, `static` and `base` are Veer's own now, so they can't be names. `can` and `ability` are kept for can-do contracts, coming in 0.18, and say so. `super` says Veer writes it `base`, and `public` mentions `private`.

**Changing your code.** A module that was one of a kind because nothing made it with `new`, and that's used by its name, stops with a mistake until `single` is added in front of it:

| 0.16 | 0.17 |
| --- | --- |
| `module Game { … }` then `Game.addPoint();` | `single module Game { … }` then `Game.addPoint();` |
| `export module Input { … }` used as `Input.isHeld(…)` | `export single module Input { … }` |

A module never made with `new` and never used by its name is now a template no one makes: it's not made at the start any more, so its `init` and `update` don't run. Variables, fields, methods or modules called `single`, `private`, `static`, `base`, `can` or `ability` need another name.

- **Tests:** programs for single modules, private parts, static fields and methods (shared with modules built on them, tweened, linked, awaited and in text) and `base` (with values, `async`, `init` and reaching further up); mistakes for each, with their fixes; a project sharing static and private parts and a single module across files; `veer info`'s marks; static values kept across a reload; static fields in the debugger and the `stopped` mark on problems; a random test of `base` chains and static counts against a model in Rust; and the new words added to the random pieces.

## 0.16.0: Tools for editors, part 3: changing code while the game runs

Decision 155: the project lead asked for Ledger to change a game's code while it runs, keeping its state (2026-12-03). The language is as in 0.15.

- **`veer run --reload game.vr`** runs a program so an editor can put new code into it while it plays, talking JSON on standard input and output as the debugger does; **`veer run --debug`** takes the same `reload` message. The messages are in [docs/reload-json.md](docs/reload-json.md) (`"format": 1`, as for the debugger; `ready` now says its `mode`).
- **`reload`** translates the program again at once, reading every file from the disk except those the editor gives, not saved yet. **With mistakes, the game goes on with the code it had,** and the editor is told them (`reloadMistakes`).
- **The new code goes in between two frames, never in the middle of one.** Paused at a breakpoint, it waits until the program goes on and that frame ends (`reloadWaiting`), and the breakpoints are put on the new code's lines.
- **Values stay:** every variable at the top of a file, and every module already made, with its fields, state, `stateTime`, `stateOrigin`, links, timers and waiting code. Modules use their module's new methods, `update`, `enter` and `exit` blocks from the next frame; `init` doesn't run again.
- **What changed is brought in line:** new fields and variables get their starting values, as do those whose type changed; fields, variables and modules taken out go (modules made from a module taken out are destroyed); a module in an option taken out of its state goes back to the state's first option, with `exit` and `enter` run, and other values holding that option hold the first option too; a module with an `update` now joins the frame loop; links written in a module that changed are made again; a method at the top of a file kept as a value or linked to an event is swapped for the new one; a data block's new values are `nothing` in those made before.
- **The top of the file doesn't run again,** only new variables' starting values. **Code already under way** (a task waiting, a timer's block, a tween) **finishes with the code it started with,** calling the new code; new ones use the new code.
- **Veer says what happened, in plain words** (`reloaded`): one line for the whole reload, then what `changed`, was `kept`, was `reset` (started again) and was `dropped` (taken out), each with its name, file, line and a sentence: "`Goblin.hp` is a float now, so the 3 Goblin modules made so far were given its starting value again."
- **Speed:** a `--reload` run has none of the debugger's marks, so it runs about as fast as `veer run` (its top of the file's names are kept in a table, and each module made is noted). **Plain `veer run` now loads nothing of the debugger's or reloading's:** their Luau is loaded only for an editor's session, where 0.15 loaded the debugger's helpers in every run. Measured with release builds, each program run 21 times in turn with 0.14 and 0.15: a loop of 3 million steps took 504 ms (0.14: 508, 0.15: 506), 2,000 modules updated for 1,875 frames 2,822 ms (2,780 and 2,858), and an array of 400,000 items 265 ms (268 and 268). The 3–5% seen with 0.15 on the clock isn't extra work: counting the instructions (with valgrind) gives the same count within 0.15%, and single runs of the same build vary by more than that. A `--reload` run of the 2,000 modules took about 1% longer than `veer run`, and the loop at the top of the file about 12% longer, since its variables are found in a table.
- **For engines:** `veer::luau::RUNTIME` now gives back a second value, a table only Veer's own extras use, which an engine can pass over. `Translated` has a new field, `shape` (`None` but for an editor's session).
- **Tests:** reloading driven as an editor drives it, through standard input and output: a changed method running with the values kept; fields and variables added, taken out and of another type; an option taken out of a state; new code with mistakes leaving the old running; waiting code and a timer across a reload; a reload while paused at a breakpoint, with the breakpoint moved; an imported file changed, a module taken out and a linked method swapped; plain answers to what can't be done; and 40 random changes, some with mistakes, reloaded one after another, which never crash Veer. Every test program and project also runs written for reloading and must print exactly the same.

## 0.15.0: Tools for editors, part 2: debugging

Decision 154: the project lead asked for a debugger in Ledger (2026-12-03): pause at a line, look at the values there, step. The language is as in 0.14.

- **`veer run --debug game.vr`** runs a program while an editor steers it, one JSON message to a line on standard input and output; what the program prints comes as a message too. The messages are in [docs/debug-json.md](docs/debug-json.md), versioned with `"format": 1`. `--step` and `--frames` work with it.
- **Breakpoints** in any file of the program, set before starting or at any time, by the file's name or full path; one on a line with no code moves to the next line that has some, and the editor is told where.
- **Pausing:** at a breakpoint, after a step, when the editor asks (even inside a loop that never ends, or between frames while the game only waits), and **when a problem is about to stop a piece of code,** before it's reported, so the values can be looked at as they were. A problem a `try` catches doesn't pause.
- **The call stack in Veer's terms:** `Goblin.hit`, `update Angry in Goblin`, `a block made on the spot in …`, `the top of the file`, each with its file and Veer line; never Luau's names or lines.
- **Values with Veer's names and types:** a frame's variables, `this` (a module's state, `stateTime`, `stateOrigin` and fields) and the top of the file's names, shown as `print` shows them (`Goblin { state: Calm, hp: 10 }`, `1.5`, `"Grub"`), kept short. What's inside a module, data block, array or grid comes a page at a time, so an array of 100,000 items opens at once.
- **Stepping over, into and out,** telling each call apart, so a method calling itself steps the right call. Stepping over an `await` or a `wait` lets the game run on until that code goes on (the editor is told it's waiting), then pauses on its next line.
- **`stop`** ends the program wherever it is.
- **Speed:** only the debugger's runs have the marks that make this work, so `veer run` does exactly the same work as before (the same count of instructions, but for loading the debugger's helpers once). A debugger's run of code doing many small steps takes about 1.5 times as long, with no breakpoints set.
- **Tests:** the debugger driven as an editor drives it, through standard input and output: breakpoints in methods, `update` blocks, waiting code, blocks made on the spot, timers, linked methods and another file; stepping over, into and out, and over a `wait`; frames and values; a 100,000-item array a page at a time; pausing in a loop that never ends, between frames and before starting; pausing on a problem; a program with mistakes; messages it can't follow; and random messages, which never crash it. Every test program and project also runs written for the debugger and must print exactly the same.

## 0.14.0: Tools for editors, part 1

Decision 153: the project lead asked for smarter editing in Ledger (2026-12-03). This version adds what Ledger needs for a Format button, format on save, jumping to a definition, renaming everywhere, a value's type on hover, and suggestions that know a value's type. A debugger and hot reload come in later versions. The language is as in 0.13.

- **`veer format hero.vr`** (or a folder) lays out Veer code in one standard way, taken from the rulebook's own examples: 4 spaces for each block, `{` on the same line as what it belongs to, `} or {` together, one statement per line (a short block written on one line stays on one line), a space after `:`, `,`, `?` and `;` and around signs, none inside brackets, around `.` and `..` or after a `-` in front of a value, an `attach`'s values lined up in columns, at most one blank line in a row, and a new line after `end`. Comments stay exactly where they were, on their line, with the spaces before them; text stays exactly as written; long lines are left long.
- **It never changes what a program does:** only spaces and line breaks change, and the result is read again to make sure every token is the same. A file with mistakes that stop it being read is left as it is, with its mistakes listed.
- **`veer format --check`** lists the files that would change, changing nothing, and ends with 1 if any would. **`veer format --stdin`** reads code from standard input and writes it laid out to standard output, for an editor's format on save; with mistakes, it writes them to the error output and nothing else.
- **`veer info hero.vr`** writes, as JSON, what every name in the program is: every name defined (variables, values, fields, methods, events, modules, states and their options, data blocks and their values), with its kind, its type as Veer writes it (`Array(int)`, `method int(int a, int b)`), where it's written and where it can be seen; every use of a name, pointing at its definition, across the files it imports; what can follow the `.` after each module, data block and state; Veer's ready-made tools by type; and the program's mistakes, since it works even while there are some. `--stdin` gives it the file's text from the editor before it's saved. The shape is in [docs/editor-json.md](docs/editor-json.md), versioned with `"format": 1`.
- **Renaming is safe:** the uses `veer info` lists are complete enough that renaming a name at its definition and every use never changes what a program does, which the tests check for every name in every test program.
- **Quick:** about 25 milliseconds for a program of 5,000 lines.
- **Tests:** programs laid out as expected, every run program printing the same once laid out, laying out twice changing nothing, every token and comment kept, spaces shuffled at random giving the same layout, random broken programs never crashing; `veer info`'s JSON for programs with modules, states, data, mistakes and imports; every name in every run program and project renamed at once without changing what it prints; programs cut short at random; a program of 5,000 lines; and the commands themselves.

## 0.13.0: States that remember, readable printing and game maths

The project lead's decisions 146 to 152.

- **`stateTime`:** inside a module with a state of its own, how many seconds it has been in its current option, counted as the frames go and started again at 0 whenever the state changes: `update Alert { is stateTime > 3? then { state: Mood.Angry; } }`. Read from outside too (`guard.stateTime`).
- **`stateOrigin`:** the option it was in before its current one, `nothing` until its state first changes. In `enter Awake`, it's the option just left: `is stateOrigin == Mood.Asleep? then { print("*yawn*"); }`. It works with groups (`stateOrigin in Mood.Awake`), `check` and one-line checks.
- Both are read like `state`, and can't be given a value: the mistake says what they are and suggests a field of your own. Setting the option a module is already in isn't a change, so `stateTime` keeps counting, just as no `exit` or `enter` runs then. A module without a state has neither, and no module's field or method can be called either name.
- **Printing shows what's inside:** `print(goblin)` shows `Goblin { state: Calm, hp: 10, name: "Grub" }`, where it showed just `Goblin`; a data block shows its name too, `Move { speed: 9.0, clip: "sprint" }`; values in text (`"{goblin}"`) and arrays of them show the same. A method kept in a field shows as `method`, and a destroyed module as `nothing`. A module already being shown shows as `…`, so one pointing back at itself never goes round for ever, and modules more than three deep show as `Box { … }`.
- **`*:` and `/:`** multiply and divide a value, beside `+:` and `-:`: `speed *: 1.5;`, `at /: 2;`. They follow `*` and `/`, so `/:` on an `int` is a mistake whose message shows how to round it.
- **`Maths.noise(x)`, `(x, y)` and `(x, y, z)`:** smooth noise from -1 to 1, the same for the same place, for hills, clouds and a camera's shake. `Random.seed` sets it too.
- **`Random.weighted(["sword": 1, "apple": 5])`:** one of the array's keys, each as likely as its number says. 0 is never picked; below 0 is a mistake, or stops the program with the fix when worked out; nothing to pick from gives `nothing`.
- **`Maths.inverseLerp(a, b, x)` and `Maths.remap(x, fromLow, fromHigh, toLow, toHigh)`,** for turning hp into a bar's width and the like.
- **Fixed:** `Random.float()` inside an engine now uses the engine's random numbers, like every other `Random` tool.
- **Set aside, written down:** classes and objects, maybe for the app SDK later (OPEN.md).

**What looks different.** Programs that printed modules or data blocks now show more: `Dog` is now `Dog { name: "Rex", hp: 10 }`, and `{ speed: 9.0, clip: "sprint" }` is now `Move { speed: 9.0, clip: "sprint" }`. A field or method of your own called `stateTime` or `stateOrigin` needs another name.

- **Tests:** programs for `stateTime` (timed with a fixed frame length, reset on change, kept when the option is set again, read from outside, one-of-a-kind modules) and `stateOrigin` (through `enter` and `exit`, groups, `check` and one-line checks), printing (cycles, nesting, `like`, assemblies, arrays, destroyed modules, methods, æøå), `*:` and `/:` everywhere they work, noise and weighted picks, and the problems they stop with; files of mistakes for each. Random tests: state changes at random times against a model of `stateTime` and `stateOrigin`, `stateOrigin` and `state` inside random `enter` and `exit` blocks, noise at random places from random seeds (always from -1 to 1, smooth, the same again), and new pieces for the random-pieces and random-values tests.

## 0.12.0: Saying key or value

The project lead's decision 145. In a list, the keys are numbers too, so `scores.has(2)` on `[1, 2]` answered no (there's no key 2), and `scores.remove(20)` on `[10, 20, 30]` meant key 20, not the value 20: both easy to misread. One `Array` stays, and `has` and `remove` now say which they mean.

- **`scores.has(key: 2)`** asks whether there's a key 2; **`scores.has(value: 20)`** whether any item is 20, compared as `==` compares (a module only when it's the same one, a data block when every value is the same, `nothing` with `nothing`).
- **`scores.remove(key: 1)`** removes key 1; **`scores.remove(value: 20)`** removes the first item, in the order added, that is 20, and only that one. The other items keep their keys either way, and removing what isn't there does nothing.
- **Leaving the name out is a mistake caught before running,** with both ways shown in the program's own words: "`has` on an array could mean a key or a value. Say which: `scores.has(key: 2)` or `scores.has(value: 2)`." Both names at once, any other name, no value or two values are mistakes with the fix too.
- **`contains` is only text's tool now:** `scores.contains(20)` says "Arrays ask with `has`: write `scores.has(value: 20)`." Text keeps `name.contains("Ad")`, and `Save.has("slot1")` is unchanged. Grids have no `has` or `remove`, so they're unchanged.
- **`in` with an array** now suggests `has(value: …)` and `has(key: …)`.

**Changing your code.** Programs written for 0.11 that use these tools on arrays stop with a mistake until they're changed:

| 0.11 | 0.12 |
| --- | --- |
| `scores.has(2)` | `scores.has(key: 2)` |
| `scores.remove(1)` | `scores.remove(key: 1)` |
| `scores.contains(20)` | `scores.has(value: 20)` |

New: `scores.remove(value: 20)`, which had no way to be written before.

- **Tests:** a test program for both forms of `has` and `remove` (keys that are numbers, text and state options; values that are numbers, text, modules, data blocks and `nothing`; arrays kept in data blocks; removing every match), a file of mistakes with every wrong form, removing by value and asking by value added to the random test of arrays' two forms, and new pieces for the random-pieces test.

## 0.11.0: Running inside a host

The rulebook's section 18 (decision 144): a host, such as Veer Game Engine, adds what it needs as its own library, and the language stays the same.

- **A host's library:** a Veer file the host gives the translator, brought in with `import` like any other (`import Input, Action from "game";`). It's read even when no file imports it, and runs first.
- **A host's fields:** every module has the fields the host names, each typed by a module in its library (`entity`, an `Entity`), used like any other field: `entity.position +: [1, 0] * delta;`. The host fills them in when it puts a module on one of its things; until then they're `nothing`, and using one says why. A module whose own code uses one is a template (decision 112). A module can't have a field or method of its own with that name, and code can't give it a value; each says so plainly, and using one outside a module says it's used inside one.
- **A host's methods:** the host can give its own versions of its library's methods (`V.hosted`), which take the place of the ones written in the library.
- **For hosts:** `veer::project::translate_hosted` with a `Host` (its library and fields), `V.hosted`, and `V.attach(name, fields)`, which puts a new module of a template on one of the host's things, refusing a one-of-a-kind module or a name that isn't there.
- **Vectors written out in a sum:** where a vector is wanted, a list written out in a sum is one: `at +: [1, 0] * delta;`, `Vector2 b: [1, 1] * 2 + [1, 0];`. Before, `[1, 0] * delta` asked for a vector variable first.
- **"An `Alarm` has no method…"**, where it said "A `Alarm`".
- **Tests:** `tests/host.rs` is a small game engine's side: a library with an `Entity`, `Action` and `Input`, things kept in Rust, modules moving them, the engine's own `Input`, things removed counting as `nothing`, tweens, templates only, the mistakes, and a library missing. A program of vectors written out.

## 0.10.5: Random numbers from an engine

- **An engine can give Veer its own random numbers,** so a game plays the same every run: the runtime takes a fourth value, `chance` (`float()` and `seed(n)`), and then `Random.int`, `Random.pick`, `Random.chance`, `Random.direction`, `shuffle()` and `Random.seed` all use it. Without it, nothing changes: Luau's own, started from the clock. The runtime then never touches the computer's clock, so it runs in an engine that takes the clock away.
- **Tests:** `tests/engine_random.rs` runs a program the way an engine does, without the clock or Luau's random numbers.

## 0.10.4: Health check fixes

Fixes for what a health check of 0.10.3 found, approved by the project lead on 2026-12-02.

- **Each round of a counting loop has its own counter:** `loop (int i: 0; i < 3; i +: 1) { fs.add(() { print("f", i); }); }` then calling each prints `f 0`, `f 1`, `f 2`, where 0.10.3 printed `f 3` three times. The same for timers, waiting code and links made in the round. Changing the counter inside a round still carries on to the next, and `skip` still changes it.
- **Long sums and joined text run, however long:** 0.10.3 stopped a sum of about 150 values, or text joined from about 250 pieces, with "Veer wrote Luau that Luau couldn't read". Every check is kept: an `int` past its limit and `nothing` in maths are still found at the right step. The same for long `&&`, `||`, `??` and `either` chains, `print` with hundreds of values, and values and blocks nested deep.
- **Very deep nesting is a plain mistake, never a crash:** a value or block nested more than 200 deep, or text nested more than 200 deep inside text, says "This is nested more than 200 deep … Split it into smaller methods or variables", and a statement joining more than 10,000 values says to split it. 0.10.3 crashed with no message. A method, block or event takes at most 100 values. The translator has room of its own (for an engine: a `Files` must now be `Send`, since it's used on that thread), so it never runs out on a small thread, and a deep file elsewhere in the project folder never stops another file's check.
- **`destroy` takes a module out of every array holding it** (decision 138), as `remove` would: the other items keep their keys, and `count()` and loops no longer find it. A grid square holding it holds `nothing`. Each module notes the arrays it went into, so `destroy` looks only at those.
- **Plainer mistakes:** `print(1e3);` says Veer writes numbers out in full, `1000`; `-7.padded(3)` explains the method goes on 7 first and shows `(-7).padded(3)`; `1 < x < 5` shows `1 < x && x < 5` with the program's own values; "an `Owl`", "an `int`", "an `await`" where 0.10.3 said "a `Owl`".
- **Rulebook:** `%` with a negative number counts round like a circle (`-7 % 3` is `2`); linking the same event to the same method twice links it once; each round of a loop has its own copy of its variables; `destroy` leaves arrays.
- **Tests:** test programs for loops' rounds and for `destroy` leaving arrays and grids, seven files of mistakes, a new test file of very long and very deep programs (sums of 2,000 values, 200-deep calls and blocks, and the limits, translated on a small thread), and a random test of deep nesting around the limit.

## 0.10.3: Words from other languages

The project lead's decision 137: Veer has no `class` or `object`, as a module is both, and words people bring from other languages get a mistake that shows the Veer way.

- **Kinds of things:** `class Pet { }` says "Veer has no `class`: a module does that job. Write `module Pet { … }`, and make one with `new Pet`." The same for `object` (a module never made with `new`), `struct` and `record` (`data`), `enum` (`state`), `interface`, `trait` and `protocol` (a module built on with `like`), and `public class` and the like. Before, `class Pet { }` read `class` as a type and asked for a value.
- **Building on a module:** `module Dog extends Pet`, `implements`, `inherits`, `module Dog : Pet` and `module Dog(Pet)` show `module Dog like Pet { … }`.
- **Statements:** `else` (`} or { … }`), `elif` (`} or is … ? then`), `switch` and `match` (`check`/`when`), `case` (`when`), `void` (no type in front of a method), `catch` (`error`), `throw` (`assert`), `public`/`private` (`export`), `x++` (`x +: 1;`), `int[]` and `Array<int>` (`Array(int)`).
- **Values:** `this.hp` and `self.hp` (fields by name alone), `===` and `!==` (`==`, `!=`), `and` and `or` between questions (`&&`, `||`), `new Pet()` (`new Pet`), `println`, `puts`, `console.log` (`print`), `len(x)` (`.count()`), `List` and `Map` as types (`Array`); `null` now shows an example.
- **Names stay names:** each of these words can still be a variable, field, method or module's name (`int match: 3;`, `Array(int) var`, a method called `switch`), and such programs run as before.
- **Tests:** three files of mistakes covering every word handled, a test program using these words as names, and new pieces for the random-pieces test.

## 0.10.2: A `;` after a block

The project lead's decision 136, after writing a game in 0.10.1 and tripping over it.

- **A `;` straight after a block's closing `}` is allowed, and changes nothing:** `wait { is ticks >= 3? };`, `loop 3 { … };`, `} or { … };`, `check`/`when`, `try … error`, `update`, `enter`, `exit`, methods, `module`, `assembly`, `has`, `init`, `data`, `attach`, `test`, timers. 0.10.1 called it "a `;` with no statement before it".
- **Only that one `;` is free:** `};;`, and a `;` alone at the start of a block, are still a stray `;`, with the same message as before.
- **A `;` between `}` and `or` or `error`** (`} ; or { … }`, `} ; error (…) { … }`, `wait { … } ; or after 5;`) is a mistake saying `or` carries on the same statement, so the `;` comes out.
- **A missing `;` after a value that ends with `}`** now says what's set: "`t` is set to a timer, so the line ends with `;` after its `}`: `Timer t: every 0.5 { … };`", and the same for methods made on the spot and data blocks' values.
- **Tests:** a test program with a `;` after every kind of block, three files of mistakes (`};;`, a `;` before `or`, `error` and `or after`, and missing `;`s after timers, methods made on the spot and data blocks' values), and a new random test that puts a `;` after blocks in every test program and checks each prints exactly what it did before; new pieces for the random-pieces test.

## 0.10.1: Methods in arrays

A fix: methods kept in an array (decision 135, the project lead's answer) now work as the rulebook's cutscene example meant them to.

- **A loop's variable can be a method:** `loop (async method() step in steps) { await step(); }`, and `loop (method() greet in greetings) { greet(); }`. 0.10.0 said "`async` can't be used as a value".
- **An item is called straight from its array:** `steps[i]();`, `await steps[i]();`, `actions["jump"]();`, and a method given back by a call, `pick("double")(21)`. 0.10.0 said a `;` was missing. Methods kept in a module's field were already called by name (`c.step(5)`, or `step(5)` inside its methods).
- **Mistakes:** calling an item that isn't a method (one of an `Array(int)`, or of a plain `Array`, which can't hold methods), giving it the wrong number of values or naming them, `await` on one that doesn't wait, and using one that gives nothing back as a value are all found before running, each with its fix; a loop's variable missing its name, or a method type's `(` left open, say so plainly. Calling an item that is `nothing` stops that piece of code with a plain message offering the fix.
- **Tests:** a test program for both ways, one for items that are `nothing`, two files of mistakes, and a new random test calling methods from arrays, right and wrong.

## 0.10.0: The project lead's answers

The project lead's answers to the choices made while building 0.1 to 0.9 (decisions 118 to 134), built, and written into the rulebook.

- **Setup when a module is made:** a field's starting value can be worked out (`Sword weapon: new Sword;`, a method's answer, `Random`), in order, each using the fields above it; values given with `new` take their place. Then `init { … }` runs once, before the module comes into its option.
- **`is hero like Wizard? then { … }`:** in the block, `hero` counts as a Wizard, as long as the block doesn't give it another value.
- **`destroy` runs `exit`** for the option the module is in, the inner option first.
- **`quit;`** ends the program: `veer run` ends, an engine's game closes, a test ends.
- **Data blocks hold arrays and grids,** copied along with the data block (underneath, only when one is changed or kept elsewhere), and compared item by item.
- **`\n` in text is a new line.**
- **Rotation tweens turn the short way round.**
- **`Random.seed(42);`** makes random numbers repeat from there on, on every computer.
- **One `when` names several options** (`when Calm, Busy { }`), and so does a one-line check (`Calm, Busy: "fine"`).
- **Groups:** an option with options inside it is never a value of its own; `check`, one-line checks and `attach` need nothing for it, loops through a state leave it out, and `==` with one is a mistake suggesting `in`. A `when` for a group that every option inside it overrides is a mistake, since it never runs.
- **An inner option can give only some attached values,** taking the rest from its outer options.
- **`strict;` and problems that stop only their piece:** without `strict;`, a problem while running stops only the method, `update` (for that frame), timer's block, linked method or waiting code it happened in, is shown once for each line, and the game carries on; `veer run` still ends with 1. With `strict;` on the first line of `main.vr`, the first problem stops the whole program, as before. `try` catches as before, and `veer test` fails a test at its first problem either way. Engines take the problems shown with `Game::take_problems()`.
- **Tweens slide anything that can be set with `:`:** vectors' parts, array items, grid squares, data blocks' values and fields, deep inside each other.
- **Letters:** `.upper()` and `.lower()` handle every letter; text sorts and compares (`<`, `>`, `<=`, `>=`) alphabetically, capitals not counting, æ, ø and å after z.
- **`async` methods can be kept as values** (`async method() step: open;`, `Array(async method()) steps`); called, they run alongside, and `await` waits for them.
- **Ranges written with plain numbers count whichever way they're written** (`10..1` counts down); a worked-out range counts up unless it says `by -1`, and one that may be meant to count down gets a **hint**: `veer check` shows hints, and `--json` gives every entry a `"kind"` (`"mistake"` or `"hint"`).
- **`nothing` joined into text is empty;** `print(name)` on its own still shows `nothing`.
- **The rulebook** has every change, with examples, and **DECISIONS.md** a line for each; OPEN.md's list of what to build next is gone, and its choices are brought up to date, with the new ones under "Made in 0.10".
- **Tests:** test programs for each change (setup, `like`, `destroy` and `exit`, `quit`, arrays in data blocks, new lines, rotations, seeds, several options per `when`, groups, attached values, problems carrying on, tweens, letters, `async` values, ranges, `nothing` in text), two projects for `strict;`, seven new files of mistakes, tests of the `veer` command (hints, problems shown, `strict;`, `quit;`, `veer test`), a test that the letters' runs match Rust's own tables, and new pieces and checks for the random tests; every `.out` and `.err` changed by the new rules was looked through.

## 0.9.1: Fixes that work as written

A small release from writing the Ledger guide, where every example was tried against Veer 0.9.0. Every fix a mistake offers should now work when written as it says (decision 117).

- **A tool's result left unused** (`scores.sortBy(int a, int b => a > b);` on its own line): the fix keeps the call exactly as written, in a new variable (`Array(int) sorted: scores.sortBy(int a, int b => a > b);`) or given back to what it was used on (`scores: scores.sortBy(…);`) when that can be changed. Before, it offered `scores: scores.sortBy();`, which dropped the rule and was a mistake itself. The same goes for every tool, and for a value worked out and left unused (`print(Random.int(1, 6));`, not `print(Random.int(…));`) and `new Dog { name: "Bo" };` left unkept.
- **Changing a module's state from outside** (`front.state: DoorState.Open;`): the fix names the option the code tried to set. When one of the module's methods already does it, it says to call that one; otherwise it shows a method to write, named after the option: `method open() { state: DoorState.Open; }`, then `front.open();`. Before, it suggested any method that changed the state (even to another option), or a `method change()` setting the state's first option. The same for `new Door { state: … }`.
- **Changing a field of a module that is `nothing`** (`target.hp -: 1;`) now says "target is nothing, so its hp can't be changed", and to ask first. Its neighbours read the same way: "its hp can't be read", "hit() can't be called on it", with no `.` in front.
- **Other fixes that weren't right as written:** `loop (2.5).round() { … }` (a `(` after `loop` starts a question) is now `loop 2.5.round() { … }`, or, for a sum, rounding it on a line of its own first; `Dog()` now shows `Dog dog: new Dog;` and a method of `Dog`'s own, not a `Dog.start()` it may not have; `wait { … } or` without `after` shows the question that was written, not `door.open`.
- **The rulebook's examples,** each checked with `veer check`, now all pass: `scores.sortBy(…)` in section 13 keeps its result (`Array(int) ranked: …`); `find(…)` in section 13's methods kept as values is `enemies.find(…)`, as a tool is used on an array; and the comments `print(at.y); -- 1.0` (section 9) and `print(sprint.speed); -- 9.0` (section 13) show the point a `float` always shows (decision 104). No rule changed.
- **Tests:** mistakes for unused results and for states changed from outside, programs running each fix they offer, a program stopping on a field of `nothing`, and a project whose fixes come from each file's own lines.

## 0.9.0: Release

Veer can now be downloaded, ready to run, without building it.

- **A release workflow** (`.github/workflows/release.yml`), started by hand or by pushing a version tag such as `v0.9.0`, never on its own. It builds `veer.exe` for Windows and `veer` for Linux (both 64-bit, in release mode), tries each (`veer --version` must give the release's version, and a small program must run), packs each in a zip with the README and the licence (`veer-0.9.0-windows-x64.zip`, `veer-0.9.0-linux-x64.zip`), writes `SHA256SUMS`, and publishes them as the GitHub release `v0.9.0`, marked as a pre-release while the version is below 1.0. It stops with a plain message when the version given isn't the one in `Cargo.toml`, or that release is out already.
- **RELEASING.md** says, in plain words, how a release is made.
- **README.md** has "Getting Veer": download the zip, or let Ledger install it.

## 0.8.0: The rest

Everything in the rulebook's sections 15 to 17: saving and loading, finding problems, and sharing between files. With it, the whole rulebook is built.

- **Saving:** `Save.write`, `Save.read`, `Save.has` and `Save.delete`. Numbers (`bigInt`s too), text, `true`/`false`, vectors, rotations, colours, options, keys, data blocks, and arrays and grids of them can be saved; modules, methods, timers, tasks, cooldowns and plain `Array`s are mistakes saying what to save instead. `Save.read` takes its type from the place it goes, and gives `nothing` when there's no save or it doesn't fit, never half a value. Save names (letters, digits, `_`, `-`, up to 64, any capitals) are checked before running when written out. `veer run` keeps saves as JSON files in the project's `saves` folder, never left half written; tests keep them in memory; an engine gives its own store.
- **`try { … } error (string message) { … }`:** catches problems in its block and in the methods it calls, and in methods it awaits even after they waited. It can wait itself, and `return`, `stop` and `skip` inside it work as anywhere. Code being stopped (its module destroyed) isn't caught.
- **`assert`,** with or without a message; without one, it shows the values it compared.
- **`test "…" { … }` and `veer test <file or folder>`:** each test in a fresh copy of the program, frame after frame at 1/64 of a second (or `--step`), listed as passed or failed with what it printed, the line and the message. `veer run` leaves tests out.
- **`export` and `import`:** `export` in front of a module, assembly, state, data block, event, method or variable, `export all;`, `import A, B from "file";`, `import all from "file";`, files named from the project folder (the nearest folder with a `main.vr`), with `/` for folders. Imported files run first, each once, and files may import from each other. Mistakes say which file to add `export` to, which file a name Veer doesn't know is made in, and when a name is imported twice or the file already has it. Exported variables are one shared value. Two files can each have something of their own with the same name.
- **Programs of several files** work in `veer run`, `veer check` (each mistake names its own file, and `--json` gives each its `file`) and `veer test`. A problem while running names the file it happened in.
- **For engines:** `veer::project::translate` with `Files` (`InMemory` or `Disk`), `Game::start_translated`, and a `Save` store given to the runtime.
- **Every word in the rulebook is built,** so the messages saying a word comes in a later version are gone.
- **Tests:** test programs for `try` (with `return`, `stop` and `skip`, waiting, and stopped code), `assert`'s messages, saving every kind of value and reading it back (and as the wrong type), mistakes for `Save`, `try`, `assert` and `test`, eight projects of several files in `tests/projects` (sharing everything, names two files share, import mistakes, names made in other files, problems in another file, files importing each other, building on modules from another file), tests of the `veer` command (saves kept between runs, broken saves, `veer check --json` inside a project, `veer test` on a file and a folder), and new random tests: random projects of several files, and random saves read back exactly.

## 0.7.0: Reacting over time

Everything in the rulebook's section 14: the frame loop, `update`, `enter` and `exit`, events, waiting, timers, cooldowns and tweens.

- **The frame loop:** `veer run` runs the top of the file, then frame after frame, and ends when nothing is left to happen. Each frame, tweens slide, `update` blocks run, then timers and waiting code whose time has come. `delta` and `dt` are the seconds since the last frame: real time, or the same every frame with `veer run --step 0.016`; `--frames 600` stops after that many. Waiting for something nothing left can change stops the program with a plain message, rather than waiting for ever.
- **For engines:** the same frame is the runtime's `V.frame(delta)`, and `veer::run::Game` runs a program frame by frame from Rust.
- **`update`:** `update Calm { }` for an option, the most precise winning, and `update { }` for the rest or for a module without a state.
- **`enter` and `exit`:** once as the state changes, `exit` first; outer options are never left or entered when moving inside them, and a new module enters the option it starts in.
- **Events:** `event` in a module or for the whole game, `send` with values, `link` and `unlink`. Linked methods run right after the method that sent the event ends, in the order sent; links written in a module are made for every one of it; a destroyed module's links go both ways.
- **Waiting:** `async` methods (which can give values), `wait`, `wait { … }` with `or after`, `await`, tasks (`Task`, `.stop()`), `await all(…)`, `await first(…)`, and `await` and `wait` at the top of the file. A missing `async` is a mistake naming the method and the line that waits; `update`, timers' blocks and blocks made on the spot can't wait.
- **Work belongs to where it was made:** leaving an option stops what its `enter` and `update` started, and `destroy` stops all of a module's waiting code, timers and tweens.
- **Timers** (`after`, `every`, `Timer` with `.stop()` and `.left()`), **cooldowns** (`Cooldown` with `.ready()`, `.start()` and `.left()`) and **tweens** (`tween … over … ease Ease.Out;`, `await tween`, for `int`s, `float`s, vectors, rotations and colours, with the seven ways to slide).
- **Plain messages** for every new mistake, each with a way forward; the 0.4 messages saying these words come in 0.7 are gone, and only 0.8's words still say so.
- **Tests:** test programs for each part, run with a fixed step so they repeat exactly (the order of `exit` and `enter`, events, waits, timers firing on the right frame, tasks, states and `destroy` stopping work, tweens, cooldowns), programs that stop on purpose, three files of mistakes, tests of `veer run --step` and `--frames`, of an engine moving the frames, new pieces for the random tests, and three new random tests checked against models of the frame loop in Rust: timers, moves between options, and waiting code.

## 0.6.0: Data blocks

Data blocks, `attach` and tables of data, from the rulebook's sections 10 and 13.

- **Data blocks:** `data Move { float speed; string clip; }`, a named group of plain values: numbers, text, `true`/`false`, keys, vectors, rotations, colours, state options, `nothing` and other data blocks. Modules, methods, arrays and grids can't go in one, each with a message saying where to keep them instead.
- **Values in braces take their shape from where they go:** `Move sprint: { speed: 9, clip: "sprint" };`, in variables, fields (with starting values), methods' values and defaults, what methods give back, arrays, grids, `==`, `??` and `either`. Every value is given, in any order.
- **Reading and changing values:** `sprint.speed`, `sprint.speed: 3;`, `+:` and `-:`, deep inside (`hero.move.at.y +: 1;`) and in arrays and grids (`bag["apple"].amount -: 1;`). A locked variable or field keeps all its values, and a loop's own variable can't be changed.
- **Copied when handed over:** to a variable, a field, a method or what it gives back, a method kept as a value, an array or a grid. Changing a copy never changes the original.
- **`==` compares every value,** inside data blocks inside data blocks too; data blocks show as they're written: `{ speed: 9.0, clip: "sprint" }`.
- **Tables:** `Array(Item)` with every array tool and loop, `Grid(Tile)`, and data blocks in a plain `Array`, checked as they're taken out. The 0.5 message saying they come later is gone.
- **`attach Move: Pose { Idle: { … }; Run: { … }; }`:** every option is covered (one left out is named), inner options take their outer option's values unless given their own (`Run.Fast: { … };`), several blocks can be attached to one state with no value names clashing, and values are read as `pose.speed`, `state.speed` and `Pose.Run.speed`, on any line. Attached values are fixed: changing one is a mistake saying a change for one character lives on that character.
- **Fast underneath:** a data block is never changed once made; changing a value makes a new one, so handing one over never copies anything.
- **Fixed:** giving a range to a variable (`x: 1..3;`) crashed the translator instead of saying a range only goes in a loop or after `in`. The random-values test's own start had a name used twice, so its programs were never run; now they are.
- **Tests:** test programs for data blocks, copies, tables and `attach`, programs that stop on purpose (a data block that's `nothing`, a missing row, an attached value read from `nothing`), mistakes for each part, new pieces for the random tests, and two new random tests: hand-overs and changes checked against a model of copying in Rust, and random states with attached values checked option by option.

## 0.5.0: Arrays and game maths

Arrays and grids, from the rulebook's section 10, and the game maths from section 9.

- **Arrays:** `Array(int)` for one type of item, checked before running, and a plain `Array` for anything, checked as values are taken out. Written as a list (`[10, 20, 30]`, positions from 0) or with keys you choose (`["sword": 10]`, `[Gun.Pistol: 12]`, `[1: 100, 50: 900]`), mixed freely. Keys never change by themselves, and items stay in the order they were added.
- **Reading and changing items:** `scores[0]`, `prices["shield"]: 25;`, `ammo[Gun.Pistol] -: 1;`, `enemies[0].hp +: 1;`. A missing key gives `nothing`, and `get` gives a fallback.
- **Every array tool from the rulebook:** `add`, `remove`, `count`, `has`, `get`, `clear`, `find`, `first`, `any`, `all`, `count(rule)`, `sort`, `sortBy`, `sum`, `min`, `max`, `first()`, `last()`, `shuffle` and `contains`. Tools that give a list give a new one, numbered from 0.
- **Loops through arrays,** `loop (int s in scores)` and `loop (key k, int price in prices)`, with the new `key` type.
- **Arrays of modules work as tables,** and a destroyed module counts as `nothing` inside an array: tools with a rule skip it, and no tool hands it back. Arrays of data blocks come with data blocks in 0.6.
- **Fast underneath:** an array that only uses positions is a plain Luau list. It switches to a fuller form in place, the first time it gets a chosen key or loses an item from the middle, so everything holding it sees the change.
- **`.split()`** for text, giving an `Array(string)`.
- **Grids:** `Grid.filled(width, height, start)`, `tiles[x, y]`, `width()`, `height()`, and loops through every square. Outside the grid gives `nothing`.
- **Vectors:** `Vector2` and `Vector3` with their parts, `+ - * /`, every vector tool from the rulebook, and `Vector3.up`, `.forward` and `.right`.
- **Rotations** in degrees, with `forward()` and `Rotation.lookAt`; **colours** as numbers or web codes (`Colour` and `Color`); **`Maths`** and **`Random`** with every tool from the rulebook.
- **Plain messages** for every new mistake, each with a way forward, and for problems while running: a value of the wrong type taken out of a plain `Array`, a square outside a grid, the square root of a number below 0.
- **Tests:** test programs for each part, programs that stop on purpose, new pieces for the random tests, and a new random test: random mixes of `add`, `remove` and keys must keep keys and order right, with the same answers from the fast and the fuller form as from a model of the rules.

## 0.4.0: Modules

Modules, from the rulebook's section 13 (data blocks come in 0.6).

- **Modules:** `module Dog { has { string name: "Rex"; } method bark() { … } }`, with fields set with `:` and methods after them. Inside its methods, a module's fields and methods are named on their own.
- **Templates and one-of-a-kind modules,** decided by whether `new` makes one anywhere in the program (or it's a part of an assembly). `new Dog { name: "Bo" }` sets fields; the rest keep their starting values. Using a template by its name is a mistake at every use, saying how to make one.
- **`.` for fields and methods:** reading and setting fields (`pet.hp +: 1;`), and calling methods with default and named values (`pet.hit(damage: 3);`).
- **A module's own state:** `state: DoorState.Locked;` in its `has`, read by anyone, changed only by its own methods with `state: …;`. Changing it from outside is a mistake that suggests a method to call.
- **`like`:** a module built on another gets its fields, state and methods; methods of the same name replace the other's, and it fits anywhere the other is asked for. `is hero like Wizard?` asks what a module really is.
- **Methods kept as values:** method types (`method int(int n)`), blocks made on the spot (`(int n) { … }`), one-line blocks with `=>` (`int n => n * 3`), existing methods and a module's methods as values, passed into methods and kept in fields.
- **Assemblies:** module fields with no value are parts, made with the assembly and owned by it, with parts of their own as deep as needed.
- **`destroy`:** removes a module and its parts. A destroyed module counts as `nothing` everywhere that asks: `== nothing`, `!=`, `??`, `like`, and text. Living modules cost nothing extra.
- **Plain messages for what comes later now say which version brings it,** and to leave it out for now: `event`, `link`, `update`, `enter`, `exit` and `async` in modules come in 0.7.
- **Tests:** test programs for each part, programs that stop on purpose (using a destroyed module, calling a method that's `nothing`), new pieces for the random tests, and two new random tests: modules built on each other in random trees must answer `like` rightly, and destroying random assemblies must leave every part `nothing`.

## 0.3.0: States

States, from the rulebook's sections 7 and 8, and everything about them that doesn't need modules.

- **States:** `state GameState = [MainMenu, ActiveGame [Exploration, Combat]];`, with options inside options. A state can be used anywhere in its file, even above its line.
- **States as types:** variables (`GameState now: GameState.MainMenu;`), methods' values, their defaults and what they give back. Any of them can hold `nothing`.
- **`check` and `when`,** covering every option: one left out stops the program from running, with a message naming it and the `when` to add. The most precise `when` wins, whatever order they're written in.
- **The one-line check:** `mood is? Calm: "relaxed" | Busy: "busy" | Angry: "furious"`, covering every option too.
- **`==` and `in`:** `==` is exactly that option; `in` is that option or any inside it.
- **Loops through a state's options:** `loop (Mood m in Mood) { … }`, in the order written.
- **Options as text:** `print(now)` and `"{now}"` show the option's path from its state, like `ActiveGame.Combat`.
- **Every mistake now says how to put it right** (decision 117), including the older ones and the problems that stop a running program.
- **Plain messages** for what comes later: a module's own state (`state: …`), `attach` and values on options, `update`, `enter` and `exit`.
- **Tests:** test programs for each part, programs that stop on purpose (a `check` on `nothing`), and a random test that makes states with options inside options and checks every option goes to the most precise `when`.

## 0.2.0: The basics

The basics of the language, from the rulebook's sections 2 to 6, 9, 11, 12 and part of 13.

- **Variables:** `int`, `bigInt`, `float`, `bool` and `string`, set with `:`. A variable keeps its type; `lock` keeps its value. Any variable can hold `nothing`, and `print` and text show it as `nothing`.
- **Questions:** `is … ? then { }`, `or is … ? then { }` and a last `or { }`.
- **Maths:** `+ - * / %`, with `/` always giving a `float`; `.round()`, `.floor()` and `.ceil()`; `+:` and `-:`. An `int` going past 9,007,199,254,740,991 stops the program with a plain message; a `bigInt` holds whole numbers of any size.
- **Comparing and joining questions:** `== != < > <= >=`, `&&`, `||` and `not`.
- **Text:** joining with `+` (the other side turns into text), values in text (`"{name} has {hp} hp"`), `\{` and `\}` for plain braces, and the text tools `count`, `upper`, `lower`, `contains`, `trim`, `int`, `float`, `decimals` and `padded`.
- **`??`, `either`, and ranges** (`1..6`, `10..0 by -2`, `is hp in 1..5?`).
- **Loops:** `loop { }`, `loop 3 { }`, `loop (hp > 0) { }`, counting, and ranges, with `stop` and `skip`.
- **Methods on their own,** with typed values, the type they give back, `return`, default values and named values. A method can be called above where it's written.
- **Using `nothing`** in maths or comparisons stops the program, naming the variable and the line: `lives is nothing, so 1 can't be taken from it.`
- **Plain messages** for everything not built yet ("`state` isn't ready yet in this version of Veer."), and for words from other languages (`if`, `while`, `null`).
- **Tests:** a test program for each part, programs that stop on purpose while running, and a new random test that builds values from every type and sign.

## 0.1.0: Groundwork

The first version: the `veer` command and the smallest part of the language.

- **The `veer` command:** `veer run <file.vr>` runs a program, `veer check <file.vr>` looks for mistakes without running (`--json` writes them for editors such as Ledger: file, line, column and message), and `veer --version`.
- **Programs run on Luau,** built into `veer` itself, so there's nothing else to install.
- **The language so far:** statements ending with `;`, `--` comments, `end` on a file's last line, and `print( … )` of text and numbers. A `float` always shows its point (`3.0`), with up to 15 digits.
- **Mistakes in plain words,** every one found before running, each with its line; then "Nothing was run."
- **The translator is a Rust library too,** so an engine can use it.
- **Tests:** `cargo test` runs every program in `tests/run` and `tests/mistakes` against what it should give, plus a test that random and broken programs never crash the translator.
- **Checks on GitHub** for every pull request, on Windows and Linux: formatting, clippy and the tests.
