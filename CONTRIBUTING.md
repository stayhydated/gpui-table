# Working on gpui-table

Run commands from the workspace root. Rustup uses the compiler, rustfmt and
Clippy pinned in [rust-toolchain.toml](rust-toolchain.toml). Check the active
compiler with `rustc --version`. Only the GPUI Wasm demo uses nightly, selected
by `cargo xtask build gpui-demo`.

Cargo resolves the whole workspace, including
the pinned Git dependency in [Cargo.toml](Cargo.toml), even for a single crate.
An offline build needs those sources in the Cargo cache.

## First check

```sh
cargo test -p gpui-table-core --no-default-features --locked
```

This exercises the pure filter and ordering logic without building the GUI.
Bare `cargo test` selects the Storybook package by default. Use `-p` to select
a crate or `cargo test --workspace --all-features --locked` for the full suite.
If you have `just`, run `just --list` to explore the [recipes](justfile).

For GPUI builds on Linux, check the
[CI package list](.github/actions/install-linux-deps/action.yml). If a build
script reports a missing `.pc` file, check `pkg-config --modversion NAME`
with the library name from the error and install its development package.

## Focused checks

- For built-in filters, run
  `cargo test -p gpui-table-component -p gpui-table-runtime --all-features --locked`.
- For derived MCP queries, run
  `cargo test -p gpui-table --test mcp_query --all-features --locked`.
  The test target is disabled without both `mcp` and `rust_decimal`.
- For derive diagnostics, run both commands below. The feature sets select
  different fixtures. Compare any new trybuild output in `crates/gpui-table/wip`
  with the intended error and source span before updating a `.stderr` file.

```sh
cargo test -p gpui-table --test ui_compile_fail --locked
cargo test -p gpui-table --test ui_compile_fail --all-features --locked
```

See [AGENTS.md](AGENTS.md) for crate ownership and additional checks, and
[the examples](examples/README.md) for runnable applications.
