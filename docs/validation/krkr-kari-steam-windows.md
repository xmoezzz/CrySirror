# KariCHSR18 on Windows

2026-11-28, baseline `b09a2a36`. The installed Simplified Chinese edition
was checked on Windows. The original launcher ran in an isolated installation
copy. CrySirror's behavioral checks used the Release desktop player's
offscreen Vulkan path and dedicated writable game-data directories.

## Implementation

- The launch plan recognizes the `karigurashi.exe` wrapper and resolves
  `kari.exe` with `-langid=chs`. A matching local API companion selects
  AppID 4204940. The save capability remains scoped to the writable root.
- WebP and DrawDeviceForSteam reach the shared decoder and retained renderer.
  Main-window fullscreen changes publish visibility. Preparing a closed
  video overlay returns without a period event, as in
  [KiriKiri Z's implementation](https://github.com/krkrz/krkrz/blob/master/visual/win32/VideoOvlImpl.cpp#L306-L315).
- The host selects a Simplified Chinese fallback font. The shared outline
  reader supports the full TrueType location table with 65,536 entries.
- Scaled Canvas writes invalidate the old image cache. Classic bookmarks
  restore the script data at the end of the BMP prefix. ExtKAGParser's
  bounded native saved-return lookup follows the 0.1.4.3 reference.

## Compilation and scoped tests

The Release desktop build passed. The focused adapter suites passed 54
tests with three ignored, covering native parser saves, scaled captures,
plug-in wrappers and movies. The shared text suite passed 104 tests with
seven ignored. The explicitly selected full-size font test passed with
the local face. The targeted launcher test passed during development.

## Behavior

- The original wrapper opened the game window in the isolated copy with no
  Steam client process running. CrySirror's directory detection selected the
  same launcher and its local startup profile.
- CrySirror displayed the Chinese title and entered the prologue through
  START. The dialogue and speaker text rendered using the game's registered
  font.
- A manual save in No.1 wrote a 288×162 color BMP thumbnail with the save
  payload at byte 140022. The save menu displayed the new thumbnail.
- A separate process loaded that slot from a copy of the test state, restored
  the prologue and accepted the next dialogue advance.

Physical audio output, later routes and other game entries remain outside
this run. The [Steam startup ledger](../../crates/crysirror-krkr/SATD.md#satd-krkr-steam-startup)
tracks ordinary Steam installations separately.

## Fast-advance transition and settings follow-up

The original Windows terminal and an offscreen replay both reported
unsupported `zoomfade` at `0_0408.ks:1`. The recorded input started the
same prologue and advanced with repeated clicks. The replacement replay ran
5,500 frames, executed three zoom fades and exited successfully. The adapter
reads the percentage options in [extNagano's zoomfade.cpp](https://github.com/wamsoft/extNagano/blob/4b403e2f684756c490975b9d1697289aa1f34240/zoomfade.cpp)
and sends a centered zoom and dissolve to the shared WGSL compositor.
The PS Vita and Switch shader work is tracked in the
[renderer ledger](../../crates/crysirror-wgpu/SATD.md#satd-wgpu-zoom-fade-console-shaders).

Reopening a copy of the user's test state also exposed a synchronous KAG
parser callback that saved window settings. The callback now uses a bounded
atomic write. A separate replay using that state reached the title menu.

For SYSTEM, the same title click was replayed twice for each build at the
same fixed frame step. From the first settings image request to the last
background-image call, the engine timestamps fell from 3.47–3.55 seconds
to 2.03 seconds. Both runs reached the script's input unlock and the
completed settings screenshots matched byte for byte. The adapter hints
the two Kari settings image directories at startup. A bounded worker
prepares image metadata before the click, and the renderer loads textures
on demand as before. These measurements use the offscreen engine clock.

The Windows Release player built successfully. The adapter suite passed
39 tests with one ignored. Both subtree transition tests passed when
explicitly selected on the RTX 4060 Laptop GPU.

## 2026-11-29 Ctrl fast-forward

The installed Chinese edition sets `supportReadingKey` to `VK_CONTROL`.
Its main-window script handles the first press as a dialogue advance and
enters skip mode 4 on a repeated key-down carrying `ssRepeat`. A replay
with the previous build held Ctrl from frame 2900 to frame 4700 and stayed
at `*Start:2`. The new delivery path creates a bounded repeat from the
held level and leaves the consumable physical press history alone.

An extended replay held Ctrl from frame 2900 to frame 5600 and ran through
frame 6050. It passed the recorded inline script in the eyecatch and both
color effects on the 1451×3198 sprite. The final position was `*Start:192`
with skip mode 0 and the repeat latch cleared. The keyboard track used
isolated save roots and the Windows Release player's offscreen Vulkan path.

Macro definitions now share a copy across tag fetches. Direct TJS dictionary
writes and removals still invalidate the cached definitions. The metadata
and draw paths reuse the decoded WebP surfaces through the scoped asset
cache. Gray and gamma share the same pointwise extent limit in worker
admission and execution. Their memory reservations use the existing budget.

Validation included 57 KAG unit tests, 40 adapter tests with one ignored,
17 TJS member-table tests, eight image budget tests, and the feature-enabled
one-decode cache test covering TLG and WebP. The Windows Release player built
successfully. Physical keyboard timing remains for interactive acceptance.

The paired performance runs replayed the same input for 4220 frames with the
same 4 ms wall pacing. Compared with the input-only build, the final build
reduced wall-clock CPU tick time from 123 to 80 ms at p95 and from 254 to
148 ms at the maximum in the retained samples. The VM step was the largest
part of these slow ticks. The parser positions at the cutoff differed
(`*Start:125` and `*Start:105`). Worker completion and script waits still
change how far a fixed offscreen simulation advances. The comparison measures
CPU stalls during fast-forward. A cold WebP decode can still make the script
wait for its image.

## 2026-11-29 Save and Q.Load layer order

Replays restored the No.1 prologue slot from copies of the Windows test
state. The previous build drew the portrait over Save and drew the Q.Load
hover preview behind the portrait and dialogue. Native KiriKiri appends a
joining child in front of the current siblings, including when a script
assigns its existing parent again. The adapter now uses that attachment
rule in construction and parent assignments.

Four 5,050-frame offscreen replays on the Release player verified the Save
menu, switching from Save to Load, returning from Save to the original
dialogue, and hovering Q.Load with a populated quick slot. Both menus cover
the live portrait, and the Q.Load preview draws its thumbnail and timestamp
in front of the portrait and dialogue. The adapter bridge suite passed 41
tests with one ignored. The new ordering test also failed on the old
implementation.
