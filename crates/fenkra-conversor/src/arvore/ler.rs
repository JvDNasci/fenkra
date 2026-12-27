// SPDX-License-Identifier: LGPL-2.1-or-later
//! Do arquivo de árvore ao documento, com histórico. Texto de fora é hostil até prova em contrário: o
//! esquema barra a forma errada e esta leitura barra id repetido ou solto, porque o esquema não vê ligações.

use super::*;
use crate::ErroConv;
use fenkra_core::formato::{aviso_futuro, preparar, Tipo};
use fenkra_core::sketch::{Constraint, Curve, Kind, SkCurve, SkPoint, SketchPos, SplineTan};
use fenkra_core::{CondicaoPonta, Fixacao, Ligacao, Loft, PontaLoft, PontaRef, Sweep, SweepMode, TipoLigacao, Appearance, AxisRef, BeadMode, BeadPattern, BeadShape, BoolOp, CornerMode, CurveRef, Document, EdgeMode, EdgeOp, EdgeSel, Extent, Extrude, Feature, FeatureKind, Finish, GussetPos, GussetProfile, GussetRepeat, GussetSide, Hole, HoleKind, Id, MarginMode, Mirror, OriginAxis, OriginPlane, Pattern, PatternKind, PlaneRef, PlateHoles, PlateSide, PointRef, PrimKind, Primitive, RefElement, RefKind, Revolve, SectionKind, SheetParams, Shell, Sketch, SketchData, SmBend, SmCornerClose, SmCornerRelief, SmCut, SmFlange, SmHem, SmWall, StructGusset, StructMember, StructPlate, StructWeld, Unit};
use std::collections::HashMap;

/// Documento remontado e o que a reancoragem achou.
#[derive(Clone, Debug, PartialEq)]
pub struct Remontada {
    pub doc: Document,
    pub reancoragem: Reancoragem,
}

/// Lê o texto, migra pela cadeia do B64 e valida pelo esquema. Versão mais nova que a do programa é
/// recusada: o `.fkp` pode abrir só para leitura porque guarda tudo, mas aqui um comando desconhecido
/// sumiria da peça sem aviso.
pub fn ler_texto(texto: &str) -> Result<Arquivo, ErroConv> {
    let p = preparar(Tipo::Arvore, texto).map_err(|e| ErroConv::Leitura(format!("JSON inválido: {e}")))?;
    if p.futuro {
        return Err(ErroConv::Leitura(aviso_futuro(Tipo::Arvore, p.versao_original)));
    }
    validar(&p.valor).map_err(|e| ErroConv::Leitura(format!("arquivo fora do esquema em {e}")))?;
    serde_json::from_value(p.valor).map_err(|e| ErroConv::Leitura(format!("arquivo fora do esquema: {e}")))
}

fn erro(peca: &Peca, motivo: String) -> ErroConv {
    ErroConv::Leitura(format!("peça '{}': {motivo}", peca.nome))
}

/// Ids de texto do arquivo e os ids do documento.
struct Tabela<'a> {
    peca: &'a Peca,
    /// corpos, referências e itens
    global: HashMap<&'a str, Id>,
    /// pontos e curvas de cada esboço; o mesmo id pode repetir em esboços diferentes
    esbocos: HashMap<&'a str, HashMap<&'a str, Id>>,
}

impl<'a> Tabela<'a> {
    fn novo(&mut self, d: &mut Document, id: &'a str) -> Result<Id, ErroConv> {
        let n = d.alloc();
        if self.global.insert(id, n).is_some() {
            return Err(erro(self.peca, format!("id '{id}' repetido")));
        }
        Ok(n)
    }

    fn achar(&self, id: &str) -> Result<Id, ErroConv> {
        self.global.get(id).copied().ok_or_else(|| erro(self.peca, format!("id '{id}' não existe")))
    }

    fn do_esboco(&self, esboco: &str, id: &str) -> Result<Id, ErroConv> {
        self.esbocos.get(esboco).and_then(|m| m.get(id)).copied().ok_or_else(|| erro(self.peca, format!("'{id}' não existe no esboço '{esboco}'")))
    }

    fn plano(&self, p: &Plano) -> Result<PlaneRef, ErroConv> {
        Ok(match p {
            Plano::Origem(PlanoOrigem::XY) => PlaneRef::Origin(OriginPlane::XY),
            Plano::Origem(PlanoOrigem::XZ) => PlaneRef::Origin(OriginPlane::XZ),
            Plano::Origem(PlanoOrigem::YZ) => PlaneRef::Origin(OriginPlane::YZ),
            Plano::Referencia { referencia } => PlaneRef::Datum(self.achar(referencia)?),
        })
    }

    fn eixo(&self, e: &Eixo) -> Result<AxisRef, ErroConv> {
        Ok(match e {
            Eixo::Origem(EixoOrigem::X) => AxisRef::Origin(OriginAxis::X),
            Eixo::Origem(EixoOrigem::Y) => AxisRef::Origin(OriginAxis::Y),
            Eixo::Origem(EixoOrigem::Z) => AxisRef::Origin(OriginAxis::Z),
            Eixo::Curva { esboco, curva } => AxisRef::SketchLine { sketch: self.achar(esboco)?, entity: self.do_esboco(esboco, curva)? },
            Eixo::Referencia { referencia } => AxisRef::Ref(self.achar(referencia)?),
            Eixo::Fixo { origem, direcao } => AxisRef::Fixed { origin: *origem, dir: *direcao },
            Eixo::Face { face } => AxisRef::Face { point: *face, key: None },
            Eixo::Aresta { aresta } => AxisRef::Edge { mid: *aresta, key: None },
            Eixo::Planos { planos } => AxisRef::Planes { a: self.plano(&planos[0])?, b: self.plano(&planos[1])? },
        })
    }

    fn ponto(&self, p: &Ponto) -> Result<PointRef, ErroConv> {
        Ok(match p {
            Ponto::Coordenadas(c) => PointRef::Fixed(*c),
            Ponto::Referencia { referencia } => PointRef::Ref(self.achar(referencia)?),
            Ponto::DeEsboco { esboco, ponto } => PointRef::SketchPoint { sketch: self.achar(esboco)?, point: self.do_esboco(esboco, ponto)? },
        })
    }

    fn termino(&self, t: &Termino) -> Result<Extent, ErroConv> {
        Ok(match t {
            Termino::Cego { distancia } => Extent::Blind(distancia.clone()),
            Termino::Simetrico { distancia } => Extent::Symmetric(distancia.clone()),
            Termino::DoisLados { a, b } => Extent::TwoSides(a.clone(), b.clone()),
            Termino::Atravessar => Extent::ThroughAll,
            Termino::AtePlano { plano } => Extent::UpTo(self.plano(plano)?),
            Termino::AteProxima => Extent::UpToNext,
            Termino::AteUltima => Extent::UpToLast,
        })
    }

    fn definicao(&self, d: &Definicao) -> Result<RefKind, ErroConv> {
        Ok(match d {
            Definicao::PlanoDeslocado { base, deslocamento } => RefKind::OffsetPlane { base: self.plano(base)?, offset: deslocamento.clone() },
            Definicao::PlanoFixo { origem, x, normal } | Definicao::PlanoDeFace { origem, x, normal } => RefKind::FacePlane { origin: *origem, x: *x, normal: *normal, owner: None, key: None },
            Definicao::PlanoAngulo { base, eixo, angulo } => RefKind::AnglePlane { base: self.plano(base)?, axis: self.eixo(eixo)?, angle: angulo.clone() },
            Definicao::Ponto { x, y, z, sistema } => RefKind::PointCoords { x: x.clone(), y: y.clone(), z: z.clone(), frame: sistema.as_ref().map(|s| self.plano(s)).transpose()? },
            Definicao::Reta { ponto, direcao, inicio, fim } => RefKind::LineDir { point: self.ponto(ponto)?, dir: self.eixo(direcao)?, start: inicio.clone(), end: fim.clone() },
            Definicao::RetaPontos { a, b, inicio, fim } => RefKind::LinePoints { a: self.ponto(a)?, b: self.ponto(b)?, start: inicio.clone(), end: fim.clone() },
        })
    }

    fn curva(&self, c: &Curva) -> Result<CurveRef, ErroConv> {
        Ok(match c {
            Curva::Origem(EixoOrigem::X) => CurveRef::Axis(OriginAxis::X),
            Curva::Origem(EixoOrigem::Y) => CurveRef::Axis(OriginAxis::Y),
            Curva::Origem(EixoOrigem::Z) => CurveRef::Axis(OriginAxis::Z),
            Curva::Referencia { referencia } => CurveRef::Ref(self.achar(referencia)?),
            Curva::DeEsboco { esboco, curva } => CurveRef::SketchCurve { sketch: self.achar(esboco)?, curve: self.do_esboco(esboco, curva)? },
            Curva::Pontos { pontos } => CurveRef::Edge(pontos.clone()),
        })
    }

    fn fontes(&self, v: &[String]) -> Result<Vec<Id>, ErroConv> {
        v.iter().map(|i| self.achar(i)).collect()
    }

    fn arestas(&self, a: &Arestas) -> Result<EdgeSel, ErroConv> {
        Ok(match a {
            Arestas::Todas(_) => EdgeSel::AllOfBody,
            Arestas::Geradas { geradas_por } => EdgeSel::CreatedBy(self.achar(geradas_por)?),
            Arestas::Pontos(p) => EdgeSel::Edges(p.clone()),
        })
    }

    fn restricao(&self, esboco: &str, r: &Restricao, id: Id) -> Result<Constraint, ErroConv> {
        use TipoRestricao as T;
        let e: Vec<Id> = r.entidades.iter().map(|x| self.do_esboco(esboco, x)).collect::<Result<_, _>>()?;
        let valor = || r.valor.clone().ok_or_else(|| erro(self.peca, format!("cota {:?} do esboço '{esboco}' sem valor", r.tipo)));
        let quantos = match r.tipo {
            T::Horizontal | T::Vertical | T::Fixa | T::Comprimento | T::Raio | T::Diametro | T::AnguloReta => 1,
            T::Simetrica => 3,
            _ => 2,
        };
        if e.len() != quantos {
            return Err(erro(self.peca, format!("restrição {:?} do esboço '{esboco}' pede {quantos} entidades e tem {}", r.tipo, e.len())));
        }
        let kind = match r.tipo {
            T::Coincidente => Kind::Coincident(e[0], e[1]),
            T::Horizontal => Kind::Horizontal(e[0]),
            T::Vertical => Kind::Vertical(e[0]),
            T::Paralela => Kind::Parallel(e[0], e[1]),
            T::Perpendicular => Kind::Perpendicular(e[0], e[1]),
            T::Igual => Kind::Equal(e[0], e[1]),
            T::Tangente => Kind::Tangent(e[0], e[1]),
            T::Concentrica => Kind::Concentric(e[0], e[1]),
            T::PontoMedio => Kind::Midpoint(e[0], e[1]),
            T::SobreCurva => Kind::PointOnCurve(e[0], e[1]),
            T::Fixa => Kind::Fixed(e[0]),
            T::Simetrica => Kind::Symmetric(e[0], e[1], e[2]),
            T::HorizontalPontos => Kind::HorizontalPts(e[0], e[1]),
            T::VerticalPontos => Kind::VerticalPts(e[0], e[1]),
            T::Distancia => Kind::Distance(e[0], e[1], valor()?),
            T::DistanciaX => Kind::DistanceX(e[0], e[1], valor()?),
            T::DistanciaY => Kind::DistanceY(e[0], e[1], valor()?),
            T::Comprimento => Kind::Length(e[0], valor()?),
            T::Raio => Kind::Radius(e[0], valor()?),
            T::Diametro => Kind::Diameter(e[0], valor()?),
            T::Angulo => Kind::Angle(e[0], e[1], valor()?),
            T::AnguloSuplementar => Kind::AngleSupp(e[0], e[1], valor()?),
            T::DistanciaPontoReta => Kind::PointLineDistance(e[0], e[1], valor()?),
            T::AnguloReta => Kind::LineAngle(e[0], valor()?),
        };
        Ok(Constraint { id, kind, label: None, reference: r.referencia, flipped: r.invertida })
    }

    fn geometria(&self, esboco: &str, g: &Geometria) -> Result<Curve, ErroConv> {
        let p = |x: &str| self.do_esboco(esboco, x);
        Ok(match g {
            Geometria::Reta { a, b } => Curve::Line { a: p(a)?, b: p(b)? },
            Geometria::Circulo { centro, raio } => Curve::Circle { c: p(centro)?, r: *raio },
            Geometria::Arco { centro, inicio, fim } => Curve::Arc { c: p(centro)?, s: p(inicio)?, e: p(fim)? },
            Geometria::Ponto { ponto } => Curve::Point { p: p(ponto)? },
            Geometria::Spline { pontos } => Curve::Spline { pts: pontos.iter().map(|x| p(x)).collect::<Result<_, _>>()? },
            Geometria::Elipse { centro, inicio, fim, maior, menor, t0, t1 } => Curve::Ellipse { c: p(centro)?, s: p(inicio)?, e: p(fim)?, major: *maior, minor: *menor, t0: *t0, t1: *t1 },
        })
    }

    fn esboco(&self, d: &mut Document, id: &str, e: &Esboco) -> Result<Sketch, ErroConv> {
        let mut data = SketchData::default();
        for q in &e.pontos {
            data.points.push(SkPoint { id: self.do_esboco(id, &q.id)?, x: q.x, y: q.y, fixed: q.fixo });
        }
        for c in &e.curvas {
            data.curves.push(SkCurve { id: self.do_esboco(id, &c.id)?, construction: c.construcao, geom: self.geometria(id, &c.geometria)? });
        }
        for r in &e.restricoes {
            let n = d.alloc();
            data.constraints.push(self.restricao(id, r, n)?);
        }
        for t in &e.tangentes {
            data.spline_tan.push(SplineTan { curve: self.do_esboco(id, &t.curva)?, point: self.do_esboco(id, &t.ponto)?, dir: t.direcao });
        }
        if let Some(p) = &e.posicao {
            data.pos = SketchPos { origem: p.origem, trocar: p.trocar, inverter_h: p.inverter_h, inverter_v: p.inverter_v, ..Default::default() };
        }
        // os eixos cotados da elipse voltam pela forma: dois de construção com meio no centro (B613)
        data.reconhecer_elipses();
        Ok(Sketch { plane: self.plano(&e.plano)?, data })
    }

    fn comando(&self, d: &mut Document, id: &str, c: &Comando) -> Result<FeatureKind, ErroConv> {
        Ok(match c {
            Comando::Esboco(e) => FeatureKind::Sketch(self.esboco(d, id, e)?),
            Comando::Extrusao { esboco, operacao: op, termino, inverter, saida, fina, direcao, regioes, texto } => FeatureKind::Extrude(Extrude {
                sketch: self.achar(esboco)?,
                op: operacao(*op),
                extent: self.termino(termino)?,
                reverse: *inverter,
                taper: saida.clone(),
                thin: fina.as_ref().map(|f| f.espessura.clone()),
                thin_side: fina.as_ref().map_or(0, |f| f.lado),
                dir: direcao.as_ref().map(|x| self.eixo(x)).transpose()?,
                ends: fenkra_core::ExtrudeEnds { regioes: regioes.iter().map(|p| fenkra_core::RegiaoEsboco { ponto: *p, curvas: vec![] }).collect(), texto: texto.clone(), ..Default::default() },
            }),
            Comando::Revolucao { esboco, eixo, angulo, angulo2, simetrico, operacao: op, fina, regioes } => FeatureKind::Revolve(Revolve { end: None,
                sketch: self.achar(esboco)?,
                axis: self.eixo(eixo)?,
                angle: angulo.clone(),
                symmetric: *simetrico,
                op: operacao(*op),
                thin: fina.as_ref().map(|f| f.espessura.clone()),
                thin_side: fina.as_ref().map_or(0, |f| f.lado),
                angle2: angulo2.clone(),
                regioes: regioes.iter().map(|p| fenkra_core::RegiaoEsboco { ponto: *p, curvas: vec![] }).collect(),
            }),
            Comando::Furo { esboco, forma, diametro, termino, inverter, rosca, ponta, norma, tamanho, folga, cabeca } => {
                let mut h = Hole {
                    sketch: self.achar(esboco)?,
                    kind: HoleKind::Simples,
                    diameter: diametro.clone(),
                    depth: self.termino(termino)?,
                    thread: rosca.clone(),
                    thread_modeled: false,
                    standard: None,
                    points: vec![],
                    dir: None,
                    reverse: *inverter,
                    tip: ponta.clone(),
                    taper: "0".into(),
                    left_hand: false,
                    extra: Default::default(),
                };
                if let Some(t) = tamanho {
                    use fenkra_solidos::furo_norma as norm;
                    let nome = norm::rosca_de(t).ok_or_else(|| erro(self.peca, format!("tamanho de rosca desconhecido: {t}")))?;
                    let folga = folga.clone().unwrap_or_else(|| "normal".into());
                    if !["fino", "normal", "folgado"].contains(&folga.as_str()) {
                        return Err(erro(self.peca, format!("folga '{folga}' não existe: use fino, normal ou folgado")));
                    }
                    let sextavada = match cabeca.as_deref() {
                        None | Some("allen") => false,
                        Some("sextavada") => true,
                        Some(x) => return Err(erro(self.peca, format!("cabeça '{x}' não existe: use allen ou sextavada"))),
                    };
                    let e = norm::Escolha { norma: norma.clone().unwrap_or_else(|| "ISO métrica grossa".into()), tamanho: nome.into(), folga, sextavada };
                    let tipo = match forma {
                        FormaFuro::Simples => 0,
                        FormaFuro::Rebaixado { .. } => 1,
                        FormaFuro::Escareado { .. } => 2,
                        FormaFuro::Contrafurado { .. } => 4,
                    };
                    norm::aplicar_norma(&mut h, &e, tipo, rosca.is_some());
                } else if norma.is_some() || folga.is_some() || cabeca.is_some() {
                    return Err(erro(self.peca, "norma, folga e cabeça pedem o campo tamanho (ex.: \"M6\")".to_string()));
                }
                // o que veio escrito vale mais que a sugestão
                let ou = |novo: &String, antes: Option<&String>| if novo.is_empty() { antes.cloned().unwrap_or_default() } else { novo.clone() };
                let (d0, p0, a0) = match &h.kind {
                    HoleKind::Rebaixado { diameter, depth } => (Some(diameter.clone()), Some(depth.clone()), None),
                    HoleKind::Escareado { diameter, angle } => (Some(diameter.clone()), None, Some(angle.clone())),
                    HoleKind::Contrafurado { diameter, depth, angle } => (Some(diameter.clone()), Some(depth.clone()), Some(angle.clone())),
                    HoleKind::Simples => (None, None, None),
                };
                h.kind = match forma {
                    FormaFuro::Simples => HoleKind::Simples,
                    FormaFuro::Rebaixado { diametro, profundidade } => HoleKind::Rebaixado { diameter: ou(diametro, d0.as_ref()), depth: ou(profundidade, p0.as_ref()) },
                    FormaFuro::Escareado { diametro, angulo } => HoleKind::Escareado { diameter: ou(diametro, d0.as_ref()), angle: ou(angulo, a0.as_ref()) },
                    FormaFuro::Contrafurado { diametro, profundidade, angulo } => HoleKind::Contrafurado { diameter: ou(diametro, d0.as_ref()), depth: ou(profundidade, p0.as_ref()), angle: ou(angulo, a0.as_ref()) },
                };
                if !diametro.is_empty() {
                    h.diameter = diametro.clone();
                }
                if h.diameter.is_empty() {
                    return Err(erro(self.peca, "o furo precisa de diametro ou de tamanho".to_string()));
                }
                FeatureKind::Hole(h)
            }
            Comando::Filete { raio, arestas, manter } => FeatureKind::Fillet(EdgeOp { extra: fenkra_core::EdgeExtra { manter: *manter, ..Default::default() }, value: raio.clone(), edges: self.arestas(arestas)?, mode: EdgeMode::Constant, prop: Default::default(), keys: vec![] }),
            Comando::Chanfro { distancia, arestas } => FeatureKind::Chamfer(EdgeOp { extra: Default::default(), value: distancia.clone(), edges: self.arestas(arestas)?, mode: EdgeMode::Constant, prop: Default::default(), keys: vec![] }),
            Comando::Casca { faces, espessura, para_fora, fechada } => FeatureKind::Shell(Shell { espessuras: vec![], faces: faces.clone(), thickness: espessura.clone(), outward: *para_fora, face_keys: vec![], closed: *fechada, regras: vec![] }),
            Comando::Primitiva { forma, plano, a, b, c, d: dd, operacao: op } => {
                FeatureKind::Primitive(Primitive { kind: primitiva(*forma), plane: self.plano(plano)?, a: a.clone(), b: b.clone(), c: c.clone(), d: dd.clone(), op: operacao(*op) })
            }
            Comando::Padrao(p) => {
                let kind = match &p.forma {
                    FormaPadrao::Linear { direcao, quantidade, espacamento, direcao2, quantidade2, espacamento2, total } => PatternKind::Linear {
                        dir: self.eixo(direcao)?,
                        count: quantidade.clone(),
                        spacing: espacamento.clone(),
                        dir2: direcao2.as_ref().map(|x| self.eixo(x)).transpose()?,
                        count2: quantidade2.clone(),
                        spacing2: espacamento2.clone(),
                        total: *total,
                    },
                    FormaPadrao::Circular { eixo, quantidade, angulo } => PatternKind::Circular { axis: self.eixo(eixo)?, count: quantidade.clone(), angle: angulo.clone() },
                };
                FeatureKind::Pattern(Pattern { kind, sources: self.fontes(&p.fontes)?, skip: p.pular.iter().map(|q| (q[0], q[1])).collect() })
            }
            Comando::Espelho { plano, fontes } => FeatureKind::Mirror(Mirror { plane: self.plano(plano)?, sources: self.fontes(fontes)? }),
            Comando::Transicao { secoes, operacao: op, regrada, fechada, torcao, inicio, fim } => {
                if torcao.len() > secoes.len() {
                    return Err(erro(self.peca, format!("a transição '{id}' tem {} seções e {} valores de torção; use no máximo um por seção", secoes.len(), torcao.len())));
                }
                FeatureKind::Loft(Loft { sections: self.fontes(secoes)?, ruled: *regrada, closed: *fechada, op: operacao(*op), torcao: torcao.clone(), inicio: ponta(inicio.as_ref()), fim: ponta(fim.as_ref()) })
            }
            Comando::Varredura { esboco, caminho, operacao: op, modo, fina } => FeatureKind::Sweep(Sweep {
                sketch: self.achar(esboco)?,
                spine: self.curva(caminho)?,
                mode: match modo {
                    ModoVarredura::Corrigido => SweepMode::Corrigido,
                    ModoVarredura::Fixo => SweepMode::Fixo,
                    ModoVarredura::Frenet => SweepMode::Frenet,
                },
                op: operacao(*op),
                thin: fina.clone(),
            }),
            Comando::ParedeChapa { esboco, inverter, deslocamento, meio } => {
                FeatureKind::SmWall(SmWall { sketch: self.achar(esboco)?, reverse: *inverter, offset: sem_zero(deslocamento), mid: *meio, surface: None })
            }
            Comando::Aba { aresta, comprimento, angulo, raio, recuo1, recuo2, inverter, alivio, alivio_forma, lado, meia_esquadria } => FeatureKind::SmFlange(SmFlange {
                edge: *aresta,
                length: comprimento.clone(),
                angle: angulo.clone(),
                radius: raio.clone(),
                off1: recuo1.clone(),
                off2: recuo2.clone(),
                flip: *inverter,
                relief: alivio.clone(),
                relief_kind: *alivio_forma as u8,
                side: *lado as u8,
                miter: *meia_esquadria,
                min_gap: true,
                edge_key: None,
            }),
            Comando::Bainha { aresta, comprimento, folga, inverter, forma } => FeatureKind::SmHem(SmHem { edge: *aresta, length: comprimento.clone(), gap: folga.clone(), flip: *inverter, kind: *forma as u8, edge_key: None }),
            Comando::Dobra { a, b, angulo, raio, inverter, para_baixo, esboco, posicao } => FeatureKind::SmBend(SmBend {
                a: *a,
                b: *b,
                angle: angulo.clone(),
                radius: raio.clone(),
                flip: *inverter,
                down: *para_baixo,
                sketch: esboco.as_deref().map(|e| self.achar(e)).transpose()?,
                position: *posicao as u8, cega: None,
            }),
            Comando::CantoFechado { em, encontro, folga, cobertura, estreito, todos, inverter, alivio, alivio_tamanho } => FeatureKind::SmCornerClose(SmCornerClose {
                at: *em,
                kind: *encontro as u8,
                gap: folga.clone(),
                ratio: cobertura.clone(),
                narrow: *estreito,
                propagate: *todos,
                invert: *inverter,
                relief_kind: *alivio as u8,
                relief_size: alivio_tamanho.clone().unwrap_or_default(),
            }),
            Comando::AlivioCanto { em, tamanho, forma } => FeatureKind::SmCornerRelief(SmCornerRelief {
                at: *em,
                size: tamanho.clone(),
                kind: match forma {
                    FormaAlivioCanto::Redondo => 0,
                    FormaAlivioCanto::Quadrado => 1,
                    FormaAlivioCanto::Gota => 2,
                    FormaAlivioCanto::Aeronautico => 3,
                    FormaAlivioCanto::Rasgo => 4,
                },
            }),
            Comando::RecorteChapa { esboco, folga, inverter, reto, .. } => FeatureKind::SmCut(SmCut {
                sketch: self.achar(esboco)?,
                mode: 0,
                offset: sem_zero(folga),
                draft: String::new(),
                height: String::new(),
                flip: *inverter,
                normal_face: *reto,
                passagem: None,
            }),
            Comando::DobraConica { r1, r2, altura, centro, k } => FeatureKind::SmCone(fenkra_core::SmCone { r1: r1.clone(), r2: r2.clone(), height: altura.clone(), center: *centro, k: k.clone() }),
            Comando::Membro(m) => FeatureKind::StructMember(StructMember {
                paths: m.caminhos.iter().map(|c| self.curva(c)).collect::<Result<_, _>>()?,
                family: m.familia.clone(),
                designation: m.designacao.clone(),
                kind: secao(m.secao),
                dims: m.cotas.clone(),
                anchor: m.ancoragem,
                angle: m.angulo.clone(),
                off_x: m.deslocamento_x.clone(),
                off_y: m.deslocamento_y.clone(),
                ext1: m.prolongamento1.clone(),
                ext2: m.prolongamento2.clone(),
                corner: match m.canto {
                    Canto::Nenhum => CornerMode::Nenhum,
                    Canto::MeiaEsquadria => CornerMode::MeiaEsquadria,
                    Canto::Aparar => CornerMode::Aparar,
                    Canto::Encaixe => CornerMode::Encaixe,
                },
                gap: m.folga.clone(),
                joints: vec![],
                material: m.material.clone(),
                mirror: m.espelhar,
                tube_bend: None, fit: m.encaixe.unwrap_or_default(),
            }),
            Comando::PlacaExtremidade { em, espessura, sobra, lado, recuo, sobra_em, furos } => FeatureKind::StructPlate(StructPlate {
                at: *em,
                thickness: espessura.clone(),
                margin: sobra.clone(),
                side: match lado {
                    LadoPlaca::Externo => PlateSide::Externo,
                    LadoPlaca::Interno => PlateSide::Interno,
                },
                recess: sem_zero(recuo),
                margin_mode: match sobra_em {
                    SobraEm::Mm => MarginMode::Valor,
                    SobraEm::Parede => MarginMode::RazaoParede,
                },
                holes: furos.as_ref().map(|f| PlateHoles { diameter: f.diametro.clone(), edge: f.borda.clone() }),
            }),
            Comando::Ligacao { ligacao, membro, trecho, fim, outro, trecho_outro, fim_outro, soldado, opcoes } => {
                let tipo = match ligacao.as_str() {
                    "placa_de_base" => TipoLigacao::PlacaDeBase,
                    "emenda" => TipoLigacao::Emenda,
                    "placa_de_topo" => TipoLigacao::PlacaDeTopo,
                    "cantoneira" => TipoLigacao::Cantoneira,
                    "dobradica" => TipoLigacao::Dobradica,
                    t => return Err(ErroConv::Leitura(format!("ligação '{t}' não existe: use placa_de_base, emenda, placa_de_topo, cantoneira ou dobradica"))),
                };
                let mut campos = serde_json::to_value(Ligacao::default()).map_err(|e| ErroConv::Leitura(e.to_string()))?;
                for (k, v) in opcoes {
                    let Some(campo) = campos.get_mut(k.as_str()).filter(|_| !["tipo", "fixacao", "a", "b"].contains(&k.as_str())) else {
                        return Err(ErroConv::Leitura(format!("opção de ligação desconhecida: '{k}'")));
                    };
                    // campo de texto aceita número
                    *campo = match v {
                        serde_json::Value::Number(n) if campo.is_string() => serde_json::Value::String(n.to_string()),
                        v => v.clone(),
                    };
                }
                let mut l: Ligacao = serde_json::from_value(campos).map_err(|e| ErroConv::Leitura(format!("opções da ligação: {e}")))?;
                l.tipo = tipo;
                l.fixacao = if *soldado { Fixacao::Soldado } else { Fixacao::Parafusado };
                l.a = PontaRef { membro: self.achar(membro)?, trecho: *trecho, fim: *fim };
                l.b = outro.as_ref().map(|o| self.achar(o).map(|id| PontaRef { membro: id, trecho: *trecho_outro, fim: *fim_outro })).transpose()?;
                FeatureKind::StructLigacao(l)
            }
            Comando::Solda { faces1, faces2, perna, formato, solido, comprimento, passo, vao, alternado, tangentes, material, folga_max } => {
                if faces1.is_empty() || faces2.is_empty() {
                    return Err(ErroConv::Leitura("a solda pede ao menos uma face em `faces1` e outra em `faces2`".into()));
                }
                let (pattern, spacing) = match (comprimento, passo, vao) {
                    (None, None, None) => (BeadPattern::Continuo, String::new()),
                    (Some(_), Some(p), None) => (BeadPattern::ComprimentoEPasso, p.clone()),
                    (Some(_), None, Some(v)) => (BeadPattern::ComprimentoEVao, v.clone()),
                    _ => return Err(ErroConv::Leitura("solda intermitente pede `comprimento` e um só entre `passo` e `vao`".into())),
                };
                let mut w = StructWeld::novo(perna);
                w.faces = faces1.iter().chain(faces2).copied().collect();
                w.face_keys = vec![None; w.faces.len()];
                w.split = faces1.len();
                w.tangent = *tangentes;
                w.shape = match formato {
                    FormatoCordao::Plano => BeadShape::Plano,
                    FormatoCordao::Convexo => BeadShape::Convexo,
                    FormatoCordao::Concavo => BeadShape::Concavo,
                };
                w.mode = if *solido { BeadMode::Solido } else { BeadMode::Cosmetico };
                w.pattern = pattern;
                w.seg_len = comprimento.clone().unwrap_or_default();
                w.spacing = spacing;
                w.staggered = *alternado;
                w.material = material.clone();
                w.max_gap = folga_max.clone().unwrap_or_default();
                FeatureKind::StructWeld(w)
            }
            Comando::Reforco { em, aba, espessura, chanfro, aba2, trocar, lado, posicao, afastamento, repeticao, quantidade, espacamento } => FeatureKind::StructGusset(StructGusset {
                at: *em,
                leg: aba.clone(),
                thickness: espessura.clone(),
                chamfer: chanfro.clone(),
                leg2: aba2.clone(),
                swap: *trocar,
                profile: GussetProfile::Chanfrado,
                poly: vec![],
                side: match lado {
                    LadoReforco::DoisLados => GussetSide::DoisLados,
                    LadoReforco::Interno => GussetSide::Interno,
                    LadoReforco::Externo => GussetSide::Externo,
                },
                position: match posicao {
                    PosicaoReforco::Inicio => GussetPos::Inicio,
                    PosicaoReforco::Meio => GussetPos::Meio,
                    PosicaoReforco::Fim => GussetPos::Fim,
                },
                offset: sem_zero(afastamento),
                repeat: match repeticao {
                    RepeticaoReforco::Nenhuma => GussetRepeat::Nenhuma,
                    RepeticaoReforco::Quantidade => GussetRepeat::Quantidade,
                    RepeticaoReforco::Espacamento => GussetRepeat::Espacamento,
                },
                count: quantidade.clone(),
                spacing: espacamento.clone(),
            }),
        })
    }
}

fn ponta(p: Option<&PontaTransicao>) -> PontaLoft {
    p.map_or_else(Default::default, |p| PontaLoft {
        condicao: match p.condicao {
            CondicaoTransicao::Livre => CondicaoPonta::Livre,
            CondicaoTransicao::Normal => CondicaoPonta::Normal,
        },
        intensidade: p.intensidade.clone(),
    })
}

fn operacao(o: Operacao) -> BoolOp {
    match o {
        Operacao::Unir => BoolOp::Add,
        Operacao::Cortar => BoolOp::Cut,
        Operacao::Intersectar => BoolOp::Intersect,
    }
}

/// "0" de quem grava é o vazio do documento: os campos opcionais de afastamento nascem vazios.
fn sem_zero(s: &str) -> String {
    if s.trim() == "0" {
        String::new()
    } else {
        s.to_string()
    }
}

pub(super) fn secao(s: Secao) -> SectionKind {
    match s {
        Secao::TuboQuadrado => SectionKind::TuboQuadrado,
        Secao::TuboRetangular => SectionKind::TuboRetangular,
        Secao::TuboRedondo => SectionKind::TuboRedondo,
        Secao::PerfilI => SectionKind::PerfilI,
        Secao::PerfilU => SectionKind::PerfilU,
        Secao::Cantoneira => SectionKind::Cantoneira,
        Secao::BarraChata => SectionKind::BarraChata,
        Secao::BarraRedonda => SectionKind::BarraRedonda,
        Secao::BarraQuadrada => SectionKind::BarraQuadrada,
        Secao::PerfilT => SectionKind::PerfilT,
        Secao::PerfilUe => SectionKind::PerfilUe,
        Secao::PerfilZe => SectionKind::PerfilZe,
        Secao::PerfilRanhurado => SectionKind::PerfilRanhurado,
    }
}

fn chapa(c: &Chapa) -> SheetParams {
    SheetParams {
        thickness: c.espessura.clone(),
        radius: c.raio.clone(),
        k: c.fator_k.clone(),
        flat: c.planificada,
        material: c.material.clone(),
        method: c.metodo as u8,
        allowance: c.compensacao.clone(),
        relief: c.alivio.clone(),
        relief_kind: c.alivio_forma as u8,
        corner: c.canto.clone(),
        ..SheetParams::default()
    }
}

fn primitiva(f: Forma) -> PrimKind {
    match f {
        Forma::Caixa => PrimKind::Caixa,
        Forma::Cilindro => PrimKind::Cilindro,
        Forma::Esfera => PrimKind::Esfera,
        Forma::Cone => PrimKind::Cone,
        Forma::Toro => PrimKind::Toro,
        Forma::Cunha => PrimKind::Cunha,
        Forma::Prisma => PrimKind::Prisma,
    }
}

/// Nome que ainda não existe no documento. Outro programa pode repetir nomes; aqui eles são únicos.
fn nome_livre(d: &Document, nome: &str) -> String {
    if !nome.is_empty() && !d.name_taken(nome) {
        return nome.to_string();
    }
    let base = if nome.is_empty() { "Item" } else { nome };
    (2..).map(|i| format!("{base} {i}")).find(|n| !d.name_taken(n)).unwrap_or_default()
}

fn corpos<'a>(d: &mut Document, t: &mut Tabela<'a>, peca: &'a Peca) -> Result<(), ErroConv> {
    for (i, c) in peca.corpos.iter().enumerate() {
        let n = if i == 0 { d.active_collector } else { d.add_collector(&c.nome) };
        if t.global.insert(&c.id, n).is_some() {
            return Err(erro(peca, format!("id '{}' repetido", c.id)));
        }
        if let Some(k) = d.collectors.iter_mut().find(|k| k.id == n) {
            k.name = c.nome.clone();
            if let Some(cor) = c.cor {
                k.color = cor;
            }
        }
    }
    Ok(())
}

fn parametros(d: &mut Document, peca: &Peca) -> Result<(), ErroConv> {
    for p in &peca.parametros {
        let unidade = match p.grandeza {
            Grandeza::Comprimento => Unit::Comprimento,
            Grandeza::Angulo => Unit::Angulo,
            Grandeza::Numero => Unit::Numero,
        };
        let id = d.add_param(&p.nome, &p.expressao, unidade).map_err(|e| erro(peca, format!("parâmetro '{}': {e}", p.nome)))?;
        if let Some(q) = d.params.iter_mut().find(|q| q.id == id) {
            q.comment = p.comentario.clone();
            q.published = p.publicado;
        }
    }
    Ok(())
}

const BLOCO: u64 = 1 << 20;
const BLOCO_DAS_REFERENCIAS: u64 = 1 << 44;
const BLOCO_DOS_ITENS: u64 = 1 << 45;
const DEPOIS_DOS_BLOCOS: u64 = 1 << 46;

/// Remonta a peça, sem reancorar: serve a quem só quer a árvore.
fn montar(peca: &Peca) -> Result<Document, ErroConv> {
    let mut d = Document::new(&peca.nome);
    d.sheet = peca.chapa.as_ref().map(chapa);
    let mut t = Tabela { peca, global: HashMap::new(), esbocos: HashMap::new() };
    corpos(&mut d, &mut t, peca)?;
    parametros(&mut d, peca)?;
    // ids antes do conteúdo: referência pode apontar para esboço e esboço para referência.
    // B630: cada referência e cada item tem o seu bloco de ids. Numerados em sequência, acrescentar um
    // item renumerava os pontos dos esboços anteriores, o cálculo não reconhecia nada do que já
    // estava feito e cada comando refazia a peça inteira.
    let mut ids_refs = vec![];
    let mut das_refs = vec![];
    for (j, r) in peca.referencias.iter().enumerate() {
        d.ir_para_id(BLOCO_DAS_REFERENCIAS + j as u64 * BLOCO);
        ids_refs.push(t.novo(&mut d, &r.id)?);
        das_refs.push(d.peek_id());
    }
    let mut ids_itens = vec![];
    let mut dos_itens = vec![];
    for (k, i) in peca.arvore.iter().enumerate() {
        d.ir_para_id(BLOCO_DOS_ITENS + k as u64 * BLOCO);
        ids_itens.push(t.novo(&mut d, &i.id)?);
        if let Comando::Esboco(e) = &i.comando {
            let mut m = HashMap::new();
            for id in e.pontos.iter().map(|p| &p.id).chain(e.curvas.iter().map(|c| &c.id)) {
                if m.insert(id.as_str(), d.alloc()).is_some() {
                    return Err(erro(peca, format!("id '{id}' repetido no esboço '{}'", i.id)));
                }
            }
            t.esbocos.insert(&i.id, m);
        }
        dos_itens.push(d.peek_id());
    }
    for ((r, id), proximo) in peca.referencias.iter().zip(ids_refs).zip(das_refs) {
        d.ir_para_id(proximo);
        let kind = t.definicao(&r.definicao)?;
        let name = nome_livre(&d, &r.nome);
        d.references.push(RefElement { id, name, kind, visible: true, folder: None, published: false, appearance: None });
    }
    let primeiro = d.active_collector;
    for ((i, id), proximo) in peca.arvore.iter().zip(ids_itens).zip(dos_itens) {
        d.ir_para_id(proximo);
        let kind = t.comando(&mut d, &i.id, &i.comando)?;
        let target = i.corpo.as_deref().map(|c| t.achar(c)).transpose()?.unwrap_or(primeiro);
        if !d.collectors.iter().any(|k| k.id == target) {
            return Err(erro(peca, format!("'{}' não é um corpo", i.corpo.as_deref().unwrap_or_default())));
        }
        let appearance = i.cor.map(|color| Appearance { color, finish: Finish::default(), texture: None });
        let name = nome_livre(&d, &i.nome);
        d.features.push(Feature { id, name, kind, suppressed: i.suprimido, suppress_if: i.suprimir_se.clone(), folder: None, target, hidden: i.oculto, appearance, flat_space: matches!(i.comando, Comando::RecorteChapa { na_planificada: true, .. }), ancoras: vec![] });
    }
    d.rollback = peca.ativos.unwrap_or(d.features.len()).min(d.features.len());
    // o que vier depois (no programa ou na sessão) não cai dentro de bloco nenhum
    d.ir_para_id(DEPOIS_DOS_BLOCOS);
    Ok(d)
}

/// Remonta a peça e reancora as referências pela geometria.
pub fn ler_peca(peca: &Peca) -> Result<Remontada, ErroConv> {
    ler_peca_com(peca, &mut fenkra_solidos::Cache::default())
}

/// `nova` é `antiga` com outros valores (parâmetro, chapa): devolve `nova` com os pontos de aba, bainha,
/// filete, chanfro, casca e plano de face onde a aresta ou a face de cada um está agora.
pub fn seguir_mudanca(antiga: &Peca, nova: &Peca, cache: &mut fenkra_solidos::Cache) -> Result<Peca, ErroConv> {
    let antes = ler_peca_com(antiga, cache)?.doc;
    let mut doc = montar(nova)?;
    super::reancorar::seguir(&antes, &mut doc, cache);
    let mut peca = nova.clone();
    // `montar` põe referências e comandos na mesma ordem do arquivo
    for (i, f) in peca.arvore.iter_mut().zip(&doc.features) {
        match (&mut i.comando, &f.kind) {
            (Comando::Aba { aresta, .. }, FeatureKind::SmFlange(a)) => *aresta = a.edge,
            (Comando::Bainha { aresta, .. }, FeatureKind::SmHem(a)) => *aresta = a.edge,
            (Comando::Filete { arestas, .. }, FeatureKind::Fillet(o)) | (Comando::Chanfro { arestas, .. }, FeatureKind::Chamfer(o)) => {
                if let EdgeSel::Edges(p) = &o.edges {
                    if !p.is_empty() && matches!(arestas, Arestas::Pontos(_)) {
                        *arestas = Arestas::Pontos(p.clone());
                    }
                }
            }
            (Comando::CantoFechado { em, .. }, FeatureKind::SmCornerClose(c)) => *em = c.at,
            (Comando::AlivioCanto { em, .. }, FeatureKind::SmCornerRelief(c)) => *em = c.at,
            (Comando::Casca { faces, .. }, FeatureKind::Shell(s)) => *faces = s.faces.clone(),
            _ => {}
        }
    }
    for (r, d) in peca.referencias.iter_mut().zip(&doc.references) {
        if let (Definicao::PlanoDeFace { origem, .. }, RefKind::FacePlane { origin, .. }) = (&mut r.definicao, &d.kind) {
            *origem = *origin;
        }
    }
    // a peça nova já está com as chaves: a próxima leitura dela não começa do zero
    cache.remontada = Some(Box::new((montar(&peca)?, doc, 0)));
    Ok(peca)
}

/// `ler_peca` com o cache de cálculo de quem chama.
pub fn ler_peca_com(peca: &Peca, cache: &mut fenkra_solidos::Cache) -> Result<Remontada, ErroConv> {
    let mut doc = montar(peca)?;
    let reancoragem = reancorar_com(&mut doc, cache);
    // o plano fixo fica parado, mesmo quando nasce encostado numa face
    for (r, d) in peca.referencias.iter().zip(&mut doc.references) {
        if let (Definicao::PlanoFixo { .. }, RefKind::FacePlane { key, .. }) = (&r.definicao, &mut d.kind) {
            *key = None;
        }
    }
    Ok(Remontada { doc, reancoragem })
}
