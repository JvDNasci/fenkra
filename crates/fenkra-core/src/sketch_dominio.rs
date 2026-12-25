// SPDX-License-Identifier: LGPL-2.1-or-later
//! B578: domínios do sketch e nomes próprios da geometria.
//!
//! Domínio é um grupo de curvas com nome, dentro do sketch, que os comandos usam no lugar do sketch
//! inteiro (um perfil para a extrusão, um grupo como guia da varredura). O id do domínio vem do mesmo
//! contador do documento, então ele cabe no campo que já guarda o sketch do comando: nenhum comando
//! precisou de campo novo, e arquivo antigo abre igual. O grupo é uma lista de ids de curva, nunca de
//! coordenadas: mudar cota, arrastar ou renomear não tira nada dele.

use crate::sketch::{Curve, Kind, SketchData};
use crate::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Dominio {
    pub id: Id,
    pub nome: String,
    pub curvas: Vec<Id>,
    /// não aparece no 3D quando o sketch está fechado
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub oculto: bool,
}

/// Nome dado pela pessoa a uma curva, um ponto ou uma restrição.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct NomeSk {
    pub id: Id,
    pub nome: String,
}

/// Palavra que abre o nome automático de cada forma.
pub fn tipo_curva(g: &Curve) -> &'static str {
    match g {
        Curve::Line { .. } => "Linha",
        Curve::Circle { .. } => "Círculo",
        Curve::Arc { .. } => "Arco",
        Curve::Point { .. } => "Ponto",
        Curve::Spline { .. } => "Spline",
        Curve::Ellipse { .. } => "Elipse",
    }
}

impl SketchData {
    pub fn dominio(&self, id: Id) -> Option<&Dominio> {
        self.dominios.iter().find(|d| d.id == id)
    }
    pub fn dominio_mut(&mut self, id: Id) -> Option<&mut Dominio> {
        self.dominios.iter_mut().find(|d| d.id == id)
    }

    /// Agrupa as curvas num domínio. A elipse entra com os eixos; os eixos do sketch não entram.
    pub fn add_dominio(&mut self, al: &mut impl FnMut() -> Id, curvas: &[Id]) -> Option<Id> {
        let curvas: Vec<Id> = self.com_eixos_da_elipse(curvas).into_iter().filter(|c| self.curve(*c).is_some() && !self.e_eixo(*c)).collect();
        if curvas.is_empty() {
            return None;
        }
        let nome = (1..).map(|n| format!("Domínio.{n}")).find(|n| self.dominios.iter().all(|d| d.nome != *n))?;
        let id = al();
        self.dominios.push(Dominio { id, nome, curvas, oculto: false });
        Some(id)
    }

    /// O sketch só com as curvas do domínio e os pontos delas: o que o comando enxerga quando a
    /// entrada é o domínio. A posição já é a resolvida no sketch inteiro.
    pub fn so_dominio(&self, id: Id) -> Option<SketchData> {
        let d = self.dominio(id)?;
        Some(self.so_curvas(&d.curvas))
    }

    pub fn so_curvas(&self, curvas: &[Id]) -> SketchData {
        let mut s = SketchData { pos: self.pos, link_policy: self.link_policy, ..Default::default() };
        s.curves = self.curves.iter().filter(|c| curvas.contains(&c.id)).cloned().collect();
        let pts: std::collections::HashSet<Id> = s.curves.iter().flat_map(|c| Self::curve_points(&c.geom)).collect();
        s.points = self.points.iter().filter(|p| pts.contains(&p.id)).cloned().collect();
        s.spline_tan = self.spline_tan.iter().filter(|t| curvas.contains(&t.curve)).cloned().collect();
        // a tangência muda a curva que a spline desenha (`spline_uv`); as outras restrições não contam
        s.constraints = self.constraints.iter().filter(|c| matches!(c.kind, Kind::Tangent(a, b) if curvas.contains(&a) || curvas.contains(&b))).cloned().collect();
        s
    }

    /// Nome próprio, se a pessoa deu um.
    pub fn nome_proprio(&self, id: Id) -> Option<&str> {
        self.nomes.iter().find(|n| n.id == id).map(|n| n.nome.as_str())
    }
    /// Nome da curva na árvore: o próprio ou o tipo com a ordem entre as do mesmo tipo.
    pub fn nome_curva(&self, id: Id) -> String {
        if let Some(n) = self.nome_proprio(id) {
            return n.to_string();
        }
        let Some(c) = self.curve(id) else { return String::new() };
        let t = tipo_curva(&c.geom);
        // o número é a ordem de criação entre as do mesmo tipo
        let n = self.curves.iter().filter(|x| !self.e_eixo(x.id) && tipo_curva(&x.geom) == t && x.id.0 <= id.0).count();
        format!("{t}.{n}")
    }
    /// Muda o nome de curva, restrição ou domínio; vazio volta ao automático.
    pub fn renomear(&mut self, id: Id, nome: &str) {
        let nome = nome.trim();
        if let Some(d) = self.dominio_mut(id) {
            if !nome.is_empty() {
                d.nome = nome.to_string();
            }
            return;
        }
        self.nomes.retain(|n| n.id != id);
        if !nome.is_empty() {
            self.nomes.push(NomeSk { id, nome: nome.to_string() });
        }
    }

    /// Tira de domínios e nomes o que já não existe. O domínio vazio fica, para o comando que o usa
    /// dizer o que falta em vez de perder a entrada.
    pub(crate) fn arruma_dominios(&mut self) {
        if self.dominios.is_empty() && self.nomes.is_empty() {
            return;
        }
        let curvas: std::collections::HashSet<Id> = self.curves.iter().map(|c| c.id).collect();
        for d in &mut self.dominios {
            d.curvas.retain(|c| curvas.contains(c));
        }
        let vivos: std::collections::HashSet<Id> = curvas.into_iter().chain(self.points.iter().map(|p| p.id)).chain(self.constraints.iter().map(|c| c.id)).collect();
        self.nomes.retain(|n| vivos.contains(&n.id));
    }
}
