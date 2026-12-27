// SPDX-License-Identifier: LGPL-2.1-or-later
//! Metas, domínio de fluido e caso para o OpenFOAM no painel do escoamento (B196, B161, ADR 0133).
//!
//! As metas ficam na peça (`EstudoEscoamento::metas`); o domínio é refeito quando a grade muda. O OpenFOAM
//! é um programa à parte: aqui só se vê se ele está no computador e se gravam os arquivos de entrada.

use crate::app::App;
use crate::i18n::tr;
use crate::simulacao_ui::{fraco, n3};
use crate::ui_ext::dv;
use eframe::egui::{self, RichText};
use fenkra_core::estudo::EstudoEscoamento;
use fenkra_core::estudo_fisica::{GrandezaMeta, MetaEscoamento};
use fenkra_escoamento::metas::{Grandeza, Meta, Veredito};
use fenkra_escoamento::openfoam::{self, Caso, Instalacao, RE_TRANSICAO};
use fenkra_escoamento::{arestas_livres, dominio_fluido, Dominio, DominioFluido, ErroDominio, Fluido, Grade, Papel, Resultado, Superficie};
use std::path::{Path, PathBuf};

/// O caso de agora, visto pelo painel.
pub(crate) struct Agora<'a> {
    /// identidade da superfície e da grade
    pub chave: u64,
    pub sup: &'a Superficie,
    pub grade: Option<&'a Grade>,
    pub dominio: Option<Dominio>,
    pub reynolds: Option<f64>,
    /// resultado em dia
    pub res: Option<&'a Resultado>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gravar {
    Stl,
    OpenFoam,
}

struct Pronto {
    chave: u64,
    dominio: Option<Result<DominioFluido, ErroDominio>>,
    /// por onde a superfície não fecha
    livres: usize,
}

#[derive(Default)]
pub(crate) struct Saida {
    pronto: Option<Pronto>,
    programa: Option<Option<Instalacao>>,
    /// escolha da pessoa; `None` = a sugestão pelo Reynolds
    turbulento: Option<bool>,
    comprimento: f64,
    pedido: Option<(Gravar, bool)>,
    /// abre as duas seções (demonstração)
    pub abrir: bool,
}

fn da_meta(g: GrandezaMeta) -> (Grandeza, &'static str, &'static str) {
    match g {
        GrandezaMeta::Queda => (Grandeza::Queda, "Queda de pressão", "Pa"),
        GrandezaMeta::Vazao => (Grandeza::Vazao, "Vazão", "L/min"),
        GrandezaMeta::Forca => (Grandeza::Forca, "Força na peça", "N"),
        GrandezaMeta::Velocidade => (Grandeza::Velocidade, "Maior velocidade", "m/s"),
    }
}

/// Grandezas que existem no caminho escolhido.
fn do_caminho(dentro: bool) -> &'static [GrandezaMeta] {
    if dentro { &[GrandezaMeta::Queda, GrandezaMeta::Vazao, GrandezaMeta::Velocidade] } else { &[GrandezaMeta::Forca, GrandezaMeta::Velocidade] }
}

fn texto_do_erro(e: &ErroDominio) -> String {
    match e {
        ErroDominio::Aberta(l) => format!("{} {}", l.len(), tr("aresta(s) livre(s): a superfície da peça não fecha. Confira a peça em Reparo.")),
        ErroDominio::Borda(i) => format!("{} {}: {}", tr("Abertura"), i + 1, tr("a borda não é um contorno plano e fechado, e não dá para tampar. Deixe a boca reta, num dos lados da peça.")),
        ErroDominio::Ilha(i) => format!("{} {}: {}", tr("Abertura"), i + 1, tr("há uma peça no meio da boca. Esta versão só tampa boca livre.")),
        ErroDominio::SemPassagem => tr("A entrada não chega à saída. Escolha outra abertura.").into(),
        ErroDominio::Vaza => tr("O fluido escapa por uma abertura que a grade não achou. Use uma grade mais fina ou feche o furo.").into(),
        ErroDominio::SemPonto => tr("Não achei um ponto dentro do fluido. A passagem é fina demais.").into(),
        ErroDominio::Incompleto => tr("Escolha a entrada e a saída no passo 2.").into(),
    }
}

fn aviso(ui: &mut egui::Ui, t: impl std::fmt::Display) {
    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&t.to_string()))).small().color(crate::theme::st_warn()));
}

fn painel_metas(ui: &mut egui::Ui, metas: &mut Vec<MetaEscoamento>, dentro: bool, res: Option<&Resultado>) {
    fraco(ui, tr("Limites que o resultado precisa respeitar. Depois de calcular, cada meta diz se foi atendida."));
    let mut tirar = None;
    for (i, m) in metas.iter_mut().enumerate() {
        let (_, _, u) = da_meta(m.grandeza);
        ui.push_id(("esc_meta", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("g").selected_text(tr(da_meta(m.grandeza).1)).show_ui(ui, |ui| {
                    for g in do_caminho(dentro) {
                        ui.selectable_value(&mut m.grandeza, *g, tr(da_meta(*g).1));
                    }
                }).response.on_hover_text(tr("O que a meta mede."));
                ui.selectable_value(&mut m.maximo, true, tr("no máximo")).on_hover_text(tr("O valor não pode passar do limite."));
                ui.selectable_value(&mut m.maximo, false, tr("no mínimo")).on_hover_text(tr("O valor precisa chegar ao limite."));
                let passo = (m.limite * 0.02).max(1e-3);
                ui.add(dv(&mut m.limite).speed(passo).range(0.0..=1e9).max_decimals(6).suffix(format!(" {u}")).dica(tr("O limite da meta. Exemplo: queda de no máximo 500 Pa.")));
                if ui.small_button("✕").on_hover_text(tr("Tirar a meta")).clicked() {
                    tirar = Some(i);
                }
            });
            let meta = Meta { grandeza: da_meta(m.grandeza).0, limite: m.limite, maximo: m.maximo };
            match res.map(|r| meta.avaliar(r)) {
                None => fraco(ui, tr("Calcule para saber.")),
                Some(Veredito::SemNumero) => fraco(ui, tr("Sem resposta: o resultado tem aviso, ou esta medida não existe neste caminho.")),
                Some(Veredito::Atende(v)) => {
                    ui.label(RichText::new(format!("✔ {}: {} {u}", tr("Atende"), n3(v))).color(crate::theme::st_ok()));
                }
                Some(Veredito::NaoAtende(v)) => {
                    ui.label(RichText::new(format!("✖ {}: {} {u}", tr("Não atende"), n3(v))).color(crate::theme::st_err()));
                }
            }
        });
    }
    if let Some(i) = tirar {
        metas.remove(i);
    }
    if ui.button(tr("+ Meta")).on_hover_text(tr("Acrescenta um limite de pressão, vazão, força ou velocidade.")).clicked() {
        metas.push(MetaEscoamento { grandeza: do_caminho(dentro)[0], limite: if dentro { 500. } else { 1. }, maximo: true });
    }
}

impl Saida {
    /// Estado de outra peça: guarda o programa achado e o pedido da demonstração.
    pub fn renovada(&mut self) -> Saida {
        Saida { abrir: self.abrir, programa: self.programa.take(), ..Default::default() }
    }

    /// As duas seções, depois do resultado.
    pub fn painel(&mut self, ui: &mut egui::Ui, e: &mut EstudoEscoamento, a: &Agora) {
        let abrir = std::mem::take(&mut self.abrir).then_some(true);
        let dentro = matches!(e.caminho, fenkra_core::estudo::CaminhoFluido::Dentro);
        egui::CollapsingHeader::new(tr("Metas")).id_salt("esc_metas").open(abrir).show(ui, |ui| painel_metas(ui, &mut e.metas, dentro, a.res));
        egui::CollapsingHeader::new(tr("Domínio de fluido e OpenFOAM")).id_salt("esc_dominio").open(abrir).show(ui, |ui| self.painel_dominio(ui, a));
    }

    fn preparar(&mut self, a: &Agora) {
        if self.pronto.as_ref().is_some_and(|p| p.chave == a.chave) {
            return;
        }
        let dominio = a.grade.map(|g| a.dominio.as_ref().map_or(Err(ErroDominio::Incompleto), |d| dominio_fluido(a.sup, g, d)));
        self.pronto = Some(Pronto { chave: a.chave, dominio, livres: arestas_livres(a.sup).len() });
        self.turbulento = None;
    }

    fn painel_dominio(&mut self, ui: &mut egui::Ui, a: &Agora) {
        self.preparar(a);
        fraco(ui, tr("O espaço que o fluido ocupa, fechado com tampas nas bocas."));
        let Some(p) = &self.pronto else { return };
        if p.livres == 0 {
            fraco(ui, format!("✔ {}", tr("Superfície estanque: nenhuma aresta livre.")));
        }
        let d = match &p.dominio {
            Some(Ok(d)) => d,
            Some(Err(x)) => return aviso(ui, texto_do_erro(x)),
            None if p.livres > 0 => return aviso(ui, texto_do_erro(&ErroDominio::Aberta(vec![[[0.; 3]; 2]; p.livres]))),
            None => return fraco(ui, tr("Espere a grade do passo 3.")),
        };
        ui.label(format!("{} {} cm³", tr("Volume do fluido"), n3(d.volume / 1e3))).on_hover_text(tr("Medido na superfície da peça e nas tampas, não na grade."));
        let n = |p: Papel| d.regiao(p).count();
        fraco(ui, format!("1 {} · {} {} · {} {}", tr("entrada"), n(Papel::Saida), tr("saída(s)"), n(Papel::Tampa), tr("tampa(s)")));
        self.comprimento = a.grade.zip(a.dominio.as_ref()).and_then(|(g, d)| g.comprimento(d)).unwrap_or(0.);
        if ui.button(tr("Gravar domínio (STL)")).on_hover_text(tr("Grava a superfície do fluido em metros, com um nome para cada parte: entrada, saídas, tampas e parede.")).clicked() {
            self.pedido = Some((Gravar::Stl, false));
        }
        ui.add_space(4.);
        ui.label(RichText::new(format!("OpenFOAM · {}", tr("Experimental"))).strong());
        fraco(ui, tr("Experimental porque o caso gravado ainda não foi rodado e conferido por nós contra uma resposta conhecida."));
        match self.programa.get_or_insert_with(openfoam::detectar) {
            Some(i) => fraco(ui, format!("✔ {} {}", tr("OpenFOAM encontrado em"), i.pasta.display())),
            None => aviso(ui, tr("OpenFOAM não encontrado neste computador. Você pode gravar o caso assim mesmo e rodar em outro, ou instalar o programa e procurar de novo.")),
        }
        if ui.small_button(tr("Procurar de novo")).on_hover_text(tr("Procura outra vez o programa. Instalação dentro do WSL ou de um contêiner não aparece aqui.")).clicked() {
            self.programa = None;
        }
        let re = a.reynolds.unwrap_or(0.);
        let mut turbulento = self.turbulento.unwrap_or(re > RE_TRANSICAO);
        if ui.checkbox(&mut turbulento, tr("Turbulento (k-ω SST)")).on_hover_text(tr("Liga o modelo de turbulência no caso gravado. Sugerido com Reynolds acima de 2300, que é onde o tubo redondo deixa de ser calmo.")).changed() {
            self.turbulento = Some(turbulento);
        }
        if ui.button(tr("Gravar caso OpenFOAM")).on_hover_text(tr("Cria uma pasta nova com a malha, o fluido, as condições e um LEIA-ME que diz como rodar. O Fenkra não roda o programa.")).clicked() {
            self.pedido = Some((Gravar::OpenFoam, turbulento));
        }
    }

    /// Atende o botão de gravar, fora do desenho do painel: abre o diálogo e avisa o que aconteceu.
    pub fn gravar(&mut self, app: &mut App, e: &EstudoEscoamento) {
        let Some((o_que, turbulento)) = self.pedido.take() else { return };
        let Some(Ok(d)) = self.pronto.as_ref().and_then(|p| p.dominio.as_ref()) else { return };
        let nome = nome_de_arquivo(&app.open.doc.name);
        let feito = match o_que {
            Gravar::Stl => {
                let Some(p) = crate::dialogo_dono::novo().add_filter("STL", &["stl"]).set_file_name(format!("{nome} - {}.stl", tr("fluido"))).save_file() else { return };
                std::fs::write(&p, d.stl(|_| true)).map(|()| p.clone()).map_err(|x| (p, x))
            }
            Gravar::OpenFoam => {
                let Some(p) = crate::dialogo_dono::novo().pick_folder() else { return };
                let p = pasta_nova(&p, &format!("{nome}-openfoam"));
                let caso = Caso { fluido: Fluido { densidade: e.densidade, viscosidade: e.viscosidade }, velocidade: e.velocidade, comprimento: self.comprimento, turbulento, iteracoes: 2000 };
                openfoam::gravar(&p, d, &caso).map(|()| p.clone()).map_err(|x| (p, x))
            }
        };
        match feito {
            Ok(p) => app.toast(format!("{}: {}", tr("Gravado"), p.display()), false),
            Err((p, x)) => app.toast(format!("{}: {}: {x}", tr("Não foi gravado"), p.display()), true),
        }
    }
}

fn nome_de_arquivo(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if s.trim().is_empty() { "peca".into() } else { s }
}

/// Pasta que ainda não existe: `nome`, `nome-2`, `nome-3`…
fn pasta_nova(dentro: &Path, nome: &str) -> PathBuf {
    let primeira = dentro.join(nome);
    if !primeira.exists() {
        return primeira;
    }
    (2..1000).map(|k| dentro.join(format!("{nome}-{k}"))).find(|p| !p.exists()).unwrap_or(primeira)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O bocal de exemplo, da peça ao domínio. A passagem é um sólido de revolução, à mão:
    /// π·(8²·28 + 5²·8 + 2·12·(8² + 8·5 + 5²)/3) = 9 500 mm³. A malha da peça é um polígono por dentro do
    /// círculo, então o volume sai um pouco menor, nunca maior.
    #[test]
    fn dominio_do_bocal_tem_o_volume_da_passagem() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = fenkra_solidos::recompute(&crate::escoamento_ui::bocal());
        let m = crate::simulacao::malha(&r.bodies[0]);
        let s = Superficie { pos: m.pos, tri: m.tri };
        assert!(arestas_livres(&s).is_empty());
        let g = Grade::duto(&s, 16., &[]).unwrap();
        let d = dominio_fluido(&s, &g, &g.dominio(&[]).unwrap()).unwrap();
        let certo = std::f64::consts::PI * (64. * 28. + 25. * 8. + 8. * 129.);
        assert!((0.97..=1.0001).contains(&(d.volume / certo)), "{} contra {certo}", d.volume);
        assert_eq!((d.regiao(Papel::Entrada).count(), d.regiao(Papel::Saida).count(), d.regiao(Papel::Tampa).count()), (1, 1, 0));
    }

    #[test]
    fn metas_desfazem_e_refazem() {
        let mut d = crate::escoamento_ui::bocal();
        d.escoamento = Some(crate::escoamento_ui::novo(true));
        let antes = d.clone();
        d.escoamento.as_mut().unwrap().metas.push(MetaEscoamento { grandeza: GrandezaMeta::Queda, limite: 500., maximo: true });
        let mut h = crate::historico::Historico::new(64);
        h.registrar(antes, &d);
        let (volta, _) = h.desfazer(d.clone()).unwrap();
        assert!(volta.escoamento.as_ref().unwrap().metas.is_empty());
        let (de_novo, _) = h.refazer(volta).unwrap();
        assert_eq!(de_novo.escoamento, d.escoamento);
    }

    #[test]
    fn pasta_nova_nunca_cai_em_uma_que_existe() {
        let base = std::env::temp_dir().join(format!("fenkra-b161-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("a")).unwrap();
        assert_eq!(pasta_nova(&base, "b"), base.join("b"));
        assert_eq!(pasta_nova(&base, "a"), base.join("a-2"));
        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(nome_de_arquivo("a/b:c"), "a_b_c");
        assert_eq!(nome_de_arquivo(" "), "peca");
    }
}
