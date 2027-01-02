# NekoSDK ADVScript2

[Adapter guide](../../crates/crysirror-adv-machines/README.md#nekosdk) · [Interpreter](../../crates/crysirror-adv-machines/src/neko.rs)

The 19-byte signature includes the trailing NUL. A little-endian node count
precedes records with 212 bytes of fixed fields followed by 33 length-prefixed
byte strings. The loader indexes IDs and retains byte ranges for the speaker
and message. It rejects duplicate IDs, truncated records and unexpected trailers.

The fixed slots at byte 16 contain 32 signed arguments. The flow context
selects an independent dispatch table. The following node numbers are decimal.

| Node | Interpreter behavior |
| --- | --- |
| 170 | Verified native no-op for the 2017 scene translator only. CTransSetStop at table address 0x1009D64 has both entries at 0x4E32F7 returning advance code 2 |
| 0, 1, 7, 8, 46, 47, 80 | Scene comment aliases at 0x4AA4A0 and 0x4E042C. These registrations do not start sound or weather |
| 0, 1, 31, 42, 43 in flow | Entry marker, labelled edge or script call, flow transfer and flow debug text |
| 4, 5 in flow | Compare the selected index or a signed flag against another flag or literal. Branch on success to the node at byte 148, otherwise byte 144 |
| 6–8 in flow | Assign, increment, decrement, add or subtract a flag, accumulate a view bit, or select the scenario status slot |
| 21 in flow | Test the two view bits. Only bit zero forces the alternate edge, only bit one forces the normal edge, otherwise compare the selection |
| 3, 4 | Show and hide the message area |
| 13, 14, 21, 22 | Scene picture banks and group clears |
| 32–34, 37–40, 43–45 | Group stops and per-channel volume and pan, including deferred pan during preparation |
| 16, 23, 48 | Horizontal frame atlas, immediate sprite change with motion retained and serial voice queue |
| 50 | Older global colour clear and wait, or two brightness tracks for a numbered 2017 image |
| 71–75 | Slash timelines 0–4, delayed sound cues, hold and removal, preceding frame feedback and fade |
| 84, 86, 88 | Rain with 20-pixel texture strips, independent sprite and outline clocks, and optional #aura_pos heat bands |
| 90, 91 | Tiled horizontal and vertical scrolling, rotation and normal, additive or subtractive drawing |
| 92, 101, 120 | Bottom-aligned sprite loading, outgoing and incoming movie layer cleanup and nonstaged layer migration |
| 130–138 | Independent bust layers, staging and motion with limited interpolation |
| 150 | Single-texture extended emitter in 2017 |
| 52 | End noise, remove layer 10000 |
| 53, 54, 140, 141 | Start and stop image shake. Filter the affected layers by the first number on each input line or remove the filter |
| 81, 83, 85, 87 | Remove fog, sand, rain and extended rain layers 9999 through 9996 and their edition-specific companion |
| 82, 83 | Start and stop the 2007 sand emitter, including a 1000-step pre-roll and live transition layers |
| 2, 5, 89 | Timed wait, dialogue with optional voice and log record |
| 9 | Immediate reveal, fade, mask, dissolve (3–5), mosaic (6–11), waves (12–17), zoom (18–21, 53), rotation (22–29), triangle breakup (30–37), blur (38–40), blinds (41–52), software streaks (54–55) |
| 10–12, 15, 17 | Set or remove the background or a numbered sprite |
| 18, 25, 26 | Change position, rotation, scale, pivots and opacity, interpolate or stop motion |
| 30–31, 35–36, 41–42 | Start and stop music, effects and voice in scene scripts |

The 2007 background and CG loaders (4AA670) both target sprite 100.
The 2017 loaders (4DE519, 4DE635) use 100 and 102 respectively.
4AA6E0 and 4DE7AD paint a full-size RGB surface in slot 100. This
keeps node 18 able to move and transform a background after a clear.
The 2007 position switch at 4AAF48 supports bottom alignment with
horizontal shifts of 170 pixels. In 2017, 4DF36B reads the current
position for relative moves. The 2017 CG loader retries a missing path
with digit 2 inserted at CP932 byte offset two (4DE6C8–4DE6F2). Decode
failures after locating an asset do not currently trigger that retry.

For scrolling images, 4E07C4 and 4E0893 forward the fifth argument to
4EA661 and then 5A4BB5. It sets sprite field +10C. Both draw functions
(5A3C3A and 5A4E8D) select texture methods +5C, +94 and +CC. The color
modes square the sampled RGB before adding or subtracting it. Each of the
four tiles keeps its mode after a slot transfer or a VM restore.

The independent 2017 flow dispatcher at 0x45CCC4 subtracts one, bounds
the result to 0..42 and calls the factory at 0x45E720. The map at
0x45EAD8 selects entries in 0x45EA94. Seventeen IDs have constructors.
Flow IDs 1 and 42 both select CTalk (0x45EEB0), which opens a story
script. Scene ID 42 instead stops voice playback. Flow 31 transfers to
another chart and 43 has limited debug text handling. The player rejects
other unsupported flow commands before they can reach scene audio,
dialogue or waits. Flow 3 and 20 resolve the two image choices from the player table,
including pointer selection and keyboard focus. Flow 30 returns to the
same node for the next frame. Flow 41 takes the absent-device path.
Flow 40 saves the requested mode and definition, advances through a
30-frame transition and reports the unavailable FeeLinC scene 4. The staff roll can scroll, switch artwork and
finish. Flow 2 can return to the title. Flow 22 still requires a saved
pre-replay scene and its menu.
The older edition's independent flow factory is not included in these
figures.

The 2017 flow handlers at 0x45E110 and 0x45E270 address the left side by
ordinal in the CP932 byte-sorted Global or Senario section of
`cfg/macrolist.ini` (lookups 0x45CE10, 0x45CEA0). The right side at
0x45E189 uses the actual slot number or an immediate. The prologue chart
has an assignment at node 117 to global ordinal 0, mapped to slot 1000.
The flow tests use out-of-order names, both banks and distinct physical
slots. Tests also cover both successors of 0x45EB10 and 0x45EFF0.
The scenario status selector survives a VM snapshot. The original save UI
and cross-slot global persistence have not been verified.

The paired remove calls in the 2007 player (0x4AB810 through 0x4AB9C0)
use slots 101–104. The 2017 equivalents (0x4E043E through 0x4E0588) use
111–114. The worker checks all four pairs and call targets in the local PE.
Ambiguous ownership of a live low layer stops the command. Clearing the
effect does not imply that its emitter is implemented.

Opcode 5 reads fields 1 and 2 as CP932, displays the line and waits for a
new input edge. The successor is an ID at byte 144 in the record. A successor
outside the index returns to the caller or ends the chain after the wait. Unsupported nodes fail when
reached, including their ID and opcode. Neither the package signature nor the
existence of text in a node is sufficient to execute it as dialogue.

The [ADVScript2 schema and traversal tool](https://github.com/adsf0427/nekosdk_tools/tree/17eb3264ff7add75e940fb31aecd86e4491df1b5)
describe structure and message traversal. Presentation and wait behavior
use the shared host policy pending original-player comparison.

The 2007 registration routine at 0x4A98BA and the 2017 constructor at
0x4DC4B6 populate 63 and 114 scene slots respectively. The [inventory](../../crates/crysirror-adv-machines/tests/inventory.py)
keeps the slot sets separate, including registered slots absent from a
playthrough. The shake phase and the sand spawn cadence follow the observed
frame clocks. The original time seed, per-layer zoom versus
composed-image sampling, additional transition types, sprite animation,
weather, bust-up effects and the independent flow table need more work.


### Horizontal sprite sheets

Command 16 splits the bitmap into equal whole cells and drops the right
remainder. Both players (5B02D8 and 50A280) initially arm a one-tick
counter. Zero stride becomes one. A negative stride holds each subsequent
cell for its absolute number of ticks. Positive strides above one skip
cells and ignore interpolation. With interpolation the first source wraps
to the preceding cell, including the last cell at startup. The second
source uses integer alpha 255 × elapsed / duration. The 2007 renderer
(5B1FDE and 5B2083) attenuates the first by the complementary weight,
while the 2017 renderer (50A8F8 and 50A913) retains it at full weight.
The counter phase and compositing mode follow the slot across snapshots.

### Masked sprites and sand

The 2007 loader reaches the sibling ALP lookup at 0x5BFA61 through
0x5B49B0 and 0x4B3420. The BMP supplies the dimensions and RGB. Each
top-down ALP byte supplies opacity, including for all-black artwork. A
missing ALP leaves the original bitmap in use. The [pixel harness](../../crates/crysirror-adv-machines/tests/neko_mask.py)
compares three opacity bands against an independent opacity command and
tests transparent and translucent sand with the desktop player.

0x4AB87F registers sand in scene slot 9998. 0x4EC770 and 0x4ECF50 keep
the emitter moving on both sides of a screen change. A removed emitter
stays in the outgoing scene until the transition finishes. Rendering
uses the complete 64 × 64 sprite at scale below 20 with source-alpha
blending. The fourth argument is consumed but unused at 0x5B4B90.
The reproducible MT19937 stream and its cursor survive snapshots.

### Flash timing

The 2007 handler at 0x4AB690 converts the requested interval using the
configured FPS (0x41747E) and writes the global flash color (0x5ABFF0).
The visible interval ends before the wait for the total duration plus
120 ms. The regression checks both edges at normal speed. The later
per-layer effect has a separate path. Skip timing and physical display
output were not compared to an original player.

### 2017 scene rendering

The 2017 player registers 114 scene handlers. All 114 IDs have dispatch branches.
The shared secondary function at 0x4E32F7 does not establish the behavior
of a primary handler. The tests exercise the following primary paths.

* 98 and 99 at 4E10BF and 4E1128 start and end the image wave. The renderer
  samples two-row strips with independent phase and checks the final crop.
* 103 through 109 at 4E140D through 4E17B3 control horizontal and vertical
  divided sliders. Tests cover mesh coordinates, easing, reset, wrong axes,
  replacement and layer migration. The random sequence is deterministic.
  The original player's clock seed is unverified. Saved transition meshes
  pass through the shared mesh and texture-path validator on restore.
* 160 through 163 at 4E42D1 through 4E4564 replace layer 9000, animate the
  panel strips, wait and release the images. Timing mode 2 supports the
  observed table of at most 22 strips. Both waits test the skip flag
  (4E4460 and 4E456C), commit the staged scene immediately and retire
  both banks and the foreground cell in slot 9000.

Scene 9 converts the requested milliseconds to whole frames at 4AA63A
and 4DE4CB. The host clock advances the transition in those increments.
Scripts without a configured FPS keep millisecond timing. Holding Ctrl
commits the incoming list before looking up the mask. The
older handler ends the tick, while 4DE4F0 returns 2 and allows the next
statement. The read-only skip preference is not emulated.

Scene layers use the configured FPS when converting entry durations.
An active layer changes both composites, while a staged layer enters
only the new composite. Image entries 1–37 in 2007 and 1–41 in 2017
combine opacity, scale, rotation and movement. The later factory adds
four horizontal modes starting at 22. Its 42 and 43 use a per-sprite
displacement texture on the shader path. The original low-capability
software path and the corresponding non-image effects are unverified.

For 88 the player looks for the outline first. With that image present
the optional text companion supplies #aura_pos bands. Each band warms up
before drawing. The last two rows drive the four additive passes and
are not displayed. Modes 0, 1 and 2 give yellow, blue and cyan heat.
The generator uses a reproducible seed instead of the original clock.
The heat passes and outline follow the sprite into the transition.
The host keeps their previous textures alive until the outgoing list
is released. Saving waits while this capture owns live texture leases.

Rain, point emission, BeginParticle1 and ParticleEx resolve to their
logical image slots. Scene 96 passes zero to 4629CB through 4E0F04, so
a removed particle object can still appear in the outgoing capture.
The incoming layer may reuse its slot. Only the incoming list applies
live wave deformation, divided sliders, atlas frame offsets, flash tint
and noise cropping. A detached mesh capture also resolves loose ALP
companions in the texture array.

Flow command 2 with operand 0 can return to the 2017 title. The controller
reads the artwork and the configured TitleBGM, FirstFlow and MainFlow1.
Start and the exit prompt are interactive. Config opens a separate
page and can change exit confirmation, load confirmation (entry 18,
0x41DA5A and 0x41E024) and hints, restore the defaults and return. At entry, 0x421914 copies live settings into the page backup.
The middle button at 0x422474 copies the backup into live settings through
0x4225F9 and 0x46BDE8 even when the display mode has not changed. It
keeps the page open. The adapter preserves the three entry values through
a VM snapshot. Title and Config hints fade over 15 ticks and can reverse
mid-fade. These preferences are session-local.

Continue checks Global[1] and the presence of history slots 81–88 in
the host save mount (0x4292ED and 0x46C95C). An unavailable button uses
the disabled artwork and is excluded from pointer and keyboard selection.
The load prompt uses confirmation mode 6, separate from exit mode 8.

Load (0x42A0C9) enters CDataScene in mode 1. Global[0] selects the
initial page. There are ten manual pages and one history page, each
with two columns of four slots. The history page displays numbers 01–08
(0x44FD86). Page switches slide the slot group in over 20 ticks
(0x451590 and 0x44DF14). Empty slots are disabled (0x450A8E). The side
menu supports returning to the title and switching to Config. The desktop
harness checks empty slots and page changes using synthetic artwork.
The original package test checks atlas dimensions only.

An occupied page or confirmed Continue reports the unsupported native
save record instead of substituting a host snapshot. Slot thumbnails,
native record restoration, the rest of the sidebar, exact decorative
animation, remaining settings, galleries, external links and the
suspended state required by replay return (22) remain open.

### Additional 2017 scene handlers

| Scene ID (decimal) | Function in the 2017 player | Covered behavior and limits |
| --- | --- | --- |
| 93 | 4E0A32 | Text image styles 0–12 with style-specific extents, ordered passes, placement and clipping. Native font rasterization has no pixel comparison. |
| 95 | 4E0CA8 | Six particle modes, warmup, texture pairs and state restoration. Uses independent random streams in place of the global Windows clock seed. |
| 97 | 4E0F16 | Multi-atlas anime_text playback, fractional grid UV, translation, alpha, loop, Ctrl skip and release. Blends 1 and 2 have layer tests only. Read-only skip policy and low-memory mode are unverified. |
| 100 | 4E1155 | Movie layer and timed playback. Preload and cache behavior remain unverified. |
| 116 | 4E357A | With no peripheral, test operand 2 against zero or the configured selector. Preserve the two original request words in the VM snapshot. No hardware I/O or native settings import. |
| 117, 118 | 4E338A, 4E33B7 | Two effect constructor modes. Fixed 33 ms advance and optional sound. The cue policy is described below. |
| 121, 139 | 4E33E4, 4E3E45 | Parallel layer and bust animation. Supports per-command sound and gain overrides and configured cues. Portrait setup depends on the message origin. |

The 2017 fixed constructors multiply the mixer level by 500 at 5B3E2B.
The parallel constructor multiplies it by ten times the gain at 5B427B.
The fixed sound therefore uses 50 percent. The code at 5B2E3B tests
the cue after advancing. The fixed constructor leaves the trigger at
+268 unspecified, so the adapter takes the authored cue and treats zero
as the first advance. For a zero gain override 5B41ED reads record +44,
but the observed parser only assigns through +40. The adapter uses the
explicit seventh column when present and reports a missing gain otherwise.
These two choices avoid reproducing uninitialized memory.

The 2007 opening reads the first two PlayScript targets from the native
controller. Tests reject a modified call sequence. The next chapter card loads three images, staggers
their movement and accepts a skip or a timeout. The first chapter branches
at three binary choices. Tests check button selection, flag changes after
the exit animation and resumption of the compiled sequence. The mounted
test reads the original dispatch and checks the first selection target.
The 2007 episode controller follows the chapter cases through 322 and
sparse branch keys. The six endings and staff roll use the compiled
controller. Terminal flags change after the fades and waits. The return
sequence goes through application scenes 16, 3 and 4. The nine-button
title handles focus, confirmation and cancellation. Starting a new game
uses scenes 14 and 13 and selects case 0 or 2. These paths have tests
against the mounted executable and synthetic state transitions. A full
retail playthrough to the endings remains unverified. The initial empty profile has load slots (5), locked
galleries (7/9), music (11) and configuration (12). Populated slots,
unlocked entries and linkage to the host display still need comparison. Profile state in a VM snapshot does
not provide native cross-run settings or clear-record compatibility.

### Movie removal and transition selectors 0–2

In the 2017 player, 4E13CA passes the target and the result of comparing
operand two with 1 through 4629CB to 4E9E81. When equal, 4F7BD6 unlinks
the layer in both lists. Otherwise 4F7B1E adds it to the exclusion list
at +88, leaving it visible to the outgoing composition (4FA451).
The adapter removes the target from the incoming scene in both cases.
It excludes the target from the previous capture only for value 1 and
clears that exclusion after submission. An active decoder is retired
through the host media service. The replacement-picture test checks
the two compositions and reuse of the same slot. Playback timing at the
decoder boundary has no native comparison.

Scene 9 with selector 0 presents immediately. Selector 1 fades out
the previous composite. Selector 2 uses the named mask on a capture of
the new scene over the previous scene. This includes solid fills.
A black and white split mask in the desktop harness checks both halves
at once. Red-channel thresholds and feathering still need comparison
against a native capture. The factory also has internal selector -1
and a 2017 entry 56. Neither is established as a public scene 9 operand.

### Transition selectors 3–17

The two scene factories at 42DDB0 and 475E3B are indexed by selector
plus one. 3 and 4 draw old pixels through 4×4 masks. Tables 64C9B0 and
64C9F0 match 6982C8 and 698308. The threshold is the entry minus 64.
5 uses one random value per 4×4 block, including clipped tiles
(53D930, 538203). Save data retains the generator cursor. Original
wall-clock seeding is unverified.

6, 8 and 10 use the old composite until step 512, then the new one.
7, 9 and 11 reduce the two separately and blend. 4F44B0..4F59E0 and
54DB10..54EA5E change the width, height or both with integer division.
42B140 and 479602 select point sampling on both axes. The adapter
composes the two nearest sample mappings without an intermediate
texture. The original D3D sample phase has not been compared.

12–14 offset horizontal strips and 15–17 offset vertical strips.
4F6B90..4F7520 and 54EDB9..54F670 advance by four pixels per strip.
The paired version uses a common displacement with twice the phase
increment. 12 and 15 fade out the old image, 13 and 16 fade in the new.

### Transition selectors 18–21

The 2007 zoom handlers at 59F0B0, 59F3C0, 59F230 and 59F560 correspond
to 510D80, 511159, 510F69 and 51134B in 2017. Modes 18 and 19 grow
the incoming composite. Modes 20 and 21 shrink the outgoing one.
Both use a quarter turn of the 512-step sine table around the screen
center. Odd modes also change opacity. The host caches the moving
composite until its source layers change. PJADV uses 20 and 21 for
slides, so the scene distinguishes them in saved transition state.

### Transition selectors 22–53

22–25 rotate in the image plane using the fixed sine table and the
host quad pivot. 26–29 rotate around three axes before projection
(4D027E and 4B299E). Opposite directions retain separate source orders.

30–37 split each 64 pixel tile into two triangles and reset the random
sequence to 0x7D8F for each draw (5A0F40..5A9DB0 and 5132F2..519175).
30–33 translate radially and 34–37 choose a direction per triangle.
The player samples the transformed triangle and retains its alpha.
Multi-texture padding and rasterizer edge parity remain unverified.

38–40 use the fixed-function path at 4F5F17/4F6387/4F67F7 and
54FEC5/550668/550E31. Both passes use linear filtering and clamped
edges, unlike the point filtering in modes 6–11. The accelerated 2017
shader path is separate and has not been verified.

41–52 use the strip draw routines at vtable offset 0xC, tables
649CB4 and 6939BC. The first four selectors use 32 pixel bands.
The rest divide a dimension by 16, stagger each band by four pixels
and reverse the clipping edge for 49–52. Even selectors modulate
the incoming alpha once.

53 at 59F700 and 511549 uses independent scale matrices. The incoming
lookup adds 128 to the reversed phase before indexing the sine table.
Both 53 and the basic fade apply their alpha to a screen composite,
preserving relative opacity inside each image. The factory also has
internal flash selectors (-1, and 56 in 2017). Their availability
through node 9 remains unverified.

### Transition selectors 54 and 55

The 42DDB0 factory indexes by selector plus one. Entries 42E8D1 and
42E920 select 59EA30 and 59EDB0 on the full-memory path. Both sample
the old composite until step 512 of 1024, then switch to the new one.
557960 smears runs across each row and 583982 down each column. Each
run samples its center, advances half its width and overwrites any
overlap. The 2017 software loops at 557638 and 5627A9 advance the
full width after reading the center. This also changes the number of
random draws per line. The host captures the composed layers outside the message UI
and holds the scenario clock during pending readback. The adapter
preserves separate MT cursors with reproducible seeds. The original
clock seed, the <=40 MiB fade fallback and pixel parity remain unverified.
The 2017 player also has these software paths (551DB1 and 552B47,
pixel loops 5575B5 and 56271A). The adapter uses those paths. The
optional 2017 shader builds a separate 256-row displacement texture,
which has not been ported.

### Frame interpolation

The 2007 executable has 14 references to the exact Frame token
`bezier`. The 2017 executable has 16 in the parser at 50318B and 18
in the one at 50479B. Each skips installation of the interpolator at
record offset +4. For example, 5B2EDC skips 5B2F0B before 5B2F21
reads that field. 503320 and 50495B store type -1 and skip 503350
and 50498B respectively. The latter parser zeroes the record at
5048F6. Neither player supplies a Bezier evaluator. The adapter
rejects such a program before replacing any active animation. Bust
selector 2 at 464ECA emits `bezier` only on rows actually generated.

`quadratic` uses signed duration and signed 32-bit squares before
floating division (420A00/420A90 and 472167/4721D1). The adapter
rejects a nonzero duration whose square wraps to zero. Other tokens,
including `liner`, select signed linear displacement division
(4209C0 and 47212D). The 2007 parser at 5B2443 and 5B2F4D passes
whole pixels. The 2017 scene parser at 5049CE and 505477 multiplies
positions by 100 before interpolation. Synthetic opcode 19 tests
cover both rounding paths, restore and rejected replacement.
