# `.pixel` project format

A ZIP container:

| Entry | Content |
|---|---|
| `manifest.json` | `schema_version`, `min_reader_version`, `app_id`, `app_version`, `name`, dates, `assets`, `settings` |
| `documents.json` | size and layers (name, visibility, opacity, blend, PNG entry) |
| `documents/N/M.png` | layer pixels |

Rules: unknown manifest fields are preserved; files needing a newer reader are refused, never
rewritten; older schemas are upgraded by ordered migrations (`MIGRATIONS` in `pixel-project`);
entry names may not leave the container.
