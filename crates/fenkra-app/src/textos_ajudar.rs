// SPDX-License-Identifier: LGPL-2.1-or-later
//! Textos em inglês de "Ajudar a corrigir" (B677).

pub static TEXTOS: &[(&str, &str)] = &[
    ("Ajudar a corrigir", "Help fix this"),
    ("Monta um relato sem dados seus, para abrir uma issue ou corrigir com ajuda de IA. Nada é enviado sozinho.", "Builds a report without your data, to open an issue or fix it with AI help. Nothing is sent on its own."),
    ("O motor que calcula os sólidos não conseguiu terminar esta operação.", "The engine that computes the solids could not finish this operation."),
    ("Uma conta do programa não chegou a um resultado.", "One of the program's calculations did not reach a result."),
    ("O programa fechou sozinho.", "The program closed on its own."),
    ("A operação terminou, mas o sólido saiu com defeito.", "The operation finished, but the solid came out defective."),
    ("Uma parte do programa parou por um erro interno.", "Part of the program stopped on an internal error."),
    ("Quer contribuir com o código para resolver essa falha? Quem não programa também ajuda, contando o que fazia.", "Would you like to contribute code to fix this failure? If you do not program, telling us what you were doing also helps."),
    ("Revise o relato antes de usar. Ele é montado sem nome de usuário, caminho, projeto ou geometria, e nada é enviado sozinho.", "Review the report before using it. It is built without user name, path, project or geometry, and nothing is sent on its own."),
    ("O que aconteceu", "What happened"),
    ("Comando que falhou", "Failing command"),
    ("Mensagem", "Message"),
    ("Versão e sistema", "Version and system"),
    ("Passos para reproduzir", "Steps to reproduce"),
    ("O que eu esperava", "What I expected"),
    ("Copiar o relato", "Copy the report"),
    ("Abrir a issue no navegador", "Open the issue in the browser"),
    ("Abre a página de issue nova já preenchida. Você revisa e envia lá.", "Opens the new issue page already filled in. You review and send it there."),
    ("Copiar o roteiro para IA", "Copy the AI guide"),
    ("Copia o passo a passo, com o relato, para você colar no seu assistente de IA.", "Copies the step-by-step guide, with the report, for you to paste into your AI assistant."),
    ("Copiado.", "Copied."),
    ("Não mostrar mais", "Do not show again"),
    ("Para voltar, ligue em Configurações, na aparência, em Dicas.", "To bring it back, turn it on in Settings, under appearance, in Tips."),
    ("falha", "failure"),
    ("fechamento inesperado", "unexpected close"),
    ("(relato cortado: cole o resto com o botão Copiar o relato)", "(report cut: paste the rest with the Copy the report button)"),
    ("Oferecer ajuda para corrigir falhas", "Offer to help fix failures"),
    ("Quando o programa falha, mostra o atalho Ajudar a corrigir. Nada é enviado sozinho.", "When the program fails, shows the Help fix this link. Nothing is sent on its own."),
    (crate::ajudar::ROTEIRO, "I want to fix a failure in Fenkra (parametric 3D CAD in Rust, LGPL-2.1-or-later). Follow the steps and ask me for anything missing.\n\
1. Run git clone {repo}.git, enter the folder and use the develop branch.\n\
2. Read AGENTS.md and CONTRIBUTING.en.md.\n\
3. Find where the command lives: git grep -n \"COMMAND_NAME\" crates. Recompute is in crates/fenkra-solidos, the screen in crates/fenkra-app and the geometry engine in crates/fenkra-kernel. For a crash, start at the file and line in the report. Command names and messages in the code are in Portuguese.\n\
4. Reproduce without the interface, with a minimal part made from scratch: cargo run -p fenkra-cli -- recalcular part.fkx (help: cargo run -p fenkra-cli -- ajuda).\n\
5. Write a failing test, fix the cause and run cargo test -p CRATE FILTER.\n\
6. Open the pull request against develop: explain the cause, say you used AI and include the acceptance sentence from CLA.md. Do not copy GPL code or name proprietary brands. Do not send my files."),
];
