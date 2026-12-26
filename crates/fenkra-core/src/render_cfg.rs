// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ajustes do Render (B157) e da filmagem (B586) guardados na Cena do documento.
//!
//! Aqui moram só os dados que a pessoa escolhe; quem transforma isto em luzes e raios é o app com o
//! crate `fenkra-render`. Todo campo tem padrão: arquivo sem o bloco abre igual e não passa a gravá-lo.

use crate::doc::Id;
use serde::{Deserialize, Serialize};

/// Nível de qualidade da imagem.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Qualidade {
    Rascunho,
    #[default]
    Boa,
    Alta,
    Maxima,
}

impl Qualidade {
    pub const TODAS: [Qualidade; 4] = [Qualidade::Rascunho, Qualidade::Boa, Qualidade::Alta, Qualidade::Maxima];
    pub fn nome(self) -> &'static str {
        match self {
            Qualidade::Rascunho => "Rascunho",
            Qualidade::Boa => "Boa",
            Qualidade::Alta => "Alta",
            Qualidade::Maxima => "Máxima",
        }
    }
    /// Para que serve, em palavras.
    pub fn serve(self) -> &'static str {
        match self {
            Qualidade::Rascunho => "Conferir enquadramento e luz. Sai com grão.",
            Qualidade::Boa => "Enviar por mensagem e mostrar na tela.",
            Qualidade::Alta => "Apresentação e impressão.",
            Qualidade::Maxima => "Capa de catálogo, vidro e metal polido sem grão.",
        }
    }
    /// (amostras por ponto da imagem, rebatidas)
    pub fn amostras(self) -> (u32, u32) {
        match self {
            Qualidade::Rascunho => (24, 4),
            Qualidade::Boa => (96, 6),
            Qualidade::Alta => (384, 8),
            Qualidade::Maxima => (1536, 12),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TipoLuzRender {
    #[default]
    Area,
    Ponto,
    Foco,
    Sol,
}

impl TipoLuzRender {
    pub const TODOS: [TipoLuzRender; 4] = [TipoLuzRender::Area, TipoLuzRender::Ponto, TipoLuzRender::Foco, TipoLuzRender::Sol];
    pub fn nome(self) -> &'static str {
        match self {
            TipoLuzRender::Area => "Painel",
            TipoLuzRender::Ponto => "Lâmpada",
            TipoLuzRender::Foco => "Foco",
            TipoLuzRender::Sol => "Sol",
        }
    }
}

/// Uma luz do render, posta em volta da peça por ângulos: assim o mesmo estúdio serve para um
/// parafuso e para um chassi.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LuzRender {
    pub tipo: TipoLuzRender,
    /// graus em volta do eixo vertical; 0 = do lado da câmera, positivo gira para a direita de quem olha
    pub azimute: f32,
    /// graus acima do horizonte
    pub elevacao: f32,
    /// distância ao centro, em raios da peça
    pub distancia: f32,
    /// quanto ilumina o centro da peça (1 = luz principal)
    pub intensidade: f32,
    /// lado do painel ou diâmetro da lâmpada, em raios da peça: grande dá sombra suave
    pub tamanho: f32,
    /// cor em temperatura, kelvin
    pub temperatura: f32,
    pub ligada: bool,
}

impl Default for LuzRender {
    fn default() -> Self {
        LuzRender { tipo: TipoLuzRender::Area, azimute: -40., elevacao: 45., distancia: 3., intensidade: 1., tamanho: 1.2, temperatura: 6500., ligada: true }
    }
}

/// Estúdios prontos.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Estudio {
    #[default]
    Produto,
    JoiaMetal,
    Oficina,
    DiaAoArLivre,
    Contorno,
}

impl Estudio {
    pub const TODOS: [Estudio; 5] = [Estudio::Produto, Estudio::JoiaMetal, Estudio::Oficina, Estudio::DiaAoArLivre, Estudio::Contorno];
    pub fn nome(self) -> &'static str {
        match self {
            Estudio::Produto => "Produto",
            Estudio::JoiaMetal => "Joia e metal",
            Estudio::Oficina => "Oficina",
            Estudio::DiaAoArLivre => "Dia ao ar livre",
            Estudio::Contorno => "Contorno",
        }
    }
    pub fn serve(self) -> &'static str {
        match self {
            Estudio::Produto => "Luz macia de catálogo, fundo claro.",
            Estudio::JoiaMetal => "Painéis longos que desenham reflexos no metal.",
            Estudio::Oficina => "Luz de teto quente, como na bancada.",
            Estudio::DiaAoArLivre => "Sol com céu azul e sombra marcada.",
            Estudio::Contorno => "Fundo escuro e luz por trás, para mostrar a silhueta.",
        }
    }
    /// As luzes do estúdio; a pessoa pode editar depois.
    pub fn luzes(self) -> Vec<LuzRender> {
        let l = |tipo, azimute, elevacao, intensidade, tamanho, temperatura| LuzRender { tipo, azimute, elevacao, intensidade, tamanho, temperatura, ..Default::default() };
        use TipoLuzRender::*;
        match self {
            Estudio::Produto => vec![l(Area, -40., 48., 0.85, 2.0, 5800.), l(Area, 65., 25., 0.3, 2.5, 6500.), l(Area, 165., 50., 0.45, 1.0, 7000.)],
            Estudio::JoiaMetal => vec![l(Area, -65., 35., 0.7, 1.6, 6200.), l(Area, 80., 20., 0.55, 1.4, 6800.), l(Area, 0., 80., 0.45, 3.0, 6500.), l(Ponto, 150., 40., 0.25, 0.15, 5000.)],
            Estudio::Oficina => vec![l(Area, -20., 75., 0.9, 1.5, 3800.), l(Area, 110., 60., 0.35, 1.5, 4200.), l(Foco, -75., 30., 0.35, 0.3, 3200.)],
            Estudio::DiaAoArLivre => vec![l(Sol, -45., 42., 1.1, 0.03, 5400.)],
            Estudio::Contorno => vec![l(Area, 145., 30., 1.3, 0.8, 7500.), l(Area, -145., 25., 1.0, 0.8, 6000.), l(Area, -30., 40., 0.12, 2.0, 6500.)],
        }
    }
}

/// Chão do render.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Chao {
    Nenhum,
    /// invisível, recebe só a sombra
    #[default]
    Sombra,
    /// piso liso que reflete
    Piso,
}

/// Tom aplicado à luz calculada antes de virar imagem.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Tom {
    /// comprime as altas luzes como um filme fotográfico
    #[default]
    Filme,
    Suave,
    Linear,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Proporcao {
    /// a mesma da vista
    #[default]
    Vista,
    Largo,
    Foto,
    Quadrado,
    Vertical,
    A4Deitado,
    A4EmPe,
}

impl Proporcao {
    pub const TODAS: [Proporcao; 7] = [Proporcao::Vista, Proporcao::Largo, Proporcao::Foto, Proporcao::Quadrado, Proporcao::Vertical, Proporcao::A4Deitado, Proporcao::A4EmPe];
    pub fn nome(self) -> &'static str {
        match self {
            Proporcao::Vista => "Como a vista",
            Proporcao::Largo => "16:9",
            Proporcao::Foto => "3:2",
            Proporcao::Quadrado => "1:1",
            Proporcao::Vertical => "9:16",
            Proporcao::A4Deitado => "A4 deitado",
            Proporcao::A4EmPe => "A4 em pé",
        }
    }
    /// Largura dividida pela altura.
    pub fn valor(self, vista: f32) -> f32 {
        match self {
            Proporcao::Vista => vista,
            Proporcao::Largo => 16. / 9.,
            Proporcao::Foto => 1.5,
            Proporcao::Quadrado => 1.,
            Proporcao::Vertical => 9. / 16.,
            Proporcao::A4Deitado => 297. / 210.,
            Proporcao::A4EmPe => 210. / 297.,
        }
    }
}

/// Tamanhos prontos de saída (o lado maior, em pontos; a proporção vem da câmera).
pub const TAMANHOS: [(&str, u32); 6] = [("Pequena (1280)", 1280), ("Tela (1920)", 1920), ("4K (3840)", 3840), ("8K (7680)", 7680), ("Impressão A4 a 300 dpi", 3508), ("Impressão A3 a 300 dpi", 4961)];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TipoFilme {
    /// a câmera dá a volta na peça
    #[default]
    Giro,
    /// a câmera passa pelas câmeras salvas
    Voo,
    /// as peças se afastam e voltam
    Explodir,
    /// uma junta da montagem se move
    Junta,
    /// vários movimentos ao mesmo tempo, cada um com começo e fim
    Linha,
}

impl TipoFilme {
    pub const TODOS: [TipoFilme; 5] = [TipoFilme::Giro, TipoFilme::Voo, TipoFilme::Explodir, TipoFilme::Junta, TipoFilme::Linha];
    pub fn nome(self) -> &'static str {
        match self {
            TipoFilme::Giro => "Giro",
            TipoFilme::Voo => "Voo entre câmeras",
            TipoFilme::Explodir => "Explodir e montar",
            TipoFilme::Junta => "Movimento de junta",
            TipoFilme::Linha => "Linha do tempo",
        }
    }
}

/// O que uma faixa da linha do tempo move.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TipoFaixa {
    /// a câmera gira em volta do alvo (graus); soma-se ao caminho
    #[default]
    Giro,
    /// a câmera passa pelos pontos marcados
    Caminho,
    /// as peças se afastam (0 = montada, 1 = afastamento cheio)
    Explosao,
    /// uma junta vai de um valor a outro (graus ou mm)
    Junta,
}

impl TipoFaixa {
    pub const TODOS: [TipoFaixa; 4] = [TipoFaixa::Giro, TipoFaixa::Caminho, TipoFaixa::Explosao, TipoFaixa::Junta];
    pub fn nome(self) -> &'static str {
        match self {
            TipoFaixa::Giro => "Giro da câmera",
            TipoFaixa::Caminho => "Caminho da câmera",
            TipoFaixa::Explosao => "Explosão",
            TipoFaixa::Junta => "Junta",
        }
    }
}

/// Ponto do caminho da câmera: alvo, giro e inclinação em radianos, distância em mm.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct PontoCamera {
    pub alvo: [f32; 3],
    pub giro: f32,
    pub inclinacao: f32,
    pub distancia: f32,
}

/// Movimento da linha do tempo, de `inicio` a `fim` em segundos. Antes dele vale `de`; depois, `ate`.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Faixa {
    pub tipo: TipoFaixa,
    pub inicio: f32,
    pub fim: f32,
    pub de: f32,
    pub ate: f32,
    /// começa e termina devagar
    pub suave: bool,
    pub junta: Option<Id>,
    pub pontos: Vec<PontoCamera>,
}

impl Default for Faixa {
    fn default() -> Self {
        Faixa { tipo: TipoFaixa::Giro, inicio: 0., fim: 4., de: 0., ate: 360., suave: false, junta: None, pontos: vec![] }
    }
}

impl Faixa {
    /// Faixa nova de um tipo, ocupando o filme inteiro, com valores que já mostram alguma coisa.
    pub fn nova(tipo: TipoFaixa, duracao: f32) -> Faixa {
        let (ate, suave) = match tipo {
            TipoFaixa::Giro => (360., false),
            TipoFaixa::Caminho | TipoFaixa::Explosao => (1., true),
            TipoFaixa::Junta => (90., true),
        };
        Faixa { tipo, fim: duracao, ate, suave, ..Default::default() }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Filme {
    pub tipo: TipoFilme,
    /// segundos
    pub duracao: f32,
    pub quadros_por_segundo: u32,
    /// começa e termina devagar
    pub suave: bool,
    /// graus do giro
    pub graus: f32,
    /// afastamento da explosão, em vezes a distância ao centro
    pub explosao: f32,
    /// junta que se move e os valores (graus ou mm)
    pub junta: Option<Id>,
    pub de: f32,
    pub ate: f32,
    /// traçada (bonita e lenta) ou rápida (só luz direta)
    pub tracada: bool,
    /// lado maior do quadro, em pontos
    pub lado: u32,
    /// movimentos do tipo "Linha do tempo"
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faixas: Vec<Faixa>,
}

impl Default for Filme {
    fn default() -> Self {
        Filme { tipo: TipoFilme::Giro, duracao: 4., quadros_por_segundo: 24, suave: false, graus: 360., explosao: 1., junta: None, de: 0., ate: 90., tracada: false, lado: 1280, faixas: vec![] }
    }
}

/// Material de um corpo no render. A cor vem da aparência; aqui fica a física.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialRender {
    pub metal: f32,
    pub rugosidade: f32,
    /// 0 opaco, 1 vidro
    pub transparencia: f32,
    pub indice_refracao: f32,
    /// camada de verniz por cima (pintura automotiva)
    pub verniz: f32,
    /// quanto o corpo emite luz
    pub emissao: f32,
    /// imagem repetida nas três direções, com o tamanho de uma repetição em mm
    pub textura: String,
    pub escala_textura: f32,
}

impl Default for MaterialRender {
    fn default() -> Self {
        MaterialRender { metal: 0., rugosidade: 0.5, transparencia: 0., indice_refracao: 1.5, verniz: 0., emissao: 0., textura: String::new(), escala_textura: 100. }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigRender {
    pub estudio: Estudio,
    pub luzes: Vec<LuzRender>,
    pub chao: Chao,
    /// compensação de exposição em pontos (EV)
    pub exposicao: f32,
    /// balanço de branco: a temperatura que deve sair branca, kelvin
    pub branco: f32,
    pub tom: Tom,
    /// distância focal em mm (quadro de 36 mm no lado maior)
    pub focal: f32,
    /// número f da abertura; 0 = tudo nítido
    pub abertura: f32,
    /// ponto em foco; ausente = o centro da vista
    pub foco: Option<[f32; 3]>,
    pub proporcao: Proporcao,
    pub verticais: bool,
    pub qualidade: Qualidade,
    pub reducao_ruido: bool,
    pub lado: u32,
    pub jpeg: bool,
    pub fundo_transparente: bool,
    /// material físico próprio de um corpo (ou componente da montagem)
    pub materiais: Vec<(Id, MaterialRender)>,
    pub filme: Filme,
}

impl Default for ConfigRender {
    fn default() -> Self {
        ConfigRender {
            estudio: Estudio::Produto,
            luzes: Estudio::Produto.luzes(),
            chao: Chao::Sombra,
            exposicao: 0.,
            branco: 6500.,
            tom: Tom::Filme,
            focal: 70.,
            abertura: 0.,
            foco: None,
            proporcao: Proporcao::Vista,
            verticais: false,
            qualidade: Qualidade::Boa,
            reducao_ruido: true,
            lado: 1920,
            jpeg: false,
            fundo_transparente: false,
            materiais: vec![],
            filme: Filme::default(),
        }
    }
}

impl ConfigRender {
    pub fn material(&self, corpo: Id) -> Option<&MaterialRender> {
        self.materiais.iter().find(|m| m.0 == corpo).map(|m| &m.1)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::Cena;
    use crate::doc::Document;

    /// Cena gravada antes do Render abre sem o bloco e não passa a gravá-lo; com ajustes, volta igual.
    #[test]
    fn arquivo_antigo_abre_igual_e_ajustes_voltam() {
        let mut d = Document::new("Peça");
        d.cena = Some(Cena::default());
        assert!(!d.to_json().contains("\"render\""));
        assert!(Document::from_json(&d.to_json()).unwrap().cena.unwrap().render.is_none());
        let mut r = ConfigRender { qualidade: Qualidade::Alta, exposicao: -0.5, ..Default::default() };
        r.materiais.push((Id(3), MaterialRender { verniz: 1., ..Default::default() }));
        d.cena.as_mut().unwrap().render = Some(Box::new(r.clone()));
        assert_eq!(Document::from_json(&d.to_json()).unwrap().cena.unwrap().render.map(|b| *b), Some(r));
        // a linha do tempo volta igual; filme sem ela não grava o campo
        assert!(!serde_json::to_string(&Filme::default()).unwrap().contains("faixas"));
        let caminho = Faixa { pontos: vec![PontoCamera { alvo: [1., 2., 3.], giro: 0.5, inclinacao: 0.2, distancia: 300. }], ..Faixa::nova(TipoFaixa::Caminho, 6.) };
        let f = Filme { tipo: TipoFilme::Linha, faixas: vec![caminho, Faixa { junta: Some(Id(7)), ..Faixa::nova(TipoFaixa::Junta, 6.) }], ..Default::default() };
        assert_eq!(serde_json::from_str::<Filme>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
        // campo que falta ganha o padrão
        let v: ConfigRender = serde_json::from_str(r#"{"focal":35}"#).unwrap();
        assert!(v.focal == 35. && v.luzes.len() == 3 && v.filme.quadros_por_segundo == 24);
    }
}
