# palantir-render

The renderer of [palantir](https://github.com/xorza/palantir), an immediate-mode GUI library for
Rust: a recorded frame encoded, composed and drawn with [wgpu](https://wgpu.rs).

This crate is an implementation detail of `palantir`, which re-exports by name what an app needs,
and is not meant to be depended on directly. It promises no stability: any release may change any
item, and `palantir` pins the exact version.
