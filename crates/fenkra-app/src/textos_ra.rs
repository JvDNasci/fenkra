// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções da cópia na sessão ao vivo (B217), do visualizador do cliente (B156) e da realidade
//! aumentada (B184).

pub static TEXTOS: &[(&str, &str)] = &[
    ("Permitir cópia", "Allow copying"),
    ("Desligado, quem assiste não salva, não exporta e não copia a peça.", "When off, viewers cannot save, export or copy the part."),
    ("Você está só assistindo a esta peça: salvar, exportar e copiar estão bloqueados. Peça a quem transmite para ligar Permitir cópia.", "You are only watching this part: saving, exporting and copying are blocked. Ask the broadcaster to turn on Allow copying."),
    ("O bloqueio vale dentro do Fenkra. Quem recebe a geometria no próprio computador ainda pode extraí-la com outras ferramentas: convide só quem você confia.", "The block applies inside Fenkra. Whoever receives the geometry on their own computer can still extract it with other tools: invite only people you trust."),
    ("Cópia permitida por quem transmite", "Copying allowed by the broadcaster"),
    ("Só assistir: salvar e exportar bloqueados", "Watch only: saving and exporting blocked"),
    ("Cópia gravada", "Copy written"),
    ("Não foi possível gravar a cópia", "Could not write the copy"),
];
