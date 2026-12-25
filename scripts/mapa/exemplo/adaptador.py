"""Adaptador do exemplo: lê um programa Python pela árvore do próprio Python (`ast`).

É o modelo para outro software. Um adaptador só precisa de duas funções:
  registrados(raiz, config) -> [(id, nome, "arquivo:linha")]   rápida, usada por `conferir`
  coletar(raiz, config)     -> Mapa                            lê tudo
"""
import ast
import re

from nucleo import Mapa, chave, codigo, dado


def _comandos(raiz):
    """Cada função marcada com `@comando("nome", grupo=..., dica=...)`."""
    for arq in sorted(raiz.glob("*.py")):
        if arq.name == "adaptador.py":
            continue
        texto = arq.read_text(encoding="utf-8")
        for f in ast.parse(texto).body:
            for d in getattr(f, "decorator_list", ()):
                if isinstance(d, ast.Call) and getattr(d.func, "id", "") == "comando":
                    yield arq.relative_to(raiz).as_posix(), texto.splitlines(), f, d


def registrados(raiz, config):
    return [("comando:" + chave(d.args[0].value), d.args[0].value, f"{rel}:{d.lineno}") for rel, _, _, d in _comandos(raiz)]


def coletar(raiz, config):
    m = Mapa(config["nome"])
    por_grupo = {}
    funcoes = {}
    for arq in sorted(raiz.glob("*.py")):
        if arq.name != "adaptador.py":
            for f in ast.parse(arq.read_text(encoding="utf-8")).body:
                if isinstance(f, ast.FunctionDef):
                    funcoes[f.name] = (arq.relative_to(raiz).as_posix(), f)
    for arq in sorted((raiz / "docs" / "decisoes").glob("[0-9]*.md")):
        titulo = arq.read_text(encoding="utf-8").splitlines()[0]
        m.no(f"decisao:{arq.name[:4]}", "decisao", titulo.lstrip("# "), codigo(arq.relative_to(raiz).as_posix(), 1, titulo))

    for rel, linhas, f, d in _comandos(raiz):
        aqui = lambda x, ancora="": codigo(rel, x.lineno, ancora)
        nome = d.args[0].value
        extra = {k.arg: k.value.value for k in d.keywords}
        o = aqui(d, nome)
        id_ = m.no("comando:" + chave(nome), "comando", nome, o, frase=dado(extra["dica"], o), abre=dado(f.name, aqui(f, f.name)), grupo=dado(extra["grupo"], o))
        m.liga(m.no("bancada:" + chave(extra["grupo"]), "bancada", extra["grupo"], o), "abre", id_)
        por_grupo.setdefault(extra["grupo"], []).append(id_)
        for a in f.args.args:
            tipo = ast.unparse(a.annotation) if a.annotation else "sem tipo"
            m.liga(id_, "usa", m.no(f"campo:{nome}.{a.arg}", "campo", a.arg, aqui(a, a.arg), tipo=dado(tipo, aqui(a, a.arg))))
        for x in (y for parte in f.body for y in ast.walk(parte)):
            if isinstance(x, ast.Call) and getattr(x.func, "id", "") in funcoes:
                onde, g = funcoes[x.func.id]
                m.liga(id_, "usa", m.no("motor:" + g.name, "motor", g.name, codigo(onde, g.lineno, g.name)))
            if isinstance(x, ast.Raise) and isinstance(x.exc, ast.Call) and x.exc.args:
                t = x.exc.args[0]
                m.liga(id_, "produz", m.no("erro:" + chave(t.value), "erro", t.value, aqui(t, t.value)))
        # as decisões citadas no comentário logo acima do comando
        for n in re.findall(r"decisão (\d{4})", linhas[d.lineno - 2]):
            m.liga(id_, "decidido_em", f"decisao:{n}")
        for arq in sorted((raiz / "testes").glob("test_*.py")):
            for t in ast.walk(ast.parse(arq.read_text(encoding="utf-8"))):
                if isinstance(t, ast.FunctionDef) and t.name.startswith("test_") and any(isinstance(x, ast.Name) and x.id == f.name for x in ast.walk(t)):
                    m.liga(id_, "testado_por", m.no("teste:" + t.name, "teste", t.name, codigo(arq.relative_to(raiz).as_posix(), t.lineno, t.name)))
    for ids in por_grupo.values():
        for a in ids:
            for b in ids:
                m.liga(a, "irmao", b, "mesmo grupo")
    return m
