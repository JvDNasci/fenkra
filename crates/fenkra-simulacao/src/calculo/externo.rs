// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ponte para o CalculiX (B132): grava a peça no formato `.inp`, chama o programa em outro processo e lê
//! o `.frd` e o `.dat` de volta.
//!
//! O CalculiX é GPL e não vem com o Fenkra: roda à parte, se a pessoa o tiver instalado. Sem ele, o
//! arquivo de entrada ainda serve para levar a conta a outro lugar.
//!
//! A malha é a da grade de cálculo com cada célula inteira ou fora (corte na metade do volume). Peça de
//! faces retas sai exata; face curva ou inclinada vira degrau, e a tensão junto dela não vale. A
//! diferença de volume acompanha o resultado.

use super::*;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Variável de ambiente com o programa ou a pasta dele.
pub const VARIAVEL: &str = "FENKRA_CCX";
/// Nome dos arquivos da conta.
pub const NOME: &str = "estudo";

/// Ordem dos 20 nós do C3D20 em índices de [`NOS`]: base, topo, meios da base, do topo e das colunas.
const ORDEM: [usize; 20] = [0, 1, 3, 2, 4, 5, 7, 6, 8, 13, 9, 12, 10, 15, 11, 14, 16, 17, 19, 18];

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Opcoes {
    /// passa do escoamento sem endurecer (plasticidade perfeita)
    pub plastico: bool,
    /// deslocamento grande: o equilíbrio é o da peça já deformada
    pub grandes: bool,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ErroExterno {
    #[error(transparent)]
    Sim(#[from] ErroSim),
    #[error("não foi possível gravar ou abrir: {0}")]
    Arquivo(String),
    #[error("o CalculiX parou com erro: {0}")]
    Falhou(String),
    #[error("resultado incompleto: {0}")]
    Resultado(String),
}

/// Quadrado de oito nós na superfície da malha: cantos em volta e depois os meios dos lados.
#[derive(Clone, Copy, Debug)]
struct Quadro {
    nos: [u32; 8],
    normal: [f64; 3],
}

/// O modelo pronto para gravar, com o que é preciso para ler a resposta.
#[derive(Clone, Debug)]
pub struct Entrada {
    pub texto: String,
    /// posição de cada nó; o nó `i` do arquivo é `nos[i − 1]`
    pub nos: Vec<[f64; 3]>,
    /// elementos, com os nós na ordem do arquivo
    pub elementos: Vec<[u32; 20]>,
    pub presos: Vec<u32>,
    /// força em cada nó carregado
    pub cargas: Vec<(u32, [f64; 3])>,
    /// diferença relativa entre o volume dos elementos e o da peça
    pub erro_volume: f64,
    pub lado_max: f64,
    pub lado_min: f64,
    quadros: Vec<Quadro>,
}

impl Entrada {
    pub fn carga_total(&self) -> [f64; 3] {
        self.cargas.iter().fold([0.; 3], |s, (_, f)| [0, 1, 2].map(|k| s[k] + f[k]))
    }
}

/// Célula aceita mais perto (até duas de distância).
fn mais_perto(g: &Grade, celula: usize, serve: &dyn Fn(usize) -> bool) -> Option<usize> {
    let (p, n) = (g.ijk(celula).map(|v| v as i64), g.n());
    let mut melhor: Option<(i64, usize)> = None;
    for i in 0..125i64 {
        let d = [i % 5 - 2, i / 5 % 5 - 2, i / 25 - 2];
        let q = [0, 1, 2].map(|k| p[k] + d[k]);
        if (0..3).all(|k| q[k] >= 0 && q[k] < n[k] as i64) {
            let c = (d.iter().map(|v| v * v).sum::<i64>(), g.indice(q.map(|v| v as usize)));
            if serve(c.1) && melhor.is_none_or(|m| c < m) {
                melhor = Some(c);
            }
        }
    }
    melhor.map(|m| m.1)
}

/// Monta a entrada do CalculiX a partir do mesmo modelo do motor interno.
pub fn entrada(m: &Modelo, o: &Opcoes) -> Result<Entrada, ErroSim> {
    let Some(e) = m.material.e.filter(|e| *e > 0. && m.tamanho > 0.) else {
        return Err(ErroSim::Incompleto("material ou tamanho do elemento".into()));
    };
    if m.fixas.is_empty() || m.cargas.is_empty() {
        return Err(ErroSim::Incompleto("fixação ou carga".into()));
    }
    let escoa = m.material.escoamento.filter(|s| *s > 0.);
    if o.plastico && escoa.is_none() {
        return Err(ErroSim::Incompleto("tensão de escoamento".into()));
    }
    let mut malha = m.malha.clone();
    if malha.volume() < 0. {
        for t in &mut malha.tri {
            t.swap(1, 2);
        }
    }
    let g = Grade::nova(&malha, m.tamanho)?;
    let n = g.n();
    let fica = |c: usize| match g.celulas[c] {
        Celula::Fora => false,
        Celula::Cheia => true,
        Celula::Cortada(i) => g.cortadas[i as usize].fracao >= 0.5,
    };

    // ---- nós e elementos
    let mut nome: HashMap<[usize; 3], u32> = HashMap::new();
    let mut nos: Vec<V3> = vec![];
    let mut elementos = vec![];
    let mut volume = 0.;
    // nós da célula na ordem de `NOS`
    let mut da_celula: HashMap<usize, [u32; 20]> = HashMap::new();
    for c in (0..g.celulas.len()).filter(|c| fica(*c)) {
        let p = g.ijk(c);
        let ids = NOS.map(|q| {
            let ch = [0, 1, 2].map(|k| p[k] * 2 + q[k] as usize);
            *nome.entry(ch).or_insert_with(|| {
                nos.push([0, 1, 2].map(|k| {
                    let (l, i) = (&g.linhas[k], ch[k] / 2);
                    if ch[k] % 2 == 0 { l[i] } else { (l[i] + l[i + 1]) / 2. }
                }));
                nos.len() as u32
            })
        });
        let d = g.dim(c);
        volume += d[0] * d[1] * d[2];
        elementos.push(ORDEM.map(|i| ids[i]));
        da_celula.insert(c, ids);
    }
    if elementos.is_empty() {
        return Err(ErroSim::ElementoGrande);
    }
    if nos.len() > MAX_NOS {
        return Err(ErroSim::MalhaGrande { nos: nos.len(), maximo: MAX_NOS });
    }
    let vizinha = |c: usize, eixo: usize, mais: bool| -> Option<usize> {
        let mut p = g.ijk(c);
        if mais && p[eixo] + 1 < n[eixo] {
            p[eixo] += 1;
        } else if !mais && p[eixo] > 0 {
            p[eixo] -= 1;
        } else {
            return None;
        }
        Some(g.indice(p)).filter(|v| fica(*v))
    };

    // ---- fixação e cargas, da superfície de verdade para os nós
    let mut presos = std::collections::BTreeSet::new();
    let mut cargas: std::collections::BTreeMap<u32, V3> = Default::default();
    let mut por = |c: usize, x: V3, f: V3| {
        let r = g.ref_de(c, x).map(|v| v.clamp(-1., 1.));
        for (id, w) in da_celula[&c].iter().zip(forma(r)) {
            let v = cargas.entry(*id).or_insert([0.; 3]);
            *v = [0, 1, 2].map(|k| v[k] + w * f[k]);
        }
    };
    let areas: Vec<f64> = m.cargas.iter().map(|c| if let Carga::Forca { faces, .. } = c { malha.area(faces) } else { 0. }).collect();
    for p in &g.pecas {
        let face = malha.face[p.tri as usize];
        let com: Vec<usize> = (0..m.cargas.len()).filter(|i| matches!(&m.cargas[*i], Carga::Forca { faces, .. } | Carga::Pressao { faces, .. } if faces.contains(&face))).collect();
        let fixa = m.fixas.contains(&face);
        if !fixa && com.is_empty() {
            continue;
        }
        let Some(mut c) = mais_perto(&g, p.celula, &fica) else { return Err(ErroSim::ElementoGrande) };
        let pts = pontos_da_peca(&g, &malha, p);
        for &i in &com {
            for (x, nn, w) in &pts {
                let f = match &m.cargas[i] {
                    Carga::Forca { vetor, .. } => g.rot.ida(*vetor).map(|v| v * w / areas[i]),
                    Carga::Pressao { valor, .. } => nn.map(|v| -v * valor * w),
                    Carga::Volume { .. } => [0.; 3],
                };
                por(c, *x, f);
            }
        }
        if let (true, Some((_, nn, _))) = (fixa, pts.first()) {
            // a face do elemento que olha para o lado da superfície, já na borda da malha
            let eixo = (0..3).max_by(|a, b| nn[*a].abs().total_cmp(&nn[*b].abs())).unwrap_or(0);
            let mais = nn[eixo] > 0.;
            while let Some(v) = vizinha(c, eixo, mais) {
                c = v;
            }
            for (q, id) in NOS.iter().zip(&da_celula[&c]) {
                if q[eixo] == if mais { 2 } else { 0 } {
                    presos.insert(*id);
                }
            }
        }
    }
    let ro = m.material.densidade * 1e-9;
    let acel = m.cargas.iter().fold([0.; 3], |a, c| if let Carga::Volume { aceleracao } = c { [0, 1, 2].map(|k| a[k] + aceleracao[k]) } else { a });
    let acel = g.rot.ida(acel);
    if norma(acel) > 0. && ro > 0. {
        for c in (0..g.celulas.len()).filter(|c| fica(*c)) {
            let (d, p) = (g.dim(c), g.ijk(c));
            // 27 pontos do bloco inteiro
            let v = d[0] * d[1] * d[2] / 8.;
            for i in 0..27 {
                let q = [G3[i % 3], G3[i / 3 % 3], G3[i / 9]];
                let x = [0, 1, 2].map(|k| g.linhas[k][p[k]] + (q[k].0 + 1.) / 2. * d[k]);
                por(c, x, acel.map(|a| a * ro * v * q[0].1 * q[1].1 * q[2].1));
            }
        }
    }
    if presos.is_empty() || cargas.is_empty() {
        return Err(ErroSim::Incompleto("fixação ou carga com área".into()));
    }
    if !tudo_preso(nos.len(), &elementos, &presos) {
        return Err(ErroSim::ParteSolta);
    }

    // ---- superfície, para pintar o resultado
    let mut quadros = vec![];
    for (c, ids) in &da_celula {
        for eixo in 0..3 {
            for mais in [false, true] {
                if vizinha(*c, eixo, mais).is_some() {
                    continue;
                }
                let (u, v) = ((eixo + 1) % 3, (eixo + 2) % 3);
                let no = |a: u8, b: u8| {
                    let mut q = [0u8; 3];
                    (q[eixo], q[u], q[v]) = (if mais { 2 } else { 0 }, a, b);
                    ids[NOS.iter().position(|x| *x == q).expect("nó da face")]
                };
                let mut l = [no(0, 0), no(2, 0), no(2, 2), no(0, 2), no(1, 0), no(2, 1), no(1, 2), no(0, 1)];
                if !mais {
                    l = [l[0], l[3], l[2], l[1], l[7], l[6], l[5], l[4]];
                }
                let mut normal = [0.; 3];
                normal[eixo] = if mais { 1. } else { -1. };
                quadros.push(Quadro { nos: l, normal: g.rot.volta(normal) });
            }
        }
    }
    quadros.sort_by_key(|q| q.nos);

    let (lado_max, lado_min) = g.lados();
    let mut r = Entrada {
        texto: String::new(),
        nos: nos.into_iter().map(|p| g.rot.volta(p)).collect(),
        elementos,
        presos: presos.into_iter().collect(),
        cargas: cargas.into_iter().map(|(i, f)| (i, g.rot.volta(f))).collect(),
        erro_volume: (volume - g.volume_malha) / g.volume_malha,
        lado_max,
        lado_min,
        quadros,
    };
    r.texto = escrever(&r, m, e, o.plastico.then_some(escoa).flatten(), o);
    Ok(r)
}

/// Cada pedaço da malha em degraus tem algum nó preso.
fn tudo_preso(nos: usize, elementos: &[[u32; 20]], presos: &std::collections::BTreeSet<u32>) -> bool {
    let mut pai: Vec<u32> = (0..=nos as u32).collect();
    fn raiz(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    for e in elementos {
        let a = raiz(&mut pai, e[0]);
        for n in &e[1..] {
            let b = raiz(&mut pai, *n);
            pai[b as usize] = a;
        }
    }
    let com: HashSet<u32> = presos.iter().map(|i| raiz(&mut pai, *i)).collect();
    (1..=nos as u32).all(|i| com.contains(&raiz(&mut pai, i)))
}

/// Texto do `.inp`: mm, N, MPa e t. A ordem é sempre a mesma para o mesmo modelo.
fn escrever(r: &Entrada, m: &Modelo, e: f64, escoa: Option<f64>, o: &Opcoes) -> String {
    let mut t = String::from("** Fenkra: estudo de simulacao. Unidades: mm, N, MPa.\n*NODE, NSET=NTODOS\n");
    // `write!` em String não falha
    for (i, p) in r.nos.iter().enumerate() {
        let _ = writeln!(t, "{}, {:.9e}, {:.9e}, {:.9e}", i + 1, p[0], p[1], p[2]);
    }
    t.push_str("*ELEMENT, TYPE=C3D20, ELSET=ETODOS\n");
    for (i, el) in r.elementos.iter().enumerate() {
        // no máximo 16 valores por linha; a vírgula no fim continua na outra
        let v = el.map(|n| n.to_string());
        let _ = writeln!(t, "{}, {},\n{}", i + 1, v[..10].join(", "), v[10..].join(", "));
    }
    t.push_str("*NSET, NSET=FIXA\n");
    for l in r.presos.chunks(10) {
        let _ = writeln!(t, "{}", l.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "));
    }
    let _ = writeln!(t, "*MATERIAL, NAME=PECA\n*ELASTIC\n{e:.9e}, {}", m.material.nu);
    if let Some(s) = escoa {
        let _ = writeln!(t, "*PLASTIC\n{s:.9e}, 0.");
    }
    t.push_str("*SOLID SECTION, ELSET=ETODOS, MATERIAL=PECA\n*BOUNDARY\nFIXA, 1, 3\n");
    if escoa.is_some() || o.grandes {
        // em partes: a conta segue o caminho da carga
        let _ = writeln!(t, "*STEP{}, INC=500\n*STATIC\n0.1, 1.", if o.grandes { ", NLGEOM" } else { "" });
    } else {
        t.push_str("*STEP\n*STATIC\n");
    }
    t.push_str("*CLOAD\n");
    for (n, f) in &r.cargas {
        for (k, v) in f.iter().enumerate().filter(|x| *x.1 != 0.) {
            let _ = writeln!(t, "{n}, {}, {v:.9e}", k + 1);
        }
    }
    t.push_str("*NODE FILE\nU\n*EL FILE\nS\n*NODE PRINT, NSET=FIXA, TOTALS=ONLY\nRF\n*END STEP\n");
    t
}

// ------------------------------------------------------------------ leitura

/// Últimos deslocamentos e tensões gravados no `.frd`.
#[derive(Clone, Debug, Default)]
pub struct Campos {
    /// quanto da carga foi aplicado; 1 = tudo
    pub tempo: f64,
    pub desloc: HashMap<u32, [f64; 3]>,
    /// xx, yy, zz e os três cisalhamentos
    pub tensao: HashMap<u32, [f64; 6]>,
}

/// Lê o `.frd` em texto. Colunas fixas: `-1`, o nó em 5 ou 10 casas e valores de 12 casas, que podem vir
/// colados. Cada bloco novo com o mesmo nome substitui o anterior.
pub fn ler_frd(texto: &str) -> Result<Campos, String> {
    #[derive(PartialEq)]
    enum Bloco {
        Nada,
        Desloc,
        Tensao,
    }
    let mut c = Campos::default();
    let mut bloco = Bloco::Nada;
    let mut tempo = 0.;
    for (i, l) in texto.lines().enumerate() {
        let ruim = || format!("linha {} do arquivo de resultado não foi entendida", i + 1);
        if l.starts_with("  100C") {
            tempo = l.get(12..24).and_then(|v| v.trim().parse().ok()).ok_or_else(ruim)?;
            bloco = Bloco::Nada;
        } else if l.starts_with(" -4") {
            bloco = match l.split_whitespace().nth(1) {
                Some("DISP") => {
                    c.desloc.clear();
                    c.tempo = tempo;
                    Bloco::Desloc
                }
                Some("STRESS") => {
                    c.tensao.clear();
                    Bloco::Tensao
                }
                _ => Bloco::Nada,
            };
        } else if l.starts_with(" -3") {
            bloco = Bloco::Nada;
        } else if l.starts_with(" -1") && bloco != Bloco::Nada {
            let l = l.trim_end();
            let no = if l.len() >= 13 && (l.len() - 13) % 12 == 0 {
                13
            } else if l.len() >= 8 && (l.len() - 8) % 12 == 0 {
                8
            } else {
                return Err(ruim());
            };
            let n: u32 = l.get(3..no).and_then(|v| v.trim().parse().ok()).ok_or_else(ruim)?;
            let v: Vec<f64> = (no..l.len()).step_by(12).map(|a| l.get(a..a + 12).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())).collect::<Option<_>>().ok_or_else(ruim)?;
            match bloco {
                Bloco::Desloc if v.len() >= 3 => {
                    c.desloc.insert(n, [v[0], v[1], v[2]]);
                }
                Bloco::Tensao if v.len() >= 6 => {
                    c.tensao.insert(n, std::array::from_fn(|k| v[k]));
                }
                _ => return Err(ruim()),
            }
        }
    }
    if c.desloc.is_empty() || c.tensao.is_empty() {
        return Err("faltam os deslocamentos ou as tensões".into());
    }
    Ok(c)
}

/// Última soma de forças do conjunto preso no `.dat`: a linha com o nome e, depois dela, os três valores.
pub fn ler_forca(texto: &str) -> Option<[f64; 3]> {
    let l: Vec<&str> = texto.lines().collect();
    let i = l.iter().rposition(|x| x.contains("total force") && x.contains("FIXA"))?;
    let v: Vec<f64> = l[i + 1..].iter().find(|x| !x.trim().is_empty())?.split_whitespace().map(|v| v.parse().ok()).collect::<Option<_>>()?;
    (v.len() >= 3).then(|| [v[0], v[1], v[2]])
}

/// Põe a resposta no mesmo formato do motor interno.
pub fn resultado(e: &Entrada, c: &Campos, forca: [f64; 3]) -> Result<Resultado, ErroExterno> {
    if c.tempo < 0.9999 {
        return Err(ErroExterno::Resultado(format!("a conta parou com {:.0} % da carga; a peça pode não aguentar mais que isso", c.tempo * 100.)));
    }
    let mut r = Resultado { elementos: e.elementos.len(), nos: e.nos.len(), erro_volume: e.erro_volume, lado_max: e.lado_max, lado_min: e.lado_min, carga_total: e.carga_total(), ..Default::default() };
    let presos: HashSet<u32> = e.presos.iter().copied().collect();
    let pos_presos: Vec<V3> = e.presos.iter().map(|n| e.nos[*n as usize - 1]).collect();
    let mut vm = vec![0.; e.nos.len()];
    for (i, p) in e.nos.iter().enumerate() {
        let n = i as u32 + 1;
        let (Some(u), Some(s)) = (c.desloc.get(&n), c.tensao.get(&n)) else {
            return Err(ErroExterno::Resultado(format!("falta o nó {n}")));
        };
        vm[i] = von_mises(*s);
        let d = norma(*u);
        if d > r.desloc_max {
            (r.desloc_max, r.onde_desloc) = (d, *p);
        }
        if vm[i] > r.vm_max {
            (r.vm_max, r.onde_vm, r.pico_na_fixacao) = (vm[i], *p, presos.contains(&n));
        }
        if vm[i] > r.vm_longe && pos_presos.iter().all(|q| norma(sub(*p, *q)) > 1.5 * e.lado_max) {
            r.vm_longe = vm[i];
        }
    }
    // o arquivo traz a força externa nos nós presos: a reação mais a carga posta neles
    let nos_presos = e.cargas.iter().filter(|x| presos.contains(&x.0)).fold([0.; 3], |s, (_, f)| [0, 1, 2].map(|k| s[k] + f[k]));
    r.reacao_total = sub(forca, nos_presos);
    let soma: f64 = e.cargas.iter().map(|x| norma(x.1)).sum();
    r.desequilibrio = norma([0, 1, 2].map(|k| r.reacao_total[k] + r.carga_total[k])) / soma.max(1e-300);
    for q in &e.quadros {
        let base = r.pos.len() as u32;
        for n in q.nos {
            let i = n as usize - 1;
            r.pos.push(e.nos[i].map(|v| v as f32));
            r.nrm.push(q.normal.map(|v| v as f32));
            r.desloc.push(c.desloc[&n].map(|v| v as f32));
            r.vm.push(vm[i] as f32);
        }
        for t in [[0, 4, 7], [4, 1, 5], [5, 2, 6], [6, 3, 7], [4, 5, 6], [4, 6, 7]] {
            r.tri.push(t.map(|v| base + v));
        }
    }
    Ok(r)
}

// ------------------------------------------------------------------ programa

/// Acha o programa: o caminho escolhido (arquivo ou pasta), a variável [`VARIAVEL`] e o PATH. Caminho
/// escolhido que não serve não é trocado por outro em silêncio.
pub fn achar(escolhido: &str) -> Option<PathBuf> {
    let em = |p: &Path| -> Option<PathBuf> {
        if p.is_file() {
            return Some(p.to_path_buf());
        }
        let nomes: &[&str] = if cfg!(windows) { &["ccx.exe", "ccx_static.exe", "ccx_dynamic.exe", "ccx_MT.exe"] } else { &["ccx"] };
        nomes.iter().map(|n| p.join(n)).find(|p| p.is_file())
    };
    if !escolhido.trim().is_empty() {
        return em(Path::new(escolhido.trim()));
    }
    if let Some(v) = std::env::var_os(VARIAVEL).filter(|v| !v.is_empty()) {
        return em(Path::new(&v));
    }
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|p| p.is_dir()).find_map(|p| em(&p))
}

/// Grava o `.inp` na pasta e devolve o caminho.
pub fn gravar(e: &Entrada, pasta: &Path) -> Result<PathBuf, ErroExterno> {
    let p = pasta.join(format!("{NOME}.inp"));
    std::fs::create_dir_all(pasta).and_then(|()| std::fs::write(&p, &e.texto)).map_err(|x| ErroExterno::Arquivo(format!("{}: {x}", p.display())))?;
    Ok(p)
}

/// Roda o programa na pasta e lê a resposta. Cancelar encerra o processo.
pub fn rodar(programa: &Path, pasta: &Path, e: &Entrada, ctl: &Controle) -> Result<Resultado, ErroExterno> {
    let inicio = Instant::now();
    let arq = |x: &Path, m: std::io::Error| ErroExterno::Arquivo(format!("{}: {m}", x.display()));
    gravar(e, pasta)?;
    let (frd, dat, log) = (pasta.join(format!("{NOME}.frd")), pasta.join(format!("{NOME}.dat")), pasta.join(format!("{NOME}.log")));
    // resposta velha na pasta não pode passar por nova
    for p in [&frd, &dat] {
        if p.exists() {
            std::fs::remove_file(p).map_err(|x| arq(p, x))?;
        }
    }
    let diario = std::fs::File::create(&log).map_err(|x| arq(&log, x))?;
    let erros = diario.try_clone().map_err(|x| arq(&log, x))?;
    let mut c = Command::new(programa);
    c.arg(NOME).current_dir(pasta).env("OMP_NUM_THREADS", crate::sistema::fios().to_string()).stdin(Stdio::null()).stdout(diario).stderr(erros);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sem janela de console
    }
    let mut filho = c.spawn().map_err(|x| arq(programa, x))?;
    ctl.progresso(0.3);
    let estado = loop {
        if ctl.cancelado() {
            let _ = filho.kill();
            let _ = filho.wait();
            return Err(ErroSim::Cancelado.into());
        }
        match filho.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(x) => {
                let _ = filho.kill();
                let _ = filho.wait();
                return Err(arq(programa, x));
            }
        }
    };
    let ler = |p: &Path| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned());
    let saida = ler(&log).unwrap_or_default();
    if !estado.success() || saida.contains("*ERROR") {
        return Err(ErroExterno::Falhou(motivo(&saida, estado.code())));
    }
    ctl.progresso(0.9);
    let campos = ler_frd(&ler(&frd).map_err(|x| arq(&frd, x))?).map_err(ErroExterno::Resultado)?;
    let forca = ler_forca(&ler(&dat).map_err(|x| arq(&dat, x))?).ok_or_else(|| ErroExterno::Resultado("falta a soma das reações".into()))?;
    let mut r = resultado(e, &campos, forca)?;
    r.segundos = inicio.elapsed().as_secs_f64();
    ctl.progresso(1.);
    Ok(r)
}

/// O primeiro erro do diário ou, sem ele, as últimas linhas.
fn motivo(saida: &str, codigo: Option<i32>) -> String {
    let l: Vec<&str> = saida.lines().map(str::trim).filter(|x| !x.is_empty()).collect();
    let i = l.iter().position(|x| x.contains("*ERROR")).unwrap_or(l.len().saturating_sub(3));
    let t = l[i..].iter().take(3).copied().collect::<Vec<_>>().join(" ");
    if t.is_empty() { format!("código {}", codigo.unwrap_or(-1)) } else { t }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A ordem do arquivo dá volume positivo: base anti-horária vista de cima, topo sobre ela, e cada nó
    /// de meio entre os dois cantos do lado dele.
    #[test]
    fn ordem_dos_nos_do_bloco() {
        let p = ORDEM.map(|i| NOS[i].map(|v| v as i32));
        assert_eq!(p[..4], [[0, 0, 0], [2, 0, 0], [2, 2, 0], [0, 2, 0]]);
        assert_eq!(p[4..8], [[0, 0, 2], [2, 0, 2], [2, 2, 2], [0, 2, 2]]);
        let lados = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
        for (k, (a, b)) in lados.into_iter().enumerate() {
            assert_eq!(p[8 + k], [0, 1, 2].map(|e| (p[a][e] + p[b][e]) / 2), "nó {}", 9 + k);
        }
    }
}
