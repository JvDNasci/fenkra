# Pacote de visualização `.fkv` (versão 1)

**Português** · [English](pacote-visualizacao.en.md)

O navegador não roda o kernel, então o arquivo nativo do Fenkra não abre sozinho na web. O `.fkv`
(Fenkra Visualização) é o arquivo de leitura que o Fenkra gera da peça, da montagem ou do desenho, e que
o visualizador web abre sem instalar nada. É um formato aberto, só de leitura, sem geometria exata de
projeto: não volta para o CAD.

Quem gera: `fenkra-pacote` (menu Arquivo > Exportar visualização, ou `fenkra-cli visualizar`). Quem lê: a
página `crates/fenkra-pacote/web/visualizador.html` e o leitor de referência em Rust
(`Pacote::ler` e `Pacote::validar`).

## Contêiner

ZIP comum (métodos 0 e 8, sem criptografia, sem ZIP64). Os nomes são fixos:

| Arquivo | Conteúdo |
|---|---|
| `pacote.json` | manifesto (abaixo); sempre o primeiro |
| `cena.glb` | glTF 2.0 binário com as malhas e a hierarquia; ausente em desenho |
| `folhas/f<N>.json` | uma folha de desenho em vetor, uma por folha |

A geração é função do documento: o mesmo documento dá o mesmo arquivo, byte a byte.

## Versão

`formato` vale `fenkra-visualizacao` e `versao` é um inteiro. Campo novo não muda a versão; mudar ou tirar
campo muda. Um leitor da versão N recusa pacote de versão maior e avisa o motivo; ignora campo que não
conhece. Esta é a versão 1.

## Cena (`cena.glb`)

glTF 2.0 válido em qualquer leitor, com a extensão `KHR_mesh_quantization` obrigatória (normais em 8
bits, índices em 16 bits quando cabem). As posições ficam em **milímetros, com Z para cima**, como no
modelo. Para o arquivo continuar correto em leitores genéricos, o nó `fkv:raiz` (marcado com
`extras.fkv_raiz`) leva a matriz que passa para metros e gira Z para Y. O visualizador do Fenkra ignora
essa raiz.

- Cada nó tem `extras.fkv` com o **ID estável**: o mesmo texto do campo `id` da árvore do manifesto.
- Cada malha tem `extras.fkv` com o id da malha (`m<N>`), que aparece em `malhas` no manifesto.
- Peça usada em vários lugares é uma malha só, com um nó por ocorrência (a malha entra uma vez).
- As matrizes dos nós de peça já são as do mundo (os nós de grupo têm identidade).
- Com `decimado` no manifesto, a malha vem sem normais e o leitor calcula.

### Cena compactada (`EXT_meshopt_compression`, opcional)

Com a opção de compactar (`Opcoes::compactar`, `fenkra-cli visualizar --compactar`, ou o orçamento de
tamanho), cada vista do GLB vai pela extensão aberta `EXT_meshopt_compression` (ADR 0102):

- posições e normais em modo `ATTRIBUTES` (versão 0, sem filtro), índices em modo `INDICES` (versão 1);
- o binário do GLB (buffer 0) guarda só os fluxos; o buffer 1 é reserva sem dados, com
  `extensions.EXT_meshopt_compression.fallback = true`, e dá o tamanho descompactado;
- a extensão entra em `extensionsUsed` e `extensionsRequired`. Leitor glTF sem suporte recusa a cena,
  por isso não é o padrão. O visualizador do Fenkra e o leitor Rust (`fenkra_pacote::meshopt::descompactar`)
  decodificam e recebem exatamente os bytes que estariam no GLB sem compressão.

O manifesto não muda com a compressão.

## Manifesto (`pacote.json`)

Campos de topo:

| Campo | Tipo | Significado |
|---|---|---|
| `formato`, `versao` | texto, inteiro | identificação |
| `gerador` | texto | programa e versão que gerou |
| `tipo` | `peca`, `montagem`, `desenho` | o que o pacote mostra |
| `nome`, `unidade` (`mm`), `eixo_para_cima` (`Z`) | texto | |
| `cena` | texto ou nulo | caminho do GLB |
| `atributos` | objeto | da peça, montagem ou desenho (abaixo) |
| `arvore` | lista | nós, em ordem de profundidade |
| `malhas` | lista | uma por corpo, na ordem das malhas do GLB |
| `pmi` | lista | anotações 3D e MBD, com alvos |
| `capturas` | lista | capturas de vista das anotações |
| `vistas` | lista | câmeras salvas |
| `estados` | lista | estados de exibição da montagem |
| `passos` | lista | explosões da montagem, passo a passo, já calculadas (abaixo) |
| `instrucoes` | objeto | passos das instruções de montagem (abaixo); só quando a montagem tem passos |
| `baloes` | lista | um balão por item da lista, na montagem montada (abaixo) |
| `analise` | objeto | interferências e folgas da montagem já calculadas (abaixo); só em `montagem` |
| `lista` | lista | lista de peças da montagem (item, quantidade, nome, arquivo) |
| `folhas` | lista | folhas do desenho (id, nome, arquivo, largura, altura, formato) |
| `tabelas` | lista | texto das tabelas do desenho (cabeçalho e linhas) |
| `estatisticas` | objeto | peças únicas, instâncias, triângulos |
| `decimado` | número ou nulo | fração de triângulos mantida, se houve decimação |
| `avisos` | lista de texto | o que o gerador não conseguiu levar |

### `arvore`

Cada entrada: `id` (estável), `pai` (id ou nulo), `nome`, `tipo` (`peca`, `corpo`, `grupo`, `montagem`),
`no` (índice do nó no GLB), `malha` (id da malha ou nulo), `visivel`, `cor` (RGB, quando há), `atributos`.
Na montagem, cada `peca` leva também `arquivo`: a mesma chave da `lista` (caminho relativo à montagem de
topo, com `#configuração` quando há), para casar peça, item e balão.

**IDs estáveis.** Vêm dos IDs do documento: `n<id>` para componente de montagem, `c<id>` para corpo
(coletor) dentro da peça, com o ID da peça na frente (`n3/c1`). Dentro de um subconjunto, o prefixo é o ID
do componente do subconjunto (`n7/n2`). O mesmo documento gera sempre os mesmos IDs, e os de PMI
(`p<id>`) e capturas (`k<id>`) também.

### `atributos` da peça

`nome`, `pn`, `descricao`, `material`, `tipo_de_peca`, `massa_kg`, `volume_mm3`, `area_mm2`,
`caixa_mm` (mínimo e máximo), `dimensoes_mm`, `centro_de_massa_mm`, `personalizados`. A massa usa a
densidade do material de cada corpo.

### `malhas`

`id`, `nome`, `triangulos`, `vertices`; e, sem decimação, `faces` (início de cada face, em índices) e
`tipos_de_face` (tipo 0 plano, 1 cilindro, 2 cone, 3 esfera, 4 toro, 5 livre, e a área). Com a opção de
capturas ligada (padrão sem decimação), `capturas`:

- `pontos`: `[x, y, z, tipo]` em mm e precisão dupla, na referência da peça; tipo 0 vértice, 1 ponto
  médio, 2 centro de círculo;
- `circulos`: `[cx, cy, cz, raio, nx, ny, nz]`.

Saem da fórmula de cada aresta do B-rep, não da malha. Por isso a medida entre dois deles no visualizador
é a do CAD, sem kernel (arredondamento de 1e-9 mm no arquivo).

### `pmi`

`id`, `nome`, `tipo`, `dimensional`, `texto` (já com prefixo e tolerância), `valor` (medido, quando há),
`ancoras`, `deslocamento` do texto, `alvos` (um por âncora, ou nulo; cada um com `classe`, `ponto`,
`direcao`, `raio`, `furo`), `no`, `visivel`, `pasta`. Quadros de tolerância, referências, rugosidade e
solda levam o texto pronto em `texto`.

Notas e chamadas de feature levam `setas`, uma por âncora: `ancora`, `lado` (0 automático, 1 esquerda,
2 direita, 3 topo, 4 base da caixa do texto), `ponta` (`cheia`, `aberta`, `ponto`, `barra`, `nenhuma`) e
`vias` (vértices intermediários). Soldas com medida levam `cordao`: `perna_mm`, `visivel` (escolha do
autor) e `segmentos` (pares de pontos da aresta marcada). O cordão é só exibição: nada disso muda a
massa, o volume ou a lista. Campos aditivos, formato ainda na versão 1 (ADR 0075).

### `analise` (montagem)

Calculada pelo Fenkra na hora de gerar, porque o navegador não tem kernel. Campos: `calculada`
(`false` com `motivo` quando não deu: sem kernel ou mais de 150 componentes de topo), `tolerancia_mm3`,
`limite_folga_mm`, `interferencias` e `folgas`.

- Interferência: `a` e `b` (ids da árvore), `nome_a`, `nome_b` e `volume_mm3` do sólido comum.
- Folga: `a`, `b`, `nome_a`, `nome_b`, `distancia_mm` e `metodo`. Vale entre peças que não interferem e
  estão a menos de `limite_folga_mm`. O método `vertices` mede uma amostra de vértices de cada peça contra
  o sólido da outra: é um limite superior da folga real, exato entre faces planas e cilindros.

Só entram componentes de topo (id `n<id>`); um subconjunto conta como uma peça.

### `capturas`, `vistas`, `estados`

- Câmera: `alvo`, `yaw`, `pitch` (radianos), `distancia`, `ortografica`. A câmera olha o alvo de
  `alvo + distancia * (cos(pitch) cos(yaw), cos(pitch) sin(yaw), sin(pitch))`, com Z para cima.
- Captura: `id`, `nome`, `camera`, `pmi` (ids visíveis), `ocultos` (IDs numéricos do documento, que o leitor
  casa com `n<id>` ou `c<id>`), `com_modelo`.
  As capturas vêm na ordem de criação e o visualizador as mostra em sequência (Captura 1, 2, 3…), como
  etapas do detalhamento, com anterior e próxima.
- Estado: `nome`, `ocultos` (ids da árvore), `cores`, `deslocamentos` (explosão, mm no mundo), `camera`.

### `passos` e `baloes` (montagem)

Calculados pelo Fenkra: a página não recalcula a explosão, só aplica. Cada explosão: `nome`, `passos` e
`linhas` (`id` e `pontos` da linha de explosão de cada componente, da posição montada em diante).

Cada passo: `indice` (posição na explosão, contando os suprimidos), `nome`, `modo`, `distancia_mm`,
`movidas` (ids da árvore), `deslocamentos` (`id` e `d`: o acumulado até este passo, em mm no mundo, de
cada componente que já saiu do lugar), `seta` (`ponto` e `direcao`), `lista` (peças que se moveram neste
passo: `item`, `quantidade`, `nome`, `arquivo`) e `baloes`.

O deslocamento de um componente leva os filhos dele: na cena, aplique `d` como translação no nó do
componente, sobre a matriz base. A posição de uma peça é a montada mais a soma dos `d` dela e dos
ancestrais.

Balão: `item` (o número da `lista`), `id` (a peça da árvore, primeira ocorrência do item), `arquivo` e
`ponto` (centro da peça, já com o deslocamento do passo). Em `baloes` do topo, a montagem está montada.
A lista do passo e os balões saem das peças que se moveram: nada é digitado.

### `instrucoes`

`titulo` e `passos`. Cada passo: `nome`, `texto`, `novas` (componentes que entram neste passo), `antes`
(já montados), `ocultas` (ainda não apareceram), `deslocamentos` (`id` e `d`, só das novas, pela explosão
do passo), `camera` (ou nulo), `lista` e `baloes`, como em `passos`. A página mostra as novas em destaque.

### Caminhos de arquivo

O pacote não leva o caminho da máquina. Em `arquivo`, o caminho relativo fica como está e o absoluto vira
`fora-<8 dígitos>/<nome>`, em que o código sai da pasta. Nos `avisos`, sobra só o nome do arquivo.

## Folhas (`folhas/f<N>.json`)

Vetor nativo, em milímetros de papel, com Y para cima e origem no canto inferior esquerdo. Não é PDF nem
imagem. Campos: `id`, `nome`, `largura`, `altura`, `formato`, `vistas` (id, nome, `escala`, `caixa`,
`origem`) e `itens`. Cada item tem `t`:

| `t` | Campos |
|---|---|
| `l` linha | `p` (x, y, x, y, ...), `e` (0 visível, 1 fina, 2 oculta, 3 centro, 4 grossa), `w` espessura opcional |
| `f` polígono cheio | `p` |
| `x` texto | `p` (linha de base), `s`, `h` (altura), `a` (graus), `al` (0 esquerda, 1 centro, 2 direita), `b` negrito |

Opcionais em qualquer item: `c` cor própria, `o` id do objeto do desenho, `er` objeto com problema. Cotas,
carimbo e tabelas já vêm como linhas e textos.

## O visualizador no PLM (B339)

A página `visualizador.html` tem, além do que está acima, as abas Zonas, Montagem e Comparar:

- **Zonas**: região do produto em caixa (modo "totalmente dentro" ou "toca"), faixa de volume, material,
  texto; lista com massa e volume somados; isolar e destacar o resultado; peças por faixa de um eixo.
- **Montagem** (só em `tipo` `montagem`): resumo, interferências e folgas de `analise`, e onde é usado
  (peças com o mesmo código ou a mesma malha, com o caminho na árvore).
- **Comparar**: dois pacotes pelos IDs estáveis. Lista adicionados, removidos, movidos (matriz do nó),
  alterados (nome, código, material, massa, volume, área, triângulos, visibilidade), mudança nos totais e
  interferências que surgiram ou sumiram. Pinta o que o pacote aberto tem de diferente e troca de lado.

Entradas extras da página: segundo pacote embutido (`pagina_html_completa`), `?cmp=URL` junto com
`?src=`, e `postMessage({fkv, comparar, meta})`. `meta` é opcional e leva `estado`, `revisao`, `versao`,
`pn` e `comparando`; aparece ao lado do título. Ele não vai no pacote porque o estado muda depois.

### Montagens do projeto e árvore do produto (B339, B364, ADR 0096)

Peça do índice tem um pacote por versão (`.visualizacao/<id>-<hash>.fkv`). Montagem e arquivo fora do
índice têm um pacote por **assinatura**: `.visualizacao/arquivos/<nome>-<assinatura>.fkv`, em que a
assinatura junta o conteúdo do arquivo e as assinaturas dos filhos. Mudou uma peça de baixo, muda a
assinatura; ficam os 6 pacotes mais novos de cada arquivo. Pela árvore do produto, "Ver no navegador" abre
o pacote do nó (gerado se faltar) e "Comparar com a anterior" abre junto o pacote anterior (na peça, o da
versão de antes; na montagem, o da assinatura anterior), com a aba Comparar da página. A miniatura de cada
nó da árvore sai do mesmo pacote (`fenkra_pacote::miniatura`).

## Realidade aumentada (B184, ADR 0144), Experimental

Não é um `.fkv`: é uma pasta para publicar, com `index.html`, `modelo.glb` e `modelo.usdz` (um para cada sistema de celular),
em metros e Y para cima. A página reconhece o aparelho, mostra um botão só ("Ver no ambiente") que abre o visualizador dele e traz o código QR do endereço. Precisa
de HTTPS público; arquivo local não abre. Só sai o que está visível, sem nome de peça.

## Página para o cliente (B604)

Um arquivo `.html` para quem não usa CAD: capa com o nome e o logotipo de quem envia, três gestos
explicados (girar, aproximar, mover), botões grandes em português e inglês e fundo em degradê. Traz Peças
(realça no 3D), Separar, Montagem (os passos de explosão ao contrário, animados), Ver por dentro, Medir,
Desenhos, Fundo e, quando existem, Instruções (passo a passo), Situações (estados de exibição), Números
(balões) e Foto (salva a vista em PNG). Avisos, análise, anotações, capturas e propriedades próprias não
vão. O pacote continua o mesmo; muda a página, que recebe a chave `cliente` no JSON de
`fkv-meta` e uma política de segurança que proíbe qualquer pedido de rede.

No aplicativo: Exportar visualização, "Página para o cliente". No `fenkra-cli visualizar`, a capa vem de
`.visualizacao.json` na pasta:

```json
{
  "simplificada": false,
  "cliente": {
    "remetente": "Oficina Exemplo",
    "logotipo": "logo.png",
    "titulo": "Bancada de montagem",
    "mensagem": "Segue o projeto para sua aprovação.",
    "fundo": "forja",
    "desenhos": ["bancada.fkd"]
  }
}
```

Nada é preenchido sozinho. `fundo` é `forja`, `prancheta`, `ceu`, `noite`, `estudio` ou duas cores
`#rrggbb,#rrggbb`. O logotipo é PNG, JPG, SVG ou WebP de até 512 KB, dentro da pasta.

Na saída para o cliente saem sempre os avisos, a análise de interferências e os caminhos das peças. Com
`simplificada` (ou `--decimar`) fica só a **casca externa** (`preparar` em `fenkra-pacote/src/cliente.rs`):
os triângulos que se veem de fora, um corpo por cor, sem árvore de peças, nomes, atributos, anotações,
lista, passos, desenhos nem pontos exatos; o manifesto leva `simplificado: true` e a caixa externa em
`atributos.dimensoes_mm`. A forma de fora continua medível na malha.

## Segurança

O pacote não carrega código. O visualizador só lê dados, escapa todo texto antes de pôr na página e não
faz pedido de rede por conta própria (só busca o `.fkv` quando recebe uma URL).

## Conformidade

O teste `crates/fenkra-pacote/tests/corpus.rs` gera pacote de peça, montagem e desenho, abre pelo leitor de
referência, valida as referências (nós, malhas, folhas, IDs únicos, pais) e confere números contra o
documento.

`tests/conformidade.rs` (B181) abre **cinco pacotes de referência** (`tests/referencia/`: peça, peça
decimada, montagem com passos, montagem compactada e desenho) em cada leitor: o Rust (`Pacote::ler` e
`validar`, que também confere passos e balões contra a árvore e a lista) e o da página (o trecho de
`visualizador.html` que abre o ZIP e o GLB, rodado pelo Node por `tests/leitor_web.mjs`). Os dois
precisam dar o mesmo resumo, com a soma de cada acessor depois de decodificar. A mesma bateria gera os
cinco de novo e confere a ida e volta (ler, regravar, mesmos bytes) e a medição entre centros de furo
em 1e-6. Os gravados mudam só com `FENKRA_FKV_REFERENCIA=1`, quando o formato muda de propósito.

## Abrir o arquivo (B365)

- **Padrão:** Arquivo, Exportar visualização grava uma página `.html` autocontida. Duplo clique abre no
  navegador, sem internet. O `.fkv` puro é a opção avançada do mesmo painel. Depois de gravar, o painel
  oferece "Abrir no navegador".
- **`Fenkra Visualizador.html`** vai na pasta do release. Abra-a e arraste o `.fkv` para a tela, ou toque
  em Abrir e escolha o arquivo. Quem gera é `fenkra --gerar-visualizador <saida.html>` (o modelo em `web/`
  tem marcas a preencher, então não se copia o arquivo cru).
- **Duplo clique no `.fkv` (Windows):** Configurações, Camadas e perfil, "Associar o .fkv ao Fenkra".
  Grava duas chaves em `HKCU\Software\Classes`, só com o clique, e há "Desfazer a associação". O duplo
  clique chama `fenkra --abrir-fkv "%1"`, que grava uma página temporária e a abre no navegador sem subir a
  janela do programa (ADR 0072).

### Celular: o que foi testado e o que funciona

Teste feito no navegador interno do Fenkra, emulando 375x812 com agente de usuário de Android (Pixel 8),
servindo a pasta por `http://127.0.0.1`:

| Caso | Resultado |
|---|---|
| Página `.html` com o pacote dentro, aberta por **link** | Funciona: carrega, mostra a peça em 3D, sem rolagem horizontal, painel embaixo, botões de toque |
| `Fenkra Visualizador.html` vazia | Funciona: mostra a instrução clara; escolher o `.fkv` pelo campo de arquivo carrega o modelo |
| Abrir o arquivo **local** (`file://`) | **Não foi possível testar**: o navegador interno recusa `file://`. Em celular real isso depende do aparelho e do sistema |

Sem rodeios: **o caminho garantido no celular é abrir por link.** Publique o `.html` em qualquer endereço
(site, nuvem com link direto, servidor da equipe) e abra o link. Abrir um arquivo recebido por mensagem
ou e-mail costuma funcionar no Android (o Chrome abre `.html` pelo gerenciador de arquivos) e não é
confiável no iPhone; isso é do sistema, não do visualizador. O painel do comando diz o mesmo.
