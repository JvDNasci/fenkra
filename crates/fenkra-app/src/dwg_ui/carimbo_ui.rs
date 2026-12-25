// SPDX-License-Identifier: LGPL-2.1-or-later
//! B602: importar o carimbo (ou a folha) de um DXF ou DWG e conferir os campos.
//!
//! A tela de conferência é a própria folha à esquerda e a lista de campos no painel à direita: um
//! clique escolhe o campo ou marca um lugar novo, e a lista diz de onde veio cada sugestão, quanto se
//! confia nela e que valor ela mostra. A leitura e o reconhecimento moram em
//! `fenkra_desenho::carimbo`.

use super::*;
use crate::theme;
use fenkra_desenho::carimbo::{self as cb, Confianca, Modo, Opcoes};
use fenkra_desenho::modelo_folha::{self as mf, ModeloFolha};

/// Estado da conferência.
#[derive(Default)]
pub struct Estado {
    /// `uid` do modelo em conferência
    pub editando: Option<String>,
    /// desenho de antes: Cancelar volta para ele
    antes: Option<Drawing>,
    sel: Option<usize>,
    /// nome e bytes do DXF, para reimportar com outra escala ou modo
    arquivo: Option<(String, Vec<u8>)>,
    escala: f64,
    modo: Modo,
    avisos: Vec<(&'static str, String)>,
    pub(super) aviso: Option<(String, bool)>,
}

/// Lê o arquivo; o DWG passa antes pelo conversor que já existe.
fn ler_dxf(p: &std::path::Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if fenkra_conversor::dwg::e_dwg(&bytes) {
        return fenkra_conversor::dwg::para_dxf(p).map_err(|e| e.to_string());
    }
    Ok(bytes)
}

/// Importa um arquivo do disco para a folha atual.
pub fn importar_arquivo(st: &mut DwgState, p: &std::path::Path) {
    let nome = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let feito = ler_dxf(p).and_then(|b| importar_bytes(st, &nome, b));
    if let Err(e) = feito {
        st.carimbo.aviso = Some((format!("{}: {e}", tr("Não importou o carimbo")), true));
    }
}

/// Importa o conteúdo de um DXF e abre a conferência.
pub fn importar_bytes(st: &mut DwgState, nome: &str, bytes: Vec<u8>) -> Result<(), String> {
    let i = cb::importar(&bytes, nome, &Opcoes::default())?;
    super::esboco_ui::concluir(st);
    super::bloco_ui::concluir(st);
    let antes = st.d.clone();
    let uid = i.modelo.uid.clone();
    let folha = st.sheet;
    st.d.aplicar_modelo(folha, i.modelo);
    comecar(st, uid, antes);
    st.carimbo.escala = i.escala;
    st.carimbo.avisos = i.avisos;
    st.carimbo.arquivo = Some((nome.to_string(), bytes));
    Ok(())
}

fn comecar(st: &mut DwgState, uid: String, antes: Drawing) {
    st.tool = None;
    st.clicks.clear();
    st.sel = None;
    st.focus = None;
    st.props_open = false;
    st.origin = None;
    st.carimbo = Estado { editando: Some(uid), antes: Some(antes), ..Default::default() };
}

/// Reabre a conferência do carimbo da folha atual. `false` se a folha não usa um carimbo importado.
pub fn abrir(st: &mut DwgState) -> bool {
    let Some(uid) = st.d.sheet(st.sheet).and_then(|sh| st.d.modelo_da_folha(sh)).filter(|m| m.arte.is_some()).map(|m| m.uid.clone()) else { return false };
    let antes = st.d.clone();
    comecar(st, uid, antes);
    true
}

/// Fecha mantendo o que foi feito. Lugar marcado sem propriedade escolhida não fica.
pub fn concluir(st: &mut DwgState) {
    if let Some(mut m) = modelo(st) {
        if let Some(a) = m.arte.as_mut() {
            for i in (0..a.campos.len()).rev() {
                if a.campos[i].origem == cb::Origem::Manual && a.campos[i].propriedade.is_empty() {
                    a.remover_campo(i);
                }
            }
        }
        st.d.atualizar_modelo(m);
    }
    st.carimbo = Estado::default();
}

pub fn cancelar(st: &mut DwgState) {
    if let Some(antes) = st.carimbo.antes.take() {
        st.d = antes;
    }
    st.carimbo = Estado::default();
}

pub fn esc(st: &mut DwgState) -> bool {
    if st.carimbo.editando.is_none() {
        return false;
    }
    if st.carimbo.sel.take().is_none() {
        concluir(st);
    }
    true
}

fn modelo(st: &DwgState) -> Option<ModeloFolha> {
    st.d.modelo(st.carimbo.editando.as_ref()?).cloned()
}

/// Desenha as caixas dos campos sobre a folha e trata o clique.
pub(super) fn tratar(painter: &egui::Painter, ui: &egui::Ui, st: &mut DwgState, resp: &egui::Response, mouse: Option<V2>, to_scr: &dyn Fn(V2) -> Pos2) {
    let Some(m) = modelo(st) else { return };
    let Some(a) = &m.arte else { return };
    let Some(folha) = st.d.sheet(st.sheet).map(|s| s.size()) else { return };
    let o = m.origem_da_arte(folha);
    let acc = theme::accent(ui.visuals()); // estilo: selecao (campo ligado e escolhido)
    let duvida = ui.visuals().warn_fg_color; // estilo: aviso (sugestão a confirmar)
    for (i, c) in a.campos.iter().enumerate() {
        let (lo, hi) = c.caixa;
        let r = Rect::from_two_pos(to_scr([lo[0] + o[0], lo[1] + o[1]]), to_scr([hi[0] + o[0], hi[1] + o[1]])).shrink(1.);
        let cor = if c.ligado { acc } else { duvida };
        if st.carimbo.sel == Some(i) {
            painter.rect_filled(r, 2., cor.gamma_multiply(0.22));
            painter.rect_stroke(r, 2., Stroke::new(2.5, cor), egui::StrokeKind::Inside);
        } else if c.ligado {
            painter.rect_stroke(r, 2., Stroke::new(1.2, cor), egui::StrokeKind::Inside);
        } else {
            // sugestão ainda não ligada: contorno tracejado
            let v = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            painter.extend(egui::Shape::dashed_line(&v, Stroke::new(1.2, cor), 5., 4.));
        }
    }
    let Some(p) = mouse.map(|p| [p[0] - o[0], p[1] - o[1]]) else { return };
    if a.campo_em(p).is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !resp.clicked_by(egui::PointerButton::Primary) || p[0] < 0. || p[1] < 0. || p[0] > a.largura || p[1] > a.altura {
        return;
    }
    if let Some(i) = a.campo_em(p) {
        st.carimbo.sel = Some(i);
        return;
    }
    // clique no vazio: só marca quando o lugar é uma caixa, não a folha toda
    let (lo, hi) = a.celula(p);
    if a.inteira && (hi[0] - lo[0]) * (hi[1] - lo[1]) > 0.15 * a.largura * a.altura {
        st.carimbo.sel = None;
        return;
    }
    let mut novo = m.clone();
    if let Some(a) = novo.arte.as_mut() {
        st.carimbo.sel = Some(a.campo_manual(p));
    }
    st.d.atualizar_modelo(novo);
}

/// Propriedades oferecidas na lista de um campo.
fn opcoes(atual: &str, do_desenho: &[(String, String)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![("{folha}/{folhas}".into(), tr("folha n de m").into())];
    v.extend(FIELDS.iter().map(|(k, d)| (k.to_string(), tr(d).to_string())));
    for (k, _) in do_desenho {
        let k = format!("{{{}}}", layout::chave_de_campo(k));
        if !v.iter().any(|x| x.0 == k) {
            v.push((k, tr("propriedade personalizada").to_string()));
        }
    }
    if !atual.is_empty() && !v.iter().any(|x| x.0 == atual) {
        v.push((atual.to_string(), tr("propriedade personalizada").to_string()));
    }
    v
}

fn origem_txt(o: &cb::Origem) -> &'static str {
    match o {
        cb::Origem::Atributo(_) => "atributo de bloco",
        cb::Origem::Marca => "marca {{campo}}",
        cb::Origem::Rotulo(_) => "rótulo conhecido",
        cb::Origem::Manual => "marcado por você",
    }
}

/// Painel da conferência. Devolve se tomou o painel.
pub(super) fn painel(ui: &mut egui::Ui, st: &mut DwgState) -> bool {
    let Some(uid) = st.carimbo.editando.clone() else { return false };
    let Some(original) = modelo(st).filter(|m| m.arte.is_some()) else {
        st.carimbo = Estado::default();
        return false;
    };
    let mut m = original.clone();
    let Some(sh) = st.d.sheet(st.sheet).cloned() else { return false };
    let valores = layout::sheet_fields(&st.d, &sh, &mut st.models);
    ui.heading(tr("Conferir carimbo"));
    ui.label(RichText::new(tr("Confira cada campo. Clique num lugar da folha para escolher o campo ou marcar um novo. Contorno cheio: preenchido; tracejado: só sugestão.")).weak().small());
    if let Some((t, erro)) = &st.carimbo.aviso {
        ui.colored_label(if *erro { ui.visuals().error_fg_color } else { theme::accent(ui.visuals()) }, t);
    }
    for (frase, detalhe) in &st.carimbo.avisos {
        let t = if detalhe.is_empty() { tr(frase).to_string() } else { format!("{}: {detalhe}", tr(frase)) };
        ui.label(RichText::new(format!("⚠ {t}")).color(ui.visuals().warn_fg_color).small());
    }
    ui.horizontal(|ui| {
        ui.label(tr("Nome do modelo"));
        ui.text_edit_singleline(&mut m.nome).on_hover_text(tr("Nome com que o modelo aparece na lista de modelos de folha. Ex.: A3 da oficina"));
    });
    let a = m.arte.as_mut().expect("conferido acima");
    let [w, h] = sh.size();
    ui.label(RichText::new(format!("{} {} ({w:.0} × {h:.0} mm) · {}", tr("Formato"), sh.format.label(), if a.inteira { tr("folha inteira") } else { tr("só o carimbo") })).small());
    if st.carimbo.arquivo.is_some() {
        egui::CollapsingHeader::new(tr("Escala e modo da importação")).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("mm por unidade"));
                ui.add(egui::DragValue::new(&mut st.carimbo.escala).range(0.0001..=1000.).speed(0.01).max_decimals(4)).on_hover_text(tr("Quanto vale uma unidade do arquivo. Ex.: 25,4 para um desenho em polegadas"));
                egui::ComboBox::from_id_salt("carimbo_modo").selected_text(tr(st.carimbo.modo.label())).show_ui(ui, |ui| {
                    for x in Modo::TODOS {
                        ui.selectable_value(&mut st.carimbo.modo, x, tr(x.label()));
                    }
                });
            });
            if ui.button(tr("Reimportar")).on_hover_text(tr("Lê o arquivo de novo com a escala e o modo escolhidos; os ajustes dos campos voltam à sugestão")).clicked() {
                let (nome, bytes) = st.carimbo.arquivo.clone().expect("conferido");
                match cb::importar(&bytes, &nome, &Opcoes { escala: Some(st.carimbo.escala), modo: st.carimbo.modo }) {
                    Ok(i) => {
                        st.carimbo.avisos = i.avisos;
                        st.carimbo.sel = None;
                        m = ModeloFolha { uid: uid.clone(), nome: m.nome.clone(), ..i.modelo };
                        st.d.aplicar_modelo(sh.id, m.clone());
                        st.origin = None;
                    }
                    Err(e) => st.carimbo.aviso = Some((e, true)),
                }
            }
        });
    }
    if m.formato != original.formato || st.carimbo.editando.is_none() {
        return true;
    }
    let a = m.arte.as_mut().expect("carimbo importado");
    ui.separator();
    // ---------- campos
    let ligados = a.campos.iter().filter(|c| c.ligado).count();
    ui.label(RichText::new(format!("{} ({ligados} / {})", tr("Campos"), a.campos.len())).strong());
    if a.campos.is_empty() {
        ui.label(RichText::new(tr("Nenhum campo reconhecido. Clique na folha onde entra cada valor.")).weak());
    }
    let esperando = a.campos.iter().filter(|c| !c.ligado && !c.propriedade.is_empty() && c.confianca >= Confianca::Media).count();
    if esperando > 0 && ui.button(format!("{} ({esperando})", tr("Ligar as sugestões de confiança média"))).on_hover_text(tr("Liga de uma vez os rótulos conhecidos com espaço ao lado; confira na folha depois")).clicked() {
        a.ligar(Confianca::Media);
    }
    let cortados = a.cortados(&valores);
    let mut tirar = None;
    for (i, c) in a.campos.iter_mut().enumerate() {
        let marcado = st.carimbo.sel == Some(i);
        let cor_conf = match c.confianca {
            Confianca::Alta => theme::accent(ui.visuals()),
            Confianca::Media => ui.visuals().warn_fg_color,
            Confianca::Baixa => ui.visuals().error_fg_color,
        };
        let moldura = egui::Frame::group(ui.style()).fill(if marcado { ui.visuals().selection.bg_fill.gamma_multiply(0.35) } else { Color32::TRANSPARENT });
        let r = moldura.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let dica = tr("Ligado: o valor aparece na folha. Desligado: fica o texto do arquivo");
                if ui.add_enabled(!c.propriedade.is_empty(), egui::Checkbox::without_text(&mut c.ligado)).on_hover_text(dica).changed() {
                    st.carimbo.sel = Some(i);
                }
                let nome = c.nome();
                let nome = if nome.is_empty() { tr("Lugar marcado").to_string() } else { nome };
                if ui.add(egui::Label::new(RichText::new(nome).strong()).sense(egui::Sense::click()).truncate()).clicked() {
                    st.carimbo.sel = Some(i);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("🗑").on_hover_text(tr("Tira o campo; o texto do arquivo volta")).clicked() {
                        tirar = Some(i);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if c.origem != cb::Origem::Manual {
                    ui.label(RichText::new(tr(c.confianca.label())).color(cor_conf).small());
                }
                ui.label(RichText::new(tr(origem_txt(&c.origem))).weak().small());
            });
            let antes = c.propriedade.clone();
            egui::ComboBox::from_id_salt(("carimbo_prop", i)).width(ui.available_width() - 4.).selected_text(if c.propriedade.is_empty() { tr("Escolha a propriedade").to_string() } else { c.propriedade.clone() }).show_ui(ui, |ui| {
                for (k, d) in opcoes(&c.propriedade, &st.d.propriedades) {
                    ui.selectable_value(&mut c.propriedade, k.clone(), format!("{k}  {d}"));
                }
            });
            if antes != c.propriedade {
                // escolher a propriedade é confirmar o campo
                c.ligado = true;
                st.carimbo.sel = Some(i);
            }
            if marcado {
                ui.horizontal(|ui| {
                    ui.label(tr("Texto"));
                    ui.add(egui::TextEdit::singleline(&mut c.propriedade).desired_width(ui.available_width() - 4.)).on_hover_text(tr("Texto e campos entre chaves. Ex.: Peso: {massa}"));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Altura (mm)"));
                    ui.add(crate::ui_ext::dv(&mut c.altura).range(cb::ALTURA_MINIMA..=30.).speed(0.1).dica(tr("Altura do texto; ele encolhe sozinho até 1,8 mm se não couber")));
                    for al in mf::Alinhamento::TODOS {
                        ui.selectable_value(&mut c.alinhar, al, tr(al.label()));
                    }
                });
                ui.checkbox(&mut c.negrito, tr("Negrito"));
            }
            if c.ligado && !c.propriedade.is_empty() {
                let v = fenkra_desenho::resolve(&c.propriedade, &valores);
                ui.label(RichText::new(if v.is_empty() { format!("→ {}", tr("vazio nesta peça")) } else { format!("→ {v}") }).small());
            }
            if cortados.contains(&i) {
                ui.colored_label(ui.visuals().error_fg_color, RichText::new(tr("Texto longo demais para a caixa: saiu cortado")).small());
            }
        });
        if marcado && ui.input(|i| i.pointer.any_released()) {
            r.response.scroll_to_me(None);
        }
    }
    if let Some(i) = tirar {
        a.remover_campo(i);
        st.carimbo.sel = None;
    }
    if a.camadas.len() > 1 {
        egui::CollapsingHeader::new(tr("Camadas do arquivo")).show(ui, |ui| {
            for k in &mut a.camadas {
                ui.checkbox(&mut k.ligada, &k.nome);
            }
        });
    }
    if m != original {
        st.d.atualizar_modelo(m.clone());
    }
    ui.separator();
    biblioteca(ui, st, &m, &uid);
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button(tr("✔ Concluir")).on_hover_text(tr("Fecha a conferência mantendo o carimbo (Esc)")).clicked() {
            concluir(st);
        }
        if ui.button(tr("✖ Cancelar")).on_hover_text(tr("Fecha e desfaz a importação e os ajustes")).clicked() {
            cancelar(st);
        }
    });
    true
}

/// Guardar, levar para outra folha e trazer de volta.
fn biblioteca(ui: &mut egui::Ui, st: &mut DwgState, m: &ModeloFolha, uid: &str) {
    let gravado = |r: Result<std::path::PathBuf, String>| match r {
        Ok(p) => (format!("{}: {}", tr("Modelo gravado"), p.display()), false),
        Err(e) => (format!("{}: {e}", tr("Não gravou o modelo")), true),
    };
    let usam = st.d.sheets.iter().filter(|s| s.modelo.as_deref() == Some(uid)).count();
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Gravar na biblioteca")).on_hover_text(tr("Guarda o modelo para escolher em outros desenhos (Novo desenho e Modelo de folha)")).clicked() {
            st.carimbo.aviso = Some(gravado(match mf::pasta_biblioteca() {
                Some(dir) => {
                    let p = dir.join(mf::nome_de_arquivo(&m.nome));
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| m.gravar(&p)).map(|_| p)
                }
                None => Err(tr("Sem pasta de biblioteca neste computador").to_string()),
            }));
        }
        if ui.button(tr("Gravar como…")).on_hover_text(tr("Grava o modelo num arquivo .fkfolha")).clicked() {
            if let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Modelo de folha"), &[mf::EXTENSAO]).set_file_name(mf::nome_de_arquivo(&m.nome)).save_file() {
                st.carimbo.aviso = Some(gravado(m.gravar(&p).map(|_| p)));
            }
        }
        if ui.add_enabled(usam < st.d.sheets.len(), egui::Button::new(tr("Usar em todas as folhas"))).on_hover_text(tr("Todas as folhas do desenho passam a usar este modelo")).clicked() {
            for s in &mut st.d.sheets {
                s.modelo = Some(uid.to_string());
            }
            st.d.sincronizar_folhas();
        }
        if ui.button(tr("Voltar à legenda pronta")).on_hover_text(tr("Esta folha deixa o modelo e volta à legenda da norma do desenho")).clicked() {
            let s = st.sheet;
            st.d.tirar_modelo(s);
            st.carimbo = Estado::default();
        }
    });
}

/// Botão da folha que abre o arquivo do carimbo.
pub(super) fn botao_importar(ui: &mut egui::Ui, st: &mut DwgState) {
    if ui.button(tr("Importar carimbo (DXF/DWG)…")).on_hover_text(tr("Traz o carimbo ou a folha que você já tem e liga cada campo a uma propriedade da peça")).clicked() {
        if let Some(p) = crate::dialogo_dono::novo().add_filter("DXF / DWG", &["dxf", "dwg"]).pick_file() {
            importar_arquivo(st, &p);
        }
    }
    if let Some((t, true)) = &st.carimbo.aviso {
        ui.colored_label(ui.visuals().error_fg_color, t);
    }
}

/// Formato e escala pelo tamanho da peça de origem.
pub(super) fn formato_sugerido(ui: &mut egui::Ui, st: &mut DwgState) {
    let Some(src) = st.source.clone() else { return };
    let Some(dims) = st.models.dimensoes(&src) else { return };
    let (f, escala) = fenkra_desenho::ocupacao::formato_sugerido(dims);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("{}: {} · {}", tr("Sugerido pelo tamanho da peça"), f.label(), scale_text(escala))).small()).on_hover_text(tr("Menor folha em que três vistas cabem, em escala padronizada"));
        if let Some(sh) = st.d.sheets.iter_mut().find(|s| s.id == st.sheet).filter(|s| s.format != f && s.modelo.is_none()) {
            if ui.small_button(tr("Usar")).clicked() {
                sh.format = f;
                sh.portrait = false;
                st.origin = None;
            }
        }
    });
}

/// DXF de demonstração, montado aqui (B602): folha A3 com atributos, marcas e rótulos.
pub(crate) fn dxf_de_exemplo() -> Vec<u8> {
    fn par(s: &mut String, c: i32, v: &str) {
        s.push_str(&format!("{c}\n{v}\n"));
    }
    let mut e = String::new();
    let linha = |e: &mut String, a: [f64; 2], b: [f64; 2], camada: &str| {
        for (c, v) in [(0, "LINE".to_string()), (8, camada.into()), (10, a[0].to_string()), (20, a[1].to_string()), (11, b[0].to_string()), (21, b[1].to_string())] {
            par(e, c, &v);
        }
    };
    let texto = |e: &mut String, p: [f64; 2], h: f64, t: &str, camada: &str| {
        for (c, v) in [(0, "TEXT".to_string()), (8, camada.into()), (10, p[0].to_string()), (20, p[1].to_string()), (40, h.to_string()), (1, t.into())] {
            par(e, c, &v);
        }
    };
    let caixa = |e: &mut String, lo: [f64; 2], hi: [f64; 2], camada: &str| {
        linha(e, lo, [hi[0], lo[1]], camada);
        linha(e, [hi[0], lo[1]], hi, camada);
        linha(e, hi, [lo[0], hi[1]], camada);
        linha(e, [lo[0], hi[1]], lo, camada);
    };
    caixa(&mut e, [0., 0.], [420., 297.], "CORTE");
    caixa(&mut e, [20., 10.], [410., 287.], "MOLDURA");
    caixa(&mut e, [230., 10.], [410., 62.], "MOLDURA");
    for y in [23., 36., 49.] {
        linha(&mut e, [230., y], [410., y], "CARIMBO");
    }
    for (x, y0, y1) in [(290., 10., 49.), (350., 10., 36.)] {
        linha(&mut e, [x, y0], [x, y1], "CARIMBO");
    }
    texto(&mut e, [232., 57.], 2., "OFICINA EXEMPLO", "ROTULOS");
    texto(&mut e, [232., 45.5], 1.8, "MATERIAL", "ROTULOS");
    texto(&mut e, [292., 40.], 3.5, "{{descricao}}", "VALORES");
    texto(&mut e, [352., 32.5], 1.8, "ESCALA", "ROTULOS");
    texto(&mut e, [292., 32.5], 1.8, "MASSA", "ROTULOS");
    texto(&mut e, [232., 32.5], 1.8, "DATA", "ROTULOS");
    texto(&mut e, [292., 19.5], 1.8, "FOLHA", "ROTULOS");
    texto(&mut e, [352., 19.5], 1.8, "REVISÃO", "ROTULOS");
    for (c, v) in [(0, "INSERT"), (8, "VALORES"), (2, "SELO"), (66, "1"), (10, "0"), (20, "0")] {
        par(&mut e, c, v);
    }
    for (p, h, etiqueta, valor) in [([232., 13.], 3.5, "DWG_NO", "000-000"), ([232., 52.], 1.8, "PROJETO", "bancada")] {
        for (c, v) in [(0, "ATTRIB".to_string()), (8, "VALORES".into()), (10, f64::to_string(&p[0])), (20, f64::to_string(&p[1])), (40, f64::to_string(&h)), (1, valor.into()), (2, etiqueta.into())] {
            par(&mut e, c, &v);
        }
    }
    par(&mut e, 0, "SEQEND");
    let mut s = String::new();
    for (c, v) in [(0, "SECTION"), (2, "HEADER"), (9, "$INSUNITS"), (70, "4"), (0, "ENDSEC"), (0, "SECTION"), (2, "TABLES"), (0, "TABLE"), (2, "LAYER")] {
        par(&mut s, c, v);
    }
    for (nome, cor, peso) in [("CORTE", "8", "13"), ("MOLDURA", "7", "70"), ("CARIMBO", "7", "25"), ("ROTULOS", "8", "25"), ("VALORES", "7", "25")] {
        for (c, v) in [(0, "LAYER"), (2, nome), (62, cor), (6, "Continuous"), (370, peso)] {
            par(&mut s, c, v);
        }
    }
    for (c, v) in [(0, "ENDTAB"), (0, "ENDSEC"), (0, "SECTION"), (2, "BLOCKS"), (0, "BLOCK"), (2, "SELO"), (10, "0"), (20, "0"), (0, "ENDBLK"), (0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")] {
        par(&mut s, c, v);
    }
    s.push_str(&e);
    for (c, v) in [(0, "ENDSEC"), (0, "EOF")] {
        par(&mut s, c, v);
    }
    s.into_bytes()
}

/// Desenvolvimento (B602): `FENKRA_DEMO_DWG=carimbo` abre a conferência do exemplo;
/// `carimbo_ligado` liga as sugestões; `carimbo_tabelas` põe tabelas prontas.
pub fn demo(st: &mut DwgState, modo: &str) {
    st.d.tables.clear();
    st.d.notes.clear();
    st.d.dims.clear();
    if importar_bytes(st, "oficina", dxf_de_exemplo()).is_err() {
        return;
    }
    if modo == "carimbo" {
        return;
    }
    if let Some(mut m) = modelo(st) {
        if let Some(a) = m.arte.as_mut() {
            a.ligar(Confianca::Media);
        }
        st.d.atualizar_modelo(m);
    }
    if modo == "carimbo_tabelas" {
        concluir(st);
        for (rev, descricao) in [("A", "Emissão inicial"), ("B", "Furação ajustada ao conjunto da bancada de ensaio e nova tolerância")] {
            st.d.revisoes.push(mf::Revisao { rev: rev.into(), descricao: descricao.into(), data: today(), autor: "AB".into() });
        }
        super::tabelas_prontas_ui::inserir(st, TableKind::Bom);
        super::tabelas_prontas_ui::inserir(st, TableKind::Revisoes);
        st.sel = None;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadro(st: &mut DwgState) {
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420., 1400.))), ..Default::default() };
            let mut saida = ctx.run_ui(raw, |ui| {
                assert!(painel(ui, st));
            });
            saida.textures_delta.clear();
        }
    }

    #[test]
    fn importar_abre_a_conferencia_concluir_mantem_e_cancelar_desfaz() {
        let mut st = DwgState::new(Drawing::new("Suporte", Format::A4), None);
        importar_bytes(&mut st, "oficina", dxf_de_exemplo()).unwrap();
        assert!(st.em_comando() && st.active());
        let m = modelo(&st).unwrap();
        let a = m.arte.as_ref().unwrap();
        // atributo DWG_NO e marca {{descricao}} ligados; os rótulos esperam
        assert_eq!(a.campos.iter().filter(|c| c.ligado).count(), 2, "{:?}", a.campos);
        assert!(a.campos.len() >= 7, "{:?}", a.campos);
        assert_eq!(st.d.sheets[0].format, Format::A3);
        st.carimbo.sel = Some(0);
        quadro(&mut st);
        cancelar(&mut st);
        assert!(st.d.modelos.is_empty() && st.d.sheets[0].format == Format::A4);
        importar_bytes(&mut st, "oficina", dxf_de_exemplo()).unwrap();
        concluir(&mut st);
        assert!(!st.active() && st.d.modelos.len() == 1);
        assert!(abrir(&mut st) && esc(&mut st) && st.carimbo.editando.is_none());
        // arquivo estragado não mexe no desenho
        let antes = st.d.clone();
        assert!(importar_bytes(&mut st, "x", b"0\nSECTION\n".to_vec()).is_err());
        assert_eq!(st.d, antes);
    }

    #[test]
    fn textos_da_conferencia_tem_traducao() {
        crate::i18n::set_english(true);
        let mut faltam = vec![];
        for fonte in [include_str!("carimbo_ui.rs"), include_str!("tabelas_prontas_ui.rs")] {
            let fonte = &fonte[..fonte.find("#[cfg(test)]").unwrap_or(fonte.len())];
            let mut resto = fonte;
            while let Some(i) = resto.find("tr(\"") {
                let depois = &resto[i + 4..];
                let fim = depois.find('"').unwrap();
                if !crate::i18n::tem_traducao(&depois[..fim]) {
                    faltam.push(depois[..fim].to_string());
                }
                resto = &depois[fim..];
            }
        }
        let extras = Modo::TODOS.iter().map(|m| m.label()).chain([Confianca::Alta, Confianca::Media, Confianca::Baixa].iter().map(|c| c.label()));
        for t in extras.chain(["atributo de bloco", "marca {{campo}}", "rótulo conhecido", "marcado por você", "Tabela de solda", "Tabela de revisões"]) {
            if !crate::i18n::tem_traducao(t) {
                faltam.push(t.to_string());
            }
        }
        crate::i18n::set_english(false);
        assert!(faltam.is_empty(), "sem tradução: {faltam:?}");
    }
}
