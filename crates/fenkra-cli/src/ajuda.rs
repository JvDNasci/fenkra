// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ajuda por comando: o que faz, os campos, um exemplo que funciona e o passo seguinte. Sai como
//! texto em `fenkra-cli ajuda COMANDO` e como JSON no comando `ajuda` de `servir` e do MCP.

use crate::{ErroApi, COMANDOS};
use serde_json::{json, Value};

/// (comando, o que faz, campos, exemplo de `args`, próximo passo)
type Linha = (&'static str, &'static str, &'static str, &'static str, &'static str);

#[rustfmt::skip]
pub const AJUDAS: &[Linha] = &[
    ("versao", "Versão do programa e da API.", "", "{}", "comandos"),
    ("comandos", "Lista os comandos da sessão.", "", "{}", "ajuda"),
    ("formatos", "Lista os formatos de arquivo: o que cada um lê, grava e leva (cor, montagem, unidade...).", "", "{}", "exportar"),
    ("ajuda", "Explica um comando.", "comando (opcional)", r#"{"comando":"detalhar"}"#, ""),
    ("nova_peca", "Começa uma peça vazia.", "nome", r#"{"nome":"quadro"}"#, "criar_esboco"),
    ("abrir", "Abre uma peça da pasta.", "arquivo (.fkx ou .fkp)", r#"{"arquivo":"quadro.fkx"}"#, "arvore"),
    ("salvar", "Grava a peça.", "arquivo (.fkx ou .fkp), sobrescrever", r#"{"arquivo":"quadro.fkp"}"#, "exportar"),
    ("exportar", "Exporta pela extensão: step, iges, brep, 3dm, stl, 3mf, obj, ply, amf, off, 3ds, gltf, glb, wrl, x3d, dae, usda, usdz, ifc, nc1 (perfis) e dxf ou dwg (chapa planificada). Com montagem em edição e sem peça, ou com montagem=true, exporta a montagem.", "arquivo, sobrescrever, montagem, versao_dwg (2018 ou 2000)", r#"{"arquivo":"quadro.step"}"#, "detalhar"),
    ("arvore", "Devolve a árvore .fkx da peça.", "", "{}", ""),
    ("relatorio", "Status de cada item, com o motivo dos erros.", "", "{}", "desfazer"),
    ("parametros", "Parâmetros da peça e valores.", "", "{}", "definir_parametro"),
    ("definir_parametro", "Cria ou muda um parâmetro.", "nome, expressao, grandeza, publicado", r#"{"nome":"largura","expressao":"800"}"#, "recalcular"),
    ("criar_plano", "Plano para apoiar um esboço: deslocado de `base`, girado `angulo` graus em torno de `eixo`, ou sobre a face plana que passa por `face` (aba inclinada), com a origem nesse ponto.", "deslocamento, base, id, nome, angulo, eixo, face, x", r#"{"base":"XY","deslocamento":"100"}"#, "criar_esboco"),
    ("criar_esboco", "Esboço com pontos e curvas num plano.", "id, nome, plano, pontos, curvas", r#"{"id":"e1","plano":"XY","pontos":[{"id":"p1","x":0,"y":0},{"id":"p2","x":100,"y":0}],"curvas":[{"id":"c1","geometria":{"tipo":"reta","a":"p1","b":"p2"}}]}"#, "extrudar ou adicionar tipo=membro"),
    ("adicionar", "Acrescenta qualquer item do formato da árvore: membro, placa_extremidade, ligacao, aba, parede_chapa, padrao, solda...", "tipo, id, nome e os campos do tipo. Em membro, `designacao` sozinha traz a seção e as cotas do catálogo. Em ligacao: ligacao (placa_de_base, emenda, placa_de_topo, cantoneira, dobradica), membro, fim, outro, fim_outro, soldado, opcoes", r#"{"tipo":"membro","caminhos":[{"esboco":"e1","curva":"c1"}],"designacao":"40x3","familia":"Tubo quadrado"}"#, "soldar"),
    ("extrudar", "Extrusão de um esboço. Com contornos sobrepostos, regioes escolhe o que extrudar (um ponto [u,v] em cada). Com texto, grava (operacao cortar) ou faz relevo (unir).", "esboco, operacao, termino, regioes, texto", r#"{"esboco":"e1","operacao":"unir","termino":{"tipo":"cego","distancia":"10"}}"#, "furar"),
    ("furar", "Furos nos pontos de um esboço: cada centro é uma curva do tipo ponto. Com tamanho (ex.: M6) as medidas vêm da norma; no rebaixo sextavado o diâmetro é sugestão: confira o diâmetro da sua chave soquete.", "esboco, diametro, termino, forma, tamanho, folga, cabeca, norma", r#"{"esboco":"f1","diametro":"9","termino":{"tipo":"atravessar"}}"#, ""),
    ("filetar", "Arredonda arestas, dadas por pontos sobre elas.", "raio, arestas", r#"{"raio":"3","arestas":[[0,0,5]]}"#, "selecionar"),
    ("chanfrar", "Chanfra arestas.", "distancia, arestas", r#"{"distancia":"1","arestas":[[0,0,5]]}"#, "selecionar"),
    ("definir_chapa", "Espessura, raio e fator K da chapa.", "espessura, raio, fator_k, planificada", r#"{"espessura":"2","raio":"2","fator_k":"0.44"}"#, "adicionar tipo=parede_chapa"),
    ("custos", "Custo, margem e preço da peça aberta ou da montagem, com a conta aberta. Sem `modelo` usa preços de exemplo. O que falta fica pendente, nunca zero. `saida` grava o CSV.", "modelo (.json da pasta), modelo_exemplo (grava um para preencher), quantidade (tamanho do lote), montagem (arquivo .fka ou true), saida (.csv), sobrescrever", r#"{"quantidade":3}"#, "pacote_fabrica"),
    ("soldar", "Cordão de solda de filete entre duas faces que se encontram. Cada face é dada por um ponto sobre ela. Para cordão intermitente, informe comprimento e passo (ou vao).", "faces1, faces2, perna, formato (plano, convexo, concavo), comprimento, passo ou vao, alternado, tangentes, solido, material, folga_max (mm, padrão 1)", r#"{"faces1":[[20,0,250]],"faces2":[[30,30,0]],"perna":"3"}"#, "lista_de_solda"),
    ("verificar_soldas", "Aproveitamento de cada cordão com os esforços do pórtico: verificada, reprovada ou não verificada com o motivo. As cargas entram como foram dadas, sem majorar. Pré-dimensionamento: quem aprova é o engenheiro.", "fw e fy (MPa, padrão 485 e 250), apoios [{ponto, tipo: engaste ou rotula}], cargas [{ponto, forca em N}], distribuidas [{barra, linha, q em N/mm}], articuladas [{barra, linha, ponta: inicio, fim ou ambas}], peso_proprio. O que não vier é lido da peça", r#"{"apoios":[{"ponto":[0,0,0],"tipo":"engaste"}],"cargas":[{"ponto":[300,0,350],"forca":[0,0,-2000]}],"fw":485,"fy":250}"#, "soldar"),
    ("lista_de_solda", "Cordões com perna, comprimento total e comprimento soldado.", "", "{}", "detalhar"),
    ("pacote_fabrica", "Pacote de fábrica: PDF, STEP, DXF planificado de cada chapa, NC1 dos perfis, lista de peças e de corte. Do projeto da pasta, da montagem em edição ou da peça aberta. Se faltar um dado, devolve as pendências sem gravar.", "saida (.zip ou nome de pasta), sobrescrever, projeto, montagem, so_liberadas, regra ({codigo}_rev{rev}_{esp}_{material}_q{qtd}), gerar_com_faltas", r#"{"saida":"fabrica.zip"}"#, "exportar"),
    ("escada_guarda", "Escada com degraus e guarda-corpo, ou guarda-corpo ao longo de uma borda, conferidos no Anexo III da NR-12. Refaz-se sozinho quando um parâmetro muda.", "modo (escada ou guarda), somente (estrutura ou guarda), altura, largura, tipo (com_espelho, sem_espelho), origem ou chegada, giro, descanso, piso, espelho_max, borda, fora_direita, guarda, guarda_altura, intermediario, rodape, vao_montantes, montante, prefixo, material", r#"{"modo":"escada","altura":"alt","largura":800,"origem":[0,-2000,0]}"#, "soldar_juntas"),
    ("editar_membros", "Muda perfil, orientação e encaixe de vários membros de uma vez. O que não for dado fica como está; canto com regra própria continua com a dele.", "membros, designacao, familia, angulo, espelhar, ancoragem (0 a 9), canto (nenhum, meia_esquadria, aparar, encaixe), folga, corte (booleana, normal), parede (auto, externa, interna, media), face (externa, meio, interna), rasgo (nenhum, externo, interno, externo_menos_parede), ordem (0 a 99; menor é montado antes)", r#"{"membros":["Montante"],"angulo":45,"canto":"encaixe","corte":"normal"}"#, "lista_de_corte"),
    ("soldar_juntas", "Um cordão de filete em cada ponta dos membros `de` que encosta nos membros `em`; sem `em`, no pé sobre a chapa de base. Pula a junta que já tem cordão. A perna aceita parâmetro e não é dimensionada pelo programa (sem pedido, 5 mm, a definir pelo responsável). Refaz-se quando um parâmetro muda.", "de, em, perna, prefixo", r#"{"de":["Travessas"],"em":["Longarinas"],"perna":3}"#, "lista_de_solda"),
    ("analisar_estrutura", "Análise de barras com peso próprio, carga do piso e, se pedidas, de guarda-corpo, degraus e plataforma: envoltória das combinações, flecha, verificação do aço e o perfil do catálogo que resolveria. Pré-dimensionamento: quem aprova é o engenheiro.", "piso (membros que recebem a carga), carga_piso (kN/m², ou parâmetro carga_piso), permanente (kN/m²), fora (membros fora do modelo), apoios, escada, guarda, travessao_superior, guarda_horizontal e guarda_vertical (kN/m), guarda_pontual_horizontal e guarda_pontual_vertical (N), degraus, degrau_carga (kN/m), degrau_pontual (N), plataforma_horizontal (N), deixar_soltas, fy, k, gama_g, gama_q, flecha_limite, relatorio, sobrescrever", r#"{"piso":["Travessas"],"carga_piso":3}"#, ""),
    ("verificar_rebites", "Junta rebitada em cisalhamento (chapa de alumínio, rebite maciço) com a carga dada: corte do rebite, esmagamento, rasgamento na borda e seção líquida. O que não tem dado publicado sai como não verificado, com o motivo. Pré-dimensionamento: quem aprova é o engenheiro.", "familia (an470 ou an426), tamanho, rebite (2117, 5056, 2017-T3 ou 2024-T31), chapa (liga e têmpera), espessura (mm, a mais fina), planos (1 ou 2), quantidade, borda (mm), passo (mm), na_fila, carga (N, sem majorar), tracao (N)", r#"{"tamanho":"AN470-4","chapa":"2024-T3","espessura":1.016,"quantidade":4,"borda":6.35,"passo":12.7,"carga":1000}"#, ""),
    ("interferencias", "Sólidos estruturais que ocupam o mesmo espaço, par a par, com o volume e o lugar.", "tolerancia (mm³)", "{}", ""),
    ("lista_de_corte", "Itens estruturais agrupados, com comprimento e ângulos de corte.", "", "{}", "detalhar"),
    ("biblioteca", "Catálogo de fixadores e de perfis estruturais.", "busca, ou familia e tamanho; furo", r#"{"busca":"M8"}"#, "inserir_da_biblioteca"),
    ("inserir_da_biblioteca", "Gera o fixador, grava o .fkp e, com montagem aberta, insere.", "familia, tamanho, comprimento, arquivo, id, origem, rotacao", r#"{"familia":"iso4762","tamanho":"M8","comprimento":30}"#, "restringir"),
    ("nova_montagem", "Começa uma montagem.", "nome", r#"{"nome":"conjunto"}"#, "inserir_componente"),
    ("inserir_componente", "Insere uma peça .fkp da pasta.", "arquivo, id, nome, origem, rotacao, fixo", r#"{"arquivo":"base.fkp"}"#, "restringir"),
    ("restringir", "Restrição entre dois componentes.", "tipo, a, b, a2, b2, valor, invertida", r#"{"tipo":"coincidente","a":{"componente":"c1","plano":"XY"},"b":{"componente":"c2","plano":"XY"}}"#, "montagem"),
    ("mover_componente", "Muda origem e rotação de um componente.", "componente, origem, rotacao", r#"{"componente":"c2","origem":[0,0,10]}"#, "montagem"),
    ("abrir_montagem", "Reabre uma montagem .fka da raiz da pasta.", "arquivo", r#"{"arquivo":"conjunto.fka"}"#, "montagem"),
    ("criar_junta", "Junta com movimento entre dois componentes, na posição de agora.", "tipo (revolucao, prismatica, cilindrica, parafuso, esferica, planar, rigida), a, b, limites, passo, id, nome", r#"{"tipo":"revolucao","a":{"componente":"c1","eixo":"X"},"b":{"componente":"c2","eixo":"X"},"limites":{"giro":[-90,0]}}"#, "mover_junta"),
    ("limitar_junta", "Muda os limites de uma junta; null abre um extremo ou tira a faixa.", "junta, limites (giro, curso, curso_x, curso_y, inclinacao)", r#"{"junta":"j1","limites":{"giro":[-120,0]}}"#, "mover_junta"),
    ("mover_junta", "Leva a junta a um valor; o limite segura, e a resposta traz o valor alcançado.", "junta, valor, grau", r#"{"junta":"j1","valor":-90}"#, "conferir_interferencia"),
    ("acoplar_juntas", "Liga o movimento de duas juntas.", "tipo (engrenagem, pinhao_cremalheira, cabo), a, b, razao, id", r#"{"tipo":"engrenagem","a":"j1","b":"j2","razao":"-20/40"}"#, "mover_junta"),
    ("conferir_interferencia", "Volume comum entre as peças da montagem, parada ou ao longo de uma junta.", "tolerancia (mm³), contato, varrer (junta, grau, de, ate, posicoes)", r#"{"varrer":{"junta":"j1","de":0,"ate":-90,"posicoes":10}}"#, "limitar_junta"),
    ("simular_mecanismo", "Movimento da montagem com peso, forças, atrito, batentes e contato; com segurar, o torque que mantém parado.", "duracao (s), quadros, passo, gravidade (m/s²), comandos, esforcos (N·m ou N), forcas (N), atritos, contatos, inicio, segurar", r#"{"duracao":1,"atritos":[{"junta":"j1","mi":0.1,"raio":6}]}"#, "mover_junta"),
    ("tensao_no_mecanismo", "Tensão numa peça móvel no pior instante da simulação e em cada batida, conferida com a reação do mecanismo.", "componente, elemento (mm) ou elementos, arquivo (.ply), e os campos de simular_mecanismo", r#"{"componente":"c2","duracao":1,"elementos":8000}"#, "simular_mecanismo"),
    ("criar_prendedores", "Põe parafusos ou rebites da biblioteca nos furos da montagem, com arruelas e porca, no comprimento da norma. Com um `id` que já existe, troca só o que veio no pedido.", "id, nome, familia, tamanho (ausente, sai do furo), comprimento (mm ou auto), superior, inferior (listas de arruelas e porcas), componentes (só os furos destas peças), furos (pontos [x,y,z] sobre o eixo), pontos (componente, ponto, sentido: onde não há furo), folga (0 fina, 1 média, 2 folgada), classe (do parafuso, ou liga do rebite), aperto (N), atrito", r#"{"id":"p1","familia":"iso4762","tamanho":"M8","componentes":["c1","c2"]}"#, "verificar_prendedores"),
    ("verificar_prendedores", "Força em cada parafuso ou rebite da montagem, pelo peso, pelo movimento, pelas pancadas e pelas cargas dadas, e se ele e as chapas aguentam: tração, corte, os dois juntos, esmagamento, rasgo até a borda e escorregamento. Medidas saem das peças; sugere o menor tamanho que passa. O que não tem dado sai como não verificado, com o motivo.", "conjunto, cargas (componente, ponto, forca em N, momento em N·m, no mundo), so_carga (só as cargas dadas), classe, aperto (N), atrito, chapas (por componente: material ou fu em MPa), majoracao (padrão 1,5), e os campos de simular_mecanismo", r#"{"conjunto":"p1","cargas":[{"componente":"c2","ponto":[100,0,10],"forca":[0,0,-500]}]}"#, "criar_prendedores"),
    ("quatro_barras", "Mecanismo de 4 barras, no plano ou com eixos cruzados, ou de 5 barras com 2 motores: estatística para escolher as medidas, curvas da volta e geração das peças com a montagem.", "acao (estudar ou criar), curso, razao_tempo, transmissao_minima, faixa, base, torcao, s2, s4, quantidade, semente, propostas, proposta, tolerancia, posicoes, relatorio (.html); ou medidas; ou pares; em criar: barras (4 ou 5), largura, espessura, pino, folga, material, em_pe, inicio, nome, prefixo", r#"{"acao":"estudar","curso":60,"razao_tempo":1.2,"base":200,"relatorio":"estudo.html"}"#, "simular_mecanismo"),
    ("simular_pessoa", "Uma pessoa usando o projeto: anda, sobe a escada pelo corrimão, abre a porta, apoia, agacha, ajoelha. Confere choque, folga, alcance, equilíbrio e postura, e guarda a animação na montagem.", "inicio (ponto, giro), roteiro (lista de passos com acao: andar, virar, subir, descer, porta, soltar_porta, apoiar, alcancar, agachar, ajoelhar, inclinar, esperar), nome, corpos (sexo, percentil 5, 50 ou 95), relatorio (.html), sobrescrever", r#"{"nome":"Operador","inicio":{"ponto":[-1500,0,0],"giro":0},"roteiro":[{"acao":"andar","ate":[0,0]},{"acao":"agachar","tempo":3}],"relatorio":"ergonomia.html"}"#, "salvar_montagem"),
    ("colorir", "Cor da peça, de um item dela ou de um componente.", "cor ([r,g,b], #rrggbb ou null), item, componente", r##"{"cor":"#3b7dd8"}"##, "salvar"),
    ("publicacoes", "Valores e geometria que uma peça .fkp oferece às outras.", "arquivo", r#"{"arquivo":"mestre.fkp"}"#, "vincular"),
    ("vincular", "Faz um parâmetro de outra peça, ou da montagem, seguir um valor publicado.", "de, publicacao, para, parametro, sobrescrever", r#"{"de":"mestre.fkp","publicacao":"L","para":"tampa.fkp","parametro":"largura","sobrescrever":true}"#, "atualizar_vinculos"),
    ("atualizar_vinculos", "Leva os valores publicados às peças e à montagem.", "sobrescrever", r#"{"sobrescrever":true}"#, "montagem"),
    ("salvar_recurso", "Guarda comandos da peça num recurso de usuário .fku, com entradas e parâmetros publicados.", "arquivo, itens, nome, descricao, entradas ({nome, onde: [item.campo]}), publicados (nome ou {nome, minimo, maximo}), sobrescrever", r#"{"arquivo":"rebaixo.fku","itens":["esboco2","extrusao2"],"entradas":[{"nome":"centro","onde":["esboco2.posicao"]}],"publicados":["d"]}"#, "inserir_recurso"),
    ("recursos", "O que um recurso .fku pede ou, sem arquivo, os recursos postos na peça e se estão desatualizados.", "arquivo", r#"{"arquivo":"rebaixo.fku"}"#, "inserir_recurso"),
    ("roteiro", "Roda uma sequência de comandos em JSON, com parâmetros, repetição e condição. É tudo ou nada, e um desfazer tira tudo.", "arquivo (.json) ou roteiro, valores, simular", r#"{"arquivo":"placa_furada.json","valores":{"colunas":5},"simular":true}"#, "recalcular"),
    ("inserir_recurso", "Põe um recurso de usuário na peça, com as entradas e os valores dados.", "arquivo, id, entradas, valores", r#"{"arquivo":"rebaixo.fku","entradas":{"centro":[20,15]},"valores":{"d":12}}"#, "recalcular"),
    ("atualizar_recurso", "Refaz os recursos postos na peça com a definição atual, guardando entradas e valores.", "id (ausente: todos), entradas, valores", r#"{"id":"r1","valores":{"d":14}}"#, "recalcular"),
    ("montagem", "Componentes, restrições e graus de liberdade.", "", "{}", "bom"),
    ("bom", "Lista de materiais da montagem.", "nivel", "{}", "detalhar"),
    ("salvar_montagem", "Grava a montagem .fka.", "arquivo, sobrescrever", r#"{"arquivo":"conjunto.fka"}"#, "detalhar"),
    ("detalhar", "Desenho completo de uma vez: folha, vistas em 1º diedro, cotas, balões, símbolos de solda, tabelas e exportação (pdf, svg, dxf, dwg).", "saida (um caminho ou lista), peca (arquivo; padrão: o que está aberto), formato (A4..A0), escala (\"1:5\"), vistas (frente, superior, lateral, isometrica, corte, planificada, auxiliar), corte (vertical ou horizontal), tabelas (materiais, corte, solda, dobras, furos), cotas, solda, baloes, interromper (peça comprida), cotas_em (gerais, cadeia, base, ordenada), norma (iso, abnt, ansi), nome, sobrescrever, versao_dwg, carimbo (dxf, dwg ou fkfolha com o carimbo ou a folha a usar), campos (texto por nome de campo do carimbo)", r#"{"saida":["desenho.pdf","desenho.dxf"]}"#, "salvar_desenho"),
    ("criar_desenho", "Folha vazia, para montar em passos.", "peca, montagem, formato, escala, norma, nome", r#"{"formato":"A3","escala":"1:5"}"#, "adicionar_vista"),
    ("adicionar_vista", "Vista na folha.", "vista (frente, superior, lateral, isometrica, corte, planificada), corte (vertical ou horizontal)", r#"{"vista":"frente"}"#, "cotar"),
    ("cotar", "Cotas gerais e de furos; com `entre`, cota entre pontos de objetos (listar=true mostra os identificadores; na montagem, parte:componente/objeto#n).", "entre ({de, para, tipo, vista}), listar", r#"{"entre":[{"de":"eixo:Pilar A","para":"eixo:Pilar B","tipo":"horizontal","vista":"superior"}]}"#, "balonar"),
    ("anotar_solda", "Símbolo de solda de cada cordão.", "", "{}", "adicionar_tabela"),
    ("balonar", "Balões com o número de item.", "", "{}", "adicionar_tabela"),
    ("adicionar_tabela", "Tabela na folha.", "tabela (materiais, corte, solda, dobras, furos)", r#"{"tabela":"corte"}"#, "exportar_desenho"),
    ("desenho", "Estado da folha: escala, cotas, tabelas e conferência de sobreposição.", "", "{}", "exportar_desenho"),
    ("exportar_desenho", "Grava a folha em pdf, svg, dxf ou dwg (dwg nativo, versão 2018 ou 2000).", "arquivo, sobrescrever, versao_dwg", r#"{"arquivo":"desenho.pdf"}"#, ""),
    ("salvar_desenho", "Grava o desenho editável .fkd, que o aplicativo abre.", "arquivo, sobrescrever", r#"{"arquivo":"desenho.fkd"}"#, ""),
    ("desfazer", "Desfaz o último comando.", "", "{}", ""),
    ("recalcular", "Reconstrói a peça e traz status, volume e caixa.", "", "{}", "medir"),
    ("medir", "Volume, área, centroide, inércia e caixa.", "", "{}", ""),
    ("ver", "Imagem PNG da peça.", "saida, vista, corte, zoom, centro, largura, altura, montagem", r#"{"saida":"peca.png","vista":"todas"}"#, ""),
    ("selecionar", "Faces ou arestas por lado, tipo e raio; devolve pontos.", "alvo (faces ou arestas), lado, tipo, raio", r#"{"alvo":"faces","lado":"+Z"}"#, "soldar ou filetar"),
    ("topologia", "Faces, cilindros, planos e caixa de um arquivo.", "arquivo, secoes", r#"{"arquivo":"quadro.step","secoes":["caixa"]}"#, ""),
    ("features", "Features inferidas de um arquivo.", "arquivo", r#"{"arquivo":"peca.step"}"#, ""),
    ("comparar", "Similaridade entre a peça e um alvo.", "alvo, arquivo, exato", r#"{"alvo":"original.step"}"#, ""),
    ("verificar", "Requisitos da peça, um resultado por requisito.", "requisitos", r#"{"requisitos":[{"nome":"leve","tipo":"massa","max":10}]}"#, ""),
    ("reproduzir", "Refaz uma sequência de comandos gravada.", "arquivo (.jsonl)", r#"{"arquivo":"comandos/sessao-001.jsonl"}"#, "salvar"),
    ("registro", "Comandos registrados na sessão.", "", "{}", "reproduzir"),
];

fn linha(nome: &str) -> Option<&'static Linha> {
    AJUDAS.iter().find(|l| l.0 == nome)
}

/// "comando 'exportr' não existe; " + o que fazer.
pub fn parecidos(nome: &str) -> String {
    let perto: Vec<&str> = COMANDOS.iter().copied().filter(|c| c.contains(nome) || nome.contains(c) || distancia(c, nome) <= 2).collect();
    if perto.is_empty() {
        "veja `comandos` ou `ajuda`".into()
    } else {
        format!("quis dizer {}? Veja `ajuda`", perto.join(" ou "))
    }
}

/// Distância de edição, para sugerir o comando certo.
fn distancia(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut linha: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = linha[0];
        linha[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let troca = diagonal + usize::from(ca != *cb);
            diagonal = linha[j + 1];
            linha[j + 1] = troca.min(linha[j] + 1).min(diagonal + 1);
        }
    }
    linha[b.len()]
}

pub(crate) fn comando(nome: Option<&str>) -> Result<Value, ErroApi> {
    let Some(nome) = nome else {
        let lista: Vec<Value> = AJUDAS.iter().map(|l| json!({ "comando": l.0, "faz": l.1 })).collect();
        return Ok(json!({ "comandos": lista, "exemplos_prontos": "exemplos/cli/" }));
    };
    let l = linha(nome).ok_or_else(|| ErroApi::novo("comando_desconhecido", format!("comando '{nome}' não existe; {}", parecidos(nome))))?;
    let args: Value = serde_json::from_str(l.3).unwrap_or_default();
    Ok(json!({ "comando": l.0, "faz": l.1, "campos": l.2, "exemplo": { "comando": l.0, "args": args }, "depois": l.4 }))
}

/// A ajuda de um comando em texto, para o terminal. `None` se o comando não existe.
pub fn texto(nome: &str) -> Option<String> {
    let l = linha(nome)?;
    let mut t = format!("{}: {}\n", l.0, l.1);
    if !l.2.is_empty() {
        t += &format!("\ncampos: {}\n", l.2);
    }
    t += &format!("\nexemplo (uma linha em `fenkra-cli --pasta DIR servir`):\n  {{\"comando\":\"{}\",\"args\":{}}}\n", l.0, l.3);
    if nome == "detalhar" {
        t += "\nnuma linha de comando:\n  fenkra-cli --pasta DIR detalhar quadro.fkp --saida desenho.pdf --saida desenho.dxf\n  opções: --formato A3 --escala 1:5 --vistas frente,superior,isometrica --tabelas corte,solda --corte vertical --norma abnt\n";
    }
    if !l.4.is_empty() {
        t += &format!("\ndepois: {}\n", l.4);
    }
    Some(t)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todo_comando_tem_ajuda_com_exemplo_valido() {
        for c in COMANDOS {
            let l = linha(c).unwrap_or_else(|| panic!("falta a ajuda de {c}"));
            assert!(serde_json::from_str::<Value>(l.3).is_ok_and(|v| v.is_object()), "exemplo de {c}");
        }
        assert_eq!(AJUDAS.len(), COMANDOS.len());
        assert!(parecidos("exportr").contains("exportar"));
    }
}
