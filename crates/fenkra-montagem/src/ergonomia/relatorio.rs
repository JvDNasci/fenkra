// SPDX-License-Identifier: LGPL-2.1-or-later
//! Relatório de ergonomia (B178, B209): uma página HTML que abre sozinha no navegador, sem internet.

use super::animacao::{self, Amostra};
use super::corpo::{self, Forma, Postura, Seg, DIR, ESQ, GDL};
use super::metodos::{self, Fatores, Levantamento, Pontos};
use super::{Conforto, Cor, Manequim};
use crate::V3;
use std::fmt::Write;

/// Frase obrigatória da página e do painel.
pub const AVISO: &str = "Triagem de projeto: não substitui laudo nem análise ergonômica feita por profissional habilitado.";

/// Tradução e separador decimal de quem pede a página.
pub struct Idioma<'a> {
    pub t: &'a dyn Fn(&str) -> String,
    pub virgula: bool,
}

impl Idioma<'_> {
    fn n(&self, v: f64, casas: usize) -> String {
        let s = format!("{v:.casas$}");
        if self.virgula {
            s.replace('.', ",")
        } else {
            s
        }
    }

    /// Traduzido e pronto para HTML.
    fn h(&self, s: &str) -> String {
        escapar(&(self.t)(s))
    }
}

pub fn escapar(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn classe(c: Cor) -> &'static str {
    match c {
        Cor::Neutra => "n",
        Cor::Verde => "g",
        Cor::Amarela => "a",
        Cor::Vermelha => "v",
    }
}

/// Contorno convexo (cadeia monótona), sem repetir o primeiro ponto.
fn casco(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let vira = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let meia = |it: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut v: Vec<[f64; 2]> = vec![];
        for q in it {
            while v.len() >= 2 && vira(v[v.len() - 2], v[v.len() - 1], q) <= 0. {
                v.pop();
            }
            v.push(q);
        }
        v.pop();
        v
    };
    let mut v = meia(&mut p.iter().copied());
    v.extend(meia(&mut p.iter().rev().copied()));
    v
}

fn pontos_da_forma(f: &Forma) -> Vec<V3> {
    let mut v = vec![];
    for [z, cx, rx, ry] in &f.aneis {
        for j in 0..20 {
            let (s, c) = (j as f64 / 20. * std::f64::consts::TAU).sin_cos();
            v.push(f.lugar.point([cx + rx * c, ry * s, *z]));
        }
    }
    v
}

/// Figura da postura com as cores do mapa, vista de lado (`frente` falso) ou de frente.
fn figura(m: &Manequim, p: &Postura, c: &Conforto, frente: bool) -> String {
    let e = corpo::esqueleto(&m.medidas, p);
    // de lado, a frente do corpo aponta para a direita da folha; de frente, a esquerda dele fica à direita
    let proj = |q: V3| if frente { ([q[1], -q[2]], q[0]) } else { ([q[0], -q[2]], -q[1]) };
    let mut partes: Vec<(f64, Seg, Vec<[f64; 2]>)> = corpo::formas(&m.medidas, &e)
        .iter()
        .map(|f| {
            let v: Vec<_> = pontos_da_forma(f).into_iter().map(proj).collect();
            let fundo = v.iter().map(|x| x.1).sum::<f64>() / v.len().max(1) as f64;
            (fundo, f.seg, casco(v.into_iter().map(|x| x.0).collect()))
        })
        .collect();
    partes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let todos: Vec<[f64; 2]> = partes.iter().flat_map(|x| x.2.iter().copied()).collect();
    let lim = |i: usize| todos.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[i]), b.max(q[i])));
    let ((x0, x1), (y0, _)) = (lim(0), lim(1));
    let (x0, y0, w, h) = (x0 - 60., y0 - 60., x1 - x0 + 120., 100. - y0);
    let mut s = format!("<svg viewBox=\"{x0:.0} {y0:.0} {w:.0} {h:.0}\" role=\"img\"><line x1=\"{x0:.0}\" y1=\"0\" x2=\"{:.0}\" y2=\"0\" class=\"piso\"/>", x0 + w);
    for (_, seg, pts) in &partes {
        let pts: String = pts.iter().map(|q| format!("{:.0},{:.0} ", q[0], q[1])).collect();
        let _ = write!(s, "<polygon class=\"c{}\" points=\"{}\"/>", classe(c.da_parte(*seg)), pts.trim_end());
    }
    s.push_str("</svg>");
    s
}

fn tabela_de_pontos(o: &mut String, id: &Idioma, nome: &str, colunas: &[(&str, &Pontos)]) {
    let _ = write!(o, "<h3>{nome}</h3><table><tr><th>{}</th>", id.h("Parte"));
    for (n, _) in colunas {
        let _ = write!(o, "<th>{}</th>", id.h(n));
    }
    o.push_str("</tr>");
    for (i, (parte, _)) in colunas[0].1.partes.iter().enumerate() {
        let _ = write!(o, "<tr><td>{}</td>", id.h(parte));
        for (_, p) in colunas {
            let _ = write!(o, "<td>{}</td>", p.partes[i].1);
        }
        o.push_str("</tr>");
    }
    let _ = write!(o, "<tr class=\"total\"><td>{}</td>", id.h("Resultado"));
    for (_, p) in colunas {
        let _ = write!(o, "<td><b>{}</b> <span class=\"s{}\">{}</span></td>", p.total, p.nivel, id.h(p.texto));
    }
    o.push_str("</tr></table>");
}

fn tabela_niosh(o: &mut String, id: &Idioma, l: &Levantamento, carga: f64) {
    let _ = write!(o, "<h3>NIOSH</h3><table><tr><th></th><th>HM</th><th>VM</th><th>DM</th><th>AM</th><th>FM</th><th>CM</th><th>{}</th></tr>", id.h("Peso recomendado"));
    let mut linha = |nome: &str, f: &Fatores| {
        let _ = write!(o, "<tr><td>{}</td>", id.h(nome));
        for v in [f.hm, f.vm, f.dm, f.am, f.fm, f.cm] {
            let _ = write!(o, "<td>{}</td>", id.n(v, 2));
        }
        let _ = write!(o, "<td>{} kg</td></tr>", id.n(f.limite, 1));
    };
    linha("Origem", &l.origem);
    if let Some(d) = &l.destino {
        linha("Destino", d);
    }
    let indice = l.indice.map_or_else(|| id.h("fora do que o método aceita: não levantar assim"), |i| id.n(i, 2));
    let _ = write!(o, "<tr class=\"total\"><td>{}</td><td colspan=\"7\"><b>{indice}</b> ({} {} kg)</td></tr></table>", id.h("Índice de levantamento"), id.h("carga"), id.n(carga, 1));
}

/// Gráfico do índice e das notas no tempo.
fn grafico(id: &Idioma, s: &[Amostra]) -> String {
    let (Some(a), Some(b)) = (s.first(), s.last()) else { return String::new() };
    let dt = (b.t - a.t).max(1e-9);
    let x = |t: f64| 40. + 640. * (t - a.t) / dt;
    let linha = |cl: &str, y: &dyn Fn(&Amostra) -> f64| {
        let pts: String = s.iter().map(|q| format!("{:.1},{:.1} ", x(q.t), 170. - 150. * y(q))).collect();
        format!("<polyline class=\"{cl}\" points=\"{}\"/>", pts.trim_end())
    };
    let mut o = String::from("<svg class=\"graf\" viewBox=\"0 0 700 200\" role=\"img\">");
    for k in 0..=4 {
        let y = 170. - 37.5 * k as f64;
        let _ = write!(o, "<line x1=\"40\" x2=\"680\" y1=\"{y}\" y2=\"{y}\" class=\"grade\"/><text x=\"34\" y=\"{}\" text-anchor=\"end\">{}</text>", y + 4., 25 * k);
        let t = a.t + dt * k as f64 / 4.;
        let _ = write!(o, "<text x=\"{:.0}\" y=\"188\" text-anchor=\"middle\">{} s</text>", x(t), id.n(t, 1));
    }
    o.push_str(&linha("li", &|q| q.indice / 100.));
    o.push_str(&linha("lr", &|q| q.rula as f64 / 7.));
    o.push_str(&linha("lb", &|q| (q.reba as f64 / 15.).min(1.)));
    let _ = write!(o, "</svg><p class=\"leg\"><span class=\"li\">━</span> {} · <span class=\"lr\">╌</span> RULA (7 = 100) · <span class=\"lb\">┄</span> REBA (15 = 100)</p>", id.h("Índice de conforto"));
    o
}

const CSS: &str = "body{font:15px/1.5 system-ui,sans-serif;max-width:900px;margin:2rem auto;padding:0 1rem;color:#1d2329;background:#fff}h1{font-size:1.6rem;margin-bottom:.2rem}h2{margin-top:2rem;border-bottom:1px solid #cfd6dd}table{border-collapse:collapse;width:100%;margin:.5rem 0}td,th{border:1px solid #cfd6dd;padding:.25rem .5rem;text-align:left}th{background:#f1f4f7}.total td{background:#f7f9fb}.aviso{border:2px solid #b45309;padding:.6rem .8rem;font-weight:600}.fig{display:flex;gap:2rem;justify-content:center}.fig svg{height:22rem;max-width:45%}.piso,.grade{stroke:#aab4be;stroke-width:1}.piso{stroke-width:6}polygon{stroke:#fff;stroke-width:5}.cn{fill:#a7b0ba}.cg{fill:#3f9d63}.ca{fill:#e0b02c}.cv{fill:#c8402f}.s0{color:#2c7a4b}.s1{color:#8a6500}.s2,.s3{color:#b0301f}.graf{width:100%}.graf text{font-size:11px;fill:#4a5561}polyline{fill:none;stroke-width:2}polyline.li{stroke:#1f6fb2}polyline.lr{stroke:#c8402f;stroke-dasharray:8 4}polyline.lb{stroke:#7a4fb0;stroke-dasharray:2 3}span.li{color:#1f6fb2}span.lr{color:#c8402f}span.lb{color:#7a4fb0}.linha{border-bottom:1px solid #8b96a1;min-height:1.6rem}small{color:#4a5561}@media print{body{margin:0}h2{break-after:avoid}table,.fig{break-inside:avoid}}";

/// Página completa de um manequim: postura, notas, levantamento e, se houver, a sequência no tempo.
pub fn pagina(m: &Manequim, montagem: &str, id: &Idioma) -> String {
    let (p, t) = (&m.postura, &m.tarefa);
    let e = corpo::esqueleto(&m.medidas, p);
    let c = m.conforto();
    let mut o = format!("<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{} · {}</title><style>{CSS}</style></head><body>", if id.virgula { "pt-BR" } else { "en" }, id.h("Ergonomia"), escapar(&m.nome));
    let _ = write!(o, "<h1>{}</h1><p>{} · {}</p><p class=\"aviso\">{}</p>", id.h("Avaliação de postura"), escapar(montagem), escapar(&m.nome), id.h(AVISO));
    let _ = write!(o, "<div class=\"fig\">{}{}</div>", figura(m, p, &c, false), figura(m, p, &c, true));
    let _ = write!(o, "<p>{}: <b>{}</b> / 100. <small>{}</small></p>", id.h("Índice de conforto"), id.n(c.indice, 0), id.h("Média das juntas pela faixa em que estão. É conta do programa, não método publicado."));

    let _ = write!(o, "<h2>{}</h2>", id.h("Avaliações"));
    let r = [ESQ, DIR].map(|l| metodos::rula(p, &e, t, l));
    let b = [ESQ, DIR].map(|l| metodos::reba(p, t, l));
    let lados = ["Lado esquerdo", "Lado direito"];
    tabela_de_pontos(&mut o, id, "RULA", &[(lados[0], &r[0]), (lados[1], &r[1])]);
    tabela_de_pontos(&mut o, id, "REBA", &[(lados[0], &b[0]), (lados[1], &b[1])]);
    tabela_de_pontos(&mut o, id, "OWAS", &[("Código", &metodos::owas(p, &e, t))]);
    if t.carga > 0. {
        tabela_niosh(&mut o, id, &metodos::niosh(&t.niosh, t.carga, t.pega), t.carga);
    }

    let s = animacao::serie(m, 120);
    if !s.is_empty() {
        let _ = write!(o, "<h2>{}</h2>{}", id.h("Conforto ao longo do tempo"), grafico(id, &s));
        let v = animacao::tempo_no_vermelho(&s);
        let _ = write!(o, "<table><tr><th>{}</th><th>{}</th></tr>", id.h("Parte"), id.h("Tempo no vermelho"));
        for g in Seg::TODOS.into_iter().filter(|g| v[*g as usize] > 0.) {
            let _ = write!(o, "<tr><td>{}</td><td>{} s</td></tr>", id.h(g.nome()), id.n(v[g as usize], 1));
        }
        if v.iter().all(|x| *x == 0.) {
            let _ = write!(o, "<tr><td colspan=\"2\">{}</td></tr>", id.h("Nenhuma parte passa pelo vermelho."));
        }
        o.push_str("</table>");
    }

    let _ = write!(o, "<h2>{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>", id.h("Postura"), id.h("Parte"), id.h("Junta"), id.h("Ângulo"), id.h("Limites"));
    for (i, g) in GDL.iter().enumerate() {
        let (a, b) = m.limites(i);
        let _ = write!(o, "<tr><td>{}</td><td>{}</td><td>{}°</td><td>{}° / {}°</td></tr>", id.h(g.seg.nome()), id.h(g.nome), id.n(p.g[i], 0), id.n(a, 0), id.n(b, 0));
    }
    let _ = write!(o, "</table><h2>{}</h2><table>", id.h("Corpo"));
    for (l, v) in m.medidas.valores() {
        let _ = write!(o, "<tr><td>{}</td><td>{}</td></tr>", id.h(l.nome), if l.chave == "peso" { format!("{} kg", id.n(v, 1)) } else { format!("{} mm", id.n(v, 0)) });
    }
    o.push_str("</table>");

    let _ = write!(o, "<h2>{}</h2>", id.h("Para o profissional preencher"));
    for campo in ["Posto e tarefa observada", "Duração, pausas e ritmo do trabalho", "O que os trabalhadores relataram", "Conclusão e medidas recomendadas", "Nome, registro profissional e data"] {
        let _ = write!(o, "<p>{}</p><div class=\"linha\"></div>", id.h(campo));
    }
    let _ = write!(o, "<h2>{}</h2><ul>", id.h("De onde vêm os números"));
    for f in [
        "RULA: McAtamney e Corlett, Applied Ergonomics 24(2), 1993, 91-99.",
        "REBA: Hignett e McAtamney, Applied Ergonomics 31, 2000, 201-205.",
        "OWAS: Karhu, Kansi e Kuorinka, Applied Ergonomics 8(4), 1977, 199-201.",
        "NIOSH: equação revisada de levantamento de cargas, conforme o manual técnico da OSHA, seção VII.",
        "Medidas do corpo: ANSUR II, NATICK/TR-15/007, 2014, militares dos Estados Unidos; confira com o público real.",
        "Quando uma parte conta como girada, aberta ou no fim do curso é critério do programa: 5°, 10° e três quartos do limite.",
    ] {
        let _ = write!(o, "<li>{}</li>", id.h(f));
    }
    let _ = write!(o, "</ul><p class=\"aviso\">{}</p></body></html>", id.h(AVISO));
    o
}

/// A série em tabela, para planilha: separador e vírgula do idioma.
pub fn tabela(m: &Manequim, id: &Idioma) -> String {
    let sep = if id.virgula { ";" } else { "," };
    let mut o = [(id.t)("Tempo (s)"), (id.t)("Índice de conforto"), "RULA".into(), "REBA".into()].join(sep);
    for g in Seg::TODOS {
        o.push_str(sep);
        o.push_str(&(id.t)(g.nome()));
    }
    o.push('\n');
    for q in animacao::serie(m, 120) {
        let mut l = vec![id.n(q.t, 3), id.n(q.indice, 1), q.rula.to_string(), q.reba.to_string()];
        l.extend(q.partes.iter().map(|c| (id.t)(match c {
            Cor::Neutra => "sem faixa",
            Cor::Verde => "verde",
            Cor::Amarela => "amarelo",
            Cor::Vermelha => "vermelho",
        })));
        o.push_str(&l.join(sep));
        o.push('\n');
    }
    o
}

#[cfg(test)]
mod testes {
    use super::super::medidas::{Percentil, Sexo};
    use super::*;
    use fenkra_core::Id;

    #[test]
    fn casco_de_um_quadrado_com_ponto_dentro() {
        let c = casco(vec![[0., 0.], [2., 0.], [1., 1.], [2., 2.], [0., 2.], [0., 0.]]);
        assert_eq!(c.len(), 4);
    }

    #[test]
    fn pagina_traz_o_aviso_as_notas_e_escapa_o_nome() {
        let mut m = Manequim::novo(Id(1), "Ana <b>".into(), Sexo::Feminino, Percentil::P50);
        m.assumir(Postura::prontas()[4].1);
        m.tarefa.carga = 12.;
        let id = Idioma { t: &|s: &str| s.to_string(), virgula: true };
        let h = pagina(&m, "Posto & linha", &id);
        assert_eq!(h.matches(AVISO).count(), 2);
        assert!(h.contains("Ana &lt;b&gt;") && !h.contains("Ana <b>") && h.contains("Posto &amp; linha"));
        for x in ["RULA", "REBA", "OWAS", "NIOSH", "class=\"cv\""] {
            assert!(h.contains(x), "{x}");
        }
        assert!(!h.contains("http"), "a página não busca nada na internet");
        assert!(!h.contains("NaN") && !h.contains("inf"));
        assert!(!h.contains("Tempo no vermelho"), "sem sequência, sem gráfico");
        // com dois quadros, entram o gráfico e a tabela no tempo
        m.animacao.guardar(0., Postura::prontas()[0].1, m.lugar);
        m.animacao.guardar(2., m.postura, m.lugar);
        assert!(pagina(&m, "", &id).contains("Tempo no vermelho"));
        let t = tabela(&m, &id);
        assert_eq!(t.lines().count(), 122, "cabeçalho e 121 instantes");
        assert_eq!(t.lines().nth(1).unwrap().split(';').count(), 18);
    }
}
