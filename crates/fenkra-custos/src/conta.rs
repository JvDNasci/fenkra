// SPDX-License-Identifier: LGPL-2.1-or-later
//! A conta: quantidades do modelo 3D × preços do modelo de custo, uma linha por parcela.

use crate::dinheiro::{multiplicar, percentual, somar, Taxa, Valor};
use crate::modelo::{Base, Grandeza, ModeloCusto};

/// Material gasto em uma peça, por forma: a chapa, cada perfil da lista de corte, cada corpo. Medida
/// que a forma não tem fica `None`, e pedir preço por ela vira pendência.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Uso {
    pub material: String,
    /// designação do perfil; vazio quando não é barra
    pub perfil: String,
    pub massa_kg: Option<f64>,
    pub area_m2: Option<f64>,
    pub comprimento_m: Option<f64>,
}

/// De onde a peça vem.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Situacao {
    #[default]
    Fabricada,
    /// comprada pronta: só vale o preço de compra
    Comprada,
    /// fica fora da conta (peça de referência)
    Fora,
}

/// Quantidades de **uma** peça.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Quantidades {
    pub situacao: Situacao,
    /// por onde achar o preço de compra: PN, nome
    pub chaves: Vec<String>,
    pub usos: Vec<Uso>,
    pub corte_m: f64,
    pub perfuracoes: u32,
    pub dobras: u32,
    pub furos: u32,
    /// furos que já saem no corte da chapa: informativo, não entra em processo
    pub furos_no_corte: u32,
    pub solda_m: f64,
    pub barras: u32,
    /// por que o modelo não deu as quantidades (peça com erro, arquivo que não abre)
    pub falhas: Vec<String>,
}

impl Quantidades {
    pub fn de(&self, g: Grandeza) -> f64 {
        match g {
            Grandeza::CorteM => self.corte_m,
            Grandeza::Perfuracao => f64::from(self.perfuracoes),
            Grandeza::Dobra => f64::from(self.dobras),
            Grandeza::Furo => f64::from(self.furos),
            Grandeza::SoldaM => self.solda_m,
            Grandeza::Barra => f64::from(self.barras),
            Grandeza::Peca => 1.,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quem {
    Maquina,
    Pessoa,
}

/// De onde saiu a linha, com o que é preciso para reescrever a conta.
#[derive(Clone, PartialEq, Debug)]
pub enum Origem {
    /// `liquido` é a medida de uma peça; a quantidade da linha é líquido × peças × (1 + perda)
    Material { material: String, perfil: String, liquido: f64, perda_pct: f64 },
    /// a quantidade da linha é (preparo + unidades × peças × minutos) ÷ 60
    Processo { nome: String, por: Grandeza, quem: Quem, preparo_min: f64, por_peca: f64, min_por_unidade: f64 },
    Compra(Compra),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Compra {
    pub item: String,
}

/// quantidade × taxa = valor, para o lote inteiro.
#[derive(Clone, PartialEq, Debug)]
pub struct Linha {
    pub origem: Origem,
    pub quantidade: f64,
    /// "kg", "m²", "m", "h" ou "un"
    pub unidade: &'static str,
    pub taxa: Taxa,
    pub valor: Valor,
    pub exemplo: bool,
}

/// O que falta para o custo fechar.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pendencia {
    SemMaterial,
    /// material que não está no modelo, ou está com preço zero
    SemPreco { material: String, perfil: String },
    /// o preço é por área ou por comprimento, e a forma não tem essa medida
    SemMedida { material: String, base: Base },
    SemProcesso(Grandeza),
    /// processo cadastrado sem hora de máquina nem de pessoa, ou sem tempo
    ProcessoSemTaxa(String),
    SemPrecoDeCompra(String),
    SemQuantidade(String),
    ForaDoLimite,
}

/// O que não impede o total, mas a pessoa precisa saber.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Aviso {
    /// peça fabricada em que nenhum processo entrou: o custo é só o do material
    SoMaterial,
    ProcessoDesligado(String),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct CustoItem {
    pub pecas: u32,
    pub fora: bool,
    pub linhas: Vec<Linha>,
    pub pendencias: Vec<Pendencia>,
    pub avisos: Vec<Aviso>,
    /// soma das linhas; com pendência é parcial
    pub parcial: Valor,
    margem: Valor,
    percentual_de_exemplo: bool,
}

impl CustoItem {
    /// Custo do lote. `None` enquanto houver pendência, e na peça fora da conta.
    pub fn custo(&self) -> Option<Valor> {
        (!self.fora && self.pendencias.is_empty()).then_some(self.parcial)
    }
    pub fn margem(&self) -> Option<Valor> {
        self.custo().map(|_| self.margem)
    }
    /// Custo mais margem.
    pub fn preco(&self) -> Option<Valor> {
        self.custo().and_then(|c| somar([c, self.margem]))
    }
    pub fn pendente(&self) -> bool {
        !self.fora && !self.pendencias.is_empty()
    }
    /// Algum número desta conta ainda é de fábrica.
    pub fn usa_exemplo(&self) -> bool {
        self.linhas.iter().any(|l| l.exemplo) || (self.percentual_de_exemplo && !self.linhas.is_empty())
    }
}

/// Custo de `pecas` unidades iguais feitas num lote: o preparo entra uma vez, o resto multiplica.
pub fn custear(q: &Quantidades, pecas: u32, m: &ModeloCusto) -> CustoItem {
    let mut c = CustoItem { pecas, ..Default::default() };
    if q.situacao == Situacao::Fora || pecas == 0 {
        c.fora = true;
        return c;
    }
    let n = f64::from(pecas);
    let mut linha = |c: &mut CustoItem, origem, quantidade: f64, unidade, taxa, exemplo| match multiplicar(quantidade, taxa) {
        Some(valor) => c.linhas.push(Linha { origem, quantidade, unidade, taxa, valor, exemplo }),
        None => falta(c, Pendencia::ForaDoLimite),
    };
    let nome = || q.chaves.iter().rev().find(|k| !k.trim().is_empty()).cloned().unwrap_or_default();
    // preço de compra cadastrado vale para qualquer peça: é como se terceiriza uma fabricada
    match m.compra(&q.chaves) {
        Some(p) if !p.preco.zero() => linha(&mut c, Origem::Compra(Compra { item: p.item.clone() }), n, "un", p.preco, p.exemplo),
        Some(p) => falta(&mut c, Pendencia::SemPrecoDeCompra(p.item.clone())),
        None if q.situacao == Situacao::Comprada => falta(&mut c, Pendencia::SemPrecoDeCompra(nome())),
        None => {
            fabricar(&mut c, q, n, m, &mut linha);
            c.percentual_de_exemplo = m.percentuais_exemplo && m.perda_pct > 0.;
        }
    }
    match somar(c.linhas.iter().map(|l| l.valor)).and_then(|s| percentual(s, m.margem_pct).map(|g| (s, g))) {
        Some((s, g)) => (c.parcial, c.margem) = (s, g),
        None => falta(&mut c, Pendencia::ForaDoLimite),
    }
    c.percentual_de_exemplo |= m.percentuais_exemplo && m.margem_pct > 0.;
    c
}

fn falta(c: &mut CustoItem, p: Pendencia) {
    if !c.pendencias.contains(&p) {
        c.pendencias.push(p);
    }
}

type Lancar<'a> = dyn FnMut(&mut CustoItem, Origem, f64, &'static str, Taxa, bool) + 'a;

fn fabricar(c: &mut CustoItem, q: &Quantidades, n: f64, m: &ModeloCusto, linha: &mut Lancar<'_>) {
    for f in &q.falhas {
        falta(c, Pendencia::SemQuantidade(f.clone()));
    }
    if q.usos.is_empty() && q.falhas.is_empty() {
        falta(c, Pendencia::SemQuantidade(String::new()));
    }
    for u in &q.usos {
        if u.material.trim().is_empty() {
            falta(c, Pendencia::SemMaterial);
            continue;
        }
        let Some(p) = m.material(&u.material, &u.perfil).filter(|p| !p.preco.zero()) else {
            falta(c, Pendencia::SemPreco { material: u.material.clone(), perfil: u.perfil.clone() });
            continue;
        };
        let medida = match p.por {
            Base::Kg => u.massa_kg,
            Base::M2 => u.area_m2,
            Base::M => u.comprimento_m,
        };
        let Some(liquido) = medida.filter(|x| *x > 0.) else {
            falta(c, Pendencia::SemMedida { material: u.material.clone(), base: p.por });
            continue;
        };
        let perda_pct = p.perda_pct.unwrap_or(m.perda_pct);
        let origem = Origem::Material { material: u.material.clone(), perfil: u.perfil.clone(), liquido, perda_pct };
        linha(c, origem, liquido * n * (1. + perda_pct / 100.), p.por.unidade(), p.preco, p.exemplo);
    }
    let mut trabalhou = false;
    for g in Grandeza::TODAS {
        let por_peca = q.de(g);
        if por_peca.is_nan() || por_peca <= 0. {
            continue;
        }
        let mut achou = false;
        for p in m.processos.iter().filter(|p| p.por == g) {
            achou = true;
            if !p.ativo {
                c.avisos.push(Aviso::ProcessoDesligado(p.nome.clone()));
                continue;
            }
            let min = p.preparo_min + por_peca * n * p.min_por_unidade;
            if (p.hora_maquina.zero() && p.hora_homem.zero()) || min <= 0. {
                falta(c, Pendencia::ProcessoSemTaxa(p.nome.clone()));
                continue;
            }
            for (quem, taxa) in [(Quem::Maquina, p.hora_maquina), (Quem::Pessoa, p.hora_homem)] {
                if !taxa.zero() {
                    let origem = Origem::Processo { nome: p.nome.clone(), por: g, quem, preparo_min: p.preparo_min, por_peca, min_por_unidade: p.min_por_unidade };
                    linha(c, origem, min / 60., "h", taxa, p.exemplo);
                }
            }
            trabalhou = true;
        }
        if !achou && g.obrigatoria() {
            falta(c, Pendencia::SemProcesso(g));
        }
    }
    if !trabalhou && c.avisos.is_empty() && c.pendencias.is_empty() {
        c.avisos.push(Aviso::SoMaterial);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::{PrecoCompra, PrecoMaterial, Processo};

    fn modelo() -> ModeloCusto {
        let proc_ = |nome: &str, por, preparo_min, min_por_unidade, mq, hh| Processo { nome: nome.into(), por, preparo_min, min_por_unidade, hora_maquina: Taxa(mq), hora_homem: Taxa(hh), ativo: true, exemplo: false };
        ModeloCusto {
            perda_pct: 10.,
            margem_pct: 20.,
            percentuais_exemplo: false,
            materiais: vec![PrecoMaterial { material: "Aço 1020".into(), preco: Taxa(80_000), ..Default::default() }],
            processos: vec![proc_("Laser", Grandeza::CorteM, 6., 0.5, 1_200_000, 0), proc_("Dobra", Grandeza::Dobra, 12., 1., 600_000, 300_000)],
            comprados: vec![PrecoCompra { item: "PF-01".into(), preco: Taxa(3_500), exemplo: true }],
            ..ModeloCusto::de_exemplo()
        }
    }

    fn chapa() -> Quantidades {
        Quantidades { usos: vec![Uso { material: "Aço 1020".into(), massa_kg: Some(2.), area_m2: Some(0.1), ..Default::default() }], corte_m: 3., dobras: 2, perfuracoes: 1, ..Default::default() }
    }

    #[test]
    fn lote_de_cinco_chapas_conferido_a_mao() {
        // material: 2 kg × 5 × 1,10 = 11 kg × 8,00 = 88,00
        // laser: 6 + 3 m × 5 × 0,5 = 13,5 min = 0,225 h × 120,00 = 27,00
        // dobra: 12 + 2 × 5 × 1 = 22 min = 0,366667 h × 60,00 = 22,00 (máquina) e × 30,00 = 11,00 (pessoa)
        // custo 148,00; margem 20% = 29,60; preço 177,60
        let c = custear(&chapa(), 5, &modelo());
        assert_eq!(c.linhas.iter().map(|l| l.valor.0).collect::<Vec<_>>(), vec![8800, 2700, 2200, 1100]);
        assert_eq!((c.custo(), c.margem(), c.preco()), (Some(Valor(14800)), Some(Valor(2960)), Some(Valor(17760))));
        assert!(!c.usa_exemplo() && c.avisos.is_empty());
    }

    #[test]
    fn o_que_falta_deixa_o_item_pendente_e_nunca_zero() {
        let mut q = chapa();
        q.usos[0].material = "Latão".into();
        q.solda_m = 0.4;
        let c = custear(&q, 1, &modelo());
        assert_eq!(c.pendencias, vec![Pendencia::SemPreco { material: "Latão".into(), perfil: String::new() }, Pendencia::SemProcesso(Grandeza::SoldaM)]);
        assert_eq!((c.custo(), c.preco()), (None, None));
        assert!(c.parcial.0 > 0, "o que já se sabe continua visível");
        // preço zero no modelo é preço que ninguém informou
        let mut m = modelo();
        m.materiais[0].preco = Taxa(0);
        assert!(custear(&chapa(), 1, &m).pendente());
        // sem material, sem quantidade, por metro sem comprimento
        q = Quantidades { usos: vec![Uso::default()], ..Default::default() };
        assert_eq!(custear(&q, 1, &modelo()).pendencias, vec![Pendencia::SemMaterial]);
        assert_eq!(custear(&Quantidades::default(), 1, &modelo()).pendencias, vec![Pendencia::SemQuantidade(String::new())]);
        m = modelo();
        m.materiais[0].por = Base::M;
        assert_eq!(custear(&chapa(), 1, &m).pendencias, vec![Pendencia::SemMedida { material: "Aço 1020".into(), base: Base::M }]);
    }

    #[test]
    fn comprado_usa_o_preco_de_compra_e_sem_ele_fica_pendente() {
        let mut q = Quantidades { situacao: Situacao::Comprada, chaves: vec!["pf-01".into(), "Parafuso M8".into()], ..chapa() };
        // 100 × 0,35 = 35,00: material e processo não entram
        let c = custear(&q, 100, &modelo());
        assert_eq!((c.linhas.len(), c.custo()), (1, Some(Valor(3500))));
        assert!(c.usa_exemplo());
        q.chaves[0] = "PF-02".into();
        assert_eq!(custear(&q, 1, &modelo()).pendencias, vec![Pendencia::SemPrecoDeCompra("Parafuso M8".into())]);
        q.situacao = Situacao::Fora;
        let c = custear(&q, 1, &modelo());
        assert!(c.fora && !c.pendente() && c.custo().is_none());
    }

    #[test]
    fn avisa_quando_e_so_material_ou_o_processo_esta_desligado() {
        let q = Quantidades { usos: chapa().usos, ..Default::default() };
        assert_eq!(custear(&q, 1, &modelo()).avisos, vec![Aviso::SoMaterial]);
        let mut m = modelo();
        m.processos[1].ativo = false;
        let c = custear(&chapa(), 1, &m);
        assert_eq!(c.avisos, vec![Aviso::ProcessoDesligado("Dobra".into())]);
        assert!(c.custo().is_some(), "desligar é uma escolha, não uma falta");
    }

    #[test]
    fn numero_absurdo_vira_pendencia() {
        let mut q = chapa();
        q.usos[0].massa_kg = Some(f64::INFINITY);
        assert!(custear(&q, 1, &modelo()).pendencias.contains(&Pendencia::ForaDoLimite));
        q = chapa();
        q.corte_m = f64::NAN;
        assert!(!custear(&q, 1, &modelo()).linhas.iter().any(|l| l.valor.0 < 0));
    }
}
