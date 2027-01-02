# SaiSys

**Mode** `adopt`. This crate implements the early Aqua House TScenario
profile used by *Clever Magic* (Windows, 2000). The launcher validates
the 32-bit PE, the full command dictionary, scenario pair and menu
atlases. The executable supplies identification evidence, the point grid and
the original staff labels. The adapter accesses it as a bounded byte source.

## Host contract

- `register` installs `saisys`. The launcher supplies the scenario,
  graphics, music and waveform directories and a source extension in
  `Config`. All paths are relative to the client's asset mount.
- The VM owns the native 640 × 480 logo, menu, load and extra panel states,
  pointer hit regions, clocks and script state. The VM sends layers, clips
  and text to the shared renderer and channel requests to the shared
  audio service. No native executable or private renderer runs.
- A bounded worker reads definitions, scenes, the profile and requested slots.
  The VM owner polls completions and installs state. Profile and slot writes
  use the client's atomic save service and suspend script execution until
  acknowledged. The ten 30-bit register words and unlock counters live in
  `saisys-progress-v1.json`. Slots 0–7 use `saisys-slot-N.json` and restore
  the scene, current dialogue, call stack, registers, music and remaining
  skip delay. They leave the original `webN.dat` and `webN.stk` pairs untouched.
- Right-click during dialogue to open the scenario menu. The eight save
  and load rows use portable slots. Empty load rows and actions blocked
  by the scenario are disabled. The menu pauses message deadlines.
  Clicking after hiding the message restores it without advancing.
  Skip stops at choices and interactive areas. Arrow keys and Enter
  navigate the menu, and Escape closes the current submenu or dialog.
- The settings form stores message speed, music, sound effects, voice and
  transition preferences in the profile. Fullscreen follows the host's
  observed window state. The shared typewriter handles gradual reveal.
  A click during reveal finishes the line before the next click advances.
- The script reader accepts readable CP932 source, including `**` labels,
  `!!` commands, `@@` speaker names, `((` voices, `))` music, `:(` waveforms,
  `==` and `!=` conditions and `>>` transfers and choices. Both `main` and
  `define2` must be present for discovery. The loader uses the named
  prologue from `define2` when declared and falls back to `main`.
  The worker uses the shared archive reader for both retail SCN and
  loose TXT. Retail scene tables retain source filenames. A request for
  a TXT target resolves to its SCN sibling in an SCN installation.
  Empty `**` lines delimit paragraphs. A trailing voice cue begins with
  the preceding line's text wait.
- Both global and scene-local `##REG` entries expand in command arguments,
  conditions and displayed text. `##START` and `##END` delimit tables.
- The gallery uses the native book background and 4 × 4 thumbnail grid.
  The portable profile records backgrounds presented by `effect`. The
  gallery worker selects matching `cat` thumbnails and full-size images
  for browsing. Original catalog ordering and unlock data are separate.
- The definition reader handles `##VAL`, `##REG`, `##MAP`, `##PLC`,
  `##SCN`, map transfers (`##MOV`) and event declarations with numeric
  day ranges, weekday masks, time windows and register predicates.
  The weekday rolls over at 05:00.
  Text replacements, location keys, hit areas,
  transfer targets and the active clock are part of VM state.

## Native vocabulary

The reference executable's resolver at `0x422BD8` reads 109 names for
105 selectors. Four `vlactor` spellings alias `vlact`. The dispatch at
`0x419F9A` indexes by selector plus one. Recognition and execution have
different coverage.

| Selectors | Semantics |
| --- | --- |
| 0–18, 21–24 | Primary background, clock and value selection, actors, stand positions and status sprite sheet. The secondary background is retained as a source slot. |
| 19, 29, 30 | Native unsupported-command path. |
| 20 | Present background and actors using the shared scene transition services. |
| 31–32, 40, 46, 48–50 | Event, selection, date, circle, rank, quiz and item state. |
| 41, 45, 47 | Dialogue window, animated charisma stars, point button and horizontal scrolling through the 300-cell point grid. |
| 25–28 | One-shot and looping music, stop and waveform playback. |
| 33, 53 | Native immediate return. |
| 34 | Immediate or timed skip latch. |
| 35–37, 98 | Navigation entry, map and location registers, four time-of-day backgrounds, location hit testing and travel time. |
| 38–39 | Relative time and next clock time, including date, weekday and minute registers and timed map or scene transfers. |
| 42–44 | Event checks and conditional transfers to scene and novel modes. |
| 51 | Validate and retain the battle scene key. The handler at `0x41E788` stages the scene without transferring control. |
| 52 | Resolve two operands without mutating registers. |
| 54–73 | Signed register arithmetic, limits, comparisons, range, deterministic random state and bit set. |
| 74–86 | Clock and flag branches, intra-script calls, returns and stack reset. |
| 87–88 | Update a declared replacement and enqueue a conditional hotspot leading to a checked tag. |
| 89–91 | Load enable and disable, portable slot reads and writes and slot availability. Native-only slots report an explicit import error. |
| 92–93 | Return to the menu or logo. |
| 94–96 | Opening, ending and next scene transfers with the secondary argument retained. |
| 97 | Timed staff pages using the original executable's strings and optional ending media. |
| 99 | Reset map variables and clock from the definition table. |
| 100–104 | Scene high-water mark, unlock masks and the 300-bit progress register bank. |

## Limits

The dispatcher covers the dictionary in this build. Date, circle, rank,
quiz and item controls retain state without a separate visual panel.
The battle command family has no independent combat loop in the inspected
dispatch. Original save import is unsupported. The popup and dialogs
use shared scene layers, with approximate VCL sizing and typography.
The four message rates use the ordinary character delays. Punctuation
does not have separate delays.
The 35 declared effects use shared wipes, crossfades, camera motion and
zoom operations with approximate timing. White and black transfers use
two phases with an intermediate solid frame. Map animation, staff
slides, text styling and
the specialized opening, ending and novel presentations are partial.
The map reader covers `##EVN`, `##WEK`, `##HOL`, `##ALL`, `##NOF`,
marked location events (`##GTO`) and clock events (`##GOD`). Navigation
uses the first map sheet as its starting background and the second for
event markers, place labels and seven-frame hover transitions.
Unknown directives and unsupported operations report the current page
and line. Other SaiSys releases may have different script, dispatch or
asset layouts.
