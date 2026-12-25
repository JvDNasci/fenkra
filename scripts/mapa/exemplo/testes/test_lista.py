import tempfile
import unittest
from pathlib import Path

from lista import adicionar, mostrar, tirar


class Lista(unittest.TestCase):
    def setUp(self):
        self.arquivo = Path(tempfile.mkdtemp()) / "lista.json"

    def test_adicionar_soma_a_quantidade(self):
        adicionar(self.arquivo, "café", 1)
        self.assertEqual(adicionar(self.arquivo, "café", 2), [{"item": "café", "quantidade": 3}])

    def test_tirar_o_que_nao_existe_avisa(self):
        with self.assertRaises(ValueError):
            tirar(self.arquivo, "café")

    def test_mostrar_em_ordem(self):
        adicionar(self.arquivo, "pão")
        adicionar(self.arquivo, "café")
        self.assertEqual([i["item"] for i in mostrar(self.arquivo)], ["café", "pão"])
