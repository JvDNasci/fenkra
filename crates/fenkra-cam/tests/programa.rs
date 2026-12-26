// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peças de referência: o G-code é lido de volta e o material tirado é comparado com a conta e com a
//! peça. Cada verificação de segurança tem um caso que precisa bloquear.

use fenkra_cam::geo::{self, area, area_laco, deslocar, varrer, P2, P3};
use fenkra_cam::simula::segmentos;
use fenkra_cam::*;
use fenkra_core::cam::*;
use std::collections::HashMap;
use std::f64::consts::PI;

const TOL: f64 = 0.02;

/// Sólido de alturas por retângulos: `h(i, j)` é a altura entre `xs[i]..xs[i+1]` e `ys[j]..ys[j+1]`.
fn degraus(xs: &[f64], ys: &[f64], h: impl Fn(usize, usize) -> f64) -> Vec<[P3; 3]> {
    let mut t = vec![];
    for i in 0..xs.len() - 1 {
        for j in 0..ys.len() - 1 {
            let z = h(i, j);
            if z > 0. {
                let q = [[xs[i], ys[j], z], [xs[i + 1], ys[j], z], [xs[i + 1], ys[j + 1], z], [xs[i], ys[j + 1], z]];
                t.push([q[0], q[1], q[2]]);
                t.push([q[0], q[2], q[3]]);
            }
        }
    }
    t
}

fn circ(c: P2, r: f64, n: usize) -> Vec<P2> {
    (0..n).map(|k| 2. * PI * k as f64 / n as f64).map(|t| [c[0] + r * t.cos(), c[1] + r * t.sin()]).collect()
}

/// Placa quadrada de lado `l` e altura `z` com furo no meio.
fn placa_furada(l: f64, z: f64, r: f64) -> Vec<[P3; 3]> {
    let n = 360;
    let c = circ([l / 2., l / 2.], r, n);
    let borda: Vec<P2> = (0..n).map(|k| 2. * PI * k as f64 / n as f64).map(|t| { let (x, y) = (t.cos(), t.sin()); let e = l / 2. / x.abs().max(y.abs()); [l / 2. + x * e, l / 2. + y * e] }).collect();
    let p = |q: P2| [q[0], q[1], z];
    (0..n).flat_map(|k| { let m = (k + 1) % n; [[p(c[k]), p(borda[k]), p(borda[m])], [p(c[k]), p(borda[m]), p(c[m])]] }).collect()
}

fn face(z: f64, aneis: &[Vec<P2>]) -> AlvoGeo {
    AlvoGeo::Face { normal: [0., 0., 1.], aneis: aneis.iter().map(|l| l.iter().map(|p| [p[0], p[1], z]).collect()).collect() }
}

fn ret(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn fresa(d: f64) -> Ferramenta {
    Ferramenta { nome: format!("Fresa {d}"), diametro: d, cabo_diametro: d, corte: Corte { rpm: 10000., avanco: 600., avanco_z: 200., passe_z: 2., passo_lateral: 0.4 }, ..Default::default() }
}

struct Caso {
    s: Situacao,
    m: MalhaPeca,
}

/// Zero na origem do modelo e bloco sem sobra: as coordenadas do programa são as do modelo.
fn caso(tris: Vec<[P3; 3]>, max: P3, ops: Vec<(Operacao, Vec<AlvoGeo>)>) -> Caso {
    let mut cam = Cam::default();
    cam.preparo.sobra = [0.; 6];
    cam.preparo.zero_base = BaseZero::Modelo;
    let mut alvos = HashMap::new();
    for (o, a) in ops {
        alvos.insert(o.id, Ok(a));
        cam.operacoes.push(o);
    }
    Caso { s: Situacao { nome: "Peça de teste".into(), cam, caixa: Caixa { min: [0.; 3], max }, impressao: "1".into(), alvos }, m: MalhaPeca { tris, desvio: 0.01 } }
}

impl Caso {
    fn roda(&self) -> Programa {
        calcular(&self.s, &self.m, &|| false).unwrap()
    }
    fn exporta(&self, p: &Programa) -> Result<String, Vec<Problema>> {
        exportar(p, &assinaturas(&self.s), &self.s.cam)
    }
    /// O problema tem de existir, apontar a operação e impedir a exportação.
    fn bloqueia(&self, c: Codigo) -> Problema {
        let p = self.roda();
        let e = self.exporta(&p).expect_err("tinha de bloquear");
        e.iter().find(|x| x.codigo == c).unwrap_or_else(|| panic!("esperava {c:?}: {e:?}")).clone()
    }
}

/// Área varrida pelos cortes na altura `z`, com o raio `r`, lida do G-code.
fn varrida(p: &Programa, z: f64, r: f64) -> Vec<Vec<P2>> {
    let l = interprete::ler(&p.gcode.texto, false);
    let linhas: Vec<Vec<P2>> = l.movs.iter().filter(|m| !m.rapido && (m.a[2] - z).abs() < 1e-6 && (m.de[2] - z).abs() < 1e-6).map(|m| {
        let s = segmentos(m);
        std::iter::once([s[0].0[0], s[0].0[1]]).chain(s.iter().map(|(_, b)| [b[0], b[1]])).collect()
    }).collect();
    varrer(&linhas, r)
}

/// Placa 60 × 40 × 10 com bolsão de 40 × 24 × 4 e ilha de 8 × 8 no meio.
fn bolsao(entrada: Entrada, f: Ferramenta) -> Caso {
    let tris = degraus(&[0., 10., 26., 34., 50., 60.], &[0., 8., 16., 24., 32., 40.], |i, j| if (1..=3).contains(&i) && (1..=3).contains(&j) && !(i == 2 && j == 2) { 6. } else { 10. });
    let mut o = Operacao::nova(1, "Bolsão 1", TipoOp::Bolsao, f);
    o.entrada = entrada;
    caso(tris, [60., 40., 10.], vec![(o, vec![face(6., &[ret(10., 8., 50., 32.), ret(26., 16., 34., 24.)])])])
}

#[test]
fn bolsao_com_ilha_tira_o_volume_da_conta_sem_invadir() {
    // área 40·24 − 8·8 = 896; a fresa de 6 deixa (1 − π/4)·3² = 1,9314 em cada um dos 4 cantos de fora
    // (na ilha ela contorna o canto por fora e não deixa nada): 896 − 7,7257 = 888,274; × 4 mm = 3553,1
    let conta = 896. - 4. * (1. - PI / 4.) * 9.;
    for (e, corta_centro) in [(Entrada::Rampa, true), (Entrada::Espiral, true), (Entrada::Mergulho, true), (Entrada::Mergulho, false), (Entrada::Rampa, false)] {
        let c = bolsao(e, Ferramenta { corta_centro, ..fresa(6.) });
        let p = c.roda();
        assert_eq!(p.graves().count(), 0, "{e:?}: {:?}", p.problemas);
        let a = area(&varrida(&p, 6., 3.));
        assert!((a - conta).abs() < 0.5, "{e:?}: {a} x {conta}");
        assert!((p.removido - 4. * conta).abs() < 0.01 * 4. * conta, "{e:?}: {}", p.removido);
        assert_eq!(p.comparacao.invasao, 0., "{e:?}");
        assert!(p.comparacao.sobra < 4. * 4. * 1.94, "{e:?}: só os cantos sobram, {}", p.comparacao.sobra);
        assert!(p.tempo > 0. && c.exporta(&p).is_ok());
        if !corta_centro {
            // a fresa que não corta no centro só desce reto onde o passe anterior já tirou o material
            let l = interprete::ler(&p.gcode.texto, false);
            let mut mapa = simula::Mapa::do_bloco(&p.montado.bloco, 0.25);
            for m in l.movs.iter().filter(|m| !m.rapido) {
                if m.de[..2] == m.a[..2] && m.arco.is_none() {
                    assert!(!mapa.toca(m.de, m.a, simula::Ponta::reta(2.99), 0.), "{e:?}: desce no material na linha {}", m.linha);
                }
                segmentos(m).into_iter().for_each(|(a, b)| mapa.cortar(a, b, simula::Ponta::reta(3.)));
            }
        }
    }
}

#[test]
fn espiral_sai_em_arcos_com_z() {
    let p = bolsao(Entrada::Espiral, fresa(6.)).roda();
    assert!(p.gcode.texto.lines().any(|l| l.starts_with("G3") && l.contains(" Z") && l.contains(" I")), "{}", p.gcode.texto);
}

#[test]
fn boca_de_furo_no_fundo_do_bolsao_nao_vira_ilha() {
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    // o mesmo desenho, agora com o miolo aberto até embaixo
    c.m.tris = degraus(&[0., 10., 26., 34., 50., 60.], &[0., 8., 16., 24., 32., 40.], |i, j| if i == 2 && j == 2 { 0. } else if (1..=3).contains(&i) && (1..=3).contains(&j) { 6. } else { 10. });
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    let conta = 960. - 4. * (1. - PI / 4.) * 9.;
    assert!((area(&varrida(&p, 6., 3.)) - conta).abs() < 0.5);
}

#[test]
fn contorno_do_quadrado_por_fora_confere_a_compensacao() {
    // peça 20 × 20, fresa 6: o centro anda a 3 mm da peça, em 4 retas de 20 e 4 arcos de raio 3
    let sobra = 10.;
    let mut o = Operacao::nova(1, "Contorno 1", TipoOp::Contorno { lado: Lado::Automatico, aneis: Aneis::Todos }, fresa(6.));
    o.sobrepasse = 0.;
    let mut c = caso(degraus(&[0., 20.], &[0., 20.], |_, _| 4.), [20., 20., 4.], vec![(o, vec![face(4., &[ret(0., 0., 20., 20.)])])]);
    c.s.cam.preparo.sobra = [sobra, sobra, sobra, sobra, 0., 0.];
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    let l = interprete::ler(&p.gcode.texto, false);
    let volta: Vec<_> = l.movs.iter().filter(|m| !m.rapido && m.de[2] == 0. && m.a[2] == 0.).collect();
    let (x0, x1) = volta.iter().fold((9., 9.), |(a, b): (f64, f64), m| (a.min(m.a[0]), b.max(m.a[0])));
    assert_eq!((x0, x1), (-3., 23.));
    let comp: f64 = volta.iter().flat_map(|m| segmentos(m)).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum();
    assert!((comp - (80. + 2. * PI * 3.)).abs() < 0.01, "{comp}");
    // concordante por fora = horário, e os cantos saem em G2 de raio 3
    let pts: Vec<P2> = volta.iter().map(|m| [m.a[0], m.a[1]]).collect();
    assert!(area_laco(&pts) < 0.);
    let arcos: Vec<_> = volta.iter().filter_map(|m| m.arco.map(|a| (a.horario, (m.a[0] - a.centro[0]).hypot(m.a[1] - a.centro[1])))).collect();
    assert!(arcos.len() == 4 && arcos.iter().all(|(h, r)| *h && (r - 3.).abs() < 0.002), "{arcos:?}");
    // a peça fica inteira: a faixa varrida encosta nela e não entra
    let faixa = varrida(&p, 0., 3. - TOL);
    assert!(area(&geo::intersectar(&faixa, &[ret(0., 0., 20., 20.)])) < 1e-6);
    assert!(p.problemas.iter().any(|x| x.codigo == Codigo::PecaSolta));
    // discordante inverte a volta
    c.s.cam.operacoes[0].concordante = false;
    assert!(c.roda().gcode.texto.lines().any(|l| l.starts_with("G3")));
}

#[test]
fn contorno_do_circulo_por_dentro_confere_a_compensacao() {
    // furo de raio 10 com fresa 6: o centro anda num círculo de raio 7; volta de 2π·7 = 43,98
    let mut o = Operacao::nova(1, "Contorno 1", TipoOp::Contorno { lado: Lado::Dentro, aneis: Aneis::Internos }, fresa(6.));
    o.sobrepasse = 0.;
    let furo = circ([20., 20.], 10., 720);
    let c = caso(placa_furada(40., 4., 10.), [40., 40., 4.], vec![(o, vec![face(4., &[ret(0., 0., 40., 40.), furo])])]);
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    let l = interprete::ler(&p.gcode.texto, false);
    let volta: Vec<_> = l.movs.iter().filter(|m| !m.rapido && m.de[2] == 0. && m.a[2] == 0.).collect();
    let comp: f64 = volta.iter().flat_map(|m| segmentos(m)).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum();
    assert!((comp - 14. * PI).abs() < 0.02, "{comp}");
    for m in &volta {
        assert!(((m.a[0] - 20.).hypot(m.a[1] - 20.) - 7.).abs() < 0.003);
        assert!(m.arco.is_some_and(|a| !a.horario), "por dentro, concordante = anti-horário");
    }
}

#[test]
fn faceamento_deixa_o_topo_plano_e_a_proxima_operacao_comeca_nele() {
    let f = Operacao::nova(1, "Faceamento 1", TipoOp::Faceamento { ao_longo_de_y: false }, fresa(10.));
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.preparo.sobra = [2., 2., 2., 2., 0., 1.5];
    let mut b = c.s.cam.operacoes[0].clone();
    b.id = 2;
    let alvo = c.s.alvos.remove(&1).unwrap();
    c.s.alvos.insert(1, Ok(vec![]));
    c.s.alvos.insert(2, alvo);
    c.s.cam.operacoes = vec![f, b];
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    // 64 × 44 × 1,5 = 4224 do faceamento mais 3553,1 do bolsão
    let conta = 4224. + 4. * (896. - 4. * (1. - PI / 4.) * 9.);
    assert!((p.removido - conta).abs() < 0.01 * conta, "{} x {conta}", p.removido);
    assert!(p.comparacao.invasao == 0. && p.resto.alt.iter().all(|z| *z <= 10.001));
    // troca de ferramenta no meio, com parada
    assert!(p.gcode.texto.contains("\nM0\n"));
}

#[test]
fn furacao_simples_e_com_quebra_de_cavaco() {
    let f = Ferramenta { tipo: TipoFerramenta::Broca, corte_util: 40., balanco: 50., ..fresa(8.) };
    let furo = AlvoGeo::Cilindro { a: [20., 20., 0.], b: [20., 20., 10.], raio: 4., interno: true };
    let o = |b| Operacao::nova(1, "Furação 1", TipoOp::Furacao { bicada: b, ponta_alem: false }, f.clone());
    let mut c = caso(placa_furada(40., 10., 4.), [40., 40., 10.], vec![(o(None), vec![furo])]);
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    // passante: 0,5 de sobrepasse mais a ponta de 118°: 4/tan 59° = 2,403; Z = −2,903
    let l = interprete::ler(&p.gcode.texto, false);
    let fundo = l.movs.iter().map(|m| m.a[2]).fold(f64::MAX, f64::min);
    assert!((fundo + 2.903).abs() < 0.001, "{fundo}");
    assert!((p.removido - PI * 16. * 10.).abs() < 0.02 * PI * 160., "{}", p.removido);
    c.s.cam.operacoes = vec![o(Some(3.))];
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    // 12,903 / 3 → 5 bicadas
    let l = interprete::ler(&p.gcode.texto, false);
    assert_eq!(l.movs.iter().filter(|m| !m.rapido).count(), 5);
    // bicada de 1: as últimas ficam abaixo do bloco, e o rápido de volta para no fundo dele
    c.s.cam.operacoes = vec![o(Some(1.))];
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    let l = interprete::ler(&p.gcode.texto, false);
    assert!(l.movs.iter().filter(|m| m.rapido && m.a[2] < m.de[2]).all(|m| m.a[2] >= 0.));
}

#[test]
fn furar_onde_a_peca_nao_tem_furo_passante_bloqueia() {
    // o furo do modelo só tem 1 mm, por baixo; a broca vem de cima e atravessa 9 mm de peça
    let f = Ferramenta { tipo: TipoFerramenta::Broca, corte_util: 40., balanco: 50., ..fresa(8.) };
    let furo = AlvoGeo::Cilindro { a: [20., 20., 0.], b: [20., 20., 1.], raio: 4., interno: true };
    let o = Operacao::nova(1, "Furação 1", TipoOp::Furacao { bicada: Some(4.), ponta_alem: false }, f);
    let c = caso(degraus(&[0., 40.], &[0., 40.], |_, _| 10.), [40., 40., 10.], vec![(o, vec![furo])]);
    let p = c.bloqueia(Codigo::InvadeAPeca);
    assert_eq!(p.op, Some(1));
    // e só isso: a saída do furo, abaixo do bloco, não é batida
    assert!(c.roda().graves().all(|x| x.codigo == Codigo::InvadeAPeca));
}

#[test]
fn bloqueia_rapido_que_desce_abaixo_do_bloco() {
    // ao lado do bloco não há material, mas há mesa
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.pos.rodape = "G0 X-20 Y-20\nG0 Z-3\nM30".into();
    assert!(c.bloqueia(Codigo::RapidoNoMaterial).texto.contains("mesa"));
}

#[test]
fn laser_compensa_o_corte_perfura_no_refugo_e_faz_os_furos_antes() {
    let f = Ferramenta { tipo: TipoFerramenta::Feixe, corte: Corte { rpm: 800., avanco: 1000., avanco_z: 500., passe_z: 1., passo_lateral: 0.5 }, ..fresa(0.2) };
    let o = Operacao::nova(1, "Corte 1", TipoOp::Contorno { lado: Lado::Automatico, aneis: Aneis::Todos }, f);
    let furo = circ([20., 20.], 2., 360);
    let mut c = caso(placa_furada(40., 3., 2.), [40., 40., 3.], vec![(o, vec![face(3., &[ret(0., 0., 40., 40.), furo])])]);
    c.s.cam.preparo.sobra = [10., 10., 10., 10., 0., 0.];
    c.s.cam.maquina = Maquina { tipo: TipoMaquina::CorteTermico, rpm_max: 1000., ..Default::default() };
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    let l = interprete::ler(&p.gcode.texto, false);
    let cortes: Vec<_> = l.movs.iter().filter(|m| !m.rapido).collect();
    // o primeiro corte é no furo, a 1,9 mm do centro; o último, no contorno, a 0,1 mm da peça
    let q = cortes.iter().find(|m| m.arco.is_some()).unwrap();
    assert!(((q.a[0] - 20.).hypot(q.a[1] - 20.) - 1.9).abs() < 0.003);
    let (x0, y0) = cortes.iter().fold((9., 9.), |(a, b): (f64, f64), m| (a.min(m.a[0]), b.min(m.a[1])));
    assert_eq!((x0, y0), (-0.1, -0.1));
    assert_eq!(p.gcode.texto.matches("M3 S800").count(), 2);
    assert_eq!(p.comparacao.invasao, 0.);
}

#[test]
fn pos_sem_arcos_e_com_ponto_e_virgula_tira_o_mesmo_material() {
    let mut c = bolsao(Entrada::Espiral, fresa(6.));
    let a = c.roda();
    c.s.cam.pos = biblioteca::Biblioteca::default().pos[2].clone();
    let p = c.roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    assert!(!p.gcode.texto.lines().any(|l| l.starts_with("G2 ") || l.starts_with("G3 ") || l.contains('(')));
    assert!((p.removido - a.removido).abs() < 0.002 * a.removido);
}

#[test]
fn todos_os_pos_de_fabrica_passam_e_levam_o_aviso() {
    for pos in biblioteca::Biblioteca::default().pos {
        let mut c = bolsao(Entrada::Rampa, fresa(6.));
        c.s.cam.pos = pos.clone();
        let p = c.roda();
        let t = c.exporta(&p).unwrap_or_else(|e| panic!("{}: {e:?}", pos.nome));
        assert!(t.contains("SIMULE NA MAQUINA, SEM MATERIAL") && t.is_ascii() && t.trim_end().ends_with("M30"));
        // modelo sem o campo de aviso: ele entra assim mesmo
        c.s.cam.pos.cabecalho = "G21 G90 G17".into();
        assert!(c.roda().gcode.texto.lines().next().unwrap().contains("SIMULE NA MAQUINA"));
    }
}

#[test]
fn mudou_a_peca_ou_a_operacao_fica_desatualizada_e_nao_exporta() {
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    let p = c.roda();
    assert_eq!(estado(&c.s.cam.operacoes[0], &assinaturas(&c.s), Some(&p)), Estado::EmDia);
    assert!(c.exporta(&p).is_ok());
    c.s.impressao = "2".into();
    assert_eq!(estado(&c.s.cam.operacoes[0], &assinaturas(&c.s), Some(&p)), Estado::Desatualizada);
    assert!(c.exporta(&p).unwrap_err().iter().any(|x| x.codigo == Codigo::Desatualizada && x.op == Some(1)));
    c.s.impressao = "1".into();
    c.s.cam.operacoes[0].corte.avanco = 700.;
    assert!(c.exporta(&p).is_err());
    c.s.cam.operacoes[0].corte.avanco = 600.;
    // desligar a operação também muda o que devia estar no arquivo
    c.s.cam.operacoes[0].ativa = false;
    assert!(c.exporta(&p).is_err());
    // reaberta: a assinatura gravada diz se a peça mudou, mesmo sem caminho na memória
    let mut o = Operacao { ativa: true, assinatura: Some(p.assinaturas[0].1.clone()), ..c.s.cam.operacoes[0].clone() };
    c.s.cam.operacoes[0].ativa = true;
    assert_eq!(estado(&o, &assinaturas(&c.s), None), Estado::SemCaminho);
    o.assinatura = Some("outra".into());
    assert_eq!(estado(&o, &assinaturas(&c.s), None), Estado::Desatualizada);
}

// ---------- cada verificação com um caso que bloqueia ----------

#[test]
fn bloqueia_rapido_dentro_do_material() {
    // o rodapé da pessoa desce em rápido no meio do bloco
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.pos.rodape = "G0 X5 Y5\nG0 Z5\nM30".into();
    let p = c.bloqueia(Codigo::RapidoNoMaterial);
    assert_eq!(p.op, Some(1));
    // e a colisão tem hora marcada na simulação, depois do último corte
    let r = c.roda();
    assert_eq!(r.eventos.len(), 1);
    assert!(r.eventos[0].t > 0.9 * r.simulacao.duracao(), "{:?}", r.eventos);
}

#[test]
fn bloqueia_rapido_lateral_abaixo_do_topo() {
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.pos.rodape = "G0 X-20 Y-20\nG0 Z5\nG0 X70\nM30".into();
    assert!(c.bloqueia(Codigo::RapidoNoMaterial).linha.is_some());
}

#[test]
fn bloqueia_mais_fundo_que_o_corte_util() {
    let c = bolsao(Entrada::Rampa, Ferramenta { corte_util: 3., ..fresa(6.) });
    let p = c.bloqueia(Codigo::MaisFundoQueOCorte);
    assert_eq!((p.op, p.args), (Some(1), vec!["4".to_string(), "3".into()]));
}

#[test]
fn bloqueia_ferramenta_que_nao_cabe() {
    // o bolsão tem 24 de largura e a ilha deixa corredores de 8: a fresa de 9 não passa, a de 26 nem entra
    assert_eq!(bolsao(Entrada::Rampa, fresa(26.)).bloqueia(Codigo::NaoCabe).op, Some(1));
    let furo = AlvoGeo::Cilindro { a: [20., 20., 0.], b: [20., 20., 10.], raio: 3., interno: true };
    let o = Operacao::nova(1, "Furação 1", TipoOp::Furacao { bicada: None, ponta_alem: false }, Ferramenta { tipo: TipoFerramenta::Broca, ..fresa(8.) });
    caso(placa_furada(40., 10., 3.), [40., 40., 10.], vec![(o, vec![furo])]).bloqueia(Codigo::NaoCabe);
}

#[test]
fn bloqueia_fora_do_curso() {
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.maquina.curso = [600., 10., 100.];
    let p = c.bloqueia(Codigo::ForaDoCurso);
    assert_eq!((p.op, p.args[0].as_str()), (Some(1), "Y"));
    // o tamanho cabe, mas o zero está perto demais do fim do curso
    c.s.cam.maquina.curso = [100., 100., 100.];
    assert!(c.exporta(&c.roda()).is_ok());
    c.s.cam.maquina.zero_na_maquina = Some([80., 10., 20.]);
    assert_eq!(c.bloqueia(Codigo::ForaDoCurso).args[0], "X");
}

#[test]
fn bloqueia_cabo_e_porta_ferramenta_contra_o_material() {
    // cabo de 12 numa fresa de 6 com 3 de corte: no fundo do bolsão o cabo pega na parede
    let mut c = bolsao(Entrada::Rampa, Ferramenta { cabo_diametro: 12., corte_util: 5., ..fresa(6.) });
    assert!(c.exporta(&c.roda()).is_ok(), "com 5 de corte o cabo passa por cima");
    c.s.cam.operacoes[0].ferramenta.corte_util = 3.;
    let p = c.roda();
    assert!(p.graves().any(|x| x.codigo == Codigo::CaboNoMaterial && x.op == Some(1)));
    // só o porta-ferramenta: ele para 3,5 acima da ponta e o bolsão tem 4
    let c = bolsao(Entrada::Rampa, Ferramenta { corte_util: 3.5, balanco: 3.5, suporte_diametro: 30., ..fresa(6.) });
    assert!(c.roda().graves().any(|x| x.codigo == Codigo::CaboNoMaterial && x.texto.contains("porta-ferramenta")));
}

#[test]
fn bloqueia_corte_que_entra_na_peca() {
    // contorno por cima da linha: a fresa come meio diâmetro da peça
    let o = Operacao::nova(1, "Contorno 1", TipoOp::Contorno { lado: Lado::Sobre, aneis: Aneis::Todos }, fresa(6.));
    let mut c = caso(degraus(&[0., 20.], &[0., 20.], |_, _| 4.), [20., 20., 4.], vec![(o, vec![face(4., &[ret(0., 0., 20., 20.)])])]);
    c.s.cam.preparo.sobra = [10., 10., 10., 10., 0., 0.];
    let p = c.bloqueia(Codigo::InvadeAPeca);
    assert!(p.op == Some(1) && p.linha.is_some());
    let r = c.roda();
    assert!(!r.eventos.is_empty(), "a invasão aparece no instante em que ocorre");
    // a fresa come 3 mm de cada lado: 20² − 14² = 204. A comparação não conta a célula de 0,5 na beira da
    // peça: 19² − 14² = 165 de área por 4 mm de altura = 660
    assert!((r.comparacao.invasao - 660.).abs() < 0.02 * 660. && (r.comparacao.invasao_max - 4.).abs() < 1e-3, "{}", r.comparacao.invasao);
}

#[test]
fn invasao_mais_fina_que_a_celula_tambem_bloqueia() {
    // a face escolhida diz que o bolsão vai até x = 50, mas a parede real está em 49,95: 0,05 mm
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.m.tris = degraus(&[0., 10., 26., 34., 49.95, 60.], &[0., 8., 16., 24., 32., 40.], |i, j| if (1..=3).contains(&i) && (1..=3).contains(&j) && !(i == 2 && j == 2) { 6. } else { 10. });
    c.bloqueia(Codigo::InvadeAPeca);
}

#[test]
fn bloqueia_modelo_que_muda_a_leitura_e_fuso_parado() {
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.pos.cabecalho = "G20 G90 G17".into();
    c.bloqueia(Codigo::Programa);
    c.s.cam.pos.cabecalho = "G21 G90 G17".into();
    c.s.cam.pos.rodape = "G28 Z0\nM30".into();
    c.bloqueia(Codigo::Programa);
    c.s.cam.pos.rodape = "G0 X5 Y5 Z20\nG1 Z19 F100\nM30".into();
    c.bloqueia(Codigo::CorteDesligado);
    c.s.cam.pos.rodape = "M30".into();
    c.s.cam.pos.cabecalho = "G21 G90 G17\nG0 X0 Y0".into();
    c.bloqueia(Codigo::PosicaoDesconhecida);
}

#[test]
fn bloqueia_referencia_perdida_maquina_errada_e_rpm() {
    let mut c = bolsao(Entrada::Rampa, fresa(6.));
    c.s.cam.maquina.rpm_max = 5000.;
    c.bloqueia(Codigo::Dados);
    c.s.cam.maquina = Maquina { tipo: TipoMaquina::CorteTermico, ..Default::default() };
    c.bloqueia(Codigo::Dados);
    c.s.cam.maquina = Maquina::default();
    c.s.alvos.insert(1, Err("face apagada".into()));
    assert_eq!(c.bloqueia(Codigo::Alvo).op, Some(1));
}

#[test]
fn cancelar_para_o_calculo() {
    let c = bolsao(Entrada::Rampa, fresa(6.));
    assert!(calcular(&c.s, &c.m, &|| true).is_none());
}

#[test]
fn eixo_da_ferramenta_virado_da_o_mesmo_programa() {
    // a mesma peça deitada: o topo do bolsão olha para +X do modelo
    let c = bolsao(Entrada::Rampa, fresa(6.));
    let gira = |p: P3| [p[2], p[0], p[1]];
    let mut d = Caso { s: c.s.clone(), m: c.m.clone() };
    d.m.tris.iter_mut().flatten().for_each(|p| *p = gira(*p));
    d.s.caixa.max = [10., 60., 40.];
    d.s.cam.preparo.eixo = EixoFerramenta::XMais;
    if let Some(Ok(a)) = d.s.alvos.get_mut(&1) {
        *a = vec![match &a[0] {
            AlvoGeo::Face { aneis, .. } => AlvoGeo::Face { normal: [1., 0., 0.], aneis: aneis.iter().map(|l| l.iter().map(|p| gira(*p)).collect()).collect() },
            x => x.clone(),
        }];
    }
    assert_eq!(c.roda().gcode.texto, d.roda().gcode.texto);
    // sem trocar o eixo, a face não está virada para a ferramenta
    d.s.cam.preparo.eixo = EixoFerramenta::ZMais;
    d.bloqueia(Codigo::Alvo);
}

#[test]
fn deslocar_nao_muda_o_original() {
    let r = vec![ret(0., 0., 1., 1.)];
    assert_eq!(deslocar(&r, 0.), r);
}

fn esferica(d: f64) -> Ferramenta {
    Ferramenta { tipo: TipoFerramenta::Esferica, nome: format!("Esférica {d}"), ..fresa(d) }
}

fn superficie(crista: f64) -> Operacao {
    Operacao::nova(1, "Superfície 3D 1", TipoOp::Superficie { crista, ao_longo_de_y: false, camadas: true }, esferica(6.))
}

/// Cunha de 40 × 20 que sobe de 5 a 15 mm ao longo de X.
fn cunha() -> Vec<[P3; 3]> {
    let q = [[0., 0., 5.], [40., 0., 15.], [40., 20., 15.], [0., 20., 5.]];
    vec![[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
}

#[test]
fn cunha_acabada_com_esfera_tira_o_volume_da_conta() {
    let p = caso(cunha(), [40., 20., 15.], vec![(superficie(0.02), vec![])]).roda();
    assert_eq!(p.graves().collect::<Vec<_>>(), Vec::<&Problema>::new());
    assert_eq!(p.comparacao.invasao, 0.);
    // acima da rampa há 40·20·10/2 = 4000 mm³; as cristas de 0,02 guardam 1/3 da altura em 825 mm²: 5,5
    assert!((p.removido - 3994.5).abs() < 25., "{}", p.removido);
    assert!(p.comparacao.sobra_max < 0.05, "{:?}", p.comparacao.sobra_max);
    // a ponta mais baixa: contato na beira X = 0, Z 5, com a rampa de tan 0,25 (cos 0,97014)
    // 5 + 3·0,97014 − 3 = 4,9104
    let z = interprete::ler(&p.gcode.texto, false).movs.iter().filter(|m| !m.rapido).map(|m| m.a[2]).fold(f64::MAX, f64::min);
    assert!((z - 4.9104).abs() < 0.005, "{z}");
}

#[test]
fn esfera_nao_entra_na_parede_ao_lado_da_face_escolhida() {
    let tris = degraus(&[0., 20., 40.], &[0., 20.], |i, _| if i == 0 { 5. } else { 12. });
    let baixa = AlvoGeo::Malha(tris[..2].to_vec());
    let p = caso(tris, [40., 20., 12.], vec![(superficie(0.05), vec![baixa])]).roda();
    assert_eq!(p.graves().collect::<Vec<_>>(), Vec::<&Problema>::new());
    assert_eq!(p.comparacao.invasao, 0.);
    // no plano de Z 5 o centro para a 3 mm da parede de X = 20
    let x = interprete::ler(&p.gcode.texto, false).movs.iter().filter(|m| !m.rapido && m.a[2] < 5.01).map(|m| m.a[0]).fold(f64::MIN, f64::max);
    assert!((x - 17.).abs() < 0.05, "{x}");
}

#[test]
fn superficie_com_dado_errado_bloqueia() {
    let p = caso(cunha(), [40., 20., 15.], vec![(superficie(3.), vec![])]).bloqueia(Codigo::Dados);
    assert!(p.texto.starts_with("A altura de crista"), "{p:?}");
    let topo = Operacao { ferramenta: fresa(6.), ..superficie(0.02) };
    assert_eq!(caso(cunha(), [40., 20., 15.], vec![(topo, vec![])]).bloqueia(Codigo::Dados).texto, "Esta ferramenta não faz esta operação.");
    // face virada para baixo
    let baixo = AlvoGeo::Malha(cunha().iter().map(|t| [t[0], t[2], t[1]]).collect());
    caso(cunha(), [40., 20., 15.], vec![(superficie(0.02), vec![baixo])]).bloqueia(Codigo::Alvo);
}

/// Bloco de 60 × 40 com o topo em arco de raio 50, de Z 10 nas pontas a 20 no meio, em `n` cordas.
fn lombada(n: usize) -> Vec<[P3; 3]> {
    let a = 0.6_f64.asin();
    let q: Vec<P2> = (0..=n).map(|k| -a + 2. * a * k as f64 / n as f64).map(|t| [30. + 50. * t.sin(), 50. * t.cos() - 30.]).collect();
    q.windows(2).flat_map(|w| {
        let p = |i: usize, y: f64| [w[i][0], y, w[i][1]];
        [[p(0, 0.), p(1, 0.), p(1, 40.)], [p(0, 0.), p(1, 40.), p(0, 40.)]]
    }).collect()
}

/// No programa a face escolhida vem da malha de exibição e a peça da malha fina: as duas não coincidem.
#[test]
fn lombada_com_a_face_em_malha_grossa_e_acabada_ate_a_beira() {
    // 32 cordas na peça (flecha 0,01) e 8 na face escolhida: 50·(1 − cos 4,61°) = 0,16 mm de flecha
    for por_y in [false, true] {
        for n in [8, 32] {
            let mut op = superficie(0.05);
            op.tipo = TipoOp::Superficie { crista: 0.05, ao_longo_de_y: por_y, camadas: true };
            let mut c = caso(lombada(32), [60., 40., 20.], vec![(op, vec![AlvoGeo::Malha(lombada(n))])]);
            c.s.cam.preparo.sobra = [5., 5., 5., 5., 0., 1.];
            let p = c.roda();
            assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
            assert_eq!(p.comparacao.invasao, 0.);
            // a esfera encosta na beira com a normal da última corda: 3·sen(36,87° − 1,15°) = 1,751 para fora
            let x = p.simulacao.passos.iter().filter(|q| !q.rapido).map(|q| q.b[0]).fold(f64::MAX, f64::min);
            assert!((x + 1.751).abs() < 5e-3, "{por_y} {n}: {x}");
            assert!(p.comparacao.sobra_max < 0.06, "{por_y} {n}: {}", p.comparacao.sobra_max);
        }
    }
}

#[test]
fn depois_da_ponte_a_fresa_desce_em_rampa_e_nao_em_pe() {
    // placa 60 × 40 × 10 contornada por fora, 4 pontes de 5 × 3
    let tris = degraus(&[0., 60.], &[0., 40.], |_, _| 10.);
    let mut o = Operacao::nova(1, "Contorno 1", TipoOp::Contorno { lado: Lado::Fora, aneis: Aneis::Externo }, fresa(6.));
    o.entrada = Entrada::Rampa;
    (o.pontes, o.ponte_largura, o.ponte_altura) = (4, 5., 3.);
    let p = caso(tris, [60., 40., 10.], vec![(o, vec![face(10., &[ret(0., 0., 60., 40.)])])]).roda();
    assert_eq!(p.graves().count(), 0, "{:?}", p.problemas);
    let l = interprete::ler(&p.gcode.texto, false);
    for m in l.movs.iter().filter(|m| !m.rapido && m.a[2] < 10. - 1e-6 && m.a[2] < m.de[2] - 1e-6) {
        assert!((m.a[0] - m.de[0]).hypot(m.a[1] - m.de[1]) > 1e-3, "desce em pé na linha {}: {:?} {:?}", m.linha, m.de, m.a);
    }
    // no fundo sobra só o vão das 4 pontes (5 + 6 = 11 cada) no caminho do centro da fresa
    let fundo = l.movs.iter().filter(|m| !m.rapido).map(|m| m.a[2]).fold(f64::MAX, f64::min);
    let cortes = varrida(&p, fundo, 0.05);
    let caminho = 2. * (60. + 40.) + 2. * PI * 3.;
    assert!((area(&cortes) / 0.1 - (caminho - 44.)).abs() < 2., "{}", area(&cortes) / 0.1);
}
