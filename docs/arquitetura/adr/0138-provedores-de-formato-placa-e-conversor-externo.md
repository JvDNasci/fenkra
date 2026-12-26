# ADR 0138: formatos novos, placa eletrônica e conversor externo opcional

Data: 25/12/2026. Itens: B600, B142 e B212. Continua a [0090](0090-dwg-por-processo-externo-e-3dm.md) e a [0111](0111-detalhamento-e-exportacao-sem-interface.md).

## Contexto

Faltavam formatos públicos pequenos (OFF, 3DS, USD em texto, PLT), a placa eletrônica e uma resposta honesta para
formato fechado, que o Fenkra não decifra.

## Decisão

1. **Formato público entra no conversor, em Rust e sem dependência nova.** Cada um declara o que leva, e a sonda confere
   a declaração gravando e lendo. Contagem do cabeçalho é comparada com o tamanho do arquivo antes de reservar memória,
   e o arquivo inteiro tem teto de 2 GB.
2. **O USD é lido em texto, sozinho ou no USDZ.** A versão binária é reconhecida e a mensagem pede o texto.
3. **A placa vira receita, não corpo pronto.** Borda, recortes e furos ficam num esboço, e a espessura num parâmetro.
   Componente é o contorno extrudado pela altura da biblioteca. O que a biblioteca não traz não é inventado: fica de
   fora e é contado. Furo de via também, porque não serve à montagem.
4. **IDX é Experimental.** Foi escrito sem especificação nem arquivo de fora. O relatório avisa, e curva que o leitor não
   conhece é erro, não aproximação.
5. **Formato fechado só por conversor que a pessoa instalou.** Uma ficha JSON diz o programa, os argumentos, as
   extensões e a limitação. O Fenkra roda o programa como processo separado, com prazo, numa pasta temporária, e importa
   o STEP (ou outro formato público) que sair. O relatório mostra o nome, a origem e a limitação da ficha. O Fenkra não
   traz ficha pronta nem indica programa.

## Consequências

- Quem abre o arquivo por conversor externo recebe geometria, sem a árvore de comandos do original.
- A ficha roda um programa com os direitos da pessoa. Por isso só vale a que está na pasta de configuração dela, nunca
  uma que venha junto do projeto.
- Cancelar a importação encerra o `fenkra-conv`, mas não o programa externo que ele abriu: esse termina sozinho.
- Ficam de fora: USD binário, nuvem de pontos (XYZ, PTS, E57), leitura de NC1 e gravação de FBX.
