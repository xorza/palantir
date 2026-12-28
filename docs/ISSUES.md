# Open issues

## Decide

- **Should render's benches go back beside its code?** Some 240 of render's `pub` items are
  `pub` for 14 bench files of `palantir-tests` alone, which need only core and render.
  - **Move them (pick)**, with the bench kit, as `bench.rs` files under `internals`. Cost: criterion
    as an optional dependency of render, which `AGENTS.md` refuses today, and a second bench target.
  - Leave them: every bench stays in one binary, and render's `pub` says less of what the host
    needs.
