// SPDX-License-Identifier: LGPL-2.1-or-later
//! Do mecanismo para a análise de tensão (B675): o que age em uma peça num instante da simulação
//! (`dinamica::NaPeca`) vira o modelo de elementos finitos dela.
//!
//! A peça em movimento está em equilíbrio com a própria inércia (d'Alembert): reações das juntas, contatos,
//! peso e −m·a somam zero. O cálculo estático precisa de um apoio, então a junta mais carregada vira a
//! fixação, e a reação que o cálculo achar nela tem de repetir a do mecanismo. Essa diferença é devolvida
//! como conferência.

use crate::dinamica::{Batida, Cenario, Instante, NaPeca, Origem, Puxao, Resultado as Movimento};
use crate::kin::JointKind;
use crate::{cross, dot, norm, sub, Assembly, Id, Placement, V3};
use fenkra_kernel::Mesh;
use fenkra_simulacao::{medidas, Carga, Controle, MalhaFechada, Material, Modelo, Resolvedor, Resultado};

/// Malha da peça para o cálculo, com a face de cada triângulo.
pub fn malha(m: &Mesh) -> MalhaFechada {
    let mut s = MalhaFechada { pos: m.positions.chunks_exact(3).map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]).collect(), ..Default::default() };
    for f in 0..m.face_ranges.len() {
        let fim = m.face_ranges.get(f + 1).map_or(m.indices.len(), |x| *x as usize);
        for t in m.indices[m.face_ranges[f] as usize..fim].chunks_exact(3) {
            s.tri.push([t[0], t[1], t[2]]);
            s.face.push(f as u32);
        }
    }
    s
}

/// Onde um esforço entra na peça.
#[derive(Clone, Debug, PartialEq)]
struct Lugar {
    faces: Vec<u32>,
    /// ponto por onde passa a soma do que se aplica nas faces
    centro: V3,
    /// furo ou pino: o que é transversal a este eixo entra como apoio de pino
    eixo: Option<V3>,
}

/// Pontos de cada face, sem repetir vértice.
fn pontos(m: &MalhaFechada) -> Vec<Vec<V3>> {
    let mut o: Vec<Vec<u32>> = vec![vec![]; m.face.iter().map(|f| *f as usize + 1).max().unwrap_or(0)];
    for (t, f) in m.tri.iter().zip(&m.face) {
        o[*f as usize].extend(t);
    }
    o.into_iter()
        .map(|mut l| {
            l.sort_unstable();
            l.dedup();
            l.into_iter().map(|i| m.pos[i as usize]).collect()
        })
        .collect()
}

/// Centro de área das faces.
fn centro(m: &MalhaFechada, faces: &[u32]) -> V3 {
    let (mut c, mut s) = ([0.; 3], 0.);
    for t in (0..m.tri.len()).filter(|t| faces.contains(&m.face[*t])) {
        let p = m.pontos(t);
        let a = norm(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        (0..3).for_each(|k| c[k] += a * (p[0][k] + p[1][k] + p[2][k]) / 3.);
        s += a;
    }
    c.map(|x| x / s.max(1e-300))
}

/// Faces redondas em volta de um eixo: todos os pontos à mesma distância dele. Entre várias, o furo ou o
/// pino mais perto do ponto da junta, com os outros de mesmo raio (dobradiça de vários gomos).
fn no_eixo(ps: &[Vec<V3>], o: V3, z: V3) -> Vec<u32> {
    let raio = |p: V3| {
        let e = sub(p, o);
        let h = dot(e, z);
        (norm(sub(e, z.map(|x| x * h))), h)
    };
    let l: Vec<(u32, f64, f64)> = ps
        .iter()
        .enumerate()
        .filter_map(|(f, ps)| {
            let r: Vec<(f64, f64)> = ps.iter().map(|p| raio(*p)).collect();
            let (a, b) = r.iter().fold((f64::MAX, 0f64), |(a, b), x| (a.min(x.0), b.max(x.0)));
            // cilindro de verdade tem comprimento: a borda de um disco também está à mesma distância
            let (h0, h1) = r.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x.1), b.max(x.1)));
            let longe = if h0 <= 0. && h1 >= 0. { 0. } else { h0.abs().min(h1.abs()) };
            (b > 0.2 && b - a < 0.05 + 0.01 * b && h1 - h0 > 1e-3).then_some((f as u32, b, longe))
        })
        .collect();
    let Some(m) = l.iter().min_by(|a, b| (a.2 + a.1).total_cmp(&(b.2 + b.1))) else { return vec![] };
    l.iter().filter(|x| (x.1 - m.1).abs() < 0.05 + 0.01 * m.1).map(|x| x.0).collect()
}

/// Face que passa mais perto do ponto.
fn mais_perto(m: &MalhaFechada, p: V3) -> Option<u32> {
    (0..m.tri.len())
        .map(|t| {
            let [a, b, c] = m.pontos(t);
            (norm(sub(p, crate::dinamica::mais_perto(p, a, b, c))), m.face[t])
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

fn lugar(m: &MalhaFechada, ps: &[Vec<V3>], a: &Assembly, comp: Id, pl: &Placement, p: &Puxao) -> Result<Lugar, String> {
    let o = pl.to_local(p.ponto);
    if let Origem::Junta(id) = p.origem {
        if let Some(j) = a.joints.iter().find(|j| j.id == id) {
            let z = if j.a.comp == comp { j.a.frame.z } else { j.b.frame.z };
            let z = crate::unit(z);
            if matches!(j.kind, JointKind::Revolute | JointKind::Cylindrical | JointKind::Screw { .. } | JointKind::Spherical) {
                let faces = no_eixo(ps, o, z);
                if !faces.is_empty() {
                    return Ok(Lugar { centro: centro(m, &faces), faces, eixo: Some(z) });
                }
            }
        }
    }
    let f = mais_perto(m, o).ok_or("a peça não tem superfície")?;
    Ok(Lugar { faces: vec![f], centro: centro(m, &[f]), eixo: None })
}

/// Modelo pronto e o que a fixação tem de devolver.
#[derive(Clone, Debug)]
pub struct Montado {
    pub modelo: Modelo,
    /// junta que virou fixação
    pub apoio: Id,
    /// força da junta na peça, no sistema dela (N): a reação do cálculo tem de repetir
    pub esperado: V3,
    /// alguma força entrou por uma face escolhida só pela distância
    pub aproximado: bool,
}

/// Monta o modelo da peça `comp`. `escala` multiplica tudo que age nela (ver `batida`).
pub fn montar(a: &Assembly, comp: Id, gravidade: V3, pl: &Placement, x: &NaPeca, m: &MalhaFechada, material: Material, tamanho: f64, escala: f64) -> Result<Montado, String> {
    let ps = pontos(m);
    let apoio = x
        .puxoes
        .iter()
        .filter(|p| matches!(p.origem, Origem::Junta(_)))
        .max_by(|a, b| (norm(a.forca) + norm(a.momento)).total_cmp(&(norm(b.forca) + norm(b.momento))))
        .ok_or("a peça não tem junta para servir de apoio na análise")?;
    let Origem::Junta(id) = apoio.origem else { unreachable!() };
    let fixo = lugar(m, &ps, a, comp, pl, apoio)?;
    let mut aproximado = fixo.eixo.is_none();
    let local = |v: V3| pl.dir_to_local(v).map(|x| x * escala);
    let mut cargas = vec![];
    for p in x.puxoes.iter().filter(|p| p.origem != apoio.origem) {
        let (f, o) = (local(p.forca), pl.to_local(p.ponto));
        if norm(f) + norm(p.momento) * escala < 1e-9 {
            continue;
        }
        let l = lugar(m, &ps, a, comp, pl, p)?;
        aproximado |= l.eixo.is_none();
        // o braço entre o ponto da força e o meio das faces vira momento: nada se perde na troca
        let braco = cross(sub(o, l.centro), f);
        let mut mo = local(p.momento).map(|x| x * 1e3);
        (0..3).for_each(|k| mo[k] += braco[k]);
        let mut poe = |v: V3, pino: bool| {
            if norm(v) > 1e-9 {
                cargas.push(if pino { Carga::Mancal { faces: l.faces.clone(), vetor: v } } else { Carga::Forca { faces: l.faces.clone(), vetor: v } });
            }
        };
        match l.eixo {
            Some(z) => {
                let ao_longo = z.map(|x| x * dot(f, z));
                poe(sub(f, ao_longo), true);
                poe(ao_longo, false);
            }
            None => poe(f, false),
        }
        if norm(mo) > 1e-6 {
            cargas.push(Carga::Momento { faces: l.faces, vetor: mo });
        }
    }
    cargas.push(Carga::Volume { aceleracao: local(sub(gravidade, x.aceleracao)) });
    if norm(x.giro) + norm(x.acel_giro) > 1e-12 {
        // ω² também tem de crescer com a escala
        let raiz = escala.sqrt();
        cargas.push(Carga::Rotacao { centro: pl.to_local(x.centro), velocidade: pl.dir_to_local(x.giro).map(|x| x * raiz), aceleracao: local(x.acel_giro) });
    }
    Ok(Montado { modelo: Modelo { malha: m.clone(), material, fixas: fixo.faces, cargas, tamanho }, apoio: id, esperado: local(apoio.forca), aproximado })
}

/// Tensão na peça e a conferência com o mecanismo.
#[derive(Clone, Debug)]
pub struct Tensao {
    pub resultado: Resultado,
    pub apoio: Id,
    /// força na junta de apoio pelo mecanismo e pelo cálculo (N, no sistema da peça)
    pub mecanismo: V3,
    pub calculo: V3,
    pub aproximado: bool,
    /// quanto o choque foi multiplicado: 1 fora de batida
    pub escala: f64,
}

impl Tensao {
    /// Diferença entre as duas reações, sobre a maior carga.
    pub fn erro(&self) -> f64 {
        norm(sub(self.mecanismo, self.calculo)) / norm(self.mecanismo).max(norm(self.resultado.carga_total)).max(1e-9)
    }
}

/// Lado do elemento para uma análise rápida desta peça.
pub fn tamanho(m: &MalhaFechada, elementos: f64) -> f64 {
    medidas::tamanho_automatico(&medidas::medir(m), elementos)
}

/// Parede mais fina da peça, em mm.
pub fn espessura(m: &MalhaFechada) -> f64 {
    medidas::medir(m).espessura
}

pub fn calcular(m: Montado, ctl: &Controle) -> Result<Tensao, String> {
    let r = fenkra_simulacao::Interno.resolver(&m.modelo, ctl).map_err(|e| e.to_string())?;
    Ok(Tensao { apoio: m.apoio, mecanismo: m.esperado, calculo: r.reacao_total, resultado: r, aproximado: m.aproximado, escala: 1. })
}

/// Força que um choque de verdade teria nesta peça. Num mecanismo de peças rígidas a batida é um impulso, e
/// a força do passo depende do passo. Aqui a peça absorve deformando toda a energia `e` que o choque tirou:
/// com as forças do passo ela guarda `u`, e como a energia cresce com o quadrado da força, tudo é
/// multiplicado por √(e/u). As outras peças contam como rígidas, então o valor fica do lado seguro.
pub fn escala_da_batida(b: &Batida, energia_do_passo: f64) -> f64 {
    let e = b.energia * 1e3;
    // empurrão sem choque: a força do passo já é a de verdade
    if e < 1e-4 || energia_do_passo <= 0. {
        return 1.;
    }
    (e / energia_do_passo).sqrt()
}

/// Tudo do resultado cresce na proporção da carga (a tensão e o deslocamento são lineares).
pub fn multiplicar(t: &mut Tensao, k: f64) {
    let r = &mut t.resultado;
    r.desloc.iter_mut().flatten().chain(&mut r.vm).for_each(|x| *x *= k as f32);
    for x in [&mut r.desloc_max, &mut r.vm_max, &mut r.vm_longe] {
        *x *= k;
    }
    for v in [&mut r.carga_total, &mut r.reacao_total, &mut t.mecanismo, &mut t.calculo] {
        *v = v.map(|x| x * k);
    }
    r.energia *= k * k;
    t.escala *= k;
}

/// Sólido e material de uma peça, prontos para a conta.
#[derive(Clone, Debug)]
pub struct Peca {
    pub malha: MalhaFechada,
    pub material: Material,
}

/// Lê a peça. Corpos encostados ou sobrepostos viram um só: é como a solda os deixa.
pub fn peca(forma: &fenkra_kernel::Shape, material: &str) -> Result<Peca, String> {
    let m = fenkra_simulacao::mecanica(material).filter(|m| m.e.is_some()).ok_or_else(|| format!("o material '{material}' não tem os dados mecânicos para a conta"))?;
    let solidos = forma.solidos().map_err(|e| e.to_string())?;
    let forma = if solidos.len() > 1 { fenkra_kernel::Shape::unir(&solidos).map_err(|e| e.to_string())? } else { forma.clone() };
    let malha = malha(&fenkra_solidos::tesselar(&forma, &Default::default()).map_err(|e| e.to_string())?);
    Ok(Peca { malha, material: Material { e: m.e, nu: m.nu, escoamento: m.escoamento, densidade: fenkra_core::materiais::densidade(material) } })
}

/// De onde vem a carga de um caso.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origens {
    /// o instante de maior carga nas juntas da peça, fora das pancadas
    Movimento,
    /// batida na outra peça
    Batida(Id),
    /// fim de curso da junta
    FimDeCurso(Id),
}

#[derive(Clone, Debug)]
pub struct Caso {
    pub origem: Origens,
    pub t: f64,
    pub tensao: Tensao,
    /// energia (J) e força do passo (N) da pancada
    pub pancada: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub struct Casos {
    pub casos: Vec<Caso>,
    /// lado do elemento usado e a parede mais fina (mm)
    pub lado: f64,
    pub parede: f64,
}

/// Tensão na peça `comp` no pior instante da simulação e em cada pancada dela. `elemento` fixa o lado do
/// elemento (mm); sem ele, o lado sai de `elementos` e cresce até a conta caber.
pub fn no_mecanismo(a: &Assembly, comp: Id, x: &Peca, ce: &Cenario, r: &Movimento, elemento: Option<f64>, elementos: f64) -> Result<Casos, String> {
    let mut lado = elemento.unwrap_or_else(|| tamanho(&x.malha, elementos));
    let peso = |i: &Instante| i.pecas.get(&comp).map_or(0., |p| p.puxoes.iter().map(|x| norm(x.forca) + 0.01 * norm(x.momento) * 1e3).sum::<f64>());
    let mut lista = vec![];
    // o quadro que cai numa pancada tem a força do passo, que muda com o passo da conta: ela entra adiante,
    // com a energia dela
    if let Some(i) = r.instantes.iter().filter(|i| !i.choque).max_by(|a, b| peso(a).total_cmp(&peso(b))) {
        lista.push((Origens::Movimento, i.t, i.lugares.get(&comp), i.pecas.get(&comp), None));
    }
    for (c, b) in ce.contatos.iter().zip(&r.batidas) {
        if let (true, Some(b)) = (c.a == comp || c.b == comp, b) {
            lista.push((Origens::Batida(if c.a == comp { c.b } else { c.a }), b.t, b.lugares.get(&comp), b.pecas.get(&comp), Some(b)));
        }
    }
    // no fim de curso só interessa a pancada: encostar devagar já está no pior instante do movimento
    for j in a.joints.iter().filter(|j| j.a.comp == comp || j.b.comp == comp) {
        if let Some(b) = r.fins.get(&j.id).filter(|b| b.energia > 1e-4) {
            lista.push((Origens::FimDeCurso(j.id), b.t, b.lugares.get(&comp), b.pecas.get(&comp), Some(b)));
        }
    }
    let mut casos = vec![];
    for (origem, t, lugar, na_peca, batida) in lista {
        let (Some(lugar), Some(na_peca)) = (lugar, na_peca) else { continue };
        // peça comprida de parede fina pede mais elementos que o previsto: cresce o elemento até caber
        let mut tensao = loop {
            let mo = montar(a, comp, ce.gravidade, lugar, na_peca, &x.malha, x.material, lado, 1.)?;
            match calcular(mo, &Controle::default()) {
                Err(e) if elemento.is_none() && e.starts_with("malha grande demais") && lado < 200. => lado *= 1.3,
                r => break r?,
            }
        };
        if let Some(b) = batida {
            let k = escala_da_batida(b, tensao.resultado.energia);
            multiplicar(&mut tensao, k);
        }
        casos.push(Caso { origem, t, tensao, pancada: batida.map(|b| (b.energia, b.forca)) });
    }
    Ok(Casos { casos, lado, parede: espessura(&x.malha) })
}

#[cfg(test)]
#[path = "tensao_tests.rs"]
mod tests;
