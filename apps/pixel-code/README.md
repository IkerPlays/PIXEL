# PIXEL Code

A code editor.

- Tabs, line numbers and coloring for Rust, Python, JavaScript and relatives, C/C++,
  HTML, CSS, JSON/TOML/YAML, shell and Markdown.
- Ctrl+Space finishes a word with one already in the file; Ctrl+D duplicates the line;
  Alt+Up and Alt+Down move it.
- Ctrl+/ comments or uncomments the selected lines.
- Find, replace all, go to line, automatic indentation and an outline of definitions.
- Files keep their line ends. A `.pixel` project stores a set of files together.

Limits: it does not run or compile code, and has no language server,
terminal or Git yet. Files up to 1 MB of UTF-8 text. On Android and iOS a file opened
from another application may be a copy: use "Save file as" to choose where it goes.
