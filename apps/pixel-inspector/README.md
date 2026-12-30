# PIXEL Inspector

Tells what a file is and what it carries. Nothing leaves the computer.

- Size, real format (from the content, with a warning if the extension lies), date and
  SHA-256, which you can compare with a published one.
- Picture dimensions, channels, bit depth and preview; layer names of Photoshop files;
  duration and size of video and audio (needs FFmpeg).
- Camera metadata such as date, device and GPS position, and the contents of `.pixel`
  projects.
- Save a JPEG, PNG or WebP copy without metadata, without compressing it again.

The cleaned copy keeps only the orientation, so sideways photos still show upright.
Other formats cannot be cleaned yet.
