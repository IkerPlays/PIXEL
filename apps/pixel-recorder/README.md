# PIXEL Recorder

Record the screen, a region, a camera or a test pattern, with the microphone and the computer's own sound mixed, each with its volume, and a picture overlay,
to MKV or MP4. Scenes keep source setups, each with mirror, brightness, contrast and
saturation filters. A countdown can delay the start, and `F9`
starts or stops while the window has the focus.

Needs FFmpeg installed. Works on Linux (X11; Wayland shows only X11 windows), Windows and
macOS (allow screen recording in System Settings). Not on Android or iOS. Only Linux is
tested so far.

Device names are typed by hand; list them with
`ffmpeg -list_devices true -f dshow -i dummy` (Windows) or
`ffmpeg -f avfoundation -list_devices true -i ""` (macOS).

Limits compared with OBS Studio: one video source and one overlay per scene, scenes cannot
be switched while recording, a preview of only two pictures a second, only basic picture filters and no configurable hotkeys, and the mixer is just a volume per source, set before starting. The
code is our own, not taken from OBS.
