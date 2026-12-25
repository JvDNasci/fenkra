# SPDX-License-Identifier: LGPL-2.1-or-later
"""Lê a saída de `oficina conferir` e compara com o pedido. uso: python confere.py conferir.json [asa.png fundo.png]"""
import json, math, sys
from aviao import valores

d = json.loads([l for l in open(sys.argv[1], encoding="utf8") if l.startswith("{")][-1])
v, r = valores(), d["resumo"]
P = {p["nome"]: p for p in r["pecas"] if p.get("min")}
t = math.radians(v["SOLO"])
mundo = lambda p, q: [p["origem"][i] + sum(p["rot"][j][i] * q[j] for j in range(3)) for i in range(3)]
print("peças ruins:", d["problemas"])
print({k: r[k] for k in ("componentes", "restricoes", "juntas", "acoplamentos", "graus", "convergiu", "residuo", "falhas", "perdidas", "fixos")})
print("livres:", r["livres"])
# comprimento medido no eixo da fuselagem: ponta do spinner ao bordo de fuga do leme
F = P["Fuselagem"]
eixo = F["rot"][1]
proj = lambda q: sum(eixo[i] * (q[i] - F["origem"][i]) for i in range(3))
hel, lem = P["Hélice"], P["Leme"]
frente = proj(mundo(hel, [0, 0, 0]))
fim = proj(mundo(lem, [0, v["COMP"], -25]))
asas = [P[f"Painel da asa {l}"] for l in "ED"]
alt = max(p["max"][2] for n, p in P.items() if n != "Hélice")
area = 0
tab = [("Comprimento em voo", 7430, fim - frente), ("Envergadura", 11690, asas[0]["max"][0] - asas[1]["min"][0]), ("Altura no solo", 2200, alt)]
if len(sys.argv) > 2:
    from PIL import Image, ImageChops
    # a mesma foto sem as asas dá o fundo; por coluna conta do bordo de ataque ao de fuga (os vãos entram)
    im, fu = (Image.open(sys.argv[k]).convert("RGB") for k in (2, 3))
    w, h = im.size
    d3 = ImageChops.difference(im, fu).split()
    dif = ImageChops.lighter(ImageChops.lighter(d3[0], d3[1]), d3[2]).tobytes()
    cordas = {}
    for x in range(w):
        ys = [y for y in range(h) if dif[y * w + x] > 3]
        if ys:
            cordas[x] = ys[-1] - ys[0] + 1
    cols = sorted(cordas)
    esc = (asas[0]["max"][0] - asas[1]["min"][0]) / (cols[-1] - cols[0] + 1)
    meio = 2 * v["XT"] * v["CORDA"]
    area = sum(cordas.values()) * esc ** 2 + meio
    tab.append(("Área da asa (m²)", 19.94, area / 1e6))
for n, a, b in tab:
    print(f"{n:22} pedido {a:9} medido {b:10.3f} diferença {100 * (b / a - 1):+.2f}%")
for n in ("Roda principal E", "Roda principal D", "Roda da bequilha", "Hélice"):
    print(f"{n:22} ponto mais baixo z = {P[n]['min'][2]:.2f}")
# massa vazia estimada: a soma é a da fonte (1.020 kg); a divisão entre as partes é nossa
EST = {"Fuselagem": 268, "Capô do motor": 22, "Hélice": 34, "Tampa do tanque": 3, "Deriva": 9, "Leme": 8, "Garfo da bequilha": 8, "Roda da bequilha": 4,
       "Escapamento": 4, "Painel da asa": 105, "Flape": 9, "Aileron": 8, "Barra de pulverização": 9, "Estabilizador": 10, "Profundor": 6, "Perna do trem": 22, "Roda principal": 14}
m = [(k, P[k]) for k in P]
S, C = 0, [0, 0, 0]
for n, p in m:
    kg = EST.get(n) or EST[n[:-2]]
    S += kg; C = [c + kg * x for c, x in zip(C, p["centro"])]
kg = 1020 - S   # motor e acessórios, dentro do capô
c = mundo(F, [0, 820, -10]); C = [(a + kg * b) / 1020 for a, b in zip(C, c)]
print(f"motor e acessórios {kg} kg; CG no solo = {[round(x, 1) for x in C]}; rodas em y={P['Roda principal E']['centro'][1]:.1f}, bequilha em y={P['Roda da bequilha']['centro'][1]:.1f}")
b = P['Roda da bequilha']['centro'][1] - P['Roda principal E']['centro'][1]
print(f"carga na bequilha {100 * (C[1] - P['Roda principal E']['centro'][1]) / b:.1f}% do peso")
for c in d["casos"]:
    print(c[0], "| interferências:", c[1] or "nenhuma", "|", c[2] if len(c) > 2 else "")
