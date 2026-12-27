// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel Engenharia reversa (B158, B175): da malha ou da nuvem medida até planos, cilindros, cones,
//! esferas, seções no esboço e superfícies NURBS.
//!
//! O painel é livre e encaixável e segue a ordem do trabalho: corpo, limpeza, alinhamento, regiões,
//! ajuste, seção e mapa de desvio. O que muda a malha vira comando na árvore; o que sai dela vira
//! referência, superfície ou esboço comum, com desfazer. As regiões e o mapa são só da tela e somem
//! quando o painel fecha.

use crate::app::{fmt, App};
use crate::i18n::tr;
use crate::picking::Pick;
use crate::render::{push_wide, MeshVertex, Scene};
use crate::simulacao_ui::{fraco, passo};
use crate::sup_analise::{paradas, rampa};
use crate::ui_ext::{dv, largura_lista};
use eframe::egui::{self, Rect, RichText};
use fenkra_core::malha::{MeshCloud, MeshOp, MeshOpKind};
use fenkra_core::{Document, FeatureKind, Id, MeshImport, OriginPlane, PlaneRef};
use fenkra_kernel::Frame;
use fenkra_malha::secao::Linha;
use fenkra_malha::{alinhar, nuvem, secao, Bvh, Malha};
use fenkra_solidos::corpo_malha::{corpos_de_malha, embutir, malha_dos_solidos, CorpoDeMalha};
use fenkra_solidos::reversa::{self, Ajuste, OpcoesRegioes, Regioes, Saida, Tipo, SEM_REGIAO};
use fenkra_solidos::reversa_esboco::secao_para_esboco;
use fenkra_solidos::reversa_nurbs::{self, Nurbs};
use std::cell::RefCell;

/// Acima disto a separação em regiões travaria a janela por muito tempo.
const TETO_ITENS: usize = 400_000;
/// Nuvem grande mostra só uma parte dos pontos pintados.
const TETO_PONTOS: usize = 60_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Clique {
    #[default]
    Nada,
    /// ponto na malha que vai se mover
    De,
    /// ponto de destino
    Para,
    Regiao,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mapa {
    #[default]
    Regioes,
    /// região escolhida contra a forma ajustada
    Ajuste,
    /// malha inteira contra os sólidos da peça
    Solidos,
}

struct Estado {
    aberto: bool,
    demo: bool,
    geracao: u64,
    assinatura: String,
    corpos: Vec<CorpoDeMalha>,
    alvo: Option<Id>,
    clique: Clique,
    limpeza: MeshCloud,
    vizinhos: u32,
    sigma: f64,
    espaco: f64,
    de: Vec<[f64; 3]>,
    para: Vec<[f64; 3]>,
    /// corpo de malha que serve de alvo do encaixe; `None` são os sólidos da peça
    encaixe: Option<Id>,
    opcoes: OpcoesRegioes,
    regioes: Option<Regioes>,
    ajustes: Vec<Option<Result<Ajuste, String>>>,
    sel: Option<usize>,
    tipo: Option<Tipo>,
    tol: f64,
    plano: PlaneRef,
    desloca: f64,
    tol_secao: f64,
    /// corte mostrado no 3D e o plano que o gerou
    corte: Option<(String, Vec<Linha>)>,
    tol_nurbs: f64,
    nurbs: Option<(usize, Nurbs)>,
    mapa: Mapa,
    distancias: Vec<f32>,
    aviso: Option<(String, bool)>,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            aberto: false,
            demo: false,
            geracao: u64::MAX,
            assinatura: String::new(),
            corpos: vec![],
            alvo: None,
            clique: Clique::Nada,
            limpeza: MeshCloud::default(),
            vizinhos: 12,
            sigma: 2.,
            espaco: 1.,
            de: vec![],
            para: vec![],
            encaixe: None,
            opcoes: OpcoesRegioes::default(),
            regioes: None,
            ajustes: vec![],
            sel: None,
            tipo: None,
            tol: 0.05,
            plano: PlaneRef::Origin(OriginPlane::XY),
            desloca: 0.,
            tol_secao: 0.05,
            corte: None,
            tol_nurbs: 0.05,
            nurbs: None,
            mapa: Mapa::Regioes,
            distancias: vec![],
            aviso: None,
        }
    }
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

/// O painel de reconstrução está aberto?
pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

/// Abre o painel.
pub fn abrir() {
    ST.with(|s| s.borrow_mut().aberto = true);
}

/// O que na peça muda os corpos de malha: só isto obriga a buscá-los de novo.
fn assinatura(d: &Document) -> String {
    let mut s = String::new();
    for f in d.features.iter().filter(|f| matches!(f.kind, FeatureKind::MeshImport(_) | FeatureKind::MeshOp(_))) {
        s += &format!("{f:?}");
    }
    if !s.is_empty() {
        s += &format!("{:?}{:?}", d.params, d.collectors.iter().map(|c| (c.id, &c.name)).collect::<Vec<_>>());
    }
    s
}

fn arquivo_novo(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

impl Estado {
    fn corpo(&self) -> Option<&CorpoDeMalha> {
        self.corpos.iter().find(|c| Some(c.coletor) == self.alvo).or(self.corpos.first())
    }

    fn malha(&self) -> Option<&Malha> {
        self.corpo().map(|c| &c.entrada.malha)
    }

    /// Esquece o que dependia da malha anterior.
    fn soltar_calculo(&mut self) {
        self.regioes = None;
        self.ajustes = vec![];
        self.sel = None;
        self.corte = None;
        self.nurbs = None;
        self.distancias = vec![];
        self.mapa = Mapa::Regioes;
    }

    fn avisar(&mut self, r: Result<String, String>) {
        self.aviso = Some(match r {
            Ok(t) => (t, false),
            Err(t) => (t, true),
        });
    }

    fn separar(&mut self) {
        self.soltar_calculo();
        let r = match self.malha() {
            None => Err(tr("Importe uma malha ou uma nuvem primeiro.").to_string()),
            Some(m) if m.tris.len().max(m.pos.len()) > TETO_ITENS => Err(tr("A malha é grande demais para separar aqui. Reduza a nuvem ou decime a malha antes.").to_string()),
            Some(m) => reversa::segmentar(m, &self.opcoes),
        };
        match r {
            Ok(r) => {
                self.ajustes = vec![None; r.itens.len()];
                self.sel = Some(0);
                self.regioes = Some(r);
                self.aviso = None;
            }
            Err(e) => self.avisar(Err(e)),
        }
    }

    fn ajustar(&mut self, i: usize, tipo: Option<Tipo>) {
        let r = self.regioes.as_ref().zip(self.malha()).and_then(|(r, m)| reversa::amostra(m, r, i)).map(|a| reversa::ajustar(&a, tipo));
        if let (Some(r), Some(v)) = (r, self.ajustes.get_mut(i)) {
            *v = Some(r);
        }
    }

    fn escolher(&mut self, i: usize) {
        if self.sel != Some(i) {
            self.sel = Some(i);
            self.nurbs = None;
        }
        self.tipo = None;
        self.medir();
    }

    fn ajuste(&self) -> Option<&Ajuste> {
        self.ajustes.get(self.sel?)?.as_ref()?.as_ref().ok()
    }

    /// Distâncias do mapa de ajuste, uma por vértice da malha.
    fn medir(&mut self) {
        if self.mapa != Mapa::Ajuste {
            return;
        }
        self.distancias = match (self.malha(), self.ajuste()) {
            (Some(m), Some(a)) => m.pos.iter().map(|p| a.forma.distancia(*p).0.abs() as f32).collect(),
            _ => vec![],
        };
    }

    /// Região do ponto clicado no 3D.
    fn regiao_em(&self, p: [f64; 3]) -> Option<usize> {
        let (m, r) = (self.malha()?, self.regioes.as_ref()?);
        let item = if r.nuvem { nuvem::Arvore::nova(&m.pos).vizinhos(p, 1).first()?.1 } else { Bvh::nova(m).mais_proximo(p)?.triangulo };
        let q = *r.de.get(item as usize)?;
        (q != SEM_REGIAO).then_some(q as usize)
    }
}

/// Quadro do plano da seção, já com o deslocamento.
fn quadro(app: &App, st: &Estado) -> Option<Frame> {
    let f = match &st.plano {
        PlaneRef::Origin(p) => fenkra_solidos::origin_frame(*p),
        PlaneRef::Datum(id) => app.result.as_ref()?.planes.iter().find(|p| p.id == Some(*id))?.frame,
    };
    Some(f.offset(st.desloca))
}

fn nome_do_plano(d: &Document, p: &PlaneRef) -> String {
    match p {
        PlaneRef::Origin(OriginPlane::XY) => "XY".into(),
        PlaneRef::Origin(OriginPlane::XZ) => "XZ".into(),
        PlaneRef::Origin(OriginPlane::YZ) => "YZ".into(),
        PlaneRef::Datum(id) => d.name_of(*id),
    }
}

/// Acrescenta uma operação de malha no corpo escolhido, sem mudar o coletor ativo da pessoa.
fn operar(d: &mut Document, alvo: Id, op: MeshOpKind) {
    let ativo = std::mem::replace(&mut d.active_collector, alvo);
    d.add_feature(FeatureKind::MeshOp(MeshOp { op }));
    d.active_collector = ativo;
}

/// Clique no 3D vai para o que está sendo escolhido.
fn receber(app: &mut App, st: &mut Estado) {
    if st.clique == Clique::Nada || app.session.is_some() || app.sketch.is_some() || app.picks.is_empty() {
        return;
    }
    let ponto = app.picks.last().and_then(|p| match p {
        Pick::Face { point, .. } => Some(*point),
        Pick::Vertex { pos, .. } | Pick::SkPoint { pos, .. } | Pick::CurveVtx { pos, .. } => Some(*pos),
        Pick::Edge { mid, .. } => Some(*mid),
        _ => None,
    });
    app.picks.clear();
    app.scene_dirty = true;
    let Some(p) = ponto.map(|p| p.map(f64::from)) else {
        st.avisar(Err(tr("Clique num ponto da malha, numa face ou num vértice.").to_string()));
        return;
    };
    match st.clique {
        Clique::De => {
            st.de.push(p);
            if st.de.len() >= 3 {
                st.clique = Clique::Para;
            }
        }
        Clique::Para => {
            st.para.push(p);
            if st.para.len() >= 3 {
                st.clique = Clique::Nada;
            }
        }
        Clique::Regiao => match st.regiao_em(p) {
            Some(i) => st.escolher(i),
            None => st.avisar(Err(tr("Este ponto não está em nenhuma região.").to_string())),
        },
        Clique::Nada => {}
    }
}

/// O que o painel pede que se faça na peça, depois de desenhado.
enum Pedido {
    Importar,
    Limpar,
    PorPontos,
    Encaixar,
    Criar(Saida),
    Secao,
    Nurbs,
    CriarNurbs,
    MapaSolidos,
}

fn botao(ui: &mut egui::Ui, ligado: bool, texto: &'static str, dica: &'static str) -> bool {
    ui.add_enabled(ligado, egui::Button::new(tr(texto))).on_hover_text(tr(dica)).clicked()
}

fn painel_corpo(ui: &mut egui::Ui, st: &mut Estado, pedido: &mut Option<Pedido>) {
    passo(ui, 1, "Malha ou nuvem", Some(!st.corpos.is_empty()));
    if botao(ui, true, "Importar nuvem ou malha…", "Nuvem em XYZ, TXT, ASC, CSV, PTS ou PLY; malha em STL, OBJ, PLY ou 3MF. As medidas são lidas em milímetros.") {
        *pedido = Some(Pedido::Importar);
    }
    let Some(c) = st.corpo() else {
        fraco(ui, tr("A peça ainda não tem malha nem nuvem."));
        return;
    };
    let (atual, nome) = (c.coletor, c.nome.clone());
    let (t, p) = (c.entrada.malha.tris.len(), c.entrada.malha.pos.len());
    let mut novo = atual;
    if st.corpos.len() > 1 {
        egui::ComboBox::from_id_salt("reversa_corpo").selected_text(nome).width(largura_lista(ui, 240.)).truncate().show_ui(ui, |ui| {
            for c in &st.corpos {
                ui.selectable_value(&mut novo, c.coletor, c.nome.as_str());
            }
        });
    }
    if novo != atual {
        st.alvo = Some(novo);
        st.soltar_calculo();
    }
    fraco(ui, if t == 0 { format!("{p} {}", tr("pontos")) } else { format!("{t} {}", tr("triângulos")) });
    if t == 0 {
        ui.checkbox(&mut st.limpeza.limpar, tr("Tirar pontos soltos")).on_hover_text(tr("Sai o ponto que está bem mais longe dos vizinhos do que a média."));
        if st.limpeza.limpar {
            ui.add(dv(&mut st.vizinhos).speed(1.).range(1..=200).rotulo(tr("Vizinhos")).dica(tr("Quantos pontos em volta são olhados.")));
            ui.add(dv(&mut st.sigma).speed(0.05).range(0.1..=10.).rotulo(tr("Desvios padrão")).dica(tr("Quanto um ponto pode fugir da média. Número menor tira mais pontos.")));
        }
        ui.checkbox(&mut st.limpeza.reduzir, tr("Reduzir a quantidade")).on_hover_text(tr("Fica um ponto a cada cubo do tamanho pedido."));
        if st.limpeza.reduzir {
            ui.add(dv(&mut st.espaco).speed(0.05).range(0.001..=1000.).suffix(" mm").rotulo(tr("Espaçamento")).dica(tr("Lado do cubo que fica com um ponto só.")));
        }
        if botao(ui, st.limpeza.limpar || st.limpeza.reduzir, "Limpar nuvem", "Cria o comando na árvore. Dá para mudar os números ou apagar depois.") {
            *pedido = Some(Pedido::Limpar);
        }
    }
}

fn ponto_texto(p: &[f64; 3]) -> String {
    format!("{}; {}; {}", fmt(p[0]), fmt(p[1]), fmt(p[2]))
}

fn painel_alinhar(ui: &mut egui::Ui, st: &mut Estado, pedido: &mut Option<Pedido>) {
    passo(ui, 2, "Alinhar", None);
    crate::simulacao_ui::recolhido(ui, "reversa_alinhar", |ui| corpo_alinhar(ui, st, pedido));
}

fn corpo_alinhar(ui: &mut egui::Ui, st: &mut Estado, pedido: &mut Option<Pedido>) {
    fraco(ui, tr("Opcional: põe a malha no lugar certo da peça antes de tirar as formas."));
    let escolhendo = matches!(st.clique, Clique::De | Clique::Para);
    ui.horizontal(|ui| {
        if ui.selectable_label(escolhendo, tr("Escolher 3 pares de pontos")).on_hover_text(tr("Clique três pontos na malha e depois os três lugares para onde eles vão, na mesma ordem.")).clicked() {
            st.de.clear();
            st.para.clear();
            st.clique = if escolhendo { Clique::Nada } else { Clique::De };
        }
        if botao(ui, st.de.len() == 3 && st.para.len() == 3, "Alinhar pelos pontos", "Gira e desloca a malha até os três pontos chegarem aos três lugares.") {
            *pedido = Some(Pedido::PorPontos);
        }
    });
    match st.clique {
        Clique::De => fraco(ui, format!("{} {}/3", tr("Clique na malha: ponto"), st.de.len() + 1)),
        Clique::Para => fraco(ui, format!("{} {}/3", tr("Clique no destino: ponto"), st.para.len() + 1)),
        _ => {}
    }
    if st.clique == Clique::Para && botao(ui, true, "Digitar os destinos", "Preenche o que falta com zero para você digitar as coordenadas.") {
        st.para.resize(3, [0.; 3]);
        st.clique = Clique::Nada;
    }
    for (i, p) in st.de.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}: {} →", i + 1, ponto_texto(p))).small());
            if let Some(q) = st.para.get_mut(i) {
                for (v, e) in q.iter_mut().zip(["X ", "Y ", "Z "]) {
                    ui.add(dv(v).speed(0.1).prefix(e).max_decimals(3).dica(tr("Coordenada do destino, em milímetros.")));
                }
            }
        });
    }
    let outros: Vec<(Id, String)> = st.corpos.iter().filter(|c| Some(c.coletor) != st.corpo().map(|x| x.coletor) && !c.entrada.malha.tris.is_empty()).map(|c| (c.coletor, c.nome.clone())).collect();
    if st.encaixe.is_some_and(|e| !outros.iter().any(|o| o.0 == e)) {
        st.encaixe = None;
    }
    ui.horizontal(|ui| {
        ui.label(tr("Encaixar em"));
        let nome = st.encaixe.and_then(|e| outros.iter().find(|o| o.0 == e)).map_or(tr("Sólidos da peça"), |o| o.1.as_str());
        egui::ComboBox::from_id_salt("reversa_encaixe").selected_text(nome).width(largura_lista(ui, 160.)).truncate().show_ui(ui, |ui| {
            ui.selectable_value(&mut st.encaixe, None, tr("Sólidos da peça"));
            for (id, n) in &outros {
                ui.selectable_value(&mut st.encaixe, Some(*id), n.as_str());
            }
        });
    });
    if botao(ui, !st.corpos.is_empty(), "Melhor encaixe", "Procura sozinho a posição com menor distância até o alvo. Precisa começar perto: use os três pontos antes se a malha estiver longe ou virada.") {
        *pedido = Some(Pedido::Encaixar);
    }
}

fn painel_regioes(ui: &mut egui::Ui, st: &mut Estado) {
    passo(ui, 3, "Regiões", Some(st.regioes.is_some()));
    ui.add(dv(&mut st.opcoes.angulo).speed(0.2).range(1.0..=80.).suffix("°").padrao(15.).rotulo(tr("Ângulo entre vizinhos")).dica(tr("Acima deste ângulo começa outra região. Malha grossa ou com muito ruído pede um ângulo maior.")));
    ui.add(dv(&mut st.opcoes.curvatura).speed(0.001).range(0.0..=10.).suffix(" 1/mm").max_decimals(4).padrao(0.).rotulo(tr("Diferença de curvatura")).dica(tr("Separa o arredondado que sai liso de um plano. Zero desliga. Comece com um terço de 1 dividido pelo raio.")));
    ui.add(dv(&mut st.opcoes.minimo).speed(1.).range(1..=100_000).padrao(20.).rotulo(tr("Tamanho mínimo")).dica(tr("Região com menos triângulos ou pontos que isto é desfeita.")));
    if botao(ui, !st.corpos.is_empty(), "Separar em regiões", "Agrupa os triângulos ou pontos vizinhos que formam a mesma superfície.") {
        st.separar();
    }
    let Some(r) = &st.regioes else { return };
    fraco(ui, format!("{} {} · {} {}", r.itens.len(), tr("regiões"), r.soltos(), tr("itens fora de região")));
    let clicando = st.clique == Clique::Regiao;
    if ui.selectable_label(clicando, tr("Escolher região no 3D")).on_hover_text(tr("Clique na malha para escolher a região do ponto.")).clicked() {
        st.clique = if clicando { Clique::Nada } else { Clique::Regiao };
    }
    let mut novo = None;
    // altura em linhas inteiras, para o último item não aparecer pela metade
    let linha = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    egui::ScrollArea::vertical().id_salt("reversa_regioes").max_height(7. * linha - ui.spacing().item_spacing.y).show(ui, |ui| {
        for i in 0..st.ajustes.len() {
            let t = match &st.ajustes[i] {
                None => tr("calculando…").to_string(),
                Some(Err(_)) => tr("sem forma simples").to_string(),
                Some(Ok(a)) => {
                    let medida = match (a.raio(), a.semiangulo()) {
                        (Some(r), _) => format!(" R {}", fmt(r)),
                        (_, Some(g)) => format!(" {}°", fmt(g)),
                        _ => String::new(),
                    };
                    format!("{}{medida} · ±{} mm", tr(a.tipo.nome()), fmt(a.maximo))
                }
            };
            let fora = matches!(&st.ajustes[i], Some(Ok(a)) if a.maximo > st.tol) || matches!(&st.ajustes[i], Some(Err(_)));
            let mut texto = RichText::new(format!("{}  {t}", i + 1)).small();
            if fora {
                texto = texto.color(crate::theme::st_warn());
            }
            ui.horizontal(|ui| {
                // a amostra liga a linha à mancha no 3D
                let cor = if st.sel == Some(i) { crate::theme::accent(ui.visuals()) } else { crate::theme::cor_da_escala(tom(&paradas(ui.visuals()), i as u32)) };
                let (rc, _) = ui.allocate_exact_size(egui::vec2(10., 10.), egui::Sense::hover());
                ui.painter().rect_filled(rc, 2., cor);
                if ui.selectable_label(st.sel == Some(i), texto).clicked() {
                    novo = Some(i);
                }
            });
        }
    });
    if let Some(i) = novo {
        st.escolher(i);
    }
}

fn painel_ajuste(ui: &mut egui::Ui, st: &mut Estado, pedido: &mut Option<Pedido>) {
    passo(ui, 4, "Forma da região", Some(st.ajuste().is_some_and(|a| a.maximo <= st.tol)));
    let Some(i) = st.sel else {
        fraco(ui, tr("Separe em regiões e escolha uma."));
        return;
    };
    let mut tipo = st.tipo;
    ui.horizontal(|ui| {
        ui.label(format!("{} {}", tr("Região"), i + 1));
        egui::ComboBox::from_id_salt("reversa_tipo").selected_text(tipo.map_or(tr("Automático"), |t| tr(t.nome()))).width(largura_lista(ui, 130.)).show_ui(ui, |ui| {
            ui.selectable_value(&mut tipo, None, tr("Automático")).on_hover_text(tr("Fica a forma mais simples que erra quase o mesmo que a melhor."));
            for t in Tipo::TODOS {
                ui.selectable_value(&mut tipo, Some(t), tr(t.nome()));
            }
        });
    });
    if tipo != st.tipo {
        st.tipo = tipo;
        st.ajustar(i, tipo);
        st.medir();
    }
    ui.add(dv(&mut st.tol).speed(0.005).range(0.0001..=100.).suffix(" mm").max_decimals(4).rotulo(tr("Tolerância do ajuste")).dica(tr("Desvio máximo que você aceita. Acima dele o resultado aparece com aviso.")));
    match st.ajustes.get(i).and_then(|a| a.as_ref()) {
        None => fraco(ui, tr("calculando…")),
        Some(Err(e)) => {
            ui.colored_label(crate::theme::st_warn(), crate::i18n::tr_msg(&e).to_string());
        }
        Some(Ok(a)) => {
            if let Some(r) = a.raio() {
                ui.label(RichText::new(format!("{}: {} mm", tr("Raio"), fmt(r))).strong());
            }
            if let Some(g) = a.semiangulo() {
                ui.label(RichText::new(format!("{}: {}°", tr("Semiângulo"), fmt(g))).strong());
            }
            ui.label(crate::ui_ext::dec(format!("{}: {:.4} mm · RMS {:.4} mm", tr("Desvio máximo"), a.maximo, a.rms)));
            if a.descartados > 0 {
                fraco(ui, format!("{} {} {}", a.descartados, tr("de"), a.pontos) + " " + tr("pontos ficaram fora da conta, mas entram no desvio máximo."));
            }
            if a.arco_curto() {
                ui.colored_label(crate::theme::st_warn(), format!("{} {}°: {}", tr("A região cobre só"), fmt(a.cobertura.round()), tr("o raio pode mudar bastante com o ruído.")));
            }
            if a.maximo > st.tol {
                ui.colored_label(crate::theme::st_warn(), tr("Acima da tolerância: confira o mapa de desvio antes de usar."));
            }
            ui.horizontal(|ui| {
                if botao(ui, true, "Criar superfície", "Cria o plano, cilindro, cone ou esfera com os números editáveis.") {
                    *pedido = Some(Pedido::Criar(Saida::Superficie));
                }
                if botao(ui, true, "Criar referência", "Cria o plano, o eixo ou o centro, para apoiar esboços e furos.") {
                    *pedido = Some(Pedido::Criar(Saida::Referencia));
                }
            });
        }
    }
    painel_nurbs(ui, st, i, pedido);
}

/// Região sem forma simples: superfície livre com desvio medido.
fn painel_nurbs(ui: &mut egui::Ui, st: &mut Estado, i: usize, pedido: &mut Option<Pedido>) {
    ui.separator();
    ui.label(RichText::new(tr("Superfície livre (NURBS)")).strong());
    fraco(ui, tr("Para região orgânica, sem forma simples. Sai aberta e um pouco maior que a região: apare depois."));
    if ui.add(dv(&mut st.tol_nurbs).speed(0.005).range(0.0001..=100.).suffix(" mm").max_decimals(4).rotulo(tr("Tolerância da superfície")).dica(tr("Se nem a superfície mais detalhada couber neste desvio, ela é recusada."))).changed() {
        st.nurbs = None;
    }
    if botao(ui, true, "Ajustar superfície", "Procura a superfície com menos pontos de controle que cabe na tolerância e mede o desvio.") {
        *pedido = Some(Pedido::Nurbs);
    }
    if let Some((_, n)) = st.nurbs.as_ref().filter(|n| n.0 == i) {
        ui.label(crate::ui_ext::dec(format!("{} × {} {} · {}: {:.4} mm · RMS {:.4} mm", n.face.n[0], n.face.n[1], tr("pontos de controle"), tr("Desvio máximo"), n.maximo, n.rms)));
        if botao(ui, true, "Criar superfície livre", "Põe a superfície na árvore. Ela não muda mais com a malha.") {
            *pedido = Some(Pedido::CriarNurbs);
        }
    }
}

fn painel_secao(ui: &mut egui::Ui, app: &App, st: &mut Estado, pedido: &mut Option<Pedido>) {
    passo(ui, 5, "Seção para o esboço", None);
    crate::simulacao_ui::recolhido(ui, "reversa_secao", |ui| corpo_secao(ui, app, st, pedido));
}

fn corpo_secao(ui: &mut egui::Ui, app: &App, st: &mut Estado, pedido: &mut Option<Pedido>) {
    ui.horizontal(|ui| {
        ui.label(tr("Plano"));
        egui::ComboBox::from_id_salt("reversa_plano").selected_text(nome_do_plano(&app.open.doc, &st.plano)).width(largura_lista(ui, 160.)).truncate().show_ui(ui, |ui| {
            for p in [OriginPlane::XY, OriginPlane::XZ, OriginPlane::YZ] {
                let p = PlaneRef::Origin(p);
                let n = nome_do_plano(&app.open.doc, &p);
                ui.selectable_value(&mut st.plano, p, n);
            }
            for p in app.result.iter().flat_map(|r| &r.planes) {
                if let Some(id) = p.id {
                    ui.selectable_value(&mut st.plano, PlaneRef::Datum(id), p.name.as_str());
                }
            }
        });
    });
    ui.add(dv(&mut st.desloca).speed(0.1).suffix(" mm").rotulo(tr("Deslocamento")).dica(tr("Distância do corte até o plano escolhido. O corte aparece no 3D.")));
    ui.add(dv(&mut st.tol_secao).speed(0.005).range(0.0001..=100.).suffix(" mm").max_decimals(4).rotulo(tr("Tolerância da seção")).dica(tr("Quanto as retas e os arcos do esboço podem fugir do corte.")));
    let tem = st.corte.as_ref().is_some_and(|c| !c.1.is_empty());
    if !tem && st.malha().is_some_and(|m| !m.tris.is_empty()) {
        fraco(ui, tr("O plano não corta a malha."));
    }
    if botao(ui, tem, "Criar esboço da seção", "Transforma o corte em retas, arcos, círculos ou curvas num esboço novo.") {
        *pedido = Some(Pedido::Secao);
    }
}

fn painel_mapa(ui: &mut egui::Ui, st: &mut Estado, pedido: &mut Option<Pedido>) {
    passo(ui, 6, "Mapa no 3D", None);
    crate::simulacao_ui::recolhido(ui, "reversa_mapa", |ui| corpo_mapa(ui, st, pedido));
}

fn corpo_mapa(ui: &mut egui::Ui, st: &mut Estado, pedido: &mut Option<Pedido>) {
    let antes = st.mapa;
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut st.mapa, Mapa::Regioes, tr("Regiões")).on_hover_text(tr("Cada região com um tom; a escolhida fica mais forte."));
        ui.selectable_value(&mut st.mapa, Mapa::Ajuste, tr("Desvio do ajuste")).on_hover_text(tr("Distância da região escolhida até a forma ajustada."));
        ui.selectable_value(&mut st.mapa, Mapa::Solidos, tr("Desvio até o sólido")).on_hover_text(tr("Distância de cada ponto da malha até os sólidos da peça."));
    });
    if st.mapa != antes {
        st.distancias.clear();
        if st.mapa == Mapa::Solidos {
            *pedido = Some(Pedido::MapaSolidos);
        } else {
            st.medir();
        }
    }
    if st.mapa == Mapa::Regioes {
        return;
    }
    match escala(st) {
        Some(max) => {
            let pal = paradas(ui.visuals());
            ui.horizontal(|ui| {
                for k in 0..=4 {
                    let (rc, _) = ui.allocate_exact_size(egui::vec2(14., 10.), egui::Sense::hover());
                    ui.painter().rect_filled(rc, 2., crate::theme::cor_da_escala(rampa(&pal, k as f32 / 4.)));
                }
                ui.label(RichText::new(crate::app::loc(format!("0 → {max:.4} mm"))).small());
            });
        }
        None => fraco(ui, tr("Sem desvio para mostrar: escolha uma região com forma ajustada.")),
    }
}

/// Vértices que entram no mapa: os da região escolhida, ou todos.
fn no_mapa(st: &Estado) -> Option<Vec<bool>> {
    let m = st.malha()?;
    if st.mapa != Mapa::Ajuste {
        return Some(vec![true; m.pos.len()]);
    }
    let r = st.regioes.as_ref()?;
    let mut v = vec![false; m.pos.len()];
    for i in r.itens.get(st.sel?)? {
        if r.nuvem {
            v[*i as usize] = true;
        } else {
            m.tris[*i as usize].iter().for_each(|k| v[*k as usize] = true);
        }
    }
    Some(v)
}

/// Maior desvio do mapa, que é o fim da escala.
fn escala(st: &Estado) -> Option<f32> {
    if st.distancias.is_empty() {
        return None;
    }
    let v = no_mapa(st)?;
    Some(st.distancias.iter().zip(&v).filter(|x| *x.1).map(|x| *x.0).fold(0., f32::max))
}

fn atender(app: &mut App, st: &mut Estado, p: Pedido) {
    let antes = app.open.doc.clone();
    let alvo = st.corpo().map(|c| c.coletor);
    let r: Result<String, String> = match p {
        Pedido::Importar => {
            let mut ext = vec!["stl", "obj", "ply", "3mf"];
            ext.extend(nuvem::EXTENSOES_TEXTO);
            let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Nuvem ou malha"), &ext).pick_file() else { return };
            crate::malha_ui::importar_para_doc(&mut app.open.doc, &p).map(|id| {
                st.alvo = app.open.doc.features.iter().find(|f| f.id == id).map(|f| f.target);
                format!("{}: {}", tr("Importado"), arquivo_novo(&p))
            })
        }
        Pedido::Limpar => match alvo {
            Some(a) => {
                let n = MeshCloud { vizinhos: st.vizinhos.to_string(), sigma: st.sigma.to_string(), passo: st.espaco.to_string(), ..st.limpeza.clone() };
                operar(&mut app.open.doc, a, MeshOpKind::Nuvem(n));
                Ok(tr("Nuvem limpa: o comando está na árvore.").to_string())
            }
            None => Err(tr("Importe uma malha ou uma nuvem primeiro.").to_string()),
        },
        Pedido::PorPontos => alinhar::por_pontos(&st.de, &st.para).map_err(|e| e.to_string()).and_then(|m| {
            let a = alvo.ok_or_else(|| tr("Importe uma malha ou uma nuvem primeiro.").to_string())?;
            let erro = alinhar::residuo(&m, &st.de, &st.para);
            let nota = crate::ui_ext::dec(format!("{}: {} {erro:.3} mm", tr("três pontos"), tr("maior erro")));
            operar(&mut app.open.doc, a, MeshOpKind::Mover { m, nota: nota.clone() });
            st.de.clear();
            st.para.clear();
            Ok(nota)
        }),
        Pedido::Encaixar => encaixar(&mut app.open.doc, st),
        Pedido::Criar(s) => match (st.sel, st.ajuste().copied()) {
            (Some(i), Some(a)) => {
                let nome = match (s, a.tipo) {
                    (_, Tipo::Plano) => tr("Plano"),
                    (Saida::Superficie, t) => tr(t.nome()),
                    (Saida::Referencia, Tipo::Esfera) => tr("Centro"),
                    (Saida::Referencia, _) => tr("Eixo"),
                };
                let nome = format!("{nome} · {} {}", tr("região"), i + 1);
                reversa::criar(&mut app.open.doc, &a, s, &nome).map(|_| format!("{}: {nome}", tr("Criado")))
            }
            _ => Err(tr("Escolha uma região com forma ajustada.").to_string()),
        },
        Pedido::Secao => match (quadro(app, st), st.malha()) {
            (Some(q), Some(m)) => {
                let d = &mut app.open.doc;
                let plano = if st.desloca == 0. { st.plano } else { PlaneRef::Datum(d.add_offset_plane(st.plano, &st.desloca.to_string())) };
                secao_para_esboco(d, m, plano, &q, st.tol_secao).map(|(_, r)| {
                    let mut t = crate::ui_ext::dec(format!("{}: {} {}, {} {}, {} {}, {} {} · {} {:.4} mm", tr("Esboço"), r.retas, tr("retas"), r.arcos, tr("arcos"), r.circulos, tr("círculos"), r.curvas, tr("curvas"), tr("desvio"), r.maximo));
                    if r.abertas > 0 {
                        t += &format!(" · {} {}", r.abertas, tr("contornos abertos: repare a malha para fechar"));
                    }
                    t
                })
            }
            _ => Err(tr("O plano da seção não existe mais: escolha outro.").to_string()),
        },
        Pedido::Nurbs => {
            st.nurbs = None;
            let i = st.sel.unwrap_or(0);
            let a = st.regioes.as_ref().zip(st.malha()).and_then(|(r, m)| reversa::amostra(m, r, i));
            match a.ok_or_else(|| tr("Separe em regiões e escolha uma.").to_string()).and_then(|a| reversa_nurbs::ajustar(&a, st.tol_nurbs)) {
                Ok(n) => {
                    st.nurbs = Some((i, n));
                    st.aviso = None;
                }
                Err(e) => st.avisar(Err(e)),
            }
            return;
        }
        Pedido::CriarNurbs => match &st.nurbs {
            Some((i, n)) => {
                let nome = format!("NURBS · {} {}", tr("região"), i + 1);
                reversa_nurbs::criar(&mut app.open.doc, n, &nome).map(|_| crate::ui_ext::dec(format!("{}: {nome} · {} {:.4} mm", tr("Criado"), tr("desvio"), n.maximo)))
            }
            None => Err(tr("Ajuste a superfície primeiro.").to_string()),
        },
        Pedido::MapaSolidos => {
            let r = match st.malha() {
                Some(m) => malha_dos_solidos(&app.open.doc).and_then(|(s, inc)| reversa::distancias(m, &s).map(|d| (d, inc))),
                None => Err(tr("Importe uma malha ou uma nuvem primeiro.").to_string()),
            };
            match r {
                Ok((d, inc)) => {
                    st.distancias = d;
                    st.avisar(Ok(crate::ui_ext::dec(format!("{}: {inc:.4} mm", tr("Incerteza da medida")))));
                }
                Err(e) => {
                    st.mapa = Mapa::Regioes;
                    st.avisar(Err(e));
                }
            }
            app.scene_dirty = true;
            return;
        }
    };
    // o que falhou no meio não deixa sobra na peça
    if r.is_err() {
        app.open.doc = antes;
    } else {
        app.push_undo_pub(antes);
    }
    st.avisar(r);
    app.scene_dirty = true;
}

fn encaixar(d: &mut Document, st: &Estado) -> Result<String, String> {
    let c = st.corpo().ok_or_else(|| tr("Importe uma malha ou uma nuvem primeiro.").to_string())?;
    let e = match st.encaixe.and_then(|e| st.corpos.iter().find(|x| x.coletor == e)) {
        Some(o) => alinhar::melhor_encaixe(&c.entrada.malha.pos, &o.entrada.malha, 100),
        None => alinhar::melhor_encaixe(&c.entrada.malha.pos, &malha_dos_solidos(d)?.0, 100),
    }
    .map_err(|e| e.to_string())?;
    let mut nota = crate::ui_ext::dec(format!("{}: RMS {:.4} mm, {} {}", tr("melhor encaixe"), e.rms, e.voltas, tr("voltas")));
    if !e.parou {
        nota += &format!(" · {}", tr("ainda se mexia: repita o encaixe"));
    }
    operar(d, c.coletor, MeshOpKind::Mover { m: e.m, nota: nota.clone() });
    Ok(nota)
}

/// Painel da engenharia reversa.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Parte};
    let mut st = ST.with(|s| s.take());
    demo(app, &mut st);
    if !st.aberto || app.sem_peca_em_edicao() {
        ST.with(|s| s.replace(st));
        return;
    }
    let primeira = st.geracao == u64::MAX;
    if st.geracao != app.geracao() {
        st.geracao = app.geracao();
        let a = assinatura(&app.open.doc);
        if primeira || a != st.assinatura {
            st.assinatura = a;
            st.corpos = corpos_de_malha(&app.open.doc);
            st.soltar_calculo();
            app.scene_dirty = true;
        }
    }
    receber(app, &mut st);
    // um ajuste por quadro: malha com muitas regiões não trava a janela
    if let Some(i) = st.sel.filter(|i| st.ajustes.get(*i).is_some_and(|a| a.is_none())).or(st.ajustes.iter().position(|a| a.is_none())) {
        st.ajustar(i, None);
        ctx.request_repaint();
    }
    // corte da seção, refeito só quando o plano muda
    if let Some(q) = quadro(app, &st) {
        let chave = format!("{q:?}");
        if st.corte.as_ref().is_none_or(|c| c.0 != chave) {
            let l = st.malha().and_then(|m| secao::cortar(m, q.origin, q.normal).ok()).unwrap_or_default();
            st.corte = Some((chave, l));
            app.scene_dirty = true;
        }
    } else {
        st.corte = None;
    }
    let foto = |s: &Estado| (s.sel, s.mapa, s.regioes.is_some(), s.distancias.len(), s.tipo);
    let antes = foto(&st);
    let (mut pedido, mut fechar) = (None, false);
    let posicao = app.settings.painel("reversa", paineis::Encaixe::Direita);
    let saida = paineis::mostrar_bancada(ctx, area, "reversa", tr("Engenharia reversa").to_string(), posicao, |ui, parte| {
        if parte == Parte::Rodape {
            if ui.button(tr("Fechar")).clicked() {
                fechar = true;
            }
            return;
        }
        if let Some((t, ruim)) = &st.aviso {
            let cor = if *ruim { crate::theme::st_err() } else { ui.visuals().text_color() };
            ui.label(RichText::new(t).small().color(cor));
        }
        painel_corpo(ui, &mut st, &mut pedido);
        if st.corpos.is_empty() {
            return;
        }
        painel_alinhar(ui, &mut st, &mut pedido);
        painel_regioes(ui, &mut st);
        painel_ajuste(ui, &mut st, &mut pedido);
        painel_secao(ui, app, &mut st, &mut pedido);
        painel_mapa(ui, &mut st, &mut pedido);
        fraco(ui, tr("Confira as medidas importantes na peça real: o ajuste repete os erros da medição."));
    });
    if let Some(m) = saida.movido {
        app.settings.guardar_painel("reversa", m);
    }
    if let Some(p) = pedido {
        atender(app, &mut st, p);
    }
    if foto(&st) != antes {
        app.scene_dirty = true;
    }
    if fechar {
        st = Estado { demo: true, ..Default::default() };
        app.scene_dirty = true;
    }
    ST.with(|s| s.replace(st));
}

fn p3(p: [f64; 3]) -> [f32; 3] {
    p.map(|x| x as f32)
}

/// Regiões, mapa de desvio, corte e pares de pontos na cena.
pub fn decorar(v: &egui::Visuals, s: &mut Scene) {
    ST.with(|st| {
        let st = st.borrow();
        if !st.aberto {
            return;
        }
        let Some(m) = st.malha() else { return };
        let pal = paradas(v);
        let tam = m.diagonal().max(1e-6);
        let destaque = crate::theme::accent(v).to_normalized_gamma_f32();
        pintar(&st, m, &pal, destaque, tam * 3e-4, s);
        for l in st.corte.iter().flat_map(|c| &c.1) {
            let mut p: Vec<[f32; 3]> = l.pts.iter().map(|p| p3(*p)).collect();
            if l.fechada {
                p.push(p[0]);
            }
            push_wide(&mut s.wide, &p, destaque, 2., 0);
        }
        // pares do alinhamento: cruz em cada ponta e a linha do caminho
        let braco = (tam * 0.015) as f32;
        for p in st.de.iter().chain(&st.para).map(|p| p3(*p)) {
            for e in 0..3 {
                let (mut a, mut z) = (p, p);
                a[e] -= braco;
                z[e] += braco;
                push_wide(&mut s.wide, &[a, z], destaque, 2., 0);
            }
        }
        for (a, z) in st.de.iter().zip(&st.para) {
            push_wide(&mut s.wide, &[p3(*a), p3(*z)], destaque, 1.5, 1);
        }
    });
}

/// Tom da região `q`: espalhado pela escala do tema, para vizinhas não saírem iguais.
fn tom(pal: &[[f32; 3]; 4], q: u32) -> [f32; 3] {
    rampa(pal, (q as f32 * 0.618_034).fract())
}

fn pintar(st: &Estado, m: &Malha, pal: &[[f32; 3]; 4], destaque: [f32; 4], folga: f64, s: &mut Scene) {
    let max = escala(st).unwrap_or(0.).max(1e-9);
    // cor de um vértice `k` do item `i`; `None` não pinta
    let cor = |i: usize, k: usize| -> Option<[f32; 4]> {
        let reg = st.regioes.as_ref().and_then(|r| r.de.get(i).copied());
        let escolhida = reg.is_some_and(|q| Some(q as usize) == st.sel);
        match st.mapa {
            Mapa::Regioes => match reg? {
                SEM_REGIAO => None,
                _ if escolhida => Some([destaque[0], destaque[1], destaque[2], 0.9]),
                q => {
                    let c = tom(pal, q);
                    Some([c[0], c[1], c[2], 0.35])
                }
            },
            Mapa::Ajuste if !escolhida => None,
            _ => {
                let c = rampa(pal, st.distancias.get(k)? / max);
                Some([c[0], c[1], c[2], 0.92])
            }
        }
    };
    let mut tri = |p: [[f64; 3]; 3], c: [Option<[f32; 4]>; 3]| {
        let [Some(a), Some(b), Some(d)] = c else { return };
        let (u, w) = ([0, 1, 2].map(|i| p[1][i] - p[0][i]), [0, 1, 2].map(|i| p[2][i] - p[0][i]));
        let n = fenkra_kernel::cross(u, w);
        let l = n.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
        let n = n.map(|x| x / l);
        for (q, col) in p.into_iter().zip([a, b, d]) {
            s.ghost.push(MeshVertex { pos: p3([0, 1, 2].map(|i| q[i] + n[i] * folga)), nrm: p3(n), col, mat: [1., 0., 1., 0.] });
        }
    };
    if m.tris.is_empty() {
        // a pedrinha do ponto `i` são os quatro triângulos seguidos
        let passo = m.pos.len().div_ceil(TETO_PONTOS).max(1);
        let ped = nuvem::pedrinhas(m, TETO_PONTOS);
        for (j, t) in ped.tris.iter().enumerate() {
            let i = j / 4 * passo;
            let c = cor(i, i);
            tri(t.map(|k| ped.pos[k as usize]), [c; 3]);
        }
    } else {
        for (i, t) in m.tris.iter().enumerate() {
            tri(t.map(|k| m.pos[k as usize]), t.map(|k| cor(i, k as usize)));
        }
    }
}

/// `FENKRA_DEMO_REVERSA=<vazio|nuvem|alinhar|regioes|cilindro|secao|mapa|livre>`: abre o painel com uma peça
/// medida de exemplo, no estado pedido.
fn demo(app: &mut App, st: &mut Estado) {
    if st.demo {
        return;
    }
    let q = std::env::var("FENKRA_DEMO_REVERSA").unwrap_or_default();
    if q.is_empty() {
        st.demo = true;
        return;
    }
    if !st.aberto {
        st.aberto = true;
        return;
    }
    // espera o corpo sair do cálculo
    if q == "vazio" || st.corpos.is_empty() {
        st.demo = q == "vazio";
        return;
    }
    st.demo = true;
    match q.as_str() {
        "nuvem" => return,
        "alinhar" => {
            st.de = vec![[40., 30., 12.], [-40., 30., 12.], [40., -30., 12.]];
            st.para = vec![[40., 30., 32.], [-40., 30., 32.], [40., -30., 32.]];
            return;
        }
        "secao" => {
            st.desloca = 22.;
            return;
        }
        _ => st.separar(),
    }
    let n = st.ajustes.len();
    (0..n).for_each(|i| st.ajustar(i, None));
    if q == "cilindro" || q == "mapa" {
        if let Some(i) = st.ajustes.iter().position(|a| matches!(a, Some(Ok(a)) if a.tipo == Tipo::Cilindro)) {
            st.escolher(i);
        }
    }
    if q == "mapa" {
        st.mapa = Mapa::Ajuste;
        st.medir();
    }
    if q == "livre" {
        atender(app, st, Pedido::Nurbs);
    }
    app.scene_dirty = true;
}

/// Peça das capturas: a malha medida de exemplo ou a nuvem dos vértices dela.
pub fn peca_demo(modo: &str) -> Document {
    let mut d = Document::new("Peça medida");
    let mut m = reversa::malha_de_exemplo(0.01);
    if modo == "livre" {
        m = reversa_nurbs::lombada_de_exemplo(0.01);
    }
    if modo == "nuvem" {
        m.tris.clear();
        m.pos.extend([[60., 50., 40.], [-55., 0., 60.], [0., -60., 30.]]);
    }
    if modo != "vazio" {
        let dados = embutir(&mut d, &m);
        d.add_feature(FeatureKind::MeshImport(MeshImport { path: if modo == "nuvem" { "medida.xyz".into() } else { "medida.stl".into() }, solid: false, corpo: true, dados }));
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estado(d: &Document) -> Estado {
        Estado { aberto: true, corpos: corpos_de_malha(d), ..Default::default() }
    }

    #[test]
    fn todo_texto_do_painel_tem_traducao() {
        let fonte = include_str!("reversa_ui.rs").split("#[cfg(test)]").next().unwrap();
        let mut faltam: Vec<&str> = vec![];
        for abre in ["tr(\"", "true, \"", "passo(ui, 1, \"", "passo(ui, 2, \"", "passo(ui, 3, \"", "passo(ui, 4, \"", "passo(ui, 5, \"", "passo(ui, 6, \""] {
            faltam.extend(fonte.split(abre).skip(1).filter_map(|t| t.split('"').next()).filter(|t| !crate::i18n::tem_traducao(t)));
        }
        // frases dos botões e das dicas, onde quer que estejam
        let frase = |t: &&str| t.chars().next().is_some_and(char::is_uppercase) && t.contains(' ') && !t.contains('{') && !["X ", "Y ", "Z ", "Peça medida"].contains(t);
        faltam.extend(fonte.split('"').skip(1).step_by(2).filter(frase).filter(|t| !crate::i18n::tem_traducao(t)));
        faltam.extend(Tipo::TODOS.iter().map(|t| t.nome()).filter(|t| !crate::i18n::tem_traducao(t)));
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }

    #[test]
    fn clicar_no_ressalto_escolhe_o_cilindro_e_o_mapa_mede_so_ele() {
        let d = peca_demo("regioes");
        let mut st = estado(&d);
        st.separar();
        assert_eq!(st.ajustes.len(), 9, "{:?}", st.aviso);
        // a parede do ressalto tem raio 15, de z = 12 a z = 32
        let i = st.regiao_em([15., 0., 22.]).expect("região");
        st.escolher(i);
        st.ajustar(i, None);
        let a = *st.ajuste().expect("ajuste");
        assert_eq!(a.tipo, Tipo::Cilindro);
        assert!((a.raio().unwrap() - 15.).abs() < 0.05);
        st.mapa = Mapa::Ajuste;
        st.medir();
        assert!((f64::from(escala(&st).unwrap()) - a.maximo).abs() < 1e-5, "o fim da escala é o desvio máximo");
        // outro tipo na mesma região erra muito mais
        st.ajustar(i, Some(Tipo::Plano));
        assert!(st.ajuste().unwrap().maximo > 5.);
    }

    #[test]
    fn encaixe_na_outra_malha_cria_o_comando_e_devolve_o_coletor_ativo() {
        let mut d = peca_demo("regioes");
        let fixo = d.active_collector;
        let mut m = reversa::malha_de_exemplo(0.);
        m.pos.iter_mut().for_each(|p| *p = [p[0] + 0.8, p[1] - 0.5, p[2] + 0.6]);
        let movel = d.add_collector("Medida");
        d.active_collector = movel;
        let dados = embutir(&mut d, &m);
        d.add_feature(FeatureKind::MeshImport(MeshImport { path: "b.stl".into(), solid: false, corpo: true, dados }));
        d.active_collector = fixo;
        let mut st = estado(&d);
        st.alvo = Some(movel);
        st.encaixe = Some(fixo);
        encaixar(&mut d, &st).unwrap();
        assert_eq!(d.active_collector, fixo);
        let c = corpos_de_malha(&d);
        let p = c.iter().find(|c| c.coletor == movel).unwrap().entrada.malha.pos.clone();
        // volta ao lugar de onde saiu, a menos do ruído de 0,01 da outra malha
        let maior = p.iter().zip(&m.pos).map(|(a, b)| (0..3).map(|i| (a[i] - (b[i] - [0.8, -0.5, 0.6][i])).abs()).fold(0., f64::max)).fold(0., f64::max);
        assert!(maior < 0.02, "{maior}");
        // sem alvo com superfície, a mensagem diz o que falta e nada entra na árvore
        let n = d.features.len();
        st.encaixe = None;
        assert!(encaixar(&mut d, &st).is_err());
        assert_eq!(d.features.len(), n);
    }

    #[test]
    fn limpar_desfaz_e_refaz_pela_peca() {
        let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        app.load_doc_pub(peca_demo("nuvem"), None);
        app.started = true;
        let mut st = estado(&app.open.doc);
        let pontos = |d: &Document| corpos_de_malha(d)[0].entrada.malha.pos.len();
        let cheia = pontos(&app.open.doc);
        atender(&mut app, &mut st, Pedido::Limpar);
        assert!(!st.aviso.as_ref().unwrap().1, "{:?}", st.aviso);
        let limpa = pontos(&app.open.doc);
        assert!(limpa <= cheia - 3, "os três pontos soltos saem: {cheia} → {limpa}");
        app.desfazer_teste(true);
        assert_eq!(pontos(&app.open.doc), cheia);
        app.desfazer_teste(false);
        assert_eq!(pontos(&app.open.doc), limpa);
    }

    #[test]
    fn painel_abre_sem_malha_e_com_malha() {
        for modo in ["vazio", "regioes", "nuvem"] {
            let ctx = egui::Context::default();
            let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
            app.load_doc_pub(peca_demo(modo), None);
            app.started = true;
            let mut st = estado(&app.open.doc);
            st.demo = true;
            if modo == "regioes" {
                st.separar();
            }
            ST.with(|s| s.replace(st));
            for _ in 0..2 {
                let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| painel(&mut app, &ui.ctx().clone(), Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 850.))));
                saida.textures_delta.clear();
            }
            let mut s = Scene::default();
            decorar(&egui::Visuals::dark(), &mut s);
            if modo == "vazio" {
                assert!(s.wide.is_empty() && s.ghost.is_empty());
            } else if modo == "regioes" {
                assert!(!s.wide.is_empty(), "o corte aparece");
            }
            // fechado, nada fica aceso
            ST.with(|s| s.borrow_mut().aberto = false);
            let mut s = Scene::default();
            decorar(&egui::Visuals::dark(), &mut s);
            assert!(s.wide.is_empty() && s.ghost.is_empty());
            ST.with(|s| s.replace(Estado::default()));
        }
    }
}
