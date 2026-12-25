// SPDX-License-Identifier: LGPL-2.1-or-later
//! Quadros da dica animada do comando Render (B257): a peça chapada (antes), a luz de estúdio ligando
//! com grão (ação) e a foto limpa (resultado).
//!
//!     cargo run -p fenkra-render --release --example dica_render -- <pasta>
//!     python -I scripts/media/montar.py montar render <pasta>
//!     python -I scripts/media/montar.py empacotar

use fenkra_render::imagem::{fios, imagem, Imagem, Revelacao, Tom};
use fenkra_render::luz::{Ambiente, Luz};
use fenkra_render::tracador::{Ajustes, Preparada};
use fenkra_render::*;
use std::io::Write;
use std::sync::Arc;

/// Cilindro (ou tubo de furo `ri`) de eixo Z.
fn anel(re: f32, ri: f32, z0: f32, z1: f32) -> Arc<Malha> {
    let n = 72u32;
    let (mut p, mut nr, mut t) = (vec![], vec![], vec![]);
    // perfil percorrido com o material à esquerda: fora, topo, furo, base
    for (a, b, normal) in [((re, z0), (re, z1), (1., 0.)), ((re, z1), (ri, z1), (0., 1.)), ((ri, z1), (ri, z0), (-1., 0.)), ((ri, z0), (re, z0), (0., -1.))] {
        let k = p.len() as u32;
        for i in 0..=n {
            let f = std::f32::consts::TAU * i as f32 / n as f32;
            for (r, z) in [a, b] {
                p.push(Vec3::new(r * f.cos(), r * f.sin(), z));
                nr.push(Vec3::new(normal.0 * f.cos(), normal.0 * f.sin(), normal.1));
            }
        }
        for i in 0..n {
            let q = k + 2 * i;
            t.push([q, q + 2, q + 3]);
            t.push([q, q + 3, q + 1]);
        }
    }
    Malha::nova(p, nr, t)
}

fn main() {
    let pasta = std::path::PathBuf::from(std::env::args().nth(1).expect("pasta de saída"));
    std::fs::create_dir_all(&pasta).unwrap();
    let objeto = |malha, material| Objeto { malha, posicao: Affine3A::IDENTITY, material, chave: material as u64 };
    let mut c = Cena {
        objetos: vec![objeto(anel(30., 10., 0., 8.), 0), objeto(anel(16., 10., 8., 30.), 1)],
        materiais: vec![
            Material { cor: Vec3::new(0.55, 0.57, 0.6), metal: 1., rugosidade: 0.3, ..Default::default() },
            Material { cor: Vec3::new(0.02, 0.18, 0.6), rugosidade: 0.25, ..Default::default() },
        ],
        camera: Camera::olhando(Vec3::new(75., -120., 85.), Vec3::new(0., 0., 11.), Vec3::Z, 0.55),
        fundo: Fundo::Degrade([0.94, 0.95, 0.96], [0.78, 0.8, 0.84]),
        ..Default::default()
    };
    let antes = Cena { ambiente: Arc::new(Ambiente::Liso(Vec3::splat(0.85))), ..c.clone() };
    c.ambiente = Arc::new(Ambiente::Ceu { chao: Vec3::splat(0.3), horizonte: Vec3::splat(0.42), zenite: Vec3::splat(0.55) });
    c.piso = Piso::Sombra { z: 0. };
    c.luzes = vec![Luz::Area { centro: Vec3::new(-90., -60., 110.), u: Vec3::new(0.55, -0.83, 0.) * 30., v: Vec3::new(-0.55, -0.37, -0.75) * 30., radiancia: Vec3::splat(7.) }];
    let aj = Ajustes::default();
    let quadro = |c: &Cena, n: u32, ruido: bool| imagem(&Preparada::nova(c.clone()), &aj, &Revelacao { reducao_ruido: ruido, tom: Tom::Filme, ..Default::default() }, 360, 220, n, fios());
    let etapas: [(Imagem, u32); 4] = [
        (imagem(&Preparada::nova(antes), &aj, &Revelacao { tom: Tom::Linear, ..Default::default() }, 360, 220, 64, fios()), 10),
        (quadro(&c, 1, false), 4),
        (quadro(&c, 12, true), 4),
        (quadro(&c, 512, true), 18),
    ];
    let mut i = 0;
    for (im, vezes) in etapas {
        for _ in 0..vezes {
            let mut f = std::fs::File::create(pasta.join(format!("q{i:04}.ppm"))).unwrap();
            write!(f, "P6\n{} {}\n255\n", im.l, im.a).unwrap();
            let rgb: Vec<u8> = im.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            f.write_all(&rgb).unwrap();
            i += 1;
        }
    }
}
