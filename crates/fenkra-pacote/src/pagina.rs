// SPDX-License-Identifier: LGPL-2.1-or-later
//! A página do visualizador (B338): um arquivo só, com three.js (MIT) embutido e sem rede.
//!
//! Sem pacote embutido, a página serve de componente: abre o `.fkv` por arquivo (escolher ou
//! arrastar), por URL (`?src=...`, para hospedar num servidor comum) ou por mensagem do documento
//! que a embute (`postMessage`). Com pacote embutido, é um arquivo autocontido que abre sozinho.

const MODELO: &str = include_str!("../web/visualizador.html");
const THREE: &str = include_str!("../web/three.min.js");
const CLIENTE_CSS: &str = include_str!("../web/cliente.css");
const CLIENTE_JS: &str = include_str!("../web/cliente.js");
const FONTE: &[u8] = include_bytes!("../web/fenkra-titulo.ttf");

const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn base64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            s.push(if k <= c.len() { LETRAS[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// A página, com o `.fkv` embutido quando dado.
pub fn pagina_html(pacote: Option<&[u8]>) -> String {
    pagina_html_completa(pacote, None, None)
}

/// A página com o pacote, um segundo pacote para comparar (a versão antiga; `pacote` é a nova) e os
/// dados do PLM (estado, revisão, versão) como JSON (B339). O JSON vai dentro de um `<script>`, então
/// o `<` é escrito como `\u003c` e nada do texto consegue fechar a marca.
pub fn pagina_html_completa(pacote: Option<&[u8]>, comparar: Option<&[u8]>, meta_json: Option<&str>) -> String {
    let base = MODELO.replacen("<!--@CSP@-->", "", 1).replacen("/*@CLIENTE_CSS@*/", "", 1).replacen("/*@CLIENTE_JS@*/", "", 1);
    preencher(base, pacote, comparar, meta_json)
}

fn preencher(modelo: String, pacote: Option<&[u8]>, comparar: Option<&[u8]>, meta_json: Option<&str>) -> String {
    let dados = pacote.map(base64).unwrap_or_default();
    let dados_b = comparar.map(base64).unwrap_or_default();
    let meta = meta_json.unwrap_or("").replace('<', "\\u003c");
    modelo.replacen("/*@THREE@*/", THREE, 1).replacen("/*@PACOTE_B@*/", &dados_b, 1).replacen("/*@PACOTE@*/", &dados, 1).replacen("/*@META@*/", &meta, 1)
}

/// Nenhuma origem de fora: o navegador recusa qualquer pedido de rede da página do cliente (B604).
const CSP: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'\">";

/// A página para o cliente (B604): o mesmo visualizador com a capa, os botões grandes, a fonte de
/// título (OFL) embutida e a rede bloqueada. `meta_json` leva a chave `cliente`.
pub(crate) fn pagina_do_cliente(pacote: &[u8], meta_json: &str) -> String {
    let css = format!("@font-face{{font-family:\"Fenkra Título\";font-weight:600;src:url(data:font/ttf;base64,{}) format(\"truetype\")}}\n{CLIENTE_CSS}", base64(FONTE));
    let base = MODELO.replacen("<!--@CSP@-->", CSP, 1).replacen("/*@CLIENTE_CSS@*/", &css, 1).replacen("/*@CLIENTE_JS@*/", CLIENTE_JS, 1);
    preencher(base, Some(pacote), None, Some(meta_json))
}
