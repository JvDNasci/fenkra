// SPDX-License-Identifier: LGPL-2.1-or-later
//! O modelo em tamanho real no celular (B184, ADR 0144). **Experimental.**
//!
//! Grava três arquivos para publicar juntos: `modelo.glb` e `modelo.usdz` (um para cada sistema de
//! celular e tablet) e `index.html`, a página que reconhece o aparelho e mostra um botão só, o da
//! realidade aumentada dele. Nenhuma biblioteca vai junto. Os modelos saem em metros, com Y para cima, apoiados no chão e centrados, sem nome de peça.

use crate::cliente::{triangulos, Triangulo};
use crate::instrucoes::escapar;
use crate::qr::{self, Qr};
use crate::{glb, Pacote};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// Recomendação publicada do visualizador que abre o GLB: até 10 MB, 100 mil triângulos e 10 materiais.
pub const MB_RECOMENDADO: f64 = 10.;
pub const TRIANGULOS_RECOMENDADO: usize = 100_000;
pub const CORES_RECOMENDADO: usize = 10;
/// Acima disto o validador do mesmo visualizador recusa o arquivo.
pub const MB_MAXIMO: f64 = 15.;

/// O que a pessoa escolhe.
#[derive(Clone, Debug, Default)]
pub struct Pedido {
    /// título da página; vazio usa "Modelo em tamanho real". Nunca é preenchido com o nome do projeto
    pub titulo: String,
    /// endereço HTTPS onde a pasta vai ficar; vazio grava sem o código QR e sem o botão de parte dos aparelhos
    pub endereco: String,
}

/// O que vale avisar antes de publicar.
#[derive(Clone, Debug, PartialEq)]
pub enum Aviso {
    /// maior dos dois modelos, em MB
    Tamanho(f64),
    Triangulos(usize),
    Cores(usize),
    SemEndereco,
}

#[derive(Clone, Debug)]
pub struct Saida {
    /// nome e conteúdo, todos na mesma pasta
    pub arquivos: Vec<(&'static str, Vec<u8>)>,
    pub avisos: Vec<Aviso>,
    /// largura, altura e profundidade, em metros
    pub medida: [f64; 3],
    pub qr: Option<Qr>,
}

/// Confere o endereço e devolve a pasta, sempre com a barra no fim. Vazio devolve `None`.
pub fn endereco(texto: &str) -> Result<Option<String>, String> {
    let t = texto.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let sem = t.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &t[8..]).ok_or("o endereço precisa começar com https://")?;
    if !sem.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~/%:".contains(&b)) {
        return Err("use só letras sem acento, números, ponto, hífen e barra no endereço, sem espaço, @, ? nem #".into());
    }
    let (servidor, pasta) = sem.split_once('/').unwrap_or((sem, ""));
    let nome = servidor.split(':').next().unwrap_or("");
    let numerico = nome.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let interno = nome.eq_ignore_ascii_case("localhost") || nome.to_ascii_lowercase().ends_with(".local") || numerico;
    if interno || !nome.contains('.') || nome.starts_with('.') || nome.ends_with('.') {
        return Err("o endereço precisa ser público, com o nome do site, como https://exemplo.org/modelo/".into());
    }
    // quem cola o endereço da página quer dizer a pasta dela
    let pasta = match pasta.rsplit_once('/') {
        Some((antes, fim)) if fim.to_ascii_lowercase().ends_with(".html") => antes,
        None if pasta.to_ascii_lowercase().ends_with(".html") => "",
        _ => pasta.trim_end_matches('/'),
    };
    let fim = format!("https://{servidor}/{pasta}{}", if pasta.is_empty() { "" } else { "/" });
    if fim.len() > qr::MAXIMO {
        return Err(format!("o endereço tem {} letras e o código QR leva até {}; use um endereço mais curto", fim.len(), qr::MAXIMO));
    }
    Ok(Some(fim))
}

/// Um grupo de triângulos da mesma cor, com os vértices repetidos juntos, em metros e Y para cima.
struct Grupo {
    cor: [u8; 3],
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    idx: Vec<u32>,
}

/// De milímetros com Z para cima para metros com Y para cima: gira, não espelha.
fn virar(v: [f64; 3], k: f64) -> [f32; 3] {
    // somar zero tira o "-0" do texto
    [v[0] * k, v[2] * k, -v[1] * k].map(|x| x as f32 + 0.)
}

fn grupos(t: &[Triangulo]) -> Result<(Vec<Grupo>, [f64; 3]), String> {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in t.iter().flat_map(|x| x.p) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if t.is_empty() || !lo.iter().chain(&hi).all(|x| x.is_finite()) {
        return Err("não há peça visível para levar à realidade aumentada".into());
    }
    // apoiado no chão, com o meio da peça na origem
    let base = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2., lo[2]];
    let mut por_cor: BTreeMap<[u8; 3], (Grupo, HashMap<[u32; 6], u32>)> = BTreeMap::new();
    for x in t {
        let (g, vistos) = por_cor.entry(x.cor).or_insert_with(|| (Grupo { cor: x.cor, pos: vec![], nrm: vec![], idx: vec![] }, HashMap::new()));
        for i in 0..3 {
            let p = virar(std::array::from_fn(|k| x.p[i][k] - base[k]), 0.001);
            let n = virar(x.n[i], 1.);
            let chave = [p[0], p[1], p[2], n[0], n[1], n[2]].map(f32::to_bits);
            let novo = g.pos.len() as u32;
            let j = *vistos.entry(chave).or_insert(novo);
            if j == novo {
                g.pos.push(p);
                g.nrm.push(n);
            }
            g.idx.push(j);
        }
    }
    let medida = [(hi[0] - lo[0]) / 1000., (hi[2] - lo[2]) / 1000., (hi[1] - lo[1]) / 1000.];
    Ok((por_cor.into_values().map(|x| x.0).collect(), medida))
}

fn limites(p: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    p.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(a, b), v| (std::array::from_fn(|k| a[k].min(v[k])), std::array::from_fn(|k| b[k].max(v[k]))))
}

fn linear(cor: [u8; 3]) -> [f64; 3] {
    cor.map(|c| (f64::from(c) / 255.).powf(2.2))
}

/// GLB sem nenhuma extensão: o visualizador que o lê só aceita as que lista, e a compactação do nosso
/// pacote não está entre elas.
fn modelo_glb(g: &[Grupo]) -> Vec<u8> {
    let mut bin: Vec<u8> = vec![];
    let (mut vistas, mut acessores, mut materiais, mut partes) = (vec![], vec![], vec![], vec![]);
    let mut vista = |dados: Vec<u8>, alvo: u32| -> usize {
        vistas.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": dados.len(), "target": alvo}));
        // tudo aqui é de 4 em 4 bytes, então o alinhamento já sai certo
        bin.extend(dados);
        vistas.len() - 1
    };
    for x in g {
        let bytes = |v: &[[f32; 3]]| -> Vec<u8> { v.iter().flatten().flat_map(|c| c.to_le_bytes()).collect() };
        let (lo, hi) = limites(&x.pos);
        let vp = vista(bytes(&x.pos), 34962);
        let vn = vista(bytes(&x.nrm), 34962);
        let vi = vista(x.idx.iter().flat_map(|i| i.to_le_bytes()).collect(), 34963);
        let a = acessores.len();
        acessores.push(json!({"bufferView": vp, "componentType": 5126, "count": x.pos.len(), "type": "VEC3", "min": lo, "max": hi}));
        acessores.push(json!({"bufferView": vn, "componentType": 5126, "count": x.nrm.len(), "type": "VEC3"}));
        acessores.push(json!({"bufferView": vi, "componentType": 5125, "count": x.idx.len(), "type": "SCALAR"}));
        let c = linear(x.cor);
        materiais.push(json!({"pbrMetallicRoughness": {"baseColorFactor": [c[0], c[1], c[2], 1.], "metallicFactor": 0.1, "roughnessFactor": 0.55}, "doubleSided": true}));
        partes.push(json!({"attributes": {"POSITION": a, "NORMAL": a + 1}, "indices": a + 2, "material": materiais.len() - 1, "mode": 4}));
    }
    let j: Value = json!({
        "asset": {"version": "2.0", "generator": "Fenkra"},
        "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0, "name": "modelo"}],
        "meshes": [{"primitives": partes}], "materials": materiais, "accessors": acessores, "bufferViews": vistas,
        "buffers": [{"byteLength": bin.len()}]
    });
    glb::montar(&j, bin)
}

/// A mesma peça em USD de texto, uma malha por cor.
fn modelo_usda(g: &[Grupo]) -> String {
    fn trio(s: &mut String, v: &[[f32; 3]]) {
        for (i, p) in v.iter().enumerate() {
            let _ = write!(s, "{}({}, {}, {})", if i > 0 { ", " } else { "" }, p[0], p[1], p[2]);
        }
    }
    let mut s = String::from("#usda 1.0\n(\n    defaultPrim = \"Modelo\"\n    metersPerUnit = 1\n    upAxis = \"Y\"\n)\n\ndef Xform \"Modelo\" (\n    kind = \"component\"\n)\n{\n");
    for (i, x) in g.iter().enumerate() {
        let (lo, hi) = limites(&x.pos);
        let _ = write!(s, "    def Mesh \"parte{i}\" (\n        prepend apiSchemas = [\"MaterialBindingAPI\"]\n    )\n    {{\n        uniform token subdivisionScheme = \"none\"\n        uniform bool doubleSided = 1\n        float3[] extent = [");
        trio(&mut s, &[lo, hi]);
        s.push_str("]\n        int[] faceVertexCounts = [");
        s.push_str(&vec!["3"; x.idx.len() / 3].join(", "));
        s.push_str("]\n        int[] faceVertexIndices = [");
        s.push_str(&x.idx.iter().map(u32::to_string).collect::<Vec<_>>().join(", "));
        s.push_str("]\n        point3f[] points = [");
        trio(&mut s, &x.pos);
        s.push_str("]\n        normal3f[] normals = [");
        trio(&mut s, &x.nrm);
        let _ = write!(s, "] (\n            interpolation = \"vertex\"\n        )\n        rel material:binding = </Modelo/Cores/cor{i}>\n    }}\n");
    }
    s.push_str("    def Scope \"Cores\"\n    {\n");
    for (i, x) in g.iter().enumerate() {
        let c = linear(x.cor);
        let _ = write!(
            s,
            "        def Material \"cor{i}\"\n        {{\n            token outputs:surface.connect = </Modelo/Cores/cor{i}/tinta.outputs:surface>\n            def Shader \"tinta\"\n            {{\n                uniform token info:id = \"UsdPreviewSurface\"\n                color3f inputs:diffuseColor = ({:.5}, {:.5}, {:.5})\n                float inputs:metallic = 0.1\n                float inputs:roughness = 0.55\n                token outputs:surface\n            }}\n        }}\n",
            c[0], c[1], c[2]
        );
    }
    s.push_str("    }\n}\n");
    s
}

/// Escreve um texto dentro de um parâmetro de endereço.
fn codificar(t: &str) -> String {
    t.bytes().fold(String::new(), |mut s, b| {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            s.push(char::from(b));
        } else {
            let _ = write!(s, "%{b:02X}");
        }
        s
    })
}

/// Endereço que o aparelho entrega ao visualizador de RA dele. Sem ele instalado, volta para a página.
/// `resizable=false` mantém o tamanho real.
fn endereco_visualizador(pasta: &str) -> String {
    format!(
        "intent://arvr.google.com/scene-viewer/1.0?file={}&mode=ar_preferred&resizable=false#Intent;scheme=https;package=com.google.android.googlequicksearchbox;action=android.intent.action.VIEW;S.browser_fallback_url={};end;",
        codificar(&format!("{pasta}modelo.glb")),
        codificar(pasta)
    )
}

/// Botão desenhado: num dos sistemas a RA só abre direto quando a única coisa dentro do link é uma imagem.
fn botao(texto: &str) -> String {
    let s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"320\" height=\"64\" viewBox=\"0 0 320 64\"><rect width=\"320\" height=\"64\" rx=\"12\" fill=\"#1f4e79\"/><text x=\"160\" y=\"40\" text-anchor=\"middle\" font-family=\"system-ui,sans-serif\" font-size=\"20\" fill=\"#fff\">{}</text></svg>", escapar(texto));
    format!("<img alt=\"{}\" width=\"320\" height=\"64\" src=\"data:image/svg+xml;base64,{}\">", escapar(texto), crate::base64(s.as_bytes()))
}

/// Mostra o botão do aparelho que abriu a página e esconde a frase dos sem suporte. A ordem importa:
/// quem reconhece `rel="ar"` usa o USDZ; o outro sistema é reconhecido pelo nome no agente.
const DETECTAR: &str = "(function(){var a=document.createElement('a'),id=a.relList&&a.relList.supports&&a.relList.supports('ar')?'ra-usdz':/android/i.test(navigator.userAgent)?'ra-glb':null;if(id){document.getElementById(id).hidden=false;document.getElementById('sem-ra').hidden=true}})()";

fn pagina(titulo: &str, pasta: Option<&str>, medida: [f64; 3], qr: Option<&Qr>) -> String {
    let titulo = escapar(if titulo.trim().is_empty() { "Modelo em tamanho real" } else { titulo.trim() });
    let m = medida.map(|x| format!("{x:.3}").replace('.', ","));
    let ver = botao("Ver no ambiente");
    let glb = match pasta {
        Some(p) => format!("<a href=\"{}\">{ver}</a>", escapar(&endereco_visualizador(p))),
        None => "Neste aparelho o botão precisa do endereço público da página. Exporte de novo informando o endereço.".into(),
    };
    let (codigo, sem_ra) = match (pasta, qr) {
        (Some(p), Some(q)) => (
            format!("<section><h2>Está no computador?</h2><p>Aponte a câmera do celular para o código.</p><div class=\"qr\">{}</div><p class=\"fino\">{}</p></section>", q.svg(), escapar(p)),
            "Este aparelho não mostra realidade aumentada: abra no celular pelo código QR.",
        ),
        _ => (String::new(), "Este aparelho não mostra realidade aumentada: abra no celular ou tablet."),
    };
    format!(
        "<!doctype html>
<html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">
<meta name=\"referrer\" content=\"no-referrer\">
<title>{titulo}</title>
<style>body{{font:17px/1.5 system-ui,sans-serif;max-width:40rem;margin:auto;padding:1rem;background:#f4f5f7;color:#1c2127}}h1{{font-size:1.5rem}}h2{{font-size:1.1rem}}section{{background:#fff;border-radius:12px;padding:1rem;margin:1rem 0}}a img{{max-width:100%;height:auto}}.qr svg{{width:min(100%,16rem);height:auto;display:block}}.fino{{font-size:.85rem;overflow-wrap:anywhere}}.selo{{border:1px solid #1c2127;border-radius:6px;padding:0 .4rem;font-size:.85rem}}</style></head><body>
<h1>{titulo}</h1>
<p><span class=\"selo\">Experimental</span> Veja a peça no lugar, em tamanho real, pela câmera do celular.</p>
<p>Tamanho: {} m de largura, {} m de altura e {} m de profundidade.</p>
<section><p id=\"ra-usdz\" hidden><a rel=\"ar\" href=\"modelo.usdz#allowsContentScaling=0\">{ver}</a></p><p id=\"ra-glb\" hidden>{glb}</p><p id=\"sem-ra\">{sem_ra}</p></section>
{codigo}
<section><h2>Não abriu?</h2><p>Esta página só funciona publicada num endereço público que comece com https://. O aplicativo de realidade aumentada do aparelho busca o modelo nesse endereço, então o arquivo guardado no aparelho não abre.</p><p>A medida na câmera é aproximada: não use para conferir encaixe nem cota.</p></section>
<script>{DETECTAR}</script>
</body></html>
",
        m[0],
        m[1],
        m[2],
    )
}

/// Os três arquivos da realidade aumentada. Erro quando não há peça visível, o endereço não serve ou o
/// modelo passa do máximo.
pub fn gerar(p: &Pacote, pedido: &Pedido) -> Result<Saida, String> {
    let pasta = endereco(&pedido.endereco)?;
    let t = triangulos(p)?;
    let (g, medida) = grupos(&t)?;
    let glb = modelo_glb(&g);
    let usda = modelo_usda(&g);
    let usdz = fenkra_malha::zip::gravar(&[("modelo.usda", usda.as_bytes())], true).map_err(|e| format!("modelo.usdz: {e}"))?;
    let mb = |n: usize| n as f64 / 1e6;
    let maior = mb(glb.len().max(usdz.len()));
    if mb(glb.len()) > MB_MAXIMO {
        return Err(format!("o modelo tem {:.0} MB e o aplicativo de realidade aumentada aceita até {MB_MAXIMO:.0} MB; marque Versão simplificada ou esconda peças", mb(glb.len()).ceil()));
    }
    let mut avisos = vec![];
    if maior > MB_RECOMENDADO {
        avisos.push(Aviso::Tamanho(maior));
    }
    if t.len() > TRIANGULOS_RECOMENDADO {
        avisos.push(Aviso::Triangulos(t.len()));
    }
    if g.len() > CORES_RECOMENDADO {
        avisos.push(Aviso::Cores(g.len()));
    }
    let qr = match &pasta {
        Some(e) => Some(qr::gerar(e)?),
        None => {
            avisos.push(Aviso::SemEndereco);
            None
        }
    };
    let html = pagina(&pedido.titulo, pasta.as_deref(), medida, qr.as_ref());
    Ok(Saida { arquivos: vec![("index.html", html.into_bytes()), ("modelo.glb", glb), ("modelo.usdz", usdz)], avisos, medida, qr })
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um triângulo inclinado de cada cor: x de 0 a 200, y de 0 a 100, z de 50 a 350 mm.
    fn dois() -> Vec<Triangulo> {
        let n = [[0., 0., 1.]; 3];
        vec![
            Triangulo { p: [[0., 0., 50.], [200., 0., 50.], [0., 100., 350.]], n, cor: [255, 0, 0] },
            Triangulo { p: [[0., 0., 50.], [0., 100., 350.], [0., 0., 350.]], n, cor: [0, 0, 255] },
        ]
    }

    #[test]
    fn tamanho_real_em_metros_com_y_para_cima_e_apoiado_no_chao() {
        let (g, medida) = grupos(&dois()).unwrap();
        // 200 × 100 × 300 mm: largura 0,2, altura 0,3, profundidade 0,1 m
        for (a, b) in medida.iter().zip([0.2, 0.3, 0.1]) {
            assert!((a - b).abs() < 1e-9, "{medida:?}");
        }
        assert_eq!(g.len(), 2);
        let todos: Vec<[f32; 3]> = g.iter().flat_map(|x| x.pos.clone()).collect();
        let (lo, hi) = limites(&todos);
        // centro em x = 100 e y = 50 mm; z = 50 vira o chão; y do modelo vira -z
        for (a, b) in lo.iter().chain(&hi).zip([-0.1f32, 0., -0.05, 0.1, 0.3, 0.05]) {
            assert!((a - b).abs() < 1e-6, "{lo:?} {hi:?}");
        }
        // o vermelho é a última cor da ordem; o vértice (0, 0, 50) vira (-0,1, 0, 0,05)
        assert_eq!(g[1].cor, [255, 0, 0]);
        assert!((g[1].pos[0][2] - 0.05).abs() < 1e-6);
        assert_eq!(g[1].nrm[0], [0., 1., 0.], "a normal para cima continua para cima");
    }

    #[test]
    fn glb_sem_extensao_e_com_os_acessores_dentro_do_arquivo() {
        let (g, _) = grupos(&dois()).unwrap();
        let b = modelo_glb(&g);
        let (j, bin) = glb::ler_json(&b).unwrap();
        assert!(j.get("extensionsRequired").is_none() && j.get("extensionsUsed").is_none());
        // por cor: 3 vértices × 24 bytes + 3 índices × 4 bytes = 84; duas cores, 168
        assert_eq!(bin, 168);
        assert_eq!(j["buffers"][0]["byteLength"], 168);
        assert_eq!(j["meshes"][0]["primitives"].as_array().unwrap().len(), 2);
        for v in j["bufferViews"].as_array().unwrap() {
            let (o, n) = (v["byteOffset"].as_u64().unwrap(), v["byteLength"].as_u64().unwrap());
            assert!(o % 4 == 0 && o + n <= 168);
        }
    }

    #[test]
    fn usd_declara_metro_eixo_e_uma_malha_por_cor() {
        let (g, _) = grupos(&dois()).unwrap();
        let s = modelo_usda(&g);
        assert!(s.starts_with("#usda 1.0\n") && s.contains("metersPerUnit = 1\n") && s.contains("upAxis = \"Y\""));
        assert_eq!(s.matches("def Mesh").count(), 2);
        assert_eq!(s.matches("faceVertexCounts = [3]").count(), 2);
        assert_eq!(s.matches('{').count(), s.matches('}').count());
        assert!(!s.contains("NaN") && !s.contains("inf,") && !s.contains("inf)") && !s.contains("-0,"));
    }

    #[test]
    fn vertice_repetido_da_mesma_cor_vira_um_so() {
        let mut t = dois();
        t[1].cor = t[0].cor;
        let (g, _) = grupos(&t).unwrap();
        // dois triângulos com uma aresta em comum: 4 vértices e 6 índices
        assert_eq!((g.len(), g[0].pos.len(), g[0].idx.len()), (1, 4, 6));
        assert!(grupos(&[]).is_err());
    }

    #[test]
    fn endereco_so_publico_e_https() {
        let ok = |t: &str| endereco(t).unwrap().unwrap();
        assert_eq!(ok("https://exemplo.org"), "https://exemplo.org/");
        assert_eq!(ok(" https://exemplo.org/ra/ "), "https://exemplo.org/ra/");
        assert_eq!(ok("https://exemplo.org/a/b"), "https://exemplo.org/a/b/");
        assert_eq!(ok("HTTPS://exemplo.org/a/index.html"), "https://exemplo.org/a/");
        assert_eq!(ok("https://exemplo.org/index.html"), "https://exemplo.org/");
        assert_eq!(endereco("  ").unwrap(), None);
        for ruim in ["http://exemplo.org/", "exemplo.org", "file:///C:/ra/index.html", "https://localhost/ra", "https://192.168.0.10/ra", "https://maquina/ra", "https://pc.local/", "https://a@exemplo.org/", "https://exemplo.org/a b", "https://exemplo.org/\"><script>", "https://exemplo.org/?x=1", "ação://x", "https://"] {
            assert!(endereco(ruim).is_err(), "{ruim}");
        }
        assert!(endereco(&format!("https://exemplo.org/{}", "a".repeat(220))).unwrap_err().contains("mais curto"));
    }

    #[test]
    fn link_do_visualizador_leva_o_modelo_codificado() {
        let e = endereco_visualizador("https://exemplo.org/ra/");
        assert!(e.starts_with("intent://arvr.google.com/scene-viewer/1.0?file=https%3A%2F%2Fexemplo.org%2Fra%2Fmodelo.glb&mode=ar_preferred"));
        assert!(e.contains("resizable=false#Intent;scheme=https;") && e.ends_with("S.browser_fallback_url=https%3A%2F%2Fexemplo.org%2Fra%2F;end;"));
    }

    #[test]
    fn pagina_explica_escapa_e_nao_busca_biblioteca() {
        let q = qr::gerar("https://exemplo.org/ra/").unwrap();
        let h = pagina("Mesa <script>x</script>", Some("https://exemplo.org/ra/"), [0.2, 0.3, 0.1], Some(&q));
        // o único script é o nosso; o título entra escapado
        assert_eq!(h.matches("<script").count(), 1);
        assert!(h.contains(&format!("<script>{DETECTAR}</script>")) && h.contains("&lt;script&gt;"));
        // num dos sistemas, a imagem é o único filho do link
        assert!(h.contains("<a rel=\"ar\" href=\"modelo.usdz#allowsContentScaling=0\"><img ") && h.contains("&amp;mode=ar_preferred"));
        // os dois caminhos nascem escondidos e o mesmo botão serve aos dois
        assert!(h.contains("<p id=\"ra-usdz\" hidden>") && h.contains("<p id=\"ra-glb\" hidden>"));
        assert_eq!(h.matches("alt=\"Ver no ambiente\"").count(), 2);
        assert!(h.contains("abra no celular pelo código QR"));
        assert!(h.contains("Experimental") && h.contains("o arquivo guardado no aparelho não abre") && h.contains("0,200 m de largura, 0,300 m de altura"));
        assert!(h.contains(&q.svg()));
        let s = pagina("", None, [1.; 3], None);
        assert!(s.contains("Modelo em tamanho real") && s.contains("precisa do endereço público") && !s.contains("intent://") && !s.contains("class=\"qr\""));
        // nenhum nome de aparelho, sistema ou empresa no que a pessoa lê
        for pagina in [&h, &s] {
            let visivel: String = pagina.split("<script>").next().unwrap().split('<').filter_map(|t| t.split_once('>').map(|x| x.1)).collect();
            let visivel = visivel.to_lowercase();
            for marca in ["iphone", "ipad", "android", "google", "apple", "safari", "chrome"] {
                assert!(!visivel.contains(marca), "{marca}: {visivel}");
            }
        }
    }
}
