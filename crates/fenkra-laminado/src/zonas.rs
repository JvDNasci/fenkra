// SPDX-License-Identifier: LGPL-2.1-or-later
//! O laminado inteiro no molde: zonas, massa, acomodação e molde plano de cada camada.

use crate::acomoda::{area_plana, ErroRede, Superficie};
use crate::{classica, expandir, sequencia, Aviso, Contorno, Item, Lamina, Laminado, Material, Molde, Peca, Rede, Rigidez, Simetria, P2, V3};
use std::sync::Arc;

/// Camada da lista da pessoa.
#[derive(Clone, Debug, PartialEq)]
pub struct Camada {
    pub nome: String,
    /// posição em `Entrada::materiais`
    pub material: usize,
    /// graus a partir do 0° do laminado
    pub angulo: f64,
    /// posição em `Entrada::contornos`; `None` = o molde inteiro
    pub contorno: Option<usize>,
}

/// Tudo o que a conta precisa.
#[derive(Clone, Debug, Default)]
pub struct Entrada {
    pub molde: Molde,
    /// direção de 0°, deitada na superfície em cada ponto
    pub eixo: V3,
    /// giro do 0° em torno da normal, em graus
    pub giro: f64,
    /// onde a camada encosta primeiro; `None` = o centro
    pub semente: Option<V3>,
    pub materiais: Vec<Material>,
    pub contornos: Vec<Contorno>,
    pub camadas: Vec<Camada>,
    pub simetria: Simetria,
    /// passo da rede; `None` = pelo tamanho da peça
    pub passo: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ErroLam {
    SemCamadas,
    /// o material (pelo nome) tem um valor que impede a conta
    Material(String, &'static str),
    /// referência a material ou contorno que não existe
    Indice,
    ContornosDemais,
    Cancelado,
}

/// Região do molde em que passam as mesmas camadas.
#[derive(Clone, Debug)]
pub struct Zona {
    pub mascara: u64,
    /// posições na pilha inteira (`Resumo::pilha`) das camadas que passam aqui
    pub camadas: Vec<usize>,
    pub area: f64,
    pub espessura: f64,
    /// gramas
    pub massa: f64,
    pub rigidez: Rigidez,
    pub avisos: Vec<Aviso>,
}

/// Uma camada da lista, pronta para cortar.
#[derive(Clone)]
pub struct ResultadoCamada {
    /// quantas vezes ela entra na pilha
    pub vezes: usize,
    /// área no molde, mm²
    pub area: f64,
    /// gramas, somando as repetições
    pub massa: f64,
    /// contorno no molde
    pub linhas: Vec<Vec<V3>>,
    /// contorno na mesa, com a fibra em x; `Err` diz por que não abriu
    pub plano: Result<Vec<Vec<P2>>, ErroPlano>,
    pub area_plana: f64,
    /// maior cisalhamento dentro da camada, em graus
    pub cisalhamento: f64,
    /// `None` quando a rede não saiu
    pub rede: Option<Arc<Rede>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroPlano {
    Rede(ErroRede),
    /// o contorno não fecha: o molde não tem borda ali
    SemBorda,
    /// a rede que sai da semente não chega a uma parte da camada
    NaoAlcanca,
    /// o contorno não passa pelo molde
    ForaDoMolde,
}

#[derive(Clone)]
pub struct Resumo {
    /// a pilha inteira, do molde para fora
    pub pilha: Vec<Item>,
    pub zonas: Vec<Zona>,
    pub camadas: Vec<ResultadoCamada>,
    pub pecas: Vec<Peca>,
    pub area: f64,
    pub massa: f64,
    pub semente: V3,
    pub passo: f64,
}

impl Entrada {
    fn passa(&self, camada: usize, mascara: u64) -> bool {
        self.camadas[camada].contorno.is_none_or(|k| mascara >> k & 1 == 1)
    }

    /// Pilha de uma zona pronta para a teoria clássica.
    pub fn laminado(&self, pilha: &[Item], quais: &[usize]) -> Laminado {
        Laminado {
            laminas: quais
                .iter()
                .map(|i| {
                    let c = &self.camadas[pilha[*i].base];
                    Lamina { material: self.materiais[c.material].clone(), angulo: c.angulo }
                })
                .collect(),
        }
    }

    pub fn passo_automatico(&self) -> f64 {
        self.molde.diagonal / 70.
    }

    /// Faz a conta inteira. `parar` cancela no meio.
    pub fn calcular(&self, parar: &dyn Fn() -> bool) -> Result<Resumo, ErroLam> {
        if self.camadas.is_empty() {
            return Err(ErroLam::SemCamadas);
        }
        if self.contornos.len() > crate::molde::MAX_CONTORNOS {
            return Err(ErroLam::ContornosDemais);
        }
        for c in &self.camadas {
            let m = self.materiais.get(c.material).ok_or(ErroLam::Indice)?;
            if let Some(p) = m.problema() {
                return Err(ErroLam::Material(m.nome.clone(), p));
            }
            if c.contorno.is_some_and(|k| k >= self.contornos.len()) {
                return Err(ErroLam::Indice);
            }
        }
        let pilha = expandir(self.camadas.len(), self.simetria);
        let pecas = self.molde.recortar(&self.contornos);
        if parar() {
            return Err(ErroLam::Cancelado);
        }
        let zonas = self.zonas(&pilha, &pecas);
        let sup = Superficie::nova(&self.molde);
        let centro = sup.perto(self.semente.unwrap_or_else(|| self.molde.centro())).map_or([0.; 3], |x| x.0);
        let passo = self.passo.filter(|p| *p > 0.).unwrap_or_else(|| self.passo_automatico());
        // uma rede por ângulo: camadas iguais dividem a mesma
        let mut redes: Vec<(f64, Result<Arc<Rede>, ErroRede>)> = vec![];
        let mut camadas = vec![];
        for (i, c) in self.camadas.iter().enumerate() {
            let ang = sequencia::reduzir(c.angulo + self.giro);
            let feita = redes.iter().find(|r| (r.0 - ang).abs() < 1e-9).map(|r| r.1.clone());
            let rede = match feita {
                Some(r) => r,
                None => {
                    let r = Rede::nova(&sup, centro, self.eixo, ang, passo, parar).map(Arc::new);
                    if r.as_ref().err() == Some(&ErroRede::Cancelado) {
                        return Err(ErroLam::Cancelado);
                    }
                    redes.push((ang, r.clone()));
                    r
                }
            };
            camadas.push(self.camada(i, &pilha, &pecas, rede));
        }
        Ok(Resumo { area: pecas.iter().map(|p| p.area).sum(), massa: zonas.iter().map(|z| z.massa).sum(), pilha, zonas, camadas, pecas, semente: centro, passo })
    }

    fn zonas(&self, pilha: &[Item], pecas: &[Peca]) -> Vec<Zona> {
        let mut por: Vec<(u64, f64)> = vec![];
        for p in pecas {
            match por.iter_mut().find(|x| x.0 == p.mascara) {
                Some(x) => x.1 += p.area,
                None => por.push((p.mascara, p.area)),
            }
        }
        // dois recortes diferentes com as mesmas camadas são uma zona só
        let mut v: Vec<Zona> = vec![];
        for (mascara, area) in por {
            let camadas: Vec<usize> = (0..pilha.len()).filter(|i| self.passa(pilha[*i].base, mascara)).collect();
            if let Some(z) = v.iter_mut().find(|z| z.camadas == camadas) {
                z.area += area;
                continue;
            }
            v.push(Zona { mascara, camadas, area, espessura: 0., massa: 0., rigidez: Rigidez::default(), avisos: vec![] });
        }
        for z in &mut v {
            let lam = self.laminado(pilha, &z.camadas);
            z.espessura = lam.espessura();
            z.massa = z.area * lam.laminas.iter().map(|l| l.material.espessura * l.material.densidade).sum::<f64>() / 1000.;
            z.rigidez = lam.rigidez();
            z.avisos = sequencia::avisos(&z.camadas.iter().map(|i| &self.camadas[pilha[*i].base]).map(|c| (c.material, c.angulo)).collect::<Vec<_>>());
        }
        v.sort_by(|a, b| b.area.total_cmp(&a.area));
        v
    }

    fn camada(&self, i: usize, pilha: &[Item], pecas: &[Peca], rede: Result<Arc<Rede>, ErroRede>) -> ResultadoCamada {
        let c = &self.camadas[i];
        let m = &self.materiais[c.material];
        let vezes = pilha.iter().filter(|p| p.base == i).count();
        let minhas: Vec<&Peca> = pecas.iter().filter(|p| self.passa(i, p.mascara)).collect();
        let area: f64 = minhas.iter().map(|p| p.area).sum();
        let linhas = self.molde.linhas_do_contorno(c.contorno.map(|k| &self.contornos[k]));
        let plano = match &rede {
            _ if area <= 0. => Err(ErroPlano::ForaDoMolde),
            Err(e) => Err(ErroPlano::Rede(*e)),
            Ok(_) if linhas.is_empty() || !linhas.iter().all(|l| crate::molde::fechada(l)) => Err(ErroPlano::SemBorda),
            Ok(r) => linhas.iter().map(|l| r.planificar(l)).collect::<Option<Vec<_>>>().ok_or(ErroPlano::NaoAlcanca),
        };
        let cisalhamento = rede.as_ref().map_or(0., |r| minhas.iter().filter_map(|p| r.em(p.meio())).map(|l| l.cisalhamento).fold(0., f64::max));
        ResultadoCamada {
            vezes,
            area,
            massa: area * m.espessura * m.densidade / 1000. * vezes as f64,
            area_plana: plano.as_ref().map_or(0., |p| area_plana(p)),
            linhas,
            plano,
            cisalhamento,
            rede: rede.ok(),
        }
    }

    /// Tensão em cada camada de uma zona, sob força e momento por largura.
    pub fn conferir(&self, r: &Resumo, zona: usize, n: V3, m: V3) -> Option<Vec<classica::Criterio>> {
        self.laminado(&r.pilha, &r.zonas.get(zona)?.camadas).conferir(n, m)
    }
}

impl Resumo {
    /// Zona das regiões com esta máscara.
    pub fn zona_de(&self, e: &Entrada, mascara: u64) -> Option<usize> {
        let c: Vec<usize> = (0..self.pilha.len()).filter(|i| e.passa(self.pilha[*i].base, mascara)).collect();
        self.zonas.iter().position(|z| z.camadas == c)
    }
}

impl Peca {
    pub fn meio(&self) -> V3 {
        crate::mul(self.pts.iter().fold([0.; 3], |s, p| crate::add(s, *p)), 1. / self.pts.len() as f64)
    }
}
