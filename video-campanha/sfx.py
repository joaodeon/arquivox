"""Sintetiza a trilha de efeitos sonoros do vídeo (sem voz, sem música).

Uso: python sfx.py build/cues.json build/sfx.wav

Os eventos (instante, tipo, ganho, pan) vêm da própria composição
(window.SFX em index.html), exportados por render.mjs, então som e
imagem ficam sempre sincronizados. Tudo é gerado aqui com numpy, com
semente fixa: a mesma lista de eventos produz sempre o mesmo áudio, e não
há amostra de terceiros (nenhuma questão de licença).
"""

import json
import sys
import wave

import numpy as np

SR = 48_000
rng = np.random.default_rng(20261201)


# ---------------------------------------------------------------- utilidades
def t_axis(dur):
    return np.arange(int(dur * SR)) / SR


def env_ad(n, attack, decay_curve=5.0):
    """Ataque linear curto e decaimento exponencial."""
    t = np.arange(n) / SR
    a = np.clip(t / max(attack, 1e-4), 0, 1)
    d = np.exp(-decay_curve * t / (n / SR))
    return a * d


def glide_sine(f0, f1, dur, curve="exp"):
    t = t_axis(dur)
    if curve == "exp":
        f = f0 * (f1 / f0) ** (t / dur)
    else:
        f = f0 + (f1 - f0) * (t / dur)
    phase = 2 * np.pi * np.cumsum(f) / SR
    return np.sin(phase)


def band_noise(dur, lo, hi):
    """Ruído branco filtrado em banda (via FFT)."""
    n = int(dur * SR)
    x = rng.standard_normal(n)
    X = np.fft.rfft(x)
    f = np.fft.rfftfreq(n, 1 / SR)
    mask = (f >= lo) & (f <= hi)
    # bordas suaves
    soft = np.exp(-((np.maximum(lo - f, 0) / (lo * 0.3 + 1)) ** 2)) * np.exp(-((np.maximum(f - hi, 0) / (hi * 0.3 + 1)) ** 2))
    X *= np.where(mask, 1.0, soft)
    y = np.fft.irfft(X, n)
    return y / (np.abs(y).max() + 1e-9)


def swept_noise(dur, centers, width=0.9):
    """Ruído com banda que varre ao longo do tempo (STFT simples).

    centers: lista de frequências centrais distribuídas no tempo.
    width: largura da banda em oitavas (desvio da gaussiana).
    """
    n = int(dur * SR)
    win = 1024
    hop = 256
    x = rng.standard_normal(n + win)
    out = np.zeros(n + win)
    norm = np.zeros(n + win)
    w = np.hanning(win)
    freqs = np.fft.rfftfreq(win, 1 / SR)
    logf = np.log2(np.maximum(freqs, 1))
    keys = np.linspace(0, 1, len(centers))
    for start in range(0, n, hop):
        pos = start / max(n - 1, 1)
        c = np.interp(pos, keys, np.log2(centers))
        g = np.exp(-0.5 * ((logf - c) / width) ** 2)
        seg = x[start:start + win] * w
        y = np.fft.irfft(np.fft.rfft(seg) * g, win) * w
        out[start:start + win] += y
        norm[start:start + win] += w ** 2
    y = out[:n] / np.maximum(norm[:n], 1e-3)
    return y / (np.abs(y).max() + 1e-9)


def swell(n, peak_at, sharp=2.2):
    """Envelope que cresce até peak_at (0–1) e cai depois."""
    p = np.linspace(0, 1, n)
    up = (p / peak_at) ** sharp
    down = np.exp(-6 * (p - peak_at) / max(1 - peak_at, 1e-3))
    return np.where(p < peak_at, up, down)


def bell(freq, dur, decay=4.0, partials=((1, 1.0), (2.01, 0.35), (3.02, 0.18), (4.2, 0.08))):
    t = t_axis(dur)
    y = np.zeros_like(t)
    for mult, amp in partials:
        y += amp * np.sin(2 * np.pi * freq * mult * t) * np.exp(-decay * mult ** 0.6 * t)
    att = np.clip(t / 0.004, 0, 1)
    return y * att


# ---------------------------------------------------------------- sons
# Cada função devolve (mono, movimento_de_pan) — o movimento é somado ao
# pan do evento ao longo do som (para os whooshes "passarem" de lado).

def s_whoosh(i):
    d = 0.7
    y = swept_noise(d, [260, 900, 2600, 1200, 500], width=0.85)
    y *= swell(len(y), 0.55, 1.8)
    return y * 0.9, (-0.5, 0.5)


def s_whooshReverso(i):
    y, _ = s_whoosh(i)
    return y[::-1].copy(), (0.4, -0.4)


def s_swish(i):
    d = 0.32
    y = swept_noise(d, [1400, 4200, 6500, 3000], width=0.7)
    y *= swell(len(y), 0.45, 1.6)
    return y * 0.6, (-0.3, 0.3)


def s_zoom(i):
    d = 0.6
    n = int(d * SR)
    y = swept_noise(d, [180, 600, 1800, 3200], width=1.0) * swell(n, 0.75, 2.0) * 0.6
    y += glide_sine(90, 160, d) * swell(n, 0.7, 1.5) * 0.35
    return y, (0, 0)


def s_pop(i):
    d = 0.16
    f0 = 820 * (1 + 0.06 * ((i * 7) % 5 - 2))
    y = glide_sine(f0, f0 * 0.42, d) * env_ad(int(d * SR), 0.002, 7)
    y += band_noise(d, 2000, 8000) * env_ad(int(d * SR), 0.0005, 40) * 0.25
    return y * 0.9, (0, 0)


def s_risco(i):
    d = 0.28
    n = int(d * SR)
    y = band_noise(d, 1800, 7000)
    t = t_axis(d)
    grit = 0.55 + 0.45 * np.sign(np.sin(2 * np.pi * 38 * t + i))
    y *= grit * swell(n, 0.25, 1.2)
    return y * 0.35, (-0.2, 0.2)


def s_riser(i):
    d = 1.15
    n = int(d * SR)
    y = swept_noise(d, [200, 600, 1800, 5000], width=0.8) * 0.55
    y += glide_sine(140, 620, d) * 0.3
    y += glide_sine(210, 930, d) * 0.15
    e = (np.linspace(0, 1, n) ** 2.6)
    e[-int(0.02 * SR):] *= np.linspace(1, 0, int(0.02 * SR))
    return y * e, (-0.2, 0.2)


def s_impacto(i):
    d = 1.4
    n = int(d * SR)
    y = glide_sine(78, 36, d) * env_ad(n, 0.003, 4.5)
    thump = band_noise(d, 30, 380) * env_ad(n, 0.001, 22) * 0.8
    crack = band_noise(d, 1500, 9000) * env_ad(n, 0.0005, 45) * 0.25
    y = np.tanh(1.6 * (y + thump + crack)) * 0.9
    return y, (0, 0)


def s_impactoLeve(i):
    d = 0.6
    n = int(d * SR)
    y = glide_sine(130, 62, d) * env_ad(n, 0.002, 6)
    y += band_noise(d, 60, 600) * env_ad(n, 0.001, 25) * 0.5
    return np.tanh(1.3 * y) * 0.6, (0, 0)


def s_clique(i):
    d = 0.06
    n = int(d * SR)
    y = band_noise(d, 2500, 9000) * env_ad(n, 0.0003, 60) * 0.6
    y += np.sin(2 * np.pi * 2300 * t_axis(d)) * env_ad(n, 0.0005, 30) * 0.4
    return y, (0, 0)


def s_tecla(i):
    d = 0.14
    n = int(d * SR)
    click = band_noise(d, 1200, 5000) * env_ad(n, 0.0004, 55) * 0.7
    thock = glide_sine(260, 150, d) * env_ad(n, 0.001, 18) * 0.8
    return click + thock, (0, 0)


def s_brilho(i):
    d = 1.8
    n = int(d * SR)
    y = np.zeros(n)
    notas = [1318.5, 1975.5, 2637.0, 3951.1]
    for k, f in enumerate(notas):
        atraso = int(k * 0.045 * SR)
        b = bell(f, d - k * 0.045, decay=2.2 + k * 0.6)
        y[atraso:atraso + len(b)] += b * (0.5 - k * 0.08)
    y += swept_noise(d, [5000, 9000, 7000], width=0.6) * swell(n, 0.08, 1.0) * 0.12
    return y, (-0.3, 0.3)


def s_bloom(i):
    d = 0.9
    n = int(d * SR)
    t = t_axis(d)
    y = np.zeros(n)
    for f, a in ((523.3, 0.5), (659.3, 0.35), (784.0, 0.3), (1046.5, 0.15)):
        y += a * np.sin(2 * np.pi * f * t + i)
    e = np.clip(t / 0.12, 0, 1) * np.exp(-3.5 * t)
    y *= e
    y += swept_noise(d, [3000, 6000, 4000], width=0.7) * swell(n, 0.15, 1.2) * 0.12
    return y * 0.55, (0, 0)


def s_escolha(i):
    d = 0.35
    y = bell(880, d, decay=9) * 0.55
    y2 = bell(1318.5, d - 0.05, decay=10) * 0.4
    y[int(0.05 * SR):int(0.05 * SR) + len(y2)] += y2
    return y, (0, 0)


def s_sucesso(i):
    d = 1.0
    n = int(d * SR)
    y = np.zeros(n)
    a = bell(1046.5, d, decay=4.5) * 0.5
    b = bell(1568.0, d - 0.09, decay=4.0) * 0.5
    y[:len(a)] += a
    k = int(0.09 * SR)
    y[k:k + len(b)] += b
    return y, (0, 0)


def s_tique(i):
    d = 0.05
    n = int(d * SR)
    f = 3200 if i % 2 else 2600
    y = np.sin(2 * np.pi * f * t_axis(d)) * env_ad(n, 0.0005, 25)
    return y * 0.35, (0, 0)


def ambiencia(dur):
    """Cama de ambiência bem baixa (ar filtrado + grave sutil), para o
    vídeo nunca cair em silêncio absoluto entre os efeitos."""
    n = int(dur * SR)
    t = np.arange(n) / SR
    camadas = []
    for canal in range(2):
        ar = band_noise(dur, 250, 1400)
        lfo = 0.75 + 0.25 * np.sin(2 * np.pi * 0.11 * t + canal * 1.3)
        grave = np.sin(2 * np.pi * 55 * t) * 0.5 + np.sin(2 * np.pi * 82.4 * t + canal) * 0.25
        camadas.append(ar * lfo * 0.6 + grave * 0.35)
    bed = np.stack(camadas)
    entra = np.clip(t / 1.5, 0, 1)
    return bed * entra


SONS = {
    "whoosh": s_whoosh, "whooshReverso": s_whooshReverso, "swish": s_swish, "zoom": s_zoom,
    "pop": s_pop, "risco": s_risco, "riser": s_riser, "impacto": s_impacto,
    "impactoLeve": s_impactoLeve, "clique": s_clique, "tecla": s_tecla, "brilho": s_brilho,
    "bloom": s_bloom, "escolha": s_escolha, "sucesso": s_sucesso, "tique": s_tique,
}


# ---------------------------------------------------------------- mixagem
def reverb_ir(dur=1.3):
    n = int(dur * SR)
    t = np.arange(n) / SR
    irs = []
    for _ in range(2):
        x = rng.standard_normal(n) * np.exp(-4.2 * t)
        X = np.fft.rfft(x)
        f = np.fft.rfftfreq(n, 1 / SR)
        X *= 1 / (1 + (f / 5000) ** 2)  # mais escuro
        irs.append(np.fft.irfft(X, n))
    ir = np.stack(irs)
    return ir / np.abs(ir).sum(axis=1, keepdims=True).max() * 6


def fft_convolve(x, h):
    n = len(x) + len(h) - 1
    N = 1 << (n - 1).bit_length()
    return np.fft.irfft(np.fft.rfft(x, N) * np.fft.rfft(h, N), N)[:len(x)]


def main(cues_path, out_path):
    cues = json.load(open(cues_path, encoding="utf-8"))
    dur = float(cues["duracao"])
    total = int(dur * SR)
    mix = np.zeros((2, total + SR * 2))

    contagem = {}
    for ev in cues["eventos"]:
        tipo = ev["tipo"]
        if tipo not in SONS:
            raise SystemExit(f"tipo de som desconhecido: {tipo}")
        i = contagem.get(tipo, 0)
        contagem[tipo] = i + 1
        y, (p0, p1) = SONS[tipo](i)
        n = len(y)
        pan = np.clip(ev.get("pan", 0) + np.linspace(p0, p1, n), -1, 1)
        ang = (pan + 1) * np.pi / 4
        L, R = np.cos(ang) * y, np.sin(ang) * y
        start = int(ev["t"] * SR)
        g = ev.get("ganho", 1.0)
        mix[0, start:start + n] += L * g
        mix[1, start:start + n] += R * g

    mix = mix[:, :total]
    pico = np.abs(mix).max()
    mix += ambiencia(dur) * pico * 0.035  # ~ -29 dB abaixo dos golpes

    ir = reverb_ir()
    wet = np.stack([fft_convolve(mix[0], ir[0]), fft_convolve(mix[1], ir[1])])
    out = mix + 0.22 * wet

    # Limitador suave e normalização a -1 dBFS.
    out = out / (np.abs(out).max() + 1e-9) * 1.25
    out = np.tanh(out)
    out = out / np.abs(out).max() * (10 ** (-1 / 20))

    # Acompanha o fade para preto do fim do vídeo.
    fade = int(0.45 * SR)
    out[:, -fade:] *= np.linspace(1, 0, fade) ** 1.5

    pcm = (out.T * 32767).astype("<i2")
    with wave.open(out_path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())
    print(f"sfx: {len(cues['eventos'])} eventos, {dur:.1f} s -> {out_path}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
