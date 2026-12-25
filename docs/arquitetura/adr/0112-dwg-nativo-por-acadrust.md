# 0112. DWG nativo pelo crate acadrust

Data: 25/12/2026. Estado: aceito. Revê o [0090](0090-dwg-por-processo-externo-e-3dm.md) no que toca ao DWG.

## Contexto

O DWG dependia do LibreDWG instalado à parte, e a maioria das máquinas não o tem. A pessoa responsável
autorizou o crate `acadrust` e a licença MPL-2.0 para ele.

## Decisão

- `fenkra-conversor` usa `acadrust = "=0.6.9"` sem os recursos padrão (nada de render, export, import,
  civil ou paralelismo). O código do crate não é alterado.
- O DWG nativo é o padrão de gravação (2018; 2000 como opção) e de leitura. O LibreDWG externo fica como
  alternativa (`FENKRA_DWG=libredwg`, e na leitura quando o nativo falha e ele existe). O DXF continua
  sendo o caminho seguro.
- Tudo passa pelo DXF: o DWG é o DXF de sempre convertido. Cotas, símbolos e tabelas da folha saem
  decompostos em linhas e textos, não como entidades de cota ou tabela.
- Arquivo de fora: limite de 100 MB, teto de 512 MB descompactados, pânico vira erro e, com o
  `fenkra-conv` ao lado, a leitura roda nele.
- MPL-2.0 entra no `deny.toml` só como exceção para este crate.

## Riscos

- O projeto tem menos de um ano; a versão fica presa e a troca de versão pede a mesma validação.
- Comentários do leitor citam o LibreDWG (GPL) como referência de formato. A origem declarada do código
  é o ACadSharp (MIT) e a especificação pública do formato. Se surgir indício de cópia de código GPL, o
  crate sai e volta o caminho do ADR 0090.
- A prova de compatibilidade é contra os programas de desenho reais; ida e volta pelo próprio leitor
  não basta.
