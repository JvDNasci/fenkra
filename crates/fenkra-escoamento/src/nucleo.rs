// SPDX-License-Identifier: LGPL-2.1-or-later
//! O motor: rede de Boltzmann D3Q19 com dois tempos de relaxação, forma incompressível.
//!
//! Unidades da rede: a célula mede 1, o passo dura 1, a densidade vale 1. `f` guarda só o desvio em
//! relação ao fluido parado, o que preserva os algarismos em `f32`. A pressão é um terço da soma do desvio.
//!
//! Só há memória para célula com fluido. Cada população sabe de que endereço vem (`origem`): vizinho,
//! parede (volta da própria célula) ou plano de simetria (espelho). Parede não custa nada a mais.
//! Longe de parede, oito células seguidas buscam de oito endereços seguidos, e basta guardar o primeiro.

/// Direções: a 0 é a parada; as outras vêm em pares opostos (1 e 2, 3 e 4...).
pub const C: [[i32; 3]; 19] = [
    [0, 0, 0],
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
    [1, 1, 0],
    [-1, -1, 0],
    [1, -1, 0],
    [-1, 1, 0],
    [1, 0, 1],
    [-1, 0, -1],
    [1, 0, -1],
    [-1, 0, 1],
    [0, 1, 1],
    [0, -1, -1],
    [0, 1, -1],
    [0, -1, 1],
];
const PESO: [f32; 19] = {
    let mut p = [1. / 36.; 19];
    p[0] = 1. / 3.;
    let mut q = 1;
    while q < 7 {
        p[q] = 1. / 18.;
        q += 1;
    }
    p
};
/// Células por bloco: o laço da colisão anda em blocos que o compilador vetoriza.
const L: usize = 8;
const B: usize = 19 * L;
/// Produto dos dois tempos de relaxação. Com 3/16 a parede fica exatamente no meio do caminho entre as
/// células, em qualquer viscosidade, e o perfil entre placas sai exato.
const MAGICO: f32 = 3. / 16.;

pub const fn oposta(q: usize) -> usize {
    if q == 0 { 0 } else { ((q - 1) ^ 1) + 1 }
}

/// Posição numa lista por bloco: bloco, direção e casa dentro dele.
fn destino(cel: usize, q: usize) -> u32 {
    (cel / L * B + q * L + cel % L) as u32
}

/// Marca, em `bases`, o grupo de oito que não vem de endereços seguidos.
const SOLTO: u32 = 1 << 31;

/// O que há em cada um dos seis lados da caixa (−X, +X, −Y, +Y, −Z, +Z).
#[derive(Clone, Debug)]
pub enum Lado {
    Parede,
    /// parede que desliza no próprio plano (a tampa da cavidade)
    Movel([f32; 3]),
    /// o que sai de um lado entra no outro
    Periodico,
    /// parede sem atrito, ou plano de simetria
    Simetria,
    /// plano com bocas: 0 é parede, `k` é a boca `k − 1`. Índice: ver [`no_plano`].
    Bocas(Vec<u16>),
}

/// Entrada (velocidade dada, célula a célula) ou saída (pressão zero).
#[derive(Clone, Debug)]
pub enum Boca {
    /// velocidade para dentro em cada célula do plano, em unidades da rede
    Entrada(Vec<f32>),
    Saida,
}

/// Posição no plano perpendicular a `eixo`.
pub fn no_plano(dims: [usize; 3], eixo: usize, p: [usize; 3]) -> usize {
    let (a, b) = ((eixo + 1) % 3, (eixo + 2) % 3);
    p[a] + p[b] * dims[a]
}

pub const FORA: u32 = u32::MAX;

pub struct Nucleo {
    pub dims: [usize; 3],
    /// número da célula de fluido em cada posição da caixa, ou [`FORA`]
    pub mapa: Vec<u32>,
    pub n: usize,
    f: Vec<f32>,
    g: Vec<f32>,
    /// células com a sobra que completa o último bloco: a direção `q` começa em `q * larg`
    larg: usize,
    /// de onde vem cada grupo de oito: o primeiro endereço, ou [`SOLTO`] e a posição em `soltos`
    bases: Vec<u32>,
    soltos: Vec<[u32; L]>,
    /// parcela a somar nas populações que vêm de parede móvel ou entrada: destino e valor
    somas: Vec<(u32, f32)>,
    somas_bloco: Vec<u32>,
    /// populações que entram pela saída: destino e posição em `saidas`
    abertas: Vec<(u32, u32)>,
    abertas_bloco: Vec<u32>,
    /// células encostadas na saída, com o eixo e o sentido para fora
    saidas: Vec<(u32, u8, f32)>,
    u_saida: Vec<[f32; 3]>,
    /// vazão imposta, para o amortecimento das ondas de pressão na saída
    vazao: f32,
    /// populações que batem na peça
    na_peca: Vec<u32>,
    pub passos: usize,
    /// passos até a entrada chegar à velocidade cheia
    pub partida: usize,
    omega: [f32; 2],
    fios: usize,
}

/// Fios do cálculo: deixa dois livres para a interface.
pub fn fios() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).saturating_sub(2).clamp(1, 8)
}

impl Nucleo {
    /// `fluido[i]` diz se a posição `i` (x + y·nx + z·nx·ny) tem fluido.
    pub fn novo(dims: [usize; 3], fluido: &[bool], lados: &[Lado; 6], bocas: &[Boca], viscosidade: f32) -> Nucleo {
        let mut mapa = vec![FORA; fluido.len()];
        let mut n = 0usize;
        for (m, _) in mapa.iter_mut().zip(fluido).filter(|x| *x.1) {
            *m = n as u32;
            n += 1;
        }
        let blocos = n.div_ceil(L);
        let larg = blocos * L;
        let endereco = |cel: usize, q: usize| q * larg + cel;
        let mut origem: Vec<u32> = (0..19 * larg as u32).collect();
        let (mut somas, mut abertas, mut saidas, mut na_peca) = (vec![], vec![], vec![], vec![]);
        // vazão pedida e a que as populações da entrada trazem de fato
        let (mut vazao, mut trazida, mut da_entrada) = (0., 0., vec![]);
        let em = |p: [usize; 3]| p[0] + dims[0] * (p[1] + dims[1] * p[2]);
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    let p = [x, y, z];
                    let cel = mapa[em(p)];
                    if cel == FORA {
                        continue;
                    }
                    let cel = cel as usize;
                    let mut minhas: [Option<u32>; 3] = [None; 3];
                    for q in 1..19 {
                        let (aqui, dest) = (endereco(cel, q), destino(cel, q));
                        let volta = endereco(cel, oposta(q)) as u32;
                        let mut s = [0usize; 3];
                        // direção de quem chega, espelhada nos planos de simetria
                        let mut e = C[q];
                        let (mut parede, mut movel, mut fora) = (false, None, None);
                        for a in 0..3 {
                            let v = p[a] as i64 - C[q][a] as i64;
                            if v >= 0 && v < dims[a] as i64 {
                                s[a] = v as usize;
                                continue;
                            }
                            s[a] = p[a];
                            let lado = 2 * a + usize::from(v >= 0);
                            match &lados[lado] {
                                Lado::Parede => parede = true,
                                Lado::Movel(u) => movel = Some(*u),
                                Lado::Periodico => s[a] = if v < 0 { dims[a] - 1 } else { 0 },
                                Lado::Simetria => e[a] = -e[a],
                                Lado::Bocas(_) => fora = Some(lado),
                            }
                        }
                        origem[aqui] = volta;
                        if parede {
                            continue;
                        }
                        if let Some(u) = movel {
                            let cu: f32 = (0..3).map(|k| C[q][k] as f32 * u[k]).sum();
                            somas.push((dest, 6. * PESO[q] * cu));
                            continue;
                        }
                        if let Some(lado) = fora {
                            let Lado::Bocas(plano) = &lados[lado] else { continue };
                            let (a, i) = (lado / 2, no_plano(dims, lado / 2, s));
                            match plano[i].checked_sub(1).map(|k| &bocas[k as usize]) {
                                None => {}
                                Some(Boca::Entrada(v)) => {
                                    // a parcela média de quem entra na diagonal é a da célula de onde vem
                                    da_entrada.push(somas.len());
                                    trazida += 6. * PESO[q] * v[i];
                                    somas.push((dest, 6. * PESO[q] * v[i]));
                                    if C[q].iter().map(|c| c.abs()).sum::<i32>() == 1 {
                                        vazao += v[i];
                                    }
                                }
                                Some(Boca::Saida) => {
                                    let k = *minhas[a].get_or_insert_with(|| {
                                        saidas.push((cel as u32, a as u8, if lado % 2 == 0 { -1. } else { 1. }));
                                        saidas.len() as u32 - 1
                                    });
                                    abertas.push((dest, k));
                                }
                            }
                            continue;
                        }
                        let viz = mapa[em(s)];
                        if viz == FORA {
                            na_peca.push(volta);
                        } else {
                            let qe = C.iter().position(|c| *c == e).expect("direção espelhada existe");
                            origem[aqui] = endereco(viz as usize, qe) as u32;
                        }
                    }
                }
            }
        }
        // a diagonal que daria dentro da parede não entra: o que falta é repartido, para entrar a vazão pedida
        if trazida != 0. {
            da_entrada.iter().for_each(|i| somas[*i].1 *= vazao / trazida);
        }
        // as células são numeradas na ordem da varredura: as listas já saem em ordem de bloco
        let por_bloco = |v: &[u32]| {
            let mut ini = vec![0u32; blocos + 1];
            for d in v {
                ini[*d as usize / B + 1] += 1;
            }
            for i in 0..blocos {
                ini[i + 1] += ini[i];
            }
            ini
        };
        let somas_bloco = por_bloco(&somas.iter().map(|x| x.0).collect::<Vec<_>>());
        let abertas_bloco = por_bloco(&abertas.iter().map(|x| x.0).collect::<Vec<_>>());
        let (mut bases, mut soltos) = (vec![0; blocos * 19], vec![]);
        for (q, dir) in origem.chunks_exact(larg.max(1)).enumerate() {
            for (b, oito) in dir.chunks_exact(L).enumerate() {
                bases[b * 19 + q] = if oito.windows(2).all(|w| w[1] == w[0] + 1) {
                    oito[0]
                } else {
                    soltos.push(std::array::from_fn(|i| oito[i]));
                    SOLTO | (soltos.len() as u32 - 1)
                };
            }
        }
        let mais = 3. * viscosidade + 0.5;
        let menos = MAGICO / (mais - 0.5) + 0.5;
        Nucleo {
            dims,
            mapa,
            n,
            f: vec![0.; 19 * larg],
            g: vec![0.; 19 * larg],
            larg,
            bases,
            soltos,
            somas,
            somas_bloco,
            abertas,
            abertas_bloco,
            u_saida: vec![[0.; 3]; saidas.len()],
            saidas,
            vazao,
            na_peca,
            passos: 0,
            partida: 1,
            omega: [1. / mais, 1. / menos],
            fios: fios().min(blocos / 1500).max(1),
        }
    }

    /// Começa com o fluido todo na velocidade `u`.
    pub fn encher(&mut self, u: [f32; 3]) {
        for cel in 0..self.n {
            for q in 0..19 {
                let cu: f32 = (0..3).map(|k| C[q][k] as f32 * u[k]).sum();
                self.f[q * self.larg + cel] = PESO[q] * 3. * cu;
            }
        }
    }

    /// Velocidade e pressão da célula.
    pub fn celula(&self, cel: usize) -> [f32; 4] {
        let mut r = [0f32; 4];
        for q in 0..19 {
            let f = self.f[q * self.larg + cel];
            for k in 0..3 {
                r[k] += C[q][k] as f32 * f;
            }
            r[3] += f;
        }
        r[3] /= 3.;
        r
    }

    pub fn campo(&self) -> Vec<[f32; 4]> {
        (0..self.n).map(|i| self.celula(i)).collect()
    }

    /// Força do fluido na peça, pela troca de quantidade de movimento nas paredes dela.
    pub fn forca(&self) -> [f64; 3] {
        let mut r = [0f64; 3];
        for i in &self.na_peca {
            let c = C[*i as usize / self.larg];
            let f = 2. * self.f[*i as usize] as f64;
            for k in 0..3 {
                r[k] += c[k] as f64 * f;
            }
        }
        r
    }

    /// Vazão que entra (imposta) e que sai (medida).
    pub fn vazoes(&self) -> [f64; 2] {
        let sai = self.saidas.iter().map(|(c, a, s)| (self.celula(*c as usize)[*a as usize] * s) as f64).sum();
        [self.vazao as f64 * self.abertura() as f64, sai]
    }

    /// Fração da velocidade de entrada neste passo: sobe suave, para não dar uma pancada no fluido.
    fn abertura(&self) -> f32 {
        let t = (self.passos as f32 / self.partida.max(1) as f32).min(1.);
        t * t * (3. - 2. * t)
    }

    pub fn passo(&mut self) {
        let abre = self.abertura();
        let mut sobra = 0f64;
        for i in 0..self.saidas.len() {
            let (c, a, s) = self.saidas[i];
            let u = self.celula(c as usize);
            self.u_saida[i] = [u[0], u[1], u[2]];
            sobra += (u[a as usize] * s) as f64;
        }
        // onda de pressão que chega à saída passa em vez de voltar: a pressão ali acompanha a sobra de
        // vazão, que é zero no regime permanente (não muda a resposta, só chega nela antes)
        let rho = if self.saidas.is_empty() { 0. } else { 3f32.sqrt() * ((sobra - (self.vazao * abre) as f64) / self.saidas.len() as f64) as f32 };
        let fios = self.fios;
        let blocos = self.larg / L;
        let tam = blocos.div_ceil(fios).max(1);
        let mut g = std::mem::take(&mut self.g);
        let eu = &*self;
        // cada fio recebe o seu trecho das dezenove direções
        let mut partes: Vec<Vec<&mut [f32]>> = (0..fios).map(|_| Vec::with_capacity(19)).collect();
        for dir in g.chunks_mut(self.larg.max(1)) {
            for (p, trecho) in partes.iter_mut().zip(dir.chunks_mut(tam * L)) {
                p.push(trecho);
            }
        }
        std::thread::scope(|s| {
            let mut partes = partes.into_iter().enumerate();
            let minha = partes.next();
            for (k, parte) in partes {
                s.spawn(move || eu.colidir(k * tam, parte, abre, rho));
            }
            if let Some((_, parte)) = minha {
                eu.colidir(0, parte, abre, rho);
            }
        });
        self.g = std::mem::replace(&mut self.f, g);
        self.passos += 1;
    }

    fn colidir(&self, primeiro: usize, mut parte: Vec<&mut [f32]>, abre: f32, rho_saida: f32) {
        let [wm, wn] = self.omega;
        for j in 0..parte.first().map_or(0, |p| p.len() / L) {
            let b = primeiro + j;
            let mut h = [[0f32; L]; 19];
            for (hq, base) in h.iter_mut().zip(&self.bases[b * 19..(b + 1) * 19]) {
                if base & SOLTO == 0 {
                    hq.copy_from_slice(&self.f[*base as usize..*base as usize + L]);
                } else {
                    let de = &self.soltos[(base & !SOLTO) as usize];
                    (0..L).for_each(|i| hq[i] = self.f[de[i] as usize]);
                }
            }
            for (d, v) in &self.somas[self.somas_bloco[b] as usize..self.somas_bloco[b + 1] as usize] {
                let k = *d as usize % B;
                h[k / L][k % L] += v * abre;
            }
            for (d, s) in &self.abertas[self.abertas_bloco[b] as usize..self.abertas_bloco[b + 1] as usize] {
                let k = *d as usize % B;
                let (q, u) = (k / L, self.u_saida[*s as usize]);
                let cu: f32 = (0..3).map(|k| C[q][k] as f32 * u[k]).sum();
                let uu: f32 = u.iter().map(|x| x * x).sum();
                h[q][k % L] = -h[q][k % L] + 2. * PESO[q] * (rho_saida + 4.5 * cu * cu - 1.5 * uu);
            }
            let mut rho = [0f32; L];
            let mut u = [[0f32; L]; 3];
            for (q, hq) in h.iter().enumerate() {
                for i in 0..L {
                    rho[i] += hq[i];
                }
                for k in 0..3 {
                    match C[q][k] {
                        1 => (0..L).for_each(|i| u[k][i] += hq[i]),
                        -1 => (0..L).for_each(|i| u[k][i] -= hq[i]),
                        _ => {}
                    }
                }
            }
            let mut base = [0f32; L];
            for i in 0..L {
                base[i] = rho[i] - 1.5 * (u[0][i] * u[0][i] + u[1][i] * u[1][i] + u[2][i] * u[2][i]);
            }
            let parada = &mut parte[0][j * L..(j + 1) * L];
            for i in 0..L {
                parada[i] = h[0][i] - wm * (h[0][i] - PESO[0] * base[i]);
            }
            for (par, dois) in parte[1..].chunks_exact_mut(2).enumerate() {
                let q = 1 + 2 * par;
                let c = C[q].map(|v| v as f32);
                let w = PESO[q];
                let (s1, s2) = dois.split_at_mut(1);
                let (s1, s2) = (&mut s1[0][j * L..(j + 1) * L], &mut s2[0][j * L..(j + 1) * L]);
                let (h1, h2) = (&h[q], &h[q + 1]);
                for i in 0..L {
                    let cu = c[0] * u[0][i] + c[1] * u[1][i] + c[2] * u[2][i];
                    let m = wm * (0.5 * (h1[i] + h2[i]) - w * (base[i] + 4.5 * cu * cu));
                    let n = wn * (0.5 * (h1[i] - h2[i]) - w * 3. * cu);
                    s1[i] = h1[i] - m - n;
                    s2[i] = h2[i] - m + n;
                }
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn direcoes_em_pares_opostos_e_pesos_somam_um() {
        for q in 0..19 {
            assert_eq!(C[q].map(|v| -v), C[oposta(q)]);
        }
        assert!((PESO.iter().sum::<f32>() - 1.).abs() < 1e-6);
    }

    /// Caixa toda periódica com o fluido andando junto: nada muda.
    #[test]
    fn corrente_uniforme_continua_uniforme() {
        let d = [5, 4, 3];
        let mut n = Nucleo::novo(d, &[true; 60], &std::array::from_fn(|_| Lado::Periodico), &[], 0.02);
        n.encher([0.03, -0.02, 0.01]);
        (0..50).for_each(|_| n.passo());
        for i in 0..n.n {
            let c = n.celula(i);
            for (a, b) in c.iter().zip([0.03, -0.02, 0.01, 0.]) {
                assert!((a - b).abs() < 1e-6, "{c:?}");
            }
        }
    }
}
