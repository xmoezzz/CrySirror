# LC-Script Engine

## Engine detection

CrySirror looks for `SoundPackSEVo`, `SoundPackSEVo.lst` and game archives named after the Windows executable, sometimes with a numeric suffix. It checks the `.lst` indexes for 76-byte records. The launcher reads `INIT.SNX` from the game directory first, then from the matching game archives. It checks the record count and string table size before starting the VM.

## Game compatibility

🟢 Playable　 🟡 In-game　 ⚪ Unknown

| Game and edition | Status |
| --- | --- |
| [Koihime Musou &#126;A Heart-Throbbing, Maidenly Romance of the Three Kingdoms&#126;](https://vndb.org/v369) | 🟢 Playable |
| [ONE &#126;To the Radiant Season&#126;](https://vndb.org/v51) (Full Voice Edition, Windows) | 🟢 Playable |
| [Conquering the Queen](https://vndb.org/v895) | ⚪ Unknown |
| [Dousei](https://vndb.org/v246) | ⚪ Unknown |
| [Eternal Torment &#126;An Immortal Girl's Dance of Disgrace&#126;](https://vndb.org/v8311) | ⚪ Unknown |
| [Guilty &#95;The SiN&#95;](https://vndb.org/v3994) | ⚪ Unknown |
| [Harukoi Otome &#126;Greetings from the Maidens' Garden&#126;](https://vndb.org/v979) | ⚪ Unknown |
| [Inmugai &#126;Onna Yuusha Makan Quest&#126;](https://vndb.org/v12035) | ⚪ Unknown |
| [Kitten Philia](https://vndb.org/v16290) | ⚪ Unknown |
| [Magical Teacher: My Teacher's a Mage?](https://vndb.org/v4962) | ⚪ Unknown |
| [Miko Miko Nurse](https://vndb.org/v191) | ⚪ Unknown |
| [Monsters Raid &#126;Ma ni Ochiru Himekishi&#126;](https://vndb.org/v12989) | ⚪ Unknown |
| [MOON.](https://vndb.org/v15) | ⚪ Unknown |
| [My sex slave is a classmate](https://vndb.org/v900) | ⚪ Unknown |
| [ONE 2 &#126;Eien no Yakusoku&#126;](https://vndb.org/v670) | ⚪ Unknown |
| [Orion Heart](https://vndb.org/v6662) | ⚪ Unknown |
| [Shiki to Hitsuji to Warau Tsuki &#126;Cry for the Moon&#126;](https://vndb.org/v4739) | ⚪ Unknown |
| [Shinkon-san &#126;Sweet Sweet Honeymoon&#126;](https://vndb.org/v2844) | ⚪ Unknown |
| [Shokushin](https://vndb.org/v28750) | ⚪ Unknown |
| [Shokushin 2](https://vndb.org/v47322) | ⚪ Unknown |
| [Slave Witch April](https://vndb.org/v6758) | ⚪ Unknown |
| [Suck my dick or die!](https://vndb.org/v899) | ⚪ Unknown |
| [Tasty Shafts](https://vndb.org/v901) | ⚪ Unknown |

## References

[LC-Script Engine guide](../../../crates/crysirror-launch/docs/novel.md)
