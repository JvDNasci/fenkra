// SPDX-License-Identifier: LGPL-2.1-or-later
//! O projeto para o cliente num HTML só (B604).
//!
//! [`preparar`] tira do pacote o que o cliente não deve receber (avisos, análise de interferências, nomes
//! de arquivo, anotações e propriedades próprias) e, na versão simplificada, fica só com a **casca
//! externa**: os triângulos que se veem de fora, juntos por cor, sem árvore, parâmetros, anotações,
//! lista nem pontos exatos. [`pagina`] monta o arquivo com a capa.

use crate::{base, glb, meshopt, Pacote};
use fenkra_malha::{Bvh, Malha};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// O que a capa mostra. Vem da configuração de quem envia: nada é preenchido sozinho.
#[derive(Clone, Debug, Default)]
pub struct Capa {
    pub remetente: String,
    pub titulo: String,
    pub mensagem: String,
    /// nome de um fundo da página ou `#rrggbb,#rrggbb`
    pub fundo: String,
    /// bytes da imagem (PNG, JPG, SVG ou WebP)
    pub logotipo: Option<Vec<u8>>,
}

/// Maior logotipo aceito: a página é para abrir no celular.
const LOGOTIPO_MAXIMO: usize = 512 * 1024;

/// O logotipo como `data:`, reconhecido pelo conteúdo e não pela extensão.
fn logotipo(b: &[u8]) -> Result<String, String> {
    if b.len() > LOGOTIPO_MAXIMO {
        return Err(format!("o logotipo tem {} KB; use uma imagem de até {} KB", b.len() / 1024, LOGOTIPO_MAXIMO / 1024));
    }
    let inicio = String::from_utf8_lossy(&b[..b.len().min(512)]).trim_start_matches('\u{feff}').trim_start().to_lowercase();
    let tipo = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpeg"
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "webp"
    } else if inicio.starts_with("<svg") || (inicio.starts_with("<?xml") && inicio.contains("<svg")) {
        "svg+xml"
    } else {
        return Err("o logotipo precisa ser uma imagem PNG, JPG, SVG ou WebP".into());
    };
    Ok(format!("data:image/{tipo};base64,{}", crate::pagina::base64(b)))
}

/// Troca cada chave `arquivo` (caminho da peça) por um código, igual em todos os lugares, para a lista
/// continuar casando com as peças.
fn anonimizar(v: &mut Value, codigos: &mut HashMap<String, String>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match x.as_str() {
                    Some(s) if k == "arquivo" => {
                        let n = codigos.len();
                        *x = json!(codigos.entry(s.to_string()).or_insert_with(|| format!("a{n}")).clone());
                    }
                    _ => anonimizar(x, codigos),
                }
            }
        }
        Value::Array(l) => l.iter_mut().for_each(|x| anonimizar(x, codigos)),
        _ => {}
    }
}

/// O pacote como o cliente o recebe.
pub fn preparar(p: &Pacote, capa: &Capa, simplificado: bool) -> Result<Pacote, String> {
    if simplificado {
        return casca(p, &capa.titulo);
    }
    let mut r = p.clone();
    let mut codigos = HashMap::new();
    if let Some(m) = r.manifesto.as_object_mut() {
        m.remove("analise");
        m.insert("avisos".into(), json!([]));
        // o cliente não vê anotações nem propriedades próprias (onde costumam estar custo, fornecedor e nomes
        // de pessoas): então elas também não vão escondidas no arquivo
        m.insert("pmi".into(), json!([]));
        m.insert("capturas".into(), json!([]));
        if let Some(a) = m.get_mut("atributos").and_then(Value::as_object_mut) {
            a.remove("personalizados");
        }
        for e in m.get_mut("arvore").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(a) = e.get_mut("atributos").and_then(Value::as_object_mut) {
                a.remove("personalizados");
            }
        }
        for k in ["arvore", "lista", "baloes", "passos", "instrucoes"] {
            if let Some(v) = m.get_mut(k) {
                anonimizar(v, &mut codigos);
            }
        }
    }
    Ok(r)
}

/// Junta as folhas de um pacote de desenho ao pacote 3D, para o cliente ver os dois no mesmo arquivo.
pub fn anexar_desenho(p: &mut Pacote, desenho: &Pacote) -> Result<(), String> {
    let folhas = desenho.manifesto["folhas"].as_array().filter(|f| !f.is_empty()).ok_or("o arquivo de desenho não tem folhas")?;
    for f in folhas {
        let origem = f["arquivo"].as_str().ok_or("folha sem arquivo")?;
        let dados = desenho.arquivos.iter().find(|a| a.0 == origem).ok_or("folha ausente")?.1.clone();
        let lista = p.manifesto["folhas"].as_array_mut().ok_or("manifesto sem folhas")?;
        let nome = format!("folhas/f{}.json", lista.len());
        let mut nova = f.clone();
        nova["arquivo"] = json!(nome);
        lista.push(nova);
        p.arquivos.push((nome, dados));
    }
    Ok(())
}

/// A página para o cliente, com o pacote já preparado dentro.
pub fn pagina(preparado: &Pacote, capa: &Capa, simplificado: bool) -> Result<String, String> {
    let logo = match &capa.logotipo {
        Some(b) => logotipo(b)?,
        None => String::new(),
    };
    let meta = json!({"cliente": {
        "remetente": capa.remetente, "titulo": capa.titulo, "mensagem": capa.mensagem,
        "fundo": capa.fundo, "logo": logo, "simplificado": simplificado,
    }});
    Ok(crate::pagina::pagina_do_cliente(&preparado.bytes()?, &meta.to_string()))
}

/* ---------------- casca externa ---------------- */

type V3 = [f64; 3];

fn menos(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn escalar(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unitario(a: V3) -> Option<V3> {
    let l = escalar(a, a).sqrt();
    (l > 1e-12).then(|| a.map(|x| x / l))
}
fn normal(t: &[V3; 3]) -> Option<V3> {
    let (a, b) = (menos(t[1], t[0]), menos(t[2], t[0]));
    unitario([a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]])
}

/// Produto de matrizes 4x4 por colunas, como no glTF.
fn vezes(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut r = [0.; 16];
    for c in 0..4 {
        for l in 0..4 {
            r[c * 4 + l] = (0..4).map(|k| a[k * 4 + l] * b[c * 4 + k]).sum();
        }
    }
    r
}

pub(crate) struct Triangulo {
    pub(crate) p: [V3; 3],
    pub(crate) n: [V3; 3],
    pub(crate) cor: [u8; 3],
}

/// Lê os triângulos da cena, já no mundo. Nós ocultos ficam de fora.
pub(crate) fn triangulos(p: &Pacote) -> Result<Vec<Triangulo>, String> {
    let m = &p.manifesto;
    let cena = m["cena"].as_str().ok_or("esta saída precisa de um modelo 3D; desenho não tem casca")?;
    let cru = meshopt::descompactar(&p.arquivos.iter().find(|a| a.0 == cena).ok_or("cena ausente")?.1)?;
    let (j, _) = glb::ler_json(&cru)?;
    let tj = u32::from_le_bytes([cru[12], cru[13], cru[14], cru[15]]) as usize;
    let bin = cru.get(28 + tj..).ok_or("cena sem binário")?;
    let arvore: HashMap<&str, &Value> = m["arvore"].as_array().into_iter().flatten().filter_map(|e| Some((e["id"].as_str()?, e))).collect();

    // bytes de um acessor, elemento a elemento
    let elemento = |a: usize, tam: usize| -> Result<Vec<&[u8]>, String> {
        let a = &j["accessors"][a];
        let v = &j["bufferViews"][a["bufferView"].as_u64().ok_or("acessor sem vista")? as usize];
        let ini = (v["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0)) as usize;
        let passo = v["byteStride"].as_u64().map_or(tam, |x| x as usize);
        (0..a["count"].as_u64().unwrap_or(0) as usize).map(|i| bin.get(ini + i * passo..ini + i * passo + tam).ok_or_else(|| "acessor passa do fim".to_string())).collect()
    };
    let real = |b: &[u8], k: usize| f64::from(f32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]]));

    let mut saida = vec![];
    let identidade: [f64; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let nos = j["nodes"].as_array().ok_or("cena sem nós")?;
    // a raiz só converte unidade e eixo para leitores genéricos: aqui fica em milímetros, Z para cima
    let raiz = nos.iter().find(|n| n["extras"]["fkv_raiz"] == true).ok_or("cena sem raiz")?;
    let mut pilha: Vec<(usize, [f64; 16])> = raiz["children"].as_array().into_iter().flatten().filter_map(|c| Some((c.as_u64()? as usize, identidade))).collect();
    let mut vistos = HashSet::new();
    while let Some((i, pai)) = pilha.pop() {
        let Some(no) = nos.get(i) else { continue };
        if !vistos.insert(i) {
            return Err("a cena tem um ciclo".into());
        }
        let entrada = no["extras"]["fkv"].as_str().and_then(|id| arvore.get(id));
        if entrada.is_some_and(|e| e["visivel"] == false) {
            continue;
        }
        let mundo = match no["matrix"].as_array() {
            Some(a) => vezes(&pai, &std::array::from_fn(|k| a.get(k).and_then(Value::as_f64).unwrap_or(0.))),
            None => pai,
        };
        pilha.extend(no["children"].as_array().into_iter().flatten().filter_map(|c| Some((c.as_u64()? as usize, mundo))));
        let Some(malha) = no["mesh"].as_u64() else { continue };
        let cor = entrada.and_then(|e| e["cor"].as_array()).map_or([178, 180, 226], |c| std::array::from_fn(|k| c.get(k).and_then(Value::as_u64).unwrap_or(0).min(255) as u8));
        let prim = &j["meshes"][malha as usize]["primitives"][0];
        let posicao = |b: &[u8], w: f64| -> V3 {
            let v = [real(b, 0), real(b, 1), real(b, 2)];
            std::array::from_fn(|l| mundo[l] * v[0] + mundo[4 + l] * v[1] + mundo[8 + l] * v[2] + mundo[12 + l] * w)
        };
        let pos: Vec<V3> = elemento(prim["attributes"]["POSITION"].as_u64().ok_or("malha sem posições")? as usize, 12)?.iter().map(|b| posicao(b, 1.)).collect();
        let nrm: Vec<V3> = match prim["attributes"]["NORMAL"].as_u64() {
            Some(a) => elemento(a as usize, 3)?
                .iter()
                .map(|b| {
                    let v = [0, 1, 2].map(|k| f64::from(b[k] as i8) / 127.);
                    std::array::from_fn(|l| mundo[l] * v[0] + mundo[4 + l] * v[1] + mundo[8 + l] * v[2])
                })
                .collect(),
            None => vec![],
        };
        let ia = prim["indices"].as_u64().ok_or("malha sem índices")? as usize;
        let largo = j["accessors"][ia]["componentType"] == 5125;
        let idx: Vec<usize> = elemento(ia, if largo { 4 } else { 2 })?.iter().map(|b| if largo { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize } else { usize::from(u16::from_le_bytes([b[0], b[1]])) }).collect();
        for t in idx.chunks_exact(3) {
            if t.iter().any(|&i| i >= pos.len()) {
                return Err("índice fora da malha".into());
            }
            let p = [pos[t[0]], pos[t[1]], pos[t[2]]];
            let Some(face) = normal(&p) else { continue };
            let n = std::array::from_fn(|k| nrm.get(t[k]).copied().and_then(unitario).unwrap_or(face));
            saida.push(Triangulo { p, n, cor });
        }
    }
    Ok(saida)
}

/// Quais triângulos se veem de fora: de algum ponto dele sai um raio, para o lado da frente, que não
/// bate em mais nada.
fn visiveis(t: &[Triangulo]) -> Vec<bool> {
    let malha = Malha {
        pos: t.iter().flat_map(|x| x.p).collect(),
        tris: (0..t.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
        ..Default::default()
    };
    let bvh = Bvh::nova(&malha);
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &malha.pos {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let folga = (escalar(menos(hi, lo), menos(hi, lo)).sqrt() * 1e-6).max(1e-4);
    // as 26 direções de um cubo, inclinadas de leve para não correr em cima de faces alinhadas
    let direcoes: Vec<V3> = (-1..=1)
        .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z))))
        .filter(|d| *d != (0, 0, 0))
        .filter_map(|(x, y, z)| unitario([f64::from(x) + 0.0137, f64::from(y) + 0.0071, f64::from(z) + 0.0093]))
        .collect();
    let um = |x: &Triangulo| -> bool {
        let Some(n) = normal(&x.p) else { return false };
        const PESOS: [[f64; 3]; 4] = [[1. / 3., 1. / 3., 1. / 3.], [0.9, 0.05, 0.05], [0.05, 0.9, 0.05], [0.05, 0.05, 0.9]];
        PESOS.iter().any(|w| {
            let o: V3 = std::array::from_fn(|k| w[0] * x.p[0][k] + w[1] * x.p[1][k] + w[2] * x.p[2][k] + n[k] * folga);
            !bvh.raio_toca(o, n) || direcoes.iter().any(|d| escalar(*d, n) > 0.05 && !bvh.raio_toca(o, *d))
        })
    };
    let fios = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    let mut r = vec![false; t.len()];
    std::thread::scope(|s| {
        for (parte, saida) in t.chunks(t.len().div_ceil(fios).max(1)).zip(r.chunks_mut(t.len().div_ceil(fios).max(1))) {
            let um = &um;
            s.spawn(move || parte.iter().zip(saida).for_each(|(x, v)| *v = um(x)));
        }
    });
    r
}

/// O pacote só com a casca externa: um corpo por cor, sem nada do projeto além da forma.
fn casca(p: &Pacote, titulo: &str) -> Result<Pacote, String> {
    let tris = triangulos(p)?;
    let ve = visiveis(&tris);
    // por cor, em ordem fixa: o mesmo documento dá o mesmo arquivo
    let mut cores: Vec<[u8; 3]> = tris.iter().zip(&ve).filter(|x| *x.1).map(|x| x.0.cor).collect();
    cores.sort_unstable();
    cores.dedup();
    if cores.is_empty() {
        return Err("o modelo não tem nenhuma face visível de fora".into());
    }
    let mut g = glb::Construtor::default();
    let (mut arvore, mut malhas, mut nos) = (vec![], vec![], vec![]);
    let (mut lo, mut hi, mut total) = ([f64::MAX; 3], [f64::MIN; 3], 0usize);
    for (i, cor) in cores.iter().enumerate() {
        let (mut pos, mut nrm, mut idx) = (Vec::<f32>::new(), Vec::<f32>::new(), Vec::<u32>::new());
        let mut juntos: HashMap<([u32; 3], [i8; 3]), u32> = HashMap::new();
        for (t, _) in tris.iter().zip(&ve).filter(|x| *x.1 && x.0.cor == *cor) {
            for k in 0..3 {
                let q = t.p[k].map(|v| v as f32);
                let chave = (q.map(f32::to_bits), t.n[k].map(|v| (v * 127.).round() as i8));
                let id = *juntos.entry(chave).or_insert_with(|| {
                    pos.extend_from_slice(&q);
                    nrm.extend(t.n[k].map(|v| v as f32));
                    for e in 0..3 {
                        lo[e] = lo[e].min(t.p[k][e]);
                        hi[e] = hi[e].max(t.p[k][e]);
                    }
                    (pos.len() / 3 - 1) as u32
                });
                idx.push(id);
            }
        }
        let (mid, nid) = (format!("m{i}"), format!("n{}", i + 1));
        let m = g.malha("", &pos, &nrm, &idx, *cor, json!({"fkv": mid}));
        let no = g.no("", &nid, None, &[m]);
        nos.push(no);
        total += idx.len() / 3;
        malhas.push(json!({"id": mid, "nome": "", "triangulos": idx.len() / 3, "vertices": pos.len() / 3}));
        arvore.push(json!({"id": nid, "pai": null, "nome": "", "tipo": "corpo", "no": no, "malha": mid, "cor": cor, "visivel": true}));
    }
    let mut m = base("peca", titulo);
    m["cena"] = json!("cena.glb");
    let dimensoes = [0, 1, 2].map(|k| ((hi[k] - lo[k]) * 10.).round() / 10.);
    m["atributos"] = json!({"dimensoes_mm": dimensoes});
    m["arvore"] = json!(arvore);
    m["malhas"] = json!(malhas);
    m["estatisticas"] = json!({"triangulos": total});
    m["simplificado"] = json!(true);
    Ok(Pacote { manifesto: m, arquivos: vec![("cena.glb".into(), g.finalizar(&nos, "", false))] })
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Cubo de aresta `l` centrado em `c`, faces para fora (ou para dentro, numa cavidade).
    fn cubo(c: V3, l: f64) -> (Vec<f32>, Vec<u32>) {
        let h = l / 2.;
        let v: Vec<V3> = (0..8).map(|i| [c[0] + if i & 1 > 0 { h } else { -h }, c[1] + if i & 2 > 0 { h } else { -h }, c[2] + if i & 4 > 0 { h } else { -h }]).collect();
        let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let idx = faces.iter().flat_map(|f| [f[0], f[1], f[2], f[0], f[2], f[3]]).collect();
        (v.iter().flatten().map(|x| *x as f32).collect(), idx)
    }

    /// Montagem de mentira, sem kernel: uma caixa de 100 mm com uma peça de 10 mm fechada dentro e
    /// um cubo de 10 mm fora, deslocado pela matriz do nó.
    fn exemplo() -> Pacote {
        let mut g = glb::Construtor::default();
        let mut arvore = vec![];
        let mut topo = vec![];
        for (i, (nome, lado, desloca, cor)) in [("CARCACA-SECRETA", 100., 0., [10, 20, 30]), ("ENGRENAGEM-SECRETA", 10., 0., [200, 0, 0]), ("PINO-SECRETO", 10., 200., [0, 200, 0])].into_iter().enumerate() {
            let (pos, idx) = cubo([0.; 3], lado);
            let m = g.malha(nome, &pos, &[], &idx, cor, json!({"fkv": format!("m{i}")}));
            let id = format!("n{}", i + 1);
            let mut mat = fenkra_malha::IDENTIDADE;
            mat[3] = desloca;
            let no = g.no(nome, &id, Some(mat), &[m]);
            topo.push(no);
            arvore.push(json!({"id": id, "pai": null, "nome": nome, "tipo": "peca", "no": no, "malha": format!("m{i}"), "cor": cor, "visivel": true,
                "arquivo": format!("C:/pasta-secreta/{nome}.fkp"), "atributos": {"pn": "PN-SECRETO"}}));
        }
        let mut m = base("montagem", "PROJETO-SECRETO");
        m["cena"] = json!("cena.glb");
        m["arvore"] = json!(arvore);
        m["malhas"] = json!([{"id": "m0"}, {"id": "m1"}, {"id": "m2"}]);
        m["lista"] = json!([{"item": 1, "quantidade": 1, "nome": "CARCACA-SECRETA", "arquivo": "C:/pasta-secreta/CARCACA-SECRETA.fkp"}]);
        m["avisos"] = json!(["'X' ficou de fora: C:/pasta-secreta/x.fkp"]);
        m["analise"] = json!({"calculada": true});
        Pacote { manifesto: m, arquivos: vec![("cena.glb".into(), g.finalizar(&topo, "PROJETO-SECRETO", false))] }
    }

    /// B184: a pasta da realidade aumentada tem o tamanho real e nada que identifique peça, pasta ou pessoa.
    #[test]
    fn realidade_aumentada_em_tamanho_real_e_sem_nomes() {
        let p = exemplo();
        let pedido = crate::ra::Pedido { titulo: String::new(), endereco: "https://exemplo.org/ra/".into() };
        // caixa de 100 mm no centro e pino de 10 mm em x = 200: de -50 a 205 = 255 mm
        for (pacote, cores) in [(p.clone(), 3), (preparar(&p, &Capa::default(), true).unwrap(), 2)] {
            let s = crate::ra::gerar(&pacote, &pedido).unwrap();
            for (a, b) in s.medida.iter().zip([0.255, 0.1, 0.1]) {
                assert!((a - b).abs() < 1e-3, "{:?}", s.medida);
            }
            assert!(s.avisos.is_empty() && s.qr.is_some());
            assert_eq!(s.arquivos.iter().map(|a| a.0).collect::<Vec<_>>(), ["index.html", "modelo.glb", "modelo.usdz"]);
            let texto: String = s.arquivos.iter().map(|a| String::from_utf8_lossy(&a.1)).collect();
            for proibido in ["SECRET", "pasta-secreta", "C:/", "file:", ".fkp"] {
                assert!(!texto.contains(proibido), "vazou {proibido}");
            }
            assert!(!String::from_utf8_lossy(&s.arquivos[0].1).contains('@'), "a página não tem e-mail");
            let (j, _) = glb::ler_json(&s.arquivos[1].1).unwrap();
            assert_eq!(j["materials"].as_array().unwrap().len(), cores, "a engrenagem de dentro some na casca");
            // o USDZ é um ZIP sem compressão com os dados em múltiplo de 64 bytes
            let u = &s.arquivos[2].1;
            let onde = u.windows(9).position(|w| w == b"#usda 1.0").unwrap();
            assert_eq!(onde % 64, 0);
        }
        // sem endereço, avisa e não inventa código
        let s = crate::ra::gerar(&p, &Default::default()).unwrap();
        assert!(s.qr.is_none() && s.avisos == [crate::ra::Aviso::SemEndereco]);
        assert!(crate::ra::gerar(&p, &crate::ra::Pedido { endereco: "http://exemplo.org".into(), ..Default::default() }).is_err());
    }

    fn tudo(p: &Pacote) -> String {
        let mut s = p.manifesto.to_string();
        for (_, b) in &p.arquivos {
            s.push_str(&String::from_utf8_lossy(b));
        }
        s
    }

    #[test]
    fn casca_tira_o_miolo_a_arvore_os_nomes_e_os_caminhos() {
        let cheio = exemplo();
        cheio.validar().unwrap();
        let leve = preparar(&cheio, &Capa { titulo: "Para aprovar".into(), ..Default::default() }, true).unwrap();
        leve.validar().unwrap();
        // 12 triângulos por cubo: a engrenagem fechada dentro da carcaça não aparece de fora
        assert_eq!(leve.manifesto["estatisticas"]["triangulos"], 24);
        assert_eq!(leve.manifesto["arvore"].as_array().unwrap().len(), 2, "um corpo por cor visível");
        // caixa: de -50 (carcaça) a 205 (pino deslocado 200) em X, 100 em Y e Z
        assert_eq!(leve.manifesto["atributos"]["dimensoes_mm"], json!([255., 100., 100.]));
        let t = tudo(&leve);
        for segredo in ["SECRET", "secreta", "C:/", ".fkp", "\"pn\"", "lista\":[{"] {
            assert!(!t.contains(segredo), "a versão simplificada vazou '{segredo}'");
        }
        assert!(leve.bytes().unwrap().len() < cheio.bytes().unwrap().len());
    }

    #[test]
    fn versao_completa_perde_so_avisos_analise_e_caminhos() {
        let r = preparar(&exemplo(), &Capa::default(), false).unwrap();
        r.validar().unwrap();
        let m = &r.manifesto;
        assert!(m.get("analise").is_none());
        assert_eq!(m["avisos"], json!([]));
        assert!(!m.to_string().contains("C:/"));
        // o código do arquivo é o mesmo na árvore e na lista: a lista continua achando a peça
        assert_eq!(m["lista"][0]["arquivo"], m["arvore"][0]["arquivo"]);
        assert_ne!(m["arvore"][1]["arquivo"], m["arvore"][0]["arquivo"]);
        assert_eq!(m["arvore"][0]["nome"], "CARCACA-SECRETA");
    }

    #[test]
    fn cliente_nao_recebe_nome_de_usuario_caminho_nem_email() {
        let mut p = exemplo();
        let m = &mut p.manifesto;
        m["atributos"] = json!({"nome": "Caixa", "personalizados": {"Autor": "fulano@exemplo.org"}});
        m["arvore"][0]["atributos"]["personalizados"] = json!({"Projetista": "Fulano", "E-mail": "fulano@exemplo.org"});
        m["pmi"] = json!([{"id": "p1", "texto": "conferido por fulano@exemplo.org"}]);
        m["instrucoes"] = json!({"titulo": "Caixa", "passos": [{"nome": "Apoie", "texto": "Na mesa.", "novas": ["n1"], "antes": [], "ocultas": ["n2"], "deslocamentos": [],
            "lista": [{"item": 1, "quantidade": 1, "nome": "Carcaça", "arquivo": "C:/pasta-secreta/CARCACA-SECRETA.fkp"}], "baloes": [{"item": 1, "id": "n1", "arquivo": "C:/pasta-secreta/CARCACA-SECRETA.fkp", "ponto": [0., 0., 0.]}]}]});
        p.validar().unwrap();
        let r = preparar(&p, &Capa::default(), false).unwrap();
        r.validar().unwrap();
        let t = r.manifesto.to_string();
        for segredo in ["ulano", "@", "C:/", "pasta-secreta", "Projetista"] {
            assert!(!t.contains(segredo), "a página do cliente vazou '{segredo}'");
        }
        assert_eq!(r.manifesto["instrucoes"]["passos"][0]["texto"], "Na mesa.");
        assert_eq!(r.manifesto["instrucoes"]["passos"][0]["lista"][0]["arquivo"], r.manifesto["lista"][0]["arquivo"]);
        // instrução que cita peça inexistente é recusada pelo leitor
        p.manifesto["instrucoes"]["passos"][0]["ocultas"] = json!(["n99"]);
        assert!(p.validar().unwrap_err().contains("n99"));
    }

    #[test]
    fn pagina_do_cliente_nao_pede_rede_e_escapa_o_texto() {
        let capa = Capa { remetente: "</script><img src=x>".into(), logotipo: Some(b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()), ..Default::default() };
        let p = preparar(&exemplo(), &capa, true).unwrap();
        let h = pagina(&p, &capa, true).unwrap();
        assert!(h.contains("connect-src 'none'") && h.contains("window.FKV_CLIENTE") && h.contains("data:font/ttf;base64,"));
        assert!(h.contains("data:image/svg+xml;base64,"));
        assert!(!h.contains("</script><img"), "o texto da capa não pode fechar a marca");
        for marca in ["/*@CLIENTE", "/*@PACOTE", "/*@META", "/*@THREE", "<!--@", "src=\"http", "href=\"http", "@import", "<link"] {
            assert!(!h.contains(marca), "sobrou '{marca}'");
        }
        // o que não é imagem não entra na página
        let ruim = Capa { logotipo: Some(b"senha=123".to_vec()), ..Default::default() };
        assert!(pagina(&p, &ruim, true).is_err());
        // sem capa, a página de engenharia continua sem o modo cliente nem a trava de rede
        let eng = crate::pagina_html(None);
        assert!(!eng.contains("connect-src") && !eng.contains("/*@CLIENTE") && !eng.contains("cl-capa .miolo"));
    }
}
