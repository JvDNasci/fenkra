// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traduções dos textos de B494 (filete entre faces e recursos no caminho), B500 (correções) e das
//! faces copiadas por padrão e espelho.

pub static TEXTOS: &[(&str, &str)] = &[
    ("face copiada", "copied face"),
    ("Ligar Manter recursos", "Turn on Keep features"),
    ("Tirar as arestas destacadas da escolha", "Remove the highlighted edges from the selection"),
    ("Trocar a ordem das faces", "Swap the face order"),
    ("Esfera que rola entre duas faces, mesmo sem aresta comum", "Ball rolling between two faces, even without a shared edge"),
    ("Clique em duas faces: o filete encosta nas duas, mesmo com um vão ou degrau entre elas.", "Click two faces: the fillet touches both, even with a gap or step between them."),
    ("Lado da esfera", "Ball side"),
    ("Escolhe o lado em que a esfera encosta nas duas faces", "Picks the side where the ball touches both faces"),
    ("Preencher canto", "Fill corner"),
    ("A esfera rola por fora da peça e o filete soma material", "The ball rolls outside the part and the fillet adds material"),
    ("Arredondar quina", "Round edge"),
    ("A esfera rola por dentro da peça e o filete tira material", "The ball rolls inside the part and the fillet removes material"),
    ("Faces sem aresta comum: experimental. O que ficar entre elas é engolido pelo filete.", "Faces without a shared edge: experimental. Whatever lies between them is swallowed by the fillet."),
];

#[cfg(test)]
mod tests {
    use crate::i18n::tem_traducao;
    use fenkra_solidos::filete_camadas as fc;

    #[test]
    fn todo_aviso_do_filete_tem_traducao() {
        let avisos = [
            fc::AVISO_EMENDAS,
            fc::AVISO_PREPARADA,
            fc::AVISO_ORDEM,
            fc::AVISO_EXATA,
            fc::AVISO_UMA_A_UMA,
            fc::AVISO_BORDA,
            fc::AVISO_FIO,
            fc::AVISO_LADO,
            fc::AVISO_MEIO,
            fc::AVISO_VAZIO,
        ];
        for a in avisos.into_iter().chain(fc::Defeito::TODOS.map(|d| d.texto())) {
            assert!(tem_traducao(a), "sem tradução: {a}");
        }
    }
}
