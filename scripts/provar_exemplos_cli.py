#!/usr/bin/env python3
# SPDX-License-Identifier: LGPL-2.1-or-later
"""Roda os três exemplos de exemplos/cli com um fenkra-cli pronto e confere o que saiu.

uso: python scripts/provar_exemplos_cli.py CAMINHO/fenkra-cli [--saida DIR]

As contas dos valores esperados estão em exemplos/cli/README.md. Sai com código 1 se algo não bater.
"""
import argparse
import json
import math
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

EXEMPLOS = Path(__file__).resolve().parent.parent / "exemplos" / "cli"
PI = math.pi

CHAPA = (80 * 60 - 2 * PI * 4.5 ** 2) * 8
PARAFUSO = PI * 6.5 ** 2 * 8 + PI * 4 ** 2 * 25 - math.sqrt(3) / 2 * 6 ** 2 * 4
PLANIFICADA = 100 + 2 * (PI / 2 * (2 + 0.44 * 2) + 40)

CASOS = {
    "quadro_soldado": {
        "base": "quadro",
        "step": "quadro.step",
        "volume": (444 * 1800 + 2 * 80 * 80 * 8, 1.0),
        "caixa": [880, 80, 528],
        "vistas": 4,
        "cotas": [880, 528],
        "tabelas": {"Lista de corte": None, "Lista de solda": 4},
        "solda": [160, 160, 40, 40],
    },
    "suporte_chapa": {
        "base": "suporte",
        "step": "suporte.step",
        "volume": (100 * 60 * 2 - 4 * PI * 4.5 ** 2 * 2 + 2 * (PI / 4 * (4 ** 2 - 2 ** 2) * 60 + 40 * 2 * 60), 2.0),
        "caixa": [108, 60, 44],
        "vistas": 5,
        "cotas": [108, PLANIFICADA],
        "tabelas": {"Tabela de dobras": 2},
        "extra": ["suporte_corte_laser.dxf", "suporte_corte_laser.dwg"],
    },
    "montagem_parafusos": {
        "base": "uniao",
        "step": "uniao.step",
        "volume": (2 * CHAPA + 2 * PARAFUSO, 1.0),
        "caixa": [80, 60, 33],
        "vistas": 4,
        "cotas": [80],
        "tabelas": {"Lista de materiais": None},
    },
}


def pedido(comando, **args):
    return json.dumps({"comando": comando, "args": args}, ensure_ascii=False)


def rodar(cli, nome, caso, pasta):
    falhas = []
    linhas = (EXEMPLOS / f"{nome}.jsonl").read_text(encoding="utf-8").splitlines()
    linhas = [l for l in linhas if l.strip()]
    linhas.append(pedido("exportar_desenho", arquivo=f"{caso['base']}.dwg"))
    if nome == "suporte_chapa":
        linhas.append(pedido("exportar", arquivo="suporte_corte_laser.dwg"))
    linhas.append(pedido("topologia", arquivo=caso["step"], secoes=["caixa", "massa"]))
    comandos = [json.loads(l)["comando"] for l in linhas]
    p = subprocess.run([cli, "--pasta", str(pasta), "servir"], input=("\n".join(linhas) + "\n").encode("utf-8"), capture_output=True, timeout=180)
    if p.returncode:
        return [f"saiu com código {p.returncode}: {p.stderr.decode(errors='replace')[-500:]}"]
    respostas = []
    for l in p.stdout.decode("utf-8", errors="replace").splitlines():
        try:
            respostas.append(json.loads(l))
        except ValueError:
            falhas.append(f"saída que não é JSON: {l[:200]!r}")
    if len(respostas) != len(comandos):
        return falhas + [f"{len(respostas)} respostas para {len(comandos)} pedidos"]
    ultimo = {}
    for c, r in zip(comandos, respostas):
        if not r.get("ok"):
            falhas.append(f"{c}: {json.dumps(r, ensure_ascii=False)[:400]}")
            continue
        res = r.get("resultado") or {}
        if isinstance(res, dict) and res.get("status") not in (None, "ok"):
            falhas.append(f"{c}: status {res.get('status')}: {json.dumps(res, ensure_ascii=False)[:300]}")
        ultimo[c] = res
    if falhas:
        return falhas

    arquivos = [f"{caso['base']}.{e}" for e in ("pdf", "svg", "dxf", "dwg")] + [caso["step"]] + caso.get("extra", [])
    marcas = {".pdf": b"%PDF", ".dwg": b"AC10"}
    for a in arquivos:
        f = pasta / a
        if not f.is_file() or f.stat().st_size == 0:
            falhas.append(f"{a}: não gravado ou vazio")
        elif not f.read_bytes()[:8].startswith(marcas.get(f.suffix, b"")):
            falhas.append(f"{a}: cabeçalho errado")

    topo = ultimo["topologia"]
    esperado, tol = caso["volume"]
    volume = topo["massa"]["volume"]
    if abs(volume - esperado) > tol:
        falhas.append(f"volume {volume:.2f} em vez de {esperado:.2f} mm³")
    caixa = [b - a for a, b in zip(topo["caixa"]["min"], topo["caixa"]["max"])]
    if any(abs(a - b) > 0.01 for a, b in zip(caixa, caso["caixa"])):
        falhas.append(f"caixa {[round(x, 3) for x in caixa]} em vez de {caso['caixa']}")

    det = ultimo["detalhar"]
    if len(det["vistas"]) != caso["vistas"]:
        falhas.append(f"vistas {det['vistas']}: esperadas {caso['vistas']}")
    valores = [c["valor"] for c in det["cotas"]]
    for v in caso["cotas"]:
        if not any(abs(x - v) < 0.05 for x in valores):
            falhas.append(f"falta a cota {v:.3f}: {valores}")
    tabelas = {t["tabela"]: len(t["linhas"]) for t in det["tabelas"]}
    for t, n in caso["tabelas"].items():
        if not tabelas.get(t) or (n is not None and tabelas[t] != n):
            falhas.append(f"tabela '{t}': {tabelas}")
    conf = det["conferencia"]
    if conf["fora_da_folha"] or conf["sobrepostos"] or conf["baloes_errados"] or conf["sem_balao"] or det["avisos"]:
        falhas.append(f"folha com problema: {conf} avisos {det['avisos']}")

    itens = [l[0] for t in det["tabelas"] if t["tabela"] in ("Lista de corte", "Lista de materiais") for l in t["linhas"]]
    for b in det.get("baloes_itens", []):
        if b not in itens:
            falhas.append(f"balão {b} sem linha na lista {itens}")
    for ext, padrao in ((".pdf", r"\((.*)\) Tj ET"), (".svg", r"<text[^>]*>(.*)</text>"), (".dxf", r"(?m)^ *1\r?\n(.*)$")):
        conteudo = (pasta / (caso["base"] + ext)).read_bytes().decode("latin-1")
        ruins = [t for t in re.findall(padrao, conteudo) if "?" in t]
        if ruins:
            falhas.append(f"{ext} com letra trocada por '?': {ruins[:4]}")

    if "solda" in caso:
        s = ultimo["lista_de_solda"]
        obtido = [l["comprimento"] for l in s["linhas"]]
        if len(obtido) != len(caso["solda"]) or any(abs(a - b) > 0.01 for a, b in zip(obtido, caso["solda"])):
            falhas.append(f"solda {obtido} em vez de {caso['solda']}")
        if abs(s["comprimento_soldado_total"] - sum(caso["solda"])) > 0.01:
            falhas.append(f"total soldado {s['comprimento_soldado_total']}")
        if any(l["folga"] > 0.01 for l in s["linhas"]):
            falhas.append(f"folga onde as faces se tocam: {s['linhas']}")
    if not falhas:
        print(f"    volume {volume:.1f} mm³ ({volume * 7850e-9:.3f} kg em aço), {len(valores)} cotas, {len(det['vistas'])} vistas, tabelas {tabelas}")
    return falhas


def main():
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    a.add_argument("cli", help="caminho do executável fenkra-cli")
    a.add_argument("--saida", help="pasta onde deixar os arquivos (padrão: temporária)")
    o = a.parse_args()
    if not Path(o.cli).is_file():
        sys.exit(f"executável não encontrado: {o.cli}")
    cli = str(Path(o.cli).resolve())
    for s in (sys.stdout, sys.stderr):
        s.reconfigure(encoding="utf-8", errors="replace")
    base = Path(o.saida) if o.saida else Path(tempfile.mkdtemp(prefix="fenkra-exemplos-"))
    # cada rodada em pasta nova: o fenkra-cli não sobrescreve
    base = base / time.strftime("%H%M%S")
    ruim = 0
    for nome, caso in CASOS.items():
        pasta = base / nome
        pasta.mkdir(parents=True, exist_ok=False)
        inicio = time.monotonic()
        try:
            falhas = rodar(cli, nome, caso, pasta)
        except Exception as e:  # resposta com formato inesperado conta como falha, e os outros seguem
            falhas = [f"{type(e).__name__}: {e}"]
        print(f"{'FALHOU' if falhas else 'ok'}  {nome}  {time.monotonic() - inicio:.1f} s")
        for f in falhas:
            print(f"    {f}")
        ruim += bool(falhas)
    print(f"arquivos em {base}")
    sys.exit(1 if ruim else 0)


if __name__ == "__main__":
    main()
