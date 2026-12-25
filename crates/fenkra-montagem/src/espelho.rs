// SPDX-License-Identifier: LGPL-2.1-or-later
//! Espelhar componente (B615).
//!
//! Uma peça não vira a própria imagem no espelho só com giro e avanço: a reflexão troca a mão
//! direita pela esquerda, e nenhuma posição de componente faz isso. São dois casos:
//!
//! - **Mesmo arquivo.** Se a peça tem um plano de simetria, refletir a peça nela mesma não muda nada.
//!   Então a reflexão no plano escolhido, precedida dessa, volta a ser um giro com avanço, e a cópia
//!   usa o mesmo arquivo. Numa peça sem simetria a posição ainda existe, mas a forma não é a imagem.
//! - **Peça oposta.** Um arquivo novo guarda o corpo da original por link e o reflete no plano YZ dele.
//!   Editar a original muda a oposta na atualização dos links, e ela conta à parte na lista de peças.
//!
//! A cópia é um componente fixo que segue a original: a posição dela sai do plano e da posição da
//! original a cada solução, como as cópias de uma repetição.

use crate::load::{full_path, PartCache};
use crate::*;
use fenkra_core::{BodyXf, Document, FeatureKind, LinkedBody, LinkedGeo, MoveBody, OriginPlane, PlaneRef};
use fenkra_kernel::{Shape, Xform};
use std::path::{Path, PathBuf};

/// Propriedade da peça oposta que diz de qual arquivo ela saiu.
const OPOSTA_DE: &str = "oposta_de";

/// Cópia espelhada de um componente.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Espelhado {
    pub id: Id,
    pub nome: String,
    pub fonte: Id,
    pub copia: Id,
    /// face, plano da montagem ou plano da origem que serve de espelho
    pub plano: MateRef,
    /// eixo da peça (0 X, 1 Y, 2 Z) em que ela é refletida antes do espelho, e um ponto desse plano
    pub eixo: u8,
    #[serde(default)]
    pub centro: V3,
    /// a cópia usa a peça oposta, e não o arquivo da original
    #[serde(default)]
    pub oposta: bool,
}

/// Reflete um ponto no plano que passa por `o` com normal unitária `n`.
pub fn refletir(p: V3, o: V3, n: V3) -> V3 {
    let k = 2. * dot(sub(p, o), n);
    [0, 1, 2].map(|i| p[i] - n[i] * k)
}

/// Posição da cópia: a reflexão no plano, depois da posição da original, depois da reflexão da peça
/// nela mesma. Duas reflexões dão um giro, então o resultado é uma posição de verdade.
pub fn lugar_espelhado(original: &Placement, (o, n): (V3, V3), eixo: u8, centro: V3) -> Placement {
    let e = eixo.min(2) as usize;
    let rot = [0, 1, 2].map(|i| {
        let mut d = [0.; 3];
        d[i] = if i == e { -1. } else { 1. };
        refletir(original.dir(d), [0.; 3], n)
    });
    let mut origem = [0.; 3];
    origem[e] = 2. * centro[e];
    Placement { origin: refletir(original.point(origem), o, n), rot }
}

/// Eixos da peça em ordem de alinhamento com a normal do espelho: refletir por eles é o que menos
/// vira a cópia de ponta-cabeça.
fn eixos_em_ordem(original: &Placement, n: V3) -> [u8; 3] {
    let mut v = [0u8, 1, 2];
    let peso = |i: u8| dot(original.rot[i as usize], n).abs();
    v.sort_by(|a, b| peso(*b).total_cmp(&peso(*a)));
    v
}

/// Plano de simetria da peça perpendicular a X, Y ou Z dela. Todo plano de simetria passa pelo centro
/// de massa, então só há três candidatos; cada um é conferido refletindo a peça e medindo o volume
/// comum às duas. Simetria num plano inclinado não é procurada.
pub fn simetria(forma: &Shape, original: &Placement, n: V3) -> Option<(u8, V3)> {
    let m = forma.mass();
    if m.volume <= 0. {
        return None;
    }
    eixos_em_ordem(original, n).into_iter().find_map(|e| {
        let mut d = [0.; 3];
        d[e as usize] = 1.;
        let imagem = forma.transformed(Xform::Mirror(m.center, d)).ok()?;
        let comum = forma.comum_medida(&imagem).ok()?.mass().volume;
        ((comum - m.volume).abs() < 1e-5 * m.volume).then_some((e, m.center))
    })
}

/// O que a cópia de um componente pode ser.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sugestao {
    pub eixo: u8,
    pub centro: V3,
    /// a peça tem plano de simetria: o mesmo arquivo dá a imagem exata
    pub simetrica: bool,
}

/// Olha a peça do componente e diz se o mesmo arquivo serve. Sem simetria, devolve o eixo mais
/// alinhado com o espelho e o centro de massa, que põem a cópia no lugar da imagem.
pub fn sugerir(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, fonte: Id, n: V3) -> Result<Sugestao, String> {
    let no = a.node(fonte).ok_or("componente não encontrado")?;
    let NodeKind::Part { path } = &no.kind else { return Err("escolha uma peça: para espelhar um subconjunto, abra-o e espelhe as peças dele".into()) };
    let pl = no.placement;
    let lp = cache.get(&full_path(dir, path), true)?;
    let forma = lp.shape.as_ref().ok_or("a peça não tem corpo sólido para espelhar")?;
    Ok(match simetria(forma, &pl, n) {
        Some((eixo, centro)) => Sugestao { eixo, centro, simetrica: true },
        None => Sugestao { eixo: eixos_em_ordem(&pl, n)[0], centro: forma.mass().center, simetrica: false },
    })
}

/// Cria ao lado de `original` a peça oposta, ligada a ela, ou devolve a que já existe. Os corpos da
/// original passam a ser publicados: é por aí que o link os lê.
pub fn peca_oposta(original: &Path, cache: &mut PartCache) -> Result<PathBuf, String> {
    let lp = cache.get(original, false)?;
    let com_corpo: Vec<Id> = lp.result.bodies.iter().map(|b| b.collector).collect();
    let mut doc = lp.doc.clone();
    let corpos: Vec<fenkra_core::BodyCollector> = doc.collectors.iter().filter(|c| com_corpo.contains(&c.id)).cloned().collect();
    if corpos.is_empty() {
        return Err("a peça não tem corpo sólido para espelhar".into());
    }
    let arquivo = original.file_name().map(|n| n.to_string_lossy().to_string()).ok_or("a peça não tem nome de arquivo")?;
    let base = original.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    // a mesma original dá sempre a mesma oposta: dois suportes espelhados são duas unidades de uma peça
    let mut destino = None;
    for k in 1..1000 {
        let nome = if k == 1 { format!("{base}_oposta.fkp") } else { format!("{base}_oposta{k}.fkp") };
        let p = original.with_file_name(nome);
        match cache.documento(&p) {
            Ok(d) if d.props.custom.iter().any(|(c, v)| c == OPOSTA_DE && *v == arquivo) => return Ok(p),
            Ok(_) => {}
            Err(_) if !p.exists() => {
                destino = Some(p);
                break;
            }
            Err(_) => {}
        }
    }
    let destino = destino.ok_or("não há nome livre para a peça oposta nesta pasta")?;
    if corpos.iter().any(|c| !c.published) {
        doc.collectors.iter_mut().filter(|c| com_corpo.contains(&c.id)).for_each(|c| c.published = true);
        crate::links::gravar(original, &doc, cache)?;
    }

    let publicadas = fenkra_solidos::publications(&doc);
    let mut d = Document::new(&format!("{} (oposta)", doc.name));
    d.props.material = doc.props.material.clone();
    d.props.part_type = doc.props.part_type.clone();
    d.props.description = if doc.props.description.is_empty() { String::new() } else { format!("{} (oposta)", doc.props.description) };
    d.props.custom.push((OPOSTA_DE.into(), arquivo.clone()));
    for (k, c) in corpos.iter().enumerate() {
        let geo = publicadas.iter().find(|(n, g)| *n == c.name && matches!(g, LinkedGeo::Surface(_))).map(|(_, g)| g.clone()).ok_or("o corpo da peça não pôde ser publicado")?;
        let alvo = if k == 0 { d.active_collector } else { d.add_collector(&c.name) };
        d.active_collector = alvo;
        if let Some(n) = d.collectors.iter_mut().find(|x| x.id == alvo) {
            n.name = c.name.clone();
            n.color = c.color;
            n.material = c.material.clone();
        }
        let geo = d.add_link(&doc.name, &arquivo, &c.name, geo);
        d.add_feature(FeatureKind::LinkedBody(LinkedBody { geo }));
        d.add_feature(FeatureKind::MoveBody(MoveBody { xf: BodyXf::Symmetry { plane: PlaneRef::Origin(OriginPlane::YZ) } }));
    }
    // peça que ainda não tem arquivo: a oposta também espera o Salvar da montagem
    if cache.e_pendente(original) {
        cache.definir_pendente(&destino, d);
    } else {
        std::fs::write(&destino, d.to_json()).map_err(|e| format!("{}: {e}", destino.display()))?;
        cache.forget(&destino);
    }
    Ok(destino)
}

/// Caminho do nó para um arquivo da mesma pasta que o do nó `path`.
pub fn caminho_ao_lado(path: &str, arquivo: &Path) -> String {
    let nome = arquivo.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    match path.rfind(['/', '\\']) {
        Some(i) => format!("{}{nome}", &path[..=i]),
        None => nome,
    }
}

impl Assembly {
    /// Ponto e normal, no mundo, do plano de um espelho. `None`: a peça dele sumiu ou não é plano.
    pub fn plano_do_espelho(&self, r: &MateRef) -> Option<(V3, V3)> {
        let pl = self.lugar(r.comp)?;
        match r.geom {
            Geom::Plane { p, n } => Some((pl.point(p), unit(pl.dir(n)))),
            _ => None,
        }
    }

    /// Grava o espelho novo ou os dados mudados do existente e põe a cópia no lugar. `arquivo` é o da
    /// peça oposta; sem ele a cópia usa o arquivo da original.
    pub fn gravar_espelho(&mut self, rascunho: &Espelhado, arquivo: Option<String>) -> Result<Id, String> {
        let fonte = self.node(rascunho.fonte).cloned().ok_or("escolha a peça que vai ser espelhada")?;
        if !matches!(fonte.kind, NodeKind::Part { .. }) {
            return Err("escolha uma peça: para espelhar um subconjunto, abra-o e espelhe as peças dele".into());
        }
        if self.plano_do_espelho(&rascunho.plano).is_none() {
            return Err("escolha uma face plana ou um plano para servir de espelho".into());
        }
        let kind = arquivo.map_or(fonte.kind.clone(), |path| NodeKind::Part { path });
        let mut e = Espelhado { oposta: kind != fonte.kind, ..rascunho.clone() };
        if e.oposta {
            // a peça oposta já é a original refletida no plano YZ dela
            (e.eixo, e.centro) = (0, [0.; 3]);
        }
        if let Some(i) = self.espelhados.iter().position(|x| x.id == e.id) {
            let copia = self.espelhados[i].copia;
            if e.plano.comp == copia {
                return Err("o plano do espelho não pode ser da própria cópia".into());
            }
            if let Some(n) = self.node_mut(copia) {
                n.kind = kind;
            }
            e.copia = copia;
            e.nome = self.espelhados[i].nome.clone();
            self.espelhados[i] = e;
            let id = self.espelhados[i].id;
            self.update_espelhos();
            return Ok(id);
        }
        let nome = if e.oposta { format!("{} (oposta)", fonte.name) } else { fonte.name.clone() };
        let nome = self.unique_pub(&nome);
        e.copia = self.alloc();
        self.nodes.push(Node { id: e.copia, name: nome, number: 0, fixed: true, kind, doc_uid: String::new(), ..fonte });
        e.id = self.alloc();
        e.nome = self.unique_pub("Espelho");
        let id = e.id;
        self.espelhados.push(e);
        self.update_espelhos();
        Ok(id)
    }

    /// Leva cada cópia espelhada à imagem da posição atual da original.
    pub fn update_espelhos(&mut self) {
        for k in 0..self.espelhados.len() {
            let e = self.espelhados[k].clone();
            let (Some(plano), Some(fonte)) = (self.plano_do_espelho(&e.plano), self.node(e.fonte).cloned()) else { continue };
            let lugar = lugar_espelhado(&fonte.placement, plano, e.eixo, e.centro);
            if let Some(n) = self.node_mut(e.copia) {
                n.placement = lugar;
                n.fixed = true;
                if !e.oposta {
                    n.kind = fonte.kind.clone();
                }
            }
            if !e.oposta && self.config_de(e.copia) != self.config_de(e.fonte) {
                let c = self.config_de(e.fonte).to_string();
                self.definir_config(e.copia, &c);
            }
        }
    }

    /// O plano do espelho passa a ser fixo na montagem, onde está agora.
    fn congelar_plano(e: &mut Espelhado, pl: &Placement) {
        if let Geom::Plane { p, n } = e.plano.geom {
            e.plano = MateRef { comp: ORIGEM, geom: Geom::Plane { p: pl.point(p), n: pl.dir(n) }, pick: None, viva: None };
        }
    }

    /// Apagar o espelho ou a original apaga a cópia; apagar a cópia apaga o espelho. O plano não some
    /// com a peça que o tinha: fica onde está.
    pub(crate) fn apagar_no_espelho(&mut self, id: Id) {
        if let Some(pl) = self.node(id).map(|n| n.placement) {
            self.espelhados.iter_mut().filter(|e| e.plano.comp == id).for_each(|e| Self::congelar_plano(e, &pl));
        }
        let vao: Vec<Id> = self.espelhados.iter().filter(|e| e.id == id || e.fonte == id).map(|e| e.copia).collect();
        self.espelhados.retain(|e| e.id != id && e.fonte != id && e.copia != id);
        for c in vao {
            self.delete(c);
        }
    }

    /// Antes de tirar peças para um subconjunto: o espelho cujo plano ficaria do outro lado passa a
    /// ter um plano fixo.
    pub(crate) fn separar_espelhos(&mut self, dentro: &std::collections::HashSet<Id>) {
        for k in 0..self.espelhados.len() {
            let (comp, vai) = (self.espelhados[k].plano.comp, dentro.contains(&self.espelhados[k].fonte));
            if comp == ORIGEM {
                // a geometria da montagem não vai com as peças: o plano fica como está agora
                if vai {
                    self.espelhados[k].plano.viva = None;
                }
            } else if dentro.contains(&comp) != vai {
                if let Some(pl) = self.lugar(comp) {
                    Self::congelar_plano(&mut self.espelhados[k], &pl);
                }
            }
        }
    }
}

/// Relê os planos dos espelhos nas peças de agora e refaz as cópias.
pub fn sincronizar(a: &mut Assembly, cache: &mut PartCache, dir: Option<&Path>) {
    if a.espelhados.is_empty() {
        return;
    }
    let mut leitor = crate::releitura::Leitor::novo(a, cache, dir);
    for e in &mut a.espelhados {
        leitor.reler(&mut e.plano);
    }
    a.update_espelhos();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::{atualizar, Gatilho};
    use fenkra_core::{sketch::Curve, BoolOp, Extent, Extrude, Sketch, SketchData};

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("fenkra_espelho_{nome}"));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Prisma de altura `h` sobre o polígono dado, no plano XY.
    fn prisma(pts: &[[f64; 2]], h: f64) -> Document {
        let mut d = Document::new("Suporte");
        let mut n = 7_900_000u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut s = SketchData::default();
        let ids: Vec<Id> = pts.iter().map(|p| s.add_point(&mut al, p[0], p[1])).collect();
        for i in 0..ids.len() {
            s.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % ids.len()] }, false);
        }
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(h.to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        d
    }

    /// L de 40 × 30 com abas de 10: área 40·10 + 10·20 = 600. Sem simetria em X nem em Y; em Z tem.
    fn suporte(l: f64) -> Document {
        prisma(&[[0., 0.], [l, 0.], [l, 10.], [10., 10.], [10., 30.], [0., 30.]], 5.)
    }

    fn com_peca(dir: &Path, d: &Document, em: V3) -> (Assembly, Id) {
        std::fs::write(dir.join("suporte.fkp"), d.to_json()).unwrap();
        let mut a = Assembly::new("t");
        let s = a.add_component("Suporte", NodeKind::Part { path: "suporte.fkp".into() }, Placement { origin: em, ..Default::default() }, None);
        (a, s)
    }

    fn rascunho(fonte: Id, s: Sugestao) -> Espelhado {
        let plano = MateRef { comp: ORIGEM, geom: Geom::Plane { p: [0.; 3], n: [1., 0., 0.] }, pick: None, viva: None };
        Espelhado { id: Id(0), nome: String::new(), fonte, copia: Id(0), plano, eixo: s.eixo, centro: s.centro, oposta: false }
    }

    fn caixa(a: &Assembly, id: Id, dir: &Path, cache: &mut PartCache) -> (V3, V3, f64) {
        let s = crate::view::placed_shape(a, id, Some(dir), cache).unwrap();
        let (lo, hi) = s.bbox().unwrap();
        (lo, hi, s.mass().volume)
    }

    fn perto(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
    }

    /// A posição devolvida é um giro (determinante 1) e, com a peça refletida em X, cada ponto cai na
    /// imagem: o ponto local (1, 2, 3) vira (−1, 2, 3) na oposta.
    #[test]
    fn posicao_espelhada_e_um_giro_e_leva_cada_ponto_a_imagem() {
        let t = Placement { origin: [7., -2., 4.], ..Default::default() }.moved([0.; 3], [0.3, 0.7, -0.2], [0.; 3]);
        let (o, n) = ([5., 1., 0.], unit([1., 2., 0.5]));
        let c = lugar_espelhado(&t, (o, n), 0, [0.; 3]);
        assert!((dot(cross(c.rot[0], c.rot[1]), c.rot[2]) - 1.).abs() < 1e-12);
        assert!(norm(sub(c.point([-1., 2., 3.]), refletir(t.point([1., 2., 3.]), o, n))) < 1e-9);
        // com a reflexão em Z num plano que passa por z = 4: (1, 2, 3) vira (1, 2, 5)
        let c = lugar_espelhado(&t, (o, n), 2, [0., 0., 4.]);
        assert!(norm(sub(c.point([1., 2., 5.]), refletir(t.point([1., 2., 3.]), o, n))) < 1e-9);
    }

    /// O L é simétrico em Z (altura constante): o mesmo arquivo serve. Em x = 50 a 90 a imagem no plano
    /// x = 0 fica em −90 a −50, com o mesmo volume, 600 · 5 = 3000.
    #[test]
    fn peca_com_simetria_usa_o_mesmo_arquivo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = pasta("mesmo");
        let (mut a, s) = com_peca(&dir, &suporte(40.), [50., 0., 0.]);
        let mut cache = PartCache::default();
        let sug = sugerir(&a, Some(&dir), &mut cache, s, [1., 0., 0.]).unwrap();
        assert!(sug.simetrica && sug.eixo == 2, "{sug:?}");
        let id = a.gravar_espelho(&rascunho(s, sug), None).unwrap();
        let c = a.espelhados.iter().find(|e| e.id == id).unwrap().copia;
        assert_eq!(a.node(c).unwrap().kind, a.node(s).unwrap().kind);
        let (lo, hi, v) = caixa(&a, c, &dir, &mut cache);
        assert!(perto(lo, [-90., 0., 0.]) && perto(hi, [-50., 30., 5.]), "{lo:?} {hi:?}");
        assert!((v - 3000.).abs() < 1e-3);
        // a original anda 10 e a cópia vai junto, do outro lado
        a.node_mut(s).unwrap().placement.origin = [60., 0., 0.];
        assert!(solve::solve(&mut a).converged);
        assert!(perto(caixa(&a, c, &dir, &mut cache).0, [-100., 0., 0.]));
        // salvar e abrir guarda o espelho; apagar a original leva a cópia
        let mut b = Assembly::from_json(&a.to_json()).unwrap();
        assert_eq!(b.espelhados, a.espelhados);
        b.delete(s);
        assert!(b.nodes.is_empty() && b.espelhados.is_empty());
    }

    /// Editar o suporte esquerdo atualiza o direito. Um degrau em Z tira a última simetria: o L de
    /// altura 5 (3000 mm³) ganha um bloco 10 × 10 × 5 no canto (500 mm³). Com l = 60 o L passa a
    /// 60·10 + 200 = 800, ou 4000 + 500 = 4500 mm³, e a imagem vai de −110 a −50.
    #[test]
    fn editar_a_original_atualiza_a_peca_oposta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let com_degrau = |l: f64| {
            let mut d = suporte(l);
            let mut n = 7_950_000u64;
            let mut al = || {
                n += 1;
                Id(n)
            };
            let mut s = SketchData::default();
            s.add_rect(&mut al, [0., 0.], [10., 10.], false);
            let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
            d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("10".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
            d
        };
        let dir = pasta("oposta");
        let (mut a, s) = com_peca(&dir, &com_degrau(40.), [50., 0., 0.]);
        let mut cache = PartCache::default();
        let sug = sugerir(&a, Some(&dir), &mut cache, s, [1., 0., 0.]).unwrap();
        assert!(!sug.simetrica);
        let arq = peca_oposta(&dir.join("suporte.fkp"), &mut cache).unwrap();
        assert_eq!(arq, dir.join("suporte_oposta.fkp"));
        let id = a.gravar_espelho(&rascunho(s, sug), Some(caminho_ao_lado("suporte.fkp", &arq))).unwrap();
        let c = a.espelhados.iter().find(|e| e.id == id).unwrap().copia;
        let (lo, hi, v) = caixa(&a, c, &dir, &mut cache);
        assert!(perto(lo, [-90., 0., 0.]) && perto(hi, [-50., 30., 10.]), "{lo:?} {hi:?}");
        assert!((v - 3500.).abs() < 1e-3, "{v}");
        // a mesma original dá a mesma oposta
        assert_eq!(peca_oposta(&dir.join("suporte.fkp"), &mut cache).unwrap(), arq);

        let mut editada = com_degrau(60.);
        editada.collectors.iter_mut().for_each(|c| c.published = true);
        std::fs::write(dir.join("suporte.fkp"), editada.to_json()).unwrap();
        cache.forget(&dir.join("suporte.fkp"));
        let rel = atualizar(&a, Some(&dir), &mut cache, Gatilho::Manual);
        assert_eq!((rel.atualizados, rel.pendurados), (1, 0), "{rel:?}");
        let (lo, hi, v) = caixa(&a, c, &dir, &mut cache);
        assert!(perto(lo, [-110., 0., 0.]) && perto(hi, [-50., 30., 10.]), "{lo:?} {hi:?}");
        assert!((v - 4500.).abs() < 1e-3, "{v}");
    }

    #[test]
    fn plano_da_peca_apagada_fica_onde_estava_e_o_erro_diz_o_que_falta() {
        let mut a = Assembly::new("t");
        let guia = a.add_component("Guia", NodeKind::Part { path: "g".into() }, Placement { origin: [10., 0., 0.], ..Default::default() }, None);
        let s = a.add_component("S", NodeKind::Part { path: "s".into() }, Placement { origin: [15., 0., 0.], ..Default::default() }, None);
        let mut r = rascunho(s, Sugestao { eixo: 0, centro: [0.; 3], simetrica: true });
        r.plano.comp = guia;
        a.gravar_espelho(&r, None).unwrap();
        let c = a.espelhados[0].copia;
        // espelho em x = 10: a origem em 15 vai para 5
        assert_eq!(a.node(c).unwrap().placement.origin, [5., 0., 0.]);
        a.delete(guia);
        a.node_mut(s).unwrap().placement.origin = [17., 0., 0.];
        a.update_espelhos();
        assert_eq!(a.node(c).unwrap().placement.origin, [3., 0., 0.]);
        r.plano.geom = Geom::Point([0.; 3]);
        r.plano.comp = ORIGEM;
        assert!(a.gravar_espelho(&r, None).unwrap_err().contains("plana"));
        // apagar o espelho leva a cópia e deixa a original
        let id = a.espelhados[0].id;
        a.delete(id);
        assert!(a.node(c).is_none() && a.node(s).is_some());
    }
}
