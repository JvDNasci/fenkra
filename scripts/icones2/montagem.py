"""Montagem: os componentes são blocos; a relação ou o movimento entre eles vai em RES."""
import math

from icones2.iso import Cena, circulo, ret, soma, vezes


def engrenagem(cx, cy, ro, ri, dentes, fase=0.0):
    pts = []
    q = 360 / dentes
    for i in range(dentes):
        for da, r in ((-.3, ri), (-.17, ro), (.17, ro), (.3, ri)):
            a = math.radians(q * (i + da) + fase)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def anel_z(c, cx, cy, r, z, a0, a1, papel="R", passos=30):
    pts = [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / passos)), cy + r * math.sin(math.radians(a0 + (a1 - a0) * i / passos)), z) for i in range(passos + 1)]
    c.linha(pts, papel)
    c.ponta(pts[-1], pts[-3], papel)


def desenhar(p, g):
    MAIS, XIS, CADEADO, FAISCA = g.MAIS, g.XIS, g.CADEADO, g.FAISCA

    def peca(nome, c, **kw):
        p.peca(nome, c, **kw)

    c = Cena()
    c.caixa(0, 0, 0, 12, 12, 12, "B")
    c.caixa(12, 0, 0, 22, 12, 6, "B")
    peca("asm_nova", c, R=MAIS(36, 36, 6), area=(5, 5, 41, 37))

    c = Cena()
    c.caixa(0, 0, 0, 24, 24, 4, "B")
    c.caixa(6, 6, 15, 18, 18, 27, "R")
    c.linha([(6, 6, 4), (18, 6, 4), (18, 18, 4), (6, 18, 4), (6, 6, 4)], "R", trac=True)
    c.seta((12, 12, 14), (12, 12, 6), "R")
    peca("asm_inserir", c)

    c = Cena()
    c.caixa(16, 0, 0, 30, 14, 14, "R")
    lados = [(0, 16), (14, 16), (14, 30), (0, 30)]
    for a, b in zip(lados, lados[1:] + lados[:1]):
        for z in (0, 14):
            c.linha([(a[0], a[1], z), (b[0], b[1], z)], "B", trac=True)
        c.linha([(a[0], a[1], 0), (a[0], a[1], 14)], "B", trac=True)
    peca("asm_peca_nova", c, R=MAIS(37, 38, 5), area=(5, 5, 43, 40))

    c = Cena()
    c.caixa(0, 0, 0, 10, 10, 10, "R")
    c.caixa(14, 0, 0, 24, 10, 10, "R")
    peca("asm_grupo", c, B="M11 8H5v32h6M37 8h6v32h-6", area=(10, 10, 38, 38))

    c = Cena()
    c.caixa(0, 0, 0, 14, 14, 14, "B")
    peca("asm_link", c, R="M28 37h-3a6 6 0 0 1 0-12h9a6 6 0 0 1 6 6M32 31h4a6 6 0 0 1 0 12h-9a6 6 0 0 1-6-6", area=(4, 4, 31, 31))

    def parafuso(c, cx, cy, z_topo, comp, papel="R", r=3.6):
        c.cilindro(cx, cy, r, z_topo - comp, z_topo, papel)
        c.prisma(circulo(cx, cy, r * 2, 6), z_topo, z_topo + 4.5, papel)
        return c

    c = Cena()
    c.caixa(0, 0, 0, 24, 18, 5, "B")
    parafuso(c, 12, 9, 17, 12)
    c.linha([(8.4, 9, 7), (15.6, 9, 9.5)], "R")
    peca("asm_fixadores", c)

    c = Cena()
    parafuso(c, 0, 0, 34, 16)
    c.cilindro(0, 0, 7.5, 9, 11.5, "R", furo=3.8)
    c.prisma(circulo(0, 0, 8, 6), -2, 4, "R", furos=[circulo(0, 0, 3.8, 24)])
    c.linha([(0, 0, -8), (0, 0, -3)], "B", trac=True)
    c.linha([(0, 0, 5), (0, 0, 8)], "B", trac=True)
    c.linha([(0, 0, 12), (0, 0, 17)], "B", trac=True)
    peca("asm_conjunto", c)

    # fileira: chapa com duas linhas alternadas de prendedores e a borda que ela segue
    c = Cena()
    c.caixa(0, 0, 0, 34, 24, 4, "B")
    for i in range(3):
        c.cilindro(7 + 10 * i, 7, 2.9, 4, 7, "R")
    for i in range(2):
        c.cilindro(12 + 10 * i, 16, 2.9, 4, 7, "R")
    c.linha([(0, 0, 4), (34, 0, 4)], "R")
    peca("asm_fileira", c)

    c = Cena()
    for z in (0, 9):
        c.caixa(0, 0, z, 9, 16, z + 6, "B")
        c.caixa(17, 0, z, 26, 16, z + 6, "B")
    c.seta((13, 8, 27), (13, 8, -5), "R")
    c.linha([(9, 16, 15), (9, 16, 0)], "R")
    c.linha([(17, 16, 15), (17, 16, 0)], "R")
    peca("asm_furo_pecas", c)

    c = Cena()
    c.prisma(engrenagem(0, 0, 12, 9, 8), 0, 5, "B", furos=[circulo(0, 0, 3.2, 20)])
    c.prisma(engrenagem(22.5, 0, 12, 9, 8, 22.5), 0, 5, "R", furos=[circulo(22.5, 0, 3.2, 20)])
    peca("asm_engrenagens", c)

    c = Cena()
    c.cilindro(12, 12, 10, 0, 30, "B", eixo="x")
    c.caixa(5, 9.5, 21.5, 25, 14.5, 25.5, "R")
    peca("asm_chaveta", c)

    c = Cena()
    c.caixa(0, 0, 0, 16, 16, 14, "B")
    peca("asm_numerar", c, R=g.C(36, 12, 8) + "M34 10l3-2v8" + g.L((30, 17), (22, 24)), area=(4, 14, 32, 43), fr=g.C(36, 12, 8))

    c = Cena()
    c.caixa(0, 0, 0, 24, 14, 5, "B")
    c.caixa(0, 0, 5, 7, 14, 11, "B")
    c.caixa(17, 0, 5, 24, 14, 11, "B")
    c.caixa(7, 0, 16, 17, 14, 26, "R")
    c.linha([(7, 14, 5), (17, 14, 5)], "R")
    c.seta((12, 14, 15), (12, 14, 8), "R")
    peca("asm_recorte_peca", c)

    c = Cena()
    for i, papel in enumerate(("B", "R", "R")):
        c.caixa(12 * i, 0, 0, 12 * i + 8, 8, 8, papel)
    c.seta((2, 14, 0), (30, 14, 0), "R")
    peca("asm_repeticao", c)

    # espelhar componente (B615): o L e a imagem dele, com o plano do espelho no meio
    c = Cena()
    c.caixa(0, 0, 0, 12, 12, 5, "B")
    c.caixa(0, 0, 5, 5, 12, 16, "B")
    c.linha([(16, -3, 0), (16, 15, 0), (16, 15, 20), (16, -3, 20), (16, -3, 0)], "R")
    c.caixa(20, 0, 0, 32, 12, 5, "R")
    c.caixa(27, 0, 5, 32, 12, 16, "R")
    peca("asm_espelhar", c)

    # reusar padrão (B497): um parafuso já montado e os outros três que o comando põe
    c = Cena()
    c.caixa(0, 0, 0, 30, 30, 4, "B")
    c.cilindro(7, 7, 3.5, 4, 11, "B")
    for x, y in ((23, 7), (7, 23), (23, 23)):
        c.cilindro(x, y, 3.5, 4, 11, "R")
    peca("asm_reusar", c)

    c = Cena()
    c.caixa(0, 14, 0, 11, 25, 11, "B")
    c.cilindro(21, 5.5, 6, 0, 12, "R")
    arc = lambda a0, a1, z: [(12.5 + 15 * math.cos(math.radians(a0 + (a1 - a0) * i / 12)), 12.5 + 15 * math.sin(math.radians(a0 + (a1 - a0) * i / 12)), z) for i in range(13)]
    for a0, a1 in ((145, 260), (-35, 80)):
        t = arc(a0, a1, 14)
        c.linha(t, "R")
        c.ponta(t[-1], t[-3])
    peca("asm_substituir", c)

    # ---------- restrições: duas peças e o vínculo ----------
    c = Cena()
    c.caixa(0, 0, 0, 10, 10, 8, "B")
    c.caixa(18, 0, 0, 28, 10, 15, "B")
    c.linha([(-4, 14, 0), (32, 14, 0)], "R")
    c.seta((5, 20, 0), (5, 14.5, 0), "R")
    c.seta((23, 20, 0), (23, 14.5, 0), "R")
    peca("rest_alinhar", c)

    c = Cena()
    c.caixa(0, 0, 0, 26, 12, 3.5, "B")
    a = math.radians(52)
    co, si = math.cos(a), math.sin(a)
    perfil_zx = [(3.5, 0), (3.5 + 22 * si, 22 * co), (3.5 + 22 * si + 3.5 * co, 22 * co - 3.5 * si), (3.5 + 3.5 * co, -3.5 * si + 3)]
    c.prisma(perfil_zx, 0, 12, "B", eixo="y")
    arco_ = [(17 * math.cos(math.radians(k)), 12, 3.5 + 17 * math.sin(math.radians(k))) for k in range(5, 50, 7)]
    c.linha(arco_, "R")
    c.ponta(arco_[-1], arco_[-2])
    c.ponta(arco_[0], arco_[1])
    peca("rest_angulo", c)

    c = Cena()
    c.caixa(0, 0, 0, 18, 18, 7, "B")
    c.caixa(0, 0, 19, 18, 18, 26, "B")
    for z in (7, 19):
        c.face([(0, 0, z), (18, 0, z), (18, 18, z), (0, 18, z)], "R", dupla=True)
        c.linha([(18, 0, z), (18, 18, z), (0, 18, z)], "R")
    c.seta((9, 18, 18), (9, 18, 9), "R", dupla=True)
    peca("rest_coincidencia", c)

    c = Cena()
    c.caixa(0, 0, 0, 12, 12, 12, "B")
    c.caixa(17, 0, 0, 29, 12, 12, "B")
    peca("rest_conjunta", c, R=CADEADO(24, 36), area=(5, 5, 43, 30))

    c = Cena()
    c.caixa(0, 0, 0, 24, 24, 5, "B")
    c.revolucao([(9 * math.cos(math.radians(a)), 14 + 9 * math.sin(math.radians(a))) for a in range(-90, 91, 10)], 12, 12, "R")
    c.no((12, 12, 5), "R")
    peca("rest_contato", c)

    # tangente (B615): rolo deitado encostado na chapa, com a linha do contato em destaque
    c = Cena()
    c.caixa(0, 0, 0, 26, 22, 4, "B")
    c.cilindro(11, 12, 8, 2, 24, "R", eixo="x")
    c.linha([(0, 11, 4), (26, 11, 4)], "R")
    peca("rest_tangente", c)

    # largura (B615): a lingueta no meio do rasgo, com o eixo do centro
    c = Cena()
    c.caixa(0, 0, 0, 30, 14, 4, "B")
    c.caixa(0, 0, 4, 5, 14, 16, "B")
    c.caixa(25, 0, 4, 30, 14, 16, "B")
    c.caixa(11, 0, 6, 19, 14, 24, "R")
    c.linha([(15, 7, 24), (15, 7, 33)], "R")
    peca("rest_largura", c)

    c = Cena()
    c.caixa(0, 0, 0, 6, 16, 18, "B")
    c.caixa(24, 0, 0, 30, 16, 18, "B")
    c.seta((7, 16, 9), (23, 16, 9), "R", dupla=True)
    peca("rest_distancia", c)

    c = Cena()
    c.prisma(engrenagem(0, 0, 10, 7.5, 8), 0, 5, "B", furos=[circulo(0, 0, 2.6, 16)])
    c.prisma(engrenagem(22, 0, 13.5, 11, 12, 15), 0, 5, "R", furos=[circulo(22, 0, 3.4, 16)])
    anel_z(c, 0, 0, 12, 8, 150, 290)
    peca("rest_engrenagem", c)

    c = Cena()
    c.caixa(3, 3, 0, 19, 19, 14, "B")
    c.linha([(-3, 25, 0), (25, 25, 0), (25, -3, 0)], "R")
    for k in range(0, 5):
        x = 1 + 6 * k
        c.linha([(x, 25, 0), (x - 3, 28, -3)], "R")
    peca("rest_fixar", c)

    c = Cena()
    c.caixa(0, 0, 0, 16, 16, 12, "B")
    c.caixa(9, 9, 0, 25, 25, 12, "B")
    c.caixa(9, 9, 12, 16, 16, 12.4, "R")
    peca("rest_interferencia", c, R=XIS(38, 11, 5), area=(4, 8, 40, 43))

    c = Cena()
    c.caixa(0, 0, 0, 24, 20, 4, "B")
    c.caixa(0, 0, 17, 24, 20, 21, "B")
    for x in (5, 12, 19):
        c.linha([(x, 20, 4), (x, 20, 17)], "R")
    peca("rest_paralelo", c)

    c = Cena()
    c.caixa(0, 0, 0, 24, 18, 4, "B")
    c.caixa(0, 0, 4, 4, 18, 22, "B")
    c.linha([(4, 18, 11), (11, 18, 11), (11, 18, 4)], "R")
    c.no((7.5, 18, 7.5), "R")
    peca("rest_perpendicular", c)

    c = Cena()
    c.cilindro(0, 0, 6, 0, 5, "B")
    c.cilindro(24, 0, 10, 0, 5, "B")
    voltas = [(0 + 6.6 * math.cos(math.radians(a)), 6.6 * math.sin(math.radians(a)), 5) for a in range(100, 261, 10)]
    outra = [(24 + 10.6 * math.cos(math.radians(a)), 10.6 * math.sin(math.radians(a)), 5) for a in range(-80, 81, 10)]
    c.linha(voltas + outra[:] + voltas[:1], "R")
    peca("rest_polia", c)

    # ---------- juntas: o eixo em BASE, o movimento permitido em RES ----------
    c = Cena()
    c.caixa(0, 0, 0, 14, 14, 12, "B")
    c.caixa(14, 0, 0, 28, 14, 12, "B")
    c.linha([(14, 14, 0), (14, 14, 12), (14, 0, 12)], "R")
    peca("junta_rigida", c, R=XIS(36, 12, 5) , area=(4, 9, 40, 43))

    c = Cena()
    c.cilindro(0, 0, 4, 0, 24, "B")
    c.caixa(2, -3, 8, 22, 3, 14, "B")
    anel_z(c, 0, 0, 14, 24, -20, 250)
    peca("junta_revolucao", c)

    c = Cena()
    c.caixa(0, 4, 0, 34, 12, 4, "B")
    c.caixa(9, 0, 4, 21, 16, 12, "B")
    c.seta((1, 8, 17), (29, 8, 17), "R", dupla=True)
    peca("junta_prismatica", c)

    c = Cena()
    c.cilindro(10, 10, 3.6, -8, 36, "B", eixo="x")
    c.cilindro(10, 10, 8, 8, 20, "B", eixo="x", furo=3.7)
    c.seta((2, 24, 10), (27, 24, 10), "R", dupla=True)
    arco_ = [(27, 10 + 9 * math.cos(math.radians(a)), 10 + 9 * math.sin(math.radians(a))) for a in range(-20, 201, 12)]
    c.linha(arco_, "R")
    c.ponta(arco_[-1], arco_[-3])
    peca("junta_cilindrica", c)

    c = Cena()
    c.cilindro(10, 10, 5.5, -4, 30, "B", eixo="x")
    for i in range(5):
        x = i * 5.2
        c.linha([(x + 3.5 * a / 180, 10 + 5.65 * math.cos(math.radians(a)), 10 + 5.65 * math.sin(math.radians(a))) for a in range(-40, 141, 15)], "R")
    c.seta((2, 22, 10), (26, 22, 10), "R")
    arco_ = [(32, 10 + 9 * math.cos(math.radians(a)), 10 + 9 * math.sin(math.radians(a))) for a in range(-20, 161, 12)]
    c.linha(arco_, "R")
    c.ponta(arco_[-1], arco_[-3])
    peca("junta_parafuso", c)

    c = Cena()
    c.caixa(0, 0, -4, 30, 30, 0, "B")
    c.caixa(5, 5, 0, 15, 15, 8, "B")
    c.seta((16, 10, 1), (29, 10, 1), "R")
    c.seta((10, 16, 1), (10, 29, 1), "R")
    anel_z(c, 10, 10, 9, 11, 140, 380)
    peca("junta_planar", c)

    c = Cena()
    c.cilindro(0, 0, 3.5, 0, 12, "B")
    c.revolucao([(8 * math.cos(math.radians(a)), 18 + 8 * math.sin(math.radians(a))) for a in range(-50, 91, 10)], papel="B")
    for eixo_anel in (0, 1):
        if eixo_anel == 0:
            anel_z(c, 0, 0, 13, 18, 20, 160)
        else:
            t = [(13 * math.cos(math.radians(a)) * .707, -13 * math.cos(math.radians(a)) * .707, 18 + 13 * math.sin(math.radians(a))) for a in range(20, 161, 10)]
            c.linha(t, "R")
            c.ponta(t[-1], t[-3])
    peca("junta_esferica", c)

    c = Cena()
    c.caixa(0, 0, 0, 15, 15, 9, "B")
    c.caixa(15, 3, 0, 25, 12, 18, "R")
    peca("banc_montagem", c)
