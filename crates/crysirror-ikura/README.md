# Ikura GDL

**Mode** `adopt`. This workspace crate runs ISF records directly. It owns
the instruction pointer, script and label call stacks, packed flag masks,
integer operations, timing, message commands, option definitions and page
references. The host owns the window, shared scene, image decoders, mixer,
media surfaces, resource mounts and save capability. No Windows executable
runs inside the player.

## Installation and storage

The launcher matches an executable and its SUF file, checks the
`[StartUpInfo]` section, opens the ISF archive through the shared
`ikura/drs` reader and validates the entire `START.ISF` instruction stream.
Mounts preserve the original directory as the asset root. `ikura-isf`,
`ikura-ggd`, `ikura-data`, `ikura-se`, `ikura-mid`, `ikura-voice` and `ikura-wmsc`
identify the respective archive namespaces. Additional extensionless DRS banks
can be selected by `F0` after the launcher validates their complete directory
and payload ranges. A bank change affects future loads. The active script
and file return stack retain their volume names. Loose movies stay at the root.
CD playback searches `CDDA/TrackNN.wav` or `.ogg`, then the music volume and
mounted media. A missing disc records `missing_cd_track` in diagnostics.
On two-sector WMSC volumes that end at the aligned logical length,
a truncated final WAVE entry reports an error on access. Complete earlier
tracks remain available.

Startup checks and runtime script loads pass each original DRS member through
the shared script reader once. The parser accepts normalized ISF only.
One bounded worker loads scripts from client-scoped readers. The VM installs
a completed script at its next step. Audio preparations use the host channel
service. A movie becomes visible after its first published frame and releases
its layer before removal. VM snapshots store logical state and script offsets.
The two common banks use `ikura-common.json` under the save mount. The
separate packed flag interval uses `ikura-flags.bin`. Original
Windows save-slot files and in-flight audiovisual playback are not restored
by that format.

## Host boundaries

The GAN sequencer uses a bounded worker for keyframes and delta frames
and publishes each completed frame through a client surface. Each of its
two buffers retains its own reference chain for snapshot reconstruction.
Name entry uses a host text session and validates full-width Windows-31J
characters. Dialogs and choice groups use shared layers. A page-derived
hit mask or BMP export freezes that page through detached layer capture.
File work runs outside the VM tick.

The desktop effects stay within the player. `B2` changes the presentation
background around the viewport. `FD` offers a background preview, a numbered
BMP export into the client's `BMP` save directory or cancellation. Existing
files are skipped. Neither command modifies the OS wallpaper. `09` requests
a Windows executable and fails explicitly because the client has no external
process capability.

## ISF

The classic profile stores the label table before the record area.
The later profile adds a four-byte `YUKI` marker. Both use a short or extended
record size that includes the record header. Branch labels must address an
instruction boundary. Value operands encode a signed 30-bit payload, an
indirection bit and a random-range bit. Dialogue is a second instruction
stream with compact punctuation, kana, Windows-31J pairs, and embedded
speaker and formatting commands.

The [dispatch map](ISF.md) identifies the Windows handlers. Coverage is
partial. In particular, message formatting, input modes, voice routing,
system options, transitions and common data conversion differ by version.
Defining an option does not create a native desktop settings dialog.
The later profile adds `78` for voice selection and `8D` for click waits.
Inline message commands set the initial text colour, identify the speaker,
play the associated voice and query read state. The `EF` voice layout is
inferred from the option screen, speaker aliases and dialogue file names.
Only selector 7 with fields 5 and 2 and matching D7 groups is accepted.
`E6` exposes these groups as voice switches. Checkpoints retain the
selected row, tentative switches and panel visibility. Cancelling a restored
panel removes its layers and preserves the last confirmed switches.

In the classic profile, right-click opens the shared context menu when
`F4` permits it. `F5` controls the SAVE command. Opening the menu suspends
ISF input polling and pauses the script counter. Resume preserves the
remaining wait. The classic slot selector has five pages of ten slots
and keeps its files separate from YUKI. Read skip tracks dialogue records
by volume, script and offset for the session and merges them on slot load.
Properties controls BGM, effects volume and automatic advance timing.
HELP shows in-game instructions. Returning to the title uses the previously
loaded TITLE.ISF member.

The YUKI style 5 message window uses the six assets registered by `21`.
At a dialogue wait the adapter reads the indexed menu mask on a worker.
Its seven rectangular labels place the command rows and the MENU, SKIP
and AUTO buttons. Right-click, Escape or Space toggles the window when
no panel is open. LOG shows up to 100 recent messages. OPT. sets the
automatic advance interval and opens the registered voice switches.

SAVE and LOAD use five pages of ten CrySirror slots. F5 rotates through
ten quick slots and F7 loads the latest one. LOAD also exposes the Quick
page. Loading restores the dialogue wait, script and visible pages.
Background music starts again from the beginning. The original Windows
save format and the full Windows settings dialog remain unsupported.

The `62` pan handles
full-screen mode 1. The `8A` interaction map uses raw 256G palette indices.
Its planes load on workers and rebuild from asset references after restore.
The classic window skin uses a stretched image for resizable frames.
The icon atlas includes resting and focused states. The history panel uses shared text layers and does not reproduce the classic counter skin. Stretch mode
1 keeps destination layers beneath transparent pixels and does not apply
the original black colour key. The `58` page fill uses solid colour for zero mode. Nonzero modes
capture the destination page and apply the shared RGB XOR operation to
the clipped rectangle. Each client retains at most 128 live patch images
and 4 MiB of patch pixels. The original page and operation are sufficient
to restart a pending fill. Completed patches restore as immutable image
uploads and remain live while referenced by another page. The `22` indicator shows the first 16-pixel frame.
An unsupported service reports the
module, record byte offset and opcode. Recognizing a volume or validating
its record boundaries does not establish that its runtime is supported.
