// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corte por multi-seções que não tira material.
//!
//! Com muitas seções próximas, a superfície suave que passa por todas pode ondular entre elas ou
//! se cruzar, e a booleana do kernel devolve o corpo intacto sem erro. Aqui o corte é conferido pelo
//! volume: se nada saiu, primeiro se descobre se a ferramenta alcança o corpo; se alcança, tenta
//! menos seções e depois paredes retas entre elas. O resultado só vale se for um sólido válido, e o
//! aviso diz o que foi feito para a pessoa conferir antes de concluir.

use super::*;

/// A ferramenta existe, mas passa longe do corpo.
pub const NAO_ALCANCA: &str = "o corte não removeu material: as seções passam fora do corpo — confira a posição dos sketches";
/// Nenhum caminho cortou (início da mensagem de erro).
pub const NAO_CORTOU: &str = "o corte não removeu material: a ferramenta feita com as seções não serviu para cortar";

/// Em quantos trechos a versão com menos seções divide o percurso.
const TRECHOS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Caminho {
    /// suave, só com esta quantidade de seções
    Menos(usize),
    /// paredes retas entre todas as seções
    Reto,
}

/// Seções que ficam quando o percurso é dividido em cerca de `trechos` partes: a primeira, a última e
/// as que se afastam o bastante da anterior escolhida.
fn menos_secoes(centros: &[V3], trechos: usize) -> Vec<usize> {
    if centros.len() < 3 {
        return (0..centros.len()).collect();
    }
    let mut acc = vec![0.];
    for w in centros.windows(2) {
        acc.push(acc[acc.len() - 1] + geo3d::dist(w[0], w[1]));
    }
    let ultimo = centros.len() - 1;
    let passo = acc[ultimo] / trechos.max(1) as f64;
    let mut fica = vec![0];
    for i in 1..ultimo {
        if acc[i] - acc[fica[fica.len() - 1]] >= passo * 0.999 && acc[ultimo] - acc[i] >= passo * 0.5 {
            fica.push(i);
        }
    }
    fica.push(ultimo);
    fica
}

fn centro(s: &Shape) -> V3 {
    s.bbox().map_or([0.; 3], |(a, b)| [0, 1, 2].map(|i| (a[i] + b[i]) / 2.))
}

fn liga(faces: &[Shape], quais: &[usize], reto: bool, fechado: bool, alinhar: bool) -> Option<Shape> {
    let mut comp = Shape::empty();
    for i in quais {
        comp = if comp.is_null() { faces[*i].clone() } else { comp.compound(&faces[*i]) };
    }
    comp.loft(reto, fechado, alinhar).ok().filter(|t| t.is_valid() && t.mass().volume > 1e-9)
}

fn minimo(volume: f64) -> f64 {
    1e-9 * volume.abs().max(1.)
}

/// As seções, ligadas do jeito mais simples, encontram o corpo?
fn alcanca(corpo: &Shape, faces: &[Shape], fechado: bool, alinhar: bool) -> bool {
    let todas: Vec<usize> = (0..faces.len()).collect();
    if let Some(comum) = liga(faces, &todas, true, fechado, alinhar).and_then(|t| corpo.boolean(&t, Bool::Common).ok()) {
        return comum.mass().volume > minimo(corpo.mass().volume);
    }
    // sem ferramenta para conferir: pelas caixas
    let Some((lo, hi)) = corpo.bbox() else { return false };
    let caixas: Vec<_> = faces.iter().filter_map(|f| f.bbox()).collect();
    (0..3).all(|i| caixas.iter().any(|c| c.0[i] < hi[i]) && caixas.iter().any(|c| c.1[i] > lo[i]))
}

/// Outra ferramenta com as mesmas seções que corta de verdade e deixa um sólido válido.
pub(crate) fn alternativa(corpo: &Shape, faces: &[Shape], reto: bool, fechado: bool, alinhar: bool) -> Option<(Shape, Caminho)> {
    let todas: Vec<usize> = (0..faces.len()).collect();
    let centros: Vec<V3> = faces.iter().map(centro).collect();
    let menos = menos_secoes(&centros, TRECHOS);
    let mut tentativas = vec![];
    if !fechado && !reto && menos.len() < faces.len() {
        tentativas.push((menos.clone(), false, Caminho::Menos(menos.len())));
    }
    if !reto {
        tentativas.push((todas, true, Caminho::Reto));
    }
    let v0 = corpo.mass().volume;
    tentativas.into_iter().find_map(|(quais, reto, caminho)| {
        let t = liga(faces, &quais, reto, fechado, alinhar)?;
        let r = corpo.boolean(&t, Bool::Cut).ok()?;
        let saiu = v0 - r.mass().volume;
        (saiu > minimo(v0) && saiu <= t.mass().volume * (1. + 1e-6) + minimo(v0) && r.is_valid()).then_some((t, caminho))
    })
}

/// " (as seções 3 e 4 estão a 0.2 mm uma da outra)" quando a distância é pequena perto do tamanho delas.
fn proximas(faces: &[Shape]) -> String {
    let centros: Vec<V3> = faces.iter().map(centro).collect();
    let tamanho = faces.iter().filter_map(|f| f.bbox()).map(|(a, b)| geo3d::dist(a, b)).fold(0., f64::max);
    let menor = centros.windows(2).map(|w| geo3d::dist(w[0], w[1])).enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
    match menor {
        Some((i, d)) if d < tamanho * 0.1 => format!(" (as seções {} e {} estão a {} mm uma da outra, perto demais para o tamanho delas)", i + 1, i + 2, (d * 1000.).round() / 1000.),
        _ => String::new(),
    }
}

impl Ctx<'_> {
    /// Corta com a ferramenta do loft e confere que saiu material. `papeis` dá o papel de cada face de
    /// uma ferramenta feita com estas seções.
    pub(crate) fn corta_loft(&mut self, f: &Feature, l: &Loft, tool: Result<Shape, String>, faces: &[Shape], papeis: &dyn Fn(&Shape) -> Option<Vec<i32>>) -> Result<Option<String>, String> {
        let corpo = self.body(f.target).cloned();
        let corpo = match corpo {
            // uma seção só não é loft; na chapa levada entre dobrada e planificada quem confere é a booleana
            Some(c) if faces.len() > 1 && self.sheet_mismatch(f.id).is_none() => c,
            _ => {
                let tool = tool?;
                let p = papeis(&tool);
                return self.apply_roles(f.target, tool, BoolOp::Cut, f.id, p).map(|_| None);
            }
        };
        let v0 = corpo.mass().volume;
        let removeu = |s: &Shape| v0 - s.mass().volume > minimo(v0);
        let falha = match &tool {
            Ok(t) => match self.apply_aceita(f.target, t.clone(), BoolOp::Cut, f.id, papeis(t), Some(&removeu)) {
                Ok(None) => return Ok(None),
                Ok(Some(_)) => "a ferramenta suave não cortou".to_string(),
                Err(e) => e,
            },
            Err(e) => e.clone(),
        };
        let alinhar = !l.torcao.iter().any(|t| *t != 0);
        if !alcanca(&corpo, faces, l.closed, alinhar) {
            // a ferramenta fica guardada: um padrão ainda pode levá-la até o corpo
            let tool = tool?;
            let p = papeis(&tool);
            self.apply_roles(f.target, tool, BoolOp::Cut, f.id, p)?;
            return Ok(Some(NAO_ALCANCA.into()));
        }
        let perto = proximas(faces);
        let Some((t, caminho)) = alternativa(&corpo, faces, l.ruled, l.closed, alinhar) else {
            return Err(format!("{NAO_CORTOU}{perto}. Afaste as seções ou tire as intermediárias; detalhe: {falha}"));
        };
        let p = papeis(&t);
        self.apply_roles(f.target, t, BoolOp::Cut, f.id, p)?;
        let como = match caminho {
            Caminho::Menos(n) => format!("o corte foi feito com {n} das {} seções", faces.len()),
            Caminho::Reto => "o corte foi feito com paredes retas entre as seções".to_string(),
        };
        let ponta = if l.inicio.e_livre() && l.fim.e_livre() { "" } else { ", sem a condição das pontas" };
        Ok(Some(format!("o corte suave por todas as seções não removeu material{perto}: {como}{ponta}. Confira a forma antes de concluir")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_kernel::Seg2;

    /// Quadrado de 10 × 10 centrado em (x, 0), na altura z.
    fn quadrado(x: f64, z: f64) -> Shape {
        let p = [[x - 5., -5.], [x + 5., -5.], [x + 5., 5.], [x - 5., 5.]];
        let laco: Vec<Seg2> = (0..4).map(|i| Seg2::Line(p[i], p[(i + 1) % 4])).collect();
        Shape::face(&Frame { origin: [0., 0., z], x: [1., 0., 0.], normal: [0., 0., 1.] }, &[laco]).unwrap()
    }

    /// Bloco de 40 × 40 × 10 (16000 mm³), z de 0 a 10.
    fn bloco() -> Shape {
        Shape::box_tool([-20., -20., 0.], [1., 0., 0.], [0., 0., 1.], [40., 40., 10.]).unwrap()
    }

    #[test]
    fn menos_secoes_guarda_as_pontas_e_espaca_o_meio() {
        let c: Vec<V3> = (0..41).map(|i| [0., 0., i as f64 * 0.25]).collect();
        // 10 mm em 8 trechos de 1,25: uma a cada cinco
        assert_eq!(menos_secoes(&c, 8), vec![0, 5, 10, 15, 20, 25, 30, 35, 40]);
        assert_eq!(menos_secoes(&c[..2], 8), vec![0, 1]);
        // todas no mesmo lugar não quebra
        assert_eq!(menos_secoes(&[[0.; 3]; 5], 8).last(), Some(&4));
    }

    /// Dos 12 mm da ferramenta (z de -1 a 11), 10 ficam no bloco: 10 × 10 × 10 = 1000.
    #[test]
    fn alternativa_corta_com_menos_secoes_e_com_paredes_retas() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let muitas: Vec<Shape> = (0..41).map(|i| quadrado(0., -1. + 0.3 * i as f64)).collect();
        let duas = [quadrado(0., -1.), quadrado(0., 11.)];
        for (faces, esperado) in [(&muitas[..], Caminho::Menos(9)), (&duas[..], Caminho::Reto)] {
            let (t, c) = alternativa(&bloco(), faces, false, false, true).unwrap();
            assert_eq!(c, esperado);
            let v = bloco().boolean(&t, Bool::Cut).unwrap().mass().volume;
            assert!((v - 15000.).abs() < 1e-3, "{v}");
        }
        assert!(proximas(&muitas).contains("0.3 mm") && proximas(&duas).is_empty());
    }

    #[test]
    fn sabe_se_as_secoes_alcancam_o_corpo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        assert!(alcanca(&bloco(), &[quadrado(0., -1.), quadrado(0., 11.)], false, true));
        assert!(!alcanca(&bloco(), &[quadrado(200., -1.), quadrado(200., 11.)], false, true));
    }
}
