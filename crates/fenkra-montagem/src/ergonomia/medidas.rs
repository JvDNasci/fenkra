// SPDX-License-Identifier: LGPL-2.1-or-later
//! Medidas do corpo do manequim (B152): valores de partida de um levantamento público, todos editáveis.
//!
//! Fonte dos números: levantamento ANSUR II (relatório NATICK/TR-15/007, distribuição livre), percentis 5,
//! 50 e 95. É gente das forças armadas dos Estados Unidos, não o público brasileiro: por isso cada medida
//! aparece como sugestão e pode ser trocada. Ver `docs/arquitetura/procedencia.md`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Sexo {
    Feminino,
    #[default]
    Masculino,
}

/// Percentil publicado. Não há valor entre eles na tabela, então só estes três são oferecidos.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Percentil {
    P5,
    #[default]
    P50,
    P95,
}

impl Percentil {
    pub const TODOS: [Percentil; 3] = [Percentil::P5, Percentil::P50, Percentil::P95];

    pub fn nome(self) -> &'static str {
        match self {
            Percentil::P5 => "P5",
            Percentil::P50 => "P50",
            Percentil::P95 => "P95",
        }
    }
}

pub struct LinhaMedida {
    pub chave: &'static str,
    pub nome: &'static str,
    pub f: [f64; 3],
    pub m: [f64; 3],
}

macro_rules! medidas {
    ($($campo:ident, $nome:literal, $f:expr, $m:expr;)*) => {
        /// Medidas em milímetros; `peso` em quilogramas.
        #[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
        pub struct Medidas {
            $(pub $campo: f64,)*
        }

        /// Percentis 5, 50 e 95 de cada medida, mulher e homem.
        pub const TABELA: &[LinhaMedida] = &[$(LinhaMedida { chave: stringify!($campo), nome: $nome, f: $f, m: $m },)*];

        impl Medidas {
            pub fn do_percentil(s: Sexo, p: Percentil) -> Medidas {
                let i = p as usize;
                match s {
                    Sexo::Feminino => Medidas { $($campo: $f[i],)* },
                    Sexo::Masculino => Medidas { $($campo: $m[i],)* },
                }
            }

            /// Entre `self` e `b`, proporcional.
            fn entre(&self, b: &Medidas, t: f64) -> Medidas {
                Medidas { $($campo: self.$campo + (b.$campo - self.$campo) * t,)* }
            }

            pub fn valores(&self) -> Vec<(&'static LinhaMedida, f64)> {
                TABELA.iter().zip([$(self.$campo,)*]).collect()
            }

            pub fn campos_mut(&mut self) -> Vec<(&'static LinhaMedida, &mut f64)> {
                let v: Vec<&mut f64> = vec![$(&mut self.$campo,)*];
                TABELA.iter().zip(v).collect()
            }
        }
    };
}

medidas! {
    estatura, "Estatura", [1525., 1626., 1740.], [1648., 1755., 1870.];
    altura_olhos, "Altura dos olhos", [1421., 1517., 1626.], [1536., 1640., 1753.];
    altura_pescoco, "Altura da base do pescoço", [1300., 1393., 1498.], [1416., 1517., 1623.];
    altura_ombro, "Altura do ombro", [1242., 1332., 1434.], [1339., 1439., 1546.];
    altura_quadril, "Altura do quadril", [774., 844., 919.], [824., 899., 985.];
    altura_joelho, "Altura do joelho", [422., 465., 511.], [449., 491., 537.];
    altura_tornozelo, "Altura do tornozelo", [54., 63., 71.], [64., 73., 83.];
    braco, "Comprimento do braço", [283., 311., 340.], [307., 335., 365.];
    antebraco, "Comprimento do antebraço", [218., 240., 268.], [244., 267., 295.];
    mao, "Comprimento da mão", [165., 180., 199.], [177., 193., 210.];
    largura_mao, "Largura da mão", [72., 78., 85.], [81., 88., 96.];
    largura_ombros, "Largura dos ombros", [335., 365., 396.], [384., 415., 447.];
    largura_torax, "Largura do tórax", [241., 268., 302.], [261., 289., 320.];
    fundo_torax, "Profundidade do tórax", [205., 245., 296.], [211., 253., 298.];
    largura_cintura, "Largura da cintura", [250., 298., 356.], [272., 325., 385.];
    fundo_cintura, "Profundidade da cintura", [169., 209., 271.], [188., 234., 300.];
    largura_quadril, "Largura do quadril", [311., 353., 400.], [308., 344., 387.];
    fundo_quadril, "Profundidade do quadril", [196., 231., 277.], [204., 246., 291.];
    largura_cabeca, "Largura da cabeça", [140., 147., 156.], [146., 154., 163.];
    fundo_cabeca, "Comprimento da cabeça", [178., 190., 202.], [188., 200., 211.];
    pe, "Comprimento do pé", [226., 246., 268.], [250., 271., 293.];
    largura_pe, "Largura do pé", [85., 93., 101.], [94., 102., 111.];
    peso, "Peso", [51.3, 66.8, 87.1], [64.4, 84.6, 110.7];
}

impl Default for Medidas {
    fn default() -> Self {
        Medidas::do_percentil(Sexo::Masculino, Percentil::P50)
    }
}

impl Medidas {
    /// Corpo com a estatura pedida: as outras medidas acompanham, em linha reta entre os percentis
    /// publicados. Fora da faixa da tabela o corpo inteiro é escalado (menos o peso, que vai ao cubo).
    pub fn da_estatura(s: Sexo, estatura: f64) -> Medidas {
        let [a, b, c] = Percentil::TODOS.map(|p| Medidas::do_percentil(s, p));
        if estatura < a.estatura || estatura > c.estatura {
            let base = if estatura < a.estatura { a } else { c };
            let k = estatura / base.estatura;
            let mut m = base;
            for (l, v) in m.campos_mut() {
                *v *= if l.chave == "peso" { k * k * k } else { k };
            }
            return m;
        }
        let (x, y) = if estatura <= b.estatura { (a, b) } else { (b, c) };
        x.entre(&y, (estatura - x.estatura) / (y.estatura - x.estatura))
    }

    /// O que impede o corpo de fechar, em palavras de quem digita.
    pub fn erro(&self) -> Option<&'static str> {
        if self.valores().iter().any(|(_, v)| !v.is_finite() || *v <= 0.) {
            return Some("Toda medida do corpo precisa ser maior que zero.");
        }
        let alturas = [self.altura_tornozelo, self.altura_joelho, self.altura_quadril, self.altura_ombro, self.altura_pescoco, self.altura_olhos, self.estatura];
        if alturas.windows(2).any(|w| w[0] >= w[1]) {
            return Some("As alturas precisam subir nesta ordem: tornozelo, joelho, quadril, ombro, base do pescoço, olhos e estatura.");
        }
        None
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todo_corpo_da_tabela_fecha_e_cresce_com_o_percentil() {
        for l in TABELA {
            assert!(l.f[0] < l.f[1] && l.f[1] < l.f[2] && l.m[0] < l.m[1] && l.m[1] < l.m[2], "{}", l.chave);
        }
        for s in [Sexo::Feminino, Sexo::Masculino] {
            for p in Percentil::TODOS {
                assert_eq!(Medidas::do_percentil(s, p).erro(), None);
            }
        }
    }

    /// 1701,5 mm fica no meio de 1648 (P5) e 1755 (P50): o braço fica no meio de 307 e 335, 321 mm.
    #[test]
    fn estatura_entre_percentis_interpola_as_outras() {
        let m = Medidas::da_estatura(Sexo::Masculino, 1701.5);
        assert!((m.braco - 321.).abs() < 1e-9 && (m.estatura - 1701.5).abs() < 1e-9);
        // 2057 = 1870 × 1,1: braço 365 × 1,1 = 401,5; peso 110,7 × 1,331 = 147,3417
        let g = Medidas::da_estatura(Sexo::Masculino, 2057.);
        assert!((g.braco - 401.5).abs() < 1e-9 && (g.peso - 147.3417).abs() < 1e-6);
    }

    #[test]
    fn medida_impossivel_diz_o_que_corrigir() {
        let mut m = Medidas { altura_joelho: 2000., ..Default::default() };
        assert!(m.erro().unwrap().contains("ordem"));
        m.altura_joelho = 0.;
        assert!(m.erro().unwrap().contains("maior que zero"));
    }
}
