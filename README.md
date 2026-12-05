# ChronoGrid

ChronoGrid is a keyboard-driven terminal monitor for scheduled background jobs on Linux, macOS, and Windows.

## Run from source

```sh
cargo run -- --demo
cargo run
```

`--demo` displays sample schedules and never executes their commands. Normal mode reads schedules available to the current user.

## Keys

- `j` / `Down`: select next job
- `k` / `Up`: select previous job
- `Enter`: load selected job details
- `PageUp` / `PageDown`: scroll inspector
- `r`: open manual-run confirmation
- `R`: reload schedules
- `q` / `Esc`: exit

Manual runs require confirmation. Cron commands run under the current user. Systemd, launchd, and Task Scheduler use the job's configured account; your current user must have permission to request the run. ChronoGrid does not elevate privileges.

Run requests execute in a background worker. The status reports whether the scheduler accepted the request, not whether the job completed. ChronoGrid does not stop jobs when you exit. Cron manual runs use `sh -c` with your current environment, not the cron daemon's environment or special `%` processing.

## Timeline coverage

The matrix shows local hours `00` through `23`. A collision means two jobs share an hour, not necessarily the same minute or overlapping runtimes. Press `R` to refresh after schedules or the date change.

- **Linux cron:** reads the current user's five-field crontab, including Unix weekday numbering and day-of-month/day-of-week OR semantics. Macros such as `@reboot` and separate system crontab files are not included.
- **Linux systemd:** reads both system and user timers. Daily fixed local calendar times can fill the whole day. Other calendars and monotonic timers mark only a confirmed next run today; remaining hours are unknown.
- **macOS:** reads `~/Library/LaunchAgents` and `/Library/LaunchAgents`. Calendar entries respect date fields. `StartInterval` has no wall-clock anchor in a plist, so its hours remain unknown rather than being guessed.
- **Windows:** reads Task Scheduler's verbose CSV. Only an unambiguous next-run date today marks an hour. Other recurring triggers and ambiguous localized dates remain unknown. Legacy non-UTF-8 console encodings may display replacement characters.

An empty cell is not proof that a job cannot run. Permissions, unavailable commands, and incomplete schedule evidence can limit the scan. Use `Enter` to inspect details; use a wider terminal for the five-column jobs table.

## npm distribution

After release binaries and packages are published:

```sh
npm install -g chronogrid
chronogrid --demo
```

The npm launcher requires Node.js 18 or newer and selects a published binary for Linux x64/arm64, macOS x64/arm64, or Windows x64. Rust is only needed to build from source. Keep npm optional dependencies enabled; the launcher has no download/install script.

Release Linux binaries use glibc, not Alpine/musl. The workflow builds x64 on Ubuntu 22.04 and ARM64 on Ubuntu 24.04; older systems may need a source build.

### Test a local Linux x64 npm package before publication

```sh
cargo build --locked --release
mkdir -p npm/platforms/linux-x64/bin dist
cp target/release/chronogrid npm/platforms/linux-x64/bin/chronogrid
(cd npm/platforms/linux-x64 && npm pack --pack-destination ../../../dist)
(cd npm && npm pack --pack-destination ../dist)
npm install -g --offline --ignore-scripts --omit=optional --prefix "$PWD/.local-test" \
  ./dist/chronogrid-linux-x64-0.1.0.tgz ./dist/chronogrid-0.1.0.tgz
./.local-test/bin/chronogrid --demo
```

This local test installs the platform package explicitly because no registry release exists yet. The `--prefix` directory keeps it separate from your usual global npm packages. Remove `--omit=optional` for a normal registry install after publication.

## Validation and release

```sh
cargo fmt --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
(cd npm && npm test)
```

CI runs native Rust checks on Linux, macOS, and Windows. The release workflow tests and builds all five binaries, packs the six npm packages, and attaches them with SHA-256 checksums to a GitHub Release. Versions in Cargo, npm manifests, and any `v<version>` trigger tag must match. A main-branch push or manual dispatch also runs the release workflow; bump the version before a new release because existing assets are not overwritten.

Repository: https://github.com/haikal004-B/ChronoGrid

The build workflow uses GitHub's temporary token only to upload release assets. No npm token is stored in GitHub. To publish, download the six tarballs, verify `SHA256SUMS`, then run `npm publish <tarball> --access public --registry=https://registry.npmjs.org` from an authorized npm account. Publish all five platform packages first and the launcher last. Builds and tests do not publish anything to the npm registry.
