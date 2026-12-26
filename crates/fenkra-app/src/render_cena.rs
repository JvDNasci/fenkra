// SPDX-License-Identifier: LGPL-2.1-or-later
//! Do documento aberto (peça ou montagem) para a cena do traçador: malhas por aparência, materiais,
//! luzes do estúdio, ambiente, fundo, chão e câmera.

use crate::app::App;
use crate::render::Camera as CameraVista;
use fenkra_core::cena::Fundo as FundoCena;
use fenkra_core::render_cfg::{Chao, ConfigRender, Estudio, LuzRender, MaterialRender, TipoLuzRender, Tom as TomCfg};
use fenkra_core::{Appearance, Document, Finish, Id};
use fenkra_render::amostra::{kelvin, para_linear};
use fenkra_render::filme::Pose;
use fenkra_render::imagem::{Revelacao, Tom};
use fenkra_render::luz::{Ambiente, Luz};
use fenkra_render::{Affine3A, Camera, Cena, Fundo, Malha, Material, Objeto, Piso, Textura, Vec3};
use fenkra_solidos::RecomputeResult;
use std::collections::HashMap;
use std::sync::Arc;

/// `FOV` vertical da vista (o mesmo de `render::Camera`).
const FOV_VISTA: f32 = 0.6;

/// Os corpos prontos para o traçador, sem luz nem câmera.
#[derive(Clone, Default)]
pub struct Modelo {
    pub objetos: Vec<Objeto>,
    pub materiais: Vec<Material>,
    /// muda quando a geometria, as posições ou os materiais mudam
    pub assinatura: u64,
}

/// Ajustes do render do que está aberto.
pub fn config(app: &App) -> ConfigRender {
    let c = match app.asm.as_ref().filter(|_| app.in_asm()) {
        Some(s) => s.asm.render.as_deref(),
        None => app.open.doc.cena.as_ref().and_then(|c| c.render.as_deref()),
    };
    c.cloned().unwrap_or_default()
}

/// Guarda os ajustes no documento. Ajuste de fábrica em arquivo que nunca os teve não é gravado.
pub fn guardar(app: &mut App, c: ConfigRender) {
    if c == config(app) {
        return;
    }
    if app.in_asm() {
        if let Some(s) = app.asm.as_mut() {
            s.asm.render = Some(Box::new(c));
            s.modified = true;
        }
    } else {
        app.open.doc.cena.get_or_insert_with(Default::default).render = Some(Box::new(c));
    }
}

fn linear(c: [u8; 3]) -> Vec3 {
    Vec3::from(c.map(|x| para_linear(x as f32 / 255.)))
}

/// Material físico de partida de um acabamento.
pub fn material_do_acabamento(f: Finish) -> MaterialRender {
    let (metal, rugosidade, transparencia) = match f {
        Finish::Fosco => (0., 0.9, 0.),
        Finish::Acetinado => (0., 0.42, 0.),
        Finish::Brilhante => (0., 0.12, 0.),
        Finish::MetalEscovado => (1., 0.36, 0.),
        Finish::MetalPolido => (1., 0.08, 0.),
        Finish::Borracha => (0., 0.8, 0.),
        Finish::Vidro => (0., 0., 1.),
    };
    MaterialRender { metal, rugosidade, transparencia, ..Default::default() }
}

struct Juntador<'a> {
    doc: &'a Document,
    pasta: Option<std::path::PathBuf>,
    materiais: Vec<Material>,
    chaves: Vec<(Appearance, Option<Id>, u8)>,
    texturas: HashMap<String, Option<Arc<Textura>>>,
}

impl Juntador<'_> {
    fn textura(&mut self, caminho: &str) -> Option<Arc<Textura>> {
        if caminho.trim().is_empty() {
            return None;
        }
        let relativo = std::path::Path::new(caminho);
        let perto = self.doc.arquivo_externo(caminho);
        let cheio = match &self.pasta {
            Some(r) if relativo.is_relative() && !perto.is_file() && r.join(relativo).is_file() => r.join(relativo),
            _ => perto,
        };
        self.texturas
            .entry(caminho.to_string())
            .or_insert_with(|| {
                // B545: as texturas que vêm com o programa não são arquivos
                if let Some(rgba) = crate::texturas_prontas::imagem(caminho) {
                    return Some(Textura::de_rgba(512, 512, &rgba));
                }
                let im = image::open(cheio).ok()?;
                let im = if im.width().max(im.height()) > 2048 { im.resize(2048, 2048, image::imageops::FilterType::Triangle) } else { im };
                let im = im.to_rgba8();
                Some(Textura::de_rgba(im.width() as usize, im.height() as usize, im.as_raw()))
            })
            .clone()
    }

    fn material(&mut self, cfg: &ConfigRender, ap: Appearance, corpo: Id, transparencia: u8) -> usize {
        let proprio = cfg.material(corpo);
        let chave = (ap, proprio.map(|_| corpo), transparencia);
        if let Some(i) = self.chaves.iter().position(|k| *k == chave) {
            return i;
        }
        let m = proprio.cloned().unwrap_or_else(|| material_do_acabamento(ap.finish));
        let (peca, _) = crate::theme::piece_colors();
        let cor = linear(if ap.color == crate::theme::PECA_PADRAO { peca.unwrap_or(ap.color) } else { ap.color });
        let (textura, escala) = if !m.textura.is_empty() {
            (self.textura(&m.textura), m.escala_textura)
        } else {
            match ap.texture.and_then(|t| self.doc.textures.get(t as usize)) {
                Some(t) => (self.textura(&t.path.clone()), t.scale as f32),
                None => (None, m.escala_textura),
            }
        };
        self.materiais.push(Material {
            cor,
            metal: m.metal,
            rugosidade: m.rugosidade,
            especular: if ap.finish == Finish::Borracha { 0.4 } else { 1. },
            transparencia: m.transparencia.max(transparencia as f32 / 100.),
            ior: m.indice_refracao,
            verniz: m.verniz,
            emissao: cor * m.emissao,
            textura,
            escala_textura: escala,
        });
        self.chaves.push(chave);
        self.materiais.len() - 1
    }
}

/// Triângulos `faixas` de uma malha do kernel como malha própria do traçador.
fn recorte(m: &fenkra_kernel::Mesh, faixas: &[(usize, usize)]) -> Option<Arc<Malha>> {
    let mut novo: HashMap<u32, u32> = HashMap::new();
    let (mut pos, mut nrm, mut tris) = (vec![], vec![], vec![]);
    for &(a, b) in faixas {
        for t in m.indices[a..b].chunks_exact(3) {
            let t = [t[0], t[1], t[2]].map(|i| {
                *novo.entry(i).or_insert_with(|| {
                    let k = i as usize * 3;
                    pos.push(Vec3::new(m.positions[k], m.positions[k + 1], m.positions[k + 2]));
                    if let Some(n) = m.normals.get(k..k + 3) {
                        nrm.push(Vec3::new(n[0], n[1], n[2]));
                    }
                    pos.len() as u32 - 1
                })
            });
            tris.push(t);
        }
    }
    if nrm.len() != pos.len() {
        nrm.clear();
    }
    (!tris.is_empty()).then(|| Malha::nova(pos, nrm, tris))
}

pub fn posicao(p: &fenkra_montagem::Placement) -> Affine3A {
    let e = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|x| Vec3::from(p.dir(x).map(|v| v as f32)));
    Affine3A::from_cols(e[0].into(), e[1].into(), e[2].into(), Vec3::from(p.origin.map(|v| v as f32)).into())
}

/// Monta os corpos visíveis do que está aberto, com as aparências que a vista mostra.
pub fn modelo(app: &App, cfg: &ConfigRender) -> Modelo {
    let montagem = app.asm.as_ref().filter(|_| app.in_asm());
    let (doc, r): (&Document, Option<&RecomputeResult>) = match montagem {
        Some(s) => (&s.view_doc, s.view.as_ref()),
        None => (&app.open.doc, app.result.as_ref()),
    };
    let Some(r) = r else { return Modelo::default() };
    let instancias: &[fenkra_montagem::lod::Instancia] = montagem.map_or(&[], |s| &s.instancias);
    let mut j = Juntador { doc, pasta: app.project.as_ref().map(|p| p.root.clone()), materiais: vec![], chaves: vec![], texturas: HashMap::new() };
    let feat: HashMap<Id, Appearance> = doc.features.iter().filter_map(|f| f.appearance.map(|a| (f.id, a))).collect();
    let mut objetos = vec![];
    for (ci, b) in r.bodies.iter().enumerate() {
        let Some(col) = doc.collectors.iter().find(|c| c.id == b.collector) else { continue };
        if !col.visible {
            continue;
        }
        let base = doc.appearance.unwrap_or(Appearance { color: col.color, finish: col.finish, texture: col.texture });
        let cena = doc.cena.as_ref();
        let base = cena.and_then(|c| c.aparencia_do_corpo(b.collector)).unwrap_or(base);
        let chave = b.collector.0;
        let opaco = doc.transparencia(b.collector).unwrap_or(0).min(85);
        if let Some(i) = instancias.iter().find(|i| i.corpo == ci) {
            let partes: Vec<_> = if i.partes.is_empty() { vec![(&i.prototipo, base)] } else { i.partes.iter().map(|p| (&p.prototipo, p.aparencia)).collect() };
            for (prot, ap) in partes {
                let Some(n) = prot.niveis.first() else { continue };
                if let Some(malha) = recorte(&n.malha, &[(0, n.malha.indices.len())]) {
                    let material = j.material(cfg, ap, b.collector, opaco);
                    objetos.push(Objeto { malha, posicao: posicao(&i.posicao), material, chave });
                }
            }
            continue;
        }
        let m = r.exibicao.get(&b.collector).map_or(&b.mesh, |m| &**m);
        let das_faces = match cena {
            Some(c) if c.aparencias_de_face().next().is_some() => c.aparencias_das_faces(&(0..b.face_owner.len()).map(|f| b.face_key(f)).collect::<Vec<_>>()),
            _ => vec![],
        };
        let das_copias = fenkra_solidos::copias::aparencias(doc, &b.face_owner, &b.face_role);
        let mut grupos: Vec<(usize, Vec<(usize, usize)>)> = vec![];
        for f in 0..m.face_ranges.len() {
            let dono = b.face_owner.get(f).copied();
            let ap = das_faces.get(f).copied().flatten().or_else(|| dono.and_then(|d| feat.get(&d).copied())).or_else(|| das_copias.get(f).copied().flatten()).unwrap_or(base);
            let material = j.material(cfg, ap, b.collector, opaco);
            let a = m.face_ranges[f] as usize;
            let z = m.face_ranges.get(f + 1).map_or(m.indices.len(), |x| *x as usize);
            match grupos.iter_mut().find(|g| g.0 == material) {
                Some(g) => g.1.push((a, z)),
                None => grupos.push((material, vec![(a, z)])),
            }
        }
        if m.face_ranges.is_empty() {
            grupos.push((j.material(cfg, base, b.collector, opaco), vec![(0, m.indices.len())]));
        }
        for (material, faixas) in grupos {
            if let Some(malha) = recorte(m, &faixas) {
                objetos.push(Objeto { malha, posicao: Affine3A::IDENTITY, material, chave });
            }
        }
    }
    let mut assinatura = 0xcbf29ce484222325u64;
    let mut somar = |t: String| t.bytes().for_each(|b| assinatura = (assinatura ^ b as u64).wrapping_mul(0x100000001b3));
    for o in &objetos {
        somar(format!("{:?}{:?}{}{}", o.posicao, o.malha.pos.iter().fold(Vec3::ZERO, |s, p| s + *p), o.malha.tris.len(), o.material));
    }
    somar(format!("{:?}", j.materiais.iter().map(|m| (m.cor, m.metal, m.rugosidade, m.transparencia, m.verniz, m.emissao)).collect::<Vec<_>>()));
    Modelo { objetos, materiais: j.materiais, assinatura }
}

/// Caixa envolvente do modelo.
pub fn caixa(m: &Modelo) -> (Vec3, Vec3) {
    Cena { objetos: m.objetos.clone(), ..Default::default() }.caixa().unwrap_or((Vec3::splat(-50.), Vec3::splat(50.)))
}

pub fn pose(c: &CameraVista) -> Pose {
    Pose { alvo: Vec3::from(c.target.to_array()), giro: c.yaw, inclinacao: c.pitch, distancia: c.dist }
}

/// Câmera do render para a vista `p`. O quadro é o maior retângulo da proporção escolhida dentro da
/// vista (de proporção `vista`): o que está dentro da moldura na tela é o que sai na imagem, e a
/// distância focal muda a perspectiva sem mudar o enquadramento.
pub fn camera(cfg: &ConfigRender, p: Pose, orto: bool, vista: f32) -> Camera {
    let aspecto = cfg.proporcao.valor(vista);
    let meia_vista = p.distancia * (FOV_VISTA / 2.).tan();
    let meia = meia_vista * (vista / aspecto).min(1.);
    let meio_sensor = if aspecto >= 1. { 18. / aspecto } else { 18. };
    let tangente = meio_sensor / cfg.focal.clamp(12., 600.);
    let distancia = meia / tangente;
    let olho = Pose { distancia, ..p }.olho();
    let mut c = Camera::olhando(olho, p.alvo, p.cima(), FOV_VISTA);
    c.meia_altura = tangente;
    if orto {
        c.orto = true;
        c.meia_altura = meia;
        // o raio ortográfico parte de fora da peça
        c.olho = p.alvo - c.frente * (p.distancia * 4.);
        return c;
    }
    if cfg.abertura > 0. {
        c.lente = cfg.focal / (2. * cfg.abertura);
        if let Some(f) = cfg.foco {
            c.foco = (Vec3::from(f) - olho).dot(c.frente).max(1.);
        }
    }
    if cfg.verticais {
        c = c.endireitar(p.alvo);
    }
    c
}

/// Direção (do centro para a luz) de uma luz do render, com `giro` o da câmera de partida.
pub fn direcao(l: &LuzRender, giro: f32) -> Vec3 {
    let (a, e) = (giro + l.azimute.to_radians(), l.elevacao.to_radians());
    Vec3::new(e.cos() * a.cos(), e.cos() * a.sin(), e.sin())
}

/// Converte a luz "por ângulos e intensidade no centro" na luz física, para uma peça de raio `raio`.
fn luz(l: &LuzRender, giro: f32, centro: Vec3, raio: f32) -> Luz {
    let dir = direcao(l, giro);
    let d = l.distancia.max(1.2) * raio;
    let pos = centro + dir * d;
    let cor = kelvin(l.temperatura);
    // irradiância no centro: com 1, um difuso branco de frente sai com 80% do branco
    let e = l.intensidade * 2.5;
    match l.tipo {
        TipoLuzRender::Sol => Luz::Sol { direcao: dir, meio_angulo: (l.tamanho * 0.3).clamp(0.005, 0.3), irradiancia: cor * e },
        TipoLuzRender::Ponto => Luz::Ponto { pos, intensidade: cor * e * d * d, raio: l.tamanho * raio * 0.5 },
        TipoLuzRender::Foco => Luz::Foco { pos, eixo: -dir, intensidade: cor * e * d * d, raio: l.tamanho * raio * 0.5, cos_dentro: (0.55 / l.distancia.max(1.2)).atan().cos(), cos_fora: (1.1 / l.distancia.max(1.2)).atan().cos() },
        TipoLuzRender::Area => {
            let a = (l.tamanho.max(0.05) * raio * 0.5).min(d * 0.95);
            let (mut u, _) = dir.any_orthonormal_pair();
            let lado = Vec3::Z.cross(dir);
            if lado.length() > 1e-3 {
                u = lado.normalize();
            }
            // u × v aponta para o centro
            let v = u.cross(dir);
            // irradiância exata de um quadrado de lado 2a visto de frente a uma distância d
            let x = a / d;
            let k = x / (1. + x * x).sqrt();
            let fator = 2. / std::f32::consts::PI * k * k.atan() * 2.;
            Luz::Area { centro: pos, u: u * a, v: v * a, radiancia: cor * e / (std::f32::consts::PI * fator.max(1e-4)) }
        }
    }
}

/// Panorama calculado de um estúdio de metal: fundo escuro com faixas claras, que viram os riscos de
/// reflexo do metal polido.
fn faixas(forca: f32) -> Ambiente {
    let (l, a) = (256usize, 128usize);
    let rgb = (0..l * a)
        .map(|i| {
            let (u, v) = ((i % l) as f32 / l as f32, (i / l) as f32 / a as f32);
            let base = 0.55 * (1. - v).powi(2) + 0.12;
            let faixa = [(0.08f32, 0.035f32, 3.2f32), (0.37, 0.07, 1.6), (0.71, 0.02, 4.0)].iter().map(|&(c, w, k)| if (u - c).abs() < w && v > 0.12 && v < 0.6 { k } else { 0. }).sum::<f32>();
            Vec3::splat((base + faixa) * forca)
        })
        .collect();
    Ambiente::imagem(l, a, rgb, 0.)
}

/// Ambiente e fundo de cada estúdio. A cena do documento vence: imagem panorâmica vira a luz de
/// ambiente e cor ou degradê viram o fundo.
fn ambiente(doc: &Document, cfg: &ConfigRender) -> (Ambiente, Fundo) {
    let f = doc.cena.as_ref().map_or(1., |c| c.ambiente.ambiente);
    let v = |x: f32| Vec3::splat(x * f);
    let (mut amb, mut fundo) = match cfg.estudio {
        Estudio::Produto => (Ambiente::Ceu { chao: v(0.30), horizonte: v(0.42), zenite: v(0.55) }, Fundo::Degrade([0.96, 0.965, 0.97], [0.80, 0.82, 0.85])),
        Estudio::JoiaMetal => (faixas(0.7 * f), Fundo::Degrade([0.30, 0.31, 0.33], [0.08, 0.085, 0.095])),
        Estudio::Oficina => (Ambiente::Ceu { chao: Vec3::new(0.14, 0.11, 0.08) * f, horizonte: Vec3::new(0.30, 0.27, 0.23) * f, zenite: Vec3::new(0.55, 0.50, 0.42) * f }, Fundo::Degrade([0.62, 0.59, 0.55], [0.36, 0.34, 0.32])),
        Estudio::DiaAoArLivre => (Ambiente::Ceu { chao: Vec3::new(0.22, 0.19, 0.15) * f, horizonte: Vec3::new(0.75, 0.82, 0.90) * f, zenite: Vec3::new(0.18, 0.36, 0.85) * f }, Fundo::Ambiente),
        Estudio::Contorno => (Ambiente::Ceu { chao: v(0.02), horizonte: v(0.05), zenite: v(0.09) }, Fundo::Degrade([0.11, 0.12, 0.14], [0.02, 0.022, 0.03])),
    };
    match doc.cena.as_ref().map(|c| &c.ambiente.fundo) {
        Some(FundoCena::Cor(c)) => {
            let c = c.map(|x| x as f32 / 255.);
            fundo = Fundo::Degrade(c, c);
        }
        Some(FundoCena::Degrade(baixo, cima)) => fundo = Fundo::Degrade(baixo.map(|x| x as f32 / 255.), cima.map(|x| x as f32 / 255.)),
        Some(FundoCena::Panoramica { caminho, rotacao_graus, exposicao }) => {
            if let Ok(im) = image::open(caminho.trim()) {
                let im = im.resize_exact(1024, 512, image::imageops::FilterType::Triangle).to_rgb8();
                let rgb = im.pixels().map(|p| linear(p.0) * *exposicao * f).collect();
                amb = Ambiente::imagem(1024, 512, rgb, rotacao_graus.to_radians());
                fundo = Fundo::Ambiente;
            }
        }
        _ => {}
    }
    if cfg.fundo_transparente {
        fundo = Fundo::Transparente;
    }
    (amb, fundo)
}

/// A cena completa. `giro_base` prende as luzes à vista de partida (no filme elas ficam paradas
/// enquanto a câmera anda).
pub fn cena(doc: &Document, m: &Modelo, cfg: &ConfigRender, camera: Camera, giro_base: f32) -> Cena {
    let (lo, hi) = caixa(m);
    let (centro, raio) = ((lo + hi) / 2., ((hi - lo).length() / 2.).max(1.));
    let (amb, fundo) = ambiente(doc, cfg);
    let z = lo.z - raio * 2e-4;
    let piso = match cfg.chao {
        Chao::Nenhum => Piso::Nenhum,
        Chao::Sombra => Piso::Sombra { z },
        Chao::Piso => Piso::Liso { z, cor: Vec3::splat(if cfg.estudio == Estudio::Contorno || cfg.estudio == Estudio::JoiaMetal { 0.03 } else { 0.55 }), rugosidade: 0.18 },
    };
    Cena { objetos: m.objetos.clone(), materiais: m.materiais.clone(), luzes: cfg.luzes.iter().filter(|l| l.ligada).map(|l| luz(l, giro_base, centro, raio)).collect(), ambiente: Arc::new(amb), piso, fundo, camera }
}

pub fn revelacao(cfg: &ConfigRender) -> Revelacao {
    let tom = match cfg.tom {
        TomCfg::Filme => Tom::Filme,
        TomCfg::Suave => Tom::Suave,
        TomCfg::Linear => Tom::Linear,
    };
    Revelacao { exposicao: cfg.exposicao, branco: cfg.branco, tom, reducao_ruido: cfg.reducao_ruido }
}

/// Tamanho da imagem: o lado maior pedido, na proporção escolhida (lados pares, por causa do vídeo).
pub fn tamanho(cfg: &ConfigRender, lado: u32, vista: f32) -> (u32, u32) {
    let a = cfg.proporcao.valor(vista).clamp(0.2, 5.);
    let lado = lado.clamp(64, 7680);
    let par = |v: f32| ((v / 2.).round() as u32 * 2).max(2);
    if a >= 1. { (lado, par(lado as f32 / a)) } else { (par(lado as f32 * a), lado) }
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::render_cfg::Proporcao;

    /// A focal muda a perspectiva sem mudar o enquadramento: no plano do alvo, a meia altura do
    /// quadro é a mesma da vista (300 × tan 0,3 = 92,8 mm). Em 1:1 numa vista 16:9 também, porque o
    /// quadrado ocupa a altura toda; em 16:9 numa vista quadrada, cai para 9/16.
    #[test]
    fn a_focal_nao_muda_o_enquadramento() {
        let p = Pose { alvo: Vec3::ZERO, giro: 0., inclinacao: 0., distancia: 300. };
        let meia = 300. * 0.3f32.tan();
        for (focal, prop, vista, k) in [(35., Proporcao::Vista, 1.6, 1.), (200., Proporcao::Quadrado, 1.6, 1.), (70., Proporcao::Largo, 1.0, 9. / 16.)] {
            let cfg = ConfigRender { focal, proporcao: prop, ..Default::default() };
            let c = camera(&cfg, p, false, vista);
            assert!((c.meia_altura * (c.olho - p.alvo).length() - meia * k).abs() < 0.05, "{focal}");
        }
        assert_eq!(tamanho(&ConfigRender { proporcao: Proporcao::Vertical, ..Default::default() }, 1920, 1.6), (1080, 1920));
    }

    /// Painel, sol e lâmpada com a mesma intensidade dão a mesma irradiância no centro (2,5 × lum. 1).
    #[test]
    fn luzes_de_tipos_diferentes_iluminam_igual_o_centro() {
        for tipo in [TipoLuzRender::Area, TipoLuzRender::Sol, TipoLuzRender::Ponto] {
            let l = LuzRender { tipo, azimute: 0., elevacao: 90., intensidade: 1., tamanho: 0.6, temperatura: 6500., ..Default::default() };
            let c = Cena { luzes: vec![luz(&l, 0., Vec3::ZERO, 10.)], ..Default::default() };
            let e = fenkra_render::tracador::Preparada::nova(c).irradiancia(Vec3::ZERO, Vec3::Z, 4000);
            assert!((e - 2.5).abs() < 0.1, "{tipo:?}: {e}");
        }
    }
}
