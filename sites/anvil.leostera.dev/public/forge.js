// The forge: Claude hammers a function on the anvil, and after each strike anvil checks it.
// The code and anvil's answer are HTML drawn into the canvas (HTML-in-canvas:
// `<canvas content="drawable">` and `drawElementImage`), so they stay real, styled text.
// Where a browser can't draw HTML they're drawn as plain text. Under reduced motion it's
// one still frame: the strike that finds the error.

const stage = document.querySelector('.forge');
if (stage) forge(stage);

function forge(stage) {
  const canvas = stage.querySelector('canvas');
  const ctx = canvas.getContext('2d');
  const billet = canvas.querySelector('.billet');
  const verdict = canvas.querySelector('.verdict');
  const html = typeof ctx.drawElementImage === 'function';
  if (!html) canvas.removeAttribute('content');
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Measured: anvil's median check after an edit, on the benchmark's TypeScript project.
  const took = stage.dataset.took;
  const files = stage.dataset.files;
  const rules = stage.dataset.rules;

  /** Agent slop, the rule of anvil's that finds it, and the code once it's fixed. */
  const EXAMPLES = [
    {
      file: 'src/users.js',
      slop: ['export async function getUser(id) {', '  try {', '    return await db.users.find(id);', '  } catch (e) {}', '}'],
      bad: 3,
      fixed: ['export async function getUser(id) {', '  return await db.users.find(id);', '}'],
      severity: 'error',
      rule: 'typescript/no-empty-catch',
      summary: 'No empty `catch`: handle the error, or let it propagate.',
    },
    {
      file: 'src/cart.js',
      slop: ['export function total(cart) {', '  console.log("cart", cart);', '  return sum(cart.map((i) => i.price));', '}'],
      bad: 1,
      fixed: ['export function total(cart) {', '  return sum(cart.map((i) => i.price));', '}'],
      severity: 'warning',
      rule: 'typescript/no-console',
      summary: "No `console.log` left in source: log through the project's logger.",
    },
    {
      file: 'src/rules.js',
      slop: ['export function isAdult(user) {', '  // Updated to check age, not role', '  return user.age >= 18;', '}'],
      bad: 1,
      fixed: ['export function isAdult(user) {', '  return user.age >= 18;', '}'],
      severity: 'warning',
      rule: 'typescript/comment-change-narration',
      summary: 'A comment says how the code is, not how it changed.',
    },
  ];

  // The scene, in its own units: an anvil, the slab of code on it, Claude with the hammer.
  const W = 760;
  const H = 400;
  const FLOOR = 382;
  const FACE = 290; // the top of the anvil's face
  const SLAB = { x: 162, y: 180, w: 336, h: 110 };
  const CONTACT = { x: SLAB.x + SLAB.w * 0.52, y: SLAB.y };
  const HANDLE = 230;
  const HEAD = { half: 30, thick: 34 };
  const HIT = rad(192);
  const RAISED = rad(256);
  const n = normal(HIT);
  const end = { x: CONTACT.x + HEAD.half * n.x, y: CONTACT.y + HEAD.half * n.y };
  const PIVOT = { x: end.x - HANDLE * Math.cos(HIT), y: end.y - HANDLE * Math.sin(HIT) };
  const CLAUDE = new Path2D('m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z');

  // One strike: raise, hold, swing, hit, recoil, settle. Three a piece of code, then it cools.
  const STRIKE = 1300;
  const IMPACT = 830;
  const COOL = 1500;
  const CYCLE = 3 * STRIKE + COOL;

  let view = { x0: 0, w: W, s: 1, dpr: 1 };
  let heat = 0;
  let squash = 0;
  let shake = 0;
  let flash = 0;
  let pop = 0;
  let sparks = [];
  let embers = [];
  let lastStrike = -1;
  let lastCycle = -1;
  let example = EXAMPLES[0];
  let fixed = false;
  let flagged = false;
  let shown = 'none';
  const sparkCanvas = document.createElement('canvas');
  const sparkCtx = sparkCanvas.getContext('2d');

  function rad(deg) {
    return (deg * Math.PI) / 180;
  }
  /** The hammer head's long axis at angle `a`: across the handle, pointing up at the strike. */
  function normal(a) {
    return { x: -Math.sin(a), y: Math.cos(a) };
  }
  const ease = {
    inOut: (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2),
    in: (t) => t * t * t,
    out: (t) => 1 - (1 - t) ** 3,
  };
  function lerp(a, b, t) {
    return a + (b - a) * t;
  }
  function phase(t, from, to) {
    return Math.min(1, Math.max(0, (t - from) / (to - from)));
  }

  /** The hammer's angle `t` ms into a strike. */
  function swing(t) {
    // the swing runs down from RAISED to HIT; the recoil and the rest are back up from it
    const rest = HIT + rad(5);
    if (t < 560) return lerp(rest, RAISED, ease.inOut(phase(t, 0, 560)));
    if (t < 700) return lerp(RAISED, RAISED + rad(7), ease.out(phase(t, 560, 700)));
    if (t < IMPACT) return lerp(RAISED + rad(7), HIT, ease.in(phase(t, 700, IMPACT)));
    if (t < 960) return lerp(HIT, HIT + rad(14), ease.out(phase(t, IMPACT, 960)));
    return lerp(HIT + rad(14), rest, ease.inOut(phase(t, 960, STRIKE)));
  }

  // --- the code and anvil's answer, as HTML ---

  const KEYWORDS = /^(export|async|function|return|await|try|catch|const|let|if|throw|new)$/;
  function line(text, bad) {
    const el = document.createElement('div');
    el.className = bad ? 'ln bad' : 'ln';
    for (const token of text.match(/\/\/.*|"[^"]*"|\w+|\s+|[^\w\s]/g) ?? []) {
      const span = document.createElement('span');
      if (token.startsWith('//')) span.className = 'c';
      else if (token.startsWith('"')) span.className = 's';
      else if (KEYWORDS.test(token)) span.className = 'k';
      else if (/^\d/.test(token)) span.className = 'n';
      span.textContent = token;
      el.append(span);
    }
    if (el.childNodes.length === 0) el.textContent = ' ';
    return el;
  }
  function setCode(ex, isFixed, isFlagged) {
    const lines = isFixed ? ex.fixed : ex.slop;
    billet.replaceChildren(...lines.map((text, i) => line(text, isFlagged && !isFixed && i === ex.bad)));
  }
  function setVerdict(ex, what) {
    const rows = [['p', '$ anvil check']];
    if (what === 'error') {
      rows.push([ex.severity === 'error' ? 'e' : 'w', `${ex.severity}[${ex.rule}]`, `: ${ex.summary}`]);
      rows.push(['d', `  --> ${ex.file}:${ex.bad + 1}`]);
      const errors = ex.severity === 'error' ? 1 : 0;
      rows.push(['f', `1 violation (${errors} error${errors === 1 ? '' : 's'}, ${1 - errors} warning${errors === 0 ? '' : 's'}) from ${rules} rules, in ${took}.`]);
    } else {
      rows.push(['ok', `No violations from ${rules} rules, in ${took} (${files} files).`]);
    }
    verdict.replaceChildren(
      ...rows.map(([kind, head, rest]) => {
        const el = document.createElement('div');
        el.className = `v-${kind}`;
        if (rest) {
          const b = document.createElement('b');
          b.textContent = head;
          el.append(b, rest);
        } else el.textContent = head;
        return el;
      }),
    );
  }

  // --- the story: a strike finds it, the next fixes it, the third shapes it ---

  function impact(strike) {
    const k = strike % 3;
    heat = Math.min(1, heat + (k === 0 ? 0.75 : 0.55));
    squash = 1;
    shake = 1;
    flash = 1;
    burst(k === 2 ? 110 : 190);
    if (k === 0) {
      flagged = true;
      shown = 'error';
    } else if (k === 1) {
      fixed = true;
      shown = 'ok';
    }
    if (k !== 2) pop = 1;
    setCode(example, fixed, flagged);
    setVerdict(example, shown);
  }
  function startCycle(cycle) {
    example = EXAMPLES[cycle % EXAMPLES.length];
    fixed = false;
    flagged = false;
    shown = 'none';
    setCode(example, false, false);
    setVerdict(example, 'none');
  }

  function burst(count) {
    for (let i = 0; i < count; i++) {
      const a = -Math.PI / 2 + (Math.random() - 0.5) * 3.1;
      const v = 160 + Math.random() ** 2 * 980;
      sparks.push({
        x: CONTACT.x + (Math.random() - 0.5) * 40,
        y: CONTACT.y - 2,
        vx: Math.cos(a) * v,
        vy: Math.sin(a) * v,
        life: 0.4 + Math.random() * 1.1,
        age: 0,
        w: 0.9 + Math.random() * 2,
        // steel's sparks burst again as they burn: a few of these split into stars
        splits: Math.random() < 0.28,
      });
    }
    for (let i = 0; i < 14; i++) {
      embers.push({
        x: SLAB.x + Math.random() * SLAB.w,
        y: SLAB.y + Math.random() * 20,
        vx: (Math.random() - 0.5) * 18,
        vy: -20 - Math.random() * 40,
        life: 1.4 + Math.random() * 1.6,
        age: 0,
      });
    }
  }

  function step(dt) {
    heat *= Math.exp(-dt / 1.9);
    squash *= Math.exp(-dt / 0.05);
    shake *= Math.exp(-dt / 0.07);
    flash *= Math.exp(-dt / 0.06);
    pop *= Math.exp(-dt / 0.09);
    const born = [];
    for (const p of sparks) {
      p.age += dt;
      if (p.splits && p.age > p.life * 0.4) {
        p.splits = false;
        for (let i = 0; i < 4; i++) {
          const a = Math.random() * Math.PI * 2;
          const v = 80 + Math.random() * 220;
          born.push({ x: p.x, y: p.y, vx: p.vx * 0.3 + Math.cos(a) * v, vy: p.vy * 0.3 + Math.sin(a) * v, life: 0.18 + Math.random() * 0.25, age: 0, w: p.w * 0.6, splits: false });
        }
      }
      p.vy += 1250 * dt;
      p.vx *= Math.exp(-dt * 0.9);
      const y = p.y + p.vy * dt;
      const x = p.x + p.vx * dt;
      const onSlab = x > SLAB.x && x < SLAB.x + SLAB.w && p.y <= SLAB.y && y > SLAB.y;
      const onFace = x > 170 && x < 500 && p.y <= FACE && y > FACE;
      if (p.vy > 0 && (onSlab || onFace || y > FLOOR)) {
        // a spark that lands skips once, and burns out where it lands
        p.vy *= -0.38;
        p.vx = p.vx * 0.8 + (Math.random() - 0.5) * 120;
        p.y = onSlab ? SLAB.y : onFace ? FACE : FLOOR;
        p.life = Math.min(p.life, p.age + 0.25);
      } else p.y = y;
      p.x = x;
    }
    sparks = sparks.filter((p) => p.age < p.life).concat(born);
    for (const e of embers) {
      e.age += dt;
      e.x += (e.vx + Math.sin(e.age * 3 + e.y) * 8) * dt;
      e.y += e.vy * dt;
    }
    embers = embers.filter((e) => e.age < e.life);
  }

  // --- drawing ---

  function resize() {
    const cw = stage.clientWidth;
    const narrow = cw < 620;
    const x0 = narrow ? 100 : 0;
    const w = narrow ? 560 : W;
    const s = cw / w;
    const dpr = Math.min(2, devicePixelRatio || 1);
    view = { x0, w, s, dpr };
    for (const c of [canvas, sparkCanvas]) {
      c.width = Math.round(cw * dpr);
      c.height = Math.round(H * s * dpr);
    }
  }

  function sceneTransform(c) {
    c.setTransform(view.s * view.dpr, 0, 0, view.s * view.dpr, -view.x0 * view.s * view.dpr, 0);
  }

  function hot(t) {
    // iron to cherry to orange to yellow, by heat
    const stops = [
      [0, [42, 36, 34]],
      [0.35, [120, 28, 10]],
      [0.7, [226, 88, 24]],
      [1, [255, 196, 92]],
    ];
    for (let i = 1; i < stops.length; i++) {
      if (t <= stops[i][0]) {
        const [a, ca] = stops[i - 1];
        const [b, cb] = stops[i];
        const u = (t - a) / (b - a);
        return ca.map((v, j) => Math.round(lerp(v, cb[j], u)));
      }
    }
    return stops.at(-1)[1];
  }
  const rgb = (c, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;

  function drawBackground() {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = '#0d0a09';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    sceneTransform(ctx);
    const glow = ctx.createRadialGradient(330, 300, 10, 330, 300, 460);
    glow.addColorStop(0, rgb([90, 34, 14], 0.55 + heat * 0.35));
    glow.addColorStop(0.45, 'rgba(40,18,10,0.35)');
    glow.addColorStop(1, 'rgba(13,10,9,0)');
    ctx.fillStyle = glow;
    ctx.fillRect(-200, -50, W + 400, H + 100);
    // the floor, and the anvil's shadow on it
    const floor = ctx.createRadialGradient(335, FLOOR, 10, 335, FLOOR, 420);
    floor.addColorStop(0, rgb([120, 50, 22], 0.35 + heat * 0.35));
    floor.addColorStop(1, 'rgba(20,12,9,0)');
    ctx.fillStyle = floor;
    ctx.fillRect(-200, FLOOR - 4, W + 400, H - FLOOR + 8);
    ctx.fillStyle = 'rgba(0,0,0,0.55)';
    ctx.beginPath();
    ctx.ellipse(335, FLOOR + 2, 200, 9, 0, 0, Math.PI * 2);
    ctx.fill();
  }

  function drawAnvil() {
    const p = new Path2D();
    p.moveTo(170, FACE);
    p.lineTo(500, FACE);
    p.lineTo(503, FACE + 4);
    p.lineTo(500, FACE + 22);
    p.quadraticCurveTo(430, FACE + 26, 408, FACE + 46);
    p.lineTo(402, FACE + 64);
    p.quadraticCurveTo(430, FACE + 74, 462, FACE + 82);
    p.lineTo(466, FLOOR);
    p.lineTo(204, FLOOR);
    p.lineTo(208, FACE + 82);
    p.quadraticCurveTo(240, FACE + 74, 266, FACE + 64);
    p.lineTo(262, FACE + 46);
    p.quadraticCurveTo(236, FACE + 30, 196, FACE + 30);
    p.quadraticCurveTo(110, FACE + 26, 58, FACE + 6);
    p.quadraticCurveTo(110, FACE - 1, 170, FACE);
    p.closePath();
    const body = ctx.createLinearGradient(0, FACE, 0, FLOOR);
    body.addColorStop(0, '#4a403c');
    body.addColorStop(0.08, '#2d2624');
    body.addColorStop(0.6, '#1a1513');
    body.addColorStop(1, '#0f0c0b');
    ctx.fillStyle = body;
    ctx.fill(p);
    // the face's edge, lit by the slab
    const rim = ctx.createLinearGradient(58, 0, 503, 0);
    const c = hot(0.35 + heat * 0.6);
    rim.addColorStop(0, 'rgba(255,150,80,0.05)');
    rim.addColorStop(0.45, rgb(c, 0.35 + heat * 0.5));
    rim.addColorStop(1, 'rgba(255,150,80,0.08)');
    ctx.strokeStyle = rim;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(60, FACE + 5);
    ctx.quadraticCurveTo(110, FACE - 1, 170, FACE);
    ctx.lineTo(500, FACE);
    ctx.stroke();
    // the face, polished by the work, and the slab's glow on it
    const face = ctx.createLinearGradient(0, FACE, 0, FACE + 22);
    face.addColorStop(0, 'rgba(255,235,220,0.14)');
    face.addColorStop(0.3, 'rgba(255,235,220,0.03)');
    face.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = face;
    ctx.fill(p);
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    const reflection = ctx.createRadialGradient(330, FACE + 2, 4, 330, FACE + 2, 170);
    reflection.addColorStop(0, rgb(hot(0.5 + heat * 0.5), 0.08 + heat * 0.22));
    reflection.addColorStop(1, 'rgba(255,120,40,0)');
    ctx.fillStyle = reflection;
    ctx.fill(p);
    ctx.restore();
    // a hardy hole
    ctx.fillStyle = 'rgba(0,0,0,0.6)';
    ctx.fillRect(462, FACE + 3, 10, 5);
  }

  function drawSlab() {
    const squashY = 1 - squash * 0.08;
    const squashX = 1 + squash * 0.035;
    ctx.save();
    ctx.translate(SLAB.x + SLAB.w / 2, SLAB.y + SLAB.h);
    ctx.scale(squashX, squashY);
    ctx.translate(-SLAB.w / 2, -SLAB.h);
    // the metal: its glow, then it
    const c = hot(0.2 + heat * 0.8);
    ctx.save();
    ctx.filter = `blur(${10 + heat * 14}px)`;
    ctx.fillStyle = rgb(hot(0.5 + heat * 0.5), 0.25 + heat * 0.55);
    ctx.fillRect(-6, -4, SLAB.w + 12, SLAB.h + 8);
    ctx.restore();
    const metal = ctx.createLinearGradient(0, 0, 0, SLAB.h);
    metal.addColorStop(0, rgb(c.map((v) => v * 0.55)));
    metal.addColorStop(1, rgb(c.map((v) => v * 0.3)));
    ctx.fillStyle = metal;
    ctx.beginPath();
    ctx.roundRect(0, 0, SLAB.w, SLAB.h, 7);
    ctx.fill();
    ctx.strokeStyle = rgb(hot(0.45 + heat * 0.55), 0.5 + heat * 0.4);
    ctx.lineWidth = 1.2;
    ctx.stroke();
    // the code on it
    if (html) {
      try {
        if (heat > 0.04) {
          ctx.save();
          ctx.globalCompositeOperation = 'lighter';
          ctx.globalAlpha = Math.min(1, heat * 1.1);
          ctx.filter = `blur(${3 + heat * 5}px)`;
          ctx.drawElementImage(billet, 0, 0, SLAB.w, SLAB.h);
          ctx.restore();
        }
        ctx.drawElementImage(billet, 0, 0, SLAB.w, SLAB.h);
      } catch {
        // no paint record yet: the next frame has one
      }
    } else {
      const lines = fixed ? example.fixed : example.slop;
      ctx.font = '12px ui-monospace, Menlo, monospace';
      ctx.textBaseline = 'top';
      lines.forEach((text, i) => {
        const bad = flagged && !fixed && i === example.bad;
        ctx.fillStyle = bad ? '#ff8a6b' : '#ffe6cc';
        ctx.fillText(text, 14, 10 + i * 18);
        if (bad) ctx.fillRect(14, 10 + i * 18 + 15, ctx.measureText(text).width, 1.2);
      });
    }
    ctx.restore();
  }

  function drawHammer(a) {
    const u = { x: Math.cos(a), y: Math.sin(a) };
    const nn = normal(a);
    const tip = { x: PIVOT.x + HANDLE * u.x, y: PIVOT.y + HANDLE * u.y };
    // the handle
    ctx.save();
    ctx.lineCap = 'round';
    ctx.strokeStyle = '#3a2416';
    ctx.lineWidth = 11;
    ctx.beginPath();
    ctx.moveTo(PIVOT.x - u.x * 26, PIVOT.y - u.y * 26);
    ctx.lineTo(tip.x, tip.y);
    ctx.stroke();
    ctx.strokeStyle = '#7a4b2a';
    ctx.lineWidth = 7;
    ctx.stroke();
    ctx.strokeStyle = 'rgba(255,200,150,0.25)';
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.restore();
    // the head: across the handle, its face down at the strike
    ctx.save();
    ctx.translate(tip.x, tip.y);
    ctx.rotate(Math.atan2(nn.y, nn.x));
    const steel = ctx.createLinearGradient(0, -HEAD.thick / 2, 0, HEAD.thick / 2);
    steel.addColorStop(0, '#6b625e');
    steel.addColorStop(0.35, '#3a3331');
    steel.addColorStop(1, '#171312');
    ctx.fillStyle = steel;
    ctx.beginPath();
    ctx.roundRect(-HEAD.half, -HEAD.thick / 2, HEAD.half * 2, HEAD.thick, 4);
    ctx.fill();
    // the striking face, hot from the work
    ctx.fillStyle = rgb(hot(0.3 + heat * 0.7), 0.5 + heat * 0.5);
    ctx.fillRect(-HEAD.half - 1, -HEAD.thick / 2 + 2, 4, HEAD.thick - 4);
    ctx.fillStyle = 'rgba(255,255,255,0.12)';
    ctx.fillRect(-HEAD.half + 4, -HEAD.thick / 2 + 3, HEAD.half * 2 - 8, 2);
    ctx.restore();
  }

  function drawClaude(a, t) {
    const lean = (a - HIT) * 0.32;
    const breathe = Math.sin(t / 420) * 0.04;
    const size = 74 * (1 + squash * 0.08 + breathe * 0.3);
    ctx.save();
    ctx.translate(PIVOT.x, PIVOT.y);
    ctx.rotate(lean + t / 2600);
    ctx.scale(size / 24, (size / 24) * (1 - squash * 0.1));
    ctx.translate(-12, -12);
    ctx.shadowColor = 'rgba(217,119,87,0.55)';
    ctx.shadowBlur = 18;
    ctx.fillStyle = '#d97757';
    ctx.fill(CLAUDE);
    ctx.restore();
  }

  function drawSparks() {
    sparkCtx.setTransform(1, 0, 0, 1, 0, 0);
    sparkCtx.clearRect(0, 0, sparkCanvas.width, sparkCanvas.height);
    sceneTransform(sparkCtx);
    sparkCtx.lineCap = 'round';
    for (const p of sparks) {
      const age = p.age / p.life;
      const c = age < 0.12 ? [255, 250, 230] : age < 0.4 ? [255, 214, 120] : age < 0.75 ? [255, 140, 50] : [210, 70, 26];
      sparkCtx.strokeStyle = rgb(c, 1 - age * age);
      sparkCtx.lineWidth = p.w * (1 - age * 0.5);
      sparkCtx.beginPath();
      sparkCtx.moveTo(p.x, p.y);
      sparkCtx.lineTo(p.x - p.vx * 0.03, p.y - p.vy * 0.03);
      sparkCtx.stroke();
    }
    for (const e of embers) {
      const age = e.age / e.life;
      const flicker = 0.6 + 0.4 * Math.sin(e.age * 23 + e.x);
      sparkCtx.fillStyle = rgb([255, 150, 60], (1 - age) * 0.8 * flicker);
      sparkCtx.beginPath();
      sparkCtx.arc(e.x, e.y, 1.3, 0, Math.PI * 2);
      sparkCtx.fill();
    }
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'lighter';
    ctx.filter = `blur(${7 * view.dpr}px)`;
    ctx.drawImage(sparkCanvas, 0, 0);
    ctx.filter = `blur(${2 * view.dpr}px)`;
    ctx.drawImage(sparkCanvas, 0, 0);
    ctx.filter = 'none';
    ctx.drawImage(sparkCanvas, 0, 0);
    ctx.restore();
  }

  function drawFlash() {
    if (flash < 0.02) return;
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    const g = ctx.createRadialGradient(CONTACT.x, CONTACT.y, 0, CONTACT.x, CONTACT.y, 190);
    g.addColorStop(0, `rgba(255,250,235,${flash})`);
    g.addColorStop(0.12, `rgba(255,220,150,${flash * 0.8})`);
    g.addColorStop(0.35, `rgba(255,140,50,${flash * 0.4})`);
    g.addColorStop(1, 'rgba(255,120,40,0)');
    ctx.fillStyle = g;
    ctx.fillRect(CONTACT.x - 200, CONTACT.y - 200, 400, 400);
    // the shock, a ring that runs out from the strike
    ctx.strokeStyle = `rgba(255,200,140,${flash * 0.6})`;
    ctx.lineWidth = 2 * flash;
    ctx.beginPath();
    ctx.ellipse(CONTACT.x, CONTACT.y, 20 + (1 - flash) * 120, 5 + (1 - flash) * 22, 0, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
  }

  function drawVerdict() {
    if (shown === 'none') return;
    const x = view.x0 + 18;
    const y = 18;
    const scale = 1 + pop * 0.06;
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(scale, scale);
    if (html) {
      try {
        // In the scene's units: an element's CSS pixels are the scene's.
        ctx.drawElementImage(verdict, 0, 0, verdict.offsetWidth, verdict.offsetHeight);
      } catch {
        // no paint record yet
      }
    } else {
      const rows = [...verdict.children].map((el) => [el.className, el.textContent]);
      ctx.font = '11px ui-monospace, Menlo, monospace';
      ctx.textBaseline = 'top';
      ctx.fillStyle = 'rgba(18,14,12,0.88)';
      ctx.beginPath();
      ctx.roundRect(0, 0, 486, 14 + rows.length * 16, 9);
      ctx.fill();
      const color = { 'v-p': '#9a8d85', 'v-e': '#ff6b4a', 'v-w': '#f0b050', 'v-d': '#9a8d85', 'v-f': '#d8cbc2', 'v-ok': '#9fd08a' };
      rows.forEach(([kind, text], i) => {
        ctx.fillStyle = color[kind] ?? '#d8cbc2';
        ctx.fillText(text.length > 60 ? `${text.slice(0, 59)}…` : text, 10, 8 + i * 16);
      });
    }
    ctx.restore();
  }

  function draw(t) {
    const local = t % CYCLE;
    const a = local < 3 * STRIKE ? swing(local % STRIKE) : HIT + rad(5) + Math.sin(t / 500) * rad(1.5);
    drawBackground();
    ctx.save();
    if (shake > 0.01) ctx.translate((Math.random() - 0.5) * 9 * shake, (Math.random() - 0.5) * 7 * shake);
    drawAnvil();
    drawSlab();
    drawHammer(a);
    drawClaude(a, t);
    drawFlash();
    ctx.restore();
    drawSparks();
    sceneTransform(ctx);
    drawVerdict();
  }

  function tick(t) {
    const cycle = Math.floor(t / CYCLE);
    const local = t % CYCLE;
    if (cycle !== lastCycle) {
      lastCycle = cycle;
      lastStrike = cycle * 3 - 1;
      startCycle(cycle);
    }
    if (local < 3 * STRIKE) {
      const strike = cycle * 3 + Math.floor(local / STRIKE);
      if (strike > lastStrike && local % STRIKE >= IMPACT) {
        lastStrike = strike;
        impact(strike);
      }
    }
  }

  resize();
  new ResizeObserver(() => {
    resize();
    if (still) drawStill();
  }).observe(stage);
  canvas.addEventListener('paint', () => {
    if (still) drawStill();
  });
  stage.classList.add('live');

  function drawStill() {
    draw(IMPACT + 20);
  }
  if (still) {
    startCycle(0);
    impact(0);
    step(0.11);
    drawStill();
    return;
  }

  let visible = true;
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
  }).observe(stage);
  let clock = 0;
  let last = performance.now();
  function frame(now) {
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    if (visible && !document.hidden) {
      clock += dt * 1000;
      tick(clock);
      step(dt);
      draw(clock);
    }
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
}
