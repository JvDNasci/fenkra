"""Estrutural e soldas: barras e perfis maciços ou vazados; o que o comando faz vai em RES."""
import math

from icones2.iso import Cena, ret

# perfil I na seção (u, v), largura 10 e altura 12
PERFIL_I = [(0, 0), (10, 0), (10, 2.6), (6.3, 2.6), (6.3, 9.4), (10, 9.4), (10, 12), (0, 12), (0, 9.4), (3.7, 9.4), (3.7, 2.6), (0, 2.6)]


def tubo(c, x0, x1, papel="R", y=0, z=0, lado=10, parede=2.4):
    c.prisma(ret(y, z, y + lado, z + lado), x0, x1, papel, eixo="x",
             furos=[ret(y + parede, z + parede, y + lado - parede, z + lado - parede)])
    return c


def desenhar(p, g):
    MAIS = g.MAIS

    c = tubo(Cena(), 0, 30)
    c.linha([(-10, 5, 5), (0, 5, 5)], "B", trac=True)
    c.linha([(30, 5, 5), (40, 5, 5)], "B", trac=True)
    p.peca("st_membro", c)

    c = Cena()
    c.prisma(PERFIL_I, 0, 24, "R", eixo="x")
    c.linha([(-7, 5, 6), (0, 5, 6)], "B", trac=True)
    p.peca("banc_estrutural", c)

    c = Cena()
    c.prisma([(y - 16, z) for y, z in PERFIL_I], 0, 7, "R", eixo="x")
    c.prisma([(0, 0), (10, 0), (10, 2.6), (2.6, 2.6), (2.6, 12), (0, 12)], 0, 7, "B", eixo="x")
    tubo(c, 0, 7, "B", y=14, lado=11)
    p.peca("st_biblioteca", c)

    # cantos entre dois membros, em L visto de cima
    def canto(nome, a, b, **kw):
        c = Cena()
        c.prisma(a, 0, 11, "B")
        c.prisma(b, 0, 11, "R")
        p.peca(nome, c, **kw)

    canto("st_canto_nenhum", ret(12, 0, 24, 9), ret(0, 12, 9, 24))
    canto("st_canto_aparar", ret(0, 0, 24, 9), ret(0, 9, 9, 24))
    canto("st_canto_meia", [(0, 0), (24, 0), (24, 10), (10, 10)], [(0, 0), (10, 10), (10, 24), (0, 24)])
    canto("st_canto_encaixe", [(0, 0), (24, 0), (24, 12), (12, 12), (12, 6), (3, 6), (3, 0)], [(0, 0), (3, 0), (3, 6), (12, 6), (12, 24), (0, 24)])

    c = Cena()
    for i in range(4):
        c.caixa(21 - 7 * i, 0, 0, 28 - 7 * i, 14, 5 * (i + 1), "R")
    c.linha([(28, 17, 0), (0, 17, 20)], "B")
    p.peca("st_escada", c)

    # tubulação: tubo deitado, joelho (o que o comando faz) e tubo em pé com flange
    c = tubo(Cena(), 0, 16, "B")
    c.caixa(16, -1.5, -1.5, 29, 11.5, 11.5, "R")
    c.caixa(17.5, 0, 11.5, 27.5, 10, 25, "B")
    c.caixa(14, -3.5, 25, 31, 13.5, 28.5, "R")
    p.peca("st_tubulacao", c)

    c = Cena()
    barra = 3.4
    c.caixa(0, 0, 0, barra, barra, 26, "B")
    c.caixa(0, 30 - barra, 0, barra, 30, 26, "B")
    c.caixa(0, 0, 26, barra, 30, 26 + barra, "B")
    for y0, y1 in ((barra, 15), (30 - barra, 15)):
        dy = 1.8 if y0 < y1 else -1.8
        c.prisma([(y0, 8), (y0 + dy * 1.4, 8), (y1 + dy * 0.7, 26), (y1 - dy * 0.7, 26)], 0, barra, "R", eixo="x")
    p.peca("st_montagem", c)

    c = tubo(Cena(), 0, 22, "B")
    c.caixa(22, -4, -4, 25.5, 14, 14, "R")
    p.peca("st_placa", c)

    c = Cena()
    c.caixa(0, 0, 0, 4, 9, 26, "B")
    c.caixa(4, 0, 0, 27, 9, 4, "B")
    # no eixo y o perfil é (z, x)
    c.prisma([(4, 4), (19, 4), (4, 19)], 3, 6, "R", eixo="y")
    p.peca("st_reforco", c)

    c = Cena()
    c.caixa(0, 0, 0, 24, 12, 4, "B")
    c.caixa(3, 0, 4, 8, 12, 24, "B")
    c.prisma([(4, 8), (15, 8), (4, 19)], 0, 12, "R", eixo="y")
    p.peca("st_solda", c)
