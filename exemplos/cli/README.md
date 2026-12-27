# Exemplos prontos do fenkra-cli

**Português** · [English](README.en.md)

Cada arquivo tem um pedido JSON por linha e roda direto, numa pasta vazia:

```bash
mkdir saida
fenkra-cli --pasta saida servir < quadro_soldado.jsonl
```

No PowerShell:

```powershell
Get-Content quadro_soldado.jsonl | fenkra-cli --pasta saida servir
```

| Arquivo | O que faz | O que grava |
|---|---|---|
| `quadro_soldado.jsonl` | Quadro de tubo 40x3 em U invertido, meia esquadria, duas sapatas e quatro cordões de filete de 3 mm | `quadro.fkp`, `.fkx`, `.step`, `.pdf`, `.svg`, `.dxf`, `.fkd` |
| `suporte_chapa.jsonl` | Suporte em U de chapa de 2 mm com quatro furos e duas abas | `suporte.fkp`, `.step`, `suporte_corte_laser.dxf` (planificada), `.pdf`, `.svg`, `.dxf` |
| `montagem_parafusos.jsonl` | Duas chapas de 8 mm unidas por dois M8x25, furo de 9 mm (0,5 mm de folga por lado) | `uniao.fka`, `.step`, `.pdf`, `.svg`, `.dxf` |

`placa_furada.json` é um [roteiro](../../docs/formatos/roteiro.md), com parâmetros, repetição e condição. Copie
para a pasta do projeto e rode com outras medidas:

```bash
fenkra-cli --pasta saida roteiro placa_furada.json colunas=5 cantos=0 --saida placa.fkx
```

`fenkra-cli ajuda COMANDO` explica cada comando. Nada é sobrescrito: para rodar de novo, use
outra pasta.

O cordão de solda aceita faces encostadas ou com folga de até `folga_max` (padrão 1 mm); a folga sai
em `lista_de_solda`. Acima do limite o cordão não é aplicado e há aviso.

Para rodar os três e conferir tudo de uma vez:

```bash
python scripts/provar_exemplos_cli.py caminho/do/fenkra-cli
```

## Contas de conferência

Calculadas à mão a partir das medidas dos arquivos. Massa em aço a 7850 kg/m³.

### Quadro soldado

| O quê | Conta | Valor |
|---|---|---|
| Área do tubo 40x3 (canto vivo) | 40² − 34² | 444 mm² |
| Comprimento pelo eixo (a meia esquadria não muda o volume) | 500 + 800 + 500 | 1800 mm |
| Volume dos tubos | 444 × 1800 | 799 200 mm³ (6,274 kg) |
| Duas sapatas, lado 40 + 2 × 20 = 80 | 2 × 80 × 80 × 8 | 102 400 mm³ (0,804 kg) |
| Total | | 901 600 mm³ (7,078 kg) |
| Caixa | X de −40 a 840, Y de −40 a 40, Z de −8 a 520 | 880 × 80 × 528 mm |
| Lista de corte (ponta longa) | duas colunas 500 + 20; travessa 800 + 2 × 20 | 2 × 520 e 1 × 840 mm |
| Solda nas sapatas | 4 faces × 40, duas vezes | 160 + 160 mm |
| Solda nos cantos | uma linha da largura do tubo, duas vezes | 40 + 40 mm |
| Total soldado | | 400 mm |

### Suporte de chapa

| O quê | Conta | Valor |
|---|---|---|
| Base com quatro furos de 9 | (100 × 60 − 4 × π × 4,5²) × 2 | 11 491,06 mm³ |
| Dobra de cada aba (raios 2 e 4) | π/4 × (4² − 2²) × 60 | 565,49 mm³ |
| Perna reta de cada aba | 40 × 2 × 60 | 4 800 mm³ |
| Total | 11 491,06 + 2 × 5 365,49 | 22 222,03 mm³ (0,174 kg) |
| Caixa | 100 + 2 × 4; 60; 2 + 2 + 40 | 108 × 60 × 44 mm |
| Compensação da dobra | π/2 × (2 + 0,44 × 2) | 4,524 mm |
| Planificada | 100 + 2 × (4,524 + 40) por 60 | 189,048 × 60 mm |

### Montagem com parafusos

| O quê | Conta | Valor |
|---|---|---|
| Cada chapa com dois furos de 9 | (80 × 60 − 2 × π × 4,5²) × 8 | 37 382,13 mm³ (0,293 kg) |
| Cabeça do M8 (dk 13, k 8) | π × 6,5² × 8 | 1 061,86 mm³ |
| Haste do M8x25 (sem o relevo da rosca) | π × 4² × 25 | 1 256,64 mm³ |
| Sextavado interno (s 6, fundo k/2 = 4) | √3/2 × 6² × 4 | −124,71 mm³ |
| Cada parafuso | | 2 193,79 mm³ (0,017 kg) |
| Total | 2 × 37 382,13 + 2 × 2 193,79 | 79 151,85 mm³ (0,621 kg) |
| Caixa | 80 × 60; Z de 16 − 25 = −9 a 16 + 8 = 24 | 80 × 60 × 33 mm |
| Folga do furo | (9 − 8) / 2 | 0,5 mm por lado |

A haste passa 9 mm além das duas chapas (25 − 16): o exemplo não leva porca.
