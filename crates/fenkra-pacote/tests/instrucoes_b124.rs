// SPDX-License-Identifier: LGPL-2.1-or-later
//! B124, etapa 1: três passos, lista por passo, peça removida e a página gerada.

use fenkra_core::trabalho::Controle;
use fenkra_core::*;
use fenkra_montagem::display::{Cam, Explosao, ModoPasso, PassoExplosao};
use fenkra_montagem::instrucoes::{AvisoInstrucao, PassoInstrucao};
use fenkra_montagem::{Assembly, NodeKind, Placement};
use fenkra_pacote::instrucoes::{folhas_de_instrucoes, pagina_de_instrucoes, Rotulos};
use std::path::{Path, PathBuf};

fn pasta(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("fenkra_b124_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn bloco(dir: &Path, arquivo: &str, pn: &str, tam: [f64; 2], alto: &str) {
    let mut d = Document::new(arquivo);
    d.props.pn = pn.into();
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        data.add_rect(&mut al, [0., 0.], tam, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(alto.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    std::fs::write(dir.join(format!("{arquivo}.fkp")), d.to_json()).unwrap();
}

/// Base 100 × 60 × 10, quatro pinos de 6 × 6 × 30 e uma tampa em cima.
fn caixa(dir: &Path) -> (Assembly, Id) {
    bloco(dir, "base", "B-1", [100., 60.], "10");
    bloco(dir, "pino", "P-1", [6., 6.], "30");
    bloco(dir, "tampa", "T-1", [100., 60.], "8");
    let mut a = Assembly::new("Caixa");
    let peca = |p: &str| NodeKind::Part { path: format!("{p}.fkp") };
    let em = |x, y, z| Placement { origin: [x, y, z], ..Default::default() };
    let base = a.add_component("Base", peca("base"), em(0., 0., 0.), None);
    let pinos: Vec<Id> = [(4., 4.), (90., 4.), (4., 50.), (90., 50.)].iter().map(|(x, y)| a.add_component("Pino", peca("pino"), em(*x, *y, 10.), None)).collect();
    let tampa = a.add_component("Tampa", peca("tampa"), em(0., 0., 40.), None);
    let sobe = |nome: &str, comps: Vec<Id>, dist| PassoExplosao { nome: nome.into(), comps, modo: ModoPasso::Linear { dir: [0., 0., 1.], dist }, suprimido: false };
    let mut e = Explosao::nova("Abrir");
    e.passos = vec![sobe("Feche a tampa", vec![tampa], 60.), sobe("Coloque os pinos", pinos.clone(), 40.)];
    a.explosoes = vec![e];
    a.instrucoes.passos = ["Apoie a base", "Coloque os pinos", "Feche a tampa"].iter().map(|n| PassoInstrucao { nome: n.to_string(), ..Default::default() }).collect();
    a.por_no_passo(0, &[base]);
    a.por_no_passo(1, &pinos);
    a.por_no_passo(2, &[tampa]);
    a.instrucoes.passos[1].explosao = Some("Abrir".into());
    a.instrucoes.passos[2].explosao = Some("Abrir".into());
    (a, tampa)
}

fn secoes(h: &str) -> Vec<&str> {
    h.split("<section>").skip(1).collect()
}

#[test]
fn tres_passos_com_lista_figura_e_texto_escapado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("pagina");
    let (mut a, _) = caixa(&dir);
    a.instrucoes.titulo = "Caixa <script>alert(1)</script>".into();
    a.instrucoes.passos[1].texto = "Aperte com 10 N·m & confira.\n<img src=x onerror=\"alert(2)\">".into();
    a.instrucoes.passos[2].camera = Some(Cam { target: [50., 30., 40.], yaw: -1.2, pitch: 0.4, dist: 500., ortho: false });
    let h = pagina_de_instrucoes(&a, &dir, &Rotulos::default(), None).unwrap();
    // para conferir com os olhos: FENKRA_SAIDA=<pasta>
    if let Some(p) = std::env::var_os("FENKRA_SAIDA") {
        std::fs::write(Path::new(&p).join("instrucoes.html"), &h).unwrap();
    }
    let s = secoes(&h);
    assert_eq!(s.len(), 4, "a lista geral e três passos");
    // lista por passo: item, nome, PN e a quantidade do passo
    assert!(s[1].contains("<td>1</td><td>Base</td><td>B-1</td><td>1</td>") && !s[1].contains("P-1"));
    assert!(s[2].contains("<td>2</td><td>Pino</td><td>P-1</td><td>4</td>") && !s[2].contains("B-1"));
    assert!(s[3].contains("<td>3</td><td>Tampa</td><td>T-1</td><td>1</td>"));
    // cada passo tem a figura dentro da página, um balão por item e os caminhos da explosão
    assert_eq!(h.matches("src=\"data:image/png;base64,").count(), 3);
    assert_eq!([1, 2, 3].map(|i| s[i].matches("<polyline").count()), [0, 4, 1]);
    assert_eq!([1, 2, 3].map(|i| s[i].matches("<text").count()), [1, 1, 1]);
    // nada da pessoa vira marca, e a página não busca nada fora dela
    assert!(!h.contains("<script") && !h.contains("<img src=x") && h.contains("&lt;script&gt;alert(1)"));
    assert!(h.contains("10 N·m &amp; confira.\n&lt;img src=x onerror=&quot;alert(2)&quot;&gt;"));
    assert!(!h.contains("http://") && !h.contains("https://") && h.contains("default-src 'none'"));
    assert!(!h.contains("class=\"aviso\""), "tudo certo, sem avisos");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn peca_removida_avisa_no_programa_e_na_pagina() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("removida");
    let (mut a, tampa) = caixa(&dir);
    a.delete(tampa);
    let nova = a.add_component("Alça", NodeKind::Part { path: "pino.fkp".into() }, Placement::default(), None);
    assert_eq!(a.conferir_instrucoes(), vec![AvisoInstrucao::ForaDosPassos(vec![nova]), AvisoInstrucao::Sumiu { passo: 2, nome: "Tampa".into() }]);
    let h = pagina_de_instrucoes(&a, &dir, &Rotulos::default(), None).unwrap();
    assert!(h.contains("<li>Peças que não estão em nenhum passo: Alça</li>"), "{}", &h[..h.find("<section>").unwrap()]);
    assert!(h.contains("<li>Passo 3 · Feche a tampa: peça que não está mais na montagem: Tampa</li>"));
    assert!(!secoes(&h)[3].contains("<table>"), "o passo sem peças não inventa lista");
    // arquivo que não abre também aparece no aviso
    std::fs::write(dir.join("pino.fkp"), "{").unwrap();
    assert!(pagina_de_instrucoes(&a, &dir, &Rotulos::default(), None).unwrap().contains("ficou de fora"));
    // cancelar para antes de desenhar
    let c = Controle::novo();
    c.cancelar();
    assert_eq!(pagina_de_instrucoes(&a, &dir, &Rotulos::default(), Some(c)).unwrap_err(), fenkra_pacote::CANCELADO);
    a.instrucoes.passos.clear();
    assert!(pagina_de_instrucoes(&a, &dir, &Rotulos::default(), None).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_figura_usa_a_configuracao_escolhida() {
    use fenkra_core::configuracoes::{Coluna, Linha};
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("config");
    let mut d = Document::new("Barra");
    d.add_param("L", "100", Unit::Comprimento).unwrap();
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        data.add_rect(&mut al, [0., 0.], [10., 10.], false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("L".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d.nova_coluna_config(Coluna::Parametro("L".into()));
    d.tabela.linhas.push(Linha { nome: "Longa".into(), celulas: vec!["200".into()] });
    std::fs::write(dir.join("barra.fkp"), d.to_json()).unwrap();
    let mut a = Assembly::new("Par");
    let p = || NodeKind::Part { path: "barra.fkp".into() };
    a.add_component("Curta", p(), Placement::default(), None);
    let longa = a.add_component("Longa", p(), Placement { origin: [50., 0., 0.], ..Default::default() }, None);
    a.definir_config(longa, "Longa");
    let pac = fenkra_pacote::de_montagem(&a, &dir, &Default::default()).unwrap();
    // 10 × 10 × 100 = 10000 mm³ e 10 × 10 × 200 = 20000 mm³
    let vol = |nome: &str| pac.manifesto["arvore"].as_array().unwrap().iter().find(|e| e["nome"] == nome).unwrap()["atributos"]["volume_mm3"].as_f64().unwrap();
    assert!((vol("Curta") - 10000.).abs() < 1e-3 && (vol("Longa") - 20000.).abs() < 1e-3, "{} {}", vol("Curta"), vol("Longa"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn pdf_vetorial_e_png_por_passo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("folhas");
    let (mut a, _) = caixa(&dir);
    a.instrucoes.titulo = "Montar a caixa".into();
    a.instrucoes.passos[1].texto = "Ponha um pino em cada canto.".into();
    let f = folhas_de_instrucoes(&a, &dir, &Rotulos::default(), None).unwrap();
    // para conferir com os olhos: FENKRA_SAIDA=<pasta>
    if let Some(p) = std::env::var_os("FENKRA_SAIDA") {
        std::fs::write(Path::new(&p).join("instrucoes.pdf"), &f.pdf).unwrap();
        for (i, png) in f.pngs.iter().enumerate() {
            std::fs::write(Path::new(&p).join(format!("passo_{}.png", i + 1)), png).unwrap();
        }
    }
    let t = String::from_utf8_lossy(&f.pdf);
    assert!(t.starts_with("%PDF") && t.contains("/Count 3"), "uma página por passo");
    // vetorial: sem imagem dentro
    assert!(!t.contains("/Subtype /Image"));
    assert_eq!(f.pngs.len(), 3);
    for p in &f.pngs {
        let img = image::load_from_memory(p).unwrap();
        assert_eq!((img.width(), img.height()), (1200, 800));
    }
    assert!(f.pngs[0] != f.pngs[1] && f.pngs[1] != f.pngs[2]);
    let c = Controle::novo();
    c.cancelar();
    assert!(folhas_de_instrucoes(&a, &dir, &Rotulos::default(), Some(c)).is_err());
}
