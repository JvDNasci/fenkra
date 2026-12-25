# ADR 0116: simulação estática por elementos em grade, sem gerador de malha

Data: 2026-12-25. Estado: aceita (primeira parte de B159, com o verificador de B132 e o material de B193).

## Contexto

A bancada Simulação precisa de um caminho que funcione na primeira versão, dentro do programa, sem solver
externo: análise estática linear de uma peça. O gargalo de sempre é a malha de tetraedros: gerar uma malha
boa a partir de qualquer superfície fechada é um projeto em si, e tetraedro linear trava em flexão e erra a
favor da falsa segurança.

## Decisão

1. **Crate `fenkra-simulacao`**, sem interface e sem OpenCASCADE. Entra a superfície fechada com a face de
   cada triângulo, o material, as faces fixas, as cargas e o lado do elemento; sai deslocamento e tensão na
   superfície, reações e o balanço. O trait `Resolvedor` recebe o mesmo `Modelo`: é o ponto por onde entra o
   CalculiX, como programa separado, depois.
2. **Elementos em grade, alinhada à peça.** Hexaedro quadrático de 20 nós, que dobra sem travar. A grade gira
   para a orientação das faces planas maiores e tem linhas em cima delas. Célula cheia usa integração comum;
   célula cortada pela superfície integra só no material de dentro.
3. **Célula com pouco material** não vota sozinha: os nós que só ela usa seguem o polinômio da vizinha boa
   (agregação). Sem isso, uma lasca de material deixa a conta mal condicionada.
4. **Fixação por molas rígidas na superfície**, não em nós, porque a grade não tem nós na face. A reação é a
   força dessas molas, e a soma dela contra a das cargas é conferida em força e em momento.
5. **Solução** por gradiente conjugado em blocos de 3, com correção grossa de corpo rígido, em vários fios da
   biblioteca padrão (`rayon` não está no projeto). Roda fora do fio da interface e se cancela.
6. **Documento**: `Document::estudos`, fora do arquivo quando vazio. Face pela referência estável (ADR 0010);
   chave que não resolve é face perdida e impede o cálculo. O resultado não vai no arquivo e vale só para a
   identidade do modelo (medidas exatas do B-rep, material, faces e cargas).

## Precisão medida

@@TABELA@@

Os testes estão em `crates/fenkra-simulacao/tests/validacao.rs`, com a conta à mão no comentário.

## Limites

- Vão mais estreito que o elemento pode colar as duas paredes; a interface avisa.
- A tensão na borda da face presa e em canto vivo interno cresce sem parar ao refinar. É da teoria, não
  da malha: a interface aponta o pico na fixação, mostra a maior tensão longe dela e a tabela de refino.
- Só uma peça, linear, deformação pequena, carga parada.

## Alternativas

- Tetraedros quadráticos: melhor em geometria fina e curva, mas pedem gerador próprio ou programa externo.
- Hexaedro de 8 nós com modos incompatíveis: mais barato por elemento, pior em parede cortada.
- Solver externo agora: instalação à parte e um arquivo de malha que ainda não sabemos gerar.
