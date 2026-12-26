// SPDX-License-Identifier: LGPL-2.1-or-later
//! A peça está pronta para imprimir? (B164) Cada pergunta vira um item com sinal verde, amarelo ou
//! vermelho, os lugares em que falha e o que fazer.
//!
//! Os limites vêm de quem chama: são sugestão de partida de cada processo, não norma. A parede sai por
//! raio: de cada ponto da casca, para dentro, até a face do outro lado.

use crate::andamento::Andamento;
use crate::cilindros::cilindros;
use crate::impressao::{balanco, giro_para_baixo, Achado, Conferencia};
use crate::{add, dot, mul, norma, normal_area, sub, unit, Bvh, Erro, Malha, V3};

/// Lugares mostrados por item: mais que isto vira lista que ninguém lê.
const TETO_LUGARES: usize = 20;
/// Pares de partes soltas conferidos na folga.
const TETO_PARTES: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limites {
    /// parede mais fina que imprime, em mm
    pub parede: f64,
    /// menor furo, em mm de diâmetro
    pub furo: f64,
    /// menor pino, em mm de diâmetro
    pub pino: f64,
    /// menor vão entre partes que devem sair soltas, em mm
    pub folga: f64,
    /// maior ângulo com a vertical sem apoio, em graus; 90 desliga
    pub balanco: f64,
    /// pó ou resina presos num vazio fechado estragam a peça
    pub prende: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tipo {
    Fechada,
    Cabe,
    Parede,
    Balanco,
    Furo,
    Pino,
    Folga,
    Vazio,
}

impl Tipo {
    pub const TODOS: [Tipo; 8] = [Tipo::Fechada, Tipo::Cabe, Tipo::Parede, Tipo::Balanco, Tipo::Furo, Tipo::Pino, Tipo::Folga, Tipo::Vazio];

    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Fechada => "Malha fechada",
            Tipo::Cabe => "Cabe no volume",
            Tipo::Parede => "Parede fina",
            Tipo::Balanco => "Balanço sem apoio",
            Tipo::Furo => "Furo pequeno",
            Tipo::Pino => "Pino fino",
            Tipo::Folga => "Vão entre partes",
            Tipo::Vazio => "Vazio fechado",
        }
    }

    /// O que a pessoa faz quando o item não passa.
    pub fn correcao(self) -> &'static str {
        match self {
            Tipo::Fechada => "Repare o corpo com o comando Reparar malha, ou refaça o sólido aberto.",
            Tipo::Cabe => "Deite a peça em outra face, ou divida em partes neste painel.",
            Tipo::Parede => "Engrosse a parede no modelo até passar do limite.",
            Tipo::Balanco => "Gire a peça, troque a face por um chanfro, ou deixe o fatiador pôr suporte.",
            Tipo::Furo => "Aumente o furo, ou fure com broca depois de imprimir.",
            Tipo::Pino => "Engrosse o pino, ou use um pino de metal.",
            Tipo::Folga => "Aumente o vão: partes tão perto saem coladas.",
            Tipo::Vazio => "Abra um furo de saída: o material fica preso dentro do vazio.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Bom,
    Atencao,
    Ruim,
}

/// Um lugar da peça: onde, quanto mede ali e o tamanho para a vista enquadrar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lugar {
    pub ponto: V3,
    /// mm, ou mm² no balanço
    pub valor: f64,
    pub raio: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub tipo: Tipo,
    pub nivel: Nivel,
    pub lugares: Vec<Lugar>,
    /// triângulos do mapa no 3D
    pub tris: Vec<u32>,
    /// o pior valor medido, quando há o que medir
    pub medida: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analise {
    pub itens: Vec<Item>,
    /// espessura em cada triângulo de parede fina, na mesma ordem de `tris` do item Parede
    pub espessuras: Vec<f64>,
}

impl Analise {
    pub fn nivel(&self) -> Nivel {
        self.itens.iter().map(|i| i.nivel).max().unwrap_or(Nivel::Bom)
    }

    pub fn item(&self, t: Tipo) -> Option<&Item> {
        self.itens.iter().find(|i| i.tipo == t)
    }
}

/// Fica com os piores lugares que não estão em cima uns dos outros. `lista` já vem do pior ao melhor.
fn espalhar(lista: impl Iterator<Item = Lugar>, distancia: f64) -> Vec<Lugar> {
    let mut v: Vec<Lugar> = Vec::new();
    for l in lista {
        if v.len() >= TETO_LUGARES {
            break;
        }
        if v.iter().all(|o| norma(sub(o.ponto, l.ponto)) > distancia) {
            v.push(l);
        }
    }
    v
}

/// Centros de `k` x `k` pedaços iguais de um triângulo.
fn amostras([a, b, c]: [V3; 3], k: usize) -> Vec<V3> {
    let (e, f) = (mul(sub(b, a), 1. / k as f64), mul(sub(c, a), 1. / k as f64));
    let em = |x: f64, y: f64| add(a, add(mul(e, x), mul(f, y)));
    let mut v = Vec::with_capacity(k * k);
    for i in 0..k {
        for j in 0..k - i {
            v.push(em(i as f64 + 1. / 3., j as f64 + 1. / 3.));
            if i + j + 1 < k {
                v.push(em(i as f64 + 2. / 3., j as f64 + 2. / 3.));
            }
        }
    }
    v
}

/// Triângulos com parede mais fina que `minimo`, com a espessura e o ponto, do mais fino ao mais
/// grosso, e a menor parede da peça toda.
fn paredes(m: &Malha, bvh: &Bvh, minimo: f64, andamento: &Andamento) -> Result<(Vec<(f64, u32, V3)>, Option<f64>), Erro> {
    let diagonal = m.diagonal();
    let passo = (2. * minimo).max(diagonal / 60.).max(1e-6);
    let folga = diagonal * 1e-7;
    let (mut finas, mut menor) = (Vec::new(), None::<f64>);
    for (i, t) in m.tris.iter().enumerate() {
        if i % 2048 == 0 {
            andamento.conferir()?;
            andamento.avisar(i as f64 / m.tris.len() as f64);
        }
        let v = t.map(|k| m.pos[k as usize]);
        let n = normal_area(v[0], v[1], v[2]);
        let area = norma(n) / 2.;
        if area <= 1e-14 * diagonal * diagonal {
            continue;
        }
        let d = mul(unit(n), -1.);
        let k = ((area.sqrt() / passo).ceil() as usize).clamp(1, 12);
        let mut pior: Option<(f64, V3)> = None;
        for p in amostras(v, k) {
            let Some((dist, f)) = bvh.raio(add(p, mul(d, folga)), d) else { continue };
            let [a, b, c] = m.tris[f as usize].map(|q| m.pos[q as usize]);
            // perto de uma quina o raio sai pela face ao lado: isso é canto, não parede
            if dot(unit(normal_area(a, b, c)), d) < 0.5 {
                continue;
            }
            let e = dist + folga;
            if pior.is_none_or(|x| e < x.0) {
                pior = Some((e, p));
            }
        }
        if let Some((e, p)) = pior {
            menor = Some(menor.map_or(e, |x| x.min(e)));
            if e < minimo - 1e-6 {
                finas.push((e, i as u32, p));
            }
        }
    }
    finas.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok((finas, menor))
}

/// Menor vão entre duas cascas, pelos vértices de uma contra as faces da outra.
fn vao(a: &Malha, ba: &Bvh, b: &Malha, bb: &Bvh) -> Option<(f64, V3)> {
    let de = |m: &Malha, o: &Bvh| m.pos.iter().filter_map(|p| o.mais_proximo(*p).map(|q| (q.distancia, mul(add(*p, q.ponto), 0.5)))).min_by(|x, y| x.0.total_cmp(&y.0));
    [de(a, bb), de(b, ba)].into_iter().flatten().min_by(|x, y| x.0.total_cmp(&y.0))
}

/// Confere a peça já na posição de impressão. `m` deve ser a malha soldada de onde saiu a `conferencia`.
pub fn analisar(m: &Malha, l: &Limites, conferencia: &Conferencia, andamento: &Andamento) -> Result<Analise, Erro> {
    let mut itens = Vec::new();
    let tem = |a: &[Achado]| conferencia.achados.iter().any(|x| a.contains(x));
    let aberta = tem(&[Achado::NaoEstanque, Achado::NaoManifold, Achado::Normais]);
    let bordas: Vec<Lugar> = if aberta {
        let centro = |a: u32, b: u32| mul(add(m.pos[a as usize], m.pos[b as usize]), 0.5);
        espalhar(crate::diagnostico::arestas_vivas(m, 180., true).into_iter().map(|(a, b)| { let c = norma(sub(m.pos[a as usize], m.pos[b as usize])); Lugar { ponto: centro(a, b), valor: c, raio: c } }), m.diagonal() * 0.05)
    } else {
        vec![]
    };
    let cruza = tem(&[Achado::Cruzamentos]);
    itens.push(Item { tipo: Tipo::Fechada, nivel: if aberta { Nivel::Ruim } else if cruza { Nivel::Atencao } else { Nivel::Bom }, lugares: bordas, tris: vec![], medida: None });
    itens.push(Item { tipo: Tipo::Cabe, nivel: if tem(&[Achado::ForaDaMesa]) { Nivel::Ruim } else { Nivel::Bom }, lugares: vec![], tris: vec![], medida: None });
    if m.tris.is_empty() {
        return Ok(Analise { itens, espessuras: vec![] });
    }
    let perto = m.diagonal() * 0.08;

    let b = if l.balanco < 89.9 { balanco(m, l.balanco) } else { Default::default() };
    let mut faces: Vec<Lugar> = b.triangulos.iter().map(|t| {
        let [p, q, r] = m.tris[*t as usize].map(|i| m.pos[i as usize]);
        let area = norma(normal_area(p, q, r)) / 2.;
        Lugar { ponto: mul(add(add(p, q), r), 1. / 3.), valor: area, raio: area.sqrt() }
    }).collect();
    faces.sort_by(|a, b| b.valor.total_cmp(&a.valor));
    itens.push(Item { tipo: Tipo::Balanco, nivel: if b.area > 1e-6 { Nivel::Atencao } else { Nivel::Bom }, lugares: espalhar(faces.into_iter(), perto), medida: (b.area > 1e-6).then_some(b.area), tris: b.triangulos });

    // dentro e fora só fazem sentido numa casca fechada
    if aberta {
        return Ok(Analise { itens, espessuras: vec![] });
    }
    andamento.etapa("Medindo as paredes");
    let bvh = Bvh::nova(m);
    let (finas, menor) = paredes(m, &bvh, l.parede, andamento)?;
    itens.push(Item {
        tipo: Tipo::Parede,
        nivel: if finas.is_empty() { Nivel::Bom } else { Nivel::Ruim },
        lugares: espalhar(finas.iter().map(|(e, _, p)| Lugar { ponto: *p, valor: *e, raio: (e * 4.).max(l.parede * 4.) }), perto),
        tris: finas.iter().map(|f| f.1).collect(),
        medida: menor,
    });

    andamento.etapa("Procurando furos e pinos");
    let redondos = cilindros(m);
    for (tipo, furo, minimo) in [(Tipo::Furo, true, l.furo), (Tipo::Pino, false, l.pino)] {
        let mut v: Vec<_> = redondos.iter().filter(|c| c.furo == furo).collect();
        v.sort_by(|a, b| a.raio.total_cmp(&b.raio));
        let ruins: Vec<_> = v.iter().filter(|c| c.diametro() < minimo - 1e-6).collect();
        itens.push(Item {
            tipo,
            nivel: if ruins.is_empty() { Nivel::Bom } else { Nivel::Atencao },
            lugares: ruins.iter().take(TETO_LUGARES).map(|c| Lugar { ponto: c.centro, valor: c.diametro(), raio: c.meio.max(c.raio) }).collect(),
            tris: ruins.iter().flat_map(|c| c.tris.iter().copied()).collect(),
            medida: v.first().map(|c| c.diametro()),
        });
    }
    andamento.conferir()?;

    andamento.etapa("Conferindo partes e vazios");
    let partes = m.componentes();
    let (cheias, ocas): (Vec<_>, Vec<_>) = partes.into_iter().partition(|p| p.volume() >= 0.);
    if cheias.len() > 1 {
        let postas: Vec<(Malha, Bvh)> = cheias.into_iter().take(TETO_PARTES).map(|p| { let b = Bvh::nova(&p); (p, b) }).collect();
        let mut vaos = Vec::new();
        for (i, (a, ba)) in postas.iter().enumerate() {
            andamento.conferir()?;
            for (b, bb) in &postas[i + 1..] {
                vaos.extend(vao(a, ba, b, bb));
            }
        }
        vaos.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ruins: Vec<Lugar> = vaos.iter().filter(|v| v.0 < l.folga - 1e-6).take(TETO_LUGARES).map(|v| Lugar { ponto: v.1, valor: v.0, raio: l.folga * 8. }).collect();
        itens.push(Item { tipo: Tipo::Folga, nivel: if ruins.is_empty() { Nivel::Bom } else { Nivel::Ruim }, lugares: ruins, tris: vec![], medida: vaos.first().map(|v| v.0) });
    }
    let vazios: Vec<Lugar> = ocas.iter().filter_map(|o| o.caixa().map(|(a, b)| Lugar { ponto: mul(add(a, b), 0.5), valor: -o.volume(), raio: norma(sub(b, a)) / 2. })).collect();
    itens.push(Item {
        tipo: Tipo::Vazio,
        nivel: if vazios.is_empty() { Nivel::Bom } else if l.prende { Nivel::Ruim } else { Nivel::Atencao },
        medida: (!vazios.is_empty()).then(|| vazios.iter().map(|v| v.valor).sum()),
        lugares: vazios.into_iter().take(TETO_LUGARES).collect(),
        tris: vec![],
    });
    Ok(Analise { itens, espessuras: finas.iter().map(|f| f.0).collect() })
}

/// Um jeito de apoiar a peça na mesa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posicao {
    /// face que vai para a mesa
    pub normal: V3,
    /// área sem apoio, em mm²
    pub balanco: f64,
    pub altura: f64,
    pub cabe: bool,
}

/// Compara as faces planas em que a peça para em pé e ordena: primeiro quem cabe, depois quem tem menos
/// área sem apoio, depois a mais baixa.
pub fn posicoes(m: &Malha, mesa: V3, limite: f64, andamento: &Andamento) -> Result<Vec<Posicao>, Erro> {
    let mut grupos: std::collections::HashMap<[i32; 3], (f64, V3, f64)> = std::collections::HashMap::new();
    for t in &m.tris {
        let [a, b, c] = t.map(|i| m.pos[i as usize]);
        let n = normal_area(a, b, c);
        if norma(n) <= 0. {
            continue;
        }
        let u = unit(n);
        let g = grupos.entry(u.map(|x| (x * 100.).round() as i32)).or_insert((0., u, f64::NEG_INFINITY));
        g.0 += norma(n) / 2.;
        g.2 = g.2.max(dot(a, g.1));
    }
    let tolerancia = m.diagonal() * 1e-4;
    let mut faces: Vec<_> = grupos.into_iter().collect();
    // a chave desempata: a mesma peça dá sempre a mesma resposta
    faces.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0).then(a.0.cmp(&b.0)));
    // só para em pé na face que está no extremo da peça
    let apoios: Vec<V3> = faces.into_iter().map(|f| f.1).filter(|(_, n, d)| m.pos.iter().all(|p| dot(*p, *n) <= d + tolerancia)).map(|f| f.1).take(24).collect();
    let mut v = Vec::new();
    for (i, n) in apoios.iter().enumerate() {
        andamento.conferir()?;
        andamento.avisar(i as f64 / apoios.len() as f64);
        let posta = m.transformada(&giro_para_baixo(*n));
        let Some((a, b)) = posta.caixa() else { continue };
        let area = if limite < 89.9 { balanco(&posta, limite).area } else { 0. };
        v.push(Posicao { normal: *n, balanco: area, altura: b[2] - a[2], cabe: (0..3).all(|k| b[k] - a[k] <= mesa[k] + 1e-9) });
    }
    v.sort_by(|a, b| b.cabe.cmp(&a.cabe).then((a.balanco * 100.).round().total_cmp(&(b.balanco * 100.).round())).then((a.altura * 1000.).round().total_cmp(&(b.altura * 1000.).round())));
    Ok(v)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::booleana::{booleana, OpMalha};
    use crate::cilindros::testes::placa_furada;
    use crate::impressao::conferir;
    use crate::teste::*;

    const L: Limites = Limites { parede: 0.8, furo: 2., pino: 2., folga: 0.4, balanco: 45., prende: true };

    fn em(mut m: Malha, d: V3) -> Malha {
        m.pos.iter_mut().for_each(|p| *p = add(*p, d));
        m
    }

    fn rodar(m: &Malha, l: &Limites) -> Analise {
        analisar(m, l, &conferir(m, Some([200., 200., 200.])), &Andamento::default()).unwrap()
    }

    fn nivel(a: &Analise, t: Tipo) -> Nivel {
        a.item(t).unwrap().nivel
    }

    #[test]
    fn bloco_passa_em_tudo() {
        let a = rodar(&caixa([20., 20., 20.]), &L);
        assert_eq!(a.nivel(), Nivel::Bom, "{a:?}");
        assert!((a.item(Tipo::Parede).unwrap().medida.unwrap() - 20.).abs() < 1e-3);
    }

    /// Caneca quadrada de 20 com o miolo de 19: sobram paredes de 0,5 mm e fundo de 5 mm.
    #[test]
    fn parede_de_meio_milimetro_aparece_com_a_medida() {
        let m = booleana(&caixa([20., 20., 20.]), &em(caixa([19., 19., 20.]), [0.5, 0.5, 5.]), OpMalha::Subtrair).unwrap();
        let a = rodar(&m, &L);
        let p = a.item(Tipo::Parede).unwrap();
        assert_eq!(p.nivel, Nivel::Ruim);
        assert!((p.medida.unwrap() - 0.5).abs() < 1e-3, "{:?}", p.medida);
        assert!(!p.tris.is_empty() && p.lugares.iter().all(|l| l.valor < 0.8));
        // com o limite abaixo da parede, passa
        assert_eq!(nivel(&rodar(&m, &Limites { parede: 0.4, ..L }), Tipo::Parede), Nivel::Bom);
    }

    #[test]
    fn furo_de_um_e_meio_avisa_e_o_de_tres_passa() {
        let com = |d| rodar(&placa_furada([30., 30., 5.], [15., 15., 2.], [0., 0., 1.], d), &L);
        let a = com(1.5);
        let f = a.item(Tipo::Furo).unwrap();
        assert_eq!((f.nivel, f.lugares.len()), (Nivel::Atencao, 1));
        assert!((f.lugares[0].valor - 1.5).abs() < 1e-6);
        assert_eq!(nivel(&com(3.), Tipo::Furo), Nivel::Bom);
    }

    /// Laje 30 x 10 sobre pilar 10 x 10: sobram 2 x 10 x 10 = 200 mm² no ar.
    #[test]
    fn marquise_tem_a_area_da_conta_e_virada_nao_tem_nenhuma() {
        let t = booleana(&em(caixa([10., 10., 20.]), [10., 0., 0.]), &em(caixa([30., 10., 5.]), [0., 0., 20.]), OpMalha::Unir).unwrap();
        let a = rodar(&t, &L);
        assert!((a.item(Tipo::Balanco).unwrap().medida.unwrap() - 200.).abs() < 1e-6);
        assert_eq!(nivel(&rodar(&t, &Limites { balanco: 90., ..L }), Tipo::Balanco), Nivel::Bom, "pó não precisa de apoio");
        // deitada de costas ou de cabeça para baixo não sobra nada no ar; a mais baixa é a deitada, com 10
        let p = posicoes(&t, [200.; 3], 45., &Andamento::default()).unwrap();
        assert!(p[0].balanco < 1e-6 && (p[0].altura - 10.).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn posicao_que_cabe_vem_antes() {
        // 10 x 20 x 90 numa mesa de 100 x 100 x 50: só deitada
        let p = posicoes(&caixa([10., 20., 90.]), [100., 100., 50.], 45., &Andamento::default()).unwrap();
        assert_eq!(p.len(), 6);
        assert!(p[0].cabe && (p[0].altura - 10.).abs() < 1e-9);
        assert_eq!(p.iter().filter(|x| !x.cabe).count(), 2);
    }

    #[test]
    fn vazio_fechado_e_vao_entre_partes() {
        // cubo de 20 com bolha de 10: o vazio tem 1000 mm³
        let mut bolha = em(caixa([10., 10., 10.]), [5., 5., 5.]);
        bolha.tris.iter_mut().for_each(|t| t.swap(1, 2));
        let oca = crate::juntar([&caixa([20., 20., 20.]), &bolha]);
        let a = rodar(&oca, &L);
        assert_eq!(nivel(&a, Tipo::Vazio), Nivel::Ruim);
        assert!((a.item(Tipo::Vazio).unwrap().medida.unwrap() - 1000.).abs() < 1e-6);
        assert_eq!(nivel(&rodar(&oca, &Limites { prende: false, ..L }), Tipo::Vazio), Nivel::Atencao);

        let duas = crate::juntar([&caixa([10., 10., 10.]), &em(caixa([10., 10., 10.]), [10.25, 0., 0.])]);
        let a = rodar(&duas, &L);
        let f = a.item(Tipo::Folga).unwrap();
        assert!(f.nivel == Nivel::Ruim && (f.medida.unwrap() - 0.25).abs() < 1e-9, "{f:?}");
    }

    #[test]
    fn aberta_para_na_malha_e_cancelar_devolve_erro() {
        let mut m = caixa([10., 10., 10.]);
        m.tris.pop();
        let a = rodar(&m, &L);
        let f = a.item(Tipo::Fechada).unwrap();
        assert!(f.nivel == Nivel::Ruim && !f.lugares.is_empty());
        assert!(a.item(Tipo::Parede).is_none(), "sem dentro não há parede");
        let parar = Andamento::default();
        parar.cancelar();
        let c = caixa([10., 10., 10.]);
        assert!(analisar(&c, &L, &conferir(&c, None), &parar).is_err());
    }
}
