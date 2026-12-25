# Inserir peça
comando: asm_inserir
conferida: campos=da39a3 motor=2fc980 textos=2a9392
decisoes: 0038

## Para que serve
Trazer uma peça já salva para dentro da montagem.

## Como pensar
A montagem guarda o caminho do arquivo, não uma cópia: editar a peça muda todas as montagens que a usam. A primeira peça fica fixa na origem e ancora o conjunto; as outras entram soltas.

## Passos
1. Escolha pela miniatura ou procure no disco. 2. Cada clique na vista coloca uma cópia. 3. Esc encerra. Depois, prenda com restrições ou juntas.

## Quando dá errado
"Referência circular": o subconjunto já contém esta montagem. Peça nunca salva pede o nome do arquivo. Peça de fora do projeto oferece copiar para dentro dele.
