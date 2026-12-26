# ADR 0162 — Verificação com a envoltória da análise e juntas rebitadas

## Decisões

- `verificar_soldas` com campos da análise usa as combinações de `analisar_estrutura` (cargas majoradas) e guarda,
  por cordão e por ligação, a combinação pior. A análise ganha ligações por encosto (barras além de `origem`).
- Membro deixado fora da análise vale como chapa no cordão, salvo quando o cordão corre ao longo da barra (mais de
  dois lados da seção): aí não se inventa esforço de ponta.
- Ligação com momento no eixo fraco ou torção acima de 5 % não sai "verificada" (a conta é num plano só).
- Rebite só com número publicado (T.O. 1-1A-9, valores nominais); sem tabela, "não verificada".
- Barra chata: sem reserva plástica no eixo forte.
- Cantoneira parafusada com momento ou normal do pórtico na ponta não sai "verificada" (a conta é só de cortante).
- Na placa de topo o contato no furo é conferido à parte: não entra na interação de tração com corte do parafuso.
