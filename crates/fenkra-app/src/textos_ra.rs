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
    ("Realidade aumentada (Experimental)", "Augmented reality (Experimental)"),
    ("Uma pasta para publicar no seu site: o celular mostra a peça em tamanho real pela câmera, com um código QR para abrir.", "A folder to publish on your site: the phone shows the part at real size through the camera, with a QR code to open it."),
    ("Pasta da realidade aumentada", "Augmented reality folder"),
    ("Experimental: ainda não foi conferido em aparelhos de verdade. A medida na câmera é aproximada.", "Experimental: not yet checked on real devices. Size through the camera is approximate."),
    ("Endereço", "Address"),
    ("Onde a pasta vai ficar publicada. Precisa começar com https:// e ser público. Exemplo: https://exemplo.org/modelo/. Em branco, sai sem o código QR e o botão não funciona em parte dos aparelhos.", "Where the folder will be published. It must start with https:// and be public. Example: https://exemplo.org/modelo/. If blank, there is no QR code and the button does not work on some devices."),
    ("Título da página. Em branco, usa \"Modelo em tamanho real\"; o nome do projeto não vai.", "Page title. If blank, uses \"Modelo em tamanho real\"; the project name is not included."),
    ("Publique a pasta neste endereço e aponte a câmera do celular para o código.", "Publish the folder at this address and point the phone camera at the code."),
    ("Largura × altura × profundidade", "Width × height × depth"),
    ("Como publicar", "How to publish"),
    ("Envie os três arquivos da pasta para um site seu com https://. O aplicativo de realidade aumentada do aparelho busca o modelo nesse endereço: o arquivo guardado no aparelho não abre. O servidor precisa entregar .usdz como model/vnd.usdz+zip.", "Upload the three files in the folder to your own https:// site. The augmented reality app on the device fetches the model from that address: a file stored on the device does not open. The server must deliver .usdz as model/vnd.usdz+zip."),
    ("Código QR do endereço da página.", "QR code of the page address."),
    ("Modelo pesado para o celular", "Model is heavy for a phone"),
    ("Triângulos demais para o celular", "Too many triangles for a phone"),
    ("Marque Versão simplificada.", "Turn on Simplified version."),
    ("Mais de 10 cores: pode abrir devagar em alguns celulares", "More than 10 colours: may open slowly on some phones"),
    ("Sem endereço: a página saiu sem o código QR e o botão não funciona em parte dos aparelhos.", "No address: the page has no QR code and the button does not work on some devices."),
];
