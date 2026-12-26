#!/usr/bin/env python3
# SPDX-License-Identifier: LGPL-2.1-or-later
"""Midia de ajuda feita de capturas reais do app (B519), para o comando sem caso no gravador.

Cada linha de docs/media/fotos.json lista os estados do comando (variaveis FENKRA_DEMO*): o app abre
cada um, grava a janela com FENKRA_DEMO_FOTO e os quadros saem em sequencia (roteiro `externo`).

    python -I scripts/media/fotos.py --exe <fenkra.exe> --trabalho <pasta> [--so a,b]

`--trabalho` guarda o perfil limpo do app e as capturas (apague a pasta para fotografar de novo).
"""
import argparse
import json
import os
import struct
import subprocess
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import importlib.util

AQUI = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("montar", AQUI / "montar.py")
montar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(montar)

RECORTE = [360, 110, 1290, 788]
QUADROS_POR_ESTADO, PASSAGEM = 16, 2


def ler_png(caminho):
    """PNG RGB ou RGBA de 8 bits, sem entrelace: (largura, altura, linhas, bytes por pixel)."""
    b = caminho.read_bytes()
    pos, idat = 8, bytearray()
    while pos < len(b):
        n, tipo = struct.unpack(">I4s", b[pos : pos + 8])
        corpo = b[pos + 8 : pos + 8 + n]
        if tipo == b"IHDR":
            w, h, bits, cor = struct.unpack(">IIBB", corpo[:10])
            assert bits == 8 and cor in (2, 6)
            bpp = 3 if cor == 2 else 4
        elif tipo == b"IDAT":
            idat += corpo
        pos += 12 + n
    bruto = zlib.decompress(bytes(idat))
    passo, linhas, ant = w * bpp, [], bytearray(w * bpp)
    for y in range(h):
        ini = y * (passo + 1)
        f, lin = bruto[ini], bytearray(bruto[ini + 1 : ini + 1 + passo])
        if f == 1:
            for i in range(bpp, passo):
                lin[i] = (lin[i] + lin[i - bpp]) & 255
        elif f == 2:
            lin = bytearray((a + c) & 255 for a, c in zip(lin, ant))
        elif f == 3:
            for i in range(passo):
                lin[i] = (lin[i] + (((lin[i - bpp] if i >= bpp else 0) + ant[i]) >> 1)) & 255
        elif f == 4:
            for i in range(passo):
                a = lin[i - bpp] if i >= bpp else 0
                c = ant[i - bpp] if i >= bpp else 0
                u = ant[i]
                pa, pc, pu = abs(u - c), abs(a - c), abs(a + u - 2 * c)  # distancias de Paeth
                lin[i] = (lin[i] + (a if pa <= pc and pa <= pu else u if pc <= pu else c)) & 255
        linhas.append(lin)
        ant = lin
    return w, h, linhas, bpp


def reduzir(png, recorte):
    """Recorta e reduz por media de area para a medida da midia (RGB)."""
    w, h, linhas, bpp = ler_png(png)
    x0, y0, rw, rh = recorte
    assert x0 + rw <= w and y0 + rh <= h, f"{png.name}: recorte fora da captura {w}x{h}"
    L, A = montar.LARGURA, montar.ALTURA
    xs = [x0 + i * rw // L for i in range(L + 1)]
    ys = [y0 + j * rh // A for j in range(A + 1)]
    out = bytearray()
    for j in range(A):
        faixa = linhas[ys[j] : ys[j + 1]]
        for i in range(L):
            a, b = xs[i] * bpp, xs[i + 1] * bpp
            n = (xs[i + 1] - xs[i]) * len(faixa)
            for c in range(3):
                out.append(sum(sum(l[a + c : b : bpp]) for l in faixa) // n)
    return bytes(out)


def fotografar(exe, trabalho, nome, estado):
    destino = trabalho / "shots" / f"{nome}.png"
    if not destino.exists():
        perfil = trabalho / "perfil" / nome
        perfil.mkdir(parents=True, exist_ok=True)
        env = dict(os.environ, APPDATA=str(perfil), LOCALAPPDATA=str(perfil), USERPROFILE=str(perfil), USERNAME="Projetista",
                   FENKRA_DEMO_TEMA="Escuro", FENKRA_DEMO_FOTO=str(destino))
        env.update(estado)
        try:
            subprocess.run([exe], env=env, timeout=150, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            print(f"{nome}: tempo esgotado", flush=True)
    return destino


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", required=True)
    ap.add_argument("--trabalho", required=True, type=Path)
    ap.add_argument("--so", default="")
    a = ap.parse_args()
    (a.trabalho / "shots").mkdir(parents=True, exist_ok=True)
    lista = json.loads((montar.DOCS / "fotos.json").read_text(encoding="utf-8"))
    if a.so:
        lista = {k: v for k, v in lista.items() if k in a.so.split(",")}
    with ThreadPoolExecutor(2) as pool:  # no maximo dois programas abertos
        fotos = {c: [pool.submit(fotografar, a.exe, a.trabalho, f"{c}_{i}", e) for i, e in enumerate(v["estados"])] for c, v in lista.items()}
    for comando, v in lista.items():
        arqs = [f.result() for f in fotos[comando]]
        if not all(p.exists() for p in arqs):
            print(f"{comando}: falta captura")
            continue
        # "recortes": um por estado, para aproximar o painel onde a resposta do comando aparece
        cortes = v.get("recortes") or [v.get("recorte", RECORTE)] * len(arqs)
        imgs = [reduzir(p, c) for p, c in zip(arqs, cortes)]
        recorte = cortes[0]
        quadros = []
        for i, img in enumerate(imgs):
            ant = imgs[i - 1]
            for k in range(QUADROS_POR_ESTADO):
                if k < PASSAGEM:
                    t = (k + 1) / (PASSAGEM + 1)
                    quadros.append(bytes(round(x + (y - x) * t) for x, y in zip(ant, img)))
                else:
                    quadros.append(img)
        roteiro = {"versao": 1, "comando": comando, "caso": "capturas", "camera": [0, 0, 1, 0, 0, 0], "janela": [1920, 1009],
                   "recorte": recorte, "fps": montar.FPS, "duracao": round(len(quadros) / montar.FPS, 4), "externo": True}
        arq = montar.DOCS / "roteiros" / f"{comando}.json"
        arq.write_text(json.dumps(roteiro, indent=2) + "\n", encoding="utf-8", newline="\n")
        pasta = a.trabalho / "quadros" / comando
        pasta.mkdir(parents=True, exist_ok=True)
        for velho in pasta.glob("q*.ppm"):
            velho.unlink()
        for k, q in enumerate(quadros):
            (pasta / f"q{k:04}.ppm").write_bytes(f"P6\n{montar.LARGURA} {montar.ALTURA}\n255\n".encode() + q)
        try:
            montar.montar_comando(comando, pasta)
        except SystemExit as e:
            print(e)
            arq.unlink()
    montar.empacotar()


if __name__ == "__main__":
    main()
