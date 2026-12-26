// SPDX-License-Identifier: LGPL-2.1-or-later
//! Imagem de referência do sketch: o desenho escaneado ou a foto que fica atrás das curvas.
//!
//! Mora no documento, fora do `SketchData`: é só exibição, não entra no solver nem no recálculo (ADR
//! 0154). A altura sai da proporção em pixels, então nenhuma edição deforma a imagem.

use crate::doc::{Document, Id};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;

type P = [f64; 2];

/// Arquivo PNG ou JPEG em base64. É um `Arc` pelo mesmo motivo da malha embutida: o documento é copiado
/// a cada desfazer, e a imagem não pode ir junto. A depuração mostra só o tamanho.
#[derive(Clone, PartialEq, Eq)]
pub struct ImagemEmbutida(Arc<str>);

impl ImagemEmbutida {
    pub fn nova(arquivo: &[u8]) -> Self {
        ImagemEmbutida(em_base64(arquivo).into())
    }
    /// Bytes do arquivo; `None` se o texto gravado não é base64.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        de_base64(&self.0)
    }
    /// É a mesma cópia em memória: serve para não decodificar de novo a cada quadro.
    pub fn mesma(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl std::fmt::Debug for ImagemEmbutida {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ImagemEmbutida({} bytes)", self.0.len())
    }
}

impl Serialize for ImagemEmbutida {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ImagemEmbutida {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(ImagemEmbutida(String::deserialize(d)?.into()))
    }
}

/// Menor e maior largura aceitas, em mm (de um décimo de milímetro a um quilômetro).
pub const LARGURA: std::ops::RangeInclusive<f64> = 0.1..=1e6;

pub const PONTOS_JUNTOS: &str = "Os dois pontos da medida estão no mesmo lugar: clique em dois pontos afastados";
pub const MEDIDA_INVALIDA: &str = "A distância real precisa ser maior que zero";
pub const TAMANHO_ABSURDO: &str = "Com essa medida a imagem ficaria menor que 0,1 mm ou maior que 1 km: confira a distância real";

fn verdade() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ImagemSketch {
    pub sketch: Id,
    /// nome do arquivo de onde veio, só para mostrar
    #[serde(default)]
    pub nome: String,
    /// largura e altura em pixels
    pub pixels: [u32; 2],
    /// canto inferior esquerdo no plano do sketch, em mm
    pub pos: P,
    /// largura em mm
    pub largura: f64,
    /// giro em torno do canto, em graus
    #[serde(default)]
    pub giro: f64,
    /// 0 é opaca, 1 some
    #[serde(default)]
    pub transparencia: f64,
    #[serde(default)]
    pub travada: bool,
    #[serde(default = "verdade")]
    pub visivel: bool,
    /// a escala veio de uma medida conhecida
    #[serde(default)]
    pub calibrada: bool,
    pub dados: ImagemEmbutida,
}

impl ImagemSketch {
    /// Imagem nova, com o meio em `centro`.
    pub fn nova(sketch: Id, nome: String, pixels: [u32; 2], largura: f64, centro: P, dados: ImagemEmbutida) -> Self {
        let mut i = ImagemSketch { sketch, nome, pixels, pos: [0., 0.], largura, giro: 0., transparencia: 0.5, travada: false, visivel: true, calibrada: false, dados };
        i.pos = [centro[0] - largura / 2., centro[1] - i.altura() / 2.];
        i
    }

    pub fn altura(&self) -> f64 {
        self.largura * f64::from(self.pixels[1]) / f64::from(self.pixels[0].max(1))
    }

    /// Ponto do plano na fração `(u, v)` da imagem: `u` da esquerda para a direita, `v` de baixo para cima.
    pub fn ponto(&self, u: f64, v: f64) -> P {
        let (s, c) = self.giro.to_radians().sin_cos();
        let (x, y) = (u * self.largura, v * self.altura());
        [self.pos[0] + x * c - y * s, self.pos[1] + x * s + y * c]
    }

    /// Cantos no plano: inferior esquerdo, inferior direito, superior direito, superior esquerdo.
    pub fn cantos(&self) -> [P; 4] {
        [self.ponto(0., 0.), self.ponto(1., 0.), self.ponto(1., 1.), self.ponto(0., 1.)]
    }

    pub fn contem(&self, q: P) -> bool {
        let (s, c) = self.giro.to_radians().sin_cos();
        let d = [q[0] - self.pos[0], q[1] - self.pos[1]];
        let (x, y) = (d[0] * c + d[1] * s, -d[0] * s + d[1] * c);
        (0. ..=self.largura).contains(&x) && (0. ..=self.altura()).contains(&y)
    }

    /// Escala em torno de `fixo`, que não sai do lugar.
    pub fn escala(&mut self, fixo: P, k: f64) -> Result<(), &'static str> {
        let nova = self.largura * k;
        if !LARGURA.contains(&nova) {
            return Err(TAMANHO_ABSURDO);
        }
        self.largura = nova;
        for i in 0..2 {
            self.pos[i] = fixo[i] + (self.pos[i] - fixo[i]) * k;
        }
        Ok(())
    }

    /// Ajusta a escala para a distância entre `a` e `b`, marcados sobre a imagem, valer `real` mm. O
    /// primeiro ponto fica onde está.
    pub fn calibra(&mut self, a: P, b: P, real: f64) -> Result<(), &'static str> {
        if !(real.is_finite() && real > 0.) {
            return Err(MEDIDA_INVALIDA);
        }
        let d = (b[0] - a[0]).hypot(b[1] - a[1]);
        // o limite acompanha a imagem: um milésimo da largura é menos que um pixel da maioria delas
        if d < self.largura * 1e-3 {
            return Err(PONTOS_JUNTOS);
        }
        self.escala(a, real / d)?;
        self.calibrada = true;
        Ok(())
    }
}

impl Document {
    pub fn imagem_sketch(&self, sketch: Id) -> Option<&ImagemSketch> {
        self.imagens_sketch.iter().find(|i| i.sketch == sketch)
    }
    pub fn imagem_sketch_mut(&mut self, sketch: Id) -> Option<&mut ImagemSketch> {
        self.imagens_sketch.iter_mut().find(|i| i.sketch == sketch)
    }
    /// Põe a imagem no sketch dela, no lugar da que houver.
    pub fn set_imagem_sketch(&mut self, i: ImagemSketch) {
        self.imagens_sketch.retain(|x| x.sketch != i.sketch);
        self.imagens_sketch.push(i);
    }
    pub fn tira_imagem_sketch(&mut self, sketch: Id) {
        self.imagens_sketch.retain(|x| x.sketch != sketch);
    }
}

const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn em_base64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            s.push(if k <= c.len() { LETRAS[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

fn de_base64(t: &str) -> Option<Vec<u8>> {
    let mut saida = Vec::with_capacity(t.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0u32);
    for c in t.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        n = n << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            saida.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(saida)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{FeatureKind, OriginPlane, PlaneRef, Sketch};

    fn imagem(sketch: Id) -> ImagemSketch {
        // 400 × 300 pixels com 100 mm de largura: 75 mm de altura
        let mut i = ImagemSketch::nova(sketch, "planta.png".into(), [400, 300], 100., [50., 37.5], ImagemEmbutida::nova(b"foobar"));
        i.transparencia = 0.3;
        i
    }

    fn perto(a: P, b: P) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
    }

    #[test]
    fn base64_nos_vetores_da_norma() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(em_base64(a.as_bytes()), b);
            assert_eq!(de_base64(b).unwrap(), a.as_bytes());
        }
        assert!(de_base64("Zm9v*").is_none());
    }

    #[test]
    fn a_medida_conhecida_acerta_a_escala_sem_tirar_o_primeiro_ponto_do_lugar() {
        let mut i = imagem(Id(1));
        assert!(perto(i.pos, [0., 0.]) && (i.altura() - 75.).abs() < 1e-9);
        // 50 mm na tela valem 200 mm: escala 4 em torno de (10, 10). O canto vai de (0, 0) para
        // 10 − 10 × 4 = −30, e a largura de 100 para 400
        i.calibra([10., 10.], [60., 10.], 200.).unwrap();
        assert!(perto(i.pos, [-30., -30.]), "{:?}", i.pos);
        assert!((i.largura - 400.).abs() < 1e-9 && (i.altura() - 300.).abs() < 1e-9 && i.calibrada);
        // o pixel que estava em (60, 10), fração (0,6; 10/75), foi para (210, 10): 200 mm do primeiro
        assert!(perto(i.ponto(0.6, 10. / 75.), [210., 10.]));
    }

    #[test]
    fn medida_que_nao_serve_diz_o_motivo_e_nao_muda_nada() {
        let antes = imagem(Id(1));
        let mut i = antes.clone();
        assert_eq!(i.calibra([10., 10.], [10.01, 10.], 200.), Err(PONTOS_JUNTOS));
        assert_eq!(i.calibra([10., 10.], [60., 10.], 0.), Err(MEDIDA_INVALIDA));
        assert_eq!(i.calibra([10., 10.], [60., 10.], f64::NAN), Err(MEDIDA_INVALIDA));
        assert_eq!(i.calibra([10., 10.], [60., 10.], 1e9), Err(TAMANHO_ABSURDO));
        assert_eq!(i, antes);
    }

    #[test]
    fn a_imagem_girada_sabe_onde_estao_os_cantos() {
        let mut i = imagem(Id(1));
        i.giro = 90.;
        // 100 × 75 girada 90° em torno da origem: a base sobe por V e o lado vai para −H
        let c = i.cantos();
        assert!(perto(c[1], [0., 100.]) && perto(c[2], [-75., 100.]) && perto(c[3], [-75., 0.]), "{c:?}");
        assert!(i.contem([-10., 90.]) && !i.contem([10., 10.]));
    }

    #[test]
    fn vai_no_arquivo_e_sai_com_o_sketch() {
        let mut d = Document::new("imagem");
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: Default::default() }));
        let vazio = serde_json::to_string(&d).unwrap();
        assert!(!vazio.contains("imagens_sketch"), "documento sem imagem grava como antes");
        d.set_imagem_sketch(imagem(sk));
        d.set_imagem_sketch(imagem(sk));
        assert_eq!(d.imagens_sketch.len(), 1, "uma por sketch");
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta, d);
        assert_eq!(volta.imagem_sketch(sk).unwrap().dados.bytes().unwrap(), b"foobar");
        assert!(serde_json::from_str::<Document>(&vazio).unwrap().imagens_sketch.is_empty(), "arquivo antigo abre");
        d.delete(sk, false);
        assert!(d.imagens_sketch.is_empty(), "a imagem não fica órfã no arquivo");
    }
}
