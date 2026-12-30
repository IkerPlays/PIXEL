# PIXEL 3D

A small 3D modeller: add primitives, move, rotate and scale them, edit their faces
(extrude, inset, delete, subdivide), repeat them in a row, mirror them, give them a colour, light the scene, render an
image and exchange models as OBJ or STL.

Controls: drag to orbit, two fingers or right drag to pan, pinch or wheel to zoom,
click to select. Keys: G move, R rotate, S scale, Q orbit, V face mode, E extrude,
Shift+D duplicate, Delete, F centre on the selection.

The picture is drawn on the processor, so it suits models of some tens of thousands of
faces. Rigging: add a spine or single bones, pose them in bone mode (B) with the rotate tool;
the mesh follows automatically. Animation: keyframes (I) store position, rotation, scale
and bone pose; a turntable is one button; export to GIF or MP4.

Not available: sculpting, UV unwrapping and textures, modifiers, weight painting,
inverse kinematics and ray traced rendering.

Run with `cargo run --release -p pixel-3d`.
