# SPDX-License-Identifier: LGPL-2.1-or-later
"""Kart, segunda rodada (B416), etapa 1: chassi rolante. Escreve o roteiro (peças, restrições, juntas) que
a oficina do avião e o programa `kart2.rs` executam, e confere no papel a direção e a corrente.

uso: python kart2.py SAIDA.json

Eixos em mm: X para a frente (0 no eixo traseiro), Y para a esquerda do piloto, Z para cima (0 no chão).
Medidas de partida: as do mestre da primeira rodada. O que mudou está em plano.md.
"""
import json, math, pathlib, re, sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "aviao"))
from aviao import Peca, n  # escrita de peças, a mesma do avião

ACO, PRETO, VERMELHO = [176, 180, 186], [30, 31, 33], [196, 36, 34]
DOURADO, LARANJA, CINZA = [201, 162, 74], [232, 120, 30], [92, 96, 102]

MESTRE = [
    ("EE", "1040", "", "entre-eixos"), ("BT", "1170", "", "bitola traseira"), ("BD", "1040", "", "bitola dianteira"),
    ("PM", "700", "", "distância entre pinos-mestres"), ("ZT", "138", "", "altura do eixo traseiro"), ("ZD", "130", "", "altura do eixo dianteiro"),
    ("LQ", "600", "", "distância entre longarinas"), ("PASSO", "7.774", "", "passo da corrente 219"), ("NP", "11", "n", "dentes do pinhão"),
    ("NC", "82", "n", "dentes da coroa"), ("ELOS", "106", "n", "elos da corrente"),
    ("DC", "PASSO/4*(ELOS-(NP+NC)/2+sqrt((ELOS-(NP+NC)/2)^2-8*((NC-NP)/6.283185307179586)^2))", "", "centros que fecham em elos inteiros"),
]
V = {}
for _n, _e, *_ in MESTRE:
    V[_n] = eval(_e.replace("^", "**"), {"sqrt": math.sqrt}, V)


def val(e):
    return float(eval(str(e).replace("^", "**"), {}, V))


# ------------------------------------------------------------------ direção: contas
INCL = 50                                   # coluna, em graus com o chão
A = (-math.cos(math.radians(INCL)), 0, math.sin(math.radians(INCL)))   # sentido da coluna, de baixo para cima
EX = (A[2], 0, -A[0])                       # x local da coluna, para a frente e para cima
BRACO, RECUO, ZB = 100, 50, 126             # braço da manga; raio da placa da coluna; altura das esferas
TIP = BRACO * (V["PM"] / 2) / V["EE"]       # braço aponta para o meio do eixo traseiro (Ackermann)
P0 = (925, 20, ZB)                          # esfera esquerda da placa, no neutro
L = tuple((P0[0], 0, P0[2])[i] + RECUO * EX[i] - 18 * A[i] for i in range(3))   # origem da coluna
B0 = (V["EE"] - BRACO, V["PM"] / 2 - TIP, ZB)
LT = math.dist(P0, B0)
TUBO_COL = (840, 45)                        # travessa que segura a coluna (x, z)
_d = (TUBO_COL[0] - L[0], TUBO_COL[1] - L[2])
TL = (_d[0] * EX[0] + _d[1] * EX[2], _d[0] * A[0] + _d[1] * A[2])   # a mesma, no sistema da coluna


def esfera_placa(lado, t):
    """esfera da placa com a coluna girada `t` graus"""
    c, s = math.cos(math.radians(t)), math.sin(math.radians(t))
    x, y = -RECUO * c - lado * 20 * s, -RECUO * s + lado * 20 * c
    return tuple(L[i] + x * EX[i] + (y if i == 1 else 0) + 18 * A[i] for i in range(3))


def esfera_manga(lado, d):
    c, s = math.cos(math.radians(d)), math.sin(math.radians(d))
    x, y = -BRACO, -lado * TIP
    return (V["EE"] + x * c - y * s, lado * V["PM"] / 2 + x * s + y * c, ZB)


def manga(lado, t):
    """giro da manga que mantém o tirante no comprimento, pelo ramo que sai do neutro"""
    f = lambda d: math.dist(esfera_placa(lado, t), esfera_manga(lado, d)) - LT
    d = 0.
    for _ in range(60):
        h = 1e-5
        passo = f(d) / ((f(d + h) - f(d - h)) / (2 * h))
        d -= max(-5, min(5, passo))
    assert abs(f(d)) < 1e-9, (lado, t)
    return d


# ------------------------------------------------------------------ corrente: contas
def fases():
    """Giro de cada roda, em graus, que põe um vão de dente no rolo do meio do abraço, e o maior desvio
    entre rolo e vão. Repete `Caminho` do gerador: rolos a espaço igual no laço, vão 0 em +X, pinhão na
    origem e coroa em +X. O gerador espaça pelo arco e a roda pela corda, por isso o desvio não é zero."""
    zs = (int(V["NP"]), int(V["NC"]))
    r1, r2 = (V["PASSO"] / math.sin(math.pi / z) / 2 for z in zs)
    c = V["DC"]
    g = math.asin((r2 - r1) / c)
    reta, a2, a1 = math.sqrt(c * c - (r2 - r1) ** 2), r2 * (math.pi + 2 * g), r1 * (math.pi - 2 * g)
    e = (2 * reta + a1 + a2) / V["ELOS"]
    s = [0] + [i * e for i in range(1, int(V["ELOS"]))]
    coroa = [-math.pi / 2 - g + (x - reta) / r2 for x in s if reta <= x <= reta + a2]
    pinhao = [math.pi / 2 + g + (x - 2 * reta - a2) / r1 for x in s if x >= 2 * reta + a2]
    saida = []
    for z, r, angs, meio in ((zs[0], r1, pinhao, math.pi), (zs[1], r2, coroa, 0)):
        p = 2 * math.pi / z
        volta = lambda a: (a + p / 2) % p - p / 2
        fi = volta(min(angs, key=lambda a: abs(a - meio)))
        saida.append((math.degrees(fi), max(abs(volta(a - fi)) for a in angs) * r))
    return saida


# ------------------------------------------------------------------ peças
PECAS = []


class P(Peca):
    def __init__(s, arquivo, nome, cor, acab="Acetinado", material="Aço 1045"):
        super().__init__(arquivo, nome, material=material, pn="K2-" + arquivo[:-4].upper())
        s.corpo(nome, cor, acab)
        PECAS.append(s.d)

    def cil(s, eixo, c, r, a, b, op="Add", nome=None):
        """cilindro paralelo a um eixo, de `a` a `b` nele; `c` são as outras duas coordenadas (XY, XZ ou YZ)"""
        if val(a) > val(b):
            a, b = b, a
        base, de, rev = {"X": ("YZ", a, False), "Y": ("XZ", b, False), "Z": ("XY", a, False)}[eixo]
        return s.ext(s.circ(s.plano(base, de), (c[0], c[1], r)), f"({b})-({a})", op, rev, nome=nome)

    def placa(s, base, pts, a, b, op="Add", nome=None):
        """polígono no plano `base`, com espessura de `a` a `b` na coordenada que sobra"""
        de = b if base == "XZ" else a
        return s.ext(s.poli(s.plano(base, de), pts), f"({b})-({a})", op, nome=nome)

    def anel(s, perfil, eixo="Y", op="Add", nome=None):
        """perfil (raio, posição) girado em volta do eixo da peça"""
        pl, pts = ("XY", perfil) if eixo == "Y" else ("XZ", perfil)
        return s.rev(s.poli(pl, pts), eixo, op, nome=nome)

    def esfera(s, c, r, op="Add", nome=None):
        """esfera de centro `c`, girada em volta de uma linha vertical"""
        sk = s.esb(s.plano("XZ", c[1]), [("c", c[0], c[2]), ("a", c[0], f"({c[2]})-{r}"), ("b", c[0], f"({c[2]})+{r}")], [["a", "c", "a", "b"], ["l", "b", "a"]])
        return s.rev(sk, s.linha([str(x) for x in c], "Z"), op, nome=nome)


def ret(x0, x1, y0, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def quadro():
    p = P("quadro.fkp", "Quadro", VERMELHO, "Brilhante", "Aço 1020")
    tubos = [("X", (f"{s}LQ/2", 45), -80, "EE+60") for s in ("", "-")]
    tubos += [("Y", (x, 45), "-LQ/2", "LQ/2") for x in (-65, 420, TUBO_COL[0], "EE+45")]
    for i, t in enumerate(tubos):
        p.cil(t[0], t[1], 15, t[2], t[3], nome=f"Tubo {i + 1}")
    for i, t in enumerate(tubos):
        f = 3 if t[0] == "Y" else 0    # a parede da ponta fecha a travessa na longarina
        p.cil(t[0], t[1], "12.6", f"({t[2]})+{f}", f"({t[3]})-{f}", "Cut", f"Vazio {i + 1}")
    for l, s in (("E", 1), ("D", -1)):
        q = lambda v: n(v * s)
        a, b = sorted((294 * s, 306 * s))
        p.placa("XZ", ret(-52, 52, 40, 190), a, b, nome=f"Suporte do mancal {l}")
        p.cil("Y", (0, "ZT"), 36, a, b, "Cut", f"Furo do mancal {l}")
        c = [(q(290), 30), (q(302), 30), (q(302), 88), (q(368), 88), (q(368), 100), (q(302), 100), (q(302), 160), (q(368), 160), (q(368), 172), (q(290), 172)]
        p.placa("YZ", c, "EE-15", "EE+15", nome=f"Garfo da manga {l}")
        p.cil("Z", ("EE", f"{'-' if s < 0 else ''}PM/2"), 5, 80, 180, "Cut", f"Furo do pino-mestre {l}")
    p.placa("XY", ret("DC-60", "DC+110", -345, -200), 55, 68, nome="Mesa do motor")
    for i, x in enumerate(("DC-40", "DC+90")):
        p.cil("Z", (x, -225), 4, 50, 75, "Cut", f"Furo do motor {i + 1}")


def traseira():
    p = P("mancal.fkp", "Mancal", CINZA)
    p.anel([("25.2", -11), (44, -11), (44, -6), (36, -6), (36, 6), ("25.2", 6)], nome="Mancal")
    p = P("eixo.fkp", "Eixo traseiro", ACO, "MetalEscovado")
    p.anel([("22.5", -520), (25, -520), (25, 520), ("22.5", 520)], nome="Eixo")
    p = P("cubo.fkp", "Cubo traseiro", ACO, "MetalEscovado", "Alumínio 6061")
    p.anel([(25, 440), (38, 440), (38, 530), (52, 530), (52, 540), (20, 540), (20, 550), (0, 550), (0, 520), (25, 520)], nome="Cubo")
    for k in range(3):
        a = math.radians(90 + 120 * k)
        p.cil("Y", (n(36 * math.cos(a)), n(36 * math.sin(a))), 4, 515, 541, "Cut", f"Furo da roda {k + 1}")
    p = P("disco.fkp", "Disco de freio", ACO, "MetalPolido")
    p.anel([(25, -3), (100, -3), (100, 3), (40, 3), (40, 27), (25, 27)], nome="Disco")
    for k in range(12):
        a = math.radians(30 * k)
        p.cil("Y", (n(75 * math.cos(a)), n(75 * math.sin(a))), 7, -4, 4, "Cut", f"Alívio {k + 1}")


def roda(arq, nome, re, larg, disco, miolo):
    p = P(arq, nome, DOURADO, "MetalEscovado", "Alumínio 6061")
    a = larg / 2 - 10
    p.anel([("60.5", -a), (68, -a), (68, -a + 4), ("63.5", -a + 4), ("63.5", a - 4), (68, a - 4), (68, a), ("60.5", a)], nome="Aro")
    ri, y0, y1 = miolo
    p.anel([(ri, disco), (62, disco), (62, disco + 8), (ri, disco + 8)], nome="Disco do aro")
    if y0 is not None:
        p.anel([(ri, y0), (24, y0), (24, y1), (ri, y1)], nome="Cubo")
    else:
        for k in range(3):
            t = math.radians(90 + 120 * k)
            p.cil("Y", (n(36 * math.cos(t)), n(36 * math.sin(t))), 4, disco - 1, disco + 9, "Cut", f"Furo {k + 1}")
    p.corpo("Pneu", PRETO, "Borracha", id="pneu")
    b = larg / 2
    p.anel([("63.5", -a + 4), (75, -b), (re - 14, -b), (re, -b + 14), (re, b - 14), (re - 14, b), (75, b), ("63.5", a - 4)], nome="Pneu")


def direcao():
    for l, s in (("e", 1), ("d", -1)):
        p = P(f"manga_{l}.fkp", f"Manga de eixo {'esquerda' if s > 0 else 'direita'}", ACO, "MetalEscovado")
        p.cil("Z", (0, 0), 11, -29, 29, nome="Tubo do pino-mestre")
        p.cil("Y", (0, 0), 13, 0, 124 * s, nome="Encosto")
        p.cil("Y", (0, 0), "8.5", 0, 230 * s, nome="Ponta de eixo")
        t = (-BRACO, -s * TIP)
        u = (t[0] / math.hypot(*t), t[1] / math.hypot(*t))
        w = (-u[1] * 8, u[0] * 8)
        p.placa("XY", [(n(w[0]), n(w[1])), (n(t[0] + w[0]), n(t[1] + w[1])), (n(t[0] - w[0]), n(t[1] - w[1])), (n(-w[0]), n(-w[1]))], -28, -19, nome="Braço")
        p.cil("Z", (n(t[0]), n(t[1])), 8, -28, -19, nome="Ponta do braço")
        p.cil("Z", (n(t[0]), n(t[1])), "3.5", -20, -4, nome="Haste da esfera")
        p.esfera((n(t[0]), n(t[1]), "-4"), 7, nome="Esfera")
        p.cil("Z", (0, 0), 5, -40, 40, "Cut", "Furo do pino-mestre")
    p = P("pino.fkp", "Pino-mestre", CINZA)
    p.anel([(0, -45), (5, -45), (5, 42), (9, 42), (9, 49), (0, 49)], "Z", nome="Pino")
    p = P("suporte_coluna.fkp", "Suporte da coluna", VERMELHO, "Brilhante", "Aço 1020")
    x, z = TL
    p.placa("XZ", [(-11, 62), (-11, 318), (-26, 318), (n(x - 12), n(z + 6)), (n(x + 12), n(z))], -4, 4, nome="Alma")
    p.cil("Y", (n(x), n(z)), 21, -18, 18, nome="Abraçadeira")
    for i, a in enumerate((60, 290)):
        p.cil("Z", (0, 0), 14, a, a + 30, nome=f"Bucha {i + 1}")
    p.cil("Z", (0, 0), "10.2", 55, 325, "Cut", "Passagem da coluna")
    p.cil("Y", (n(x), n(z)), 15, -19, 19, "Cut", "Furo da abraçadeira")
    p = P("coluna.fkp", "Coluna de direção", ACO, "MetalEscovado")
    p.cil("Z", (0, 0), 10, -4, 470, nome="Coluna")
    p.placa("XY", [(14, -12), (14, 12), (-50, 31), (-62, 20), (-62, -20), (-50, -31)], -4, 4, nome="Placa dos tirantes")
    for s in (1, -1):
        p.cil("Z", (-RECUO, 20 * s), "3.5", 3, 18, nome=f"Haste {s}")
        p.esfera((str(-RECUO), str(20 * s), "18"), 7, nome=f"Esfera {s}")
    p.cil("Z", (0, 0), 28, 470, 476, nome="Flange do volante")
    p.cil("Z", (0, 0), 8, 476, 486, nome="Guia do volante")
    p = P("volante.fkp", "Volante", PRETO, "Borracha", "Alumínio 6061")
    p.rev(p.circ("XZ", (150, 3, 11)), "Z", nome="Aro")
    p.cil("Z", (0, 0), 32, 0, 6, nome="Miolo")
    raio = p.placa("XY", ret(20, 145, -14, 14), 0, 6, nome="Raio")
    p.circular([raio], "Z", 3, "Raios")
    p.cil("Z", (0, 0), 8, -1, 7, "Cut", "Furo")
    p = P("tirante.fkp", "Tirante", ACO, "MetalPolido")
    for i, x in enumerate((0, LT)):
        p.esfera((n(x), "0", "0"), 11, nome=f"Terminal {i + 1}")
    p.cil("X", (0, 0), 5, 8, n(LT - 8), nome="Barra")
    for i, x in enumerate((0, LT)):
        p.esfera((n(x), "0", "0"), "7.2", "Cut", f"Assento {i + 1}")
        p.placa("XY", ret(n(x - 13), n(x + 13), -13, 13), -13, -1, "Cut", f"Saída da haste {i + 1}")


def motor():
    p = P("motor.fkp", "Motor", CINZA, "Acetinado", "Alumínio 6061")
    p.placa("XZ", ret(-60, 110, "68-ZT", 60), -335, -205, nome="Carcaça")
    for k in range(6):
        p.placa("XY", ret(-50, 100, -325, -215), 64 + 9 * k, 69 + 9 * k, nome=f"Aleta {k + 1}")
    p.placa("XY", ret(-20, 70, -300, -240), 59, 118, nome="Cilindro")
    p.cil("Y", (0, 0), "12.5", -336, -240, "Cut", "Alojamento da árvore")
    for i, x in enumerate((-40, 90)):
        p.cil("Z", (x, -225), 4, "67-ZT", "98-ZT", "Cut", f"Furo {i + 1}")
    p = P("arvore.fkp", "Árvore do motor", ACO, "MetalPolido")
    # ombro na altura em que o cubo do pinhão encosta: o dente fica no meio da corrente
    p.anel([(0, -372), (5, -372), (5, n(YR + W + HP)), (8, n(YR + W + HP)), (8, -330), ("12.3", -330), ("12.3", -242), (0, -242)], nome="Árvore")


# transmissão: largura do dente 0,9 × 4,6 e cubo de 0,8 × furo, como `roda_documento` gera
YC = -362                                   # face da corrente mais longe do piloto
W, HP = .9 * 4.6, 8.
YR = YC + (4.6 - W) / 2                     # face do dente (z = 0 das rodas)
TRANSMISSAO = dict(corrente="219", elos=int(V["ELOS"]), centros=V["DC"], arquivo="corrente.fkp",
                   rodas=[dict(arquivo="pinhao.fkp", dentes=int(V["NP"]), furo=10), dict(arquivo="coroa.fkp", dentes=int(V["NC"]), furo=50)])


# ------------------------------------------------------------------ montagem
def montagem():
    M = dict(nome="Kart, chassi rolante", arquivo="kart.fka", mestre="mestre.fkp", parametros=["EE", "PM", "ZT", "ZD", "DC"],
             componentes=[], restricoes=[], juntas=[], acoplamentos=[], posicoes=[], esfericas=[])
    t = lambda q: [str(x) for x in q]

    def comp(nome, arq, em=(0, 0, 0), giro=(0, 0, 0), **kw):
        M["componentes"].append(dict(nome=nome, arquivo=arq, em=t(em), giro=t(giro), **kw))

    def r(tipo, a, b, nome, **kw):
        M["restricoes"].append(dict(tipo=tipo, a=a, b=b, nome=nome, **kw))

    def junta(nome, a, b, em_a, em_b, dir, lim=None):
        x = t((1, 0, 0))
        M["juntas"].append(dict(nome=nome, a=dict(a, em=t(em_a), dir=dir, x=x), b=dict(b, em=t(em_b), dir=dir, x=x), limites=lim))
    F = lambda c, *q: dict(c=c, face=t(q))
    PL = lambda c, pl: dict(c=c, plano=pl)
    PT = lambda c, *q: dict(c=c, ponto=t(q))
    Y_, Z = t((0, 1, 0)), t((0, 0, 1))
    RODA = (0, n(180 * math.sqrt(.5)), n(180 * math.sqrt(.5)))   # x para trás, y para cima, z para a esquerda

    comp("Mestre", "mestre.fkp", fixo=True, visivel=False, esqueleto=True)
    comp("Quadro", "quadro.fkp", fixo=True)
    for l, s, g in (("E", 1, 0), ("D", -1, 180)):
        comp(f"Mancal {l}", "mancal.fkp", (3, 290 * s, "ZT+4"), (0, 0, g + 3))
    comp("Eixo traseiro", "eixo.fkp", (4, 5, "ZT+5"), (2, 0, 2))
    for l, s, g in (("E", 1, 0), ("D", -1, 180)):
        comp(f"Cubo {l}", "cubo.fkp", (3, 20 * s, "ZT+4"), (2, 0, g + 2))
        comp(f"Roda traseira {l}", "roda_tras.fkp", (3, 620 * s, "ZT+4"), (2, 0, g + 2))
    comp("Disco de freio", "disco.fkp", (2, 205, "ZT+2"), (0, 0, 2))
    comp("Coroa", "coroa.fkp", (2, n(YR - 3), "ZT+2"), RODA)
    comp("Motor", "motor.fkp", ("DC+3", 2, "ZT+6"), (0, 0, 2))
    comp("Árvore do motor", "arvore.fkp", ("DC+2", -3, "ZT+2"), (0, 0, 2))
    comp("Pinhão", "pinhao.fkp", ("DC+2", n(YR - 3), "ZT+2"), RODA)
    comp("Corrente", "corrente.fkp", ("DC+2", YC - 3, "ZT+2"), RODA)
    for l, s in (("E", 1), ("D", -1)):
        y = f"{'-' if s < 0 else ''}PM/2"
        comp(f"Manga {l}", f"manga_{l.lower()}.fkp", ("EE+2", y, "ZD+3"), (0, 0, 2))
        comp(f"Pino-mestre {l}", "pino.fkp", ("EE+2", y, "ZD+9"), (2, 0, 0))
        comp(f"Roda dianteira {l}", "roda_diant.fkp", ("EE+3", 530 * s, "ZD+3"), (2, 0, 2))
    coluna = (0, INCL - 90 + 2, 0)
    comp("Suporte da coluna", "suporte_coluna.fkp", (n(L[0] + 3), 2, n(L[2] + 3)), coluna)
    comp("Coluna", "coluna.fkp", (n(L[0] + 3), 1, n(L[2] + 3)), coluna)
    comp("Volante", "volante.fkp", (n(L[0] + 480 * A[0]), 1, n(L[2] + 480 * A[2])), coluna)
    for l, s in (("E", 1), ("D", -1)):
        g = math.degrees(math.atan2(s * (B0[1] - P0[1]), B0[0] - P0[0]))
        comp(f"Tirante {l}", "tirante.fkp", (P0[0] + 1, 20 * s, ZB + 1), (0, 0, n(g)))

    # eixo traseiro: mancal no furo do suporte, eixo girando no mancal, o resto preso ao eixo
    for l, s in (("E", 1), ("D", -1)):
        m, c, w = f"Mancal {l}", f"Cubo {l}", f"Roda traseira {l}"
        r("coincidente", F("Quadro", 36, 300 * s, "ZT"), F(m, 36, 0, 0), f"{m} no furo")
        r("contato", F("Quadro", 40, 294 * s, "ZT"), F(m, 40, -6, 0), f"Flange do {m.lower()}")
        r("paralela", PL("Quadro", "XY"), PL(m, "XY"), f"{m} em pé", sentido="mesmo")
        r("coincidente", F("Eixo traseiro", 25, 480 * s, 0), F(c, 25, 480, 0), f"{c} no eixo")
        r("contato", F("Eixo traseiro", "23.75", 520 * s, 0), F(c, 10, 520, 0), f"{c} na ponta")
        r("paralela", PL("Eixo traseiro", "XY"), PL(c, "XY"), f"Chaveta do {c.lower()}", sentido="mesmo")
        r("contato", F(c, 45, 540, 0), F(w, 45, -45, 0), f"{w} no flange")
        r("coincidente", F(c, 20, 545, 0), F(w, 20, -41, 0), f"{w} centrada")
        r("coincidente", F(c, 4, 530, 36), F(w, 4, -41, 36), f"Parafuso da {w.lower()}")
    r("coincidente", F("Eixo traseiro", 25, 215, 0), F("Disco de freio", 25, 15, 0), "Disco no eixo")
    r("distancia", PL("Eixo traseiro", "XZ"), PL("Disco de freio", "XZ"), "Lugar do disco", valor="200")
    r("paralela", PL("Eixo traseiro", "XY"), PL("Disco de freio", "XY"), "Chaveta do disco", sentido="mesmo")
    r("coincidente", F("Eixo traseiro", 25, -335, 0), F("Coroa", 25, 0, 25), "Coroa no eixo")
    r("distancia", PL("Eixo traseiro", "XZ"), PL("Coroa", "XY"), "Lugar da coroa", valor=n(-YR))
    # 90° mais o giro que casa os dentes com os rolos: longe de 0° o ângulo tem um lado só
    (fp, _), (fc, _) = fases()
    r("angulo", PL("Eixo traseiro", "YZ"), PL("Coroa", "XZ"), "Chaveta da coroa", valor=f"{90 + fc:.6f}")
    # motor na mesa, pinhão na árvore, corrente presa aos dois eixos: mudar o motor de lugar a leva junto
    r("contato", F("Quadro", "DC", -250, 68), F("Motor", 0, -250, "68-ZT"), "Motor na mesa")
    for i, x in enumerate((-40, 90)):
        r("coincidente", F("Quadro", f"DC+({x})+4", -225, 62), F("Motor", x + 4, -225, "80-ZT"), f"Parafuso {i + 1} do motor")
    r("coincidente", F("Árvore do motor", 5, -365, 0), F("Pinhão", 5, 0, 6), "Pinhão na árvore")
    r("contato", F("Árvore do motor", "6.5", n(YR + W + HP), 0), F("Pinhão", 7, 0, n(W + HP)), "Pinhão no ombro")
    r("angulo", PL("Árvore do motor", "YZ"), PL("Pinhão", "XZ"), "Chaveta do pinhão", valor=f"{90 + fp:.6f}")
    r("coincidente", PT("Corrente", 0, 0, 0), F("Árvore do motor", 5, -365, 0), "Corrente no pinhão")
    r("coincidente", PT("Corrente", "DC", 0, 0), F("Eixo traseiro", 25, -335, 0), "Corrente na coroa")
    r("distancia", PL("Quadro", "XZ"), PL("Corrente", "XY"), "Plano da corrente", valor=str(-YC))
    for l, s in (("E", 1), ("D", -1)):
        y, p = f"{'-' if s < 0 else ''}PM/2", f"Pino-mestre {l}"
        r("coincidente", F("Quadro", "EE+5", y, 166), F(p, 5, 0, 36), f"{p} no garfo")
        r("contato", F("Quadro", "EE+7", y, 172), F(p, 7, 0, 42), f"Cabeça do {p.lower()}")
        r("paralela", PL("Quadro", "YZ"), PL(p, "YZ"), f"{p} sem girar", sentido="mesmo")
    sc = "Suporte da coluna"
    r("coincidente", F("Quadro", TUBO_COL[0], 0, TUBO_COL[1] + 15), F(sc, n(TL[0]), 0, n(TL[1] - 15)), "Abraçadeira na travessa")
    r("coincidente", PL("Quadro", "XZ"), PL(sc, "XZ"), "Coluna no meio", sentido="mesmo")
    r("angulo", PL("Quadro", "XY"), PL(sc, "XY"), "Inclinação da coluna", valor=str(90 - INCL))
    r("contato", F("Coluna", 20, 0, 476), F("Volante", 20, 0, 0), "Volante no flange")
    r("coincidente", F("Coluna", 8, 0, 481), F("Volante", 8, 0, 3), "Volante centrado")
    r("paralela", PL("Coluna", "XZ"), PL("Volante", "XZ"), "Volante reto", sentido="mesmo")

    junta("Eixo traseiro", F("Mancal E", "25.2", 0, 0), F("Eixo traseiro", 25, 300, 0), (0, 0, 0), (0, 300, 0), Y_)
    junta("Motor", F("Motor", "12.5", -285, 0), F("Árvore do motor", "12.3", -285, 0), (0, -285, 0), (0, -285, 0), Y_)
    junta("Direção", F(sc, "10.2", 0, 75), F("Coluna", 10, 0, 75), (0, 0, 75), (0, 0, 75), Z, ["-45", "45"])
    for l, s in (("E", 1), ("D", -1)):
        y = f"{'-' if s < 0 else ''}PM/2"
        junta(f"Manga {l}", F("Quadro", "EE+5", y, 166), F(f"Manga {l}", 5, 0, 0), ("EE", y, "ZD"), (0, 0, 0), Z, ["-35", "35"])
        junta(f"Roda dianteira {l}", F(f"Manga {l}", "8.5", 170 * s, 0), F(f"Roda dianteira {l}", "8.6", 0, 20), (0, 170 * s, 0), (0, 0, 0), Y_)
        # esféricas: `kart2.rs` as põe depois, com os pontos já em mm
        M["esfericas"] += [dict(nome=f"Terminal da coluna {l}", a=dict(c="Coluna", p=[-RECUO, 20 * s, 18]), b=dict(c=f"Tirante {l}", p=[0, 0, 0])),
                           dict(nome=f"Terminal da manga {l}", a=dict(c=f"Manga {l}", p=[-BRACO, -s * TIP, -4]), b=dict(c=f"Tirante {l}", p=[LT, 0, 0]))]
    M["acoplamentos"].append(dict(nome="Corrente 11:82", a="Motor", b="Eixo traseiro", razao=f"{int(V['NP'])}/{int(V['NC'])}"))
    # graus que têm de sobrar: eixo com motor, direção, duas rodas da frente e o giro de cada tirante em si mesmo
    M["graus"] = 6
    M["provas"] = [dict(nome=f"volante em {v}°", junta="Direção", valor=v, espera=[["Manga E", manga(1, v)], ["Manga D", manga(-1, v)]]) for v in (-45, -20, 20, 45)]
    M["provas"].append(dict(nome="82° no motor", junta="Motor", valor=82, espera=[["Eixo traseiro", 11]]))
    M["provas"] += [dict(nome=f"roda dianteira {l}", junta=f"Roda dianteira {l}", valor=90, espera=[["Eixo traseiro", 0], ["Direção", 0]]) for l in "ED"]
    return M


def ligar(p):
    """liga à peça só os parâmetros do mestre que ela usa"""
    texto = json.dumps(p["itens"], ensure_ascii=False)
    p["ligar"] = [m[0] for m in MESTRE if re.search(rf"\b{m[0]}\b", texto)]


def conferir():
    dp = lambda z: V["PASSO"] / math.sin(math.pi / z)
    topo = lambda z: V["PASSO"] * (.6 + 1 / math.tan(math.pi / z))
    print(f"corrente: {V['ELOS']:.0f} elos fecham em {V['DC']:.3f} mm; primitivos {dp(V['NP']):.2f} e {dp(V['NC']):.2f}; coroa a {V['ZT'] - topo(V['NC']) / 2:.1f} mm do chão")
    for nome, (fi, erro) in zip(("pinhão", "coroa"), fases()):
        print(f"{nome}: vão no rolo com giro de {fi:.3f}°; maior desvio entre rolo e vão {erro:.3f} mm")
    print(f"tirante {LT:.3f} mm; origem da coluna {[round(x, 2) for x in L]}; abraçadeira em {[round(x, 2) for x in TL]} no sistema da coluna")
    for v in (-45, -20, 0, 20, 45):
        e, d = manga(1, v), manga(-1, v)
        dentro, fora = sorted((abs(e), abs(d)), reverse=True)
        ideal = math.degrees(math.atan(1 / (1 / math.tan(math.radians(fora)) - V["PM"] / V["EE"]))) if fora > 1e-6 else 0
        print(f"volante {v:4}°: manga E {e:7.3f}°, D {d:7.3f}°; roda de dentro {dentro:.2f}°, a de Ackermann para a de fora seria {ideal:.2f}°")
    assert abs(manga(1, 0)) < 1e-9 and abs(manga(1, 30) + manga(-1, -30)) < 1e-9, "a direção tem de ser simétrica"


def main(saida):
    mestre = Peca("mestre.fkp", "Mestre", params=MESTRE)
    mestre.d["publicar"] = True
    quadro(), traseira(), direcao(), motor()
    roda("roda_tras.fkp", "Roda traseira", 138, 210, -45, (20, None, None))
    roda("roda_diant.fkp", "Roda dianteira", 130, 130, -4, ("8.6", -38, 38))
    for p in PECAS:
        ligar(p)
        for i in p["itens"]:                # toda expressão de esboço tem de dar número
            for _, a, b in i.get("pts", []):
                val(a), val(b)
    M = montagem()
    nomes = {c["nome"] for c in M["componentes"]}
    arquivos = {p["arquivo"] for p in PECAS} | {"mestre.fkp", TRANSMISSAO["arquivo"]} | {x["arquivo"] for x in TRANSMISSAO["rodas"]}
    assert {c["arquivo"] for c in M["componentes"]} == arquivos, "peça sem componente, ou componente sem peça"
    for x in M["restricoes"] + M["juntas"] + M["esfericas"]:
        assert {x["a"]["c"], x["b"]["c"]} <= nomes, x["nome"]
        for e in (x["a"], x["b"]):
            [val(q) for q in e.get("face", e.get("ponto", []))]
    conferir()
    json.dump(dict(pecas=[mestre.d] + PECAS, montagem=M, transmissao=TRANSMISSAO), open(saida, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print(f"{len(PECAS)} peças modeladas e {len(TRANSMISSAO['rodas']) + 1} geradas, {len(nomes)} componentes, {len(M['restricoes'])} restrições, {len(M['juntas'])} revoluções, {len(M['esfericas'])} esféricas")


if __name__ == "__main__":
    main(sys.argv[1])
