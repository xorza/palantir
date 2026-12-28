use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
use crate::gpu::pipeline::test_internals::SHADERS;
use crate::gpu::resource::shader_body::{PRELUDE, ShaderBody, ShaderConstant, specialize_source};
use palantir_core::parts::AA_HALF_WIDTH;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

#[test]
fn specialization_replaces_every_typed_marker() {
    let result = specialize_source(
        "const A: u32 = /*{A}*/; const B: f32 = /*{B}*/;",
        &[
            ShaderConstant::uint("A", 7),
            ShaderConstant::float("B", 0.5),
        ],
    );
    let prelude = PRELUDE
        .concat()
        .replace("/*{AA_HALF_WIDTH}*/", &format!("{AA_HALF_WIDTH:?}"));
    assert_eq!(
        result,
        format!("{prelude}const A: u32 = 7u; const B: f32 = 0.5;"),
    );
}

#[test]
#[should_panic(expected = "must occur exactly once")]
fn specialization_rejects_missing_marker() {
    specialize_source("const A: u32 = 1u;", &[ShaderConstant::uint("A", 7)]);
}

/// Every WGSL file of the backend is a body, an include or the prelude of [`SHADERS`], so no shader
/// skips the tests that walk the list.
#[test]
fn every_shader_file_is_walked() {
    let walked: HashSet<&str> = SHADERS
        .iter()
        .flat_map(|body| body.includes.iter().copied().chain([body.wgsl]))
        .chain(PRELUDE)
        .collect();
    let mut dirs = vec![PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/gpu"
    ))];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|ext| ext == "wgsl") {
                let source = fs::read_to_string(&path).unwrap();
                assert!(
                    walked.contains(source.as_str()),
                    "{} is in no shader of `SHADERS`",
                    path.display(),
                );
            }
        }
    }
}

/// Every constant Rust substitutes must be read by its shader; an unread pin means the shader
/// hard-codes the value and the two drift on renumbering. Unpin rather than exempt.
#[test]
fn every_pinned_shader_constant_is_read() {
    for body in SHADERS {
        body.parse();
    }
    // A body is one shader: a constant one of its files pins, another may read.
    let sources = SHADERS
        .iter()
        .map(|body| {
            let source: String = body.includes.iter().copied().chain([body.wgsl]).collect();
            (body.label, source)
        })
        .chain([("prelude", PRELUDE.concat())]);
    for (file, source) in sources {
        let source = source.as_str();
        let code = strip_comments(source);
        assert_eq!(
            source.lines().filter_map(pinned_const_name).count(),
            source.matches("/*{").count(),
            "{file}: a marker sits where the const-name scan does not see it",
        );
        for name in source.lines().filter_map(pinned_const_name) {
            let uses = code
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .filter(|word| *word == name)
                .count();
            assert!(
                uses > 1,
                "{file}: `{name}` is substituted from Rust and never read. Either the \
                 shader hard-codes the value it was given, or nothing should pin it.",
            );
        }
    }
}

/// `fs` must not reach the blurred-corner integral (`fs_shadow` does, `fs_shadow_tables` only the
/// tabled form): reachable code costs registers (56 VGPRs and 50 KB vs 40 and 4 KB on RDNA2).
#[test]
fn only_the_shadow_entries_reach_the_blur_integral() {
    let module = QuadPipeline::SHADER.parse();
    let reaches = |entry: &str| reachable_functions(&module, entry);
    for heavy in [
        "blurred_box_coverage",
        "blurred_corner",
        "arc_half",
        "cutout_box_coverage",
        "corner_cutout",
        "shadow_coverage",
    ] {
        assert!(!reaches("fs").contains(heavy), "`fs` reaches `{heavy}`");
        assert!(
            !reaches("fs_shadow_tables").contains(heavy),
            "`fs_shadow_tables` reaches `{heavy}`"
        );
        assert!(
            reaches("fs_shadow").contains(heavy),
            "`fs_shadow` lost `{heavy}`"
        );
    }
    for tabled in [
        "tabled_coverage",
        "tabled_cutout",
        "cutout_lookup",
        "tables_edge_cdf",
        "filter_cdf_series",
        "filter_cdf_difference",
    ] {
        assert!(!reaches("fs").contains(tabled), "`fs` reaches `{tabled}`");
        assert!(
            reaches("fs_shadow_tables").contains(tabled),
            "`fs_shadow_tables` lost `{tabled}`"
        );
    }
    assert!(
        reaches("fs").contains("palantir_sdf_rounded_rect"),
        "the call scan finds nothing"
    );
}

/// The functions entry point `entry` of `module` calls, directly or through others, as naga's
/// call statements name them.
fn reachable_functions(module: &naga::Module, entry: &str) -> HashSet<String> {
    let entry = module
        .entry_points
        .iter()
        .find(|point| point.name == entry)
        .unwrap_or_else(|| panic!("no entry point `{entry}`"));
    let mut seen = HashSet::new();
    let mut stack = vec![&entry.function.body];
    while let Some(block) = stack.pop() {
        for statement in block {
            match statement {
                naga::Statement::Call { function, .. } => {
                    let called = &module.functions[*function];
                    let name = called.name.clone().expect("a named function");
                    if seen.insert(name) {
                        stack.push(&called.body);
                    }
                }
                naga::Statement::Block(inner) => stack.push(inner),
                naga::Statement::If { accept, reject, .. } => stack.extend([accept, reject]),
                naga::Statement::Switch { cases, .. } => {
                    stack.extend(cases.iter().map(|case| &case.body));
                }
                naga::Statement::Loop {
                    body, continuing, ..
                } => stack.extend([body, continuing]),
                _ => {}
            }
        }
    }
    seen
}

fn pinned_const_name(line: &str) -> Option<&str> {
    if !line.contains("/*{") {
        return None;
    }
    let declared = line.trim_start().strip_prefix("const ")?;
    Some(declared.split(':').next()?.trim())
}

/// `source` without comments, so prose and `/*{MARKER}*/` are not counted as uses.
fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let mut code = line.split("//").next().unwrap_or("");
        while let Some(start) = code.find("/*") {
            let Some(len) = code[start..].find("*/") else {
                break;
            };
            out.push_str(&code[..start]);
            code = &code[start + len + 2..];
        }
        out.push_str(code);
        out.push('\n');
    }
    out
}

const COMPOSITE_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 3>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<vec4<f32>>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_composite(q[0].x, q[0].z, q[1], q[2], q[0].y);
}
";

/// A box's fill and border weigh by area, `(o − i) · band + i · F`, on the GPU, each value
/// hand-computed. The antialiasing half-width is 0.5, so an edge at `d` covers `0.5 − d`, clamped:
/// at `d = 0` and a border 0.5 wide, `o = 0.5` and `i = 0`; at `d = −0.25`, `o = 0.75` and
/// `i = 0.25`. With the fill `F = (0.2, 0.4, 0.6) · 0.5`, premultiplied `(0.1, 0.2, 0.3, 0.5)`, and
/// the border `B = (1, 0, 0) · 0.5`, the band shows `B + F · (1 − 0.5) = (0.55, 0.1, 0.15, 0.75)`:
/// `0.5 · band` at `d = 0`, `0.5 · band + 0.25 · F` at `d = −0.25`.
///
/// An opaque blue fill under an opaque white border reads its coverage: 0.5 at `d = 0`, and 0.75
/// at `d = −0.25`, `0.5` of border and `0.25` of fill. A translucent border shows the fill in its
/// band: the first case, not the border alone, `0.5 · B = (0.25, 0, 0, 0.25)`, with what is behind
/// showing through. With no border the fill takes `o`; 2 px inside the box shows its fill, and
/// 2 px out nothing.
///
/// Those are 10 px deep. A box as thin as the filter counts its far edge too: 0.25 px deep in all,
/// 0.125 to its middle, its center pixel covers `0.625 + 0.625 − 1 = 0.25` of the fill. In the
/// middle of a 3 px box, 1.5 deep, a border 1.5 wide leaves no fill, `0.5 + 0.5 − 1`, and one 1.25
/// wide the half pixel between its inner edges, `0.75 + 0.75 − 1`; one wider than the box is all
/// border. Within 1e-6, the rounding of the f32 products.
#[test]
fn a_boxs_fill_and_border_weigh_by_area() {
    let fill = [0.2, 0.4, 0.6, 0.5];
    let border = [1.0, 0.0, 0.0, 0.5];
    let (blue, white) = ([0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0]);
    let deep = 10.0;
    // `(d, border width, inradius)`, the fill, the border, and the premultiplied result.
    let cases = [
        ([0.0, 0.5, deep], fill, border, [0.275, 0.05, 0.075, 0.375]),
        ([-0.25, 0.5, deep], fill, border, [0.3, 0.1, 0.15, 0.5]),
        ([0.0, 0.5, deep], blue, white, [0.5, 0.5, 0.5, 0.5]),
        ([-0.25, 0.5, deep], blue, white, [0.5, 0.5, 0.75, 0.75]),
        ([0.0, 0.0, deep], fill, border, [0.05, 0.1, 0.15, 0.25]),
        ([-2.0, 0.5, deep], fill, border, [0.1, 0.2, 0.3, 0.5]),
        ([2.0, 0.5, deep], fill, border, [0.0; 4]),
        ([-2.0, 0.0, deep], fill, border, [0.1, 0.2, 0.3, 0.5]),
        ([-0.125, 0.0, 0.125], blue, white, [0.0, 0.0, 0.25, 0.25]),
        ([-1.5, 1.5, 1.5], blue, white, [1.0, 1.0, 1.0, 1.0]),
        ([-1.5, 1.25, 1.5], blue, white, [0.5, 0.5, 1.0, 1.0]),
        ([-1.5, 4.0, 1.5], blue, white, [1.0, 1.0, 1.0, 1.0]),
    ];
    let shader = ShaderBody {
        label: "palantir.composite",
        wgsl: "",
        includes: &[],
        constants: &[],
    };
    let inputs: Vec<[[f32; 4]; 3]> = cases
        .iter()
        .map(|&([d, width, inradius], fill, border, _)| [[d, width, inradius, 0.0], fill, border])
        .collect();
    let got: Vec<[f32; 4]> = shader.probe(COMPOSITE_PROBE, &inputs);
    for ((at, fill, border, want), got) in cases.iter().zip(got) {
        assert!(
            got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-6),
            "d {}, border width {}, inradius {}, fill {fill:?}, border {border:?}: {got:?} against {want:?}",
            at[0],
            at[1],
            at[2],
        );
    }
}
