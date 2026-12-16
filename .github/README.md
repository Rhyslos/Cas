# .github

Settings for GitHub.

- `workflows/checks.yml` runs on every pull request and every change to `main`, on Windows and Linux: it checks the code's formatting, runs clippy (Rust's checker for common slips) with every warning counted as a failure, and runs every test.
- `workflows/release.yml` makes a release, but only when started by hand (Actions › Release › Run workflow) or when a version tag such as `v0.9.0` is pushed: it builds Cas for Windows and Linux, tries each build, packs each in a zip with the README and the licence, writes `SHA256SUMS`, and publishes them on GitHub. [RELEASING.md](../RELEASING.md) says how.
