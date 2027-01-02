# LC-Script Engine

Integration mode is `adopt`. The adapter owns the native SNX program counter,
typed operands and wait state. CrySirror owns storage, image decoding, font
resolution, retained layers, modal dialogs and input routing.

## Startup and data

The launcher checks for a loose `INIT.SNX` before searching matching game
volumes. It mounts the game and sound archives as fallback providers at the
client asset root. It validates the entry record count and string table length
before passing the script to the VM. An installation without an entry remains
available for resource inspection. SNX has no canvas header. The launcher
recognizes the two constant thumbnail sizes used by SYS 94 and infers a canvas
five times as large. The default is 640 × 480. Explicit projects use adapter
`lcscript` with a client-relative `entry` and a two-element `canvas`.

A volume has no header. Its LST directory holds a record count and 76-byte
records with an offset, a size, a 64-byte name and a type. One byte masks every
directory byte except NUL padding and the type. The top byte of the count
reveals it. SNX members are XORed with the mask plus one, and other types are
stored plain. An earlier directory form has 44-byte records, no type and the
mask `CCh`. It is only covered by a synthetic test. The
[shared reader](../crysirror-formats-arc/src/legacy/lcscript.rs) handles both.

All words are little-endian u32. The header contains a record count and a
string table size in bytes. Each record comprises three words, an opcode
and two arguments. PC zero is the first record at byte eight. A string
offset counts bytes from the start of the table and points to the length
word. The length includes the NUL terminator. Text uses Windows-932.

## Native dispatch

The [wire reader](src/snx.rs) classifies the whole script. The
[record machine](src/cpu.rs) uses an operand stack and a zero-based record
PC. Numeric operations use signed 32-bit values. Add, subtract, multiply and
negate wrap. Invalid division and remainder stop before changing the stack.
Unknown operations, argument shapes and unsupported banks report the active
file and PC.

| Opcode (hex) | Effect |
| --- | --- |
| 00 | Halt. |
| 01–06 | Add, subtract, multiply, divide, remainder, negate. |
| 07 | Compare with selector 0–5 for equal, unequal, less, less or equal, greater, greater or equal. |
| 08 | Jump to the absolute record index in the second argument. |
| 09, 0A | Branch on true or false. A first argument of one keeps the Boolean on the taken path for short-circuit expressions. |
| 0B, 0C | Store through an lvalue and push integer one, or discard one value. |
| 0D | Dispatch a system call. A following discard consumes a non-value for statement calls. |
| 0E | Return from the active script. |
| 0F, 10 | Read a register or push its writable address. Odd modes add a stack index to the base. |
| 11 | Push integer, Boolean or validated string reference for tags 0, 1 or 2. |
| 12, 13 | Increment or decrement a numeric lvalue and push its new value. |
| 14, 15 | Record the current explicit jump label or compiler marker in independent sequences and fall through. |

[NECEMEM.SNX](src/memory.rs) declares the size of each bank in eight
little-endian words. Integers in bank 6 follow the header, then length-prefixed
strings in bank 8. Bank 6 includes object IDs and signed numeric constants.
Standalone scripts without the table use the reference index as a symbolic
object ID. Banks 3 and 9 contain mutable integers and bank 4 holds flags.
[Bank 5](src/strings.rs) stores independent copies of the encoded bytes.
An operand already on the stack keeps its original value when a variable
changes. The bank survives script calls, returns and snapshot restoration.
Its limits are 2,048 initialized slots, 4,096 retained values and 256 KiB
of string data. Uninitialized reads fail at the calling record.

A nonempty bank 7 remains unsupported. The VM fingerprints the declarations
with the script. Persistent settings use bank 9. The last declaration
bounds the independent set of read message IDs.

### System calls

The [dispatcher](src/dispatch.rs) accepts the following forms in push
order. The call selector is decimal and the second record argument must
be zero.

| SYS | Behavior |
| --- | --- |
| 1, 2 | Halt or return to the caller. |
| 10, 11 | Replace the script stack or call a named SNX. The extension is optional. |
| 12 | Set the client title through the host UI. |
| 13 | Wait until the previous crossfade finishes. |
| 14, 15 | Wait for milliseconds on the simulation clock. A left click can end 15 early. Its zero duration requests a click with no timeout. |
| 16, 17 | Allocate separate image and mask slot tables. |
| 18 | Load a client asset into an object slot, or use the single-path form for a canvas-sized background. |
| 19 | Load a grayscale image into a mask slot. A source-space mask replaces alpha with 255 minus the red byte. |
| 20–23 | Set slot visibility, position, source crop or mask binding. An ID of −1 detaches the mask. A crop dimension of −1 uses the image dimension. |
| 26, 27 | End a transition immediately, request a crossfade or apply a mask rule. Set the rule step count. Duration is estimated at 60 ticks per second. |
| 29, 30 | Allocate [text objects](src/text.rs) and select a family, size and weight. A single family name selects the loose default. |
| 31–34 | Select italic, underline, strikeout, smoothing, outline and shadow. |
| 35–38 | Set RGB text and shadow colors, shadow offset, canvas clip and text layout rectangle. |
| 39–43 | Select layout mode 0, toggle wrapping, current line visibility and history capture, then set reveal speed. A new line becomes visible again. |
| 44 | Display a line in its text window. Byte 2 waits for advance. A following byte 3 clears that window on resume, while a standalone byte 3 clears immediately. Accept a text object, optional voice path, line, operand count and line ID, or a loose message. |
| 45–47 | Allocate audio slots and attach a pack index or music flag. |
| 48, 51 | Play an asset with a loop flag or stop a channel through the shared mixer. |
| 49, 50 | Allocate and name sound packs already mounted at the client asset root. |
| 52 | Link a text object to a voice channel or detach the binding with −1. |
| 54–59 | Allocate [system buttons](src/hud.rs), select an atlas and configure visibility, enabled state, callback rectangle and audio cues. |
| 60, 61 | Hide or restore text and system controls, and flag image slots that follow message visibility. Each layer keeps its own visibility and mask. |
| 62–67 | Bind fullscreen, effects, instant text and per-channel volume registers. Apply fullscreen or channel volume. |
| 68–71 | Create, remove, wait for and update a menu grid. Waits write the original index or −1 on permitted cancellation. |
| 73–76 | Permit the right-click script, bind skip policy, set text spacing and toggle skipping. |
| 77 | Open a message and title dialog. Mode 1 and a numeric destination request Yes/No and store 1 or 0. Mode 0 shows OK. |
| 79 | SELECT takes a text object, numeric destination, one to eight labels and the preceding operand count. Labels can refer directly to bank 5 slots. Write the zero-based choice to the destination. |
| 80–84 | Bind a history window, background and replay icon, open history and scroll backward or forward. |
| 85 | Leave the right-click script and [restore the previous stage](src/stage.rs), call stack and wait. Register writes survive. |
| 86–88 | Control the history shortcut and bind erase and history button IDs. |
| 89, 90 | Toggle and configure atlas animations for text waits. |
| 91, 92 | Commit global progress and enable system menu access, or return to the title script. |
| 93 | Set a save-slot caption. A group and item separated by byte 1 are retained separately. The final grouped-menu result ABI remains unknown. |
| 94–100 | Set thumbnail dimensions, save or load a slot, create or remove the slot grid, wait for an item or replace it. |
| 101 | Start a [movie](src/movie.rs), wait for the first published surface and release it on exit or skip. |
| 104 | Roll a bounded battle value into a numeric destination. The adapter uses the shared deterministic random stream. |
| 105 | Compare two encoded strings for equality and write a flag. |
| 106, 111 | Release a layer or mask. |
| 107–110 | Create, remove, wait for or update an extended grid with hover previews. |
| 112, 114 | Replay a text window’s last voice or reset reading controls, history and non-music channels on title entry. |
| 115, 116 | Take a one-based prefix or concatenate strings into a mutable slot. |
| 119, 121 | Bind auto speed and toggle automatic advance. |
| 123 | Format a decimal number right-aligned to a minimum width. |
| 125, 126 | Fade an audio channel or load the common progress file. |
| 128, 129 | Redraw or clear a text object. |
| 131, 132 | Bind and apply the signed channel balance. |
| 134 | Wait for a sequence segment using the route-completion register for skip eligibility. |
| 135 | Replace a mask on the suspended stage or the active stage when no system menu is open. |

The [atlas menu](src/graphics.rs) uses seven values per cell for destination
origin, source origin, dimensions and enabled flag. Extended cells insert
a second rectangle before the flag. A preview size of (−1, −1) disables
the preview. Source coordinates and flags may be register references.
Disabled entries retain their ordinal. Button sprites use adjacent columns
for disabled, idle and hovered states. A missing column falls back to the
base rectangle. The shared UI owns hit tests, focus, modal routing and
activation. A lower-priority button behind the system controls receives
dialogue clicks when the UI owns pointer input. Waits accept only events
for this client and the active widget.

In a compiled message byte 1 separates lines, 2 requests input and 3 clears
text. Codes 4–6 interpolate register values. Enter, Space and a left click
advance on an input edge. [Dialogue state](src/dialogue.rs) retains at most
500 history entries within 256 KiB. The [sound adapter](src/sound.rs)
resolves extensionless names against Ogg and WAV assets in the mounted
namespace. Audio preparation is asynchronous.

[Progress storage](src/progress.rs) uses client-scoped versioned JSON.
Restoring a slot checks its script fingerprint and merges current common
settings and read flags. SYS 96 restarts the looping sources recorded by
SYS 48 through the host preparation queue, using the restored volume and
balance bindings. Stopped or replaced sources and one-shot cues stay silent.
The slot stores asset names without a sample position or mixer handles.
The slot menu shows occupancy in place of original
thumbnails. Original save files are incompatible.

The history shortcut lock, automatic advance timing, sequence skip behavior,
preview activation and random seed are adapter policies inferred from the
scripts or independent interpreters. Only the normal and automatic wait
cursors are presented. The ending scripts invoke SYS 122 without arguments
and discard the result with 0Ch. That sequence does not establish which
state the call changes. The adapter reports the unsupported call at the
script name and record index. Other text layout modes, opcode 17h and
earlier direct-opcode streams remain unverified.

## Ownership and limits

A [client-scoped worker](src/transfer.rs) loads one immutable script at a
time. It checks cancellation during reads and record traversal. The VM
commits a transfer only after parsing the destination. On return it checks
the caller fingerprint and suspended call site. The input limit is 8 MiB,
with at most 131,072 string offsets, 16 KiB per encoded string, 1,024
operands, 16,384 stored registers, 512 image slots and 64 suspended calls.

Schema 2 snapshots retain the config, script identity, PC, typed stack,
registers, call frames, object bindings, menu entries, wait and held input.
Restoration checks the script, cursor, references and wait site. The host
owns scene and UI restoration. Snapshots wait for script transfers and
audio preparation to finish. A pending progress operation, active movie or
right-click menu also blocks a host snapshot. In-game slot saves inside
that menu use the suspended main stage. Rebuilding a stage restores both
numbered text windows and the loose message, including any pending clear.
Closing history respects the dialogue visibility in effect before it opened.

## Format references

- [SNX records and reference, text and choice tuples](https://github.com/cqjjjzr/LCSELocalizationTools/tree/432ee5db025909914223517c924eb293bd2c3172/LCSESNXUtility/src/main/kotlin/charlie/lcsetools/snxutil)
- [LikeC operand and control records](https://github.com/tsuku4/scenario-extractor/blob/3420f8c9ddab443a01cd15dd1f412ab105698c6d/lcse/README.md)
- [LikeC system call argument classifications](https://github.com/ryutasu/YumeTrans/blob/19f7b34b267c8316873a1dcd9d61de40a7730077/galtl/engines/lcse/snx.py)
- [Loose entry and scenario organization](https://asceai.net/moonkit/)
- [LikeC machine notes](https://github.com/minirop/lcsebody/blob/caf76f22dd360e5188cb897d7ea8f4b6bf95ece5/bytecode%20notes.txt) and [disassembler](https://github.com/minirop/lcsebody/blob/caf76f22dd360e5188cb897d7ea8f4b6bf95ece5/src/main.rs)
- NEXTON script update references for [end_hantei.SNX](https://nexton-net.jp/~support/sup_baseson.htm) and [_okm.SNX](https://nexton-net.jp/~support/sup_liquid.htm)
- [Victoire_iOS VM semantics](https://github.com/xxl569/Victoire_iOS/blob/351e21a2ff22fbb849ad56d6afbbfdbac88e363f/crates/lcse10_core/src/vm.rs), [mask polarity](https://github.com/xxl569/Victoire_iOS/blob/351e21a2ff22fbb849ad56d6afbbfdbac88e363f/crates/lcse10_core/src/compositing.rs), [button frames](https://github.com/xxl569/Victoire_iOS/blob/351e21a2ff22fbb849ad56d6afbbfdbac88e363f/project/scripts/stage_overlay.gd) and [playback settings](https://github.com/xxl569/Victoire_iOS/blob/351e21a2ff22fbb849ad56d6afbbfdbac88e363f/project/scripts/main.gd). These are independent behavioral references. No source or binary from that project is included.
