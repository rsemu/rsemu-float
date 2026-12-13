# rsemu-float

[![CI](https://github.com/rsemu/rsemu-float/actions/workflows/ci.yml/badge.svg)](https://github.com/rsemu/rsemu-float/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rsemu-float.svg)](https://crates.io/crates/rsemu-float)
[![docs.rs](https://img.shields.io/docsrs/rsemu-float)](https://docs.rs/rsemu-float)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Soft floating point (IEEE 754 binary32/64, x87 extended) for the rsemu emulator's CPU cores.

Part of [rsemu](https://github.com/rsemu/rsemu), a multiplatform emulator in
pure Rust built bottom-up on a generic framework. rsemu is split into one
crate per family (CPU cores, device families, buses, host frontends), each in
its own repository under [github.com/rsemu](https://github.com/rsemu), so a
program can depend on exactly the parts it runs. `rsemu` itself is the CLI and
browser frontend over all of them.

## Using it

```toml
[dependencies]
rsemu-float = "0.2"
```

Pass IEEE 754 bit patterns in `u64` values and select the guest's
floating-point environment. This binary32 addition computes 1 + 2
exactly, so no exception flags are raised.

```rust
use rsemu_float::{B32, Env, Flags, add};

fn main() {
    let (bits, flags) = add::<B32>(0x3f80_0000, 0x4000_0000, Env::RISCV);
    assert_eq!(bits, 0x4040_0000);
    assert_eq!(flags, Flags::NONE);
}
```

Use `B16` or `B64` for the other binary formats. The `x87` module
implements extended precision. Disable default features for `no_std`.

## Developing

Clone [rsemu-dev](https://github.com/rsemu/rsemu-dev) and run these commands
from its root.

```sh
./clone-all.sh
cd crates/rsemu-float
cargo test --all-features
```

The script checks out the crates side by side and writes
`crates/.cargo/config.toml`. Run Cargo inside the crate directory to use
the local dependencies. Each checkout has its own Git history.

See [the project guidelines](https://github.com/rsemu/rsemu/blob/master/CLAUDE.md)
for design rules, source provenance and commit conventions.

## License

MIT. See [LICENSE](LICENSE).
