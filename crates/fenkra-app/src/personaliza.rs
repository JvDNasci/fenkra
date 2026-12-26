// SPDX-License-Identifier: LGPL-2.1-or-later
//! B597: personalização das abas, dos grupos e dos comandos. Aqui ficam os dados e as regras, sem
//! interface; o desenho está em `app/personaliza_*.rs`. Tudo mora em `Settings::custom` (o mesmo lugar
//! que já guardava ocultos, ordem e caixas próprias), então o perfil de interface leva junto.
//!
//! Regras que valem sempre:
//! - um comando é identificado pela chave dele (`toolbar::entry_key`); chave que não existe é ignorada;
//! - o que a pessoa não mexeu não fica gravado, então comando novo aparece no grupo de origem;
//! - esconder tira só da barra: busca, roleta e atalho continuam;
//! - sempre sobra pelo menos uma aba visível.

use crate::app::BANCADAS;
use crate::barras_layout::{ChaveBarra, LayoutBarras};
use crate::settings::{Bench, CustomGroup, Group, Settings};
use crate::toolbar::{self, Entry};
use serde::{Deserialize, Serialize};

/// Como as abas do topo aparecem.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ModoAba {
    #[default]
    Icone,
    IconeNome,
    Nome,
}

/// Uma aba: a de uma bancada ou uma criada pela pessoa (pelo nome).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum IdAba {
    Bancada(Bench),
    Minha(String),
}

/// Aba criada pela pessoa: os grupos escolhidos, trabalhando sobre uma bancada.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MinhaAba {
    pub nome: String,
    pub icone: String,
    /// bancada que dá o comportamento (montagem, desenho...) enquanto a aba está ativa
    pub base: Bench,
    pub grupos: Vec<ChaveBarra>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Abas {
    pub modo: ModoAba,
    /// ordem escolhida; aba que não está aqui (bancada nova) entra no fim
    pub ordem: Vec<IdAba>,
    pub ocultas: Vec<IdAba>,
    pub minhas: Vec<MinhaAba>,
}

/// Perfil com nome: a disposição guardada.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Perfil {
    pub nome: String,
    pub retrato: Retrato,
}

/// Tudo que a personalização muda: é o que desfaz, refaz e troca de perfil.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Retrato {
    pub custom: crate::settings::Customization,
    pub barras: Vec<LayoutBarras>,
    pub barra_fixos: Vec<Group>,
}

/// Desfazer e refazer da personalização. Observa o retrato ao fim de cada quadro em que nada está
/// sendo arrastado ou digitado, então qualquer caminho (barra, menu, janela) entra no histórico.
#[derive(Default)]
pub struct Historico {
    atual: Option<Retrato>,
    atras: Vec<Retrato>,
    frente: Vec<Retrato>,
}

const PASSOS: usize = 100;

impl Historico {
    pub fn observar(&mut self, agora: Retrato) {
        match &self.atual {
            None => self.atual = Some(agora),
            Some(a) if *a != agora => {
                self.atras.push(self.atual.replace(agora).expect("há atual"));
                if self.atras.len() > PASSOS {
                    self.atras.remove(0);
                }
                self.frente.clear();
            }
            _ => {}
        }
    }
    pub fn pode_desfazer(&self) -> bool {
        !self.atras.is_empty()
    }
    pub fn pode_refazer(&self) -> bool {
        !self.frente.is_empty()
    }
    pub fn desfazer(&mut self) -> Option<Retrato> {
        let r = self.atras.pop()?;
        if let Some(a) = self.atual.replace(r.clone()) {
            self.frente.push(a);
        }
        Some(r)
    }
    pub fn refazer(&mut self) -> Option<Retrato> {
        let r = self.frente.pop()?;
        if let Some(a) = self.atual.replace(r.clone()) {
            self.atras.push(a);
        }
        Some(r)
    }
    /// Trocar de perfil não é uma edição: o histórico recomeça.
    pub fn esquecer(&mut self) {
        *self = Default::default();
    }
}

/// Minúsculas sem acento, para a busca.
pub fn sem_acento(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Grupo de origem de um comando.
pub fn origem(chave: &str) -> Option<Group> {
    Group::ALL.into_iter().find(|g| toolbar::entries(*g).iter().any(|e| toolbar::entry_key(e) == chave))
}

/// Todas as entradas do grupo (ocultas também), com o que entrou e saiu, na ordem da pessoa.
pub fn todas_do_grupo(g: Group, s: &Settings) -> Vec<Entry> {
    let mut lista = toolbar::entries(g);
    let c = &s.custom;
    if !c.movidos.is_empty() {
        lista.retain(|e| {
            let k = toolbar::entry_key(e);
            !c.movidos.iter().any(|(m, para)| *m == k && *para != Some(g))
        });
        for (k, para) in &c.movidos {
            if *para == Some(g) && !lista.iter().any(|e| toolbar::entry_key(e) == *k) {
                if let Some(e) = toolbar::all_entries().into_iter().find(|e| toolbar::entry_key(e) == *k) {
                    lista.push(e);
                }
            }
        }
    }
    if let Some((_, ordem)) = c.order.iter().find(|(x, _)| *x == g) {
        lista.sort_by_key(|e| ordem.iter().position(|k| *k == toolbar::entry_key(e)).unwrap_or(usize::MAX));
    }
    lista
}

/// Chaves da pasta (grupo do sistema ou caixa própria), na ordem em que aparecem, ocultas também.
pub fn chaves(s: &Settings, b: &ChaveBarra) -> Vec<String> {
    match b {
        ChaveBarra::Grupo(g) => todas_do_grupo(*g, s).iter().map(toolbar::entry_key).collect(),
        ChaveBarra::Minha(n) => s.custom.groups.iter().find(|c| c.name == *n).map(|c| c.items.clone()).unwrap_or_default(),
    }
}

/// Nome que não repete nenhum dos existentes.
fn nome_livre(base: &str, existe: impl Fn(&str) -> bool) -> String {
    let base = base.trim();
    if !existe(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !existe(n)).expect("há nome livre")
}

impl Settings {
    pub fn retrato(&self) -> Retrato {
        Retrato { custom: self.custom.clone(), barras: self.barras.clone(), barra_fixos: self.barra_fixos.clone() }
    }

    pub fn aplicar_retrato(&mut self, r: Retrato) {
        self.custom = r.custom;
        self.barras = r.barras;
        self.barra_fixos = r.barra_fixos;
    }

    // ------------------------------------------------------------ abas

    /// Todas as abas, na ordem escolhida (ocultas também).
    pub fn abas_todas(&self) -> Vec<IdAba> {
        let a = &self.custom.abas;
        let existem: Vec<IdAba> = BANCADAS.iter().map(|(b, _, _)| IdAba::Bancada(*b)).chain(a.minhas.iter().map(|m| IdAba::Minha(m.nome.clone()))).collect();
        let mut v: Vec<IdAba> = vec![];
        for id in a.ordem.iter().filter(|id| existem.contains(id)).chain(existem.iter()) {
            if !v.contains(id) {
                v.push(id.clone());
            }
        }
        v
    }

    /// Abas que aparecem. Nunca vazia, mesmo com um arquivo que esconda tudo.
    pub fn abas_visiveis(&self) -> Vec<IdAba> {
        let todas = self.abas_todas();
        let v: Vec<IdAba> = todas.iter().filter(|id| !self.custom.abas.ocultas.contains(id)).cloned().collect();
        if v.is_empty() { todas } else { v }
    }

    pub fn minha_aba(&self, nome: &str) -> Option<&MinhaAba> {
        self.custom.abas.minhas.iter().find(|m| m.nome == nome)
    }

    /// Aba em uso: a própria escolhida (se a bancada ainda é a dela) ou a da bancada.
    pub fn aba_ativa(&self) -> IdAba {
        match self.aba_propria.as_deref().and_then(|n| self.minha_aba(n)) {
            Some(m) if m.base == self.bench => IdAba::Minha(m.nome.clone()),
            _ => IdAba::Bancada(self.bench),
        }
    }

    /// A aba própria em uso, se houver.
    pub fn minha_ativa(&self) -> Option<&MinhaAba> {
        match self.aba_ativa() {
            IdAba::Minha(n) => self.minha_aba(&n),
            _ => None,
        }
    }

    pub fn ativar_aba(&mut self, id: &IdAba) {
        match id {
            IdAba::Bancada(b) => {
                self.bench = *b;
                self.aba_propria = None;
            }
            IdAba::Minha(n) => {
                if let Some(base) = self.minha_aba(n).map(|m| m.base) {
                    self.bench = base;
                    self.aba_propria = Some(n.clone());
                }
            }
        }
    }

    /// Esconde a aba; a última visível não se esconde.
    pub fn ocultar_aba(&mut self, id: &IdAba) -> bool {
        let visiveis = self.abas_visiveis();
        if !visiveis.contains(id) || visiveis.len() <= 1 {
            return false;
        }
        self.custom.abas.ocultas.push(id.clone());
        true
    }

    pub fn mostrar_aba(&mut self, id: &IdAba) {
        self.custom.abas.ocultas.retain(|x| x != id);
    }

    /// Leva a aba para antes da aba `antes` (ou para o fim).
    pub fn mover_aba(&mut self, id: &IdAba, antes: Option<&IdAba>) {
        if antes == Some(id) {
            return;
        }
        let mut v = self.abas_todas();
        v.retain(|x| x != id);
        let i = antes.and_then(|a| v.iter().position(|x| x == a)).unwrap_or(v.len());
        v.insert(i, id.clone());
        let padrao: Vec<IdAba> = {
            let mut s = self.custom.abas.clone();
            s.ordem.clear();
            BANCADAS.iter().map(|(b, _, _)| IdAba::Bancada(*b)).chain(s.minhas.iter().map(|m| IdAba::Minha(m.nome.clone()))).collect()
        };
        self.custom.abas.ordem = if v == padrao { vec![] } else { v };
    }

    /// Cria uma aba própria e devolve o nome que ela recebeu.
    pub fn criar_aba(&mut self, nome: &str, icone: &str, base: Bench, grupos: Vec<ChaveBarra>) -> String {
        let nome = nome_livre(nome, |n| self.minha_aba(n).is_some());
        self.custom.abas.minhas.push(MinhaAba { nome: nome.clone(), icone: icone.into(), base, grupos });
        nome
    }

    pub fn renomear_aba(&mut self, de: &str, para: &str) -> bool {
        let para = para.trim();
        if para.is_empty() || para == de || self.minha_aba(para).is_some() {
            return false;
        }
        let a = &mut self.custom.abas;
        let Some(m) = a.minhas.iter_mut().find(|m| m.nome == de) else { return false };
        m.nome = para.into();
        for id in a.ordem.iter_mut().chain(a.ocultas.iter_mut()) {
            if *id == IdAba::Minha(de.into()) {
                *id = IdAba::Minha(para.into());
            }
        }
        if self.aba_propria.as_deref() == Some(de) {
            self.aba_propria = Some(para.into());
        }
        true
    }

    pub fn apagar_aba(&mut self, nome: &str) {
        let id = IdAba::Minha(nome.into());
        let a = &mut self.custom.abas;
        a.minhas.retain(|m| m.nome != nome);
        a.ordem.retain(|x| *x != id);
        a.ocultas.retain(|x| *x != id);
    }

    /// Grupos da aba: os escolhidos (aba própria) ou os da bancada.
    pub fn grupos_da_aba(&self, id: &IdAba) -> Vec<ChaveBarra> {
        match id {
            IdAba::Minha(n) => self.minha_aba(n).map(|m| m.grupos.clone()).unwrap_or_default(),
            IdAba::Bancada(b) => self
                .ordem_da_bancada(*b)
                .into_iter()
                .filter(|g| !g.de_navegacao())
                .map(ChaveBarra::Grupo)
                .chain(self.custom.groups.iter().filter(|c| !c.sketch).map(|c| ChaveBarra::Minha(c.name.clone())))
                .collect(),
        }
    }

    // ------------------------------------------------------------ grupos

    /// Nome do grupo na tela: o que a pessoa deu, ou o do programa.
    pub fn nome_do_grupo(&self, g: Group) -> String {
        self.custom.nomes.iter().find(|(x, _)| *x == g).map(|(_, n)| n.clone()).unwrap_or_else(|| g.label().to_string())
    }

    pub fn nome_da_chave(&self, b: &ChaveBarra) -> String {
        match b {
            ChaveBarra::Grupo(g) => self.nome_do_grupo(*g),
            ChaveBarra::Minha(n) => n.clone(),
        }
    }

    /// Renomeia um grupo do programa; vazio devolve o nome original.
    pub fn renomear_grupo(&mut self, g: Group, nome: &str) {
        let nome = nome.trim();
        self.custom.nomes.retain(|(x, _)| *x != g);
        if !nome.is_empty() && nome != g.label() {
            self.custom.nomes.push((g, nome.into()));
        }
    }

    pub fn criar_caixa(&mut self, nome: &str, sketch: bool) -> String {
        let nome = nome_livre(nome, |n| self.custom.groups.iter().any(|c| c.name == n));
        self.custom.groups.push(CustomGroup { name: nome.clone(), items: vec![], sketch });
        nome
    }

    /// Renomeia uma caixa própria, levando o lugar dela e as abas que a usam.
    pub fn renomear_caixa(&mut self, de: &str, para: &str) -> bool {
        let para = para.trim();
        if para.is_empty() || para == de || self.custom.groups.iter().any(|c| c.name == para) {
            return false;
        }
        let Some(c) = self.custom.groups.iter_mut().find(|c| c.name == de) else { return false };
        c.name = para.into();
        let (velha, nova) = (ChaveBarra::Minha(de.into()), ChaveBarra::Minha(para.into()));
        let lugares = self.barras.iter_mut().flat_map(|l| l.barras.iter_mut().map(|p| &mut p.barra));
        let grupos = self.custom.abas.minhas.iter_mut().flat_map(|m| m.grupos.iter_mut());
        for k in lugares.chain(grupos) {
            if *k == velha {
                *k = nova.clone();
            }
        }
        true
    }

    pub fn apagar_caixa(&mut self, nome: &str) {
        let k = ChaveBarra::Minha(nome.into());
        let meus = chaves(self, &k);
        self.custom.groups.retain(|c| c.name != nome);
        // o que só morava nesta caixa volta ao grupo de origem
        let outras = &self.custom.groups;
        self.custom.movidos.retain(|(c, para)| para.is_some() || !meus.contains(c) || outras.iter().any(|g| g.items.contains(c)));
        for m in &mut self.custom.abas.minhas {
            m.grupos.retain(|g| *g != k);
        }
        for l in &mut self.barras {
            l.barras.retain(|p| p.barra != k);
        }
        self.limpar_layout_vazio();
    }

    // ------------------------------------------------------------ comandos

    pub fn oculto(&self, chave: &str) -> bool {
        self.custom.hidden.iter().any(|k| k == chave)
    }

    pub fn ocultar_comando(&mut self, chave: &str, ocultar: bool) {
        self.custom.hidden.retain(|k| k != chave);
        if ocultar {
            self.custom.hidden.push(chave.into());
        }
    }

    fn guardar_ordem(&mut self, g: Group, ordem: Vec<String>) {
        self.custom.order.retain(|(x, _)| *x != g);
        let padrao: Vec<String> = todas_do_grupo(g, self).iter().map(toolbar::entry_key).collect();
        if ordem != padrao {
            self.custom.order.push((g, ordem));
        }
    }

    fn tirar_de(&mut self, chave: &str, de: &ChaveBarra) {
        match de {
            ChaveBarra::Minha(n) => {
                if let Some(c) = self.custom.groups.iter_mut().find(|c| c.name == *n) {
                    c.items.retain(|k| k != chave);
                }
            }
            ChaveBarra::Grupo(g) => {
                self.custom.movidos.retain(|(k, _)| k != chave);
                // sai do grupo de origem (vai morar só onde a pessoa puser)
                if origem(chave).is_some() {
                    self.custom.movidos.push((chave.into(), None));
                }
                if let Some((_, o)) = self.custom.order.iter_mut().find(|(x, _)| x == g) {
                    o.retain(|k| k != chave);
                }
            }
        }
    }

    fn por_em(&mut self, chave: &str, em: &ChaveBarra, posicao: Option<usize>) {
        match em {
            ChaveBarra::Minha(n) => {
                if let Some(c) = self.custom.groups.iter_mut().find(|c| c.name == *n) {
                    crate::barras_layout::por_na_caixa(&mut c.items, chave, posicao);
                }
            }
            ChaveBarra::Grupo(g) => {
                let g = *g;
                if !todas_do_grupo(g, self).iter().any(|e| toolbar::entry_key(e) == chave) {
                    self.custom.movidos.retain(|(k, _)| k != chave);
                    if origem(chave) != Some(g) {
                        self.custom.movidos.push((chave.into(), Some(g)));
                    }
                }
                let mut ordem: Vec<String> = todas_do_grupo(g, self).iter().map(toolbar::entry_key).collect();
                if let Some(p) = posicao {
                    let antes = ordem.iter().take(p).filter(|k| *k != chave).count();
                    ordem.retain(|k| k != chave);
                    ordem.insert(antes.min(ordem.len()), chave.into());
                }
                self.guardar_ordem(g, ordem);
            }
        }
    }

    /// Move o comando para um grupo ou caixa, na posição pedida (ou no fim). No mesmo lugar, só
    /// reordena. Comando desconhecido não faz nada.
    pub fn mover_comando(&mut self, chave: &str, de: Option<&ChaveBarra>, em: &ChaveBarra, posicao: Option<usize>) {
        if !toolbar::all_entries().iter().any(|e| toolbar::entry_key(e) == chave) {
            return;
        }
        if let Some(de) = de.filter(|d| *d != em) {
            self.tirar_de(chave, de);
        }
        self.por_em(chave, em, posicao);
        self.ocultar_comando(chave, false);
        self.limpar_ordens();
    }

    /// Ordem igual à do programa não fica gravada (o grupo de onde o comando saiu volta ao padrão).
    fn limpar_ordens(&mut self) {
        for (g, ordem) in self.custom.order.clone() {
            self.guardar_ordem(g, ordem);
        }
    }

    pub fn tirar_da_caixa_propria(&mut self, caixa: &str, chave: &str) {
        self.tirar_de(chave, &ChaveBarra::Minha(caixa.into()));
    }

    /// Sobe ou desce o comando uma posição no grupo.
    pub fn andar_comando(&mut self, chave: &str, em: &ChaveBarra, passo: isize) {
        let v = chaves(self, em);
        let Some(i) = v.iter().position(|k| k == chave) else { return };
        let j = i as isize + passo;
        if j < 0 || j as usize >= v.len() {
            return;
        }
        // `por_em` recebe a posição de antes de tirar o item
        let destino = if passo > 0 { j as usize + 1 } else { j as usize };
        self.por_em(chave, em, Some(destino));
    }

    /// Põe o comando numa aba própria: na primeira caixa dela ou numa nova com o nome da aba.
    pub fn adicionar_a_aba(&mut self, aba: &str, chave: &str) {
        let Some(m) = self.minha_aba(aba) else { return };
        let caixa = m.grupos.iter().find_map(|k| if let ChaveBarra::Minha(n) = k { Some(n.clone()) } else { None });
        let nome = match caixa {
            Some(n) => n,
            None => {
                let n = self.criar_caixa(aba, false);
                if let Some(m) = self.custom.abas.minhas.iter_mut().find(|m| m.nome == aba) {
                    m.grupos.push(ChaveBarra::Minha(n.clone()));
                }
                n
            }
        };
        self.mover_comando(chave, None, &ChaveBarra::Minha(nome), None);
    }

    /// Grupos e caixas que aparecem agora: os da aba em uso ou os do sketch.
    pub fn grupos_em_uso(&self, sketch: bool, aba: &IdAba) -> Vec<ChaveBarra> {
        if !sketch {
            return self.grupos_da_aba(aba);
        }
        crate::organizacao::DO_SKETCH.into_iter().map(ChaveBarra::Grupo).chain(self.custom.groups.iter().filter(|c| c.sketch).map(|c| ChaveBarra::Minha(c.name.clone()))).collect()
    }

    // ------------------------------------------------------------ restaurar

    pub fn restaurar_grupo(&mut self, b: &ChaveBarra) {
        match b {
            ChaveBarra::Grupo(g) => {
                let g = *g;
                let meus: Vec<String> = todas_do_grupo(g, self).iter().map(toolbar::entry_key).chain(toolbar::entries(g).iter().map(toolbar::entry_key)).collect();
                self.custom.hidden.retain(|k| !meus.contains(k));
                self.custom.movidos.retain(|(k, para)| *para != Some(g) && origem(k) != Some(g));
                self.custom.order.retain(|(x, _)| *x != g);
                self.custom.nomes.retain(|(x, _)| *x != g);
            }
            // caixa própria não tem padrão: só volta a mostrar os comandos dela
            ChaveBarra::Minha(_) => {
                let meus = chaves(self, b);
                self.custom.hidden.retain(|k| !meus.contains(k));
            }
        }
    }

    /// Volta os grupos, a visibilidade e as barras da aba ao padrão.
    pub fn restaurar_aba(&mut self, id: &IdAba) {
        for g in self.grupos_da_aba(id) {
            self.restaurar_grupo(&g);
        }
        self.mostrar_aba(id);
        let bancada = match id {
            IdAba::Bancada(b) => Some(*b),
            IdAba::Minha(n) => self.minha_aba(n).map(|m| m.base),
        };
        if let Some(b) = bancada {
            self.barras.retain(|l| l.bancada != b);
        }
    }

    /// Tudo ao padrão. As abas e os grupos que a pessoa criou continuam existindo.
    pub fn restaurar_personalizacao(&mut self) {
        let (groups, minhas) = (std::mem::take(&mut self.custom.groups), std::mem::take(&mut self.custom.abas.minhas));
        self.custom = Default::default();
        self.custom.groups = groups;
        self.custom.abas.minhas = minhas;
        self.barras.clear();
        self.barra_fixos.clear();
    }

    // ------------------------------------------------------------ perfis

    /// Nome do perfil em uso.
    pub fn perfil_em_uso(&self) -> String {
        if self.perfil_atual.is_empty() { crate::i18n::tr("Padrão").to_string() } else { self.perfil_atual.clone() }
    }

    pub fn nomes_de_perfis(&self) -> Vec<String> {
        let mut v = vec![self.perfil_em_uso()];
        v.extend(self.perfis.iter().map(|p| p.nome.clone()));
        v.sort_by_key(|n| n.to_lowercase());
        v
    }

    /// Guarda o perfil em uso e passa para um novo, com a disposição dada. Devolve o nome.
    pub fn criar_perfil(&mut self, nome: &str, retrato: Retrato) -> String {
        let nomes = self.nomes_de_perfis();
        let nome = nome_livre(nome, |n| nomes.iter().any(|x| x == n));
        let antigo = Perfil { nome: self.perfil_em_uso(), retrato: self.retrato() };
        self.perfis.push(antigo);
        self.perfil_atual = nome.clone();
        self.aplicar_retrato(retrato);
        nome
    }

    pub fn trocar_perfil(&mut self, nome: &str) -> bool {
        let Some(i) = self.perfis.iter().position(|p| p.nome == nome) else { return false };
        let novo = self.perfis.remove(i);
        self.perfis.push(Perfil { nome: self.perfil_em_uso(), retrato: self.retrato() });
        self.perfil_atual = novo.nome;
        self.aplicar_retrato(novo.retrato);
        true
    }

    pub fn renomear_perfil(&mut self, nome: &str) -> bool {
        let nome = nome.trim();
        if nome.is_empty() || self.nomes_de_perfis().iter().any(|x| x == nome) {
            return false;
        }
        self.perfil_atual = nome.into();
        true
    }

    /// Apaga o perfil em uso e passa para outro. O único perfil não se apaga.
    pub fn apagar_perfil(&mut self) -> bool {
        if self.perfis.is_empty() {
            return false;
        }
        let p = self.perfis.remove(0);
        self.perfil_atual = p.nome;
        self.aplicar_retrato(p.retrato);
        true
    }

    /// O perfil em uso como arquivo (mesmo formato do perfil de interface).
    pub fn exportar_perfil_atual(&self) -> String {
        crate::config_camadas::exportar_perfil(self)
    }

    /// Importa um arquivo como perfil novo (com o nome dado) e passa a usá-lo.
    pub fn importar_como_perfil(&mut self, nome: &str, texto: &str) -> Result<crate::config_camadas::ResumoPerfil, String> {
        let mut lido = self.clone();
        let resumo = crate::config_camadas::importar_perfil(texto, &mut lido)?;
        let novo = lido.retrato();
        lido.aplicar_retrato(self.retrato());
        lido.criar_perfil(nome, novo);
        *self = lido;
        Ok(resumo)
    }
}

#[cfg(test)]
#[path = "personaliza_testes.rs"]
mod testes;
