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

## Opening from the system

Every PIXEL application saves its projects in this format; other formats are exports.
The Linux packages and Windows installer of PIXEL Hub register the `.pixel` extension, and
its Android APK offers to open such files. macOS and iOS do not yet.
