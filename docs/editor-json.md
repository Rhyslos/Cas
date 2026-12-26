# What `cas info` writes, for editors

`cas info hero.cas` writes, as JSON, what every name in a program is: where each name is defined, every place it's used, what can follow a `.`, and Cas's ready-made tools. Editors such as Ledger use it to jump to a definition, show a value's type when the mouse rests on it, rename a name everywhere, and suggest what can come after `goblin.` or `scores.`.

```
cas info hero.cas                  what every name in hero.cas, and the files it imports, is
cas info --stdin hero.cas          the same, with hero.cas's text given on standard input
```

With `--stdin`, the text of the file comes from standard input: what's in the editor, even before it's saved. The files it imports are read from the disk, from the same project folder `cas check` would use. `--json` may be written too, as with `cas check`; it changes nothing.

In a game an engine runs, the engine's library and the fields it gives every module are known too (since 0.41), from [the folder it leaves there](host-api.md#the-cas-command-in-a-hosts-project): the library's file is among `files`, as `.cas-host/game.cas`.

It works even when the program has mistakes: it gives everything it could work out, and lists the mistakes in the same JSON. It always ends with 0, unless the command itself couldn't be carried out (no such file: 2).

## Its shape

The shape is versioned by `"format"`. **It's 1 now, and it only goes up when something is taken away or changes meaning.** New fields may be added at any time without it changing, so an editor should pass over fields it doesn't know.

```json
{
  "format": 1,
  "cas": "0.14.0",
  "file": "hero.cas",
  "files": ["hero.cas", "enemies.cas"],
  "definitions": [ … ],
  "uses": [ … ],
  "links": [ … ],
  "mistakes": [ … ],
  "tools": [ … ],
  "words": { … }
}
```

| Field | What it holds |
| --- | --- |
| `format` | The shape's version: 1. |
| `cas` | The version of Cas that wrote it. |
| `file` | The file given, as it was written. |
| `files` | Every file of the program: the one given first, then each file it imports (and the files those import), by its path from the project folder. Every `file` below is one of these. |
| `definitions` | Every name defined, in the order they're found (see below). |
| `uses` | Every place a name is used, in the order they're written, each pointing at its definition. |
| `links` | Every `link` and `unlink` written in the program, in the order they're written (since 0.20.4; see below). |
| `mistakes` | The program's mistakes and hints, exactly as `cas check --json` gives them. |
| `tools` | Cas's ready-made tools, by the type they're used on. The same for every program. |
| `words` | Cas's own words (since 0.20): `"kept"`, which can never be names, and `"inPlace"`, which have a job in only one place and are names everywhere else (`first`, `error`, `from` …). The same for every program. See below. |

Lines and columns are counted from 1, and a column counts letters, not bytes, as everywhere in Cas.

### A definition

```json
{"id": 9, "name": "hp", "kind": "field", "type": "int", "file": "hero.cas", "line": 5, "column": 13,
 "endColumn": 15, "visible": {"file": "hero.cas", "from": 3, "to": 13}, "inside": 8,
 "exported": false, "locked": false}
```

| Field | What it holds |
| --- | --- |
| `id` | Its number, which uses point at. It's its place in `definitions`, and only lasts for this run of `cas info`. |
| `name` | The name, as written. |
| `kind` | What it is: `variable` (made with a type, in a block or at the top of a file, a loop's own variables and a `try`'s message among them), `parameter` (a method's value, an event's value, or a value of a block made on the spot), `field`, `method`, `event`, `module`, `assembly`, `ability`, `state`, `option` (one of a state's options), `data` (a data block) or `value` (one of a data block's values). |
| `type` | Its type as Cas writes it: `int`, `Array(Goblin)`, `method int(int a, int b)` (with `async` in front for an `async` method), `event(int damage)`, the state's name for an option (`Mood`), and the kind itself for a module (`module`), an assembly, an ability, a state and a data block. A `variable` holding a method has the method's type. |
| `file`, `line`, `column`, `endColumn` | Where its name is written: `endColumn` is the column just after it. |
| `visible` | Where it can be used by its name alone: a file, and the lines `from` and `to`. For a name made at the top of a file, the whole file (and other files that import it, when it's exported); for a module's field, method or event, the module's lines; for a method's values, the method's lines; for a variable made in a block, from its line to the block's end. A field or method is still used from anywhere with a `.` (`goblin.hp`). |
| `inside` | The `id` of what it belongs to: a field's, method's or event's module (or an ability's method's ability), a method's or event's value's method or event, an option's state, a data block's value's data block. `null` for the rest. |
| `exported` | Whether another file can import it. |
| `locked` | Whether it's made with `lock`, so it can't be given a new value. |
| `path` | Only for an option: its path from its state, as `when` and `update` write it (`Awake.Alert`). |
| `about` | Only when there's a comment right above its line (since 0.41): what it says, without the `--`. Lines of comment under one another are one, with line breaks between them; a comment after code on its line isn't counted. When a line defines several names, it's given to the first (a method, not its values). |
| `private` | Only for a module's field or method written `private`, and then always `true`: only the module's own code (and modules built on it with `like`) can use it. |
| `static` | Only for a module's field or method written `static`, and then always `true`: it belongs to the module, used with its name (`Goblin.count`). |
| `single` | Only for a module written `single module`, and then always `true`: it's one of a kind, used by its name. |
| `can` | Only for a module, assembly or ability that has abilities (since 0.18): for a module, every ability it has, named after `can` by it or by a module it's built on with `like`, with the abilities those build on (`["Burnable", "Hittable"]`); for an ability, the abilities it builds on. Left out when there are none. |
| `members` | Only for a module, assembly, ability, data block or state: what can follow its `.` (see below). |
| `range`, `tip`, `group` | Only for a module's field with hints for a Properties panel (since 0.20), each only when it's written: see below. |
| `start` | Only for a module's field and a variable at the top of a file (since 0.19): its starting value, when it's written out plainly, for a Properties panel to show; `null` when it's worked out from other values (`lives * 2`, `new Sword`, text with values in it, an array), and for an assembly's part. See below. |

### Starting values

A field's or top-level variable's `start` is `{"kind": …, "value": …}`, the kind going by the type it's written with:

| `kind` | `value` | Written in Cas |
| --- | --- | --- |
| `int` | a whole number | `int lives: 3;`, `int down: -4;` |
| `bigInt` | its digits, as text, since JSON numbers can't hold them all | `bigInt gold: 12345678901234567890;` |
| `float` | a number, always with its point | `float speed: 2;` gives `2.0` |
| `bool` | `true` or `false` | |
| `string` | the text | `string name: "Grub";` (text with values in it, like `"hi {name}"`, is worked out: `null`) |
| `nothing` | `null` | `Goblin friend: nothing;` |
| `Vector2`, `Vector3`, `Rotation` | a list of numbers (a rotation's in degrees) | `Vector3 at: [1, 2.5, -3];` |
| `Colour` | `[r, g, b, a]`, each from 0 to 1, a web code turned into these | `Colour sky: "#87ceeb";`, `Colour red: [1, 0, 0];` (see-through 1 when left out) |
| `option` | the option's path, with its state in `"state"` | `Mood mood: Mood.Angry;` (or `Mood mood: Angry;`) gives `{"kind": "option", "state": "Mood", "value": "Angry"}` |

```json
{"id": 12, "name": "speed", "kind": "field", "type": "float", …, "start": {"kind": "float", "value": 1.5}}
```

### Hints for a Properties panel

Since 0.20, a field written with hints (`float speed: 5 (0..10, "How fast it walks");`, under `group "Movement";`) has them beside its `start`, each only when it's there:

| Field | What it holds |
| --- | --- |
| `range` | `[low, high]`, the range its number should stay in: whole numbers for an `int` (`[0, 3]`), numbers with their point for a `float` (`[0.0, 10.0]`), and the digits as text for a `bigInt` (`["0", "99999999999999999999"]`). Cas never keeps a value inside it: it's for a slider. |
| `tip` | What the field is for, in a few words, to show beside it. |
| `group` | The heading it's under: the `group "…";` above it in its module. |

```json
{"id": 12, "name": "speed", "kind": "field", "type": "float", …, "start": {"kind": "float", "value": 5.0}, "range": [0.0, 10.0], "tip": "How fast it walks", "group": "Movement"}
```

A private field can have hints too; Cas gives a hint that a Properties panel doesn't show it.

### Blueprints

A `Blueprint` (since 0.20, called `Kind` until 0.24) is a module's name as a value. Its type is written `Blueprint` or `Blueprint(Component)` (before 0.24, `Kind` and `Kind(Component)`). A method's value `Blueprint K` is a `parameter` with that type, and inside the method (and in its head) `K` is a type: a variable `K found` has the type `K`, a method `method K get(Blueprint(Component) K)` has the type `method K(Blueprint(Component) K)`, and every place `K` is written as a type is a use pointing at that parameter, so renaming `K` renames them all.

### Words

```json
"words": {"kept": ["int", "bigInt", …, "Blueprint", …], "inPlace": ["from", "by", "over", "ease", "then", "when", "error", "all", "first", "strict", "can", "group", "has"]}
```

A word in `kept` can never be a name. A word in `inPlace` has a job in only one place (decision 165) and is a name everywhere else, so an editor colours it as Cas's word only where it does its job, and lets a name be renamed to it.

### Members: what can follow a `.`

```json
"members": [
  {"name": "hp", "kind": "field", "type": "int", "definition": 9, "from": "Hero"},
  {"name": "cast", "kind": "method", "type": "method()", "definition": 12, "from": "Wizard"},
  {"name": "state", "kind": "kept", "type": "Mood", "definition": null, "from": "Wizard"}
]
```

- **A module's members** are its fields, methods and events, then those it gets through `like` (unless it has its own of the same name), each with `from`, the module it's written in. A private or static one has `"private": true` or `"static": true` too, as its definition does: an editor can leave private ones out of suggestions outside the module, and suggest only static ones after a template's own name (`Goblin.`). A module with a state of its own also has `state`, `stateTime` and `stateOrigin`, of kind `kept`, which Cas keeps for it: they have no definition (`null`).
- **A field given a new starting value written short** (since 0.23: `cost: 7;` in `module LichKing like Card`, decision 176) has no definition of its own: its name is a use of the field's definition (in `Card`), so renaming that renames it too, and going to its definition goes to `Card`. Instead, the module's member for that field, and the members of modules built on it, carry what it has there: `"start"` (as a definition's `start`), `"startIn"` (the module giving that starting value, the nearest one up the chain) and its hints, `"range"`, `"tip"` and `"group"`, which are kept from the field unless the short field writes its own. A Properties panel showing a LichKing uses these in place of the definition's:

```json
{"name": "cost", "kind": "field", "type": "int", "definition": 1, "from": "Card", "start": {"kind": "int", "value": 7}, "startIn": "LichKing", "range": [0, 10], "tip": "What it costs", "group": "Numbers"}
```

- **An ability's members** are its methods, then those of the abilities it builds on (unless it lists one of the same name itself), each with `from`, the ability it's written in. Through a value whose type is an ability, only these can follow its `.`.
- **A data block's members** are its values.
- **A state's members** are its options, every one, by its path: `Calm`, `Awake`, `Awake.Alert`.

To suggest what follows `goblin.`, an editor finds the use under `goblin`, its definition's `type` (`Goblin`), the definition named `Goblin`, and its `members`; for `scores.`, whose type is `Array(int)`, it offers the `tools` whose `type` is `Array`.

### A use

```json
{"file": "hero.cas", "line": 16, "column": 9, "length": 2, "definition": 9}
```

`length` is how many letters the name is, and `definition` the `id` of what it means. Every use of a name a program defines is listed: variables and values read or given a value, methods called or kept as values, fields and methods after a `.`, a call's named values (`hit(damage: 2)`), fields given with `new` (`new Goblin { hp: 3 }`, and `new k { hp: 3 }` with a blueprint, pointing at the fields of the module the blueprint names), fields given a new starting value written short (`cost: 7;`), a data block's values in braces (`{ speed: 9 }`), options in `when`, `update`, `enter`, `exit`, one-line checks and `attach`, options written without their state's name (`mood: Awake.Wary;`, each part a use of its option, 0.27), modules, abilities, data blocks and states named in types (`Array(Goblin)`, `Hittable h`), abilities named after `can`, events in `send` and `link`, names in values inside text (`"{goblin.hp}"`), and names in `import` (a use of the definition in the other file).

**Renaming** a name means changing its definition's name and every use pointing at it: Cas's own tests do this for every name in every test program, all at once, and check that each program still does exactly the same. A use of an exported name in a file that imports it is listed only when that file is part of the program `cas info` was given: to rename across a whole project, give it `main.cas`, which (usually) imports every file.

Names Cas makes itself are never listed as definitions or uses: its words (`self` among them, since 0.21: a field or method after `self.` is a use of it, as after any module's `.`, so renaming `hp` renames `self.hp`; `self` itself never is, so renaming the module leaves it alone), the ready-made tools, `state`, `stateTime` and `stateOrigin`, and a host's fields. (A host asking with `cas::info::gather_hosted` gets its library's names, which are written in its library's file, among the definitions; docs/host-api.md.) Nor are the names written in a method's type to explain it (`n` in `method int(int n) triple: …`), which are only labels.

### A link

Every `link` and `unlink` written anywhere: at the top of a file, in a module, and inside methods (since 0.20.4), for an editor that lists the links each thing is part of:

```json
{"kind": "link", "event": "Landed", "from": "host", "fromName": "entity", "sender": "Entity", "method": "landed", "receiver": "Walker", "module": "Walker", "file": "main.cas", "line": 12, "column": 5}
```

| Field | What it holds |
| --- | --- |
| `kind` | `"link"` or `"unlink"`. |
| `event` | The event's name. |
| `from` | Where the event is from: `"self"` (the module's own event), `"host"` (one of the host's fields, such as `entity`), `"field"` (one of the module's fields, such as `door`), `"part"` (one of its parts), `"game"` (a game-wide event), `"variable"` (a variable, such as `front` at the top of a file), `"single"` (a single module, by its name), `"value"` (anything else written, such as `doors[0]`), or `"unknown"`. |
| `fromName` | The name it's from, as written (`"entity"`, `"door"`, `"doors[0]"`), or `null` for `"self"`, `"game"` and `"unknown"`. |
| `sender` | The type of the one sending, as the checker knows it (`"Entity"`), or `null` for a game-wide event. |
| `method` | The method it goes to, by its name. |
| `receiver` | The type of the module whose method it is, or `null` for a method at the top of a file. |
| `module` | The module it's written in, or `null` at the top of a file. |
| `file`, `line`, `column` | Where `link` (or `unlink`) is written. |

A link the checker couldn't place (its event or method isn't there, or the one sending is unknown) says `"unknown"` for `from`, `sender` and `receiver`, never a guess; its `event` and `method` are as written.

### A mistake

Exactly as `cas check --json` writes each one:

```json
{"kind": "mistake", "file": "hero.cas", "line": 8, "column": 14, "message": "Cas doesn't know `nope`. …"}
```

`kind` is `"mistake"`, or `"hint"` for something that might be wrong but doesn't stop the program from running.

### A tool

```json
{"type": "Array", "name": "find", "signature": "method Array(T) find(method bool(T item) rule)",
 "help": "a new list of the items the rule says yes to", "box": false}
```

| Field | What it holds |
| --- | --- |
| `type` | What it's used on: `int`, `float`, `string`, `Array` (any array), `Grid`, `Vector2`, `Vector3`, `Rotation`, `Colour`, `Timer`, `Cooldown`, `Task`, `Tween`, `Spring`, `Random` (a game's own generator, `Random dice: 42;`), `State` (any state's name, since 0.45: `Item.from(name)`, and since 0.47 `Item.from(place)`), or one of the tool boxes `Maths`, `Random`, `Save`, `Json` (since 0.36), `Ease`, `Vector2`, `Vector3`, `Rotation`, `Grid` and `Colour`. `Random` is both: its entries with `"box": true` are `Random.int( … )`'s, the others a generator's own, `dice.int( … )`. |
| `name` | Its name. |
| `signature` | How it's written, as a method's head: `T` stands for an array's or grid's items' type, `V` for the vector's own type. A ready-made value (`Maths.pi`, `Vector3.up`, `at.x`) is written as its type and name. |
| `help` | What it gives, in a few words. |
| `box` | `true` when it's used on the tool box by its name (`Maths.sqrt(16)`, `Vector3.up`, `Grid.filled(…)`), `false` when it's used on a value (`scores.find(…)`). |

## How quick it is

For a program of about 5,000 lines, `cas info` takes about 25 milliseconds (reading, checking and writing the JSON), and a few for a file of a few hundred lines, so an editor can ask again after every pause in typing.
