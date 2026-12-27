# Architecture

## Technology choices
| Choice | Why |
|---|---|
| **Rust** | Native speed, low memory, memory safety, one codebase for desktop and mobile. |
| **egui / eframe** | Small immediate-mode UI, custom workspaces, runs on all five platforms. Trade-off: not native widgets, limited mobile text input. |
| **wgpu** | Vulkan, Metal, DirectX 12 and OpenGL, with software adapters as CPU fallback. |
| **FFmpeg as a process** | Video support without linking or redistributing it. |
| **WebAssembly (wasmi)** | Sandboxed plugins that also work where JIT is forbidden (iOS). |

Not chosen: Qt (LGPL/commercial obligations, heavier toolchain), Flutter (second language and FFI
boundary for the engine), Skia directly (more work than the UI toolkit saves), SQLite (not needed yet).

## Layers
`apps/*` → `pixel-ui` → `pixel-media`, `pixel-renderer`, `pixel-project`, `pixel-plugin-api`,
`pixel-settings`, `pixel-update` → `pixel-core`, `pixel-platform`.

An application implements the `PixelApp` trait; the shell provides menus, dockable panels
(bottom tabs on narrow screens), dialogs, shortcuts, notifications, settings and updates.
The canvas compositor runs on the CPU and the GPU presents the result.
