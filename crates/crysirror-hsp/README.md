# Hot Soup Processor

CrySirror implements an HSP3 AX interpreter in Rust in `adopt` mode. Its
adapter ID is `hsp`. Launch a directory with `crysirror play GAME`. The
launcher prefers `start.ax`, accepts a sole or explicitly selected AX file,
and can mount a standalone DPMX or DPM2 file with a root `start.ax`. AX
objects contain compiled code. An HSP source file alone cannot start a game.

## Runtime contract

The launcher checks the HSP3 header, segment sizes, label table and branch
destinations. The AX loader reads a bounded, client-scoped asset on a worker.
Only the owning VM installs the resulting immutable program. The default
screen is 640 by 480. Dish and GP read positive `wx` and `wy` values up to
8192 from a client-local `hsp3dish.ini`. A leading constant `screen` or
`bgscr` takes precedence.
The host provides the window, input samples, monotonic clock, layered
graphics, text, image decoding and prepared audio playback.

The [AX dispatch map](src/native.md) distinguishes the HSP 3.8 beta 2
compiler vocabulary, platform profiles and extension bindings. Type 12
dispatch is program-specific. The VM binds value and reference arguments,
module instances and fields, constructors, methods, return registers and
cleanup functions. The run instruction unloads the current script and
its audio after cleanup, loads another client-local AX object and supplies
its command line via dirinfo(4). Variable properties support fixed type
and fixed value checks, with guest errors 43 and 44. The loader reads
fixed variable declarations from AX options. The vartype function
distinguishes a variable from a literal type name. Debugger notification
flags are unavailable. Command calls can yield. Expression functions must
return within their execution budget without suspending for waits or I/O.

Script state includes arrays, note selections, indexed aliases, binary
buffers, loop and call stacks, object slots, input handlers, media slots
and deadlines. A host snapshot requires outstanding preparation, file
requests and unpublished drawing batches to settle. A guest save file
has its own byte layout and is independent of a host snapshot.

## Resources and storage

The shared `hsp/dpm` reader indexes stored, unprotected members and exposes
bounded subranges. The desktop export worker uses this reader. Compiled
AX objects export as script files without source conversion. The chdpm
command mounts plain archives with default optional arguments. Mounts
retain client-relative names and reopen through the asset root on restore.

File commands read the client's save overlay first, then the AX asset
directory. Writes, copies, directory creation, BMP exports and deletes
target the save mount under `hsp-files`. Directory changes are virtual.
The game:/ prefix returned by dirinfo denotes the guest root. Host paths
and personal directory names are unavailable. System queries expose the
host OS name, language flag and reported logical CPU count. String
conversions use UTF-16LE and Japanese Windows CP932 in guest buffers.
The guest cannot change the host process directory or leave its roots.
Directory listing accepts a literal name or one asterisk and modes 0–3
and 5–7. Dot names supply the hidden flag. The mod_appconfig.as APPDATA
request resolves to the client root (`game:/.`) and configuration writes
stay in client save storage.
Binary buffers use little-endian numeric cells and retain embedded NUL
bytes. Memory files freeze a bounded read-only copy. File and image work
runs asynchronously. Only the VM owner installs results and advances
past the operation. A single binary read or variable block is bounded
to 8 MiB.

The strexchange instruction uses a compiler-supplied DS index and a
plain strmap file. Records match the original byte length and checksum.
The first match wins. Mode bit 0 requires every record to match. An
empty filename restores the original literals. Replacements belong to
the current VM and persist across snapshots.

## Windows and graphics

Each HSP screen has its own cursor, color, dimensions and copy settings.
Screens share one host window. Offscreen buffers have no input surface.
Canvas copies freeze the source content at the point of transfer. The
adapter supports copy modes 0, 1, 3, 5 and 6, rectangular zoom, rotation,
cell sheets, solid and textured quadrilaterals, ellipses and gradients.
Dish also supports modes 2 and 4 as source-over copies with full or
rate-scaled opacity. Dish rates use 255 for full opacity. Windows keyed
copies in modes 2 and 4 are unavailable. Dish gfilter selects nearest
or linear sampling for scaled transfers.
Viewcalc supports reset, staged affine columns and the 2D view with
inverse pointer mapping. Perspective division is unavailable. Feedback
between offscreen buffers waits for a client-owned capture so frame
history stays bounded.
Pixel queries and BMP capture require a host Canvas capture presenter.
Window viewports scroll over the original backing bitmap. Palette mode
has a shared pending table and per-window committed colors. Palette changes
affect subsequent drawing only. Existing pixels retain their RGBA values.
Dish offscreen buffers accept celbitmap uploads in modes 0 (BGRA) and 1
(RGBA). Snapshot reconstruction keeps up to 4096 distinct bitmap uploads
within a 4 MiB raw pixel budget and the overall snapshot size limit.
The GL semantics of modes 16 and 17 capture the upper-left region of
the selected canvas using the named offscreen buffer's dimensions.
Both modes store bottom-up RGBA bytes in an integer array, preserving
the unused tail. Star-field texture modes are unavailable. Color
multiplication applies to ordinary blits and cells.

Text uses the default host face and estimated advances. Windows syscolor
reads the portable Win32 system palette. Windows sysfont applies stock
font metrics for indices 10–14, 16 and 17. Zero and unknown indices fall
back to FixedSys size 14. The VM keeps the requested metrics per screen
without obtaining a native font handle. Windows font supports bold,
italic, underline, strikeout and grayscale antialiasing. Buttons can take
normal, pressed and hover images from another buffer. Layer controls
dispatch initialization, redraw, parameter and explicit removal callbacks
in the guest. Object information exposes selected scalar fields. An
editable input or multiline box needs a host text input presenter while
focused. It accepts committed text, Backspace and multiline Enter. Native
selection, caret navigation and scrollbars are unavailable. Wheel events
use one signed 120-unit step and clear on read.

Host close requests dispatch onexit. The oncmd handler accepts left
and right mouse presses and releases (0201, 0202, 0204 and 0205 hex)
for each window. No general native message loop is exposed. Dialog
modes 0 through 3 use host modal buttons with OK or Yes/No results.
Native warning icons, file choosers and color pickers are unavailable.

## Guest addresses and Windows services

`varptr` exposes client-local byte offsets. `dupptr` can map an in-bounds
region as whole integer, int64 or double elements, or as a string buffer.
Overlapping views share writes. Reallocation expires old addresses.
`libptr` exposes read-only AX declaration records. The only indirect
`callfunc` binding is the declared GetEnvironmentVariableA signature for
the virtual APPDATA directory. Other procedure addresses are rejected.

Window and child handles are scoped to the machine and retained across
snapshots. `winobj` supports visible STATIC, push button and checkbox
children. `sendmsg` handles caption length, reading and writing, button
check and click operations and the edit length limit. The virtual display
advertises the main canvas in full colour. `chgdisp` requests fullscreen
from the host for that mode and restores the prior state on reset or exit.

Automation supports an in-memory Scripting.Dictionary with scalar keys
and values, IUnknown and IDispatch queries, method results, and typed
or binary SAFEARRAY conversions. The Forms.CommandButton.1 profile
supports Caption, Enabled and synchronous left-button down, up and click
events on its default connection point. Event arguments can be received
as native guest values, strings or variants. Other classes cannot start
a native server. The controls use the client UI and its font metrics.

`mci` accepts client asset names and local aliases for audio open, play,
repeat, pause, resume, stop and close. Mode queries use the channel
state. Length and position need mixer metadata and use milliseconds.
`exec` accepts HTTP(S) open requests through the desktop provider with
mode 16 or an explicit open verb. A denied operation raises guest error
14. No shell, file association or print operation is available.

## Dish and HGIMG4

Sprite tables include pattern links, fixed-point movement, rotation and
zoom rates, gravity, rebound, timers, fades, priority, parent links,
decorations, life and attack values. Sprite callbacks run synchronously
between motion and drawing. Map commands bind an integer array, scroll
and group cells, report notices and contacts and resolve collisions.
Map filters include block bits. Rotated sprite rectangles, moving
platforms and additive and subtractive decoration modes use the sprite
transform and effect fields. The guest random stream drives randomized
decorations. System requests cover solid clearing and the host timer.
The desktop devinfo profile exposes the host OS name and an empty
device error string. An unknown key leaves the destination untouched
and returns −1. The desktop devinfoi profile converts a non-integer
destination to integer zero before reporting an unavailable key with
−1. Desktop Dish rejects device parameters. The hsp3cl file form can
update an existing file only within the client save directory. The mmsystem control can tear
down the client audio bank and enable a fresh one. Dish mes supports
shadow, outline, light and copy-mode flags, using the window object color
and the effect size supplied to font.

Dish httpload queues one GET or form POST. Polling HTTPINFO_MODE starts
and advances the host job. The host must grant the exact origin to this
client. There is no default grant. A second request while busy returns
−1. HTTPINFO_DATA transfers the response as binary string storage and
clears the receive buffer. Snapshots exclude in-flight requests.

The Linux socket commands use a separate local TCP capability. Desktop
embedders can call SharedHost::set_local_tcp_grant for a single client,
nonzero port and direction (Connect or Listen). The default player
grants neither. Both directions are limited to 127.0.0.1. Changing a
grant affects future admissions only. Connection jobs run on the host
pool. Reads and writes poll a nonblocking stream and yield the VM until
completion. Live streams, listeners and pending transfers preclude a
snapshot or restore. Closing a slot or replacing the VM drops its resources.
No network handles enter AX memory.

HGIMG4 keeps guest node IDs, event tracks, transform channels, camera
and light selection, render groups and material bindings in the VM.
The EFX channel reads as zero. EFX, axis-angle and forward-channel
increments do not change a node transform. Their event slots still
participate in sequencing, wait timing and deletion.
Scene selection controls attachment for node reports. Drawing traverses
the object pool. Boxes, plates, floors and indexed free meshes use the
shared projected mesh service. Material parameters cover the built-in
lighting and diffuse texture paths, UV offset and repeat, sampler
filtering and wrapping. Screen textures sample the latest completed
offscreen image.

The GPB 1.5 reader binds nested scene nodes, joints and indexed
triangles. It accepts 16-bit indices, position, normal, optional UV,
white vertex colors and four joint weights per vertex. Rigid instances
can share a bind stream. The scene service applies the joint palette
for each animated instance before clipping and projection. Named
animation clips use the animations group, with component tracks in file
order, linear scale and translation, quaternion interpolation, speed,
weight and pause. Node queries expose the selected local transform,
child, sibling, skin root and material slots. Material proxies update
the selected instance. Single-node loading requires a rigid single-part
mesh. External mesh links and embedded lights and cameras are unsupported.

The material reader accepts colored and textured profiles with diffuse,
ambient and specular parameters. A u_worldViewProjectionMatrix binding
reads 16 double cells in row order. Custom materials and screen shaders
use the client asset root and shared GLSL translator. The vertex stage
accepts projected position, color, UV and the five affine UV samples used
by separable blur. Fragment programs use one diffuse sampler and float
or vector parameters. General vertex programs, nested shader includes
and matrix arrays are unavailable. Each screen_usergcopy buffer retains
its own parameter block. Transfers sample the completed offscreen frame.

Rigid bodies use the shared physics world. Fixed frame time is measured
in milliseconds per update. Collision shapes and contacts follow the
shared solver, which can produce different values from the original
physics library. Anisotropic friction and fractional axis factors are
unavailable. Script-visible physics state survives snapshots. Restoring
a snapshot rebuilds the solver and its contact cache.

Dish receiver 18 provides the OBAQ object table, world and screen
coordinates, forces, substeps, directed collision records, user fields
and material drawing. It handles single convex polygons and the world
border. In qaddmodel, repeating an area's starting point closes it.
Each convex area has independent edges for contacts, drawing and blast
forces. Placement mode 3 requires an active nest containing every vertex.
The obaq.as import profile shares this world through checked legacy AX
descriptors. Native object addresses are unavailable.

## Scope

Unsupported statements report the CS word address, receiver and selector.
The VM recognizes HSP3 objects. It cannot open HSP2 objects, embedded
executables or protected members. Native pointers, arbitrary DLL and COM calls,
external process execution, external TCP connections, hardware device control,
host device handles, native desktop theme queries, physical display mode
changes, system MCI devices and separate native windows are unavailable. The error handler maps
division by zero,
invalid type names, fixed variable violations and buffer overflow in
ordinary statements. Other runtime and capability
errors propagate to the host. The media adapter supports asynchronous
playback and looping, with volume adjustment and pan on the next play.
Media status fields expose mode, volume and pan.

## Compiler-backed checks

The optional conformance suite accepts an absolute `HSP_TOOLS` directory
containing `hspcmp`, `hsp3cl` and `common`. It compiles the local fixtures
and compares console output in independent temporary directories.
Screen and input fixtures run through the CrySirror runtime with explicit
expectations. For the presenter suite set `CRYSIRROR_BIN` to a built
desktop player. The suite checks rendered pixels, saves a BMP in temporary
storage and passes a copy to the asset fixture together with generated
silent PCM. Each fixture has its own temporary game and data directory.

```sh
cargo test --release --locked -p crysirror-hsp --lib -- --include-ignored --nocapture
```
