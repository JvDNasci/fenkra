// SPDX-License-Identifier: LGPL-2.1-or-later
//! Instruções de montagem numa página para ler e imprimir (B124, etapa 1).
//!
//! Como funciona:
//! 1. o pacote da montagem é gerado uma vez, sem análise nem capturas: dele saem as malhas de cada
//!    componente, já no lugar;
//! 2. cada passo vira uma figura desenhada aqui mesmo, sem placa de vídeo: o que já está montado em
//!    cinza, as peças do passo em destaque e afastadas pela explosão, o que vem depois fora da figura;
//! 3. por cima da imagem vão, em vetor, os caminhos da explosão e os balões com o número do item;
//! 4. a página leva tudo dentro (imagens em base64, estilo próprio) e nenhum script. Todo texto da
//!    pessoa passa por [`escapar`].

use crate::miniatura::{cross, dot, malhas, norm, sub, MalhaDoNo};
use crate::{Opcoes, CANCELADO};
use fenkra_core::trabalho::Controle;
use fenkra_core::Id;
use fenkra_montagem::bom::{bom, BomLevel, BomRow};
use fenkra_montagem::display::Cam;
use fenkra_montagem::instrucoes::AvisoInstrucao;
use fenkra_montagem::Assembly;
use std::collections::HashMap;
use std::path::Path;

type V3 = [f64; 3];

/// Tamanho da figura em pixels: 3:2, nítida na largura de uma folha A4.
const LARGURA: usize = 1200;
const ALTURA: usize = 800;
/// Abertura vertical da câmera, a mesma da vista 3D do programa.
const ABERTURA: f64 = 0.6;
/// Vista de quem não guardou uma: isométrica do programa.
const PADRAO: Cam = Cam { target: [0.; 3], yaw: -0.785, pitch: 0.6, dist: 1., ortho: true };

/// Textos fixos da página, no idioma da interface.
#[derive(Clone, Debug)]
pub struct Rotulos {
    /// código do idioma no `<html lang>`
    pub idioma: String,
    pub instrucoes: String,
    pub passo: String,
    pub item: String,
    pub peca: String,
    pub pn: String,
    pub quantidade: String,
    pub lista: String,
    pub conferir: String,
    pub fora: String,
    pub sumiu: String,
    pub repetida: String,
    pub sem_pecas: String,
    pub sem_explosao: String,
    pub sem_figura: String,
}

impl Default for Rotulos {
    fn default() -> Self {
        let s = String::from;
        Rotulos {
            idioma: s("pt-BR"),
            instrucoes: s("Instruções de montagem"),
            passo: s("Passo"),
            item: s("Item"),
            peca: s("Peça"),
            pn: s("PN"),
            quantidade: s("Qtd."),
            lista: s("Todas as peças"),
            conferir: s("Confira antes de usar"),
            fora: s("Peças que não estão em nenhum passo"),
            sumiu: s("peça que não está mais na montagem"),
            repetida: s("peça em mais de um passo"),
            sem_pecas: s("nenhuma peça neste passo"),
            sem_explosao: s("explosão que não existe mais"),
            sem_figura: s("Sem figura: nenhuma peça visível neste passo."),
        }
    }
}

/// Texto seguro para o HTML, dentro de elemento ou de atributo entre aspas.
pub fn escapar(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&#39;"),
            // caractere de controle não aparece e pode confundir quem lê a página
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => s.push(c),
        }
    }
    s
}

/// Aviso das instruções numa frase.
pub fn texto_do_aviso(a: &Assembly, v: &AvisoInstrucao, r: &Rotulos) -> String {
    let passo = |i: &usize| {
        let nome = a.instrucoes.passos.get(*i).map(|p| p.nome.as_str()).unwrap_or_default();
        format!("{} {}{}{nome}", r.passo, i + 1, if nome.is_empty() { "" } else { " · " })
    };
    match v {
        AvisoInstrucao::ForaDosPassos(c) => format!("{}: {}", r.fora, c.iter().map(|c| a.name_of(*c)).collect::<Vec<_>>().join(", ")),
        AvisoInstrucao::Sumiu { passo: i, nome } => format!("{}: {}: {nome}", passo(i), r.sumiu),
        AvisoInstrucao::Repetida { comp, passos } => format!("{}: {}: {}", passo(&passos.1), r.repetida, a.name_of(*comp)),
        AvisoInstrucao::SemPecas { passo: i } => format!("{}: {}", passo(i), r.sem_pecas),
        AvisoInstrucao::ExplosaoInexistente { passo: i, nome } => format!("{}: {}: {nome}", passo(i), r.sem_explosao),
    }
}

/// Malhas de cada componente da montagem, no lugar.
struct Cena {
    pecas: HashMap<Id, Vec<MalhaDoNo>>,
}

impl Cena {
    fn de(cena: &[u8]) -> Result<Self, String> {
        let mut pecas: HashMap<Id, Vec<MalhaDoNo>> = HashMap::new();
        for m in malhas(cena)? {
            // o primeiro trecho do id é o nó desta montagem; o resto é o que há dentro dele
            let topo = m.id.split('/').next().and_then(|t| t.strip_prefix('n')).and_then(|t| t.parse().ok());
            if let Some(id) = topo {
                pecas.entry(Id(id)).or_default().push(m);
            }
        }
        Ok(Cena { pecas })
    }

    /// Centro de cada componente: a média dos pontos, como a explosão calcula na vista 3D.
    fn centros(&self) -> HashMap<Id, V3> {
        let media = |v: &Vec<MalhaDoNo>| {
            let n = v.iter().map(|m| m.pontos.len()).sum::<usize>().max(1) as f64;
            [0, 1, 2].map(|k| v.iter().flat_map(|m| &m.pontos).map(|p| p[k]).sum::<f64>() / n)
        };
        self.pecas.iter().map(|(id, v)| (*id, media(v))).collect()
    }
}

/// O que aparece na figura.
struct Camada {
    id: Id,
    destaque: bool,
    deslocamento: V3,
}

struct Projecao {
    alvo: V3,
    olho: V3,
    direita: V3,
    cima: V3,
    /// do alvo para quem olha
    fundo: V3,
    dist: f64,
    escala: f64,
    ortho: bool,
    meio: [f64; 2],
}

impl Projecao {
    fn nova(c: &Cam, w: usize, h: usize) -> Self {
        let (sy, cy, sp, cp) = (c.yaw.sin(), c.yaw.cos(), c.pitch.sin(), c.pitch.cos());
        let fundo = [cp * cy, cp * sy, sp];
        let cima = [-sp * cy, -sp * sy, cp];
        let dist = c.dist.max(1e-6);
        // meia altura no plano do alvo = dist × tan(abertura/2); no perspectivo, a escala é por distância
        let k = h as f64 / 2. / (ABERTURA / 2.).tan();
        Projecao {
            alvo: c.target,
            olho: [0, 1, 2].map(|i| c.target[i] + dist * fundo[i]),
            direita: norm(cross(cima, fundo)),
            cima,
            fundo,
            dist,
            escala: if c.ortho { k / dist } else { k },
            ortho: c.ortho,
            meio: [w as f64 / 2., h as f64 / 2.],
        }
    }

    /// (x, y, proximidade) na tela; `None` atrás de quem olha.
    fn ponto(&self, p: V3) -> Option<V3> {
        let d = sub(p, if self.ortho { self.alvo } else { self.olho });
        let (x, y, z) = (dot(d, self.direita), dot(d, self.cima), dot(d, self.fundo));
        let k = if self.ortho {
            self.escala
        } else if -z > self.dist * 0.01 {
            self.escala / -z
        } else {
            return None;
        };
        // no perspectivo, 1/z é o que varia em linha reta na tela
        Some([self.meio[0] + x * k, self.meio[1] - y * k, if self.ortho { z } else { -1. / z }])
    }
}

/// Câmera que enquadra as camadas a partir da direção padrão.
fn enquadrar(cena: &Cena, camadas: &[Camada]) -> Cam {
    let p = Projecao::nova(&PADRAO, LARGURA, ALTURA);
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for c in camadas {
        for q in cena.pecas.get(&c.id).into_iter().flatten().flat_map(|m| &m.pontos) {
            let q = [0, 1, 2].map(|k| q[k] + c.deslocamento[k]);
            for (k, eixo) in [p.direita, p.cima, p.fundo].iter().enumerate() {
                let v = dot(q, *eixo);
                (lo[k], hi[k]) = (lo[k].min(v), hi[k].max(v));
            }
        }
    }
    if lo[0] > hi[0] {
        return PADRAO;
    }
    let m = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.);
    let alvo = [0, 1, 2].map(|i| p.direita[i] * m[0] + p.cima[i] * m[1] + p.fundo[i] * m[2]);
    // folga dos lados para os balões
    let meia = ((hi[1] - lo[1]) / 2. * 1.15).max((hi[0] - lo[0]) / 2. * ALTURA as f64 / LARGURA as f64 * 1.35).max(1e-3);
    Cam { target: alvo, dist: meia / (ABERTURA / 2.).tan(), ..PADRAO }
}

/// Figura pronta: PNG e onde cada camada aparece.
struct Figura {
    png: Vec<u8>,
    /// ponto visível de cada camada, o mais perto do meio dela, em pixels
    ancoras: Vec<Option<[f64; 2]>>,
    proj: Projecao,
}

const CLARO: V3 = [205., 210., 216.];
const DESTAQUE: V3 = [92., 170., 235.];
const TRACO: V3 = [38., 48., 60.];

fn desenhar(cena: &Cena, camadas: &[Camada], cam: &Cam) -> Result<Figura, String> {
    // grade 2× maior, reduzida pela média no fim
    let (w, h) = (LARGURA * 2, ALTURA * 2);
    let proj = Projecao::nova(cam, w, h);
    let luz = norm([0, 1, 2].map(|i| proj.fundo[i] + 0.5 * proj.cima[i] - 0.35 * proj.direita[i]));
    let mut prof = vec![f64::MIN; w * h];
    let mut dono = vec![u32::MAX; w * h];
    let mut normal = vec![[0f32; 3]; w * h];
    for (ci, c) in camadas.iter().enumerate() {
        for m in cena.pecas.get(&c.id).into_iter().flatten() {
            let mundo: Vec<V3> = m.pontos.iter().map(|p| [0, 1, 2].map(|k| p[k] + c.deslocamento[k])).collect();
            let tela: Vec<Option<V3>> = mundo.iter().map(|p| proj.ponto(*p)).collect();
            for t in m.indices.chunks_exact(3) {
                let [i, j, k] = [t[0] as usize, t[1] as usize, t[2] as usize];
                let (Some(a), Some(b), Some(d)) = (tela[i], tela[j], tela[k]) else { continue };
                let mut n = norm(cross(sub(mundo[j], mundo[i]), sub(mundo[k], mundo[i])));
                let area = (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
                if n == [0.; 3] || area.abs() < 1e-12 {
                    continue;
                }
                // a malha pode vir invertida: a normal que vale é a virada para quem olha
                if dot(n, proj.fundo) < 0. {
                    n = n.map(|x| -x);
                }
                let faixa = |v: [f64; 3], max: usize| (v[0].min(v[1]).min(v[2]).floor().clamp(0., max as f64) as usize, v[0].max(v[1]).max(v[2]).ceil().clamp(0., max as f64) as usize);
                let (x0, x1) = faixa([a[0], b[0], d[0]], w);
                let (y0, y1) = faixa([a[1], b[1], d[1]], h);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                        let w0 = ((b[0] - px) * (d[1] - py) - (b[1] - py) * (d[0] - px)) / area;
                        let w1 = ((d[0] - px) * (a[1] - py) - (d[1] - py) * (a[0] - px)) / area;
                        let w2 = 1. - w0 - w1;
                        if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                            continue;
                        }
                        let z = w0 * a[2] + w1 * b[2] + w2 * d[2];
                        let o = y * w + x;
                        if z > prof[o] {
                            prof[o] = z;
                            dono[o] = ci as u32;
                            normal[o] = n.map(|x| x as f32);
                        }
                    }
                }
            }
        }
    }
    let ancoras = ancoras(&dono, w, camadas.len());
    let cor = |o: usize| -> V3 {
        let c = dono[o];
        // contorno: troca de peça ou quina viva com o vizinho; o fundo não tem normal, então não tem quina
        let viva = |v: usize| dono[v] != c || (c != u32::MAX && (0..3).map(|k| normal[o][k] * normal[v][k]).sum::<f32>() < 0.85);
        let (x, y) = (o % w, o / w);
        if (x + 1 < w && viva(o + 1)) || (y + 1 < h && viva(o + w)) {
            return TRACO;
        }
        if c == u32::MAX {
            return [255.; 3];
        }
        let base = if camadas[c as usize].destaque { DESTAQUE } else { CLARO };
        let n = normal[o].map(f64::from);
        let k = 0.62 + 0.38 * dot(n, luz).max(0.);
        base.map(|v| v * k)
    };
    let mut rgb = vec![0u8; LARGURA * ALTURA * 3];
    for y in 0..ALTURA {
        for x in 0..LARGURA {
            let mut s = [0.; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let c = cor((2 * y + dy) * w + 2 * x + dx);
                s = [0, 1, 2].map(|k| s[k] + c[k] / 4.);
            }
            let o = (y * LARGURA + x) * 3;
            rgb[o..o + 3].copy_from_slice(&s.map(|v| v.round().clamp(0., 255.) as u8));
        }
    }
    let mut png = std::io::Cursor::new(vec![]);
    image::write_buffer_with_format(&mut png, &rgb, LARGURA as u32, ALTURA as u32, image::ExtendedColorType::Rgb8, image::ImageFormat::Png).map_err(|e| format!("figura: {e}"))?;
    Ok(Figura { png: png.into_inner(), ancoras, proj: Projecao::nova(cam, LARGURA, ALTURA) })
}

/// Para cada camada, o pixel visível dela mais perto do meio do que aparece dela.
fn ancoras(dono: &[u32], w: usize, n: usize) -> Vec<Option<[f64; 2]>> {
    let mut soma = vec![([0f64; 2], 0f64); n];
    let onde = |o: usize| [(o % w) as f64 + 0.5, (o / w) as f64 + 0.5];
    for (o, c) in dono.iter().enumerate().filter(|(_, c)| **c != u32::MAX) {
        let (s, p) = (&mut soma[*c as usize], onde(o));
        s.0 = [s.0[0] + p[0], s.0[1] + p[1]];
        s.1 += 1.;
    }
    let mut melhor = vec![(f64::MAX, [0.; 2]); n];
    for (o, c) in dono.iter().enumerate().filter(|(_, c)| **c != u32::MAX) {
        let c = *c as usize;
        let (m, p) = (soma[c].0.map(|v| v / soma[c].1), onde(o));
        let d = (p[0] - m[0]).powi(2) + (p[1] - m[1]).powi(2);
        if d < melhor[c].0 {
            melhor[c] = (d, p);
        }
    }
    melhor.into_iter().map(|(d, p)| (d < f64::MAX).then_some([p[0] / 2., p[1] / 2.])).collect()
}

/// Balões nas margens, cada um do lado da sua peça e na ordem da altura, para as linhas não se cruzarem.
fn baloes(itens: &[(String, [f64; 2])]) -> String {
    const RAIO: f64 = 24.;
    const VAO: f64 = 2.4 * RAIO;
    let mut svg = String::new();
    for lado in [false, true] {
        let mut l: Vec<&(String, [f64; 2])> = itens.iter().filter(|(_, p)| (p[0] >= LARGURA as f64 / 2.) == lado).collect();
        l.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        let x = if lado { LARGURA as f64 - 1.6 * RAIO } else { 1.6 * RAIO };
        let teto = ALTURA as f64 - 1.6 * RAIO;
        let mut ys: Vec<f64> = vec![];
        for (_, p) in l.iter().map(|x| &**x) {
            ys.push(p[1].max(ys.last().map_or(1.6 * RAIO, |y| y + VAO)));
        }
        // se passou do pé da figura, empurra de volta de baixo para cima
        let mut limite = teto;
        for y in ys.iter_mut().rev() {
            *y = y.min(limite);
            limite = *y - VAO;
        }
        for ((item, p), y) in l.iter().map(|x| &**x).zip(ys) {
            svg += &format!(
                r##"<line x1="{x:.0}" y1="{y:.0}" x2="{:.0}" y2="{:.0}"/><circle class="ponta" cx="{:.0}" cy="{:.0}" r="4"/><circle cx="{x:.0}" cy="{y:.0}" r="{RAIO}"/><text x="{x:.0}" y="{y:.0}">{}</text>"##,
                p[0], p[1], p[0], p[1], escapar(item)
            );
        }
    }
    svg
}

fn tabela(l: &[BomRow], r: &Rotulos) -> String {
    let mut t = format!("<table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>", escapar(&r.item), escapar(&r.peca), escapar(&r.pn), escapar(&r.quantidade));
    for x in l {
        let cfg = if x.config.is_empty() { String::new() } else { format!(" [{}]", x.config) };
        t += &format!("<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", escapar(&x.item), escapar(&format!("{}{cfg}", x.name)), escapar(&x.pn), x.qty);
    }
    t + "</tbody></table>"
}

const ESTILO: &str = "body{font:16px/1.5 system-ui,'Segoe UI',Arial,sans-serif;color:#1c2530;background:#fff;max-width:960px;margin:0 auto;padding:24px}\
h1{font-size:28px;margin:0 0 4px}h2{font-size:21px;margin:0 0 8px}.sub{color:#5b6875;margin:0 0 20px}\
section{border-top:2px solid #d5dbe1;padding:20px 0;break-inside:avoid;page-break-inside:avoid}\
.texto{white-space:pre-wrap;overflow-wrap:anywhere;margin:0 0 12px}\
.figura{position:relative;margin:0 0 12px}.figura img,.figura svg{display:block;width:100%;height:auto}.figura svg{position:absolute;inset:0;height:100%}\
svg line,svg polyline{stroke:#26303c;stroke-width:2;fill:none}svg polyline{stroke-dasharray:9 6}\
svg circle{fill:#fff;stroke:#26303c;stroke-width:2}svg .ponta{fill:#26303c}\
svg text{font:600 22px system-ui,'Segoe UI',Arial,sans-serif;fill:#1c2530;text-anchor:middle;dominant-baseline:central}\
table{border-collapse:collapse;width:100%}th,td{border:1px solid #c6ced6;padding:4px 10px;text-align:left;overflow-wrap:anywhere}th{background:#eef1f4}th:first-child{width:4em}th:last-child{width:5em}\
.aviso{border:2px solid #b45309;background:#fff7ed;padding:10px 16px;margin:0 0 20px}.aviso ul{margin:4px 0;padding-left:20px}\
@media print{body{max-width:none;padding:0;font-size:11pt}*{print-color-adjust:exact;-webkit-print-color-adjust:exact}.figura{max-width:165mm}@page{size:A4;margin:14mm}}";

/// A página com todos os passos. `pasta` é a pasta do `.fka`. Cancelado, devolve `Err("cancelado")`.
pub fn pagina_de_instrucoes(asm: &Assembly, pasta: &Path, r: &Rotulos, controle: Option<Controle>) -> Result<String, String> {
    if asm.instrucoes.passos.is_empty() {
        return Err("as instruções não têm passos".into());
    }
    let parar = || controle.as_ref().is_some_and(|c| c.cancelado());
    let p = crate::de_montagem(asm, pasta, &Opcoes { capturas: false, analise: false, controle: controle.clone(), ..Default::default() })?;
    if let Some(c) = &controle {
        c.somar_total(asm.instrucoes.passos.len() as u32);
    }
    let nome = p.manifesto["cena"].as_str().ok_or("a montagem não tem cena 3D")?;
    let cena = Cena::de(p.arquivos.iter().find(|a| a.0 == nome).map(|a| a.1.as_slice()).ok_or("a cena não está no pacote")?)?;
    let centros = cena.centros();
    let topo = bom(asm, Some(pasta), BomLevel::Topo);
    let titulo = if asm.instrucoes.titulo.trim().is_empty() { &asm.name } else { &asm.instrucoes.titulo };

    let mut h = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\"><title>{}</title><style>{ESTILO}</style></head><body>\n",
        escapar(&r.idioma),
        escapar(titulo)
    );
    let pn = if asm.props.pn.trim().is_empty() { String::new() } else { format!(" · {} {}", r.pn, asm.props.pn) };
    h += &format!("<h1>{}</h1><p class=\"sub\">{}</p>\n", escapar(titulo), escapar(&format!("{}{pn} · {}", r.instrucoes, fenkra_desenho::today())));
    let avisos: Vec<String> = asm.conferir_instrucoes().iter().map(|a| texto_do_aviso(asm, a, r)).chain(p.avisos()).collect();
    if !avisos.is_empty() {
        h += &format!("<div class=\"aviso\"><strong>{}</strong><ul>{}</ul></div>\n", escapar(&r.conferir), avisos.iter().map(|a| format!("<li>{}</li>", escapar(a))).collect::<String>());
    }
    h += &format!("<section><h2>{}</h2>{}</section>\n", escapar(&r.lista), tabela(&topo, r));

    for (i, passo) in asm.instrucoes.passos.iter().enumerate() {
        if parar() {
            return Err(CANCELADO.into());
        }
        let afastadas = asm.afastamento_do_passo(i, &centros);
        let longe = |id: Id| afastadas.iter().find(|x| x.0 == id).map_or([0.; 3], |x| x.1);
        let atuais = asm.pecas_vivas(i);
        let visivel = |id: &Id| asm.node(*id).is_some_and(|n| n.visible) && cena.pecas.contains_key(id);
        let camadas: Vec<Camada> = asm
            .montadas_antes(i)
            .into_iter()
            .map(|id| Camada { id, destaque: false, deslocamento: [0.; 3] })
            .chain(atuais.iter().map(|id| Camada { id: *id, destaque: true, deslocamento: longe(*id) }))
            .filter(|c| visivel(&c.id))
            .collect();
        let lista = asm.lista_do_passo_de(&topo, Some(pasta), i);
        h += &format!("<section><h2>{} {}{}</h2>", escapar(&r.passo), i + 1, if passo.nome.is_empty() { String::new() } else { format!(" · {}", escapar(&passo.nome)) });
        if !passo.texto.trim().is_empty() {
            h += &format!("<p class=\"texto\">{}</p>", escapar(passo.texto.trim()));
        }
        if camadas.is_empty() {
            h += &format!("<p class=\"sub\">{}</p>", escapar(&r.sem_figura));
        } else {
            let cam = passo.camera.unwrap_or_else(|| enquadrar(&cena, &camadas));
            let f = desenhar(&cena, &camadas, &cam)?;
            let mut svg = String::new();
            for l in asm.linhas_do_passo(i, &centros).iter().filter(|l| visivel(&l.comp)) {
                let pts: Vec<String> = l.pontos.iter().filter_map(|p| f.proj.ponto(*p)).map(|p| format!("{:.0},{:.0}", p[0], p[1])).collect();
                svg += &format!("<polyline points=\"{}\"/>", pts.join(" "));
            }
            // um balão por item, na primeira peça dele que aparece
            let itens: Vec<(String, [f64; 2])> = lista
                .iter()
                .filter_map(|row| camadas.iter().zip(&f.ancoras).find_map(|(c, a)| a.filter(|_| c.destaque && asm.chave_na_lista(Some(pasta), c.id).as_ref() == Some(&row.key))).map(|a| (row.item.clone(), a)))
                .collect();
            svg += &baloes(&itens);
            let alt = escapar(&format!("{} {} {}", r.passo, i + 1, passo.nome));
            h += &format!("<div class=\"figura\"><img alt=\"{alt}\" src=\"data:image/png;base64,{}\"><svg viewBox=\"0 0 {LARGURA} {ALTURA}\" aria-hidden=\"true\">{svg}</svg></div>", crate::pagina::base64(&f.png));
        }
        if !lista.is_empty() {
            h += &tabela(&lista, r);
        }
        h += "</section>\n";
        if let Some(c) = &controle {
            c.avancar();
        }
    }
    Ok(h + "</body></html>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cubo(id: u64, x: f64) -> MalhaDoNo {
        let pontos = (0..8).map(|i| [x + 10. * f64::from(i & 1), 10. * f64::from(i >> 1 & 1), 10. * f64::from(i >> 2 & 1)]).collect();
        let indices = vec![0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 3, 7, 1, 7, 5];
        MalhaDoNo { id: format!("n{id}/c1"), pontos, indices }
    }

    #[test]
    fn escapa_tudo_o_que_fecha_marca_ou_aspas() {
        assert_eq!(escapar("<b> & \"x\" 'y'\u{7}"), "&lt;b&gt; &amp; &quot;x&quot; &#39;y&#39;");
    }

    #[test]
    fn a_camera_projeta_como_a_vista_do_programa() {
        // olhando de frente (yaw −90°, pitch 0): X vai para a direita e Z para cima
        let c = Cam { target: [0.; 3], yaw: -std::f64::consts::FRAC_PI_2, pitch: 0., dist: 100., ortho: true };
        let p = Projecao::nova(&c, 200, 100);
        // meia altura = 100 × tan(0,3) = 30,93 mm em 50 px: 10 mm = 16,16 px
        let k = 50. / (100. * 0.3f64.tan());
        let q = p.ponto([10., 0., 10.]).unwrap();
        assert!((q[0] - (100. + 10. * k)).abs() < 1e-9 && (q[1] - (50. - 10. * k)).abs() < 1e-9, "{q:?}");
        // na perspectiva, o plano do alvo tem a mesma escala, e o que está mais perto fica maior
        let v = Projecao::nova(&Cam { ortho: false, ..c }, 200, 100);
        let q = v.ponto([10., 0., 0.]).unwrap();
        assert!((q[0] - (100. + 10. * k)).abs() < 1e-9);
        assert!(v.ponto([10., -50., 0.]).unwrap()[0] > q[0] + 10.);
        assert!(v.ponto([0., -200., 0.]).is_none(), "atrás de quem olha não aparece");
    }

    #[test]
    fn figura_enquadra_e_a_ancora_cai_na_peca() {
        let cena = Cena { pecas: HashMap::from([(Id(1), vec![cubo(1, 0.)]), (Id(2), vec![cubo(2, 0.)])]) };
        let camadas = [Camada { id: Id(1), destaque: false, deslocamento: [0.; 3] }, Camada { id: Id(2), destaque: true, deslocamento: [40., 0., 0.] }];
        let cam = enquadrar(&cena, &camadas);
        let f = desenhar(&cena, &camadas, &cam).unwrap();
        // fundo branco (gasta pouca tinta e deixa ler as linhas), peça do passo em destaque, a outra cinza
        let img = image::load_from_memory(&f.png).unwrap().to_rgb8();
        let em = |p: [f64; 2]| img.get_pixel(p[0] as u32, p[1] as u32).0.map(i32::from);
        assert_eq!([em([2., 2.]), em([LARGURA as f64 - 3., ALTURA as f64 - 3.])], [[255; 3]; 2]);
        let (cinza, azul) = (em(f.ancoras[0].unwrap()), em(f.ancoras[1].unwrap()));
        assert!(azul[2] - azul[0] > 60 && (cinza[2] - cinza[0]).abs() < 20, "{cinza:?} {azul:?}");
        let [a, b] = [f.ancoras[0].unwrap(), f.ancoras[1].unwrap()];
        // a peça afastada em +X aparece à direita, perto da projeção do centro dela
        assert!(b[0] > a[0] + 100., "{a:?} {b:?}");
        let c = f.proj.ponto([45., 5., 5.]).unwrap();
        assert!((b[0] - c[0]).abs() < 30. && (b[1] - c[1]).abs() < 30., "{b:?} {c:?}");
        assert!([a, b].iter().all(|p| p[0] > 0. && p[0] < LARGURA as f64 && p[1] > 0. && p[1] < ALTURA as f64));
        // peça escondida atrás de outra não ganha balão
        let mut dono = vec![u32::MAX; 16];
        dono[5] = 0;
        assert_eq!(ancoras(&dono, 4, 2), vec![Some([0.75, 0.75]), None]);
    }

    #[test]
    fn baloes_nao_se_encostam_nem_saem_da_figura() {
        let itens: Vec<(String, [f64; 2])> = (0..10).map(|i| (i.to_string(), [100., 780. - f64::from(i)])).collect();
        let svg = baloes(&itens);
        let mut ys: Vec<f64> = svg.split("<text x=\"").skip(1).map(|t| t.split("y=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap()).collect();
        ys.sort_by(f64::total_cmp);
        assert_eq!(ys.len(), 10);
        assert!(ys.windows(2).all(|w| w[1] - w[0] >= 57.) && ys[0] > 24. && ys[9] < 776., "{ys:?}");
    }
}
