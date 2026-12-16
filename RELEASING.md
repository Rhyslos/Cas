# Making a release

A release is a version of Cas anyone can download, ready to run: a zip for Windows and a zip for Linux, published on [Cas's releases page](https://github.com/Rhyslos/Cas/releases). Ledger installs Cas from there too. Nothing is released on its own: someone starts it, once Cas has been tried by hand.

## Before

1. **The version is in two places, both changed in the pull request for it:** `Cargo.toml` (`version = "0.9.0"`) and a section of `CHANGELOG.md` saying what's new. `cas --version` takes its version from `Cargo.toml`, so it always says what the release is called.
2. That pull request is merged into `main`, and its checks passed.

## Making it

Either:

- **By hand:** on GitHub, open **Actions**, pick **Release** on the left, press **Run workflow**, leave the branch as `main`, write the version (`0.9.0`) and press the green button. The release's tag (`v0.9.0`) is made for you.
- **Or with a tag:** push a tag named `v` and the version (`git tag v0.9.0`, then `git push origin v0.9.0`). Pushing the tag starts the release.

## What it does

1. Checks the version given is the one in `Cargo.toml`. If not, it stops and says so, before building anything.
2. Builds Cas for Windows and for Linux, both 64-bit, in release mode (the fast build).
3. Tries each build: `cas --version` must say the release's version, and a one-line program must run.
4. Packs each in a zip with the README and the licence: `cas-0.9.0-windows-x64.zip` (holding `cas.exe`) and `cas-0.9.0-linux-x64.zip` (holding `cas`).
5. Writes `SHA256SUMS`: each zip's checksum, a long number worked out from every byte of it, so a download can be checked to have arrived whole.
6. Publishes the two zips and `SHA256SUMS` as the release `v0.9.0`, named "Cas 0.9.0". A version below 1.0 (or with a test label, like `1.0.0-beta.1`) is marked as a **pre-release**.

It takes about ten minutes. If any step fails, nothing is published.

## If something goes wrong

- **"Cargo.toml says …":** the version given and the one in `Cargo.toml` differ. Release the version `Cargo.toml` has, or change it in a pull request first.
- **"Release v0.9.0 is out already":** a release is never replaced, since people may have downloaded it. Give the fix a new version (`0.9.1`) and release that. (If a release really must go, delete it and its tag on GitHub first, by hand.)
- **A build or its try fails:** the message in the step that failed says what happened. Fix it in a pull request, then start the release again.
