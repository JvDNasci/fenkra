# Glossary — Fenkra

[Português](glossario.md) · **English**

The project's own terms. Use these instead of commercial names from other CAD programs. The Portuguese
column is the term used in the Portuguese interface and documents.

## Document and tree

| Term | Portuguese | Meaning |
|---|---|---|
| Part | Peça | Document with features that produce one or more bodies |
| Assembly | Montagem | Document that positions components (parts and subassemblies) |
| Master geometry | Geometria mestre | Skeleton document with geometry and parameters that drive other parts |
| Drawing | Desenho | 2D document with sheets, views, dimensions and tables |
| Tree | Árvore | Document organization: Origin, References, Parameters, collectors, folders and features |
| Origin | Origem | Origin point, X/Y/Z axes and XY/XZ/YZ planes, fixed in every document |
| References folder | Pasta Referências | Fixed folder with reference geometry and geometry received by link |
| Parameters folder | Pasta Parâmetros | Fixed folder with the document parameters |
| Custom folder | Pasta personalizada | User folder to organize features; does not change execution order |
| Body collector | Coletor de corpos | Named container that groups bodies; can be the active target of features |
| Body | Corpo | Independent solid or surface |
| Feature / command | Feature / comando | Recorded operation that creates or modifies geometry |
| Timeline | Linha de tempo | Sequence of commands in execution order |
| Rollback marker | Marcador de rollback | Point in the timeline after which commands are disabled |

## Parameters and links

| Term | Portuguese | Meaning |
|---|---|---|
| Parameter | Parâmetro | Value with name, unit and optional expression |
| Property | Propriedade | Identification data: PN, description, material, part type, custom ones |
| PN | PN | Part number |
| Relational design | Projeto relacional | Way of designing in which parts update through links from masters or other parts |
| Publication | Publicação | Element or parameter a document makes available for others to link to |
| Link | Link | Associative connection to a publication: geometry, parameter, position or body |
| Active / frozen / broken link | Link ativo / congelado / quebrado | Synchronizes / keeps the last value / target not found |
| Geometric variable | Variável geométrica | Named, typed element (point, curve, plane, surface...) usable as feature input and in expressions |
| Redirect | Redirecionar | Point a variable or link to another element, updating whoever uses it |
| Replace reference | Substituir referência | Change a command's input while keeping the command and its dependents |
| Non-destructive editing | Edição não destrutiva | Modify by re-editing the existing object, without deleting and recreating it |
| Persistent reference | Referência persistente | Stable identification of a face/edge/vertex across recomputes |

## Modules

| Term | Portuguese | Meaning |
|---|---|---|
| Smart hole | Furo inteligente | Hole generated from the fastener standard and size |
| Parametric thread | Rosca paramétrica | Thread defined by standard, size, pitch and class; cosmetic or modeled |
| Path rib | Nervura por caminho | Rib generated from an open curve, extended to the walls |
| Pocket (cut) | Recorte | Material removal from a sketch |
| Joint | Junta | Kinematic relation between components |
| Drive | Drive | Motion imposed on a joint to animate a mechanism |
| View / context / edit modes | Modos visualizar / contexto / editar | Component loading levels in assemblies |
| Linked / locked / out-of-date view | Vista ligada / travada / desatualizada | States of the link between a drawing view and the 3D model |
| Base / edge / contour flange | Flange base / de aresta / contínua | Sheet metal features: initial, on edges, following surfaces |
| Flat pattern | Planificação | Unfolded sheet for cutting |
| Structural member | Membro estrutural | Profile swept along a segment of the skeleton |
| Member joint | União | Treatment where members meet (miter, butt, fit...) |
| Cut list | Lista de corte | Table of members with length, angles, quantity and weight |
| Version | Versão | Automatic snapshot of a document |
| Revision | Revisão | Version released and frozen by the user (A, B, C...) |
| Product structure | Estrutura de produto | Tree of product items with PN, quantity and revision |

## Avoid (third-party brands or terms)

Do not use names of vendor products or vendor feature names. Use the terms above.
