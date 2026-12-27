// Asset store: renders data/assets.json with search and category filter.
(() => {
  const list = document.getElementById("store");
  const query = document.getElementById("query");
  const category = document.getElementById("category");
  const names = {
    "": ["Todas las categorías", "All categories"], palette: ["Paletas", "Palettes"],
    texture: ["Texturas", "Textures"], audio: ["Sonidos", "Sounds"], plugin: ["Plugins", "Plugins"],
  };
  let assets = [], lang = document.documentElement.lang;
  const text = (es, en) => (lang === "es" ? es : en);
  const el = (tag, props = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };

  function preview(a) {
    if (a.colors) {
      const row = el("div", { className: "swatches" });
      for (const c of a.colors) {
        const s = el("span");
        s.style.background = c;
        row.append(s);
      }
      return row;
    }
    if (a.category === "texture") return el("img", { src: a.file, alt: a.name, loading: "lazy" });
    if (a.category === "audio") return el("audio", { src: a.file, controls: true, preload: "none" });
    return el("b", { textContent: "</>" });
  }

  function options() {
    const current = category.value;
    category.replaceChildren(...Object.entries(names).map(([value, n]) => el("option", { value, textContent: text(...n) })));
    category.value = current;
    query.placeholder = text("Buscar…", "Search…");
  }

  function render() {
    const q = query.value.trim().toLowerCase();
    const shown = assets.filter((a) =>
      (!category.value || a.category === category.value) &&
      `${a.name} ${a.es} ${a.en} ${a.apps.join(" ")}`.toLowerCase().includes(q));
    list.replaceChildren(...shown.map((a) =>
      el("article", { className: "card" },
        el("div", { className: "preview" }, preview(a)),
        el("h3", { textContent: a.name }),
        el("p", { textContent: text(a.es, a.en) }),
        el("small", { textContent: `${a.apps.join(", ")} · ${a.license} · ${Math.max(1, Math.round(a.bytes / 1024))} KB` }),
        el("a", { className: "button", href: a.file, download: "", textContent: text("Descargar", "Download") }))));
    if (!shown.length) list.textContent = text("No hay recursos que coincidan.", "No matching assets.");
  }

  document.addEventListener("pixel-lang", (e) => { lang = e.detail; options(); render(); });
  query.addEventListener("input", render);
  category.addEventListener("change", render);
  options();
  fetch("data/assets.json")
    .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
    .then((data) => { assets = data; render(); })
    .catch(() => (list.textContent = text("No se pudo cargar el catálogo.", "Could not load the catalog.")));
})();
