// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel Preparar impressão (B119, B164, B165, B166, B172, B120, B177, ADR 0142): conferência com lista
//! e mapa, compensação, divisão em partes, miolo leve e saída. Aberto só durante o comando.
//!
//! A receita fica no documento e a peça que vai imprimir é refeita dela numa thread, com progresso e
//! cancelar. A peça do projeto nunca muda: a vista mostra a outra no lugar dela enquanto o painel está
//! aberto.

use crate::app::App;
use crate::cam_ui::{escolha, fraco, marca, mm, numero};
use crate::i18n::tr;
use crate::render::{LineVertex, MeshVertex, Scene};
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_conversor::impressao::{abrir_no_fatiador, arquivo_para_fatiador, gravar_3mf, gravar_stl, planejar_com, CorpoNaMesa, OpcoesImpressao, PlanoImpressao};
use fenkra_conversor::impressao_corpo::{gravar_cupom, gravar_vigas, tem_vigas};
use fenkra_core::preparo_impressao::{CelulaImp, CorteImp, LimitesImp, MioloImp, PreparoImpressao, ProcessoImp, TipoEncaixeImp};
use fenkra_core::{Document, Id};
use fenkra_malha::analise::{posicoes, Lugar, Nivel, Tipo};
use fenkra_malha::cilindros::base_do_eixo;
use fenkra_malha::compensar::{contracao_medida, CUPOM};
use fenkra_malha::dividir::sugerir;
use fenkra_malha::impressao::{inversa_rigida, Achado};
use fenkra_malha::{Andamento, Malha};
use std::collections::HashMap;
use std::sync::mpsc;

const LARGURA: f32 = 320.;
/// Teto de triângulos no mapa: passou disso, a mancha pesa mais que a peça.
const TETO_MAPA: usize = 150_000;

pub struct Painel {
    pub opcoes: OpcoesImpressao,
    /// normal da face que vai para a mesa, por coletor
    assentos: HashMap<Id, [f64; 3]>,
    /// receita em edição; vai para o documento quando a pessoa solta o campo
    preparo: PreparoImpressao,
    /// a receita do documento da última vez que o painel olhou: diferente dela, alguém desfez
    visto: Option<PreparoImpressao>,
    plano: Option<Result<PlanoImpressao, String>>,
    trabalho: Option<Trabalho>,
    /// peça que pediu a posição com menos balanço
    melhor: Option<(Id, Malha)>,
    /// opção mudou: o plano refaz quando a pessoa soltar o campo
    sujo: bool,
    geracao: u64,
    mapa: bool,
    ver_peca: bool,
    /// item da lista escolhido: corpo e pergunta
    item: Option<(usize, Tipo)>,
    /// medidas lidas no cupom
    medido: [f64; 3],
    demo: Option<String>,
    /// cor de destaque do tema, para a cena
    acento: egui::Color32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Acao {
    Nada,
    Fechar,
    Gravar3mf,
    GravarStl,
    Fatiador,
    /// assentar o corpo do coletor na face escolhida na viewport
    Assentar(Id),
    /// assentar o corpo do coletor na maior face plana
    MaiorFace(Id),
    /// deitar na face que dá menos balanço
    Melhor(Id),
    Soltar(Id),
    EscolherFatiador,
    GravarVigas,
    GravarCupom,
    Cancelar,
    Refazer,
    Redesenhar,
    /// levar a vista a um lugar da lista
    Enquadrar(Lugar),
}

fn texto(ui: &mut egui::Ui, nome: &str, v: &mut String) {
    ui.horizontal(|ui| {
        ui.add_sized([104., 18.], egui::Label::new(tr(nome)));
        ui.add(egui::TextEdit::singleline(v).desired_width(180.));
    });
}

/// Conta em outra thread: o plano e os assentos que ela escolheu.
struct Trabalho {
    rx: mpsc::Receiver<(Result<PlanoImpressao, String>, HashMap<Id, [f64; 3]>)>,
    andamento: Andamento,
}

/// A medida de um item da análise, com a unidade dela.
fn medida(t: Tipo, v: f64) -> String {
    let u = match t {
        Tipo::Balanco => "mm²",
        Tipo::Vazio => "mm³",
        _ => "mm",
    };
    format!("{} {u}", mm(v))
}

fn cor(n: Nivel) -> egui::Color32 {
    match n {
        Nivel::Bom => crate::theme::st_ok(),
        Nivel::Atencao => crate::theme::st_warn(),
        Nivel::Ruim => crate::theme::st_err(),
    }
}

/// Faixas da parede fina, pela fração do limite: (até quanto, cor, opacidade no mapa).
fn faixas_de_parede() -> [(f64, egui::Color32, f32); 3] {
    let (erro, aviso) = (crate::theme::st_err(), crate::theme::st_warn());
    [(0.5, erro, 0.7), (0.8, erro.lerp_to_gamma(aviso, 0.5), 0.55), (1.0, aviso, 0.45)]
}

fn faixa_da_parede(espessura: f64, limite: f64) -> (egui::Color32, f32) {
    let f = faixas_de_parede();
    let (_, c, a) = f.iter().copied().find(|x| espessura < x.0 * limite).unwrap_or(f[2]);
    (c, a)
}

/// Caixa das partes no lugar do modelo.
fn caixa_das_partes(p: &PlanoImpressao) -> Option<([f64; 3], [f64; 3])> {
    p.corpos.iter().filter_map(|c| c.unida.caixa()).reduce(|a, b| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i]))))
}

impl Painel {
    fn novo(opcoes: OpcoesImpressao) -> Self {
        Painel {
            opcoes,
            assentos: HashMap::new(),
            preparo: PreparoImpressao::default(),
            visto: None,
            plano: None,
            trabalho: None,
            melhor: None,
            sujo: true,
            geracao: 0,
            mapa: true,
            ver_peca: true,
            item: None,
            medido: CUPOM,
            demo: std::env::var("FENKRA_DEMO_IMPRESSAO").ok(),
            acento: egui::Color32::GRAY,
        }
    }

    fn pronto(&self) -> Option<&PlanoImpressao> {
        self.plano.as_ref().and_then(|p| p.as_ref().ok())
    }

    fn ui(&mut self, ui: &mut egui::Ui, fatiador: &mut String, face: Option<([f64; 3], [f64; 3])>) -> Acao {
        let mut acao = Acao::Nada;
        let mut mudou = self.ui_processo(ui);
        self.ui_conferencia(ui, face.is_some(), &mut acao);
        mudou |= self.ui_medidas(ui, &mut acao);
        mudou |= self.ui_cortes(ui, face);
        mudou |= self.ui_miolo(ui);
        self.sujo |= mudou;
        self.ui_saida(ui, fatiador, &mut acao);
        acao
    }

    fn ui_processo(&mut self, ui: &mut egui::Ui) -> bool {
        let (o, p) = (&mut self.opcoes, &mut self.preparo);
        let mut mudou = false;
        if escolha(ui, "Processo", &mut p.processo, &ProcessoImp::TODOS, "Troca os limites pelos sugeridos para o processo. Confira com os da sua máquina.") {
            p.limites = p.processo.limites();
            o.balanco = p.processo.balanco();
            mudou = true;
        }
        egui::CollapsingHeader::new(tr("Limites")).id_salt("impressao_limites").show(ui, |ui| {
            fraco(ui, "Valores sugeridos para começar, sem norma. Troque pelos da sua máquina.");
            mudou |= numero(ui, "Parede mínima", &mut p.limites.parede, 0.05, 0.0..=20., " mm", "Parede mais fina que isto aparece em vermelho.");
            mudou |= numero(ui, "Furo mínimo", &mut p.limites.furo, 0.05, 0.0..=50., " mm", "Furo de diâmetro menor que isto tende a fechar.");
            mudou |= numero(ui, "Pino mínimo", &mut p.limites.pino, 0.05, 0.0..=50., " mm", "Pino de diâmetro menor que isto tende a quebrar.");
            mudou |= numero(ui, "Vão mínimo", &mut p.limites.folga, 0.05, 0.0..=10., " mm", "Partes mais perto que isto saem coladas.");
            mudou |= numero(ui, "Balanço máximo", &mut o.balanco, 0.5, 0.0..=90., " °", "Inclinação que a impressora vence sem suporte, medida da vertical. 90 desliga a conferência.");
        });
        egui::CollapsingHeader::new(tr("Mesa e malha")).id_salt("impressao_mesa").show(ui, |ui| {
            for (i, eixo) in ["Largura", "Profundidade", "Altura"].iter().enumerate() {
                mudou |= numero(ui, eixo, &mut o.mesa[i], 1., 10.0..=2000., " mm", "Volume de impressão da máquina.");
            }
            mudou |= numero(ui, "Espaço entre peças", &mut o.espaco, 0.1, 0.0..=50., " mm", "Distância mínima entre as peças na mesa.");
            mudou |= numero(ui, "Desvio da malha", &mut o.desvio, 0.005, 0.001..=2., " mm", "Quanto a malha pode se afastar da superfície exata. Menor é mais fiel e mais pesado.");
            mudou |= numero(ui, "Ângulo da malha", &mut o.angulo, 0.5, 1.0..=60., " °", "Ângulo máximo entre triângulos vizinhos numa superfície curva. Menor deixa a curva mais lisa.");
        });
        mudou
    }

    fn ui_conferencia(&mut self, ui: &mut egui::Ui, tem_face: bool, acao: &mut Acao) {
        ui.add_space(4.);
        ui.label(RichText::new(tr("Conferência")).strong());
        if let Some(t) = &self.trabalho {
            let (etapa, fracao) = t.andamento.ler();
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(fracao).desired_width(200.).text(tr(etapa)));
                if ui.button(tr("Cancelar")).clicked() {
                    *acao = Acao::Cancelar;
                }
            });
        }
        let mut item = self.item;
        match &self.plano {
            None => {}
            Some(Err(e)) => {
                ui.colored_label(crate::theme::st_err(), crate::i18n::tr_msg(&e).to_string());
                if self.trabalho.is_none() && ui.button(tr("Calcular de novo")).clicked() {
                    *acao = Acao::Refazer;
                }
            }
            Some(Ok(p)) => {
                for (k, c) in p.corpos.iter().enumerate() {
                    self.ui_corpo(ui, k, c, tem_face, &mut item, acao);
                }
            }
        }
        if item != self.item {
            self.item = item;
            *acao = Acao::Redesenhar;
        }
        let vista = marca(ui, "Mostrar a mesa e o mapa", &mut self.mapa, "Desenha o contorno da mesa e pinta os lugares com problema. Com um item da lista escolhido, pinta só ele.");
        let muda = self.preparo.muda_a_peca();
        if (muda && marca(ui, "Ver a peça que vai imprimir", &mut self.ver_peca, "Mostra a peça dividida, compensada ou leve no lugar da peça do projeto. O projeto não muda.")) || vista {
            *acao = Acao::Redesenhar;
        }
    }

    fn ui_corpo(&self, ui: &mut egui::Ui, k: usize, c: &CorpoNaMesa, tem_face: bool, item: &mut Option<(usize, Tipo)>, acao: &mut Acao) {
        let bom = c.coube && c.analise.nivel() == Nivel::Bom && c.conferencia.achados.is_empty();
        let nivel = if !c.coube || !c.conferencia.pronta() { Nivel::Ruim } else if bom { Nivel::Bom } else { c.analise.nivel().max(Nivel::Atencao) };
        egui::CollapsingHeader::new(RichText::new(&c.nome).strong().color(cor(nivel))).id_salt(("impressao_corpo", k)).default_open(k < 3).show(ui, |ui| {
            ui.label(RichText::new(crate::app::loc(format!("{} {} · {} {:.1}%", c.unida.tris.len(), tr("triângulos"), tr("balanço"), c.balanco.fracao * 100.))).small());
            for i in &c.analise.itens {
                let texto = match i.medida {
                    Some(v) => format!("{}: {}", tr(i.tipo.nome()), medida(i.tipo, v)),
                    None => tr(i.tipo.nome()).to_string(),
                };
                // o estado não depende só da cor
                let simbolo = match i.nivel {
                    Nivel::Bom => "✔",
                    Nivel::Atencao => "⚠",
                    Nivel::Ruim => "✖",
                };
                let texto = format!("{simbolo} {texto}");
                let aqui = *item == Some((k, i.tipo));
                let r = ui.selectable_label(aqui, RichText::new(texto).color(cor(i.nivel))).on_hover_text(if i.nivel == Nivel::Bom { tr("Passou.") } else { tr(i.tipo.correcao()) });
                if r.clicked() {
                    *item = if aqui { None } else { Some((k, i.tipo)) };
                    if let Some(l) = i.lugares.first().filter(|_| !aqui) {
                        *acao = Acao::Enquadrar(*l);
                    }
                }
                if i.tipo == Tipo::Parede && i.nivel != Nivel::Bom {
                    let limite = self.preparo.limites.parede;
                    ui.horizontal_wrapped(|ui| {
                        let mut de = 0.;
                        for (ate, cor, _) in faixas_de_parede() {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10., 10.), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2., cor);
                            ui.label(RichText::new(format!("{}–{} mm", mm(de * limite), mm(ate * limite))).small());
                            de = ate;
                        }
                    });
                }
                if aqui && i.nivel != Nivel::Bom {
                    fraco(ui, i.tipo.correcao());
                    ui.horizontal_wrapped(|ui| {
                        for l in &i.lugares {
                            if ui.small_button(medida(i.tipo, l.valor)).on_hover_text(tr("Mostra este lugar na vista.")).clicked() {
                                *acao = Acao::Enquadrar(*l);
                            }
                        }
                    });
                }
            }
            let d = c.derivado.as_ref();
            // a malha aberta e a mesa já estão na lista; casca e vazio do miolo são de propósito
            let na_lista = |a: &Achado| matches!(a, Achado::NaoEstanque | Achado::ForaDaMesa) || (*a == Achado::PartesSoltas && d.is_some_and(|d| d.miolo.is_some()));
            for a in c.conferencia.achados.iter().filter(|a| !na_lista(a)) {
                ui.colored_label(if a.grave() { crate::theme::st_err() } else { crate::theme::st_warn() }, RichText::new(tr(a.texto())).small());
            }
            if !c.coube {
                ui.colored_label(crate::theme::st_err(), RichText::new(tr("A peça não cabe na mesa.")).small());
            } else if bom {
                ui.colored_label(crate::theme::st_ok(), RichText::new(tr("Pronta para imprimir.")).small());
            }
            if let Some(d) = d {
                for a in &d.avisos {
                    ui.colored_label(crate::theme::st_warn(), RichText::new(crate::i18n::tr_msg(&a).to_string()).small());
                }
                for f in &d.furos {
                    let forma = if f.gota { tr("em gota") } else { tr("redondo") };
                    ui.label(RichText::new(format!("{} {} → {} mm, {forma}", tr("Furo"), mm(f.antes), mm(f.depois))).small());
                }
                if let Some(m) = &d.miolo {
                    ui.label(RichText::new(crate::app::loc(format!("{}: {:.1}% · {}: {} mm", tr("Miolo cheio, medido"), m.fracao * 100., tr("mais fino, perto de"), mm(m.espessura)))).small());
                    ui.label(RichText::new(format!("{}: {} → {} cm³ (−{:.0}%)", tr("Volume"), mm(m.macico / 1000.), mm(m.leve / 1000.), (1. - m.leve / m.macico) * 100.)).small());
                }
                if d.pino || !self.preparo.cortes.is_empty() {
                    return;
                }
            }
            ui.horizontal_wrapped(|ui| {
                let dica = tr("Selecione uma face da peça na viewport: ela vai para a mesa.");
                if ui.add_enabled(tem_face, egui::Button::new(tr("Assentar na face"))).on_hover_text(dica).on_disabled_hover_text(dica).clicked() {
                    *acao = Acao::Assentar(c.coletor);
                }
                if ui.button(tr("Maior face")).on_hover_text(tr("Deita a peça na maior face plana.")).clicked() {
                    *acao = Acao::MaiorFace(c.coletor);
                }
                if ui.button(tr("Menos balanço")).on_hover_text(tr("Testa as faces planas e deita a peça na que cabe com menos área sem apoio.")).clicked() {
                    *acao = Acao::Melhor(c.coletor);
                }
                if self.assentos.contains_key(&c.coletor) && ui.button(tr("Como modelada")).on_hover_text(tr("Volta a peça à orientação do modelo.")).clicked() {
                    *acao = Acao::Soltar(c.coletor);
                }
            });
        });
    }

    fn ui_medidas(&mut self, ui: &mut egui::Ui, acao: &mut Acao) -> bool {
        let (p, medido) = (&mut self.preparo, &mut self.medido);
        let mut mudou = false;
        egui::CollapsingHeader::new(tr("Compensar medidas")).id_salt("impressao_medidas").show(ui, |ui| {
            fraco(ui, "Só a peça que vai imprimir muda. O projeto fica como está.");
            mudou |= numero(ui, "Folga nos furos", &mut p.folga_furo, 0.05, 0.0..=5., " mm", "Quanto o diâmetro de cada furo redondo cresce.");
            mudou |= marca(ui, "Furo deitado em gota", &mut p.gota, "Troca o topo do furo deitado por uma ponta, que imprime sem suporte.");
            if p.gota {
                mudou |= numero(ui, "Gota a partir de", &mut p.gota_de, 0.5, 0.0..=200., " mm", "Furo de diâmetro menor que isto continua redondo.");
            }
            for (i, nome) in ["Contração em X", "Contração em Y", "Contração em Z"].iter().enumerate() {
                mudou |= numero(ui, nome, &mut p.contracao[i], 0.05, -20.0..=20., " %", "Quanto o material encolhe neste eixo da mesa. A peça cresce para sair na medida.");
            }
            ui.add_space(4.);
            fraco(ui, "Não sabe a contração? Grave o cupom, imprima, meça e digite as medidas.");
            if ui.button(tr("Gravar cupom…")).on_hover_text(tr("Três barras em esquadro: 100 mm em X, 100 mm em Y e 50 mm em Z.")).clicked() {
                *acao = Acao::GravarCupom;
            }
            for (i, nome) in ["Medi em X", "Medi em Y", "Medi em Z"].iter().enumerate() {
                numero(ui, nome, &mut medido[i], 0.01, CUPOM[i] * 0.8..=CUPOM[i] * 1.2, " mm", "Medida da barra do cupom, com paquímetro.");
            }
            if ui.button(tr("Usar as medidas")).on_hover_text(tr("Calcula a contração de cada eixo pelo cupom.")).clicked() {
                p.contracao = [0, 1, 2].map(|i| (contracao_medida(CUPOM[i], medido[i]) * 1e4).round() / 1e4);
                mudou = true;
            }
        });
        mudou
    }

    fn ui_cortes(&mut self, ui: &mut egui::Ui, face: Option<([f64; 3], [f64; 3])>) -> bool {
        let caixa = self.pronto().and_then(caixa_das_partes);
        let menor_mesa = self.opcoes.mesa.iter().copied().fold(f64::INFINITY, f64::min);
        let p = &mut self.preparo;
        let mut mudou = false;
        egui::CollapsingHeader::new(tr("Dividir em partes")).id_salt("impressao_cortes").show(ui, |ui| {
            let mut tirar = None;
            for (i, c) in p.cortes.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    let eixo = c.normal.iter().position(|x| (x.abs() - 1.).abs() < 1e-9).map_or(tr("Inclinado"), |k| ["X", "Y", "Z"][k]);
                    ui.add_sized([64., 18.], egui::Label::new(eixo));
                    mudou |= ui.add(dv(&mut c.posicao).speed(0.5).suffix(" mm").dica(tr("Posição do plano de corte, medida da origem do modelo."))).changed();
                    if ui.button("✕").on_hover_text(tr("Tirar este corte")).clicked() {
                        tirar = Some(i);
                    }
                });
            }
            if let Some(i) = tirar {
                p.cortes.remove(i);
                mudou = true;
            }
            ui.horizontal_wrapped(|ui| {
                for (k, nome) in ["Corte em X", "Corte em Y", "Corte em Z"].iter().enumerate() {
                    if ui.add_enabled(caixa.is_some(), egui::Button::new(tr(nome))).on_hover_text(tr("Acrescenta um corte no meio da peça.")).clicked() {
                        if let Some((a, b)) = caixa {
                            let mut normal = [0.; 3];
                            normal[k] = 1.;
                            p.cortes.push(CorteImp { normal, posicao: mm_perto((a[k] + b[k]) / 2.) });
                            mudou = true;
                        }
                    }
                }
                let dica = tr("Corta no plano da face escolhida na viewport.");
                if ui.add_enabled(face.is_some(), egui::Button::new(tr("Pela face"))).on_hover_text(dica).on_disabled_hover_text(dica).clicked() {
                    if let Some((ponto, normal)) = face {
                        // face virada para o lado negativo: o mesmo plano, com a posição lida no eixo
                        let sinal = if normal.iter().sum::<f64>() < 0. { -1. } else { 1. };
                        let normal = normal.map(|x| x * sinal);
                        p.cortes.push(CorteImp { normal, posicao: mm_perto((0..3).map(|i| ponto[i] * normal[i]).sum()) });
                        mudou = true;
                    }
                }
                if ui.add_enabled(caixa.is_some(), egui::Button::new(tr("Sugerir"))).on_hover_text(tr("Troca os cortes por partes iguais que cabem na mesa.")).clicked() {
                    if let Some(c) = caixa {
                        p.cortes = sugerir(c, [menor_mesa; 3]).into_iter().map(|(k, x)| { let mut normal = [0.; 3]; normal[k] = 1.; CorteImp { normal, posicao: mm_perto(x) } }).collect();
                        mudou = true;
                    }
                }
            });
            let e = &mut p.encaixe;
            mudou |= escolha(ui, "Tipo de encaixe", &mut e.tipo, &TipoEncaixeImp::TODOS, "Como as partes se juntam depois de impressas.");
            if e.tipo != TipoEncaixeImp::Liso {
                mudou |= numero(ui, "Diâmetro do pino", &mut e.diametro, 0.1, 0.5..=100., " mm", "O furo sai maior que o pino pela folga.");
                mudou |= numero(ui, "Comprimento do pino", &mut e.comprimento, 0.5, 1.0..=300., " mm", "Metade entra em cada parte.");
                mudou |= numero(ui, "Folga do pino", &mut e.folga, 0.05, 0.0..=5., " mm", "Quanto o furo é maior que o pino, no diâmetro e no comprimento.");
                mudou |= numero(ui, "Parede em volta", &mut e.parede, 0.1, 0.0..=50., " mm", "Material mínimo entre o furo do pino e a borda.");
                let mut n = f64::from(e.quantos);
                if numero(ui, "Pinos por corte", &mut n, 0.05, 1.0..=12., "", "Os pinos se espalham sozinhos onde há material dos dois lados.") {
                    e.quantos = n.round() as u32;
                    mudou = true;
                }
            }
        });
        mudou
    }

    fn ui_miolo(&mut self, ui: &mut egui::Ui) -> bool {
        let p = &mut self.preparo;
        let mut mudou = false;
        egui::CollapsingHeader::new(tr("Miolo leve")).id_salt("impressao_miolo").show(ui, |ui| {
            let mut tem = p.miolo.is_some();
            if marca(ui, "Trocar o maciço por casca e miolo", &mut tem, "Esvazia a peça e põe paredes ou vigas dentro. O fatiador deve imprimir 100% cheio.") {
                p.miolo = tem.then(MioloImp::default);
                mudou = true;
            }
            if let Some(m) = &mut p.miolo {
                mudou |= escolha(ui, "Forma", &mut m.celula, &CelulaImp::TODAS, "Giroide, Schwarz-P e diamante são paredes curvas contínuas; as outras são vigas.");
                mudou |= numero(ui, "Tamanho da célula", &mut m.tamanho, 0.1, 0.5..=200., " mm", "Lado do cubo que se repete. Célula pequena demora mais.");
                mudou |= numero(ui, "Parte cheia", &mut m.cheio, 0.5, 2.0..=95., " %", "Quanto do miolo é material. O valor medido aparece na conferência.");
                mudou |= numero(ui, "Casca", &mut m.casca, 0.1, 0.0..=50., " mm", "Espessura da parede de fora. Zero deixa o miolo aberto.");
                fraco(ui, "Experimental: a resistência da peça leve não é calculada, e resina ou pó fica preso na casca sem furo de saída.");
            }
        });
        mudou
    }

    fn ui_saida(&mut self, ui: &mut egui::Ui, fatiador: &mut String, acao: &mut Acao) {
        ui.add_space(4.);
        let o = &mut self.opcoes;
        egui::CollapsingHeader::new(tr("Arquivo")).id_salt("impressao_arquivo").default_open(false).show(ui, |ui| {
            texto(ui, "Título", &mut o.titulo);
            texto(ui, "Autor", &mut o.autor);
            texto(ui, "Descrição", &mut o.descricao);
            ui.checkbox(&mut o.miniatura, tr("Miniatura")).on_hover_text(tr("Grava no 3MF uma imagem da peça, que o gerenciador de arquivos e o fatiador mostram."));
            ui.checkbox(&mut o.cores, tr("Cores por face")).on_hover_text(tr("Grava a cor de cada face como material do 3MF, sem partir a malha."));
        });
        ui.horizontal(|ui| {
            ui.add_sized([104., 18.], egui::Label::new(tr("Fatiador")));
            ui.add(egui::TextEdit::singleline(fatiador).desired_width(130.)).on_hover_text(tr("Programa que abre o 3MF. O Fenkra só o inicia, em outro processo."));
            if ui.button("…").on_hover_text(tr("Procurar o programa")).clicked() {
                *acao = Acao::EscolherFatiador;
            }
        });
        ui.add_space(6.);
        // com conta pendente o arquivo sairia da receita anterior
        let em_dia = self.trabalho.is_none() && !self.sujo;
        let tem = em_dia && self.pronto().is_some_and(|p| p.corpos.iter().any(|c| c.coube));
        let vigas = em_dia && self.pronto().is_some_and(tem_vigas);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(tem, egui::Button::new(tr("Exportar 3MF…"))).on_hover_text(tr("Grava em milímetros, com os corpos na mesa, metadados e cores.")).clicked() {
                *acao = Acao::Gravar3mf;
            }
            if ui.add_enabled(tem, egui::Button::new(tr("Exportar STL…"))).on_hover_text(tr("Grava STL binário com todos os corpos na mesa, sem cor nem unidade.")).clicked() {
                *acao = Acao::GravarStl;
            }
            if vigas && ui.button(tr("Exportar 3MF de vigas…")).on_hover_text(tr("Experimental: grava eixo e raio de cada viga, num arquivo bem menor. Nem todo fatiador lê; se o miolo sumir, use o 3MF comum.")).clicked() {
                *acao = Acao::GravarVigas;
            }
            if ui.add_enabled(tem && !fatiador.trim().is_empty(), egui::Button::new(tr("Abrir no fatiador"))).on_hover_text(tr("Grava um 3MF temporário e abre no programa escolhido.")).clicked() {
                *acao = Acao::Fatiador;
            }
            if ui.button(tr("Fechar")).clicked() {
                *acao = Acao::Fechar;
            }
        });
    }

    /// Começa a conta do zero, largando a que estiver no meio.
    fn calcular(&mut self, doc: &Document, ctx: &egui::Context) {
        if let Some(t) = self.trabalho.take() {
            t.andamento.cancelar();
        }
        self.sujo = false;
        let andamento = Andamento::default();
        let (tx, rx) = mpsc::channel();
        let (doc, opcoes, mut assentos, melhor) = (doc.clone(), self.opcoes.clone(), self.assentos.clone(), self.melhor.take());
        let (dela, acordar) = (andamento.clone(), ctx.clone());
        let nasceu = std::thread::Builder::new().name("impressao".into()).spawn(move || {
            fenkra_kernel::reduzir_prioridade_da_thread();
            let r = (|| {
                if let Some((coletor, malha)) = melhor {
                    dela.etapa("Comparando as posições");
                    if let Some(p) = posicoes(&malha, opcoes.mesa, opcoes.balanco, &dela).map_err(|e| e.to_string())?.first() {
                        assentos.insert(coletor, p.normal);
                    }
                }
                planejar_com(&doc, &opcoes, &assentos, &dela).map_err(|e| e.to_string())
            })();
            let _ = tx.send((r, assentos));
            acordar.request_repaint();
        });
        match nasceu {
            Ok(_) => self.trabalho = Some(Trabalho { rx, andamento }),
            Err(e) => self.plano = Some(Err(e.to_string())),
        }
    }

    /// Recolhe a conta pronta. `true` quando o plano mudou.
    fn receber(&mut self, ctx: &egui::Context) -> bool {
        let Some(t) = &self.trabalho else { return false };
        match t.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
                return false;
            }
            Ok((r, assentos)) => (self.plano, self.assentos) = (Some(r), assentos),
            Err(mpsc::TryRecvError::Disconnected) => self.plano = Some(Err("o cálculo parou sem resposta".into())),
        }
        self.trabalho = None;
        self.item = None;
        true
    }

    /// Desenvolvimento: aplica a receita do caso pedido depois da primeira conta.
    fn aplicar_demo(&mut self) {
        let Some((a, b)) = self.pronto().and_then(caixa_das_partes) else { return };
        let Some(caso) = self.demo.take() else { return };
        let p = &mut self.preparo;
        match caso.as_str() {
            "analise" => p.limites = LimitesImp { parede: 6., furo: 20., ..p.limites },
            "compensar" => (p.folga_furo, p.gota, p.gota_de, p.contracao) = (0.3, true, 3., [0.5, 0.5, 0.3]),
            "dividir" => p.cortes = vec![CorteImp { normal: [1., 0., 0.], posicao: (a[0] + b[0]) / 2. }],
            "miolo" => p.miolo = Some(MioloImp { casca: 0., ..Default::default() }),
            "vigas" => p.miolo = Some(MioloImp { celula: CelulaImp::CorpoCentrado, casca: 0., ..Default::default() }),
            _ => return,
        }
        self.sujo = true;
    }
}

fn mm_perto(v: f64) -> f64 {
    (v * 1000.).round() / 1000.
}

/// Mesa, plano de corte, lugares com problema e a peça derivada. A peça não muda de lugar na viewport:
/// quem se move é a mesa, pela matriz inversa de cada corpo.
pub fn na_cena(p: Option<&Painel>, s: &mut Scene) {
    let Some(p) = p else { return };
    let Some(plano) = p.pronto() else { return };
    let rgba = |c: egui::Color32, a: f32| [c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255., a];
    let f32s = |q: [f64; 3]| q.map(|v| v as f32);
    let normal = |t: [[f64; 3]; 3]| {
        let (u, v) = ([0, 1, 2].map(|i| t[1][i] - t[0][i]), [0, 1, 2].map(|i| t[2][i] - t[0][i]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let k = n.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
        n.map(|x| x / k)
    };
    if p.ver_peca && plano.corpos.iter().any(|c| c.derivado.is_some()) {
        let cor_aresta = s.edges.first().map_or(rgba(p.acento, 1.), |e| e.col);
        s.mesh.clear();
        s.indices.clear();
        s.edges.clear();
        for c in &plano.corpos {
            let cor = c.partes.first().map_or([180; 3], |x| x.1).map(|x| f32::from(x) / 255.);
            for t in &c.unida.tris {
                let t = t.map(|i| c.unida.pos[i as usize]);
                let nrm = f32s(normal(t));
                for q in t {
                    s.indices.push(s.mesh.len() as u32);
                    s.mesh.push(MeshVertex { pos: f32s(q), nrm, col: [cor[0], cor[1], cor[2], 1.], mat: [0.6, 0., 1., 0.] });
                }
            }
            // no miolo toda aresta da grade seria viva: a sombra já mostra a forma
            if c.derivado.as_ref().is_some_and(|d| d.miolo.is_none()) {
                for (a, b) in fenkra_malha::diagnostico::arestas_vivas(&c.unida, 25., false) {
                    s.edges.extend([a, b].map(|i| LineVertex { pos: f32s(c.unida.pos[i as usize]), col: cor_aresta }));
                }
            }
        }
    }
    if !p.mapa {
        return;
    }
    let mesa = p.opcoes.mesa;
    let cantos = [[0., 0., 0.], [mesa[0], 0., 0.], [mesa[0], mesa[1], 0.], [0., mesa[1], 0.]];
    // dividida, cada parte teria a sua mesa e elas se cruzariam
    if let Some(c) = plano.corpos.iter().find(|c| c.coube).filter(|_| p.preparo.cortes.is_empty()) {
        let volta = inversa_rigida(&c.posicao);
        for i in 0..4 {
            for q in [cantos[i], cantos[(i + 1) % 4]] {
                s.overlay.push(LineVertex { pos: f32s(fenkra_malha::cena::aplicar(&volta, q)), col: rgba(p.acento, 1.) });
            }
        }
    }
    if let Some((a, b)) = caixa_das_partes(plano) {
        let raio = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f64>().sqrt() * 0.55;
        for c in &p.preparo.cortes {
            let n = normal_unitaria(c.normal);
            let (u, v) = base_do_eixo(n);
            let meio = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.);
            let fora = c.posicao - (0..3).map(|i| meio[i] * n[i]).sum::<f64>();
            let q = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|k: [f64; 2]| [0, 1, 2].map(|i| meio[i] + n[i] * fora + raio * (u[i] * k[0] + v[i] * k[1])));
            for i in 0..4 {
                s.overlay.extend([q[i], q[(i + 1) % 4]].map(|x| LineVertex { pos: f32s(x), col: rgba(p.acento, 1.) }));
            }
        }
    }
    let mut cabem = TETO_MAPA;
    for (k, c) in plano.corpos.iter().enumerate() {
        // um fio para fora da peça, para a mancha não brigar com a face
        let sobe = c.unida.diagonal() * 3e-4;
        // a cruz marca o lugar sem atravessar a peça: no máximo 2% da diagonal para cada lado
        let teto = (c.unida.diagonal() * 0.02).max(sobe * 10.);
        for i in c.analise.itens.iter().filter(|i| i.nivel != Nivel::Bom && p.item.is_none_or(|x| x == (k, i.tipo))) {
            let col = rgba(cor(i.nivel), 0.55);
            for (pos, t) in i.tris.iter().enumerate().take(cabem) {
                // parede: a cor diz o quanto falta para o limite
                let col = match c.analise.espessuras.get(pos) {
                    Some(e) if i.tipo == Tipo::Parede => {
                        let (cor, alfa) = faixa_da_parede(*e, p.preparo.limites.parede);
                        rgba(cor, alfa)
                    }
                    _ => col,
                };
                let t = c.unida.tris[*t as usize].map(|j| c.unida.pos[j as usize]);
                let n = normal(t);
                s.ghost.extend(t.map(|q| MeshVertex { pos: f32s([0, 1, 2].map(|e| q[e] + n[e] * sobe)), nrm: f32s(n), col, mat: [1., 0., 1., 0.] }));
            }
            cabem = cabem.saturating_sub(i.tris.len());
            // cruz em cada lugar: item sem triângulos também aparece
            for l in &i.lugares {
                let r = (l.raio * 0.5).max(sobe * 10.).min(teto);
                // contorno claro em volta da cruz, para ela não sumir sobre a mancha da mesma cor
                let claro = crate::theme::current().map_or(p.acento, |d| crate::theme::cor_de(if d.dark { d.text } else { d.window }));
                for e in 0..3 {
                    for lado in [-r, r] {
                        let mut q = l.ponto;
                        q[e] += lado;
                        crate::render::push_wide(&mut s.wide, &[f32s(l.ponto), f32s(q)], rgba(claro, 1.), 5., 0);
                        s.overlay.push(LineVertex { pos: f32s(l.ponto), col: rgba(cor(i.nivel), 1.) });
                        s.overlay.push(LineVertex { pos: f32s(q), col: rgba(cor(i.nivel), 1.) });
                    }
                }
            }
        }
    }
}

fn normal_unitaria(n: [f64; 3]) -> [f64; 3] {
    let k = n.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-300);
    n.map(|x| x / k)
}

impl App {
    pub fn abrir_impressao(&mut self) {
        if !self.pode_copiar() {
            return;
        }
        let mut p = Painel::novo(self.settings.impressao.clone());
        p.visto = self.open.doc.impressao.clone();
        p.preparo = p.visto.clone().unwrap_or_default();
        p.geracao = self.geracao();
        self.impressao = Some(p);
        self.started = true;
    }

    /// Troca a receita do documento, com desfazer e sem recalcular a peça: ela não muda.
    fn gravar_preparo(&mut self, novo: Option<PreparoImpressao>) {
        let antes = self.open.doc.clone();
        self.open.doc.impressao = novo;
        self.push_undo_sem_recalculo(antes);
    }

    /// Ponto e normal da face escolhida na viewport.
    fn face_escolhida(&self) -> Option<([f64; 3], [f64; 3])> {
        self.picks.iter().find_map(|p| if let crate::picking::Pick::Face { point, normal, .. } = p { Some((point.map(f64::from), normal.map(f64::from))) } else { None })
    }

    pub fn painel_impressao(&mut self, ctx: &egui::Context, area: Rect) {
        use crate::paineis::{self, Encaixe, Painel as Cfg};
        let Some(mut d) = self.impressao.take() else { return };
        let cfg = Cfg { nome: "impressao".into(), titulo: tr("Preparar impressão").to_string(), padrao: paineis::abaixo_do_cubo(area, LARGURA), largura: LARGURA, redimensiona: false };
        let posicao = self.settings.painel("impressao", Encaixe::Direita);
        let face = self.face_escolhida();
        d.acento = crate::theme::accent(&ctx.global_style().visuals);
        if d.receber(ctx) {
            self.scene_dirty = true;
            d.aplicar_demo();
        }
        // desfazer, refazer ou trocar de documento: o painel segue o documento
        if self.open.doc.impressao != d.visto {
            d.visto = self.open.doc.impressao.clone();
            d.preparo = d.visto.clone().unwrap_or_default();
            d.sujo = true;
        }
        if d.geracao != self.geracao() && !self.calculando() {
            d.geracao = self.geracao();
            d.sujo = true;
        }
        let mut fatiador = self.settings.fatiador.clone();
        let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| d.ui(ui, &mut fatiador, face));
        self.settings.fatiador = fatiador;
        if let Some(p) = saida.movido {
            self.settings.guardar_painel("impressao", p);
        }
        let mut refazer = false;
        let nome = self.open.doc.name.clone();
        let mut acao = saida.conteudo.unwrap_or(Acao::Nada);
        // desenvolvimento: grava sozinho, para conferir a saída sem mouse
        static GRAVOU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let (Acao::Nada, Ok(_), Some(_), None, false, None) = (&acao, std::env::var("FENKRA_DEMO_IMPRESSAO_ARQUIVO"), d.pronto(), &d.trabalho, d.sujo, &d.demo) {
            if ctx.cumulative_pass_nr() > 30 && !GRAVOU.swap(true, std::sync::atomic::Ordering::Relaxed) {
                acao = Acao::Gravar3mf;
            }
        }
        match acao {
            Acao::Nada => {}
            Acao::Fechar => {
                if let Some(t) = &d.trabalho {
                    t.andamento.cancelar();
                }
                // o último campo pode ter mudado neste mesmo quadro
                if d.preparo != self.open.doc.impressao.clone().unwrap_or_default() {
                    self.gravar_preparo(Some(d.preparo));
                }
                self.settings.impressao = d.opcoes;
                self.scene_dirty = true;
                return;
            }
            Acao::Assentar(c) => {
                if let Some((_, n)) = face {
                    d.assentos.insert(c, n);
                    refazer = true;
                }
            }
            Acao::MaiorFace(c) => {
                let base = d.pronto().and_then(|p| p.corpos.iter().find(|x| x.coletor == c)).and_then(|x| fenkra_malha::impressao::melhor_base(&x.unida));
                if let Some(n) = base {
                    d.assentos.insert(c, n);
                    refazer = true;
                }
            }
            Acao::Melhor(c) => {
                // o miolo tem milhares de faces: quem deita é a peça por fora
                d.melhor = d.pronto().and_then(|p| p.corpos.iter().find(|x| x.coletor == c)).map(|x| (c, x.derivado.as_ref().and_then(|v| v.miolo.as_ref()).map_or(&x.unida, |m| &m.corpo).clone()));
                refazer = true;
            }
            Acao::Refazer => refazer = true,
            Acao::Redesenhar => self.scene_dirty = true,
            Acao::Cancelar => {
                if let Some(t) = d.trabalho.take() {
                    t.andamento.cancelar();
                    d.plano = Some(Err(fenkra_malha::andamento::CANCELADO.into()));
                    self.scene_dirty = true;
                }
            }
            Acao::Enquadrar(l) => {
                let (c, r) = (glam::Vec3::from(l.ponto.map(|v| v as f32)), glam::Vec3::splat((l.raio * 2.).max(2.) as f32));
                self.enquadrar_caixa((c - r, c + r));
                self.scene_dirty = true;
            }
            Acao::Soltar(c) => {
                d.assentos.remove(&c);
                refazer = true;
            }
            Acao::EscolherFatiador => {
                if let Some(p) = crate::dialogo_dono::novo().pick_file() {
                    self.settings.fatiador = p.to_string_lossy().into();
                }
            }
            Acao::Gravar3mf | Acao::GravarStl | Acao::GravarVigas | Acao::GravarCupom => {
                // a peça compensada não tem as medidas do projeto: o nome diz isso
                let derivada = d.pronto().is_some_and(|p| p.corpos.iter().any(|c| c.derivado.is_some()));
                let (extensao, fim) = match acao {
                    Acao::GravarStl => ("stl", if derivada { "_impressao" } else { "" }),
                    Acao::GravarCupom => ("stl", "_cupom"),
                    Acao::GravarVigas => ("3mf", "_vigas"),
                    _ => ("3mf", if derivada { "_impressao" } else { "" }),
                };
                let demo = std::env::var("FENKRA_DEMO_IMPRESSAO_ARQUIVO").ok().map(std::path::PathBuf::from);
                let destino = demo.or_else(|| crate::dialogo_dono::novo().add_filter(extensao.to_uppercase(), &[extensao]).set_file_name(format!("{nome}{fim}.{extensao}")).save_file());
                if let Some(caminho) = destino {
                    let r = match (acao, d.pronto()) {
                        (Acao::GravarCupom, _) => gravar_cupom(&caminho),
                        (Acao::GravarStl, Some(p)) => gravar_stl(p, &nome, &caminho),
                        (Acao::GravarVigas, Some(p)) => gravar_vigas(p, &nome, &caminho),
                        (_, Some(p)) => gravar_3mf(p, &d.opcoes, &nome, &caminho),
                        (_, None) => Ok(()),
                    };
                    match r {
                        Ok(()) => self.toast(format!("{}: {}", tr("Exportado"), caminho.display()), false),
                        Err(e) => self.toast(format!("{}: {e}", tr("Falha ao exportar")), true),
                    }
                }
            }
            Acao::Fatiador => {
                if let Some(p) = d.pronto() {
                    let arquivo = arquivo_para_fatiador(&nome);
                    let pronto = arquivo.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| e.to_string()).and_then(|()| gravar_3mf(p, &d.opcoes, &nome, &arquivo).map_err(|e| e.to_string())).and_then(|()| abrir_no_fatiador(&self.settings.fatiador, &arquivo).map_err(|e| e.to_string()));
                    if let Err(e) = pronto {
                        self.toast(e, true);
                    }
                }
            }
        }
        // refaz só com o campo solto: arrastar a mesa não recalcula a conferência a cada pixel
        let solto = !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input();
        if refazer || (d.sujo && solto) {
            if d.preparo != self.open.doc.impressao.clone().unwrap_or_default() {
                self.gravar_preparo(Some(d.preparo.clone()));
                d.visto = self.open.doc.impressao.clone();
            }
            d.calcular(&self.open.doc, ctx);
            self.scene_dirty = true;
        }
        self.impressao = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inversa_desfaz_a_matriz_da_mesa() {
        let m = fenkra_malha::impressao::giro_para_baixo([1., 2., 3.]);
        let mut m = m;
        (m[3], m[7], m[11]) = (5., -7., 9.);
        let v = inversa_rigida(&m);
        let p = [3., 4., 5.];
        let q = fenkra_malha::cena::aplicar(&v, fenkra_malha::cena::aplicar(&m, p));
        assert!((0..3).all(|i| (p[i] - q[i]).abs() < 1e-9), "{q:?}");
    }

    /// Bloco de 100 x 30 x 20 com um canto na origem, sem precisar do kernel.
    fn com_bloco() -> App {
        std::env::set_var("FENKRA_DEMO_TESTE", "1");
        let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        let mut m = fenkra_malha::cena::cubo("Bloco", 1.);
        let a = m.caixa().unwrap().0;
        m.pos.iter_mut().for_each(|q| *q = [0, 1, 2].map(|i| (q[i] - a[i]) * [100., 30., 20.][i]));
        let mut d = Document::new("Bloco");
        let dados = fenkra_solidos::corpo_malha::embutir(&mut d, &m);
        d.add_feature(fenkra_core::FeatureKind::MeshImport(fenkra_core::MeshImport { path: "x.stl".into(), solid: false, corpo: true, dados }));
        app.open.doc = d;
        app
    }

    /// Roda quadros até a conta terminar.
    fn esperar(app: &mut App, ctx: &egui::Context) {
        let area = Rect::from_min_size(egui::pos2(0., 0.), egui::vec2(1400., 900.));
        for _ in 0..600 {
            let mut saida = ctx.run_ui(egui::RawInput { screen_rect: Some(area), ..Default::default() }, |ui| app.painel_impressao(ui.ctx(), area));
            saida.textures_delta.clear();
            let p = app.impressao.as_ref().unwrap();
            if p.trabalho.is_none() && !p.sujo && p.plano.is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("a conta não terminou");
    }

    #[test]
    fn corte_entra_no_documento_sai_no_desfazer_e_a_cena_mostra_as_partes() {
        let mut app = com_bloco();
        let ctx = egui::Context::default();
        app.abrir_impressao();
        esperar(&mut app, &ctx);
        assert_eq!(app.impressao.as_ref().unwrap().pronto().unwrap().corpos.len(), 1);
        assert!(app.open.doc.impressao.is_none(), "só abrir o painel não muda o arquivo");
        let p = app.impressao.as_mut().unwrap();
        p.preparo.cortes.push(CorteImp { normal: [1., 0., 0.], posicao: 40. });
        p.sujo = true;
        esperar(&mut app, &ctx);
        assert_eq!(app.open.doc.impressao.as_ref().unwrap().cortes.len(), 1);
        // duas partes e dois pinos soltos
        assert_eq!(app.impressao.as_ref().unwrap().pronto().unwrap().corpos.len(), 4);
        let mut s = Scene::default();
        na_cena(app.impressao.as_ref(), &mut s);
        assert!(!s.mesh.is_empty() && s.mesh.len() == s.indices.len());
        // desfeito fora do painel, ele volta a seguir o documento
        app.open.doc.impressao = None;
        esperar(&mut app, &ctx);
        let p = app.impressao.as_ref().unwrap();
        assert!(p.preparo.cortes.is_empty() && p.pronto().unwrap().corpos.len() == 1);
    }

    #[test]
    fn parede_fina_pinta_so_o_item_escolhido() {
        let mut app = com_bloco();
        let ctx = egui::Context::default();
        app.abrir_impressao();
        app.impressao.as_mut().unwrap().preparo.limites.parede = 25.;
        esperar(&mut app, &ctx);
        // só as duas faces de 100 x 30, a 20 mm uma da outra, passam do limite: 4 triângulos
        let p = app.impressao.as_mut().unwrap();
        let i = p.pronto().unwrap().corpos[0].analise.item(Tipo::Parede).unwrap().clone();
        assert!(i.nivel == Nivel::Ruim && i.tris.len() == 4 && (i.medida.unwrap() - 20.).abs() < 1e-3, "{i:?}");
        p.item = Some((0, Tipo::Parede));
        let mut s = Scene::default();
        na_cena(Some(&*p), &mut s);
        assert_eq!(s.ghost.len(), 12);
        p.item = Some((0, Tipo::Furo));
        let mut s = Scene::default();
        na_cena(Some(&*p), &mut s);
        assert!(s.ghost.is_empty());
    }

    #[test]
    fn textos_da_conferencia_tem_traducao() {
        use fenkra_malha::impressao::Achado::*;
        crate::i18n::set_english(true);
        for a in [NaoEstanque, NaoManifold, Normais, PartesSoltas, Cruzamentos, ForaDaMesa] {
            assert_ne!(tr(a.texto()), a.texto());
        }
        for t in Tipo::TODOS {
            assert_ne!(tr(t.nome()), t.nome());
            assert_ne!(tr(t.correcao()), t.correcao());
        }
        use fenkra_conversor::impressao_corpo::{CORTE_FORA, SEM_FURO, SEM_LUGAR};
        for t in [CORTE_FORA, SEM_FURO, SEM_LUGAR, fenkra_malha::andamento::CANCELADO] {
            assert_ne!(tr(t), t);
        }
        crate::i18n::set_english(false);
    }
}
