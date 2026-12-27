// Lists the packages of the published GitHub releases.
(() => {
  const REPO = "IkerPlays/PIXEL";
  const box = document.getElementById("releases");
  const os = document.getElementById("os");
  const pre = document.getElementById("pre");
  const systems = ["Windows", "Linux", "macOS", "Android", "iOS"];
  let releases = null, failed = false, lang = document.documentElement.lang;
  const text = (es, en) => (lang === "es" ? es : en);
  const el = (tag, props = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };

  const ua = navigator.userAgent;
  const mine = /Android/.test(ua) ? "Android" : /iPhone|iPad/.test(ua) ? "iOS" : /Mac/.test(ua) ? "macOS" : /Win/.test(ua) ? "Windows" : "Linux";
  os.append(...systems.map((s) => el("option", { value: s, textContent: s, selected: s === mine })));

  function render() {
    if (failed || !releases) {
      box.textContent = failed
        ? text("No se pudo consultar GitHub. Mira la página de versiones del repositorio.", "Could not reach GitHub. See the repository releases page.")
        : text("Cargando…", "Loading…");
      return;
    }
    const release = releases.find((r) => !r.draft && (pre.checked || !r.prerelease));
    if (!release) {
      box.replaceChildren(
        el("p", { textContent: text("Todavía no hay ninguna versión publicada. Puedes compilar desde el código (ver Guía).", "No release has been published yet. You can build from source (see Docs).") }),
        el("a", { href: `https://github.com/${REPO}/actions`, textContent: text("Ver compilaciones automáticas", "See automated builds") }));
      return;
    }
    const files = release.assets.filter((a) => a.name.includes(`-${os.value}-`));
    const rows = files.map((a) =>
      el("tr", {},
        el("td", {}, el("a", { href: a.browser_download_url, textContent: a.name })),
        el("td", { textContent: `${(a.size / 1048576).toFixed(1)} MB` })));
    box.replaceChildren(
      el("h2", { textContent: `${release.name || release.tag_name}${release.prerelease ? text(" (desarrollo)", " (development)") : ""}` }),
      rows.length ? el("table", {}, ...rows) : el("p", { textContent: text("Esta versión no tiene paquetes para esa plataforma.", "This release has no packages for that platform.") }),
      el("a", { href: release.html_url, textContent: text("Notas y sumas de verificación", "Notes and checksums") }));
  }

  document.addEventListener("pixel-lang", (e) => { lang = e.detail; render(); });
  os.addEventListener("change", render);
  pre.addEventListener("change", render);
  render();
  fetch(`https://api.github.com/repos/${REPO}/releases?per_page=20`)
    .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
    .then((data) => { releases = data; render(); })
    .catch(() => { failed = true; render(); });
})();
