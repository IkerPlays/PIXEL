// The game of PIXEL Engine for the browser; the same rules as game.rs.
const RATE = 60, BW = 0.7, BH = 0.9;
const canvas = document.getElementById("game");
const ctx = canvas.getContext("2d");
const keys = { left: false, right: false, jump: false };
let tiles, enemies, x, y, vy, grounded, coins, deaths = 0, won;
let number = 0, banked = 0, LEVEL = LEVELS[0];

function tile(tx, ty) {
  if (tx < 0 || tx >= LEVEL.width) return "Wall";
  if (ty < 0 || ty >= LEVEL.height) return "Empty";
  return tiles[ty * LEVEL.width + tx];
}
function reset() {
  LEVEL = LEVELS[number];
  size();
  tiles = LEVEL.tiles.slice();
  enemies = [];
  let start = 0;
  tiles.forEach((t, i) => {
    const cx = (i % LEVEL.width) + (1 - BW) / 2, cy = Math.floor(i / LEVEL.width) + 1 - BH;
    if (t === "Enemy") { tiles[i] = "Empty"; enemies.push({ x: cx, y: cy - 0.001, direction: -1 }); }
    if (t === "Start") start = i;
  });
  x = (start % LEVEL.width) + (1 - BW) / 2;
  y = Math.floor(start / LEVEL.width) + 1 - BH;
  vy = 0; grounded = false; coins = 0; won = false;
}
// A narrow screen shows part of the level, and the camera follows.
function size() {
  const view = innerWidth < 700 ? Math.min(LEVEL.width, 14) : LEVEL.width;
  canvas.width = view * 32; canvas.height = LEVEL.height * 32;
  canvas.style.width = `min(100vw, ${LEVEL.width * 32}px)`;
}
addEventListener("resize", size);
function die() { deaths += 1; reset(); }
// The flag leads to the next level; coins of finished levels are kept.
function advance() {
  if (!won || number + 1 >= LEVELS.length) return;
  banked += coins; number += 1; reset();
}
function blocked(px, py) {
  return [[px, py], [px + BW, py], [px, py + BH], [px + BW, py + BH]]
    .some(([a, b]) => tile(Math.floor(a), Math.floor(b)) === "Wall");
}
function step() {
  if (won) return;
  const dt = 1 / RATE;
  const run = 6 * (keys.right - keys.left);
  if (keys.jump && grounded) vy = -13;
  vy = Math.min(vy + 32 * dt, 18);
  const nx = x + run * dt;
  if (!blocked(nx, y)) x = nx;
  const ny = y + vy * dt;
  grounded = false;
  if (blocked(x, ny)) {
    if (vy > 0) { y = Math.floor(ny + BH) - BH - 0.001; grounded = true; }
    else y = Math.floor(ny) + 1;
    vy = 0;
  } else y = ny;
  for (const e of enemies) {
    const next = e.x + 2 * e.direction * dt;
    const ahead = e.direction > 0 ? next + BW : next;
    const floor = tile(Math.floor(ahead), Math.floor(e.y + BH + 0.05));
    if (blocked(next, e.y) || floor !== "Wall") e.direction = -e.direction;
    else e.x = next;
  }
  for (const [px, py] of [[0.1, 0.1], [BW - 0.1, 0.1], [0.1, BH - 0.1], [BW - 0.1, BH - 0.1]]) {
    const tx = Math.floor(x + px), ty = Math.floor(y + py), t = tile(tx, ty);
    if (t === "Coin") { tiles[ty * LEVEL.width + tx] = "Empty"; coins += 1; }
    if (t === "Goal") won = true;
    if (t === "Spring" && vy >= 0) { vy = -18; grounded = false; }
    if (t === "Spike") return die();
  }
  const hit = enemies.findIndex((e) => Math.abs(e.x - x) < BW && Math.abs(e.y - y) < BH);
  if (hit >= 0) {
    if (vy > 1 && y + BH - enemies[hit].y < 0.5) { enemies.splice(hit, 1); vy = -9; }
    else return die();
  }
  if (y > LEVEL.height + 1) die();
}
function draw() {
  const s = 32, view = canvas.width / s;
  const camera = Math.max(0, Math.min(x + BW / 2 - view / 2, LEVEL.width - view));
  ctx.setTransform(1, 0, 0, 1, -Math.round(camera * s), 0);
  const box = (color, bx, by, bw, bh) => { ctx.fillStyle = color; ctx.fillRect(bx * s, by * s, bw * s, bh * s); };
  box("#1a1f33", 0, 0, LEVEL.width, LEVEL.height);
  for (let ty = 0; ty < LEVEL.height; ty++) {
    for (let tx = 0; tx < LEVEL.width; tx++) {
      const t = tile(tx, ty);
      if (t === "Wall") { box("#6a7390", tx, ty, 1, 1); box("#848eae", tx, ty, 1, 0.18); }
      if (t === "Goal") { box("#e8eaf2", tx + 0.2, ty, 0.1, 1); box("#4cd98a", tx + 0.3, ty + 0.05, 0.6, 0.4); }
      if (t === "Coin") {
        ctx.fillStyle = "#ffd24a"; ctx.beginPath();
        ctx.arc((tx + 0.5) * s, (ty + 0.5) * s, 0.25 * s, 0, 7); ctx.fill();
      }
      if (t === "Spring") {
        box("#ffa53c", tx + 0.1, ty + 0.55, 0.8, 0.14); box("#c9ced9", tx + 0.25, ty + 0.69, 0.5, 0.08);
        box("#c9ced9", tx + 0.3, ty + 0.81, 0.4, 0.08); box("#6a7390", tx + 0.15, ty + 0.9, 0.7, 0.1);
      }
      if (t === "Spike") {
        ctx.fillStyle = "#e86a6a"; ctx.beginPath(); ctx.moveTo(tx * s, (ty + 1) * s);
        for (let i = 0; i < 3; i++) { ctx.lineTo((tx + (i + 0.5) / 3) * s, (ty + 0.4) * s); ctx.lineTo((tx + (i + 1) / 3) * s, (ty + 1) * s); }
        ctx.fill();
      }
    }
  }
  const creature = (color, cx, cy) => {
    box(color, cx, cy, BW, BH);
    box("#fff", cx + 0.12, cy + 0.18, 0.16, 0.2); box("#fff", cx + 0.42, cy + 0.18, 0.16, 0.2);
    box("#111", cx + 0.18, cy + 0.25, 0.08, 0.1); box("#111", cx + 0.48, cy + 0.25, 0.08, 0.1);
  };
  for (const e of enemies) creature("#c2569b", e.x, e.y);
  creature("#4aa8ff", x, y);
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = "#fff"; ctx.font = `${0.7 * s}px system-ui, sans-serif`;
  const at = LEVELS.length > 1 ? `   ${number + 1}/${LEVELS.length}` : "";
  ctx.fillText(`● ${banked + coins}   ✕ ${deaths}${at}`, 0.4 * s, 0.9 * s);
  if (won) { ctx.textAlign = "center"; ctx.font = `${2 * s}px system-ui, sans-serif`; ctx.fillText("★", canvas.width / 2, canvas.height / 2); ctx.textAlign = "left"; }
}
const names = { ArrowLeft: "left", KeyA: "left", ArrowRight: "right", KeyD: "right", ArrowUp: "jump", KeyW: "jump", Space: "jump" };
for (const [event, value] of [["keydown", true], ["keyup", false]]) {
  addEventListener(event, (e) => {
    if (names[e.code]) { keys[names[e.code]] = value; e.preventDefault(); }
    if (e.code === "KeyR" && value) reset();
  });
}
for (const button of document.querySelectorAll("button")) {
  const set = (value) => (e) => { e.preventDefault(); keys[button.dataset.key] = value; if (value && won) reset(); };
  button.addEventListener("pointerdown", set(true));
  for (const end of ["pointerup", "pointerleave", "pointercancel"]) button.addEventListener(end, set(false));
}
reset();
let last = performance.now(), pending = 0;
function frame(now) {
  pending += Math.min(now - last, 250); last = now;
  while (pending >= 1000 / RATE) { step(); advance(); pending -= 1000 / RATE; }
  draw();
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
