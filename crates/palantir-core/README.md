# palantir-core

The core of [palantir](https://github.com/xorza/palantir), an immediate-mode GUI library for Rust:
what an app describes its UI with, what a widget is built from, and the passes over it, from the
record to the damage.

This crate is an implementation detail of `palantir`, which re-exports by name what an app needs,
and is not meant to be depended on directly. It promises no stability: any release may change any
item, and `palantir` pins the exact version.

The bundled Inter and JetBrains Mono faces under `assets/fonts` are licensed under the SIL Open Font
License 1.1; the license texts sit beside them.
