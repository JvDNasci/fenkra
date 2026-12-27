// SPDX-License-Identifier: LGPL-2.1-or-later
//! B626: a lista única das opções de Configurações. Cada opção aparece aqui uma vez, com página,
//! grupo, nome, explicação e as chaves de [`Settings`] que ela muda. Dessa lista saem as páginas, a
//! busca, o "Restaurar" por grupo e o teste de que nada ficou inalcançável.

use super::config_barras::{self, EstadoBarras};
use crate::ajuste_ui::{self as ui_a, COLUNA};
use crate::i18n::tr;
use crate::keymap::{Binding, KeyAction, Keymap, Preset};
use crate::personaliza::sem_acento;
use crate::render::DisplayMode;
use crate::settings::{Settings, BACKGROUNDS};
use eframe::egui::{self, vec2, RichText, Ui};
use fenkra_core::Document;

/// Página da navegação, na ordem em que aparece.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pag {
    Aparencia,
    Area,
    Atalhos,
    Mouse,
    Vista,
    Qualidade,
    Modelagem,
    Esboco,
    Cotagem,
    Perfis,
    Integracoes,
}

/// (página, ícone da família, nome, descrição).
pub const PAGINAS: [(Pag, &str, &str, &str); 11] = [
    (Pag::Aparencia, "aparencia", "Aparência", "Tema, idioma, tamanho do texto e acessibilidade."),
    (Pag::Area, "personalizar", "Área de trabalho", "Onde ficam as barras, as abas e as seções da árvore."),
    (Pag::Atalhos, "atalhos", "Atalhos", "Teclas e roda de comandos."),
    (Pag::Mouse, "navegacao", "Mouse e seleção", "Como girar a vista, o que o clique pega e o mouse 3D."),
    (Pag::Vista, "exibicao", "Vista 3D", "Estilo de desenho da peça, fundo e elementos de referência."),
    (Pag::Qualidade, "render", "Qualidade e desempenho", "Quanto o computador trabalha para desenhar a vista."),
    (Pag::Modelagem, "parametro", "Modelagem", "Quando o modelo é recalculado e quanto dá para desfazer."),
    (Pag::Esboco, "sketch", "Esboço", "Grade, encaixes e restrições ao desenhar."),
    (Pag::Cotagem, "des_cota_inteligente", "Cotagem", "Norma, precisão e tamanho das cotas."),
    (Pag::Perfis, "pasta", "Perfis e documentos", "Levar o seu jeito para outro computador ou gravar na peça."),
    (Pag::Integracoes, "conexao", "Integrações", "Programas de fora e abertura de arquivos pelo Windows."),
];

/// Toda opção das janelas de ajuste.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Tema,
    Idioma,
    Escala,
    EscalaFonte,
    TamanhoIcones,
    NomesIcones,
    AnimarInicio,
    AnimarIcones,
    IconesSistema,
    DicaSimples,
    AtrasoDica,
    Dicas,
    DicaAtalho,
    ProximoPasso,
    AjudarCorrigir,
    RealceMouse,
    BrilhoMouse,
    Predefinicao3d,
    LuzForca,
    LuzGiro,
    LuzAltura,
    LuzAmbiente,
    PaletaSegura,
    ReduzirMovimento,
    Teclado,
    Barras,
    Personalizar,
    ArvoreSecoes,
    Predefinicao,
    Roda,
    Teclas,
    PerfilMouse,
    TabelaMouse,
    InverterZoom,
    OrbitaLivre,
    ZoomCursor,
    ZoomVelocidade,
    ZoomSuave,
    GirarVelocidade,
    MoverVelocidade,
    SelFaces,
    SelArestas,
    SelVertices,
    RodaCampos,
    M3Ativo,
    M3Movimento,
    M3Rotacao,
    M3Zona,
    M3Dominante,
    M3Inverter,
    M3MoverPeca,
    M3Botoes,
    Estilo,
    Analise,
    Projecao,
    ArestasSemi,
    Tangentes,
    Linhas,
    ForcaSelecao,
    Degrade,
    CorFundo,
    FundoMouse,
    FundosProntos,
    RefEspessura,
    RefTipo,
    PontoSimbolo,
    PontoTamanho,
    ModoLeve,
    Malha,
    Desvio,
    Angulo,
    Msaa,
    Simplificar,
    Iluminacao,
    Efeitos,
    Sombra,
    Oclusao,
    Pbr,
    Limite,
    Vsync,
    Contador,
    AutoRecalculo,
    Historico,
    Grade,
    PassoGrade,
    Snaps,
    SnapRestringe,
    JuntarPontos,
    AutoRestricoes,
    AutoCotas,
    CotaDigitar,
    SketchGeometria,
    CentroFuro,
    Norma,
    Casas,
    AlturaTexto,
    SoDocumento,
    Perfil,
    Arquivo,
    Camadas,
    LibreDwg,
    AssocFkv,
    AssocDocs,
}

pub struct Info {
    pub op: Op,
    pub pag: Pag,
    pub grupo: &'static str,
    pub nome: &'static str,
    pub ajuda: &'static str,
    /// caminhos no `Settings` gravado (`graficos.msaa`), para restaurar e para o teste de cobertura
    pub chaves: &'static [&'static str],
}

const fn o(op: Op, pag: Pag, grupo: &'static str, nome: &'static str, ajuda: &'static str, chaves: &'static [&'static str]) -> Info {
    Info { op, pag, grupo, nome, ajuda, chaves }
}

use Pag as P;

pub const OPCOES: &[Info] = &[
    o(Op::Tema, P::Aparencia, "Tema", "Tema", "Cores, barra e fundo da vista. Clique numa miniatura para aplicar.", &["theme_name", "theme", "menu_theme", "bg_top", "bg_bottom", "tema_sistema"]),
    o(Op::Idioma, P::Aparencia, "Idioma e tamanho", "Idioma", "Vale para menus e painéis. Nomes já criados na árvore não mudam.", &["english"]),
    o(Op::Escala, P::Aparencia, "Idioma e tamanho", "Tamanho da interface", "Aumenta ou diminui textos e controles. 1,00 é o normal.", &["ui_scale"]),
    o(Op::EscalaFonte, P::Aparencia, "Idioma e tamanho", "Tamanho só do texto", "Além do tamanho da interface. Exemplo: 1,20.", &["acessibilidade.escala_fonte"]),
    o(Op::TamanhoIcones, P::Aparencia, "Idioma e tamanho", "Tamanho dos ícones", "Lado dos botões das barras, em pontos.", &["icon_size"]),
    o(Op::NomesIcones, P::Aparencia, "Idioma e tamanho", "Nome embaixo dos ícones", "Mostra o nome do comando junto do desenho.", &["show_labels"]),
    o(Op::AnimarInicio, P::Aparencia, "Movimento", "Animações da tela inicial", "Realce ao passar o mouse e grade do fundo deslizando devagar.", &["animar_inicio"]),
    o(Op::AnimarIcones, P::Aparencia, "Movimento", "Animar ícones", "O desenho do comando se move uma vez quando o mouse entra.", &["animar_icones"]),
    o(Op::IconesSistema, P::Aparencia, "Movimento", "Seguir o Windows", "Para os ícones quando o Windows pedir menos movimento.", &["icones_seguem_sistema"]),
    o(Op::RealceMouse, P::Aparencia, "Movimento", "Realce sob o mouse", "Marca o botão, campo ou linha sob o cursor.", &["acabamento.realce"]),
    o(Op::BrilhoMouse, P::Aparencia, "Movimento", "Brilho que acompanha o mouse", "Fica atrás dos textos. 0 desliga.", &["acabamento.brilho"]),
    o(Op::Dicas, P::Aparencia, "Dicas", "Mostrar dicas", "Desligue se já conhece os comandos.", &["acabamento.dicas"]),
    o(Op::DicaSimples, P::Aparencia, "Dicas", "Dicas simples", "Só o nome e a frase, sem animação nem passo a passo.", &["dica_simples"]),
    o(Op::AtrasoDica, P::Aparencia, "Dicas", "Espera até a dica aparecer", "Tempo com o mouse parado sobre o botão.", &["atraso_dica_ms"]),
    o(Op::DicaAtalho, P::Aparencia, "Dicas", "Tecla de atalho nas dicas e menus", "Mostra o atalho ao lado do nome do comando.", &["acabamento.atalhos"]),
    o(Op::ProximoPasso, P::Aparencia, "Dicas", "Sugerir o próximo passo", "Na barra de baixo, depois de cada comando e em arquivo vazio.", &["acabamento.proximo"]),
    o(Op::AjudarCorrigir, P::Aparencia, "Dicas", "Oferecer ajuda para corrigir falhas", "Quando o programa falha, mostra o atalho Ajudar a corrigir. Nada é enviado sozinho.", &["ajudar_corrigir"]),
    o(Op::PaletaSegura, P::Aparencia, "Acessibilidade", "Cores seguras para daltonismo", "Troca verde e vermelho por azul e laranja; todo estado também tem símbolo.", &["acessibilidade.paleta_segura"]),
    o(Op::ReduzirMovimento, P::Aparencia, "Acessibilidade", "Reduzir movimento", "A câmera salta em vez de deslizar e a interface não anima.", &["acessibilidade.reduzir_movimento"]),
    o(Op::Teclado, P::Aparencia, "Acessibilidade", "Uso por teclado", "Teclas que funcionam sem o mouse.", &[]),
    o(Op::Barras, P::Area, "Barras e painéis", "Barras e painéis", "Arraste uma barra no desenho da janela ou escolha o lugar na lista. Vale para a bancada atual.", &["barras", "paineis"]),
    o(Op::Personalizar, P::Area, "Abas e comandos", "Abas, grupos e comandos", "Criar abas, esconder comandos e montar grupos seus.", &["custom"]),
    o(Op::ArvoreSecoes, P::Area, "Árvore", "Seções da árvore", "Desligue o que você não usa; nada é apagado.", &["tree_hidden"]),
    o(Op::Predefinicao, P::Atalhos, "Atalhos de outro programa", "Usar os atalhos de outro CAD", "Troca teclado e mouse juntos, pelos atalhos de fábrica de cada um.", &["keys.preset", "nav"]),
    o(Op::Roda, P::Atalhos, "Roda de comandos", "Roda de comandos", "Menu circular que abre por uma tecla.", &["roda"]),
    o(Op::Teclas, P::Atalhos, "Teclas", "Atalhos", "Clique num campo e aperte a tecla. Esc cancela, Delete remove.", &["keys.custom"]),
    o(Op::PerfilMouse, P::Mouse, "Navegação", "Como girar e mover a vista", "Cada opção repete o jeito de um programa conhecido.", &["nav"]),
    o(Op::TabelaMouse, P::Mouse, "Navegação", "O que cada botão faz", "", &[]),
    o(Op::InverterZoom, P::Mouse, "Navegação", "Inverter o zoom", "A roda passa a aproximar no sentido contrário.", &["invert_zoom"]),
    o(Op::OrbitaLivre, P::Mouse, "Navegação", "Órbita livre", "Gira por cima e por baixo sem parar em 90°. Atalho: Alt+L.", &["orbita_limitada"]),
    o(Op::ZoomCursor, P::Mouse, "Navegação", "Zoom em direção ao cursor", "A roda aproxima o ponto sob o mouse, e não o centro da vista.", &["zoom_no_cursor"]),
    o(Op::ZoomVelocidade, P::Mouse, "Navegação", "Velocidade do zoom", "Quanto cada clique da roda aproxima ou afasta.", &["zoom_velocidade"]),
    o(Op::ZoomSuave, P::Mouse, "Navegação", "Suavizar o zoom", "Desligado, o zoom responde na hora.", &["zoom_suave"]),
    o(Op::GirarVelocidade, P::Mouse, "Navegação", "Velocidade do giro", "Quanto a vista gira para o mesmo arrasto.", &["girar_velocidade"]),
    o(Op::MoverVelocidade, P::Mouse, "Navegação", "Velocidade do movimento", "Quanto a vista anda para o mesmo arrasto.", &["mover_velocidade"]),
    o(Op::SelFaces, P::Mouse, "O que o clique seleciona", "Faces", "", &["sel_faces"]),
    o(Op::SelArestas, P::Mouse, "O que o clique seleciona", "Arestas", "", &["sel_edges"]),
    o(Op::SelVertices, P::Mouse, "O que o clique seleciona", "Vértices", "", &["sel_vertices"]),
    o(Op::RodaCampos, P::Mouse, "Campos numéricos", "Roda do mouse nos campos", "Quando a roda muda o número de um campo.", &["wheel_mode"]),
    o(Op::M3Ativo, P::Mouse, "Mouse 3D", "Usar mouse 3D", "Sem aparelho conectado, nada muda.", &["mouse3d.ativo"]),
    o(Op::M3Movimento, P::Mouse, "Mouse 3D", "Sensibilidade do movimento", "Quanto a vista anda para a mesma força.", &["mouse3d.sens_translacao"]),
    o(Op::M3Rotacao, P::Mouse, "Mouse 3D", "Sensibilidade da rotação", "Quanto a vista gira para a mesma inclinação.", &["mouse3d.sens_rotacao"]),
    o(Op::M3Zona, P::Mouse, "Mouse 3D", "Zona morta", "Folga em torno do repouso, para a vista não escorregar.", &["mouse3d.zona_morta"]),
    o(Op::M3Dominante, P::Mouse, "Mouse 3D", "Só o eixo mais forte", "Permite aproximar sem girar junto.", &["mouse3d.eixo_dominante"]),
    o(Op::M3Inverter, P::Mouse, "Mouse 3D", "Inverter movimentos", "Marque o que está ao contrário.", &["mouse3d.inverter"]),
    o(Op::M3MoverPeca, P::Mouse, "Mouse 3D", "Mover a peça na montagem", "Com uma peça escolhida, o aparelho move a peça.", &["mouse3d.mover_peca"]),
    o(Op::M3Botoes, P::Mouse, "Mouse 3D", "Botões do aparelho", "Uma ação de vista ou qualquer comando.", &["mouse3d.botoes", "mouse3d.comandos"]),
    o(Op::Estilo, P::Vista, "Estilo de exibição", "Como a peça é desenhada", "", &["display"]),
    o(Op::Analise, P::Vista, "Estilo de exibição", "Análise da superfície", "Pinta a peça para mostrar curvatura, saída ou reflexo.", &["display"]),
    o(Op::Projecao, P::Vista, "Estilo de exibição", "Projeção", "Ortogonal não tem efeito de perspectiva.", &["ortho"]),
    o(Op::ArestasSemi, P::Vista, "Estilo de exibição", "Arestas no semi-renderizado", "", &["edges_in_render"]),
    o(Op::Tangentes, P::Vista, "Estilo de exibição", "Arestas tangentes", "A linha onde um arredondado termina.", &["tangent_edges"]),
    o(Op::Linhas, P::Vista, "Estilo de exibição", "Linhas do 3D", "Espessura e estilo de cada tipo de linha, vendo na peça.", &["linhas"]),
    o(Op::ForcaSelecao, P::Vista, "Estilo de exibição", "Força do realce da seleção", "1,00 é o normal.", &["intensidade_selecao"]),
    o(Op::Degrade, P::Vista, "Fundo", "Degradê de duas cores", "", &["gradient"]),
    o(Op::CorFundo, P::Vista, "Fundo", "Cor do fundo", "", &["bg_top", "bg_bottom"]),
    o(Op::FundoMouse, P::Vista, "Fundo", "Fundo que acompanha o mouse", "Clarão suave atrás da peça. 0 desliga. Some no alto contraste, no modo leve e em peça muito pesada.", &["acabamento.fundo_mouse"]),
    o(Op::FundosProntos, P::Vista, "Fundo", "Fundos prontos", "", &["bg_top", "bg_bottom", "gradient"]),
    o(Op::Predefinicao3d, P::Vista, "Luz do 3D", "Acabamento pronto", "Ajusta de uma vez a luz, a sombra, o reflexo e as linhas.", &["acabamento.luz_forca", "graficos.efeitos.nivel", "linhas"]),
    o(Op::LuzForca, P::Vista, "Luz do 3D", "Força da luz", "Quanto a luz principal clareia a peça. 1,00 é o normal.", &["acabamento.luz_forca"]),
    o(Op::LuzGiro, P::Vista, "Luz do 3D", "Lado da luz", "Negativo vem da esquerda, positivo da direita.", &["acabamento.luz_giro"]),
    o(Op::LuzAltura, P::Vista, "Luz do 3D", "Altura da luz", "Quanto maior, mais a luz vem de cima.", &["acabamento.luz_altura"]),
    o(Op::LuzAmbiente, P::Vista, "Luz do 3D", "Luz de ambiente", "Clareia as faces que estão na sombra. 1,00 é o normal.", &["acabamento.luz_ambiente"]),
    o(Op::RefEspessura, P::Vista, "Pontos, linhas e curvas de referência", "Espessura da linha", "Em pixels da tela.", &["ref_line_width"]),
    o(Op::RefTipo, P::Vista, "Pontos, linhas e curvas de referência", "Tipo de linha", "Cada elemento também pode ter o seu, pelo botão direito.", &["ref_line_dash"]),
    o(Op::PontoSimbolo, P::Vista, "Pontos, linhas e curvas de referência", "Símbolo do ponto", "", &["point_style"]),
    o(Op::PontoTamanho, P::Vista, "Pontos, linhas e curvas de referência", "Tamanho do símbolo", "Em pixels da tela.", &["point_size"]),
    o(Op::ModoLeve, P::Qualidade, "Deixar o programa mais leve", "Modo leve", "Ajusta de uma vez o que está abaixo. Desligar devolve como estava. Medidas não mudam.", &["modo_leve"]),
    o(Op::Malha, P::Qualidade, "Curvas", "Qualidade da malha", "Mais fina deixa as curvas lisas e pesa mais. Só muda o desenho.", &["graficos.preset"]),
    o(Op::Desvio, P::Qualidade, "Curvas", "Desvio máximo", "Em milésimos do tamanho da peça. Menor é mais liso.", &["graficos.livre"]),
    o(Op::Angulo, P::Qualidade, "Curvas", "Ângulo entre triângulos", "Menor é mais liso.", &["graficos.livre"]),
    o(Op::Msaa, P::Qualidade, "Imagem", "Suavizar serrilhado", "Se a placa não aceitar o valor, usa o maior que ela aceita.", &["graficos.msaa"]),
    o(Op::Simplificar, P::Qualidade, "Imagem", "Simplificar ao girar", "Desenha mais simples durante o movimento e volta ao parar.", &["graficos.simplificar_ao_girar"]),
    o(Op::Iluminacao, P::Qualidade, "Imagem", "Iluminação realista", "Três luzes, céu e chão. Desligada usa o sombreado simples.", &["graficos.iluminacao_realista"]),
    o(Op::Efeitos, P::Qualidade, "Imagem", "Nível dos efeitos", "Quanto a vista gasta com sombra e cantos. Precisa da iluminação realista.", &["graficos.efeitos.nivel"]),
    o(Op::Sombra, P::Qualidade, "Imagem", "Sombra suave", "A luz principal projeta sombra na própria peça.", &["graficos.efeitos.sombra"]),
    o(Op::Oclusao, P::Qualidade, "Imagem", "Sombra nos cantos", "Escurece frestas onde a luz chega menos.", &["graficos.efeitos.oclusao"]),
    o(Op::Pbr, P::Qualidade, "Imagem", "Brilho do material", "Reflexo calculado pela aspereza e pelo metal do material.", &["graficos.efeitos.pbr"]),
    o(Op::Limite, P::Qualidade, "Quadros", "Limite de quadros", "Vale enquanto algo se move. Parado, não desenha nada.", &["limite_quadros"]),
    o(Op::Vsync, P::Qualidade, "Quadros", "Sincronismo vertical", "Espera a tela atualizar: sem rasgos na imagem.", &["vsync"]),
    o(Op::Contador, P::Qualidade, "Quadros", "Mostrar quadros por segundo", "Aparece na barra de baixo.", &["contador_fps"]),
    o(Op::AutoRecalculo, P::Modelagem, "Recálculo", "Recalcular automaticamente", "Desligado, o que mudou fica marcado na árvore até você apertar F5. Ctrl+F5 refaz tudo.", &["auto_update"]),
    o(Op::Historico, P::Modelagem, "Histórico", "Memória para desfazer", "Em megabytes. 0 é sem limite.", &["historico_mb"]),
    o(Op::Grade, P::Esboco, "Grade e encaixes", "Grade", "", &["grid"]),
    o(Op::PassoGrade, P::Esboco, "Grade e encaixes", "Passo da grade", "Distância entre as linhas. Exemplo: 10 mm.", &["grid_step"]),
    o(Op::Snaps, P::Esboco, "Grade e encaixes", "Encaixar em pontos", "O cursor gruda em pontas, meios e cruzamentos.", &["snaps"]),
    o(Op::SnapRestringe, P::Esboco, "Grade e encaixes", "Encaixe vira restrição", "Meio, quadrante e interseção continuam presos depois.", &["snap_restringe"]),
    o(Op::JuntarPontos, P::Esboco, "Grade e encaixes", "Juntar pontos ao soltar", "Um ponto solto sobre outro vira um só.", &["juntar_ao_soltar"]),
    o(Op::AutoRestricoes, P::Esboco, "Restrições e cotas", "Restrições automáticas", "Linhas quase retas viram horizontais ou verticais.", &["auto_constraints"]),
    o(Op::AutoCotas, P::Esboco, "Restrições e cotas", "Cotas automáticas", "O programa põe as cotas ao desenhar.", &["auto_dims"]),
    o(Op::CotaDigitar, P::Esboco, "Restrições e cotas", "Criar cota ao digitar", "O valor digitado no cursor vira cota.", &["dim_on_type"]),
    o(Op::SketchGeometria, P::Esboco, "Onde ficam os esboços", "Esboços em planos na pasta Geometria", "Numa face do corpo ele continua na linha do tempo.", &["sketch_in_geometry"]),
    o(Op::CentroFuro, P::Esboco, "Onde ficam os esboços", "Marca do centro de furo", "", &["hole_mark"]),
    o(Op::Norma, P::Cotagem, "Norma e precisão", "Norma", "Usada no esboço e no desenho técnico.", &["dim_standard"]),
    o(Op::Casas, P::Cotagem, "Norma e precisão", "Casas decimais", "", &["dim_decimals"]),
    o(Op::AlturaTexto, P::Cotagem, "Norma e precisão", "Altura do texto", "No papel, em milímetros.", &["dim_text_height"]),
    o(Op::SoDocumento, P::Perfis, "Este documento", "Valem só para este documento", "Cotagem, grade, anotações 3D e qualidade da malha vão no arquivo da peça.", &[]),
    o(Op::Perfil, P::Perfis, "Perfil de interface", "Levar para outro computador", "Tema, atalhos, barras, painéis e navegação num arquivo.", &[]),
    o(Op::Arquivo, P::Perfis, "Arquivo de configurações", "Cópia de segurança", "Cada gravação guarda a anterior. Se o arquivo estragar, o programa recupera e avisa.", &[]),
    o(Op::Camadas, P::Perfis, "Avançado", "Camadas de empresa e projeto", "De onde vem cada ajuste e o que está travado.", &[]),
    o(Op::LibreDwg, P::Integracoes, "DWG", "Programa LibreDWG (opcional)", "O Fenkra já lê e grava DWG. Este programa livre é a alternativa para o arquivo que não abrir.", &["libredwg"]),
    o(Op::AssocFkv, P::Integracoes, "Abrir com duplo clique", "Modelo para visualizar (.fkv)", "Abre no navegador, pelo Fenkra. Só para o seu usuário, sem administrador.", &[]),
    o(Op::AssocDocs, P::Integracoes, "Abrir com duplo clique", "Peças, montagens e desenhos", "Arquivos .fkp, .fka e .fkd. Só para o seu usuário, sem administrador.", &[]),
];

/// Grupos sem "Restaurar": têm restauração própria ou não têm valor padrão a repor.
const SEM_RESTAURAR: &[&str] = &["Barras e painéis", "Abas e comandos", "Roda de comandos", "Este documento", "Perfil de interface", "Arquivo de configurações", "Avançado", "DWG", "Abrir com duplo clique"];

/// Pedido que só o `App` sabe atender.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pedido {
    Desfazer,
    Personalizar,
}

/// O que os controles leem e mudam.
pub struct Alvo<'a> {
    pub s: &'a mut Settings,
    pub doc: &'a mut Document,
    pub sketching: bool,
    pub pode_desfazer: bool,
    /// busca já sem acento e em minúsculas
    pub busca: &'a str,
    pub barras: &'a mut EstadoBarras,
    pub pedidos: Vec<Pedido>,
}

/// A opção existe agora (algumas dependem de outra).
pub fn visivel(op: Op, s: &Settings) -> bool {
    match op {
        Op::Desvio | Op::Angulo => s.graficos.preset == fenkra_core::PresetMalha::Personalizada,
        Op::M3Movimento | Op::M3Rotacao | Op::M3Zona | Op::M3Dominante | Op::M3Inverter | Op::M3MoverPeca | Op::M3Botoes => s.mouse3d.ativo,
        _ => true,
    }
}

fn casa(busca: &str, textos: &[&str]) -> bool {
    let tudo = sem_acento(&textos.join(" "));
    busca.split_whitespace().all(|p| tudo.contains(p))
}

/// A opção responde à busca, pelo nome, pela explicação, pelo grupo, pela página ou pelo conteúdo.
pub fn casa_busca(i: &Info, busca: &str, s: &Settings) -> bool {
    if busca.is_empty() {
        return true;
    }
    let pagina = PAGINAS.iter().find(|p| p.0 == i.pag).map_or("", |p| p.2);
    let [nome, ajuda, grupo] = [i.nome, i.ajuda, i.grupo].map(|t| ui_a::esboco(tr(t)));
    let cabeca = [&*nome, &*ajuda, &*grupo, tr(pagina)];
    if casa(busca, &cabeca) {
        return true;
    }
    match i.op {
        Op::Teclas => KeyAction::ALL.iter().any(|a| casa_atalho(&s.keys, *a, busca)),
        Op::Barras => config_barras::nomes(s).iter().any(|n| casa(busca, &[n])),
        Op::Tema => crate::theme::all().iter().any(|d| casa(busca, &[tr(&d.name)])),
        Op::Estilo => DisplayMode::ALL.iter().filter(|m| !m.e_analise()).any(|m| casa(busca, &[m.label()])),
        Op::Analise => DisplayMode::ALL.iter().filter(|m| m.e_analise()).any(|m| casa(busca, &[m.label()])),
        _ => false,
    }
}

fn valor<'a>(v: &'a serde_json::Value, caminho: &str) -> Option<&'a serde_json::Value> {
    caminho.split('.').try_fold(v, |v, k| v.get(k))
}

fn por(v: &mut serde_json::Value, caminho: &str, novo: serde_json::Value) {
    let mut alvo = v;
    let partes: Vec<&str> = caminho.split('.').collect();
    for (n, k) in partes.iter().enumerate() {
        let Some(mapa) = alvo.as_object_mut() else { return };
        if n + 1 == partes.len() {
            mapa.insert((*k).into(), novo);
            return;
        }
        alvo = mapa.entry((*k).to_string()).or_insert_with(|| serde_json::Value::Object(Default::default()));
    }
}

/// Alguma dessas chaves difere do padrão.
pub fn mudou(s: &Settings, chaves: &[&str]) -> bool {
    if chaves.is_empty() {
        return false;
    }
    let (Ok(a), Ok(b)) = (serde_json::to_value(s), serde_json::to_value(Settings::default())) else { return false };
    chaves.iter().any(|k| valor(&a, k) != valor(&b, k))
}

/// Volta só essas chaves ao padrão do programa; o resto fica como está.
pub fn restaurar(s: &mut Settings, chaves: &[&str]) {
    let (Ok(mut a), Ok(b)) = (serde_json::to_value(&*s), serde_json::to_value(Settings::default())) else { return };
    for k in chaves {
        if let Some(v) = valor(&b, k) {
            por(&mut a, k, v.clone());
        }
    }
    if let Ok(novo) = serde_json::from_value(a) {
        *s = novo;
    }
}

/// Chaves que o "Restaurar" do grupo repõe.
pub fn chaves_do_grupo(pag: Pag, grupo: &str) -> Vec<&'static str> {
    if SEM_RESTAURAR.contains(&grupo) {
        return vec![];
    }
    OPCOES.iter().filter(|i| i.pag == pag && i.grupo == grupo).flat_map(|i| i.chaves.iter().copied()).collect()
}

/// Os grupos de uma página, filtrados pela busca. Devolve quantas opções foram desenhadas.
pub fn pagina(ui: &mut Ui, pag: Pag, a: &mut Alvo) -> usize {
    let mut n = 0;
    let mut grupos: Vec<&'static str> = vec![];
    for i in OPCOES.iter().filter(|i| i.pag == pag) {
        if !grupos.contains(&i.grupo) {
            grupos.push(i.grupo);
        }
    }
    for g in grupos {
        let itens: Vec<&Info> = OPCOES.iter().filter(|i| i.pag == pag && i.grupo == g && visivel(i.op, a.s) && casa_busca(i, a.busca, a.s)).collect();
        if itens.is_empty() {
            continue;
        }
        n += itens.len();
        let chaves = chaves_do_grupo(pag, g);
        let titulo = if a.busca.is_empty() {
            tr(g).to_string()
        } else {
            format!("{} · {}", PAGINAS.iter().find(|p| p.0 == pag).map_or("", |p| tr(p.2)), tr(g))
        };
        // grupo de uma opção só, com o mesmo nome, dispensa o título repetido
        let titulo = if itens.len() == 1 && itens[0].nome == g && a.busca.is_empty() && matches!(itens[0].op, Op::Barras | Op::Tema) { String::new() } else { titulo };
        let rest = ui_a::grupo(ui, &titulo, mudou(a.s, &chaves), tr("Restaurar"), |ui| {
            for (k, i) in itens.iter().enumerate() {
                if k > 0 {
                    ui_a::fio(ui);
                }
                ui.push_id(("op", i.nome, i.grupo), |ui| desenhar(ui, i, a));
                #[cfg(test)]
                testes::desenhada(ui.ctx(), i.op);
            }
        });
        if rest {
            restaurar(a.s, &chaves);
        }
    }
    n
}

/// Explicação longa de um campo, no balão.
fn detalhe(op: Op) -> Option<&'static str> {
    Some(match op {
        Op::AnimarInicio => crate::tela_inicial::DICA_OPCAO,
        Op::AnimarIcones => "Ao passar o mouse ou chegar pelo teclado, o desenho do comando se move uma vez.",
        Op::LuzForca => "O degradê e as cores do fundo são escolhidos à parte. Uma cena de apresentação na peça tem a luz própria dela.",
        Op::DicaSimples => "A dica mostra só o nome e a frase do comando. Desligada, parar o mouse sobre um botão mostra também a animação e o passo a passo.",
        Op::AtrasoDica => "Quanto o mouse fica parado sobre um botão antes da dica aparecer. A animação e o passo a passo vêm 0,7 s depois.",
        Op::PaletaSegura => "Troca verde e vermelho por azul e laranja em ok, aviso, erro e na prévia. Todo estado também tem símbolo.",
        Op::OrbitaLivre => "Ligada (padrão), a câmera passa do polo e gira por cima e por baixo sem limite, com a vista de cabeça para baixo. Desligada, a inclinação para em 90° como numa mesa giratória. Atalho: Alt+L. Para definir o centro da órbita: Alt+C ou duplo clique no botão do meio sobre o modelo.",
        Op::ZoomCursor => "A roda aproxima o ponto sob o cursor, também enquanto uma alça 3D é arrastada. Desligado, o zoom fecha sobre o centro da vista.",
        Op::ZoomSuave => "Ligado, cada clique da roda se espalha por alguns quadros: o movimento fica macio, com um pequeno atraso. Vale para a vista 3D e para a folha de desenho.",
        Op::M3Ativo => "Sem aparelho conectado nada muda. Funciona pelo HID do sistema, sem o driver do fabricante.",
        Op::M3Zona => "Parte do curso ignorada em torno do repouso, para a vista não escorregar sozinha.",
        Op::M3Dominante => "Só o eixo mais forte age de cada vez, para aproximar sem girar.",
        Op::M3MoverPeca => "Com uma peça escolhida na montagem, o aparelho move e gira a peça; sem peça escolhida, move a vista.",
        Op::ModoLeve => "Malha de rascunho, sem anti-serrilhamento, simplificar ao girar, iluminação simples, 2 fios no malhador e sem animações. Volume e medidas não mudam.",
        Op::Sombra => "A luz principal projeta sombra de borda suave na própria peça. Custa uma passada a mais por quadro.",
        Op::Oclusao => "Escurece cantos e frestas onde a luz do ambiente chega menos. Custa uma passada em meia resolução.",
        Op::Pbr => "Brilho e reflexo calculados pela rugosidade e pela metalicidade do material. Não custa passada a mais.",
        Op::Efeitos => "Quanto a vista gasta com sombra e oclusão. Rápido desliga as duas; Alto usa um mapa de sombra maior, borda mais suave e mais pontos de oclusão.",
        Op::Iluminacao => "Sombreado com luz de três pontos, ambiente de céu e chão e brilho suave. Desligado usa o sombreado simples.",
        Op::Limite => "Quantos quadros por segundo o Fenkra desenha, no máximo, enquanto algo se move (girar, animar, arrastar). Parado, ele não desenha nada. Um limite menor poupa a placa de vídeo e a bateria.",
        Op::Vsync => "Liga: cada quadro espera a tela atualizar, sem rasgos na imagem e com a placa descansando entre os quadros. Desliga: desenha o mais rápido que o limite deixar, o que pode rasgar a imagem e esquentar a placa. Vale na hora.",
        Op::Contador => "Mostra na barra de baixo quantos quadros por segundo o Fenkra está desenhando. Parado, mostra \"em repouso\".",
        Op::SnapRestringe => crate::sketch_snap::DICA_RESTRINGE,
        Op::JuntarPontos => crate::sketch_snap::DICA_JUNTAR,
        _ => return None,
    })
}

fn com_dica(r: egui::Response, op: Op) {
    if let Some(d) = detalhe(op) {
        r.on_hover_ui(|ui| {
            ui.set_max_width(360.);
            ui.label(&*ui_a::esboco(tr(d)));
        });
    }
}

fn chave(ui: &mut Ui, i: &Info, v: &mut bool) {
    let r = ui_a::linha(ui, tr(i.nome), tr(i.ajuda), |ui| {
        ui_a::chave(ui, v, tr(i.nome));
    });
    com_dica(r, i.op);
}

fn combo(ui: &mut Ui, id: &str, texto: impl Into<egui::WidgetText>, conteudo: impl FnOnce(&mut Ui)) {
    let largura = ui.available_width().min(COLUNA - 14.);
    egui::ComboBox::from_id_salt(id).selected_text(texto).width(largura).height(320.).truncate().show_ui(ui, conteudo);
}

fn desliza<N: egui::emath::Numeric>(ui: &mut Ui, i: &Info, v: &mut N, faixa: std::ops::RangeInclusive<N>, sufixo: &str, casas: usize) {
    let r = ui_a::linha(ui, tr(i.nome), tr(i.ajuda), |ui| {
        ui_a::deslizante(ui, v, faixa, sufixo, casas);
    });
    com_dica(r, i.op);
}

fn desenhar(ui: &mut Ui, i: &Info, a: &mut Alvo) {
    let nome = tr(i.nome);
    let ajuda = tr(i.ajuda);
    let msg = egui::Id::unique(("config_msg", i.nome));
    let s = &mut *a.s;
    match i.op {
        Op::Tema => temas(ui, s, ajuda),
        Op::Idioma => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                ui_a::segmentado(ui, &mut s.english, &[(false, "Português"), (true, "English")], 200.);
            });
        }
        Op::Escala => desliza(ui, i, &mut s.ui_scale, 0.75..=1.75, " ×", 2),
        Op::EscalaFonte => desliza(ui, i, &mut s.acessibilidade.escala_fonte, 0.8..=1.6, " ×", 2),
        Op::TamanhoIcones => desliza(ui, i, &mut s.icon_size, 20.0..=48.0, "", 0),
        Op::NomesIcones => chave(ui, i, &mut s.show_labels),
        Op::AnimarInicio => {
            let desligada = s.animar_inicio && !crate::tela_inicial::animacao_ligada(crate::tela_inicial::contexto_de(s));
            let ajuda = if desligada { tr("Desligada agora: modo leve, adaptador por software ou reduzir movimento.") } else { ajuda };
            let r = ui_a::linha(ui, nome, ajuda, |ui| {
                ui_a::chave(ui, &mut s.animar_inicio, nome);
            });
            com_dica(r, i.op);
        }
        Op::AnimarIcones => chave(ui, i, &mut s.animar_icones),
        Op::IconesSistema => {
            let pode = s.animar_icones;
            ui_a::linha(ui, nome, ajuda, |ui| {
                ui.add_enabled_ui(pode, |ui| ui_a::chave(ui, &mut s.icones_seguem_sistema, nome));
            });
        }
        Op::Dicas => chave(ui, i, &mut s.acabamento.dicas),
        Op::DicaAtalho => chave(ui, i, &mut s.acabamento.atalhos),
        Op::ProximoPasso => chave(ui, i, &mut s.acabamento.proximo),
        Op::AjudarCorrigir => chave(ui, i, &mut s.ajudar_corrigir),
        Op::RealceMouse => chave(ui, i, &mut s.acabamento.realce),
        Op::BrilhoMouse => desliza(ui, i, &mut s.acabamento.brilho, 0.0..=1.0, "", 2),
        Op::Predefinicao3d => ui_a::bloco(ui, nome, ajuda, |ui| {
            use crate::predefinicao3d::Predefinicao3d as Pre;
            ui.horizontal_wrapped(|ui| {
                for p in Pre::TODAS {
                    if ui.selectable_label(Pre::de(s) == Some(p), tr(p.nome())).clicked() {
                        crate::predefinicao3d::lembrar(s);
                        p.aplicar(s);
                    }
                }
                if ui.button(tr("Automático")).on_hover_text(tr("Escolhe pelo tipo da placa de vídeo: dedicada, integrada ou por software.")).clicked() {
                    crate::predefinicao3d::lembrar(s);
                    Pre::pela_placa(s, crate::perfil::placa());
                }
                if let Some(antes) = crate::predefinicao3d::comparando(s) {
                    if ui.selectable_label(antes, tr(if antes { "Ver depois" } else { "Ver antes" })).on_hover_text(tr("Troca entre o 3D de antes da última escolha e o de agora, para comparar.")).clicked() {
                        crate::predefinicao3d::trocar(s);
                    }
                }
            });
        }),
        Op::LuzForca => desliza(ui, i, &mut s.acabamento.luz_forca, 0.0..=2.0, "", 2),
        Op::LuzGiro => desliza(ui, i, &mut s.acabamento.luz_giro, -180.0..=180.0, "°", 0),
        Op::LuzAltura => desliza(ui, i, &mut s.acabamento.luz_altura, -30.0..=85.0, "°", 0),
        Op::LuzAmbiente => desliza(ui, i, &mut s.acabamento.luz_ambiente, 0.2..=2.0, "", 2),
        Op::DicaSimples => chave(ui, i, &mut s.dica_simples),
        Op::AtrasoDica => desliza(ui, i, &mut s.atraso_dica_ms, 100..=3000, " ms", 0),
        Op::PaletaSegura => chave(ui, i, &mut s.acessibilidade.paleta_segura),
        Op::ReduzirMovimento => chave(ui, i, &mut s.acessibilidade.reduzir_movimento),
        Op::Teclado => ui_a::bloco(ui, nome, ajuda, |ui| {
            for (k, d) in crate::teclado::RESUMO {
                let mut letras = tr(d).chars();
                let frase: String = letras.next().map(|c| c.to_uppercase().chain(letras).collect()).unwrap_or_default();
                ui_a::linha(ui, &frase, "", |ui| {
                    ui_a::atalho(ui, Some(k), None, false);
                });
            }
        }),
        Op::Barras => {
            let (sk, desf) = (a.sketching, a.pode_desfazer);
            if config_barras::editor(ui, ajuda, a.s, sk, desf, a.barras, a.busca) {
                a.pedidos.push(Pedido::Desfazer);
            }
        }
        Op::Personalizar => {
            let mut abrir = false;
            ui_a::linha(ui, nome, ajuda, |ui| {
                abrir = ui_a::botao(ui, tr("Personalizar…"), true).clicked();
            });
            if abrir {
                a.pedidos.push(Pedido::Personalizar);
            }
        }
        Op::ArvoreSecoes => ui_a::bloco(ui, nome, ajuda, |ui| {
            for (k, n) in crate::app::TREE_SECTIONS {
                let mut ligada = !s.tree_hidden.iter().any(|x| x == k);
                let antes = ligada;
                // o nome da seção na árvore traz um sinal na frente; aqui vai só o nome
                let rotulo = tr(n).trim_start_matches(|c: char| !c.is_alphanumeric());
                ui_a::linha(ui, rotulo, "", |ui| {
                    ui_a::chave(ui, &mut ligada, rotulo);
                });
                if ligada != antes {
                    if ligada {
                        s.tree_hidden.retain(|x| x != k);
                    } else {
                        s.tree_hidden.push(k.to_string());
                    }
                }
            }
        }),
        Op::Predefinicao => {
            let atual = s.keys.preset;
            ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "preset", atual.label(), |ui| {
                    for p in Preset::ALL {
                        if ui.selectable_label(atual == p, p.label()).clicked() {
                            s.keys.preset = p;
                            s.keys.custom.clear();
                            s.nav = p.nav();
                        }
                    }
                });
            });
        }
        Op::Roda => {
            let mut abrir = false;
            ui_a::linha(ui, nome, ajuda, |ui| {
                abrir = ui_a::botao(ui, tr("Editar a roda…"), false).clicked();
            });
            if abrir {
                crate::roda::ui::pedir_abrir(ui.ctx());
            }
        }
        Op::Teclas => teclas(ui, s, ajuda, a.busca),
        Op::PerfilMouse => {
            let atual = s.nav;
            ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "nav", atual.label(), |ui| {
                    for n in crate::settings::NavStyle::ALL {
                        ui.selectable_value(&mut s.nav, n, n.label()).on_hover_text(n.help());
                    }
                });
            });
            ui_a::nota(ui, s.nav.help());
            ui.add_space(6.);
        }
        Op::TabelaMouse => ui_a::bloco(ui, nome, ajuda, |ui| crate::nav_perfil::tabela_ui(ui, s.nav, s.invert_zoom)),
        Op::InverterZoom => chave(ui, i, &mut s.invert_zoom),
        Op::OrbitaLivre => {
            let mut livre = !s.orbita_limitada;
            chave(ui, i, &mut livre);
            s.orbita_limitada = !livre;
        }
        Op::ZoomCursor => chave(ui, i, &mut s.zoom_no_cursor),
        Op::ZoomVelocidade => desliza(ui, i, &mut s.zoom_velocidade, crate::zoom_roda::FAIXA, " ×", 2),
        Op::ZoomSuave => chave(ui, i, &mut s.zoom_suave),
        Op::GirarVelocidade => desliza(ui, i, &mut s.girar_velocidade, crate::zoom_roda::FAIXA, " ×", 2),
        Op::MoverVelocidade => desliza(ui, i, &mut s.mover_velocidade, crate::zoom_roda::FAIXA, " ×", 2),
        Op::SelFaces => chave(ui, i, &mut s.sel_faces),
        Op::SelArestas => chave(ui, i, &mut s.sel_edges),
        Op::SelVertices => chave(ui, i, &mut s.sel_vertices),
        Op::RodaCampos => ui_a::bloco(ui, nome, ajuda, |ui| {
            let largura = ui.available_width().min(420.);
            ui_a::segmentado(ui, &mut s.wheel_mode, &[(0, tr("Depois de clicar")), (1, tr("Com Ctrl")), (2, tr("Sempre"))], largura);
            let modo = crate::ui_ext::ModoRoda::de_u8(s.wheel_mode);
            ui_a::nota(ui, &format!("{}. {}", tr(modo.nome()), tr(modo.explicacao())));
            crate::ui_ext::definir_modo_roda(modo);
            let guarda = egui::Id::unique("teste_roda_campo");
            let mut x: f64 = ui.ctx().data(|d| d.get_temp(guarda)).unwrap_or(10.);
            ui.horizontal(|ui| {
                ui.label(tr("Campo de teste:"));
                ui.add(crate::ui_ext::dv(&mut x).speed(1.).range(0.0..=1000.0).suffix(" mm"));
            });
            ui.ctx().data_mut(|d| d.insert_temp(guarda, x));
        }),
        Op::M3Ativo => chave(ui, i, &mut s.mouse3d.ativo),
        Op::M3Movimento => desliza(ui, i, &mut s.mouse3d.sens_translacao, 0.1..=4.0, " ×", 2),
        Op::M3Rotacao => desliza(ui, i, &mut s.mouse3d.sens_rotacao, 0.1..=4.0, " ×", 2),
        Op::M3Zona => desliza(ui, i, &mut s.mouse3d.zona_morta, 0.0..=0.5, "", 2),
        Op::M3Dominante => chave(ui, i, &mut s.mouse3d.eixo_dominante),
        Op::M3Inverter => ui_a::bloco(ui, nome, ajuda, |ui| {
            for (k, n) in crate::mouse3d::NOMES_EIXOS.iter().enumerate() {
                let rotulo = format!("{} {}", tr("inverter"), tr(n));
                ui_a::linha(ui, &rotulo, "", |ui| {
                    ui_a::chave(ui, &mut s.mouse3d.inverter[k], &rotulo);
                });
            }
        }),
        Op::M3MoverPeca => chave(ui, i, &mut s.mouse3d.mover_peca),
        Op::M3Botoes => botoes_3d(ui, s, nome, ajuda),
        Op::Estilo | Op::Analise => {
            let modos: Vec<DisplayMode> = DisplayMode::ALL.into_iter().filter(|m| m.e_analise() == (i.op == Op::Analise)).collect();
            let por_linha = if i.op == Op::Estilo { 3 } else { 5 };
            ui_a::bloco(ui, nome, ajuda, |ui| ui_a::estilos(ui, &mut s.display, &modos, por_linha));
        }
        Op::Projecao => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                ui_a::segmentado(ui, &mut s.ortho, &[(false, tr("Perspectiva")), (true, tr("Ortogonal"))], 220.);
            });
        }
        Op::ArestasSemi => chave(ui, i, &mut s.edges_in_render),
        Op::Tangentes => chave(ui, i, &mut s.tangent_edges),
        Op::Linhas => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                crate::linhas_ui::atalho(ui);
            });
        }
        Op::ForcaSelecao => desliza(ui, i, &mut s.intensidade_selecao, 0.5..=2.0, " ×", 2),
        Op::Degrade => chave(ui, i, &mut s.gradient),
        Op::CorFundo => {
            if s.gradient {
                ui_a::linha(ui, tr("Cor de cima"), "", |ui| ui_a::cor_ui(ui, &mut s.bg_top));
                ui_a::linha(ui, tr("Cor de baixo"), "", |ui| ui_a::cor_ui(ui, &mut s.bg_bottom));
            } else {
                ui_a::linha(ui, nome, ajuda, |ui| ui_a::cor_ui(ui, &mut s.bg_bottom));
            }
            let def = crate::theme::current().unwrap_or_else(crate::theme::default_def);
            let meio = if s.gradient { crate::estilo::mistura(s.bg_bottom, s.bg_top, 0.5) } else { s.bg_bottom };
            if crate::fundo_mouse::fundo_esconde_a_peca(&def, meio) {
                ui.label(egui::RichText::new(tr("A peça quase some neste fundo: escolha um tom mais claro ou mais escuro.")).small().color(crate::theme::st_warn()));
            }
        }
        Op::FundoMouse => desliza(ui, i, &mut s.acabamento.fundo_mouse, 0.0..=1.0, "", 2),
        Op::FundosProntos => ui_a::bloco(ui, nome, ajuda, |ui| {
            let c = ui_a::cores(ui);
            ui.horizontal_wrapped(|ui| {
                for (n, t, b) in BACKGROUNDS {
                    let (r, resp) = ui.allocate_exact_size(vec2(92., 54.), egui::Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(n)));
                    let amostra = egui::Rect::from_min_size(r.min, vec2(r.width(), 34.));
                    let mut m = egui::Mesh::default();
                    for (p, cor) in [(amostra.left_top(), t), (amostra.right_top(), t), (amostra.right_bottom(), b), (amostra.left_bottom(), b)] {
                        m.colored_vertex(p, crate::theme::cor_de(cor));
                    }
                    m.add_triangle(0, 1, 2);
                    m.add_triangle(0, 2, 3);
                    ui.painter().add(egui::Shape::mesh(m));
                    let marcado = s.bg_top == t && s.bg_bottom == b;
                    ui.painter().rect_stroke(amostra, 0., if marcado || resp.hovered() { egui::Stroke::new(2., c.destaque) } else { c.traco() }, egui::StrokeKind::Outside);
                    ui.painter().text(egui::pos2(r.center().x, r.bottom() - 8.), egui::Align2::CENTER_CENTER, tr(n), egui::FontId::proportional(11.), c.texto);
                    crate::teclado::anel_de_foco(ui, &resp, r);
                    if resp.clicked() {
                        s.bg_top = t;
                        s.bg_bottom = b;
                        s.gradient = t != b;
                    }
                }
            });
        }),
        Op::RefEspessura => desliza(ui, i, &mut s.ref_line_width, 0.5..=8.0, " px", 1),
        Op::RefTipo => {
            let nomes = [tr("Contínua"), tr("Tracejada"), tr("Traço-ponto"), tr("Pontilhada")];
            ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "ref_tipo", nomes[(s.ref_line_dash as usize).min(3)], |ui| {
                    for (k, n) in nomes.iter().enumerate() {
                        ui.selectable_value(&mut s.ref_line_dash, k as u8, *n);
                    }
                });
            });
        }
        Op::PontoSimbolo => {
            let nomes = [tr("Cruz 3D"), tr("Asterisco"), tr("Xis"), tr("Círculo"), tr("Quadrado"), tr("Ponto")];
            ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "ponto", nomes[(s.point_style as usize).min(5)], |ui| {
                    for (k, n) in nomes.iter().enumerate() {
                        ui.selectable_value(&mut s.point_style, k as u8, *n);
                    }
                });
            });
        }
        Op::PontoTamanho => desliza(ui, i, &mut s.point_size, 3.0..=24.0, " px", 0),
        Op::ModoLeve => {
            let mut leve = s.modo_leve;
            chave(ui, i, &mut leve);
            if leve != s.modo_leve {
                s.definir_modo_leve(leve);
            }
        }
        Op::Malha => {
            use fenkra_core::PresetMalha as Q;
            let nome_q = |p: Q| match p {
                Q::Rascunho => tr("Rascunho"),
                Q::Normal => tr("Normal"),
                Q::Alta => tr("Alta"),
                Q::Personalizada => tr("Personalizada"),
            };
            let mut p = s.graficos.preset;
            ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "preset_malha", nome_q(p), |ui| {
                    for o in Q::TODOS {
                        ui.selectable_value(&mut p, o, nome_q(o));
                    }
                });
            });
            if p != s.graficos.preset {
                s.graficos.escolher(p);
            }
            let q = s.graficos.qualidade();
            ui_a::nota(ui, &format!("{}: {:.2} ‰ · {:.0}°", tr("Em uso"), q.desvio_rel * 1000., q.angulo_graus));
        }
        Op::Desvio => {
            use fenkra_core::QualidadeMalha as Q;
            let mut v = (s.graficos.livre.desvio_rel * 1000.) as f32;
            let antes = v;
            desliza(ui, i, &mut v, (Q::REL_MIN * 1000.) as f32..=(Q::REL_MAX * 1000.) as f32, " ‰", 2);
            if v != antes {
                s.graficos.livre.desvio_rel = v as f64 / 1000.;
                s.graficos.livre = s.graficos.livre.saneada();
            }
        }
        Op::Angulo => {
            use fenkra_core::QualidadeMalha as Q;
            let mut v = s.graficos.livre.angulo_graus as f32;
            let antes = v;
            desliza(ui, i, &mut v, Q::ANG_MIN as f32..=Q::ANG_MAX as f32, "°", 0);
            if v != antes {
                s.graficos.livre.angulo_graus = v as f64;
                s.graficos.livre = s.graficos.livre.saneada();
            }
        }
        Op::Msaa => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                let op: Vec<_> = crate::render::Msaa::ALL.iter().map(|m| (*m, m.label())).collect();
                ui_a::segmentado(ui, &mut s.graficos.msaa, &op, COLUNA);
            });
        }
        Op::Simplificar => chave(ui, i, &mut s.graficos.simplificar_ao_girar),
        Op::Iluminacao => chave(ui, i, &mut s.graficos.iluminacao_realista),
        Op::Efeitos | Op::Sombra | Op::Oclusao | Op::Pbr => {
            let realista = s.graficos.iluminacao_realista;
            let e = &mut s.graficos.efeitos;
            let antes = *e;
            let r = ui_a::linha(ui, nome, ajuda, |ui| {
                ui.add_enabled_ui(realista, |ui| match i.op {
                    Op::Efeitos => {
                        let op: Vec<_> = crate::render_efeitos::Nivel::TODOS.iter().map(|n| (*n, n.label())).collect();
                        ui_a::segmentado(ui, &mut e.nivel, &op, COLUNA);
                    }
                    Op::Sombra => {
                        ui_a::chave(ui, &mut e.sombra, nome);
                    }
                    Op::Oclusao => {
                        ui_a::chave(ui, &mut e.oclusao, nome);
                    }
                    _ => {
                        ui_a::chave(ui, &mut e.pbr, nome);
                    }
                });
            });
            com_dica(r, i.op);
            if *e != antes {
                e.escolhidos = true;
            }
        }
        Op::Limite => {
            let r = ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "limite_quadros", s.limite_quadros.label(), |ui| {
                    for l in crate::desempenho::Limite::ALL {
                        ui.selectable_value(&mut s.limite_quadros, l, l.label());
                    }
                });
            });
            com_dica(r, i.op);
        }
        Op::Vsync => chave(ui, i, &mut s.vsync),
        Op::Contador => chave(ui, i, &mut s.contador_fps),
        Op::AutoRecalculo => chave(ui, i, &mut s.auto_update),
        Op::Historico => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                ui.spacing_mut().interact_size.x = 90.;
                ui.add(crate::ui_ext::dv(&mut s.historico_mb).range(0..=4096).suffix(" MB"));
            });
        }
        Op::Grade => chave(ui, i, &mut s.grid),
        Op::PassoGrade => desliza(ui, i, &mut s.grid_step, 1.0..=50.0, " mm", 1),
        Op::Snaps => chave(ui, i, &mut s.snaps),
        Op::SnapRestringe => chave(ui, i, &mut s.snap_restringe),
        Op::JuntarPontos => chave(ui, i, &mut s.juntar_ao_soltar),
        Op::AutoRestricoes => chave(ui, i, &mut s.auto_constraints),
        Op::AutoCotas => chave(ui, i, &mut s.auto_dims),
        Op::CotaDigitar => chave(ui, i, &mut s.dim_on_type),
        Op::SketchGeometria => chave(ui, i, &mut s.sketch_in_geometry),
        Op::CentroFuro => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                ui_a::segmentado(ui, &mut s.hole_mark, &[(0, tr("Asterisco")), (1, tr("Cruz")), (2, tr("Alvo"))], COLUNA);
            });
        }
        Op::Norma => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                combo(ui, "norma", s.dim_standard.clone(), |ui| {
                    for n in ["ABNT NBR 10126", "ISO 129-1", "ASME Y14.5"] {
                        ui.selectable_value(&mut s.dim_standard, n.to_string(), n);
                    }
                });
            });
        }
        Op::Casas => {
            ui_a::linha(ui, nome, ajuda, |ui| {
                ui_a::segmentado(ui, &mut s.dim_decimals, &[(0, "0"), (1, "1"), (2, "2"), (3, "3"), (4, "4")], 200.);
            });
        }
        Op::AlturaTexto => desliza(ui, i, &mut s.dim_text_height, 1.8..=7.0, " mm", 1),
        Op::SoDocumento => {
            let mut so = crate::config_camadas::documento_sobrepoe();
            let antes = so;
            chave(ui, i, &mut so);
            if so != antes {
                crate::config_camadas::somente_documento(so, a.s, a.doc);
            }
        }
        Op::Perfil => crate::config_ui::perfil(ui, s, nome, ajuda),
        Op::Arquivo => ui_a::bloco(ui, nome, ajuda, |_| {}),
        Op::Camadas => crate::config_ui::camadas(ui, nome, ajuda, !a.busca.is_empty()),
        Op::LibreDwg => crate::config_externos::libredwg(ui, s, nome, ajuda),
        Op::AssocFkv | Op::AssocDocs => crate::config_ui::associacao(ui, i.op == Op::AssocFkv, nome, ajuda, msg),
    }
}

/// Nome legível de uma chave de `Settings` (para as travas), sem nome interno.
pub fn nome_da_opcao(chave: &str) -> &'static str {
    if chave == "qualidade_malha" {
        return tr("Qualidade da malha");
    }
    if chave == "pmi_style" {
        return tr("Estilo das anotações 3D");
    }
    OPCOES.iter().find(|i| i.chaves.iter().any(|k| k.split('.').next() == Some(chave))).map_or_else(|| tr("Outro ajuste"), |i| tr(i.nome))
}

fn temas(ui: &mut Ui, s: &mut Settings, ajuda: &str) {
    ui_a::bloco(ui, tr("Tema"), ajuda, |ui| {
        let largura = ((ui.available_width() - 24.) / 4.).floor().clamp(108., 170.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            ui.set_max_width(4. * (largura + 8.) - 8. + 0.5);
            for def in crate::theme::all() {
                let t = &s.tema_sistema;
                let marcado = if t.ligado { def.name == if def.dark { &*t.escuro } else { &*t.claro } } else { s.theme_name == def.name };
                if crate::theme::swatch_tam(ui, &def, marcado, vec2(largura, 86.)).clicked() {
                    // seguindo o sistema, o clique escolhe o tema daquele modo; quem aplica é `seguir`
                    if s.tema_sistema.ligado {
                        s.tema_sistema.escolher(&def);
                    } else {
                        crate::tema_sistema::por(s, &def);
                    }
                }
            }
        });
        ui.add_space(4.);
        let rotulo = tr("Seguir o claro ou escuro do sistema");
        ui.horizontal(|ui| {
            let mudou = ui_a::chave(ui, &mut s.tema_sistema.ligado, rotulo).changed();
            ui.label(rotulo).on_hover_text(tr("O tema troca junto com o sistema. Clique numa miniatura clara e numa escura para escolher os dois."));
            if mudou && s.tema_sistema.ligado {
                // o tema em uso continua valendo para o modo dele
                if let Some(def) = crate::theme::find(&s.theme_name) {
                    s.tema_sistema.escolher(&def);
                }
            }
        });
        if s.tema_sistema.ligado {
            let t = &s.tema_sistema;
            ui_a::nota(ui, &format!("{}: {}   {}: {}", tr("No claro"), tr(&t.claro), tr("No escuro"), tr(&t.escuro)));
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            if ui_a::botao(ui, tr("Criar tema a partir deste"), false).on_hover_text(tr("grava um .json editável na pasta de temas (extensão)")).clicked() {
                if let Some(def) = crate::theme::find(&s.theme_name) {
                    if let Ok(p) = crate::theme::export_template(&def) {
                        if let Some(d) = p.parent() {
                            let _ = std::process::Command::new("explorer").arg(d).spawn();
                        }
                    }
                }
            }
            if ui_a::botao(ui, tr("Pasta de temas"), false).clicked() {
                if let Some(d) = crate::theme::user_dir() {
                    let _ = std::fs::create_dir_all(&d);
                    let _ = std::process::Command::new("explorer").arg(d).spawn();
                }
            }
            if ui_a::botao(ui, tr("Recarregar temas"), false).on_hover_text(tr("relê os temas da pasta (extensões instaladas)")).clicked() {
                crate::theme::reload_user();
            }
        });
    });
}

/// Quais atalhos a lista mostra.
#[derive(Clone, Copy, Default, PartialEq)]
enum Situacao {
    #[default]
    Todos,
    Conflito,
    Sem,
}

const CATEGORIAS: [&str; 4] = ["Vista", "Edição", "Modelagem", "Sketch"];

fn casa_atalho(keys: &Keymap, a: KeyAction, busca: &str) -> bool {
    let tecla = keys.binding(a).map(|b| b.text()).unwrap_or_default();
    casa(busca, &[&ui_a::esboco(a.label()), &tecla])
}

/// Ações que passam pela busca (nome ou tecla), pela categoria (0 = todas) e pela situação.
fn atalhos_filtrados(keys: &Keymap, busca: &str, categoria: usize, situacao: Situacao) -> Vec<KeyAction> {
    KeyAction::ALL
        .into_iter()
        .filter(|a| categoria == 0 || CATEGORIAS.get(categoria - 1) == Some(&a.group()))
        .filter(|a| match situacao {
            Situacao::Todos => true,
            Situacao::Conflito => !keys.conflicts(*a).is_empty(),
            Situacao::Sem => keys.binding(*a).is_none(),
        })
        .filter(|a| busca.is_empty() || casa_atalho(keys, *a, busca))
        .collect()
}

fn teclas(ui: &mut Ui, s: &mut Settings, ajuda: &str, busca: &str) {
    let guarda = egui::Id::unique("captura_atalho");
    let gravando: Option<KeyAction> = ui.ctx().data(|d| d.get_temp(guarda));
    let id_filtro = egui::Id::unique("config_filtro_atalhos");
    let (mut texto, mut categoria, mut situacao): (String, usize, Situacao) = ui.ctx().data(|d| d.get_temp(id_filtro)).unwrap_or_default();
    // se a busca da janela só achou pelo título, a lista inteira aparece
    let geral = if KeyAction::ALL.iter().any(|a| casa_atalho(&s.keys, *a, busca)) { busca } else { "" };
    ui_a::bloco(ui, "", "", |ui| {
        ui_a::nota(ui, ajuda);
        let c = ui_a::cores(ui);
        let largura = ui.available_width().min(520.);
        ui_a::busca(ui, egui::Id::unique("config_busca_atalho"), &mut texto, tr("Buscar comando ou tecla…"), largura);
        ui_a::segmentado(ui, &mut categoria, &[(0, tr("Todos")), (1, tr("Vista")), (2, tr("Edição")), (3, tr("Modelagem")), (4, tr("Sketch"))], largura);
        ui_a::segmentado(ui, &mut situacao, &[(Situacao::Todos, tr("Qualquer um")), (Situacao::Conflito, tr("Em conflito")), (Situacao::Sem, tr("Sem atalho"))], largura);
        let local = sem_acento(texto.trim());
        let lista: Vec<KeyAction> = atalhos_filtrados(&s.keys, &local, categoria, situacao).into_iter().filter(|a| geral.is_empty() || casa_atalho(&s.keys, *a, geral)).collect();
        if lista.is_empty() {
            ui_a::nota(ui, tr("Nenhum atalho com esse filtro."));
        }
        let mut grupo = "";
        for a in lista {
            if a.group() != grupo {
                grupo = a.group();
                ui.add_space(4.);
                ui.label(RichText::new(&*ui_a::esboco(tr(grupo))).strong().color(c.destaque));
            }
            let conflito = s.keys.conflicts(a).first().map(|x| format!("⚠ {} {}", tr("igual a"), ui_a::esboco(x.label())));
            let tecla = s.keys.binding(a).map(|b| b.text());
            // linha baixa, de 36: a lista é longa
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), egui::Sense::hover());
            let campo = egui::Rect::from_min_size(egui::pos2(r.right() - 160., r.top() + 4.), vec2(160., 28.));
            let espaco = r.width() - 176.;
            let mut job = egui::text::LayoutJob::simple_singleline(ui_a::esboco(a.label()).into_owned(), egui::FontId::proportional(13.5), c.texto);
            job.wrap = egui::text::TextWrapping::truncate_at_width(espaco);
            let nome = ui.painter().layout_job(job);
            let largura_nome = nome.size().x;
            let y = r.center().y - nome.size().y / 2.;
            ui.painter().galley(egui::pos2(r.left(), y), nome, c.texto);
            if let Some(t) = &conflito {
                let mut job = egui::text::LayoutJob::simple_singleline(t.clone(), egui::FontId::proportional(12.), crate::theme::readable(crate::theme::st_warn(), ui.visuals()));
                job.wrap = egui::text::TextWrapping::truncate_at_width((espaco - largura_nome - 12.).max(0.));
                let g = ui.painter().layout_job(job);
                ui.painter().galley(egui::pos2(r.left() + largura_nome + 12., r.center().y - g.size().y / 2.), g, c.texto);
            }
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1., c.borda.gamma_multiply(0.4)));
            let mut filho = ui.new_child(egui::UiBuilder::new().id_salt(("atalho", a.label())).max_rect(campo));
            if ui_a::atalho(&mut filho, tecla.as_deref(), (gravando == Some(a)).then(|| tr("pressione…")), conflito.is_some()).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(guarda, a));
            }
        }
        ui.add_space(6.);
        if ui.add_enabled_ui(!s.keys.custom.is_empty(), |ui| ui_a::botao(ui, tr("Restaurar atalhos da predefinição"), false)).inner.clicked() {
            s.keys.custom.clear();
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(id_filtro, (texto, categoria, situacao)));
    if let Some(a) = gravando {
        let tecla = ui.ctx().input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, m)) = tecla {
            match key {
                egui::Key::Escape => {}
                egui::Key::Delete | egui::Key::Backspace if !m.any() => s.keys.set(a, None),
                _ => s.keys.set(a, Some(Binding { key: key.name().to_string(), ctrl: m.command, shift: m.shift, alt: m.alt })),
            }
            ui.ctx().data_mut(|d| d.remove::<KeyAction>(guarda));
        }
    }
}

fn botoes_3d(ui: &mut Ui, s: &mut Settings, nome: &str, ajuda: &str) {
    use crate::mouse3d::Acao;
    let todos = crate::ajuda_cmd::comandos();
    let c = &mut s.mouse3d;
    ui_a::bloco(ui, nome, ajuda, |ui| {
        for n in 0..c.botoes.len().max(2) {
            let atual = c.botoes.get(n).copied().unwrap_or(Acao::Nenhuma);
            let cmd = c.comandos.get(n).and_then(|k| todos.iter().find(|i| i.icon == *k));
            let rotulo = match cmd {
                Some(i) => format!("{}: {}", tr("comando"), tr(i.name)),
                None => tr(atual.nome()).to_string(),
            };
            let tem_cmd = cmd.is_some();
            // só grava quando a pessoa escolhe: abrir a página não muda as preferências
            let (mut acao, mut comando) = (None, None);
            ui_a::linha(ui, &format!("{} {}", tr("Botão"), n + 1), "", |ui| {
                combo(ui, &format!("botao_3d_{n}"), rotulo, |ui| {
                    for x in Acao::TODAS {
                        if ui.selectable_label(!tem_cmd && atual == x, tr(x.nome())).clicked() {
                            acao = Some(x);
                        }
                    }
                    ui.separator();
                    ui.label(RichText::new(tr("Comandos")).weak());
                    for i in &todos {
                        if ui.selectable_label(c.comandos.get(n).is_some_and(|k| k == i.icon), tr(i.name)).on_hover_text(tr(i.brief)).clicked() {
                            comando = Some(i.icon.to_string());
                        }
                    }
                });
            });
            if acao.is_some() || comando.is_some() {
                if c.botoes.len() <= n {
                    c.botoes.resize(n + 1, Acao::Nenhuma);
                }
                if c.comandos.len() <= n {
                    c.comandos.resize(n + 1, String::new());
                }
            }
            if let Some(x) = acao {
                c.botoes[n] = x;
                c.comandos[n].clear();
            }
            if let Some(k) = comando {
                c.comandos[n] = k;
            }
        }
    });
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    pub(crate) fn desenhada(ctx: &egui::Context, op: Op) {
        ctx.data_mut(|d| {
            let id = egui::Id::unique("ops_desenhadas");
            let mut v: Vec<String> = d.get_temp(id).unwrap_or_default();
            v.push(format!("{op:?}"));
            d.insert_temp(id, v);
        });
    }

    /// Desenha todas as páginas sem janela e devolve as opções que apareceram.
    fn desenhar_tudo(s: &mut Settings, busca: &str) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut doc = Document::new("t");
        let mut barras = EstadoBarras::default();
        let mut entrada = egui::RawInput::default();
        entrada.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1000., 20000.)));
        let mut saida = ctx.run_ui(entrada, |ui| {
            // o egui pode repetir a passada no primeiro quadro: conta só a última
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("ops_desenhadas"), Vec::<String>::new()));
            ui.set_width(720.);
            for (p, ..) in PAGINAS {
                let mut a = Alvo { s: &mut *s, doc: &mut doc, sketching: false, pode_desfazer: false, busca, barras: &mut barras, pedidos: vec![] };
                pagina(ui, p, &mut a);
            }
        });
        saida.textures_delta.clear();
        ctx.data(|d| d.get_temp(egui::Id::unique("ops_desenhadas"))).unwrap_or_default()
    }

    fn todas_visiveis() -> Settings {
        let mut s = Settings::default();
        s.mouse3d.ativo = true;
        s.graficos.preset = fenkra_core::PresetMalha::Personalizada;
        s
    }

    /// Cada opção da lista é desenhada em alguma página.
    #[test]
    fn toda_opcao_aparece_numa_pagina() {
        let vistas = desenhar_tudo(&mut todas_visiveis(), "");
        for i in OPCOES {
            assert!(vistas.contains(&format!("{:?}", i.op)), "{:?} não apareceu", i.op);
        }
        assert_eq!(vistas.len(), OPCOES.len(), "nenhuma repetida");
    }

    /// As opções que dependem de outra somem quando a outra está desligada.
    #[test]
    fn dependentes_so_aparecem_quando_valem() {
        let mut s = Settings::default();
        s.mouse3d.ativo = false;
        let vistas = desenhar_tudo(&mut s, "");
        assert!(!vistas.contains(&"Desvio".to_string()) && !vistas.contains(&"M3Zona".to_string()));
        assert!(vistas.contains(&"Malha".to_string()) && vistas.contains(&"M3Ativo".to_string()));
    }

    /// Chaves de `Settings` sem controle nestas janelas: estado de sessão, de outro painel ou de
    /// outra janela. Chave nova precisa entrar na lista de opções ou aqui.
    const FORA: &[&str] = &[
        "cliente", "arvore_solta", "arvore_minimizada", "arvore_fechada", "coluna_largura", "arvore_desloc", "arvore_largura", "layout_versao", "layout_anterior", "impressao", "fatiador", "calculix",
        "opcoes_importar", "opcoes_exportar", "curv_tipo", "curv_raio", "incl_eixo", "incl_inverte", "incl_dir", "mostrar_deformacao", "incl_min", "analise_sup", "filter", "docks", "families",
        "recent", "recent_files", "show_start", "perfis", "perfil_atual", "aba_propria", "user_profiles", "bench", "editor_left", "box_mode", "regras_cor", "user_colors", "pmi_style",
        "flanged_holes", "macro_src", "leve_anterior",
        // ligada e desligada pelo modo leve; nunca teve controle próprio
        "animacoes", "sugestao_leve_vista", "curso", "barra_fixos", "janela_config",
        // escolhido no painel Render
        "blender",
        // caixa no painel do comando aberto
        "previa_automatica",
    ];

    #[test]
    fn toda_chave_das_preferencias_tem_opcao_ou_motivo() {
        let serde_json::Value::Object(m) = serde_json::to_value(Settings::default()).unwrap() else { panic!() };
        for k in m.keys() {
            let coberta = OPCOES.iter().any(|i| i.chaves.iter().any(|c| c.split('.').next() == Some(k.as_str())));
            assert!(coberta != FORA.contains(&k.as_str()), "{k}: coberta={coberta}");
        }
        // todo caminho declarado existe (opcional vazio conta)
        let v = serde_json::Value::Object(m);
        for i in OPCOES {
            for c in i.chaves {
                assert!(valor(&v, c).is_some(), "{c}");
            }
        }
    }

    /// Preferências gravadas antes desta janela abrem iguais, e só abrir as páginas não muda nada.
    #[test]
    fn config_antigo_abre_igual_e_desenhar_nao_muda() {
        let antigo = r#"{"ui_scale":1.25,"theme_name":"Escuro","theme":"Escuro","dim_decimals":4,"grid_step":2.5,"nav":"MeioGira","wheel_mode":2,
            "sel_vertices":false,"mouse3d":{"ativo":true,"sens_rotacao":2.0},"graficos":{"msaa":"X8"},"tree_hidden":["x"],"layout_versao":3}"#;
        let mut s: Settings = serde_json::from_str(antigo).unwrap();
        assert_eq!((s.ui_scale, s.dim_decimals, s.grid_step, s.wheel_mode, s.sel_vertices), (1.25, 4, 2.5, 2, false));
        assert_eq!(s.janela_config, None);
        let antes = s.clone();
        desenhar_tudo(&mut s, "");
        assert_eq!(serde_json::to_value(&s).unwrap(), serde_json::to_value(&antes).unwrap());
    }

    #[test]
    fn restaurar_um_grupo_nao_mexe_no_resto() {
        let mut s = Settings::default();
        s.dim_decimals = 4;
        s.graficos.msaa = crate::render::Msaa::X8;
        s.grid_step = 3.;
        let chaves = chaves_do_grupo(Pag::Qualidade, "Imagem");
        assert!(mudou(&s, &chaves));
        restaurar(&mut s, &chaves);
        assert_eq!(s.graficos.msaa, Settings::default().graficos.msaa);
        assert_eq!((s.dim_decimals, s.grid_step), (4, 3.));
        assert!(!mudou(&s, &chaves));
    }

    /// Os filtros de atalhos: por tecla, por categoria e sem atalho.
    #[test]
    fn atalhos_filtram_por_tecla_categoria_e_sem_atalho() {
        let mut k = Keymap::default();
        let todos = atalhos_filtrados(&k, "", 0, Situacao::Todos);
        assert_eq!(todos.len(), KeyAction::ALL.len());
        assert!(atalhos_filtrados(&k, "ctrl+s", 0, Situacao::Todos).contains(&KeyAction::Save));
        assert!(atalhos_filtrados(&k, "", 2, Situacao::Todos).iter().all(|a| a.group() == "Edição"));
        k.set(KeyAction::Save, None);
        assert!(atalhos_filtrados(&k, "", 0, Situacao::Sem).contains(&KeyAction::Save));
        assert!(atalhos_filtrados(&k, "", 0, Situacao::Conflito).is_empty());
    }

    /// A densidade dos temas não tira nada da grade do egui (o aviso "Unaligned").
    #[test]
    fn paginas_nao_saem_da_grade_em_nenhum_tema() {
        fn desalinhado(s: &egui::Shape) -> bool {
            match s {
                egui::Shape::Text(t) => t.galley.job.text == "Unaligned",
                egui::Shape::Vec(v) => v.iter().any(desalinhado),
                _ => false,
            }
        }
        for def in crate::theme::builtin() {
            let molde = egui::Context::default();
            crate::theme::apply(&molde, &def);
            // só os espaçamentos: as fontes do tema não existem sem a partida do programa
            let espacos = molde.global_style().spacing.clone();
            let ctx = egui::Context::default();
            ctx.all_styles_mut(|s| s.spacing = espacos.clone());
            let mut doc = Document::new("t");
            let mut barras = EstadoBarras::default();
            let mut s = todas_visiveis();
            for (p, ..) in PAGINAS {
                let entrada = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1000., 700.))), ..Default::default() };
                let mut saida = ctx.run_ui(entrada, |ui| {
                    egui::ScrollArea::vertical().id_salt(format!("{p:?}")).show(ui, |ui| {
                        ui.set_width(720.);
                        let mut a = Alvo { s: &mut s, doc: &mut doc, sketching: false, pode_desfazer: false, busca: "", barras: &mut barras, pedidos: vec![] };
                        pagina(ui, p, &mut a);
                    });
                });
                saida.textures_delta.clear();
                assert!(!saida.shapes.iter().any(|c| desalinhado(&c.shape)), "{}: {p:?}", def.name);
            }
        }
    }

    /// A busca acha por nome, por atalho e por barra, sem ligar para acento.
    #[test]
    fn busca_encontra_pelo_conteudo() {
        let mut s = todas_visiveis();
        let v = desenhar_tudo(&mut s, "vertices");
        assert!(v.contains(&"SelVertices".to_string()), "{v:?}");
        let v = desenhar_tudo(&mut s, "extrusao");
        assert!(v.contains(&"Teclas".to_string()), "{v:?}");
        assert!(desenhar_tudo(&mut s, "zzzz nada").is_empty());
    }

    #[test]
    fn textos_da_lista_tem_traducao() {
        // palavras iguais nos dois idiomas
        const IGUAIS: &[&str] = &["DWG", "Mouse 3D", "Sketch"];
        let textos = OPCOES.iter().flat_map(|i| [i.grupo, i.nome, i.ajuda]).chain(PAGINAS.iter().flat_map(|p| [p.2, p.3]));
        let falta: Vec<&str> = textos.filter(|t| !t.is_empty() && !IGUAIS.contains(t) && !crate::i18n::tem_traducao(t)).collect();
        assert!(falta.is_empty(), "sem tradução: {falta:#?}");
    }
}
