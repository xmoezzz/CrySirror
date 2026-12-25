# KiriKiri / TJS / KAG

[Engine Wiki](../README.md) · Adapter ID: `krkr`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| [AMBITIOUS MISSION](https://vndb.org/v33036) | Story | The Windows PC release passed the first story click and rendered a scene. |
| [AMBITIOUS MISSION After Episode 1 Kaguya & Atena](https://vndb.org/v42712) | Story | The first story click rendered a scene on Windows with Vulkan. |
| [AMBITIOUS MISSION After Episode 2 Yae & Nijimu & Charl](https://vndb.org/v46789) | Story | The second episode also passed the first story click on Windows. |

The browser WebP encoder supports a subset of libwebp controls.

Known gaps include SWF playback on hosts without the Flash feature. The gameswf `drawSWF` scales the
stage-sized frame instead of rendering vectors at the layer size; scroll, scanline and zoom-fade subtree
transitions on console packages lacking the current composite shader. Motion outlines approximate silhouettes with translated meshes.
Cross-model particle joins approximate renamed children by emitter slot and drop
particles without a compatible destination. Parameter-driven events sample the endpoints of each progress call. Feedback
reprojects only the preceding pose, so older trails and unrelated layers are absent. Script physics snapshots use optional
CrySirror fields that the original DLL does not supply.
The layerExDraw EMF reader needs embedded pixels for source-dependent blits.
External driver escapes and OpenGL commands cannot replay on the portable canvas.
The host colour profile replaces device-specific ICM settings. Hatch patterns in
three-input raster operations use their foreground colour. EMF+ export flattens
destination-dependent operations. StrokeFillPath uses the most recent brush
and pen slots when no style data is present. Flood fill needs locally resolved
pixels. A post-draw script override of Layer.update runs after publication and
cannot start another suspended operation during that callback.
Directed pens choose sides in path coordinates. Closed contour winding uses the control polygon.
Embedded images use their intrinsic resolution. Filter kernels, tone curves,
eye correction, flattened gradient contours and font fallback can differ
from GDI+. Driver glyph indices require the matching font face. Intersecting asymmetric pen bands
and custom caps can differ at cusps. Decorative hatch tiles, synthetic font
styles and line breaks can differ from the native rasterizer.

The [plug-in contract](../../KIRIKIRI.md#plug-in-compatibility) lists the
supported members. AVI playback uses the [shared video reader](../../../crates/crysirror-video/README.md#riffavi).
Scalable MPEG-4 layers are unavailable.
[Recording](../../../crates/crysirror-video/README.md#recording) uses built-in DIB, MJPEG and
WMV3 codecs. WMV3 motion search uses exact even-pixel matches. Subpixel estimation and system codec configuration remain unavailable. The original
videoEncoder exposes video samples only and layerExAVI queues a single WAV buffer. Other limitations include
late publication of live DSP ramps, unsupported ICC colour spaces, approximate warp
presets and smart filters, unsupported Liquify grid formats, missing displacement maps,
legacy Illustrator text and graphics state transforms,
PDF fonts without embedded glyphs,
Squirrel foreign bytecode loading, full XPath and XML edits that would merge adjacent text nodes, additional OLE classes,
Steam and DMM online services, OS-level secondary windows, system menu handles,
custom Win32 control classes and binary dialog resources. Modeless windows share the game canvas.
The V8 debugger hooks return immediately under Boa. Gamepad vibration is available
on the winit player where gilrs supports the device. macOS, Vita and Switch ignore it.
List and combo controls cycle through choices. ResourceWriter silently discards the entire edit on close
when it would require growing the PE resource directory.

Wamsoft graphics plug-ins use offscreen captures. `krkrgles` evaluates its
GL blend, effect, mask and stencil passes on the CPU with the plug-in's shader
arithmetic; it exposes no GL entry points (`GLGetProcAddress`), and a capture
callback cannot read a Layer whose image is still being prepared. The Kirikiri Z
GPU-mode `Canvas` classes draw on the host's GPU program device, script GLSL programs included.
Vita and Switch require [offline compilation](../../CONSOLE_SHADERS.md#canvas-glsl-es) of script pairs.
Incomplete native built-in packages retain CPU built-ins only. GPU uploads fit irregular mipmaps to the hardware halving chain.
`VertexBuffer.lock` maps a scoped byte buffer. Native pointer dereferencing and device pointers are unavailable. The output window’s GPU draw-device texture uses the host layer snapshot. Persistent targets, active transitions and puppet layers require a presenter with isolated frame capture. Puppet secondary motion (Live2D, E-mote, LivLiv) runs on the shared
[puppet physics crate](../../../crates/crysirror-puppet-physics/README.md). `krkrlive2d` lacks proprietary driver packages. `krkrlivliv` runs the full LivLiv character; its text watermark is drawn
through `Window.mainWindow` and a Layer, so a game without a main window cannot load such a package. `krkreffekseer` lacks custom materials, distortion,
lighting, scene depth sampling and sound. `krkrthreepp` has primitive meshes
and direct lighting without VRM, skinning or environment maps.
SQLite pages stream from storage where possible. Encoded wrappers and non-streaming providers
can require a full read. Atomic saves require a contiguous image of at most 256 MiB.
`krkr_richtext` draws no colour (bitmap/COLR) glyphs and has no locale-specific
fallback or line breaking.
`clipfile` uses the source RGBA tile grid and supports clipping to pass-through groups.
Additional tonal adjustments approximate CSP. Gradient mapping requires an RGB table or integer stops.

<!-- vndb:begin -->

## Unverified games (4,707)

[VNDB catalog](../README.md#vndb-catalog) · 2026-12-15 · KiriKiri / KRKR2/KAG3

At least one release uses the listed engine. **Unverified** means this page has no CrySirror run result for that game.

| Browse by title | Games |
| --- | ---: |
| [&#42;&#42;&#42;&#42;&#42; – Boku Dake no Live &#126;Risei](../games/krkr/01.md) | 400 |
| [Boku Dake no Nikuyoku Fi – Echi x Fechi! &#126;Jiraikei](../games/krkr/02.md) | 400 |
| [echo. – Haramimura: When a Wife](../games/krkr/03.md) | 400 |
| [Hara☆Min!! &#126;Saimin Nakad – Iroha](../games/krkr/04.md) | 400 |
| [Isamashii Chibi no Iinaz – Koibito Swapping &#126;Shin'y](../games/krkr/05.md) | 400 |
| [&#126;Koidamazume&#126; – Mamiya-kunchi no Itsutsu](../games/krkr/06.md) | 400 |
| [Mamono Hunter Youko - Do – Neko no Namae wa Saemon](../games/krkr/07.md) | 400 |
| [NEKOPARA After – Ou no Mimi ni wa Todokan](../games/krkr/08.md) | 400 |
| [Our Little Secret! Heart – Seitenkan (The Sex Chang](../games/krkr/09.md) | 400 |
| [Seitenshi ☆ Level Drain – SWAN SONG](../games/krkr/10.md) | 400 |
| [Swapping Onsen Ryokou&#126; O – VenusBlood GAIA](../games/krkr/11.md) | 400 |
| [VenusBlood HOLLOW – Zwei Trigger](../games/krkr/12.md) | 307 |

<!-- vndb:end -->

## Implementation and references

- [Technical reference](../../native-api/krkr.md)
- [Implementation](../../../crates/crysirror-krkr/src)

