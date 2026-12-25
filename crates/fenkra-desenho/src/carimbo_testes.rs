// SPDX-License-Identifier: LGPL-2.1-or-later
// Testes do B602. O DXF é montado aqui mesmo: nada de arquivo de terceiros.

use super::*;
use crate::modelo_folha::ModeloFolha;
use crate::source::Models;
use crate::{layout, Dir, Drawing, Source, Table, TableKind, ViewKind};
use fenkra_core::Id;

struct Dxf {
    escala: f64,
    unidade: i32,
    blocos: String,
    corpo: String,
}

fn par(s: &mut String, c: i32, v: impl std::fmt::Display) {
    s.push_str(&format!("{c}\n{v}\n"));
}

impl Dxf {
    /// `escala`: unidades do arquivo por milímetro de folha.
    fn novo(unidade: i32, escala: f64) -> Self {
        Dxf { escala, unidade, blocos: String::new(), corpo: String::new() }
    }
    fn linha(&mut self, a: [f64; 2], b: [f64; 2], camada: &str) {
        let k = self.escala;
        for (c, v) in [(0, "LINE".to_string()), (8, camada.into()), (10, (a[0] * k).to_string()), (20, (a[1] * k).to_string()), (11, (b[0] * k).to_string()), (21, (b[1] * k).to_string())] {
            par(&mut self.corpo, c, v);
        }
    }
    fn caixa(&mut self, lo: [f64; 2], hi: [f64; 2], camada: &str) {
        self.linha(lo, [hi[0], lo[1]], camada);
        self.linha([hi[0], lo[1]], hi, camada);
        self.linha(hi, [lo[0], hi[1]], camada);
        self.linha([lo[0], hi[1]], lo, camada);
    }
    fn texto(&mut self, p: [f64; 2], h: f64, t: &str) {
        let k = self.escala;
        for (c, v) in [(0, "TEXT".to_string()), (8, "TEXTO".into()), (10, (p[0] * k).to_string()), (20, (p[1] * k).to_string()), (40, (h * k).to_string()), (1, t.into())] {
            par(&mut self.corpo, c, v);
        }
    }
    /// Inserção de um bloco com um atributo preenchido em cada lugar.
    fn atributos(&mut self, lista: &[([f64; 2], f64, &str, &str)]) {
        let k = self.escala;
        for (c, v) in [(0, "INSERT"), (8, "TEXTO"), (2, "SELO"), (66, "1"), (10, "0"), (20, "0")] {
            par(&mut self.corpo, c, v);
        }
        for (p, h, etiqueta, valor) in lista {
            for (c, v) in [(0, "ATTRIB".to_string()), (8, "TEXTO".into()), (10, (p[0] * k).to_string()), (20, (p[1] * k).to_string()), (40, (h * k).to_string()), (1, valor.to_string()), (2, etiqueta.to_string())] {
                par(&mut self.corpo, c, v);
            }
        }
        par(&mut self.corpo, 0, "SEQEND");
    }
    fn bytes(&self) -> Vec<u8> {
        let mut s = String::new();
        for (c, v) in [(0, "SECTION"), (2, "HEADER"), (9, "$INSUNITS")] {
            par(&mut s, c, v);
        }
        par(&mut s, 70, self.unidade);
        for (c, v) in [(0, "ENDSEC"), (0, "SECTION"), (2, "TABLES"), (0, "TABLE"), (2, "LAYER")] {
            par(&mut s, c, v);
        }
        for (nome, cor, peso) in [("BORDA", "7", "70"), ("TEXTO", "5", "25")] {
            for (c, v) in [(0, "LAYER"), (2, nome), (62, cor), (6, "Continuous"), (370, peso)] {
                par(&mut s, c, v);
            }
        }
        for (c, v) in [(0, "ENDTAB"), (0, "ENDSEC"), (0, "SECTION"), (2, "BLOCKS"), (0, "BLOCK"), (2, "SELO"), (10, "0"), (20, "0"), (0, "ENDBLK"), (0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")] {
            par(&mut s, c, v);
        }
        s.push_str(&self.blocos);
        s.push_str(&self.corpo);
        for (c, v) in [(0, "ENDSEC"), (0, "EOF")] {
            par(&mut s, c, v);
        }
        s.into_bytes()
    }
}

/// Carimbo de 180 × 40 mm com o canto inferior esquerdo em `o`.
fn carimbo(d: &mut Dxf, o: [f64; 2]) {
    let p = |x: f64, y: f64| [o[0] + x, o[1] + y];
    d.caixa(p(0., 0.), p(180., 40.), "BORDA");
    for y in [10., 20., 30.] {
        d.linha(p(0., y), p(180., y), "BORDA");
    }
    d.linha(p(90., 0.), p(90., 30.), "BORDA");
    d.atributos(&[(p(2., 33.), 3.5, "TITLE", "PLACA VELHA"), (p(2., 23.), 3., "DWG_NO", "000"), (p(92., 3.), 3., "XPTO", "abc")]);
    d.texto(p(92., 23.), 3., "{{material}}");
    d.texto(p(1., 17.), 2., "ESCALA");
    d.texto(p(91., 17.), 2., "Massa:");
    d.texto(p(1., 7.), 2., "DATA");
}

/// Folha A3 com moldura 20/10 e o carimbo no canto.
fn folha_a3(unidade: i32, escala: f64) -> Vec<u8> {
    let mut d = Dxf::novo(unidade, escala);
    d.caixa([0., 0.], [420., 297.], "BORDA");
    d.caixa([20., 10.], [410., 287.], "BORDA");
    carimbo(&mut d, [230., 10.]);
    d.bytes()
}

fn campo<'a>(a: &'a Arte, prop: &str) -> &'a CampoArte {
    a.campos.iter().find(|c| c.propriedade == prop).unwrap_or_else(|| panic!("sem campo {prop}: {:?}", a.campos.iter().map(|c| &c.propriedade).collect::<Vec<_>>()))
}

fn dentro(c: Caixa, f: Caixa) -> bool {
    c.0[0] >= f.0[0] - 1e-6 && c.0[1] >= f.0[1] - 1e-6 && c.1[0] <= f.1[0] + 1e-6 && c.1[1] <= f.1[1] + 1e-6
}

#[test]
fn importa_a_folha_com_formato_escala_camadas_e_margens() {
    let i = importar(&folha_a3(4, 1.), "Meu", &Opcoes::default()).unwrap();
    let m = &i.modelo;
    assert_eq!((m.formato, m.retrato, i.escala), (Format::A3, false, 1.));
    assert_eq!(m.margens, Margens { esquerda: 20., direita: 10., cima: 10., baixo: 10. });
    let a = m.arte.as_ref().unwrap();
    assert!(a.inteira && (a.largura - 420.).abs() < 1e-6);
    let borda = a.camada("BORDA").unwrap();
    assert_eq!(borda.estilo.espessura, Some(0.7));
    assert_eq!(a.camada("TEXTO").unwrap().estilo.cor, Some([0, 0, 255]));
    // o carimbo é o que sobra dentro da moldura, no canto
    assert_eq!(a.carimbo, ([230., 10.], [410., 50.]));
    assert_eq!(m.caixa_do_bloco([420., 297.]), ([230., 10.], [410., 50.]));
}

#[test]
fn polegada_e_desenho_em_escala_saem_no_mesmo_lugar() {
    let mm = importar(&folha_a3(4, 1.), "a", &Opcoes::default()).unwrap().modelo.arte.unwrap();
    // 1 pol = 25,4 mm: o arquivo em polegadas tem os números divididos por 25,4
    let pol = importar(&folha_a3(1, 1. / 25.4), "b", &Opcoes::default()).unwrap();
    assert_eq!((pol.modelo.formato, pol.escala), (Format::A3, 25.4));
    let a = pol.modelo.arte.unwrap();
    assert!((a.campos[0].caixa.0[0] - mm.campos[0].caixa.0[0]).abs() < 0.01 && (a.campos[0].altura - mm.campos[0].altura).abs() < 0.01);
    // sem unidade e desenhado 10 vezes maior que o papel: 0,1 mm por unidade
    let dez = importar(&folha_a3(0, 10.), "c", &Opcoes::default()).unwrap();
    assert_eq!((dez.modelo.formato, dez.escala), (Format::A3, 0.1));
    assert!(dez.avisos.iter().any(|a| a.0.starts_with("Escala deduzida")), "{:?}", dez.avisos);
}

#[test]
fn formatos_pelo_tamanho_em_pe_deitado_e_alongado() {
    assert_eq!(formato_de(1189., 841.), Some((Format::A0, false, [0., 0.])));
    assert_eq!(formato_de(210., 297.), Some((Format::A4, true, [0., 0.])));
    assert_eq!(formato_de(1051., 297.), Some((Format::A4x5, false, [0., 0.])));
    // A3 sem a margem de 20/10/10/10
    assert_eq!(formato_de(390., 277.), Some((Format::A3, false, [20., 10.])));
    assert_eq!(formato_de(180., 40.), None);
    let p = Format::personalizado(300., 900.);
    assert_eq!(p.size(), [900., 300.]);
}

#[test]
fn reconhece_atributo_marca_e_rotulo_com_a_confianca_de_cada_um() {
    let i = importar(&folha_a3(4, 1.), "Meu", &Opcoes::default()).unwrap();
    let a = i.modelo.arte.as_ref().unwrap();
    for (p, conf, ligado) in [("{descricao}", Confianca::Alta, true), ("{codigo}", Confianca::Alta, true), ("{material}", Confianca::Alta, true), ("{escala}", Confianca::Media, false), ("{massa}", Confianca::Media, false), ("{data}", Confianca::Media, false), ("{xpto}", Confianca::Baixa, false)] {
        let c = campo(a, p);
        assert_eq!((c.confianca, c.ligado), (conf, ligado), "{p}");
    }
    // cada campo fica dentro da sua caixa do carimbo (canto em 230,10)
    assert!(dentro(campo(a, "{descricao}").caixa, ([230., 40.], [410., 50.])));
    assert!(dentro(campo(a, "{material}").caixa, ([320., 30.], [410., 40.])));
    // abaixo do rótulo "ESCALA" (linha de base em 27), sem encostar nele
    let e = campo(a, "{escala}").caixa;
    assert!(dentro(e, ([230., 20.], [320., 27.])), "{e:?}");
    assert!(dentro(campo(a, "{massa}").caixa, ([320., 20.], [410., 27.])));
    assert!(dentro(campo(a, "{data}").caixa, ([230., 10.], [320., 17.])));
    // os rótulos continuam no desenho; a marca vira amostra
    assert!(a.textos.iter().any(|t| t.texto == "ESCALA") && !a.textos.iter().any(|t| t.texto.contains("{{")));
}

#[test]
fn preenche_so_o_que_esta_ligado_e_o_que_nao_esta_mostra_o_original() {
    let mut m = importar(&folha_a3(4, 1.), "Meu", &Opcoes::default()).unwrap().modelo;
    let mut d = Drawing::new("Suporte do motor", Format::A4);
    let folha = d.sheets[0].id;
    d.aplicar_modelo(folha, m.clone());
    assert_eq!(d.sheets[0].format, Format::A3);
    let textos = |d: &Drawing| -> Vec<String> {
        layout::sheet(d, folha, &mut Models::new(None))
            .into_iter()
            .filter_map(|i| match i.prim {
                layout::Prim::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    };
    let t = textos(&d);
    assert!(t.contains(&"Suporte do motor".to_string()) && !t.contains(&"PLACA VELHA".to_string()), "{t:?}");
    assert!(t.contains(&"abc".to_string()), "campo sem ligar mostra o que estava: {t:?}");
    assert!(!t.contains(&"1:1".to_string()), "sugestão média não entra sozinha");
    let a = m.arte.as_mut().unwrap();
    assert_eq!(a.ligar(Confianca::Media), 3);
    d.atualizar_modelo(m);
    let t = textos(&d);
    assert!(t.contains(&"1:1".to_string()) && t.contains(&crate::today()), "{t:?}");
    // o documento grava e volta igual
    let volta = Drawing::from_json(&d.to_json()).unwrap();
    assert_eq!(volta.modelos, d.modelos);
    assert_eq!(textos(&volta), textos(&d));
}

#[test]
fn texto_longo_encolhe_quebra_e_corta_sem_passar_da_caixa() {
    let cabe = |e: &Encaixe, w: f64, h: f64| e.linhas.iter().all(|l| largura_texto(l, e.altura) <= w + 1e-9) && e.alto() <= h + 1e-9;
    let curto = encaixar("Eixo", 40., 8., 3.5, ALTURA_MINIMA);
    assert_eq!((curto.altura, curto.cortado), (3.5, false));
    let medio = encaixar("Suporte do motor traseiro", 40., 4., 3.5, ALTURA_MINIMA);
    assert!(medio.altura < 3.5 && medio.altura >= ALTURA_MINIMA && !medio.cortado && cabe(&medio, 40., 4.), "{medio:?}");
    let duas = encaixar("Suporte do motor traseiro com reforço lateral soldado", 40., 8., 3.5, ALTURA_MINIMA);
    assert!(duas.linhas.len() > 1 && !duas.cortado && cabe(&duas, 40., 8.), "{duas:?}");
    let longo = encaixar(&"Suporte do motor ".repeat(20), 40., 8., 3.5, ALTURA_MINIMA);
    assert!(longo.cortado && longo.linhas.last().unwrap().ends_with('…') && cabe(&longo, 40., 8.), "{longo:?}");
    let uma = encaixar(&"A".repeat(200), 20., 1., 3.5, ALTURA_MINIMA);
    assert!(uma.cortado && cabe(&uma, 20., 1.), "{uma:?}");
    // o campo ligado avisa
    let mut m = importar(&folha_a3(4, 1.), "x", &Opcoes::default()).unwrap().modelo;
    let a = m.arte.as_mut().unwrap();
    let mut v = std::collections::HashMap::new();
    v.insert("descricao".to_string(), "palavra ".repeat(80));
    let i = a.campos.iter().position(|c| c.propriedade == "{descricao}").unwrap();
    assert_eq!(a.cortados(&v), vec![i]);
}

#[test]
fn so_o_carimbo_encosta_na_moldura() {
    let mut d = Dxf::novo(4, 1.);
    carimbo(&mut d, [1000., 500.]);
    let m = importar(&d.bytes(), "selo", &Opcoes::default()).unwrap().modelo;
    let a = m.arte.as_ref().unwrap();
    assert!(!a.inteira && (a.largura - 180.).abs() < 1e-6 && (a.altura - 40.).abs() < 1e-6);
    // A3 deitado: moldura direita em 410, baixo em 10
    assert_eq!(m.caixa_do_bloco([420., 297.]), ([230., 10.], [410., 50.]));
}

#[test]
fn modelo_vai_e_volta_pelo_arquivo() {
    let m = importar(&folha_a3(4, 1.), "Cliente", &Opcoes::default()).unwrap().modelo;
    let pasta = std::env::temp_dir().join(format!("fenkra_b602_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let p = pasta.join(crate::modelo_folha::nome_de_arquivo(&m.nome));
    m.gravar(&p).unwrap();
    assert_eq!(ModeloFolha::ler(&p).unwrap(), m);
    assert!(m.to_json().contains("\"fenkra_modelo_folha\": 2"));
    std::fs::write(&p, &m.to_json()[..200]).unwrap();
    assert!(ModeloFolha::ler(&p).unwrap_err().contains("estragado"));
    std::fs::remove_dir_all(&pasta).ok();
}

#[test]
fn arquivo_estragado_e_recusado_com_motivo() {
    let inteiro = folha_a3(4, 1.);
    let o = Opcoes::default();
    assert!(importar(&inteiro[..inteiro.len() / 2], "x", &o).unwrap_err().contains("incompleto"));
    assert!(importar(b"isto nao e um DXF\nEOF\n", "x", &o).is_err());
    assert!(importar(b"", "x", &o).is_err());
    assert!(importar(&Dxf::novo(4, 1.).bytes(), "x", &o).unwrap_err().contains("não tem linhas"));
    let mut d = Dxf::novo(4, 1.);
    d.linha([0., 0.], [f64::INFINITY, 1.], "A");
    assert!(importar(&d.bytes(), "x", &o).unwrap_err().contains("impossíveis"));
}

#[test]
fn folha_no_espaco_de_papel_vale_e_campo_manual_substitui_o_texto() {
    let mut d = Dxf::novo(4, 1.);
    d.linha([0., 0.], [5000., 5000.], "MODELO");
    for (a, b) in [([0., 0.], [180., 0.]), ([0., 40.], [180., 40.]), ([0., 0.], [0., 40.]), ([180., 0.], [180., 40.])] {
        for (c, v) in [(0, "LINE".to_string()), (67, "1".into()), (8, "BORDA".into()), (10, a[0].to_string()), (20, a[1].to_string()), (11, b[0].to_string()), (21, b[1].to_string())] {
            par(&mut d.corpo, c, v);
        }
    }
    for (c, v) in [(0, "TEXT"), (67, "1"), (8, "TEXTO"), (10, "5"), (20, "5"), (40, "3"), (1, "Oficina")] {
        par(&mut d.corpo, c, v);
    }
    let mut m = importar(&d.bytes(), "p", &Opcoes::default()).unwrap().modelo;
    let a = m.arte.as_mut().unwrap();
    assert!((a.largura - 180.).abs() < 1e-6, "o espaço do modelo ficou de fora: {}", a.largura);
    assert!(a.campos.is_empty());
    let i = a.campo_manual([8., 6.]);
    assert!(a.textos.is_empty() && a.campos[i].amostra.as_ref().unwrap().texto == "Oficina");
    assert_eq!(a.campo_manual([8., 6.]), i, "clicar de novo escolhe o mesmo");
    a.remover_campo(i);
    assert_eq!(a.textos.len(), 1);
}

/// Aceite do B602: o mesmo carimbo em DXF preenche folhas de três peças, trocar a propriedade
/// atualiza a folha e o estilo de tabela guardado se aplica em outro desenho numa chamada.
#[test]
fn um_carimbo_preenche_tres_pecas_e_acompanha_a_propriedade() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let inicio = std::time::Instant::now();
    let mut m = importar(&folha_a3(4, 1.), "Oficina", &Opcoes::default()).unwrap().modelo;
    m.arte.as_mut().unwrap().ligar(Confianca::Media);
    assert!(inicio.elapsed().as_secs() < 60);
    let pasta = std::env::temp_dir().join(format!("fenkra_b602_tres_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let mut peca = fenkra_solidos::example_document();
    let textos = |d: &Drawing| -> Vec<String> {
        // Models novo: lê o arquivo do disco, como ao atualizar o desenho
        let mut mm = Models::new(Some(pasta.clone()));
        layout::sheet(d, d.sheets[0].id, &mut mm).into_iter().filter_map(|i| match i.prim {
            layout::Prim::Text { text, .. } => Some(text),
            _ => None,
        }).collect()
    };
    let mut desenhos = vec![];
    for (i, pn) in ["PN-001", "PN-002", "PN-003"].iter().enumerate() {
        peca.props.pn = (*pn).into();
        std::fs::write(pasta.join(format!("p{i}.fkp")), peca.to_json()).unwrap();
        let mut d = Drawing::new(&format!("Peça {i}"), Format::A3);
        let s = d.sheets[0].id;
        d.add_view(s, Source { path: format!("p{i}.fkp"), display_state: String::new(), hidden: vec![] }, ViewKind::Standard(Dir::Frente), [150., 180.], 1.);
        d.aplicar_modelo(s, m.clone());
        let t = textos(&d);
        // código e descrição vêm da peça, não digitados
        assert!(t.contains(&pn.to_string()) && t.contains(&"Placa base".to_string()), "{pn}: {t:?}");
        desenhos.push(d);
    }
    peca.props.pn = "PN-002-B".into();
    std::fs::write(pasta.join("p1.fkp"), peca.to_json()).unwrap();
    let t = textos(&desenhos[1]);
    assert!(t.contains(&"PN-002-B".to_string()) && !t.contains(&"PN-002".to_string()), "{t:?}");
    // estilo de tabela: guardado num desenho, aplicado em outro
    let tabela = |id| Table { id, sheet: Id(1), kind: TableKind::Holes, source: Source { path: "p0.fkp".into(), display_state: String::new(), hidden: vec![] }, pos: [0., 0.], level: Default::default(), cfg: Default::default() };
    let mut origem = tabela(Id(2));
    origem.cfg.dividir = 4;
    let arquivo = pasta.join("furos.fktabela");
    crate::tabela::EstiloTabela::de("Furos da oficina", &origem).gravar(&arquivo).unwrap();
    let mut destino = tabela(Id(3));
    assert!(crate::tabela::EstiloTabela::ler(&arquivo).unwrap().aplicar(&mut destino));
    assert_eq!(destino.cfg.dividir, 4);
    let _ = std::fs::remove_dir_all(pasta);
}
