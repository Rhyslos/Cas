# How an editor debugs a Cas program

`cas run --debug game.cas` runs a program while an editor watches it and steers it: it can pause the program at a line (a breakpoint), look at the values there, and go on a line at a time. Ledger uses it for its debugger. A host, such as a game engine, can do the same from Rust, without JSON: see [host-api.md](host-api.md). The editor and Cas talk over the program's standard input and output, **one JSON message to a line**.

```
cas run --debug game.cas                   runs game.cas for a debugger, in real time
cas run --debug --step 0.016 game.cas      every frame 0.016 seconds long, as with cas run
cas run --debug --frames 600 game.cas      at most 600 frames
```

`--debug` may go anywhere after `run`, and `--step` and `--frames` work as they do for `cas run`.

**The debugger can change the program's code while it runs, too,** keeping its values: the `reload` command, described in [reload-json.md](reload-json.md), with `cas run --reload`, which does only that, without the debugger's marks.

**Standard output carries only Cas's messages.** What the program prints comes as an `output` message too, so an editor never has to tell the program's own text from Cas's. Nothing is written to the error output (unless the command itself can't be carried out: no such file, which ends with 2, as `cas run` does).

The shape is versioned by `"format"`, given in the first message. **It's 1 now, and it only goes up when something is taken away or changes meaning.** New messages and new fields may be added at any time without it changing, so an editor should pass over messages and fields it doesn't know.

## How a session goes

1. Cas reads and checks the program, then says `ready`. If the program has mistakes, it says `mistakes`, then `ended`, and nothing runs.
2. The editor sets its breakpoints (`setBreakpoints`, once for each file that has some), then says `start`. Cas says `started`, and the program runs.
3. When the program stops at a breakpoint, after a step, when the editor asked it to pause, or when a problem is about to stop a piece of code, Cas says `paused`, with the call stack. The editor may now ask for `values`, and `expand` a value to see what's inside it. Values hold still while the program is paused.
4. The editor says `continue`, `stepOver`, `stepInto` or `stepOut`, and Cas says `continued`. Breakpoints can be changed at any time, and `pause` asked for at any time while it runs.
5. When the program ends, or the editor says `stop`, Cas says `ended`, and the command ends.

If the editor closes Cas's standard input, the program is stopped, as if it had said `stop`.

## Lines and files

Lines are counted from 1, and every line is the line of the Cas file, as written. A frame's `file`, and a breakpoint's, is the file's name as Cas shows it in messages (the `files` of `ready`): the file given to `cas run`, then the files it imports, by their path from where `cas` was started. When the editor names a file, it may use that name, or its full path, or any path to the same file.

## Messages from the editor

Each is a JSON object with a `"command"`. Any message may carry an `"id"` (any JSON value), which Cas gives back in its answer, so an editor can match answers to questions.

| Command | Fields | What it does |
| --- | --- | --- |
| `setBreakpoints` | `file`, `lines` | Sets a file's breakpoints, all at once: `{"command": "setBreakpoints", "file": "hero.cas", "lines": [12, 30]}`. An empty list clears them. Works before `start`, while running, and while paused. Answered with `breakpoints`. |
| `start` | | Starts the program. Only once, after `ready`. |
| `pause` | | Pauses the program on the next line it runs. If no line runs in the frame (the game is only waiting, say for a timer), it pauses between frames, with no call stack. Sent before `start`, it pauses on the program's first line. |
| `continue` | | Goes on from a pause. |
| `stepOver` | | Goes on to the next line of the same piece of code, without stopping inside the methods it calls. At the end of a method, it stops on the next line after the call. |
| `stepInto` | | Goes on to the next line run, wherever it is: inside a method being called, a block made on the spot, or anywhere. |
| `stepOut` | | Goes on until the method running now has ended, and stops on the next line after it. |
| `values` | `frame` | The values seen from a frame of the call stack (counted from 0, the one running now), as `values`. `"frame": null` (or no `frame`) gives only the names at the top of every file, which is all there is when paused between frames. Only while paused. |
| `expand` | `ref`, `from`, `count` | What's inside a value (see below), as `values`. `from` is where to start (0 unless given), `count` how many (100 unless given, 1000 at most). Only while paused. |
| `reload` | `files` | Puts new code into the program while it runs, at the next frame boundary (while paused, once it goes on and its frame ends). See [reload-json.md](reload-json.md). |
| `stop` | | Stops the program wherever it is. Cas says `ended` with `"stopped": true`. |

## Messages from Cas

Each is a JSON object with an `"event"`.

| Event | Fields | When |
| --- | --- | --- |
| `ready` | `format`, `cas`, `mode`, `files` | First, once the program is read: the shape's version (1), Cas's version, `"debug"` (or `"reload"` for `cas run --reload`), and every file of the program, the one given first. |
| `mistakes` | `mistakes` | The program has mistakes, so nothing runs. Each is exactly as `cas check --json` gives it. `ended` follows. |
| `breakpoints` | `file`, `casFile`, `lines` | The answer to `setBreakpoints`: `file` as the editor gave it, `casFile` as Cas names it (`null` if the program has no such file), and for each line asked for, `{"line": 2, "at": 4}`: where the breakpoint went. A line with no code on it (a blank line, a comment, a method's first line) puts the breakpoint on the next line below it that has code; `"at": null` when there's none. |
| `started` | | The program has started. |
| `output` | `text` | The program printed `text` (each `print` ends with a new line). |
| `paused` | `reason`, `file`, `line`, `frames`, `message` | The program has paused at `file` and `line`. `reason` is `breakpoint`, `step`, `pause` or `problem`. `message` is there only for a problem: the message that will be shown when it goes on. `frames` is the call stack (below). Between frames, `file` and `line` are `null` and `frames` is empty. |
| `values` | `frame` or `ref`, … | The answer to `values` or `expand` (below). |
| `continued` | | The program goes on after a pause. |
| `waiting` | `file`, `line` | While stepping over or out: the code being stepped is waiting (`await`, `wait`), so the game runs on until it goes on, and then pauses as the step said. Given once for each step. `file` and `line` are where the step started. |
| `problem` | `file`, `line`, `message`, `stopped` | A problem was shown, as `cas run` shows it (`line` is `null` when it isn't known). `stopped` says whether it stopped the whole program: `false` when only the piece of code it happened in stopped and the game carries on (without `strict;`), `true` when the whole program stopped (with `strict;`, or when it couldn't start); such a problem comes just before `ended`. |
| `warning` | `file`, `line`, `message` | (since 0.36) A warning was shown: something went wrong that stopped no code, such as `Json.read` given text that doesn't fit, which gives `nothing`. `message` is what `cas run` shows after `Warning: `, without those words: `` {"event": "warning", "file": "main.cas", "line": 12, "message": "Json.read gave nothing: `price` should be a whole number (int), but the text has \"ten\". Check the text, or ask `is item != nothing?` before using it."} ``. A warning never pauses the program and doesn't count as a problem in `ended`'s `code`. An editor that doesn't know this event passes over it, as with any new one; the format stays 1. |
| `reloadMistakes`, `reloadWaiting`, `reloaded` | | Answers to `reload`: see [reload-json.md](reload-json.md). |
| `error` | `message`, `id` | The editor's message couldn't be followed: it wasn't JSON, the command isn't known, or it can't be done now (`values` while running, say). The message says why in plain words. Nothing else changes. |
| `ended` | `code`, `stopped` | The program has ended. `code` is what `cas` ends with: 0 when all went well, 1 when there were mistakes or problems. `stopped` is `true` when the editor stopped it. |

### The call stack

```json
{"event": "paused", "reason": "breakpoint", "file": "enemies.cas", "line": 4,
 "frames": [
   {"id": 0, "name": "Goblin.hit", "kind": "method", "module": "Goblin", "file": "enemies.cas", "line": 4},
   {"id": 1, "name": "the top of the file", "kind": "top", "module": null, "file": "main.cas", "line": 3}
 ]}
```

The frame running now comes first, then what called it, and so on. Each is a piece of Cas code:

| `kind` | `name`, for example |
| --- | --- |
| `method` | `hit` (a method at the top of a file), `Goblin.hit` (a module's) |
| `update`, `enter`, `exit` | `update in Goblin`, `update Angry in Goblin`, `enter Awake.Alert in Guard` |
| `init` | `init in Goblin` |
| `block` | `a block made on the spot in Goblin.hit` |
| `after`, `every` | `` `after`'s block in the top of the file `` |
| `top` | `the top of the file` |

`module` is the module the code is written in, or `null`. Names are always Cas's: never Luau's, and never the inside names Cas gives two files' names that clash.

The call stack is that of the code running now. Waiting code (an `async` method, an `enter` block, the top of the file) runs as a piece of its own, so the stack of an `async` method starts at that method: what started it isn't on it.

### Values

```json
{"event": "values", "frame": 0, "scopes": [
  {"name": "variables", "values": [{"name": "damage", "type": "int", "value": "3"}]},
  {"name": "this", "values": [
    {"name": "state", "type": "Mood", "value": "Calm"},
    {"name": "stateTime", "type": "float", "value": "2.5"},
    {"name": "stateOrigin", "type": "nothing", "value": "nothing"},
    {"name": "hp", "type": "int", "value": "10"}]},
  {"name": "top", "values": [
    {"name": "g", "type": "Goblin", "value": "Goblin { state: Calm, hp: 10 }", "ref": 2, "count": 4},
    {"name": "scores", "type": "Array(int)", "value": "[3, 8, 12, 7, 1, 0, 4, 9, 2, 6, …]", "ref": 3, "count": 100000}]}
]}
```

| Scope | What it holds |
| --- | --- |
| `variables` | The frame's variables made so far (a variable written further down isn't made yet), and the method's values; for a block made on the spot, also the variables it sees around it. |
| `this` | Only in a module's code: the module whose code is running, the one Cas code calls `self` (the scope's name stays `this`, as it was before 0.21): its state, `stateTime` and `stateOrigin` (when it has a state of its own), then its fields, those it gets with `like` first. |
| `top` | The names made at the top of the frame's file: its variables and single modules, then the static fields of the modules written in it, each named with its module (`Goblin.count`). |

Each value:

| Field | What it holds |
| --- | --- |
| `name` | Its name: a variable's or field's, an array's key (`0`, `"sword"`, `Mood.Calm`), or a grid square's place (`[3, 4]`). |
| `type` | Its type as Cas writes it: `int`, `float`, `string`, `Array(int)`, `Goblin`, `Mood`, `nothing`. |
| `value` | It as text, as `print` shows it, with text in quotes: `"Grub"`, `1.5`, `Calm`, `Goblin { state: Calm, hp: 10 }`. Kept short: an array shows its first 10 items then `…`, and what's two deep inside shows as `{ … }` or `[…]`, so a huge value never takes long. |
| `ref` | Only when something is inside it (a module's fields, a data block's values, an array's items, a grid's squares): the number to give `expand`. |
| `count` | Only for those: how many things are inside it. |

`expand` gives a page of what's inside:

```json
{"event": "values", "ref": 3, "from": 99990, "total": 100000, "values": [
  {"name": "99990", "type": "int", "value": "5"}, …]}
```

`total` is how many there are in all, so an editor can ask for the next page with `from`. **Numbers given by `ref` last only while the program stays paused:** after it goes on, ask for `values` again.

Expressions can't be worked out while paused yet (an editor's "watch" or "evaluate"): only values that are already there can be looked at.

## Stepping and waiting code

Stepping keeps to the piece of code it started in, counted by its call, so a method calling itself steps the right call.

- **Over** stops on the next line of the same call. When the call ends, it stops on the next line at its level or above: in its caller, or, for an `update` or a timer's block that nobody called, the next one at that level (the next `update`, perhaps a frame later).
- **Out** stops once the call has ended, in the same way.
- **Into** stops on the next line run, anywhere.

**Waiting code:** stepping over an `await` or a `wait` lets the game go on, frame by frame, other code running as usual, until the code being stepped goes on; then it pauses on its next line. Cas says `waiting` meanwhile, so the editor can show that the program is running. If the code being stepped ends instead, the next line run anywhere pauses. A breakpoint reached meanwhile pauses there, and the step is over.

## Problems

When a problem is about to stop a piece of code (a value is `nothing` where it can't be, say), the program pauses first, with `"reason": "problem"` and the message, so the variables can be looked at just as they were. When it goes on, the problem is shown as usual (`problem`), and only that piece of code stops, unless the program has `strict;`. A problem a `try` catches doesn't pause the program, since it doesn't stop anything.

**Warnings** (since 0.36) never pause the program: they stop nothing. Each comes as a `warning` message, once for each line and message, at most ten different ones for a line (then one saying no more from it are shown).

## How quick it is

A program written for the debugger has a mark before each statement, so it runs slower: about 1.5 times as long as `cas run` for code that does a lot of small steps, with no breakpoints set. A breakpoint costs nothing until it's reached. `cas run` without `--debug` is exactly as before: the marks are only written for the debugger, and the debugger's side of the runtime is only loaded for it.
