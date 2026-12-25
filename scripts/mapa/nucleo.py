# SPDX-License-Identifier: LGPL-2.1-or-later
"""Motor genérico do mapa funcional: nós, ligações, fichas à mão, conferência e consulta.

Não sabe nada do programa mapeado. Quem conhece o programa é o adaptador (um módulo Python com a função
`coletar(raiz, config) -> Mapa`), apontado em `projeto.json`. Só usa a biblioteca padrão.
"""
import hashlib
import importlib.util
import json
import re
import textwrap
import unicodedata
from collections import defaultdict
from pathlib import Path

ESQUEMA_VERSAO = 1
TIPOS_NO = ("bancada", "comando", "campo", "entrada", "motor", "saida", "erro", "teste", "estilo", "decisao")
TIPOS_LIGACAO = ("abre", "usa", "produz", "irmao", "testado_por", "decidido_em")
SECOES_FICHA = ("para_que_serve", "como_pensar", "passos", "quando_da_errado")
LARGURA = 150
MAX_LINHAS = 58


# ------------------------------------------------------------------ origem de cada dado

def codigo(arquivo, linha, ancora=""):
    """Dado lido do código. `ancora` é um trecho que tem de estar nessa linha."""
    return {"de": "codigo", "arquivo": arquivo, "linha": int(linha), "ancora": ancora}


def mao(arquivo):
    return {"de": "mao", "arquivo": arquivo}


def nao_encontrado(motivo):
    return {"de": "nao_encontrado", "motivo": motivo}


def dado(valor, origem):
    return {"valor": valor, "origem": origem}


def sem_acento(s):
    s = unicodedata.normalize("NFD", str(s).lower())
    return "".join(c for c in s if unicodedata.category(c) != "Mn")


def chave(s):
    return re.sub(r"[^a-z0-9]+", "_", sem_acento(s)).strip("_")


# ------------------------------------------------------------------ mapa

class Mapa:
    def __init__(self, projeto):
        self.projeto = projeto
        self.nos = {}
        self.ligacoes = []
        self._vistas = set()
        self.avisos = []  # o que o adaptador não entendeu: a conferência falha com eles
        self.fontes = ""
        self._indices()

    def _indices(self):
        self.saem, self.chegam = defaultdict(list), defaultdict(list)
        for l in self.ligacoes:
            self.saem[l["de"]].append(l)
            self.chegam[l["para"]].append(l)

    def no(self, id_, tipo, nome, origem, /, **dados):
        """Cria o nó, ou completa o que já existe com os dados que faltavam."""
        if tipo not in TIPOS_NO:
            raise ValueError(f"tipo de nó desconhecido: {tipo}")
        n = self.nos.setdefault(id_, {"id": id_, "tipo": tipo, "nome": nome, "origem": origem, "dados": {}})
        for k, v in dados.items():
            if v is not None:
                n["dados"].setdefault(k, v)
        return id_

    def liga(self, de, tipo, para, nota=""):
        if tipo not in TIPOS_LIGACAO:
            raise ValueError(f"tipo de ligação desconhecido: {tipo}")
        if de == para or (de, tipo, para) in self._vistas:
            return
        self._vistas.add((de, tipo, para))
        l = {"de": de, "tipo": tipo, "para": para}
        if nota:
            l["nota"] = nota
        self.ligacoes.append(l)
        self.saem[de].append(l)
        self.chegam[para].append(l)

    def de_tipo(self, tipo):
        return [n for n in self.nos.values() if n["tipo"] == tipo]

    def vizinhos(self, id_, tipo_ligacao=None, tipo_no=None):
        """Nós ligados a partir de `id_`, com a nota da ligação."""
        return [
            (self.nos[l["para"]], l.get("nota", ""))
            for l in self.saem[id_]
            if l["para"] in self.nos and tipo_ligacao in (None, l["tipo"]) and tipo_no in (None, self.nos[l["para"]]["tipo"])
        ]

    def texto(self):
        """JSON com um nó ou ligação por linha: fácil de comparar e de buscar."""
        j = lambda o: json.dumps(o, ensure_ascii=False, separators=(",", ":"))
        nos = ",\n".join(j(n) for n in self.nos.values())
        lig = ",\n".join(j(l) for l in self.ligacoes)
        cab = f'"esquema":{ESQUEMA_VERSAO},"projeto":{j(self.projeto)},"fontes":{j(self.fontes)},"avisos":{j(self.avisos)}'
        return f'{{{cab},\n"nos":[\n{nos}\n],\n"ligacoes":[\n{lig}\n]}}\n'

    @classmethod
    def de_dict(cls, d):
        m = cls(d["projeto"])
        m.nos = {n["id"]: n for n in d["nos"]}
        m.ligacoes = d["ligacoes"]
        m._vistas = {(l["de"], l["tipo"], l["para"]) for l in m.ligacoes}
        m.avisos, m.fontes = d.get("avisos", []), d.get("fontes", "")
        m._indices()
        return m


# ------------------------------------------------------------------ validação pelo esquema publicado

def validar(valor, esquema, raiz=None, onde="$"):
    """Subconjunto de JSON Schema que o `esquema.json` usa. Devolve a lista de problemas."""
    raiz = raiz or esquema
    if "$ref" in esquema:
        alvo = raiz
        for p in esquema["$ref"].lstrip("#/").split("/"):
            alvo = alvo[p]
        return validar(valor, alvo, raiz, onde)
    if "oneOf" in esquema:
        tentativas = [validar(valor, e, raiz, onde) for e in esquema["oneOf"]]
        return [] if any(not t for t in tentativas) else [f"{onde}: não serve em nenhuma das formas aceitas"]
    tipos = {"object": dict, "array": list, "string": str, "integer": int}
    t = esquema.get("type")
    if t and not isinstance(valor, tipos[t]):
        return [f"{onde}: esperado {t}"]
    erros = []
    if "const" in esquema and valor != esquema["const"]:
        erros.append(f"{onde}: esperado {esquema['const']!r}, veio {valor!r}")
    if "enum" in esquema and valor not in esquema["enum"]:
        erros.append(f"{onde}: {valor!r} fora da lista")
    if isinstance(valor, dict):
        props = esquema.get("properties", {})
        erros += [f"{onde}: falta {k}" for k in esquema.get("required", []) if k not in valor]
        for k, v in valor.items():
            if k in props:
                erros += validar(v, props[k], raiz, f"{onde}.{k}")
            elif esquema.get("additionalProperties") is False:
                erros.append(f"{onde}: campo {k} não existe no esquema")
            elif isinstance(esquema.get("additionalProperties"), dict):
                erros += validar(v, esquema["additionalProperties"], raiz, f"{onde}.{k}")
    if isinstance(valor, list) and "items" in esquema:
        for i, v in enumerate(valor):
            erros += validar(v, esquema["items"], raiz, f"{onde}[{i}]")
            if len(erros) > 20:
                break
    return erros


# ------------------------------------------------------------------ projeto

class Projeto:
    """Um programa mapeado: a pasta dele e o `docs/mapa/projeto.json`."""

    def __init__(self, raiz):
        self.raiz = Path(raiz).resolve()
        self.pasta = self.raiz / "docs" / "mapa"
        arq = self.pasta / "projeto.json"
        if not arq.is_file():
            raise SystemExit(f"não achei {arq}. Copie o de scripts/mapa/exemplo e ajuste.")
        self.config = json.loads(arq.read_text(encoding="utf-8"))
        self.mapa_json = self.pasta / "mapa.json"
        self.pagina_html = self.pasta / "mapa.html"
        self.fichas = self.pasta / "fichas"
        self.pendentes = self.pasta / "pendentes.txt"
        self.irmaos = self.pasta / "irmaos.txt"
        caminho = (self.raiz / self.config["adaptador"]).resolve()
        spec = importlib.util.spec_from_file_location("adaptador_" + chave(self.config["nome"]), caminho)
        self.adaptador = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.adaptador)

    def rel(self, p):
        return Path(p).resolve().relative_to(self.raiz).as_posix()

    def assinatura_das_fontes(self):
        """Muda quando qualquer arquivo lido muda. Barata: só tamanho e data."""
        h = hashlib.sha1()
        arquivos = set()
        for padrao in self.config["fontes"]:
            arquivos.update(p for p in self.raiz.glob(padrao) if p.is_file() and "target" not in p.parts)
        arquivos.update(self.fichas.glob("*.md"))
        arquivos.update(p for p in (self.irmaos, self.pasta / "projeto.json") if p.is_file())
        arquivos.update(Path(__file__).parent.glob("*.py"))
        for p in sorted(arquivos):
            s = p.stat()
            h.update(f"{p.as_posix()}|{s.st_size}|{s.st_mtime_ns}\n".encode())
        return h.hexdigest()[:16]

    def ler_mapa(self):
        if not self.mapa_json.is_file():
            return None
        d = json.loads(self.mapa_json.read_text(encoding="utf-8"))
        return Mapa.de_dict(d) if d.get("esquema") == ESQUEMA_VERSAO else None

    def ler_pendentes(self):
        if not self.pendentes.is_file():
            return set()
        return {l.strip() for l in self.pendentes.read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#")}

    def gravar_pendentes(self, ids):
        cab = "# Comandos ainda sem a parte escrita à mão. Só pode encolher; um por linha, em ordem.\n"
        self.pendentes.write_text(cab + "".join(f"{i}\n" for i in sorted(ids)), encoding="utf-8", newline="\n")

    def montar(self):
        """Lê o código pelo adaptador e junta as fichas escritas à mão."""
        m = self.adaptador.coletar(self.raiz, self.config)
        juntar_irmaos(m, self)
        juntar_fichas(m, self)
        usados = {l["para"] for l in m.ligacoes}  # decisão que nenhum comando cita fica de fora
        m.nos = {k: x for k, x in m.nos.items() if x["tipo"] != "decisao" or k in usados}
        m.fontes = self.assinatura_das_fontes()
        return m

    def atual(self):
        """O mapa em dia: usa o gravado, ou refaz sozinho quando alguma fonte mudou."""
        m = self.ler_mapa()
        if m is None or m.fontes != self.assinatura_das_fontes():
            m = self.montar()
            self.mapa_json.write_text(m.texto(), encoding="utf-8", newline="\n")
        return m


# ------------------------------------------------------------------ fichas escritas à mão

class Ficha:
    def __init__(self, caminho):
        self.caminho = Path(caminho)
        self.cabecalho, self.secoes = {}, {}
        atual = None
        for l in self.caminho.read_text(encoding="utf-8").splitlines():
            if l.startswith("## "):
                atual = chave(l[3:])
                self.secoes[atual] = []
            elif atual is not None:
                self.secoes[atual].append(l)
            elif ":" in l and not l.startswith("#"):
                k, v = l.split(":", 1)
                self.cabecalho[chave(k)] = v.strip()
        self.secoes = {k: "\n".join(v).strip() for k, v in self.secoes.items()}

    @property
    def comando(self):
        return "comando:" + self.cabecalho.get("comando", self.caminho.stem)

    def lista(self, k):
        return [x.strip() for x in self.cabecalho.get(k, "").split(",") if x.strip()]


def assinatura(m, id_):
    """O contrato do comando, em partes, sem número de linha: diz se a ficha à mão ficou velha."""
    n = m.nos[id_]
    curto = lambda xs: hashlib.sha1("|".join(sorted(xs)).encode()).hexdigest()[:6]
    campos = [f"{v['nome']}:{v['dados'].get('tipo', {}).get('valor', '')}" for v, _ in m.vizinhos(id_, "usa") if v["tipo"] in ("campo", "entrada")]
    motor = [v["nome"] for v, _ in m.vizinhos(id_, "usa", "motor")]
    textos = [n["nome"]] + [str(n["dados"][k]["valor"]) for k in ("frase", "passos") if k in n["dados"]]
    return {"campos": curto(campos), "motor": curto(motor), "textos": curto(textos)}


def juntar_irmaos(m, proj):
    """Grupos de comandos que têm de se comportar igual, um por linha: `motivo: id, id, id`."""
    if not proj.irmaos.is_file():
        return
    for i, l in enumerate(proj.irmaos.read_text(encoding="utf-8").splitlines(), 1):
        if not l.strip() or l.startswith("#"):
            continue
        motivo, _, resto = l.partition(":")
        ids = ["comando:" + x.strip() for x in resto.split(",") if x.strip()]
        for x in ids:
            if x not in m.nos:
                m.avisos.append(f"{proj.rel(proj.irmaos)}:{i}: {x[8:]} não existe")
        for a in ids:
            for b in ids:
                if a in m.nos and b in m.nos:
                    m.liga(a, "irmao", b, motivo.strip())


def juntar_fichas(m, proj):
    for arq in sorted(proj.fichas.glob("*.md")):
        f = Ficha(arq)
        origem = mao(proj.rel(arq))
        if f.comando not in m.nos:
            m.avisos.append(f"{proj.rel(arq)}: a ficha é de {f.comando}, que não existe mais no código")
            continue
        n = m.nos[f.comando]
        for s in SECOES_FICHA:
            if f.secoes.get(s):
                n["dados"][s] = dado(f.secoes[s], origem)
        n["dados"]["ficha"] = dado("escrita", origem)
        for i in f.lista("irmaos"):
            alvo = "comando:" + i
            if alvo in m.nos:
                m.liga(f.comando, "irmao", alvo, "escrito na ficha")
                m.liga(alvo, "irmao", f.comando, "escrito na ficha")
            else:
                m.avisos.append(f"{proj.rel(arq)}: irmão {i} não existe")
        for d in f.lista("decisoes"):
            alvo = "decisao:" + d
            if alvo in m.nos:
                m.liga(f.comando, "decidido_em", alvo, "escrito na ficha")
            else:
                m.avisos.append(f"{proj.rel(arq)}: decisão {d} não existe")
    for n in m.de_tipo("comando"):
        n["dados"].setdefault("ficha", dado("pendente", nao_encontrado("falta escrever para que serve e como pensar")))


def carimbar(proj, m, alvo):
    """Grava na ficha a assinatura do contrato que a pessoa acabou de conferir."""
    feitas = []
    for arq in sorted(proj.fichas.glob("*.md")):
        f = Ficha(arq)
        if f.comando in m.nos and alvo in ("todas", f.comando):
            linha = "conferida: " + " ".join(f"{k}={v}" for k, v in assinatura(m, f.comando).items())
            t = arq.read_text(encoding="utf-8")
            novo = re.sub(r"(?m)^conferida:.*$", linha, t, count=1) if re.search(r"(?m)^conferida:", t) else re.sub(r"(?m)^(comando:.*)$", r"\1\n" + linha, t, count=1)
            if novo != t:
                arq.write_text(novo, encoding="utf-8", newline="\n")
                feitas.append(f.comando)
    return feitas


# ------------------------------------------------------------------ conferência

def conferir(proj, m):
    """Lista de problemas do mapa gravado. Vazia = pode confiar."""
    erros = []
    esquema = json.loads((Path(__file__).parent / "esquema.json").read_text(encoding="utf-8"))
    erros += [f"esquema: {e}" for e in validar(json.loads(m.texto()), esquema)]
    erros += [f"leitura: {a}" for a in m.avisos]

    # comando no código sem nó no mapa
    for id_, nome, onde in proj.adaptador.registrados(proj.raiz, proj.config):
        if id_ not in m.nos:
            erros.append(f"comando sem ficha: {nome} ({id_[8:]}), registrado em {onde}. Rode gerar.")

    # arquivo, linha e âncora de cada origem
    linhas = {}

    def linha_de(arq, n):
        if arq not in linhas:
            p = proj.raiz / arq
            linhas[arq] = p.read_text(encoding="utf-8", errors="replace").split("\n") if p.is_file() else None
        l = linhas[arq]
        return None if l is None else (l[n - 1] if 0 < n <= len(l) else "")

    for n in m.nos.values():
        for o in [n["origem"]] + [d["origem"] for d in n["dados"].values()]:
            if o["de"] == "codigo":
                t = linha_de(o["arquivo"], o["linha"])
                if t is None:
                    erros.append(f"{n['id']}: arquivo não existe: {o['arquivo']}")
                elif not t or o["ancora"] not in t:
                    erros.append(f"{n['id']}: {o['arquivo']}:{o['linha']} não tem mais `{o['ancora']}`")
            elif o["de"] == "mao" and not (proj.raiz / o["arquivo"]).is_file():
                erros.append(f"{n['id']}: ficha não existe: {o['arquivo']}")
    for l in m.ligacoes:
        for p in (l["de"], l["para"]):
            if p not in m.nos:
                erros.append(f"ligação para nó que não existe: {p}")

    # fichas à mão: completas, conferidas contra o contrato atual, citando linhas que existem
    escritas = set()
    for arq in sorted(proj.fichas.glob("*.md")):
        f, nome = Ficha(arq), arq.name
        escritas.add(f.comando)
        for s in SECOES_FICHA:
            if not f.secoes.get(s):
                erros.append(f"{nome}: falta a parte '{s.replace('_', ' ')}'")
        if f.comando in m.nos:
            gravada = dict(p.split("=") for p in f.cabecalho.get("conferida", "").split() if "=" in p)
            mudou = [k for k, v in assinatura(m, f.comando).items() if gravada.get(k) != v]
            if mudou:
                erros.append(f"{nome}: ficha velha, mudou {', '.join(mudou)}. Releia, corrija e rode: carimbar {f.comando[8:]}")
        for a, l in re.findall(r"([\w./-]+\.\w+):(\d+)", "\n".join(f.secoes.values())):
            if not linha_de(a, int(l)):
                erros.append(f"{nome}: cita {a}:{l}, que não existe")

    pend = proj.ler_pendentes()
    for n in m.de_tipo("comando"):
        if n["id"] not in escritas and n["id"][8:] not in pend:
            erros.append(f"comando novo sem ficha escrita: {n['nome']} ({n['id'][8:]}). Escreva docs/mapa/fichas/{n['id'][8:]}.md ou rode gerar --aceitar-pendentes")
    if m.fontes != proj.assinatura_das_fontes():
        erros.append("mapa velho: alguma fonte mudou depois do último gerar")
    return list(dict.fromkeys(erros))


# ------------------------------------------------------------------ consulta

def achar(m, texto, tipos=("comando",)):
    """Nós que respondem por `texto`: id, nome exato, nome parecido. Os escritos à mão vêm antes."""
    t = sem_acento(texto).strip()
    escrita = lambda n: n["dados"].get("ficha", {}).get("valor") == "escrita"
    exatos, parecidos = [], []
    for n in m.nos.values():
        if n["tipo"] not in tipos:
            continue
        nome, curto = sem_acento(n["nome"]), sem_acento(n["id"].split(":", 1)[1])
        en = sem_acento(n["dados"].get("nome_en", {}).get("valor", ""))
        if t in (nome, curto, sem_acento(n["id"]), en):
            exatos.append(n)
        elif t and (t in nome or t in curto):
            parecidos.append(n)
    # empate: a ficha escrita à mão, depois a ordem do registro
    return sorted(exatos, key=lambda n: (sem_acento(n["nome"]) != t, not escrita(n), sem_acento(n["id"].split(":", 1)[1]) != t)) or parecidos


def onde(n):
    o = n["origem"]
    return f"{o['arquivo']}:{o['linha']}" if o["de"] == "codigo" else ("(à mão)" if o["de"] == "mao" else "não encontrado")


def _quebra(rotulo, texto, recuo=2):
    pre = " " * recuo + (f"{rotulo}: " if rotulo else "")
    linhas = []
    for i, par in enumerate(p for p in str(texto).split("\n") if p.strip()):
        linhas += textwrap.wrap(par, LARGURA, initial_indent=pre if i == 0 else " " * (recuo + 2), subsequent_indent=" " * (recuo + 2))
    return linhas


def _lista(titulo, itens, maximo, vazio="não encontrado"):
    if not itens:
        return [f"{titulo}: {vazio}"]
    s = [f"{titulo} ({len(itens)})"] + ["  " + i[: LARGURA + 60] for i in itens[:maximo]]
    if len(itens) > maximo:
        s.append(f"  ... e mais {len(itens) - maximo}")
    return s


ROTULOS = {"nome_en": "em inglês", "grupo": "grupo", "atalho": "atalho", "acao": "ação", "abre": "abre", "documento": "no documento", "painel": "painel",
           "alca": "alça 3D", "cli": "CLI", "mcp": "MCP", "formato": "formato aberto"}


def ficha(m, n):
    """A ficha de um comando com as vizinhas, em menos de 60 linhas."""
    v = lambda tl, tn=None: m.vizinhos(n["id"], tl, tn)
    d = n["dados"]
    val = lambda k: d[k]["valor"] if k in d else None
    banc = [m.nos[l["de"]]["nome"] for l in m.chegam[n["id"]] if l["tipo"] == "abre" and l["de"] in m.nos]
    s = [f"{n['nome'].upper()}  [{n['id'][8:]}]  {', '.join(banc) or 'sem bancada'}   registro {onde(n)}"]
    if val("frase"):
        s += _quebra("", val("frase"))
    cab = []
    for k, r in ROTULOS.items():
        if k in d:
            o = d[k]["origem"]
            lugar = f"  {o['arquivo']}:{o['linha']}" if o["de"] == "codigo" and k in ("abre", "documento", "painel", "alca") else ""
            cab.append(f"{r}: {val(k) or 'não encontrado'}{lugar}")
    linha = ""
    for c in cab:  # junta os curtos na mesma linha
        if linha and len(linha) + len(c) > LARGURA - 20:
            s.append("  " + linha)
            linha = ""
        linha += (" · " if linha else "") + c
    if linha:
        s.append("  " + linha)
    if val("ficha") == "escrita":
        for k, r in (("para_que_serve", "Para que serve"), ("como_pensar", "Como pensar"), ("passos", "Passos"), ("quando_da_errado", "Quando dá errado")):
            s += _quebra(r, val(k), 0)
    else:
        s += _quebra("Passos (da dica)", val("passos") or "não encontrado", 0) + ["Para que serve e como pensar: ficha pendente"]

    def campo(x):
        n_, nota = x
        t = n_["dados"].get("tipo", {}).get("valor", "")
        r = n_["dados"].get("rotulo", {}).get("valor", "")
        o = n_["dados"].get("opcoes", {}).get("valor", "")
        return f"{n_['nome']}" + (f" \"{r}\"" if r and r != n_["nome"] else "") + (f": {t}" if t else "") + (f" = {o}" if o else "") + (f" ({nota})" if nota else "") + f"  {onde(n_)}"

    diretos = {x["id"] for x, _ in v("usa", "motor")}

    def motor(x):
        n_, nota = x
        dentro = [f"{k['nome']} {onde(k)}" + (f" [{k['dados']['algoritmo']['valor']}]" if "algoritmo" in k["dados"] else "") for k, _ in m.vizinhos(n_["id"], "usa", "motor") if k["id"] not in diretos][:2]
        alg = n_["dados"].get("algoritmo", {}).get("valor", "")
        return f"{n_['nome']}  {onde(n_)}" + (f"  ({nota})" if nota else "") + (f"  [{alg}]" if alg else "") + (f"  → {' ; '.join(dentro)}" if dentro else "")

    s += _lista("Entradas", [campo(x) for x in v("usa", "entrada")], 5)
    s += _lista("Campos", [campo(x) for x in v("usa", "campo")], 9)
    s += _lista("Motor", [motor(x) for x in v("usa", "motor")], 6)
    s.append("Saída: " + ("; ".join(x["nome"] for x, _ in v("produz", "saida")) or "não encontrado"))
    s += _lista("Erros", [f"{x['nome']}  {onde(x)}" for x, _ in v("produz", "erro")], 4)
    s += _lista("Testes", [f"{x['nome']}  {onde(x)}" + (f"  ({nota})" if nota else "") for x, nota in v("testado_por")], 3)
    s.append("Estilo: " + ("; ".join(f"{x['nome']} {onde(x)}" for x, _ in v("usa", "estilo")[:3]) or "não encontrado"))
    s.append("Decisões: " + ("; ".join(f"{x['id'][8:]} {x['nome']}" for x, _ in v("decidido_em")[:4]) or "não encontrado"))
    s.append("Vizinhas: " + (", ".join(f"{x['nome']} [{x['id'][8:]}]" for x, _ in v("irmao")[:10]) or "nenhuma"))
    return s if len(s) <= MAX_LINHAS else s[: MAX_LINHAS - 1] + [f"... cortado em {MAX_LINHAS} linhas; veja {onde(n)}"]


def buscar(m, texto, maximo=25):
    """Pontua cada comando pelas palavras achadas no nome, nos sinônimos, na dica e na ficha."""
    palavras = [p for p in re.split(r"\W+", sem_acento(texto)) if len(p) > 1]
    notas = []
    for n in m.de_tipo("comando"):
        d = lambda k: sem_acento(n["dados"].get(k, {}).get("valor", ""))
        nome = sem_acento(n["nome"])
        medio = f"{d('sinonimos')} {d('nome_en')} {d('frase')} {n['id']}"
        longo = f"{d('passos')} {d('para_que_serve')} {d('como_pensar')} {d('grupo')}"
        nota = 0
        for p in palavras:
            nota += 10 if p == nome else 6 if p in nome else 4 if p in medio else 1 if p in longo else -3
        if nota > 0:
            notas.append((nota, n))
    notas.sort(key=lambda x: -x[0])
    return [n for _, n in notas[:maximo]]


def comandos_que_usam(m, id_motor):
    """Sobe do motor até os comandos: {id do comando: caminho de funções}."""
    achados, fila, vistos = {}, [(id_motor, [])], {id_motor}
    while fila:
        x, caminho = fila.pop(0)
        for l in m.chegam[x]:
            if l["tipo"] != "usa" or l["de"] in vistos or l["de"] not in m.nos:
                continue
            vistos.add(l["de"])
            if m.nos[l["de"]]["tipo"] == "comando":
                achados[l["de"]] = caminho
            else:
                fila.append((l["de"], [m.nos[l["de"]]["nome"]] + caminho))
    return achados
