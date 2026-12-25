# SPDX-License-Identifier: LGPL-2.1-or-later
"""Leitor leve de Rust e C++ para os adaptadores: funções, braços de `match`, tipos, chamadas e testes.

Não é um compilador. Trabalha no texto com cadeias e comentários apagados (mesmo tamanho, mesmas
posições), então uma chave dentro de um texto não engana a leitura. O que ele não resolve com certeza,
não devolve.
"""
import re
from bisect import bisect_right
from collections import Counter, defaultdict
from functools import cached_property

_TEXTO = r'b?r(?P<h>#*)"(?:.|\n)*?"(?P=h)|b?"(?:[^"\\]|\\(?:.|\n))*"|b?\'(?:\\[^\n\']{1,9}|\\\'|[^\'\\\n])\''
_COMENTARIO = r"//[^\n]*|/\*(?:.|\n)*?\*/"
_AMBOS = re.compile(f"(?P<c>{_COMENTARIO})|{_TEXTO}")
_BRANCO = re.compile(r"[^\n]")
_FN = re.compile(r"\bfn\s+(\w+)")
_CPP = re.compile(r"^(?!\s|#|\}|using|namespace|struct|class|return|else|if|for|while)[\w:<>,&*\s]+?\b(\w+)\s*\(", re.M)
_CHAMADA = re.compile(r"(?P<ponto>\.\s*)?(?P<cam>(?:\w+::)*)(?P<nome>\w+)\s*(?:::<[^<>()]*(?:<[^<>]*>[^<>()]*)?>)?\(")
_ATE = {}
PALAVRAS = {"if", "match", "while", "for", "return", "Some", "Ok", "Err", "None", "Box", "Vec", "vec", "matches", "let", "in", "move", "fn", "as", "loop"}


# métodos da biblioteca padrão: o nome igual no projeto não quer dizer que a chamada é dele
DA_LINGUAGEM = set("""is_empty len max min push pop iter iter_mut into_iter map filter clone get get_mut insert remove contains contains_key extend
    abs sqrt sin cos tan atan2 to_string into from parse trim split join first last next take replace unwrap expect or_else and_then ok_or
    ok_or_else map_err unwrap_or unwrap_or_else unwrap_or_default collect fold sum any all find position retain sort sort_by dedup swap clear
    entry keys values lines chars bytes as_str as_ref as_mut to_vec concat copied cloned zip rev enumerate chain skip min_by max_by total_cmp
    powi powf floor ceil round clamp signum dot cross length normalize starts_with ends_with find_map flat_map flatten default new write read
    lock borrow borrow_mut drain truncate text add show ui label button x y center size width height""".split())


class Funcao:
    __slots__ = ("fonte", "nome", "pos", "ini", "fim", "tipo", "teste")

    def __init__(self, fonte, nome, pos, ini, fim, tipo, teste):
        self.fonte, self.nome, self.pos, self.ini, self.fim, self.tipo, self.teste = fonte, nome, pos, ini, fim, tipo, teste

    @property
    def linha(self):
        return self.fonte.linha(self.pos)

    @property
    def completo(self):
        return f"{self.tipo}::{self.nome}" if self.tipo else self.nome

    @property
    def chave(self):
        return f"{self.fonte.rel}#{self.completo}"


class Fonte:
    def __init__(self, raiz, rel):
        self.rel = rel
        self.texto = (raiz / rel).read_text(encoding="utf-8", errors="replace")
        self.crate = rel.split("/")[1] if rel.startswith("crates/") else ""
        self.modulo = rel.rsplit("/", 1)[-1].rsplit(".", 1)[0]
        if self.modulo == "mod":
            self.modulo = rel.split("/")[-2]
        self.de_teste = "/tests/" in rel or bool(re.search(r"(_tests?|_testes?|/testes?\w*|/demo_\w+|_demo)\.rs$", rel))

    @cached_property
    def linhas(self):
        return [0] + [m.end() for m in re.finditer("\n", self.texto)]

    def linha(self, pos):
        return bisect_right(self.linhas, pos)

    def texto_da_linha(self, n):
        ini = self.linhas[n - 1]
        fim = self.texto.find("\n", ini)
        return self.texto[ini : fim if fim >= 0 else None]

    @cached_property
    def masc(self):
        """O texto sem cadeias nem comentários, com as mesmas posições."""
        return _AMBOS.sub(lambda m: _BRANCO.sub(" ", m.group()), self.texto)

    @cached_property
    def pares(self):
        """Posição de cada abertura -> posição do fechamento, para (), [] e {}."""
        pilha, pares = [], {}
        for m in re.finditer(r"[()\[\]{}]", self.masc):
            c = m.group()
            if c in "([{":
                pilha.append((c, m.start()))
            else:
                abre = {")": "(", "]": "[", "}": "{"}[c]
                while pilha and pilha[-1][0] != abre:
                    pilha.pop()
                if pilha:
                    pares[pilha.pop()[1]] = m.start()
        return pares

    def ate(self, pos, alvos, limite=None):
        """Primeira posição de um dos `alvos` no mesmo nível de `pos`, ou -1 se o nível fecha antes."""
        limite = limite or len(self.masc)
        rx = _ATE.setdefault(alvos, re.compile(f"[(){{}}\\[\\]{re.escape(alvos)}]"))
        i = pos
        while True:
            m = rx.search(self.masc, i, limite)
            if not m:
                return -1
            c = m.group()
            if c in alvos:
                return m.start()
            if c in ")]}":
                return -1
            i = self.pares.get(m.start(), limite) + 1

    def partes(self, ini, fim):
        """Divide por vírgula no nível de cima: os argumentos de uma chamada, os itens de uma lista."""
        out, i = [], ini
        while i < fim:
            j = self.ate(i, ",", fim)
            j = fim if j < 0 else j
            if self.masc[i:j].strip() or self.texto[i:j].strip():
                out.append((i, j))
            i = j + 1
        return out

    @cached_property
    def impls(self):
        out = []
        for m in re.finditer(r"^[ \t]*(?:unsafe\s+)?impl\b([^{;]*)\{", self.masc, re.M):
            alvo = m.group(1).split(" for ")[-1].split(" where ")[0]
            alvo = re.sub(r"<[^<>]*>", "", re.sub(r"<[^<>]*>", "", alvo)).strip()
            nome = re.findall(r"\w+", alvo)
            ini = m.end() - 1
            out.append((ini, self.pares.get(ini, len(self.masc)), nome[-1] if nome else ""))
        return out

    @cached_property
    def _faixas_de_teste(self):
        return [(m.end() - 1, self.pares.get(m.end() - 1, len(self.masc))) for m in re.finditer(r"#\[cfg\((?:all\()?test[^\]]*\]\s*(?:pub(?:\(\w+\))?\s+)?mod\s+\w+\s*\{", self.masc)]

    @cached_property
    def funcoes(self):
        testes = {self.masc.find("fn", m.end()) for m in re.finditer(r"#\[test\]", self.masc)}
        out = []
        for m in _FN.finditer(self.masc):
            i = self.ate(m.end(), "{;")
            if i < 0:
                continue
            fim = self.pares.get(i, i) if self.masc[i] == "{" else i
            tipo = next((t for a, b, t in reversed(self.impls) if a < m.start() < b), "")
            em_teste = self.de_teste or any(a < m.start() < b for a, b in self._faixas_de_teste)
            out.append(Funcao(self, m.group(1), m.start(), i, fim, tipo, "teste" if m.start() in testes else "apoio" if em_teste else ""))
        return out

    def funcao_em(self, pos):
        """A função mais de dentro que contém a posição."""
        k = bisect_right(self._inicios, pos) - 1
        while k >= 0:  # as funções vêm em ordem; a de fora só fica alguns passos atrás
            f = self.funcoes[k]
            if f.fim >= pos:
                return f
            if not self.masc[self.linhas[self.linha(f.pos) - 1]].isspace() and not f.tipo:
                return None
            k -= 1
        return None

    @cached_property
    def _inicios(self):
        return [f.pos for f in self.funcoes]

    def funcao(self, nome, tipo=None):
        return next((f for f in self.funcoes if f.nome == nome and tipo in (None, f.tipo) and not f.teste), None)

    def bracos(self, padrao, ini=0, fim=None):
        """Braços de `match` cujo padrão casa com a expressão regular: (posição, início e fim do corpo)."""
        fim = fim or len(self.masc)
        for m in re.compile(padrao).finditer(self.masc, ini, fim):
            b = self.braco(m.end(), fim)
            if b:
                yield m.start(), *b

    def braco(self, pos, fim=None):
        """Corpo do braço de `match` em cujo padrão está `pos`, ou None se ali não é um padrão."""
        i, masc, fim = pos, self.masc, fim or len(self.masc)
        while i < fim and not masc.startswith("=>", i):  # sai dos parênteses do padrão até achar a seta
            c = masc[i]
            if c in "([{":
                i = self.pares.get(i, fim)
            elif c in "]};" or (c == "=" and masc[i + 1] != "=" and masc[i - 1] not in "=!<>."):
                return None
            i += 1
        if i >= fim:
            return None
        j = _pula(masc, i + 2, fim)
        if j < fim and masc[j] == "{":
            return j, self.pares.get(j, fim)
        k = self.ate(j, ",", fim)
        if k < 0:  # último braço sem vírgula: vai até fechar o match
            k = j
            while k < fim and masc[k] not in ")]}":
                k = self.pares.get(k, fim) + 1 if masc[k] in "([{" else k + 1
        return j, k

    def bloco_do_if(self, pos):
        """Corpo do `if` em cuja condição está `pos`, ou None."""
        ini = max(self.masc.rfind(c, 0, pos) for c in ";{}") + 1
        if not re.search(r"\bif\b", self.masc[ini:pos]):
            return None
        i = pos
        while i < len(self.masc) and self.masc[i] not in "{;":
            i = self.pares.get(i, i) + 1 if self.masc[i] in "([" else i + 1
        return (i, self.pares.get(i, i)) if i < len(self.masc) and self.masc[i] == "{" else None

    def cadeias(self, ini, fim):
        """Textos entre aspas no trecho: (posição, valor), sem os dos comentários."""
        out, limpo = [], self.texto
        for m in _AMBOS.finditer(limpo, ini, fim):
            if m.group("c") is None and m.group().startswith('"'):
                out.append((m.start(), desescapar(m.group()[1:-1])))
        return out

    def doc_antes(self, pos):
        """Comentário `///` logo acima de uma posição, pulando atributos."""
        n = self.linha(pos) - 1
        partes = []
        while n > 0:
            t = self.texto_da_linha(n).strip()
            if t.startswith("///"):
                partes.append(t[3:].strip())
            elif not t.startswith("#["):
                break
            n -= 1
        return " ".join(reversed(partes))

    @cached_property
    def _usos(self):
        return " ".join(re.findall(r"\buse\s+([^;]+);", self.masc))

    def importa(self, fn):
        """`use` do arquivo que traz a função pelo nome, ou tudo (`::*`) do módulo ou do crate dela."""
        if re.search(rf"\b{fn.nome}\b", self._usos):
            return True
        return any(re.search(rf"\b{re.escape(x)}::(?:\{{[^}}]*)?\*", self._usos) for x in (fn.fonte.modulo, fn.fonte.crate.replace("-", "_"), "super"))

    @cached_property
    def apelidos(self):
        """`use a::b as c;` -> {c: [(posição, 'a::b')]}, na ordem do arquivo."""
        d = {}
        for m in re.finditer(r"\buse\s+((?:\w+::)*\w+)\s+as\s+(\w+)\s*;", self.masc):
            d.setdefault(m.group(2), []).append((m.start(), m.group(1)))
        return d

    @cached_property
    def cabecalho(self):
        return " ".join(l.strip()[3:].strip() for l in self.texto.splitlines()[:60] if l.strip().startswith("//!"))


def desescapar(s):
    s = re.sub(r"\\\n\s*", "", s)
    return s.replace('\\"', '"').replace("\\n", " ").replace("\\t", " ").replace("\\\\", "\\")


class ProjetoRust:
    def __init__(self, raiz, padroes):
        self.raiz, self._chamadas = raiz, {}
        rels = sorted({p.relative_to(raiz).as_posix() for pad in padroes for p in raiz.glob(pad) if p.is_file() and "target" not in p.parts})
        self.fontes = {r: Fonte(raiz, r) for r in rels}
        self.rust = {r: f for r, f in self.fontes.items() if r.endswith(".rs")}
        self.cpp = {r: f for r, f in self.fontes.items() if not r.endswith(".rs")}

    def fonte(self, rel):
        return self.fontes.get(rel)

    @cached_property
    def dependencias(self):
        """crate -> crates do projeto de que ele depende, direta ou indiretamente."""
        direta = {}
        for c in self.raiz.glob("crates/*/Cargo.toml"):
            nome = c.parent.name
            direta[nome] = {d for d in re.findall(r"^([\w-]+)\s*(?:\.workspace)?\s*=", c.read_text(encoding="utf-8"), re.M) if (self.raiz / "crates" / d).is_dir()}
        todas = {}
        for nome in direta:
            vistos, fila = set(), [nome]
            while fila:
                for d in direta.get(fila.pop(), ()):
                    if d not in vistos:
                        vistos.add(d)
                        fila.append(d)
            todas[nome] = vistos
        return todas

    @cached_property
    def por_nome(self):
        d = defaultdict(list)
        for f in self.rust.values():
            for fn in f.funcoes:
                if not fn.teste:
                    d[fn.nome].append(fn)
        return d

    @cached_property
    def testes(self):
        return [fn for f in self.rust.values() for fn in f.funcoes if fn.teste == "teste"]

    @cached_property
    def variantes_citadas(self):
        """`Enum::Variante` -> onde aparece no código: [(fonte, início, fim)]."""
        d = defaultdict(list)
        for f in self.rust.values():
            for m in re.finditer(r"\b([A-Z]\w*)::([A-Z]\w*)\b", f.masc):
                d[f"{m.group(1)}::{m.group(2)}"].append((f, m.start(), m.end()))
        return d

    @cached_property
    def vezes_chamada(self):
        """Quantas vezes cada nome de função é chamado: os muito chamados são utilitários."""
        c = Counter()
        for f in self.rust.values():
            c.update(re.findall(r"(\w+)\s*\(", f.masc))
        return c

    def resolver(self, caminho, nome, metodo, de, receptor=""):
        """A função chamada, ou None quando há dúvida."""
        if nome in PALAVRAS:
            return None
        alcanca = self.dependencias.get(de.fonte.crate, set()) | {de.fonte.crate}
        cand = [f for f in self.por_nome.get(nome, []) if f.fonte.crate in alcanca]
        if not cand:
            return None
        partes = [p for p in caminho.split("::") if p]
        if partes:
            dono = partes[-1]
            if dono in ("self", "Self", "super", "crate"):
                c = [f for f in cand if f.fonte is de.fonte] or [f for f in cand if f.fonte.crate == de.fonte.crate and not f.tipo]
            elif dono[0].isupper():
                c = [f for f in cand if f.tipo == dono]
            else:
                crate = next((p.replace("_", "-") for p in partes if p.startswith("fenkra_")), None)
                c = [f for f in cand if f.fonte.modulo == dono and not f.tipo]
                c = [f for f in c if f.fonte.crate == (crate or de.fonte.crate)] or c
                if not c and crate:
                    c = [f for f in cand if f.fonte.crate == crate and not f.tipo]
        elif metodo and receptor == "self":
            c = [f for f in cand if f.tipo == de.tipo and f.fonte.crate == de.fonte.crate]
        elif metodo:
            if nome in DA_LINGUAGEM:
                return None
            c = [f for f in cand if f.tipo]
            if len({f.tipo for f in c}) > 1:
                return None
        else:
            # sem caminho: ou é do mesmo arquivo, ou está num `use` dele
            c = [f for f in cand if f.fonte is de.fonte and not f.tipo] or [f for f in cand if not f.tipo and de.fonte.importa(f)]
            if len({f.fonte.rel for f in c}) > 1:
                return None
        if not c:
            return None
        if len({f.fonte.rel for f in c}) > 1 and len(c) > 2:
            return None
        # versão de verdade e versão vazia (sem o kernel): fica a de corpo maior
        return max(c, key=lambda f: f.fim - f.ini)

    def chamadas(self, fonte, ini, fim, de=None):
        """Funções do projeto chamadas no trecho, na ordem, sem repetir."""
        k = (fonte.rel, ini, fim)
        if k not in self._chamadas:
            self._chamadas[k] = self._ler_chamadas(fonte, ini, fim, de)
        return self._chamadas[k]

    def _ler_chamadas(self, fonte, ini, fim, de):
        de = de or fonte.funcao_em(ini)
        if de is None:
            return []
        vistos, out = set(), []
        for m in _CHAMADA.finditer(fonte.masc, ini, fim):
            nome = m.group("nome")
            if nome in PALAVRAS or nome[0].isupper():
                continue
            if fonte.masc[max(0, m.start() - 3) : m.start()].endswith("fn "):
                continue
            receptor = ""
            if m.group("ponto"):
                r = re.search(r"(\w+)\s*$", fonte.masc[max(0, m.start() - 60) : m.start()])
                receptor = r.group(1) if r else ""
            cam = m.group("cam")
            if cam:  # `use crate::sketch_relimita as rl;` dentro da função: vale o apelido mais próximo acima
                prim = cam.split("::")[0]
                ap = [a for a in fonte.apelidos.get(prim, ()) if a[0] < m.start()]
                cam = ap[-1][1] + cam[len(prim):] if ap else cam
            f = self.resolver(cam, nome, bool(m.group("ponto")), de, receptor)
            if f and f.chave not in vistos and f.pos != de.pos:
                vistos.add(f.chave)
                out.append((f, m.start()))
        return out

    @cached_property
    def _por_caminho(self):
        """(módulo, nome) -> chamadas escritas como `modulo::nome(`, fora de teste."""
        d = Counter()
        for f in self.rust.values():
            if not f.de_teste:
                d.update(re.findall(r"\b(\w+)::(\w+)\s*\(", f.masc))
        return d

    def vezes(self, fn):
        """Quantas chamadas `fn` tem. Nome repetido (`criar`, `comecar`) conta só as do módulo dela."""
        livre = "::" not in fn.completo
        if not livre or len([x for x in self.por_nome.get(fn.nome, []) if not x.teste]) < 2:
            return self.vezes_chamada[fn.nome]
        no_arquivo = len(re.findall(rf"(?<!fn )(?<![\w:.]){fn.nome}\s*\(", fn.fonte.masc))
        return self._por_caminho[(fn.fonte.modulo.split("::")[-1], fn.nome)] + no_arquivo

    # ---------------------------------------------------------------- tipos

    @cached_property
    def tipos(self):
        """nome -> [(fonte, posição do nome, 'struct'|'enum', início, fim)] fora de teste."""
        d = defaultdict(list)
        for f in self.rust.values():
            if f.de_teste:
                continue
            for m in re.finditer(r"\b(struct|enum)\s+(\w+)(?:<[^{;(]*>)?\s*\{", f.masc):
                ini = m.end() - 1
                d[m.group(2)].append((f, m.start(), m.group(1), ini, f.pares.get(ini, ini)))
        return d

    def tipo(self, nome, crate=None):
        c = self.tipos.get(nome, [])
        c = [t for t in c if t[0].crate == crate] or c
        return c[0] if c else None

    def campos(self, fonte, ini, fim):
        """Campos `nome: Tipo` entre chaves: (nome, tipo, comentário, posição)."""
        out = []
        for a, b in fonte.partes(ini + 1, fim):
            m = re.compile(r"(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*").search(fonte.masc, a, b)
            if m:
                tipo = re.sub(r"\s+", " ", fonte.masc[m.end() : b]).strip()
                out.append((m.group(1), tipo, fonte.doc_antes(m.start(1)), m.start(1)))
        return out

    def variantes(self, fonte, ini, fim):
        """Variantes de um enum: (nome, posição, início e fim do conteúdo ou None)."""
        out = []
        for a, b in fonte.partes(ini + 1, fim):
            m = re.compile(r"(?:#\[[^\]]*\]\s*)*([A-Z]\w*)").match(fonte.masc, _pula(fonte.masc, a, b), b)
            if m:
                abre = next((i for i in range(m.end(1), b) if fonte.masc[i] in "({"), None)
                out.append((m.group(1), m.start(1), abre, fonte.pares.get(abre) if abre else None))
        return out

    # ---------------------------------------------------------------- C++

    @cached_property
    def funcoes_cpp(self):
        d = {}
        for f in self.cpp.values():
            for m in _CPP.finditer(f.masc):
                abre = m.end() - 1
                fecha = f.pares.get(abre)
                if not fecha:
                    continue
                r = re.compile(r"\s*(?:const)?\s*(?:noexcept)?\s*\{").match(f.masc, fecha + 1)
                if r:
                    ini = r.end() - 1
                    d.setdefault(m.group(1), Funcao(f, m.group(1), m.start(1), ini, f.pares.get(ini, ini), "", ""))
        return d


def _pula(masc, a, b):
    while a < b and masc[a].isspace():
        a += 1
    return a
