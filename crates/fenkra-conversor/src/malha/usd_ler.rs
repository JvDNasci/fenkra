// SPDX-License-Identifier: LGPL-2.1-or-later
//! Leitura do USD em texto e do USDZ que o carrega (B600).
//!
//! O texto vira uma árvore de *prims* com as propriedades que interessam: malha, matriz, cor, material e
//! referência a outro prim do mesmo arquivo. Referência a outro arquivo, variante e animação ficam de
//! fora e vão contadas para o relatório. A versão binária (`usdc`) não é lida: a mensagem pede o texto.
//!
//! O valor de cada propriedade fica achatado numa lista de números ou de textos: `[(0, 0, 1), (2, 0, 0)]`
//! são seis números. Os esquemas daqui sabem quantos vão juntos, e a leitura não recorre em lista aninhada.

use super::{erro, zip, Cena, Malha, Material, No};
use crate::ErroConv;
use fenkra_malha::{compor, IDENTIDADE, PROFUNDIDADE};
use std::collections::HashMap;

fn ruim(m: impl std::fmt::Display) -> ErroConv {
    erro("USD", m)
}

/// Marca da versão binária.
pub(crate) const BINARIO: &[u8] = b"PXR-USDC";

#[derive(Debug, Default)]
struct Valor {
    numeros: Vec<f64>,
    textos: Vec<String>,
}

#[derive(Debug, Default)]
struct Prim {
    /// `class` e `over` só valem por referência
    abstrato: bool,
    tipo: String,
    nome: String,
    caminho: String,
    pai: Option<usize>,
    filhos: Vec<usize>,
    props: HashMap<String, Valor>,
    /// caminho de outro prim deste arquivo
    referencias: Vec<String>,
    nome_mostrado: String,
}

struct Texto<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Texto<'a> {
    /// Pula espaço, vírgula, ponto e vírgula e comentário.
    fn pular(&mut self) {
        while let Some(c) = self.b.get(self.i) {
            match c {
                b'#' => {
                    while self.b.get(self.i).is_some_and(|c| *c != b'\n') {
                        self.i += 1;
                    }
                }
                c if c.is_ascii_whitespace() || matches!(c, b',' | b';') => self.i += 1,
                _ => break,
            }
        }
    }

    fn olhar(&mut self) -> Option<u8> {
        self.pular();
        self.b.get(self.i).copied()
    }

    fn comer(&mut self, c: u8) -> bool {
        let e = self.olhar() == Some(c);
        self.i += usize::from(e);
        e
    }

    fn exigir(&mut self, c: u8) -> Result<(), ErroConv> {
        if self.comer(c) {
            Ok(())
        } else {
            Err(ruim(format!("esperava '{}' na linha {}: o arquivo está cortado ou corrompido", c as char, self.linha())))
        }
    }

    fn linha(&self) -> usize {
        self.b[..self.i.min(self.b.len())].iter().filter(|c| **c == b'\n').count() + 1
    }

    /// Identificador com `:`, `.`, `[` e `]`, como em `color3f[]` e `inputs:diffuseColor.connect`.
    fn palavra(&mut self) -> &'a str {
        self.pular();
        let inicio = self.i;
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'[' | b']' | b'!' | b'-' | b'+') || *c >= 0x80) {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[inicio..self.i]).unwrap_or("")
    }

    /// Número ou palavra solta dentro de um valor. Sem os colchetes de [`Texto::palavra`]: em `[0, 1, 2]` o
    /// último sinal fecha a lista e não faz parte do 2.
    fn atomo(&mut self) -> &'a str {
        self.pular();
        let inicio = self.i;
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'-' | b'+') || *c >= 0x80) {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[inicio..self.i]).unwrap_or("")
    }

    /// Texto entre aspas simples ou duplas, uma ou três.
    fn citado(&mut self) -> Result<String, ErroConv> {
        self.pular();
        let aspa = self.b.get(self.i).copied().filter(|c| matches!(c, b'"' | b'\'')).ok_or_else(|| ruim(format!("esperava um texto entre aspas na linha {}", self.linha())))?;
        let triplo = self.b.get(self.i..self.i + 3).is_some_and(|t| t.iter().all(|c| *c == aspa));
        let n = if triplo { 3 } else { 1 };
        self.i += n;
        let inicio = self.i;
        loop {
            match self.b.get(self.i) {
                None => return Err(ruim("texto sem a aspa final: o arquivo está cortado")),
                Some(b'\\') => self.i += 2,
                Some(c) if *c == aspa && (!triplo || self.b.get(self.i..self.i + 3).is_some_and(|t| t.iter().all(|c| *c == aspa))) => break,
                Some(_) => self.i += 1,
            }
        }
        let t = String::from_utf8_lossy(&self.b[inicio..self.i]).replace("\\\"", "\"").replace("\\\\", "\\");
        self.i += n;
        Ok(t)
    }

    /// Conteúdo de `<caminho>` ou `@arquivo@`.
    fn ate(&mut self, fim: u8) -> Result<String, ErroConv> {
        self.i += 1;
        let inicio = self.i;
        while self.b.get(self.i).is_some_and(|c| *c != fim) {
            self.i += 1;
        }
        if self.i >= self.b.len() {
            return Err(ruim("caminho sem fim: o arquivo está cortado"));
        }
        let t = String::from_utf8_lossy(&self.b[inicio..self.i]).to_string();
        self.i += 1;
        Ok(t)
    }

    /// Pula um bloco inteiro, com o que houver dentro. O cursor está no sinal que abre.
    fn pular_bloco(&mut self) -> Result<(), ErroConv> {
        let mut nivel = 0usize;
        loop {
            match self.olhar() {
                None => return Err(ruim("bloco sem fim: o arquivo está cortado")),
                Some(b'(' | b'[' | b'{') => {
                    nivel += 1;
                    self.i += 1;
                }
                Some(b')' | b']' | b'}') => {
                    self.i += 1;
                    nivel = nivel.saturating_sub(1);
                    if nivel == 0 {
                        return Ok(());
                    }
                }
                Some(b'"' | b'\'') => {
                    self.citado()?;
                }
                Some(b'@') => {
                    self.ate(b'@')?;
                }
                Some(b'<') => {
                    self.ate(b'>')?;
                }
                Some(_) => self.i += 1,
            }
        }
    }

    /// Valor achatado. Arquivo externo entra no texto com `@` na frente.
    fn valor(&mut self) -> Result<Valor, ErroConv> {
        let mut v = Valor::default();
        let mut nivel = 0usize;
        loop {
            match self.olhar() {
                None => return Err(ruim("valor sem fim: o arquivo está cortado")),
                Some(b'(' | b'[') => {
                    nivel += 1;
                    self.i += 1;
                }
                Some(b')' | b']') if nivel > 0 => {
                    nivel -= 1;
                    self.i += 1;
                }
                Some(b'{') => self.pular_bloco()?,
                Some(b'"' | b'\'') => {
                    let t = self.citado()?;
                    v.textos.push(t);
                }
                Some(b'@') => {
                    let t = self.ate(b'@')?;
                    v.textos.push(format!("@{t}"));
                    // o caminho dentro do outro arquivo vem colado: `@a.usd@</Peca>`
                    if self.b.get(self.i) == Some(&b'<') {
                        self.ate(b'>')?;
                    }
                }
                Some(b'<') => {
                    let t = self.ate(b'>')?;
                    v.textos.push(t);
                }
                Some(_) => {
                    let antes = self.i;
                    let w = self.atomo();
                    if self.i == antes {
                        return Err(ruim(format!("valor inválido na linha {}", self.linha())));
                    }
                    match w.parse::<f64>() {
                        Ok(n) => v.numeros.push(n),
                        Err(_) => v.textos.push(w.to_string()),
                    }
                }
            }
            if nivel == 0 {
                return Ok(v);
            }
        }
    }

    /// Metadados entre parênteses: pares `nome = valor`, com um texto solto de documentação.
    fn metadados(&mut self) -> Result<HashMap<String, Valor>, ErroConv> {
        let mut m = HashMap::new();
        self.exigir(b'(')?;
        loop {
            match self.olhar() {
                None => return Err(ruim("metadados sem fim: o arquivo está cortado")),
                Some(b')') => {
                    self.i += 1;
                    return Ok(m);
                }
                Some(b'"' | b'\'') => {
                    self.citado()?;
                }
                Some(_) => {
                    let mut nome = self.palavra();
                    if nome.is_empty() {
                        return Err(ruim(format!("metadado inválido na linha {}", self.linha())));
                    }
                    // `prepend references = ...`
                    while self.olhar() != Some(b'=') {
                        let outro = self.palavra();
                        if outro.is_empty() {
                            return Err(ruim(format!("metadado inválido na linha {}", self.linha())));
                        }
                        nome = outro;
                    }
                    self.exigir(b'=')?;
                    let v = self.valor()?;
                    m.insert(nome.to_string(), v);
                }
            }
        }
    }
}

struct Palco {
    prims: Vec<Prim>,
    por_caminho: HashMap<String, usize>,
    raizes: Vec<usize>,
    /// milímetros por unidade
    mm: f64,
    eixo_y: bool,
    fora: HashMap<&'static str, usize>,
}

impl Palco {
    fn anotar(&mut self, oque: &'static str, n: usize) {
        *self.fora.entry(oque).or_default() += n;
    }

    fn prim(&mut self, t: &mut Texto, espec: &str, pai: Option<usize>, nivel: usize) -> Result<(), ErroConv> {
        if nivel > PROFUNDIDADE {
            return Err(ruim("árvore funda demais"));
        }
        let mut p = Prim { abstrato: espec != "def", pai, ..Default::default() };
        if !matches!(t.olhar(), Some(b'"' | b'\'')) {
            p.tipo = t.palavra().to_string();
        }
        p.nome = t.citado()?;
        p.caminho = format!("{}/{}", pai.map(|i| self.prims[i].caminho.as_str()).unwrap_or(""), p.nome);
        if t.olhar() == Some(b'(') {
            for (nome, v) in t.metadados()? {
                match nome.as_str() {
                    "references" | "payload" | "inherits" | "specializes" => {
                        self.anotar("arquivo externo", v.textos.iter().filter(|c| c.starts_with('@')).count());
                        p.referencias.extend(v.textos.into_iter().filter(|c| c.starts_with('/')));
                    }
                    "displayName" => p.nome_mostrado = v.textos.into_iter().next().unwrap_or_default(),
                    "active" if v.textos.first().is_some_and(|x| x == "false") || v.numeros.first() == Some(&0.) => p.abstrato = true,
                    _ => {}
                }
            }
        }
        let i = self.prims.len();
        self.por_caminho.insert(p.caminho.clone(), i);
        self.prims.push(p);
        match pai {
            Some(q) => self.prims[q].filhos.push(i),
            None => self.raizes.push(i),
        }
        t.exigir(b'{')?;
        while !t.comer(b'}') {
            self.linha(t, i, nivel)?;
        }
        Ok(())
    }

    /// Um filho, uma variante ou uma propriedade de um prim.
    fn linha(&mut self, t: &mut Texto, dono: usize, nivel: usize) -> Result<(), ErroConv> {
        let mut nome = t.palavra();
        match nome {
            "" => return Err(ruim(format!("conteúdo inesperado na linha {}: o arquivo está cortado ou corrompido", t.linha()))),
            "def" | "over" | "class" => return self.prim(t, nome, Some(dono), nivel + 1),
            "variantSet" => {
                t.citado()?;
                t.exigir(b'=')?;
                self.anotar("variante", 1);
                return t.pular_bloco();
            }
            _ => {}
        }
        // o nome da propriedade é a última palavra antes do `=`, do parêntese ou da linha seguinte
        loop {
            while t.b.get(t.i).is_some_and(|c| matches!(c, b' ' | b'\t')) {
                t.i += 1;
            }
            match t.b.get(t.i) {
                Some(c) if matches!(c, b'=' | b'(' | b'\n' | b'\r' | b'}' | b';' | b'#') => break,
                None => break,
                _ => {}
            }
            let outro = t.palavra();
            if outro.is_empty() {
                return Err(ruim(format!("propriedade inválida na linha {}", t.linha())));
            }
            nome = outro;
        }
        let mut valor = None;
        if t.b.get(t.i) == Some(&b'=') {
            t.i += 1;
            if t.olhar() == Some(b'{') {
                t.pular_bloco()?;
                self.anotar("animação", usize::from(nome.ends_with(".timeSamples")));
            } else {
                valor = Some(t.valor()?);
            }
        }
        // metadados da propriedade: a interpolação da cor sai do tamanho da lista
        if t.olhar() == Some(b'(') {
            t.metadados()?;
        }
        if let Some(v) = valor {
            self.prims[dono].props.insert(nome.to_string(), v);
        }
        Ok(())
    }
}

fn abrir(b: &[u8]) -> Result<Palco, ErroConv> {
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    if b.starts_with(BINARIO) {
        return Err(ruim("este arquivo é a versão binária, que o Fenkra ainda não lê: grave como USD em texto (usda) no programa de origem"));
    }
    if !b.starts_with(b"#usda") {
        return Err(ruim("o arquivo não começa com a marca do USD em texto"));
    }
    let mut t = Texto { b, i: 0 };
    // sem declaração, a norma manda centímetro e Y para cima
    let mut p = Palco { prims: vec![], por_caminho: HashMap::new(), raizes: vec![], mm: 10., eixo_y: true, fora: HashMap::new() };
    if t.olhar() == Some(b'(') {
        let m = t.metadados()?;
        if let Some(v) = m.get("metersPerUnit").and_then(|v| v.numeros.first()) {
            if !v.is_finite() || *v <= 0. {
                return Err(ruim("unidade inválida em metersPerUnit"));
            }
            p.mm = v * 1000.;
        }
        p.eixo_y = m.get("upAxis").and_then(|v| v.textos.first()).is_none_or(|e| e != "Z");
        p.anotar("arquivo externo", m.get("subLayers").map(|v| v.textos.len()).unwrap_or(0));
    }
    while t.olhar().is_some() {
        match t.palavra() {
            espec @ ("def" | "over" | "class") => p.prim(&mut t, espec, None, 0)?,
            _ => return Err(ruim(format!("conteúdo inesperado na linha {}: o arquivo está cortado ou corrompido", t.linha()))),
        }
    }
    Ok(p)
}

fn giro(eixo: usize, graus: f64) -> [f64; 12] {
    let (s, c) = graus.to_radians().sin_cos();
    match eixo {
        0 => [1., 0., 0., 0., 0., c, -s, 0., 0., s, c, 0.],
        1 => [c, 0., s, 0., 0., 1., 0., 0., -s, 0., c, 0.],
        _ => [c, -s, 0., 0., s, c, 0., 0., 0., 0., 1., 0.],
    }
}

/// Matriz do prim, em milímetros. `None` se ele não declara nenhuma. Operação desconhecida é erro: peça
/// no lugar errado é pior do que arquivo recusado.
fn matriz(p: &Prim, mm: f64) -> Result<Option<[f64; 12]>, ErroConv> {
    let Some(ordem) = p.props.get("xformOpOrder") else { return Ok(None) };
    let mut m = IDENTIDADE;
    for op in &ordem.textos {
        let v = &p.props.get(op.as_str()).ok_or_else(|| ruim(format!("'{}' usa a transformação {op}, que não está no arquivo", p.caminho)))?.numeros;
        let tipo = op.split(':').nth(1).unwrap_or("");
        let n = |quantos: usize| if v.len() == quantos && v.iter().all(|x| x.is_finite()) { Ok(()) } else { Err(ruim(format!("transformação {op} inválida em '{}'", p.caminho))) };
        let passo = match tipo {
            "transform" => {
                n(16)?;
                // vetor linha: o deslocamento está na última linha
                [v[0], v[4], v[8], v[12] * mm, v[1], v[5], v[9], v[13] * mm, v[2], v[6], v[10], v[14] * mm]
            }
            "translate" => {
                n(3)?;
                [1., 0., 0., v[0] * mm, 0., 1., 0., v[1] * mm, 0., 0., 1., v[2] * mm]
            }
            "scale" => {
                n(3)?;
                [v[0], 0., 0., 0., 0., v[1], 0., 0., 0., 0., v[2], 0.]
            }
            "rotateX" | "rotateY" | "rotateZ" => {
                n(1)?;
                giro(usize::from(tipo.as_bytes()[6] - b'X'), v[0])
            }
            "rotateXYZ" | "rotateXZY" | "rotateYXZ" | "rotateYZX" | "rotateZXY" | "rotateZYX" => {
                n(3)?;
                // o primeiro eixo do nome gira primeiro, então fica à direita do produto
                tipo.as_bytes()[6..].iter().map(|e| usize::from(e - b'X')).fold(IDENTIDADE, |a, e| compor(&giro(e, v[e]), &a))
            }
            "orient" => {
                n(4)?;
                let k = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                if k < 1e-12 {
                    return Err(ruim(format!("transformação {op} inválida em '{}'", p.caminho)));
                }
                let [w, x, y, z] = [v[0] / k, v[1] / k, v[2] / k, v[3] / k];
                [1. - 2. * (y * y + z * z), 2. * (x * y - z * w), 2. * (x * z + y * w), 0., 2. * (x * y + z * w), 1. - 2. * (x * x + z * z), 2. * (y * z - x * w), 0., 2. * (x * z - y * w), 2. * (y * z + x * w), 1. - 2. * (x * x + y * y), 0.]
            }
            _ => return Err(ruim(format!("transformação {op} em '{}' ainda não é lida: grave a posição como matriz", p.caminho))),
        };
        m = compor(&m, &passo);
    }
    Ok(Some(m))
}

struct Montagem<'a> {
    palco: &'a Palco,
    cena: Cena,
    /// conteúdo de cada prim (malha e filhos), sem a matriz dele
    conteudos: HashMap<usize, usize>,
    pilha: Vec<usize>,
    materiais: HashMap<usize, usize>,
}

impl Montagem<'_> {
    /// Material do prim ou do antepassado mais próximo que tenha um.
    fn material_de(&mut self, mut i: usize) -> Option<usize> {
        let palco = self.palco;
        let caminho = loop {
            let p = &palco.prims[i];
            if let Some(c) = p.props.get("material:binding").and_then(|v| v.textos.first()) {
                break c.clone();
            }
            i = p.pai?;
        };
        let Some(&m) = palco.por_caminho.get(&caminho) else {
            self.cena.ignorar("material sem definição", 1);
            return None;
        };
        if let Some(k) = self.materiais.get(&m) {
            return Some(*k);
        }
        let p = &palco.prims[m];
        let sombra = p.filhos.iter().map(|f| &palco.prims[*f]).find(|f| f.props.contains_key("inputs:diffuseColor"))?;
        let numero = |nome: &str, padrao: f64| sombra.props.get(nome).and_then(|v| v.numeros.first()).copied().filter(|v| v.is_finite()).unwrap_or(padrao) as f32;
        let cor = &sombra.props["inputs:diffuseColor"].numeros;
        let [r, g, b] = cor[..] else { return None };
        self.cena.materiais.push(Material { nome: p.nome.clone(), cor: [r as f32, g as f32, b as f32, numero("inputs:opacity", 1.)], metal: numero("inputs:metallic", 0.), rugosidade: numero("inputs:roughness", 0.5) });
        let k = self.cena.materiais.len() - 1;
        self.materiais.insert(m, k);
        Some(k)
    }

    fn malha(&mut self, i: usize) -> Result<Option<usize>, ErroConv> {
        let palco = self.palco;
        let p = &palco.prims[i];
        let mm = palco.mm;
        let vazia: &[f64] = &[];
        let lista = |nome: &str| p.props.get(nome).map(|v| v.numeros.as_slice()).unwrap_or(vazia);
        let (pontos, contas, indices) = (lista("points"), lista("faceVertexCounts"), lista("faceVertexIndices"));
        if pontos.is_empty() || contas.is_empty() {
            return Ok(None);
        }
        if pontos.len() % 3 != 0 {
            return Err(ruim(format!("a malha '{}' tem ponto incompleto", p.caminho)));
        }
        let mut m = Malha { nome: p.nome_mostrado.clone(), pos: pontos.chunks_exact(3).map(|q| [q[0] * mm, q[1] * mm, q[2] * mm]).collect(), ..Default::default() };
        let mut k = 0usize;
        for c in contas {
            if !(0. ..=1e9).contains(c) {
                return Err(ruim(format!("a malha '{}' tem contagem de face inválida", p.caminho)));
            }
            let n = *c as usize;
            let f = indices.get(k..k + n).ok_or_else(|| ruim(format!("a malha '{}' tem menos índices do que as faces pedem", p.caminho)))?;
            if f.iter().any(|v| !(0. ..m.pos.len() as f64).contains(v)) {
                return Err(ruim(format!("a malha '{}' tem face com vértice inexistente", p.caminho)));
            }
            for j in 1..n.saturating_sub(1) {
                m.tris.push([f[0] as u32, f[j] as u32, f[j + 1] as u32]);
            }
            k += n;
        }
        if p.props.get("orientation").and_then(|v| v.textos.first()).is_some_and(|o| o == "leftHanded") {
            m.tris.iter_mut().for_each(|t| t.swap(1, 2));
        }
        m.conferir("USD")?;
        let cores = lista("primvars:displayColor");
        let opaco = lista("primvars:displayOpacity").first().copied().unwrap_or(1.);
        let byte = |v: f64| (v.clamp(0., 1.) * 255.).round() as u8;
        let (n_pos, nome) = (m.pos.len(), p.nome.clone());
        m.material = self.material_de(i);
        if m.material.is_none() {
            if let [r, g, b] = cores[..] {
                m.material = Some(self.cena.material(&nome, [r as f32, g as f32, b as f32, opaco as f32]));
            } else if cores.len() == n_pos * 3 {
                m.cor_v = cores.chunks_exact(3).map(|c| [byte(c[0]), byte(c[1]), byte(c[2]), byte(opaco)]).collect();
            } else if !cores.is_empty() {
                self.cena.ignorar("cor por face", 1);
            }
        }
        self.cena.malhas.push(m);
        Ok(Some(self.cena.malhas.len() - 1))
    }

    fn novo_no(&mut self, no: No) -> Result<usize, ErroConv> {
        self.cena.nos.push(no);
        if self.cena.nos.len() > fenkra_malha::LIMITE_OCORRENCIAS {
            return Err(ruim("nós demais na árvore"));
        }
        Ok(self.cena.nos.len() - 1)
    }

    /// Malha e filhos do prim, com o que ele traz por referência. Quem é referenciado várias vezes vira
    /// um nó só, e a peça repetida continua uma peça.
    fn conteudo(&mut self, i: usize) -> Result<usize, ErroConv> {
        let palco = self.palco;
        if let Some(n) = self.conteudos.get(&i) {
            return Ok(*n);
        }
        if self.pilha.contains(&i) || self.pilha.len() > PROFUNDIDADE {
            return Err(ruim("referências em círculo ou fundas demais"));
        }
        self.pilha.push(i);
        let p = &palco.prims[i];
        let mut no = No::novo("");
        if p.tipo == "Mesh" {
            no.malhas.extend(self.malha(i)?);
        } else if matches!(p.tipo.as_str(), "Cube" | "Sphere" | "Cylinder" | "Cone" | "Capsule" | "Plane") {
            self.cena.ignorar("sólido paramétrico sem malha pronta", 1);
        } else if matches!(p.tipo.as_str(), "BasisCurves" | "NurbsCurves" | "Points") {
            self.cena.ignorar("ponto ou linha", 1);
        } else if p.tipo == "Camera" {
            self.cena.ignorar("câmera", 1);
        } else if p.tipo.ends_with("Light") {
            self.cena.ignorar("luz", 1);
        } else if p.tipo == "PointInstancer" {
            self.cena.ignorar("protótipo", 1);
        }
        let com_matriz = p.props.contains_key("xformOpOrder");
        for r in &p.referencias {
            let Some(&alvo) = palco.por_caminho.get(r) else { return Err(ruim(format!("'{}' aponta para {r}, que não está no arquivo", p.caminho))) };
            // a matriz de quem referencia manda sobre a do referenciado
            let c = if com_matriz { self.conteudo(alvo)? } else { self.no(alvo)? };
            no.filhos.push(c);
        }
        if p.tipo != "PointInstancer" {
            for &f in &p.filhos {
                if !palco.prims[f].abstrato && !matches!(palco.prims[f].tipo.as_str(), "Material" | "Shader" | "GeomSubset") {
                    let c = self.no(f)?;
                    no.filhos.push(c);
                }
            }
        }
        self.pilha.pop();
        let n = self.novo_no(no)?;
        self.conteudos.insert(i, n);
        Ok(n)
    }

    fn no(&mut self, i: usize) -> Result<usize, ErroConv> {
        let palco = self.palco;
        let c = self.conteudo(i)?;
        let p = &palco.prims[i];
        // `purpose = "guide"` e invisível são ajuda de cena, não peça
        let diz = |nome: &str, valor: &str| p.props.get(nome).and_then(|v| v.textos.first()).is_some_and(|t| t == valor);
        let mut no = No::novo(if p.nome_mostrado.is_empty() { &p.nome } else { &p.nome_mostrado });
        no.local = matriz(p, palco.mm)?.unwrap_or(IDENTIDADE);
        if diz("purpose", "guide") || diz("purpose", "proxy") || diz("visibility", "invisible") {
            self.cena.ignorar("objeto oculto", 1);
        } else {
            no.filhos = vec![c];
        }
        self.novo_no(no)
    }
}

pub(crate) fn ler(b: &[u8]) -> Result<Cena, ErroConv> {
    let palco = abrir(b)?;
    let mut m = Montagem { palco: &palco, cena: Cena::default(), conteudos: HashMap::new(), pilha: vec![], materiais: HashMap::new() };
    for (oque, n) in &palco.fora {
        m.cena.ignorar(oque, *n);
    }
    for &r in &palco.raizes {
        let p = &palco.prims[r];
        if p.abstrato || matches!(p.tipo.as_str(), "Material" | "Shader") {
            continue;
        }
        let i = m.no(r)?;
        // a raiz que só embrulha uma árvore cede o nome a ela
        if p.tipo != "Mesh" && p.filhos.len() == 1 {
            m.cena.nos[i].nome.clear();
        }
        m.cena.raizes.push(i);
    }
    let mut c = m.cena;
    // o ramo sem malha (materiais, câmeras) não pode virar peça vazia
    podar(&mut c);
    let nomes = [(1., "MILLIMETER"), (10., "CENTIMETER"), (1000., "METER"), (25.4, "INCH"), (304.8, "FOOT"), (0.001, "MICROMETER")];
    c.unidade = nomes.iter().find(|(v, _)| (palco.mm - v).abs() < 1e-9 * v).map(|(_, n)| n.to_string()).unwrap_or_else(|| "MILLIMETER".into());
    if palco.eixo_y {
        c.embrulhar([1., 0., 0., 0., 0., 0., -1., 0., 0., 1., 0., 0.]);
    }
    Ok(c)
}

/// Tira das listas os nós que não levam a nenhuma malha. Os filhos vêm antes dos pais em `nos`.
fn podar(c: &mut Cena) {
    let mut util = vec![false; c.nos.len()];
    for i in 0..c.nos.len() {
        let filhos: Vec<usize> = c.nos[i].filhos.iter().copied().filter(|f| util[*f]).collect();
        util[i] = !c.nos[i].malhas.is_empty() || !filhos.is_empty();
        c.nos[i].filhos = filhos;
    }
    c.raizes.retain(|r| util[*r]);
}

/// A cena de um pacote USDZ: o arquivo principal é o primeiro em texto.
pub(crate) fn ler_pacote(b: &[u8]) -> Result<Cena, ErroConv> {
    let nomes = zip::nomes(b);
    let termina = |fim: &str| nomes.iter().find(|n| n.to_lowercase().ends_with(fim));
    let Some(nome) = termina(".usda").or_else(|| termina(".usd")) else {
        return Err(if termina(".usdc").is_some() { ruim("o pacote traz a versão binária, que o Fenkra ainda não lê: grave com o USD em texto (usda)") } else { ruim("o pacote está cortado ou não tem um arquivo USD") });
    };
    let dentro = zip::abrir(b, |n| n == nome.as_str())?.ok_or_else(|| ruim("o pacote está cortado"))?;
    ler(&dentro)
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_malha::cena::cubo;

    #[test]
    fn o_que_o_fenkra_grava_volta_igual_em_polegada() {
        let mut c = Cena { nome: "Conjunto".into(), ..Default::default() };
        let mut m = cubo("Pino", 10.);
        m.material = Some(c.material("Cor", [1., 0., 0., 1.]));
        let peca = c.raiz_com(m);
        // o segundo pino deslocado e girado 90 graus em Z: x vai de 40 a 50
        let mut outro = c.nos[peca].clone();
        outro.local = [0., -1., 0., 50., 1., 0., 0., 0., 0., 0., 1., 0.];
        c.nos.push(outro);
        c.raizes.push(1);
        let mut v = ler(super::super::usd::gravar_texto(&c, 25.4).as_bytes()).unwrap();
        v.enxugar();
        let l = v.no_lugar();
        assert_eq!((v.malhas.len(), l.len()), (1, 2));
        assert_eq!(v.unidade, "INCH");
        assert!(l.iter().all(|m| (m.volume() - 1000.).abs() < 1e-6));
        let (a, b) = l[1].caixa().unwrap();
        assert!((a[0] - 40.).abs() < 1e-9 && (b[0] - 50.).abs() < 1e-9, "{a:?} {b:?}");
        assert_eq!(v.cor_de(&v.malhas[0]), Some([1., 0., 0., 1.]));
        assert_eq!(v.malhas[0].nome, "Pino");
    }

    /// Quadrado de 1 x 2 cm, sem unidade nem eixo declarados: a norma manda centímetro e Y para cima.
    const DE_FORA: &str = r#"#usda 1.0
def Xform "Mundo" (
    kind = "component"
    customData = { string autor = "x { y" }
)
{
    double3 xformOp:translate = (1, 0, 0)
    float xformOp:rotateZ = 90
    uniform token[] xformOpOrder = ["xformOp:translate", "xformOp:rotateZ"]
    def Camera "Olho" { float focalLength = 35 }
    def Mesh "Placa"
    {
        int[] faceVertexCounts = [4]
        int[] faceVertexIndices = [0, 1, 2, 3]
        point3f[] points = [(0, 0, 0), (1, 0, 0), (1, 2, 0), (0, 2, 0)] # quatro cantos
        color3f[] primvars:displayColor = [(0, 0, 1)] (
            interpolation = "constant"
        )
    }
}
"#;

    #[test]
    fn arquivo_de_fora_com_operacoes_separadas_e_padroes_da_norma() {
        let c = ler(DE_FORA.as_bytes()).unwrap();
        let m = &c.no_lugar()[0];
        assert!((m.area() - 200.).abs() < 1e-9, "1 x 2 cm são 200 mm²: {}", m.area());
        // girado 90 graus: x de 10 - 20 a 10; o Y do arquivo vira o Z daqui, de 0 a 10
        let (a, b) = m.caixa().unwrap();
        for (x, y) in [(a[0], -10.), (b[0], 10.), (a[2], 0.), (b[2], 10.)] {
            assert!((x - y).abs() < 1e-9, "{a:?} {b:?}");
        }
        assert_eq!(c.cor_de(&c.malhas[0]), Some([0., 0., 1., 1.]));
        assert_eq!(c.ignorados.get("câmera"), Some(&1));
    }

    #[test]
    fn cortado_binario_e_referencia_perdida_dao_erro() {
        let inteiro = DE_FORA.trim_end();
        for n in 6..inteiro.len() {
            assert!(ler(&inteiro.as_bytes()[..n]).is_err() || !inteiro[..n].contains("def"), "cortado em {n}");
        }
        assert!(ler(b"PXR-USDC\0\0").unwrap_err().to_string().contains("binária"));
        let perdida = "#usda 1.0\ndef \"A\" (references = </Nada>) {}\n";
        assert!(ler(perdida.as_bytes()).unwrap_err().to_string().contains("não está no arquivo"));
        let circulo = "#usda 1.0\ndef \"A\" (references = </A>) {}\n";
        assert!(ler(circulo.as_bytes()).unwrap_err().to_string().contains("círculo"));
        let indice = DE_FORA.replace("[0, 1, 2, 3]", "[0, 1, 2, 9]");
        assert!(ler(indice.as_bytes()).unwrap_err().to_string().contains("inexistente"));
    }
}
