// SPDX-License-Identifier: LGPL-2.1-or-later
//! Material de uma camada já curada, no plano da camada: 1 é a direção da fibra (ou da urdura) e 2 é a
//! direção atravessada.
//!
//! Dois materiais de fábrica têm rigidez de fonte pública (médias a temperatura ambiente, a seco, dos
//! relatórios de qualificação de um instituto público; ver procedencia.md), e as resistências que uma
//! segunda fonte aberta não confirmou ficam sem dado. Os outros materiais são exemplos declarados, para a
//! pessoa trocar pelos números da ficha do fornecedor.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Familia {
    /// fibras todas numa direção
    #[default]
    Unidirecional,
    Tecido,
    /// espuma, colmeia ou madeira entre as peles
    Nucleo,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Material {
    pub nome: String,
    pub familia: Familia,
    /// MPa
    pub e1: f64,
    pub e2: f64,
    pub g12: f64,
    pub nu12: f64,
    /// espessura da camada curada, mm
    pub espessura: f64,
    /// g/cm³
    pub densidade: f64,
    /// resistências em MPa, todas positivas: tração e compressão em 1 e 2, e cisalhamento. Zero = sem dado
    pub xt: f64,
    pub xc: f64,
    pub yt: f64,
    pub yc: f64,
    pub s12: f64,
    /// cisalhamento, em graus, em que a camada começa a enrugar e em que não serve mais
    pub cis_aviso: f64,
    pub cis_limite: f64,
    /// sem fonte conferida: é exemplo para editar
    pub exemplo: bool,
}

impl Material {
    /// Massa por área, g/m².
    pub fn gramatura(&self) -> f64 {
        self.espessura * self.densidade * 1000.
    }

    pub fn tem_resistencia(&self) -> bool {
        [self.xt, self.xc, self.yt, self.yc, self.s12].iter().all(|v| *v > 0.)
    }

    /// O primeiro valor que impede a conta, pelo nome do campo.
    pub fn problema(&self) -> Option<&'static str> {
        if self.e1 <= 0. || self.e2 <= 0. || self.g12 <= 0. {
            return Some("E1, E2 e G12 precisam ser maiores que zero.");
        }
        if self.espessura <= 0. {
            return Some("A espessura da camada precisa ser maior que zero.");
        }
        if self.densidade <= 0. {
            return Some("A densidade precisa ser maior que zero.");
        }
        // energia de deformação positiva
        if self.nu12.abs() >= (self.e1 / self.e2).sqrt() {
            return Some("O coeficiente de Poisson não é possível com estes módulos.");
        }
        None
    }
}

/// Linha da tabela de fábrica: (nome, família, [E1, E2, G12, ν12], [espessura, densidade],
/// [Xt, Xc, Yt, Yc, S12], exemplo).
type Linha = (&'static str, Familia, [f64; 4], [f64; 2], [f64; 5], bool);

/// As duas primeiras: médias a ambiente e a seco, normalizadas onde o relatório normaliza, convertidas de
/// Msi e ksi (1 ksi = 6,894757 MPa) e arredondadas a três algarismos. Unidirecional: E1 18,46 e E2 1,34 Msi,
/// ν 0,302, G12 0,70 Msi, 289,47 / 202,70 / 9,27 ksi e 13,28 ksi (cisalhamento a 5 % de deformação), 0,0074 in
/// por camada. Tecido: 9,36 e 9,51 Msi, ν 0,046, 0,72 Msi, 109,02 / 115,13 / 107,62 ksi, 0,0078 in.
/// Resistência só entra quando uma segunda fonte aberta dá valor da mesma ordem, e vale a menor das duas:
/// a compressão atravessada (Yc) dos dois e o cisalhamento do tecido têm uma fonte só e ficam sem dado.
pub const FABRICA: [Linha; 5] = [
    ("Carbono/epóxi unidirecional 190 g/m²", Familia::Unidirecional, [127_000., 9_240., 4_830., 0.302], [0.188, 1.58], [1_996., 1_398., 63.9, 0., 91.6], false),
    ("Carbono/epóxi tecido tela 193 g/m²", Familia::Tecido, [64_500., 65_600., 4_960., 0.046], [0.198, 1.57], [752., 794., 742., 0., 0.], false),
    ("Vidro/epóxi unidirecional (exemplo)", Familia::Unidirecional, [40_000., 9_000., 4_000., 0.28], [0.25, 1.9], [0.; 5], true),
    ("Vidro/epóxi tecido (exemplo)", Familia::Tecido, [23_900., 23_900., 3_450., 0.107], [0.236, 1.875], [0.; 5], true),
    ("Núcleo de espuma (exemplo)", Familia::Nucleo, [70., 70., 27., 0.3], [5., 0.075], [0.; 5], true),
];

/// Material de fábrica número `i`.
pub fn de_fabrica(i: usize) -> Material {
    let (nome, familia, e, t, s, exemplo) = FABRICA[i.min(FABRICA.len() - 1)];
    // o limite de cisalhamento é valor de partida: depende do tecido, da resina e da mão de quem lamina
    let (cis_aviso, cis_limite) = match familia {
        Familia::Unidirecional => (10., 20.),
        Familia::Tecido => (25., 40.),
        Familia::Nucleo => (5., 10.),
    };
    Material { nome: nome.into(), familia, e1: e[0], e2: e[1], g12: e[2], nu12: e[3], espessura: t[0], densidade: t[1], xt: s[0], xc: s[1], yt: s[2], yc: s[3], s12: s[4], cis_aviso, cis_limite, exemplo }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fabrica_e_valida_e_a_gramatura_confere() {
        for i in 0..FABRICA.len() {
            let m = de_fabrica(i);
            assert_eq!(m.problema(), None, "{}", m.nome);
            assert_eq!(m.exemplo, m.nome.contains("exemplo"));
            // sem as cinco resistências conferidas, nenhum material de fábrica entra no critério de falha
            assert!(!m.tem_resistencia());
        }
        // 0,188 mm · 1,58 g/cm³ = 297 g/m² de camada curada (fibra e resina)
        assert!((de_fabrica(0).gramatura() - 297.04).abs() < 1e-9);
        assert!((18.46 * 6_894.757 - de_fabrica(0).e1).abs() < 300.);
        assert!((9.36 * 6_894.757 - de_fabrica(1).e1).abs() < 50.);
        let ruim = Material { nu12: 5., ..de_fabrica(0) };
        assert!(ruim.problema().unwrap().contains("Poisson"));
    }
}
