# Fenkra CAD

> *Projete. Dobre. Monte. Renasça.*

[English](README.md)

O Fenkra é um CAD 3D paramétrico open source para projeto mecânico, escrito em Rust. Dá para usar com o mouse, pela
linha de comando ou com uma IA que monta e confere a peça para você, no seu próprio computador.

![Avião agrícola modelado no Fenkra](docs/media/readme/aviao.jpg)

> **Estado: alfa.** Bom para experimentar e para projetos de teste. Comandos e detalhes dos arquivos ainda podem mudar,
> então guarde cópia do seu trabalho. A interface está em português e inglês.

## O que ele faz

| Área | Inclui |
|---|---|
| Modelagem | Esboços com restrições, sólidos, superfícies, chapa metálica com planificação, estruturas e soldas |
| Montagem | Restrições, juntas, mecanismos, interferência, lista de peças e biblioteca de normas |
| Documentação | Desenhos ligados ao modelo, cortes, cotas, tabelas e anotações 3D; PDF, SVG, DXF e DWG |
| Análise (experimental) | Tensão numa peça, pórticos, escoamento simples e ergonomia |
| Fabricação (experimental) | Usinagem de fresa e torno com simulação e G-code, aproveitamento de chapa, custos e compósitos |

As análises servem para pré-dimensionar. Elas não substituem o trabalho de um engenheiro habilitado.

| Análise de pórtico | Simulação de usinagem |
|---|---|
| ![Momentos num pórtico de aço](docs/media/readme/estrutural.jpg) | ![Simulação do caminho da ferramenta num bolsão](docs/media/readme/usinagem.jpg) |

## Use com uma IA

O `fenkra-mcp` é um servidor local para qualquer programa de IA que aceite o Model Context Protocol (MCP). A IA recebe
os mesmos comandos que você: esboçar, extrudar, furar, dobrar, montar, medir, olhar a peça e gerar o desenho. O resultado
é uma peça editável, com histórico, e não uma malha morta.

1. Mostre a configuração deste computador. A pasta precisa existir, e é a única que a IA consegue ler e gravar:

   ```bash
   fenkra-mcp --configuracao --pasta C:/projetos/minha-peca
   ```

2. Cole o resultado na configuração de MCP do seu programa de IA e reinicie-o.
3. Peça uma peça: *"Faça uma placa de 100 × 60 × 10 mm com quatro furos de 8 mm a 10 mm das bordas e confira o volume."*

O servidor não abre conexão de rede, e dados de STEP importado ficam bloqueados até você liberar. O que o seu programa
de IA manda para o modelo depende dele. Detalhes no [guia do MCP](docs/automacao/mcp.md).

## Instalar

O instalador do Windows é gerado por `scripts/release.ps1`. Ele instala só para o seu usuário, sem pedir administrador.
Quando uma versão for publicada, ela aparece em [Releases](https://github.com/jvdnasci/fenkra/releases).

Para compilar, você precisa do Rust, das ferramentas C++ do MSVC e do OpenCASCADE pelo vcpkg:

```bash
cargo run -p fenkra-app --release
```

Passo a passo: [guia de desenvolvimento](docs/desenvolvimento.md). Hoje só o Windows x64 é testado.

## Saiba mais e contribua

- [Índice da documentação](docs/README.md) · [Backlog](docs/backlog/backlog.md) · [Decisões de arquitetura](docs/arquitetura/adr/)
- [Como contribuir](CONTRIBUTING.md). O primeiro pull request pede o aceite do [CLA](CLA.md).
- Achou um defeito? [Abra uma issue](https://github.com/jvdnasci/fenkra/issues) com a versão, os passos e, se puder
  compartilhar, o arquivo.

## Licença

[LGPL-2.1-or-later](LICENSE). Geometria do [OpenCASCADE](https://dev.opencascade.org/). Os outros componentes estão em
[NOTICE](NOTICE) e [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES).
