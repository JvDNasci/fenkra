# ADR 0118 - Carimbo importado e aparência no desenho técnico (B602, B607)

Data: 2026-12-25. Situação: aceito.

## Contexto
Montar carimbo e folha linha por linha é caro, e quem já tem o desenho em DXF ou DWG quer reaproveitá-lo.
Num desenho de conjunto, a pessoa quer mostrar uma peça em traço grosso com o resto como referência, e
editar várias camadas de uma vez.

## Decisão
- O carimbo importado é uma "arte" dentro do modelo de folha (`ModeloFolha.arte`): traços, textos,
  cheios e camadas de origem, em mm do papel, mais os campos com propriedade, confiança e origem. O
  editor de células do B512 continua para carimbos montados no programa.
- Campos são reconhecidos por regra: atributo de bloco, marca `{{campo}}` e rótulo conhecido com espaço
  ao lado. Só atributo conhecido e marca ligam sozinhos; o resto é sugestão a confirmar.
- A aparência de um traço se resolve em linha, peça, vista e camada, da mais específica para a mais geral.
- A aparência por peça fica presa à vista e à identidade do componente. As linhas do conjunto são
  reconhecidas comparando com a projeção da peça sozinha, refeita quando o arquivo muda; o número da
  linha nunca é guardado.
- Camadas pertencem ao desenho. Sem camadas, o desenho sai como antes. PDF, SVG, DXF e DWG partem de
  `layout::sheet_impressa`, a mesma folha da tela sem as camadas que não imprimem.

## Consequências
- Uma peça em destaque custa mais uma projeção por vista (guardada em memória).
- Arestas coincidentes de duas peças ficam com a aparência da peça destacada.
- Aparência por linha avulsa e por corpo ainda não tem interface.
