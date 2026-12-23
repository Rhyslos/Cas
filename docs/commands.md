# Using Cas

How to run, check, test and lay out Cas programs from the command line, and how to use Cas from Rust. The README has the short version.

## The `cas` command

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

**Warnings** (since 0.36) are shown the same way, with `Warning:` after the line (`hero.cas, line 12: Warning: Json.read gave nothing: …`), but they stop nothing, even with `strict;`, and a `try` doesn't catch them: something went wrong that the program can carry on from, like `Json.read` given text that doesn't fit (RULEBOOK section 15). Each is shown once for each line and message, and at most ten different ones for a line, then a note that no more from it are shown. They don't change what `cas` ends with. `cas test` shows a test's warnings under what it printed, and they don't fail it.

`cas format` lays out each file in Cas's one standard layout, taken from the rulebook's examples: 4 spaces for each block (and 4 more for a statement carried on to the next line), `{` at the end of the line it belongs to, `} or {` and `} error (…) {` together, each `when` of a `check` and its `or =>` on a line of their own, one statement per line, **every block with something inside opened onto lines of its own** (since 0.21.1: `is hp < 5? then { print("Low"); }` becomes `is hp < 5? then {`, then `    print("Low");` on the next line, then `}` on a line of its own; a block made on the spot, `fs.add(() { print(i); });`, and a timer, `Timer t: every 0.5 { … };`, open the same way, ending `});` and `};`), a space before every `{`, a space after `:`, `,`, `?` and `;` and around signs (`a + b`, `x == 1`, `=>`, `|`), none inside brackets, around `.` and `..` or after a `-` in front of a value (`-1`), an empty block as `{ }` on its line, a data block's values (`{ speed: 0, clip: "idle" }`, `new Dog { name: "Bo" }`) and `[ … ]` lists kept on their line, no spaces at line ends, never two blank lines in a row, and a new line after `end`. An `attach`'s values, one option to a line, are lined up in columns as the rulebook writes them. **Comments stay exactly where they were,** on their line, with the spaces before them; text stays exactly as written; long lines are left long. It only ever changes spaces and line breaks, never what the program does, and checks that by reading the result again: a file with mistakes that stop it being read is left as it is, with its mistakes listed. `--check` changes nothing and lists the files that would change (ending with 1 if any would); `--stdin` reads code from standard input and writes it laid out to standard output, or, when it has mistakes, writes them to the error output, nothing else, and ends with 1, so an editor keeps the text as it was.

`cas info` writes, as JSON, what every name in a program is, for editors: every name defined, with its kind, type, place and where it can be seen; every use of a name, pointing at its definition; what can follow the `.` after each module, data block and state; Cas's ready-made tools by type; and the program's mistakes, since it works even while there are some. [editor-json.md](editor-json.md) describes it. With `--stdin`, the file's text comes from standard input, what's in the editor before it's saved.

**In a game an engine runs** (since 0.41), such as one made in Cascade Engine, the engine leaves its library in a hidden folder, `.cas-host`, and `cas check`, `cas info` and `cas test` use it, so the engine's own names and fields are known. `cas run` can't run such a game: play it in the engine. [host-api.md](host-api.md#the-cas-command-in-a-hosts-project) describes the folder.

`cas run --debug` runs a program for an editor's debugger: the editor sets breakpoints and starts it, and Cas pauses it at a breakpoint, after a step, when asked, or when a problem is about to stop a piece of code, telling the editor the call stack; the editor asks for the values there, and says go on, step over, into or out, or stop. Everything goes over standard input and output, one JSON message to a line, and what the program prints comes as a message too. [debug-json.md](debug-json.md) describes it. Only the debugger's runs have the marks that make this possible, so `cas run` is as fast as ever; a debugger's run takes about 1.5 times as long.

`cas run --reload` runs a program so an editor can change its code while it runs, keeping its values; the debugger takes the same `reload` message. The editor says `reload` (with the text of any files not saved yet), and Cas translates the program again: with mistakes, the game goes on with the code it had; otherwise the new code goes in between two frames. Modules already made use the new code from the next frame and keep their fields and state; new fields and variables get their starting values; the top of the file doesn't run again; code already under way (a timer's block, a `wait`) finishes with the code it started with, calling the new. Cas tells the editor what changed, was kept, started again or was taken out, in plain words. [reload-json.md](reload-json.md) describes it. A `--reload` run has no debugger's marks, so code in methods and modules runs as fast as with `cas run`; only variables at the top of a file are a little slower to reach (a tight loop there about 12%).

`cas` ends with 0 when all went well (warnings included), 1 when the program has mistakes, showed or stopped with a problem, a test failed, or `cas format` found a file with mistakes (or, with `--check`, a file that would change), and 2 when the command itself couldn't be carried out (no such file, or a misspelt command).

## Using Cas from Rust

**For engines:** the translator is also a Rust library. Without its default `run` feature (`cas = { …, default-features = false }`) it needs nothing but Rust's own library: `cas::translate` turns a program into Luau, which the engine runs with its own Luau after `cas::luau::RUNTIME`. Running the program runs its top of the file; then the engine calls the runtime's `V.frame(delta)` once for every frame it draws, the same step `cas run` takes, and `V.status()` says whether anything is left to happen. With the `run` feature, `cas::run::Game` does this from Rust: `Game::start`, then `game.frame(delta)` each frame, and `game.take_problems()` for the problems shown while the game carried on (a program without `strict;`), and the warnings (since 0.36: each a `Stop::Problem` whose message starts `Warning: `, which `stop.is_warning()` asks). The runtime takes a third value, a function told of each such problem, and a fourth, `chance`, the engine's own random numbers (a table with `float()` and `seed(n)`), so a game plays the same every run without Cas touching the computer's clock; `V.status()` gives `"quit"` once the program has run `quit;`. **A host** (section 18) translates with `cas::project::translate_hosted`, giving a `Host`: its library (a file read through `Files`, even when nothing imports it) and the fields every module gets, each typed by a module in that library (`("entity", "Entity")`). Before running the program it may set `V.hosted`, its own versions of its library's methods, by module and method; `V.attach("Walker", { entity = … })` then puts a new module of that template on one of its things, its fields given before its `init` runs (see `src/luau/host.luau`). A program of several files is translated with `cas::project::translate`, given its files through `cas::project::Files` (from memory with `InMemory`, or the disk with `Disk`), and comes as pieces of Luau run in turn (see `src/luau/mod.rs`); `Game::start_translated` runs them. The runtime is given a store for `Save` as its second value (read, write, has and delete, by a save's name), so an engine can keep saves wherever it likes. **Since 0.19, `cas::host::Hosted` does all of this for a host from Rust,** on the host's own Luau and frame loop, and also reloads and debugs the program while it runs and reads and writes modules' fields by name: see [host-api.md](host-api.md). **Since 0.20.2,** a host gives starting values from Rust with `Hosted::attach_with`, makes Cas's values in its own Luau with the stable helpers (`V.vector2`, `V.vector3`, `V.rotation`, `V.colour`, `V.web_colour`, `V.option`), and gets `cas info` for a program run inside it with `cas::info::gather_hosted`. **Since 0.37,** a host answers its library's `async` methods later, from work done on its own threads (`Hosted::later`, `finish`, `take_cancelled`). **A host uses Luau through `cas::mlua`** (mlua 0.12 since 0.20.1), never a `mlua` of its own in its Cargo.toml: one program can hold only one copy of Luau. It also sets `LUAU_CXXFLAGS = "-DNDEBUG"` in its own `.cargo/config.toml`, as Cas does, so Luau runs at full speed.
