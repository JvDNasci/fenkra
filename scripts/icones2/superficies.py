"""Superfícies: folhas sem espessura, curvas de construção em BASE e o resultado em RES."""
import math

from icones2.iso import Cena, arco, circulo, ret, soma, vezes, menos

N = 12


def grade(f, nu=N, nv=N, u0=0.0, u1=1.0, v0=0.0, v1=1.0):
    return [[f(u0 + (u1 - u0) * i / nu, v0 + (v1 - v0) * j / nv) for i in range(nu + 1)] for j in range(nv + 1)]


def onda(u, v, z=0.0):
    """Retalho padrão da família: ondulado numa direção, 24 x 22."""
    return (24 * u, 22 * v, z + 4.5 * math.sin(2 * math.pi * u))


def bordas(c, f, papel="B", u0=0.0, u1=1.0, v0=0.0, v1=1.0, trac=False, lados="abcd"):
    linhas = {"a": [f(u0 + (u1 - u0) * i / N, v0) for i in range(N + 1)],
              "b": [f(u1, v0 + (v1 - v0) * i / N) for i in range(N + 1)],
              "c": [f(u0 + (u1 - u0) * i / N, v1) for i in range(N + 1)],
              "d": [f(u0, v0 + (v1 - v0) * i / N) for i in range(N + 1)]}
    for l in lados:
        c.linha(linhas[l], papel, trac=trac)


def patch(c, f, papel="B", **lim):
    c.folha(grade(f, **lim), papel)
    return c


def curva(f, n=24):
    return [f(i / n) for i in range(n + 1)]


def desenhar(p, g):
    MAIS = g.MAIS

    def peca(nome, c, **kw):
        p.peca(nome, c, **kw)

    perfil = lambda u: (24 * u, 9 + 8 * math.sin(2 * math.pi * u), 0)
    c = Cena()
    patch(c, lambda u, v: soma(perfil(u), (0, 0, 13 * v)), "R", nv=1)
    c.linha(curva(perfil), "B")
    peca("sup_extrudada", c)

    gera = lambda t: (7 + 4.5 * math.sin(math.pi * 1.5 * t), 22 * t)
    rev = lambda u, v: (gera(v)[0] * math.cos(math.radians(-45 + 270 * u)), gera(v)[0] * math.sin(math.radians(-45 + 270 * u)), gera(v)[1])
    c = Cena()
    patch(c, rev, "R", nu=24)
    c.linha([(0, 0, -6), (0, 0, 29)], "B", trac=True)
    c.linha(curva(lambda t: rev(1, t)), "B")
    peca("sup_revolucao", c)

    guia = lambda t: (28 * t, 8 * math.sin(math.pi * t * 1.3), 0)
    secao = lambda a: (0, 8 - 8 * math.cos(a), 10 * math.sin(a))
    c = Cena()
    patch(c, lambda u, v: soma(guia(u), secao(math.pi * v)), "R")
    c.linha(curva(guia), "B")
    c.linha(curva(lambda t: soma(guia(0), secao(math.pi * t))), "B")
    peca("sup_varredura", c)

    g1 = lambda t: (28 * t, 0, 6 * math.sin(math.pi * t))
    g2 = lambda t: (28 * t, 8 + 12 * t, 0)
    c = Cena()
    patch(c, lambda u, v: soma(vezes(g1(u), 1 - v), vezes(g2(u), v)), "R")
    c.linha(curva(g1), "B")
    c.linha(curva(g2), "B")
    for t in (0, 0.5, 1):
        c.no(g1(t), "R")
        c.no(g2(t), "R")
    peca("sup_varredura_av", c)

    eixo = [(0, 22, 0), (6, 22, 0), (11, 21, 0), (16, 18, 1), (19, 13, 3), (20, 8, 6), (20, 3, 9), (20, -2, 11)]

    def tubo(c, caminho, r, papel):
        aneis = []
        for i, q in enumerate(caminho):
            t = menos(caminho[min(i + 1, len(caminho) - 1)], caminho[max(i - 1, 0)])
            m = math.sqrt(sum(a * a for a in t))
            t = vezes(t, 1 / m)
            h = math.hypot(t[0], t[1])
            u = (-t[1] / h, t[0] / h, 0)
            v = (t[1] * u[2] - t[2] * u[1], t[2] * u[0] - t[0] * u[2], t[0] * u[1] - t[1] * u[0])
            aneis.append([soma(q, soma(vezes(u, r * math.cos(2 * math.pi * k / 24)), vezes(v, r * math.sin(2 * math.pi * k / 24)))) for k in range(24)])
        c.loft(aneis, papel)
        c.linha(aneis[0] + aneis[0][:1], papel, recorta=True)
        c.linha(aneis[-1] + aneis[-1][:1], papel, recorta=True)
        return c

    c = tubo(Cena(), eixo, 5.5, "R")
    c.linha([(-7, 22, 0), (0, 22, 0)], "B", trac=True)
    c.linha([(20, -2, 11), (20, -8, 14)], "B", trac=True)
    peca("sup_tubo", c)

    def perfil_s(k, alt):
        return lambda t: (26 * t, k, alt * math.sin(math.pi * t))

    s = [perfil_s(0, 12), perfil_s(11, 4), perfil_s(22, 10)]
    c = Cena()

    def pele(u, v):
        a, b, d = s[0](u), s[1](u), s[2](u)
        return tuple(a[i] * (1 - v) * (1 - 2 * v) + b[i] * 4 * v * (1 - v) + d[i] * v * (2 * v - 1) for i in range(3))

    patch(c, pele, "R")
    for f in s:
        c.linha(curva(f), "B")
    peca("sup_multisecoes", c)

    c = Cena()
    patch(c, lambda u, v: (9 * u, 20 * v, 0), "B", nu=1, nv=1)
    patch(c, lambda u, v: (21 + 9 * u, 20 * v, 11), "B", nu=1, nv=1)
    s_ = lambda u: (9 + 12 * u, 11 * (3 * u * u - 2 * u * u * u))
    patch(c, lambda u, v: (s_(u)[0], 20 * v, s_(u)[1]), "R", nv=1)
    peca("sup_concordancia", c)

    c = Cena()
    patch(c, lambda u, v: (9 * u, 20 * v, 0), "B", nu=1, nv=1)
    patch(c, lambda u, v: (24, 20 * v, 7 + 11 * u), "B", nu=1, nv=1)
    ponte = lambda u: ((1 - u) ** 2 * 9 + 2 * (1 - u) * u * 24 + u * u * 24, 10, u * u * 7)
    for dv in (-4, 4):
        c.linha(curva(lambda t: soma(ponte(t), (0, dv, 0))), "R")
    c.no(ponte(0), "R")
    c.no(ponte(1), "R")
    peca("sup_conectar", c)

    a = lambda t: (26 * t, 0, 14 + 5 * math.sin(2 * math.pi * t))
    b = lambda t: (26 * t, 18, 0)
    c = Cena()
    c.folha([curva(a, 12), curva(b, 12)], "R")
    for i in range(0, 7):
        c.linha([a(i / 6), b(i / 6)], "R")
    c.linha(curva(a), "B")
    c.linha(curva(b), "B")
    peca("sup_regrada", c)

    c = Cena()
    patch(c, onda, "B", nv=1)
    patch(c, lambda u, v: onda(u, v, 15), "R", nv=1)
    c.seta((12, 11, 0.5), (12, 11, 14), "R")
    c.linha([(12, 22, 0), (12, 22, 15)], "R", trac=True)
    peca("sup_deslocada", c)

    c = Cena()
    borda = [(0, 0, 3), (12, -1, 8), (24, 0, 3), (26, 11, 0), (24, 22, 4), (12, 23, 0), (0, 22, 4), (-2, 11, 6)]
    centro = (12, 11, 6)
    for i in range(len(borda)):
        c.faces.append(([[borda[i], borda[(i + 1) % len(borda)], centro]], "R", True, True))
        c.linha([soma(centro, vezes(menos(borda[i], centro), 0.3)), soma(centro, vezes(menos(borda[i], centro), 0.82))], "R")
    c.linha(borda + borda[:1], "B")
    peca("sup_preenchida", c)

    c = Cena()
    c.caixa(0, 0, 0, 18, 18, 12, "B")
    patch(c, lambda u, v: (18 * u, 18 * v, 23), "R", nu=1, nv=1)
    c.seta((9, 9, 12), (9, 9, 22), "R")
    peca("sup_extraida", c)

    c = Cena()
    patch(c, lambda u, v: (10 * math.cos(2 * math.pi * u), 10 * math.sin(2 * math.pi * u), 22 * v), "R", nu=40, nv=1)
    for z in (0, 22):
        c.linha([(10 * math.cos(math.radians(k)), 10 * math.sin(math.radians(k)), z) for k in range(0, 361, 8)], "R", recorta=z == 0)
    c.linha([(10 * math.cos(math.radians(k)), 10 * math.sin(math.radians(k)), 0) for k in range(135, 316, 9)], "B", trac=True)
    peca("sup_cilindro", c)

    c = Cena()
    c.revolucao([(12 * math.cos(math.radians(a)), 12 * math.sin(math.radians(a))) for a in range(-90, 91, 10)], papel="R")
    c.faces = [(f[0], f[1], f[2], False) for f in c.faces]
    anel = [(12 * math.cos(math.radians(a)), 12 * math.sin(math.radians(a)), 0) for a in range(0, 361, 6)]
    c.linha(anel[:23], "B")
    c.linha(anel[52:], "B")
    c.linha(anel[22:53], "B", trac=True)
    for giro in (20, 70):
        k, s = math.cos(math.radians(giro)), math.sin(math.radians(giro))
        c.linha([(12 * math.cos(math.radians(a)) * k, 12 * math.cos(math.radians(a)) * s, 12 * math.sin(math.radians(a)))
                 for a in range(-60, 91, 6)], "R", recorta=False)
    peca("sup_esfera", c)

    # filete entre duas superfícies a 90 graus
    r = 10
    meio = [(r - r * math.sin(math.radians(a)), r - r * math.cos(math.radians(a))) for a in range(0, 91, 10)]
    c = Cena()
    patch(c, lambda u, v: (22 * v, r + 12 * u, 0), "B", nu=1, nv=1)
    patch(c, lambda u, v: (22 * v, 0, r + 12 * u), "B", nu=1, nv=1)
    c.folha([[(x, y, z) for y, z in meio] for x in (0, 22)], "R")
    peca("sup_filete", c)

    # filete numa aresta: caixa de superfície aberta com a quina arredondada
    r = 8
    perfil = [(0, 18)] + [(10 + r * math.sin(math.radians(a)), 10 + r * math.cos(math.radians(a))) for a in range(0, 91, 10)] + [(18, 0)]
    c = Cena()
    for i in range(len(perfil) - 1):
        (y0, z0), (y1, z1) = perfil[i], perfil[i + 1]
        papel = "R" if 1 <= i < len(perfil) - 2 else "B"
        c.folha([[(0, y0, z0), (0, y1, z1)], [(24, y0, z0), (24, y1, z1)]], papel)
    c.linha([(24, 10, 18), (24, 18, 18), (24, 18, 10)], "R", trac=True)
    peca("sup_filete_aresta", c)

    c = Cena()
    patch(c, onda, "R", nv=1)
    c.linha(curva(lambda t: onda(t, 0)), "B")
    c.linha(curva(lambda t: onda(t, 1)), "B")
    peca("banc_superficies", c, area=(5, 6, 43, 42))

    # ---------- orientação do perfil na varredura: quadros ao longo da mesma guia ----------
    guia3 = lambda t: (30 * t, 10 * math.sin(math.pi * t), 14 * t * t)

    def quadros(nome, gira, inclina):
        c = Cena()
        c.linha(curva(guia3), "B")
        for t in (0.02, 0.5, 0.98):
            q = guia3(t)
            if inclina:
                d = menos(guia3(min(1, t + 0.02)), guia3(max(0, t - 0.02)))
                m = math.sqrt(sum(a * a for a in d))
                d = vezes(d, 1 / m)
                h = math.hypot(d[0], d[1])
                u = (-d[1] / h, d[0] / h, 0)
                v = (d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0])
            else:
                u, v = (0, 1, 0), (0, 0, 1)
            a = math.radians(gira * t)
            u, v = soma(vezes(u, math.cos(a)), vezes(v, math.sin(a))), soma(vezes(u, -math.sin(a)), vezes(v, math.cos(a)))
            cantos = [soma(q, soma(vezes(u, i * 5), vezes(v, j * 5))) for i, j in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            c.face(cantos, "R", dupla=True)
            c.linha(cantos + cantos[:1], "R")
        peca(nome, c)

    quadros("sweep_fixo", 0, False)
    quadros("sweep_frenet", 0, True)
    quadros("sweep_corrigido", 75, False)

    # ---------- operações: sempre o mesmo retalho ----------
    c = Cena()
    patch(c, onda, "B", nv=1, u1=0.55)
    bordas(c, onda, "B", u1=0.55, lados="acd")
    bordas(c, onda, "R", u0=0.55, trac=True, lados="abc")
    c.linha([onda(0.55, -0.2), onda(0.55, 1.2)], "R")
    peca("op_aparar", c)

    c = Cena()
    patch(c, onda, "B", nv=1)
    bordas(c, onda, "R")
    for u, v in ((0, 0), (1, 0), (1, 1), (0, 1)):
        c.no(onda(u, v), "R")
    peca("op_contorno", c)

    c = Cena()
    patch(c, onda, "B", nv=1)
    buraco = [(0.5 + 0.22 * math.cos(math.radians(k)), 0.5 + 0.3 * math.sin(math.radians(k))) for k in range(0, 361, 30)]
    c.linha([onda(u, v) for u, v in buraco], "R")
    peca("op_curar", c, R=g.MAIS(38, 38, 5), area=(4, 5, 42, 40))

    c = Cena()
    patch(c, onda, "B", nv=1)
    buraco = [(0.5 + 0.22 * math.cos(math.radians(k)), 0.5 + 0.3 * math.sin(math.radians(k))) for k in range(0, 361, 30)]
    c.linha([onda(u, v) for u, v in buraco], "B", trac=True)
    c.face([onda(u, v, 15) for u, v in buraco[:-1]], "R", dupla=True)
    c.linha([onda(u, v, 15) for u, v in buraco], "R")
    c.seta(onda(0.5, 0.5, 13), onda(0.5, 0.5, 1), "R")
    peca("op_desaparar", c)

    c = Cena()
    patch(c, lambda u, v: (16 * u, 18 * v, 0), "B", nu=1, nv=1)
    patch(c, lambda u, v: (25, 18 * v, 4 + 16 * u), "R", nu=1, nv=1)
    c.seta((13, 9, 3), (22, 9, 12), "R")
    peca("op_desmontar", c)

    c = Cena()
    patch(c, onda, "B", nv=1)
    c.linha(curva(lambda t: onda(0.45 + 0.1 * math.sin(math.pi * t), -0.18 + 1.36 * t)), "R")
    peca("op_dividir", c)

    c = Cena()
    patch(c, onda, "B", nv=1, u1=0.6)
    patch(c, onda, "R", nv=1, u0=0.6)
    bordas(c, onda, "R", u0=0.6, trac=True, lados="abc")
    c.seta(onda(0.62, 0.5, 6), onda(0.98, 0.5, 6), "R")
    peca("op_extrapolar", c)

    c = Cena()
    patch(c, onda, "B", nv=1, u1=0.34)
    patch(c, onda, "B", nv=1, u0=0.66)
    c.seta(onda(0.34, 0.5), onda(0.49, 0.5), "R")
    c.seta(onda(0.66, 0.5), onda(0.51, 0.5), "R")
    c.linha(curva(lambda t: onda(0.5, t)), "R", trac=True)
    peca("op_juntar", c)

    c = Cena()
    c.caixa(0, 0, 0, 16, 16, 14, "B")
    patch(c, lambda u, v: (16 * u, 16 * v, 23), "R", nu=1, nv=1)
    patch(c, lambda u, v: (25, 16 * u, 14 * v), "R", nu=1, nv=1)
    peca("op_multi_extrair", c)

    # ---------- híbrido ----------
    c = Cena()
    patch(c, onda, "B", nv=1, u1=0.5)
    patch(c, onda, "B", nv=1, u0=0.5)
    for v in (0.12, 0.37, 0.62, 0.87):
        c.linha([onda(0.4, v - 0.1), onda(0.6, v + 0.1)], "R")
        c.linha([onda(0.6, v - 0.1), onda(0.4, v + 0.1)], "R")
    peca("hib_costurar", c)

    c = Cena()
    c.caixa(0, 0, 0, 18, 18, 16, "B")
    corta = lambda u, v: (26 * u - 4, 26 * v - 4, 9 + 4 * math.sin(2 * math.pi * u))
    dentro = [(18 * i / 12, 18, 9 + 4 * math.sin(2 * math.pi * (18 * i / 12 + 4) / 26)) for i in range(13)]
    lado = [(18, 18 - 18 * i / 12, 9 + 4 * math.sin(2 * math.pi * 22 / 26)) for i in range(13)]
    c.linha(dentro + lado, "R")
    bordas(c, corta, "R", trac=True)
    peca("hib_dividir", c)

    c = Cena()
    patch(c, onda, "B", nv=1)
    base = lambda u, v: onda(u, v, 12)
    cima = lambda u, v: onda(u, v, 18)
    for f in (base, cima):
        patch(c, f, "R", nv=1)
    for u, v in ((0, 1), (1, 1), (1, 0)):
        c.linha([base(u, v), cima(u, v)], "R")
    c.faces.append(([[base(i / N, 1) for i in range(N + 1)] + [cima(i / N, 1) for i in range(N, -1, -1)]], "R", True, True))
    bordas(c, base, "R")
    bordas(c, cima, "R")
    peca("hib_engrossar", c)

    c = Cena()
    c.caixa(0, 0, 0, 18, 18, 10, "B")
    c.faces = [f for f in c.faces if not all(abs(v[2] - 10) < 1e-6 for v in f[0][0])]
    patch(c, lambda u, v: (18 * u, 18 * v, 20), "R", nu=1, nv=1)
    c.seta((9, 9, 19), (9, 9, 10), "R")
    peca("hib_fechar", c)

    rede = lambda u, v: (24 * u, 22 * v, 6 * math.sin(math.pi * u) * math.sin(math.pi * v) + 2 * u)
    c = Cena()
    c.folha(grade(rede), "R")
    for k in (0, 0.33, 0.67, 1):
        c.linha(curva(lambda t: rede(k, t)), "R")
        c.linha(curva(lambda t: rede(t, k)), "R")
    bordas(c, rede, "B")
    peca("hib_malha", c)

    c = Cena()
    plano = lambda u, v: (22 * u, 22 * v, 0)
    c.folha(grade(plano, 1, 1), "R")
    bordas(c, plano, "B")
    for k in (0.25, 0.5, 0.75):
        c.linha([plano(0, k), plano(k, 0)], "R")
        c.linha([plano(k, 1), plano(1, k)], "R")
    c.linha([plano(0, 1), plano(1, 0)], "R")
    peca("hib_preencher", c)
