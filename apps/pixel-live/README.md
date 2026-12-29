# PIXEL Live

Stream your screen, a camera or a test pattern to an RTMP or RTMPS server, with the same
scenes as PIXEL Recorder.

Needs FFmpeg with libx264. Linux, Windows and macOS; not Android or iOS. Tested only on
Linux against a local RTMP server, not yet with a streaming platform.

The stream key is kept in memory and never written to projects. While streaming it is
part of the FFmpeg command line, which other programs of the same user can read.
