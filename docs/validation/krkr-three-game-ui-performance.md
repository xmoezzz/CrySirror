# KiriKiri menu and Ctrl-skip performance on Windows

The two release players in this comparison used the same Wagamama High Spec OC
compatibility changes and the same diagnostic instrumentation. The candidate
also cached placed-path hits and misses for ordinary KiriKiri mounts, skipped
loose-directory probes for archive search paths, and reused decoded images
whose owner, path, dimensions and encoded-content fingerprint matched.

## Opening a menu

Ten input tracks opened the pages below. The number is wall time in seconds
from the injected click to the frame of the last VM resource wait during page
construction. A resource wait can represent a cooperative yield during native
image work as well as waiting for a decode. The paired runs reached the same
menu script and produced a final frame of the requested page. Input readiness,
animation completion and desktop presentation latency were not timed.

| Game | Story selection | Settings | Save menu | Load menu |
| --- | ---: | ---: | ---: | ---: |
| Wagamama High Spec OC | 4.51 → 2.32 | 3.01 → 1.08 | 5.80 → 0.70 | 5.53 → 0.64 |
| Prumai Wars | | 4.45 → 0.83 | 4.40 → 0.91 | 3.01 → 1.17 |
| Karigurashi Ren'ai | | 3.87 → 1.69 | 4.29 → 0.31 | 3.41 → 0.62 |

There was competing build activity during the broader sweep. In a separate,
sequential pair, each Wagamama player opened settings, returned to the title
and opened settings again in the same process. The first open took 3.14 → 1.72 s
and the second 3.85 → 0.27 s by the same measure. On the second open neither
player reported a decoded-image metadata wait. Cooperative native image and
batch yields fell from 101 to 12. Wagamama's story-selection trace also repeatedly
entered `_copyButton2` while constructing its buttons. Preloading encoded data
alone cannot eliminate that work.

## Holding Ctrl in the prologue

The input tracks held Ctrl while the scenario advanced. Each measurement window
contained the same number of host ticks in both runs. Faster playback can reach
different images within that window. P95 is the 95th percentile of per-tick
work measured in milliseconds. For these offscreen runs it excludes pacing,
capture, and presentation of the final image to a desktop window.

| Game and window | Ticks | P95 in ms | Ticks over 33 ms |
| --- | ---: | ---: | ---: |
| Prumai, longer run | 1,100 | 185.7 → 61.6 | 471 → 205 |
| Prumai, separate short run | 410 | 110.2 → 50.3 | 123 → 71 |
| Karigurashi, longer run | 1,800 | 152.0 → 133.6 | 640 → 394 |
| Karigurashi, separate short run | 480 | 71.1 → 83.1 | 78 → 77 |

Karigurashi still has visible stalls. In its shorter candidate run the three
slowest ticks took 187, 174 and 153 ms. All three fell within one tick of
`loadImages` yielding for native image work and waiting for decoded metadata.
The trace identifies where to profile further. It does not attribute those
milliseconds to one specific decoder or to disk access.

## Repeating the measurements on another title

1. Keep the game entry, starting save, window of recorded inputs, tick count
   and pacing identical between builds. Use a separate writable save directory
   for each run. Record the first open, return to gameplay or the title, then
   reopen the same screen in that process to measure cache reuse.
2. Set `CRYSIRROR_HEADLESS_FRAME_CSV` to a new file for each run and
   `CRYSIRROR_KRKR_LOG_FILE` to the VM log path. Set
   `CRYSIRROR_KRKR_TRACE_TAGS=1` to identify the destination script. These
   runs used `CRYSIRROR_OFFSCREEN_PACING_MS=3` and one capture at the end.

   ```text
   crysirror play <game-entry> --headless --no-audio --frames <count> --input-track <track.json> --data-dir <isolated-state> --capture <final.png>
   ```

3. Check the exit code, the destination script and the final capture. The
   offscreen clock advances 16 ms per tick after frame zero. Match VM
   timestamps to CSV frame numbers before comparing `start_us` or
   `work_us`. For skipping, also check scenario progress and the frequency
   of slow ticks. Report title-specific regressions alongside improvements.

## Ctrl skip follow-up, 2026-12-01

The baseline for this follow-up includes the menu improvements above.
Profiles of Karigurashi's prologue placed most of the longest ticks inside
the conductor callback. A separate instrumented run attributed repeated work
to `getNextTag` and `eval`. Parser retry checkpoints called `store()` before
each item, including a character of dialogue. This copied every macro name
and body each time. Checkpoints now share the parser's copy-on-write macro
table. Changing a definition detaches the live table, so an earlier checkpoint
continues to restore its original contents. Persistent snapshot encoding and
decoding still write and read the definitions by value.

Anonymous single-context TJS expressions reuse compiled code within one VM.
Each evaluation receives the current receiver and executes its side effects.
The cache bypasses preprocessor input and nested contexts. Native reference:
[krkrz expression cache](https://github.com/krkrz/krkrz/blob/fd5c4baa6a2ef5978db1bd043634351f48667daf/tjs2/tjsScriptCache.cpp#L104-L142).

During Ctrl skip, a resumable conductor that has already spent 28 ms since
its first tag this tick yields before consuming the next tag. Retrying
preserves the script cursor. The host can process a key release while keeping
the last complete picture on screen. This checkpoint cannot interrupt an
individual tag or a synchronous callback. Using the shorter 6 ms native batch
budget also reduced long ticks, but Karigurashi took 8.76 s to cover the same
35 pages that took 6.02 s in its paired baseline run.

The desktop offscreen runner pressed and released Ctrl with identical input
tracks for both players, using fresh scratch saves for each run. The Karigurashi
and Prumai tracks cover their prologues. Each returned `[p]` records the wall
clock and a cumulative digest of all preceding dialogue characters in the
selected scenario. This permits comparing equal amounts of dialogue even when
the players reach different points in the same number of ticks. Wagamama's
route uses a separate scenario reader, so the same page count is unavailable.

| Replay | Held ticks | P95 work (ms), baseline → candidate | P99 work (ms) | Ticks over 50 ms |
| --- | ---: | ---: | ---: | ---: |
| Karigurashi | 1,800 | 72.7 → 35.8 | 92.9 → 47.5 | 214 → 16 |
| Prumai | 1,100 | 46.2 → 35.3 | 71.0 → 48.1 | 30 → 11 |
| Wagamama, Kaoruko route | 950 | 34.3 → 36.1 | 49.1 → 48.1 | 7 → 8 |

The scripts received Ctrl release once and reached a click wait on all three
tracks. The first 199 Karigurashi pages (4,451 character events) and the first
121 Prumai pages (2,369 events) had matching cumulative digests. Wall time
from page 5 to the last common page fell from 25.87 to 24.15 s in Karigurashi
and from 17.47 to 17.07 s in Prumai. The longest intervals between these
pages were 966 → 921 ms and 787 → 786 ms respectively. Prumai's 99th
percentile between-page interval rose from 442 to 509 ms. These include
scenario waits and effects. A reduction in slow CPU ticks does not establish
a corresponding reduction in every visible pause. Wagamama had no consistent
speedup in this pair.

With tag tracing and VM file logging both disabled, the candidate's P95
tick work was 35.3, 32.7 and 34.6 ms respectively. No tick in those three
held intervals exceeded 100 ms. These repeats did not record page timestamps.

Release checks passed for the TJS2, KAG and KiriKiri library suites and the
two engine bridge cases covering held-Ctrl repeat and release while sound
preparation is pending. These results cover offscreen playback with audio
disabled. Desktop input-to-present latency and physical display frame rate
were not measured.
