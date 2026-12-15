# Wagamama High Spec OC on Windows

## 2026-11-30 startup investigation

The selected local entry is `WagamamaHighSpecOC_ct.exe`. In the failing
native startup the KiriKiri information dialog named `numvalue_20.tft`
under a per-run temporary directory. A local launcher starts the same EXE
with process-scoped `TEMP` and `TMP` pointing at a writable game-local
directory. The original game generated an 8,312-byte cache and displayed
the localized title menu. The launcher passes no additional game arguments.

In the adapter, `main/multilang.tjs` takes a reference to a top-level
property before its textual declaration. The TJS2 compiler now registers
top-level property dispatches in the prologue and preserves the raw
dispatch for an unqualified `&name` read. A source fixture checks forward
reference, access after assignment, and deletion before the declaration.
The release TJS2 library suite passed 434 tests.

The original engine semantics were checked against the pinned KiriKiri Z
sources for [declaration registration](https://github.com/krkrz/krkrz/blob/fd5c4baa6a2ef5978db1bd043634351f48667daf/tjs2/tjsInterCodeGen.cpp)
and the [built-in scroll transition](https://github.com/krkrz/krkrz/blob/fd5c4baa6a2ef5978db1bd043634351f48667daf/visual/TransIntf.cpp).

With only the script and transition fixes, the desktop player mounted 11 XP3
archives and displayed the Japanese title after 1,100 headless frames.
The native localized launcher reads loose assets from its flat `Project`
directory. Selecting the reviewed launcher companion and resolving its
`Config.tjs` reproduced a second startup failure. The declared `MTLc3m.ttf`
is a four-face TrueType Collection of 33,969,260 bytes. Its individual
table sets are each smaller than 32 MiB and share most tables on disk.

The final Windows release run registered all four faces, loaded the
precomputed `numvalue_20.tft` mappings and displayed the Traditional Chinese
title and menu in a 1,650-frame offscreen run. The two font memory budget
tests passed, including admission and release of a large collection.
The single-face and four-face `System.addFont` integration tests passed
with locally supplied fonts. The four-face test checks registration count,
repeat calls and the published face indices.

Selecting Start displayed all seven story routes. Starting Kaoruko's
route exposed two adjacent empty PSB resource tables with a zero-width
element marker in the localized scenario. The shared reader accepts that
marker for an empty table and rejects it for a nonempty table.
The 3,600-frame replay then reached the first Traditional Chinese dialogue
line on this route. An isolated release test run of the unchanged codec
baseline passed 98 tests and failed two (timeline hold markers and the
single-cell vertex strip). With the new array fixture, 99 tests passed
and the same two failed.

Release verification of the shared compositor passed four tests on Windows,
including all twelve scroll edge/stationary combinations on a Vulkan GPU.
The KiriKiri bridge suite passed 43 tests with one unrelated test ignored.
Four storage fixtures passed, including the loose replacement and save-root
isolation checks.
