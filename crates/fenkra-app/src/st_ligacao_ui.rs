// SPDX-License-Identifier: LGPL-2.1-or-later
//! B628: painel do assistente de ligações. Escolhe o tipo pela miniatura, aponta o membro (lista ou
//! clique numa face) e mostra o que será criado, os avisos e o pré-dimensionamento. A prévia no 3D é
//! o próprio comando recalculado. Campo vazio = valor sugerido pelo perfil.

use crate::editor::section;
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::*;
use fenkra_solidos::ligacoes::{self, PontaDisponivel};

fn icone(t: TipoLigacao) -> &'static str {
    match t {
        TipoLigacao::PlacaDeBase => "st_lig_base",
        TipoLigacao::Emenda => "st_lig_emenda",
        TipoLigacao::PlacaDeTopo => "st_lig_topo",
        TipoLigacao::Cantoneira => "st_lig_cant",
        TipoLigacao::Dobradica => "st_lig_dobradica",
    }
}

fn ajuda(t: TipoLigacao) -> &'static str {
    match t {
        TipoLigacao::PlacaDeBase => "Chapa sob a ponta do pilar, com chumbadores, solda e nervuras opcionais.",
        TipoLigacao::Emenda => "Chapas de alma e de mesas unindo duas vigas alinhadas; em tubos, placas de topo.",
        TipoLigacao::PlacaDeTopo => "Chapa soldada na ponta da viga e parafusada no apoio ou na chapa da outra viga.",
        TipoLigacao::Cantoneira => "Cantoneiras na alma da viga, presas à face do apoio.",
        TipoLigacao::Dobradica => "Duas folhas e um pino entre dois montantes paralelos, parafusadas ou soldadas.",
    }
}

/// Ponta escolhida para começar: a mais perto do ponto clicado, ou a primeira da lista.
pub fn nova(doc: &Document, ponto: Option<[f64; 3]>) -> Option<Ligacao> {
    let todas = ligacoes::pontas(doc);
    let a = match ponto {
        Some(p) => ligacoes::ponta_mais_perto(doc, p)?,
        None => todas.first()?.ponta,
    };
    Some(Ligacao::nova(TipoLigacao::PlacaDeBase, a, outra_ponta(&todas, a)))
}

/// A ponta de outro membro mais perto de `a`.
fn outra_ponta(todas: &[PontaDisponivel], a: PontaRef) -> Option<PontaRef> {
    let p = todas.iter().find(|x| x.ponta == a)?.posicao;
    let d = |q: [f64; 3]| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>();
    todas.iter().filter(|x| (x.ponta.membro, x.ponta.trecho) != (a.membro, a.trecho)).min_by(|a, b| d(a.posicao).total_cmp(&d(b.posicao))).map(|x| x.ponta)
}

/// B561: a ponta do membro na caixa de seleção comum: a face clicada troca, o ✎ abre a lista.
fn lista(ui: &mut egui::Ui, id: &str, rotulo: &str, todas: &[PontaDisponivel], atual: &mut PontaRef, picked: &[PontaRef], dica: &str) {
    let nome = |p: &PontaRef| todas.iter().find(|x| x.ponta == *p).map(|x| x.nome.clone()).unwrap_or_else(|| tr("(escolha)").into());
    let vazio = Some(PontaRef { membro: Id(0), trecho: 0, fim: false });
    let c = crate::campo_unico::Unico { salt: id, label: rotulo, espera: crate::entradas::Espera::Face, vazio, nome: &nome, menu: None, so_3d: false, doc: None };
    crate::campo_unico::um(ui, c, atual, picked, &mut |ui, v| {
        let largura = crate::ui_ext::largura_lista(ui, 240.);
        egui::ComboBox::from_id_salt(id).width(largura).truncate().selected_text(nome(v)).show_ui(ui, |ui| {
            for x in todas {
                ui.selectable_value(v, x.ponta, &x.nome);
            }
        });
    })
    .on_hover_text(tr(dica));
}

/// Campo que aceita vazio (automático) ou uma expressão.
fn campo(ui: &mut egui::Ui, rotulo: &str, valor: &mut String, unidade: &str, dica: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([96., 18.], egui::Label::new(tr(rotulo)).truncate()).on_hover_text(tr(dica));
        let largura = (crate::ui_ext::sobra(ui) - 40.).clamp(40., 110.);
        ui.add(egui::TextEdit::singleline(valor).hint_text(tr("auto")).desired_width(largura)).on_hover_text(tr(dica));
        ui.label(RichText::new(unidade).weak().small());
    });
}

pub fn painel(ui: &mut egui::Ui, doc: &Document, l: &mut Ligacao, picked_faces: &[[f64; 3]]) {
    let todas = ligacoes::pontas(doc);
    if let Some(p) = l.clique.take() {
        if let Some(q) = ligacoes::ponta_mais_perto(doc, p) {
            l.a = q;
        }
    }
    section(ui, "Assistente de ligações");
    ui.horizontal_wrapped(|ui| {
        for t in TipoLigacao::TODOS {
            let imagem = egui::Image::new(crate::icons::get(icone(t))).fit_to_exact_size(egui::vec2(36., 36.));
            if ui.add(egui::Button::image(imagem).selected(l.tipo == t)).on_hover_text(format!("{}\n{}", tr(t.rotulo()), tr(ajuda(t)))).clicked() {
                l.tipo = t;
                if t.precisa_de_dois() && l.b.is_none() {
                    l.b = outra_ponta(&todas, l.a);
                }
            }
        }
    });
    ui.label(RichText::new(tr(l.tipo.rotulo())).strong());
    ui.add(egui::Label::new(RichText::new(tr(ajuda(l.tipo))).weak().small()).wrap());

    let (ra, rb) = match l.tipo {
        TipoLigacao::PlacaDeBase => ("Ponta do pilar", ""),
        TipoLigacao::Emenda => ("Primeira viga", "Segunda viga"),
        TipoLigacao::PlacaDeTopo => ("Ponta da viga", "Apoio ou outra viga"),
        TipoLigacao::Cantoneira => ("Ponta da viga", "Apoio"),
        TipoLigacao::Dobradica => ("Montante fixo", "Montante da porta"),
    };
    let picked: Vec<PontaRef> = picked_faces.iter().filter_map(|p| ligacoes::ponta_mais_perto(doc, *p)).collect();
    lista(ui, "lig_a", ra, &todas, &mut l.a, &picked, "Membro e ponta onde a ligação nasce.");
    if l.tipo.precisa_de_dois() {
        let vazio = PontaRef { membro: Id(0), trecho: 0, fim: false };
        let mut b = l.b.unwrap_or(vazio);
        lista(ui, "lig_b", rb, &todas, &mut b, &picked, "O outro membro da ligação.");
        l.b = (b.membro != Id(0)).then_some(b);
    } else {
        ui.add(egui::Label::new(RichText::new(tr("Ou clique a face da ponta no 3D.")).weak().small()).wrap());
    }

    if matches!(l.tipo, TipoLigacao::PlacaDeTopo | TipoLigacao::Cantoneira | TipoLigacao::Dobradica) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut l.fixacao, Fixacao::Parafusado, tr("Parafusado"));
            ui.selectable_value(&mut l.fixacao, Fixacao::Soldado, tr("Soldado"));
        });
    }

    section(ui, "Medidas");
    if l.tipo == TipoLigacao::Dobradica {
        ui.label(tr("Modelo"));
        let largura = crate::ui_ext::largura_lista(ui, 220.);
        let padrao = ligacoes::DOBRADICAS[1].0;
        let atual = if l.modelo.is_empty() { padrao.to_string() } else { l.modelo.clone() };
        egui::ComboBox::from_id_salt("lig_modelo").width(largura).truncate().selected_text(&atual).show_ui(ui, |ui| {
            for d in ligacoes::DOBRADICAS {
                ui.selectable_value(&mut l.modelo, d.0.to_string(), d.0);
            }
        });
        ui.add(egui::Label::new(RichText::new(tr("Medidas de exemplo, editáveis: não são de um fabricante.")).weak().small()).wrap());
        campo(ui, "Posição", &mut l.posicao, "mm", "Do início do montante fixo ao meio da dobradiça. Ex.: 250.");
        campo(ui, "Altura", &mut l.altura, "mm", "Altura da dobradiça. Ex.: 100.");
        campo(ui, "Largura aberta", &mut l.largura, "mm", "Soma das duas folhas. Ex.: 80.");
        campo(ui, "Espessura", &mut l.espessura, "mm", "Espessura da folha. Ex.: 3.");
        campo(ui, "Furos por folha", &mut l.linhas, "", "Quantos parafusos em cada folha. Ex.: 3.");
        crate::inverter::botao(ui, &mut l.inverter);
    } else {
        campo(ui, "Espessura", &mut l.espessura, "mm", "Espessura da chapa. Ex.: 12.5.");
        if matches!(l.tipo, TipoLigacao::PlacaDeBase | TipoLigacao::PlacaDeTopo) {
            campo(ui, "Largura", &mut l.largura, "mm", "Largura da chapa. Ex.: 240.");
            campo(ui, "Altura", &mut l.altura, "mm", "Altura da chapa. Ex.: 340.");
        }
        campo(ui, "Na vertical", &mut l.linhas, "", "Parafusos ou chumbadores na vertical, por coluna. Ex.: 4.");
        if matches!(l.tipo, TipoLigacao::PlacaDeBase | TipoLigacao::Emenda) {
            campo(ui, "Colunas", &mut l.colunas, "", "Colunas de parafusos (na emenda, por lado). Ex.: 2.");
        }
        campo(ui, "Até a borda", &mut l.borda, "mm", "Do centro do furo à borda da chapa. Ex.: 30.");
        if l.tipo != TipoLigacao::PlacaDeBase {
            campo(ui, "Entre furos", &mut l.passo, "mm", "Distância entre centros. Ex.: 60.");
        }
    }
    campo(ui, "Parafuso", &mut l.parafuso, "", "Tamanho métrico. Ex.: M16.");
    {
        campo(ui, "Perna da solda", &mut l.perna, "mm", "Perna do filete. Ex.: 5.");
    }
    match l.tipo {
        TipoLigacao::PlacaDeBase => {
            campo(ui, "Embutido", &mut l.embutimento, "mm", "Comprimento do chumbador dentro do concreto. Ex.: 400.");
            crate::editor::check(ui, &mut l.nervuras, "Nervuras");
        }
        TipoLigacao::Emenda => {
            let (mut alma, mut mesas) = (!l.sem_alma, !l.sem_mesas);
            crate::editor::check(ui, &mut alma, "Chapas de alma");
            crate::editor::check(ui, &mut mesas, "Chapas de mesas");
            (l.sem_alma, l.sem_mesas) = (!alma, !mesas);
        }
        _ => {}
    }

    if l.tipo != TipoLigacao::Dobradica {
        section(ui, "Esforços (opcional)");
        campo(ui, "Normal N", &mut l.n, "kN", "Na base, compressão positiva. Ex.: 120.");
        campo(ui, "Cortante V", &mut l.v, "kN", "Força cortante. Ex.: 40.");
        campo(ui, "Momento M", &mut l.m, "kN·m", "Momento fletor. Ex.: 15.");
    }

    section(ui, "O que será criado");
    let quebrado = |ui: &mut egui::Ui, t: RichText| {
        ui.add(egui::Label::new(t).wrap());
    };
    match ligacoes::projetar(doc, l) {
        Ok(r) => {
            for t in &r.adotado {
                quebrado(ui, RichText::new(t).small());
            }
            let aviso = ui.visuals().warn_fg_color;
            for t in &r.avisos {
                quebrado(ui, RichText::new(format!("⚠ {}", tr(t))).small().color(aviso));
            }
            if let Some(u) = r.utilizacao {
                let t = RichText::new(format!("{}: {:.0} %", tr("Utilização"), u * 100.)).strong();
                quebrado(ui, if u > 1. { t.color(aviso) } else { t });
            }
            for t in &r.contas {
                quebrado(ui, RichText::new(t).weak().small());
            }
        }
        Err(e) => quebrado(ui, RichText::new(crate::i18n::tr_msg(&e).to_string()).color(ui.visuals().error_fg_color)),
    }
    quebrado(ui, RichText::new(tr("Cálculo de pré-dimensionamento: confira com o projeto estrutural.")).weak().small());
}

/// Desenvolvimento (`FENKRA_DEMO_LIGACAO=base|emenda|porta`): os três exemplos do item, para captura.
pub fn exemplo(qual: &str) -> Document {
    let s = |x: &str| x.to_string();
    let mut d = Document::new(match qual {
        "emenda" => "Emenda de viga",
        "porta" => "Porta com dobradiças",
        _ => "Placa de base",
    });
    let mut membro = |d: &mut Document, a: [f64; 3], b: [f64; 3], tubo: bool| {
        let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
        let (family, designation, kind, dims) = if tubo {
            ("Tubo quadrado", "40x2", SectionKind::TuboQuadrado, vec![s("40"), s("2")])
        } else {
            ("Perfil W (laminado)", "W200x15", SectionKind::PerfilI, vec![s("200"), s("100"), s("4.3"), s("5.2")])
        };
        let id = d.add_feature(FeatureKind::StructMember(StructMember {
            paths: vec![l],
            family: s(family),
            designation: s(designation),
            kind,
            dims,
            anchor: 0,
            angle: s("0"),
            off_x: s("0"),
            off_y: s("0"),
            ext1: s("0"),
            ext2: s("0"),
            corner: CornerMode::Nenhum,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit: Default::default(),
        }));
        PontaRef { membro: id, trecho: 0, fim: false }
    };
    match qual {
        "emenda" => {
            let a = membro(&mut d, [-600., 0., 0.], [0., 0., 0.], false);
            let b = membro(&mut d, [0., 0., 0.], [600., 0., 0.], false);
            let _ = ligacoes::criar(&mut d, Ligacao::nova(TipoLigacao::PlacaDeTopo, PontaRef { fim: true, ..a }, Some(b)));
        }
        "porta" => {
            let a = membro(&mut d, [0., 0., 0.], [0., 0., 900.], true);
            let b = membro(&mut d, [46., 0., 0.], [46., 0., 900.], true);
            for (pos, fixacao) in [("200", Fixacao::Parafusado), ("700", Fixacao::Soldado)] {
                let mut l = Ligacao::nova(TipoLigacao::Dobradica, a, Some(b));
                (l.posicao, l.fixacao) = (s(pos), fixacao);
                let _ = ligacoes::criar(&mut d, l);
            }
        }
        _ => {
            let a = membro(&mut d, [0., 0., 0.], [0., 0., 600.], false);
            let mut l = Ligacao::nova(TipoLigacao::PlacaDeBase, a, None);
            (l.nervuras, l.n, l.m) = (true, s("120"), s("15"));
            let _ = ligacoes::criar(&mut d, l);
        }
    }
    for r in &mut d.references {
        r.visible = false;
    }
    d
}
