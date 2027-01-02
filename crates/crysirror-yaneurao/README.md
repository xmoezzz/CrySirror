# Yaneurao

Mode: `adopt`. The Windows SCR profile keeps the native byte PC, return stack,
variables, menus and script waits in the adapter. The launch plan mounts
YanePack archives through [the shared readers](../crysirror-formats-arc/README.md).
Layers, text, transitions, video and sound are CrySirror services.

This profile is for the 2004 Windows executable with SCR scenarios. Other
YaneSDK applications can use the same containers with unrelated scripts.
See [the original dispatch](../../docs/native-api/yaneurao.md).

## Earlier Windows installations

Run `crysirror play GAME` on the installation folder. Choose Start with
Enter or the left mouse button. Advance with Enter, Space or left click,
hold Ctrl to skip, right click to hide the message box and press Esc to
return to the title. Use Up, Down and Enter or click a choice.

- *Wish* uses numbered `sc/scr%d.scd` members in `sc.dat`. Each starts with
  a 16-bit payload length and a 16-bit value of 4. It lacks the SCR header
  and label table used by the 2004 reader. The adapter runs branches,
  choices, graphics, sound effects and voices. Optional local CD audio uses
  names such as `CDDA/Track02.wav` (WAV, Ogg or FLAC). Day changes and
  ending sequences use simplified transitions. A missing portrait is
  reported and left blank.

  The second title row opens Load and the third opens Options. In a message,
  use SAVE or F5, LOAD or F9, and Env. for auto advance, message style
  and effects. The right-hand controls review history, advance text, hide the
  panel and toggle fast-forward. Save and Load use 30 numbered `.sav`
  records. Saving an occupied slot requires a second click. Installed slots
  are read-only and the client's save mount takes precedence. Thumbnail
  files and system-wide unlocks are not written.
- *Furimuite Cool Eye's* uses CP932 HTML files in `scn.dat` and separate
  interface and graphics banks. Its executable handles custom tags such as
  `NamePlate`, `FaceMark`, `StandCharaIn` and `BGCG`. The adapter follows
  fixed common events by calendar date. The panel game, character-specific
  conditions and ending selection are not yet connected. The title uses
  Start and Quit. The message panel blinks the configured wait prompt.

Runtime snapshots preserve the scenario position. Both early profiles
lack galleries. Furimuite lacks original save slots and settings menus.

## Playing the Windows disc edition

Open the installed folder containing `it.exe`, `scr.scd`, `data.dat`,
`rdata.dat`, `vdata.dat` and `sdata/`. The player uses a 640×480 canvas.
Left click or Enter advances, right click hides text, and Escape returns to
the title. Use the three message buttons for manual, auto and skip.
Click a highlighted room or move with the arrows and confirm with Enter.

F5 and F9 open the ten-slot save and load lists. A save resumes at the
beginning of that day. The installed `user.dat` seeds the profile if the
client has no save yet. Writes use atomic replacement in the save mount.

## Compatibility boundaries

The shared AVI path cannot decode the disc's Indeo 5 opening. The player
prefers compatible Ogg/Theora companions for `sdata/m00t.avi` (opening),
`m00c.avi` and `m00o.avi` (route endings) with the same stem and an `.ogv`
extension. A failed movie reports a warning and resumes the sequence. The adapter uses shared fades,
movement and shake, simplified room markers and paged gallery and replay
menus. Message timing, special cursors and original settings dialogs differ.
The calendar, music and unlock tables are specific to this executable layout.
