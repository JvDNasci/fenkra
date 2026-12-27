// SPDX-License-Identifier: LGPL-2.1-or-later
//! Barra de comandos em **blocos** (estilo faixa): cada grupo tem nome embaixo e linhas separadoras.
//! Comandos parecidos formam **famílias**: o botão mostra a última variação usada e a setinha ▾
//! abre as outras. Grupos podem ficar no topo, na lateral, flutuar ou ser ocultados (clique direito).

use crate::app::Cmd;
use crate::geo_ui::{self, GeoKind};
use fenkra_core::subd_ops::PrimitivaForma;
use fenkra_core::{BoolOp, PrimKind};
use crate::icons::tool_button;
use crate::render::DisplayMode;
use crate::barras_layout::Barra;
use crate::settings::{Dock, Group, Settings};
use crate::sketch_ui::{CKind, Tool};
use eframe::egui::{self, RichText};
use crate::i18n::tr;

/// Ação pedida por um botão de ferramenta.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// modo da seleção em caixa (0 Ctrl+arrastar, 1 janela, 2 cruzada, 3 pela direção)
    SelMode(u8),
    /// abre a janela de personalização dos grupos
    Customize,
    /// abre a janela de automação (macros)
    Macros,
    Cmd(Cmd),
    Fit,
    View(f32, f32),
    Normal,
    Ortho,
    HiddenEnv,
    /// B611: liga e desliga o corte 3D
    Corte3d,
    /// B526: mostra ou esconde a origem (planos e eixos), gravado no documento
    Origem,
    Settings,
    /// B502: leva qualquer barra (grupo do sistema ou caixa própria) para uma borda, flutuando ou oculta
    Barra(Barra, Dock),
    /// começou a arrastar uma barra pela alça (retângulo da barra)
    DockDrag(Barra, egui::Rect),
    ClearPicks,
    SkTool(Tool),
    SkConstruction,
    SkToggleConstruction,
    SkCheck,
    SkGrid,
    SkSnap,
    SkAutoConstraints,
    SkAutoDims,
    SkFinish,
    /// modo de exibição (análise: zebra, curvatura)
    Display(DisplayMode),
    /// abre o painel de requisitos da peça (B418)
    Verificar,
    /// comando da bancada Simulação (B159)
    Sim(crate::simulacao_ui::AcaoSim),
    /// comando do escoamento, na bancada Simulação (B603)
    Esc(crate::escoamento_ui::AcaoEsc),
    /// bancada Compósitos (B622)
    Lam(crate::compositos_ui::AcaoLam),
    /// bancada Ergonomia (B152, B178, B208, B209)
    Erg(crate::ergonomia_ui::AcaoErg),
    /// abre o painel da regra plástica da peça (B198)
    RegraPlastica,
    /// abre o painel de custos da peça ou da montagem (B118)
    Custos,
    /// abre as instruções de montagem (B124)
    Instrucoes,
    /// B506: muda uma propriedade gráfica da seleção
    Grafico(crate::propriedades_graficas::Mudanca),
    /// B554: duplo clique no ícone prende o comando (repete ao concluir, até Esc)
    Preso(crate::preso::Alvo),
    /// B520: pincel de aparência; `true` = duplo clique (fica ligado para vários destinos)
    Pincel(bool),
    /// B506: enquadra só o que está selecionado
    ZoomSelecao,
    /// volta (`false`) ou avança (`true`) no histórico da vista
    Historico(bool),
    /// troca a seleção pelo que não está escolhido
    InverterSelecao,
    /// abre a janela de selecionar por tamanho
    SelTamanho,
    /// imagem da vista na área de transferência; `true` = fundo transparente
    CopiarVista(bool),
    /// o próximo arrasto marca a janela a aproximar
    ZoomJanela,
    /// B506: isométrica; clique repetido gira entre as oito direções
    IsoCiclica,
    /// B506: esconde ou mostra a seleção (tecla H)
    OcultarMostrar,
    /// B506: lugar do menu de estilos de exibição na barra de vistas
    EstiloMenu,
    /// B506: lugar do menu de materiais na barra de vistas
    MaterialMenu,
}

/// B506 (R4.1): ordem da barra de vistas, da esquerda para a direita. Multivistas fica de fora
/// enquanto a viewport tiver uma câmera só.
pub const ORDEM_VISTAS: [&str; 8] = ["ajustar", "zoom_selecao", "vista_normal", "vistas", "estilo", "ocultar", "ocultos", "aparencia"];

/// Botão: ícone, nome, descrição breve, descrição avançada, ação.
#[derive(Clone, Copy)]
pub struct Item {
    pub icon: &'static str,
    pub name: &'static str,
    pub brief: &'static str,
    pub advanced: &'static str,
    pub act: Act,
}

/// Nome, frase e passo a passo de Importar, que aparece na barra e no menu Arquivo.
pub const TEXTO_IMPORTAR: (&str, &str, &str) = (
    "Importar",
    "Importar arquivo STEP, IGES, BREP ou DXF",
    "Escolha o arquivo. Confira a miniatura, a caixa envolvente e os avisos. Ajuste a unidade e o reparo. Confirme e leia o relatório.",
);

#[derive(Clone)]
pub enum Entry {
    One(Item),
    /// família: chave (para lembrar a variação) + variações
    Family(&'static str, Vec<Item>),
}

/// Chave estável de uma entrada da barra (para ocultar, ordenar e montar grupos).
pub fn entry_key(e: &Entry) -> String {
    match e {
        Entry::One(i) => format!("{}|{}", i.icon, i.name),
        Entry::Family(k, _) => format!("fam:{k}"),
    }
}

/// Ícone e descrição de uma entrada (para listas).
pub fn entry_title(e: &Entry) -> (&'static str, &'static str) {
    match e {
        Entry::One(i) => (i.icon, i.brief),
        Entry::Family(_, v) => (v[0].icon, v[0].brief),
    }
}

/// Entradas do grupo com a personalização aplicada (ocultas fora, movidas e ordem da pessoa).
pub fn custom_entries(g: Group, s: &Settings) -> Vec<Entry> {
    crate::personaliza::todas_do_grupo(g, s).into_iter().filter(|e| !s.custom.hidden.contains(&entry_key(e))).collect()
}

/// Todas as entradas de todos os grupos (sem repetir).
pub fn all_entries() -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    for g in Group::ALL {
        for e in entries(g) {
            if !out.iter().any(|x| entry_key(x) == entry_key(&e)) {
                out.push(e);
            }
        }
    }
    out
}

/// Caixa de comandos do usuário na barra (`i`: posição em `custom.groups`). Comando que não existe
/// mais não derruba a caixa: só fica de fora.
pub fn show_custom(ui: &mut egui::Ui, i: usize, s: &mut Settings, st: &ToolState, forma: Forma, alca: bool) -> Vec<Act> {
    let Some(cg) = s.custom.groups.get(i).cloned() else { return vec![] };
    let list = itens_da_caixa(&cg.items);
    let barra = Barra::Minha(i);
    show_block(ui, None, alca.then_some(barra), cg.name.clone(), list, s, st, forma)
}

/// Entradas de uma caixa própria pelas chaves gravadas. Chave de versão anterior vai para o comando
/// atual (B505: `elementos::chave_atual`); a que não existe mais fica de fora, sem derrubar a caixa.
pub fn itens_da_caixa(chaves: &[String]) -> Vec<Entry> {
    let all = all_entries();
    let mut out: Vec<Entry> = vec![];
    for k in chaves {
        let k = crate::elementos::chave_atual(k);
        if let Some(e) = all.iter().find(|e| entry_key(e) == k) {
            if !out.iter().any(|x| entry_key(x) == k) {
                out.push(e.clone());
            }
        }
    }
    out
}

const fn it(icon: &'static str, name: &'static str, brief: &'static str, advanced: &'static str, act: Act) -> Item {
    Item { icon, name, brief, advanced, act }
}

fn tool(t: Tool) -> Item {
    let (i, n, b, a) = t.info();
    it(i, n, b, a, Act::SkTool(t))
}

pub fn entries(g: Group) -> Vec<Entry> {
    use crate::app::Cmd as C;
    use crate::simulacao_ui::AcaoSim as S;
    use crate::escoamento_ui::AcaoEsc as E;
    use crate::cam_ui::AcaoCam as A;
    use crate::compositos_ui::AcaoLam as L;
    use crate::ergonomia_ui::AcaoErg as H;
    use Act::*;
    use Entry::{Family, One};
    match g {
        Group::Sketch => vec![One(it("sketch", "Sketch", "Novo sketch no plano selecionado", "Cria um sketch no plano ou referência selecionada (ou XY) e entra no modo de desenho, com a vista alinhada ao plano.", Cmd(C::Sketch)))],
        Group::Solidos => vec![
            Family("extrusao", vec![
                it("extrusao", "Extrusão", "Extrusão cega", "Empurra o perfil fechado do sketch ao longo da normal do plano por uma distância.", Cmd(C::Extrude)),
                it("ext_simetrico", "Plano médio", "Extrusão simétrica (plano médio)", "Metade da distância para cada lado do plano do sketch.", Cmd(C::ExtrudeMid)),
                it("ext_ate_plano", "Até plano", "Extrusão até um plano", "Termina exatamente num plano — da Origem ou de referência, inclusive inclinado.", Cmd(C::ExtrudeUpTo)),
                it("ext_saida_filete", "Saída + filetes", "Extrusão com saída e filetes", "Extruda com ângulo de saída e já arredonda as arestas criadas — ajuste os dois comandos depois.", Cmd(C::ExtrudeDraftFillet)),
            ]),
            Family("recorte", vec![
                it("recorte", "Recorte", "Recorte passante", "Remove material atravessando todo o corpo, a partir do perfil do sketch.", Cmd(C::Cut)),
                it("ext_cego", "Recorte cego", "Recorte com profundidade", "Remove material até uma profundidade.", Cmd(C::CutBlind)),
                it("ext_ate_plano", "Recorte até plano", "Recorte até um plano", "Remove material até um plano (inclusive inclinado).", Cmd(C::CutUpTo)),
            ]),
            Family("revolucao", vec![
                it("revolucao", "Revolução", "Girar o perfil em torno de um eixo", "Gira o perfil fechado em torno de um eixo da Origem, de uma linha do sketch ou de uma linha de referência.", Cmd(C::Revolve)),
                it("ranhura", "Ranhura", "Remover girando o perfil", "Remove material girando o perfil em torno do eixo.", Cmd(C::Groove)),
            ]),
            Family("varredura", vec![
                it("nervura", "Nervura", "Varrer o perfil ao longo de uma curva", "O perfil do sketch percorre uma curva guia (linha, spline, hélice, aresta) acrescentando material.", Cmd(C::Rib)),
                it("rasgo_varrido", "Rasgo varrido", "Remover varrendo o perfil ao longo de uma curva (não é o rasgo de chapa)", "O perfil percorre a curva guia removendo material. Para um rasgo em chapa metálica use o recorte da bancada Chapa.", Cmd(C::Slot)),
                it("reforco", "Reforço", "Reforço / nervura de parede", "Cada linha do sketch vira uma parede fina com espessura e profundidade.", Cmd(C::Stiffener)),
            ]),
            Family("multisecoes", vec![
                it("multisecoes", "Multi-seções", "Sólido por vários perfis", "Transição suave entre dois ou mais perfis em planos diferentes.", Cmd(C::Loft)),
                it("multisecoes_remover", "Multi-seções -", "Remover por vários perfis", "Remove material com a transição entre os perfis.", Cmd(C::LoftCut)),
            ]),
            Family("furo", vec![
                it("furo_simples", "Furo", "Furo de passagem", "Furo nos pontos de um sketch, com diâmetro de passagem para o parafuso escolhido.", Cmd(C::Hole)),
                it("furo_rebaixado", "Rebaixado", "Furo rebaixado", "Passagem + rebaixo para a cabeça do parafuso Allen.", Cmd(C::HoleCounterbore)),
                it("furo_escareado", "Escareado", "Furo escareado", "Passagem + escareado a 90° para parafuso de cabeça chata.", Cmd(C::HoleCountersink)),
                it("furo_roscado", "Roscado", "Furo roscado", "Broca de rosca + rosca cosmética da norma escolhida.", Cmd(C::HoleTapped)),
            ]),
        ],
        Group::Acabamento => vec![
            Family("filete", vec![
                it("arestas_selecionar", "Filete", "Filete nas arestas selecionadas", "Arredonda as arestas selecionadas — antes, ou clicando nelas com o comando aberto.", Cmd(C::Fillet)),
                it("filete_variavel", "Filete variável", "Filete com raio variável", "O raio muda do início ao fim de cada aresta escolhida.", Cmd(C::FilletVar)),
                it("filete_face_face", "Face-face", "Filete entre duas faces", "Clique em duas faces: o filete encosta nas duas, mesmo com um vão ou degrau entre elas.", Cmd(C::FilletFaceFace)),
                it("filete_completo", "Completo", "Filete completo (tritangente)", "Clique na face do meio e nas duas laterais: vira meia-cana.", Cmd(C::FilletFull)),
                it("arestas_todas", "Filete total", "Filete em todas as arestas", "Arredonda todas as arestas do corpo.", Cmd(C::FilletAll)),
            ]),
            Family("chanfro", vec![
                it("chanfro", "Chanfro", "Chanfro nas arestas selecionadas", "Chanfra as arestas selecionadas com a mesma distância.", Cmd(C::Chamfer)),
                it("chanfro_dist_dist", "2 distâncias", "Chanfro por duas distâncias", "Uma distância em cada face da aresta.", Cmd(C::ChamferTwoDist)),
                it("chanfro_dist_angulo", "Dist. + ângulo", "Chanfro por distância e ângulo", "Distância numa face e ângulo em relação a ela.", Cmd(C::ChamferDistAngle)),
                it("chanfro_dist", "Chanfro total", "Chanfro em todas as arestas", "Chanfra todas as arestas do corpo.", Cmd(C::ChamferAll)),
            ]),
            One(it("saida", "Saída", "Ângulo de saída", "Inclina as faces escolhidas a partir de um plano neutro, para desmoldar.", Cmd(C::Draft))),
            Family("casca", vec![
                it("casca", "Casca", "Esvaziar o sólido", "Abre as faces escolhidas e deixa paredes com espessura uniforme.", Cmd(C::Shell)),
                it("espessura", "Espessura", "Engrossar ou afinar faces", "Acrescenta ou remove material nas faces planas escolhidas.", Cmd(C::Thickness)),
            ]),
            One(it("rosca", "Rosca", "Rosca em eixo ou furo", "Rosca cosmética ou modelada numa face cilíndrica, por norma.", Cmd(C::Thread))),
            Family("pl_boss", crate::plastico_rec_ui::itens()),
        ],
        Group::Padroes => vec![
            Family("padrao", vec![
                it("padrao_linear", "Padrão linear", "Padrão retangular", "Repete os comandos escolhidos (ou o corpo) em uma ou duas direções.", Cmd(C::PatternLinear)),
                it("padrao_circular", "Padrão circular", "Padrão circular", "Repete em volta de um eixo.", Cmd(C::PatternCircular)),
                it("padrao_pontos", "Por pontos", "Padrão por pontos", "Repete nos pontos escolhidos.", Cmd(C::PatternPoints)),
                it("padrao_curva", "Ao longo de curva", "Padrão ao longo de curva", "Repete ao longo de uma curva ou aresta, por quantidade e espaçamento; as cópias podem girar com ela.", Cmd(C::PatternCurve)),
            ]),
            One(it("espelho", "Espelho", "Espelhar", "Espelha os comandos escolhidos (ou o corpo) por um plano.", Cmd(C::Mirror))),
            One(it("escala", "Escala", "Escalar a peça", "Multiplica as medidas do corpo a partir de um centro.", Cmd(C::Scale))),
            Family("mover_corpo", vec![
                it("xf_mover", "Translação", "Mover o corpo (translação)", "Move o corpo inteiro ao longo de uma direção.", Cmd(C::MoveBody(0))),
                it("xf_girar", "Rotação", "Girar o corpo (rotação)", "Gira o corpo inteiro em torno de um eixo.", Cmd(C::MoveBody(1))),
                it("xf_simetria", "Simetria", "Simetria do corpo (reflexão)", "Leva o corpo para o lado espelhado (sem cópia; para copiar use Espelho).", Cmd(C::MoveBody(2))),
                it("xf_afinidade", "Afinidade", "Afinidade (escala por eixo)", "Escala independente em X, Y e Z.", Cmd(C::MoveBody(3))),
            ]),
        ],
        Group::Booleanas => vec![
            Family("booleana", vec![
                it("bool_unir", "Unir corpos", "Unir dois corpos", "Junta ao corpo ativo o corpo de outro coletor.", Cmd(C::Combine(BoolOp::Add))),
                it("bool_subtrair", "Subtrair corpo", "Subtrair um corpo", "Tira do corpo ativo o corpo de outro coletor.", Cmd(C::Combine(BoolOp::Cut))),
                it("bool_intersecao", "Interseção", "Interseção de corpos", "Fica só o volume comum aos dois corpos.", Cmd(C::Combine(BoolOp::Intersect))),
            ]),
        ],
        Group::Primitivas => vec![
            Family("primitivas", vec![
                it("prim_caixa", "Caixa", "Caixa", "Caixa centrada no plano escolhido; altura ao longo da normal.", Cmd(C::Prim(PrimKind::Caixa))),
                it("prim_cilindro", "Cilindro", "Cilindro", "Raio e altura, sobre o plano escolhido.", Cmd(C::Prim(PrimKind::Cilindro))),
                it("prim_esfera", "Esfera", "Esfera", "Raio, centro na origem do plano.", Cmd(C::Prim(PrimKind::Esfera))),
                it("prim_cone", "Cone", "Cone / tronco", "Raios da base e do topo e altura.", Cmd(C::Prim(PrimKind::Cone))),
                it("prim_toro", "Toro", "Toro", "Raio maior e menor.", Cmd(C::Prim(PrimKind::Toro))),
                it("prim_cunha", "Cunha", "Cunha", "Caixa com o topo mais estreito.", Cmd(C::Prim(PrimKind::Cunha))),
                it("prim_prisma", "Prisma", "Prisma poligonal", "Polígono regular extrudado (lados, raio, altura).", Cmd(C::Prim(PrimKind::Prisma))),
            ]),
        ],
        Group::EdicaoDireta => vec![
            Family("edit_direta", vec![
                it("edit_mover_face", "Mover face", "Mover faces (edição direta)", "Leva o relevo formado pelas faces escolhidas (boss, furo, rasgo) para outro lugar, sem histórico.", Cmd(C::DirectEdit(0))),
                it("edit_apagar_face", "Apagar face", "Apagar faces com cura (edição direta)", "Apaga as faces e as vizinhas se estendem até se encontrar.", Cmd(C::DirectEdit(1))),
                it("edit_deslocar_face", "Deslocar face", "Deslocar faces (edição direta)", "Empurra ou puxa as faces pela normal; em cilindro e esfera muda o raio.", Cmd(C::DirectEdit(2))),
                it("edit_raio_filete", "Raio do filete", "Trocar o raio de um filete (edição direta)", "Escolha a face curva de um filete existente e dê o raio novo; zero desfaz o filete.", Cmd(C::DirectEdit(3))),
                it("edit_substituir_face", "Substituir face", "Substituir faces por uma superfície (edição direta)", "Troca faces planas por outra face, superfície ou plano: o corpo cresce ou recua até lá.", Cmd(C::DirectEdit(4))),
            ]),
        ],
        // B505: um botão por elemento (o tipo fica no painel) e as operações à parte
        Group::Referencias => {
            let mut v: Vec<Entry> = crate::elementos::ELEMENTOS.iter().map(|e| crate::elementos::entrada_do_elemento(e.chave)).collect();
            v.extend(crate::elementos::OPERACOES.iter().map(|(k, _)| crate::elementos::entrada_da_operacao(k)));
            v
        }
        Group::Montagem => vec![
            Family("asm_arquivo", vec![
                it("asm_nova", "Nova", "Nova montagem", "Começa uma montagem vazia (arquivo .fka).", Cmd(C::AsmNew)),
                it("abrir_projeto", "Abrir", "Abrir montagem", "Abre um arquivo .fka.", Cmd(C::AsmOpen)),
                it("salvar", "Salvar", "Salvar montagem  (Ctrl+S)", "Grava a montagem; as peças ficam nos arquivos delas.", Cmd(C::AsmSave)),
            ]),
            Family("asm_inserir", vec![
                it("asm_inserir", "Inserir peça", "Inserir peça existente", "Abre a lista de peças com miniatura; a peça escolhida segue o cursor e cada clique coloca uma cópia.", Cmd(C::AsmInsert)),
                it("asm_subconjunto", "Subconjunto", "Inserir subconjunto", "Insere outra montagem (.fka) como um componente: escolha na lista e clique na vista para colocar.", Cmd(C::AsmSubAsm)),
                it("asm_peca_nova", "Peça nova", "Peça nova no contexto", "Cria o arquivo da peça ao lado da montagem e abre para modelar.", Cmd(C::AsmNewPart)),
                it("asm_sub_selecao", "Subconjunto da seleção", "Subconjunto dos selecionados", "Os componentes escolhidos viram uma montagem nova (.fka), inserida no lugar deles; as restrições entre eles vão junto.", Cmd(C::AsmSubFromSel)),
                // B485: o grupo organiza a árvore do produto, como o subconjunto; solto, ele ficava no fim da estrutura, colado na Biblioteca
                it("asm_grupo", "Grupo", "Grupo de organização", "Elemento vazio só para organizar a árvore (não muda a geometria).", Cmd(C::AsmGroup)),
            ]),
            One(it("asm_link", "Copiar geometria", "Copiar geometria de outra peça (link)", "Escolha na árvore a peça que recebe e clique numa face plana de outra peça: a face é publicada automaticamente e entra por link (sem referência circular).", Cmd(C::AsmLink))),
            One(it("asm_substituir", "Substituir", "Substituir componente", "Troca a peça mantendo a posição e as restrições (as faces são reencontradas pelo ponto clicado).", Cmd(C::AsmReplace))),
            Family("asm_repeticao", vec![
                it("asm_repeticao", "Repetição", "Repetição inteligente de componente", "Copia componentes numa direção dada por aresta, eixo ou face, em volta de um eixo ou pelos furos de uma peça. Mostra as cópias antes de aceitar.", Cmd(C::AsmPattern)),
                it("asm_espelhar", "Espelhar", "Espelhar componente", "Clique na peça e numa face ou plano: a cópia fica do outro lado e segue a original. Peça simétrica usa o mesmo arquivo; sem simetria, nasce a peça oposta, ligada à original, e editar uma muda a outra.", Cmd(C::AsmMirror)),
                it("asm_reusar", "Reusar padrão", "Reusar padrão de furos", "Escolha o parafuso já montado num furo: ele é montado nos outros furos do mesmo padrão, com as mesmas restrições. Arruela e porca escolhidas junto vão também.", Cmd(C::AsmReuse)),
            ]),
            One(it("asm_numerar", "Numerar", "Numeração automática", "Renumera os componentes em sequência, na ordem da árvore.", Cmd(C::AsmNumber))),
            One(it("asm_lista", "Lista de peças", "Lista de peças por nível", "Primeiro nível, só peças (todos os níveis) ou estruturada. Os números de item ficam fixos entre revisões e são os mesmos dos balões e da tabela do desenho.", Cmd(C::AsmBom))),
            One(it("custos", "Custos", "Custos da peça ou da montagem", "Conta aberta de material, corte, dobra, furo, barra e solda, com as quantidades tiradas do modelo 3D e os seus preços. O que falta aparece como pendente.", Custos)),
            One(it("asm_instrucoes", "Instruções", "Instruções de montagem", "Passos com peças, vista, texto e explosão. A lista de peças de cada passo é calculada, o programa avisa do que ficou de fora e o resultado sai numa página para imprimir.", Instrucoes)),
        ],
        Group::AsmRecursos => vec![
            Family("asm_recorte_peca", vec![
                it("asm_recorte_peca", "Recorte pela peça", "Recorte pela peça (entre peças)", "A peça escolhida na árvore (pino, aba, parafuso) recorta as peças clicadas: furo do pino, ranhura da aba. Segue as posições (associativo).", Cmd(C::AsmFeat(0))),
                it("asm_furo_pecas", "Furo entre peças", "Furo atravessando peças", "Clique na face onde o furo começa, ou no eixo de um furo: a série atravessa as peças que o eixo cruza e grava um furo real em cada uma.", Cmd(C::AsmFeat(1))),
            ]),
        ],
        Group::Biblioteca => vec![
            One(it("asm_catalogo", "Biblioteca", "Biblioteca de normas", "Abre o catálogo de normas: busca, filtros, ficha com as cotas e a tabela de tamanhos, e prévia 3D que gira. Arraste um tamanho para a viewport: o fantasma salta para o furo cujo diâmetro casa e o item entra restrito, sem graus de liberdade.", Cmd(C::AsmCatalogo))),
            Family("asm_fixadores", vec![
                it("asm_fixadores", "Fixadores", "Preencher furos com fixadores", "Insere parafuso, arruela e porca da biblioteca nos furos passantes (com a folga de um tamanho métrico) e nos roscados da montagem. Furos de peças diferentes no mesmo eixo recebem um parafuso só, com o comprimento tirado da espessura atravessada. Rodar de novo não duplica.", Cmd(C::AsmFasteners)),
                it("asm_conjunto", "Conjunto de fixadores", "Conjunto de fixadores paramétrico", "Um comando na árvore controla todos os prendedores: parafuso, diâmetro e as pilhas sob a cabeça e na contracabeça, com quantas arruelas e porcas forem precisas. Os alvos são furos, pontos ou vetores, sem exigir furo nas peças. Duplo clique na árvore abre de novo para trocar a pilha ou acrescentar alvos.", Cmd(C::AsmConjunto)),
                it("asm_fileira", "Fileira de prendedores", "Fileira de rebites, pinos ou parafusos", "Clique na face de apoio e numa aresta: os prendedores acompanham a borda, com o eixo sempre na normal da face, plana ou curva. Passo ou quantidade, distância da borda e uma ou mais linhas, alinhadas ou alternadas. Fura as peças atravessadas e escolhe o comprimento pela espessura. Trocar o tipo mantém as posições.", Cmd(C::AsmFileira)),
                it("asm_regras_cor", "Regras por cor", "Regras de diâmetro por cor", "Cadastra o que cada cor quer dizer, em polegada ou métrico. Furos e pontos com a cor podem ser escolhidos juntos no conjunto de fixadores, e cada um segue o diâmetro da regra.", Cmd(C::AsmRegrasCor)),
            ]),
            Family("asm_transmissao", vec![
                it("asm_engrenagens", "Engrenagens", "Gerar engrenagens", "Gera engrenagem reta, helicoidal, interna ou cremalheira (módulo, dentes, ângulo de pressão, hélice, folga) com o cálculo ao vivo, e insere o par já engrenado na montagem — distância entre centros, dentes encaixados e restrição de engrenagem. Também salva uma engrenagem avulsa como peça.", Cmd(C::AsmGears)),
                it("asm_chaveta", "Chaveta", "Inserir chaveta entre eixo e cubo", "Escolha o eixo e o cubo: o comando acha os dois rasgos, confere b, t1 e t2 com a tabela e mostra a chaveta fantasma dentro deles. Você escolhe o comprimento da série e a chaveta entra restrita ao rasgo do eixo, sem graus de liberdade. Avisa quando as medidas não casam ou o diâmetro está fora da tabela.", Cmd(C::AsmChaveta)),
                it("asm_calculo", "Cálculo", "Calculadoras de projeto", "Painel de cálculo preliminar com fatores de segurança: parafuso, ajuste forçado, mola e viga. O parafuso pode ajustar o tamanho do fixador escolhido na árvore. Fórmulas fechadas com valores típicos, sem fadiga: confirme antes de fabricar.", Cmd(C::AsmCalculo)),
            ]),
        ],
        Group::Restricoes => vec![
            Family("rest_auto", vec![
                it("rest_rapida", "Rápida", "Restrição rápida", "Dois cliques e a restrição entra, sem confirmar: face com face encosta, eixo com eixo coincide. Continua até Esc; se o par conflita, o painel fica aberto com o motivo.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Rapida))),
                it("rest_auto", "Automática", "Restrição automática", "Escolha dois elementos: o tipo mais lógico é aplicado (faces de frente = contato; eixos = coincidência…).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Auto))),
            ]),
            Family("rest_tipo", vec![
                it("rest_coincidencia", "Coincidência", "Coincidência", "Alinha eixos, junta pontos ou deixa faces coplanares (direta ou invertida).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Coincident))),
                it("rest_contato", "Contato", "Contato", "Faces encostadas, de frente uma para a outra, sem folga.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Contact))),
                it("rest_tangente", "Tangente", "Tangente", "Encosta um cilindro num plano ou noutro cilindro. O raio vem da peça e acompanha quando ela muda.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Tangent))),
                it("rest_largura", "Largura", "Largura (centralizar)", "Centraliza uma peça entre duas faces paralelas de outra: continua no meio quando a largura muda.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Width))),
                it("rest_distancia", "Distância", "Distância", "Separação entre faces, eixos ou pontos (positiva, negativa ou nula; aceita fórmula).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Distance))),
                it("rest_angulo", "Ângulo", "Ângulo", "Inclinação entre faces ou linhas.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Angle))),
                it("rest_paralelo", "Paralelo", "Paralelismo", "Faces ou eixos paralelos (rígido).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Parallel))),
                it("rest_perpendicular", "Perpendicular", "Perpendicularidade", "Faces ou eixos a 90° (rígido).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Perpendicular))),
            ]),
            Family("rest_engrenagem", vec![
                it("rest_engrenagem", "Engrenagem", "Engrenagem", "Dois eixos: o giro de um vira o giro do outro pela razão (externas: −z1/z2).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Gear))),
                it("rest_polia", "Polia", "Polia (correia)", "Dois eixos girando no mesmo sentido pela razão dos diâmetros.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::Pulley))),
                it("rest_cremalheira", "Cremalheira", "Pinhão e cremalheira", "Eixo do pinhão e aresta da cremalheira: avanço = mm por volta × voltas.", Cmd(C::AsmMate(crate::asm_ui::MateCmd::RackPinion))),
            ]),
            One(it("rest_fixar", "Fixar", "Fixar componente", "Tira todos os graus de liberdade: vira a referência global.", Cmd(C::AsmFix))),
            One(it("rest_conjunta", "Fixação conjunta", "Fixação conjunta", "As peças selecionadas passam a se mover como um corpo rígido.", Cmd(C::AsmRigid))),
            One(it("rest_alinhar", "Alinhar", "Alinhamento instantâneo", "Posiciona pelos dois elementos escolhidos sem guardar restrição (sem histórico).", Cmd(C::AsmMate(crate::asm_ui::MateCmd::AlignOnce)))),
            Family("rest_atualizar", vec![
                it("rest_atualizar", "Atualizar", "Resolver restrições", "Recalcula as posições e atualiza os links de todas as peças, também nos subconjuntos.", Cmd(C::AsmSolve)),
                it("rest_sob_pedido", "Sob pedido", "Atualização sob pedido", "Liga ou desliga. Ligada, restrição nova ou mudada não move nenhuma peça: fica pendente na árvore até você usar Atualizar. Fica gravada na montagem.", Cmd(C::AsmDeferred)),
            ]),
            One(it("rest_interferencia", "Interferências", "Verificar interferências", "Abre o painel de interferências: lista por volume, realce no 3D e pares ignorados, salvos na montagem.", Cmd(C::AsmInterf))),
        ],
        Group::Chapa => vec![
            One(it("sm_parametros", "Parâmetros", "Parâmetros da chapa", "Espessura, raio de dobra e fator K da peça; tabela de dobras.", Cmd(C::SmParams))),
            One(it("sm_parede", "Parede base", "Parede base", "Primeira parede a partir de um perfil fechado do sketch selecionado (lê a espessura global).", Cmd(C::SmWall))),
            Family("sm_aba", vec![
                it("sm_aba", "Aba", "Aba (comando unificado)", "Um comando só para toda aba: escolha o modo (aresta, laço, aresta curva, perfil ou superfície) no painel. Painel em Suporte, Modo, Parâmetros e Avançado; um botão único inverte a direção e o raio próprio nasce da regra da chapa.", Cmd(C::SmFlange)),
                it("sm_bainha", "Bainha", "Bainha", "Dobra de 180° na borda: esmagada (folga 0) ou aberta/circular.", Cmd(C::SmHem)),
            ]),
            One(it("sm_aba_perfis", "Aba entre perfis", "Aba entre perfis (transição entre contornos)", "Escolha dois contornos fechados em planos diferentes: a chapa passa de um ao outro, como um funil ou adaptador, com a espessura da chapa. Facetada (dobradeira) ou lisa (estampada).", Cmd(C::SmLoftFlange))),
            One(it("sm_converter_chapa", "Converter em chapa", "Converter sólido em chapa", "Reconhece a espessura constante e as dobras de um corpo e o trata como chapa, para usar abas, alívios e planificação sobre ele. Clique na face fixa.", Cmd(C::SmConvert))),
        ],
        Group::ChDobras => vec![
            Family("sm_linha", vec![
                it("sm_dobra_linha", "Dobra por linha", "Dobra por linha", "Escolha dois vértices na face: a chapa dobra nessa linha (linha de centro), com raio e fator K da chapa.", Cmd(C::SmBend)),
                it("sm_dobra_conica", "Dobra cônica", "Dobra cônica (tronco de cone)", "Enrola a chapa num tronco de cone de eixo Z: raios internos das duas bocas e altura. Planificada, vira o setor de coroa do desenvolvimento exato.", Cmd(C::SmCone)),
                it("sm_joggle", "Desvio em Z", "Desvio em Z (degrau na chapa)", "Desloca a chapa além de uma linha por uma rampa, para sobrepor sem saliência.", Cmd(C::SmJoggle)),
            ]),
        ],
        Group::ChCorte => vec![
            Family("sm_recorte", vec![
                it("sm_recorte", "Recorte", "Recorte na chapa", "Perfil fechado do sketch, normal à chapa: normal, com folga, com saída (ângulo) ou flangeado (colar).", Cmd(C::SmCut)),
                it("sm_alivio_canto", "Alívio de canto", "Alívio de canto", "Clique no canto (vértice): redondo, quadrado ou em gota, atravessando a chapa.", Cmd(C::SmCornerRelief)),
                it("sm_fecha_canto", "Fechar canto", "Fechamento de canto entre abas", "Clique no vértice do canto entre duas abas de 90°: fecha o vão com tipo topo, sobreposto ou sob, folga entre as faces e razão de sobreposição; pode propagar a todos os cantos.", Cmd(C::SmCornerClose)),
                it("sm_rasgo_circular", "Rasgo circular", "Rasgo circular", "Clique no centro (na face): rasgo em arco com raio, largura, ângulo inicial e varredura.", Cmd(C::SmArcSlot)),
            ]),
            Family("furo", vec![
                it("furo_simples", "Furo", "Furo de passagem", "Furo nos pontos de um sketch na face da chapa (vale dobrado e planificado).", Cmd(C::Hole)),
                it("furo_roscado", "Roscado", "Furo roscado", "Broca de rosca + rosca cosmética.", Cmd(C::HoleTapped)),
            ]),
            Family("sm_estampo", vec![
                it("sm_estampo", "Estampo", "Estampo (rebaixo/reforço)", "Rebaixa a chapa com o perfil fechado do sketch, mantendo a espessura.", Cmd(C::SmStamp)),
                it("sm_furo_flangeado", "Furo flangeado", "Furo flangeado", "Furo com colar dobrado nos pontos do sketch (rigidez).", Cmd(C::SmFlangedHole)),
                it("sm_veneziana", "Veneziana", "Veneziana (lanceta)", "Escolha dois vértices na face: corte nessa linha e a chapa atrás levantada em rampa (ventilação).", Cmd(C::SmLouver)),
            ]),
            Family("filete", vec![
                it("arestas_selecionar", "Raio", "Raio nos cantos da chapa", "Arredonda as arestas escolhidas (cantos da chapa ou das abas); acompanha dobrado e planificado.", Cmd(C::Fillet)),
                it("chanfro", "Chanfro", "Chanfro nos cantos da chapa", "Chanfra as arestas escolhidas; acompanha dobrado e planificado.", Cmd(C::Chamfer)),
            ]),
        ],
        Group::ChTransformar => vec![
            Family("sm_desdobrar", vec![
                it("sm_desdobrar", "Planificar", "Planificar a chapa (e dobrar de novo)", "Mostra a chapa plana, com o comprimento desenvolvido pelo fator K. Com o botão aceso, a chapa está plana: clique de novo para dobrar.", Cmd(C::SmUnfold)),
                it("sm_desdobrar_parcial", "Desdobrar parcial", "Desdobrar só algumas abas", "Escolha as abas a planificar: o resto da peça continua dobrado. Serve para editar uma parte, por exemplo um recorte que atravessa a dobra.", Cmd(C::SmUnfoldPartial(false))),
                it("sm_redobrar_parcial", "Redobrar parcial", "Redobrar abas desdobradas", "Volta a dobrar as abas que um desdobrar parcial deixou planas.", Cmd(C::SmUnfoldPartial(true))),
            ]),
        ],
        Group::DesArquivo => vec![
            One(it("des_folha", "Folha", "Nova folha", "Acrescenta uma folha no mesmo formato da atual.", Cmd(C::Dwg(50)))),
            One(it("des_bloco_titulo", "Bloco de título", "Editor de bloco de título e modelo de folha", "Monta o carimbo sem desenhar linhas: divide caixas, escreve textos fixos, liga campos às propriedades da peça e do desenho ({codigo}, {material}, {cliente}…), põe tabela de revisões e logotipo. Arraste as divisórias na folha. Guarda como modelo de folha (formato, margens e bloco) para outros desenhos; mudar o modelo atualiza todas as folhas que o usam, e o PDF e o DXF saem com ele.", Cmd(C::Dwg(51)))),
            One(it("des_novo", "Novo", "Novo desenho", "Folha A3 vazia; a origem das vistas é a peça ou montagem aberta (salva).", Cmd(C::Dwg(0)))),
            One(it("des_abrir", "Abrir", "Abrir desenho (.fkd, DXF, DWG, SVG)", "Abre um desenho salvo, com as vistas recalculadas pelos arquivos de origem, ou um DXF, DWG ou SVG como folha nova, com um esboço por camada.", Cmd(C::Dwg(1)))),
            One(it("des_salvar", "Salvar", "Salvar desenho   Ctrl+S", "Grava o .fkd (caminhos das peças relativos à pasta do desenho).", Cmd(C::Dwg(2)))),
            Family("des_exportar", vec![
                it("des_pdf", "PDF", "Exportar PDF", "Todas as folhas, vetorial, uma página por folha no tamanho real.", Cmd(C::Dwg(3))),
                it("des_svg", "SVG", "Exportar SVG", "A folha atual em SVG (mm).", Cmd(C::Dwg(4))),
                it("des_dxf", "DXF", "Exportar DXF", "A folha atual em DXF R12, camadas por tipo de linha (visível, fina, oculta, centro).", Cmd(C::Dwg(5))),
            ]),
        ],
        Group::DesVistas => vec![
            One(it("des_tres_vistas", "3 vistas", "Frente, superior, lateral e isométrica", "Conjunto padrão em 1º diedro (ABNT/ISO E): clique onde fica a frente.", Cmd(C::Dwg(10)))),
            Family("des_vista_unica", vec![
                it("des_vista", "Vista", "Vista única", "Vista na direção escolhida no painel (frente, trás, superior, inferior, laterais).", Cmd(C::Dwg(11))),
                it("des_iso", "Isométrica", "Vista isométrica", "Vista em perspectiva isométrica.", Cmd(C::Dwg(16))),
                it("des_vista_camera", "Câmera", "Vista pela câmera do 3D", "Vista na direção em que a peça ou a montagem está no 3D agora (gire no 3D e clique na folha).", Cmd(C::Dwg(18))),
            ]),
            One(it("des_projetada", "Projetada", "Vista projetada", "Selecione uma vista e clique ao lado: fica alinhada a ela.", Cmd(C::Dwg(12)))),
            One(it("des_corte", "Corte", "Vista em corte", "Selecione a vista, trace a linha de corte (clique em cada ponto; Enter conclui) e posicione: face cortada hachurada.", Cmd(C::Dwg(13)))),
            One(it("des_detalhe", "Detalhe", "Vista de detalhe", "Selecione a vista, clique o centro e o raio, e posicione a ampliação (2× a escala).", Cmd(C::Dwg(14)))),
            Family("des_interrompida", vec![
                it("des_interrompida", "Interromper", "Vista interrompida", "Selecione a vista de uma peça comprida e clique o começo e o fim do trecho a tirar (Enter escolhe sozinho). As cotas continuam com o comprimento real.", Cmd(C::Dwg(52))),
                it("des_corte_local", "Corte local", "Corte local por contorno", "Selecione a vista, clique os pontos do contorno e Enter: só dentro dele a peça é cortada, até a profundidade escolhida no painel.", Cmd(C::Dwg(53))),
                it("des_auxiliar", "Auxiliar", "Vista auxiliar", "Selecione a vista, clique uma aresta inclinada e posicione: a face aparece em verdadeira grandeza.", Cmd(C::Dwg(54))),
            ]),
            Family("des_vista_especial", vec![
                it("des_planificada", "Planificada", "Vista planificada", "Chapa desdobrada vista de cima (peça de chapa como origem).", Cmd(C::Dwg(15))),
                it("des_esquema", "Esquema", "Esquema cinemático", "Montagem com juntas como origem: símbolos das juntas, barras entre elas e terra nas peças fixas (direção do painel).", Cmd(C::Dwg(17))),
            ]),
        ],
        Group::DesCotas => vec![
            One(it("des_cota_inteligente", "Inteligente", "Cota inteligente", "Uma ferramenta só: o arco, a aresta ou os dois vértices sob o mouse propõem o tipo; Tab troca; clique fixa o afastamento. Segue ativa até Esc ou clique direito.", Cmd(C::Dwg(26)))),
            Family("des_cota", vec![
                it("des_cota_h", "Horizontal", "Cota horizontal", "Dois vértices (snap nas arestas projetadas).", Cmd(C::Dwg(20))),
                it("des_cota_v", "Vertical", "Cota vertical", "Dois vértices (snap nas arestas projetadas).", Cmd(C::Dwg(21))),
                it("des_cota_al", "Alinhada", "Cota alinhada", "Distância real entre dois vértices na vista.", Cmd(C::Dwg(22))),
            ]),
            Family("des_cota_circ", vec![
                it("des_cota_r", "Raio", "Cota de raio", "Clique num arco da vista.", Cmd(C::Dwg(23))),
                it("des_cota_d", "Diâmetro", "Cota de diâmetro", "Clique num círculo da vista.", Cmd(C::Dwg(24))),
            ]),
            One(it("des_cota_ang", "Ângulo", "Cota angular", "Vértice e um ponto de cada lado.", Cmd(C::Dwg(25)))),
            Family("des_cota_lote", vec![
                it("des_cota_cadeia", "Em cadeia", "Cotas em cadeia", "Selecione a vista, clique os pontos (ou nenhum: pontas e furos), Enter e o lado: uma cota de cada ponto ao seguinte, numa linha só.", Cmd(C::Dwg(55))),
                it("des_cota_base", "Linha de base", "Cotas de uma linha de base", "Selecione a vista, clique os pontos (ou nenhum: pontas e furos), Enter e o lado: todas medidas a partir do primeiro, em degraus.", Cmd(C::Dwg(56))),
                it("des_cota_ordenada", "Ordenada", "Cotas ordenadas", "Selecione a vista, clique os pontos (ou nenhum: pontas e furos), Enter e o lado: o primeiro é o zero e cada ponto leva só a chamada com o valor.", Cmd(C::Dwg(57))),
            ]),
        ],
        Group::DesAnotacoes => vec![
            One(it("des_nota", "Nota", "Nota de texto", "Texto livre (várias linhas); chamada opcional no painel.", Cmd(C::Dwg(30)))),
            One(it("des_balao", "Balão", "Balão de item", "Ponta na peça e posição do balão: número do item da lista de materiais.", Cmd(C::Dwg(31)))),
            Family("des_simbolo", vec![
                it("des_rugosidade", "Rugosidade", "Símbolo de rugosidade", "√ com o valor (ex.: Ra 1,6) e chamada para a superfície.", Cmd(C::Dwg(32))),
                it("des_solda", "Solda", "Símbolo de solda", "Linha de referência com o filete e a medida (ex.: a4).", Cmd(C::Dwg(33))),
            ]),
            Family("des_gdt", vec![
                it("des_gdt", "GD&T", "Tolerância geométrica", "Quadro de controle (ISO 1101) com chamada presa à aresta da vista: acompanha a peça e a vista.", Cmd(C::Dwg(36))),
                it("des_datum", "Referência", "Símbolo de referência (datum)", "Triângulo na aresta e a letra no quadro; preso à vista.", Cmd(C::Dwg(37))),
            ]),
            One(it("des_centro", "Centro", "Marca de centro", "Cruz com linhas de centro traço-ponto.", Cmd(C::Dwg(34)))),
            One(it("des_esboco", "Esboço", "Esboço na vista ou na folha", "Clique numa vista para prender o esboço a ela (anda e escala com a vista; cotas na medida do modelo) ou fora das vistas para deixá-lo solto na folha. Desenha com as ferramentas do sketch: linhas, retângulos, círculos, arcos, cotas e restrições, com tipo de linha por curva. Entra na exportação.", Cmd(C::Dwg(38)))),
        ],
        Group::DesGerar => vec![
            One(it("des_automatico", "Automático", "Desenho automático por regras", "Sem vistas, cria a frente, a superior e a lateral pela peça; depois cota o contorno (largura e altura na frente, profundidade nas projetadas), um diâmetro por tamanho de furo (n×), as marcas de centro e a tabela de furos num canto livre. O carimbo se preenche pela peça. Rodar de novo não duplica.", Cmd(C::Dwg(46)))),
            One(it("des_baloes_auto", "Balões auto", "Balões automáticos", "Um balão por peça da montagem, na ordem da lista de materiais.", Cmd(C::Dwg(35)))),
        ],
        Group::DesTabelas => vec![
            One(it("des_bom", "Materiais", "Lista de materiais (BOM)", "Itens da montagem com código, descrição, material e quantidade.", Cmd(C::Dwg(40)))),
            One(it("des_tab_furos", "Furos", "Tabela de furos", "Cada furo da peça com posição, diâmetro, profundidade e rosca.", Cmd(C::Dwg(41)))),
            One(it("des_tab_dobras", "Dobras", "Tabela de dobras", "Ângulo, raio, comprimento desenvolvido e dedução de cada dobra.", Cmd(C::Dwg(42)))),
            One(it("des_tab_corte", "Corte", "Lista de corte", "Perfis estruturais com comprimento e quantidade.", Cmd(C::Dwg(43)))),
            Family("des_inspecao", vec![
                it("des_inspecao", "Inspeção", "Tabela de características (plano de inspeção)", "Cada cota (menos as de referência), tolerância geométrica e rugosidade vira uma linha numerada, na ordem de leitura da folha, com zona, requisito e limites: ±, classe ISO 286 ou a tolerância geral ISO 2768 citada nas notas. Clique onde a tabela vai ficar.", Cmd(C::Dwg(44))),
                it("des_inspecao_baloes", "Balões", "Balões de inspeção", "Liga e desliga o número junto de cada característica, o mesmo da tabela e do relatório.", Cmd(C::Dwg(45))),
                it("des_inspecao_csv", "CSV", "Plano de inspeção em CSV", "Formulário 3 da AS9102 (resultados das características) com nominal e limites, e as colunas de resultado em branco para quem mede.", Cmd(C::Dwg(6))),
                it("des_inspecao_xlsx", "XLSX", "Plano de inspeção em planilha", "O mesmo formulário 3 numa planilha, com código, nome e revisão da peça no cabeçalho.", Cmd(C::Dwg(7))),
            ]),
        ],
        Group::Pmi => vec![
            Family("pmi_cota", vec![
                it("pmi_linear", "Cota", "Cota inteligente 3D", "Escolha os elementos e o tipo sai da seleção: aresta circular dá diâmetro, duas faces paralelas dão a distância, duas faces concorrentes ou duas arestas dão o ângulo, dois furos dão a distância entre eixos. Tab alterna a variante; Enter confirma a cota provisória.", Cmd(C::Pmi(17))),
                it("pmi_linear", "Linear", "Cota linear 3D", "Escolha dois vértices/arestas: a distância fica anotada no modelo e se atualiza com ele.", Cmd(C::Pmi(0))),
                it("pmi_raio", "Raio", "Cota de raio 3D", "Escolha uma aresta circular.", Cmd(C::Pmi(1))),
                it("pmi_diametro", "Diâmetro", "Cota de diâmetro 3D", "Escolha uma aresta circular.", Cmd(C::Pmi(2))),
                it("pmi_angulo", "Ângulo", "Cota angular 3D", "Escolha o vértice e dois pontos.", Cmd(C::Pmi(3))),
                it("pmi_ordenada", "Ordenada", "Cota ordenada 3D", "Escolha a origem e o ponto: mede só a componente no eixo (Tab troca X, Y, Z).", Cmd(C::Pmi(11))),
                it("pmi_cadeia", "Cadeia", "Cadeia de cotas 3D", "Clique os pontos em ordem: cada trecho ganha a sua cota. Enter conclui.", Cmd(C::Pmi(13))),
                it("pmi_base", "Base", "Cotas a partir de uma base", "O primeiro ponto é a origem comum; cada ponto seguinte ganha uma cota empilhada. Enter conclui.", Cmd(C::Pmi(14))),
                it("pmi_feature", "Feature", "Chamada de feature 3D", "Clique numa face de furo, rosca, chanfro, filete ou dobra: o texto (4× Ø6,5 ▽12 · M8×1,25-6H, C2, R3, esp. 2) sai dos parâmetros da feature.", Cmd(C::Pmi(15))),
                it("pmi_arco", "Arco", "Comprimento de arco 3D", "Escolha o centro e as duas pontas do arco.", Cmd(C::Pmi(12))),
            ]),
            Family("pmi_anotacao", vec![
                it("pmi_nota", "Nota", "Nota com chamada", "Texto livre preso a um ponto do modelo.", Cmd(C::Pmi(4))),
                it("pmi_rugosidade", "Rugosidade", "Símbolo de rugosidade", "Ra e processo de fabricação na face escolhida.", Cmd(C::Pmi(5))),
                it("pmi_solda", "Solda", "Símbolo de solda ISO 2553", "Símbolo completo na junta escolhida: lado da seta/outro lado/dois lados, medida, comprimento, acabamento, todo o contorno, solda de campo e processo na cauda.", Cmd(C::Pmi(6))),
            ]),
            Family("pmi_gdt", vec![
                it("pmi_referencia", "Referência", "Referência (datum)", "Letra de referência na face escolhida.", Cmd(C::Pmi(7))),
                it("pmi_tolerancia", "Tolerância", "Tolerância geométrica", "Quadro ISO 1101: característica, tolerância (zona Ø, modificadores Ⓜ Ⓛ Ⓟ…), referências e quadro composto.", Cmd(C::Pmi(8))),
            ]),
            One(it("pmi_empilhamento", "Empilhamento", "Empilhamento de tolerâncias", "Escolha as cotas da cadeia (Ctrl+clique) e abra: pior caso, RSS e Monte Carlo do resultado, com a contribuição de cada cota. Tolerâncias ± ou classe ISO 286; cotas de referência e teóricas ficam fora.", Cmd(C::Pmi(23)))),
            Family("pmi_captura", vec![
                it("pmi_captura", "Captura", "Criar captura", "Guarda a câmera e as anotações visíveis agora como uma captura numerada (Captura 1, 2, 3…). Vira uma etapa do detalhamento no visualizador web. F2 renomeia.", Cmd(C::Pmi(21))),
                it("pmi_captura_modelo", "Captura + modelo", "Criar captura com a visibilidade do modelo", "Como a captura simples, e guarda também o que está oculto no modelo (recursos, coletores, referências ou componentes).", Cmd(C::Pmi(22))),
            ]),
            Family("pmi_legenda", vec![
                it("pmi_legenda", "Legenda 3D", "Legenda (carimbo) 3D", "Quadro com os dados da peça preenchidos sozinhos: nome, código, descrição, material, massa, data… (modelo editável).", Cmd(C::Pmi(9))),
                it("pmi_baloes", "Balões", "Balões automáticos (montagem)", "Um balão 3D por componente com o número fixo da lista de peças; refaz os balões anteriores.", Cmd(C::Pmi(10))),
            ]),
        ],
        // o arame 3D de apoio vem das Referências da bancada (B436)
        Group::Estrutural => vec![
            One(it("st_membro", "Membro", "Membro estrutural", "Perfil ao longo das linhas selecionadas (arame 3D): família, medida, ancoragem, rotação, deslocamentos e cantos.", Cmd(C::StMember))),
            One(it("st_biblioteca", "Biblioteca", "Biblioteca de perfis", "Cadastre famílias de perfis padronizados (tamanhos, ancoragem e rotação padrão).", Cmd(C::StLibrary))),
            One(it("st_escada", "Escada", "Escada e guarda-corpo", "Gera escada de degraus, descansos e guarda-corpo de plataforma por parâmetros e confere os itens do Anexo III da NR-12.", Cmd(C::StAcesso))),
            One(it("st_tubulacao", "Tubulação", "Tubulação e chicote", "Rota de tubo dobrado por pontos com tabela de dobras, conexões, isométrico em folha, chicote com prancha achatada e molde de rasgo para a oficina.", Cmd(C::Tubulacao))),
        ],
        Group::StLigacoes => vec![
            One(it("st_assistente", "Ligações", "Assistente de ligações", "Placa de base com chumbadores, emenda, placa de topo, cantoneira ou dobradiça, presas aos membros, com parafusos, porcas, arruelas e solda.", Cmd(C::StLigacao))),
            Family("st_ligacao", vec![
                it("st_placa", "Placa", "Placa de extremidade", "Fecha a ponta do membro mais perto do vértice selecionado (base de fixação).", Cmd(C::StPlate)),
                it("st_reforco", "Reforço", "Chapa de reforço", "Chapa triangular ou com chanfro de alívio no encontro de dois membros.", Cmd(C::StGusset)),
            ]),
            One(it("st_canto_meia", "Cantos", "Cantos da estrutura", "Lista os cantos onde os membros se encontram, realça cada um no 3D, troca o tratamento e quem continua, e agrupa cantos iguais.", Cmd(C::StCorners))),
        ],
        Group::StSolda => vec![
            One(it("st_solda", "Cordão de solda", "Cordão de solda por faces", "Cordão entre dois conjuntos de faces: cosmético (alimenta o símbolo do desenho) ou sólido, contínuo ou intermitente.", Cmd(C::StWeld))),
        ],
        Group::StSaidas => vec![
            One(it("st_corte", "Lista de corte", "Lista de corte", "Comprimento, quantidade e barras de matéria-prima (emendas) de cada perfil.", Cmd(C::StCutList))),
            One(it("st_montagem", "Gerar montagem", "Gerar montagem da estrutura", "Uma peça por grupo de peças iguais e uma montagem com as instâncias posicionadas, na pasta da peça (gerar de novo atualiza).", Cmd(C::StAssembly))),
        ],
        Group::Cinematica => {
            let j = |icon, name, brief, adv, k: u8| it(icon, name, brief, adv, Cmd(C::AsmJoint(k)));
            vec![
                Family("junta", vec![
                    j("junta_revolucao", "Revolução", "Junta de revolução", "Gira em torno de um eixo (escolha os dois eixos/faces cilíndricas). Recebe comando de ângulo.", 0),
                    j("junta_prismatica", "Prismática", "Junta prismática", "Desliza ao longo de um trilho (eixos/arestas retas). Recebe comando de curso.", 1),
                    j("junta_cilindrica", "Cilíndrica", "Junta cilíndrica", "Gira e desliza no mesmo eixo.", 2),
                    j("junta_parafuso", "Parafuso", "Junta de parafuso", "Rotação e avanço ligados pelo passo.", 3),
                    j("junta_esferica", "Esférica", "Junta esférica", "Três rotações livres no ponto (escolha dois vértices/pontos).", 4),
                    j("junta_planar", "Planar", "Junta planar", "Duas translações e uma rotação sobre o plano (duas faces planas).", 5),
                    j("junta_rigida", "Rígida", "Junta rígida", "Sem graus de liberdade entre as duas peças.", 6),
                    j("junta_ponto_curva", "Ponto em curva", "Junta ponto em curva", "O vértice da segunda peça segue a aresta (trajetória) da primeira.", 7),
                    j("junta_came", "Came", "Junta de came", "Aresta do perfil do came e depois o seguidor (vértice ou aresta circular do rolete): o seguidor fica encostado no perfil.", 8),
                ]),
                One(it("mec_auto", "Do conjunto", "Mecanismo a partir das restrições", "Converte as restrições de cada par de peças em juntas equivalentes (eixo + face = revolução…).", Cmd(C::AsmAutoJoints))),
                One(it("exibicao", "Exibição", "Estados de exibição, explosão e animação", "Salve o que aparece (cores, ocultos, explosão, câmera), exploda a montagem e anime por quadros-chave — os estados alimentam o detalhamento.", Cmd(C::AsmDisplay))),
                One(it("mec_simular", "Simular", "Simulação cinemática", "Comandos por cursor ou por leis no tempo (t), quadros, velocidade e aceleração; análise de graus de liberdade.", Cmd(C::AsmSimulate))),
                One(it("mec_varrido", "Folga e envelope", "Folga ao longo do curso e envelope do movimento", "Percorre uma junta e mostra a menor folga em cada posição: clique no gráfico para levar o mecanismo até lá. Também une as posições num corpo leve, o espaço que o mecanismo ocupa.", Cmd(C::AsmVarrido))),
                One(it("mec_barras", "Mecanismo de barras", "Mecanismo de quatro ou cinco barras", "Diga quanto a saída precisa balançar: o programa sorteia milhares de proporções, mostra a estatística e as melhores, mexe a escolhida no 3D e cria as peças com olhais, pinos e juntas.", Cmd(C::AsmBarras))),
            ]
        }
        // B505: Ponto, Linha, Plano e Curva com os tipos no painel; interseção e projeção à parte
        Group::Wireframe => {
            let el = crate::elementos::entrada_do_elemento;
            let op = crate::elementos::entrada_da_operacao;
            vec![el("el_ponto"), el("el_linha"), el("el_plano"), el("el_curva"), op("op_intersecao"), op("op_projecao")]
        }
        Group::Superficies => {
            let g = |k: GeoKind| {
                let (i, n, b, a) = k.info();
                it(i, n, b, a, Cmd(C::Geo(k)))
            };
            vec![crate::elementos::entrada_do_elemento("el_superficie"), Family("sup_filete", vec![g(GeoKind::SurfFilletSS), g(GeoKind::SurfEdgeFillet)])]
        }
        Group::Operacoes => {
            let g = |k: GeoKind| {
                let (i, n, b, a) = k.info();
                it(i, n, b, a, Cmd(C::Geo(k)))
            };
            let op = crate::elementos::entrada_da_operacao;
            vec![
                op("op_juntar"),
                One(g(GeoKind::OpCut)),
                op("op_extrair"),
                Family("op_desmontar", vec![g(GeoKind::OpUntrim), g(GeoKind::OpPart)]),
                One(g(GeoKind::OpExtrapolate)),
                Family("xf", vec![g(GeoKind::XfTranslate), g(GeoKind::XfRotate), g(GeoKind::XfMirror), g(GeoKind::XfScale)]),
            ]
        }
        Group::FormaLivre => vec![
            One(it("forma_caixa", "Caixa de forma", "Caixa com nós: arraste no plano", "Clique no plano e arraste o tamanho. Nasce uma gaiola de 2 por 2 por 2 faces, com a superfície lisa por dentro; depois é só clicar num nó e puxar.", Cmd(C::Forma(PrimitivaForma::Caixa)))),
            One(it("forma_esfera", "Esfera de forma", "Esfera de quadriláteros", "Arraste o diâmetro no plano. Tem oito nós de valência 3, sem polos.", Cmd(C::Forma(PrimitivaForma::Esfera)))),
            One(it("forma_cilindro", "Cilindro de forma", "Cilindro com tampas", "Arraste o diâmetro no plano. Oito lados e dois andares para puxar.", Cmd(C::Forma(PrimitivaForma::Cilindro)))),
            One(it("forma_anel", "Anel de forma", "Anel (toro) com nós", "Arraste o diâmetro externo no plano. Oito lados em volta e quatro no tubo, todos os nós regulares: dá alças, argolas e aros.", Cmd(C::Forma(PrimitivaForma::Anel)))),
            One(it("forma_plano", "Plano de forma", "Folha aberta", "Arraste o retângulo no plano. A folha tem borda: vira superfície, não sólido.", Cmd(C::Forma(PrimitivaForma::Plano)))),
        ],
        Group::Hibrido => vec![
            One(it("hib_dividir", "Dividir corpo", "Dividir o sólido por superfície", "Corta o corpo com uma superfície, face ou plano e mantém um lado.", Cmd(C::SplitBody))),
            Family("hib_engrossar", vec![
                it("hib_engrossar", "Engrossar", "Engrossar superfície (Thick Surface / Thicken)", "Transforma a superfície em sólido com espessura para um ou dois lados.", Cmd(C::ThickSurface)),
                it("hib_fechar", "Fechar", "Fechar superfície (Close Surface / Stitch)", "Costura as superfícies e tampa as bordas para formar um sólido.", Cmd(C::CloseSurface)),
            ]),
            One(it("hib_costurar", "Costurar", "Costurar superfície no corpo", "Acrescenta o volume entre a superfície e o corpo, ou remove o lado escolhido.", Cmd(C::SewSurface))),
            One(it("hib_preencher", "Preencher", "Preencher fronteiras", "Sólido dos volumes fechados por superfícies, faces e planos; escolha as células que ficam de fora.", Cmd(C::BoundaryFill))),
        ],
        // B308: na ordem do trabalho: preparar, cortar, simular, gravar
        Group::CamPreparo => vec![One(it("cam_preparo", "Preparação", "Preparar a usinagem", "Mostra o bloco bruto em volta da peça. Escolha de que lado a ferramenta entra, a sobra do bloco, o zero e a máquina.", Cmd(C::Cam(A::Preparo))))],
        Group::CamOperacoes => vec![
            One(it("cam_facear", "Faceamento", "Facear o topo", "Alisa o topo do bloco em faixas, até a altura da peça. Costuma ser a primeira operação.", Cmd(C::Cam(A::Facear)))),
            One(it("cam_contorno", "Contorno", "Contornar a peça", "Segue a borda da face escolhida com a fresa ao lado da linha: por fora na peça, por dentro nos recortes.", Cmd(C::Cam(A::Contorno)))),
            One(it("cam_bolsao", "Bolsão", "Esvaziar um bolsão", "Tira todo o material acima da face escolhida, sem tocar nas paredes nem nas ilhas.", Cmd(C::Cam(A::Bolsao)))),
            One(it("cam_furar", "Furação", "Furar com broca", "Fura no centro das paredes cilíndricas escolhidas, de uma vez ou subindo para quebrar o cavaco.", Cmd(C::Cam(A::Furar)))),
            One(it("cam_corte2d", "Corte 2D", "Cortar com laser ou plasma", "Corta o contorno e os furos da face escolhida, com desconto da largura do corte. Pede uma máquina de laser ou plasma.", Cmd(C::Cam(A::Corte2d)))),
            One(it("cam_superficie", "Superfície 3D", "Acabar superfície curva com ponta esférica", "Passa a fresa esférica em faixas paralelas que seguem a superfície. Você escolhe a altura dos riscos e o programa calcula a distância entre as faixas.", Cmd(C::Cam(A::Superficie)))),
            One(it("cam_tornear", "Torneamento", "Torneie um eixo: facear, desbastar, acabar, abrir canal e rosca", "Abre o painel do torno: barra, castanha, operações, simulação e G-code. Lê o contorno redondo da peça sozinho.", Cmd(C::Cam(A::Tornear)))),
        ],
        Group::CamSaida => vec![
            One(it("cam_simular", "Simular", "Simular a usinagem", "Mostra a ferramenta tirando o material passo a passo, marca as batidas e compara o resultado com a peça.", Cmd(C::Cam(A::Simular)))),
            One(it("cam_gcode", "G-code", "Conferir e gravar o G-code", "Lista os erros e avisos por operação e grava o arquivo da máquina quando não há erro grave.", Cmd(C::Cam(A::Gcode)))),
        ],
        Group::Malha => vec![
            Family("hib_malha", vec![
                it("hib_malha", "Malha", "Importar malha como corpo", "Traz STL, OBJ, PLY ou 3MF como corpo de malha, sem teto de triângulos e sem virar B-rep.", Cmd(C::MeshImport)),
                it("malha_reparar", "Reparar malha", "Reparar malha", "Solda vértices, separa não manifold, corrige normais e fecha furos do corpo de malha.", Cmd(C::Malha(crate::malha_ui::AcaoMalha::Reparar))),
                it("malha_decimar", "Decimar malha", "Decimar malha", "Reduz os triângulos do corpo de malha mantendo a forma.", Cmd(C::Malha(crate::malha_ui::AcaoMalha::Decimar))),
                it("malha_booleana", "Booleana de malha", "Booleana de malha", "Une, subtrai ou intersecta dois corpos fechados sem passar pelo B-rep.", Cmd(C::Malha(crate::malha_ui::AcaoMalha::Booleana))),
                it("malha_solido", "Malha para sólido", "Malha para sólido", "Transforma o corpo de malha em B-rep facetado, até 200 mil triângulos.", Cmd(C::Malha(crate::malha_ui::AcaoMalha::ParaBrep))),
                it("solido_malha", "Sólido para malha", "Sólido para malha", "Transforma o corpo B-rep do coletor em corpo de malha.", Cmd(C::Malha(crate::malha_ui::AcaoMalha::DeBrep))),
                it("impressao_mesa", "Impressão", "Preparar impressão", "Põe os corpos na mesa, confere se imprimem e grava 3MF ou STL.", Cmd(C::Impressao)),
            ]),
            One(it("reversa", "Engenharia reversa", "Tirar formas de uma peça medida", "Importa nuvem ou malha, limpa, alinha e separa em regiões. Cada região vira plano, cilindro, cone, esfera ou superfície livre, com o desvio medido.", Cmd(C::Reversa))),
            One(it("importar_arquivo", TEXTO_IMPORTAR.0, TEXTO_IMPORTAR.1, TEXTO_IMPORTAR.2, Cmd(C::ImportarArquivo))),
        ],
        Group::Analise => vec![
            // comandos que ficam na árvore, ao lado dos modos de exibição
            One(it("an_zebra", "Zebra", "Listras zebra (reflexo)", "Faixas de reflexo: onde elas quebram há só posição (G0); dobram = tangência (G1); contínuas = curvatura (G2).", Display(DisplayMode::Zebra))),
            One(it("an_curvatura", "Curvatura", "Mapa de curvatura", "Cor pela curvatura da superfície, do plano até o raio escolhido na escala; não muda com o zoom.", Display(DisplayMode::Curvatura))),
            One(it("an_inclinacao", "Inclinação", "Mapa de inclinação (saída)", "Cor de cada face pelo ângulo de saída para a direção de abertura: sem saída, justa, suficiente ou perpendicular.", Display(DisplayMode::Inclinacao))),
            One(it("an_isofotas", "Isofotas", "Isofotas (linhas de mesmo ângulo com a luz)", "Linhas onde a superfície faz o mesmo ângulo com uma luz fixa: curvas que se quebram ou se apertam mostram onde a suavidade falha.", Display(DisplayMode::Isofotas))),
            One(it("an_dfm", "Fabricação", "Análise de fabricação (DFM)", "Mede espessura, saliência, canto vivo, saída e undercut contra o perfil de um processo e realça as faces com problema.", Display(DisplayMode::Dfm))),
            One(geo_analise(GeoKind::AnConexao)),
            One(geo_analise(GeoKind::AnDesvio)),
            One(geo_analise(GeoKind::AnPente)),
            One(crate::medir_ui::item()),
            One(it("verificar", "Requisitos", "Verificar requisitos da peça", "Declare o que a peça precisa cumprir (massa, furos, folga, interferência, tamanho, parâmetro que chega na forma) e confira um a um, com o que foi medido.", Verificar)),
            One(it("molde", "Molde", "Separar a peça em cavidade e macho", "Põe um bloco em volta do corpo ativo, corta na linha de partição e cria duas metades: cavidade e macho. A peça cresce pela contração digitada e a soma dos volumes é conferida. A peça original não muda.", Cmd(C::Molde))),
            One(it("pl_regra", "Regra plástica", "Regra plástica da peça", "Espessura, saída e raio que casca, nervura, saída e os recursos de plástico seguem, vindos de uma biblioteca versionada; a árvore avisa quando um recurso sai da regra.", RegraPlastica)),
            One(it("custos", "Custos", "Custos da peça ou da montagem", "Conta aberta de material, corte, dobra, furo, barra e solda, com as quantidades tiradas do modelo 3D e os seus preços. O que falta aparece como pendente.", Custos)),
            One(it("an_sombreado", "Normal", "Voltar ao sombreado com arestas", "Sai da análise.", Display(DisplayMode::SombreadoArestas))),
        ],
        Group::SimEstudo => vec![
            One(it("sim_estudo", "Estudo", "Abrir o estudo da peça", "Abra o painel do estudo. Siga os passos de 1 a 6. O estudo fica guardado na peça.", Sim(S::Estudo))),
            One(it("sim_fixar", "Fixar", "Prender faces da peça", "Clique nas faces que não se movem. Confira o símbolo de apoio no 3D. Exemplo: a face encostada na parede.", Sim(S::Fixar))),
        ],
        Group::SimCarga => vec![
            One(it("sim_forca", "Força", "Empurrar ou puxar uma face", "Clique na face que recebe a força. Digite o valor em newtons. Escolha a direção e confira a seta no 3D.", Sim(S::Forca))),
            One(it("sim_pressao", "Pressão", "Pressão contra as faces", "Clique nas faces que recebem a pressão. Digite o valor em MPa. A pressão empurra sempre de frente para a face.", Sim(S::Pressao))),
            One(it("sim_peso", "Peso próprio", "Peso da própria peça", "Acrescente o peso ao estudo. Confira para que lado fica o chão. A densidade vem do material.", Sim(S::Peso))),
        ],
        Group::SimResultado => vec![
            One(it("sim_calcular", "Calcular", "Calcular tensão e deslocamento", "Confira se não falta nada em vermelho. Calcule e continue trabalhando. Leia o fator de segurança no painel.", Sim(S::Calcular))),
            One(it("sim_resultado", "Resultado", "Mostrar ou esconder o resultado no 3D", "Escolha tensão, deslocamento ou segurança. Compare a cor com a legenda. Anime para ver como a peça se mexe.", Sim(S::Resultado))),
        ],
        Group::Escoamento => vec![
            One(it("esc_estudo", "Escoamento", "Fluido em volta ou por dentro da peça", "Abra o painel e siga os passos de 1 a 5: fluido, entrada e saída, grade, calcular e resultado. Vale para fluido lento ou viscoso.", Esc(E::Estudo))),
            One(it("esc_calcular", "Calcular escoamento", "Calcular o caminho do fluido", "Confira se o Reynolds está na faixa. Calcule e continue trabalhando. Leia a força ou a queda de pressão no painel.", Esc(E::Calcular))),
            One(it("esc_resultado", "Linhas de corrente", "Mostrar ou esconder o fluido no 3D", "Siga as gotas pelas linhas. Troque a cor entre velocidade e pressão. Ligue o plano de corte para ver uma fatia.", Esc(E::Resultado))),
        ],
        Group::LamCamadas => vec![
            One(it("lam_molde", "Molde", "Superfície do molde e direção de 0°", "Clique a superfície em que a primeira camada encosta. Confira a seta do 0° no 3D e siga os passos do painel. O laminado fica guardado na peça.", Lam(L::Molde))),
            One(it("lam_camada", "Camada", "Acrescentar uma camada", "Entra depois da escolhida na lista, com o mesmo material. Ajuste o ângulo e o contorno. Exemplo: 45° só no reforço em volta de um furo.", Lam(L::Camada))),
        ],
        Group::LamConferir => vec![
            One(it("lam_corte", "Corte do laminado", "Ver as camadas em corte", "Corta o molde ao longo do 0° com a espessura aumentada. Veja onde o reforço começa e termina.", Lam(L::Corte))),
            One(it("lam_fibras", "Fibras", "Ver a direção das fibras", "Mostra a camada escolhida assentada no molde. Ligue o mapa de cisalhamento no painel para achar onde ela pode enrugar.", Lam(L::Fibras))),
        ],
        Group::LamSaida => vec![
            One(it("lam_livro", "Livro de camadas", "Ordem de laminação e cortes para imprimir", "Grava uma página com a ordem, os materiais, os ângulos, a massa e a figura de cada corte. O DXF de cada camada fica no painel.", Lam(L::Livro))),
            One(it("lam_solido", "Sólido do laminado", "Engrossar o molde com o laminado", "Cria um corpo com a espessura das camadas que cobrem o molde inteiro. Mudou o laminado? Use de novo para atualizar.", Lam(L::Solido))),
        ],
        Group::ErgManequim => vec![
            One(it("erg_manequim", "Manequim", "Pôr uma pessoa na montagem", "Escolha o tamanho e o lugar da pessoa. Confira o alcance com a pequena (P5) e o espaço com a grande (P95). Fica gravada na montagem, fora da lista de peças.", Erg(H::Manequim))),
            One(it("erg_postura", "Postura", "Mexer nas juntas do corpo", "Comece por uma postura pronta. Escolha a parte e mude o ângulo; cada junta para no limite do corpo. Exemplo: cotovelo a 90° na bancada.", Erg(H::Postura))),
            One(it("erg_alcance", "Alcance", "Prender as mãos num ponto da peça", "Clique onde a mão segura e o braço vai até lá. Mova a peça e a mão acompanha. Quando não chega, o painel diz quantos milímetros faltam.", Erg(H::Alcance))),
        ],
        Group::ErgAvaliar => vec![
            One(it("erg_conforto", "Mapa de conforto", "Pintar o corpo pelo conforto", "Verde é tranquilo, amarelo pede atenção e vermelho pede mudança. A cor muda enquanto você mexe no manequim ou na peça.", Erg(H::Conforto))),
            One(it("erg_avaliar", "Avaliar postura", "Notas RULA, REBA, OWAS e NIOSH", "Diga a carga, a pega e a repetição. Leia a nota de cada lado e abra os pontos para ver de onde ela vem. Não substitui laudo profissional.", Erg(H::Avaliar))),
        ],
        Group::ErgSaida => vec![
            One(it("erg_animar", "Sequência", "Posturas no tempo", "Guarde a postura em cada instante e toque a sequência. O gráfico mostra quando o conforto cai e quanto tempo cada parte passa no vermelho.", Erg(H::Animar))),
            One(it("erg_relatorio", "Relatório de ergonomia", "Página para imprimir", "Grava a figura da postura, as notas, o levantamento e o gráfico, com campos em branco para o profissional preencher.", Erg(H::Relatorio))),
        ],
        Group::Organizacao => vec![
            One(it("parametro", "Parâmetro", "Novo parâmetro", "Parâmetro global da peça (nome = expressão), usável em qualquer cota ou comando.", Cmd(C::Param))),
            One(it("pasta", "Pasta", "Nova pasta", "Organiza comandos na árvore; não muda a ordem de execução.", Cmd(C::Folder))),
            One(it("macro", "Macro", "Automação por macro", "Escreva e execute macros que criam a peça (parâmetros, sketches, extrusões, furos, padrões, laços).", Macros)),
            One(it("coletor", "Coletor", "Novo coletor de corpos", "Grupo de corpos independente; vira o ativo para os próximos comandos.", Cmd(C::Collector))),
        ],
        Group::Selecao => vec![
            One(it("sel_filtro", "Limpar", "Limpar seleção  (Esc)", "Desmarca faces, arestas e vértices selecionados na viewport.", ClearPicks)),
            Family("sel_caixa", vec![
                it("sel_clique", "Clique", "Seleção por clique (Ctrl + arrastar = caixa)", "Clique seleciona; Shift/Ctrl somam. Ctrl + arrastar faz caixa: da esquerda para a direita só o que está inteiro dentro, da direita para a esquerda o que toca.", SelMode(0)),
                it("sel_caixa_janela", "Janela", "Caixa janela (inteiro dentro)", "Arrastar com o esquerdo faz a caixa: entra só o que está inteiramente dentro. Shift soma à seleção.", SelMode(1)),
                it("sel_caixa_cruzada", "Cruzada", "Caixa cruzada (parcialmente dentro)", "Arrastar com o esquerdo faz a caixa: entra tudo o que toca a caixa. Shift soma à seleção.", SelMode(2)),
                it("sel_caixa_auto", "Automática", "Caixa pela direção", "Arrastar com o esquerdo faz a caixa: para a direita = janela, para a esquerda = cruzada.", SelMode(3)),
            ]),
        ],
        // B506: barra de vistas no padrão da referência (R4.1), na ordem de `ORDEM_VISTAS`
        Group::Vista => vec![
            One(it("ajustar", "Enquadrar tudo", "Enquadrar tudo  (F)", "Ajusta o zoom para caber todo o modelo visível; ocultos, origem e rótulos não contam.", Fit)),
            One(it("zoom_selecao", "Zoom na seleção", "Zoom na seleção", "Enquadra só o que está selecionado (faces, arestas, corpos ou elementos).", ZoomSelecao)),
            One(it("vista_normal", "Vista normal", "Vista normal à seleção  (N)", "Olha de frente para a face, o plano ou o sketch selecionado. Sem seleção, para o plano de trabalho ativo.", Normal)),
            Family("vistas", vec![
                it("vista_iso", "Iso", "Vista isométrica  (Ctrl+7)", "Leva a câmera à vista isométrica. Clique de novo para girar entre as oito direções isométricas.", IsoCiclica),
                it("vista_frente", "Frente", "Vista frontal  (Ctrl+1)", "Leva a câmera a olhar a peça de frente.", View(-1.5708, 0.0)),
                it("vista_tras", "Trás", "Vista posterior", "Leva a câmera a olhar a peça por trás.", View(1.5708, 0.0)),
                it("vista_esquerda", "Esquerda", "Vista lateral esquerda", "Leva a câmera a olhar a peça pelo lado esquerdo.", View(3.14159, 0.0)),
                it("vista_direita", "Direita", "Vista lateral direita  (Ctrl+3)", "Leva a câmera a olhar a peça pelo lado direito.", View(0.0, 0.0)),
                it("vista_topo", "Topo", "Vista superior  (Ctrl+5)", "Leva a câmera a olhar a peça de cima.", View(-1.5708, 1.5706)),
                it("vista_base", "Base", "Vista inferior", "Leva a câmera a olhar a peça por baixo.", View(-1.5708, -1.5706)),
            ]),
            One(it("estilo", "Estilo", "Estilo de exibição", "Sombreado, sombreado com arestas, arestas ocultas, aramado ou com material.", EstiloMenu)),
            One(it("ocultar", "Ocultar/mostrar", "Ocultar ou mostrar a seleção  (H)", "Esconde o que está selecionado; com o oculto selecionado, mostra de novo. O modelo não muda.", OcultarMostrar)),
            One(it("ocultos", "Trocar espaço", "Trocar o espaço visível  (Shift+H)", "Mostra só os itens ocultos, para trazer de volta o que precisar. Clique de novo para voltar. Nada é apagado.", HiddenEnv)),
            One(it("aparencia", "Material", "Aplicar material", "Aplica um material pronto (cor e acabamento) à seleção: faces, comandos, corpos e superfícies.", MaterialMenu)),
            One(it("origem", "Origem", "Mostrar ou esconder a origem  (Alt+O)", "Liga ou desliga os três planos e os eixos da origem de uma vez. A escolha fica gravada no arquivo; esconder não apaga nada.", Origem)),
            One(it("corte3d", "Corte 3D", "Corte 3D da vista  (Shift+X)", "Corta a peça ou a montagem por um plano arrastável, com a face tampada e hachurada, para ver e medir por dentro. A geometria não muda.", Corte3d)),
            One(it("ortho", "Ortogonal", "Projeção ortogonal  (O)", "Perspectiva ou projeção ortogonal (ideal para sketches).", Ortho)),
            One(it("render", "Render", "Render: imagem e filme", "Fotografa e filma a peça ou a montagem com luz de estúdio, materiais físicos e câmera. Sai em PNG, JPEG, GIF ou MP4.", Cmd(C::Render))),
        ],
        // B520: o pincel de aparência abre a barra; os campos vêm de `propriedades_graficas::barra`
        Group::Propriedades => vec![One(it("pincel_aparencia", "Pincel", "Pincel de aparência", "Copia a aparência de um elemento para outros: clique no pincel, no elemento de origem e depois nos destinos. Duplo clique no pincel o mantém ligado; Esc desliga.", Pincel(false)))],
        Group::SkCriacao => vec![
            One(tool(Tool::Line)),
            One(tool(Tool::Spline)),
            Family("sk_ret", vec![tool(Tool::Rect), tool(Tool::RectCenter), tool(Tool::Rect3), tool(Tool::Parallelogram)]),
            Family("sk_circ", vec![tool(Tool::Circle), tool(Tool::Circle3), tool(Tool::CircleTan3), tool(Tool::Ellipse)]),
            Family("sk_arco", vec![tool(Tool::Arc3), tool(Tool::ArcCenter)]),
            Family("sk_formas", vec![tool(Tool::Slot), tool(Tool::Polygon)]),
            One(tool(Tool::Point)),
        ],
        Group::SkTransformar => vec![
            Family("sk_mover", vec![tool(Tool::Move), tool(Tool::Copy), tool(Tool::Rotate), tool(Tool::Scale)]),
            Family("sk_padrao", vec![tool(Tool::PatLinear), tool(Tool::PatCircular)]),
            One(tool(Tool::Mirror)),
            One(tool(Tool::Offset)),
            Family("sk_filete", vec![tool(Tool::Fillet), tool(Tool::Chamfer)]),
            Family("sk_aparar", vec![tool(Tool::Trim), tool(Tool::Extend), tool(Tool::Split)]),
            Family("sk_projetar", vec![tool(Tool::Convert), tool(Tool::Intersect)]),
            One(it("sk_converter", "Construção", "Converter seleção ↔ construção", "Transforma as curvas selecionadas em geometria de construção (tracejada) ou de volta em geometria normal.", SkToggleConstruction)),
        ],
        Group::SkCotagem => vec![Family("sk_cota", vec![
            tool(Tool::Dimension),
            tool(Tool::DimH),
            tool(Tool::DimV),
            tool(Tool::DimAngle),
            tool(Tool::DimRadius),
            tool(Tool::DimDiameter),
        ])],
        Group::SkRestricoes => vec![
            Family("r_coinc", vec![tool(Tool::Constr(CKind::Coincident)), tool(Tool::Constr(CKind::Midpoint)), tool(Tool::Constr(CKind::Fixed))]),
            Family("r_hv", vec![tool(Tool::Constr(CKind::Horizontal)), tool(Tool::Constr(CKind::Vertical))]),
            Family("r_par", vec![tool(Tool::Constr(CKind::Parallel)), tool(Tool::Constr(CKind::Collinear)), tool(Tool::Constr(CKind::Perpendicular))]),
            Family("r_tan", vec![tool(Tool::Constr(CKind::Tangent)), tool(Tool::Constr(CKind::Concentric))]),
            One(tool(Tool::Constr(CKind::Equal))),
            One(tool(Tool::Constr(CKind::Symmetric))),
        ],
        Group::SkFerramentas => vec![
            One(tool(Tool::Select)),
            One(it("sk_checar", "Checar", "Checar contornos", "Destaca pontas abertas, pontos sobrepostos e conta os perfis fechados.", SkCheck)),
            One(it("sk_construcao", "Modo constr.", "Desenhar como construção  (X)", "As próximas curvas serão de construção.", SkConstruction)),
            One(it("sk_grade", "Grade", "Grade  (G)", "Mostra/oculta a grade do plano.", SkGrid)),
            One(it("sk_snap", "Snaps", "Snaps", "Atrai o cursor para pontos, origem e grade.", SkSnap)),
            One(it("sk_auto_restricao", "Auto restr.", "Restrições automáticas", "H/V em linhas quase alinhadas e coincidência ao clicar em pontos existentes.", SkAutoConstraints)),
            One(it("sk_auto_cota", "Auto cotas", "Cotas automáticas", "Cada forma criada recebe suas cotas.", SkAutoDims)),
            One(it("sk_concluir", "Concluir", "Concluir sketch  (Esc)", "Sai do modo sketch.", SkFinish)),
        ],
    }
}

/// Estado necessário para marcar botões selecionados.
pub struct ToolState {
    pub hidden_env: bool,
    /// B526: a origem está escondida (o botão fica apertado)
    pub origem_oculta: bool,
    pub sketch_tool: Option<Tool>,
    pub construction: bool,
    pub check: bool,
    /// a chapa aberta está planificada (aceso o botão Planificar)
    pub chapa_plana: bool,
    /// B441: o que o documento tem, para dizer o passo que falta a cada comando
    pub ctx: crate::proximo::Contexto,
    /// B506: valores gráficos da seleção, para a barra de propriedades e o menu de material
    pub grafico: crate::propriedades_graficas::Estado,
    /// B520: o pincel de aparência está ligado
    pub pincel: crate::pincel_aparencia::Modo,
    /// B554: o comando ou a ferramenta de sketch preso por duplo clique
    pub preso: Option<crate::preso::Alvo>,
    /// B608: o comando aberto agora (o botão dele fica aceso)
    pub comando: Option<Cmd>,
}

/// Nome por extenso da ferramenta de desenho `i` (título do painel e instrução na folha).
pub fn nome_do_desenho(i: u8) -> Option<&'static str> {
    Group::ALL.into_iter().flat_map(entries).flat_map(|e| match e {
        Entry::One(x) => vec![x],
        Entry::Family(_, v) => v,
    }).find(|x| x.act == Act::Cmd(Cmd::Dwg(i))).map(|x| x.brief)
}

fn is_selected(a: Act, s: &Settings, st: &ToolState) -> bool {
    match a {
        Act::Ortho => s.ortho,
        Act::SkTool(t) => st.sketch_tool == Some(t),
        Act::SkConstruction => st.construction,
        Act::SkCheck => st.check,
        Act::SkGrid => s.grid,
        Act::SkSnap => s.snaps,
        Act::SkAutoConstraints => s.auto_constraints,
        Act::SkAutoDims => s.auto_dims,
        Act::HiddenEnv => st.hidden_env,
        Act::Origem => st.origem_oculta,
        Act::Corte3d => crate::corte3d::aberto(),
        Act::Display(m) => s.display == m,
        Act::Verificar => crate::verificar_ui::aberto(),
        Act::Sim(crate::simulacao_ui::AcaoSim::Estudo) => crate::simulacao_ui::aberto(),
        Act::Sim(crate::simulacao_ui::AcaoSim::Resultado) => crate::simulacao_ui::mostrando(),
        Act::Esc(crate::escoamento_ui::AcaoEsc::Estudo) => crate::escoamento_ui::aberto(),
        Act::Esc(crate::escoamento_ui::AcaoEsc::Resultado) => crate::escoamento_ui::mostrando(),
        Act::Lam(crate::compositos_ui::AcaoLam::Molde) => crate::compositos_ui::aberto(),
        Act::Lam(crate::compositos_ui::AcaoLam::Corte) => crate::compositos_ui::no_corte(),
        Act::Lam(crate::compositos_ui::AcaoLam::Fibras) => crate::compositos_ui::nas_fibras(),
        Act::Erg(crate::ergonomia_ui::AcaoErg::Manequim) => crate::ergonomia_ui::aberto(),
        Act::Erg(crate::ergonomia_ui::AcaoErg::Conforto) => crate::ergonomia_ui::mapa_ligado(),
        Act::RegraPlastica => crate::plastico_ui::aberto(),
        Act::Custos => crate::custos_ui::aberto(),
        Act::Instrucoes => crate::asm_instrucoes::aberto(),
        Act::Cmd(Cmd::SmUnfold) => st.chapa_plana,
        Act::Cmd(c) => st.comando == Some(c),
        _ => false,
    }
}

/// B359: a setinha das variações é um triângulo desenhado, proporcional ao ícone (cerca de um quarto
/// do lado) e centrado nele. Antes era o glifo ▾ de 11 pt num botão de 30 px de altura, que ficava
/// colado no alto e parecia solto. A área de clique continua a altura inteira do botão.
fn seta_da_familia(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (area, resp) = ui.allocate_exact_size(egui::vec2(12., size + 6.), egui::Sense::click());
    // B321: anel de foco quando o Tab chega aqui
    let resp = crate::teclado::anel(ui, resp);
    let v = ui.visuals();
    if resp.hovered() {
        ui.painter().rect_filled(area.shrink2(egui::vec2(1., 3.)), 4., v.widgets.hovered.weak_bg_fill);
    }
    let cor = if resp.hovered() { v.text_color() } else { v.weak_text_color() };
    let (c, l) = (egui::pos2(area.center().x, area.top() + 3. + size / 2.), (size * 0.12).clamp(2.5, 4.));
    ui.painter().add(egui::Shape::convex_polygon(vec![c + egui::vec2(-l, -l * 0.5), c + egui::vec2(l, -l * 0.5), c + egui::vec2(0., l * 0.75)], cor, egui::Stroke::NONE));
    resp
}

/// Mostra um grupo; devolve as ações clicadas.
/// Índice do bloco desenhado nesta passada (alterna as cores do tema); zerado a cada quadro.

/// Cores do tema dos menus: (fundo par, fundo ímpar, destaque do nome do grupo).
pub fn theme_colors(theme: u8, dark: bool) -> Option<(egui::Color32, egui::Color32, egui::Color32)> {
    use egui::Color32 as C;
    if theme == 4 {
        return crate::theme::bands();
    }
    Some(match (theme, dark) {
        (1, true) => (C::from_rgb(28, 30, 34), C::from_rgb(44, 47, 54), C::from_rgb(170, 176, 188)),
        (1, false) => (C::from_rgb(226, 229, 234), C::from_rgb(240, 242, 246), C::from_rgb(70, 76, 88)),
        (2, true) => (C::from_rgb(26, 22, 24), C::from_rgb(52, 22, 28), C::from_rgb(228, 76, 76)),
        (2, false) => (C::from_rgb(244, 234, 234), C::from_rgb(232, 210, 212), C::from_rgb(170, 30, 36)),
        (3, true) => (C::from_rgb(20, 28, 42), C::from_rgb(30, 44, 68), C::from_rgb(100, 170, 255)),
        (3, false) => (C::from_rgb(226, 236, 250), C::from_rgb(240, 245, 252), C::from_rgb(30, 90, 190)),
        _ => return None,
    })
}

/// Como um grupo de comandos se apresenta (B434).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Forma {
    /// bloco com rótulos e o nome do grupo embaixo: só dentro do menu "Mais"
    Bloco,
    /// barra de recursos da direita: só ícones, em uma ou duas colunas
    Coluna,
    /// barra de baixo (vista e seleção): só ícones pequenos, em fila
    Linha,
    /// barra do topo ou de baixo encaixada pela pessoa (B502): ícones do tamanho da coluna, em fila
    Fila,
}

/// Lado do ícone na barra de recursos da direita.
pub fn tamanho_na_coluna(s: &Settings) -> f32 {
    s.icon_size.clamp(18., 28.)
}

/// Lado do ícone na barra de baixo.
pub const TAMANHO_NA_LINHA: f32 = 18.;

/// Largura da seta que abre as variações de uma família.
const SETA: f32 = 12.;

/// Espaço que cada comando ocupa na barra da direita: o botão e a faixa da seta da família.
pub fn celula(tam: f32) -> egui::Vec2 {
    egui::vec2(tam + 10. + SETA + 2., tam + 6. + 2.)
}

/// Uma coluna quando os comandos cabem na altura; duas quando não cabem (Superfícies). Passando de
/// duas, a barra rola.
pub fn colunas_para(comandos: usize, grupos: usize, altura: f32, celula_h: f32) -> usize {
    let precisa = comandos as f32 * celula_h + grupos as f32 * 8.;
    if precisa <= altura { 1 } else { 2 }
}

/// Entradas do grupo como aparecem na barra (B436): as restrições do sketch viram um botão só, com
/// todas as restrições na seta (menu pequeno); os demais grupos ficam como estão.
pub fn entradas_na_barra(g: Group, s: &Settings) -> Vec<Entry> {
    let list = custom_entries(g, s);
    if g != Group::SkRestricoes {
        return list;
    }
    let itens: Vec<Item> = list
        .into_iter()
        .flat_map(|e| match e {
            Entry::One(i) => vec![i],
            Entry::Family(_, v) => v,
        })
        .collect();
    if itens.is_empty() { vec![] } else { vec![Entry::Family("sk_restricoes", itens)] }
}

pub fn show_group(ui: &mut egui::Ui, g: Group, s: &mut Settings, st: &ToolState, forma: Forma) -> Vec<Act> {
    show_group_com(ui, g, s, st, forma, forma != Forma::Bloco)
}

/// Como `show_group`, escolhendo se a barra tem alça (a flutuante tem a alça no cabeçalho).
pub fn show_group_com(ui: &mut egui::Ui, g: Group, s: &mut Settings, st: &ToolState, forma: Forma, alca: bool) -> Vec<Act> {
    let list = if forma == Forma::Bloco { custom_entries(g, s) } else { entradas_na_barra(g, s) };
    show_block(ui, Some(g), alca.then_some(Barra::Grupo(g)), s.nome_do_grupo(g), list, s, st, forma)
}

/// Lado da alça das barras (B502, R1.1).
pub const ALCA: f32 = 8.;

/// Alça da barra: três pontos na cor fraca do tema. Arrastar solta a barra (o egui só começa o arraste
/// depois de alguns pixels, então um clique não a solta). Devolve se o arraste começou agora.
pub fn alca(ui: &mut egui::Ui, tam: egui::Vec2, vertical: bool, nome: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(tam, egui::Sense::drag());
    if ui.is_rect_visible(r) {
        let cor = if resp.hovered() || resp.dragged() { crate::theme::accent(ui.visuals()) } else { ui.visuals().weak_text_color() };
        for k in [-1., 0., 1.] {
            let d = if vertical { egui::vec2(0., k * 4.5) } else { egui::vec2(k * 4.5, 0.) };
            ui.painter().circle_filled(r.center() + d, 1.5, cor);
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let resp = resp.on_hover_text(format!("{nome}\n{}", tr("Arraste para soltar a barra; solte numa borda para encaixar.")));
    resp.drag_started()
}

fn show_block(ui: &mut egui::Ui, g: Option<Group>, barra: Option<Barra>, title: String, list: Vec<Entry>, s: &mut Settings, st: &ToolState, forma: Forma) -> Vec<Act> {
    let mut soltar = false;
    let mut acts = vec![];
    let size = match forma {
        Forma::Bloco => s.icon_size,
        Forma::Coluna => tamanho_na_coluna(s),
        Forma::Linha => TAMANHO_NA_LINHA,
        Forma::Fila => tamanho_na_coluna(s),
    };
    let labels = s.show_labels && forma == Forma::Bloco;
    let mut body = |ui: &mut egui::Ui| {
        for e in list.clone() {
            let chave = entry_key(&e);
            match e {
                Entry::One(i) if i.act == Act::EstiloMenu => {
                    let r = tool_button(ui, i.icon, i.name, size, labels, false, i.brief, i.advanced);
                    let mut menu = egui::Popup::menu(&r);
                    if crate::app::catalogo::abrir_menu(i.icon) {
                        menu = menu.open(true);
                    }
                    menu.show(|ui| {
                        for m in DisplayMode::ALL.into_iter().filter(|m| !m.e_analise()) {
                            ui.radio_value(&mut s.display, m, m.label());
                        }
                        ui.separator();
                        ui.checkbox(&mut s.edges_in_render, tr("arestas no semi-renderizado"));
                        ui.checkbox(&mut s.tangent_edges, tr("arestas de tangência (fim dos raios)"));
                    });
                }
                Entry::One(i) if matches!(i.act, Act::Pincel(_)) => {
                    // clique liga ou desliga; duplo clique mantém ligado para vários destinos (B520)
                    let r = tool_button(ui, i.icon, i.name, size, labels, st.pincel.ativo(), i.brief, i.advanced);
                    if r.double_clicked() {
                        acts.push(Act::Pincel(true));
                    } else if r.clicked() {
                        acts.push(Act::Pincel(false));
                    }
                }
                Entry::One(i) if i.act == Act::MaterialMenu => {
                    let pode = st.grafico.material.aplica();
                    let r = tool_button(ui, i.icon, i.name, size, labels, false, i.brief, i.advanced);
                    let mut menu = egui::Popup::menu(&r);
                    if crate::app::catalogo::abrir_menu(i.icon) {
                        menu = menu.open(true);
                    }
                    menu.show(|ui| {
                        if !pode {
                            ui.label(RichText::new(tr("Selecione faces, comandos, corpos ou superfícies para aplicar o material.")).weak().small());
                        }
                        ui.add_enabled_ui(pode, |ui| {
                            for (k, (n, _)) in fenkra_core::APPEARANCE_PRESETS.iter().enumerate() {
                                if ui.selectable_label(st.grafico.material.um().is_some_and(|x| x == n), tr(n)).clicked() {
                                    acts.push(Act::Grafico(crate::propriedades_graficas::Mudanca::Material(k)));
                                    ui.close();
                                }
                            }
                        });
                    });
                }
                Entry::One(i) => {
                    let r = tool_button(ui, i.icon, i.name, size, labels, is_selected(i.act, s, st), i.brief, i.advanced);
                    let r = crate::preso::marcar(ui, r, crate::preso::alvo_de(i.act).is_some_and(|a| st.preso == Some(a)));
                    crate::app::menu_do_comando(&r, s, &chave, g, &title, &mut acts);
                    // B441: sem o passo anterior, o botão esmaece e o clique explica o que falta
                    crate::proximo::clique(ui, &r, i.act, &st.ctx, &mut acts);
                    // na coluna, o comando sem variações guarda o lugar da seta: os ícones ficam alinhados
                    if forma == Forma::Coluna {
                        ui.allocate_exact_size(egui::vec2(SETA, size + 6.), egui::Sense::hover());
                    }
                }
                Entry::Family(key, items) if crate::elementos::e_elemento(key) => {
                    // B505: um botão por elemento, sem seta; o tipo é escolhido no painel e o botão
                    // abre o último tipo usado
                    let cur = s.family(key).min(items.len() - 1);
                    let el = crate::elementos::elemento(key).expect("elemento");
                    let atual = tr(items[cur].name);
                    let passos = format!("{}
{} {atual}.", tr(el.passos), tr("Tipo da próxima vez:"));
                    let r = tool_button(ui, el.icone, el.nome, size, labels, items.iter().any(|x| is_selected(x.act, s, st)), el.frase, &passos);
                    let icones: Vec<&str> = items.iter().map(|x| x.icon).collect();
                    let r = crate::preso::marcar(ui, r, crate::preso::alvo_de(items[cur].act).is_some_and(|a| st.preso == Some(a)));
                    crate::curso_ui::destaque_em_familia(ui, r.rect, &icones, el.icone);
                    crate::app::menu_do_comando(&r, s, &chave, g, &title, &mut acts);
                    crate::proximo::clique(ui, &r, items[cur].act, &st.ctx, &mut acts);
                    if forma == Forma::Coluna {
                        ui.allocate_exact_size(egui::vec2(SETA, size + 6.), egui::Sense::hover());
                    }
                }
                Entry::Family(key, items) => {
                    let cur = s.family(key).min(items.len() - 1);
                    let i = items[cur];
                    let any_sel = items.iter().any(|x| is_selected(x.act, s, st));
                    let sel = is_selected(i.act, s, st) || any_sel;
                    let r = tool_button(ui, i.icon, i.name, size, labels, sel, i.brief, i.advanced);
                    let icones: Vec<&str> = items.iter().map(|x| x.icon).collect();
                    let r = crate::preso::marcar(ui, r, crate::preso::alvo_de(i.act).is_some_and(|a| st.preso == Some(a)));
                    crate::curso_ui::destaque_em_familia(ui, r.rect, &icones, i.icon);
                    crate::app::menu_do_comando(&r, s, &chave, g, &title, &mut acts);
                    crate::proximo::clique(ui, &r, i.act, &st.ctx, &mut acts);
                    // setinha: abre as variações da família
                    let arrow = seta_da_familia(ui, size).on_hover_text(tr("variações"));
                    let mut menu = egui::Popup::menu(&arrow);
                    if crate::app::catalogo::abrir_menu(key) {
                        menu = menu.open(true);
                    }
                    menu.show(|ui| {
                        for (k, v) in items.iter().enumerate() {
                            let r = ui.horizontal(|ui| {
                                ui.add(egui::Image::new(crate::icons::get(v.icon)).fit_to_exact_size(egui::vec2(22., 22.)));
                                ui.selectable_label(k == cur, RichText::new(tr(v.brief)))
                            });
                            // B441: variante que ainda não pode rodar fica escolhida no botão, que explica o que falta
                            let falta = crate::proximo::falta(v.act, &st.ctx);
                            let r = match falta {
                                Some(f) => r.inner.on_hover_text(tr(f.motivo)),
                                None => r.inner,
                            };
                            if r.clicked() {
                                s.set_family(key, k);
                                if falta.is_none() {
                                    acts.push(v.act);
                                }
                                ui.close();
                            }
                        }
                    });
                }
            }
        }
        if g == Some(Group::Propriedades) {
            if let Some(m) = crate::propriedades_graficas::barra(ui, &st.grafico) {
                acts.push(Act::Grafico(m));
            }
        }
        if g == Some(Group::Vista) {
            let r = tool_button(ui, "filtro", "Exibir", size, labels, false, "Filtro de exibição", "Escolha quais tipos de elemento aparecem na viewport.");
            egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                let f = &mut s.filter;
                ui.label(RichText::new(tr("Mostrar na viewport")).strong());
                ui.checkbox(&mut f.corpos, tr("Corpos"));
                ui.checkbox(&mut f.sketches, tr("Sketches"));
                ui.checkbox(&mut f.pontos, tr("Pontos de sketch"));
                ui.checkbox(&mut f.planos_origem, tr("Planos da Origem"));
                ui.checkbox(&mut f.planos_ref, tr("Planos de referência"));
                ui.checkbox(&mut f.eixos, tr("Eixos da Origem"));
                ui.checkbox(&mut f.rotulos, tr("Rótulos dos planos"));
            });
            if tool_button(ui, "config", "Ajustes", size, labels, false, "Configurações", "Tema, fundo, navegação, barras, cotagem e sketch.").clicked() {
                acts.push(Act::Settings);
            }
        }
        if g == Some(Group::Selecao) {
            for (icon, name, flag) in [("sel_face", "Faces", 0), ("sel_aresta", "Arestas", 1), ("sel_vertice", "Vértices", 2)] {
                let on = [s.sel_faces, s.sel_edges, s.sel_vertices][flag];
                if tool_button(ui, icon, name, size, labels, on, &format!("Selecionar {}", name.to_lowercase()), "Filtro de seleção: liga/desliga este tipo de elemento ao clicar na viewport.").clicked() {
                    match flag {
                        0 => s.sel_faces = !s.sel_faces,
                        1 => s.sel_edges = !s.sel_edges,
                        _ => s.sel_vertices = !s.sel_vertices,
                    }
                }
            }
        }
    };
    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(2, 1));
    let inner = match forma {
        // só ícones, quebrando em colunas pela largura da barra; a seta fica colada ao botão
        Forma::Coluna => frame
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    if barra.is_some() {
                        let w = ui.available_width().max(24.);
                        soltar = alca(ui, egui::vec2(w, ALCA), false, &title);
                    }
                    ui.spacing_mut().item_spacing = egui::vec2(0., 2.);
                    ui.horizontal_wrapped(|ui| body(ui));
                })
                .response
            })
            .inner,
        Forma::Linha | Forma::Fila => {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                ui.horizontal(|ui| {
                    if barra.is_some() {
                        soltar = alca(ui, egui::vec2(ALCA, size + 6.), true, &title);
                    }
                    body(ui)
                })
                .response
            })
            .inner
        }
        // bloco: botões em cima, nome do grupo embaixo
        Forma::Bloco => frame
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let row = ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| body(ui)).response;
                    let (r, _) = ui.allocate_exact_size(egui::vec2(row.rect.width(), 12.), egui::Sense::hover());
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, &title, egui::FontId::proportional(11.), ui.visuals().weak_text_color());
                })
                .response
            })
            .inner,
    };
    if let (true, Some(b)) = (soltar, barra) {
        acts.push(Act::DockDrag(b, inner.rect));
    }
    inner.context_menu(|ui| {
        ui.label(RichText::new(&title).strong());
        // B502: a mesma escolha do arraste, para quem prefere o menu
        if let Some(b) = barra.or(g.map(Barra::Grupo)) {
            for d in Dock::ALL {
                if ui.radio(s.doca_da_barra(b) == d, d.label()).clicked() {
                    acts.push(Act::Barra(b, d));
                    ui.close();
                }
            }
            ui.separator();
        }
        if let Some(g) = g.filter(|g| s.barra_fixos.contains(g)) {
            if ui.button(tr("tirar da faixa")).clicked() {
                s.barra_fixos.retain(|x| *x != g);
                ui.close();
            }
        }
        if ui.button(tr("⚙ Personalizar comandos…")).clicked() {
            acts.push(Act::Customize);
            ui.close();
        }
    });
    acts
}

/// Separa os grupos da faixa: os do trabalho atual ficam à vista e o resto vai para o botão "Mais".
/// O que o usuário fixou continua na faixa. Grupo nenhum some: `mais` é tudo que não ficou em `faixa`.
pub fn contexto(s: &Settings, grupos: Vec<Group>, sketching: bool) -> (Vec<Group>, Vec<Group>) {
    // aba própria (B597): tudo que a pessoa escolheu fica à vista
    let propria = !sketching && s.minha_ativa().is_some();
    grupos.into_iter().partition(|g| propria || s.barra_fixos.contains(g) || g.do_contexto(s.bench, sketching))
}

/// Botão "Mais": abre os grupos fora do contexto, cada um com a opção de ficar fixo na faixa.
pub fn mais(ui: &mut egui::Ui, grupos: &[Group], s: &mut Settings, st: &ToolState) -> Vec<Act> {
    let mut acts = vec![];
    let r = tool_button(ui, "barra_mais", "Mais", tamanho_na_coluna(s), false, false, "Mais comandos", "Grupos que não são do trabalho atual. Marque um grupo para deixá-lo sempre na barra.");
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        for g in grupos {
            let mut fixo = s.barra_fixos.contains(g);
            if ui.checkbox(&mut fixo, RichText::new(s.nome_do_grupo(*g)).small().strong()).on_hover_text(tr("deixar sempre na faixa")).changed() {
                s.barra_fixos.push(*g);
            }
            acts.extend(show_group(ui, *g, s, st, Forma::Bloco));
            ui.add_space(4.);
        }
        // B448: escolher qualquer comando (botão, variação da família, Ajustes...) fecha o menu. Com
        // `CloseOnClickOutside` o egui só fecha ao clicar fora, e o menu ficava cobrindo a vista.
        if fecha_ao_escolher(&acts) {
            ui.close();
        }
    });
    acts
}

/// O menu "Mais" fecha quando o clique escolheu um comando; marcar "fixo" num grupo não fecha.
fn fecha_ao_escolher(acts: &[Act]) -> bool {
    !acts.is_empty()
}

/// Grupos visíveis numa borda (ou flutuando), na ordem da bancada (B436, `organizacao`): no modo
/// sketch, os do sketch; fora dele, os da bancada. Vista e seleção nascem embaixo e podem ir para
/// qualquer borda (B502).
pub fn groups_at(s: &Settings, d: Dock, sketching: bool) -> Vec<Group> {
    s.barras_em(d, sketching)
        .into_iter()
        .filter_map(|b| match b {
            Barra::Grupo(g) => Some(g),
            Barra::Minha(_) => None,
        })
        .collect()
}

/// Caixas próprias visíveis numa borda (ou flutuando); caixa vazia não aparece.
pub fn minhas_em(s: &Settings, d: Dock, sketching: bool) -> Vec<usize> {
    s.barras_em(d, sketching)
        .into_iter()
        .filter_map(|b| match b {
            Barra::Minha(i) if s.custom.groups.get(i).is_some_and(|c| !c.items.is_empty()) => Some(i),
            _ => None,
        })
        .collect()
}

/// Grupos de navegação (vista e seleção) que a barra de baixo mostra agora.
pub fn grupos_de_baixo(s: &Settings, sketching: bool) -> Vec<Group> {
    groups_at(s, Dock::Baixo, sketching).into_iter().filter(|g| g.de_navegacao()).collect()
}

/// Item de análise: um comando de geometria com o nome e a dica dele.
fn geo_analise(k: GeoKind) -> Item {
    let (i, n, b, a) = k.info();
    it(i, n, b, a, Act::Cmd(Cmd::Geo(k)))
}
