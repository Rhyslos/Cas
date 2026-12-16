# tools/speed

`speed.sh` times the speed programs in `tests/speed` (0.30 to 0.32, decisions 197 to 199). Each program runs several times (`RUNS`, 5 unless given) and the quickest run is kept, since the slower ones were only held up by the computer doing something else. What each run prints is checked against the program's `.out`, so a faster Veer that does something different is caught.

```
cargo build --release
tools/speed/speed.sh                       # times target/release/veer
tools/speed/speed.sh old/veer new/veer     # both, side by side, for a before and after
```

It prints a table in milliseconds, starting Veer included, ready to paste into a pull request. A program's first line may say how it runs, as in `tests/run`: `-- veer run --step 0.016 --frames 600`.

`big.sh` times big programs (0.33, decision 200), written by `tests/native.rs`: about 3,500 and 14,000 lines across many files. For each it times starting, a reload of one changed method and of one whole changed file through `veer run --reload` (the first reload of a session, and the quickest of five after it, each changing `part1.vr` on the disk and putting it back after), and a frame's work. It builds the test that writes them first, so run it from the repository.

```
cargo build --release
tools/speed/big.sh                         # times target/release/veer
tools/speed/big.sh old/veer new/veer       # both, side by side
```

Times change from one computer to another, and from run to run on a busy one, so they're for comparing, not for tests. `tests/speed.rs` guards against slowdowns by counting calls instead.
