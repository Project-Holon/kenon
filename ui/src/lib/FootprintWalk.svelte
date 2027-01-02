<script lang="ts">
  // The marks of a Pokemon: still, along a piece of its way, or behind it
  // while it goes round, at the field's 30 frames a second (8 frames a tile
  // walking, 4 running).
  import type { Marks } from "./footprints";

  let {
    marks,
    dots,
    ground,
    still = false,
    running = false,
    picture,
    frames,
    size,
  }: {
    marks: Marks;
    /// The print's 16 x 16 dots; null is the oval.
    dots: number[] | null;
    ground: "sand" | "snow" | "mud";
    /// Only the marks, which stay.
    still?: boolean;
    running?: boolean;
    picture: (frame: number) => string;
    /// How many it has: six, or eight.
    frames: number;
    /// Its walking sprite's width in pixels.
    size: number;
  } = $props();

  const TILE = 16;
  const SCALE = 6;
  const W = 5 * TILE;
  const H = 5 * TILE;
  const tiles = (way: [number, number][]) => way.map(([x, y]): [number, number] => [x * TILE, y * TILE]);
  /// Still: to the right, then up. Moving: round and round, begun half way
  /// along the top.
  const WAY = $derived(still ? tiles([[-1, 3.5], [3.5, 3.5], [3.5, -1]]) : tiles([[2.5, 1.5], [4, 1.5], [4, 4.5], [1, 4.5], [1, 1.5], [2.5, 1.5]]));
  const GROUND = { sand: ["#e3cd93", "#8f6f3a"], snow: ["#eef3fa", "#7d93b8"], mud: ["#a98a63", "#5d4428"] } as const;
  const OVAL = Array.from({ length: 256 }, (_, i) => {
    const [u, v] = [(i % 16) - 7.5, Math.floor(i / 16) - 7.5];
    return (u * u) / 10.5 + (v * v) / 25 < 1 ? 1 : 0;
  });

  let canvas = $state<HTMLCanvasElement | null>(null);

  interface At {
    x: number;
    y: number;
    /// The way it goes.
    dx: number;
    dy: number;
    /// Tiles behind it: a trail's waves are counted in them.
    tile: number;
    /// In the tile of a corner.
    bend: boolean;
  }
  /// The way with corners of a radius, a point every half unit.
  function way(r: number): At[] {
    const out: At[] = [];
    const line = (a: [number, number], b: [number, number]) => {
      const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      const [dx, dy] = [(b[0] - a[0]) / (len || 1), (b[1] - a[1]) / (len || 1)];
      for (let s = 0; s < len; s += 0.5) out.push({ x: a[0] + dx * s, y: a[1] + dy * s, dx, dy, tile: 0, bend: false });
    };
    let from = WAY[0];
    for (let i = 1; i < WAY.length; i++) {
      const [x, y] = WAY[i];
      const inward: [number, number] = [Math.sign(x - WAY[i - 1][0]), Math.sign(y - WAY[i - 1][1])];
      const next = WAY[i + 1];
      if (!next) {
        line(from, [x, y]);
        break;
      }
      const outward: [number, number] = [Math.sign(next[0] - x), Math.sign(next[1] - y)];
      const start: [number, number] = [x - inward[0] * r, y - inward[1] * r];
      line(from, start);
      const steps = Math.ceil((Math.PI / 2) * r * 2);
      for (let k = 0; k < steps; k++) {
        const a = (k / steps) * (Math.PI / 2);
        const [s, c] = [Math.sin(a), Math.cos(a)];
        out.push({
          x: start[0] + inward[0] * r * s + outward[0] * r * (1 - c),
          y: start[1] + inward[1] * r * s + outward[1] * r * (1 - c),
          dx: inward[0] * c + outward[0] * s,
          dy: inward[1] * c + outward[1] * s,
          tile: 0,
          bend: false,
        });
      }
      from = [x + outward[0] * r, y + outward[1] * r];
    }
    // A corner's tile is shorter along the curve, and holds the same waves.
    const around = TILE - 2 * r + (Math.PI / 2) * r;
    let tile = 0;
    for (const p of out) {
      p.bend = WAY.slice(1, -1).some(([x, y]) => Math.max(Math.abs(p.x - x), Math.abs(p.y - y)) < TILE / 2);
      p.tile = tile;
      tile += 0.5 / (p.bend ? around : TILE);
    }
    return out;
  }

  const images = $derived(
    Array.from({ length: Math.min(8, frames) }, (_, f) => {
      const img = new Image();
      img.src = picture(f);
      return img;
    }),
  );

  /// The print as a picture in the ground's colour, and its longer side.
  const stamp = $derived.by(() => {
    const on = dots ?? OVAL;
    const c = document.createElement("canvas");
    c.width = c.height = 16;
    const g = c.getContext("2d")!;
    g.fillStyle = GROUND[ground][1];
    let [l, r, t, b] = [16, -1, 16, -1];
    on.forEach((v, i) => {
      if (!v) return;
      const [x, y] = [i % 16, i >> 4];
      g.fillRect(x, y, 1, 1);
      [l, r, t, b] = [Math.min(l, x), Math.max(r, x), Math.min(t, y), Math.max(b, y)];
    });
    return { c, side: Math.max(r - l, b - t) + 1, x: (l + r + 1) / 2, y: (t + b + 1) / 2 };
  });

  $effect(() => {
    const g = canvas?.getContext("2d");
    if (!g) return;
    const m = marks;
    const trail = m.style === "slither" || m.style === "drag" || m.style === "roll";
    const shows = m.style !== "none" && m.ground.includes(ground);
    const path = way(0);
    const track = trail ? way(m.corner) : path;
    const speed = running ? 4 : 2;
    const last = path.length / 2 / speed;
    const on = images;
    const every = m.stride > 0 ? m.stride / speed : m.cadence;
    /// A point of the way; round and round it goes on.
    const on_way = (list: At[], i: number) => list[still ? Math.min(list.length - 1, i) : i % list.length];
    /// Landing n: its feet where they come down.
    function* feet(n: number) {
      const p = on_way(path, Math.round((n + 0.5) * every * speed * 2));
      for (const f of m.landings[n % m.landings.length] ?? []) {
        const [s, a] = [f.side + m.side, f.ahead + m.ahead];
        yield { x: p.x + p.dx * a - p.dy * s, y: p.y + p.dy * a + p.dx * s, turn: Math.atan2(p.dy, p.dx) + Math.PI / 2 + (f.turn * Math.PI) / 180 };
      }
    }
    // A mark goes after `stay`, over `fade` frames.
    const alpha = (age: number) => (age < 0 ? 0 : still || age <= m.stay ? 1 : m.fade ? Math.max(0, 1 - (age - m.stay) / m.fade) : 0) * (0.15 + 0.6 * (m.strength / 31));
    const began = performance.now();
    let raf = 0;
    const draw = (now: number) => {
      if (!still) raf = requestAnimationFrame(draw);
      const t = still ? last : Math.max(0, (now - began) / 1000) * 30;
      g.setTransform(SCALE, 0, 0, SCALE, 0, 0);
      g.imageSmoothingEnabled = false;
      g.fillStyle = GROUND[ground][0];
      g.fillRect(0, 0, W, H);
      g.fillStyle = g.strokeStyle = GROUND[ground][1];
      const landed = Math.floor(t / every - 0.5);
      const first = still ? 0 : Math.max(0, Math.floor((t - m.stay - m.fade) / every - 0.5));
      for (let n = first; shows && !trail && n <= landed; n++) {
        const a = alpha(t - (n + 0.5) * every);
        if (!a) continue;
        for (const d of feet(n)) {
          g.globalAlpha = a;
          g.save();
          g.translate(d.x, d.y);
          g.rotate(d.turn);
          if (m.style === "hop") {
            g.beginPath();
            g.ellipse(0, 0, m.size * 0.35, m.size / 2, 0, 0, 7);
            g.fill();
          } else {
            const k = m.size / stamp.side;
            g.drawImage(stamp.c, -stamp.x * k, -stamp.y * k, 16 * k, 16 * k);
          }
          g.restore();
        }
      }
      if (shows && trail) {
        g.lineCap = "butt";
        // (whole waves in a tile, or half a one)
        const waves = m.wavelength > 22 ? 0.5 : Math.round(16 / Math.max(4, m.wavelength));
        const rounds = Math.round(track[track.length - 1].tile);
        // (a round corner is shorter: the trail is measured along itself)
        const along = track.length / path.length;
        const ends = still ? track.length : Math.floor(t * speed * 2 * along);
        const from = still ? 0 : Math.max(0, ends - Math.ceil((m.stay + m.fade) * speed * 2 * along));
        let was: [number, number] | null = null;
        for (let i = from; i < ends; i++) {
          const p = on_way(track, i);
          const glide = p.bend ? 1 - m.corner / 8 : 1;
          const off = (m.style === "slither" ? m.wave * glide * Math.sin(2 * Math.PI * waves * (p.tile + Math.floor(i / track.length) * rounds)) : 0) + m.side;
          const at: [number, number] = [p.x + p.dx * m.ahead - p.dy * off, p.y + p.dy * m.ahead + p.dx * off];
          const a = alpha(t - i / 2 / speed / along);
          if (was && a) {
            // (it thins out towards its head)
            const thin = still ? 1 : Math.min(1, Math.sqrt((ends - i) / 12) + 0.2);
            const stroke = (w: number, k: number) => {
              g.globalAlpha = a * k;
              g.lineWidth = w * thin;
              g.beginPath();
              g.moveTo(...was!);
              g.lineTo(...at);
              g.stroke();
            };
            if (m.style === "roll") stroke(m.size, 0.55);
            stroke(m.style === "roll" ? m.size / 2 : m.size, 1);
          }
          was = at;
        }
      }
      g.globalAlpha = 1;
      if (still) return;
      const p = on_way(path, Math.floor(t * speed * 2));
      const leg = Math.floor(m.legs === "steps" && m.style === "steps" ? (t / every) * (!m.ownPattern && m.landings.length > 2 ? 2 / m.landings.length : 1) : t / 10) & 1;
      // Two frames each: up, down, left, and in sheets of eight right.
      const right = p.dx > 0;
      const facing = p.dx ? (right && frames >= 8 ? 6 : 4) : p.dy < 0 ? 0 : 2;
      const img = on[facing + leg];
      if (img?.complete && img.naturalWidth) {
        const w = size * 0.875;
        g.save();
        g.translate(p.x, p.y + 2);
        // (without its own, the left picture turned over)
        if (right && frames < 8) g.scale(-1, 1);
        g.drawImage(img, -w / 2, -w, w, w);
        g.restore();
      }
    };
    if (still) draw(0);
    else raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  });
</script>

<canvas bind:this={canvas} width={W * SCALE} height={H * SCALE} aria-label={still ? "Its marks" : `Its marks on ${ground}`}></canvas>

<style>
  canvas {
    width: 100%;
    image-rendering: pixelated;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
  }
</style>
