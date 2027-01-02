# CrySirror EAGLS

Mode **adopt**. The adapter owns the Windows event interpreter. A task pool
loads the current event through the VFS, obtains image dimensions and indexes sounds. CrySirror owns the
clock, input, text layers, decoding, mixer and device lifetimes.

The boot event is `IniScriptPri.dat`, either loose or in the script volume. An
event starts with 100 entries of 32 bytes for a CP932 label and a little-endian
u32 byte offset relative to the following script. Calls can load other files in
the same directory. Snapshots store VM state, not original Windows save files.

## Volumes

The launcher mounts the script, picture and sound volumes named in
`EAGLS.INI` over their folders. Loose files replace members of the same name.
The [shared reader](../crysirror-formats-arc/src/legacy/e/eagls.rs) handles the
following ciphers. All of them XOR data with a key indexed by a random number
modulo the key length. The keys are engine constants and every seed is stored
in the file, so no title-specific key is needed.

| Data | Range | Generator | Seed | Key |
| --- | --- | --- | --- | --- |
| IDX | All but the last four bytes | C runtime `rand` | Last four bytes | `1qaz2wsx…` keyboard sequence |
| Event `.dat` | Every second byte after the 3600-byte label table | C runtime `rand` | Last byte, signed | `EAGLS_SYSTEM` |
| GR picture | First 5963 bytes of the LZSS stream | Lehmer or C runtime `rand` | Last byte | `EAGLS_SYSTEM` |
| Older script | All bytes after a 136000-byte header | None, the key repeats | None | `ADVSYS` |

IDX records are 28 or 40 bytes. The reader tests script ciphers on several
members and picks the one that yields text. A GR generator must yield a valid
bitmap header. The 28-byte records, the C runtime GR variant and the older
script cipher follow GARbro and are only covered by synthetic tests.

## Instruction boundary

The Windows executables with PE timestamps `4d9bd56e` and `53aa4942` use
the same 139 command IDs in 174 slots. The scanner rejects unassigned slots.
It reads CP932 event labels, comments, history marks, bookmarks, numbered
blocks, voice cues, dialogue, assignments and decimal commands. Postfix
expressions use signed 32-bit arithmetic, comparison and logical operators.
The native `^` operator performs bitwise AND. Array indices may nest,
contain spaces or end at the operand boundary without a closing bracket.
An index must still fall within the register's allocated range.

| IDs | VM behavior |
| --- | --- |
| 0–4, 6–9, 11–12 | Load, clear, copy, alpha blend, label-select and present Gra image regions. Read picture dimensions and configure window and screen bounds. |
| 10, 13–20, 29 | Configure mouth sprites, image filters, background projection, indexed layers and child regions. Commit staged changes in drawing order. |
| 21–25 | Manage offscreen slots and message modes. Blend two images with a timed crossfade or grayscale rule and generate a mask from an indexed plane. |
| 26–28 | Return integer line, quadratic and cubic coordinates. |
| 30–39 | Wait for input, sample a label map, test a rectangle, read pointer and key state, consume clicks, set keyboard simulation and control cursor movement and trails. |
| 40–49 | Set bookmarks, jump, call, return, operate ten timers, wait and manage subtitle and thumbnail state. |
| 50–59 | Manage typed registers, CP932 substrings, indirect writes, random values, decimal formatting, equality and C32 strings. |
| 60–69 | Open, control, probe, seek, query, suspend and close movies. Bind frames to a Gra plane or a separate playback layer. |
| 70–72, 74–75 | Set selection records, choose with keyboard or pointer, configure menu cursor and retain a selection snapshot. |
| 80–89 | Spawn, cancel, query, lock, sleep, resume and suspend cooperative script threads. |
| 90–94, 172 | Configure, edit and read text through the host IME session, including modal text entry. |
| 100–101 | Play, loop, pause, fade and stop seven logical wave channels. |
| 110–115 | Set message backgrounds, dialogue and name bounds, open the message menu, draw text and store layer reset flags. |
| 120–125 | If, else, else-if, repeat until nonzero, break and continue. |
| 130–132 | Browse music, CG, replay and movie pages using the executable's gallery tables and button maps. |
| 133–149 | Exit, reset layers and local variables, configure playback, return to title, select routes, use save slots and quick slots, dispatch system panels and manage history. |
| 150–161 | Configure fonts and colors, read and write dialogue, register, render, clear and remove text planes. |
| 170–171, 173 | Populate a contiguous integer table, persist global registers and parse decimal text. |

Command 147 uses the register banks declared by the initialization script.
The 2011 `_Combo` profile returns to the scheduler for selectors 3, 10 and
11 and opens the clear-save panel for 4. The 2014 `_SystemCCS` profile
uses 3 for the alternate calendar, skips 4 and opens or closes the preview
with 10 and 11. The preview uses phase slot 1, separate from the transitions
in slot 0.

## Host mapping

Five cooperative script slots share registers, drawing state and audio. Each
slot keeps its own event file, call stack, block stack and waits. A script
transfer waits for its event read to finish. Timing can differ from the
original Windows workers. Save slots and global registers use the client's
save mount. Windows save files are not interchangeable with these snapshots.

Gra layers use shared image, text, sampling and transition operations.
Commands 8, 25 and 31 use the host region-map service. Indexed GR bitmaps
retain their original palette indices. For BGRA maps the fourth byte is a
button identifier, including zero for unassigned pixels. The worker normalizes
row order before hit testing. Command 34 reads a latched press and its
coordinates even when an asynchronous load delays the next input query.
Command 38 reads the current held state and pointer position.

The music and gallery panels use the button plane both to test clicks and
to mask the hover artwork. Each panel keeps at most one highlight job and
one published highlight image. The two music layouts use different volume
slider coordinates. The secondary mouse button returns from a browser.
Gallery records use the native page tables and test for the existence of
the corresponding register, including a register whose value is zero.

Two-source blends use a previously submitted source frame. The soft mask
edge spans 64 levels. The tile reveal uses an ordered pattern,
and sustained light fades use a backdrop filter. Other native wipes fall
back to crossfade. Repeated blur beyond the snapshot nesting budget uses
fewer passes with a larger radius. The cursor trail uses additive primitives.
Custom cursor shapes, font matching and window placement can differ from
the Windows application.

Dialogue uses command 110's normal artwork, hover artwork and button map
in slots 0–2. Commands 111 and 112 place the window, text and speaker.
The map is local to the window. The player retains the click coordinates
while a worker prepares the map. Menu, Auto, Skip, Save, Load, History,
Quick Save and Quick Load consume the click before the waiting script.
Right click or Space hides the window. The next click restores the same
line. Up or wheel up opens history. A slot load redraws the active line
without recording it again or resuming another script.

Command 154 sets the face and outline colors for unread and read dialogue.
Command 150 controls font metrics, opacity and outlining. Both the speaker
and body use the selected pair. Inline `C`, `S` and `F` change the face color,
outline color and font slot. `R` restores the line defaults and `E` starts a
new line. Ruby annotations are not typeset. History stores plain text.

Advancing a numbered line marks its `&` ID (0–99999) as read. The client
save mount stores these flags and the System menu's read color setting in
`eagls-read.bin`. Loading a slot leaves both intact. Disabling read colors
keeps recording progress.

Auto waits for a reading interval and any known remaining voice duration.
The reading interval and skip policy do not reproduce every Windows
configuration option. The title-specific phone and AIR MODE hotspots
and the alternate shortcut plane are not wired to the dialogue controls.
Dialogue uses channel 6 for voice and timed mouth sprites. Without an audio
duration the player uses character timing.

The system popup uses message slots 3 and 5 for the parts sheet and button
map. `MenuSystem` and `MenuSystemC` in `EAGLS.INI` specify the screen
rectangles and source offsets. The map stays relative to the message
window. Its labels select exit, configuration, title or animation options.
The opening fade applies to the popup. Closing it removes its layers.

The 1024 × 768 save, load, history and animation panels use the game's
artwork, hover images and button maps. Save and load have ten pages of
four or nine slots, depending on the map. The slot list shows numbers and
a text excerpt. The host clock supplies the save date, and the most recent
slot is marked when storage provides modification times. The shared snapshot
painter rebuilds the saved scene for each thumbnail. Previews omit live
movies, generated masks and compositions over the preview budget.
Overwriting or deleting an occupied slot requires confirmation. Only
CrySirror slots are writable. The list omits the native autosave bank.
History shows four entries at a time
and can replay recorded voice cues. Older snapshots lack these cues.

System settings and confirmations use host controls. The settings expose
the message speed, pointer movement and effect speed registers plus read
colors. The Windows font, display and mixer dialogs are not reproduced.
Installations missing the relevant UI artwork use a text menu.

For repeating streams, command 100's fifth field gives a byte offset from the first PCM
sample in the WAVE data chunk. A worker reads the WAVE headers and translates
whole interleaved frames into the host's loop position. Playback starts at
frame zero. A nonzero offset overrides the start of a forward sampler loop
and preserves its end. Resident sounds (fourth field zero) and one-shot
voices do not use stream offsets. Playback positions are outside snapshots.

Movies use five host player resources and files in
`movie/`. Presentation starts after the first published frame. Closing a
movie detaches the bindings before releasing its resource. Snapshots require
closed movies and no pending loads, active IME or modal UI. Selection masks
are stored as source names and label mappings. The host recreates their
image resources on demand after a restore.

The host display replaces DirectDraw probing and the Windows performance
dialog. Unsupported gallery tables, game-specific system panel selectors,
scan codes and copy flags produce errors. A nonzero stream offset must
identify a complete PCM frame inside the data chunk. The adapter rejects
compressed sources without an exact byte-to-frame mapping.
