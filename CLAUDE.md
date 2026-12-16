# Notes for Claude sessions

This repository designs Cas, a new language (called "Lust 3" before it had a name, and Veer until version 0.35), with the project lead (Rhyslos), who isn't a programmer. Read README.md, RULEBOOK.md, DECISIONS.md and OPEN.md before any work.

## The ground rule: back to basics

- **Only what RULEBOOK.md says is part of the language.** When the project lead says a feature "is the same as in Lust 2", that means its basic syntax only, never Lust 2's smaller rules around it. Everything else from Lust 2 is dropped unless the project lead brings it back.
- Lust 2 (github.com/Rhyslos/Lust, its LUST.md) is a reference to look things up in, not a source of rules. Never copy a rule across without asking.
- **The project lead decides; Claude fills gaps.** A gap that needs filling goes into OPEN.md as a question with a recommendation, and to the project lead as a question to click, one per choice. Nothing goes into RULEBOOK.md until it's answered.
- **No rule because another language has it.** Every rule must earn its place by what it does for this language: states first, plain and readable, nothing surprising.
- **Mistakes are Cas's best feature, as they were Lust's.** Every error message says what's wrong in plain words, names the line and the thing, and shows how to write it right, with a short example where it helps. A message that only says what's wrong, without a way forward, isn't finished.
- **Be honest.** When an idea of the project lead's is weak, say so first and say why, before anything good about it.

## Direction (2026-12-01)

- **Cas is a slightly matured Lust:** the same spirit and feel, tidier and shorter where that helps.
- Games first. Apps come later through an **app SDK**: a library adding UI and screen drawing on top of Cas, never new language features for apps (decision 116).
- A scripting language for now; a compiled version may come once the language holds still.

## Working

- Every decision gets a line in DECISIONS.md (date, decision, reason) in the same change that puts it in RULEBOOK.md, and its question leaves OPEN.md.
- One change per pull request, never straight to `main`. Merge it yourself once it's ready.
- **Every Cas change gets its Ledger change too, without asking** (the project lead, 2026-12-10): once a Cas version is released, update Ledger for it (colours, suggestions, hover, the Cas guide) in its own Ledger pull request, and merge it when its checks pass.
- Plain words in everything, for someone who isn't a programmer.
- **The README stays small and simple** (the project lead, 2026-12-16): what Cas is, a short example, getting it, the main commands and links. No version history there: that goes in CHANGELOG.md, and command details in docs/commands.md.
- Commits end with the session's attribution lines.
