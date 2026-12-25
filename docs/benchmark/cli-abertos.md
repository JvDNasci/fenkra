# Detalhamento sem interface: o que os programas abertos oferecem

Estudo de 25/12/2026, só de documentação pública (fontes em
[procedencia.md](../arquitetura/procedencia.md)). Nada foi copiado; os nomes abaixo são descrições
nossas.

## O que passou a existir no `fenkra-cli` e no `fenkra-mcp`

Folha com legenda e escala automática, vistas em 1º diedro e isométrica, corte, planificada, cotas
gerais e de furos, balões, símbolo de solda, tabelas (peças, corte, solda, dobras, furos) e saída em
PDF, SVG, DXF e DWG (este com o LibreDWG instalado).

## Lista priorizada do que falta

A coluna "No núcleo" diz se o `fenkra-desenho` já tem o recurso e falta só o comando.

| Prioridade | Recurso | O que o FreeCAD (TechDraw) oferece | No núcleo | Custo |
|---|---|---|---|---|
| 1 | Vista de detalhe ampliada | sim | sim (`ViewKind::Detail`) | baixo: `adicionar_vista vista=detalhe` com centro e raio |
| 2 | Tolerância e ajuste ISO 286 na cota ("H7", "g6") | sim | sim (limites saem da inspeção) | baixo: comando que escolhe a cota e a classe |
| 3 | Cota pedida à mão (entre dois pontos, raio, diâmetro, ângulo) | sim | sim (`DimKind`) | médio: endereçar pontos do modelo por comando |
| 4 | Linhas de centro em círculos e em círculo de furação | sim | parte (centros automáticos) | baixo |
| 5 | Cotas em cadeia e a partir de uma referência | sim | parte (ordenadas) | médio |
| 6 | Modelo de folha do usuário com campos da legenda | sim (folha em SVG com campos) | sim (`modelo_folha`) | baixo: campo `modelo` e `campos` no `detalhar` |
| 7 | Acabamento superficial e texto livre com chamada | sim | sim (`NoteKind::Roughness`, `Text`) | baixo |
| 8 | Várias folhas por desenho (uma por peça da montagem) | sim | sim (`Sheet`) | médio |
| 9 | Vista interrompida (peça longa) | sim | não | alto |
| 10 | Corte complexo por um perfil | sim | parte | médio |
| 11 | Hachura por material escolhida na folha | sim | parte | baixo |
| 12 | DXF da planificada com linhas de dobra ligáveis | o add-on de chapa separa em camadas | já separado em camadas | feito |
| 13 | Script em linguagem de programação | Python | não (lista fechada, por segurança) | fora: a API Python já chama os comandos |

## Diferenças de abordagem

- No FreeCAD o desenho sem interface é montado por script; a documentação lista a exportação da folha
  como comando da interface. No Fenkra um comando (`detalhar`) faz a folha inteira e devolve, em
  JSON, as cotas, as tabelas e a conferência de sobreposição, sem abrir janela.
- A lista de comandos é fechada: não há execução de código, o que mantém o servidor seguro para um
  agente.
