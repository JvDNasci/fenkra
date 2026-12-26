// SPDX-License-Identifier: LGPL-2.1-or-later
//! B161: o caso gravado para o OpenFOAM e a busca do programa.

mod comum;

use comum::{cubo, dentro};
use fenkra_escoamento::openfoam::{arquivos, detectar_em, gravar, Caso, Instalacao};
use fenkra_escoamento::*;

fn caso(turbulento: bool) -> Caso {
    Caso { fluido: FLUIDOS[0].1, velocidade: 2., comprimento: 10., turbulento, iteracoes: 500 }
}

/// O caso sai completo, com todas as regiões em cada campo, chaves fechadas e o STL em metros.
#[test]
fn caso_do_openfoam_sai_completo() {
    let d = dentro();
    for turbulento in [false, true] {
        let a = arquivos(&d, &caso(turbulento));
        let ler = |n: &str| a.iter().find(|x| x.0 == n).map(|x| x.1.as_str());
        for n in ["system/blockMeshDict", "system/snappyHexMeshDict", "system/controlDict", "system/fvSchemes", "system/fvSolution", "constant/transportProperties", "constant/turbulenceProperties", "constant/triSurface/dominio.stl", "0/U", "0/p", "Allrun", "LEIA-ME.txt"] {
            assert!(ler(n).is_some_and(|t| !t.is_empty()), "{n}");
        }
        for n in ["0/k", "0/omega", "0/nut"] {
            assert_eq!(ler(n).is_some(), turbulento, "{n}");
        }
        for (n, t) in a.iter().filter(|x| x.0.starts_with("system") || x.0.starts_with("0/") || x.0.ends_with("Properties")) {
            for (abre, fecha) in [('{', '}'), ('(', ')')] {
                assert_eq!(t.matches(abre).count(), t.matches(fecha).count(), "{n}: {abre}");
            }
        }
        for (n, t) in a.iter().filter(|x| x.0.starts_with("0/")) {
            for r in &d.regioes {
                assert!(t.contains(&format!("    {} {{", r.nome)), "{n} sem {}", r.nome);
            }
        }
        // água: 1,002e-3/998 = 1,00401e-6 m²/s
        assert!(ler("constant/transportProperties").unwrap().contains("1.0040"));
        let stl = ler("constant/triSurface/dominio.stl").unwrap();
        assert_eq!(stl.matches("endsolid ").count(), 3);
        assert_eq!(stl.matches("endfacet").count(), d.regioes.iter().map(|r| r.tri.len()).sum::<usize>());
        let maior = stl.lines().filter(|l| l.trim_start().starts_with("vertex")).flat_map(|l| l.split_whitespace().skip(1)).map(|v| v.parse::<f64>().unwrap()).fold(0., f64::max);
        assert!((maior - 0.04).abs() < 1e-9, "{maior}");
        // a água entra na peça a 2 m/s, para +X ou −X
        let u = ler("0/U").unwrap();
        assert!(u.contains("(2.000000000e0 ") || u.contains("(-2.000000000e0 "), "{u}");
    }
}

/// Por fora, a caixa é a malha de fundo e o STL leva só a peça; a força entra nas metas.
#[test]
fn caso_por_fora_usa_a_caixa_como_malha_de_fundo() {
    let s = cubo();
    let g = Grade::tunel(&s, 0, 1., 8.).unwrap();
    let d = dominio_fluido(&s, &g, &Dominio::Fora { eixo: 0, sentido: 1. }).unwrap();
    let a = arquivos(&d, &caso(false));
    let ler = |n: &str| a.iter().find(|x| x.0 == n).unwrap().1.as_str();
    assert_eq!(ler("constant/triSurface/dominio.stl").matches("endsolid ").count(), 1);
    let b = ler("system/blockMeshDict");
    assert!(b.contains("entrada") && b.contains("saida_1") && b.contains("lados") && !b.contains("fundo"));
    assert!(ler("system/controlDict").contains("type forces;"));
}

#[test]
fn grava_em_pasta_nova_e_nao_apaga_nada() {
    let pasta = std::env::temp_dir().join(format!("fenkra-b161-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    let d = dentro();
    gravar(&pasta, &d, &caso(true)).unwrap();
    assert!(pasta.join("0/U").is_file() && pasta.join("constant/triSurface/dominio.stl").is_file());
    assert_eq!(gravar(&pasta, &d, &caso(true)).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    // detecção: sem nada, pela variável do terminal, pelo PATH e pela pasta de costume
    assert_eq!(detectar_em(|_| None, &[]), None);
    let achou = |p: &std::path::Path| Some(Instalacao { pasta: p.to_path_buf() });
    assert_eq!(detectar_em(|v| (v == "WM_PROJECT_DIR").then(|| pasta.clone().into()), &[]), achou(&pasta));
    let bin = pasta.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("simpleFoam"), "").unwrap();
    assert_eq!(detectar_em(|v| (v == "PATH").then(|| bin.clone().into()), &[]), achou(&bin));
    for v in ["v2212", "v2406"] {
        std::fs::create_dir_all(pasta.join("raiz").join(v)).unwrap();
    }
    assert_eq!(detectar_em(|_| None, &[(pasta.join("raiz"), "v")]), achou(&pasta.join("raiz").join("v2406")));
    std::fs::remove_dir_all(&pasta).unwrap();
}
