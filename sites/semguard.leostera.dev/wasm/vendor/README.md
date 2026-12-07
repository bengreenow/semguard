The playground alone uses this copy of the Datafox 0.9.0 crate (MIT).
Upstream archive SHA-256: `aa751e73517f8c2dc48239c8c6c2fdded8692a97fcefb9fdb89f799efe14b91a`.
Its source differs only in `src/dense.rs`: the deferred bit budget is
capped at `usize::MAX` if 2^36 cannot be represented. The published
constant does not compile on wasm32. Native builds still use crates.io.
Remove this directory and the playground manifest patch when the upstream
crate builds on wasm32 without it.
