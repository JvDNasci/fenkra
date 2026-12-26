// SPDX-License-Identifier: LGPL-2.1-or-later
//! B196: volume do domínio de fluido, tampas e estanqueidade.

mod comum;

use comum::{cubo, dentro};
use fenkra_escoamento::*;
use std::f64::consts::PI;

fn nomes(d: &DominioFluido) -> Vec<&str> {
    d.regioes.iter().map(|r| r.nome.as_str()).collect()
}

/// O fluido é o prisma do furo: ½ · 32 · 25 · sen(2π/32) · 40 = 3121,4 mm³ (o cilindro teria 3141,6). As
/// duas tampas têm a área do polígono, 78,04 mm², e apontam para fora.
#[test]
fn volume_por_dentro_e_o_do_furo() {
    let d = dentro();
    let poligono = 0.5 * 32. * 25. * (2. * PI / 32.).sin();
    assert!((poligono * 40. - 3121.4).abs() < 0.1);
    assert!((d.volume / (poligono * 40.) - 1.).abs() < 1e-9, "{}", d.volume);
    assert_eq!(nomes(&d), ["entrada", "saida_1", "parede"]);
    let (a, b) = (d.regioes[0].area_vet(), d.regioes[1].area_vet());
    assert!((a[0].abs() - poligono).abs() < 1e-9 && (a[0] + b[0]).abs() < 1e-9, "{a:?} {b:?}");
    // o ponto de dentro fica no furo
    assert!((d.dentro[1] - 10.).hypot(d.dentro[2] - 10.) < 5. && (0. ..40.).contains(&d.dentro[0]), "{:?}", d.dentro);
}

/// Cubo de 10 no túnel: volume da caixa menos 1000, e a caixa segue as folgas em diâmetros da frente.
#[test]
fn volume_por_fora_e_a_caixa_menos_a_peca() {
    let s = cubo();
    let g = Grade::tunel(&s, 0, 1., 8.).unwrap();
    let d = dominio_fluido(&s, &g, &Dominio::Fora { eixo: 0, sentido: 1. }).unwrap();
    let caixa: f64 = g.dims.iter().map(|n| *n as f64 * g.passo).product();
    assert!((d.volume - (caixa - 1000.)).abs() < 1e-6 * caixa, "{} {caixa}", d.volume);
    assert_eq!(nomes(&d), ["entrada", "saida_1", "lados", "peca"]);
    // a entrada fica do lado de onde vem a corrente, e a normal aponta para fora
    assert!(d.regioes[0].area_vet()[0] < 0. && d.regioes[1].area_vet()[0] > 0.);
    let v = dominio_fluido(&s, &g, &Dominio::Fora { eixo: 0, sentido: -1. }).unwrap();
    assert!(v.regioes[0].area_vet()[0] > 0.);
}

/// Sem um triângulo, o relatório traz as três arestas dele, e o domínio se recusa.
#[test]
fn superficie_aberta_lista_as_arestas_livres() {
    let mut s = cubo();
    assert!(arestas_livres(&s).is_empty());
    let g = Grade::tunel(&s, 0, 1., 8.).unwrap();
    s.tri.pop();
    let l = arestas_livres(&s);
    assert_eq!(l.len(), 3);
    // dois lados de 10 e uma diagonal de 14,142
    let soma: f64 = l.iter().map(|[a, b]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()).sum();
    assert!((soma - 34.142).abs() < 1e-3, "{soma}");
    assert!(matches!(dominio_fluido(&s, &g, &Dominio::Fora { eixo: 0, sentido: 1. }), Err(ErroDominio::Aberta(v)) if v.len() == 3));
}

/// Quatro bocas: dois furos que se cruzam no meio de um cubo. Entra por −X, sai por +X, e as outras duas
/// ficam tampadas. O bloco é de cubinhos de 10 mm, 3 × 3 × 3, sem os 5 do meio da cruz no plano XY: o fluido
/// tem 5 · 1000 = 5000 mm³ e cada tampa 100 mm².
#[test]
fn boca_que_nao_e_entrada_nem_saida_ganha_tampa() {
    let vazio = |c: [i32; 3]| c[2] == 1 && (c[1] == 1 || c[0] == 1);
    let cheio = |c: [i32; 3]| c.iter().all(|v| (0..3).contains(v)) && !vazio(c);
    let mut s = Superficie::default();
    for i in 0..27 {
        let c = [i % 3, i / 3 % 3, i / 9];
        for lado in 0..6usize {
            let e = lado / 2;
            let mut viz = c;
            viz[e] += if lado % 2 == 1 { 1 } else { -1 };
            if !cheio(c) || cheio(viz) {
                continue;
            }
            let (a, b) = ((e + 1) % 3, (e + 2) % 3);
            let mut q = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[u, v]| {
                let mut p = c.map(|x| f64::from(x) * 10.);
                p[e] += if lado % 2 == 1 { 10. } else { 0. };
                p[a] += f64::from(u) * 10.;
                p[b] += f64::from(v) * 10.;
                p
            });
            if lado % 2 == 0 {
                q.reverse();
            }
            let n = s.pos.len() as u32;
            s.pos.extend(q);
            s.tri.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        }
    }
    assert!(arestas_livres(&s).is_empty());
    let g = Grade::duto(&s, 12., &[[0., 15., 15.], [30., 15., 15.]]).unwrap();
    assert_eq!(g.aberturas.len(), 4);
    let d = dominio_fluido(&s, &g, &g.dominio(&[[0., 15., 15.], [30., 15., 15.]]).unwrap()).unwrap();
    assert!((d.volume - 5000.).abs() < 1e-6, "{}", d.volume);
    let tampas: Vec<_> = d.regiao(Papel::Tampa).collect();
    assert_eq!(tampas.len(), 2);
    for t in tampas {
        let a = t.area_vet();
        assert!((a[1].abs() - 100.).abs() < 1e-9 && a[0].abs() < 1e-9, "{a:?}");
    }
}
