# PDM / PLM

**Português** · [English](pdm-plm.en.md)

Estado do módulo no Fenkra (alpha.26). Comparação com outros CADs em [benchmark/pdm-plm.md](../benchmark/pdm-plm.md).

## ✅ Pronto

- **Versões e revisões** (Projeto em pasta) — fenkra-project: Version (com autor e comentário), Revision, restaurar versão como versão nova, diário só-acréscimo (`.diario.jsonl`). ADR 0018.
- **Estados com tabela de transições** — `estados::Ciclo` em JSON (modelo de três estados e modelo com aprovação), papel e motivo por transição, esquema de revisão (letras, números, prévia 0.x) e lista de conferência na liberação.
- **Pacote de fábrica** (B612) — um botão na janela Mudanças e liberação, `fenkra-cli pacote_fabrica` e a ferramenta MCP de mesmo nome geram, em pasta ou ZIP, PDF, STEP, DXF planificado de cada chapa, NC1 dos perfis, lista de peças e lista de corte, com nomes por regra e aviso do dado que falta antes de gravar.
- **Custos pela linha de comando** (B118) — `fenkra-cli custos PECA|X.fka` e a ferramenta MCP `custos`: custo, margem e preço com o modelo de preços da pasta, pendências no lugar de zero e CSV.
- **Regras de part-number por máscara e ambientes** — `pn`: `{PREFIXO}`, `{ANO}`, `{TIPO}`, `{AMB}`, `{CAMPO:nome}`, `{SEQ:N}`; prévia ao vivo em cinza; o contador só avança depois de gravar.
- **Salvar como com referências e Empacotar** — `salvar_como` (4 modos, tabela de referências, conflitos) e `pacote` (pasta ou zip, manifesto, colisões listadas, verificação reabrindo o pacote).
- **Ramos e mesclagem de documento (B130, núcleo)** — `ramos`: ramo por documento com faixa de ids própria, mesclagem de 3 vias por `Id` de feature (campos, parâmetros, ordem), conflito só no mesmo campo, escolha por lado, aviso de sobreposição, linha principal protegida por papel com pedido revisado e conferência antes de entrar. Falta a interface (lista de ramos e lado a lado no 3D).
- **Onde é usado e reparar links** — `relacoes`: lista de quem usa a peça (com o nó da montagem), cabeçalhos sem abrir o documento, diagnóstico e reparo de referências.

## 🟡 Parcial

- **Estados de ciclo de vida** (Estados) — DocState sem fluxo de aprovação. `CTX-PLM`
- **Banco de produtos e estrutura (BOM)** (Índice JSON) — Índice JSON com hash blake3; sem banco nem estrutura de produto. `CTX-PLM`
- **Regras de part-number e ambientes** (PN com prefixo fixo) — fenkra-project: prefixo FK- + contador, bloqueio de duplicado; sem regra com campos nem ambientes. `CTX-PN`
- **Cofre em pasta compartilhada** (Projeto em pasta (sem trava)) — Projeto em pasta já existe; falta trava e detecção de conflito (RF-GPR-025). `CTX-PN`

## ❌ Ainda não existe

- **Check-in/out e multiusuário** (—) —  `CTX-PLM`
- **Onde é usado e comparação** (—) —  `CTX-PLM`
