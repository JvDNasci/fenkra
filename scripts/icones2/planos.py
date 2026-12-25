"""Planos: o quadro isométrico criado vai em RES; o que o define, em BASE."""
import math

from icones2.iso import Cena, soma, vezes


def quadro(c, z=0, x0=0, y0=0, x1=24, y1=24, papel="R", trac=False, borda=True):
    cantos = [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)]
    c.face(cantos, papel, dupla=True)
    if borda:
        c.linha(cantos + cantos[:1], papel, trac=trac)
    return c


def em_pe(c, pts, papel="R"):
    c.face(pts, papel, dupla=True)
    c.linha(pts + pts[:1], papel)
    return c


def origem(c, o, t=9, papel="B"):
    for d in ((t, 0, 0), (0, t, 0), (0, 0, t)):
        c.seta(o, soma(o, d), papel)


def desenhar(p, g):
    def peca(nome, c, **kw):
        p.peca(nome, c, **kw)

    c = quadro(Cena())
    origem(c, (-6, 24, 0), 10)
    peca("plano", c)

    c = quadro(Cena(), borda=False)
    c.faces = []
    c.folha([[(0, 0, 0), (24, 0, 0)], [(0, 24, 0), (24, 24, 0)]], "R")
    for q in ((4, 17, 0), (12, 4, 0), (19, 17, 0)):
        c.no(q, "B")
    peca("plano_3pontos", c)

    c = quadro(Cena())
    c.linha([(6, -8, 0), (6, 32, 0)], "B")
    c.linha([(18, -8, 0), (18, 32, 0)], "B")
    peca("plano_2linhas", c)

    c = quadro(Cena())
    c.linha([(6, -8, 0), (6, 32, 0)], "B")
    d = c.render()
    p.peca("plano_ponto_linha", c, B=g.C(*d["pt"]((18, 12, 0)), 4.5))

    c = quadro(Cena())
    c.seta((12, 12, 0), (12, 12, 18), "B")
    c.no((12, 12, 0), "B")
    peca("plano_ponto_normal", c)

    c = quadro(Cena(), 0, papel="B")
    quadro(c, 15)
    c.seta((-3, 27, 0), (-3, 27, 15), "R", dupla=True)
    peca("plano_deslocado", c)

    c = quadro(Cena(), 0, papel="B")
    quadro(c, 15, 6, -6, 30, 18)
    d = c.render()
    p.peca("plano_paralelo_ponto", c, B=g.C(*d["pt"]((18, 6, 15)), 5), fr=None)

    c = quadro(Cena(), 0, papel="B")
    a = math.radians(48)
    em_pe(c, [(0, 0, 0), (0, 24, 0), (22 * math.cos(a), 24, 22 * math.sin(a)), (22 * math.cos(a), 0, 22 * math.sin(a))])
    arco = [(15 * math.cos(math.radians(k)), 24, 15 * math.sin(math.radians(k))) for k in range(0, 45, 7)]
    c.linha(arco, "R")
    c.ponta(arco[-1], arco[-2])
    peca("plano_angulo", c)

    curva = [(12, y, 9 + 7 * math.sin(2 * math.pi * y / 26)) for y in range(1, 24, 2)]
    c = em_pe(Cena(), [(12, 0, 0), (12, 24, 0), (12, 24, 20), (12, 0, 20)])
    c.linha(curva, "B")
    c.no(curva[0], "B")
    c.no(curva[-1], "B")
    peca("plano_curva", c)

    c = em_pe(Cena(), [(14, 2, -10), (14, 22, -10), (14, 22, 11), (14, 2, 11)])
    cur = lambda x: (x, 12, 2.5 * math.sin((x - 14) / 7))
    c.linha([cur(x) for x in range(-6, 15, 2)], "B")
    c.linha([cur(x) for x in range(14, 33, 2)], "B")
    c.no(cur(14), "R")
    peca("plano_normal_curva", c)

    c = Cena()
    c.cilindro(12, 9, 9, 0, 24, "B", eixo="x")
    c2 = Cena()
    quadro(c, 18.3, 0, -2, 24, 21)
    c.no((12, 12, 18.3), "R")
    del c2
    peca("plano_tangente", c)

    c = quadro(Cena())
    for x, y, z in ((5, 5, 9), (19, 7, -8), (12, 18, 8), (20, 19, -7), (4, 16, -7)):
        c.no((x, y, z), "B")
        c.linha([(x, y, z), (x, y, 0)], "B", trac=True)
    peca("plano_medio", c)

    c = Cena()
    quadro(c, 0, papel="B")
    quadro(c, 11)
    quadro(c, 22, papel="B")
    peca("plano_meio", c)

    c = Cena()
    em_pe(c, [(17, 0, 0), (0, 19, 0), (0, 0, 17)])
    for d in ((27, 0, 0), (0, 27, 0), (0, 0, 25)):
        c.seta((0, 0, 0), d, "B")
    peca("plano_equacao", c)
