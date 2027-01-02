# CrySirror archive and image formats

## Yaneurao / YaneSDK

Mode: `adopt`. The shared format registry owns container indexes, bounded
member access, decompression and image decoding. The launcher identifies
resource layouts. A container signature alone cannot select a script VM.

`yumemiru/dat` is the existing reader ID for YanePack. Dx uses 256-byte
names and Ex uses 32-byte names. Unequal stored and logical lengths select
12/4 LZSS. The separate PackDat3 layout retains its existing stored-only
policy. `yaneurao/sda` reads SQDARC directory groups and their file tables.
`yumemiru/epf` accepts raw or LZSS-compressed BGRA in YGA and EPF files.
The [SCR adapter](../crysirror-yaneurao/README.md) owns script execution and game saves.

Format references: [YanePack](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/Legacy/Yaneurao/ArcDAT.cs),
[SQDARC](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/Legacy/Yaneurao/ArcSDA.cs)
and [YGA](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/Legacy/Yaneurao/ImageYGA.cs).
