// SPDX-License-Identifier: LGPL-2.1-or-later
//! Fenkra — CAD paramétrico open source.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// a tabela de traduções é uma cadeia longa de `chain`; o tipo dela passa da profundidade padrão
// a tabela de traduções encadeia muitas listas (`i18n.rs`): o tipo do iterador passa do limite padrão
// a tabela de traduções encadeia dezenas de `textos_*`: o tipo do iterador passa do limite padrão
// a tabela de traduções de `i18n.rs` encadeia uma fatia por bancada; com elas todas, o rustc passa do
// limite padrão de profundidade ao calcular o tipo do iterador (a compilação release falhava)
#![recursion_limit = "256"]

#[macro_use]
mod por_teste;
mod acabamento;
mod acabamento_ui;
mod fundo_mouse;
mod etiquetas3d;
mod origem3d;
mod seta3d;
mod app;
mod examples;
mod theme;
mod icone_anim;
mod icons;
mod settings;
mod toolbar;
mod personaliza;
mod textos_personaliza;
mod organizacao;
mod proximo;
mod editor;
mod render;
mod render_efeitos;
mod textos_linhas;
mod predefinicao3d;
mod textos_aparencia;
mod textos_acabamento;
mod textos_render;
mod textos_efeitos;
mod cena_ui;
mod linhas;
mod linhas_ui;
mod render_cena;
mod render_ui;
mod render_linha;
mod render_glb;
mod render_blender;
mod textos_cena;
mod demo_polimento;
mod scene;
mod entradas;
mod aba_arestas;
mod inverter;
mod inverter_resto;
mod previa;
mod previa_leve_ui;
mod rosca_ui;
mod furo_painel;
mod textos_furo_rosca;
mod textos_o1_solidos;
mod textos_l3_filete;
mod regioes_ui;
mod furo_etapas;
mod texto_ui;
mod demo_rosca;
mod sup3d;
mod sup_analise;
mod loft_3d;
mod sup_demo;
mod sup_loft;
mod sup_spline;
mod polos_ui;
mod textos_polos;
mod camadas3d_ui;
mod carbono_ui;
mod textos_camadas3d;
mod picking;
mod realce_face;
mod realce;
mod estilo;
mod ajuste_ui;
mod textos_ajustes;
mod faixa_instrucao;
mod barra_comando;
mod fluxo_cmd;
mod confirmar_perto;
mod analise_janela;
mod textos_analise;
mod sup_qualidade;
mod textos_qualidade_sup;
mod selecao;
mod selecao_regras;
mod continuar;
mod correcao;
mod ajuda_f1;
mod ajudar;
mod textos_ajudar;
mod scan;
mod textos_ger8;
mod alca_estado;
mod viewcube;
mod compasso;
mod textos_camera;
mod textos_compasso;
mod sketch_ui;
mod sketch_vinculos;
mod sketch_posicao_ui;
mod geo_ui;
mod caixa_arvore;
mod campo_unico;
mod entrada_ui;
#[cfg(test)]
mod campos_universais_testes;
mod caixa_selecao;
mod arestas_face;
mod keymap;
mod feat_ui;
mod varredura_ui;
mod demo_solidos;
mod demo_chapa;
mod edicao_direta_ui;
mod handles;
mod chapa_manip;
mod chapa_manip_ui;
mod gizmo;
mod asm_ui;
mod asm_abrir;
mod asm_grupo;
mod asm_reancorar;
mod asm_estrutura;
mod textos_estrutura;
mod textos_abrir;
mod textos_validade;
mod sentido_corte_ui;
mod asm_cmd;
mod asm_manip;
mod asm_posicoes;
mod asm_estudo;
mod asm_dinamica;
mod asm_barras4;
mod textos_barras4;
mod demo_dica;
mod confere_textos;
mod demo_foto;
mod teclado;
mod asm_selecao;
mod asm_isolar;
mod textos_l3_interface;
mod asm_simbolos;
mod asm_limites;
mod asm_exibicao;
mod st_ui;
mod st_coletor_ui;
mod st_plano_corte_ui;
mod textos_oficina;
mod textos_coletor;
mod pmi_ui;
mod pmi_smart;
mod pmi_handles;
mod pmi_minibar;
mod pmi_nota_cmd;
mod pmi_setas;
mod pmi_cordao;
mod pmi_consultor_3d;
mod pmi_empilhamento;
mod pmi_inspecao_3d;
mod pmi_esquema_ui;
mod textos_pmi_consultor;
mod pmi_arvore;
mod pmi_legivel;
mod pmi_sobrepoe;
mod pmi_feat_asm;
mod pmi_baloes_ui;
mod pmi_alvos_ui;
mod pmi_gdt_ui;
mod slots;
mod campos;
mod contrato;
mod textos_contrato;
mod geom_fit;
mod extract;
mod pmi_draw;
mod palette;
mod roles;
mod ui_ext;
mod sketch_ext;
mod dwg_ui;
mod measure;
mod corte3d;
mod corte3d_ui;
mod repetir;
mod medir;
mod medida_rapida;
mod corte3d_planos;
mod tema_sistema;
mod copiar_vista;
mod selecionar_outro;
mod medir_ui;
mod param_medido;
#[cfg(test)]
mod medir_testes;
#[cfg(test)]
mod nomes_idioma_testes;
mod textos_medir;
mod i18n;
mod textos_motor;
mod textos_motor2;
mod textos_motor3;
mod textos_motor4;
mod textos_motor_casa;
mod tree_ui;
mod arvore_soltura_ui;
mod historico;
mod diagnostico;
mod barras_layout;
mod paineis;
mod paineis_demo;
mod partida;
mod abertura;
mod demo_estado;
mod rotulos_3d;
mod arvore_nomes;
mod barra_estado;
mod contraste;
mod massa_fmt;
mod dica_anim;
mod erro_acao;
mod arvore_grupos;
mod chapa_estado;
mod textos_interface2;
mod textos_interface3;
mod textos_interface4;
mod textos_verificar;
mod simulacao;
mod escoamento_ui;
mod escoamento_dominio_ui;
mod compositos;
mod compositos_ui;
mod textos_compositos;
mod ergonomia_ui;
mod textos_ergonomia;
mod textos_escoamento;
mod simulacao_ui;
mod simulacao_fisica_ui;
mod simulacao_avancada;
mod simulacao_confere;
mod simulacao_relatorio;
mod simulacao_sondas;
mod textos_simulacao;
mod textos_fisica;
mod verificar_ui;
mod custos_ui;
mod textos_custos;
mod textos_corte3d;
mod asm_instrucoes;
mod textos_instrucoes;
mod comparar_ui;
mod reversa_ui;
mod textos_reversa;
mod forma_progresso;
mod ajuda_cmd;
mod busca_extra;
mod roda;
mod textos_campos;
mod midia;
mod textos_ajuda;
mod textos_biblioteca;
mod alca_cota;
mod engrenagens_abas_ui;
mod engrenagens_ui;
mod engrenagens_verificar_ui;
mod transmissao_ui;
mod textos_transmissao;
mod eixo_ui;
mod elementos;
mod propriedades_graficas;
mod pincel_aparencia;
mod preso;
mod textos_biblioteca3;
mod textos_biblioteca4;
mod textos_biblioteca5;
mod textos_biblioteca6;
mod textos_biblioteca7;
mod texturas_prontas;
mod texturas_geradas;
mod textos_conversor;
mod textos_dwg_dxf;
mod textos_formatos;
mod textos_visualizacao;
mod assoc_fkv;
mod assoc_docs;
mod textos_assoc;
mod textos_malha;
mod textos_impressao;
mod malha_ui;
mod cam_cena;
mod cam_demo;
mod cam_ui;
mod torno_cena;
mod torno_ui;
mod impressao_ui;
mod textos_intercambio;
mod textos_projeto;
mod textos_desenho;
mod textos_desenho_cotas;
mod textos_desenho_tabelas;
mod textos_carimbo;
mod textos_desenho_vistas;
mod textos_desenho_esboco;
mod textos_desenho_inspecao;
mod textos_pmi_esquema;
mod textos_estrutural;
mod textos_envoltoria;
mod textos_solda;
mod textos_dobra_tubo;
mod textos_tubo_dobrado;
mod textos_boca_de_lobo;
mod st_dobra_ui;
mod st_dobra_corte_ui;
mod st_cantos_ui;
mod st_acesso_ui;
mod tubulacao_ui;
mod textos_tubulacao;
mod st_tocha_ui;
mod st_corte_tubo_ui;
mod st_portico_ui;
mod st_envoltoria_ui;
mod st_limite_ui;
mod textos_st_limite;
mod st_encaixe_ui;
mod textos_encaixe;
mod textos_conjunto;
mod textos_prendedores;
mod textos_tensao;
mod textos_fileira;
mod textos_l3_modelagem;
mod termino_giro_ui;
mod pontos_csv;
mod textos_l2_montagem;
mod textos_moldes;
mod asm_demo_pecas;
mod st_montagem_ui;
mod st_corte_liga;
mod st_maquina_ui;
mod textos_st_corte;
mod textos_chapa;
mod chapa_estilo_ui;
mod chapa_material_ui;
mod chapa_laco_ui;
mod chapa_canto_ui;
mod chapa_aba_limites_ui;
mod chapa_deformacao;
mod chapa_unif_ui;
mod chapa_b35_ui;
mod chapa_fab_ui;
mod chapa_dobra_vista;
mod asm_sequencia_ui;
mod ferramental_ui;
mod textos_manufatura;
mod chapa_anim_ui;
mod textos_chapa_fab;
mod chapa_alivio_ui;
mod textos_b40;
mod textos_r4;
mod textos_r3b;
mod curvas_modelo;
mod st_alcas;
mod st_esqueleto;
mod st_secao;
mod st_painel;
mod st_placas_ui;
mod st_solda_ui;
mod st_ligacao_ui;
mod textos_ligacoes;
mod textos_restos;
mod chapa_painel_ui;
mod biblioteca_ui;
mod reparo_ui;
#[cfg(test)]
mod checklist_solidos;
#[cfg(test)]
mod checklist_comandos;
mod textos_montagem;
mod textos_montagem3;
mod textos_montagem4;
mod asm_inserir;
mod asm_inserir_projeto;
mod asm_interf;
mod asm_varrido;
mod asm_repeticao;
mod asm_reuso;
mod asm_espelho;
mod asm_graus;
mod asm_resolver;
mod asm_fixadores;
mod asm_conjunto;
mod asm_prendedores;
mod asm_tensao;
mod asm_fileira;
mod asm_chaveta;
mod calculo_ui;
mod calculo_rotativos_ui;
mod textos_calculo;
mod textos_cam;
mod textos_torno;
mod textos_chaveta;
mod asm_encaixe;
mod textos_plm;
mod textos_colaboracao;
mod textos_ra;
mod textos_arvore_produto;
mod textos_fabrica;
mod textos_liberacao;
mod textos_curso;
mod curso;
mod curso_exemplos;
mod mapa_macro;
mod compat;
mod curso_ui;
mod tutoriais;
mod figura_cota;
mod textos_pmi;
mod textos_pmi_step;
mod textos_pmi_captura;
mod textos_pmi_nota;
mod textos_superficies;
mod textos_solidos;
mod textos_referencias;
mod ref_nome;
mod textos_edicao_direta;
mod textos_dfm;
mod textos_paineis;
mod textos_layout;
mod textos_barras;
mod textos_subelementos;
mod textos_selecao;
mod caixa_sub;
#[cfg(test)]
mod subelementos_testes;
mod textos_elementos;
mod textos_rodada2;
mod textos_r3c;
mod textos_comandos;
mod textos_proximo;
mod textos_opcoes;
mod textos_docs;
mod nav_perfil;
mod zoom_roda;
mod textos_sketch_origem;
mod textos_arvore_soltura;
mod dfm_ui;
mod sup_inclinacao;
mod saida_faces;
mod molde_ui;
mod plastico_ui;
mod plastico_rec_ui;
mod demo_plastico;
mod textos_plastico;
mod textos_features;
mod tabela_projeto_ui;
mod arestas_ui;
mod arestas_previa;
mod textos_forma;
mod forma_edit;
mod forma_sel;
mod forma_vinculo_ui;
mod forma_ui;
mod sketch_fluxo;
mod sketch_cadeia;
mod sketch_gesto;
mod sketch_canto;
mod sketch_espelho;
mod sketch_restringe;
mod sketch_cota;
mod sketch_cores;
mod sketch_relimita;
mod sketch_elipse_corta;
mod sketch_divide;
mod cota_config;
mod sketch_canto_arco;
mod sketch_face;
mod sketch_imagem_arquivo;
mod sketch_imagem_ui;
mod sketch_arraste;
mod sketch_barra;
mod sketch_demo;
mod sketch_sombra;
mod sketch_controle_ui;
mod sketch_painel;
mod sketch_snap;
mod sketch_textos;
mod textos_sketch_formas;
mod textos_sketch_padrao;
mod sketch_padrao_ui;
mod sketch_conflito_ui;
mod sketch_arvore;
mod sketch_pub;
mod rotulo_ligado;
mod perfil;
mod relatorio;
mod param_ui;
mod config_camadas;
mod config_externos;
mod camada3d;
mod config_ui;
mod textos_config;
mod acessibilidade;
mod alinhar_vista;
mod camera_nav;
mod arabesco;
mod inicio_tema;
mod tela_inicial;
mod textos_inicio;
mod props_geometria;
mod asm_fundo;
mod instancias;
mod medir_quadros;
mod desempenho;
mod textos_desempenho;
mod textos_montagem5;
mod textos_posicoes;
mod textos_montagem6;
mod textos_r4b;
mod textos_montagem7;
mod textos_montagem_sem_arquivo;
mod textos_r3;
mod rotulos_pt;
mod dialogo_dono;
mod avisos;
mod textos_fechamont;
mod mouse3d;
mod mouse3d_hid;
mod textos_mouse3d;
mod textos_acessibilidade;
#[cfg(test)]
mod padrao;

use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};

/// Configuração padrão do egui, mais os formatos específicos do adaptador no dispositivo: sem eles o
/// anti-serrilhamento só pode ser 1× ou 4× (2× e 8× dependem dessa feature).
fn wgpu_options() -> egui_wgpu::WgpuConfiguration {
    let mut cfg = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(novo) = &mut cfg.wgpu_setup {
        novo.device_descriptor = std::sync::Arc::new(|adapter| {
            let base = if adapter.get_info().backend == wgpu::Backend::Gl { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::default() };
            wgpu::DeviceDescriptor {
                label: Some("fenkra wgpu device"),
                required_features: adapter.features() & wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
                // a cena inteira vai num buffer só: com o limite padrão de 256 MiB, uma montagem grande
                // derrubava o programa ao subir a malha. Vale o que a placa aceita
                required_limits: wgpu::Limits { max_texture_dimension_2d: 8192, max_buffer_size: adapter.limits().max_buffer_size, ..base },
                ..Default::default()
            }
        });
    }
    cfg
}

fn opcoes(modo: partida::Modo) -> eframe::NativeOptions {
    let mut wgpu_options = wgpu_options();
    partida::aplicar_modo(&mut wgpu_options, modo);
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(tamanho_de_captura().unwrap_or([1360., 780.])).with_maximized(tamanho_de_captura().is_none()).with_min_inner_size([900., 600.]).with_title(concat!("Fenkra CAD ", env!("CARGO_PKG_VERSION")))
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/app/fenix-256.png")).unwrap_or_default()),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        ..Default::default()
    }
}

/// Abre a janela tentando, na ordem, o adaptador padrão, Vulkan, OpenGL e o modo seguro. Cada falha
/// vai para o `partida.log`; se nenhuma funcionar, uma caixa de mensagem explica o que aconteceu.
/// Desenvolvimento: `FENKRA_DEMO_TAMANHO=1280x720` abre a janela nesse tamanho, para a captura.
fn tamanho_de_captura() -> Option<[f32; 2]> {
    let t = std::env::var("FENKRA_DEMO_TAMANHO").ok()?;
    let (l, a) = t.split_once('x')?;
    Some([l.parse().ok()?, a.parse().ok()?])
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // FENKRA_DEMO_CATALOGO: este processo só coordena as fotos, um passo por processo filho
    if let Some(codigo) = app::catalogo::coordenar() {
        std::process::exit(codigo);
    }
    // B393: o desenho projeta cada vista de montagem num processo deste mesmo executável
    if let Some(codigo) = fenkra_desenho::hlr_processos::principal(&args) {
        std::process::exit(codigo);
    }
    if let Ok(exe) = std::env::current_exe() {
        fenkra_desenho::hlr_processos::definir_executavel(exe);
    }
    // duplo clique num .fkv (B365): abre o pacote no navegador e sai, sem subir a janela
    if assoc_fkv::tratar_argumentos(&args) {
        return Ok(());
    }
    partida::iniciar();
    if args.iter().any(|a| a == "--diagnostico") {
        partida::diagnostico();
        return Ok(());
    }
    let seguro = args.iter().any(|a| a == "--seguro");
    // `.fkp`, `.fka` ou `.fkd` na linha de comando (ou duplo clique) abre o arquivo (B389)
    let arquivo = abertura::arquivo_da_linha(&args);
    let forcado = std::env::var("WGPU_BACKEND").ok().filter(|v| !v.is_empty());
    let mut erros: Vec<(partida::Modo, String)> = Vec::new();
    for modo in partida::Modo::tentativas(seguro, forcado.is_some()) {
        partida::registrar("tentativa", modo.nome());
        let r = eframe::run_native(
            "Fenkra",
            opcoes(modo),
            Box::new({
                let arquivo = arquivo.clone();
                move |cc| {
                let mut app = app::App::new(cc);
                if let Some(p) = &arquivo {
                    app.open_path(p);
                }
                if let Some(rs) = &cc.wgpu_render_state {
                    let hw = perfil::detectar(rs);
                    app.avaliar_perfil(&hw);
                    if partida::registrar_adaptador(rs, modo) {
                        crate::i18n::set_english(app.settings.english);
                        app.toast(crate::i18n::tr("Adaptador gráfico por software: o Fenkra abre, mas fica lento. Atualize o driver da placa de vídeo."), true);
                    }
                }
                Ok(Box::new(app))
                }
            }),
        );
        match r {
            Ok(()) => {
                partida::registrar("fim", "encerrado normalmente");
                return Ok(());
            }
            Err(e) => erros.push((modo, e.to_string())),
        }
    }
    partida::falha_de_gpu(&erros, forcado);
    match erros.pop() {
        Some((_, e)) => Err(eframe::Error::AppCreation(e.into())),
        None => Ok(()),
    }
}
