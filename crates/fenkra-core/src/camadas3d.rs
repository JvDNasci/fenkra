// SPDX-License-Identifier: LGPL-2.1-or-later
//! B546: camadas do modelo 3D, no mesmo jeito das camadas do desenho (B607).
//!
//! Corpo, sketch, superfície, plano, linha, curva e ponto podem entrar numa camada. Desligada, ela
//! esconde os objetos dela na tela; travada, eles aparecem mas não se escolhem no 3D; com cor, ela
//! pinta o objeto inteiro (a cor posta numa face, num comando ou numa linha do sketch continua). É só
//! exibição: massa, exportação e recálculo não mudam. Objeto sem camada fica como sempre foi.

use crate::{Appearance, BodyCollector, Document, Finish, Id};
use serde::{Deserialize, Serialize};

fn sim() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Camada3d {
    pub nome: String,
    /// `None` = cada objeto fica com a cor dele
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<[u8; 3]>,
    #[serde(default = "sim")]
    pub ligada: bool,
    #[serde(default)]
    pub travada: bool,
}

/// Como as camadas estavam, para voltar depois.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct EstadoCamadas {
    pub nome: String,
    pub camadas: Vec<Camada3d>,
}

/// Camadas gravadas na peça.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Camadas3d {
    #[serde(default)]
    pub lista: Vec<Camada3d>,
    /// objeto e nome da camada dele
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub do_objeto: Vec<(Id, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub estados: Vec<EstadoCamadas>,
}

/// O que mudar nas camadas marcadas; `None` não mexe.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Mudanca3d {
    pub cor: Option<Option<[u8; 3]>>,
    pub ligada: Option<bool>,
    pub travada: Option<bool>,
}

impl Camadas3d {
    pub fn vazia(&self) -> bool {
        *self == Camadas3d::default()
    }

    pub fn da(&self, id: Id) -> Option<&Camada3d> {
        let nome = &self.do_objeto.iter().find(|x| x.0 == id)?.1;
        self.lista.iter().find(|c| c.nome == *nome)
    }

    fn conferir_nome(&self, nome: &str) -> Result<String, String> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err("dê um nome para a camada".into());
        }
        if self.lista.iter().any(|c| c.nome.to_lowercase() == nome.to_lowercase()) {
            return Err("já existe uma camada com esse nome".into());
        }
        Ok(nome.into())
    }

    pub fn criar(&mut self, nome: &str) -> Result<(), String> {
        let nome = self.conferir_nome(nome)?;
        self.lista.push(Camada3d { nome, cor: None, ligada: true, travada: false });
        Ok(())
    }

    /// Troca o nome; os objetos e os estados guardados acompanham.
    pub fn renomear(&mut self, de: &str, para: &str) -> Result<(), String> {
        let para = self.conferir_nome(para)?;
        let camadas = self.lista.iter_mut().chain(self.estados.iter_mut().flat_map(|e| e.camadas.iter_mut()));
        for c in camadas.filter(|c| c.nome == de) {
            c.nome = para.clone();
        }
        for x in self.do_objeto.iter_mut().filter(|x| x.1 == de) {
            x.1 = para.clone();
        }
        Ok(())
    }

    /// Apaga as camadas; os objetos ficam na peça, sem camada.
    pub fn apagar(&mut self, nomes: &[String]) {
        self.lista.retain(|c| !nomes.contains(&c.nome));
        self.do_objeto.retain(|x| !nomes.contains(&x.1));
    }

    /// Muda todas as marcadas de uma vez. Devolve quantas mudaram.
    pub fn editar(&mut self, nomes: &[String], m: &Mudanca3d) -> usize {
        let mut n = 0;
        for c in self.lista.iter_mut().filter(|c| nomes.contains(&c.nome)) {
            let antes = c.clone();
            c.cor = m.cor.unwrap_or(c.cor);
            c.ligada = m.ligada.unwrap_or(c.ligada);
            c.travada = m.travada.unwrap_or(c.travada);
            n += usize::from(*c != antes);
        }
        n
    }

    /// Põe os objetos na camada; nome vazio tira da camada.
    pub fn mover_para(&mut self, ids: &[Id], nome: &str) {
        self.do_objeto.retain(|x| !ids.contains(&x.0));
        if self.lista.iter().any(|c| c.nome == nome) {
            self.do_objeto.extend(ids.iter().map(|id| (*id, nome.to_string())));
        }
    }

    /// Nomes que contêm o texto, sem ligar para maiúsculas.
    pub fn filtrar(&self, texto: &str) -> Vec<String> {
        let t = texto.trim().to_lowercase();
        self.lista.iter().filter(|c| c.nome.to_lowercase().contains(&t)).map(|c| c.nome.clone()).collect()
    }

    pub fn guardar_estado(&mut self, nome: &str) {
        self.estados.retain(|e| e.nome != nome);
        self.estados.push(EstadoCamadas { nome: nome.into(), camadas: self.lista.clone() });
    }

    /// Volta cor, ligada e travada ao estado guardado. Camada criada depois fica como está.
    pub fn aplicar_estado(&mut self, nome: &str) {
        let Some(e) = self.estados.iter().find(|e| e.nome == nome) else { return };
        for c in &mut self.lista {
            if let Some(g) = e.camadas.iter().find(|g| g.nome == c.nome) {
                *c = g.clone();
            }
        }
    }
}

impl Document {
    /// O objeto está numa camada desligada.
    pub fn camada_esconde(&self, id: Id) -> bool {
        self.camadas3d.da(id).is_some_and(|c| !c.ligada)
    }

    /// O objeto está numa camada travada: aparece, mas não se escolhe no 3D.
    pub fn camada_trava(&self, id: Id) -> bool {
        self.camadas3d.da(id).is_some_and(|c| c.travada)
    }

    pub fn cor_da_camada(&self, id: Id) -> Option<[u8; 3]> {
        self.camadas3d.da(id).and_then(|c| c.cor)
    }

    /// O corpo aparece na tela: visível e fora de camada desligada.
    pub fn corpo_mostrado(&self, c: &BodyCollector) -> bool {
        c.visible && !self.camada_esconde(c.id)
    }

    /// Aparência do corpo inteiro: a da peça, senão a dele, com a cor da camada por cima.
    pub fn aparencia_do_coletor(&self, c: &BodyCollector) -> Appearance {
        let a = self.appearance.unwrap_or(Appearance { color: c.color, finish: c.finish, texture: c.texture });
        Appearance { color: self.cor_da_camada(c.id).unwrap_or(a.color), ..a }
    }

    /// Aparência de um elemento de referência com a cor da camada por cima.
    pub(crate) fn com_cor_da_camada(&self, id: Id, propria: Option<Appearance>) -> Option<Appearance> {
        match (self.cor_da_camada(id), propria) {
            (None, a) => a,
            (Some(color), Some(a)) => Some(Appearance { color, ..a }),
            (Some(color), None) => Some(Appearance { color, finish: Finish::Acetinado, texture: None }),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{FeatureKind, OriginPlane, PlaneRef, RefKind, Sketch, SketchData};

    /// Peça com dois corpos, um ponto e um sketch.
    fn peca() -> (Document, [Id; 4]) {
        let mut d = Document::new("camadas");
        let a = d.active_collector;
        let b = d.add_collector("Corpo B");
        let p = d.add_geometry(RefKind::PointCoords { x: "1".into(), y: "2".into(), z: "3".into(), frame: None });
        let s = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: SketchData::default() }));
        (d, [a, b, p, s])
    }

    fn mostrados(d: &Document, [a, b, p, s]: [Id; 4]) -> [bool; 4] {
        let corpo = |id| d.corpo_mostrado(d.collectors.iter().find(|c| c.id == id).unwrap());
        [corpo(a), corpo(b), d.ref_shown(d.reference(p).unwrap()), !d.sketch_hidden(d.feature(s).unwrap())]
    }

    #[test]
    fn esconde_trava_e_colore_varios_objetos_de_uma_vez_e_grava() {
        let (mut d, ids) = peca();
        let [a, b, p, s] = ids;
        assert!(!d.to_json().contains("camadas3d"), "peça sem camada grava o arquivo de sempre");
        d.camadas3d.criar("Apoio").unwrap();
        d.camadas3d.criar("Peça final").unwrap();
        d.camadas3d.mover_para(&[b, p, s], "Apoio");
        let nomes = ["Apoio".to_string()];
        d.camadas3d.editar(&nomes, &Mudanca3d { cor: Some(Some([9, 8, 7])), travada: Some(true), ..Default::default() });
        assert_eq!(mostrados(&d, ids), [true; 4]);
        assert_eq!([a, b, p, s].map(|x| d.camada_trava(x)), [false, true, true, true]);
        assert_eq!([a, b, p, s].map(|x| d.cor_da_camada(x)), [None, Some([9, 8, 7]), Some([9, 8, 7]), Some([9, 8, 7])]);
        assert_eq!(d.cor_do_sketch(s), Some([9, 8, 7]));
        assert_eq!(d.aparencia_da_superficie(p).unwrap().color, [9, 8, 7]);
        // desligar esconde os três; o corpo A não está na camada
        assert_eq!(d.camadas3d.editar(&nomes, &Mudanca3d { ligada: Some(false), ..Default::default() }), 1);
        assert_eq!(mostrados(&d, ids), [true, false, false, false]);
        let aberto = Document::from_json(&d.to_json()).unwrap();
        assert_eq!(aberto.camadas3d, d.camadas3d);
        assert_eq!(mostrados(&aberto, ids), [true, false, false, false]);
        // tirar da camada devolve o objeto como era
        d.camadas3d.mover_para(&[b], "");
        assert_eq!(mostrados(&d, ids), [true, true, false, false]);
        assert_eq!(d.cor_da_camada(b), None);
    }

    #[test]
    fn estado_guardado_volta_e_renomear_leva_os_objetos() {
        let (mut d, [_, b, ..]) = peca();
        let c = &mut d.camadas3d;
        c.criar("Apoio").unwrap();
        assert!(c.criar(" apoio ").is_err(), "nome repetido");
        assert!(c.criar("  ").is_err());
        c.mover_para(&[b], "Apoio");
        c.guardar_estado("tudo à vista");
        c.editar(&["Apoio".into()], &Mudanca3d { ligada: Some(false), ..Default::default() });
        c.renomear("Apoio", "Gabarito").unwrap();
        assert!(!c.da(b).unwrap().ligada);
        c.aplicar_estado("tudo à vista");
        assert_eq!(c.da(b).map(|x| (x.nome.as_str(), x.ligada)), Some(("Gabarito", true)));
        assert_eq!(c.filtrar("GAB"), ["Gabarito"]);
        c.apagar(&["Gabarito".into()]);
        assert!(c.da(b).is_none() && c.lista.is_empty());
    }
}
