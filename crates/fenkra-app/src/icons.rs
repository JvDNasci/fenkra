// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ícones SVG. A família nova fica em assets/icons2 (scripts/gerar_icones2.py): traço sem cor fixa, com os
//! marcadores BASE e RES trocados aqui pelas cores do tema. A antiga, em assets/icons, é só a reserva de
//! quem ainda não tem desenho novo.

use eframe::egui::{self, ImageSource};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use crate::i18n::tr;
use crate::icone_anim;
use crate::theme;

/// Ícones já pintados com a paleta do tema atual, por nome.
///
/// O egui guarda bytes, imagem e textura pela URI. Por isso a URI carrega as duas cores: ao mudar a
/// paleta, a URI muda e o ícone é refeito; ao voltar a uma paleta já vista, o egui reaproveita o que
/// tem. Entre uma troca e outra `get` só clona a entrada daqui, sem refazer SVG a cada quadro.
struct Pintados {
    rev: u64,
    base: [u8; 3],
    res: [u8; 3],
    prontos: HashMap<String, ImageSource<'static>>,
}

impl Pintados {
    fn novo(rev: u64, (base, res): ([u8; 3], [u8; 3])) -> Self {
        Self { rev, base, res, prontos: HashMap::new() }
    }

    fn fonte(&mut self, nome: &str) -> Option<ImageSource<'static>> {
        if let Some(pronto) = self.prontos.get(nome) {
            return Some(pronto.clone());
        }
        let svg = pintar(modelo(nome)?, self.base, self.res);
        let fonte = ImageSource::Bytes {
            uri: Cow::Owned(uri(nome, self.base, self.res)),
            bytes: egui::load::Bytes::Shared(Arc::from(svg.into_bytes())),
        };
        self.prontos.insert(nome.to_owned(), fonte.clone());
        Some(fonte)
    }
}

thread_local! {
    // A interface desenha numa thread só; assim a consulta de cada ícone dispensa trava.
    static PINTADOS: RefCell<Pintados> = RefCell::new(Pintados::novo(0, ([0; 3], [0; 3])));
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

/// Troca os marcadores do modelo pelas cores.
fn pintar(modelo: &str, base: [u8; 3], res: [u8; 3]) -> String {
    modelo.replace("BASE", &format!("#{}", hex(base))).replace("RES", &format!("#{}", hex(res)))
}

/// Sem `#` na URI: o egui corta nele ao procurar a extensão, e o carregador de SVG recusaria o ícone.
fn uri(nome: &str, base: [u8; 3], res: [u8; 3]) -> String {
    format!("bytes://icons2/{}-{}/{nome}.svg", hex(base), hex(res))
}

/// O nome tem desenho na família nova.
#[cfg(test)]
pub fn existe(nome: &str) -> bool {
    modelo(nome).is_some()
}

/// Texto do SVG da família nova (com as cores ainda por pintar), para conferir desenhos repetidos.
pub fn modelo_texto(nome: &str) -> Option<&'static str> {
    modelo(nome)
}

/// Ícone pelo nome, nas cores do tema atual. Sem desenho novo, cai no ícone antigo.
pub fn get(name: &str) -> ImageSource<'static> {
    PINTADOS.with_borrow_mut(|p| {
        let rev = theme::theme_rev();
        if p.rev != rev {
            *p = Pintados::novo(rev, theme::icon_colors());
        }
        p.fonte(name)
    }).unwrap_or_else(|| antigo(name))
}

/// Ícone em outro par de cores: o da árvore sobre um fundo em que as cores do tema não leem.
pub fn get_nas_cores(name: &str, cores: ([u8; 3], [u8; 3])) -> ImageSource<'static> {
    thread_local! {
        static OUTRAS: RefCell<Pintados> = RefCell::new(Pintados::novo(0, ([0; 3], [0; 3])));
    }
    OUTRAS.with_borrow_mut(|p| {
        if (p.base, p.res) != cores {
            *p = Pintados::novo(0, cores);
        }
        p.fonte(name)
    }).unwrap_or_else(|| antigo(name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Camada {
    Base,
    Res,
}

/// Só os caminhos de uma das duas cores, para mover a ação sem mexer na peça.
fn camada(modelo: &str, qual: Camada) -> String {
    let fora = match qual {
        Camada::Base => "RES",
        Camada::Res => "BASE",
    };
    let cabeca = modelo.find("<path").unwrap_or(modelo.len());
    let mut s = modelo[..cabeca].to_owned();
    for trecho in modelo[cabeca..].trim_end().trim_end_matches("</svg>").split_inclusive("/>") {
        if !trecho.contains(fora) {
            s.push_str(trecho);
        }
    }
    s.push_str("</svg>");
    s
}

/// Textura de uma camada no tamanho pedido. O egui guarda uma por URI e tamanho; só os ícones por
/// onde o mouse passou chegam a ter camadas.
fn textura(ctx: &egui::Context, nome: &str, qual: Camada, lado: egui::Vec2) -> Option<egui::TextureId> {
    let (base, res) = theme::icon_colors();
    let sufixo = if qual == Camada::Base { "base" } else { "res" };
    let endereco = format!("bytes://icons2/{}-{}-{sufixo}/{nome}.svg", hex(base), hex(res));
    let svg = pintar(&camada(modelo(nome)?, qual), base, res);
    let imagem = egui::Image::new(ImageSource::Bytes { uri: Cow::Owned(endereco), bytes: egui::load::Bytes::Shared(Arc::from(svg.into_bytes())) });
    match imagem.load_for_size(ctx, lado) {
        Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture.id),
        _ => None,
    }
}

/// Desenha o ícone em `rect`; com o mouse em cima ou o foco do teclado, a ação se move uma vez.
pub fn pintar_em(ui: &egui::Ui, rect: egui::Rect, nome: &str, id: egui::Id, engajado: bool) {
    if let Some(t) = icone_anim::progresso(ui.ctx(), id, engajado) {
        let lado = rect.size();
        if let (Some(b), Some(r)) = (textura(ui.ctx(), nome, Camada::Base, lado), textura(ui.ctx(), nome, Camada::Res, lado)) {
            icone_anim::pintar_camada(ui, b, rect, icone_anim::PARADO);
            icone_anim::pintar_camada(ui, r, rect, icone_anim::quadro(icone_anim::movimento(nome), t));
            return;
        }
    }
    egui::Image::new(get(nome)).paint_at(ui, rect);
}

macro_rules! modelos {
    ($($nome:literal),* $(,)?) => {
        /// Modelo do ícone novo, com os marcadores.
        fn modelo(nome: &str) -> Option<&'static str> {
            match nome {
                $($nome => Some(include_str!(concat!("../../../assets/icons2/", $nome, ".svg"))),)*
                _ => None,
            }
        }
    };
}

// Lista gerada a partir de assets/icons2 (scripts/gerar_icones2.py).
modelos!(
    "atalhos", "menu", "origem", "banc_solidos", "banc_superficies", "banc_montagem", "banc_chapa", "banc_estrutural", "banc_desenho", "cena", "pincel_aparencia", "custos", "asm_instrucoes", "asm_chaveta",
    "asm_calculo", "asm_conjunto", "asm_fileira", "asm_regras_cor", "pmi_captura", "pmi_captura_modelo", "banc_simulacao", "sim_estudo", "sim_fixar", "sim_forca", "sim_pressao", "sim_peso", "sim_calcular", "sim_resultado",
    "esc_estudo", "esc_calcular", "esc_resultado", "banc_compositos", "lam_molde", "lam_camada", "lam_corte", "lam_fibras", "lam_livro", "lam_solido",
    "banc_ergonomia", "erg_manequim", "erg_postura", "erg_alcance", "erg_conforto", "erg_avaliar", "erg_animar", "erg_relatorio",
    "edit_mover_face", "edit_apagar_face", "edit_deslocar_face", "edit_raio_filete",
    "curso", "mapa_macro", "perfil_fluxo", "comparar", "estado_conflito", "estado_editado", "estado_leitura", "estado_liberada", "estado_sem_revisao",
    "conversao_lote", "formatos_suportados", "exportar_arquivo", "pacote_fabrica", "liberar_revisao", "onde_usado", "des_cota_inteligente", "des_esboco", "des_inspecao", "des_inspecao_baloes", "des_inspecao_csv", "des_inspecao_xlsx", "pmi_empilhamento", "des_automatico",
    "des_bloco_titulo", "des_interrompida", "des_corte_local", "des_auxiliar", "des_cota_cadeia", "des_cota_base", "des_cota_ordenada",
    "forma", "forma_caixa", "forma_esfera", "forma_cilindro", "forma_anel", "forma_plano", "forma_extrudar", "forma_laco", "forma_aresta", "forma_borda", "forma_tangencia", "forma_simetria", "forma_converter", "corte3d",
    "an_inclinacao", "an_isofotas", "an_dfm", "verificar", "medir", "medida", "medida_orfa", "pl_regra", "molde", "pl_boss", "pl_snap", "pl_grelha", "pl_lip", "pl_ranhura",
    "abrir_projeto", "ajustar", "an_conexao", "an_curvatura", "an_desvio", "an_pente", "an_sombreado", "an_zebra", "aparencia", "arestas_comando",
    "arestas_selecionar", "arestas_todas", "asm_catalogo", "asm_engrenagens", "asm_fixadores", "asm_furo_pecas", "asm_grupo",
    "asm_inserir", "asm_link", "asm_lista", "asm_nova", "asm_numerar", "asm_peca_nova", "asm_recorte_peca",
    "asm_repeticao", "asm_espelhar", "asm_reusar", "rest_rapida", "rest_sob_pedido", "asm_sub_selecao", "asm_subconjunto", "asm_substituir", "bool_intersecao", "bool_subtrair",
    "bool_unir", "canto", "casca", "chanfro", "chanfro_dist", "chanfro_dist_angulo", "chanfro_dist_dist",
    "circulo3d", "circulo3p", "coletor", "exibicao", "conexao", "config", "conica", "cont_g0", "cont_g1",
    "cont_g2", "cota_angulo", "cota_diametro", "cota_horizontal", "cota_raio", "cota_vertical",
    "curva_extraida", "curva_intersecao", "curva_juntar", "curva_paralela", "curva_proj_sup", "curva_projetada",
    "des_abrir", "des_balao", "des_baloes_auto", "des_bom", "des_centro", "des_corte", "des_cota_al",
    "des_cota_ang", "des_cota_d", "des_cota_h", "des_cota_r", "des_cota_v", "des_datum", "des_detalhe",
    "des_dxf", "des_esquema", "des_folha", "des_gdt", "des_iso", "des_nota", "des_novo", "des_pdf",
    "des_planificada", "des_projetada", "des_rugosidade", "des_salvar", "des_solda", "des_svg", "des_tab_corte",
    "des_tab_dobras", "des_tab_furos", "des_tres_vistas", "des_vista", "des_vista_camera", "escala", "espelho",
    "espessura", "espiral", "estilo", "exemplo", "ext_ate_face", "ext_ate_plano", "ext_ate_superficie",
    "ext_ate_ultimo", "ext_cego", "ext_dois_sentidos", "ext_passante", "ext_saida_filete", "ext_simetrico",
    "extrair", "extrusao", "filete", "filete_assimetrico", "filete_completo", "filete_face_face", "filete_variavel", "filtro", "furo",
    "furo_cego", "furo_contrafurado", "furo_escareado", "furo_passante", "furo_rebaixado", "furo_roscado",
    "furo_simples", "helice", "hib_costurar", "hib_dividir", "hib_engrossar", "hib_fechar", "hib_malha",
    "hib_preencher", "idioma", "banc_cam", "cam_preparo", "cam_facear", "cam_contorno", "cam_bolsao", "cam_furar", "cam_corte2d", "cam_superficie", "cam_tornear", "cam_simular", "cam_gcode", "impressao_mesa", "importar_arquivo", "malha_booleana", "malha_decimar", "malha_reparar", "malha_solido", "solido_malha", "reversa", "junta_came", "junta_cilindrica", "junta_esferica", "junta_parafuso",
    "junta_planar", "junta_ponto_curva", "junta_prismatica", "junta_revolucao", "junta_rigida", "linha_angulo",
    "linha_bissetriz", "linha_direcao", "linha_eixo", "linha_normal", "linha_planos", "linha_pontos",
    "linha_tangente", "macro", "mec_auto", "mec_simular", "mec_varrido", "mec_barras", "mostrar", "multisecoes", "multisecoes_remover",
    "navegacao", "nervura", "nova_peca", "novo_projeto", "ocultar", "ocultos", "op_adicionar", "op_aparar",
    "op_contorno", "op_curar", "op_desaparar", "op_desmontar", "op_dividir", "op_extrapolar", "op_intersecao",
    "op_juntar", "op_multi_extrair", "op_remover", "op_unir", "ortho", "render", "padrao_circular", "padrao_linear",
    "padrao_pontos", "parametro", "pasta", "personalizar", "plano", "plano_2linhas", "plano_3pontos",
    "plano_angulo", "plano_curva", "plano_deslocado", "plano_equacao", "plano_medio", "plano_meio",
    "plano_normal_curva", "plano_paralelo_ponto", "plano_ponto_linha", "plano_ponto_normal", "plano_tangente",
    "pmi_angulo", "pmi_arco", "pmi_baloes", "pmi_base", "pmi_cadeia", "pmi_diametro", "pmi_feature", "pmi_legenda", "pmi_linear", "pmi_nota", "pmi_ordenada", "pmi_raio",
    "pmi_referencia", "pmi_rugosidade", "pmi_solda", "pmi_tolerancia", "polilinha3d", "ponto_centro",
    "ponto_coord", "ponto_curva", "ponto_deslocado", "ponto_entre", "ponto_intersecao",
    "ponto_intersecao_curvas", "ponto_plano", "ponto_proj_curva", "ponto_projetado", "ponto_superficie",
    "ponto_tangente", "prim_caixa", "prim_cilindro", "prim_cone", "prim_cunha", "prim_esfera", "prim_prisma",
    "prim_toro", "prop_minima", "prop_tangente", "r_coincidente", "r_concentrica", "r_fixa", "r_horizontal",
    "r_igual", "r_paralela", "r_perpendicular", "r_ponto_medio", "r_simetrica", "r_tangente", "r_vertical",
    "ranhura", "rasgo_varrido", "recorte", "reforco", "rest_alinhar", "rest_angulo", "rest_atualizar",
    "rest_auto", "rest_coincidencia", "rest_conjunta", "rest_contato", "rest_cremalheira", "rest_distancia",
    "rest_engrenagem", "rest_fixar", "rest_interferencia", "rest_largura", "rest_tangente", "rest_paralelo", "rest_perpendicular", "rest_polia",
    "revolucao", "rosca", "saida", "salvar", "sel_aresta", "sel_caixa_auto", "sel_caixa_cruzada",
    "sel_caixa_janela", "sel_clique", "sel_corpo", "sel_face", "sel_filtro", "sel_vertice", "sk_aparar",
    "sk_arco3", "sk_arco_centro", "sk_auto_cota", "sk_auto_restricao", "sk_chanfro", "sk_checar", "sk_circulo",
    "sk_circulo3", "sk_concluir", "sk_construcao", "sk_converter", "sk_copiar", "sk_cota", "sk_espelhar",
    "sk_estender", "sk_filete", "sk_girar", "sk_grade", "sk_intersecao", "sk_linha", "sk_mover", "sk_offset",
    "sk_poligono", "sk_polilinha", "sk_ponto", "sk_projetar", "sk_rasgo", "sk_retangulo", "sk_retangulo_centro",
    "sk_retangulo3", "sk_paralelogramo", "sk_circulo_tangente",
    "sk_selecionar", "sk_snap", "sk_spline", "sketch", "sm_aba", "sm_aba_curva", "sm_aba_perfil",
    "sm_aba_superficie", "sm_alivio_canto", "sm_bainha", "sm_desdobrar", "sm_dobra_conica", "sm_dobra_linha", "sm_estampo",
    "sm_furo_flangeado", "sm_joggle", "sm_parametros", "sm_parede", "sm_rasgo_circular", "sm_recorte",
    "sm_veneziana", "spine", "spline", "spline_controle", "st_biblioteca", "st_canto_aparar",
    "st_canto_encaixe", "st_canto_meia", "st_canto_nenhum", "st_corte", "st_escada", "st_tubulacao", "st_membro", "st_montagem", "st_placa",
    "st_reforco", "st_solda", "st_assistente", "st_lig_base", "st_lig_emenda", "st_lig_topo", "st_lig_cant", "st_lig_dobradica", "sup_cilindro", "sup_concordancia", "sup_conectar", "sup_deslocada", "sup_esfera",
    "sup_extraida", "sup_extrudada", "sup_filete", "sup_filete_aresta", "sup_multisecoes", "sup_preenchida",
    "sup_regrada", "sup_revolucao", "sup_tubo", "sup_varredura", "sup_varredura_av", "sweep_corrigido", "sweep_fixo",
    "sweep_frenet", "vista_direita", "vista_frente", "vista_iso", "vista_topo", "vista_tras", "vista_esquerda", "vista_base", "vista_normal", "zoom_selecao", "wf_repetir", "sup_polos", "xf_afinidade",
    "xf_escala", "xf_girar", "xf_mover", "xf_simetria", "arvore_zoom_mais", "arvore_zoom_menos",
    "arvore_localizar", "arvore_enquadrar", "arvore_recolher", "painel_restaurar", "barra_mais",
    "qualidade_modelo", "comparar_versoes",
    "sk_elipse", "sk_escalar", "sk_padrao_linear", "sk_padrao_circular", "r_colinear", "sk_dominio", "sk_dividir",
    "sm_aba_perfis", "sm_desdobrar_parcial", "sm_redobrar_parcial", "sm_converter_chapa", "sm_aba_laco", "sm_fecha_canto", "sm_canto_topo", "sm_canto_sobreposto", "sm_canto_sob",
    "padrao_curva", "curva_combinada", "edit_substituir_face"
);

// Lista gerada a partir de assets/icons (scripts/gerar_icones.py).
/// O nome tem desenho na família nova?
#[cfg(test)]
pub fn tem_modelo(nome: &str) -> bool {
    modelo(nome).is_some()
}

fn antigo(name: &str) -> ImageSource<'static> {
    match name {
        "abrir_projeto" => egui::include_image!("../../../assets/icons/abrir_projeto.svg"),
        "ajustar" => egui::include_image!("../../../assets/icons/ajustar.svg"),
        "an_curvatura" => egui::include_image!("../../../assets/icons/an_curvatura.svg"),
        "an_sombreado" => egui::include_image!("../../../assets/icons/an_sombreado.svg"),
        "an_zebra" => egui::include_image!("../../../assets/icons/an_zebra.svg"),
        "aparencia" => egui::include_image!("../../../assets/icons/aparencia.svg"),
        "arestas_comando" => egui::include_image!("../../../assets/icons/arestas_comando.svg"),
        "arestas_selecionar" => egui::include_image!("../../../assets/icons/arestas_selecionar.svg"),
        "arestas_todas" => egui::include_image!("../../../assets/icons/arestas_todas.svg"),
        "asm_furo_pecas" => egui::include_image!("../../../assets/icons/asm_furo_pecas.svg"),
        "asm_grupo" => egui::include_image!("../../../assets/icons/asm_grupo.svg"),
        "asm_inserir" => egui::include_image!("../../../assets/icons/asm_inserir.svg"),
        "asm_link" => egui::include_image!("../../../assets/icons/asm_link.svg"),
        "asm_fixadores" => egui::include_image!("../../../assets/icons/asm_fixadores.svg"),
        "asm_engrenagens" => egui::include_image!("../../../assets/icons/asm_engrenagens.svg"),
        "asm_lista" => egui::include_image!("../../../assets/icons/asm_lista.svg"),
        "asm_nova" => egui::include_image!("../../../assets/icons/asm_nova.svg"),
        "asm_numerar" => egui::include_image!("../../../assets/icons/asm_numerar.svg"),
        "asm_peca_nova" => egui::include_image!("../../../assets/icons/asm_peca_nova.svg"),
        "asm_recorte_peca" => egui::include_image!("../../../assets/icons/asm_recorte_peca.svg"),
        "asm_repeticao" => egui::include_image!("../../../assets/icons/asm_repeticao.svg"),
        "asm_sub_selecao" => egui::include_image!("../../../assets/icons/asm_sub_selecao.svg"),
        "asm_subconjunto" => egui::include_image!("../../../assets/icons/asm_subconjunto.svg"),
        "asm_substituir" => egui::include_image!("../../../assets/icons/asm_substituir.svg"),
        "bool_intersecao" => egui::include_image!("../../../assets/icons/bool_intersecao.svg"),
        "bool_subtrair" => egui::include_image!("../../../assets/icons/bool_subtrair.svg"),
        "bool_unir" => egui::include_image!("../../../assets/icons/bool_unir.svg"),
        "canto" => egui::include_image!("../../../assets/icons/canto.svg"),
        "casca" => egui::include_image!("../../../assets/icons/casca.svg"),
        "chanfro" => egui::include_image!("../../../assets/icons/chanfro.svg"),
        "chanfro_dist" => egui::include_image!("../../../assets/icons/chanfro_dist.svg"),
        "chanfro_dist_angulo" => egui::include_image!("../../../assets/icons/chanfro_dist_angulo.svg"),
        "chanfro_dist_dist" => egui::include_image!("../../../assets/icons/chanfro_dist_dist.svg"),
        "circulo3d" => egui::include_image!("../../../assets/icons/circulo3d.svg"),
        "circulo3p" => egui::include_image!("../../../assets/icons/circulo3p.svg"),
        "coletor" => egui::include_image!("../../../assets/icons/coletor.svg"),
        "exibicao" => egui::include_image!("../../../assets/icons/exibicao.svg"),
        "conexao" => egui::include_image!("../../../assets/icons/conexao.svg"),
        "config" => egui::include_image!("../../../assets/icons/config.svg"),
        "conica" => egui::include_image!("../../../assets/icons/conica.svg"),
        "cont_g0" => egui::include_image!("../../../assets/icons/cont_g0.svg"),
        "cont_g1" => egui::include_image!("../../../assets/icons/cont_g1.svg"),
        "cont_g2" => egui::include_image!("../../../assets/icons/cont_g2.svg"),
        "cota_angulo" => egui::include_image!("../../../assets/icons/cota_angulo.svg"),
        "cota_diametro" => egui::include_image!("../../../assets/icons/cota_diametro.svg"),
        "cota_horizontal" => egui::include_image!("../../../assets/icons/cota_horizontal.svg"),
        "cota_raio" => egui::include_image!("../../../assets/icons/cota_raio.svg"),
        "cota_vertical" => egui::include_image!("../../../assets/icons/cota_vertical.svg"),
        "curva_extraida" => egui::include_image!("../../../assets/icons/curva_extraida.svg"),
        "curva_intersecao" => egui::include_image!("../../../assets/icons/curva_intersecao.svg"),
        "curva_juntar" => egui::include_image!("../../../assets/icons/curva_juntar.svg"),
        "curva_paralela" => egui::include_image!("../../../assets/icons/curva_paralela.svg"),
        "curva_proj_sup" => egui::include_image!("../../../assets/icons/curva_proj_sup.svg"),
        "curva_projetada" => egui::include_image!("../../../assets/icons/curva_projetada.svg"),
        "des_abrir" => egui::include_image!("../../../assets/icons/des_abrir.svg"),
        "des_balao" => egui::include_image!("../../../assets/icons/des_balao.svg"),
        "des_baloes_auto" => egui::include_image!("../../../assets/icons/des_baloes_auto.svg"),
        "des_bom" => egui::include_image!("../../../assets/icons/des_bom.svg"),
        "des_centro" => egui::include_image!("../../../assets/icons/des_centro.svg"),
        "des_corte" => egui::include_image!("../../../assets/icons/des_corte.svg"),
        "des_cota_al" => egui::include_image!("../../../assets/icons/des_cota_al.svg"),
        "des_cota_ang" => egui::include_image!("../../../assets/icons/des_cota_ang.svg"),
        "des_cota_d" => egui::include_image!("../../../assets/icons/des_cota_d.svg"),
        "des_cota_h" => egui::include_image!("../../../assets/icons/des_cota_h.svg"),
        "des_cota_r" => egui::include_image!("../../../assets/icons/des_cota_r.svg"),
        "des_cota_v" => egui::include_image!("../../../assets/icons/des_cota_v.svg"),
        "des_datum" => egui::include_image!("../../../assets/icons/des_datum.svg"),
        "des_detalhe" => egui::include_image!("../../../assets/icons/des_detalhe.svg"),
        "des_dxf" => egui::include_image!("../../../assets/icons/des_dxf.svg"),
        "des_esquema" => egui::include_image!("../../../assets/icons/des_esquema.svg"),
        "des_folha" => egui::include_image!("../../../assets/icons/des_folha.svg"),
        "des_gdt" => egui::include_image!("../../../assets/icons/des_gdt.svg"),
        "des_iso" => egui::include_image!("../../../assets/icons/des_iso.svg"),
        "des_nota" => egui::include_image!("../../../assets/icons/des_nota.svg"),
        "des_novo" => egui::include_image!("../../../assets/icons/des_novo.svg"),
        "des_pdf" => egui::include_image!("../../../assets/icons/des_pdf.svg"),
        "des_planificada" => egui::include_image!("../../../assets/icons/des_planificada.svg"),
        "des_projetada" => egui::include_image!("../../../assets/icons/des_projetada.svg"),
        "des_rugosidade" => egui::include_image!("../../../assets/icons/des_rugosidade.svg"),
        "des_salvar" => egui::include_image!("../../../assets/icons/des_salvar.svg"),
        "des_solda" => egui::include_image!("../../../assets/icons/des_solda.svg"),
        "des_svg" => egui::include_image!("../../../assets/icons/des_svg.svg"),
        "des_tab_corte" => egui::include_image!("../../../assets/icons/des_tab_corte.svg"),
        "des_tab_dobras" => egui::include_image!("../../../assets/icons/des_tab_dobras.svg"),
        "des_tab_furos" => egui::include_image!("../../../assets/icons/des_tab_furos.svg"),
        "des_tres_vistas" => egui::include_image!("../../../assets/icons/des_tres_vistas.svg"),
        "des_vista" => egui::include_image!("../../../assets/icons/des_vista.svg"),
        "des_vista_camera" => egui::include_image!("../../../assets/icons/des_vista_camera.svg"),
        "escala" => egui::include_image!("../../../assets/icons/escala.svg"),
        "espelho" => egui::include_image!("../../../assets/icons/espelho.svg"),
        "espessura" => egui::include_image!("../../../assets/icons/espessura.svg"),
        "espiral" => egui::include_image!("../../../assets/icons/espiral.svg"),
        "estilo" => egui::include_image!("../../../assets/icons/estilo.svg"),
        "exemplo" => egui::include_image!("../../../assets/icons/exemplo.svg"),
        "ext_ate_face" => egui::include_image!("../../../assets/icons/ext_ate_face.svg"),
        "ext_ate_plano" => egui::include_image!("../../../assets/icons/ext_ate_plano.svg"),
        "ext_ate_superficie" => egui::include_image!("../../../assets/icons/ext_ate_superficie.svg"),
        "ext_ate_ultimo" => egui::include_image!("../../../assets/icons/ext_ate_ultimo.svg"),
        "ext_cego" => egui::include_image!("../../../assets/icons/ext_cego.svg"),
        "ext_dois_sentidos" => egui::include_image!("../../../assets/icons/ext_dois_sentidos.svg"),
        "ext_passante" => egui::include_image!("../../../assets/icons/ext_passante.svg"),
        "ext_saida_filete" => egui::include_image!("../../../assets/icons/ext_saida_filete.svg"),
        "ext_simetrico" => egui::include_image!("../../../assets/icons/ext_simetrico.svg"),
        "extrair" => egui::include_image!("../../../assets/icons/extrair.svg"),
        "medir" => egui::include_image!("../../../assets/icons/medir.svg"),
        "medida" => egui::include_image!("../../../assets/icons/medida.svg"),
        "medida_orfa" => egui::include_image!("../../../assets/icons/medida_orfa.svg"),
        "extrusao" => egui::include_image!("../../../assets/icons/extrusao.svg"),
        "filete" => egui::include_image!("../../../assets/icons/filete.svg"),
        "filete_completo" => egui::include_image!("../../../assets/icons/filete_completo.svg"),
        "filete_face_face" => egui::include_image!("../../../assets/icons/filete_face_face.svg"),
        "filete_variavel" => egui::include_image!("../../../assets/icons/filete_variavel.svg"),
        "filtro" => egui::include_image!("../../../assets/icons/filtro.svg"),
        "furo" => egui::include_image!("../../../assets/icons/furo.svg"),
        "furo_cego" => egui::include_image!("../../../assets/icons/furo_cego.svg"),
        "furo_contrafurado" => egui::include_image!("../../../assets/icons/furo_contrafurado.svg"),
        "furo_escareado" => egui::include_image!("../../../assets/icons/furo_escareado.svg"),
        "furo_passante" => egui::include_image!("../../../assets/icons/furo_passante.svg"),
        "furo_rebaixado" => egui::include_image!("../../../assets/icons/furo_rebaixado.svg"),
        "furo_roscado" => egui::include_image!("../../../assets/icons/furo_roscado.svg"),
        "furo_simples" => egui::include_image!("../../../assets/icons/furo_simples.svg"),
        "helice" => egui::include_image!("../../../assets/icons/helice.svg"),
        "hib_costurar" => egui::include_image!("../../../assets/icons/hib_costurar.svg"),
        "hib_dividir" => egui::include_image!("../../../assets/icons/hib_dividir.svg"),
        "hib_engrossar" => egui::include_image!("../../../assets/icons/hib_engrossar.svg"),
        "hib_fechar" => egui::include_image!("../../../assets/icons/hib_fechar.svg"),
        "hib_malha" => egui::include_image!("../../../assets/icons/hib_malha.svg"),
        "hib_preencher" => egui::include_image!("../../../assets/icons/hib_preencher.svg"),
        "idioma" => egui::include_image!("../../../assets/icons/idioma.svg"),
        "junta_came" => egui::include_image!("../../../assets/icons/junta_came.svg"),
        "junta_cilindrica" => egui::include_image!("../../../assets/icons/junta_cilindrica.svg"),
        "junta_esferica" => egui::include_image!("../../../assets/icons/junta_esferica.svg"),
        "junta_parafuso" => egui::include_image!("../../../assets/icons/junta_parafuso.svg"),
        "junta_planar" => egui::include_image!("../../../assets/icons/junta_planar.svg"),
        "junta_ponto_curva" => egui::include_image!("../../../assets/icons/junta_ponto_curva.svg"),
        "junta_prismatica" => egui::include_image!("../../../assets/icons/junta_prismatica.svg"),
        "junta_revolucao" => egui::include_image!("../../../assets/icons/junta_revolucao.svg"),
        "junta_rigida" => egui::include_image!("../../../assets/icons/junta_rigida.svg"),
        "linha_angulo" => egui::include_image!("../../../assets/icons/linha_angulo.svg"),
        "linha_bissetriz" => egui::include_image!("../../../assets/icons/linha_bissetriz.svg"),
        "linha_direcao" => egui::include_image!("../../../assets/icons/linha_direcao.svg"),
        "linha_eixo" => egui::include_image!("../../../assets/icons/linha_eixo.svg"),
        "linha_normal" => egui::include_image!("../../../assets/icons/linha_normal.svg"),
        "linha_planos" => egui::include_image!("../../../assets/icons/linha_planos.svg"),
        "linha_pontos" => egui::include_image!("../../../assets/icons/linha_pontos.svg"),
        "linha_tangente" => egui::include_image!("../../../assets/icons/linha_tangente.svg"),
        "macro" => egui::include_image!("../../../assets/icons/macro.svg"),
        "mec_auto" => egui::include_image!("../../../assets/icons/mec_auto.svg"),
        "mec_simular" => egui::include_image!("../../../assets/icons/mec_simular.svg"),
        "mostrar" => egui::include_image!("../../../assets/icons/mostrar.svg"),
        "multisecoes" => egui::include_image!("../../../assets/icons/multisecoes.svg"),
        "multisecoes_remover" => egui::include_image!("../../../assets/icons/multisecoes_remover.svg"),
        "navegacao" => egui::include_image!("../../../assets/icons/navegacao.svg"),
        "nervura" => egui::include_image!("../../../assets/icons/nervura.svg"),
        "nova_peca" => egui::include_image!("../../../assets/icons/nova_peca.svg"),
        "novo_projeto" => egui::include_image!("../../../assets/icons/novo_projeto.svg"),
        "ocultar" => egui::include_image!("../../../assets/icons/ocultar.svg"),
        "ocultos" => egui::include_image!("../../../assets/icons/ocultos.svg"),
        "op_adicionar" => egui::include_image!("../../../assets/icons/op_adicionar.svg"),
        "op_aparar" => egui::include_image!("../../../assets/icons/op_aparar.svg"),
        "op_contorno" => egui::include_image!("../../../assets/icons/op_contorno.svg"),
        "op_curar" => egui::include_image!("../../../assets/icons/op_curar.svg"),
        "op_desaparar" => egui::include_image!("../../../assets/icons/op_desaparar.svg"),
        "op_desmontar" => egui::include_image!("../../../assets/icons/op_desmontar.svg"),
        "op_dividir" => egui::include_image!("../../../assets/icons/op_dividir.svg"),
        "op_extrapolar" => egui::include_image!("../../../assets/icons/op_extrapolar.svg"),
        "op_intersecao" => egui::include_image!("../../../assets/icons/op_intersecao.svg"),
        "op_juntar" => egui::include_image!("../../../assets/icons/op_juntar.svg"),
        "op_multi_extrair" => egui::include_image!("../../../assets/icons/op_multi_extrair.svg"),
        "op_remover" => egui::include_image!("../../../assets/icons/op_remover.svg"),
        "op_unir" => egui::include_image!("../../../assets/icons/op_unir.svg"),
        "ortho" => egui::include_image!("../../../assets/icons/ortho.svg"),
        "padrao_circular" => egui::include_image!("../../../assets/icons/padrao_circular.svg"),
        "padrao_linear" => egui::include_image!("../../../assets/icons/padrao_linear.svg"),
        "padrao_pontos" => egui::include_image!("../../../assets/icons/padrao_pontos.svg"),
        "parametro" => egui::include_image!("../../../assets/icons/parametro.svg"),
        "pasta" => egui::include_image!("../../../assets/icons/pasta.svg"),
        "personalizar" => egui::include_image!("../../../assets/icons/personalizar.svg"),
        "plano" => egui::include_image!("../../../assets/icons/plano.svg"),
        "plano_2linhas" => egui::include_image!("../../../assets/icons/plano_2linhas.svg"),
        "plano_3pontos" => egui::include_image!("../../../assets/icons/plano_3pontos.svg"),
        "plano_angulo" => egui::include_image!("../../../assets/icons/plano_angulo.svg"),
        "plano_curva" => egui::include_image!("../../../assets/icons/plano_curva.svg"),
        "plano_deslocado" => egui::include_image!("../../../assets/icons/plano_deslocado.svg"),
        "plano_equacao" => egui::include_image!("../../../assets/icons/plano_equacao.svg"),
        "plano_medio" => egui::include_image!("../../../assets/icons/plano_medio.svg"),
        "plano_meio" => egui::include_image!("../../../assets/icons/plano_meio.svg"),
        "plano_normal_curva" => egui::include_image!("../../../assets/icons/plano_normal_curva.svg"),
        "plano_paralelo_ponto" => egui::include_image!("../../../assets/icons/plano_paralelo_ponto.svg"),
        "plano_ponto_linha" => egui::include_image!("../../../assets/icons/plano_ponto_linha.svg"),
        "plano_ponto_normal" => egui::include_image!("../../../assets/icons/plano_ponto_normal.svg"),
        "plano_tangente" => egui::include_image!("../../../assets/icons/plano_tangente.svg"),
        "pmi_angulo" => egui::include_image!("../../../assets/icons/pmi_angulo.svg"),
        "pmi_baloes" => egui::include_image!("../../../assets/icons/pmi_baloes.svg"),
        "pmi_diametro" => egui::include_image!("../../../assets/icons/pmi_diametro.svg"),
        "pmi_legenda" => egui::include_image!("../../../assets/icons/pmi_legenda.svg"),
        "pmi_linear" => egui::include_image!("../../../assets/icons/pmi_linear.svg"),
        "pmi_nota" => egui::include_image!("../../../assets/icons/pmi_nota.svg"),
        "pmi_raio" => egui::include_image!("../../../assets/icons/pmi_raio.svg"),
        "pmi_referencia" => egui::include_image!("../../../assets/icons/pmi_referencia.svg"),
        "pmi_rugosidade" => egui::include_image!("../../../assets/icons/pmi_rugosidade.svg"),
        "pmi_solda" => egui::include_image!("../../../assets/icons/pmi_solda.svg"),
        "pmi_tolerancia" => egui::include_image!("../../../assets/icons/pmi_tolerancia.svg"),
        "polilinha3d" => egui::include_image!("../../../assets/icons/polilinha3d.svg"),
        "ponto_centro" => egui::include_image!("../../../assets/icons/ponto_centro.svg"),
        "ponto_coord" => egui::include_image!("../../../assets/icons/ponto_coord.svg"),
        "ponto_curva" => egui::include_image!("../../../assets/icons/ponto_curva.svg"),
        "ponto_deslocado" => egui::include_image!("../../../assets/icons/ponto_deslocado.svg"),
        "ponto_entre" => egui::include_image!("../../../assets/icons/ponto_entre.svg"),
        "ponto_intersecao" => egui::include_image!("../../../assets/icons/ponto_intersecao.svg"),
        "ponto_intersecao_curvas" => egui::include_image!("../../../assets/icons/ponto_intersecao_curvas.svg"),
        "ponto_plano" => egui::include_image!("../../../assets/icons/ponto_plano.svg"),
        "ponto_proj_curva" => egui::include_image!("../../../assets/icons/ponto_proj_curva.svg"),
        "ponto_projetado" => egui::include_image!("../../../assets/icons/ponto_projetado.svg"),
        "ponto_superficie" => egui::include_image!("../../../assets/icons/ponto_superficie.svg"),
        "ponto_tangente" => egui::include_image!("../../../assets/icons/ponto_tangente.svg"),
        "prim_caixa" => egui::include_image!("../../../assets/icons/prim_caixa.svg"),
        "prim_cilindro" => egui::include_image!("../../../assets/icons/prim_cilindro.svg"),
        "prim_cone" => egui::include_image!("../../../assets/icons/prim_cone.svg"),
        "prim_cunha" => egui::include_image!("../../../assets/icons/prim_cunha.svg"),
        "prim_esfera" => egui::include_image!("../../../assets/icons/prim_esfera.svg"),
        "prim_prisma" => egui::include_image!("../../../assets/icons/prim_prisma.svg"),
        "prim_toro" => egui::include_image!("../../../assets/icons/prim_toro.svg"),
        "prop_minima" => egui::include_image!("../../../assets/icons/prop_minima.svg"),
        "prop_tangente" => egui::include_image!("../../../assets/icons/prop_tangente.svg"),
        "r_coincidente" => egui::include_image!("../../../assets/icons/r_coincidente.svg"),
        "r_concentrica" => egui::include_image!("../../../assets/icons/r_concentrica.svg"),
        "r_fixa" => egui::include_image!("../../../assets/icons/r_fixa.svg"),
        "r_horizontal" => egui::include_image!("../../../assets/icons/r_horizontal.svg"),
        "r_igual" => egui::include_image!("../../../assets/icons/r_igual.svg"),
        "r_paralela" => egui::include_image!("../../../assets/icons/r_paralela.svg"),
        "r_perpendicular" => egui::include_image!("../../../assets/icons/r_perpendicular.svg"),
        "r_ponto_medio" => egui::include_image!("../../../assets/icons/r_ponto_medio.svg"),
        "r_simetrica" => egui::include_image!("../../../assets/icons/r_simetrica.svg"),
        "r_tangente" => egui::include_image!("../../../assets/icons/r_tangente.svg"),
        "r_vertical" => egui::include_image!("../../../assets/icons/r_vertical.svg"),
        "ranhura" => egui::include_image!("../../../assets/icons/ranhura.svg"),
        "rasgo_varrido" => egui::include_image!("../../../assets/icons/rasgo_varrido.svg"),
        "recorte" => egui::include_image!("../../../assets/icons/recorte.svg"),
        "reforco" => egui::include_image!("../../../assets/icons/reforco.svg"),
        "rest_alinhar" => egui::include_image!("../../../assets/icons/rest_alinhar.svg"),
        "rest_angulo" => egui::include_image!("../../../assets/icons/rest_angulo.svg"),
        "rest_atualizar" => egui::include_image!("../../../assets/icons/rest_atualizar.svg"),
        "rest_auto" => egui::include_image!("../../../assets/icons/rest_auto.svg"),
        "rest_coincidencia" => egui::include_image!("../../../assets/icons/rest_coincidencia.svg"),
        "rest_conjunta" => egui::include_image!("../../../assets/icons/rest_conjunta.svg"),
        "rest_contato" => egui::include_image!("../../../assets/icons/rest_contato.svg"),
        "rest_cremalheira" => egui::include_image!("../../../assets/icons/rest_cremalheira.svg"),
        "rest_distancia" => egui::include_image!("../../../assets/icons/rest_distancia.svg"),
        "rest_engrenagem" => egui::include_image!("../../../assets/icons/rest_engrenagem.svg"),
        "rest_fixar" => egui::include_image!("../../../assets/icons/rest_fixar.svg"),
        "rest_interferencia" => egui::include_image!("../../../assets/icons/rest_interferencia.svg"),
        "rest_paralelo" => egui::include_image!("../../../assets/icons/rest_paralelo.svg"),
        "rest_perpendicular" => egui::include_image!("../../../assets/icons/rest_perpendicular.svg"),
        "rest_polia" => egui::include_image!("../../../assets/icons/rest_polia.svg"),
        "revolucao" => egui::include_image!("../../../assets/icons/revolucao.svg"),
        "rosca" => egui::include_image!("../../../assets/icons/rosca.svg"),
        "saida" => egui::include_image!("../../../assets/icons/saida.svg"),
        "salvar" => egui::include_image!("../../../assets/icons/salvar.svg"),
        "sel_aresta" => egui::include_image!("../../../assets/icons/sel_aresta.svg"),
        "sel_caixa_auto" => egui::include_image!("../../../assets/icons/sel_caixa_auto.svg"),
        "sel_caixa_cruzada" => egui::include_image!("../../../assets/icons/sel_caixa_cruzada.svg"),
        "sel_caixa_janela" => egui::include_image!("../../../assets/icons/sel_caixa_janela.svg"),
        "sel_clique" => egui::include_image!("../../../assets/icons/sel_clique.svg"),
        "sel_corpo" => egui::include_image!("../../../assets/icons/sel_corpo.svg"),
        "sel_face" => egui::include_image!("../../../assets/icons/sel_face.svg"),
        "sel_filtro" => egui::include_image!("../../../assets/icons/sel_filtro.svg"),
        "sel_vertice" => egui::include_image!("../../../assets/icons/sel_vertice.svg"),
        "sk_aparar" => egui::include_image!("../../../assets/icons/sk_aparar.svg"),
        "sk_arco3" => egui::include_image!("../../../assets/icons/sk_arco3.svg"),
        "sk_arco_centro" => egui::include_image!("../../../assets/icons/sk_arco_centro.svg"),
        "sk_auto_cota" => egui::include_image!("../../../assets/icons/sk_auto_cota.svg"),
        "sk_auto_restricao" => egui::include_image!("../../../assets/icons/sk_auto_restricao.svg"),
        "sk_chanfro" => egui::include_image!("../../../assets/icons/sk_chanfro.svg"),
        "sk_checar" => egui::include_image!("../../../assets/icons/sk_checar.svg"),
        "sk_circulo" => egui::include_image!("../../../assets/icons/sk_circulo.svg"),
        "sk_circulo3" => egui::include_image!("../../../assets/icons/sk_circulo3.svg"),
        "sk_concluir" => egui::include_image!("../../../assets/icons/sk_concluir.svg"),
        "sk_construcao" => egui::include_image!("../../../assets/icons/sk_construcao.svg"),
        "sk_converter" => egui::include_image!("../../../assets/icons/sk_converter.svg"),
        "sk_copiar" => egui::include_image!("../../../assets/icons/sk_copiar.svg"),
        "sk_cota" => egui::include_image!("../../../assets/icons/sk_cota.svg"),
        "sk_espelhar" => egui::include_image!("../../../assets/icons/sk_espelhar.svg"),
        "sk_estender" => egui::include_image!("../../../assets/icons/sk_estender.svg"),
        "sk_filete" => egui::include_image!("../../../assets/icons/sk_filete.svg"),
        "sk_girar" => egui::include_image!("../../../assets/icons/sk_girar.svg"),
        "sk_grade" => egui::include_image!("../../../assets/icons/sk_grade.svg"),
        "sk_intersecao" => egui::include_image!("../../../assets/icons/sk_intersecao.svg"),
        "sk_linha" => egui::include_image!("../../../assets/icons/sk_linha.svg"),
        "sk_mover" => egui::include_image!("../../../assets/icons/sk_mover.svg"),
        "sk_offset" => egui::include_image!("../../../assets/icons/sk_offset.svg"),
        "sk_poligono" => egui::include_image!("../../../assets/icons/sk_poligono.svg"),
        "sk_polilinha" => egui::include_image!("../../../assets/icons/sk_polilinha.svg"),
        "sk_ponto" => egui::include_image!("../../../assets/icons/sk_ponto.svg"),
        "sk_projetar" => egui::include_image!("../../../assets/icons/sk_projetar.svg"),
        "sk_rasgo" => egui::include_image!("../../../assets/icons/sk_rasgo.svg"),
        "sk_retangulo" => egui::include_image!("../../../assets/icons/sk_retangulo.svg"),
        "sk_retangulo_centro" => egui::include_image!("../../../assets/icons/sk_retangulo_centro.svg"),
        "sk_retangulo3" => egui::include_image!("../../../assets/icons/sk_retangulo3.svg"),
        "sk_paralelogramo" => egui::include_image!("../../../assets/icons/sk_paralelogramo.svg"),
        "sk_circulo_tangente" => egui::include_image!("../../../assets/icons/sk_circulo_tangente.svg"),
        "sk_selecionar" => egui::include_image!("../../../assets/icons/sk_selecionar.svg"),
        "sk_snap" => egui::include_image!("../../../assets/icons/sk_snap.svg"),
        "sk_spline" => egui::include_image!("../../../assets/icons/sk_spline.svg"),
        "sketch" => egui::include_image!("../../../assets/icons/sketch.svg"),
        "sm_aba" => egui::include_image!("../../../assets/icons/sm_aba.svg"),
        "sm_aba_curva" => egui::include_image!("../../../assets/icons/sm_aba_curva.svg"),
        "sm_aba_perfil" => egui::include_image!("../../../assets/icons/sm_aba_perfil.svg"),
        "sm_aba_superficie" => egui::include_image!("../../../assets/icons/sm_aba_superficie.svg"),
        "sm_alivio_canto" => egui::include_image!("../../../assets/icons/sm_alivio_canto.svg"),
        "sm_bainha" => egui::include_image!("../../../assets/icons/sm_bainha.svg"),
        "sm_desdobrar" => egui::include_image!("../../../assets/icons/sm_desdobrar.svg"),
        "sm_dobra_linha" => egui::include_image!("../../../assets/icons/sm_dobra_linha.svg"),
        "sm_estampo" => egui::include_image!("../../../assets/icons/sm_estampo.svg"),
        "sm_furo_flangeado" => egui::include_image!("../../../assets/icons/sm_furo_flangeado.svg"),
        "sm_joggle" => egui::include_image!("../../../assets/icons/sm_joggle.svg"),
        "sm_parametros" => egui::include_image!("../../../assets/icons/sm_parametros.svg"),
        "sm_parede" => egui::include_image!("../../../assets/icons/sm_parede.svg"),
        "sm_rasgo_circular" => egui::include_image!("../../../assets/icons/sm_rasgo_circular.svg"),
        "sm_recorte" => egui::include_image!("../../../assets/icons/sm_recorte.svg"),
        "sm_veneziana" => egui::include_image!("../../../assets/icons/sm_veneziana.svg"),
        "spine" => egui::include_image!("../../../assets/icons/spine.svg"),
        "spline" => egui::include_image!("../../../assets/icons/spline.svg"),
        "spline_controle" => egui::include_image!("../../../assets/icons/spline_controle.svg"),
        "st_biblioteca" => egui::include_image!("../../../assets/icons/st_biblioteca.svg"),
        "st_canto_aparar" => egui::include_image!("../../../assets/icons/st_canto_aparar.svg"),
        "st_canto_encaixe" => egui::include_image!("../../../assets/icons/st_canto_encaixe.svg"),
        "st_canto_meia" => egui::include_image!("../../../assets/icons/st_canto_meia.svg"),
        "st_canto_nenhum" => egui::include_image!("../../../assets/icons/st_canto_nenhum.svg"),
        "st_corte" => egui::include_image!("../../../assets/icons/st_corte.svg"),
        "st_montagem" => egui::include_image!("../../../assets/icons/st_montagem.svg"),
        "st_membro" => egui::include_image!("../../../assets/icons/st_membro.svg"),
        "st_placa" => egui::include_image!("../../../assets/icons/st_placa.svg"),
        "st_reforco" => egui::include_image!("../../../assets/icons/st_reforco.svg"),
        "sup_cilindro" => egui::include_image!("../../../assets/icons/sup_cilindro.svg"),
        "sup_concordancia" => egui::include_image!("../../../assets/icons/sup_concordancia.svg"),
        "sup_conectar" => egui::include_image!("../../../assets/icons/sup_conectar.svg"),
        "sup_deslocada" => egui::include_image!("../../../assets/icons/sup_deslocada.svg"),
        "sup_esfera" => egui::include_image!("../../../assets/icons/sup_esfera.svg"),
        "sup_extraida" => egui::include_image!("../../../assets/icons/sup_extraida.svg"),
        "sup_extrudada" => egui::include_image!("../../../assets/icons/sup_extrudada.svg"),
        "sup_filete" => egui::include_image!("../../../assets/icons/sup_filete.svg"),
        "sup_filete_aresta" => egui::include_image!("../../../assets/icons/sup_filete_aresta.svg"),
        "sup_multisecoes" => egui::include_image!("../../../assets/icons/sup_multisecoes.svg"),
        "sup_preenchida" => egui::include_image!("../../../assets/icons/sup_preenchida.svg"),
        "sup_revolucao" => egui::include_image!("../../../assets/icons/sup_revolucao.svg"),
        "sup_tubo" => egui::include_image!("../../../assets/icons/sup_tubo.svg"),
        "sup_varredura" => egui::include_image!("../../../assets/icons/sup_varredura.svg"),
        "sup_varredura_av" => egui::include_image!("../../../assets/icons/sup_varredura_av.svg"),
        "sweep_corrigido" => egui::include_image!("../../../assets/icons/sweep_corrigido.svg"),
        "sweep_fixo" => egui::include_image!("../../../assets/icons/sweep_fixo.svg"),
        "sweep_frenet" => egui::include_image!("../../../assets/icons/sweep_frenet.svg"),
        "vista_direita" => egui::include_image!("../../../assets/icons/vista_direita.svg"),
        "vista_frente" => egui::include_image!("../../../assets/icons/vista_frente.svg"),
        "vista_iso" => egui::include_image!("../../../assets/icons/vista_iso.svg"),
        "vista_topo" => egui::include_image!("../../../assets/icons/vista_topo.svg"),
        "wf_repetir" => egui::include_image!("../../../assets/icons/wf_repetir.svg"),
        "xf_afinidade" => egui::include_image!("../../../assets/icons/xf_afinidade.svg"),
        "xf_escala" => egui::include_image!("../../../assets/icons/xf_escala.svg"),
        "xf_girar" => egui::include_image!("../../../assets/icons/xf_girar.svg"),
        "xf_mover" => egui::include_image!("../../../assets/icons/xf_mover.svg"),
        "xf_simetria" => egui::include_image!("../../../assets/icons/xf_simetria.svg"),
        _ => egui::include_image!("../../../assets/icons/config.svg"),
    }
}

/// Botão de ferramenta: ícone grande com o nome embaixo (ou só o ícone).
/// Dica: descrição breve na hora; mantendo o mouse 5 s, aparece a descrição avançada.
#[allow(clippy::too_many_arguments)]
pub fn tool_button(ui: &mut egui::Ui, icon: &str, label: &str, size: f32, show_label: bool, selected: bool, brief: &str, advanced: &str) -> egui::Response {
    let (label, brief, advanced) = (tr(label), tr(brief), tr(advanced));
    let font = egui::FontId::proportional(11.5);
    let galley = show_label.then(|| ui.painter().layout_no_wrap(label.to_owned(), font, ui.visuals().text_color()));
    let text_w = galley.as_ref().map(|g| g.size().x).unwrap_or(0.);
    let text_h = galley.as_ref().map(|g| g.size().y + 2.).unwrap_or(0.);
    let w = (size + 10.).max(text_w + 10.);
    let h = size + 6. + text_h;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let resp = hover_help_cmd(ui, resp, icon, label, brief, advanced);
    // B321: Tab chega ao botão e Enter o aciona; o anel mostra onde está o foco
    crate::teclado::anel_de_foco(ui, &resp, rect);
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        let fill = if selected {
            v.selection.bg_fill
        } else if resp.hovered() {
            v.widgets.hovered.weak_bg_fill
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 6., fill);
        let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 3. + size / 2.), egui::vec2(size, size));
        pintar_em(ui, icon_rect, icon, resp.id, resp.hovered() || resp.has_focus());
        // o passo atual do curso aponta este comando (B297)
        if let Some(d) = crate::curso_ui::destaque(ui.ctx()) {
            if d.icone == icon {
                crate::curso_ui::pintar_destaque(ui, rect, d);
            }
        }
        if let Some(g) = galley {
            let pos = egui::pos2(rect.center().x - g.size().x / 2., icon_rect.bottom() + 2.);
            ui.painter().galley(pos, g, v.text_color());
        }
    }
    resp
}

/// Dica em camadas (B60, B278). Camada 1, depois do atraso de dicas (500 ms): nome, atalho atual do
/// mapa e frase. Camada 2, parado ~1,2 s ou com Shift: o GIF curto do comando (quando o pacote de
/// mídia existe) e o mini fluxo numerado com o passo a passo.
pub fn hover_help(ui: &egui::Ui, resp: egui::Response, title: &str, brief: &str, advanced: &str) -> egui::Response {
    hover_help_cmd(ui, resp, "", title, brief, advanced)
}

/// Igual a `hover_help`, para um botão de comando: `icon` identifica a mídia e o atalho.
pub fn hover_help_cmd(ui: &egui::Ui, resp: egui::Response, icon: &str, title: &str, brief: &str, advanced: &str) -> egui::Response {
    let key = resp.id.with("hover_inicio");
    let now = ui.input(|i| i.time);
    if !resp.hovered() {
        ui.ctx().data_mut(|d| d.remove::<f64>(key));
        if !icon.is_empty() {
            crate::midia::exibir::soltar(icon);
        }
        return resp;
    }
    let start = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now));
    let shift = ui.input(|i| i.modifiers.shift);
    // dica simples (B377): só nome e frase, sem animação nem passo a passo
    let simples = crate::dica_anim::simples();
    // B60: F1 com o mouse em cima abre a ajuda do comando (terceira camada)
    crate::ajuda_f1::talvez_abrir(ui.ctx(), icon);
    let estagio2 = !simples && (now - start >= crate::ajuda_f1::estagio_2() || shift) && !advanced.is_empty();
    if !simples && !advanced.is_empty() && !estagio2 {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    let atalho = crate::ajuda_cmd::atalho_do_comando(ui.ctx(), icon);
    let t = if shift { now - start } else { now - start - crate::ajuda_f1::estagio_2() };
    resp.on_hover_ui(|ui| conteudo_dica(ui, icon, title, brief, advanced, atalho.as_deref(), estagio2.then_some(t), simples))
}

/// Corpo da dica em camadas, separado do pairar para a captura (`FENKRA_DEMO_DICA`) desenhar o
/// mesmo que a pessoa vê. `estagio2` traz o tempo desde que a camada 2 abriu.
#[allow(clippy::too_many_arguments)]
pub fn conteudo_dica(ui: &mut egui::Ui, icon: &str, title: &str, brief: &str, advanced: &str, atalho: Option<&str>, estagio2: Option<f64>, simples: bool) {
    ui.set_max_width(320.);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong());
        if let Some(a) = atalho {
            ui.label(egui::RichText::new(format!("[{a}]")).weak().small());
        }
    });
    if !brief.is_empty() && brief != title {
        ui.label(brief);
    }
    if let Some(t) = estagio2 {
        ui.separator();
        if !icon.is_empty() && crate::midia::exibir::tem(icon) {
            crate::midia::exibir::desenhar(ui, icon, t.max(0.), 300.);
        } else if !icon.is_empty() {
            // sem pacote de mídia: a animação feita pelo próprio programa
            crate::dica_anim::desenhar(ui, icon, t.max(0.), 300.);
            ui.add_space(4.);
        }
        crate::ajuda_cmd::mini_fluxo(ui, advanced);
        if !icon.is_empty() {
            ui.label(egui::RichText::new(tr("(F1: ajuda do comando)")).small().weak());
        }
    } else if !advanced.is_empty() && !simples {
        ui.label(egui::RichText::new(tr("(mantenha o mouse para ver o passo a passo)")).small().weak());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::load::{ImagePoll, SizeHint};

    /// Nomes do `match` de `antigo`, que é a lista de tudo que `get` conhece.
    fn nomes() -> Vec<&'static str> {
        let linha = |l: &&'static str| l.trim_start().starts_with('"') && l.contains("=> egui::include_image!");
        include_str!("icons.rs").lines().filter(linha).filter_map(|l| l.split('"').nth(1)).collect()
    }

    fn tem_cor(img: &egui::ColorImage, [r, g, b]: [u8; 3]) -> bool {
        let perto = |a: u8, b: u8| a.abs_diff(b) <= 3;
        img.pixels.iter().any(|p| p.a() == 255 && perto(p.r(), r) && perto(p.g(), g) && perto(p.b(), b))
    }

    #[test]
    fn todo_nome_tem_svg_novo_com_os_dois_marcadores_e_desenha_as_duas_cores() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let (base, res) = ([10, 200, 30], [200, 20, 220]);
        let lista = nomes();
        assert_eq!(lista.len(), 362);
        for nome in lista {
            let svg = modelo(nome).unwrap_or_else(|| panic!("{nome} sem desenho novo"));
            assert!(svg.contains(r#"stroke="BASE""#) && svg.contains(r#"stroke="RES""#), "{nome} sem marcador");
            assert!(!svg.contains('#'), "{nome} com cor fixa");
            let endereco = uri(nome, base, res);
            ctx.include_bytes(endereco.clone(), pintar(svg, base, res).into_bytes());
            let tamanho = SizeHint::Size { width: 96, height: 96, maintain_aspect_ratio: true };
            match ctx.try_load_image(&endereco, tamanho) {
                Ok(ImagePoll::Ready { image }) => {
                    assert!(tem_cor(&image, base), "{nome} não desenha a cor base");
                    assert!(tem_cor(&image, res), "{nome} não desenha a cor de resultado");
                }
                _ => panic!("{nome}: SVG inválido"),
            }
        }
    }

    #[test]
    fn todo_svg_da_pasta_esta_no_programa_e_se_separa_em_duas_camadas() {
        let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons2");
        let mut quantos = 0;
        for arquivo in std::fs::read_dir(pasta).expect("assets/icons2") {
            let nome = arquivo.expect("arquivo").file_name().to_string_lossy().trim_end_matches(".svg").to_owned();
            let svg = modelo(&nome).unwrap_or_else(|| panic!("{nome} fora da lista de modelos"));
            let (base, res) = (camada(svg, Camada::Base), camada(svg, Camada::Res));
            assert!(base.contains("BASE") && !base.contains("RES"), "{nome}: camada da peça");
            assert!(res.contains("RES") && !res.contains("BASE"), "{nome}: camada da ação");
            assert!(base.ends_with("</svg>") && res.starts_with("<svg"), "{nome}");
            quantos += 1;
        }
        assert!(quantos >= 472, "{quantos}");
    }

    #[test]
    fn pintado_fica_guardado_e_a_uri_muda_com_a_paleta() {
        let bytes = |f: &ImageSource<'static>| match f {
            ImageSource::Bytes { uri, bytes: egui::load::Bytes::Shared(b) } => (uri.to_string(), b.clone()),
            _ => panic!("fonte inesperada"),
        };
        let mut claro = Pintados::novo(1, ([1, 2, 3], [4, 5, 6]));
        let (uri_a, a) = bytes(&claro.fonte("filete").expect("filete"));
        let (uri_b, b) = bytes(&claro.fonte("filete").expect("filete"));
        assert!(Arc::ptr_eq(&a, &b), "o segundo pedido refez o SVG");
        assert_eq!(uri_a, uri_b);
        assert!(uri_a.ends_with(".svg") && !uri_a.contains('#'));
        assert!(std::str::from_utf8(&a).expect("utf-8").contains("#010203"));

        let mut escuro = Pintados::novo(2, ([9, 9, 9], [4, 5, 6]));
        let (uri_c, _) = bytes(&escuro.fonte("filete").expect("filete"));
        assert_ne!(uri_a, uri_c);
    }

    #[test]
    fn nome_desconhecido_cai_na_reserva() {
        let mut p = Pintados::novo(1, ([0; 3], [0; 3]));
        assert!(p.fonte("nao_existe").is_none());
    }
}
