// SPDX-License-Identifier: LGPL-2.1-or-later
//! Os três exemplos de `exemplos/cli/` rodam pelo programa de verdade, e o que eles gravam é reaberto
//! e medido contra contas feitas à mão.

#[path = "../../fenkra-solidos/tests/common/mod.rs"]
mod common;

use common::kernel_disponivel;
use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CLI: &str = env!("CARGO_BIN_EXE_fenkra-cli");

/// Pasta dos resultados: `FENKRA_EXEMPLOS_SAIDA` guarda os arquivos para olhar depois.
fn pasta(nome: &str) -> PathBuf {
    let base = std::env::var_os("FENKRA_EXEMPLOS_SAIDA").map_or_else(|| std::env::temp_dir().join(format!("fenkra-exemplos-{}", std::process::id())), PathBuf::from);
    let d = base.join(nome);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Roda o exemplo por `servir` e devolve as respostas. Toda linha da saída tem que ser JSON.
fn rodar(nome: &str) -> (PathBuf, Vec<(String, Value)>) {
    let dir = pasta(nome);
    let roteiro = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../exemplos/cli/{nome}.jsonl"))).unwrap();
    let mut filho = Command::new(CLI).arg("--pasta").arg(&dir).arg("servir").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    filho.stdin.take().unwrap().write_all(roteiro.as_bytes()).unwrap();
    let saida = filho.wait_with_output().unwrap();
    assert!(saida.status.success(), "{}", String::from_utf8_lossy(&saida.stderr));
    let texto = String::from_utf8(saida.stdout).expect("saída em UTF-8");
    let comandos: Vec<String> = roteiro.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["comando"].as_str().unwrap().to_string()).collect();
    let respostas: Vec<Value> = texto.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("saída que não é JSON: {l:?} ({e})"))).collect();
    assert_eq!(respostas.len(), comandos.len(), "{texto}");
    let pares: Vec<(String, Value)> = comandos.into_iter().zip(respostas).collect();
    for (c, r) in &pares {
        assert_eq!(r["ok"], true, "{c}: {r}");
        if !r["resultado"]["status"].is_null() {
            assert_eq!(r["resultado"]["status"], "ok", "{c}: {r}");
        }
    }
    (dir, pares)
}

fn resposta<'a>(r: &'a [(String, Value)], comando: &str) -> &'a Value {
    &r.iter().rev().find(|x| x.0 == comando).unwrap_or_else(|| panic!("sem {comando}")).1["resultado"]
}

/// Volume e caixa do STEP gravado, lidos de volta.
fn medir_step(dir: &Path, arquivo: &str) -> (f64, [f64; 3], [f64; 3]) {
    let mut s = Sessao::nova(Pasta::nova(dir).unwrap(), Isolamento::Local);
    let t = s.executar("topologia", &json!({ "arquivo": arquivo, "secoes": ["caixa", "massa"] })).unwrap();
    let v3 = |v: &Value| [0, 1, 2].map(|i| v[i].as_f64().unwrap_or_else(|| panic!("{t}")));
    (t["massa"]["volume"].as_f64().unwrap_or_else(|| panic!("{t}")), v3(&t["caixa"]["min"]), v3(&t["caixa"]["max"]))
}

fn perto(a: f64, b: f64, tol: f64, o_que: &str) {
    assert!((a - b).abs() <= tol, "{o_que}: {a} em vez de {b}");
}

/// O DXF reaberto pelo leitor do projeto.
fn dxf(dir: &Path, arquivo: &str) -> fenkra_dxf::Desenho {
    let bytes = std::fs::read(dir.join(arquivo)).unwrap();
    fenkra_dxf::ler(&bytes).unwrap_or_else(|e| panic!("{arquivo}: {e}"))
}

/// Caixa das polilinhas e linhas de uma camada.
fn caixa_da_camada(d: &fenkra_dxf::Desenho, camada: &str) -> ([f64; 2], [f64; 2]) {
    use fenkra_dxf::Entidade as E;
    let pontos: Vec<[f64; 2]> = d
        .itens
        .iter()
        .filter(|i| i.camada == camada)
        .flat_map(|i| match &i.entidade {
            E::Linha(a, b) => vec![*a, *b],
            E::Polilinha { vertices, .. } => vertices.iter().map(|v| v.p).collect(),
            o => panic!("entidade inesperada no contorno: {o:?}"),
        })
        .collect();
    assert!(!pontos.is_empty(), "camada {camada} vazia");
    pontos.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
}

fn textos_do_svg(dir: &Path, arquivo: &str) -> String {
    let s = std::fs::read_to_string(dir.join(arquivo)).unwrap();
    assert!(s.starts_with("<?xml") || s.starts_with("<svg"), "{arquivo}");
    s
}

/// Todo balão tem linha numa lista; nenhum texto exportado traz o "?" de letra que a fonte não tem.
fn baloes_e_letras(dir: &Path, det: &Value, base: &str) {
    let itens: Vec<&str> = det["tabelas"].as_array().unwrap().iter().filter(|t| ["Lista de corte", "Lista de materiais"].contains(&t["tabela"].as_str().unwrap())).flat_map(|t| t["linhas"].as_array().unwrap()).map(|l| l[0].as_str().unwrap()).collect();
    for b in det["baloes_itens"].as_array().unwrap() {
        assert!(itens.contains(&b.as_str().unwrap()), "balão {b} sem linha na lista {itens:?}");
    }
    let pdf = std::fs::read(dir.join(format!("{base}.pdf"))).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    for l in pdf.lines().filter(|l| l.ends_with("Tj ET")) {
        assert!(!l.contains('?'), "PDF: {l}");
    }
    let svg = textos_do_svg(dir, &format!("{base}.svg"));
    assert!(svg.lines().filter(|l| l.starts_with("<text")).all(|l| !l.contains('?')), "SVG com '?'");
    let sem = |d: &fenkra_dxf::Desenho, o_que: &str| {
        for i in &d.itens {
            if let fenkra_dxf::Entidade::Texto { texto, .. } = &i.entidade {
                assert!(!texto.contains('?'), "{o_que}: {texto}");
            }
        }
    };
    sem(&dxf(dir, &format!("{base}.dxf")), "DXF");
    let dwg = dir.join(format!("{base}-prova.dwg"));
    fenkra_conversor::dwg::de_dxf(&std::fs::read_to_string(dir.join(format!("{base}.dxf"))).unwrap(), &dwg).unwrap();
    let volta = fenkra_conversor::dwg::para_dxf(&dwg).unwrap();
    sem(&fenkra_dxf::ler(&volta).unwrap(), "DWG");
}

fn folha_limpa(det: &Value) {
    assert_eq!(det["conferencia"]["fora_da_folha"], 0, "{det}");
    assert_eq!(det["conferencia"]["sobrepostos"], json!([]), "{det}");
    assert_eq!(det["conferencia"]["baloes_errados"], json!([]), "{det}");
    assert_eq!(det["conferencia"]["sem_balao"], json!([]), "{det}");
    assert_eq!(det["avisos"], json!([]), "{det}");
}

fn cotas(det: &Value) -> Vec<f64> {
    det["cotas"].as_array().unwrap().iter().map(|c| c["valor"].as_f64().unwrap()).collect()
}

fn tem_cota(det: &Value, v: f64) {
    assert!(cotas(det).iter().any(|c| (c - v).abs() < 0.05), "falta a cota {v}: {:?}", cotas(det));
}

#[test]
fn quadro_soldado() {
    if !kernel_disponivel() {
        return;
    }
    let (dir, r) = rodar("quadro_soldado");
    // tubo 40x3 de canto vivo: 40² - 34² = 444 mm²; a meia esquadria mantém o comprimento pelo
    // eixo (500 + 800 + 500); sapatas de 80 x 80 x 8 por fora das pontas
    let volume = 444. * 1800. + 2. * 80. * 80. * 8.;
    let (v, lo, hi) = medir_step(&dir, "quadro.step");
    perto(v, volume, 1., "volume do STEP");
    for (i, (a, b)) in [(-40., 840.), (-40., 40.), (-8., 520.)].into_iter().enumerate() {
        perto(lo[i], a, 1e-3, "caixa mínima");
        perto(hi[i], b, 1e-3, "caixa máxima");
    }
    // sapata: as quatro faces de 40 mm; canto interno: uma linha de 40 mm
    let solda = resposta(&r, "lista_de_solda");
    let comprimentos: Vec<f64> = solda["linhas"].as_array().unwrap().iter().map(|l| l["comprimento"].as_f64().unwrap()).collect();
    for (a, b) in comprimentos.iter().zip([160., 160., 40., 40.]) {
        perto(*a, b, 0.01, "comprimento do cordão");
    }
    perto(solda["comprimento_soldado_total"].as_f64().unwrap(), 400., 0.01, "total soldado");
    // duas colunas iguais de 520 (ponta longa) e a travessa de 840
    let corte = resposta(&r, "lista_de_corte");
    // os dois montantes (um é o outro virado) são uma linha só; a ponta longa é o que se corta
    let mut itens: Vec<(f64, u64)> = corte["linhas"].as_array().unwrap().iter().map(|l| (l["ponta_longa"].as_f64().unwrap(), l["quantidade"].as_u64().unwrap())).collect();
    itens.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(itens, [(520., 2), (840., 1)], "{corte}");

    let det = resposta(&r, "detalhar");
    folha_limpa(det);
    tem_cota(det, 880.);
    tem_cota(det, 528.);
    assert_eq!(det["simbolos_de_solda"], 4, "{det}");
    assert!(det["baloes"].as_u64().unwrap() >= 3, "{det}");
    baloes_e_letras(&dir, det, "quadro");
    let svg = textos_do_svg(&dir, "quadro.svg");
    for t in ["Lista de corte", "Lista de solda", "880", "528"] {
        assert!(svg.contains(t), "{t} não está no SVG");
    }
    assert!(std::fs::read(dir.join("quadro.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(!dxf(&dir, "quadro.dxf").itens.is_empty());
}

#[test]
fn suporte_de_chapa() {
    if !kernel_disponivel() {
        return;
    }
    let (dir, r) = rodar("suporte_chapa");
    // base 100 x 60 x 2 menos quatro furos de 9; cada aba: dobra de 90° (raios 2 e 4) e 40 de perna
    // reta, na largura de 60
    let pi = std::f64::consts::PI;
    let volume = 100. * 60. * 2. - 4. * pi * 4.5 * 4.5 * 2. + 2. * (pi / 4. * (16. - 4.) * 60. + 40. * 2. * 60.);
    let (v, lo, hi) = medir_step(&dir, "suporte.step");
    perto(v, volume, 2., "volume do STEP");
    // a dobra sai da borda: raio interno 2 + espessura 2 para cada lado
    perto(hi[0] - lo[0], 108., 1e-3, "largura dobrada");
    perto(hi[1] - lo[1], 60., 1e-3, "fundo");
    // planificada: 100 + 2 x (compensação + 40), compensação = π/2 (2 + 0,44 x 2) = 4,523893
    let largura = 100. + 2. * (pi / 2. * (2. + 0.44 * 2.) + 40.);
    let d = dxf(&dir, "suporte_corte_laser.dxf");
    let (lo, hi) = caixa_da_camada(&d, fenkra_solidos::planificada::CAMADA_CONTORNO);
    perto(hi[0] - lo[0], largura, 0.01, "largura planificada");
    perto(hi[1] - lo[1], 60., 0.01, "altura planificada");
    let furos: Vec<f64> = d.itens.iter().filter(|i| i.camada == fenkra_solidos::planificada::CAMADA_FUROS).filter_map(|i| if let fenkra_dxf::Entidade::Circulo { raio, .. } = i.entidade { Some(raio) } else { None }).collect();
    assert_eq!(furos.len(), 4, "{:?}", d.itens);
    for r in furos {
        perto(r, 4.5, 1e-3, "raio do furo");
    }
    let det = resposta(&r, "detalhar");
    folha_limpa(det);
    tem_cota(det, 108.);
    tem_cota(det, largura);
    let svg = textos_do_svg(&dir, "suporte.svg");
    assert!(svg.contains("Tabela de dobras") && svg.contains("P/ CIMA"));
    // os furos vêm do esboço, não de um comando de furo: nada de tabela vazia, e sim cotas de posição
    assert!(!svg.contains("Tabela de furos"));
    for v in [29., 79., 15., 45.] {
        tem_cota(det, v);
    }
    baloes_e_letras(&dir, det, "suporte");
}

#[test]
fn montagem_com_parafusos() {
    if !kernel_disponivel() {
        return;
    }
    let (dir, r) = rodar("montagem_parafusos");
    let bom = resposta(&r, "bom").to_string();
    assert!(bom.contains("M8"), "{bom}");
    let montagem = resposta(&r, "montagem");
    assert_eq!(montagem["componentes"].as_array().unwrap().len(), 4, "{montagem}");
    // duas chapas 80 x 60 x 8 com dois furos de 9
    let chapa = (80. * 60. - 2. * std::f64::consts::PI * 4.5 * 4.5) * 8.;
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    s.executar("abrir", &json!({ "arquivo": "inferior.fkp" })).unwrap();
    perto(s.executar("medir", &json!({})).unwrap()["massa"]["volume"].as_f64().unwrap(), chapa, 0.01, "volume da chapa");
    s.executar("abrir", &json!({ "arquivo": "m8x25.fkp" })).unwrap();
    let parafuso = s.executar("medir", &json!({})).unwrap()["massa"]["volume"].as_f64().unwrap();
    let (v, lo, hi) = medir_step(&dir, "uniao.step");
    perto(v, 2. * chapa + 2. * parafuso, 1., "volume da montagem");
    perto(hi[0] - lo[0], 80., 1e-3, "largura");
    perto(hi[1] - lo[1], 60., 1e-3, "fundo");
    let det = resposta(&r, "detalhar");
    folha_limpa(det);
    tem_cota(det, 80.);
    assert!(det["baloes"].as_u64().unwrap() >= 2, "{det}");
    baloes_e_letras(&dir, det, "uniao");
    assert!(textos_do_svg(&dir, "uniao.svg").contains("Lista de materiais"));
}
