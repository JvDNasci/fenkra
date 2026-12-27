// SPDX-License-Identifier: LGPL-2.1-or-later
//! Página HTML do estudo de barras: abre sozinha no navegador, sem internet, no claro e no escuro.

use super::{r3, vantagem, virgula, Estudo};
use fenkra_montagem::barras4::{self, Cinco, Posicao};
use fenkra_montagem::V3;
use std::fmt::Write;

const CSS: &str = "
:root{--f:#fff;--t:#191919;--s:#666;--g:#e7e7e7;--c:#257de0;--p:#f6f7f8}
@media(prefers-color-scheme:dark){:root{--f:#191919;--t:#efefef;--s:#9c9c9c;--g:#303030;--c:#4a90e6;--p:#222}}
*{box-sizing:border-box}
body{font:16px/1.55 system-ui,sans-serif;color:var(--t);background:var(--f);max-width:980px;margin:0 auto;padding:2rem 1rem 4rem}
h1{font-size:1.7rem;margin:0 0 .3rem}h2{font-size:1.2rem;margin:2.4rem 0 .4rem}h3{font-size:.95rem;margin:.2rem 0}
p{margin:.4rem 0;max-width:68ch}.s,small{color:var(--s)}
.n{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:.8rem;margin:1.2rem 0}
.n div{background:var(--p);border-radius:8px;padding:.7rem .9rem}.n b{display:block;font-size:1.5rem;font-weight:600}
.q{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr));gap:1.4rem}
svg{width:100%;height:auto;display:block}svg text{fill:var(--s);font-size:12px}
.g{stroke:var(--g);stroke-width:1}.l{fill:none;stroke:var(--c);stroke-width:2;stroke-linejoin:round}.h{fill:var(--c)}
.m{stroke:var(--s);stroke-width:1}.tr{fill:none;stroke:var(--s);stroke-width:1;stroke-dasharray:4 3;vector-effect:non-scaling-stroke}
.b{stroke:var(--t);stroke-width:5;stroke-linecap:round;vector-effect:non-scaling-stroke}.b2{stroke:var(--c)}.b0{stroke:var(--s);stroke-width:2;stroke-dasharray:2 5}
.pt{fill:var(--f);stroke:var(--t);stroke-width:2;vector-effect:non-scaling-stroke}
input[type=range]{width:100%;accent-color:var(--c)}
.r{overflow-x:auto}table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums;font-size:.92rem}
th,td{padding:.35rem .6rem;text-align:right;border-bottom:1px solid var(--g);white-space:nowrap}th{color:var(--s);font-weight:500}th:first-child,td:first-child{text-align:left}
details{margin-top:1.5rem}summary{cursor:pointer}
@media print{details{display:none}}";

const COMECO: &str = "<!DOCTYPE html>\n<html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">";

fn n(x: f64, casas: usize) -> String {
    virgula(x, casas)
}

fn cartao(o: &mut String, nome: &str, valor: &str) {
    let _ = write!(o, "<div><small>{nome}</small><b>{valor}</b></div>");
}

/// Intervalo com marcas redondas que contém `lo` e `hi`.
fn escala(lo: f64, hi: f64) -> (f64, f64, f64) {
    let vao = (hi - lo).max(1e-6);
    let p = 10f64.powf((vao / 4.).log10().floor());
    let passo = [1., 2., 2.5, 5., 10.].into_iter().map(|k| k * p).find(|k| vao / k <= 5.).unwrap_or(10. * p);
    ((lo / passo).floor() * passo, (hi / passo).ceil() * passo, passo)
}

/// Uma curva em função do ângulo de entrada. `None` interrompe a linha.
fn curva(titulo: &str, sub: &str, pts: &[(f64, Option<f64>)], casas: usize) -> String {
    let v: Vec<f64> = pts.iter().filter_map(|p| p.1).collect();
    let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    if v.is_empty() {
        return String::new();
    }
    let (lo, hi, passo) = escala(lo, hi);
    let hi = if hi > lo { hi } else { lo + passo };
    let (x, y) = (|a: f64| 46. + a / 360. * 404., |v: f64| 170. - (v - lo) / (hi - lo) * 150.);
    let mut o = format!("<div><h3>{titulo}</h3><small>{sub}</small><svg viewBox=\"0 0 460 200\" role=\"img\" aria-label=\"{titulo}\" class=\"cv\">");
    let casas = if passo < 1. { casas.max(1) } else { 0 };
    for i in 0..=((hi - lo) / passo).round() as usize {
        let k = lo + passo * i as f64;
        let _ = write!(o, "<line class=\"g\" x1=\"46\" x2=\"450\" y1=\"{0:.1}\" y2=\"{0:.1}\"/><text x=\"40\" y=\"{1:.1}\" text-anchor=\"end\">{2}</text>", y(k), y(k) + 4., n(k, casas));
    }
    for a in [0, 90, 180, 270, 360] {
        let _ = write!(o, "<text x=\"{:.1}\" y=\"190\" text-anchor=\"middle\">{a}°</text>", x(f64::from(a)));
    }
    let mut trecho = String::new();
    let mut fecha = |t: &mut String| {
        if !t.is_empty() {
            let _ = write!(o, "<polyline class=\"l\" points=\"{}\"/>", t.trim_end());
            t.clear();
        }
    };
    for (a, v) in pts {
        match v {
            Some(v) => {
                let _ = write!(trecho, "{:.1},{:.1} ", x(*a), y(*v));
            }
            None => fecha(&mut trecho),
        }
    }
    fecha(&mut trecho);
    o.push_str("<line class=\"m\" y1=\"20\" y2=\"170\" x1=\"46\" x2=\"46\"/></svg></div>");
    o
}

fn histograma(h: &[usize]) -> String {
    let maior = h.iter().copied().max().unwrap_or(0).max(1) as f64;
    let mut o = String::from("<svg viewBox=\"0 0 700 220\" role=\"img\" aria-label=\"Quantos mecanismos sorteados têm cada curso\"><line class=\"g\" x1=\"20\" x2=\"680\" y1=\"180\" y2=\"180\"/>");
    let w = 660. / h.len() as f64;
    for (i, q) in h.iter().enumerate() {
        let (x, a) = (20. + w * i as f64, *q as f64 / maior * 150.);
        let nome = format!("{} a {}°{}", i * 15, (i + 1) * 15, if i + 1 == h.len() { " ou mais" } else { "" });
        let _ = write!(o, "<g><title>{nome}: {q}</title><rect x=\"{x:.1}\" y=\"20\" width=\"{w:.1}\" height=\"160\" fill=\"transparent\"/>");
        if *q > 0 {
            let reto = (a - 3.).max(0.);
            let _ = write!(o, "<path class=\"h\" d=\"M{:.1} 180v-{reto:.1}q0-3 3-3h{:.1}q3 0 3 3v{reto:.1}z\"/>", x + 1., w - 8.);
        }
        let _ = write!(o, "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{q}</text><text x=\"{x:.1}\" y=\"198\" text-anchor=\"middle\">{}°</text></g>", x + w / 2., 172. - a, i * 15);
    }
    o.push_str("<text x=\"350\" y=\"216\" text-anchor=\"middle\">curso da saída</text></svg>");
    o
}

/// Do espaço para a folha: de frente no plano, isométrica com eixos cruzados.
fn folha(plano: bool, p: V3) -> [f64; 2] {
    if plano {
        [p[0], -p[1]]
    } else {
        [(p[0] - p[1]) * 0.866, -(p[2] + (p[0] + p[1]) * 0.5)]
    }
}

fn caminho(pts: impl Iterator<Item = [f64; 2]>) -> String {
    pts.map(|p| format!("{:.2},{:.2} ", p[0], p[1])).collect::<String>().trim_end().to_string()
}

/// Desenho com as trajetórias. As barras saem nas classes que o script move.
fn desenho(pontos: &[[f64; 2]], fixos: &[[f64; 2]], linhas: &[String], eixos: &[[[f64; 2]; 2]]) -> String {
    let todos = || pontos.iter().chain(fixos).chain(eixos.iter().flatten());
    let lim = |i: usize| todos().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[i]), b.max(p[i])));
    let ((x0, x1), (y0, y1)) = (lim(0), lim(1));
    let m = 0.08 * (x1 - x0).max(y1 - y0);
    let r = 0.018 * (x1 - x0).max(y1 - y0);
    let mut o = format!("<svg viewBox=\"{:.2} {:.2} {:.2} {:.2}\" style=\"max-height:26rem\" role=\"img\" aria-label=\"O mecanismo em movimento\">", x0 - m, y0 - m, x1 - x0 + 2. * m, y1 - y0 + 2. * m);
    for l in linhas {
        let _ = write!(o, "<polyline class=\"tr\" points=\"{l}\"/>");
    }
    for e in eixos {
        let _ = write!(o, "<line class=\"m\" vector-effect=\"non-scaling-stroke\" x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"/>", e[0][0], e[0][1], e[1][0], e[1][1]);
    }
    let (a, b) = (fixos[0], fixos[fixos.len() - 1]);
    let _ = write!(o, "<line class=\"b b0\" x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"/>", a[0], a[1], b[0], b[1]);
    o.push_str("<line class=\"b\" id=\"b1\"/><line class=\"b b2\" id=\"b2\"/><line class=\"b\" id=\"b3\"/>");
    for f in fixos {
        let _ = write!(o, "<circle class=\"pt\" cx=\"{:.2}\" cy=\"{:.2}\" r=\"{r:.2}\"/>", f[0], f[1]);
    }
    let _ = write!(o, "<circle class=\"pt\" id=\"pa\" r=\"{r:.2}\"/><circle class=\"pt\" id=\"pb\" r=\"{r:.2}\"/></svg>");
    o
}

const SCRIPT: &str = "
const g=document.getElementById('giro'),v=document.getElementById('valor');
const lin=(i,p,q)=>{const e=document.getElementById(i);e.setAttribute('x1',p[0]);e.setAttribute('y1',p[1]);e.setAttribute('x2',q[0]);e.setAttribute('y2',q[1])};
const cir=(i,p)=>{const e=document.getElementById(i);e.setAttribute('cx',p[0]);e.setAttribute('cy',p[1])};
const f=(x,c)=>x===null?'sem limite':x.toFixed(c).replace('.',',');
function por(i){const d=D[i];lin('b1',O,d);lin('b2',d,d.slice(2));lin('b3',Q,d.slice(2));cir('pa',d);cir('pb',d.slice(2));
v.textContent='entrada '+f(d[4],0)+'°, saída '+f(d[5],1)+'°, velocidade '+f(d[6],2)+', transmissão '+f(d[7],0)+'°, vantagem '+f(d[8],2);
document.querySelectorAll('.cv .m').forEach(m=>{const x=46+d[4]/360*404;m.setAttribute('x1',x);m.setAttribute('x2',x)})}
g.max=D.length-1;g.oninput=()=>por(+g.value);
document.querySelectorAll('.cv').forEach(s=>s.onpointermove=e=>{const r=s.getBoundingClientRect(),a=((e.clientX-r.left)/r.width*460-46)/404*360;
let m=0;D.forEach((d,i)=>{if(Math.abs(d[4]-a)<Math.abs(D[m][4]-a))m=i});g.value=m;por(m)});
por(0);";

fn numero(x: f64) -> String {
    format!("{}", r3(x))
}

pub(super) fn pagina(s: &Estudo) -> String {
    let e = &s.escolha;
    let q = e.quatro();
    let plano = e.plano();
    let bruta = q.curva(e.ramo, 180);
    let pos: Vec<&Posicao> = bruta.iter().flatten().collect();
    let v = &s.volta;
    let gr = |x: f64, c: usize| n(x.to_degrees(), c) + "°";
    let mut o = format!("{COMECO}<title>Mecanismo de quatro barras</title><style>{CSS}</style></head><body><h1>Mecanismo de quatro barras</h1>");
    let _ = write!(
        o,
        "<p>Manivela de <b>{} mm</b>, acoplador de <b>{} mm</b>, balancim de <b>{} mm</b> e base de <b>{} mm</b>{}.</p>",
        n(e.l[0], 2),
        n(e.l[1], 2),
        n(e.l[2], 2),
        n(e.l[3], 2),
        if plano { format!(". É do tipo {}", barras4::classe(e.l).nome()) } else { format!(", com {} entre os eixos", gr(e.torcao, 1)) }
    );
    o.push_str("<div class=\"n\">");
    cartao(&mut o, "Curso da saída", &gr(v.curso, 1));
    cartao(&mut o, "Pior transmissão", &gr(v.transmissao_min, 0));
    cartao(&mut o, "Tempo de ida ÷ volta", &n(v.razao_tempo, 2));
    cartao(&mut o, "Maior velocidade da saída", &format!("{}×", n(v.razao_max, 2)));
    o.push_str("</div>");
    for l in &s.leitura {
        let _ = write!(o, "<p>{l}</p>");
    }

    let f = |p: V3| folha(plano, p);
    let (o2, o4) = (f(q.entrada.centro), f(q.saida.centro));
    let meio = |p: &Posicao| f([0, 1, 2].map(|i| (p.a[i] + p.b[i]) / 2.));
    let pts: Vec<[f64; 2]> = pos.iter().flat_map(|p| [f(p.a), f(p.b), meio(p)]).collect();
    let linhas = vec![caminho(pos.iter().map(|p| f(p.a))), caminho(pos.iter().map(|p| f(p.b))), caminho(pos.iter().map(|p| meio(p)))];
    let eixos: Vec<[[f64; 2]; 2]> = if plano {
        vec![]
    } else {
        [q.entrada, q.saida].iter().map(|b| [-0.35, 0.35].map(|k| f([0, 1, 2].map(|i| b.centro[i] + b.eixo[i] * k * b.braco())))).collect()
    };
    let _ = write!(o, "<h2>Veja mexer</h2><p class=\"s\">Arraste o controle ou passe o mouse sobre os gráficos. As linhas tracejadas são o caminho das duas pontas e do meio do acoplador{}.</p>", if plano { "" } else { "; as linhas finas nos apoios são os eixos" });
    o.push_str(&desenho(&pts, &[o2, o4], &linhas, &eixos));
    o.push_str("<input type=\"range\" id=\"giro\" min=\"0\" value=\"0\" aria-label=\"Ângulo da manivela\"><p id=\"valor\" class=\"s\"></p><h2>Ao longo da volta</h2><div class=\"q\">");
    let serie = |g: &dyn Fn(&Posicao) -> Option<f64>| -> Vec<(f64, Option<f64>)> { bruta.iter().enumerate().map(|(i, p)| (i as f64 * 2., p.as_ref().and_then(g))).collect() };
    o.push_str(&curva("Ângulo da saída", "graus", &serie(&|p| Some(p.saida.to_degrees())), 0));
    o.push_str(&curva("Velocidade da saída", "para 1 da entrada; no zero ela muda de sentido", &serie(&|p| Some(p.razao).filter(|x| x.abs() < 1e3)), 2));
    o.push_str(&curva("Ângulo de transmissão", "graus; 90° empurra em cheio, perto de 0° trava", &serie(&|p| Some(p.transmissao.to_degrees())), 0));
    o.push_str(&curva("Vantagem mecânica", "torque que sai para 1 que entra, sem atrito; cortada em 10", &serie(&|p| vantagem(p).filter(|x| x.abs() <= 10.)), 1));
    o.push_str("</div>");

    if let Some((_, t, base)) = &s.estatistica {
        let _ = write!(
            o,
            "<h2>De onde saíram as medidas</h2><p>O programa sorteou {} combinações de barras. Em {} delas as barras se alcançam em alguma posição, {} dão a volta inteira e {} dessas ainda passam na transmissão pedida. O gráfico mostra o curso das saídas que vão e voltam.</p>",
            t.sorteadas, t.fecham, t.inteiras, t.boas
        );
        o.push_str(&histograma(&t.histograma));
        o.push_str("<div class=\"r\"><table><tr><th>Proposta</th><th>Manivela</th><th>Acoplador</th><th>Balancim</th><th>Curso</th><th>Pior transmissão</th><th>Ida ÷ volta</th></tr>");
        for (i, c) in t.propostas.iter().enumerate() {
            let _ = write!(o, "<tr><td>{}</td>", i + 1);
            for b in c.barras {
                let _ = write!(o, "<td>{} mm</td>", n(b * base, 1));
            }
            let _ = write!(o, "<td>{}</td><td>{}</td><td>{}</td></tr>", gr(c.volta.curso, 1), gr(c.volta.transmissao_min, 0), n(c.volta.razao_tempo, 2));
        }
        o.push_str("</table></div>");
    }
    let c = &s.curso_fabricado;
    let _ = write!(o, "<h2>Quanto a fabricação muda o resultado</h2><p>Com cada barra saindo até {} mm maior ou menor, o curso fica entre {}° e {}° (média de {}°).", n(s.tolerancia, 2), n(c.min, 2), n(c.max, 2), n(c.media, 2));
    if let Some(x) = &s.erro {
        let _ = write!(o, " Na pior posição da volta, a saída erra {}° em média e {}° no pior caso sorteado.", n(x.media, 2), n(x.max, 2));
    }
    o.push_str(" A folga entre pino e furo soma-se a isto.</p><details><summary>Tabela da volta</summary><div class=\"r\"><table><tr><th>Entrada</th><th>Saída</th><th>Velocidade</th><th>Transmissão</th><th>Vantagem</th></tr>");
    for p in pos.iter().step_by(5) {
        let _ = write!(o, "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", gr(p.entrada, 0), gr(p.saida, 1), n(p.razao, 3), gr(p.transmissao, 1), vantagem(p).map_or_else(|| "sem limite".into(), |v| n(v, 2)));
    }
    o.push_str("</table></div></details>");
    let par = |p: [f64; 2]| format!("[{},{}]", numero(p[0]), numero(p[1]));
    let dados: Vec<String> = pos
        .iter()
        .map(|p| {
            let (a, b) = (f(p.a), f(p.b));
            let k = [a[0], a[1], b[0], b[1], p.entrada.to_degrees(), p.saida.to_degrees(), p.razao.clamp(-1e6, 1e6), p.transmissao.to_degrees()].map(numero).join(",");
            format!("[{k},{}]", vantagem(p).map_or_else(|| "null".into(), numero))
        })
        .collect();
    let _ = writeln!(o, "<script>const O={},Q={},D=[{}];{SCRIPT}</script></body></html>", par(o2), par(o4), dados.join(","));
    o
}

pub(super) fn pagina_cinco(c: &Cinco, ramo: bool, pts: &[[f64; 2]], fecha: f64) -> String {
    let l = c.0;
    let mut o = format!("{COMECO}<title>Mecanismo de cinco barras</title><style>{CSS}</style></head><body><h1>Mecanismo de cinco barras</h1>");
    let _ = write!(
        o,
        "<p>Manivelas de <b>{} mm</b> e <b>{} mm</b>, barras de <b>{} mm</b> e <b>{} mm</b>, base de <b>{} mm</b>. A ponta comum vai aonde as duas manivelas mandarem.</p><div class=\"n\">",
        n(l[0], 2),
        n(l[3], 2),
        n(l[1], 2),
        n(l[2], 2),
        n(l[4], 2)
    );
    cartao(&mut o, "Posições que fecham", &format!("{}%", n(fecha * 100., 0)));
    let lim = |i: usize| pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[i]), b.max(p[i])));
    let ((x0, x1), (y0, y1)) = (lim(0), lim(1));
    cartao(&mut o, "Alcance da ponta", &format!("{} × {} mm", n(x1 - x0, 0), n(y1 - y0, 0)));
    o.push_str("</div><h2>Aonde a ponta chega</h2><p class=\"s\">Cada ponto é uma combinação das duas manivelas. As barras estão desenhadas numa delas.</p>");
    let (gx, gy) = (0.05 * (x1 - x0).max(l[4]), 0.05 * (y1 - y0).max(l[4]));
    let topo = -(y1.max(l[0]).max(l[3])) - gy;
    let _ = write!(o, "<svg viewBox=\"{:.2} {:.2} {:.2} {:.2}\" style=\"max-height:30rem\" role=\"img\" aria-label=\"Alcance da ponta\">", x0.min(0.) - gx, topo, x1.max(l[4]) - x0.min(0.) + 2. * gx, -y0.min(0.) + gy - topo);
    let r = 0.004 * (x1 - x0).max(l[4]);
    for p in pts {
        let _ = write!(o, "<circle class=\"h\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r:.2}\"/>", p[0], -p[1]);
    }
    for t in [90f64, 70., 110., 50., 130.] {
        let (a, b) = (t.to_radians(), (180. - t).to_radians());
        if let Some(p) = c.ponta(a, b, ramo) {
            let v = [[0., 0.], [l[0] * a.cos(), l[0] * a.sin()], p, [l[4] + l[3] * b.cos(), l[3] * b.sin()], [l[4], 0.]].map(|p| [p[0], -p[1]]);
            for s in v.windows(2) {
                let _ = write!(o, "<line class=\"b\" x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\"/>", s[0][0], s[0][1], s[1][0], s[1][1]);
            }
            for p in v {
                let _ = write!(o, "<circle class=\"pt\" cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\"/>", p[0], p[1], 3. * r);
            }
            break;
        }
    }
    o.push_str("</svg></body></html>\n");
    o
}
