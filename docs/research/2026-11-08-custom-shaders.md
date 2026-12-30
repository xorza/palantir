# Custom shaders and press ripples elsewhere (2026-11-08)

How other toolkits let an app write a shader, what a GPU API gives one that reads the pixels under
it, and how a press ripple moves: the facts behind `palantir-core`'s `effect` module. Android sources
are AOSP `main` and AndroidX `androidx-main` on this date.

## How other toolkits let an app write a shader

- **SwiftUI** has three modifiers over a Metal function: `colorEffect` gets a position and a color,
  `distortionEffect` returns the position to sample, `layerEffect` samples the view's own pixels
  anywhere. `maxSampleOffset` bounds how far the last two read past the view. A shader keeps no
  state; the app passes the time
  ([VisualEffect](https://onestack.dev/ios-reference/SwiftUICore/VisualEffect),
  [layer effects](https://hackingwithswift.com/quick-start/swiftui/how-to-add-metal-shaders-to-swiftui-views-using-layer-effects)).
- **Android and Compose** (AGSL): `RuntimeShader` returns a premultiplied color for a position, and
  `RenderEffect.createRuntimeShaderEffect` feeds it a render node's pixels by the name of an input
  ([RuntimeShader](https://developer.android.com/reference/android/graphics/RuntimeShader)).
- **Skia** (SkSL): shader, color filter and blender. A uniform is not color-converted unless marked
  `layout(color)`; every shader returns premultiplied color
  ([SkSL](https://skia.org/docs/user/sksl/)).
- **Flutter** compiles shaders at build time. Uniforms are set by index, an unset one is 0, and
  `ImageFilter.shader` runs one as a backdrop filter
  ([fragment shaders](https://docs.flutter.dev/ui/design/graphics/fragment-shaders)).
- **Qt Quick's `ShaderEffect`** takes GLSL compiled offline and maps QML properties to uniforms by
  name. "Shaders … are treated as trusted. Don't load user-provided shaders"
  ([ShaderEffect](https://doc.qt.io/qt-6/qml-qtquick-shadereffect.html)).
- **Godot's `canvas_item` shaders** get built-ins (`TIME`, `UV`, `SCREEN_UV`) and pick the blend by a
  render mode. `TIME` rolls over after an hour, as "large floating-point values are less precise"
  ([canvas_item](https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/canvas_item_shader.html)).
- **Bevy's `UiMaterial`** derives a bind group and names a fragment shader; each material is a draw
  ([example](https://bevy.org/examples/ui-user-interface/ui-material/)).
- **iced's `shader` widget** hands the app the device and the pass
  ([Primitive](https://docs.iced.rs/iced_wgpu/primitive/trait.Primitive.html)).

## Compiling one

- **naga's WGSL parser returns `ParseError`** with a message and a location, before any device sees
  the source ([front/wgsl](https://docs.rs/crate/naga/latest/source/src/front/wgsl/mod.rs)).
- **wgpu's default uncaptured-error handler panics**; a validation error scope catches a failed
  shader module.
- **Building a shader at its first use drove Flutter to Impeller**: the first run of a screen
  stuttered, and warm-up runs moved the work to developers without removing the jank
  ([shader jank](https://docs.flutter.dev/perf/shader)).
- **A shader that runs too long trips a GPU reset** (`2026-10-30-device-loss.md`).

## Reading the destination pixel

- **wgpu 30 has no framebuffer fetch**, and naga no WGSL for it; the drafts are open
  ([wgpu#10148](https://github.com/gfx-rs/wgpu/issues/10148),
  [wgpu#5233](https://github.com/gfx-rs/wgpu/issues/5233)). Dawn has an experimental extension
  ([doc](https://dawn.googlesource.com/dawn/+/main/docs/tint/extensions/chromium_experimental_framebuffer_fetch.md)),
  and Impeller takes fetch as a speed path beside a copy that gives the same pixels.
- **Dual-source blending** (`Features::DUAL_SOURCE_BLENDING`): a fragment writes two outputs, and the
  fixed blend can weigh the destination by the second. With `src·One + dst·Src1` the shader picks the
  destination's weight per channel: `1 − α` is source-over, `1` is add, the color with a zero first
  output is multiply, and `1 − c` with `c` first is screen. Every blend linear in the destination
  needs one pipeline.
- **Who offers it**: wgpu-hal 30.0.1 sets it on Vulkan from `dualSrcBlend`, on Metal from MSL 1.2 and
  the device, on GL from `GL_EXT_blend_func_extended` or `GL_ARB_blend_func_extended`. Checked:
  lavapipe, which CI runs, an NVIDIA laptop GPU, Mesa's V3D (`v3dv_device.c`) and an Apple laptop.

## Press ripples

- **Material's flat ripple** (Compose): the radius grows from `0.3 × max(w, h)` to the half diagonal
  plus 10 dp in 225 ms, FastOutSlowIn, while its center moves from the touch to the node's center;
  alpha rises in 75 ms and falls in 150 ms after the release, once the rise ended
  ([RippleAnimation.kt](https://android.googlesource.com/platform/frameworks/support/+/refs/heads/androidx-main/compose/material/material-ripple/src/commonMain/kotlin/androidx/compose/material/ripple/RippleAnimation.kt)).
- **Android 12's sparkle ripple**: one shader draws a soft disc, a ring of `0.05 × radius` at its
  front and sparkles of thresholded noise; it enters in 450 ms and leaves in 375, at most 10 at once
  ([RippleShader.java](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/graphics/java/android/graphics/drawable/RippleShader.java),
  [RippleDrawable.java](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/graphics/java/android/graphics/drawable/RippleDrawable.java)).
- **Apple's WWDC24 `Ripple`**: a sine of time, delayed by distance over speed, under an exponential
  decay. It is a function of time alone, with no state
  ([Design+Code](https://designcode.io/swiftui-handbook-ripple-visual-effect)).

## Paint past a node's edge

- **CSS ink overflow** is what a box paints outside its border box, and changes no layout
  ([CSS Overflow 3](https://drafts.csswg.org/css-overflow/)).
- **An unbounded Android ripple** draws on the nearest parent with a background and is clipped by it
  ([RippleDrawable](https://developer.android.com/reference/android/graphics/drawable/RippleDrawable)).

## Motion and power

- **WCAG 2.3.3**: motion from interaction can be disabled unless it is essential. Guides advise a
  fade in its place and warn that no animation at all breaks a spinner
  ([Understanding 2.3.3](https://w3c.github.io/wcag/understanding/animation-from-interactions)).
- **WinUI's acrylic** falls back to a plain color in Battery Saver
  ([acrylic](https://learn.microsoft.com/windows/apps/design/style/acrylic)).
