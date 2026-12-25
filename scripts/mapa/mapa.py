# SPDX-License-Identifier: LGPL-2.1-or-later
"""Mapa funcional: a documentação do programa em fichas ligadas.

    python -I scripts/mapa/mapa.py ver "Filete"          ficha do comando e as vizinhas
    python -I scripts/mapa/mapa.py buscar arredondar     comandos por palavra ou sinônimo
    python -I scripts/mapa/mapa.py irmaos "Filete"       comandos parecidos, com o motivo
    python -I scripts/mapa/mapa.py quem-usa shell_t      comandos e funções que dependem de uma função
    python -I scripts/mapa/mapa.py gerar                 refaz o mapa e a página
    python -I scripts/mapa/mapa.py conferir              falha se algo ficou velho, errado ou sem ficha
    python -I scripts/mapa/mapa.py nova <comando>        abre o rascunho da ficha escrita à mão
    python -I scripts/mapa/mapa.py carimbar <comando>    diz que a ficha escrita foi relida

Serve a qualquer programa que tenha `docs/mapa/projeto.json`: use `--projeto <pasta>`.
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import nucleo  # noqa: E402
import pagina  # noqa: E402


def um_comando(m, texto):
    achados = nucleo.achar(m, texto)
    if not achados:
        perto = nucleo.buscar(m, texto, 5)
        dica = "; parecidos: " + ", ".join(f"{n['nome']} [{n['id'][8:]}]" for n in perto) if perto else ""
        raise SystemExit(f"não encontrado: {texto}{dica}")
    return achados


def ver(proj, a):
    m = proj.atual()
    achados = um_comando(m, a.texto)
    linhas = nucleo.ficha(m, achados[0])
    if len(achados) > 1:
        linhas = linhas[: nucleo.MAX_LINHAS]
        linhas.append("Outros com esse nome: " + ", ".join(f"{n['nome']} [{n['id'][8:]}]" for n in achados[1:7]))
    print("\n".join(linhas))


def buscar(proj, a):
    achados = nucleo.buscar(proj.atual(), a.texto)
    for n in achados:
        print(f"{n['nome']:<24} [{n['id'][8:]}]  {n['dados'].get('frase', {}).get('valor', '')}")
    if not achados:
        raise SystemExit(f"não encontrado: {a.texto}")


def irmaos(proj, a):
    m = proj.atual()
    n = um_comando(m, a.texto)[0]
    v = m.vizinhos(n["id"], "irmao")
    print(f"{n['nome']} [{n['id'][8:]}]: {len(v)} irmãos")
    for x, nota in v:
        print(f"  {x['nome']:<24} [{x['id'][8:]}]  {nota}  {nucleo.onde(x)}")


def quem_usa(proj, a):
    m = proj.atual()
    nome = a.texto.split("::")[-1].strip("()")
    linhas = []
    for n in [n for n in m.de_tipo("motor") if n["nome"].split("::")[-1] == nome]:
        cs = nucleo.comandos_que_usam(m, n["id"])
        linhas.append(f"{n['nome']}  {nucleo.onde(n)}: {len(cs)} comandos")
        for c, caminho in list(cs.items())[:20]:
            linhas.append(f"  {m.nos[c]['nome']} [{c[8:]}]" + (f"  por {' > '.join(caminho)}" if caminho else ""))
        if len(cs) > 20:
            linhas.append(f"  ... e mais {len(cs) - 20}")
    if hasattr(proj.adaptador, "chamadores"):
        defs, chama, testes = proj.adaptador.chamadores(proj.raiz, proj.config, nome)
        linhas += [f"definida em  {d}" for d in defs]
        linhas += [f"chamada por  {c}" for c in chama[:20]]
        if len(chama) > 20:
            linhas.append(f"... e mais {len(chama) - 20} chamadas")
        if testes:
            linhas.append(f"e {testes} chamadas em testes")
    if not linhas:
        raise SystemExit(f"não encontrado: {nome}")
    print("\n".join(linhas))


def gerar(proj, a):
    m = proj.montar()
    proj.mapa_json.write_text(m.texto(), encoding="utf-8", newline="\n")
    proj.pagina_html.write_text(pagina.montar(m), encoding="utf-8", newline="\n")
    comandos = {n["id"][8:] for n in m.de_tipo("comando")}
    escritas = {n["id"][8:] for n in m.de_tipo("comando") if n["dados"]["ficha"]["valor"] == "escrita"}
    pend = proj.ler_pendentes()
    novos = comandos - escritas - pend
    # a lista de pendentes só encolhe sozinha; crescer é decisão de quem roda
    ficam = (pend & comandos) - escritas | (novos if a.aceitar_pendentes else set())
    if ficam != pend:
        proj.gravar_pendentes(ficam)
    print(f"{len(comandos)} comandos, {len(m.nos)} nós, {len(m.ligacoes)} ligações; {len(escritas)} fichas escritas, {len(ficam)} pendentes")
    print(f"mapa: {proj.mapa_json}\npágina: {proj.pagina_html}")
    for av in m.avisos:
        print("aviso:", av)
    if novos and not a.aceitar_pendentes:
        print(f"{len(novos)} comandos novos sem ficha escrita: {', '.join(sorted(novos)[:12])}")
        print("escreva com `nova <comando>`, ou rode `gerar --aceitar-pendentes` para deixar para depois")


def conferir(proj, a):
    m = proj.ler_mapa()
    if m is None:
        raise SystemExit("mapa não gerado (ou de outra versão do esquema): rode gerar")
    erros = nucleo.conferir(proj, m)
    for e in erros[:60]:
        print("ERRO", e)
    if len(erros) > 60:
        print(f"... e mais {len(erros) - 60}")
    nao = sum(d["origem"]["de"] == "nao_encontrado" and k != "ficha" for n in m.nos.values() for k, d in n["dados"].items())
    print(f"{len(m.de_tipo('comando'))} comandos, {len(m.nos)} nós, {len(proj.ler_pendentes())} fichas pendentes, {nao} dados não encontrados, {len(erros)} erros")
    if erros:
        raise SystemExit(1)


def nova(proj, a):
    m = proj.atual()
    n = um_comando(m, a.texto)[0]
    arq = proj.fichas / f"{n['id'][8:]}.md"
    if arq.exists():
        raise SystemExit(f"já existe: {arq}")
    d = lambda k: n["dados"].get(k, {}).get("valor", "")
    proj.fichas.mkdir(parents=True, exist_ok=True)
    arq.write_text(
        f"# {n['nome']}\ncomando: {n['id'][8:]}\nirmaos:\ndecisoes:\n\n## Para que serve\n\n## Como pensar\n\n## Passos\n{d('passos')}\n\n## Quando dá errado\n\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"{arq}\nescreva as quatro partes e rode: carimbar {n['id'][8:]}")


def carimbar(proj, a):
    m = proj.montar()
    alvo = "todas" if a.texto == "todas" else um_comando(m, a.texto)[0]["id"]
    feitas = nucleo.carimbar(proj, m, alvo)
    print(f"{len(feitas)} fichas carimbadas" + (": " + ", ".join(f[8:] for f in feitas) if feitas else ""))


def main(argv=None):
    for saida in (sys.stdout, sys.stderr):
        if hasattr(saida, "reconfigure"):
            saida.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--projeto", default=Path(__file__).resolve().parents[2], help="pasta do programa (padrão: este repositório)")
    s = p.add_subparsers(dest="cmd", required=True, metavar="ação")
    for nome, f in (("ver", ver), ("buscar", buscar), ("irmaos", irmaos), ("quem-usa", quem_usa), ("nova", nova), ("carimbar", carimbar)):
        x = s.add_parser(nome)
        x.add_argument("texto", help="nome, id ou função" if nome != "carimbar" else "comando, ou `todas`")
        x.set_defaults(f=f)
    x = s.add_parser("gerar")
    x.add_argument("--aceitar-pendentes", action="store_true", help="anota em pendentes.txt os comandos novos sem ficha escrita")
    x.set_defaults(f=gerar)
    s.add_parser("conferir").set_defaults(f=conferir)
    a = p.parse_args(argv)
    a.f(nucleo.Projeto(a.projeto), a)


if __name__ == "__main__":
    main()
