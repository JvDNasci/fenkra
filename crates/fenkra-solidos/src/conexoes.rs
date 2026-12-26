// SPDX-License-Identifier: LGPL-2.1-or-later
//! B128: conexões de tubulação como famílias paramétricas.
//!
//! Como funciona: cada família vira uma peça com parâmetros (`de`, `parede`, `encaixe`…) e comandos
//! comuns (cilindro, cone, revolução). Mudar o parâmetro na peça muda a conexão, e a janela gera outra
//! com as medidas digitadas. Duas formas de ligar ao tubo:
//!
//! * de encaixe (luva, tampão, flange): o tubo entra num furo de diâmetro `de + folga`;
//! * de topo (cotovelo, tê, redução): a ponta tem o diâmetro e a parede do tubo.
//!
//! **Nenhuma medida vem de norma.** As de partida são proporções do próprio programa, para a peça nascer
//! inteira; quem tem a norma ou o catálogo digita as medidas e anota de onde vieram. Sem a fonte anotada,
//! a conexão sai marcada como sugestão na lista de material.
//!
//! O número de traço das conexões aeronáuticas e hidráulicas de 37° é só o diâmetro externo do tubo em
//! dezesseis avos de polegada (`de_por_traco`); rosca, cone e porca delas não são gerados.

use crate::fixadores::Montador;
use crate::rota_tubo::num;
use fenkra_core::sketch::{Curve, Kind};
use fenkra_core::{AxisRef, BoolOp, Document, FeatureKind, Id, OriginAxis, OriginPlane, PartType, PlaneRef, PrimKind, Revolve, SketchData, Unit};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Familia {
    Luva,
    Cotovelo,
    Te,
    Reducao,
    Tampao,
    Flange,
}

impl Familia {
    pub const TODAS: [Familia; 6] = [Familia::Luva, Familia::Cotovelo, Familia::Te, Familia::Reducao, Familia::Tampao, Familia::Flange];
    pub fn nome(self) -> &'static str {
        match self {
            Familia::Luva => "Luva",
            Familia::Cotovelo => "Cotovelo",
            Familia::Te => "Tê",
            Familia::Reducao => "Redução",
            Familia::Tampao => "Tampão",
            Familia::Flange => "Flange",
        }
    }
    /// Quais medidas a família usa, na ordem da janela.
    pub fn medidas(self) -> &'static [Medida] {
        use Medida::*;
        match self {
            Familia::Luva => &[De, Parede, Folga, Encaixe, Batente],
            Familia::Cotovelo => &[De, Parede, Raio, Angulo],
            Familia::Te => &[De, Parede, De2, Centro],
            Familia::Reducao => &[De, De2, Parede, Reto, Cone],
            Familia::Tampao => &[De, Parede, Folga, Encaixe],
            Familia::Flange => &[De, Folga, DiametroFlange, Espessura, Furos, DiametroFuro, CirculoFuros],
        }
    }
}

/// Uma medida editável da conexão.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Medida {
    De,
    De2,
    Parede,
    Folga,
    Encaixe,
    Batente,
    Raio,
    Angulo,
    Centro,
    Reto,
    Cone,
    DiametroFlange,
    Espessura,
    Furos,
    DiametroFuro,
    CirculoFuros,
}

impl Medida {
    pub fn nome(self) -> &'static str {
        match self {
            Medida::De => "Diâmetro do tubo",
            Medida::De2 => "Segundo diâmetro",
            Medida::Parede => "Parede da conexão",
            Medida::Folga => "Folga no diâmetro",
            Medida::Encaixe => "Encaixe",
            Medida::Batente => "Batente",
            Medida::Raio => "Raio de centro",
            Medida::Angulo => "Ângulo da curva",
            Medida::Centro => "Centro à ponta",
            Medida::Reto => "Trecho reto",
            Medida::Cone => "Comprimento do cone",
            Medida::DiametroFlange => "Diâmetro do flange",
            Medida::Espessura => "Espessura",
            Medida::Furos => "Número de furos",
            Medida::DiametroFuro => "Diâmetro dos furos",
            Medida::CirculoFuros => "Círculo dos furos",
        }
    }
    pub fn unidade(self) -> &'static str {
        match self {
            Medida::Angulo => "°",
            Medida::Furos => "",
            _ => " mm",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Conexao {
    pub familia: Familia,
    pub de: f64,
    pub de2: f64,
    pub parede: f64,
    pub folga: f64,
    pub encaixe: f64,
    pub batente: f64,
    pub raio: f64,
    pub angulo: f64,
    pub centro: f64,
    pub reto: f64,
    pub cone: f64,
    pub flange: f64,
    pub espessura: f64,
    pub furos: usize,
    pub furo: f64,
    pub circulo: f64,
    /// norma ou catálogo de onde a pessoa tirou as medidas, e a fonte (edição, página)
    #[serde(default)]
    pub norma: String,
    #[serde(default)]
    pub fonte: String,
}

/// Diâmetro externo do tubo (mm) pelo número de traço: dezesseis avos de polegada.
pub fn de_por_traco(traco: u32) -> f64 {
    f64::from(traco) * 25.4 / 16.
}

impl Conexao {
    /// Medidas de partida para um tubo de diâmetro `de`: proporções próprias, não de norma.
    pub fn nova(familia: Familia, de: f64) -> Conexao {
        let r1 = |v: f64| (v * 10.).round() / 10.;
        Conexao {
            familia,
            de,
            de2: if familia == Familia::Te { de } else { r1(de * 0.75) },
            parede: r1((de * 0.1).max(1.5)),
            folga: 0.4,
            encaixe: r1(de * 0.8),
            batente: 3.,
            raio: r1(de * 1.5),
            angulo: 90.,
            centro: r1(de * 1.5),
            reto: r1(de * 0.4),
            cone: r1(de),
            flange: r1(de * 2.4),
            espessura: r1((de * 0.3).max(6.)),
            furos: 4,
            furo: r1((de * 0.25).max(5.)),
            circulo: r1(de * 1.8),
            norma: String::new(),
            fonte: String::new(),
        }
    }

    pub fn medida(&self, m: Medida) -> f64 {
        match m {
            Medida::De => self.de,
            Medida::De2 => self.de2,
            Medida::Parede => self.parede,
            Medida::Folga => self.folga,
            Medida::Encaixe => self.encaixe,
            Medida::Batente => self.batente,
            Medida::Raio => self.raio,
            Medida::Angulo => self.angulo,
            Medida::Centro => self.centro,
            Medida::Reto => self.reto,
            Medida::Cone => self.cone,
            Medida::DiametroFlange => self.flange,
            Medida::Espessura => self.espessura,
            Medida::Furos => self.furos as f64,
            Medida::DiametroFuro => self.furo,
            Medida::CirculoFuros => self.circulo,
        }
    }

    pub fn definir(&mut self, m: Medida, v: f64) {
        let alvo = match m {
            Medida::Furos => {
                self.furos = v.round().clamp(0., 64.) as usize;
                return;
            }
            Medida::De => &mut self.de,
            Medida::De2 => &mut self.de2,
            Medida::Parede => &mut self.parede,
            Medida::Folga => &mut self.folga,
            Medida::Encaixe => &mut self.encaixe,
            Medida::Batente => &mut self.batente,
            Medida::Raio => &mut self.raio,
            Medida::Angulo => &mut self.angulo,
            Medida::Centro => &mut self.centro,
            Medida::Reto => &mut self.reto,
            Medida::Cone => &mut self.cone,
            Medida::DiametroFlange => &mut self.flange,
            Medida::Espessura => &mut self.espessura,
            Medida::DiametroFuro => &mut self.furo,
            Medida::CirculoFuros => &mut self.circulo,
        };
        *alvo = v;
    }

    /// Norma e fonte anotadas: só então a lista cita a norma sem ressalva.
    pub fn com_fonte(&self) -> bool {
        !self.norma.trim().is_empty() && !self.fonte.trim().is_empty()
    }

    pub fn descricao(&self) -> String {
        let n = num;
        let base = match self.familia {
            Familia::Luva => format!("Luva {} encaixe {}", n(self.de), n(self.encaixe)),
            Familia::Cotovelo => format!("Cotovelo {}x{} {}° R{}", n(self.de), n(self.parede), n(self.angulo), n(self.raio)),
            Familia::Te => format!("Tê {}x{} saída {}", n(self.de), n(self.parede), n(self.de2)),
            Familia::Reducao => format!("Redução {} para {} parede {}", n(self.de), n(self.de2), n(self.parede)),
            Familia::Tampao => format!("Tampão {} encaixe {}", n(self.de), n(self.encaixe)),
            Familia::Flange => format!("Flange {} externo {} {} furos {}", n(self.de), n(self.flange), self.furos, n(self.furo)),
        };
        if self.norma.trim().is_empty() {
            base
        } else {
            format!("{base} · {}{}", self.norma.trim(), if self.com_fonte() { "" } else { " (sugestão, sem fonte)" })
        }
    }

    pub fn validar(&self) -> Result<(), String> {
        for m in self.familia.medidas() {
            let v = self.medida(*m);
            let zero_vale = matches!(m, Medida::Folga | Medida::Furos);
            if !v.is_finite() || v < 0. || (v == 0. && !zero_vale) {
                return Err(format!("{}: digite um valor maior que zero", m.nome()));
            }
        }
        let topo = matches!(self.familia, Familia::Cotovelo | Familia::Te | Familia::Reducao);
        if topo && 2. * self.parede >= self.de {
            return Err("a parede precisa ser menor que metade do diâmetro do tubo".into());
        }
        match self.familia {
            Familia::Luva if 2. * self.parede >= self.de => Err("a parede precisa ser menor que metade do diâmetro do tubo: ela também é a altura do batente".into()),
            Familia::Cotovelo if self.raio <= self.de / 2. => Err(format!("o raio de centro precisa passar de metade do diâmetro ({:.2} mm)", self.de / 2.)),
            Familia::Cotovelo if self.angulo > 180. => Err("o ângulo da curva vai até 180°".into()),
            Familia::Te if self.de2 > self.de + 1e-9 => Err("a saída do tê não pode ser maior que o tubo principal".into()),
            Familia::Te if 2. * self.parede >= self.de2 => Err("a parede precisa ser menor que metade do diâmetro da saída".into()),
            Familia::Te if self.centro <= self.de / 2. => Err("o centro à ponta precisa passar de metade do diâmetro, senão a saída não aparece".into()),
            Familia::Reducao if self.de2 >= self.de => Err("na redução, o segundo diâmetro é o menor".into()),
            Familia::Reducao if 2. * self.parede >= self.de2 => Err("a parede precisa ser menor que metade do segundo diâmetro".into()),
            Familia::Flange if self.flange <= self.de + self.folga => Err("o flange precisa ser maior que o tubo".into()),
            Familia::Flange if self.furos > 0 && (self.circulo + self.furo >= self.flange || self.circulo - self.furo <= self.de + self.folga) => Err("os furos não cabem entre o tubo e a borda do flange: mude o círculo ou o diâmetro deles".into()),
            Familia::Flange if self.furos > 1 && self.circulo * (PI / self.furos as f64).sin() <= self.furo => Err("os furos encostam uns nos outros: use menos furos ou um círculo maior".into()),
            _ => Ok(()),
        }
    }

    /// Volume do sólido pela conta de geometria, para conferir a peça gerada.
    pub fn volume(&self) -> f64 {
        let (re, ri) = (self.de / 2., self.de / 2. - self.parede);
        // furo de encaixe e corpo em volta dele
        let rb = (self.de + self.folga) / 2.;
        let rc = rb + self.parede;
        match self.familia {
            Familia::Luva => PI * (rc * rc * (2. * self.encaixe + self.batente) - 2. * rb * rb * self.encaixe - ri * ri * self.batente),
            Familia::Tampao => PI * (rc * rc * (self.encaixe + self.parede) - rb * rb * self.encaixe),
            // Pappus: área da seção vezes o caminho do centro dela
            Familia::Cotovelo => PI * (re * re - ri * ri) * self.raio * self.angulo.to_radians(),
            Familia::Te => {
                let (se, si) = (self.de2 / 2., self.de2 / 2. - self.parede);
                (PI * re * re * 2. * self.centro + PI * se * se * self.centro - meia_intersecao(re, se)) - (PI * ri * ri * 2. * self.centro + PI * si * si * self.centro - meia_intersecao(ri, si))
            }
            Familia::Reducao => {
                let (se, si) = (self.de2 / 2., self.de2 / 2. - self.parede);
                let tronco = |a: f64, b: f64| PI * self.cone / 3. * (a * a + a * b + b * b);
                PI * self.reto * (re * re - ri * ri + se * se - si * si) + tronco(re, se) - tronco(ri, si)
            }
            Familia::Flange => PI * self.espessura * ((self.flange / 2.).powi(2) - rb * rb - self.furos as f64 * (self.furo / 2.).powi(2)),
        }
    }

    /// A peça paramétrica.
    pub fn documento(&self) -> Result<Document, String> {
        self.validar()?;
        let mut m = Montador::novo(&self.descricao());
        m.doc.props.part_type = PartType::Comprada;
        if !self.norma.trim().is_empty() {
            m.doc.props.custom.push(("Norma".into(), self.norma.trim().into()));
            m.doc.props.custom.push(("Fonte das medidas".into(), if self.com_fonte() { self.fonte.trim().into() } else { "sem fonte: sugestão".into() }));
        }
        for (medida, nome) in self.familia.medidas().iter().filter_map(|k| parametro(*k).map(|n| (*k, n))) {
            let unidade = if medida == Medida::Angulo { Unit::Angulo } else { Unit::Comprimento };
            m.doc.add_param(nome, &num(self.medida(medida)), unidade).map_err(|e| e.to_string())?;
        }
        let base = PlaneRef::Origin(OriginPlane::XY);
        let cil = PrimKind::Cilindro;
        match self.familia {
            Familia::Luva => {
                m.prim("Corpo", cil, base, ["(de+folga)/2+parede", "2*encaixe+batente", "0", "0"], BoolOp::Add)?;
                let abaixo = m.plano("Plano_passagem", "-1")?;
                m.prim("Passagem", cil, abaixo, ["de/2-parede", "2*encaixe+batente+2", "0", "0"], BoolOp::Cut)?;
                m.prim("Encaixe_1", cil, abaixo, ["(de+folga)/2", "encaixe+1", "0", "0"], BoolOp::Cut)?;
                let cima = m.plano("Plano_encaixe_2", "encaixe+batente")?;
                m.prim("Encaixe_2", cil, cima, ["(de+folga)/2", "encaixe+1", "0", "0"], BoolOp::Cut)?;
            }
            Familia::Tampao => {
                m.prim("Corpo", cil, base, ["(de+folga)/2+parede", "encaixe+parede", "0", "0"], BoolOp::Add)?;
                let abaixo = m.plano("Plano_encaixe", "-1")?;
                m.prim("Encaixe", cil, abaixo, ["(de+folga)/2", "encaixe+1", "0", "0"], BoolOp::Cut)?;
            }
            Familia::Te => {
                let lado = PlaneRef::Origin(OriginPlane::YZ);
                let inicio = m.plano("Plano_ponta", "-centro")?;
                m.prim("Principal", cil, inicio, ["de/2", "2*centro", "0", "0"], BoolOp::Add)?;
                m.prim("Saida", cil, lado, ["de2/2", "centro", "0", "0"], BoolOp::Add)?;
                let antes = m.plano("Plano_furo", "-centro-1")?;
                m.prim("Furo_principal", cil, antes, ["de/2-parede", "2*centro+2", "0", "0"], BoolOp::Cut)?;
                m.prim("Furo_saida", cil, lado, ["de2/2-parede", "centro+1", "0", "0"], BoolOp::Cut)?;
            }
            Familia::Reducao => {
                let (p1, p2) = (m.plano("Plano_cone", "reto")?, m.plano("Plano_saida", "reto+cone")?);
                let abaixo = m.plano("Plano_furo", "-1")?;
                m.prim("Entrada", cil, base, ["de/2", "reto", "0", "0"], BoolOp::Add)?;
                m.prim("Cone", PrimKind::Cone, p1, ["de/2", "de2/2", "cone", "0"], BoolOp::Add)?;
                m.prim("Saida", cil, p2, ["de2/2", "reto", "0", "0"], BoolOp::Add)?;
                m.prim("Furo_entrada", cil, abaixo, ["de/2-parede", "reto+1", "0", "0"], BoolOp::Cut)?;
                m.prim("Furo_cone", PrimKind::Cone, p1, ["de/2-parede", "de2/2-parede", "cone", "0"], BoolOp::Cut)?;
                m.prim("Furo_saida", cil, p2, ["de2/2-parede", "reto+1", "0", "0"], BoolOp::Cut)?;
            }
            Familia::Cotovelo => {
                let mut data = SketchData::default();
                let mut al = || m.doc.alloc();
                let o = data.add_point(&mut al, 0., 0.);
                let c = data.add_point(&mut al, self.raio, 0.);
                let fora = data.add_curve(&mut al, Curve::Circle { c, r: self.de / 2. }, false);
                let dentro = data.add_curve(&mut al, Curve::Circle { c, r: self.de / 2. - self.parede }, false);
                for k in [Kind::Fixed(o), Kind::HorizontalPts(o, c), Kind::DistanceX(o, c, "raio".into()), Kind::Radius(fora, "de/2".into()), Kind::Radius(dentro, "de/2-parede".into())] {
                    data.add_constraint(&mut al, k);
                }
                let sketch = m.sketch("Secao", base, data);
                revolver(&mut m, "Curva", sketch, "angulo");
            }
            Familia::Flange => {
                m.prim("Disco", cil, base, ["flange/2", "espessura", "0", "0"], BoolOp::Add)?;
                let abaixo = m.plano("Plano_furos", "-1")?;
                m.prim("Furo_do_tubo", cil, abaixo, ["(de+folga)/2", "espessura+2", "0", "0"], BoolOp::Cut)?;
                if self.furos > 0 {
                    let mut data = SketchData::default();
                    let mut al = || m.doc.alloc();
                    let o = data.add_point(&mut al, 0., 0.);
                    data.add_constraint(&mut al, Kind::Fixed(o));
                    for k in 0..self.furos {
                        let a = std::f64::consts::TAU * k as f64 / self.furos as f64;
                        let c = data.add_point(&mut al, self.circulo / 2. * a.cos(), self.circulo / 2. * a.sin());
                        let f = data.add_curve(&mut al, Curve::Circle { c, r: self.furo / 2. }, false);
                        data.add_constraint(&mut al, Kind::Distance(o, c, "circulo/2".into()));
                        data.add_constraint(&mut al, Kind::Radius(f, "furo/2".into()));
                    }
                    let sketch = m.sketch("Centros_dos_furos", abaixo, data);
                    // o recorte entra contra a normal do plano, e o disco está acima dele: invertido
                    crate::eixos::extrusao_cega(&mut m, "Furos", sketch, "espessura+2", BoolOp::Cut, true);
                }
            }
        }
        Ok(m.doc)
    }
}

/// Nome do parâmetro na peça (o número de furos é fixo: mudar o número gera outra peça).
fn parametro(m: Medida) -> Option<&'static str> {
    Some(match m {
        Medida::De => "de",
        Medida::De2 => "de2",
        Medida::Parede => "parede",
        Medida::Folga => "folga",
        Medida::Encaixe => "encaixe",
        Medida::Batente => "batente",
        Medida::Raio => "raio",
        Medida::Angulo => "angulo",
        Medida::Centro => "centro",
        Medida::Reto => "reto",
        Medida::Cone => "cone",
        Medida::DiametroFlange => "flange",
        Medida::Espessura => "espessura",
        Medida::Furos => return None,
        Medida::DiametroFuro => "furo",
        Medida::CirculoFuros => "circulo",
    })
}

fn revolver(m: &mut Montador, nome: &str, sketch: Id, angulo: &str) {
    let id = m.doc.add_feature(FeatureKind::Revolve(Revolve {
        end: None,
        sketch,
        axis: AxisRef::Origin(OriginAxis::Y),
        angle: angulo.into(),
        symmetric: false,
        op: BoolOp::Add,
        thin: None,
        thin_side: 0,
        angle2: None,
        regioes: vec![],
    }));
    if let Some(f) = m.doc.feature_mut(id) {
        f.name = nome.into();
    }
}

/// Volume comum entre um cilindro de raio `a` e a metade (x > 0) de outro, de raio `b ≤ a`, com os eixos
/// cruzados em 90°: ∫ sobre o disco de `b` de √(a² − y²). Com raios iguais dá 8a³/3 (a metade do sólido
/// de Steinmetz).
fn meia_intersecao(a: f64, b: f64) -> f64 {
    // y = b·sen(t) tira a raiz da borda e a regra de Simpson converge depressa
    let n = 400;
    let h = PI / n as f64;
    let f = |t: f64| {
        let y = b * t.sin();
        2. * b * t.cos() * (a * a - y * y).max(0.).sqrt() * b * t.cos()
    };
    (0..=n).map(|k| f(-PI / 2. + k as f64 * h) * if k == 0 || k == n { 1. } else if k % 2 == 1 { 4. } else { 2. }).sum::<f64>() * h / 3.
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{recompute, Status};

    fn medir(d: &Document) -> (f64, [f64; 3]) {
        let r = recompute(d);
        assert!(r.param_error.is_none(), "{:?}", r.param_error);
        for f in &d.features {
            assert_eq!(r.status[&f.id], Status::Ok, "{} / {}", d.name, f.name);
        }
        assert_eq!(r.bodies.len(), 1, "{}", d.name);
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in r.bodies[0].mesh.positions.chunks_exact(3) {
            for i in 0..3 {
                lo[i] = lo[i].min(f64::from(p[i]));
                hi[i] = hi[i].max(f64::from(p[i]));
            }
        }
        (r.bodies[0].mass.volume, [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]])
    }

    #[test]
    fn meia_intersecao_de_raios_iguais_e_a_de_steinmetz() {
        assert!((meia_intersecao(12., 12.) - 8. * 12f64.powi(3) / 3.).abs() < 1e-6);
        // saída fina: o cilindro pequeno anda quase a do eixo até a parede (π b² a)
        assert!((meia_intersecao(100., 1.) / (PI * 100.) - 1.).abs() < 1e-4);
    }

    /// Tubo de 25. Caixas: luva Ø 25,4 + 2·2,5 = 30,4 por 2·20 + 3 = 43; cotovelo de 90° R 37,5 vai de 0 a
    /// 37,5 + 12,5 = 50 nos dois lados do plano; tê 75 de ponta a ponta e 12,5 + 37,5 = 50 na saída;
    /// redução 10 + 25 + 10 = 45; tampão 20 + 2,5 = 22,5; flange Ø 60 por 7,5.
    #[test]
    fn cada_familia_da_o_volume_e_a_caixa_da_conta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let caixas = [[30.4, 30.4, 43.], [50., 25., 50.], [50., 25., 75.], [25., 25., 45.], [30.4, 30.4, 22.5], [60., 60., 7.5]];
        for (f, caixa) in Familia::TODAS.into_iter().zip(caixas) {
            let c = Conexao::nova(f, 25.);
            let (v, l) = medir(&c.documento().unwrap());
            assert!((v - c.volume()).abs() < 2e-3 * c.volume(), "{f:?}: {v} contra {}", c.volume());
            for k in 0..3 {
                assert!((l[k] - caixa[k]).abs() < 0.15, "{f:?}: {l:?} contra {caixa:?}");
            }
        }
    }

    #[test]
    fn mudar_o_parametro_da_peca_muda_a_conexao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        for (f, nome, m, valor) in [(Familia::Luva, "encaixe", Medida::Encaixe, 30.), (Familia::Cotovelo, "raio", Medida::Raio, 60.), (Familia::Cotovelo, "angulo", Medida::Angulo, 45.), (Familia::Flange, "furo", Medida::DiametroFuro, 5.)] {
            let mut c = Conexao::nova(f, 25.);
            let mut d = c.documento().unwrap();
            d.params.iter_mut().find(|p| p.name == nome).unwrap().expr = num(valor);
            c.definir(m, valor);
            let (v, _) = medir(&d);
            assert!((v - c.volume()).abs() < 2e-3 * c.volume(), "{f:?} {nome}: {v} contra {}", c.volume());
        }
    }

    #[test]
    fn traco_e_diametro_em_dezesseis_avos() {
        // traço 8 = 1/2 pol = 12,7 mm; traço 16 = 1 pol
        assert!((de_por_traco(8) - 12.7).abs() < 1e-12 && (de_por_traco(16) - 25.4).abs() < 1e-12);
    }

    #[test]
    fn norma_sem_fonte_sai_como_sugestao_e_medida_errada_diz_qual() {
        let mut c = Conexao::nova(Familia::Luva, 25.);
        assert!(!c.descricao().contains("sugestão"));
        c.norma = "Catálogo X".into();
        assert!(c.descricao().contains("sugestão"));
        c.fonte = "página 12".into();
        assert!(!c.descricao().contains("sugestão"));
        c.encaixe = 0.;
        assert!(c.validar().unwrap_err().starts_with("Encaixe"));
        let r = Conexao { de2: 30., ..Conexao::nova(Familia::Reducao, 25.) };
        assert!(r.documento().is_err());
        let f = Conexao { circulo: 58., ..Conexao::nova(Familia::Flange, 25.) };
        assert!(f.validar().unwrap_err().contains("furos"));
    }
}
