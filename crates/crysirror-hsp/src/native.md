# HSP3 AX dispatch

The code segment uses 16-bit words. The low 12 bits select the token type.
Flags 0x1000, 0x2000, 0x4000 and 0x8000 denote a single operand, a command
boundary, a new argument and a 32-bit payload respectively. DS offsets count
bytes. OT entries count words from CS. Type 11 consumes one additional
unsigned displacement relative to the following word. The loader resolves
jumps to statement indices and retains CS addresses for diagnostics.

Optional AX records at header offsets 104 and 108 use a 16-bit tag
and a 16-bit count. DSINDEX (1) holds that many 32-bit DS offsets.
VARFIX (2) holds eight bytes for a variable index and its type. In
3.8 beta 2 the option cursor advances by the count divided by four
words after DSINDEX. A zero word there ends option processing before
later declarations. Other DS offsets are never followed as headers.

## Token classes

Types 0 through 7 identify operators or delimiters, variables, DS strings,
DS doubles, immediate integers, module fields, compiler label references
and resolved OT labels. Type 6 is not a runtime jump. Type 0 covers binary
operators 00–0F, parentheses 28/29 and omitted arguments 3F. Types 8–11
and 13–15 are fixed dispatch tables. Type 12 refers to a program-specific
FINFO entry, type 16 to a native import and type 17 to Windows controls.
Higher types require a matching registered extension.

The leading label in repeat, break, continue and foreach is a compiler
operand. The next argument can begin without a comma. The same convention
applies after a button's optional goto or gosub selector. Wait counts
10 ms units. Await schedules against the previous wake time in ms.

## Module ABI

A 28-byte FINFO record references a range of 8-byte MINFO descriptors.
Function kinds −1 and −2 select commands and expression functions. Kind
−3 describes a class. Field references resolve in the active call or its
receiver. The call stack owns local slots and borrowed arguments retain
a variable and element index. The VM supports integer, int64, double,
float, string, label, local, var, array and module parameters. It resolves
constructors, receiver methods and destructors separately. Normal exit
visits instance slots in variable order and cleanup functions in reverse
declaration order. The hidden type 15 selectors 0C (iteration guard) and
13 (setmod on an empty slot) are outside the named table.

## HSP 3.8 beta 2 named selectors

Count one entry per receiver and low 16-bit selector. The high call-mode
flag does not create another command. The 45 preprocessing directives
and aliases such as print/mes do not increase the 230-entry count.
Version tags reflect explicit 3.x annotations in the compiler table.
A dash means no such annotation. It makes no claim about the first
release of an instruction. Help marks a matching index in the Japanese
or English help collection.

VM denotes shared dispatch. W and D denote Windows GUI and Dish dispatch,
C and L denote Windows and Linux console dispatch. These columns identify
source switch cases, including conditional builds. They do not guarantee
a working device or a supported parameter combination. W excludes explicit
Dish-only rejection groups. The adapter column names the Rust module
responsible for a supported form. A dash there means no supported
effect, including requests that the host explicitly rejects.
See the [adapter scope](../README.md) for variant limits.

### Type 15 · Program control

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | goto | — | VM | yes | command |
| 01 | gosub | — | VM | yes | command |
| 02 | return | — | VM | yes | command |
| 03 | break | — | VM | yes | command |
| 04 | repeat | — | VM | yes | command |
| 05 | loop | — | VM | yes | command |
| 06 | continue | — | VM | yes | command |
| 07 | wait | — | VM | yes | command |
| 08 | await | — | VM | yes | command |
| 09 | dim | — | VM | yes | command |
| 0A | sdim | — | VM | yes | command |
| 0B | foreach | 3.0 | VM | yes | command |
| 0D | dimtype | 3.0 | VM | yes | command |
| 0E | dup | — | VM | yes | command |
| 0F | dupptr | 3.0 | VM | yes | pointers |
| 10 | end | — | VM | yes | command |
| 11 | stop | — | VM | yes | command |
| 12 | newmod | 3.0 | VM | yes | modules |
| 14 | delmod | 3.0 | VM | yes | modules |
| 16 | mref | — | VM | yes | modules |
| 17 | run | — | VM | yes | command |
| 18 | exgoto | — | VM | yes | command |
| 19 | on | — | VM | yes | command |
| 1A | mcall | 3.0 | VM | yes | automation |
| 1B | assert | 3.0 | VM | yes | command |
| 1C | logmes | 3.0 | VM | yes | command |
| 1D | newlab | 3.2 | VM | yes | command |
| 1E | varprop | 3.7 | VM | yes | command |
| 20 | strexchange | 3.6 | VM | yes | files |

### Type 11 · Conditional branches

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | if | — | VM | yes | command |
| 01 | else | — | VM | yes | command |

### Type 5 · Module receiver

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| FFFF | thismod | — | VM | yes | modules |

### Type 8 · Internal commands

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | onexit | — | VM | yes | internal |
| 01 | onerror | — | VM | yes | internal |
| 02 | onkey | — | VM | yes | internal |
| 03 | onclick | — | VM | yes | internal |
| 04 | oncmd | — | VM | yes | internal |
| 11 | exist | — | VM | yes | files |
| 12 | delete | — | VM | yes | files |
| 13 | mkdir | — | VM | yes | files |
| 14 | chdir | — | VM | yes | files |
| 15 | dirlist | — | VM | yes | files |
| 16 | bload | — | VM | yes | files |
| 17 | bsave | — | VM | yes | files |
| 18 | bcopy | — | VM | yes | files |
| 19 | memfile | — | VM | yes | memory |
| 1A | poke | — | VM | yes | memory |
| 1B | wpoke | — | VM | yes | memory |
| 1C | lpoke | — | VM | yes | memory |
| 1D | getstr | — | VM | yes | memory |
| 1E | chdpm | 3.0 | VM | yes | files |
| 1F | memexpand | 3.0 | VM | yes | memory |
| 20 | memcpy | — | VM | yes | memory |
| 21 | memset | — | VM | yes | memory |
| 22 | notesel | — | VM | yes | notes |
| 23 | noteadd | — | VM | yes | notes |
| 24 | notedel | — | VM | yes | notes |
| 25 | noteload | — | VM | yes | files |
| 26 | notesave | — | VM | yes | files |
| 27 | randomize | 3.0 | VM | yes | command |
| 28 | noteunsel | 3.0 | VM | yes | notes |
| 29 | noteget | — | VM | yes | notes |
| 2A | split | 3.2 | VM | yes | notes |
| 2B | strrep | 3.4 | VM | yes | notes |
| 2C | setease | 3.4 | VM | yes | internal |
| 2D | sortval | 3.5 | VM | yes | internal |
| 2E | sortstr | 3.5 | VM | yes | internal |
| 2F | sortnote | 3.5 | VM | yes | internal |
| 30 | sortget | 3.5 | VM | yes | internal |

### Type 13 · Internal functions

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | int | — | VM | yes | value |
| 01 | rnd | — | VM | yes | value |
| 02 | strlen | — | VM | yes | value |
| 03 | length | 3.0 | VM | yes | expr |
| 04 | length2 | 3.0 | VM | yes | expr |
| 05 | length3 | 3.0 | VM | yes | expr |
| 06 | length4 | 3.0 | VM | yes | expr |
| 07 | vartype | 3.0 | VM | yes | value |
| 08 | gettime | — | VM | yes | expr |
| 09 | peek | — | VM | yes | memory |
| 0A | wpeek | — | VM | yes | memory |
| 0B | lpeek | — | VM | yes | memory |
| 0C | varptr | 3.0 | VM | yes | pointers |
| 0D | varuse | 3.0 | VM | yes | expr |
| 0E | noteinfo | 3.0 | VM | yes | notes |
| 0F | instr | — | VM | yes | value |
| 10 | abs | 3.0 | VM | yes | value |
| 11 | limit | 3.0 | VM | yes | value |
| 12 | getease | 3.4 | VM | yes | internal |
| 13 | notefind | 3.5 | VM | yes | notes |
| 14 | varsize | 3.5 | VM | yes | memory |
| 100 | str | — | VM | yes | value |
| 101 | strmid | — | VM | yes | value |
| 103 | strf | — | VM | yes | value |
| 104 | getpath | — | VM | yes | value |
| 105 | strtrim | 3.2 | VM | yes | value |
| 180 | sin | — | VM | yes | value |
| 181 | cos | — | VM | yes | value |
| 182 | tan | — | VM | yes | value |
| 183 | atan | — | VM | yes | value |
| 184 | sqrt | — | VM | yes | value |
| 185 | double | — | VM | yes | value |
| 186 | absf | — | VM | yes | value |
| 187 | expf | — | VM | yes | value |
| 188 | logf | — | VM | yes | value |
| 189 | limitf | — | VM | yes | value |
| 18A | powf | 3.3 | VM | yes | value |
| 18B | geteasef | 3.4 | VM | yes | internal |
| 200 | int64 | 3.8 | VM | — | value |

### Type 14 · System variables

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | system | — | VM | — | expr |
| 01 | hspstat | — | VM | yes | expr |
| 02 | hspver | — | VM | yes | expr |
| 03 | stat | — | VM | yes | expr |
| 04 | cnt | — | VM | yes | expr |
| 05 | err | — | VM | yes | expr |
| 06 | strsize | — | VM | yes | expr |
| 07 | looplev | — | VM | yes | expr |
| 08 | sublev | — | VM | yes | expr |
| 09 | iparam | — | VM | yes | expr |
| 0A | wparam | — | VM | yes | expr |
| 0B | lparam | — | VM | yes | expr |
| 0C | refstr | — | VM | yes | expr |
| 0D | refdval | 3.0 | VM | yes | expr |

### Type 9 · Screen and host commands

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | button | — | WD | yes | screen/controls |
| 01 | chgdisp | — | W | yes | desktop |
| 02 | exec | — | WDCL | yes | command |
| 03 | dialog | — | WDCL | yes | command |
| 08 | mmload | — | WD | yes | command |
| 09 | mmplay | — | WD | yes | command |
| 0A | mmstop | — | WD | yes | command |
| 0B | mci | — | WD | yes | desktop |
| 0C | pset | — | WD | yes | screen |
| 0D | pget | — | WD | yes | screen/pixels |
| 0E | syscolor | 3.0 | W | yes | screen |
| 0F | mes / print | — | WDCL | yes | screen |
| 10 | title | — | WD | yes | command |
| 11 | pos | — | WD | yes | screen |
| 12 | circle | 3.0 | WD | yes | screen/pixels |
| 13 | cls | — | WD | yes | screen |
| 14 | font | — | WD | yes | screen |
| 15 | sysfont | — | W | yes | screen |
| 16 | objsize | — | WD | yes | screen |
| 17 | picload | — | WD | yes | screen/pixels |
| 18 | color | — | WD | yes | screen |
| 19 | palcolor | — | W | yes | screen/windows |
| 1A | palette | — | W | yes | screen/windows |
| 1B | redraw | — | WD | yes | screen |
| 1C | width | — | WD | yes | screen |
| 1D | gsel | — | WD | yes | screen |
| 1E | gcopy | — | WD | yes | screen |
| 1F | gzoom | — | WD | yes | screen |
| 20 | gmode | — | WD | yes | screen |
| 21 | bmpsave | — | WD | yes | screen/pixels |
| 22 | hsvcolor | 3.0 | WD | yes | screen |
| 23 | getkey | — | WD | yes | command |
| 24 | listbox | — | W | yes | screen/controls |
| 25 | chkbox | — | WD | yes | screen/controls |
| 26 | combox | — | W | yes | screen/controls |
| 27 | input | — | WDCL | yes | screen/controls |
| 28 | mesbox | — | W | yes | screen/controls |
| 29 | buffer | — | WD | yes | screen |
| 2A | screen | — | WD | yes | screen |
| 2B | bgscr | — | WD | yes | screen |
| 2C | mouse | — | WD | yes | command |
| 2D | objsel | — | WD | yes | screen/controls |
| 2E | groll | — | WD | yes | screen/windows |
| 2F | line | — | WD | yes | screen |
| 30 | clrobj | — | WD | yes | screen/controls |
| 31 | boxf | — | WD | yes | screen |
| 32 | objprm | — | WD | yes | screen/controls |
| 33 | objmode | — | WD | yes | screen/controls |
| 34 | stick | — | WD | yes | command |
| 35 | grect | 3.0 | WD | yes | screen |
| 36 | grotate | 3.0 | WD | yes | screen |
| 37 | gsquare | 3.0 | WD | yes | screen/pixels |
| 38 | gradf | 3.2 | WD | yes | screen/pixels |
| 39 | objimage | 3.2 | WD | yes | screen/controls |
| 3A | objskip | 3.2 | WD | yes | screen/controls |
| 3B | objenable | 3.2 | WD | yes | screen/controls |
| 3C | celload | 3.2 | WD | yes | screen/pixels |
| 3D | celdiv | 3.2 | WD | yes | screen |
| 3E | celput | 3.2 | WD | yes | screen |
| 3F | gfilter | 3.5 | D | yes | screen/windows |
| 40 | setreq | 3.5 | D | yes | command |
| 41 | getreq | 3.5 | D | yes | command |
| 42 | mmvol | 3.5 | WD | yes | command |
| 43 | mmpan | 3.5 | WD | yes | command |
| 44 | mmstat | 3.5 | WD | yes | command |
| 45 | mtlist | 3.5 | D | yes | command |
| 46 | mtinfo | 3.5 | D | yes | command |
| 47 | devinfo | 3.5 | DL | yes | command |
| 48 | devinfoi | 3.5 | D | yes | command |
| 49 | devprm | 3.5 | DL | yes | files |
| 4A | devcontrol | 3.5 | DL | yes | command |
| 4B | httpload | 3.5 | D | yes | http |
| 4C | httpinfo | 3.5 | D | yes | http |
| 4D | objcolor | 3.6 | WD | yes | screen/controls |
| 4E | rgbcolor | 3.6 | WD | yes | screen |
| 4F | viewcalc | 3.6 | WD | yes | screen/view |
| 50 | layerobj | 3.6 | WD | yes | screen/controls |
| 5C | celbitmap | 3.6 | D | yes | screen/windows |
| 5D | gmulcolor | 3.5 | D | yes | screen/windows |
| 5E | setcls | 3.5 | D | yes | command |
| 5F | celputm | 3.5 | D | yes | command |

### Type 10 · External variables and functions

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | mousex | — | WD | yes | expr |
| 01 | mousey | — | WD | yes | expr |
| 02 | mousew | 3.0 | WD | yes | expr |
| 03 | hwnd | 3.0 | WD | yes | screen/windows |
| 04 | hinstance | 3.0 | WD | yes | screen/windows |
| 05 | hdc | 3.0 | WD | yes | screen/windows |
| 100 | ginfo | — | WD | yes | expr |
| 101 | objinfo | — | WD | yes | screen/controls |
| 102 | dirinfo | — | WDCL | yes | expr |
| 103 | sysinfo | — | WDCL | yes | expr |

### Type 17 · Windows controls and imports

| Hex | Name | Version tag | Dispatch | Help | Adapter |
| --- | --- | --- | --- | --- | --- |
| 00 | newcom | — | W | — | automation |
| 01 | querycom | — | W | — | automation |
| 02 | delcom | — | W | — | automation |
| 03 | cnvstow | — | W | yes | memory |
| 04 | comres | — | W | — | automation |
| 05 | axobj | — | W | yes | automation |
| 06 | winobj | — | W | yes | screen/controls |
| 07 | sendmsg | — | W | yes | screen/controls |
| 08 | comevent | — | W | — | automation |
| 09 | comevarg | — | W | — | automation |
| 0A | sarrayconv | — | W | — | automation |
| 0C | cnvstoa | 3.5 | W | yes | memory |
| 100 | callfunc | — | W | yes | imports |
| 101 | cnvwtos | — | W | yes | memory |
| 102 | comevdisp | — | W | yes | automation |
| 103 | libptr | — | W | yes | pointers |
| 104 | cnvatos | 3.5 | W | yes | memory |

### Platform boundaries

Guest addresses use the remaining block size from the selected element
for strsize. Numeric cells share a contiguous range, while strings own
individual blocks. The guest address space contains read-only function
records and mutable variable ranges. The 28-byte AX function record
expands to 40 bytes under HSP64, with a separate procedure field and
doubled module frame size. A bound import token is valid only for its
declared signature. The host never executes code from a guest address.

The screen and control tables own window identities. The Windows
profile changes the selected HWND and HDC with gsel. Dish exposes the
primary pair. The device context of a buffer remains addressable and
its window handle is zero in the Windows profile. ActiveX event
arguments are indexed in declaration order, reversing the COM argument
stack. The handler runs synchronously and its argument lifetime ends
when it returns.

The console devprm profile writes a NUL-terminated value without
truncating an existing client save file. Desktop Dish consumes the
two strings and returns −1. HTTP requires an explicit origin grant.
The Windows screen uses the shared Win32 COLORREF table and stock font
metrics. The Dish syscolor switch arm is compiled out. See the adapter
guide for the supported virtual devices and Automation classes.

## Distributed extension bindings

The following lists separate the standard header profiles by registration
type. Native imports and registered commands use different ABIs. An
identical spelling in two profiles does not imply interchangeability.
Macro-only libraries resolve through their expanded AX instructions.
A program can declare additional plugins. They have no closed selector
range in the AX format.

| Header | Interface | Distinct entries | Rust module |
| --- | --- | --- | --- |
| dish_enhance.as | 19 | 13 | sockets |
| dish_sprite.as | 9 | 61 | sprites (listed forms) |
| hgimg4.as | 9 | 208 | gp and vector |
| hsp3dish.as | 18 | 50 | obaq |
| mod_appconfig.as | DLL | 1 | imports (APPDATA binding) |
| obaq.as | DLL | 51 | imports except qgetptr |

### dish_enhance.as

The Linux console profile registers receiver 19 even without a Dish
runtime string. Its 32 slots have distinct stream and listener tables.
The 64 selector falls through to 65. The no-argument 62 selector reads
the previously assigned second argument register. Selector 69 uses the
previous third register as its destination. These registers are per VM.
Out-of-range indices fail before any access. Only 6A uses a variable's
indexed address. Other transfers start at the base of its storage.

Text receives clear the requested range before reading. Binary transfers
preserve adjacent bytes, default a zero count to 64 and return the negative
number of transferred bytes. The Linux receive flags supported here are
PEEK (2), DONTWAIT (64) and WAITALL (256). An idle nonblocking read
returns 11. A pending blocking transfer suspends the AX statement.
A successful wait consumes the listener and installs the accepted stream.

- 60 sockopen · 61 sockclose · 62 sockreadbyte · 63 sockget · 64 sockgetc
- 65 sockgetm · 66 sockgetb · 67 sockgetbm · 68 sockput · 69 sockputc
- 6A sockputb · 6B sockmake · 6C sockwait

### dish_sprite.as

| Hex | Name | Adapter |
| --- | --- | --- |
| 200 | es_ini | sprites |
| 201 | es_screen | sprites |
| 202 | es_area | sprites |
| 203 | es_size | sprites |
| 204 | es_pat | sprites |
| 205 | es_link | sprites |
| 206 | es_clear | sprites |
| 207 | es_new | sprites |
| 208 | es_get | sprites |
| 209 | es_setp | sprites |
| 20A | es_find | sprites |
| 20B | es_check | sprites/collision |
| 20C | es_offset | sprites |
| 20D | es_set | sprites |
| 20E | es_flag | sprites |
| 20F | es_chr | sprites |
| 210 | es_type | sprites |
| 211 | es_kill | sprites |
| 212 | es_pos | sprites |
| 213 | es_setrot | sprites |
| 214 | es_apos | sprites |
| 215 | es_setgosub | sprites |
| 216 | es_adir | sprites |
| 217 | es_aim | sprites |
| 218 | es_draw | sprites |
| 219 | es_gravity | sprites/dynamics |
| 21A | es_bound | sprites/dynamics |
| 21B | es_fade | sprites/dynamics |
| 21C | es_effect | sprites |
| 21D | es_move | sprites |
| 21E | es_setpri | sprites |
| 21F | es_put | sprites |
| 220 | es_ang | sprites |
| 221 | es_sin | sprites |
| 222 | es_cos | sprites |
| 223 | es_dist | sprites |
| 224 | es_opt | sprites/dynamics |
| 225 | es_exnew | sprites |
| 226 | es_patanim | sprites |
| 227 | es_getpos | sprites |
| 228 | es_bgmap | sprites/maps |
| 229 | es_putbg | sprites/maps |
| 22A | es_bgmes | sprites/maps |
| 22B | es_setparent | sprites/dynamics |
| 22C | es_modaxis | sprites/dynamics |
| 22D | es_arot | sprites/dynamics |
| 22E | es_bgparam | sprites/maps |
| 22F | es_bgattr | sprites/maps |
| 230 | es_bghitpos | sprites/maps |
| 231 | es_getbghit | sprites/maps |
| 232 | es_getbgattr | sprites/maps |
| 233 | es_bglink | sprites/maps |
| 234 | es_stick | sprites/dynamics |
| 235 | es_bghit | sprites/maps |
| 236 | es_regdeco | sprites/effects |
| 237 | es_setdeco | sprites/effects |
| 238 | es_bgfetch | sprites/maps |
| 239 | es_sizeex | sprites |
| 23A | es_spropt | sprites |
| 23B | es_nearobj | sprites/dynamics |
| 23C | es_setlife | sprites/dynamics |

### hgimg4.as

The vector profile covers E0–EE in the hsp3gp runtime. Vector operations
use four double cells at the start of the destination array. The numeric
work uses single precision except for component bounds and formatting.
The cross product and string parser preserve the fourth cell where the
native helpers leave it unspecified. EF has no defined assignment in
this version of the dispatcher and is excluded.

In the 3.8 beta 2 Dish dispatcher, 65, 10B and 10C break immediately.
The event_w selectors in the header have no matching switch arms.
The EFX getter reads the zero-initialized output vector. Selection
changes the source of objgetfv. The scene vector helpers leave EFX
and axis-angle writes inactive. CC and 12C select channel 12 by
subtraction. This is the forward read channel and has no corresponding
angular increment. The five direct writes validate the destination but
have no transform effect, so they are excluded below. Events for these
channels still allocate IDs, update stat and sequence subsequent
actions through the same waits. See the adapter guide for restrictions
on imported scenes, animation and shaders.

| Hex | Name | Adapter |
| --- | --- | --- |
| 60 | gpreset | gp |
| 61 | gpdraw | gp |
| 62 | gpusescene | gp |
| 63 | gpsetprm | gp |
| 64 | gpgetprm | gp |
| 65 | gppostefx | — |
| 66 | gpuselight | gp |
| 67 | gpusecamera | gp |
| 68 | gpmatprm | gp |
| 69 | gpmatstate | gp |
| 6A | gpviewport | gp |
| 6B | setobjname | gp |
| 6C | getobjname | gp |
| 6D | setborder | gp |
| 6E | findobj | gp |
| 6F | nextobj | gp |
| 70 | delobj | gp |
| 71 | gpcolormat | gp |
| 72 | gptexmat | gp |
| 73 | gpusermat | gp/shader |
| 74 | gpclone | gp |
| 75 | gpload | gp/bundle |
| 76 | gpplate | gp/geometry |
| 77 | gpfloor | gp/geometry |
| 78 | gpbox | gp/geometry |
| 79 | gpspr | gp |
| 7A | gplight | gp |
| 7B | setobjmode | gp |
| 7C | gplookat | gp/projection |
| 7D | gppbind | gp/physics |
| 7E | gpcamera | gp/projection |
| 7F | gpnull | gp |
| 80 | getpos | gp |
| 81 | getquat | gp |
| 82 | getscale | gp |
| 83 | getdir | gp |
| 84 | getefx | gp |
| 85 | getcolor | gp |
| 86 | getwork | gp |
| 87 | getwork2 | gp |
| 89 | getang | gp |
| 90 | getposi | gp |
| 91 | getquati | gp |
| 92 | getscalei | gp |
| 93 | getdiri | gp |
| 94 | getefxi | gp |
| 95 | getcolori | gp |
| 96 | getworki | gp |
| 97 | getwork2i | gp |
| A0 | selpos | gp |
| A1 | selquat | gp |
| A2 | selscale | gp |
| A3 | seldir | gp |
| A4 | selefx | gp |
| A5 | selcolor | gp |
| A6 | selwork | gp |
| A7 | selwork2 | gp |
| B0 | setpos | gp |
| B1 | setquat | gp |
| B2 | setscale | gp |
| B3 | setdir | gp |
| B4 | setefx | — |
| B5 | setcolor | gp |
| B6 | setwork | gp |
| B7 | setwork2 | gp |
| B8 | setaxang | — |
| B9 | setang | gp |
| BA | setangy | gp |
| BB | setangz | gp |
| C0 | addpos | gp |
| C1 | addquat | gp |
| C2 | addscale | gp |
| C3 | adddir | gp |
| C4 | addefx | — |
| C5 | addcolor | gp |
| C6 | addwork | gp |
| C7 | addwork2 | gp |
| C8 | addaxang | — |
| C9 | addang | gp |
| CA | addangy | gp |
| CC | addangz | — |
| D0 | objsetf3 | gp |
| D1 | objaddf3 | gp |
| D2 | objsetfv | gp |
| D3 | objaddfv | gp |
| D4 | objgetfv | gp |
| D5 | setangr | gp |
| D6 | addangr | gp |
| D7 | selmoc | gp |
| D8 | gpcnvaxis | gp/projection |
| D9 | getcoli | gp |
| DA | setcoli | gp |
| DB | getobjcoli | gp |
| DC | objexist | gp |
| DE | getnearobj | gp |
| E0 | fvset | vector |
| E1 | fvadd | vector |
| E2 | fvsub | vector |
| E3 | fvmul | vector |
| E4 | fvdiv | vector |
| E5 | fvdir | vector |
| E6 | fvmin | vector |
| E7 | fvmax | vector |
| E8 | fvunit | vector |
| E9 | fvouter | vector |
| EA | fvinner | vector |
| EB | fvface | vector |
| EC | fv2str | vector |
| ED | f2str | vector |
| EE | str2fv | vector |
| EF | str2f | — |
| F0 | gppset | gp/physics |
| F1 | gpobjpool | gp |
| F2 | gppapply | gp/physics |
| F3 | setalpha | gp |
| F4 | gpmatprm1 | gp |
| F5 | gpmatprm4 | gp |
| F6 | gpgetlog | gp |
| F7 | gpaddanim | gp/clips |
| F8 | gpgetanim | gp/clips |
| F9 | gpsetanim | gp/clips |
| FA | gpact | gp/clips |
| FB | gpmatprm16 | gp |
| FC | gpmatprmt | gp/geometry |
| FD | gpusershader | gp/shader |
| FE | gpgetmat | gp |
| FF | gpreport | gp |
| 100 | setevent | gp/events |
| 101 | delevent | gp/events |
| 102 | event_wait | gp/events |
| 103 | event_uv | gp/events |
| 104 | newevent | gp/events |
| 105 | event_jump | gp/events |
| 106 | event_prmset | gp/events |
| 107 | event_prmon | gp/events |
| 108 | event_prmoff | gp/events |
| 109 | event_prmadd | gp/events |
| 10A | event_suicide/event_delobj | gp/events |
| 10B | event_aim | — |
| 10C | objaim | — |
| 10D | gpscrmat | gp/geometry |
| 10E | setobjrender | gp |
| 10F | getangr | gp |
| 110 | event_pos | gp/events |
| 111 | event_quat | gp/events |
| 112 | event_scale | gp/events |
| 113 | event_dir | gp/events |
| 114 | event_efx | gp/events |
| 115 | event_color | gp/events |
| 116 | event_work | gp/events |
| 117 | event_work2 | gp/events |
| 118 | event_axang | gp/events |
| 119 | event_ang | gp/events |
| 11A | event_angy | gp/events |
| 11B | event_angz | gp/events |
| 11C | event_angr | gp/events |
| 120 | event_addpos | gp/events |
| 121 | event_addquat | gp/events |
| 122 | event_addscale | gp/events |
| 123 | event_adddir | gp/events |
| 124 | event_addefx | gp/events |
| 125 | event_addcolor | gp/events |
| 126 | event_addwork | gp/events |
| 127 | event_addwork2 | gp/events |
| 128 | event_addaxang | gp/events |
| 129 | event_addang | gp/events |
| 12A | event_addangy | gp/events |
| 12B | event_addangz | gp/events |
| 12C | event_addangr | gp/events |
| 130 | event_setpos | gp/events |
| 131 | event_setquat | gp/events |
| 132 | event_setscale | gp/events |
| 133 | event_setdir | gp/events |
| 134 | event_setefx | gp/events |
| 135 | event_setcolor | gp/events |
| 136 | event_setwork | gp/events |
| 137 | event_setwork2 | gp/events |
| 138 | event_setaxang | gp/events |
| 139 | event_setang | gp/events |
| 13A | event_setangy | gp/events |
| 13B | event_setangz | gp/events |
| 13C | event_setangr | gp/events |
| 140 | event_wpos | — |
| 141 | event_wquat | — |
| 142 | event_wscale | — |
| 143 | event_wdir | — |
| 144 | event_wefx | — |
| 145 | event_wcolor | — |
| 149 | event_wang | — |
| 14A | event_wangy | — |
| 14B | event_wangz | — |
| 14C | event_wangr | — |
| 150 | gpresetlight | gp |
| 151 | setobjlight | gp |
| 152 | gpmeshclear | gp/geometry |
| 153 | gpmeshpolygon | gp/geometry |
| 154 | gpmeshadd | gp/geometry |
| 155 | gpmesh | gp/geometry |
| 156 | gppcontact | gp/physics |
| 157 | gppinfo | gp/physics |
| 158 | gppraytest | gp/physics |
| 159 | gpnodeinfo | gp |
| 15A | gpmatprm2 | gp |
| 15B | gpmatprmp | gp/geometry |
| 15C | gpsetprmon | gp |
| 15D | gpsetprmoff | gp |
| 15E | gpmatprmf | gp/geometry |
| 15F | gppsweeptest | gp/physics |

### hsp3dish.as

| Hex | Name | Adapter |
| --- | --- | --- |
| 00 | qreset | obaq |
| 01 | qterm | obaq |
| 02 | qexec | obaq |
| 03 | qdraw | obaq |
| 04 | qview | obaq |
| 05 | qsetreq | obaq |
| 06 | qgetreq | obaq |
| 07 | qborder | obaq |
| 08 | qgravity | obaq |
| 09 | qcnvaxis | obaq |
| 0A | qgetaxis | obaq |
| 0B | qaddpoly | obaq |
| 0C | qdel | obaq |
| 0D | qpos | obaq |
| 0E | qgetpos | obaq |
| 0F | qweight | obaq |
| 10 | qgetweight | obaq |
| 11 | qspeed | obaq |
| 12 | qgetspeed | obaq |
| 13 | qgroup | obaq |
| 14 | qgetgroup | obaq |
| 15 | qtype | obaq |
| 16 | qgettype | obaq |
| 17 | qstat | obaq |
| 18 | qgetstat | obaq |
| 19 | qcollision | obaq/contact |
| 1A | qgetcol | obaq/contact |
| 1B | qgetcol2 | obaq/contact |
| 1C | qgetcol3 | obaq/contact |
| 1D | qmat | obaq |
| 1E | qmat2 | obaq |
| 1F | qmat3 | obaq |
| 20 | qgetmat | obaq |
| 21 | qgetmat2 | obaq |
| 22 | qgetmat3 | obaq |
| 23 | quser | obaq |
| 24 | quser2 | obaq |
| 25 | qgetuser | obaq |
| 26 | qgetuser2 | obaq |
| 27 | qdamper | obaq |
| 28 | qgetdamper | obaq |
| 29 | qpush | obaq |
| 2A | qblast | obaq |
| 2B | qaddmodel | obaq |
| 2C | qfind | obaq |
| 2D | qnext | obaq |
| 2E | qinertia | obaq |
| 2F | qgetinertia | obaq |
| 30 | qgetversion | obaq |
| 31 | qinner | obaq |

### mod_appconfig.as

The declared GetEnvironmentVariableA form accepts only APPDATA and a
direct varptr(string_variable) output operand. The indirect form uses
a three-word guest argument block. Both forms write the virtual
client root into that guest buffer without exposing an address or
reading the process environment. A short capacity returns the required
size including the terminator and leaves the destination unchanged.

### obaq.as

The AX loader matches the obaq.dll library name, legacy statement
subtype, export name and four parameter descriptors. It maps each
matching FINFO index to the corresponding receiver 18 operation. The
script reads the plugin return code in stat. There is no DLL loading
or pointer transport. The qgetptr export requires a native address.

- qreset · qterm · qexec · qdraw · qview
- qsetreq · qgetreq · qgetptr · qborder · qgravity
- qcnvaxis · qgetaxis · qdel · qfind · qnext
- qcollision · qgetcol · qgetcol2 · qgetcol3 · qaddpoly
- qaddmodel · qpos · qgetpos · qweight · qgetweight
- qspeed · qgetspeed · qgroup · qgetgroup · qtype
- qgettype · qstat · qgetstat · qmat · qgetmat
- qmat2 · qgetmat2 · qmat3 · qgetmat3 · quser
- qgetuser · quser2 · qgetuser2 · qdamper · qgetdamper
- qinertia · qgetinertia · qgetversion · qpush · qblast
- qinner

### Windows plugin families

The separate Windows plugin sources include Hspext, ZLibWrap, hgimg,
hgimgx, hspcv, hspda, hspdb, hspdxfix, hspinet, hspprint, hspsock,
hspsw, hspvoicevox and obaq. The adapter does not load their native
binaries. The sample plugin and arbitrary user imports are outside the
standard header counts.
