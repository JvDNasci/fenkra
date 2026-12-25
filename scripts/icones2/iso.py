"""Cena isométrica 2:1 com linhas ocultas, para os ícones de peça.

As peças são montadas em 3D (prismas, lofts, folhas) e projetadas em tx = x - y,
ty = (x + y) / 2 - z. O olhar segue (1, 1, 1): x desce para a direita, y desce para a esquerda e
z sobe. Vê-se o topo, a face +x (direita) e a face +y (esquerda). Só se desenham as arestas vivas e
as silhuetas, recortadas pelo que estiver na frente; o preenchimento é a união das faces visíveis.
"""
import math

OLHO = (1.0, 1.0, 1.0)
VIVA = math.cos(math.radians(32))


def soma(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def menos(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def vezes(a, k):
    return (a[0] * k, a[1] * k, a[2] * k)


def ponto(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def normal(laco):
    """Normal de Newell, unitária."""
    x = y = z = 0.0
    for i, p in enumerate(laco):
        q = laco[(i + 1) % len(laco)]
        x += (p[1] - q[1]) * (p[2] + q[2])
        y += (p[2] - q[2]) * (p[0] + q[0])
        z += (p[0] - q[0]) * (p[1] + q[1])
    m = math.sqrt(x * x + y * y + z * z)
    return (x / m, y / m, z / m) if m > 1e-9 else None


def proj(p):
    return (p[0] - p[1], (p[0] + p[1]) / 2 - p[2])


def area2(laco):
    return sum(p[0] * q[1] - q[0] * p[1] for p, q in zip(laco, laco[1:] + laco[:1])) / 2


def dentro(p, lacos):
    """Par-ímpar em 2D; furos entram como laços a mais."""
    x, y = p
    d = False
    for laco in lacos:
        for (x1, y1), (x2, y2) in zip(laco, laco[1:] + laco[:1]):
            if (y1 > y) != (y2 > y) and x < x1 + (y - y1) * (x2 - x1) / (y2 - y1):
                d = not d
    return d


# ---------- perfis 2D ----------

def ret(u0, v0, u1, v1):
    return [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]


def arco(cu, cv, r, a0, a1, passos=None):
    """Pontos de um arco, graus no plano (u, v), de a0 a a1."""
    passos = passos or max(2, int(abs(a1 - a0) / 7.5))
    return [(cu + r * math.cos(math.radians(a0 + (a1 - a0) * i / passos)),
             cv + r * math.sin(math.radians(a0 + (a1 - a0) * i / passos))) for i in range(passos + 1)]


def circulo(cu, cv, r, passos=48):
    return arco(cu, cv, r, 0, 360, passos)[:-1]


def no_eixo(eixo, u, v, a):
    """Ponto 3D de (u, v) num prisma ao longo de `eixo`; (u, v, eixo) é sempre destro."""
    if eixo == "z":
        return (u, v, a)
    if eixo == "x":
        return (a, u, v)
    return (v, a, u)


class Cena:
    def __init__(self):
        self.faces = []   # (laços 3D, papel, dupla, preenche)
        self.linhas = []  # (pontos 3D, papel, tracejada, recortada)
        self.setas = []   # (ponta 3D, vindo de 3D, papel)
        self.pontos = []  # (p 3D, papel)
        self.papel_aresta = None  # função (a, b) -> "B", "R" ou None, para o perfil não virar ação

    # ---------- sólidos ----------
    def face(self, laco, papel="B", furos=(), dupla=False, preenche=True):
        self.faces.append(([list(laco)] + [list(f) for f in furos], papel, dupla, preenche))

    def prisma(self, perfil, a0, a1, papel="B", eixo="z", furos=(), tampas=(True, True)):
        """Perfil 2D (u, v) esticado de a0 a a1 no eixo."""
        def ccw(p, sinal):
            return p if area2(p) * sinal > 0 else p[::-1]

        lacos = [ccw(list(perfil), 1)] + [ccw(list(f), -1) for f in furos]
        for laco in lacos:
            for (u0, v0), (u1, v1) in zip(laco, laco[1:] + laco[:1]):
                self.face([no_eixo(eixo, u0, v0, a0), no_eixo(eixo, u1, v1, a0),
                           no_eixo(eixo, u1, v1, a1), no_eixo(eixo, u0, v0, a1)], papel)
        for a, liga, inv in ((a0, tampas[0], True), (a1, tampas[1], False)):
            if liga:
                ls = [[no_eixo(eixo, u, v, a) for u, v in laco] for laco in lacos]
                if inv:
                    ls = [laco[::-1] for laco in ls]
                self.face(ls[0], papel, ls[1:])

    def caixa(self, x0, y0, z0, x1, y1, z1, papel="B"):
        self.prisma(ret(x0, y0, x1, y1), z0, z1, papel)

    def cilindro(self, cx, cy, r, a0, a1, papel="B", eixo="z", tampas=(True, True), furo=0):
        self.prisma(circulo(cx, cy, r), a0, a1, papel, eixo, [circulo(cx, cy, furo)] if furo else (), tampas)

    def loft(self, aneis, papel="B", tampas=(False, False), dupla=False, aberto=False):
        """Liga anéis de mesmo número de pontos. `papel` pode ser uma função do índice do trecho."""
        for k, (a, b) in enumerate(zip(aneis, aneis[1:])):
            pp = papel(k) if callable(papel) else papel
            m = len(a) - (1 if aberto else 0)
            for i in range(m):
                j = (i + 1) % len(a)
                q = []
                for p in (a[i], a[j], b[j], b[i]):
                    if not q or max(abs(c) for c in menos(p, q[-1])) > 1e-6:
                        q.append(p)
                if len(q) > 2 and max(abs(c) for c in menos(q[0], q[-1])) < 1e-6:
                    q.pop()
                if len(q) > 2:
                    self.face(q, pp, dupla=dupla)
        ultimo = papel(len(aneis) - 2) if callable(papel) else papel
        primeiro = papel(0) if callable(papel) else papel
        if tampas[0]:
            self.face(aneis[0][::-1], primeiro)
        if tampas[1]:
            self.face(aneis[-1], ultimo)

    def revolucao(self, perfil, cx=0.0, cy=0.0, papel="B", graus=360, a0=0, passos=48):
        """Perfil (raio, z) girado em torno da vertical por (cx, cy)."""
        n = max(3, int(passos * graus / 360))
        aneis = []
        for r, z in perfil:
            aneis.append([(cx + r * math.cos(math.radians(a0 + graus * i / n)),
                           cy + r * math.sin(math.radians(a0 + graus * i / n)), z) for i in range(n + 1)])
        if graus == 360:
            aneis = [a[:-1] for a in aneis]
        self.loft(aneis, papel, aberto=graus != 360)

    def folha(self, grade, papel="B", preenche=True):
        """Superfície sem espessura: grade de pontos, linhas por colunas. Vista dos dois lados."""
        for a, b in zip(grade, grade[1:]):
            for i in range(len(a) - 1):
                self.faces.append(([[a[i], a[i + 1], b[i + 1], b[i]]], papel, True, preenche))

    # ---------- traços ----------
    def linha(self, pts, papel="R", trac=False, recorta=False):
        self.linhas.append((list(pts), papel, trac, recorta))

    def seta(self, de, ate, papel="R", trac=False, dupla=False):
        self.linha([de, ate], papel, trac)
        self.setas.append((ate, de, papel))
        if dupla:
            self.setas.append((de, ate, papel))

    def ponta(self, ate, de, papel="R"):
        self.setas.append((ate, de, papel))

    def no(self, p, papel="R"):
        self.pontos.append((p, papel))

    # ---------- saída ----------
    def render(self, quadro=(), area=(6, 6, 42, 42), ocultas=None):
        faces = []
        for lacos, papel, dupla, preenche in self.faces:
            nv = normal(lacos[0])
            if nv is None:
                continue
            frente = ponto(nv, OLHO) > 1e-6
            faces.append((lacos, nv, papel, dupla, preenche, frente, [[proj(p) for p in l] for l in lacos]))

        # caixa do que é desenhado, para enquadrar
        todos = [proj(p) for f in faces for l in f[0] for p in l]
        todos += [proj(p) for l in self.linhas for p in l[0]] + [proj(p) for p in quadro]
        todos += [proj(p) for p, _ in self.pontos]
        xs, ys = [p[0] for p in todos], [p[1] for p in todos]
        x0, y0, x1, y1 = area
        k = min((x1 - x0) / max(max(xs) - min(xs), 1e-6), (y1 - y0) / max(max(ys) - min(ys), 1e-6))
        ox = (x0 + x1) / 2 - k * (max(xs) + min(xs)) / 2
        oy = (y0 + y1) / 2 - k * (max(ys) + min(ys)) / 2

        def tela(p):
            q = proj(p)
            return (ox + k * q[0], oy + k * q[1])

        opacas = []
        for lacos, nv, papel, dupla, preenche, frente, l2 in faces:
            if frente or dupla:
                bx = [p[0] for p in l2[0]]
                by = [p[1] for p in l2[0]]
                opacas.append((lacos[0][0], nv, ponto(nv, OLHO), l2, (min(bx), max(bx), min(by), max(by))))

        folga = 0.6 / k

        def escondido(p):
            q = proj(p)
            for q0, nv, nd, l2, (x0, x1, y0, y1) in opacas:
                if not (x0 <= q[0] <= x1 and y0 <= q[1] <= y1) or abs(nd) < 1e-3:
                    continue
                s = ponto(nv, menos(q0, p)) / nd
                if s > folga and dentro(q, l2):
                    return True
            return False

        # arestas com as faces vizinhas
        def chave(p):
            return (round(p[0], 3), round(p[1], 3), round(p[2], 3))

        arestas = {}
        for i, f in enumerate(faces):
            for laco in f[0]:
                for p, q in zip(laco, laco[1:] + laco[:1]):
                    a, b = chave(p), chave(q)
                    if a != b:
                        arestas.setdefault((min(a, b), max(a, b)), []).append(i)

        visiveis = {}  # (papel, tracejada) -> segmentos de tela

        def traca(a, b, papel, trac, recorta):
            ta, tb = tela(a), tela(b)
            if not recorta:
                visiveis.setdefault((papel, trac), []).append((ta, tb))
                return
            n = max(1, int(math.dist(ta, tb) / 0.5))
            est = [escondido(soma(a, vezes(menos(b, a), (i + 0.5) / n))) for i in range(n)]
            i = 0
            while i < n:
                j = i
                while j < n and est[j] == est[i]:
                    j += 1
                p0 = tela(soma(a, vezes(menos(b, a), i / n)))
                p1 = tela(soma(a, vezes(menos(b, a), j / n)))
                if not est[i]:
                    visiveis.setdefault((papel, trac), []).append((p0, p1))
                elif ocultas:
                    visiveis.setdefault((ocultas, True), []).append((p0, p1))
                i = j

        for (a, b), ids in arestas.items():
            vizinhas = [faces[i] for i in ids]
            frentes = [f for f in vizinhas if f[5] or f[3]]
            if not frentes and not ocultas:
                continue
            viva = len(vizinhas) != 2
            if not viva:
                f, g = vizinhas
                cos = ponto(f[1], g[1])
                if f[3] and g[3]:
                    viva = abs(cos) < VIVA or (ponto(f[1], OLHO) > 0) != (ponto(g[1], OLHO) > 0) and cos > 0
                else:
                    viva = cos < VIVA or f[5] != g[5]
            if not viva:
                continue
            papel = "R" if any(f[2] == "R" for f in vizinhas) else "B"
            if self.papel_aresta:
                papel = self.papel_aresta(a, b) or papel
            if not frentes:
                visiveis.setdefault((ocultas, True), []).append((tela(a), tela(b)))
                continue
            traca(a, b, papel, False, True)

        for pts, papel, trac, recorta in self.linhas:
            for a, b in zip(pts, pts[1:]):
                traca(a, b, papel, trac, recorta)

        def f1(v):
            s = f"{v:.1f}".rstrip("0").rstrip(".")
            return "0" if s in ("-0", "") else s

        def xy(p):
            return f"{f1(p[0])} {f1(p[1])}"

        def emenda(segs):
            """Junta segmentos que se continuam, para o SVG ficar curto e o tracejado correr."""
            vistos, limpos = set(), []
            for a, b in segs:
                a, b = (round(a[0], 1), round(a[1], 1)), (round(b[0], 1), round(b[1], 1))
                if a != b and (a, b) not in vistos:
                    vistos.update({(a, b), (b, a)})
                    limpos.append((a, b))
            viz = {}
            for i, (a, b) in enumerate(limpos):
                viz.setdefault(a, []).append(i)
                viz.setdefault(b, []).append(i)
            usado = [False] * len(limpos)
            caminhos = []
            ordem = sorted(range(len(limpos)), key=lambda i: min(len(viz[limpos[i][0]]), len(viz[limpos[i][1]])))
            for i in ordem:
                if usado[i]:
                    continue
                usado[i] = True
                c = list(limpos[i])
                for _ in range(2):
                    while True:
                        fim = c[-1]
                        j = next((j for j in viz[fim] if not usado[j]), None)
                        if j is None:
                            break
                        usado[j] = True
                        a, b = limpos[j]
                        c.append(b if a == fim else a)
                    c.reverse()
                # tira os pontos do meio de trechos retos
                r = [c[0]]
                for p, q in zip(c[1:], c[2:]):
                    u = (p[0] - r[-1][0], p[1] - r[-1][1])
                    v = (q[0] - p[0], q[1] - p[1])
                    if abs(u[0] * v[1] - u[1] * v[0]) > 0.02 * math.hypot(*u) * math.hypot(*v) or u[0] * v[0] + u[1] * v[1] < 0:
                        r.append(p)
                r.append(c[-1])
                fecha = len(r) > 2 and r[0] == r[-1]
                if fecha:
                    r.pop()
                caminhos.append("M" + "L".join(xy(p) for p in r) + ("z" if fecha else ""))
            return "".join(caminhos)

        out = {"pt": tela, "B": "", "R": "", "b": "", "r": "", "fb": "", "fr": "", "pb": [], "pr": []}
        for (papel, trac), segs in visiveis.items():
            out[papel.lower() if trac else papel] += emenda(segs)

        for ate, de, papel in self.setas:
            a, b = tela(ate), tela(de)
            ang = math.atan2(a[1] - b[1], a[0] - b[0])
            h = 4.8
            p = [(a[0] + h * math.cos(ang + d), a[1] + h * math.sin(ang + d)) for d in (math.radians(148), math.radians(-148))]
            out[papel] += "M" + "L".join(xy(q) for q in (p[0], a, p[1]))

        for p, papel in self.pontos:
            out["p" + papel.lower()].append(tela(p))

        # preenchimento: faces voltadas para quem vê e não tapadas
        partes = {"B": [], "R": []}
        for lacos, nv, papel, dupla, preenche, frente, l2 in faces:
            if not preenche or not (frente or dupla):
                continue
            laco = lacos[0]
            c = vezes((sum(p[0] for p in laco), sum(p[1] for p in laco), sum(p[2] for p in laco)), 1 / len(laco))
            amostras = [soma(c, vezes(menos(p, c), 0.7)) for p in laco[:: max(1, len(laco) // 4)]] + [c]
            amostras = [a for a in amostras if dentro(proj(a), l2)] or [c]
            if all(escondido(a) for a in amostras):
                continue
            d = ""
            sinal = 1 if area2([proj(p) for p in laco]) > 0 else -1
            for i, l in enumerate(lacos):
                t = [tela(p) for p in l]
                quer = 1 if i == 0 else -1
                if (1 if area2(t) > 0 else -1) != quer:
                    t = t[::-1]
                d += "M" + "L".join(xy(q) for q in t) + "z"
            if sinal:
                partes[papel].append(d)
        out["fb"] = "".join(partes["B"])
        out["fr"] = "".join(partes["R"])
        return out
