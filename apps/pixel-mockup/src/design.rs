//! Screens made of components, drawn as pictures or as a clickable web page.

use pixel_renderer::compose::{ellipse, fill, frame, line, polygon, round, wrap};
use pixel_renderer::{text_width, Raster};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Device {
    #[default]
    Phone,
    Tablet,
    Desktop,
}

impl Device {
    pub const ALL: [(Device, &'static str); 3] = [
        (Device::Phone, "Phone"),
        (Device::Tablet, "Tablet"),
        (Device::Desktop, "Desktop"),
    ];

    pub fn size(self) -> (usize, usize) {
        match self {
            Device::Phone => (390, 844),
            Device::Tablet => (820, 1180),
            Device::Desktop => (1280, 800),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Box,
    Text,
    Button,
    Input,
    Image,
    Switch,
    Avatar,
    Checkbox,
    Slider,
    Progress,
}

impl Kind {
    pub const ALL: [(Kind, &'static str); 10] = [
        (Kind::Box, "Box"),
        (Kind::Text, "Text"),
        (Kind::Button, "Button"),
        (Kind::Input, "Input"),
        (Kind::Image, "Image"),
        (Kind::Switch, "Switch"),
        (Kind::Avatar, "Avatar"),
        (Kind::Checkbox, "Checkbox"),
        (Kind::Slider, "Slider"),
        (Kind::Progress, "Progress bar"),
    ];

    fn size(self) -> (f32, f32) {
        match self {
            Kind::Box => (320.0, 160.0),
            Kind::Text => (280.0, 40.0),
            Kind::Button => (280.0, 52.0),
            Kind::Input => (320.0, 52.0),
            Kind::Image => (320.0, 200.0),
            Kind::Switch => (64.0, 36.0),
            Kind::Avatar => (80.0, 80.0),
            Kind::Checkbox => (240.0, 28.0),
            Kind::Slider => (280.0, 28.0),
            Kind::Progress => (280.0, 10.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub kind: Kind,
    pub area: [f32; 4],
    pub text: String,
    /// Fill color; for text, the color of the letters.
    pub color: [u8; 3],
    pub radius: f32,
    pub size: f32,
    /// The screen that opens when this is pressed.
    pub link: Option<usize>,
    /// Whether a switch or a checkbox starts on.
    pub on: bool,
    /// How far a slider or a progress bar is, 0 to 100.
    #[serde(default = "half")]
    pub value: f32,
}

fn half() -> f32 {
    50.0
}

impl Element {
    pub fn new(kind: Kind, x: f32, y: f32) -> Self {
        let (w, h) = kind.size();
        let color = match kind {
            Kind::Box => [241, 242, 246],
            Kind::Text => [24, 26, 34],
            Kind::Button | Kind::Switch | Kind::Checkbox | Kind::Slider | Kind::Progress => {
                [84, 96, 232]
            }
            Kind::Input => [255, 255, 255],
            Kind::Image | Kind::Avatar => [214, 217, 228],
        };
        Self {
            kind,
            area: [x, y, w, h],
            text: String::new(),
            color,
            radius: if kind == Kind::Image { 8.0 } else { 14.0 },
            size: if kind == Kind::Text { 28.0 } else { 17.0 },
            link: None,
            on: true,
            value: half(),
        }
    }

    fn labelled(kind: Kind, text: &str, x: f32, y: f32) -> Self {
        Self {
            text: text.into(),
            ..Self::new(kind, x, y)
        }
    }

    /// Letters that read well over `color`.
    fn ink(&self) -> [u8; 3] {
        let [r, g, b] = self.color.map(u32::from);
        if r * 3 + g * 6 + b > 1500 {
            [90, 94, 110]
        } else {
            [255; 3]
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub name: String,
    pub background: [u8; 3],
    pub elements: Vec<Element>,
}

impl Screen {
    pub fn blank(name: &str) -> Self {
        Self {
            name: name.into(),
            background: [255; 3],
            elements: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub device: Device,
    pub screens: Vec<Screen>,
}

/// A sign-in screen that leads to a list, and back.
impl Default for Design {
    fn default() -> Self {
        let mut enter = Element::labelled(Kind::Button, "Sign in", 35.0, 500.0);
        enter.area[2] = 320.0;
        enter.link = Some(1);
        let mut login = Screen::blank("Login");
        login.elements = vec![
            Element {
                area: [155.0, 140.0, 80.0, 80.0],
                ..Element::new(Kind::Avatar, 0.0, 0.0)
            },
            Element::labelled(Kind::Text, "Welcome", 55.0, 250.0),
            Element::labelled(Kind::Input, "Email", 35.0, 340.0),
            Element::labelled(Kind::Input, "Password", 35.0, 410.0),
            enter,
        ];
        let mut home = Screen::blank("Home");
        let mut back = Element::labelled(Kind::Button, "Sign out", 35.0, 750.0);
        back.area[2] = 320.0;
        back.link = Some(0);
        home.elements = vec![
            Element::labelled(Kind::Text, "Today", 35.0, 60.0),
            Element::new(Kind::Image, 35.0, 130.0),
            Element::new(Kind::Box, 35.0, 350.0),
            Element::labelled(Kind::Text, "Notifications", 35.0, 540.0),
            Element::new(Kind::Switch, 290.0, 542.0),
            back,
        ];
        Self {
            device: Device::Phone,
            screens: vec![login, home],
        }
    }
}

impl Design {
    /// Removes a screen and keeps every link pointing where it did.
    pub fn remove_screen(&mut self, index: usize) {
        if self.screens.len() < 2 || index >= self.screens.len() {
            return;
        }
        self.screens.remove(index);
        for element in self.screens.iter_mut().flat_map(|s| &mut s.elements) {
            element.link = match element.link {
                Some(to) if to == index => None,
                Some(to) if to > index => Some(to - 1),
                other => other,
            };
        }
    }
}

/// The font's full height over its em square, which is what CSS sizes.
const EM: f32 = 1.21;

fn draw(out: &mut Raster, element: &Element, scale: f32) {
    let [x, y, w, h] = element.area.map(|v| v * scale);
    let radius = element.radius * scale;
    let size = element.size * scale;
    // The same size as that many pixels in the exported HTML.
    let em = size * EM;
    let words = |out: &mut Raster, color, left: Option<f32>| {
        let left = left.unwrap_or_else(|| x + (w - text_width(&element.text, em) as f32) / 2.0);
        let top = y + (h - size * 1.2) / 2.0;
        line(out, &element.text, em, left as i64, top as i64, color);
    };
    match element.kind {
        Kind::Box => round(out, x, y, w, h, radius, element.color),
        Kind::Text => {
            let lines = wrap(&element.text, em, w.max(1.0) as usize);
            for (i, text) in lines.iter().enumerate() {
                let top = y + i as f32 * size * 1.3;
                line(out, text, em, x as i64, top as i64, element.color);
            }
        }
        Kind::Button => {
            round(out, x, y, w, h, radius, element.color);
            words(out, element.ink(), None);
        }
        Kind::Input => {
            round(out, x, y, w, h, radius, [196, 200, 214]);
            let edge = 1.5 * scale;
            let (w2, h2) = (w - 2.0 * edge, h - 2.0 * edge);
            round(
                out,
                x + edge,
                y + edge,
                w2,
                h2,
                radius - edge,
                element.color,
            );
            words(out, [130, 134, 150], Some(x + 16.0 * scale));
        }
        Kind::Image => {
            round(out, x, y, w, h, radius, element.color);
            // Mountains and a sun stand for a picture.
            let ink = [150, 156, 176];
            polygon(
                out,
                &[
                    (x + w * 0.2, y + h * 0.75),
                    (x + w * 0.42, y + h * 0.4),
                    (x + w * 0.55, y + h * 0.6),
                    (x + w * 0.66, y + h * 0.48),
                    (x + w * 0.82, y + h * 0.75),
                ],
                ink,
            );
            let r = h.min(w) * 0.07;
            polygon(out, &ellipse(x + w * 0.7, y + h * 0.28, r, r), ink);
        }
        Kind::Switch => {
            let track = if element.on {
                element.color
            } else {
                [196, 200, 214]
            };
            round(out, x, y, w, h, h / 2.0, track);
            let r = h / 2.0 - 3.0 * scale;
            let cx = if element.on {
                x + w - h / 2.0
            } else {
                x + h / 2.0
            };
            polygon(out, &ellipse(cx, y + h / 2.0, r, r), [255; 3]);
        }
        Kind::Checkbox => {
            let side = h.min(w);
            if element.on {
                round(out, x, y, side, side, side * 0.22, element.color);
                // The tick.
                let tick = [
                    (x + side * 0.2, y + side * 0.52),
                    (x + side * 0.42, y + side * 0.74),
                    (x + side * 0.82, y + side * 0.32),
                    (x + side * 0.74, y + side * 0.24),
                    (x + side * 0.42, y + side * 0.57),
                    (x + side * 0.28, y + side * 0.44),
                ];
                polygon(out, &tick, element.ink());
            } else {
                round(out, x, y, side, side, side * 0.22, [196, 200, 214]);
                let edge = 2.0 * scale;
                let inside = side - 2.0 * edge;
                round(
                    out,
                    x + edge,
                    y + edge,
                    inside,
                    inside,
                    side * 0.15,
                    [255; 3],
                );
            }
            let top = y + (h - size * 1.2) / 2.0;
            let left = x + side + 10.0 * scale;
            line(
                out,
                &element.text,
                em,
                left as i64,
                top as i64,
                [24, 26, 34],
            );
        }
        Kind::Slider => {
            let (middle, knob) = (y + h / 2.0, h / 2.0);
            let thick = 6.0 * scale;
            let at = x + knob + (w - 2.0 * knob) * element.value.clamp(0.0, 100.0) / 100.0;
            let rail = middle - thick / 2.0;
            round(out, x, rail, w, thick, thick / 2.0, [196, 200, 214]);
            round(out, x, rail, at - x, thick, thick / 2.0, element.color);
            polygon(out, &ellipse(at, middle, knob, knob), element.color);
        }
        Kind::Progress => {
            round(out, x, y, w, h, h / 2.0, [222, 225, 234]);
            let done = w * element.value.clamp(0.0, 100.0) / 100.0;
            if done > 0.0 {
                round(out, x, y, done, h, h / 2.0, element.color);
            }
        }
        Kind::Avatar => {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            polygon(out, &ellipse(cx, cy, w / 2.0, h / 2.0), element.color);
            let ink = [150, 156, 176];
            polygon(out, &ellipse(cx, y + h * 0.4, w * 0.17, h * 0.17), ink);
            polygon(out, &ellipse(cx, y + h * 0.77, w * 0.28, h * 0.15), ink);
        }
    }
}

pub fn render(design: &Design, index: usize, scale: f32) -> Raster {
    let (w, h) = design.device.size();
    let (w, h) = ((w as f32 * scale) as usize, (h as f32 * scale) as usize);
    let mut out = Raster::filled(w, h, [255; 4]);
    let Some(screen) = design.screens.get(index) else {
        return out;
    };
    fill(&mut out, 0, 0, w as i64, h as i64, screen.background);
    for element in &screen.elements {
        draw(&mut out, element, scale);
    }
    frame(&mut out, 0, 0, w as i64, h as i64, 1, [190, 192, 204]);
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// One HTML file with every screen; links work without any script.
pub fn html(design: &Design, title: &str) -> String {
    let (w, h) = design.device.size();
    let mut out = format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width={w}\">\n<title>{}</title>\n<style>\n\
         body{{margin:0;background:#15161c;font-family:Inter,system-ui,sans-serif;font-weight:600}}\n\
         input{{font:inherit}}\n\
         .s{{display:none;position:relative;overflow:hidden;width:{w}px;height:{h}px;margin:auto}}\n\
         .s:target{{display:block}}\n\
         body:not(:has(.s:target)) #s0{{display:block}}\n\
         .s>*{{position:absolute;box-sizing:border-box;margin:0;text-decoration:none;\
         white-space:pre-wrap;overflow:hidden}}\n\
         .w{{appearance:none;cursor:pointer;background:#c4c8d6}}\n\
         .w::after{{content:'';position:absolute;top:3px;bottom:3px;left:3px;\
         aspect-ratio:1;border-radius:50%;background:#fff}}\n\
         .w:checked{{background:var(--c)}}\n\
         .w:checked::after{{left:auto;right:3px}}\n\
         </style>\n</head>\n<body>\n",
        escape(title)
    );
    for (i, screen) in design.screens.iter().enumerate() {
        let _ = writeln!(
            out,
            "<div class=\"s\" id=\"s{i}\" style=\"background:{}\">",
            hex(screen.background)
        );
        for e in &screen.elements {
            let [x, y, ew, eh] = e.area;
            let place = format!("left:{x:.0}px;top:{y:.0}px;width:{ew:.0}px;height:{eh:.0}px");
            let (color, ink, text) = (hex(e.color), hex(e.ink()), escape(&e.text));
            let (radius, size) = (e.radius, e.size);
            let inner = match e.kind {
                Kind::Box => format!(
                    "<div style=\"{place};background:{color};border-radius:{radius}px\"></div>"
                ),
                Kind::Text => format!(
                    "<div style=\"{place};color:{color};font-size:{size}px;line-height:1.3\">{text}</div>"
                ),
                Kind::Button => format!(
                    "<div style=\"{place};background:{color};color:{ink};border-radius:{radius}px;\
                     font-size:{size}px;display:flex;align-items:center;justify-content:center\">{text}</div>"
                ),
                Kind::Input => format!(
                    "<input placeholder=\"{text}\" style=\"{place};background:{color};\
                     border:1.5px solid #c4c8d6;border-radius:{radius}px;padding:0 16px;font-size:{size}px\">"
                ),
                Kind::Image => {
                    // The same mountains and sun as in the application.
                    let r = eh.min(ew) * 0.07;
                    format!(
                        "<svg style=\"{place};background:{color};border-radius:{radius}px\" \
                         viewBox=\"0 0 {ew:.0} {eh:.0}\" fill=\"#969cb0\"><path d=\"M{} {}L{} {}L{} {}\
                         L{} {}L{} {}Z\"/><circle cx=\"{}\" cy=\"{}\" r=\"{r}\"/></svg>",
                        ew * 0.2, eh * 0.75, ew * 0.42, eh * 0.4, ew * 0.55, eh * 0.6,
                        ew * 0.66, eh * 0.48, ew * 0.82, eh * 0.75, ew * 0.7, eh * 0.28,
                    )
                }
                Kind::Avatar => format!(
                    "<svg style=\"{place};background:{color};border-radius:50%\" \
                     viewBox=\"0 0 100 100\" preserveAspectRatio=\"none\" fill=\"#969cb0\">\
                     <ellipse cx=\"50\" cy=\"40\" rx=\"17\" ry=\"17\"/>\
                     <ellipse cx=\"50\" cy=\"77\" rx=\"28\" ry=\"15\"/></svg>"
                ),
                Kind::Checkbox => format!(
                    "<label style=\"{place};display:flex;align-items:center;gap:10px;font-size:{size}px\">\
                     <input type=\"checkbox\"{} style=\"width:{eh:.0}px;height:{eh:.0}px;margin:0;\
                     accent-color:{color}\">{text}</label>",
                    if e.on { " checked" } else { "" }
                ),
                Kind::Slider => format!(
                    "<input type=\"range\" value=\"{:.0}\" style=\"{place};accent-color:{color}\">",
                    e.value
                ),
                Kind::Progress => format!(
                    "<div style=\"{place};background:#dee1ea;border-radius:{}px\">\
                     <div style=\"width:{:.0}%;height:100%;background:{color};border-radius:inherit\">\
                     </div></div>",
                    eh / 2.0,
                    e.value.clamp(0.0, 100.0)
                ),
                Kind::Switch => format!(
                    "<input class=\"w\" type=\"checkbox\"{} style=\"{place};--c:{color};border-radius:{}px\">",
                    if e.on { " checked" } else { "" },
                    eh / 2.0
                ),
            };
            match e.link.filter(|&to| to < design.screens.len()) {
                Some(to) => {
                    let _ = writeln!(out, "{inner}<a href=\"#s{to}\" style=\"{place}\"></a>");
                }
                None => {
                    let _ = writeln!(out, "{inner}");
                }
            }
        }
        out.push_str("</div>\n");
    }
    out.push_str("</body>\n</html>\n");
    out
}
