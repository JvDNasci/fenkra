// SPDX-License-Identifier: LGPL-2.1-or-later
//! Blocos retangulares de remendos da forma livre (B521, B535), sem kernel.
//!
//! A conversão cortava cada face da gaiola em 16 remendos e entregava um por face do B-rep: uma folha
//! 4 × 4 saía com 256 faces, e tudo o que vinha depois (espessar, deslocar, booleana) carregava as
//! arestas internas. Longe dos nós irregulares a superfície inteira é uma spline cúbica só, então os
//! remendos vizinhos podem voltar a ser uma face.
//!
//! O corte em blocos segue as linhas da própria malha: de cada nó irregular, canto de região e ponta de
//! vinco saem separadores que atravessam os nós regulares em linha reta até outro nó especial ou a borda.
//! Entre separadores sobra sempre um retângulo, e os vizinhos dividem o lado inteiro, sem emenda em T.

use crate::bspline_grade::{unir_bezier, FaceBspline};
use crate::subd::{Nivel, Topo, V3};
use crate::subd_brep::Remendo;

const NADA: u32 = u32::MAX;

/// Grade de remendos: `celulas[i][j]` é (índice do remendo, giro). O giro é o canto local do quadrilátero
/// que fica no canto (0, 0) da célula.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bloco {
    pub celulas: Vec<Vec<(usize, u8)>>,
}

impl Bloco {
    pub fn remendos(&self) -> impl Iterator<Item = usize> + '_ {
        self.celulas.iter().flatten().map(|c| c.0)
    }

    /// A face única do bloco, ou `None` quando alguma junção não é lisa dentro de `tol`.
    pub fn fundir(&self, remendos: &[Remendo], tol: f64) -> Option<FaceBspline> {
        let g: Vec<Vec<[[V3; 4]; 4]>> = self.celulas.iter().map(|l| l.iter().map(|(f, r)| girado(&remendos[*f].polos, *r)).collect()).collect();
        unir_bezier(&g, tol)
    }
}

/// Polos vistos a partir do canto `r` do quadrilátero.
fn girado(p: &[[V3; 4]; 4], r: u8) -> [[V3; 4]; 4] {
    let mut q = [[[0.; 3]; 4]; 4];
    for (i, l) in q.iter_mut().enumerate() {
        for (j, x) in l.iter_mut().enumerate() {
            *x = match r {
                0 => p[i][j],
                1 => p[3 - j][i],
                2 => p[3 - i][3 - j],
                _ => p[j][3 - i],
            };
        }
    }
    q
}

struct Corte<'a> {
    n: &'a Nivel,
    t: &'a Topo,
    exato: &'a [bool],
    barreira: Vec<bool>,
}

impl Corte<'_> {
    /// Nó de onde saem separadores.
    fn especial(&self, v: u32) -> bool {
        let (l, fechado) = self.t.leque(v);
        let faces: Vec<bool> = l.iter().map(|h| self.exato[self.t.face[*h as usize] as usize]).collect();
        if faces.iter().any(|e| !e) {
            return faces.iter().any(|e| *e);
        }
        if !fechado {
            return l.len() > 2;
        }
        if self.n.canto[v as usize] {
            return true;
        }
        let vivas: Vec<usize> = (0..l.len()).filter(|k| self.n.nitidez_de(self.t, l[*k]) > 0.).collect();
        l.len() != 4 || !(vivas.is_empty() || (vivas.len() == 2 && vivas[1] - vivas[0] == 2))
    }

    fn marcar(&mut self, h: u32) {
        self.barreira[h as usize] = true;
        let g = self.t.gemea[h as usize];
        if g != NADA {
            self.barreira[g as usize] = true;
        }
    }

    /// Anda em linha reta a partir da semiaresta `h`, marcando, até a borda ou um nó especial.
    fn andar(&mut self, mut h: u32, especial: &[bool]) {
        for _ in 0..self.t.prox.len() {
            self.marcar(h);
            let g = self.t.gemea[h as usize];
            if g == NADA {
                return;
            }
            let v = self.t.origem[self.t.prox[h as usize] as usize];
            if especial[v as usize] {
                return;
            }
            // no nó regular, a aresta em frente é a segunda ao redor dele
            let ao_lado = self.t.gemea[self.t.prox[h as usize] as usize];
            if ao_lado == NADA {
                return;
            }
            let frente = self.t.prox[ao_lado as usize];
            if self.barreira[frente as usize] {
                return;
            }
            h = frente;
        }
    }

    /// Vizinho do outro lado do lado local `k`: (face, lado dela), se a junção pode sumir.
    fn vizinho(&self, f: usize, k: u32, livre: &[bool]) -> Option<(usize, u32)> {
        let h = self.t.da_face[f] + k % 4;
        if self.barreira[h as usize] {
            return None;
        }
        let g = self.t.gemea[h as usize];
        if g == NADA {
            return None;
        }
        let o = self.t.face[g as usize] as usize;
        (livre[o] && self.exato[o]).then(|| (o, g - self.t.da_face[o]))
    }
}

/// Parte os remendos exatos em blocos retangulares. Todo remendo exato entra em exatamente um bloco.
pub fn blocos(n: &Nivel, t: &Topo, remendos: &[Remendo]) -> Vec<Bloco> {
    let exato: Vec<bool> = remendos.iter().map(|r| r.exato).collect();
    let mut c = Corte { n, t, exato: &exato, barreira: vec![false; t.prox.len()] };
    for h in 0..t.prox.len() as u32 {
        if t.gemea[h as usize] == NADA || n.nitidez_de(t, h) > 0. {
            c.barreira[h as usize] = true;
        }
    }
    let especial: Vec<bool> = (0..n.pos.len() as u32).map(|v| c.especial(v)).collect();
    for v in (0..n.pos.len() as u32).filter(|v| especial[*v as usize]) {
        for h in t.leque(v).0 {
            let g = t.gemea[h as usize];
            // por dentro de uma região não há o que separar
            let dentro = !exato[t.face[h as usize] as usize] && (g == NADA || !exato[t.face[g as usize] as usize]);
            if !dentro {
                c.andar(h, &especial);
            }
        }
    }
    let mut livre = exato.clone();
    let mut out = vec![];
    for f0 in 0..remendos.len() {
        if !livre[f0] {
            continue;
        }
        livre[f0] = false;
        // uma fileira ao longo de u, para os dois lados
        let mut fila = std::collections::VecDeque::from([(f0, 0u8)]);
        loop {
            let (f, r) = fila[fila.len() - 1];
            let Some((o, k)) = c.vizinho(f, r as u32 + 1, &livre) else { break };
            livre[o] = false;
            fila.push_back((o, ((k + 1) % 4) as u8));
        }
        loop {
            let (f, r) = fila[0];
            let Some((o, k)) = c.vizinho(f, r as u32 + 3, &livre) else { break };
            livre[o] = false;
            fila.push_front((o, ((k + 3) % 4) as u8));
        }
        let mut linhas = std::collections::VecDeque::from([Vec::from(fila)]);
        // e a fileira inteira sobe e desce, enquanto todas as células têm vizinho
        for cima in [true, false] {
            loop {
                let base = &linhas[if cima { linhas.len() - 1 } else { 0 }];
                let mut nova: Vec<(usize, u8)> = Vec::with_capacity(base.len());
                for (f, r) in base {
                    let Some((o, k)) = c.vizinho(*f, *r as u32 + if cima { 2 } else { 0 }, &livre) else { break };
                    if nova.iter().any(|x| x.0 == o) {
                        break;
                    }
                    nova.push((o, ((k + if cima { 0 } else { 2 }) % 4) as u8));
                }
                if nova.len() != base.len() {
                    break;
                }
                nova.iter().for_each(|x| livre[x.0] = false);
                if cima {
                    linhas.push_back(nova);
                } else {
                    linhas.push_front(nova);
                }
            }
        }
        // `linhas[j][i]` vira `celulas[i][j]`
        let (m, k) = (linhas[0].len(), linhas.len());
        let todas = vec![true; remendos.len()];
        let volta_u = c.vizinho(linhas[0][m - 1].0, linhas[0][m - 1].1 as u32 + 1, &todas).is_some_and(|x| x.0 == linhas[0][0].0);
        let volta_v = c.vizinho(linhas[k - 1][0].0, linhas[k - 1][0].1 as u32 + 2, &todas).is_some_and(|x| x.0 == linhas[0][0].0);
        // a volta fechada sai em duas metades: uma face que encosta nela mesma não costura
        let metades = |fecha: bool, n: usize| if fecha && n > 1 { vec![(0, n / 2), (n / 2, n)] } else { vec![(0, n)] };
        for (a, b) in metades(volta_u, m) {
            for (x, y) in metades(volta_v, k) {
                out.push(Bloco { celulas: (a..b).map(|i| (x..y).map(|j| linhas[j][i]).collect()).collect() });
            }
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use crate::subd::Gaiola;
    use crate::subd_brep::decompor;

    fn confere(g: &Gaiola) -> (usize, usize) {
        let d = decompor(g).unwrap();
        // cada remendo exato num bloco só, e todo bloco funde sem sobrar quina
        let mut vistos: Vec<usize> = d.blocos.iter().flat_map(|b| b.remendos().collect::<Vec<_>>()).collect();
        vistos.sort_unstable();
        let n = vistos.len();
        vistos.dedup();
        assert_eq!((vistos.len(), n), (d.exatos(), d.exatos()));
        for b in &d.blocos {
            let f = b.fundir(&d.remendos, d.escala * 1e-6).expect("bloco liso");
            assert_eq!(f.n, [b.celulas.len() + 3, b.celulas[0].len() + 3]);
            // o canto da face é o canto do remendo do canto
            let (r, giro) = b.celulas[0][0];
            let q = d.remendos[r].polos;
            let canto = [q[0][0], q[3][0], q[3][3], q[0][3]][giro as usize];
            assert!((0..3).all(|k| (f.ponto(0., 0.)[k] - canto[k]).abs() < 1e-9));
        }
        (d.blocos.len(), d.exatos())
    }

    #[test]
    fn folha_vira_um_bloco_mesmo_ondulada_e_depois_do_corte_em_laco() {
        let mut g = Gaiola::plano([0.; 3], [40., 40.], [4, 4]);
        for n in &mut g.nos {
            n.p[2] = (n.p[0] * 0.2).sin() * 3.;
        }
        assert_eq!(confere(&g), (1, 256));
        // o corte põe mais uma fileira de 4 faces: 20 faces × 16 remendos, ainda um bloco
        let f = g.faces[0].nos.clone();
        g.corte_em_laco(f[0], f[1], 0.5).unwrap();
        assert_eq!(confere(&g), (1, 320));
    }

    #[test]
    fn caixa_separa_nas_regioes_dos_cantos() {
        // cada face da caixa tem 8 × 8 remendos menos os 4 dos cantos: 384 − 24 = 360. Os separadores
        // cortam a face em 1 + 6 + 1 e no meio não há nenhum: 5 blocos por face, 6 faces
        let (b, n) = confere(&Gaiola::caixa([0.; 3], [10.; 3], [2, 2, 2]));
        assert_eq!((b, n), (30, 360));
    }

    #[test]
    fn caixa_toda_vincada_tem_blocos_planos() {
        let mut g = Gaiola::caixa([0.; 3], [10.; 3], [2, 2, 2]);
        for (a, b) in g.arestas() {
            g.definir_vinco(a, b, 1.);
        }
        // 24 faces da gaiola, cada uma cercada de vinco
        assert_eq!(confere(&g), (24, 384));
    }
}
