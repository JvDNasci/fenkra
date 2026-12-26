// SPDX-License-Identifier: LGPL-2.1-or-later
//! B627: análise, escada e juntas pela sessão, com contas à mão.

#[path = "../../fenkra-solidos/tests/common/mod.rs"]
mod common;

use common::*;
use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};

fn sessao(nome: &str) -> Sessao {
    let d = std::env::temp_dir().join(format!("fenkra-estrutura-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut s = Sessao::nova(Pasta::nova(&d).unwrap(), Isolamento::Local);
    s.executar("nova_peca", &json!({ "nome": "estrutura" })).unwrap();
    s
}

fn membro(s: &mut Sessao, nome: &str, secao: &str, cotas: Value, linhas: &[[[f64; 3]; 2]]) {
    let caminhos: Vec<Value> = linhas.iter().map(|l| json!({ "pontos": l })).collect();
    let r = s.executar("adicionar", &json!({ "tipo": "membro", "nome": nome, "secao": secao, "cotas": cotas, "caminhos": caminhos, "material": "Aço A36" })).unwrap();
    assert_eq!(r["status"], "ok", "{r}");
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("não é número: {v}"))
}

/// Duas vigas biapoiadas de tubo 100×100×5, vão 4000, afastadas 1000: cada uma leva 500 mm de piso.
/// A = 100² − 90² = 1900 mm²; peso próprio 1900 × ρ × g; I = (100⁴ − 90⁴)/12 = 2 865 833 mm⁴.
/// Com 4 kN/m²: sobrecarga 4e-3 × 500 = 2 N/mm. M = (1,25 g + 1,5 × 2)·L²/8 e
/// f = 5 (g + 2) L⁴ / (384 E I) ≈ 12,5 mm, ou seja L/321: passa do limite L/350.
#[test]
fn viga_biapoiada_bate_com_a_conta_a_mao() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("viga");
    membro(&mut s, "Vigas", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 3000.], [4000., 0., 3000.]], [[0., 1000., 3000.], [4000., 1000., 3000.]]]);
    let preso = |x: f64, y: f64| json!({ "em": [x, y, 3000], "preso": [1, 1, 1, 1, 0, 0] });
    let r = s.executar("analisar_estrutura", &json!({ "piso": ["Vigas"], "carga_piso": 4, "apoios": [preso(0., 0.), preso(4000., 0.), preso(0., 1000.), preso(4000., 1000.)] })).unwrap();
    let g = 1900. * fenkra_core::materiais::densidade("Aço A36") * 1e-6 * 9.80665;
    let m = (1.25 * g + 1.5 * 2.) * 4000f64.powi(2) / 8.;
    let f = 5. * (g + 2.) * 4000f64.powi(4) / (384. * 200_000. * (100f64.powi(4) - 90f64.powi(4)) / 12.);
    let b = &r["barras"][0];
    assert!((n(&b["M"]) - m).abs() / m < 0.01, "M {} à mão {m}", b["M"]);
    assert!((n(&b["flecha"]) - f).abs() / f < 0.01, "flecha {} à mão {f}", b["flecha"]);
    assert_eq!(b["situacao"], "não atende", "{r}");
    assert_eq!(r["atende"], false);
    // o perfil sugerido é do catálogo, maior que o atual
    let sug = &r["perfil_que_resolve"][0];
    assert!(sug["designacao"].is_string(), "{sug}");
}

/// Dois pórticos iguais: por simetria cada pé leva metade do que a viga e os dois pilares pesam.
#[test]
fn reacao_dos_pilares_bate_com_o_equilibrio() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("portico");
    membro(&mut s, "Pilares", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 0.], [0., 0., 2000.]], [[3000., 0., 0.], [3000., 0., 2000.]], [[0., 1000., 0.], [0., 1000., 2000.]], [[3000., 1000., 0.], [3000., 1000., 2000.]]]);
    membro(&mut s, "Vigas", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 2000.], [3000., 0., 2000.]], [[0., 1000., 2000.], [3000., 1000., 2000.]]]);
    membro(&mut s, "Travessas", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 2000.], [0., 1000., 2000.]], [[3000., 0., 2000.], [3000., 1000., 2000.]]]);
    let r = s.executar("analisar_estrutura", &json!({ "piso": ["Vigas"], "carga_piso": 3 })).unwrap();
    let g = 1900. * fenkra_core::materiais::densidade("Aço A36") * 1e-6 * 9.80665;
    // característica: 4 pilares de 2 m, 2 vigas de 3 m, 2 travessas de 1 m e o piso de 500 mm por viga
    let total = g * (4. * 2000. + 2. * 3000. + 2. * 1000.) + 3e-3 * 500. * 2. * 3000.;
    let soma: f64 = r["reacoes"].as_array().unwrap().iter().map(|x| n(&x["caracteristica_N"][2])).sum();
    assert!((soma - total).abs() / total < 0.01, "{soma} {total}");
    for x in r["reacoes"].as_array().unwrap() {
        assert!((n(&x["caracteristica_N"][2]) - total / 4.).abs() / (total / 4.) < 0.01, "{x}");
    }
    assert_eq!(r["atende"], true, "{r}");
    // o pilar leva a mesma força na lista de barras (majorada)
    let pilar = r["barras"].as_array().unwrap().iter().find(|b| b["membro"] == "Pilares").unwrap();
    let apoio = n(&r["reacoes"][0]["majorada_N"][2]);
    assert!((n(&pilar["N"]) - apoio).abs() / apoio < 0.01, "{} {apoio}", pilar["N"]);
}

#[test]
fn escada_e_juntas_se_refazem_quando_o_parametro_muda() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("escada");
    s.executar("definir_parametro", &json!({ "nome": "alt", "expressao": "2000" })).unwrap();
    let r = s.executar("escada_guarda", &json!({ "modo": "escada", "altura": "alt", "largura": 800, "chegada": [0, 0, "alt"] })).unwrap();
    assert_eq!(r["medidas"]["degraus"], 10, "{r}");
    assert_eq!(r["nr12"]["atende"], true, "{r}");
    assert_eq!(r["guarda_corpo"]["altura"], 1100.0);
    // um furo feito na longarina depois da escada continua valendo quando ela se refaz
    s.executar("criar_plano", &json!({ "id": "pl", "base": "YZ", "deslocamento": "404" })).unwrap();
    s.executar("criar_esboco", &json!({ "id": "f", "plano": { "referencia": "pl" },
        "pontos": [{ "id": "o", "x": 0, "y": 0, "fixo": true }, { "id": "a", "x": -100, "y": 1850 }],
        "curvas": [{ "id": "c", "geometria": { "tipo": "ponto", "ponto": "a" } }],
        "restricoes": [{ "tipo": "distancia_x", "entidades": ["o", "a"], "valor": "100" }, { "tipo": "distancia_y", "entidades": ["o", "a"], "valor": "alt-150" }] })).unwrap();
    s.executar("adicionar", &json!({ "tipo": "furo", "id": "furo", "nome": "Furo da longarina", "esboco": "f", "diametro": "13", "forma": { "tipo": "simples" }, "termino": { "tipo": "dois_lados", "a": "12", "b": "12" } })).unwrap();
    let antes = s.executar("recalcular", &json!({})).unwrap();
    let r = s.executar("definir_parametro", &json!({ "nome": "alt", "expressao": "2600" })).unwrap();
    assert_eq!(r["refeitos"], json!(["escada_guarda"]), "{r}");
    let depois = s.executar("recalcular", &json!({})).unwrap();
    assert_eq!(depois["status"], "ok", "{depois}");
    let itens = depois["itens"].as_array().unwrap();
    assert_eq!(itens.last().unwrap()["id"], "furo", "o furo continua depois da escada refeita: {depois}");
    let dz = n(&depois["caixa"]["max"][2]) - n(&antes["caixa"]["max"][2]);
    // a ponta do travessão inclinado varia um pouco com o ângulo da escada
    assert!((dz - 600.).abs() < 5., "o topo sobe com a altura: {dz}");

    // juntas: travessa soldada nas duas colunas, e o cordão acompanha a altura
    let mut s = sessao("juntas");
    s.executar("definir_parametro", &json!({ "nome": "alt", "expressao": "1500" })).unwrap();
    s.executar("definir_parametro", &json!({ "nome": "col", "expressao": "100" })).unwrap();
    s.executar("criar_esboco", &json!({ "id": "q", "plano": "XZ",
        "pontos": [{ "id": "o", "x": 0, "y": 0, "fixo": true }, { "id": "a", "x": 0, "y": 1500 }, { "id": "b", "x": 1000, "y": 1500 }, { "id": "c", "x": 1000, "y": 0 }],
        "curvas": [{ "id": "p1", "geometria": { "tipo": "reta", "a": "o", "b": "a" } }, { "id": "v", "geometria": { "tipo": "reta", "a": "a", "b": "b" } }, { "id": "p2", "geometria": { "tipo": "reta", "a": "b", "b": "c" } }],
        "restricoes": [{ "tipo": "vertical", "entidades": ["p1"] }, { "tipo": "horizontal", "entidades": ["v"] }, { "tipo": "vertical", "entidades": ["p2"] },
            { "tipo": "comprimento", "entidades": ["p1"], "valor": "alt" }, { "tipo": "comprimento", "entidades": ["v"], "valor": "1000" }, { "tipo": "comprimento", "entidades": ["p2"], "valor": "alt" }] })).unwrap();
    for (nome, curvas) in [("Pilares", vec!["p1", "p2"]), ("Viga", vec!["v"])] {
        let caminhos: Vec<Value> = curvas.iter().map(|c| json!({ "esboco": "q", "curva": c })).collect();
        s.executar("adicionar", &json!({ "tipo": "membro", "nome": nome, "secao": "tubo_quadrado", "cotas": ["col", 5], "caminhos": caminhos, "canto": "aparar", "ancoragem": if nome == "Viga" { 2 } else { 0 } })).unwrap();
    }
    let r = s.executar("soldar_juntas", &json!({ "de": ["Viga"], "em": ["Pilares"], "perna": 4 })).unwrap();
    assert_eq!(r["juntas"], 2, "{r}");
    assert_eq!(r["com_problema"], json!([]), "{r}");
    // pedir de novo não solda duas vezes
    let de_novo = s.executar("soldar_juntas", &json!({ "de": ["Viga"], "em": ["Pilares"], "perna": 4 })).unwrap();
    assert_eq!(de_novo["juntas"], 0, "{de_novo}");
    assert_eq!(de_novo["puladas_ja_soldadas"], 2, "{de_novo}");
    let c = n(&s.executar("lista_de_solda", &json!({})).unwrap()["comprimento_soldado_total"]);
    assert!(c > 300., "duas juntas de tubo 100: {c}");
    s.executar("definir_parametro", &json!({ "nome": "alt", "expressao": "2200" })).unwrap();
    let l = s.executar("lista_de_solda", &json!({})).unwrap();
    assert!(l.get("com_problema").is_none(), "{l}");
    assert!((n(&l["comprimento_soldado_total"]) - c).abs() < 0.5, "{l}");
    let i = s.executar("interferencias", &json!({})).unwrap();
    assert_eq!(i["interferencias"], 0, "{i}");
    // o perfil entra com nome na lista de corte
    let corte = s.executar("lista_de_corte", &json!({})).unwrap();
    assert!(corte["linhas"][0]["designacao"].as_str().unwrap().contains("100x5"), "{corte}");
}

/// A barra aparada por um corte não interfere com o que ocupa depois o lugar que ela deixou.
#[test]
fn interferencia_enxerga_o_corte_feito_na_barra() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("interferencia");
    membro(&mut s, "Barra", "barra_chata", json!([10, 100]), &[[[0., 0., 0.], [1000., 0., 0.]]]);
    let pts: Vec<Value> = [("a", 500, -100), ("b", 1100, -100), ("c", 1100, 100), ("d", 500, 100)].iter().map(|(i, x, y)| json!({ "id": i, "x": x, "y": y })).collect();
    let linhas: Vec<Value> = [("r0", "a", "b"), ("r1", "b", "c"), ("r2", "c", "d"), ("r3", "d", "a")].iter().map(|(i, a, b)| json!({ "id": i, "geometria": { "tipo": "reta", "a": a, "b": b } })).collect();
    s.executar("criar_plano", &json!({ "id": "p", "base": "XY", "deslocamento": "200" })).unwrap();
    s.executar("criar_esboco", &json!({ "id": "corte", "plano": { "referencia": "p" }, "pontos": pts, "curvas": linhas })).unwrap();
    let r = s.executar("extrudar", &json!({ "esboco": "corte", "operacao": "cortar", "termino": { "tipo": "cego", "distancia": 400 } })).unwrap();
    assert_eq!(r["status"], "ok", "{r}");
    membro(&mut s, "Outra", "barra_chata", json!([10, 100]), &[[[700., -50., 0.], [700., 50., 0.]]]);
    let r = s.executar("interferencias", &json!({})).unwrap();
    assert_eq!(r["interferencias"], 0, "{r}");
}

/// O fixador só é desculpado contra as peças da própria ligação: chumbador que entra no tubo vizinho conta.
#[test]
fn interferencia_acusa_o_chumbador_dentro_do_tubo_vizinho() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("fixador-vizinho");
    let pilar = s.executar("adicionar", &json!({ "tipo": "membro", "nome": "Pilar", "secao": "tubo_quadrado", "cotas": [100, 5], "caminhos": [{ "pontos": [[0, 0, 0], [0, 0, 1000]] }], "material": "Aço A36" })).unwrap();
    let r = s.executar("adicionar", &json!({ "tipo": "ligacao", "nome": "Base", "ligacao": "placa_de_base", "membro": pilar["id"], "opcoes": { "parafuso": "M16", "largura": 220, "altura": 220, "borda": 25 } })).unwrap();
    assert_ne!(r["status"], "erro", "{r}");
    // placa, furos, chumbadores, porcas e cordão encostam uns nos outros: nada disso é interferência
    let r = s.executar("interferencias", &json!({})).unwrap();
    assert_eq!(r["interferencias"], 0, "{r}");
    // tubo 300×300×3 logo abaixo da placa: a parede de cima fica no caminho dos chumbadores
    membro(&mut s, "Vizinho", "tubo_quadrado", json!([300, 3]), &[[[0., -300., -200.], [0., 300., -200.]]]);
    let r = s.executar("interferencias", &json!({})).unwrap();
    let pares = r["pares"].as_array().unwrap();
    assert!(!pares.is_empty() && pares.iter().all(|p| p["a"] == "Base" && p["b"] == "Vizinho"), "{r}");
}

/// A viga partida pela emenda é uma só para a flecha: a mesma dos 8 m inteiros, e não a de cada pedaço.
#[test]
fn flecha_da_viga_emendada_e_medida_de_apoio_a_apoio() {
    if !kernel_disponivel() {
        return;
    }
    let preso = |x: f64| json!({ "em": [x, 0, 3000], "preso": [1, 1, 1, 1, 0, 0] });
    let analise = json!({ "apoios": [preso(0.), preso(8000.)] });
    let mut inteira = sessao("viga-inteira");
    membro(&mut inteira, "Viga", "perfil_i", json!([148, 100, 4.3, 4.9]), &[[[0., 0., 3000.], [8000., 0., 3000.]]]);
    let f = n(&inteira.executar("analisar_estrutura", &analise).unwrap()["barras"][0]["flecha"]);
    let mut s = sessao("viga-emendada");
    let v = s.executar("adicionar", &json!({ "tipo": "membro", "nome": "Viga", "secao": "perfil_i", "cotas": [148, 100, 4.3, 4.9], "caminhos": [{ "pontos": [[0, 0, 3000], [5000, 0, 3000]] }, { "pontos": [[5000, 0, 3000], [8000, 0, 3000]] }], "material": "Aço A36" })).unwrap();
    let r = s.executar("adicionar", &json!({ "tipo": "ligacao", "nome": "Emenda", "ligacao": "emenda", "membro": v["id"], "trecho": 0, "fim": true, "outro": v["id"], "trecho_outro": 1 })).unwrap();
    assert_ne!(r["status"], "erro", "{r}");
    let r = s.executar("analisar_estrutura", &analise).unwrap();
    assert_eq!(r["barras"].as_array().unwrap().len(), 1, "{r}");
    let b = &r["barras"][0];
    assert!((n(&b["vao"]) - 8000.).abs() < 1., "{r}");
    assert!((n(&b["flecha"]) - f).abs() / f < 0.01, "flecha {} inteira {f}", b["flecha"]);
}


/// B490: perfil, orientação e encaixe de vários membros de uma vez.
#[test]
fn editar_membros_muda_o_perfil_de_todos_e_recusa_valor_errado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut s = sessao("editar");
    let linhas = [[[0., 0., 0.], [0., 0., 1000.]], [[500., 0., 0.], [500., 0., 1000.]]];
    membro(&mut s, "Montantes", "tubo_quadrado", json!([40, 3]), &linhas);
    let volume = |s: &mut Sessao| n(&s.executar("medir", &json!({})).unwrap()["massa"]["volume"]);
    // 2 barras de 1000 mm: (40² - 34²) = 444 mm² cada
    assert!((volume(&mut s) - 888_000.).abs() < 1.);
    let r = s.executar("editar_membros", &json!({ "membros": ["Montantes"], "designacao": "50x3", "familia": "Tubo quadrado", "angulo": 45, "corte": "normal" })).unwrap();
    assert_eq!(r["mudados"], 1, "{r}");
    // (50² - 44²) = 564 mm²; a rotação não muda o volume
    assert!((volume(&mut s) - 1_128_000.).abs() < 1.);
    for errado in [json!({ "membros": ["Montantes"] }), json!({ "membros": ["Nada"], "angulo": 1 }), json!({ "membros": ["Montantes"], "corte": "torto" }), json!({ "membros": ["Montantes"], "angulo": "nao_existe" })] {
        assert!(s.executar("editar_membros", &errado).is_err(), "{errado}");
    }
    // desfazer volta o perfil
    s.executar("desfazer", &json!({})).unwrap();
    assert!((volume(&mut s) - 888_000.).abs() < 1.);
}

/// B627: guarda-corpo fechado em L e escada com guarda-corpo não têm duas peças no mesmo lugar.
#[test]
fn guarda_corpo_com_montante_quadrado_nao_tem_interferencia() {
    if !kernel_disponivel() {
        return;
    }
    let borda = json!([[0, 0, 0], [3000, 0, 0], [3000, 1500, 0], [1500, 1500, 0], [1500, 3000, 0], [0, 3000, 0], [0, 0, 0]]);
    for (nome, args) in [("guarda-l", json!({ "modo": "guarda", "montante": 40, "borda": borda })), ("guarda-escada", json!({ "modo": "escada", "altura": 2000, "largura": 800, "montante": 40, "somente": "guarda" }))] {
        let mut s = sessao(nome);
        s.executar("escada_guarda", &args).unwrap();
        let i = s.executar("interferencias", &json!({})).unwrap();
        assert_eq!(i["interferencias"], 0, "{nome}: {i}");
    }
}

/// Plataforma de 3000 × 1000 sobre quatro pilares de 2 m.
fn plataforma(s: &mut Sessao) {
    membro(s, "Pilares", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 0.], [0., 0., 2000.]], [[3000., 0., 0.], [3000., 0., 2000.]], [[0., 1000., 0.], [0., 1000., 2000.]], [[3000., 1000., 0.], [3000., 1000., 2000.]]]);
    membro(s, "Vigas", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 2000.], [3000., 0., 2000.]], [[0., 1000., 2000.], [3000., 1000., 2000.]]]);
    membro(s, "Travessas", "tubo_quadrado", json!([100, 5]), &[[[0., 0., 2000.], [0., 1000., 2000.]], [[3000., 0., 2000.], [3000., 1000., 2000.]]]);
}

/// B627: a chapa de apoio 12,7 mm abaixo do pé não toma o apoio dos pilares; sem carga nem caminho,
/// ela é dita pelo nome, e só sai da conta se pedido.
#[test]
fn chapa_mais_baixa_nao_toma_o_apoio_dos_pilares() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("chapa-baixa");
    plataforma(&mut s);
    membro(&mut s, "Chapa de apoio", "barra_chata", json!([200, 12.7]), &[[[4000., 0., -12.7], [4200., 0., -12.7]]]);
    let e = s.executar("analisar_estrutura", &json!({})).unwrap_err();
    assert!(format!("{e:?}").contains("Chapa de apoio"), "{e:?}");
    let r = s.executar("analisar_estrutura", &json!({ "deixar_soltas": true })).unwrap();
    let nos = r["apoios_adotados"]["nos"].as_array().unwrap();
    assert_eq!(nos.len(), 4, "{r}");
    assert!(nos.iter().all(|a| n(&a["no"][2]).abs() < 1e-6 && a["motivo"] == "pé de pilar: Pilares"), "{r}");
    assert_eq!(r["deixadas_de_fora"]["membros"], json!(["Chapa de apoio (linha 1)"]), "{r}");
}

/// B627: com guarda-corpo, o montante liga na face da viga; cada combinação fecha o equilíbrio e a
/// envoltória não fica abaixo de nenhuma.
#[test]
fn guarda_corpo_entra_na_conta_e_a_envoltoria_cobre_as_combinacoes() {
    if !kernel_disponivel() {
        return;
    }
    let mut s = sessao("guarda-conta");
    plataforma(&mut s);
    // face a face com a viga: 50 (meia viga) + 33,7/2
    let y = -66.85;
    membro(&mut s, "Montantes", "tubo_redondo", json!([33.7, 2.6]), &[[[0., y, 1850.], [0., y, 3100.]], [[1500., y, 1850.], [1500., y, 3100.]], [[3000., y, 1850.], [3000., y, 3100.]]]);
    membro(&mut s, "Travessao", "tubo_redondo", json!([33.7, 2.6]), &[[[0., y, 3100.], [3000., y, 3100.]]]);
    let pedido = json!({ "piso": ["Vigas"], "carga_piso": 3, "guarda": ["Montantes", "Travessao"], "travessao_superior": ["Travessao"] });
    // a norma não dá o valor: sem ele, recusa explicando
    let e = s.executar("analisar_estrutura", &pedido).unwrap_err();
    assert!(format!("{e:?}").contains("não dá o valor"), "{e:?}");
    let mut pedido = pedido;
    pedido["guarda_horizontal"] = json!(0.88);
    pedido["guarda_vertical"] = json!(0);
    let r = s.executar("analisar_estrutura", &pedido).unwrap();
    let combos = r["combinacoes"].as_array().unwrap();
    assert_eq!(combos.len(), 3, "{r}");
    let envoltoria = r["barras"].as_array().unwrap().iter().map(|b| n(&b["M"])).fold(0., f64::max);
    for c in combos {
        for d in 0..3 {
            assert!((n(&c["carga_majorada_N"][d]) + n(&c["reacao_majorada_N"][d])).abs() <= 2., "{c}");
        }
        assert!(envoltoria >= n(&c["M_max"]), "{envoltoria} {c}");
    }
    // 0,88 N/mm em 3 m, majorada por 1,5
    let fy = combos.iter().skip(1).map(|c| n(&c["carga_majorada_N"][1]).abs()).fold(0., f64::max);
    assert!((fy - 1.5 * 0.88 * 3000.).abs() <= 1., "{fy}");
}
