"""Chapa: a mesma chapa dobrada, com a espessura visível; o que o comando faz vai em RES."""
import math

from icones2.iso import Cena, arco, circulo, ret

T = 2.4   # espessura
RD = 4.5  # raio externo da dobra


def chapa(c, caminho, x0, x1, papel="B", t=T):
    """Chapa ao longo do caminho (y, z) da linha média, larga de x0 a x1.
    `papel` pode ser uma função do índice do trecho."""
    aneis = []
    for i, (y, z) in enumerate(caminho):
        ds = []
        if i > 0:
            ds.append((y - caminho[i - 1][0], z - caminho[i - 1][1]))
        if i < len(caminho) - 1:
            ds.append((caminho[i + 1][0] - y, caminho[i + 1][1] - z))
        ns = []
        for dy, dz in ds:
            m = math.hypot(dy, dz)
            ns.append((-dz / m, dy / m))
        ny, nz = sum(a for a, _ in ns), sum(b for _, b in ns)
        m = math.hypot(ny, nz)
        ny, nz = ny / m, nz / m
        k = t / 2 / max(0.3, ny * ns[0][0] + nz * ns[0][1])
        a = (y + ny * k, z + nz * k)
        b = (y - ny * k, z - nz * k)
        aneis.append([(x0, a[0], a[1]), (x0, b[0], b[1]), (x1, b[0], b[1]), (x1, a[0], a[1])])
    c.loft(aneis, papel, tampas=(True, True))
    return c


def dobra(yf, zf, subida, y_ini):
    """Caminho em L: piso em z=0 de y_ini até yf, dobra e aba até zf."""
    r = RD - T / 2
    curva = [(yf + r - r * math.sin(math.radians(a)), r - r * math.cos(math.radians(a))) for a in range(0, 91, 15)]
    return [(y_ini, 0)] + curva[0:] + [(yf, zf)]


def aba_l(c, x0=0, x1=22, comp=20, alt=13, piso="B", aba="R", y0=0):
    """Piso de y=comp até y0 e aba subindo em y0 (atrás)."""
    cam = dobra(y0, alt, True, comp)
    chapa(c, cam, x0, x1, lambda k: piso if k == 0 else aba)
    return c


def placa(c, x0, y0, x1, y1, z=0, papel="B", t=T):
    c.caixa(x0, y0, z - t / 2, x1, y1, z + t / 2, papel)
    return c


def furada(c, x, y, laco, papel="R", t=T):
    """Placa 0..x, 0..y com um recorte passante de contorno `laco`; as paredes do recorte em `papel`."""
    fora = ret(0, 0, x, y)
    c.prisma(fora, -t / 2, t / 2, "B", tampas=(False, False))
    c.face([(u, v, t / 2) for u, v in fora], "B", [[(u, v, t / 2) for u, v in laco[::-1]]])
    for (u0, v0), (u1, v1) in zip(laco, laco[1:] + laco[:1]):
        c.face([(u1, v1, -t / 2), (u0, v0, -t / 2), (u0, v0, t / 2), (u1, v1, t / 2)], papel, preenche=False)
    c.linha([(u, v, t / 2) for u, v in laco + laco[:1]], papel)
    return c


def parede_x(c, x, y0, y1, z0, z1, papel, t=T):
    c.caixa(x, y0, z0, x + t, y1, z1, papel)


def parede_y(c, y, x0, x1, z0, z1, papel, t=T):
    c.caixa(x0, y, z0, x1, y + t, z1, papel)


def desenhar(p, g):
    MAIS, S, SA = g.MAIS, g.S, g.SA

    p.peca("sm_aba", aba_l(Cena()))
    # a bancada é um perfil em U, para não repetir o comando de aba
    esq = dobra(0, 13, True, 12)[::-1]
    dir_ = [(24 - y, z) for y, z in dobra(0, 13, True, 12)]
    meio = len(esq) - 1
    p.peca("banc_chapa", chapa(Cena(), esq + dir_[1:], 0, 18, lambda k: "B" if k in (meio - 1, meio) else "R"), area=(6, 6, 42, 42))

    c = Cena()
    placa(c, 2, 2, 22, 22, 0.01, "B", 0.02)
    for eixo in range(4):
        sub = Cena()
        if eixo == 0:
            parede_x(c, 0, 2, 22, 0, 8, "R")
        elif eixo == 1:
            parede_y(c, 0, 2, 22, 0, 8, "R")
        elif eixo == 2:
            parede_x(c, 22, 2, 22, 0, 8, "R")
        else:
            parede_y(c, 22, 2, 22, 0, 8, "R")
        del sub
    p.peca("sm_aba_laco", c)

    c = Cena()
    c.caixa(0, 0, 3, 22, 22, 5.4, "R")
    for a, b in (((0, 0), (22, 0)), ((22, 0), (22, 22)), ((22, 22), (0, 22)), ((0, 22), (0, 0))):
        c.linha([(a[0], a[1], -6), (b[0], b[1], -6)], "B", recorta=True)
    c.seta((11, 11, 16), (11, 11, 6), "R")
    p.peca("sm_parede", c)

    # aba curva: a borda do piso é um arco e a aba acompanha
    borda = arco(0, 0, 22, 0, 90, 16)
    c = Cena()
    c.prisma([(0, 0)] + borda, -T, 0, "B")
    dentro = arco(0, 0, 22 - T, 0, 90, 16)
    c.prisma(borda + dentro[::-1], 0, 10, "R")
    p.peca("sm_aba_curva", c)

    c = Cena()
    cam = [(18, 0), (3, 0), (1, 0.8), (0, 3), (0, 8), (-1, 10), (-6, 12), (-6.6, 14), (-6.6, 19)]
    chapa(c, cam, 0, 20, lambda k: "B" if k == 0 else "R")
    p.peca("sm_aba_perfil", c)

    c = aba_l(Cena(), alt=8)
    onda = [(x, 0, 8 + 8 * math.sin(math.pi * x / 22)) for x in range(0, 23, 2)]
    c.folha([[(x, 0, 8) for x, _, _ in onda], onda], "R")
    c.linha([(x, -4, z) for x, _, z in onda], "B")
    p.peca("sm_aba_superficie", c)

    c = Cena()
    a = [(0, 0, 0), (22, 0, 0)]
    b = [(5, 0, 18), (17, 0, 18)]
    c.folha([b, a], "R")
    c.caixa(-2, -T, -T, 24, 14, 0, "B")
    c.linha(a, "B")
    c.linha(b, "B")
    p.peca("sm_aba_perfis", c)

    # cantos: duas abas vistas de perto
    def canto(nome, xa, ya, area=(5, 6, 43, 42), extra=None):
        c = Cena()
        c.caixa(xa, 0, 0, 20, 7, 12, "B")
        c.caixa(0, ya, 0, 7, 20, 12, "R")
        if extra:
            extra(c)
        p.peca(nome, c, area=area)

    canto("sm_canto_topo", 7.8, 7.8)
    canto("sm_canto_sobreposto", 7.8, 0)
    canto("sm_canto_sob", 0, 7.8)
    canto("sm_fecha_canto", 13, 13, extra=lambda c: (
        c.linha([(13, 0, 12), (0, 0, 12), (0, 13, 12)], "R"),
        c.linha([(13, 7, 12), (7, 7, 12), (7, 13, 12)], "R", trac=True),
        c.seta((17, 17, 12), (8, 8, 12), "R")))

    c = Cena()
    boca = circulo(5, 5, 5.5, 32)
    contorno = [(u, v) for u, v in arco(5, 5, 5.5, 0, 90, 8)]
    c.prisma([(10.5, 0), (22, 0), (22, 22), (0, 22), (0, 10.5)] + arco(0, 0, 10.5, 90, 0, 12)[1:-1], -T, 0, "B")
    c.caixa(10.5, 0, 0, 22, T, 10, "B")
    c.caixa(0, 10.5, 0, T, 22, 10, "B")
    c.linha([(u, v, 0) for u, v in arco(0, 0, 10.5, 0, 90, 16)], "R")
    c.linha([(u, v, 0) for u, v in arco(0, 0, 10.5, 90, 360, 36)], "R", trac=True)
    del boca, contorno
    p.peca("sm_alivio_canto", c)

    c = Cena()
    r = 3.2
    cam = [(22, 0), (r, 0)] + [(r - r * math.sin(math.radians(a)), r - r * math.cos(math.radians(a))) for a in range(15, 181, 15)] + [(12, 2 * r)]
    chapa(c, cam, 0, 20, lambda k: "B" if k == 0 else "R", 2)
    p.peca("sm_bainha", c)

    c = Cena()
    chapa(c, [(22, 0), (0, 0)], 0, 20)
    chapa(c, [(0, 0), (-13, 0)], 0, 20, "R")
    c.linha([(0, 0, 1.2), (0, 0, 14), (0, -2.4, 14), (0, -2.4, 3)], "B", trac=True)
    c.linha([(20, 0, 14), (20, -2.4, 14)], "B", trac=True)
    c.linha([(0, 0, 14), (20, 0, 14), (20, 0, 1.2)], "B", trac=True)
    arco3 = [(20, -12 * math.sin(math.radians(a)), 12 * math.cos(math.radians(a))) for a in range(8, 77, 8)]
    c.linha(arco3, "R")
    c.ponta(arco3[-1], arco3[-2])
    p.peca("sm_desdobrar", c)

    def bandeja(nome, direita, esquerda):
        c = Cena()
        placa(c, 0, 0, 16, 18, 0, "B")
        direita(c)
        esquerda(c)
        p.peca(nome, c)

    bandeja("sm_desdobrar_parcial",
            lambda c: (parede_y(c, 0, 0, 16, 0, 11, "B"),),
            lambda c: (c.caixa(16, 0, -1.2, 28, 18, 1.2, "R"),
                       c.linha([(16.5, 18, 2), (16.5, 18, 12)], "R", trac=True),
                       c.seta((19, 18, 12), (27, 18, 4), "R")))
    bandeja("sm_redobrar_parcial",
            lambda c: (c.caixa(0, -12, -1.2, 16, 0, 1.2, "B"),),
            lambda c: (parede_x(c, 16, 0, 18, -1.2, 11, "R"),
                       c.linha([(19, 9, 1), (28, 9, 1)], "R", trac=True),
                       c.seta((28, 9, 3), (21, 9, 13), "R")))

    c = Cena()
    placa(c, 0, 0, 24, 14, 0, "B")
    k = math.cos(math.radians(50)), math.sin(math.radians(50))
    c.faces.clear()
    chapa(c, [(22, 0), (10, 0)], 0, 22)
    chapa(c, [(10, 0), (10 - 11 * k[0], 11 * k[1])], 0, 22, "R")
    c.linha([(0, 10, 1.4), (22, 10, 1.4)], "R")
    c.linha([(22, 10, 0), (22, 0, 0), (22, 0, 1)], "B", trac=True)
    c.linha([(22, -1, 0), (0, -1, 0)], "B", trac=True)
    p.peca("sm_dobra_linha", c)

    def relevo(nome, c, **kw):
        p.peca(nome, c, **kw)

    c = Cena()
    placa(c, 0, 0, 24, 24, -1.2)
    c.loft([[(u, v, z) for u, v in ret(5 + d, 5 + d, 19 - d, 19 - d)] for z, d in ((0, -2), (11, 4))], "R", tampas=(False, True))
    relevo("sm_estampo", c)

    c = Cena()
    placa(c, 0, 0, 24, 24, -1.2)
    for y in (3, 14):
        aneis = []
        for x in (4, 20):
            aneis.append([(x, y, 0), (x, y + 8, 0), (x, y + 8, 8)])
        c.face([aneis[0][0], aneis[0][2], aneis[1][2], aneis[1][0]], "R")
        c.face([aneis[1][0], aneis[1][2], aneis[1][1]], "R")
        c.face([aneis[0][0], aneis[0][1], aneis[0][2]], "R")
        c.linha([(4, y + 8, 8), (20, y + 8, 8), (20, y + 8, 0), (4, y + 8, 0), (4, y + 8, 8)], "R")
    relevo("sm_veneziana", c)

    c = Cena()
    rasgo = arco(11, 11, 10, -40, 220, 28) + arco(11, 11, 4, 220, -40, 20)
    furada(c, 22, 22, rasgo)
    p.peca("sm_rasgo_circular", c)

    c = Cena()
    furada(c, 22, 22, [(4, 4), (18, 4), (18, 11), (11, 11), (11, 18), (4, 18)])
    p.peca("sm_recorte", c)

    c = Cena()
    cam = [(24, 0), (16, 0), (14.5, 0.6), (10, 6.4), (8.5, 7), (0, 7)]
    chapa(c, cam, 0, 18, lambda k: "B" if k == 0 else "R")
    p.peca("sm_joggle", c)

    c = Cena()
    placa(c, 0, 0, 20, 20, 0, "B", 8)
    c.seta((27, 4, -4), (27, 4, 4), "R", dupla=True)
    c.linha([(20, 0, 4), (31, 0, 4)], "R")
    c.linha([(20, 0, -4), (31, 0, -4)], "R")
    p.peca("sm_parametros", c, area=(5, 6, 43, 42))

    c = Cena()
    c.caixa(0, 16, 0, 12, 26, 12, "B")
    chapa(c, dobra(0, 12, True, 10), 16, 30, "R", 1.6)
    c.seta((8, 12, 16), (18, 4, 17), "R")
    p.peca("sm_converter_chapa", c)

    c = Cena()
    boca = circulo(12, 12, 7, 32)
    fora = ret(0, 0, 24, 24)
    c.prisma(fora, -T, 0, "B", tampas=(False, False))
    c.face([(u, v, 0) for u, v in fora], "B", [[(u, v, 0) for u, v in boca[::-1]]])
    c.cilindro(12, 12, 7, 0, 6, "R", tampas=(False, False))
    dentro = circulo(12, 12, 5, 32)
    for (u0, v0), (u1, v1) in zip(dentro, dentro[1:] + dentro[:1]):
        c.face([(u1, v1, -1), (u0, v0, -1), (u0, v0, 6), (u1, v1, 6)], "R")
    c.face([(u, v, 6) for u, v in boca], "R", [[(u, v, 6) for u, v in dentro[::-1]]])
    p.peca("sm_furo_flangeado", c)
