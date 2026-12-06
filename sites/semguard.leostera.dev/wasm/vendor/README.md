The playground alone uses this copy of the Datafox 0.6.0 crate (MIT).
Upstream archive SHA-256: `2dc8a6758c53a59d99f82930d5581d531d739c455c1b44afe19db6d790b4646f`.
Its source differs only in `src/dense.rs`: the deferred bit budget is
capped at `usize::MAX` if 2^36 cannot be represented. The published
constant does not compile on wasm32. Native builds still use crates.io.
Remove this directory and the playground manifest patch when the upstream
crate builds on wasm32 without it.
