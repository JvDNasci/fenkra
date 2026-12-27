// SPDX-License-Identifier: LGPL-2.1-or-later
//! Do documento ao arquivo de árvore. O formato cobre os comandos comuns de quem migra entre programas;
//! o resto entra em [`Fora`], junto com o que dependia dele, e vai escrito no próprio arquivo: um
//! leitor nunca confunde uma árvore incompleta com uma inteira.

use super::*;
use fenkra_core::sketch::{Constraint, Curve, Kind};
use fenkra_core::{CondicaoPonta, Fixacao, Ligacao, PontaLoft, SweepMode, TipoLigacao, AxisRef, BeadMode, BeadPattern, BeadShape, BoolOp, CornerMode, CurveRef, Document, EdgeMode, EdgeProp, EdgeSel, Extent, ExtrudeEnds, Feature, FeatureKind, GussetPos, GussetProfile, GussetRepeat, GussetSide, HoleKind, Id, MarginMode, OriginAxis, OriginPlane, Parameter, PatternKind, PlaneRef, PlateSide, PointRef, PrimKind, RefKind, SectionKind, Sketch, SketchData, Unit};
use std::collections::HashSet;

/// Vazio no documento é "0" no arquivo, onde as expressões não podem ser vazias.
fn com_zero(s: &str) -> String {
    if s.trim().is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

/// Opcional que o documento guarda como texto vazio fica ausente no arquivo.
fn preenchido(s: &Option<String>) -> Option<String> {
    s.as_ref().filter(|t| !t.trim().is_empty()).cloned()
}

fn forma_alivio(k: u8) -> FormaAlivio {
    match k {
        1 => FormaAlivio::Redondo,
        2 => FormaAlivio::Rasgo,
        _ => FormaAlivio::Retangular,
    }
}

/// Nome da seção no formato da árvore (`tubo_quadrado`, `perfil_i`...), para quem escolhe o perfil
/// pelo catálogo e monta o comando `membro`.
pub fn nome_da_secao(k: SectionKind) -> String {
    serde_json::to_value(secao(k)).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn secao(k: SectionKind) -> Secao {
    match k {
        SectionKind::TuboQuadrado => Secao::TuboQuadrado,
        SectionKind::TuboRetangular => Secao::TuboRetangular,
        SectionKind::TuboRedondo => Secao::TuboRedondo,
        SectionKind::PerfilI => Secao::PerfilI,
        SectionKind::PerfilU => Secao::PerfilU,
        SectionKind::Cantoneira => Secao::Cantoneira,
        SectionKind::BarraChata => Secao::BarraChata,
        SectionKind::BarraRedonda => Secao::BarraRedonda,
        SectionKind::BarraQuadrada => Secao::BarraQuadrada,
        SectionKind::PerfilT => Secao::PerfilT,
        SectionKind::PerfilUe => Secao::PerfilUe,
        SectionKind::PerfilZe => Secao::PerfilZe,
        SectionKind::PerfilRanhurado => Secao::PerfilRanhurado,
    }
}

/// Parâmetros efetivos da chapa: o estilo resolve antes, e o arquivo leva só os valores.
fn chapa(doc: &Document) -> Option<Chapa> {
    let s = doc.sheet.as_ref()?.efetivo(&doc.sheet_styles);
    Some(Chapa {
        espessura: com_zero(&s.thickness),
        raio: com_zero(&s.radius),
        fator_k: com_zero(&s.k),
        planificada: s.flat,
        material: s.material.clone(),
        metodo: match s.method {
            1 => MetodoDobra::Deducao,
            2 => MetodoDobra::Tolerancia,
            _ => MetodoDobra::FatorK,
        },
        compensacao: s.allowance.clone(),
        alivio: s.relief.clone(),
        alivio_forma: forma_alivio(s.relief_kind),
        canto: s.corner.clone(),
    })
}

/// O que não coube no arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fora {
    pub nome: String,
    pub motivo: String,
}

impl Fora {
    pub fn texto(&self) -> String {
        format!("{}: {}", self.nome, self.motivo)
    }
}

/// Peça traduzida e o que ficou de fora.
#[derive(Clone, Debug, PartialEq)]
pub struct Exportado {
    pub peca: Peca,
    pub fora: Vec<Fora>,
}

impl Exportado {
    /// Arquivo com só esta peça, pronto para gravar.
    pub fn arquivo(self) -> Arquivo {
        let fora = self.fora.iter().map(Fora::texto).collect();
        Arquivo { formato: NOME_FORMATO.into(), format_version: fenkra_core::formato::Tipo::Arvore.versao_atual(), gerador: gerador(), unidades: "mm".into(), pecas: vec![self.peca], montagem: None, fora }
    }
}

pub(super) fn gerador() -> String {
    format!("Fenkra {}", env!("CARGO_PKG_VERSION"))
}

pub(super) fn id(i: Id) -> String {
    format!("e{}", i.0)
}

type Traducao<T> = Result<T, String>;

/// Tradutor de uma peça: sabe o que já entrou, para recusar quem aponta para o que ficou de fora.
struct Tradutor {
    entrou: HashSet<Id>,
}

impl Tradutor {
    fn exige(&self, i: Id) -> Traducao<String> {
        if self.entrou.contains(&i) {
            Ok(id(i))
        } else {
            Err(format!("depende do elemento {} que ficou de fora", id(i)))
        }
    }

    fn plano(&self, p: &PlaneRef) -> Traducao<Plano> {
        Ok(match p {
            PlaneRef::Origin(OriginPlane::XY) => Plano::Origem(PlanoOrigem::XY),
            PlaneRef::Origin(OriginPlane::XZ) => Plano::Origem(PlanoOrigem::XZ),
            PlaneRef::Origin(OriginPlane::YZ) => Plano::Origem(PlanoOrigem::YZ),
            PlaneRef::Datum(i) => Plano::Referencia { referencia: self.exige(*i)? },
        })
    }

    fn eixo(&self, a: &AxisRef) -> Traducao<Eixo> {
        Ok(match a {
            AxisRef::Origin(OriginAxis::X) => Eixo::Origem(EixoOrigem::X),
            AxisRef::Origin(OriginAxis::Y) => Eixo::Origem(EixoOrigem::Y),
            AxisRef::Origin(OriginAxis::Z) => Eixo::Origem(EixoOrigem::Z),
            AxisRef::SketchLine { sketch, entity } => Eixo::Curva { esboco: self.exige(*sketch)?, curva: id(*entity) },
            AxisRef::Ref(i) => Eixo::Referencia { referencia: self.exige(*i)? },
            AxisRef::Fixed { origin, dir } => Eixo::Fixo { origem: *origin, direcao: *dir },
            AxisRef::Face { point, .. } => Eixo::Face { face: *point },
            AxisRef::Edge { mid, .. } => Eixo::Aresta { aresta: *mid },
            AxisRef::Planes { a, b } => Eixo::Planos { planos: Box::new([self.plano(a)?, self.plano(b)?]) },
        })
    }

    fn ponto(&self, p: &PointRef) -> Traducao<Ponto> {
        Ok(match p {
            PointRef::Origin => Ponto::Coordenadas([0.; 3]),
            PointRef::Fixed(c) => Ponto::Coordenadas(*c),
            PointRef::Ref(i) => Ponto::Referencia { referencia: self.exige(*i)? },
            PointRef::SketchPoint { sketch, point } => Ponto::DeEsboco { esboco: self.exige(*sketch)?, ponto: id(*point) },
            PointRef::CurveVertex { .. } | PointRef::Vertex { .. } | PointRef::Center { .. } | PointRef::OnFace { .. } => return Err("ponto tirado de curva ou aresta: o formato guarda só coordenadas e pontos de esboço".into()),
        })
    }

    fn termino(&self, e: &Extent) -> Traducao<Termino> {
        Ok(match e {
            Extent::Blind(d) => Termino::Cego { distancia: d.clone() },
            Extent::Symmetric(d) => Termino::Simetrico { distancia: d.clone() },
            Extent::TwoSides(a, b) => Termino::DoisLados { a: a.clone(), b: b.clone() },
            Extent::ThroughAll => Termino::Atravessar,
            Extent::UpTo(p) => Termino::AtePlano { plano: self.plano(p)? },
            Extent::UpToNext => Termino::AteProxima,
            Extent::UpToLast => Termino::AteUltima,
            Extent::UpToSurface(_) => return Err("término até superfície não existe na versão 1".into()),
        })
    }

    fn definicao(&self, k: &RefKind) -> Traducao<Definicao> {
        Ok(match k {
            RefKind::OffsetPlane { base, offset } => Definicao::PlanoDeslocado { base: self.plano(base)?, deslocamento: offset.clone() },
            RefKind::FacePlane { origin, x, normal, key: Some(_), .. } => Definicao::PlanoDeFace { origem: *origin, x: *x, normal: *normal },
            RefKind::FacePlane { origin, x, normal, .. } => Definicao::PlanoFixo { origem: *origin, x: *x, normal: *normal },
            RefKind::AnglePlane { base, axis, angle } => Definicao::PlanoAngulo { base: self.plano(base)?, eixo: self.eixo(axis)?, angulo: angle.clone() },
            RefKind::PointCoords { x, y, z, frame } => Definicao::Ponto { x: x.clone(), y: y.clone(), z: z.clone(), sistema: frame.as_ref().map(|f| self.plano(f)).transpose()? },
            RefKind::LineDir { point, dir, start, end } => Definicao::Reta { ponto: self.ponto(point)?, direcao: self.eixo(dir)?, inicio: start.clone(), fim: end.clone() },
            RefKind::LinePoints { a, b, start, end } => Definicao::RetaPontos { a: self.ponto(a)?, b: self.ponto(b)?, inicio: com_zero(start), fim: com_zero(end) },
            _ => return Err("referência sem equivalente na versão 1".into()),
        })
    }

    fn curva(&self, c: &CurveRef) -> Traducao<Curva> {
        Ok(match c {
            CurveRef::Axis(OriginAxis::X) => Curva::Origem(EixoOrigem::X),
            CurveRef::Axis(OriginAxis::Y) => Curva::Origem(EixoOrigem::Y),
            CurveRef::Axis(OriginAxis::Z) => Curva::Origem(EixoOrigem::Z),
            CurveRef::Ref(i) => Curva::Referencia { referencia: self.exige(*i)? },
            CurveRef::SketchLine { sketch, entity } => Curva::DeEsboco { esboco: self.exige(*sketch)?, curva: id(*entity) },
            CurveRef::SketchCurve { sketch, curve } => Curva::DeEsboco { esboco: self.exige(*sketch)?, curva: id(*curve) },
            CurveRef::Edge(p) | CurveRef::BodyEdge { pts: p, .. } => Curva::Pontos { pontos: p.clone() },
            CurveRef::Segment { .. } => return Err("trecho de polilinha não existe na versão 1".into()),
        })
    }

    fn fontes(&self, v: &[Id]) -> Traducao<Vec<String>> {
        v.iter().map(|i| self.exige(*i)).collect()
    }

    fn arestas(&self, e: &EdgeSel) -> Traducao<Arestas> {
        Ok(match e {
            EdgeSel::AllOfBody => Arestas::Todas(Todas::Todas),
            EdgeSel::CreatedBy(i) => Arestas::Geradas { geradas_por: self.exige(*i)? },
            EdgeSel::Edges(p) => Arestas::Pontos(p.clone()),
        })
    }

    fn comando(&self, k: &FeatureKind) -> Traducao<Comando> {
        Ok(match k {
            FeatureKind::Sketch(s) => Comando::Esboco(esboco(self, s)?),
            FeatureKind::Extrude(e) => {
                if e.ends != (ExtrudeEnds { regioes: e.ends.regioes.clone(), texto: e.ends.texto.clone(), ..Default::default() }) {
                    return Err("início deslocado ou segundo término não existem na versão 1".into());
                }
                Comando::Extrusao {
                    esboco: self.exige(e.sketch)?,
                    operacao: operacao(e.op),
                    termino: self.termino(&e.extent)?,
                    inverter: e.reverse,
                    saida: e.taper.clone(),
                    fina: fina(&e.thin, e.thin_side),
                    direcao: e.dir.as_ref().map(|d| self.eixo(d)).transpose()?,
                    regioes: e.ends.regioes.iter().map(|r| r.ponto).collect(),
                    texto: e.ends.texto.clone(),
                }
            }
            FeatureKind::Revolve(r) if r.end.is_some() => return Err("revolução com término até a face, a próxima parede ou o vértice não existe na versão 1".into()),
            FeatureKind::Revolve(r) => Comando::Revolucao {
                esboco: self.exige(r.sketch)?,
                eixo: self.eixo(&r.axis)?,
                angulo: r.angle.clone(),
                angulo2: r.angle2.clone(),
                simetrico: r.symmetric,
                operacao: operacao(r.op),
                fina: fina(&r.thin, r.thin_side),
                regioes: r.regioes.iter().map(|g| g.ponto).collect(),
            },
            FeatureKind::Hole(h) => {
                let cilindrico = h.taper.trim().is_empty() || h.taper.trim() == "0";
                if !h.points.is_empty() || h.dir.is_some() || !cilindrico || h.left_hand || h.thread_modeled || h.extra != Default::default() {
                    return Err("furo com pontos 3D, direção própria, conicidade ou rosca modelada não existe na versão 1".into());
                }
                let forma = match &h.kind {
                    HoleKind::Simples => FormaFuro::Simples,
                    HoleKind::Rebaixado { diameter, depth } => FormaFuro::Rebaixado { diametro: diameter.clone(), profundidade: depth.clone() },
                    HoleKind::Escareado { diameter, angle } => FormaFuro::Escareado { diametro: diameter.clone(), angulo: angle.clone() },
                    HoleKind::Contrafurado { diameter, depth, angle } => FormaFuro::Contrafurado { diametro: diameter.clone(), profundidade: depth.clone(), angulo: angle.clone() },
                };
                let p: Vec<&str> = h.standard.as_deref().unwrap_or_default().split('|').collect();
                let (norma, tamanho, folga, cabeca) = if p.len() >= 3 {
                    (Some(p[0].to_string()), Some(p[1].to_string()), Some(p[2].to_string()), p.get(3).map(|c| c.to_string()))
                } else {
                    (None, None, None, None)
                };
                Comando::Furo { esboco: self.exige(h.sketch)?, forma, diametro: h.diameter.clone(), termino: self.termino(&h.depth)?, inverter: h.reverse, rosca: h.thread.clone(), ponta: h.tip.clone(), norma, tamanho, folga, cabeca }
            }
            FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) => {
                if o.mode != EdgeMode::Constant || o.prop != EdgeProp::Tangente {
                    return Err("só filete e chanfro constantes, com propagação tangente, existem na versão 1".into());
                }
                let arestas = self.arestas(&o.edges)?;
                if matches!(k, FeatureKind::Fillet(_)) {
                    Comando::Filete { raio: o.value.clone(), arestas, manter: o.extra.manter }
                } else {
                    Comando::Chanfro { distancia: o.value.clone(), arestas }
                }
            }
            FeatureKind::Shell(s) => Comando::Casca { faces: s.faces.clone(), espessura: s.thickness.clone(), para_fora: s.outward, fechada: s.closed },
            FeatureKind::Primitive(p) => Comando::Primitiva { forma: forma(p.kind), plano: self.plano(&p.plane)?, a: p.a.clone(), b: p.b.clone(), c: p.c.clone(), d: p.d.clone(), operacao: operacao(p.op) },
            FeatureKind::Pattern(p) => {
                let forma = match &p.kind {
                    PatternKind::Linear { dir, count, spacing, dir2, count2, spacing2, total } => FormaPadrao::Linear {
                        direcao: self.eixo(dir)?,
                        quantidade: count.clone(),
                        espacamento: spacing.clone(),
                        direcao2: dir2.as_ref().map(|d| self.eixo(d)).transpose()?,
                        quantidade2: count2.clone(),
                        espacamento2: spacing2.clone(),
                        total: *total,
                    },
                    PatternKind::Circular { axis, count, angle } => FormaPadrao::Circular { eixo: self.eixo(axis)?, quantidade: count.clone(), angulo: angle.clone() },
                    PatternKind::Points { .. } => return Err("padrão por pontos não existe na versão 1".into()),
                    PatternKind::Curve { .. } => return Err("padrão ao longo de curva não existe na versão 1".into()),
                };
                Comando::Padrao(Padrao { forma, fontes: self.fontes(&p.sources)?, pular: p.skip.iter().map(|(i, j)| [*i, *j]).collect() })
            }
            FeatureKind::Loft(l) => Comando::Transicao {
                secoes: self.fontes(&l.sections)?,
                operacao: operacao(l.op),
                regrada: l.ruled,
                fechada: l.closed,
                torcao: l.torcao.clone(),
                inicio: ponta(&l.inicio),
                fim: ponta(&l.fim),
            },
            FeatureKind::Sweep(w) => Comando::Varredura {
                esboco: self.exige(w.sketch)?,
                caminho: self.curva(&w.spine)?,
                operacao: operacao(w.op),
                modo: match w.mode {
                    SweepMode::Corrigido => ModoVarredura::Corrigido,
                    SweepMode::Fixo => ModoVarredura::Fixo,
                    SweepMode::Frenet => ModoVarredura::Frenet,
                },
                fina: preenchido(&w.thin),
            },
            FeatureKind::Mirror(m) => Comando::Espelho { plano: self.plano(&m.plane)?, fontes: self.fontes(&m.sources)? },
            FeatureKind::SmWall(w) => {
                if w.surface.is_some() {
                    return Err("parede de chapa a partir de superfície não existe na versão 1".into());
                }
                Comando::ParedeChapa { esboco: self.exige(w.sketch)?, inverter: w.reverse, deslocamento: com_zero(&w.offset), meio: w.mid }
            }
            FeatureKind::SmFlange(f) => Comando::Aba {
                aresta: f.edge,
                comprimento: f.length.clone(),
                angulo: f.angle.clone(),
                raio: preenchido(&f.radius),
                recuo1: com_zero(&f.off1),
                recuo2: com_zero(&f.off2),
                inverter: f.flip,
                alivio: preenchido(&f.relief),
                alivio_forma: forma_alivio(f.relief_kind),
                lado: match f.side {
                    1 => LadoAba::MaterialFora,
                    2 => LadoAba::MaterialDentro,
                    _ => LadoAba::DobraFora,
                },
                meia_esquadria: f.miter,
            },
            FeatureKind::SmHem(h) => Comando::Bainha {
                aresta: h.edge,
                comprimento: h.length.clone(),
                folga: com_zero(&h.gap),
                inverter: h.flip,
                forma: match h.kind {
                    1 => FormaBainha::Gota,
                    2 => FormaBainha::Enrolada,
                    _ => FormaBainha::Fechada,
                },
            },
            FeatureKind::SmBend(b) => Comando::Dobra {
                a: b.a,
                b: b.b,
                angulo: b.angle.clone(),
                raio: preenchido(&b.radius),
                inverter: b.flip,
                para_baixo: b.down,
                esboco: b.sketch.map(|s| self.exige(s)).transpose()?,
                posicao: match b.position {
                    1 => PosicaoDobra::Inicio,
                    2 => PosicaoDobra::Fim,
                    3 => PosicaoDobra::VerticeExterno,
                    _ => PosicaoDobra::Centro,
                },
            },
            FeatureKind::SmCornerClose(c) => Comando::CantoFechado {
                em: c.at,
                encontro: match c.kind {
                    1 => EncontroCanto::Sobreposto,
                    2 => EncontroCanto::Sob,
                    3 => EncontroCanto::Aberto,
                    _ => EncontroCanto::Topo,
                },
                folga: com_zero(&c.gap),
                cobertura: c.ratio.clone(),
                estreito: c.narrow,
                todos: c.propagate,
                inverter: c.invert,
                alivio: match c.relief_kind {
                    1 => AlivioDoCanto::Redondo,
                    2 => AlivioDoCanto::Quadrado,
                    3 => AlivioDoCanto::Rasgo,
                    _ => AlivioDoCanto::Nenhum,
                },
                alivio_tamanho: (!c.relief_size.trim().is_empty()).then(|| c.relief_size.clone()),
            },
            FeatureKind::SmCornerRelief(a) => Comando::AlivioCanto {
                em: a.at,
                tamanho: a.size.clone(),
                forma: match a.kind {
                    1 => FormaAlivioCanto::Quadrado,
                    2 => FormaAlivioCanto::Gota,
                    3 => FormaAlivioCanto::Aeronautico,
                    4 => FormaAlivioCanto::Rasgo,
                    _ => FormaAlivioCanto::Redondo,
                },
            },
            FeatureKind::SmCut(c) => {
                if c.mode != 0 || c.passagem.is_some() {
                    return Err("recorte com saída, com colar ou de passagem de reforçador não existe na versão 1".into());
                }
                Comando::RecorteChapa { esboco: self.exige(c.sketch)?, folga: com_zero(&c.offset), inverter: c.flip, reto: c.normal_face, na_planificada: false }
            }
            FeatureKind::SmCone(c) => Comando::DobraConica { r1: c.r1.clone(), r2: c.r2.clone(), altura: c.height.clone(), centro: c.center, k: preenchido(&c.k) },
            FeatureKind::StructMember(m) => {
                if !m.joints.is_empty() || m.corner == CornerMode::Dobra {
                    return Err("membro com regra própria de canto ou dobra de tubo no nó não existe na versão 1".into());
                }
                Comando::Membro(Box::new(Membro {
                    caminhos: m.paths.iter().map(|c| self.curva(c)).collect::<Traducao<_>>()?,
                    secao: secao(m.kind),
                    cotas: m.dims.clone(),
                    familia: m.family.clone(),
                    designacao: m.designation.clone(),
                    ancoragem: m.anchor,
                    angulo: com_zero(&m.angle),
                    deslocamento_x: com_zero(&m.off_x),
                    deslocamento_y: com_zero(&m.off_y),
                    prolongamento1: com_zero(&m.ext1),
                    prolongamento2: com_zero(&m.ext2),
                    canto: match m.corner {
                        CornerMode::Nenhum => Canto::Nenhum,
                        CornerMode::Aparar => Canto::Aparar,
                        CornerMode::Encaixe => Canto::Encaixe,
                        CornerMode::MeiaEsquadria | CornerMode::Dobra => Canto::MeiaEsquadria,
                    },
                    folga: com_zero(&m.gap),
                    material: m.material.clone(),
                    espelhar: m.mirror,
                    encaixe: (!m.fit.e_padrao()).then_some(m.fit),
                }))
            }
            FeatureKind::StructPlate(p) => Comando::PlacaExtremidade {
                em: p.at,
                espessura: p.thickness.clone(),
                sobra: p.margin.clone(),
                lado: match p.side {
                    PlateSide::Externo => LadoPlaca::Externo,
                    PlateSide::Interno => LadoPlaca::Interno,
                },
                recuo: com_zero(&p.recess),
                sobra_em: match p.margin_mode {
                    MarginMode::Valor => SobraEm::Mm,
                    MarginMode::RazaoParede => SobraEm::Parede,
                },
                furos: p.holes.as_ref().map(|h| FurosPlaca { diametro: h.diameter.clone(), borda: h.edge.clone() }),
            },
            FeatureKind::StructLigacao(l) => {
                let padrao = serde_json::to_value(Ligacao::default()).map_err(|e| e.to_string())?;
                let cheio = serde_json::to_value(l).map_err(|e| e.to_string())?;
                let opcoes = cheio
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(k, v)| !["tipo", "fixacao", "a", "b"].contains(&k.as_str()) && padrao.get(k.as_str()) != Some(v))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                Comando::Ligacao {
                    ligacao: match l.tipo {
                        TipoLigacao::PlacaDeBase => "placa_de_base",
                        TipoLigacao::Emenda => "emenda",
                        TipoLigacao::PlacaDeTopo => "placa_de_topo",
                        TipoLigacao::Cantoneira => "cantoneira",
                        TipoLigacao::Dobradica => "dobradica",
                    }
                    .into(),
                    membro: self.exige(l.a.membro)?,
                    trecho: l.a.trecho,
                    fim: l.a.fim,
                    outro: l.b.map(|b| self.exige(b.membro)).transpose()?,
                    trecho_outro: l.b.map_or(0, |b| b.trecho),
                    fim_outro: l.b.is_some_and(|b| b.fim),
                    soldado: l.fixacao == Fixacao::Soldado,
                    opcoes,
                }
            }
            FeatureKind::StructWeld(w) => {
                if w.end_plane.is_some() {
                    return Err("cordão com plano de término não existe na versão 1".into());
                }
                if w.both_sides || w.all_around {
                    return Err("cordão nos dois lados ou em todo o contorno não existe na versão 1".into());
                }
                let (a, b) = w.conjuntos();
                let preenchido = |s: &str| (!s.trim().is_empty()).then(|| s.to_string());
                let (comprimento, passo, vao) = match w.pattern {
                    BeadPattern::Continuo => (None, None, None),
                    BeadPattern::ComprimentoEPasso => (preenchido(&w.seg_len), preenchido(&w.spacing), None),
                    BeadPattern::ComprimentoEVao => (preenchido(&w.seg_len), None, preenchido(&w.spacing)),
                };
                Comando::Solda {
                    faces1: a.to_vec(),
                    faces2: b.to_vec(),
                    perna: w.leg.clone(),
                    formato: match w.shape {
                        BeadShape::Plano => FormatoCordao::Plano,
                        BeadShape::Convexo => FormatoCordao::Convexo,
                        BeadShape::Concavo => FormatoCordao::Concavo,
                    },
                    solido: w.mode == BeadMode::Solido,
                    comprimento,
                    passo,
                    vao,
                    alternado: w.staggered,
                    tangentes: w.tangent,
                    material: w.material.clone(),
                    folga_max: preenchido(&w.max_gap),
                }
            }
            FeatureKind::StructGusset(g) => {
                if g.profile == GussetProfile::Poligonal {
                    return Err("reforço de contorno livre não existe na versão 1".into());
                }
                Comando::Reforco {
                    em: g.at,
                    aba: g.leg.clone(),
                    espessura: g.thickness.clone(),
                    chanfro: com_zero(&g.chamfer),
                    aba2: g.leg2.clone(),
                    trocar: g.swap,
                    lado: match g.side {
                        GussetSide::DoisLados => LadoReforco::DoisLados,
                        GussetSide::Interno => LadoReforco::Interno,
                        GussetSide::Externo => LadoReforco::Externo,
                    },
                    posicao: match g.position {
                        GussetPos::Inicio => PosicaoReforco::Inicio,
                        GussetPos::Meio => PosicaoReforco::Meio,
                        GussetPos::Fim => PosicaoReforco::Fim,
                    },
                    afastamento: com_zero(&g.offset),
                    repeticao: match g.repeat {
                        GussetRepeat::Nenhuma => RepeticaoReforco::Nenhuma,
                        GussetRepeat::Quantidade => RepeticaoReforco::Quantidade,
                        GussetRepeat::Espacamento => RepeticaoReforco::Espacamento,
                    },
                    quantidade: g.count.clone(),
                    espacamento: g.spacing.clone(),
                }
            }
            _ => return Err("comando sem equivalente na versão 1".into()),
        })
    }
}

/// Ponta livre é o padrão e fica fora do arquivo.
fn ponta(p: &PontaLoft) -> Option<PontaTransicao> {
    (p.condicao == CondicaoPonta::Normal).then(|| PontaTransicao { condicao: CondicaoTransicao::Normal, intensidade: p.intensidade.clone() })
}

fn operacao(o: BoolOp) -> Operacao {
    match o {
        BoolOp::Add => Operacao::Unir,
        BoolOp::Cut => Operacao::Cortar,
        BoolOp::Intersect => Operacao::Intersectar,
    }
}

fn fina(espessura: &Option<String>, lado: u8) -> Option<ParedeFina> {
    espessura.as_ref().map(|e| ParedeFina { espessura: e.clone(), lado })
}

fn forma(k: PrimKind) -> Forma {
    match k {
        PrimKind::Caixa => Forma::Caixa,
        PrimKind::Cilindro => Forma::Cilindro,
        PrimKind::Esfera => Forma::Esfera,
        PrimKind::Cone => Forma::Cone,
        PrimKind::Toro => Forma::Toro,
        PrimKind::Cunha => Forma::Cunha,
        PrimKind::Prisma => Forma::Prisma,
    }
}

/// O arquivo não tem a colinear, mas ela é o mesmo que as duas pontas da segunda linha sobre a primeira.
fn restricoes(s: &SketchData, c: &Constraint) -> Vec<Restricao> {
    let Kind::Colinear(l1, l2) = c.kind else { return restricao(c).into_iter().collect() };
    let pontas = s.curve(l2).map(|x| SketchData::curve_points(&x.geom)).unwrap_or_default();
    pontas
        .into_iter()
        .filter(|p| !s.ponta_na_linha(*p, l1))
        .map(|p| Restricao { tipo: TipoRestricao::SobreCurva, entidades: vec![id(p), id(l1)], valor: None, referencia: c.reference, invertida: c.flipped })
        .collect()
}

fn restricao(c: &Constraint) -> Option<Restricao> {
    use TipoRestricao as T;
    let tipo = match &c.kind {
        Kind::Coincident(..) => T::Coincidente,
        Kind::Horizontal(_) => T::Horizontal,
        Kind::Vertical(_) => T::Vertical,
        Kind::Parallel(..) => T::Paralela,
        Kind::Colinear(..) => return None,
        Kind::Perpendicular(..) => T::Perpendicular,
        Kind::Equal(..) => T::Igual,
        Kind::Tangent(..) => T::Tangente,
        Kind::Concentric(..) => T::Concentrica,
        Kind::Midpoint(..) => T::PontoMedio,
        Kind::PointOnCurve(..) => T::SobreCurva,
        Kind::Fixed(_) => T::Fixa,
        Kind::Symmetric(..) => T::Simetrica,
        Kind::HorizontalPts(..) => T::HorizontalPontos,
        Kind::VerticalPts(..) => T::VerticalPontos,
        Kind::Distance(..) => T::Distancia,
        Kind::DistanceX(..) => T::DistanciaX,
        Kind::DistanceY(..) => T::DistanciaY,
        Kind::Length(..) => T::Comprimento,
        Kind::Radius(..) => T::Raio,
        Kind::Diameter(..) => T::Diametro,
        Kind::Angle(..) => T::Angulo,
        Kind::AngleSupp(..) => T::AnguloSuplementar,
        Kind::PointLineDistance(..) => T::DistanciaPontoReta,
        Kind::LineAngle(..) => T::AnguloReta,
    };
    Some(Restricao { tipo, entidades: c.kind.refs().into_iter().map(id).collect(), valor: c.kind.clone().value_mut().map(|v| v.clone()), referencia: c.reference, invertida: c.flipped })
}

fn geometria(g: &Curve) -> Geometria {
    match g {
        Curve::Line { a, b } => Geometria::Reta { a: id(*a), b: id(*b) },
        Curve::Circle { c, r } => Geometria::Circulo { centro: id(*c), raio: *r },
        Curve::Arc { c, s, e } => Geometria::Arco { centro: id(*c), inicio: id(*s), fim: id(*e) },
        Curve::Point { p } => Geometria::Ponto { ponto: id(*p) },
        Curve::Spline { pts } => Geometria::Spline { pontos: pts.iter().map(|p| id(*p)).collect() },
        Curve::Ellipse { c, s, e, major, minor, t0, t1 } => Geometria::Elipse { centro: id(*c), inicio: id(*s), fim: id(*e), maior: *major, menor: *minor, t0: *t0, t1: *t1 },
    }
}

fn esboco(t: &Tradutor, s: &Sketch) -> Traducao<Esboco> {
    // geometria trazida de fora muda com o modelo, e essa ligação não existe no arquivo
    if !s.data.links.is_empty() {
        return Err("esboço com geometria externa não existe na versão 1".into());
    }
    // sem o padrão, as cópias virariam curvas soltas que não seguem mais o original
    if !s.data.padroes.is_empty() {
        return Err("esboço com padrão não existe na versão 1".into());
    }
    let p = &s.data.pos;
    let posicao = (*p != Default::default()).then(|| Posicao { origem: p.origem, trocar: p.trocar, inverter_h: p.inverter_h, inverter_v: p.inverter_v });
    Ok(Esboco {
        plano: t.plano(&s.plane)?,
        posicao,
        pontos: s.data.points.iter().map(|q| PontoEsboco { id: id(q.id), x: q.x, y: q.y, fixo: q.fixed }).collect(),
        curvas: s.data.curves.iter().map(|c| CurvaEsboco { id: id(c.id), construcao: c.construction, geometria: geometria(&c.geom) }).collect(),
        restricoes: s.data.constraints.iter().flat_map(|c| restricoes(&s.data, c)).collect(),
        tangentes: s.data.spline_tan.iter().map(|k| Tangente { curva: id(k.curve), ponto: id(k.point), direcao: k.dir }).collect(),
    })
}

fn parametro(p: &Parameter) -> Option<Parametro> {
    let grandeza = match p.unit {
        Unit::Comprimento => Grandeza::Comprimento,
        Unit::Angulo => Grandeza::Angulo,
        Unit::Numero => Grandeza::Numero,
    };
    p.tipo.numerico().then(|| Parametro { nome: p.name.clone(), expressao: p.expr.clone(), grandeza, comentario: p.comment.clone(), publicado: p.published })
}

fn item(t: &Tradutor, f: &Feature) -> Traducao<Item> {
    let mut comando = t.comando(&f.kind)?;
    match &mut comando {
        Comando::RecorteChapa { na_planificada, .. } => *na_planificada = f.flat_space,
        Comando::Esboco(_) => {}
        _ if f.flat_space => return Err("comando feito sobre a chapa planificada não existe na versão 1 (só o recorte de chapa)".into()),
        _ => {}
    }
    Ok(Item {
        id: id(f.id),
        nome: f.name.clone(),
        corpo: Some(id(f.target)),
        suprimido: f.suppressed,
        suprimir_se: f.suppress_if.clone(),
        oculto: f.hidden,
        cor: f.appearance.as_ref().map(|a| a.color),
        comando,
    })
}

/// Traduz a peça. Os pontos de aresta e face valem como estão no documento: quem exporta um documento
/// editado passa antes por [`super::atualizar_pontos`].
pub fn exportar_peca(doc: &Document) -> Exportado {
    let mut t = Tradutor { entrou: HashSet::new() };
    let (mut referencias, mut arvore) = (vec![], vec![]);
    let mut refs_pendentes: Vec<_> = doc.references.iter().collect();
    let mut itens_pendentes: Vec<_> = doc.features.iter().enumerate().collect();
    // esboço pode estar num plano de referência e referência pode usar um esboço: repete até parar
    loop {
        let antes = t.entrou.len();
        refs_pendentes.retain(|r| match t.definicao(&r.kind) {
            Ok(definicao) => {
                t.entrou.insert(r.id);
                referencias.push(Referencia { id: id(r.id), nome: r.name.clone(), definicao });
                false
            }
            Err(_) => true,
        });
        itens_pendentes.retain(|(i, f)| match item(&t, f) {
            Ok(it) => {
                t.entrou.insert(f.id);
                arvore.push((*i, it));
                false
            }
            Err(_) => true,
        });
        if t.entrou.len() == antes {
            break;
        }
    }
    let mut fora: Vec<Fora> = refs_pendentes.iter().map(|r| Fora { nome: r.name.clone(), motivo: t.definicao(&r.kind).err().unwrap_or_default() }).collect();
    fora.extend(itens_pendentes.iter().map(|(_, f)| Fora { nome: f.name.clone(), motivo: item(&t, f).err().unwrap_or_default() }));
    fora.extend(doc.params.iter().filter(|p| !p.tipo.numerico()).map(|p| Fora { nome: p.name.clone(), motivo: "parâmetro que não é número não existe na versão 1".into() }));
    // sem o vínculo, o valor ficaria parado enquanto a peça de origem muda
    fora.extend(doc.external.iter().map(|x| Fora { nome: x.name.clone(), motivo: format!("vínculo com '{}' não existe na versão 1", x.path) }));
    arvore.sort_by_key(|(i, _)| *i);
    let ativos = (doc.rollback < doc.features.len()).then(|| arvore.iter().filter(|(i, _)| *i < doc.rollback).count());
    let corpos = doc.collectors.iter().map(|c| Corpo { id: id(c.id), nome: c.name.clone(), cor: Some(c.color) }).collect();
    if doc.sheet.as_ref().is_some_and(|s| !s.ordem_dobras.is_empty()) {
        fora.push(Fora { nome: "Chapa".into(), motivo: "ordem de dobra escolhida à mão não existe na versão 1; vale a ordem do mapa".into() });
    }
    let peca = Peca { id: doc_id(doc), nome: doc.name.clone(), parametros: doc.params.iter().filter_map(parametro).collect(), corpos, referencias, arvore: arvore.into_iter().map(|(_, it)| it).collect(), ativos, chapa: chapa(doc), recursos: vec![] };
    Exportado { peca, fora }
}

fn doc_id(doc: &Document) -> String {
    if doc.uid.esta_vazio() {
        "peca".into()
    } else {
        doc.uid.0.clone()
    }
}
