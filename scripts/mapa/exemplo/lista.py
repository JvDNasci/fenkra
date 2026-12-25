"""Lista de compras na linha de comando: o programa pequeno que prova o mapa em outro software."""
import json
from pathlib import Path

COMANDOS = {}


def comando(nome, grupo, dica):
    def marca(f):
        COMANDOS[nome] = f
        return f

    return marca


def ler(arquivo):
    p = Path(arquivo)
    return json.loads(p.read_text(encoding="utf-8")) if p.is_file() else []


def gravar(arquivo, itens):
    Path(arquivo).write_text(json.dumps(itens, ensure_ascii=False), encoding="utf-8")


# decisão 0001: a quantidade soma quando o item já existe
@comando("adicionar", grupo="Editar", dica="Põe um item na lista")
def adicionar(arquivo, item: str, quantidade: int = 1):
    if quantidade < 1:
        raise ValueError("a quantidade precisa ser 1 ou mais")
    itens = ler(arquivo)
    for i in itens:
        if i["item"] == item:
            i["quantidade"] += quantidade
            break
    else:
        itens.append({"item": item, "quantidade": quantidade})
    gravar(arquivo, itens)
    return itens


@comando("tirar", grupo="Editar", dica="Tira um item da lista")
def tirar(arquivo, item: str):
    itens = ler(arquivo)
    ficam = [i for i in itens if i["item"] != item]
    if len(ficam) == len(itens):
        raise ValueError("o item não está na lista")
    gravar(arquivo, ficam)
    return ficam


@comando("mostrar", grupo="Ver", dica="Mostra a lista em ordem")
def mostrar(arquivo):
    return sorted(ler(arquivo), key=lambda i: i["item"])
