// Sons de feedback do arquivoX, sintetizados na hora com a Web Audio API
// (sem arquivos de áudio). Timbres "de vidro"/gota: FM suave com parciais
// inarmônicos que somem rápido, duas vozes levemente desafinadas, um
// transiente curto de ruído filtrado no ataque e uma cauda curta de reverb.
// Tudo curto, macio e de volume contido.

type Ctx = BaseAudioContext;

interface Bus {
  ctx: Ctx;
  /** Saída seca (já passa pelo passa-baixa geral e pelo compressor). */
  dry: AudioNode;
  /** Envio para o reverb curto. */
  wet: AudioNode;
}

let live: { ctx: AudioContext; bus: Bus } | null = null;
const noiseCache = new WeakMap<Ctx, AudioBuffer>();

/** Ruído branco de 1 s, reaproveitado por todos os transientes. */
function noise(ctx: Ctx): AudioBuffer {
  let buf = noiseCache.get(ctx);
  if (!buf) {
    buf = ctx.createBuffer(1, ctx.sampleRate, ctx.sampleRate);
    const d = buf.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
    noiseCache.set(ctx, buf);
  }
  return buf;
}

/** Resposta ao impulso estéreo: ruído com decaimento exponencial e escuro. */
function impulse(ctx: Ctx, seconds = 0.45): AudioBuffer {
  const len = Math.floor(ctx.sampleRate * seconds);
  const ir = ctx.createBuffer(2, len, ctx.sampleRate);
  for (let ch = 0; ch < 2; ch++) {
    const d = ir.getChannelData(ch);
    let lp = 0;
    for (let i = 0; i < len; i++) {
      const t = i / len;
      // Passa-baixa de um polo no próprio ruído: cauda menos chiada.
      lp += 0.35 * (Math.random() * 2 - 1 - lp);
      d[i] = lp * Math.pow(1 - t, 2.2) * Math.exp(-4 * t);
    }
  }
  return ir;
}

/** Monta a cadeia de saída: passa-baixa geral, reverb curto e compressor. */
function buildBus(ctx: Ctx): Bus {
  const comp = ctx.createDynamicsCompressor();
  comp.threshold.value = -14;
  comp.knee.value = 12;
  comp.ratio.value = 3;
  comp.attack.value = 0.002;
  comp.release.value = 0.12;
  comp.connect(ctx.destination);

  const tone = ctx.createBiquadFilter();
  tone.type = "lowpass";
  tone.frequency.value = 7000;
  tone.Q.value = 0.5;
  const dry = ctx.createGain();
  dry.gain.value = 1;
  dry.connect(tone).connect(comp);

  const verb = ctx.createConvolver();
  verb.buffer = impulse(ctx);
  const wetOut = ctx.createGain();
  wetOut.gain.value = 0.22;
  const wet = ctx.createGain();
  wet.connect(verb).connect(wetOut).connect(tone);

  return { ctx, dry, wet };
}

function audio(): { ctx: AudioContext; bus: Bus } | null {
  try {
    if (!live) {
      const ctx = new AudioContext({ latencyHint: "interactive" });
      live = { ctx, bus: buildBus(ctx) };
    }
    return live;
  } catch {
    return null;
  }
}

/**
 * Garante o contexto em "running" antes de tocar. Se ele estiver suspenso
 * (política de autoplay, janela que nunca recebeu clique), pede o resume e
 * só toca quando ele for atendido.
 */
function withRunning(fn: (bus: Bus, t0: number) => void, maxDelayMs = Infinity) {
  const a = audio();
  if (!a) return;
  const go = () => fn(a.bus, a.ctx.currentTime + 0.01);
  if (a.ctx.state === "running") return go();
  const asked = performance.now();
  a.ctx
    .resume()
    .then(() => {
      // Um "tick" atrasado mais atrapalha do que ajuda.
      if (performance.now() - asked <= maxDelayMs) go();
    })
    .catch(() => {});
}

// Qualquer gesto do usuário destrava o áudio (rede de segurança caso o
// WebView ignore a flag de autoplay).
if (typeof window !== "undefined") {
  const unlock = () => {
    if (live && live.ctx.state !== "running") void live.ctx.resume().catch(() => {});
  };
  window.addEventListener("pointerdown", unlock, { capture: true });
  window.addEventListener("keydown", unlock, { capture: true });
}

// ---------------------------------------------------------------- vozes

function envGain(ctx: Ctx, t0: number, peak: number, attack: number, dur: number) {
  const g = ctx.createGain();
  g.gain.setValueAtTime(0, t0);
  g.gain.linearRampToValueAtTime(peak, t0 + attack);
  g.gain.setTargetAtTime(0, t0 + attack, dur / 4.5);
  return g;
}

function route(bus: Bus, node: AudioNode, send: number) {
  node.connect(bus.dry);
  if (send > 0) {
    const s = bus.ctx.createGain();
    s.gain.value = send;
    node.connect(s).connect(bus.wet);
  }
}

interface GlassOpts {
  freq: number;
  dur: number;
  gain: number;
  /** Corte do passa-baixa da voz (Hz). */
  cutoff?: number;
  /** Índice de modulação FM no ataque (0 = senoide pura). */
  bright?: number;
  /** Envio para o reverb (0..1). */
  send?: number;
}

/** Nota "de vidro": duas portadoras desafinadas + FM que se apaga + parcial inarmônico. */
function glass(bus: Bus, t0: number, o: GlassOpts) {
  const { ctx } = bus;
  const end = t0 + o.dur + 0.05;
  const lp = ctx.createBiquadFilter();
  lp.type = "lowpass";
  lp.frequency.value = o.cutoff ?? 5000;
  lp.Q.value = 0.3;
  const out = envGain(ctx, t0, o.gain, 0.004, o.dur);
  out.connect(lp);
  route(bus, lp, o.send ?? 0.6);

  // Modulador comum: razão inarmônica dá o brilho "de vidro" no ataque.
  const mod = ctx.createOscillator();
  mod.frequency.value = o.freq * 3.5;
  const modDepth = ctx.createGain();
  const idx = (o.bright ?? 0.8) * o.freq;
  modDepth.gain.setValueAtTime(idx, t0);
  modDepth.gain.setTargetAtTime(0, t0, 0.025);
  mod.connect(modDepth);
  mod.start(t0);
  mod.stop(end);

  for (const cents of [-4, 4]) {
    const c = ctx.createOscillator();
    c.frequency.value = o.freq;
    c.detune.value = cents;
    modDepth.connect(c.frequency);
    const v = ctx.createGain();
    v.gain.value = 0.5;
    c.connect(v).connect(out);
    c.start(t0);
    c.stop(end);
  }

  // Parcial inarmônico (≈ 2,76×, como numa barra de marimba/vidro), curto.
  const p = ctx.createOscillator();
  p.frequency.value = o.freq * 2.756;
  const pg = envGain(ctx, t0, o.gain * 0.18, 0.002, Math.min(0.12, o.dur * 0.35));
  p.connect(pg).connect(lp);
  p.start(t0);
  p.stop(end);
}

/** Transiente de ruído filtrado: a sensação física de "toque". */
function touch(bus: Bus, t0: number, freq: number, gain: number, dur = 0.012, q = 1.2) {
  const { ctx } = bus;
  const src = ctx.createBufferSource();
  src.buffer = noise(ctx);
  const bp = ctx.createBiquadFilter();
  bp.type = "bandpass";
  bp.frequency.value = freq;
  bp.Q.value = q;
  const g = ctx.createGain();
  g.gain.setValueAtTime(gain, t0);
  g.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
  src.connect(bp).connect(g);
  route(bus, g, 0.3);
  src.start(t0, Math.random() * 0.5);
  src.stop(t0 + dur + 0.01);
}

/** "Pop"/gota: senoide com deslize rápido de altura e decaimento curto. */
function drop(bus: Bus, t0: number, from: number, to: number, dur: number, gain: number, send = 0.25) {
  const { ctx } = bus;
  const end = t0 + dur + 0.05;
  const out = envGain(ctx, t0, gain, 0.003, dur);
  const lp = ctx.createBiquadFilter();
  lp.type = "lowpass";
  lp.frequency.value = 3000;
  out.connect(lp);
  route(bus, lp, send);
  for (const cents of [-3, 3]) {
    const o = ctx.createOscillator();
    o.frequency.setValueAtTime(from, t0);
    o.frequency.exponentialRampToValueAtTime(to, t0 + Math.min(dur * 0.5, 0.05));
    o.detune.value = cents;
    const v = ctx.createGain();
    v.gain.value = 0.5;
    o.connect(v).connect(out);
    o.start(t0);
    o.stop(end);
  }
}

// ---------------------------------------------------------------- sons

export type SoundName = "tick" | "select" | "success" | "error";

const synth: Record<SoundName, (bus: Bus, t0: number) => void> = {
  // Gota curta e redonda, mais grave que um clique.
  tick(bus, t0) {
    drop(bus, t0, 520, 780, 0.045, 0.13, 0.12);
    touch(bus, t0, 1800, 0.05, 0.008);
  },

  // Pop macio subindo uma quinta, com um brilho de vidro na oitava.
  select(bus, t0) {
    drop(bus, t0, 523, 784, 0.09, 0.22, 0.3);
    touch(bus, t0, 2400, 0.06, 0.01);
    glass(bus, t0 + 0.035, { freq: 1568, dur: 0.18, gain: 0.07, bright: 0.5, cutoff: 6000, send: 0.5 });
  },

  // Chime ascendente aberto: G5 → D6 (quinta) → A6 (nona), com cauda.
  success(bus, t0) {
    touch(bus, t0, 3000, 0.06, 0.012);
    glass(bus, t0, { freq: 784, dur: 0.45, gain: 0.2, bright: 0.9 });
    glass(bus, t0 + 0.08, { freq: 1175, dur: 0.5, gain: 0.17, bright: 0.8 });
    glass(bus, t0 + 0.16, { freq: 1760, dur: 0.7, gain: 0.14, bright: 0.7, send: 0.8 });
    // Base suave uma oitava abaixo, para dar corpo sem virar campainha.
    glass(bus, t0 + 0.16, { freq: 392, dur: 0.5, gain: 0.06, bright: 0.2, cutoff: 1500 });
  },

  // Duas notas abafadas descendo uma quarta (A4 → E4), sem alarme.
  error(bus, t0) {
    touch(bus, t0, 700, 0.05, 0.015, 0.8);
    glass(bus, t0, { freq: 440, dur: 0.3, gain: 0.17, bright: 0.35, cutoff: 1400, send: 0.4 });
    glass(bus, t0 + 0.14, { freq: 330, dur: 0.45, gain: 0.18, bright: 0.3, cutoff: 1100, send: 0.5 });
  },
};

let lastTick = 0;

export const sounds = {
  /** Toque discreto ao passar por uma opção da roda. */
  tick() {
    const t = performance.now();
    if (t - lastTick < 45) return;
    lastTick = t;
    withRunning(synth.tick, 80);
  },

  /** Escolha confirmada (formato ou ZIP). */
  select() {
    withRunning(synth.select);
  },

  /** Arquivo pronto. */
  success() {
    withRunning(synth.success);
  },

  /** Falha. */
  error() {
    withRunning(synth.error);
  },

  /**
   * Cria o contexto de áudio de antemão e já pede o resume, para que o
   * primeiro som não chegue atrasado.
   */
  warmUp() {
    const a = audio();
    if (a && a.ctx.state !== "running") void a.ctx.resume().catch(() => {});
  },
};
