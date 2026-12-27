// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ergonomia (B152, B178, B208, B209, ADR 0135): manequim articulado dentro da montagem.
//!
//! O manequim mora na montagem ([`crate::Assembly::manequins`]) com medidas, postura, alvos das mãos,
//! posturas salvas e animação. Nada aqui depende de sólido: o corpo é malha própria, fora da lista de peças.
//!
//! - [`medidas`]: o corpo; - [`corpo`]: juntas, limites e forma; - [`metodos`]: RULA, REBA, OWAS, NIOSH;
//! - [`animacao`]: posturas no tempo; - [`relatorio`]: a página para imprimir;
//! - [`roteiro`]: ações que viram movimento, sobre [`apoio`]; - [`pecas`]: a porta que se move junto;
//! - [`conferir`]: choques, folgas e notas no tempo; - [`relatorio_pessoa`]: a página da simulação.

pub mod animacao;
pub mod apoio;
pub mod conferir;
pub mod corpo;
pub mod medidas;
pub mod metodos;
pub mod pecas;
pub mod relatorio;
pub mod relatorio_pessoa;
pub mod roteiro;

use crate::{Assembly, Placement, V3};
use corpo::{Apoio, Esqueleto, Faixa, Postura, Seg, BRACO, DIR, ESQ, GDL, N, N_SEG, PESCOCO, TRONCO};
use fenkra_core::Id;
use medidas::{Medidas, Percentil, Sexo};
use metodos::Tarefa;
use serde::{Deserialize, Serialize};

/// Onde o manequim está: um ponto do piso e para que lado olha, em graus a partir de +X. Fica sempre em pé
/// no eixo Z da montagem.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Lugar {
    pub pos: V3,
    #[serde(default)]
    pub giro: f64,
}

impl Lugar {
    pub fn placement(&self) -> Placement {
        let (s, c) = self.giro.to_radians().sin_cos();
        Placement { origin: self.pos, rot: [[c, s, 0.], [-s, c, 0.], [0., 0., 1.]] }
    }

    /// Entre dois lugares, girando pelo lado mais curto.
    pub fn entre(&self, b: &Lugar, t: f64) -> Lugar {
        let d = (b.giro - self.giro + 180.).rem_euclid(360.) - 180.;
        Lugar { pos: [0, 1, 2].map(|i| self.pos[i] + (b.pos[i] - self.pos[i]) * t), giro: self.giro + d * t }
    }
}

/// Limite e faixas de uma junta trocados pela pessoa.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Ajuste {
    pub junta: usize,
    pub min: f64,
    pub max: f64,
    #[serde(default)]
    pub faixa: Option<Faixa>,
}

/// O ponto que uma mão segura: preso a uma peça, anda com ela; sem peça, fica no mundo.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Alvo {
    #[serde(default)]
    pub comp: Option<Id>,
    /// no sistema da peça, ou do mundo sem peça
    pub ponto: V3,
}

impl Alvo {
    pub fn no_mundo(&self, asm: &Assembly) -> Option<V3> {
        match self.comp {
            Some(c) => asm.lugar(c).map(|l| l.point(self.ponto)),
            None => Some(self.ponto),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PosturaSalva {
    pub nome: String,
    pub postura: Postura,
}

fn sim() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Manequim {
    pub id: Id,
    pub nome: String,
    #[serde(default = "sim")]
    pub visivel: bool,
    #[serde(default)]
    pub sexo: Sexo,
    /// percentil de onde as medidas saíram; `None` quando a pessoa mudou alguma
    #[serde(default)]
    pub percentil: Option<Percentil>,
    pub medidas: Medidas,
    pub lugar: Lugar,
    pub postura: Postura,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ajustes: Vec<Ajuste>,
    /// juntas que o alcance não mexe
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub travadas: Vec<usize>,
    #[serde(default)]
    pub alvos: [Option<Alvo>; 2],
    /// o alcance pode mexer também no tronco
    #[serde(default)]
    pub usa_tronco: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub salvas: Vec<PosturaSalva>,
    #[serde(default)]
    pub tarefa: Tarefa,
    #[serde(default)]
    pub animacao: animacao::Animacao,
}

/// Cor de uma junta ou parte.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Cor {
    /// sem faixa publicada
    Neutra,
    Verde,
    Amarela,
    Vermelha,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Conforto {
    pub juntas: [Cor; N],
    pub partes: [Cor; N_SEG],
    /// 0 a 100: junta verde vale 1, amarela meio, vermelha nada. Conta do Fenkra, não é método publicado.
    pub indice: f64,
}

impl Conforto {
    pub fn da_parte(&self, s: Seg) -> Cor {
        self.partes[s as usize]
    }
}

impl Manequim {
    pub fn novo(id: Id, nome: String, sexo: Sexo, p: Percentil) -> Manequim {
        Manequim { id, nome, visivel: true, sexo, percentil: Some(p), medidas: Medidas::do_percentil(sexo, p), lugar: Lugar::default(), postura: Postura::prontas()[0].1, ajustes: vec![], travadas: vec![], alvos: [None; 2], usa_tronco: false, salvas: vec![], tarefa: Tarefa::default(), animacao: Default::default() }
    }

    pub fn limites(&self, junta: usize) -> (f64, f64) {
        self.ajustes.iter().find(|a| a.junta == junta).map_or((GDL[junta].min, GDL[junta].max), |a| (a.min, a.max))
    }

    pub fn faixa(&self, junta: usize) -> Option<Faixa> {
        self.ajustes.iter().find(|a| a.junta == junta).map_or(GDL[junta].faixa, |a| a.faixa)
    }

    /// Troca limite e faixa; igual ao de fábrica, o ajuste some.
    pub fn ajustar(&mut self, a: Ajuste) {
        self.ajustes.retain(|x| x.junta != a.junta);
        let g = &GDL[a.junta];
        if (a.min, a.max, a.faixa) != (g.min, g.max, g.faixa) {
            self.ajustes.push(a);
        }
        self.postura = self.dentro(self.postura);
    }

    /// Muda um ângulo, preso ao limite. Devolve `false` se o limite cortou o pedido.
    pub fn girar(&mut self, junta: usize, graus: f64) -> bool {
        let (a, b) = self.limites(junta);
        let v = if graus.is_finite() { graus.max(a).min(b) } else { self.postura.g[junta] };
        self.postura.g[junta] = v;
        // mexida à mão, a postura volta a encostar no piso
        self.postura.quadril = None;
        v == graus
    }

    /// A postura com cada ângulo dentro do limite.
    pub fn dentro(&self, mut p: Postura) -> Postura {
        for i in 0..N {
            let (a, b) = self.limites(i);
            p.g[i] = p.g[i].max(a).min(b);
        }
        for g in &mut p.giro_perna {
            for (x, (a, b)) in g.iter_mut().zip(corpo::PERNA_GIRO) {
                *x = x.max(a).min(b);
            }
        }
        p
    }

    /// Postura escolhida à mão: solta os alvos, que puxariam o braço de volta.
    pub fn assumir(&mut self, p: Postura) {
        self.postura = Postura { quadril: None, ..self.dentro(p) };
        self.alvos = [None; 2];
    }

    pub fn esqueleto(&self) -> Esqueleto {
        corpo::esqueleto(&self.medidas, &self.postura)
    }

    pub fn no_mundo(&self) -> Esqueleto {
        self.esqueleto().no_mundo(&self.lugar.placement())
    }

    pub fn conforto(&self) -> Conforto {
        self.conforto_de(&self.postura)
    }

    pub fn conforto_de(&self, p: &Postura) -> Conforto {
        let mut c = Conforto { juntas: [Cor::Neutra; N], partes: [Cor::Neutra; N_SEG], indice: 100. };
        let (mut soma, mut n) = (0., 0.);
        for i in 0..N {
            // sentado, o joelho dobrado é o esperado
            let Some(f) = self.faixa(i).filter(|_| !(p.apoio == Apoio::Sentado && corpo::e_joelho(i))) else { continue };
            let dentro = |r: [f64; 2]| p.g[i] >= r[0] - 1e-9 && p.g[i] <= r[1] + 1e-9;
            let cor = if dentro(f.verde) {
                Cor::Verde
            } else if dentro(f.amarela) {
                Cor::Amarela
            } else {
                Cor::Vermelha
            };
            c.juntas[i] = cor;
            let s = GDL[i].seg as usize;
            c.partes[s] = c.partes[s].max(cor);
            soma += match cor {
                Cor::Verde => 1.,
                Cor::Amarela => 0.5,
                _ => 0.,
            };
            n += 1.;
        }
        if n > 0. {
            c.indice = 100. * soma / n;
        }
        c
    }

    /// Leva a pegada da mão até o ponto do mundo mexendo no ombro e no cotovelo (e no tronco, se ligado),
    /// sem passar dos limites nem mexer em junta travada. Devolve quanto faltou, em mm.
    pub fn alcancar(&mut self, lado: usize, alvo: V3) -> f64 {
        let alvo = self.lugar.placement().to_local(alvo);
        let b = BRACO[lado];
        let mut juntas = vec![b, b + 1, b + 2, b + 3];
        if self.usa_tronco {
            juntas.extend([TRONCO, TRONCO + 1, TRONCO + 2]);
        }
        juntas.retain(|j| !self.travadas.contains(j));
        // começa da postura atual; se empacar num limite, tenta com o cotovelo dobrado e com o braço alto
        let mut melhor = (f64::INFINITY, self.postura);
        for (ombro, cotovelo) in [(None, None), (Some(30.), Some(80.)), (Some(110.), Some(60.)), (Some(0.), Some(100.))] {
            let mut p = self.postura;
            for (j, v) in [(b, ombro), (b + 3, cotovelo)] {
                if let Some(v) = v.filter(|_| juntas.contains(&j)) {
                    let (min, max) = self.limites(j);
                    p.g[j] = f64::max(v, min).min(max);
                }
            }
            let r = self.descer(&mut p, lado, alvo, &juntas);
            if r < melhor.0 - 0.5 {
                melhor = (r, p);
            }
            if melhor.0 < 1. {
                break;
            }
        }
        self.postura = melhor.1;
        melhor.0
    }

    /// Mínimos quadrados amortecidos sobre os ângulos escolhidos.
    fn descer(&self, p: &mut Postura, lado: usize, alvo: V3, juntas: &[usize]) -> f64 {
        const AMORTECE: f64 = 4.;
        const PASSO_MAX: f64 = 12.;
        let pega = |p: &Postura| corpo::esqueleto(&self.medidas, p).pega[lado];
        let falta = |p: &Postura| crate::sub(alvo, pega(p));
        let mut r = falta(p);
        // cotovelo esticado apontando para o alvo não tem para onde dobrar: dá um começo
        let cot = BRACO[lado] + 3;
        if p.g[cot] < 5. && juntas.contains(&cot) && crate::norm(r) > 1. {
            p.g[cot] = self.limites(cot).1.min(15.).max(self.limites(cot).0);
            r = falta(p);
        }
        for _ in 0..150 {
            if crate::norm(r) < 0.05 {
                break;
            }
            let aqui = pega(p);
            let cols: Vec<(usize, V3)> = juntas
                .iter()
                .map(|&j| {
                    let mut q = *p;
                    q.g[j] += 0.01;
                    (j, crate::sub(pega(&q), aqui).map(|x| x / 0.01))
                })
                .collect();
            let mut livres = cols;
            // junta no batente e puxada para fora sai da conta desta volta
            let passo = loop {
                let mut a = [[0.; 3]; 3];
                for (i, linha) in a.iter_mut().enumerate() {
                    for (k, x) in linha.iter_mut().enumerate() {
                        *x = livres.iter().map(|(_, c)| c[i] * c[k]).sum::<f64>() + if i == k { AMORTECE } else { 0. };
                    }
                }
                let Some(y) = resolver3(a, r) else { break vec![] };
                let d: Vec<(usize, f64)> = livres.iter().map(|(j, c)| (*j, crate::dot(*c, y))).collect();
                let presa = d.iter().position(|(j, x)| {
                    let (min, max) = self.limites(*j);
                    (p.g[*j] <= min + 1e-9 && *x < -1e-9) || (p.g[*j] >= max - 1e-9 && *x > 1e-9)
                });
                match presa {
                    Some(i) => {
                        livres.remove(i);
                    }
                    None => break d,
                }
            };
            let maior = passo.iter().fold(0., |m: f64, (_, x)| m.max(x.abs()));
            if maior < 1e-6 {
                break;
            }
            // encurta o passo até a distância cair
            let mut k = (PASSO_MAX / maior).min(1.);
            let mut andou = false;
            for _ in 0..8 {
                let mut q = *p;
                for (j, x) in &passo {
                    let (min, max) = self.limites(*j);
                    q.g[*j] = (q.g[*j] + x * k).max(min).min(max);
                }
                let nova = falta(&q);
                if crate::norm(nova) < crate::norm(r) - 1e-9 {
                    (*p, r, andou) = (q, nova, true);
                    break;
                }
                k *= 0.5;
            }
            if !andou {
                break;
            }
        }
        crate::norm(r)
    }

    /// Vira o pescoço para o ponto do mundo. Devolve `false` se o limite do pescoço não deixou.
    pub fn olhar_para(&mut self, alvo: V3) -> bool {
        let e = self.esqueleto();
        let l = self.lugar.placement().to_local(alvo);
        let mut chegou = true;
        // a direção sai dos olhos, que andam com a cabeça: duas voltas bastam para assentar
        let mut olhos = e.olhos;
        for _ in 0..3 {
            let d = e.tronco.dir_to_local(crate::sub(l, olhos));
            if crate::norm(d) < 1. {
                return false;
            }
            // cabeça = giro em Y (baixar), depois em Z (virar): x' = cos b · cos z, y' = sen z, z' = −sen b · cos z
            let vira = (d[1] / crate::norm(d)).clamp(-1., 1.).asin().to_degrees();
            let baixa = (-d[2]).atan2(d[0]).to_degrees();
            self.postura.g[PESCOCO + 1] = 0.;
            chegou = self.girar(PESCOCO + 2, vira);
            chegou &= self.girar(PESCOCO, baixa);
            olhos = self.esqueleto().olhos;
        }
        chegou
    }
}

fn resolver3(a: [[f64; 3]; 3], b: V3) -> Option<V3> {
    let c = [crate::cross(a[1], a[2]), crate::cross(a[2], a[0]), crate::cross(a[0], a[1])];
    let det = crate::dot(a[0], c[0]);
    (det.abs() > 1e-12).then(|| [0, 1, 2].map(|i| (b[0] * c[0][i] + b[1] * c[1][i] + b[2] * c[2][i]) / det))
}

/// Falta aceita para dizer que a mão chegou.
pub const CHEGOU: f64 = 5.;

impl Assembly {
    pub fn manequim(&self, id: Id) -> Option<&Manequim> {
        self.manequins.iter().find(|m| m.id == id)
    }

    pub fn manequim_mut(&mut self, id: Id) -> Option<&mut Manequim> {
        self.manequins.iter_mut().find(|m| m.id == id)
    }

    /// Põe um manequim no piso, no ponto dado.
    pub fn novo_manequim(&mut self, nome: &str, sexo: Sexo, p: Percentil, pos: V3) -> Id {
        let id = self.alloc();
        let mut nome_livre = nome.to_string();
        let mut n = 1;
        while self.manequins.iter().any(|m| m.nome == nome_livre) {
            n += 1;
            nome_livre = format!("{nome} {n}");
        }
        let mut m = Manequim::novo(id, nome_livre, sexo, p);
        m.lugar.pos = pos;
        self.manequins.push(m);
        id
    }

    /// Leva as mãos de volta aos pontos presos (a peça andou, o corpo mudou). Devolve as mãos que não
    /// chegaram: manequim, lado e quanto faltou; falta infinita é peça que não existe mais.
    pub fn alcancar_alvos(&mut self, id: Id) -> Vec<(usize, f64)> {
        let Some(m) = self.manequim(id) else { return vec![] };
        let pontos = [ESQ, DIR].map(|l| m.alvos[l].map(|a| a.no_mundo(self)));
        let Some(m) = self.manequim_mut(id) else { return vec![] };
        let mut faltas = vec![];
        for l in [ESQ, DIR] {
            match pontos[l] {
                Some(Some(p)) => {
                    let f = m.alcancar(l, p);
                    if f > CHEGOU {
                        faltas.push((l, f));
                    }
                }
                Some(None) => faltas.push((l, f64::INFINITY)),
                None => {}
            }
        }
        // com o tronco ligado, a segunda mão pode ter tirado a primeira do lugar
        if let (Some(Some(p)), true) = (pontos[ESQ], m.usa_tronco && pontos[DIR].is_some()) {
            let mut braco_so = m.clone();
            braco_so.usa_tronco = false;
            let f = braco_so.alcancar(ESQ, p);
            m.postura = braco_so.postura;
            faltas.retain(|(l, _)| *l != ESQ);
            if f > CHEGOU {
                faltas.push((ESQ, f));
            }
        }
        faltas
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn homem() -> Manequim {
        Manequim::novo(Id(1), "Operador".into(), Sexo::Masculino, Percentil::P50)
    }

    #[test]
    fn limite_segura_o_angulo_e_o_ajuste_de_fabrica_some() {
        let mut m = homem();
        let cot = BRACO[DIR] + 3;
        assert!(m.girar(cot, 90.));
        assert!(!m.girar(cot, 200.));
        assert_eq!(m.postura.g[cot], 144.6);
        m.ajustar(Ajuste { junta: cot, min: 0., max: 100., faixa: GDL[cot].faixa });
        assert_eq!(m.postura.g[cot], 100., "limite novo puxa a postura");
        m.ajustar(Ajuste { junta: cot, min: GDL[cot].min, max: GDL[cot].max, faixa: GDL[cot].faixa });
        assert!(m.ajustes.is_empty());
    }

    /// O alvo sai de uma postura conhecida: a mão tem de voltar a ele com menos de 1 mm.
    #[test]
    fn mao_alcanca_ponto_de_postura_conhecida() {
        for l in [ESQ, DIR] {
            for (ombro, abre, cot) in [(60., 10., 70.), (100., 30., 40.), (20., 5., 95.), (140., 20., 30.)] {
                let mut m = homem();
                m.lugar = Lugar { pos: [500., -200., 100.], giro: 40. };
                let mut alvo = m.clone();
                alvo.postura.g[BRACO[l]] = ombro;
                alvo.postura.g[BRACO[l] + 1] = abre;
                alvo.postura.g[BRACO[l] + 3] = cot;
                let p = alvo.no_mundo().pega[l];
                let falta = m.alcancar(l, p);
                assert!(falta < 1., "lado {l}, {ombro}/{abre}/{cot}: faltou {falta}");
                assert!(crate::norm(crate::sub(m.no_mundo().pega[l], p)) < 1.);
                for i in 0..N {
                    let (a, b) = m.limites(i);
                    assert!(m.postura.g[i] >= a && m.postura.g[i] <= b);
                }
            }
        }
    }

    /// O braço estica 335 + 267 + 96,5 = 698,5 mm. Um ponto 1000 mm à frente do ombro fica 301,5 fora do
    /// alcance; com o tronco ajudando, chega.
    #[test]
    fn fora_do_alcance_diz_quanto_faltou() {
        let mut m = homem();
        let ombro = m.no_mundo().braco[DIR].origin;
        let alvo = [ombro[0] + 1000., ombro[1], ombro[2]];
        let falta = m.alcancar(DIR, alvo);
        assert!((falta - 301.5).abs() < 2., "faltou {falta}");
        let mut m = homem();
        m.usa_tronco = true;
        let baixo = [alvo[0], alvo[1], ombro[2] - 300.];
        assert!(m.alcancar(DIR, baixo) < 1.);
        assert!(m.postura.g[TRONCO] > 5.);
    }

    #[test]
    fn junta_travada_nao_mexe() {
        let mut m = homem();
        let cot = BRACO[DIR] + 3;
        m.postura.g[cot] = 90.;
        m.travadas = vec![cot];
        let p = m.no_mundo().pega[DIR];
        m.alcancar(DIR, [p[0] + 50., p[1], p[2] + 80.]);
        assert_eq!(m.postura.g[cot], 90.);
    }

    /// Ponto na frente, 45° à esquerda e na altura dos olhos: o pescoço gira perto de 45° e o olhar aponta
    /// para lá. Um ponto atrás passa do limite.
    #[test]
    fn olha_para_o_ponto() {
        let mut m = homem();
        let o = m.no_mundo().olhos;
        let alvo = [o[0] + 2000., o[1] + 2000., o[2]];
        assert!(m.olhar_para(alvo));
        let e = m.no_mundo();
        let d = crate::sub(alvo, e.olhos);
        assert!(crate::dot(e.olhar(), d) / crate::norm(d) > 0.9999);
        assert!(!m.olhar_para([-2000., 0., o[2]]));
    }

    /// Curvado a 70°: tronco vermelho (passa de 60°), braço a 70° amarelo, cotovelo a 5° amarelo.
    /// Na bancada tudo verde: índice 100.
    #[test]
    fn mapa_de_conforto() {
        let mut m = homem();
        m.assumir(Postura::prontas()[1].1);
        let c = m.conforto();
        assert_eq!(c.indice, 100.);
        assert_eq!(c.da_parte(Seg::CoxaE), Cor::Neutra, "quadril não tem faixa publicada");
        m.assumir(Postura::prontas()[4].1);
        let c = m.conforto();
        assert_eq!(c.da_parte(Seg::Tronco), Cor::Vermelha);
        assert_eq!(c.da_parte(Seg::BracoD), Cor::Amarela);
        assert_eq!(c.da_parte(Seg::AntebracoE), Cor::Amarela);
        // 18 juntas com faixa: 1 vermelha e 4 amarelas → (13 + 2) / 18
        assert!((c.indice - 100. * 15. / 18.).abs() < 1e-9, "{}", c.indice);
    }

    /// Salvar e abrir devolve o mesmo manequim; montagem antiga, sem o campo, abre vazia e não ganha o campo.
    #[test]
    fn salva_abre_e_montagem_antiga_continua_igual() {
        let mut a = Assembly::new("Posto");
        assert!(!a.to_json().contains("manequins"));
        let id = a.novo_manequim("Operador", Sexo::Feminino, Percentil::P5, [100., 50., 0.]);
        let outro = a.novo_manequim("Operador", Sexo::Masculino, Percentil::P95, [0.; 3]);
        assert_eq!(a.manequim(outro).unwrap().nome, "Operador 2");
        let m = a.manequim_mut(id).unwrap();
        m.girar(BRACO[ESQ], 45.);
        m.alvos[DIR] = Some(Alvo { comp: None, ponto: [300., 0., 900.] });
        m.salvas.push(PosturaSalva { nome: "Pegar".into(), postura: m.postura });
        m.tarefa.carga = 7.;
        let b = Assembly::from_json(&a.to_json()).unwrap();
        assert_eq!(b.manequins, a.manequins);
        assert!(b.has_item(id));
    }

    /// A mão presa a uma peça segue a peça; sem a peça, a falta é infinita em vez de um "ok".
    #[test]
    fn mao_segue_a_peca() {
        let mut a = Assembly::new("Posto");
        let g = a.add_group("Bancada", None);
        let id = a.novo_manequim("Operador", Sexo::Masculino, Percentil::P50, [0.; 3]);
        a.node_mut(g).unwrap().placement.origin = [350., -150., 1000.];
        a.manequim_mut(id).unwrap().alvos[DIR] = Some(Alvo { comp: Some(g), ponto: [0., 0., 50.] });
        assert!(a.alcancar_alvos(id).is_empty());
        let chegou = |a: &Assembly, p: V3| crate::norm(crate::sub(a.manequim(id).unwrap().no_mundo().pega[DIR], p)) < CHEGOU;
        assert!(chegou(&a, [350., -150., 1050.]));
        a.node_mut(g).unwrap().placement.origin[2] = 1200.;
        assert!(a.alcancar_alvos(id).is_empty());
        assert!(chegou(&a, [350., -150., 1250.]));
        a.manequim_mut(id).unwrap().alvos[DIR] = Some(Alvo { comp: Some(Id(9999)), ponto: [0.; 3] });
        assert_eq!(a.alcancar_alvos(id), vec![(DIR, f64::INFINITY)]);
    }
}
