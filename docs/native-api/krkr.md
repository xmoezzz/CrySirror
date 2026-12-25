# KiriKiri / TJS2 / KAG developer reference

[All engines](README.md)

Mode: `adopt`.

## ABI and host contract

TJS2 bytecode, registered native APIs, KAG parser control tags and KAG/native
class methods have separate namespaces. TJS2 uses register operands and typed
values; property instruction families preserve direct/indexed/property forms.
Native API identity includes the registration receiver. Game-defined TJS
functions, KAG macros and computed property names are open namespaces rather
than a finite builtin syscall catalogue.

| Native area | CrySirror service / implementation | Return / completion |
| --- | --- | --- |
| TJS2 opcodes, values and property calls | `crysirror-tjs2` | Native registers, calls, exceptions and execution budgets. |
| KAG tags, macros, branches and extension loops | `crysirror-kag` / native KAG classes | Script continuation, parameters and current labels remain native. |
| Layers, images, transitions and draw plug-ins | Shared Image/Canvas/Layer/Vector services | Resource/capture completion before native acknowledgement. |
| Font, text, ruby and message UI | Shared Text and retained UI | KAG/native class layout policy stays separate from generic layout. |
| `System.confirm(message, caption?)` | Shared modal message dialog | Suspends the calling TJS frame. Yes returns `1`. No or Escape returns `0`. The initial focus is No. |
| `Rect()` / `Rect(existing)` / `Rect(left, top, right, bottom)` | TJS-owned signed edge value | `width` and `height` derive from edges. The right and bottom edges are exclusive for point tests. `clip` and `union` change the receiver only when the resulting area is positive. `nativeArray` requires native pointer interop. |
| `Layer.piledCopy` | Shared Canvas subtree capture | A composed copy runs pending paint callbacks in tree order and waits for their image jobs before freezing the scene. `ltPsScreen` uses the retained renderer's alpha-preserving screen blend. |
| `Layer.modulate(hue, saturation, luminance)` (`layerExImage.dll`) | Shared byte-domain HSL image effect | The effect updates RGB in the current drawing clip in main-image coordinates and preserves alpha. With a full drawing clip it affects the whole image. The TJS call resumes after the shared image result is available. |
| `Layer.clipAlphaRect` | Shared image processing / Canvas | The operation can suspend its paint callback. The presenter keeps the previous complete picture through the current paint pass, including later callbacks that prepare related layers. |
| `AlphaMovie.showNextImage` | Shared immutable media frame / Canvas | A layer or snapshot retains the selected picture after the movie advances or releases its decoder. |
| Sound buffers / movie layers | Shared Audio/Media | Native buffer/layer state, callbacks and waits. |
| XP3, plug-in facades and structured saves | Scoped resources, Storage and Documents | Declared native facades; original DLL code is not executed. |

The [storage plug-ins](../../crates/crysirror-krkr/src/storage_plugins.rs) use the
current client's mounts. The file information plug-in stores virtual times and
DOS flags in a separate cache, keyed by mount and path. It never changes ROM
contents or grants write permission. The folder picker suspends the caller
until confirmation or cancellation. A successful choice updates `params.name`.
Structured text files are encoded before the atomic write.

[Layer recording](../../crates/crysirror-krkr/src/draw_plugin/record.rs) keeps
the view separate from retained geometry. The [shared EMF+ codec](../../crates/crysirror-image/src/vector_record/emf/mod.rs)
embeds textures and preserves vector commands. The image worker replays a
loaded record before the layer replaces its previous recording.
The original DLL returns false even after a successful load. The static
`Motion.doAlphaMaskOperation` callback reproduces the parameter error in
[the k2 reconstruction](https://github.com/2468785842/krkr2/blob/7149e207a12209430f5d44ee7d2307f9e2fba6c7/cpp/plugins/motionplayer/PlayerLayerQuery.cpp#L716-L725).
`VertexBuffer.lock` returns a client-scoped mapping token. A native adapter
can borrow its bytes until unlock or invalidation.

The `layerExImage` clip contract follows [LayerExImage.cpp at 3aff625](https://github.com/wamsoft/layerExImage/blob/3aff625dba5c545ba722bb43b0a5ca1ad4f4336d/LayerExImage.cpp#L20-L28).

AJPM Mode A movie frames carry color and a separate compressed alpha plane.
The shared codec combines them before the retained Canvas receives the frame.

`{name}` in a registration is a parameterized name expression; its loop or
caller supplies the name. Selector rules show its routing body and guards.
The 128-entry TJS2 catalogue is a bytecode namespace, not a total for KAG tags or
native class APIs. Registered names do not imply every argument/plugin variant.
Unsupported plugin, protection and native ABI profiles remain explicit.

Source: [TJS2 VM](../../crates/crysirror-tjs2/src/vm/),
[KAG parser](../../crates/crysirror-kag/src/parser.rs),
[native adapter](../../crates/crysirror-krkr/src/).
Compatibility and supported plug-ins: [KiriKiri guide](../KIRIKIRI.md).
Behavior: bitmap batch validation.
Native rectangle reference: [KiriKiri Z RectItf.cpp](https://github.com/krkrz/krkrz/blob/fd5c4baa6a2ef5978db1bd043634351f48667daf/visual/RectItf.cpp) and [ComplexRect.cpp](https://github.com/krkrz/krkrz/blob/fd5c4baa6a2ef5978db1bd043634351f48667daf/visual/ComplexRect.cpp).

<!-- BEGIN GENERATED DISPATCH TABLES -->

## Opcode and API implementation tables

`Handled` means an executable source branch exists. It is not a claim that every argument/subselector or a complete game has been audited. Explicit gaps are shown per row.

| Status | Entries |
| --- | ---: |
| Empty handler | 4 |
| Handled | 1341 |
| Parameterized | 22 |
| Partial | 20 |
| Unsupported | 74 |

These tables cover the checked-in catalogues and explicit dispatch branches. An engine-wide upstream denominator is not inferred from these rows.

Native API names use the Rust registration receiver when the native class is selected dynamically. The section names identify the registration module and function.

## KAG parser control tags

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `call` | Call a function | Handled | — | [parser.rs:1978](../../crates/crysirror-kag/src/parser.rs#L1978) |
| `else` | else | Handled | — | [parser.rs:1925](../../crates/crysirror-kag/src/parser.rs#L1925) |
| `elsif` | elsif | Handled | — | [parser.rs:1906](../../crates/crysirror-kag/src/parser.rs#L1906) |
| `emb` | emb | Handled | — | [parser.rs:1963](../../crates/crysirror-kag/src/parser.rs#L1963) |
| `endif` | endif | Handled | — | [parser.rs:1932](../../crates/crysirror-kag/src/parser.rs#L1932) |
| `endignore` | endignore | Handled | — | [parser.rs:1936](../../crates/crysirror-kag/src/parser.rs#L1936) |
| `endmacro` | endmacro | Unsupported | endmacro tag without a matching macro tag | [parser.rs:1953](../../crates/crysirror-kag/src/parser.rs#L1953) |
| `erasemacro` | erasemacro | Handled | — | [parser.rs:1956](../../crates/crysirror-kag/src/parser.rs#L1956) |
| `if` | if | Handled | — | [parser.rs:1878](../../crates/crysirror-kag/src/parser.rs#L1878) |
| `ignore` | ignore | Handled | — | [parser.rs:1892](../../crates/crysirror-kag/src/parser.rs#L1892) |
| `jump` | Transfer to another scenario | Handled | — | [parser.rs:1974](../../crates/crysirror-kag/src/parser.rs#L1974) |
| `macro` | macro | Handled | — | [parser.rs:1949](../../crates/crysirror-kag/src/parser.rs#L1949) |
| `macropop` | macropop | Handled | — | [parser.rs:1986](../../crates/crysirror-kag/src/parser.rs#L1986) |
| `return` | return | Handled | — | [parser.rs:1982](../../crates/crysirror-kag/src/parser.rs#L1982) |

## Registered TJS native APIs / alpha_movie / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.FPSRate` | FPSRate | Handled | — | [alpha_movie.rs:242](../../crates/crysirror-krkr/src/alpha_movie.rs#L242) |
| `c.FPSScale` | FPSScale | Handled | — | [alpha_movie.rs:242](../../crates/crysirror-krkr/src/alpha_movie.rs#L242) |
| `c.frame` | frame | Handled | — | [alpha_movie.rs:214](../../crates/crysirror-krkr/src/alpha_movie.rs#L214) |
| `c.numOfFrame` | numOfFrame | Handled | — | [alpha_movie.rs:242](../../crates/crysirror-krkr/src/alpha_movie.rs#L242) |
| `c.screenHeight` | screenHeight | Handled | — | [alpha_movie.rs:242](../../crates/crysirror-krkr/src/alpha_movie.rs#L242) |
| `c.screenWidth` | screenWidth | Handled | — | [alpha_movie.rs:242](../../crates/crysirror-krkr/src/alpha_movie.rs#L242) |

## Registered TJS native APIs / binary_stream / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.mode` | mode | Handled | — | [binary_stream.rs:415](../../crates/crysirror-krkr/src/binary_stream.rs#L415) |
| `c.storage` | storage | Handled | — | [binary_stream.rs:406](../../crates/crysirror-krkr/src/binary_stream.rs#L406) |

## Registered TJS native APIs / bindings / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.call` | Call a function | Handled | — | [bindings.rs:198](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L198) |
| `h.start` | start | Handled | — | [bindings.rs:203](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L203) |
| `h.stop` | stop | Handled | — | [bindings.rs:203](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L203) |
| `scripts.compileSQ` | compileSQ | Handled | — | [bindings.rs:147](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L147) |
| `scripts.compileStorageSQ` | compileStorageSQ | Handled | — | [bindings.rs:147](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L147) |

## Registered TJS native APIs / builtins / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `global.Array` | Array | Handled | — | [builtins.rs:17](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L17) |
| `global.Date` | Date | Handled | — | [builtins.rs:23](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L23) |
| `global.Dictionary` | Dictionary | Handled | — | [builtins.rs:19](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L19) |
| `global.Exception` | Exception | Handled | — | [builtins.rs:26](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L26) |
| `global.RegExp` | RegExp | Handled | — | [builtins.rs:21](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L21) |

## Registered TJS native APIs / builtins / install_empty_finalize

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.finalize` | finalize | Handled | — | [builtins.rs:58](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L58) |

## Registered TJS native APIs / builtins / install_math

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `math.RandomGenerator` | RandomGenerator | Handled | — | [builtins.rs:228](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L228) |
| `math.abs` | abs | Handled | — | [builtins.rs:197](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L197) |
| `math.acos` | acos | Handled | — | [builtins.rs:198](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L198) |
| `math.asin` | asin | Handled | — | [builtins.rs:199](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L199) |
| `math.atan` | atan | Handled | — | [builtins.rs:200](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L200) |
| `math.atan2` | atan2 | Handled | — | [builtins.rs:210](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L210) |
| `math.ceil` | ceil | Handled | — | [builtins.rs:201](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L201) |
| `math.cos` | cos | Handled | — | [builtins.rs:207](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L207) |
| `math.exp` | exp | Handled | — | [builtins.rs:202](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L202) |
| `math.floor` | floor | Handled | — | [builtins.rs:203](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L203) |
| `math.log` | log | Handled | — | [builtins.rs:204](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L204) |
| `math.max` | max | Handled | — | [builtins.rs:212](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L212) |
| `math.min` | min | Handled | — | [builtins.rs:213](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L213) |
| `math.pow` | pow | Handled | — | [builtins.rs:211](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L211) |
| `math.random` | random | Handled | — | [builtins.rs:216](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L216) |
| `math.round` | round | Handled | — | [builtins.rs:205](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L205) |
| `math.sin` | sin | Handled | — | [builtins.rs:206](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L206) |
| `math.sqrt` | sqrt | Handled | — | [builtins.rs:208](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L208) |
| `math.tan` | tan | Handled | — | [builtins.rs:209](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L209) |

## Registered TJS native APIs / builtins / native_regexp

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle._compile` | _compile | Handled | — | [builtins.rs:126](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L126) |
| `handle.compile` | compile | Handled | — | [builtins.rs:125](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L125) |
| `handle.exec` | exec | Handled | — | [builtins.rs:140](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L140) |
| `handle.match` | match | Handled | — | [builtins.rs:139](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L139) |
| `handle.matches` | matches | Handled | — | [builtins.rs:127](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L127) |
| `handle.rightContext` | rightContext | Handled | — | [builtins.rs:133](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L133) |
| `handle.test` | test | Handled | — | [builtins.rs:138](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L138) |

## Registered TJS native APIs / builtins / random_generator

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.random` | random | Handled | — | [builtins.rs:352](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L352) |
| `handle.random32` | random32 | Handled | — | [builtins.rs:354](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L354) |
| `handle.random63` | random63 | Handled | — | [builtins.rs:355](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L355) |
| `handle.random64` | random64 | Handled | — | [builtins.rs:356](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L356) |
| `handle.randomize` | randomize | Handled | — | [builtins.rs:353](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L353) |
| `handle.serialize` | serialize | Handled | — | [builtins.rs:357](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L357) |

## Registered TJS native APIs / canvas / install_canvas

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.blendMode` | blendMode | Handled | — | [canvas.rs:983](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L983) |
| `c.clearColor` | clearColor | Handled | — | [canvas.rs:983](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L983) |
| `c.clipRect` | clipRect | Handled | — | [canvas.rs:949](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L949) |
| `c.defaultFillShader` | defaultFillShader | Handled | — | [canvas.rs:949](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L949) |
| `c.defaultShader` | defaultShader | Handled | — | [canvas.rs:949](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L949) |
| `c.enableClipRect` | enableClipRect | Handled | — | [canvas.rs:983](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L983) |
| `c.enableCulling` | enableCulling | Handled | — | [canvas.rs:983](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L983) |
| `c.matrix` | matrix | Handled | — | [canvas.rs:949](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L949) |
| `c.renderTarget` | renderTarget | Handled | — | [canvas.rs:949](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L949) |

## Registered TJS native APIs / canvas / install_compositor

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.GLGetProcAddress` | GLGetProcAddress | Handled | — | [canvas.rs:1208](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L1208) |
| `c.blendMode` | blendMode | Handled | — | [canvas.rs:1169](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L1169) |
| `c.screenHeight` | screenHeight | Handled | — | [canvas.rs:1195](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L1195) |
| `c.screenWidth` | screenWidth | Handled | — | [canvas.rs:1195](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L1195) |
| `c.unpremultiply` | unpremultiply | Handled | — | [canvas.rs:1183](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L1183) |

## Registered TJS native APIs / classes / install_appearance

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.addBrush` | addBrush | Handled | — | [classes.rs:485](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L485) |
| `h.addPen` | addPen | Handled | — | [classes.rs:492](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L492) |

## Registered TJS native APIs / classes / install_path

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.drawPath` | drawPath | Handled | — | [classes.rs:558](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L558) |
| `h.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [classes.rs:546](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L546) |

## Registered TJS native APIs / clip / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `ctor.validate` | validate | Handled | — | [clip.rs:531](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L531) |
| `h.external_count` | external_count | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.height` | height | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.is_loaded` | is_loaded | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.layer_count` | layer_count | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.resolution` | resolution | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.root_layer` | root_layer | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.width` | width | Unsupported | read-only CLIP property | [clip.rs:458](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L458) |
| `h.{op}` | {op} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [clip.rs:444](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L444) |

## Registered TJS native APIs / clipboard / extend

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.asTJS` | asTJS | Handled | — | [clipboard.rs:170](../../crates/crysirror-krkr/src/clipboard.rs#L170) |
| `h.getAsBitmap` | getAsBitmap | Handled | — | [clipboard.rs:225](../../crates/crysirror-krkr/src/clipboard.rs#L225) |
| `h.setAsBitmap` | setAsBitmap | Handled | — | [clipboard.rs:214](../../crates/crysirror-krkr/src/clipboard.rs#L214) |
| `h.setMultipleData` | setMultipleData | Handled | — | [clipboard.rs:190](../../crates/crysirror-krkr/src/clipboard.rs#L190) |
| `w.clipboardWatchEnabled` | clipboardWatchEnabled | Handled | — | [clipboard.rs:244](../../crates/crysirror-krkr/src/clipboard.rs#L244) |

## Registered TJS native APIs / clipboard / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.asText` | asText | Handled | — | [clipboard.rs:135](../../crates/crysirror-krkr/src/clipboard.rs#L135) |
| `h.hasFormat` | hasFormat | Handled | — | [clipboard.rs:149](../../crates/crysirror-krkr/src/clipboard.rs#L149) |

## Registered TJS native APIs / csv_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.currentLineNumber` | currentLineNumber | Handled | — | [csv_plugin.rs:144](../../crates/crysirror-krkr/src/csv_plugin.rs#L144) |
| `c.parse` | parse | Handled | — | [csv_plugin.rs:140](../../crates/crysirror-krkr/src/csv_plugin.rs#L140) |
| `c.parseStorage` | parseStorage | Handled | — | [csv_plugin.rs:140](../../crates/crysirror-krkr/src/csv_plugin.rs#L140) |

## Registered TJS native APIs / d2d_view / attach

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `layer.viewState` | viewState | Handled | — | [d2d_view.rs:97](../../crates/crysirror-krkr/src/d2d_view.rs#L97) |
| `state.opacity` | opacity | Handled | — | [d2d_view.rs:104](../../crates/crysirror-krkr/src/d2d_view.rs#L104) |
| `state.order` | order | Handled | — | [d2d_view.rs:104](../../crates/crysirror-krkr/src/d2d_view.rs#L104) |
| `state.setRect` | setRect | Handled | — | [d2d_view.rs:134](../../crates/crysirror-krkr/src/d2d_view.rs#L134) |
| `state.visible` | visible | Handled | — | [d2d_view.rs:104](../../crates/crysirror-krkr/src/d2d_view.rs#L104) |
| `state.zinterp` | zinterp | Handled | — | [d2d_view.rs:104](../../crates/crysirror-krkr/src/d2d_view.rs#L104) |

## Registered TJS native APIs / date_api / construct

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.getDate` | getDate | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getDay` | getDay | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getHours` | getHours | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getMinutes` | getMinutes | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getMonth` | getMonth | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getSeconds` | getSeconds | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getTime` | getTime | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getTimezoneOffset` | getTimezoneOffset | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.getYear` | getYear | Handled | — | [date_api.rs:146](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L146) |
| `h.parse` | parse | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setDate` | setDate | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setHours` | setHours | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setMinutes` | setMinutes | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setMonth` | setMonth | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setSeconds` | setSeconds | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setTime` | setTime | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |
| `h.setYear` | setYear | Handled | — | [date_api.rs:176](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L176) |

## Registered TJS native APIs / date_api / install_class

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.getTimezoneOffset` | getTimezoneOffset | Handled | — | [date_api.rs:106](../../crates/crysirror-tjs2/src/runtime/date_api.rs#L106) |

## Registered TJS native APIs / dom / list

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.getNamedItem` | getNamedItem | Handled | — | [dom.rs:469](../../crates/crysirror-krkr/src/ole/dom.rs#L469) |
| `h.item` | item | Handled | — | [dom.rs:469](../../crates/crysirror-krkr/src/ole/dom.rs#L469) |
| `h.nextNode` | nextNode | Handled | — | [dom.rs:469](../../crates/crysirror-krkr/src/ole/dom.rs#L469) |
| `h.reset` | reset | Handled | — | [dom.rs:469](../../crates/crysirror-krkr/src/ole/dom.rs#L469) |

## Registered TJS native APIs / dom / node

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.appendChild` | appendChild | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.cloneNode` | cloneNode | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.getAttribute` | getAttribute | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.getElementsByTagName` | getElementsByTagName | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.hasChildNodes` | hasChildNodes | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.insertBefore` | insertBefore | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.removeAttribute` | removeAttribute | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.removeChild` | removeChild | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.replaceChild` | replaceChild | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.selectNodes` | selectNodes | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.selectSingleNode` | selectSingleNode | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |
| `h.setAttribute` | setAttribute | Handled | — | [dom.rs:402](../../crates/crysirror-krkr/src/ole/dom.rs#L402) |

## Registered TJS native APIs / draw_plugin / install_layer

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `layer.clear` | clear | Handled | — | [draw_plugin.rs:1028](../../crates/crysirror-krkr/src/draw_plugin.rs#L1028) |
| `layer.drawArc` | drawArc | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawBezier` | drawBezier | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawBeziers` | drawBeziers | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawClosedCurve` | drawClosedCurve | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawClosedCurve2` | drawClosedCurve2 | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawCurve` | drawCurve | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawCurve2` | drawCurve2 | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawCurve3` | drawCurve3 | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawEllipse` | drawEllipse | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawImage` | drawImage | Handled | — | [draw_plugin.rs:984](../../crates/crysirror-krkr/src/draw_plugin.rs#L984) |
| `layer.drawImageAffine` | drawImageAffine | Handled | — | [draw_plugin.rs:984](../../crates/crysirror-krkr/src/draw_plugin.rs#L984) |
| `layer.drawImageRect` | drawImageRect | Handled | — | [draw_plugin.rs:984](../../crates/crysirror-krkr/src/draw_plugin.rs#L984) |
| `layer.drawImageStretch` | drawImageStretch | Handled | — | [draw_plugin.rs:984](../../crates/crysirror-krkr/src/draw_plugin.rs#L984) |
| `layer.drawLine` | drawLine | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawLines` | drawLines | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawPath` | drawPath | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawPie` | drawPie | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawPolygon` | drawPolygon | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawRectangle` | drawRectangle | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawRectangles` | drawRectangles | Handled | — | [draw_plugin.rs:976](../../crates/crysirror-krkr/src/draw_plugin.rs#L976) |
| `layer.drawStringArea` | drawStringArea | Handled | — | [draw_plugin.rs:1009](../../crates/crysirror-krkr/src/draw_plugin.rs#L1009) |
| `layer.getColorRegionRects` | getColorRegionRects | Handled | — | [draw_plugin.rs:1006](../../crates/crysirror-krkr/src/draw_plugin.rs#L1006) |
| `layer.measureString` | measureString | Handled | — | [draw_plugin.rs:988](../../crates/crysirror-krkr/src/draw_plugin.rs#L988) |
| `layer.measureStringInternal` | measureStringInternal | Handled | — | [draw_plugin.rs:988](../../crates/crysirror-krkr/src/draw_plugin.rs#L988) |
| `layer.resetTransform` | resetTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.resetViewTransform` | resetViewTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.rotateTransform` | rotateTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.rotateViewTransform` | rotateViewTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.saveImage` | saveImage | Handled | — | [draw_plugin.rs:1006](../../crates/crysirror-krkr/src/draw_plugin.rs#L1006) |
| `layer.scaleTransform` | scaleTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.scaleViewTransform` | scaleViewTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.setTransform` | setTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.setViewTransform` | setViewTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.translateTransform` | translateTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.translateViewTransform` | translateViewTransform | Handled | — | [draw_plugin.rs:1054](../../crates/crysirror-krkr/src/draw_plugin.rs#L1054) |
| `layer.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [draw_plugin.rs:981](../../crates/crysirror-krkr/src/draw_plugin.rs#L981) |

## Registered TJS native APIs / effects / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.beginEffect` | beginEffect | Handled | — | [effects.rs:196](../../crates/crysirror-krkr/src/gles/effects.rs#L196) |
| `h.beginMaskClip` | beginMaskClip | Handled | — | [effects.rs:196](../../crates/crysirror-krkr/src/gles/effects.rs#L196) |
| `h.beginStencilClip` | beginStencilClip | Handled | — | [effects.rs:196](../../crates/crysirror-krkr/src/gles/effects.rs#L196) |
| `h.endEffect` | endEffect | Handled | — | [effects.rs:196](../../crates/crysirror-krkr/src/gles/effects.rs#L196) |
| `h.endMaskClip` | endMaskClip | Handled | — | [effects.rs:196](../../crates/crysirror-krkr/src/gles/effects.rs#L196) |
| `h.endStencilClip` | endStencilClip | Handled | — | [effects.rs:196](../../crates/crysirror-krkr/src/gles/effects.rs#L196) |

## Registered TJS native APIs / efk / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.angle` | angle | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.color` | color | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.left` | left | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.paused` | paused | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.renderScale` | renderScale | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.shown` | shown | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.spawnDisabled` | spawnDisabled | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.speed` | speed | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.top` | top | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.z` | z | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.zoomX` | zoomX | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.zoomY` | zoomY | Handled | — | [efk.rs:618](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L618) |
| `h.{op}` | {op} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [efk.rs:553](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L553) |
| `h.{prop}` | {prop} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [efk.rs:566](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L566) |

## Registered TJS native APIs / efk / setup

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.beginUpdate` | beginUpdate | Handled | — | [efk.rs:444](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L444) |
| `h.drawCallCount` | drawCallCount | Unsupported | read-only device property | [efk.rs:487](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L487) |
| `h.drawVertexCount` | drawVertexCount | Unsupported | read-only device property | [efk.rs:487](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L487) |
| `h.endUpdate` | endUpdate | Handled | — | [efk.rs:444](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L444) |
| `h.instanceMax` | instanceMax | Unsupported | read-only device property | [efk.rs:487](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L487) |
| `h.setCapacity` | setCapacity | Handled | — | [efk.rs:444](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L444) |
| `h.squareMaxCount` | squareMaxCount | Unsupported | read-only device property | [efk.rs:487](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L487) |
| `h.stopAll` | stopAll | Handled | — | [efk.rs:444](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L444) |
| `h.totalInstanceCount` | totalInstanceCount | Unsupported | read-only device property | [efk.rs:487](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L487) |
| `h.update` | update | Handled | — | [efk.rs:444](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L444) |

## Registered TJS native APIs / expat_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.currentByteCount` | currentByteCount | Handled | — | [expat_plugin.rs:151](../../crates/crysirror-krkr/src/expat_plugin.rs#L151) |
| `class.currentByteIndex` | currentByteIndex | Handled | — | [expat_plugin.rs:151](../../crates/crysirror-krkr/src/expat_plugin.rs#L151) |
| `class.currentColumnNumber` | currentColumnNumber | Handled | — | [expat_plugin.rs:151](../../crates/crysirror-krkr/src/expat_plugin.rs#L151) |
| `class.currentLineNumber` | currentLineNumber | Handled | — | [expat_plugin.rs:151](../../crates/crysirror-krkr/src/expat_plugin.rs#L151) |
| `class.errorCode` | errorCode | Handled | — | [expat_plugin.rs:151](../../crates/crysirror-krkr/src/expat_plugin.rs#L151) |
| `class.errorString` | errorString | Handled | — | [expat_plugin.rs:151](../../crates/crysirror-krkr/src/expat_plugin.rs#L151) |

## Registered TJS native APIs / fftgraph / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `global.drawFFTGraph` | drawFFTGraph | Handled | — | [fftgraph.rs:41](../../crates/crysirror-krkr/src/fftgraph.rs#L41) |

## Registered TJS native APIs / flash_player / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.back` | back | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.clearMovie` | clearMovie | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.currentFrame` | currentFrame | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.doKeyDown` | doKeyDown | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.doKeyUp` | doKeyUp | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.doMouseDown` | doMouseDown | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.doMouseMove` | doMouseMove | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.doMouseUp` | doMouseUp | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.draw` | draw | Handled | — | [flash_player.rs:398](../../crates/crysirror-krkr/src/flash_player.rs#L398) |
| `h.forward` | forward | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.frameNum` | frameNum | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.getFrameLoaded` | getFrameLoaded | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.gotoFrame` | gotoFrame | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.hitTest` | hitTest | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.initMovie` | initMovie | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.isPlaying` | isPlaying | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.loop` | loop | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.movie` | movie | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.percentLoaded` | percentLoaded | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.play` | play | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.playing` | playing | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.readyState` | readyState | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |
| `h.rewind` | rewind | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.setSize` | setSize | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.stop` | stop | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.stopPlay` | stopPlay | Partial | unsupported Flash key | [flash_player.rs:419](../../crates/crysirror-krkr/src/flash_player.rs#L419) |
| `h.totalFrames` | totalFrames | Handled | — | [flash_player.rs:502](../../crates/crysirror-krkr/src/flash_player.rs#L502) |

## Registered TJS native APIs / font_class / initialize

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `font.finalize` | finalize | Handled | — | [font_class.rs:21](../../crates/crysirror-krkr/src/font_class.rs#L21) |
| `font.getEscHeightX` | getEscHeightX | Handled | — | [font_class.rs:154](../../crates/crysirror-krkr/src/font_class.rs#L154) |
| `font.getEscHeightY` | getEscHeightY | Handled | — | [font_class.rs:154](../../crates/crysirror-krkr/src/font_class.rs#L154) |
| `font.getEscWidthX` | getEscWidthX | Handled | — | [font_class.rs:154](../../crates/crysirror-krkr/src/font_class.rs#L154) |
| `font.getEscWidthY` | getEscWidthY | Handled | — | [font_class.rs:154](../../crates/crysirror-krkr/src/font_class.rs#L154) |
| `font.getGlyphDrawRect` | getGlyphDrawRect | Handled | — | [font_class.rs:22](../../crates/crysirror-krkr/src/font_class.rs#L22) |
| `font.getList` | getList | Handled | — | [font_class.rs:67](../../crates/crysirror-krkr/src/font_class.rs#L67) |
| `font.getTextHeight` | getTextHeight | Handled | — | [font_class.rs:139](../../crates/crysirror-krkr/src/font_class.rs#L139) |
| `font.getTextWidth` | getTextWidth | Handled | — | [font_class.rs:133](../../crates/crysirror-krkr/src/font_class.rs#L133) |
| `font.mapPrerenderedFont` | mapPrerenderedFont | Handled | — | [font_class.rs:114](../../crates/crysirror-krkr/src/font_class.rs#L114) |
| `font.rasterizer` | rasterizer | Partial | Font.rasterizer={preference}: CrySirror portable outline compatibility profile; native GDI/FreeType raster pixels are not implemented | [font_class.rs:176](../../crates/crysirror-krkr/src/font_class.rs#L176) |
| `font.unmapPrerenderedFont` | unmapPrerenderedFont | Handled | — | [font_class.rs:124](../../crates/crysirror-krkr/src/font_class.rs#L124) |

## Registered TJS native APIs / fstat / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `storages.fstat` | fstat | Handled | — | [fstat.rs:117](../../crates/crysirror-krkr/src/storage_plugins/fstat.rs#L117) |
| `storages.getTime` | getTime | Handled | — | [fstat.rs:117](../../crates/crysirror-krkr/src/storage_plugins/fstat.rs#L117) |
| `storages.resetFileAttributes` | resetFileAttributes | Handled | — | [fstat.rs:122](../../crates/crysirror-krkr/src/storage_plugins/fstat.rs#L122) |
| `storages.setFileAttributes` | setFileAttributes | Handled | — | [fstat.rs:122](../../crates/crysirror-krkr/src/storage_plugins/fstat.rs#L122) |

## Registered TJS native APIs / gameswf / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.back` | back | Handled | — | [gameswf.rs:252](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L252) |
| `h.gotoFrame` | gotoFrame | Handled | — | [gameswf.rs:252](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L252) |
| `h.load` | load | Handled | — | [gameswf.rs:248](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L248) |
| `h.next` | next | Handled | — | [gameswf.rs:252](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L252) |
| `h.notifyMouse` | notifyMouse | Handled | — | [gameswf.rs:250](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L250) |
| `h.play` | play | Handled | — | [gameswf.rs:252](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L252) |
| `h.restart` | restart | Handled | — | [gameswf.rs:252](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L252) |
| `h.stop` | stop | Handled | — | [gameswf.rs:252](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L252) |
| `h.update` | update | Handled | — | [gameswf.rs:249](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L249) |

## Registered TJS native APIs / gdiplus / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `layer.drawBezier` | drawBezier | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |
| `layer.drawBeziers` | drawBeziers | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |
| `layer.drawEllipse` | drawEllipse | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |
| `layer.drawImage` | drawImage | Handled | — | [gdiplus.rs:235](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L235) |
| `layer.drawLine` | drawLine | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |
| `layer.drawRectangle` | drawRectangle | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |
| `layer.drawString` | drawString | Handled | — | [gdiplus.rs:234](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L234) |
| `layer.fillEllipse` | fillEllipse | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |
| `layer.fillRectangle` | fillRectangle | Handled | — | [gdiplus.rs:232](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L232) |

## Registered TJS native APIs / get_sample / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.getSample` | getSample | Handled | — | [get_sample.rs:96](../../crates/crysirror-krkr/src/get_sample.rs#L96) |
| `class.sampleAhead` | sampleAhead | Handled | — | [get_sample.rs:119](../../crates/crysirror-krkr/src/get_sample.rs#L119) |
| `class.sampleCount` | sampleCount | Handled | — | [get_sample.rs:119](../../crates/crysirror-krkr/src/get_sample.rs#L119) |
| `class.sampleValue` | sampleValue | Unsupported | WaveSoundBuffer.sampleValue is read-only | [get_sample.rs:106](../../crates/crysirror-krkr/src/get_sample.rs#L106) |
| `class.setDefaultAheads` | setDefaultAheads | Handled | — | [get_sample.rs:141](../../crates/crysirror-krkr/src/get_sample.rs#L141) |
| `class.setDefaultCounts` | setDefaultCounts | Handled | — | [get_sample.rs:141](../../crates/crysirror-krkr/src/get_sample.rs#L141) |

## Registered TJS native APIs / gles / adaptor

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.__blendMode` | __blendMode | Handled | — | [gles.rs:295](../../crates/crysirror-krkr/src/gles.rs#L295) |
| `h.__screenHeight` | __screenHeight | Handled | — | [gles.rs:295](../../crates/crysirror-krkr/src/gles.rs#L295) |
| `h.__screenWidth` | __screenWidth | Handled | — | [gles.rs:295](../../crates/crysirror-krkr/src/gles.rs#L295) |
| `h.__unpremultiply` | __unpremultiply | Handled | — | [gles.rs:295](../../crates/crysirror-krkr/src/gles.rs#L295) |
| `h.capture` | capture | Handled | — | [gles.rs:319](../../crates/crysirror-krkr/src/gles.rs#L319) |
| `h.clearClipRect` | clearClipRect | Handled | — | [gles.rs:329](../../crates/crysirror-krkr/src/gles.rs#L329) |
| `h.copyLayer` | copyLayer | Handled | — | [gles.rs:329](../../crates/crysirror-krkr/src/gles.rs#L329) |
| `h.drawLayer` | drawLayer | Handled | — | [gles.rs:329](../../crates/crysirror-krkr/src/gles.rs#L329) |
| `h.makeCurrent` | makeCurrent | Handled | — | [gles.rs:329](../../crates/crysirror-krkr/src/gles.rs#L329) |
| `h.setClipRect` | setClipRect | Handled | — | [gles.rs:329](../../crates/crysirror-krkr/src/gles.rs#L329) |
| `h.setScreenSize` | setScreenSize | Handled | — | [gles.rs:329](../../crates/crysirror-krkr/src/gles.rs#L329) |

## Registered TJS native APIs / gles / texture

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.load` | load | Handled | — | [gles.rs:358](../../crates/crysirror-krkr/src/gles.rs#L358) |
| `h.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [gles.rs:375](../../crates/crysirror-krkr/src/gles.rs#L375) |

## Registered TJS native APIs / gpu_canvas / constant

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [gpu_canvas.rs:162](../../crates/crysirror-krkr/src/gpu_canvas.rs#L162) |

## Registered TJS native APIs / gpu_canvas / method

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [gpu_canvas.rs:148](../../crates/crysirror-krkr/src/gpu_canvas.rs#L148) |

## Registered TJS native APIs / gpu_canvas / read_only

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [gpu_canvas.rs:151](../../crates/crysirror-krkr/src/gpu_canvas.rs#L151) |

## Registered TJS native APIs / host_plugins / install_fps_limit

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `system.fpslimit` | fpslimit | Handled | — | [host_plugins.rs:63](../../crates/crysirror-krkr/src/host_plugins.rs#L63) |

## Registered TJS native APIs / host_plugins / install_process

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.status` | status | Handled | — | [host_plugins.rs:175](../../crates/crysirror-krkr/src/host_plugins.rs#L175) |

## Registered TJS native APIs / host_plugins / install_stdio

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `system.stdioState` | stdioState | Handled | — | [host_plugins.rs:82](../../crates/crysirror-krkr/src/host_plugins.rs#L82) |

## Registered TJS native APIs / http_plugin / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.abort` | abort | Handled | — | [http_plugin.rs:186](../../crates/crysirror-krkr/src/http_plugin.rs#L186) |
| `h.contentLength` | contentLength | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.contentType` | contentType | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.contentTypeEncoding` | contentTypeEncoding | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.finalize` | finalize | Handled | — | [http_plugin.rs:219](../../crates/crysirror-krkr/src/http_plugin.rs#L219) |
| `h.getAllResponseHeaders` | getAllResponseHeaders | Handled | — | [http_plugin.rs:197](../../crates/crysirror-krkr/src/http_plugin.rs#L197) |
| `h.getResponseHeader` | getResponseHeader | Handled | — | [http_plugin.rs:206](../../crates/crysirror-krkr/src/http_plugin.rs#L206) |
| `h.getResponseText` | getResponseText | Handled | — | [http_plugin.rs:211](../../crates/crysirror-krkr/src/http_plugin.rs#L211) |
| `h.open` | open | Partial | unsupported HTTP method {other} | [http_plugin.rs:141](../../crates/crysirror-krkr/src/http_plugin.rs#L141) |
| `h.readyState` | readyState | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.response` | response | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.responseData` | responseData | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.send` | send | Handled | — | [http_plugin.rs:184](../../crates/crysirror-krkr/src/http_plugin.rs#L184) |
| `h.sendStorage` | sendStorage | Handled | — | [http_plugin.rs:184](../../crates/crysirror-krkr/src/http_plugin.rs#L184) |
| `h.sendStorageSync` | sendStorageSync | Handled | — | [http_plugin.rs:184](../../crates/crysirror-krkr/src/http_plugin.rs#L184) |
| `h.sendSync` | sendSync | Handled | — | [http_plugin.rs:184](../../crates/crysirror-krkr/src/http_plugin.rs#L184) |
| `h.setRequestHeader` | setRequestHeader | Handled | — | [http_plugin.rs:170](../../crates/crysirror-krkr/src/http_plugin.rs#L170) |
| `h.status` | status | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |
| `h.statusText` | statusText | Unsupported | HttpRequest.{name} is read-only | [http_plugin.rs:240](../../crates/crysirror-krkr/src/http_plugin.rs#L240) |

## Registered TJS native APIs / httpserv / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.codepage` | codepage | Handled | — | [httpserv.rs:83](../../crates/crysirror-krkr/src/httpserv.rs#L83) |
| `h.port` | port | Handled | — | [httpserv.rs:83](../../crates/crysirror-krkr/src/httpserv.rs#L83) |
| `h.start` | start | Handled | — | [httpserv.rs:105](../../crates/crysirror-krkr/src/httpserv.rs#L105) |
| `h.stop` | stop | Handled | — | [httpserv.rs:120](../../crates/crysirror-krkr/src/httpserv.rs#L120) |
| `h.timeout` | timeout | Handled | — | [httpserv.rs:83](../../crates/crysirror-krkr/src/httpserv.rs#L83) |

## Registered TJS native APIs / image_api / install_raster

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.copyRaster` | copyRaster | Handled | — | [image_api.rs:667](../../crates/crysirror-krkr/src/image_api.rs#L667) |

## Registered TJS native APIs / json_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.evalJSON` | evalJSON | Handled | — | [json_plugin.rs:110](../../crates/crysirror-krkr/src/json_plugin.rs#L110) |
| `scripts.evalJSONStorage` | evalJSONStorage | Handled | — | [json_plugin.rs:126](../../crates/crysirror-krkr/src/json_plugin.rs#L126) |
| `scripts.saveJSON` | saveJSON | Handled | — | [json_plugin.rs:157](../../crates/crysirror-krkr/src/json_plugin.rs#L157) |
| `scripts.toJSONString` | toJSONString | Handled | — | [json_plugin.rs:116](../../crates/crysirror-krkr/src/json_plugin.rs#L116) |

## Registered TJS native APIs / json_plugin / install_toml

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.tomlDecodeFromStorage` | tomlDecodeFromStorage | Handled | — | [json_plugin.rs:198](../../crates/crysirror-krkr/src/json_plugin.rs#L198) |

## Registered TJS native APIs / k2compat / install_touch_mouse_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.enabled` | enabled | Handled | — | [k2compat.rs:59](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L59) |
| `handle.onTouchMouseClick` | onTouchMouseClick | Handled | — | [k2compat.rs:81](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L81) |
| `handle.onTouchMouseDblClick` | onTouchMouseDblClick | Handled | — | [k2compat.rs:81](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L81) |
| `handle.onTouchMouseDown` | onTouchMouseDown | Handled | — | [k2compat.rs:81](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L81) |
| `handle.onTouchMouseMove` | onTouchMouseMove | Handled | — | [k2compat.rs:81](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L81) |
| `handle.onTouchMouseUp` | onTouchMouseUp | Handled | — | [k2compat.rs:81](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L81) |

## Registered TJS native APIs / k2compat / owner_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.registerMessageReceiver` | registerMessageReceiver | Handled | — | [k2compat.rs:136](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L136) |
| `class.show` | show | Handled | — | [k2compat.rs:130](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L130) |
| `class.stayOnTop` | stayOnTop | Handled | — | [k2compat.rs:149](../../crates/crysirror-krkr/src/plugin_ports/k2compat.rs#L149) |

## Registered TJS native APIs / kag / install_profile

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.callStackDepth` | callStackDepth | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.curLabel` | curLabel | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.curLine` | curLine | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.curLineStr` | curLineStr | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.curPos` | curPos | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.curStorage` | curStorage | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.debugLevel` | debugLevel | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.ignoreCR` | ignoreCR | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.macroParams` | macroParams | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.macros` | macros | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.mp` | mp | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |
| `c.processSpecialTags` | processSpecialTags | Handled | — | [kag.rs:500](../../crates/crysirror-krkr/src/kag.rs#L500) |

## Registered TJS native APIs / kag_ext / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.attribNameMacros` | attribNameMacros | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.currentLocalVariables` | currentLocalVariables | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.enableNP` | enableNP | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.fuzzyReturn` | fuzzyReturn | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.ifLevel` | ifLevel | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.lf` | lf | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.localVariables` | localVariables | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.localVariablesDepth` | localVariablesDepth | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.multiLineTagEnabled` | multiLineTagEnabled | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.numericMacroArgumentsEnabled` | numericMacroArgumentsEnabled | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.paramMacros` | paramMacros | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.pmacros` | pmacros | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.prelf` | prelf | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.returnErrorStorage` | returnErrorStorage | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |
| `c.whileStackDepth` | whileStackDepth | Handled | — | [kag_ext.rs:453](../../crates/crysirror-krkr/src/kag_ext.rs#L453) |

## Registered TJS native APIs / line_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.currentLineNumber` | currentLineNumber | Handled | — | [line_plugin.rs:126](../../crates/crysirror-krkr/src/line_plugin.rs#L126) |

## Registered TJS native APIs / live / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [live.rs:927](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L927) |

## Registered TJS native APIs / livliv / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.act` | act | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.acting` | acting | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.actions` | actions | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.attend` | attend | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.author` | author | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.available` | available | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.away` | away | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.blink` | blink | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.bodyMotion` | bodyMotion | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.clear` | clear | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.clone` | clone | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.expression` | expression | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.expressions` | expressions | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.fit` | fit | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.fullBody` | fullBody | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.getAnchor` | getAnchor | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.getFrame` | getFrame | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.getParameter` | getParameter | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.getShownParameter` | getShownParameter | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.getTuning` | getTuning | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.height` | height | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.hitTest` | hitTest | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.idle` | idle | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.layers` | layers | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.license` | license | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.licenseText` | licenseText | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.load` | load | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.loaded` | loaded | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.lookAt` | lookAt | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.lookAway` | lookAway | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.name` | name | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.parameters` | parameters | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.physicsScale` | physicsScale | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.pointer` | pointer | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.poke` | poke | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.prepare` | prepare | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.progress` | progress | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.render` | render | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.resetPhysics` | resetPhysics | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.restoreTextures` | restoreTextures | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setExpression` | setExpression | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setLayerVisible` | setLayerVisible | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setMatrix` | setMatrix | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setMouth` | setMouth | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setMove` | setMove | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setParameter` | setParameter | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setToggle` | setToggle | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.setTuning` | setTuning | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.storage` | storage | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.talkBounce` | talkBounce | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.talkMotion` | talkMotion | Handled | — | [livliv.rs:711](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L711) |
| `h.toggles` | toggles | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.touch` | touch | Handled | — | [livliv.rs:725](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L725) |
| `h.warnings` | warnings | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |
| `h.width` | width | Unsupported | read-only LivLiv property | [livliv.rs:700](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L700) |

## Registered TJS native APIs / matrix / install32

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [matrix.rs:180](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L180) |

## Registered TJS native APIs / matrix / install44

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.add` | add | Handled | — | [matrix.rs:331](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L331) |
| `c.div` | div | Handled | — | [matrix.rs:331](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L331) |
| `c.mul` | mul | Handled | — | [matrix.rs:331](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L331) |
| `c.sub` | sub | Handled | — | [matrix.rs:331](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L331) |
| `c.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [matrix.rs:479](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L479) |

## Registered TJS native APIs / messenger / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.messageEnable` | messageEnable | Handled | — | [messenger.rs:165](../../crates/crysirror-krkr/src/messenger.rs#L165) |
| `class.postUserMessage` | postUserMessage | Handled | — | [messenger.rs:236](../../crates/crysirror-krkr/src/messenger.rs#L236) |
| `class.postUserMessageDirect` | postUserMessageDirect | Handled | — | [messenger.rs:236](../../crates/crysirror-krkr/src/messenger.rs#L236) |
| `class.registerUserMessageReceiver` | registerUserMessageReceiver | Handled | — | [messenger.rs:200](../../crates/crysirror-krkr/src/messenger.rs#L200) |
| `class.sendMessage` | sendMessage | Handled | — | [messenger.rs:236](../../crates/crysirror-krkr/src/messenger.rs#L236) |
| `class.sendMessageDirect` | sendMessageDirect | Handled | — | [messenger.rs:236](../../crates/crysirror-krkr/src/messenger.rs#L236) |
| `class.sendUserMessage` | sendUserMessage | Handled | — | [messenger.rs:236](../../crates/crysirror-krkr/src/messenger.rs#L236) |
| `class.sendUserMessageDirect` | sendUserMessageDirect | Handled | — | [messenger.rs:236](../../crates/crysirror-krkr/src/messenger.rs#L236) |
| `class.storeHWND` | storeHWND | Handled | — | [messenger.rs:181](../../crates/crysirror-krkr/src/messenger.rs#L181) |

## Registered TJS native APIs / messenger / install_receiver

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `global.wmrStart` | wmrStart | Handled | — | [messenger.rs:147](../../crates/crysirror-krkr/src/messenger.rs#L147) |
| `global.wmrStop` | wmrStop | Handled | — | [messenger.rs:147](../../crates/crysirror-krkr/src/messenger.rs#L147) |

## Registered TJS native APIs / metadata / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.count` | count | Handled | — | [metadata.rs:220](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L220) |
| `h.isCursor` | isCursor | Handled | — | [metadata.rs:220](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L220) |
| `h.{op}` | {op} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [metadata.rs:209](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L209) |

## Registered TJS native APIs / mod / device

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.onBeginScene` | onBeginScene | Handled | — | [mod.rs:110](../../crates/crysirror-krkr/src/visual_plugins/mod.rs#L110) |
| `h.onEndScene` | onEndScene | Handled | — | [mod.rs:125](../../crates/crysirror-krkr/src/visual_plugins/mod.rs#L125) |

## Registered TJS native APIs / motion_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.getSubImageLayers` | getSubImageLayers | Handled | — | [motion_plugin.rs:378](../../crates/crysirror-krkr/src/motion_plugin.rs#L378) |

## Registered TJS native APIs / motion_plugin / install_control

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.bustScale` | bustScale | Handled | — | [motion_plugin.rs:1336](../../crates/crysirror-krkr/src/motion_plugin.rs#L1336) |
| `c.hairScale` | hairScale | Handled | — | [motion_plugin.rs:1336](../../crates/crysirror-krkr/src/motion_plugin.rs#L1336) |
| `c.partsScale` | partsScale | Handled | — | [motion_plugin.rs:1336](../../crates/crysirror-krkr/src/motion_plugin.rs#L1336) |
| `c.stealthMotion` | stealthMotion | Handled | — | [motion_plugin.rs:1362](../../crates/crysirror-krkr/src/motion_plugin.rs#L1362) |

## Registered TJS native APIs / motion_plugin / install_player

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.allplaying` | allplaying | Handled | — | [motion_plugin.rs:596](../../crates/crysirror-krkr/src/motion_plugin.rs#L596) |
| `c.animating` | animating | Handled | — | [motion_plugin.rs:596](../../crates/crysirror-krkr/src/motion_plugin.rs#L596) |
| `c.chara` | chara | Handled | — | [motion_plugin.rs:566](../../crates/crysirror-krkr/src/motion_plugin.rs#L566) |
| `c.colorWeight` | colorWeight | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.completionType` | completionType | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.frameLastTime` | frameLastTime | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.frameLoopTime` | frameLoopTime | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.frameTickCount` | frameTickCount | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.getSubImageLayers` | getSubImageLayers | Handled | — | [motion_plugin.rs:887](../../crates/crysirror-krkr/src/motion_plugin.rs#L887) |
| `c.lastTime` | lastTime | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.loopTime` | loopTime | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.maskMode` | maskMode | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.motion` | motion | Handled | — | [motion_plugin.rs:566](../../crates/crysirror-krkr/src/motion_plugin.rs#L566) |
| `c.opacity` | opacity | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.outline` | outline | Handled | — | [motion_plugin.rs:712](../../crates/crysirror-krkr/src/motion_plugin.rs#L712) |
| `c.playing` | playing | Handled | — | [motion_plugin.rs:596](../../crates/crysirror-krkr/src/motion_plugin.rs#L596) |
| `c.queing` | queing | Handled | — | [motion_plugin.rs:704](../../crates/crysirror-krkr/src/motion_plugin.rs#L704) |
| `c.queuing` | queuing | Handled | — | [motion_plugin.rs:704](../../crates/crysirror-krkr/src/motion_plugin.rs#L704) |
| `c.resourceManager` | resourceManager | Handled | — | [motion_plugin.rs:682](../../crates/crysirror-krkr/src/motion_plugin.rs#L682) |
| `c.speed` | speed | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.tickCount` | tickCount | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |
| `c.variableKeys` | variableKeys | Handled | — | [motion_plugin.rs:695](../../crates/crysirror-krkr/src/motion_plugin.rs#L695) |
| `c.varibleKeys` | varibleKeys | Handled | — | [motion_plugin.rs:695](../../crates/crysirror-krkr/src/motion_plugin.rs#L695) |
| `c.visible` | visible | Handled | — | [motion_plugin.rs:630](../../crates/crysirror-krkr/src/motion_plugin.rs#L630) |

## Registered TJS native APIs / msdf_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.makeColorTable` | makeColorTable | Handled | — | [msdf_plugin.rs:166](../../crates/crysirror-krkr/src/msdf_plugin.rs#L166) |

## Registered TJS native APIs / multitrack / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `wave.rebindMultiTrackID` | rebindMultiTrackID | Handled | — | [multitrack.rs:453](../../crates/crysirror-krkr/src/multitrack.rs#L453) |
| `wave.setDelayMultiTrackMask` | setDelayMultiTrackMask | Handled | — | [multitrack.rs:415](../../crates/crysirror-krkr/src/multitrack.rs#L415) |
| `wave.setGainQueryCallback_mtbiOPUS` | setGainQueryCallback_mtbiOPUS | Handled | — | [multitrack.rs:474](../../crates/crysirror-krkr/src/multitrack.rs#L474) |
| `wave.setGainQueryCallback_mtbiVORBIS` | setGainQueryCallback_mtbiVORBIS | Handled | — | [multitrack.rs:474](../../crates/crysirror-krkr/src/multitrack.rs#L474) |
| `wave.setMultiTrackMask` | setMultiTrackMask | Handled | — | [multitrack.rs:403](../../crates/crysirror-krkr/src/multitrack.rs#L403) |

## Registered TJS native APIs / native_bitmap / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.height` | height | Handled | — | [native_bitmap.rs:149](../../crates/crysirror-krkr/src/native_bitmap.rs#L149) |
| `c.width` | width | Handled | — | [native_bitmap.rs:149](../../crates/crysirror-krkr/src/native_bitmap.rs#L149) |

## Registered TJS native APIs / native_pad / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.borderStyle` | borderStyle | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.color` | color | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fileName` | fileName | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontBold` | fontBold | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontColor` | fontColor | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontFace` | fontFace | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontHeight` | fontHeight | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontItalic` | fontItalic | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontSize` | fontSize | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontStrikeOut` | fontStrikeOut | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.fontUnderline` | fontUnderline | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.height` | height | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.left` | left | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.opacity` | opacity | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.readOnly` | readOnly | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.showScrollBars` | showScrollBars | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.showStatusBar` | showStatusBar | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.statusText` | statusText | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.text` | text | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.title` | title | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.top` | top | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.visible` | visible | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.width` | width | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |
| `c.wordWrap` | wordWrap | Handled | — | [native_pad.rs:176](../../crates/crysirror-krkr/src/native_pad.rs#L176) |

## Registered TJS native APIs / native_rect / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.addOffset` | addOffset | Handled | — | [native_rect.rs:178](../../crates/crysirror-krkr/src/native_rect.rs#L178) |
| `class.clear` | clear | Handled | — | [native_rect.rs:178](../../crates/crysirror-krkr/src/native_rect.rs#L178) |
| `class.clip` | clip | Handled | — | [native_rect.rs:210](../../crates/crysirror-krkr/src/native_rect.rs#L210) |
| `class.equal` | equal | Handled | — | [native_rect.rs:210](../../crates/crysirror-krkr/src/native_rect.rs#L210) |
| `class.included` | included | Handled | — | [native_rect.rs:210](../../crates/crysirror-krkr/src/native_rect.rs#L210) |
| `class.includedPos` | includedPos | Handled | — | [native_rect.rs:159](../../crates/crysirror-krkr/src/native_rect.rs#L159) |
| `class.intersects` | intersects | Handled | — | [native_rect.rs:210](../../crates/crysirror-krkr/src/native_rect.rs#L210) |
| `class.isEmpty` | isEmpty | Handled | — | [native_rect.rs:148](../../crates/crysirror-krkr/src/native_rect.rs#L148) |
| `class.nativeArray` | nativeArray | Handled | — | [native_rect.rs:142](../../crates/crysirror-krkr/src/native_rect.rs#L142) |
| `class.set` | set | Handled | — | [native_rect.rs:178](../../crates/crysirror-krkr/src/native_rect.rs#L178) |
| `class.setOffset` | setOffset | Handled | — | [native_rect.rs:178](../../crates/crysirror-krkr/src/native_rect.rs#L178) |
| `class.setSize` | setSize | Handled | — | [native_rect.rs:178](../../crates/crysirror-krkr/src/native_rect.rs#L178) |
| `class.union` | union | Handled | — | [native_rect.rs:210](../../crates/crysirror-krkr/src/native_rect.rs#L210) |
| `class.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [native_rect.rs:112](../../crates/crysirror-krkr/src/native_rect.rs#L112) |

## Registered TJS native APIs / natives / draw_device_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.interface` | interface | Unsupported | property is read-only | [natives.rs:1147](../../crates/crysirror-krkr/src/natives.rs#L1147) |

## Registered TJS native APIs / natives / font_properties

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `font.angle` | angle | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.bold` | bold | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.face` | face | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.faceIsFileName` | faceIsFileName | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.height` | height | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.italic` | italic | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.strikeout` | strikeout | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |
| `font.underline` | underline | Handled | — | [natives.rs:1786](../../crates/crysirror-krkr/src/natives.rs#L1786) |

## Registered TJS native APIs / natives / install_layer

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.attentionLeft` | attentionLeft | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.attentionTop` | attentionTop | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.callOnPaint` | callOnPaint | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.enabled` | enabled | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.face` | face | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.focusable` | focusable | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.font` | font | Unsupported | property is read-only | [natives.rs:1975](../../crates/crysirror-krkr/src/natives.rs#L1975) |
| `class.hitThreshold` | hitThreshold | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.hitType` | hitType | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.holdAlpha` | holdAlpha | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.ignoreHintSensing` | ignoreHintSensing | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.imeMode` | imeMode | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.joinFocusChain` | joinFocusChain | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.neutralColor` | neutralColor | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.showParentHint` | showParentHint | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |
| `class.type` | type | Handled | — | [natives.rs:1978](../../crates/crysirror-krkr/src/natives.rs#L1978) |
| `class.useAttention` | useAttention | Handled | — | [natives.rs:2009](../../crates/crysirror-krkr/src/natives.rs#L2009) |

## Registered TJS native APIs / natives / install_system

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.drawThreadNum` | drawThreadNum | Handled | — | [natives.rs:627](../../crates/crysirror-krkr/src/natives.rs#L627) |
| `h.title` | title | Handled | — | [natives.rs:645](../../crates/crysirror-krkr/src/natives.rs#L645) |

## Registered TJS native APIs / natives / install_window

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.HWND` | HWND | Unsupported | property is read-only | [natives.rs:1221](../../crates/crysirror-krkr/src/natives.rs#L1221) |
| `class.borderStyle` | borderStyle | Handled | — | [natives.rs:1445](../../crates/crysirror-krkr/src/natives.rs#L1445) |
| `class.caption` | caption | Handled | — | [natives.rs:1403](../../crates/crysirror-krkr/src/natives.rs#L1403) |
| `class.drawDevice` | drawDevice | Handled | — | [natives.rs:1233](../../crates/crysirror-krkr/src/natives.rs#L1233) |
| `class.focusedLayer` | focusedLayer | Handled | — | [natives.rs:1316](../../crates/crysirror-krkr/src/natives.rs#L1316) |
| `class.fullScreen` | fullScreen | Handled | — | [natives.rs:1419](../../crates/crysirror-krkr/src/natives.rs#L1419) |
| `class.innerSunken` | innerSunken | Handled | — | [natives.rs:1266](../../crates/crysirror-krkr/src/natives.rs#L1266) |
| `class.layerLeft` | layerLeft | Handled | — | [natives.rs:1340](../../crates/crysirror-krkr/src/natives.rs#L1340) |
| `class.layerTop` | layerTop | Handled | — | [natives.rs:1340](../../crates/crysirror-krkr/src/natives.rs#L1340) |
| `class.left` | left | Handled | — | [natives.rs:1389](../../crates/crysirror-krkr/src/natives.rs#L1389) |
| `class.maxHeight` | maxHeight | Handled | — | [natives.rs:1293](../../crates/crysirror-krkr/src/natives.rs#L1293) |
| `class.maxWidth` | maxWidth | Handled | — | [natives.rs:1293](../../crates/crysirror-krkr/src/natives.rs#L1293) |
| `class.minHeight` | minHeight | Handled | — | [natives.rs:1293](../../crates/crysirror-krkr/src/natives.rs#L1293) |
| `class.minWidth` | minWidth | Handled | — | [natives.rs:1293](../../crates/crysirror-krkr/src/natives.rs#L1293) |
| `class.setMaxSize` | setMaxSize | Handled | — | [natives.rs:1308](../../crates/crysirror-krkr/src/natives.rs#L1308) |
| `class.setMinSize` | setMinSize | Handled | — | [natives.rs:1308](../../crates/crysirror-krkr/src/natives.rs#L1308) |
| `class.showScrollBars` | showScrollBars | Handled | — | [natives.rs:1266](../../crates/crysirror-krkr/src/natives.rs#L1266) |
| `class.top` | top | Handled | — | [natives.rs:1389](../../crates/crysirror-krkr/src/natives.rs#L1389) |
| `class.zoomDenom` | zoomDenom | Handled | — | [natives.rs:1365](../../crates/crysirror-krkr/src/natives.rs#L1365) |
| `class.zoomNumer` | zoomNumer | Handled | — | [natives.rs:1365](../../crates/crysirror-krkr/src/natives.rs#L1365) |

## Registered TJS native APIs / natives / methods

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.add` | add | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.addAutoPath` | addAutoPath | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.addContinuousHandler` | addContinuousHandler | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.addFont` | addFont | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.adjustGamma` | adjustGamma | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.affineCopy` | affineCopy | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.assignImages` | assignImages | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.bringToFront` | bringToFront | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.chopStorageExt` | chopStorageExt | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.clipAlphaRect` | clipAlphaRect | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.close` | close | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.colorRect` | colorRect | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.confirm` | confirm | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.convertType` | convertType | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.copyAlphaToProvince` | copyAlphaToProvince | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.copyBottomBlueToTopAlpha` | copyBottomBlueToTopAlpha | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.copyRect` | copyRect | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.copyRightBlueToLeftAlpha` | copyRightBlueToLeftAlpha | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.createAppLock` | createAppLock | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.createUUID` | createUUID | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.doBoxBlur` | doBoxBlur | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.doCompact` | doCompact | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.doGrayScale` | doGrayScale | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.drawText` | drawText | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.eval` | eval | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.evalStorage` | evalStorage | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.exec` | exec | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.execStorage` | execStorage | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.exit` | exit | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.extractStorageExt` | extractStorageExt | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.extractStorageName` | extractStorageName | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.extractStoragePath` | extractStoragePath | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.fillAlpha` | fillAlpha | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.fillByProvince` | fillByProvince | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.fillRect` | fillRect | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.fillToProvince` | fillToProvince | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.finalize` | finalize | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.flipLR` | flipLR | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.flipUD` | flipUD | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.focus` | focus | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.freeImage` | freeImage | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getArgument` | getArgument | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getClassNames` | getClassNames | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getFullPath` | getFullPath | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getLayerAt` | getLayerAt | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getLocalName` | getLocalName | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getMainPixel` | getMainPixel | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getPlacedPath` | getPlacedPath | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getProvincePixel` | getProvincePixel | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getTickCount` | getTickCount | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.getTraceString` | getTraceString | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.hideMouseCursor` | hideMouseCursor | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.inform` | inform | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.isExistentStorage` | isExistentStorage | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.loadDataPack` | loadDataPack | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.loadImages` | loadImages | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.loadProvinceImage` | loadProvinceImage | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.logAsError` | logAsError | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.message` | message | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.notice` | notice | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onActivate` | onActivate | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onBlur` | onBlur | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onClick` | onClick | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onCloseQuery` | onCloseQuery | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onDeactivate` | onDeactivate | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onDisplayRotate` | onDisplayRotate | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onDoubleClick` | onDoubleClick | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onFileDrop` | onFileDrop | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onFocus` | onFocus | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onHintChanged` | onHintChanged | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onHitTest` | onHitTest | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onKeyDown` | onKeyDown | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onKeyPress` | onKeyPress | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onKeyUp` | onKeyUp | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMouseDown` | onMouseDown | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMouseEnter` | onMouseEnter | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMouseLeave` | onMouseLeave | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMouseMove` | onMouseMove | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMouseUp` | onMouseUp | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMouseWheel` | onMouseWheel | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onMultiTouch` | onMultiTouch | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onNodeDisabled` | onNodeDisabled | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onNodeEnabled` | onNodeEnabled | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onPaint` | onPaint | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onPopupHide` | onPopupHide | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onResize` | onResize | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onTimer` | onTimer | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onTouchDown` | onTouchDown | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onTouchMove` | onTouchMove | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onTouchRotate` | onTouchRotate | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onTouchScaling` | onTouchScaling | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.onTouchUp` | onTouchUp | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.operateAffine` | operateAffine | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.operateRect` | operateRect | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.operateStretch` | operateStretch | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.overwrapRect` | overwrapRect | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.piledCopy` | piledCopy | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.readRegValue` | readRegValue | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.recreate` | recreate | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.registerHotKey` | registerHotKey | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.releaseCapture` | releaseCapture | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.remove` | remove | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.removeAutoPath` | removeAutoPath | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.removeContinuousHandler` | removeContinuousHandler | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.removeMode` | removeMode | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.saveLayerImage` | saveLayerImage | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.searchCD` | searchCD | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.sendToBack` | sendToBack | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setArgument` | setArgument | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setCallMissing` | setCallMissing | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setClip` | setClip | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setDefaultPath` | setDefaultPath | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setImagePos` | setImagePos | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setImageSize` | setImageSize | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setInnerSize` | setInnerSize | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setLayerPos` | setLayerPos | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setMainPixel` | setMainPixel | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setMaskRegion` | setMaskRegion | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setMode` | setMode | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setPos` | setPos | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setSize` | setSize | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setSizeToImageSize` | setSizeToImageSize | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.setZoom` | setZoom | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.shellExecute` | shellExecute | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.showModal` | showModal | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.shrinkCopy` | shrinkCopy | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.shrinkCopyFast` | shrinkCopyFast | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.startLogToFile` | startLogToFile | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.stretchCopy` | stretchCopy | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.terminate` | terminate | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.toActualColor` | toActualColor | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.touchImages` | touchImages | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.unregisterHotKey` | unregisterHotKey | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |
| `h.update` | update | Handled | — | [natives.rs:138](../../crates/crysirror-krkr/src/natives.rs#L138) |

## Registered TJS native APIs / natives / properties

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.absolute` | absolute | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.absoluteOrderMode` | absoluteOrderMode | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.appDataPath` | appDataPath | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.capacity` | capacity | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.children` | children | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.clipHeight` | clipHeight | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.clipLeft` | clipLeft | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.clipTop` | clipTop | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.clipWidth` | clipWidth | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.dataPath` | dataPath | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.desktopHeight` | desktopHeight | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.desktopLeft` | desktopLeft | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.desktopTop` | desktopTop | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.desktopWidth` | desktopWidth | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.enabled` | enabled | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.exeName` | exeName | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.exePath` | exePath | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.focused` | focused | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.hasImage` | hasImage | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.height` | height | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.hint` | hint | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.ignoreHintSensing` | ignoreHintSensing | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.imageHeight` | imageHeight | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.imageLeft` | imageLeft | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.imageModified` | imageModified | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.imageTop` | imageTop | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.imageWidth` | imageWidth | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.innerHeight` | innerHeight | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.innerWidth` | innerWidth | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.interval` | interval | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.isPrimary` | isPrimary | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.left` | left | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.menu` | menu | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.mode` | mode | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.nodeEnabled` | nodeEnabled | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.nodeVisible` | nodeVisible | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.numChildren` | numChildren | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.opacity` | opacity | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.order` | order | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.osName` | osName | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.parent` | parent | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.personalPath` | personalPath | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.platformName` | platformName | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.primaryLayer` | primaryLayer | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.screenHeight` | screenHeight | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.screenWidth` | screenWidth | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.showParentHint` | showParentHint | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.top` | top | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.versionInformation` | versionInformation | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.versionString` | versionString | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.visible` | visible | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.width` | width | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |
| `h.window` | window | Handled | — | [natives.rs:149](../../crates/crysirror-krkr/src/natives.rs#L149) |

## Registered TJS native APIs / offline_plugins / install_draw_device

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.finalize` | finalize | Handled | — | [offline_plugins.rs:185](../../crates/crysirror-krkr/src/offline_plugins.rs#L185) |

## Registered TJS native APIs / offline_plugins / install_steam

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.achievementsCount` | achievementsCount | Unsupported | Steam.{name} is read-only | [offline_plugins.rs:124](../../crates/crysirror-krkr/src/offline_plugins.rs#L124) |
| `class.clearAchievement` | clearAchievement | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.cloudEnabled` | cloudEnabled | Handled | — | [offline_plugins.rs:129](../../crates/crysirror-krkr/src/offline_plugins.rs#L129) |
| `class.cloudFileCount` | cloudFileCount | Unsupported | Steam.{name} is read-only | [offline_plugins.rs:124](../../crates/crysirror-krkr/src/offline_plugins.rs#L124) |
| `class.copyCloudFile` | copyCloudFile | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.deleteCloudFile` | deleteCloudFile | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.getAchievement` | getAchievement | Handled | — | [offline_plugins.rs:111](../../crates/crysirror-krkr/src/offline_plugins.rs#L111) |
| `class.getCloudFileInfo` | getCloudFileInfo | Handled | — | [offline_plugins.rs:115](../../crates/crysirror-krkr/src/offline_plugins.rs#L115) |
| `class.getCloudQuota` | getCloudQuota | Handled | — | [offline_plugins.rs:113](../../crates/crysirror-krkr/src/offline_plugins.rs#L113) |
| `class.getLanguage` | getLanguage | Handled | — | [offline_plugins.rs:117](../../crates/crysirror-krkr/src/offline_plugins.rs#L117) |
| `class.hookBroadcasting` | hookBroadcasting | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.hookScreenshots` | hookScreenshots | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.initializeSteamAPI` | initializeSteamAPI | Handled | — | [offline_plugins.rs:106](../../crates/crysirror-krkr/src/offline_plugins.rs#L106) |
| `class.initialized` | initialized | Unsupported | Steam.initialized is read-only | [offline_plugins.rs:120](../../crates/crysirror-krkr/src/offline_plugins.rs#L120) |
| `class.isBroadcasting` | isBroadcasting | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.requestInitialize` | requestInitialize | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.restartAppIfNecessary` | restartAppIfNecessary | Handled | — | [offline_plugins.rs:98](../../crates/crysirror-krkr/src/offline_plugins.rs#L98) |
| `class.setAchievement` | setAchievement | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.triggerScreenshot` | triggerScreenshot | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |
| `class.writeScreenshot` | writeScreenshot | Handled | — | [offline_plugins.rs:96](../../crates/crysirror-krkr/src/offline_plugins.rs#L96) |

## Registered TJS native APIs / offline_plugins / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.close_ime` | close_ime | Handled | — | [offline_plugins.rs:43](../../crates/crysirror-krkr/src/offline_plugins.rs#L43) |
| `h.count` | count | Handled | — | [offline_plugins.rs:452](../../crates/crysirror-krkr/src/offline_plugins.rs#L452) |
| `h.finalize` | finalize | Handled | — | [offline_plugins.rs:45](../../crates/crysirror-krkr/src/offline_plugins.rs#L45) |
| `h.getController` | getController | Handled | — | [offline_plugins.rs:448](../../crates/crysirror-krkr/src/offline_plugins.rs#L448) |
| `h.initialize` | initialize | Handled | — | [offline_plugins.rs:437](../../crates/crysirror-krkr/src/offline_plugins.rs#L437) |
| `h.launch_ime` | launch_ime | Handled | — | [offline_plugins.rs:43](../../crates/crysirror-krkr/src/offline_plugins.rs#L43) |
| `h.new_tab` | new_tab | Handled | — | [offline_plugins.rs:43](../../crates/crysirror-krkr/src/offline_plugins.rs#L43) |
| `h.new_window` | new_window | Handled | — | [offline_plugins.rs:43](../../crates/crysirror-krkr/src/offline_plugins.rs#L43) |
| `h.open_store` | open_store | Handled | — | [offline_plugins.rs:43](../../crates/crysirror-krkr/src/offline_plugins.rs#L43) |
| `h.update` | update | Handled | — | [offline_plugins.rs:437](../../crates/crysirror-krkr/src/offline_plugins.rs#L437) |

## Registered TJS native APIs / offline_plugins / ole_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.addEvent` | addEvent | Handled | — | [offline_plugins.rs:265](../../crates/crysirror-krkr/src/offline_plugins.rs#L265) |
| `h.finalize` | finalize | Handled | — | [offline_plugins.rs:287](../../crates/crysirror-krkr/src/offline_plugins.rs#L287) |
| `h.get` | get | Unsupported | Unknown failure : FFFFFFFF | [offline_plugins.rs:256](../../crates/crysirror-krkr/src/offline_plugins.rs#L256) |
| `h.getConstant` | getConstant | Handled | — | [offline_plugins.rs:277](../../crates/crysirror-krkr/src/offline_plugins.rs#L277) |
| `h.height` | height | Handled | — | [offline_plugins.rs:306](../../crates/crysirror-krkr/src/offline_plugins.rs#L306) |
| `h.invoke` | invoke | Unsupported | Unknown failure : FFFFFFFF | [offline_plugins.rs:256](../../crates/crysirror-krkr/src/offline_plugins.rs#L256) |
| `h.isValidWindow` | isValidWindow | Unsupported | ActiveX.isValidWindow is read-only | [offline_plugins.rs:322](../../crates/crysirror-krkr/src/offline_plugins.rs#L322) |
| `h.left` | left | Handled | — | [offline_plugins.rs:306](../../crates/crysirror-krkr/src/offline_plugins.rs#L306) |
| `h.missing` | missing | Handled | — | [offline_plugins.rs:261](../../crates/crysirror-krkr/src/offline_plugins.rs#L261) |
| `h.set` | set | Unsupported | Unknown failure : FFFFFFFF | [offline_plugins.rs:256](../../crates/crysirror-krkr/src/offline_plugins.rs#L256) |
| `h.setExternalUI` | setExternalUI | Handled | — | [offline_plugins.rs:291](../../crates/crysirror-krkr/src/offline_plugins.rs#L291) |
| `h.setPos` | setPos | Handled | — | [offline_plugins.rs:296](../../crates/crysirror-krkr/src/offline_plugins.rs#L296) |
| `h.setSize` | setSize | Handled | — | [offline_plugins.rs:296](../../crates/crysirror-krkr/src/offline_plugins.rs#L296) |
| `h.top` | top | Handled | — | [offline_plugins.rs:306](../../crates/crysirror-krkr/src/offline_plugins.rs#L306) |
| `h.visible` | visible | Handled | — | [offline_plugins.rs:321](../../crates/crysirror-krkr/src/offline_plugins.rs#L321) |
| `h.width` | width | Handled | — | [offline_plugins.rs:306](../../crates/crysirror-krkr/src/offline_plugins.rs#L306) |

## Registered TJS native APIs / offline_plugins / refresh

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `pad.leftVibration` | leftVibration | Handled | — | [offline_plugins.rs:394](../../crates/crysirror-krkr/src/offline_plugins.rs#L394) |
| `pad.rightVibration` | rightVibration | Handled | — | [offline_plugins.rs:394](../../crates/crysirror-krkr/src/offline_plugins.rs#L394) |

## Registered TJS native APIs / ole / bind

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.get` | get | Handled | — | [ole.rs:215](../../crates/crysirror-krkr/src/ole.rs#L215) |
| `h.invoke` | invoke | Handled | — | [ole.rs:215](../../crates/crysirror-krkr/src/ole.rs#L215) |
| `h.set` | set | Handled | — | [ole.rs:215](../../crates/crysirror-krkr/src/ole.rs#L215) |
| `h.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [ole.rs:193](../../crates/crysirror-krkr/src/ole.rs#L193) |

## Registered TJS native APIs / ole / collection

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.Item` | Item | Handled | — | [ole.rs:559](../../crates/crysirror-krkr/src/ole.rs#L559) |

## Registered TJS native APIs / ole / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.createActiveXClass` | createActiveXClass | Handled | — | [ole.rs:70](../../crates/crysirror-krkr/src/ole.rs#L70) |
| `scripts.createOleClass` | createOleClass | Handled | — | [ole.rs:70](../../crates/crysirror-krkr/src/ole.rs#L70) |

## Registered TJS native APIs / ole / instance_property

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [ole.rs:25](../../crates/crysirror-krkr/src/ole.rs#L25) |

## Registered TJS native APIs / packinone / install_data_pack

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `target.loadDataPack` | loadDataPack | Handled | — | [packinone.rs:126](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L126) |
| `target.makeDataPackDigest` | makeDataPackDigest | Handled | — | [packinone.rs:124](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L124) |
| `target.makeDataPackThumb` | makeDataPackThumb | Handled | — | [packinone.rs:123](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L123) |
| `target.saveDataPack` | saveDataPack | Handled | — | [packinone.rs:122](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L122) |

## Registered TJS native APIs / packinone / install_storages_octet

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `storages.loadOctet` | loadOctet | Handled | — | [packinone.rs:56](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L56) |
| `storages.saveOctet` | saveOctet | Handled | — | [packinone.rs:55](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L55) |

## Registered TJS native APIs / plugins / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `global.CanLoadPlugin` | CanLoadPlugin | Handled | — | [plugins.rs:279](../../crates/crysirror-krkr/src/plugins.rs#L279) |

## Registered TJS native APIs / pointer / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.cursor` | cursor | Handled | — | [pointer.rs:66](../../crates/crysirror-krkr/src/pointer.rs#L66) |
| `c.cursorX` | cursorX | Handled | — | [pointer.rs:116](../../crates/crysirror-krkr/src/pointer.rs#L116) |
| `c.cursorY` | cursorY | Handled | — | [pointer.rs:116](../../crates/crysirror-krkr/src/pointer.rs#L116) |

## Registered TJS native APIs / progress / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.doProgress` | doProgress | Handled | — | [progress.rs:192](../../crates/crysirror-krkr/src/progress.rs#L192) |
| `class.endProgress` | endProgress | Handled | — | [progress.rs:193](../../crates/crysirror-krkr/src/progress.rs#L193) |
| `class.startProgress` | startProgress | Handled | — | [progress.rs:191](../../crates/crysirror-krkr/src/progress.rs#L191) |

## Registered TJS native APIs / protect_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `storages.archiveUniqueKey` | archiveUniqueKey | Handled | — | [protect_plugin.rs:196](../../crates/crysirror-krkr/src/protect_plugin.rs#L196) |

## Registered TJS native APIs / psbfile_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.root` | root | Handled | — | [psbfile_plugin.rs:121](../../crates/crysirror-krkr/src/psbfile_plugin.rs#L121) |

## Registered TJS native APIs / psd_plugin / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.channels` | channels | Unsupported | PSD.{name} is read-only | [psd_plugin.rs:488](../../crates/crysirror-krkr/src/psd_plugin.rs#L488) |
| `h.clearStorageCache` | clearStorageCache | Handled | — | [psd_plugin.rs:472](../../crates/crysirror-krkr/src/psd_plugin.rs#L472) |
| `h.color_mode` | color_mode | Unsupported | PSD.{name} is read-only | [psd_plugin.rs:488](../../crates/crysirror-krkr/src/psd_plugin.rs#L488) |
| `h.depth` | depth | Unsupported | PSD.{name} is read-only | [psd_plugin.rs:488](../../crates/crysirror-krkr/src/psd_plugin.rs#L488) |
| `h.getBlend` | getBlend | Handled | — | [psd_plugin.rs:522](../../crates/crysirror-krkr/src/psd_plugin.rs#L522) |
| `h.getGuides` | getGuides | Handled | — | [psd_plugin.rs:547](../../crates/crysirror-krkr/src/psd_plugin.rs#L547) |
| `h.getLayerComp` | getLayerComp | Handled | — | [psd_plugin.rs:597](../../crates/crysirror-krkr/src/psd_plugin.rs#L597) |
| `h.getLayerData` | getLayerData | Handled | — | [psd_plugin.rs:513](../../crates/crysirror-krkr/src/psd_plugin.rs#L513) |
| `h.getLayerDataMask` | getLayerDataMask | Handled | — | [psd_plugin.rs:519](../../crates/crysirror-krkr/src/psd_plugin.rs#L519) |
| `h.getLayerDataRaw` | getLayerDataRaw | Handled | — | [psd_plugin.rs:516](../../crates/crysirror-krkr/src/psd_plugin.rs#L516) |
| `h.getLayerInfo` | getLayerInfo | Handled | — | [psd_plugin.rs:508](../../crates/crysirror-krkr/src/psd_plugin.rs#L508) |
| `h.getLayerName` | getLayerName | Handled | — | [psd_plugin.rs:503](../../crates/crysirror-krkr/src/psd_plugin.rs#L503) |
| `h.getLayerType` | getLayerType | Handled | — | [psd_plugin.rs:498](../../crates/crysirror-krkr/src/psd_plugin.rs#L498) |
| `h.getSlices` | getSlices | Handled | — | [psd_plugin.rs:560](../../crates/crysirror-krkr/src/psd_plugin.rs#L560) |
| `h.height` | height | Unsupported | PSD.{name} is read-only | [psd_plugin.rs:488](../../crates/crysirror-krkr/src/psd_plugin.rs#L488) |
| `h.layer_count` | layer_count | Unsupported | PSD.{name} is read-only | [psd_plugin.rs:488](../../crates/crysirror-krkr/src/psd_plugin.rs#L488) |
| `h.load` | load | Handled | — | [psd_plugin.rs:453](../../crates/crysirror-krkr/src/psd_plugin.rs#L453) |
| `h.width` | width | Unsupported | PSD.{name} is read-only | [psd_plugin.rs:488](../../crates/crysirror-krkr/src/psd_plugin.rs#L488) |

## Registered TJS native APIs / query / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.findMotion` | findMotion | Handled | — | [query.rs:393](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L393) |
| `c.findSource` | findSource | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.getCommandList` | getCommandList | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.getLayerGetter` | getLayerGetter | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.getLayerGetterList` | getLayerGetterList | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.getLayerMotion` | getLayerMotion | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.getLayerNames` | getLayerNames | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.getLayerSetter` | getLayerSetter | Handled | — | [query.rs:421](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L421) |
| `c.isExistMotion` | isExistMotion | Handled | — | [query.rs:393](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L393) |
| `c.modifyRoot` | modifyRoot | Handled | — | [query.rs:370](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L370) |
| `c.project` | project | Handled | — | [query.rs:357](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L357) |
| `c.releaseSyncWait` | releaseSyncWait | Handled | — | [query.rs:379](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L379) |
| `c.syncActive` | syncActive | Handled | — | [query.rs:333](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L333) |
| `c.syncWaiting` | syncWaiting | Handled | — | [query.rs:333](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L333) |
| `c.unloadUnusedTextures` | unloadUnusedTextures | Handled | — | [query.rs:388](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L388) |

## Registered TJS native APIs / query / setter

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.angleDeg` | angleDeg | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.angleRad` | angleRad | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.branchVisible` | branchVisible | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.flipX` | flipX | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.flipY` | flipY | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.left` | left | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.opacity` | opacity | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.setCoord` | setCoord | Handled | — | [query.rs:314](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L314) |
| `h.setFlip` | setFlip | Handled | — | [query.rs:314](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L314) |
| `h.setSlant` | setSlant | Handled | — | [query.rs:314](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L314) |
| `h.setZoom` | setZoom | Handled | — | [query.rs:314](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L314) |
| `h.slantX` | slantX | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.slantY` | slantY | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.top` | top | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.visible` | visible | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.x` | x | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.y` | y | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.zoomX` | zoomX | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |
| `h.zoomY` | zoomY | Handled | — | [query.rs:276](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L276) |

## Registered TJS native APIs / record / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `layer.getRecordImage` | getRecordImage | Handled | — | [record.rs:65](../../crates/crysirror-krkr/src/draw_plugin/record.rs#L65) |

## Registered TJS native APIs / record_plugins / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.secondPerKey` | secondPerKey | Handled | — | [record_plugins.rs:409](../../crates/crysirror-krkr/src/record_plugins.rs#L409) |
| `h.videoHeight` | videoHeight | Handled | — | [record_plugins.rs:409](../../crates/crysirror-krkr/src/record_plugins.rs#L409) |
| `h.videoQuality` | videoQuality | Handled | — | [record_plugins.rs:409](../../crates/crysirror-krkr/src/record_plugins.rs#L409) |
| `h.videoTimeRate` | videoTimeRate | Handled | — | [record_plugins.rs:409](../../crates/crysirror-krkr/src/record_plugins.rs#L409) |
| `h.videoTimeScale` | videoTimeScale | Handled | — | [record_plugins.rs:409](../../crates/crysirror-krkr/src/record_plugins.rs#L409) |
| `h.videoWidth` | videoWidth | Handled | — | [record_plugins.rs:409](../../crates/crysirror-krkr/src/record_plugins.rs#L409) |

## Registered TJS native APIs / resource_rw / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.{op}` | {op} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [resource_rw.rs:393](../../crates/crysirror-krkr/src/resource_rw.rs#L393) |

## Registered TJS native APIs / resources / install_texture

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.stretchType` | stretchType | Handled | — | [resources.rs:433](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L433) |
| `c.wrapModeHorizontal` | wrapModeHorizontal | Handled | — | [resources.rs:433](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L433) |
| `c.wrapModeVertical` | wrapModeVertical | Handled | — | [resources.rs:433](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L433) |

## Registered TJS native APIs / resources / install_vertex_binder

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.componentCount` | componentCount | Handled | — | [resources.rs:946](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L946) |
| `c.normalize` | normalize | Handled | — | [resources.rs:946](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L946) |
| `c.offset` | offset | Handled | — | [resources.rs:946](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L946) |
| `c.stride` | stride | Handled | — | [resources.rs:946](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L946) |

## Registered TJS native APIs / resources / shader_ctor

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.{&name}` | {&name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [resources.rs:640](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L640) |

## Registered TJS native APIs / richtext_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `rich.registerCollection` | registerCollection | Handled | — | [richtext_plugin.rs:1319](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1319) |
| `rich.registerFont` | registerFont | Handled | — | [richtext_plugin.rs:1313](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1313) |
| `rich.registerLocale` | registerLocale | Handled | — | [richtext_plugin.rs:1328](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1328) |
| `rich.registerVariableFont` | registerVariableFont | Handled | — | [richtext_plugin.rs:1314](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1314) |
| `rich.unregisterCollection` | unregisterCollection | Handled | — | [richtext_plugin.rs:1324](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1324) |
| `rich.unregisterFont` | unregisterFont | Handled | — | [richtext_plugin.rs:1315](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1315) |

## Registered TJS native APIs / richtext_plugin / setup

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.{k}` | {k} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [richtext_plugin.rs:266](../../crates/crysirror-krkr/src/richtext_plugin.rs#L266) |
| `h.{op}` | {op} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [richtext_plugin.rs:260](../../crates/crysirror-krkr/src/richtext_plugin.rs#L260) |

## Registered TJS native APIs / save_struct / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.saveStruct` | saveStruct | Handled | — | [save_struct.rs:18](../../crates/crysirror-krkr/src/save_struct.rs#L18) |

## Registered TJS native APIs / script_plugins / install_missing

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.__js_missing` | __js_missing | Handled | — | [script_plugins.rs:254](../../crates/crysirror-krkr/src/script_plugins.rs#L254) |

## Registered TJS native APIs / script_plugins / javascript

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.enableDebugJS` | enableDebugJS | Empty handler | Compatibility call returns void. Boa has no V8 debug agent. | [script_plugins.rs:411](../../crates/crysirror-krkr/src/script_plugins.rs#L411) |
| `scripts.execJS` | execJS | Handled | — | [script_plugins.rs:414](../../crates/crysirror-krkr/src/script_plugins.rs#L414) |
| `scripts.execStorageJS` | execStorageJS | Handled | — | [script_plugins.rs:414](../../crates/crysirror-krkr/src/script_plugins.rs#L414) |
| `scripts.processDebugJS` | processDebugJS | Empty handler | Compatibility call returns void. Boa has no V8 debug agent. | [script_plugins.rs:411](../../crates/crysirror-krkr/src/script_plugins.rs#L411) |

## Registered TJS native APIs / script_plugins / squirrel

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.callSQ` | callSQ | Handled | — | [script_plugins.rs:208](../../crates/crysirror-krkr/src/script_plugins.rs#L208) |
| `scripts.execSQ` | execSQ | Handled | — | [script_plugins.rs:208](../../crates/crysirror-krkr/src/script_plugins.rs#L208) |
| `scripts.execStorageSQ` | execStorageSQ | Handled | — | [script_plugins.rs:208](../../crates/crysirror-krkr/src/script_plugins.rs#L208) |
| `scripts.loadSQ` | loadSQ | Handled | — | [script_plugins.rs:208](../../crates/crysirror-krkr/src/script_plugins.rs#L208) |
| `scripts.loadStorageSQ` | loadStorageSQ | Handled | — | [script_plugins.rs:208](../../crates/crysirror-krkr/src/script_plugins.rs#L208) |

## Registered TJS native APIs / scripts_ex / install_scripts_ex

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.clone` | clone | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.equalStruct` | equalStruct | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.equalStructNumericLoose` | equalStructNumericLoose | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.foreach` | foreach | Handled | — | [scripts_ex.rs:135](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L135) |
| `scripts.getMD5HashString` | getMD5HashString | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.getObjectContext` | getObjectContext | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.getObjectCount` | getObjectCount | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.getObjectKeys` | getObjectKeys | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.isNullContext` | isNullContext | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |
| `scripts.rehash` | rehash | Handled | — | [scripts_ex.rs:121](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L121) |

## Registered TJS native APIs / sound / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.frequency` | frequency | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.globalVolume` | globalVolume | Handled | — | [sound.rs:610](../../crates/crysirror-krkr/src/sound.rs#L610) |
| `c.labels` | labels | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.looping` | looping | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.pan` | pan | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.paused` | paused | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.position` | position | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.samplePosition` | samplePosition | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.status` | status | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.totalSamples` | totalSamples | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.totalTime` | totalTime | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.useVisBuffer` | useVisBuffer | Handled | — | [sound.rs:312](../../crates/crysirror-krkr/src/sound.rs#L312) |
| `c.volume` | volume | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |
| `c.volume2` | volume2 | Handled | — | [sound.rs:470](../../crates/crysirror-krkr/src/sound.rs#L470) |

## Registered TJS native APIs / sound / install_phase_vocoder

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.finalize` | finalize | Handled | — | [sound.rs:246](../../crates/crysirror-krkr/src/sound.rs#L246) |
| `c.overlap` | overlap | Handled | — | [sound.rs:232](../../crates/crysirror-krkr/src/sound.rs#L232) |
| `c.window` | window | Handled | — | [sound.rs:218](../../crates/crysirror-krkr/src/sound.rs#L218) |

## Registered TJS native APIs / sq_data / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.compareSQ` | compareSQ | Handled | — | [sq_data.rs:101](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L101) |
| `h.registerSQ` | registerSQ | Handled | — | [sq_data.rs:72](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L72) |
| `h.saveSQ` | saveSQ | Handled | — | [sq_data.rs:39](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L39) |
| `h.toSQString` | toSQString | Handled | — | [sq_data.rs:39](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L39) |
| `h.unregisterSQ` | unregisterSQ | Handled | — | [sq_data.rs:72](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L72) |

## Registered TJS native APIs / sqlite_plugin / construct

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.begin` | begin | Handled | — | [sqlite_plugin.rs:392](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L392) |
| `h.commit` | commit | Handled | — | [sqlite_plugin.rs:392](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L392) |
| `h.errorCode` | errorCode | Unsupported | {name} read-only | [sqlite_plugin.rs:376](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L376) |
| `h.errorMessage` | errorMessage | Unsupported | {name} read-only | [sqlite_plugin.rs:376](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L376) |
| `h.exec` | exec | Handled | — | [sqlite_plugin.rs:392](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L392) |
| `h.execValue` | execValue | Handled | — | [sqlite_plugin.rs:392](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L392) |
| `h.lastInsertRowId` | lastInsertRowId | Unsupported | {name} read-only | [sqlite_plugin.rs:376](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L376) |
| `h.rollback` | rollback | Handled | — | [sqlite_plugin.rs:392](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L392) |

## Registered TJS native APIs / sqlite_plugin / construct_statement

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.bind` | bind | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.bindAt` | bindAt | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.close` | close | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.columnCount` | columnCount | Unsupported | {name} read-only | [sqlite_plugin.rs:488](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L488) |
| `h.count` | count | Unsupported | {name} read-only | [sqlite_plugin.rs:488](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L488) |
| `h.exec` | exec | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.get` | get | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.getName` | getName | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.getType` | getType | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.isNull` | isNull | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.missing` | missing | Handled | — | [sqlite_plugin.rs:465](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L465) |
| `h.open` | open | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.reset` | reset | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |
| `h.sql` | sql | Unsupported | {name} read-only | [sqlite_plugin.rs:488](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L488) |
| `h.step` | step | Handled | — | [sqlite_plugin.rs:507](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L507) |

## Registered TJS native APIs / storage_plugins / install_dirlist

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `global.getDirList` | getDirList | Handled | — | [storage_plugins.rs:166](../../crates/crysirror-krkr/src/storage_plugins.rs#L166) |

## Registered TJS native APIs / storage_plugins / install_fstat

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `storages.clearStorageCaches` | clearStorageCaches | Handled | — | [storage_plugins.rs:153](../../crates/crysirror-krkr/src/storage_plugins.rs#L153) |
| `storages.dirlist` | dirlist | Handled | — | [storage_plugins.rs:93](../../crates/crysirror-krkr/src/storage_plugins.rs#L93) |
| `storages.isExistentDirectory` | isExistentDirectory | Handled | — | [storage_plugins.rs:110](../../crates/crysirror-krkr/src/storage_plugins.rs#L110) |

## Registered TJS native APIs / storage_plugins / install_save_struct

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `array.save2` | save2 | Handled | — | [storage_plugins.rs:21](../../crates/crysirror-krkr/src/storage_plugins.rs#L21) |
| `class.saveStruct2` | saveStruct2 | Handled | — | [storage_plugins.rs:79](../../crates/crysirror-krkr/src/storage_plugins.rs#L79) |
| `class.toStructString` | toStructString | Handled | — | [storage_plugins.rs:79](../../crates/crysirror-krkr/src/storage_plugins.rs#L79) |

## Registered TJS native APIs / storage_plugins / install_temporaries

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.entry` | entry | Handled | — | [storage_plugins.rs:243](../../crates/crysirror-krkr/src/storage_plugins.rs#L243) |
| `h.entryFolder` | entryFolder | Handled | — | [storage_plugins.rs:243](../../crates/crysirror-krkr/src/storage_plugins.rs#L243) |
| `storages.createDirectory` | createDirectory | Handled | — | [storage_plugins.rs:275](../../crates/crysirror-krkr/src/storage_plugins.rs#L275) |
| `storages.createDirectoryNoNormalize` | createDirectoryNoNormalize | Handled | — | [storage_plugins.rs:275](../../crates/crysirror-krkr/src/storage_plugins.rs#L275) |
| `storages.exportFile` | exportFile | Handled | — | [storage_plugins.rs:288](../../crates/crysirror-krkr/src/storage_plugins.rs#L288) |
| `storages.getTemporaryName` | getTemporaryName | Unsupported | temporary name budget | [storage_plugins.rs:213](../../crates/crysirror-krkr/src/storage_plugins.rs#L213) |
| `storages.removeDirectory` | removeDirectory | Handled | — | [storage_plugins.rs:275](../../crates/crysirror-krkr/src/storage_plugins.rs#L275) |
| `storages.truncateFile` | truncateFile | Handled | — | [storage_plugins.rs:301](../../crates/crysirror-krkr/src/storage_plugins.rs#L301) |

## Registered TJS native APIs / surfaces / define_class

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.finalize` | finalize | Handled | — | [surfaces.rs:59](../../crates/crysirror-krkr/src/surfaces.rs#L59) |

## Registered TJS native APIs / system_ex / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `layer.fetchImageSize` | fetchImageSize | Handled | — | [system_ex.rs:49](../../crates/crysirror-krkr/src/system_ex.rs#L49) |
| `system.commandExecute` | commandExecute | Handled | — | [system_ex.rs:36](../../crates/crysirror-krkr/src/system_ex.rs#L36) |
| `system.setDpiAwareness` | setDpiAwareness | Handled | — | [system_ex.rs:26](../../crates/crysirror-krkr/src/system_ex.rs#L26) |
| `system.waitForAppLock` | waitForAppLock | Handled | — | [system_ex.rs:23](../../crates/crysirror-krkr/src/system_ex.rs#L23) |

## Registered TJS native APIs / system_ex / install_plugin

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `system.addDllDirectory` | addDllDirectory | Handled | — | [system_ex.rs:351](../../crates/crysirror-krkr/src/system_ex.rs#L351) |
| `system.expandEnvString` | expandEnvString | Handled | — | [system_ex.rs:249](../../crates/crysirror-krkr/src/system_ex.rs#L249) |
| `system.getAboutString` | getAboutString | Handled | — | [system_ex.rs:252](../../crates/crysirror-krkr/src/system_ex.rs#L252) |
| `system.getKnownFolderPath` | getKnownFolderPath | Handled | — | [system_ex.rs:324](../../crates/crysirror-krkr/src/system_ex.rs#L324) |
| `system.getOSVersion` | getOSVersion | Handled | — | [system_ex.rs:323](../../crates/crysirror-krkr/src/system_ex.rs#L323) |
| `system.handleApplicationMessage` | handleApplicationMessage | Handled | — | [system_ex.rs:346](../../crates/crysirror-krkr/src/system_ex.rs#L346) |
| `system.processApplicationMessages` | processApplicationMessages | Handled | — | [system_ex.rs:346](../../crates/crysirror-krkr/src/system_ex.rs#L346) |
| `system.readEnvValue` | readEnvValue | Handled | — | [system_ex.rs:246](../../crates/crysirror-krkr/src/system_ex.rs#L246) |
| `system.removeDllDirectory` | removeDllDirectory | Handled | — | [system_ex.rs:352](../../crates/crysirror-krkr/src/system_ex.rs#L352) |
| `system.setDefaultDllDirectories` | setDefaultDllDirectories | Handled | — | [system_ex.rs:350](../../crates/crysirror-krkr/src/system_ex.rs#L350) |
| `system.urldecode` | urldecode | Handled | — | [system_ex.rs:285](../../crates/crysirror-krkr/src/system_ex.rs#L285) |
| `system.urlencode` | urlencode | Handled | — | [system_ex.rs:272](../../crates/crysirror-krkr/src/system_ex.rs#L272) |
| `system.writeEnvValue` | writeEnvValue | Handled | — | [system_ex.rs:257](../../crates/crysirror-krkr/src/system_ex.rs#L257) |
| `system.writeRegValue` | writeRegValue | Handled | — | [system_ex.rs:306](../../crates/crysirror-krkr/src/system_ex.rs#L306) |

## Registered TJS native APIs / system_plugins / install_lang_name

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `system.getCurrentLocaleName` | getCurrentLocaleName | Handled | — | [system_plugins.rs:25](../../crates/crysirror-krkr/src/system_plugins.rs#L25) |
| `system.getCurrentUILangName` | getCurrentUILangName | Handled | — | [system_plugins.rs:25](../../crates/crysirror-krkr/src/system_plugins.rs#L25) |

## Registered TJS native APIs / text / open

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.Close` | Close | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.Read` | Read | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.ReadAll` | ReadAll | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.ReadLine` | ReadLine | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.Skip` | Skip | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.SkipLine` | SkipLine | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.Write` | Write | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.WriteBlankLines` | WriteBlankLines | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.WriteLine` | WriteLine | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |
| `h.finalize` | finalize | Handled | — | [text.rs:219](../../crates/crysirror-krkr/src/ole/text.rs#L219) |

## Registered TJS native APIs / text_render_plugin / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.fontScale` | fontScale | Handled | — | [text_render_plugin.rs:353](../../crates/crysirror-krkr/src/text_render_plugin.rs#L353) |
| `c.maxScrollLine` | maxScrollLine | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.maxScrollOffset` | maxScrollOffset | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderBottom` | renderBottom | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderCount` | renderCount | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderDelay` | renderDelay | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderLeft` | renderLeft | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderLines` | renderLines | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderOver` | renderOver | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderRight` | renderRight | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderText` | renderText | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.renderTop` | renderTop | Handled | — | [text_render_plugin.rs:379](../../crates/crysirror-krkr/src/text_render_plugin.rs#L379) |
| `c.timeScale` | timeScale | Handled | — | [text_render_plugin.rs:353](../../crates/crysirror-krkr/src/text_render_plugin.rs#L353) |
| `c.vertical` | vertical | Handled | — | [text_render_plugin.rs:353](../../crates/crysirror-krkr/src/text_render_plugin.rs#L353) |

## Registered TJS native APIs / tft_save / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `layer.glyphCharset` | glyphCharset | Handled | — | [tft_save.rs:235](../../crates/crysirror-krkr/src/tft_save.rs#L235) |
| `layer.renderGlyph` | renderGlyph | Handled | — | [tft_save.rs:233](../../crates/crysirror-krkr/src/tft_save.rs#L233) |
| `layer.setGlyphInfo` | setGlyphInfo | Handled | — | [tft_save.rs:233](../../crates/crysirror-krkr/src/tft_save.rs#L233) |
| `sys.loadPreRenderedFont` | loadPreRenderedFont | Handled | — | [tft_save.rs:226](../../crates/crysirror-krkr/src/tft_save.rs#L226) |
| `sys.modifyPreRenderedFont` | modifyPreRenderedFont | Handled | — | [tft_save.rs:229](../../crates/crysirror-krkr/src/tft_save.rs#L229) |
| `sys.savePreRenderedFont` | savePreRenderedFont | Handled | — | [tft_save.rs:225](../../crates/crysirror-krkr/src/tft_save.rs#L225) |

## Registered TJS native APIs / threads / fork

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.cancelWait` | cancelWait | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.exit` | exit | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.getCurrentTick` | getCurrentTick | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.getExitCode` | getExitCode | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.getStatus` | getStatus | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.run` | run | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.stop` | stop | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |
| `h.wait` | wait | Handled | — | [threads.rs:202](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L202) |

## Registered TJS native APIs / threads / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `scripts.driveSQ` | driveSQ | Handled | — | [threads.rs:372](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L372) |
| `scripts.forkSQ` | forkSQ | Handled | — | [threads.rs:358](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L358) |
| `scripts.forkStorageSQ` | forkStorageSQ | Handled | — | [threads.rs:358](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L358) |
| `scripts.getThreadCountSQ` | getThreadCountSQ | Handled | — | [threads.rs:363](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L363) |
| `scripts.threadCountSQ` | threadCountSQ | Handled | — | [threads.rs:366](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L366) |
| `scripts.triggerSQ` | triggerSQ | Handled | — | [threads.rs:390](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L390) |

## Registered TJS native APIs / three / create

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.render` | render | Handled | — | [three.rs:496](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L496) |
| `h.setClearColor` | setClearColor | Handled | — | [three.rs:490](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L490) |
| `h.setMap` | setMap | Handled | — | [three.rs:479](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L479) |
| `h.{op}` | {op} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [three.rs:455](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L455) |

## Registered TJS native APIs / three / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `global.textureFromLayer` | textureFromLayer | Handled | — | [three.rs:532](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L532) |

## Registered TJS native APIs / three / new_vec

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.add` | add | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.copy` | copy | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.cross` | cross | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.divideScalar` | divideScalar | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.dot` | dot | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.equals` | equals | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.length` | length | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.lengthSq` | lengthSq | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.lerp` | lerp | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.multiplyScalar` | multiplyScalar | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.negate` | negate | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.normalize` | normalize | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.set` | set | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.setScalar` | setScalar | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |
| `h.sub` | sub | Handled | — | [three.rs:58](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L58) |

## Registered TJS native APIs / three / node

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.add` | add | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.clear` | clear | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.lookAt` | lookAt | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.remove` | remove | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.removeFromParent` | removeFromParent | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.rotateX` | rotateX | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.rotateY` | rotateY | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.rotateZ` | rotateZ | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.setPosition` | setPosition | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.setRotation` | setRotation | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.setScale` | setScale | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.translateX` | translateX | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.translateY` | translateY | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |
| `h.translateZ` | translateZ | Handled | — | [three.rs:156](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L156) |

## Registered TJS native APIs / transitions / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.inTransition` | inTransition | Handled | — | [transitions.rs:51](../../crates/crysirror-krkr/src/transitions.rs#L51) |

## Registered TJS native APIs / video / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.enabledAudioStream` | enabledAudioStream | Handled | — | [video.rs:494](../../crates/crysirror-krkr/src/video.rs#L494) |
| `c.frame` | frame | Handled | — | [video.rs:508](../../crates/crysirror-krkr/src/video.rs#L508) |
| `c.numberOfAudioStream` | numberOfAudioStream | Handled | — | [video.rs:487](../../crates/crysirror-krkr/src/video.rs#L487) |
| `c.status` | status | Handled | — | [video.rs:520](../../crates/crysirror-krkr/src/video.rs#L520) |

## Registered TJS native APIs / view / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.angleDeg` | angleDeg | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.angleRad` | angleRad | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.captureCanvas` | captureCanvas | Handled | — | [view.rs:163](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L163) |
| `c.drawAffine` | drawAffine | Handled | — | [view.rs:175](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L175) |
| `c.flipX` | flipX | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.flipY` | flipY | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.setCameraOffset` | setCameraOffset | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.setCoord` | setCoord | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.setFlip` | setFlip | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.setRotate` | setRotate | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.setScale` | setScale | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.setSlant` | setSlant | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.setZoom` | setZoom | Handled | — | [view.rs:133](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L133) |
| `c.slantX` | slantX | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.slantY` | slantY | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.x` | x | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.y` | y | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.zoomX` | zoomX | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |
| `c.zoomY` | zoomY | Handled | — | [view.rs:106](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L106) |

## Registered TJS native APIs / wf_plugins / class

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.finalize` | finalize | Handled | — | [wf_plugins.rs:143](../../crates/crysirror-krkr/src/wf_plugins.rs#L143) |
| `c.interface` | interface | Handled | — | [wf_plugins.rs:137](../../crates/crysirror-krkr/src/wf_plugins.rs#L137) |

## Registered TJS native APIs / wf_plugins / osc_class

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.oscillator` | oscillator | Handled | — | [wf_plugins.rs:268](../../crates/crysirror-krkr/src/wf_plugins.rs#L268) |

## Registered TJS native APIs / wf_plugins / real_property

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.bands` | bands | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.damping` | damping | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.effectMix` | effectMix | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.extend` | extend | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.filtersPerBand` | filtersPerBand | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.formantShift` | formantShift | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.mode` | mode | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.reactionTime` | reactionTime | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.roomSize` | roomSize | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |
| `c.width` | width | Handled | — | [wf_plugins.rs:149](../../crates/crysirror-krkr/src/wf_plugins.rs#L149) |

## Registered TJS native APIs / win32_dialog / blob_constructor

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.ReferPointer` | ReferPointer | Handled | — | [win32_dialog.rs:619](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L619) |

## Registered TJS native APIs / win32_dialog / install_blob_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.getByte` | getByte | Handled | — | [win32_dialog.rs:656](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L656) |
| `handle.getDWord` | getDWord | Handled | — | [win32_dialog.rs:656](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L656) |
| `handle.getDWordLong` | getDWordLong | Handled | — | [win32_dialog.rs:669](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L669) |
| `handle.getText` | getText | Handled | — | [win32_dialog.rs:663](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L663) |
| `handle.getWord` | getWord | Handled | — | [win32_dialog.rs:656](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L656) |
| `handle.pointer` | pointer | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:651](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L651) |
| `handle.setByte` | setByte | Handled | — | [win32_dialog.rs:673](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L673) |
| `handle.setDWord` | setDWord | Handled | — | [win32_dialog.rs:673](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L673) |
| `handle.setDWordLong` | setDWordLong | Handled | — | [win32_dialog.rs:680](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L680) |
| `handle.setText` | setText | Handled | — | [win32_dialog.rs:673](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L673) |
| `handle.setWord` | setWord | Handled | — | [win32_dialog.rs:673](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L673) |

## Registered TJS native APIs / win32_dialog / install_dialog_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.bringToFront` | bringToFront | Handled | — | [win32_dialog.rs:284](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L284) |
| `handle.close` | close | Handled | — | [win32_dialog.rs:176](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L176) |
| `handle.closeProgress` | closeProgress | Handled | — | [win32_dialog.rs:284](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L284) |
| `handle.deleteAllTab` | deleteAllTab | Handled | — | [win32_dialog.rs:193](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L193) |
| `handle.deleteTab` | deleteTab | Handled | — | [win32_dialog.rs:242](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L242) |
| `handle.finalize` | finalize | Handled | — | [win32_dialog.rs:105](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L105) |
| `handle.getBaseUnits` | getBaseUnits | Handled | — | [win32_dialog.rs:287](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L287) |
| `handle.getClientRect` | getClientRect | Handled | — | [win32_dialog.rs:289](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L289) |
| `handle.getCurSel` | getCurSel | Handled | — | [win32_dialog.rs:193](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L193) |
| `handle.getItem` | getItem | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemClassName` | getItemClassName | Handled | — | [win32_dialog.rs:210](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L210) |
| `handle.getItemEnabled` | getItemEnabled | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemHeight` | getItemHeight | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemID` | getItemID | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemInt` | getItemInt | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemLeft` | getItemLeft | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemLong` | getItemLong | Handled | — | [win32_dialog.rs:242](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L242) |
| `handle.getItemText` | getItemText | Handled | — | [win32_dialog.rs:211](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L211) |
| `handle.getItemTop` | getItemTop | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getItemWidth` | getItemWidth | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.getPlacement` | getPlacement | Handled | — | [win32_dialog.rs:308](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L308) |
| `handle.getScrollInfo` | getScrollInfo | Handled | — | [win32_dialog.rs:202](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L202) |
| `handle.getWindowRect` | getWindowRect | Handled | — | [win32_dialog.rs:289](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L289) |
| `handle.insertTab` | insertTab | Handled | — | [win32_dialog.rs:270](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L270) |
| `handle.invalidateAll` | invalidateAll | Handled | — | [win32_dialog.rs:193](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L193) |
| `handle.invalidateRect` | invalidateRect | Handled | — | [win32_dialog.rs:242](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L242) |
| `handle.isExistentItem` | isExistentItem | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.loadResource` | loadResource | Handled | — | [win32_dialog.rs:113](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L113) |
| `handle.lockItemUpdate` | lockItemUpdate | Handled | — | [win32_dialog.rs:193](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L193) |
| `handle.makeTemplate` | makeTemplate | Handled | — | [win32_dialog.rs:114](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L114) |
| `handle.mapRect` | mapRect | Handled | — | [win32_dialog.rs:292](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L292) |
| `handle.maximize` | maximize | Handled | — | [win32_dialog.rs:316](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L316) |
| `handle.onCommand` | onCommand | Handled | — | [win32_dialog.rs:262](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L262) |
| `handle.onHScroll` | onHScroll | Handled | — | [win32_dialog.rs:262](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L262) |
| `handle.onInit` | onInit | Handled | — | [win32_dialog.rs:262](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L262) |
| `handle.onNotify` | onNotify | Handled | — | [win32_dialog.rs:222](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L222) |
| `handle.onSize` | onSize | Handled | — | [win32_dialog.rs:262](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L262) |
| `handle.onVScroll` | onVScroll | Handled | — | [win32_dialog.rs:262](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L262) |
| `handle.open` | open | Handled | — | [win32_dialog.rs:121](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L121) |
| `handle.openProgress` | openProgress | Handled | — | [win32_dialog.rs:193](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L193) |
| `handle.propSheetMessage` | propSheetMessage | Handled | — | [win32_dialog.rs:270](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L270) |
| `handle.restoreMaximize` | restoreMaximize | Handled | — | [win32_dialog.rs:316](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L316) |
| `handle.selectTab` | selectTab | Handled | — | [win32_dialog.rs:242](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L242) |
| `handle.sendItemMessage` | sendItemMessage | Handled | — | [win32_dialog.rs:117](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L117) |
| `handle.setActive` | setActive | Handled | — | [win32_dialog.rs:284](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L284) |
| `handle.setCurSel` | setCurSel | Handled | — | [win32_dialog.rs:242](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L242) |
| `handle.setItemBitmap` | setItemBitmap | Handled | — | [win32_dialog.rs:116](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L116) |
| `handle.setItemEnabled` | setItemEnabled | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.setItemFocus` | setItemFocus | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.setItemInt` | setItemInt | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.setItemLong` | setItemLong | Handled | — | [win32_dialog.rs:270](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L270) |
| `handle.setItemPos` | setItemPos | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.setItemSize` | setItemSize | Handled | — | [win32_dialog.rs:155](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L155) |
| `handle.setItemText` | setItemText | Handled | — | [win32_dialog.rs:229](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L229) |
| `handle.setMessageResult` | setMessageResult | Handled | — | [win32_dialog.rs:169](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L169) |
| `handle.setPlacement` | setPlacement | Handled | — | [win32_dialog.rs:309](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L309) |
| `handle.setPos` | setPos | Handled | — | [win32_dialog.rs:222](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L222) |
| `handle.setScrollInfo` | setScrollInfo | Handled | — | [win32_dialog.rs:169](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L169) |
| `handle.setSize` | setSize | Handled | — | [win32_dialog.rs:222](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L222) |
| `handle.show` | show | Handled | — | [win32_dialog.rs:169](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L169) |
| `handle.unlockItemUpdate` | unlockItemUpdate | Handled | — | [win32_dialog.rs:286](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L286) |

## Registered TJS native APIs / win32_dialog / install_dialog_statics

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `class.chooseColor` | chooseColor | Handled | — | [win32_dialog.rs:415](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L415) |
| `class.getOctetAddress` | getOctetAddress | Handled | — | [win32_dialog.rs:407](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L407) |
| `class.getStringAddress` | getStringAddress | Handled | — | [win32_dialog.rs:407](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L407) |
| `class.initCommonControls` | initCommonControls | Handled | — | [win32_dialog.rs:414](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L414) |
| `class.initCommonControlsEx` | initCommonControlsEx | Handled | — | [win32_dialog.rs:396](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L396) |
| `class.messageBox` | messageBox | Handled | — | [win32_dialog.rs:383](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L383) |
| `class.openPropertySheet` | openPropertySheet | Handled | — | [win32_dialog.rs:407](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L407) |

## Registered TJS native APIs / win32_dialog / install_draw_item_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.ctrlID` | ctrlID | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |
| `handle.ctrlType` | ctrlType | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |
| `handle.draw` | draw | Handled | — | [win32_dialog.rs:570](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L570) |
| `handle.hwndItem` | hwndItem | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |
| `handle.itemAction` | itemAction | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |
| `handle.itemData` | itemData | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |
| `handle.itemID` | itemID | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |
| `handle.itemRect` | itemRect | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:587](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L587) |
| `handle.itemState` | itemState | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:585](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L585) |

## Registered TJS native APIs / win32_dialog / install_header_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.store` | store | Handled | — | [win32_dialog.rs:525](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L525) |

## Registered TJS native APIs / win32_dialog / install_items_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.store` | store | Handled | — | [win32_dialog.rs:536](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L536) |

## Registered TJS native APIs / win32_dialog / install_notify_members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.code` | code | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:592](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L592) |
| `handle.getByte` | getByte | Handled | — | [win32_dialog.rs:597](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L597) |
| `handle.getDWord` | getDWord | Handled | — | [win32_dialog.rs:597](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L597) |
| `handle.getWord` | getWord | Handled | — | [win32_dialog.rs:597](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L597) |
| `handle.hwndFrom` | hwndFrom | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:592](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L592) |
| `handle.idFrom` | idFrom | Unsupported | WIN32Dialog: property is read-only | [win32_dialog.rs:592](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L592) |

## Registered TJS native APIs / win32_dialog / subclass_constructor

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `handle.finalize` | finalize | Handled | — | [win32_dialog.rs:519](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L519) |
| `instance.finalize` | finalize | Handled | — | [win32_dialog.rs:513](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L513) |

## Registered TJS native APIs / window / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `d.canvas` | canvas | Handled | — | [window.rs:50](../../crates/crysirror-krkr/src/gpu_canvas/window.rs#L50) |
| `d.dialogRendererHost` | dialogRendererHost | Handled | — | [window.rs:77](../../crates/crysirror-krkr/src/gpu_canvas/window.rs#L77) |
| `d.sdlVideoPresenterHost` | sdlVideoPresenterHost | Handled | — | [window.rs:77](../../crates/crysirror-krkr/src/gpu_canvas/window.rs#L77) |
| `d.texture` | texture | Handled | — | [window.rs:50](../../crates/crysirror-krkr/src/gpu_canvas/window.rs#L50) |
| `d.viewportBackgroundHost` | viewportBackgroundHost | Handled | — | [window.rs:77](../../crates/crysirror-krkr/src/gpu_canvas/window.rs#L77) |
| `d.window` | window | Handled | — | [window.rs:50](../../crates/crysirror-krkr/src/gpu_canvas/window.rs#L50) |

## Registered TJS native APIs / window_ex / install_native_unless_present

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `object.breathe` | breathe | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.bringAfter` | bringAfter | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.bringTo` | bringTo | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.clearGraphicCache` | clearGraphicCache | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.expandEnvString` | expandEnvString | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.focusMenuByKey` | focusMenuByKey | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getAboutString` | getAboutString | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getCPUType` | getCPUType | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getClientRect` | getClientRect | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getCursorPos` | getCursorPos | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getDisplayMonitors` | getDisplayMonitors | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getDoubleClickTime` | getDoubleClickTime | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getMonitorInfo` | getMonitorInfo | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getNormalRect` | getNormalRect | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getNotificationName` | getNotificationName | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getNotificationNum` | getNotificationNum | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getPlacement` | getPlacement | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getRect` | getRect | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getSystemMetrics` | getSystemMetrics | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.getWindowRect` | getWindowRect | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.isBreathing` | isBreathing | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.maximize` | maximize | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.minimize` | minimize | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.ncHitTest` | ncHitTest | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.popupEx` | popupEx | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.readEnvValue` | readEnvValue | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.registerExEvent` | registerExEvent | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.resetExSystemMenu` | resetExSystemMenu | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.resetWindowIcon` | resetWindowIcon | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.restoreMaximize` | restoreMaximize | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.sendToBack` | sendToBack | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setApplicationIcon` | setApplicationIcon | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setCursorPos` | setCursorPos | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setEvalErrorLog` | setEvalErrorLog | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setIconicPreview` | setIconicPreview | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setMessageHook` | setMessageHook | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setOverlayBitmap` | setOverlayBitmap | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setPlacement` | setPlacement | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setPos` | setPos | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.setWindowIcon` | setWindowIcon | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |
| `object.showRestore` | showRestore | Handled | — | [window_ex.rs:763](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L763) |

## Registered TJS native APIs / window_ex / install_property_unless_present

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `object.bmpChecked` | bmpChecked | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.bmpItem` | bmpItem | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.bmpUnchecked` | bmpUnchecked | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.disableMove` | disableMove | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.disableResize` | disableResize | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.enableNCMouseEvent` | enableNCMouseEvent | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.exSystemMenu` | exSystemMenu | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.maximizeBox` | maximizeBox | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.maximized` | maximized | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.minimizeBox` | minimizeBox | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.minimized` | minimized | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |
| `object.rightJustify` | rightJustify | Handled | — | [window_ex.rs:776](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L776) |

## Registered TJS native APIs / worker / install

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.abort` | abort | Handled | — | [worker.rs:243](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L243) |
| `h.errorCode` | errorCode | Handled | — | [worker.rs:235](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L235) |
| `h.select` | Present a choice | Handled | — | [worker.rs:243](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L243) |
| `h.selectResult` | selectResult | Handled | — | [worker.rs:235](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L235) |
| `h.state` | state | Handled | — | [worker.rs:235](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L235) |
| `h.update` | update | Handled | — | [worker.rs:243](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L243) |

## Registered TJS native APIs / wv_decoder / class

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `c.channels` | channels | Handled | — | [wv_decoder.rs:377](../../crates/crysirror-krkr/src/wv_decoder.rs#L377) |
| `c.close` | close | Handled | — | [wv_decoder.rs:209](../../crates/crysirror-krkr/src/wv_decoder.rs#L209) |
| `c.finalize` | finalize | Handled | — | [wv_decoder.rs:209](../../crates/crysirror-krkr/src/wv_decoder.rs#L209) |
| `c.foreach` | foreach | Handled | — | [wv_decoder.rs:238](../../crates/crysirror-krkr/src/wv_decoder.rs#L238) |
| `c.format` | format | Handled | — | [wv_decoder.rs:377](../../crates/crysirror-krkr/src/wv_decoder.rs#L377) |
| `c.frequency` | frequency | Handled | — | [wv_decoder.rs:377](../../crates/crysirror-krkr/src/wv_decoder.rs#L377) |
| `c.getLipSync` | getLipSync | Handled | — | [wv_decoder.rs:262](../../crates/crysirror-krkr/src/wv_decoder.rs#L262) |
| `c.getSample` | getSample | Handled | — | [wv_decoder.rs:215](../../crates/crysirror-krkr/src/wv_decoder.rs#L215) |
| `c.makeThumbnail` | makeThumbnail | Handled | — | [wv_decoder.rs:282](../../crates/crysirror-krkr/src/wv_decoder.rs#L282) |
| `c.open` | open | Handled | — | [wv_decoder.rs:202](../../crates/crysirror-krkr/src/wv_decoder.rs#L202) |
| `c.rawdata` | rawdata | Handled | — | [wv_decoder.rs:389](../../crates/crysirror-krkr/src/wv_decoder.rs#L389) |
| `c.samples` | samples | Handled | — | [wv_decoder.rs:377](../../crates/crysirror-krkr/src/wv_decoder.rs#L377) |
| `c.save` | save | Handled | — | [wv_decoder.rs:329](../../crates/crysirror-krkr/src/wv_decoder.rs#L329) |
| `c.setSample` | setSample | Handled | — | [wv_decoder.rs:222](../../crates/crysirror-krkr/src/wv_decoder.rs#L222) |
| `c.totalTime` | totalTime | Handled | — | [wv_decoder.rs:377](../../crates/crysirror-krkr/src/wv_decoder.rs#L377) |

## Registered TJS native APIs / xhr / members

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `h.abort` | abort | Handled | — | [xhr.rs:130](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L130) |
| `h.executeCallback` | executeCallback | Handled | — | [xhr.rs:138](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L138) |
| `h.getResponseHeader` | getResponseHeader | Handled | — | [xhr.rs:149](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L149) |
| `h.open` | open | Handled | — | [xhr.rs:44](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L44) |
| `h.printRequestHeaders` | printRequestHeaders | Handled | — | [xhr.rs:166](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L166) |
| `h.send` | send | Handled | — | [xhr.rs:113](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L113) |
| `h.setRequestHeader` | setRequestHeader | Handled | — | [xhr.rs:86](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L86) |
| `h.{name}` | {name} | Parameterized | Registration name supplied by the caller; inspect the linked registration function | [xhr.rs:183](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L183) |

## TJS2 VM opcodes

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `0x00 nop` | No-operation instruction | Empty handler | Original no-op status not established | [mod.rs:829](../../crates/crysirror-tjs2/src/vm/mod.rs#L829) |
| `0x01 const` | Load a constant | Handled | — | [mod.rs:830](../../crates/crysirror-tjs2/src/vm/mod.rs#L830) |
| `0x02 cp` | Copy a value | Handled | — | [mod.rs:854](../../crates/crysirror-tjs2/src/vm/mod.rs#L854) |
| `0x03 cl` | cl | Handled | — | [mod.rs:858](../../crates/crysirror-tjs2/src/vm/mod.rs#L858) |
| `0x04 ccl` | ccl | Handled | — | [mod.rs:859](../../crates/crysirror-tjs2/src/vm/mod.rs#L859) |
| `0x05 tt` | tt | Handled | — | [mod.rs:864](../../crates/crysirror-tjs2/src/vm/mod.rs#L864) |
| `0x06 tf` | tf | Handled | — | [mod.rs:865](../../crates/crysirror-tjs2/src/vm/mod.rs#L865) |
| `0x07 ceq` | ceq | Handled | — | [mod.rs:866](../../crates/crysirror-tjs2/src/vm/mod.rs#L866) |
| `0x08 cdeq` | cdeq | Handled | — | [mod.rs:871](../../crates/crysirror-tjs2/src/vm/mod.rs#L871) |
| `0x09 clt` | clt | Handled | — | [mod.rs:876](../../crates/crysirror-tjs2/src/vm/mod.rs#L876) |
| `0x0A cgt` | cgt | Handled | — | [mod.rs:881](../../crates/crysirror-tjs2/src/vm/mod.rs#L881) |
| `0x0B setf` | setf | Handled | — | [mod.rs:886](../../crates/crysirror-tjs2/src/vm/mod.rs#L886) |
| `0x0C setnf` | setnf | Handled | — | [mod.rs:887](../../crates/crysirror-tjs2/src/vm/mod.rs#L887) |
| `0x0D lnot` | lnot | Handled | — | [mod.rs:888](../../crates/crysirror-tjs2/src/vm/mod.rs#L888) |
| `0x0E nf` | nf | Handled | — | [mod.rs:892](../../crates/crysirror-tjs2/src/vm/mod.rs#L892) |
| `0x0F jf` | jf | Handled | — | [mod.rs:893](../../crates/crysirror-tjs2/src/vm/mod.rs#L893) |
| `0x10 jnf` | jnf | Handled | — | [mod.rs:898](../../crates/crysirror-tjs2/src/vm/mod.rs#L898) |
| `0x11 jmp` | jmp | Handled | — | [mod.rs:903](../../crates/crysirror-tjs2/src/vm/mod.rs#L903) |
| `0x12 inc` | inc | Handled | — | [mod.rs:904](../../crates/crysirror-tjs2/src/vm/mod.rs#L904) |
| `0x13 incpd` | incpd | Handled | — | [mod.rs:912](../../crates/crysirror-tjs2/src/vm/mod.rs#L912) |
| `0x14 incpi` | incpi | Handled | — | [mod.rs:912](../../crates/crysirror-tjs2/src/vm/mod.rs#L912) |
| `0x15 incp` | incp | Handled | — | [mod.rs:912](../../crates/crysirror-tjs2/src/vm/mod.rs#L912) |
| `0x16 dec` | dec | Handled | — | [mod.rs:904](../../crates/crysirror-tjs2/src/vm/mod.rs#L904) |
| `0x17 decpd` | decpd | Handled | — | [mod.rs:912](../../crates/crysirror-tjs2/src/vm/mod.rs#L912) |
| `0x18 decpi` | decpi | Handled | — | [mod.rs:912](../../crates/crysirror-tjs2/src/vm/mod.rs#L912) |
| `0x19 decp` | decp | Handled | — | [mod.rs:912](../../crates/crysirror-tjs2/src/vm/mod.rs#L912) |
| `0x1A lor` | lor | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x1B lorpd` | lorpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x1C lorpi` | lorpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x1D lorp` | lorp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x1E land` | land | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x1F landpd` | landpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x20 landpi` | landpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x21 landp` | landp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x22 bor` | bor | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x23 borpd` | borpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x24 borpi` | borpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x25 borp` | borp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x26 bxor` | bxor | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x27 bxorpd` | bxorpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x28 bxorpi` | bxorpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x29 bxorp` | bxorp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x2A band` | band | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x2B bandpd` | bandpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x2C bandpi` | bandpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x2D bandp` | bandp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x2E sar` | sar | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x2F sarpd` | sarpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x30 sarpi` | sarpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x31 sarp` | sarp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x32 sal` | sal | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x33 salpd` | salpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x34 salpi` | salpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x35 salp` | salp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x36 sr` | sr | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x37 srpd` | srpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x38 srpi` | srpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x39 srp` | srp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x3A add` | add | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x3B addpd` | addpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x3C addpi` | addpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x3D addp` | addp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x3E sub` | sub | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x3F subpd` | subpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x40 subpi` | subpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x41 subp` | subp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x42 mod` | mod | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x43 modpd` | modpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x44 modpi` | modpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x45 modp` | modp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x46 div` | div | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x47 divpd` | divpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x48 divpi` | divpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x49 divp` | divp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x4A idiv` | idiv | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x4B idivpd` | idivpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x4C idivpi` | idivpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x4D idivp` | idivp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x4E mul` | mul | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x4F mulpd` | mulpd | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x50 mulpi` | mulpi | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x51 mulp` | mulp | Handled | — | [mod.rs:913](../../crates/crysirror-tjs2/src/vm/mod.rs#L913) |
| `0x52 bnot` | bnot | Handled | — | [mod.rs:914](../../crates/crysirror-tjs2/src/vm/mod.rs#L914) |
| `0x53 typeof` | typeof | Handled | — | [mod.rs:918](../../crates/crysirror-tjs2/src/vm/mod.rs#L918) |
| `0x54 typeofd` | typeofd | Handled | — | [mod.rs:922](../../crates/crysirror-tjs2/src/vm/mod.rs#L922) |
| `0x55 typeofi` | typeofi | Handled | — | [mod.rs:926](../../crates/crysirror-tjs2/src/vm/mod.rs#L926) |
| `0x56 eval` | eval | Handled | — | [mod.rs:930](../../crates/crysirror-tjs2/src/vm/mod.rs#L930) |
| `0x57 eexp` | eexp | Handled | — | [mod.rs:930](../../crates/crysirror-tjs2/src/vm/mod.rs#L930) |
| `0x58 chkins` | chkins | Handled | — | [mod.rs:931](../../crates/crysirror-tjs2/src/vm/mod.rs#L931) |
| `0x59 asc` | asc | Handled | — | [mod.rs:936](../../crates/crysirror-tjs2/src/vm/mod.rs#L936) |
| `0x5A chr` | chr | Handled | — | [mod.rs:940](../../crates/crysirror-tjs2/src/vm/mod.rs#L940) |
| `0x5B num` | num | Handled | — | [mod.rs:944](../../crates/crysirror-tjs2/src/vm/mod.rs#L944) |
| `0x5C chs` | chs | Handled | — | [mod.rs:948](../../crates/crysirror-tjs2/src/vm/mod.rs#L948) |
| `0x5D inv` | inv | Handled | — | [mod.rs:952](../../crates/crysirror-tjs2/src/vm/mod.rs#L952) |
| `0x5E chkinv` | chkinv | Handled | — | [mod.rs:955](../../crates/crysirror-tjs2/src/vm/mod.rs#L955) |
| `0x5F int` | int | Handled | — | [mod.rs:962](../../crates/crysirror-tjs2/src/vm/mod.rs#L962) |
| `0x60 real` | real | Handled | — | [mod.rs:966](../../crates/crysirror-tjs2/src/vm/mod.rs#L966) |
| `0x61 str` | str | Handled | — | [mod.rs:970](../../crates/crysirror-tjs2/src/vm/mod.rs#L970) |
| `0x62 octet` | octet | Handled | — | [mod.rs:974](../../crates/crysirror-tjs2/src/vm/mod.rs#L974) |
| `0x63 call` | Call a function | Handled | — | [mod.rs:978](../../crates/crysirror-tjs2/src/vm/mod.rs#L978) |
| `0x64 calld` | Call a named property | Handled | — | [mod.rs:1015](../../crates/crysirror-tjs2/src/vm/mod.rs#L1015) |
| `0x65 calli` | Call an indexed property | Handled | — | [mod.rs:1053](../../crates/crysirror-tjs2/src/vm/mod.rs#L1053) |
| `0x66 new` | Construct an object | Handled | — | [mod.rs:978](../../crates/crysirror-tjs2/src/vm/mod.rs#L978) |
| `0x67 gpd` | gpd | Handled | — | [mod.rs:1091](../../crates/crysirror-tjs2/src/vm/mod.rs#L1091) |
| `0x68 spd` | spd | Handled | — | [mod.rs:1102](../../crates/crysirror-tjs2/src/vm/mod.rs#L1102) |
| `0x69 spde` | spde | Handled | — | [mod.rs:1102](../../crates/crysirror-tjs2/src/vm/mod.rs#L1102) |
| `0x6A spdeh` | spdeh | Handled | — | [mod.rs:1102](../../crates/crysirror-tjs2/src/vm/mod.rs#L1102) |
| `0x6B gpi` | gpi | Handled | — | [mod.rs:1114](../../crates/crysirror-tjs2/src/vm/mod.rs#L1114) |
| `0x6C spi` | spi | Handled | — | [mod.rs:1125](../../crates/crysirror-tjs2/src/vm/mod.rs#L1125) |
| `0x6D spie` | spie | Handled | — | [mod.rs:1125](../../crates/crysirror-tjs2/src/vm/mod.rs#L1125) |
| `0x6E gpds` | gpds | Handled | — | [mod.rs:1091](../../crates/crysirror-tjs2/src/vm/mod.rs#L1091) |
| `0x6F spds` | spds | Handled | — | [mod.rs:1102](../../crates/crysirror-tjs2/src/vm/mod.rs#L1102) |
| `0x70 gpis` | gpis | Handled | — | [mod.rs:1114](../../crates/crysirror-tjs2/src/vm/mod.rs#L1114) |
| `0x71 spis` | spis | Handled | — | [mod.rs:1125](../../crates/crysirror-tjs2/src/vm/mod.rs#L1125) |
| `0x72 setp` | setp | Handled | — | [mod.rs:1136](../../crates/crysirror-tjs2/src/vm/mod.rs#L1136) |
| `0x73 getp` | getp | Handled | — | [mod.rs:1141](../../crates/crysirror-tjs2/src/vm/mod.rs#L1141) |
| `0x74 deld` | deld | Handled | — | [mod.rs:1146](../../crates/crysirror-tjs2/src/vm/mod.rs#L1146) |
| `0x75 deli` | deli | Handled | — | [mod.rs:1154](../../crates/crysirror-tjs2/src/vm/mod.rs#L1154) |
| `0x76 srv` | srv | Handled | — | [mod.rs:1162](../../crates/crysirror-tjs2/src/vm/mod.rs#L1162) |
| `0x77 ret` | Return from a call | Handled | — | [mod.rs:1163](../../crates/crysirror-tjs2/src/vm/mod.rs#L1163) |
| `0x78 entry` | entry | Handled | — | [mod.rs:1164](../../crates/crysirror-tjs2/src/vm/mod.rs#L1164) |
| `0x79 extry` | extry | Handled | — | [mod.rs:1171](../../crates/crysirror-tjs2/src/vm/mod.rs#L1171) |
| `0x7A throw` | Throw an exception | Handled | — | [mod.rs:1174](../../crates/crysirror-tjs2/src/vm/mod.rs#L1174) |
| `0x7B chgthis` | chgthis | Handled | — | [mod.rs:1182](../../crates/crysirror-tjs2/src/vm/mod.rs#L1182) |
| `0x7C global` | global | Handled | — | [mod.rs:1188](../../crates/crysirror-tjs2/src/vm/mod.rs#L1188) |
| `0x7D addci` | addci | Handled | — | [mod.rs:1189](../../crates/crysirror-tjs2/src/vm/mod.rs#L1189) |
| `0x7E regmember` | regmember | Handled | — | [mod.rs:1236](../../crates/crysirror-tjs2/src/vm/mod.rs#L1236) |
| `0x7F debugger` | Debugger instruction | Empty handler | Original no-op status not established | [mod.rs:829](../../crates/crysirror-tjs2/src/vm/mod.rs#L829) |

## TJS2 VM opcodes / inst.opcode=104..=106 \| 111

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `0x69` | Execute execute instruction branch | Handled | — | [mod.rs:1104](../../crates/crysirror-tjs2/src/vm/mod.rs#L1104) |
| `0x6A` | Execute execute instruction branch | Handled | — | [mod.rs:1105](../../crates/crysirror-tjs2/src/vm/mod.rs#L1105) |
| `0x6F` | Execute execute instruction branch | Handled | — | [mod.rs:1106](../../crates/crysirror-tjs2/src/vm/mod.rs#L1106) |

## TJS2 VM opcodes / inst.opcode=108 \| 109 \| 113

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `0x6D` | Execute execute instruction branch | Handled | — | [mod.rs:1127](../../crates/crysirror-tjs2/src/vm/mod.rs#L1127) |
| `0x71` | Execute execute instruction branch | Handled | — | [mod.rs:1128](../../crates/crysirror-tjs2/src/vm/mod.rs#L1128) |

## TextRenderBase default properties

| ID / API | Purpose | Status | Gap / condition | Source |
| --- | --- | --- | --- | --- |
| `TextRenderBase.defaultAlign` | Default Align markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultBigFontSize` | Default BigFontSize markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultBold` | Default Bold markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultChColor` | Default ChColor markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultEdge` | Default Edge markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultEdgeColor` | Default EdgeColor markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultFace` | Default Face markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultFontSize` | Default FontSize markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultItalic` | Default Italic markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultLineSize` | Default LineSize markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultLineSpacing` | Default LineSpacing markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultPitch` | Default Pitch markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultRubyOffset` | Default RubyOffset markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultRubySize` | Default RubySize markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultShadow` | Default Shadow markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultShadowColor` | Default ShadowColor markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultShadowDiff` | Default ShadowDiff markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultSmallFontSize` | Default SmallFontSize markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |
| `TextRenderBase.defaultValign` | Default Valign markup property | Handled | Field types/defaults are defined in crysirror_text::markup::FIELDS | [text_render_plugin.rs:334](../../crates/crysirror-krkr/src/text_render_plugin.rs#L334) |

## Subselectors and conditional dispatch

Patterns retain their source namespace and guards. `_` is the fallback of that table. Boolean/optional results follow the function's return contract. Call-site names identify the implementation to inspect, including indirect service calls.

### parser.rs / KagParser::capture_macro_body

```rust
fn capture_macro_body(&mut self, opening_tag: &Tag) -> Result<String>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `tag.tagname.as_str()` | `"endmacro"` | Local state/value operations | Handled | [2054](../../crates/crysirror-kag/src/parser.rs#L2054) |
| `tag.tagname.as_str()` | `_` | self.recorded_macro_fragment | Handled | [2058](../../crates/crysirror-kag/src/parser.rs#L2058) |

### parser.rs / KagParser::define_macro

```rust
fn define_macro(&mut self, tag: Tag) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "name" \|\| name == "tagname"` | Local state/value operations | Handled | [2013](../../crates/crysirror-kag/src/parser.rs#L2013) |

### parser.rs / KagParser::handle_condition_tag

```rust
fn handle_condition_tag(&mut self, tag: &Tag, host: &mut H) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `tag.tagname.as_str()` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [1940](../../crates/crysirror-kag/src/parser.rs#L1940) |

### parser.rs / KagParser::handle_special_tag

```rust
fn handle_special_tag(&mut self, tag: Tag, host: &mut H) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `tag.tagname.as_str()` | `_` | self.macros.contains_key, self.expand_macro | Handled | [1990](../../crates/crysirror-kag/src/parser.rs#L1990) |

### parser/ext.rs / KagParser::handle_ext_loop

```rust
fn handle_ext_loop(&mut self, tag: &Tag, host: &mut H) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under tag.tagname.as_str()="endwhile" \| "continue" \| "break"` | `tag.tagname != "endwhile" && !self.is_executing()` | Local state/value operations | Handled | [449](../../crates/crysirror-kag/src/parser/ext.rs#L449) |
| `condition; under tag.tagname.as_str()="endwhile" \| "continue" \| "break"` | `tag.tagname != "endwhile"` | self.expand_parameter_macros, self.apply_macro_arguments, self.resolve_local_arguments, self.process_cond_attr | Handled | [470](../../crates/crysirror-kag/src/parser/ext.rs#L470) |
| `condition; under tag.tagname.as_str()="endwhile" \| "continue" \| "break"` | `active && tag.tagname != "break"` | host.eval_void, host.eval_bool | Handled | [481](../../crates/crysirror-kag/src/parser/ext.rs#L481) |
| `condition; under tag.tagname.as_str()="endwhile" \| "continue" \| "break"` | `tag.tagname == "endwhile" && !cond` | self.ext.as_mut | Handled | [489](../../crates/crysirror-kag/src/parser/ext.rs#L489) |
| `tag.tagname.as_str()` | `"while"` | self.ext.as_ref, KagError::host, self.is_executing, self.validate_ext_macro_arguments, self.expand_parameter_macros | Handled | [402](../../crates/crysirror-kag/src/parser/ext.rs#L402) |
| `tag.tagname.as_str()` | `"endwhile" \| "continue" \| "break"` | self.is_executing, self.parse_error, self.condition_stack.len, self.expand_parameter_macros, self.apply_macro_arguments | Handled | [448](../../crates/crysirror-kag/src/parser/ext.rs#L448) |
| `tag.tagname.as_str()` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [508](../../crates/crysirror-kag/src/parser/ext.rs#L508) |

### parser/ext.rs / KagParser::handle_ext_tag

```rust
fn handle_ext_tag(&mut self, tag: &Tag, host: &mut H) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under tag.tagname.as_str()="pmacro"` | `ext.parameter_macros.len() >= 4096 && !ext.parameter_macros.contains_key(name)` | KagError::host | Unsupported: ExtKAGParser parameter macro limit | [562](../../crates/crysirror-kag/src/parser/ext.rs#L562) |
| `condition; under tag.tagname.as_str()="amacro" if self.is_exb()` | `aliases.len() >= 4096 && !aliases.contains_key(&name)` | KagError::host | Unsupported: KAGParserExb attribute alias limit | [579](../../crates/crysirror-kag/src/parser/ext.rs#L579) |
| `tag.tagname.as_str()` | `"localvar" \| "pushlocalvar" \| "poplocalvar" if self.uses_parameter_pairs()` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [516](../../crates/crysirror-kag/src/parser/ext.rs#L516) |
| `tag.tagname.as_str()` | `"localvar"` | host.sync_parser_state, host.local_variables | Handled | [517](../../crates/crysirror-kag/src/parser/ext.rs#L517) |
| `tag.tagname.as_str()` | `"pushlocalvar"` | self.push_ext_locals, self.ext.as_mut | Handled | [522](../../crates/crysirror-kag/src/parser/ext.rs#L522) |
| `tag.tagname.as_str()` | `"poplocalvar"` | self.local_variables_depth, self.local_scope_base, self.parse_error, self.ext.as_mut, host.sync_parser_state | Handled | [527](../../crates/crysirror-kag/src/parser/ext.rs#L527) |
| `tag.tagname.as_str()` | `"pmacro"` | self.is_ex, AttributeValue::Expression, AttributeValue::MacroArgument, self.ext.as_mut, KagError::host | Handled | [537](../../crates/crysirror-kag/src/parser/ext.rs#L537) |
| `tag.tagname.as_str()` | `"erasepmacro" if self.uses_parameter_pairs()` | self.required_attr_string, self.ext.as_mut, self.parse_error | Handled | [568](../../crates/crysirror-kag/src/parser/ext.rs#L568) |
| `tag.tagname.as_str()` | `"amacro" if self.is_exb()` | self.required_attr_string, self.ext.as_mut, KagError::host | Handled | [575](../../crates/crysirror-kag/src/parser/ext.rs#L575) |
| `tag.tagname.as_str()` | `"eraseamacro" if self.is_exb()` | self.required_attr_string, self.ext.as_mut, self.parse_error | Handled | [585](../../crates/crysirror-kag/src/parser/ext.rs#L585) |
| `tag.tagname.as_str()` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [592](../../crates/crysirror-kag/src/parser/ext.rs#L592) |

### parser/ext.rs / KagParser::validate_ext_condition

```rust
fn validate_ext_condition(&self, tag: &Tag) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!self.uses_parameter_pairs() && self.ext.is_some() && matches!( tag.tagname.as_str(), "elsif" \| "else" \| "endif" \| "endignore" )` | self.condition_stack.len, self.parse_error | Handled | [380](../../crates/crysirror-kag/src/parser/ext.rs#L380) |

### tyrano.rs / legacy_tag

```rust
fn legacy_tag(s: &str, generation: Generation) -> (String, Vec<Attribute>)
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `a[k] == "="` | Local state/value operations | Handled | [460](../../crates/crysirror-kag/src/tyrano.rs#L460) |
| `condition` | `k >= 1 && !a[k - 1].is_empty() && k + 1 < a.len() && !a[k + 1].is_empty()` | Local state/value operations | Handled | [461](../../crates/crysirror-kag/src/tyrano.rs#L461) |
| `condition` | `k >= 1 && !a[k - 1].is_empty()` | Local state/value operations | Handled | [467](../../crates/crysirror-kag/src/tyrano.rs#L467) |
| `condition` | `a[k].ends_with('=') && k + 1 < a.len() && !a[k + 1].is_empty()` | Local state/value operations | Handled | [471](../../crates/crysirror-kag/src/tyrano.rs#L471) |
| `condition` | `key == "*"` | String::new | Handled | [486](../../crates/crysirror-kag/src/tyrano.rs#L486) |

### tyrano.rs / set

```rust
fn set(attrs: &mut Vec<Attribute>, name: &str, value: String) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "*"` | Local state/value operations | Handled | [79](../../crates/crysirror-kag/src/tyrano.rs#L79) |

### tyrano.rs / Parser::make_tag

```rust
fn make_tag(&mut self, s: &str, line: usize, origin: TagOrigin) -> Tag
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "iscript"` | Local state/value operations | Handled | [290](../../crates/crysirror-kag/src/tyrano.rs#L290) |
| `condition` | `name == "endscript"` | Local state/value operations | Handled | [293](../../crates/crysirror-kag/src/tyrano.rs#L293) |
| `name.as_str()` | `"if"` | Local state/value operations | Handled | [298](../../crates/crysirror-kag/src/tyrano.rs#L298) |
| `name.as_str()` | `"elsif" \| "else"` | Local state/value operations | Handled | [302](../../crates/crysirror-kag/src/tyrano.rs#L302) |
| `name.as_str()` | `"endif"` | Local state/value operations | Handled | [303](../../crates/crysirror-kag/src/tyrano.rs#L303) |
| `name.as_str()` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [308](../../crates/crysirror-kag/src/tyrano.rs#L308) |

### adapter.rs / KrkrVm::enqueue_timers

```rust
fn enqueue_timers(&mut self, now: u64) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `mode` | `1` | Local state/value operations | Handled | [689](../../crates/crysirror-krkr/src/adapter.rs#L689) |
| `mode` | `2` | Local state/value operations | Handled | [690](../../crates/crysirror-krkr/src/adapter.rs#L690) |
| `mode` | `_` | Local state/value operations | Handled | [691](../../crates/crysirror-krkr/src/adapter.rs#L691) |

### adapter.rs / KrkrVm::execute

```rust
fn execute(&mut self, h: &mut dyn HostServices, input: InputFrame) -> Result<VmYield>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind == 1 && !self .rt .as_ref() .unwrap() .host() .timers .get(&id) .is_some_and(\|t\| t.enabled && t.interval != 0)` | Local state/value operations | Handled | [953](../../crates/crysirror-krkr/src/adapter.rs#L953) |
| `condition` | `kind==3` | crate::layer_movie::take_event, self.rt.as_mut, self.events.entry | Handled | [965](../../crates/crysirror-krkr/src/adapter.rs#L965) |
| `kind` | `0` | Local state/value operations | Handled | [973](../../crates/crysirror-krkr/src/adapter.rs#L973) |
| `kind` | `1` | Local state/value operations | Handled | [974](../../crates/crysirror-krkr/src/adapter.rs#L974) |
| `kind` | `2` | Local state/value operations | Handled | [975](../../crates/crysirror-krkr/src/adapter.rs#L975) |
| `kind` | `_` | Local state/value operations | Handled | [976](../../crates/crysirror-krkr/src/adapter.rs#L976) |
| `condition` | `has_member(rt, ObjectHandle(id), "onPaint")` | self.call | Handled | [1050](../../crates/crysirror-krkr/src/adapter.rs#L1050) |

### adapter.rs / KrkrVm::hit_candidate

```rust
fn hit_candidate(&mut self, id: usize, lx: i64, ly: i64) -> Result<Option<bool>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!rt.object_member(ObjectHandle(id), "__lp_enabled").is_truthy()` | Local state/value operations | Handled | [550](../../crates/crysirror-krkr/src/adapter.rs#L550) |
| `condition` | `kind == 1` | Local state/value operations | Handled | [567](../../crates/crysirror-krkr/src/adapter.rs#L567) |
| `condition; under receiver=else: kind == 1` | `kind == 0` | i64::from | Handled | [572](../../crates/crysirror-krkr/src/adapter.rs#L572) |
| `condition; under receiver=else: kind == 1 / receiver=kind == 0` | `layer.kind == 1` | Local state/value operations | Handled | [583](../../crates/crysirror-krkr/src/adapter.rs#L583) |

### alpha_movie.rs / drive

```rust
fn drive(rt: &mut Rt, host: &mut dyn HostServices, client: ClientId) -> anyhow::Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `host.media_request(client, MediaRequest::Stop { id: media }); under request=Request::Stop(id)` | `Ok(_) \| Err(crysirror_core::Error::NotFound)` | Local state/value operations | Empty handler: Original no-op status not established | [280](../../crates/crysirror-krkr/src/alpha_movie.rs#L280) |
| `host.media_request(client, MediaRequest::Stop { id: media }); under request=Request::Stop(id)` | `Err(e) if e.to_string().contains("media handle not found")` | Local state/value operations | Empty handler: Original no-op status not established | [281](../../crates/crysirror-krkr/src/alpha_movie.rs#L281) |
| `host.media_request(client, MediaRequest::Stop { id: media }); under request=Request::Stop(id)` | `Err(e)` | Local state/value operations | Unsupported: Unconditional rejection | [282](../../crates/crysirror-krkr/src/alpha_movie.rs#L282) |

### async_trigger.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `rt.object_member(h, "mode").to_integer()?` | `0` | Local state/value operations | Handled | [36](../../crates/crysirror-krkr/src/async_trigger.rs#L36) |
| `rt.object_member(h, "mode").to_integer()?` | `1` | Local state/value operations | Handled | [37](../../crates/crysirror-krkr/src/async_trigger.rs#L37) |
| `rt.object_member(h, "mode").to_integer()?` | `2` | Local state/value operations | Handled | [38](../../crates/crysirror-krkr/src/async_trigger.rs#L38) |
| `rt.object_member(h, "mode").to_integer()?` | `_` | TjsError::runtime | Unsupported: invalid AsyncTrigger.mode | [39](../../crates/crysirror-krkr/src/async_trigger.rs#L39) |

### audio_plugin.rs / link

```rust
fn link(rt: &mut Rt, name: &str) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"kropus.dll" \| "wuopus.dll"` | Local state/value operations | Handled | [9](../../crates/crysirror-krkr/src/audio_plugin.rs#L9) |
| `name` | `"wuvorbis.dll"` | Local state/value operations | Handled | [10](../../crates/crysirror-krkr/src/audio_plugin.rs#L10) |
| `name` | `"wumsadp.dll"` | Local state/value operations | Handled | [11](../../crates/crysirror-krkr/src/audio_plugin.rs#L11) |
| `name` | `_` | TjsError::runtime | Unsupported: unknown native audio codec module | [12](../../crates/crysirror-krkr/src/audio_plugin.rs#L12) |

### d2d_view.rs / attach

```rust
fn attach(rt: &mut Rt, window: ObjectHandle, layer: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key` | `"visible"` | i64::from | Handled | [115](../../crates/crysirror-krkr/src/d2d_view.rs#L115) |
| `key` | `"opacity"` | Local state/value operations | Handled | [116](../../crates/crysirror-krkr/src/d2d_view.rs#L116) |
| `key` | `"order"` | Local state/value operations | Handled | [117](../../crates/crysirror-krkr/src/d2d_view.rs#L117) |
| `key` | `_` | Local state/value operations | Handled | [118](../../crates/crysirror-krkr/src/d2d_view.rs#L118) |
| `key` | `"visible"` | Local state/value operations | Handled | [125](../../crates/crysirror-krkr/src/d2d_view.rs#L125) |
| `key` | `"opacity"` | Local state/value operations | Handled | [126](../../crates/crysirror-krkr/src/d2d_view.rs#L126) |
| `key` | `"order"` | Local state/value operations | Handled | [127](../../crates/crysirror-krkr/src/d2d_view.rs#L127) |
| `key` | `_` | Local state/value operations | Handled | [128](../../crates/crysirror-krkr/src/d2d_view.rs#L128) |

### d2d_view.rs / sync_window_zoom

```rust
fn sync_window_zoom(rt: &mut Rt, window: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `rt.object_member(window, key)` | `Variant::Integer(n) if n > 0` | Local state/value operations | Handled | [52](../../crates/crysirror-krkr/src/d2d_view.rs#L52) |
| `rt.object_member(window, key)` | `_` | Local state/value operations | Handled | [53](../../crates/crysirror-krkr/src/d2d_view.rs#L53) |

### draw_plugin.rs / draw_figure

```rust
fn draw_figure(rt: &mut Rt, t: Option<ObjectHandle>, name: &str, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "drawPath"` | Local state/value operations | Handled | [563](../../crates/crysirror-krkr/src/draw_plugin.rs#L563) |

### draw_plugin.rs / draw_text

```rust
fn draw_text(rt: &mut Rt, t: Option<ObjectHandle>, name: &str, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "drawPathString"` | Vec::new, Paint::Pen | Handled | [675](../../crates/crysirror-krkr/src/draw_plugin.rs#L675) |

### draw_plugin.rs / figure

```rust
fn figure(rt: &Rt, name: &str, a: &[Variant]) -> Result<Vec<Vec<C>>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under name="drawArc" \| "drawPie"` | `name == "drawArc"` | vector::gdi_arc | Handled | [338](../../crates/crysirror-krkr/src/draw_plugin.rs#L338) |
| `condition; under name="drawClosedCurve" \| "drawClosedCurve2"` | `name == "drawClosedCurve"` | Local state/value operations | Handled | [350](../../crates/crysirror-krkr/src/draw_plugin.rs#L350) |
| `condition; under name="drawClosedCurve" \| "drawClosedCurve2"` | `name == "drawClosedCurve"` | Local state/value operations | Handled | [351](../../crates/crysirror-krkr/src/draw_plugin.rs#L351) |
| `condition; under name="drawCurve" \| "drawCurve2"` | `name == "drawCurve"` | Local state/value operations | Handled | [355](../../crates/crysirror-krkr/src/draw_plugin.rs#L355) |
| `condition; under name="drawCurve" \| "drawCurve2"` | `name == "drawCurve"` | Local state/value operations | Handled | [356](../../crates/crysirror-krkr/src/draw_plugin.rs#L356) |
| `name` | `"drawArc" \| "drawPie"` | vector::gdi_arc, vector::gdi_pie | Handled | [334](../../crates/crysirror-krkr/src/draw_plugin.rs#L334) |
| `name` | `"drawBezier"` | vector::gdi_beziers | Handled | [340](../../crates/crysirror-krkr/src/draw_plugin.rs#L340) |
| `name` | `"drawBeziers"` | vector::gdi_beziers | Handled | [345](../../crates/crysirror-krkr/src/draw_plugin.rs#L345) |
| `name` | `"drawClosedCurve" \| "drawClosedCurve2"` | vector::gdi_closed_curve | Handled | [349](../../crates/crysirror-krkr/src/draw_plugin.rs#L349) |
| `name` | `"drawCurve" \| "drawCurve2"` | vector::gdi_curve | Handled | [354](../../crates/crysirror-krkr/src/draw_plugin.rs#L354) |
| `name` | `"drawCurve3"` | vector::gdi_curve | Handled | [359](../../crates/crysirror-krkr/src/draw_plugin.rs#L359) |
| `name` | `"drawEllipse"` | vector::gdi_ellipse | Handled | [367](../../crates/crysirror-krkr/src/draw_plugin.rs#L367) |
| `name` | `"drawLine"` | vector::gdi_lines | Handled | [371](../../crates/crysirror-krkr/src/draw_plugin.rs#L371) |
| `name` | `"drawLines"` | vector::gdi_lines | Handled | [375](../../crates/crysirror-krkr/src/draw_plugin.rs#L375) |
| `name` | `"drawPolygon"` | vector::gdi_polygon | Handled | [379](../../crates/crysirror-krkr/src/draw_plugin.rs#L379) |
| `name` | `"drawRectangle"` | vector::gdi_rectangle | Handled | [383](../../crates/crysirror-krkr/src/draw_plugin.rs#L383) |
| `name` | `"drawRectangles"` | Local state/value operations | Handled | [387](../../crates/crysirror-krkr/src/draw_plugin.rs#L387) |
| `name` | `_` | Local state/value operations | Unsupported: GDI+ figure profile | [391](../../crates/crysirror-krkr/src/draw_plugin.rs#L391) |

### draw_plugin.rs / finish_draw

```rust
fn finish_draw(rt: &mut Rt, id: usize) -> anyhow::Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `h.0 != id` | Local state/value operations | Handled | [436](../../crates/crysirror-krkr/src/draw_plugin.rs#L436) |

### draw_plugin.rs / image_member

```rust
fn image_member(rt: &mut Rt, t: Option<ObjectHandle>, name: &str, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under name=_` | `a[5].is_truthy()` | Local state/value operations | Handled | [854](../../crates/crysirror-krkr/src/draw_plugin.rs#L854) |
| `name` | `"drawImage"` | Local state/value operations | Handled | [825](../../crates/crysirror-krkr/src/draw_plugin.rs#L825) |
| `name` | `"drawImageRect"` | Local state/value operations | Handled | [836](../../crates/crysirror-krkr/src/draw_plugin.rs#L836) |
| `name` | `"drawImageStretch"` | Local state/value operations | Handled | [842](../../crates/crysirror-krkr/src/draw_plugin.rs#L842) |
| `name` | `_` | Local state/value operations | Handled | [849](../../crates/crysirror-krkr/src/draw_plugin.rs#L849) |

### draw_plugin.rs / install_layer

```rust
fn install_layer(rt: &mut Rt, layer: ObjectHandle, flavor: Flavor) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "measureStringInternal" && !text.is_empty()` | Local state/value operations | Handled | [994](../../crates/crysirror-krkr/src/draw_plugin.rs#L994) |
| `a[8].to_integer()?` | `0` | Local state/value operations | Handled | [1018](../../crates/crysirror-krkr/src/draw_plugin.rs#L1018) |
| `a[8].to_integer()?` | `1` | Local state/value operations | Handled | [1018](../../crates/crysirror-krkr/src/draw_plugin.rs#L1018) |
| `a[8].to_integer()?` | `2` | Local state/value operations | Handled | [1018](../../crates/crysirror-krkr/src/draw_plugin.rs#L1018) |
| `a[8].to_integer()?` | `3` | Local state/value operations | Handled | [1019](../../crates/crysirror-krkr/src/draw_plugin.rs#L1019) |
| `a[8].to_integer()?` | `4` | Local state/value operations | Handled | [1019](../../crates/crysirror-krkr/src/draw_plugin.rs#L1019) |
| `a[8].to_integer()?` | `_` | Local state/value operations | Unsupported: invalid layerExVector text wrap mode | [1020](../../crates/crysirror-krkr/src/draw_plugin.rs#L1020) |
| `condition` | `name.starts_with("reset")` | Local state/value operations | Handled | [1056](../../crates/crysirror-krkr/src/draw_plugin.rs#L1056) |
| `condition` | `name.starts_with("set")` | Local state/value operations | Handled | [1058](../../crates/crysirror-krkr/src/draw_plugin.rs#L1058) |
| `condition` | `!matches!(object_arg(&a[0]), Some(_))` | Local state/value operations | Handled | [1060](../../crates/crysirror-krkr/src/draw_plugin.rs#L1060) |
| `condition` | `name.starts_with("translate")` | vector::translation | Handled | [1065](../../crates/crysirror-krkr/src/draw_plugin.rs#L1065) |
| `condition` | `name.starts_with("scale")` | vector::scaling | Handled | [1068](../../crates/crysirror-krkr/src/draw_plugin.rs#L1068) |
| `condition` | `name.contains("View")` | Local state/value operations | Handled | [1076](../../crates/crysirror-krkr/src/draw_plugin.rs#L1076) |
| `condition` | `name.starts_with("set") \|\| name.starts_with("reset")` | Local state/value operations | Handled | [1079](../../crates/crysirror-krkr/src/draw_plugin.rs#L1079) |
| `condition` | `name.contains("View") && let Err(error) = record::redraw(rt, h)` | Local state/value operations | Unsupported: Unconditional rejection | [1080](../../crates/crysirror-krkr/src/draw_plugin.rs#L1080) |
| `condition` | `!(0..=4).contains(&mode)` | Local state/value operations | Unsupported: GDI+ smoothing mode outside Default..AntiAlias / shared vector antialias policy | [1111](../../crates/crysirror-krkr/src/draw_plugin.rs#L1111) |

### draw_plugin.rs / load_image

```rust
fn load_image(rt: &mut Rt, name: &str) -> Result<Img>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.rsplit_once('.').is_some_and(\|(_, ext)\| ext.eq_ignore_ascii_case("emf")) \|\| rt.host().storage()?.save_exists(name)` | record::metafile | Handled | [274](../../crates/crysirror-krkr/src/draw_plugin.rs#L274) |
| `condition` | `rt.host().can_suspend && !images.prepare_metadata(&path).map_err(\|e\| TjsError::runtime(format!("cannot open:{name}: {e}")))?` | TjsError::resource_pending | Unsupported: waiting for decoded image metadata | [291](../../crates/crysirror-krkr/src/draw_plugin.rs#L291) |

### draw_plugin.rs / State::invalidate

```rust
fn invalidate(&mut self, id: usize) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.after_draw.is_some_and(\|(h, _)\| h.0 == id)` | Local state/value operations | Handled | [114](../../crates/crysirror-krkr/src/draw_plugin.rs#L114) |

### draw_plugin/agg.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind != "SVG"` | TjsError::runtime | Unsupported: failed to create {kind} | [107](../../crates/crysirror-krkr/src/draw_plugin/agg.rs#L107) |

### draw_plugin/classes.rs / install_image

```rust
fn install_image(rt: &mut Rt, h: ObjectHandle, flavor: Flavor) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `code & 1 != 0` | Local state/value operations | Handled | [344](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L344) |

### draw_plugin/classes.rs / install_path

```rust
fn install_path(rt: &mut Rt, h: ObjectHandle, flavor: Flavor) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `p.commands.len() >= 8192` | Local state/value operations | Unsupported: Path command budget | [532](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L532) |
| `condition` | `name == "drawPath"` | Local state/value operations | Handled | [543](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L543) |

### draw_plugin/classes.rs / rect_object

```rust
fn rect_object(rt: &mut Rt, r: [f32; 4]) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(c) = object_arg(&a[0])` | Local state/value operations | Handled | [115](../../crates/crysirror-krkr/src/draw_plugin/classes.rs#L115) |

### draw_plugin/gdiplus.rs / draw

```rust
fn draw(rt: &mut Rt, t: Option<ObjectHandle>, name: &str, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.ends_with("Bezier")` | Local state/value operations | Handled | [72](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L72) |
| `condition` | `name == "drawBeziers"` | Local state/value operations | Handled | [72](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L72) |
| `condition` | `name.starts_with("fill")` | Paint::Fill | Handled | [78](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L78) |
| `name` | `"drawEllipse" \| "fillEllipse"` | vector::gdi_ellipse | Handled | [85](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L85) |
| `name` | `"drawRectangle" \| "fillRectangle"` | vector::gdi_rectangle | Handled | [86](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L86) |
| `name` | `"drawLine"` | vector::gdi_lines | Handled | [87](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L87) |
| `name` | `"drawBezier"` | vector::gdi_beziers | Handled | [88](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L88) |
| `name` | `_` | super::list, super::member, vector::gdi_beziers | Handled | [92](../../crates/crysirror-krkr/src/draw_plugin/gdiplus.rs#L92) |

### draw_plugin/paint.rs / spread

```rust
fn spread(mode: i64) -> VectorSpread
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `mode` | `1..=3` | Local state/value operations | Handled | [124](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L124) |
| `mode` | `_` | Local state/value operations | Handled | [125](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L125) |

### draw_plugin/paint.rs / wrap

```rust
fn wrap(mode: i64) -> Result<VectorWrap>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `mode` | `0` | Local state/value operations | Handled | [50](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L50) |
| `mode` | `1` | Local state/value operations | Handled | [51](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L51) |
| `mode` | `2` | Local state/value operations | Handled | [52](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L52) |
| `mode` | `3` | Local state/value operations | Handled | [53](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L53) |
| `mode` | `4` | Local state/value operations | Handled | [54](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L54) |
| `mode` | `_` | Local state/value operations | Unsupported: invalid WrapMode | [55](../../crates/crysirror-krkr/src/draw_plugin/paint.rs#L55) |

### edit_dialog.rs / item

```rust
fn item(
    rt: &mut Rt,
    this: Option<ObjectHandle>,
    args: Vec<Variant>,
    name: &str,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "getItemID"` | Variant::Integer, i64::from | Handled | [132](../../crates/crysirror-krkr/src/edit_dialog.rs#L132) |
| `condition` | `name == "setItemInt"` | Local state/value operations | Handled | [142](../../crates/crysirror-krkr/src/edit_dialog.rs#L142) |
| `condition` | `name == "getItemInt"` | Variant::Integer | Handled | [145](../../crates/crysirror-krkr/src/edit_dialog.rs#L145) |
| `condition; under name="setItemPos" \| "setItemSize"` | `name == "setItemPos"` | Local state/value operations | Handled | [166](../../crates/crysirror-krkr/src/edit_dialog.rs#L166) |
| `condition; under name=_` | `let Some(i) = ["getItemLeft", "getItemTop", "getItemWidth", "getItemHeight"] .iter() .position(\|&key\| key == name)` | Variant::Integer | Handled | [176](../../crates/crysirror-krkr/src/edit_dialog.rs#L176) |
| `name` | `"isExistentItem"` | Variant::Integer | Handled | [155](../../crates/crysirror-krkr/src/edit_dialog.rs#L155) |
| `name` | `"getItem"` | Variant::Integer, i64::from | Handled | [156](../../crates/crysirror-krkr/src/edit_dialog.rs#L156) |
| `name` | `"getItemEnabled"` | Variant::Integer, i64::from | Handled | [157](../../crates/crysirror-krkr/src/edit_dialog.rs#L157) |
| `name` | `"setItemFocus" if c.enabled && !c.readonly && c.interactive` | Local state/value operations | Handled | [158](../../crates/crysirror-krkr/src/edit_dialog.rs#L158) |
| `name` | `"setItemEnabled"` | Local state/value operations | Handled | [161](../../crates/crysirror-krkr/src/edit_dialog.rs#L161) |
| `name` | `"setItemPos" \| "setItemSize"` | Local state/value operations | Handled | [165](../../crates/crysirror-krkr/src/edit_dialog.rs#L165) |
| `name` | `_` | Variant::Integer | Handled | [175](../../crates/crysirror-krkr/src/edit_dialog.rs#L175) |

### edit_dialog.rs / open_template

```rust
fn open_template(rt: &mut Rt, owner: ObjectHandle) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `button && matches!(id, 1 \| 2)` | Local state/value operations | Handled | [390](../../crates/crysirror-krkr/src/edit_dialog.rs#L390) |
| `condition` | `id == 1` | Local state/value operations | Handled | [391](../../crates/crysirror-krkr/src/edit_dialog.rs#L391) |
| `condition` | `parts.len() <= 5 && kind == "text_field" && row <= 1 && !controls.iter().any(\|c: &Control\| c.field)` | Local state/value operations | Handled | [393](../../crates/crysirror-krkr/src/edit_dialog.rs#L393) |
| `condition` | `enabled && !readonly && kind != "label" && (focus.is_none() \|\| field && !controls .iter() .any(\|c: &Control\| c.field && c.enabled && !c.readonly))` | Local state/value operations | Handled | [410](../../crates/crysirror-krkr/src/edit_dialog.rs#L410) |
| `kind` | `"text_field"` | Local state/value operations | Handled | [422](../../crates/crysirror-krkr/src/edit_dialog.rs#L422) |
| `kind` | `"label"` | Local state/value operations | Handled | [423](../../crates/crysirror-krkr/src/edit_dialog.rs#L423) |
| `kind` | `_` | Local state/value operations | Handled | [424](../../crates/crysirror-krkr/src/edit_dialog.rs#L424) |

### edit_dialog.rs / poll

```rust
fn poll(
    rt: &mut Rt,
    host: &mut dyn HostServices,
    client: ClientId,
) -> anyhow::Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `std::mem::take(&mut rt.host_mut().user_close_pending) \|\| events.iter().any(\|e\| e.kind == "cancel")` | Local state/value operations | Handled | [490](../../crates/crysirror-krkr/src/edit_dialog.rs#L490) |
| `condition` | `button.is_none() && c.interactive && !c.field && let Some(e) = events.iter().find(\|e\| { e.widget.id == c.widget && matches!(e.kind.as_str(), "activate" \| "change") })` | i64::from | Handled | [516](../../crates/crysirror-krkr/src/edit_dialog.rs#L516) |
| `condition` | `e.kind == "change"` | i64::from | Handled | [524](../../crates/crysirror-krkr/src/edit_dialog.rs#L524) |

### exe_options.rs / parse

```rust
fn parse(exe: &[u8]) -> Result<Vec<(String, String)>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(options) = PeData::parse(exe).ok() .and_then(\|pe\| pe.raw_resources(&PeResourceName::Name("TEXT".into()), &\|\| Ok(())).ok()) .and_then(\|resources\| resources.into_iter().find(\|r\| r.name == PeResourceName::Id(139)))` | Local state/value operations | Handled | [24](../../crates/crysirror-krkr/src/exe_options.rs#L24) |

### expat_plugin.rs / run

```rust
fn run(rt: &mut Rt, this: ObjectHandle, input: &[u8], explicit: Option<&Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!(method, Variant::Void)` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [78](../../crates/crysirror-krkr/src/expat_plugin.rs#L78) |

### flash_player.rs / members

```rust
fn members(rt: &mut Rt, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "initMovie"` | Local state/value operations | Handled | [421](../../crates/crysirror-krkr/src/flash_player.rs#L421) |
| `condition` | `name == "clearMovie"` | String::new | Handled | [430](../../crates/crysirror-krkr/src/flash_player.rs#L430) |
| `condition; under name=_` | `name.starts_with("doMouse")` | Local state/value operations | Handled | [457](../../crates/crysirror-krkr/src/flash_player.rs#L457) |
| `condition; under name=_` | `name == "doMouseMove"` | Local state/value operations | Handled | [460](../../crates/crysirror-krkr/src/flash_player.rs#L460) |
| `condition; under name=_` | `name.ends_with("Down")` | Local state/value operations | Handled | [478](../../crates/crysirror-krkr/src/flash_player.rs#L478) |
| `name` | `"setSize"` | Local state/value operations | Handled | [435](../../crates/crysirror-krkr/src/flash_player.rs#L435) |
| `name` | `"isPlaying"` | V::Integer | Handled | [439](../../crates/crysirror-krkr/src/flash_player.rs#L439) |
| `name` | `"play" \| "stop" \| "stopPlay"` | Local state/value operations | Handled | [440](../../crates/crysirror-krkr/src/flash_player.rs#L440) |
| `name` | `"rewind"` | Local state/value operations | Handled | [441](../../crates/crysirror-krkr/src/flash_player.rs#L441) |
| `name` | `"gotoFrame"` | Local state/value operations | Handled | [442](../../crates/crysirror-krkr/src/flash_player.rs#L442) |
| `name` | `"back"` | Local state/value operations | Handled | [443](../../crates/crysirror-krkr/src/flash_player.rs#L443) |
| `name` | `"forward"` | Local state/value operations | Handled | [444](../../crates/crysirror-krkr/src/flash_player.rs#L444) |
| `name` | `"getFrameLoaded"` | V::Integer | Handled | [445](../../crates/crysirror-krkr/src/flash_player.rs#L445) |
| `name` | `"hitTest"` | i64::from, V::Integer | Handled | [446](../../crates/crysirror-krkr/src/flash_player.rs#L446) |
| `name` | `_` | Local state/value operations | Partial: unsupported Flash key | [456](../../crates/crysirror-krkr/src/flash_player.rs#L456) |
| `name` | `"movie"` | V::String | Handled | [508](../../crates/crysirror-krkr/src/flash_player.rs#L508) |
| `name` | `"playing"` | V::Integer | Handled | [509](../../crates/crysirror-krkr/src/flash_player.rs#L509) |
| `name` | `"loop"` | V::Integer | Handled | [510](../../crates/crysirror-krkr/src/flash_player.rs#L510) |
| `name` | `"totalFrames"` | V::Integer | Handled | [511](../../crates/crysirror-krkr/src/flash_player.rs#L511) |
| `name` | `"frameNum" \| "currentFrame"` | V::Integer | Handled | [512](../../crates/crysirror-krkr/src/flash_player.rs#L512) |
| `name` | `"percentLoaded"` | V::Integer | Handled | [513](../../crates/crysirror-krkr/src/flash_player.rs#L513) |
| `name` | `_` | V::Integer | Handled | [514](../../crates/crysirror-krkr/src/flash_player.rs#L514) |
| `name` | `"movie"` | Local state/value operations | Handled | [525](../../crates/crysirror-krkr/src/flash_player.rs#L525) |
| `name` | `"playing"` | Local state/value operations | Handled | [528](../../crates/crysirror-krkr/src/flash_player.rs#L528) |
| `name` | `"loop"` | Local state/value operations | Handled | [529](../../crates/crysirror-krkr/src/flash_player.rs#L529) |
| `name` | `"frameNum"` | Local state/value operations | Handled | [530](../../crates/crysirror-krkr/src/flash_player.rs#L530) |
| `name` | `_` | Local state/value operations | Unsupported: FlashPlayer.{name} read-only | [531](../../crates/crysirror-krkr/src/flash_player.rs#L531) |

### flash_player.rs / open

```rust
fn open(rt: &mut Rt, t: Option<H>, source: String) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!name.to_ascii_lowercase().ends_with(".swf")` | V::Integer | Handled | [237](../../crates/crysirror-krkr/src/flash_player.rs#L237) |

### flash_player.rs / State::invalidate

```rust
fn invalidate(&mut self, h: H, retired: &mut Vec<String>) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some((name, _)) = self.players.remove(&h.0).and_then(\|p\| p.frame)` | Local state/value operations | Handled | [183](../../crates/crysirror-krkr/src/flash_player.rs#L183) |

### flash_player/gameswf.rs / transport

```rust
fn transport(rt: &mut Rt, t: Option<H>, name: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under name="play" \| "stop"` | `p.playing != (name == "play")` | Local state/value operations | Handled | [166](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L166) |
| `name` | `"play" \| "stop"` | Local state/value operations | Handled | [164](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L164) |
| `name` | `"restart"` | Local state/value operations | Handled | [171](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L171) |
| `name` | `"back"` | Local state/value operations | Handled | [175](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L175) |
| `name` | `"next"` | Local state/value operations | Handled | [176](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L176) |
| `name` | `_` | Local state/value operations | Handled | [177](../../crates/crysirror-krkr/src/flash_player/gameswf.rs#L177) |

### font_resources.rs / signature

```rust
fn signature(rt: &Rt, font: ObjectHandle) -> Result<String>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key.len() > 4096` | TjsError::runtime | Unsupported: native font binding signature length | [39](../../crates/crysirror-krkr/src/font_resources.rs#L39) |

### gles.rs / adaptor

```rust
fn adaptor(rt: &mut Rt, t: Option<H>, a: Vec<V>) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"makeCurrent"` | Local state/value operations | Handled | [332](../../crates/crysirror-krkr/src/gles.rs#L332) |
| `name` | `"setScreenSize"` | u32::try_from, crysirror_image::rgba_len, V::Integer | Handled | [333](../../crates/crysirror-krkr/src/gles.rs#L333) |
| `name` | `"clearClipRect"` | Local state/value operations | Handled | [340](../../crates/crysirror-krkr/src/gles.rs#L340) |
| `name` | `"setClipRect"` | i32::try_from | Handled | [341](../../crates/crysirror-krkr/src/gles.rs#L341) |
| `name` | `_` | Local state/value operations | Handled | [345](../../crates/crysirror-krkr/src/gles.rs#L345) |

### gles/effects.rs / commands

```rust
fn commands(rt: &Rt, a: &[V]) -> Result<Vec<Stage>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `cmd.as_str()` | `"gamma" \| "adjustGamma"` | gl::gamma_table | Handled | [79](../../crates/crysirror-krkr/src/gles/effects.rs#L79) |
| `cmd.as_str()` | `"light"` | gl::light_table | Handled | [98](../../crates/crysirror-krkr/src/gles/effects.rs#L98) |
| `cmd.as_str()` | `"lut"` | Local state/value operations | Handled | [104](../../crates/crysirror-krkr/src/gles/effects.rs#L104) |
| `cmd.as_str()` | `"grayscale"` | Local state/value operations | Handled | [123](../../crates/crysirror-krkr/src/gles/effects.rs#L123) |
| `cmd.as_str()` | `"colorize"` | Local state/value operations | Handled | [124](../../crates/crysirror-krkr/src/gles/effects.rs#L124) |
| `cmd.as_str()` | `"modulate"` | f64::from | Handled | [130](../../crates/crysirror-krkr/src/gles/effects.rs#L130) |
| `cmd.as_str()` | `"noise"` | Local state/value operations | Handled | [136](../../crates/crysirror-krkr/src/gles/effects.rs#L136) |
| `cmd.as_str()` | `"generateWhiteNoise" \| "whiteNoise"` | Local state/value operations | Handled | [142](../../crates/crysirror-krkr/src/gles/effects.rs#L142) |
| `cmd.as_str()` | `"overcolor"` | f32::from, gl::OVERCOLOR_BASE.wrapping_add | Handled | [145](../../crates/crysirror-krkr/src/gles/effects.rs#L145) |
| `cmd.as_str()` | `"boxBlur"` | gl::box_weights | Handled | [152](../../crates/crysirror-krkr/src/gles/effects.rs#L152) |
| `cmd.as_str()` | `"gaussianBlur"` | gl::gaussian_weights | Handled | [160](../../crates/crysirror-krkr/src/gles/effects.rs#L160) |
| `cmd.as_str()` | `_` | Local state/value operations | Empty handler: Original no-op status not established | [168](../../crates/crysirror-krkr/src/gles/effects.rs#L168) |

### gles/effects.rs / install

```rust
fn install(rt: &mut Rt, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"beginStencilClip"` | Local state/value operations | Handled | [202](../../crates/crysirror-krkr/src/gles/effects.rs#L202) |
| `name` | `"endMaskClip"` | Local state/value operations | Handled | [203](../../crates/crysirror-krkr/src/gles/effects.rs#L203) |
| `name` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [207](../../crates/crysirror-krkr/src/gles/effects.rs#L207) |
| `condition; under name=_` | `name == "endEffect" && a.is_empty()` | TjsError::bad_param_count | Unsupported: Unconditional rejection | [229](../../crates/crysirror-krkr/src/gles/effects.rs#L229) |
| `name` | `"beginMaskClip" \| "beginEffect"` | Local state/value operations | Handled | [215](../../crates/crysirror-krkr/src/gles/effects.rs#L215) |
| `name` | `"beginStencilClip"` | Command::Stencil | Handled | [222](../../crates/crysirror-krkr/src/gles/effects.rs#L222) |
| `name` | `"endStencilClip"` | Command::Stencil | Handled | [227](../../crates/crysirror-krkr/src/gles/effects.rs#L227) |
| `name` | `_` | TjsError::bad_param_count, V::Real, f64::from | Handled | [228](../../crates/crysirror-krkr/src/gles/effects.rs#L228) |

### gpu_canvas.rs / State::invalidate

```rust
fn invalidate(&mut self, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(c) = self.compositors.remove(&h.0) && let Some((id, _)) = c.target` | self.free | Handled | [96](../../crates/crysirror-krkr/src/gpu_canvas.rs#L96) |

### gpu_canvas/canvas.rs / draw_mesh

```rust
fn draw_mesh(rt: &mut Rt, c: H, a: &[V]) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `obj_of(rt, &a[1]).is_some()` | TjsError::bad_param_count | Handled | [670](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L670) |
| `kind` | `0` | Local state/value operations | Handled | [699](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L699) |
| `kind` | `1 \| 2` | Local state/value operations | Handled | [700](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L700) |
| `kind` | `3` | Local state/value operations | Handled | [701](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L701) |
| `kind` | `4 \| 6` | Local state/value operations | Handled | [702](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L702) |
| `kind` | `5` | Local state/value operations | Handled | [703](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L703) |
| `kind` | `_` | Local state/value operations | Unsupported: drawMesh: unknown primitive type | [704](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L704) |

### gpu_canvas/canvas.rs / ensure_builtin

```rust
fn ensure_builtin(rt: &mut Rt, c: H, name: &str, opacity_one: bool) -> Result<H>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(h) = rt.object_member(c, &key).object_handle().filter(\|h\| rt.host().gpu.shaders.contains_key(&h.0))` | Local state/value operations | Handled | [101](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L101) |

### gpu_canvas/canvas.rs / expand

```rust
fn expand(kind: i64, src: &[u32]) -> Vec<u32>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind == 2` | Local state/value operations | Handled | [652](../../crates/crysirror-krkr/src/gpu_canvas/canvas.rs#L652) |

### gpu_canvas/matrix.rs / install32

```rust
fn install32(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under a.len()=1` | `let Some(m) = matrix32(rt, &a[0])` | Local state/value operations | Handled | [85](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L85) |

### gpu_canvas/matrix.rs / install44

```rust
fn install44(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under a.len()=1` | `let Some(m) = other4(rt, &a[0])` | Local state/value operations | Handled | [291](../../crates/crysirror-krkr/src/gpu_canvas/matrix.rs#L291) |

### gpu_canvas/resources.rs / install_vertex_buffer

```rust
fn install_vertex_buffer(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(o) = obj_of(rt, &a[0])` | Local state/value operations | Handled | [758](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L758) |

### gpu_canvas/resources.rs / load_mipmap

```rust
fn load_mipmap(rt: &mut Rt, h: H, size: [u32; 2], px: &[u8], list: &[V], a: &[V]) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind` | `0` | Local state/value operations | Handled | [293](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L293) |
| `kind` | `1 \| 2 \| 4` | Local state/value operations | Handled | [294](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L294) |
| `kind` | `3 \| 5 if typeopt == -1.` | Local state/value operations | Handled | [295](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L295) |
| `kind` | `6 \| 7` | Local state/value operations | Handled | [296](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L296) |
| `kind` | `14 \| 15` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [297](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L297) |
| `kind` | `_` | crate::natives::unsupported | Unsupported: Texture mipmap stretch type {kind} / the shared resampling filters | [298](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L298) |

### gpu_canvas/resources.rs / texture_ctor

```rust
fn texture_ctor(rt: &mut Rt, t: Option<H>, a: Vec<V>) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `rt.array_elements(o).is_some() && let Some(V::String(name)) = a.get(1)` | Local state/value operations | Handled | [243](../../crates/crysirror-krkr/src/gpu_canvas/resources.rs#L243) |

### host.rs / encode_native_text

```rust
fn encode_native_text(text:&str,mode:&str) -> TjsResult<Vec<u8>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `mode` | `""` | Local state/value operations | Handled | [1473](../../crates/crysirror-krkr/src/host.rs#L1473) |
| `mode` | `"c"\|"c1"` | Local state/value operations | Handled | [1474](../../crates/crysirror-krkr/src/host.rs#L1474) |
| `mode` | `"c2"\|"z"` | Local state/value operations | Handled | [1475](../../crates/crysirror-krkr/src/host.rs#L1475) |
| `mode` | `mode if mode.len()==2&&mode.starts_with('z')&&mode.as_bytes()[1].is_ascii_digit()` | Local state/value operations | Handled | [1476](../../crates/crysirror-krkr/src/host.rs#L1476) |
| `mode` | `_` | TjsError::runtime | Unsupported: native text offset/unknown compression mode is unsupported | [1477](../../crates/crysirror-krkr/src/host.rs#L1477) |

### host.rs / KrkrHost::bind_reserved_layer

```rust
fn bind_reserved_layer(&mut self, handle: ObjectHandle, window: usize, parent: Option<usize>) -> TjsResult<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `id==handle.0` | TjsError::runtime | Unsupported: native parent cycle | [693](../../crates/crysirror-krkr/src/host.rs#L693) |

### host.rs / KrkrHost::canvas_op

```rust
fn canvas_op(&mut self, mut op: Value) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op["op"].as_str() == Some("copy")` | usize::try_from, self.slot_owners.get, self.motion.has_frame, self.layers.get | Handled | [535](../../crates/crysirror-krkr/src/host.rs#L535) |
| `condition` | `matches!( op["op"].as_str(), Some("clear" \| "set" \| "draw" \| "copy" \| "transform_copy" \| "copy_subtree" \| "create") )` | usize::try_from, self.slot_owners.get, self.layers.get_mut, u8::try_from | Handled | [545](../../crates/crysirror-krkr/src/host.rs#L545) |
| `condition` | `let Some(id) = op .get("destination") .or_else(\|\| op.get("id")) .and_then(Value::as_u64)` | usize::try_from, self.slot_owners.get, self.layers.get_mut, u8::try_from | Handled | [549](../../crates/crysirror-krkr/src/host.rs#L549) |
| `condition; under op["op"].as_str()=Some("clear")` | `let Ok(color)=serde_json::from_value::<[u8;4]>(op["color"].clone())` | Local state/value operations | Handled | [564](../../crates/crysirror-krkr/src/host.rs#L564) |
| `op["op"].as_str()` | `Some("clear")` | u8::try_from | Handled | [563](../../crates/crysirror-krkr/src/host.rs#L563) |
| `op["op"].as_str()` | `Some("draw") if l.full_alpha == Some(255)` | Local state/value operations | Handled | [570](../../crates/crysirror-krkr/src/host.rs#L570) |
| `op["op"].as_str()` | `_` | Local state/value operations | Handled | [571](../../crates/crysirror-krkr/src/host.rs#L571) |

### host.rs / KrkrHost::detach_subtree

```rust
fn detach_subtree(&mut self, h: usize) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(w)=self.windows.get_mut(&window_id) && w.chrome.as_ref().is_some_and(\|c\|c[0]["id"]==0x4700_0000u32+tooltip_id)` | self.layer_op | Handled | [949](../../crates/crysirror-krkr/src/host.rs#L949) |

### host.rs / KrkrHost::sync

```rust
fn sync(&mut self) -> TjsResult<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `l.kind == 0` | Local state/value operations | Handled | [1110](../../crates/crysirror-krkr/src/host.rs#L1110) |

### host.rs / KrkrHost::write_binary

```rust
fn write_binary(&mut self, name: &str, mode: &str, bytes: &[u8]) -> TjsResult<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `mode != "b"` | TjsError::runtime | Unsupported: native binary stream mode is unsupported | [1418](../../crates/crysirror-krkr/src/host.rs#L1418) |

### host_plugins.rs / command_execute

```rust
fn command_execute(rt: &mut Rt, _: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(a[0], Variant::String(_))` | TjsError::invalid_param | Unsupported: Unconditional rejection | [127](../../crates/crysirror-krkr/src/host_plugins.rs#L127) |

### http_plugin.rs / members

```rust
fn members(rt: &mut Rt, h: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `a[0].to_tjs_string()?.to_ascii_uppercase().as_str()` | `"GET"` | Local state/value operations | Handled | [147](../../crates/crysirror-krkr/src/http_plugin.rs#L147) |
| `a[0].to_tjs_string()?.to_ascii_uppercase().as_str()` | `"POST"` | Local state/value operations | Handled | [148](../../crates/crysirror-krkr/src/http_plugin.rs#L148) |
| `a[0].to_tjs_string()?.to_ascii_uppercase().as_str()` | `"PUT"` | Local state/value operations | Handled | [149](../../crates/crysirror-krkr/src/http_plugin.rs#L149) |
| `a[0].to_tjs_string()?.to_ascii_uppercase().as_str()` | `"DELETE"` | Local state/value operations | Handled | [150](../../crates/crysirror-krkr/src/http_plugin.rs#L150) |
| `a[0].to_tjs_string()?.to_ascii_uppercase().as_str()` | `"HEAD"` | Local state/value operations | Handled | [151](../../crates/crysirror-krkr/src/http_plugin.rs#L151) |
| `a[0].to_tjs_string()?.to_ascii_uppercase().as_str()` | `other` | TjsError::runtime | Unsupported: unsupported HTTP method {other} | [152](../../crates/crysirror-krkr/src/http_plugin.rs#L152) |

### http_plugin/xhr.rs / members

```rust
fn members(rt: &mut Rt, h: ObjectHandle, ole: bool) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `string(&a[0])?.as_str()` | `"GET"` | Local state/value operations | Handled | [51](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L51) |
| `string(&a[0])?.as_str()` | `"POST"` | Local state/value operations | Handled | [52](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L52) |
| `string(&a[0])?.as_str()` | `_` | TjsError::runtime | Unsupported: SYNTAX_ERR (Wrong method) | [53](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L53) |
| `condition` | `name.is_empty() \|\| !name .bytes() .all(\|c\| c.is_ascii_alphanumeric() \|\| b"!#$%&'*+-.^_`\|~".contains(&c)) \|\| value.bytes().any(\|c\| c.is_ascii_control() && c != b'\t')` | TjsError::runtime | Unsupported: SYNTAX_ERR | [97](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L97) |
| `condition` | `name != "readyState" && r.ready_state < RECEIVING` | Local state/value operations | Unsupported: Unconditional rejection | [189](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L189) |
| `name` | `"readyState"` | Variant::Integer | Handled | [193](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L193) |
| `name` | `"status"` | Variant::Integer | Handled | [194](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L194) |
| `name` | `"statusText"` | Variant::String | Handled | [195](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L195) |
| `name` | `"responseText" if ole` | Variant::String, super::decode | Handled | [196](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L196) |
| `name` | `_` | Variant::Octet | Handled | [197](../../crates/crysirror-krkr/src/http_plugin/xhr.rs#L197) |

### httpserv.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"port"` | Local state/value operations | Handled | [89](../../crates/crysirror-krkr/src/httpserv.rs#L89) |
| `name` | `"timeout"` | Local state/value operations | Handled | [90](../../crates/crysirror-krkr/src/httpserv.rs#L90) |
| `name` | `_` | Local state/value operations | Handled | [91](../../crates/crysirror-krkr/src/httpserv.rs#L91) |
| `condition` | `name != "codepage"` | Local state/value operations | Unsupported: read-only property | [95](../../crates/crysirror-krkr/src/httpserv.rs#L95) |

### image_api.rs / begin_chain

```rust
fn begin_chain(
    rt: &mut Rt,
    t: Option<ObjectHandle>,
    effects: Vec<Value>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(kind, 1 \| 2)` | Local state/value operations | Unsupported: native image processing blend type / straight-alpha/opaque image profile | [110](../../crates/crysirror-krkr/src/image_api.rs#L110) |
| `condition` | `matches!(kind, 1 \| 2)` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [110](../../crates/crysirror-krkr/src/image_api.rs#L110) |

### image_api.rs / draw_capture

```rust
fn draw_capture(rt:&mut Rt,t:Option<ObjectHandle>,args:Vec<Variant>,op:&str) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op=="getColorRegionRects"` | LayerImageDestination::ColorRegions | Handled | [266](../../crates/crysirror-krkr/src/image_api.rs#L266) |

### image_api.rs / prepare_hit_image

```rust
fn prepare_hit_image(
    rt: &mut Rt, host: &mut dyn HostServices, client: ClientId, id: usize, x: i64, y: i64,
) -> anyhow::Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind!=0 \|\| !(1..256).contains(&threshold) \|\| !layer.has_image \|\| layer.kind==1 \|\| layer.full_alpha.is_some() \|\| px<0 \|\| py<0 \|\| px>=layer.image_width \|\| py>=layer.image_height` | Local state/value operations | Handled | [639](../../crates/crysirror-krkr/src/image_api.rs#L639) |

### image_api.rs / queue_chain

```rust
fn queue_chain(
    rt: &mut Rt,
    h: ObjectHandle,
    input: ImageInput,
    effects: Vec<Value>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `e["kind"] == "flip"` | Local state/value operations | Handled | [754](../../crates/crysirror-krkr/src/image_api.rs#L754) |

### image_api.rs / save_format

```rust
fn save_format(mode:&str) -> Option<SaveFormat>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `"bmp"\|"bmp32"\|"dib"` | SaveFormat::Bmp | Handled | [290](../../crates/crysirror-krkr/src/image_api.rs#L290) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `"bmp24"` | SaveFormat::Bmp | Handled | [291](../../crates/crysirror-krkr/src/image_api.rs#L291) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `"bmp8"` | SaveFormat::Bmp | Handled | [292](../../crates/crysirror-krkr/src/image_api.rs#L292) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `"png"` | Local state/value operations | Handled | [293](../../crates/crysirror-krkr/src/image_api.rs#L293) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [294](../../crates/crysirror-krkr/src/image_api.rs#L294) |

### image_api.rs / save_layer_image

```rust
fn save_layer_image(rt:&mut Rt,t:Option<ObjectHandle>,args:Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `rt.host().loaded_plugins.contains("krglhwebp.dll") && (mode.to_ascii_lowercase().starts_with("webp") \|\| mode.eq_ignore_ascii_case(".webp"))` | encoder::webp | Handled | [306](../../crates/crysirror-krkr/src/image_api.rs#L306) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `m if m.starts_with("gif")` | Local state/value operations | Handled | [312](../../crates/crysirror-krkr/src/image_api.rs#L312) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `m if m.starts_with("tiff")` | Local state/value operations | Handled | [313](../../crates/crysirror-krkr/src/image_api.rs#L313) |
| `mode.to_ascii_lowercase().trim_start_matches('.')` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [314](../../crates/crysirror-krkr/src/image_api.rs#L314) |
| `condition` | `matches!(mode.to_ascii_lowercase().trim_start_matches('.'),"jpg"\|"jpeg"\|"tlg"\|"tlg5"\|"tlg6")` | Local state/value operations | Handled | [318](../../crates/crysirror-krkr/src/image_api.rs#L318) |

### image_api/encoder.rs / options

```rust
fn options(rt: &Rt, mime: &str, options: Option<ObjectHandle>) -> Result<SaveFormat>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `(key.as_str(), mime.as_str(), v)` | `("quality", "image/jpeg", _)` | Local state/value operations | Handled | [28](../../crates/crysirror-krkr/src/image_api/encoder.rs#L28) |
| `(key.as_str(), mime.as_str(), v)` | `("depth", _, _)` | Local state/value operations | Handled | [29](../../crates/crysirror-krkr/src/image_api/encoder.rs#L29) |
| `(key.as_str(), mime.as_str(), v)` | `("version", "image/gif", 9 \| 10)` | Local state/value operations | Handled | [30](../../crates/crysirror-krkr/src/image_api/encoder.rs#L30) |
| `(key.as_str(), mime.as_str(), v)` | `("scanmethod", "image/gif", 7 \| 8)` | Local state/value operations | Handled | [31](../../crates/crysirror-krkr/src/image_api/encoder.rs#L31) |
| `(key.as_str(), mime.as_str(), v)` | `("render", "image/jpeg", 11 \| 12)` | Local state/value operations | Handled | [32](../../crates/crysirror-krkr/src/image_api/encoder.rs#L32) |
| `(key.as_str(), mime.as_str(), v)` | `("compression", "image/tiff", 2)` | Local state/value operations | Handled | [33](../../crates/crysirror-krkr/src/image_api/encoder.rs#L33) |
| `(key.as_str(), mime.as_str(), v)` | `("compression", "image/tiff", 3 \| 4)` | Local state/value operations | Handled | [34](../../crates/crysirror-krkr/src/image_api/encoder.rs#L34) |
| `(key.as_str(), mime.as_str(), v)` | `("compression", "image/tiff", 5)` | Local state/value operations | Handled | [35](../../crates/crysirror-krkr/src/image_api/encoder.rs#L35) |
| `(key.as_str(), mime.as_str(), v)` | `("compression", "image/tiff" \| "image/bmp", 6)` | Local state/value operations | Handled | [36](../../crates/crysirror-krkr/src/image_api/encoder.rs#L36) |
| `(key.as_str(), mime.as_str(), v)` | `("transform" \| "tansform", _, 13..=17)` | Local state/value operations | Handled | [37](../../crates/crysirror-krkr/src/image_api/encoder.rs#L37) |
| `(key.as_str(), mime.as_str(), v)` | `_` | Local state/value operations | Unsupported: saveImage / {mime} parameter {key}={v} | [46](../../crates/crysirror-krkr/src/image_api/encoder.rs#L46) |

### image_api/encoder.rs / webp

```rust
fn webp(rt: &Rt, meta: Option<ObjectHandle>) -> Result<SaveFormat>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key.as_str()` | `"lossless"` | Local state/value operations | Handled | [109](../../crates/crysirror-krkr/src/image_api/encoder.rs#L109) |
| `key.as_str()` | `"quality"` | Local state/value operations | Handled | [110](../../crates/crysirror-krkr/src/image_api/encoder.rs#L110) |
| `key.as_str()` | `"method"` | Local state/value operations | Handled | [111](../../crates/crysirror-krkr/src/image_api/encoder.rs#L111) |
| `key.as_str()` | `"image_hint"` | Local state/value operations | Handled | [112](../../crates/crysirror-krkr/src/image_api/encoder.rs#L112) |
| `key.as_str()` | `"target_size"` | Local state/value operations | Handled | [113](../../crates/crysirror-krkr/src/image_api/encoder.rs#L113) |
| `key.as_str()` | `"target_PSNR"` | Local state/value operations | Handled | [114](../../crates/crysirror-krkr/src/image_api/encoder.rs#L114) |
| `key.as_str()` | `"segments"` | Local state/value operations | Handled | [115](../../crates/crysirror-krkr/src/image_api/encoder.rs#L115) |
| `key.as_str()` | `"sns_strength"` | Local state/value operations | Handled | [116](../../crates/crysirror-krkr/src/image_api/encoder.rs#L116) |
| `key.as_str()` | `"filter_strength"` | Local state/value operations | Handled | [117](../../crates/crysirror-krkr/src/image_api/encoder.rs#L117) |
| `key.as_str()` | `"filter_sharpness"` | Local state/value operations | Handled | [118](../../crates/crysirror-krkr/src/image_api/encoder.rs#L118) |
| `key.as_str()` | `"filter_type"` | Local state/value operations | Handled | [119](../../crates/crysirror-krkr/src/image_api/encoder.rs#L119) |
| `key.as_str()` | `"autofilter"` | Local state/value operations | Handled | [120](../../crates/crysirror-krkr/src/image_api/encoder.rs#L120) |
| `key.as_str()` | `"alpha_compression"` | Local state/value operations | Handled | [121](../../crates/crysirror-krkr/src/image_api/encoder.rs#L121) |
| `key.as_str()` | `"alpha_filtering"` | Local state/value operations | Handled | [122](../../crates/crysirror-krkr/src/image_api/encoder.rs#L122) |
| `key.as_str()` | `"alpha_quality"` | Local state/value operations | Handled | [123](../../crates/crysirror-krkr/src/image_api/encoder.rs#L123) |
| `key.as_str()` | `"pass"` | Local state/value operations | Handled | [124](../../crates/crysirror-krkr/src/image_api/encoder.rs#L124) |
| `key.as_str()` | `"show_compressed"` | Local state/value operations | Handled | [125](../../crates/crysirror-krkr/src/image_api/encoder.rs#L125) |
| `key.as_str()` | `"preprocessing"` | Local state/value operations | Handled | [126](../../crates/crysirror-krkr/src/image_api/encoder.rs#L126) |
| `key.as_str()` | `"partitions"` | Local state/value operations | Handled | [127](../../crates/crysirror-krkr/src/image_api/encoder.rs#L127) |
| `key.as_str()` | `"partition_limit"` | Local state/value operations | Handled | [128](../../crates/crysirror-krkr/src/image_api/encoder.rs#L128) |
| `key.as_str()` | `"emulate_jpeg_size"` | Local state/value operations | Handled | [129](../../crates/crysirror-krkr/src/image_api/encoder.rs#L129) |
| `key.as_str()` | `"thread_level"` | Local state/value operations | Handled | [130](../../crates/crysirror-krkr/src/image_api/encoder.rs#L130) |
| `key.as_str()` | `"low_memory"` | Local state/value operations | Handled | [131](../../crates/crysirror-krkr/src/image_api/encoder.rs#L131) |
| `key.as_str()` | `"near_lossless"` | Local state/value operations | Handled | [132](../../crates/crysirror-krkr/src/image_api/encoder.rs#L132) |
| `key.as_str()` | `"exact"` | Local state/value operations | Handled | [133](../../crates/crysirror-krkr/src/image_api/encoder.rs#L133) |
| `key.as_str()` | `"use_delta_palette"` | Local state/value operations | Handled | [134](../../crates/crysirror-krkr/src/image_api/encoder.rs#L134) |
| `key.as_str()` | `"use_sharp_yuv"` | Local state/value operations | Handled | [135](../../crates/crysirror-krkr/src/image_api/encoder.rs#L135) |
| `key.as_str()` | `"qmin"` | Local state/value operations | Handled | [136](../../crates/crysirror-krkr/src/image_api/encoder.rs#L136) |
| `key.as_str()` | `"qmax"` | Local state/value operations | Handled | [137](../../crates/crysirror-krkr/src/image_api/encoder.rs#L137) |
| `key.as_str()` | `_` | Local state/value operations | Handled | [138](../../crates/crysirror-krkr/src/image_api/encoder.rs#L138) |

### input_delivery.rs / Delivery::posted

```rust
fn posted(
        frame: InputFrame,
        window: ObjectHandle,
        method: &'static str,
        key: i64,
        flags: i64,
    ) -> Self
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `method == "onKeyPress"` | Local state/value operations | Handled | [73](../../crates/crysirror-krkr/src/input_delivery.rs#L73) |

### kag.rs / install_profile

```rust
fn install_profile(rt: &mut Rt, profile: Profile) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name; under name="ignoreCR" \| "processSpecialTags" \| "debugLevel"` | `"ignoreCR"` | Local state/value operations | Handled | [507](../../crates/crysirror-krkr/src/kag.rs#L507) |
| `name; under name="ignoreCR" \| "processSpecialTags" \| "debugLevel"` | `"processSpecialTags"` | Local state/value operations | Handled | [508](../../crates/crysirror-krkr/src/kag.rs#L508) |
| `name; under name="ignoreCR" \| "processSpecialTags" \| "debugLevel"` | `_` | h.wrap, KagError::host | Handled | [509](../../crates/crysirror-krkr/src/kag.rs#L509) |
| `name` | `"ignoreCR" \| "processSpecialTags" \| "debugLevel"` | h.wrap, KagError::host | Handled | [505](../../crates/crysirror-krkr/src/kag.rs#L505) |
| `name` | `"curStorage"` | Local state/value operations | Handled | [519](../../crates/crysirror-krkr/src/kag.rs#L519) |
| `name` | `_` | Local state/value operations | Unsupported: read-only KAG parser property | [527](../../crates/crysirror-krkr/src/kag.rs#L527) |

### kag_ext.rs / install

```rust
fn install(rt: &mut Rt, c: ObjectHandle, profile: Profile) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `profile == Profile::Ex && !matches!(name, "multiLineTagEnabled" \| "paramMacros")` | Local state/value operations | Handled | [449](../../crates/crysirror-krkr/src/kag_ext.rs#L449) |
| `condition` | `matches!(name, "multiLineTagEnabled" \| "paramMacros")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [449](../../crates/crysirror-krkr/src/kag_ext.rs#L449) |
| `condition` | `name == "attribNameMacros" && profile != Profile::Exb` | Local state/value operations | Handled | [452](../../crates/crysirror-krkr/src/kag_ext.rs#L452) |
| `name` | `"multiLineTagEnabled"` | Variant::Integer | Handled | [463](../../crates/crysirror-krkr/src/kag_ext.rs#L463) |
| `name` | `"numericMacroArgumentsEnabled"` | Variant::Integer | Handled | [464](../../crates/crysirror-krkr/src/kag_ext.rs#L464) |
| `name` | `"localVariablesDepth"` | Variant::Integer | Handled | [467](../../crates/crysirror-krkr/src/kag_ext.rs#L467) |
| `name` | `"whileStackDepth"` | Variant::Integer | Handled | [468](../../crates/crysirror-krkr/src/kag_ext.rs#L468) |
| `name` | `"ifLevel"` | Variant::Integer | Handled | [469](../../crates/crysirror-krkr/src/kag_ext.rs#L469) |
| `name` | `"currentLocalVariables" \| "lf"` | Variant::self_bound | Handled | [470](../../crates/crysirror-krkr/src/kag_ext.rs#L470) |
| `name` | `"prelf"` | Variant::self_bound | Handled | [474](../../crates/crysirror-krkr/src/kag_ext.rs#L474) |
| `name` | `"localVariables"` | Variant::Object | Handled | [477](../../crates/crysirror-krkr/src/kag_ext.rs#L477) |
| `name` | `"attribNameMacros" if p.is_exb()` | Variant::Object | Handled | [478](../../crates/crysirror-krkr/src/kag_ext.rs#L478) |
| `name` | `"pmacros" \| "paramMacros"` | Variant::Object | Handled | [479](../../crates/crysirror-krkr/src/kag_ext.rs#L479) |
| `name` | `"enableNP"` | Variant::Integer | Handled | [480](../../crates/crysirror-krkr/src/kag_ext.rs#L480) |
| `name` | `"fuzzyReturn"` | Variant::Integer | Handled | [481](../../crates/crysirror-krkr/src/kag_ext.rs#L481) |
| `name` | `"returnErrorStorage"` | Variant::String | Handled | [482](../../crates/crysirror-krkr/src/kag_ext.rs#L482) |
| `name` | `_` | Local state/value operations | Unsupported: unknown ExtKAGParser property | [483](../../crates/crysirror-krkr/src/kag_ext.rs#L483) |
| `condition; under name="multiLineTagEnabled" \| "numericMacroArgumentsEnabled"` | `name == "multiLineTagEnabled"` | Local state/value operations | Handled | [488](../../crates/crysirror-krkr/src/kag_ext.rs#L488) |
| `name` | `"multiLineTagEnabled" \| "numericMacroArgumentsEnabled"` | Local state/value operations | Handled | [487](../../crates/crysirror-krkr/src/kag_ext.rs#L487) |
| `name` | `"fuzzyReturn"` | Local state/value operations | Handled | [496](../../crates/crysirror-krkr/src/kag_ext.rs#L496) |
| `name` | `"enableNP"` | Local state/value operations | Handled | [501](../../crates/crysirror-krkr/src/kag_ext.rs#L501) |
| `name` | `"returnErrorStorage"` | Local state/value operations | Handled | [506](../../crates/crysirror-krkr/src/kag_ext.rs#L506) |
| `name` | `_` | Local state/value operations | Unsupported: ExtKAGParser {name} is read-only | [513](../../crates/crysirror-krkr/src/kag_ext.rs#L513) |

### kag_ext.rs / prepare_tag_values

```rust
fn prepare_tag_values(
    rt: &mut Rt,
    h: ObjectHandle,
    original: &Tag,
    resolved: &Tag,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name != "tagname" && name != "cond" && resolved .attributes .iter() .any(\|a\| a.name() == Some(name.as_str()))` | Local state/value operations | Handled | [224](../../crates/crysirror-krkr/src/kag_ext.rs#L224) |

### kag_ext_save.rs / decode

```rust
fn decode(rt: &Rt, h: ObjectHandle, ordered_pairs: bool) -> Result<(NativeExtControl, Vec<Vec<Attribute>>)>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `number(rt, sentinel, key, 4 * 1024 * 1024)? != value` | Local state/value operations | Unsupported: native Ext call/while sentinel mismatch | [327](../../crates/crysirror-krkr/src/kag_ext_save.rs#L327) |

### kaicho_plugin.rs / effect

```rust
fn effect(rt: &mut Rt, name: &str, options: ObjectHandle) -> Result<SubtreeTransitionEffect>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "blur"` | Local state/value operations | Handled | [57](../../crates/crysirror-krkr/src/kaicho_plugin.rs#L57) |
| `condition` | `name == "blur"` | Local state/value operations | Handled | [75](../../crates/crysirror-krkr/src/kaicho_plugin.rs#L75) |

### layer_ex.rs / glitch_transition

```rust
fn glitch_transition(rt: &mut Rt, name: &str, options: ObjectHandle, has_source: bool) -> Result<GlitchStart>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "loopglitch"` | Local state/value operations | Handled | [273](../../crates/crysirror-krkr/src/layer_ex.rs#L273) |
| `condition` | `name == "glitch"` | Local state/value operations | Handled | [289](../../crates/crysirror-krkr/src/layer_ex.rs#L289) |

### memfile_plugin.rs / request

```rust
fn request(rt: &mut Rt, request: StorageRequest) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under request.action=StorageAction::ReadBinary` | `!matches!(request.mode.as_str(), "" \| "b")` | Local state/value operations | Unsupported: memfile: offset read stream modes are not mapped | [193](../../crates/crysirror-krkr/src/memfile_plugin.rs#L193) |
| `condition; under request.action=StorageAction::WriteBinary(bytes)` | `!matches!(request.mode.as_str(), "" \| "b")` | Local state/value operations | Unsupported: memfile: offset/append stream modes are not mapped | [207](../../crates/crysirror-krkr/src/memfile_plugin.rs#L207) |

### menus.rs / poll

```rust
fn poll(
    rt: &mut Rt,
    host: &mut dyn crysirror_core::service::HostServices,
    client: crysirror_core::state::ClientId,
) -> anyhow::Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `event.menu_bar != Some(id) \|\| event.widget.owner != client.0` | Local state/value operations | Handled | [796](../../crates/crysirror-krkr/src/menus.rs#L796) |

### menus.rs / set_bitmap

```rust
fn set_bitmap(rt: &mut Rt, h: ObjectHandle, name: &str, value: &Variant) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"bmpChecked"` | Local state/value operations | Handled | [209](../../crates/crysirror-krkr/src/menus.rs#L209) |
| `name` | `"bmpUnchecked"` | Local state/value operations | Handled | [210](../../crates/crysirror-krkr/src/menus.rs#L210) |
| `name` | `_` | Local state/value operations | Handled | [211](../../crates/crysirror-krkr/src/menus.rs#L211) |

### menus.rs / sync

```rust
fn sync(host: &mut KrkrHost) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!specs.iter().any(\|s\| old["id"] == s.id)` | host.ui_op | Handled | [298](../../crates/crysirror-krkr/src/menus.rs#L298) |

### messenger.rs / install

```rust
fn install(rt: &mut Rt) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `v.is_truthy() && !enabled(rt, h) && let V::String(key) = rt.object_member(h, "__storeHWND")` | Local state/value operations | Handled | [171](../../crates/crysirror-krkr/src/messenger.rs#L171) |
| `condition; under mode.to_integer()?=0` | `!matches!(a[2], V::String(_) \| V::Object(_) \| V::Closure(_))` | TjsError::runtime | Unsupported: expected TJS message receiver | [214](../../crates/crysirror-krkr/src/messenger.rs#L214) |
| `mode.to_integer()?` | `0` | TjsError::bad_param_count, TjsError::runtime, V::Object | Handled | [210](../../crates/crysirror-krkr/src/messenger.rs#L210) |
| `mode.to_integer()?` | `1` | Local state/value operations | Handled | [220](../../crates/crysirror-krkr/src/messenger.rs#L220) |
| `mode.to_integer()?` | `_` | TjsError::runtime | Unsupported: invalid registration mode | [223](../../crates/crysirror-krkr/src/messenger.rs#L223) |

### messenger.rs / install_receiver

```rust
fn install_receiver(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "wmrStart"` | Local state/value operations | Handled | [149](../../crates/crysirror-krkr/src/messenger.rs#L149) |

### messenger.rs / send

```rust
fn send(rt: &mut Rt, h: H, name: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.starts_with("post")` | TjsError::runtime | Handled | [114](../../crates/crysirror-krkr/src/messenger.rs#L114) |

### messenger.rs / store

```rust
fn store(rt: &mut Rt, h: H, key: &str) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key.len() > 128 \|\| key.contains(['/', '\\', '\0', ':'])` | TjsError::runtime | Unsupported: invalid window key | [52](../../crates/crysirror-krkr/src/messenger.rs#L52) |

### minizip_plugin.rs / zip_add

```rust
fn zip_add(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `method` | `METHOD_STORE` | Local state/value operations | Handled | [242](../../crates/crysirror-krkr/src/minizip_plugin.rs#L242) |
| `method` | `METHOD_DEFLATE \| 1` | Method::Deflate | Handled | [243](../../crates/crysirror-krkr/src/minizip_plugin.rs#L243) |
| `method` | `METHOD_BZIP2 \| 2` | Method::Bzip2 | Handled | [244](../../crates/crysirror-krkr/src/minizip_plugin.rs#L244) |
| `method` | `METHOD_LZMA \| 3` | Method::Lzma | Handled | [245](../../crates/crysirror-krkr/src/minizip_plugin.rs#L245) |
| `method` | `_` | Variant::Integer | Handled | [247](../../crates/crysirror-krkr/src/minizip_plugin.rs#L247) |

### modal_window.rs / KrkrVm::modal_input

```rust
fn modal_input(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
    ) -> Result<InputFrame>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `event.widget.id == modal.widget + 3 && event.kind == "activate"` | Local state/value operations | Handled | [264](../../crates/crysirror-krkr/src/modal_window.rs#L264) |
| `condition` | `let Some(bit) = event .kind .strip_prefix("modal_press_") .and_then(\|s\| s.parse::<u64>().ok())` | Local state/value operations | Handled | [267](../../crates/crysirror-krkr/src/modal_window.rs#L267) |
| `condition` | `let Some(bit) = event .kind .strip_prefix("modal_release_") .and_then(\|s\| s.parse::<u64>().ok())` | Local state/value operations | Handled | [277](../../crates/crysirror-krkr/src/modal_window.rs#L277) |

### motion_plugin.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name=="EmotePlayer"` | Local state/value operations | Handled | [349](../../crates/crysirror-krkr/src/motion_plugin.rs#L349) |

### motion_plugin.rs / install_control

```rust
fn install_control(rt: &mut Rt, c: ObjectHandle, emote: bool) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some((_, id)) = name.rsplit_once("::").or_else(\|\| name.rsplit_once('/')) && !id.is_empty()` | Local state/value operations | Handled | [1326](../../crates/crysirror-krkr/src/motion_plugin.rs#L1326) |
| `key` | `"hairScale"` | Local state/value operations | Handled | [1342](../../crates/crysirror-krkr/src/motion_plugin.rs#L1342) |
| `key` | `"partsScale"` | Local state/value operations | Handled | [1343](../../crates/crysirror-krkr/src/motion_plugin.rs#L1343) |
| `key` | `_` | Local state/value operations | Handled | [1344](../../crates/crysirror-krkr/src/motion_plugin.rs#L1344) |
| `key` | `"hairScale"` | Local state/value operations | Handled | [1354](../../crates/crysirror-krkr/src/motion_plugin.rs#L1354) |
| `key` | `"partsScale"` | Local state/value operations | Handled | [1355](../../crates/crysirror-krkr/src/motion_plugin.rs#L1355) |
| `key` | `_` | Local state/value operations | Handled | [1356](../../crates/crysirror-krkr/src/motion_plugin.rs#L1356) |

### motion_plugin.rs / install_player

```rust
fn install_player(rt: &mut Rt, c: ObjectHandle, emote: bool) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key == "chara"` | Local state/value operations | Handled | [572](../../crates/crysirror-krkr/src/motion_plugin.rs#L572) |
| `condition` | `key == "motion"` | Local state/value operations | Handled | [583](../../crates/crysirror-krkr/src/motion_plugin.rs#L583) |
| `key` | `"playing"` | Local state/value operations | Handled | [607](../../crates/crysirror-krkr/src/motion_plugin.rs#L607) |
| `key` | `"allplaying"` | Local state/value operations | Handled | [608](../../crates/crysirror-krkr/src/motion_plugin.rs#L608) |
| `key` | `_` | Local state/value operations | Handled | [609](../../crates/crysirror-krkr/src/motion_plugin.rs#L609) |
| `key` | `"speed"` | Local state/value operations | Handled | [637](../../crates/crysirror-krkr/src/motion_plugin.rs#L637) |
| `key` | `"tickCount"` | Local state/value operations | Handled | [638](../../crates/crysirror-krkr/src/motion_plugin.rs#L638) |
| `key` | `"frameTickCount"` | Local state/value operations | Handled | [639](../../crates/crysirror-krkr/src/motion_plugin.rs#L639) |
| `key` | `"lastTime"` | Local state/value operations | Handled | [640](../../crates/crysirror-krkr/src/motion_plugin.rs#L640) |
| `key` | `"frameLastTime"` | Local state/value operations | Handled | [641](../../crates/crysirror-krkr/src/motion_plugin.rs#L641) |
| `key` | `"loopTime"` | Local state/value operations | Handled | [642](../../crates/crysirror-krkr/src/motion_plugin.rs#L642) |
| `key` | `"frameLoopTime"` | Local state/value operations | Handled | [643](../../crates/crysirror-krkr/src/motion_plugin.rs#L643) |
| `key` | `"opacity"` | f64::from | Handled | [644](../../crates/crysirror-krkr/src/motion_plugin.rs#L644) |
| `key` | `"visible"` | Local state/value operations | Handled | [645](../../crates/crysirror-krkr/src/motion_plugin.rs#L645) |
| `key` | `"completionType"` | Local state/value operations | Handled | [646](../../crates/crysirror-krkr/src/motion_plugin.rs#L646) |
| `key` | `"colorWeight"` | f64::from | Handled | [647](../../crates/crysirror-krkr/src/motion_plugin.rs#L647) |
| `key` | `"maskMode"` | Local state/value operations | Handled | [648](../../crates/crysirror-krkr/src/motion_plugin.rs#L648) |
| `key` | `_` | Local state/value operations | Handled | [649](../../crates/crysirror-krkr/src/motion_plugin.rs#L649) |
| `key` | `"speed" if n >= 0.` | Local state/value operations | Handled | [661](../../crates/crysirror-krkr/src/motion_plugin.rs#L661) |
| `key` | `"tickCount" if n >= 0.` | Local state/value operations | Handled | [662](../../crates/crysirror-krkr/src/motion_plugin.rs#L662) |
| `key` | `"frameTickCount" if n >= 0.` | Local state/value operations | Handled | [663](../../crates/crysirror-krkr/src/motion_plugin.rs#L663) |
| `key` | `"opacity" if (0. ..=255.).contains(&n)` | Local state/value operations | Handled | [664](../../crates/crysirror-krkr/src/motion_plugin.rs#L664) |
| `key` | `"visible"` | Local state/value operations | Handled | [665](../../crates/crysirror-krkr/src/motion_plugin.rs#L665) |
| `key` | `"completionType" if n == 0. \|\| n == 1. \|\| n == 2.` | Local state/value operations | Handled | [666](../../crates/crysirror-krkr/src/motion_plugin.rs#L666) |
| `key` | `"colorWeight"` | Local state/value operations | Handled | [667](../../crates/crysirror-krkr/src/motion_plugin.rs#L667) |
| `key` | `"maskMode" if n == MASK_ALPHA as f64 \|\| n == MASK_STENCIL as f64` | Local state/value operations | Handled | [668](../../crates/crysirror-krkr/src/motion_plugin.rs#L668) |
| `key` | `_` | Local state/value operations | Unsupported: Motion.Player.{key}={n} / supported motion property profile | [671](../../crates/crysirror-krkr/src/motion_plugin.rs#L671) |

### motion_plugin.rs / State::invalidate

```rust
fn invalidate(&mut self, id: usize) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self .loading .as_ref() .is_some_and(\|p\| p.manager == id \|\| p.result.0 == id)` | self.loading.take | Handled | [220](../../crates/crysirror-krkr/src/motion_plugin.rs#L220) |

### motion_plugin/query.rs / channel

```rust
fn channel(e: &EmoteLayerEdit, key: &str) -> Option<f32>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key` | `"left" \| "x"` | Local state/value operations | Handled | [235](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L235) |
| `key` | `"top" \| "y"` | Local state/value operations | Handled | [236](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L236) |
| `key` | `"angleDeg"` | Local state/value operations | Handled | [237](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L237) |
| `key` | `"angleRad"` | Local state/value operations | Handled | [238](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L238) |
| `key` | `"zoomX" \| "zoomY"` | Local state/value operations | Handled | [239](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L239) |
| `key` | `"slantX" \| "slantY"` | Local state/value operations | Handled | [240](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L240) |
| `key` | `"flipX" \| "flipY"` | Local state/value operations | Handled | [241](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L241) |
| `key` | `"visible"` | Local state/value operations | Handled | [242](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L242) |
| `key` | `"branchVisible"` | Local state/value operations | Handled | [243](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L243) |
| `key` | `"opacity"` | Local state/value operations | Handled | [244](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L244) |
| `key` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [245](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L245) |

### motion_plugin/query.rs / edit

```rust
fn edit(e: &mut EmoteLayerEdit, key: &str, n: f32) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key` | `"left" \| "x"` | Local state/value operations | Handled | [219](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L219) |
| `key` | `"top" \| "y"` | Local state/value operations | Handled | [220](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L220) |
| `key` | `"angleDeg"` | Local state/value operations | Handled | [221](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L221) |
| `key` | `"angleRad"` | Local state/value operations | Handled | [222](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L222) |
| `key` | `"zoomX" \| "zoomY"` | Local state/value operations | Handled | [223](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L223) |
| `key` | `"slantX" \| "slantY"` | Local state/value operations | Handled | [224](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L224) |
| `key` | `"flipX" \| "flipY"` | Local state/value operations | Handled | [225](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L225) |
| `key` | `"visible"` | Local state/value operations | Handled | [226](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L226) |
| `key` | `"branchVisible"` | Local state/value operations | Handled | [227](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L227) |
| `key` | `"opacity"` | Local state/value operations | Handled | [228](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L228) |
| `key` | `_` | Local state/value operations | Handled | [229](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L229) |

### motion_plugin/query.rs / install

```rust
fn install(rt: &mut Rt, c: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key == "syncWaiting"` | Local state/value operations | Handled | [338](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L338) |
| `condition` | `key == "syncWaiting"` | Local state/value operations | Handled | [348](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L348) |
| `condition` | `op == "isExistMotion"` | Variant::Integer | Handled | [398](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L398) |
| `condition` | `matches!(op, "getLayerGetter" \| "getLayerGetterList" \| "getLayerSetter") && scene.as_ref().is_none_or(\|s\| s.base_object.is_empty()) && let Some(resource) = &r` | Arc::new | Handled | [427](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L427) |
| `condition` | `matches!(op, "getLayerGetter" \| "getLayerGetterList" \| "getLayerSetter")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [427](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L427) |
| `condition` | `op == "getLayerNames"` | Local state/value operations | Handled | [441](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L441) |
| `condition` | `op == "getCommandList"` | Local state/value operations | Handled | [449](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L449) |
| `condition` | `op == "getLayerGetterList"` | Vec::with_capacity, Variant::Object | Handled | [458](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L458) |
| `condition` | `op == "findSource"` | Local state/value operations | Handled | [466](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L466) |
| `condition` | `op == "getLayerMotion"` | Local state/value operations | Handled | [475](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L475) |
| `condition` | `op == "getLayerSetter"` | Local state/value operations | Handled | [480](../../crates/crysirror-krkr/src/motion_plugin/query.rs#L480) |

### motion_plugin/view.rs / install

```rust
fn install(rt: &mut Rt, c: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key.starts_with("flip")` | Variant::Integer | Handled | [111](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L111) |
| `condition` | `key == "setCameraOffset" && a.len() == 1` | Local state/value operations | Handled | [135](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L135) |
| `condition; under key=_` | `key == "setScale"` | Local state/value operations | Handled | [154](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L154) |
| `key` | `"setZoom"` | Local state/value operations | Handled | [143](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L143) |
| `key` | `"setSlant"` | Local state/value operations | Handled | [144](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L144) |
| `key` | `"setFlip"` | Local state/value operations | Handled | [145](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L145) |
| `key` | `"setCameraOffset"` | Local state/value operations | Handled | [146](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L146) |
| `key` | `"setCoord"` | Local state/value operations | Handled | [147](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L147) |
| `key` | `_` | Local state/value operations | Handled | [154](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L154) |

### motion_plugin/view.rs / View::read

```rust
fn read(&self, key: &str) -> f32
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key` | `"x"` | Local state/value operations | Handled | [55](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L55) |
| `key` | `"y"` | Local state/value operations | Handled | [56](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L56) |
| `key` | `"angleRad"` | Local state/value operations | Handled | [57](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L57) |
| `key` | `"angleDeg"` | Local state/value operations | Handled | [58](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L58) |
| `key` | `"zoomX" \| "zoomY"` | Local state/value operations | Handled | [59](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L59) |
| `key` | `"slantX" \| "slantY"` | Local state/value operations | Handled | [60](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L60) |
| `key` | `_` | u8::from | Handled | [61](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L61) |

### motion_plugin/view.rs / View::write

```rust
fn write(&mut self, key: &str, n: f32) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key` | `"x"` | MotionChannel::constant | Handled | [66](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L66) |
| `key` | `"y"` | MotionChannel::constant | Handled | [67](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L67) |
| `key` | `"angleRad"` | MotionChannel::constant | Handled | [68](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L68) |
| `key` | `"angleDeg"` | MotionChannel::constant | Handled | [69](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L69) |
| `key` | `"zoomX" \| "zoomY"` | Local state/value operations | Handled | [70](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L70) |
| `key` | `"slantX" \| "slantY"` | Local state/value operations | Handled | [71](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L71) |
| `key` | `_` | Local state/value operations | Handled | [72](../../crates/crysirror-krkr/src/motion_plugin/view.rs#L72) |

### native_extra.rs / post_input

```rust
fn post_input(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name.as_str()` | `"onKeyDown"` | Local state/value operations | Handled | [268](../../crates/crysirror-krkr/src/native_extra.rs#L268) |
| `name.as_str()` | `"onKeyUp"` | Local state/value operations | Handled | [269](../../crates/crysirror-krkr/src/native_extra.rs#L269) |
| `name.as_str()` | `"onKeyPress"` | Local state/value operations | Handled | [270](../../crates/crysirror-krkr/src/native_extra.rs#L270) |
| `name.as_str()` | `_` | TjsError::runtime | Unsupported: Specified event name is unknown: {name} | [271](../../crates/crysirror-krkr/src/native_extra.rs#L271) |
| `condition` | `method == "onKeyPress"` | Local state/value operations | Handled | [282](../../crates/crysirror-krkr/src/native_extra.rs#L282) |

### native_extra.rs / release_touch

```rust
fn release_touch(
    rt: &mut Rt,
    t: Option<ObjectHandle>,
    a: Vec<Variant>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `rt.host().extra.touches.get(&id) == Some(&h.0)` | Local state/value operations | Handled | [233](../../crates/crysirror-krkr/src/native_extra.rs#L233) |

### native_extra.rs / State::invalidate

```rust
fn invalidate(&mut self, h: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.attention.is_some_and(\|(id, _)\| id == h.0)` | Local state/value operations | Handled | [22](../../crates/crysirror-krkr/src/native_extra.rs#L22) |

### native_members.rs / default_key_down

```rust
fn default_key_down(rt: &mut Rt, h: ObjectHandle, key: i64, shift: i64) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `(key == VK_TAB && shift & TVP_SS_SHIFT != 0 && shift & (TVP_SS_ALT \| TVP_SS_CTRL) == 0) \|\| matches!(key, VK_LEFT \| VK_UP)` | Local state/value operations | Handled | [299](../../crates/crysirror-krkr/src/native_members.rs#L299) |

### native_pad.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `*key == "title"` | Local state/value operations | Handled | [116](../../crates/crysirror-krkr/src/native_pad.rs#L116) |
| `condition` | `key.starts_with("font") && v.is_truthy()` | Local state/value operations | Unsupported: Pad.{key} / styled editor text presentation | [192](../../crates/crysirror-krkr/src/native_pad.rs#L192) |
| `condition` | `matches!(key, "width" \| "height") && !(70..=8192).contains(&n) \|\| key == "opacity" && !(0..=255).contains(&n) \|\| key == "showScrollBars" && !(0..=3).contains(&n) \|\| matches!(key, "fontHeight" \| "fontSize") && (!(1..=512).contains(&n.unsigned_abs()))` | TjsError::runtime | Unsupported: Pad property out of range | [201](../../crates/crysirror-krkr/src/native_pad.rs#L201) |
| `condition` | `key == "fontSize"` | Variant::Integer | Handled | [217](../../crates/crysirror-krkr/src/native_pad.rs#L217) |
| `condition` | `key == "fontHeight"` | Variant::Integer | Handled | [223](../../crates/crysirror-krkr/src/native_pad.rs#L223) |

### native_pad.rs / poll

```rust
fn poll(rt: &mut Rt, host: &mut dyn HostServices, client: ClientId) -> anyhow::Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `number(&rt.host().pads.objects[&id], "showScrollBars") & 2 != 0` | serde_json::from_slice, host.query_engine, EngineQuery::UiInteraction, EngineQuery::UiWidget | Handled | [347](../../crates/crysirror-krkr/src/native_pad.rs#L347) |

### native_rect.rs / edges

```rust
fn edges(rt: &Rt, object: ObjectHandle) -> Result<Edges>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!rt.object_valid(object) \|\| !rt.has_object_member(object, FIELDS[0]) \|\| !rt .object_class_infos(object) .iter() .any(\|name\| name == "Rect")` | TjsError::runtime | Unsupported: Rect instance required | [20](../../crates/crysirror-krkr/src/native_rect.rs#L20) |

### native_rect.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"setSize"` | Local state/value operations | Handled | [188](../../crates/crysirror-krkr/src/native_rect.rs#L188) |
| `name` | `"setOffset"` | Local state/value operations | Handled | [189](../../crates/crysirror-krkr/src/native_rect.rs#L189) |
| `name` | `"addOffset"` | Local state/value operations | Handled | [195](../../crates/crysirror-krkr/src/native_rect.rs#L195) |
| `name` | `"clear" \| "set"` | Local state/value operations | Handled | [201](../../crates/crysirror-krkr/src/native_rect.rs#L201) |
| `name` | `_` | Local state/value operations | Handled | [202](../../crates/crysirror-krkr/src/native_rect.rs#L202) |
| `condition; under name="clip" \| "union"` | `name == "clip"` | Local state/value operations | Handled | [227](../../crates/crysirror-krkr/src/native_rect.rs#L227) |
| `name` | `"clip" \| "union"` | Local state/value operations | Handled | [226](../../crates/crysirror-krkr/src/native_rect.rs#L226) |
| `name` | `"intersects"` | Local state/value operations | Handled | [239](../../crates/crysirror-krkr/src/native_rect.rs#L239) |
| `name` | `"included"` | Local state/value operations | Handled | [240](../../crates/crysirror-krkr/src/native_rect.rs#L240) |
| `name` | `"equal"` | Local state/value operations | Handled | [243](../../crates/crysirror-krkr/src/native_rect.rs#L243) |
| `name` | `_` | Local state/value operations | Handled | [244](../../crates/crysirror-krkr/src/native_rect.rs#L244) |

### natives.rs / composite_source

```rust
fn composite_source(
    rt: &Rt,
    h: ObjectHandle,
    src: ObjectHandle,
    dest: &LayerState,
    source: &LayerState,
    rect: [i64; 4],
    at: [i64; 2],
    opacity: u8,
    replace: bool,
    mode: i64,
) -> Option<crysirror_core::image_processing::ImageInput>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `(replace, dest.kind == 1, alpha_source)` | `_ if mode == -1` | Local state/value operations | Handled | [3643](../../crates/crysirror-krkr/src/natives.rs#L3643) |
| `(replace, dest.kind == 1, alpha_source)` | `(true, _, _)` | Local state/value operations | Handled | [3644](../../crates/crysirror-krkr/src/natives.rs#L3644) |
| `(replace, dest.kind == 1, alpha_source)` | `(false, false, true)` | Local state/value operations | Handled | [3645](../../crates/crysirror-krkr/src/natives.rs#L3645) |
| `(replace, dest.kind == 1, alpha_source)` | `(false, false, false)` | Local state/value operations | Handled | [3646](../../crates/crysirror-krkr/src/natives.rs#L3646) |
| `(replace, dest.kind == 1, alpha_source)` | `(false, true, true)` | Local state/value operations | Handled | [3647](../../crates/crysirror-krkr/src/natives.rs#L3647) |
| `(replace, dest.kind == 1, alpha_source)` | `(false, true, false)` | Local state/value operations | Handled | [3648](../../crates/crysirror-krkr/src/natives.rs#L3648) |

### natives.rs / draw_face

```rust
fn draw_face(rt: &Rt, h: ObjectHandle) -> i64
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `rt.host().layers.get(&h.0).map_or(2, \|l\| l.kind)` | `1 \| 3 \| 4 \| 5 \| 8 \| 9 \| 10 \| 11` | Local state/value operations | Handled | [2968](../../crates/crysirror-krkr/src/natives.rs#L2968) |
| `rt.host().layers.get(&h.0).map_or(2, \|l\| l.kind)` | `12` | Local state/value operations | Handled | [2969](../../crates/crysirror-krkr/src/natives.rs#L2969) |
| `rt.host().layers.get(&h.0).map_or(2, \|l\| l.kind)` | `_` | Local state/value operations | Handled | [2970](../../crates/crysirror-krkr/src/natives.rs#L2970) |

### natives.rs / font_properties

```rust
fn font_properties(rt: &mut Rt, font: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `*name` | `"face"` | Variant::String, String::new | Handled | [1780](../../crates/crysirror-krkr/src/natives.rs#L1780) |
| `*name` | `"height"` | Variant::Integer | Handled | [1781](../../crates/crysirror-krkr/src/natives.rs#L1781) |
| `*name` | `_` | Variant::Integer | Handled | [1782](../../crates/crysirror-krkr/src/natives.rs#L1782) |

### natives.rs / install_layer

```rust
fn install_layer(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!(0..=31).contains(&kind)` | TjsError::runtime | Unsupported: invalid Layer.type | [1983](../../crates/crysirror-krkr/src/natives.rs#L1983) |
| `condition` | `id == h.0` | TjsError::runtime | Unsupported: native parent cycle | [2711](../../crates/crysirror-krkr/src/natives.rs#L2711) |

### natives.rs / install_scripts

```rust
fn install_scripts(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.to_ascii_lowercase().ends_with(".pbd") \|\| rt.host().storage()?.resolve(&name).is_some()` | Local state/value operations | Handled | [918](../../crates/crysirror-krkr/src/natives.rs#L918) |
| `condition` | `matches!(a.get(1), None \| Some(Variant::Void)) \|\| matches!(a.get(1), Some(Variant::String(name)) if name.is_empty())` | Local state/value operations | Handled | [970](../../crates/crysirror-krkr/src/natives.rs#L970) |

### natives.rs / install_window

```rust
fn install_window(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"minWidth"` | Local state/value operations | Handled | [1288](../../crates/crysirror-krkr/src/natives.rs#L1288) |
| `name` | `"minHeight"` | Local state/value operations | Handled | [1289](../../crates/crysirror-krkr/src/natives.rs#L1289) |
| `name` | `"maxWidth"` | Local state/value operations | Handled | [1290](../../crates/crysirror-krkr/src/natives.rs#L1290) |
| `name` | `_` | Local state/value operations | Handled | [1291](../../crates/crysirror-krkr/src/natives.rs#L1291) |

### natives.rs / layer_copy

```rust
fn layer_copy(
    rt: &mut Rt,
    t: Option<ObjectHandle>,
    a: Vec<Variant>,
    replace: bool,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `rt.host().layer(h)?.kind` | `2 \| 13..=28` | Local state/value operations | Handled | [3328](../../crates/crysirror-krkr/src/natives.rs#L3328) |
| `rt.host().layer(h)?.kind` | `12` | Local state/value operations | Handled | [3329](../../crates/crysirror-krkr/src/natives.rs#L3329) |
| `rt.host().layer(h)?.kind` | `_` | Local state/value operations | Handled | [3330](../../crates/crysirror-krkr/src/natives.rs#L3330) |
| `condition` | `atop && !matches!(mode, 2 \| 13 \| 128 \| 16 \| 17)` | Local state/value operations | Handled | [3359](../../crates/crysirror-krkr/src/natives.rs#L3359) |
| `(atop, mode)` | `(false, _)` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [3374](../../crates/crysirror-krkr/src/natives.rs#L3374) |
| `(atop, mode)` | `_ if copy_main` | Local state/value operations | Handled | [3375](../../crates/crysirror-krkr/src/natives.rs#L3375) |
| `(atop, mode)` | `(true, 2 \| 13 \| 128)` | Local state/value operations | Handled | [3376](../../crates/crysirror-krkr/src/natives.rs#L3376) |
| `(atop, mode)` | `(true, 16)` | Local state/value operations | Handled | [3377](../../crates/crysirror-krkr/src/natives.rs#L3377) |
| `(atop, mode)` | `(true, 17)` | Local state/value operations | Handled | [3378](../../crates/crysirror-krkr/src/natives.rs#L3378) |
| `(atop, mode)` | `(true, m)` | Local state/value operations | Unsupported: {member} holdAlpha mode {m} / keep-alpha canvas blend for this operation mode | [3379](../../crates/crysirror-krkr/src/natives.rs#L3379) |
| `condition` | `!matches!(mode, 2 \| 128) && atop_mode.is_none()` | Local state/value operations | Unsupported: {member} mode {mode} / canvas blend operation modes | [3396](../../crates/crysirror-krkr/src/natives.rs#L3396) |

### natives.rs / layer_get_layer_at

```rust
fn layer_get_layer_at(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `exclude_self && id == h.0` | Local state/value operations | Handled | [2882](../../crates/crysirror-krkr/src/natives.rs#L2882) |
| `condition` | `kind == 1` | TjsError::runtime | Handled | [2890](../../crates/crysirror-krkr/src/natives.rs#L2890) |
| `condition; under receiver=else: kind == 1` | `layer.kind == 1` | Local state/value operations | Handled | [2898](../../crates/crysirror-krkr/src/natives.rs#L2898) |

### natives.rs / layer_instance_defaults

```rust
fn layer_instance_defaults(rt: &mut Rt, h: ObjectHandle, window: ObjectHandle) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key == "__preLeft"` | Local state/value operations | Handled | [1877](../../crates/crysirror-krkr/src/natives.rs#L1877) |

### natives.rs / layer_node_enabled_plain

```rust
fn layer_node_enabled_plain(rt: &Rt, h: ObjectHandle) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!rt.object_member(ObjectHandle(id), "__lp_enabled").is_truthy()` | Local state/value operations | Handled | [161](../../crates/crysirror-krkr/src/natives.rs#L161) |

### natives.rs / layer_operate_affine

```rust
fn layer_operate_affine(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(mode, 2 \| 128)` | Local state/value operations | Unsupported: {M} mode {mode} / canvas blend operation modes | [4013](../../crates/crysirror-krkr/src/natives.rs#L4013) |

### natives.rs / layer_operate_stretch

```rust
fn layer_operate_stretch(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(mode, 2 \| 128)` | Local state/value operations | Unsupported: {M} mode {mode} / canvas blend operation modes | [3910](../../crates/crysirror-krkr/src/natives.rs#L3910) |

### natives.rs / ps_blend

```rust
fn ps_blend(mode: i64) -> Option<crysirror_core::image_processing::PsBlend>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `mode` | `13` | Local state/value operations | Handled | [3518](../../crates/crysirror-krkr/src/natives.rs#L3518) |
| `mode` | `14` | Local state/value operations | Handled | [3519](../../crates/crysirror-krkr/src/natives.rs#L3519) |
| `mode` | `15` | Local state/value operations | Handled | [3520](../../crates/crysirror-krkr/src/natives.rs#L3520) |
| `mode` | `16` | Local state/value operations | Handled | [3521](../../crates/crysirror-krkr/src/natives.rs#L3521) |
| `mode` | `17` | Local state/value operations | Handled | [3522](../../crates/crysirror-krkr/src/natives.rs#L3522) |
| `mode` | `18` | Local state/value operations | Handled | [3523](../../crates/crysirror-krkr/src/natives.rs#L3523) |
| `mode` | `19` | Local state/value operations | Handled | [3524](../../crates/crysirror-krkr/src/natives.rs#L3524) |
| `mode` | `20` | Local state/value operations | Handled | [3525](../../crates/crysirror-krkr/src/natives.rs#L3525) |
| `mode` | `21` | Local state/value operations | Handled | [3526](../../crates/crysirror-krkr/src/natives.rs#L3526) |
| `mode` | `23` | Local state/value operations | Handled | [3527](../../crates/crysirror-krkr/src/natives.rs#L3527) |
| `mode` | `24` | Local state/value operations | Handled | [3528](../../crates/crysirror-krkr/src/natives.rs#L3528) |
| `mode` | `25` | Local state/value operations | Handled | [3529](../../crates/crysirror-krkr/src/natives.rs#L3529) |
| `mode` | `22` | Local state/value operations | Handled | [3530](../../crates/crysirror-krkr/src/natives.rs#L3530) |
| `mode` | `26` | Local state/value operations | Handled | [3531](../../crates/crysirror-krkr/src/natives.rs#L3531) |
| `mode` | `27` | Local state/value operations | Handled | [3532](../../crates/crysirror-krkr/src/natives.rs#L3532) |
| `mode` | `28` | Local state/value operations | Handled | [3533](../../crates/crysirror-krkr/src/natives.rs#L3533) |
| `mode` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [3534](../../crates/crysirror-krkr/src/natives.rs#L3534) |

### offline_plugins.rs / members

```rust
fn members(rt: &mut Rt, h: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "finalize"` | Local state/value operations | Handled | [439](../../crates/crysirror-krkr/src/offline_plugins.rs#L439) |

### offline_plugins.rs / Rumble::snapshot

```rust
fn snapshot(
        &mut self,
        pads: &[crysirror_core::service::ControllerInputSample],
    ) -> Vec<(u32, [u16; 2])>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!pads.iter().take(4).any(\|p\| p.id == id)` | Local state/value operations | Handled | [364](../../crates/crysirror-krkr/src/offline_plugins.rs#L364) |

### ole.rs / bind

```rust
fn bind(rt: &mut Rt, h: H, prog: &str) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op != "set"` | Local state/value operations | Handled | [220](../../crates/crysirror-krkr/src/ole.rs#L220) |

### ole.rs / dispatch

```rust
fn dispatch(rt: &mut Rt, h: H, k: Kind, name: &str, set: bool, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `(&p[0], key)` | `(V::String(a), V::String(b)) if mode == 1` | Local state/value operations | Handled | [266](../../crates/crysirror-krkr/src/ole.rs#L266) |
| `(&p[0], key)` | `(a, b)` | Local state/value operations | Handled | [267](../../crates/crysirror-krkr/src/ole.rs#L267) |
| `condition; under (n.as_str(), set)=("item", _) \| ("add" \| "remove", false) \| ("key", true)` | `n == "key" && find(&value).is_some_and(\|j\| j != i)` | Local state/value operations | Unsupported: duplicate key | [313](../../crates/crysirror-krkr/src/ole.rs#L313) |
| `condition; under (n.as_str(), set)=("item", _) \| ("add" \| "remove", false) \| ("key", true)` | `matches!(n.as_str(), "remove" \| "key")` | Local state/value operations | Unsupported: missing key | [329](../../crates/crysirror-krkr/src/ole.rs#L329) |

### ole.rs / install

```rust
fn install(rt: &mut Rt) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `base == "WIN32OLE" && kind(&prog).is_none()` | Local state/value operations | Unsupported: unregistered ProgID | [72](../../crates/crysirror-krkr/src/ole.rs#L72) |

### ole.rs / kind

```rust
fn kind(name: &str) -> Option<Kind>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name.to_ascii_lowercase().as_str()` | `"scripting.filesystemobject"` | Local state/value operations | Handled | [40](../../crates/crysirror-krkr/src/ole.rs#L40) |
| `name.to_ascii_lowercase().as_str()` | `"vbscript.regexp" \| "vbscript.regexp.55"` | Local state/value operations | Handled | [41](../../crates/crysirror-krkr/src/ole.rs#L41) |
| `name.to_ascii_lowercase().as_str()` | `"scripting.dictionary" \| "{ee09b103-97e0-11cf-978f-00a02463e06f}"` | Local state/value operations | Handled | [42](../../crates/crysirror-krkr/src/ole.rs#L42) |
| `name.to_ascii_lowercase().as_str()` | `"adodb.stream" \| "{00000566-0000-0010-8000-00aa006d2ea4}"` | Local state/value operations | Handled | [43](../../crates/crysirror-krkr/src/ole.rs#L43) |
| `name.to_ascii_lowercase().as_str()` | `"microsoft.xmldom" \| "msxml2.domdocument" \| "msxml2.domdocument.3.0" \| "msxml2.domdocument.6.0"` | Local state/value operations | Handled | [44](../../crates/crysirror-krkr/src/ole.rs#L44) |
| `name.to_ascii_lowercase().as_str()` | `"microsoft.xmlhttp" \| "msxml2.xmlhttp" \| "msxml2.xmlhttp.3.0" \| "msxml2.xmlhttp.6.0"` | Local state/value operations | Handled | [48](../../crates/crysirror-krkr/src/ole.rs#L48) |
| `name.to_ascii_lowercase().as_str()` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [51](../../crates/crysirror-krkr/src/ole.rs#L51) |

### ole.rs / regexp

```rust
fn regexp(rt: &mut Rt, h: H, n: &str, set: bool, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `rt.object_member(h, &key)` | `V::Void if n == "pattern"` | V::String, String::new | Handled | [582](../../crates/crysirror-krkr/src/ole.rs#L582) |
| `rt.object_member(h, &key)` | `V::Void` | V::Integer | Handled | [583](../../crates/crysirror-krkr/src/ole.rs#L583) |
| `rt.object_member(h, &key)` | `v` | Local state/value operations | Handled | [584](../../crates/crysirror-krkr/src/ole.rs#L584) |

### ole.rs / stream

```rust
fn stream(rt: &mut Rt, h: H, n: &str, set: bool, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under (n, set)=("savetofile", false)` | `!matches!(mode, 1 \| 2) \|\| (mode == 1 && (storage.save_exists(&path) \|\| storage.resolve(&path).is_some()))` | Local state/value operations | Unsupported: cannot create file | [431](../../crates/crysirror-krkr/src/ole.rs#L431) |

### ole/dom.rs / dispatch

```rust
fn dispatch(rt: &mut Rt, h: H, op: &str, set: bool, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"preservewhitespace"` | Local state/value operations | Handled | [566](../../crates/crysirror-krkr/src/ole/dom.rs#L566) |
| `op` | `"async" \| "validateonparse" \| "resolveexternals" if !flag` | Local state/value operations | Handled | [567](../../crates/crysirror-krkr/src/ole/dom.rs#L567) |
| `op` | `_` | Local state/value operations | Unsupported: unsupported DOM setting | [568](../../crates/crysirror-krkr/src/ole/dom.rs#L568) |
| `condition; under op="load" \| "loadxml"` | `op == "load"` | Failure::message | Handled | [579](../../crates/crysirror-krkr/src/ole/dom.rs#L579) |
| `condition; under op=_` | `matches!(op,"appendchild"\|"insertbefore") && doc.tree.is_none()` | Local state/value operations | Handled | [640](../../crates/crysirror-krkr/src/ole/dom.rs#L640) |
| `condition; under op=_` | `matches!(op,"appendchild"\|"insertbefore")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [640](../../crates/crysirror-krkr/src/ole/dom.rs#L640) |
| `op` | `"createelement" \| "createtextnode" \| "createcdatasection" \| "createcomment"` | structure::create | Handled | [573](../../crates/crysirror-krkr/src/ole/dom.rs#L573) |
| `op` | `"load" \| "loadxml"` | Failure::message, Tree::parse, V::Integer | Handled | [576](../../crates/crysirror-krkr/src/ole/dom.rs#L576) |
| `op` | `"async" \| "validateonparse" \| "resolveexternals"` | V::Integer | Handled | [615](../../crates/crysirror-krkr/src/ole/dom.rs#L615) |
| `op` | `"preservewhitespace"` | V::Integer | Handled | [616](../../crates/crysirror-krkr/src/ole/dom.rs#L616) |
| `op` | `"readystate"` | V::Integer | Handled | [617](../../crates/crysirror-krkr/src/ole/dom.rs#L617) |
| `op` | `"parseerror"` | V::Integer, V::String, V::Object | Handled | [622](../../crates/crysirror-krkr/src/ole/dom.rs#L622) |
| `op` | `_` | Arc::new, Tree::empty | Handled | [636](../../crates/crysirror-krkr/src/ole/dom.rs#L636) |

### ole/dom.rs / list

```rust
fn list(rt: &mut Rt, tree: Arc<Tree>, ids: Vec<usize>) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"reset"` | Local state/value operations | Handled | [478](../../crates/crysirror-krkr/src/ole/dom.rs#L478) |
| `op` | `"nextNode"` | usize::from | Handled | [482](../../crates/crysirror-krkr/src/ole/dom.rs#L482) |
| `op` | `"getNamedItem"` | Local state/value operations | Handled | [487](../../crates/crysirror-krkr/src/ole/dom.rs#L487) |
| `op` | `_` | usize::try_from | Handled | [491](../../crates/crysirror-krkr/src/ole/dom.rs#L491) |

### ole/dom.rs / member

```rust
fn member(rt: &mut Rt, tree: Arc<Tree>, id: usize, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under op="setattribute" \| "removeattribute"` | `op == "setattribute"` | Local state/value operations | Handled | [515](../../crates/crysirror-krkr/src/ole/dom.rs#L515) |
| `condition; under op="nextsibling" \| "previoussibling"` | `op == "nextsibling"` | Local state/value operations | Handled | [531](../../crates/crysirror-krkr/src/ole/dom.rs#L531) |
| `condition; under op="selectsinglenode" \| "selectnodes" \| "getelementsbytagname"` | `op == "selectsinglenode"` | Local state/value operations | Handled | [547](../../crates/crysirror-krkr/src/ole/dom.rs#L547) |
| `op` | `"clonenode"` | structure::copy | Handled | [504](../../crates/crysirror-krkr/src/ole/dom.rs#L504) |
| `op` | `"appendchild" \| "insertbefore" \| "replacechild" \| "removechild"` | structure::modify | Handled | [505](../../crates/crysirror-krkr/src/ole/dom.rs#L505) |
| `op` | `"nodename" \| "tagname"` | V::String | Handled | [506](../../crates/crysirror-krkr/src/ole/dom.rs#L506) |
| `op` | `"nodetype"` | V::Integer | Handled | [507](../../crates/crysirror-krkr/src/ole/dom.rs#L507) |
| `op` | `"nodevalue" if matches!(n.ty, 1 \| 9)` | Local state/value operations | Handled | [508](../../crates/crysirror-krkr/src/ole/dom.rs#L508) |
| `op` | `"nodevalue"` | V::String | Handled | [509](../../crates/crysirror-krkr/src/ole/dom.rs#L509) |
| `op` | `"text"` | V::String | Handled | [510](../../crates/crysirror-krkr/src/ole/dom.rs#L510) |
| `op` | `"xml"` | V::String | Handled | [511](../../crates/crysirror-krkr/src/ole/dom.rs#L511) |
| `op` | `"haschildnodes"` | V::Integer | Handled | [512](../../crates/crysirror-krkr/src/ole/dom.rs#L512) |
| `op` | `"setattribute" \| "removeattribute"` | edit::attribute | Handled | [513](../../crates/crysirror-krkr/src/ole/dom.rs#L513) |
| `op` | `"getattribute"` | V::String | Handled | [519](../../crates/crysirror-krkr/src/ole/dom.rs#L519) |
| `op` | `"attributes"` | Local state/value operations | Handled | [522](../../crates/crysirror-krkr/src/ole/dom.rs#L522) |
| `op` | `"childnodes"` | Local state/value operations | Handled | [523](../../crates/crysirror-krkr/src/ole/dom.rs#L523) |
| `op` | `"firstchild"` | Local state/value operations | Handled | [524](../../crates/crysirror-krkr/src/ole/dom.rs#L524) |
| `op` | `"lastchild"` | Local state/value operations | Handled | [525](../../crates/crysirror-krkr/src/ole/dom.rs#L525) |
| `op` | `"parentnode"` | Local state/value operations | Handled | [526](../../crates/crysirror-krkr/src/ole/dom.rs#L526) |
| `op` | `"nextsibling" \| "previoussibling"` | Local state/value operations | Handled | [527](../../crates/crysirror-krkr/src/ole/dom.rs#L527) |
| `op` | `"documentelement"` | Local state/value operations | Handled | [540](../../crates/crysirror-krkr/src/ole/dom.rs#L540) |
| `op` | `"selectsinglenode" \| "selectnodes" \| "getelementsbytagname"` | Local state/value operations | Handled | [545](../../crates/crysirror-krkr/src/ole/dom.rs#L545) |
| `op` | `_` | Local state/value operations | Unsupported: unknown DOM member | [553](../../crates/crysirror-krkr/src/ole/dom.rs#L553) |

### ole/dom.rs / Tree::query

```rust
fn query(&self, id: usize, op: &str, query: &str) -> Result<Vec<usize>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "getelementsbytagname"` | Local state/value operations | Handled | [258](../../crates/crysirror-krkr/src/ole/dom.rs#L258) |

### ole/dom/edit.rs / attribute

```rust
fn attribute(
    rt: &mut Rt,
    tree: &Arc<Tree>,
    id: usize,
    key: &str,
    value: Option<&str>,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `node.ty != 1 \|\| key.is_empty() \|\| key.len() > MAX_SOURCE \|\| key == "xmlns" \|\| key.starts_with("xmlns:") \|\| key .chars() .any(\|c\| c.is_whitespace() \|\| "<>/&=\"'".contains(c))` | Local state/value operations | Unsupported: invalid XML attribute | [95](../../crates/crysirror-krkr/src/ole/dom/edit.rs#L95) |

### ole/dom/edit.rs / replace

```rust
fn replace(
    rt: &mut Rt,
    old: &Arc<Tree>,
    range: Range<usize>,
    replacement: &str,
    keep: Option<usize>,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `id == 0 \|\| start < range.start \|\| Some(id) == keep` | Local state/value operations | Handled | [57](../../crates/crysirror-krkr/src/ole/dom/edit.rs#L57) |

### ole/dom/structure.rs / create

```rust
fn create(rt: &mut Rt, op: &str, text: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"createelement" if !text.is_empty() && !text .chars() .any(\|c\| c.is_whitespace() \|\| "<>/=\"'".contains(c))` | Local state/value operations | Handled | [69](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L69) |
| `op` | `"createtextnode"` | edit::escaped | Handled | [77](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L77) |
| `op` | `"createcdatasection" if !text.contains("]]>")` | Local state/value operations | Handled | [78](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L78) |
| `op` | `"createcomment" if !text.contains("--")` | Local state/value operations | Handled | [79](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L79) |
| `op` | `_` | Local state/value operations | Unsupported: invalid XML node | [80](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L80) |

### ole/dom/structure.rs / modify

```rust
fn modify(rt: &mut Rt, old: &Arc<Tree>, parent: usize, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "removechild"` | Local state/value operations | Handled | [136](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L136) |
| `op` | `"removechild"` | Local state/value operations | Handled | [142](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L142) |
| `op` | `"replacechild"` | Local state/value operations | Handled | [143](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L143) |
| `op` | `"insertbefore"` | Local state/value operations | Handled | [144](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L144) |
| `op` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [145](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L145) |
| `condition` | `op == "replacechild"` | Local state/value operations | Handled | [258](../../crates/crysirror-krkr/src/ole/dom/structure.rs#L258) |

### ole/text.rs / open

```rust
fn open(rt: &mut Rt, path: String, create: bool, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(mode, 1 \| 2 \| 8)` | Local state/value operations | Unsupported: invalid TextStream mode | [148](../../crates/crysirror-krkr/src/ole/text.rs#L148) |
| `condition` | `(mode != 1 \|\| !exists) && (storage.asset_collision(&path) \|\| crate::storage::overlay_path(&path) .map_err(\|e\| error(&e.to_string()))? .is_none())` | Local state/value operations | Unsupported: invalid TextStream destination | [160](../../crates/crysirror-krkr/src/ole/text.rs#L160) |
| `condition` | `exists && mode != 2` | Local state/value operations | Handled | [168](../../crates/crysirror-krkr/src/ole/text.rs#L168) |
| `condition` | `mode == 8` | Local state/value operations | Handled | [197](../../crates/crysirror-krkr/src/ole/text.rs#L197) |
| `condition` | `mode == 2 \|\| !exists` | crate::binary_stream::commit | Handled | [200](../../crates/crysirror-krkr/src/ole/text.rs#L200) |
| `condition` | `matches!(op, "Close" \| "finalize")` | Local state/value operations | Handled | [221](../../crates/crysirror-krkr/src/ole/text.rs#L221) |
| `condition` | `matches!(op, "Close" \| "finalize")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [221](../../crates/crysirror-krkr/src/ole/text.rs#L221) |
| `condition` | `op.starts_with("Write")` | Local state/value operations | Handled | [229](../../crates/crysirror-krkr/src/ole/text.rs#L229) |
| `name` | `"Line"` | Local state/value operations | Handled | [250](../../crates/crysirror-krkr/src/ole/text.rs#L250) |
| `name` | `"Column"` | Local state/value operations | Handled | [251](../../crates/crysirror-krkr/src/ole/text.rs#L251) |
| `name` | `_ if f.writable` | Local state/value operations | Unsupported: write-only TextStream | [252](../../crates/crysirror-krkr/src/ole/text.rs#L252) |
| `name` | `"AtEndOfLine"` | Local state/value operations | Handled | [253](../../crates/crysirror-krkr/src/ole/text.rs#L253) |
| `name` | `_` | Local state/value operations | Handled | [254](../../crates/crysirror-krkr/src/ole/text.rs#L254) |

### ole/text.rs / TextFile::read

```rust
fn read(&mut self, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"ReadAll"` | Local state/value operations | Handled | [39](../../crates/crysirror-krkr/src/ole/text.rs#L39) |
| `op` | `"ReadLine" \| "SkipLine"` | usize::from | Handled | [40](../../crates/crysirror-krkr/src/ole/text.rs#L40) |
| `op` | `_` | usize::try_from | Handled | [55](../../crates/crysirror-krkr/src/ole/text.rs#L55) |
| `condition` | `op.starts_with("Skip")` | Local state/value operations | Handled | [62](../../crates/crysirror-krkr/src/ole/text.rs#L62) |

### ole/text.rs / TextFile::write

```rust
fn write(&mut self, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"Write"` | Local state/value operations | Handled | [75](../../crates/crysirror-krkr/src/ole/text.rs#L75) |
| `op` | `"WriteLine"` | Local state/value operations | Handled | [76](../../crates/crysirror-krkr/src/ole/text.rs#L76) |
| `op` | `_` | String::new, usize::try_from | Handled | [83](../../crates/crysirror-krkr/src/ole/text.rs#L83) |

### piled_copy.rs / finish_copy

```rust
fn finish_copy(
    rt: &mut Rt,
    destination: ObjectHandle,
    source: ObjectHandle,
    values: [i64; 6],
    raw_image: bool,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!raw_image && rt.host().layer(source)?.kind == 1` | Local state/value operations | Handled | [98](../../crates/crysirror-krkr/src/piled_copy.rs#L98) |
| `condition` | `unproven_opaque_child && rt.host().layer(source)?.kind != 1` | Local state/value operations | Handled | [131](../../crates/crysirror-krkr/src/piled_copy.rs#L131) |

### piled_copy.rs / validate_visible_profile

```rust
fn validate_visible_profile(
    rt: &Rt,
    h: ObjectHandle,
    root: bool,
    visited: &mut BTreeSet<usize>,
    unproven_opaque_child: &mut bool,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind` | `2 \| 12 \| 17` | Local state/value operations | Empty handler: Original no-op status not established | [351](../../crates/crysirror-krkr/src/piled_copy.rs#L351) |
| `kind` | `1 if root` | Local state/value operations | Empty handler: Original no-op status not established | [352](../../crates/crysirror-krkr/src/piled_copy.rs#L352) |
| `kind` | `1` | Local state/value operations | Handled | [353](../../crates/crysirror-krkr/src/piled_copy.rs#L353) |
| `kind` | `0 if !root && (layer.blank \|\| !layer.has_image)` | Local state/value operations | Empty handler: Original no-op status not established | [358](../../crates/crysirror-krkr/src/piled_copy.rs#L358) |
| `kind` | `_` | Local state/value operations | Unsupported: Layer.piledCopy source type={kind} / normal-alpha, Photoshop screen or proven opaque source content | [359](../../crates/crysirror-krkr/src/piled_copy.rs#L359) |

### plugin_ports/packinone.rs / data_pack_storage_name

```rust
fn data_pack_storage_name(name: &str) -> String
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name .rsplit_once('.') .is_some_and(\|(_, extension)\| extension.eq_ignore_ascii_case("pbd"))` | Local state/value operations | Handled | [1268](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L1268) |

### plugin_ports/packinone.rs / walk_png

```rust
fn walk_png(bytes: &[u8], mut segment: impl FnMut(usize, &[u8], &[u8]) -> Option<()>) -> Option<usize>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind == b"IEND"` | Local state/value operations | Handled | [1260](../../crates/crysirror-krkr/src/plugin_ports/packinone.rs#L1260) |

### plugin_ports/scripts_ex.rs / clone_scripts_value

```rust
fn clone_scripts_value(
    runtime: &mut Runtime<KrkrHost>,
    value: &Variant,
    cloned: &mut BTreeMap<ObjectHandle, ObjectHandle>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(runtime.object_member(source, "clone"), Variant::Void) && let Ok(result) = runtime.call_object_method(source, "clone", Vec::new())` | Local state/value operations | Handled | [662](../../crates/crysirror-krkr/src/plugin_ports/scripts_ex.rs#L662) |

### plugin_ports/win32_dialog.rs / message_box

```rust
fn message_box(
    rt: &mut Runtime<KrkrHost>,
    _this_obj: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind & 0xF` | `0` | Local state/value operations | Handled | [445](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L445) |
| `kind & 0xF` | `1` | Local state/value operations | Handled | [446](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L446) |
| `kind & 0xF` | `2` | Local state/value operations | Handled | [447](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L447) |
| `kind & 0xF` | `3` | Local state/value operations | Handled | [448](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L448) |
| `kind & 0xF` | `4` | Local state/value operations | Handled | [449](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L449) |
| `kind & 0xF` | `5` | Local state/value operations | Handled | [450](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L450) |
| `kind & 0xF` | `6` | Local state/value operations | Handled | [451](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L451) |
| `kind & 0xF` | `other` | crate::natives::unsupported | Unsupported: {M} button set {other} / Win32 message box button sets 0..=6 | [452](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L452) |
| `condition` | `kind & 0x4000 != 0` | crate::natives::unsupported | Unsupported: {M} MB_HELP / a dialog help callback | [459](../../crates/crysirror-krkr/src/plugin_ports/win32_dialog.rs#L459) |

### plugin_ports/window_ex.rs / menu_item_property_get

```rust
fn menu_item_property_get(
    runtime: &mut Runtime<KrkrHost>,
    this_obj: Option<ObjectHandle>,
    name: &'static str,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"rightJustify"` | Variant::Integer, i64::from | Handled | [1574](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1574) |
| `name` | `_` | Variant::Integer | Handled | [1578](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1578) |

### plugin_ports/window_ex.rs / menu_item_property_set

```rust
fn menu_item_property_set(
    runtime: &mut Runtime<KrkrHost>,
    this_obj: Option<ObjectHandle>,
    name: &'static str,
    value: Variant,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"rightJustify"` | Local state/value operations | Handled | [1600](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1600) |
| `name` | `_` | Variant::Integer, TjsError::runtime, Variant::Object, crate::menus::set_bitmap | Handled | [1609](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1609) |

### plugin_ports/window_ex.rs / window_nc_hit_test

```rust
fn window_nc_hit_test(
    _runtime: &mut Runtime<KrkrHost>,
    _this_obj: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `code!=0` | Local state/value operations | Handled | [1411](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1411) |

### plugin_ports/window_ex.rs / window_property_get

```rust
fn window_property_get(
    runtime: &mut Runtime<KrkrHost>,
    this_obj: Option<ObjectHandle>,
    name: &'static str,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"maximizeBox" \| "minimizeBox" \| "maximized" \| "minimized"` | Variant::Integer | Handled | [1499](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1499) |
| `name` | `"disableResize" \| "disableMove" \| "enableNCMouseEvent"` | Variant::Integer, i64::from | Handled | [1502](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1502) |
| `name` | `"exSystemMenu"` | Local state/value operations | Handled | [1508](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1508) |
| `name` | `_` | Local state/value operations | Handled | [1512](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1512) |

### plugin_ports/window_ex.rs / window_property_set

```rust
fn window_property_set(
    runtime: &mut Runtime<KrkrHost>,
    this_obj: Option<ObjectHandle>,
    name: &'static str,
    value: Variant,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name; under name="maximizeBox" \| "minimizeBox" \| "maximized" \| "minimized"` | `"maximizeBox"` | Local state/value operations | Handled | [1537](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1537) |
| `name; under name="maximizeBox" \| "minimizeBox" \| "maximized" \| "minimized"` | `"minimizeBox"` | Local state/value operations | Handled | [1538](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1538) |
| `name; under name="maximizeBox" \| "minimizeBox" \| "maximized" \| "minimized"` | `"maximized"` | Local state/value operations | Handled | [1539](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1539) |
| `name; under name="maximizeBox" \| "minimizeBox" \| "maximized" \| "minimized"` | `_` | Local state/value operations | Handled | [1540](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1540) |
| `name` | `"disableResize" \| "disableMove" \| "enableNCMouseEvent"` | Local state/value operations | Handled | [1527](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1527) |
| `name` | `"maximizeBox" \| "minimizeBox" \| "maximized" \| "minimized"` | Local state/value operations | Handled | [1534](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1534) |
| `name` | `"exSystemMenu"` | Local state/value operations | Handled | [1547](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1547) |
| `name` | `_` | Local state/value operations | Empty handler: Original no-op status not established | [1555](../../crates/crysirror-krkr/src/plugin_ports/window_ex.rs#L1555) |

### plugins.rs / canonical

```rust
fn canonical(name: &str) -> Result<String>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.is_empty() \|\| name.len() > 128 \|\| name.contains('\0')` | TjsError::runtime | Unsupported: invalid native plugin name | [16](../../crates/crysirror-krkr/src/plugins.rs#L16) |

### plugins.rs / install

```rust
fn install(rt: &mut Rt, plugins: crysirror_tjs2::runtime::ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!(name.as_str(), "motionplayer.dll" \| "motionplayer_nod3d.dll" \| "emoteplayer.dll")` | crate::motion_plugin::install | Handled | [224](../../crates/crysirror-krkr/src/plugins.rs#L224) |

### pointer.rs / apply

```rust
fn apply(rt: &mut Rt, target: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Variant::Integer(v) = rt.object_member(ObjectHandle(id), "__cursor") && v != 0` | Local state/value operations | Handled | [292](../../crates/crysirror-krkr/src/pointer.rs#L292) |

### pointer.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `key` | `1` | Local state/value operations | Handled | [179](../../crates/crysirror-krkr/src/pointer.rs#L179) |
| `key` | `2` | Local state/value operations | Handled | [180](../../crates/crysirror-krkr/src/pointer.rs#L180) |
| `key` | `437..=479` | Local state/value operations | Handled | [181](../../crates/crysirror-krkr/src/pointer.rs#L181) |
| `key` | `_` | Local state/value operations | Handled | [182](../../crates/crysirror-krkr/src/pointer.rs#L182) |

### protect_plugin.rs / construct

```rust
fn construct(rt: &mut Rt, h: ObjectHandle, a: Vec<Variant>) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind.is_empty() \|\| !kind.chars().all(\|c\| c.is_ascii_lowercase()) \|\| kind == "file"` | Local state/value operations | Unsupported: CompoundStorageMedia: invalid media type | [479](../../crates/crysirror-krkr/src/protect_plugin.rs#L479) |

### psd_plugin.rs / PsdIndex::lookup

```rust
fn lookup(&self, name: &str) -> Option<usize>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(rest) = name.strip_prefix("id/")` | self.ids.get | Handled | [100](../../crates/crysirror-krkr/src/psd_plugin.rs#L100) |

### record_plugins.rs / open_wmv

```rust
fn open_wmv(rt: &mut Rt, t: Option<ObjectHandle>, args: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `crate::storage::overlay_path(&name).map_err(err)?.is_none() \|\| rt.host().storage()?.asset_collision(&name) \|\| rt.host().record.wmv.len() >= 4` | Variant::Integer | Handled | [503](../../crates/crysirror-krkr/src/record_plugins.rs#L503) |

### resource_rw.rs / language

```rust
fn language(v: &V, sub: bool) -> Result<u16>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `(sub, n)` | `(_, "NEUTRAL")` | Local state/value operations | Handled | [69](../../crates/crysirror-krkr/src/resource_rw.rs#L69) |
| `(sub, n)` | `( true, "DEFAULT" \| "JAPANESE_JAPAN" \| "CHINESE_TRADITIONAL" \| "ENGLISH_US" \| "KOREAN" \| "GERMAN" \| "FRENCH", )` | Local state/value operations | Handled | [70](../../crates/crysirror-krkr/src/resource_rw.rs#L70) |
| `(sub, n)` | `(true, "SYS_DEFAULT" \| "CHINESE_SIMPLIFIED" \| "ENGLISH_UK")` | Local state/value operations | Handled | [80](../../crates/crysirror-krkr/src/resource_rw.rs#L80) |
| `(sub, n)` | `(true, "CHINESE_HONGKONG")` | Local state/value operations | Handled | [81](../../crates/crysirror-krkr/src/resource_rw.rs#L81) |
| `(sub, n)` | `(true, "CHINESE_SINGAPORE")` | Local state/value operations | Handled | [82](../../crates/crysirror-krkr/src/resource_rw.rs#L82) |
| `(sub, n)` | `(true, "CHINESE_MACAU")` | Local state/value operations | Handled | [83](../../crates/crysirror-krkr/src/resource_rw.rs#L83) |
| `(sub, n)` | `(false, "JAPANESE")` | Local state/value operations | Handled | [84](../../crates/crysirror-krkr/src/resource_rw.rs#L84) |
| `(sub, n)` | `(false, "CHINESE")` | Local state/value operations | Handled | [85](../../crates/crysirror-krkr/src/resource_rw.rs#L85) |
| `(sub, n)` | `(false, "ENGLISH")` | Local state/value operations | Handled | [86](../../crates/crysirror-krkr/src/resource_rw.rs#L86) |
| `(sub, n)` | `(false, "KOREAN")` | Local state/value operations | Handled | [87](../../crates/crysirror-krkr/src/resource_rw.rs#L87) |
| `(sub, n)` | `(false, "GERMAN")` | Local state/value operations | Handled | [88](../../crates/crysirror-krkr/src/resource_rw.rs#L88) |
| `(sub, n)` | `(false, "FRENCH")` | Local state/value operations | Handled | [89](../../crates/crysirror-krkr/src/resource_rw.rs#L89) |
| `(sub, n)` | `(false, "RUSSIAN")` | Local state/value operations | Handled | [90](../../crates/crysirror-krkr/src/resource_rw.rs#L90) |
| `(sub, n)` | `(false, "INVARIANT")` | Local state/value operations | Handled | [91](../../crates/crysirror-krkr/src/resource_rw.rs#L91) |
| `(sub, n)` | `_` | Local state/value operations | Unsupported: unknown language name | [92](../../crates/crysirror-krkr/src/resource_rw.rs#L92) |

### resource_rw.rs / method

```rust
fn method(rt: &mut Rt, t: Option<H>, a: Vec<V>, op: &str, writer: bool) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "open"` | Local state/value operations | Handled | [138](../../crates/crysirror-krkr/src/resource_rw.rs#L138) |
| `condition` | `op == "setLang"` | V::Integer | Handled | [146](../../crates/crysirror-krkr/src/resource_rw.rs#L146) |
| `condition` | `op == "close" \|\| op == "finalize"` | PeData::parse, crate::binary_stream::commit | Handled | [156](../../crates/crysirror-krkr/src/resource_rw.rs#L156) |
| `condition` | `writer && op == "close" && a.first().is_none_or(V::is_truthy) && let Some(d) = &file.open && d.dirty` | PeData::parse, crate::binary_stream::commit | Handled | [157](../../crates/crysirror-krkr/src/resource_rw.rs#L157) |
| `condition` | `op == "isExistentResource"` | V::Integer | Handled | [179](../../crates/crysirror-krkr/src/resource_rw.rs#L179) |
| `condition` | `matches!(op, "enumTypes" \| "enumNames" \| "enumLangs")` | Vec::new, Key::Id, V::Object | Handled | [189](../../crates/crysirror-krkr/src/resource_rw.rs#L189) |
| `condition` | `matches!(op, "enumTypes" \| "enumNames" \| "enumLangs")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [189](../../crates/crysirror-krkr/src/resource_rw.rs#L189) |
| `condition` | `op == "enumTypes"` | Local state/value operations | Handled | [190](../../crates/crysirror-krkr/src/resource_rw.rs#L190) |
| `condition` | `op == "enumLangs"` | Local state/value operations | Handled | [195](../../crates/crysirror-krkr/src/resource_rw.rs#L195) |
| `op` | `"enumTypes"` | Local state/value operations | Handled | [208](../../crates/crysirror-krkr/src/resource_rw.rs#L208) |
| `op` | `"enumNames"` | Local state/value operations | Handled | [209](../../crates/crysirror-krkr/src/resource_rw.rs#L209) |
| `op` | `_` | Key::Id | Handled | [210](../../crates/crysirror-krkr/src/resource_rw.rs#L210) |
| `op` | `"clear"` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [228](../../crates/crysirror-krkr/src/resource_rw.rs#L228) |
| `op` | `"writeFromText"` | Local state/value operations | Handled | [229](../../crates/crysirror-krkr/src/resource_rw.rs#L229) |
| `op` | `"writeFromOctet"` | Local state/value operations | Handled | [240](../../crates/crysirror-krkr/src/resource_rw.rs#L240) |
| `op` | `"writeFromFile"` | Local state/value operations | Handled | [246](../../crates/crysirror-krkr/src/resource_rw.rs#L246) |
| `op` | `_` | Local state/value operations | Unsupported: unknown writer operation | [247](../../crates/crysirror-krkr/src/resource_rw.rs#L247) |
| `condition` | `op == "isExistentResource"` | V::Integer | Handled | [303](../../crates/crysirror-krkr/src/resource_rw.rs#L303) |
| `op` | `"readToOctet"` | V::Octet | Handled | [310](../../crates/crysirror-krkr/src/resource_rw.rs#L310) |
| `op` | `"readToText"` | std::str::from_utf8, u16::from_le_bytes, String::from_utf16, V::String | Handled | [311](../../crates/crysirror-krkr/src/resource_rw.rs#L311) |
| `op` | `"readToFile"` | crate::binary_stream::commit, V::Integer | Handled | [326](../../crates/crysirror-krkr/src/resource_rw.rs#L326) |
| `op` | `_` | Local state/value operations | Unsupported: unknown reader operation | [332](../../crates/crysirror-krkr/src/resource_rw.rs#L332) |

### resource_rw/metadata.rs / icon_op

```rust
fn icon_op(rt: &mut Rt, h: H, a: &[V], op: &str, group: bool) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op; under op=_` | `"getID"` | V::Integer | Handled | [66](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L66) |
| `op; under op=_` | `"setID"` | V::Integer | Handled | [67](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L67) |
| `op; under op=_` | `"getHotSpot"` | V::Object | Handled | [68](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L68) |
| `op; under op=_` | `"setHotSpot"` | V::Integer | Handled | [77](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L77) |
| `op; under op=_` | `"getImage"` | V::Octet | Handled | [85](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L85) |
| `op; under op=_` | `"setImage"` | V::Integer | Handled | [86](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L86) |
| `op; under op=_` | `_` | Local state/value operations | Unsupported: unknown icon operation | [95](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L95) |
| `op` | `"fromOctet"` | IconDirectory::parse, V::Integer | Handled | [36](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L36) |
| `op` | `"toOctet"` | V::Octet | Handled | [43](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L43) |
| `op` | `"fromIcon"` | V::Integer | Handled | [44](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L44) |
| `op` | `"toIcon"` | Local state/value operations | Handled | [53](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L53) |
| `op` | `_` | V::Integer, V::Object, V::Octet | Handled | [62](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L62) |

### resource_rw/metadata.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key == "count"` | Local state/value operations | Handled | [226](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L226) |
| `condition` | `key == "count"` | Local state/value operations | Unsupported: read-only icon count | [233](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L233) |

### resource_rw/metadata.rs / version_op

```rust
fn version_op(rt: &mut Rt, h: H, a: &[V], op: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "fromOctet"` | VersionInfo::parse, V::Integer | Handled | [102](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L102) |
| `condition` | `op == "getLangList"` | V::Object, V::Integer | Handled | [109](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L109) |
| `condition` | `op == "toOctet"` | Local state/value operations | Handled | [120](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L120) |
| `op` | `"toOctet"` | V::Octet | Handled | [128](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L128) |
| `op` | `"changeInfo"` | Local state/value operations | Handled | [129](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L129) |
| `op` | `"changeString"` | Local state/value operations | Handled | [133](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L133) |
| `op` | `"addLang"` | Local state/value operations | Handled | [138](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L138) |
| `op` | `"removeLang"` | Local state/value operations | Handled | [139](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L139) |
| `op` | `"copyLang"` | Local state/value operations | Handled | [140](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L140) |
| `op` | `_` | Local state/value operations | Unsupported: unknown version operation | [141](../../crates/crysirror-krkr/src/resource_rw/metadata.rs#L141) |

### richtext_plugin.rs / appearance_call

```rust
fn appearance_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "clone"` | Local state/value operations | Handled | [525](../../crates/crysirror-krkr/src/richtext_plugin.rs#L525) |
| `op` | `"addFill"` | Local state/value operations | Handled | [531](../../crates/crysirror-krkr/src/richtext_plugin.rs#L531) |
| `op` | `"addStroke"` | Local state/value operations | Handled | [532](../../crates/crysirror-krkr/src/richtext_plugin.rs#L532) |
| `op` | `"addShadow"` | Local state/value operations | Handled | [533](../../crates/crysirror-krkr/src/richtext_plugin.rs#L533) |
| `op` | `"setColor"` | Local state/value operations | Handled | [534](../../crates/crysirror-krkr/src/richtext_plugin.rs#L534) |
| `op` | `"addColor"` | Local state/value operations | Handled | [535](../../crates/crysirror-krkr/src/richtext_plugin.rs#L535) |
| `op` | `"setOutline"` | Local state/value operations | Handled | [536](../../crates/crysirror-krkr/src/richtext_plugin.rs#L536) |
| `op` | `"addOutline"` | Local state/value operations | Handled | [537](../../crates/crysirror-krkr/src/richtext_plugin.rs#L537) |
| `op` | `"setShadow"` | Local state/value operations | Handled | [538](../../crates/crysirror-krkr/src/richtext_plugin.rs#L538) |
| `op` | `_` | Local state/value operations | Handled | [539](../../crates/crysirror-krkr/src/richtext_plugin.rs#L539) |

### richtext_plugin.rs / atlas_call

```rust
fn atlas_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op; under op="addLayout" \| "addParagraphLayout" \| "addStyledLayout"` | `"addLayout"` | Local state/value operations | Handled | [821](../../crates/crysirror-krkr/src/richtext_plugin.rs#L821) |
| `op; under op="addLayout" \| "addParagraphLayout" \| "addStyledLayout"` | `"addParagraphLayout"` | Local state/value operations | Handled | [826](../../crates/crysirror-krkr/src/richtext_plugin.rs#L826) |
| `op; under op="addLayout" \| "addParagraphLayout" \| "addStyledLayout"` | `_` | Local state/value operations | Handled | [832](../../crates/crysirror-krkr/src/richtext_plugin.rs#L832) |
| `op` | `"clear"` | Local state/value operations | Handled | [812](../../crates/crysirror-krkr/src/richtext_plugin.rs#L812) |
| `op` | `"addLayout" \| "addParagraphLayout" \| "addStyledLayout"` | std::mem::take | Handled | [816](../../crates/crysirror-krkr/src/richtext_plugin.rs#L816) |
| `op` | `"commit"` | Local state/value operations | Handled | [841](../../crates/crysirror-krkr/src/richtext_plugin.rs#L841) |
| `op` | `_` | TjsError::bad_param_count, HAlign::from_i64, VAlign::from_i64 | Handled | [858](../../crates/crysirror-krkr/src/richtext_plugin.rs#L858) |

### richtext_plugin.rs / call

```rust
fn call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind` | `"RichText.Style"` | Local state/value operations | Handled | [497](../../crates/crysirror-krkr/src/richtext_plugin.rs#L497) |
| `kind` | `"RichText.Appearance"` | Local state/value operations | Handled | [498](../../crates/crysirror-krkr/src/richtext_plugin.rs#L498) |
| `kind` | `"RichText.Layout"` | Local state/value operations | Handled | [499](../../crates/crysirror-krkr/src/richtext_plugin.rs#L499) |
| `kind` | `"RichText.ParagraphLayout"` | Local state/value operations | Handled | [500](../../crates/crysirror-krkr/src/richtext_plugin.rs#L500) |
| `kind` | `"RichText.StyledLayout"` | Local state/value operations | Handled | [501](../../crates/crysirror-krkr/src/richtext_plugin.rs#L501) |
| `kind` | `"RichText.TextureAtlas"` | Local state/value operations | Handled | [502](../../crates/crysirror-krkr/src/richtext_plugin.rs#L502) |
| `kind` | `_` | Local state/value operations | Handled | [503](../../crates/crysirror-krkr/src/richtext_plugin.rs#L503) |

### richtext_plugin.rs / constructor

```rust
fn constructor(rt: &mut Rt, class: &'static Class, make: fn(&mut Rt, &[V]) -> Result<Obj>) -> H
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `class.name == "RichText.TextureAtlas"` | Local state/value operations | Handled | [1278](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1278) |

### richtext_plugin.rs / copy_rects

```rust
fn copy_rects(rt: &mut Rt, rects: &[CopyRect]) -> V
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `r.kind != 0` | V::Integer | Handled | [797](../../crates/crysirror-krkr/src/richtext_plugin.rs#L797) |

### richtext_plugin.rs / layer_method

```rust
fn layer_method(rt: &mut Rt, t: Option<H>, a: Vec<V>, op: &'static str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"drawTextEx"` | render::draw_layout | Handled | [685](../../crates/crysirror-krkr/src/richtext_plugin.rs#L685) |
| `op` | `"drawParagraph"` | HAlign::from_i64, VAlign::from_i64, Paragraph::default, render::draw_paragraph | Handled | [695](../../crates/crysirror-krkr/src/richtext_plugin.rs#L695) |
| `op` | `"drawStyledText"` | TjsError::bad_param_count, HAlign::from_i64, VAlign::from_i64, StyledLayout::default, Callbacks::default | Handled | [707](../../crates/crysirror-krkr/src/richtext_plugin.rs#L707) |
| `op` | `"drawTextLayout"` | render::draw_layout | Handled | [729](../../crates/crysirror-krkr/src/richtext_plugin.rs#L729) |
| `op` | `"drawParagraphLayout"` | HAlign::from_i64, VAlign::from_i64, render::draw_paragraph | Handled | [737](../../crates/crysirror-krkr/src/richtext_plugin.rs#L737) |
| `op` | `"drawStyledLayout"` | render::draw_styled | Handled | [747](../../crates/crysirror-krkr/src/richtext_plugin.rs#L747) |
| `op` | `"drawRectEx"` | Local state/value operations | Handled | [754](../../crates/crysirror-krkr/src/richtext_plugin.rs#L754) |
| `op` | `"clearCache"` | Local state/value operations | Handled | [764](../../crates/crysirror-krkr/src/richtext_plugin.rs#L764) |
| `op` | `_` | Local state/value operations | Handled | [768](../../crates/crysirror-krkr/src/richtext_plugin.rs#L768) |

### richtext_plugin.rs / layout_call

```rust
fn layout_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "clone"` | Local state/value operations | Handled | [546](../../crates/crysirror-krkr/src/richtext_plugin.rs#L546) |

### richtext_plugin.rs / paragraph_call

```rust
fn paragraph_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"layout"` | Local state/value operations | Handled | [558](../../crates/crysirror-krkr/src/richtext_plugin.rs#L558) |
| `op` | `"getLineInfo"` | usize::try_from, V::Integer | Handled | [568](../../crates/crysirror-krkr/src/richtext_plugin.rs#L568) |
| `op` | `_` | Local state/value operations | Handled | [581](../../crates/crysirror-krkr/src/richtext_plugin.rs#L581) |

### richtext_plugin.rs / render_call

```rust
fn render_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op; under op="setDefault" \| "setFont" \| "setStyle" \| "setOption"` | `"setDefault"` | Local state/value operations | Handled | [1002](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1002) |
| `op; under op="setDefault" \| "setFont" \| "setStyle" \| "setOption"` | `"setFont"` | Local state/value operations | Handled | [1026](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1026) |
| `op; under op="setDefault" \| "setFont" \| "setStyle" \| "setOption"` | `"setStyle"` | Local state/value operations | Handled | [1038](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1038) |
| `op; under op="setDefault" \| "setFont" \| "setStyle" \| "setOption"` | `_` | Local state/value operations | Handled | [1046](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1046) |
| `op` | `"setRenderSize"` | Local state/value operations | Handled | [988](../../crates/crysirror-krkr/src/richtext_plugin.rs#L988) |
| `op` | `"setDefault" \| "setFont" \| "setStyle" \| "setOption"` | std::mem::take | Handled | [993](../../crates/crysirror-krkr/src/richtext_plugin.rs#L993) |
| `op` | `"resetFont"` | Local state/value operations | Handled | [1074](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1074) |
| `op` | `"resetStyle"` | Local state/value operations | Handled | [1075](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1075) |
| `op` | `"clear"` | Local state/value operations | Handled | [1076](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1076) |
| `op` | `"render"` | V::Integer | Handled | [1077](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1077) |
| `op` | `"newline"` | Local state/value operations | Handled | [1084](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1084) |
| `op` | `"done"` | std::mem::take | Handled | [1085](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1085) |
| `op` | `"drawToLayer"` | TjsError::bad_param_count, GlyphRenderer::default, render::draw_styled | Handled | [1101](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1101) |
| `op` | `"getCharacters"` | Local state/value operations | Handled | [1111](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1111) |
| `op` | `"getKeyWaits"` | Local state/value operations | Handled | [1120](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1120) |
| `op` | `"getResolvedTimings"` | Local state/value operations | Handled | [1124](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1124) |
| `op` | `"calcShowCount"` | V::Integer | Handled | [1128](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1128) |
| `op` | `"calcLineOffset"` | Local state/value operations | Handled | [1132](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1132) |
| `op` | `"getLinkNames"` | V::String | Handled | [1136](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1136) |
| `op` | `"getLinkRects"` | usize::try_from | Handled | [1140](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1140) |
| `op` | `"getLinkCharacters"` | usize::try_from | Handled | [1150](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1150) |
| `op` | `"isLinkContains"` | Local state/value operations | Handled | [1161](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1161) |
| `op` | `_` | V::Integer | Handled | [1165](../../crates/crysirror-krkr/src/richtext_plugin.rs#L1165) |

### richtext_plugin.rs / style_call

```rust
fn style_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"setFonts"` | Local state/value operations | Handled | [509](../../crates/crysirror-krkr/src/richtext_plugin.rs#L509) |
| `op` | `"setLocale"` | Local state/value operations | Handled | [514](../../crates/crysirror-krkr/src/richtext_plugin.rs#L514) |
| `op` | `_` | Local state/value operations | Handled | [519](../../crates/crysirror-krkr/src/richtext_plugin.rs#L519) |

### richtext_plugin.rs / styled_call

```rust
fn styled_call(rt: &mut Rt, h: H, op: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"layout"` | TjsError::bad_param_count, HAlign::from_i64, VAlign::from_i64, std::mem::take, Callbacks::default | Handled | [597](../../crates/crysirror-krkr/src/richtext_plugin.rs#L597) |
| `op` | `"resolveAllTimings"` | Local state/value operations | Handled | [613](../../crates/crysirror-krkr/src/richtext_plugin.rs#L613) |
| `op` | `"calcShowCount"` | V::Integer | Handled | [619](../../crates/crysirror-krkr/src/richtext_plugin.rs#L619) |
| `op` | `"getKeyWaits"` | Local state/value operations | Handled | [623](../../crates/crysirror-krkr/src/richtext_plugin.rs#L623) |
| `op` | `_` | Local state/value operations | Handled | [627](../../crates/crysirror-krkr/src/richtext_plugin.rs#L627) |

### script_plugins.rs / install_missing

```rust
fn install_missing(rt: &mut Rt, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `o.is_array() && name == "count"` | Local state/value operations | Handled | [268](../../crates/crysirror-krkr/src/script_plugins.rs#L268) |

### script_plugins.rs / sq_value

```rust
fn sq_value(rt: &mut Rt, v: Value) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under v=Value::Object(map)` | `map.len() == 1 && let Some(id) = map.get("$function").and_then(Value::as_u64)` | Local state/value operations | Handled | [135](../../crates/crysirror-krkr/src/script_plugins.rs#L135) |

### script_plugins.rs / squirrel

```rust
fn squirrel(rt: &mut Rt) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.starts_with("load")` | Local state/value operations | Handled | [210](../../crates/crysirror-krkr/src/script_plugins.rs#L210) |
| `condition` | `name == "callSQ"` | Callable::Global | Handled | [221](../../crates/crysirror-krkr/src/script_plugins.rs#L221) |

### script_plugins/bindings.rs / argument

```rust
fn argument(rt: &mut Rt, v: &V, depth: u32, left: &mut usize) -> Result<Argument<'static>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(id) = state.sq_functions.get(&h.0)` | Argument::Closure | Handled | [66](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L66) |

### script_plugins/bindings.rs / install

```rust
fn install(rt: &mut Rt, scripts: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "start"` | Local state/value operations | Handled | [206](../../crates/crysirror-krkr/src/script_plugins/bindings.rs#L206) |

### script_plugins/exports.rs / dispatch

```rust
fn dispatch(rt: &mut Rt, ticket: u64, a: &[JsValue]) -> Result<JsValue>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "valid"` | JsValue::from | Handled | [182](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L182) |
| `condition; under op.as_str()="call" \| "new"` | `op == "new"` | Local state/value operations | Handled | [252](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L252) |
| `condition; under op.as_str()="call" \| "new"` | `matches!( &value, V::Object(_) \| V::Closure(Closure { this_obj: None, .. }) ) && let Some(o) = a[1].as_object() && let Some(bound) = rt .host() .scripts .exports .original(&o) .and_then(\|v\| v.object_handle())` | V::Closure, Closure::new | Handled | [255](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L255) |
| `condition; under op.as_str()="set" \| "override"` | `op == "override"` | Local state/value operations | Handled | [297](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L297) |
| `op.as_str()` | `"members"` | Vec::with_capacity, JsValue::from_json, Value::Array | Handled | [193](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L193) |
| `op.as_str()` | `"bind"` | JsValue::undefined | Handled | [211](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L211) |
| `op.as_str()` | `"invoke"` | V::Closure, Closure::new | Handled | [223](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L223) |
| `op.as_str()` | `"call" \| "new"` | V::Closure, Closure::new | Handled | [244](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L244) |
| `op.as_str()` | `"get"` | V::Closure, Closure::new | Handled | [272](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L272) |
| `op.as_str()` | `"set" \| "override"` | JsValue::from | Handled | [289](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L289) |
| `op.as_str()` | `"delete"` | JsValue::from | Handled | [304](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L304) |
| `op.as_str()` | `"has"` | JsValue::from | Handled | [305](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L305) |
| `op.as_str()` | `"keys"` | Value::Array, JsValue::from_json | Handled | [312](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L312) |
| `op.as_str()` | `_` | Local state/value operations | Unsupported: unknown TJS dispatch | [320](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L320) |

### script_plugins/exports.rs / export

```rust
fn export(rt: &mut Rt, v: &V) -> Result<JsValue>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `kind == 1` | Local state/value operations | Handled | [133](../../crates/crysirror-krkr/src/script_plugins/exports.rs#L133) |

### script_plugins/sq_data.rs / install

```rust
fn install(rt: &mut Rt, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key.is_empty() \|\| matches!( key.as_str(), "__host" \| "suspend" \| "wait" \| "notify" \| "Object" \| "getroottable" )` | Local state/value operations | Unsupported: reserved Squirrel binding | [74](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L74) |
| `condition` | `op == "registerSQ"` | Callable::Source, V::String | Handled | [84](../../crates/crysirror-krkr/src/script_plugins/sq_data.rs#L84) |

### script_plugins/threads.rs / fork

```rust
fn fork(rt: &mut Rt, source: &str, a: &[V]) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"getCurrentTick"` | Local state/value operations | Handled | [205](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L205) |
| `name` | `"getStatus"` | V::Integer | Handled | [206](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L206) |
| `name` | `"getExitCode"` | Local state/value operations | Handled | [220](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L220) |
| `name` | `_` | Local state/value operations | Handled | [221](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L221) |
| `condition` | `name == "wait"` | Local state/value operations | Handled | [223](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L223) |
| `condition` | `name == "exit"` | V::Integer | Handled | [232](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L232) |
| `name` | `"stop"` | Local state/value operations | Handled | [245](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L245) |
| `name` | `"run"` | Local state/value operations | Handled | [246](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L246) |
| `name` | `"cancelWait"` | Local state/value operations | Handled | [247](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L247) |
| `name` | `"wait"` | Local state/value operations | Handled | [248](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L248) |
| `name` | `_` | Local state/value operations | Handled | [255](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L255) |

### script_plugins/threads.rs / Job::wait

```rust
fn wait(&mut self, args: &[Value], live: &[i64]) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(key) = v.get("__krkr_object").and_then(Value::as_i64)` | self.objects.push | Handled | [57](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L57) |

### script_plugins/threads.rs / State::drain_notifications

```rust
fn drain_notifications(&mut self, exclude: Option<i64>) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(key) = event["key"].as_i64()` | self.notify_object | Handled | [117](../../crates/crysirror-krkr/src/script_plugins/threads.rs#L117) |

### sound.rs / drive

```rust
fn drive(rt: &mut Rt, h: &mut dyn HostServices, client: ClientId) -> anyhow::Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under op=Op::Play(object) \| Op::Replace(object)` | `matches!(op, Op::Replace(_))` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [832](../../crates/crysirror-krkr/src/sound.rs#L832) |

### sound.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `b.opening && !matches!(name, "status" \| "volume" \| "volume2" \| "pan" \| "paused" \| "looping" \| "labels")` | Local state/value operations | Unsupported: WaveSoundBuffer.{name} while an open from a native callback is preparing / synchronous audio metadata inside non-resumable callbacks | [475](../../crates/crysirror-krkr/src/sound.rs#L475) |
| `condition` | `matches!(name, "status" \| "volume" \| "volume2" \| "pan" \| "paused" \| "looping" \| "labels")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [475](../../crates/crysirror-krkr/src/sound.rs#L475) |
| `name` | `"status"` | Variant::String | Handled | [482](../../crates/crysirror-krkr/src/sound.rs#L482) |
| `name` | `"volume"` | Variant::Integer | Handled | [483](../../crates/crysirror-krkr/src/sound.rs#L483) |
| `name` | `"volume2"` | Variant::Integer | Handled | [484](../../crates/crysirror-krkr/src/sound.rs#L484) |
| `name` | `"pan"` | Variant::Integer | Handled | [485](../../crates/crysirror-krkr/src/sound.rs#L485) |
| `name` | `"paused"` | Variant::Integer | Handled | [486](../../crates/crysirror-krkr/src/sound.rs#L486) |
| `name` | `"looping"` | Variant::Integer | Handled | [487](../../crates/crysirror-krkr/src/sound.rs#L487) |
| `name` | `"samplePosition"` | Variant::Integer | Handled | [488](../../crates/crysirror-krkr/src/sound.rs#L488) |
| `name` | `"position"` | Variant::Integer | Handled | [489](../../crates/crysirror-krkr/src/sound.rs#L489) |
| `name` | `"totalSamples"` | Variant::Integer | Handled | [494](../../crates/crysirror-krkr/src/sound.rs#L494) |
| `name` | `"totalTime"` | Variant::Integer | Handled | [497](../../crates/crysirror-krkr/src/sound.rs#L497) |
| `name` | `"frequency"` | Variant::Integer | Handled | [500](../../crates/crysirror-krkr/src/sound.rs#L500) |
| `name` | `"labels"` | Variant::Integer, Variant::Object | Handled | [504](../../crates/crysirror-krkr/src/sound.rs#L504) |
| `name` | `_` | Local state/value operations | Handled | [513](../../crates/crysirror-krkr/src/sound.rs#L513) |
| `condition; under name="volume" \| "volume2"` | `name == "volume"` | Local state/value operations | Handled | [521](../../crates/crysirror-krkr/src/sound.rs#L521) |
| `condition; under name="position" \| "samplePosition"` | `name == "position"` | Local state/value operations | Handled | [577](../../crates/crysirror-krkr/src/sound.rs#L577) |
| `name` | `"volume" \| "volume2"` | Local state/value operations | Handled | [519](../../crates/crysirror-krkr/src/sound.rs#L519) |
| `name` | `"pan"` | Local state/value operations | Handled | [536](../../crates/crysirror-krkr/src/sound.rs#L536) |
| `name` | `"paused"` | Local state/value operations | Handled | [549](../../crates/crysirror-krkr/src/sound.rs#L549) |
| `name` | `"looping"` | Local state/value operations | Handled | [562](../../crates/crysirror-krkr/src/sound.rs#L562) |
| `name` | `"position" \| "samplePosition"` | u64::try_from | Handled | [575](../../crates/crysirror-krkr/src/sound.rs#L575) |
| `name` | `"frequency"` | Local state/value operations | Handled | [593](../../crates/crysirror-krkr/src/sound.rs#L593) |
| `name` | `_` | Local state/value operations | Unsupported: read-only sound property | [603](../../crates/crysirror-krkr/src/sound.rs#L603) |

### sound.rs / observations

```rust
fn observations(
    rt: &mut Rt,
    h: &mut dyn HostServices,
    client: ClientId,
) -> anyhow::Result<Vec<(usize, &'static str)>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `b.status == "play" && !b.opening && b.multitrack.is_none() && crate::wf_plugins::chain(rt, ObjectHandle(id))? != b.filtered` | Op::Replace | Handled | [950](../../crates/crysirror-krkr/src/sound.rs#L950) |

### sound.rs / Sounds::invalidate

```rust
fn invalidate(&mut self, object: usize) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!(op, Op::Release(id) if *id == object)` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [134](../../crates/crysirror-krkr/src/sound.rs#L134) |

### sqlite_plugin.rs / construct

```rust
fn construct(rt: &mut Rt, t: Option<H>, a: Vec<V>) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"lastInsertRowId"` | V::Integer | Handled | [383](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L383) |
| `name` | `"errorCode"` | V::Integer | Handled | [384](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L384) |
| `name` | `_` | V::String | Handled | [385](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L385) |
| `condition` | `!name.starts_with("exec")` | Local state/value operations | Handled | [394](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L394) |

### sqlite_plugin.rs / construct_statement

```rust
fn construct_statement(rt: &mut Rt, t: Option<H>, a: Vec<V>) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"sql"` | V::String | Handled | [495](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L495) |
| `name` | `"count"` | V::Integer | Handled | [496](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L496) |
| `name` | `_` | V::Integer | Handled | [497](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L497) |
| `condition; under name="exec" \| "step" / result?=Err(rc)` | `name == "exec"` | Local state/value operations | Handled | [556](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L556) |
| `condition; under name="exec" \| "step"` | `name == "exec"` | Local state/value operations | Handled | [569](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L569) |
| `condition; under name=_` | `name == "get" && a.is_empty()` | V::Object | Handled | [577](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L577) |
| `name; under name=_` | `"isNull"` | V::Integer, i64::from | Handled | [584](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L584) |
| `name; under name=_` | `"getName"` | V::String | Handled | [585](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L585) |
| `name; under name=_` | `"getType"` | V::Integer | Handled | [586](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L586) |
| `name; under name=_` | `_ if matches!(v, V::Void)` | Local state/value operations | Handled | [593](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L593) |
| `name; under name=_` | `_` | Local state/value operations | Handled | [594](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L594) |
| `name` | `"close"` | Local state/value operations | Handled | [514](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L514) |
| `name` | `"open"` | V::Integer | Handled | [518](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L518) |
| `name` | `"reset"` | V::Integer | Handled | [528](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L528) |
| `name` | `"bindAt"` | V::Integer | Handled | [532](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L532) |
| `name` | `"bind"` | V::Integer | Handled | [536](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L536) |
| `name` | `"exec" \| "step"` | V::Integer, i64::from | Handled | [547](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L547) |
| `name` | `_` | V::Object, V::Integer, i64::from, V::String | Handled | [575](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L575) |

### sqlite_plugin.rs / Statement::bind

```rust
fn bind(&mut self, rt: &Rt, arg: Option<&V>) -> i64
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.bind_at(&v, Some(&V::String(key))) != 0` | Local state/value operations | Handled | [151](../../crates/crysirror-krkr/src/sqlite_plugin.rs#L151) |

### sqlite_plugin/worker.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name == "selectResult"` | Local state/value operations | Handled | [229](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L229) |
| `condition` | `name == "abort"` | Local state/value operations | Handled | [245](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L245) |

### sqlite_plugin/worker.rs / Workers::invalidate

```rust
fn invalidate(&mut self, id: usize) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key == id \|\| j.owner.0 == id` | Local state/value operations | Handled | [41](../../crates/crysirror-krkr/src/sqlite_plugin/worker.rs#L41) |

### storage.rs / Storage::full_uri

```rust
fn full_uri(&self, name: &str) -> Result<String>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.as_bytes().get(1) == Some(&b':')` | self.media.as_ref, self.root.is_empty | Partial: drive-relative native paths unsupported | [274](../../crates/crysirror-krkr/src/storage.rs#L274) |
| `condition` | `name.starts_with("file://./")` | Local state/value operations | Handled | [302](../../crates/crysirror-krkr/src/storage.rs#L302) |

### storage_plugins.rs / install_save_struct

```rust
fn install_save_struct(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `class_name == "Scripts" && method == "saveStruct2"` | Local state/value operations | Handled | [75](../../crates/crysirror-krkr/src/storage_plugins.rs#L75) |

### storage_plugins.rs / install_temporaries

```rust
fn install_temporaries(rt: &mut Rt, storages: crysirror_tjs2::runtime::ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!(0..=MAX as i64).contains(&n) \|\| !storage.save_exists(&name)` | Variant::Integer | Handled | [312](../../crates/crysirror-krkr/src/storage_plugins.rs#L312) |

### storage_plugins/expression.rs / Writer::value

```rust
fn value(&mut self, rt: &Rt, value: &Variant, depth: usize) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.flags & HIDDEN == 0 && is_hidden_member(rt, h, &key)` | Local state/value operations | Handled | [78](../../crates/crysirror-krkr/src/storage_plugins/expression.rs#L78) |

### storage_plugins/fstat.rs / install

```rust
fn install(rt: &mut Rt, storages: ObjectHandle) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "resetFileAttributes"` | Local state/value operations | Handled | [130](../../crates/crysirror-krkr/src/storage_plugins/fstat.rs#L130) |

### text_render_plugin.rs / install

```rust
fn install(rt: &mut Rt) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"fontScale"` | Local state/value operations | Handled | [360](../../crates/crysirror-krkr/src/text_render_plugin.rs#L360) |
| `name` | `"timeScale"` | Local state/value operations | Handled | [361](../../crates/crysirror-krkr/src/text_render_plugin.rs#L361) |
| `name` | `_` | Variant::Integer | Handled | [362](../../crates/crysirror-krkr/src/text_render_plugin.rs#L362) |
| `name` | `"fontScale"` | markup::finite | Handled | [370](../../crates/crysirror-krkr/src/text_render_plugin.rs#L370) |
| `name` | `"timeScale"` | markup::finite | Handled | [371](../../crates/crysirror-krkr/src/text_render_plugin.rs#L371) |
| `name` | `_` | Local state/value operations | Handled | [372](../../crates/crysirror-krkr/src/text_render_plugin.rs#L372) |

### text_render_plugin.rs / output

```rust
fn output(rt: &mut Rt, t: Option<ObjectHandle>, name: &str) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"renderText"` | Local state/value operations | Handled | [190](../../crates/crysirror-krkr/src/text_render_plugin.rs#L190) |
| `name` | `"renderCount"` | Variant::Integer | Handled | [191](../../crates/crysirror-krkr/src/text_render_plugin.rs#L191) |
| `name` | `"renderLines"` | Variant::Integer | Handled | [192](../../crates/crysirror-krkr/src/text_render_plugin.rs#L192) |
| `name` | `"renderDelay"` | Local state/value operations | Handled | [193](../../crates/crysirror-krkr/src/text_render_plugin.rs#L193) |
| `name` | `"renderOver"` | Variant::Integer | Handled | [194](../../crates/crysirror-krkr/src/text_render_plugin.rs#L194) |
| `name` | `"renderLeft"` | Local state/value operations | Handled | [195](../../crates/crysirror-krkr/src/text_render_plugin.rs#L195) |
| `name` | `"renderRight"` | Local state/value operations | Handled | [196](../../crates/crysirror-krkr/src/text_render_plugin.rs#L196) |
| `name` | `"renderTop"` | Local state/value operations | Handled | [197](../../crates/crysirror-krkr/src/text_render_plugin.rs#L197) |
| `name` | `"renderBottom"` | Local state/value operations | Handled | [198](../../crates/crysirror-krkr/src/text_render_plugin.rs#L198) |
| `name` | `"maxScrollOffset"` | Local state/value operations | Handled | [199](../../crates/crysirror-krkr/src/text_render_plugin.rs#L199) |
| `name` | `_` | Variant::Integer | Handled | [200](../../crates/crysirror-krkr/src/text_render_plugin.rs#L200) |

### tft_save.rs / glyph

```rust
fn glyph(rt: &mut Rt, t: Option<H>, a: Vec<V>, name: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name != "setGlyphInfo" && !cell.coverage.is_empty()` | crate::psbfile_plugin::defer_rgba | Handled | [202](../../crates/crysirror-krkr/src/tft_save.rs#L202) |
| `condition` | `name == "renderGlyph"` | V::Integer | Handled | [210](../../crates/crysirror-krkr/src/tft_save.rs#L210) |

### transitions.rs / begin

```rust
fn begin(rt: &mut Rt, t: Option<ObjectHandle>, args: Vec<Variant>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(name.as_str(), "crossfade" \| "universal" \| "scroll") && !kaicho && !glitch && !zoom && !scanline` | Local state/value operations | Unsupported: transition {name} / an engine transition implementation | [71](../../crates/crysirror-krkr/src/transitions.rs#L71) |
| `condition` | `name == "universal"` | TjsError::runtime | Handled | [166](../../crates/crysirror-krkr/src/transitions.rs#L166) |
| `condition` | `kaicho \|\| zoom \|\| scanline \|\| name == "scroll"` | Local state/value operations | Handled | [198](../../crates/crysirror-krkr/src/transitions.rs#L198) |

### transitions.rs / exchange_tree

```rust
fn exchange_tree(rt:&mut Rt,a:ObjectHandle,b:ObjectHandle,keep:bool) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `id==a.0` | Local state/value operations | Handled | [469](../../crates/crysirror-krkr/src/transitions.rs#L469) |
| `condition` | `id==b.0` | Local state/value operations | Handled | [469](../../crates/crysirror-krkr/src/transitions.rs#L469) |
| `condition` | `next[&replaced].0==Some(id)` | Local state/value operations | Handled | [507](../../crates/crysirror-krkr/src/transitions.rs#L507) |
| `condition` | `next[&child].0==Some(id)` | Local state/value operations | Handled | [507](../../crates/crysirror-krkr/src/transitions.rs#L507) |
| `condition` | `next[&child].0==Some(id)&&!children.contains(&child)` | Local state/value operations | Handled | [510](../../crates/crysirror-krkr/src/transitions.rs#L510) |

### transitions.rs / scanline_program

```rust
fn scanline_program(
    rt: &mut Rt,
    name: &str,
    options: ObjectHandle,
    dest: ObjectHandle,
    with_children: bool,
) -> Result<crysirror_scene::layer::ScanlineProgram>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `layer.kind; under name="wave"` | `2` | Local state/value operations | Handled | [343](../../crates/crysirror-krkr/src/transitions.rs#L343) |
| `layer.kind; under name="wave"` | `12` | Local state/value operations | Handled | [344](../../crates/crysirror-krkr/src/transitions.rs#L344) |
| `layer.kind; under name="wave"` | `_` | Local state/value operations | Handled | [345](../../crates/crysirror-krkr/src/transitions.rs#L345) |
| `name` | `"wave"` | Local state/value operations | Handled | [336](../../crates/crysirror-krkr/src/transitions.rs#L336) |
| `name` | `"mosaic"` | Local state/value operations | Handled | [348](../../crates/crysirror-krkr/src/transitions.rs#L348) |
| `name` | `"turn"` | Local state/value operations | Handled | [349](../../crates/crysirror-krkr/src/transitions.rs#L349) |
| `name` | `"rotatezoom" \| "rotatevanish"` | Local state/value operations | Handled | [350](../../crates/crysirror-krkr/src/transitions.rs#L350) |
| `name` | `"rotateswap"` | Local state/value operations | Handled | [362](../../crates/crysirror-krkr/src/transitions.rs#L362) |
| `name` | `"ripple"` | Local state/value operations | Handled | [363](../../crates/crysirror-krkr/src/transitions.rs#L363) |
| `name` | `"scanline"` | Local state/value operations | Handled | [370](../../crates/crysirror-krkr/src/transitions.rs#L370) |
| `name` | `"rgbfade"` | Local state/value operations | Handled | [371](../../crates/crysirror-krkr/src/transitions.rs#L371) |
| `name` | `"spin"` | Local state/value operations | Handled | [378](../../crates/crysirror-krkr/src/transitions.rs#L378) |
| `name` | `_` | Local state/value operations | Handled | [379](../../crates/crysirror-krkr/src/transitions.rs#L379) |

### transitions.rs / scanline_provider

```rust
fn scanline_provider(rt: &Rt, name: &str) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"wave" \| "mosaic" \| "turn" \| "rotatezoom" \| "rotatevanish" \| "rotateswap" \| "ripple"` | Local state/value operations | Handled | [299](../../crates/crysirror-krkr/src/transitions.rs#L299) |
| `name` | `"scanline" \| "rgbfade" \| "spin"` | Local state/value operations | Handled | [300](../../crates/crysirror-krkr/src/transitions.rs#L300) |
| `name` | `_` | Local state/value operations | Return only: Boolean/optional result interpreted by the caller | [301](../../crates/crysirror-krkr/src/transitions.rs#L301) |

### varfile_plugin.rs / parts

```rust
fn parts(name: &str) -> Result<Vec<&str>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `name.len() > 4096 \|\| name.contains('\0') \|\| !is_uri(name)` | Local state/value operations | Unsupported: invalid URI | [21](../../crates/crysirror-krkr/src/varfile_plugin.rs#L21) |

### varfile_plugin.rs / request

```rust
fn request(rt: &mut Rt, request: StorageRequest) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under request.action=StorageAction::ReadBinary` | `!matches!(request.mode.as_str(), "" \| "b")` | Local state/value operations | Unsupported: offset/read stream modes are not mapped | [121](../../crates/crysirror-krkr/src/varfile_plugin.rs#L121) |
| `condition; under request.action=StorageAction::WriteBinary(bytes)` | `!matches!(request.mode.as_str(), "" \| "b")` | Local state/value operations | Unsupported: offset/append stream modes are not mapped | [136](../../crates/crysirror-krkr/src/varfile_plugin.rs#L136) |

### video.rs / drive

```rust
fn drive(rt: &mut Rt, host: &mut dyn HostServices, client: ClientId) -> anyhow::Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `host.media_request(client, MediaRequest::Stop { id: media }); under request=Request::Stop(id)` | `Ok(_) \| Err(crysirror_core::Error::NotFound)` | Local state/value operations | Empty handler: Original no-op status not established | [690](../../crates/crysirror-krkr/src/video.rs#L690) |
| `host.media_request(client, MediaRequest::Stop { id: media }); under request=Request::Stop(id)` | `Err(e) if e.to_string().contains("media handle not found")` | Local state/value operations | Empty handler: Original no-op status not established | [691](../../crates/crysirror-krkr/src/video.rs#L691) |
| `host.media_request(client, MediaRequest::Stop { id: media }); under request=Request::Stop(id)` | `Err(e)` | Local state/value operations | Unsupported: Unconditional rejection | [692](../../crates/crysirror-krkr/src/video.rs#L692) |

### video.rs / present

```rust
fn present(rt: &mut Rt, h: ObjectHandle) -> anyhow::Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `mode == 1` | Local state/value operations | Handled | [549](../../crates/crysirror-krkr/src/video.rs#L549) |

### visual_plugins/clip.rs / call

```rust
fn call(rt: &mut Rt, h: H, a: Vec<V>, op: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "setSeed"` | V::Integer | Handled | [60](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L60) |
| `condition; under op="load" \| "loadOctet"` | `op == "load"` | V::String, V::Integer | Handled | [76](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L76) |
| `op` | `"clearData"` | V::String, String::new | Handled | [69](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L69) |
| `op` | `"load" \| "loadOctet"` | V::String, V::Integer, Document::parse, Box::new | Handled | [74](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L74) |
| `op` | `_` | Local state/value operations | Handled | [101](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L101) |
| `condition` | `matches!( op, "setPixels" \| "addLayer" \| "deleteLayer" \| "dropThumbnail" \| "resizeCanvas" )` | Change::Pixels, crate::province_ex::pixels, Change::Delete, Change::DropThumbnail, Change::Resize | Handled | [110](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L110) |
| `condition` | `matches!( op, "setPixels" \| "addLayer" \| "deleteLayer" \| "dropThumbnail" \| "resizeCanvas" )` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [110](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L110) |
| `op` | `"setPixels"` | Change::Pixels, crate::province_ex::pixels | Handled | [121](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L121) |
| `op` | `"addLayer"` | crate::province_ex::pixels | Handled | [125](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L125) |
| `op` | `"deleteLayer"` | Change::Delete | Handled | [135](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L135) |
| `op` | `"dropThumbnail"` | Change::DropThumbnail | Handled | [136](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L136) |
| `op` | `_` | Change::Resize | Handled | [137](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L137) |
| `condition` | `op == "save"` | crysirror_image::encode_png_pixels, Box::new, crate::binary_stream::commit, V::Integer | Handled | [178](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L178) |
| `condition` | `op == "setCanvasPreview"` | crate::province_ex::pixels, V::Integer | Handled | [200](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L200) |
| `condition` | `op == "setLayerAttr"` | i64::from, V::Integer | Partial: unsupported or excessive CLIP edits | [210](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L210) |
| `condition` | `k == "name"` | Local state/value operations | Handled | [229](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L229) |
| `condition` | `op == "getRoots"` | Local state/value operations | Handled | [254](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L254) |
| `condition` | `op == "getPreviewPNG"` | Local state/value operations | Handled | [257](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L257) |
| `condition` | `op == "getLayerIndexById"` | V::Integer | Handled | [260](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L260) |
| `condition` | `matches!( op, "getLayerData" \| "getLayerDataRaw" \| "getLayerDataMask" \| "getLayerRegion" \| "getBlend" )` | i32::try_from, u8::try_from, String::new, Box::new, crate::psbfile_plugin::defer_rgba | Handled | [270](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L270) |
| `condition` | `matches!( op, "getLayerData" \| "getLayerDataRaw" \| "getLayerDataMask" \| "getLayerRegion" \| "getBlend" )` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [270](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L270) |
| `op` | `"getLayerDataRaw"` | Local state/value operations | Handled | [278](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L278) |
| `op` | `"getLayerDataMask"` | Local state/value operations | Handled | [279](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L279) |
| `op` | `_` | Local state/value operations | Handled | [280](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L280) |
| `condition` | `op == "getLayerRegion"` | i32::try_from, u8::try_from | Handled | [282](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L282) |
| `condition` | `op == "getBlend"` | String::new | Handled | [290](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L290) |
| `op` | `"getLayerName"` | V::String | Handled | [336](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L336) |
| `op` | `"getChildren"` | Local state/value operations | Handled | [337](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L337) |
| `op` | `"getLayerAttribute"` | V::Integer | Handled | [338](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L338) |
| `op` | `"getLayerInfo"` | V::String, V::Integer | Handled | [360](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L360) |
| `op` | `_` | Local state/value operations | Unsupported: unsupported CLIP operation | [400](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L400) |

### visual_plugins/clip.rs / list

```rust
fn list(rt: &Rt, uri: &str) -> Result<Vec<String>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `key == "id/"` | Local state/value operations | Handled | [657](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L657) |

### visual_plugins/clip.rs / lookup

```rust
fn lookup(d: &Document, key: &str) -> Option<usize>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `dir == "id"` | Local state/value operations | Handled | [626](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L626) |

### visual_plugins/clip.rs / request

```rust
fn request(rt: &mut Rt, req: StorageRequest) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!(req.action, StorageAction::ReadBinary) \|\| !matches!(req.mode.as_str(), "" \| "b")` | Local state/value operations | Unsupported: CLIP supports binary reads only | [677](../../crates/crysirror-krkr/src/visual_plugins/clip.rs#L677) |

### visual_plugins/efk.rs / control

```rust
fn control(rt: &mut Rt, h: H, a: &[V], op: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `"setCoord"` | Local state/value operations | Handled | [332](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L332) |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `"setZoom"` | Local state/value operations | Handled | [333](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L333) |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `"setRotate"` | Local state/value operations | Handled | [334](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L334) |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `"setRenderMatrix"` | Local state/value operations | Handled | [335](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L335) |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `"setRenderScale"` | Local state/value operations | Handled | [336](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L336) |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `"setSpeed"` | Local state/value operations | Handled | [337](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L337) |
| `op; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `_` | Local state/value operations | Handled | [338](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L338) |
| `condition; under op="setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | `op == "setAngleRad"` | Local state/value operations | Handled | [342](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L342) |
| `op; under op="getCoord" \| "getZoom" \| "getRotate" \| "getRenderMatrix"` | `"getCoord"` | Local state/value operations | Handled | [353](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L353) |
| `op; under op="getCoord" \| "getZoom" \| "getRotate" \| "getRenderMatrix"` | `"getZoom"` | Local state/value operations | Handled | [354](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L354) |
| `op; under op="getCoord" \| "getZoom" \| "getRotate" \| "getRenderMatrix"` | `"getRotate"` | Local state/value operations | Handled | [355](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L355) |
| `op; under op="getCoord" \| "getZoom" \| "getRotate" \| "getRenderMatrix"` | `_` | Local state/value operations | Handled | [356](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L356) |
| `op; under op="getAngleDeg" \| "getAngleRad" \| "getRenderScale" \| "getSpeed"` | `"getSpeed"` | Local state/value operations | Handled | [379](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L379) |
| `op; under op="getAngleDeg" \| "getAngleRad" \| "getRenderScale" \| "getSpeed"` | `"getRenderScale"` | Local state/value operations | Handled | [380](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L380) |
| `op; under op="getAngleDeg" \| "getAngleRad" \| "getRenderScale" \| "getSpeed"` | `_` | Local state/value operations | Handled | [381](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L381) |
| `condition; under op="getAngleDeg" \| "getAngleRad" \| "getRenderScale" \| "getSpeed"` | `op == "getAngleRad"` | Local state/value operations | Handled | [384](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L384) |
| `condition; under op=_` | `op == "render"` | Local state/value operations | Handled | [392](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L392) |
| `condition; under op=_` | `op == "progress"` | Local state/value operations | Handled | [395](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L395) |
| `op; under op=_` | `"stopRoot"` | Local state/value operations | Handled | [404](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L404) |
| `op; under op=_` | `"progress"` | Local state/value operations | Handled | [405](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L405) |
| `op; under op=_` | `"setTargetLocation"` | Local state/value operations | Handled | [415](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L415) |
| `op; under op=_` | `"setRandomSeed"` | Local state/value operations | Handled | [419](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L419) |
| `op; under op=_` | `"setDynamicInput"` | Local state/value operations | Handled | [420](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L420) |
| `op; under op=_` | `"getDynamicInput"` | V::Real | Handled | [421](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L421) |
| `op; under op=_` | `"sendTrigger"` | Local state/value operations | Handled | [422](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L422) |
| `op; under op=_` | `_` | Local state/value operations | Unsupported: unsupported effect method | [423](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L423) |
| `op` | `"load"` | Local state/value operations | Handled | [288](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L288) |
| `op` | `"clear"` | Local state/value operations | Handled | [289](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L289) |
| `op` | `"loadEffect"` | V::Object | Handled | [293](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L293) |
| `op` | `"play" \| "moveToFrame"` | Default::default | Handled | [308](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L308) |
| `op` | `"stop"` | Local state/value operations | Handled | [328](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L328) |
| `op` | `"setCoord" \| "setZoom" \| "setRotate" \| "setRenderMatrix" \| "setRenderScale" \| "setAngleDeg" \| "setAngleRad" \| "setSpeed"` | V::Real | Handled | [329](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L329) |
| `op` | `"getCoord" \| "getZoom" \| "getRotate" \| "getRenderMatrix"` | Local state/value operations | Handled | [351](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L351) |
| `op` | `"getAngleDeg" \| "getAngleRad" \| "getRenderScale" \| "getSpeed"` | V::Real | Handled | [374](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L374) |
| `op` | `_` | V::Real | Partial: unsupported effect method | [390](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L390) |

### visual_plugins/efk.rs / setup

```rust
fn setup(rt: &mut Rt, h: H, a: &[V]) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `op == "update"` | Local state/value operations | Handled | [446](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L446) |
| `op` | `"beginUpdate" if !d.updating` | Local state/value operations | Handled | [453](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L453) |
| `op` | `"endUpdate" if d.updating` | Local state/value operations | Handled | [457](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L457) |
| `op` | `"update" if !d.updating` | Local state/value operations | Handled | [462](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L462) |
| `op` | `"stopAll"` | Local state/value operations | Handled | [466](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L466) |
| `op` | `"setCapacity" if !d.updating && d.manager.handles().is_empty()` | Device::new | Handled | [467](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L467) |
| `op` | `_` | Local state/value operations | Unsupported: invalid device update sequence | [475](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L475) |

### visual_plugins/efk.rs / Effects::stop

```rust
fn stop(&mut self, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some((dev, id)) = self.playing.remove(&h.0) && let Some(d) = self.devices.get_mut(&dev)` | Local state/value operations | Handled | [57](../../crates/crysirror-krkr/src/visual_plugins/efk.rs#L57) |

### visual_plugins/live.rs / call

```rust
fn call(rt: &mut Rt, h: H, a: &[V], name: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"clear"` | Local state/value operations | Handled | [595](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L595) |
| `name` | `"load"` | Files::open, Player::load | Handled | [599](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L599) |
| `name` | `"setExpression" \| "fixExpression"` | Local state/value operations | Handled | [610](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L610) |
| `name` | `"startMotion"` | Local state/value operations | Handled | [611](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L611) |
| `name` | `"loadModel"` | Local state/value operations | Handled | [612](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L612) |
| `name` | `"clone"` | Local state/value operations | Handled | [613](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L613) |
| `name` | `"render"` | MeshSnapshot::new, crate::gles::mesh | Handled | [629](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L629) |
| `name` | `_` | Local state/value operations | Handled | [647](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L647) |
| `name` | `"canSync" \| "isPlaying" \| "isMosaicModel"` | V::Integer | Handled | [651](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L651) |
| `name` | `n if n.ends_with("Count")` | V::Integer | Handled | [652](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L652) |
| `name` | `_` | Local state/value operations | Unsupported: no Live2D model | [653](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L653) |
| `condition; under name="addLipSyncId" \| "addEyeBlinkId"` | `name == "addLipSyncId"` | Local state/value operations | Handled | [822](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L822) |
| `name; under name="setBlinkingMode" \| "setBlinkingSettings" \| "setBlinkingInterval"` | `"setBlinkingMode"` | Local state/value operations | Handled | [846](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L846) |
| `name; under name="setBlinkingMode" \| "setBlinkingSettings" \| "setBlinkingInterval"` | `"setBlinkingInterval"` | Local state/value operations | Handled | [847](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L847) |
| `name; under name="setBlinkingMode" \| "setBlinkingSettings" \| "setBlinkingInterval"` | `_` | Local state/value operations | Handled | [848](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L848) |
| `name` | `"isMosaicModel"` | V::Integer, i64::from | Handled | [658](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L658) |
| `name` | `"setMosaicParam"` | Local state/value operations | Handled | [659](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L659) |
| `name` | `"setScale"` | Local state/value operations | Handled | [667](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L667) |
| `name` | `"getScale"` | V::Real | Handled | [671](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L671) |
| `name` | `"setMatrix"` | Local state/value operations | Handled | [672](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L672) |
| `name` | `"getExpressionCount"` | V::Integer | Handled | [678](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L678) |
| `name` | `"getExpressionName"` | V::String | Handled | [679](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L679) |
| `name` | `"getExpression"` | V::String | Handled | [682](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L682) |
| `name` | `"getMotionGroupCount"` | V::Integer | Handled | [683](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L683) |
| `name` | `"getMotionGroupName"` | V::String | Handled | [684](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L684) |
| `name` | `"getMotionCount"` | V::Integer | Handled | [685](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L685) |
| `name` | `"getMotionName"` | V::String | Handled | [695](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L695) |
| `name` | `"getMotionType"` | V::Integer | Handled | [699](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L699) |
| `name` | `"setMotionType"` | Local state/value operations | Handled | [700](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L700) |
| `name` | `"stopMotion"` | String::new | Handled | [707](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L707) |
| `name` | `"getCurrentMotions"` | V::String, V::Integer | Handled | [720](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L720) |
| `name` | `"isPlaying"` | V::Integer | Handled | [734](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L734) |
| `name` | `"getParameterCount"` | V::Integer | Handled | [742](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L742) |
| `name` | `"getPartCount"` | V::Integer | Handled | [743](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L743) |
| `name` | `"getParameterInfo" \| "getPartInfo"` | V::Real | Handled | [744](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L744) |
| `name` | `"getParameterValue"` | V::Real | Handled | [770](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L770) |
| `name` | `"getPartValue"` | V::Real | Handled | [771](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L771) |
| `name` | `"setParameterType"` | Local state/value operations | Handled | [772](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L772) |
| `name` | `"setDiffParameterValue"` | Local state/value operations | Handled | [782](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L782) |
| `name` | `"setParameterValue"` | Local state/value operations | Handled | [787](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L787) |
| `name` | `"setPartValue"` | Local state/value operations | Handled | [795](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L795) |
| `name` | `"progress"` | Local state/value operations | Handled | [803](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L803) |
| `name` | `"canSync"` | V::Integer | Handled | [807](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L807) |
| `name` | `"sync"` | Local state/value operations | Handled | [808](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L808) |
| `name` | `"setVoiceValue"` | Local state/value operations | Handled | [812](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L812) |
| `name` | `"setVoiceWeight"` | Local state/value operations | Handled | [816](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L816) |
| `name` | `"addLipSyncId" \| "addEyeBlinkId"` | EyeBlink::new | Handled | [820](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L820) |
| `name` | `"setBlinkingMode" \| "setBlinkingSettings" \| "setBlinkingInterval"` | EyeBlink::new | Handled | [840](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L840) |
| `name` | `"getEventCount"` | V::Integer | Handled | [856](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L856) |
| `name` | `"getEventName"` | V::String | Handled | [857](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L857) |
| `name` | `_` | Local state/value operations | Unsupported: unsupported Live2D operation | [858](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L858) |

### visual_plugins/live.rs / Player::start

```rust
fn start(&mut self, group: String, key: &str, options: Options) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `options.loop_flag >= 0 && let Kind::Curves(c) = &mut motion.kind` | Local state/value operations | Handled | [213](../../crates/crysirror-krkr/src/visual_plugins/live.rs#L213) |

### visual_plugins/livliv.rs / call

```rust
fn call(rt: &mut Rt, h: H, a: &[V], op: &str) -> Result<V>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op` | `"available"` | V::Integer | Handled | [390](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L390) |
| `op` | `"load"` | Files::open_root, Box::new, Arc::new, OnceLock::new, LivLiv::start | Handled | [391](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L391) |
| `op` | `"clear"` | V::String, String::new | Handled | [426](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L426) |
| `op` | `"clone"` | LivLiv::start | Handled | [432](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L432) |
| `op` | `"setMatrix"` | Local state/value operations | Handled | [455](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L455) |
| `op` | `"fit"` | TjsError::bad_param_count | Handled | [460](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L460) |
| `op` | `"render"` | V::Integer, crate::gpu_canvas::drawing, crate::gles::active, DrawList::default, Vec::new | Handled | [470](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L470) |
| `op` | `_` | Local state/value operations | Handled | [522](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L522) |
| `condition` | `matches!(op, "progress" \| "resetPhysics" \| "prepare" \| "restoreTextures")` | Local state/value operations | Handled | [526](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L526) |
| `condition` | `matches!(op, "progress" \| "resetPhysics" \| "prepare" \| "restoreTextures")` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [526](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L526) |
| `op` | `"getFrame"` | Local state/value operations | Handled | [531](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L531) |
| `op` | `"setMove"` | Local state/value operations | Handled | [535](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L535) |
| `op` | `"progress"` | Local state/value operations | Handled | [540](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L540) |
| `op` | `"prepare"` | Local state/value operations | Handled | [547](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L547) |
| `op` | `"restoreTextures"` | Local state/value operations | Empty handler: Original no-op status not established | [551](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L551) |
| `op` | `"resetPhysics"` | Local state/value operations | Handled | [552](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L552) |
| `op` | `"setParameter"` | Local state/value operations | Handled | [553](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L553) |
| `op` | `"getParameter"` | V::Real | Handled | [554](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L554) |
| `op` | `"getShownParameter"` | V::Real | Handled | [555](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L555) |
| `op` | `"setTuning"` | V::Integer | Handled | [556](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L556) |
| `op` | `"getTuning"` | V::Real | Handled | [560](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L560) |
| `op` | `"setExpression"` | String::new, V::Integer | Handled | [566](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L566) |
| `op` | `"act"` | V::Integer | Handled | [573](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L573) |
| `op` | `"blink"` | Local state/value operations | Handled | [577](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L577) |
| `op` | `"setToggle"` | V::Integer | Handled | [578](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L578) |
| `op` | `"setLayerVisible"` | Local state/value operations | Handled | [582](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L582) |
| `op` | `"setMouth"` | Local state/value operations | Handled | [590](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L590) |
| `op` | `"lookAt"` | Local state/value operations | Handled | [594](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L594) |
| `op` | `"lookAway"` | Local state/value operations | Handled | [595](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L595) |
| `op` | `"pointer"` | Local state/value operations | Handled | [596](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L596) |
| `op` | `"poke"` | V::Integer | Handled | [602](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L602) |
| `op` | `"touch"` | V::Integer | Handled | [610](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L610) |
| `op` | `"hitTest"` | Local state/value operations | Handled | [620](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L620) |
| `op` | `"getAnchor"` | V::Real | Handled | [624](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L624) |
| `op` | `_` | Local state/value operations | Unsupported: unknown LivLiv operation | [635](../../crates/crysirror-krkr/src/visual_plugins/livliv.rs#L635) |

### visual_plugins/three.rs / collect

```rust
fn collect(
    rt: &Rt,
    h: H,
    chain: &mut Vec<Transform>,
    scene: &mut Scene,
    materials: &mut Vec<Material>,
    remaining: &mut usize,
) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind.as_str(); under kind.as_str()="Mesh"` | `"MeshBasicMaterial" \| "MeshLambertMaterial"` | Local state/value operations | Handled | [277](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L277) |
| `kind.as_str(); under kind.as_str()="Mesh"` | `"MeshPhongMaterial"` | Local state/value operations | Handled | [278](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L278) |
| `kind.as_str(); under kind.as_str()="Mesh"` | `"MeshStandardMaterial"` | Local state/value operations | Handled | [282](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L282) |
| `kind.as_str(); under kind.as_str()="Mesh"` | `_` | Local state/value operations | Unsupported: unsupported Threepp material | [286](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L286) |
| `kind.as_str()` | `"Mesh"` | Shape::Box, Shape::Plane, crate::gles::snapshot | Partial: unsupported Threepp geometry / unsupported Threepp material | [256](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L256) |
| `kind.as_str()` | `"DirectionalLight" \| "AmbientLight"` | Local state/value operations | Handled | [307](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L307) |
| `kind.as_str()` | `"Scene" \| "Object3D" \| "Group"` | Local state/value operations | Handled | [312](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L312) |
| `kind.as_str()` | `_` | Local state/value operations | Unsupported: unsupported scene node | [313](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L313) |

### visual_plugins/three.rs / new_vec

```rust
fn new_vec(rt: &mut Rt, values: [f32; 3]) -> H
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under op="length" \| "lengthSq"` | `op == "length"` | Local state/value operations | Handled | [65](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L65) |
| `op; under op="setScalar" \| "multiplyScalar" \| "divideScalar"` | `"setScalar"` | Local state/value operations | Handled | [76](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L76) |
| `op; under op="setScalar" \| "multiplyScalar" \| "divideScalar"` | `"multiplyScalar"` | Local state/value operations | Handled | [77](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L77) |
| `op; under op="setScalar" \| "multiplyScalar" \| "divideScalar"` | `_` | Local state/value operations | Handled | [78](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L78) |
| `condition; under op=_ / op=_` | `op == "add"` | Local state/value operations | Handled | [102](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L102) |
| `op; under op=_` | `"copy"` | Local state/value operations | Handled | [84](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L84) |
| `op; under op=_` | `"equals"` | V::Integer | Handled | [85](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L85) |
| `op; under op=_` | `"dot"` | V::Real, f64::from | Handled | [86](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L86) |
| `op; under op=_` | `"cross"` | Local state/value operations | Handled | [87](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L87) |
| `op; under op=_` | `"lerp"` | Local state/value operations | Handled | [94](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L94) |
| `op; under op=_` | `_` | Local state/value operations | Handled | [100](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L100) |
| `op` | `"set"` | Local state/value operations | Handled | [63](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L63) |
| `op` | `"length" \| "lengthSq"` | V::Real | Handled | [64](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L64) |
| `op` | `"normalize"` | Local state/value operations | Handled | [67](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L67) |
| `op` | `"negate"` | Local state/value operations | Handled | [72](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L72) |
| `op` | `"setScalar" \| "multiplyScalar" \| "divideScalar"` | Local state/value operations | Handled | [73](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L73) |
| `op` | `_` | V::Integer, V::Real, f64::from | Handled | [81](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L81) |

### visual_plugins/three.rs / node

```rust
fn node(rt: &mut Rt, h: H) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `op; under op="setPosition" \| "setRotation" \| "setScale"` | `"setPosition"` | Local state/value operations | Handled | [201](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L201) |
| `op; under op="setPosition" \| "setRotation" \| "setScale"` | `"setScale"` | Local state/value operations | Handled | [202](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L202) |
| `op; under op="setPosition" \| "setRotation" \| "setScale"` | `_` | Local state/value operations | Handled | [203](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L203) |
| `condition; under op=_` | `op.starts_with("rotate")` | Local state/value operations | Handled | [212](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L212) |
| `op` | `"clear"` | Local state/value operations | Handled | [160](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L160) |
| `op` | `"removeFromParent"` | Local state/value operations | Handled | [168](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L168) |
| `op` | `"remove"` | Local state/value operations | Handled | [169](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L169) |
| `op` | `"add"` | V::Object | Handled | [175](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L175) |
| `op` | `"lookAt"` | V::Object | Handled | [195](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L195) |
| `op` | `"setPosition" \| "setRotation" \| "setScale"` | Local state/value operations | Handled | [199](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L199) |
| `op` | `_` | Local state/value operations | Handled | [211](../../crates/crysirror-krkr/src/visual_plugins/three.rs#L211) |

### wf_plugins.rs / oscillator

```rust
fn oscillator(rt: &Rt, h: ObjectHandle, depth: u32) -> Result<Oscillator>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind.as_str()` | `"const"` | Local state/value operations | Handled | [443](../../crates/crysirror-krkr/src/wf_plugins.rs#L443) |
| `kind.as_str()` | `"sine"` | Local state/value operations | Handled | [444](../../crates/crysirror-krkr/src/wf_plugins.rs#L444) |
| `kind.as_str()` | `"noise"` | Local state/value operations | Handled | [445](../../crates/crysirror-krkr/src/wf_plugins.rs#L445) |
| `kind.as_str()` | `"blit"` | Local state/value operations | Handled | [449](../../crates/crysirror-krkr/src/wf_plugins.rs#L449) |
| `kind.as_str()` | `"saw"` | Local state/value operations | Handled | [450](../../crates/crysirror-krkr/src/wf_plugins.rs#L450) |
| `kind.as_str()` | `"square"` | Local state/value operations | Handled | [451](../../crates/crysirror-krkr/src/wf_plugins.rs#L451) |
| `kind.as_str()` | `"modulate"` | Local state/value operations | Handled | [452](../../crates/crysirror-krkr/src/wf_plugins.rs#L452) |
| `kind.as_str()` | `"mix"` | Local state/value operations | Handled | [458](../../crates/crysirror-krkr/src/wf_plugins.rs#L458) |
| `kind.as_str()` | `"filter"` | Box::new | Handled | [461](../../crates/crysirror-krkr/src/wf_plugins.rs#L461) |
| `kind.as_str()` | `"loop"` | crate::wv_decoder::mono, f64::from | Handled | [471](../../crates/crysirror-krkr/src/wf_plugins.rs#L471) |
| `kind.as_str()` | `other` | Local state/value operations | Unsupported: unknown oscillator kind {other} | [475](../../crates/crysirror-krkr/src/wf_plugins.rs#L475) |

### wf_plugins.rs / stage

```rust
fn stage(rt: &Rt, f: ObjectHandle, depth: u32) -> Result<Option<WaveFilter>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind.as_str()` | `"delay"` | Local state/value operations | Handled | [604](../../crates/crysirror-krkr/src/wf_plugins.rs#L604) |
| `kind.as_str()` | `"verb"` | u32::try_from | Handled | [610](../../crates/crysirror-krkr/src/wf_plugins.rs#L610) |
| `kind.as_str()` | `"eq"` | Local state/value operations | Handled | [618](../../crates/crysirror-krkr/src/wf_plugins.rs#L618) |
| `kind.as_str()` | `"dsp"` | Local state/value operations | Handled | [625](../../crates/crysirror-krkr/src/wf_plugins.rs#L625) |
| `kind.as_str()` | `"limit"` | Local state/value operations | Handled | [629](../../crates/crysirror-krkr/src/wf_plugins.rs#L629) |
| `kind.as_str()` | `"abs"` | Local state/value operations | Handled | [634](../../crates/crysirror-krkr/src/wf_plugins.rs#L634) |
| `kind.as_str()` | `"add"` | Local state/value operations | Handled | [635](../../crates/crysirror-krkr/src/wf_plugins.rs#L635) |
| `kind.as_str()` | `"mul"` | Local state/value operations | Handled | [636](../../crates/crysirror-krkr/src/wf_plugins.rs#L636) |
| `kind.as_str()` | `"ring"` | Local state/value operations | Handled | [637](../../crates/crysirror-krkr/src/wf_plugins.rs#L637) |
| `kind.as_str()` | `"vocoder"` | Local state/value operations | Handled | [638](../../crates/crysirror-krkr/src/wf_plugins.rs#L638) |
| `kind.as_str()` | `other` | Local state/value operations | Unsupported: unknown wave filter kind {other} | [645](../../crates/crysirror-krkr/src/wf_plugins.rs#L645) |

### window_stack.rs / route

```rust
fn route(
    rt: &mut Rt,
    frame: &mut InputFrame,
    previous: u64,
    moved: bool,
) -> anyhow::Result<Option<H>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `pressed != 0 && old != Some(id)` | host.arrange | Handled | [174](../../crates/crysirror-krkr/src/window_stack.rs#L174) |
| `condition` | `moved && !dispatch_message(rt, H(id), 0xa0, hit, screen)? && drag.is_some() && hit != 20` | crate::plugin_ports::window_ex::adjust_rect | Handled | [210](../../crates/crysirror-krkr/src/window_stack.rs#L210) |
| `condition` | `pressed & bit != 0 && !dispatch_message(rt, H(id), msg, hit, screen)? && bit == left && matches!(hit, 2 \| 10..=17 \| 20) && (hit != 2 \|\| !crate::plugin_ports::window_ex::state_flag(rt, Some(H(id)), "disableMove"))` | Local state/value operations | Handled | [226](../../crates/crysirror-krkr/src/window_stack.rs#L226) |
| `condition` | `clicked && code == 20 && !handled && !dispatch_message(rt, H(id), 0x10, 0, 0)? && rt.object_valid(H(id))` | Local state/value operations | Handled | [246](../../crates/crysirror-krkr/src/window_stack.rs#L246) |

### compiler/mir.rs / MirModule::validate

```rust
fn validate(&self) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self .sources .get(span.file.0 as usize) .is_none_or(\|source\| source.id != span.file)` | TjsError::mir | Unsupported: source span references an invalid file | [60](../../crates/crysirror-tjs2/src/compiler/mir.rs#L60) |

### compiler/mir.rs / MirObject::validate_slot

```rust
fn validate_slot(&self, slot: SlotId) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under slot=SlotId::Temp(id)` | `self .frame .temps .get(id.0 as usize) .is_some_and(\|temp\| temp.id == id)` | Local state/value operations | Handled | [604](../../crates/crysirror-tjs2/src/compiler/mir.rs#L604) |
| `condition; under slot=SlotId::Local(id)` | `self .frame .locals .get(id.0 as usize) .is_some_and(\|local\| local.id == id)` | Local state/value operations | Handled | [616](../../crates/crysirror-tjs2/src/compiler/mir.rs#L616) |

### frontend/hir.rs / Analyzer::find_binding

```rust
fn find_binding(&self, name: &str) -> Option<syntax::BindingId>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.bindings[binding.0].name == name` | Local state/value operations | Handled | [639](../../crates/crysirror-tjs2/src/frontend/hir.rs#L639) |

### frontend/hir.rs / Analyzer::push_expr_tasks

```rust
fn push_expr_tasks(
        &mut self,
        expr: &'a mut syntax::Expr,
        tasks: &mut Vec<AnalyzeTask<'a>>,
    ) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under &mut expr.kind=syntax::ExprKind::Unary { op, expr: inner }` | `matches!( op, syntax::UnaryOp::Delete \| syntax::UnaryOp::Increment \| syntax::UnaryOp::Decrement )` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [536](../../crates/crysirror-tjs2/src/frontend/hir.rs#L536) |
| `condition; under &mut expr.kind=syntax::ExprKind::Postfix { op, expr: inner }` | `matches!(op, syntax::UnaryOp::Increment \| syntax::UnaryOp::Decrement)` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [584](../../crates/crysirror-tjs2/src/frontend/hir.rs#L584) |

### frontend/lexer.rs / token_can_be_member_name

```rust
fn token_can_be_member_name(kind: &TokenKind) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!( kind, TokenKind::Ident(_) \| TokenKind::KwBreak \| TokenKind::KwCase \| TokenKind::KwCatch \| TokenKind::KwClass \| TokenKind::KwConst \| TokenKind::KwContinue \| TokenKind::KwDebugger \| TokenKind::KwDefault \| TokenKind::KwDelete \| TokenKind::KwDo \| TokenKind::KwElse \| TokenKind::KwEnum \| TokenKind::KwExport \| TokenKind::KwExtends \| TokenKind::KwFalse \| TokenKind::KwFinally \| TokenKind::KwFor \| TokenKind::KwFunction \| TokenKind::KwGlobal \| TokenKind::KwGoto \| TokenKind::KwGetter \| TokenKind::KwIf \| TokenKind::KwImport \| TokenKind::KwIn \| TokenKind::KwInContextOf \| TokenKind::KwInfinity \| TokenKind::KwInstanceOf \| TokenKind::KwInt \| TokenKind::KwInvalidate \| TokenKind::KwIsValid \| TokenKind::KwNan \| TokenKind::KwNew \| TokenKind::KwNull \| TokenKind::KwOctet \| TokenKind::KwPrivate \| TokenKind::KwProperty \| TokenKind::KwProtected \| TokenKind::KwPublic \| TokenKind::KwReal \| TokenKind::KwReturn \| TokenKind::KwSetter \| TokenKind::KwStatic \| TokenKind::KwString \| TokenKind::KwSuper \| TokenKind::KwSwitch \| TokenKind::KwSynchronized \| TokenKind::KwThis \| TokenKind::KwThrow \| TokenKind::KwTrue \| TokenKind::KwTry \| TokenKind::KwTypeOf \| TokenKind::KwVar \| TokenKind::KwVoid \| TokenKind::KwWhile \| TokenKind::KwWith )` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [1699](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L1699) |

### frontend/lexer.rs / token_starts_case_header

```rust
fn token_starts_case_header(kind: &TokenKind, was_statement_start: bool) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!(kind, TokenKind::KwCase \| TokenKind::KwDefault)` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [1884](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L1884) |

### frontend/lexer.rs / token_starts_control_header

```rust
fn token_starts_control_header(kind: &TokenKind, was_statement_start: bool) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!( kind, TokenKind::KwIf \| TokenKind::KwWhile \| TokenKind::KwFor \| TokenKind::KwWith \| TokenKind::KwSwitch \| TokenKind::KwCatch \| TokenKind::KwSynchronized )` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [1867](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L1867) |

### frontend/lexer.rs / token_starts_for_header

```rust
fn token_starts_for_header(kind: &TokenKind, was_statement_start: bool) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!(kind, TokenKind::KwFor)` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [1880](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L1880) |

### frontend/lexer.rs / token_starts_statement_after

```rust
fn token_starts_statement_after(
    kind: &TokenKind,
    closes_control_header: bool,
    closes_function_expression_body: bool,
    closes_case_header: bool,
) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!( kind, TokenKind::Semicolon \| TokenKind::LeftBrace \| TokenKind::RightBrace \| TokenKind::KwDo \| TokenKind::KwElse \| TokenKind::KwFinally \| TokenKind::KwPrivate \| TokenKind::KwProtected \| TokenKind::KwPublic \| TokenKind::KwStatic )` | Local state/value operations | Guard / allowlist: Predicate only; execution is defined by its caller | [1899](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L1899) |

### frontend/lexer.rs / CaseHeaderContext::observe

```rust
fn observe(&mut self, kind: &TokenKind) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `kind` | `TokenKind::Colon if self.paren_depth == 0 && self.bracket_depth == 0` | Local state/value operations | Handled | [239](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L239) |
| `kind` | `TokenKind::Question if self.paren_depth == 0 && self.bracket_depth == 0` | Local state/value operations | Handled | [245](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L245) |
| `kind` | `TokenKind::LeftParen` | Local state/value operations | Handled | [248](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L248) |
| `kind` | `TokenKind::RightParen` | self.paren_depth.saturating_sub | Handled | [251](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L251) |
| `kind` | `TokenKind::LeftBracket` | Local state/value operations | Handled | [254](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L254) |
| `kind` | `TokenKind::RightBracket` | self.bracket_depth.saturating_sub | Handled | [257](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L257) |
| `kind` | `_` | Local state/value operations | Empty handler: Original no-op status not established | [260](../../crates/crysirror-tjs2/src/frontend/lexer.rs#L260) |

### frontend/parser.rs / Parser::call_arg_trailing_star_pos

```rust
fn call_arg_trailing_star_pos(&self) -> Option<usize>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 && matches!( &token.kind, TokenKind::Comma \| TokenKind::RightParen \| TokenKind::Eof )` | Local state/value operations | Handled | [1459](../../crates/crysirror-tjs2/src/frontend/parser.rs#L1459) |

### frontend/parser.rs / Parser::parse_function_expression

```rust
fn parse_function_expression(&mut self) -> Result<Expr>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!(self.nth(1).kind, TokenKind::Ident(_))` | TjsError::parse, self.nth | Unsupported: function expressions are anonymous in TJS2 | [1105](../../crates/crysirror-tjs2/src/frontend/parser.rs#L1105) |

### runtime/builtins.rs / array_sort

```rust
fn array_sort(
    runtime: &mut Runtime<H>,
    this_obj: Option<ObjectHandle>,
    args: Vec<Variant>,
) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!runtime.heap[handle.0].array_sort_by(\|lhs, rhs\| array_sort_less(lhs, rhs, mode))?` | TjsError::runtime | Unsupported: Array.sort called on a non-array object | [886](../../crates/crysirror-tjs2/src/runtime/builtins.rs#L886) |

### runtime/mod.rs / Runtime<H>::dispatch_delete

```rust
fn dispatch_delete(&mut self, object: ObjectHandle, key: &str) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.heap[object.0].call_missing && let Some(deleted) = H::external_delete(self, object, key)?` | Local state/value operations | Handled | [1143](../../crates/crysirror-tjs2/src/runtime/mod.rs#L1143) |

### runtime/mod.rs / Runtime<H>::is_dictionary_instance

```rust
fn is_dictionary_instance(&self, object: ObjectHandle) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!( self.heap[object.0].kind, ObjectKind::NativeFunction { .. } \| ObjectKind::VmNativeFunction { .. } \| ObjectKind::InterCode { context: BytecodeContextType::Class, .. } )` | Local state/value operations | Handled | [641](../../crates/crysirror-tjs2/src/runtime/mod.rs#L641) |

### runtime/mod.rs / Runtime<H>::set_shared_native

```rust
fn set_shared_native(
        &mut self,
        object: ObjectHandle,
        key: &'static str,
        name: &str,
        function: F,
    ) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under self.shared_natives.get(key)=None` | `let ObjectKind::NativeFunction { id, .. } = self.heap[handle.0].kind` | self.native_call_trace.native_names.get_mut | Handled | [1876](../../crates/crysirror-tjs2/src/runtime/mod.rs#L1876) |

### runtime/mod.rs / Runtime<H>::write_storage_binary

```rust
fn write_storage_binary(&mut self, name: &str, mode: &str, bytes: &[u8]) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!name.split_once("://").is_some_and(\|(scheme, _)\| { self.storage_media .contains_key(&scheme.to_ascii_lowercase()) })` | self.host.write_binary | Handled | [531](../../crates/crysirror-tjs2/src/runtime/mod.rs#L531) |

### runtime/mod.rs / Runtime<H>::write_storage_text

```rust
fn write_storage_text(&mut self, name: &str, mode: &str, text: &str) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!name.split_once("://").is_some_and(\|(scheme, _)\| { self.storage_media .contains_key(&scheme.to_ascii_lowercase()) })` | self.host.write_text | Handled | [517](../../crates/crysirror-tjs2/src/runtime/mod.rs#L517) |

### runtime/object.rs / Object::get_raw

```rust
fn get_raw(&self, name: &str) -> Option<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under &self.kind=ObjectKind::Array { elements }` | `name == "count" \|\| name == "length"` | Variant::Integer | Handled | [70](../../crates/crysirror-tjs2/src/runtime/object.rs#L70) |

### runtime/object.rs / Object::set

```rust
fn set(&mut self, name: impl Into<String>, value: Variant) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let ObjectKind::Array { elements } = &mut self.kind && (name == "count" \|\| name == "length")` | self.sync_array_members | Handled | [151](../../crates/crysirror-tjs2/src/runtime/object.rs#L151) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::call_primary_class_method

```rust
fn call_primary_class_method(
        &mut self,
        object: ObjectHandle,
        name: &str,
        args: Vec<Variant>,
    ) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!( self.runtime.heap[class_handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } )` | Local state/value operations | Handled | [2156](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2156) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::call_secondary_class_method

```rust
fn call_secondary_class_method(
        &mut self,
        object: ObjectHandle,
        name: &str,
        args: Vec<Variant>,
    ) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!( self.runtime.heap[class_handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } )` | Local state/value operations | Handled | [2107](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2107) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::call_string_method

```rust
fn call_string_method(
        &mut self,
        value: String,
        name: &str,
        args: Vec<Variant>,
    ) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `name` | `"toString"` | Variant::String | Handled | [2835](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2835) |
| `name` | `"escape"` | Variant::String | Handled | [2836](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2836) |
| `name` | `"sprintf"` | Variant::String | Handled | [2837](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2837) |
| `name` | `"toLowerCase"` | TjsError::bad_param_count, Variant::String | Handled | [2838](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2838) |
| `name` | `"toUpperCase"` | TjsError::bad_param_count, Variant::String | Handled | [2846](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2846) |
| `name` | `"charAt"` | TjsError::bad_param_count, usize::try_from, Variant::String, String::new | Handled | [2852](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2852) |
| `name` | `"substr" \| "substring"` | TjsError::bad_param_count, Variant::String | Handled | [2865](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2865) |
| `name` | `"replace"` | TjsError::bad_param_count, Variant::String, self.string_replace | Handled | [2887](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2887) |
| `name` | `"indexOf"` | TjsError::bad_param_count, Variant::Integer | Handled | [2903](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2903) |
| `name` | `"lastIndexOf"` | Variant::Integer | Handled | [2930](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2930) |
| `name` | `"split"` | TjsError::bad_param_count, self.runtime.alloc_array_object, Variant::Object | Handled | [2943](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2943) |
| `name` | `"trim"` | TjsError::bad_param_count, Variant::String | Handled | [2970](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2970) |
| `name` | `"reverse"` | TjsError::bad_param_count, Variant::String | Handled | [2977](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2977) |
| `name` | `"repeat"` | TjsError::bad_param_count, Variant::String, String::new | Handled | [2984](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2984) |
| `name` | `_` | TjsError::member_not_found | Unsupported: Unconditional rejection | [2998](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2998) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::class_chain_owner

```rust
fn class_chain_owner(
        &mut self,
        handle: ObjectHandle,
        name: &str,
    ) -> Result<Option<ObjectHandle>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.runtime.heap[class_handle.0].get_raw(name).is_some()` | Local state/value operations | Handled | [2000](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2000) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::class_chain_provides_member

```rust
fn class_chain_provides_member(&mut self, handle: ObjectHandle, name: &str) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.runtime.heap[class_handle.0].get_raw(name).is_some()` | Local state/value operations | Handled | [2722](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2722) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::class_member_for_call

```rust
fn class_member_for_call(
        &mut self,
        class_handle: ObjectHandle,
        instance: ObjectHandle,
        name: &str,
    ) -> Result<Option<Variant>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(member) = self.runtime.heap[class_handle.0].get_raw(name)` | self.bind_proxy_value | Handled | [2019](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2019) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::class_member_owner

```rust
fn class_member_owner(
        &mut self,
        class_handle: ObjectHandle,
        name: &str,
        skip_primary: bool,
    ) -> Result<Option<ObjectHandle>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.runtime.heap[class_handle.0].get_raw(name).is_some()` | Local state/value operations | Handled | [1894](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1894) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::default_prop_get

```rust
fn default_prop_get(
        &mut self,
        target: Variant,
        caller_this: Option<ObjectHandle>,
    ) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let ObjectKind::InterCode { file_id, object_index, context: BytecodeContextType::Property, } = self.runtime.heap[handle.0].kind` | self.runtime.script_file, self.effective_member_this, self.execute_file_object_with_this, Vec::new, TjsError::access_denied | Unsupported: Unconditional rejection | [797](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L797) |
| `condition` | `let ObjectKind::NativeProperty { id, access } = self.runtime.heap[handle.0].kind` | TjsError::access_denied, TjsError::runtime, self.effective_member_this | Handled | [819](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L819) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::default_prop_set

```rust
fn default_prop_set(
        &mut self,
        target: Variant,
        value: Variant,
        caller_this: Option<ObjectHandle>,
    ) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let ObjectKind::InterCode { file_id, object_index, context: BytecodeContextType::Property, } = self.runtime.heap[handle.0].kind` | self.runtime.script_file, self.effective_member_this, self.execute_file_object_with_this, TjsError::access_denied | Unsupported: Unconditional rejection | [846](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L846) |
| `condition` | `let ObjectKind::NativeProperty { id, access } = self.runtime.heap[handle.0].kind` | TjsError::access_denied, TjsError::runtime, self.effective_member_this | Handled | [863](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L863) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::execute_update_property

```rust
fn execute_update_property(
        &mut self,
        frame: &mut Frame,
        object: &CodeObject,
        inst: &Instruction,
    ) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `inst.opcode` | `19 \| 23` | self.data_slot_string, self.operate_property, OpMember::Name | Handled | [1173](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1173) |
| `inst.opcode` | `20 \| 24` | self.operate_property, OpMember::Value | Handled | [1190](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1190) |
| `inst.opcode` | `21 \| 25` | self.default_prop_get, self.default_prop_set | Handled | [1207](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1207) |
| `inst.opcode` | `_` | Local state/value operations | Handled | [1218](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1218) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::handle_class_name_matches

```rust
fn handle_class_name_matches(&self, handle: ObjectHandle, name: &str) -> bool
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.runtime.heap[handle.0] .class_infos .iter() .any(\|info\| info == name)` | Local state/value operations | Handled | [3202](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L3202) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::instance_of

```rust
fn instance_of(&mut self, value: &Variant, class_name: &str) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `class_name == "Class" && matches!( self.runtime.heap[handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } )` | Local state/value operations | Handled | [3314](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L3314) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::is_class_in_instance_chain

```rust
fn is_class_in_instance_chain(
        &mut self,
        instance: ObjectHandle,
        class_handle: ObjectHandle,
    ) -> Result<bool>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `matches!( self.runtime.heap[class_handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } )` | Local state/value operations | Handled | [2059](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L2059) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::member_in_super_chain

```rust
fn member_in_super_chain(
        &mut self,
        handle: ObjectHandle,
        name: &str,
    ) -> Result<Option<Variant>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let Some(value) = self.runtime.heap[class_handle.0].get_raw(name)` | Local state/value operations | Handled | [779](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L779) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::octet_property

```rust
fn octet_property(&self, value: &[u8], member: MemberKind<'_>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under member=MemberKind::Name(name)` | `name == "length"` | Variant::Integer | Handled | [1107](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1107) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::operate_property

```rust
fn operate_property(
        &mut self,
        object_value: Variant,
        member: OpMember<'_>,
        rhs: Option<Variant>,
        caller_this: Option<ObjectHandle>,
        op: impl FnOnce(Variant, Option<Variant>) -> Result<Variant>,
    ) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.runtime.is_dictionary_instance(handle) && !self.runtime.heap[handle.0].call_missing && self.runtime.heap[handle.0].get_raw(&name).is_none()` | self.prop_set, DispatchFlags::ensure | Handled | [1331](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1331) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::prop_get_handle

```rust
fn prop_get_handle(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        flags: DispatchFlags,
        caller_this: Option<ObjectHandle>,
    ) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let ObjectKind::Proxy { primary, fallback, bind_this, } = self.runtime.heap[handle.0].kind` | self.prop_get_handle, self.bind_proxy_value, self.handle_class_name_matches, Variant::Closure, Closure::new | Handled | [151](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L151) |
| `condition` | `let Some(this_obj) = bind_this && !flags.no_bound_instance_fallback && let Some(value) = self.runtime.heap[this_obj.0].get_raw(name) && !self.runtime.variant_is_property(&value)` | Local state/value operations | Handled | [178](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L178) |
| `condition` | `flags.must_exist && self.runtime.heap[handle.0].array_index_missing(name)` | Local state/value operations | Handled | [200](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L200) |
| `condition` | `let Some(this_obj) = bind_this && !flags.must_exist && !flags.no_bound_instance_fallback && let Some(value) = self.runtime.heap[this_obj.0].get_raw(name) && !self.runtime.variant_is_property(&value)` | Local state/value operations | Handled | [280](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L280) |
| `condition` | `bind_this.is_none() && let Variant::Object(native) = &value && matches!( self.runtime.heap[native.0].kind, ObjectKind::NativeFunction { constructable: false, .. } \| ObjectKind::VmNativeFunction { .. } )` | self.is_class_object, self.bind_proxy_value | Handled | [330](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L330) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::prop_set_handle

```rust
fn prop_set_handle(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        value: Variant,
        flags: DispatchFlags,
        caller_this: Option<ObjectHandle>,
    ) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `let ObjectKind::Proxy { primary, fallback, bind_this, } = self.runtime.heap[handle.0].kind` | self.member_in_super_chain, self.set_bound_member, self.prop_set_handle | Handled | [507](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L507) |
| `condition` | `!flags.ignore_prop && let Some(existing) = self.runtime.heap[handle.0].get_raw(name) && self .property_setter(existing, &value, caller_this)? .is_some()` | Local state/value operations | Handled | [589](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L589) |
| `condition` | `let Some(existing) = self.runtime.heap[class_handle.0].get_raw(name) && self .property_setter(existing, &value, receiver)? .is_some()` | Local state/value operations | Handled | [601](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L601) |
| `condition` | `self.runtime.heap[handle.0].array_negative_index_after_wrap(name)` | TjsError::member_not_found | Unsupported: Unconditional rejection | [640](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L640) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::register_object_members

```rust
fn register_object_members(
        &mut self,
        source: ObjectHandle,
        dest: ObjectHandle,
    ) -> Result<()>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `self.runtime.heap[dest.0].call_missing && self.runtime.heap[dest.0].get_raw(&name).is_none() && self.call_set_missing(dest, &name, value.clone())?` | Local state/value operations | Handled | [3405](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L3405) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::secondary_class_member_for_call

```rust
fn secondary_class_member_for_call(
        &mut self,
        qualifier: ObjectHandle,
        instance: ObjectHandle,
        name: &str,
    ) -> Result<Option<Variant>>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `!matches!( self.runtime.heap[qualifier.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } ) \|\| !self.is_class_in_instance_chain(instance, qualifier)?` | Local state/value operations | Handled | [1787](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1787) |
| `condition` | `!matches!( self.runtime.heap[class_handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } )` | Local state/value operations | Handled | [1824](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1824) |
| `condition` | `let Some(member) = self.runtime.heap[class_handle.0].get_raw(name)` | self.bind_proxy_value | Handled | [1833](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1833) |

### vm/dispatch.rs / Vm<'bc, 'rt, H>::string_property

```rust
fn string_property(&self, value: &str, member: MemberKind<'_>) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under member=MemberKind::Name(name)` | `name == "length"` | Variant::Integer | Handled | [1064](../../crates/crysirror-tjs2/src/vm/dispatch.rs#L1064) |

### vm/mod.rs / Vm<'bc, 'rt, H>::execute_instruction

```rust
fn execute_instruction(&mut self, ctx: InstructionContext<'_>) -> Result<Step>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under inst.opcode=18 \| 22` | `inst.opcode == 18` | Local state/value operations | Handled | [905](../../crates/crysirror-tjs2/src/vm/mod.rs#L905) |
| `condition; under inst.opcode=103 \| 110` | `inst.opcode == 110` | DispatchFlags::ignore_prop | Handled | [1092](../../crates/crysirror-tjs2/src/vm/mod.rs#L1092) |
| `inst.opcode; under inst.opcode=104..=106 \| 111` | `_` | DispatchFlags::default | Handled | [1107](../../crates/crysirror-tjs2/src/vm/mod.rs#L1107) |
| `condition; under inst.opcode=107 \| 112` | `inst.opcode == 112` | DispatchFlags::ignore_prop | Handled | [1115](../../crates/crysirror-tjs2/src/vm/mod.rs#L1115) |
| `inst.opcode; under inst.opcode=108 \| 109 \| 113` | `_` | DispatchFlags::default | Handled | [1129](../../crates/crysirror-tjs2/src/vm/mod.rs#L1129) |
| `condition; under inst.opcode=125` | `let Ok(getter_handle) = self.resolve_object(info.clone()) && matches!( self.runtime.heap[object_handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::Class, .. } ) && matches!( self.runtime.heap[getter_handle.0].kind, ObjectKind::InterCode { context: BytecodeContextType::SuperClassGetter, .. } )` | TjsError::runtime, self.apply_class_extender, Step::Next | Handled | [1192](../../crates/crysirror-tjs2/src/vm/mod.rs#L1192) |
| `inst.opcode` | `_` | TjsError::runtime | Unsupported: opcode {} ({}) is not implemented in the VM | [1244](../../crates/crysirror-tjs2/src/vm/mod.rs#L1244) |

### vm/mod.rs / Vm<'bc, 'rt, H>::merge_nested_suspend

```rust
fn merge_nested_suspend(&mut self, stack: &mut Vec<CallFrame>, outer: CallFrame, pc: usize) -> ()
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition` | `forward && matches!(inst.opcode, 99..=101)` | Local state/value operations | Handled | [803](../../crates/crysirror-tjs2/src/vm/mod.rs#L803) |

### vm/mod.rs / Vm<'bc, 'rt, H>::run_call_stack

```rust
fn run_call_stack(&mut self, mut stack: Vec<CallFrame>, base_depth: usize) -> Result<Variant>
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `condition; under self.execute_instruction(InstructionContext { object: &call_frame.object, object_handle: call_frame.object_handle, frame: &mut call_frame.frame, inst: &call_frame.instructions[pc], index: pc, next_pc, jump: &call_frame.jump, })=Ok(Step::Next(next))` | `matches!(inst_opcode, 103 \| 107 \| 115)` | Local state/value operations | Handled | [374](../../crates/crysirror-tjs2/src/vm/mod.rs#L374) |
| `condition; under self.execute_instruction(InstructionContext { object: &call_frame.object, object_handle: call_frame.object_handle, frame: &mut call_frame.frame, inst: &call_frame.instructions[pc], index: pc, next_pc, jump: &call_frame.jump, })=Err(error)` | `self.runtime.suspended_call.is_some() && matches!(inst_opcode, 99..=102)` | self.merge_nested_suspend | Handled | [422](../../crates/crysirror-tjs2/src/vm/mod.rs#L422) |

### vm/opcode.rs / binary_family

```rust
fn binary_family(opcode: u8) -> BinaryFamily
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `(opcode - 26) / 4` | `0` | Local state/value operations | Handled | [64](../../crates/crysirror-tjs2/src/vm/opcode.rs#L64) |
| `(opcode - 26) / 4` | `1` | Local state/value operations | Handled | [65](../../crates/crysirror-tjs2/src/vm/opcode.rs#L65) |
| `(opcode - 26) / 4` | `2` | Local state/value operations | Handled | [66](../../crates/crysirror-tjs2/src/vm/opcode.rs#L66) |
| `(opcode - 26) / 4` | `3` | Local state/value operations | Handled | [67](../../crates/crysirror-tjs2/src/vm/opcode.rs#L67) |
| `(opcode - 26) / 4` | `4` | Local state/value operations | Handled | [68](../../crates/crysirror-tjs2/src/vm/opcode.rs#L68) |
| `(opcode - 26) / 4` | `5` | Local state/value operations | Handled | [69](../../crates/crysirror-tjs2/src/vm/opcode.rs#L69) |
| `(opcode - 26) / 4` | `6` | Local state/value operations | Handled | [70](../../crates/crysirror-tjs2/src/vm/opcode.rs#L70) |
| `(opcode - 26) / 4` | `7` | Local state/value operations | Handled | [71](../../crates/crysirror-tjs2/src/vm/opcode.rs#L71) |
| `(opcode - 26) / 4` | `8` | Local state/value operations | Handled | [72](../../crates/crysirror-tjs2/src/vm/opcode.rs#L72) |
| `(opcode - 26) / 4` | `9` | Local state/value operations | Handled | [73](../../crates/crysirror-tjs2/src/vm/opcode.rs#L73) |
| `(opcode - 26) / 4` | `10` | Local state/value operations | Handled | [74](../../crates/crysirror-tjs2/src/vm/opcode.rs#L74) |
| `(opcode - 26) / 4` | `11` | Local state/value operations | Handled | [75](../../crates/crysirror-tjs2/src/vm/opcode.rs#L75) |
| `(opcode - 26) / 4` | `12` | Local state/value operations | Handled | [76](../../crates/crysirror-tjs2/src/vm/opcode.rs#L76) |
| `(opcode - 26) / 4` | `13` | Local state/value operations | Handled | [77](../../crates/crysirror-tjs2/src/vm/opcode.rs#L77) |
| `(opcode - 26) / 4` | `_` | Local state/value operations | Handled | [78](../../crates/crysirror-tjs2/src/vm/opcode.rs#L78) |

### vm/opcode.rs / opcode_form

```rust
fn opcode_form(opcode: u8) -> OpcodeForm
```

| Selector / caller branch | Pattern / condition | Implementation calls | State / restriction | Source |
| --- | --- | --- | --- | --- |
| `(opcode - 26) % 4` | `0` | Local state/value operations | Handled | [84](../../crates/crysirror-tjs2/src/vm/opcode.rs#L84) |
| `(opcode - 26) % 4` | `1` | Local state/value operations | Handled | [85](../../crates/crysirror-tjs2/src/vm/opcode.rs#L85) |
| `(opcode - 26) % 4` | `2` | Local state/value operations | Handled | [86](../../crates/crysirror-tjs2/src/vm/opcode.rs#L86) |
| `(opcode - 26) % 4` | `_` | Local state/value operations | Handled | [87](../../crates/crysirror-tjs2/src/vm/opcode.rs#L87) |
