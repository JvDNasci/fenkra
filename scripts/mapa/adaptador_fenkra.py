# SPDX-License-Identifier: LGPL-2.1-or-later
"""Adaptador do Fenkra: lê o registro de comandos da barra e segue cada um até o kernel.

O caminho de um comando:

    toolbar::entries  ->  Act / Cmd  ->  App::command (ou o módulo dono)  ->  FeatureKind / RefKind
    (nome e dica)         (ação)         (o que abre)                         (campos, em fenkra-core)
                                                 |
          contrato.rs (entradas), painel (rótulos e dicas), run_feature / geo_eval (motor), cpp (kernel)

Comando ou bancada nova que siga esse caminho entra sozinha: aqui não há lista de comandos.
"""
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from nucleo import Mapa, chave, codigo, dado, nao_encontrado  # noqa: E402
from rust import ProjetoRust, desescapar  # noqa: E402

APP = "crates/fenkra-app/src/"
SOL = "crates/fenkra-solidos/src/"
BARRA, AJUSTES, ORGANIZA = APP + "toolbar.rs", APP + "settings.rs", APP + "organizacao.rs"
ELEMENTOS, GEO_UI, CONTRATO = APP + "elementos.rs", APP + "geo_ui.rs", APP + "contrato.rs"
MOTORES = [(SOL + "lib.rs", "run_feature"), (SOL + "lib.rs", "geo_eval")]
NUCLEO = "fenkra-core"
KERNEL = "crates/fenkra-kernel/src/lib.rs"
# crates onde mora o cálculo; o resto é interface ou ponte
CRATES_MOTOR = {"fenkra-solidos", "fenkra-kernel", "fenkra-montagem", "fenkra-desenho", "fenkra-malha", "fenkra-core", "fenkra-conversor", "fenkra-dxf", "fenkra-pacote", "fenkra-project", "fenkra-tolerancias"}
# arquivos que só listam comandos: citar um comando ali não é abri-lo
SO_LISTAM = {"toolbar", "elementos", "proximo", "preso", "roda", "ajuda_cmd", "ajuda_f1", "organizacao", "checklist_comandos", "checklist_solidos", "curso", "tutoriais", "examples", "mapa_macro", "barras_layout"}
# arquivos grandes demais para "o que o módulo chama" dizer algo sobre um comando só
GRANDES = {"app", "asm_ui", "dwg_ui", "pmi_ui", "editor", "feat_ui", "geo_ui", "sketch_ui", "st_ui", "render"}
# tipos que o comando grava num documento, do mais específico para o mais geral
DOCS = ("MeshOpKind", "MateKind", "DimKind", "NoteKind", "TableKind", "ViewKind", "Kind", "FeatureKind", "RefKind", "PmiKind", "JointKind")
SAIDA_POR_TIPO = {
    "PmiKind": "anotação no modelo 3D (PMI)", "JointKind": "junta na montagem", "MateKind": "restrição na montagem", "DimKind": "cota na folha", "NoteKind": "anotação na folha",
    "TableKind": "tabela na folha", "ViewKind": "vista na folha", "Kind": "restrição no sketch",
}
# instruções mostradas a cada clique, nos comandos que pedem cliques em vez de campos de seleção
AREAS = {
    "dwg": r"fenkra-desenho/|dwg_ui", "des_": r"fenkra-desenho/|dwg_ui", "asm": r"fenkra-montagem/|/asm_", "rest_": r"fenkra-montagem/|/asm_", "pmi": r"/pmi", "sk_": r"sketch", "sketch": r"sketch",
    "st_": r"/st_|estrutural", "sm_": r"chapa", "vista": r"camera|vista|naveg", "malha": r"malha", "an_": r"analise|sup_",
}
# funções que só percorrem ou dão nome ao tipo
SEM_CONTA = {"walk", "label", "nome", "name", "rotulo", "class", "texto", "titulo", "icone"}
INSTRUCOES = ("passos", "shape_hint", "edit_hint", "hint")
def c_do_app(motores):
    return bool(motores) and motores[0].fonte.crate == "fenkra-app"


TIPO_DE_ENTRADA = {
    "Id": "sketch, corpo ou recurso", "CurveRef": "curva", "SurfRef": "superfície", "PlaneRef": "plano", "AxisRef": "eixo", "PointRef": "ponto", "EdgeSel": "aresta",
    "MateRef": "face, aresta ou ponto de uma peça", "JRef": "face, aresta ou ponto de uma peça",
}
# nos documentos de folha e de montagem, `Id` só é uma escolha da pessoa nestes campos
TIPO_DE_ID = {
    "ViewKind": {"parent": "vista mãe"}, "DimKind": {"view": "vista"}, "NoteKind": {"sheet": "folha", "view": "vista"}, "TableKind": {"sheet": "folha"},
    "MateKind": {}, "JointKind": {}, "PmiKind": {}, "Kind": {},
}
SAIDA_REF = {"Plane": "plano de referência", "Point": "ponto de referência", "Surface": "superfície", "Curve": "curva"}
ALGORITMO = re.compile(r"\b((?:BRepAlgoAPI|BRepOffsetAPI|BRepFilletAPI|BRepPrimAPI|BRepBuilderAPI|BRepOffset|ChFi3d|ShapeFix|ShapeUpgrade|GeomFill|GeomAPI|GeomPlate|BOPAlgo|HLRBRep|LocOpe|BRepFeat|BRepFill|GeomConvert)_\w+)")
# método -> comando equivalente na linha de comando, quando a ligação não sai do formato aberto.
# A associação é escrita à mão; o nome é conferido contra a lista COMANDOS do código.
NA_CLI = {
    "restringir": ["rest_coincidencia", "rest_contato", "rest_tangente", "rest_largura", "rest_distancia", "rest_angulo", "rest_paralelo", "rest_perpendicular"],
    "inserir_componente": ["asm_inserir"], "nova_montagem": ["asm_nova"], "bom": ["asm_lista"], "salvar_montagem": ["salvar"], "lista_de_corte": ["st_corte"],
    "inserir_da_biblioteca": ["asm_catalogo", "asm_fixadores"], "definir_chapa": ["sm_parametros"], "definir_parametro": ["parametro"], "criar_plano": ["plano_deslocado"],
    "verificar": ["verificar"], "medir": ["medir"], "exportar": ["salvar_exportar"],
}


class Fenkra:
    def __init__(self, raiz, config):
        self.raiz = raiz
        self.p = ProjetoRust(raiz, config["fontes"])
        self.avisos = []

    # ------------------------------------------------------------ utilidades

    def f(self, rel):
        f = self.p.fonte(rel)
        if f is None:
            raise SystemExit(f"adaptador do Fenkra: não achei {rel}")
        return f

    @staticmethod
    def cod(fonte, pos):
        n = fonte.linha(pos)
        return codigo(fonte.rel, n, fonte.texto_da_linha(n).strip()[:60])

    def constante(self, fonte, nome):
        """Início e fim do valor de uma constante, dentro do colchete ou parêntese."""
        m = re.search(rf"\b(?:const|static)\s+{nome}\s*:[^=]*=\s*&?\s*([\[(])", fonte.masc)
        return (m.end(), fonte.pares.get(m.end() - 1)) if m else None

    # ------------------------------------------------------------ registro da barra

    def registro(self):
        """Todos os comandos da barra, na ordem de `Group::ALL`, sem repetir ícone e nome."""
        b, aj = self.f(BARRA), self.f(AJUSTES)
        fn = b.funcao("entries")
        ini, fim = self.constante(aj, "ALL")
        ordem = re.findall(r"Group::(\w+)", aj.masc[ini:fim])
        bracos = {re.match(r"Group::(\w+)", b.masc[p:]).group(1): (i, j) for p, i, j in b.bracos(r"\bGroup::\w+", fn.ini, fn.fim)}
        itens = {}
        for g in ordem:
            if g not in bracos:
                self.avisos.append(f"{BARRA}: o grupo {g} está em Group::ALL e não achei as entradas dele")
                continue
            i, j = bracos[g]
            achados = list(self._itens(b, i, j, None, self._apelidos(b, i, j)))
            esperado = len(re.findall(r"(?<![\w:])it\(\s*\"", b.texto[i:j]))
            if len(achados) < max(esperado, 1):
                self.avisos.append(f"{BARRA}:{b.linha(i)}: grupo {g}: li {len(achados)} comandos e o código tem {esperado}")
            for it in achados:
                k = (it["icone"], it["nome"])
                if k in itens:
                    itens[k]["grupos"].append(g)
                else:
                    itens[k] = {**it, "grupos": [g]}
        usados = set()
        for it in itens.values():
            id_ = chave(it["icone"])
            if id_ in usados:  # mesmo ícone em dois comandos: o segundo leva o nome junto
                id_ = f"{id_}.{chave(it['nome'])}"
            usados.add(id_)
            it["id"] = "comando:" + id_
        return list(itens.values())

    def _apelidos(self, fonte, ini, fim):
        """`let g = |k: GeoKind| {...}` e `let el = crate::elementos::entrada_do_elemento` do trecho."""
        ap = {}
        for m in re.compile(r"\blet\s+(\w+)\s*=\s*\|([^|]*)\|").finditer(fonte.masc, ini, fim):
            i = m.end()
            j = fonte.ate(i, ";", fim)
            params = [x.split(":")[0].strip() for x in m.group(2).split(",")]
            ap[m.group(1)] = ("fecho", params, i, j)
        for m in re.compile(r"\blet\s+(\w+)\s*=\s*((?:\w+::)+\w+)\s*;").finditer(fonte.masc, ini, fim):
            ap[m.group(1)] = ("nome", m.group(2))
        return ap

    def _itens(self, fonte, ini, fim, familia, ap):
        i = ini
        while i < fim:
            m = re.compile(r"((?:\w+::)*\w+)(!?)\s*([(\[{])").search(fonte.masc, i, fim)
            if not m:
                return
            fecho = next((a[3] for a in ap.values() if a[0] == "fecho" and a[2] <= m.start() < a[3]), None)
            if fecho:  # a definição do atalho não é um comando
                i = fecho
                continue
            abre = m.end() - 1
            fecha = fonte.pares.get(abre, fim)
            nome = m.group(1).split("::")[-1]
            args = fonte.partes(abre + 1, fecha) if m.group(3) == "(" else []
            txt = lambda k: fonte.texto[args[k][0] : args[k][1]].strip()
            if nome in ap and ap[nome][0] == "nome":
                nome = ap[nome][1].split("::")[-1]
            feito = True
            if nome == "Family" and len(args) >= 2:
                yield from self._itens(fonte, args[1][0], fecha, txt(0).strip('"'), ap)
            elif nome == "it" and len(args) == 5:
                yield self._item(fonte, args[0][0], [self._texto(fonte, a) for a in args[:4]], txt(4), familia)
            elif nome == "Item" and m.group(3) == "{":
                campos = {}
                for a, b in fonte.partes(abre + 1, fecha):
                    if ":" in fonte.masc[a:b]:
                        k, v = fonte.texto[a:b].split(":", 1)
                        campos[k.strip()] = v.strip()
                if {"icon", "name", "brief", "advanced", "act"} <= set(campos):
                    lit = [desescapar(campos[k].strip('"')) for k in ("icon", "name", "brief", "advanced")]
                    yield self._item(fonte, abre + 1 + len(fonte.texto[abre + 1 : fecha]) - len(fonte.texto[abre + 1 : fecha].lstrip()), lit, campos["act"], familia)
            elif nome in ap and ap[nome][0] == "fecho" and len(args) == len(ap[nome][1]) and len(args) > 1:
                _, params, a, b = ap[nome]
                corpo = fonte.partes(fonte.masc.index("(", a) + 1, fonte.pares[fonte.masc.index("(", a)])
                acao = fonte.texto[corpo[-1][0] : corpo[-1][1]].strip()
                for k, par in enumerate(params):
                    acao = re.sub(rf"\b{par}\b", txt(k).replace("\\", ""), acao)
                yield self._item(fonte, args[0][0], [self._texto(fonte, x) for x in args[:4]], acao, familia)
            elif nome in ("entrada_do_elemento", "entrada_da_operacao"):
                lit = re.match(r'^"(\w+)"$', txt(0)) if args else None
                yield from self._elemento(nome, lit.group(1) if lit else None)
            elif len(args) == 1 and re.match(r"^(?:\w+::)*[A-Z]\w*::[A-Z]", txt(0)) and self._info(txt(0)):
                yield self._info(txt(0), familia)
            elif m.group(1).startswith("crate::") or (fonte.funcao(nome) and not args and nome not in ap):
                f = self.p.resolver("::".join(m.group(1).split("::")[:-1]), nome, False, fonte.funcao_em(ini) or fonte.funcoes[0])
                assinatura = f.fonte.masc[f.pos : f.ini] if f else ""
                if f and re.search(r"->.*\b(Item|Entry)\b", assinatura):
                    yield from self._itens(f.fonte, f.ini + 1, f.fim, familia, self._apelidos(f.fonte, f.ini, f.fim))
                else:
                    feito = False
            else:
                feito = False
            # chamada tratada: pula inteira; o resto (vec!, One, blocos) é percorrido por dentro
            i = fecha + 1 if feito else abre + 1

    def _texto(self, fonte, a):
        s = fonte.texto[a[0] : a[1]].strip()
        if s.startswith('"'):
            return desescapar(s[1:-1])
        m = re.match(r"^(\w+)\.(\d)$", s)  # campo de uma constante de textos
        if m:
            c = self.constante(fonte, m.group(1))
            if c:
                return fonte.cadeias(*c)[int(m.group(2))][1]
        self.avisos.append(f"{fonte.rel}:{fonte.linha(a[0])}: texto do comando que não sei ler: {s[:40]}")
        return s

    def _item(self, fonte, pos, textos, acao, familia):
        return {"icone": textos[0], "nome": textos[1], "frase": textos[2], "passos": textos[3], "acao": re.sub(r"\s+", " ", acao), "familia": familia, "fonte": fonte, "pos": pos}

    def _info(self, arg, familia=None):
        """Comando descrito por `Enum::info()` (ferramenta de sketch, tipo de geometria)."""
        partes = re.findall(r"([A-Z]\w*)::([A-Z]\w*)", arg)
        enum, var = partes[-1]
        dono = partes[0][0]
        fn = next((f for f in self.p.por_nome.get("info", []) if f.tipo == dono), None)
        if not fn:
            return None
        pad = rf"\b{enum}::{var}\b" if re.search(rf"\b{enum}::{var}\b", fn.fonte.masc[fn.ini : fn.fim]) else rf"(?<![\w:]){var}\b"
        for p, i, j in fn.fonte.bracos(pad, fn.ini, fn.fim):
            textos = [v for _, v in fn.fonte.cadeias(i, j)]
            if len(textos) >= 4:
                curto = "::".join(partes[0]) + (f"({enum}::{var})" if len(partes) > 1 else "")
                acao = f"SkTool({curto})" if dono == "Tool" else f"Cmd(Cmd::Geo({curto}))"
                return self._item(fn.fonte, p, textos[:4], acao, familia)
        return None

    def _elemento(self, qual, ch):
        """Famílias de `elementos.rs`: um botão por elemento, com um comando por tipo."""
        e, g = self.f(ELEMENTOS), self.f(GEO_UI)
        ini, fim = self.constante(e, "ELEMENTOS" if qual == "entrada_do_elemento" else "OPERACOES")
        for a, b in e.partes(ini, fim):
            t = e.texto[a:b]
            k = re.search(r'"(\w+)"', t).group(1)
            if ch and k != ch:
                continue
            if k == "op_extrair":
                yield self._constante_item(e, "EXTRAIR", k)
            lista = re.search(r"geo_ui::([A-Z]+)", t).group(1)
            i, j = self.constante(g, lista)
            for var in re.findall(r"\b([A-Z]\w+)\b", g.masc[i:j]):
                it = self._info(f"GeoKind::{var}", k)
                if it:
                    yield it
                else:
                    self.avisos.append(f"{GEO_UI}: tipo {var} sem textos em info()")
            if k == "el_ponto":
                yield self._constante_item(e, "REPETIR", k)

    def _constante_item(self, fonte, nome, familia):
        m = re.search(rf"const {nome}: Item = Item", fonte.masc)
        return next(self._itens(fonte, m.end() - 4, fonte.pares[fonte.masc.index("{", m.end())] + 1, familia, {}))

    # ------------------------------------------------------------ da ação ao código

    def passos_da_acao(self, it):
        """`Cmd(C::Geo(GeoKind::X))` -> [("Act","Cmd"), ("Cmd","Geo"), ("GeoKind","X")], e os números."""
        fonte = it["fonte"]
        fn = fonte.funcao_em(it["pos"])
        apel = {b: a for a, b in re.findall(r"\buse\s+(?:\w+::)*(\w+)\s+as\s+(\w+)\s*;", fonte.masc[fn.ini : fn.fim] if fn else "")}
        out, num = [], None
        for t in re.findall(r"[\w:.\-]+", it["acao"]):
            t = re.sub(r"^crate::", "", t)
            seg = [s for s in t.split("::") if s]
            if re.match(r"^-?\d", t):
                num = num if num is not None else t.rstrip(".")
            elif len(seg) >= 2:
                out.append((apel.get(seg[-2], seg[-2]), seg[-1]))
            elif seg and seg[0][0].isupper():
                out.append(("Act", seg[0]))
        if out and out[0][0] != "Act":
            out.insert(0, ("Act", "Cmd"))
        return out, num

    def corpos(self, passos, num):
        """Trechos que executam a ação, do mais específico para o mais geral: (nota, fonte, pos, ini, fim, variante)."""
        out = []
        for nivel, (e, v) in enumerate(reversed(passos)):
            if (e, v) in (("Act", "Cmd"), ("Act", "SkTool")):
                continue
            citadas = self.citacoes(e, v, num)
            for f, a, b in citadas:
                if f.crate != "fenkra-app" or f.de_teste or f.modulo in SO_LISTAM or f.modulo.startswith("demo"):
                    continue
                fn = f.funcao_em(a)
                if not fn or fn.teste or fn.nome in ("info", "needs"):
                    continue
                corpo = f.braco(b, fn.fim) or f.bloco_do_if(a)
                if not corpo or (corpo[0] < a):
                    continue
                t = f.masc[corpo[0] : corpo[1]]
                util = len(re.findall(r"\w+\s*\(|::[A-Z]\w+\s*[({]", t)) or int(fn.nome in ("command", "act") and "=" in t)
                if not util:
                    continue
                nota = min(util, 8) + min(util // 10, 4) + (12 if fn.nome in ("command", "act", "acao", "acionar") else 0) + (4 if re.search(r"\b(app|self|st)\b", t) else 0) - 6 * nivel
                out.append((nota, f, a, corpo[0], corpo[1], (e, v)))
            if out and nivel == 0 and max(o[0] for o in out) >= 10 and e not in ("DisplayMode",):
                break
        # braço dentro de braço (`Move | Offset => { ... Offset => ... }`): vale o de dentro, que é só deste comando
        for k, o in enumerate(out):
            fora = [x[0] for x in out if x[1] is o[1] and x[5] == o[5] and x[3] < o[2] and o[4] <= x[4]]
            if fora and o[4] - o[3] > 200 and o[1].braco(o[2], o[4]):
                out[k] = (max(max(fora) + 1, o[0]), *o[1:])
        out.sort(key=lambda o: -o[0])
        return out

    def citacoes(self, e, v, num=None):
        """Onde a variante aparece; o comando do desenho é um número com nome em `dwg_ui::c`."""
        por_numero = {("Cmd", "Dwg"): self._dwg, ("Cmd", "Pmi"): self._pmi}.get((e, v))
        return (por_numero(num) if por_numero and num is not None else None) or self.p.variantes_citadas.get(f"{e}::{v}", [])

    def _pmi(self, num):
        """Comando do detalhamento 3D com bloco próprio em `pmi_ui::command`: `if i == 23 {`."""
        f = self.f(APP + "pmi_ui.rs")
        fn = f.funcao("command")
        return [(f, x.start(), x.end()) for x in re.compile(rf"\bi == {num}\b").finditer(f.masc, fn.ini, fn.fim)]

    def _dwg_nome(self, num):
        f = self.f(APP + "dwg_ui.rs")
        m = re.search(r"\bmod c\s*\{", f.masc)
        return next((n for n, x in re.findall(r"const (\w+): u8 = (\d+);", f.masc[m.start() : f.pares[m.end() - 1]]) if x == num), None)

    def _dwg(self, num):
        """Comando do desenho: o número vira a constante de `dwg_ui::c`, e a constante leva aos braços."""
        nome, out = self._dwg_nome(num), []
        for g in self.p.rust.values():
            if nome and g.rel.startswith(APP + "dwg_ui"):
                out += [(g, x.start(), x.end()) for x in re.finditer(rf"\bc::{nome}\b", g.masc)]
        return out

    def documento(self, passos, corpos, num):
        """Tipos do documento que o comando cria: [(enum, variante)], o mais específico primeiro."""
        if passos[-1][0] == "GeoKind":
            g = self.f(GEO_UI)
            fn = g.funcao("make", "GeoKind")
            # o braço sem condição é o caso comum do comando; o com `if` é a exceção
            for _, i, j in sorted(g.bracos(rf"(?<![\w:]){passos[-1][1]}\b", fn.ini, fn.fim), key=lambda b: bool(re.search(r"\bif\b", g.masc[b[0] : b[1]]))):
                m = re.search(r"\bR::([A-Z]\w*)", g.masc[i:j])
                if m:
                    return [("RefKind", m.group(1))]
            return []
        if ("Cmd", "Pmi") in passos and num is not None:
            f = self.f(APP + "pmi_ui.rs")
            fn = f.funcao("kind_of")
            for _, i, j in f.bracos(rf"(?<![\w.]){num}(?![\w.])", fn.ini, fn.fim):
                return [("PmiKind", re.search(r"PmiKind::(\w+)", f.masc[i:j]).group(1))]
            if self._pmi(num):
                return []  # abre um painel próprio, sem criar anotação aqui
            for _, i, j in f.bracos(r"(?<![\w.])_(?=\s*=>)", fn.ini, fn.fim):  # o resto cai no `_`
                return [("PmiKind", re.search(r"PmiKind::(\w+)", f.masc[i:j]).group(1))]
            return []
        if ("Cmd", "AsmJoint") in passos:
            f = self.f(APP + "asm_cmd.rs")
            fn = f.funcao("tipo_da_junta")
            for _, i, j in f.bracos(rf"(?<![\w.]){num}(?![\w.])", fn.ini, fn.fim):
                return [("JointKind", re.search(r"JointKind::(\w+)", f.masc[i:j]).group(1))]
            return [("JointKind", re.findall(r"JointKind::(\w+)", f.masc[fn.ini : fn.fim])[-1])]
        # braço que só traduz o comando para um tipo: `MateCmd::Contact => MateKind::Contact`
        e, v = passos[-1]
        if e == "Tool" and not v.startswith("Dim"):
            return []  # desenha no sketch: não cria recurso
        votos = defaultdict(int)
        for f, a, b in self.citacoes(e, v, num) if (e, v) not in (("Act", "Cmd"),) else ():
            fn = f.funcao_em(a)
            if f.crate != "fenkra-app" or f.de_teste or not fn or fn.teste or f.modulo in SO_LISTAM:
                continue
            c = f.braco(b, fn.fim) or f.bloco_do_if(a)
            if c and c[1] - c[0] < (1500 if e == "CKind" else 160):  # corpo grande cita tipos por outros motivos
                tipos = {x for x in re.findall(r"\b(\w+)::([A-Z]\w*)", f.masc[c[0] : c[1]]) if x[0] in DOCS or (x[0] == "Kind" and e == "CKind")}
                if len({t for t in tipos if t[0] == "FeatureKind"} or tipos) == 1:
                    votos[next(iter({t for t in tipos if t[0] == "FeatureKind"} or tipos))] += 1
        votos = {t: n for t, n in votos.items() if t[0] not in ("FeatureKind", "RefKind")}
        achados = [max(votos, key=votos.get)] if votos else []
        for _, f, a, i, j, (e, v) in corpos[:6]:
            dentro = [(x.start(), x.group(1), x.group(2)) for x in re.compile(r"\b(\w+Kind)::([A-Z]\w*)\s*[({]").finditer(f.masc, i, j) if x.group(1) in DOCS]
            dentro = [d for d in dentro if not self._e_padrao(f, d[0]) and (d[1] != "DimKind" or j - i < 160)]
            if len({d[1:] for d in dentro if d[1] == "FeatureKind"}) > 1:
                # um braço para vários comandos: fica o que está no ramo deste, ou o que sobra dos outros
                meu, outros = [], set()
                for x in re.compile(rf"\b{e}::([A-Z]\w*)\b").finditer(f.masc, i, j):
                    c = f.braco(x.end(), j) or f.bloco_do_if(x.start())
                    if c and i < c[0] < j and not (c[0] <= x.start()):
                        ds = [d for d in dentro if c[0] <= d[0] < c[1]]
                        if x.group(1) == v:
                            meu += ds
                        else:
                            outros |= {d[1:] for d in ds}
                # sem ramo próprio, vale o de nome parecido: `Cmd::Mirror` cria `FeatureKind::Mirror`
                parecido = [d for d in dentro if len(d[2]) > 4 and (v.startswith(d[2]) or d[2].startswith(v))]
                dentro = meu or parecido or [d for d in dentro if d[1:] not in outros]
            achados += [d[1:] for d in dentro]
        if not achados and corpos:
            achados = self._documento_do_modulo(corpos, passos, num)
        vistos = list(dict.fromkeys(achados))
        vistos = sorted(vistos, key=lambda d: DOCS.index(d[0]))
        return vistos[:1]

    def _documento_do_modulo(self, corpos, passos, num):
        """A ação só chama um módulo próprio (`forma_ui::comecar`): vale o tipo que ele cria, se for um só."""
        _, f, _, i, j, _ = corpos[0]
        chamadas = [c for c, _ in self.p.chamadas(f, i, j) if c.fonte.crate == "fenkra-app" and self.p.vezes(c) < 12]
        trechos = [(c.fonte, c.ini, c.fim) for c in chamadas] + [(c.fonte, fn.ini, fn.fim) for c in chamadas[:3] if c.fonte.modulo not in GRANDES for fn in c.fonte.funcoes if not fn.teste and "demo" not in fn.nome]
        proprio = [(f, fn.ini, fn.fim) for fn in f.funcoes if f.modulo not in GRANDES and not fn.teste]
        nome = passos[-1][1].lower()
        if ("Cmd", "Dwg") in passos and num is not None:
            c = self._dwg(num)
            nome = c[0][0].texto[c[0][1] + 3 : c[0][2]].lower() if c else nome
        tipos, criados, do_modulo = {}, {}, {}
        for g, a, b in trechos + proprio:
            for x in re.compile(r"\b(\w+Kind)::([A-Z]\w*)\s*[({]").finditer(g.masc, a, b):
                if x.group(1) in DOCS and not self._e_padrao(g, x.start()):
                    if (g, a, b) in proprio:  # no arquivo da própria ação só vale o de mesmo nome
                        do_modulo.setdefault((x.group(1), x.group(2)), 0)
                        continue
                    tipos.setdefault((x.group(1), x.group(2)), 0)
                    if re.search(r"\badd_\w+\(\s*(?:\w+::)*$", g.masc[max(0, x.start() - 40) : x.start()]):
                        criados.setdefault((x.group(1), x.group(2)), 0)
        tipos = criados or tipos
        certos = [t for t in {**tipos, **do_modulo} if len(nome) > 3 and t[1].lower() == nome]
        # sketch e extrusão aparecem em qualquer módulo que monta uma peça de amostra
        tipos = {t: 0 for t in tipos if t not in (("FeatureKind", "Sketch"), ("FeatureKind", "Extrude"))}
        recursos = [t for t in tipos if t[0] == "FeatureKind"]
        return certos[:1] or (recursos if len(recursos) == 1 else list(tipos) if len(tipos) == 1 else [])

    @staticmethod
    def _e_padrao(f, pos):
        """O tipo está sendo lido (`if let`, `matches!`, braço), não criado."""
        n = f.linha(pos)
        ini = f.linhas[n - 1]
        antes = f.masc[ini:pos]
        return bool(re.search(r"\b(if let|matches!|while let)\b", antes)) or bool(re.search(r"=>", f.masc[pos : pos + 400].split("\n")[0]) and "=>" not in antes)

    # ------------------------------------------------------------ dados comuns, lidos uma vez

    def preparar(self, m):
        p = self.p
        self.traducao, self.dicas = {}, {}
        par = re.compile(r'\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)')
        trio = re.compile(r'\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)')
        for r, f in p.rust.items():
            if r.startswith(APP) and (f.modulo.startswith("textos_") or f.modulo == "i18n"):
                for x in par.finditer(f.texto):
                    self.traducao.setdefault(desescapar(x.group(1)), (desescapar(x.group(2)), f, x.start()))
        f = p.fonte(APP + "textos_campos.rs")
        for x in trio.finditer(f.texto) if f else ():
            self.dicas.setdefault(desescapar(x.group(1)), (desescapar(x.group(2)), f, x.start()))
        self.sinonimos = self._pares_por_icone("SINONIMOS")
        self._ler_atalhos()
        self._ler_cli()
        self._ler_decisoes(m)
        self._ler_testes()
        self._ler_bancadas()
        self._ler_estilo(m)
        # utilitário: função que muitos braços do motor chamam não explica nenhum deles
        self.nos_bracos = defaultdict(int)
        self.bracos_motor = defaultdict(list)
        for arq, nome in MOTORES:
            f = self.f(arq)
            fn = f.funcao(nome)
            if not fn:
                self.avisos.append(f"{arq}: não achei a função {nome}, que calcula os comandos")
                continue
            pad = r"\bFeatureKind::[A-Z]\w*" if nome == "run_feature" else r"(?<![\w:])[A-Z]\w+(?=\s*[({])"
            for pos, i, j in f.bracos(pad, fn.ini, fn.fim):
                var = re.match(r"(?:FeatureKind::)?(\w+)", f.masc[pos:]).group(1)
                self.bracos_motor[("FeatureKind" if nome == "run_feature" else "RefKind", var)].append((f, fn, pos, i, j))
                for c, _ in p.chamadas(f, i, j, fn):
                    self.nos_bracos[c.chave] += 1

    def _pares_por_icone(self, nome):
        f = self.p.fonte(APP + "ajuda_cmd.rs")
        c = self.constante(f, nome) if f else None
        if not c:
            return {}
        return {x.group(1): (x.group(2), f, x.start()) for x in re.compile(r'\("(\w+)",\s*"([^"]*)"\)').finditer(f.texto, *c)}

    def _ler_atalhos(self):
        f, k = self.p.fonte(APP + "ajuda_cmd.rs"), self.p.fonte(APP + "keymap.rs")
        self.atalhos = {}
        if not f or not k:
            return
        fn = k.funcao("defaults")
        comuns = k.masc.index("match self", fn.ini)
        fab = next(k.bracos(r"Preset::Fenkra\b", fn.ini, fn.fim))
        teclas = {}
        depois = k.pares[k.masc.index("{", comuns)]
        for ini, fim in ((fn.ini, comuns), fab[1:], (depois, fn.fim)):
            for x in re.compile(r'\((\w+),\s*"([^"]+)"\)').finditer(k.texto, ini, fim):
                teclas[x.group(1)] = (x.group(2), x.start())
        ini = f.masc.index("ATALHOS:")
        for x in re.compile(r'\("(\w+)",\s*K::(\w+)\)').finditer(f.texto, ini):
            if x.group(2) in teclas:
                self.atalhos[x.group(1)] = (teclas[x.group(2)][0], k, teclas[x.group(2)][1])

    def _ler_cli(self):
        """Liga FeatureKind ao tipo do formato aberto, à CLI e à ferramenta do MCP."""
        p = self.p
        self.formato, self.cli_tipo, self.cli, self.mcp_tipo, self.mcp_cmd = {}, {}, {}, {}, {}
        ler, ses = p.fonte("crates/fenkra-conversor/src/arvore/ler.rs"), p.fonte("crates/fenkra-cli/src/sessao.rs")
        cobra = lambda s: re.sub(r"(?<!^)([A-Z])", r"_\1", s).lower()
        if ler:
            for x in re.finditer(r"\bComando::(\w+)", ler.masc):
                c = ler.braco(x.end())
                k = c and re.search(r"\bFeatureKind::(\w+)", ler.masc[c[0] : c[1]])
                if k:
                    self.formato.setdefault(k.group(1), (cobra(x.group(1)), ler, x.start()))
        if ses:
            c = self.constante(ses, "COMANDOS")
            for pos, v in ses.cadeias(*c):
                self.cli[v] = (ses, pos)
            for x in re.finditer(r'"(\w+)"\s*=>\s*self\.adicionar\(\s*"(\w+)"', ses.texto):
                self.cli_tipo[x.group(2)] = (x.group(1), ses, x.start())
        g, fe = p.fonte("crates/fenkra-mcp/src/geradas.rs"), p.fonte("crates/fenkra-mcp/src/ferramentas.rs")
        if g:
            for x in re.compile(r'\("(\w+)",\s*"(\w+)",\s*"[^"]*",').finditer(g.texto, *self.constante(g, "TEXTOS")):
                self.mcp_tipo[x.group(1)] = (x.group(2), g, x.start())
        if fe:
            for x in re.finditer(r'\b(?:edicao|leitura)\(\s*"(\w+)",\s*"[^"]*",\s*"(?:[^"\\]|\\.)*",\s*"(\w+)"', fe.texto):
                self.mcp_cmd.setdefault(x.group(2), (x.group(1), fe, x.start()))

    def _ler_decisoes(self, m):
        self.decisoes, self.adr_do_simbolo = {}, defaultdict(set)
        for a in sorted((self.raiz / "docs/arquitetura/adr").glob("[0-9]*.md")):
            num = a.name[:4]
            linhas = a.read_text(encoding="utf-8").splitlines()
            n = next((i for i, l in enumerate(linhas) if l.startswith("# ")), None)
            if n is None:
                continue
            titulo = re.sub(r"^#\s*(ADR\s*)?\d*\s*[:.—–-]*\s*", "", linhas[n]).strip()
            m.no(f"decisao:{num}", "decisao", titulo, codigo(a.relative_to(self.raiz).as_posix(), n + 1, linhas[n][:60]))
            self.decisoes[num] = titulo
            for c in set(re.findall(r"`(?:\w+::)*(\w+)(?:\(\))?`", "\n".join(linhas))):
                self.adr_do_simbolo[c].add(num)

    def _ler_testes(self):
        self.testes_de = defaultdict(list)
        for t in self.p.testes:
            if t.fonte.modulo in SO_LISTAM or "traducao" in t.nome:
                continue  # passa por todos os comandos, não testa um
            corpo = t.fonte.masc[t.ini : t.fim]
            citados = {f"{a}::{b}" for a, b in re.findall(r"\b([A-Za-z]\w*)::([A-Z]\w*)\b", corpo)} | set(re.findall(r"\b(\w{6,})\s*\(", corpo))
            peso = sum(c.startswith(("FeatureKind::", "RefKind::")) for c in citados)
            for c in citados:
                self.testes_de[c].append((peso, t))

    def _ler_bancadas(self):
        o, aj = self.f(ORGANIZA), self.f(AJUSTES)
        self.bancadas, self.bancadas_do_grupo = {}, defaultdict(list)
        mm = self.p.fonte(APP + "mapa_macro.rs")
        fn = mm.funcao("nome_da_bancada") if mm else None
        nomes = {}
        for x in re.compile(r'Bench::(\w+)\s*=>\s*(?:tr\()?"([^"]+)"').finditer(mm.texto, fn.ini, fn.fim) if fn else ():
            nomes[x.group(1)] = (x.group(2), self.cod(mm, x.start()))
        for contexto, nome_fn in ((True, "no_contexto"), (False, "no_mais")):
            fn = o.funcao(nome_fn)
            for x in re.compile(r"Bench::(\w+)\s*=>").finditer(o.masc, fn.ini, fn.fim):
                i, j = o.braco(x.end(1))
                self.bancadas.setdefault(x.group(1), nomes.get(x.group(1), (x.group(1), self.cod(o, x.start()))))
                for g in re.findall(r"\bG(?:roup)?::(\w+)", o.masc[i:j]):
                    self.bancadas_do_grupo[g].append((contexto, x.group(1)))
        self.rotulo_grupo = {}
        fn = aj.funcao("label", "Group")
        for x in re.compile(r'Group::(\w+)\s*=>\s*tr\("([^"]+)"\)').finditer(aj.texto, fn.ini, fn.fim):
            self.rotulo_grupo[x.group(1)] = (x.group(2), self.cod(aj, x.start()))
        c = self.constante(o, "DO_SKETCH")
        self.do_sketch = set(re.findall(r"G::(\w+)", o.masc[c[0] : c[1]])) if c else set()

    def _ler_estilo(self, m):
        """Papéis de estilo: `estilo.rs` quando existir (B601); enquanto isso, as cores do tema."""
        self.papeis = {}
        for arq in ("estilo", "theme"):
            f = self.p.fonte(f"{APP}{arq}.rs")
            for fn in f.funcoes if f else ():
                if not fn.teste and not fn.tipo and re.search(r"->\s*(?:\w+::)*(Color32|Paleta|Etiqueta|Traco|\[f32;\s*4\])", f.masc[fn.pos : fn.ini]):
                    self.papeis.setdefault(f"{arq}::{fn.nome}", fn)

    # ------------------------------------------------------------ peças da ficha

    def ligar_estilo(self, m, id_, trechos):
        for f, i, j in trechos:
            for a, n in re.findall(r"\b(theme|estilo)::(\w+)", f.masc[i:j]):
                fn = self.papeis.get(f"{a}::{n}")
                if fn:
                    doc = fn.fonte.doc_antes(fn.pos)
                    o = self.cod(fn.fonte, fn.pos)
                    m.liga(id_, "usa", m.no(f"estilo:{a}.{n}", "estilo", f"{a}::{n}", o, comentario=dado(doc[:200], o) if doc else None))
            for x in re.compile(r"//\s*estilo:\s*(\w+)").finditer(f.texto, i, j):  # papel anotado onde a cor será trocada
                m.liga(id_, "usa", m.no(f"estilo:papel.{x.group(1)}", "estilo", x.group(1), self.cod(f, x.start())))

    def _tipo_do_campo(self, tipo):
        """Primeiro tipo do núcleo citado no tipo do campo, com as opções quando é uma lista fechada."""
        for n in re.findall(r"\b([A-Z]\w+)\b", tipo):
            if n in ("Vec", "Option", "String", "Box", "Id", "HashMap", "BTreeMap", "PathBuf"):
                continue
            t = self.p.tipo(n, NUCLEO)
            if t and t[2] == "enum":
                vs = [v[0] for v in self.p.variantes(t[0], t[3], t[4])]
                return dado(" | ".join(vs[:8]) + (" ..." if len(vs) > 8 else ""), self.cod(t[0], t[1])), n
            return None, n
        return None, ""

    def campos_do_documento(self, enum, var):
        """Campos do tipo que o comando grava: (nome do tipo, fonte, posição, campos)."""
        t = self.p.tipo(enum, NUCLEO) or self.p.tipo(enum)
        if not t:
            return None
        f = t[0]
        for nome, pos, abre, fecha in self.p.variantes(f, t[3], t[4]):
            if nome != var:
                continue
            if abre is None:
                return self._dono_do_tipo(f, enum) or (f"{enum}::{var}", f, pos, [])
            if f.masc[abre] == "{":
                comuns = self._dono_do_tipo(f, enum) if enum in SAIDA_POR_TIPO else None
                return f"{enum}::{var}", f, pos, self.p.campos(f, abre, fecha) + (comuns[3] if comuns else [])
            interno = re.findall(r"\b([A-Z]\w+)\b", f.masc[abre:fecha])
            s = self.p.tipo(interno[0], f.crate) if interno else None
            if s and s[2] == "struct":
                return interno[0], s[0], s[1], self.p.campos(s[0], s[3], s[4])
            return (self._dono_do_tipo(f, enum) if enum in SAIDA_POR_TIPO else None) or (f"{enum}::{var}", f, pos, [])
        return None

    def _dono_do_tipo(self, f, enum):
        """A estrutura que guarda `kind: Enum`: os campos comuns às variantes sem campos próprios."""
        for nome, lista in self.p.tipos.items():
            for g, pos, qual, i, j in lista:
                if g is f and qual == "struct" and re.search(rf"\bkind\s*:\s*{enum}\b", g.masc[i:j]):
                    return nome, g, pos, self.p.campos(g, i, j)
        return None

    def instrucoes(self, passos, num):
        """Texto de cada clique que o comando pede: [(texto, fonte, posição)]."""
        out = {}
        e, v = passos[-1]
        for nome in INSTRUCOES:
            for fn in self.p.por_nome.get(nome, []):
                if fn.fonte.crate != "fenkra-app":
                    continue
                for f, a, b in self.citacoes(e, v, num):
                    c = f is fn.fonte and fn.ini < a < fn.fim and f.braco(b, fn.fim)
                    for pos, t in f.cadeias(*c) if c else ():
                        if len(t) > 8:
                            out.setdefault(t, (t, f, pos))
        return list(out.values())[:4]

    def motor_do_tipo(self, docs):
        """Funções de cálculo com um braço para o tipo gravado (o resíduo de uma restrição, o texto de uma cota)."""
        out = []
        for e, v in docs:
            melhores = {}
            for f, a, b in self.p.variantes_citadas.get(f"{e}::{v}", ()):
                fn = f.funcao_em(a)
                if f.crate in CRATES_MOTOR and not f.de_teste and fn and not fn.teste and fn.nome not in SEM_CONTA and e not in ("FeatureKind", "RefKind") and self._e_padrao(f, a):
                    c = f.braco(b, fn.fim) or f.bloco_do_if(a)
                    if c and c[1] - c[0] > 40:
                        melhores[fn.chave] = max(melhores.get(fn.chave, (0, fn)), (c[1] - c[0], fn), key=lambda x: x[0])
            out += [fn for _, fn in sorted(melhores.values(), key=lambda x: -x[0])[:4]]
        return out

    def motor_do_app(self, corpos):
        """O sketch e a folha são calculados no próprio app: funções que recebem o documento para mudar."""
        out = {}
        for _, f, _, i, j, _ in corpos[:2]:
            dona = f.funcao_em(i)  # o braço pode estar dentro da própria função que muda o documento
            for c in ([dona] if dona else []) + [c for c, _ in self.p.chamadas(f, i, j)]:
                if c.fonte.crate == "fenkra-app" and re.search(r":\s*&mut (?:\w+::)*(?:SketchData|Drawing|Assembly)\b", c.fonte.masc[c.pos : c.ini]):
                    out.setdefault(c.chave, c)
            if out:
                break  # o corpo seguinte costuma ser o `match` inteiro, com as outras ferramentas
        return list(out.values())[:5]

    def campos_do_sketch(self, passos):
        """Valores que a ferramenta de sketch pede no painel: `campos_do_comando(Tool)`."""
        if passos[-1][0] == "Tool":
            for fn in self.p.por_nome.get("campos_do_comando", []):
                for f, a, b in self.p.variantes_citadas.get("::".join(passos[-1]), []):
                    c = f is fn.fonte and fn.ini < a < fn.fim and f.braco(b, fn.fim)
                    if c:
                        return [(t, f, pos) for pos, t in f.cadeias(*c)]
        return []

    def painel(self, docs):
        """Braço que desenha o painel do comando: o maior em função que recebe `ui`."""
        melhor = None
        for e, v in docs:
            citadas = self.p.variantes_citadas.get(f"{e}::{v}", []) + (self.p.variantes_citadas.get(f"R::{v}", []) if e == "RefKind" else [])
            for f, a, b in citadas:
                if f.crate != "fenkra-app" or f.de_teste or f.modulo.startswith(("handles", "demo")):
                    continue
                fn = f.funcao_em(a)
                if not fn or fn.teste or not re.search(r"\bui\s*:\s*&mut", f.masc[fn.pos : fn.ini]):
                    continue
                c = f.braco(b, fn.fim) or f.bloco_do_if(a)
                if c and re.search(r"\bui\b", f.masc[c[0] : c[1]]) and (melhor is None or c[1] - c[0] > melhor[4] - melhor[3]):
                    melhor = (f, fn, a, c[0], c[1])
            if melhor:
                break
        return melhor

    def controles(self, f, fn, ini, fim, fundo=1):
        """Controles com rótulo no trecho do painel: (rótulo, controle, campo ligado, fonte, posição)."""
        out = []
        for x in re.compile(r"(?:\bui\.)?((?:\w+::)*\w+)\s*\(").finditer(f.masc, ini, fim):
            nome = x.group(1).split("::")[-1]
            metodo = x.group().startswith("ui.")
            args = f.partes(x.end(), f.pares.get(x.end() - 1, x.end()))
            if not args or nome in ("label", "small", "weak", "heading", "strong", "tr", "section", "secao", "titulo", "new", "horizontal", "on_hover_text"):
                continue
            if not metodo and f.texto[args[0][0] : args[0][1]].strip() not in ("ui", "&mut *ui"):
                continue
            if metodo and nome not in ("checkbox", "selectable_value", "radio_value", "selectable_label"):
                continue
            rot = self._rotulo(f, fn, args if metodo else args[1:], x.start(), metodo)
            t = f.texto[x.start() : f.pares.get(x.end() - 1, x.end())]
            ligado = re.search(r"&mut\s+\w+\.(\w+)", t) or re.search(r"&mut\s+(\w+)\b", t)
            if rot and len(rot) <= 70 and re.search(r"[A-Za-zÀ-ú]", rot):
                out.append((rot, nome, ligado.group(1) if ligado else "", f, x.start()))
            elif not rot and fundo and self.p.vezes_chamada[nome] <= 6:
                g = self.p.resolver("::".join(x.group(1).split("::")[:-1]), nome, False, fn)
                if g and re.search(r"\bui\s*:\s*&mut", g.fonte.masc[g.pos : g.ini]):
                    out += self.controles(g.fonte, g, g.ini, g.fim, fundo - 1)
        return out

    @staticmethod
    def _rotulo(f, fn, args, pos, metodo):
        """Rótulo do controle: o texto fixo, ou os dois lados do `if` que o escolhe."""
        for a, b in args:
            t = f.texto[a:b].strip()
            s = re.match(r'^(?:tr\(\s*)?"((?:[^"\\]|\\.)+)"\s*\)?$', t)
            if s and re.fullmatch(r"[a-z0-9]+(_[a-z0-9]+)+", s.group(1)):
                continue  # nome interno do controle, não o que a pessoa lê
            if s:
                return desescapar(s.group(1))
            if "&mut" in t and not metodo and a != args[0][0]:
                return None  # passou do valor: o que vem depois é unidade ou dica
            if re.match(r"^\w+$", t):
                d = list(re.compile(rf"\blet\s+{t}\s*=").finditer(f.masc, fn.ini, pos))
                if not d:
                    continue
                a, b = d[-1].end(), f.ate(d[-1].end(), ";", pos)
                t = f.texto[a:b].strip()
            if t.startswith("if ") and b > a:
                return " ou ".join(v for _, v in f.cadeias(a, b)[:3]) or None
        return None

    def entradas_do_contrato(self, docs):
        """Campos de seleção declarados em `contrato.rs` (ADR 0107)."""
        f = self.p.fonte(CONTRATO)
        out, vistos = [], set()
        if not f:
            return out
        T = lambda s: [x.lower() for x in re.findall(r"\b(?:T|TipoEntrada)::(\w+)", s)]
        for nome_fn in ("declaradas", "declaradas_ref"):
            fn = f.funcao(nome_fn)
            for e, v in docs if fn else ():
                for pos, i, j in f.bracos(rf"\b{e}::{v}\b", fn.ini, fn.fim):
                    for x in re.compile(r"\b((?:Entrada::nova)|\w+)\s*\(").finditer(f.masc, i, j):
                        args = f.partes(x.end(), f.pares.get(x.end() - 1, x.end()))
                        ident = re.match(r'^\s*"(\w+)"\s*$', f.texto[args[0][0] : args[0][1]]) if args else None
                        if not ident or ident.group(1) in vistos:
                            continue
                        molde = f.masc[x.start() : f.pares[x.end() - 1]]
                        rot = re.match(r'^\s*"([^"]+)"\s*$', f.texto[args[1][0] : args[1][1]]) if len(args) > 1 else None
                        if x.group(1) != "Entrada::nova":  # atalho do próprio contrato: o molde está nele
                            g = f.funcao(x.group(1))
                            if not g or "Entrada" not in f.masc[g.pos : g.ini]:
                                continue
                            molde = f.masc[g.ini : g.fim]
                            rot = rot or re.search(r'Entrada::nova\(\s*id\s*,\s*"([^"]+)"', f.texto[g.ini : g.fim])
                        fecha = f.pares[x.end() - 1]
                        cauda = f.masc[fecha : fecha + 120].split(",")[0].split("\n")[0]
                        vistos.add(ident.group(1))
                        quantos = "uma cadeia" if "Cadeia" in molde else "um"
                        q = re.search(r"min:\s*(\d+),\s*max:\s*Some\((\d+)\)", molde) or re.search(r"varios\((\d+)\)", molde)
                        if q:
                            quantos = f"exatos {q.group(1)}" if q.lastindex == 2 and q.group(1) == q.group(2) else f"{q.group(1)} ou mais"
                        elif re.search(r"\bvarios\(|Varios", molde):
                            quantos = "vários"
                        tipo = (T(molde) or ["?"])[0] + ("".join(f" ou {t}" for t in T(cauda)))
                        extra = [n for k, n in (("opcional", "opcional"), ("ordenada", "a ordem importa"), ("com_juncao", "pode unir")) if k in cauda or f".{k}(" in molde]
                        out.append((ident.group(1), rot.group(1) if rot else ident.group(1), ", ".join([tipo, quantos] + extra), f, x.start()))
        return out

    @staticmethod
    def no_do_lugar(m, base, tipo, nome, o, /, **dados):
        """Nó de um texto do código. O mesmo texto em outro lugar é outro nó, para a linha nunca mentir."""
        id_, k = base, 1
        while id_ in m.nos and m.nos[id_]["origem"] != o:
            k += 1
            id_ = f"{base}~{k}"
        return m.no(id_, tipo, nome, o, **dados)

    def no_funcao(self, m, fn):
        """Nó da função, com o que ela chama no kernel e o algoritmo do OpenCASCADE."""
        id_ = "motor:" + fn.chave
        if id_ in m.nos:
            return id_
        o = self.cod(fn.fonte, fn.pos)
        doc = fn.fonte.doc_antes(fn.pos)
        m.no(id_, "motor", fn.completo, o, comentario=dado(doc[:240], o) if doc else None)
        for c in self.no_kernel(fn):
            if c.fonte.rel.endswith(".rs"):
                m.liga(id_, "usa", self.no_funcao(m, c))
            else:
                alg = self.algoritmos(c)
                oc = self.cod(c.fonte, c.pos)
                m.no("motor:" + c.chave, "motor", c.nome, oc, algoritmo=dado(", ".join(alg[:5]), oc) if alg else None)
                m.liga(id_, "usa", "motor:" + c.chave)
        return id_

    # montar um vértice ou uma face plana é meio, não o algoritmo do comando
    def algoritmos(self, cpp, fundo=2):
        return [a for a in self._algoritmos(cpp, fundo) if not re.fullmatch(r"BRepBuilderAPI_Make(Vertex|Edge|Wire|Face|Polygon|Shape|Solid)", a)]

    def _algoritmos(self, cpp, fundo=2):
        """Classes de algoritmo do OpenCASCADE usadas na função C++ e nas auxiliares dela."""
        memo = self.__dict__.setdefault("_alg", {})
        if cpp.chave in memo:
            return memo[cpp.chave]
        t = cpp.fonte.masc[cpp.ini : cpp.fim]
        alg = list(dict.fromkeys(ALGORITMO.findall(t)))
        memo[cpp.chave] = alg
        if fundo:
            for n in dict.fromkeys(re.findall(r"\b([a-z]\w+)\s*\(", t)):
                g = self.p.funcoes_cpp.get(n)
                if g and g.pos != cpp.pos:
                    alg += [a for a in self.algoritmos(g, fundo - 1) if a not in alg]
        memo[cpp.chave] = alg
        return alg

    def no_kernel(self, fn):
        """O que a função alcança no kernel: a C++ (se ela já é da fachada) ou os métodos de Shape."""
        memo = self.__dict__.setdefault("_ker", {})
        if fn.chave in memo:
            return memo[fn.chave]
        memo[fn.chave] = []
        out = []
        if fn.fonte.crate == "fenkra-kernel":
            for n in dict.fromkeys(re.findall(r"\b(?:bridge|ffi|b)::(\w+)\s*\(", fn.fonte.masc[fn.ini : fn.fim])):
                if n in self.p.funcoes_cpp:
                    out.append(self.p.funcoes_cpp[n])
        else:
            fila, vistos = [(fn, 0)], {fn.chave}
            while fila and len(out) < 5:
                x, d = fila.pop(0)
                for c, _ in self.p.chamadas(x.fonte, x.ini, x.fim, x):
                    if c.chave in vistos:
                        continue
                    vistos.add(c.chave)
                    if c.fonte.crate == "fenkra-kernel":
                        if any(self.algoritmos(k) for k in self.no_kernel(c)):
                            out.append(c)
                    elif d < 2 and c.fonte.crate in CRATES_MOTOR and self.p.vezes(c) < 25:
                        fila.append((c, d + 1))
        memo[fn.chave] = out[:5]
        return memo[fn.chave]

    def serve_de_motor(self, fn, bracos):
        """Fica de fora o que muitos comandos chamam e o que só mede ou converte no kernel."""
        if fn.fonte.crate not in CRATES_MOTOR or self.nos_bracos[fn.chave] > max(6, bracos * 0.12):
            return False
        if fn.fonte.crate == "fenkra-kernel":
            return any(self.algoritmos(k) for k in self.no_kernel(fn))
        return fn.fim - fn.ini > (400 if fn.fonte.crate == NUCLEO else 160)

    def erros(self, m, id_, f, ini, fim, maximo=10):
        """Mensagens de erro escritas no trecho."""
        n = 0
        for pos, v in f.cadeias(ini, fim):
            antes = f.masc[max(ini, pos - 80) : pos]
            erro = re.search(r"(?:\bErr|\brefusal\s*=\s*Some|\bok_or|\bok_or_else|\bErroApi::\w+)\s*\(\s*(?:\|[^|]*\|\s*)?(?:format!\s*\(\s*|(?:\w+::)*tr\(\s*|String::from\(\s*)?$", antes)
            aviso = re.search(r"\btoast\(\s*(?:format!\(\s*|(?:\w+::)*tr\(\s*)?$", antes) and re.match(r'"[^"]*"\)?(?:\.\w+\(\))?,\s*true\)', f.texto[pos : pos + len(v) + 40])
            if (erro or aviso) and len(v) > 6 and n < maximo:
                n += 1
                m.liga(id_, "produz", self.no_do_lugar(m, "erro:" + chave(v)[:70], "erro", v, self.cod(f, pos)))

    @staticmethod
    def area(it, corpos):
        """Pastas e arquivos da bancada do comando, para o teste achado pelo nome não vir de outra."""
        chaves = {it["fonte"].modulo} | {c[1].modulo for c in corpos[:1]}
        for k, onde in AREAS.items():
            if any(c.startswith(k) for c in chaves) or it["icone"].startswith(k):
                return re.compile(onde)
        return re.compile(r"fenkra-solidos/|/toolbar")

    def ligar_testes(self, m, id_, it, simbolos, area):
        """Até quatro testes que citam o tipo ou a função do comando, os mais dedicados primeiro."""
        cand, total = {}, set()
        palavras = [x for x in chave(it["nome"] + " " + it["icone"]).split("_") if len(x) > 3]
        tipos = [x for x in simbolos if "::" in x[1]]
        por_tipo = any(self.testes_de.get(s) for _, s in tipos)
        passos = self.passos_da_acao(it)[0]
        proprio = passos[-1][1] if passos else ""
        # `Cmd::Plastico(Tipo::Grelha)`: o tipo gravado é de toda a família, então o teste tem de citar a Grelha
        familia = len(passos) > 1 and any(s.endswith("::" + passos[-2][1]) for _, s in tipos if not s.startswith("Cmd"))
        for peso_s, s in tipos if por_tipo else simbolos:
            for peso, t in self.testes_de.get(s, ()):
                if familia and chave(proprio) not in t.nome and not re.search(rf"\b(?:add_)?{proprio}\b|{chave(proprio)}", t.fonte.masc[t.ini : t.fim]):
                    continue
                total.add(t.chave)
                bonus = 6 * sum(x[:5] in t.nome for x in palavras)
                if len(proprio) > 3 and re.search(rf"::{proprio}\b", t.fonte.masc[t.ini : t.fim]):
                    bonus += 10  # `Plastico(Grelha)`: o tipo de fora é de toda a família
                nota = bonus - 3 * peso_s - min(peso, 8)
                if t.chave not in cand or cand[t.chave][0] < nota:
                    cand[t.chave] = (nota, t)
        pelo_nome = not cand
        if pelo_nome and palavras:  # nenhum cita o tipo: só o nome, e na mesma área do programa
            for t in self.p.testes:
                if area and area.search(t.fonte.rel) and all(re.search(rf"(^|_){x[:7]}", t.nome) for x in palavras[:2]):
                    cand[t.chave] = (0, t)
        for _, t in sorted(cand.values(), key=lambda x: (-x[0], x[1].chave))[:4]:
            m.liga(id_, "testado_por", m.no("teste:" + t.chave, "teste", t.nome, self.cod(t.fonte, t.pos)), "achado pelo nome" if pelo_nome else "" if por_tipo else "passa pela função que ele usa")
        return len(total)

    def citar_decisoes(self, m, id_, it, textos, simbolos):
        for s in simbolos:
            distinto = "_" in s or s[:1].isupper()  # `planejar` e `cotas` aparecem em decisões sem relação
            for n in sorted(self.adr_do_simbolo.get(s, ())) if len(s) > 5 and distinto else ():
                m.liga(id_, "decidido_em", f"decisao:{n}", f"cita {s}")
        for t in textos:
            for n in re.findall(r"\bADR\s+(\d{4})\b", t):
                if n in self.decisoes:
                    m.liga(id_, "decidido_em", f"decisao:{n}", "citada no código")
        nome = chave(it["nome"])
        if len(nome) >= 6 and self.nomes[it["nome"]] == 1:  # "Projeção" existe em três bancadas
            for n, titulo in self.decisoes.items():
                if re.match(rf"{nome}(_|$)", chave(titulo)):
                    m.liga(id_, "decidido_em", f"decisao:{n}", "o título começa pelo comando")

    # ------------------------------------------------------------ um comando

    def comando(self, m, it):
        p, id_ = self.p, it["id"]
        o = self.cod(it["fonte"], it["pos"])
        passos, num = self.passos_da_acao(it)
        corpos = self.corpos(passos, num) if passos else []
        docs = self.documento(passos, corpos, num) if passos else []
        g = it["grupos"][0]
        dados = {"frase": dado(it["frase"], o), "passos": dado(it["passos"], o), "acao": dado(it["acao"], o), "icone": dado(it["icone"], o)}
        if g in self.rotulo_grupo:
            dados["grupo"] = dado(*self.rotulo_grupo[g])
        if it["nome"] in self.traducao:
            en, f, pos = self.traducao[it["nome"]]
            dados["nome_en"] = dado(en, self.cod(f, pos))
        for k, tab in (("sinonimos", self.sinonimos), ("atalho", self.atalhos)):
            if it["icone"] in tab:
                v, f, pos = tab[it["icone"]]
                dados[k] = dado(v, self.cod(f, pos))
        trechos = []  # onde procurar estilo e decisões
        if corpos:
            _, f, a, i, j, _ = corpos[0]
            fn = f.funcao_em(a)
            dados["abre"] = dado(fn.completo, self.cod(f, a))
            trechos.append((f, i, j))
        else:
            dados["abre"] = dado("", nao_encontrado("a ação não tem um braço próprio em App::command, act ou no módulo dela"))
        m.no(id_, "comando", it["nome"], o, **dados)
        comentarios = [it["passos"]]

        for contexto, b in self.onde_aparece(it["grupos"]):
            nome, ob = contexto, b
            m.liga(m.no("bancada:" + chave(nome), "bancada", nome, ob), "abre", id_)

        # documento, painel e entradas
        controles, pan = [], None
        if docs:
            pan = self.painel(docs)
            if pan:
                f, fn, a, i, j = pan
                m.nos[id_]["dados"]["painel"] = dado(fn.completo, self.cod(f, a))
                controles = self.controles(f, fn, i, j)
                trechos.append((f, i, j))
        for k, (t, f, pos) in enumerate(self.instrucoes(passos, num) if passos else ()):
            oc = self.cod(f, pos)
            m.liga(id_, "usa", self.no_do_lugar(m, f"entrada:clique.{chave(t)[:60]}", "entrada", t, oc, tipo=dado(f"clique {k + 1}", oc)))
        for t, f, pos in self.campos_do_sketch(passos) if passos else ():
            oc = self.cod(f, pos)
            dica = dado(self.dicas[t][0], self.cod(*self.dicas[t][1:])) if t in self.dicas else None
            m.liga(id_, "usa", self.no_do_lugar(m, "campo:sketch." + chave(t), "campo", t, oc, tipo=dado("valor digitado no painel do sketch", oc), dica=dica))
        nome_doc = None
        contrato = self.entradas_do_contrato(docs)
        for ident, rot, tipo, f, pos in contrato:
            oc = self.cod(f, pos)
            m.liga(id_, "usa", m.no(f"entrada:{docs[0][1]}.{ident}", "entrada", rot, oc, tipo=dado(tipo, oc)))
        for e, v in docs[:1]:
            d = self.campos_do_documento(e, v)
            if not d:
                continue
            nome_doc, f, pos, campos = d
            cte = self._dwg_nome(num) if e == "DimKind" else None
            # a cota inteligente cita um tipo só como sugestão: quem escolhe é o alvo clicado
            valor = f"{e}: o tipo sai do que foi clicado" if cte and cte.split("_")[-1][0] != v[0].upper() else f"{e}::{v}"
            m.nos[id_]["dados"]["documento"] = dado(valor, self.cod(f, pos))
            comentarios.append(f.doc_antes(pos))
            por_campo = {}
            for c in controles:
                por_campo.setdefault(c[2], c)
            ordem = sorted(campos, key=lambda c: (c[0] not in por_campo, "key" in c[0] or c[0] in ("regras", "extra")))
            for nome, tipo, doc, pc in ordem:
                oc = self.cod(f, pc)
                if nome == "id":
                    continue
                base = re.findall(r"\b[A-Z]\w+\b", tipo)
                ids = TIPO_DE_ID.get(e, {}) if "Id" in base else TIPO_DE_ENTRADA
                de_escolha = ids.get(nome) if "Id" in base and e in TIPO_DE_ID else next((TIPO_DE_ENTRADA[t] for t in base if t in TIPO_DE_ENTRADA), None)
                if re.search(r"^(Vec<)?\[f64; 3\]>?$", tipo) and nome not in ("x", "normal", "origin") and e in ("FeatureKind", "RefKind"):
                    de_escolha = "ponto clicado na peça"
                if de_escolha and not contrato:
                    varios = "vários" if tipo.startswith("Vec") else "opcional" if tipo.startswith("Option") else "um"
                    m.liga(id_, "usa", m.no(f"entrada:{nome_doc}.{nome}", "entrada", nome, oc, tipo=dado(f"{de_escolha}, {varios}", oc), comentario=dado(doc[:200], oc) if doc else None))
                    continue
                op, _ = self._tipo_do_campo(tipo)
                c = por_campo.get(nome)
                extra = {}
                if c:
                    extra["rotulo"] = dado(c[0], self.cod(c[3], c[4]))
                    if c[0] in self.dicas:
                        extra["dica"] = dado(self.dicas[c[0]][0], self.cod(*self.dicas[c[0]][1:]))
                m.liga(id_, "usa", m.no(f"campo:{nome_doc}.{nome}", "campo", nome, oc, tipo=dado(tipo, oc), opcoes=op, comentario=dado(doc[:200], oc) if doc else None, **extra))
            nomes = {c[0] for c in campos}
            for rot, ctl, lig, fc, pc in controles:
                if lig in nomes and por_campo.get(lig, (None,))[0] == rot:
                    continue
                oc = self.cod(fc, pc)
                dica = dado(self.dicas[rot][0], self.cod(*self.dicas[rot][1:])) if rot in self.dicas else None
                m.liga(id_, "usa", m.no(f"campo:{nome_doc}.painel.{chave(rot)[:40]}", "campo", rot, oc, dica=dica, tipo=dado(f"só no painel ({ctl})", oc)))

        # motor
        motores, self.pelo_modulo, self.tratam = [], set(), set()
        for e, v in docs:
            n_bracos = max(1, sum(k[0] == e for k in self.bracos_motor))
            bracos = [b for b in self.bracos_motor.get((e, v), ()) if b[4] - b[3] > 0]
            if not bracos:
                continue
            f, fn, pos, i, j = max(bracos, key=lambda b: b[4] - b[3])
            oc = self.cod(f, pos)
            idb = m.no(f"motor:{f.rel}#{fn.nome}.{v}", "motor", f"cálculo em {fn.nome}: {e}::{v}", oc)
            m.liga(id_, "usa", idb)
            trechos.append((f, i, j))
            comentarios.append(f.texto[i:j])
            for *_, b1, b2 in bracos:
                self.erros(m, id_, f, b1, b2)
            for c, _ in p.chamadas(f, i, j, fn):
                if self.serve_de_motor(c, n_bracos):
                    motores.append(c)
                    m.liga(idb, "usa", self.no_funcao(m, c))
                    if c.fonte.crate != "fenkra-kernel":
                        self.erros(m, id_, c.fonte, c.ini, c.fim, 6)
                        comentarios += [c.fonte.doc_antes(c.pos), c.fonte.texto[c.ini : c.fim]]
        if not motores and corpos:
            tratam = self.motor_do_tipo(docs)
            self.tratam = {c.chave for c in tratam}
            motores = tratam + self.motor_do_app(corpos)
            vistos = {c.chave for c in motores}
            motores += [c for c in ([] if motores else self.motor_a_partir(corpos, docs)) if c.chave not in vistos][:8]
            for c in motores:
                comentarios.append(c.fonte.doc_antes(c.pos))
        # primeiro a função com o nome do tipo (`Fillet` -> `fillet_tagged`), depois o que calcula geometria
        tipo = docs[0][1].lower()[:7] if docs else "\0"
        motores.sort(key=lambda c: (tipo not in c.nome.lower(), not self.no_kernel(c)))
        for c in motores[:5] if not docs or c_do_app(motores) else ():
            if c.chave not in self.pelo_modulo:
                self.erros(m, id_, c.fonte, c.ini, c.fim, 4)
        for c in motores[:8]:
            m.liga(id_, "usa", self.no_funcao(m, c), "chamada pelo módulo que o comando abre" if c.chave in self.pelo_modulo else "trata o tipo gravado" if c.chave in self.tratam else "")
        if corpos:
            self.erros(m, id_, *corpos[0][1:2], *corpos[0][3:5], 4)
            mod = corpos[0][1]
            if mod.modulo not in GRANDES:
                comentarios.append(mod.cabecalho)

        self.saidas(m, id_, docs)
        self.alca_e_previa(m, id_, docs, trechos)
        self.linha_de_comando(m, id_, it, docs)
        # os símbolos do mais específico ao mais geral: o peso empurra os genéricos para o fim
        simb = [(0, f"{e}::{v}") for e, v in docs] + [(0 if k == len(passos) - 1 else 2, f"{e}::{v}") for k, (e, v) in enumerate(passos) if e != "Act"] + [(1, c.nome) for c in motores[:6] if len([x for x in p.por_nome[c.nome] if not x.teste]) == 1]
        if nome_doc and "::" not in nome_doc:
            simb.append((1, nome_doc))
        self.ligar_testes(m, id_, it, simb, self.area(it, corpos))
        self.citar_decisoes(m, id_, it, comentarios, [nome_doc or ""] + [v for e, v in docs if e in ("FeatureKind", "RefKind")] + [c.nome for c in motores[:6] if self.p.vezes(c) < 12])
        perto = [(c.fonte, c.ini, c.fim) for f, i, j in trechos for c, _ in p.chamadas(f, i, j) if c.fonte.crate == "fenkra-app" and p.vezes(c) < 25]
        self.ligar_estilo(m, id_, trechos + perto)
        it["docs"] = docs

    def onde_aparece(self, grupos):
        """Bancadas do comando: as que o mostram na barra; o que é de todas vira uma bancada própria."""
        out = {}
        for g in grupos:
            if g in self.do_sketch:
                out["Sketch"] = self.rotulo_grupo[g][1]
                continue
            bs = self.bancadas_do_grupo.get(g, [])
            perto = [b for c, b in bs if c] or [b for _, b in bs]
            if len(perto) >= 4 or not perto:
                rot, o = self.rotulo_grupo.get(g, (g, nao_encontrado("grupo sem nome")))
                out[rot] = o
            else:
                for b in perto:
                    out[self.bancadas[b][0]] = self.bancadas[b][1]
        return out.items()

    def motor_a_partir(self, corpos, docs):
        """Sem braço de cálculo: segue as chamadas do que o comando abre até os crates de cálculo."""
        out, vistos = [], set()
        fila = []
        for _, f, a, i, j, _ in corpos[:4]:
            fila += [(c, 1) for c, _ in self.p.chamadas(f, i, j)]
        modulo = next((c.fonte for c, _ in fila if c.fonte.crate == "fenkra-app" and c.fonte.modulo not in GRANDES and self.p.vezes(c) < 12 or c.nome == "default" and c.fonte.modulo.endswith("_ui")), None)
        while fila and len(out) < 8:
            c, d = fila.pop(0)
            if c.chave in vistos:
                continue
            vistos.add(c.chave)
            if c.fonte.crate in CRATES_MOTOR:
                if self.p.vezes(c) < (25 if d == 1 else 8) and c.fim - c.ini > 120:
                    out.append(c)
            elif d < 3 and self.p.vezes(c) <= 5:  # o que muitos chamam não é deste comando
                fila += [(x, d + 1) for x, _ in self.p.chamadas(c.fonte, c.ini, c.fim, c)]
        if not out and modulo is not None and not modulo.de_teste:
            # o painel só guarda o estado; quem calcula é o resto do mesmo módulo
            resto = {}
            for fn in modulo.funcoes:
                if not fn.teste:
                    for c, _ in self.p.chamadas(modulo, fn.ini, fn.fim, fn):
                        if c.fonte.crate in CRATES_MOTOR and c.chave not in vistos and self.p.vezes(c) < 40:
                            resto[c.chave] = c
            self.pelo_modulo |= set(resto)
            out += sorted(resto.values(), key=lambda c: c.ini - c.fim)[:4]
        return out

    def saidas(self, m, id_, docs):
        for e, v in docs:
            achou = {}
            if e == "RefKind":
                f = self.p.tipo("RefKind", NUCLEO)[0]
                fn = f.funcao("class", "RefKind")
                for pos, i, j in f.bracos(rf"(?<![\w:]){v}\b", fn.ini, fn.fim):
                    c = re.search(r"RefClass::(\w+)", f.masc[i:j])
                    achou[SAIDA_REF.get(c.group(1), c.group(1)) if c else "mesmo tipo do elemento de origem"] = self.cod(f, pos)
                if not achou:  # o braço `_` da função
                    for pos, i, j in f.bracos(r"(?<![\w.])_(?=\s*=>)", fn.ini, fn.fim):
                        c = re.search(r"RefClass::(\w+)", f.masc[i:j])
                        achou[SAIDA_REF.get(c.group(1), c.group(1))] = self.cod(f, pos)
            elif e in ("FeatureKind",):
                for f, fn, _, i, j in self.bracos_motor.get((e, v), ()):
                    corpos = [(f, i, j)] + [(c.fonte, c.ini, c.fim) for c, _ in self.p.chamadas(f, i, j, fn) if c.fonte.crate == "fenkra-solidos" and self.nos_bracos[c.chave] <= 6]
                    for g, a, b in corpos:
                        for pad, nome, campo in ((r"\bself\.(?:bodies\.insert|apply\w*|put_body|replicate|aplicar\w*)\s*\(", "corpo sólido do coletor", "bodies"), (r"\bself\.sheet_maps\.push\(", "mapa da chapa (planificada)", "sheet_maps"), (r"\bself\.members\b|\bself\.cuts\b|\bcut_list\b", "lista de corte", "members")):
                            x = re.compile(pad).search(g.masc, a, b)
                            if x:
                                achou.setdefault(nome, (self.cod(g, x.start()), campo))
            elif e in SAIDA_POR_TIPO:
                t = self.p.tipo(e, NUCLEO)
                achou[SAIDA_POR_TIPO[e]] = self.cod(t[0], t[1])
            for nome, o in achou.items():
                nota = ""
                if isinstance(o, tuple):  # o nó, comum a vários, aponta para onde o resultado mora no recálculo
                    aqui, campo = o
                    f = self.f("crates/fenkra-solidos/src/lib.rs")
                    x = re.search(rf"^    {campo}: ", f.masc, re.M)
                    nota, o = f"gravada em {aqui['arquivo']}:{aqui['linha']}", self.cod(f, x.start() + 4) if x else aqui
                m.liga(id_, "produz", m.no("saida:" + chave(nome), "saida", nome, o), nota)

    def alca_e_previa(self, m, id_, docs, trechos):
        for e, v in docs:
            melhor = None
            for f, a, b in self.p.variantes_citadas.get(f"{e}::{v}", ()):
                if f.crate != "fenkra-app" or "handles" not in f.rel:
                    continue
                fn = f.funcao_em(a)
                c = fn and not fn.teste and (f.braco(b, fn.fim) or f.bloco_do_if(a))
                if c and re.search(r"\b(Linear|label|interact|arc_handle|alca)\b", f.masc[c[0] : c[1]]) and (melhor is None or c[1] - c[0] > melhor[3] - melhor[2]):
                    melhor = (f, a, c[0], c[1], fn)
            if melhor:
                f, a, i, j, fn = melhor
                m.nos[id_]["dados"].setdefault("alca", dado(fn.nome, self.cod(f, a)))
                trechos.append((f, i, j))

    def linha_de_comando(self, m, id_, it, docs):
        d = m.nos[id_]["dados"]
        cli = None
        for e, v in docs:
            if e == "FeatureKind" and v in self.formato:
                tipo, f, pos = self.formato[v]
                d["formato"] = dado(tipo, self.cod(f, pos))
                if tipo in self.cli_tipo:
                    cli, f, pos = self.cli_tipo[tipo]
                    d["cli"] = dado(cli, self.cod(f, pos))
                elif "adicionar" in self.cli:
                    d["cli"] = dado(f"adicionar (tipo {tipo})", self.cod(*self.cli["adicionar"]))
                if tipo in self.mcp_tipo:
                    n, f, pos = self.mcp_tipo[tipo]
                    d["mcp"] = dado(n, self.cod(f, pos))
        if not cli and "cli" not in d:
            cli = next((c for c, ics in NA_CLI.items() if it["icone"] in ics and c in self.cli), None)
            if cli:
                d["cli"] = dado(cli, self.cod(*self.cli[cli]))
        if cli in self.mcp_cmd:
            n, f, pos = self.mcp_cmd[cli]
            d["mcp"] = dado(n, self.cod(f, pos))
        for k in ("cli", "mcp"):
            d.setdefault(k, dado("", nao_encontrado("sem equivalente ligado no formato aberto nem na tabela do adaptador")))


def registrados(raiz, config):
    """Só o registro: rápido, para a conferência achar comando sem ficha."""
    f = Fenkra(raiz, {**config, "fontes": ["crates/fenkra-app/src/**/*.rs"]})
    return [(i["id"], i["nome"], f"{i['fonte'].rel}:{i['fonte'].linha(i['pos'])}") for i in f.registro()]


def coletar(raiz, config):
    x = Fenkra(raiz, config)
    m = Mapa(config["nome"])
    itens = x.registro()
    x.nomes = Counter(i["nome"] for i in itens)
    x.preparar(m)
    for it in itens:
        x.comando(m, it)
    # irmãos: a mesma família da barra e o mesmo tipo no documento
    familias, tipos = defaultdict(list), defaultdict(list)
    for it in itens:
        if it["familia"]:
            familias[it["familia"]].append(it["id"])
        for d in it["docs"][:1]:
            tipos[d].append(it["id"])
    for nota, grupos in (("mesma família na barra", familias), ("mesmo tipo no documento", tipos)):
        for ids in grupos.values():
            for a in ids:
                for b in ids:
                    m.liga(a, "irmao", b, nota)
    if "decisao:0107" in m.nos:  # o contrato de comando vale para todas as bancadas
        for b in m.de_tipo("bancada"):
            m.liga(b["id"], "decidido_em", "decisao:0107", "contrato de todo comando")
    m.avisos += x.avisos
    return m


def chamadores(raiz, config, nome):
    """Onde uma função é definida e quem a chama, no código de agora (serve ao `quem-usa`)."""
    p = ProjetoRust(raiz, config["fontes"])
    defs = [f"{f.completo}  {f.fonte.rel}:{f.linha}" for f in p.por_nome.get(nome, [])]
    if nome in p.funcoes_cpp:
        f = p.funcoes_cpp[nome]
        defs.append(f"{f.nome} (C++)  {f.fonte.rel}:{f.linha}")
    chama = []
    for f in p.fontes.values():
        for m in re.finditer(rf"(?<!fn )\b{re.escape(nome)}\s*\(", f.masc):
            if f.rel.endswith(".rs"):
                fn = f.funcao_em(m.start())
                if fn and fn.pos + 3 != m.start():
                    chama.append((bool(fn.teste), f"{fn.completo}  {f.rel}:{f.linha(m.start())}"))
    return defs, [c for t, c in sorted(chama, key=lambda x: x[0]) if not t], sum(t for t, _ in chama)
