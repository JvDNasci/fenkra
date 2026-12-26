"""Sólidos: a peça-base é um bloco em vista 2:1; a ação vai em RES."""
import math

from icones2.iso import Cena, arco, circulo, ret


def bloco(x=24, y=18, z=12, papel="B"):
    c = Cena()
    c.caixa(0, 0, 0, x, y, z, papel)
    return c


def filetado(c, perfil_topo, x0=0, x1=26, papel="R", largura=16, altura=14):
    """Bloco ao longo de x com a aresta da frente (y = largura, z = altura) trocada por `perfil_topo`,
    pontos (y, z) de (largura, ...) a (..., altura). O trecho trocado sai em `papel`."""
    perfil = [(0, 0), (largura, 0)] + list(perfil_topo) + [(0, altura)]
    n = len(perfil_topo)
    aneis = [[(x, y, z) for y, z in perfil] for x in (x0, x1)]
    for i in range(len(perfil)):
        j = (i + 1) % len(perfil)
        c.face([aneis[0][i], aneis[0][j], aneis[1][j], aneis[1][i]], papel if 2 <= i < n + 1 else "B")
    c.face(aneis[0][::-1])
    c.face(aneis[1])
    return c


def furado(c, x, y, z, cx, cy, r, papel="R", z0=0):
    """Bloco com furo passante; a parede do furo em `papel`."""
    fora = ret(0, 0, x, y)
    c.prisma(fora, z0, z, "B", tampas=(False, False))
    boca = circulo(cx, cy, r, 32)
    c.face([(u, v, z) for u, v in fora], "B", [[(u, v, z) for u, v in boca[::-1]]])
    for (u0, v0), (u1, v1) in zip(boca, boca[1:] + boca[:1]):
        c.face([(u1, v1, z0), (u0, v0, z0), (u0, v0, z), (u1, v1, z)], papel)


def bolso(c, x, y, z, x0, y0, x1, y1, fundo, papel="R"):
    """Bloco com um rebaixo retangular aberto no topo."""
    fora = ret(0, 0, x, y)
    boca = ret(x0, y0, x1, y1)
    c.prisma(fora, 0, z, "B", tampas=(True, False))
    c.face([(u, v, z) for u, v in fora], "B", [[(u, v, z) for u, v in boca[::-1]]])
    for (u0, v0), (u1, v1) in zip(boca, boca[1:] + boca[:1]):
        c.face([(u1, v1, fundo), (u0, v0, fundo), (u0, v0, z), (u1, v1, z)], papel)
    c.face([(u, v, fundo) for u, v in boca], papel)


def helice(cx, cy, r, z0, z1, voltas, passos=120):
    return [(cx + r * math.cos(2 * math.pi * voltas * i / passos), cy + r * math.sin(2 * math.pi * voltas * i / passos),
             z0 + (z1 - z0) * i / passos) for i in range(passos + 1)]


def quadro_z(z, x0, y0, x1, y1):
    return [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z), (x0, y0, z)]


def desenhar(p, g):
    MAIS, XIS, CURSOR = g.MAIS, g.XIS, g.CURSOR

    # ---------- extrusão e suas terminações: laje com o perfil e coluna que sobe ----------
    def laje(x=24, z=3, papel="B", z0=0):
        c = Cena()
        c.caixa(0, 0, z0, x, x, z0 + z, papel)
        return c

    c = laje()
    c.caixa(5, 5, 3, 19, 19, 17, "R")
    p.peca("extrusao", c)

    c = laje(z=3)
    c.caixa(4, 4, 3, 17, 17, 18, "R")
    c.seta((24, 2, 3), (24, 2, 18), "R", dupla=True)
    c.linha([(17, 4, 18), (25, 2, 18)], "B")
    p.peca("ext_cego", c)

    c = laje(z=5, z0=8)
    c.caixa(6, 6, 0, 18, 18, 22, "R")
    c.linha(quadro_z(13, 6, 6, 18, 18), "R", recorta=True)
    c.seta((12, 12, 22), (12, 12, 32), "R")
    p.peca("ext_passante", c)

    c = laje()
    c.caixa(6, 6, 3, 18, 18, 17, "R")
    c.folha([[(-2, -2, 17), (26, -2, 17)], [(-2, 26, 17), (26, 26, 17)]], "B")
    p.peca("ext_ate_plano", c)

    c = laje()
    c.caixa(6, 6, 3, 18, 18, 18, "R")
    c.caixa(0, 0, 18, 24, 24, 22, "B")
    p.peca("ext_ate_face", c)

    c = laje()
    c.caixa(7, 7, 3, 17, 17, 27, "R")
    c.caixa(0, 0, 13, 24, 24, 16, "B")
    c.caixa(0, 0, 27, 24, 24, 30, "B")
    c.linha(quadro_z(16, 7, 7, 17, 17), "R", recorta=True)
    p.peca("ext_ate_ultimo", c)

    c = laje()
    onda = lambda u: 19 + 4 * math.sin(2 * math.pi * u / 24)
    c.folha([[(u, v, onda(u)) for u in range(0, 25, 2)] for v in (0, 24)], "B")
    base = [(6, 6), (18, 6), (18, 18), (6, 18)]
    lados = [[(a[0] + (b[0] - a[0]) * i / 6, a[1] + (b[1] - a[1]) * i / 6) for i in range(7)] for a, b in zip(base, base[1:] + base[:1])]
    for lado in lados:
        c.folha([[(u, v, 3) for u, v in lado], [(u, v, onda(u)) for u, v in lado]], "R")
    for u, v in base:
        c.linha([(u, v, 3), (u, v, onda(u))], "R", recorta=True)
    p.peca("ext_ate_superficie", c)

    for nome, baixo, cima in (("ext_dois_sentidos", 7, 19), ("ext_simetrico", 13, 13)):
        c = Cena()
        c.caixa(6, 6, -baixo, 18, 18, cima, "R")
        c.folha([[(-1, -1, 0), (25, -1, 0)], [(-1, 25, 0), (25, 25, 0)]], "B")
        c.linha(quadro_z(0, 6, 6, 18, 18), "R", recorta=True)
        c.seta((12, 12, cima), (12, 12, cima + 9), "R")
        if nome == "ext_simetrico":
            c.seta((12, 12, -baixo), (12, 12, -baixo - 9), "R")
        p.peca(nome, c)

    c = laje()
    aneis = []
    for z, d in ((3, 0), (13, 2.4), (16, 3.6), (17.6, 5), (18, 6.6)):
        aneis.append([(u, v, z) for u, v in ret(4 + d, 4 + d, 20 - d, 20 - d)])
    c.loft(aneis, "R", tampas=(False, True))
    p.peca("ext_saida_filete", c)

    c = Cena()
    furado(c, 22, 22, 9, 11, 11, 6.5)
    p.peca("furo", c)

    # ---------- arestas ----------
    R = 7
    filete = [(16, 14 - R)] + arco(16 - R, 14 - R, R, 0, 90)[1:]
    p.peca("filete", filetado(Cena(), filete))
    p.peca("chanfro", filetado(Cena(), [(16, 3), (3, 14)]))

    c = filetado(Cena(), [(16, 8)] + arco(10, 8, 6, 0, 90)[1:])
    c.linha([(26 , 10, 8), (26, 18, 8)], "B", trac=True)
    c.linha([(26, 10, 8), (26, 10, 16)], "B", trac=True)
    c.seta((26, 10, 8), (26, 14.2, 12.2), "R")
    c.seta((26, 20, 20), (26, 15.2, 13.2), "R")
    c.no((26, 10, 8), "R")
    p.peca("edit_raio_filete", c, R="M28 40l2-6 11-11 5 5-11 11-7 1z", area=(4, 4, 40, 36))

    elipse = [(16 - 15 * (1 - math.cos(math.radians(a))), 10 + 4 * math.sin(math.radians(a))) for a in range(0, 91, 9)]
    c = filetado(Cena(), elipse)
    c.seta((31, 1, 14), (31, 16, 14), "R", dupla=True)
    c.seta((31, 19, 10), (31, 19, 14), "R")
    p.peca("filete_assimetrico", c)

    c = Cena()
    aneis = []
    for i in range(9):
        r = 2 + 10 * i / 8
        perfil = [(0, 0), (16, 0), (16, 14 - r)] + arco(16 - r, 14 - r, r, 0, 90, 10)[1:] + [(0, 14)]
        aneis.append([(28 * i / 8, y, z) for y, z in perfil])
    for a, b in zip(aneis, aneis[1:]):
        for i in range(len(a)):
            j = (i + 1) % len(a)
            c.face([a[i], a[j], b[j], b[i]], "R" if 2 <= i < 12 else "B")
    c.face(aneis[0][::-1])
    c.face(aneis[-1])
    p.peca("filete_variavel", c)

    # filete completo: a face de cima de uma parede vira meia cana
    perfil = [(0, 0), (12, 0), (12, 14)] + arco(6, 14, 6, 0, 180, 18)[1:]
    c = Cena()
    aneis = [[(x, y, z) for y, z in perfil] for x in (0, 20)]
    for i in range(len(perfil)):
        j = (i + 1) % len(perfil)
        c.face([aneis[0][i], aneis[0][j], aneis[1][j], aneis[1][i]], "R" if 2 <= i < len(perfil) - 1 else "B")
    c.face(aneis[0][::-1])
    c.face(aneis[1])
    p.peca("filete_completo", c)

    # face a face: a concordância no canto de dentro de um L
    perfil = [(0, 0), (20, 0), (20, 5)] + arco(14, 14, 9, 270, 180)[0:] + [(5, 18), (0, 18)]
    c = Cena()
    aneis = [[(x, y, z) for y, z in perfil] for x in (0, 18)]
    for i in range(len(perfil)):
        j = (i + 1) % len(perfil)
        c.face([aneis[0][i], aneis[0][j], aneis[1][j], aneis[1][i]], "R" if 3 <= i < len(perfil) - 3 else "B")
    c.face(aneis[0][::-1])
    c.face(aneis[1])
    p.peca("filete_face_face", c)

    canto = [(u + 0, v) for u, v in arco(0, 0, 1, 0, 90)]
    c = Cena()
    k = 9
    topo = [(0, 0, 18), (18, 0, 18), (18, 18 - k, 18), (18 - k, 18, 18), (0, 18, 18)]
    c.face(topo)
    c.face([(18, 0, 0), (18, 18, 0), (18, 18, 18 - k), (18, 18 - k, 18), (18, 0, 18)])
    c.face([(0, 18, 0), (0, 18, 18), (18 - k, 18, 18), (18, 18, 18 - k), (18, 18, 0)])
    c.face([(18, 18 - k, 18), (18, 18, 18 - k), (18 - k, 18, 18)], "R")
    p.peca("canto", c)
    del canto

    def arredondado(r, z, papel="R"):
        c = Cena()
        u = []
        for cx, cy, a in ((20 - r, 20 - r, 0), (r, 20 - r, 90), (r, r, 180), (20 - r, r, 270)):
            u += arco(cx, cy, r, a, a + 90)
        c.prisma(u, 0, z, papel)
        return c

    p.peca("arestas_todas", arredondado(6, 12), ocultas="B", sem_cheio=True)

    c = bloco(18, 18, 14)
    c.linha([(18, 18, 0), (18, 18, 14)], "R")
    p.peca("arestas_selecionar", c, R=CURSOR(30, 24, .8), area=(5, 5, 39, 41))
    c = arredondado(7, 10, "B")
    u = []
    for cx, cy, a in ((13, 13, 0), (7, 13, 90), (7, 7, 180), (13, 7, 270)):
        u += arco(cx, cy, 7, a, a + 90)
    c.linha([(x, y, 10) for x, y in u + u[:1]], "R")
    p.peca("arestas_comando", c, R=CURSOR(30, 24, .8), area=(4, 6, 40, 38))

    # ---------- recursos ----------
    c = Cena()
    bolso(c, 22, 22, 10, 6, 6, 16, 16, 3)
    p.peca("recorte", c)

    c = Cena()
    bolso(c, 22, 22, 14, 2.5, 2.5, 19.5, 19.5, 3)
    p.peca("casca", c)

    meio = [(u, 11 + 4 * math.sin(2 * math.pi * u / 24)) for u in range(0, 25, 2)]
    c = Cena()
    boca = [(u, v - 3) for u, v in meio] + [(u, v + 3) for u, v in meio][::-1]
    c.prisma(ret(0, 0, 24, 22), 0, 10, "B", tampas=(True, False))
    c.face([(u, v, 10) for u, v in ret(0, 0, 24, 22)], "B", [[(u, v, 10) for u, v in boca]])
    for (u0, v0), (u1, v1) in zip(boca, boca[1:] + boca[:1]):
        c.face([(u0, v0, 5), (u1, v1, 5), (u1, v1, 10), (u0, v0, 10)], "R")
    c.face([(u, v, 5) for u, v in boca], "R")
    p.peca("rasgo_varrido", c)

    c = Cena()
    c.revolucao([(0.01, 0), (10, 0), (10, 8)], papel="B")
    c.revolucao([(10, 8), (6.5, 8), (6.5, 13), (10, 13)], papel="R")
    c.revolucao([(10, 13), (10, 21), (0.01, 21)], papel="B")
    p.peca("ranhura", c)

    c = Cena()
    c.cilindro(0, 0, 8, 0, 24)
    for fase in (0, 1.6):
        c.linha(helice(0, 0, 8.15, 2 + fase, 20 + fase, 4), "R", recorta=True)
    p.peca("rosca", c)

    c = Cena()
    c.caixa(0, 0, 0, 24, 24, 4)
    c.caixa(0, 0, 4, 24, 3, 14)
    c.caixa(0, 3, 4, 3, 24, 14)
    a, b, d = (3, 3), (24, 24), 1.8
    c.prisma([(a[0] + d, a[1] - 0), (b[0], b[1] - d), (b[0] - d, b[1]), (a[0], a[1] + d)], 4, 10, "R")
    p.peca("nervura", c)

    c = Cena()
    c.prisma([(0, 0), (22, 0), (22, 5), (5, 5), (5, 22), (0, 22)], 0, 16, "B", eixo="x")
    c.prisma([(5, 5), (18, 5), (5, 18)], 6.5, 11.5, "R", eixo="x")
    p.peca("reforco", c)

    # multisseções: o quadrado de baixo e o círculo de cima são os perfis; a pele é o resultado
    n = 40

    def quadrado(t):
        a = math.radians(t)
        m = max(abs(math.cos(a)), abs(math.sin(a)))
        return (11 * math.cos(a) / m, 11 * math.sin(a) / m)

    cheio = [quadrado(360 * i / n + 45) for i in range(n)]
    redondo = circulo(0, 0, 6.5, n)
    redondo = redondo[n // 8:] + redondo[:n // 8]
    c = Cena()
    c.loft([[(u, v, 0) for u, v in cheio], [(u, v, 17) for u, v in redondo]], "R", tampas=(False, True))
    c.papel_aresta = lambda a, b: "B" if abs(a[2] - b[2]) < 1e-6 else None
    p.peca("multisecoes", c, ocultas="B")

    c = Cena()
    c.prisma(ret(-12, -12, 12, 12), 0, 16, "B", tampas=(True, False))
    boca = circulo(0, 0, 8, 32)
    c.face([(u, v, 16) for u, v in ret(-12, -12, 12, 12)], "B", [[(u, v, 16) for u, v in boca[::-1]]])
    c.linha([(u, v, 16) for u, v in boca + boca[:1]], "R")
    fundo = ret(-5, -5, 5, 5)
    c.linha([(u, v, 0) for u, v in fundo + fundo[:1]], "R", trac=True)
    for u, v in fundo:
        c.linha([(u, v, 0), (u * 1.13, v * 1.13, 16)], "R", trac=True)
    p.peca("multisecoes_remover", c)

    c = Cena()
    c.prisma([(0, 0), (18, 0), (18, 16), (0, 16)], 0, 18, "B")
    c.faces.clear()
    c.face([(0, 0, 16), (13, 0, 16), (13, 18, 16), (0, 18, 16)])
    c.face([(13, 0, 16), (18, 0, 0), (18, 18, 0), (13, 18, 16)], "R")
    c.face([(0, 18, 0), (0, 18, 16), (13, 18, 16), (18, 18, 0)])
    c.linha([(18, 18, 0), (18, 18, 20)], "B", trac=True)
    c.linha([(18, 18, 0)] + [(18 - 16 * math.sin(math.radians(a)) * 0.35, 18, 16 * math.cos(math.radians(a))) for a in (4, 8, 12, 17)], "R")
    p.peca("saida", c)

    c = Cena()
    c.caixa(0, 0, 14, 22, 22, 20, "R")
    c.folha([[(0, 0, 0), (22, 0, 0)], [(0, 22, 0), (22, 22, 0)]], "B")
    c.seta((25, 4, 14), (25, 4, 20), "R", dupla=True)
    c.seta((11, 11, 2), (11, 11, 11), "R")
    p.peca("espessura", c)

    c = bloco(11, 11, 9)
    c.linha(quadro_z(20, 0, 0, 22, 22), "R")
    for x, y in ((22, 0), (22, 22), (0, 22)):
        c.linha([(x, y, 0), (x, y, 20)], "R")
    c.linha([(22, 0, 0), (22, 22, 0), (0, 22, 0)], "R")
    c.seta((12, 12, 10), (20, 20, 18), "R")
    p.peca("escala", c)

    for nome, eixo_linha in (("espelho", False), ("xf_simetria", True)):
        c = Cena()
        c.prisma([(0, 0), (11, 0), (11, 8), (5, 8), (5, 17), (0, 17)], 0, 9, "B")
        c.prisma([(30, 0), (19, 0), (19, 8), (25, 8), (25, 17), (30, 17)], 0, 9, "R")
        if eixo_linha:
            c.linha([(15, -6, 0), (15, 26, 0)], "B", trac=True)
            c.seta((8, 20, 4), (21, 22, 4), "R", dupla=True)
        else:
            c.folha([[(15, -4, -3), (15, 21, -3)], [(15, -4, 17), (15, 21, 17)]], "B")
        p.peca(nome, c)

    c = bloco(20, 20, 9)
    c.folha([[(3, 3, 21), (17, 3, 21)], [(3, 17, 21), (17, 17, 21)]], "R")
    c.linha(quadro_z(9, 3, 3, 17, 17), "R", trac=True)
    c.seta((10, 10, 10), (10, 10, 19), "R")
    p.peca("extrair", c)

    # ---------- padrões: a origem em BASE, as cópias em RES ----------
    c = Cena()
    c.caixa(-2, -2, -3, 34, 20, 0)
    for i in range(3):
        for j in range(2):
            c.caixa(12 * i + 1, 11 * j, 0, 12 * i + 7, 11 * j + 6, 7, "B" if i == j == 0 else "R")
    p.peca("padrao_linear", c)

    c = Cena()
    c.cilindro(0, 0, 18, -3, 0)
    for i in range(6):
        a = math.radians(60 * i + 135)
        c.cilindro(12 * math.cos(a), 12 * math.sin(a), 4, 0, 6, "B" if i == 0 else "R")
    p.peca("padrao_circular", c)

    c = Cena()
    c.caixa(0, 0, -3, 32, 28, 0)
    for i, (x, y) in enumerate(((5, 5), (22, 4), (27, 20), (13, 13), (7, 23))):
        c.cilindro(x, y, 3.6, 0, 6, "B" if i == 0 else "R")
    for x, y in ((5, 5), (22, 4), (27, 20), (13, 13), (7, 23)):
        c.no((x, y, 6), "R")
    p.peca("padrao_pontos", c)

    # as cópias acompanham um arco e giram com ele
    c = Cena()
    pts = [(28 * math.cos(math.radians(a)), 28 * math.sin(math.radians(a)), 0) for a in range(0, 91, 6)]
    c.linha(pts, "B")
    for i, a in enumerate((4, 32, 60, 86)):
        t = math.radians(a)
        u, v = (math.cos(t), math.sin(t)), (-math.sin(t), math.cos(t))
        base = [(28 * u[0] + p * u[0] + q * v[0], 28 * u[1] + p * u[1] + q * v[1]) for p, q in ((-4, -3), (4, -3), (4, 3), (-4, 3))]
        c.prisma(base, 0, 6, "B" if i == 0 else "R")
    p.peca("padrao_curva", c)

    # ---------- booleanas: dois cubos deslocados na diagonal ----------
    def q(papel, pts, z=10, trac=True, c=None):
        for a, b in zip(pts, pts[1:] + pts[:1]):
            c.linha([(a[0], a[1], z), (b[0], b[1], z)], papel, trac=trac)

    A, Bq = ret(0, 0, 14, 14), ret(8, 8, 22, 22)
    c = Cena()
    c.prisma([(0, 0), (14, 0), (14, 8), (22, 8), (22, 22), (8, 22), (8, 14), (0, 14)], 0, 10, "R")
    q("B", [(8, 8), (14, 8), (14, 14), (8, 14)], c=c)
    p.peca("bool_unir", c)
    c = Cena()
    c.prisma([(0, 0), (14, 0), (14, 8), (8, 8), (8, 14), (0, 14)], 0, 10, "B")
    q("R", Bq, c=c)
    for x, y in ((22, 8), (22, 22), (8, 22)):
        c.linha([(x, y, 0), (x, y, 10)], "R", trac=True)
    c.linha([(22, 8, 0), (22, 22, 0), (8, 22, 0)], "R", trac=True)
    p.peca("bool_subtrair", c)
    c = Cena()
    c.caixa(8, 8, 0, 14, 14, 10, "R")
    q("B", A, c=c)
    q("B", Bq, c=c)
    for x, y in ((0, 14), (14, 0), (22, 8), (8, 22), (22, 22)):
        c.linha([(x, y, 0), (x, y, 10)], "B", trac=True)
    p.peca("bool_intersecao", c)

    # operações entre corpos: bloco e cilindro
    c = bloco(22, 22, 8)
    c.cilindro(8, 8, 6, 8, 18, "R")
    p.peca("op_adicionar", c, R=MAIS(38, 37, 5), area=(4, 5, 40, 41))
    c = Cena()
    c.prisma([(0, 0), (22, 0), (22, 10), (10, 22), (0, 22)], 0, 12, "B")
    c.face([(22, 10, 0), (10, 22, 0), (10, 22, 12), (22, 10, 12)], "R")
    c.linha([(22, 10, 12), (22, 22, 12), (10, 22, 12)], "R", trac=True)
    c.linha([(22, 22, 12), (22, 22, 0)], "R", trac=True)
    p.peca("op_remover", c, R=XIS(38, 37, 4), area=(4, 5, 40, 41))
    c = Cena()
    c.prisma([(8, 8)] + arco(8, 8, 11, 0, 90), 0, 14, "R")
    q("B", ret(0, 0, 19, 19), 0, c=c)
    c.linha([(x, y, 14) for x, y in circulo(8, 8, 11) + circulo(8, 8, 11)[:1]], "B", trac=True)
    p.peca("op_intersecao", c)
    c = Cena()
    c.prisma(ret(0, 0, 20, 20), 0, 8, "R")
    c.cilindro(10, 10, 7, 8, 17, "R")
    c.linha([(x, y, 0) for x, y in circulo(10, 10, 7) + circulo(10, 10, 7)[:1]], "B", trac=True)
    p.peca("op_unir", c)

    # ---------- primitivas: a peça é o resultado, o lado oculto vai tracejado em BASE ----------
    def prim(nome, c, **kw):
        p.peca(nome, c, ocultas="B", **kw)

    prim("prim_caixa", bloco(20, 20, 18, "R"))
    c = Cena()
    c.cilindro(0, 0, 10, 0, 22, "R")
    prim("prim_cilindro", c)
    c = Cena()
    c.revolucao([(11, 0), (0.01, 24)], papel="R")
    c.linha([(11 * math.cos(math.radians(a)), 11 * math.sin(math.radians(a)), 0) for a in range(135, 316, 9)], "B", trac=True)
    p.peca("prim_cone", c)
    c = Cena()
    c.prisma([(0, 0), (22, 0), (0, 18)], 0, 16, "R", eixo="x")
    prim("prim_cunha", c)
    c = Cena()
    c.revolucao([(12 * math.cos(math.radians(a)), 12 * math.sin(math.radians(a))) for a in range(-90, 91, 10)], papel="R")
    c.faces = [(f[0], f[1], f[2], False) for f in c.faces]
    anel = [(12 * math.cos(math.radians(a)), 12 * math.sin(math.radians(a)), 0) for a in range(0, 361, 6)]
    c.linha(anel[22:53], "B", trac=True)
    c.linha(anel[:23], "B")
    c.linha(anel[52:], "B")
    p.peca("prim_esfera", c)
    c = Cena()
    c.prisma(circulo(0, 0, 12, 6), 0, 18, "R")
    prim("prim_prisma", c)
    c = Cena()
    c.revolucao([(11 + 5 * math.cos(math.radians(a)), 5 * math.sin(math.radians(a))) for a in range(0, 361, 20)], papel="R")
    c.linha([(16 * math.cos(math.radians(a)), 16 * math.sin(math.radians(a)), 0) for a in range(-45, 136, 6)], "R")
    c.linha([(6 * math.cos(math.radians(a)), 6 * math.sin(math.radians(a)), 3) for a in range(0, 361, 8)], "B")
    p.peca("prim_toro", c)

    # ---------- transformar ----------
    c = Cena()
    c.caixa(0, 16, 0, 11, 27, 11, "B")
    c.caixa(16, 0, 0, 27, 11, 11, "R")
    c.seta((8, 20, 15), (19, 8, 15), "R")
    p.peca("xf_mover", c)
    c = bloco(14, 14, 7)
    k = 7 * math.sqrt(2)
    c.prisma([(7 + k, 7), (7, 7 + k), (7 - k, 7), (7, 7 - k)], 13, 20, "R")
    c.linha([(7 + 14 * math.cos(math.radians(a)), 7 + 14 * math.sin(math.radians(a)), 10) for a in range(-30, 121, 10)], "R", recorta=True)
    c.ponta((7 + 14 * math.cos(math.radians(120)), 7 + 14 * math.sin(math.radians(120)), 10),
            (7 + 14 * math.cos(math.radians(108)), 7 + 14 * math.sin(math.radians(108)), 10))
    p.peca("xf_girar", c)
    c = bloco(10, 10, 8, "R")
    c.linha(quadro_z(17, 0, 0, 21, 21), "B", trac=True)
    for x, y in ((21, 0), (21, 21), (0, 21)):
        c.linha([(x, y, 0), (x, y, 17)], "B", trac=True)
    c.linha([(21, 0, 0), (21, 21, 0), (0, 21, 0)], "B", trac=True)
    c.seta((19, 19, 15), (11, 11, 9), "R")
    p.peca("xf_escala", c)
    c = Cena()
    c.faces.clear()
    base = [(x, y, 0) for x, y in ret(0, 0, 14, 14)]
    topo = [(x + 9, y, 16) for x, y in ret(0, 0, 14, 14)]
    c.loft([base, topo], "R", tampas=(True, True))
    c.linha([(14, 14, 0), (14, 14, 16), (0, 14, 16), (0, 14, 0)], "B", trac=True)
    p.peca("xf_afinidade", c)

    # ---------- edição direta ----------
    c = bloco(14, 18, 14)
    c.folha([[(23, 0, 0), (23, 18, 0)], [(23, 0, 14), (23, 18, 14)]], "R")
    c.seta((15, 9, 7), (22, 9, 7), "R")
    p.peca("edit_mover_face", c)
    c = Cena()
    c.caixa(0, 0, 0, 18, 18, 16)
    c.faces = [(f[0], "R", f[2], f[3]) if all(abs(v[0] - 18) < 1e-6 for v in f[0][0]) else f for f in c.faces]
    p.peca("edit_apagar_face", c, R=XIS(34, 31, 5), area=(5, 5, 39, 40))
    c = bloco(20, 20, 9)
    c.folha([[(0, 0, 18), (20, 0, 18)], [(0, 20, 18), (20, 20, 18)]], "R")
    c.seta((23, 2, 9), (23, 2, 18), "R", dupla=True)
    p.peca("edit_deslocar_face", c)
    # o topo plano do bloco vira a superfície curva
    c = bloco(20, 20, 8)
    curva = [(x, 0, 14 + 5 * math.sin(math.pi * x / 20)) for x in range(0, 21, 4)]
    c.folha([[(x, y, z) for x, _, z in curva] for y in (0, 20)], "R")
    c.seta((10, 10, 9), (10, 10, 16), "R")
    p.peca("edit_substituir_face", c)

    # ---------- seleção e vistas: o mesmo cubo ----------
    def cubo(face=None):
        c = bloco(18, 18, 18)
        if face:
            eixo, v = face
            c.faces = [(f[0], "R", f[2], f[3]) if all(abs(pt[eixo] - v) < 1e-6 for pt in f[0][0]) else f for f in c.faces]
        return c

    p.peca("vista_frente", cubo((1, 18)))
    p.peca("vista_topo", cubo((2, 18)))
    p.peca("vista_direita", cubo((0, 18)))
    for nome, eixo, v in (("vista_tras", 1, 0), ("vista_esquerda", 0, 0), ("vista_base", 2, 0)):
        c = cubo()
        cantos = [[0, 0], [18, 0], [18, 18], [0, 18]]
        pts = []
        for a, b in cantos:
            pt = [a, b]
            pt.insert(eixo, v)
            pts.append(tuple(pt))
        c.linha(pts + pts[:1], "R", trac=True)
        fr = "M" + "L".join("%.1f %.1f" % tela(pt) for pt in pts) + "z"
        p.peca(nome, c, fr=fr)

    c = cubo((2, 18))
    p.peca("sel_face", c, R=CURSOR(29, 14, .9), area=(4, 6, 38, 42))
    c = cubo()
    c.linha([(18, 18, 0), (18, 18, 18)], "R")
    p.peca("sel_aresta", c, R=CURSOR(27, 24, .85), area=(4, 5, 36, 40))
    c = cubo()
    c.no((18, 18, 18), "R")
    p.peca("sel_vertice", c, R=CURSOR(26, 24, .85) + g.C(22, 23, 4), area=(4, 6, 38, 40))


def tela(pt):
    """Posição de um ponto do cubo de 18, que o render enquadra em 6..42 sem mudar a escala."""
    x, y, z = pt
    return (24 + x - y, 24 + (x + y) / 2 - z)
