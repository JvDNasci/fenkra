// SPDX-License-Identifier: LGPL-2.1-or-later
//! Livro de camadas: o que vai para a bancada de laminação, em tabela, em página para imprimir e em DXF.
//!
//! No DXF e no desenho, x é a direção da fibra e a origem é o ponto da semente, o primeiro a encostar.

use crate::{notacao, zonas::Entrada, Resumo, P2};
use fenkra_dxf::{Anexo, Desenho, Entidade, Item, Unidade, Vertice};

/// Tradutor dos rótulos: recebe o texto em português.
pub type Tr<'a> = &'a dyn Fn(&str) -> String;

/// Tira pontos que não mudam a linha em mais de `tol`.
pub fn simplificar(p: &[P2], tol: f64) -> Vec<P2> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut fica = vec![false; p.len()];
    (fica[0], fica[p.len() - 1]) = (true, true);
    // laço fechado: começo e fim no mesmo lugar não definem reta, então o ponto mais longe parte em dois
    let mut pilha = vec![(0, p.len() - 1)];
    while let Some((a, b)) = pilha.pop() {
        let (pa, pb) = (p[a], p[b]);
        let (dx, dy) = (pb[0] - pa[0], pb[1] - pa[1]);
        let l = dx.hypot(dy);
        let dist = |q: P2| if l < 1e-9 { (q[0] - pa[0]).hypot(q[1] - pa[1]) } else { ((q[1] - pa[1]) * dx - (q[0] - pa[0]) * dy).abs() / l };
        let Some((k, d)) = (a + 1..b).map(|k| (k, dist(p[k]))).max_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
        if d > tol {
            fica[k] = true;
            pilha.extend([(a, k), (k, b)]);
        }
    }
    p.iter().zip(&fica).filter(|(_, f)| **f).map(|(q, _)| *q).collect()
}

fn caixa(l: &[Vec<P2>]) -> [f64; 4] {
    l.iter().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |c, p| [c[0].min(p[0]), c[1].min(p[1]), c[2].max(p[0]), c[3].max(p[1])])
}

/// DXF em mm de uma camada; `None` se ela não abriu na mesa. Camadas do arquivo: CONTORNO (corte), FIBRA
/// (seta da direção), SEMENTE e TEXTO.
pub fn dxf(e: &Entrada, r: &Resumo, camada: usize, tr: Tr) -> Option<String> {
    let c = e.camadas.get(camada)?;
    let l = r.camadas.get(camada)?.plano.as_ref().ok()?;
    let [x0, y0, x1, y1] = caixa(l);
    let mut d = Desenho { unidade: Unidade::Milimetro, ..Default::default() };
    for (n, cor) in [("CONTORNO", 7), ("FIBRA", 5), ("SEMENTE", 1), ("TEXTO", 3)] {
        d.camadas.push(fenkra_dxf::Camada::nova(n, cor, "CONTINUOUS"));
    }
    for p in l {
        let mut v = simplificar(p, 0.02);
        v.pop();
        d.itens.push(Item::novo("CONTORNO", Entidade::Polilinha { vertices: v.into_iter().map(|p| Vertice { p, bojo: 0. }).collect(), fechada: true }));
    }
    let h = ((x1 - x0).max(y1 - y0) / 40.).max(2.5);
    let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
    let (a, b) = ([cx - 5. * h, cy], [cx + 5. * h, cy]);
    for (p, q) in [(a, b), (b, [b[0] - h, b[1] + h / 2.]), (b, [b[0] - h, b[1] - h / 2.])] {
        d.itens.push(Item::novo("FIBRA", Entidade::Linha(p, q)));
    }
    for (p, q) in [([-h, 0.], [h, 0.]), ([0., -h], [0., h])] {
        d.itens.push(Item::novo("SEMENTE", Entidade::Linha(p, q)));
    }
    // na mesa, os fios foram abertos com a normal do molde para cima
    let texto = format!("{} | {} | {}° | {} {} | {}", c.nome, e.materiais[c.material].nome, num(c.angulo, 2), r.camadas[camada].vezes, tr("vez(es)"), tr("face que não encosta no molde"));
    d.itens.push(Item::novo("TEXTO", Entidade::Texto { pos: [x0, y1 + h], altura: h, angulo: 0., anexo: Anexo::Esquerda, texto }));
    Some(fenkra_dxf::gravar(&d))
}

/// Número com vírgula e sem zeros à toa.
fn num(v: f64, casas: usize) -> String {
    let t = format!("{v:.casas$}");
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { &t };
    if t == "-0" { "0".into() } else { t.replace('.', ",") }
}

const COLUNAS: [&str; 10] = ["Ordem", "Camada", "Material", "Ângulo (°)", "Contorno", "Espessura (mm)", "Área no molde (cm²)", "Área cortada (cm²)", "Massa (g)", "Cisalhamento (°)"];

/// Uma linha por camada da pilha inteira, na ordem de laminar.
pub fn linhas(e: &Entrada, r: &Resumo, contorno: &dyn Fn(Option<usize>) -> String) -> Vec<[String; 10]> {
    r.pilha
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (c, x) = (&e.camadas[p.base], &r.camadas[p.base]);
            let m = &e.materiais[c.material];
            [
                format!("{}", i + 1),
                c.nome.clone(),
                m.nome.clone(),
                num(c.angulo, 2),
                contorno(c.contorno),
                num(m.espessura, 3),
                num(x.area / 100., 2),
                if x.plano.is_ok() { num(x.area_plana / 100., 2) } else { "—".into() },
                num(x.massa / x.vezes.max(1) as f64, 2),
                if x.rede.is_some() { num(x.cisalhamento, 1) } else { "—".into() },
            ]
        })
        .collect()
}

/// Tabela para planilha: ponto e vírgula, vírgula decimal e marca de UTF-8.
pub fn csv(e: &Entrada, r: &Resumo, contorno: &dyn Fn(Option<usize>) -> String, tr: Tr) -> String {
    // aspas em tudo que pode quebrar a coluna; começo de fórmula vira texto
    let cel = |t: &str| {
        let t = if t.starts_with(['=', '+', '@']) || (t.starts_with('-') && t[1..].starts_with(|c: char| !c.is_ascii_digit())) { format!("'{t}") } else { t.to_string() };
        if t.contains([';', '"', '\n']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t }
    };
    let mut s = String::from("\u{feff}");
    s += &COLUNAS.map(|c| cel(&tr(c))).join(";");
    s += "\r\n";
    for l in linhas(e, r, contorno) {
        s += &l.map(|c| cel(&c)).join(";");
        s += "\r\n";
    }
    s
}

fn html(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Página para imprimir: resumo, zonas, tabela e uma figura por camada. Sem script e sem nada de fora.
pub fn pagina(titulo: &str, e: &Entrada, r: &Resumo, contorno: &dyn Fn(Option<usize>) -> String, tr: Tr) -> String {
    let t = |x: &str| html(&tr(x));
    let ang: Vec<f64> = e.camadas.iter().map(|c| c.angulo).collect();
    let mut s = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{0}</title><style>body{{font:14px sans-serif;margin:24px;max-width:1000px}}table{{border-collapse:collapse;margin:12px 0}}td,th{{border:1px solid #999;padding:4px 8px;text-align:left}}figure{{display:inline-block;margin:8px;break-inside:avoid;border:1px solid #999;padding:8px}}svg{{display:block}}.aviso{{border-left:4px solid #999;padding:6px 10px}}</style></head><body><h1>{0}</h1>",
        html(titulo)
    );
    s += &format!("<p>{} {} · {} {} · {} {} cm² · {} {} g</p>", t("Sequência"), html(&notacao(&ang, e.simetria)), r.pilha.len(), t("camadas"), t("área do molde"), num(r.area / 100., 2), t("massa"), num(r.massa, 1));
    s += &format!("<p class=\"aviso\">{}</p>", t("Estimativa para orientar o projeto. Não substitui a análise, os ensaios e a responsabilidade de um engenheiro."));
    s += &format!("<h2>{}</h2><table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>", t("Zonas"), t("Zona"), t("Camadas"), t("Espessura (mm)"), t("Área (cm²)"), t("Massa (g)"));
    for (i, z) in r.zonas.iter().enumerate() {
        s += &format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", i + 1, z.camadas.len(), num(z.espessura, 3), num(z.area / 100., 2), num(z.massa, 2));
    }
    s += &format!("</table><h2>{}</h2><p>{}</p><table><tr>", t("Ordem de laminação"), t("A camada 1 é a que encosta no molde."));
    for c in COLUNAS {
        s += &format!("<th>{}</th>", t(c));
    }
    s += "</tr>";
    for l in linhas(e, r, contorno) {
        s += "<tr>";
        l.iter().for_each(|c| s += &format!("<td>{}</td>", html(c)));
        s += "</tr>";
    }
    s += &format!("</table><h2>{}</h2><p>{}</p>", t("Moldes planos"), t("A seta é a direção da fibra. A cruz é o ponto que encosta primeiro. As figuras mostram a face que não encosta no molde. Corte pelo DXF, que está em escala."));
    for (c, x) in e.camadas.iter().zip(&r.camadas) {
        let Ok(l) = &x.plano else { continue };
        let [x0, y0, x1, y1] = caixa(l);
        let (w, h) = ((x1 - x0).max(1e-6), (y1 - y0).max(1e-6));
        let k = 280. / w.max(h);
        let pt = |p: P2| format!("{:.2},{:.2}", (p[0] - x0) * k + 6., (y1 - p[1]) * k + 6.);
        let mut d = String::new();
        for q in l {
            let q = simplificar(q, 0.2 / k);
            d += &format!("M{}Z", q.iter().map(|p| pt(*p)).collect::<Vec<_>>().join("L"));
        }
        let (cy, seta) = (h * k / 2. + 6., w * k / 2. + 6.);
        let [sx, sy] = [6. - x0 * k, y1 * k + 6.];
        s += &format!(
            "<figure><svg width=\"{:.0}\" height=\"{:.0}\"><path d=\"{d}\" fill=\"#eee\" fill-rule=\"evenodd\" stroke=\"#222\"/><path d=\"M{:.1},{cy:.1}h50m-8,-5l8,5l-8,5M{:.1},{sy:.1}h10M{sx:.1},{:.1}v10\" fill=\"none\" stroke=\"#222\" stroke-width=\"1.5\"/></svg><figcaption>{} · {}° · {}× · {} × {} mm</figcaption></figure>",
            w * k + 12.,
            h * k + 12.,
            seta - 25.,
            sx - 5.,
            sy - 5.,
            html(&c.nome),
            num(c.angulo, 2),
            x.vezes,
            num(w, 1),
            num(h, 1)
        );
    }
    s += "</body></html>";
    s
}
