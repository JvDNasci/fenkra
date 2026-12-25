# SPDX-License-Identifier: LGPL-2.1-or-later
"""Página única do mapa: junta `pagina.html` com os dados. Sem rede e sem biblioteca de fora."""
import json
from pathlib import Path


def compactar(m):
    """Os mesmos dados do mapa, com arquivo e nó trocados por número: a página fica com um terço do tamanho."""
    arquivos, indice = {}, {id_: i for i, id_ in enumerate(m.nos)}

    def origem(o):
        if o["de"] == "nao_encontrado":
            return o["motivo"]
        a = arquivos.setdefault(o["arquivo"], len(arquivos))
        return [a, o["linha"]] if o["de"] == "codigo" else [a]

    nos = [[n["id"], n["tipo"], n["nome"], origem(n["origem"]), {k: [d["valor"], origem(d["origem"])] for k, d in n["dados"].items()}] for n in m.nos.values()]
    lig = [[indice[l["de"]], l["tipo"], indice[l["para"]]] + ([l["nota"]] if l.get("nota") else []) for l in m.ligacoes if l["de"] in indice and l["para"] in indice]
    return {"projeto": m.projeto, "arquivos": list(arquivos), "nos": nos, "ligacoes": lig}


def montar(m):
    dados = json.dumps(compactar(m), ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    modelo = (Path(__file__).parent / "pagina.html").read_text(encoding="utf-8")
    return modelo.replace("__PROJETO__", m.projeto).replace("__DADOS__", dados)
