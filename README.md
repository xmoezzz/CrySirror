<p align="center">
  <img src="icon/crysirror.svg" width="160" height="160" alt="CrySirror logo">
</p>

<h1 align="center">CrySirror</h1>

<p align="center">A data-driven Rust 3D engine with JS/TS scripting, native VN compatibility and MCP tools.</p>

CrySirror provides shared rendering, physics, animation, audio, text, UI and asset
systems for building games. Scenes and behaviours can be described as data or
controlled through Rust and JavaScript/TypeScript APIs. The desktop host uses
**wgpu + winit**, targeting Windows, Linux and macOS.

[Pre-release downloads](https://github.com/xmoezzz/CrySirror/releases/tag/pre-release) · [Packaging](docs/NATIVE_PACKAGING.md)

## Capabilities

| System | Features |
| --- | --- |
| 3D rendering | PBR/HDR, image-based lighting, local lights and shadows, fog, SSAO, TAA, bloom and tone mapping. |
| Ray tracing | Hardware ray queries, dynamic BLAS/TLAS, alpha-tested shadows, soft shadows, glossy reflections and diffuse GI on supported devices. |
| World and animation | Entity hierarchies, transforms, skeletal animation, blending, animation graphs and level sequences. |
| Physics | Rapier 3D rigid bodies, colliders, CCD, joints, character control, queries and collision events. |
| Visual effects | Modular CPU/GPU particles, sprite/mesh/ribbon rendering, sub-emitters and flipbooks. |
| 2D and UI | Retained layers and canvases, transforms, clipping, blending, filters, transitions, widgets and menus. |
| Text | Font resources/fallback, shaping, bidi, rich text, ruby, vertical layout, outlines/shadows and typewriter reveal. |
| Audio | SFX pools, music streaming, buses/ducking, fades, 3D spatial processing, acoustic BVHs, HRTF, reverb and early reflections. |
| Assets | glTF/GLB, FBX, PMX and VRM import; archive mounts, native image/audio/video codecs and asynchronous preparation. |
| Scripting and tools | Boa + Oxc JS/TS lifecycle scripts, data-driven projects, profiling and MCP project operations. |

[Engine systems](docs/ENGINE_SYSTEMS.md) · [Rendering and frame pipeline](docs/FRAME_PIPELINE.md) · [Resource formats](docs/RESOURCES.md)

## APIs

Rust callers, JS/TS behaviours and native adapters use the same engine services
and engine-owned resources.

| Entry point | Documentation |
| --- | --- |
| Engine classes and commands — World/Entity, Layers/Canvases, Text, Audio, Physics and Vfx | [API reference](docs/api/api.json) |
| JavaScript / TypeScript bindings | [TypeScript declarations](docs/api/crysirror.d.ts) |
| Rust application lifecycle and public engine facade | [crysirror-engine](crates/crysirror-engine/src/lib.rs) |
| Machine-readable API schema | [api.json](docs/api/api.json) |
| MCP inspection, validation, editing, shader checks, trace, capture and packaging | [MCP tools](docs/MCP.md) |
| CrySirror Script v1 and offline TS/JS scene recipes | [Authoring guide](docs/AUTHORING.md) |

## Supported game engines

Select an engine to check detection rules and game compatibility in the
[Engine Wiki](docs/wiki/README.md).

| Ad–Cu | Cy–Maj | Mal–Rs | Ru–Yu |
| --- | --- | --- | --- |
| [ADV98V](docs/wiki/engines/adv98v.md) | [Cyberworks](docs/wiki/engines/cyberworks.md) | [Malie](docs/wiki/engines/malie.md) | [rUGP](docs/wiki/engines/rugp.md) |
| [AliceSoft System 1 to 3.0](docs/wiki/engines/system3.md) | [EAGLS](docs/wiki/engines/eagls.md) | [Marble](docs/wiki/engines/marble.md) | [SaiSys](docs/wiki/engines/saisys.md) |
| [AliceSoft System 3.5 to 3.9](docs/wiki/engines/system35.md) | [elf AI5, AI5WIN, AIWIN and AI6WIN](docs/wiki/engines/ai5win.md) | [minori](docs/wiki/engines/minori.md) | [ShiinaRio](docs/wiki/engines/shiinario.md) |
| [AliceSoft System 4](docs/wiki/engines/system4.md) | [EntisGLS / Entis GDS 1](docs/wiki/engines/entisgls.md) | [N-System](docs/wiki/engines/nsystem.md) | [Siglus](docs/wiki/engines/siglus.md) |
| [AmanatsuLocation](docs/wiki/engines/amanatsu.md) | [ExHibit](docs/wiki/engines/exhibit.md) | [N2System](docs/wiki/engines/n2system.md) | [Silky MES](docs/wiki/engines/silky.md) |
| [Aoi / AGS](docs/wiki/engines/aoi.md) | [Flash](docs/wiki/engines/flash.md) | [Naughty Dog / Uncharted](docs/wiki/engines/naughty-dog.md) | [SoftPAL](docs/wiki/engines/softpal.md) |
| [ArcGameEngine](docs/wiki/engines/arcgameengine.md) | [Ikura GDL](docs/wiki/engines/ikura.md) | [NekoSDK](docs/wiki/engines/nekosdk.md) | [SRPG Studio](docs/wiki/engines/srpgstudio.md) |
| [Artemis](docs/wiki/engines/artemis.md) | [Hot Soup Processor](docs/wiki/engines/hsp.md) | [NeXAS](docs/wiki/engines/nexas.md) | [SugarPot](docs/wiki/engines/sugarpot.md) |
| [AVG32](docs/wiki/engines/avg32.md) | [ILLUSION (AI2)](docs/wiki/engines/illusion.md) | [NScripter](docs/wiki/engines/nscripter.md) | [System-NNN](docs/wiki/engines/system-nnn.md) |
| [AZ System](docs/wiki/engines/azsystem.md) | [KaGuYa](docs/wiki/engines/kaguya.md) | [Pajamas](docs/wiki/engines/pajamas.md) | [Tmr-Hiro ADV System](docs/wiki/engines/tmrhiro.md) |
| [BGI / Ethornell](docs/wiki/engines/bgi.md) | [KID](docs/wiki/engines/kid.md) | [Pasture / Prison](docs/wiki/engines/pasture.md) | [TyranoScript](docs/wiki/engines/tyrano.md) |
| [Bishop / BSXX](docs/wiki/engines/bishop.md) | [KiriKiri / TJS / KAG](docs/wiki/engines/krkr.md) | [Propeller / Stuff Script Engine](docs/wiki/engines/propeller.md) | [Unity](docs/wiki/engines/unity.md) |
| [Bruns](docs/wiki/engines/bruns.md) | [LC-Script Engine](docs/wiki/engines/lcscript.md) | [QLIE](docs/wiki/engines/qlie.md) | [Visual Novel Maker](docs/wiki/engines/vnm.md) |
| [CatSystem2](docs/wiki/engines/catsystem2.md) | [Leaf](docs/wiki/engines/leaf.md) | [RealLive](docs/wiki/engines/reallive.md) | [Whale](docs/wiki/engines/whale.md) |
| [Circus](docs/wiki/engines/circus.md) | [Light.vn](docs/wiki/engines/lightvn.md) | [Ren'Py](docs/wiki/engines/renpy.md) | [WillPlus / AdvHD](docs/wiki/engines/willplus.md) |
| [CMVS / CVNS](docs/wiki/engines/cmvs.md) | [LiveMaker](docs/wiki/engines/livemaker.md) | [RFVP / FAVORITE View Point](docs/wiki/engines/rfvp.md) | [WOLF RPG Editor](docs/wiki/engines/wolf.md) |
| [Cocos2d](docs/wiki/engines/cocos2d.md) | [LUCA System](docs/wiki/engines/luca.md) | [RPG Maker 2000 / 2003](docs/wiki/engines/rpg2k.md) | [Yaneurao](docs/wiki/engines/yaneurao.md) |
| [Comic Maker](docs/wiki/engines/comicmaker.md) | [Lucifen](docs/wiki/engines/lucifen.md) | [RPG Maker MV / MZ](docs/wiki/engines/rmmv.md) | [YU-RIS / ERIS](docs/wiki/engines/yuris.md) |
| [CucumberEngine](docs/wiki/engines/cucumber.md) | [Macromedia Director](docs/wiki/engines/director.md) | [RPG Maker XP / VX / VX Ace](docs/wiki/engines/rgss.md) | [Yuka System](docs/wiki/engines/yuka.md) |
| [Custom Maid 3D 2](docs/wiki/engines/cm3d2.md) | [MAGES.](docs/wiki/engines/mages.md) | [RScript](docs/wiki/engines/rscript.md) | [Yuuki!Novel](docs/wiki/engines/yuuki.md) |
| [Custom Order Maid 3D 2](docs/wiki/engines/com3d2.md) | [Majiro](docs/wiki/engines/majiro.md) |  |  |

## Launch a game

Point the desktop player at the installed game folder or a file inside it.
CrySirror detects the engine and runs the game in place without extracting it first.

```sh
crysirror play "/path/to/game"
```

You can also play from an [SMB share](docs/DESKTOP_API.md#games-on-an-smb-share)
or [NFS export](docs/DESKTOP_API.md#games-on-an-nfs-export). Saves stay local.

To build from source, install Rust 1.95 or newer and your platform's graphics,
input and audio libraries. From the repository root, build the player and
launch a game or try the included demo.

```sh
cargo build --release --locked
./target/release/crysirror play "/path/to/game"
./target/release/crysirror run examples/desktop/systems.json --no-audio
```

See the [desktop guide](docs/DESKTOP_API.md) for launch options and headless rendering.

## Extract game files

Choose **Unpack Game…** in the desktop player, or use `unpack` to list the
available archives and then extract them to a new folder.

```sh
crysirror unpack "/path/to/game" --list
crysirror unpack "/path/to/game" -o "/path/to/game-unpacked"
```

See [Unpack game archives](docs/DESKTOP_API.md#unpack-game-archives) to select
individual archives, filter file types or convert images to PNG.

## Release builds

Pre-built binaries are available on the [Releases](https://github.com/xmoezzz/CrySirror/releases) page.

| Platform | Architecture |
| --- | --- |
| Windows | x86_64, ARM64 |
| Linux | x86_64 |
| macOS | ARM64 |
| Web | WebAssembly (wasm32) |
| PlayStation Vita | ARMv7 |
| Nintendo Switch | ARM64 |

Other platforms and architectures may also be supported by building from source,
including Android and iOS. See the [packaging guide](docs/NATIVE_PACKAGING.md)
for details.

[Documentation](docs/README.md) · [Architecture](docs/ARCHITECTURE.md)

## License

CrySirror-authored code uses MPL-2.0. Adopted and third-party components retain
their applicable licenses. See the root [LICENSE](LICENSE) and the notices
alongside each component's source.
