# Changelog

## 0.4.0 (in development)

- Android: Recorder and Live work. The screen is recorded to MP4 or streamed to an RTMP
  or RTMPS server while you use other apps, with microphone and device sound, a
  notification to pause and stop, floating buttons and a bubble with the front camera.
- The same message no longer piles up: it shows once and stays a little longer.
- Hub: long descriptions in the side column wrap instead of being cut off.
- A failed update check says so in your language.

## 0.3.0 (2026-12-31)

- Updates: the check no longer fails when the list of releases is very long.
- Android: the interface stays clear of the status and navigation bars.

- Recorder and Live: see what is being captured while it runs.
- Every application has a Recent menu with its latest projects (desktop).
- Vector: group and ungroup shapes.
- Engine: games with several levels.
- Recovery: search by name, filter by application, and the total size of the history.
- Subtitles: waveform with the subtitles over it, click to move there.
- Audio: export to MP3, FLAC and Ogg (desktop, needs FFmpeg).
- Notes: `[[Title]]` links between notes, and `#tags` to filter them.
- Draw: rectangular selection to limit painting and filling, to clear or move an
  area, and to crop the canvas.
- 3D: repeat a mesh in a row along an axis.
- Photo: Auto picks exposure and contrast.
- Font: kerning pairs, kept in the exported TTF.
- Assets: find repeated files.
- Slides: two column layout.
- Inspector: remove metadata from WebP pictures too.
- Recorder and Live: record the computer's sound along with the microphone, each with
  its volume.
- Recorder: countdown before recording, and F9 to start and stop.
- Code: complete words with Ctrl+Space, duplicate a line with Ctrl+D.
- QR: many codes at once from a list, saved as a ZIP.
- Font: the letter to trace now sits on the baseline and reaches the capital height.
- UI: checkboxes, sliders and progress bars.
- Comic and Publisher: duplicate and reorder pages.
- Vector: unite, subtract and intersect shapes.
- Texture: an ambient occlusion map.
- Recorder and Live: mirror, brightness, contrast and saturation per scene.
- Notes: see which notes link to the open one.
- Audio: record the microphone onto a track.
- Subtitles: save the video with the subtitles as a selectable track.
- Engine: springs that throw the player high.
- Photo: export every photo at once.
- CAD: turn, mirror and duplicate shapes.
- Code: move lines with Alt+Up and Alt+Down.
- Motion: add music or a sound to the MP4.
- Publisher and Slides: the text of the PDF can be searched and copied.
- Font: copy the shapes of another letter.
- Draw: flip what is selected.
- Phones: the Notes toolbar no longer covers the text, and the Texture tabs keep a margin.
- Vector: dashed outlines.
- UI: centre components and change their order.
- Video: cross dissolve between two clips.
- Inspector: picture channels and bit depth, and the layers of Photoshop files.
- Comic: balloon text in the PDF can be searched and copied.
- Comic: balloon tails are outlined like the rest of the balloon.
- UI: text has the same size and weight in the app, the PNG and the HTML.
- Slides: long titles and text get smaller instead of being cut, and negative chart values are drawn.
- Publisher: text carried to the next frame flows again at its width.
- Engine: on phones the exported game is bigger and the camera follows the player.
- Notes: quotes are marked in the exported HTML.
- CAD: dimensions have arrowheads, on screen and in SVG.
- Subtitles, Notes and QR: files in Windows-1252 or UTF-16 are read with their accents. In subtitles a line of spaces separates cues.
- Recorder, Live and Audio: pick cameras and sound devices from a list.
- CAD: import lines, circles, arcs and polylines from DXF; draw arcs through three points.
- Code: comment and uncomment lines with Ctrl+/; Ctrl+S now saves while typing, in every application.

## 0.2.0

- `.pixel` files open in PIXEL Hub from the file manager (Linux packages, Windows installer, Android).
- Ten more languages: Portuguese, French, German, Italian, Polish, Turkish, Russian,
  Chinese, Japanese and Korean.
- Interface: on/off switches, icon buttons to flip and merge layers, softer edges in the
  Hub suggestions.
- Vector: radial gradients. Assets: sort by name, size or type.
- New: PIXEL Recorder and PIXEL Live. Screen and camera recording and RTMP streaming with FFmpeg.
- New: PIXEL Engine. Platform game levels, playable at once, exported as a web game.
- New: PIXEL CAD. 2D drawing with snapping, dimensions, layers, DXF and SVG export.
- New: PIXEL Texture. Seamless textures with color, height, normal and roughness maps.
- New: PIXEL UI. App screen mock-ups with clickable prototypes and HTML export.
- New: PIXEL Code. Code editor with tabs, highlighting, search and replace, and outline.
- New: PIXEL Comic. Panel layouts, pictures, speech balloons, PDF, CBZ and script export.
- New: PIXEL Publisher. Page layout with columns, linked text frames and PDF export.
- New: PIXEL Font. Draw glyphs, preview them and export TrueType fonts.
- New: StudioLink. Inside PIXEL Hub, "Send to" hands the picture you are working on to
  another application without exporting it.
- New: PIXEL Slides. Text, picture and chart slides, full screen presentation and PDF export.
- New: PIXEL Subtitles. SRT and WebVTT editing, timing against video or audio and checks.
- New: PIXEL Photo. Non-destructive photo development with presets and full size export.
- Fixed: PIXEL Draw no longer cuts off imported pictures larger than the canvas.
- Fixed: photos taken sideways now open upright in every application.
- New: PIXEL Inspector. File details, SHA-256, picture metadata and clean copies without it.
- New: PIXEL QR. Make QR codes (text, links, Wi-Fi, contacts) and read them from pictures.
- New: PIXEL Notes. Markdown notes with preview, task lists, pictures, attachments and
  HTML export.
- New: PIXEL Recovery. Every application autosaves and keeps the last 15 versions of
  each project.
- Draw: sepia, black and white and posterize filters; rotate and flip the canvas.
- 3D: pyramid, prism and capsule. Video and Audio: delete a clip and close its gap.
- Video and Audio: clip speed from 0.25x to 4x (the pitch follows the speed).
- Draw: flip a layer. 3D: mirrored copies. Motion: reverse the animation.
- PIXEL Vector: linear gradients, multiple selection with alignment, snapping, combine and break apart, loading your own fonts.
- PIXEL Vector, first version: pen, point editing, shapes, text as curves, SVG import and export, PNG export.

## 0.1.0

- PIXEL Hub: new start screen with side bar, search, shortcuts, suggestions, recent projects and an information column.
- PIXEL Video: titles, brightness, contrast and saturation per clip.
- Video and Audio: clip volume, normalize and track balance.
- PIXEL Draw: symmetry, stroke stabilizer, four more blend modes and merge down.
- PIXEL Motion: layers that follow other layers, pivots, stars and polygons.
- PIXEL 3D: bones with automatic skinning, keyframe animation, turntable, GIF and MP4 export.
- PIXEL 3D: primitives, face editing, lighting, image rendering, OBJ import and OBJ/STL export.
- PIXEL Motion: keyframe animation of shapes, text and images; GIF, MP4 and PNG export.
- Draw: fill, colour picker, line, rectangle and ellipse tools.
- Video and Audio: fade in and fade out per clip.
- PIXEL Video: video, image and audio timeline with preview and MP4 export.
- New application icons, adaptive on Android.
- Opening transitions, sliding tool highlight, ripples and animated tabs.

- PIXEL Audio: multitrack editor with waveforms, trimming, mixing and WAV export.
- PIXEL Assets: library with folders, tags, favorites, search and previews.
- New Hub home with animated background and recent projects.
- Android: system file picker, copies of saved files in Downloads/PIXEL, content kept clear of the system bars.

- Redesigned interface: Inter typeface, new palette, panel cards, floating toolbar and new controls.
- Short animations throughout, with a setting to turn them off.
- Website: page listing every release with its files.
- Shared core: settings, themes, localization (en, es), project format, renderer, media, plugins.
- PIXEL Draw: canvas, brushes, eraser, layers, blend modes, undo/redo, zoom, pan, PNG export, image import, plugin filters.
- PIXEL Hub: one application containing the suite (currently PIXEL Draw).
- Built-in updater.
- Website with downloads and a free asset store.
- Packaging and release workflows.
