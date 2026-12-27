// SPDX-License-Identifier: LGPL-2.1-or-later
use super::super::medidas::{Percentil, Sexo};
use super::super::Manequim;
use super::*;

const LONGE_DO_LUGAR: f64 = 0.6;

fn corpos() -> Vec<Manequim> {
    [(Sexo::Feminino, Percentil::P5), (Sexo::Masculino, Percentil::P50), (Sexo::Masculino, Percentil::P95)].into_iter().map(|(s, p)| Manequim::novo(Id(1), "Operador".into(), s, p)).collect()
}

fn etapa(nome: &str, acao: Acao) -> Etapa {
    Etapa { nome: nome.into(), acao }
}

/// Plataforma de 800 mm com três degraus de 230 × 200 e corrimão dos dois lados.
fn escada() -> Escada {
    Escada {
        degraus: vec![[-615., 500., 200.], [-385., 500., 400.], [-155., 500., 600.]],
        chegada: [130., 500., 800.],
        chao: 0.,
        profundidade: 230.,
        corrimao: [Some([[-810., 879.5, 1213.6], [-60., 879.5, 1865.8]]), Some([[-810., 120.5, 1213.6], [-60., 120.5, 1865.8]])],
    }
}

/// Porta de 840 mm até a pegada, que abre 80° para dentro da plataforma.
fn porta() -> Passagem {
    let ponto = |g: f64| [1560. - 840. * g.to_radians().sin(), 45. + 840. * g.to_radians().cos(), 1883.];
    Passagem { junta: Id(9), grau: Grau::Giro, pontos: (0..=80).map(|g| (-(g as f64), ponto(g as f64))).collect(), mao: DIR, tempo: 3., caminho: vec![[860., 820.]], giro: Some(-50.), trinco: None, soltar: true }
}

fn roteiro() -> Vec<Etapa> {
    vec![
        etapa("Subir", Acao::Subir(escada())),
        etapa("Ir à porta", Acao::Andar { ate: [1130., 760.], giro: Some(0.), sem_virar: false }),
        etapa("Abrir a porta", Acao::Passar(porta())),
        etapa("Porta fecha", Acao::MoverSozinha { junta: Id(9), grau: Grau::Giro, curva: vec![(0., -80.), (2., -30.), (3., 0.)] }),
        etapa("Ir ao guarda-corpo", Acao::Andar { ate: [300., 760.], giro: Some(90.), sem_virar: false }),
        etapa("Apoiar", Acao::Maos { pontos: [Some([100., 1060., 1883.2]), Some([500., 1060., 1883.2])], tempo: 2., tronco: 0. }),
        etapa("Agachar", Acao::Agachar { tempo: 1.5, pontos: [None; 2] }),
        etapa("Ajoelhar", Acao::Ajoelhar { tempo: 1.5, joelho: DIR, pontos: [None; 2] }),
        etapa("Descer", Acao::Descer { escada: escada(), de_frente: false }),
    ]
}

/// O que o relatório promete, medido no esqueleto pronto: o pé no chão não sai do lugar, a mão que segura não
/// solta, nenhuma junta passa do limite e o corpo não fica desequilibrado parado.
#[test]
fn pe_nao_escorrega_mao_nao_solta_e_juntas_ficam_no_limite() {
    for corpo in corpos() {
        let m = &corpo.medidas;
        let mov = simular(m, &Lugar { pos: [-1700., 900., 0.], giro: 0. }, &roteiro()).unwrap();
        let quem = format!("{:?} {:?}", corpo.sexo, corpo.percentil);
        let mut segurou = [0; 2];
        for i in &mov.instantes {
            let onde = format!("{quem}, {:.2} s, {}", i.t, mov.marcas[i.etapa].nome);
            let e = corpo::esqueleto(m, &i.postura).no_mundo(&i.lugar.placement());
            for l in LADOS {
                let ponta = e.pe[l].point([0.75 * m.pe, 0., -m.altura_tornozelo]);
                let fora = norm(sub(ponta, i.pes[l].pegada.ponta));
                assert!(fora < LONGE_DO_LUGAR, "{onde}: a ponta do pé {l} saiu {fora} mm");
                if i.pes[l].plantado {
                    let calcanhar = e.pe[l].point([-0.25 * m.pe, 0., -m.altura_tornozelo]);
                    assert!(calcanhar[2] > i.pes[l].pegada.ponta[2] - LONGE_DO_LUGAR, "{onde}: o calcanhar {l} afundou");
                }
                if let Some(p) = i.maos[l] {
                    segurou[l] += 1;
                    assert!(norm(sub(e.pega[l], p)) < LONGE_DO_LUGAR, "{onde}: a mão {l} soltou {} mm", norm(sub(e.pega[l], p)));
                }
            }
            for (g, x) in GDL.iter().zip(i.postura.g) {
                assert!(x >= g.min - 1e-9 && x <= g.max + 1e-9, "{onde}: {} a {x}", g.nome);
            }
            for (x, (a, b)) in i.postura.giro_perna.iter().flat_map(|g| g.iter().zip(corpo::PERNA_GIRO)) {
                assert!(*x >= a - 1e-6 && *x <= b + 1e-6, "{onde}: giro da perna a {x}");
            }
            if let Some(f) = i.equilibrio.filter(|_| !i.andando && i.pes.iter().all(|p| p.plantado) && i.maos == [None; 2]) {
                assert!(f > -5., "{onde}: o peso saiu {f} mm do apoio");
            }
            if let Some(l) = i.joelho {
                let alto = e.perna[l].origin[2] - i.pes[l].pegada.ponta[2] - raio_joelho(m);
                assert!(alto.abs() < 12., "{onde}: joelho a {alto} mm do piso");
            }
        }
        assert!(segurou[0] > 60 && segurou[1] > 120, "{quem}: segurou {segurou:?} instantes");
        assert!(mov.instantes.iter().any(|i| i.joelho.is_some()), "{quem}: nenhum joelho no chão");
        // terminou no chão, de onde saiu a escada
        let fim = mov.instantes.last().unwrap();
        assert!(fim.pes.iter().all(|p| p.pegada.ponta[2].abs() < 1e-9 && p.plantado));
        let porta = &mov.trilhas[0];
        assert_eq!((porta.valor(0.), porta.valor(999.)), (Some(-0.), Some(0.)));
        assert!(porta.pontos.windows(2).all(|w| w[1].0 >= w[0].0));
    }
}

/// Entre os quadros guardados a animação é reta: nela o pé plantado pode andar uns milímetros, não mais.
#[test]
fn animacao_guardada_reproduz_o_movimento() {
    let corpo = &corpos()[1];
    let m = &corpo.medidas;
    let mov = simular(m, &Lugar { pos: [-1700., 900., 0.], giro: 0. }, &roteiro()).unwrap();
    let a = mov.animacao();
    assert!(a.quadros.len() < mov.instantes.len() && a.quadros.len() > 100, "{} de {}", a.quadros.len(), mov.instantes.len());
    assert_eq!(a.marcas.len(), 9);
    assert_eq!(a.marca_em(0.).unwrap().nome, "Subir");
    for w in mov.instantes.windows(2) {
        let t = (w[0].t + w[1].t) / 2.;
        let (p, l) = a.em(t).unwrap();
        let e = corpo::esqueleto(m, &p).no_mundo(&l.placement());
        for l in LADOS.into_iter().filter(|l| w[0].pes[*l].plantado && w[1].pes[*l].plantado) {
            let ponta = e.pe[l].point([0.75 * m.pe, 0., -m.altura_tornozelo]);
            let fora = norm(sub(ponta, w[0].pes[l].pegada.ponta));
            assert!(fora < 8., "{t:.2} s: o pé {l} anda {fora} mm entre quadros");
        }
    }
}

/// O canal passa pelas chaves, não inventa pico entre elas e fica parado entre chaves iguais.
#[test]
fn canal_nao_passa_do_ponto() {
    let mut c = Canal::novo([0.]);
    c.por(1., [10.]);
    c.por(2., [10.]);
    c.por(3., [4.]);
    assert_eq!((c.em(1.)[0], c.em(1.5)[0], c.em(9.)[0]), (10., 10., 4.));
    for i in 0..=300 {
        let v = c.em(i as f64 / 100.)[0];
        assert!((0. ..=10. + 1e-9).contains(&v));
    }
    // chave nova antes do fim apaga o que vinha depois
    c.por(1.5, [7.]);
    assert_eq!(c.em(5.)[0], 7.);
}

#[test]
fn roteiro_sem_sentido_diz_qual_acao() {
    let m = Medidas::default();
    let l = Lugar::default();
    assert!(simular(&m, &l, &[]).unwrap_err().contains("vazio"));
    let e = simular(&m, &l, &[etapa("Esperar", Acao::Esperar { tempo: 1. }), etapa("Sumir", Acao::Andar { ate: [f64::NAN, 0.], giro: None, sem_virar: false })]).unwrap_err();
    assert!(e.contains("Ação 2") && e.contains("Sumir"), "{e}");
    let mut s = escada();
    s.degraus.clear();
    assert!(simular(&m, &l, &[etapa("Subir", Acao::Subir(s))]).unwrap_err().contains("degrau"));
    assert!(simular(&m, &l, &[etapa("Dormir", Acao::Esperar { tempo: 9999. })]).is_err());
}

/// Descer olhando para baixo também fecha: a mão esquerda usa o corrimão que era da direita na subida.
#[test]
fn desce_de_frente() {
    let corpo = &corpos()[1];
    let mov = simular(&corpo.medidas, &Lugar { pos: [130., 500., 800.], giro: 0. }, &[etapa("Descer", Acao::Descer { escada: escada(), de_frente: true })]).unwrap();
    let pega = mov.instantes.iter().find_map(|i| i.maos[ESQ]).unwrap();
    assert!((pega[1] - 120.5).abs() < 1e-6, "{pega:?}");
    for i in &mov.instantes {
        assert!(i.erro_pe.iter().all(|x| *x < 2.) && i.erro_mao.iter().all(|x| *x < 2.), "{:.2} s: {:?} {:?}", i.t, i.erro_pe, i.erro_mao);
    }
    assert!(mov.instantes.last().unwrap().lugar.pos[0] < -800.);
}

/// O braço não dá saltos: visto do ombro, de um quadro para o outro o cotovelo anda pouco e a mão também, mesmo
/// quando ela solta o corrimão no meio da escada porque o cotovelo já não dobra mais.
#[test]
fn braco_nao_salta_entre_quadros() {
    let mut casos: Vec<_> = corpos().into_iter().map(|c| (c, [-1700., 900., 0.], roteiro())).collect();
    casos.extend(corpos().into_iter().map(|c| (c, [130., 500., 800.], vec![etapa("Descer de frente", Acao::Descer { escada: escada(), de_frente: true })])));
    for (c, pos, r) in casos {
        let m = &c.medidas;
        let mov = simular(m, &Lugar { pos, giro: 0. }, &r).unwrap();
        let mut antes: Option<[[V3; 2]; 2]> = None;
        for i in &mov.instantes {
            let e = corpo::esqueleto(m, &i.postura).no_mundo(&i.lugar.placement());
            let agora = LADOS.map(|l| [e.antebraco[l].origin, e.pega[l]].map(|p| sub(p, e.braco[l].origin)));
            if let Some(a) = antes {
                for l in LADOS {
                    let [cotovelo, mao] = [0, 1].map(|k| norm(sub(agora[l][k], a[l][k])));
                    let onde = format!("{:?} {:?}, {:.2} s, {}, braço {l}", c.sexo, c.percentil, i.t, mov.marcas[i.etapa].nome);
                    assert!(cotovelo < 60. && mao < 150., "{onde}: o cotovelo anda {cotovelo:.0} mm e a mão {mao:.0} mm num quadro");
                }
            }
            antes = Some(agora);
        }
    }
}

/// Quem segura o corrimão tem o braço do lado de dentro dele: nem o braço nem o antebraço entram no tubo de 42 mm.
#[test]
fn braco_nao_atravessa_o_corrimao() {
    for c in corpos() {
        let m = &c.medidas;
        let k = corpo::largura(m);
        for (de_frente, r) in [(false, Acao::Subir(escada())), (true, Acao::Descer { escada: escada(), de_frente: true }), (false, Acao::Descer { escada: escada(), de_frente: false })] {
            let desce = matches!(r, Acao::Descer { .. });
            let mov = simular(m, &Lugar { pos: if desce { [130., 500., 800.] } else { [-1000., 500., 0.] }, giro: 0. }, &[etapa("Escada", r)]).unwrap();
            for i in &mov.instantes {
                let e = corpo::esqueleto(m, &i.postura).no_mundo(&i.lugar.placement());
                for l in LADOS.into_iter().filter(|l| i.maos[*l].is_some()) {
                    // o corrimão da esquerda de quem sobe é o da direita de quem desce de frente
                    let [a, b] = escada().corrimao[if de_frente { 1 - l } else { l }].unwrap();
                    let (u, longe) = (uni(sub(b, a)), norm(sub(b, a)));
                    let ate_o_tubo = |p: V3| norm(sub(p, mais(a, vezes(u, dot(sub(p, a), u).clamp(0., longe)))));
                    for (parte, lugar, comprido, raio) in [("braço", &e.braco[l], m.braco, 40.), ("antebraço", &e.antebraco[l], m.antebraco - 40., 32.)] {
                        let folga = (0..=20).map(|n| ate_o_tubo(lugar.point([0., 0., -comprido * n as f64 / 20.]))).fold(f64::INFINITY, f64::min) - 21.2 - raio * k;
                        assert!(folga > 0., "{:?} {:?}, {:.2} s, desce {desce} de frente {de_frente}, lado {l}: o {parte} entra {:.0} mm no corrimão", c.sexo, c.percentil, i.t, -folga);
                    }
                }
            }
        }
    }
}
