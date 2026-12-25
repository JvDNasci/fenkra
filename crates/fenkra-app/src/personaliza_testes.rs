// SPDX-License-Identifier: LGPL-2.1-or-later
//! B597: as garantias da personalização, sem interface.

use super::*;
use crate::settings::Dock;
use crate::toolbar::{custom_entries, entry_key};

fn chaves_visiveis(s: &Settings, g: Group) -> Vec<String> {
    custom_entries(g, s).iter().map(entry_key).collect()
}

const EXTRUSAO: &str = "fam:extrusao";

fn solidos() -> ChaveBarra {
    ChaveBarra::Grupo(Group::Solidos)
}
fn acabamento() -> ChaveBarra {
    ChaveBarra::Grupo(Group::Acabamento)
}
fn ida_e_volta(s: &Settings, nome: &str) -> Settings {
    let d = std::env::temp_dir().join(format!("fenkra_b597_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let arq = d.join("config.json");
    crate::config_camadas::gravar_em(&arq, s).unwrap();
    let v = crate::config_camadas::carregar_de(Some(&arq), None);
    let _ = std::fs::remove_dir_all(&d);
    v
}

#[test]
fn move_entre_grupos_reordena_e_volta() {
    let mut s = Settings::default();
    let antes = chaves_visiveis(&s, Group::Solidos);
    assert_eq!(antes[0], EXTRUSAO);
    s.mover_comando(EXTRUSAO, Some(&solidos()), &acabamento(), Some(0));
    assert!(!chaves_visiveis(&s, Group::Solidos).contains(&EXTRUSAO.to_string()));
    assert_eq!(chaves_visiveis(&s, Group::Acabamento)[0], EXTRUSAO);
    // de volta ao grupo de origem, na primeira posição: nada fica gravado
    s.mover_comando(EXTRUSAO, Some(&acabamento()), &solidos(), Some(0));
    assert_eq!(chaves_visiveis(&s, Group::Solidos), antes);
    assert_eq!(s.custom, Default::default(), "voltar ao padrão não deixa resto");
    // subir e descer
    s.andar_comando(EXTRUSAO, &solidos(), 1);
    assert_eq!(chaves_visiveis(&s, Group::Solidos)[1], EXTRUSAO);
    s.andar_comando(EXTRUSAO, &solidos(), -1);
    assert_eq!(chaves_visiveis(&s, Group::Solidos), antes);
    s.andar_comando(EXTRUSAO, &solidos(), -1);
    assert_eq!(chaves_visiveis(&s, Group::Solidos), antes, "o primeiro não sobe");
}

#[test]
fn caixa_propria_recebe_move_renomeia_e_apaga() {
    let mut s = Settings::default();
    let nome = s.criar_caixa("Meu grupo", false);
    let caixa = ChaveBarra::Minha(nome.clone());
    s.mover_comando(EXTRUSAO, None, &caixa, None);
    assert!(chaves_visiveis(&s, Group::Solidos).contains(&EXTRUSAO.to_string()), "adicionar não tira da origem");
    s.mover_comando(EXTRUSAO, Some(&solidos()), &caixa, None);
    assert!(!chaves_visiveis(&s, Group::Solidos).contains(&EXTRUSAO.to_string()), "mover tira");
    assert_eq!(chaves(&s, &caixa), [EXTRUSAO]);
    s.soltar_barra(crate::barras_layout::Barra::Minha(0), Some(Dock::Topo), eframe::egui::Pos2::ZERO);
    let aba = s.criar_aba("Oficina", "furo", Bench::Solidos, vec![caixa]);
    assert!(s.renomear_caixa(&nome, "Usinagem"));
    assert_eq!(s.doca_da_barra(crate::barras_layout::Barra::Minha(0)), Dock::Topo, "o lugar vai junto");
    assert_eq!(s.minha_aba(&aba).unwrap().grupos, [ChaveBarra::Minha("Usinagem".into())]);
    s.apagar_caixa("Usinagem");
    assert!(s.custom.groups.is_empty() && s.minha_aba(&aba).unwrap().grupos.is_empty() && s.barras.is_empty());
    assert!(chaves_visiveis(&s, Group::Solidos).contains(&EXTRUSAO.to_string()), "o que só estava na caixa volta à origem");
}

#[test]
fn esconder_tira_so_da_barra() {
    let mut s = Settings::default();
    s.ocultar_comando(EXTRUSAO, true);
    assert!(!chaves_visiveis(&s, Group::Solidos).contains(&EXTRUSAO.to_string()));
    // busca (Ctrl+K), roleta e atalho leem o catálogo inteiro, não a barra
    assert!(crate::ajuda_cmd::comandos().iter().any(|i| i.icon == "extrusao"));
    assert!(crate::toolbar::all_entries().iter().any(|e| entry_key(e) == EXTRUSAO));
    s.ocultar_comando(EXTRUSAO, false);
    assert_eq!(s.custom, Default::default());
}

#[test]
fn abas_escondem_reordenam_e_sempre_sobra_uma() {
    let mut s = Settings::default();
    assert_eq!(s.abas_visiveis().len(), BANCADAS.len());
    let desenho = IdAba::Bancada(Bench::Desenho);
    s.mover_aba(&desenho, Some(&IdAba::Bancada(Bench::Solidos)));
    assert_eq!(s.abas_visiveis()[0], desenho);
    s.mover_aba(&desenho, None);
    assert!(s.custom.abas.ordem.is_empty(), "de volta ao padrão, nada gravado");
    for id in s.abas_todas() {
        s.ocultar_aba(&id);
    }
    assert_eq!(s.abas_visiveis().len(), 1, "a última não se esconde");
    // documento de bancada escondida ainda abre: a bancada continua valendo
    s.bench = Bench::Solidos;
    assert_eq!(s.aba_ativa(), IdAba::Bancada(Bench::Solidos));
    // arquivo que esconda tudo não deixa a barra vazia
    s.custom.abas.ocultas = s.abas_todas();
    assert_eq!(s.abas_visiveis().len(), BANCADAS.len());
}

#[test]
fn aba_propria_mostra_so_os_grupos_escolhidos() {
    let mut s = Settings::default();
    let n = s.criar_aba("Oficina", "furo", Bench::Chapa, vec![acabamento()]);
    let n2 = s.criar_aba("Oficina", "furo", Bench::Solidos, vec![]);
    assert_eq!(n2, "Oficina 2", "nome não repete");
    s.ativar_aba(&IdAba::Minha(n.clone()));
    assert_eq!(s.bench, Bench::Chapa);
    let direita = crate::toolbar::groups_at(&s, Dock::Direita, false);
    assert_eq!(direita.iter().filter(|g| !g.de_navegacao() && **g != Group::Propriedades).collect::<Vec<_>>(), [&Group::Acabamento]);
    let (faixa, mais) = crate::toolbar::contexto(&s, direita, false);
    assert!(mais.is_empty() && faixa.contains(&Group::Acabamento), "tudo da aba própria à vista");
    // o modo sketch continua com os grupos do sketch
    assert!(crate::toolbar::groups_at(&s, Dock::Direita, true).contains(&Group::SkCriacao));
    // outra bancada (documento aberto) sai da aba própria sem apagá-la
    s.bench = Bench::Montagem;
    assert_eq!(s.aba_ativa(), IdAba::Bancada(Bench::Montagem));
    s.bench = Bench::Chapa;
    assert!(s.renomear_aba(&n, "Bancada do João"));
    assert_eq!(s.aba_ativa(), IdAba::Minha("Bancada do João".into()));
    s.apagar_aba("Bancada do João");
    assert_eq!(s.aba_ativa(), IdAba::Bancada(Bench::Chapa));
}

#[test]
fn restaurar_grupo_aba_e_tudo() {
    let mut s = Settings::default();
    s.renomear_grupo(Group::Solidos, "Criar");
    s.mover_comando(EXTRUSAO, Some(&solidos()), &acabamento(), None);
    let filete = chaves_visiveis(&s, Group::Acabamento)[0].clone();
    s.ocultar_comando(&filete, true);
    let outro = entry_key(&crate::toolbar::entries(Group::SkCriacao)[0]);
    s.ocultar_comando(&outro, true);
    // só o grupo: a extrusão volta, o resto fica
    s.restaurar_grupo(&solidos());
    assert_eq!(chaves_visiveis(&s, Group::Solidos)[0], EXTRUSAO);
    assert_eq!(s.nome_do_grupo(Group::Solidos), "Recursos de sketch");
    assert!(s.oculto(&filete) && s.oculto(&outro));
    // só a aba de sólidos: o filete volta; o comando do sketch continua escondido
    s.ocultar_aba(&IdAba::Bancada(Bench::Solidos));
    s.restaurar_aba(&IdAba::Bancada(Bench::Solidos));
    assert!(!s.oculto(&filete) && s.oculto(&outro));
    assert!(s.abas_visiveis().contains(&IdAba::Bancada(Bench::Solidos)));
    // tudo: o que é da pessoa (abas e caixas) continua existindo
    s.criar_caixa("Meu grupo", false);
    s.criar_aba("Oficina", "furo", Bench::Solidos, vec![]);
    s.restaurar_personalizacao();
    assert!(!s.oculto(&outro));
    assert_eq!((s.custom.groups.len(), s.custom.abas.minhas.len()), (1, 1));
}

#[test]
fn desfaz_e_refaz() {
    let mut s = Settings::default();
    let mut h = Historico::default();
    h.observar(s.retrato());
    assert!(!h.pode_desfazer());
    s.ocultar_comando(EXTRUSAO, true);
    h.observar(s.retrato());
    s.renomear_grupo(Group::Solidos, "Criar");
    h.observar(s.retrato());
    h.observar(s.retrato());
    s.aplicar_retrato(h.desfazer().unwrap());
    assert!(s.oculto(EXTRUSAO) && s.custom.nomes.is_empty());
    s.aplicar_retrato(h.desfazer().unwrap());
    assert_eq!(s.custom, Default::default());
    assert!(h.desfazer().is_none());
    s.aplicar_retrato(h.refazer().unwrap());
    assert!(s.oculto(EXTRUSAO));
    h.observar(s.retrato());
    assert!(h.pode_refazer(), "aplicar o refeito não apaga o resto");
}

#[test]
fn grava_sozinho_e_reabre_igual() {
    let mut s = Settings::default();
    s.custom.abas.modo = ModoAba::IconeNome;
    s.ocultar_aba(&IdAba::Bancada(Bench::Desenho));
    s.mover_comando(EXTRUSAO, Some(&solidos()), &acabamento(), Some(0));
    s.renomear_grupo(Group::Acabamento, "Arremate");
    let n = s.criar_aba("Oficina", "furo", Bench::Solidos, vec![acabamento()]);
    s.ativar_aba(&IdAba::Minha(n));
    s.criar_perfil("Chapeiro", Retrato::default());
    let v = ida_e_volta(&s, "reabre");
    assert_eq!(v.custom, s.custom);
    assert_eq!(v.perfis, s.perfis);
    assert_eq!(v.perfil_atual, "Chapeiro");
}

#[test]
fn configuracao_antiga_carrega_sem_perda() {
    let antiga = r#"{"custom":{"hidden":["fam:extrusao"],"order":[["Acabamento",["x|y"]]],"groups":[{"name":"Minha","items":["fam:extrusao"],"sketch":false}]},"bench":"Chapa"}"#;
    let d = std::env::temp_dir().join(format!("fenkra_b597_antiga_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("config.json"), antiga).unwrap();
    let s = crate::config_camadas::carregar_de(Some(&d.join("config.json")), None);
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(s.custom.hidden, ["fam:extrusao"]);
    assert_eq!(s.custom.groups[0].items, ["fam:extrusao"]);
    assert_eq!(s.custom.order.len(), 1);
    assert_eq!(s.bench, Bench::Chapa);
    assert_eq!(s.custom.abas, Default::default());
    assert_eq!(s.custom.abas.modo, ModoAba::Icone);
}

#[test]
fn comando_novo_aparece_no_grupo_de_origem() {
    let mut s = Settings::default();
    // ordem gravada por uma versão que só conhecia o segundo comando do grupo
    let todos = chaves_visiveis(&s, Group::Acabamento);
    s.custom.order.push((Group::Acabamento, vec![todos[1].clone()]));
    let agora = chaves_visiveis(&s, Group::Acabamento);
    assert_eq!(agora.len(), todos.len(), "nenhum some");
    assert_eq!(agora[0], todos[1]);
}

#[test]
fn comando_inexistente_no_perfil_nao_quebra() {
    let mut a = Settings::default();
    a.custom.hidden.push("fam:nao_existe".into());
    a.custom.movidos.push(("fam:nao_existe".into(), Some(Group::Acabamento)));
    a.custom.order.push((Group::Solidos, vec!["fam:nao_existe".into()]));
    a.criar_caixa("Meu grupo", false);
    a.custom.groups[0].items.push("fam:nao_existe".into());
    let n = chaves_visiveis(&Settings::default(), Group::Acabamento).len();
    assert_eq!(chaves_visiveis(&a, Group::Acabamento).len(), n);
    let mut b = Settings::default();
    b.importar_como_perfil("Do outro", &a.exportar_perfil_atual()).unwrap();
    assert_eq!(b.perfil_atual, "Do outro");
    assert_eq!(chaves_visiveis(&b, Group::Acabamento).len(), n);
    assert!(crate::toolbar::itens_da_caixa(&b.custom.groups[0].items).is_empty());
    b.mover_comando("fam:nao_existe", None, &acabamento(), None);
}

#[test]
fn perfis_criar_trocar_duplicar_apagar_exportar() {
    let mut s = Settings::default();
    assert!(!s.apagar_perfil(), "o único perfil não se apaga");
    s.ocultar_comando(EXTRUSAO, true);
    let novo = s.criar_perfil("Limpo", Retrato::default());
    assert!(!s.oculto(EXTRUSAO));
    let outro = s.criar_perfil("Limpo", s.retrato());
    assert_eq!((novo.as_str(), outro.as_str()), ("Limpo", "Limpo 2"));
    assert!(s.trocar_perfil("Padrão"));
    assert!(s.oculto(EXTRUSAO));
    assert!(s.apagar_perfil());
    assert_eq!(s.nomes_de_perfis().len(), 2);
    // exportar leva abas, grupos e barras
    s.ocultar_aba(&IdAba::Bancada(Bench::Desenho));
    s.renomear_grupo(Group::Solidos, "Criar");
    s.soltar_barra(crate::barras_layout::Barra::Grupo(Group::Solidos), Some(Dock::Topo), eframe::egui::Pos2::ZERO);
    let texto = s.exportar_perfil_atual();
    let mut t = Settings::default();
    t.importar_como_perfil("Levado", &texto).unwrap();
    assert_eq!(t.custom, s.custom);
    assert_eq!(t.barras, s.barras);
    assert!(t.perfis.iter().any(|p| p.nome == "Padrão" && p.retrato == Settings::default().retrato()), "o que havia fica guardado");
}
