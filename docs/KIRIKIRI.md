# KiriKiri 2 / KiriKiri Z / KAG3

[TJS2 opcodes, native APIs and KAG control tags](native-api/krkr.md).

```sh
./target/release/crysirror play "/path/to/game"
```

Keep XP3 archives, patches, the game's executable and companion files in their
original layout. CrySirror reads them in place and starts the original TJS/KAG
scripts. Supported resource protection includes HXV4 and supported cxdec-family
filters; additional game-specific filters may require their accompanying files.
For HXV4 installations the main archive supplies the executable's bootstrap.
Indexed sibling XP3 archives are available by container name. The game's
compound-storage script chooses which archives to activate and in what order.
The Windows player recognizes KiriKiri Z's embedded `TEXT/139` configuration
resource, including language defaults used during startup.

For the HXV4 bootstrap, `System.checkSignature(file[, signature])` returns a
boolean verification result. An absent target or signature and a malformed
signature yield false. An omitted or empty signature name selects `file + ".sig"`.
The supported profile verifies RSA-PSS/SHA-256 against the bootstrap public key.
The calling TJS script decides how a failed check affects startup.
[Bootstrap callback and verifier reference](https://github.com/hktkqj/cxdec-hxv4-static-analysis/blob/3c6dee001df011fa7ed557c7463635c6f67698f6/docs/core/FileSignatureCheck.md).

## XP3 resource filters

MadoCrypt uses protected TLG or KBAD100 resources in the archive or in a
sibling `fgimage.xp3`, including `arc/fgimage.xp3`. CrySirror requires two
matching image headers and whole-entry checksums, then checks encrypted bytes
from the target archive with the same seed. Mounted resources keep their
indexed filenames. This path runs entirely in the player.

For a Nana `dls:` archive, installed-game detection can use the game's
i386 executable and TPM modules. It recognizes references to a contiguous
six-word name state in initialized PE data, including supported embedded
modules. The complete inflated directory must match the archive's name
tokens and Adler-32 values. The existing CXDEC module reader supplies the
Cabbage content parameters and control table. Every protected resource is
checksum-verified before it is returned. This layout can be read directly
from the original files. A retail Nana title also needs its local profile
companions, described in [resources](RESOURCES.md).

For other layouts with independently recovered parameters, the
[xp3-brute PR #3 profile format](https://github.com/xmoezzz/xp3-brute/pull/3)
is also supported. An ordinary XP3 with a `dls:` descriptor can read
`nana-profile.json` beside the archive or in the parent of its `arc/` folder.
Its `content.control_block_file` names a 4096-byte table relative to the JSON.
An explicit `kirikiri/xp3.nana_profile` selects a different JSON filename
relative to the archive.

## Game features

- TJS scripts and KAG3 scenarios, labels, macros, calls, choices and message waits.
- Layer positioning, scaling, rotation, clipping, blending, image filters and
  custom mouse cursors.
- Text windows, font selection, ruby, typewriter text and the TextRender extension.
- Music, voice, sound effects, Vorbis/Opus audio, voice filters (`WaveSoundBuffer.filters`, including `PhaseVocoder` pitch and time scaling), ordinary movies and AJPM alpha movies.
- Menu bars, layer movies, PSB images and M2 motion playback.
- Managed windows expose the read-only integer `Window.HWND`. Its value is
  zero because CrySirror's script windows have no native plug-in handle.
- Crossfade, rule-image transitions, and Kaicho blur/dim transitions.

For outline fonts, KiriKiri's absolute `Font.height` specifies the em size in
pixels. Glyph advances and drawing use that size and the selected face's
ascender. Games can install a script property over a layer's `font` and access
the backing font through `(Layer incontextof layer).font`. Native measurement
and drawing use the backing font properties even when a script's getter
returns the alias it displays in settings. This also applies to faces
registered from the game's own archives.
Pre-rendered bitmap fonts retain their stored metrics.

An image reference of the form `psb://file/key` can open its named PSB from
the game's search paths even when no script object has loaded it yet.
Existence checks and image loading look up the same resource entry. The
shared image service decodes it. Small UI members and PNG overlays share the
8 MiB, 256-entry per-session limit. The most recent PNG with 4–8 MiB of decoded
pixels can retain them within the existing 256 MiB PSB retention budget. CPU-only
entries receive a normal temporary Canvas publication on each use. Cache
entries identify the loaded PSB instance and member index.
For a PNG member, the game receives the
signed `offs_x`, `offs_y` and `offs_unit` metadata used to position expression
overlays. Layer slicing can read
TLG5 and TLG6 dimensions, including TLG0-wrapped images, and copy rows to
the destination layers supplied by the script. The PackinOne data-pack reader
keeps the previous 64 KiB of LZ4 output when decoding linked blocks.

Re-enabling a layer image allocates a bitmap for its current rectangle.
On an alpha draw face, `operateRect` with an alpha source and alpha blend
updates both color and coverage even when `holdAlpha` is set. This lets
scripts assemble a portrait from slices over previously transparent pixels.

For games using mounted compound storage, repeated asset name searches reuse
both successful and unsuccessful results. The index is bounded per game and
reset when the script changes its search paths or archive routing. Save lookups
and mutable proxy mappings use their current storage state. KiriKiri Z also
caches hits and misses in its native placed-path search.
[KiriKiri Z storage implementation](https://github.com/krkrz/krkrz/blob/master/base/StorageIntf.cpp).

`System.getKeyState(key)` reads the latest logical key level, including when
an older script callback resumes after an asset wait. The optional `false`
argument consumes a press observed since the last such query for that key.
Queued key-down and key-up calls retain their own event order. Bitmap calls
in a resumable script can yield before their next operation during a long
redraw, allowing the host to collect input between portrait parts.
[Windows KiriKiri Z key-state contract](https://github.com/krkrz/krkrz/blob/master/base/win32/SystemImpl.cpp#L776-L789).

While a focused Windows player believes Ctrl is held, it also checks the
current Windows key level before passing input to the game. A missed
window key-up can then clear the held state. Ctrl auto-repeat notifications
do not create new presses. Games still own the policy for ending skip at
a dialogue wait or at a later scenario label.

Pointer hits test visible candidates from front to back. A completed hit
stops the search, including when a disabled layer blocks the pointer.
When coverage is required, the pending input retains its position in that
search until the selected layer's alpha data are ready.

Plug-in names below describe the interfaces built into CrySirror. They do not
imply every export of a similarly named DLL is available. The corresponding
`.tpm` names use the same built-in interfaces. TPM modules in the game,
`system` and native-bitness `plugin`/`plugin64` directories register automatically
before startup scripts, in filename order.

## Plug-in compatibility

### Scenarios and script data

| Plug-in | Available features | Restrictions |
| --- | --- | --- |
| `KAGParser.dll` | KAG scenario parsing, labels, macros and scenario execution. | Game-specific tags still need a matching handler. |
| `KAGParserEx.dll` | wamsoft ordered `taglist`, parameter macros and multiline tags. | `paramMacros` holds editable arrays of alternating names and values. `pmacro` and `erasepmacro` define and remove entries. Recursive expansion preserves duplicate names. `assign`, `store` and `restore` copy the dictionary and share the arrays. `multiLineTagEnabled` defaults to false. When enabled, a standalone trailing backslash joins a line beginning with `;` and the parser skips text following the closing bracket on that line. |
| `KAGParserExb.dll` | Exb multiline tags, parameter macros, ordered tag names and native parser checkpoints. | Recursive attribute aliases, parameter pairs, script edits through `attribNameMacros` and saved `AttribNameMacros` dictionaries. Cycles and excessive expansion raise errors. |
| `prmi.tpm` | The reviewed XP3-only module is registered after the shared archive reader verifies its rotating Adler-XOR profile. | The native Windows module supplies no TJS methods. The launcher checks the reviewed module revision. |
| `ExtKAGParser.dll` | Extended scenarios with `while`, local dictionaries, multiline commands and parameter macros. Native save restore can relocate a saved return line within ten lines when `fuzzyReturn` is enabled. `enableNP` expands blank paragraphs through the ordinary macro path and survives native saves. | Restoring a save discards current macro arguments, keeps caller arguments and loop checkpoints, and rewinds to the current label. Live returns reload the calling file and use the same relocation rules. `returnErrorStorage` is owner configuration. A lost return loads that scenario with the call still pending. |
| `minizip.dll` | `Zip.add` supports Store, Deflate, BZIP2 and LZMA (methods 0, 8, 12, 14). A nonempty password selects WinZip AES-256. `Unzip.extract` reads AES and traditional ZipCrypto entries with the supplied password and publishes only successful extractions. | No password parameter on `zip://` mounts. The archive writer uses 32-bit ZIP fields. |
| `sqlite3.dll` | `Sqlite`, `SqliteStatement` and `SqliteThread` with parameter binding, row callbacks, transactions and cancellable worker batches. `new Sqlite(name, true)` opens the database read-only through the storage search, so archives, auto paths and patches apply (the built-in `sqlite3_xp3_vfs`). A missing or unreadable file does not throw: statements fail and `errorCode` is `SQLITE_CANTOPEN`. Writes to a read-only database report `SQLITE_READONLY`. | Native targets. The private SQLite VFS reads random-access storage in pages, including archives. Providers without streams and decoded storage wrappers fall back to a memory reader. Writable databases use private pages and a memory journal. Atomic publication requires one contiguous save image up to 256 MiB. The 16 MiB query batch budget is independent of file size. Attach, extension loading and arbitrary host paths are disabled. |
| `xmlhttprequest.dll` | Synchronous and asynchronous HTTP requests, response headers, text, bytes and explicit `executeCallback` dispatch. | Only authorized origins. |
| `httpserv.dll` | `SimpleHTTPServer` dispatches requests on the owner thread. Responses can contain text, binary data, scoped files or redirects. | Granted IPv4 loopback port only. One request per connection. |
| `javascript.dll` | Per-session Boa context with `Scripts.execJS`, `execStorageJS` and global function calls. JavaScript objects and arrays use live TJS member access, including cyclic references and receiver-bound methods. | The JS krkr global, log and named class lookup expose TJS properties, constructors and callbacks. Assign enumerates JS keys and delete forwards to the JS receiver. Callbacks run synchronously. Exported TJS references remain rooted until invalidation or teardown (4096 maximum). `createTJSClass` registers explicitly listed parents, forwards instance members and supports `Base.call(this, ...)` and `tjsOverride`. The V8 compatibility calls `Scripts.enableDebugJS(port?, wait?)` and `Scripts.processDebugJS()` return `void` without opening a port or waiting. Boa ignores `debugger` statements. |
| `squirrel.dll` | `Scripts.execSQ`, `loadSQ`, `callSQ`, storage variants, SQFunction, data registration, comparison, text serialization and owner-driven threads with timed, named, Object and thread waits, exit codes and completion callbacks. | Thread waits accept live jobs passed to forkSQ or Thread.wait. Guest Object.notify wakes the oldest waiter, notifyAll broadcasts and wait returns the matching instance. SQFunction and SQContinuous capture the named closure. Arguments, nested array and table members, callback results and registered functions can call back into TJS synchronously, including from scheduled threads. Re-entry into the running VM and suspension inside a callback are rejected. compileSQ and compileStorageSQ write bounded binary closures using the linked Squirrel ABI with default, little or big endian ordering. Storage calls accept source and this session's own unchanged exports at their original path. The session retains up to 1,024 exports and 16 MiB of source and bytecode to recompile verified inputs without invoking the unchecked binary loader. saveSQ writes return expressions, in UTF-8 or CP932. |
| `win32ole.dll`, `oleclass.dll` | `WIN32OLE` and `Scripts.createOleClass` support Scripting.Dictionary, Scripting.FileSystemObject (path and single file operations, CreateTextFile and OpenTextFile with read, write, append, skip and line/column tracking), VBScript.RegExp (Test, Replace and Execute with UTF-16 offsets), ADODB.Stream, Microsoft.XMLDOM, MSXML2.DOMDocument (including 3.0 and 6.0) and Microsoft/MSXML2 XMLHTTP. | The regex engine excludes lookaround and pattern backreferences. File mutations target the save overlay. TextStream uses CP932 or UTF-16LE. ADO supports partial and line reads with a byte cursor, configurable line endings, SkipLine and CopyTo with charset conversion. The DOM supports local load/loadXML, parseError, node navigation, text and attribute edits, element/text/CDATA/comment creation, cloning, append/insert/replace/remove with retained node handles, tag queries and child, parent and descendant paths with position, last(), attribute presence and equality predicates. Lists keep their original membership. A list containing a removed node retains its previous snapshot. DTDs, external references, validation and async DOM loads are disabled. ActiveX has no embedded native UI. |
| `resourceRW.dll` | `ResourceReader` enumerates PE types, names and languages and reads text, octets and files. `ResourceWriter` stages changes until close. | Repacking requires an unsigned image with a dedicated non-executable `.rsrc`. If the staged directory would exceed its original capacity, `close()` silently discards the whole batch and releases the writer without scheduling a write. Other errors propagate. ResourceIconImage and ResourceIconGroup exchange ICO/CUR and group directories. ResourceVersionInfo updates fixed fields, translations and localized strings. Group slots need separately supplied image payloads. |
| `ScriptsEx.dll` | Script reflection and structure helpers. | — |
| `json.dll` | JSON parsing, serialization, loading and saving; Japanese game-script extensions. | Plain values, arrays and dictionaries; callable/cyclic objects are not serializable. |
| `toml.dll` | Loading and decoding TOML documents. | `Scripts.tomlDecodeFromStorage`. |
| `csvparser.dll` | CSV document parsing. | — |
| `lineparser.dll` | Line-by-line text parsing. | — |
| `dirlist.dll` | Directory listings and file metadata. | Access is limited to the game's resource namespace. |
| `varfile.dll` | In-memory binary files and image loading from those files. | — |
| `saveStruct.dll` | Array `save2`, Array and Dictionary `saveStruct2` / `toStructString`, and `Scripts.toStructString`. Typed expressions support sorting, indentation, constant containers, hidden members, CP932 or UTF-8, and LF or CRLF. | Cycles, excessive nesting, lossy encoding and oversized documents fail before the atomic write. |
| `fstat.dll` | Scoped listing, folder selection, search, checksums, copy, export, temporary names, file times, DOS attributes and truncate up to 64 MiB. | The fast modification-time pair uses Unix seconds as in k2. Date objects use milliseconds. ROM metadata changes use a per-client cache and survive only for the session if that cache is read-only. Directory changes never affect the host process. |

### Graphics and text

`Layer.loadImages` applies RGB keys, first-row adaptive keys (`clAdapt`)
and opaque alpha mattes (`clAlphaMat`) in the shared image pipeline.
`clPalIdx` requires original indexed PNG or BMP samples. A keyed load
publishes an independent image, leaving the unkeyed asset cache intact.

On the opaque face, `holdAlpha` preserves destination alpha for text, normal
stretch/affine blends and axis-aligned transformed RGB copies. The alpha face
writes both planes. Oblique RGB replacement still requires a coverage mask.

| Plug-in | Available features | Restrictions |
| --- | --- | --- |
| `layerExImage.dll` | Brightness/contrast, colorization, HSL adjustment, noise, white noise and Gaussian blur. | Only these image operations are available. |
| `layerExRaster.dll` | Clipped sine-wave row copying with `copyRaster`, including in-place overlap. | A self-copy reads from left to right, so a right shift repeats the leading pixels. Uncovered pixels keep their previous values. |
| `layerExDraw.dll` | `GdiPlus` Appearance pens (width, compound bands, centre, inset, outset, left and right alignment, dashes, caps, adjustable arrows, joins) and brushes (solid, 53 hatch styles, multiple ordered texture brushes, linear and path gradients with independent focus scales, gamma correction, blends and preset colours), every `Path`/Layer figure, `Matrix`, `PointF`, `RectF`, `Image`, `Font`, `drawString`/`drawPathString`/measurement, image draws from images, files or layers, `Image.RotateFlip`, transforms, smoothing modes, exact ARGB region scans and BMP/PNG/JPEG/GIF/TIFF saves. | Bold and italic use available faces with synthetic fallback. Font leading uses OS/2 cell and typographic metrics. Image flags and format describe the decoded 32-bit ARGB bitmap. Physical density comes from PNG, BMP or JFIF headers, with a 96 dpi fallback. Decorative hatches approximate the native patterns. Save options include rotate/flip (both transform and tansform), BMP, PNG and TIFF depths 1/4/8/24/32, JPEG quality and progressive scans, GIF87a/89a and interlace, and TIFF LZW, PackBits, uncompressed or bilevel CCITT Group 3/4. Unsupported format/option combinations raise an error. Open asymmetric compound bands follow the drawing direction. Cusps and overlapping end decorations may differ. Layer recording retains drawing commands and reapplies the view on replay. `saveRecord` writes EMF+ Only streams through the shared [metafile codec](../crates/crysirror-image/src/vector_record/emf/mod.rs). Paths, brushes, strokes and transforms remain separate drawing commands. Textures embed their pixels without storage names. `loadRecord` and `GdiPlus.Image` read EMF+, common plain EMF records and legacy PNG recordings. The portable GDI reader supports mapping and graphics state, clipping, paths and shapes, pens, brushes, text and embedded DIB transfers including alpha and colour keys. EMF+ retains SourceCopy compositing, including transparent samples. Translated and anisotropic pens and custom line caps are lowered to transformed strokes and paths on import. `DrawString` supports horizontal, RTL and vertical layout. `DrawDriverString` resolves explicit glyphs or character codes through the game font library. Clip paths and binary regions retain their transforms, offsets and combine operations. The eleven MS-EMFPLUS image effects use the shared image worker. Re-export embeds the resulting bitmap. Curved gradient boundaries use flattened contours. Loading replaces the recording after successful replay and returns false as in the DLL. Dual files replay EMF+ and the GDI spans selected by GetDC. Embedded transfers support affine source transforms, parallelograms, monochrome masks, ROP2 and ROP3, logical palettes and partial scans (including RLE4, RLE8, JPEG and PNG). GDI regions, flood fills, gradient meshes, flattened and widened paths, compact text and multiple text runs use the shared vector recorder. EMF+ raw images support indexed, packed, grayscale, RGB, ARGB, premultiplied and CMYK samples. Source-dependent operations require embedded pixels. Pattern operands in three-input operations use the solid colour or hatch foreground. EMF+ export flattens destination-dependent operations. With `updateWhenDraw` enabled, a script override of `Layer.update` receives the four drawn bounds after image publication. Clear, load and replay call it without arguments on success. |
| `layerExVector.dll` | The same `GdiPlus` classes with layerExVector's members and defaults, `drawStringArea` with character, word, smart or ellipsis layout and cluster spacing, `GdiPlus.loadFont`/`unloadFont`. | `getRecordImage` returns an independent image when recording is enabled. Word breaks use whitespace. |
| `layerExGdiPlus.dll` | `Layer.Pen`/`Brush`/`Font` and `drawEllipse`, `fillEllipse`, `drawLine`, `drawRectangle`, `fillRectangle`, `drawBezier`, `drawBeziers`, `drawString`, `drawImage`. | Images are drawn at pixel size. |
| `layerExAgg.dll` | `AGGPrimitive` SVG primitives (the AGG 2.3 SVG subset) with layer and primitive position, scale and rotation. | SVG elements and attributes outside that subset are ignored, as natively. |
| `layerExPerspective.dll` | `perspectiveCopy`. | — |
| `layerExCairo.dll` | Loads; the plug-in has no script members. | — |
| `layerExBTOA.dll` | `clipAlphaRect`, `copyRightBlueToLeftAlpha`, `copyBottomBlueToTopAlpha`, `fillAlpha`, `overwrapRect`, `copyAlphaToProvince`, `fillByProvince` and `fillToProvince`. | — |
| `shrinkCopy.dll`, `shrinkCopy.tpm` | `Layer.shrinkCopy` area-average reduction and `Layer.shrinkCopyFast` integer reduction. | Supports explicit linking and TPM autoload. |
| `layerStwCopy.dll` | `stitchWrappedCopy` wrapped row copies. | — |
| `GlitchEffect.dll` | `glitchCopy` and `doGlitch` block/line displacement with channel splitting. The `glitch` transition (rows switch to the new image as it progresses), `fadeglitch` (one image glitches while fading to or from `color`; `nofade` keeps colours) and `loopglitch` (finishes at its first update without drawing, as natively). | Without `seed`, and in transitions, the pattern differs from run to run, as natively. `fadeglitch` with `fadein` needs a source layer. Transition sources must match the destination size. |
| `PackinOne.dll` | The bundled members listed for the plug-ins above, data-pack and octet storage functions including flag 1 keyed digests, `Layer.fetchImageSize`, `System.waitForAppLock` and `System.setDpiAwareness`. `SliceLayer` and its loader. `System.commandExecute` runs nothing and reports `status` `"failed"`. | TemporaryFiles releases registered save files and empty directories on invalidation or teardown. Cleanup uses names and provider creation times, without OS handles. |
| `textrender.dll` | `TextRenderBase`, styled text layout, ruby, width measurement and rendering callbacks. | — |
| `addFont.dll` | Registering fonts supplied with the game. | — |
| `msdfrender.dll` | `makeGlyphSDF`, `makeGlyphMSDF`, `makeBitmapFromProvince`, `operateGlyphToProvince`, `getAscentHeight`, `copyGlyphByColorTable` and `Scripts.makeColorTable`. | None known. |
| `psbfile.dll` | PSBFile/PSBValue access and `psb://` image resources. | Does not enable every animation format that uses a PSB container. |
| `psd.dll` | `PSD` documents: layer pixels, masks, names, types, blend modes, groups, guides, slices and layer comps; `psd://` layer images for `Layer.loadImages`. `getBlend` crops a merged preview or composites nested RGB layers with masks, clipping, isolated and pass-through groups, separable and HSL blend modes, curves, color balance, channel mixer, hue/saturation, invert, threshold, posterize, levels, legacy and descriptor brightness/contrast, exposure, selective color, vibrance, black-and-white tint, classic RGB/grayscale gradient maps, version 2 and 3 photo filters, embedded CUBE, 3DL, baked LOOK tables and supported ICC profiles, solid RGB, gradient and pattern fills and document-aligned dissolve. Raster layers support shadows, glows, color and pattern overlays, bevel and emboss with directional lighting and pattern texture. Smart objects prefer cached layer pixels. Without those, raster, PSD, PSB, SVG, PDF and Illustrator sources use the placement quad, a bicubic envelope mesh with quilt slices or a sampled warp preset. PDF-compatible AI and PDF use the selected page on a transparent surface. Legacy Illustrator and EPS use a numeric path and paint subset without executing PostScript. The fallback applies the enabled smart filters with their blend settings, then mixes the stack through FEid/FXid mask coverage. Filters include blur and sharpening, noise, rank filters, channel curves, HSB/HSL, halftone and cell patterns, oil paint, clouds, fibres, lens flare, wind, tiles, extrusion, custom convolution, shear, perspective and puppet meshes, and sparse Liquify grids. Displacement maps use the same scoped relative asset resolver as external placements. Gradient maps and fills support document-aligned ordered dithering. | Adjustment layers have no standalone pixel image. The client can bind relative smart-object assets beneath the document directory, up to 128 files and 64 MiB. Absolute paths, traversal and missing assets require cached pixels. Unknown filters and unsupported artwork require a rendered preview. PDF input is limited to 32 MiB, legacy Illustrator to 8 MiB, and both surfaces to 16 megapixels. Legacy artwork omits text, patterns and general graphics state transforms. Large filter neighborhoods use a sampled grid. Mesh filters use piecewise linear interpolation. Procedural effects approximate Photoshop using a repeatable seed. Named masks take priority over the first available mask. Preset geometry, mesh subdivision, lighting, blur, colour and pattern sampling can differ. ICC lookup samples RGB profiles, Lab abstract profiles and RGB device links with 8-bit or 16-bit LUTs on a 33³ lattice. |

### Movies, animation and sound

`WaveSoundBuffer.position` and `samplePosition` seek the active voice through
the host seek receipt. Changing `frequency` uses its live playback rate
(0.125× through 4×). The native 60 ms timer controls fade delay, volume steps
and completion. `stopFade` applies the target immediately.

| Plug-in | Available features | Restrictions |
| --- | --- | --- |
| `fftgraph.dll` | Fire and LCD spectrum graphs from playing audio, with peak hold and decay. | Source decoding and rasterization run on shared workers. |
| Kirikiri Z GPU mode (core classes, kzgpu) | `Canvas` (`draw`, `clear`, `fill`, `drawTexture`, `drawTransition`, `drawTextureAtlas`, `draw9Patch`, `drawMesh`, `drawText`, `capture`, `save`/`restore`, effect, mask and stencil clips, every property), `Texture` (file, Bitmap, copy, blank and mipmap chain forms, 9-patch, gray and alpha formats, power-of-two padding, `copyRect`, `setDrawSize`, stretch and wrap modes), `Offscreen`, `ShaderProgram` (uniform, sampler and attribute properties), `VertexBuffer`, `VertexBinder`, `Matrix32`, `Matrix44` and `GLCompositor` (`capture`, `drawLayer`, `copyLayer`, screen size, unpremultiply). One worker submits draws in order to the host's GPU program device, which runs the built-in programs and script GLSL with the device blend, stencil, scissor and culling state; hosts without one use a CPU reference device for the built-in programs. 2D mesh plug-ins (`LivLivPlayer.render`) draw into the innermost drawing Canvas with its matrix, clip rectangle and stencil clip. | Vita and Switch require the exact [offline Canvas shader package](CONSOLE_SHADERS.md#canvas-glsl-es) for script GLSL. Missing script programs fail visibly. `Canvas.drawText` supports bold, underline, strikeout and mixed bitmap/outline runs. Non-increasing authored mip levels retain their requested sizes on CPU and are resampled to physical GPU levels through 1×1. `VertexBuffer.lock` returns a client-local integer token for ported native writers. `unlock` publishes edits and retires the token. `nativeHandle` and raw pointer access are unavailable. `Matrix32.transform`, `Matrix44.mulVector` and `Matrix44.project` write their outputs to the original TJS argument registers. `Window.GPUDrawDevice` and `Window.OGLDrawDevice` share the output window’s Canvas service. They support deferred createCanvas, onInit/onDraw/onDone, resumeOnDraw, window, canvas and a scene texture captured below the output. The desktop presenter can capture a live transition, puppet or persistent layer by omitting the device output from a frozen frame when a layer snapshot cannot represent it. Device interface and native presenter pointers remain unavailable. |
| `krkrgles.dll` | `GLESAdaptor.capture`, texture snapshots, layer copies, affine drawing, blend modes, rectangular clipping and optional unpremultiplication on a shared image worker. | Callbacks need resident sources. Nested effect and mask groups, stencil thresholds, channel LUTs, color, noise and blur use shared CPU filters. Noise samples, blur edges and premultiplied colors can differ. No raw GL or recursive capture. |
| `clipfile.dll` | CLIP reads ordered layers, masked regions, previews and clipping groups including pass-through folders. CLIPWriter edits metadata, adds and removes leaf layers, writes rectangular RGBA tiles using the template grid, refreshes thumbnails, replaces previews and resizes mip chains. | Native targets with SQLite. Resizing discards old pixel payloads. Contrast, levels, saturation, lightness, color balance, posterization and gradient maps use approximations. Gradient maps accept sampled RGB tables and integer stops. Unknown layouts report an error. |
| `krkrlive2d.dll` | `Live2DDevice`, `Live2DModel` and `Live2DPlayer` load Cubism model3 settings or a ZIP, clone models, evaluate motions and expressions, adjust parameters and parts, and draw into a GLES capture. | Independent groups crossfade in seconds. `diff` and `Idle` default to relative curves. Script offsets support additive and multiplicative modes. Named motions and expressions load on demand from `motions/` or `expressions/` and then the model directory. Nested groups use shared offscreen mesh passes. ArtMesh user data tagged with `mosaic` drives `isMosaicModel` and masked screen-space sampling. `setMosaicParam(x,y)` sets positive cell dimensions of at least one pixel (default 16×16). No proprietary driver packages. |
| `krkreffekseer.dll` | `EffekseerDevice`, `EffekseerEffect` and `EffekseerPlayer` load SKFE and EFKE effects, resolve textures, models and curves, advance particles, handle triggers and submit orthographic mesh batches. | No sound playback, custom materials, lighting, distortion or scene depth sampling. |
| `krkr_richtext.dll` | `RichText` (font registration, collections, locales, constants) with `Style`, `Appearance`, `Layout`, `ParagraphLayout`, `StyledLayout` and `TextureAtlas`; the Layer methods `drawTextEx`, `drawParagraph`, `drawStyledText`, `drawTextLayout`, `drawParagraphLayout`, `drawStyledLayout`, `drawRectEx`, `useCache`, `clearCache`, `setCacheMaxSize`; and `RichTextRender` with TextRender escapes, `onEval`/`onLabel`/`onGetGraphSize`, characters, reveal timing and links, all through [`crysirror-richtext`](../crates/crysirror-richtext/README.md). Font registration suspends until the face is published. | Colour (bitmap/COLR) glyphs are not drawn. |
| `krkrlivliv.dll` | `LivLivPlayer` with the whole class of the original: v3/v4 packages (ZIP rooted at the shallowest `model.json`, or a folder), keyforms, the idle, talk and action motion, expressions, toggles, touch and poke reactions, full-body rigs, soft parts, hair and chain physics, anchors, hit tests on the drawn shape and the watermark. Each frame is a `crysirror_image::mesh2d` batch painted in place in the innermost drawing GPU-mode `Canvas` or the active `GLESAdaptor.capture`; clones share pictures and copy the tuning. | The text watermark needs `Window.mainWindow` (it is drawn with a Layer font); `restoreTextures` has nothing to restore, as textures stay in host memory. |
| `krkrthreepp.dll` | `Threepp` scene graph, box, plane and sphere meshes, layer textures, perspective and orthographic cameras, ambient and directional lights and a depth-tested `GLRenderer` capture. | Diffuse, Phong and direct GGX shading support emission and triangle wireframes. No environment maps, VRM import, skinning or programmable shaders. |
| `krwic.dll` | GIF, ICO and TIFF input and single-frame GIF/TIFF output through shared image codecs. | No system WIC plug-in discovery. |
| `tftSave.dll` | Save and read pre-rendered fonts, edit origin and advance fields, and use single-character `drawGlyph`, `renderGlyph` and `setGlyphInfo`. | BMP scalar values. Glyphs use the authorized font face and resident layer alpha or a 65-level coverage octet. Windows charset fallback is unavailable. |
| `krdstheora.dll` | Ogg Theora playback through VideoOverlay. | Uses the shared decoder. |
| `layerExAVI.dll` | `openAVI` records DIB. `openCompressedAVI(path, fps)` waits for an engine dialog offering MJPEG (default, quality 90), WMV3 (quality 80 on supported dimensions) or Cancel. A granted WAV capture already started on the same layer adds explicit PCM mix options. A running source contributes frames from codec confirmation until either stream closes or the interval ends. A stopped source contributes captured frames from time zero, excluding unused WAV padding. Cancel returns false and leaves no new recording. `recordAVI` preserves frame positions. | The chooser offers built-in codecs. The WAV methods require a capture grant and write a single raw PCM interval without a RIFF header. |
| `videoEncoder.dll` | `open`, `encodeVideoSample` and `close` write [WMV3 in ASF](../crates/crysirror-video/README.md#recording) using the layer dimensions, `videoQuality` and the configured time base. | Video only. Repeated and translated blocks use P pictures with exact-match motion search. `secondPerKey` limits keyframe spacing. The soft target is 1/30 of the source bit rate. |
| `flashPlayer.dll` | Shared Ruffle player with open, clear, timeline control, layer drawing, frame callbacks, input and PCM output. | Requires the desktop Flash feature. `krflash.dll` exposes SWF movies through VideoOverlay with an independent worker, timeline control, pointer input in overlay mode and PCM output; `fscommand(command, args)` reaches the overlay's `onCallbackCommand(command, arg)`. krkr2 dec49af97e174d31059c3ccd7efc700ba3c6b788 `kirikiri2/trunk/kirikiri2/src/core/visual/win32/krflash/krflashmain.cpp` exports only `GetVideoOverlayObject` and `GetAPIVersion`, so the plug-in adds no TJS members. No browser or external ActiveX container. |
| `gameswf.dll` | `SWFMovie` with `load`, `update`, `notifyMouse`, `play`, `stop`, `restart`, `back`, `next` and `gotoFrame`, and `Layer.drawSWF`, on the shared Ruffle player. The movie advances only through `update(ms)`, by at most one frame per call with the gameswf remainder rule, and `update` returns whether the 0-based frame changed. `gotoFrame`, `back` and `next` clamp to the timeline and stop; `restart` plays from frame 0. `drawSWF` composites the movie over the layer at a uniform scale from the origin, without the stage background. Archive member names throw, as `TVPGetLocalName` does, and a missing movie is logged without throwing. | Requires the desktop Flash feature. The movie is silent, as the plug-in registers no gameswf sound handler. Names resolve through the storage search; the original reads only local files. `drawSWF` scales the stage-sized frame rather than rendering the vectors at the layer size. Outside a resumable script, `update` reports the frame the worker last presented. |
| `krmovie.dll` | `VideoOverlay.prepare` checks AVI video tracks through the shared [AVI reader](../crates/crysirror-video/README.md#riffavi). Segment loops post `perSegLoop` after rewinding. AVI audio ordinals work with `selectAudioStream` and `enabledAudioStream`. | RIFF and AVIX playback includes DivX 3–6, Xvid, PCM, G.711, ADPCM, MPEG audio, AAC-LC, WMA and AC-3. Unknown video codecs fail during preparation. |
| `extNagano.dll` | `zoomfade` with centered scaling and a byte-domain dissolve. | On the WGSL renderer. `zoom1` defaults to 100% and `zoom2` to 200%. |
| `krglhwebp.dll` | WebP load and saveLayerImage. Native hosts use libwebp with all 27 krglhwebp WebPConfig fields plus qmin and qmax. The drawing preset starts at quality 100. | Web uses Rust codecs for lossless and lossy encoding. The lossy encoder supports quality, method, size and PSNR targets, alpha quality, segments, SNS, filter controls and exact RGB. Other non-default overrides raise an error. The surface budget is 64 MiB. |
| `getSample.dll` | Play-cursor amplitude for voice lip sync, including compressed voices supported by the shared audio decoder. | Reads a bounded PCM window on a worker. The first query can return zero while awaiting the decoded samples. |
| `DrawDeviceD2Dm.dll` | Presents an additional primary layer through `viewState`. Supports destination rectangles, window zoom, visibility, opacity and layer-manager order. | Rectangle mode 0. The shared renderer controls texture filtering. Exchanging an additional view root during a transition is unsupported. |
| `DrawDeviceForSteam.dll` | `DrawDeviceForSteam` presents through the shared retained-layer renderer. | Steam API state is handled separately by `krkrsteam.dll`. |
| `AlphaMovie.dll` | AJPM alpha-video playback. | Other alpha-video layouts are not implied. |
| `layerExMovie.dll` | RGB movies, looping, playback status and `openMovie(name, true)` with color on the left and blue-channel opacity on the right. | Resizing the destination does not rescale the movie. |
| `motionplayer.dll`, `motionplayer_nod3d.dll`, `emoteplayer.dll` (M2 Motion) | M2 motion resources and layer attachment, neutral-color clears, timed player color, immediate scoped parameter writes, Player motion selection and deferred EmotePlayer clip selection; `play` with `PlayFlagForce`, `PlayFlagChain`, `PlayFlagAsCan` and `PlayFlagStealth`; several `metadata.timelineControl` timelines at once (main and difference, `TimelinePlayFlagParallel`/`TimelinePlayFlagDifference`), `setTimelineBlendRatio`, `fadeInTimeline`/`fadeOutTimeline` and the timeline and variable queries; `EmotePlayer.setVariable` transitions (time in 1/60 s frames, E-mote easing); hair, bust and parts physics with `startWind`/`stopWind`, `setOuterForce` and the physics scales; `maskMode` alpha (continuous mask coverage) or stencil (0.5 cutoff), with stencil wipes applied to both sampled sprites and mask coverage, composite writers unioned per scope and nested inside/outside masks intersected through offscreen passes. Script physics rules can replace or reset bust, hair and parts controllers. Both `queing` and `queuing` control the shared timeline transition queue. Player dictionaries restore motion, clock, speed, outline string, variable tweens, active timelines and blend queues. Optional `crysirrorPhysics` and `crysirrorPhysicsRules` fields preserve controller state and custom rules. The active clip dispatches onAction(action, layer) and onSync() for crossed frame keys, including nested type-3 source windows, offsets and loop wraps. skipToSync seeks active tracks without replaying skipped actions. | Join retains compatible joinTarget frames and emitters within a model. Cross-model Join matches layers by type, resolves atlas names against the destination and carries live particle state across the switch. Child clips match by object and motion, then motion name, then emitter slot. An unavailable clip drops the particle. The destination seek time does not age transferred particles. Player coordinates, scale and rotation tween in frame units. Layer setters edit the evaluated pose before child transforms. Getters use the last published pose or a read-only evaluation before first draw. Duplicate layer labels resolve to the last node, and setters expire with their playback instance. Source lookup exposes textures and atlas icon regions as Bitmaps. The original player stores an outline string without a drawing grammar. The portable renderer accepts `edge`, `true`, a positive width up to 16 canvas pixels or `#RRGGBB` for an approximate silhouette within the puppet geometry budget. Unknown strings round-trip without drawing. Child action and sync events track crossings between evaluated parameter values, including reverse movement. Intermediate turns within one progress call are not sampled. Feedback reprojects the previous pose once with the authored decay and bounds. It excludes unrelated framebuffer contents and older echoes. Buffered darken, overlay, hard light, colour dodge and mosaic use the shared puppet blends. Texture payloads accept raw, RL, zlib, Deflate, LZ4 and recognized encoded images with matching dimensions. |
| `wuvorbis.dll` | Vorbis playback and seeking. | Native gain, ReplayGain and PCM-format command-line overrides are unavailable. |
| `wumsadp.dll` | Microsoft ADPCM WAVE playback through the shared decoder. | Other ADPCM formats are not implied. |
| `kropus.dll` | Opus playback and seeking. | Native gain and PCM-format command-line overrides are unavailable. |
| `wvdecoder.dll` | `WaveSoundData.F32` and `WaveSoundData.S16`: `open`, `close`, `getSample`, `setSample`, `channels`, `frequency`, `samples`, `totalTime`, `format`, `foreach`, `getLipSync`, `makeThumbnail`, `save` and `rawdata` (an opaque token for `OscLoop`). | Sounds longer than 16 Mi frames do not open. |
| `wumultitrack.dll` | `.mtrk` (`dir/a|b|ID.mtrk` track files, or a TAB list of `name, path, flag`) and `.mchx` (`channel`, `source`, `track`, `volume` over one multichannel source) multi-track music, each track an independently gained stem of one voice. `setMultiTrackMask(id, tracks, gain, time)` fades tracks linearly; `setDelayMultiTrackMask(id, positions, [tracks, gain, …], time)` waits for the first listed sample position; `rebindMultiTrackID`, `multiTrackOpenCallbacks` (called with id, storage, track count, names and aliases) and the gain-callback functions. | `.mchx` output is mono or stereo, and Opus sources must be mono or stereo. WaveSoundBuffer `filters` cannot be combined with multi-track music. |
| `gamepad.dll` | `GamepadPort` samples up to four host controllers at initialize and update. | Each sampled pad exposes its ID, axes, buttons and write-only [leftVibration and rightVibration](https://github.com/krkrz/gamepad/blob/567f7a3eccef00de1ad3bf5f22e7d7d528e5de42/Main.cpp#L295-L315). Strength is clamped to 0–1. The desktop player routes those to the strong and weak motors on supported gilrs devices. Unsupported hosts accept writes silently. |
| `wfBasicEffect.dll` | `WaveSoundBuffer.DelayEffect`, `StkFreeVerb`, `GraphicEqualizer`, `GainLimit`, `MathAbs`/`MathConstAdd`/`MathConstMul`, `RingModulation` and `Vocoder` filters with the `Osc*` carrier generators (sine, noise, Blit/BlitSaw/BlitSquare, modulate, mix, filter, const), including the `extend` tail after the sound ends (the voice effects of `voiceeffect.tjs`). | Changed filters are prepared on a worker before play or during playback, with the current cursor retained. `OscLoop` needs `wvdecoder.dll`. Unseeded `OscNoise` uses a fixed seed. |
| `wfTypicalDSP.dll` | `WaveSoundBuffer.WaveDSPFilter`: RBJ, Butterworth, Chebyshev I/II, Elliptic, Bessel, Legendre and custom pole/zero designs, all four filter structures, `setParams` and `getParamInfo`. | Live changes replace the prepared sound at the current cursor. Connected IIR parameter changes interpolate for the requested sample frames (default 1024, maximum 65536). The worker anchors the transition at the observed cursor, so late publication can skip its beginning. |

### Transitions and windows

| Plug-in | Available features | Restrictions |
| --- | --- | --- |
| `messenger.dll`, `msgreceiver.dll` | Send and post messages, copy-data events, registration and stored window identifiers. | Only windows in the same session participate. |
| `windowExProgress.dll` | Progress widgets with message updates and cancellation. | Uses the host event loop. |
| `clipboardEx.dll`, `clipboardExFixAsText.dll` | Presenter Unicode text, per-client TJS and bitmap snapshots, format queries and watcher notifications. | Private formats stay in the current client. |
| `krkrsteam.dll`, `dmmcloud.dll` | Offline startup and service detection. | No Steamworks or DMM cloud provider. |
| `menu.dll` | Menu bars and modal `popup` and `popupEx` through shared client context menus. `popupEx` returns the selected script object or void on dismissal. | Layer assets and resident bitmap previews appear in scene menus, including checked and unchecked variants. Numeric Win32 handles are retained as script values only. |
| `win32dialog.dll` | Message boxes and modal Header/Items templates with control IDs, dialog-unit geometry, static text, push buttons, radio buttons, checkboxes, multiple edit fields, password masking, read-only text, list and combo selection, sliders and command callbacks. | Selection controls cycle through their items. Layout uses the project font. Native custom classes, owner drawing and binary resource templates require a separate decoder or renderer. |
| `extrans.dll`, `extNagano.dll` | `wave`, `mosaic`, `turn`, `rotatezoom`, `rotatevanish`, `rotateswap`, `ripple` and the Nagano `scanline`, `rgbfade`, `spin` effects. | Requires a renderer with scanline support. |
| `kaichoTrans.dll` | `blur` and `dim` transitions. | — |
| `k2compat.dll` | `Window.TouchMouse` forwarding of touch handlers to mouse handlers and a hidden `System.ModelessOwnerWindow`. | The engine itself raises no touch events. |
| `windowEx.dll` | Modeless windows share one host canvas with independent origins, clipping, stacking, close queries, menus and input. Decorated secondary windows have draggable captions and resize borders. Message hooks cover keyboard, client and non-client pointers, movement, activation and close. | Positions are logical canvas pixels. No additional OS windows, foreign HWNDs, system menus or raw scan codes. |

An unavailable plug-in function produces an error naming the interface or method.
A DLL being present in the game folder does not add that functionality.

## Launch options

The player uses the game's normal startup scripts and disables the optional
Windows developer console by default. You do not need to extract XP3 archives
or write a bootstrap project.

Desktop networking and capture are opt-in. Grant outgoing HTTP origins with
`--allow-http-origin`. The independent `--allow-loopback-http-port 0` grant
allows an ephemeral port on `127.0.0.1`. A nonzero grant selects a specific
port. For recording, `--audio-capture-file` supplies a replay source and
`--allow-audio-capture` grants access to the capture device.

For installed-game launches, the selected game directory is published as virtual
media labelled with the executable's stem. `Storages.searchCD` can find this
label; its returned drive routes back into that scoped game directory. This
mapping does not require an optical drive. Unregistered labels remain absent.

For desktop launches from a named EXE, detection keeps that selection. When a
KiriKiri wrapper references an adjacent `KrkrPatch.json`, the adapter reads
the declared `gameExecutableFile` within the game directory and reports both
names. The launch plan also mounts the listed plain XP3 overlays. For
`arc://`, `archive://` and `psb://` requests enabled in the manifest, the first
archive containing the full member name supplies the read. `patchNoProtocol`
enables the same lookup for relative names. A missing member falls through to
the game's normal lookup. The player logs the first selected override, and
`CRYSIRROR_KRKR_TRACE_STORAGE=1` logs each selection.

This applies to EXEs recognized as manifest launchers. The current scope is
XP3 sources and exact member paths. Folder overlays and additional media
types require their own compatibility work.

The matching KariCHSR18 distribution selects `karigurashi.exe` from the
game directory. The launch plan resolves `kari.exe` with the wrapper's
Simplified Chinese argument. Installations shipping the matching local
Steam API provider can use the scoped startup facade for AppID 4204940.
Other launchers use their reported startup capabilities.

The inspected Prumai Wars install uses the shared rotating Adler-XOR XP3
reader. The launcher registers its verified archive-only `prmi.tpm` and
recognizes the reviewed Simplified Chinese patch for host font selection.
At startup, `Plugins.link("krflash.dll")` uses the built-in SWF player when
available. On builds without SWF playback, the launcher allows registration
only if the bundled DLL matches the reviewed revision.

Fonts, save locations, window behaviour and SMB/NFS game paths are described in
the [desktop guide](DESKTOP_API.md). See [all supported engines](NATIVE_ADAPTERS.md)
for other game formats.

PackinOne bookmarks can include a captured layer as a JPEG or PNG preview.
The desktop player reads previews from the game's Save mount, including JPEG
bookmarks with APP11 records and PNG bookmarks with a tjSs record. A slot
written without an image retains its saved state; a subsequent in-game save
with thumbnails enabled records the current scene.

Classic BMP bookmarks keep the thumbnail as the BMP prefix. Reads such as
`Scripts.evalStorage(name, "o" + size)` start at the original payload byte
offset and decode the following native text stream. Scaled captures use the
current Canvas pixels for a new thumbnail.

For bookmark comments, KiriKiri edit dialogs honor the script's
`EM_SETSEL` selection in UTF-16 code units. A game can preselect the
existing note so the next text commit replaces it. Clicking places the
caret, dragging selects a range, and Shift with the arrow keys extends
the selection. Confirm passes the edited string back to the game.
Cancel discards the edit.

`System.confirm` presents a shared modal dialog with Yes and No and resumes
the running script with the chosen result. No is initially focused and
Escape selects No. KiriKiri Z `Rect` supplies signed edges, sizing, offsets,
clipping, union and containment for game scripts and font ink bounds.
