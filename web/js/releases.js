// Every published GitHub release, with notes and files.
(() => {
  const API = "https://api.github.com/repos/IkerPlays/PIXEL/releases";
  const PAGE = 15;
  const $ = (id) => document.getElementById(id);
  const list = $("list"), status = $("status"), more = $("more");
  const query = $("query"), kind = $("kind"), os = $("os");
  let releases = [], lang = document.documentElement.lang;
  let loading = true, failed = false, shown = PAGE;
  const open = new Set();
  const text = (es, en) => (lang === "es" ? es : en);
  const el = (tag, props = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };

  function card(release, latest, index) {
    const files = release.assets.filter((a) => !os.value || a.name.includes(`-${os.value}-`));
    const date = new Date(release.published_at).toLocaleDateString(lang, { dateStyle: "long" });
    const count = files.length === 1 ? text("1 archivo", "1 file") : `${files.length} ${text("archivos", "files")}`;
    const badge = release.prerelease
      ? el("span", { className: "badge dev", textContent: text("Desarrollo", "Development") })
      : el("span", { className: "badge", textContent: text("Estable", "Stable") });
    const summary = el("summary", {},
      el("strong", { textContent: release.name || release.tag_name }), badge,
      release === latest ? el("span", { className: "badge new", textContent: text("Última", "Latest") }) : "",
      el("span", { className: "meta", textContent: `${date} · ${count}` }));
    const rows = files.map((a) =>
      el("tr", {},
        el("td", {}, el("a", { href: a.browser_download_url, textContent: a.name })),
        el("td", { textContent: `${(a.size / 1048576).toFixed(1)} MB` }),
        el("td", { textContent: `${a.download_count} ↓` })));
    const node = el("details", { className: "release", open: open.has(release.tag_name) }, summary,
      release.body ? el("div", { className: "notes", textContent: release.body }) : "",
      rows.length
        ? el("div", { className: "scroll" }, el("table", {}, ...rows))
        : el("p", { textContent: text("Sin archivos para esa plataforma.", "No files for that platform.") }),
      el("p", {}, el("a", { href: release.html_url, textContent: text("Ver en GitHub", "View on GitHub") })));
    node.style.animationDelay = `${Math.min(index % PAGE, 10) * 40}ms`;
    node.addEventListener("toggle", () =>
      node.open ? open.add(release.tag_name) : open.delete(release.tag_name));
    return node;
  }

  function render() {
    const needle = query.value.trim().toLowerCase();
    const found = releases.filter((r) =>
      (kind.value === "all" || r.prerelease === (kind.value === "pre")) &&
      `${r.tag_name} ${r.name || ""}`.toLowerCase().includes(needle));
    const latest = releases[0];
    list.replaceChildren(...found.slice(0, shown).map((r, i) => card(r, latest, i)));
    more.hidden = found.length <= shown;
    status.textContent = failed
      ? text("No se pudo consultar GitHub. Mira la página de versiones del repositorio.", "Could not reach GitHub. See the repository releases page.")
      : loading
        ? text("Cargando…", "Loading…")
        : found.length
          ? found.length === 1 ? text("1 versión", "1 release") : `${found.length} ${text("versiones", "releases")}`
          : text("No hay ninguna versión que coincida.", "No release matches.");
  }

  async function load() {
    try {
      // The API returns at most 100 at a time.
      for (let page = 1; ; page++) {
        const response = await fetch(`${API}?per_page=100&page=${page}`);
        if (!response.ok) throw new Error(response.status);
        const batch = await response.json();
        releases.push(...batch.filter((r) => !r.draft));
        releases.sort((a, b) => b.published_at.localeCompare(a.published_at));
        render();
        if (batch.length < 100) break;
      }
    } catch {
      failed = !releases.length;
    }
    loading = false;
    render();
  }

  const reset = () => { shown = PAGE; render(); };
  query.addEventListener("input", reset);
  kind.addEventListener("change", reset);
  os.addEventListener("change", reset);
  more.addEventListener("click", () => { shown += PAGE; render(); });
  document.addEventListener("pixel-lang", (e) => { lang = e.detail; render(); });
  render();
  load();
})();
