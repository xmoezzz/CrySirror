# KiriKiri adapter technical debt

## SATD-krkr-prumai-krflash

Prumai Wars links the bundled krflash module in its startup script. The
launcher admits registration only for this detected release. The reviewed
scripts only link the module. Its Flash objects, callbacks and playback are
unavailable in the KiriKiri adapter.

Close by mapping the native Flash interface to an engine-owned runtime and
verifying playback and callbacks through a game that uses them.

History

- 2026-11-30. Recorded registration-only startup for the inspected release.

## SATD-krkr-steam-startup

The Steam facade in src/offline_plugins.rs can model the local API provider
shipped with the matching Chinese Kari distribution. An ordinary Steam build
still needs a supported authenticated host session. With neither capability,
Kari calls System.exit(1) when its startup script sees initialization fail.

Closure requires a supported Steam host session preserving the platform's
authentication and application checks, followed by a licensed real-session
replay through title, story entry and a native save/load round trip. A publisher
edition with a supported offline startup can be validated independently.

History

- 2026-11-28. Recovered the Chinese launch argument and connected WebP loading
  and DrawDeviceForSteam to shared services. Traced the script's initialization
  failure branch.
- 2026-11-28. Verified the installed wrapper's local provider in an isolated
  native run with no Steam process. Enabled its compatible startup profile
  when the wrapper and provider are recognized. This covers local startup
  for that edition. Authenticated Steam integration remains open.

## SATD-krkr-webp-save

The krglhwebp facade in src/plugins.rs provides WebP loading through the shared
decoder. The original plug-in also advertises a graphic save handler. Its save
modes are not implemented in src/image_api.rs. Close after the original encoder
mode strings and parameters have been mapped to a shared writer and tested
through Layer.saveLayerImage.

History

- 2026-11-28. Enabled WebP loading for KiriKiri scripts that link the format
  plug-in. WebP encoding remains outside that mapping.
