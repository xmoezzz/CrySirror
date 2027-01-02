# Engine Wiki

## I want to open a game

Keep the original installation together. From the repository root, point the
desktop player at its folder or executable:

```sh
./target/release/crysirror play "/path/to/game" --detect-only
./target/release/crysirror play "/path/to/game"
```

The first command checks recognition without starting the game. If a folder
contains multiple players, select the actual game executable. See the
[desktop guide](../DESKTOP_API.md) for saves, input and other options.

## I want to check a specific engine

Each page explains how CrySirror recognises a game and lists its editions and
compatibility ratings.

### RPG Maker and RPG tools

| Engine | Adapter ID |
| --- | --- |
| [RPG Maker 2000 / 2003](engines/rpg2k.md) | `rpg2k` |
| [RPG Maker XP / VX / VX Ace](engines/rgss.md) | `rgss` |
| [RPG Maker MV / MZ](engines/rmmv.md) | `rmmv` |
| [WOLF RPG Editor](engines/wolf.md) | `wolf` |
| [SRPG Studio](engines/srpgstudio.md) | `srpgstudio` |

### 3D games and general engines

| Engine | Adapter ID |
| --- | --- |
| [Naughty Dog / Uncharted](engines/naughty-dog.md) | `naughty-dog` |
| [Unity](engines/unity.md) | `unity` |
| [Custom Maid 3D 2](engines/cm3d2.md) | `cm3d2` |
| [Custom Order Maid 3D 2](engines/com3d2.md) | `com3d2` |
| [AmanatsuLocation](engines/amanatsu.md) | `amanatsu` |
| [Cocos2d](engines/cocos2d.md) | `cocos2d` |
| [ILLUSION (AI2)](engines/illusion.md) | `illusion` |

### Visual novels and adventure engines

| Engine | Adapter ID |
| --- | --- |
| [ADV98V](engines/adv98v.md) | `adv98v` |
| [Aoi / AGS](engines/aoi.md) | `aoi` |
| [ArcGameEngine](engines/arcgameengine.md) | `arcgameengine` |
| [Artemis](engines/artemis.md) | `artemis` |
| [AVG32](engines/avg32.md) | `avg32` |
| [AZ System](engines/azsystem.md) | `azsystem` |
| [BGI / Ethornell](engines/bgi.md) | `bgi` |
| [Bishop / BSXX](engines/bishop.md) | `bishop` |
| [Bruns](engines/bruns.md) | `bruns` |
| [CatSystem2](engines/catsystem2.md) | `catsystem2` |
| [Circus](engines/circus.md) | `circus` |
| [CMVS / CVNS](engines/cmvs.md) | `cmvs` |
| [Comic Maker](engines/comicmaker.md) | `comicmaker` |
| [CucumberEngine](engines/cucumber.md) | `cucumber` |
| [Cyberworks](engines/cyberworks.md) | `cyberworks` |
| [EAGLS](engines/eagls.md) | `eagls` |
| [EntisGLS / Entis GDS 1](engines/entisgls.md) | `entisgls`, `entisgds` |
| [ExHibit](engines/exhibit.md) | `exhibit` |
| [Flash](engines/flash.md) | `flash` |
| [Hot Soup Processor](engines/hsp.md) | `hsp` |
| [Ikura GDL](engines/ikura.md) | `ikura` |
| [KaGuYa](engines/kaguya.md) | `kaguya` |
| [KID](engines/kid.md) | `kid` |
| [KiriKiri / TJS / KAG](engines/krkr.md) | `krkr` |
| [LC-Script Engine](engines/lcscript.md) | `lcscript` |
| [Leaf](engines/leaf.md) | `leaf` |
| [Light.vn](engines/lightvn.md) | `lightvn` |
| [LiveMaker](engines/livemaker.md) | `livemaker` |
| [Lucifen](engines/lucifen.md) | `lucifen` |
| [LUCA System](engines/luca.md) | `luca` |
| [Macromedia Director](engines/director.md) | `director` |
| [MAGES.](engines/mages.md) | `mages` |
| [Majiro](engines/majiro.md) | `majiro` |
| [Malie](engines/malie.md) | `malie` |
| [Marble](engines/marble.md) | `marble` |
| [minori](engines/minori.md) | `minori` |
| [N2System](engines/n2system.md) | `n2system` |
| [NekoSDK](engines/nekosdk.md) | `nekosdk` |
| [NeXAS](engines/nexas.md) | `nexas` |
| [NScripter](engines/nscripter.md) | `nscripter` |
| [N-System](engines/nsystem.md) | `nsystem` |
| [Pajamas](engines/pajamas.md) | `pajamas` |
| [Pasture / Prison](engines/pasture.md) | `pasture` |
| [Propeller / Stuff Script Engine](engines/propeller.md) | `propeller` |
| [QLIE](engines/qlie.md) | `qlie` |
| [RealLive](engines/reallive.md) | `reallive` |
| [Ren'Py](engines/renpy.md) | `renpy` |
| [RFVP / FAVORITE View Point](engines/rfvp.md) | `rfvp` |
| [RScript](engines/rscript.md) | `rscript` |
| [rUGP](engines/rugp.md) | `rugp` |
| [SaiSys](engines/saisys.md) | `saisys` |
| [ShiinaRio](engines/shiinario.md) | `shiinario` |
| [Silky MES](engines/silky.md) | `silky` |
| [Siglus](engines/siglus.md) | `siglus` |
| [SoftPAL](engines/softpal.md) | `softpal` |
| [SugarPot](engines/sugarpot.md) | `sugarpot` |
| [System-NNN](engines/system-nnn.md) | `system-nnn` |
| [elf AI5, AI5WIN, AIWIN and AI6WIN](engines/ai5win.md) | `ai5win` |
| [AliceSoft System 1 to 3.0](engines/system3.md) | `system3` |
| [AliceSoft System 3.5 to 3.9](engines/system35.md) | `system35` |
| [AliceSoft System 4](engines/system4.md) | `system4` |
| [Tmr-Hiro ADV System](engines/tmrhiro.md) | `tmrhiro` |
| [TyranoScript](engines/tyrano.md) | `tyrano` |
| [Visual Novel Maker](engines/vnm.md) | `vnm` |
| [Whale](engines/whale.md) | `whale` |
| [WillPlus / AdvHD](engines/willplus.md) | `willplus` |
| [Yaneurao](engines/yaneurao.md) | `yaneurao` |
| [Yuka System](engines/yuka.md) | `yuka` |
| [YU-RIS / ERIS](engines/yuris.md) | `yuris` |
| [Yuuki!Novel](engines/yuuki.md) | `yuuki` |

## Reading game status

🟢 **Playable** means normal play. 🟡 **In-game** means gameplay is reachable
with functional issues. ⚪ **Unknown** means playability has yet to be confirmed.
A rating applies to the listed edition and does not imply a completed playthrough.
Follow the game title to VNDB. Plain names have no confirmed VNDB link.
For large catalogs, follow **Browse more games** under References.

## VNDB catalog

VNDB snapshot: 2026-12-29

The [VNDB export](https://dl.vndb.org/dump/) supplies titles and release
associations under [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/)
and [DbCL 1.0](https://opendatacommons.org/licenses/dbcl/1-0/).
Each mapped engine lists every linked VN, including ports, demos and patches.
A game appears once per engine unless individual editions have separate rows.
For titles without an English name we use the romanized name.

The [GARbro format list](https://github.com/morkt/GARbro/blob/b09ee4570ccb1daf6ac56710ee8934dc0b8baeb0/docs/supported.html)
and the adapter guides identify additional games. The catalog can miss untagged
releases and games outside VNDB. A format match alone gives a game an Unknown
rating. See [RPG Maker games without a known generation](games/rpg-maker.md)
for releases without a specific runtime tag.

## Updating a rating

Edit the status in the game's row, even on a numbered page. For a specific
edition, put the edition name after the title link. Keep other editions on
separate rows. Follow the [page template](../../.agents/skills/crysirror-engine-wiki/SKILL.md).

To refresh the catalog, extract `TIMESTAMP` and the `db/` tables `engines`,
`releases`, `releases_vn`, `vn` and `vn_titles` with their `.header` files.
Run the [generator](../../tools/update_vndb_wiki.py) from the repository root.

```sh
python3 tools/update_vndb_wiki.py /path/to/extracted-dump
python3 tools/update_vndb_wiki.py /path/to/extracted-dump --check
```

Refreshing adds new games as Unknown and moves rated games and named editions
to the engine page. It preserves existing entries, including manually added games.
Review removed or reassigned VNDB entries before changing an existing link.
