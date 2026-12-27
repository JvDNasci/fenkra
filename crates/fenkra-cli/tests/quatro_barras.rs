// SPDX-License-Identifier: LGPL-2.1-or-later
//! B674: `quatro_barras` cria as peças e a montagem, e a simulação bate com a fórmula do mecanismo.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use fenkra_montagem::barras4::{Cinco, Quatro};
use serde_json::{json, Value};
use std::path::PathBuf;

fn sessao(nome: &str) -> (PathBuf, Sessao) {
    let d = std::env::temp_dir().join(format!("fenkra-barras-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let s = Sessao::nova(Pasta::nova(&d).unwrap(), Isolamento::Local);
    (d, s)
}

fn f(s: &mut Sessao, c: &str, a: Value) -> Value {
    s.executar(c, &a).unwrap_or_else(|e| panic!("{c}: {} {}", e.codigo, e.mensagem))
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("esperava número: {v}"))
}

/// Diferença entre dois ângulos em graus, na volta mais curta.
fn volta(d: f64) -> f64 {
    (d + 540.).rem_euclid(360.) - 180.
}

fn confere_pecas(d: &std::path::Path, v: &Value) {
    for a in v["arquivos"].as_array().unwrap() {
        let mut s = Sessao::nova(Pasta::nova(d).unwrap(), Isolamento::Local);
        let r = f(&mut s, "abrir", json!({ "arquivo": a }));
        assert_eq!((&r["editavel"], &r["fora"]), (&json!(true), &json!([])), "{a}");
        let vol = f(&mut s, "medir", json!({}));
        assert!(n(&vol["massa"]["volume"]) > 0., "{a}: {vol}");
    }
}

/// Uma volta a 100°/s com torque constante na saída: giro, velocidade e torque do motor contra a conta.
fn uma_volta(s: &mut Sessao, q: &Quatro, ramo: bool, inicio: f64) {
    let carga = 5.;
    let r = f(
        s,
        "simular_mecanismo",
        json!({ "duracao": 3.6, "quadros": 36, "passo": 0.002, "gravidade": [0, 0, 0], "comandos": [{ "junta": "motor", "lei": "100*t" }], "esforcos": [{ "junta": "saida", "valor": carga }] }),
    );
    assert!(r["aviso"].is_null(), "devia ser isostático: {}", r["aviso"]);
    let zero = q.em(inicio, ramo).unwrap().saida;
    let mut vistos = 0;
    for i in r["instantes"].as_array().unwrap() {
        let t = n(&i["t"]);
        if t < 0.05 {
            continue;
        }
        let p = q.em(inicio + (100. * t).to_radians(), ramo).unwrap();
        let (m, o) = (&i["juntas"]["motor"], &i["juntas"]["saida"]);
        let giro = volta(n(&o["giro"]) - (p.saida - zero).to_degrees());
        assert!(giro.abs() < 0.2, "t = {t}: giro {giro}");
        assert!((n(&o["vel_giro"]) - 100. * p.razao).abs() < 0.5 + p.razao.abs(), "t = {t}: {} e {}", o["vel_giro"], 100. * p.razao);
        // potência que entra mais a que sai é zero; a inércia a 100°/s quase não conta
        assert!((m["comando"].as_f64().unwrap_or(0.) + carga * p.razao).abs() < 0.05 + 0.02 * (carga * p.razao).abs(), "t = {t}: motor {} e conta {}", m["comando"], -carga * p.razao);
        vistos += 1;
    }
    assert!(vistos >= 30, "{vistos}");
}

fn livre_na_volta(s: &mut Sessao, junta: &str) {
    let r = f(s, "conferir_interferencia", json!({ "varrer": { "junta": junta, "de": 0, "ate": 345, "posicoes": 24 } }));
    let batidas: Vec<&Value> = r["posicoes"].as_array().unwrap().iter().filter(|p| p["livre"] != true).collect();
    assert_eq!(r["livre"], true, "{batidas:?}");
    assert!(r["posicoes"].as_array().unwrap().iter().all(|p| p["alcancou"] == true), "{r}");
}

#[test]
fn plano_bate_com_a_formula_e_nada_se_atravessa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, mut s) = sessao("plano");
    let v = f(&mut s, "quatro_barras", json!({ "acao": "criar", "medidas": [40, 120, 80, 100] }));
    assert_eq!((&v["graus_de_liberdade"], &v["solucao"]["graus_de_liberdade"], &v["solucao"]["convergiu"]), (&json!(1), &json!(1), &json!(true)), "{v}");
    confere_pecas(&d, &v);
    let q = Quatro::plano([40., 120., 80., 100.]);
    let ramo = v["ramo"].as_bool().unwrap();
    uma_volta(&mut s, &q, ramo, n(&v["inicio"][0]).to_radians());
    livre_na_volta(&mut s, "motor");
    f(&mut s, "salvar_montagem", json!({ "arquivo": "barras.fka" }));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn eixos_cruzados_batem_com_a_formula_e_nada_se_atravessa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, mut s) = sessao("cruzado");
    let v = f(&mut s, "quatro_barras", json!({ "acao": "criar", "medidas": [30, 160, 70, 120], "torcao": 90, "s2": 20, "s4": 40 }));
    assert_eq!((&v["graus_de_liberdade"], &v["solucao"]["graus_de_liberdade"]), (&json!(2), &json!(2)), "{v}");
    confere_pecas(&d, &v);
    let q = Quatro::espacial([30., 160., 70., 120.], 90f64.to_radians(), 20., 40.);
    uma_volta(&mut s, &q, v["ramo"].as_bool().unwrap(), n(&v["inicio"][0]).to_radians());
    livre_na_volta(&mut s, "motor");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn cinco_barras_seguem_as_duas_manivelas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, mut s) = sessao("cinco");
    let l = [40., 100., 100., 40., 100.];
    let v = f(&mut s, "quatro_barras", json!({ "acao": "criar", "barras": 5, "medidas": l }));
    assert_eq!(v["solucao"]["graus_de_liberdade"], 2, "{v}");
    confere_pecas(&d, &v);
    let (a0, b0) = (n(&v["inicio"][0]), n(&v["inicio"][1]));
    let ramo = v["ramo"].as_bool().unwrap();
    // giro da barra 1 em relação à manivela 1
    let conta = |a: f64, b: f64| {
        let (x, y) = (a.to_radians(), b.to_radians());
        let p = Cinco(l).ponta(x, y, ramo).unwrap();
        (p[1] - l[0] * x.sin()).atan2(p[0] - l[0] * x.cos()).to_degrees() - a
    };
    let r = f(
        &mut s,
        "simular_mecanismo",
        json!({ "duracao": 2, "quadros": 20, "passo": 0.002, "comandos": [{ "junta": "motor_1", "lei": "180*t" }, { "junta": "motor_2", "lei": "-90*t" }] }),
    );
    assert!(r["aviso"].is_null(), "{}", r["aviso"]);
    for i in r["instantes"].as_array().unwrap() {
        let t = n(&i["t"]);
        let e = volta(n(&i["juntas"]["junta_a"]["giro"]) - (conta(a0 + 180. * t, b0 - 90. * t) - conta(a0, b0)));
        assert!(e.abs() < 0.2, "t = {t}: {e}");
    }
    assert!(f(&mut s, "conferir_interferencia", json!({}))["livre"] == true);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn estudo_grava_relatorio_e_criar_usa_a_proposta() {
    let (d, mut s) = sessao("estudo");
    let pedido = json!({ "curso": 60, "base": 200, "quantidade": 1500, "semente": 3 });
    let com = |extra: Value| {
        let mut p = pedido.clone();
        p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        p
    };
    let v = f(&mut s, "quatro_barras", com(json!({ "relatorio": "estudo.html" })));
    assert!(std::fs::read_to_string(d.join("estudo.html")).unwrap().contains("Mecanismo de quatro barras"));
    assert!(s.executar("montagem", &json!({})).is_err(), "estudar não cria montagem");
    if fenkra_kernel::AVAILABLE {
        let c = f(&mut s, "quatro_barras", com(json!({ "acao": "criar", "proposta": 2, "prefixo": "p2_" })));
        for (k, x) in v["propostas"][1]["medidas"].as_object().unwrap() {
            assert_eq!(&c["medidas"][k], x, "{k}");
        }
        assert!(d.join("p2_manivela.fkp").is_file());
        // o mesmo pedido reusa os arquivos; outro com o mesmo nome é recusado
        f(&mut s, "quatro_barras", com(json!({ "acao": "criar", "proposta": 2, "prefixo": "p2_" })));
        let e = s.executar("quatro_barras", &com(json!({ "acao": "criar", "proposta": 1, "prefixo": "p2_" }))).unwrap_err();
        assert_eq!(e.codigo, "ja_existe");
    }
    let _ = std::fs::remove_dir_all(&d);
}
