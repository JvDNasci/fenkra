// SPDX-License-Identifier: LGPL-2.1-or-later
//! B193: alvos do fator de segurança e o relatório da simulação, uma página única para abrir no navegador
//! e imprimir. Sem script e sem nada de fora.

use crate::i18n::tr;
use crate::sup_analise::rampa;
use fenkra_simulacao::Resultado;
use std::fmt::Write;

/// Alvos sugeridos enquanto a pessoa não escolhe os dela. Não são de norma.
pub(crate) const ALVO: [f64; 2] = [1.5, 3.];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Nivel {
    Escoa,
    Insuficiente,
    Atende,
    Folgada,
}

pub(crate) fn nivel(fs: f64, alvo: [f64; 2]) -> Nivel {
    // NaN cai no pior caso
    if fs.is_nan() || fs < 1. {
        Nivel::Escoa
    } else if fs < alvo[0] {
        Nivel::Insuficiente
    } else if fs <= alvo[1] {
        Nivel::Atende
    } else {
        Nivel::Folgada
    }
}

impl Nivel {
    pub fn frase(self) -> &'static str {
        match self {
            Nivel::Escoa => "O material escoa no ponto mais carregado: a peça entorta de vez ali.",
            Nivel::Insuficiente => "Insuficiente: abaixo do mínimo pedido.",
            Nivel::Atende => "Atende: entre o mínimo e o máximo pedidos.",
            Nivel::Folgada => "Muito forte: acima do máximo pedido. Dá para tirar material.",
        }
    }
}

pub(crate) struct Figura {
    pub titulo: String,
    pub png: Vec<u8>,
    pub marcas: [String; 5],
}

/// Tudo já em texto, no idioma da tela: a página só arruma.
#[derive(Default)]
pub(crate) struct Relatorio {
    pub peca: String,
    pub estudo: String,
    /// identidade do modelo calculado
    pub identidade: u64,
    pub fator: String,
    pub veredito: String,
    pub avisos: Vec<String>,
    pub material: Vec<[String; 2]>,
    pub condicoes: Vec<[String; 2]>,
    pub malha: Vec<[String; 2]>,
    pub resultados: Vec<[String; 2]>,
    pub refino: Vec<[String; 4]>,
    pub conselho: String,
    pub figuras: Vec<Figura>,
    /// cores da legenda, do começo ao fim da escala
    pub cores: [[u8; 3]; 4],
    pub pontos: Vec<[String; 5]>,
    /// título, unidade e a reta entre os dois últimos pontos
    pub reta: Option<(String, Vec<(f64, Option<f64>)>)>,
}

fn html(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const ESTILO: &str = "body{font:14px/1.45 sans-serif;margin:24px auto;max-width:960px;padding:0 16px;color:#1c1c1c;background:#fff}h1{font-size:22px}h2{font-size:17px;margin-top:24px}table{border-collapse:collapse;margin:8px 0}td,th{border:1px solid #999;padding:4px 8px;text-align:left}figure{margin:12px 0;break-inside:avoid}img{max-width:100%;border:1px solid #999}.aviso{border-left:4px solid #555;padding:6px 10px;margin:8px 0}.leg{height:12px;max-width:600px;-webkit-print-color-adjust:exact;print-color-adjust:exact}.marcas{display:flex;justify-content:space-between;max-width:600px;font-size:12px}";

/// A página inteira.
pub(crate) fn pagina(r: &Relatorio) -> String {
    let t = |x: &str| html(tr(x));
    let titulo = format!("{} - {}", html(&r.peca), t("Relatório da simulação"));
    let mut s = format!("<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\"><title>{titulo}</title><style>{ESTILO}</style></head><body><h1>{titulo}</h1>", if crate::i18n::english() { "en" } else { "pt-BR" });
    let tabela = |s: &mut String, linhas: &[[String; 2]]| {
        *s += "<table>";
        for [a, b] in linhas {
            let _ = write!(s, "<tr><th>{}</th><td>{}</td></tr>", html(a), html(b));
        }
        *s += "</table>";
    };
    let _ = write!(s, "<p>{} · {} {:016x}</p>", html(&r.estudo), t("identidade do modelo"), r.identidade);
    let _ = write!(s, "<p class=\"aviso\"><b>{}</b> {}</p>", t("Estimativa para orientar o projeto. Não substitui a análise e a responsabilidade de um engenheiro."), t("Vale para uma peça só, com deformação pequena e carga parada. O fator de segurança não conta vibração, calor, flambagem nem fadiga: confira cada um na seção dele. Não há impacto, contato entre peças nem solda."));
    let _ = write!(s, "<h2>{} {}</h2><p>{}</p>", t("Fator de segurança"), html(&r.fator), html(&r.veredito));
    for a in &r.avisos {
        let _ = write!(s, "<p class=\"aviso\">{}</p>", html(a));
    }
    tabela(&mut s, &r.resultados);
    let cores = r.cores.map(|[r, g, b]| format!("rgb({r},{g},{b})")).join(",");
    for f in &r.figuras {
        let _ = write!(s, "<figure><figcaption>{0}</figcaption><img alt=\"{0}\" src=\"data:image/png;base64,{1}\"><div class=\"leg\" style=\"background:linear-gradient(90deg,{cores})\"></div><div class=\"marcas\">", html(&f.titulo), fenkra_pacote::base64(&f.png));
        for m in &f.marcas {
            let _ = write!(s, "<span>{}</span>", html(m));
        }
        s += "</div></figure>";
    }
    let _ = write!(s, "<h2>{}</h2>", t("Material"));
    tabela(&mut s, &r.material);
    let _ = write!(s, "<h2>{}</h2>", t("Fixações e cargas"));
    tabela(&mut s, &r.condicoes);
    let _ = write!(s, "<h2>{}</h2>", t("Malha"));
    tabela(&mut s, &r.malha);
    let _ = write!(s, "<h2>{}</h2><table><tr>", t("O resultado mudou com a malha?"));
    for c in ["Elemento", "Maior tensão", "Longe do apoio", "Maior deslocamento"] {
        let _ = write!(s, "<th>{}</th>", t(c));
    }
    s += "</tr>";
    for l in &r.refino {
        s += "<tr>";
        for c in l {
            let _ = write!(s, "<td>{}</td>", html(c));
        }
        s += "</tr>";
    }
    let _ = write!(s, "</table><p>{}</p>", html(&r.conselho));
    if !r.pontos.is_empty() {
        let _ = write!(s, "<h2>{}</h2><table><tr>", t("Pontos de leitura"));
        for c in ["Ponto", "Posição (mm)", "Tensão (MPa)", "Deslocamento (mm)", "Fator de segurança"] {
            let _ = write!(s, "<th>{}</th>", t(c));
        }
        s += "</tr>";
        for l in &r.pontos {
            s += "<tr>";
            for c in l {
                let _ = write!(s, "<td>{}</td>", html(c));
            }
            s += "</tr>";
        }
        s += "</table>";
    }
    if let Some((titulo, v)) = &r.reta {
        let _ = write!(s, "<figure><figcaption>{}</figcaption>{}</figure>", html(titulo), svg_da_reta(v));
    }
    s += "</body></html>";
    s
}

/// Gráfico da reta, 600 × 160. Onde não há leitura, a linha falha.
fn svg_da_reta(v: &[(f64, Option<f64>)]) -> String {
    let total = v.last().map_or(1., |x| x.0).max(1e-9);
    let topo = v.iter().filter_map(|x| x.1).fold(0., f64::max).max(1e-12);
    let mut d = String::new();
    let mut solta = true;
    for (x, y) in v {
        match y {
            Some(y) => {
                let _ = write!(d, "{}{:.1},{:.1}", if solta { 'M' } else { 'L' }, 40. + 540. * x / total, 140. - 120. * y / topo);
                solta = false;
            }
            None => solta = true,
        }
    }
    let n = |v: f64| html(&crate::simulacao_ui::n3(v));
    format!("<svg width=\"600\" height=\"165\" viewBox=\"0 0 600 165\"><path d=\"M40,20V140H580\" fill=\"none\" stroke=\"#777\"/><path d=\"{d}\" fill=\"none\" stroke=\"#111\" stroke-width=\"2\"/><g font-size=\"12\" font-family=\"sans-serif\"><text x=\"36\" y=\"24\" text-anchor=\"end\">{}</text><text x=\"36\" y=\"144\" text-anchor=\"end\">0</text><text x=\"580\" y=\"158\" text-anchor=\"end\">{} mm</text></g></svg>", n(topo), n(total))
}

/// Vista isométrica da peça sem deformar, pintada pela posição de cada vértice na escala (0 a 1), em PNG.
pub(crate) fn figura(r: &Resultado, posicao: &dyn Fn(usize) -> f32, pal: &[[f32; 3]; 4], larg: u32, alt: u32) -> Result<Vec<u8>, String> {
    // olho em (1, −1, 0,8); o eixo Z da peça fica para cima
    let k = (1f32 + 1. + 0.64).sqrt();
    let q = std::f32::consts::FRAC_1_SQRT_2;
    let olho = [1. / k, -1. / k, 0.8 / k];
    let dir = [q, q, 0.];
    let cima = [-0.8 * q / k, 0.8 * q / k, 2. * q / k];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let v: Vec<[f32; 3]> = r.pos.iter().map(|p| [dot(*p, dir), dot(*p, cima), dot(*p, olho)]).collect();
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in &v {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let (w, h) = (larg as f32, alt as f32);
    let esc = ((w - 40.) / (hi[0] - lo[0]).max(1e-6)).min((h - 40.) / (hi[1] - lo[1]).max(1e-6));
    let tela = |p: [f32; 3]| [w / 2. + (p[0] - (lo[0] + hi[0]) / 2.) * esc, h / 2. - (p[1] - (lo[1] + hi[1]) / 2.) * esc, p[2]];
    let mut img = image::RgbImage::from_pixel(larg, alt, image::Rgb([255; 3]));
    let mut fundo = vec![f32::MIN; (larg * alt) as usize];
    for t in &r.tri {
        let i = t.map(|x| x as usize);
        let p = i.map(|x| tela(v[x]));
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-9 {
            continue;
        }
        let faixa = |k: usize, max: u32| {
            let a = p.iter().map(|q| q[k]).fold(f32::MAX, f32::min).floor().max(0.) as u32;
            let b = p.iter().map(|q| q[k]).fold(f32::MIN, f32::max).ceil().max(0.) as u32;
            a..(b + 1).min(max)
        };
        let val = i.map(posicao);
        let luz = i.map(|x| 0.55 + 0.45 * dot(r.nrm[x], olho).max(0.));
        for y in faixa(1, alt) {
            for x in faixa(0, larg) {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let lado = |a: [f32; 3], b: [f32; 3]| ((b[0] - a[0]) * (cy - a[1]) - (cx - a[0]) * (b[1] - a[1])) / area;
                let b = [lado(p[1], p[2]), lado(p[2], p[0]), lado(p[0], p[1])];
                if b.iter().any(|v| *v < -1e-4) {
                    continue;
                }
                let mistura = |v: [f32; 3]| dot(b, v);
                let z = mistura([p[0][2], p[1][2], p[2][2]]);
                let em = (y * larg + x) as usize;
                if z > fundo[em] {
                    fundo[em] = z;
                    let cor = rampa(pal, mistura(val)).map(|c| (c * mistura(luz) * 255.).clamp(0., 255.) as u8);
                    img.put_pixel(x, y, image::Rgb(cor));
                }
            }
        }
    }
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn niveis_do_fator() {
        let a = [1.5, 3.];
        assert_eq!([0.9, 1.2, 1.5, 3., 3.1, f64::NAN].map(|f| nivel(f, a)), [Nivel::Escoa, Nivel::Insuficiente, Nivel::Atende, Nivel::Atende, Nivel::Folgada, Nivel::Escoa]);
    }

    #[test]
    fn pagina_traz_tudo_escapado() {
        let r = Relatorio {
            peca: "Suporte <A&B>".into(),
            fator: "2,1".into(),
            veredito: tr(Nivel::Atende.frase()).into(),
            avisos: vec!["pico no canto".into()],
            condicoes: vec![["Fixação 1".into(), "1 face".into()]],
            malha: vec![["elementos".into(), "4321".into()]],
            figuras: vec![Figura { titulo: "Tensão".into(), png: vec![1, 2, 3], marcas: ["0", "1", "2", "3", "4"].map(String::from) }],
            pontos: vec![["1", "0; 0; 0", "20", "0,1", "10"].map(String::from)],
            reta: Some(("reta".into(), vec![(0., Some(1.)), (1., None), (2., Some(2.)), (3., Some(1.))])),
            ..Default::default()
        };
        let p = pagina(&r);
        assert!(p.contains("Suporte &lt;A&amp;B&gt;") && !p.contains("<A&B>"));
        for x in ["pico no canto", "Fixação 1", "4321", "base64,AQID", "0; 0; 0"] {
            assert!(p.contains(x), "{x}");
        }
        assert!(p.contains(&html(tr("Estimativa para orientar o projeto. Não substitui a análise e a responsabilidade de um engenheiro."))));
        // a reta falha onde não há leitura: dois começos de traço
        let d = svg_da_reta(&r.reta.as_ref().unwrap().1);
        assert_eq!(d.split("<path").nth(2).unwrap().matches('M').count(), 2, "{d}");
    }

    /// Quadrado de 10 mm em Z = 0, visto de cima e de lado: pinta o meio da figura e deixa o canto branco.
    #[test]
    fn figura_pinta_a_peca() {
        let r = Resultado { pos: vec![[0., 0., 0.], [10., 0., 0.], [10., 10., 0.], [0., 10., 0.]], nrm: vec![[0., 0., 1.]; 4], tri: vec![[0, 1, 2], [0, 2, 3]], ..Default::default() };
        let pal = [[1., 0., 0.]; 4];
        let png = figura(&r, &|_| 0.5, &pal, 120, 80).unwrap();
        let i = image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(i.dimensions(), (120, 80));
        let c = i.get_pixel(60, 40).0;
        assert!(c[0] > 150 && c[1] == 0, "{c:?}");
        assert_eq!(i.get_pixel(1, 1).0, [255; 3]);
    }
}
