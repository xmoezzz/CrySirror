# Yaneurao Windows SCR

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
