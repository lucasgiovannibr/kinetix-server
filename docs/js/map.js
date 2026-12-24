// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

// Draws an invented island as a game minimap behind the top of each page.
{
  const canvas = document.querySelector("canvas[data-seed]");
  const seed = Number(canvas.dataset.seed);
  const CELL = 5;
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const night = matchMedia("(prefers-color-scheme: dark)");
  const PAINT = {
    deep: [23, 90, 156], sea: [28, 99, 168], shoal: [58, 139, 199], sand: [240, 214, 140],
    grass: [86, 170, 72], meadow: [104, 186, 84], wood: [40, 118, 56], hill: [139, 112, 82],
    rock: [112, 96, 84], street: [170, 172, 170], wall: [214, 58, 32], floor: [198, 160, 112],
  };

  const hash = (x, y, salt = 0) => {
    let n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(seed + salt, 1274126177);
    n = Math.imul(n ^ (n >>> 13), 1103515245);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
  };
  const smooth = (x, y, salt) => {
    const [i, j] = [Math.floor(x), Math.floor(y)];
    const ease = (t) => t * t * (3 - 2 * t);
    const [u, v] = [ease(x - i), ease(y - j)];
    const row = (k) => hash(i, k, salt) * (1 - u) + hash(i + 1, k, salt) * u;
    return row(j) * (1 - v) + row(j + 1) * v;
  };
  const rough = (x, y, salt) =>
    smooth(x / 26, y / 26, salt) * 0.55 + smooth(x / 11, y / 11, salt + 1) * 0.3 + smooth(x / 4, y / 4, salt + 2) * 0.15;
  const mod = (a, b) => ((a % b) + b) % b;

  let land = [], width = 0, height = 0, walkers = [], still = null;
  const at = (x, y) => (x >= 0 && y >= 0 && x < width && y < height ? land[y * width + x] : "deep");
  const solid = new Set(["deep", "sea", "shoal", "wall", "rock"]);

  const shape = () => {
    const box = canvas.parentElement.getBoundingClientRect();
    width = Math.ceil(box.width / CELL);
    height = Math.ceil(box.height / CELL);
    const narrow = box.width < 900;
    const home = canvas.parentElement.classList.contains("home");
    const middle = narrow ? [width * 0.5, height - (home ? 32 : 10)] : [width * 0.745, height * 0.52];
    const reach = narrow ? [width * 0.56, home ? 40 : 26] : [width * 0.27, Math.max(height * 0.56, 44)];
    const town = [Math.round(middle[0]), Math.round(middle[1])];
    const size = Math.min(reach[0], reach[1]) * 0.62;

    const place = (x, y) => {
      const away = Math.hypot((x - middle[0]) / reach[0], (y - middle[1]) / reach[1]);
      const rise = 1.12 - away + (rough(x, y, 0) - 0.5) * 1.05;
      if (rise < 0.2) return hash(x, y, 9) > 0.93 ? "sea" : "deep";
      if (rise < 0.31) return "shoal";
      const [dx, dy] = [x - town[0], y - town[1]];
      // A block is in the town or out of it as a whole, so that no house is cut.
      const [i, j] = [Math.floor(dx / 11), Math.floor(dy / 9)];
      const far = Math.hypot((i * 11 + 6) / 1.3, j * 9 + 5);
      if (far < size * (0.72 + hash(i, j, 20) * 0.5) && rise > 0.4) {
        const [a, b] = [mod(dx, 11), mod(dy, 9)];
        if (a < 2 || b < 2) return "street";
        if (hash(i, j, 30) < 0.16) return hash(x, y, 33) > 0.35 ? "meadow" : "wood";
        // Each house has a size, a door and a wall inside of its own.
        const [right, bottom] = [10 - Math.floor(hash(i, j, 31) * 3), 8 - Math.floor(hash(i, j, 32) * 2)];
        if (a > right || b > bottom) return "meadow";
        const door = 3 + Math.floor(hash(i, j, 34) * 4);
        const outer = a === 2 || a === right || b === 2 || b === bottom;
        if (outer) return b === (hash(i, j, 35) > 0.5 ? 2 : bottom) && a === door ? "floor" : "wall";
        const split = 4 + Math.floor(hash(i, j, 36) * 3);
        return hash(i, j, 37) > 0.4 && a === split && b !== 4 ? "wall" : "floor";
      }
      if (rise < 0.4) return "sand";
      const road = Math.round((smooth(x / 14, 0, 40) - 0.5) * 14 * Math.min(1, Math.abs(dx) / 30));
      const path = Math.round((smooth(0, y / 12, 41) - 0.5) * 16 * Math.min(1, Math.abs(dy) / 30));
      if (dy === road || dy === road + 1 || dx === path || dx === path + 1) return "sand";
      const wet = rough(x + 300, y, 50);
      const high = rough(x, y + 300, 60);
      if (high > 0.68) return "rock";
      if (high > 0.62) return "hill";
      if (wet > 0.55) return hash(x, y, 8) > 0.12 ? "wood" : "grass";
      return hash(x, y, 7) > 0.8 ? "meadow" : "grass";
    };
    land = Array.from({ length: width * height }, (_, n) => place(n % width, Math.floor(n / width)));
    walkers = [];
    for (let n = 0; n < 4000 && walkers.length < 16; n++) {
      const [x, y] = [Math.floor(hash(n, 1, 70) * width), Math.floor(hash(n, 2, 70) * height)];
      if (!solid.has(at(x, y))) walkers.push({ x, y, way: n % 4 });
    }
    walkers.unshift({ x: town[0], y: town[1], way: 0, hero: true });
  };

  const paint = () => {
    canvas.width = width;
    canvas.height = height;
    canvas.style.width = `${width * CELL}px`;
    canvas.style.height = `${height * CELL}px`;
    const dim = night.matches ? [0.6, 0.68, 0.8] : [1, 1, 1];
    still = new ImageData(width, height);
    land.forEach((kind, n) => {
      PAINT[kind].forEach((value, c) => { still.data[n * 4 + c] = value * dim[c]; });
      still.data[n * 4 + 3] = 255;
    });
  };

  const show = () => {
    const pen = canvas.getContext("2d");
    pen.putImageData(still, 0, 0);
    for (const { x, y, hero } of walkers) {
      pen.fillStyle = hero ? "#fff" : "#ffe14d";
      if (hero) {
        pen.fillRect(x - 2, y, 5, 1);
        pen.fillRect(x, y - 2, 1, 5);
      } else pen.fillRect(x, y, 1, 1);
    }
  };

  const WAYS = [[1, 0], [0, 1], [-1, 0], [0, -1]];
  const step = () => {
    for (const it of walkers) {
      if (Math.random() < 0.15) it.way = Math.floor(Math.random() * 4);
      const [dx, dy] = WAYS[it.way];
      const next = at(it.x + dx, it.y + dy);
      if (solid.has(next) || (it.hero && next !== "street")) it.way = Math.floor(Math.random() * 4);
      else { it.x += dx; it.y += dy; }
    }
  };

  const draw = () => { shape(); paint(); show(); };
  new ResizeObserver(draw).observe(canvas.parentElement);
  night.addEventListener("change", () => { paint(); show(); });
  if (!calm) setInterval(() => { if (still && !document.hidden) { step(); show(); } }, 350);
}
