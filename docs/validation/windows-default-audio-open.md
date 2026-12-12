# Default desktop audio format selection

Four interleaved pairs of independent processes opened the same Windows shared render endpoint through the player's CPAL version. The endpoint's default configuration was stereo float32 at 48 kHz. Enumerating supported formats selected the same configuration and produced the first callback after 665–746 ms. Using the default directly produced it after 105–112 ms. The default-device and mix-format queries took about 12–15 ms combined.

When the default already has all three preferred properties the device worker can open it immediately. Other channel counts, sample rates and representations follow the existing enumeration and fallback. The endpoint remains lazy and initialization failures remain visible. The synthetic test covers each selection condition separately. Callback timings are specific to the measured Windows endpoint.
