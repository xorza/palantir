#![expect(
    clippy::disallowed_types,
    reason = "the tests and benches of the crates' own `gpu` and `device` name wgpu as those do"
)]

#[cfg(test)]
mod gpu;
