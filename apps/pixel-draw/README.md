# PIXEL Draw

Digital painting and image editing. `cargo run -p pixel-draw`

Works today: new/resize canvas, pencil/ink/soft/marker presets, size, hardness, opacity, color,
eraser, stylus pressure where the system reports it, layers (add, duplicate, reorder, hide,
opacity, Normal/Multiply/Screen), undo/redo, zoom, pan, image import, PNG export, `.pixel`
projects, plugin filters, rectangular selection (`M`): painting, filling and shapes stay
inside it, the arrows move its content and it can be flipped, the canvas can be cropped to it, `Delete`
empties it, `Esc` drops it.

Not yet: other selection shapes, transforms, masks, PSD, animation.
