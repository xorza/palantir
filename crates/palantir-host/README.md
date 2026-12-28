# palantir-host

The hosts of [palantir](https://github.com/xorza/palantir), an immediate-mode GUI library for Rust:
the [winit](https://docs.rs/winit) window, the offscreen target, and the harness that plays input
into either.

This crate is an implementation detail of `palantir`, which re-exports by name what an app needs,
and is not meant to be depended on directly. It promises no stability: any release may change any
item, and `palantir` pins the exact version.
