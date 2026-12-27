// SPDX-License-Identifier: LGPL-2.1-or-later
//! Página da simulação de uma pessoa usando o projeto (B676, ADR 0169): o que atrapalha e a medida que
//! resolveria, a comparação entre corpos, a animação e cada ação com a figura do pior momento.
//!
//! Um arquivo HTML só, que abre sem internet. A animação é desenhada por um trecho pequeno de JavaScript com
//! os dados dentro da própria página.

use super::conferir::{por_peca, Avaliacao, Cena, Resumo, APERTO};
use super::corpo::{self, BRACO, DIR, ESQ, PERNA, PESCOCO, TRONCO};
use super::medidas::Sexo;
use super::pecas::Pecas;
use super::relatorio::{escapar, figura, Idioma, AVISO, CSS};
use super::roteiro::{Instante, Movimento, TAXA};
use super::Manequim;
use crate::{Placement, V3};
use std::fmt::Write;

/// Uma pessoa que fez o roteiro, com o que aconteceu.
pub struct Pessoa {
    pub manequim: Manequim,
    pub movimento: Movimento,
    pub pecas: Pecas,
    pub avaliacao: Avaliacao,
}

impl Pessoa {
    /// Como ela aparece nas tabelas: "mulher P5".
    pub fn quem(&self, t: &dyn Fn(&str) -> String) -> String {
        let s = t(match self.manequim.sexo {
            Sexo::Feminino => "mulher",
            Sexo::Masculino => "homem",
        });
        self.manequim.percentil.map_or(s.clone(), |p| format!("{s} {}", p.nome()))
    }

    fn em(&self, t: f64) -> Option<&Instante> {
        let v = &self.movimento.instantes;
        v.get(((t * TAXA).round() as usize).min(v.len().saturating_sub(1)))
    }
}

/// Uma conclusão em linguagem simples: o que acontece e o que resolveria.
#[derive(Clone, PartialEq, Debug)]
pub struct Conclusao {
    /// 2 impede ou machuca, 1 atrapalha, 0 é bom saber
    pub peso: u8,
    pub etapa: String,
    pub texto: String,
    pub medida: String,
}

/// Troca `{0}`, `{1}`… no texto já traduzido.
fn com(t: &dyn Fn(&str) -> String, modelo: &str, v: &[&str]) -> String {
    v.iter().enumerate().fold(t(modelo), |s, (i, x)| s.replace(&format!("{{{i}}}"), x))
}

/// O que mais pesa na postura: quanto cada parte passou de onde os métodos já somam ponto.
fn o_que_pesa(i: &Instante) -> usize {
    let g = &i.postura.g;
    let joelho = g[PERNA[ESQ] + 2].max(g[PERNA[DIR] + 2]);
    let braco = [ESQ, DIR].map(|l| g[BRACO[l]].abs().max(g[BRACO[l] + 1])).into_iter().fold(0., f64::max);
    let notas = [g[TRONCO] / 40., joelho / 70., braco / 80., g[PESCOCO].abs() / 25.];
    (0..4).fold(0, |m, k| if notas[k] > notas[m] { k } else { m })
}

const PESA: [(&str, &str); 4] = [
    ("o tronco inclinado", "Suba o ponto de trabalho ou traga-o para perto, para o tronco ficar reto."),
    ("o joelho dobrado", "Em trabalho baixo, suba o ponto de trabalho ou reduza o tempo agachado. Em escada, diminua a altura do degrau."),
    ("o braço levantado", "Baixe o ponto de pega ou deixe a pessoa mais alta em relação a ele."),
    ("o pescoço dobrado", "Mude a altura do que precisa ser visto para o olhar cair pouco abaixo da linha dos olhos."),
];

/// Lê todas as pessoas e junta o que é o mesmo problema, guardando o pior caso.
pub fn conclusoes(pessoas: &[Pessoa], id: &Idioma) -> Vec<Conclusao> {
    let t = id.t;
    let mm = |v: f64| id.n(v, 0);
    let mut v: Vec<Conclusao> = vec![];
    let Some(primeira) = pessoas.first() else { return v };
    for (k, etapa) in primeira.avaliacao.etapas.iter().enumerate() {
        let todas: Vec<(&Pessoa, &Resumo)> = pessoas.iter().filter_map(|p| Some((p, p.avaliacao.etapas.get(k)?))).collect();
        let mut nova = |peso: u8, texto: String, medida: String| v.push(Conclusao { peso, etapa: etapa.nome.clone(), texto, medida });

        // choque: uma linha por peça, no corpo que entra mais
        let mut batidas: Vec<(String, f64, String, String)> = vec![];
        for (p, r) in &todas {
            for (c, partes) in por_peca(r) {
                let nomes = partes.iter().take(3).map(|s| t(s.nome()).to_lowercase()).collect::<Vec<_>>().join(", ");
                match batidas.iter_mut().find(|b| b.0 == c.peca) {
                    Some(b) if b.1 >= c.quanto => {}
                    Some(b) => *b = (c.peca.clone(), c.quanto, nomes, p.quem(t)),
                    None => batidas.push((c.peca.clone(), c.quanto, nomes, p.quem(t))),
                }
            }
        }
        for (peca, quanto, partes, quem) in batidas {
            nova(if quanto > 25. { 2 } else { 1 }, com(t, "O corpo bate em {0}: {1} entra {2} mm ({3}).", &[&peca, &partes, &mm(quanto), &quem]), com(t, "Abra pelo menos {0} mm nesse lugar ou mude por onde a pessoa passa.", &[&mm(quanto + APERTO)]));
        }

        if let Some((p, f)) = todas.iter().filter_map(|(p, r)| Some((p, r.falta?))).max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)) {
            let lado = t(if f.1 == ESQ { "esquerda" } else { "direita" });
            nova(2, com(t, "A mão {0} não chega no ponto: faltam {1} mm ({2}).", &[&lado, &mm(f.0), &p.quem(t)]), com(t, "Traga o ponto {0} mm para perto do corpo ou deixe a pessoa chegar mais perto dele.", &[&mm(f.0)]));
        }

        if let Some((p, h)) = todas.iter().filter_map(|(p, r)| Some((p, r.altura_livre?.0))).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 < APERTO) {
            let falta = mm((APERTO - h).max(0.));
            if h < 0. {
                nova(2, com(t, "A cabeça bate no que está em cima ({0}).", &[&p.quem(t)]), com(t, "Suba essa peça pelo menos {0} mm.", &[&falta]));
            } else {
                nova(1, com(t, "Sobram só {0} mm acima da cabeça ({1}).", &[&mm(h), &p.quem(t)]), com(t, "Suba essa peça pelo menos {0} mm.", &[&falta]));
            }
        }

        if let Some((p, f)) = todas.iter().map(|(p, r)| (p, r.pe_para_fora)).max_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 > 5.) {
            nova(1, com(t, "O degrau é mais curto que o pé: {0} mm ficam sem apoio ({1}).", &[&mm(f), &p.quem(t)]), com(t, "Um degrau {0} mm mais fundo apoia o pé inteiro.", &[&mm(f)]));
        }

        if let Some((p, e)) = todas.iter().filter_map(|(p, r)| Some((p, r.equilibrio?))).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).filter(|x| x.1 .0 < -5.) {
            let (texto, medida, peso) = if e.2 {
                ("O peso do corpo sai {0} mm do apoio dos pés e a pessoa depende da mão ({1}).", "Mantenha a pega firme e contínua nesse trecho; sem ela, a pessoa perde o equilíbrio.", 1)
            } else {
                ("O peso do corpo sai {0} mm do apoio dos pés, sem nada para segurar ({1}).", "Ponha uma pega nesse trecho ou dê mais espaço para os pés.", 2)
            };
            nova(peso, com(t, texto, &[&mm(-e.0), &p.quem(t)]), t(medida));
        }

        if let Some((p, r)) = todas.iter().filter(|(_, r)| r.tempo_ruim >= 1.).max_by(|a, b| a.1.tempo_ruim.total_cmp(&b.1.tempo_ruim)) {
            if let Some(i) = p.em(r.pior) {
                let (parte, medida) = PESA[o_que_pesa(i)];
                nova(1, com(t, "{0} s em postura que pede mudança; o que mais pesa é {1} ({2}).", &[&id.n(r.tempo_ruim, 1), &t(parte), &p.quem(t)]), t(medida));
            }
        }

        // aperto só interessa onde ninguém bateu
        if todas.iter().all(|(_, r)| r.choques.is_empty()) {
            if let Some((p, f)) = todas.iter().filter_map(|(p, r)| Some((p, r.folga.as_ref()?))).min_by(|a, b| a.1.mm.total_cmp(&b.1.mm)).filter(|x| x.1.mm < APERTO) {
                nova(0, com(t, "Passagem justa: {0} fica a {1} mm de {2} ({3}).", &[&t(f.parte.nome()).to_lowercase(), &mm(f.mm), &f.peca, &p.quem(t)]), t("Confira com a roupa e as ferramentas de trabalho, que ocupam mais que o corpo."));
            }
        }
    }
    v.sort_by(|a, b| b.peso.cmp(&a.peso));
    v
}

// ------------------------------------------------------------------ figuras

/// Notas e conforto no tempo, com as ações marcadas.
fn grafico(p: &Pessoa, id: &Idioma) -> String {
    let s = &p.avaliacao.serie;
    let (Some(a), Some(b)) = (s.first(), s.last()) else { return String::new() };
    let dt = (b.t - a.t).max(1e-9);
    let x = |t: f64| 40. + 840. * (t - a.t) / dt;
    let mut o = String::from("<svg class=\"graf\" viewBox=\"0 0 900 230\" role=\"img\">");
    for (i, e) in p.avaliacao.etapas.iter().enumerate() {
        let (x0, x1) = (x(e.inicio), x(e.fim));
        let _ = write!(o, "<rect x=\"{x0:.1}\" y=\"20\" width=\"{:.1}\" height=\"150\" class=\"f{}\"/><text x=\"{:.1}\" y=\"14\" text-anchor=\"middle\">{}</text>", (x1 - x0).max(0.), i % 2, (x0 + x1) / 2., i + 1);
    }
    for k in 0..=4 {
        let y = 170. - 37.5 * k as f64;
        let t = a.t + dt * k as f64 / 4.;
        let _ = write!(o, "<line x1=\"40\" x2=\"880\" y1=\"{y}\" y2=\"{y}\" class=\"grade\"/><text x=\"34\" y=\"{}\" text-anchor=\"end\">{}</text><text x=\"{:.0}\" y=\"188\" text-anchor=\"middle\">{} s</text>", y + 4., 25 * k, x(t), id.n(t, 0));
    }
    for (classe, y) in [("li", 0), ("lr", 1), ("lb", 2)] {
        let pts: String = s
            .iter()
            .map(|q| {
                let v = [q.indice / 100., q.rula as f64 / 7., (q.reba as f64 / 15.).min(1.)][y];
                format!("{:.1},{:.1} ", x(q.t), 170. - 150. * v)
            })
            .collect();
        let _ = write!(o, "<polyline class=\"{classe}\" points=\"{}\"/>", pts.trim_end());
    }
    let _ = write!(o, "</svg><p class=\"leg\"><span class=\"li\">━</span> {} · <span class=\"lr\">╌</span> RULA (7 = 100) · <span class=\"lb\">┄</span> REBA (15 = 100). {}</p>", id.h("Índice de conforto"), id.h("Os números em cima são as ações, na ordem da lista."));
    o
}

/// Juntas do corpo que o desenho liga, sempre nesta ordem.
fn pontos_do_corpo(p: &Pessoa, i: &Instante) -> Vec<V3> {
    let m = &p.manequim.medidas;
    let e = corpo::esqueleto(m, &i.postura).no_mundo(&i.lugar.placement());
    let mut v = vec![e.quadril.origin, e.cabeca.origin, e.cabeca.point([0., 0., 0.62 * (m.estatura - m.altura_pescoco)])];
    for l in [ESQ, DIR] {
        let sola = |x: f64| e.pe[l].point([x * m.pe, 0., -m.altura_tornozelo + 15.]);
        v.extend([e.braco[l].origin, e.antebraco[l].origin, e.mao[l].origin, e.mao[l].point([0., 0., -0.9 * m.mao]), e.coxa[l].origin, e.perna[l].origin, e.pe[l].origin, sola(-0.2), sola(0.7)]);
    }
    v
}

fn inteiros(o: &mut String, v: impl IntoIterator<Item = f64>) {
    let mut virgula = false;
    o.push('[');
    for x in v {
        if virgula {
            o.push(',');
        }
        virgula = true;
        let _ = write!(o, "{}", x.round() as i64);
    }
    o.push(']');
}

/// Dados e desenho da animação. As peças vão uma vez, no próprio sistema, e só a posição das que se movem
/// muda no tempo.
fn animacao(p: &Pessoa, cena: &Cena, id: &Idioma) -> String {
    /// quadros por segundo na página; entre eles o desenho interpola
    const PASSO: usize = 3;
    const FIOS: usize = 5000;
    let mut o = String::from("<div class=\"cena\"><canvas id=\"cena\" width=\"1200\" height=\"720\"></canvas><div class=\"barra\"><button id=\"toca\" type=\"button\">▶</button><input id=\"tempo\" type=\"range\" min=\"0\" max=\"1000\" value=\"0\"><span id=\"hora\"></span></div><p id=\"acao\"></p></div><script>const D={dt:");
    let _ = write!(o, "{:.4},p:[", PASSO as f64 / TAXA);
    let quadros: Vec<&Instante> = p.movimento.instantes.iter().step_by(PASSO).collect();
    let moveis = p.pecas.moveis();
    let mut primeiro = true;
    for (comp, fios) in cena.fios(FIOS) {
        let curvas = cena.curvas(comp);
        if fios.is_empty() && curvas.is_empty() {
            continue;
        }
        if !std::mem::take(&mut primeiro) {
            o.push(',');
        }
        o.push_str("{f:");
        inteiros(&mut o, fios.iter().flatten().flatten().copied());
        // cada linha curva: as duas pontas em mm e as duas normais em centésimos
        o.push_str(",s:");
        inteiros(&mut o, curvas.iter().flat_map(|[a, b, n, q]| a.iter().chain(b).copied().chain(n.iter().chain(q).map(|x| x * 100.)).collect::<Vec<_>>()));
        o.push_str(",l:[");
        let tempos: Vec<f64> = if moveis.contains(&comp) { quadros.iter().map(|q| q.t).collect() } else { vec![0.] };
        for (k, t) in tempos.iter().enumerate() {
            if k > 0 {
                o.push(',');
            }
            let Placement { origin, rot } = cena.lugar_no_tempo(comp, &p.pecas, *t);
            // giro em décimos de milésimo, para caber em número inteiro
            inteiros(&mut o, origin.into_iter().chain(rot.into_iter().flatten().map(|x| x * 1e4)));
        }
        o.push_str("]}");
    }
    o.push_str("],c:[");
    for (k, q) in quadros.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        inteiros(&mut o, pontos_do_corpo(p, q).into_iter().flatten());
    }
    o.push_str("],a:[");
    for (k, e) in p.avaliacao.etapas.iter().enumerate() {
        // dentro de script, "<" vira escape para o nome não fechar a marca
        let nome = e.nome.replace('\\', "\\\\").replace('"', "\\\"").replace('<', "\\u003c").replace(['\n', '\r'], " ");
        let _ = write!(o, "{}[{:.2},\"{}. {nome}\"]", if k > 0 { "," } else { "" }, e.inicio, k + 1);
    }
    let _ = write!(o, "]}};{JS}</script><p><small>{}</small></p>", id.h("Arraste para girar, role para aproximar. A pessoa aparece em traços; o choque e a folga foram medidos com o corpo cheio."));
    o
}

const JS: &str = include_str!("pessoa.js");

const CSS_PESSOA: &str = ".cena canvas{width:100%;border:1px solid #cfd6dd;touch-action:none;cursor:grab}.barra{display:flex;gap:.8rem;align-items:center}.barra input{flex:1}.barra button{font-size:1rem;padding:.2rem .8rem}#acao{font-weight:600;margin:.3rem 0}.f0{fill:#f5f7f9}.f1{fill:#e8edf1}.concl{list-style:none;padding:0}.concl li{border-left:6px solid #aab4be;padding:.4rem .8rem;margin:.5rem 0;background:#f7f9fb}.concl .p2{border-color:#c8402f}.concl .p1{border-color:#e0b02c}.concl .p0{border-color:#8b96a1}.etapa{break-inside:avoid}@media print{.cena{display:none}}";

// ------------------------------------------------------------------ página

fn classe_da_nota(nota: u8, atencao: u8, ruim: u8) -> &'static str {
    if nota >= ruim {
        "s2"
    } else if nota >= atencao {
        "s1"
    } else {
        "s0"
    }
}

fn linha_da_etapa(o: &mut String, p: &Pessoa, r: &Resumo, id: &Idioma) {
    let traco = || "—".to_string();
    let choque = r.choques.first().map_or_else(traco, |c| format!("{} mm, {}", id.n(c.quanto, 0), escapar(&c.peca)));
    let folga = r.folga.as_ref().map_or_else(traco, |f| format!("{} mm", id.n(f.mm, 0)));
    let peso = r.equilibrio.map_or_else(traco, |e| format!("{} mm", id.n(e.0, 0)));
    let _ = write!(
        o,
        "<tr><td>{}</td><td class=\"{}\">{}</td><td class=\"{}\">{}</td><td>{} s</td><td>{}°</td><td>{choque}</td><td>{folga}</td><td>{peso}</td></tr>",
        escapar(&p.quem(id.t)),
        classe_da_nota(r.rula.0, 3, super::conferir::RULA_RUIM),
        r.rula.0,
        classe_da_nota(r.reba.0, 4, super::conferir::REBA_RUIM),
        r.reba.0,
        id.n(r.tempo_ruim, 1),
        id.n(r.tronco, 0),
    );
}

/// Página completa. A primeira pessoa é a da animação e das figuras.
pub fn pagina(montagem: &str, pessoas: &[Pessoa], cena: &Cena, id: &Idioma) -> String {
    let mut o = format!("<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{} · {}</title><style>{CSS}{CSS_PESSOA}</style></head><body>", if id.virgula { "pt-BR" } else { "en" }, id.h("Simulação de uso"), escapar(montagem));
    let _ = write!(o, "<h1>{}</h1><p>{}</p><p class=\"aviso\">{}</p>", id.h("Uma pessoa usando o projeto"), escapar(montagem), id.h(AVISO));

    let _ = write!(o, "<h2>{}</h2><ul class=\"concl\">", id.h("O que a simulação achou"));
    let v = conclusoes(pessoas, id);
    if !cena.sem_conferir.is_empty() {
        let _ = write!(o, "<li class=\"p2\"><b>{}</b> {}</li>", id.h("Peças que ficaram fora da conferência, porque o arquivo não abriu ou não tem sólido:"), escapar(&cena.sem_conferir.join(", ")));
    }
    if v.is_empty() {
        let _ = write!(o, "<li class=\"p0\">{}</li>", id.h("Nada bateu, faltou alcance ou ficou em postura ruim nos corpos simulados."));
    }
    for c in &v {
        let _ = write!(o, "<li class=\"p{}\"><b>{}.</b> {}<br>{}</li>", c.peso, escapar(&c.etapa), escapar(&c.texto), escapar(&c.medida));
    }
    o.push_str("</ul>");

    let _ = write!(o, "<h2>{}</h2><table><tr>", id.h("Corpos comparados"));
    for c in ["Pessoa", "Estatura", "Duração", "Pior RULA", "Pior REBA", "Tempo em postura ruim", "Choques", "Altura livre"] {
        let _ = write!(o, "<th>{}</th>", id.h(c));
    }
    o.push_str("</tr>");
    for p in pessoas {
        let a = &p.avaliacao;
        let livre = a.etapas.iter().filter_map(|e| e.altura_livre).map(|x| x.0).fold(f64::INFINITY, f64::min);
        let livre = if livre.is_finite() { format!("{} mm", id.n(livre, 0)) } else { id.h("nada em cima") };
        let _ = write!(
            o,
            "<tr><td>{}</td><td>{} mm</td><td>{} s</td><td class=\"{}\">{}</td><td class=\"{}\">{}</td><td>{} s</td><td>{}</td><td>{livre}</td></tr>",
            escapar(&p.quem(id.t)),
            id.n(p.manequim.medidas.estatura, 0),
            id.n(a.duracao, 0),
            classe_da_nota(a.pior_rula(), 3, super::conferir::RULA_RUIM),
            a.pior_rula(),
            classe_da_nota(a.pior_reba(), 4, super::conferir::REBA_RUIM),
            a.pior_reba(),
            id.n(a.tempo_ruim(), 1),
            a.choques(),
        );
    }
    o.push_str("</table>");

    let Some(principal) = pessoas.first() else {
        o.push_str("</body></html>");
        return o;
    };
    let _ = write!(o, "<h2>{}</h2><p>{}</p>{}", id.h("Animação"), escapar(&principal.quem(id.t)), animacao(principal, cena, id));
    let _ = write!(o, "<h2>{}</h2>{}", id.h("Postura ao longo do tempo"), grafico(principal, id));

    let _ = write!(o, "<h2>{}</h2>", id.h("Ação por ação"));
    for (k, e) in principal.avaliacao.etapas.iter().enumerate() {
        // a peça que anda sozinha não toma tempo da pessoa: não há postura para mostrar
        if e.fim - e.inicio < 1e-6 {
            let _ = write!(o, "<div class=\"etapa\"><h3>{}. {}</h3><p>{} s. {}</p></div>", k + 1, escapar(&e.nome), id.n(e.inicio, 1), id.h("Começa aqui e segue sozinha enquanto a pessoa passa para a próxima ação."));
            continue;
        }
        let _ = write!(o, "<div class=\"etapa\"><h3>{}. {}</h3><p>{} – {} s. {} {} s.</p>", k + 1, escapar(&e.nome), id.n(e.inicio, 1), id.n(e.fim, 1), id.h("Figura no pior momento:"), id.n(e.pior, 1));
        if let Some(i) = principal.em(e.pior) {
            let p = corpo::Postura { quadril: None, ..i.postura };
            let c = principal.manequim.conforto_de(&p);
            let _ = write!(o, "<div class=\"fig\">{}{}</div>", figura(&principal.manequim, &p, &c, false), figura(&principal.manequim, &p, &c, true));
        }
        o.push_str("<table><tr>");
        for c in ["Pessoa", "RULA", "REBA", "Postura ruim", "Tronco", "Choque", "Menor folga", "Peso até a borda"] {
            let _ = write!(o, "<th>{}</th>", id.h(c));
        }
        o.push_str("</tr>");
        for p in pessoas {
            if let Some(r) = p.avaliacao.etapas.get(k) {
                linha_da_etapa(&mut o, p, r, id);
            }
        }
        o.push_str("</table></div>");
    }

    let _ = write!(o, "<h2>{}</h2><ul>", id.h("Como ler e de onde vêm os números"));
    for f in [
        "O ritmo, o tamanho do passo e o balanço do corpo são figura do programa, não medida de marcha.",
        "Postura ruim é nota de RULA 5 ou mais, ou de REBA 8 ou mais: os dois métodos pedem mudança logo.",
        "Peso até a borda é a distância do centro de massa à borda do apoio dos pés, com o corpo parado; negativa, a pessoa cairia se parasse assim. Andando ou com um pé no ar, ela não conta.",
        "Choque e folga usam um corpo simples medido 10 vezes por segundo, com poucos milímetros de incerteza e sem roupa nem ferramenta.",
        "Choque é o corpo entrar mais de 5 mm numa peça; a mão que segura não conta. Passagem justa é menos de 50 mm, critério do programa.",
        "Massa das partes do corpo: Dempster, com os ajustes de Winter.",
        "RULA: McAtamney e Corlett, Applied Ergonomics 24(2), 1993, 91-99.",
        "REBA: Hignett e McAtamney, Applied Ergonomics 31, 2000, 201-205.",
        "Medidas do corpo: ANSUR II, NATICK/TR-15/007, 2014, militares dos Estados Unidos; confira com o público real.",
    ] {
        let _ = write!(o, "<li>{}</li>", id.h(f));
    }
    let _ = write!(o, "</ul><p class=\"aviso\">{}</p></body></html>", id.h(AVISO));
    o
}

#[cfg(test)]
mod testes {
    use super::super::conferir::conferir;
    use super::super::medidas::Percentil;
    use super::super::roteiro::{simular, Acao, Etapa};
    use super::super::Lugar;
    use super::*;
    use crate::load::PartCache;
    use crate::Assembly;
    use fenkra_core::Id;

    /// Curvado a 75° por 5 s e sem peça nenhuma: a página sai com aviso, animação, uma conclusão de postura e sem
    /// buscar nada fora. O nome da ação não quebra a página nem o script.
    #[test]
    fn pagina_da_simulacao_abre_sozinha() {
        let a = Assembly::new("Posto <1>");
        let cena = Cena::da_montagem(&a, None, &mut PartCache::default()).unwrap();
        let etapas = [Etapa { nome: "Curvar </script>".into(), acao: Acao::Inclinar { graus: 75., tempo: 5. } }];
        let pessoas: Vec<Pessoa> = [(Sexo::Masculino, Percentil::P50), (Sexo::Feminino, Percentil::P5)]
            .into_iter()
            .map(|(s, p)| {
                let manequim = Manequim::novo(Id(1), "Operador".into(), s, p);
                let movimento = simular(&manequim.medidas, &Lugar::default(), &etapas).unwrap();
                let pecas = Pecas::default();
                let avaliacao = conferir(&manequim, &movimento, &cena, &pecas);
                Pessoa { manequim, movimento, pecas, avaliacao }
            })
            .collect();
        let id = Idioma { t: &|s: &str| s.to_string(), virgula: true };
        let v = conclusoes(&pessoas, &id);
        assert!(v.iter().any(|c| c.texto.contains("postura que pede mudança")), "{v:?}");
        let h = pagina(&a.name, &pessoas, &cena, &id);
        assert_eq!(h.matches(AVISO).count(), 2);
        assert!(h.contains("Posto &lt;1&gt;") && h.contains("mulher P5") && h.contains("homem P50"));
        assert_eq!(h.matches("</script>").count(), 1, "o nome da ação não fecha o script");
        assert!(!h.contains("http") && !h.contains("NaN") && !h.contains("inf mm") && !h.contains("{0}"));
    }
}
