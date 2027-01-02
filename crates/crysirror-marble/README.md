# Marble Engine

The integration mode is `adopt`. The adapter reads CP932 editor scripts
through client storage. It submits scene layers and text runs to CrySirror,
and uses the host's prepared channels for music, voice and sound effects.
The executable supplies read-only profile evidence. CrySirror never loads it
as code.

## Installation and scope

The launcher checks the 32-bit PE signature, `MARBLEENGINE` identifier and
complete command vocabulary of `EXE.DAT`. The entry point is a loose `MAIN.S`
beside it or the `MAIN` member of `mg_data.mbl`. Packaged scripts end lines with
NUL, editor files with CRLF.

Scenario members are XORed with a repeating passphrase that differs per title.
`EXE.DAT` stores it as a C string. The
[archive reader](../crysirror-formats-arc/src/legacy/e/marble.rs) tries every
string in that image on several members and keeps the one that yields CP932
text. It also recognizes plain and negated scripts. No passphrase is
distributed with CrySirror. Members stay listed but cannot be opened when no
candidate fits.

The launcher mounts nonempty `mg_gra.mbl`, `mg_anim.mbl`, `mg_anim2.mbl`,
`mg_bgm.mbl`, `mg_ogg1.mbl` and `mg_se1.mbl` at `gra`, `anim`, `anim2`, `bgm`,
`voice` and `se` when present. Additional nonempty banks `mg_se0.mbl`,
`mg_se2.mbl`, `mg_mf1.mbl` and `mg_mf2.mbl` use `se0`, `se2`, `mf1`
and `mf2`. The shared
`ivory/mbl` reader exposes native stems. One worker serializes
script reads (4 MiB), PRS header reads (16 bytes per image), save slot
transactions (2 MiB) and atomic updates of the completion counter. An
independent serial worker writes shared progress and preferences. A call frame retains
only a logical file and continuation. On return the owner reopens the
caller's script. The 32 object slots retain client-relative names and
dimensions. The shared renderer owns their images.

## Native contract

The command scanner matches ASCII prefixes after `@` or `*` in table order.
The receiver is the scenario controller. The x86 dispatcher takes the index
in EDX and the current line in ECX. Its returns select continue, yield and
reparse in the outer scanner. The VM stores a normalized line index, and
`backto` uses the byte position in the NUL-delimited CP932 line stream. The
ordered index and PE addresses are in [script.rs](src/script.rs).

| Profile | Native dispatch | Session title | Extra command |
| --- | --- | --- | --- |
| Marble64 | 0–63 | 35 `stitle` | |
| Marble65 | 0–64 | 35 `title` | 64 `wipeset` |

[The expression evaluator](src/expression.rs) uses signed 32-bit arithmetic
with a left-to-right accumulator. The bank prefixes F, E and T address bits.
V holds values, P uses a V value as an index, S holds system values and G
selects a global integer. Indices occupy three decimal digits except for
one digit on G and four on T. Comparison chains short-circuit at `&` or `|`.
The random operand uses the Borland generator with a per-session seed.
Initial seeding from the original process environment is unverified.

[The VM](src/player.rs) handles the editor forms of control flow, variable
assignment, dialogue and input waits, timed waits, read marks, text modes,
simple background and picture changes, channel commands, string slots and
session state. Snapshots preserve the scenario cursor, return stack, registers,
marks, unconsumed dialogue and logical layers. Original Windows saves
use a separate format and cannot be imported. Slots and history record the music
position when the host supplies it. Voice and sound effects are transient.

## Message window and input

[Window art](src/player/skin.rs) uses the title's `_CONFIG.S` geometry,
`SYS_TW`, `SYS_CLICKW` and optional button sheets. Shared image jobs combine
the color and opacity planes. Marble64 embeds the idle controls in the frame
and overlays the selected state. Marble65 has separate quick save, quick
load, skip, history, auto and hide controls. The auto bar changes the delay.
Without window art the host uses a plain panel.

[Dialogue controls](src/player/interface.rs) take priority over advance.
Right-click or X opens the menu by default. Either can be assigned to hide
the window, skip, auto advance or display the install's optional `panic.bmp`.
The settings panel controls reading and skip behavior, text presentation,
channel levels and per-speaker volume.
Backspace opens history, W hides the window, V repeats voice, S and L open
slots and Q quick-saves. Z acts as Enter during dialogue. The settings
panel can exchange Ctrl and Shift. Select a sound channel label to mute it.
Left and Right revisit previous and later pages.
Advancing from a previous page replaces the later history. History retains
up to 96 restorable pages with a 12 MiB snapshot budget. It is session-local
and resets on slot load or return to title.

[Dialogue](src/player/dialogue.rs) has ten inline prefixes in both profiles.
While a command waits, the remaining text stays separate from the scenario
parser. A restored suffix beginning with `@` remains text. The `〓` marker
waits and resumes the current row, `▼` ends it with a click wait and `▽`
clears the current page. Fullwidth dollar placeholders read name slots.
The host displays ruby readings in parentheses. Native settings can be
supplied in the client configuration. `FONTSIZE` defaults to 19 and the
large setting uses 30. Size changes stay attached to the affected text
across waits and snapshots. A nonzero `Delay` disables glyph pacing,
except during automatic advance in the 65-command profile.

A click during paced text reveals the rest of the row. Explicit inline
waits still apply. Hold Ctrl to skip both types of delay. Shift toggles
automatic advance, using the profile's character count formula and the
voice channel's completion state. One main timer tick is 55 ms.

| Inline prefix | Action |
| --- | --- |
| `gra`, `clrb`, `cv ` | Change the scene, clear a portrait or request voice playback. |
| `1`, `2` | Choose the normal or larger host text size. |
| `col` | Store the page's native color index. The native glyph path uses a separate color source. |
| `wait`, `delay` | Wait once or set the delay per glyph in main timer ticks. A bare percent sign waits ten ticks. |
| `?`, `$` | Insert a decimal expression result or the contents of a string slot. |

[Selection](src/player/menu.rs) evaluates unnamed and named brace groups.
`switch route` takes the first matching `{:route(condition)` or the default
`{:route`, then skips the other branches through `}:route`. A nested group
can use a different name. `select` retains up to 32 matching choices
and resumes just after the selected header. Captions may use a string slot.
Use Up and Down, then Enter or Space, or click a row.

[Save and load](src/player/records.rs) use slots 01–98 and quick slot 99
on the client save mount. Page Up, Page Down, the wheel and the page
buttons navigate the list. The quick slot appears on the last load page.
Select a row and confirm with OK or Enter. Escape and right-click cancel.
Empty rows cannot load. Ordinary saves
ask before overwriting. The panel supports comments, deletion and host local
timestamps. Shared read marks, visited scenarios, gallery unlocks, E bits
and settings live in `marble-system.json`. Loading an older slot merges the
current unlocks. `gameclr` increments a separate completion counter and
publishes the value in S100 with E999 set.

`spr` uses one to four positions from S080–S099. A dash retains an existing
portrait and an empty name leaves a gap. `clrb` can erase the left or right
slot independently. A `#` name selects a base and optional face patch from
`_SPRSET.S`. Portraits beginning with B use the corresponding M image as
a grayscale mask when available. Missing B entries leave the slot unchanged.
The same native lookup policy applies to a missing `go` label, which leaves
the next line as the continuation. Both misses produce host log messages.

[Objects](src/objects.rs) use the upper half of each sheet for color and the
lower half for coverage. The renderer shares an image across repeated
instances. `obj_set`, `obj_fix` and `obj_era` accept a final minimum duration
in milliseconds. On Marble65, `obj_b_make` accepts a background stem for
the buffer. `obj_b_reset` rebuilds the backing list and `obj_b_show`
publishes it. Deleting an object slot leaves displayed instances intact.

`partsload` opens one or two sheets and sets S015 to
indicate whether a second sheet is present. `ptset` crops the first sheet
using exclusive source corners and an integer destination, with a maximum
of 48 simultaneous cutouts. These use the image's decoded alpha. Native
color-key transparency can differ.
`shake` translates the scene in the host canvas. Modes 0, 1 and 2 apply
vertical, horizontal and random eight-way displacement respectively. The
native window itself stays in place. `direct` draws a sheet at the given
position for a minimum elapsed time. `ovr` uses S021–S023 and S035 for
offset, blend and enable state. `wipeset` stages a distinct image reference
on Marble65. Effect 5 uses its RGB channels as a two-phase rule and requires
a staged image.

Marble64 effects 1–24 and Marble65 effects 1–3 and 5–22 use distinct
dispatch tables. The shared renderer steps the retained scenes through
blinds, alternating lines, an iris, shuffled tiles, diagonal squares,
split scanlines, colour sweeps, four-field mixes, sliding, mosaic,
zoom, drift and a rotating star. Explicit blend effects advance in byte
increments. S016 selects the Marble65 speed table and the number of levels
in effect 17 on both builds. The VM waits for the same clock as the effect.
Marble64 effect 15 has no native timer and uses a nominal 16 ms per pass.
Random orders are stable for the life of a transition, independent of the
scenario RNG. Polygon edges and frame pacing can differ from Windows GDI.

`scroll` takes a
sheet name, direction, milliseconds per pixel and an initial transition code.
Directions 0–3 move the viewport up, right, down and left. Confirmation
skips to the final offset.

[Modal commands](src/player/modal.rs) keep client media and text-entry
handles outside the snapshot. `movie` plays a relative file through the
host media decoder, binds only published pictures and removes the layer
before releasing the surface. Input arms after 19 main timer ticks and
automatic completion after 20. The hidden panel retains its surface for
another 50 ms before release. Decoder support depends on the file format.
`setname` edits string slots 0 and 1 using committed text and sets S006 by
comparison with `DEFAULT_NAME` and `DEFAULT_NAME2` in `_CONFIG.S`. The in-canvas form accepts
up to eight CP932 bytes per edited field. Use the mouse to select either
field, restore defaults or accept. Escape or right-click cancels. When S006 is set,
voice playback first tries the stem suffixed with X, then the original stem.

[The viewer](src/player/viewer.rs) reads `VIEW_0` to determine which tabs
can open. Each tab defines its own page layout and control rectangles.
Click a thumbnail or use Up and Down, then Enter. Left and Right change
pages or pictures. Tab cycles between sections. Right-click or Escape
returns from a picture or closes the viewer and restores the original music.

| VIEW type | Contents |
| --- | --- |
| 0 | Image groups. Only unlocked images can be opened. `cgfull` registers images from the gallery, excluding replay and music records. |
| 1 | A replay script and optional caption gated by an E-bank flag. Return restores the selected tab and page even after a scenario chain. |
| 3 | Music selection by track number using the host music channel. |

A catalogue without `VIEW_0` supports sequential browsing by image name.
The host draws the percentage as text. Lock plates use the color half of
the original sheet. Their edges can differ from the original opacity blend.

[Object dispatch](src/objects.rs) handles the ten native prefixes from
`0x0052bfe4` and `0x0052d294`. The display list models basic placement,
erase, fixed placement and buffered updates. Pixel-level restoration for
overlapping objects and transition variants is unverified.

[Special effects](src/player/special.rs) use one ASCII selector. Both
profiles share the following dispatch.

| Selector | Behavior |
| --- | --- |
| 0 | Seven white pulses with 20 ms phases. Brightness is reduced. |
| 1 | Ten fixed 20 px vertical displacements at 50 ms intervals. |
| 2 | Shade rows outside a band using a multiplier in sixteenths. |
| 3, 4 | Animate a sepia wash using host filters. Interpolation and rounding differ from the original. |
| 5 | Read `ENDROLL.S` and scroll the right-hand text column in two-pixel steps with timed image changes on the left. |
| 6 | Show completion from the seven E-bank ranges, 228 possible flags. |
| 7, 8 | Return through the empty native epilogue. |

## Companion scripts and playback

`clickmap` reads the named `MAP.S` section. Rectangles correspond to brace
headers in source order. A hidden row still consumes its original index.
A timed header uses 20 ms ticks. The `*` and `#` rectangles can draw
a selected button from a loaded sheet. Leaving the region removes its
highlight. A `$RGB,cursor` row matches the high nibble of each color channel
at the pointer in the first parts sheet. The host image worker prepares this
sheet, and the VM keeps the resulting resource only while the map is open.
The native cursor number is retained with the region. Desktop cursor images
remain host-controlled. The two `map` handlers read different
[`MAPCTRL.S` layouts](src/player/map.rs). Marble64 selects a numbered
marker from a named section and writes V550. Marble65 follows forward and
reverse routes from V900, stores route and place flags in F800–F899 and
F900–F929, and calls the destination script on first arrival. It writes
V022 for the selected place or zero on exit.

[`seltree` and `kaisou`](src/player/catalogue.rs) expose selectable
entries in pages of 15. SELTREE groups preserve indentation and require
the T bits for a row and its ancestors. SYS_FLASHBAK rows unlock when the
corresponding script is loaded. Replay enters the matching `k_` script.
`vend` and `exit` restore the caller and reopen the list. Outside a viewer
they resume the scenario. `exitgame` closes the session. A replay keeps its own
return context so a scenario chain cannot consume the caller's stack.

[`anim` and `animq`](src/player/anim.rs) mount bounded frame and audio
ranges with the client's VFS. An animation has a six-word little-endian
header and five parallel arrays for frame kind, signed X and Y, offset
and length. Full JPEGs, delta overlays and repeat frames reuse the shared
image services. Audio runs on a separate prepared music channel. The VM
retains at most 32 clip indices and 262144 total frame records. A single
displayed frame may depend on up to 32 delta layers. Animation, replay
and staff-roll sessions block snapshots.

[`sprmv`](src/player/motion.rs) interpolates up to four portraits in
30 ms ticks. `manpu` and `efxanim` send split image and opacity planes
to shared image workers. The presenter retires a transient upload once
the next layer batch has been accepted. `chgprm` returns immediately in
both native profiles.

[`bg_anim`](src/player/timeline.rs) accepts image lists or OFS triples,
optional base-36 frame order, END and RELEASE. A loop continues during
input waits. A sequence beginning with `>` blocks the scenario. `effect`
uses the selected EFFECT.S section for timed displacement, negative and
color layers. [Staff rolls](src/player/roll.rs) support timed text and
image cues. In `roll`, picture modes 1 and 2 use 480 ms and 960 ms fades.
Text PUT and ERA mode 1 use a 960 ms fade. A late frame submits only the
remaining duration. Marble64 `sroll` reads a named file and Marble65 uses
SROLL.S.

[Sound loading](src/player/sound.rs) prepares WADY tracks on the worker
through the shared format registry and hands a WAV buffer to the host.

The original map artwork, replay record slots, hover effects, text metrics,
scroll speed and graphics transitions can differ from the host presentation.
Mixed sizes use the shared cell layout. Native font metrics and decoder
timing can differ. Unknown layouts report errors.
