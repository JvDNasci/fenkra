// SPDX-License-Identifier: LGPL-2.1-or-later
//! Aba "Pacote de fábrica" (B612) da janela Mudanças e liberação: um botão gera PDF, STEP, DXF das
//! chapas, NC1 dos perfis e as listas. A geração é de [`fenkra_pacote::fabrica`] e roda numa thread
//! própria; antes de gravar, o que falta aparece na tela e a pessoa decide.

use super::*;
use fenkra_core::trabalho::Controle;
use fenkra_pacote::fabrica::{conferir, do_projeto, exige_confirmacao, gerar, gravar, OpcoesFabrica, Pendencia, Grau, CAMPOS_DA_REGRA};
use std::path::Path;
use std::sync::mpsc::Receiver;

enum Resposta {
    /// falta dado: nada foi gravado
    Faltas(Vec<Pendencia>),
    Gravado { destino: PathBuf, arquivos: Vec<String>, pendencias: Vec<Pendencia> },
}

struct Trabalho {
    rx: Receiver<Result<Resposta, String>>,
    ctl: Controle,
}

#[derive(Default)]
pub(super) struct FabricaUi {
    pub opcoes: OpcoesFabrica,
    pub so_liberadas: bool,
    pub zip: bool,
    pub destino: String,
    pronto: bool,
    trabalho: Option<Trabalho>,
    resultado: Option<Result<Resposta, String>>,
}

impl FabricaUi {
    /// Destino sugerido dentro do projeto.
    pub fn preparar(&mut self, p: &Project) {
        if self.pronto {
            return;
        }
        (self.pronto, self.so_liberadas, self.zip) = (true, true, true);
        self.destino = p.root.join("fabrica").join(format!("{}-fabrica.zip", p.index.name.replace([' ', '/', '\\'], "_"))).display().to_string();
    }

    /// O destino com o tipo escolhido: `.zip` ou pasta.
    fn caminho(&self) -> PathBuf {
        let mut c = PathBuf::from(self.destino.trim());
        let e_zip = c.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip"));
        if self.zip && !e_zip {
            c.set_extension("zip");
        } else if !self.zip && e_zip {
            c.set_extension("");
        }
        c
    }

    /// Começa a geração. Sem `mesmo_com_faltas`, para na lista do que falta.
    pub fn comecar(&mut self, raiz: PathBuf, mesmo_com_faltas: bool, ctx: Option<egui::Context>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctl = Controle::novo();
        let (o, c, destino, so) = (self.opcoes.clone(), ctl.clone(), self.caminho(), self.so_liberadas);
        let feito = std::thread::Builder::new().name("fabrica".into()).spawn(move || {
            fenkra_kernel::reduzir_prioridade_da_thread();
            let _guarda = fenkra_kernel::ligar_cancelamento(c.bandeira());
            let _ = tx.send(rodar(&raiz, so, &o, &destino, mesmo_com_faltas, &c));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        match feito {
            Ok(_) => (self.trabalho, self.resultado) = (Some(Trabalho { rx, ctl }), None),
            Err(e) => self.resultado = Some(Err(e.to_string())),
        }
    }

    /// Recolhe a resposta da thread. `espera` é da captura de demonstração.
    pub fn colher(&mut self, espera: bool) {
        use std::sync::mpsc::TryRecvError;
        let Some(t) = &self.trabalho else { return };
        let r = if espera { t.rx.recv().map_err(|_| TryRecvError::Disconnected) } else { t.rx.try_recv() };
        let r = match r {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(tr("a geração parou no meio").to_string()),
            Ok(_) if t.ctl.cancelado() => Err(tr("Exportação cancelada: nada foi gravado.").to_string()),
            Ok(r) => r,
        };
        self.trabalho = None;
        self.resultado = Some(r);
    }
}

fn rodar(raiz: &Path, so_liberadas: bool, o: &OpcoesFabrica, destino: &Path, mesmo_com_faltas: bool, c: &Controle) -> Result<Resposta, String> {
    let p = Project::open(raiz).map_err(|e| e.to_string())?;
    let origem = do_projeto(&p, so_liberadas)?;
    if !mesmo_com_faltas {
        let l = conferir(&origem, o, c).ok_or(fenkra_pacote::CANCELADO)?;
        if exige_confirmacao(&l) {
            return Ok(Resposta::Faltas(l));
        }
    }
    let pacote = gerar(&origem, o, c)?;
    if c.cancelado() {
        return Err(fenkra_pacote::CANCELADO.into());
    }
    gravar(&pacote, destino)?;
    Ok(Resposta::Gravado { destino: destino.to_path_buf(), arquivos: pacote.arquivos.iter().map(|a| a.0.clone()).collect(), pendencias: pacote.pendencias })
}

fn linha_da_pendencia(ui: &mut egui::Ui, p: &Pendencia) {
    let mut t = String::new();
    if !p.peca.is_empty() {
        t = format!("{}: ", p.peca);
    }
    t += tr(p.motivo);
    if !p.detalhe.is_empty() {
        t += &format!(" ({})", p.detalhe);
    }
    let texto = RichText::new(t).small();
    ui.add(egui::Label::new(match p.grau {
        Grau::Impede => texto.color(ui.visuals().error_fg_color),
        Grau::Falta => texto.color(ui.visuals().warn_fg_color),
        Grau::Nota => texto.weak(),
    })
    .wrap());
}

pub(super) fn aba(ui: &mut egui::Ui, e: &mut FabricaUi, p: &Project) {
    e.preparar(p);
    e.colher(false);
    ui.label(RichText::new(tr("Tudo o que a oficina precisa, num botão: PDF, STEP, DXF de cada chapa, NC1 dos perfis, lista de peças e de corte.")).weak());
    let ocupado = e.trabalho.is_some();
    ui.add_enabled_ui(!ocupado, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (v, rotulo, dica) in [
                (&mut e.opcoes.pdf, "PDF", "O desenho de cada peça. Sem desenho no projeto, sai um automático com vistas e cotas."),
                (&mut e.opcoes.step, "STEP", "O sólido de cada peça fabricada, para usinagem ou orçamento."),
                (&mut e.opcoes.dxf, "DXF", "A planificada de cada chapa em escala 1:1, para corte a laser, plasma ou jato d'água."),
                (&mut e.opcoes.nc1, "NC1", "Um arquivo por perfil da estrutura, para a máquina de corte e furação."),
                (&mut e.opcoes.listas, "CSV", "Lista de peças e lista de corte em planilha."),
            ] {
                ui.checkbox(v, rotulo).on_hover_text(tr(dica));
            }
        });
        ui.checkbox(&mut e.so_liberadas, tr("Só peças liberadas, na revisão")).on_hover_text(tr("Desligado, entram todas as peças na versão de trabalho (pacote para conferência, não para fabricar)."));
        ui.horizontal(|ui| {
            ui.label(tr("Nome dos arquivos"));
            let w = crate::ui_ext::largura_lista(ui, 420.);
            ui.add(egui::TextEdit::singleline(&mut e.opcoes.regra).desired_width(w))
                .on_hover_text(format!("{} {}. {}", tr("Campos:"), CAMPOS_DA_REGRA.map(|c| format!("{{{c}}}")).join(" "), tr("Exemplo: PN-002_revA_2mm_Aco_1020_q4. O pedaço sem dado some do nome.")));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Gravar como"));
            ui.radio_value(&mut e.zip, true, "ZIP").on_hover_text(tr("Um arquivo só, para mandar ao fornecedor."));
            ui.radio_value(&mut e.zip, false, tr("Pasta")).on_hover_text(tr("Arquivos soltos, para a pasta que a máquina lê."));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Destino"));
            let w = (crate::ui_ext::sobra(ui) - 100.).clamp(70., 420.);
            ui.add(egui::TextEdit::singleline(&mut e.destino).desired_width(w));
            if ui.button(tr("Escolher…")).clicked() {
                let d = crate::dialogo_dono::novo();
                let escolha = if e.zip { d.add_filter("ZIP", &["zip"]).set_file_name("fabrica.zip").save_file() } else { d.pick_folder() };
                if let Some(c) = escolha {
                    e.destino = c.display().to_string();
                }
            }
        });
    });
    if let Some(t) = &e.trabalho {
        let (feitos, total) = t.ctl.progresso();
        ui.add(egui::ProgressBar::new(t.ctl.fracao().unwrap_or(0.)).text(format!("{} {}/{total}", tr("Recalculando as peças"), feitos.min(total))));
        if ui.button(tr("Cancelar")).on_hover_text(tr("Para a geração e não grava nada.")).clicked() {
            t.ctl.cancelar();
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        return;
    }
    let mut confirmar = false;
    let pode = !e.destino.trim().is_empty();
    ui.add_enabled_ui(pode, |ui| {
        if crate::barra_comando::botao_principal(ui, tr("Gerar pacote de fábrica").to_string(), 200.).on_hover_text(tr("Confere as peças e grava. Se faltar um dado, mostra a lista antes de gravar.")).clicked() {
            e.comecar(p.root.clone(), false, Some(ui.ctx().clone()));
        }
    });
    match &e.resultado {
        Some(Ok(Resposta::Faltas(l))) => {
            ui.separator();
            ui.label(RichText::new(tr("Falta dado: nada foi gravado ainda")).color(ui.visuals().warn_fg_color).strong());
            egui::ScrollArea::vertical().max_height(180.).id_salt("fab_faltas").show(ui, |ui| l.iter().for_each(|p| linha_da_pendencia(ui, p)));
            confirmar = ui.button(tr("Gerar mesmo assim")).on_hover_text(tr("Grava o que dá para gravar; o que ficou faltando vai anotado no manifesto do pacote.")).clicked();
        }
        Some(Ok(Resposta::Gravado { destino, arquivos, pendencias })) => {
            ui.separator();
            ui.label(RichText::new(format!("{} · {} {}", tr("Pacote gravado"), arquivos.len(), tr("arquivos"))).strong()).on_hover_text(destino.display().to_string());
            egui::ScrollArea::vertical().max_height(180.).id_salt("fab_arquivos").show(ui, |ui| {
                pendencias.iter().for_each(|p| linha_da_pendencia(ui, p));
                for n in arquivos {
                    ui.add(egui::Label::new(RichText::new(n).monospace().small()).wrap());
                }
            });
        }
        Some(Err(x)) => {
            ui.label(RichText::new(tr_erro(x)).color(ui.visuals().error_fg_color));
        }
        None => {}
    }
    if confirmar {
        e.comecar(p.root.clone(), true, Some(ui.ctx().clone()));
    }
}

fn tr_erro(x: &str) -> String {
    if x == fenkra_pacote::fabrica::SEM_LIBERADA {
        return tr("nenhuma peça liberada no projeto").to_string();
    }
    crate::i18n::tr_msg(&x).to_string()
}

impl App {
    /// `FENKRA_DEMO_PROJETO=fabrica`: duas chapas e um quadro liberados, a janela na aba do pacote.
    /// `FENKRA_DEMO_FABRICA=faltas` mostra o aviso antes de gerar (tampa sem material); outro valor
    /// não vazio confere o projeto liberado (sem montagem, também avisa antes de gravar).
    pub(super) fn demo_fabrica(&mut self) {
        let modo = std::env::var("FENKRA_DEMO_FABRICA").unwrap_or_default();
        let pasta = std::env::temp_dir().join(format!("fenkra-demo-fabrica-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let Ok(p) = montar_demo(&pasta, modo == "faltas") else { return };
        self.project = Some(p);
        self.left = LeftTab::Projeto;
        self.started = true;
        self.abrir_liberacao(2);
        if !modo.is_empty() {
            let Some(p) = &self.project else { return };
            super::liberacao_ui::demo_na_aba(|f| {
                f.preparar(p);
                f.so_liberadas = modo != "faltas";
                f.comecar(p.root.clone(), false, None);
                f.colher(true);
            });
        }
    }
}

/// Projeto do aceite: chapa com furo, tampa e quadro de tubo quadrado.
fn montar_demo(pasta: &Path, com_falta: bool) -> fenkra_project::PResult<Project> {
    use fenkra_core::*;
    let s = |x: &str| x.to_string();
    let chapa = |nome: &str, esp: &str, tam: [f64; 2]| {
        let mut d = Document::new(nome);
        d.sheet = Some(SheetParams { thickness: s(esp), radius: s("2"), k: s("0.44"), ..Default::default() });
        let mut data = SketchData::default();
        {
            let mut al = || d.alloc();
            data.add_rect(&mut al, [0., 0.], tam, false);
        }
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
        d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
        d
    };
    let mut quadro = Document::new("Quadro");
    let v = [[0., 0., 0.], [600., 0., 0.], [600., 400., 0.], [0., 400., 0.]];
    let paths = (0..4).map(|i| CurveRef::Ref(quadro.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(v[i]), b: PointRef::Fixed(v[(i + 1) % 4]), start: s("0"), end: s("0") }))).collect();
    quadro.add_feature(FeatureKind::StructMember(StructMember { paths, family: s("Tubo quadrado"), designation: s("TQ 40x3"), kind: SectionKind::TuboQuadrado, dims: vec![s("40"), s("3")], anchor: 0, angle: s("0"), off_x: s("0"), off_y: s("0"), ext1: s("0"), ext2: s("0"), corner: CornerMode::MeiaEsquadria, gap: s("0"), joints: vec![], material: String::new(), mirror: false, tube_bend: None, fit: Default::default() }));
    let mut tampa = chapa("Tampa", "3", [600., 400.]);
    if com_falta {
        tampa.props.material = String::new();
    }
    std::fs::create_dir_all(pasta)?;
    let mut p = Project::create(pasta, "Bancada")?;
    for d in [quadro, chapa("Sapata", "8", [80., 80.]), tampa] {
        let id = p.add_document(d)?;
        p.release(id, "primeira")?;
    }
    Ok(p)
}
