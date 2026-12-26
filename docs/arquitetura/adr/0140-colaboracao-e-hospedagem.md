# ADR 0140: colaboração e hospedagem

- Situação: aceita (B215, B216, B593, B217, B218)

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
4. **TLS com rustls** (provedor `ring`). Sem certificado, servidor e cliente só aceitam o próprio
   computador; o cliente sempre confere o certificado contra a autoridade informada.
5. **Senha** com Argon2id (crate `argon2`), sal do sistema e custo gravados junto do hash.

6. **Sessão ao vivo** (B217, B218) só na memória do servidor: código de uso único que expira, aceite
   do dono, e tráfego de câmera e documento em vez da tela. O controle passado é só o da câmera; a
   edição é sempre do dono.
7. **Cópia bloqueada para quem assiste**, salvo se o dono ligar "Permitir cópia" (desligada por padrão, só na
   memória da sessão). No aplicativo a trava fica no diálogo de arquivo único (`dialogo_dono`), por onde
   todo exportador passa, e nas ações que não usam diálogo. Ela segue a marca do documento, não a
   sessão. O servidor tira do documento o que assistir não precisa. Não é proteção contra quem controla
   o próprio computador: a geometria chega lá e pode ser extraída por fora. Enviar só a malha ou o vídeo
   reduziria isso, mas o convidado perderia a peça exata; fica para quando houver pedido.

## Consequências

- Pela rede, a pessoa cria o certificado (ou usa um túnel SSH).
- Ramos pelo servidor, edição pelo convidado, voz, gravação, conexão direta entre máquinas e retransmissão ficam para depois.

## Fontes

- Documentação da biblioteca padrão do Rust: `std::fs::File::lock` e `std::net`.
