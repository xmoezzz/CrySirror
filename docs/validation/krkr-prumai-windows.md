# Prumai Wars on Windows

## 2026-11-30

The tested executable was `プラマイウォーズ.exe` with both copies of
the matching v1.1 Simplified Chinese patch. Its PE32 `prmi.tpm` identifies
itself as `xp3dec.dll`. Static inspection traced `V2Link` to the engine's
XP3 extraction callback registration and `V2Unlink` to clearing it.
The shared XP3 reader already recognized the filter and verified decoded
entries. Launcher detection now associates the reviewed revision with
registration-only startup. The native module is read as data.

The game also loads KAGParserExb 1.02. The adapter selects its multiline
and parameter macro behavior and supports the original pair-array save
layout. Parser profile gaps are recorded in
[the KAG ledger](../../crates/crysirror-kag/SATD.md#satd-kag-exb-parser).

The Windows Release player built successfully. The KiriKiri engine bridge
suite passed 42 tests with one ignored. A focused test stores and restores
an Exb parser inside a call with a multiline tag and a parameter macro.
The launcher test also passed for the archive companion selection guard.

Windows offscreen replays used independent copies of the native save root:

- The title loaded and a new game displayed Chinese dialogue.
- The Load menu displayed the native `product_pm_ma95.bmp` thumbnail.
  Confirmation read the save payload at byte 36,906 and resumed the common
  route.
- The Save menu wrote `product_pm_ma0.bmp`. A separate process read it
  through Load and resumed the common route.
- F5 and its confirmation wrote quick slot 80. F6 and its confirmation
  loaded that slot after advancing the dialogue.
- Holding Ctrl after loading slot 95 advanced to `*共通0:69` with an explicit
  font and `*共通0:45` when repeating the track with automatic font selection.
  Both replays reached 5,850 frames without a runtime error and settled
  with skip mode 0 after release.

The gameplay runs used the offscreen Vulkan renderer with audio output
disabled. They cover these startup, persistence and input paths. Later
routes, audio output and interactive frametime parity remain unmeasured.

The owner subsequently accepted the Windows build in interactive play.
They reported occasional stutter during fast-forward. That performance
case is deferred to the cross-game fast-forward review.
