"""Plástico, PMI, malha, forma do sketch 3D e as bancadas que sobram."""
import math

from icones2.iso import Cena, arco, circulo, ret, soma, vezes, menos, normal, ponto

FI = (1 + 5 ** 0.5) / 2
VERTICES = [(-1, FI, 0), (1, FI, 0), (-1, -FI, 0), (1, -FI, 0), (0, -1, FI), (0, 1, FI), (0, -1, -FI), (0, 1, -FI), (FI, 0, -1), (FI, 0, 1), (-FI, 0, -1), (-FI, 0, 1)]
FACES = [(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6), (7, 1, 8),
         (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9), (4, 9, 5), (2, 4, 11), (6, 2, 10), (8, 6, 7), (9, 8, 1)]


def icosa(c, centro=(0, 0, 0), r=10, papel="B", fora=()):
    """Corpo facetado; `fora` são as faces arrancadas (voltadas para quem vê)."""
    k = r / math.sqrt(1 + FI * FI)
    faces = []
    for f in FACES:
        pts = [soma(centro, vezes(VERTICES[i], k)) for i in f]
        faces.append(pts)
    frente = sorted((f for f in faces), key=lambda f: -ponto(normal(f), (1, 1, 1)))
    for i, f in enumerate(frente):
        if i not in fora:
            c.face(f, papel)
    return frente


def desenhar(p, g):
    MAIS, C, S = g.MAIS, g.C, g.S

    def peca(nome, c, **kw):
        p.peca(nome, c, **kw)

    # ---------- plástico: o piso que já existia e o recurso ----------
    def piso(x=24, y=20):
        c = Cena()
        c.caixa(0, 0, -3, x, y, 0, "B")
        return c

    c = piso(24, 24)
    c.cilindro(12, 12, 6, 0, 14, "R", furo=2.8)
    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        a, b = (12 + 5.8 * dx, 12 + 5.8 * dy), (12 + 11.5 * dx, 12 + 11.5 * dy)
        c.folha([[(a[0], a[1], 0), (b[0], b[1], 0)], [(a[0], a[1], 9), (b[0], b[1], 0.5)]], "R")
    peca("pl_boss", c)

    c = piso()
    # perfil (y, z) do gancho, esticado em x
    c.prisma([(9, 0), (13, 0), (13, 14), (18, 14), (18, 16), (13, 23), (9, 23)], 7, 17, "R", eixo="x")
    peca("pl_snap", c)

    c = piso(24, 18)
    c.caixa(0, 0, 0, 24, 8, 10, "B")
    c.caixa(0, 0, 10, 24, 4, 16, "R")
    peca("pl_lip", c)

    c = piso(24, 18)
    c.prisma([(0, 0), (10, 0), (10, 14), (7, 14), (7, 8), (3, 8), (3, 14), (0, 14)], 0, 24, "B", eixo="x")
    for f in list(c.faces):
        pts = f[0][0]
        if all(2.9 < v[1] < 7.1 and v[2] > 7.9 for v in pts):
            c.faces[c.faces.index(f)] = (f[0], "R", f[2], f[3])
    c.linha([(24, 3, 14), (24, 3, 8), (24, 7, 8), (24, 7, 14)], "R")
    peca("pl_ranhura", c)

    c = Cena()
    c.prisma(ret(0, 0, 26, 24), -3, 0, "B", furos=[ret(5 + 6 * i, 4, 8 + 6 * i, 20) for i in range(3)])
    for i in range(3):
        u = ret(5 + 6 * i, 4, 8 + 6 * i, 20)
        c.linha([(x, y, 0) for x, y in u + u[:1]], "R")
    peca("pl_grelha", c)

    # ---------- PMI: a mesma peça, a anotação em RES ----------
    def bloco(x=24, y=16, z=12, papel="B"):
        c = Cena()
        c.caixa(0, 0, 0, x, y, z, papel)
        return c

    def cota(c, a, b, fora):
        """Linhas de chamada e cota entre a e b, afastada pelo vetor `fora`."""
        a2, b2 = soma(a, fora), soma(b, fora)
        c.linha([a, soma(a, vezes(fora, 1.25))], "R")
        c.linha([b, soma(b, vezes(fora, 1.25))], "R")
        c.seta(a2, b2, "R", dupla=True)

    c = bloco()
    cota(c, (0, 16, 0), (24, 16, 0), (0, 9, 0))
    peca("pmi_linear", c)

    c = Cena()
    # perfil (z, x): a face inclinada é o que se mede
    c.prisma([(0, 0), (0, 24), (5, 24), (16, 10), (16, 0)], 0, 12, "B", eixo="y")
    arco_ = [(24 - 12 * math.cos(math.radians(a)), 12, 12 * math.sin(math.radians(a))) for a in range(0, 39, 6)]
    c.linha(arco_, "R")
    c.ponta(arco_[-1], arco_[-2])
    c.ponta(arco_[0], arco_[1])
    peca("pmi_angulo", c)

    def arredondado():
        perfil = [(0, 0), (16, 0), (16, 6)] + arco(8, 6, 8, 0, 90)[1:] + [(0, 14)]
        c = Cena()
        c.prisma(perfil, 0, 20, "B", eixo="x")
        return c

    c = arredondado()
    meio = (20, 8 + 8 * 0.707, 6 + 8 * 0.707)
    c.seta((20, 26, 22), meio, "R")
    c.linha([(20, 26, 22), (20, 34, 22)], "R")
    peca("pmi_raio", c)

    c = arredondado()
    fora = [(20, y, z) for y, z in arco(8, 6, 16, 0, 90)]
    c.linha(fora, "R")
    c.linha([(20, 16, 6), (20, 26, 6)], "R")
    c.linha([(20, 8, 14), (20, 8, 24)], "R")
    c.ponta(fora[-1], fora[-2])
    c.ponta(fora[0], fora[1])
    peca("pmi_arco", c)

    c = Cena()
    c.cilindro(0, 0, 10, 0, 18, "B")
    a, b = (-7.07, 7.07, 18), (7.07, -7.07, 18)
    c.seta(a, b, "R", dupla=True)
    c.linha([b, (13, -13, 18), (19, -13, 18)], "R")
    peca("pmi_diametro", c)

    c = bloco(18, 16, 12)
    c.face([(18, 3, 2), (18, 13, 2), (18, 13, 10), (18, 3, 10)], "R")
    c.linha([(18, 3, 2), (18, 13, 2), (18, 13, 10), (18, 3, 10), (18, 3, 2)], "R")
    c.no((18, 8, 6), "R")
    c.linha([(18, 8, 6), (30, 0, 14), (36, -4, 14)], "R")
    peca("pmi_feature", c)

    def anotado(nome, R, fr=None, b=""):
        c = Cena()
        c.caixa(0, 0, 0, 16, 14, 10, "B")
        p.peca(nome, c, R=R, b=b, area=(4, 19, 29, 44), fr=fr)

    def medida(nome, R):
        c = Cena()
        c.caixa(0, 0, 0, 20, 14, 8, "B")
        p.peca(nome, c, R=R, area=(10, 4, 38, 24), fr="")

    def chamada(*xs):
        return "".join(f"M{x} 25v19" for x in xs)

    medida("pmi_base", chamada(6) + "M24 25v8M42 36v8" + g.S2(7, 31, 23, 31, 4) + g.S2(7, 41, 41, 41, 4))
    medida("pmi_cadeia", chamada(6, 24, 42) + g.S2(7, 37, 23, 37, 4) + g.S2(25, 37, 41, 37, 4))
    medida("pmi_ordenada", chamada(6, 20, 31, 42) + "M6 28h36" + C(6, 28, 3))

    anotado("pmi_nota", g.L((17, 27), (26, 12), (44, 12)) + "M30 5h13M30 18h9")
    anotado("pmi_baloes", C(34, 13, 9) + g.L((28, 20), (19, 29)) + "M32 10l3-2v10")
    anotado("pmi_legenda", g.TABELA(21, 30, 23, 13, 2, 2))
    anotado("pmi_captura", g.Q(22, 8, 22, 16) + C(33, 16, 4.5) + g.L((27, 8), (29, 5), (37, 5), (39, 8)))
    anotado("pmi_captura_modelo", g.Q(23, 9, 20, 14) + C(33, 16, 4) + g.L((28, 9), (30, 6), (36, 6), (38, 9)), b=g.Q(19, 2, 27, 25))
    anotado("pmi_referencia", g.Q(31, 4, 13, 13) + g.L((37.5, 17), (37.5, 24)) + g.Z((32.5, 30), (37.5, 23.5), (27, 25)))
    anotado("pmi_rugosidade", g.L((21, 14), (27, 25), (38, 6), (45, 6)) + "M25 21h10")
    anotado("pmi_solda", g.L((18, 28), (27, 13), (45, 13)) + g.Z((31, 13), (41, 13), (31, 4)))
    anotado("pmi_tolerancia", g.TABELA(19, 5, 26, 11, 1, 3) + g.L((26, 16), (19, 28)))

    # ---------- malha: um corpo facetado ----------
    c = Cena()
    frente = icosa(c, papel="B", fora=(0,))
    c.face(frente[0], "R")
    c.linha(frente[0] + frente[0][:1], "R")
    peca("malha_reparar", c, R=MAIS(39, 39, 5), area=(4, 4, 39, 39))

    c = Cena()
    icosa(c, papel="R")
    for f in FACES:
        pts = [vezes(VERTICES[i], 10 / math.sqrt(1 + FI * FI)) for i in f]
        if ponto(normal(pts), (1, 1, 1)) > 0:
            meio = [vezes(soma(a, b), 0.5) for a, b in zip(pts, pts[1:] + pts[:1])]
            c.linha(meio + meio[:1], "B", trac=True)
    peca("malha_decimar", c)

    c = Cena()
    icosa(c, (0, 0, 0), 9, "B")
    icosa(c, (9, -5, 5), 8, "R")
    peca("malha_booleana", c)

    for nome, malha_primeiro in (("malha_solido", True), ("solido_malha", False)):
        c = Cena()
        ico, cx = ((0, 12, 6), (14, -4, 0)) if malha_primeiro else ((15, -3, 6), (0, 13, 0))
        icosa(c, ico, 8, "B" if malha_primeiro else "R")
        c.caixa(cx[0] - 5, cx[1] - 5, 0, cx[0] + 5, cx[1] + 5, 11, "R" if malha_primeiro else "B")
        p.peca(nome, c, R="M19 8h11M26 4l4 4-4 4", area=(4, 12, 44, 44))

    # ---------- projeto: versões e qualidade do modelo ----------
    c = Cena()
    c.caixa(0, 0, 0, 12, 12, 14, "B")
    c.caixa(16, -16, 0, 28, -4, 14, "B")
    c.cilindro(22, -10, 3.5, 14, 19, "R")
    p.peca("comparar_versoes", c, R=g.S2(16, 41, 32, 41, 4))

    c = Cena()
    c.caixa(0, 0, 0, 16, 16, 14, "B")
    p.peca("qualidade_modelo", c, R=g.C(34, 34, 9) + g.CHECK(34, 34, 5), area=(4, 4, 36, 36), fr=g.C(34, 34, 9))

    # ---------- sketch: a laje de trabalho e o lápis ----------
    def laje():
        c = Cena()
        c.caixa(0, 0, 0, 24, 24, 3.5, "B")
        return c

    lapis = "M22 29l2-7 15-17 6 5-15 17zM35 10l6 5"
    p.peca("sketch", laje(), R=lapis, area=(4, 17, 40, 43), fr=lapis[:lapis.index("M35")])
    p.peca("sk_concluir", laje(), R=g.L((14, 17), (22, 25), (40, 7)), area=(5, 17, 43, 43))

    c = Cena()
    c.caixa(0, 0, -3, 26, 22, 0, "B")
    c.revolucao([(8, 0), (4, 15)], 13, 11, "R")
    c.face([(13 + 4 * math.cos(math.radians(a)), 11 + 4 * math.sin(math.radians(a)), 15) for a in range(0, 360, 15)], "R")
    c.linha([(13, 11, 27), (13, 11, 17)], "R")
    c.ponta((13, 11, 16), (13, 11, 27))
    peca("impressao_mesa", c)
