// SPDX-License-Identifier: LGPL-2.1-or-later
//! Integrador: caminho com amostragem direta das luzes e peso de múltipla importância (potência).

use crate::amostra::{base, luminancia, Sorteio};
use crate::bsdf::{self, Sup};
use crate::{Cena, Fundo, Material, Piso};
use glam::{Affine3A, Vec3, Vec3A};

/// Contribuição indireta acima disto é cortada: um raio raro muito claro vira um ponto branco.
const TETO_INDIRETO: f32 = 12.;
/// Superfícies de vidro que um caminho atravessa sem gastar rebatida. Uma peça oca tem quatro.
const TETO_VIDRO: u32 = 16;

#[derive(Clone, Copy, Debug)]
pub struct Ajustes {
    pub rebatidas: u32,
    pub semente: u64,
    /// só a luz direta e o ambiente (filme rápido)
    pub rapido: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { rebatidas: 6, semente: 1, rapido: false }
    }
}

/// Cena com as transformações inversas prontas.
pub struct Preparada {
    pub cena: Cena,
    inversas: Vec<(Affine3A, Vec3A, Vec3A)>,
    eps: f32,
    piso_material: Material,
    /// há corpo que deixa a luz passar: a sombra precisa somar o que atravessa
    tem_vidro: bool,
}

struct Toque {
    t: f32,
    p: Vec3,
    /// normal geométrica voltada para o raio
    ng: Vec3,
    ns: Vec3,
    material: usize,
    de_dentro: bool,
    piso: bool,
}

/// O que um raio da câmera devolve.
#[derive(Clone, Copy, Default)]
pub struct Amostra {
    /// luz que chega (linear)
    pub cor: Vec3,
    /// 1 se o ponto é da peça (ou piso visível); 0 se é fundo
    pub cobre: f32,
    /// chão invisível: luz que chegaria sem obstáculo e a que chega
    pub sombra_total: f32,
    pub sombra_chega: f32,
    /// para a redução de ruído
    pub albedo: Vec3,
    pub normal: Vec3,
    pub distancia: f32,
}

fn peso(a: f32, b: f32) -> f32 {
    let (a2, b2) = (a * a, b * b);
    a2 / (a2 + b2)
}

impl Preparada {
    pub fn nova(cena: Cena) -> Preparada {
        let inversas = cena
            .objetos
            .iter()
            .map(|o| {
                let (lo, hi) = o.malha.bvh.caixa();
                let (mut a, mut b) = (Vec3A::INFINITY, Vec3A::NEG_INFINITY);
                for i in 0..8 {
                    let p = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
                    let p = Vec3A::from(o.posicao.transform_point3(p));
                    a = a.min(p);
                    b = b.max(p);
                }
                (o.posicao.inverse(), a, b)
            })
            .collect();
        let tamanho = cena.caixa().map_or(1., |(a, b)| (b - a).length());
        let piso_material = match cena.piso {
            Piso::Liso { cor, rugosidade, .. } => Material { cor, rugosidade, ..Default::default() },
            _ => Material { cor: Vec3::splat(0.4), especular: 0., ..Default::default() },
        };
        let tem_vidro = cena.objetos.iter().any(|o| cena.materiais.get(o.material).is_some_and(|m| m.transparencia > 0. && m.metal < 1.));
        Preparada { cena, inversas, eps: (tamanho * 2e-5).max(1e-5), piso_material, tem_vidro }
    }

    /// Primeiro corpo no caminho: (distância, objeto, acerto).
    fn corpos(&self, o: Vec3, d: Vec3, mut tmax: f32, qualquer: bool) -> Option<(usize, crate::bvh::Acerto)> {
        let inv = Vec3A::from(d).recip();
        let oa = Vec3A::from(o);
        let mut melhor = None;
        for (i, (ob, (m, lo, hi))) in self.cena.objetos.iter().zip(&self.inversas).enumerate() {
            let a = (*lo - oa) * inv;
            let b = (*hi - oa) * inv;
            if a.min(b).max_element().max(0.) > a.max(b).min_element().min(tmax) * 1.0000004 {
                continue;
            }
            // transformação sem escala: a distância no corpo é a do mundo
            let (ol, dl) = (m.transform_point3(o), m.transform_vector3(d));
            if let Some(h) = ob.malha.bvh.raio(ol, dl, self.eps, tmax, qualquer) {
                tmax = h.t;
                melhor = Some((i, h));
                if qualquer {
                    break;
                }
            }
        }
        melhor
    }

    fn toque(&self, o: Vec3, d: Vec3, piso_visivel: bool) -> Option<Toque> {
        let mut tmax = f32::INFINITY;
        let mut piso = None;
        if let Piso::Sombra { z } | Piso::Liso { z, .. } = self.cena.piso {
            if piso_visivel && d.z < -1e-6 && o.z > z {
                tmax = (z - o.z) / d.z;
                piso = Some(tmax);
            }
        }
        if let Some((i, h)) = self.corpos(o, d, tmax, false) {
            let ob = &self.cena.objetos[i];
            let [a, b, c] = ob.malha.tris[h.tri as usize].map(|k| k as usize);
            let m = &ob.malha;
            let mut ng = ob.posicao.transform_vector3((m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a])).normalize_or(Vec3::Z);
            let mut ns = if m.nrm.is_empty() { ng } else { ob.posicao.transform_vector3(m.nrm[a] * (1. - h.u - h.v) + m.nrm[b] * h.u + m.nrm[c] * h.v).normalize_or(ng) };
            // a orientação de fora vem das normais por vértice; sem elas, da ordem dos vértices
            if ng.dot(ns) < 0. {
                ng = -ng;
            }
            let de_dentro = ng.dot(d) > 0.;
            if de_dentro {
                ng = -ng;
                ns = -ns;
            }
            return Some(Toque { t: h.t, p: o + d * h.t, ng, ns, material: ob.material, de_dentro, piso: false });
        }
        piso.map(|t| {
            let mut p = o + d * t;
            if let Piso::Sombra { z } | Piso::Liso { z, .. } = self.cena.piso {
                p.z = z;
            }
            Toque { t, p, ng: Vec3::Z, ns: Vec3::Z, material: 0, de_dentro: false, piso: true }
        })
    }

    fn livre(&self, p: Vec3, wi: Vec3, dist: f32) -> bool {
        if let Piso::Sombra { z } | Piso::Liso { z, .. } = self.cena.piso {
            // luz abaixo do chão não passa
            if wi.z < -1e-6 && p.z > z + self.eps && (z - p.z) / wi.z < dist {
                return false;
            }
        }
        self.corpos(p, wi, dist - self.eps * 2., true).is_none()
    }

    /// Quanto da luz chega de `p` até `dist` na direção `wi`: a fração por cor e se passou por vidro.
    /// O vidro é atravessado em linha reta, sem o desvio da refração: assim a luz de estúdio alcança
    /// o que está dentro dele, em vez de virar uma cáustica cheia de grão.
    fn passagem(&self, p: Vec3, wi: Vec3, dist: f32) -> (Vec3, bool) {
        if !self.tem_vidro {
            return (if self.livre(p, wi, dist) { Vec3::ONE } else { Vec3::ZERO }, false);
        }
        if let Piso::Sombra { z } | Piso::Liso { z, .. } = self.cena.piso {
            if wi.z < -1e-6 && p.z > z + self.eps && (z - p.z) / wi.z < dist {
                return (Vec3::ZERO, false);
            }
        }
        let (mut o, mut resta) = (p, dist - self.eps * 2.);
        let mut fracao = Vec3::ONE;
        for n in 0..TETO_VIDRO {
            let Some(h) = self.toque(o, wi, false).filter(|h| h.t < resta) else { return (fracao, n > 0) };
            let m = &self.cena.materiais[h.material];
            let vidro = m.transparencia.clamp(0., 1.) * (1. - m.metal.clamp(0., 1.));
            if vidro <= 0. {
                return (Vec3::ZERO, false);
            }
            let reflete = bsdf::fresnel(-wi.dot(h.ng), m.ior.max(1.0001));
            fracao *= bsdf::tinta_do_vidro(m.cor) * (vidro * (1. - reflete));
            let passo = h.t + self.eps * 2.;
            o += wi * passo;
            resta -= passo;
        }
        (Vec3::ZERO, false)
    }

    /// Luz direta num ponto, somando todas as luzes e o ambiente. `ver` devolve valor × cosseno e a
    /// densidade da superfície para a direção; o retorno é (com sombra, sem sombra).
    fn direta(&self, p: Vec3, s: &mut Sorteio, mis: bool, ver: impl Fn(Vec3) -> (Vec3, f32)) -> (Vec3, Vec3) {
        let (mut chega, mut total) = (Vec3::ZERO, Vec3::ZERO);
        let mut soma = |wi: Vec3, dist: f32, li: Vec3, pdf: f32| {
            let (f, ps) = ver(wi);
            if f == Vec3::ZERO || li == Vec3::ZERO {
                return;
            }
            total += f * li;
            let (passa, vidro) = self.passagem(p, wi, dist);
            // através do vidro só esta conta vale: o caminho sorteado que o atravessa não soma a luz
            let w = if mis && pdf > 0. && !vidro { peso(pdf, ps) } else { 1. };
            chega += f * li * passa * w;
        };
        for l in &self.cena.luzes {
            let u = s.v2();
            if let Some(a) = l.amostrar(p, u) {
                soma(a.wi, a.dist, a.li, a.pdf);
            }
        }
        if !self.cena.ambiente.nulo() {
            let (wi, li, pdf) = self.cena.ambiente.amostrar(s.v2());
            soma(wi, f32::INFINITY, li, pdf);
        }
        (chega, total)
    }

    /// O fundo da imagem visto através do vidro: a parte neutra da luz que passa vira transparência
    /// do ponto e o que sobra de cor tinge o fundo pelo tom médio dele.
    fn atras_do_vidro(&self, r: &mut Amostra, vaz: Vec3) {
        let neutra = vaz.min_element().clamp(0., 1.);
        let medio = match self.cena.fundo {
            Fundo::Degrade(a, b) => (Vec3::from(a.map(crate::amostra::para_linear)) + Vec3::from(b.map(crate::amostra::para_linear))) * 0.5,
            _ => Vec3::splat(0.8),
        };
        r.cobre = 1. - neutra;
        r.cor += (vaz - Vec3::splat(neutra)).max(Vec3::ZERO) * medio;
    }

    /// Caminho de um raio da câmera. `fundo_tela` é a altura relativa do ponto na imagem (0 topo).
    pub fn tracar(&self, mut o: Vec3, mut d: Vec3, aj: &Ajustes, s: &mut Sorteio) -> Amostra {
        let mut r = Amostra::default();
        let mut vaz = Vec3::ONE;
        let mut pdf_ant = 0.;
        let mut especular = true;
        let mut primario = true;
        let rebatidas = if aj.rapido { 2 } else { aj.rebatidas };
        let mut nivel = 0;
        // rebatidas gastas: atravessar vidro não conta, para o interior não sair preto
        let (mut gastas, mut vidros) = (0, 0);
        // já houve amostragem direta das luzes, e desde então o caminho só passou por vidro
        let (mut somou_direta, mut pelo_vidro) = (false, false);
        // tudo até aqui foi vidro atravessado: a redução de ruído se guia pelo que está atrás dele
        let mut so_vidro = true;
        loop {
            let toque = self.toque(o, d, true);
            // a luz que chega por trás do vidro já entrou na amostragem direta
            let ja_somada = somou_direta && pelo_vidro;
            // painéis de luz e sol, vistos por reflexos e refrações (não pela câmera direta)
            if nivel > 0 && !ja_somada {
                for l in &self.cena.luzes {
                    if let Some((t, le, pl)) = l.acerto(o, d) {
                        let antes = toque.as_ref().is_none_or(|h| t < h.t);
                        if antes {
                            let w = if especular { 1. } else { peso(pdf_ant, pl) };
                            r.cor += cortar(vaz * le * w, nivel);
                        }
                    }
                }
            }
            let Some(h) = toque else {
                if nivel == 0 {
                    r.distancia = 1e9;
                    r.albedo = Vec3::ONE;
                    if matches!(self.cena.fundo, Fundo::Ambiente) {
                        r.cor = self.cena.ambiente.radiancia(d);
                        r.cobre = 1.;
                    }
                } else if so_vidro && !matches!(self.cena.fundo, Fundo::Ambiente) {
                    // por dentro do vidro se vê o fundo da imagem, e não a luz de ambiente
                    self.atras_do_vidro(&mut r, vaz);
                } else if !ja_somada {
                    let w = if especular { 1. } else { peso(pdf_ant, self.cena.ambiente.pdf(d)) };
                    r.cor += cortar(vaz * self.cena.ambiente.radiancia(d) * w, nivel);
                }
                return r;
            };
            // chão invisível visto pela câmera: mede só a sombra
            if h.piso && primario && matches!(self.cena.piso, Piso::Sombra { .. }) {
                r.albedo = Vec3::ONE;
                r.normal = Vec3::Z;
                r.distancia = h.t;
                let p = h.p + Vec3::Z * self.eps * 2.;
                let (chega, total) = self.direta(p, s, false, |wi| (Vec3::splat(wi.z.max(0.)), 0.));
                r.sombra_chega = luminancia(chega);
                r.sombra_total = luminancia(total);
                return r;
            }
            if h.piso && so_vidro && matches!(self.cena.piso, Piso::Sombra { .. }) {
                let (chega, total) = self.direta(h.p + Vec3::Z * self.eps * 2., s, false, |wi| (Vec3::splat(wi.z.max(0.)), 0.));
                self.atras_do_vidro(&mut r, vaz * (luminancia(chega) / luminancia(total).max(1e-6)).min(1.));
                return r;
            }
            let m = if h.piso { &self.piso_material } else { &self.cena.materiais[h.material] };
            let mut cor = m.cor;
            if let Some(t) = &m.textura {
                cor *= t.triplanar(h.p, h.ns, m.escala_textura);
            }
            let sup = Sup::de(m, cor);
            if nivel == 0 {
                r.cobre = 1.;
                r.albedo = if sup.transparencia > 0.5 || sup.metal > 0.5 { Vec3::ONE } else { cor };
                r.normal = h.ns;
                r.distancia = h.t;
            } else if so_vidro && sup.transparencia < 0.5 {
                r.albedo = if sup.metal > 0.5 { Vec3::ONE } else { cor };
                r.normal = h.ns;
                r.distancia += h.t;
                so_vidro = false;
            }
            r.cor += cortar(vaz * m.emissao, nivel);
            let wo_mundo = -d;
            // normal de sombreamento não pode virar as costas para quem olha
            let mut n = h.ns;
            if n.dot(wo_mundo) < 0.02 {
                n = (n + wo_mundo * (0.02 - n.dot(wo_mundo)) * 1.5).normalize_or(h.ng);
            }
            let (t, b) = base(n);
            let local = |v: Vec3| Vec3::new(v.dot(t), v.dot(b), v.dot(n));
            let wo = local(wo_mundo);
            if wo.z <= 0. {
                return r;
            }
            let fora = h.p + h.ng * self.eps * 2.;
            if sup.transparencia < 1. || sup.metal > 0. {
                let (chega, _) = self.direta(fora, s, true, |wi| {
                    if wi.dot(h.ng) <= 0. {
                        return (Vec3::ZERO, 0.);
                    }
                    let (f, p) = bsdf::avaliar(&sup, wo, local(wi));
                    (f, p)
                });
                r.cor += cortar(vaz * chega, nivel);
            }
            if gastas >= rebatidas && sup.transparencia < 0.5 {
                return r;
            }
            let (l, e, u) = (s.f(), s.f(), s.v2());
            let Some(a) = bsdf::amostrar(&sup, wo, h.de_dentro, l, e, u) else { return r };
            let wi = (t * a.wi.x + b * a.wi.y + n * a.wi.z).normalize();
            let atravessa = wi.dot(h.ng) < 0.;
            if atravessa && !a.especular {
                return r;
            }
            if a.especular {
                vidros += 1;
                pelo_vidro = true;
                so_vidro &= atravessa;
                if vidros > TETO_VIDRO {
                    return r;
                }
            } else {
                gastas += 1;
                somou_direta = true;
                pelo_vidro = false;
                so_vidro = false;
                if gastas > rebatidas {
                    return r;
                }
            }
            vaz *= a.peso;
            pdf_ant = a.pdf;
            especular = a.especular;
            primario = false;
            o = h.p + h.ng * self.eps * if atravessa { -2. } else { 2. };
            d = wi;
            nivel += 1;
            // roleta russa: caminhos que já carregam pouco param cedo, sem mudar a média
            if nivel > 3 {
                let q = vaz.max_element().clamp(0.05, 0.95);
                if s.f() > q {
                    return r;
                }
                vaz /= q;
            }
            if vaz.max_element() <= 0. || !vaz.is_finite() {
                return r;
            }
        }
    }

    /// Ponto da peça sob o ponto `(x, y)` de uma imagem `l`×`a` (foco por clique).
    pub fn ponto_em(&self, x: f32, y: f32, l: u32, a: u32) -> Option<Vec3> {
        let mut c = self.cena.camera;
        c.lente = 0.;
        let (o, d) = c.raio(x, y, l, a, glam::Vec2::ZERO);
        self.toque(o, d, false).map(|h| h.p)
    }

    /// Irradiância (luminância) que chega a um ponto, para os testes.
    pub fn irradiancia(&self, p: Vec3, n: Vec3, amostras: u32) -> f32 {
        let mut soma = 0.;
        for i in 0..amostras {
            let mut s = Sorteio::novo(7, 0, 0, i);
            let (chega, _) = self.direta(p, &mut s, false, |wi| (Vec3::splat(wi.dot(n).max(0.)), 0.));
            soma += luminancia(chega);
        }
        soma / amostras as f32
    }
}

fn cortar(c: Vec3, nivel: u32) -> Vec3 {
    if nivel == 0 {
        return c;
    }
    let m = c.max_element();
    if m > TETO_INDIRETO { c * (TETO_INDIRETO / m) } else { c }
}
