# SPDX-License-Identifier: LGPL-2.1-or-later
"""Avião agrícola simples: escreve o roteiro (peças, restrições, juntas) que `oficina.rs` executa.

uso: python aviao.py SAIDA.json

Sistema de eixos em atitude de voo, em mm: Y para trás (0 na ponta do spinner), Z para cima (0 na linha
de tração), X para a asa esquerda do piloto. Os lados direitos são espelhos dos esquerdos.
Medidas de fonte pública: comprimento, envergadura, altura e área da asa. Todo o resto foi definido por
nós para parecer um avião agrícola comum e não vale como dado de avião real.
"""
import json, math, sys

BRANCO, VERDE, CINZA = [238, 239, 235], [12, 104, 92], [70, 74, 78]
PRETO, METAL, AMARELO = [30, 31, 33], [176, 180, 186], [236, 190, 40]

# ------------------------------------------------------------------ parâmetros da peça mestre
MESTRE = [
    ("ENV", "11690", "", "envergadura (fonte pública)"),
    ("COMP", "7430", "", "comprimento em voo (fonte pública)"),
    ("CORDA", "1720", "", "corda da asa; com as pontas arredondadas dá a área da fonte"),
    ("DIEDRO", "5", "g", "diedro (definido por nós)"),
    ("INCID", "2.5", "g", "incidência da asa (definida por nós)"),
    ("YA", "1850", "", "bordo de ataque da asa"),
    ("ZA", "-330", "", "altura da corda da asa na raiz"),
    ("XT", "560", "", "meia largura do toco central da asa"),
    ("PONTA", "400", "", "comprimento da ponta arredondada"),
    ("LP", "(ENV/2-XT)/cos(DIEDRO)", "", "comprimento do painel da asa"),
    ("DH", "2130", "", "diâmetro da hélice (definido por nós)"),
    ("YH", "200", "", "plano da hélice"),
    ("YR", "1930", "", "eixo das rodas principais"),
    ("ZR", "-996", "", "altura do eixo das rodas principais em voo"),
    ("RR", "320", "", "raio da roda principal"),
    ("BITOLA", "2280", "", "distância entre as rodas principais (definida por nós)"),
    ("YB", "6850", "", "eixo da roda da bequilha"),
    ("ZB", "-300", "", "altura do eixo da bequilha"),
    ("RB", "120", "", "raio da roda da bequilha"),
    ("SOLO", "atan((ZB-ZR)/(YB-YR))-asin((RB-RR)/sqrt((ZB-ZR)^2+(YB-YR)^2))", "g", "ângulo do avião parado no chão"),
    ("ZP", "-575", "", "face de apoio das pernas do trem"),
    ("ENVS", "3700", "", "envergadura do estabilizador"),
    ("CS", "1000", "", "corda do estabilizador com o profundor"),
    ("XS", "165", "", "raiz do estabilizador"),
    ("YS", "6160", "", "bordo de ataque do estabilizador"),
    ("ZS", "150", "", "altura do estabilizador"),
    ("LS", "ENVS/2-XS", "", "comprimento de cada estabilizador"),
    ("YL", "COMP-500", "", "eixo do leme"),
    ("ZD", "340", "", "base da deriva"),
    ("ZL", "1230", "", "topo da deriva"),
]


def valores(trocas=None):
    f = {n: getattr(math, n) for n in ("sqrt",)}
    f.update(cos=lambda x: math.cos(math.radians(x)), sin=lambda x: math.sin(math.radians(x)),
             tan=lambda x: math.tan(math.radians(x)), atan=lambda x: math.degrees(math.atan(x)), asin=lambda x: math.degrees(math.asin(x)))
    v = {}
    for n, e, *_ in MESTRE:
        v[n] = eval(str((trocas or {}).get(n, e)).replace("^", "**"), f, v)
    return v


def n(x):
    return f"{x:.10f}".rstrip("0").rstrip(".") if abs(x) > 1e-9 else "0"


def k(p, f, soma=None):
    """p*f + soma, como texto."""
    t = f"{p}*{f:.12f}"
    return f"{soma}+{t}" if soma else t


# ------------------------------------------------------------------ perfis
def naca(m, p, t, x):
    yt = 5 * t * (.2969 * math.sqrt(x) - .126 * x - .3516 * x ** 2 + .2843 * x ** 3 - .1015 * x ** 4)
    if m == 0:
        return yt, -yt, 0
    yc = m / p ** 2 * (2 * p * x - x * x) if x < p else m / (1 - p) ** 2 * (1 - 2 * p + 2 * p * x - x * x)
    return yc + yt, yc - yt, yc


ASA = (.03, .4, .15)
CAUDA = (0, .4, .11)


def contorno(perf, x0=0., x1=1., nn=13):
    """pontos do perfil: de cima atrás, pelo bordo de ataque, até embaixo atrás"""
    xs = [x0 + (x1 - x0) * (1 - math.cos(math.pi * i / nn)) / 2 if x0 > 0 else x1 * (1 - math.cos(math.pi / 2 * i / nn)) for i in range(nn + 1)]
    cima = [(x, naca(*perf, x)[0]) for x in reversed(xs)]
    baixo = [(x, naca(*perf, x)[1]) for x in xs[1:]]
    return cima + baixo


def dobradica(perf, xh):
    """centro, raio e pontos de tangência da curva do nariz da superfície móvel"""
    zc = naca(*perf, xh)[2]
    for _ in range(40):
        def perto(l):
            return min((math.hypot(x - xh, naca(*perf, x)[l] - zc), x) for x in [xh - .06 + i * .0001 for i in range(1200)])
        (du, xu), (dl, xl) = perto(0), perto(1)
        zc += (du - dl) / 2
    return zc, (du + dl) / 2, xu, xl


# ------------------------------------------------------------------ escrita de peças
class Peca:
    def __init__(s, arquivo, nome, ligar=(), params=(), material="Alumínio 6061", pn=""):
        s.d = dict(arquivo=arquivo, nome=nome, ligar=list(ligar), params=[list(p) for p in params], material=material, pn=pn, itens=[])
        s.c = 0

    def add(s, op, ident=None, **kw):
        s.c += 1
        ident = ident or f"{op}{s.c}"
        s.d["itens"].append(dict(op=op, id=ident, **kw))
        return ident

    def corpo(s, nome, cor, acab="Brilhante", id="corpo", **kw):
        s.add("corpo", id, nome=nome, cor=cor, acab=acab, **kw)

    def plano(s, base, d, nome=None):
        """plano paralelo ao da origem, na coordenada `d` do eixo dele"""
        d = f"-({d})" if base == "XZ" else d
        r = s.add("ref", nome, kind={"OffsetPlane": {"base": {"Origin": base}, "offset": d}})
        return {"Datum": "@" + r}

    def esb(s, plano, pts, curvas, nome=None):
        if isinstance(plano, str):
            plano = {"Origin": plano}
        return s.add("esboco", nome, plano=plano, pts=[[a, str(u), str(v)] for a, u, v in pts], curvas=curvas)

    def poli(s, plano, pts, nome=None):
        p = [(f"p{i}", u, v) for i, (u, v) in enumerate(pts)]
        return s.esb(plano, p, [["l", f"p{i}", f"p{(i + 1) % len(p)}"] for i in range(len(p))], nome)

    def macio(s, plano, polis, nome=None):
        """polígonos com cantos arredondados: [(pontos, raio)], números com deslocamento em texto opcional"""
        P, C = [], []
        for pts, r, du, dv in polis:
            m = len(pts)
            ent = []
            for i in range(m):
                a, b, c = pts[i - 1], pts[i], pts[(i + 1) % m]
                u, w = [(q[0] - b[0], q[1] - b[1]) for q in (a, c)]
                lu, lw = math.hypot(*u), math.hypot(*w)
                u, w = (u[0] / lu, u[1] / lu), (w[0] / lw, w[1] / lw)
                ang = math.acos(max(-1, min(1, u[0] * w[0] + u[1] * w[1])))
                t = r / math.tan(ang / 2)
                e, f = (b[0] + u[0] * t, b[1] + u[1] * t), (b[0] + w[0] * t, b[1] + w[1] * t)
                bi = (u[0] + w[0], u[1] + w[1])
                lb = math.hypot(*bi)
                o = (b[0] + bi[0] / lb * r / math.sin(ang / 2), b[1] + bi[1] / lb * r / math.sin(ang / 2))
                h = f"q{len(P)}"
                tx = lambda q: (n(q[0]) if not du else f"{du}+({n(q[0])})", n(q[1]) if not dv else f"{dv}+({n(q[1])})")
                P += [(h + "e", *tx(e)), (h + "f", *tx(f)), (h + "o", *tx(o))]
                ccw = (e[0] - o[0]) * (f[1] - o[1]) - (e[1] - o[1]) * (f[0] - o[0]) > 0
                C.append(["a", h + "o", h + "e", h + "f"] if ccw else ["a", h + "o", h + "f", h + "e"])
                ent.append(h)
            C += [["l", ent[i] + "f", ent[(i + 1) % m] + "e"] for i in range(m)]
        return s.esb(plano, P, C, nome)

    def circ(s, plano, *cs, nome=None):
        return s.esb(plano, [(f"c{i}", u, v) for i, (u, v, r) in enumerate(cs)], [["c", f"c{i}", str(r)] for i, (_, _, r) in enumerate(cs)], nome)

    def ext(s, sk, ate, op="Add", rev=False, nome=None, **kw):
        if isinstance(ate, str) or isinstance(ate, (int, float)):
            ate = {"Blind": str(ate)}
            if op == "Cut":   # o corte entra contra a normal do plano; aqui `rev` tem o mesmo sentido em tudo
                rev = not rev
        return s.add("feat", nome, kind={"Extrude": dict(sketch="@" + sk, op=op, extent=ate, reverse=rev, taper="0")}, **kw)

    def loft(s, sks, op="Add", reto=False, nome=None, **kw):
        return s.add("feat", nome, kind={"Loft": dict(sections=["@" + x for x in sks], ruled=reto, closed=False, op=op)}, **kw)

    def rev(s, sk, eixo, op="Add", ang="360", nome=None, **kw):
        eixo = {"Origin": eixo} if len(eixo) == 1 else {"Ref": "@" + eixo}
        return s.add("feat", nome, kind={"Revolve": dict(sketch="@" + sk, axis=eixo, angle=ang, symmetric=False, op=op)}, **kw)

    def linha(s, p, dir, nome=None, compr="1000"):
        a = s.add("ref", kind={"PointCoords": dict(x=p[0], y=p[1], z=p[2], frame=None)})
        return s.add("ref", nome, kind={"LineDir": dict(point={"Ref": "@" + a}, dir={"Origin": dir}, start="0", end=compr)})

    def espelhar(s, fontes, plano="YZ", nome=None):
        return s.add("feat", nome, kind={"Mirror": dict(plane={"Origin": plano}, sources=["@" + f for f in fontes])})

    def simetria(s):
        return s.add("feat", "lado direito", kind={"MoveBody": dict(xf={"Symmetry": {"plane": {"Origin": "YZ"}}})})

    def linear(s, fontes, eixo, qtd, passo, nome=None):
        return s.add("feat", nome, kind={"Pattern": dict(kind={"Linear": dict(dir={"Origin": eixo}, count=str(qtd), spacing=str(passo), dir2=None, count2="1", spacing2="0")}, sources=["@" + f for f in fontes])})

    def circular(s, fontes, eixo, qtd, nome=None, **kw):
        return s.add("feat", nome, kind={"Pattern": dict(kind={"Circular": dict(axis={"Origin": eixo}, count=str(qtd), angle="360")}, sources=["@" + f for f in fontes])}, **kw)

    def spline_fechada(s, plano, pts, nome=None):
        p = [(f"s{i}", u, v) for i, (u, v) in enumerate(pts)]
        return s.esb(plano, p, [["s", [a for a, *_ in p] + ["s0"]]], nome)

    def spline_linha(s, plano, pts, nome=None):
        p = [(f"s{i}", u, v) for i, (u, v) in enumerate(pts)]
        return s.esb(plano, p, [["s", [a for a, *_ in p]], ["l", p[-1][0], "s0"]], nome)


# ------------------------------------------------------------------ forma da fuselagem
def pchip(xs, ys):
    h = [xs[i + 1] - xs[i] for i in range(len(xs) - 1)]
    d = [(ys[i + 1] - ys[i]) / h[i] for i in range(len(h))]
    m = [d[0]] + [0 if d[i - 1] * d[i] <= 0 else 2 * d[i - 1] * d[i] / (d[i - 1] + d[i]) for i in range(1, len(d))] + [d[-1]]

    def f(x):
        i = max(0, min(len(h) - 1, next((j for j in range(len(h)) if x <= xs[j + 1]), len(h) - 1)))
        t = (x - xs[i]) / h[i]
        return ys[i] * (1 + 2 * t) * (1 - t) ** 2 + h[i] * m[i] * t * (1 - t) ** 2 + ys[i + 1] * t * t * (3 - 2 * t) + h[i] * m[i + 1] * t * t * (t - 1)
    return f


#        y     meia larg  topo  fundo  expoente
FUSO = [(1450, 465, 375, -470, 3.0), (1900, 492, 432, -522, 2.9), (2500, 500, 525, -565, 2.8), (3050, 490, 585, -560, 2.7),
        (3700, 455, 580, -528, 2.6), (4500, 372, 505, -440, 2.5), (5300, 268, 402, -308, 2.4), (6100, 160, 312, -168, 2.4),
        (6700, 88, 256, -74, 2.4), (7010, 56, 232, -40, 2.4)]
CAPO = [(340, 350, 222, -300, 2.8), (354, 385, 256, -339, 2.85), (384, 412, 284, -372, 2.9), (430, 433, 305, -400, 2.95), (500, 444, 318, -418, 3.0),
        (700, 451, 332, -434, 3.0), (1000, 459, 353, -455, 3.0), (1450, 465, 375, -470, 3.0)]
#        y     meia larg  topo
DOMO = [(2940, 392, 500), (3060, 390, 660), (3200, 386, 850), (3350, 381, 1030), (3500, 374, 1160), (3660, 366, 1224), (3850, 357, 1238),
        (4080, 345, 1196), (4400, 322, 1040), (4800, 285, 835), (5200, 240, 650), (5600, 190, 485), (5950, 145, 360), (6250, 110, 270)]
NF = 28


def super_(w, zt, zb, e, zc=None, eb=None, m=NF, folga=0):
    """superelipse que começa embaixo no centro"""
    zc = (zt + zb) / 2 if zc is None else zc
    out = []
    for i in range(m):
        a = -math.pi / 2 + 2 * math.pi * i / m
        c, s = math.cos(a), math.sin(a)
        ex = e if s >= 0 else (eb or e)
        x = math.copysign(abs(c) ** (2 / ex), c) * (w + folga)
        h = (zt - zc if s >= 0 else zc - zb) + folga
        z = zc + math.copysign(abs(s) ** (2 / ex), s) * h
        out.append((n(x) if abs(x) > 1e-6 else "0", n(z)))
    return out


def Y(y):
    return k("COMP", y / 7430)


def secoes(p, tab, nome, folga=0, ys=None):
    ys = ys or [t[0] for t in tab]
    fs = [pchip([t[0] for t in tab], [t[j] for t in tab]) for j in range(1, 5)]
    r = []
    for i, y in enumerate(ys):
        pl = p.plano("XZ", Y(y), f"{nome} plano {i + 1}")
        w, a, b, e = [f(y) for f in fs]
        r.append(p.spline_fechada(pl, super_(w, a, b, e, folga=folga), f"{nome} seção {i + 1}"))
    return r


def faixa(p, tab, base, pts, nome, ys=None):
    """faixa de cor: casca de 3 mm por fora da pele, limitada por um contorno na vista lateral"""
    p.corpo("Faixa", VERDE, id="faixa")
    p.loft(secoes(p, tab, nome + " fora", folga=3, ys=ys), nome=nome + " casca")
    sk = p.poli("YZ", pts)
    p.ext(sk, {"Symmetric": "2400"}, "Intersect")
    p.loft(base, "Cut", nome=nome + " pele")


# ------------------------------------------------------------------ dobradiças
def cova(p, xh, zh, R, cx, a, b, corda, atras="1.08"):
    """tira do painel a região da superfície móvel, de x = a até b"""
    pl = p.plano("YZ", a)
    sk = p.esb(pl, [("H", k(corda, xh), k(corda, zh)), ("t", k(corda, xh), k(corda, zh) + f"+{R}"), ("b", k(corda, xh), k(corda, zh) + f"-({R})"),
                    ("c", f"{corda}*{atras}", k(corda, zh) + f"-({R})"), ("d", f"{corda}*{atras}", k(corda, zh) + f"+{R}")],
               [["a", "H", "t", "b"], ["l", "b", "c"], ["l", "c", "d"], ["l", "d", "t"]])
    return p.ext(sk, f"{b}-({a})", "Cut", cor=CINZA, acab="Acetinado")


def orelha(p, base, x, u, v, R, nome, eixo_uv=False):
    """apoio fixo da dobradiça com furo Ø17, centrado em `x` ao longo do eixo"""
    pl = p.plano(base, f"{x}-12")
    P = [("H", u, v)]
    if not eixo_uv:   # u para trás, v para cima
        P += [("A", f"{u}-({R})-14", f"{v}+14"), ("B", u, f"{v}+14"), ("C", u, f"{v}-14"), ("D", f"{u}-({R})-14", f"{v}-14")]
    else:             # v para trás, u lateral
        P += [("A", "-14", f"{v}-({R})-14"), ("B", "-14", v), ("C", "14", v), ("D", "14", f"{v}-({R})-14")]
    arco = ["a", "H", "C", "B"]
    s = p.esb(pl, P, [["l", "A", "B"], arco, ["l", "C", "D"], ["l", "D", "A"]])
    p.ext(s, "24", cor=CINZA, acab="Acetinado")
    p.ext(p.circ(pl, (u, v, "8.5")), "24", "Cut", nome=nome)


def pino_movel(p, base, x, u, v, R, nome, eixo_uv=False):
    """recorte no nariz da superfície móvel e pino Ø16 que atravessa a orelha"""
    pl = p.plano(base, f"{x}-18")
    if not eixo_uv:
        q = [(f"{u}-({R})-8", f"{v}-({R})-10"), (f"{u}+20", f"{v}-({R})-10"), (f"{u}+20", f"{v}+{R}+10"), (f"{u}-({R})-8", f"{v}+{R}+10")]
    else:
        q = [(f"-({R})-10", f"{v}-({R})-8"), (f"{R}+10", f"{v}-({R})-8"), (f"{R}+10", f"{v}+20"), (f"-({R})-10", f"{v}+20")]
    p.ext(p.poli(pl, q), "36", "Cut")
    pl = p.plano(base, f"{x}-30")
    p.ext(p.circ(pl, (u, v, "8")), "60", nome=nome, cor=METAL, acab="MetalEscovado")


# ------------------------------------------------------------------ peças
PECAS = []


def peca(*a, **kw):
    p = Peca(*a, **kw)
    PECAS.append(p.d)
    return p


HA = dobradica(ASA, .75)     # zc, raio, x cima, x baixo
HS = dobradica(CAUDA, .64)
FOLGA = "7"


def raio(perf_h, corda, folga=False):
    return f"({k(corda, perf_h[1])}" + (f"+{FOLGA})" if folga else ")")


VAOS_ASA = [("flape", "40", "LP*0.49"), ("aileron", "LP*0.49+40", "LP-PONTA-60")]
VAO_EST = ("profundor", "70", "LS-150")


def est(a, b, f):
    return f"({a})+(({b})-({a}))*{f}"


def painel_asa(lado):
    p = peca(f"painel_{lado}.fkp", f"Painel da asa {'esquerdo' if lado == 'e' else 'direito'}", ["CORDA", "LP", "PONTA"])
    p.corpo("Painel", BRANCO)
    C = contorno(ASA)
    pt = lambda f, g, dy: [(k("CORDA", dy + (x - dy) * f), k("CORDA", z * g)) for x, z in C]
    raiz = p.spline_linha("YZ", pt(1, 1, .45), "perfil da raiz")
    p.ext(raiz, "LP-PONTA", nome="asa")
    secs = []
    for i, t in enumerate((0, .4, .7, .88, .97, 1)):
        q = math.sqrt(1 - t * t)
        f, g = 1 - .55 * (1 - q), 1 - .9 * (1 - q)
        secs.append(p.spline_linha(p.plano("YZ", f"LP-PONTA*{1 - t:.4f}"), pt(f, g, .45), f"ponta seção {i + 1}"))
    p.loft(secs, nome="ponta", cor=VERDE, acab="Brilhante")
    Rg = raio(HA, "CORDA", True)
    for nome, a, b in VAOS_ASA:
        cova(p, .75, HA[0], Rg, 0, f"{a}-6", f"{b}+6", "CORDA")
        for i, f in enumerate((.2, .8)):
            orelha(p, "YZ", est(a, b, f), k("CORDA", .75), k("CORDA", HA[0]), Rg, f"furo {nome} {i + 1}")
    # apoios da barra
    for i, f in enumerate((.12, .45, .78)):
        pl = p.plano("XY", "-125")
        q = [(f"LP*{f}-45", "CORDA*0.55-35"), (f"LP*{f}+45", "CORDA*0.55-35"), (f"LP*{f}+45", "CORDA*0.55+35"), (f"LP*{f}-45", "CORDA*0.55+35")]
        p.ext(p.poli(pl, q), "110", nome=f"apoio da barra {i + 1}")
        p.ext(p.circ(pl, (f"LP*{f}", "CORDA*0.55", "8.25")), "30", "Cut", nome=f"furo da barra {i + 1}")
    # pinos-guia da raiz
    for i, (x, r) in enumerate(((.25, 25), (.58, 18))):
        p.ext(p.circ("YZ", (k("CORDA", x), "CORDA*0.018", str(r))), "80", rev=True, nome=f"pino da raiz {i + 1}", cor=METAL, acab="MetalEscovado")
    if lado == "d":
        p.simetria()


def movel(arq, nome, ligar, perf, H, xh, corda, a, b, cor, lado, folgas=(0, 0)):
    p = peca(arq, nome, ligar)
    p.corpo(nome.split()[0], cor)
    xs = lambda x0: [x0 + (1 - x0) * i / 8 for i in range(9)]
    pts = [("H", k(corda, xh), k(corda, H[0]))]
    up = [(f"u{i}", k(corda, x), k(corda, naca(*perf, x)[0])) for i, x in enumerate(xs(H[2]))]
    lo = [(f"l{i}", k(corda, x), k(corda, naca(*perf, x)[1])) for i, x in enumerate(xs(H[3]))]
    pl = p.plano("YZ", a)
    s = p.esb(pl, pts + up + lo, [["a", "H", "u0", "l0"], ["s", [q[0] for q in lo]], ["l", "l8", "u8"], ["s", [q[0] for q in up]]], "perfil")
    p.ext(s, f"({b})-({a})", nome="superfície")
    for i, f in enumerate((.2, .8)):
        pino_movel(p, "YZ", est(a, b, f), k(corda, xh), k(corda, H[0]), raio(H, corda), f"pino {i + 1}")
    if lado == "d":
        p.simetria()


def fuselagem():
    p = peca("fuselagem.fkp", "Fuselagem", ["COMP", "CORDA", "DIEDRO", "INCID", "YA", "ZA", "XT", "YR", "ZP", "CS", "XS", "YS", "ZS", "YL", "ZD"])
    p.corpo("Fuselagem", BRANCO)
    base = secoes(p, FUSO, "corpo")
    p.loft(base, nome="corpo da fuselagem")
    domo = []
    for i, (y, w, z) in enumerate(DOMO):
        domo.append(p.spline_fechada(p.plano("XZ", Y(y), f"cabine plano {i + 1}"), super_(w, z, 120, 2.35, zc=260, eb=2.35), f"cabine seção {i + 1}"))
    p.loft(domo, nome="cabine")
    # vão da cabine
    fd = [pchip([t[0] for t in DOMO], [t[j] for t in DOMO]) for j in (1, 2)]
    cav = []
    for i, y in enumerate((3150, 3260, 3500, 3850, 4120, 4380)):
        w, z = fd[0](y) - 30, fd[1](y + (18 if y < 3500 else 0)) - 34
        if y < 3500:
            z = min(z, fd[1](y) - 40)
        cav.append(p.spline_fechada(p.plano("XZ", Y(y), f"vão plano {i + 1}"), super_(w, z, 0, 2.35, zc=300, eb=5), f"vão seção {i + 1}"))
    p.loft(cav, "Cut", nome="vão da cabine", cor=CINZA, acab="Fosco")
    YC = Y(3000)
    lat = p.macio("YZ", [([(268, 665), (268, 715), (540, 1105), (770, 1150), (770, 665)], 30, YC, None),
                         ([(818, 665), (818, 1155), (1010, 1130), (1330, 930), (1330, 665)], 30, YC, None)], "janelas laterais")
    p.ext(lat, {"Symmetric": "1400"}, "Cut", nome="janelas")
    fre = p.macio(p.plano("XZ", Y(2900)), [([(-300, 670), (-225, 1110), (225, 1110), (300, 670)], 45, None, None)], "contorno do para-brisa")
    p.ext(fre, k("COMP", 540 / 7430), "Cut", rev=True, nome="para-brisa")
    # tocos da asa
    gir = lambda x, z: (f"YA+CORDA*({x:.12f}*cos(INCID)+{z:.12f}*sin(INCID))", f"CORDA*({z:.12f}*cos(INCID)-{x:.12f}*sin(INCID))")
    perfil = p.spline_linha("YZ", [(u, f"ZA+{v}") for u, v in (gir(x, z) for x, z in contorno(ASA))], "perfil do toco")
    for l, sg in (("e", ""), ("d", "-")):
        li = p.linha((f"{sg}XT", "0", "ZA"), "Y")
        inc = p.add("ref", f"plano da junta da asa {l}", kind={"AnglePlane": dict(base=p.plano("YZ", f"{sg}XT"), axis={"Ref": "@" + li}, angle="DIEDRO" if sg else "-DIEDRO")})
        p.ext(perfil, {"UpTo": {"Datum": "@" + inc}}, rev=bool(sg), nome=f"toco da asa {l}")
        for i, (x, r) in enumerate(((.25, 25.5), (.58, 18.5))):
            p.ext(p.circ({"Datum": "@" + inc}, (*gir(x, .018), str(r))), "95", "Cut", rev=not sg, nome=f"furo da asa {l}{i + 1}")
    # tocos do estabilizador
    s = p.spline_linha(p.plano("YZ", "-XS"), [(k("CS", x, "YS"), k("CS", z, "ZS")) for x, z in contorno(CAUDA, x1=.585)], "perfil do toco da cauda")
    p.ext(s, "2*XS", nome="tocos do estabilizador")
    for i, (x, r) in enumerate(((.2, 16.5), (.48, 12.5))):
        p.ext(p.circ(p.plano("YZ", "-XS"), (k("CS", x, "YS"), "ZS", str(r))), "2*XS", "Cut", nome=f"furo do estabilizador {i + 1}")
    # berço da deriva e cova do leme
    p.ext(p.spline_linha(p.plano("XY", "150"), deriva_pts("0", 0)), "ZD-150", nome="berço da deriva")
    for i, (y, r) in enumerate((("COMP*0.862", 14.5), ("COMP*0.905", 12.5))):
        p.ext(p.circ(p.plano("XY", "ZD"), ("0", y, str(r))), "80", "Cut", rev=True, nome=f"furo da deriva {i + 1}")
    cova_leme(p, "-300", "ZD+1")
    # apoios do trem
    for sx in (1, -1):
        pl = p.plano("XY", "ZP")
        p.ext(p.macio(pl, [([(sx * 240, -125), (sx * 420, -125), (sx * 420, 125), (sx * 240, 125)], 25, None, "YR")]), "230", nome=f"apoio do trem {'e' if sx > 0 else 'd'}")
        for j, dy in enumerate((-95, 95)):
            p.ext(p.circ(pl, (str(sx * 330), f"YR+({dy})", "12.5")), "50", "Cut", nome=f"furo do trem {'e' if sx > 0 else 'd'}{j + 1}")
    # tubo da bequilha
    pl = p.plano("XY", "-150")
    p.ext(p.circ(pl, ("0", "YL-150", "40")), "150", nome="tubo da bequilha")
    p.ext(p.circ(pl, ("0", "YL-150", "20.5")), "100", "Cut", nome="furo da bequilha")
    # gargalo do tanque
    p.ext(p.circ(p.plano("XY", "250"), ("0", Y(2130), "215")), "255", nome="gargalo do tanque")
    p.ext(p.circ(p.plano("XY", "505"), ("0", Y(2130), "30.5")), "60", "Cut", rev=True, nome="furo da tampa")
    # guias do capô
    for i, x in enumerate((-300, 300)):
        p.ext(p.circ(p.plano("XZ", Y(1450)), (str(x), "0", "15.5")), "60", "Cut", rev=True, nome=f"furo do capô {i + 1}")
    # vidros: a mesma casca da cabine, só dentro dos recortes
    p.corpo("Vidros laterais", [150, 178, 186], "Vidro", id="vl", transp=55)
    p.loft(domo, nome="vidro casca 1"); p.loft(cav, "Cut", nome="vidro vão 1"); p.ext(lat, {"Symmetric": "1400"}, "Intersect", nome="vidros das janelas")
    p.corpo("Para-brisa", [150, 178, 186], "Vidro", id="pb", transp=55)
    p.loft(domo, nome="vidro casca 2"); p.loft(cav, "Cut", nome="vidro vão 2"); p.ext(fre, k("COMP", 540 / 7430), "Intersect", rev=True, nome="vidro do para-brisa")
    p.corpo("Banco", CINZA, "Fosco", id="banco")
    p.ext(p.macio("YZ", [([(560, 60), (560, 330), (900, 300), (985, 800), (1075, 800), (1000, 60)], 22, YC, None)]), {"Symmetric": "400"}, nome="banco")
    p.ext(p.macio("YZ", [([(965, 780), (985, 945), (1065, 945), (1055, 780)], 22, YC, None)]), {"Symmetric": "230"}, nome="encosto da cabeça")
    p.corpo("Painel de instrumentos", PRETO, "Fosco", id="pi")
    p.ext(p.macio("YZ", [([(235, 60), (235, 640), (330, 670), (345, 60)], 15, YC, None)]), {"Symmetric": "560"}, nome="painel de instrumentos")
    faixa(p, FUSO, base, [(Y(1450), "-40"), (Y(5900), "160"), (Y(5900), "195"), (Y(1450), "115")], "faixa")


def deriva_pts(folga, g, yl=None, R0=42, enc=1.):
    """perfil da deriva no plano XY: elipse na frente, quase reto até o eixo do leme"""
    yl = yl or "COMP*0.8008"
    pts = []
    N = 9
    ss = [1 - math.sin(math.pi / 2 * i / N) for i in range(N + 1)]
    def meia(s):
        r = 1.12 * R0
        return enc * (r * math.sqrt(1 - (1 - s / .5) ** 2) if s < .5 else r + (R0 - r) * (s - .5) / .5)
    for s in ss:
        pts.append((n(meia(s)), f"{yl}+(YL-({yl}))*{s:.12f}"))
    for s in reversed(ss[:-1]):
        pts.append((n(-meia(s)), f"{yl}+(YL-({yl}))*{s:.12f}"))
    return pts


RL, RLG = "42", "49"


def cova_leme(p, a, b):
    pl = p.plano("XY", a)
    s = p.esb(pl, [("H", "0", "YL"), ("t", RLG, "YL"), ("b", "-" + RLG, "YL"), ("ba", "-160", "YL"), ("ta", "160", "YL"), ("c", "-160", "COMP+200"), ("d", "160", "COMP+200")],
              [["a", "H", "b", "t"], ["l", "b", "ba"], ["l", "ba", "c"], ["l", "c", "d"], ["l", "d", "ta"], ["l", "ta", "t"]])
    p.ext(s, f"({b})-({a})", "Cut", cor=CINZA, acab="Acetinado", nome="cova do leme")


Z_DOB = ("ZD+130", "ZD+650")


def deriva():
    p = peca("deriva.fkp", "Deriva", ["COMP", "YL", "ZD", "ZL"])
    p.corpo("Deriva", BRANCO)
    topo = "COMP*0.874"
    a = p.spline_linha(p.plano("XY", "ZD"), deriva_pts("0", 0), "perfil da base")
    b = p.spline_linha(p.plano("XY", "ZL-45"), deriva_pts("0", 0, topo), "perfil do topo")
    p.loft([a, b], reto=True, nome="deriva")
    c = p.spline_linha(p.plano("XY", "ZL-15"), deriva_pts("0", 0, topo + "+14", enc=.8), "topo 2")
    d = p.spline_linha(p.plano("XY", "ZL"), deriva_pts("0", 0, topo + "+45", enc=.35), "topo 3")
    p.loft([b, c, d], reto=True, nome="arremate do topo")
    cova_leme(p, "ZD-10", "ZL+10")
    for i, z in enumerate(Z_DOB):
        orelha(p, "XY", z, "0", "YL", RLG, f"furo leme {i + 1}", True)
    for i, (y, r) in enumerate((("COMP*0.862", 14), ("COMP*0.905", 12))):
        p.ext(p.circ(p.plano("XY", "ZD"), ("0", y, str(r))), "70", rev=True, nome=f"pino da deriva {i + 1}", cor=METAL, acab="MetalEscovado")


def leme():
    p = peca("leme.fkp", "Leme", ["COMP", "YL", "ZD", "ZL"])
    p.corpo("Leme", VERDE)

    def sec(z, yt, e=1., nome=None):
        R = 42
        return p.esb(p.plano("XY", z), [("H", "0", "YL"), ("a", n(-R * e), "YL"), ("b", n(R * e), "YL"), ("c", "5", yt), ("d", "-5", yt)] if e == 1 else
                     [("H", "0", "YL"), ("a", n(-R * e), "YL"), ("b", n(R * e), "YL"), ("c", "2.5", yt), ("d", "-2.5", yt)],
                     [["a", "H", "a", "b"], ["l", "b", "c"], ["l", "c", "d"], ["l", "d", "a"]], nome)
    a, b = sec("-25", "COMP", nome="perfil de baixo"), sec("ZL-45", "COMP-90", nome="perfil de cima")
    p.loft([a, b], reto=True, nome="leme")
    p.loft([b, sec("ZL-15", "COMP-104", .8), sec("ZL", "COMP-135", .35)], reto=True, nome="arremate do topo")
    for i, z in enumerate(Z_DOB):
        pino_movel(p, "XY", z, "0", "YL", RL, f"pino {i + 1}", True)


def estabilizador(lado):
    p = peca(f"estabilizador_{lado}.fkp", f"Estabilizador {'esquerdo' if lado == 'e' else 'direito'}", ["CS", "LS"])
    p.corpo("Estabilizador", BRANCO)
    C = contorno(CAUDA)
    pt = lambda f, g: [(k("CS", .5 + (x - .5) * f), k("CS", z * g)) for x, z in C]
    p.ext(p.spline_linha("YZ", pt(1, 1), "perfil da raiz"), "LS-130", nome="estabilizador")
    secs = []
    for i, t in enumerate((0, .5, .8, .95, 1)):
        q = math.sqrt(1 - t * t)
        secs.append(p.spline_linha(p.plano("YZ", f"LS-{130 * (1 - t):.2f}"), pt(1 - .35 * (1 - q), 1 - .85 * (1 - q)), f"ponta seção {i + 1}"))
    p.loft(secs, nome="ponta")
    Rg = raio(HS, "CS", True)
    _, a, b = VAO_EST
    cova(p, .64, HS[0], Rg, 0, "-5", f"{b}+6", "CS")
    for i, f in enumerate((.2, .8)):
        orelha(p, "YZ", est(a, b, f), k("CS", .64), k("CS", HS[0]), Rg, f"furo profundor {i + 1}")
    for i, (x, r) in enumerate(((.2, 16), (.48, 12))):
        p.ext(p.circ("YZ", (k("CS", x), "0", str(r))), "90", rev=True, nome=f"pino da raiz {i + 1}", cor=METAL, acab="MetalEscovado")
    if lado == "d":
        p.simetria()


def capo():
    p = peca("capo.fkp", "Capô do motor", ["COMP", "YH"])
    p.corpo("Capô", BRANCO)
    base = secoes(p, CAPO, "capô")
    p.loft(base[4:], nome="capô")
    p.loft(base[:5], nome="nariz do capô")
    pl = p.plano("XZ", Y(300))
    ent = [([(s * 205, -70), (s * 205, 95), (s * 268, 140), (s * 330, 95), (s * 335, -70)][::1], 24, None, None) for s in (1, -1)]
    p.ext(p.macio(pl, ent, "entradas de ar"), "210", "Cut", rev=True, nome="entradas de ar", cor=PRETO, acab="Fosco")
    p.ext(p.macio(pl, [([(-130, -278), (-150, -215), (150, -215), (130, -278)], 18, None, None)], "entrada de baixo"), "190", "Cut", rev=True, nome="entrada de baixo", cor=PRETO, acab="Fosco")
    p.ext(p.circ(pl, ("0", "0", "41")), "220", "Cut", rev=True, nome="furo do eixo", cor=CINZA, acab="Acetinado")
    for s, l in ((1, "e"), (-1, "d")):
        pl2 = p.plano("YZ", str(300 * s))
        p.ext(p.circ(pl2, (Y(1130), "-285", "68")), "172", rev=s < 0, nome=f"apoio do escape {l}")
        p.ext(p.circ(p.plano("YZ", str(472 * s)), (Y(1130), "-285", "45.5")), "50", "Cut", rev=s > 0, nome=f"furo do escape {l}")
    for i, x in enumerate((-300, 300)):
        p.ext(p.circ(p.plano("XZ", Y(1450)), (str(x), "0", "15")), "50", rev=True, nome=f"pino do capô {i + 1}", cor=METAL, acab="MetalEscovado")
    faixa(p, CAPO, base[4:], [(Y(500), "-59"), (Y(1450), "-40"), (Y(1450), "115"), (Y(500), "80")], "faixa", ys=[t[0] for t in CAPO[4:]])


def helice():
    p = peca("helice.fkp", "Hélice", ["DH", "YH", "COMP"], material="Alumínio 6061")
    p.corpo("Spinner", VERDE, "Brilhante")
    N = 9
    ys = [325 * (1 - math.cos(math.pi / 2 * i / N)) for i in range(N + 1)]
    r = lambda y: 186 * (1 - (1 - y / 325) ** 2.1) ** .72
    s = p.esb("YZ", [(f"s{i}", n(y), n(r(y))) for i, y in enumerate(ys)] + [("f", n(325), "0")],
              [["s", [f"s{i}" for i in range(N + 1)]], ["l", f"s{N}", "f"], ["l", "f", "s0"]], "perfil do spinner")
    p.rev(s, "Y", nome="spinner")
    p.ext(p.circ(p.plano("XZ", "320"), ("0", "0", "40")), "150", rev=True, nome="eixo", cor=METAL, acab="MetalEscovado")
    #      r/R   corda  esp   passo
    tab = [(.09, 100, 66, 58), (.2, 135, 42, 48), (.36, 178, 28, 37), (.55, 188, 20, 29), (.74, 172, 14.5, 23.5), (.88, 142, 11, 20), (.96, 108, 8.5, 18.5), (1., 62, 6, 18)]
    sk = []
    for i, (f, c, e, b) in enumerate(tab):
        pts = []
        for x, _ in contorno(CAUDA, nn=9):
            pts.append(x)
        m = len(pts) // 2
        q = []
        for j, x in enumerate(pts):
            t = naca(0, .4, 1, x)[0] * e * (1 if j <= m else -1)
            u, v = (x - .4) * c, t
            q.append((n(-u * math.cos(math.radians(b)) + v * math.sin(math.radians(b))), "YH+(" + n(u * math.sin(math.radians(b)) + v * math.cos(math.radians(b))) + ")"))
        sk.append(p.spline_linha(p.plano("XY", f"-DH/2*{f}"), q, f"pá seção {i + 1}"))
    p.corpo("Pás", CINZA, "Acetinado", id="pas")
    pa = p.loft(sk[:6], nome="pá")
    p.circular([pa], "Y", 3, "três pás")
    p.corpo("Pontas das pás", AMARELO, "Brilhante", id="pontas")
    pa = p.loft(sk[5:], nome="ponta da pá")
    p.circular([pa], "Y", 3, "três pontas")


def escape(lado):
    p = peca(f"escape_{lado}.fkp", f"Escapamento {'esquerdo' if lado == 'e' else 'direito'}", ["COMP"], material="Aço inox 304")
    p.corpo("Escapamento", METAL, "MetalEscovado")
    c = (Y(1130), "-285")
    p.ext(p.circ(p.plano("YZ", "472"), (*c, "45")), "40", rev=True, nome="encaixe")
    p.ext(p.circ(p.plano("YZ", "472"), (*c, "66")), "10", nome="flange")
    p.ext(p.circ(p.plano("YZ", "482"), (*c, "45")), "12", nome="saída")
    li = p.linha(("494", Y(1130) + "+85", "-285"), "Z")
    p.rev(p.circ(p.plano("YZ", "494"), (*c, "45")), li, ang="90", nome="curva")
    fim = p.plano("XZ", Y(1130) + "+85")
    p.ext(p.circ(fim, ("579", "-285", "45")), "260", rev=True, nome="tubo")
    p.ext(p.circ(p.plano("XZ", Y(1130) + "+345"), ("579", "-285", "41")), "200", "Cut", nome="boca", cor=PRETO, acab="Fosco")
    if lado == "d":
        p.simetria()


def tampa():
    p = peca("tampa.fkp", "Tampa do tanque", ["COMP"])
    p.corpo("Tampa", VERDE, "Acetinado")
    c = ("0", Y(2130))
    p.ext(p.circ(p.plano("XY", "505"), (*c, "205")), "22", nome="tampa")
    p.ext(p.circ(p.plano("XY", "505"), (*c, "30")), "45", rev=True, nome="guia", cor=METAL, acab="MetalEscovado")
    p.ext(p.macio(p.plano("XY", "527"), [([(-90, -12), (90, -12), (90, 12), (-90, 12)], 8, None, Y(2130))]), "26", nome="puxador", cor=METAL, acab="MetalEscovado")


def barra(lado):
    p = peca(f"barra_{lado}.fkp", f"Barra de pulverização {'esquerda' if lado == 'e' else 'direita'}", ["CORDA", "LP"], material="Aço inox 304")
    p.corpo("Barra", CINZA, "Acetinado")
    yb, zb = "CORDA*0.55", "-285"
    p.ext(p.circ(p.plano("YZ", "LP*0.035"), (yb, zb, "19")), "LP*0.825", nome="tubo")
    for i, f in enumerate((.12, .45, .78)):
        m = lambda a, b: [(f"LP*{f}-{a}", f"{yb}-{b}"), (f"LP*{f}+{a}", f"{yb}-{b}"), (f"LP*{f}+{a}", f"{yb}+{b}"), (f"LP*{f}-{a}", f"{yb}+{b}")]
        p.ext(p.poli(p.plano("XY", "-133"), m(45, 35)), "8", nome=f"sapata {i + 1}")
        p.ext(p.poli(p.plano("XY", zb), m(7, 24)), "154", nome=f"suporte {i + 1}")
        p.ext(p.circ(p.plano("XY", "-133"), (f"LP*{f}", yb, "8")), "30", nome=f"pino {i + 1}", cor=METAL, acab="MetalEscovado")
    a = p.ext(p.circ(p.plano("XY", zb), ("LP*0.055", yb, "8")), "42", rev=True, nome="haste do bico", cor=METAL, acab="MetalEscovado")
    b = p.ext(p.circ(p.plano("XY", zb + "-38"), ("LP*0.055", yb, "13")), "24", rev=True, nome="bico", cor=AMARELO, acab="Acetinado")
    p.linear([a, b], "X", "round(LP*0.785/280)+1", "LP*0.785/round(LP*0.785/280)", "bicos")
    if lado == "d":
        p.simetria()


def perna(lado):
    p = peca(f"perna_{lado}.fkp", f"Perna do trem {'esquerda' if lado == 'e' else 'direita'}", ["YR", "ZR", "ZP", "BITOLA"], material="Aço 1045")
    p.corpo("Perna", BRANCO)
    pl = p.plano("XY", "ZP")
    p.ext(p.macio(pl, [([(240, -125), (420, -125), (420, 125), (240, 125)], 25, None, "YR")]), "16", rev=True, nome="flange")
    a = p.macio(p.plano("XY", "ZP-14"), [([(288, -90), (366, -90), (366, 90), (288, 90)], 30, None, "YR")], "seção de cima")
    b = p.macio(p.plano("XY", "ZR-34"), [([(-162, -36), (-108, -36), (-108, 36), (-162, 36)], 22, "BITOLA/2", "YR")], "seção de baixo")
    p.loft([a, b], reto=True, nome="perna")
    p.ext(p.circ(p.plano("YZ", "BITOLA/2-140"), ("YR", "ZR", "25")), "250", nome="eixo da roda", cor=METAL, acab="MetalEscovado")
    for j, dy in enumerate((-95, 95)):
        p.ext(p.circ(pl, ("330", f"YR+({dy})", "12")), "40", nome=f"guia {j + 1}", cor=METAL, acab="MetalEscovado")
    ps = p.plano("XY", "ZP-16")
    p.ext(p.circ(ps, *[(str(x), f"YR+({y})", "11") for x in (260, 400) for y in (-104, 104)]), "9", rev=True, nome="parafusos", cor=METAL, acab="MetalEscovado")
    if lado == "d":
        p.simetria()


def roda(arq, nome, R, larg, furo, cubo, ligar):
    p = peca(arq, nome, ligar, material="Borracha")
    p.corpo("Pneu", PRETO, "Borracha")
    w = larg / 2
    r0 = .56
    # perfil do pneu: ombro arredondado, revolvido em X (u = X, v = Y)
    q = [(-.62 * w, r0), (-.95 * w, .66), (-w, .8), (-.82 * w, .93), (-.45 * w, .985), (0, 1.), (.45 * w, .985), (.82 * w, .93), (w, .8), (.95 * w, .66), (.62 * w, r0)]
    s = p.spline_linha("XY", [(n(x), f"{R}*{y}") for x, y in q], "perfil do pneu")
    p.rev(s, "X", nome="pneu")
    p.corpo("Aro", METAL, "Acetinado", id="aro")
    s = p.poli("XY", [(n(-.62 * w), str(furo)), (n(-.62 * w), f"{R}*{r0}"), (n(.62 * w), f"{R}*{r0}"), (n(.62 * w), f"{R}*0.48"), (n(.25 * w), f"{R}*0.42"), (n(.25 * w), str(cubo)), (n(.72 * w), str(cubo)), (n(.72 * w), str(furo))], "perfil do aro")
    p.rev(s, "X", nome="aro")


def garfo():
    p = peca("garfo.fkp", "Garfo da bequilha", ["YL", "YB", "ZB", "RB"], material="Aço 1045")
    p.corpo("Garfo", CINZA, "Acetinado")
    p.ext(p.circ(p.plano("XY", "-152"), ("0", "YL-150", "20")), "92", nome="pivô", cor=METAL, acab="MetalEscovado")
    p.ext(p.macio(p.plano("XY", "-166"), [([(-50, -112), (50, -112), (50, 30), (-50, 30)], 14, None, "YB")], "coroa"), "14", nome="coroa")
    b = [("YB-32", "-160"), ("YB+22", "-160"), ("YB+18", "ZB-18"), ("YB-18", "ZB-18")]
    for s, a in ((1, "38"), (-1, "-48")):
        p.ext(p.poli(p.plano("YZ", a), b), "10", nome=f"lado {a}")
    p.ext(p.circ(p.plano("YZ", "-52"), ("YB", "ZB", "9")), "104", nome="eixo da roda", cor=METAL, acab="MetalEscovado")


def mestre():
    p = Peca("mestre.fkp", "Mestre do avião", params=[(a, b, c, d) for a, b, c, d in MESTRE])
    p.d["publicar"] = True
    pt = lambda x, y, z: {"Ref": "@" + p.add("ref", kind={"PointCoords": dict(x=x, y=y, z=z, frame=None)})}
    def pol(nome, *q):
        p.add("ref", nome, kind={"Polyline": dict(points=[pt(*a) for a in q], closed=False)}, publicado=True, visivel=True)
    zt = "ZA+LP*sin(DIEDRO)"
    pol("bordo de ataque da asa", ("-ENV/2", "YA", zt), ("-XT", "YA", "ZA"), ("XT", "YA", "ZA"), ("ENV/2", "YA", zt))
    pol("bordo de fuga da asa", ("-ENV/2", "YA+CORDA", zt), ("-XT", "YA+CORDA", "ZA"), ("XT", "YA+CORDA", "ZA"), ("ENV/2", "YA+CORDA", zt))
    pol("eixo do leme", ("0", "YL", "0"), ("0", "YL", "ZL"))
    pol("linha de tração", ("0", "0", "0"), ("0", "COMP", "0"))
    pol("rodas principais", ("-BITOLA/2", "YR", "ZR"), ("BITOLA/2", "YR", "ZR"))
    pol("contorno de cima", *[("0", Y(t[0]), str(t[2])) for t in CAPO + FUSO[1:]])
    pol("contorno de baixo", *[("0", Y(t[0]), str(t[3])) for t in CAPO + FUSO[1:]])
    pol("contorno da cabine", *[("0", Y(t[0]), str(t[2])) for t in DOMO])
    return p.d


# ------------------------------------------------------------------ montagem
def montagem():
    M = dict(nome="Avião agrícola", arquivo="aviao.fka", mestre="mestre.fkp", parametros=["YR", "ZR", "RR", "SOLO"], componentes=[], restricoes=[], juntas=[], acoplamentos=[], posicoes=[])

    def comp(nome, arq, em=("0", "0", "0"), giro=("0", "0", "0"), **kw):
        M["componentes"].append(dict(nome=nome, arquivo=arq, em=list(em), giro=list(giro), **kw))

    def r(tipo, a, b, nome, **kw):
        M["restricoes"].append(dict(tipo=tipo, a=a, b=b, nome=nome, **kw))
    F = lambda c, *q: dict(c=c, face=[str(x) for x in q])
    P = lambda c, pl: dict(c=c, plano=pl)

    def junta(nome, a, b, em_a, em_b, dir, x, lim=None):
        M["juntas"].append(dict(nome=nome, a=dict(a, em=em_a, dir=dir, x=x), b=dict(b, em=em_b, dir=dir, x=x), limites=lim))
    X, Y_, Z = ["1", "0", "0"], ["0", "1", "0"], ["0", "0", "1"]

    comp("Mestre", "mestre.fkp", fixo=True, visivel=False, esqueleto=True)
    comp("Fuselagem", "fuselagem.fkp", ("60", "-1700", "1350"), ("-9", "0", "0"))
    comp("Capô do motor", "capo.fkp", ("150", "-2300", "1400"), ("-6", "4", "5"))
    comp("Hélice", "helice.fkp", ("0", "-2600", "1400"), ("-10", "15", "0"))
    comp("Tampa do tanque", "tampa.fkp", ("100", "-1700", "1900"), ("-5", "5", "8"))
    comp("Deriva", "deriva.fkp", ("100", "-1500", "1700"), ("-5", "4", "3"))
    comp("Leme", "leme.fkp", ("100", "-1200", "1700"), ("-5", "4", "3"))
    for l, s, n_ in (("e", 1, "E"), ("d", -1, "D")):
        q = lambda v: f"{'-' if s < 0 else ''}({v})"
        comp(f"Escapamento {n_}", f"escape_{l}.fkp", (n(200 * s), "-1700", "1300"), ("-6", "5", "3"))
        comp(f"Painel da asa {n_}", f"painel_{l}.fkp", (n(900 * s), "200", "1100"), ("-8", n(-4 * s), "3"))
        comp(f"Flape {n_}", f"flape_{l}.fkp", (n(900 * s), "500", "900"), ("-8", n(-4 * s), "3"))
        comp(f"Aileron {n_}", f"aileron_{l}.fkp", (n(900 * s), "500", "900"), ("-8", n(-4 * s), "3"))
        comp(f"Barra de pulverização {n_}", f"barra_{l}.fkp", (n(900 * s), "200", "800"), ("-8", n(-4 * s), "3"))
        comp(f"Estabilizador {n_}", f"estabilizador_{l}.fkp", (n(400 * s), "4400", "600"), ("-8", "2", "3"))
        comp(f"Profundor {n_}", f"profundor_{l}.fkp", (n(400 * s), "4700", "600"), ("-8", "2", "3"))
        comp(f"Perna do trem {n_}", f"perna_{l}.fkp", (n(200 * s), "-1700", "1200"), ("-8", "3", "3"))
        comp(f"Roda principal {n_}", "roda.fkp", (n(1500 * s), "0", "400"), ("10", "3", "3"))
    comp("Garfo da bequilha", "garfo.fkp", ("60", "-1700", "1200"), ("-9", "0", "4"))
    comp("Roda da bequilha", "roda_bequilha.fkp", ("60", "5000", "200"), ("10", "3", "3"))

    fu = "Fuselagem"
    # chão: plano XY da montagem. O avião fica no plano médio, no ângulo do solo e com a roda na altura do raio
    r("coincidente", P("ORIGEM", "YZ"), P(fu, "YZ"), "Plano médio", sentido="mesmo")
    r("angulo", P("ORIGEM", "XY"), P(fu, "XY"), "Ângulo no solo", valor="SOLO")
    # pernas
    for n_, s in (("E", 1), ("D", -1)):
        pe = f"Perna do trem {n_}"
        x = str(330 * s)
        r("contato", F(fu, x, "YR", "ZP"), F(pe, x, "YR", "ZP"), f"Flange da perna {n_}")
        for i, dy in enumerate((-95, 95)):
            r("coincidente", F(fu, f"{x}+12.5", f"YR+({dy})", "ZP+20"), F(pe, f"{x}+12", f"YR+({dy})", "ZP+20"), f"Guia {i + 1} da perna {n_}")
    eixo = F("Perna do trem E", "BITOLA/2-110", "YR", "ZR+25")
    r("distancia", P("ORIGEM", "XY"), eixo, "Altura do eixo das rodas", valor="RR")
    r("distancia", P("ORIGEM", "XZ"), eixo, "Eixo das rodas na origem", valor="0")
    # capô, tampa, escapes
    Y0 = Y(1450)
    r("contato", F(fu, "100", Y0, "100"), F("Capô do motor", "100", Y0, "100"), "Capô na parede de fogo")
    for i, x in enumerate((-300, 300)):
        r("coincidente", F(fu, f"{x}+15.5", Y0 + "+25", "0"), F("Capô do motor", f"{x}+15", Y0 + "+25", "0"), f"Guia {i + 1} do capô")
    yt = Y(2130)
    r("contato", F(fu, "0", yt + "+100", "505"), F("Tampa do tanque", "0", yt + "+100", "505"), "Tampa no gargalo")
    r("coincidente", F(fu, "30.5", yt, "480"), F("Tampa do tanque", "30", yt, "480"), "Guia da tampa")
    r("paralela", P(fu, "YZ"), P("Tampa do tanque", "YZ"), "Tampa alinhada", sentido="mesmo")
    ye = Y(1130)
    for n_, s in (("E", 1), ("D", -1)):
        c = f"Escapamento {n_}"
        r("contato", F("Capô do motor", str(472 * s), ye + "+56", "-285"), F(c, str(472 * s), ye + "+56", "-285"), f"Flange do escape {n_}")
        r("coincidente", F("Capô do motor", str(450 * s), ye, "-239.5"), F(c, str(450 * s), ye, "-240"), f"Encaixe do escape {n_}")
        r("paralela", P("Capô do motor", "XY"), P(c, "XY"), f"Escape {n_} para trás", sentido="mesmo")
    # asa: face inclinada do toco dá o diedro; a face e os furos do toco dão a incidência
    g = lambda x, z: (f"CORDA*({x}*cos(INCID)+{z}*sin(INCID))", f"CORDA*({z}*cos(INCID)-{x}*sin(INCID))")

    def no_toco(s, x, z, dz="0", d="0"):
        """ponto da junta: (x, z) da corda, dz para cima e d para dentro, na inclinação do diedro"""
        a, b = g(x, z)
        v = f"({b}+{dz})"
        return (f"{s}*(XT-{v}*sin(DIEDRO)-({d})*cos(DIEDRO))", f"YA+{a}", f"ZA+{v}*cos(DIEDRO)-({d})*sin(DIEDRO)")
    for n_, s in (("E", 1), ("D", -1)):
        pa, fl, ai, ba = f"Painel da asa {n_}", f"Flape {n_}", f"Aileron {n_}", f"Barra de pulverização {n_}"
        r("contato", F(fu, *no_toco(s, .4, .02)), F(pa, "0", "CORDA*0.4", "CORDA*0.02"), f"Raiz da asa {n_}")
        for i, (x, ra) in enumerate(((.25, 25), (.58, 18))):
            r("coincidente", F(fu, *no_toco(s, x, .018, str(ra + .5), "40")), F(pa, str(-40 * s), k("CORDA", x), f"CORDA*0.018+{ra}"), f"Pino {i + 1} da asa {n_}")
        for nome, a, b in VAOS_ASA:
            m = fl if nome == "flape" else ai
            xm = f"{s}*({est(a, b, .2)})"
            yh, zh = k("CORDA", .75), k("CORDA", HA[0])
            junta(m, F(pa, xm, yh, f"{zh}+8.5"), F(m, xm, yh, f"{zh}+8"), [xm, yh, zh], [xm, yh, zh], X, Y_, ["-30", "0"] if nome == "flape" else ["-20", "20"])
        for i, f in enumerate((.12, .45, .78)):
            xs = f"{s}*LP*{f}"
            if i == 0:
                r("contato", F(pa, xs, "CORDA*0.55+25", "-125"), F(ba, xs, "CORDA*0.55+25", "-125"), f"Sapata da barra {n_}")
            if i != 1:
                r("coincidente", F(pa, xs, "CORDA*0.55+8.25", "-110"), F(ba, xs, "CORDA*0.55+8", "-110"), f"Pino {i + 1} da barra {n_}")
        es, pr = f"Estabilizador {n_}", f"Profundor {n_}"
        r("contato", F(fu, f"{s}*XS", "YS+CS*0.35", "ZS"), F(es, "0", "CS*0.35", "0"), f"Raiz do estabilizador {n_}")
        for i, (x, ra) in enumerate(((.2, 16), (.48, 12))):
            r("coincidente", F(fu, f"{s}*(XS-20)", k("CS", x, "YS"), f"ZS+{ra + .5}"), F(es, str(-20 * s), k("CS", x), str(ra)), f"Pino {i + 1} do estabilizador {n_}", virar=s > 0)
        _, a, b = VAO_EST
        xm = f"{s}*({est(a, b, .2)})"
        yh, zh = k("CS", .64), k("CS", HS[0])
        junta(pr, F(es, xm, yh, f"{zh}+8.5"), F(pr, xm, yh, f"{zh}+8"), [xm, yh, zh], [xm, yh, zh], X, Y_, ["-25", "25"])
    # deriva e leme
    r("contato", F(fu, "0", "COMP*0.885", "ZD"), F("Deriva", "0", "COMP*0.885", "ZD"), "Deriva no berço")
    for i, (y, ra) in enumerate((("COMP*0.862", 14), ("COMP*0.905", 12))):
        r("coincidente", F(fu, str(ra + .5), y, "ZD-40"), F("Deriva", str(ra), y, "ZD-40"), f"Pino {i + 1} da deriva")
    z0 = Z_DOB[0]
    junta("Leme", F("Deriva", "8.5", "YL", z0), F("Leme", "8", "YL", z0), ["0", "YL", z0], ["0", "YL", z0], Z, Y_, ["-25", "25"])
    # a roda antes do garfo: encaixada depois, ela puxaria o garfo já montado para fora do neutro
    junta("Roda da bequilha", F("Garfo da bequilha", "0", "YB", "ZB+9"), F("Roda da bequilha", "0", "0", "9.5"), ["0", "YB", "ZB"], ["0", "0", "0"], X, Y_)
    junta("Bequilha", F(fu, "20.5", "YL-150", "-120"), F("Garfo da bequilha", "20", "YL-150", "-120"), ["0", "YL-150", "-120"], ["0", "YL-150", "-120"], Z, Y_, ["-25", "25"])
    junta("Hélice", F("Capô do motor", "41", "400", "0"), F("Hélice", "40", "400", "0"), ["0", "400", "0"], ["0", "400", "0"], Y_, ["1", "0", "0"])
    for n_, s in (("E", 1), ("D", -1)):
        c = f"Perna do trem {n_}"
        xm = f"{s}*BITOLA/2"
        junta(f"Roda principal {n_}", F(c, xm, "YR", "ZR+25"), F(f"Roda principal {n_}", "0", "0", "25.5"), [xm, "YR", "ZR"], ["0", "0", "0"], X, Y_)
    for nome, a, b, q in (("Ailerons opostos", "Aileron E", "Aileron D", "-1"), ("Flapes juntos", "Flape E", "Flape D", "1"),
                          ("Profundores juntos", "Profundor E", "Profundor D", "1"), ("Leme com a bequilha", "Leme", "Bequilha", "1")):
        M["acoplamentos"].append(dict(nome=nome, a=a, b=b, razao=q))
    M["posicoes"] = [dict(nome="Neutra", juntas=[]),
                     dict(nome="Superfícies defletidas", juntas=[["Aileron E", "18"], ["Flape E", "-28"], ["Profundor E", "20"], ["Leme", "20"], ["Hélice", "25"]])]
    return M


def tudo():
    PECAS.clear()
    PECAS.append(mestre())
    fuselagem(); capo(); helice(); tampa(); deriva(); leme()
    for l, q in (("e", "esquerdo"), ("d", "direito")):
        painel_asa(l); estabilizador(l); escape(l); barra(l); perna(l)
        for nome, a, b in VAOS_ASA:
            movel(f"{nome}_{l}.fkp", f"{nome.capitalize()} {q}", ["CORDA", "LP", "PONTA"], ASA, HA, .75, "CORDA", a, b, BRANCO, l)
        movel(f"profundor_{l}.fkp", f"Profundor {q}", ["CS", "LS"], CAUDA, HS, .64, "CS", VAO_EST[1], VAO_EST[2], BRANCO, l)
    roda("roda.fkp", "Roda principal", "RR", 190, "25.5", 48, ["RR"])
    roda("roda_bequilha.fkp", "Roda da bequilha", "RB", 66, "9.5", 26, ["RB"])
    garfo()
    return dict(pecas=PECAS, montagem=montagem())


if __name__ == "__main__":
    json.dump(tudo(), open(sys.argv[1], "w", encoding="utf8"), ensure_ascii=False, indent=1)
    print(len(PECAS), "peças;", {a: round(b, 3) for a, b in valores().items()})
