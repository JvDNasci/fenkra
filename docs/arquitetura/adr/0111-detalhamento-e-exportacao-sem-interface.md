# 0111. Detalhamento e exportação sem interface

Data: 25/12/2026. Estado: aceito.

## Contexto

O `fenkra-cli` só exportava STEP e não desenhava. Os escritores de outros formatos e o desenho 2D já
existiam em `fenkra-conversor`, `fenkra-solidos` e `fenkra-desenho`.

## Decisão

- O `fenkra-cli` passa a depender de `fenkra-desenho`. Não há segundo gerador de desenho: a folha é o
  mesmo `Drawing` que o aplicativo abre (`.fkd`).
- A disposição automática mora em `fenkra-desenho::detalhar`: recebe um pedido (formato, escala,
  vistas, anotações) e refaz a folha inteira. Os comandos em passos só mudam o pedido.
- `exportar` escolhe o escritor pela extensão, gera em pasta temporária e copia para a pasta do
  projeto só depois de conferir que nada será sobrescrito.
- DWG conforme o [ADR 0112](0112-dwg-nativo-por-acadrust.md).

## Consequências

- Mover uma vista à mão não sobrevive a um novo `detalhar`; o ajuste fino é no aplicativo, sobre o
  `.fkd`.
- O símbolo de solda e os balões vão para a isométrica, para não disputar espaço com as cotas.
- A solda pede faces que se toquem: membro com folga na junta não recebe cordão.
