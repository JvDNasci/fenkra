// SPDX-License-Identifier: LGPL-2.1-or-later
//! B102: criar uma configuração a partir de uma cota do esboço.
//!
//! A tabela de projeto varia parâmetros, não cotas. Pedir "esta cota vale 120 na versão Longa" são
//! então quatro passos: a cota passa a seguir um parâmetro (o que ela já usa, ou um novo com o valor de
//! antes), o parâmetro ganha uma coluna, a configuração ganha a célula com o valor pedido e vira a
//! ativa. O valor base não muda, e quem já estava na tabela continua com a célula vazia, que herda ele.

use crate::configuracoes::Coluna;
use crate::doc::{Document, FeatureKind, Id, Unit};
use crate::sketch::Kind;

pub const SEM_NOME: &str = "dê um nome à configuração";
pub const SEM_COTA: &str = "a cota não existe mais neste esboço";
pub const SO_MEDE: &str = "esta cota só mede: faça ela comandar a geometria antes de variar por configuração";
pub const SEGUE_MEDIDA: &str = "o parâmetro desta cota segue uma medida e não varia por configuração";
pub const NAO_CALCULA: &str = "o valor não se calcula: confira a expressão e os parâmetros que ela usa";

/// O que foi feito, para o aviso.
#[derive(Clone, PartialEq, Debug)]
pub struct CotaConfigurada {
    pub parametro: String,
    /// o texto que ficou na célula
    pub valor: String,
    /// a configuração nasceu agora (`false`: já existia e só a célula mudou)
    pub nova: bool,
}

impl Document {
    /// A cota passa a valer `valor` na configuração `nome`, criada se não existir, que fica ativa.
    /// `valor` vazio guarda o que a cota vale agora. A configuração nova parte da que está ativa, que é
    /// o que a pessoa vê na tela. Com erro, nada muda.
    pub fn configura_cota(&mut self, sketch: Id, cota: Id, valor: &str, nome: &str) -> Result<CotaConfigurada, &'static str> {
        let (valor, nome) = (valor.trim(), nome.trim());
        if nome.is_empty() {
            return Err(SEM_NOME);
        }
        let mut d = self.clone();
        let Some(FeatureKind::Sketch(s)) = d.feature(sketch).map(|f| &f.kind) else { return Err(SEM_COTA) };
        let Some(k) = s.data.constraints.iter().find(|k| k.id == cota && k.kind.is_dimension()) else { return Err(SEM_COTA) };
        if k.reference {
            return Err(SO_MEDE);
        }
        let (radical, unidade) = match k.kind {
            Kind::Length(..) => ("comprimento", Unit::Comprimento),
            Kind::Radius(..) => ("raio", Unit::Comprimento),
            Kind::Diameter(..) => ("diametro", Unit::Comprimento),
            Kind::Angle(..) | Kind::AngleSupp(..) | Kind::LineAngle(..) => ("angulo", Unit::Angulo),
            _ => ("distancia", Unit::Comprimento),
        };
        let expr = k.kind.clone().value_mut().map(|v| v.trim().to_string()).unwrap_or_default();
        let existente = d.params.iter().find(|p| p.name == expr).map(|p| p.medido.is_some());
        let parametro = match existente {
            Some(true) => return Err(SEGUE_MEDIDA),
            Some(false) => expr,
            None => {
                let novo = d.unique_name(radical);
                d.add_param(&novo, &expr, unidade).map_err(|_| NAO_CALCULA)?;
                if let Some(FeatureKind::Sketch(s)) = d.feature_mut(sketch).map(|f| &mut f.kind) {
                    if let Some(v) = s.data.constraints.iter_mut().find(|k| k.id == cota).and_then(|k| k.kind.value_mut()) {
                        *v = novo.clone();
                    }
                }
                novo
            }
        };
        let coluna = Coluna::Parametro(parametro.clone());
        d.nova_coluna_config(coluna.clone());
        let Some(i) = d.tabela.colunas.iter().position(|c| *c == coluna) else { return Err(SEM_COTA) };
        let ncol = d.tabela.colunas.len();

        // o valor de agora: a célula da configuração ativa ou, sem ela, o valor base
        let ativa = d.tabela.linha(&d.tabela.ativa).cloned();
        let base = d.params.iter().find(|p| p.name == parametro).map(|p| p.expr.clone()).unwrap_or_default();
        let agora = ativa.as_ref().and_then(|l| l.celulas.get(i)).filter(|c| !c.trim().is_empty()).cloned().unwrap_or(base);
        let valor = if valor.is_empty() { agora } else { valor.to_string() };

        let nova = d.nova_configuracao(nome);
        let copia: Vec<(usize, String)> = match &ativa {
            // o PN fica de fora: duas variantes não têm o mesmo número de peça
            Some(l) if nova => (0..ncol).filter(|c| d.tabela.colunas[*c] != Coluna::Pn).filter_map(|c| Some((c, l.celulas.get(c)?.clone()))).filter(|(_, v)| !v.trim().is_empty()).collect(),
            _ => vec![],
        };
        let Some(linha) = d.tabela.linhas.iter_mut().find(|l| l.nome == nome) else { return Err(SEM_NOME) };
        linha.celulas.resize(ncol, String::new());
        for (c, v) in copia {
            linha.celulas[c] = v;
        }
        linha.celulas[i] = valor.clone();
        d.tabela.ativa = nome.to_string();

        // peça que usa parâmetro de outra não se calcula sozinha: aí só dá para conferir a célula
        let calcula = d.com_configuracao(nome).is_ok_and(|c| c.eval_params().is_ok());
        if !calcula && (self.eval_params().is_ok() || crate::expr::parse(&valor).is_err()) {
            return Err(NAO_CALCULA);
        }
        *self = d;
        Ok(CotaConfigurada { parametro, valor, nova })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::doc::{OriginPlane, PlaneRef, Sketch};
    use crate::sketch::SketchData;

    /// Retângulo 80 × 40 cotado. Devolve o documento, o sketch e as cotas da largura e da altura.
    fn peca() -> (Document, Id, [Id; 2]) {
        let mut n = 1000;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut s = SketchData::default();
        let (_, l) = s.add_rect(&mut al, [0., 0.], [80., 40.], false);
        let cotas = [(l[0], "80"), (l[1], "40")].map(|(l, v)| s.add_constraint(&mut al, Kind::Length(l, v.into())));
        let mut d = Document::new("p");
        d.reserve_ids(2000);
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
        (d, sk, cotas)
    }
    fn valor(d: &Document, config: &str, p: &str) -> f64 {
        d.com_configuracao(config).unwrap().eval_params().unwrap()[p]
    }

    #[test]
    fn a_cota_vira_coluna_e_o_valor_base_fica() {
        let (mut d, sk, [largura, altura]) = peca();
        let f = d.configura_cota(sk, largura, "120", "Longa").unwrap();
        assert_eq!(f, CotaConfigurada { parametro: "comprimento1".into(), valor: "120".into(), nova: true });
        let FeatureKind::Sketch(s) = &d.feature(sk).unwrap().kind else { panic!("sketch") };
        assert!(s.data.constraints.iter().any(|k| k.id == largura && matches!(&k.kind, Kind::Length(_, v) if v == "comprimento1")));
        assert_eq!((d.eval_params().unwrap()["comprimento1"], valor(&d, "Longa", "comprimento1")), (80., 120.));
        assert_eq!(d.tabela.ativa, "Longa");
        // a segunda cota parte da configuração ativa; a primeira configuração herda o valor base dela
        let f = d.configura_cota(sk, altura, "30 * 2", "Longa alta").unwrap();
        assert_eq!((valor(&d, "Longa alta", "comprimento1"), valor(&d, "Longa alta", &f.parametro)), (120., 60.));
        assert_eq!(valor(&d, "Longa", &f.parametro), 40.);
        // a mesma cota em outra configuração usa a mesma coluna; repetir o nome troca só a célula
        assert!(d.configura_cota(sk, largura, "50", "Curta").unwrap().nova);
        assert!(!d.configura_cota(sk, largura, "130", "Longa").unwrap().nova);
        assert_eq!((d.params.len(), d.tabela.colunas.len(), d.tabela.linhas.len()), (2, 2, 3));
        assert_eq!((valor(&d, "Longa", "comprimento1"), valor(&d, "Curta", "comprimento1")), (130., 50.));
        // salvar e abrir
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.tabela, d.tabela);
        assert_eq!(valor(&volta, "Longa", "comprimento1"), 130.);
    }

    #[test]
    fn sem_valor_guarda_o_de_agora() {
        let (mut d, sk, [largura, _]) = peca();
        assert_eq!(d.configura_cota(sk, largura, " ", "Padrão").unwrap().valor, "80");
        d.configura_cota(sk, largura, "120", "Longa").unwrap();
        assert_eq!(d.configura_cota(sk, largura, "", "Cópia").unwrap().valor, "120", "vale o da ativa, que está na tela");
    }

    #[test]
    fn recusa_nao_muda_o_documento() {
        let (mut d, sk, [largura, altura]) = peca();
        d.configura_cota(sk, largura, "120", "Longa").unwrap();
        let FeatureKind::Sketch(s) = &mut d.feature_mut(sk).unwrap().kind else { panic!("sketch") };
        s.data.constraints.iter_mut().find(|k| k.id == altura).unwrap().reference = true;
        let antes = d.tabela.clone();
        let params = d.params.clone();
        assert_eq!(d.configura_cota(sk, largura, "90", "  "), Err(SEM_NOME));
        assert_eq!(d.configura_cota(sk, largura, "90 +", "X"), Err(NAO_CALCULA));
        assert_eq!(d.configura_cota(sk, largura, "naoexiste * 2", "X"), Err(NAO_CALCULA));
        assert_eq!(d.configura_cota(sk, largura, "comprimento1 + 1", "X"), Err(NAO_CALCULA), "a célula não pode usar o próprio parâmetro");
        assert_eq!(d.configura_cota(sk, altura, "90", "X"), Err(SO_MEDE));
        assert_eq!(d.configura_cota(sk, Id(1), "90", "X"), Err(SEM_COTA));
        assert!(d.tabela == antes && d.params == params);
    }
}
