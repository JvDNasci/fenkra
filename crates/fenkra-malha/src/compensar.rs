// SPDX-License-Identifier: LGPL-2.1-or-later
//! Compensação da peça para a impressora (B172, B166): folga nos furos redondos, topo em gota no furo
//! deitado e contração por eixo. Recebe a peça já na posição de impressão, com Z para cima, e devolve
//! outra malha: quem chama continua com a original.

use crate::booleana::{booleana, OpMalha};
use crate::cilindros::{base_do_eixo, cilindros, poligono, prisma, Cilindro};
use crate::{cross, mul, sub, unit, Andamento, Erro, Malha, V3};
use std::f64::consts::{PI, TAU};

/// Furo com o eixo a menos disto da horizontal ganha a gota, em graus.
const DEITADO: f64 = 30.;

#[derive(Clone, Debug, PartialEq)]
pub struct OpcoesCompensar {
    /// quanto o diâmetro do furo cresce, em mm
    pub folga_furo: f64,
    pub gota: bool,
    /// só furo deste diâmetro para cima ganha gota
    pub gota_de: f64,
    /// ângulo do teto da gota com a vertical, em graus
    pub teto: f64,
    /// quanto o material encolhe em X, Y e Z da mesa, em %
    pub contracao: V3,
    /// eixos que já têm a sua folga (furo de pino de encaixe): ponto e direção
    pub poupar: Vec<(V3, V3)>,
}

/// O que mudou num furo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuroTratado {
    pub centro: V3,
    pub antes: f64,
    pub depois: f64,
    pub gota: bool,
}

/// Fator que cresce a peça para ela encolher `contracao` por cento e ficar na medida.
pub fn fator(contracao: f64) -> f64 {
    1. / (1. - contracao / 100.)
}

/// Contração medida num cupom: quanto faltou, em % da medida do projeto.
pub fn contracao_medida(projeto: f64, medido: f64) -> f64 {
    (1. - medido / projeto) * 100.
}

/// Lados para o corte passar inteiro por fora do furo velho, que é um polígono inscrito.
fn lados(raio: f64, folga: f64) -> usize {
    let c = 1. - (folga / 4.).clamp(raio * 1e-4, raio * 0.5) / raio;
    ((PI / c.acos()).ceil() as usize).clamp(96, 720)
}

/// Perfil em gota, com a ponta em +v: arco e duas retas tangentes que se encontram a `raio / sen(teto)`.
pub fn gota(raio: f64, teto: f64, lados: usize) -> Vec<[f64; 2]> {
    let t = teto.clamp(20., 70.).to_radians();
    let (de, ate) = (PI - t, TAU + t);
    let n = (lados as f64 * (ate - de) / TAU).ceil() as usize;
    let mut p: Vec<[f64; 2]> = (0..=n)
        .map(|i| {
            let a = de + (ate - de) * i as f64 / n as f64;
            [raio * a.cos(), raio * a.sin()]
        })
        .collect();
    p.push([0., raio / t.sin()]);
    p
}

fn corte(c: &Cilindro, depois: f64, folga: f64, em_gota: bool, teto: f64) -> Malha {
    let raio = depois / 2.;
    let n = lados(raio, folga);
    // passa um pouco da boca que sai no ar; no fundo do furo cego para onde ele parava
    let sobra = |aberta: bool| if aberta { 0.05 + folga } else { 0. };
    let (t0, t1) = (-c.meio - sobra(c.aberto[0]), c.meio + sobra(c.aberto[1]));
    if em_gota {
        let cima = unit(sub([0., 0., 1.], mul(c.eixo, c.eixo[2])));
        prisma(&gota(raio, teto, n), c.centro, cross(cima, c.eixo), cima, t0, t1)
    } else {
        let (u, v) = base_do_eixo(c.eixo);
        prisma(&poligono(raio, n), c.centro, u, v, t0, t1)
    }
}

/// Aplica folga, gota e contração, nesta ordem: a contração cresce tudo, inclusive a folga, e por isso a
/// folga sai na medida depois que o material encolhe.
pub fn compensar(m: &Malha, o: &OpcoesCompensar, andamento: &Andamento) -> Result<(Malha, Vec<FuroTratado>), Erro> {
    if o.contracao.iter().any(|c| !(-20. ..=20.).contains(c)) {
        return Err(Erro::Operacao("a contração deve ficar entre -20 e 20 %".into()));
    }
    if !(0. ..=5.).contains(&o.folga_furo) {
        return Err(Erro::Operacao("a folga dos furos deve ficar entre 0 e 5 mm".into()));
    }
    let mut r = m.soldada();
    let mut tratados = Vec::new();
    if o.folga_furo > 0. || o.gota {
        let furos: Vec<Cilindro> = cilindros(&r).into_iter().filter(|c| c.furo && !o.poupar.iter().any(|(p, d)| c.no_eixo(*p, *d))).collect();
        for (i, c) in furos.iter().enumerate() {
            andamento.conferir()?;
            andamento.avisar(i as f64 / furos.len() as f64);
            let deitado = c.eixo[2].abs() < DEITADO.to_radians().sin();
            let em_gota = o.gota && deitado && c.diametro() >= o.gota_de - 1e-6;
            if !em_gota && o.folga_furo <= 0. {
                continue;
            }
            let depois = c.diametro() + o.folga_furo;
            r = booleana(&r, &corte(c, depois, o.folga_furo, em_gota, o.teto), OpMalha::Subtrair)?;
            tratados.push(FuroTratado { centro: c.centro, antes: c.diametro(), depois, gota: em_gota });
        }
        if r.tris.is_empty() {
            return Err(Erro::Operacao("a folga dos furos comeu a peça inteira: diminua a folga".into()));
        }
    }
    Ok((r, tratados))
}

/// Matriz da contração: cresce a partir do meio do fundo, para a peça continuar na mesa.
pub fn escala(m: &Malha, contracao: V3) -> [f64; 12] {
    let (a, b) = m.caixa().unwrap_or_default();
    let fixo = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., a[2]];
    let k = contracao.map(fator);
    let mut e = [0.; 12];
    for i in 0..3 {
        e[i * 5] = k[i];
        e[i * 4 + 3] = fixo[i] * (1. - k[i]);
    }
    e
}

/// Medidas do cupom em X, Y e Z, em mm.
pub const CUPOM: V3 = [100., 100., 50.];

/// Cupom de teste: três barras em esquadro, uma por eixo. A pessoa imprime, mede e digita.
pub fn cupom() -> Result<Malha, Erro> {
    let bloco = |l: V3| prisma(&[[0., 0.], [l[0], 0.], [l[0], l[1]], [0., l[1]]], [0.; 3], [1., 0., 0.], [0., 1., 0.], 0., l[2]);
    let [x, y, z] = CUPOM;
    let em_l = booleana(&bloco([x, 10., 5.]), &bloco([10., y, 5.]), OpMalha::Unir)?;
    let mut m = booleana(&em_l, &bloco([10., 10., z]), OpMalha::Unir)?;
    m.nome = "Cupom".into();
    Ok(m)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cilindros::testes::placa_furada;
    use crate::teste::caixa;

    fn nada() -> OpcoesCompensar {
        OpcoesCompensar { folga_furo: 0., gota: false, gota_de: 0., teto: 45., contracao: [0.; 3], poupar: vec![] }
    }

    fn rodar(m: &Malha, o: &OpcoesCompensar) -> (Malha, Vec<FuroTratado>) {
        let r = compensar(m, o, &Andamento::default()).unwrap();
        assert!(r.0.diagnostico().estanque(), "{:?}", r.0.diagnostico());
        r
    }

    #[test]
    fn sem_opcao_a_peca_sai_igual() {
        let c = caixa([10., 20., 30.]);
        let (m, f) = rodar(&c, &nada());
        assert!(f.is_empty() && m == c.soldada());
    }

    /// Placa 40 x 30 x 10 com furo de 8: folga de 0,4 leva a 8,4. Volume: 12000 - π·4,2²·10 = 11445,8.
    #[test]
    fn folga_cresce_o_furo_e_nao_mexe_no_contorno() {
        let p = placa_furada([40., 30., 10.], [20., 15., 5.], [0., 0., 1.], 8.);
        let (m, f) = rodar(&p, &OpcoesCompensar { folga_furo: 0.4, ..nada() });
        assert!((m.volume() - (12000. - PI * 4.2 * 4.2 * 10.)).abs() < 1., "{}", m.volume());
        assert!((m.caixa().unwrap().1[0] - 40.).abs() < 1e-9);
        assert!(f.len() == 1 && (f[0].depois - 8.4).abs() < 1e-6 && !f[0].gota);
        // furo de encaixe fica como está
        let (m, f) = rodar(&p, &OpcoesCompensar { folga_furo: 0.4, poupar: vec![([20., 15., 0.], [0., 0., 1.])], ..nada() });
        assert!(f.is_empty() && (m.volume() - p.volume()).abs() < 1e-9);
    }

    /// Gota de 45°: 3/4 do círculo mais um quadrado de lado r. Com r = 5 e 10 mm de fundo, a área é
    /// 3π·25/4 + 25 = 83,905 e o volume da placa 40 x 10 x 30 é 12000 - 839,05 = 11160,95.
    #[test]
    fn gota_no_furo_deitado_tem_a_area_da_conta_e_aponta_para_cima() {
        let p = placa_furada([40., 10., 30.], [20., 5., 15.], [0., 1., 0.], 10.);
        let (m, f) = rodar(&p, &OpcoesCompensar { gota: true, ..nada() });
        assert!((m.volume() - (12000. - (3. * PI * 25. / 4. + 25.) * 10.)).abs() < 1., "{}", m.volume());
        assert!(f[0].gota);
        // a ponta fica a 5·√2 acima do centro
        let alto = m.pos.iter().filter(|q| q[2] < 29.).map(|q| q[2]).fold(0., f64::max);
        assert!((alto - (15. + 5. * 2f64.sqrt())).abs() < 1e-6, "{alto}");
        // furo em pé e furo menor que o limite não ganham gota
        let em_pe = placa_furada([40., 30., 10.], [20., 15., 5.], [0., 0., 1.], 10.);
        assert!(rodar(&em_pe, &OpcoesCompensar { gota: true, ..nada() }).1.is_empty());
        assert!(rodar(&p, &OpcoesCompensar { gota: true, gota_de: 12., ..nada() }).1.is_empty());
    }

    /// Contração de 2 % em X: 100 / 0,98 = 102,0408; 1 % em Y: 50 / 0,99 = 50,5051; Z fica.
    #[test]
    fn contracao_cresce_cada_eixo_e_a_peca_fica_na_mesa() {
        let c = caixa([100., 50., 20.]);
        let (a, b) = c.transformada(&escala(&c, [2., 1., 0.])).caixa().unwrap();
        assert!((b[0] - a[0] - 102.040816).abs() < 1e-5 && (b[1] - a[1] - 50.505051).abs() < 1e-5);
        assert!(a[2].abs() < 1e-12 && (b[2] - 20.).abs() < 1e-9);
        assert!((contracao_medida(100., 98.) - 2.).abs() < 1e-12);
        assert!(compensar(&c, &OpcoesCompensar { contracao: [50., 0., 0.], ..nada() }, &Andamento::default()).is_err());
    }

    /// Barras de 100 x 10 x 5, 10 x 90 x 5 e 10 x 10 x 45: 5000 + 4500 + 4500 = 14000 mm³.
    #[test]
    fn cupom_fecha_com_o_volume_da_conta() {
        let c = cupom().unwrap();
        assert!(c.diagnostico().estanque() && (c.volume() - 14000.).abs() < 1e-6);
        let alto = c.caixa().unwrap().1;
        assert!((0..3).all(|i| (alto[i] - CUPOM[i]).abs() < 1e-9));
    }
}
