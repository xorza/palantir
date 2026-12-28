# palantir-widgets

The widgets of [palantir](https://github.com/xorza/palantir), an immediate-mode GUI library for
Rust, from `Block` to `Tooltip`.

This crate is an implementation detail of `palantir`, which re-exports by name what an app needs,
and is not meant to be depended on directly. It promises no stability: any release may change any
item, and `palantir` pins the exact version.
