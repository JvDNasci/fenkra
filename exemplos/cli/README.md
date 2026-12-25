# Exemplos prontos do fenkra-cli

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

`fenkra-cli ajuda COMANDO` explica cada comando. Nada é sobrescrito: para rodar de novo, use
outra pasta.

O cordão de solda pede faces que se toquem. Por isso o quadro usa folga 0 na meia esquadria; com
`folga` maior que zero no membro as faces se afastam e a solda recusa, dizendo a distância.
