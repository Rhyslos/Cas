# How an editor changes a program's code while it runs

`cas run --reload game.cas` runs a program so that an editor can put new code into it while it runs, **keeping its values**: the game goes on from where it was, with its modules, their fields and states, its variables, timers, waiting code and saves, and the new code runs from the next frame. Ledger uses it to change a game while it plays. A host, such as a game engine, can do the same from Rust, without JSON: see [host-api.md](host-api.md). `cas run --debug` can do the same, as well as debug (see [debug-json.md](debug-json.md)).

```
cas run --reload game.cas                  runs game.cas so its code can be changed, in real time
cas run --reload --step 0.016 game.cas     every frame 0.016 seconds long, as with cas run
cas run --debug game.cas                   the debugger, which can reload too
```

The editor and Cas talk as they do for the debugger: over the program's standard input and output, **one JSON message to a line**, and what the program prints comes as an `output` message. The shape is the debugger's, `"format": 1`, given in `ready`; new messages and fields may be added without it changing, so an editor should pass over those it doesn't know.

**It costs little.** A `--reload` run has none of the debugger's marks: the program runs as `cas run` runs it, but for its top of the file's names being kept in a table (so new code can find them) and Cas noting each module as it's made (so a reload can bring each up to date). A game of 2,000 modules with `update` blocks ran about 1% slower than with `cas run`; a tight loop at the top of a file, working on the variables there, about 12% slower, since each of those is found in the table. Code in methods and modules runs as fast as ever. Since 0.33, a reload makes again only the files whose code changed (the first reload of a session makes each once), so new code goes into a big game in a fraction of the time: about 160 ms for a changed method in 14,000 lines, most of it translating the project again. With `--debug`, the debugger's marks cost what they always do.

## How a session goes

1. Cas says `ready` (with `"mode": "reload"`, or `"debug"` for `--debug`), or `mistakes` then `ended` when the program has some.
2. The editor says `start`; Cas says `started`, and the program runs.
3. Whenever the editor wants, it says `reload`. Cas translates the program again at once:
   - **With mistakes,** it says `reloadMistakes`, listing them, and **the game goes on with the code it had**, as if nothing was asked. New code in which a module says `can Hittable` but no longer has every method `Hittable` lists is such a mistake (since 0.18), so a module already made never loses a method something may call on it through the ability.
   - **Without,** the new code goes in **between two frames, never in the middle of one**, and Cas says `reloaded`, saying what happened in plain words.
4. `stop`, or the program ending, ends the session with `ended`, as for the debugger.

With `--reload`, only `start`, `reload` and `stop` work: the debugger's commands (`setBreakpoints`, `pause`, stepping, `values`, `expand`) get an `error` saying to use `--debug`.

## Messages from the editor

| Command | Fields | What it does |
| --- | --- | --- |
| `reload` | `files`, `id` | Translates the program again and puts it in at the next frame boundary. Every file is read from the disk again, except those in `files`: the editor's files not saved yet, each its name and its whole text, `{"command": "reload", "files": {"enemies.cas": "export module Goblin { … }"}}`. A file may be named as Cas shows it, by its full path, or by any path to it. Leave `files` out when every file is saved. Only after `start`. |

## Messages from Cas

| Event | Fields | When |
| --- | --- | --- |
| `reloadMistakes` | `mistakes`, `message`, `id` | The new code has mistakes, each as `cas check --json` gives it, so nothing changed: `message` says so ("The new code has 1 mistake, so the game goes on with the code it had. Put it right, then reload again."). |
| `reloadWaiting` | `message`, `id` | Only with `--debug`, when `reload` comes while the program is paused: the new code is ready, and goes in once the program goes on and the frame it's paused in has ended. |
| `reloaded` | `message`, `changed`, `kept`, `reset`, `dropped`, `id` | The new code is in. `message` says it all in one line ("The new code is in: 2 changed, 1 started again. Everything else kept its value."); each list says what happened to each thing, below. |
| `breakpoints` | | Only with `--debug`: after a reload, each file's breakpoints are put on the new code's lines again (each on the line the editor asked for, or the next with code), and the editor is told where, as for `setBreakpoints`, without an `id`. |

Each item of `changed`, `kept`, `reset` and `dropped` is

```json
{"name": "Goblin.hp", "file": "enemies.cas", "line": 4,
 "message": "`Goblin.hp` is a float now, so the 3 Goblin modules made so far were given its starting value again."}
```

with the thing's name as written, where it's written (in the new code; in the old for what was taken out), and what happened in plain words, for the editor to show.

| List | What's in it |
| --- | --- |
| `changed` | Code that changed (`Goblin.hit`, `update Angry in Goblin`, a method at the top of a file) or is new, and new things: variables, modules, fields, states and their options, data blocks and their values. |
| `kept` | Each variable that kept its value, each module whose modules made so far kept theirs, and starting values that changed but weren't used, since the value was kept. |
| `reset` | Values given their starting value again because their type changed, and values holding an option taken out of a state, which go back to its first option. |
| `dropped` | What was taken out: variables, methods, modules (those made from them are destroyed), fields, states, data blocks and their values. |

## What a reload does

**New code runs from the next frame; values stay.**

| What | What happens |
| --- | --- |
| A module's methods, `update`, `enter` and `exit` blocks, and `init` | Every module already made uses the new code from now on: they're found anew each time they're called. `init` doesn't run again for modules already made. |
| A method at the top of a file | Calls use the new one. Where it's kept as a value (in a variable, a field, an array, or linked to an event), it's swapped for the new one. |
| A variable at the top of a file | Keeps its value. A new one is given its starting value; one whose type changed is given its starting value again; one taken out is gone. Changing only its starting value changes nothing now: it's used when the program starts again. |
| The rest of the top of a file | Doesn't run again: no `print` there runs twice, no module is made twice, no timer is started twice. Only the starting values of new variables (and new single modules) run. |
| A module's fields | Each module made so far keeps its fields' values. A new field is given its starting value; one whose type changed is given its starting value again; one taken out goes. A new starting value is for modules made from now on. |
| A module's static fields | Kept like variables at the top of a file: each keeps its value. A new one is given its starting value; one whose type changed is given its starting value again; one taken out is gone. Each is named with its module in what Cas tells the editor: `Goblin.count`. |
| A module taken out | Each one made from it is destroyed, as `destroy` does: its `exit` blocks run, and its work stops. |
| A module's state | Each keeps its option, `stateTime` and `stateOrigin`. If its option was taken out of the state, it goes back to the state's first option, as a change of state (`exit` and `enter` run). If the module's state is of another state now, or it has a state for the first time, it starts in its starting option, and `stateOrigin` is `nothing`; if it has no state now, it leaves its options. |
| A state's options | Options still there stay the very same option, wherever they're held. A value holding one taken out (a variable, a field, an array's item, a data block's value) holds the state's first option instead; when the whole state was taken out, it holds `nothing`. |
| A data block | Its new shape is used by every data block of it, even those made before. A value added to it is `nothing` in those made before; one whose type changed is `nothing` in them too. |
| `update` blocks | A module that has an `update` now joins the frame loop. |
| Links written in a module | When they change, they're made again for every module made from it. A link taken out stays until it's unlinked or the module is destroyed. Links made at the top of a file aren't made again. |
| Timers, tweens, waiting code (`wait`, `await`, an `async` method under way), `enter` and `exit` blocks under way | **They go on with the code they started with until they finish.** Anything they call is found anew, so they call new code. An `every` timer started before the reload keeps its old block for good, but its calls reach the new code. New ones use the new code. |
| Saves | Untouched. |
| Breakpoints (`--debug`) | Put on the new code's lines again. |

A warning (since 0.36, such as `Json.read` given text that doesn't fit) comes as a `warning` message, as in [debug-json.md](debug-json.md), in a `--reload` session too.

A problem in a new variable's or field's starting value is shown as any problem is (a `problem` message, with `"stopped": false`, as in [debug-json.md](debug-json.md)), and the game goes on (it stops only with `strict;`).

## How it works

The program is translated so that its top of the file's names live in one table the runtime keeps. On `reload`, the whole project is translated again; Cas compares the old program with the new one (each module's fields and their types, each state's options, each variable and its type, each piece of code's text), and tells the runtime what's new, gone or of another type. Between two frames, the new code is loaded into the running program: each module, state and data block's shape is made again in the same table as before, so everything made from it sees the new code at once, and only the new variables' starting values run. The runtime then brings every module made so far up to date and counts what it did, for `reloaded`. `src/reload/` and `src/luau/reload.luau` hold the two sides.
