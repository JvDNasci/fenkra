# SPDX-License-Identifier: LGPL-2.1-or-later
"""Testes do mapa: python -I scripts/mapa/testes.py

Usam o projeto de exemplo, copiado para uma pasta temporária. A classe Fenkra lê o repositório de verdade.
"""
import contextlib
import io
import json
import re
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

AQUI = Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
import mapa  # noqa: E402
import nucleo  # noqa: E402
import pagina  # noqa: E402
import rust  # noqa: E402


def rodar(*args):
    """Roda a linha de comando e devolve (código de saída, texto)."""
    s = io.StringIO()
    with contextlib.redirect_stdout(s):
        try:
            mapa.main([str(a) for a in args])
            return 0, s.getvalue()
        except SystemExit as e:
            return (e.code if isinstance(e.code, int) else 1), s.getvalue() + (e.code if isinstance(e.code, str) else "")


class Exemplo(unittest.TestCase):
    """O motor genérico, num programa Python que não tem nada do Fenkra."""

    def setUp(self):
        self.raiz = Path(tempfile.mkdtemp()) / "exemplo"
        shutil.copytree(AQUI / "exemplo", self.raiz)
        self.p = ("--projeto", self.raiz)
        rodar(*self.p, "gerar", "--aceitar-pendentes")

    def tearDown(self):
        shutil.rmtree(self.raiz.parent, ignore_errors=True)

    def trocar(self, rel, a, b):
        arq = self.raiz / rel
        t = arq.read_text(encoding="utf-8")
        self.assertIn(a, t)
        arq.write_text(t.replace(a, b, 1), encoding="utf-8", newline="\n")

    def conferir(self):
        return rodar(*self.p, "conferir")

    def test_em_dia_passa(self):
        cod, t = self.conferir()
        self.assertEqual(cod, 0, t)

    def test_ver_mostra_a_ficha_e_as_vizinhas(self):
        _, t = rodar(*self.p, "ver", "adicionar")
        for parte in ("Para que serve", "quantidade: int  lista.py:", "a quantidade precisa ser 1 ou mais", "test_adicionar_soma", "0001 Somar", "tirar [tirar]"):
            self.assertIn(parte, t)
        self.assertIn("ficha pendente", rodar(*self.p, "ver", "tirar")[1])

    def test_buscar_irmaos_e_quem_usa(self):
        self.assertIn("[mostrar]", rodar(*self.p, "buscar", "ordem")[1])
        self.assertIn("[tirar]", rodar(*self.p, "irmaos", "adicionar")[1])
        t = rodar(*self.p, "quem-usa", "gravar")[1]
        self.assertIn("2 comandos", t)
        self.assertNotIn("mostrar", t)
        self.assertEqual(rodar(*self.p, "ver", "inexistente")[0], 1)

    def test_comando_novo_sem_ficha_falha(self):
        with (self.raiz / "lista.py").open("a", encoding="utf-8") as f:
            f.write('\n\n@comando("limpar", grupo="Editar", dica="Apaga tudo")\ndef limpar(arquivo):\n    gravar(arquivo, [])\n')
        cod, t = self.conferir()
        self.assertEqual(cod, 1)
        self.assertIn("comando sem ficha: limpar", t)
        rodar(*self.p, "gerar")
        self.assertIn("comando novo sem ficha escrita: limpar", self.conferir()[1])
        rodar(*self.p, "gerar", "--aceitar-pendentes")
        self.assertEqual(self.conferir()[0], 0)

    def test_linha_que_mudou_falha_e_gerar_conserta(self):
        self.trocar("lista.py", "COMANDOS = {}", "\n\nCOMANDOS = {}")
        cod, t = self.conferir()
        self.assertEqual(cod, 1)
        self.assertIn("não tem mais", t)
        rodar(*self.p, "gerar")
        self.assertEqual(self.conferir()[0], 0)

    def test_arquivo_que_sumiu_falha(self):
        (self.raiz / "docs/decisoes/0001-somar-quantidade.md").unlink()
        self.assertIn("arquivo não existe: docs/decisoes/0001", self.conferir()[1])

    def test_ficha_velha_falha_ate_carimbar(self):
        self.trocar("lista.py", "quantidade: int = 1", "quantidade: float = 1")
        rodar(*self.p, "gerar")
        cod, t = self.conferir()
        self.assertEqual(cod, 1)
        self.assertIn("ficha velha, mudou campos", t)
        rodar(*self.p, "carimbar", "adicionar")
        rodar(*self.p, "gerar")
        self.assertEqual(self.conferir()[0], 0)

    def test_ficha_incompleta_e_citacao_errada_falham(self):
        self.trocar("docs/mapa/fichas/adicionar.md", "vale 1.", "vale 1. Veja lista.py:9999")
        self.trocar("docs/mapa/fichas/adicionar.md", "## Como pensar", "## Outra parte")
        t = self.conferir()[1]
        self.assertIn("cita lista.py:9999", t)
        self.assertIn("falta a parte 'como pensar'", t)

    def test_ver_refaz_o_mapa_sozinho(self):
        self.trocar("lista.py", "Tira um item da lista", "Remove um item")
        self.assertIn("Remove um item", rodar(*self.p, "ver", "tirar")[1])

    def test_irmaos_escritos_a_mao(self):
        (self.raiz / "docs/mapa/irmaos.txt").write_text("mexem na lista: adicionar, mostrar\nerrado: adicionar, nada\n", encoding="utf-8")
        self.assertIn("mexem na lista", rodar(*self.p, "irmaos", "mostrar")[1])
        rodar(*self.p, "gerar")
        self.assertIn("nada não existe", self.conferir()[1])

    def test_nova_ficha_nasce_e_fica_pendente_ate_escrever(self):
        rodar(*self.p, "nova", "tirar")
        self.assertIn("falta a parte 'para que serve'", self.conferir()[1])

    def test_pagina_unica_sem_rede(self):
        t = (self.raiz / "docs/mapa/mapa.html").read_text(encoding="utf-8")
        self.assertIsNone(re.search(r"(src|href)=|@import|url\(|fetch\(", t))
        self.assertNotIn("__DADOS__", t)
        dados = json.loads(re.search(r'id="dados" type="application/json">(.*?)</script>', t, re.S).group(1))
        self.assertEqual(sum(n[1] == "comando" for n in dados["nos"]), 3)


class Esquema(unittest.TestCase):
    def test_recusa_o_que_foge_do_formato(self):
        esquema = json.loads((AQUI / "esquema.json").read_text(encoding="utf-8"))
        m = nucleo.Mapa("x")
        m.no("comando:a", "comando", "A", nucleo.codigo("a.rs", 1, "A"), abre=nucleo.dado("", nucleo.nao_encontrado("sem braço")))
        bom = json.loads(m.texto())
        self.assertEqual(nucleo.validar(bom, esquema), [])
        for estraga in (lambda d: d.update(esquema=99), lambda d: d["nos"][0].update(tipo="outro"), lambda d: d["nos"][0]["dados"]["abre"].pop("origem"), lambda d: d["nos"][0]["origem"].pop("linha")):
            ruim = json.loads(m.texto())
            estraga(ruim)
            self.assertNotEqual(nucleo.validar(ruim, esquema), [])
        with self.assertRaises(ValueError):
            m.no("x", "tipo inventado", "X", nucleo.mao("x"))

    def test_o_mesmo_dado_nao_e_trocado(self):
        m = nucleo.Mapa("x")
        for v in ("primeiro", "segundo"):
            m.no("motor:f", "motor", "f", nucleo.codigo("a.rs", 1), frase=nucleo.dado(v, nucleo.mao("a")))
        self.assertEqual(m.nos["motor:f"]["dados"]["frase"]["valor"], "primeiro")


class LeitorRust(unittest.TestCase):
    CODIGO = '''
// fn comentada() { "=>" }
fn a(x: Kind) {
    match x {
        Kind::Um | Kind::Dois { .. } => { b("texto com { chave"); }
        Kind::Tres => c(),
    }
}
#[cfg(test)]
mod tests { #[test] fn prova() { a(Kind::Um); } }
'''

    def setUp(self):
        d = Path(tempfile.mkdtemp())
        (d / "x.rs").write_text(self.CODIGO, encoding="utf-8")
        self.f = rust.Fonte(d, "x.rs")
        shutil.rmtree(d)

    def test_funcoes_testes_e_comentario(self):
        self.assertEqual([(f.nome, bool(f.teste)) for f in self.f.funcoes], [("a", False), ("prova", True)])

    def test_braco_do_match(self):
        corpo = lambda v: self.f.texto[slice(*self.f.braco(self.CODIGO.index(v) + len(v)))]
        self.assertIn('b("texto', corpo("Kind::Um"))
        self.assertNotIn("c()", corpo("Kind::Dois"))
        self.assertIn("c()", corpo("Kind::Tres"))
        self.assertIsNone(self.f.braco(self.CODIGO.rindex("Kind::Um") + 8))


class Fenkra(unittest.TestCase):
    """O mapa do Fenkra, no código de agora."""

    @classmethod
    def setUpClass(cls):
        cls.proj = nucleo.Projeto(AQUI.parents[1])
        cls.m = cls.proj.montar()

    def dado(self, comando, k):
        return self.m.nos["comando:" + comando]["dados"].get(k, {}).get("valor")

    def nomes(self, comando, ligacao, tipo=None):
        return {n["nome"] for n, _ in self.m.vizinhos("comando:" + comando, ligacao, tipo)}

    def test_leitura_sem_aviso_e_nada_sem_origem(self):
        self.assertEqual(self.m.avisos, [])
        self.assertGreaterEqual(len(self.m.de_tipo("comando")), 380)
        for n in self.m.nos.values():
            for d in n["dados"].values():
                self.assertIn(d["origem"]["de"], ("codigo", "mao", "nao_encontrado"))

    def test_toda_ficha_cabe_em_60_linhas(self):
        for n in self.m.de_tipo("comando"):
            self.assertLess(len(nucleo.ficha(self.m, n)) + 1, 60, n["id"])

    def test_tipos_gravados_conhecidos(self):
        for comando, tipo in {
            "arestas_selecionar": "FeatureKind::Fillet", "chanfro": "FeatureKind::Chamfer", "casca": "FeatureKind::Shell", "espelho": "FeatureKind::Mirror",
            "padrao_linear": "FeatureKind::Pattern", "op_juntar": "RefKind::SurfJoin", "rest_contato": "MateKind::Contact", "junta_revolucao": "JointKind::Revolute",
            "des_cota_h": "DimKind::Horizontal", "r_tangente": "Kind::Tangent", "malha_reparar": "MeshOpKind::Reparar",
        }.items():
            self.assertEqual(self.dado(comando, "documento"), tipo, comando)
        for comando in ("asm_inserir", "sk_circulo", "ocultar"):  # não criam recurso: não pode aparecer um
            self.assertIsNone(self.dado(comando, "documento"), comando)

    def test_motor_chega_ao_kernel(self):
        self.assertIn("Shape::shell_tagged", self.nomes("casca", "usa", "motor"))
        alvo = next(n["id"] for n in self.m.de_tipo("motor") if n["nome"] == "shell_t")
        self.assertIn("comando:casca", nucleo.comandos_que_usam(self.m, alvo))

    def test_irmaos_entre_bancadas(self):
        self.assertIn("Offset", self.nomes("casca", "irmao"))

    def test_so_marca_de_estilo_que_existe(self):
        for n in self.m.de_tipo("estilo"):
            self.assertEqual(n["origem"]["de"], "codigo")


if __name__ == "__main__":
    unittest.main()
