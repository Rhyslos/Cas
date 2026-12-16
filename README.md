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

## Getting Cas

**The easy way:** [Ledger](https://github.com/Rhyslos/Ledger), the code editor, installs Cas for you (Settings › Cas › Install Cas) and keeps it up to date.

**By hand:** download the zip for your computer from [Cas's releases](https://github.com/Rhyslos/Cas/releases) (`cas-…-windows-x64.zip` or `cas-…-linux-x64.zip`), unpack it anywhere, and run `cas` from that folder. Each release has a `SHA256SUMS` file to check the download arrived whole.

## Using it

```
cas run main.cas       runs a game
cas check main.cas     looks for mistakes, without running
cas test tests         runs the tests in a folder
cas format main.cas    lays out the code in the standard way
cas --version          shows which version of Cas you have
```

Everything else, such as fixed frame steps, the debugger, changing code while a game runs, and the JSON editors read, is in [docs/commands.md](docs/commands.md).

## Learning Cas

- **The Cas guide in Ledger** (Ctrl+Shift+P, then "Docs: Cas language guide") teaches the language from a first program upwards, with a working example for every part.
- **[RULEBOOK.md](RULEBOOK.md)** is the whole language, the one source of truth.
- **[CHANGELOG.md](CHANGELOG.md)** says what each version added.

## For engines and contributors

- **Engines** run Cas from Rust: see [docs/host-api.md](docs/host-api.md) and [docs/commands.md](docs/commands.md).
- **Building Cas** needs [Rust](https://rustup.rs) and a C++ compiler: `cargo build --release` makes `target/release/cas`, and `cargo test` runs every test. How the code fits together is in [src/README.md](src/README.md), and the tests in [tests/README.md](tests/README.md).
- **Decisions and open questions** are in [DECISIONS.md](DECISIONS.md) and [OPEN.md](OPEN.md), and how a release is made in [RELEASING.md](RELEASING.md).

## Licence

Cas is open source under the [MIT licence](LICENSE): anyone may use, change, share and sell it.

**Games and programs made with Cas belong to whoever made them,** under any licence they like, paid or free, open or closed.
