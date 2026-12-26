// SPDX-License-Identifier: LGPL-2.1-or-later
//! IDX (EDMD): a placa em XML, com pontos, curvas e itens ligados por identificador. **Experimental**: este
//! leitor foi escrito sem a especificação e sem arquivo de outro programa para conferir. Ele procura as
//! etiquetas pelo nome, sem olhar o prefixo, lê só o conjunto inicial e recusa o que não entende; o
//! relatório avisa para conferir as medidas.

use super::{fechar, Furo, Lugar, Pacote, Placa, AREA, FURO_VIA, SEM_ALTURA};
use crate::ErroConv;
use fenkra_dxf::{Entidade, Vertice};
use roxmltree::{Document as Xml, Node};
use std::collections::HashMap;

fn ruim(m: impl std::fmt::Display) -> ErroConv {
    ErroConv::Leitura(format!("IDX: {m}"))
}

/// A etiqueta raiz é de um conjunto de dados EDMD?
pub(crate) fn raiz_e_idx(etiqueta: &str) -> bool {
    etiqueta.rsplit(':').next() == Some("EDMDDataSet")
}

fn filho<'a, 'i>(n: Node<'a, 'i>, nome: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|f| f.tag_name().name() == nome)
}

/// Texto de um filho, direto ou dentro de `Value`.
fn texto<'a>(n: Node<'a, '_>, nome: &str) -> Option<&'a str> {
    let f = filho(n, nome)?;
    filho(f, "Value").unwrap_or(f).text().map(str::trim).filter(|t| !t.is_empty())
}

fn numero(n: Node, nome: &str) -> Result<Option<f64>, ErroConv> {
    texto(n, nome).map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() < 1e9).ok_or_else(|| ruim(format!("número inválido em {nome}: '{t}'")))).transpose()
}

struct Curva {
    entidade: Entidade,
    baixo: f64,
    alto: f64,
}

struct Leitor<'a, 'i> {
    por_id: HashMap<&'a str, Node<'a, 'i>>,
    mm: f64,
}

impl<'a, 'i> Leitor<'a, 'i> {
    fn achar(&self, id: &str) -> Result<Node<'a, 'i>, ErroConv> {
        self.por_id.get(id).copied().ok_or_else(|| ruim(format!("o arquivo cita '{id}', que não existe nele: está cortado ou corrompido")))
    }

    fn ponto(&self, id: &str) -> Result<[f64; 2], ErroConv> {
        let n = self.achar(id)?;
        match (numero(n, "X")?, numero(n, "Y")?) {
            (Some(x), Some(y)) => Ok([x * self.mm, y * self.mm]),
            _ => Err(ruim(format!("o ponto '{id}' não tem X e Y"))),
        }
    }

    fn curva(&self, id: &str) -> Result<Entidade, ErroConv> {
        let n = self.achar(id)?;
        match n.tag_name().name() {
            "PolyLine" => {
                let pontos: Vec<&str> = n.children().filter(|f| f.tag_name().name() == "Point").filter_map(|f| f.text()).map(str::trim).collect();
                let mut v = Vec::with_capacity(pontos.len());
                for p in pontos {
                    v.push(Vertice { p: self.ponto(p)?, bojo: 0. });
                }
                fechar(v).ok_or_else(|| ruim(format!("o contorno '{id}' tem pontos de menos")))
            }
            "CircleCenter" => {
                let centro = texto(n, "CenterPoint").ok_or_else(|| ruim(format!("o círculo '{id}' não tem centro")))?;
                let d = numero(n, "Diameter")?.ok_or_else(|| ruim(format!("o círculo '{id}' não tem diâmetro")))?;
                Ok(Entidade::Circulo { centro: self.ponto(centro)?, raio: d * self.mm / 2. })
            }
            // recusar é melhor do que trocar a curva por uma reta
            outra => Err(ruim(format!("curva do tipo {outra} ainda não é lida: exporte a placa em STEP ou IDF"))),
        }
    }

    /// Curvas de um elemento, com a altura de cada uma e se ela é recorte.
    fn formas(&self, elemento: Node<'a, 'i>) -> Result<Vec<(Curva, bool)>, ErroConv> {
        let mut v = Vec::new();
        for r in elemento.children().filter(|f| f.tag_name().name() == "ShapeElement") {
            let forma = self.achar(r.text().unwrap_or("").trim())?;
            let recorte = texto(forma, "Inverted").is_some_and(|t| t.eq_ignore_ascii_case("true"));
            let conjunto = self.achar(texto(forma, "DefiningShape").ok_or_else(|| ruim("forma sem contorno"))?)?;
            let (baixo, alto) = (numero(conjunto, "LowerBound")?.unwrap_or(0.) * self.mm, numero(conjunto, "UpperBound")?.unwrap_or(0.) * self.mm);
            for g in conjunto.children().filter(|f| f.tag_name().name() == "DetailedGeometricModelElement") {
                v.push((Curva { entidade: self.curva(g.text().unwrap_or("").trim())?, baixo, alto }, recorte));
            }
        }
        Ok(v)
    }
}

/// O que um item simples é.
#[derive(Clone, Copy, PartialEq)]
enum Papel {
    Placa,
    Recorte,
    Furo,
    Via,
    Componente,
    Outro,
}

fn papel(item: Node, elemento: Node) -> Papel {
    let tipo = item.attribute("geometryType").unwrap_or("").to_uppercase();
    match elemento.tag_name().name() {
        _ if tipo.contains("VIA") => Papel::Via,
        _ if tipo.contains("BOARD_OUTLINE") => Papel::Placa,
        _ if tipo.contains("CUTOUT") => Papel::Recorte,
        _ if tipo.contains("HOLE") => Papel::Furo,
        _ if tipo.contains("KEEP") || tipo.contains("TRACE") || tipo.contains("PAD") => Papel::Outro,
        "Stratum" => Papel::Placa,
        "InterStratumFeature" => match texto(elemento, "InterStratumFeatureType").unwrap_or("").to_uppercase() {
            t if t.contains("VIA") => Papel::Via,
            t if t.contains("CUTOUT") => Papel::Recorte,
            _ => Papel::Furo,
        },
        "AssemblyComponent" => Papel::Componente,
        _ => Papel::Outro,
    }
}

/// Posição no plano. O determinante negativo é espelho: o componente está na face de baixo.
struct Posicao {
    m: [f64; 4],
    t: [f64; 2],
}

fn posicao(instancia: Node, mm: f64) -> Result<Posicao, ErroConv> {
    let Some(t) = filho(instancia, "Transformation") else { return Ok(Posicao { m: [1., 0., 0., 1.], t: [0.; 2] }) };
    if ["xz", "yz", "zx", "zy"].iter().any(|c| matches!(numero(t, c), Ok(Some(v)) if v != 0.)) {
        return Err(ruim("componente inclinado fora do plano da placa: exporte em STEP"));
    }
    let n = |c: &str, padrao: f64| numero(t, c).map(|v| v.unwrap_or(padrao));
    let m = [n("xx", 1.)?, n("xy", 0.)?, n("yx", 0.)?, n("yy", 1.)?];
    let (det, lado) = (m[0] * m[3] - m[1] * m[2], m[0].hypot(m[2]));
    if (det.abs() - 1.).abs() > 1e-3 || (lado - 1.).abs() > 1e-3 {
        return Err(ruim("componente com escala na posição: exporte em STEP"));
    }
    Ok(Posicao { m, t: [n("tx", 0.)? * mm, n("ty", 0.)? * mm] })
}

pub(crate) fn ler(b: &[u8]) -> Result<Placa, ErroConv> {
    let t = String::from_utf8_lossy(b);
    let xml = Xml::parse(t.trim_start_matches('\u{feff}')).map_err(|e| ruim(format!("XML ilegível, cortado ou corrompido: {e}")))?;
    let raiz = xml.root_element();
    let mut mm = None;
    let mut por_id = HashMap::new();
    for n in raiz.descendants().filter(Node::is_element) {
        if let Some(id) = n.attribute("id") {
            por_id.insert(id, n);
        }
        if n.tag_name().name() == "GlobalUnitLength" {
            let u = n.text().unwrap_or("").trim();
            mm = Some(match u {
                "UNIT_MM" => (1., "MM"),
                "UNIT_INCH" | "UNIT_IN" => (25.4, "INCH"),
                "UNIT_MIL" | "UNIT_THOU" => (0.0254, "THOU"),
                outra => return Err(ruim(format!("unidade desconhecida: '{outra}'"))),
            });
        }
    }
    let (mm, unidade) = mm.ok_or_else(|| ruim("o arquivo não declara a unidade de comprimento"))?;
    let l = Leitor { por_id, mm };
    let mut p = Placa { unidade: unidade.into(), versao: "IDX".into(), ..Default::default() };
    let itens: Vec<Node> = raiz.descendants().filter(|n| n.is_element() && n.tag_name().name() == "Item" && n.attribute("id").is_some()).collect();

    // o que é cada item simples; componente vira um pacote
    let mut simples: HashMap<&str, (Papel, Vec<(Curva, bool)>, Option<usize>)> = HashMap::new();
    for i in &itens {
        let (Some(id), Some(forma)) = (i.attribute("id"), texto(*i, "Shape")) else { continue };
        let elemento = l.achar(forma)?;
        let papel = papel(*i, elemento);
        if papel == Papel::Outro || papel == Papel::Via {
            simples.insert(id, (papel, vec![], None));
            continue;
        }
        let formas = l.formas(elemento)?;
        let mut pacote = None;
        if papel == Papel::Componente {
            if let Some((c, _)) = formas.iter().find(|(c, recorte)| !recorte && c.alto > c.baixo) {
                let nome = filho(*i, "Identifier").and_then(|n| texto(n, "Number")).or_else(|| texto(*i, "Name")).unwrap_or(id).to_string();
                p.pacotes.push(Pacote { nome, contorno: c.entidade.clone(), altura: c.alto - c.baixo });
                pacote = Some(p.pacotes.len() - 1);
            }
        }
        simples.insert(id, (papel, formas, pacote));
    }

    // cada posição de um item simples dentro de uma montagem
    let mut soltos = Vec::new();
    for i in raiz.descendants().filter(|n| n.tag_name().name() == "ItemInstance") {
        let Some(alvo) = texto(i, "Item") else { continue };
        let Some((papel, formas, pacote)) = simples.get(alvo) else { continue };
        let q = posicao(i, mm)?;
        let movido = q.t != [0.; 2] || q.m != [1., 0., 0., 1.];
        match papel {
            Papel::Placa => {
                if movido {
                    return Err(ruim("a placa vem deslocada da origem: exporte em STEP"));
                }
                if !p.contornos.is_empty() {
                    return Err(ruim("o arquivo traz mais de uma placa: exporte uma de cada vez"));
                }
                let (borda, recortes): (Vec<_>, Vec<_>) = formas.iter().partition(|(_, recorte)| !recorte);
                let [(b, _)] = borda[..] else { return Err(ruim("a placa precisa ter um contorno de borda, e só um")) };
                p.espessura = (b.alto - b.baixo).abs();
                p.contornos = std::iter::once(b.entidade.clone()).chain(recortes.iter().map(|(c, _)| c.entidade.clone())).collect();
            }
            Papel::Recorte => {
                if movido {
                    return Err(ruim("recorte deslocado da origem ainda não é lido: exporte em STEP"));
                }
                soltos.extend(formas.iter().map(|(c, _)| c.entidade.clone()));
            }
            Papel::Furo => {
                for (c, _) in formas {
                    match &c.entidade {
                        Entidade::Circulo { centro, raio } => {
                            let [xx, xy, yx, yy] = q.m;
                            p.furos.push(Furo { centro: [xx * centro[0] + xy * centro[1] + q.t[0], yx * centro[0] + yy * centro[1] + q.t[1]], raio: *raio });
                        }
                        _ => return Err(ruim("furo que não é redondo ainda não é lido: exporte em STEP")),
                    }
                }
            }
            Papel::Componente => match pacote {
                Some(k) => {
                    let embaixo = q.m[0] * q.m[3] - q.m[1] * q.m[2] < 0.;
                    // embaixo, a matriz do plano é [-c s; s c], a mesma que `Placa::matriz` monta
                    let giro = if embaixo { q.m[2].atan2(-q.m[0]) } else { q.m[2].atan2(q.m[0]) }.to_degrees();
                    let nome = filho(i, "InstanceName").and_then(|n| texto(n, "ObjectName")).or_else(|| texto(i, "InstanceName")).unwrap_or(&p.pacotes[*k].nome).to_string();
                    p.lugares.push(Lugar { nome, pacote: *k, pos: q.t, giro, embaixo, afastado: 0. });
                }
                None => p.ignorar(SEM_ALTURA, 1),
            },
            Papel::Via => p.ignorar(FURO_VIA, 1),
            Papel::Outro => p.ignorar(AREA, 1),
        }
    }
    // sem borda, o recorte não pode passar por ela
    if !p.contornos.is_empty() {
        p.contornos.append(&mut soltos);
    }
    Ok(p)
}

/// A mesma placa da amostra do IDF: 100 x 60 x 1,6 mm, um furo de 4 mm e dois componentes.
pub(crate) const AMOSTRA: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<f:EDMDDataSet xmlns:f="urn:f" xmlns:p="urn:p" xmlns:d="urn:d" xmlns:v="urn:v">
<f:Header><f:GlobalUnitLength>UNIT_MM</f:GlobalUnitLength></f:Header>
<f:Body>
<f:CartesianPoint id="P1"><d:X><v:Value>0</v:Value></d:X><d:Y><v:Value>0</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P2"><d:X><v:Value>100</v:Value></d:X><d:Y><v:Value>0</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P3"><d:X><v:Value>100</v:Value></d:X><d:Y><v:Value>60</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P4"><d:X><v:Value>0</v:Value></d:X><d:Y><v:Value>60</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P5"><d:X><v:Value>10</v:Value></d:X><d:Y><v:Value>10</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P6"><d:X><v:Value>20</v:Value></d:X><d:Y><v:Value>0</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P7"><d:X><v:Value>20</v:Value></d:X><d:Y><v:Value>10</v:Value></d:Y></f:CartesianPoint>
<f:CartesianPoint id="P8"><d:X><v:Value>0</v:Value></d:X><d:Y><v:Value>10</v:Value></d:Y></f:CartesianPoint>
<f:PolyLine id="L1"><d:Point>P1</d:Point><d:Point>P2</d:Point><d:Point>P3</d:Point><d:Point>P4</d:Point><d:Point>P1</d:Point></f:PolyLine>
<f:CircleCenter id="C1"><d:CenterPoint>P5</d:CenterPoint><d:Diameter><v:Value>4</v:Value></d:Diameter></f:CircleCenter>
<f:PolyLine id="L2"><d:Point>P1</d:Point><d:Point>P6</d:Point><d:Point>P7</d:Point><d:Point>P8</d:Point><d:Point>P1</d:Point></f:PolyLine>
<f:CurveSet2d id="S1"><d:LowerBound><v:Value>0</v:Value></d:LowerBound><d:UpperBound><v:Value>1.6</v:Value></d:UpperBound><d:DetailedGeometricModelElement>L1</d:DetailedGeometricModelElement></f:CurveSet2d>
<f:CurveSet2d id="S2"><d:LowerBound><v:Value>0</v:Value></d:LowerBound><d:UpperBound><v:Value>1.6</v:Value></d:UpperBound><d:DetailedGeometricModelElement>C1</d:DetailedGeometricModelElement></f:CurveSet2d>
<f:CurveSet2d id="S3"><d:LowerBound><v:Value>0</v:Value></d:LowerBound><d:UpperBound><v:Value>5</v:Value></d:UpperBound><d:DetailedGeometricModelElement>L2</d:DetailedGeometricModelElement></f:CurveSet2d>
<f:ShapeElement id="E1"><p:DefiningShape>S1</p:DefiningShape><p:Inverted>false</p:Inverted></f:ShapeElement>
<f:ShapeElement id="E2"><p:DefiningShape>S2</p:DefiningShape><p:Inverted>true</p:Inverted></f:ShapeElement>
<f:ShapeElement id="E3"><p:DefiningShape>S3</p:DefiningShape><p:Inverted>false</p:Inverted></f:ShapeElement>
<f:Stratum id="T1"><p:ShapeElement>E1</p:ShapeElement></f:Stratum>
<f:InterStratumFeature id="T2"><p:ShapeElement>E2</p:ShapeElement></f:InterStratumFeature>
<f:AssemblyComponent id="T3"><p:ShapeElement>E3</p:ShapeElement></f:AssemblyComponent>
<f:Item id="I1" geometryType="BOARD_OUTLINE"><p:ItemType>single</p:ItemType><p:Shape>T1</p:Shape></f:Item>
<f:Item id="I2" geometryType="HOLE_NONPLATED"><p:ItemType>single</p:ItemType><p:Shape>T2</p:Shape></f:Item>
<f:Item id="I3" geometryType="COMPONENT"><p:ItemType>single</p:ItemType><p:Shape>T3</p:Shape></f:Item>
<f:Item id="I4"><p:ItemType>assembly</p:ItemType>
<p:ItemInstance id="N1"><p:Item>I1</p:Item></p:ItemInstance>
<p:ItemInstance id="N2"><p:Item>I2</p:Item></p:ItemInstance>
<p:ItemInstance id="N3"><p:Item>I3</p:Item><p:InstanceName><f:ObjectName>U1</f:ObjectName></p:InstanceName><p:Transformation><p:xx>0</p:xx><p:xy>-1</p:xy><p:yx>1</p:yx><p:yy>0</p:yy><p:tx><v:Value>50</v:Value></p:tx><p:ty><v:Value>30</v:Value></p:ty></p:Transformation></p:ItemInstance>
<p:ItemInstance id="N4"><p:Item>I3</p:Item><p:InstanceName><f:ObjectName>U2</f:ObjectName></p:InstanceName><p:Transformation><p:xx>-1</p:xx><p:xy>0</p:xy><p:yx>0</p:yx><p:yy>1</p:yy><p:tx><v:Value>50</v:Value></p:tx><p:ty><v:Value>30</v:Value></p:ty></p:Transformation></p:ItemInstance>
</f:Item>
</f:Body>
</f:EDMDDataSet>
"#;

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn amostra_tem_placa_furo_e_componentes_dos_dois_lados() {
        let p = ler(AMOSTRA.as_bytes()).unwrap();
        assert_eq!((p.espessura, p.contornos.len(), p.furos.len(), p.pacotes.len()), (1.6, 1, 1, 1));
        assert_eq!(p.furos[0], Furo { centro: [10., 10.], raio: 2. });
        assert_eq!((p.lugares[0].nome.as_str(), p.lugares[0].giro, p.lugares[0].embaixo), ("U1", 90., false));
        assert_eq!((p.lugares[1].nome.as_str(), p.lugares[1].giro, p.lugares[1].embaixo), ("U2", 0., true));
    }

    #[test]
    fn cortado_referencia_perdida_e_curva_desconhecida_dao_mensagem() {
        let erro = |t: &str| ler(t.as_bytes()).unwrap_err().to_string();
        assert!(erro(&AMOSTRA[..AMOSTRA.len() / 2]).contains("cortado"));
        assert!(erro(&AMOSTRA.replace("<d:Point>P3<", "<d:Point>P99<")).contains("P99"));
        assert!(erro(&AMOSTRA.replace("CircleCenter", "BSplineCurve")).contains("BSplineCurve"));
        assert!(erro(&AMOSTRA.replace("UNIT_MM", "UNIT_LEGUA")).contains("unidade"));
    }
}
