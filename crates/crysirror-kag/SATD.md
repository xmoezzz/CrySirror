# KAG parser technical debt

## SATD-kag-exb-parser

The KAGParserExb facade uses shared KAG parsing and continuation state.
The 1.02 source also supports recursive attribute-name expansion, script
access to its alias dictionary, expanded parameter macros on named values,
and class replacement on unlink. See `src/parser/ext.rs` and the KiriKiri
adapter's `kag_ext_save.rs`. Attribute-name macro tags and saves with
populated alias tables report an error.

Close after implementing alias lookup, nested and named macro expansion,
the live dictionary and unlink lifecycle, and testing the original layouts
and ordered tag output with the published Exb profile.

History

- 2026-11-30. Added Exb multiline tags, bare parameter macro expansion,
  and the native parser checkpoint layout for games that use these paths.

## SATD-kag-native-return-policy

Native ExtKAGParser restore resolves a saved call line before publication. With
fuzzyReturn enabled it tries the ten following lines before the ten preceding
lines, as in ExtKAGParser 0.1.4.3. The ordinary in-memory call-frame return in
src/parser.rs keeps its strict cached byte offset. It does not relocate if the
cached scenario is replaced after the call is pushed. The alternate
returnErrorStorage path is still unsupported.

Close when live call frames can recover the original label-relative position and
UTF-16 column following a scenario change, and test error-storage behavior,
normal return, and the saved-frame path independently.

History

- 2026-11-28. Added the bounded relocation for native-save reconstruction and
  kept the mode on the live parser, outside the original save dictionary.
