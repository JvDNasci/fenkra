"""Ponto de entrada das famílias desenhadas em 3D.

Cada módulo chama `p.peca(nome, cena, ...)`, que projeta a cena e troca o desenho daquele nome.
O que é 2D (seta chapada, cursor, sinal de mais) entra por B, R, b e r, já em coordenadas da grade.
"""
from icones2 import chapa, estrutural, montagem, outras, planos, solidos, superficies


class Prancheta:
    def __init__(self, ic, g):
        self.ic, self.g = ic, g

    def peca(self, nome, c, B="", R="", b="", r="", pb=(), pr=(), fr=None, sem_cheio=False, **enquadre):
        d = c.render(**enquadre)
        if sem_cheio:
            d["fb"] = d["fr"] = ""
        self.g.I.pop(nome, None)
        self.ic(nome, B=d["B"] + B, R=d["R"] + R, b=d["b"] + b, r=d["r"] + r, pb=tuple(d["pb"]) + tuple(pb),
                pr=tuple(d["pr"]) + tuple(pr), fb=d["fb"] + self.g.fechados(B),
                fr=d["fr"] + (self.g.fechados(R) if fr is None else fr))


def desenhar(ic, g):
    p = Prancheta(ic, g)
    for modulo in (solidos, chapa, estrutural, superficies, planos, montagem, outras):
        modulo.desenhar(p, g)
