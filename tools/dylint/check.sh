#!/bin/sh
# Everything the code is held to: formatting, Clippy, tests, anti-slopr's rules, and korsai's.
# The window tests are held to it too, but run by themselves: `cargo windows`.
# `--fix` fixes what anti-slopr can.
PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
cd "$(dirname "$0")/../.." || exit 1

cargo fmt --check &&
  cargo clippy --quiet --workspace --all-targets --target-dir target/lint -- -Dwarnings &&
  cargo clippy --quiet --features driver --test windows --target-dir target/lint -- -Dwarnings &&
  cargo test --quiet || exit 1

# The rules need a compiler a little older than GPUI wants: the two features it lacks are switched on for all crates.
RUSTUP_TOOLCHAIN=nightly-2026-08-20 \
  RUSTFLAGS="-Zcrate-attr=feature(trim_prefix_suffix,drop_guard)" \
  DYLINT_RUSTFLAGS="-Dwarnings -Aunused-features" \
  cargo dylint --quiet --path tools/dylint/anti-slopr --no-deps ${1:+--fix} -- --workspace --all-targets --features driver ${1:+--allow-dirty --allow-staged} || exit 1

korsai check . --profile slop
