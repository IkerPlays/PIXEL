// Language switch shared by every page. English is in the HTML, Spanish in data-es.
(() => {
  const nodes = [...document.querySelectorAll("[data-es]")];
  nodes.forEach((n) => (n.dataset.en = n.textContent));
  const button = document.getElementById("lang");
  let lang = null;
  try { lang = localStorage.getItem("pixel-lang"); } catch {}
  lang ||= navigator.language.startsWith("es") ? "es" : "en";

  function apply() {
    nodes.forEach((n) => (n.textContent = n.dataset[lang]));
    document.documentElement.lang = lang;
    button.textContent = lang === "es" ? "EN" : "ES";
    document.dispatchEvent(new CustomEvent("pixel-lang", { detail: lang }));
  }
  button.addEventListener("click", () => {
    lang = lang === "es" ? "en" : "es";
    try { localStorage.setItem("pixel-lang", lang); } catch {}
    apply();
  });
  apply();
})();
