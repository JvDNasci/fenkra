// SPDX-License-Identifier: LGPL-2.1-or-later
//! Geometria de referência: catálogo dos tipos de planos, pontos e curvas, criação a partir da
//! seleção da viewport e painel de edição (cada entrada aceita a seleção atual ou a lista).

use crate::campo_unico::{um, Unico};
use crate::editor::{expr, icon_choice, section};
use crate::scene::plane_ref_name;
use eframe::egui::{self, Color32, RichText};
use fenkra_core::*;
use std::collections::HashMap;
use crate::i18n::tr;

/// Entradas tiradas da seleção atual (viewport + árvore).
#[derive(Clone, Default, Debug)]
pub struct Seed {
    pub planes: Vec<PlaneRef>,
    pub points: Vec<PointRef>,
    pub curves: Vec<CurveRef>,
    pub surface: Option<SurfRef>,
    /// B290: superfície dona de cada aresta clicada, para a concordância deduzir o apoio
    pub apoios: Vec<(CurveRef, SurfRef)>,
    /// B466: curvas dos sketches e arestas dos corpos, para a lista ▾ dos campos de curva
    pub modelo: std::sync::Arc<Vec<(String, CurveRef)>>,
    /// B534: face clicada numa superfície (de referência ou forma livre), com a superfície como dona e a
    /// chave do índice. `surface` fica com a superfície inteira (deslocar, aparar...); a extração quer a face
    pub face_sup: Option<SurfRef>,
}

/// Identidade do campo de seleção `salt` para o registro de `campos`.
pub(crate) fn id_do_campo(salt: &str) -> egui::Id {
    egui::Id::new(("campo_de_selecao", salt))
}

/// Largura da lista ▾ que deixa os botões ao lado dentro da coluna (`botoes` = quantos botões
/// pequenos vêm depois dela).
fn largura_da_lista(ui: &egui::Ui, botoes: usize) -> f32 {
    (ui.available_width() - botoes as f32 * 30. - 4.).clamp(70., 150.)
}


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GeoKind {
    PlaneOffset,
    PlaneParallelPoint,
    PlaneAngle,
    Plane3P,
    AxisSys,
    Plane2L,
    PlanePL,
    PlaneCurve,
    PlaneNormalCurve,
    PlaneTangent,
    PlaneEquation,
    PlaneMean,
    PtCoords,
    PtOnCurve,
    PtOnPlane,
    PtOnSurface,
    PtCenter,
    PtTangent,
    PtBetween,
    LinePts,
    LineDir,
    LineAngle,
    LineTangent,
    LineNormal,
    Polyline,
    Circle,
    Circle3,
    Spline,
    Helix,
    Spiral,
    Conic,
    Connect,
    Corner,
    Spine,
    PlanePointNormal,
    PlaneMid,
    PtCurvePlane,
    PtCurveCurve,
    PtProject,
    PtProjectCurve,
    PtOffset,
    LinePlanes,
    LineBisector,
    LineAxis,
    CurveProject,
    SplineControl,
    CurveCopy,
    CurveJoin,
    SurfExtract,
    SurfOffset,
    SurfFill,
    SurfExtrude,
    SurfRevolve,
    // bancada de superfícies
    SurfPolos,
    SurfSphere,
    SurfCylinder,
    SurfSweep,
    SurfTube,
    SurfLoft,
    SurfBlend,
    SurfConnect,
    SurfSweepX,
    SurfFilletSS,
    SurfEdgeFillet,
    OpJoin,
    OpHeal,
    OpSplit,
    OpTrim,
    OpCut,
    OpBoundary,
    OpMulti,
    OpPart,
    OpUntrim,
    OpExtrapolate,
    XfTranslate,
    XfRotate,
    XfMirror,
    XfScale,
    CurveIntersect,
    CurveCombine,
    CurveProjSurf,
    CurveParallel,
    SurfRuled,
    AnConexao,
    AnDesvio,
    AnPente,
}

use GeoKind::*;

pub const PLANES: [GeoKind; 14] = [
    PlaneOffset, PlaneParallelPoint, PlaneAngle, Plane3P, AxisSys, Plane2L, PlanePL, PlanePointNormal, PlaneMid, PlaneCurve, PlaneNormalCurve, PlaneTangent, PlaneEquation, PlaneMean,
];
/// B505: um comando por elemento resultante. Cada lista é o "Tipo" do painel daquele elemento; o que
/// produz o elemento a partir de outros (interseção, projeção, extração, junção) fica nas operações.
pub const POINTS: [GeoKind; 8] = [PtCoords, PtOnCurve, PtOnPlane, PtOnSurface, PtCenter, PtTangent, PtBetween, PtOffset];
pub const LINES: [GeoKind; 9] = [LinePts, LineDir, LineAngle, LineTangent, LineNormal, LinePlanes, LineBisector, LineAxis, Polyline];
pub const CURVES: [GeoKind; 11] = [Circle, Circle3, Conic, Spline, SplineControl, Connect, Corner, Helix, Spiral, Spine, CurveParallel];
pub const SURFACES: [GeoKind; 14] = [SurfExtrude, SurfRevolve, SurfSphere, SurfCylinder, SurfOffset, SurfSweep, SurfSweepX, SurfTube, SurfLoft, SurfRuled, SurfBlend, SurfConnect, SurfFill, SurfPolos];
/// B505: operações à parte. O resultado pode ter vários pedaços (perto, longe ou extrair todos).
pub const INTERSECOES: [GeoKind; 4] = [PtCurvePlane, PtCurveCurve, CurveIntersect, CurveCombine];
pub const PROJECOES: [GeoKind; 4] = [CurveProject, CurveProjSurf, PtProject, PtProjectCurve];
pub const EXTRACOES: [GeoKind; 4] = [CurveCopy, SurfExtract, OpMulti, OpBoundary];
pub const JUNCOES: [GeoKind; 3] = [CurveJoin, OpJoin, OpHeal];
pub const ANALISES: [GeoKind; 3] = [AnConexao, AnDesvio, AnPente];
/// Operações sobre superfícies (resultado é superfície). Dividir e aparar antigos abrem aqui.
pub const OPERATIONS: [GeoKind; 8] = [OpCut, SurfFilletSS, SurfEdgeFillet, OpPart, OpUntrim, OpExtrapolate, OpSplit, OpTrim];
/// Transformações de qualquer elemento (ponto, curva, plano, superfície).
pub const TRANSFORMS: [GeoKind; 4] = [XfTranslate, XfRotate, XfMirror, XfScale];
/// B505: todas as listas, para conferir que cada tipo mora em uma só.
pub const FAMILIAS: [&[GeoKind]; 12] = [&PLANES, &POINTS, &LINES, &CURVES, &SURFACES, &INTERSECOES, &PROJECOES, &EXTRACOES, &JUNCOES, &ANALISES, &OPERATIONS, &TRANSFORMS];

impl GeoKind {
    /// (ícone, nome curto, descrição breve, descrição avançada)
    pub fn info(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            PlaneOffset => ("plano_deslocado", "Deslocado", "Plano deslocado de um plano ou face", "Paralelo ao plano (ou face) selecionado, a uma distância que aceita expressão."),
            PlaneParallelPoint => ("plano_paralelo_ponto", "Paralelo/ponto", "Paralelo passando por um ponto", "Paralelo a um plano ou face, passando exatamente pelo ponto escolhido (vértice ou ponto de referência)."),
            PlaneAngle => ("plano_angulo", "Ângulo/normal", "Plano por ângulo ou normal", "Gira o plano base em torno de um eixo ou linha. 90° deixa o plano normal ao base."),
            Plane3P => ("plano_3pontos", "3 pontos", "Plano por três pontos", "Passa por três pontos não colineares (vértices ou pontos de referência)."),
            AxisSys => ("plano_ponto_normal", "Sistema de eixos", "Sistema de eixos", "Origem e direções de X e Z. Serve de referência onde um plano serve, inclusive na montagem."),
            Plane2L => ("plano_2linhas", "2 linhas", "Plano por duas linhas", "Definido por duas linhas coplanares (concorrentes ou paralelas)."),
            PlanePL => ("plano_ponto_linha", "Ponto e linha", "Plano por ponto e linha", "Passa por um ponto e contém uma linha de referência ou aresta."),
            PlaneCurve => ("plano_curva", "Curva planar", "Plano de uma curva planar", "Contém uma curva aberta ou fechada que esteja num único plano (aresta, círculo, spline…)."),
            PlaneNormalCurve => ("plano_normal_curva", "Normal à curva", "Plano normal a uma curva", "Perpendicular à curva num ponto dela, por distância ou proporção do comprimento."),
            PlaneTangent => ("plano_tangente", "Tangente", "Plano tangente a uma superfície", "Tangente à face (ou plano) no ponto escolhido, projetado sobre ela."),
            PlaneEquation => ("plano_equacao", "Equação", "Plano pela equação Ax+By+Cz=D", "Coeficientes aceitam expressões e parâmetros."),
            PlaneMean => ("plano_medio", "Médio", "Plano médio por pontos", "Plano de melhor ajuste (mínimos quadrados) por três ou mais pontos."),
            PtCoords => ("ponto_coord", "Coordenadas", "Ponto por coordenadas", "X, Y, Z na Origem, ou u, v e altura num plano de referência."),
            PtOnCurve => ("ponto_curva", "Na curva", "Ponto sobre a curva", "Por distância ou proporção a partir do início (ou do fim): início, meio e fim com um clique."),
            PtOnPlane => ("ponto_plano", "No plano", "Ponto sobre o plano", "Nas coordenadas (u, v) do plano."),
            PtOnSurface => ("ponto_superficie", "Na superfície", "Ponto sobre a superfície", "Nasce no centro da face e acompanha a face; (u, v) desloca no plano tangente."),
            PtCenter => ("ponto_centro", "Centro", "Centro de círculo/arco", "Centro de um círculo, arco ou aresta circular."),
            PtTangent => ("ponto_tangente", "Tangente", "Ponto tangente na curva", "Ponto de uma curva planar onde a tangente é paralela à direção escolhida (dois extremos)."),
            PtBetween => ("ponto_entre", "Entre", "Ponto entre dois pontos", "Por proporção: 0.5 é o ponto médio."),
            LinePts => ("linha_pontos", "Ponto-ponto", "Linha por dois pontos", "Entre dois pontos, com prolongamento opcional nas pontas."),
            LineDir => ("linha_direcao", "Ponto-direção", "Linha por ponto e direção", "Parte do ponto ao longo de um eixo, linha ou aresta, do início ao fim."),
            LineAngle => ("linha_angulo", "Ângulo/normal", "Linha em ângulo com a curva", "No ponto da curva, girada do ângulo no plano de apoio (90° = normal à curva)."),
            LineTangent => ("linha_tangente", "Tangente", "Linha tangente à curva", "Tangente à curva no ponto mais próximo do ponto escolhido."),
            LineNormal => ("linha_normal", "Normal à sup.", "Linha normal à superfície", "Perpendicular à face ou plano no ponto escolhido."),
            Polyline => ("polilinha3d", "Polilinha", "Polilinha 3D", "Segmentos em série pelos pontos, aberta ou fechada."),
            Circle => ("circulo3d", "Círculo", "Círculo/arco por centro e raio", "No plano escolhido; ângulos de início e fim fazem um arco."),
            Circle3 => ("circulo3p", "Círculo 3P", "Círculo ou arco por 3 pontos", "Passa pelos três pontos; desmarque 'completo' para o arco do 1º ao 3º."),
            Spline => ("spline", "Spline", "Spline por pontos", "Curva livre interpolada pelos pontos (aberta ou fechada)."),
            Helix => ("helice", "Hélice", "Hélice", "Cilíndrica ou cônica: raio, passo, altura, conicidade e sentido."),
            Spiral => ("espiral", "Espiral", "Espiral plana", "Do raio inicial ao final em N voltas, no plano."),
            Conic => ("conica", "Cônica", "Elipse, parábola ou hipérbole", "Cônica no plano, pelo centro e parâmetros a e b."),
            Connect => ("conexao", "Conexão", "Curva de conexão", "Liga as pontas de duas curvas com continuidade G0, G1 (tangente) ou G2 (curvatura)."),
            Corner => ("canto", "Canto", "Canto (concordância)", "Arco tangente entre duas curvas coplanares (linhas, splines, arcos), com raio. Fica a solução mais perto do encontro das curvas."),
            Spine => ("spine", "Spine", "Spine (curva guia)", "Curva normal a uma sequência de planos, para varreduras e multi-seções."),
            PlanePointNormal => ("plano_ponto_normal", "Ponto + normal", "Plano por ponto, normal a uma linha", "Passa pelo ponto e fica perpendicular à linha, aresta ou eixo."),
            PlaneMid => ("plano_meio", "Plano médio", "Plano médio entre dois planos", "No meio de dois planos ou faces planas (paralelos ou não: bissetor)."),
            PtCurvePlane => ("ponto_intersecao", "Curva × plano", "Interseção de curva com plano", "Onde a curva atravessa o plano (escolha a solução quando houver várias)."),
            PtCurveCurve => ("ponto_intersecao_curvas", "Curva × curva", "Interseção de duas curvas", "Onde as curvas se cruzam (ou o ponto médio da menor distância entre elas)."),
            PtProject => ("ponto_projetado", "Projeção", "Ponto projetado em superfície", "Projeção do ponto numa face, superfície ou plano."),
            PtProjectCurve => ("ponto_proj_curva", "Na curva (proj.)", "Ponto projetado numa curva", "Ponto da curva mais próximo do ponto escolhido."),
            PtOffset => ("ponto_deslocado", "Deslocado", "Ponto deslocado", "A partir de outro ponto, ao longo de uma direção, por uma distância."),
            LinePlanes => ("linha_planos", "Planos × plano", "Interseção de dois planos", "Linha comum aos dois planos."),
            LineBisector => ("linha_bissetriz", "Bissetriz", "Bissetriz de duas linhas", "Divide ao meio o ângulo entre duas linhas."),
            LineAxis => ("linha_eixo", "Eixo de face", "Eixo de face cilíndrica/cônica", "Clique numa face cilíndrica ou cônica: a linha é o eixo dela."),
            CurveProject => ("curva_projetada", "Projetada", "Curva projetada num plano", "Cópia achatada da curva sobre o plano."),
            SplineControl => ("spline_controle", "Spline controle", "Spline por polígono de controle", "Os pontos puxam a curva (B-spline) sem que ela passe por eles."),
            CurveJoin => ("curva_juntar", "Juntar curvas", "Juntar curvas (join)", "Une curvas, linhas e arestas que se tocam nas pontas numa curva só. Um contorno fechado e plano serve de perfil para extrusão, revolução, varredura e multi-seções."),
            CurveCopy => ("curva_extraida", "Extraída", "Curva extraída de aresta", "Cópia de uma aresta do modelo como curva de referência."),
            SurfExtract => ("sup_extraida", "Extraída", "Superfície extraída de face", "Cópia de uma face do modelo como superfície de referência."),
            SurfOffset => ("sup_deslocada", "Deslocada", "Superfície deslocada", "Paralela a uma superfície ou face, a uma distância; de um lado ou dos dois, com ligação arredondada ou em cantos vivos."),
            SurfConnect => ("sup_conectar", "Conectar", "Conectar superfícies", "Escolha duas superfícies: as bordas que se olham são ligadas com continuidade G0/G1/G2 a cada uma."),
            SurfSweepX => ("sup_varredura_av", "Varredura+", "Varredura avançada", "Perfil explícito com 1 ou 2 guias (gira e estica junto), reta entre guias ou com ângulo, arco por 3 guias ou raio (soluções), tubo em volta de uma curva e cônica (ρ). Spine opcional e suavização."),
            SurfFilletSS => ("sup_filete", "Filete", "Filete entre superfícies", "Apara uma superfície pela outra (lados escolhidos), junta e arredonda a junta com raio constante ou variável."),
            SurfEdgeFillet => ("sup_filete_aresta", "Filete aresta", "Filete nas arestas da superfície", "Arredonda arestas entre faces de uma superfície juntada; raio constante ou variável do início ao fim."),
            SurfFill => ("sup_preenchida", "Preenchimento", "Preencher contorno", "Superfície que fecha um contorno de curvas."),
            SurfExtrude => ("sup_extrudada", "Extrudada", "Superfície extrudada", "Curva puxada ao longo de uma direção."),
            SurfRevolve => ("sup_revolucao", "Revolução", "Superfície de revolução", "Curva girada em torno de um eixo."),
            SurfPolos => ("sup_polos", "Por polos", "Superfície livre por polos", "Grade de polos que puxam a superfície: arraste um polo ou uma fileira, mude o peso e acrescente fileiras sem mudar a forma."),
            SurfSphere => ("sup_esfera", "Esfera", "Superfície esférica", "Esfera pelo centro e raio (só a superfície, sem volume)."),
            SurfCylinder => ("sup_cilindro", "Cilindro", "Superfície cilíndrica", "Face lateral de um cilindro: ponto, direção, raio e comprimento para cada lado."),
            SurfSweep => ("sup_varredura", "Varredura", "Varredura de perfil explícito", "O perfil (curva) percorre a guia, com Frenet corrigido, orientação fixa ou Frenet."),
            SurfTube => ("sup_tubo", "Tubo", "Varredura circular (tubo)", "Círculo de raio dado, normal à guia, percorrendo-a."),
            SurfRuled => ("sup_regrada", "Regrada", "Superfície regrada", "Faixa reta que sai de curvas ou bordas: na normal da superfície de apoio, na tangente dela ou num vetor."),
            AnConexao => ("an_conexao", "Conexão", "Análise de conexão", "Mede folga, ângulo e diferença de curvatura ao longo da junção de duas superfícies."),
            AnDesvio => ("an_desvio", "Desvio", "Mapa de desvio", "Pinta a primeira superfície pela distância até a segunda, com mínimo, máximo e RMS."),
            AnPente => ("an_pente", "Pente", "Pente de curvatura", "Dentes perpendiculares à curva, do tamanho da curvatura em cada ponto; serve para curvas e arestas."),
            SurfLoft => ("sup_multisecoes", "Multi-seções", "Superfície por seções", "Transição suave entre duas ou mais curvas; com guia, as seções seguem a guia."),
            SurfBlend => ("sup_concordancia", "Concordância", "Concordância entre bordas (blend)", "Liga duas bordas com continuidade G0 (reta), G1 (tangente) ou G2 (curvatura) às superfícies de apoio."),
            OpJoin => ("op_juntar", "Juntar", "Juntar superfícies (join)", "Costura superfícies que se tocam numa só: bordas comuns viram uma."),
            OpHeal => ("op_curar", "Curar", "Curar superfície (heal)", "Fecha frestas até a tolerância e une faces do mesmo suporte, ou refaz tudo como uma face lisa."),
            OpSplit => ("op_dividir", "Dividir", "Dividir superfície (split)", "Corta a superfície por outra superfície ou plano e mantém um lado."),
            OpCut => ("op_aparar", "Aparar e dividir", "Aparar e dividir por região", "Corta a superfície por ferramentas, ou duas superfícies uma pela outra, e você clica nos pedaços que ficam ou saem. A escolha sobrevive quando o modelo muda."),
            OpTrim => ("op_aparar", "Aparar", "Aparar duas superfícies (trim)", "Corta uma pela outra e junta os lados escolhidos de cada uma."),
            OpBoundary => ("op_contorno", "Contorno", "Contorno da superfície", "Curva da borda livre da superfície (escolha qual quando houver várias)."),
            OpMulti => ("op_multi_extrair", "Multi-extração", "Extrair várias faces", "Copia várias faces do modelo como uma superfície só."),
            OpPart => ("op_desmontar", "Desmontar", "Desmontar (uma face)", "Separa uma face de uma superfície composta, pelo número."),
            OpUntrim => ("op_desaparar", "Desaparar", "Desaparar (untrim)", "Devolve a face aos limites naturais do suporte, sem os recortes."),
            OpExtrapolate => ("op_extrapolar", "Extrapolar", "Extrapolar borda", "Prolonga a superfície pela borda mais próxima do ponto, mantendo a tangência."),
            XfTranslate => ("xf_mover", "Mover", "Translação", "Move ponto, curva, plano ou superfície ao longo de uma direção."),
            XfRotate => ("xf_girar", "Girar", "Rotação", "Gira o elemento em torno de um eixo."),
            XfMirror => ("xf_simetria", "Simetria", "Simetria", "Espelha o elemento por um plano."),
            XfScale => ("xf_escala", "Escala", "Escala", "Aumenta ou reduz o elemento a partir de um ponto."),
            CurveIntersect => ("curva_intersecao", "Interseção", "Curva de interseção", "Onde duas superfícies (ou uma superfície e um plano) se cruzam."),
            CurveCombine => ("curva_combinada", "Combinada", "Curva combinada de dois esboços", "A curva 3D que tem a forma de um esboço vista de um lado e a do outro vista do outro: muda junto com eles."),
            CurveProjSurf => ("curva_proj_sup", "Projeção", "Curva projetada na superfície", "Normal (cada ponto vai para o ponto mais próximo) ou ao longo de uma direção."),
            CurveParallel => ("curva_paralela", "Paralela", "Curva paralela", "Desloca a curva sobre um plano ou superfície de apoio, com distância constante ou variando do início ao fim."),
        }
    }

    /// Tipos irmãos (mesma família) para a troca de tipo no painel (B505: o elemento ou a operação).
    pub fn family(self) -> &'static [GeoKind] {
        FAMILIAS.into_iter().find(|f| f.contains(&self)).unwrap_or(&CURVES)
    }

    /// Classe do que o tipo cria (ponto, curva, plano ou superfície).
    pub fn classe(self) -> RefClass {
        self.make(&Seed::default()).class()
    }

    /// Usa um plano como entrada (o plano/face selecionado vira o plano base).
    pub fn uses_plane(self) -> bool {
        matches!(self, PlaneOffset | PlaneParallelPoint | PlaneAngle | PtOnPlane | LineAngle | LineTangent | Circle | Spiral | Conic | Spine | PtCurvePlane | CurveProject | PlaneMid)
    }

    pub fn of(k: &RefKind) -> Option<GeoKind> {
        use RefKind as R;
        Some(match k {
            R::OffsetPlane { .. } => PlaneOffset,
            R::AnglePlane { .. } => PlaneAngle,
            R::FacePlane { .. } => return None,
            R::PlaneParallelPoint { .. } => PlaneParallelPoint,
            R::PlaneThreePoints { .. } => Plane3P,
            R::AxisSystem { .. } => AxisSys,
            R::PlaneTwoLines { .. } => Plane2L,
            R::PlanePointLine { .. } => PlanePL,
            R::PlaneCurve { .. } => PlaneCurve,
            R::PlaneNormalCurve { .. } => PlaneNormalCurve,
            R::PlaneTangentSurface { .. } => PlaneTangent,
            R::PlaneEquation { .. } => PlaneEquation,
            R::PlaneMeanPoints { .. } => PlaneMean,
            R::PointCoords { .. } => PtCoords,
            R::PointOnCurve { .. } => PtOnCurve,
            R::PointOnPlane { .. } => PtOnPlane,
            R::PointOnSurface { .. } => PtOnSurface,
            R::PointCenter { .. } => PtCenter,
            R::PointTangent { .. } => PtTangent,
            R::PointBetween { .. } => PtBetween,
            R::LinePoints { .. } => LinePts,
            R::LineDir { .. } => LineDir,
            R::LineAngle { angle, .. } if angle.trim() == "0" => LineTangent,
            R::LineAngle { .. } => LineAngle,
            R::LineNormalSurface { .. } => LineNormal,
            R::Polyline { .. } => Polyline,
            R::Circle { .. } => Circle,
            R::Circle3 { .. } => Circle3,
            R::Spline { .. } => Spline,
            R::Helix { .. } => Helix,
            R::Spiral { .. } => Spiral,
            R::Conic { .. } => Conic,
            R::Connect { .. } => Connect,
            R::Corner { .. } => Corner,
            R::Spine { .. } => Spine,
            R::PlanePointNormal { .. } => PlanePointNormal,
            R::PlaneMid { .. } => PlaneMid,
            R::PointCurvePlane { .. } => PtCurvePlane,
            R::PointCurveCurve { .. } => PtCurveCurve,
            R::PointProject { .. } => PtProject,
            R::PointProjectCurve { .. } => PtProjectCurve,
            R::PointOffset { .. } => PtOffset,
            R::LinePlanes { .. } => LinePlanes,
            R::LineBisector { .. } => LineBisector,
            R::LineAxis { .. } | R::AxisLine { .. } => LineAxis,
            R::CurveProject { .. } => CurveProject,
            R::SplineControl { .. } => SplineControl,
            R::CurveCopy { .. } | R::CurveExtract { .. } => CurveCopy,
            R::CurveJoin { .. } => CurveJoin,
            R::SurfExtract { .. } => SurfExtract,
            R::SurfOffset { .. } => SurfOffset,
            R::SurfFill { .. } => SurfFill,
            R::SurfExtrude { .. } => SurfExtrude,
            R::SurfRevolve { .. } => SurfRevolve,
            R::SurfPolos { .. } => SurfPolos,
            R::SurfSphere { .. } => SurfSphere,
            R::SurfCylinder { .. } => SurfCylinder,
            R::SurfSweep { profile: SweepProfile::Circle(_), .. } => SurfTube,
            R::SurfSweep { .. } => SurfSweep,
            R::SurfLoft { .. } => SurfLoft,
            R::SurfRuled { .. } => SurfRuled,
            R::SurfCheck { mode, .. } => match mode {
                CheckMode::Conexao => AnConexao,
                CheckMode::Desvio => AnDesvio,
                CheckMode::Pente => AnPente,
            },
            R::SurfBlend { .. } => SurfBlend,
            R::SurfConnect { .. } => SurfConnect,
            R::SurfSweepX { .. } => SurfSweepX,
            R::SurfFillet { .. } => SurfFilletSS,
            R::SurfEdgeFillet { .. } => SurfEdgeFillet,
            R::SurfJoin { .. } => OpJoin,
            R::SurfHeal { .. } => OpHeal,
            R::SurfSplit { .. } => OpSplit,
            R::SurfTrim { .. } => OpTrim,
            R::SurfRegions { .. } => OpCut,
            R::CurveBoundary { .. } => OpBoundary,
            R::SurfMulti { .. } => OpMulti,
            R::SurfPart { .. } => OpPart,
            R::SurfUntrim { .. } => OpUntrim,
            R::SurfExtrapolate { .. } => OpExtrapolate,
            R::GeoTransform { xf, .. } => match xf {
                GeoXform::Translate { .. } => XfTranslate,
                GeoXform::Rotate { .. } => XfRotate,
                GeoXform::Mirror { .. } => XfMirror,
                GeoXform::Scale { .. } => XfScale,
            },
            R::CurveIntersect { .. } => CurveIntersect,
            R::CurveCombine { .. } => CurveCombine,
            R::CurveProjectSurf { .. } => CurveProjSurf,
            R::CurveParallel { .. } => CurveParallel,
            R::Linked { .. } | R::Isolated { .. } => return None,
        })
    }

    /// Cria o elemento com as entradas da seleção (o que faltar recebe um valor padrão editável).
    pub fn make(self, s: &Seed) -> RefKind {
        use RefKind as R;
        // o que não veio da pré-seleção fica "a escolher" e é preenchido pelo próximo clique
        let p = |i: usize| s.points.get(i).copied().unwrap_or_else(crate::slots::point);
        let c = |i: usize| s.curves.get(i).cloned().unwrap_or_else(crate::slots::curve);
        let pl = s.planes.first().copied().unwrap_or_else(crate::slots::plane);
        let sf = s.surface.or_else(|| s.planes.first().map(|p| SurfRef::Plane(*p))).unwrap_or_else(crate::slots::surf);
        let ax = |_def: OriginAxis| s.curves.first().map(axis_of).unwrap_or_else(crate::slots::axis);
        let pts = |min: usize| -> Vec<PointRef> {
            let mut v = s.points.clone();
            while v.len() < min {
                v.push(crate::slots::point());
            }
            v
        };
        let t = |x: &str| x.to_string();
        match self {
            PlaneOffset => R::OffsetPlane { base: pl, offset: t("20") },
            PlaneParallelPoint => R::PlaneParallelPoint { base: pl, point: p(0) },
            PlaneAngle => R::AnglePlane { base: pl, axis: ax(OriginAxis::X), angle: t("30") },
            Plane3P => R::PlaneThreePoints { a: p(0), b: p(1), c: p(2) },
            AxisSys => R::AxisSystem { origin: p(0), x: AxisRef::Origin(OriginAxis::X), z: AxisRef::Origin(OriginAxis::Z) },
            Plane2L => R::PlaneTwoLines { a: c(0), b: c(1) },
            PlanePL => R::PlanePointLine { point: p(0), line: c(0) },
            PlaneCurve => R::PlaneCurve { curve: c(0) },
            PlaneNormalCurve => R::PlaneNormalCurve { curve: c(0), at: OnCurve::Ratio(t("0.5")), reverse: false, point: s.points.first().copied(), project: true },
            PlaneTangent => R::PlaneTangentSurface { surface: sf, point: p(0) },
            PlaneEquation => R::PlaneEquation { a: t("0"), b: t("0"), c: t("1"), d: t("10") },
            PlaneMean => R::PlaneMeanPoints { points: pts(3) },
            PtCoords => R::PointCoords { x: t("0"), y: t("0"), z: t("0"), frame: s.planes.first().copied() },
            PtOnCurve => R::PointOnCurve { curve: c(0), at: OnCurve::Ratio(t("0.5")), reverse: false },
            PtOnPlane => R::PointOnPlane { plane: pl, u: t("0"), v: t("0") },
            PtOnSurface => R::PointOnSurface { surface: sf, u: t("0"), v: t("0"), centro: true },
            PtCenter => R::PointCenter { curve: c(0) },
            PtTangent => R::PointTangent { curve: c(0), dir: AxisRef::Origin(OriginAxis::X), which: 0 },
            PtBetween => R::PointBetween { a: p(0), b: p(1), ratio: t("0.5") },
            LinePts => R::LinePoints { a: p(0), b: p(1), start: t("0"), end: t("0") },
            LineDir => R::LineDir { point: p(0), dir: ax(OriginAxis::Z), start: t("0"), end: t("50") },
            LineAngle => R::LineAngle { curve: c(0), point: p(0), support: pl, angle: t("90"), start: t("0"), end: t("30") },
            LineTangent => R::LineAngle { curve: c(0), point: p(0), support: pl, angle: t("0"), start: t("0"), end: t("30") },
            LineNormal => R::LineNormalSurface { surface: sf, point: p(0), start: t("0"), end: t("30") },
            Polyline => R::Polyline { points: pts(2), closed: false },
            Circle => R::Circle { center: p(0), plane: pl, radius: t("20"), start: t("0"), end: t("360") },
            Circle3 => R::Circle3 { a: p(0), b: p(1), c: p(2), full: true },
            Spline => R::Spline { points: pts(3), closed: false, tangents: vec![] },
            Helix => R::Helix { origin: p(0), axis: ax(OriginAxis::Z), radius: t("10"), pitch: t("5"), height: t("50"), taper: t("0"), left: false },
            Spiral => R::Spiral { center: p(0), plane: pl, r0: t("5"), r1: t("30"), turns: t("3") },
            Conic => R::Conic { center: p(0), plane: pl, kind: ConicKind::Elipse, a: t("30"), b: t("15"), extent: t("40") },
            Connect => R::Connect { a: c(0), a_end: true, b: c(1), b_end: false, cont: Continuity::G1, tension: t("1") },
            Corner => R::Corner { a: c(0), b: c(1), radius: t("5") },
            Spine => R::Spine { planes: if s.planes.len() >= 2 { s.planes.clone() } else { vec![pl, crate::slots::plane()] } },
            PlanePointNormal => R::PlanePointNormal { point: p(0), line: c(0) },
            PlaneMid => R::PlaneMid { a: pl, b: s.planes.get(1).copied().unwrap_or_else(crate::slots::plane) },
            PtCurvePlane => R::PointCurvePlane { curve: c(0), plane: pl, which: 0 },
            PtCurveCurve => R::PointCurveCurve { a: c(0), b: c(1) },
            PtProject => R::PointProject { point: p(0), surface: sf },
            PtProjectCurve => R::PointProjectCurve { point: p(0), curve: c(0) },
            PtOffset => R::PointOffset { point: p(0), dir: ax(OriginAxis::Z), dist: t("10") },
            LinePlanes => R::LinePlanes { a: pl, b: s.planes.get(1).copied().unwrap_or_else(crate::slots::plane), length: t("100") },
            LineBisector => R::LineBisector { a: c(0), b: c(1), length: t("50") },
            LineAxis => R::AxisLine { axis: seed_axis(s), length: String::new() },
            CurveProject => R::CurveProject { curve: c(0), plane: pl },
            SplineControl => R::SplineControl { points: pts(4), closed: false, nurbs: None },
            CurveCopy => R::CurveCopy { curve: c(0), mais: vec![] },
            CurveJoin => R::CurveJoin { curves: if s.curves.len() >= 2 { s.curves.clone() } else { vec![c(0), c(1)] } },
            SurfExtract => match face_da_extracao(s) {
                Some(SurfRef::Face { point, owner, key, .. }) => R::SurfExtract { face: point, owner, prop: Propagation::Nenhuma, complement: false, expected: None, key },
                _ => R::SurfExtract { face: face_pt(s), owner: None, prop: Propagation::Nenhuma, complement: false, expected: None, key: None },
            },
            SurfOffset => R::SurfOffset { surface: sf, dist: t("2"), both: false, join: OffsetJoin::Automatico },
            SurfConnect => {
                let mut k = R::SurfConnect { a: sf, b: crate::slots::surf(), cont: Continuity::G1, tension: t("1"), tension2: None, near: [None; 2] };
                crate::sup_loft::aplicar_apoios(&mut k, s);
                k
            }
            SurfSweepX => R::SurfSweepX { kind: SweepKind::Explicit { profile: c(0), guide1: c(1), guide2: None }, spine: None, solution: 0, smooth: false, sections: t("24") },
            SurfFilletSS => R::SurfFillet { a: sf, b: crate::slots::surf(), flip_a: false, flip_b: false, radius: t("5"), radius2: None },
            SurfEdgeFillet => R::SurfEdgeFillet { surface: sf, edges: edge_mids(s), radius: t("3"), radius2: None },
            SurfFill => R::SurfFill { curves: if s.curves.is_empty() { vec![c(0)] } else { s.curves.clone() }, conds: vec![], points: s.points.clone(), tol: t("0.01") },
            // ADR 0107 (onda 2 e pendências): as curvas escolhidas formam o perfil (lista de origens mistas)
            SurfExtrude => R::SurfExtrude { curve: c(0), dir: AxisRef::Origin(OriginAxis::Z), length: t("30"), length2: t("0"), until: None, until2: None, mais: s.curves.iter().skip(1).cloned().collect() },
            SurfRevolve => R::SurfRevolve { curve: c(0), axis: AxisRef::Origin(OriginAxis::Z), angle: t("360"), angle2: t("0"), mais: s.curves.iter().skip(1).cloned().collect() },
            SurfPolos => crate::polos_ui::grade_inicial(),
            SurfSphere => R::SurfSphere { center: p(0), radius: t("20") },
            SurfCylinder => R::SurfCylinder { point: p(0), dir: ax(OriginAxis::Z), radius: t("10"), start: t("0"), end: t("40") },
            SurfSweep => R::SurfSweep { profile: SweepProfile::Curve(c(0)), spine: c(1), mode: SweepMode::Corrigido, mais: vec![] },
            SurfTube => R::SurfSweep { profile: SweepProfile::Circle(t("5")), spine: c(0), mode: SweepMode::Corrigido, mais: vec![] },
            SurfLoft => R::SurfLoft { sections: if s.curves.len() >= 2 { s.curves.clone() } else { vec![c(0), c(1)] }, guide: None, ruled: false, closed: false, opts: Default::default() },
            SurfBlend => {
                let mut k = R::SurfBlend { a: c(0), sa: None, b: c(1), sb: None, cont: Continuity::G1, tension: t("1"), tension2: None, mais: Default::default() };
                crate::sup_loft::aplicar_apoios(&mut k, s);
                k
            }
            SurfRuled => {
                let mut k = R::SurfRuled { curves: if s.curves.is_empty() { vec![c(0)] } else { s.curves.clone() }, support: s.surface, mode: RuledMode::Normal, dir: AxisRef::Origin(OriginAxis::Z), length: t("20"), flip: false };
                crate::sup_loft::aplicar_apoios(&mut k, s);
                k
            }
            AnConexao => R::SurfCheck { mode: CheckMode::Conexao, a: sf, b: crate::slots::surf(), curve: CurveRef::default(), samples: t("16"), scale: t("1") },
            AnDesvio => R::SurfCheck { mode: CheckMode::Desvio, a: sf, b: crate::slots::surf(), curve: CurveRef::default(), samples: t("2"), scale: t("1") },
            AnPente => R::SurfCheck { mode: CheckMode::Pente, a: SurfRef::default(), b: SurfRef::default(), curve: c(0), samples: t("64"), scale: t("200") },
            // só curvas: a junção é uma curva; com faces, as curvas entram ao lado delas
            OpJoin if s.surface.is_none() && !s.curves.is_empty() => R::CurveJoin { curves: s.curves.clone() },
            OpJoin => R::SurfJoin { items: vec![sf], tol: t("0.01"), curves: s.curves.clone() },
            OpHeal => R::SurfHeal { surface: sf, tol: t("0.1"), suavizar: false },
            OpSplit => R::SurfSplit { surface: sf, tool: crate::slots::surf(), flip: false, more: vec![], curve: None, more_flip: vec![] },
            OpTrim => R::SurfTrim { a: sf, b: crate::slots::surf(), flip_a: false, flip_b: false },
            OpCut => R::SurfRegions { surface: sf, tools: vec![crate::slots::surf()], curve: None, mutual: false, remove: true, extend: false, marks: vec![] },
            OpBoundary => R::CurveBoundary { surface: sf, which: 0, prop: Propagation::Nenhuma, near: None, expected: None },
            OpMulti => R::SurfMulti { faces: vec![face_pt(s)], keys: vec![if let Some(SurfRef::Face { key, .. }) = s.surface { key } else { None }] },
            OpPart => R::SurfPart { surface: sf, index: 0 },
            OpUntrim => R::SurfUntrim { surface: sf },
            OpExtrapolate => R::SurfExtrapolate { surface: sf, near: p(0), length: t("10"), curvature: false, more: s.points.iter().skip(1).copied().collect(), edges: s.curves.clone(), until: None, normal_edge: false, tangent_prop: false },
            XfTranslate | XfRotate | XfMirror | XfScale => {
                let (source, class) = source_of(s);
                let xf = match self {
                    XfTranslate => GeoXform::Translate { dir: AxisRef::Origin(OriginAxis::X), dist: t("20") },
                    XfRotate => GeoXform::Rotate { axis: AxisRef::Origin(OriginAxis::Z), angle: t("45") },
                    XfMirror => GeoXform::Mirror { plane: PlaneRef::Origin(OriginPlane::YZ) },
                    _ => GeoXform::Scale { center: PointRef::Origin, factor: t("2") },
                };
                R::GeoTransform { source, class, xf }
            }
            CurveIntersect => R::CurveIntersect { a: sf, b: crate::slots::surf(), which: 0, near: None },
            CurveCombine => R::CurveCombine { a: c(0), b: c(1), which: 0, near: None },
            CurveProjSurf => R::CurveProjectSurf { curve: c(0), surface: sf, dir: None },
            CurveParallel => R::CurveParallel { curve: c(0), support: sf, d1: t("5"), d2: t("5"), flip: false, more: s.curves.iter().skip(1).cloned().collect(), both: false, d_other: String::new() },
        }
    }
}

/// Elemento selecionado a transformar (superfície, curva, ponto ou plano de referência).
fn source_of(s: &Seed) -> (Id, RefClass) {
    if let Some(SurfRef::Ref(id)) = s.surface {
        return (id, RefClass::Surface);
    }
    if let Some(CurveRef::Ref(id)) = s.curves.first() {
        return (*id, RefClass::Curve);
    }
    if let Some(PointRef::Ref(id)) = s.points.first() {
        return (*id, RefClass::Point);
    }
    if let Some(PlaneRef::Datum(id)) = s.planes.first() {
        return (*id, RefClass::Plane);
    }
    (Id(u64::MAX), RefClass::Surface)
}

/// B534: face que a extração usa: a de corpo clicada, ou a de superfície (referência ou forma livre).
pub(crate) fn face_da_extracao(s: &Seed) -> Option<SurfRef> {
    match s.surface {
        Some(f @ SurfRef::Face { .. }) => Some(f),
        _ => s.face_sup,
    }
}

/// Ponto clicado numa face (para eixo de face e superfície extraída).
fn face_pt(s: &Seed) -> [f64; 3] {
    match s.surface {
        Some(SurfRef::Face { point, .. }) => point,
        _ => [0.; 3],
    }
}

/// Eixo tirado da seleção: face, aresta ou dois planos.
fn seed_axis(s: &Seed) -> AxisRef {
    if let [a, b, ..] = s.planes[..] {
        return AxisRef::Planes { a, b };
    }
    if let Some(c) = s.curves.first() {
        return axis_of(c);
    }
    let key = if let Some(SurfRef::Face { key, .. }) = s.surface { key } else { None };
    AxisRef::Face { point: face_pt(s), key }
}

/// Curva usada como eixo.
pub fn axis_of(c: &CurveRef) -> AxisRef {
    match c {
        CurveRef::Axis(a) => AxisRef::Origin(*a),
        CurveRef::Ref(id) => AxisRef::Ref(*id),
        CurveRef::SketchLine { sketch, entity } | CurveRef::SketchCurve { sketch, curve: entity } => AxisRef::SketchLine { sketch: *sketch, entity: *entity },
        CurveRef::Segment { curve, .. } => AxisRef::Ref(*curve),
        CurveRef::BodyEdge { pts, key } => AxisRef::Edge { mid: pts[pts.len() / 2], key: Some(*key) },
        CurveRef::Edge(p) => {
            let (a, b) = (p[0], *p.last().unwrap_or(&p[0]));
            AxisRef::Fixed { origin: a, dir: [b[0] - a[0], b[1] - a[1], b[2] - a[2]] }
        }
    }
}

/// O eixo só pode ser uma linha: círculo, arco e spline do sketch não servem (B608).
pub fn eixo_de(doc: &Document, c: &CurveRef) -> Option<AxisRef> {
    let a = axis_of(c);
    if let AxisRef::SketchLine { sketch, entity } = a {
        let linha = doc.dados_do_sketch(sketch).is_some_and(|s| s.curves.iter().any(|e| e.id == entity && matches!(e.geom, fenkra_core::sketch::Curve::Line { .. })));
        if !linha {
            return None;
        }
    }
    Some(a)
}

/// Entradas atuais de um elemento (para preservá-las ao trocar o tipo).
pub fn inputs_of(k: &RefKind) -> Seed {
    let mut s = Seed::default();
    let mut k = k.clone();
    use RefKind as R;
    match &mut k {
        R::OffsetPlane { base, .. } | R::AnglePlane { base, .. } => s.planes.push(*base),
        R::PlaneParallelPoint { base, point } => {
            s.planes.push(*base);
            s.points.push(*point)
        }
        R::PlaneThreePoints { a, b, c } | R::Circle3 { a, b, c, .. } => s.points.extend([*a, *b, *c]),
        R::AxisSystem { origin, .. } => s.points.push(*origin),
        R::PlaneTwoLines { a, b } | R::Corner { a, b, .. } | R::Connect { a, b, .. } => s.curves.extend([a.clone(), b.clone()]),
        R::PlanePointLine { point, line } => {
            s.points.push(*point);
            s.curves.push(line.clone())
        }
        R::PlaneCurve { curve } | R::PlaneNormalCurve { curve, .. } | R::PointOnCurve { curve, .. } | R::PointCenter { curve } | R::PointTangent { curve, .. } => {
            s.curves.push(curve.clone())
        }
        R::PlaneTangentSurface { surface, point } | R::LineNormalSurface { surface, point, .. } => {
            s.surface = Some(*surface);
            s.points.push(*point)
        }
        R::PlaneMeanPoints { points } | R::Polyline { points, .. } | R::Spline { points, .. } => s.points.extend(points.iter().copied()),
        R::PointCoords { frame, .. } => s.planes.extend(*frame),
        R::PointOnPlane { plane, .. } => s.planes.push(*plane),
        R::PointOnSurface { surface, .. } => s.surface = Some(*surface),
        R::PointBetween { a, b, .. } | R::LinePoints { a, b, .. } => s.points.extend([*a, *b]),
        R::LineDir { point, .. } => s.points.push(*point),
        R::LineAngle { curve, point, support, .. } => {
            s.curves.push(curve.clone());
            s.points.push(*point);
            s.planes.push(*support)
        }
        R::Circle { center, plane, .. } | R::Spiral { center, plane, .. } | R::Conic { center, plane, .. } => {
            s.points.push(*center);
            s.planes.push(*plane)
        }
        R::Helix { origin, .. } => s.points.push(*origin),
        R::Spine { planes } => s.planes.extend(planes.iter().copied()),
        R::PlanePointNormal { point, line } => {
            s.points.push(*point);
            s.curves.push(line.clone())
        }
        R::PlaneMid { a, b } | R::LinePlanes { a, b, .. } => s.planes.extend([*a, *b]),
        R::PointCurvePlane { curve, plane, .. } | R::CurveProject { curve, plane } => {
            s.curves.push(curve.clone());
            s.planes.push(*plane)
        }
        R::PointCurveCurve { a, b } | R::CurveCombine { a, b, .. } | R::LineBisector { a, b, .. } => s.curves.extend([a.clone(), b.clone()]),
        R::PointProject { point, surface } => {
            s.points.push(*point);
            s.surface = Some(*surface)
        }
        R::PointProjectCurve { point, curve } => {
            s.points.push(*point);
            s.curves.push(curve.clone())
        }
        R::PointOffset { point, .. } => s.points.push(*point),
        R::SplineControl { points, .. } => s.points.extend(points.iter().copied()),
        R::CurveExtract { edge: curve, .. } => s.curves.push(curve.clone()),
        R::CurveCopy { curve, mais } | R::SurfRevolve { curve, mais, .. } | R::SurfExtrude { curve, mais, .. } => s.curves.extend(std::iter::once(&*curve).chain(mais.iter()).cloned()),
        R::SurfFill { curves, .. } | R::CurveJoin { curves } => s.curves.extend(curves.iter().cloned()),
        R::SurfOffset { surface, .. } => s.surface = Some(*surface),
        R::SurfSphere { center, .. } => s.points.push(*center),
        R::SurfCylinder { point, .. } => s.points.push(*point),
        R::SurfSweep { profile, spine, mais, .. } => {
            if let SweepProfile::Curve(c) = profile {
                s.curves.push(c.clone());
            }
            // a guia fica na posição de sempre (segunda), para a troca de tipo não confundir perfil e guia
            s.curves.push(spine.clone());
            s.curves.extend(mais.iter().cloned())
        }
        R::SurfLoft { sections, .. } => s.curves.extend(sections.iter().cloned()),
        R::SurfRuled { curves, support, .. } => {
            s.curves.extend(curves.iter().cloned());
            s.surface = *support;
        }
        R::SurfCheck { mode: CheckMode::Pente, curve, .. } => s.curves.push(curve.clone()),
        R::SurfCheck { a, .. } => s.surface = Some(*a),
        R::SurfBlend { a, b, .. } => s.curves.extend([a.clone(), b.clone()]),
        R::SurfJoin { items, curves, .. } => {
            s.surface = items.first().copied();
            s.curves.extend(curves.iter().cloned());
        }
        R::SurfHeal { surface, .. } | R::SurfPart { surface, .. } | R::SurfUntrim { surface } | R::CurveBoundary { surface, .. } => s.surface = Some(*surface),
        R::SurfSplit { surface, tool, .. } => {
            s.surface = Some(*surface);
            if let SurfRef::Plane(p) = tool {
                s.planes.push(*p)
            }
        }
        R::SurfTrim { a, .. } | R::CurveIntersect { a, .. } => s.surface = Some(*a),
        R::SurfRegions { surface, .. } => s.surface = Some(*surface),
        R::SurfExtrapolate { surface, near, .. } => {
            s.surface = Some(*surface);
            s.points.push(*near)
        }
        R::CurveProjectSurf { curve, surface, .. } | R::CurveParallel { curve, support: surface, .. } => {
            s.curves.push(curve.clone());
            s.surface = Some(*surface)
        }
        R::GeoTransform { source, class, .. } => match class {
            RefClass::Surface => s.surface = Some(SurfRef::Ref(*source)),
            RefClass::Curve => s.curves.insert(0, CurveRef::Ref(*source)),
            RefClass::Point => s.points.insert(0, PointRef::Ref(*source)),
            RefClass::Plane => s.planes.insert(0, PlaneRef::Datum(*source)),
        },
        _ => {}
    }
    s
}

// ---------------------------------------------------------------- nomes

pub fn point_name(doc: &Document, p: &PointRef) -> String {
    match p {
        PointRef::Origin => "Origem".into(),
        PointRef::Ref(id) => doc.reference(*id).map(|r| r.name.clone()).or_else(|| crate::slots::label(*id)).unwrap_or_else(crate::ref_nome::perdida),
        // B577: nunca a coordenada no nome; ela se edita nos campos abaixo da caixa
        PointRef::Fixed(_) => tr("Ponto por coordenadas").to_string(),
        // B516: o vértice, o centro e o ponto na face pelo nome da aresta ou da face que eles seguem
        PointRef::Vertex { edge, .. } => format!("{} {}", tr("Vértice de"), crate::ref_nome::aresta(doc, edge)),
        PointRef::Center { edge, .. } => format!("{} {}", tr("Centro de"), crate::ref_nome::aresta(doc, edge)),
        PointRef::OnFace { key, .. } => format!("{} {}", tr("Ponto em"), crate::ref_nome::face(doc, key)),
        PointRef::SketchPoint { sketch, point } => crate::ref_nome::ponto_do_sketch(doc, *sketch, *point),
        PointRef::CurveVertex { curve, index } => format!("{} · {}", doc.name_of(*curve), match index {
            0 => "início".to_string(),
            1 if !matches!(doc.reference(*curve).map(|r| &r.kind), Some(RefKind::Polyline { .. } | RefKind::Spline { .. } | RefKind::SplineControl { .. })) => "fim".to_string(),
            i => format!("vértice {}", i + 1),
        }),
    }
}

pub fn curve_name(doc: &Document, c: &CurveRef) -> String {
    match c {
        CurveRef::Axis(a) => format!("Origem · eixo {a:?}"),
        CurveRef::Ref(id) => doc.reference(*id).map(|r| r.name.clone()).or_else(|| crate::slots::label(*id)).unwrap_or_else(crate::ref_nome::perdida),
        CurveRef::SketchLine { sketch, entity } => doc.nome_no_sketch(*sketch, *entity),
        // B577: polilinha antiga sem chave: o nome da aresta que passa pelo meio dela
        CurveRef::Edge(p) => crate::ref_nome::campo_aresta_no_ponto(doc, p.get(p.len() / 2).copied().unwrap_or_default()),
        CurveRef::BodyEdge { key, .. } => crate::ref_nome::aresta(doc, key),
        CurveRef::SketchCurve { sketch, curve } => doc.nome_no_sketch(*sketch, *curve),
        CurveRef::Segment { curve, index } => format!("{} · trecho {}", doc.name_of(*curve), index + 1),
    }
}

pub(crate) fn surf_name(doc: &Document, s: &SurfRef) -> String {
    match s {
        SurfRef::Plane(p) => plane_ref_name(doc, p),
        SurfRef::Face { key: Some(k), .. } => crate::ref_nome::face(doc, k),
        SurfRef::Face { point, .. } => crate::ref_nome::campo_face_no_ponto(doc, *point),
        SurfRef::Ref(id) => crate::slots::label(*id).unwrap_or_else(|| doc.name_of(*id)),
    }
}

fn fmt(v: f64) -> String {
    crate::app::fmt(v)
}

/// Elementos de uma classe que podem ser usados por `me` (sem ele e sem quem depende dele).
fn candidates(doc: &Document, class: RefClass, me: Id) -> Vec<(Id, String)> {
    let deps = doc.dependents(me);
    let mut v: Vec<(Id, String)> = doc.references.iter().filter(|r| r.kind.class() == class && r.id != me && !deps.contains(&r.id)).map(|r| (r.id, r.name.clone())).collect();
    // B511: a forma livre aberta e convertida é superfície como as de referência
    if class == RefClass::Surface {
        v.extend(doc.features.iter().filter(|f| f.id != me && !deps.contains(&f.id) && matches!(&f.kind, FeatureKind::Forma(fm) if fm.e_superficie())).map(|f| (f.id, f.name.clone())));
    }
    v
}

// ---------------------------------------------------------------- entradas

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let label = tr(label);
    // painel estreito: a opção que não cabe desce inteira, em vez de quebrar letra por letra
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([96., 18.], egui::Label::new(label).truncate());
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        add(ui);
    });
}

pub(crate) fn point_slot(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, p: &mut PointRef, seed: &Seed) {
    let mut lista = |ui: &mut egui::Ui, p: &mut PointRef| {
        let w = largura_da_lista(ui, 1);
        egui::ComboBox::from_id_salt(salt).selected_text(point_name(doc, p)).width(w).truncate().show_ui(ui, |ui| {
            ui.selectable_value(p, PointRef::Origin, tr("Origem"));
            for (id, n) in candidates(doc, RefClass::Point, me) {
                ui.selectable_value(p, PointRef::Ref(id), n);
            }
            if !matches!(p, PointRef::Fixed(_)) && ui.selectable_label(false, tr("Coordenadas fixas…")).clicked() {
                *p = PointRef::Fixed([0.; 3]);
            }
        });
    };
    let menu = |ui: &mut egui::Ui, p: &PointRef| {
        // qualquer campo de ponto: o vértice, o centro ou o ponto de sketch vira um ponto extraído
        if matches!(p, PointRef::Origin | PointRef::Ref(_)) {
            ui.label(RichText::new(tr("Escolha um vértice ou ponto do modelo para extrair.")).weak());
            return;
        }
        if ui.button(tr("Extrair")).clicked() {
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(EXTRACT_POINT_REQ), *p));
            ui.close();
        }
    };
    // o editor de um item de lista fica só com a lista ▾
    if crate::campos::suspenso(ui.ctx()) {
        row(ui, label, |ui| lista(ui, p));
    } else {
        let nome = |p: &PointRef| point_name(doc, p);
        let c = Unico { salt, label, espera: crate::entradas::Espera::Ponto, vazio: Some(crate::slots::point()), nome: &nome, menu: Some(&menu), so_3d: false, doc: None };
        um(ui, c, p, &seed.points, &mut lista);
    }
    if let PointRef::Fixed(q) = p {
        ui.horizontal(|ui| {
            ui.add_space(100.);
            for (i, n) in ["x ", "y ", "z "].iter().enumerate() {
                { let __r = ui.add(crate::ui_ext::dv(&mut q[i]).speed(0.5).prefix(*n)); crate::ui_ext::wheel(ui, &__r, &mut q[i]); __r };
            }
        });
    }
}

pub(crate) fn curve_slot(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, c: &mut CurveRef, seed: &Seed) {
    // B466: aresta ou curva escolhida aparece com o rótulo da lista, não como "Aresta do modelo"
    let nome = |c: &CurveRef| seed.modelo.iter().find(|(_, x)| x == c).map(|(n, _)| n.clone()).unwrap_or_else(|| curve_name(doc, c));
    let mut lista = |ui: &mut egui::Ui, c: &mut CurveRef| {
        let deps = doc.dependents(me);
        let w = largura_da_lista(ui, 1);
        egui::ComboBox::from_id_salt(salt).selected_text(nome(c)).width(w).truncate().show_ui(ui, |ui| {
            for a in [OriginAxis::X, OriginAxis::Y, OriginAxis::Z] {
                ui.selectable_value(c, CurveRef::Axis(a), format!("Origem · eixo {a:?}"));
            }
            for (id, n) in candidates(doc, RefClass::Curve, me) {
                ui.selectable_value(c, CurveRef::Ref(id), n);
            }
            for (n, x) in seed.modelo.iter() {
                if matches!(x, CurveRef::SketchCurve { sketch, .. } if *sketch == me || deps.contains(sketch)) {
                    continue;
                }
                ui.selectable_value(c, x.clone(), n);
            }
        });
    };
    let menu = |ui: &mut egui::Ui, c: &CurveRef| {
        // qualquer campo de curva: a aresta (ou a curva de sketch) vira um elemento Extrair, que
        // passa a ocupar o campo
        if !matches!(c, CurveRef::Edge(_) | CurveRef::BodyEdge { .. } | CurveRef::SketchCurve { .. } | CurveRef::SketchLine { .. }) {
            ui.label(RichText::new(tr("Escolha uma aresta ou curva de sketch para extrair.")).weak());
            return;
        }
        // aresta do modelo também pode levar as vizinhas tangentes; a propagação fica gravada
        let aresta = matches!(c, CurveRef::Edge(_) | CurveRef::BodyEdge { .. });
        for (t, prop) in [("Extrair", Propagation::Nenhuma), ("Extrair com tangência", Propagation::Tangente)] {
            if (prop == Propagation::Nenhuma || aresta) && ui.button(tr(t)).clicked() {
                ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(EXTRACT_CURVE_REQ), (c.clone(), prop)));
                ui.close();
            }
        }
    };
    if crate::campos::suspenso(ui.ctx()) {
        row(ui, label, |ui| lista(ui, c));
        return;
    }
    let cx = Unico { salt, label, espera: crate::entradas::Espera::Curva, vazio: Some(crate::slots::curve()), nome: &nome, menu: Some(&menu), so_3d: false, doc: None };
    um(ui, cx, c, &seed.curves, &mut lista);
}

pub(crate) fn axis_slot(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, a: &mut AxisRef, seed: &Seed) {
    let nome = |a: &AxisRef| match a {
        AxisRef::Origin(x) => format!("Origem · eixo {x:?}"),
        AxisRef::SketchLine { sketch, entity } => doc.nome_no_sketch(*sketch, *entity),
        AxisRef::Ref(id) => crate::slots::label(*id).unwrap_or_else(|| doc.name_of(*id)),
        AxisRef::Fixed { .. } => "Aresta (direção fixa)".into(),
        AxisRef::Face { .. } | AxisRef::Edge { .. } => crate::ref_nome::eixo(doc, a),
        AxisRef::Planes { .. } => tr("Interseção de planos").into(),
    };
    let mut lista = |ui: &mut egui::Ui, a: &mut AxisRef| {
        let w = largura_da_lista(ui, 1);
        egui::ComboBox::from_id_salt(salt).selected_text(nome(a)).width(w).truncate().show_ui(ui, |ui| {
            for x in [OriginAxis::X, OriginAxis::Y, OriginAxis::Z] {
                ui.selectable_value(a, AxisRef::Origin(x), format!("Origem · eixo {x:?}"));
            }
            for (id, n) in candidates(doc, RefClass::Curve, me) {
                ui.selectable_value(a, AxisRef::Ref(id), n);
            }
            for f in &doc.features {
                if let FeatureKind::Sketch(s) = &f.kind {
                    for e in s.data.curves.iter().filter(|e| matches!(e.geom, fenkra_core::sketch::Curve::Line { .. })) {
                        ui.selectable_value(a, AxisRef::SketchLine { sketch: f.id, entity: e.id }, doc.nome_no_sketch(f.id, e.id));
                    }
                }
            }
        });
    };
    let menu = |ui: &mut egui::Ui, a: &AxisRef| {
        // qualquer campo de eixo: a aresta ou o eixo da face viram um elemento, que ocupa o campo
        if !matches!(a, AxisRef::Edge { .. } | AxisRef::Face { .. }) {
            ui.label(RichText::new(tr("Escolha uma aresta ou face do modelo para extrair.")).weak());
            return;
        }
        if ui.button(tr("Extrair")).clicked() {
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(EXTRACT_AXIS_REQ), *a));
            ui.close();
        }
    };
    if crate::campos::suspenso(ui.ctx()) {
        row(ui, label, |ui| lista(ui, a));
        return;
    }
    let clicados: Vec<AxisRef> = seed.curves.iter().map(axis_of).collect();
    let c = Unico { salt, label, espera: crate::entradas::Espera::Eixo, vazio: Some(crate::slots::axis()), nome: &nome, menu: Some(&menu), so_3d: false, doc: None };
    um(ui, c, a, &clicados, &mut lista);
}

pub(crate) fn plane_slot(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, p: &mut PlaneRef, seed: &Seed) {
    if crate::campos::suspenso(ui.ctx()) {
        row(ui, label, |ui| crate::editor::lista_de_planos(ui, salt, doc, p, Some(me)));
        return;
    }
    let nome = |p: &PlaneRef| plane_ref_name(doc, p);
    let c = Unico { salt, label, espera: crate::entradas::Espera::Plano, vazio: Some(crate::slots::plane()), nome: &nome, menu: None, so_3d: false, doc: None };
    um(ui, c, p, &seed.planes, &mut |ui, v| crate::editor::lista_de_planos(ui, salt, doc, v, Some(me)));
}

pub(crate) fn surf_slot(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, s: &mut SurfRef, seed: &Seed) {
    // campo declarado: o rótulo é o do descritor (pendências das ondas 1 e 2)
    let label = crate::contrato::rotulo_no_doc(doc, me, salt, label);
    let mut lista = |ui: &mut egui::Ui, s: &mut SurfRef| {
        let none = PlaneRef::Datum(Id(u64::MAX));
        let mut pl = match s {
            SurfRef::Plane(p) => *p,
            _ => none,
        };
        let mut sref: Option<Id> = None;
        let w = largura_da_lista(ui, 1);
        egui::ComboBox::from_id_salt(salt).selected_text(surf_name(doc, s)).width(w).truncate().show_ui(ui, |ui| {
            for o in [OriginPlane::XY, OriginPlane::XZ, OriginPlane::YZ] {
                ui.selectable_value(&mut pl, PlaneRef::Origin(o), plane_ref_name(doc, &PlaneRef::Origin(o)));
            }
            for (id, n) in candidates(doc, RefClass::Plane, me) {
                ui.selectable_value(&mut pl, PlaneRef::Datum(id), n);
            }
            for (id, n) in candidates(doc, RefClass::Surface, me) {
                if ui.selectable_label(*s == SurfRef::Ref(id), format!("◫ {n}")).clicked() {
                    sref = Some(id);
                }
            }
        });
        if let Some(id) = sref {
            *s = SurfRef::Ref(id);
        } else if pl != none && *s != SurfRef::Plane(pl) {
            *s = SurfRef::Plane(pl);
        }
    };
    let menu = |ui: &mut egui::Ui, s: &SurfRef| {
        // qualquer campo de superfície: a face vira um elemento Extrair, que passa a ocupar o campo
        let SurfRef::Face { point, owner, .. } = *s else {
            ui.label(RichText::new(tr("Escolha uma face para extrair.")).weak());
            return;
        };
        for (t, complement) in [("Extrair", false), ("Extrair complementar", true)] {
            if ui.button(tr(t)).clicked() {
                ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(EXTRACT_REQ), ExtractReq { old: *s, face: point, owner, complement }));
                ui.close();
            }
        }
    };
    if crate::campos::suspenso(ui.ctx()) {
        row(ui, label, |ui| lista(ui, s));
        return;
    }
    let clicados: Vec<SurfRef> = seed.surface.or_else(|| seed.planes.last().map(|p| SurfRef::Plane(*p))).into_iter().collect();
    let c = Unico { salt, label, espera: crate::entradas::Espera::Superficie, vazio: Some(crate::slots::surf()), nome: &|s: &SurfRef| surf_name(doc, s), menu: Some(&menu), so_3d: false, doc: Some(doc) };
    um(ui, c, s, &clicados, &mut lista);
}

/// Pedido do menu de contexto de um campo de superfície: o painel só lê o documento, então quem
/// cria o elemento é o editor, logo depois de desenhar o painel.
#[derive(Clone, Copy)]
pub(crate) struct ExtractReq {
    pub old: SurfRef,
    pub face: [f64; 3],
    pub owner: Option<Id>,
    pub complement: bool,
}
pub(crate) const EXTRACT_REQ: &str = "extrair_do_campo";
/// Mesmo pedido, de um campo de curva: leva a aresta que está no campo.
pub(crate) const EXTRACT_CURVE_REQ: &str = "extrair_curva_do_campo";
/// Mesmo pedido, de um campo de ponto.
pub(crate) const EXTRACT_POINT_REQ: &str = "extrair_ponto_do_campo";
/// Mesmo pedido, de um campo de eixo.
pub(crate) const EXTRACT_AXIS_REQ: &str = "extrair_eixo_do_campo";

/// Troca, em qualquer campo do elemento ou do comando, a referência `old` pela `new`.
pub(crate) fn swap_ref<K: serde::Serialize + serde::de::DeserializeOwned, R: serde::Serialize>(k: &mut K, old: &R, new: &R) {
    fn go(v: &mut serde_json::Value, old: &serde_json::Value, new: &serde_json::Value) {
        if v == old {
            *v = new.clone();
            return;
        }
        match v {
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| go(x, old, new)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|x| go(x, old, new)),
            _ => {}
        }
    }
    let (Ok(mut v), Ok(o), Ok(n)) = (serde_json::to_value(&*k), serde_json::to_value(old), serde_json::to_value(new)) else { return };
    go(&mut v, &o, &n);
    if let Ok(x) = serde_json::from_value(v) {
        *k = x;
    }
}

/// Pontos médios das arestas selecionadas (para filetes de superfície).
fn edge_mids(s: &Seed) -> Vec<[f64; 3]> {
    s.curves
        .iter()
        .filter_map(|c| match c {
            CurveRef::Edge(p) if p.len() >= 2 => {
                let len: f64 = p.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt()).sum();
                let mut acc = 0.;
                for w in p.windows(2) {
                    let l = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt();
                    if acc + l >= len / 2. && l > 0. {
                        let t = (len / 2. - acc) / l;
                        return Some([0, 1, 2].map(|k| w[0][k] + (w[1][k] - w[0][k]) * t));
                    }
                    acc += l;
                }
                p.last().copied()
            }
            _ => None,
        })
        .collect()
}

/// Raio constante ou variável (início → fim).
fn radius_ui(ui: &mut egui::Ui, radius: &mut String, radius2: &mut Option<String>, vars: &HashMap<String, f64>) {
    expr(ui, if radius2.is_some() { "Raio inicial" } else { "Raio" }, radius, vars, "mm");
    let mut var = radius2.is_some();
    if crate::editor::check(ui, &mut var, "raio variável (do início ao fim)").changed() {
        *radius2 = var.then(|| radius.clone());
    }
    if let Some(r2) = radius2 {
        expr(ui, "Raio final", r2, vars, "mm");
    }
}

/// Campo de seleção múltipla (B514): a lista dos escolhidos fica dentro do próprio campo, com um
/// "✖" por item. Quando é o campo ativo, cada clique no 3D acrescenta o elemento clicado (ou ocupa
/// o primeiro item ainda vazio) e clicar de novo num escolhido o tira, sem botão de "+" e sem
/// janela à parte. `vazio` é o marcador de item a escolher (os campos vazios de `slots`): abaixo do
/// mínimo o item tirado volta a ele, e o comando continua pedindo o elemento. `mesmo` diz se dois
/// itens são o mesmo elemento (a face clicada em outro ponto continua sendo a mesma face).
///
/// ADR 0107: este é o widget de sempre, agora uma chamada da caixa universal em árvore
/// (`caixa_arvore::caixa`) sem descritor: sem nós por origem, junção nem validação por tipo. Quem tem
/// descritor usa `bag_contrato`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bag<T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    items: &mut Vec<T>,
    picked: &[T],
    min: usize,
    name: impl Fn(&T) -> String,
    mut edit: impl FnMut(&mut egui::Ui, usize, &mut T),
    blank: impl Fn() -> T,
    vazio: Option<T>,
    mesmo: impl Fn(&T, &T) -> bool,
) {
    let c = crate::caixa_arvore::Caixa { salt, label, min, entrada: None, dono: None, dados: None, clicados: vec![], nome: &name, origem: None, cand: None, blank: &blank, vazio, mesmo: &mesmo, navegar: None, unico: false, sem_lista: false, so_tirar: false, menu: None, espera: None };
    crate::caixa_arvore::caixa(ui, c, items, picked, &mut edit);
}

/// A caixa de seleção de um campo que o comando declara no descritor (`contrato`): ordem, junção,
/// validação e nós por origem vêm dele. `dono` é o comando; `seed` traz o que a seleção atual tem (para
/// recusar o tipo errado com mensagem).
#[allow(clippy::too_many_arguments)]
pub(crate) fn bag_contrato<T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &mut egui::Ui,
    doc: &Document,
    dono: Id,
    seed: &Seed,
    salt: &str,
    label: &str,
    items: &mut Vec<T>,
    picked: &[T],
    min: usize,
    name: impl Fn(&T) -> String,
    origem: Option<&dyn Fn(&T) -> Option<String>>,
    cand: Option<&dyn Fn(&T) -> crate::contrato::Candidato>,
    mut edit: impl FnMut(&mut egui::Ui, usize, &mut T),
    blank: impl Fn() -> T,
    vazio: Option<T>,
    mesmo: impl Fn(&T, &T) -> bool,
) {
    let entrada = crate::contrato::entrada_do_doc(doc, dono, salt);
    let dados = entrada.as_ref().and_then(|e| doc.dados_campo(dono, e.id));
    let c = crate::caixa_arvore::Caixa { salt, label, min, entrada: entrada.as_ref(), dono: Some(dono), dados, clicados: crate::contrato::tipos_clicados(seed), nome: &name, origem, cand, blank: &blank, vazio, mesmo: &mesmo, navegar: Some(doc), unico: false, sem_lista: false, so_tirar: false, menu: None, espera: None };
    crate::caixa_arvore::caixa(ui, c, items, picked, &mut edit);
}

/// Tira o item `i`; abaixo do mínimo ele volta a ser o marcador de vazio (se houver).
pub(crate) fn tirar_da_lista<T: Clone>(items: &mut Vec<T>, i: usize, min: usize, vazio: Option<&T>) {
    if i >= items.len() {
        return;
    }
    if items.len() > min {
        items.remove(i);
    } else if let Some(v) = vazio {
        items[i] = v.clone();
    }
}

/// B514: o que foi clicado entra na lista (no primeiro item vazio, ou no fim); o que já estava sai.
pub(crate) fn alternar_na_lista<T: Clone + PartialEq>(items: &mut Vec<T>, picked: &[T], min: usize, vazio: Option<&T>, mesmo: &impl Fn(&T, &T) -> bool) {
    for x in picked {
        if let Some(k) = items.iter().position(|y| vazio != Some(y) && mesmo(y, x)) {
            tirar_da_lista(items, k, min, vazio);
        } else if let Some(k) = items.iter().position(|y| vazio == Some(y)) {
            items[k] = x.clone();
        } else {
            items.push(x.clone());
        }
    }
}

/// Mesma superfície: a face pela chave (dono e papel) quando há; o resto pela igualdade.
pub(crate) fn mesma_superficie(a: &SurfRef, b: &SurfRef) -> bool {
    match (a, b) {
        (SurfRef::Face { key: Some(x), .. }, SurfRef::Face { key: Some(y), .. }) => x == y,
        _ => a == b,
    }
}

/// Mesma curva: a aresta do corpo pela chave; o resto pela igualdade.
pub(crate) fn mesma_curva(a: &CurveRef, b: &CurveRef) -> bool {
    match (a, b) {
        (CurveRef::BodyEdge { key: x, .. }, CurveRef::BodyEdge { key: y, .. }) => x == y,
        _ => a == b,
    }
}

/// Mesmo ponto: o vértice clicado de novo (posição a menos de 1 µm) ou o mesmo elemento.
pub(crate) fn mesmo_ponto(a: &PointRef, b: &PointRef) -> bool {
    match (a, b) {
        (PointRef::Vertex { point: x, .. }, PointRef::Vertex { point: y, .. }) | (PointRef::Fixed(x), PointRef::Fixed(y)) => (0..3).all(|k| (x[k] - y[k]).abs() < 1e-6),
        _ => a == b,
    }
}

/// De onde a curva vem, para o nó da árvore na caixa: o sketch, o comando que gerou a aresta, o
/// wireframe ou o modelo.
pub(crate) fn origem_da_curva(doc: &Document, c: &CurveRef) -> Option<String> {
    Some(match c {
        CurveRef::SketchCurve { sketch, .. } | CurveRef::SketchLine { sketch, .. } => doc.name_of(*sketch),
        CurveRef::BodyEdge { key, .. } => doc.name_of(key.a.owner),
        CurveRef::Ref(id) if id.a_escolher() => return None,
        CurveRef::Ref(_) | CurveRef::Segment { .. } => tr("Arame").to_string(),
        CurveRef::Edge(_) => tr("Arestas do modelo").to_string(),
        CurveRef::Axis(_) => tr("Origem").to_string(),
    })
}

/// A curva como o validador do campo a vê.
pub(crate) fn candidato_da_curva(doc: &Document, c: &CurveRef) -> crate::contrato::Candidato {
    use crate::contrato::{Candidato, TipoEntrada};
    let (tipo, origem) = match c {
        CurveRef::SketchCurve { sketch, .. } | CurveRef::SketchLine { sketch, .. } => (TipoEntrada::Curva, Some(*sketch)),
        CurveRef::BodyEdge { key, .. } => (TipoEntrada::Aresta, Some(key.a.owner)),
        CurveRef::Edge(_) => (TipoEntrada::Aresta, None),
        _ => (TipoEntrada::Curva, None),
    };
    Candidato { tipo, origem, nome: curve_name(doc, c) }
}

/// De onde a superfície vem, para o nó da árvore na caixa.
pub(crate) fn origem_da_superficie(doc: &Document, s: &SurfRef) -> Option<String> {
    Some(match s {
        SurfRef::Face { owner: Some(o), .. } => doc.name_of(*o),
        SurfRef::Face { .. } => tr("Faces do modelo").to_string(),
        SurfRef::Plane(_) => tr("Planos").to_string(),
        SurfRef::Ref(id) if id.a_escolher() => return None,
        SurfRef::Ref(_) => tr("Superfícies").to_string(),
    })
}

/// A superfície como o validador do campo a vê.
pub(crate) fn candidato_da_superficie(doc: &Document, s: &SurfRef) -> crate::contrato::Candidato {
    use crate::contrato::{Candidato, TipoEntrada};
    let (tipo, origem) = match s {
        SurfRef::Face { owner, .. } => (TipoEntrada::Face, *owner),
        SurfRef::Plane(_) => (TipoEntrada::Plano, None),
        SurfRef::Ref(id) => (TipoEntrada::Superficie, Some(*id)),
    };
    Candidato { tipo, origem, nome: surf_name(doc, s) }
}

/// Lista de curvas (seções), com mínimo de itens.
pub(crate) fn curves_list(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, cs: &mut Vec<CurveRef>, seed: &Seed, min: usize) {
    let plural = match label {
        "Seção" => "Seções".to_string(),
        l => format!("{l}s"),
    };
    bag_contrato(
        ui,
        doc,
        me,
        seed,
        salt,
        &plural,
        cs,
        &seed.curves,
        min,
        |c| curve_name(doc, c),
        Some(&|c: &CurveRef| origem_da_curva(doc, c)),
        Some(&|c: &CurveRef| candidato_da_curva(doc, c)),
        |ui, i, c| curve_slot(ui, &format!("{salt}{i}"), &format!("{label} {}", i + 1), doc, me, c, seed),
        || CurveRef::Axis(OriginAxis::X),
        Some(crate::slots::curve()),
        mesma_curva,
    );
}

/// ADR 0107 (onda 2): a caixa universal de um campo de curvas com rótulo próprio (sem o plural
/// automático de `curves_list`). `vazio` = o item que ocupa o lugar do campo sem escolha.
fn caixa_de_curvas(ui: &mut egui::Ui, salt: &str, label: &str, item: &str, doc: &Document, me: Id, cs: &mut Vec<CurveRef>, seed: &Seed, min: usize) {
    bag_contrato(
        ui,
        doc,
        me,
        seed,
        salt,
        label,
        cs,
        &seed.curves,
        min,
        |c| curve_name(doc, c),
        Some(&|c: &CurveRef| origem_da_curva(doc, c)),
        Some(&|c: &CurveRef| candidato_da_curva(doc, c)),
        |ui, i, c| curve_slot(ui, &format!("{salt}{i}"), &format!("{} {}", tr(item), i + 1), doc, me, c, seed),
        || CurveRef::Axis(OriginAxis::X),
        Some(crate::slots::curve()),
        mesma_curva,
    );
}

/// ADR 0107 (onda 2): campo de **uma** curva pela caixa universal (clique no 3D e na árvore, validação,
/// nó por origem). O clique numa curva nova troca a escolhida, como o slot antigo fazia.
///
/// Pendências das ondas 1 e 2: o rótulo sai do descritor do comando (`Entrada.rotulo`), não do widget.
pub(crate) fn curva_contrato(ui: &mut egui::Ui, salt: &str, doc: &Document, me: Id, c: &mut CurveRef, seed: &Seed) {
    let label = crate::contrato::rotulo_no_doc(doc, me, salt, "Curva");
    let mut v = vec![c.clone()];
    caixa_de_curvas(ui, salt, label, label, doc, me, &mut v, seed, 1);
    *c = trocar_pela_ultima(v);
}

/// O campo de um item só depois da caixa: a curva que entrou por último fica (troca), e a lista vazia
/// volta ao marcador de campo vazio.
fn trocar_pela_ultima(mut v: Vec<CurveRef>) -> CurveRef {
    let vazio = crate::slots::curve();
    v.retain(|x| *x != vazio);
    v.pop().unwrap_or(vazio)
}

/// ADR 0107 (onda 2): o perfil como lista de curvas de origens mistas (sketches, arame, arestas,
/// extrações): `curve` é o primeiro item, as outras ficam em `mais`. A caixa universal mostra todas, com
/// junção na hora e "seguir tangentes"; o cálculo une cada grupo numa curva só antes do kernel.
/// O rótulo e a dica saem do descritor (pendências das ondas 1 e 2).
pub(crate) fn perfil_lista(ui: &mut egui::Ui, salt: &str, doc: &Document, me: Id, curve: &mut CurveRef, mais: &mut Vec<CurveRef>, seed: &Seed) {
    let label = crate::contrato::rotulo_no_doc(doc, me, salt, "Perfil");
    let mut v: Vec<CurveRef> = std::iter::once(curve.clone()).chain(mais.iter().cloned()).collect();
    caixa_de_curvas(ui, salt, label, "Curva", doc, me, &mut v, seed, 1);
    juntar_perfil(v, curve, mais);
}

/// Devolve a lista da caixa aos dois campos do comando (`curve` e `mais`).
pub(crate) fn juntar_perfil(mut v: Vec<CurveRef>, curve: &mut CurveRef, mais: &mut Vec<CurveRef>) {
    if v.is_empty() {
        *curve = crate::slots::curve();
        mais.clear();
        return;
    }
    *curve = v.remove(0);
    *mais = v;
}

/// Lista de superfícies (juntar, preencher fronteiras).
pub(crate) fn surfs_list(ui: &mut egui::Ui, salt: &str, doc: &Document, me: Id, items: &mut Vec<SurfRef>, seed: &Seed) {
    let picked: Vec<SurfRef> = seed.surface.iter().cloned().chain(seed.planes.iter().map(|p| SurfRef::Plane(*p))).collect();
    bag_contrato(
        ui,
        doc,
        me,
        seed,
        salt,
        "Elementos",
        items,
        &picked,
        1,
        |s| surf_name(doc, s),
        Some(&|s: &SurfRef| origem_da_superficie(doc, s)),
        Some(&|s: &SurfRef| candidato_da_superficie(doc, s)),
        |ui, i, s| surf_slot(ui, &format!("{salt}{i}"), &format!("Elemento {}", i + 1), doc, me, s, seed),
        || SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY)),
        Some(crate::slots::surf()),
        mesma_superficie,
    );
}

/// Superfície opcional (apoio da concordância).
fn opt_surf(ui: &mut egui::Ui, salt: &str, label: &str, doc: &Document, me: Id, s: &mut Option<SurfRef>, seed: &Seed) {
    let mut on = s.is_some();
    if ui.checkbox(&mut on, format!("{} {}", tr(label), tr("(tangência)"))).changed() {
        *s = on.then(|| seed.surface.unwrap_or(SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY))));
    }
    if let Some(x) = s {
        surf_slot(ui, salt, label, doc, me, x, seed);
    }
}

pub(crate) fn points_list(ui: &mut egui::Ui, salt: &str, doc: &Document, me: Id, pts: &mut Vec<PointRef>, seed: &Seed, min: usize) {
    bag(
        ui,
        salt,
        "Pontos",
        pts,
        &seed.points,
        min,
        |p| point_name(doc, p),
        |ui, i, p| point_slot(ui, &format!("{salt}{i}"), &format!("Ponto {}", i + 1), doc, me, p, seed),
        || PointRef::Fixed([0.; 3]),
        Some(crate::slots::point()),
        mesmo_ponto,
    );
}

/// Tensão de cada lado. Enquanto os dois são iguais, o segundo campo não guarda nada.
fn tensoes(ui: &mut egui::Ui, t1: &mut String, t2: &mut Option<String>, vars: &HashMap<String, f64>) {
    expr(ui, "Tensão 1", t1, vars, "");
    let mut s = t2.clone().unwrap_or_else(|| t1.clone());
    expr(ui, "Tensão 2", &mut s, vars, "");
    if s != *t1 || t2.is_some() {
        *t2 = Some(s);
    }
}

fn on_curve(ui: &mut egui::Ui, at: &mut OnCurve, vars: &HashMap<String, f64>) {
    row(ui, "Posição", |ui| {
        let is_ratio = matches!(at, OnCurve::Ratio(_));
        if ui.selectable_label(is_ratio, tr("proporção")).clicked() && !is_ratio {
            *at = OnCurve::Ratio("0.5".into());
        }
        if ui.selectable_label(!is_ratio, tr("distância")).clicked() && is_ratio {
            *at = OnCurve::Distance("10".into());
        }
    });
    match at {
        OnCurve::Ratio(e) => {
            expr(ui, "Proporção", e, vars, "0..1");
            ui.horizontal(|ui| {
                ui.add_space(100.);
                for (n, v) in [("Início", "0"), ("Meio", "0.5"), ("Fim", "1")] {
                    if ui.small_button(n).clicked() {
                        *e = v.into();
                    }
                }
            });
        }
        OnCurve::Distance(e) => expr(ui, "Distância", e, vars, "mm"),
    }
    // a ponta de onde se mede troca pelo "⇄ Inverter direção" do fim do painel (`inverter::botoes_ref`)
}

/// Painel de um elemento de geometria de referência.
/// Uma condição de contorno do preenchimento: continuidade, face de apoio e peso.
fn fill_cond_ui(ui: &mut egui::Ui, i: usize, doc: &Document, me: Id, c: &mut FillCond, vars: &HashMap<String, f64>, seed: &Seed) {
    ui.horizontal(|ui| {
        ui.label(tr("Continuidade"));
        for (v, n) in [(Continuity::G0, "G0"), (Continuity::G1, "G1"), (Continuity::G2, "G2")] {
            ui.radio_value(&mut c.cont, v, n);
        }
    });
    if c.cont != Continuity::G0 {
        opt_surf(ui, &format!("g_fs{i}"), "Face de apoio", doc, me, &mut c.support, seed);
        expr(ui, "Peso", &mut c.weight, vars, "");
    }
}

/// Limite por valor ou até um elemento.
#[allow(clippy::too_many_arguments)]
fn limit_ui(ui: &mut egui::Ui, salt: &str, label: &str, value: &mut String, until: &mut Option<SurfRef>, doc: &Document, me: Id, vars: &HashMap<String, f64>, seed: &Seed) {
    let mut to = until.is_some();
    if ui.checkbox(&mut to, format!("{} · {}", tr(label), tr("até elemento"))).changed() {
        *until = to.then(|| seed.surface.unwrap_or_default());
    }
    match until {
        Some(s) => surf_slot(ui, salt, label, doc, me, s, seed),
        None => expr(ui, label, value, vars, "mm"),
    }
}

/// Propagação gravada no elemento. Trocar zera a contagem esperada: a nova vira a referência.
fn prop_ui(ui: &mut egui::Ui, prop: &mut Propagation, expected: &mut Option<u32>) {
    ui.horizontal(|ui| {
        ui.label(tr("Propagação"));
        for (p, t) in [(Propagation::Nenhuma, "nenhuma"), (Propagation::Ponto, "ponto"), (Propagation::Tangente, "tangente"), (Propagation::Completo, "completo")] {
            if ui.radio_value(prop, p, tr(t)).changed() {
                *expected = None;
            }
        }
    });
}

/// Contagem atual e, se mudou, o botão que aceita a nova.
fn count_ui(ui: &mut egui::Ui, note: Option<&fenkra_solidos::RefNote>, expected: &mut Option<u32>) {
    let Some((n, e)) = note.and_then(|x| x.count) else { return };
    ui.label(RichText::new(format!("{}: {n} · {}: {e}", tr("Elementos"), tr("Arestas"))).small());
    if expected.is_some_and(|x| x != n) && ui.button(tr("Aceitar a nova contagem")).clicked() {
        *expected = None;
    }
}

/// O que o cálculo apurou sobre o contorno e a junção.
fn note_ui(ui: &mut egui::Ui, n: &fenkra_solidos::RefNote) {
    if let Some(c) = &n.contour {
        let t = if c.open_ends.is_empty() { format!("{} {}", c.loops, tr("contorno(s) fechado(s)")) } else { format!("{} {}", c.open_ends.len(), tr("ponta(s) aberta(s)")) };
        ui.label(RichText::new(t).small());
        if c.max_gap > 1e-9 {
            ui.label(RichText::new(format!("{}: {} mm", tr("Maior folga"), fmt(c.max_gap))).small());
        }
    }
    if let Some(g) = n.g1_deg {
        ui.label(RichText::new(crate::app::loc(format!("{}: {g:.3}°", tr("Erro de tangência")))).small());
    }
    if let Some(j) = &n.join {
        ui.label(RichText::new(format!("{}: {}", tr("Domínios conexos"), j.domains)).small());
        ui.label(RichText::new(format!("{}: {}", tr("Bordas livres"), j.free_edges)).small());
        ui.label(RichText::new(format!("{}: {} mm", tr("Folga fechada"), fmt(j.closed_gap))).small());
        ui.label(RichText::new(format!("{}: {} mm", tr("Folga aberta"), fmt(j.open_gap))).small());
    }
}

/// B505: tipos que o painel oferece para `k`: os da família que criam a mesma classe. As
/// transformações valem para qualquer classe (a classe vem do elemento de origem).
pub fn tipos_do_painel(k: GeoKind) -> Vec<GeoKind> {
    let fam = k.family();
    if TRANSFORMS.contains(&k) {
        return fam.to_vec();
    }
    let c = k.classe();
    fam.iter().copied().filter(|g| g.classe() == c).collect()
}

pub fn panel(ui: &mut egui::Ui, doc: &Document, r: &mut RefElement, vars: &HashMap<String, f64>, seed: &Seed, error: Option<&str>, note: Option<&fenkra_solidos::RefNote>) {
    let me = r.id;
    let class = r.kind.class();
    let cur = GeoKind::of(&r.kind);
    ui.heading(match class {
        RefClass::Surface => "Superfície de referência",
        RefClass::Plane => "Plano de referência",
        RefClass::Point => "Ponto de referência",
        RefClass::Curve => "Linha / curva de referência",
    });
    crate::sup3d::legenda(ui, &crate::sup3d::de_referencia(&r.kind));
    if let Some(e) = error {
        egui::Frame::NONE.stroke(egui::Stroke::new(1., crate::theme::st_err())).inner_margin(6.).corner_radius(4.).show(ui, |ui| {
            ui.label(RichText::new(format!("✖ {e}")).color(crate::theme::st_err()));
        });
    }
    if let Some(k) = cur {
        section(ui, "Tipo");
        // B505: só os tipos que criam a mesma classe (ponto continua ponto): quem usa o elemento não quebra
        let fam: Vec<GeoKind> = tipos_do_painel(k);
        let opts: Vec<(&str, &str, &str, bool)> = fam.iter().map(|g| {
            let (i, n, b, _) = g.info();
            (i, n, b, *g == k)
        }).collect();
        if let Some(i) = icon_choice(ui, &opts) {
            if fam[i] != k {
                // mantém as entradas atuais; o que faltar vem da seleção
                let mut s = inputs_of(&r.kind);
                s.points.extend(seed.points.iter().copied());
                s.curves.extend(seed.curves.iter().cloned());
                s.planes.extend(seed.planes.iter().copied());
                s.surface = s.surface.or(seed.surface);
                r.kind = fam[i].make(&s);
                crate::elementos::tipo_escolhido(ui.ctx(), fam[i]);
            }
        }
        ui.label(RichText::new(k.info().3).weak().small());
        // B505: repetir pontos é uma função do Ponto (quantidade ou espaçamento ao longo da curva)
        if class == RefClass::Point {
            crate::elementos::botao_repetir(ui, &r.kind, seed);
        }
    }
    section(ui, "Definição");
    if let Some(n) = note {
        note_ui(ui, n);
    }
    use RefKind as R;
    match &mut r.kind {
        R::FacePlane { owner, .. } => {
            let o = owner.map(|o| doc.name_of(o)).unwrap_or_default();
            ui.label(RichText::new(format!("{} {o} {}", tr("Plano da face clicada em"), tr("(fixo nesta versão)"))).weak());
        }
        R::OffsetPlane { base, offset } => {
            plane_slot(ui, "g_base", "Plano base", doc, me, base, seed);
            expr(ui, "Deslocamento", offset, vars, "mm");
        }
        R::AnglePlane { base, axis, angle } => {
            plane_slot(ui, "g_base", "Plano base", doc, me, base, seed);
            axis_slot(ui, "g_eixo", "Eixo", doc, me, axis, seed);
            expr(ui, "Ângulo", angle, vars, "°");
            ui.horizontal(|ui| {
                ui.add_space(100.);
                if ui.small_button(tr("Normal (90°)")).clicked() {
                    *angle = "90".into();
                }
            });
        }
        R::PlaneParallelPoint { base, point } => {
            plane_slot(ui, "g_base", "Paralelo a", doc, me, base, seed);
            point_slot(ui, "g_p", "Passa por", doc, me, point, seed);
        }
        R::AxisSystem { origin, x, z } => {
            point_slot(ui, "g_o", "Origem", doc, me, origin, seed);
            axis_slot(ui, "g_x", "Eixo X", doc, me, x, seed);
            axis_slot(ui, "g_z", "Eixo Z", doc, me, z, seed);
        }
        R::PlaneThreePoints { a, b, c } => {
            point_slot(ui, "g_a", "Ponto 1", doc, me, a, seed);
            point_slot(ui, "g_b", "Ponto 2", doc, me, b, seed);
            point_slot(ui, "g_c", "Ponto 3", doc, me, c, seed);
        }
        R::PlaneTwoLines { a, b } => {
            curve_slot(ui, "g_a", "Linha 1", doc, me, a, seed);
            curve_slot(ui, "g_b", "Linha 2", doc, me, b, seed);
        }
        R::PlanePointLine { point, line } => {
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            curve_slot(ui, "g_l", "Linha", doc, me, line, seed);
        }
        R::PlaneCurve { curve } => curve_slot(ui, "g_c", "Curva planar", doc, me, curve, seed),
        R::PlaneNormalCurve { curve, at, point, project, .. } => {
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
            let mut by_point = point.is_some();
            if ui.checkbox(&mut by_point, tr("Por um ponto")).changed() {
                *point = by_point.then(|| seed.points.first().copied().unwrap_or_default());
            }
            match point {
                Some(p) => {
                    point_slot(ui, "g_pc", "Ponto", doc, me, p, seed);
                    ui.horizontal(|ui| {
                        ui.radio_value(project, false, tr("contido"));
                        ui.radio_value(project, true, tr("projetado"));
                    });
                }
                None => on_curve(ui, at, vars),
            }
        }
        R::AxisLine { axis, length } => {
            axis_slot(ui, "g_ax", "Eixo", doc, me, axis, seed);
            if let Some(SurfRef::Face { point, key, .. }) = seed.surface {
                if ui.button(tr("⊙ Usar a face selecionada")).clicked() {
                    *axis = AxisRef::Face { point, key };
                }
            }
            if let [a, b, ..] = seed.planes[..] {
                if ui.button(tr("Usar os dois planos selecionados")).clicked() {
                    *axis = AxisRef::Planes { a, b };
                }
            }
            expr(ui, "Comprimento", length, vars, "mm");
            ui.label(RichText::new(tr("Vazio: o comprimento natural da face ou da aresta.")).weak().small());
        }
        R::PlaneTangentSurface { surface, point } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
        }
        R::PlaneEquation { a, b, c, d } => {
            expr(ui, "A", a, vars, "");
            expr(ui, "B", b, vars, "");
            expr(ui, "C", c, vars, "");
            expr(ui, "D", d, vars, "mm");
            ui.label(RichText::new(tr("Ax + By + Cz = D (normal = A, B, C)")).weak().small());
        }
        R::PlaneMeanPoints { points } => points_list(ui, "g_pts", doc, me, points, seed, 3),
        R::PointCoords { x, y, z, frame } => {
            let mut local = frame.is_some();
            row(ui, "Sistema", |ui| {
                ui.radio_value(&mut local, false, tr("Origem"));
                ui.radio_value(&mut local, true, tr("Plano"));
            });
            if local != frame.is_some() {
                *frame = if local { Some(seed.planes.first().copied().unwrap_or_default()) } else { None };
            }
            if let Some(f) = frame {
                plane_slot(ui, "g_f", "Plano", doc, me, f, seed);
            }
            let (lx, ly, lz) = if frame.is_some() { ("u", "v", "Altura") } else { ("X", "Y", "Z") };
            expr(ui, lx, x, vars, "mm");
            expr(ui, ly, y, vars, "mm");
            expr(ui, lz, z, vars, "mm");
        }
        R::PointOnCurve { curve, at, .. } => {
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
            on_curve(ui, at, vars);
        }
        R::PointOnPlane { plane, u, v } => {
            plane_slot(ui, "g_pl", "Plano", doc, me, plane, seed);
            expr(ui, "u", u, vars, "mm");
            expr(ui, "v", v, vars, "mm");
        }
        R::PointOnSurface { surface, u, v, centro } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            // B524: partida no centroide da face (padrão) ou no ponto clicado
            let opts = [
                ("ponto_centro", "Centro da face", "Parte do centro de área da face e acompanha a face quando ela muda", *centro),
                ("ponto_superficie", "Ponto clicado", "Parte do ponto onde a face foi clicada", !*centro),
            ];
            if let Some(i) = icon_choice(ui, &opts) {
                *centro = i == 0;
            }
            expr(ui, "u", u, vars, "mm");
            expr(ui, "v", v, vars, "mm");
        }
        R::PointCenter { curve } => curve_slot(ui, "g_c", "Círculo/arco", doc, me, curve, seed),
        R::PointTangent { curve, dir, which } => {
            curve_slot(ui, "g_c", "Curva planar", doc, me, curve, seed);
            axis_slot(ui, "g_d", "Direção", doc, me, dir, seed);
            let _ = which;
            crate::sup3d::dica_de_solucao(ui, note);
        }
        R::PointBetween { a, b, ratio } => {
            point_slot(ui, "g_a", "Ponto 1", doc, me, a, seed);
            point_slot(ui, "g_b", "Ponto 2", doc, me, b, seed);
            expr(ui, "Proporção", ratio, vars, "0..1");
        }
        R::LinePoints { a, b, start, end } => {
            point_slot(ui, "g_a", "Ponto 1", doc, me, a, seed);
            point_slot(ui, "g_b", "Ponto 2", doc, me, b, seed);
            expr(ui, "Prolongar início", start, vars, "mm");
            expr(ui, "Prolongar fim", end, vars, "mm");
        }
        R::LineDir { point, dir, start, end } => {
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            axis_slot(ui, "g_d", "Direção", doc, me, dir, seed);
            expr(ui, "Início", start, vars, "mm");
            expr(ui, "Fim", end, vars, "mm");
        }
        R::LineAngle { curve, point, support, angle, start, end } => {
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            plane_slot(ui, "g_apoio", "Plano de apoio", doc, me, support, seed);
            expr(ui, "Ângulo", angle, vars, "°");
            ui.horizontal(|ui| {
                ui.add_space(100.);
                if ui.small_button(tr("Tangente (0°)")).clicked() {
                    *angle = "0".into();
                }
                if ui.small_button(tr("Normal (90°)")).clicked() {
                    *angle = "90".into();
                }
            });
            expr(ui, "Início", start, vars, "mm");
            expr(ui, "Fim", end, vars, "mm");
        }
        R::LineNormalSurface { surface, point, start, end } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            expr(ui, "Início", start, vars, "mm");
            expr(ui, "Fim", end, vars, "mm");
        }
        R::Polyline { points, closed } | R::Spline { points, closed, .. } => {
            points_list(ui, "g_pts", doc, me, points, seed, 2);
            ui.checkbox(closed, tr("fechada"));
            crate::pontos_csv::painel(ui, me, &mut r.kind);
            crate::sup_spline::painel(ui, me, &mut r.kind, note.map_or(&[], |n| n.pontos.as_slice()));
        }
        R::Circle { center, plane, radius, start, end } => {
            point_slot(ui, "g_c", "Centro", doc, me, center, seed);
            plane_slot(ui, "g_pl", "Plano", doc, me, plane, seed);
            expr(ui, "Raio", radius, vars, "mm");
            expr(ui, "Ângulo inicial", start, vars, "°");
            expr(ui, "Ângulo final", end, vars, "°");
        }
        R::Circle3 { a, b, c, full } => {
            point_slot(ui, "g_a", "Ponto 1", doc, me, a, seed);
            point_slot(ui, "g_b", "Ponto 2", doc, me, b, seed);
            point_slot(ui, "g_c", "Ponto 3", doc, me, c, seed);
            ui.checkbox(full, tr("círculo completo (senão, arco do 1º ao 3º)"));
        }
        R::Helix { origin, axis, radius, pitch, height, taper, left } => {
            point_slot(ui, "g_o", "Origem", doc, me, origin, seed);
            axis_slot(ui, "g_ax", "Eixo", doc, me, axis, seed);
            expr(ui, "Raio", radius, vars, "mm");
            expr(ui, "Passo", pitch, vars, "mm");
            expr(ui, "Altura", height, vars, "mm");
            expr(ui, "Conicidade", taper, vars, "°");
            ui.checkbox(left, tr("sentido anti-horário (à esquerda)"));
        }
        R::Spiral { center, plane, r0, r1, turns } => {
            point_slot(ui, "g_c", "Centro", doc, me, center, seed);
            plane_slot(ui, "g_pl", "Plano", doc, me, plane, seed);
            expr(ui, "Raio inicial", r0, vars, "mm");
            expr(ui, "Raio final", r1, vars, "mm");
            expr(ui, "Voltas", turns, vars, "");
        }
        R::Conic { center, plane, kind, a, b, extent } => {
            row(ui, "Cônica", |ui| {
                ui.radio_value(kind, ConicKind::Elipse, tr("Elipse"));
                ui.radio_value(kind, ConicKind::Parabola, tr("Parábola"));
                ui.radio_value(kind, ConicKind::Hiperbole, tr("Hipérbole"));
            });
            point_slot(ui, "g_c", "Centro", doc, me, center, seed);
            plane_slot(ui, "g_pl", "Plano", doc, me, plane, seed);
            let k = *kind;
            expr(ui, if k == ConicKind::Parabola { "Foco (a)" } else { "a" }, a, vars, "mm");
            if k != ConicKind::Parabola {
                expr(ui, "b", b, vars, "mm");
            }
            if k != ConicKind::Elipse {
                expr(ui, "Extensão", extent, vars, "mm");
            }
        }
        R::Connect { a, a_end, b, b_end, cont, tension } => {
            curve_slot(ui, "g_a", "Curva 1", doc, me, a, seed);
            row(ui, "Ponta", |ui| {
                ui.radio_value(a_end, false, tr("início"));
                ui.radio_value(a_end, true, tr("fim"));
            });
            curve_slot(ui, "g_b", "Curva 2", doc, me, b, seed);
            row(ui, "Ponta", |ui| {
                ui.radio_value(b_end, false, tr("início"));
                ui.radio_value(b_end, true, tr("fim"));
            });
            row(ui, "Continuidade", |ui| {
                ui.radio_value(cont, Continuity::G0, tr("G0 ponto"));
                ui.radio_value(cont, Continuity::G1, tr("G1 tangente"));
                ui.radio_value(cont, Continuity::G2, tr("G2 curvatura"));
                ui.radio_value(cont, Continuity::G3, tr("G3 variação da curvatura"));
            });
            expr(ui, "Tensão", tension, vars, "");
        }
        R::Corner { a, b, radius } => {
            curve_slot(ui, "g_a", "Linha 1", doc, me, a, seed);
            curve_slot(ui, "g_b", "Linha 2", doc, me, b, seed);
            expr(ui, "Raio", radius, vars, "mm");
        }
        R::Spine { planes } => {
            let nome = |p: &PlaneRef| plane_ref_name(doc, p);
            let branco = PlaneRef::default;
            crate::campo_unico::varios(ui, "g_spl", "Planos", crate::contrato::TipoEntrada::Plano, planes, &seed.planes, &nome, Some(&branco), None, true, &mut |ui, i, p| {
                crate::editor::lista_de_planos(ui, &format!("g_spl{i}"), doc, p, Some(me));
            });
            // a espinha precisa de dois planos: tirar abaixo disso deixa o campo pedindo a escolha
            while planes.len() < 2 {
                planes.push(crate::slots::plane());
            }
        }
        R::PlanePointNormal { point, line } => {
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            curve_slot(ui, "g_l", "Normal a", doc, me, line, seed);
        }
        R::PlaneMid { a, b } => {
            plane_slot(ui, "g_a", "Plano 1", doc, me, a, seed);
            plane_slot(ui, "g_b", "Plano 2", doc, me, b, seed);
        }
        R::PointCurvePlane { curve, plane, which } => {
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
            plane_slot(ui, "g_pl", "Plano", doc, me, plane, seed);
            crate::sup3d::dica_de_solucao(ui, note);
            crate::elementos::pedacos_ui(ui, me, note, which, None);
        }
        R::PointCurveCurve { a, b } => {
            curve_slot(ui, "g_a", "Curva 1", doc, me, a, seed);
            curve_slot(ui, "g_b", "Curva 2", doc, me, b, seed);
        }
        R::PointProject { point, surface } => {
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
        }
        R::PointProjectCurve { point, curve } => {
            point_slot(ui, "g_p", "Ponto", doc, me, point, seed);
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
        }
        R::PointOffset { point, dir, dist } => {
            point_slot(ui, "g_p", "A partir de", doc, me, point, seed);
            axis_slot(ui, "g_d", "Direção", doc, me, dir, seed);
            expr(ui, "Distância", dist, vars, "mm");
        }
        R::LinePlanes { a, b, length } => {
            plane_slot(ui, "g_a", "Plano 1", doc, me, a, seed);
            plane_slot(ui, "g_b", "Plano 2", doc, me, b, seed);
            expr(ui, "Comprimento", length, vars, "mm");
        }
        R::LineBisector { a, b, length } => {
            curve_slot(ui, "g_a", "Linha 1", doc, me, a, seed);
            curve_slot(ui, "g_b", "Linha 2", doc, me, b, seed);
            expr(ui, "Comprimento", length, vars, "mm");
        }
        R::SurfExtract { face, owner, prop, complement, expected, key } => {
            // B516: a face pelo nome (dono e papel), não pela coordenada
            // B534: a face pode ser de corpo, de superfície de referência ou de forma livre; o dono vai
            // junto, e a chave faz a extração seguir a face quando o recurso de origem muda
            let nome = crate::ref_nome::campo_face(doc, key.as_ref(), *face);
            let dica = crate::ref_nome::dica_face_em(*face);
            let clicada: Vec<_> = face_da_extracao(seed)
                .and_then(|x| match x {
                    SurfRef::Face { point, owner, key, .. } => Some((point, key, owner)),
                    _ => None,
                })
                .into_iter()
                .collect();
            let mut atual = (*face, *key, *owner);
            let antes = atual;
            crate::campo_unico::do_modelo(ui, "g_face", "Face", crate::entradas::Espera::Face, &mut atual, ([0.; 3], None, None), &clicada, nome, dica);
            if atual != antes {
                (*face, *key, *owner) = atual;
                *expected = None;
            }
            prop_ui(ui, prop, expected);
            if ui.checkbox(complement, tr("Complementar")).on_hover_text(tr("Fica com o resto da forma, e não com o que a propagação alcançou.")).changed() {
                *expected = None;
            }
            count_ui(ui, note, expected);
        }
        R::CurveBoundary { surface, which, prop, near, expected } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            match near {
                Some(p) => {
                    ui.label(RichText::new(format!("{} {}", tr("Borda"), crate::ref_nome::campo_aresta_no_ponto(doc, *p))).small()).on_hover_text(format!("{}: {}", tr("Ponto de referência"), crate::app::p3(*p, 1)));
                    prop_ui(ui, prop, expected);
                    count_ui(ui, note, expected);
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.add_sized([96., 18.], egui::Label::new(tr("Número")));
                        ui.add(crate::ui_ext::dv(which).range(0..=999));
                    });
                }
            }
            let clicada: Vec<Option<[f64; 3]>> = seed.curves.iter().find_map(|c| if let CurveRef::Edge(e) | CurveRef::BodyEdge { pts: e, .. } = c { e.get(e.len() / 2).copied() } else { None }).map(Some).into_iter().collect();
            let nome = near.map_or_else(String::new, |p| crate::ref_nome::campo_aresta_no_ponto(doc, p));
            let dica = tr("Clique numa aresta na viewport.").to_string();
            let antes = *near;
            crate::campo_unico::do_modelo(ui, "g_borda", "Borda", crate::entradas::Espera::Aresta, near, None, &clicada, nome, dica);
            if *near != antes {
                *expected = None;
            }
        }
        R::LineAxis { face } => {
            let clicada: Vec<[f64; 3]> = match seed.surface {
                Some(SurfRef::Face { point, .. }) => vec![point],
                _ => vec![],
            };
            let nome = crate::ref_nome::campo_face(doc, None, *face);
            let dica = crate::ref_nome::dica_face_em(*face);
            crate::campo_unico::do_modelo(ui, "g_face", "Face", crate::entradas::Espera::Face, face, [0.; 3], &clicada, nome, dica);
        }
        R::CurveProject { curve, plane } => {
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
            plane_slot(ui, "g_pl", "No plano", doc, me, plane, seed);
        }
        R::SplineControl { points, closed, nurbs } => {
            points_list(ui, "g_pts", doc, me, points, seed, 3);
            ui.checkbox(closed, tr("fechada"));
            crate::polos_ui::curva(ui, me, points, *closed, nurbs);
            crate::sup_spline::painel(ui, me, &mut r.kind, note.map_or(&[], |n| n.pontos.as_slice()));
        }
        R::CurveCopy { curve, mais } => {
            // B576/ADR 0107 (onda 2): o Extrair de várias curvas mostra todas no campo; o resultado é a
            // cadeia delas, ainda como Extrair
            perfil_lista(ui, "g_c", doc, me, curve, mais, seed);
            if !mais.is_empty() {
                ui.label(RichText::new(tr("As curvas extraídas formam uma cadeia: precisam se tocar nas pontas.")).weak().small());
            }
        }
        R::CurveExtract { edge, prop, expected, .. } => {
            let antes = edge.clone();
            curve_slot(ui, "g_c", "Aresta", doc, me, edge, seed);
            if *edge != antes {
                *expected = None;
            }
            prop_ui(ui, prop, expected);
            ui.label(RichText::new(tr("Tangente: segue as vizinhas sem canto vivo. Ponto: tudo o que se liga pelas pontas, desde que não se ramifique.")).weak().small());
            count_ui(ui, note, expected);
        }
        R::CurveJoin { curves } => {
            curves_list(ui, "g_cj", "Curva", doc, me, curves, seed, 1);
            ui.label(RichText::new(tr("As curvas precisam se tocar nas pontas; a ordem não importa.")).weak().small());
        }
        R::SurfOffset { surface, dist, both, join } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            expr(ui, "Distância", dist, vars, "mm");
            ui.checkbox(both, tr("dos dois lados"));
            row(ui, "Ligação", |ui| {
                ui.radio_value(join, OffsetJoin::Automatico, tr("automática"));
                ui.radio_value(join, OffsetJoin::Arredondado, tr("arredondada"));
                ui.radio_value(join, OffsetJoin::Plano, tr("cantos vivos"));
            });
        }
        R::SurfConnect { a, b, cont, tension, tension2, near } => {
            surf_slot(ui, "g_a", "Superfície 1", doc, me, a, seed);
            surf_slot(ui, "g_b", "Superfície 2", doc, me, b, seed);
            row(ui, "Continuidade", |ui| {
                ui.radio_value(cont, Continuity::G0, tr("G0 ponto"));
                ui.radio_value(cont, Continuity::G1, tr("G1 tangente"));
                ui.radio_value(cont, Continuity::G2, tr("G2 curvatura"));
            });
            if *cont != Continuity::G0 {
                tensoes(ui, tension, tension2, vars);
            }
            ui.label(RichText::new(tr("Valem as bordas de frente uma para a outra. No 3D, clique numa bolinha para trocar de borda.")).weak().small());
            if near.iter().any(Option::is_some) && ui.button(tr("Voltar às bordas deduzidas")).clicked() {
                *near = [None; 2];
            }
        }
        R::SurfSweepX { kind, spine, solution, smooth, sections } => {
            let cur = match kind {
                SweepKind::Explicit { .. } => 0,
                SweepKind::Linear { .. } => 1,
                SweepKind::LinearDir { .. } => 2,
                SweepKind::Circle3 { .. } => 3,
                SweepKind::CircleRadius { .. } => 4,
                SweepKind::CircleCenter { .. } => 5,
                SweepKind::Conic { .. } => 6,
                SweepKind::ConicGuides { .. } => 7,
            };
            let names = ["Perfil explícito", "Reta entre guias", "Reta com ângulo", "Arco por 3 guias", "Arco de raio", "Tubo (centro e raio)", "Cônica", "Cônica por 3 guias"];
            let mut sel = cur;
            row(ui, "Tipo", |ui| {
                egui::ComboBox::from_id_salt("g_swk").selected_text(tr(names[cur])).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut sel, i, tr(n));
                    }
                });
            });
            if sel != cur {
                let gs: Vec<CurveRef> = kind.guides().into_iter().cloned().collect();
                let gi = |i: usize| gs.get(i).cloned().unwrap_or_else(crate::slots::curve);
                *kind = match sel {
                    0 => SweepKind::Explicit { profile: gi(0), guide1: gi(1), guide2: None },
                    1 => SweepKind::Linear { guide1: gi(0), guide2: gi(1) },
                    2 => SweepKind::LinearDir { guide1: gi(0), length: "20".into(), angle: "0".into() },
                    3 => SweepKind::Circle3 { guide1: gi(0), guide2: gi(1), guide3: gi(2) },
                    4 => SweepKind::CircleRadius { guide1: gi(0), guide2: gi(1), radius: "20".into() },
                    5 => SweepKind::CircleCenter { center: gi(0), radius: "5".into() },
                    6 => SweepKind::Conic { guide1: gi(0), guide2: gi(1), height: "10".into(), rho: "0.5".into() },
                    _ => SweepKind::ConicGuides { guide1: gi(0), guide2: gi(1), apex: gi(2), rho: "0.5".into(), radius: String::new() },
                };
                *solution = 0;
            }
            match kind {
                SweepKind::Explicit { profile, guide1, guide2 } => {
                    curve_slot(ui, "g_xp", "Perfil", doc, me, profile, seed);
                    curve_slot(ui, "g_x1", "Guia 1", doc, me, guide1, seed);
                    let mut two = guide2.is_some();
                    if crate::editor::check(ui, &mut two, "segunda guia (gira e estica o perfil)").changed() {
                        *guide2 = two.then(crate::slots::curve);
                    }
                    if let Some(g2) = guide2 {
                        curve_slot(ui, "g_x2", "Guia 2", doc, me, g2, seed);
                    }
                }
                SweepKind::Linear { guide1, guide2 } => {
                    curve_slot(ui, "g_x1", "Guia 1", doc, me, guide1, seed);
                    curve_slot(ui, "g_x2", "Guia 2", doc, me, guide2, seed);
                }
                SweepKind::LinearDir { guide1, length, angle } => {
                    curve_slot(ui, "g_x1", "Guia", doc, me, guide1, seed);
                    expr(ui, "Comprimento", length, vars, "mm");
                    expr(ui, "Ângulo", angle, vars, "°");
                }
                SweepKind::Circle3 { guide1, guide2, guide3 } => {
                    curve_slot(ui, "g_x1", "Guia 1", doc, me, guide1, seed);
                    curve_slot(ui, "g_x2", "Guia 2", doc, me, guide2, seed);
                    curve_slot(ui, "g_x3", "Guia 3", doc, me, guide3, seed);
                }
                SweepKind::CircleRadius { guide1, guide2, radius } => {
                    curve_slot(ui, "g_x1", "Guia 1", doc, me, guide1, seed);
                    curve_slot(ui, "g_x2", "Guia 2", doc, me, guide2, seed);
                    expr(ui, "Raio", radius, vars, "mm");
                }
                SweepKind::CircleCenter { center, radius } => {
                    curve_slot(ui, "g_x1", "Curva de centro", doc, me, center, seed);
                    expr(ui, "Raio", radius, vars, "mm");
                }
                SweepKind::Conic { guide1, guide2, height, rho } => {
                    curve_slot(ui, "g_x1", "Guia 1", doc, me, guide1, seed);
                    curve_slot(ui, "g_x2", "Guia 2", doc, me, guide2, seed);
                    expr(ui, "Altura do ápice", height, vars, "mm");
                    expr(ui, "ρ", rho, vars, "");
                }
                SweepKind::ConicGuides { guide1, guide2, apex, rho, radius } => {
                    curve_slot(ui, "g_x1", "Guia 1", doc, me, guide1, seed);
                    curve_slot(ui, "g_x2", "Guia 2", doc, me, guide2, seed);
                    curve_slot(ui, "g_x3", "Guia do ápice", doc, me, apex, seed);
                    let mut por_raio = !radius.trim().is_empty();
                    if crate::editor::check(ui, &mut por_raio, "ρ pelo raio de curvatura na guia 1 (G2 exato)").changed() {
                        *radius = if por_raio { "10".into() } else { String::new() };
                    }
                    if por_raio {
                        expr(ui, "Raio na guia 1", radius, vars, "mm");
                    } else {
                        expr(ui, "ρ", rho, vars, "");
                    }
                }
            }
            *solution = (*solution).min(fenkra_solidos::geo3d::solucoes_da_varredura(kind) - 1);
            crate::sup3d::dica_de_solucao(ui, note);
            let mut own_spine = spine.is_some();
            if crate::editor::check(ui, &mut own_spine, "spine própria (senão, a primeira guia)").changed() {
                *spine = own_spine.then(crate::slots::curve);
            }
            if let Some(sp) = spine {
                curve_slot(ui, "g_xsp", "Spine", doc, me, sp, seed);
            }
            ui.checkbox(smooth, tr("suavizar a spine"));
            expr(ui, "Seções", sections, vars, "");
            ui.label(RichText::new(tr("As seções ficam em planos normais à spine; as guias são cortadas nesses planos.")).weak().small());
        }
        R::SurfFillet { a, b, radius, radius2, .. } => {
            surf_slot(ui, "g_a", "Superfície 1", doc, me, a, seed);
            surf_slot(ui, "g_b", "Superfície 2", doc, me, b, seed);
            crate::sup3d::dica_de_lado(ui);
            radius_ui(ui, radius, radius2, vars);
            ui.label(RichText::new(tr("As superfícies de entrada ficam ocultas quando o resultado sai; mostre-as de novo pela árvore.")).weak().small());
        }
        R::SurfEdgeFillet { surface, edges, radius, radius2 } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            let picked = edge_mids(seed);
            let nome = |p: &[f64; 3]| crate::ref_nome::campo_aresta_no_ponto(doc, *p);
            crate::campo_unico::varios(ui, "g_ef", "Arestas", crate::contrato::TipoEntrada::Aresta, edges, &picked, &nome, None, None, false, &mut |_, _, _| {});
            radius_ui(ui, radius, radius2, vars);
            ui.label(RichText::new(tr("Arestas entre faces de uma superfície juntada (Juntar). Clique nelas na viewport.")).weak().small());
        }
        R::SurfFill { curves, conds, points, tol } => {
            conds.resize(curves.len(), FillCond::default());
            let antes = curves.clone();
            caixa_de_curvas(ui, "g_fc", "Curvas", "Curva", doc, me, curves, seed, 1);
            // cada condição segue a curva dela quando a lista muda
            if *curves != antes {
                let para = crate::caixa_selecao::onde_foram(&antes, curves, &mesma_curva);
                let mut novas = vec![FillCond::default(); curves.len()];
                for (i, j) in para.iter().enumerate() {
                    if let (Some(j), Some(c)) = (j, conds.get(i)) {
                        novas[*j] = c.clone();
                    }
                }
                *conds = novas;
            }
            for (i, c) in conds.iter_mut().enumerate() {
                ui.label(RichText::new(format!("{} {}", tr("Curva"), i + 1)).strong().small());
                fill_cond_ui(ui, i, doc, me, c, vars, seed);
            }
            if curves.len() > 1 && ui.button(tr("Aplicar a todas")).on_hover_text(tr("Copia a continuidade e o peso da primeira curva para as outras.")).clicked() {
                let (cont, weight) = (conds[0].cont, conds[0].weight.clone());
                for c in conds.iter_mut() {
                    c.cont = cont;
                    c.weight = weight.clone();
                }
            }
            section(ui, "Pontos de passagem");
            points_list(ui, "g_fp", doc, me, points, seed, 0);
            expr(ui, "Tolerância", tol, vars, "mm");
            ui.label(RichText::new(tr("As curvas precisam fechar um contorno.")).weak().small());
        }
        R::SurfExtrude { curve, dir, length, length2, until, until2, mais } => {
            // B562/ADR 0107 (onda 2): irmã da extrusão sólida, com as mesmas seções (Perfil, Extensão) e o
            // mesmo "⇄ Inverter direção" logo abaixo da extensão, ligado à seta do 3D. O perfil é a lista
            // de curvas de origens mistas, com junção na hora (pendências das ondas 1 e 2)
            section(ui, "Perfil");
            perfil_lista(ui, "g_pf", doc, me, curve, mais, seed);
            section(ui, "Extensão");
            limit_ui(ui, "g_l1", "Limite 1", length, until, doc, me, vars, seed);
            limit_ui(ui, "g_l2", "Limite 2", length2, until2, doc, me, vars, seed);
            let mut inv = crate::inverter::extrusao_invertida(length);
            if crate::inverter::botao(ui, &mut inv) {
                crate::inverter::alternar_extrusao(length, length2);
            }
            axis_slot(ui, "g_d", "Direção", doc, me, dir, seed);
            ui.label(RichText::new(tr("Limite 1 no sentido da direção; limite 2 para o outro lado. Inverter troca o sinal dos dois limites.")).weak().small());
        }
        R::SurfRevolve { curve, axis, angle, angle2, mais } => {
            section(ui, "Perfil");
            perfil_lista(ui, "g_pf", doc, me, curve, mais, seed);
            axis_slot(ui, "g_ax", "Eixo", doc, me, axis, seed);
            expr(ui, "Ângulo 1", angle, vars, "°");
            expr(ui, "Ângulo 2", angle2, vars, "°");
        }
        R::SurfPolos { points, grade } => crate::polos_ui::superficie(ui, me, points, grade),
        R::SurfSphere { center, radius } => {
            point_slot(ui, "g_p", "Centro", doc, me, center, seed);
            expr(ui, "Raio", radius, vars, "mm");
        }
        R::SurfCylinder { point, dir, radius, start, end } => {
            point_slot(ui, "g_p", "Ponto do eixo", doc, me, point, seed);
            axis_slot(ui, "g_d", "Direção", doc, me, dir, seed);
            expr(ui, "Raio", radius, vars, "mm");
            expr(ui, "Comprimento 1", end, vars, "mm");
            expr(ui, "Comprimento 2", start, vars, "mm");
            ui.label(RichText::new(tr("Comprimento 1 no sentido da direção; 2 no sentido oposto.")).weak().small());
        }
        R::SurfSweep { profile, spine, mode, mais } => {
            match profile {
                // pendências das ondas 1 e 2: o perfil é a lista de curvas, como na revolução e na extrusão
                SweepProfile::Curve(c) => perfil_lista(ui, "g_pf", doc, me, c, mais, seed),
                SweepProfile::Circle(r) => expr(ui, "Raio do tubo", r, vars, "mm"),
            }
            curva_contrato(ui, "g_sp", doc, me, spine, seed);
            let opts = [
                ("sweep_corrigido", "Corrigido", "Frenet corrigido: acompanha a guia sem torcer", *mode == SweepMode::Corrigido),
                ("sweep_fixo", "Fixo", "O perfil mantém a orientação", *mode == SweepMode::Fixo),
                ("sweep_frenet", "Frenet", "Segue a curvatura (pode torcer)", *mode == SweepMode::Frenet),
            ];
            if let Some(i) = crate::editor::icon_choice(ui, &opts) {
                *mode = [SweepMode::Corrigido, SweepMode::Fixo, SweepMode::Frenet][i];
            }
        }
        R::SurfLoft { sections, guide, ruled, closed, opts } => {
            curves_list(ui, "g_sec", "Seção", doc, me, sections, seed, 2);
            curves_list(ui, "g_gds", "Guia", doc, me, &mut opts.guides, seed, 0);
            if !opts.guides.is_empty() {
                ui.label(RichText::new(tr("A superfície toca todas as guias; cada guia cruza todas as seções.")).weak().small());
            }
            let mut has = guide.is_some();
            if opts.guides.is_empty() && crate::editor::check(ui, &mut has, "seções percorrem um caminho").changed() {
                *guide = has.then(|| seed.curves.last().cloned().unwrap_or(CurveRef::Axis(OriginAxis::Z)));
            }
            if let Some(g) = guide {
                curva_contrato(ui, "g_gd", doc, me, g, seed);
                ui.label(RichText::new(tr("As seções devem cruzar o caminho, na ordem.")).weak().small());
            } else {
                ui.checkbox(ruled, tr("regrada (faces retas entre seções)"));
                ui.checkbox(closed, tr("fechar (volta à primeira seção)"));
            }
            crate::sup_loft::painel_do_loft(ui, sections.len(), opts, *closed, note);
        }
        R::SurfRuled { curves, support, mode, dir, length, .. } => {
            curves_list(ui, "g_rc", "Curva", doc, me, curves, seed, 1);
            let opts = [
                ("sup_regrada", "Normal", "Sai na normal da superfície de apoio", *mode == RuledMode::Normal),
                ("sup_regrada", "Tangente", "Continua a superfície para fora da borda", *mode == RuledMode::Tangente),
                ("sup_regrada", "Vetor", "Sai numa direção fixa", *mode == RuledMode::Vetor),
            ];
            if let Some(i) = crate::editor::icon_choice(ui, &opts) {
                *mode = [RuledMode::Normal, RuledMode::Tangente, RuledMode::Vetor][i];
            }
            if *mode == RuledMode::Vetor {
                axis_slot(ui, "g_rd", "Direção", doc, me, dir, seed);
            } else {
                opt_surf(ui, "g_apoio", "Apoio", doc, me, support, seed);
            }
            expr(ui, "Comprimento", length, vars, "mm");
            crate::sup3d::dica_de_lado(ui);
        }
        R::SurfCheck { mode, a, b, curve, samples, scale } => {
            match mode {
                CheckMode::Pente => {
                    curve_slot(ui, "g_pc", "Curva", doc, me, curve, seed);
                    expr(ui, "Dentes", samples, vars, "");
                    expr(ui, "Escala", scale, vars, "mm · mm");
                }
                CheckMode::Conexao => {
                    surf_slot(ui, "g_a", "Superfície 1", doc, me, a, seed);
                    surf_slot(ui, "g_b", "Superfície 2", doc, me, b, seed);
                    expr(ui, "Amostras por borda", samples, vars, "");
                    expr(ui, "Folga máxima da junção", scale, vars, "mm");
                }
                CheckMode::Desvio => {
                    surf_slot(ui, "g_pintada", "Pintada", doc, me, a, seed);
                    surf_slot(ui, "g_referencia", "Referência", doc, me, b, seed);
                }
            }
            crate::sup_analise::resumo(ui, note.and_then(|n| n.analise.as_ref()));
        }
        R::SurfBlend { a, sa, b, sb, cont, tension, tension2, mais } => {
            let antes = (a.clone(), b.clone());
            curva_contrato(ui, "g_borda1", doc, me, a, seed);
            opt_surf(ui, "g_apoio1", "Apoio 1", doc, me, sa, seed);
            curva_contrato(ui, "g_borda2", doc, me, b, seed);
            opt_surf(ui, "g_apoio2", "Apoio 2", doc, me, sb, seed);
            // borda nova traz o apoio dela
            let apoio = |c: &CurveRef| seed.apoios.iter().find(|(x, _)| x == c).map(|x| x.1);
            if *a != antes.0 {
                *sa = apoio(a).or(*sa);
            }
            if *b != antes.1 {
                *sb = apoio(b).or(*sb);
            }
            // B499: cada lado tem a sua continuidade e a sua tensão
            let mut c = [*cont, mais.cont2.unwrap_or(*cont)];
            let mut t = [tension.clone(), tension2.clone().unwrap_or_else(|| tension.clone())];
            let (c0, t0) = (c, t.clone());
            for k in 0..2 {
                section(ui, ["Lado 1", "Lado 2"][k]);
                let opts = [
                    ("cont_g0", "G0", "Posição: encosta na borda, sem seguir o apoio", c[k] == Continuity::G0),
                    ("cont_g1", "G1", "Tangente à superfície de apoio deste lado", c[k] == Continuity::G1),
                    ("cont_g2", "G2", "Tangente e com a mesma curvatura do apoio deste lado", c[k] == Continuity::G2),
                ];
                if let Some(i) = ui.push_id(("conc_lado", k), |ui| crate::editor::icon_choice(ui, &opts)).inner {
                    c[k] = [Continuity::G0, Continuity::G1, Continuity::G2][i];
                }
                if c[k] != Continuity::G0 {
                    expr(ui, ["Tensão 1", "Tensão 2"][k], &mut t[k], vars, "");
                }
            }
            if c != c0 {
                *cont = c[0];
                mais.cont2 = (c[1] != c[0]).then_some(c[1]);
            }
            if t != t0 {
                let [t1, t2] = t;
                *tension2 = (tension2.is_some() || t2 != t1).then_some(t2);
                *tension = t1;
            }
            section(ui, "Fechamento");
            ui.push_id("conc_inv", |ui| crate::inverter::botao(ui, &mut mais.inverter));
            ui.label(RichText::new(tr("Inverta quando a face sair torcida.")).weak().small());
            let mut ini = if mais.inicio2.is_empty() { "0".to_string() } else { mais.inicio2.clone() };
            expr(ui, "Início da borda 2", &mut ini, vars, "%");
            if ini.trim() != "0" || !mais.inicio2.is_empty() {
                mais.inicio2 = if ini.trim() == "0" { String::new() } else { ini };
            }
            ui.label(RichText::new(tr("Clique nas arestas no 3D: o apoio vem junto. Puxe as setas para a tensão de cada lado.")).weak().small());
        }
        R::SurfJoin { items, tol, curves } => {
            surfs_list(ui, "g_j", doc, me, items, seed);
            curves_list(ui, "g_jc", "Curva", doc, me, curves, seed, 0);
            expr(ui, "Tolerância", tol, vars, "mm");
            ui.label(RichText::new(tr("As superfícies de entrada ficam ocultas quando o resultado sai; mostre-as de novo pela árvore.")).weak().small());
        }
        R::SurfHeal { surface, tol, suavizar } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            row(ui, "Resultado", |ui| {
                ui.radio_value(suavizar, false, tr("fechar frestas"));
                ui.radio_value(suavizar, true, tr("uma face lisa")).on_hover_text(tr("Refaz a superfície como uma face só, sem as arestas internas."));
            });
            expr(ui, "Tolerância", tol, vars, "mm");
            let dica = if *suavizar { "A face lisa se afasta da original no máximo a tolerância; passando disso, o comando avisa quanto falta." } else { "Frestas menores que a tolerância são fechadas." };
            ui.label(RichText::new(tr(dica)).weak().small());
        }
        R::SurfSplit { surface, tool, flip, more, curve, more_flip } => {
            more_flip.resize(more.len(), *flip);
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            surf_slot(ui, "g_t", "Cortar com", doc, me, tool, seed);
            let mut del = None;
            for (i, m) in more.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        surf_slot(ui, &format!("g_tm{i}"), &format!("{} {}", tr("Cortar com"), i + 2), doc, me, m, seed);
                    });
                    if ui.small_button(tr("✖")).clicked() {
                        del = Some(i);
                    }
                });
            }
            if let Some(i) = del {
                more.remove(i);
                more_flip.remove(i);
            }
            if ui.button(tr("+ plano/superfície de corte")).clicked() {
                more.push(crate::slots::surf());
            }
            let mut by_curve = curve.is_some();
            if crate::editor::check(ui, &mut by_curve, "cortar também por uma curva (wireframe) sobre a superfície").changed() {
                *curve = by_curve.then(|| seed.curves.first().cloned().unwrap_or_else(crate::slots::curve));
            }
            if let Some(c) = curve {
                curva_contrato(ui, "g_tc", doc, me, c, seed);
            }
            crate::sup3d::dica_de_lado(ui);
        }
        R::SurfTrim { a, b, .. } => {
            surf_slot(ui, "g_a", "Superfície 1", doc, me, a, seed);
            surf_slot(ui, "g_b", "Superfície 2", doc, me, b, seed);
            crate::sup3d::dica_de_lado(ui);
        }
        R::SurfRegions { surface, tools, curve, mutual, remove, extend, marks } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            let mut del = None;
            for (i, t) in tools.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    surf_slot(ui, &format!("g_tm{i}"), &format!("{} {}", tr("Cortar com"), i + 1), doc, me, t, seed);
                    if i > 0 && ui.small_button(tr("✖")).clicked() {
                        del = Some(i);
                    }
                });
            }
            if let Some(i) = del {
                tools.remove(i);
                // a marca guarda a origem pelo número: o que veio da ferramenta tirada perde o sentido
                marks.retain(|m| m.source as usize != i + 1);
                marks.iter_mut().filter(|m| m.source as usize > i + 1).for_each(|m| m.source -= 1);
            }
            if ui.button(tr("+ plano/superfície de corte")).clicked() {
                tools.push(crate::slots::surf());
            }
            let mut by_curve = curve.is_some();
            if crate::editor::check(ui, &mut by_curve, "cortar também por uma curva (wireframe) sobre a superfície").changed() {
                *curve = by_curve.then(|| seed.curves.first().cloned().unwrap_or_else(crate::slots::curve));
            }
            if let Some(c) = curve {
                curve_slot(ui, "g_tc", "Curva de corte", doc, me, c, seed);
            }
            section(ui, "Modo");
            let modos = [
                ("op_dividir", "Por ferramenta", "Só a superfície é cortada; as ferramentas não mudam", !*mutual),
                ("op_aparar", "Mútuo", "Cada superfície corta as outras, e todas dão pedaços", *mutual),
            ];
            match icon_choice(ui, &modos) {
                Some(0) => {
                    *mutual = false;
                    marks.retain(|m| m.source == 0);
                }
                Some(1) => *mutual = true,
                _ => {}
            }
            section(ui, "Ação");
            let acoes = [
                ("op_remover", "Remover", "O pedaço clicado sai; o resto fica", *remove),
                ("op_adicionar", "Manter", "Só os pedaços clicados ficam", !*remove),
            ];
            match icon_choice(ui, &acoes) {
                Some(0) => *remove = true,
                Some(1) => *remove = false,
                _ => {}
            }
            if let Some(n) = note.filter(|n| !n.regioes.is_empty()) {
                let ficam = n.regioes.iter().filter(|g| g.fica).count();
                ui.label(format!("{} {} · {} {}", n.regioes.len(), tr("pedaços"), ficam, tr("ficam")));
            }
            ui.label(RichText::new(tr("Clique nos pedaços no 3D. O que fica sai cheio; o que sai, translúcido.")).weak().small());
            if !marks.is_empty() && ui.button(tr("Limpar escolhas")).clicked() {
                marks.clear();
            }
            crate::editor::check(ui, extend, "prolongar a ferramenta até atravessar").on_hover_text(tr("A ferramenta curta demais cresce pelo próprio suporte até cortar a superfície inteira."));
        }
        R::SurfPart { surface, index: which } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Número")));
                ui.add(crate::ui_ext::dv(which).range(0..=999));
            });
            ui.label(RichText::new(tr("Quando há várias bordas/faces, escolha qual pelo número (0, 1, 2…).")).weak().small());
        }
        R::SurfMulti { faces, keys } => {
            keys.resize(faces.len(), None);
            let mut del = None;
            for (i, f) in faces.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}. {}", i + 1, crate::ref_nome::campo_face(doc, keys.get(i).and_then(|k| k.as_ref()), *f))).small()).on_hover_text(crate::ref_nome::dica_face_em(*f));
                    if ui.small_button(tr("✖")).clicked() {
                        del = Some(i);
                    }
                });
            }
            if let Some(i) = del {
                if faces.len() > 1 {
                    faces.remove(i);
                    keys.remove(i);
                }
            }
            if let Some(SurfRef::Face { point, key, .. }) = seed.surface {
                if ui.button(tr("+ face selecionada")).clicked() && !faces.contains(&point) {
                    faces.push(point);
                    keys.push(key);
                }
            }
            ui.label(RichText::new(tr("Clique numa face na viewport e use '+ face selecionada'.")).weak().small());
        }
        R::SurfUntrim { surface } => surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed),
        R::SurfExtrapolate { surface, near, length, curvature, more, edges, until, normal_edge, tangent_prop } => {
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            curves_list(ui, "g_eb", "Borda", doc, me, edges, seed, 0);
            // arquivos antigos: sem borda clicada, vale o ponto perto da borda
            if edges.is_empty() {
                point_slot(ui, "g_p", "Perto da borda", doc, me, near, seed);
                if !more.is_empty() || !seed.points.is_empty() {
                    ui.label(RichText::new(tr("Mais bordas (um ponto perto de cada):")).small());
                    points_list(ui, "g_pm", doc, me, more, seed, 0);
                }
            }
            limit_ui(ui, "g_el", "Comprimento", length, until, doc, me, vars, seed);
            ui.label(RichText::new(tr("Comprimento negativo apara a borda.")).weak().small());
            ui.horizontal(|ui| {
                ui.label(tr("Tipo de borda"));
                ui.radio_value(normal_edge, false, tr("tangente às vizinhas"));
                ui.radio_value(normal_edge, true, tr("normal"));
            });
            ui.checkbox(tangent_prop, tr("Propagar por tangência"));
            ui.horizontal(|ui| {
                ui.radio_value(curvature, false, tr("linear (tangente)"));
                ui.radio_value(curvature, true, tr("mesma superfície (curvatura)"));
            });
        }
        R::GeoTransform { source, class, xf } => {
            let deps = doc.dependents(me);
            let candidatos: Vec<(Id, String)> = doc.references.iter().filter(|r| r.id != me && !deps.contains(&r.id)).map(|r| (r.id, r.name.clone())).collect();
            let antes = *source;
            crate::campo_unico::um_de(ui, "g_src", "Elemento", source, &candidatos);
            if *source != antes {
                if let Some(r) = doc.reference(*source) {
                    *class = r.kind.class();
                }
            }
            match xf {
                GeoXform::Translate { dir, dist } => {
                    axis_slot(ui, "g_d", "Direção", doc, me, dir, seed);
                    expr(ui, "Distância", dist, vars, "mm");
                }
                GeoXform::Rotate { axis, angle } => {
                    axis_slot(ui, "g_ax", "Eixo", doc, me, axis, seed);
                    expr(ui, "Ângulo", angle, vars, "°");
                }
                GeoXform::Mirror { plane } => plane_slot(ui, "g_pl", "Plano de simetria", doc, me, plane, seed),
                GeoXform::Scale { center, factor } => {
                    point_slot(ui, "g_c", "Centro", doc, me, center, seed);
                    expr(ui, "Fator", factor, vars, "");
                }
            }
            ui.label(RichText::new(tr("Arraste as setas, arcos e quadrados do manipulador na viewport.")).weak().small());
        }
        R::CurveIntersect { a, b, which, near } => {
            surf_slot(ui, "g_a", "Elemento 1", doc, me, a, seed);
            surf_slot(ui, "g_b", "Elemento 2", doc, me, b, seed);
            crate::sup3d::dica_de_solucao(ui, note);
            crate::elementos::pedacos_ui(ui, me, note, which, Some(&mut *near));
            if near.is_some() {
                ui.label(RichText::new(tr("A solução fica presa à posição no espaço.")).weak().small());
            }
        }
        R::CurveCombine { a, b, which, near } => {
            curve_slot(ui, "g_a", "Curva 1", doc, me, a, seed);
            curve_slot(ui, "g_b", "Curva 2", doc, me, b, seed);
            ui.label(RichText::new(tr("Uma curva de cada esboço, em planos diferentes.")).weak().small());
            crate::sup3d::dica_de_solucao(ui, note);
            crate::elementos::pedacos_ui(ui, me, note, which, Some(&mut *near));
        }
        R::CurveProjectSurf { curve, surface, dir } => {
            curve_slot(ui, "g_c", "Curva", doc, me, curve, seed);
            surf_slot(ui, "g_s", "Superfície", doc, me, surface, seed);
            let opts = [
                ("linha_normal", "Normal", "Cada ponto vai para o ponto mais próximo da superfície", dir.is_none()),
                ("linha_direcao", "Direção", "Projeção ao longo de um vetor", dir.is_some()),
            ];
            match crate::editor::icon_choice(ui, &opts) {
                Some(0) => *dir = None,
                Some(1) if dir.is_none() => *dir = Some(AxisRef::Origin(OriginAxis::Z)),
                _ => {}
            }
            if let Some(a) = dir {
                axis_slot(ui, "g_dir", "Direção", doc, me, a, seed);
            }
        }
        R::CurveParallel { curve, support, d1, d2, flip, more, both, d_other } => {
            curva_contrato(ui, "g_c", doc, me, curve, seed);
            if !more.is_empty() || ui.small_button(tr("+ mais curvas (conjunto)")).clicked() {
                if more.is_empty() {
                    more.push(crate::slots::curve());
                }
                curves_list(ui, "g_cm", "Curva", doc, me, more, seed, 0);
            }
            ui.checkbox(both, tr("dos dois lados (contorno fechado)"));
            if *both {
                row(ui, "Outro lado", |ui| {
                    ui.add(egui::TextEdit::singleline(d_other).desired_width(70.).hint_text(tr("igual")));
                    ui.label("mm");
                });
            }
            surf_slot(ui, "g_apoio", "Apoio", doc, me, support, seed);
            expr(ui, "Distância inicial", d1, vars, "mm");
            expr(ui, "Distância final", d2, vars, "mm");
            crate::sup3d::dica_de_lado(ui);
            ui.label(RichText::new(tr("Distâncias iguais = paralela constante; diferentes = lei linear do início ao fim.")).weak().small());
        }
        R::Linked { ext, .. } => {
            let ext = *ext;
            match doc.external.iter().find(|e| e.id == ext) {
                Some(e) => {
                    ui.label(format!("{} {} · {} '{}'", tr("Vem de"), e.source, tr("publicação"), e.publication));
                    ui.label(RichText::new(format!("{} {}", tr("caminho:"), e.path)).weak().small());
                    let st = link_state_label(e.state);
                    ui.label(RichText::new(st.0).color(st.1));
                    ui.horizontal_wrapped(|ui| link_actions(ui, ext, e.state));
                    ui.label(RichText::new(tr("Congelado: não atualiza com a origem. Desativado: o elemento fica inativo até reativar. Isolar: vira geometria fixa desta peça.")).weak().small());
                }
                None => {
                    ui.label(tr("link perdido"));
                }
            }
        }
        R::Isolated { geo } => {
            ui.label(RichText::new(tr("Cópia isolada de uma publicação (o link foi quebrado): a geometria fica fixa nesta peça.")).weak());
            let k = match geo {
                LinkedGeo::Plane { .. } => "plano",
                LinkedGeo::Point(_) => "ponto",
                LinkedGeo::Curve(_) => "curva",
                LinkedGeo::Surface(_) => "superfície",
                LinkedGeo::Value(_) => "valor",
            };
            ui.label(format!("tipo: {k}"));
        }
    }
    // B562/ADR 0107: o "⇄ Inverter direção" padrão, ligado ao mesmo campo da seta do 3D (a extrusão
    // desenha o dela logo abaixo da extensão, como a extrusão sólida)
    if !matches!(r.kind, R::SurfExtrude { .. }) && !crate::inverter::controles(crate::contrato::Alvo::Ref(&r.kind)).is_empty() {
        section(ui, "Direção");
        crate::inverter::botoes_ref(ui, &mut r.kind);
    }
    ui.add_space(4.);
    ui.label(RichText::new(tr("O campo marcado com ▶ recebe o clique no 3D; clique no nome de outro campo para trocar, Tab passa ao seguinte.")).weak().small());
}

/// Botões de ação de um link (atualizar, congelar, desativar, isolar, religar): mandam (ext, ação)
/// para o app por memória temporária.
pub fn link_actions(ui: &mut egui::Ui, ext: Id, state: LinkState) {
    let send = |ui: &mut egui::Ui, a: u8| ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("fenkra_link_acao"), (ext, a)));
    if ui.button(tr("⟳ Atualizar links")).clicked() {
        send(ui, 0);
        ui.close();
    }
    if ui.button(if state == LinkState::Congelado { tr("Descongelar") } else { tr("❄ Congelar (não atualiza)") }).clicked() {
        send(ui, 1);
        ui.close();
    }
    if ui.button(if state == LinkState::Desativado { tr("▶ Reativar link") } else { tr("⏸ Desativar provisoriamente") }).clicked() {
        send(ui, 2);
        ui.close();
    }
    if ui.button(tr("✂ Isolar (quebrar o link, manter a cópia)")).clicked() {
        send(ui, 3);
        ui.close();
    }
    if ui.button(tr("🔗 Religar… (assistente)")).clicked() {
        send(ui, 4);
        ui.close();
    }
}

pub fn link_state_label(s: LinkState) -> (&'static str, Color32) {
    match s {
        LinkState::Ativo => ("● ativo", Color32::from_rgb(120, 210, 130)),
        LinkState::Congelado => ("❄ congelado", Color32::from_rgb(140, 190, 255)),
        LinkState::Quebrado => ("⚠ quebrado: a origem não publica mais", Color32::from_rgb(255, 150, 120)),
        LinkState::Desativado => ("⏸ desativado provisoriamente", Color32::GRAY),
    }
}

#[cfg(test)]
mod testes_eixo {
    use super::*;

    /// O círculo pré-selecionado não vira eixo ("a linha do eixo não existe mais"); a linha vira.
    #[test]
    fn so_linha_serve_de_eixo() {
        let mut n = 0u64;
        let mut ids = move || {
            n += 1;
            Id(9_000 + n)
        };
        let mut s = fenkra_core::SketchData::default();
        s.add_rect(&mut ids, [0., 0.], [10., 5.], false);
        let linha = s.curves[0].id;
        let centro = s.add_point(&mut ids, 20., 0.);
        s.add_curve(&mut ids, fenkra_core::sketch::Curve::Circle { c: centro, r: 3. }, false);
        let circulo = s.curves.last().unwrap().id;
        let mut d = Document::new("eixo");
        let sketch = d.add_feature(FeatureKind::Sketch(fenkra_core::Sketch { plane: PlaneRef::Origin(fenkra_core::OriginPlane::XY), data: s }));
        assert!(eixo_de(&d, &CurveRef::SketchCurve { sketch, curve: circulo }).is_none());
        assert_eq!(eixo_de(&d, &CurveRef::SketchCurve { sketch, curve: linha }), Some(AxisRef::SketchLine { sketch, entity: linha }));
    }
}
