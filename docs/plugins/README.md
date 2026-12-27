# Plugins (API 1.0)

A folder with `plugin.toml` and a `.wasm` or `.wat` module, placed in the plugins folder
(PIXEL Draw → Filters → Plugins folder).

```toml
id = "org.example.filter"
name = "My filter"
version = "1.0.0"
api = "^1.0"
entry = "filter.wat"
apps = ["pixel-draw"]
permissions = ["image"]
# [dependencies]
# "org.example.base" = "^1"
```

The module must export `memory`, `alloc(len: i32) -> i32` and `apply(ptr: i32, width: i32, height: i32)`
and import nothing. Pixels are straight-alpha RGBA8. Without the `image` permission nothing is passed in.
Memory is capped at 512 MB and execution is metered. See `plugins/examples/`.
