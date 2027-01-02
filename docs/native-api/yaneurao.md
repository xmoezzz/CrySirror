# Yaneurao and YaneSDK for Windows

The dispatch below belongs to the 2004 Windows disc release of *Itsuka Furu
Yuki*. The interpreter is in `it.exe`, not its setup launcher. Addresses refer
to that image at 0x400000. CrySirror reads its data tables through the asset
capability. It never loads the executable as native code.

## Program and instruction layout

The loader at 0x40f2e0 reads a 16-byte SCR header and an array of 16-byte
records, each with a 12-byte name and a byte offset into code. The dispatcher
at 0x40f860 reads a little-endian word opcode. In the table, W is a signed
16-bit argument, S a byte-counted CP932 string with a 16-bit length, and P
a 32-bit code-relative byte offset. A call saves the next instruction's byte
offset. A top-level return passes control back to the current host sequence.

| Hex | Operands | Operation |
| --- | --- | --- |
| 00, 05 | — | Return |
| 01 | S | Enter label and update seen events outside replay |
| 02 | S | Expand name token, show text and wait for advance |
| 03 | — | Reset message state |
| 04, 06 | P | Call or jump |
| 07, 08 | — / P | Clear or append indirect targets |
| 09, 0A | W | Jump or call using the indexed local |
| 0B | WW | Wait for time, effect or voice |
| 0C, 32, 33 | — | Native fall-through cases |
| 0D | — | Request message clear |
| 0E–0F | W | Window and advance policies |
| 10 | — | Clear message |
| 11–12 | W | Large text and next speaker |
| 13, 16 | S | Background replacement and transition |
| 14–15 | W | Black or white screen |
| 17 | WWW | Zoom, shift or reset with duration |
| 18–19, 1B | WS | Occupy one of three portrait slots |
| 1A, 1C | W | Clear a slot or all portraits |
| 1D, 1E, 1F | — / SP / — | Reset choices, append a destination, wait for selection |
| 20, 21 | W / WW | Fade in or out |
| 22 | WW | Shake |
| 23–24 | W / — | Start or stop music |
| 25–26 | W / — | Start or stop sound effect |
| 27 | S | Voice |
| 28 | WW | Assign local |
| 29, 2A | WWW / WWWW | Arithmetic and bounded arithmetic |
| 2B | WWWP | Compare and branch |
| 2C–2E | WW | Read shared value, assign shared immediate, store local |
| 2F | S | Load an indexed hit mask |
| 30 | WWWP | Bind region, cursor, length and table |
| 31 | — | Suspend until a region is selected |
| 34 | W | Show a room preview and resume the script |

Hotspot tables contain six-byte records with marker 0x32 followed by P.
The marker does not imply an extra operand in the ordinary dispatch loop.
The mask uses palette indices directly. Arithmetic selectors 0 through 4
mean assignment, addition, subtraction, multiplication and division.
Bounded subtraction and division use the immediate as the left operand.
Comparison selectors 0 through 5 are equal, unequal, less or equal, less,
greater or equal and greater.

## Calendar, unlocks and persistence

The day driver at 0x4094c0 uses 156-byte records starting at 0x4c02e8,
with morning, fixed and evening labels and two banks of six visit entries.
Room selection consumes visits, advances event counters and excludes
paired characters. The final search uses its own room and ending targets.
The gallery table starts at 0x4bf4d8 and the replay records at 0x4c21d0.

The 4,416-byte `user.dat` has a 14-byte signature, a little-endian
complemented byte sum, 64 bytes of CG flags, 32 bytes of completion and
replay flags, 24 bytes of settings and ten 428-byte day records.
The original loader and writer are at 0x409010 and 0x409260.
A checkpoint holds the date, game variables, event counters, room and
CP932 name. The derived schedule and process addresses are rebuilt at day
start. Exact mid-line suspension uses the separate runtime snapshot API.

## Numbered SCD

The Wish executable dispatches opcodes 00–20 through the table at
0x40abf4. Each scenario has a little-endian payload length and header
size, followed by records beginning with an opcode and an inclusive byte
length. The destinations consumed at 0x40c800 are record ordinals.
A branch at 0x40c8f0 compares a flag with a word constant and passes a
jump mode and destination to the same routine. The first 256 flags are
local and the remaining 384 are global. Each choice in 17 occupies
56 bytes including its fixed caption buffer and target.

The image handler at 0x40b610 distinguishes the destination layer at
offset 2 from the portrait position encoded by 0a, 0b or 0c. The three
centers are 480, 320 and 160 respectively on a 640 by 480 canvas. The clear handler
at 0x40bd10 takes the layer from offset 3. Effect and voice requests
use different banks. Opcode 11 carries a CD track number.

The Wish title pairs `gr/B00D.jpg` with `gr/I4.jpg`. The base contains
all labels. The highlight sheet has four 208 by 32 strips at x 216,
starting at y 320. Drawing the entire sheet would cover the background.
The message box uses the upper 132 rows of `I0.yga` or `I1.yga` at y 338
(0x40a24d, 0x4d797c). Button highlights start in the next band at y 136.

The loader at 0x409be0 and writer at 0x409c80 use 30 zero-based
`data/usersavefile%2d.sav` records of 0x1600 bytes. Slot numbers are
space-padded. `SW%2d` occurs at both ends. The date starts at 6, the
scenario word at 0x16 and the record index at 0x18. Local flags start
at 0x1c. A load resumes with the saved record (0x4079f6) so saving
a waiting message records its own index. Layer names start at 0x41c
with a stride of 32 bytes. Portrait anchors are at 0x4dc and 0x4dd,
and the track is at 0x4e0. The sixteen history records at 0x4f9
are 0x110 bytes each, newest first. The adapter restores their text.

## HTML scenarios

Furimuite Cool Eye's uses CP932 documents. Scenario numbers are row
indices in `cfg/SCENARIO.CSV`. The event reader at 0x404809 loads
`cfg/event_list.csv`. Fixed common events have a positive date and
owner 5. Multiple alternative endings can share a date. The separate
panel table is read at 0x4043e1.

The command checks at 0x44facf, 0x44fb73 and 0x44fc90 handle background,
portrait entry and portrait exit. The portrait image index precedes the
slot on entry. The slot alone identifies the portrait on exit. Graphics
and audio indices are zero-based rows in the corresponding definition
files. The message layout comes from `cfg/layout_define.txt`. A commented
name table disables name plate rendering even when the tag is present.
`BR` inserts a line break and `HR` ends the message.

The title menu pairs a label with a black alpha mask carrying the
`k` suffix. Draw the selected mask underneath its label. The message
button table reserves four entries each for close, rewind and advance.
This profile leaves those groups undefined. The thirteenth entry
names the waiting prompt. `#mes_next` supplies x, y and the blink
half-period in 30 Hz ticks.
