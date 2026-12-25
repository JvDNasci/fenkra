// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções do coletor de membros (B490).

pub static TEXTOS: &[(&str, &str)] = &[
    ("Linha", "Line"),
    ("Soltar membro", "Release member"),
    ("A linha vira um membro independente, com os parâmetros atuais e os cantos como estão. Também dá para arrastar para fora, sobre o nó do corpo.", "The line becomes an independent member, with the current parameters and the corners as they are. You can also drag it out, onto the body node."),
    ("Incorporar em", "Merge into"),
    ("O membro passa a ser uma linha do outro e herda a configuração dele. Também dá para arrastar para dentro de um coletor.", "The member becomes a line of the other one and takes its settings. You can also drag it into a collector."),
    ("Editar o perfil dos membros selecionados…", "Edit the profile of the selected members…"),
    ("Perfil de vários membros", "Profile of several members"),
    ("membros selecionados", "selected members"),
    ("Aplicar a todos", "Apply to all"),
    ("Troca família e medida de todos de uma vez; um único desfazer volta tudo.", "Changes family and size of all at once; a single undo reverts everything."),
    ("Conclua o comando aberto primeiro", "Finish the open command first"),
    ("Só membros estruturais entram num coletor de membros", "Only structural members go into a member collector"),
    ("O membro tem uma linha só: já é independente", "The member has a single line: it is already independent"),
    ("Essa linha não existe mais no membro", "That line no longer exists in the member"),
    ("Os membros são de corpos diferentes", "The members belong to different bodies"),
    ("A ordem violaria a dependência de", "The order would break the dependency of"),
    ("Uma linha guia do membro não resolve", "A guide line of the member does not resolve"),
    ("Clique para destacar no 3D; arraste para o nó do corpo para soltar.", "Click to highlight in 3D; drag onto the body node to release."),
];
