//! A game as one self-contained web page.

use crate::game::Level;
use pixel_core::{Error, Result};

const PLAYER: &str = include_str!("player.js");

pub fn html(levels: &[Level]) -> Result<String> {
    let level = levels
        .first()
        .ok_or_else(|| Error::msg("the game has no levels"))?;
    // "<" is escaped so a level name cannot close the script.
    let data = serde_json::to_string(levels)
        .map_err(|e| Error::msg(e.to_string()))?
        .replace('<', "\\u003c");
    let title = level
        .name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let (w, h) = (level.width * 32, level.height * 32);
    Ok(format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n\
         body{{margin:0;background:#0d0f16;display:flex;flex-direction:column;\
         align-items:center;justify-content:center;min-height:100vh;touch-action:none}}\n\
         canvas{{height:auto}}\n\
         nav{{display:none;gap:16px;margin-top:16px}}\n\
         button{{font-size:28px;width:84px;height:64px;border-radius:16px;border:0;\
         background:#2a3048;color:#fff;user-select:none}}\n\
         @media (pointer:coarse){{nav{{display:flex}}}}\n</style>\n</head>\n<body>\n\
         <canvas id=\"game\" width=\"{w}\" height=\"{h}\"></canvas>\n\
         <nav><button data-key=\"left\">◀</button><button data-key=\"right\">▶</button>\
         <button data-key=\"jump\">▲</button></nav>\n\
         <script>\nconst LEVELS = {data};\n{PLAYER}</script>\n</body>\n</html>\n"
    ))
}
