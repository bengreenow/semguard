// The forge, full screen and isometric: Claude hammers a bar of code on a photographed anvil,
// and after each strike semguard checks it. The scene is painted in 2D (a far layer at low
// resolution, so it's out of focus; a near one with the anvil and the hammer; a glow layer for
// the bloom), then one WebGL2 pass composites it with the live HTML (the code, laid on the
// bar's top face in the anvil's isometric projection, and the check's answer, both uploaded
// with `texElementSubImage2D`: HTML-in-canvas) and does the camera's work: heat haze, the
// shock of each strike, bloom, aberration, a filmic grade, grain and a vignette. When a strike
// fixes the code, the flagged line's own pixels burn away as embers. Where a browser can't draw
// HTML, the same textures are drawn as text; under reduced motion it's one still frame.

const stage = document.querySelector('.scene');
if (stage) forge(stage);

function forge(stage) {
  const canvas = stage.querySelector('canvas');
  const billet = canvas.querySelector('.billet');
  const verdict = canvas.querySelector('.verdict');
  const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, premultipliedAlpha: false });
  if (!gl) return;
  const html = typeof gl.texElementSubImage2D === 'function';
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Measured: semguard's median check after an edit, on the benchmark's TypeScript project.
  const took = stage.dataset.took;
  const files = stage.dataset.files;
  const rules = stage.dataset.rules;

  /** Agent slop, the rule of semguard's that finds it, and the code once it's fixed. */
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

  // ---------------------------------------------------------------------------------------
  // The world, in the anvil photograph's pixels, from the middle of its steel face. The face
  // is a parallelogram in the photograph's isometric projection: from its far-left corner,
  // U runs along its length and V across it, toward the camera.

  const ANVIL_AT = { x: -404.5, y: -158.5 }; // where the photograph's corner is
  const FACE = { x: -192.5, y: 28.5 };
  const U = { x: 269, y: -137 };
  const V = { x: 116, y: 80 };
  const FLOOR = 480;
  // The bar of code on the face: its size as HTML, its place on the face, and how thick.
  const SLAB = { w: 300, h: 124 };
  const LINE = { top: 16, height: 17, left: 16 };
  const BAR = { u0: 0.025, u1: 0.975, v0: 0.05, v1: 0.95, thick: 14 };
  const barQU = { x: U.x * (BAR.u1 - BAR.u0), y: U.y * (BAR.u1 - BAR.u0) };
  const barQV = { x: V.x * (BAR.v1 - BAR.v0), y: V.y * (BAR.v1 - BAR.v0) };
  const barO = { x: FACE.x + U.x * BAR.u0 + V.x * BAR.v0, y: FACE.y + U.y * BAR.u0 + V.y * BAR.v0 - BAR.thick };
  const CONTACT = { x: barO.x + barQU.x / 2 + barQV.x / 2, y: barO.y + barQU.y / 2 + barQV.y / 2 };
  /** A point on the bar's top face, from its HTML's pixels. */
  const onBar = (ex, ey) => ({
    x: barO.x + (barQU.x * ex) / SLAB.w + (barQV.x * ey) / SLAB.h,
    y: barO.y + (barQU.y * ex) / SLAB.w + (barQV.y * ey) / SLAB.h,
  });
  // The hammer photograph (half size): where it's held, and the middle of its striking face.
  const HAMMER = { scale: 0.78, grip: { x: 45, y: 88 }, face: { x: 525, y: 168 } };
  const HIT = rad(200);
  const RAISED = rad(272);
  // Its striking face, from the grip, in the hammer's own frame (flipped: face down at HIT).
  const reach = {
    x: (HAMMER.face.x - HAMMER.grip.x) * HAMMER.scale,
    y: -(HAMMER.face.y - HAMMER.grip.y) * HAMMER.scale,
  };
  const rotate = (p, a) => ({ x: p.x * Math.cos(a) - p.y * Math.sin(a), y: p.x * Math.sin(a) + p.y * Math.cos(a) });
  const atHit = rotate(reach, HIT);
  const PIVOT = { x: CONTACT.x - atHit.x, y: CONTACT.y - atHit.y };
  const CLAUDE = new Path2D('m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z');
  const FORGE = { x: -2700, y: -420, w: 380, h: 300 };
  const load = (src) => {
    const img = new Image();
    img.src = src;
    return img;
  };
  // Both photographs were generated with Leonardo's Lucid Origin on Workers AI, on chroma
  // green, then keyed to transparency.
  const anvilImg = load('/forge/anvil.webp');
  const hammerImg = load('/forge/hammer.webp');

  // One strike: raise, hold, swing, hit, recoil, settle. Three a piece of code, then it cools.
  const STRIKE = 1300;
  const IMPACT = 830;
  const COOL = 1700;
  const CYCLE = 3 * STRIKE + COOL;
  const INTRO = 2600;

  function rad(deg) {
    return (deg * Math.PI) / 180;
  }
  const ease = {
    inOut: (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2),
    in: (t) => t * t * t,
    out: (t) => 1 - (1 - t) ** 3,
  };
  const lerp = (a, b, t) => a + (b - a) * t;
  const phase = (t, from, to) => Math.min(1, Math.max(0, (t - from) / (to - from)));
  const rnd = (a, b) => a + Math.random() * (b - a);

  /** The hammer's angle `t` ms into a strike: down from RAISED to HIT, recoil back up. */
  function swing(t) {
    const rest = HIT + rad(6);
    if (t < 560) return lerp(rest, RAISED, ease.inOut(phase(t, 0, 560)));
    if (t < 700) return lerp(RAISED, RAISED + rad(7), ease.out(phase(t, 560, 700)));
    if (t < IMPACT) return lerp(RAISED + rad(7), HIT, ease.in(phase(t, 700, IMPACT)));
    if (t < 960) return lerp(HIT, HIT + rad(16), ease.out(phase(t, IMPACT, 960)));
    return lerp(HIT + rad(16), rest, ease.inOut(phase(t, 960, STRIKE)));
  }

  // A smooth flicker for the fire, from a few sines that never line up.
  const flicker = (t) =>
    0.78 + 0.1 * Math.sin(t / 97) + 0.07 * Math.sin(t / 41 + 1.3) + 0.05 * Math.sin(t / 23 + 4.1);

  // ---------------------------------------------------------------------------------------
  // The code and semguard's answer, as HTML (and as text, where HTML can't be drawn).

  const KEYWORDS = /^(export|async|function|return|await|try|catch|const|let|if|throw|new)$/;
  const tokens = (text) => text.match(/\/\/.*|"[^"]*"|\w+|\s+|[^\w\s]/g) ?? [];
  const kind = (token) =>
    token.startsWith('//') ? 'c' : token.startsWith('"') ? 's' : KEYWORDS.test(token) ? 'k' : /^\d/.test(token) ? 'n' : '';
  function line(text, bad) {
    const el = document.createElement('div');
    el.className = bad ? 'ln bad' : 'ln';
    for (const token of tokens(text)) {
      const span = document.createElement('span');
      span.className = kind(token);
      span.textContent = token;
      el.append(span);
    }
    if (el.childNodes.length === 0) el.textContent = ' ';
    return el;
  }
  function verdictRows(ex, what) {
    const rows = [['p', '$ semguard check']];
    if (what === 'error') {
      const errors = ex.severity === 'error' ? 1 : 0;
      rows.push([ex.severity === 'error' ? 'e' : 'w', `${ex.severity}[${ex.rule}]`, `: ${ex.summary}`]);
      rows.push(['d', `  --> ${ex.file}:${ex.bad + 1}`]);
      rows.push(['f', `1 violation (${errors} error${errors === 1 ? '' : 's'}, ${1 - errors} warning${errors === 0 ? '' : 's'}) from ${rules} rules, in ${took}.`]);
    } else if (what === 'ok') {
      rows.push(['ok', `No violations from ${rules} rules, in ${took} (${files} files).`]);
    }
    return rows;
  }

  const state = { example: EXAMPLES[0], fixed: false, flagged: false, shown: 'none' };
  function render() {
    const ex = state.example;
    const lines = state.fixed ? ex.fixed : ex.slop;
    const rows = verdictRows(ex, state.shown);
    if (html) {
      billet.replaceChildren(...lines.map((text, i) => line(text, state.flagged && !state.fixed && i === ex.bad)));
      verdict.replaceChildren(
        ...rows.map(([k, head, rest]) => {
          const el = document.createElement('div');
          el.className = `v-${k}`;
          if (rest) {
            const b = document.createElement('b');
            b.textContent = head;
            el.append(b, rest);
          } else el.textContent = head;
          return el;
        }),
      );
      canvas.requestPaint();
    } else {
      textures.billet.drawText(lines, state.flagged && !state.fixed ? ex.bad : -1);
      textures.verdict.drawRows(rows);
    }
  }

  // ---------------------------------------------------------------------------------------
  // WebGL: the program, and the textures it reads.

  const VS = `#version 300 es
in vec2 p;
void main() { gl_Position = vec4(p, 0.0, 1.0); }`;
  const FS = `#version 300 es
precision highp float;
uniform sampler2D uScene, uGlow, uBillet, uVerdict;
uniform vec2 uRes, uImpact, uBilletO, uBilletSize;
uniform mat2 uBilletInv;
uniform vec4 uVerdictRect, uHaze;
uniform float uHeat, uTime, uFade, uImpactT, uVerdictAlpha, uPop, uScale, uAberr;
out vec4 o;

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
vec3 aces(vec3 x) { return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0); }
float grain(vec2 p, float t) {
  uvec2 q = uvec2(p) + uvec2(uint(t * 60.0) * 1664525u);
  uint h = q.x * 1597334677u ^ q.y * 3812015801u;
  h = (h ^ (h >> 16u)) * 2246822519u;
  h ^= h >> 13u;
  return float(h & 65535u) / 65535.0;
}

void main() {
  vec2 px = vec2(gl_FragCoord.x, uRes.y - gl_FragCoord.y);
  vec2 d = vec2(0.0);

  // heat haze, rising off the slab
  vec2 hq = (px - uHaze.xy) / uHaze.zw;
  float haze = smoothstep(0.0, 0.22, hq.x) * smoothstep(1.0, 0.78, hq.x) * smoothstep(0.0, 0.45, hq.y) * smoothstep(1.08, 0.82, hq.y);
  vec2 hp = px / uScale;
  float n1 = noise(vec2(hp.x * 0.022, hp.y * 0.035 + uTime * 2.4));
  float n2 = noise(vec2(hp.x * 0.05 + 7.1, hp.y * 0.06 + uTime * 3.3));
  d += (vec2(n1, n2) - 0.5) * haze * (1.5 + 7.0 * uHeat) * uScale;

  // the shock of a strike: a ring that runs out from it, and fades
  vec2 r = px - uImpact;
  float dist = length(r);
  float radius = uImpactT * 900.0 * uScale;
  float ring = exp(-pow((dist - radius) / (26.0 * uScale), 2.0)) * exp(-uImpactT * 4.5);
  d += (r / max(dist, 1.0)) * ring * 16.0 * uScale;

  vec2 uv = (px + d) / uRes;
  vec2 dir = uv - 0.5;
  float ab = uAberr * (0.4 + length(dir));
  vec3 col = vec3(
    texture(uScene, uv + dir * ab).r,
    texture(uScene, uv).g,
    texture(uScene, uv - dir * ab).b);

  // the code on the bar's top face, in the anvil's isometric projection: live HTML, glowing
  // with the metal's heat
  vec2 bq = uBilletInv * (px + d * 0.5 - uBilletO);
  vec2 bc = clamp(bq, 0.0, 1.0);
  if (bq == bc) {
    vec4 t = texture(uBillet, bq);
    col = mix(col, t.rgb * (1.0 + uHeat * 1.3), t.a);
  }
  float outside = length(max(abs(bq - 0.5) - 0.5, 0.0) * uBilletSize) / uScale;
  vec4 bg = textureLod(uBillet, bc, 4.0);
  col += bg.rgb * bg.a * vec3(1.0, 0.55, 0.25) * uHeat * 0.6 * exp(-outside / 12.0);

  // bloom, from the glow layer's mips
  vec3 bloom = textureLod(uGlow, uv, 0.0).rgb * 0.22 + textureLod(uGlow, uv, 1.5).rgb * 0.3
             + textureLod(uGlow, uv, 3.0).rgb * 0.32 + textureLod(uGlow, uv, 4.5).rgb * 0.22;
  col += bloom;

  // the grade: filmic, warm in the light, cool in the dark
  col = aces(col);
  float lum = dot(col, vec3(0.2126, 0.7152, 0.0722));
  col = mix(col * vec3(0.82, 1.0, 1.08), col, smoothstep(0.0, 0.45, lum));
  col = mix(col, col * vec3(1.06, 1.0, 0.92), smoothstep(0.4, 1.0, lum));

  // the check's answer, crisp over the scene, glitching in as it lands
  vec2 vq = (px - uVerdictRect.xy) / uVerdictRect.zw;
  if (vq == clamp(vq, 0.0, 1.0) && uVerdictAlpha > 0.0) {
    float shift = uPop * 0.006;
    vec4 tg = texture(uVerdict, vq);
    vec3 tv = vec3(texture(uVerdict, vq + vec2(shift, 0.0)).r, tg.g, texture(uVerdict, vq - vec2(shift, 0.0)).b);
    col = mix(col, tv, tg.a * uVerdictAlpha);
  }

  vec2 vv = (px / uRes - 0.5) * vec2(1.0, 1.15);
  col *= 1.0 - dot(vv, vv) * 1.1;
  col += (grain(px, uTime) - 0.5) * 0.045;
  o = vec4(col * uFade, 1.0);
}`;

  function shader(type, source) {
    const s = gl.createShader(type);
    gl.shaderSource(s, source);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  }
  const program = gl.createProgram();
  gl.attachShader(program, shader(gl.VERTEX_SHADER, VS));
  gl.attachShader(program, shader(gl.FRAGMENT_SHADER, FS));
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
  const at = gl.getAttribLocation(program, 'p');
  gl.enableVertexAttribArray(at);
  gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
  const u = {};
  for (const name of ['uScene', 'uGlow', 'uBillet', 'uVerdict', 'uRes', 'uImpact', 'uBilletO', 'uBilletSize', 'uBilletInv', 'uVerdictRect', 'uHaze', 'uHeat', 'uTime', 'uFade', 'uImpactT', 'uVerdictAlpha', 'uPop', 'uScale', 'uAberr']) {
    u[name] = gl.getUniformLocation(program, name);
  }

  function texture(unit, mips) {
    const t = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, mips ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return { t, unit, mips, w: 0, h: 0 };
  }
  function upload(tex, source) {
    gl.activeTexture(gl.TEXTURE0 + tex.unit);
    gl.bindTexture(gl.TEXTURE_2D, tex.t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
    if (tex.mips) gl.generateMipmap(gl.TEXTURE_2D);
    tex.w = source.width;
    tex.h = source.height;
  }

  /** An element's texture: its live HTML, or text drawn like it where HTML can't be. */
  function elementTexture(unit, el, mips) {
    const tex = texture(unit, mips);
    const text = document.createElement('canvas');
    const c = text.getContext('2d');
    tex.css = { w: 0, h: 0 };
    tex.fromElement = () => {
      const ratio = devicePixelRatio || 1;
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      if (!w || !h) return;
      const pw = Math.round(w * ratio);
      const ph = Math.round(h * ratio);
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, tex.t);
      if (pw !== tex.w || ph !== tex.h) {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, pw, ph, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        tex.w = pw;
        tex.h = ph;
      }
      try {
        gl.texElementSubImage2D(gl.TEXTURE_2D, 0, 0, 0, el);
      } catch {
        return; // no paint record yet: the next paint has one
      }
      if (mips) gl.generateMipmap(gl.TEXTURE_2D);
      tex.css = { w, h };
    };
    const ratio = Math.min(2, devicePixelRatio || 1);
    const COLORS = { k: '#ffab66', s: '#ffd68a', c: '#d7ab8f', n: '#ffcf8a', '': '#ffe6cc' };
    tex.drawText = (lines, bad) => {
      text.width = Math.round(SLAB.w * ratio);
      text.height = Math.round(SLAB.h * ratio);
      c.scale(ratio, ratio);
      c.font = '12px ui-monospace, Menlo, monospace';
      c.textBaseline = 'top';
      lines.forEach((l, i) => {
        let x = LINE.left;
        const y = LINE.top + i * LINE.height + 3;
        if (i === bad) {
          c.fillStyle = 'rgba(255,60,30,0.18)';
          c.fillRect(LINE.left, y - 3, SLAB.w - 2 * LINE.left, LINE.height);
        }
        for (const token of tokens(l)) {
          c.fillStyle = COLORS[kind(token)];
          c.fillText(token, x, y);
          x += c.measureText(token).width;
        }
        if (i === bad) {
          c.fillStyle = '#ff5a3c';
          c.fillRect(LINE.left, y + 14, x - LINE.left, 1.5);
        }
      });
      upload(tex, text);
      tex.css = { w: SLAB.w, h: SLAB.h };
    };
    tex.drawRows = (rows) => {
      const width = 486;
      const height = 18 + rows.length * 16;
      text.width = Math.round(width * ratio);
      text.height = Math.round(height * ratio);
      c.scale(ratio, ratio);
      c.fillStyle = 'rgba(18,14,12,0.9)';
      c.beginPath();
      c.roundRect(0.5, 0.5, width - 1, height - 1, 10);
      c.fill();
      c.strokeStyle = 'rgba(255,190,150,0.16)';
      c.stroke();
      c.font = '11px ui-monospace, Menlo, monospace';
      c.textBaseline = 'top';
      const ink = { p: '#9a8d85', d: '#9a8d85', e: '#ff6b4a', w: '#f0b050', f: '#d8cbc2', ok: '#9fd08a' };
      rows.forEach(([k, head, rest], i) => {
        c.fillStyle = ink[k];
        c.fillText(head, 12, 10 + i * 16);
        if (rest) {
          c.fillStyle = '#d8cbc2';
          const tail = rest.length > 52 ? `${rest.slice(0, 51)}…` : rest;
          c.fillText(tail, 12 + c.measureText(head).width, 10 + i * 16);
        }
      });
      upload(tex, text);
      tex.css = { w: width, h: height };
    };
    return tex;
  }

  const textures = {
    scene: texture(0, false),
    glow: texture(1, true),
    billet: elementTexture(2, billet, true),
    verdict: elementTexture(3, verdict, false),
  };
  gl.uniform1i(u.uScene, 0);
  gl.uniform1i(u.uGlow, 1);
  gl.uniform1i(u.uBillet, 2);
  gl.uniform1i(u.uVerdict, 3);
  if (html) {
    canvas.addEventListener('paint', (event) => {
      const changed = event.changedElements ?? [billet, verdict];
      if ([...changed].some((el) => el === billet || billet.contains(el))) textures.billet.fromElement();
      if ([...changed].some((el) => el === verdict || verdict.contains(el))) textures.verdict.fromElement();
      if (still) frame(performance.now());
    });
  }

  /** The flagged line's own pixels, read back from the code's texture: what burns away. */
  function linePixels(index) {
    const tex = textures.billet;
    if (!tex.w || !tex.css.w) return [];
    const ratio = tex.w / tex.css.w;
    const x = Math.round(LINE.left * ratio);
    const y = Math.round((LINE.top + index * LINE.height) * ratio);
    const w = Math.round((SLAB.w - 2 * LINE.left) * ratio);
    const h = Math.round(LINE.height * ratio);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex.t, 0);
    const px = new Uint8Array(w * h * 4);
    gl.readPixels(x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(fb);
    const out = [];
    const step = Math.max(1, Math.round(ratio * 1.3));
    for (let j = 0; j < h; j += step) {
      for (let i = 0; i < w; i += step) {
        const k = (j * w + i) * 4;
        const lit = px[k] + px[k + 1] + px[k + 2];
        if (px[k + 3] > 90 && lit > 220) {
          out.push({ ...onBar((x + i) / ratio, (y + j) / ratio), r: px[k], g: px[k + 1], b: px[k + 2] });
        }
      }
    }
    return out;
  }

  // ---------------------------------------------------------------------------------------
  // The 2D layers: far (low resolution: out of focus), near, and glow (for the bloom).

  const near = document.createElement('canvas');
  const far = document.createElement('canvas');
  const glow = document.createElement('canvas');
  const nctx = near.getContext('2d');
  const fctx = far.getContext('2d');
  const gctx = glow.getContext('2d');
  const FAR = 3;
  const GLOW = 4;

  // A soft puff, for smoke and for out-of-focus embers.
  const puff = document.createElement('canvas');
  puff.width = puff.height = 128;
  {
    const c = puff.getContext('2d');
    const g = c.createRadialGradient(64, 64, 0, 64, 64, 64);
    g.addColorStop(0, 'rgba(255,255,255,1)');
    g.addColorStop(0.4, 'rgba(255,255,255,0.45)');
    g.addColorStop(1, 'rgba(255,255,255,0)');
    c.fillStyle = g;
    c.fillRect(0, 0, 128, 128);
  }

  const flames = Array.from({ length: 34 }, () => newFlame(true));
  function newFlame(anywhere) {
    return {
      x: FORGE.x + rnd(0.15, 0.85) * FORGE.w,
      y: FORGE.y + FORGE.h - (anywhere ? rnd(0, FORGE.h * 0.8) : rnd(0, 20)),
      r: rnd(30, 70),
      v: rnd(60, 140),
      age: anywhere ? rnd(0, 1) : 0,
      life: rnd(0.8, 1.6),
    };
  }
  const smoke = Array.from({ length: 16 }, () => ({
    x: rnd(-1600, 1400),
    y: rnd(-700, 0),
    r: rnd(180, 420),
    v: rnd(8, 22),
    a: rnd(0.015, 0.04),
  }));
  const bokeh = Array.from({ length: 14 }, () => ({
    x: rnd(-1400, 1400),
    y: rnd(-600, 120),
    r: rnd(10, 34),
    v: rnd(10, 30),
    a: rnd(0.15, 0.4),
    p: rnd(0, 6),
  }));

  // ---------------------------------------------------------------------------------------
  // The camera, and where the world is on the screen.

  const view = { css: { w: 1, h: 1 }, R: 1, s: 1, O: { x: 0, y: 0 }, verdict: { x: 0, y: 0, s: 1 } };
  const cam = { zoom: 1, x: 0, y: 0, px: 0, py: 0 };

  function resize() {
    const w = stage.clientWidth;
    const h = stage.clientHeight;
    const R = Math.min(devicePixelRatio || 1, w * h > 1.6e6 ? 1.25 : 1.75);
    view.css = { w, h };
    view.R = R;
    // The scene spans the anvil's photograph to Claude (x -405 to 420; 475 with its glow) and the raised hammer
    // to the anvil's foot (y -370 to 515).
    const portrait = w / h < 0.95;
    if (portrait) {
      view.s = Math.min((h * 0.5) / 885, (w * 0.96) / 880);
      view.O = { x: w * 0.5 - 25 * view.s, y: h * 0.07 + 370 * view.s };
      view.verdict = { x: 16, y: Math.max(12, h * 0.025), s: Math.min(1, (w - 32) / 486) };
    } else {
      view.s = Math.min((h * 0.94) / 885, (w * 0.52) / 825);
      view.O = { x: w * 0.68, y: h * 0.03 + 370 * view.s };
      const vs = Math.min(1.3, Math.max(0.9, view.s * 1.2));
      view.verdict = { x: Math.max(24, w * 0.05), y: Math.max(24, h * 0.07), s: vs };
    }
    canvas.width = Math.round(w * R);
    canvas.height = Math.round(h * R);
    near.width = canvas.width;
    near.height = canvas.height;
    far.width = Math.ceil(canvas.width / FAR);
    far.height = Math.ceil(canvas.height / FAR);
    glow.width = Math.ceil(canvas.width / GLOW);
    glow.height = Math.ceil(canvas.height / GLOW);
    gl.viewport(0, 0, canvas.width, canvas.height);
  }

  /** Puts `c` in world units at depth `depth` (1 is the anvil's), for a buffer `div` times smaller. */
  function place(c, div, depth) {
    const { w, h } = view.css;
    const zoom = 1 + (cam.zoom - 1) * depth;
    const k = (view.s * zoom * view.R) / div;
    const cx = w / 2 + (view.O.x - w / 2) * zoom + (cam.x + cam.px) * depth;
    const cy = h / 2 + (view.O.y - h / 2) * zoom + (cam.y + cam.py) * depth;
    c.setTransform(k, 0, 0, k, (cx * view.R) / div, (cy * view.R) / div);
  }
  /** Where a world point at the anvil's depth is, in device pixels. */
  function onScreen(x, y) {
    const { w, h } = view.css;
    const cx = w / 2 + (view.O.x - w / 2) * cam.zoom + cam.x + cam.px;
    const cy = h / 2 + (view.O.y - h / 2) * cam.zoom + cam.y + cam.py;
    const k = view.s * cam.zoom;
    return { x: (cx + x * k) * view.R, y: (cy + y * k) * view.R };
  }

  // ---------------------------------------------------------------------------------------
  // The story, and what moves.

  let heat = 0.25;
  let squash = 0;
  let shake = 0;
  let flash = 0;
  let pop = 0;
  let punch = 0;
  let impactAt = -1e9;
  let verdictAlpha = 0;
  let sparks = [];
  let embers = [];
  let ash = [];
  let lastStrike = -1;
  let lastCycle = -1;

  function startCycle(cycle) {
    state.example = EXAMPLES[cycle % EXAMPLES.length];
    state.fixed = false;
    state.flagged = false;
    state.shown = 'none';
    render();
  }

  function impact(strike, now) {
    const k = strike % 3;
    heat = Math.min(1, heat + (k === 0 ? 0.7 : 0.55));
    squash = 1;
    shake = 1;
    flash = 1;
    punch = 1;
    impactAt = now;
    burst(k === 2 ? 140 : 240);
    if (k === 0) {
      state.flagged = true;
      state.shown = 'error';
      pop = 1;
    } else if (k === 1) {
      // the slop burns off the slab, in its own pixels
      for (const p of linePixels(state.example.bad)) {
        ash.push({ ...p, vx: rnd(-20, 20), vy: rnd(-30, -5), age: 0, life: rnd(0.9, 2.2), delay: ((p.x - barO.x) / barQU.x) * 0.35 });
      }
      state.fixed = true;
      state.shown = 'ok';
      pop = 1;
    }
    render();
  }

  /** How high the anvil's face is at `x`, on screen (its top edge there), if it's there. */
  function faceY(x) {
    const left = FACE.x;
    const right = FACE.x + U.x + V.x;
    if (x < left || x > right) return null;
    // the face's near edges, from its left corner to its front one, then to its right one
    const front = { x: FACE.x + V.x, y: FACE.y + V.y };
    if (x <= front.x) return FACE.y + ((x - left) / (front.x - left)) * (front.y - FACE.y) - 4;
    const r = { x: FACE.x + U.x + V.x, y: FACE.y + U.y + V.y };
    return front.y + ((x - front.x) / (r.x - front.x)) * (r.y - front.y) - 4;
  }

  function burst(count) {
    for (let i = 0; i < count; i++) {
      const a = -Math.PI / 2 + (Math.random() - 0.5) * 3.1;
      const v = 180 + Math.random() ** 2 * 1150;
      sparks.push({ x: CONTACT.x + rnd(-20, 20), y: CONTACT.y - 2, vx: Math.cos(a) * v, vy: Math.sin(a) * v, life: rnd(0.4, 1.6), age: 0, w: rnd(0.9, 2.6), splits: Math.random() < 0.3 });
    }
    for (let i = 0; i < 18; i++) {
      embers.push({ ...onBar(Math.random() * SLAB.w, Math.random() * SLAB.h), vx: rnd(-10, 10), vy: rnd(-70, -25), life: rnd(1.6, 3.4), age: 0 });
    }
  }

  function step(dt, t) {
    heat = Math.max(0.18, heat * Math.exp(-dt / 2.2));
    squash *= Math.exp(-dt / 0.05);
    shake *= Math.exp(-dt / 0.08);
    flash *= Math.exp(-dt / 0.07);
    pop *= Math.exp(-dt / 0.12);
    punch *= Math.exp(-dt / 0.18);
    verdictAlpha += ((state.shown === 'none' ? 0 : 1) - verdictAlpha) * Math.min(1, dt * 9);
    const born = [];
    for (const p of sparks) {
      p.age += dt;
      if (p.splits && p.age > p.life * 0.4) {
        p.splits = false;
        for (let i = 0; i < 5; i++) {
          const a = Math.random() * Math.PI * 2;
          const v = rnd(90, 320);
          born.push({ x: p.x, y: p.y, vx: p.vx * 0.3 + Math.cos(a) * v, vy: p.vy * 0.3 + Math.sin(a) * v, life: rnd(0.15, 0.4), age: 0, w: p.w * 0.6, splits: false });
        }
      }
      p.vy += 1300 * dt;
      p.vx *= Math.exp(-dt * 0.8);
      const x = p.x + p.vx * dt;
      const y = p.y + p.vy * dt;
      const top = faceY(x);
      const onFace = top !== null && p.y <= top && y > top;
      if (p.vy > 0 && (onFace || y > FLOOR)) {
        p.vy *= -0.36;
        p.vx = p.vx * 0.8 + rnd(-60, 60);
        p.y = onFace ? top : FLOOR;
        p.life = Math.min(p.life, p.age + (y > FLOOR ? 0.6 : 0.25));
      } else p.y = y;
      p.x = x;
    }
    sparks = sparks.filter((p) => p.age < p.life).concat(born);
    for (const e of embers) {
      e.age += dt;
      e.x += (e.vx + Math.sin(e.age * 3 + e.y * 0.05) * 10) * dt;
      e.y += e.vy * dt;
    }
    embers = embers.filter((e) => e.age < e.life);
    for (const a of ash) {
      a.age += dt;
      if (a.age < a.delay) continue;
      const age = a.age - a.delay;
      a.vy -= 60 * dt;
      a.vx += Math.sin(a.y * 0.08 + t * 0.002) * 40 * dt;
      a.x += a.vx * dt;
      a.y += a.vy * dt * (0.5 + age);
    }
    ash = ash.filter((a) => a.age < a.delay + a.life);
    for (const f of flames) {
      f.age += dt / f.life;
      f.y -= f.v * dt;
      if (f.age > 1) Object.assign(f, newFlame(false));
    }
    for (const s of smoke) {
      s.x += s.v * dt;
      s.y -= s.v * 0.35 * dt;
      if (s.x > 1700) Object.assign(s, { x: -1700, y: rnd(-700, 0) });
    }
    for (const b of bokeh) {
      b.y -= b.v * dt;
      b.x += Math.sin(t / 1700 + b.p) * 6 * dt;
      if (b.y < -800) Object.assign(b, { y: 200, x: rnd(-1400, 1400) });
    }
  }

  // ---------------------------------------------------------------------------------------
  // Drawing.

  function hot(t) {
    const stops = [
      [0, [42, 36, 34]],
      [0.35, [120, 28, 10]],
      [0.7, [226, 88, 24]],
      [1, [255, 200, 100]],
    ];
    for (let i = 1; i < stops.length; i++) {
      if (t <= stops[i][0]) {
        const [a, ca] = stops[i - 1];
        const [b, cb] = stops[i];
        const v = (t - a) / (b - a);
        return ca.map((x, j) => Math.round(lerp(x, cb[j], v)));
      }
    }
    return stops.at(-1)[1];
  }
  const rgb = (c, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;

  function drawFar(t, fire) {
    const c = fctx;
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.fillStyle = '#060808';
    c.fillRect(0, 0, far.width, far.height);
    place(c, FAR, 0.4);
    // the light on the wall: the forge's, flickering, and the slab's
    c.globalCompositeOperation = 'lighter';
    const fx = FORGE.x + FORGE.w / 2;
    const fy = FORGE.y + FORGE.h / 2;
    let g = c.createRadialGradient(fx, fy, 20, fx, fy, 1100);
    g.addColorStop(0, `rgba(255,120,40,${0.22 * fire})`);
    g.addColorStop(0.35, `rgba(120,40,14,${0.1 * fire})`);
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.fillStyle = g;
    c.fillRect(-2400, -1200, 4800, 1500);
    g = c.createRadialGradient(0, 60, 10, 0, 60, 900);
    g.addColorStop(0, rgb(hot(0.6 + heat * 0.4), 0.1 + heat * 0.16));
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.fillStyle = g;
    c.fillRect(-1200, -1200, 2400, 1500);
    c.globalCompositeOperation = 'source-over';
    // the forge's mouth, and its fire
    const mouth = new Path2D();
    mouth.moveTo(FORGE.x, FORGE.y + FORGE.h);
    mouth.lineTo(FORGE.x, FORGE.y + FORGE.h * 0.45);
    mouth.quadraticCurveTo(FORGE.x + FORGE.w / 2, FORGE.y - FORGE.h * 0.35, FORGE.x + FORGE.w, FORGE.y + FORGE.h * 0.45);
    mouth.lineTo(FORGE.x + FORGE.w, FORGE.y + FORGE.h);
    mouth.closePath();
    c.fillStyle = '#1a0a04';
    c.fill(mouth);
    c.save();
    c.clip(mouth);
    g = c.createLinearGradient(0, FORGE.y + FORGE.h, 0, FORGE.y);
    g.addColorStop(0, `rgba(255,210,120,${fire})`);
    g.addColorStop(0.5, `rgba(240,100,30,${0.85 * fire})`);
    g.addColorStop(1, 'rgba(90,20,8,0.9)');
    c.fillStyle = g;
    c.fillRect(FORGE.x, FORGE.y - 100, FORGE.w, FORGE.h + 100);
    c.globalCompositeOperation = 'lighter';
    for (const f of flames) {
      const a = Math.sin(f.age * Math.PI) * 0.55 * fire;
      c.globalAlpha = a;
      c.drawImage(puff, f.x - f.r, f.y - f.r, f.r * 2, f.r * 2.4);
    }
    c.globalAlpha = 1;
    c.restore();
    c.strokeStyle = `rgba(255,150,70,${0.5 * fire})`;
    c.lineWidth = 6;
    c.stroke(mouth);
    // light through the smoke: the forge's warm shafts, and a cool one from a window
    c.globalCompositeOperation = 'lighter';
    for (let i = 0; i < 4; i++) {
      const spread = 0.12 + i * 0.09 + Math.sin(t / 3000 + i) * 0.02;
      const len = 1900;
      const a0 = -0.18 + spread;
      g = c.createLinearGradient(fx, fy, fx + Math.cos(a0) * len, fy + Math.sin(a0) * len);
      g.addColorStop(0, `rgba(255,140,60,${0.05 * fire})`);
      g.addColorStop(1, 'rgba(255,140,60,0)');
      c.fillStyle = g;
      c.beginPath();
      c.moveTo(fx, fy - 30);
      c.lineTo(fx + Math.cos(a0 - 0.05) * len, fy + Math.sin(a0 - 0.05) * len);
      c.lineTo(fx + Math.cos(a0 + 0.05) * len, fy + Math.sin(a0 + 0.05) * len);
      c.closePath();
      c.fill();
    }
    const wx = 1500;
    const wy = -1100;
    for (let i = 0; i < 3; i++) {
      const a0 = 2.2 + i * 0.07 + Math.sin(t / 5000 + i * 2) * 0.015;
      const len = 2600;
      g = c.createLinearGradient(wx, wy, wx + Math.cos(a0) * len, wy + Math.sin(a0) * len);
      g.addColorStop(0, 'rgba(120,170,200,0.06)');
      g.addColorStop(1, 'rgba(120,170,200,0)');
      c.fillStyle = g;
      c.beginPath();
      c.moveTo(wx, wy);
      c.lineTo(wx + Math.cos(a0 - 0.035) * len, wy + Math.sin(a0 - 0.035) * len);
      c.lineTo(wx + Math.cos(a0 + 0.035) * len, wy + Math.sin(a0 + 0.035) * len);
      c.closePath();
      c.fill();
    }
    for (const s of smoke) {
      c.globalAlpha = s.a;
      c.drawImage(puff, s.x - s.r, s.y - s.r, s.r * 2, s.r * 1.4);
    }
    c.globalAlpha = 1;
    c.globalCompositeOperation = 'source-over';
  }

  // The anvil's light: the photograph, lit again each frame by the bar's heat and the forge.
  const lit = document.createElement('canvas');
  const lctx = lit.getContext('2d');

  function lightAnvil(fire) {
    if (!anvilImg.complete || !anvilImg.naturalWidth) return false;
    if (lit.width !== anvilImg.naturalWidth) {
      lit.width = anvilImg.naturalWidth;
      lit.height = anvilImg.naturalHeight;
    }
    const c = lctx;
    c.globalCompositeOperation = 'source-over';
    c.clearRect(0, 0, lit.width, lit.height);
    // the light, then times the iron's own colour, then cut to its shape
    c.fillStyle = '#000';
    c.fillRect(0, 0, lit.width, lit.height);
    c.globalCompositeOperation = 'lighter';
    const cx = CONTACT.x - ANVIL_AT.x;
    const cy = CONTACT.y - ANVIL_AT.y;
    let g = c.createRadialGradient(cx, cy, 10, cx, cy, 420);
    g.addColorStop(0, rgb(hot(0.6 + heat * 0.4), 0.3 + heat * 0.55));
    g.addColorStop(0.45, rgb(hot(0.5 + heat * 0.3), 0.08 + heat * 0.15));
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.fillStyle = g;
    c.fillRect(0, 0, lit.width, lit.height);
    g = c.createLinearGradient(0, 0, lit.width * 0.6, 0);
    g.addColorStop(0, `rgba(255,120,50,${0.5 * fire})`);
    g.addColorStop(1, 'rgba(255,120,50,0)');
    c.fillStyle = g;
    c.fillRect(0, 0, lit.width, lit.height);
    c.globalCompositeOperation = 'multiply';
    c.drawImage(anvilImg, 0, 0);
    c.globalCompositeOperation = 'destination-in';
    c.drawImage(anvilImg, 0, 0);
    c.globalCompositeOperation = 'source-over';
    return true;
  }

  /** The bar of code's corners: far-left, far-right, near-right, near-left; squashed by a strike. */
  function bar() {
    const k = 1 - squash * 0.05;
    const cx = CONTACT.x;
    const cy = CONTACT.y;
    const at = (p) => ({ x: cx + (p.x - cx) * k, y: cy + (p.y - cy) * k });
    const a = at(barO);
    const b = at({ x: barO.x + barQU.x, y: barO.y + barQU.y });
    const c = at({ x: barO.x + barQU.x + barQV.x, y: barO.y + barQU.y + barQV.y });
    const d = at({ x: barO.x + barQV.x, y: barO.y + barQV.y });
    return { a, b, c, d, thick: BAR.thick * (1 - squash * 0.4) };
  }

  function drawNear(t, a, fire) {
    const c = nctx;
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.clearRect(0, 0, near.width, near.height);
    c.drawImage(far, 0, 0, near.width, near.height);
    place(c, 1, 1);
    if (shake > 0.01) c.translate(rnd(-1, 1) * 8 * shake, rnd(-1, 1) * 6 * shake);
    // the floor: stone tiles, in the same projection, in a pool of the bar's light
    c.save();
    c.translate(0, FLOOR);
    let g = c.createRadialGradient(0, 0, 20, 0, 0, 1100);
    g.addColorStop(0, 'rgba(60,34,22,1)');
    g.addColorStop(0.5, 'rgba(18,13,11,1)');
    g.addColorStop(1, 'rgba(6,7,7,0)');
    c.scale(1, 0.5);
    c.fillStyle = g;
    c.beginPath();
    c.arc(0, 0, 1100, 0, Math.PI * 2);
    c.fill();
    c.scale(1, 2);
    g = c.createRadialGradient(0, 0, 10, 0, 0, 900);
    g.addColorStop(0, 'rgba(255,190,150,0.16)');
    g.addColorStop(1, 'rgba(255,190,150,0)');
    c.strokeStyle = g;
    c.lineWidth = 1.2;
    c.beginPath();
    for (let i = -12; i <= 12; i++) {
      const o = i * 90;
      c.moveTo(o - 1000, -500);
      c.lineTo(o + 1000, 500);
      c.moveTo(o + 1000, -500);
      c.lineTo(o - 1000, 500);
    }
    c.stroke();
    c.globalCompositeOperation = 'lighter';
    g = c.createRadialGradient(0, 0, 10, 0, 0, 640);
    g.addColorStop(0, rgb(hot(0.55 + heat * 0.45), 0.16 + heat * 0.24));
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.scale(1, 0.5);
    c.fillStyle = g;
    c.fillRect(-700, -700, 1400, 1400);
    c.restore();
    c.globalCompositeOperation = 'source-over';
    // the anvil's shadow on the floor, then the anvil
    c.save();
    c.translate(20, FLOOR - 26);
    c.scale(1, 0.5);
    g = c.createRadialGradient(0, 0, 40, 0, 0, 330);
    g.addColorStop(0, 'rgba(0,0,0,0.75)');
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.fillStyle = g;
    c.fillRect(-340, -340, 680, 680);
    c.restore();
    if (lightAnvil(fire)) {
      c.drawImage(anvilImg, ANVIL_AT.x, ANVIL_AT.y);
      c.globalCompositeOperation = 'lighter';
      c.drawImage(lit, ANVIL_AT.x, ANVIL_AT.y);
      c.globalCompositeOperation = 'source-over';
    }
    // the bar: hot metal on the face, its two near sides, then its top (the code goes there)
    const q = bar();
    // iron, glowing as hot as the last strike left it
    const hc = hot(0.1 + heat * 0.52);
    const glowing = (shade) => hc.map((v, i) => Math.round([22, 16, 13][i] * (1 - heat) + v * shade * (0.35 + heat * 0.65)));
    const side = (p1, p2, shade) => {
      c.fillStyle = rgb(glowing(shade));
      c.beginPath();
      c.moveTo(p1.x, p1.y);
      c.lineTo(p2.x, p2.y);
      c.lineTo(p2.x, p2.y + q.thick);
      c.lineTo(p1.x, p1.y + q.thick);
      c.closePath();
      c.fill();
    };
    side(q.a, q.d, 0.42);
    side(q.d, q.c, 0.3);
    g = c.createLinearGradient(q.a.x, q.a.y, q.c.x, q.c.y);
    g.addColorStop(0, rgb(glowing(0.5)));
    g.addColorStop(1, rgb(glowing(0.3)));
    c.fillStyle = g;
    c.beginPath();
    c.moveTo(q.a.x, q.a.y);
    c.lineTo(q.b.x, q.b.y);
    c.lineTo(q.c.x, q.c.y);
    c.lineTo(q.d.x, q.d.y);
    c.closePath();
    c.fill();
    c.strokeStyle = rgb(hot(0.45 + heat * 0.55), 0.55 + heat * 0.4);
    c.lineWidth = 1.1;
    c.stroke();
    drawHammer(c, a);
    drawClaude(c, a, t);
    drawSparks(c, 1);
    drawAsh(c, 1);
    // embers near the lens: big, soft, out of focus
    place(c, 1, 1.7);
    c.globalCompositeOperation = 'lighter';
    for (const b of bokeh) {
      c.globalAlpha = b.a * (0.6 + 0.4 * Math.sin(t / 300 + b.p));
      c.drawImage(puff, b.x - b.r, b.y - b.r, b.r * 2, b.r * 2);
    }
    c.globalAlpha = 1;
    c.globalCompositeOperation = 'source-over';
  }

  function drawHammer(c, a) {
    if (!hammerImg.complete || !hammerImg.naturalWidth) return;
    c.save();
    c.translate(PIVOT.x, PIVOT.y);
    c.rotate(a);
    c.scale(HAMMER.scale, -HAMMER.scale);
    c.drawImage(hammerImg, -HAMMER.grip.x, -HAMMER.grip.y);
    // its striking face, hot from the work
    c.globalCompositeOperation = 'lighter';
    c.fillStyle = rgb(hot(0.3 + heat * 0.7), 0.25 + heat * 0.6);
    c.fillRect(HAMMER.face.x - 32, HAMMER.face.y - 6, 64, 6);
    c.restore();
  }

  function drawClaude(c, a, t) {
    const size = 96 * (1 + squash * 0.08 + Math.sin(t / 420) * 0.012);
    c.save();
    c.translate(PIVOT.x, PIVOT.y);
    c.rotate((a - HIT) * 0.32 + t / 2600);
    c.scale(size / 24, (size / 24) * (1 - squash * 0.1));
    c.translate(-12, -12);
    c.fillStyle = '#d97757';
    c.fill(CLAUDE);
    c.restore();
  }

  function sparkColor(age) {
    return age < 0.12 ? [255, 250, 232] : age < 0.4 ? [255, 214, 120] : age < 0.75 ? [255, 140, 50] : [210, 70, 26];
  }
  function drawSparks(c, wide) {
    c.lineCap = 'round';
    for (const p of sparks) {
      const age = p.age / p.life;
      c.strokeStyle = rgb(sparkColor(age), 1 - age * age);
      c.lineWidth = p.w * (1 - age * 0.5) * wide;
      c.beginPath();
      c.moveTo(p.x, p.y);
      c.lineTo(p.x - p.vx * 0.03, p.y - p.vy * 0.03);
      c.stroke();
    }
    for (const e of embers) {
      const age = e.age / e.life;
      c.fillStyle = rgb([255, 150, 60], (1 - age) * 0.85 * (0.6 + 0.4 * Math.sin(e.age * 23 + e.x)));
      c.beginPath();
      c.arc(e.x, e.y, 1.3 * wide, 0, Math.PI * 2);
      c.fill();
    }
  }
  function drawAsh(c, wide) {
    for (const a of ash) {
      if (a.age < a.delay) continue;
      const age = (a.age - a.delay) / a.life;
      const burn = Math.min(1, age * 3);
      const r = Math.round(lerp(a.r, 255, burn));
      const g = Math.round(lerp(a.g, lerp(170, 60, age), burn));
      const b = Math.round(lerp(a.b, 20, burn));
      c.fillStyle = `rgba(${r},${g},${b},${(1 - age) ** 1.5})`;
      const size = (1.6 - age) * wide;
      c.fillRect(a.x - size / 2, a.y - size / 2, size, size);
    }
  }

  function drawGlow(t, fire) {
    const c = gctx;
    c.setTransform(1, 0, 0, 1, 0, 0);
    // opaque: a transparent pixel uploads with its colour unpremultiplied, and a dithered
    // gradient's faint tail would bloom at full strength
    c.globalCompositeOperation = 'source-over';
    c.fillStyle = '#000';
    c.fillRect(0, 0, glow.width, glow.height);
    c.globalCompositeOperation = 'lighter';
    place(c, GLOW, 0.4);
    const fx = FORGE.x + FORGE.w / 2;
    let g = c.createRadialGradient(fx, FORGE.y + FORGE.h * 0.6, 10, fx, FORGE.y + FORGE.h * 0.6, 260);
    g.addColorStop(0, `rgba(255,130,40,${0.4 * fire})`);
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.fillStyle = g;
    c.fillRect(fx - 300, FORGE.y - 200, 600, 600);
    place(c, GLOW, 1);
    // the bar's glow
    g = c.createRadialGradient(CONTACT.x, CONTACT.y, 10, CONTACT.x, CONTACT.y, 300);
    g.addColorStop(0, rgb(hot(0.55 + heat * 0.45), 0.06 + heat * 0.3));
    g.addColorStop(0.3, rgb(hot(0.5 + heat * 0.3), 0.02 + heat * 0.08));
    g.addColorStop(1, 'rgba(0,0,0,0)');
    c.fillStyle = g;
    c.fillRect(CONTACT.x - 300, CONTACT.y - 300, 600, 600);
    // the strike's flash
    if (flash > 0.02) {
      g = c.createRadialGradient(CONTACT.x, CONTACT.y, 0, CONTACT.x, CONTACT.y, 240);
      g.addColorStop(0, `rgba(255,248,230,${flash})`);
      g.addColorStop(0.2, `rgba(255,200,120,${flash * 0.7})`);
      g.addColorStop(1, 'rgba(255,120,40,0)');
      c.fillStyle = g;
      c.fillRect(CONTACT.x - 260, CONTACT.y - 260, 520, 520);
    }
    drawSparks(c, 2.2);
    drawAsh(c, 2.5);
  }

  // ---------------------------------------------------------------------------------------
  // The loop.

  function tick(t) {
    const local = t % CYCLE;
    const cycle = Math.floor(t / CYCLE);
    if (cycle !== lastCycle) {
      lastCycle = cycle;
      lastStrike = cycle * 3 - 1;
      startCycle(cycle);
    }
    if (local < 3 * STRIKE) {
      const strike = cycle * 3 + Math.floor(local / STRIKE);
      if (strike > lastStrike && local % STRIKE >= IMPACT) {
        lastStrike = strike;
        impact(strike, t);
      }
    }
  }

  let pointer = { x: 0, y: 0 };
  addEventListener('pointermove', (e) => {
    pointer = { x: e.clientX / innerWidth - 0.5, y: e.clientY / innerHeight - 0.5 };
  });

  function draw(t, dt) {
    const local = t % CYCLE;
    const a = local < 3 * STRIKE ? swing(local % STRIKE) : HIT + rad(5) + Math.sin(t / 500) * rad(1.5);
    const fire = flicker(t);
    const intro = still ? 1 : ease.out(phase(t, 0, INTRO));
    cam.zoom = lerp(1.2, 1, intro) * (1 + punch * 0.022);
    cam.x = Math.sin(t / 7000) * 10;
    cam.y = Math.cos(t / 9000) * 6 - punch * 4;
    const follow = Math.min(1, dt * 2.5);
    cam.px += (-pointer.x * 36 - cam.px) * follow;
    cam.py += (-pointer.y * 22 - cam.py) * follow;
    stage.style.setProperty('--fire', (fire * (0.7 + heat * 0.5)).toFixed(3));

    drawFar(t, fire);
    drawNear(t, a, fire);
    drawGlow(t, fire);
    upload(textures.scene, near);
    upload(textures.glow, glow);

    const k = view.s * cam.zoom * view.R;
    const q = bar();
    const o = onScreen(q.a.x, q.a.y);
    const qu = { x: (q.b.x - q.a.x) * k, y: (q.b.y - q.a.y) * k };
    const qv = { x: (q.d.x - q.a.x) * k, y: (q.d.y - q.a.y) * k };
    const det = qu.x * qv.y - qv.x * qu.y;
    gl.uniform2f(u.uBilletO, o.x, o.y);
    // column-major: the inverse of [qu qv], so the shader finds a pixel's place on the bar
    gl.uniformMatrix2fv(u.uBilletInv, false, [qv.y / det, -qu.y / det, -qv.x / det, qu.x / det]);
    gl.uniform2f(u.uBilletSize, Math.hypot(qu.x, qu.y), Math.hypot(qv.x, qv.y));
    const left = onScreen(q.a.x, q.b.y);
    const width = (q.c.x - q.a.x) * k;
    // above the bar: rising off it, never bending its own edges
    gl.uniform4f(u.uHaze, left.x - 30 * k, left.y - 300 * k, width + 60 * k, (q.a.y - q.b.y + 300) * k);
    const vt = textures.verdict.css;
    const vs = view.verdict.s * view.R * (1 + pop * 0.04);
    gl.uniform4f(u.uVerdictRect, view.verdict.x * view.R, view.verdict.y * view.R, vt.w * vs, vt.h * vs);
    gl.uniform1f(u.uVerdictAlpha, verdictAlpha);
    gl.uniform1f(u.uPop, pop);
    const contact = onScreen(CONTACT.x, CONTACT.y);
    gl.uniform2f(u.uImpact, contact.x, contact.y);
    gl.uniform1f(u.uImpactT, (t - impactAt) / 1000);
    gl.uniform2f(u.uRes, canvas.width, canvas.height);
    gl.uniform1f(u.uHeat, heat);
    gl.uniform1f(u.uTime, t / 1000);
    gl.uniform1f(u.uFade, still ? 1 : ease.out(phase(t, 0, 1400)));
    gl.uniform1f(u.uScale, view.R * view.s);
    gl.uniform1f(u.uAberr, 0.001 + punch * 0.005);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  resize();
  new ResizeObserver(() => {
    resize();
    if (still) frame(performance.now());
  }).observe(stage);

  let visible = true;
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
  }).observe(stage);

  let clock = 0;
  let last = performance.now();
  function frame(now) {
    if (still) {
      draw(IMPACT + 40, 0);
      return;
    }
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    if (visible && !document.hidden) {
      clock += dt * 1000;
      tick(clock);
      step(dt, clock);
      draw(clock, dt);
    }
    requestAnimationFrame(frame);
  }

  stage.classList.add('live');
  if (still) {
    startCycle(0);
    impact(0, IMPACT);
    step(0.06, IMPACT + 40);
    verdictAlpha = 1;
    frame(performance.now());
    for (const img of [anvilImg, hammerImg]) img.addEventListener('load', () => frame(performance.now()));
  } else {
    render();
    requestAnimationFrame(frame);
  }
}
