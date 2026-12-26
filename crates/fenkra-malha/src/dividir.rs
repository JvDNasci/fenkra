// SPDX-License-Identifier: LGPL-2.1-or-later
//! Divisão da peça por um plano, com pinos de encaixe (B165). Os dois lados saem fechados pela booleana
//! de malha. Os pinos se acomodam sozinhos: longe da borda da seção e só onde há material dos dois lados.

use crate::booleana::{booleana, OpMalha};
use crate::cilindros::{area_do_poligono, base_do_eixo, poligono, prisma};
use crate::{add, dot, mul, secao, sub, unit, Bvh, Erro, Malha, V3};

const LADOS: usize = 48;
/// Pontos por lado da grade que procura lugar para os pinos.
const GRADE: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoEncaixe {
    /// corte liso, para colar
    Liso,
    /// furo nos dois lados e pino impresso à parte
    PinoSolto,
    /// pino de um lado e furo do outro
    MachoFemea,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Encaixe {
    pub tipo: TipoEncaixe,
    pub diametro: f64,
    /// comprimento total do pino, metade em cada lado
    pub comprimento: f64,
    /// quanto o furo é maior que o pino, no diâmetro e no comprimento
    pub folga: f64,
    pub quantos: usize,
    /// material mínimo em volta do furo
    pub parede: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Divisao {
    /// o lado de trás do plano e o lado para onde a normal aponta
    pub lados: [Malha; 2],
    /// centro de cada pino, no plano de corte
    pub pinos: Vec<V3>,
    /// malhas dos pinos soltos, no lugar
    pub soltos: Vec<Malha>,
    /// área da seção, em mm²
    pub area: f64,
}

/// O plano passa por dentro da peça?
pub fn corta(m: &Malha, o: V3, n: V3) -> bool {
    let (lo, hi) = m.pos.iter().map(|p| dot(sub(*p, o), n)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| (a.min(d), b.max(d)));
    lo < -1e-6 && hi > 1e-6
}

/// Seção em 2D: as linhas fechadas e a conta de dentro e fora por cruzamentos.
struct Secao {
    linhas: Vec<Vec<[f64; 2]>>,
}

fn dentro_de(l: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut d = false;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
            d = !d;
        }
    }
    d
}

impl Secao {
    fn dentro(&self, p: [f64; 2]) -> bool {
        self.linhas.iter().filter(|l| dentro_de(l, p)).count() % 2 == 1
    }

    /// Distância até a borda mais perto.
    fn borda(&self, p: [f64; 2]) -> f64 {
        let mut melhor = f64::INFINITY;
        for l in &self.linhas {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-300)).clamp(0., 1.);
                melhor = melhor.min((p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy));
            }
        }
        melhor
    }

    /// Área com os buracos descontados: linha dentro de um número ímpar de outras é buraco.
    fn area(&self) -> f64 {
        let area = |l: &[[f64; 2]]| {
            let soma: f64 = (0..l.len())
                .map(|i| {
                    let (a, b) = (l[i], l[(i + 1) % l.len()]);
                    a[0] * b[1] - a[1] * b[0]
                })
                .sum();
            soma.abs() / 2.
        };
        let mut total = 0.;
        for (i, l) in self.linhas.iter().enumerate() {
            let fora = self.linhas.iter().enumerate().filter(|(j, o)| *j != i && dentro_de(o, l[0])).count();
            total += if fora % 2 == 1 { -area(l) } else { area(l) };
        }
        total
    }
}

/// Lugares para os pinos: o primeiro longe do meio, cada um dos outros o mais longe possível dos já
/// postos. Com um pino só, o ponto mais folgado da seção.
fn lugares(s: &Secao, e: &Encaixe, serve: impl Fn([f64; 2]) -> bool) -> Vec<[f64; 2]> {
    let livre = (e.diametro + e.folga) / 2. + e.parede;
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in s.linhas.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let em = |k: usize, n: usize| lo[k] + (hi[k] - lo[k]) * (n as f64 + 0.5) / GRADE as f64;
    let mut bons: Vec<([f64; 2], f64)> = Vec::new();
    for i in 0..GRADE {
        for j in 0..GRADE {
            let p = [em(0, i), em(1, j)];
            if !s.dentro(p) {
                continue;
            }
            let b = s.borda(p);
            if b >= livre && serve(p) {
                bons.push((p, b));
            }
        }
    }
    if e.quantos == 1 {
        return bons.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|b| vec![b.0]).unwrap_or_default();
    }
    let longe = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let n = bons.len().max(1) as f64;
    let meio = bons.iter().fold([0.; 2], |a, (p, _)| [a[0] + p[0] / n, a[1] + p[1] / n]);
    let mut v: Vec<[f64; 2]> = Vec::new();
    while v.len() < e.quantos {
        let nota = |p: [f64; 2]| if v.is_empty() { longe(p, meio) } else { v.iter().map(|q| longe(p, *q)).fold(f64::INFINITY, f64::min) };
        let melhor = bons.iter().map(|(p, _)| (*p, nota(*p))).max_by(|a, b| a.1.total_cmp(&b.1));
        match melhor {
            Some((p, d)) if v.is_empty() || d >= 2. * livre => v.push(p),
            _ => break,
        }
    }
    v
}

/// Corta `m` pelo plano de ponto `o` e normal `n`.
pub fn dividir(m: &Malha, o: V3, n: V3, e: &Encaixe) -> Result<Divisao, Erro> {
    let fora = || Erro::Operacao("o plano de corte não passa pela peça: mude a posição dele".into());
    let n = unit(n);
    if !corta(m, o, n) {
        return Err(fora());
    }
    let (u, v) = base_do_eixo(n);
    let (a, b) = m.caixa().unwrap_or_default();
    let meio = mul(add(a, b), 0.5);
    // centro da peça levado ao plano: o bloco cobre um lado inteiro
    let c = sub(meio, mul(n, dot(sub(meio, o), n)));
    let l = m.diagonal() * 2.;
    let bloco = prisma(&[[-l, -l], [l, -l], [l, l], [-l, l]], c, u, v, 0., l);
    let mut lados = [booleana(m, &bloco, OpMalha::Subtrair)?, booleana(m, &bloco, OpMalha::Intersectar)?];
    if lados.iter().any(|x| x.tris.is_empty()) {
        return Err(fora());
    }
    let no_plano = |p: &V3| {
        let q = sub(*p, c);
        [dot(q, u), dot(q, v)]
    };
    let s = Secao { linhas: secao::cortar(m, c, n)?.iter().filter(|x| x.fechada && x.pts.len() > 2).map(|x| x.pts.iter().map(no_plano).collect()).collect() };
    let area = s.area();
    if e.tipo == TipoEncaixe::Liso || e.quantos == 0 {
        return Ok(Divisao { lados, pinos: vec![], soltos: vec![], area });
    }
    if e.diametro <= 0. || e.comprimento <= 0. || e.folga < 0. {
        return Err(Erro::Operacao("o pino precisa de diâmetro e comprimento maiores que zero".into()));
    }
    let fundo = (e.comprimento + e.folga) / 2.;
    let raio = (e.diametro + e.folga) / 2.;
    let no_lugar = |p: [f64; 2]| add(c, add(mul(u, p[0]), mul(v, p[1])));
    let bvh = Bvh::nova(m);
    // material dos dois lados, no meio do pino e em volta dele
    let serve = |p: [f64; 2]| {
        let mut pontos = vec![p];
        pontos.extend(poligono(raio + e.parede * 0.9, 8).iter().map(|q| [p[0] + q[0], p[1] + q[1]]));
        pontos.iter().all(|q| [n, mul(n, -1.)].iter().all(|d| bvh.raio(add(no_lugar(*q), mul(*d, 1e-6)), *d).is_some_and(|(t, _)| t >= fundo + e.parede)))
    };
    let furo = poligono(raio, LADOS);
    let pino = poligono(e.diametro / 2., LADOS);
    let meio_pino = e.comprimento / 2.;
    let (mut pinos, mut soltos) = (Vec::new(), Vec::new());
    for p in lugares(&s, e, serve) {
        let p = no_lugar(p);
        // o corte começa um pouco fora do plano, no lado que está vazio
        let frente = booleana(&lados[1], &prisma(&furo, p, u, v, -0.1, fundo), OpMalha::Subtrair)?;
        let atras = match e.tipo {
            TipoEncaixe::MachoFemea => booleana(&lados[0], &prisma(&pino, p, u, v, -meio_pino, meio_pino), OpMalha::Unir)?,
            _ => booleana(&lados[0], &prisma(&furo, p, u, v, -fundo, 0.1), OpMalha::Subtrair)?,
        };
        // o furo tem que sair inteiro do material: menos que isso, ele bateu num vazio
        let esperado = area_do_poligono(raio, LADOS) * fundo;
        if (lados[1].volume() - frente.volume() - esperado).abs() > 0.02 * esperado {
            continue;
        }
        lados = [atras, frente];
        pinos.push(p);
        if e.tipo == TipoEncaixe::PinoSolto {
            soltos.push(prisma(&pino, p, u, v, -meio_pino, meio_pino));
        }
    }
    Ok(Divisao { lados, pinos, soltos, area })
}

/// Cortes iguais, um eixo por vez, para cada parte caber na mesa: eixo (0 a 2) e posição.
pub fn sugerir(caixa: (V3, V3), mesa: V3) -> Vec<(usize, f64)> {
    let (a, b) = caixa;
    let mut v = Vec::new();
    for i in 0..3 {
        let l = b[i] - a[i];
        // um pouco menos que a mesa: sobra lugar para a contração e para a borda
        let partes = if l <= mesa[i] { 1 } else { (l / (mesa[i] * 0.95)).ceil() as usize };
        v.extend((1..partes).map(|k| (i, a[i] + l * k as f64 / partes as f64)));
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cilindros::cilindros;
    use crate::teste::caixa;

    const E: Encaixe = Encaixe { tipo: TipoEncaixe::PinoSolto, diametro: 6., comprimento: 16., folga: 0.4, quantos: 2, parede: 2. };
    const X: V3 = [1., 0., 0.];

    /// Furo de 6,4 com (16 + 0,4)/2 = 8,2 de fundo.
    fn furo() -> f64 {
        area_do_poligono(3.2, LADOS) * 8.2
    }

    /// Barra 100 x 30 x 20 cortada em x = 40: 24000 e 36000 mm³, seção de 600 mm².
    #[test]
    fn corte_liso_reparte_o_volume_e_da_a_area_da_secao() {
        let d = dividir(&caixa([100., 30., 20.]), [40., 0., 0.], X, &Encaixe { tipo: TipoEncaixe::Liso, ..E }).unwrap();
        assert!((d.lados[0].volume() - 24000.).abs() < 1e-6 && (d.lados[1].volume() - 36000.).abs() < 1e-6);
        assert!((d.area - 600.).abs() < 1e-6);
        assert!(d.lados.iter().all(|l| l.diagnostico().estanque()));
        assert!((d.lados[0].caixa().unwrap().1[0] - 40.).abs() < 1e-9 && d.pinos.is_empty());
    }

    #[test]
    fn pino_solto_fura_os_dois_lados_com_a_folga() {
        let d = dividir(&caixa([100., 30., 20.]), [40., 0., 0.], X, &E).unwrap();
        assert_eq!((d.pinos.len(), d.soltos.len()), (2, 2));
        assert!((d.lados[0].volume() - (24000. - 2. * furo())).abs() < 1e-3, "{}", d.lados[0].volume());
        assert!((d.lados[1].volume() - (36000. - 2. * furo())).abs() < 1e-3);
        assert!((d.soltos[0].volume() - area_do_poligono(3., LADOS) * 16.).abs() < 1e-6);
        let c = cilindros(&d.lados[0]);
        assert!(c.len() == 2 && c.iter().all(|c| c.furo && (c.diametro() - 6.4).abs() < 1e-6), "{c:?}");
        // a borda da seção fica a pelo menos 3,2 + 2 do centro do pino
        for p in &d.pinos {
            assert!((p[0] - 40.).abs() < 1e-9 && p[1] >= 5.2 && p[1] <= 24.8 && p[2] >= 5.2 && p[2] <= 14.8, "{p:?}");
        }
    }

    #[test]
    fn macho_e_femea_somam_de_um_lado_e_tiram_do_outro() {
        let d = dividir(&caixa([100., 30., 20.]), [40., 0., 0.], X, &Encaixe { tipo: TipoEncaixe::MachoFemea, quantos: 1, ..E }).unwrap();
        assert!((d.lados[0].volume() - (24000. + area_do_poligono(3., LADOS) * 8.)).abs() < 1e-3);
        assert!((d.lados[1].volume() - (36000. - furo())).abs() < 1e-3);
        assert!((d.lados[0].caixa().unwrap().1[0] - 48.).abs() < 1e-9 && d.soltos.is_empty());
    }

    #[test]
    fn secao_estreita_ou_rasa_nao_recebe_pino_e_plano_fora_da_erro() {
        // 8 mm de largura não comporta 6,4 + 2 x 2
        assert!(dividir(&caixa([100., 8., 20.]), [40., 0., 0.], X, &E).unwrap().pinos.is_empty());
        // a 5 mm da ponta não há fundo para 8,2
        assert!(dividir(&caixa([100., 30., 20.]), [5., 0., 0.], X, &E).unwrap().pinos.is_empty());
        assert!(dividir(&caixa([100., 30., 20.]), [500., 0., 0.], X, &E).is_err());
    }

    #[test]
    fn sugestao_faz_cada_parte_caber() {
        assert!(sugerir(([0.; 3], [100., 50., 20.]), [200.; 3]).is_empty());
        // 500 em mesa de 200: 500 / 190 pede 3 partes, cortes a 1/3 e 2/3
        let s = sugerir(([0.; 3], [500., 50., 20.]), [200.; 3]);
        assert_eq!(s.len(), 2);
        assert!(s[0].0 == 0 && (s[0].1 - 500. / 3.).abs() < 1e-9 && (s[1].1 - 1000. / 3.).abs() < 1e-9);
    }
}
