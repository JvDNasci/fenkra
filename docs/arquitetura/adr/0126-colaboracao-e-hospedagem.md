# ADR 0126: colaboração e hospedagem

- Situação: aceita (B215, B216, B593)

## Contexto

O pedido é que o mesmo projeto funcione como arquivo em rede, com um gerenciador na rede local, num
servidor alugado pelo cliente e, depois, numa hospedagem paga nossa.

## Decisão

1. **Um formato só.** No servidor, cada projeto é uma pasta comum do `fenkra-project`
   (`<dados>/projetos/<nome>/`). Mudar de modo é copiar a pasta; o histórico vai junto.
2. **Proteção de dado no `fenkra-project`**, não no servidor: trava do sistema operacional por projeto,
   releitura do índice antes de alterar, recusa de regravar um índice que mudou, envio com versão de
   partida e reserva opcional por documento. Vale para o aplicativo e para o servidor.
3. **Servidor `fenkra-servidor`**, só com a biblioteca padrão para rede: mensagens com tamanho na
   frente e JSON, sessão presa à conexão (não há token para vazar).
4. **Sem cifra própria.** Nenhuma biblioteca de TLS está entre as dependências e não vamos escrever
   criptografia de transporte. Por isso o servidor e o cliente só aceitam endereço do próprio
   computador e recusam os outros com explicação. Fora do computador, túnel SSH.
5. **Senha** com Argon2id (crate `argon2`), sal do sistema e custo gravados junto do hash.

## Consequências

- A pessoa precisa de um túnel para usar pela rede; sem ele, sobra a pasta de rede.
- Convites, ramos pelo servidor, conexão direta entre máquinas e retransmissão ficam para depois.

## Fontes

- Documentação da biblioteca padrão do Rust: `std::fs::File::lock` e `std::net`.
