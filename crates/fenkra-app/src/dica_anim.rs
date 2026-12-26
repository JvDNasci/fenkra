// SPDX-License-Identifier: LGPL-2.1-or-later
//! Animação curta do comando na dica, feita pelo próprio programa (B377).
//!
//! Sem vídeo e sem pacote de mídia: cada família de comando tem uma cena de poucas formas (um
//! retângulo que cresce, um furo que abre, uma dobra que gira) calculada por um tempo de 0 a 1 que
//! se repete. A cena é só geometria em coordenadas de 0 a 1; quem desenha escolhe as cores do tema.
//! Uma opção das configurações troca a dica inteira pela versão simples, sem passo a passo nem
//! animação.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};

static SIMPLES: AtomicBool = AtomicBool::new(false);
static REDUZIDO: AtomicBool = AtomicBool::new(false);

/// Publica as escolhas das configurações a cada quadro: dica simples e movimento reduzido.
pub fn definir(simples: bool, reduzir_movimento: bool) {
    SIMPLES.store(simples, Ordering::Relaxed);
    REDUZIDO.store(reduzir_movimento, Ordering::Relaxed);
}

/// A dica simples está ligada?
pub fn simples() -> bool {
    SIMPLES.load(Ordering::Relaxed)
}

/// Papel de cada forma, para o desenho escolher a cor no tema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Papel {
    /// o que já existe
    Base,
    /// o que o comando produz
    Resultado,
    /// linha de apoio (eixo, plano de espelho, seta)
    Guia,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Forma {
    Poligono(Vec<[f32; 2]>, Papel, bool),
    Circulo([f32; 2], f32, Papel, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cena {
    Extrusao,
    Revolucao,
    Furo,
    Arredondar,
    Chanfro,
    Casca,
    Padrao,
    Espelho,
    Dobra,
    /// B614: o meio da peça comprida sai e as pontas se aproximam
    Interrompida,
    /// B614: o contorno abre e a face cortada aparece dentro dele
    CorteLocal,
    /// B614: a vista nova sai perpendicular à face inclinada
    Auxiliar,
    /// cota entre dois alvos: os dois elementos acendem e a linha de cota abre entre eles (B185)
    Cota,
    /// raio ou diâmetro: a linha sai do centro até a borda
    CotaRaio,
    /// ângulo: o arco abre entre as duas arestas
    CotaAngulo,
    /// B159: bancada Simulação, sempre o mesmo braço engastado visto de lado
    SimEstudo,
    SimFixar,
    SimForca,
    SimPressao,
    SimPeso,
    SimCalcular,
    SimResultado,
    /// B603: o fluido contorna a peça, enche a grade e passa pela garganta
    EscEstudo,
    EscCalcular,
    EscResultado,
    /// comandos da bancada Compósitos, na ordem da barra
    Lam(u8),
    /// comandos da bancada Ergonomia, na ordem da barra
    Erg(u8),
    Generica,
}

/// Cena própria dos comandos da bancada Simulação.
fn cena_de_simulacao(n: &str) -> Option<Cena> {
    Some(match n {
        "sim_estudo" => Cena::SimEstudo,
        "sim_fixar" => Cena::SimFixar,
        "sim_forca" => Cena::SimForca,
        "sim_pressao" => Cena::SimPressao,
        "sim_peso" => Cena::SimPeso,
        "sim_calcular" => Cena::SimCalcular,
        "sim_resultado" => Cena::SimResultado,
        "esc_estudo" => Cena::EscEstudo,
        "esc_calcular" => Cena::EscCalcular,
        "esc_resultado" => Cena::EscResultado,
        "lam_molde" => Cena::Lam(0),
        "lam_camada" => Cena::Lam(1),
        "lam_corte" => Cena::Lam(2),
        "lam_fibras" => Cena::Lam(3),
        "lam_livro" => Cena::Lam(4),
        "lam_solido" => Cena::Lam(5),
        "erg_manequim" => Cena::Erg(0),
        "erg_postura" => Cena::Erg(1),
        "erg_alcance" => Cena::Erg(2),
        "erg_conforto" => Cena::Erg(3),
        "erg_avaliar" => Cena::Erg(4),
        "erg_animar" => Cena::Erg(5),
        "erg_relatorio" => Cena::Erg(6),
        _ => return None,
    })
}

/// Trecho `a..b` da animação, de 0 a 1.
fn trecho(p: f32, a: f32, b: f32) -> f32 {
    ((p - a) / (b - a)).clamp(0., 1.)
}

const BRACO: [f32; 4] = [0.24, 0.84, 0.44, 0.60];

/// O braço em `n` blocos, caído de `flecha` na ponta (forma da viga engastada com carga na ponta).
/// Os `cheios` primeiros saem pintados como resultado.
fn braco(n: usize, flecha: f32, cheios: usize) -> Vec<Forma> {
    let [x0, x1, y0, y1] = BRACO;
    let desce = |t: f32| flecha * t * t * (3. - t) / 2.;
    (0..n)
        .map(|i| {
            let (a, b) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let x = |t: f32| x0 + (x1 - x0) * t;
            let q = vec![[x(a), y0 + desce(a)], [x(b), y0 + desce(b)], [x(b), y1 + desce(b)], [x(a), y1 + desce(a)]];
            Forma::Poligono(q, if i < cheios { Papel::Resultado } else { Papel::Base }, i < cheios)
        })
        .collect()
}

/// Parede com o tracejado de apoio, de `f` = 0 (nada) a 1 (inteira).
fn apoio(f: f32, papel: Papel) -> Vec<Forma> {
    let [x0, _, y0, y1] = BRACO;
    let (alto, baixo) = (y0 - 0.14, y1 + 0.14);
    let fim = alto + (baixo - alto) * f;
    let mut v = vec![];
    if f > 0.02 {
        v.push(Forma::Poligono(vec![[x0, alto], [x0, fim]], papel, false));
        let n = (6. * f) as usize;
        v.extend((0..n).map(|i| alto + (baixo - alto) * (i as f32 + 0.5) / 6.).map(|y| Forma::Poligono(vec![[x0, y], [x0 - 0.05, y + 0.06]], papel, false)));
    }
    v
}

/// Seta de `a` até `b`, com ponta.
fn seta(a: [f32; 2], b: [f32; 2], papel: Papel) -> Vec<Forma> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-6);
    let u = [d[0] / l, d[1] / l];
    let k = 0.06f32.min(l);
    let base = [b[0] - u[0] * k, b[1] - u[1] * k];
    let lado = |s: f32| [base[0] - u[1] * k * 0.5 * s, base[1] + u[0] * k * 0.5 * s];
    vec![Forma::Poligono(vec![a, base], papel, false), Forma::Poligono(vec![b, lado(1.), lado(-1.)], papel, true)]
}

/// Linha de corrente na altura `y`, desenhada até `f` (0 a 1): abre em volta da peça (`abre` > 0) ou
/// aperta na garganta (`abre` < 0).
fn corrente(y: f32, f: f32, abre: f32) -> Vec<[f32; 2]> {
    let n = (24. * f).round() as usize;
    (0..=n).map(|i| i as f32 / 24.).map(|x| {
        let sino = (-((x - 0.5) / 0.16).powi(2)).exp();
        let d = y - 0.5;
        [0.04 + 0.92 * x, 0.5 + if abre > 0. { d + abre * d.signum() * sino * (-d.abs() * 4.).exp() } else { d * (1. + abre * sino) }]
    }).collect()
}

/// Quadro das cenas do escoamento (B603).
fn quadro_escoamento(c: Cena, p: f32) -> Vec<Forma> {
    let mut v = vec![];
    match c {
        Cena::EscEstudo => {
            v.push(Forma::Circulo([0.5, 0.5], 0.13, Papel::Base, true));
            for y in [0.14, 0.28, 0.42, 0.58, 0.72, 0.86] {
                v.push(Forma::Poligono(corrente(y, p.max(0.05), 0.16), Papel::Resultado, false));
            }
        }
        // a grade enche da entrada para a saída
        Cena::EscCalcular => {
            let cheias = (8. * p).round() as usize;
            for i in 0..8 {
                for j in 0..4 {
                    let (x, y) = (0.08 + 0.105 * i as f32, 0.24 + 0.13 * j as f32);
                    let q = vec![[x, y], [x + 0.105, y], [x + 0.105, y + 0.13], [x, y + 0.13]];
                    v.push(Forma::Poligono(q, if i < cheias { Papel::Resultado } else { Papel::Base }, i < cheias));
                }
            }
        }
        // o duto aperta e as gotas passam
        _ => {
            for y in [0.12, 0.88] {
                v.push(Forma::Poligono(corrente(y, 1., -0.5), Papel::Base, false));
            }
            for y in [0.3, 0.5, 0.7] {
                let l = corrente(y, 1., -0.5);
                v.push(Forma::Circulo(l[(24. * p).round() as usize], 0.035, Papel::Resultado, true));
                v.push(Forma::Poligono(l, Papel::Guia, false));
            }
        }
    }
    v
}

/// Quadro das cenas da bancada Simulação: antes, ação e resultado.
fn quadro_simulacao(c: Cena, p: f32) -> Vec<Forma> {
    let [x0, x1, y0, y1] = BRACO;
    let meio = (y0 + y1) / 2.;
    let mut v = vec![];
    match c {
        // o caminho inteiro: prende, carrega, entorta
        Cena::SimEstudo => {
            let (f, s, r) = (trecho(p, 0., 0.3), trecho(p, 0.3, 0.6), trecho(p, 0.6, 1.));
            v.extend(braco(6, 0.14 * r, if r > 0. { 3 } else { 0 }));
            v.extend(apoio(f, Papel::Resultado));
            if s > 0. {
                let y = y0 + 0.14 * r;
                v.extend(seta([x1 - 0.02, y - 0.3], [x1 - 0.02, y - 0.3 + 0.29 * s], Papel::Resultado));
            }
        }
        // o cursor chega na face e o apoio aparece
        Cena::SimFixar => {
            let (vai, f) = (trecho(p, 0., 0.45), trecho(p, 0.45, 1.));
            v.extend(braco(1, 0., 0));
            v.extend(apoio(f, Papel::Resultado));
            v.push(Forma::Circulo([0.6 + (x0 - 0.6) * vai, 0.88 + (meio - 0.88) * vai], 0.045, Papel::Guia, true));
        }
        // a seta desce na ponta e o braço cede
        Cena::SimForca => {
            let (s, r) = (trecho(p, 0., 0.55), trecho(p, 0.55, 1.));
            v.extend(braco(6, 0.16 * r, 0));
            v.extend(apoio(1., Papel::Base));
            let y = y0 + 0.16 * r;
            v.extend(seta([x1 - 0.02, y - 0.36], [x1 - 0.02, y - 0.36 + 0.35 * s.max(0.2)], Papel::Resultado));
        }
        // várias setas iguais, uma ao lado da outra
        Cena::SimPressao => {
            let (s, r) = (trecho(p, 0., 0.55), trecho(p, 0.55, 1.));
            v.extend(braco(6, 0.12 * r, 0));
            v.extend(apoio(1., Papel::Base));
            for i in 0..5 {
                let t = (i as f32 + 0.5) / 5.;
                let (x, y) = (x0 + (x1 - x0) * t, y0 + 0.12 * r * t * t * (3. - t) / 2.);
                v.extend(seta([x, y - 0.26], [x, y - 0.26 + 0.25 * s.max(0.2)], Papel::Resultado));
            }
        }
        // o peso sai do centro da peça para baixo
        Cena::SimPeso => {
            let (s, r) = (trecho(p, 0., 0.55), trecho(p, 0.55, 1.));
            let (x, y) = ((x0 + x1) / 2., meio + 0.03 * r);
            v.extend(braco(6, 0.1 * r, 0));
            v.extend(apoio(1., Papel::Base));
            v.push(Forma::Circulo([x, y], 0.035, Papel::Resultado, true));
            v.extend(seta([x, y], [x, y + 0.08 + 0.26 * s], Papel::Resultado));
        }
        // a peça vira blocos e eles são resolvidos um a um
        Cena::SimCalcular => {
            v.extend(braco(10, 0., (10. * p).round() as usize));
            v.extend(apoio(1., Papel::Base));
            v.push(Forma::Poligono(vec![[x0, 0.86], [x1, 0.86], [x1, 0.92], [x0, 0.92]], Papel::Base, false));
            if p > 0.02 {
                v.push(Forma::Poligono(vec![[x0, 0.86], [x0 + (x1 - x0) * p, 0.86], [x0 + (x1 - x0) * p, 0.92], [x0, 0.92]], Papel::Resultado, true));
            }
        }
        // a deformada cresce sobre o contorno original
        _ => {
            v.push(Forma::Poligono(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], Papel::Guia, false));
            v.extend(braco(8, 0.24 * p, 4));
            v.extend(apoio(1., Papel::Base));
        }
    }
    v
}

/// A família das cotas (PMI 3D e desenho): todas mostram a mesma ideia, escolher os alvos e ver a
/// medida aparecer, cada uma com o seu traço.
fn cena_de_cota(n: &str) -> Option<Cena> {
    let cota = n.starts_with("cota_") || n.starts_with("des_cota") || matches!(n, "pmi_linear" | "pmi_raio" | "pmi_diametro" | "pmi_angulo" | "pmi_ordenada" | "pmi_cadeia" | "pmi_base" | "pmi_arco" | "pmi_feature" | "sk_cota" | "sk_auto_cota");
    if !cota {
        return None;
    }
    Some(if n.contains("raio") || n.contains("diametro") || n.ends_with("_r") || n.ends_with("_d") || n == "pmi_feature" {
        Cena::CotaRaio
    } else if n.contains("ang") || n == "pmi_arco" {
        Cena::CotaAngulo
    } else {
        Cena::Cota
    })
}

/// Cena de um comando, pelo nome do ícone.
pub fn cena_do_icone(icone: &str) -> Cena {
    let n = icone.to_lowercase();
    let tem = |t: &[&str]| t.iter().any(|x| n.contains(x));
    if let Some(c) = cena_de_cota(&n).or_else(|| cena_de_simulacao(&n)) {
        c
    } else if n == "des_interrompida" {
        Cena::Interrompida
    } else if n == "des_corte_local" {
        Cena::CorteLocal
    } else if n == "des_auxiliar" {
        Cena::Auxiliar
    } else if tem(&["revol", "giro"]) {
        Cena::Revolucao
    } else if tem(&["extru", "aba_", "nervura", "protrus"]) || n == "aba" {
        Cena::Extrusao
    } else if tem(&["furo", "hole", "rebaixo", "rasgo"]) {
        Cena::Furo
    } else if tem(&["chanfro"]) {
        Cena::Chanfro
    } else if tem(&["filete", "arestas_selecionar", "raio"]) {
        Cena::Arredondar
    } else if tem(&["casca", "shell", "espessura"]) {
        Cena::Casca
    } else if tem(&["padrao", "pattern", "matriz"]) {
        Cena::Padrao
    } else if tem(&["espelho", "mirror", "simetria"]) {
        Cena::Espelho
    } else if tem(&["dobra", "desdobrar", "bend", "sm_"]) {
        Cena::Dobra
    } else {
        Cena::Generica
    }
}

/// Ritmo da repetição: o quadro vai de 0 a 1 em 2,2 s, pára um instante no fim e recomeça.
pub const CICLO_S: f64 = 3.0;
const SUBIDA_S: f64 = 2.2;

/// Posição 0..1 da cena no tempo `t` (segundos), com folga parada no fim e suavização.
pub fn progresso(t: f64) -> f32 {
    let x = (t.rem_euclid(CICLO_S) / SUBIDA_S).clamp(0., 1.) as f32;
    x * x * (3. - 2. * x)
}

fn retangulo(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// Formas da cena no instante `p` (0..1), todas dentro do quadrado unitário.
pub fn quadro(c: Cena, p: f32) -> Vec<Forma> {
    use Forma::{Circulo, Poligono};
    use Papel::{Base, Guia, Resultado};
    let p = p.clamp(0., 1.);
    match c {
        Cena::Extrusao => {
            // perfil no chão e o prisma subindo, com a tampa de cima acompanhando
            let (x0, x1, base) = (0.22, 0.62, 0.80);
            let alt = 0.50 * p;
            let dx = 0.18;
            let dy = 0.12;
            let topo = base - alt;
            vec![
                Poligono(vec![[x0, base], [x1, base], [x1 + dx, base - dy], [x0 + dx, base - dy]], Base, false),
                Poligono(vec![[x0, topo], [x1, topo], [x1, base], [x0, base]], Resultado, true),
                Poligono(vec![[x1, topo], [x1 + dx, topo - dy], [x1 + dx, base - dy], [x1, base]], Resultado, true),
                Poligono(vec![[x0, topo], [x1, topo], [x1 + dx, topo - dy], [x0 + dx, topo - dy]], Resultado, true),
                Poligono(vec![[0.12, base], [0.12, 0.30]], Guia, false),
            ]
        }
        Cena::Revolucao => {
            // meio perfil à direita do eixo e o corpo abrindo para a esquerda
            let eixo = 0.5;
            let largura = 0.28;
            vec![
                Poligono(vec![[eixo, 0.1], [eixo, 0.9]], Guia, false),
                Poligono(retangulo(eixo, 0.25, eixo + largura, 0.75), Base, false),
                Poligono(retangulo(eixo - largura * p, 0.25, eixo, 0.75), Resultado, true),
                Circulo([eixo, 0.25], 0.03 + largura * p * 0.5, Resultado, false),
            ]
        }
        Cena::Furo => {
            // a placa e o furo abrindo, com a seta da broca descendo
            let r = 0.16 * p;
            vec![
                Poligono(retangulo(0.15, 0.45, 0.85, 0.80), Base, false),
                Circulo([0.5, 0.62], r, Resultado, true),
                Poligono(vec![[0.5, 0.12 + 0.2 * p], [0.5, 0.40]], Guia, false),
            ]
        }
        Cena::Arredondar | Cena::Chanfro => {
            // o canto vivo é trocado por um arco (filete) ou por um corte reto (chanfro)
            let (x0, y0, x1, y1) = (0.2, 0.2, 0.8, 0.8);
            let r = 0.22 * p;
            let mut pts = vec![[x0, y0], [x1, y0], [x1, y1 - r]];
            if c == Cena::Arredondar {
                for i in 0..=8 {
                    let a = i as f32 / 8. * std::f32::consts::FRAC_PI_2;
                    pts.push([x1 - r + r * a.cos(), y1 - r + r * a.sin()]);
                }
            } else {
                pts.push([x1 - r, y1]);
            }
            pts.push([x0, y1]);
            vec![Poligono(retangulo(x0, y0, x1, y1), Guia, false), Poligono(pts, Resultado, true)]
        }
        Cena::Casca => {
            let ins = 0.16 * p;
            vec![Poligono(retangulo(0.2, 0.2, 0.8, 0.8), Base, false), Poligono(retangulo(0.2 + ins, 0.2 + ins, 0.8 - ins, 0.8 - ins), Resultado, true)]
        }
        Cena::Padrao => {
            // a semente e as cópias que vão aparecendo em fila
            let n = 1 + (p * 4.0).floor() as usize;
            let mut v = vec![Circulo([0.2, 0.5], 0.08, Base, true)];
            for i in 1..n.min(5) {
                v.push(Circulo([0.2 + 0.15 * i as f32, 0.5], 0.08, Resultado, true));
            }
            v
        }
        Cena::Espelho => {
            // o triângulo da esquerda e a cópia que se abre do outro lado do plano
            let eixo = 0.5;
            let d = 0.08 + 0.22 * p;
            vec![
                Poligono(vec![[eixo, 0.1], [eixo, 0.9]], Guia, false),
                Poligono(vec![[eixo - 0.08, 0.3], [eixo - 0.30, 0.7], [eixo - 0.08, 0.7]], Base, true),
                Poligono(vec![[eixo + 0.08, 0.3], [eixo + d + 0.0, 0.7], [eixo + 0.08, 0.7]], Resultado, true),
            ]
        }
        Cena::Dobra => {
            // faixa plana e a aba da direita girando em torno da linha de dobra
            let a = p * std::f32::consts::FRAC_PI_2;
            let (hx, hy) = (0.55, 0.70);
            let comp = 0.30;
            vec![
                Poligono(retangulo(0.12, hy - 0.04, hx, hy), Base, true),
                Poligono(vec![[hx, hy], [hx + comp * a.cos(), hy - comp * a.sin()], [hx + comp * a.cos(), hy - comp * a.sin() - 0.04], [hx, hy - 0.04]], Resultado, true),
                Poligono(vec![[hx, 0.15], [hx, 0.85]], Guia, false),
            ]
        }
        Cena::Cota => {
            // a peça, os dois alvos acesos e a linha de cota abrindo entre eles, com as setas
            let (a, b, y) = (0.22, 0.78, 0.30);
            let m = 0.5;
            let meia = (b - a) / 2. * p;
            let mut v = vec![
                Poligono(retangulo(a, 0.50, b, 0.85), Base, false),
                Poligono(vec![[a, 0.50], [a, y - 0.06]], Guia, false),
                Poligono(vec![[b, 0.50], [b, y - 0.06]], Guia, false),
                Circulo([a, 0.50], 0.035, Resultado, true),
                Circulo([b, 0.50], 0.035, Resultado, true),
            ];
            if p > 0.02 {
                v.push(Poligono(vec![[m - meia, y], [m + meia, y]], Resultado, false));
                v.push(Poligono(vec![[m - meia, y], [m - meia + 0.05, y - 0.03], [m - meia + 0.05, y + 0.03]], Resultado, true));
                v.push(Poligono(vec![[m + meia, y], [m + meia - 0.05, y - 0.03], [m + meia - 0.05, y + 0.03]], Resultado, true));
            }
            v
        }
        Cena::CotaRaio => {
            // o furo aceso e a linha de cota saindo do centro até a borda
            let (c, r) = ([0.42, 0.55], 0.25);
            let ang: f32 = -0.6;
            let fim = [c[0] + r * ang.cos() * p, c[1] + r * ang.sin() * p];
            let mut v = vec![Circulo(c, r, Base, false), Circulo(c, 0.02, Guia, true)];
            if p > 0.02 {
                v.push(Poligono(vec![c, fim], Resultado, false));
                v.push(Poligono(vec![fim, [0.86, 0.12 + 0.18 * (1. - p)]], Guia, false));
            }
            v
        }
        Cena::CotaAngulo => {
            // duas arestas que se encontram e o arco da cota abrindo de uma até a outra
            let (o, r) = ([0.18, 0.82], 0.45);
            let fim: f32 = -0.85;
            let mut v = vec![Poligono(vec![o, [0.92, 0.82]], Base, false), Poligono(vec![o, [o[0] + 0.62 * fim.cos(), o[1] + 0.62 * fim.sin()]], Base, false)];
            let n = 12;
            let arco: Vec<[f32; 2]> = (0..=n).map(|i| fim * p * i as f32 / n as f32).map(|a| [o[0] + r * a.cos(), o[1] + r * a.sin()]).collect();
            if p > 0.02 {
                v.push(Poligono(arco, Resultado, false));
            }
            v
        }
        Cena::SimEstudo | Cena::SimFixar | Cena::SimForca | Cena::SimPressao | Cena::SimPeso | Cena::SimCalcular | Cena::SimResultado => quadro_simulacao(c, p),
        Cena::EscEstudo | Cena::EscCalcular | Cena::EscResultado => quadro_escoamento(c, p),
        Cena::Interrompida => {
            // as duas pontas se aproximam e os traços de ruptura aparecem
            let d = 0.18 * p;
            let mut v = vec![
                Poligono(retangulo(0.06 + d, 0.40, 0.34 + d, 0.62), Resultado, false),
                Poligono(retangulo(0.66 - d, 0.40, 0.94 - d, 0.62), Resultado, false),
            ];
            if p < 0.6 {
                v.push(Poligono(vec![[0.34 + d, 0.40], [0.66 - d, 0.40]], Base, false));
                v.push(Poligono(vec![[0.34 + d, 0.62], [0.66 - d, 0.62]], Base, false));
            } else {
                for x in [0.34 + d, 0.66 - d] {
                    v.push(Poligono(vec![[x, 0.34], [x, 0.48], [x - 0.025, 0.50], [x + 0.025, 0.53], [x, 0.55], [x, 0.68]], Guia, false));
                }
            }
            v
        }
        Cena::CorteLocal => {
            let ang = |i: usize| i as f32 / 16. * std::f32::consts::TAU;
            let laco: Vec<[f32; 2]> = (0..=(16. * p) as usize).map(|i| [0.5 + 0.2 * ang(i).cos(), 0.52 + 0.14 * ang(i).sin()]).collect();
            let mut v = vec![Poligono(retangulo(0.15, 0.25, 0.85, 0.80), Base, false)];
            if laco.len() > 1 {
                v.push(Poligono(laco, Guia, false));
            }
            if p > 0.95 {
                v.extend([0.40f32, 0.50, 0.60].map(|x| Poligono(vec![[x - 0.04, 0.58], [x + 0.06, 0.46]], Resultado, false)));
            }
            v
        }
        Cena::Auxiliar => {
            // a cunha e a face inclinada saindo de lado, na largura verdadeira
            let (dx, dy) = (0.28 * p, -0.30 * p);
            let mut v = vec![Poligono(vec![[0.10, 0.85], [0.50, 0.85], [0.10, 0.50]], Base, false), Poligono(vec![[0.10, 0.50], [0.50, 0.85]], Guia, false)];
            if p > 0.05 {
                v.push(Poligono(vec![[0.10 + dx, 0.50 + dy], [0.50 + dx, 0.85 + dy], [0.62 + dx, 0.72 + dy], [0.22 + dx, 0.37 + dy]], Resultado, true));
            }
            v
        }
        Cena::Lam(i) => quadro_laminado(i, p),
        Cena::Erg(i) => quadro_ergonomia(i, p),
        Cena::Generica => {
            // clique no item e o resultado aparecendo
            vec![
                Poligono(retangulo(0.2, 0.3, 0.8, 0.7), Base, false),
                Poligono(retangulo(0.2, 0.3, 0.2 + 0.6 * p, 0.7), Resultado, true),
                Circulo([0.2 + 0.6 * p, 0.5], 0.04, Guia, true),
            ]
        }
    }
}

/// Folha curva vista de lado, de `x0` a `x1`, com as pontas em `y`.
fn folha(x0: f32, x1: f32, y: f32) -> Vec<[f32; 2]> {
    (0..=16).map(|i| {
        let t = i as f32 / 16.;
        [x0 + (x1 - x0) * t, y - 0.8 * (t * (1. - t)) * 0.8]
    }).collect()
}

/// Bancada Compósitos: molde, camada, corte, fibras, livro e sólido.
fn quadro_laminado(i: u8, p: f32) -> Vec<Forma> {
    use Papel::*;
    let linha = |q: Vec<[f32; 2]>, c| Forma::Poligono(q, c, false);
    let mut v = vec![];
    match i {
        // o molde e a seta do 0° crescendo sobre ele
        0 => {
            v.push(linha(folha(0.12, 0.88, 0.75), Base));
            let x = 0.5 + 0.3 * p.max(0.05);
            v.push(linha(vec![[0.5, 0.45], [x, 0.45]], Resultado));
            v.push(linha(vec![[x - 0.05, 0.4], [x, 0.45], [x - 0.05, 0.5]], Resultado));
            v.push(Forma::Circulo([0.5, 0.59], 0.03, Guia, true));
        }
        // as camadas descem uma a uma
        1 => {
            v.push(linha(folha(0.12, 0.88, 0.9), Base));
            for k in 0..3 {
                let t = trecho(p, k as f32 / 3., (k + 1) as f32 / 3.);
                v.push(linha(folha(0.12, 0.88, 0.8 - 0.1 * k as f32 - 0.2 * (1. - t)), if t > 0. { Resultado } else { Guia }));
            }
        }
        // a pilha em corte ganha altura, mais no meio
        2 => {
            v.push(linha(vec![[0.08, 0.8], [0.92, 0.8]], Base));
            for k in 0..3 {
                let y = 0.8 - 0.1 * k as f32 * p;
                v.push(Forma::Poligono(retangulo(0.08, y - 0.1 * p.max(0.05), 0.92, y), Resultado, k % 2 == 0));
            }
            let y = 0.8 - 0.3 * p;
            v.push(Forma::Poligono(retangulo(0.35, y - 0.15 * p.max(0.05), 0.65, y), Resultado, true));
        }
        // as fibras aparecem da esquerda para a direita
        3 => {
            v.push(Forma::Poligono(retangulo(0.15, 0.2, 0.85, 0.8), Base, false));
            for k in 0..((7. * p).ceil() as usize).max(1) {
                let x = 0.2 + 0.1 * k as f32;
                v.push(linha(vec![[x, 0.75], [x, 0.25]], Resultado));
            }
        }
        // os cortes entram na folha
        4 => {
            v.push(Forma::Poligono(retangulo(0.25, 0.08, 0.75, 0.92), Base, false));
            for k in 0..((4. * p).ceil() as usize).max(1) {
                let y = 0.16 + 0.19 * k as f32;
                v.push(Forma::Poligono(retangulo(0.32, y, 0.44, y + 0.12), Resultado, true));
                v.push(linha(vec![[0.5, y + 0.06], [0.68, y + 0.06]], Base));
            }
        }
        // a folha ganha espessura
        _ => {
            let e = 0.22 * p.max(0.05);
            v.push(linha(folha(0.12, 0.88, 0.85), Base));
            v.push(linha(folha(0.12, 0.88, 0.85 - e), Resultado));
            v.push(linha(vec![[0.12, 0.85], [0.12, 0.85 - e]], Resultado));
            v.push(linha(vec![[0.88, 0.85], [0.88, 0.85 - e]], Resultado));
        }
    }
    v
}

/// Boneco de lado: cabeça, tronco, pernas e um braço até `mao`.
fn boneco(v: &mut Vec<Forma>, x: f32, inclina: f32, mao: [f32; 2], corpo: Papel, braco: Papel) {
    let linha = |q: Vec<[f32; 2]>, c| Forma::Poligono(q, c, false);
    let (quadril, ombro) = ([x, 0.55], [x + 0.18 * inclina, 0.3 + 0.08 * inclina]);
    v.push(linha(vec![quadril, ombro], corpo));
    v.push(Forma::Circulo([ombro[0] + 0.05 * inclina, ombro[1] - 0.12], 0.08, corpo, true));
    v.push(linha(vec![quadril, [x - 0.04, 0.9]], corpo));
    v.push(linha(vec![quadril, [x + 0.05, 0.9]], corpo));
    v.push(linha(vec![[ombro[0], ombro[1] + 0.05], mao], braco));
}

/// Bancada Ergonomia: manequim, postura, alcance, conforto, notas, sequência e relatório.
fn quadro_ergonomia(i: u8, p: f32) -> Vec<Forma> {
    use Papel::*;
    let linha = |q: Vec<[f32; 2]>, c| Forma::Poligono(q, c, false);
    let mesa = |v: &mut Vec<Forma>| {
        v.push(linha(vec![[0.55, 0.55], [0.92, 0.55]], Base));
        v.push(linha(vec![[0.86, 0.55], [0.86, 0.9]], Base));
    };
    let mut v = vec![];
    match i {
        // a pessoa chega à frente da mesa
        0 => {
            mesa(&mut v);
            let x = 0.15 + 0.22 * p;
            boneco(&mut v, x, 0., [x + 0.04, 0.6], Resultado, Resultado);
        }
        // o tronco inclina
        1 => boneco(&mut v, 0.45, p, [0.5 + 0.2 * p, 0.62], Base, Resultado),
        // a mão vai até o ponto da mesa
        2 => {
            mesa(&mut v);
            v.push(Forma::Circulo([0.6, 0.52], 0.03, Guia, false));
            boneco(&mut v, 0.37, 0., [0.4 + 0.2 * p, 0.62 - 0.1 * p], Base, Resultado);
        }
        // a cor sobe pelo corpo
        3 => {
            boneco(&mut v, 0.5, 0.6, [0.68, 0.6], Base, Base);
            v.push(Forma::Circulo([0.55, 0.45], 0.04 + 0.1 * p, Resultado, true));
        }
        // as notas entram uma a uma
        4 => {
            boneco(&mut v, 0.25, 0.5, [0.42, 0.6], Base, Base);
            for k in 0..((4. * p).ceil() as usize).max(1) {
                let y = 0.18 + 0.18 * k as f32;
                v.push(Forma::Poligono(retangulo(0.58, y, 0.64 + 0.06 * k as f32, y + 0.1), Resultado, true));
            }
        }
        // a curva do conforto se desenha
        5 => {
            v.push(linha(vec![[0.1, 0.1], [0.1, 0.9]], Base));
            v.push(linha(vec![[0.1, 0.9], [0.92, 0.9]], Base));
            let y = [0.25, 0.3, 0.65, 0.7, 0.4, 0.28];
            for k in 0..((5. * p).ceil() as usize).max(1) {
                let x = 0.14 + 0.15 * k as f32;
                v.push(linha(vec![[x, y[k]], [x + 0.15, y[k + 1]]], Resultado));
            }
        }
        // a página se preenche
        _ => {
            v.push(Forma::Poligono(retangulo(0.28, 0.06, 0.72, 0.94), Base, false));
            v.push(Forma::Circulo([0.38, 0.22], 0.06, Base, true));
            for k in 0..((5. * p).ceil() as usize).max(1) {
                let y = 0.4 + 0.1 * k as f32;
                v.push(linha(vec![[0.33, y], [0.67, y]], Resultado));
            }
        }
    }
    v
}

fn cor(papel: Papel, v: &egui::Visuals) -> Color32 {
    match papel {
        Papel::Base => v.widgets.noninteractive.fg_stroke.color,
        Papel::Resultado => crate::theme::accent(v),
        Papel::Guia => v.weak_text_color(),
    }
}

/// Desenha a cena do comando `icone` no tempo `t`, num quadro de `lado` pixels.
pub fn desenhar(ui: &mut egui::Ui, icone: &str, t: f64, lado: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(lado, lado * 0.6), egui::Sense::hover());
    let v = ui.visuals().clone();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6., v.extreme_bg_color);
    let pos = |q: [f32; 2]| -> Pos2 { Rect::from_min_size(rect.min, rect.size()).min + egui::vec2(q[0] * rect.width(), q[1] * rect.height()) };
    let escala = rect.height();
    // movimento reduzido: a cena pára no resultado, sem repetir
    let reduzido = REDUZIDO.load(Ordering::Relaxed);
    let prog = if reduzido { 1. } else { progresso(t) };
    for f in quadro(cena_do_icone(icone), prog) {
        match f {
            Forma::Poligono(pts, papel, cheio) => {
                let c = cor(papel, &v);
                let pts: Vec<Pos2> = pts.into_iter().map(pos).collect();
                if pts.len() == 2 {
                    p.line_segment([pts[0], pts[1]], Stroke::new(1.5, c));
                } else if cheio {
                    p.add(egui::Shape::convex_polygon(pts, c.gamma_multiply(0.35), Stroke::new(1.5, c)));
                } else {
                    p.add(egui::Shape::closed_line(pts, Stroke::new(1.5, c)));
                }
            }
            Forma::Circulo(c0, r, papel, cheio) => {
                let c = cor(papel, &v);
                let r = r * escala;
                if cheio {
                    p.circle(pos(c0), r, c.gamma_multiply(0.35), Stroke::new(1.5, c));
                } else {
                    p.circle_stroke(pos(c0), r, Stroke::new(1.5, c));
                }
            }
        }
    }
    if !reduzido {
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const TODAS: [Cena; 39] = [Cena::Interrompida, Cena::CorteLocal, Cena::Auxiliar, Cena::Extrusao, Cena::Revolucao, Cena::Furo, Cena::Arredondar, Cena::Chanfro, Cena::Casca, Cena::Padrao, Cena::Espelho, Cena::Dobra, Cena::Cota, Cena::CotaRaio, Cena::CotaAngulo, Cena::SimEstudo, Cena::SimFixar, Cena::SimForca, Cena::SimPressao, Cena::SimPeso, Cena::SimCalcular, Cena::SimResultado, Cena::EscEstudo, Cena::EscCalcular, Cena::EscResultado, Cena::Lam(0), Cena::Lam(1), Cena::Lam(2), Cena::Lam(3), Cena::Lam(4), Cena::Lam(5), Cena::Erg(0), Cena::Erg(1), Cena::Erg(2), Cena::Erg(3), Cena::Erg(4), Cena::Erg(5), Cena::Erg(6), Cena::Generica];

    fn pontos(f: &Forma) -> Vec<[f32; 2]> {
        match f {
            Forma::Poligono(p, ..) => p.clone(),
            Forma::Circulo(c, r, ..) => vec![[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]],
        }
    }

    #[test]
    fn toda_cena_anima_de_fato_e_cabe_no_quadro() {
        for c in TODAS {
            let (a, b) = (quadro(c, 0.0), quadro(c, 1.0));
            assert_ne!(a, b, "{c:?} não muda entre o começo e o fim");
            for p in [0.0, 0.25, 0.5, 0.75, 1.0] {
                for f in quadro(c, p) {
                    for q in pontos(&f) {
                        assert!((-0.001..=1.001).contains(&q[0]) && (-0.001..=1.001).contains(&q[1]), "{c:?} p={p} sai do quadro: {q:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn icone_leva_a_cena_da_sua_familia() {
        assert_eq!(cena_do_icone("extrusao"), Cena::Extrusao);
        assert_eq!(cena_do_icone("revolucao"), Cena::Revolucao);
        assert_eq!(cena_do_icone("furo_simples"), Cena::Furo);
        assert_eq!(cena_do_icone("chanfro"), Cena::Chanfro);
        assert_eq!(cena_do_icone("arestas_selecionar"), Cena::Arredondar);
        assert_eq!(cena_do_icone("sm_desdobrar"), Cena::Dobra);
        assert_eq!(cena_do_icone("qualquer_coisa"), Cena::Generica);
    }

    /// B159: cada comando da bancada Simulação tem a sua cena, sem repetir.
    #[test]
    fn todo_comando_de_simulacao_tem_cena_propria() {
        let mut vistas = vec![];
        for i in crate::ajuda_cmd::comandos().iter().filter(|i| i.icon.starts_with("sim_") || i.icon.starts_with("esc_")) {
            let c = cena_do_icone(i.icon);
            assert!(c != Cena::Generica && !vistas.contains(&c), "{}", i.icon);
            vistas.push(c);
        }
        assert_eq!(vistas.len(), 10);
    }

    /// B185: toda cota do catálogo (PMI 3D, desenho e sketch) tem a animação de cota na dica, e o
    /// raio não cai mais na cena do filete por causa do nome.
    #[test]
    fn toda_cota_do_catalogo_tem_animacao_de_cota() {
        for n in ["pmi_linear", "pmi_ordenada", "pmi_cadeia", "pmi_base", "des_cota_h", "des_cota_v", "des_cota_al", "des_cota_inteligente", "cota_horizontal", "sk_cota"] {
            assert_eq!(cena_do_icone(n), Cena::Cota, "{n}");
        }
        for n in ["pmi_raio", "pmi_diametro", "pmi_feature", "des_cota_r", "des_cota_d", "cota_raio", "cota_diametro"] {
            assert_eq!(cena_do_icone(n), Cena::CotaRaio, "{n}");
        }
        for n in ["pmi_angulo", "pmi_arco", "des_cota_ang", "cota_angulo"] {
            assert_eq!(cena_do_icone(n), Cena::CotaAngulo, "{n}");
        }
        assert_eq!(cena_do_icone("filete"), Cena::Arredondar);
    }

    #[test]
    fn progresso_sobe_para_no_fim_e_recomeca() {
        assert_eq!(progresso(0.0), 0.0);
        assert!((progresso(1.1) - 0.5).abs() < 1e-3);
        assert_eq!(progresso(2.6), 1.0, "parado no fim do ciclo");
        assert!(progresso(CICLO_S + 0.01) < 0.01, "recomeça");
    }

    #[test]
    fn dica_simples_liga_e_desliga() {
        definir(true, false);
        assert!(simples());
        definir(false, false);
        assert!(!simples());
    }
}
