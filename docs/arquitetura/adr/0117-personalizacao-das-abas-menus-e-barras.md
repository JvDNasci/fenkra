# ADR 0117 — Personalização das abas, menus e barras

Estado: aceito (25/12/2026). Completa o ADR 0104. Item: B597.

## Contexto

Havia ocultar e reordenar comandos (▲▼) e caixas próprias. Não havia como mexer nas abas de bancada,
levar um comando para outro grupo, desfazer nem guardar mais de uma disposição.

## Decisão

1. **Um só lugar.** Tudo continua em `Settings::custom`, que ganhou `movidos`, `nomes` e `abas`. As
   regras ficam em `personaliza.rs`, sem interface; o desenho em `app/personaliza_*.rs`.
2. **Só o que difere é gravado.** Comando movido é uma exceção por chave; o resto fica no grupo de
   origem, então comando de versão nova aparece onde nasceu. Chave desconhecida é ignorada.
3. **Esconder é só da barra.** Busca, roleta e atalho leem o catálogo inteiro.
4. **Aba própria** escolhe grupos e caixas e trabalha sobre uma bancada (`base`). Não cria valor novo
   em `Bench`: abrir documento de outra bancada continua igual.
5. **Desfazer próprio.** O histórico observa o retrato (custom, barras, grupos fixos) quando nada está
   sendo arrastado nem digitado. Não se mistura com o desfazer do documento; Ctrl+Z só é dele com a
   janela ou o modo de personalizar abertos.
6. **Perfis** guardam o retrato e são dados da sessão. O arquivo exportado é o mesmo perfil de
   interface de antes; importar cria um perfil com o nome do arquivo.
7. **Abas do topo**: caixas iguais; só ícone por padrão, com o nome da ativa numa etiqueta de largura
   fixa e uma linha de chamada até ela. A marca é de forma (placa chanfrada e linha), não só de cor.

## Consequências

- A caixa de comandos do ADR 0104 (item 5) passou para a janela Personalizar; `caixa_comandos.rs` saiu.
- "Restaurar tudo" não apaga abas nem caixas que a pessoa criou.
