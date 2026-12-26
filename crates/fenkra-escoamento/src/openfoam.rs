// SPDX-License-Identifier: LGPL-2.1-or-later
//! Caso para o OpenFOAM, em processo à parte (B161, ADR 0133): grava a pasta pronta para rodar e diz se o
//! programa está neste computador. Nada do OpenFOAM entra no Fenkra: só escrevemos os arquivos de entrada.
//!
//! Escoamento incompressível parado no tempo (simpleFoam), laminar ou com k-ω SST; malha do
//! snappyHexMesh a partir das regiões do domínio. A sintaxe é a da distribuição OpenCFD, v2212 em diante.

use crate::dominio::{DominioFluido, Papel};
use crate::geometria::{norma, V3};
use crate::Fluido;
use std::ffi::OsString;
use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};

/// Maior número de células na malha de fundo, antes do refino.
const FUNDO_MAX: f64 = 1_500_000.;

/// Reynolds em que o duto redondo começa a deixar de ser laminar: serve de sugestão na tela.
pub const RE_TRANSICAO: f64 = 2300.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caso {
    pub fluido: Fluido,
    /// m/s: média na entrada
    pub velocidade: f64,
    /// diâmetro da entrada ou da frente da peça (mm)
    pub comprimento: f64,
    /// liga o modelo k-ω SST
    pub turbulento: bool,
    pub iteracoes: u32,
}

fn cabecalho(classe: &str, objeto: &str) -> String {
    format!("FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {classe};\n    object {objeto};\n}}\n\n")
}

fn vet(v: V3) -> String {
    format!("({:.9e} {:.9e} {:.9e})", v[0], v[1], v[2])
}

/// Caixa da malha de fundo (m) e as divisões dela.
fn fundo(d: &DominioFluido, c: &Caso) -> (V3, V3, [usize; 3]) {
    let (lo, hi) = d.caixa;
    // por fora, a caixa é o próprio túnel; por dentro ela sobra um pouco e o que passa da parede é jogado fora
    let mut lado = c.comprimento / if d.corrente.is_some() { 4. } else { 8. };
    let folga = if d.corrente.is_some() { 0. } else { 1. };
    let conta = |lado: f64| (0..3).map(|k| ((hi[k] - lo[k]) / lado + 2. * folga).ceil().max(1.)).product::<f64>();
    while conta(lado) > FUNDO_MAX {
        lado *= 1.1;
    }
    let a: V3 = std::array::from_fn(|k| (lo[k] - folga * lado * [0.83, 0.89, 0.97][k]) * 1e-3);
    let b: V3 = std::array::from_fn(|k| (hi[k] + folga * lado * [0.91, 0.79, 0.87][k]) * 1e-3);
    (a, b, std::array::from_fn(|k| ((b[k] - a[k]) * 1e3 / lado).ceil().max(1.) as usize))
}

fn block_mesh(d: &DominioFluido, c: &Caso) -> String {
    let (a, b, n) = fundo(d, c);
    let mut s = cabecalho("dictionary", "blockMeshDict");
    s += "scale 1;\n\nvertices\n(\n";
    for p in [[a[0], a[1], a[2]], [b[0], a[1], a[2]], [b[0], b[1], a[2]], [a[0], b[1], a[2]], [a[0], a[1], b[2]], [b[0], a[1], b[2]], [b[0], b[1], b[2]], [a[0], b[1], b[2]]] {
        let _ = writeln!(s, "    {}", vet(p));
    }
    let _ = write!(s, ");\n\nblocks\n(\n    hex (0 1 2 3 4 5 6 7) ({} {} {}) simpleGrading (1 1 1)\n);\n\nedges ();\n\nboundary\n(\n", n[0], n[1], n[2]);
    // −X, +X, −Y, +Y, −Z, +Z, com a normal para fora
    const FACES: [&str; 6] = ["(0 4 7 3)", "(1 2 6 5)", "(0 1 5 4)", "(3 7 6 2)", "(0 3 2 1)", "(4 5 6 7)"];
    let mut patch = |nome: &str, lados: &[usize]| {
        let f: Vec<&str> = lados.iter().map(|l| FACES[*l]).collect();
        let _ = writeln!(s, "    {nome}\n    {{\n        type patch;\n        faces ({});\n    }}", f.join(" "));
    };
    match d.corrente {
        Some((eixo, sentido)) => {
            let (e, sai) = if sentido > 0. { (2 * eixo, 2 * eixo + 1) } else { (2 * eixo + 1, 2 * eixo) };
            patch("entrada", &[e]);
            patch("saida_1", &[sai]);
            patch("lados", &(0..6).filter(|l| l / 2 != eixo).collect::<Vec<_>>());
        }
        None => patch("fundo", &[0, 1, 2, 3, 4, 5]),
    }
    s += ");\n\nmergePatchPairs ();\n";
    s
}

fn tipo(p: Papel) -> &'static str {
    match p {
        Papel::Entrada | Papel::Saida | Papel::Lado => "patch",
        Papel::Tampa | Papel::Parede => "wall",
    }
}

/// Regiões que vão no STL: por fora só a peça, porque a caixa já é a malha de fundo.
fn no_stl(d: &DominioFluido, p: Papel) -> bool {
    d.corrente.is_none() || p == Papel::Parede
}

fn snappy(d: &DominioFluido) -> String {
    let mut s = cabecalho("dictionary", "snappyHexMeshDict");
    s += "castellatedMesh true;\nsnap true;\naddLayers false;\n\ngeometry\n{\n    dominio.stl\n    {\n        type triSurfaceMesh;\n        name dominio;\n        regions\n        {\n";
    let regioes: Vec<_> = d.regioes.iter().filter(|r| no_stl(d, r.papel)).collect();
    for r in &regioes {
        let _ = writeln!(s, "            {0} {{ name {0}; }}", r.nome);
    }
    s += "        }\n    }\n}\n\ncastellatedMeshControls\n{\n    maxLocalCells 2000000;\n    maxGlobalCells 6000000;\n    minRefinementCells 10;\n    maxLoadUnbalance 0.10;\n    nCellsBetweenLevels 3;\n    features ();\n    refinementSurfaces\n    {\n        dominio\n        {\n";
    let nivel = if d.corrente.is_some() { "(2 3)" } else { "(1 2)" };
    let _ = writeln!(s, "            level {nivel};\n            regions\n            {{");
    for r in &regioes {
        let _ = writeln!(s, "                {} {{ level {nivel}; patchInfo {{ type {}; }} }}", r.nome, tipo(r.papel));
    }
    let _ = write!(s, "            }}\n        }}\n    }}\n    resolveFeatureAngle 30;\n    refinementRegions {{}}\n    locationInMesh {};\n    allowFreeStandingZoneFaces true;\n}}\n\n", vet(d.dentro.map(|v| v * 1e-3)));
    s += "snapControls\n{\n    nSmoothPatch 3;\n    tolerance 2.0;\n    nSolveIter 50;\n    nRelaxIter 5;\n    nFeatureSnapIter 10;\n    implicitFeatureSnap true;\n    explicitFeatureSnap false;\n    multiRegionFeatureSnap true;\n}\n\n";
    s += "addLayersControls\n{\n    relativeSizes true;\n    layers {}\n    expansionRatio 1.2;\n    finalLayerThickness 0.4;\n    minThickness 0.1;\n    nGrow 0;\n    featureAngle 60;\n    nRelaxIter 5;\n    nSmoothSurfaceNormals 1;\n    nSmoothNormals 3;\n    nSmoothThickness 10;\n    maxFaceThicknessRatio 0.5;\n    maxThicknessToMedialRatio 0.3;\n    minMedialAxisAngle 90;\n    nBufferCellsNoExtrude 0;\n    nLayerIter 50;\n}\n\n";
    s += "meshQualityControls\n{\n    maxNonOrtho 65;\n    maxBoundarySkewness 20;\n    maxInternalSkewness 4;\n    maxConcave 80;\n    minVol 1e-16;\n    minTetQuality 1e-15;\n    minArea -1;\n    minTwist 0.02;\n    minDeterminant 0.001;\n    minFaceWeight 0.05;\n    minVolRatio 0.01;\n    minTriangleTwist -1;\n    nSmoothScale 4;\n    errorReduction 0.75;\n    relaxed { maxNonOrtho 75; }\n}\n\nmergeTolerance 1e-6;\n";
    s
}

/// Um campo de partida: valor interno e a condição de cada região.
fn campo(d: &DominioFluido, nome: &str, vetor: bool, dimensoes: &str, interno: &str, de: impl Fn(Papel) -> String) -> String {
    let mut s = cabecalho(if vetor { "volVectorField" } else { "volScalarField" }, nome);
    let _ = write!(s, "dimensions {dimensoes};\ninternalField uniform {interno};\n\nboundaryField\n{{\n");
    for r in &d.regioes {
        let _ = writeln!(s, "    {} {{ {} }}", r.nome, de(r.papel));
    }
    if d.corrente.is_none() {
        // a malha de fundo perde todas as faces no corte, mas a região vazia continua na lista
        let _ = writeln!(s, "    fundo {{ {} }}", if nome == "nut" { format!("type calculated; value uniform {interno};") } else { "type zeroGradient;".into() });
    }
    s += "}\n";
    s
}

fn controle(d: &DominioFluido, c: &Caso) -> String {
    let mut s = cabecalho("dictionary", "controlDict");
    let _ = write!(
        s,
        "application simpleFoam;\nstartFrom latestTime;\nstartTime 0;\nstopAt endTime;\nendTime {0};\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval {0};\npurgeWrite 2;\nwriteFormat ascii;\nwritePrecision 8;\nwriteCompression off;\ntimeFormat general;\ntimePrecision 6;\nrunTimeModifiable true;\n\nfunctions\n{{\n",
        c.iteracoes.max(1)
    );
    // metas: pressão média e vazão em cada boca, e a força na peça por fora. A pressão é dividida pela densidade
    for r in d.regioes.iter().filter(|r| matches!(r.papel, Papel::Entrada | Papel::Saida)) {
        for (o, op, f) in [("pressao", "areaAverage", "p"), ("vazao", "sum", "phi")] {
            let _ = writeln!(s, "    {o}_{0}\n    {{\n        type surfaceFieldValue;\n        libs (fieldFunctionObjects);\n        regionType patch;\n        name {0};\n        operation {op};\n        fields ({f});\n        writeFields false;\n        writeControl timeStep;\n        writeInterval 10;\n    }}", r.nome);
        }
    }
    if d.corrente.is_some() {
        let _ = writeln!(s, "    forca\n    {{\n        type forces;\n        libs (forces);\n        patches (peca);\n        rho rhoInf;\n        rhoInf {:e};\n        CofR (0 0 0);\n        writeControl timeStep;\n        writeInterval 10;\n    }}", c.fluido.densidade);
    }
    s += "}\n";
    s
}

/// Todos os arquivos do caso: caminho dentro da pasta e conteúdo.
pub fn arquivos(d: &DominioFluido, c: &Caso) -> Vec<(&'static str, String)> {
    // velocidade na direção que entra na peça: contra a normal da boca
    let u: V3 = d.regiao(Papel::Entrada).next().map_or([0.; 3], |r| {
        let a = r.area_vet();
        a.map(|v| -v / norma(a).max(1e-300) * c.velocidade)
    });
    let partida = if d.corrente.is_some() { vet(u) } else { "(0 0 0)".to_string() };
    // turbulência de partida na entrada: intensidade de 5 % e mistura de 7 % do diâmetro, valores de praxe
    let k = 1.5 * (0.05 * c.velocidade).powi(2);
    let omega = k.sqrt() / (0.09f64.powf(0.25) * 0.07 * c.comprimento * 1e-3);
    let (sk, so) = (format!("{k:.6e}"), format!("{omega:.6e}"));
    let nut = format!("{:.6e}", k / omega.max(1e-300));
    let mut v = vec![
        ("system/blockMeshDict", block_mesh(d, c)),
        ("system/snappyHexMeshDict", snappy(d)),
        ("system/controlDict", controle(d, c)),
        (
            "system/fvSchemes",
            cabecalho("dictionary", "fvSchemes")
                + "ddtSchemes { default steadyState; }\ngradSchemes { default cellLimited Gauss linear 1; }\ndivSchemes\n{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n    div(phi,k) bounded Gauss upwind;\n    div(phi,omega) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear limited 0.5; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default limited 0.5; }\nwallDist { method meshWave; }\n",
        ),
        (
            "system/fvSolution",
            cabecalho("dictionary", "fvSolution")
                + "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.05; }\n    \"(U|k|omega)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-9; relTol 0.05; }\n}\n\nSIMPLE\n{\n    nNonOrthogonalCorrectors 1;\n    consistent yes;\n    residualControl { p 1e-4; U 1e-5; \"(k|omega)\" 1e-5; }\n}\n\nrelaxationFactors\n{\n    equations { U 0.8; \"(k|omega)\" 0.7; }\n}\n",
        ),
        ("constant/transportProperties", cabecalho("dictionary", "transportProperties") + &format!("transportModel Newtonian;\nnu [0 2 -1 0 0 0 0] {:.9e};\n", c.fluido.cinematica())),
        (
            "constant/turbulenceProperties",
            cabecalho("dictionary", "turbulenceProperties") + if c.turbulento { "simulationType RAS;\nRAS\n{\n    RASModel kOmegaSST;\n    turbulence on;\n    printCoeffs on;\n}\n" } else { "simulationType laminar;\n" },
        ),
        ("constant/triSurface/dominio.stl", d.stl(|r| no_stl(d, r.papel))),
        (
            "0/U",
            campo(d, "U", true, "[0 1 -1 0 0 0 0]", &partida, |p| match p {
                Papel::Entrada => format!("type fixedValue; value uniform {};", vet(u)),
                Papel::Saida => "type inletOutlet; inletValue uniform (0 0 0); value uniform (0 0 0);".into(),
                Papel::Tampa | Papel::Parede => "type noSlip;".into(),
                Papel::Lado => "type slip;".into(),
            }),
        ),
        (
            "0/p",
            campo(d, "p", false, "[0 2 -2 0 0 0 0]", "0", |p| match p {
                Papel::Saida => "type fixedValue; value uniform 0;".into(),
                Papel::Lado => "type slip;".into(),
                _ => "type zeroGradient;".into(),
            }),
        ),
    ];
    if c.turbulento {
        let escalar = |valor: &str, parede: &str| {
            let (valor, parede) = (valor.to_string(), parede.to_string());
            move |p: Papel| match p {
                Papel::Entrada => format!("type fixedValue; value uniform {valor};"),
                Papel::Saida => format!("type inletOutlet; inletValue uniform {valor}; value uniform {valor};"),
                Papel::Tampa | Papel::Parede => format!("type {parede}; value uniform {valor};"),
                Papel::Lado => "type slip;".to_string(),
            }
        };
        v.push(("0/k", campo(d, "k", false, "[0 2 -2 0 0 0 0]", &sk, escalar(&sk, "kqRWallFunction"))));
        v.push(("0/omega", campo(d, "omega", false, "[0 0 -1 0 0 0 0]", &so, escalar(&so, "omegaWallFunction"))));
        v.push((
            "0/nut",
            campo(d, "nut", false, "[0 2 -1 0 0 0 0]", &nut, |p| match p {
                Papel::Tampa | Papel::Parede => "type nutkWallFunction; value uniform 0;".into(),
                _ => format!("type calculated; value uniform {nut};"),
            }),
        ));
    }
    v.push(("Allrun", "#!/bin/sh\ncd \"${0%/*}\" || exit 1\n. \"${WM_PROJECT_DIR:?Abra o terminal do OpenFOAM antes}/bin/tools/RunFunctions\"\nset -e\nrunApplication blockMesh\nrunApplication snappyHexMesh -overwrite\nrunApplication checkMesh\nrunApplication simpleFoam\n".into()));
    v.push(("Allclean", "#!/bin/sh\ncd \"${0%/*}\" || exit 1\n. \"${WM_PROJECT_DIR:?Abra o terminal do OpenFOAM antes}/bin/tools/CleanFunctions\"\ncleanCase0() { rm -rf postProcessing log.* [1-9]* constant/polyMesh; }\ncleanCase0\n".into()));
    v.push(("LEIA-ME.txt", leia_me(d, c)));
    v
}

fn leia_me(d: &DominioFluido, c: &Caso) -> String {
    let mut s = String::from("Caso de escoamento gravado pelo Fenkra para o OpenFOAM (experimental).\n\nPrecisa da distribuição OpenCFD, v2212 ou mais nova.\nAbra o terminal do OpenFOAM nesta pasta e rode:  sh ./Allrun\nPara apagar o resultado e recomeçar:  sh ./Allclean\n\n");
    let _ = writeln!(s, "Volume do fluido: {:.6e} m3\nDensidade: {} kg/m3\nViscosidade: {:e} Pa.s\nVelocidade na entrada: {} m/s\nRegime: {}\n\nRegiões:", d.volume * 1e-9, c.fluido.densidade, c.fluido.viscosidade, c.velocidade, if c.turbulento { "turbulento, k-omega SST" } else { "laminar" });
    for r in &d.regioes {
        let _ = writeln!(s, "  {:<10} {}", r.nome, match r.papel {
            Papel::Entrada => "entrada, velocidade imposta",
            Papel::Saida => "saída, pressão zero",
            Papel::Tampa => "abertura tampada, parede",
            Papel::Parede => "parede sem escorregar",
            Papel::Lado => "lado do túnel, sem atrito",
        });
    }
    s += "\nLeia os números em postProcessing. A pressão (p) sai dividida pela densidade: multiplique por ela para ter Pa.\nConfira o log.checkMesh e repita com malha mais fina antes de confiar no resultado.\n";
    s
}

/// Grava o caso numa pasta nova. Pasta que já existe com alguma coisa dentro é recusada: nada é apagado.
pub fn gravar(pasta: &Path, d: &DominioFluido, c: &Caso) -> io::Result<()> {
    if pasta.exists() && std::fs::read_dir(pasta)?.next().is_some() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a pasta já existe e não está vazia"));
    }
    for (nome, texto) in arquivos(d, c) {
        let p = pasta.join(nome);
        if let Some(pai) = p.parent() {
            std::fs::create_dir_all(pai)?;
        }
        std::fs::write(p, texto)?;
    }
    Ok(())
}

/// Onde o OpenFOAM foi achado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instalacao {
    pub pasta: PathBuf,
}

/// Procura o OpenFOAM neste computador. Não enxerga instalação dentro de WSL ou de contêiner.
pub fn detectar() -> Option<Instalacao> {
    let mut raizes: Vec<(PathBuf, &str)> = vec![];
    if cfg!(windows) {
        for v in ["ProgramFiles", "APPDATA", "LOCALAPPDATA"] {
            if let Some(p) = std::env::var_os(v).map(PathBuf::from) {
                raizes.push((p.join("ESI-OpenCFD").join("OpenFOAM"), "v"));
                raizes.push((p, "blueCFD-Core"));
            }
        }
    } else {
        raizes.extend([(PathBuf::from("/opt"), "openfoam"), (PathBuf::from("/usr/lib/openfoam"), "openfoam")]);
    }
    detectar_em(|v| std::env::var_os(v), &raizes)
}

/// A busca, com o ambiente e as pastas por fora: a variável do terminal do OpenFOAM, o PATH e as pastas
/// em que ele costuma ficar (começo do nome da subpasta).
pub fn detectar_em(var: impl Fn(&str) -> Option<OsString>, raizes: &[(PathBuf, &str)]) -> Option<Instalacao> {
    if let Some(p) = var("WM_PROJECT_DIR").map(PathBuf::from).filter(|p| p.is_dir()) {
        return Some(Instalacao { pasta: p });
    }
    if let Some(p) = var("PATH").and_then(|v| std::env::split_paths(&v).find(|p| ["simpleFoam", "simpleFoam.exe"].iter().any(|n| p.join(n).is_file()))) {
        return Some(Instalacao { pasta: p });
    }
    let mut achadas: Vec<PathBuf> = raizes
        .iter()
        .filter_map(|(r, nome)| Some((std::fs::read_dir(r).ok()?, *nome)))
        .flat_map(|(d, nome)| d.flatten().map(|e| e.path()).filter(move |p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(nome))))
        .collect();
    achadas.sort();
    achadas.pop().map(|pasta| Instalacao { pasta })
}
