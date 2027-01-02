# Yaneurao

Mode: `adopt`. The Windows SCR profile keeps the native byte PC, return stack,
variables, menus and script waits in the adapter. The launch plan mounts
YanePack archives through [the shared readers](../crysirror-formats-arc/README.md).
Layers, text, transitions, video and sound are CrySirror services.

This profile is for the 2004 Windows executable with SCR scenarios. Other
YaneSDK applications can use the same containers with unrelated scripts.
See [the original dispatch](../../docs/native-api/yaneurao.md).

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
