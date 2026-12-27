# Sketch

**Português** · [English](sketch.en.md)

Estado do módulo no Fenkra (alpha.26). Comparação com outros CADs em [benchmark/sketch.md](../benchmark/sketch.md).

## ✅ Pronto

- **Linha e perfil encadeado** (Linha) — Tool::Line; restrições automáticas ao desenhar.
- **Círculo e arco** (Círculo, círculo 3 pontos, arco 3 pontos, arco pelo centro) — Tool::Circle, Circle3, Arc3, ArcCenter.
- **Restrições geométricas** (Restrições) — Kind: Coincident, Horizontal, Vertical, Parallel, Perpendicular, Equal, Tangent, Concentric, Midpoint, PointOnCurve, Fixed, Symmetric…
- **Cotas (restrições dimensionais)** (Cota (smart)) — Tool::Dimension (+H, V, ângulo, raio, diâmetro); expressões com parâmetros e vírgula decimal.
- **Solver e estado do sketch** (Solver com estado) — Teste sub_restrito_e_conflito; arrastar_ponto_preso_mantem_restricoes. `BM-SKT-04`
- **Snaps e inferência** (todas as ferramentas de desenho) — Glifo por tipo de snap, também ao arrastar; linhas de inferência H, V, ⊥, ∥ e alinhamento; cota troca raio e diâmetro e ângulo e suplemento pela posição (`sketch_snap.rs`, `sketch_cota.rs`). Opções "Snap vira restrição" e "Juntar pontos ao soltar", ligadas de início; Ctrl no arraste ignora os snaps, e junção que criaria conflito é desfeita.
- **Painel do comando** (todas as ferramentas) — Estado do passo, modo, parâmetros e avançado; Retângulo, Círculo, Arco e Canto são comandos com modo, a tecla M percorre e os campos são os da viewport (`sketch_painel.rs`).
- **Arraste direto** (Selecionar) — Arco e spline pelo corpo, mantendo restrições; setas de grau de liberdade vindas do espaço nulo do Jacobiano; pega de valor em filete, offset e offset de cadeia, que leva a cadeia inteira (`sketch_arraste.rs`).
- **Barra de restrições** (Selecionar) — Abre ao selecionar e fica aberta; fantasma resolvido, vermelho se conflitar, com orçamento de tempo (`sketch_barra.rs`).
- **Perfil sombreado e o que mostrar** (painel, Mostrar) — Contorno fechado sombreado por `loops`; caixas de perfil, pontos, cotas, restrições, construção e projetadas; fatiar corpos no plano só na tela (`sketch_sombra.rs`). Clicar na sombra seleciona as curvas da região com os laços internos; Shift soma, Ctrl tira. A sombra não entra nos modos de análise.
- **Offset de curvas** (Offset) — Tool::Offset. O eixo do sketch e a distância zero são recusados com mensagem.
- **Espelhar e simetria** (Espelhar) — Tool::Mirror. Ponto sobre a linha é compartilhado pelas duas metades, o que já é simétrico não se repete, o raio do círculo segue o original e a alça da spline vai junto (`sketch_espelho.rs`).
- **Cliques que prendem** (todas as formas) — Qualquer clique de qualquer forma guarda o que o glifo do snap mostrou; forma impossível diz o motivo e não deixa ponto solto (`sketch_prende.rs`).
- **Checar contornos** — Pontas abertas, encontros de três ou mais curvas e pontos sobrepostos, contados como o perfil se fecha (`sketch_sobre.rs`).
- **Filete e chanfro de sketch** (Filete, chanfro) — Tool::Fillet, Chamfer. Cantos seguidos de mesmo valor ficam iguais ao primeiro, com uma cota só; chanfro com distâncias iguais, duas distâncias ou distância e ângulo; vale entre linhas e entre linha e arco (`sketch_canto_arco.rs`); manter canto deixa um ponto com as cotas do canto antigo, e isso acontece sozinho quando uma cota de comprimento, um ponto fixo ou outra curva depende do canto (`sketch_canto.rs`). `BM-SKT-06`
- **Projetar / converter arestas 3D** (Converter) — A face inteira vem num clique, com uma ligação por borda (`sketch_face.rs`); cada vínculo se alterna entre perfil e construção no painel. Tool::Convert reconhece linha, arco, círculo e elipse exatos pela fórmula da aresta (`projecao.rs`, ADR 0024); política associativa, isolada ou instantânea e estado do vínculo no painel. Se a origem muda de tipo ou de número de pontos, o vínculo refaz a forma sozinho (`vinculo.rs`).
- **Padrão no sketch** (Padrão linear, Padrão circular) — Tool::PatLinear e PatCircular; quantidade por expressão numa etiqueta sobre o desenho, fileiras, ângulo total e instância pulada; as cópias seguem o original sem graus de liberdade (`sketch_padrao.rs`, ADR 0124). `BM-SKT-06`
- **Girar e escalar** (Girar, Escalar) — Tool::Rotate e Scale, por clique ou valor digitado; as cotas da seleção escalam e as restrições que deixam de valer saem com aviso (`sketch_transforma.rs`). `BM-SKT-05`
- **Imagem de referência** (painel, Imagem de referência) — PNG ou JPEG atrás das curvas, com transparência, travar e escala por uma medida conhecida; o arquivo é conferido antes de abrir e vai dentro do projeto (`sketch_imagem_ui.rs`, ADR 0154).
- **Conflito explicado** (cartão sobre o desenho) — A cota ou restrição que não cabe mostra quais sobram e oferece remover, virar referência ou desfazer (`sketch_conflito.rs`).
- **Subárvore e domínios** (árvore) — Geometrias, Restrições e Domínios com nome; um domínio é perfil ou guia de um comando no lugar do sketch inteiro (`sketch_dominio.rs`, ADR 0124). Filete, chanfro e corte ao meio mantêm o domínio fechado; curva e restrição também se excluem pela árvore.

## 🟡 Parcial

- **Retângulo e variantes** (Retângulo, retângulo pelo centro) — Tool::Rect, RectCenter; sem 3 pontos (inclinado) nem paralelogramo. `BM-SKT-01`
- **Spline** (Spline (alças Bézier)) — Tool::Spline com alças e inflexões (alpha.25). Não acha tangência com outros elementos do sketch (DR-02); sem modo por polígono de controle no sketch. `DR-02`
- **Polígono e rasgo** (Polígono, rasgo) — Tool::Polygon de 3 a 40 lados, inscrito ou circunscrito, e Slot reto com largura total na perpendicular. Sem rasgo em arco no sketch (existe SmArcSlot só na chapa). `BM-SKT-03`
- **Aparar (trim)** (Aparar) — Tool::Trim em linha, arco, círculo, elipse e spline (`sketch_relimita.rs`), com trecho vermelho tracejado e cortes marcados antes do clique; Shift alterna com Estender. A linha cortada ao meio vira duas na mesma reta, e a spline é medida pela curva desenhada. `DR-50`
- **Estender / aparar-estender** (Estender) — Tool::Extend em linha, arco, arco de elipse e spline, com prévia até o alvo; a spline segue a tangente da ponta. Shift alterna com Aparar. `DR-51`
- **Dividir** (Dividir) — Tool::Split em linha, arco, círculo, elipse e spline (`sketch_divide.rs` no núcleo e no app), com o corte em ponto preso, cruzamento, meio ou livre; círculo e elipse inteira pedem dois cliques, e a spline só se divide num ponto interno. A cota de comprimento vira distância entre as pontas; igualdade e ponto médio da linha inteira saem com aviso. `DR-51`
- **Variar por configuração** (campo da cota) — A cota passa a seguir um parâmetro, com coluna na tabela de projeto e o valor na configuração escolhida (`config_cota.rs`, `cota_config.rs`). `B102`
- **Mover e copiar** (Mover, copiar) — Tool::Move e Copy, que repete até Esc e leva as restrições internas; sem esticar dedicado. `BM-SKT-05`
- **Interseção com o 3D** (Interseção) — Tool::Intersect acha todos os pontos, exatos pela fórmula ou pelo kernel; a quantidade de pontos é fixada ao criar. `DR-06`
- **Seleção por janela e cruzada** (Selecionar) — Arrastar no vazio: para a direita pega o que está dentro, para a esquerda também o que toca. Duplo clique pega a cadeia conectada, usada por Offset, Filete e Chanfro (`sketch_cadeia.rs`). `DR-05`
- **Geometria externa no sketch** (Converter) — Converter cria vínculo com política por sketch e por vínculo; o sketch tem origem e orientação próprias. Sem filtro de só publicados. `DR-18`
- **Sketch 3D** (Wireframe 3D) — Sem sketch 3D com restrições; há polilinha/spline/hélice 3D no wireframe (RefKind). `BM-SKT-08`

## ❌ Ainda não existe

- **Arco de elipse e cônica no sketch** (—) — A elipse tem ferramenta (Tool::Ellipse, eixos cotados) e o arco dela sai do Aparar; desenhar o arco direto e a cônica não. Cônica existe no wireframe 3D (RefKind::Conic). `BM-SKT-02`
- **Fechar arco e complemento** (—) —  `DR-52`
- **Texto no sketch** (—) —  `BM-SKT-07`
