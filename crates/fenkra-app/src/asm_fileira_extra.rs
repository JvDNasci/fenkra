// SPDX-License-Identifier: LGPL-2.1-or-later
//! Campos da fileira que vieram com o ADR 0151 (B621): borda oposta e outras guias, estações, estágio do
//! furo, conferência e edição por grupo. A regra mora em `fenkra_montagem::fileiras`.

use super::*;
use fenkra_montagem::fileiras::{rotulo, AcaoGrupo, Acesso, AlvoEstacao, AlvoGrupo, Estacao, Estagio, GuiaExtra, SegundaBorda, LINHAS_POR_GUIA, PILOTO_SUGERIDO};

type Vars = crate::editor::Vars;
type Arestas = Vec<(V3, releitura::Viva)>;

/// A guia que recebe a próxima aresta; as que ainda não existem aparecem vazias.
pub(super) fn guia_do_alvo(f: &Fileira, alvo: Alvo) -> Guia {
    match alvo {
        Alvo::Oposta => f.segunda.as_ref().map(|b| b.guia.clone()),
        Alvo::Extra(i) => f.guias_extras.get(i).map(|g| g.guia.clone()),
        _ => Some(f.guia.clone()),
    }
    .unwrap_or(Guia::Arestas(vec![]))
}

/// Guarda as arestas na guia do campo ativo. Guia a mais que ficou vazia sai.
pub(super) fn guardar_guia(f: &mut Fileira, alvo: Alvo, v: Arestas) {
    let vazia = v.is_empty();
    let guia = Guia::Arestas(v);
    match alvo {
        Alvo::Oposta if vazia => f.segunda = None,
        Alvo::Oposta => match &mut f.segunda {
            Some(b) => b.guia = guia,
            None => f.segunda = Some(SegundaBorda { guia, distancia: f.distancia.clone() }),
        },
        Alvo::Extra(i) if vazia => {
            if i < f.guias_extras.len() {
                f.guias_extras.remove(i);
            }
        }
        Alvo::Extra(i) => match f.guias_extras.get_mut(i) {
            Some(g) => g.guia = guia,
            None => f.guias_extras.push(GuiaExtra { guia, distancia: f.distancia.clone(), outro_lado: false }),
        },
        _ => f.guia = guia,
    }
}

/// Clique numa peça com o campo das estações ativo: entra, ou sai se já estava.
pub(super) fn alternar_estacao(f: &mut Fileira, comp: Id) -> Result<(), String> {
    if comp == f.comp {
        return Err("a estação é outra peça: clique na nervura ou no reforçador".into());
    }
    let alvo = AlvoEstacao::Peca(comp);
    match f.estacoes.iter().position(|x| x.alvo == alvo) {
        Some(i) => tirar_estacao(f, i),
        None => f.estacoes.push(Estacao { alvo, afastamento: "0".into() }),
    }
    Ok(())
}

/// Tira a estação e o que era editado em grupo por ela: os números das seguintes mudam.
fn tirar_estacao(f: &mut Fileira, i: usize) {
    f.estacoes.remove(i);
    f.grupos.retain_mut(|g| match &mut g.alvo {
        AlvoGrupo::Estacao(k) if *k as usize == i => false,
        AlvoGrupo::Estacao(k) => {
            if *k as usize > i {
                *k -= 1;
            }
            true
        }
        _ => true,
    });
}

fn nome_da_guia(g: &Guia) -> String {
    match g {
        Guia::Arestas(v) if v.is_empty() => tr("clique numa aresta").to_string(),
        Guia::Arestas(v) => format!("{} {}", v.len(), tr(if v.len() == 1 { "aresta" } else { "arestas" })),
        Guia::Curva { .. } => tr("Curva").to_string(),
    }
}

/// Borda oposta e outras guias. Devolve se os contornos precisam ser relidos.
pub(super) fn guias(ui: &mut egui::Ui, e: &mut Estado, vars: &Vars) -> bool {
    if !e.tem_guia() {
        return false;
    }
    let expr = crate::editor::expr;
    let mut releu = false;
    let oposta = e.regra.segunda.as_ref().map_or(tr("nenhuma").to_string(), |b| nome_da_guia(&b.guia));
    caixa(ui, e, Alvo::Oposta, "Até a borda", oposta, "Borda do outro lado da face. Com ela, as linhas se repartem por igual entre a guia e esta borda, mesmo numa chapa que afina.");
    if let Some(b) = &mut e.regra.segunda {
        expr(ui, "Distância da borda oposta", &mut b.distancia, vars, "mm");
        if ui.button(tr("Tirar a borda oposta")).on_hover_text(tr("Volta à distância fixa entre linhas.")).clicked() {
            e.regra.segunda = None;
            e.alvo = Alvo::Guia;
            releu = true;
        }
    }
    let mut tirar = None;
    for i in 0..e.regra.guias_extras.len() {
        let nome = nome_da_guia(&e.regra.guias_extras[i].guia);
        caixa(ui, e, Alvo::Extra(i), "Outra guia", nome, "Mais uma borda da mesma face, com a sua distância. Passo, folgas e número de linhas são os da fileira.");
        let g = &mut e.regra.guias_extras[i];
        ui.push_id(("fileira_guia", i), |ui| {
            expr(ui, "Distância da guia", &mut g.distancia, vars, "mm");
            if ui.small_button("✖").on_hover_text(tr("Tira esta guia e as linhas dela.")).clicked() {
                tirar = Some(i);
            }
        });
    }
    if let Some(i) = tirar {
        e.regra.guias_extras.remove(i);
        e.alvo = Alvo::Guia;
        releu = true;
    }
    let nova = Alvo::Extra(e.regra.guias_extras.len());
    if e.alvo == nova {
        ui.label(RichText::new(tr("Clique na aresta da nova guia.")).small().weak());
    } else if ui.button(tr("＋ Outra guia")).on_hover_text(tr("Acrescenta mais uma borda da mesma face a esta fileira.")).clicked() {
        e.alvo = nova;
    }
    releu
}

pub(super) fn estacoes(ui: &mut egui::Ui, st: &AsmState, e: &mut Estado, vars: &Vars) {
    let expr = crate::editor::expr;
    let n = e.regra.estacoes.iter().filter(|x| matches!(x.alvo, AlvoEstacao::Peca(_))).count();
    let texto = if n == 0 { tr("nenhuma").to_string() } else { format!("{n} {}", tr(if n == 1 { "peça" } else { "peças" })) };
    caixa(ui, e, Alvo::Estacao, "Peças", texto, "Nervuras e reforçadores que a fileira respeita: um prendedor no meio do contato de cada um, e o passo recomeça ali. Clique de novo tira.");
    let mut tirar = None;
    for (i, x) in e.regra.estacoes.iter_mut().enumerate() {
        ui.push_id(("fileira_estacao", i), |ui| {
            ui.horizontal(|ui| {
                let nome = match &x.alvo {
                    AlvoEstacao::Peca(c) => st.asm.name_of(*c),
                    AlvoEstacao::Medida(_) => tr("Lugar na guia").to_string(),
                };
                ui.label(RichText::new(format!("{}. {nome}", i + 1)).small().strong());
                if ui.small_button("✖").on_hover_text(tr("Tira esta estação.")).clicked() {
                    tirar = Some(i);
                }
            });
            if let AlvoEstacao::Medida(m) = &mut x.alvo {
                expr(ui, "Do começo da guia", m, vars, "mm");
            }
            expr(ui, "Antes e depois do eixo", &mut x.afastamento, vars, "mm");
        });
    }
    if let Some(i) = tirar {
        tirar_estacao(&mut e.regra, i);
    }
    if ui.button(tr("＋ Lugar na guia")).on_hover_text(tr("Estação por medida, contada do começo da guia.")).clicked() {
        e.regra.estacoes.push(Estacao { alvo: AlvoEstacao::Medida("0".into()), afastamento: "0".into() });
    }
    if !e.regra.estacoes.is_empty() {
        ui.add(egui::Label::new(RichText::new(tr("O passo vira o maior permitido: cada trecho entre estações se divide em partes iguais. Zero antes e depois põe um prendedor no eixo.")).small().weak()).wrap());
    }
}

/// Estágio do furo: na fileira toda e em cada peça.
pub(super) fn estagios(ui: &mut egui::Ui, st: &AsmState, f: &mut Fileira, vars: &Vars) {
    if !f.furar {
        return;
    }
    let escolha = |ui: &mut egui::Ui, atual: Estagio| {
        let mut nova = None;
        for (v, t, d) in [
            (Estagio::Final, "Furo final", "Diâmetro do prendedor, com o escareado da cabeça embutida."),
            (Estagio::Piloto, "Só o piloto", "Furo de guia, menor e sem escareado, para alargar na montagem. As posições não mudam."),
        ] {
            if ui.selectable_label(atual == v, tr(t)).on_hover_text(tr(d)).clicked() && atual != v {
                nova = Some(v);
            }
        }
        nova
    };
    linha(ui, "Estágio", "Troque a fileira toda, ou só uma peça na lista abaixo.", |ui| {
        if let Some(v) = escolha(ui, f.estagio) {
            f.estagio = v;
            f.estagio_pecas.clear();
        }
    });
    for c in f.atravessadas() {
        ui.push_id(("fileira_estagio", c), |ui| {
            ui.horizontal(|ui| {
                ui.add_sized([96., 20.], egui::Label::new(RichText::new(st.asm.name_of(c)).small()).truncate());
                if let Some(v) = escolha(ui, f.estagio_da(c)) {
                    f.definir_estagio(c, v);
                }
            });
        });
    }
    if f.estagio == Estagio::Piloto || f.estagio_pecas.iter().any(|x| x.1 == Estagio::Piloto) {
        crate::editor::expr(ui, "Diâmetro do piloto", &mut f.piloto, vars, "mm");
        if f.piloto.trim().is_empty() {
            let d = f.pontos.first().map_or(0., |p| (p.corpo * PILOTO_SUGERIDO * 10.).round() / 10.);
            ui.add(egui::Label::new(RichText::new(format!("{} Ø {} mm", tr("Vazio usa a sugestão do programa, sem norma:"), fmt(d))).small().weak()).wrap());
        }
    }
}

pub(super) fn conferencia(ui: &mut egui::Ui, f: &mut Fileira, vars: &Vars) {
    let mut ligada = f.acesso.is_some();
    if ui.checkbox(&mut ligada, tr("Conferir colisão e ferramenta")).on_hover_text(tr("Procura peça no caminho da cabeça, da ponta e da ferramenta. Só avisa. Deixa o cálculo mais lento em fileira grande.")).changed() {
        // medidas de partida em diâmetros do corpo: são sugestão, para a pessoa trocar pelas da ferramenta dela
        let d = f.pontos.first().map_or(4., |p| p.corpo);
        f.acesso = ligada.then(|| Acesso { diametro: fmt((4. * d).ceil()), altura: fmt((10. * d).ceil()), cabeca: true, ponta: true });
    }
    let Some(x) = &mut f.acesso else { return };
    crate::editor::expr(ui, "Diâmetro da ferramenta", &mut x.diametro, vars, "mm");
    crate::editor::expr(ui, "Altura da ferramenta", &mut x.altura, vars, "mm");
    ui.horizontal(|ui| {
        ui.checkbox(&mut x.cabeca, tr("Lado da cabeça")).on_hover_text(tr("A ferramenta encosta na cabeça."));
        ui.checkbox(&mut x.ponta, tr("Lado da ponta")).on_hover_text(tr("A ferramenta ou a contra-estampa encosta na ponta."));
    });
    ui.add(egui::Label::new(RichText::new(tr("A ferramenta é um cilindro reto. As medidas de partida são sugestão: use as da sua ferramenta.")).small().weak()).wrap());
}

fn nome_do_grupo(a: AlvoGrupo) -> String {
    match a {
        AlvoGrupo::Linha(l) if l < LINHAS_POR_GUIA => format!("{} {}", tr("Linha"), l + 1),
        AlvoGrupo::Linha(l) => format!("{} G{}-{}", tr("Linha"), l / LINHAS_POR_GUIA + 1, l % LINHAS_POR_GUIA + 1),
        AlvoGrupo::Trecho(t) => format!("{} {}", tr("Trecho"), t + 1),
        AlvoGrupo::Estacao(k) => format!("{} {}", tr("Estação"), k + 1),
    }
}

/// Linha, trecho ou estação editados de uma vez: tipo, diâmetro, passo ou pular.
pub(super) fn grupos(ui: &mut egui::Ui, e: &mut Estado, vars: &Vars) {
    // o que existe na fileira calculada
    let mut linhas: Vec<u16> = e.regra.pontos.iter().map(|p| p.linha).chain(e.regra.vagas.iter().map(|v| v.0)).collect();
    linhas.sort_unstable();
    linhas.dedup();
    let com_estacao = !e.regra.estacoes.is_empty();
    let ultimo = e.regra.pontos.iter().map(|p| p.trecho).max().unwrap_or(0);
    let mut alvos: Vec<AlvoGrupo> = linhas.into_iter().map(AlvoGrupo::Linha).collect();
    if com_estacao {
        alvos.extend((0..=ultimo).map(AlvoGrupo::Trecho));
        alvos.extend((0..e.regra.estacoes.len() as u16).map(AlvoGrupo::Estacao));
    }
    if !alvos.contains(&e.grupo) {
        e.grupo = alvos.first().copied().unwrap_or(AlvoGrupo::Linha(0));
    }
    let alvo = e.grupo;
    let f = &mut e.regra;
    let mut novo = alvo;
    linha(ui, "Grupo", "Uma linha, os prendedores entre duas estações, ou os de uma estação em todas as linhas.", |ui| {
        egui::ComboBox::from_id_salt("fileira_grupo").selected_text(nome_do_grupo(alvo)).width(crate::ui_ext::largura_lista(ui, 160.)).show_ui(ui, |ui| {
            for a in &alvos {
                ui.selectable_value(&mut novo, *a, nome_do_grupo(*a));
            }
        });
    });
    let acao = f.grupos.iter().rev().find_map(|g| match &g.acao {
        AcaoGrupo::Faz(a) if g.alvo == alvo => Some(a.clone()),
        _ => None,
    });
    ui.horizontal(|ui| {
        if ui.selectable_label(acao.is_none(), tr("Igual")).on_hover_text(tr("Segue a regra da fileira.")).clicked() {
            f.tirar_grupo(alvo, false);
        }
        if ui.selectable_label(acao == Some(Acao::Pular), tr("Pular")).on_hover_text(tr("Tira os prendedores deste grupo e os furos deles.")).clicked() {
            f.definir_grupo(alvo, AcaoGrupo::Faz(Acao::Pular));
        }
        if ui.selectable_label(matches!(acao, Some(Acao::Trocar { .. })), tr("Trocar")).on_hover_text(tr("Outro tipo ou diâmetro neste grupo. Furo e comprimento acompanham.")).clicked() && !matches!(acao, Some(Acao::Trocar { .. })) {
            let (familia, tamanho) = (f.familia.clone(), f.tamanho.clone());
            f.definir_grupo(alvo, AcaoGrupo::Faz(Acao::Trocar { familia, tamanho }));
        }
    });
    if let Some(Acao::Trocar { familia, tamanho }) = &acao {
        let lib = biblioteca::publica();
        let (mut fam, mut tam) = (familia.clone(), tamanho.clone());
        linha(ui, "Tipo", "Família do prendedor neste grupo.", |ui| {
            let nome = lib.familia(&fam).map_or(fam.clone(), |x| x.norma.clone());
            egui::ComboBox::from_id_salt("fileira_grupo_fam").selected_text(nome).width(crate::ui_ext::largura_lista(ui, 160.)).truncate().show_ui(ui, |ui| {
                for x in servem() {
                    ui.selectable_value(&mut fam, x.id.clone(), x.norma.as_str());
                }
            });
        });
        if fam != *familia {
            // família nova: o tamanho de diâmetro mais perto
            let d = lib.familia(familia).and_then(|x| x.tamanho(tamanho)).and_then(|t| t.diametro_nominal()).unwrap_or(0.);
            tam = lib.familia(&fam).and_then(|x| fileiras::tamanho_perto(x, d)).map_or(tam, |t| t.designacao.clone());
        }
        linha(ui, "Tamanho", "Diâmetro do prendedor neste grupo.", |ui| {
            egui::ComboBox::from_id_salt("fileira_grupo_tam").selected_text(tam.clone()).width(crate::ui_ext::largura_lista(ui, 160.)).truncate().show_ui(ui, |ui| {
                for t in lib.familia(&fam).into_iter().flat_map(|x| &x.tamanhos).filter(|t| t.bloqueado.is_none()) {
                    ui.selectable_value(&mut tam, t.designacao.clone(), t.designacao.as_str());
                }
            });
        });
        if (&fam, &tam) != (familia, tamanho) {
            f.definir_grupo(alvo, AcaoGrupo::Faz(Acao::Trocar { familia: fam, tamanho: tam }));
        }
    }
    if let AlvoGrupo::Trecho(_) = alvo {
        let atual = f.grupos.iter().find_map(|g| match &g.acao {
            AcaoGrupo::Passo(p) if g.alvo == alvo => Some(p.clone()),
            _ => None,
        });
        let mut proprio = atual.is_some();
        let mut passo = atual.clone().unwrap_or_else(|| if let Divisao::Passo { passo, .. } = &f.divisao { passo.clone() } else { "20".into() });
        ui.checkbox(&mut proprio, tr("Passo próprio")).on_hover_text(tr("Maior passo permitido neste trecho."));
        if proprio {
            crate::editor::expr(ui, "Passo do trecho", &mut passo, vars, "mm");
        }
        match (proprio, atual) {
            (true, a) if a.as_ref() != Some(&passo) => f.definir_grupo(alvo, AcaoGrupo::Passo(passo)),
            (false, Some(_)) => f.tirar_grupo(alvo, true),
            _ => {}
        }
    }
    let mut tirar = None;
    for g in &f.grupos {
        ui.horizontal(|ui| {
            let t = match &g.acao {
                AcaoGrupo::Faz(Acao::Pular) => tr("pulado").to_string(),
                AcaoGrupo::Faz(Acao::Trocar { tamanho, .. }) => tamanho.clone(),
                AcaoGrupo::Passo(p) => format!("{} {p}", tr("passo")),
            };
            if ui.selectable_label(g.alvo == novo, RichText::new(format!("{}  {t}", nome_do_grupo(g.alvo))).small()).clicked() {
                novo = g.alvo;
            }
            if ui.small_button("✖").on_hover_text(tr("Volta este grupo à regra da fileira.")).clicked() {
                tirar = Some((g.alvo, matches!(g.acao, AcaoGrupo::Passo(_))));
            }
        });
    }
    if let Some((a, passo)) = tirar {
        f.tirar_grupo(a, passo);
    }
    e.grupo = novo;
    // o prendedor escolhido na vista leva ao grupo dele
    if let Some(p) = e.foco.and_then(|k| e.regra.pontos.iter().find(|p| (p.linha, p.pos) == k)) {
        let do_ponto = p.estacao.map_or(AlvoGrupo::Trecho(p.trecho), AlvoGrupo::Estacao);
        let botoes = [Some(AlvoGrupo::Linha(p.linha)), com_estacao.then_some(do_ponto)];
        let nome = rotulo(p.linha, p.pos);
        let mut ir = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{nome}:")).small().weak());
            for a in botoes.into_iter().flatten() {
                if ui.small_button(nome_do_grupo(a)).on_hover_text(tr("Escolhe o grupo do prendedor marcado na vista.")).clicked() {
                    ir = Some(a);
                }
            }
        });
        if let Some(a) = ir {
            e.grupo = a;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regra() -> Fileira {
        let fam = biblioteca::publica().familia(PARTIDA.0).unwrap();
        Fileira::nova(Id(1), [0.; 3], releitura::Viva::Geometria { id: Id(0) }, Guia::Arestas(vec![]), fam, fam.tamanho(PARTIDA.1).unwrap())
    }

    #[test]
    fn guia_a_mais_nasce_no_clique_e_some_vazia() {
        let mut f = regra();
        let v = || vec![([1., 2., 3.], releitura::Viva::Geometria { id: Id(0) })];
        guardar_guia(&mut f, Alvo::Oposta, v());
        guardar_guia(&mut f, Alvo::Extra(0), v());
        assert_eq!((f.segunda.as_ref().map(|b| b.distancia.clone()), f.guias_extras.len()), (Some(f.distancia.clone()), 1));
        assert_eq!(guia_do_alvo(&f, Alvo::Extra(0)), Guia::Arestas(v()));
        assert_eq!(guia_do_alvo(&f, Alvo::Extra(1)), Guia::Arestas(vec![]));
        guardar_guia(&mut f, Alvo::Oposta, vec![]);
        guardar_guia(&mut f, Alvo::Extra(0), vec![]);
        assert!(f.segunda.is_none() && f.guias_extras.is_empty());
    }

    #[test]
    fn estacao_entra_e_sai_e_o_grupo_acompanha() {
        let mut f = regra();
        assert!(alternar_estacao(&mut f, Id(1)).is_err(), "a própria chapa não é estação");
        for i in [5, 6, 7] {
            alternar_estacao(&mut f, Id(i)).unwrap();
        }
        f.definir_grupo(AlvoGrupo::Estacao(0), AcaoGrupo::Faz(Acao::Pular));
        f.definir_grupo(AlvoGrupo::Estacao(2), AcaoGrupo::Faz(Acao::Pular));
        // sai a primeira: o grupo dela some, e o da terceira passa a ser o da segunda
        alternar_estacao(&mut f, Id(5)).unwrap();
        assert_eq!(f.estacoes.iter().map(|x| x.alvo.clone()).collect::<Vec<_>>(), vec![AlvoEstacao::Peca(Id(6)), AlvoEstacao::Peca(Id(7))]);
        assert_eq!(f.grupos.iter().map(|g| g.alvo).collect::<Vec<_>>(), vec![AlvoGrupo::Estacao(1)]);
    }
}
