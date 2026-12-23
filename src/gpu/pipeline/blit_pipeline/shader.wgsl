// Presents the retained backbuffer onto a target that cannot be copied into.
//
// A GLES swapchain image is the default framebuffer and offers `RENDER_ATTACHMENT` alone, so
// `copy_texture_to_texture` is unavailable. Drawing a full-screen quad reaches the same pixels
// and keeps damage-limited painting working there.
//
// One oversized triangle covers the viewport with no seam down a diagonal, and its corners come
// from the vertex index, so there is no vertex buffer.

@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // (0,0), (2,0), (0,2) land at (-1,-1), (3,-1), (-1,3) in clip space, covering the square.
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@group(0) @binding(0) var texture: texture_2d<f32>;

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    // `textureLoad`, not `textureSample`: this stands in for a copy, and the group-0 sampler is
    // linear, which would mix a fraction of each neighbor into every pixel next to an edge.
    // The fragment position is the texel index, as source and destination are the same size.
    return textureLoad(texture, vec2<i32>(pos.xy), 0);
}
