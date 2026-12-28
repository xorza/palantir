// Every pipeline's device has dual-source blending (`DeviceRequirements::FEATURES`), which a
// backdrop's effect stage writes through; an enable stands before every declaration.
enable dual_source_blending;

// Shared WGSL prelude. `ShaderBody::specialize` concatenates it ahead of every shader in this
// backend, so everything here has to compile in front of every one of them: nothing may declare a
// binding, which is the one thing they disagree about.

// Unit-quad corners in triangle-strip order, indexed by `vertex_index`.
const CORNERS = array<vec2<f32>, 4>(
    vec2<f32>(0.0, 0.0),
    vec2<f32>(1.0, 0.0),
    vec2<f32>(0.0, 1.0),
    vec2<f32>(1.0, 1.0),
);

// Straight alpha in, premultiplied out: the contract every fragment entry point in this backend
// writes under, as the blend state is `PREMULTIPLIED_ALPHA_BLENDING`.
fn premultiply(rgb: vec3<f32>, alpha: f32) -> vec4<f32> {
    return vec4<f32>(rgb * alpha, alpha);
}
