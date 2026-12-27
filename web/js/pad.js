// The little drawing pad on the home page.
(() => {
  const canvas = document.getElementById("pad");
  const ctx = canvas.getContext("2d");
  const colors = ["#ff6b4a", "#b46bff", "#3d8bff", "#2fd08a", "#ffc23d"];
  let color = 0, down = false;
  const paint = (e) => {
    const r = canvas.getBoundingClientRect();
    ctx.fillStyle = colors[color];
    ctx.fillRect(Math.floor(((e.clientX - r.left) / r.width) * 24), Math.floor(((e.clientY - r.top) / r.height) * 24), 1, 1);
  };
  canvas.addEventListener("pointerdown", (e) => { down = true; color = (color + 1) % colors.length; canvas.setPointerCapture(e.pointerId); paint(e); });
  canvas.addEventListener("pointermove", (e) => down && paint(e));
  for (const type of ["pointerup", "pointercancel"]) canvas.addEventListener(type, () => (down = false));
  document.getElementById("pad-clear").addEventListener("click", () => ctx.clearRect(0, 0, 24, 24));
})();
