// SPDX-License-Identifier: LGPL-2.1-or-later
//! Otimização topológica por densidade (B133): tira material de onde ele trabalha pouco, com o volume
//! final fixado, até a peça ficar o mais rígida possível.
//!
//! Método SIMP: cada elemento tem uma densidade de 0 a 1 e a rigidez cai com o cubo dela, então meio
//! termo não compensa. Um filtro mistura vizinhos (sem ele nascem xadrez e barras da largura de um
//! elemento) e o critério de ótimo redistribui o material a cada volta. A saída é uma malha fechada, na
//! densidade que dá o volume pedido: é um rascunho para modelar por cima, não a peça pronta.

use super::*;
use crate::sistema::escalar;

/// Elementos aceitos: a rigidez de cada um fica na memória.
pub const MAX_ELEMENTOS: usize = 12_000;
/// Rigidez do vazio, em relação ao cheio: só evita a matriz singular.
const VAZIO: f64 = 1e-6;
const EXPOENTE: f64 = 3.;
/// Quanto a densidade pode mudar por volta.
const PASSO: f64 = 0.2;

#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    /// parte do volume que fica, de 0 a 1
    pub fracao: f64,
    /// raio do filtro em mm; 0 = 1,5 elemento
    pub raio: f64,
    /// máximo de voltas
    pub rodadas: usize,
    /// faces que ficam com material, além das presas e das carregadas
    pub manter: Vec<u32>,
}

impl Default for Pedido {
    fn default() -> Self {
        Pedido { fracao: 0.4, raio: 0., rodadas: 40, manter: vec![] }
    }
}

/// Densidade final de um elemento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Densidade {
    pub centro: [f64; 3],
    pub volume: f64,
    pub valor: f64,
}

#[derive(Clone, Debug)]
pub struct Topologia {
    /// superfície fechada do material que fica
    pub malha: MalhaFechada,
    pub densidades: Vec<Densidade>,
    /// volume pedido e o obtido nas densidades e na malha, em fração do original
    pub pedida: f64,
    pub fracao: f64,
    pub fracao_malha: f64,
    /// flexibilidade (trabalho das cargas) da peça inteira, da partida uniforme e do resultado
    pub flex_inteira: f64,
    pub flex_uniforme: f64,
    pub flex_final: f64,
    pub rodadas: usize,
    /// a mudança entre voltas ficou abaixo de 1 %
    pub estabilizou: bool,
    /// pedaços separados na malha: mais de um pede volume maior
    pub partes: usize,
    pub inteira: Resultado,
}

/// O peso próprio, se houver, entra como o da peça inteira: a favor da segurança.
pub fn otimizar(m: &Modelo, apoios: &[Apoio], pedido: &Pedido, ctl: &Controle) -> Result<Topologia, ErroSim> {
    if !(0.05..=0.95).contains(&pedido.fracao) {
        return Err(ErroSim::Incompleto("volume final entre 5 % e 95 %".into()));
    }
    let mut saida: Option<Topologia> = None;
    let inteira = Interno.com_passo(m, apoios, None, ctl, &mut |s| {
        let (sol, t) = rodar(s, apoios, pedido)?;
        saida = Some(t);
        Ok(sol)
    })?;
    let mut t = saida.ok_or_else(|| ErroSim::Incompleto("otimização sem resposta".into()))?;
    t.inteira = inteira;
    Ok(t)
}

/// Vizinhos de cada elemento e o peso deles no filtro (já com o volume e somando 1).
type Filtro = Vec<Vec<(u32, f64)>>;

fn filtrar(f: &Filtro, x: &[f64], cheio: &[bool]) -> Vec<f64> {
    f.iter().zip(cheio).map(|(v, c)| if *c { 1. } else { v.iter().map(|(i, w)| w * x[*i as usize]).sum() }).collect()
}

fn rodar(s: &mut Sistema, apoios: &[Apoio], pedido: &Pedido) -> Result<(Solucao, Topologia), ErroSim> {
    let (g, mt, (lambda, mu)) = (s.g, s.mt, s.lame);
    let ne = mt.elems.len();
    if ne > MAX_ELEMENTOS {
        return Err(ErroSim::MalhaGrande { nos: ne, maximo: MAX_ELEMENTOS });
    }
    let quieto = calado(s.ctl);
    let primeira = resolver(s.a, s.b, &mt.pos_livres, 1e-9, &quieto)?;
    let flex_inteira = escalar(s.b, &primeira.x);

    // ---- volume, centro e rigidez de cada elemento
    let mut centro = vec![];
    let mut volume = vec![];
    for el in &mt.elems {
        let (d, c) = (g.dim(el.celula), g.ijk(el.celula));
        let (mut v, mut p) = (0., [0.; 3]);
        for (x, w) in pontos_da_celula(g, el.celula) {
            v += w;
            for k in 0..3 {
                p[k] += w * (g.linhas[k][c[k]] + (x[k] + 1.) / 2. * d[k]);
            }
        }
        volume.push(v);
        centro.push(p.map(|x| x / v));
    }
    let total: f64 = volume.iter().sum();
    let (lo, hi) = caixa(&g.pos);
    let tam = norma(sub(hi, lo));
    // células cheias iguais dividem a mesma matriz
    let mut unicas: Vec<Vec<[f64; 9]>> = vec![];
    let mut iguais: HashMap<[i64; 3], usize> = HashMap::new();
    let mut qual = vec![0usize; ne];
    let mut fazer: Vec<u32> = vec![];
    for (i, el) in mt.elems.iter().enumerate() {
        let proximo = fazer.len();
        qual[i] = if el.t.is_none() && g.celulas[el.celula] == Celula::Cheia {
            *iguais.entry(g.dim(el.celula).map(|v| (v / tam * 1e9).round() as i64)).or_insert(proximo)
        } else {
            proximo
        };
        if qual[i] == proximo {
            fazer.push(i as u32);
        }
    }
    for lote in fazer.chunks(1024) {
        if s.ctl.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        unicas.extend(em_paralelo(lote, |i| {
            let el = &mt.elems[*i as usize];
            reduzir(el, &rigidez(g.dim(el.celula), &pontos_da_celula(g, el.celula), lambda, mu))
        }));
    }
    // a matriz sem o material: só as molas da fixação
    for (i, el) in mt.elems.iter().enumerate() {
        somar_elemento(s.a, el, &unicas[qual[i]], -1.);
    }
    let molas = s.a.val.clone();

    // ---- o que não pode sumir: onde a peça é presa e carregada
    let mut cheio = vec![false; ne];
    for p in &g.pecas {
        let f = s.malha.face[p.tri as usize];
        let carregada = s.m.cargas.iter().any(|c| matches!(c, Carga::Forca { faces, .. } | Carga::Pressao { faces, .. } if faces.contains(&f)));
        if carregada || s.m.fixas.contains(&f) || pedido.manter.contains(&f) || apoios.iter().any(|a| a.face == f) {
            if let Some(e) = elemento_da_peca(g, mt, p.celula) {
                cheio[e as usize] = true;
            }
        }
    }
    let obrigatorio: f64 = volume.iter().zip(&cheio).filter(|x| *x.1).map(|x| x.0).sum();
    let livre = total - obrigatorio;
    let alvo = pedido.fracao * total;
    if obrigatorio >= alvo * 0.98 || livre <= 0. {
        return Err(ErroSim::Incompleto(format!("volume maior: só as faces presas e carregadas já usam {:.0} % da peça", obrigatorio / total * 100.)));
    }

    // ---- filtro
    let raio = if pedido.raio > 0. { pedido.raio } else { 1.5 * g.lados().0 };
    let ids: Vec<u32> = (0..ne as u32).collect();
    let filtro: Filtro = em_paralelo(&ids, |i| {
        let c: V3 = centro[*i as usize];
        let mut v: Vec<(u32, f64)> = (0..ne).filter_map(|j| Some(raio - norma(sub(centro[j], c))).filter(|w| *w > 0.).map(|w| (j as u32, w * volume[j]))).collect();
        let soma: f64 = v.iter().map(|x| x.1).sum();
        v.iter_mut().for_each(|x| x.1 /= soma);
        v
    });
    let volume_de = |x: &[f64]| -> f64 { filtrar(&filtro, x, &cheio).iter().zip(&volume).map(|(r, v)| r * v).sum() };
    // quanto o volume muda com cada variável
    let mut dv = vec![0.; ne];
    for (e, viz) in filtro.iter().enumerate().filter(|x| !cheio[x.0]) {
        for (i, w) in viz {
            dv[*i as usize] += w * volume[e];
        }
    }

    let mut x: Vec<f64> = cheio.iter().map(|c| if *c { 1. } else { (alvo - obrigatorio) / livre }).collect();
    let mut flex = vec![];
    let mut estabilizou = false;
    let mut rodadas = 0;
    // resolve com as densidades de agora e devolve o trabalho e a sensibilidade de cada densidade
    let mut resolver_densidade = |ro: &[f64]| -> Result<(f64, Vec<f64>), ErroSim> {
        s.a.val.clone_from(&molas);
        for (i, el) in mt.elems.iter().enumerate() {
            somar_elemento(s.a, el, &unicas[qual[i]], VAZIO + (1. - VAZIO) * ro[i].powf(EXPOENTE));
        }
        let sol = resolver(s.a, s.b, &mt.pos_livres, 1e-7, &quieto)?;
        let dc = em_paralelo(&ids, |i| {
            let i = *i as usize;
            if cheio[i] {
                return 0.;
            }
            let (nos, k) = (&mt.elems[i].nos, &unicas[qual[i]]);
            let n = nos.len();
            let mut e = 0f64;
            for (p, np) in nos.iter().enumerate() {
                let up = sol.x[*np as usize];
                for (q, nq) in nos.iter().enumerate() {
                    let (b, uq) = (&k[p * n + q], sol.x[*nq as usize]);
                    e += (0..3).map(|r| up[r] * (b[r * 3] * uq[0] + b[r * 3 + 1] * uq[1] + b[r * 3 + 2] * uq[2])).sum::<f64>();
                }
            }
            // sinal trocado: quanto a flexibilidade cai por densidade a mais
            EXPOENTE * (1. - VAZIO) * ro[i].powf(EXPOENTE - 1.) * e.max(0.)
        });
        Ok((escalar(s.b, &sol.x), dc))
    };
    for rodada in 1..=pedido.rodadas.max(1) {
        if quieto.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        let (c, dc) = resolver_densidade(&filtrar(&filtro, &x, &cheio))?;
        flex.push(c);
        let mut ganho = vec![0.; ne];
        for (e, viz) in filtro.iter().enumerate() {
            for (i, w) in viz {
                ganho[*i as usize] += w * dc[e];
            }
        }
        // critério de ótimo: o mesmo ganho por volume em todo lugar; a bisseção acerta o volume
        let nova = |l: f64| -> Vec<f64> {
            (0..ne)
                .map(|i| {
                    if cheio[i] || dv[i] <= 0. {
                        return x[i];
                    }
                    (x[i] * (ganho[i] / (l * dv[i])).sqrt()).clamp((x[i] - PASSO).max(0.), (x[i] + PASSO).min(1.))
                })
                .collect()
        };
        let maior = (0..ne).filter(|i| dv[*i] > 0.).map(|i| ganho[i] / dv[i]).fold(0., f64::max);
        if maior <= 0. {
            return Err(ErroSim::Incompleto("carga que chegue ao material livre".into()));
        }
        let (mut a, mut b) = (maior * 1e-12, maior * 1e4);
        for _ in 0..80 {
            let l = (a * b).sqrt();
            if volume_de(&nova(l)) > alvo {
                a = l;
            } else {
                b = l;
            }
        }
        let y = nova(b);
        let mudou = x.iter().zip(&y).map(|(p, q)| (p - q).abs()).fold(0., f64::max);
        x = y;
        rodadas = rodada;
        s.ctl.progresso(0.05 + 0.9 * rodada as f32 / pedido.rodadas.max(1) as f32);
        if mudou < 0.01 {
            estabilizou = true;
            break;
        }
    }
    let ro = filtrar(&filtro, &x, &cheio);
    let (flex_final, _) = resolver_densidade(&ro)?;

    // ---- malha na densidade que fecha o volume
    let mut campo = vec![0.; g.celulas.len()];
    for (i, el) in mt.elems.iter().enumerate() {
        let fracao = match g.celulas[el.celula] {
            Celula::Cortada(k) => g.cortadas[k as usize].fracao,
            _ => 1.,
        };
        campo[el.celula] = ro[i] * fracao;
    }
    let malha = superficie(g, &campo, nivel_do_volume(g, &campo, alvo));
    let fracao_malha = malha.volume() / total;
    let partes = partes(&malha);
    let densidades = (0..ne).map(|i| Densidade { centro: g.rot.volta(centro[i]), volume: volume[i], valor: ro[i] }).collect();
    let fracao = ro.iter().zip(&volume).map(|(r, v)| r * v).sum::<f64>() / total;
    let t = Topologia { malha, densidades, pedida: pedido.fracao, fracao, fracao_malha, flex_inteira, flex_uniforme: flex[0], flex_final, rodadas, estabilizou, partes, inteira: Resultado::default() };
    Ok((primeira, t))
}

/// Densidade em que a superfície guarda o volume `alvo`. O filtro deixa a borda cinza, e numa grade grossa o
/// corte fixo em 0,5 jogaria fora boa parte do material pedido. O volume só cai quando o nível sobe.
fn nivel_do_volume(g: &Grade, campo: &[f64], alvo: f64) -> f64 {
    let (mut lo, mut hi) = (0.05, 0.95);
    for _ in 0..16 {
        let nivel = (lo + hi) / 2.;
        if superficie(g, campo, nivel).volume() > alvo {
            lo = nivel;
        } else {
            hi = nivel;
        }
    }
    (lo + hi) / 2.
}

/// Superfície fechada onde o campo dos centros das células passa por `nivel`. Fora da peça o campo vale
/// zero, e a amostra de fora espelha a célula da borda: a face plana cheia sai no lugar certo. Cada cubo
/// entre oito centros vira seis tetraedros com a mesma diagonal, então vizinhos sempre combinam.
fn superficie(g: &Grade, campo: &[f64], nivel: f64) -> MalhaFechada {
    let n = g.n();
    let q = n.map(|v| v + 2);
    let coord = [0, 1, 2].map(|k| {
        let l = &g.linhas[k];
        let mut c = vec![(3. * l[0] - l[1]) / 2.];
        c.extend(l.windows(2).map(|w| (w[0] + w[1]) / 2.));
        c.push((3. * l[l.len() - 1] - l[l.len() - 2]) / 2.);
        c
    });
    let id = |p: [usize; 3]| (p[2] * q[1] + p[1]) * q[0] + p[0];
    let valor = |p: [usize; 3]| if (0..3).any(|k| p[k] == 0 || p[k] > n[k]) { 0. } else { campo[g.indice(p.map(|v| v - 1))] };
    const ORDENS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let mut m = MalhaFechada::default();
    let mut verts: HashMap<(usize, usize), u32> = HashMap::new();
    for k in 0..q[2] - 1 {
        for j in 0..q[1] - 1 {
            for i in 0..q[0] - 1 {
                let canto = |c: usize| [i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1)];
                let v: [f64; 8] = std::array::from_fn(|c| valor(canto(c)));
                let dentro = v.iter().filter(|x| **x > nivel).count();
                if dentro == 0 || dentro == 8 {
                    continue;
                }
                let pos = |c: usize| {
                    let p = canto(c);
                    [0, 1, 2].map(|e| coord[e][p[e]])
                };
                for o in ORDENS {
                    let t = [0, 1 << o[0], (1 << o[0]) | (1 << o[1]), 7];
                    let (de, fo): (Vec<usize>, Vec<usize>) = t.iter().partition(|c| v[**c] > nivel);
                    if de.is_empty() || fo.is_empty() {
                        continue;
                    }
                    let mut corte = |a: usize, b: usize| -> u32 {
                        let (ia, ib) = (id(canto(a)), id(canto(b)));
                        *verts.entry((ia.min(ib), ia.max(ib))).or_insert_with(|| {
                            let f = (v[a] - nivel) / (v[a] - v[b]);
                            let (pa, pb) = (pos(a), pos(b));
                            m.pos.push([0, 1, 2].map(|e| pa[e] + f * (pb[e] - pa[e])));
                            m.pos.len() as u32 - 1
                        })
                    };
                    let volta: Vec<u32> = match (&de[..], &fo[..]) {
                        ([a], [x, y, z]) => vec![corte(*a, *x), corte(*a, *y), corte(*a, *z)],
                        ([a, b, c], [x]) => vec![corte(*a, *x), corte(*b, *x), corte(*c, *x)],
                        ([a, b], [x, y]) => vec![corte(*a, *x), corte(*a, *y), corte(*b, *y), corte(*b, *x)],
                        _ => continue,
                    };
                    // para fora: do lado cheio para o vazio
                    let meio = |l: &[usize]| l.iter().fold([0.; 3], |s, c| [0, 1, 2].map(|e| s[e] + pos(*c)[e] / l.len() as f64));
                    let fora = sub(meio(&fo), meio(&de));
                    let p = |i: u32| m.pos[i as usize];
                    let normal = volta[1..].windows(2).fold([0.; 3], |s, w| {
                        let a = area_vet(&[p(volta[0]), p(w[0]), p(w[1])]);
                        [0, 1, 2].map(|e| s[e] + a[e])
                    });
                    let vira = dot(normal, fora) < 0.;
                    for w in volta[1..].windows(2) {
                        m.tri.push(if vira { [volta[0], w[1], w[0]] } else { [volta[0], w[0], w[1]] });
                        m.face.push(0);
                    }
                }
            }
        }
    }
    for p in &mut m.pos {
        *p = g.rot.volta(*p);
    }
    m
}

/// Pedaços de material ligados. Vazio fechado por dentro também é uma casca solta, mas com volume
/// negativo: não conta.
fn partes(m: &MalhaFechada) -> usize {
    let mut pai: Vec<u32> = (0..m.pos.len() as u32).collect();
    fn raiz(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    for t in &m.tri {
        let a = raiz(&mut pai, t[0]);
        for v in &t[1..] {
            let b = raiz(&mut pai, *v);
            pai[b as usize] = a;
        }
    }
    let mut volume: HashMap<u32, f64> = HashMap::new();
    for (i, t) in m.tri.iter().enumerate() {
        *volume.entry(raiz(&mut pai, t[0])).or_default() += dot(m.pontos(i)[0], area_vet(&m.pontos(i)));
    }
    volume.values().filter(|v| **v > 0.).count()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::validacao::caixa as bloco;

    /// Toda aresta aparece uma vez em cada sentido: a malha fecha e as faces olham para o mesmo lado.
    fn fecha(m: &MalhaFechada) -> bool {
        let mut lados: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &m.tri {
            for e in 0..3 {
                *lados.entry((t[e], t[(e + 1) % 3])).or_default() += 1;
            }
        }
        lados.iter().all(|((a, b), n)| *n == 1 && lados.get(&(*b, *a)) == Some(&1))
    }

    /// Bloco de 40 mm em 8 × 8 × 8 células cheias: as faces ficam em 0 e 40 e só os cantos somem. O corte
    /// de cada uma das 12 arestas tira menos que um quarto de célula (2,5 × 2,5 mm) por 40 mm: até 3000
    /// de 64 000 mm³.
    #[test]
    fn superficie_do_bloco_cheio_fecha_e_fica_no_lugar() {
        let g = Grade::nova(&bloco(40., 40., 40.), 5.).unwrap();
        let mut campo = vec![1.; g.celulas.len()];
        let m = superficie(&g, &campo, 0.5);
        assert!(fecha(&m));
        assert_eq!(partes(&m), 1);
        let (lo, hi) = caixa(&m.pos);
        for k in 0..3 {
            assert!(lo[k].abs() < 1e-9 && (hi[k] - 40.).abs() < 1e-9, "{lo:?} {hi:?}");
        }
        let v = m.volume();
        assert!(v < 64_000. && v > 61_000., "{v}");
        // tirar uma fatia inteira do meio separa em dois
        for i in 0..campo.len() {
            if g.ijk(i)[0] == 4 {
                campo[i] = 0.;
            }
        }
        let m = superficie(&g, &campo, 0.5);
        assert!(fecha(&m));
        assert_eq!(partes(&m), 2);
    }
}
