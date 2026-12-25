# Unity

[Engine Wiki](../README.md) · Adapter ID: `unity`

## Game status

| Game or project | Status and evidence | What the test reached |
| --- | --- | --- |
| AI Shoujo | Menu | Accepted the default world name and selected the first character. The player picker showed nine cards. A large library caused multi-minute pauses. World entry remains unverified. |
| Emotion Creators | Menu | The editor showed character cards. Loading a preset changed the current name. The 3D preview was missing with program draws both enabled and disabled. |
| Koikatsu Sunshine | Rendered | Captured the player at 1,100 frames. Progress beyond that capture is unverified. |
| Room Girl | Blocked | The recorded IL2CPP startup stopped during managed initialization before the title. |
| Summer Vacation Scramble | Blocked | IL2CPP startup stopped in the allocator initializer. |
| [Custom Order Maid 3D 2](https://vndb.org/v26900) | Separate adapter | Use the [dedicated adapter](com3d2.md) for the tested release. Generic Unity playback is unverified. |

## Which file do I open?

Select the game's `.exe` if the folder also contains Studio or a second
Unity player. Keep the matching `<name>_Data` directory next to it. The
detector distinguishes Mono via `Managed/Assembly-CSharp.dll` and IL2CPP
via `GameAssembly.dll` plus `il2cpp_data/Metadata/global-metadata.dat`.

```sh
./target/release/crysirror play "/path/to/Game.exe" --detect-only
```

## Does a bound Unity API mean it works in the game?

No. The Windows Mono 2018.2.21f1 audit
found a dispatch binding for all 6,449 audited internal calls. That audit
did not launch a game or establish handler parity. The separate bootstrap
and rendering tests cover named titles and scenes. Check the report for
your game and backend before treating an API or feature as verified.

The installed Mono cross-version audit
also records the exact 2017.4 Emotion Creators and 2019.4 Koikatsu Sunshine
manifests and the behavior checked for new bindings.

## Early standalone Mono

The three examined Mac frameworks have a binding candidate for every
internal call. Unity 1.2.2 declares 694, 1.6.1 declares 929 and 1.6.2
declares 925. The [Unity harness](../../../crates/crysirror-unity/README.md)
exercises selected behaviors through the original DLLs, including animation,
texture frames, camera clears and sampled border pixels. Authored scenes
also boot on 2.0.0, 2.1.0, 2.5.1 and 2.6.1.

The [Unity 2–4 checks](../../validation/unity-2-4-mono-2026-12-24.md)
cover 17 specific Mono frameworks. Their 36,505 internal-call declarations
all have binding candidates. Selected behavior tests include terrain height
edits, Animator parameters, callback dispatch and camera clears.

## Unity 5 standalone Mono

The [Win64 binding and behavior checks](../../validation/unity-early-mono-2026-12-24.md)
count declarations by module, MVID and MethodDef for each player. A
candidate has a handler. The unavailable column covers Android JNI
methods absent from the standalone registration tables. CrySirror raises
a managed exception for those methods. Hardware and player-specific
limitations are listed below.

| Framework | Declarations | Candidates | Unbound | Unavailable |
| --- | ---: | ---: | ---: | ---: |
| 5.0.4f1 | 3,392 | 3,392 | 0 | 0 |
| 5.1.5f1 | 3,542 | 3,542 | 0 | 0 |
| 5.2.5f1 | 3,790 | 3,790 | 0 | 0 |
| 5.3.8f2 | 4,325 | 4,179 | 0 | 146 |
| 5.4.6f3 | 4,541 | 4,395 | 0 | 146 |
| 5.5.6f1 | 4,991 | 4,845 | 0 | 146 |
| 5.6.2f1 | 5,466 | 5,320 | 0 | 146 |
| 5.6.7f1 | 5,471 | 5,325 | 0 | 146 |

The [framework tests](../../../crates/crysirror-unity/src/native/bind/early_objects_tests.rs)
exercise clip and mixer graph state, 2D forces, billboard material blocks,
local service settings, terrain emission and instance submission where
available. The [startup harness](../../../crates/crysirror-unity/src/player_legacy3_tests.rs)
uses authored scenes. All eight profiles reached the world upload with
the built-in cube. Final pixels and commercial game progression remain unverified.

## Known gaps

- Commercial game playback on the early standalone path remains unverified.
  GooLattice deformation, full joint simulation, fixed-function shader
  combinations and synchronous HTTP remain incomplete. The five GooBall
  calls require an authorized publisher service for live operation.
- Early terrain LOD transitions, cloth tearing and shader execution remain
  incomplete. Unity 2.0 curve editing and signed cache authorization require
  trusted host verification.
- Unity 5.1–5.3 cloud tests use isolated storage and controlled HTTP
  replies. Compatibility with live analytics servers remains unverified.
  The Windows player has no mobile ad delivery or active VR device.
- Unity 5.2–5.6 render events support live managed callbacks with the
  expected signature. Mesh views expose guest copies of software buffer
  data. Native graphics plug-ins, writable GPU mappings and compute shader
  execution remain outside that path.
- Unity 5 UNet supports in-process loopback. Terrain emission uses a
  single-bounce approximation. Legacy Director tests cover seek, state,
  frame preparation and stop. Complex playback graphs, per-instance
  properties, shadows, joint constraints and particle shaders need further work.
- The early standalone path requires a matching framework and embedded type trees. Web Player archives and editor projects do not boot through that path.
- No original Unity 1.0 assembly has been examined.
- Early standalone builds use the CLR’s built-in core types. The 2.0–2.5 core libraries examined have a public key without the PublicKey flag and cannot be loaded directly.
- Experimental 5.6 SRP supports selected unlit draws, camera setup, light culling and submission. Later SRP paths cover selected 2017.4, 2018.2 and 2019.4.9 versions.
- The Universal Render Pipeline of 2019.4–2022.3 and 6000.0–6000.6 runs its own managed code; the shared renderer draws the scene it selects. The sun's shadows come from the renderer's screen-space mask, so transparent surfaces receive none. Of its post effects, bloom, tonemapping, colour adjustments, vignette, bokeh depth of field and the lookup table are shown; white balance, hue shift, the other grading curves, Gaussian depth of field, motion blur, lens distortion, chromatic aberration and grain are not. Shadows of additional lights and the clustered lights of Forward+ are not shown, and commands that render meshes into project textures are skipped with a warning. HDRP has no renderer path.
- `BatchRendererGroup` (2019.4 v1 and 2022.2–6000.7 v2), `GraphicsStateCollection` (6000.0–6000.7), VFX Graph (2019.1–6000.7 CPU state/spawner APIs), `RayTracingAccelerationStructure`/`RayTracingShader` (`Experimental.Rendering` and `Rendering` namespaces), `AudioRandomContainer`/`AudioSource.resource`, `ArticulationBody` (including analytical dense Jacobian, gravity and drive-force queries), `TextureMipmapLimitGroups`, `LowLevelPhysics2D` (6000.3+) and desktop-safe `AndroidJNI` stubs are bound; GPU compute shader execution, hardware DXR ray tracing and HDRP remain outside the software/CPU player path. Any remaining unbound call raises an error that names it.

<!-- vndb:begin -->

## Unverified games (3,107)

[VNDB catalog](../README.md#vndb-catalog) · 2026-12-15 · Unity

At least one release uses the listed engine. **Unverified** means this page has no CrySirror run result for that game.

| Browse by title | Games |
| --- | ---: |
| [10 Days with My Devil – Change your image](../games/unity/01.md) | 400 |
| [Changye de Bianji – Fain Inbuden &#126;Uruwashiki](../games/unity/02.md) | 400 |
| [Fairy Boyfriend Otome Ro – Intou Yobanashi &#126;Ai to S](../games/unity/03.md) | 400 |
| [Intoxicant – Mercury Elopement Syndro](../games/unity/04.md) | 400 |
| [Merry Bunny Garden – Project Stormwatch's 202](../games/unity/05.md) | 400 |
| [Prolegomena To a Hyperdi – Spiritual Bond ～Breaking](../games/unity/06.md) | 400 |
| [Spiritus Sanctus – Traveler - The AI Story](../games/unity/07.md) | 400 |
| [Travel through the adult – Zvychajnyj den'](../games/unity/08.md) | 307 |

<!-- vndb:end -->

## Implementation and references

- [Adapter guide](../../../crates/crysirror-unity/README.md)
- [Implementation](../../../crates/crysirror-unity/src)
- [Installed-game detector](../../../crates/crysirror-launch/src/detect/unity.rs)
- [Managed runtime (.NET) guide](../../../crates/crysirror-dotnet/README.md)
- [IL2CPP compatibility guide](../../../crates/crysirror-il2cpp/README.md)

