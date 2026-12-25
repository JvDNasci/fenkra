# -*- coding: utf-8 -*-
# SPDX-License-Identifier: LGPL-2.1-or-later
"""Gera a família "Fenkra Título" (Regular e SemiBold) a partir de traços paramétricos.

Autoria: Projeto Fenkra. Licença da fonte: SIL Open Font License 1.1.
Uso: python scripts/gerar_fonte.py [pasta_de_saida] [--logotipo arquivo.svg]
Sem pasta, grava em assets/fonts. A mesma entrada gera sempre os mesmos bytes.
Requer: fontTools, shapely.

Regras do desenho
  1. Pena: todo terminal horizontal é cortado a 45 graus no sentido "/", dos dois lados.
  2. Chanfro: forma fechada tem o canto superior direito chanfrado; os outros são curvos.
  3. Dobra: E e F nascem de uma chapa dobrada (canto superior esquerdo curvo); as pernas de
     k, K e R descem em diagonal e dobram para a vertical.
  4. Pingos e pontos são quadrados com o mesmo chanfro.
"""
import math
import os
import sys

from fontTools.cu2qu import curve_to_quadratic
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from shapely.affinity import translate
from shapely.geometry import LineString, Polygon
from shapely.ops import unary_union

FAMILIA = "Fenkra Título"
PS = "FenkraTitulo"
VERSAO = "1.000"
DATA = 3881001600               # fixa (segundos desde 1904): mesma entrada, mesmo arquivo
ESCALA = 2                      # desenho em 1000 unidades, fonte em 2000
XH, CAP, ASC, DESC = 530, 700, 752, -192
OS = 8                          # compensação óptica das curvas (ultrapassagem)
QUADRA = 1.10                   # tensão das curvas: 1 = circular, maior = mais quadrada
AMOSTRAS = 24

PESOS = {
    "Regular": dict(v=78, h=67, V=84, H=71, peso=400),
    "SemiBold": dict(v=116, h=95, V=125, H=102, peso=600),
}

# ---------------------------------------------------------------- curvas e contornos
# As booleanas rodam em polígonos densos; cada vértice guarda de que curva veio, e o contorno
# final volta a ser curva exata.
CURVAS = []
REG = {}
JA = set()


def chave(p):
    return (round(p[0], 4), round(p[1], 4))


def cubica(c, t):
    u = 1 - t
    a, b, d, e = u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t
    return (a * c[0][0] + b * c[1][0] + d * c[2][0] + e * c[3][0],
            a * c[0][1] + b * c[1][1] + d * c[2][1] + e * c[3][1])


def registra(c):
    pts = [cubica(c, i / AMOSTRAS) for i in range(AMOSTRAS + 1)]
    k = tuple(chave(p) for p in c)
    if k in JA:
        return pts
    JA.add(k)
    cid = len(CURVAS)
    CURVAS.append(c)
    for i, p in enumerate(pts):
        REG.setdefault(chave(p), []).append((cid, i))
    return pts


def cruza(p, d, q, e):
    den = d[0] * e[1] - d[1] * e[0]
    s = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / den
    return (p[0] + d[0] * s, p[1] + d[1] * s)


def poli(pts):
    """Polígono com raio por vértice: (x, y) ou (x, y, raio)."""
    n = len(pts)
    q = [(p[0], p[1]) for p in pts]
    r = [p[2] if len(p) > 2 else 0 for p in pts]
    comp = [math.dist(q[i], q[(i + 1) % n]) for i in range(n)]
    ang, d = [], []
    for i in range(n):
        a, b, c = q[i - 1], q[i], q[(i + 1) % n]
        t = math.atan2(c[1] - b[1], c[0] - b[0]) - math.atan2(b[1] - a[1], b[0] - a[0])
        t = abs((t + math.pi) % (2 * math.pi) - math.pi)
        ang.append(t)
        d.append(r[i] * math.tan(t / 2) if r[i] and 0.02 < t < 3.0 else 0)
    d2 = d[:]
    for i in range(n):
        j = (i + 1) % n
        soma = d[i] + d[j]
        if soma > comp[i]:
            f = comp[i] / soma
            d2[i], d2[j] = min(d2[i], d[i] * f), min(d2[j], d[j] * f)
    out = []
    for i in range(n):
        b = q[i]
        if d2[i] < 0.5:
            out.append(b)
            continue
        a, c = q[i - 1], q[(i + 1) % n]
        la, lc = comp[i - 1], comp[i]
        ua = ((a[0] - b[0]) / la, (a[1] - b[1]) / la)
        uc = ((c[0] - b[0]) / lc, (c[1] - b[1]) / lc)
        t = ang[i]
        k = 4 / 3 * math.tan(t / 4) / math.tan(t / 2)
        k = min(0.92, k * (1 + (QUADRA - 1) * min(1, t / (math.pi / 2))))
        m = d2[i]
        out += registra([(b[0] + ua[0] * m, b[1] + ua[1] * m),
                         (b[0] + ua[0] * m * (1 - k), b[1] + ua[1] * m * (1 - k)),
                         (b[0] + uc[0] * m * (1 - k), b[1] + uc[1] * m * (1 - k)),
                         (b[0] + uc[0] * m, b[1] + uc[1] * m)])
    lim = []
    for p in out:
        if not lim or math.dist(p, lim[-1]) > 1e-6:
            lim.append(p)
    g = Polygon(lim)
    if not g.is_valid:
        raise ValueError("contorno inválido: %s" % [tuple(map(round, p)) for p in q])
    return g


def une(*gs):
    return unary_union([g for g in gs])


def afim(g, a=1, b=0, c=0, d=1, e=0, f=0):
    """x' = a x + b y + e ; y' = c x + d y + f, levando as curvas junto."""
    feitas = set()

    def m(p):
        return (a * p[0] + b * p[1] + e, c * p[0] + d * p[1] + f)

    def anel(r):
        pts = list(r.coords)[:-1]
        for i, p in enumerate(pts):
            c = curva_da_aresta(pts[i - 1], p, None)
            if c and c[0] not in feitas:
                feitas.add(c[0])
                registra([m(x) for x in CURVAS[c[0]]])
        return [m(p) for p in pts]

    ps = [Polygon(anel(p.exterior), [anel(i) for i in p.interiors]) for p in partes(g)]
    return unary_union(ps)


def move(g, dx, dy=0):
    return afim(g, e=dx, f=dy)


def partes(g):
    if g.geom_type == "Polygon":
        return [g]
    return [p for p in g.geoms if p.geom_type == "Polygon"]


def curva_da_aresta(a, b, pref):
    ra, rb = REG.get(chave(a), []), REG.get(chave(b), [])
    ach = [(c, i / AMOSTRAS, j / AMOSTRAS) for c, i in ra for c2, j in rb if c == c2 and abs(i - j) == 1]
    if not ach and (ra or rb) and not (ra and rb):
        reg, solto, inv = (ra, b, False) if ra else (rb, a, True)
        for c, i in reg:
            p = cubica(CURVAS[c], i / AMOSTRAS)
            for j in (i - 1, i + 1):
                if 0 <= j <= AMOSTRAS:
                    q = cubica(CURVAS[c], j / AMOSTRAS)
                    l = math.dist(p, q)
                    s = ((solto[0] - p[0]) * (q[0] - p[0]) + (solto[1] - p[1]) * (q[1] - p[1])) / l / l
                    dd = abs((solto[0] - p[0]) * (q[1] - p[1]) - (solto[1] - p[1]) * (q[0] - p[0])) / l
                    if 0 < s < 1 and dd < 1e-3:
                        t0, t1 = i / AMOSTRAS, (i + s * (j - i)) / AMOSTRAS
                        ach.append((c, t1, t0) if inv else (c, t0, t1))
    if not ach:
        return None
    for x in ach:
        if x[0] == pref:
            return x
    return ach[0]


def trecho(c, t0, t1):
    def lerp(p, q, t):
        return (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t)

    def divide(c, t):
        a, b, d = lerp(c[0], c[1], t), lerp(c[1], c[2], t), lerp(c[2], c[3], t)
        e, f = lerp(a, b, t), lerp(b, d, t)
        g = lerp(e, f, t)
        return [c[0], a, e, g], [g, f, d, c[3]]
    if t0 > t1:
        return trecho(c, t1, t0)[::-1]
    if t1 < 1:
        c = divide(c, t1)[0]
    if t0 > 0:
        c = divide(c, t0 / t1)[1]
    return c


def anel_para_segmentos(pts):
    """Devolve [("L", p) | ("C", [4 pontos])] a partir do anel denso."""
    n = len(pts)
    ar, pref = [], None
    for i in range(n):
        x = curva_da_aresta(pts[i], pts[(i + 1) % n], pref)
        pref = x[0] if x else None
        ar.append(x)
    ini = 0
    for i in range(n):
        if ar[i] is None or ar[i - 1] is None or ar[i][0] != ar[i - 1][0]:
            ini = i
            break
    segs, i = [], 0
    while i < n:
        k = (ini + i) % n
        if ar[k] is None:
            segs.append(["L", pts[k], pts[(k + 1) % n]])
            i += 1
            continue
        c, t0, t1 = ar[k]
        j = i + 1
        while j < n:
            y = ar[(ini + j) % n]
            if y is None or y[0] != c or (y[2] - y[1]) * (t1 - t0) < 0:
                break
            t1 = y[2]
            j += 1
        segs.append(["C", trecho(CURVAS[c], t0, t1)])
        i = j
    # junta retas colineares e descarta migalhas
    lim = []
    for s in segs:
        if s[0] == "L" and math.dist(s[1], s[2]) < 0.8:
            continue
        if s[0] == "L" and lim and lim[-1][0] == "L" and colinear(lim[-1][1], s[1], s[2]):
            lim[-1][2] = s[2]
        else:
            lim.append(s)
    while len(lim) > 1 and lim[0][0] == "L" and lim[-1][0] == "L" and colinear(lim[-1][1], lim[0][1], lim[0][2]):
        lim[0][1] = lim[-1][1]
        lim.pop()
    return lim


def colinear(a, b, c):
    l = math.dist(a, c) or 1
    return abs((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / l < 0.25


def contornos(g):
    """Lista de contornos: externos no sentido horário, internos no anti-horário."""
    out = []
    for p in partes(g):
        if p.area < 60:
            continue
        for r, ext in [(p.exterior, True)] + [(i, False) for i in p.interiors]:
            if Polygon(r).area < 60:
                continue
            pts = list(r.coords)[:-1]
            if r.is_ccw == ext:
                pts = pts[::-1]
            out.append(anel_para_segmentos(pts))
    return out


# ---------------------------------------------------------------- traço
def traco(pts, v, h, r=0, ini="|", fim="|", ri=None, fecha=False):
    """Traço de espessura v (vertical) / h (horizontal) sobre a linha de centro.

    r: raio EXTERNO de cada canto (ou por ponto, no 3º valor). ini/fim: "|" reto, "/" pena a 45
    graus (a coordenada dada é a ponta), "H" corte horizontal, "V" vertical.
    """
    n = len(pts)
    p = [(a[0], a[1]) for a in pts]
    raio = [a[2] if len(a) > 2 else r for a in pts]
    m = n if fecha else n - 1
    dirs, esp = [], []
    for i in range(m):
        a, b = p[i], p[(i + 1) % n]
        l = math.dist(a, b)
        d = ((b[0] - a[0]) / l, (b[1] - a[1]) / l)
        dirs.append(d)
        s2 = d[1] * d[1]
        t = h + (v - h) * s2
        t *= 1 - 0.05 * 4 * s2 * (1 - s2)         # diagonais um pouco mais finas
        esp.append(t)
    esq, dir_ = [], []
    for i in range(n):
        if not fecha and i in (0, n - 1):
            k = 0 if i == 0 else m - 1
            d, t, c = dirs[k], esp[k], (ini if i == 0 else fim)
            q = p[i]
            nrm = (-d[1], d[0])
            if c == "/":
                corte = (1, 1)
                s = 1 if i == 0 else -1
                q = (q[0] + d[0] * s * t / 2, q[1] + d[1] * s * t / 2)
            elif c == "H":
                corte = (1, 0)
            elif c == "V":
                corte = (0, 1)
            else:
                corte = nrm
            for lado, s in ((esq, 1), (dir_, -1)):
                b = (p[i][0] + nrm[0] * s * t / 2, p[i][1] + nrm[1] * s * t / 2)
                lado.append(cruza(b, d, q, corte))
            continue
        a, b = (i - 1) % m if fecha else i - 1, i
        da, db, ta, tb = dirs[a], dirs[b], esp[a], esp[b]
        gira = da[0] * db[1] - da[1] * db[0]
        R = raio[i]
        inn = max(R - (ta + tb) / 2, (ri if ri is not None else 0.34 * h)) if R else 0
        for lado, s in ((esq, 1), (dir_, -1)):
            pa = (p[i][0] - da[1] * s * ta / 2, p[i][1] + da[0] * s * ta / 2)
            pb = (p[i][0] - db[1] * s * tb / 2, p[i][1] + db[0] * s * tb / 2)
            x = cruza(pa, da, pb, db)
            lado.append((x[0], x[1], inn if gira * s > 0 else R))
    if fecha:
        a, b = poli(esq), poli(dir_)
        return a.difference(b) if a.area > b.area else b.difference(a)
    return poli(esq + dir_[::-1])


def caixa(x0, y0, x1, y1):
    return poli([(x0, y0), (x1, y0), (x1, y1), (x0, y1)])


# ---------------------------------------------------------------- glifos
class Desenho:
    def __init__(self, v, h, V, H, peso=400):
        self.v, self.h, self.V, self.H = v, h, V, H
        self.t = (v - 78) / 32          # 0 no Regular, 1 no SemiBold

    def L(self, a, b):
        return a + (b - a) * self.t

    # peças comuns -------------------------------------------------
    def canto_ch(self, xb, yt, c, v, h):
        """Dois pontos do chanfro superior direito (c medido no contorno externo)."""
        k = max(c - 0.293 * (v + h) / 2, 12)
        return [(xb - k, yt, 46), (xb, yt - k, 46)]

    def anel(self, x0, y0, x1, y1, v, h, r, c=0, rs=None):
        a, b, lo, hi = x0 + v / 2, x1 - v / 2, y0 + h / 2, y1 - h / 2
        tr = self.canto_ch(b, hi, c, v, h) if c else [(b, hi, r)]
        return traco([(a, hi, r)] + tr + [(b, lo, r), (a, lo, r)], v, h, fecha=True)

    def pingo(self, cx, y0, s=None):
        s = s or self.L(98, 124)
        c = s * 0.40
        return poli([(cx - s / 2, y0), (cx + s / 2, y0), (cx + s / 2, y0 + s - c),
                     (cx + s / 2 - c, y0 + s), (cx - s / 2, y0 + s)])

    def barra(self, x0, x1, y, h=None, ini="/", fim="/"):
        h = h or self.h
        return traco([(x0, y), (x1, y)], h, h, ini=ini, fim=fim)

    @property
    def R(self):
        return self.L(186, 196)

    @property
    def C(self):
        return self.L(112, 122)

    @property
    def wo(self):
        return self.L(464, 490)

    # minúsculas ---------------------------------------------------
    def lc(self):
        v, h, L, R, C, w = self.v, self.h, self.L, self.R, self.C, self.wo
        yt, yb = XH + OS - h / 2, -OS + h / 2      # formas soltas: com ultrapassagem
        zt, zb = XH - h / 2, h / 2                 # formas presas à haste: rente, sem degrau
        xa, xb = v / 2, w - v / 2
        g = {}
        pe = lambda x0, y0, y1: caixa(x0, y0, x0 + v, y1)
        ch = lambda x=xb, y=yt: self.canto_ch(x, y, C, v, h)

        g["o"] = self.anel(0, -OS, w, XH + OS, v, h, R, C)
        # e: a barra encontra o chanfro num canto vivo, a cauda é a ponta da pena
        hm = h * 0.94
        ye = L(262, 262)
        g["e"] = une(
            traco([(xb, ye - hm / 2)] + ch()[::-1] + [(xa, yt, R), (xa, yb, R), (w - L(12, 8), yb)], v, h, fim="/"),
            self.barra(xa, w - v * .5, ye, hm, "|", "|"))
        # a: bandeira de pena, chanfro no ombro e bojo baixo
        wa = w - L(14, 14)
        xr, ya = wa - v / 2, L(278, 280)
        g["a"] = une(
            traco([(L(22, 14), yt)] + ch(xr) + [(xr, 0)], v, h, ini="/"),
            traco([(xr, ya), (xa, ya, L(150, 156)), (xa, hm / 2, L(150, 156)), (xr, hm / 2)], v, hm))
        wn = w - L(18, 16)
        xn = wn - v / 2
        g["n"] = une(pe(0, 0, XH), traco([(xa, zt), (xn, zt, R), (xn, 0)], v, h),
                     self.quina(v, zt - h / 2, 1, -1))
        g["h"] = une(g["n"], pe(0, 0, ASC))
        wm = L(700, 752)
        x2, x3 = wm / 2, wm - v / 2
        Rm = L(150, 158)
        g["m"] = une(pe(0, 0, XH), traco([(xa, zt), (x2, zt, Rm), (x2, 0)], v, h),
                     caixa(x2 - v / 2, 0, x2 + v / 2, XH), traco([(xa, zt), (x3, zt, Rm), (x3, 0)], v, h),
                     self.quina(v, zt - h / 2, 1, -1), self.quina(x2 + v / 2, zt - h / 2, 1, -1))
        g["u"] = une(pe(wn - v, 0, XH), traco([(xa, XH), (xa, zb, R), (xn, zb)], v, h),
                     self.quina(wn - v, zb + h / 2, -1, 1))
        wr = L(322, 344)
        g["r"] = une(pe(0, 0, XH), traco([(xa, 0), (xa, zt, L(150, 150)), (wr, zt)], v, h, fim="/"),
                     caixa(0, XH - h, 160, XH))
        g["d"] = une(pe(w - v, 0, ASC), traco([(xb, zt), (xa, zt, R), (xa, zb, R), (xb, zb)], v, h))
        g["b"] = une(pe(0, 0, ASC), traco([(xa, zt)] + ch(xb, zt) + [(xb, zb, R), (xa, zb)], v, h))
        g["p"] = une(pe(0, DESC, XH), traco([(xa, zt)] + ch(xb, zt) + [(xb, zb, R), (xa, zb)], v, h))
        g["q"] = une(pe(w - v, DESC, XH), traco([(xb, zt), (xa, zt, R), (xa, zb, R), (xb, zb)], v, h))
        yg = DESC - 6 + h / 2
        g["g"] = une(caixa(w - v, 0, w, XH), traco([(xb, zt), (xa, zt, R), (xa, zb, R), (xb, zb)], v, h),
                     traco([(xb, 60), (xb, yg, L(150, 156)), (L(34, 30), yg)], v, h, fim="/"))
        g["y"] = une(caixa(wn - v, 0, wn, XH), traco([(xa, XH), (xa, zb, R), (xn, zb)], v, h),
                     traco([(xn, 60), (xn, yg, L(150, 156)), (L(34, 30), yg)], v, h, fim="/"))
        wc = w - L(40, 36)
        g["c"] = traco([(wc, yt), (xa, yt, R), (xa, yb, R), (wc + 6, yb)], v, h, ini="/", fim="/")
        # f e t: travessão em paralelogramo
        xf = L(76, 66) + v / 2
        g["f"] = une(traco([(xf, 0), (xf, ASC - h / 2, L(150, 156)), (L(322, 344), ASC - h / 2)], v, h, fim="/"),
                     self.barra(0, L(312, 336), XH - h / 2))
        g["t"] = une(traco([(xf, XH + L(136, 140)), (xf, yb, L(150, 156)), (L(338, 362), yb)], v, h, ini="/", fim="/"),
                     self.barra(0, L(322, 346), XH - h / 2))
        g["dotlessi"] = pe(0, 0, XH)
        dy = XH + L(76, 72)
        g["i"] = une(g["dotlessi"], self.pingo(v / 2, dy))
        xj = L(118, 112) + v / 2
        g["j"] = une(traco([(xj, XH), (xj, yg, L(150, 156)), (0, yg)], v, h, fim="/"), self.pingo(xj, dy))
        g["l"] = traco([(xa, ASC), (xa, yb, L(136, 146)), (L(214, 236), yb)], v, h, fim="/")
        g["k"] = une(pe(0, 0, ASC), self.braco_perna(v, h, XH, L(446, 482), L(178, 170), L(212, 212)))
        ws = L(418, 446)
        g["s"] = self.esse(ws, XH, v * .97, h, L(150, 156), 34)
        wv = L(466, 500)
        g["v"] = self.vale(0, wv, XH, v, h)
        ww = L(706, 762)
        g["w"] = self.dablio(ww, XH, v * .95, h, 0.90)
        g["x"] = self.xis(L(450, 490), L(436, 476), XH, v, h)
        g["z"] = self.ze(L(410, 436), XH, v, h)
        return g

    def quina(self, x, y, sx, sy, r=None):
        """Preenche o canto interno entre haste e arco com curva curta (junta fundida)."""
        r = r or self.L(38, 34)
        pts = [(x, y), (x + sx * r, y), (x, y + sy * r)]
        a, b = pts[1], pts[2]
        c = registra([a, (a[0] - sx * r * .6, a[1]), (b[0], b[1] - sy * r * .6), b])
        g = Polygon([(x - sx * 6, y + -sy * 6), (a[0], y - sy * 6)] + c + [(x - sx * 6, b[1])])
        return g

    def braco_perna(self, v, h, alto, w, y0, yj):
        """Braço reto a caminho da haste e perna que dobra para a vertical."""
        t = v * .97
        topo = (w - t * .72, alto)
        base = (v * .55, y0)
        braco = traco([topo, base], t, t * .92, ini="H")
        braco = braco.intersection(caixa(v * .5, -50, w * 2, alto))
        f = 0.36
        sx, sy = base[0] + (topo[0] - base[0]) * f, base[1] + (topo[1] - base[1]) * f
        xk = w - t / 2 + 6
        perna = traco([(sx, sy), (xk, yj, self.L(120, 126)), (xk, 0)], t, t * .92)
        return une(braco, perna)

    def esse(self, w, alto, v, h, r, incl):
        yt, yb, ym = alto + OS - h / 2, -OS + h / 2, alto / 2 + 4
        xa, xb = v / 2 + 6, w - v / 2
        return traco([(w - 12, yt), (xa, yt, r), (xa, ym + incl, r), (xb, ym - incl, r), (xb, yb, r), (0, yb)],
                     v, h, ini="/", fim="/")

    def diag(self, x0, y0, x1, y1, t):
        """Diagonal de corte horizontal; x0/x1 são centros nas alturas dadas."""
        return traco([(x0, y0), (x1, y1)], t, t * .9, ini="H", fim="H")

    def larg_h(self, dx, dy, t):
        """Largura horizontal do corte de uma diagonal."""
        l = math.hypot(dx, dy)
        s2 = (dy / l) ** 2
        e = (t * .9 + t * .1 * s2) * (1 - 0.2 * s2 * (1 - s2))
        return e / (dy / l)

    def vale(self, x0, x1, alto, v, h, base=0):
        m, e = (x0 + x1) / 2, self.larg_h((x1 - x0) / 2 - v * .8, alto, v)
        k = v * .13
        return une(self.diag(x0 + e / 2, alto, m - k, base, v), self.diag(x1 - e / 2, alto, m + k, base, v))

    def dablio(self, w, alto, v, h, meio):
        e = self.larg_h(w * .2, alto, v)
        k = v * .10
        a, c = w * .27, w * .73
        return une(self.diag(e / 2, alto, a - k, 0, v), self.diag(w / 2 - k, alto * meio, a + k, 0, v),
                   self.diag(w / 2 + k, alto * meio, c - k, 0, v), self.diag(w - e / 2, alto, c + k, 0, v))

    def xis(self, wb, wt, alto, v, h):
        e = self.larg_h(wb - v * 1.2, alto, v)
        d = (wb - wt) / 2
        return une(self.diag(e / 2, 0, wb - d - e / 2, alto, v), self.diag(wb - e / 2, 0, d + e / 2, alto, v))

    def ze(self, w, alto, v, h):
        e = v * 1.28
        return une(self.barra(4, w - 8, alto - h / 2, h, "/", "|"), self.barra(0, w, h / 2, h, "|", "/"),
                   poli([(w - 8 - e, alto - h - 1), (w - 8, alto - h - 1), (e, h + 1), (0, h + 1)]),
                   caixa(w - 8 - e, alto - h - 3, w - 8, alto - h / 2), caixa(0, h / 2, e, h + 3))

    # maiúsculas ---------------------------------------------------
    def uc(self):
        v, h, L = self.V, self.H, self.L
        R, C = L(218, 228), L(140, 152)
        yt, yb = CAP + OS - h / 2, -OS + h / 2
        ft, fb = CAP - h / 2, h / 2
        hm = h * .95
        xa = v / 2
        g = {}
        pe = lambda x0, y0=0, y1=CAP: caixa(x0, y0, x0 + v, y1)

        wA = L(628, 664)
        e = self.larg_h(wA * .38, CAP, v)
        k = v * .16
        ab = L(196, 190)
        fx = lambda y: e / 2 + (wA / 2 - k - e / 2) * y / CAP
        g["A"] = une(self.diag(e / 2, 0, wA / 2 - k, CAP, v), self.diag(wA - e / 2, 0, wA / 2 + k, CAP, v),
                     self.barra(fx(ab), wA - fx(ab), ab, hm, "|", "|"))
        w = L(540, 572)
        xb, ym = w - v / 2, L(368, 368)
        xc = xb - L(26, 24)
        rb = L(170, 176)
        g["B"] = une(pe(0), traco([(xa, CAP - hm / 2)] + self.canto_ch(xc, CAP - hm / 2, C * .8, v, h) + [(xc, ym, 120), (xa, ym)], v, hm),
                     traco([(xa, ym), (xb, ym, rb), (xb, fb, rb), (xa, fb)], v, h))
        w = L(560, 586)
        g["C"] = traco([(w, yt), (xa, yt, R), (xa, yb, R), (w + 4, yb)], v, h, ini="/", fim="/")
        w = L(582, 612)
        xb = w - v / 2
        g["D"] = une(pe(0), traco([(xa, ft)] + self.canto_ch(xb, ft, C, v, h) + [(xb, fb, R), (xa, fb)], v, h))
        w = L(488, 512)
        Rf = L(176, 186)
        yF = L(366, 364)
        g["E"] = une(traco([(w, ft), (xa, ft, Rf), (xa, fb), (w + 8, fb)], v, h, ini="/", fim="/"),
                     self.barra(xa, w - L(42, 38), yF, hm, "|", "/"))
        g["F"] = une(traco([(w + 4, ft), (xa, ft, Rf), (xa, 0)], v, h, ini="/"),
                     self.barra(xa, w - L(46, 42), yF - 24, hm, "|", "/"))
        w = L(596, 626)
        xb = w - v / 2
        g["G"] = traco([(w - 18, yt), (xa, yt, R), (xa, yb, R), (xb, yb, L(120, 120)), (xb, L(322, 322)),
                        (L(330, 330), L(322, 322))], v, h, ini="/", fim="/")
        w = L(580, 612)
        g["H"] = une(pe(0), pe(w - v), caixa(xa, 362 - hm / 2, w - xa, 362 + hm / 2))
        g["I"] = pe(0)
        w = L(440, 470)
        g["J"] = traco([(w - xa, CAP), (w - xa, yb, L(190, 200)), (0, yb)], v, h, fim="/")
        g["K"] = une(pe(0), self.braco_perna(v, h, CAP, L(572, 614), L(222, 214), L(268, 268)))
        g["L"] = traco([(xa, CAP), (xa, fb), (L(456, 478), fb)], v, h, fim="/")
        w = L(712, 762)
        e = v * 1.12
        yv = L(214, 196)
        k = v * .13
        g["M"] = une(pe(0), pe(w - v), self.diag(e / 2, CAP, w / 2 - k, yv, v * .93), self.diag(w - e / 2, CAP, w / 2 + k, yv, v * .93))
        w = L(596, 632)
        e = v * 1.16
        g["N"] = une(pe(0), pe(w - v), poli([(0, CAP), (e, CAP), (w, 0), (w - e, 0)]))
        w = L(618, 648)
        g["O"] = self.anel(0, -OS, w, CAP + OS, v, h, R, C)
        w2 = L(530, 562)
        xb = w2 - v / 2
        yp = L(284, 278)
        g["P"] = une(pe(0), traco([(xa, ft)] + self.canto_ch(xb, ft, C * .9, v, h) + [(xb, yp, L(176, 180)), (xa, yp)], v, h))
        g["Q"] = une(g["O"], traco([(w * .56, L(196, 210)), (w + L(18, 22), L(-52, -58))], v * .92, v * .86, ini="H", fim="H"))
        yr = L(306, 302)
        w3 = L(560, 594)
        x3 = w3 - v / 2
        g["R"] = une(pe(0), traco([(xa, ft)] + self.canto_ch(xb, ft, C * .9, v, h) + [(xb, yr, L(170, 174)), (xa, yr)], v, h),
                     traco([(L(268, 262), yr + 6), (x3, L(172, 168), L(120, 126)), (x3, 0)], v * .98, v * .92, ini="H"))
        g["S"] = self.esse(L(532, 562), CAP, v, h, L(190, 196), 42)
        w = L(556, 584)
        g["T"] = une(self.barra(0, w, ft, h), pe(w / 2 - v / 2, 0, CAP - h / 2))
        w = L(586, 616)
        g["U"] = traco([(xa, CAP), (xa, yb, R), (w - xa, yb, R), (w - xa, CAP)], v, h)
        g["V"] = self.vale(0, L(620, 660), CAP, v, h)
        g["W"] = self.dablio(L(888, 950), CAP, v * .95, h, 0.84)
        g["X"] = self.xis(L(604, 648), L(576, 620), CAP, v, h)
        w = L(588, 626)
        e = self.larg_h(w * .5 - v * .5, 400, v)
        k = v * .06
        g["Y"] = une(self.diag(e / 2, CAP, w / 2 - k, 290, v), self.diag(w - e / 2, CAP, w / 2 + k, 290, v), pe(w / 2 - v / 2, 0, 330))
        g["Z"] = self.ze(L(536, 566), CAP, v, h)
        return g

    # algarismos (caixa única, tabulares) --------------------------
    def num(self):
        v, h, L = self.V * .97, self.H * .97, self.L
        w = L(464, 484)
        R, C = L(180, 188), L(118, 128)
        yt, yb = CAP + OS - h / 2, -OS + h / 2
        ft, fb = CAP - h / 2, h / 2
        xa, xb = v / 2, w - v / 2
        g = {}
        g["zero"] = une(self.anel(0, -OS, w, CAP + OS, v, h, R, C), self.pingo(w / 2, CAP / 2 - L(47, 53), L(94, 106)))
        xs = L(236, 244)
        e = xs - v / 2
        g["one"] = une(caixa(e, 0, xs + v / 2, CAP),
                       poli([(e + 1, CAP), (e, CAP), (L(48, 38), CAP - L(118, 126)), (L(48, 38), CAP - L(118, 126) - v * 1.28), (e + 1, CAP - v * 1.28)]),
                       self.barra(L(30, 22), w - L(14, 8), fb, h))
        ex = xb - 4
        g["two"] = une(traco([(8, yt), (ex, yt, R), (ex, L(452, 452), L(150, 160)), (v * .74, 0)], v, h, ini="/", fim="H"),
                       self.barra(v * 1.1, w + 4, fb, h, "|", "/"))
        ym = L(364, 364)
        x3 = xb - L(18, 18)
        g["three"] = une(traco([(14, yt), (x3, yt, L(166, 170)), (x3, ym, L(140, 140)), (L(140, 130), ym)], v, h, ini="/", fim="/"),
                         traco([(L(150, 140) + h, ym), (xb, ym, L(166, 170)), (xb, yb, L(166, 170)), (0, yb)], v, h, fim="/"))
        xs = L(360, 366)
        y4 = L(164, 166)
        a, b = xs - v / 2, xs + v / 2
        e = v * 1.06
        topo = a + v * .06
        corpo = poli([(a, 0), (b, 0), (b, CAP), (topo, CAP), (0, y4 + h * .62), (0, y4 - h / 2), (a, y4 - h / 2)])
        yi = y4 + h / 2
        m = (CAP - y4 - h * .62) / topo
        xi = e - (yi - y4 - h * .62) / m * -1
        g["four"] = une(corpo.difference(poli([(xi, yi), (a, yi), (a, yi + (a - xi) * m)])), self.barra(a, w + 14, y4, h, "|", "/"))
        y5 = L(402, 400)
        g["five"] = une(traco([(w - 8, ft), (xa + 12, ft), (xa + 12, y5 - h / 2)], v, h, ini="/"),
                        traco([(xa, y5), (xb, y5, R), (xb, yb, R), (0, yb)], v, h, fim="/"))
        y6 = L(398, 398)
        xm = w / 2                              # laços fechados: dois traços que se sobrepõem
        g["six"] = une(traco([(w - 22, yt), (xa, yt, R), (xa, yb, R), (xm, yb)], v, h, ini="/"),
                       traco([(xm - 9, yb), (xb, yb, R)] + self.canto_ch(xb, y6, C * .9, v, h)[::-1] + [(xa, y6)], v, h))
        e = v * 1.12
        g["seven"] = une(self.barra(4, w - 4, ft, h, "/", "|"),
                         poli([(w - 4 - e, CAP - h * .9), (w - 4, CAP - h * .9), (w - 4, CAP - h), (L(132, 134) + e, 0), (L(132, 134), 0), (w - 4 - e, CAP - h)]))
        d = L(18, 18)
        y8 = L(368, 368)
        g["eight"] = une(self.anel(d, y8 - h / 2, w - d, CAP + OS, v, h * .97, L(150, 156), C * .9),
                         self.anel(0, -OS, w, y8 + h / 2, v, h, L(166, 172)))
        y9 = CAP - y6
        g["nine"] = une(traco([(xb, y9), (xa, y9, R), (xa, yt, R), (xm, yt)], v, h),
                        traco([(xm - 9, yt)] + self.canto_ch(xb, yt, C, v, h) + [(xb, yb, R), (22, yb)], v, h, fim="/"))
        return g

    # acentos: desenhados com a base em y = 0 e centro em x = 0 ----
    def ac(self):
        L = self.L
        a = L(112, 118)
        e = L(84, 112)
        g = {}
        g["agudo"] = poli([(-e * .72, 0), (e * .22, 0), (e * .22 + a * .72, a), (e * .22 + a * .72 - e * 1.12, a)])
        g["grave"] = afim(g["agudo"], a=-1)
        x, a, e = L(150, 172), L(108, 116), L(92, 120)
        g["circ"] = poli([(-x, 0), (-L(44, 58), a), (L(44, 58), a), (x, 0), (x - e, 0), (0, a * L(.62, .56)), (e - x, 0)])
        # til em zigue-zague: precisa das duas subidas para não virar grave em tamanho pequeno
        t, x, b = L(62, 76), L(160, 176), L(62, 60)
        g["til"] = move(traco([(-x, 0), (-x * .45, b, 60), (x * .45, 0, 60), (x, b)], t, t, ini="V", fim="V"), 0, t * .5)
        s = L(88, 106)
        x = L(88, 100)
        g["trema"] = une(self.pingo(-x, 4, s), self.pingo(x, 4, s))
        # cedilha: desce da letra, vira e termina em pena
        t = L(60, 74)
        g["ced"] = traco([(L(20, 20), 30), (L(20, 20), -190 + t / 2, 84), (L(-88, -96), -190 + t / 2)], t, t * .95, fim="/")
        return g


def reduz(P, e, metodo, nome, ganho=1.0):
    """Versão menor de um glifo, redesenhada com traço compensado (não só encolhida)."""
    q = Desenho(P.v / e * ganho, P.h / e * ganho, P.V / e * ganho, P.H / e * ganho)
    q.t = P.t
    return afim(getattr(q, metodo)()[nome], a=e, d=e)


def simbolos(D, lc, uc, num):
    v, h, V, H, L = D.v, D.h, D.V, D.H, D.L
    g = {}
    s = L(112, 138)
    dot = lambda x=0, y=0: D.pingo(x, y, s)
    virg = lambda x=0, y=0: poli([(x - s / 2, y + s), (x - s / 2, y + s * .02), (x - s * .04, y + s * .02), (x - s * .40, y - s * .72),
                                  (x + s * .06, y - s * .72), (x + s / 2, y + s * .16), (x + s / 2, y + s * .6), (x + s * .1, y + s)])
    g["period"] = dot()
    g["comma"] = virg()
    g["colon"] = une(dot(), dot(0, XH - s - 20))
    g["semicolon"] = une(virg(), dot(0, XH - s - 20))
    g["exclam"] = une(dot(), poli([(-V * .54, CAP), (V * .54, CAP), (V * .42, 214), (-V * .42, 214)]))
    w = L(430, 456)
    g["question"] = une(traco([(0, CAP + OS - H / 2), (w - V / 2, CAP + OS - H / 2, L(180, 188)), (w - V / 2, 430, L(130, 140)),
                               (w * .47, 318, 60), (w * .47, 208)], V, H, ini="/"), dot(w * .47))
    q = lambda x: poli([(x - V * .46, CAP + 10), (x + V * .46, CAP + 10), (x + V * .34, 440), (x - V * .34, 440)])
    g["quotesingle"] = q(0)
    g["quotedbl"] = une(q(0), q(V * 1.62))
    # parênteses, colchetes, chaves
    t, u = L(74, 98), L(66, 86)
    yb, yt = -130, 780
    g["parenleft"] = traco([(L(214, 236), yt), (t / 2, yt - L(190, 200), 210), (t / 2, yb + L(190, 200), 210), (L(214, 236), yb)], t, u, ini="H", fim="H")
    g["parenright"] = afim(g["parenleft"], a=-1)
    g["bracketleft"] = traco([(L(206, 226), yt - u / 2), (t / 2, yt - u / 2), (t / 2, yb + u / 2), (L(206, 226), yb + u / 2)], t, u)
    g["bracketright"] = afim(g["bracketleft"], a=-1)
    ch = L(82, 84)
    x = ch + t / 2
    g["braceleft"] = une(traco([(L(262, 286), yt - u / 2), (x, yt - u / 2, 110), (x, 325 + 60), (x - ch, 325)], t, u),
                         traco([(L(262, 286), yb + u / 2), (x, yb + u / 2, 110), (x, 325 - 60), (x - ch, 325)], t, u))
    g["braceleft"] = g["braceleft"].intersection(caixa(L(14, 14), -300, 900, 900))
    g["braceright"] = afim(g["braceleft"], a=-1)
    g["slash"] = traco([(0, -110), (L(330, 350), 780)], L(76, 100), 60, ini="H", fim="H")
    g["backslash"] = afim(g["slash"], a=-1)
    g["bar"] = caixa(0, -190, L(72, 94), 820)
    g["underscore"] = caixa(0, -150, 520, -150 + u)
    # sinais matemáticos: eixo na altura das maiúsculas
    m = L(68, 90)
    c, W = 350, L(440, 456)
    bar = lambda y, w=W, t=m: caixa(0, y - t / 2, w, y + t / 2)
    mais = lambda y, w=W: une(bar(y, w), caixa(w / 2 - m * .53, y - w / 2, w / 2 + m * .53, y + w / 2))
    g["plus"] = mais(c)
    g["hyphen"] = D.barra(0, L(286, 306), 268, L(72, 94))
    g["minus"] = bar(c)
    g["endash"] = D.barra(0, 500, 268, L(72, 94))
    g["emdash"] = D.barra(0, 860, 268, L(72, 94))
    g["equal"] = une(bar(c + L(84, 92)), bar(c - L(84, 92)))
    g["plusminus"] = une(mais(c + 58, L(420, 436)), bar(c - 266 + m / 2, L(420, 436)))
    k = L(158, 166)
    xx = lambda k: une(traco([(-k, -k), (k, k)], m, m), traco([(-k, k), (k, -k)], m, m))
    g["multiply"] = move(xx(k), 0, c)
    ds = L(96, 116)
    g["divide"] = une(bar(c), D.pingo(W / 2, c + L(92, 96), ds), D.pingo(W / 2, c - L(92, 96) - ds, ds))
    men = lambda y, a=L(178, 184): traco([(W - 20, y + a), (L(46, 60), y), (W - 20, y - a)], m, m)
    g["less"] = men(c).intersection(caixa(-200, 0, W - 26, 800))
    g["greater"] = afim(g["less"], a=-1)
    base = bar(c - 286 + m / 2, W - 26)
    g["lessequal"] = une(move(g["less"], 0, 62), base)
    g["greaterequal"] = afim(g["lessequal"], a=-1)
    til = traco([(0, -L(38, 40)), (W * .28, L(38, 40), 110), (W * .72, -L(38, 40), 110), (W, L(38, 40))], m, m, ini="V", fim="V")
    g["asciitilde"] = move(til, 0, c)
    g["approxequal"] = une(move(til, 0, c + L(92, 98)), move(til, 0, c - L(92, 98)))
    g["asciicircum"] = traco([(0, 420), (L(180, 190), 690), (L(360, 380), 420)], m * 1.05, m, ini="H", fim="H")
    g["radical"] = traco([(-30, 330), (L(96, 100), 330), (L(206, 214), 8), (L(330, 344), 790 - m / 2), (L(640, 660), 790 - m / 2)], m * 1.08, m, fim="/")
    g["angle"] = une(traco([(L(520, 540), m / 2), (L(60, 74), m / 2), (L(430, 450), 520)], m, m, ini="/", fim="H"))
    # número, moeda, arroba, e comercial
    a = L(66, 86)
    inc = 60
    W2 = L(560, 590)
    x1, x2 = W2 * .33, W2 * .67
    g["numbersign"] = une(*[traco([(x - inc, 0), (x + inc, CAP)], a, a, ini="H", fim="H") for x in (x1, x2)],
                          D.barra(14, W2, 472, a * .92), D.barra(0, W2 - 14, 228, a * .92))
    w = L(516, 540)
    s_ = D.esse(w, CAP, V * .95, H * .92, L(180, 186), 40)
    g["dollar"] = une(s_, caixa(w / 2 - a * .5, CAP - 20, w / 2 + a * .5, CAP + 94), caixa(w / 2 - a * .5, -94, w / 2 + a * .5, 20))
    o = lambda x, y: D.anel(x, y, x + L(250, 268), y + L(306, 312), L(64, 82), L(56, 70), 104, 62)
    g["percent"] = une(o(0, CAP + OS - L(306, 312)), o(L(430, 452), -OS), traco([(L(196, 200), 0), (L(484, 520), CAP)], L(64, 82), 60, ini="H", fim="H"))
    ap = L(66, 58)
    xe = L(424, 468) - V / 2
    meio = lambda f: (xe + (V / 2 - xe) * f, 480 - 180 * f)
    g["ampersand"] = une(
        traco([(L(622, 674) - V * .62, 0), (ap + V / 2, 486, 90), (ap + V / 2, 590)], V * .95, V * .9, ini="H"),
        traco([(ap + V / 2, 570), (ap + V / 2, CAP + OS - H / 2, 150), (xe, CAP + OS - H / 2, 150), (xe, 480, 110), meio(.30)], V * .95, H * .95),
        traco([meio(.24), (V / 2, 300, 130), (V / 2, -OS + H / 2, 170), (L(500, 524), -OS + H / 2, L(170, 176)), (L(500, 524), 330)], V * .95, H * .95))
    t1, t2 = L(62, 78), L(54, 66)
    W3, Y0, Y1 = L(880, 920), -150, 716
    g["at"] = une(
        traco([(W3 - 170, Y0 + t2 / 2), (t1 / 2, Y0 + t2 / 2, 300), (t1 / 2, Y1 - t2 / 2, 300)] + D.canto_ch(W3 - t1 / 2, Y1 - t2 / 2, 200, t1, t2)
              + [(W3 - t1 / 2, 120 + t2 / 2, 130), (L(640, 672), 120 + t2 / 2), (L(640, 672), 486)], t1, t2, ini="/"),
        traco([(L(640, 672), 486 - t2 / 2), (L(228, 230) + t1 / 2, 486 - t2 / 2, 130), (L(228, 230) + t1 / 2, 120 + t2 / 2, 130),
               (L(640, 672), 120 + t2 / 2)], t1, t2))
    g["asterisk"] = move(une(*[afim(traco([(0, -L(150, 156)), (0, L(150, 156))], L(66, 84), 60), math.cos(r), -math.sin(r), math.sin(r), math.cos(r))
                               for r in (0, math.pi / 3, -math.pi / 3)]), 0, 556)
    g["grave_"] = None
    # tipográficos
    g["periodcentered"] = dot(0, 290)
    g["bullet"] = D.pingo(0, 350 - L(110, 120), L(220, 240))
    g["ellipsis"] = une(dot(0), dot(L(250, 270)), dot(L(500, 540)))
    qr = virg(0, CAP - s + 14)
    ql = afim(virg(0, 0), a=-1, d=-1, f=CAP + 14 - s * .72)
    dq = s * 1.42
    g["quoteright"], g["quoteleft"] = qr, ql
    g["quotedblright"], g["quotedblleft"] = une(qr, move(qr, dq)), une(ql, move(ql, dq))
    g["degree"] = D.anel(0, CAP + OS - L(268, 280), L(268, 280), CAP + OS, L(62, 78), L(58, 72), 116, 62)
    e = .60
    g["ordfeminine"] = une(move(reduz(D, e, "lc", "a", .80), 0, CAP - XH * e), caixa(0, 288, L(270, 286), 288 + L(48, 60)))
    g["ordmasculine"] = une(move(reduz(D, e, "lc", "o", .80), 0, CAP - XH * e), caixa(0, 288, L(278, 294), 288 + L(48, 60)))
    for n, b in (("twosuperior", "two"), ("threesuperior", "three")):
        g[n] = move(reduz(D, .58, "num", b, .80), 0, CAP - CAP * .58)
    g["mu"] = une(lc["u"], caixa(0, DESC, v, 200))
    # O e o cortados; o símbolo de diâmetro é redondo e com corte a 45 graus
    b = uc["O"].bounds
    cx, f = (b[0] + b[2]) / 2, L(60, 78)
    g["Oslash"] = une(uc["O"], traco([(cx - L(326, 344), -52), (cx + L(326, 344), CAP + 52)], f, f, ini="H", fim="H"))
    b = lc["o"].bounds
    cx, f = (b[0] + b[2]) / 2, L(54, 68)
    g["oslash"] = une(lc["o"], traco([(cx - L(256, 270), -50), (cx + L(256, 270), XH + 50)], f, f, ini="H", fim="H"))
    Rr, f = L(262, 270), L(64, 84)
    circ = lambda r: poli([(-r, -r, r), (r, -r, r), (r, r, r), (-r, r, r)])
    global QUADRA
    guarda, QUADRA = QUADRA, 1.0
    g["uni2300"] = move(une(circ(Rr).difference(circ(Rr - f)), traco([(-L(276, 288), -L(276, 288)), (L(276, 288), L(276, 288))], f, f)), 0, 350)
    QUADRA = guarda
    # setas
    f, A, q = L(70, 92), L(300, 310), L(170, 178)
    seta = une(caixa(-A, -f / 2, A - f * .6, f / 2), traco([(A - q - f * .7, q), (A - f * .7, 0), (A - q - f * .7, -q)], f, f))
    for n, r in (("arrowright", 0), ("arrowup", 90), ("arrowleft", 180), ("arrowdown", 270)):
        co, si = round(math.cos(math.radians(r))), round(math.sin(math.radians(r)))
        g[n] = move(afim(seta, co, -si, si, co), 0, 350)
    g["grave"] = move(D.ac()["grave"], 0, 590)
    g.pop("grave_")
    return g


# ---------------------------------------------------------------- espaçamento
# (esquerda, direita) no Regular; o SemiBold desconta APERTO.
APERTO = 10
RETO, CURVO, PENA, DIAG = 74, 52, 24, 14
LADOS = {
    **dict.fromkeys("HIMNU", (RETO + 4, RETO + 4)), **dict.fromkeys("BDPR", (RETO + 4, CURVO - 6)),
    "O": (CURVO, CURVO), "Q": (CURVO, CURVO - 34), **dict.fromkeys("AVXY", (DIAG, DIAG)), "W": (DIAG + 2, DIAG + 2),
    "C": (CURVO, PENA), "G": (CURVO, RETO - 6), "E": (RETO + 2, PENA + 4), "F": (RETO + 2, PENA - 4), "L": (RETO + 4, PENA - 2),
    "J": (PENA, RETO), "K": (RETO + 4, 40), "R": (RETO + 4, 48), "S": (38, 42), "T": (PENA, PENA), "Z": (36, PENA + 4),
    **dict.fromkeys("nhmu", (RETO - 4, RETO - 8)), "u": (RETO - 8, RETO - 4), "o": (CURVO - 4, CURVO - 4),
    **dict.fromkeys("bp", (RETO - 4, CURVO - 4)), **dict.fromkeys("dq", (CURVO - 4, RETO - 4)), "g": (CURVO - 4, RETO - 4),
    "a": (40, RETO - 6), "c": (CURVO - 4, PENA - 2), "e": (CURVO - 4, 34), "f": (20, 0), "t": (20, PENA), "r": (RETO - 4, 4),
    "s": (34, 38), "k": (RETO - 4, 40), "l": (RETO - 4, PENA), "i": (RETO - 4, RETO - 4), "j": (-52, RETO - 4),
    "y": (RETO - 8, RETO - 4), **dict.fromkeys("vx", (DIAG, DIAG)), "w": (DIAG + 2, DIAG + 2), "z": (32, PENA + 4),
}
LADOS_SIMB = {
    "period": 50, "comma": 46, "colon": 56, "semicolon": 52, "exclam": 72, "question": (34, 44), "quotesingle": 56, "quotedbl": 56,
    "parenleft": (62, 26), "parenright": (26, 62), "bracketleft": (76, 26), "bracketright": (26, 76), "braceleft": (26, 26), "braceright": (26, 26),
    "slash": 14, "backslash": 14, "bar": 90, "underscore": 0, "numbersign": 34, "dollar": 42, "percent": 44, "ampersand": (44, 40), "at": 52,
    "asterisk": 34, "asciicircum": 40, "hyphen": 44, "endash": 30, "emdash": 30, "periodcentered": 60, "bullet": 64, "ellipsis": 56,
    "quoteright": 40, "quoteleft": 40, "quotedblright": 40, "quotedblleft": 40, "degree": 44, "ordfeminine": 38, "ordmasculine": 40,
    "twosuperior": 34, "threesuperior": 34, "mu": (72, 66), "uni2300": 50, "radical": (30, 20), "angle": (44, 36), "grave": 80,
}
LARG_ALG = 580                   # todos os algarismos
LARG_MAT = 580                   # sinais que alinham com algarismos
MAT = ["plus", "minus", "equal", "plusminus", "multiply", "divide", "less", "greater", "lessequal", "greaterequal", "approxequal", "asciitilde"]
SETAS = ["arrowleft", "arrowright", "arrowup", "arrowdown"]
ALG = "zero one two three four five six seven eight nine".split()

COMPOSTOS = {
    "agudo": "ÁÉÍÓÚáéíóú", "grave": "ÀÈÌÒÙàèìòù", "circ": "ÂÊÎÔÛâêîôû", "til": "ÃÕÑãõñ", "trema": "ÄËÏÖÜäëïöü", "ced": "Çç",
}
BASES = dict(zip("ÁÉÍÓÚáéíóúÀÈÌÒÙàèìòùÂÊÎÔÛâêîôûÃÕÑãõñÄËÏÖÜäëïöüÇç",
                 "AEIOUaeiouAEIOUaeiouAEIOUaeiouAONaonAEIOUaeiouCc"))


def monta(peso):
    CURVAS.clear()
    REG.clear()
    JA.clear()
    D = Desenho(**PESOS[peso])
    lc, uc, num = D.lc(), D.uc(), D.num()
    simb, ac = simbolos(D, lc, uc, num), D.ac()
    from fontTools.agl import UV2AGL
    G, cmap = {}, {}
    ap = APERTO * D.t

    def poe(nome, g, lsb, rsb, cods=()):
        b = g.bounds
        G[nome] = (move(g, lsb - b[0]), round(b[2] - b[0] + lsb + rsb))
        for c in cods:
            cmap[c] = nome

    for grupo in (lc, uc):
        for n, g in grupo.items():
            a, b = LADOS["i" if n == "dotlessi" else n]
            c = [0x131] if n == "dotlessi" else [ord(n)]
            if n == "i":                       # o pingo é mais largo que a haste: espaça pela haste
                f = (g.bounds[2] - g.bounds[0] - D.v) / 2
                a, b = a - f, b - f
            if n == "j":
                b -= (D.L(98, 124) - D.v) / 2
            poe(n, g, a - ap, b - ap, c)
    for n, i in zip(ALG, range(10)):
        g = num[n]
        b = g.bounds
        cx = (b[0] + b[2]) / 2
        G[n] = (move(g, LARG_ALG / 2 - cx), LARG_ALG)
        cmap[48 + i] = n
    for n, g in simb.items():
        cod = {"mu": [0xB5, 0x3BC], "uni2300": [0x2300], "minus": [0x2212], "bullet": [0x2022], "approxequal": [0x2248],
               "lessequal": [0x2264], "greaterequal": [0x2265], "radical": [0x221A], "angle": [0x2220], "hyphen": [0x2D, 0xAD],
               "periodcentered": [0xB7], "arrowleft": [0x2190], "arrowup": [0x2191], "arrowright": [0x2192],
               "arrowdown": [0x2193], "twosuperior": [0xB2], "threesuperior": [0xB3],
               "quotesingle": [0x27], "grave": [0x60]}.get(n) or [u for u, nm in UV2AGL.items() if nm == n][:1]
        if n in MAT or n in SETAS:
            lar = LARG_MAT if n in MAT else 720
            b = g.bounds
            G[n] = (move(g, lar / 2 - (b[0] + b[2]) / 2), lar)
            for c in cod:
                cmap[c] = n
        elif n in ("Oslash", "oslash"):        # largura do O: o corte passa por cima
            bn = "O" if n == "Oslash" else "o"
            d = G[bn][0].bounds[0] - (uc["O"] if bn == "O" else lc["o"]).bounds[0]
            G[n] = (move(g, d), G[bn][1])
            cmap[cod[0]] = n
        else:
            la = LADOS_SIMB[n]
            la = la if isinstance(la, tuple) else (la, la)
            poe(n, g, la[0] - ap * .6, la[1] - ap * .6, cod)
    # acentuados
    centro = {"a": .47, "A": .5}
    for nome, letras in COMPOSTOS.items():
        for ch in letras:
            b = BASES[ch]
            bn = "dotlessi" if b == "i" else b
            g, adv = G[bn]
            x0, _, x1, _ = g.bounds
            cx = x0 + (x1 - x0) * centro.get(b, .5)
            if nome == "ced":
                cx += 14
                y = 0
            else:
                y = (XH + D.L(72, 72)) if b.islower() else CAP + D.L(46, 42)
                if nome in ("agudo", "grave"):
                    m = ac[nome].bounds
                    cx -= (m[0] + m[2]) / 2 * (.1 if b == "i" and nome == "agudo" else .55)
            nm = UV2AGL[ord(ch)]
            G[nm] = (une(g, move(ac[nome], cx, y)), adv)
            if b in "iI" and nome in ("circ", "trema", "grave", "agudo"):
                bb = G[nm][0].bounds           # não deixa o acento invadir o vizinho
                f = max(0, -bb[0] + 4, bb[2] - adv + 4)
                G[nm] = (move(G[nm][0], round(f)), adv + 2 * round(f))
            cmap[ord(ch)] = nm
    G["space"] = (None, round(D.L(262, 252)))
    cmap[32] = cmap[0xA0] = "space"
    nd = caixa(60, 0, 500, CAP).difference(caixa(60 + D.v * .7, D.v * .7, 500 - D.v * .7, CAP - D.v * .7))
    G[".notdef"] = (nd, 560)
    return D, G, cmap


# ---------------------------------------------------------------- kerning
def perfil(g, lado, ys):
    b = g.bounds
    out = []
    for y in ys:
        c = g.intersection(LineString([(b[0] - 9, y + .37), (b[2] + 9, y + .37)]))
        out.append(None if c.is_empty else (c.bounds[0] if lado == "e" else c.bounds[2]))
    return out


def kerning(G, D):
    """Classes por letra de base; o valor vem da área branca medida entre os perfis."""
    from fontTools.agl import UV2AGL
    classe = {}
    for ch, b in BASES.items():
        classe.setdefault(b, [b]).append(UV2AGL[ord(ch)])
    classe["i"] = ["dotlessi", "i", "iacute"]
    esq = list("ABCDEFGKLOPQRSTUVWXYZJabceghkmnoprstuvwxyzfl") + ["quotedblleft", "quoteleft", "hyphen", "period", "comma", "parenleft", "slash"]
    dir_ = list("AJOCGQSTUVWXYZabcdefgimnopqrstuvwxyzj") + ["period", "comma", "hyphen", "quotedblright", "quoteright", "parenright", "slash", "colon"]
    # à direita, as acentuadas são classe própria: o acento pode bater em f, T, V...
    junto, cd = dict(G), {b: [b] for b in dir_}
    for b in "aeioun":
        n = b + "_acento"
        ls = [x for x in classe[b] if x not in (b, "dotlessi")]
        junto[n] = (unary_union([G[x][0] for x in ls]), G[b][1])
        cd[n] = ls
        dir_.append(n)
    cd["i"], cd["C"], cd["c"] = ["i", "dotlessi"], classe["C"], classe["c"]
    for b in "AOU":
        cd[b] = classe[b]
    G = junto
    TETO = 150
    fino = {n: G[n][0].simplify(.5) for n in set(esq + dir_)}
    ys = list(range(DESC, ASC + 1, 14))
    pe = {n: perfil(G[n][0], "d", ys) for n in esq}
    pd = {n: perfil(G[n][0], "e", ys) for n in dir_}

    def branco(a, b, k=0):
        ar, mn, n = 0, 1e9, 0
        for y, r, l in zip(ys, pe[a], pd[b]):
            r2 = G[a][1] - r if r is not None else None
            if r2 is not None and l is not None:
                mn = min(mn, r2 + l + k)
            alto = CAP if a.isupper() or b.isupper() or len(a) > 1 or len(b) > 1 else XH
            if 0 <= y <= (min(alto, XH) if (a.islower() or b.islower()) else alto):
                q = min(r2 if r2 is not None else TETO, TETO) + min(l if l is not None else TETO, TETO)
                ar += min(q + k, TETO)
                n += 1
        # distância real, também na diagonal
        return ar / n, mn

    alvo = D.L(128, 114)
    pares = {}
    for a in esq:
        for b in dir_:
            md, _ = branco(a, b)
            if len(a) > 1 and len(b) > 1:
                continue
            falta = md - alvo
            k = 0
            if falta > 16:
                k = -min(falta * .85, 84)
            # distância mínima entre contornos, em qualquer direção
            minimo = D.L(58, 48) + (12 if b.endswith("_acento") else 0)
            ga, gb = fino[a], fino[b]
            d = ga.distance(translate(gb, G[a][1] + k))
            while d < minimo and k < 72:
                k += 4
                d = ga.distance(translate(gb, G[a][1] + k))
            k = round(k / 2) * 2
            if abs(k) >= 10:
                pares[a, b] = k
    lin = []
    usados_e = sorted({a for a, _ in pares})
    usados_d = sorted({b for _, b in pares})
    lin += ["@e_%s = [%s];" % (a, " ".join(classe.get(a, [a]))) for a in usados_e]
    lin += ["@d_%s = [%s];" % (b, " ".join(cd[b])) for b in usados_d]
    lin.append("languagesystem DFLT dflt;\nlanguagesystem latn dflt;\nfeature kern {")
    lin += ["  pos @e_%s @d_%s %d;" % (a, b, k * ESCALA) for (a, b), k in sorted(pares.items())]
    lin.append("} kern;")
    return pares, "\n".join(lin)


# ---------------------------------------------------------------- arquivo TTF
def desenha(g, pena, escala=ESCALA, dy=None):
    if g is None:
        return
    rd = lambda p: (round(p[0] * escala), round(p[1] * escala))
    for segs in contornos(g):
        cmds = []
        for s in segs:
            if s[0] == "L":
                cmds.append(("L", [rd(s[2])]))
            else:
                qs = curve_to_quadratic([(p[0] * escala, p[1] * escala) for p in s[1]], 0.9)
                cmds.append(("Q", [(round(p[0]), round(p[1])) for p in qs[1:]]))
        ini = cmds[-1][1][-1]
        pena.moveTo(ini)
        at = ini
        for i, (t, ps) in enumerate(cmds):
            if t == "L":
                if ps[0] != at and i < len(cmds) - 1:
                    pena.lineTo(ps[0])
                elif ps[0] != at and i == len(cmds) - 1:
                    pass                       # fechamento implícito
            else:
                pena.qCurveTo(*ps)
            at = ps[-1]
        pena.closePath()


def grava(peso, pasta):
    D, G, cmap = monta(peso)
    ordem = [".notdef", "space"] + sorted(n for n in G if n not in (".notdef", "space"))
    upm = 1000 * ESCALA
    fb = FontBuilder(upm, isTTF=True)
    fb.setupGlyphOrder(ordem)
    fb.setupCharacterMap(cmap)
    glifos, met = {}, {}
    for n in ordem:
        p = TTGlyphPen(None)
        desenha(G[n][0], p)
        glifos[n] = p.glyph()
    fb.setupGlyf(glifos)
    for n in ordem:
        gl = glifos[n]
        met[n] = (round(G[n][1]) * ESCALA, getattr(gl, "xMin", 0) if gl.numberOfContours else 0)
    fb.setupHorizontalMetrics(met)
    e = ESCALA
    fb.setupHorizontalHeader(ascent=980 * e, descent=-260 * e, lineGap=0)
    reg = peso == "Regular"
    nomes = dict(
        copyright="Copyright 2026 Projeto Fenkra",
        familyName=FAMILIA if reg else "%s %s" % (FAMILIA, peso),
        styleName="Regular",
        uniqueFontIdentifier="%s;%s-%s" % (VERSAO, PS, peso),
        fullName=FAMILIA if reg else "%s %s" % (FAMILIA, peso),
        psName="%s-%s" % (PS, peso),
        version="Version " + VERSAO,
        manufacturer="Projeto Fenkra", designer="Projeto Fenkra",
        description="Fonte de títulos do Fenkra: terminais de pena a 45 graus e canto superior direito chanfrado.",
        licenseDescription="This Font Software is licensed under the SIL Open Font License, Version 1.1. "
                           "This license is available with a FAQ at: https://openfontlicense.org",
        licenseInfoURL="https://openfontlicense.org",
    )
    if not reg:
        nomes.update(typographicFamily=FAMILIA, typographicSubfamily=peso)
    fb.setupNameTable(nomes, mac=False)
    fb.setupOS2(version=4, sTypoAscender=980 * e, sTypoDescender=-260 * e, sTypoLineGap=0, usWinAscent=980 * e, usWinDescent=260 * e,
                sxHeight=XH * e, sCapHeight=CAP * e, usWeightClass=PESOS[peso]["peso"], usWidthClass=5, fsType=0,
                fsSelection=(1 << 7) | (1 << 6), achVendID="FNKR",
                ulUnicodeRange1=1 | 2, ulCodePageRange1=1,
                yStrikeoutPosition=round(XH * .56) * e, yStrikeoutSize=D.h * e)
    fb.setupPost(underlinePosition=-110 * e, underlineThickness=round(D.h) * e, isFixedPitch=0)
    fb.setupHead(created=DATA, modified=DATA, unitsPerEm=upm, fontRevision=float(VERSAO), macStyle=0, lowestRecPPEM=8)
    from fontTools.ttLib import newTable
    gasp = newTable("gasp")
    gasp.version, gasp.gaspRange = 1, {0xFFFF: 0x000A}     # só suavização, sem hinting
    fb.font["gasp"] = gasp
    pares, fea = kerning(G, D)
    addOpenTypeFeaturesFromString(fb.font, fea)
    cam = os.path.join(pasta, "%s-%s.ttf" % (PS, peso))
    fb.save(cam)
    print(cam, len(ordem), "glifos", len(pares), "pares de kerning")
    return D, G, pares


def logotipo(G, pares, cam):
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    x, ds = 0, []
    pal = "Fenkra"
    for i, c in enumerate(pal):
        p = SVGPathPen(None, ntos=lambda n: ("%.1f" % n).rstrip("0").rstrip("."))
        desenha(G[c][0], TransformPen(p, (1 / ESCALA, 0, 0, -1 / ESCALA, x, CAP)))
        ds.append((c, p.getCommands()))
        x += G[c][1] + (pares.get((c, pal[i + 1]), 0) if i < 5 else 0)
    x0 = G["F"][0].bounds[0]
    x1 = x - G["a"][1] + G["a"][0].bounds[2]
    m = 40
    alt = ASC + 2 * m + 10
    with open(cam, "w", encoding="utf-8", newline="\n") as f:
        f.write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="%.0f %.0f %.0f %.0f" fill="currentColor" role="img" aria-label="Fenkra">\n'
                % (x0 - m, CAP - ASC - m, x1 - x0 + 2 * m, alt))
        f.write("  <title>Fenkra</title>\n")
        for c, d in ds:
            f.write('  <path d="%s"/>\n' % d)
        f.write("</svg>\n")


if __name__ == "__main__":
    import argparse
    ap = argparse.ArgumentParser(description="Gera a fonte de títulos do Fenkra.")
    ap.add_argument("pasta", nargs="?", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "fonts"))
    ap.add_argument("--logotipo", help="grava também o nome Fenkra em curvas (SVG)")
    a = ap.parse_args()
    for peso in PESOS:
        D, G, pares = grava(peso, a.pasta)
    if a.logotipo:
        logotipo(G, pares, a.logotipo)
