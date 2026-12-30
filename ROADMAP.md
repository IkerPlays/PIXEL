# Roadmap

## How versions work

- **Development builds** (`X.Y.0-dev.N`) are published from every code change on `main`.
  They are for testing and may be rough.
- **Stable releases** (`X.Y.0`) are tagged once the version's work passes its tests and
  has been tried. Fixes go in `X.Y.1`, `X.Y.2`…
- Each version adds **one** new application or system and improves the existing ones.
- Every project, from any application, is saved as a **`.pixel`** file
  ([format](docs/architecture/project-format.md)). Other formats are exports.

A new application starts small. It is listed as available only with what really works,
and grows in later versions.

## Versions

| Version | New | First goal |
|---|---|---|
| 0.1.0 | Hub, Draw, Video, Motion, 3D, Audio, Assets | The current suite |
| 0.2.0 | PIXEL Vector | Shapes, paths, text, SVG import and export |
| 0.3.0 | PIXEL Recovery | Autosave, project history and restore |
| 0.4.0 | PIXEL Notes | Markdown, images, attachments |
| 0.5.0 | PIXEL QR | Create and read QR codes |
| 0.6.0 | PIXEL Inspector | Formats, codecs, metadata, channels, layers |
| 0.7.0 | PIXEL Photo | RAW development, colour, retouching, photo library |
| 0.8.0 | PIXEL Subtitles | Create, synchronise, edit and export subtitles |
| 0.9.0 | PIXEL Slides | Slides, transitions, charts, PDF export |
| 1.0.0 | — | Consolidation: stability, performance, documentation |
| 1.1.0 | PIXEL StudioLink | Send work between applications without exporting |
| 1.2.0 | PIXEL Font | Create, edit, preview and export fonts |
| 1.3.0 | PIXEL Publisher | Layout for books, magazines and posters |
| 1.4.0 | PIXEL Comic | Pages, panels, speech bubbles, scripts |
| 1.5.0 | PIXEL Code | Code editor, highlighting, terminal, extensions |
| 1.6.0 | PIXEL UI | Interface design and prototypes |
| 1.7.0 | PIXEL Recorder | Screen, camera and audio recording, scenes |
| 1.8.0 | PIXEL CAD | Technical drawings, parts, measurements |
| 1.9.0 | PIXEL Texture | 3D painting, PBR materials, UVs |
| 2.0.0 | PIXEL Engine | Scene editor, nodes, physics, scripting, export |
| 2.1.0 | PIXEL Live | Several people working on one project |
| 2.2.0 | — | Consolidation of the whole suite |

Already in the 0.2.0 development builds, ahead of their version, as first versions:
PIXEL Recovery, Notes, QR, Inspector, Photo (without RAW files yet), Subtitles and Slides. StudioLink has started inside the Hub, sending pictures only, and PIXEL Font, Publisher, Comic, Code, UI, Texture, CAD, Engine, Recorder and Live have first versions. Inspector lists layers only for Photoshop files.

## Improvements carried across versions

- Open `.pixel` files from the system's file manager.
- PIXEL Draw: pressure curves, selections, transforms, masks, PSD interoperability.
- Platform: signed releases, touch-first layout, Android storage picker, iOS distribution.
