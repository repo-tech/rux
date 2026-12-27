# Contributing

Use Rust's safe APIs unless platform FFI is unavoidable. Keep unsafe code isolated
and document every safety invariant.

Run before submitting:

```powershell
cargo fmt --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

