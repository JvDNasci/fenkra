"""Gera a família de ícones do Fenkra em assets/icons2 e a prancha de conferência.

Linguagem (B258, B315, B595): traço uniforme e arredondado, duas cores do tema e preenchimento
translúcido da mesma cor. BASE mostra o que já existia; RES mostra o que o comando faz. Os SVGs
guardam os marcadores BASE e RES no lugar da cor, que `icons.rs` troca em tempo de execução. Na
animação do mouse só a camada RES se move (icone_anim.rs). Grade de 48, margem 6, legível em 24 px.

Onde desenhar:
- comando 2D (sketch, cotas, desenho) e interface: `ic(nome, B=..., R=...)` aqui. Todo contorno
  fechado ganha preenchimento sozinho; `fb=""` ou `fr=""` desliga.
- comando de peça: monte a cena 3D num módulo de scripts/icones2 (iso.py faz a vista 2:1 e as
  linhas ocultas) e registre com `p.peca(nome, cena)`, que substitui o desenho de mesmo nome.
Um ícone novo também entra na lista `modelos!` de icons.rs.

Uso: python -I scripts/gerar_icones2.py
"""
import math
import os
import re
import sys
import xml.etree.ElementTree as ET

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ANTIGOS = os.path.join(RAIZ, "assets", "icons")
SAIDA = os.path.join(RAIZ, "assets", "icons2")
PRANCHA = os.path.join(RAIZ, "docs", "benchmark", "detalhe", "icones.html")

# Traço em unidades da grade de 48: em 24 px, 2 vira 1 px e 2,5 vira 1,25 px. O resultado é mais
# grosso que a base para o ícone continuar legível mesmo num tema de pouco contraste entre as cores.
TRACO_BASE = 2
TRACO_RES = 2.5
PONTO = 5
TRACEJADO = "3.5 4"
# Opacidade do preenchimento: a peça fica discreta e a ação aparece.
CHEIO_BASE = 0.16
CHEIO_RES = 0.28
CIMA = -math.pi / 2

I = {}


def n(v):
    """Número curto para o SVG."""
    s = f"{v:.1f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def ic(nome, B="", R="", b="", r="", pb=(), pr=(), fb=None, fr=None):
    """Registra um ícone. B e R: traço cheio. b e r: tracejado. pb e pr: pontos.

    fb e fr são os preenchimentos translúcidos da peça e da ação. Sem eles, todo contorno fechado
    de B e de R é preenchido sozinho; passe "" para não preencher."""
    if nome in I:
        raise SystemExit(f"ícone repetido: {nome}")
    I[nome] = (B, R, b, r, tuple(pb), tuple(pr), fechados(B) if fb is None else fb, fechados(R) if fr is None else fr)


def DENTES(x, y0, y1, amp, passos):
    """Parede de rosca vertical: serrilhado de x para x + amp."""
    p = [(x, y0)]
    for i in range(1, passos + 1):
        p.append((x + (amp if i % 2 else 0), y0 + (y1 - y0) * i / passos))
    return L(*p)


def fechados(d):
    """Os subcaminhos fechados de `d`: os que têm z e os círculos feitos de dois arcos."""
    partes = re.findall(r"M[^M]*", d)
    return "".join(p for p in partes if "z" in p or re.fullmatch(r"M[^a-zA-Z]+a[^a-zA-Z]+a[^a-zA-Z]+", p))


# ---------- primitivas de traço ----------

def L(*p):
    return "M" + "L".join(f"{n(x)} {n(y)}" for x, y in p)


def Z(*p):
    return L(*p) + "z"


def E(x, y, rx, ry):
    return (f"M{n(x - rx)} {n(y)}a{n(rx)} {n(ry)} 0 1 0 {n(2 * rx)} 0"
            f"a{n(rx)} {n(ry)} 0 1 0 {n(-2 * rx)} 0")


def C(x, y, r):
    return E(x, y, r, r)


def Q(x, y, w, h):
    return f"M{n(x)} {n(y)}h{n(w)}v{n(h)}h{n(-w)}z"


def pol(cx, cy, r, a):
    t = math.radians(a)
    return cx + r * math.cos(t), cy + r * math.sin(t)


def arc(cx, cy, r, a0, a1):
    """Arco de a0 a a1 em graus (0 à direita, 90 para baixo)."""
    x0, y0 = pol(cx, cy, r, a0)
    x1, y1 = pol(cx, cy, r, a1)
    grande = 1 if abs(a1 - a0) > 180 else 0
    sentido = 1 if a1 > a0 else 0
    return f"M{n(x0)} {n(y0)}A{n(r)} {n(r)} 0 {grande} {sentido} {n(x1)} {n(y1)}"


def ponta(x, y, ang, h=5.5):
    """Ponta de seta aberta em (x, y), apontando para `ang` em radianos."""
    return L(pol(x, y, h, math.degrees(ang) + 150), (x, y), pol(x, y, h, math.degrees(ang) - 150))


def S(x1, y1, x2, y2, h=5.5):
    """Seta."""
    return L((x1, y1), (x2, y2)) + ponta(x2, y2, math.atan2(y2 - y1, x2 - x1), h)


def S2(x1, y1, x2, y2, h=5.5):
    """Seta dupla."""
    return S(x1, y1, x2, y2, h) + ponta(x1, y1, math.atan2(y1 - y2, x1 - x2), h)


def SA(cx, cy, r, a0, a1, h=5.5):
    """Arco com ponta no fim."""
    x, y = pol(cx, cy, r, a1)
    return arc(cx, cy, r, a0, a1) + ponta(x, y, math.radians(a1 + (90 if a1 > a0 else -90)), h)


def SA2(cx, cy, r, a0, a1, h=5):
    """Arco com ponta nos dois lados."""
    x, y = pol(cx, cy, r, a0)
    return SA(cx, cy, r, a0, a1, h) + ponta(x, y, math.radians(a0 - (90 if a1 > a0 else -90)), h)


def amostra(fn, t0, t1, passos):
    return L(*[fn(t0 + (t1 - t0) * i / passos) for i in range(passos + 1)])


# ---------- vocabulário ----------

def CUBO(x=24, y=6, w=16, d=8, h=18):
    """Caixa isométrica: contorno e as três arestas da frente."""
    return (Z((x, y), (x + w, y + d), (x + w, y + d + h), (x, y + 2 * d + h), (x - w, y + d + h), (x - w, y + d))
            + L((x - w, y + d), (x, y + 2 * d), (x + w, y + d)) + L((x, y + 2 * d), (x, y + 2 * d + h)))


def CUBO_OCULTO(x=24, y=6, w=16, d=8, h=18):
    return L((x - w, y + d + h), (x, y + h), (x + w, y + d + h)) + L((x, y), (x, y + h))


def F_TOPO(x=24, y=6, w=16, d=8):
    return Z((x, y), (x + w, y + d), (x, y + 2 * d), (x - w, y + d))


def PL(y=34, x=6, w=26, h=16, s=10):
    """Plano em perspectiva: paralelogramo com a borda de baixo em y."""
    return Z((x, y), (x + s, y - h), (x + s + w, y - h), (x + w, y))


def ONDA(x=6, y=20):
    return f"M{n(x)} {n(y)}c6-6 12-6 18-2s12 4 18-2"


def PATCH(x=6, y=20):
    """Retalho de superfície: bordas onduladas, sem volume."""
    return ONDA(x, y) + "v16c-6 6-12 6-18 2s-12-4-18 2z"


CURVA = "M6 36C14 8 30 40 42 12"
PASTA = "M6 38V10h13l4 5h19v23z"
OLHO = "M4 24c8-13 32-13 40 0c-8 13-32 13-40 0z"


def MAIS(x=37, y=37, s=6):
    return f"M{n(x - s)} {n(y)}h{n(2 * s)}M{n(x)} {n(y - s)}v{n(2 * s)}"


def XIS(x=37, y=37, s=5):
    return L((x - s, y - s), (x + s, y + s)) + L((x + s, y - s), (x - s, y + s))


def CHECK(x=37, y=37, s=6):
    return L((x - s, y), (x - s / 3, y + s * .7), (x + s, y - s * .8))


def FAISCA(x=37, y=37, s=7):
    """Selo de automático: estrela de quatro pontas."""
    k = s * .28
    return Z((x, y - s), (x + k, y - k), (x + s, y), (x + k, y + k), (x, y + s), (x - k, y + k), (x - s, y), (x - k, y - k))


def CADEADO(x=37, y=37):
    return Q(x - 7, y - 2, 14, 10) + f"M{n(x - 4)} {n(y - 2)}v-3a4 4 0 0 1 8 0v3"


def ENGRENAGEM(x, y, ro, ri, dentes):
    p = []
    q = 360 / dentes
    for i in range(dentes):
        for da, r in ((-.3, ri), (-.17, ro), (.17, ro), (.3, ri)):
            p.append(pol(x, y, r, q * (i + da)))
    return Z(*p)


def CURSOR(x, y, k=1.0):
    p = [(0, 0), (0, 22), (6, 16.5), (10, 25), (14, 23), (10, 15), (17, 15)]
    return Z(*[(x + a * k, y + b * k) for a, b in p])


def PAGINA(x=10, y=6, w=28, h=36):
    return f"M{n(x)} {n(y)}h{n(w - 8)}l8 8v{n(h - 8)}h{n(-w)}zM{n(x + w - 8)} {n(y)}v8h8"


def FOLHA(x=6, y=8, w=36, h=32):
    """Folha de desenho com carimbo."""
    return Q(x, y, w, h) + f"M{n(x + w - 15)} {n(y + h)}v-8h15"


def TABELA(x=6, y=8, w=36, h=32, lin=3, col=2):
    s = Q(x, y, w, h)
    for i in range(1, lin):
        s += f"M{n(x)} {n(y + h * i / lin)}h{n(w)}"
    for i in range(1, col):
        s += f"M{n(x + w * i / col)} {n(y)}v{n(h)}"
    return s


def desenhos():
    # ---------- arquivo e aplicativo ----------
    ic("pasta", B=PASTA, R=MAIS(24, 27, 7))
    ic("abrir_projeto", B="M8 38V10h11l4 5h15v7", R="M8 38l7-16h29l-7 16z")
    ic("novo_projeto", B=PASTA, R=CUBO(24, 17, 9, 4.5, 8))
    ic("nova_peca", B=CUBO(20, 7, 14, 7, 14), R=MAIS(37, 37, 6))
    ic("salvar", B="M8 8h25l7 7v25H8z", R="M16 8v10h14V8M14 40V26h20v14")
    ic("importar_arquivo", B=CUBO(24, 20, 12, 6, 10), R="M24 5v12M18 11l6 6 6-6")
    ic("exportar_arquivo", B=CUBO(19, 19, 12, 6, 11), R=S(27, 21, 42, 6, 8))
    ic("pacote_fabrica", B="M6 42V22l11 7v-7l11 7v-7l11 7V8h3v34z", R="M12 6v10M7 12l5 5 5-5M14 36h5M25 36h5")
    ic("conversao_lote", B=Q(6, 6, 18, 24) + "M12 30v8h18V34", R="M30 18h12M37 13l5 5-5 5")
    ic("formatos_suportados", B=Q(6, 8, 36, 32) + "M6 19h36M6 30h36M19 8v32", R=CHECK(30, 24, 4))
    ic("liberar_revisao", B=Q(8, 6, 24, 34), R=CADEADO(34, 34))
    ic("onde_usado", B=CUBO(20, 6, 12, 6, 12), R=C(32, 32, 7) + "M37 37l6 6")
    ic("curso", B=Z((6, 12), (24, 18), (42, 12), (42, 34), (24, 40), (6, 34)) + "M24 18V40", R=CHECK(34, 8, 4))
    ic("mapa_macro", B=Q(6, 6, 14, 10) + Q(28, 6, 14, 10) + Q(17, 32, 14, 10), R="M20 11h8M13 16v8h11v8M35 16v8H24")
    ic("perfil_fluxo", B=C(20, 16, 7) + "M6 42c0-9 6-14 14-14s14 5 14 14", R="M30 12h12M38 8l4 4-4 4")
    ic("comparar", B=Q(6, 10, 15, 28) + Q(27, 10, 15, 28), R=S2(15, 24, 33, 24, 4))
    ic("estado_sem_revisao", B=Q(6, 4, 22, 32), R=C(32, 32, 12) + "M26 32h12")
    ic("estado_liberada", B=Q(6, 4, 22, 32), R=CHECK(30, 30, 14), fr="")
    ic("estado_editado", B=Q(6, 4, 22, 32), R="M17 44l3-10 18-18 7 7-18 18zM33 21l7 7")
    ic("estado_leitura", B=Q(6, 4, 22, 32), R=E(30, 33, 15, 9) + C(30, 33, 3.5))
    ic("estado_conflito", B=Q(8, 6, 24, 34), R="M33 22l11 20H22zM33 30v6M33 39v1")
    ic("config", B=ENGRENAGEM(24, 24, 18, 13.5, 8), R=C(24, 24, 6))
    ic("personalizar", B="M8 13h32M8 24h32M8 35h32", R=C(30, 13, 4) + C(16, 24, 4) + C(26, 35, 4))
    ic("parametro", B="M6 36h36M6 32v8M15 34v4M24 34v4M33 34v4M42 32v8", R="M30 28l-5-8h10zM30 20V9")
    ic("macro", B=PAGINA() + "M16 22h8M16 29h6", R=Z((24, 25), (24, 39), (36, 32)))
    ic("idioma", B=C(24, 24, 18), R=E(24, 24, 8, 18) + "M6 24h36")
    ic("navegacao", B=C(24, 24, 8), R=SA(24, 24, 17, 200, 340) + SA(24, 24, 17, 20, 160))
    ic("atalhos", B=Q(4, 12, 40, 24) + "M14 30h20", R=Q(10, 17, 6, 6) + Q(21, 17, 6, 6) + Q(32, 17, 6, 6))
    ic("aparencia", B=CUBO(20, 13, 13, 6.5, 13), R="M36 6c-4 6-6 8-6 11a6 6 0 0 0 12 0c0-3-2-5-6-11z")
    ic("filtro", B="M6 9h36L30 24H18z", R="M18 24v13l12 5V24")
    ic("estilo", B=CUBO(), R=L((24, 26), (32, 22)) + L((24, 33), (40, 25)) + L((24, 40), (40, 32)))
    ic("exemplo", B="M24 13c-5-4-11-5-18-4v28c7-1 13 0 18 4 5-4 11-5 18-4V9c-7-1-13 0-18 4z", R="M24 13v28")
    ic("exibicao", B=F_TOPO(24, 24, 16, 8) + L((8, 32), (8, 37), (24, 45), (40, 37), (40, 32)),
       R=F_TOPO(24, 3, 16, 8) + L((8, 11), (8, 16), (24, 24), (40, 16), (40, 11)))
    ic("coletor", B="M6 22v18h36V22", R=Q(10, 8, 11, 11) + Q(26, 12, 11, 11) + S(24, 26, 24, 36, 5))
    ic("conexao", B="M6 12h12M30 36h12", R="M18 12c14 0-2 24 12 24", pr=[(18, 12), (30, 36)])
    ic("render", B="M6 16h8l3-6h14l3 6h8v24H6z", R=C(24, 28, 8) + "M38 6v6M35 9h6")
    ic("ortho", B=Q(26, 12, 16, 24), R=S(6, 14, 22, 14) + S(6, 24, 22, 24) + S(6, 34, 22, 34))
    ic("ajustar", B="M6 16V6h10M32 6h10v10M42 32v10H32M16 42H6V32", R=CUBO(24, 12, 10, 5, 10))
    ic("mostrar", B=OLHO, R=C(24, 24, 6))
    ic("ocultar", B=OLHO, R=L((8, 40), (40, 8)))
    ic("ocultos", b=CUBO(), R="M12 24c6-8 18-8 24 0c-6 8-18 8-24 0z" + C(24, 24, 2.5))
    ic("origem", B=Z((6, 36), (24, 28), (42, 36), (24, 44)), R=S(24, 32, 24, 6) + S(24, 32, 42, 40) + S(24, 32, 6, 40), pr=[(24, 32)])
    ic("an_zebra", B=C(24, 24, 18), R="M10 13c8 4 20 4 28 0M6.5 23c10 6 25 6 35 0M9 34c9 4 21 4 30 0")
    ic("an_curvatura", B="M6 38c10-16 26-22 36-22",
       R=L((12, 30), (7, 20)) + L((20, 24), (15, 11)) + L((28, 19), (24, 7)) + L((36, 17), (35, 9))
       + "M7 20c2-4 5-7 8-9s6-3 9-4 7-1 11 2")
    ic("an_sombreado", B=C(24, 24, 18), R="M30 7a18 18 0 0 1 0 34a24 24 0 0 0 0-34z")
    ic("an_inclinacao", B="M6 40h36", R=L((13, 40), (18, 10)) + L((18, 10), (30, 10)) + L((30, 10), (35, 40)))
    ic("an_isofotas", B=C(24, 24, 18), R="M12 28a12 12 0 0 1 24 0M17 28a7 7 0 0 1 14 0M22 28a2 2 0 0 1 4 0M10 18c4-5 24-5 28 0")
    ic("an_dfm", B=Q(8, 12, 32, 24), R=L((15, 25), (21, 31), (33, 17)) + L((8, 40), (40, 40)))
    ic("pl_regra", B="M7 10l3 30h28l3-30", R="M14 10l2 23h16l2-23M20 4h8")
    # B148: recursos de plástico; o traço de base é a parede/piso que já existia
    ic("an_conexao", B="M6 30c6-10 12-10 16-10M42 30c-6-10-12-10-16-10", R="M24 10v28M18 14l6-4 6 4M18 34l6 4 6-4")
    ic("an_desvio", B="M6 34c10-12 26-12 36 0", R="M6 22c10-12 26-12 36 0M14 17v9M24 14v9M34 17v9")
    ic("an_pente", B="M6 38c8-14 26-20 36-20", R="M10 32l-5-7M17 26l-4-9M25 22l-2-12M33 19l1-9M41 18l3-5")
    # B418: lista de requisitos (base) com as marcas de conferido (resultado)
    ic("verificar", B=Q(10, 6, 28, 36) + "M22 15h11M22 24h11M22 33h11", R=L((13, 15), (15.5, 17.5), (19, 12)) + L((13, 24), (15.5, 26.5), (19, 21)) + L((13, 33), (15.5, 35.5), (19, 30)))

    # ---------- sketch ----------
    ic("sk_selecionar", B="M30 40c4-3 8-6 12-12", R=CURSOR(12, 8, 1.2), pb=[(42, 28)])
    ic("sk_linha", R=L((10, 38), (38, 10)), pb=[(10, 38), (38, 10)])
    ic("sk_polilinha", R=L((8, 36), (18, 14), (30, 30), (40, 10)), pb=[(8, 36), (18, 14), (30, 30), (40, 10)])
    ic("sk_ponto", B="M24 8v9M24 31v9M8 24h9M31 24h9", pr=[(24, 24)])
    ic("sk_retangulo", R=Q(8, 12, 32, 24), pb=[(8, 36), (40, 12)], B=C(8, 36, 4) + C(40, 12, 4))
    ic("sk_retangulo_centro", R=Q(8, 12, 32, 24), B=MAIS(24, 24, 7), b=L((24, 24), (40, 12)), pb=[(40, 12)])
    # B550: retângulo inclinado por 3 pontos, paralelogramo e círculo tangente a 3 elementos
    ic("sk_retangulo3", R=Z((8, 30), (28, 10), (40, 22), (20, 42)), pb=[(8, 30), (28, 10), (40, 22)])
    ic("sk_paralelogramo", R=Z((6, 36), (30, 36), (42, 12), (18, 12)), pb=[(6, 36), (30, 36), (42, 12)])
    ic("sk_circulo_tangente", B=Z((6, 40), (42, 40), (24, 8)), R=C(24, 29.5, 10.5))
    ic("sk_circulo", R=C(24, 24, 17), B=L((24, 24), pol(24, 24, 17, -40)), pb=[(24, 24)])
    ic("sk_circulo3", R=C(24, 24, 16), B=C(16, 10, 4.5) + C(40, 24, 4.5) + C(16, 38, 4.5), fr="", fb=C(16, 10, 4.5) + C(40, 24, 4.5) + C(16, 38, 4.5))
    ic("sk_arco3", R=arc(24, 32, 18, 180, 360), pb=[(6, 32), (24, 14), (42, 32)])
    ic("sk_arco_centro", R=arc(14, 34, 24, -80, -5),
       B=L((14, 34), pol(14, 34, 24, -80)) + L((14, 34), pol(14, 34, 24, -5)), pb=[(14, 34)])
    ic("sk_poligono", R=Z(*[pol(24, 24, 18, 60 * i) for i in range(6)]), B=L((24, 24), pol(24, 24, 18, 0)), pb=[(24, 24)])
    ic("sk_spline", R="M6 34C12 12 22 12 26 24S38 36 42 14", pb=[(6, 34), (17, 16), (26, 24), (35, 31), (42, 14)])
    ic("sk_rasgo", R="M16 14h16a10 10 0 0 1 0 20H16a10 10 0 0 1 0-20z", B=L((16, 24), (32, 24)), pb=[(16, 24), (32, 24)])
    ic("sk_aparar", B="M16 7v34M32 7v34", R="M6 24h10M32 24h10" + XIS(24, 24, 4.5))
    ic("sk_estender", B="M38 7v34", R=L((8, 24), (20, 24)), r=L((20, 24), (37, 24)), pr=[(20, 24)])
    ic("sk_espelhar", b="M24 6v36", B=L((20, 12), (8, 18), (14, 36)), R=L((28, 12), (40, 18), (34, 36)), pb=[(8, 18)], pr=[(40, 18)])
    ic("sk_offset", B="M8 40c0-18 14-32 32-32", R="M19 40c0-12 9-21 21-21")
    ic("sk_mover", b=Q(6, 26, 16, 16), R=Q(26, 6, 16, 16) + S(16, 24, 24, 16, 5))
    ic("sk_copiar", B=Q(6, 6, 22, 22), R=Q(18, 18, 24, 24))
    ic("sk_girar", B=Q(12, 22, 18, 18), R=Z(*[pol(21, 31, 13, a) for a in (-100, -10, 80, 170)]) + SA(21, 31, 20, -80, -5, 5))
    ic("sk_grade", B="M6 16h36M6 32h36M16 6v36M32 6v36", R=Q(16, 16, 16, 16))
    ic("sk_snap", B="M8 42h32", R="M12 6v14a12 12 0 0 0 24 0V6h-7v14a5 5 0 0 1-10 0V6zM12 13h7M29 13h7", pb=[(24, 42)])
    ic("sk_cota", B="M10 36V18M38 36V18", R=S2(10, 24, 38, 24, 4.5))
    ic("sk_auto_cota", B=Q(6, 20, 24, 20), R=S2(6, 11, 30, 11, 4.5) + FAISCA(38, 34, 8))
    ic("sk_auto_restricao", B=Q(6, 12, 24, 26), R="M12 32V20M12 32h12" + FAISCA(38, 34, 8))
    ic("sk_checar", B="M26 8H8v24h10", R=C(30, 26, 10) + L((37, 33), (43, 40)))
    ic("sk_construcao", B="M8 8v32h32", r=C(26, 22, 13) + L((8, 40), (40, 8)))
    ic("sk_converter", B="M8 12h32", r="M8 36h32", R=S2(24, 18, 24, 30, 4.5))
    ic("sk_projetar", B=F_TOPO(24, 4, 14, 7), R=PL(44, 6, 26, 12, 10) + S(24, 21, 24, 34, 4.5))
    ic("sk_intersecao", B=CUBO(24, 5, 13, 6.5, 26), R=Z((4, 34), (14, 24), (44, 24), (34, 34)))

    # restrições do sketch
    ic("r_coincidente", B=L((6, 40), (24, 24)) + L((24, 24), (42, 34)), R=C(24, 24, 7))
    ic("r_concentrica", B=C(24, 24, 18), R=C(24, 24, 9), pr=[(24, 24)])
    ic("r_fixa", B=L((6, 40), (18, 26)), pb=[(18, 26)], R=Q(22, 20, 20, 16) + "M26 20v-5a6 6 0 0 1 12 0v5")
    ic("r_horizontal", b=L((8, 38), (40, 12)), R="M6 25h36", pr=[(6, 25), (42, 25)])
    ic("r_vertical", b=L((10, 40), (38, 8)), R="M24 6v36", pr=[(24, 6), (24, 42)])
    ic("r_igual", B="M6 10h36M6 38h36", R="M14 20h20M14 28h20")
    ic("r_paralela", B=L((6, 32), (30, 8)), R=L((18, 40), (42, 16)))
    ic("r_perpendicular", B="M6 40h36", R="M22 40V8M22 30h10v10")
    ic("r_ponto_medio", B="M6 24h36M6 18v12M42 18v12", pr=[(24, 24)], R="M24 12v5M24 31v5")
    ic("r_simetrica", b="M24 6v36", B="M6 24h36", R="M12 18v12M36 18v12", pr=[(12, 24), (36, 24)])
    ic("r_tangente", B=C(20, 28, 14), R="M4 14h40", pr=[(20, 14)])

    # cotas do sketch
    ic("cota_horizontal", B="M8 38V16M40 38V16", R=S2(8, 24, 40, 24, 4.5))
    ic("cota_vertical", B="M36 8H14M36 40H14", R=S2(24, 8, 24, 40, 4.5))
    ic("cota_angulo", B=L((42, 40), (8, 40), (34, 14)), R=SA2(8, 40, 24, -44, -2, 4.5))
    ic("cota_raio", B="M8 8a32 32 0 0 1 32 32" + L((8, 40), (8, 8)) + L((8, 40), (40, 40)), R=S(8, 40, *pol(8, 40, 32, -45)), pr=[(8, 40)], fb="M8 40V8a32 32 0 0 1 32 32z")
    ic("cota_diametro", B=C(24, 24, 18), R=S2(*pol(24, 24, 18, 140), *pol(24, 24, 18, -40)))


    ic("revolucao", b="M24 6v36", B=L((24, 12), (34, 12), (34, 20), (29, 24), (29, 36), (24, 36)), R=E(24, 24, 18, 7) + ponta(6, 24, CIMA, 5))

    # filetes
    # B60: era o mesmo desenho da caixa; agora a caixa com as quinas de cima e as da frente já arredondadas
    ic("prop_minima", B="M26 34c10 0 10-20 18-20", R="M6 34h20M26 28v12")
    ic("prop_tangente", B="M6 42h36", R="M6 34h20c10 0 10-20 18-20", pr=[(26, 34)])
    ic("sk_filete", B="M10 42V26M26 10h16", R="M10 26A16 16 0 0 1 26 10", pr=[(10, 26), (26, 10)])
    ic("sk_chanfro", B="M10 42V26M26 10h16", R="M10 26L26 10", pr=[(10, 26), (26, 10)])

    # chanfros
    ic("chanfro_dist", B="M8 18v12M18 8h12M40 18v12M18 40h12", R=L((8, 18), (18, 8)) + L((30, 8), (40, 18)) + L((40, 30), (30, 40)) + L((18, 40), (8, 30)))
    ic("chanfro_dist_dist", B="M14 42V30M28 14h14", b=L((14, 30), (14, 14), (28, 14)),
       R=L((14, 30), (28, 14)) + "M6 14v16M4 14h4M4 30h4M14 6h14M14 4v4M28 4v4")
    ic("chanfro_dist_angulo", B="M14 42V30M30 14h12", b=L((14, 30), (14, 14), (30, 14)),
       R=L((14, 30), (30, 14)) + "M14 6h16M14 4v4M30 4v4" + SA(30, 14, 11, 135, 180, 3.5))


    # linhas
    ic("linha_pontos", R=L((6, 40), (42, 8)), pb=[(14, 33), (34, 15)])
    ic("linha_direcao", B=S(8, 14, 24, 14, 5), R=L((14, 36), (42, 36)), pr=[(14, 36)])
    ic("linha_angulo", B="M6 36c10-3 26-3 36 0", R=L((20, 34), (36, 8)) + arc(20, 34, 12, -58, -5), pr=[(20, 34)])
    ic("linha_bissetriz", B=L((42, 8), (8, 24), (42, 40)), R=L((8, 24), (44, 24)))
    ic("linha_eixo", B=E(24, 13, 11, 4.5) + "M13 13v22a11 4.5 0 0 0 22 0V13", R="M24 4v40")
    ic("linha_normal", B=ONDA(6, 38), R=S(24, 36, 24, 8, 5.5), pr=[(24, 36)])
    ic("linha_planos", B=Z((4, 38), (14, 14), (26, 14), (26, 38)) + Z((26, 14), (44, 8), (44, 32), (26, 38)), R="M26 6v38")
    ic("linha_tangente", B="M8 40C8 20 22 8 42 8", R=L((4, 28), (28, 4)), pr=[(16, 16)])

    # pontos
    ic("ponto_centro", B=C(24, 24, 18), R=MAIS(24, 24, 7))
    ic("ponto_coord", B=S(10, 40, 10, 6, 4.5) + S(10, 40, 44, 40, 4.5), r="M10 18h20M30 18v22", pr=[(30, 18)])
    ic("ponto_curva", B=CURVA, pr=[(24, 24)])
    ic("ponto_deslocado", pb=[(10, 38)], R=S(13, 35, 31, 17, 5), pr=[(37, 11)])
    ic("ponto_entre", B="M8 24h32", pb=[(8, 24), (40, 24)], pr=[(24, 24)], R="M24 14v4M24 30v4")
    ic("ponto_intersecao", B=PL(40, 4, 30, 18, 10), R="M12 8c4 10 8 16 14 22", pr=[(26, 30)], r="M26 30l8 8")
    ic("ponto_intersecao_curvas", B="M6 12c14 2 22 16 36 24M6 36c14-2 22-16 36-24", pr=[(24, 24)], R=C(24, 24, 7))
    ic("ponto_plano", B=PL(40, 4, 30, 28, 10), r=L((10, 28), (24, 28)) + L((24, 28), (28, 16)), pr=[(24, 28)])
    ic("ponto_proj_curva", B="M6 38c12-12 24-12 36 0", R=S(24, 10, 24, 26, 5), pb=[(24, 10)], pr=[(24, 29)])
    ic("ponto_projetado", B=PATCH(6, 24), R=S(24, 6, 24, 25, 5), pb=[(24, 6)], pr=[(24, 29)])
    ic("ponto_superficie", B=ONDA(6, 36), R=S(13, 31, 10, 18, 4.5) + S(24, 34, 24, 21, 4.5) + S(35, 36, 38, 23, 4.5), pr=[(13, 31), (24, 34), (35, 36)])
    ic("ponto_tangente", B="M6 40c8-30 28-30 36 0", R="M12 17h24", pr=[(24, 17)])

    # ---------- curvas ----------
    ic("circulo3d", B=PL(44, 4, 30, 34, 10), R=E(24, 27, 11, 8) + S(24, 27, 24, 4, 5.5), pr=[(24, 27)])
    ic("circulo3p", R=E(24, 24, 18, 13) + C(8, 18, 3.5) + C(40, 18, 3.5) + C(24, 37, 3.5), fr=C(8, 18, 3.5) + C(40, 18, 3.5) + C(24, 37, 3.5), b="M24 11v26")
    ic("conica", B="M6 40h36M24 44V6", R="M8 8c4 30 28 30 32 0")
    ic("espiral", R=amostra(lambda t: pol(24, 24, 3 + t * 15 / 900, t), 0, 900, 60), pb=[(24, 24)])
    ic("helice", B="M24 4v40", R=amostra(lambda t: (24 + 14 * math.cos(t), 40 - t * 32 / (6 * math.pi) + 3 * math.sin(t)), 0, 6 * math.pi, 60))
    ic("polilinha3d", b=F_TOPO(24, 22, 20, 10), R=L((8, 32), (22, 12), (30, 26), (40, 8)), pr=[(8, 32), (22, 12), (30, 26), (40, 8)])
    ic("spline", R="M6 30C10 8 20 12 24 24S38 42 42 18", pb=[(6, 30), (24, 24), (42, 18)])
    ic("spline_controle", B=L((6, 38), (14, 8), (34, 40), (42, 10)), R="M6 38C14 8 34 40 42 10", pb=[(14, 8), (34, 40)])
    ic("spine", B=L((8, 14), (8, 34)) + L((22, 8), (26, 30)) + L((34, 18), (42, 36)), R="M4 26c8 0 14-4 20-6s12 4 20 8")
    ic("curva_extraida", B=CUBO(20, 14, 14, 7, 16), R=L((26, 8), (42, 16)) + L((6, 21), (20, 28)))
    ic("curva_intersecao", B=PATCH(6, 18) + "M16 8v32M32 8v32M16 8h16M16 40h16", R="M16 25c6-1 10 2 16 3")
    ic("curva_combinada", B=PL(44, 4, 30, 34, 10) + "M10 8v14", b="M10 38c8-6 20 2 26-6M10 20c8-10 18-2 26-10", R="M10 30c8-12 18-2 26-14", pr=[(10, 30), (36, 16)])
    ic("curva_juntar", B="M6 36c4-12 8-14 14-14", R="M20 22c8 0 8 14 14 14s8-10 8-14", pr=[(20, 22)])
    ic("curva_paralela", B=PL(44, 4, 30, 34, 10), R="M10 34c4-12 12-16 24-18M18 38c4-10 8-14 20-16")
    ic("curva_proj_sup", B=PATCH(6, 26), b="M8 8c8-6 24 6 32-2", R="M8 31c8-6 24 6 32-2" + S(24, 9, 24, 24, 4.5))
    ic("curva_projetada", B=PL(44, 4, 30, 16, 10), b="M10 10c8-8 24 6 30-2", R="M14 36c6-6 16 2 22-4" + S(24, 10, 24, 28, 4.5))
    ic("wf_repetir", B=CURVA, pr=[(9, 28), (17, 21), (24, 24), (31, 27), (39, 18)])
    # continuidade: o que muda é a junção, por isso o pente de curvatura só aparece em G2
    ic("cont_g0", B="M6 36h18", R="M24 36L40 8", pr=[(24, 36)])
    ic("cont_g1", B="M6 36h18", R="M24 36c8 0 14-10 16-28", pr=[(24, 36)])
    ic("cont_g2", B="M6 36h18", R="M24 36c8 0 14-10 16-28M30 34l4 7M36 28l6 5M39 20l6 2", pr=[(24, 36)])


    # ---------- montagem ----------
    ic("asm_regras_cor", B="M8 12h32M8 24h32M8 36h32", R="M14 12m-4 0a4 4 0 1 0 8 0a4 4 0 1 0-8 0M30 24m-4 0a4 4 0 1 0 8 0a4 4 0 1 0-8 0M20 36m-4 0a4 4 0 1 0 8 0a4 4 0 1 0-8 0")
    ic("asm_catalogo", B="M10 8h24a4 4 0 0 1 4 4v28H14a4 4 0 0 1-4-4zM10 36a4 4 0 0 1 4-4h24", R="M19 13h10v5H19zM22 18v10M26 18v10")
    ic("asm_calculo", B=Q(8, 6, 32, 36), R=Q(13, 11, 22, 8) + "M14 26h4M22 26h4M30 26h4M14 34h4M22 34h4M30 34h4")
    # B118 e B124: a peça e a moeda com o preço dela; folha de passos com a peça descendo no lugar
    ic("custos", B=CUBO(14, 4, 10, 5, 10), R=C(33, 33, 11) + "M37 29.5c-2-2.2-7.5-1.8-7.5 1s7.5 2.2 7.5 5-5.5 3.2-7.5 1M33.2 26v14")
    ic("asm_instrucoes", B=Q(5, 6, 38, 36) + "M28 16h9M28 24h9M28 32h9", R=Q(11, 25, 11, 10) + S(16.5, 11, 16.5, 21, 4))
    ic("asm_lista", B="M20 12h22M20 24h22M20 36h22", R=C(10, 12, 4) + C(10, 24, 4) + C(10, 36, 4))
    ic("asm_sub_selecao", b=Q(6, 6, 36, 36), R="M24 15v7M14 30v-8h20v8" + C(24, 12, 3) + C(14, 33, 3) + C(34, 33, 3))
    ic("asm_subconjunto", B=C(24, 10, 4) + "M24 14v10", R="M10 34V24h28v10" + Q(5, 34, 10, 8) + Q(33, 34, 10, 8))
    ic("mec_auto", B=L((8, 38), (22, 16), (40, 24)), R=C(8, 38, 3.5) + C(22, 16, 3.5) + C(40, 24, 3.5) + FAISCA(36, 38, 7))
    ic("mec_simular", B=L((8, 40), (18, 26), (38, 36)) + C(18, 26, 3.5), R=Z((28, 6), (28, 22), (41, 14)))

    # restrições de montagem: duas peças e o vínculo em destaque
    ic("rest_atualizar", B=Q(16, 16, 16, 16), R=SA(24, 24, 18, -160, -20, 5) + SA(24, 24, 18, 20, 160, 5))
    ic("rest_auto", B=Q(6, 8, 14, 14) + Q(20, 22, 14, 14), R=FAISCA(36, 13, 8))
    ic("rest_rapida", B=Q(5, 20, 14, 20) + Q(29, 20, 14, 20), R=Z((27, 4), (18, 24), (24, 24), (21, 44), (31, 20), (25, 20)))
    ic("rest_sob_pedido", B=Q(4, 8, 16, 16), R=C(32, 32, 11) + "M32 26v6l5 3")
    ic("rest_cremalheira", B="M4 42h40M4 36h4l2-4h4l2 4h4l2-4h4l2 4h4l2-4h4l2 4h4", R=ENGRENAGEM(24, 17, 12, 9, 8) + C(24, 17, 3))

    # juntas: o eixo é base, o movimento permitido é resultado
    ic("junta_came", B="M24 4v9M18 4h12", R="M10 28a14 14 0 0 1 28-6c0 10-8 18-16 18s-12-6-12-12z", pb=[(24, 24)])
    ic("junta_ponto_curva", B="M6 36c10-24 26 8 36-20", R=S(19, 14, 31, 14, 4.5), pr=[(24, 26)])

    # ---------- desenho ----------
    ic("des_novo", B=FOLHA(4, 6, 32, 28), R=C(34, 34, 10) + MAIS(34, 34, 5), fr=C(34, 34, 10))
    ic("des_abrir", B=FOLHA(6, 16, 30, 26), R=S(20, 29, 36, 9, 6))
    ic("des_salvar", B=FOLHA(6, 8, 36, 24), R=S(24, 13, 24, 28, 5) + "M8 42h32")
    ic("des_folha", B="M14 6h28v28", R=FOLHA(6, 14, 28, 28))
    ic("des_vista", B=CUBO(13, 4, 9, 4.5, 10), R=Q(22, 24, 20, 18) + "M22 33h10v-9" + S(22, 14, 34, 20, 4.5), fr=Q(22, 24, 20, 18))
    ic("des_tres_vistas", B=Q(6, 6, 18, 14), R=Q(6, 27, 18, 15) + Q(31, 6, 11, 14), b="M10 20v7M20 20v7M24 10h7M24 16h7")
    ic("des_iso", B=L((6, 30), (6, 42), (42, 42), (42, 30)), R=CUBO(24, 4, 15, 7.5, 16))
    ic("des_projetada", B=Q(6, 8, 14, 14), R=Q(28, 26, 14, 14) + L((20, 22), (28, 26)), r="M6 22v18h22")
    ic("des_corte", b="M6 22h36", B=Q(10, 8, 28, 32), R="M10 34l12-12M16 40l18-18M28 40l10-10")
    ic("des_detalhe", B=L((4, 40), (4, 12), (22, 12)), R=C(13, 12, 8) + C(33, 32, 11) + L((19, 18), (25, 24)))
    ic("des_planificada", R=Z((16, 4), (32, 4), (32, 16), (44, 16), (44, 32), (32, 32), (32, 44), (16, 44), (16, 32), (4, 32), (4, 16), (16, 16)), b=Q(16, 16, 16, 16), fb="")
    ic("des_vista_camera", B=L((6, 16), (6, 8), (14, 8)) + L((34, 8), (42, 8), (42, 16)) + L((42, 32), (42, 40), (34, 40)) + L((14, 40), (6, 40), (6, 32)), R=Q(11, 17, 17, 15) + L((28, 22), (37, 16), (37, 33), (28, 27)) + "z")
    ic("des_esboco", B=FOLHA(4, 8, 34, 32), R="M12 34l3-9 22-21 7 7-22 21zM31 10l7 7")
    ic("des_centro", B=C(24, 24, 15), R="M24 4v12M24 20v8M24 32v12M4 24h12M20 24h8M32 24h12")
    ic("des_balao", B="M6 40h20", R=C(32, 15, 10) + L((25, 22), (14, 40)))
    ic("des_baloes_auto", B="M6 42h22", R=C(14, 13, 7) + L((14, 20), (14, 42)) + C(30, 21, 6) + L((26, 26), (20, 42)) + FAISCA(38, 37, 7))
    ic("des_inspecao", B=TABELA(6, 18, 28, 24, 3, 2), R=C(36, 12, 7) + "M34 9.5l2.5-1.5v8")
    ic("des_inspecao_baloes", B="M6 42h22v-16h-22z", R=C(36, 12, 6) + C(38, 34, 6) + L((28, 26), (31, 16)) + L((28, 36), (32, 35)))
    ic("des_inspecao_csv", B=TABELA(6, 6, 30, 22, 2, 2), R="M11 34v4l-3 6M23 34v4l-3 6M35 34v4l-3 6" + S(42, 8, 42, 30, 4))
    ic("des_inspecao_xlsx", B=TABELA(6, 6, 30, 22, 2, 2), R="M16 31l16 13M32 31l-16 13")
    ic("pmi_empilhamento", B=Q(6, 30, 12, 10) + Q(18, 30, 10, 10) + Q(28, 30, 14, 10), R=S2(6, 20, 42, 20, 4) + "M6 16v8M42 16v8")
    ic("des_automatico", B=Q(6, 16, 22, 20) + "M6 12V6M28 12V6M9 9h16", R=FAISCA(36, 27, 10) + FAISCA(38, 9, 5))
    ic("des_bloco_titulo", B=Q(6, 8, 36, 32), R=Q(16, 26, 26, 14) + "M28 26v14M16 33h12M32 31h7M32 35h5")
    ic("des_bom", B=TABELA(6, 8, 36, 32, 4, 2), R="M6 16V8h36v8z")
    ic("des_esquema", B=L((10, 36), (22, 14), (40, 30)), R=C(10, 36, 4) + C(22, 14, 4) + C(40, 30, 4) + "M4 42h12")
    ic("des_nota", B="M26 16h16M26 24h16M26 32h10", R=S(20, 18, 7, 38, 5))
    ic("des_datum", B="M6 40h36", R=Z((16, 40), (32, 40), (24, 30)) + "M24 30v-6" + Q(15, 6, 18, 18))
    ic("des_gdt", B="M6 40h36", R=TABELA(6, 8, 36, 14, 1, 3) + "M24 22v18")
    ic("des_rugosidade", B="M6 38h36", R=L((14, 28), (20, 38), (32, 12), (42, 12)))
    ic("des_solda", B="M6 42h36M24 42V24", R=L((42, 10), (24, 10), (12, 28)) + Z((30, 10), (38, 10), (30, 2)))
    ic("des_dxf", B=PAGINA(6, 4, 30, 34), R=S(26, 43, 44, 43, 5) + L((12, 31), (18, 13), (25, 27), (30, 16)) + Q(10, 29, 4, 4) + Q(16, 11, 4, 4) + Q(23, 25, 4, 4) + Q(28, 14, 4, 4))
    ic("des_pdf", B=PAGINA(6, 4, 30, 34) + "M12 26h18M12 32h12", R=S(26, 43, 44, 43, 5) + Q(12, 11, 18, 9), fb="", fr=Q(12, 11, 18, 9))
    ic("des_svg", B=PAGINA(6, 4, 30, 34) + "M10 18h22", R=S(26, 43, 44, 43, 5) + "M11 32c0-19 20-19 20 0" + C(11, 18, 2.5) + C(32, 18, 2.5) + C(21, 18, 3), fr="")
    ic("des_tab_corte", B=TABELA(6, 8, 36, 16, 2, 2), R=Q(6, 30, 36, 10) + L((18, 30), (14, 40)) + L((34, 30), (30, 40)))
    ic("des_tab_dobras", B=TABELA(6, 8, 36, 16, 2, 2), R="M6 40h20a8 8 0 0 0 8-8v-2")
    ic("des_tab_furos", B=TABELA(6, 8, 36, 16, 2, 2), R=C(24, 35, 7) + "M24 25v3M24 42v3M14 35h3M31 35h3")

    # B614: vista interrompida (os dois pedaços e os traços de ruptura), corte local e auxiliar
    ic("des_interrompida", B="M18 14H6v20h12M30 14h12v20H30", R="M18 10v11l-3 2 6 2-3 2v11M30 10v11l-3 2 6 2-3 2v11")
    ic("des_corte_local", B=Q(6, 8, 36, 32), R="M16 24c0-7 8-9 13-6s8 8 3 13-10 4-13 1-3-4-3-8zM19 27l7-7M23 31l9-9M29 32l4-4", fr="M16 24c0-7 8-9 13-6s8 8 3 13-10 4-13 1-3-4-3-8z")
    ic("des_auxiliar", B=Z((6, 42), (30, 42), (6, 24)), R=Z((22, 10), (30, 4), (44, 22), (36, 28)) + S(19, 32, 28, 21, 4.5), fr=Z((22, 10), (30, 4), (44, 22), (36, 28)))

    # cotas em lote: a linha numa só altura, os degraus da base e as chamadas da ordenada
    ic("des_cota_cadeia", B=Q(6, 28, 36, 14), R="M6 24V8M20 24V8M42 24V8" + S2(7, 13, 19, 13, 4) + S2(21, 13, 41, 13, 4))
    ic("des_cota_base", B=Q(6, 30, 36, 12), R="M6 26V6M22 26V15M42 26V6" + S2(7, 20, 21, 20, 4) + S2(7, 10, 41, 10, 4))
    ic("des_cota_ordenada", B=Q(6, 28, 36, 14), R="M8 24V12M22 24V12M40 24V12M5 8h6M19 8h6M37 8h6", pr=[(8, 28)])

    # cotas de desenho: a mesma cota, agora sobre uma peça
    ic("des_cota_h", B=Q(10, 22, 28, 20), R="M10 18V8M38 18V8" + S2(11, 12, 37, 12, 4.5))
    ic("des_cota_v", B=Q(6, 10, 20, 28), R="M30 10h12M30 38h12" + S2(36, 11, 36, 37, 4.5))
    ic("des_cota_al", B=Z((12, 36), (34, 14), (42, 22), (20, 44)), R=S2(6, 30, 28, 8, 4.5))
    ic("des_cota_ang", B=L((8, 42), (42, 42)) + L((8, 42), (30, 14)), R=SA2(8, 42, 26, -50, -3, 4.5))
    ic("des_cota_d", B=Q(6, 12, 36, 30) + C(24, 27, 10), R=S2(14, 27, 34, 27, 4))
    ic("des_cota_r", B="M6 42V22a16 16 0 0 1 16-16h20", R=S(24, 24, 11, 11, 5), pr=[(24, 24)])
    # cota inteligente (B107): a peça com furo, a cota linear em cima e a seta do diâmetro
    ic("des_cota_inteligente", B=Q(6, 18, 36, 24) + C(17, 30, 5), R="M6 18V7M42 18V7" + S2(7, 11, 41, 11, 4.5) + S(38, 40, 24, 33, 4.5))


    # vistas
    ic("vista_iso", B=Q(6, 6, 36, 36), R=CUBO(24, 12, 12, 6, 12))

    # seleção
    ic("sel_clique", B=C(14, 14, 8), R=CURSOR(18, 18, 1.0))
    ic("sel_caixa_janela", B=C(24, 24, 7), R=Q(6, 8, 36, 32))
    ic("sel_caixa_cruzada", B=C(36, 24, 9), r=Q(6, 8, 28, 32))
    ic("sel_caixa_auto", B=C(24, 24, 6), R="M26 8H6v32h20", r="M26 8h16v32H26")
    ic("sel_corpo", R=CUBO(), B="M4 12V4h8M36 4h8v8M44 36v8h-8M12 44H4v-8")
    ic("sel_filtro", b=Q(6, 8, 36, 32), R=XIS(24, 24, 9))


    # ---------- chapa: perfil de lado, a dobra é o resultado ----------
    # fechamento de canto (B293): vista de cima, duas paredes e a peça que fecha o vão
    # B35: aba entre perfis, desdobrar/redobrar parcial e converter em chapa
    # B40: dobra cônica: o tronco dobrado (base) e o setor de coroa que ele desenvolve (resultado)
    ic("sm_dobra_conica", B=Z((16, 10), (32, 10), (42, 28), (6, 28)), R=arc(14, 44, 22, -75, -15) + arc(14, 44, 10, -75, -15) + L((19.7, 22.7), (16.6, 34.3)) + L((35.3, 38.3), (23.7, 41.4)))

    # ---------- estrutural ----------
    ic("st_corte", B=TABELA(6, 8, 36, 14, 2, 1), R=Q(6, 28, 36, 12) + L((22, 28), (18, 40)))
    # B628: assistente de ligações (perfil em base, peça em resultado)
    ic("st_assistente", B=Q(19, 6, 10, 26), R=Q(8, 32, 32, 6) + C(13, 42, 2) + C(35, 42, 2) + L((32, 14), (38, 8)) + L((34, 20), (42, 18)))
    ic("st_lig_base", B=Q(19, 6, 10, 28), R=Q(7, 34, 34, 6) + L((12, 30), (12, 44)) + L((36, 30), (36, 44)))
    ic("st_lig_emenda", B=Q(5, 17, 17, 14) + Q(26, 17, 17, 14), R=Q(13, 20, 22, 8) + C(18, 24, 2) + C(30, 24, 2), fr="")
    ic("st_lig_topo", B=Q(7, 6, 10, 36), R=Q(17, 13, 5, 22) + Q(22, 19, 20, 10))
    ic("st_lig_cant", B=Q(7, 6, 10, 36) + Q(22, 17, 20, 12), R=Z((17, 29), (32, 29), (32, 34), (22, 34), (22, 40), (17, 40)))
    ic("st_lig_dobradica", B=Q(7, 10, 13, 28) + Q(28, 10, 13, 28), R=Q(20, 8, 8, 32) + L((20, 18), (28, 18)) + L((20, 30), (28, 30)))

    # ---------- controles da interface: não têm par em assets/icons ----------
    LUPA = C(21, 21, 13) + "M31 31l11 11"
    ic("arvore_zoom_mais", B=LUPA, R=MAIS(21, 21, 8), fr=C(21, 21, 13))
    ic("arvore_zoom_menos", B=LUPA, R="M15 21h12", fb="")
    # alvo: os quatro riscos apontam o item
    ic("arvore_localizar", B=C(24, 24, 13), R=C(24, 24, 4) + "M24 4v8M24 36v8M4 24h8M36 24h8")
    # cantos do enquadramento em volta de uma árvore
    ic("arvore_enquadrar", B="M6 16V6h10M32 6h10v10M42 32v10H32M16 42H6V32", R="M18 16h12M24 16v16M24 24h7M24 32h7")
    ic("arvore_recolher", B=Q(8, 8, 32, 32), R="M16 24h16")
    # painel volta ao lugar: seta curva sobre o quadro
    ic("painel_restaurar", B=Q(6, 16, 26, 26), R="M42 22V12a6 6 0 0 0-6-6H22" + L((27, 1), (22, 6), (27, 11)))
    ic("barra_mais", B=Q(6, 12, 36, 24), R=C(15, 24, 1.5) + C(24, 24, 1.5) + C(33, 24, 1.5))


desenhos()

# forma livre: nós em ponto sobre a gaiola fina, e a superfície no traço do resultado
ic("forma", b=Q(8, 8, 32, 32), R=C(24, 24, 14), pb=[(8, 8), (40, 8), (40, 40), (8, 40)])
ic("forma_caixa", R=CUBO(), pb=[(24, 6), (40, 14), (40, 32), (24, 40), (8, 32), (8, 14)])
ic("forma_esfera", R=C(24, 24, 18), pb=[(24, 6), (42, 24), (24, 42), (6, 24)])
ic("forma_cilindro", R=E(24, 12, 15, 6) + "M9 12v24a15 6 0 0 0 30 0V12", pb=[(9, 12), (39, 12), (9, 36), (39, 36)])
# anel: dois contornos do tubo e os nós em volta (B399)
ic("forma_anel", R=E(24, 24, 19, 11) + E(24, 24, 9, 4), pb=[(5, 24), (24, 13), (43, 24), (24, 35)])
ic("forma_plano", R=Z((6, 34), (18, 14), (42, 14), (30, 34)), pb=[(6, 34), (18, 14), (42, 14), (30, 34)])
ic("forma_extrudar", B=Q(10, 28, 28, 14), R="M10 28V14h28v14" + S(24, 26, 24, 8))
ic("forma_laco", B=Q(8, 10, 32, 28), R="M24 10v28", pr=[(24, 10), (24, 38)])
ic("forma_aresta", B=Q(8, 10, 32, 28), R=L((8, 10), (40, 38)), pr=[(8, 10), (40, 38)])
ic("forma_borda", b="M8 8h20l12 12v20", R="M8 8h14a18 18 0 0 1 18 18v14")
ic("forma_tangencia", B="M6 36c10-14 26-14 36 0", R=L((8, 25), (40, 25)) + S(24, 25, 24, 7), pr=[(24, 25)])
ic("forma_simetria", b="M24 4v40", R="M20 10c-16 2-16 26 0 28M28 10c16 2 16 26 0 28")
ic("forma_converter", b=Q(6, 12, 18, 24), R=CUBO(32, 12, 10, 5, 12) + "M18 24h4", pb=[(6, 12), (24, 12), (24, 36), (6, 36)])

# furos: corte da peça, porque só o perfil separa os tipos em 24 px
ic("furo_simples", B="M6 10h12M30 10h12M6 38h12M30 38h12M6 10v28M42 10v28", b="M24 4v40", R="M18 10v28M30 10v28", fb=Q(6, 10, 12, 28) + Q(30, 10, 12, 28), fr="")
ic("furo_passante", B="M6 16h12M30 16h12M6 34h12M30 34h12M6 16v18M42 16v18", R="M18 16v18M30 16v18" + S(24, 4, 24, 45, 8), fb=Q(6, 16, 12, 18) + Q(30, 16, 12, 18), fr="")
ic("furo_cego", B="M6 10h10M32 10h10M6 10v32h36V10", R="M16 10v17l8 8 8-8V10", fb="M6 10h10v17l8 8 8-8V10h10v32H6z")
ic("furo_rebaixado", B="M6 10h2M40 10h2M6 10v30h13M42 10v30H29", R="M8 10v16h11v14M40 10v16H29v14", fb="M6 10h2v16h11v14H6zM42 10h-2v16H29v14h13z", fr=Q(8, 10, 32, 16))
ic("furo_escareado", B="M6 10h3M39 10h3M6 10v30h13M42 10v30H29", R="M9 10l10 14v16M39 10L29 24v16", fb="M6 10h3l10 14v16H6zM42 10h-3L29 24v16h13z", fr="M9 10h30L29 24H19z")
ic("furo_contrafurado", B="M6 10h8M34 10h8M6 10v30h13M42 10v30H29", R="M14 10v10l5 16v4M34 10v10l-5 16v4", fb="M6 10h8v10l5 16v4H6zM42 10h-8v10l-5 16v4h13z", fr="M14 10h20v10l-5 16H19l-5-16z")
ic("furo_roscado", B="M6 10h10M32 10h10M6 38h10M32 38h10M6 10v28M42 10v28", R=DENTES(16, 10, 38, 6, 8) + DENTES(32, 10, 38, -6, 8), b="M24 4v40", fb=Q(6, 10, 10, 28) + Q(32, 10, 10, 28), fr="")

SO_INTERFACE = {"st_assistente", "st_lig_base", "st_lig_emenda", "st_lig_topo", "st_lig_cant", "st_lig_dobradica", "atalhos", "sm_aba_perfis", "sm_desdobrar_parcial", "sm_redobrar_parcial", "sm_converter_chapa", "sm_aba_laco", "sm_fecha_canto", "sm_canto_topo", "sm_canto_sobreposto", "sm_canto_sob", "importar_arquivo", "asm_catalogo", "arvore_zoom_mais", "arvore_zoom_menos", "arvore_localizar", "arvore_enquadrar", "arvore_recolher", "painel_restaurar", "barra_mais", "exportar_arquivo", "liberar_revisao", "onde_usado", "comparar", "estado_sem_revisao", "estado_liberada", "estado_editado", "estado_leitura", "estado_conflito", "forma", "forma_caixa", "forma_esfera", "forma_cilindro", "forma_plano", "forma_anel", "forma_extrudar", "forma_laco", "forma_aresta", "forma_borda", "forma_tangencia", "forma_simetria", "forma_converter", "des_cota_inteligente", "curso", "mapa_macro", "perfil_fluxo", "an_conexao", "an_desvio", "an_pente", "sup_regrada", "st_solda", "conversao_lote", "formatos_suportados", "edit_mover_face", "edit_apagar_face", "edit_deslocar_face", "edit_raio_filete"}

SO_INTERFACE |= {"filete_assimetrico"}
SO_INTERFACE |= {"an_inclinacao", "an_isofotas", "an_dfm"}
SO_INTERFACE |= {"pl_regra"}
SO_INTERFACE |= {"pl_boss", "pl_snap", "pl_grelha", "pl_lip", "pl_ranhura"}
SO_INTERFACE |= {"custos", "asm_instrucoes", "asm_chaveta", "asm_calculo", "pmi_captura", "pmi_captura_modelo"}
SO_INTERFACE |= {"asm_conjunto", "asm_fileira", "asm_regras_cor"}
SO_INTERFACE |= {"verificar", "pacote_fabrica"}
SO_INTERFACE |= {"rest_tangente", "rest_largura", "asm_espelhar"}  # B615
SO_INTERFACE |= {"rest_rapida", "rest_sob_pedido", "asm_reusar"}  # B497
SO_INTERFACE |= {"origem"}  # B526
SO_INTERFACE |= {"render"}  # B157

# medir (B509): paquímetro; medida mantida na árvore e medida órfã (referência perdida)
PAQ = Q(6, 8, 36, 7) + L((13, 15), (13, 30), (8, 36), (8, 15)) + Q(26, 6, 10, 11) + L((26, 17), (26, 36), (31, 30), (31, 17))
ic("medir", B=PAQ, R=S2(15, 25, 24, 25, 3.5) + "M16 8v3M20 8v3")
# corte 3D (B611): bloco cortado, com a face do corte hachurada
ic("corte3d", B=Z((8, 22), (8, 36), (28, 42), (28, 28)) + Z((28, 28), (28, 42), (40, 33), (40, 19)), R=Z((8, 22), (20, 13), (40, 19), (28, 28)) + L((16, 21), (23, 16)) + L((23, 23), (30, 18)) + L((29, 25), (35, 20)))
SO_INTERFACE |= {"corte3d"}
ic("medida", B=PAQ, R=Q(18, 30, 24, 12) + "M22 36h16")
ic("medida_orfa", B=PAQ, R=C(35, 35, 8) + "M35 31v5", pr=[(35, 39.5)])
SO_INTERFACE |= {"des_esboco"}
SO_INTERFACE |= {"des_interrompida", "des_corte_local", "des_auxiliar", "des_cota_cadeia", "des_cota_base", "des_cota_ordenada"}
SO_INTERFACE |= {"des_automatico"}
SO_INTERFACE |= {"des_bloco_titulo"}
SO_INTERFACE |= {"pmi_empilhamento"}
SO_INTERFACE |= {"des_inspecao", "des_inspecao_baloes", "des_inspecao_csv", "des_inspecao_xlsx"}
SO_INTERFACE |= {"sm_dobra_conica"}

# B129: o macho com o miolo (o que fica) e a cavidade que se separa por cima dele
ic("molde", B=Z((6, 44), (42, 44), (42, 34), (32, 34), (32, 26), (16, 26), (16, 34), (6, 34)), R=Z((6, 4), (42, 4), (42, 22), (36, 22), (36, 13), (12, 13), (12, 22), (6, 22)))
# B122: o braço no começo e no fim do giro e o arco que ele varre
ic("mec_varrido", B=L((9, 39), (40, 39)) + L((9, 39), (9, 8)) + C(9, 39, 4), R="M40 33A31 31 0 0 0 15 8M31 33A22 22 0 0 0 15 17")
# B674: a base com os dois apoios e as três barras que se movem, com os pinos nas pontas
ic("mec_barras", B=L((12, 38), (38, 38)) + C(8, 38, 3.5) + C(42, 38, 3.5), R=L((9.5, 34.5), (14.5, 22)) + L((18.8, 17), (33, 11.2)) + L((37.5, 13.5), (41.2, 34.3)) + C(16, 18.5, 3.5) + C(36.5, 10, 3.5))
SO_INTERFACE |= {"molde", "mec_varrido", "mec_barras"}

# B506: barra de vistas. A face tracejada é a de trás (ou de baixo) que a vista mostra; vista normal é
# a seta perpendicular ao plano; zoom na seleção é a lupa sobre a peça.
SO_INTERFACE |= {"vista_tras", "vista_esquerda", "vista_base", "vista_normal", "zoom_selecao"}
ic("vista_normal", B=Z((6, 34), (28, 27), (42, 35), (20, 42)), R=S(24, 6, 24, 31) + L((24, 25), (29.5, 23.3), (29.5, 29.3)))
ic("zoom_selecao", B=CUBO(18, 6, 11, 5.5, 11), R=C(30, 30, 8) + L((35.7, 35.7), (43, 43)))

# B520: pincel de aparência. O cabo é a base; as cerdas molhadas são o que o comando leva adiante.
SO_INTERFACE |= {"pincel_aparencia"}
ic("pincel_aparencia", B=Z((33, 5), (43, 15), (36, 22), (26, 12)), R="M27 21C22 20 15 24 14 30c-1 5-4 8-7 9 8 3 15 0 17-6 1-3 3-5 6-8z")

# topo fino (B434): menu em ícone e uma aba por bancada
ic("menu", B=L((10, 14), (38, 14)) + L((10, 34), (38, 34)), R=L((10, 24), (38, 24)))
ic("banc_solidos", B=CUBO_OCULTO(), R=CUBO())
ic("banc_desenho", B=Q(8, 9, 32, 30), R=Q(13, 14, 12, 9) + L((30, 39), (30, 32), (40, 32)))
SO_INTERFACE |= {"menu", "banc_solidos", "banc_superficies", "banc_montagem", "banc_chapa", "banc_estrutural", "banc_desenho"}

# B159: bancada Simulação. A base é a peça engastada; o resultado é o que o comando acrescenta.
ENGASTE = L((8, 12), (8, 36)) + L((8, 16), (4, 20)) + L((8, 24), (4, 28)) + L((8, 32), (4, 36))
VIGA = Q(8, 20, 32, 8)
VIGA_TORTA = "M8 18C20 18 31 21 41 30M8 26C19 26 28 29 37 37M41 30L37 37"
ic("banc_simulacao", B=ENGASTE, R=VIGA_TORTA)
ic("sim_estudo", B=Q(9, 7, 30, 35) + "M22 16h11M22 25h11M22 34h11", R="M12.5 16l2 2 3.5-4M12.5 25l2 2 3.5-4" + C(15, 34, 1.8))
ic("sim_fixar", B=Q(18, 17, 24, 14), R=L((18, 8), (18, 40)) + L((18, 12), (10, 18)) + L((18, 20), (10, 26)) + L((18, 28), (10, 34)) + L((18, 36), (10, 42)))
ic("sim_forca", B=ENGASTE + Q(8, 28, 34, 8), R=S(36, 6, 36, 27, 7))
ic("sim_pressao", B=Q(6, 30, 36, 10), R=S(12, 11, 12, 29) + S(24, 11, 24, 29) + S(36, 11, 36, 29) + L((9, 9), (39, 9)))
ic("sim_peso", B=CUBO(24, 4, 13, 6.5, 12), R=C(24, 22, 2.5) + S(24, 25, 24, 45, 7))
ic("sim_calcular", B=Q(6, 14, 36, 20) + L((15, 14), (15, 34)) + L((24, 14), (24, 34)) + L((33, 14), (33, 34)) + L((6, 24), (42, 24)), R=Z((19, 16), (19, 32), (32, 24)))
ic("sim_resultado", B=ENGASTE, R=VIGA_TORTA + L((18, 18.6), (16.5, 26.3)) + L((28, 21), (24.5, 27.8)) + S(43, 8, 43, 24, 5))
SO_INTERFACE |= {"banc_simulacao", "sim_estudo", "sim_fixar", "sim_forca", "sim_pressao", "sim_peso", "sim_calcular", "sim_resultado"}

# B603: escoamento. A base é a peça (ou a grade); o resultado é o caminho do fluido.
ic("esc_estudo", B=C(22, 24, 7), R="M4 11C14 11 14 9 22 9s8 2 14 2h8M4 37c10 0 10 2 18 2s8-2 14-2h8M4 24h7M33 24h9M38.5 20.5L42 24l-3.5 3.5")
ic("esc_calcular", B=Q(6, 10, 36, 28) + L((15, 10), (15, 38)) + L((33, 10), (33, 38)) + L((6, 24), (42, 24)), R=Z((19, 16), (19, 32), (32, 24)) + "M2 17h8M2 31h8M38 17h8M38 31h8")
ic("esc_resultado", B="M4 8C16 8 16 17 24 17S32 8 44 8M4 40C16 40 16 31 24 31s8 9 20 9", R="M4 15C15 15 16 21 24 21s9-6 18-6M4 33c11 0 12-6 20-6s9 6 18 6M4 24h38M38.5 20.5L42 24l-3.5 3.5")
SO_INTERFACE |= {"esc_estudo", "esc_calcular", "esc_resultado"}

# B622: compósitos. A base é o molde (a curva de baixo); o resultado são as camadas assentadas nele.
def CAMADA(y, x0=6, x1=42, sobe=12):
    """Folha curva vista de lado: arco de x0 a x1 com as pontas em y."""
    return f"M{n(x0)} {n(y)}Q{n((x0 + x1) / 2)} {n(y - sobe)} {n(x1)} {n(y)}"


FOLHA_LAM = Z((24, 5), (44, 15), (24, 25), (4, 15))
ic("banc_compositos", B=Z((24, 23), (44, 33), (24, 43), (4, 33)) + L((4, 24), (24, 34), (44, 24)), R=FOLHA_LAM + L((14, 10), (34, 20)) + L((19, 7.5), (39, 17.5)) + L((9, 12.5), (29, 22.5)))
ic("lam_molde", B=CAMADA(34, sobe=16) + L((6, 34), (6, 42), (42, 42), (42, 34)), R=C(24, 26, 2.5) + S(24, 23, 40, 9, 6) + "M10 14a5 5 0 1 0 0.01 0")
ic("lam_camada", B=CAMADA(42) + CAMADA(34), R=CAMADA(26) + L((24, 4), (24, 14)) + L((19, 9), (29, 9)))
ic("lam_corte", B=L((4, 40), (44, 40)) + L((4, 34), (44, 34)) + L((4, 40), (4, 34)) + L((44, 40), (44, 34)), R=L((4, 28), (12, 28), (17, 16), (31, 16), (36, 28), (44, 28)) + L((14.5, 22), (33.5, 22)) + L((12, 28), (36, 28)))
ic("lam_fibras", B="M6 36Q24 24 42 36V14Q24 2 6 14z", R="M12 32.6V10.6M18 30.6V8.6M24 30V8M30 30.6V8.6M36 32.6V10.6")
ic("lam_livro", B="M30 6H12a2 2 0 0 0-2 2V40a2 2 0 0 0 2 2H36a2 2 0 0 0 2-2V14z" + L((30, 6), (30, 14), (38, 14)), R=Z((24, 18), (33, 22.5), (24, 27), (15, 22.5)) + L((15, 28), (24, 32.5), (33, 28)) + L((15, 33.5), (24, 38), (33, 33.5)))
ic("lam_solido", B=CAMADA(40), R=CAMADA(28) + L((6, 28), (6, 40)) + L((42, 28), (42, 40)) + S(24, 18, 24, 6, 5))
SO_INTERFACE |= {"banc_compositos", "lam_molde", "lam_camada", "lam_corte", "lam_fibras", "lam_livro", "lam_solido"}

# B152: ergonomia. O boneco é o mesmo em toda a família: cabeça, tronco, pernas e um braço.
def BONECO(x=24, braco=True):
    """Pessoa de lado, de pé, com a linha do tronco em x."""
    return C(x, 9, 4.5) + L((x, 14), (x, 28)) + L((x - 6, 43), (x, 28), (x + 6, 43)) + (L((x, 18), (x + 7, 26)) if braco else "")


ic("banc_ergonomia", B=L((28, 26), (44, 26)) + L((40, 26), (40, 43)), R=BONECO(15, False) + L((15, 18), (28, 22)))
ic("erg_manequim", B=L((6, 43), (42, 43)), R=C(24, 9, 4.5) + L((24, 14), (24, 27)) + L((18, 41), (24, 27), (30, 41)) + L((14, 25), (24, 17), (34, 25)))
ic("erg_postura", B=C(16, 9, 4.5) + L((16, 14), (16, 28)) + L((10, 43), (16, 28), (22, 43)), R=L((16, 28), (30, 17)) + C(35, 13, 4.5) + "M22 9a16 16 0 0 1 6 1", pr=[(16, 28)])
ic("erg_alcance", B=BONECO(12, False), R=L((12, 18), (30, 18)) + C(35, 18, 5) + "M24 5a22 22 0 0 1 5 7M29 24a22 22 0 0 1-5 7", pr=[(35, 18)])
ic("erg_conforto", B=BONECO(16), R=Q(30, 6, 12, 10) + Q(30, 19, 12, 10) + Q(30, 32, 12, 10))
ic("erg_avaliar", B=BONECO(13), R=Q(26, 7, 17, 34) + "M30 15l2 2 3.5-4M30 25l2 2 3.5-4M30 35l2 2 3.5-4")
ic("erg_animar", B=C(9, 11, 3.5) + L((9, 15), (9, 25)) + L((5, 34), (9, 25), (13, 34)) + L((4, 43), (44, 43)), R=C(23, 11, 3.5) + L((23, 15), (21, 25)) + L((15, 34), (21, 25), (28, 34)) + Z((34, 14), (34, 32), (45, 23)))
ic("erg_relatorio", B="M30 6H12a2 2 0 0 0-2 2V40a2 2 0 0 0 2 2H36a2 2 0 0 0 2-2V14z" + L((30, 6), (30, 14), (38, 14)), R=C(18, 18, 3) + L((18, 21), (18, 28)) + L((14, 36), (18, 28), (22, 36)) + L((27, 22), (33, 22)) + L((27, 29), (33, 29)) + L((27, 36), (33, 36)))
SO_INTERFACE |= {"banc_ergonomia", "erg_manequim", "erg_postura", "erg_alcance", "erg_conforto", "erg_avaliar", "erg_animar", "erg_relatorio"}

# B182: cena de apresentação: a peça sobre o chão (o que existia) e a luz que a cena acrescenta
ic("cena", B=CUBO(18, 14, 12, 6, 12) + E(18, 40, 15, 4), R=C(38, 11, 4) + "M38 2v2M38 18v2M29 11h2M45 11h2M32 5l1.5 1.5M42.5 15.5L44 17M32 17l1.5-1.5M42.5 6.5L44 5")
SO_INTERFACE |= {"cena"}

# ---------- usinagem (B308): a fresa é sempre o traço de resultado, o bloco é a base ----------
def FRESA(x, y, w=9, corte=13, cabo=8):
    """Fresa de topo com a ponta em (x, y): corte com duas hélices e cabo mais fino."""
    m = w / 2
    return (Z((x - m, y - corte), (x + m, y - corte), (x + m, y), (x - m, y))
            + L((x - m, y - corte * 0.35), (x + m, y - corte * 0.85)) + L((x - m + w * 0.2, y), (x + m, y - corte * 0.4))
            + L((x - m * 0.55, y - corte), (x - m * 0.55, y - corte - cabo)) + L((x + m * 0.55, y - corte), (x + m * 0.55, y - corte - cabo)))


SO_INTERFACE |= {"banc_cam", "cam_preparo", "cam_facear", "cam_contorno", "cam_bolsao", "cam_furar", "cam_corte2d", "cam_superficie", "cam_tornear", "cam_simular", "cam_gcode"}
ic("banc_cam", B=L((6, 24), (6, 41), (42, 41), (42, 24), (30, 24), (30, 33), (18, 33), (18, 24), (6, 24)) + "z", R=FRESA(24, 29, 9, 13, 9))
ic("cam_preparo", B=CUBO(26, 17, 9, 4.5, 9), b=Z((26, 5), (42, 13), (42, 31), (26, 39), (10, 31), (10, 13)), R=S(10, 40, 10, 26, 5) + S(10, 40, 23, 40, 5), pr=[(10, 40)])
ic("cam_facear", B=L((6, 30), (6, 42), (42, 42), (42, 24), (30, 24)), R=Z((8, 18), (28, 18), (28, 29), (8, 29)) + L((14, 18), (14, 8)) + L((22, 18), (22, 8)) + L((13, 29), (16, 24)) + L((21, 29), (24, 24)) + S(32, 12, 42, 12, 5))
ic("cam_contorno", B=Q(15, 15, 18, 18), R="M24 7H36a5 5 0 0 1 5 5V36a5 5 0 0 1-5 5H12a5 5 0 0 1-5-5V12a5 5 0 0 1 5-5" + ponta(18, 7, 0, 5) + "M12 7h6")
ic("cam_bolsao", B="M10 6H38a4 4 0 0 1 4 4V38a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4V10a4 4 0 0 1 4-4z", R=L((24, 24), (30, 24), (30, 30), (18, 30), (18, 18), (36, 18), (36, 36), (12, 36), (12, 12), (32, 12)) + ponta(35, 12, 0, 5), pr=[(24, 24)])
ic("cam_furar", B=L((18, 25), (6, 25), (6, 42), (42, 42), (42, 25), (30, 25)), b=L((18, 25), (18, 42)) + L((30, 25), (30, 42)), R=L((19, 14), (19, 30), (24, 35), (29, 30), (29, 14)) + "z" + L((19, 27), (29, 20)) + L((19, 21), (29, 14)) + L((21.5, 14), (21.5, 6), (26.5, 6), (26.5, 14)))
ic("cam_corte2d", B=Z((24, 23), (43, 32), (24, 41), (5, 32)), R=Z((18, 5), (30, 5), (30, 11), (26, 17), (22, 17), (18, 11)) + L((24, 20), (24, 31)) + L((24, 31), (14, 32), (24, 36.5)), pr=[(24, 31)])
# B588: a superfície curva e a ponta esférica sobre ela, com as faixas paralelas
ic("cam_superficie", B="M4 42V34Q24 14 44 34V42z", R=L((18, 6), (18, 16)) + "M18 16a6 6 0 0 0 12 0" + L((30, 16), (30, 6)) + "M8 36Q24 21 40 36M13 38Q24 28 35 38")
# B587: a peça girada presa à esquerda, com o degrau que a pastilha deixou
ic("cam_tornear", B=L((5, 10), (12, 10), (12, 38), (5, 38)) + L((12, 14), (25, 14), (25, 19), (42, 19), (42, 29), (25, 29), (25, 34), (12, 34)), b=L((2, 24), (46, 24)), R=Z((31, 32), (41, 35), (38, 45), (28, 42)) + S(26, 40, 17, 40, 5))
ic("cam_simular", B=L((6, 22), (6, 42), (24, 42)) + L((6, 22), (10, 22), (10, 31), (24, 31)), R=FRESA(16, 27, 8, 11, 8) + Z((30, 25), (43, 33.5), (30, 42)))
ic("cam_gcode", B="M30 6H12a2 2 0 0 0-2 2V40a2 2 0 0 0 2 2H36a2 2 0 0 0 2-2V14z" + L((30, 6), (30, 14), (38, 14)), R=arc(21, 24, 6, -45, -360) + "h-5" + L((16, 36), (31, 36)) + L((31, 21), (33, 19), (33, 30)))

# B613 e B578: elipse com os dois eixos, escalar, padrões do sketch, colinear e domínio (o contorno
# escolhido entre os do sketch)
SO_INTERFACE |= {"sk_elipse", "sk_escalar", "sk_padrao_linear", "sk_padrao_circular", "r_colinear", "sk_dominio", "sk_dividir"}
ic("sk_elipse", R=E(24, 24, 18, 11), B=L((24, 24), (42, 24)) + L((24, 24), (24, 13)), pb=[(24, 24), (42, 24), (24, 13)])
ic("sk_escalar", B=Q(8, 26, 14, 14), R=Q(8, 10, 30, 30) + S(25, 23, 34, 14, 4.5), fr="", pb=[(8, 40)])
ic("sk_padrao_linear", B=C(10, 32, 5), R=C(24, 32, 5) + C(38, 32, 5) + S(10, 16, 40, 16, 4.5))
ic("sk_padrao_circular", B=C(24, 9, 4.5), R="".join(C(*pol(24, 24, 15, a), 4.5) for a in (-18, 54, 126, 198)), pb=[(24, 24)])
ic("r_colinear", b=L((18, 30), (30, 18)), B=L((6, 42), (18, 30)), R=L((30, 18), (42, 6)), pb=[(18, 30)], pr=[(30, 18)])
ic("sk_dominio", b=Q(6, 8, 36, 32), B=C(33, 24, 5), R=Q(11, 15, 13, 18))
ic("sk_dividir", b="M24 7v34", B=L((6, 34), (18, 27)), R=L((30, 21), (42, 14)), pb=[(18, 27)], pr=[(30, 21)])


# ---------- famílias com o acabamento novo ----------
# Os desenhos de peça (vista isométrica, com linhas ocultas) ficam em scripts/icones2.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from icones2 import familias  # noqa: E402

familias.desenhar(ic, sys.modules[__name__])
SO_INTERFACE |= {"impressao_mesa", "malha_booleana", "malha_decimar", "malha_reparar", "malha_solido", "solido_malha", "st_escada", "st_tubulacao"}
SO_INTERFACE |= {"reversa"}
# B158: os pontos medidos de um lado e o cilindro exato que sai deles do outro
ic("reversa", B=S(13, 41, 24, 41, 4.5), pb=[(5, 13), (12, 8), (19, 12), (7, 21), (15, 19), (5, 30), (13, 29), (18, 25)], R=E(34, 12, 9, 4) + L((25, 12), (25, 35)) + L((43, 12), (43, 35)) + "M25 35a9 4 0 0 0 18 0")
SO_INTERFACE |= {"padrao_curva", "curva_combinada", "edit_substituir_face"}  # leva 3 de modelagem
SO_INTERFACE |= {"comparar_versoes", "qualidade_modelo", "pmi_arco", "pmi_base", "pmi_cadeia", "pmi_feature", "pmi_ordenada"}


# ---------- saída ----------

# o contorno da peça fica todo dentro do preenchimento do resultado: vai por cima dele
BASE_POR_CIMA = {
    "bool_unir", "des_planificada", "hib_preencher", "op_unir", "plano_3pontos",
    "plano_curva", "prim_caixa", "prim_cilindro", "prim_cone", "prim_cunha", "prim_prisma",
    "prim_toro", "sel_caixa_janela", "sk_circulo", "sk_poligono", "sk_rasgo", "sup_cilindro",
    "sup_extrudada", "sup_multisecoes", "sup_preenchida", "sup_varredura", "sup_varredura_av",
}

# aqui até o traço do resultado passa pelo contorno: a base fecha o desenho
BASE_NO_FIM = {"hib_malha", "hib_preencher", "sup_preenchida", "sup_varredura_av"}

def svg(nome):
    B, R, b, r, pb, pr, fb, fr = I[nome]
    partes = []

    def cheio(cor, opacidade, d):
        if d:
            partes.append(f'<path fill="{cor}" fill-opacity="{opacidade}" d="{d}"/>')

    def traco(cor, largura, d, extra=""):
        if d:
            partes.append(f'<path stroke="{cor}" stroke-width="{largura}"{extra} d="{d}"/>')

    tra = f' stroke-dasharray="{TRACEJADO}"'
    cheio("BASE", CHEIO_BASE, fb)
    def contorno_da_peca():
        traco("BASE", TRACO_BASE, B)
        traco("BASE", TRACO_BASE, b, tra)

    if nome not in BASE_POR_CIMA | BASE_NO_FIM:
        contorno_da_peca()
    traco("BASE", PONTO, "".join(f"M{n(x)} {n(y)}h.01" for x, y in pb))
    cheio("RES", CHEIO_RES, fr)
    if nome in BASE_POR_CIMA:
        contorno_da_peca()
    traco("RES", TRACO_RES, R)
    traco("RES", TRACO_RES, r, tra)
    traco("RES", PONTO, "".join(f"M{n(x)} {n(y)}h.01" for x, y in pr))
    if nome in BASE_NO_FIM:
        contorno_da_peca()
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" width="48" height="48" fill="none" '
            f'stroke-linecap="round" stroke-linejoin="round">{"".join(partes)}</svg>\n')


def valida(nome, texto):
    ET.fromstring(texto)
    falta = [m for m in ("BASE", "RES") if f'stroke="{m}"' not in texto]
    if falta:
        raise SystemExit(f"{nome}: falta o marcador {falta}")
    if "#" in texto:
        raise SystemExit(f"{nome}: cor fixa")


GRUPOS = [
    ("Furos", r"furo|asm_furo|sm_furo"),
    ("Chanfros e filetes", r"chanfro|filete|arestas|prop_|sk_filete|sk_chanfro|canto"),
    ("Extensão", r"ext_"),
    ("Sólidos", r"extrusao|recorte|revolucao|ranhura|nervura|rasgo|reforco|multisecoes|casca|saida|espessura|escala|espelho|extrair|rosca|padrao|bool_|op_(adicionar|remover|intersecao|unir)|prim_|xf_"),
    ("Sketch", r"sketch|sk_|r_|cota_"),
    ("Planos, linhas e pontos", r"plano|linha_|ponto_"),
    ("Curvas", r"circulo|conica|espiral|helice|polilinha|spline|spine|curva_|wf_|cont_|conexao"),
    ("Superfícies", r"sup_|sweep_|op_|hib_"),
    ("Montagem", r"asm_|mec_|rest_|junta_|coletor|exibicao"),
    ("Chapa", r"sm_"),
    ("Estrutural", r"st_"),
    ("Desenho e PMI", r"des_|pmi_"),
    ("Exibição e arquivo", r""),
]

# Fundo, base e resultado de dois temas de theme.rs: Prancheta Fria (o padrão) e Prancheta Noturna.
# Só a prancha usa estas cores; no programa quem manda é theme::icon_colors.
CORES = {"claro": ("#e5ebee", "#16242e", "#0b6f8e"), "escuro": ("#23272b", "#e4e3dc", "#f08a5d")}


def prancha(nomes, faltam):
    simbolos, secoes, usados = [], [], set()
    for nome in nomes:
        if nome in I:
            corpo = re.sub(r"^<svg[^>]*>|</svg>\s*$", "", svg(nome))
            corpo = corpo.replace('stroke="BASE"', 'class="b"').replace('stroke="RES"', 'class="r"')
            corpo = corpo.replace('fill="BASE"', 'class="fb"').replace('fill="RES"', 'class="fr"')
            simbolos.append(f'<symbol id="{nome}" viewBox="0 0 48 48">{corpo}</symbol>')
    for titulo, padrao in GRUPOS:
        lista = [x for x in nomes if x in I and x not in usados and re.match(padrao, x)]
        usados.update(lista)
        celulas = []
        for nome in lista:
            uso = f'<use href="#{nome}"/>'
            lados = "".join(
                f'<div class="{t}"><svg width="48" height="48">{uso}</svg><svg width="24" height="24">{uso}</svg></div>'
                for t in CORES)
            celulas.append(f'<figure>{lados}<figcaption>{nome}</figcaption></figure>')
        secoes.append(f'<h2>{titulo} <small>{len(lista)}</small></h2><section>{"".join(celulas)}</section>')
    temas = "".join(f".{t}{{background:{c[0]};--b:{c[1]};--r:{c[2]}}}" for t, c in CORES.items())
    sem = ", ".join(faltam) if faltam else "nenhum"
    html = f"""<!doctype html>
<html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Prancha de ícones</title>
<style>
:root{{color-scheme:light}}
body{{margin:0;padding:24px 16px 48px;background:#eceef1;color:#1f2329;font:14px/1.45 system-ui,sans-serif}}
main{{max-width:1320px;margin:auto}}
h1{{font-size:22px;margin:0 0 4px}} h2{{font-size:16px;margin:28px 0 10px}} small{{color:#6b7380;font-weight:400}}
p{{margin:0 0 8px;max-width:72ch}}
section{{display:grid;grid-template-columns:repeat(auto-fill,minmax(196px,1fr));gap:8px}}
figure{{margin:0;display:grid;grid-template-columns:1fr 1fr;border-radius:6px;overflow:hidden;background:#fff}}
figure>div{{display:flex;align-items:center;justify-content:center;gap:8px;padding:10px 4px}}
figcaption{{grid-column:1/3;padding:3px 8px;font-size:11.5px;color:#4a5260;overflow-wrap:anywhere}}
.b,.r{{fill:none;stroke-linecap:round;stroke-linejoin:round}} .b{{stroke:var(--b)}} .r{{stroke:var(--r)}} .fb{{fill:var(--b)}} .fr{{fill:var(--r)}}
{temas}
</style></head><body><main>
<h1>Prancha de ícones</h1>
<p>{len(I)} ícones novos (B258, B315). Cada quadro mostra um tema claro à esquerda (Prancheta Fria) e um escuro à direita (Prancheta Noturna), em 48 e 24 px.
O traço fino na cor do texto é o que já existia; o traço mais grosso na cor de destaque é o que o comando faz.</p>
<p>Sem desenho novo, caindo no ícone antigo: {sem}.</p>
<svg width="0" height="0" style="position:absolute" fill="none" stroke-linecap="round" stroke-linejoin="round"><defs>{"".join(simbolos)}</defs></svg>
{"".join(secoes)}
</main></body></html>
"""
    with open(PRANCHA, "w", encoding="utf-8", newline="\n") as f:
        f.write(html)


def main():
    nomes = sorted(a[:-4] for a in os.listdir(ANTIGOS) if a.endswith(".svg"))
    os.makedirs(SAIDA, exist_ok=True)
    sobras = sorted(set(I) - set(nomes) - SO_INTERFACE)
    if sobras:
        raise SystemExit(f"desenho sem nome em assets/icons: {sobras}")
    for nome in sorted(I):
        texto = svg(nome)
        valida(nome, texto)
        with open(os.path.join(SAIDA, nome + ".svg"), "w", encoding="utf-8", newline="\n") as f:
            f.write(texto)
    faltam = [x for x in nomes if x not in I]
    prancha(nomes, faltam)
    print(f"{len(I)} ícones em assets/icons2; prancha em docs/benchmark/detalhe/icones.html")
    print(f"sem desenho ({len(faltam)}): {', '.join(faltam) or 'nenhum'}")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
