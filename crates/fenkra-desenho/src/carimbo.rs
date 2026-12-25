// SPDX-License-Identifier: LGPL-2.1-or-later
//! B602: carimbo ou folha a partir de um DXF que a pessoa já tem.
//!
//! O arquivo vira uma [`Arte`] (traços, textos e preenchimentos em mm) guardada no modelo de folha.
//! Depois dela, o reconhecimento procura os lugares onde entra cada valor, por três regras, da mais
//! certa para a menos certa: atributo de bloco, marca `{{campo}}` e rótulo conhecido (em português ou
//! inglês) com espaço ao lado. Só as sugestões de confiança alta nascem ligadas; as outras esperam a
//! pessoa. Nada usa IA: são tabelas de nomes e geometria das caixas.

use crate::camadas::{cor_do_indice, Aparencia, Camada, TipoTraco};
use crate::modelo_folha::{Alinhamento, BlocoTitulo, Caixa, Margens, ModeloFolha};
use crate::layout::chave_de_campo;
use crate::{Format, FIELDS, V2};
use fenkra_dxf::{Anexo, Entidade, P2};
use serde::{Deserialize, Serialize};

/// Menor altura de texto (mm) antes de cortar.
pub const ALTURA_MINIMA: f64 = 1.8;
/// Folga entre o valor e as linhas da caixa (mm).
pub const FOLGA: f64 = 0.8;

fn sim() -> bool {
    true
}

/// Linha do desenho importado, em mm a partir do canto inferior esquerdo da arte.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Traco {
    pub pts: Vec<V2>,
    #[serde(default)]
    pub camada: String,
    /// o que o próprio traço muda em relação à camada dele
    #[serde(default, skip_serializing_if = "Aparencia::vazia")]
    pub estilo: Aparencia,
}

/// Texto fixo do desenho importado. `pos` é a linha de base da primeira linha, no alinhamento dado.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct TextoArte {
    pub pos: V2,
    pub altura: f64,
    #[serde(default)]
    pub angulo: f64,
    #[serde(default)]
    pub alinhar: Alinhamento,
    pub texto: String,
    #[serde(default)]
    pub camada: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<[u8; 3]>,
}

impl TextoArte {
    /// Caixa aproximada do texto (só para o que está deitado ou em pé).
    pub fn caixa(&self) -> Caixa {
        let linhas: Vec<&str> = self.texto.lines().collect();
        let w = linhas.iter().map(|l| largura_texto(l, self.altura)).fold(0., f64::max);
        let n = linhas.len().max(1) as f64;
        let x0 = match self.alinhar {
            Alinhamento::Esquerda => 0.,
            Alinhamento::Centro => -w / 2.,
            Alinhamento::Direita => -w,
        };
        let (y0, y1) = (-(n - 1.) * self.altura * 1.4, self.altura);
        let (s, c) = self.angulo.to_radians().sin_cos();
        let mut lo = [f64::MAX; 2];
        let mut hi = [f64::MIN; 2];
        for (x, y) in [(x0, y0), (x0 + w, y0), (x0, y1), (x0 + w, y1)] {
            let p = [self.pos[0] + x * c - y * s, self.pos[1] + x * s + y * c];
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    fn centro(&self) -> V2 {
        let (lo, hi) = self.caixa();
        [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.]
    }
}

/// De onde veio o campo.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Origem {
    Atributo(String),
    Marca,
    Rotulo(String),
    Manual,
}

/// Quanto o reconhecimento confia na sugestão.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, PartialOrd, Ord)]
pub enum Confianca {
    #[default]
    Baixa,
    Media,
    Alta,
}

impl Confianca {
    pub fn label(self) -> &'static str {
        match self {
            Confianca::Alta => "confiança alta",
            Confianca::Media => "confiança média",
            Confianca::Baixa => "confiança baixa",
        }
    }
}

/// Lugar onde entra um valor.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CampoArte {
    pub caixa: Caixa,
    /// texto com campos `{chave}`; vazio = a pessoa ainda não escolheu
    #[serde(default)]
    pub propriedade: String,
    #[serde(default)]
    pub ligado: bool,
    #[serde(default)]
    pub confianca: Confianca,
    pub origem: Origem,
    /// altura do texto (mm)
    pub altura: f64,
    #[serde(default)]
    pub alinhar: Alinhamento,
    #[serde(default)]
    pub negrito: bool,
    /// o texto que estava no lugar: é o que aparece enquanto o campo não está ligado
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amostra: Option<TextoArte>,
}

impl CampoArte {
    /// Nome curto para a lista de conferência.
    pub fn nome(&self) -> String {
        match &self.origem {
            Origem::Atributo(t) => t.clone(),
            Origem::Rotulo(r) => r.clone(),
            Origem::Marca => self.amostra.as_ref().map(|t| t.texto.clone()).unwrap_or_default(),
            Origem::Manual => String::new(),
        }
    }
}

/// O desenho importado e os campos dele.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Arte {
    pub largura: f64,
    pub altura: f64,
    /// folha inteira (presa ao canto da folha) ou só o carimbo (preso ao canto da moldura)
    #[serde(default = "sim")]
    pub inteira: bool,
    /// onde fica o carimbo dentro da arte: tabelas e vistas passam longe dele
    pub carimbo: Caixa,
    #[serde(default)]
    pub camadas: Vec<Camada>,
    #[serde(default)]
    pub tracos: Vec<Traco>,
    #[serde(default)]
    pub textos: Vec<TextoArte>,
    /// contornos cheios (hachura sólida), por camada
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cheios: Vec<(String, Vec<V2>)>,
    #[serde(default)]
    pub campos: Vec<CampoArte>,
}

impl Arte {
    pub fn camada(&self, nome: &str) -> Option<&Camada> {
        self.camadas.iter().find(|c| c.nome == nome)
    }

    /// Caixa delimitada pelas linhas retas em volta do ponto; sem linha de um lado, a borda da arte.
    pub fn celula(&self, p: V2) -> Caixa {
        let (mut lo, mut hi) = ([0., 0.], [self.largura, self.altura]);
        for t in &self.tracos {
            if self.camada(&t.camada).is_some_and(|c| !c.ligada) {
                continue;
            }
            for s in t.pts.windows(2) {
                let (a, b) = (s[0], s[1]);
                // k: eixo em que a linha limita (0 = linha em pé)
                for k in 0..2 {
                    let j = 1 - k;
                    if (a[k] - b[k]).abs() > 0.05 || p[j] < a[j].min(b[j]) - 0.05 || p[j] > a[j].max(b[j]) + 0.05 {
                        continue;
                    }
                    if a[k] <= p[k] {
                        lo[k] = f64::max(lo[k], a[k]);
                    } else {
                        hi[k] = f64::min(hi[k], a[k]);
                    }
                }
            }
        }
        (lo, hi)
    }

    /// A caixa em volta de `p` menos os textos que já estão nela.
    pub fn area_livre(&self, p: V2, obstaculos: &[Caixa]) -> Caixa {
        let (mut lo, mut hi) = self.celula(p);
        // primeiro os vizinhos na mesma faixa (limitam os lados), depois os de cima e de baixo
        for b in obstaculos {
            if b.0[1] < p[1] + 0.2 && b.1[1] > p[1] - 0.2 {
                if b.1[0] <= p[0] && b.1[0] > lo[0] {
                    lo[0] = b.1[0] + 1.;
                } else if b.0[0] >= p[0] && b.0[0] < hi[0] {
                    hi[0] = b.0[0] - 1.;
                }
            }
        }
        for b in obstaculos {
            if b.0[0] >= hi[0] - 0.2 || b.1[0] <= lo[0] + 0.2 {
                continue;
            }
            if b.0[1] >= p[1] && b.0[1] < hi[1] {
                hi[1] = b.0[1] - 0.3;
            } else if b.1[1] <= p[1] && b.1[1] > lo[1] {
                lo[1] = b.1[1] + 0.3;
            }
        }
        (lo, hi)
    }

    /// Campo sob o ponto (o menor, quando há sobreposição).
    pub fn campo_em(&self, p: V2) -> Option<usize> {
        let area = |c: &Caixa| (c.1[0] - c.0[0]) * (c.1[1] - c.0[1]);
        self.campos
            .iter()
            .enumerate()
            .filter(|(_, c)| p[0] >= c.caixa.0[0] && p[0] <= c.caixa.1[0] && p[1] >= c.caixa.0[1] && p[1] <= c.caixa.1[1])
            .min_by(|a, b| area(&a.1.caixa).total_cmp(&area(&b.1.caixa)))
            .map(|(i, _)| i)
    }

    /// Campo marcado pela pessoa no ponto clicado. O texto que estiver ali vira a amostra, que some
    /// quando o campo é ligado.
    pub fn campo_manual(&mut self, p: V2) -> usize {
        if let Some(i) = self.campo_em(p) {
            return i;
        }
        let sobre = self.textos.iter().position(|t| {
            let (lo, hi) = t.caixa();
            p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1]
        });
        let amostra = sobre.map(|i| self.textos.remove(i));
        let mut obst: Vec<Caixa> = self.textos.iter().map(TextoArte::caixa).collect();
        obst.extend(self.campos.iter().map(|c| c.caixa));
        let q = amostra.as_ref().map_or(p, TextoArte::centro);
        let caixa = self.area_livre(q, &obst);
        let altura = amostra.as_ref().map_or_else(|| 3.5_f64.min((caixa.1[1] - caixa.0[1]) * 0.6), |t| t.altura).max(ALTURA_MINIMA);
        let alinhar = amostra.as_ref().map_or(Alinhamento::Esquerda, |t| t.alinhar);
        self.campos.push(CampoArte { caixa, propriedade: String::new(), ligado: false, confianca: Confianca::Alta, origem: Origem::Manual, altura, alinhar, negrito: false, amostra });
        self.campos.len() - 1
    }

    /// Tira o campo e devolve o texto dele ao desenho.
    pub fn remover_campo(&mut self, i: usize) {
        if i < self.campos.len() {
            let c = self.campos.remove(i);
            self.textos.extend(c.amostra);
        }
    }

    /// Liga as sugestões de confiança pelo menos `minima` que têm propriedade.
    pub fn ligar(&mut self, minima: Confianca) -> usize {
        let mut n = 0;
        for c in self.campos.iter_mut().filter(|c| !c.ligado && c.confianca >= minima && !c.propriedade.is_empty()) {
            c.ligado = true;
            n += 1;
        }
        n
    }

    /// Campos ligados cujo valor não cabe nem no tamanho mínimo.
    pub fn cortados(&self, valores: &std::collections::HashMap<String, String>) -> Vec<usize> {
        self.campos.iter().enumerate().filter(|(_, c)| c.ligado && encaixar_campo(c, &crate::resolve(&c.propriedade, valores)).cortado).map(|(i, _)| i).collect()
    }
}

/// Largura aproximada do texto, puxando para o lado seguro (maiúsculas e letras largas).
pub fn largura_texto(t: &str, altura: f64) -> f64 {
    let letras: f64 = t
        .chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' => 0.34,
            'M' | 'W' | 'm' | 'w' | '@' | '%' => 0.92,
            c if c.is_uppercase() => 0.74,
            _ => 0.62,
        })
        .sum();
    letras * altura
}

/// Texto pronto para uma caixa.
#[derive(Clone, PartialEq, Debug)]
pub struct Encaixe {
    pub linhas: Vec<String>,
    pub altura: f64,
    /// não coube inteiro: falta texto ou ele saiu menor que o mínimo
    pub cortado: bool,
}

impl Encaixe {
    /// Altura do bloco de linhas, da base da última ao topo da primeira.
    pub fn alto(&self) -> f64 {
        self.altura * (1.4 * self.linhas.len() as f64 - 0.4)
    }
}

fn alto(n: usize, s: f64) -> f64 {
    s * (1.4 * n as f64 - 0.25)
}

/// Põe `valor` numa área de `w` × `h` mm: encolhe até `minimo`, depois quebra em linhas e, se ainda
/// não couber, corta com reticências e avisa. Nunca passa da área.
pub fn encaixar(valor: &str, w: f64, h: f64, altura: f64, minimo: f64) -> Encaixe {
    let w = w.max(1.);
    let linhas: Vec<String> = valor.lines().map(str::to_string).collect();
    if linhas.is_empty() {
        return Encaixe { linhas, altura, cortado: false };
    }
    let larga = |ls: &[String], s: f64| ls.iter().map(|l| largura_texto(l, s)).fold(0., f64::max);
    let mut s = altura.max(minimo);
    while s > minimo && (larga(&linhas, s) > w || alto(linhas.len(), s) > h) {
        s = (s - 0.1).max(minimo);
    }
    if larga(&linhas, s) <= w && alto(linhas.len(), s) <= h {
        return Encaixe { linhas, altura: s, cortado: false };
    }
    // no mínimo ainda não coube: quebra por palavras
    let mut q: Vec<String> = vec![];
    for l in &linhas {
        let mut atual = String::new();
        for palavra in l.split_whitespace() {
            let junto = if atual.is_empty() { palavra.to_string() } else { format!("{atual} {palavra}") };
            if largura_texto(&junto, s) <= w || atual.is_empty() {
                atual = junto;
            } else {
                q.push(std::mem::replace(&mut atual, palavra.to_string()));
            }
        }
        q.push(atual);
    }
    let cabem = ((h / s + 0.25) / 1.4).floor().max(0.) as usize;
    let mut cortado = q.len() > cabem.max(1);
    q.truncate(cabem.max(1));
    let n = q.len();
    for (i, l) in q.iter_mut().enumerate() {
        let sobra = i + 1 == n && cortado;
        if largura_texto(l, s) > w || sobra {
            cortado = true;
            while !l.is_empty() && largura_texto(l, s) + largura_texto("…", s) > w {
                l.pop();
            }
            l.push('…');
        }
    }
    // caixa mais baixa que o mínimo: encolhe para não passar dela
    if alto(n, s) > h {
        s = (h / (1.4 * n as f64 - 0.25)).max(0.5);
        cortado = true;
    }
    Encaixe { linhas: q, altura: s, cortado }
}

/// O valor de um campo dentro da caixa dele, com as folgas.
pub fn encaixar_campo(c: &CampoArte, valor: &str) -> Encaixe {
    encaixar(valor, c.caixa.1[0] - c.caixa.0[0] - 2. * FOLGA, c.caixa.1[1] - c.caixa.0[1] - 2. * FOLGA * 0.6, c.altura, ALTURA_MINIMA)
}

// ---------- reconhecimento ----------

/// Nomes conhecidos (já sem acento e em minúsculas) de cada propriedade.
const NOMES: [(&str, &[&str]); 14] = [
    ("{codigo}", &["codigo", "cod", "desenho no", "desenho n°", "n° desenho", "numero do desenho", "no do desenho", "part number", "part no", "partnumber", "pn", "dwg no", "dwg number", "drawing no", "drawing number", "codigo da peca"]),
    ("{descricao}", &["titulo", "title", "descricao", "description", "denominacao", "nome da peca", "part name"]),
    ("{material}", &["material", "mat"]),
    ("{massa}", &["massa", "peso", "mass", "weight"]),
    ("{escala}", &["escala", "scale", "esc"]),
    ("{folha}/{folhas}", &["folha", "sheet", "pagina", "page", "fl"]),
    ("{folhas}", &["folhas", "total de folhas", "sheets"]),
    ("{formato}", &["formato", "size", "format"]),
    ("{data}", &["data", "date", "emissao"]),
    ("{desenhista}", &["desenhista", "desenhado", "desenhado por", "drawn", "drawn by", "projetista", "projetado", "projetado por"]),
    ("{verificado}", &["verificado", "verificado por", "checked", "checked by", "conferido", "conferido por"]),
    ("{aprovado}", &["aprovado", "aprovado por", "approved", "approved by", "aprov"]),
    ("{revisao}", &["revisao", "rev", "revision"]),
    ("{empresa}", &["empresa", "company", "firma"]),
];

/// Nomes que podem querer dizer mais de uma coisa: viram sugestão de confiança baixa.
const DUVIDOSOS: [(&str, &str); 5] = [("desenho", "{desenhista}"), ("numero", "{codigo}"), ("nome", "{descricao}"), ("name", "{descricao}"), ("des", "{desenhista}")];

/// Propriedades próprias comuns: viram campo de propriedade personalizada.
const PROPRIOS: [(&str, &[&str]); 3] = [("{cliente}", &["cliente", "client", "customer"]), ("{observacoes}", &["observacoes", "obs", "notas", "notes", "remarks"]), ("{volume}", &["volume"])];

/// Minúsculas, sem acento, sem pontuação no fim, um espaço só.
pub fn normalizar(t: &str) -> String {
    let s: String = t
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'º' => '°',
            '_' | '-' => ' ',
            '.' => ' ',
            c => c,
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.trim_end_matches([':', ' ', '=']).replace("n° do", "no do")
}

/// Propriedade sugerida para um nome e a confiança de quem a ofereceu (`Alta` = nome conhecido).
pub fn propriedade_do_nome(nome: &str) -> Option<(String, Confianca)> {
    let n = normalizar(nome);
    let n = n.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    if n.is_empty() {
        return None;
    }
    for (p, nomes) in NOMES.iter().chain(PROPRIOS.iter()) {
        if nomes.contains(&n) {
            return Some((p.to_string(), Confianca::Alta));
        }
    }
    if let Some((_, p)) = DUVIDOSOS.iter().find(|(d, _)| *d == n) {
        return Some((p.to_string(), Confianca::Baixa));
    }
    FIELDS.iter().find(|(k, _)| normalizar(k.trim_matches(['{', '}'])) == n).map(|(k, _)| (k.to_string(), Confianca::Alta))
}

/// Troca as marcas `{{nome}}` por campos. Devolve o modelo de texto e se todos os nomes são conhecidos.
fn das_marcas(texto: &str) -> Option<(String, bool)> {
    let mut saida = String::new();
    let mut resto = texto;
    let mut achou = false;
    let mut todos = true;
    while let Some(i) = resto.find("{{") {
        let Some(j) = resto[i + 2..].find("}}") else { break };
        let nome = &resto[i + 2..i + 2 + j];
        saida.push_str(&resto[..i]);
        match propriedade_do_nome(nome) {
            // a marca é explícita: `{{folha}}` é só o número da folha
            Some((p, c)) => {
                todos &= c == Confianca::Alta;
                let direto = format!("{{{}}}", chave_de_campo(nome));
                saida.push_str(if FIELDS.iter().any(|(k, _)| *k == direto) { &direto } else { &p });
            }
            None => {
                todos = false;
                saida.push_str(&format!("{{{}}}", chave_de_campo(nome)));
            }
        }
        achou = true;
        resto = &resto[i + 2 + j + 2..];
    }
    saida.push_str(resto);
    achou.then_some((saida, todos))
}

fn campo_de_amostra(arte: &Arte, amostra: TextoArte, obst: &[Caixa], propriedade: String, confianca: Confianca, origem: Origem) -> CampoArte {
    let (alo, ahi) = amostra.caixa();
    let p = [(alo[0] + ahi[0]) / 2., amostra.pos[1] + amostra.altura / 2.];
    let (mut lo, mut hi) = arte.area_livre(p, obst);
    // mantém o alinhamento de onde o texto estava
    match amostra.alinhar {
        Alinhamento::Esquerda => lo[0] = f64::max(lo[0], amostra.pos[0] - FOLGA),
        Alinhamento::Direita => hi[0] = f64::min(hi[0], amostra.pos[0] + FOLGA),
        Alinhamento::Centro => {
            let meio = (amostra.pos[0] - lo[0]).min(hi[0] - amostra.pos[0]);
            if meio > amostra.altura {
                lo[0] = amostra.pos[0] - meio;
                hi[0] = amostra.pos[0] + meio;
            }
        }
    }
    let ligado = confianca == Confianca::Alta && !propriedade.is_empty();
    CampoArte { caixa: (lo, hi), propriedade, ligado, confianca, origem, altura: amostra.altura.max(ALTURA_MINIMA), alinhar: amostra.alinhar, negrito: false, amostra: Some(amostra) }
}

/// Um atributo lido do arquivo, já nas coordenadas da arte.
struct Atrib {
    etiqueta: String,
    texto: TextoArte,
}

/// Procura os campos: atributos, marcas e rótulos, nesta ordem.
fn reconhecer(arte: &mut Arte, atributos: Vec<Atrib>) {
    let todos: Vec<Caixa> = arte.textos.iter().filter(|t| !t.texto.contains("{{")).map(TextoArte::caixa).chain(atributos.iter().map(|a| a.texto.caixa())).collect();
    let sem = |c: Caixa| -> Vec<Caixa> { todos.iter().copied().filter(|x| *x != c).collect() };
    let mut campos = vec![];
    for a in atributos {
        let obst = sem(a.texto.caixa());
        let (p, c) = propriedade_do_nome(&a.etiqueta).unwrap_or_else(|| (format!("{{{}}}", chave_de_campo(&a.etiqueta)), Confianca::Baixa));
        campos.push(campo_de_amostra(arte, a.texto, &obst, p, c, Origem::Atributo(a.etiqueta)));
    }
    let mut fixos = vec![];
    for t in std::mem::take(&mut arte.textos) {
        match das_marcas(&t.texto) {
            Some((p, conhecidos)) => {
                let obst = sem(t.caixa());
                campos.push(campo_de_amostra(arte, t, &obst, p, if conhecidos { Confianca::Alta } else { Confianca::Baixa }, Origem::Marca));
            }
            None => fixos.push(t),
        }
    }
    arte.textos = fixos;
    // rótulos
    let rotulo_de = |t: &TextoArte| (t.angulo.abs() < 1. && !t.texto.contains('\n')).then(|| propriedade_do_nome(&t.texto)).flatten();
    let mut usados: Vec<usize> = vec![];
    let mut novos = vec![];
    for (i, t) in arte.textos.iter().enumerate() {
        // "Material: AÇO" numa linha só
        if let Some((antes, depois)) = t.texto.split_once(':') {
            if let Some((p, _)) = propriedade_do_nome(antes).filter(|_| !depois.trim().is_empty() && t.angulo.abs() < 1.) {
                let vazio = depois.trim().chars().all(|c| c == '_' || c == '.');
                let obst = sem(t.caixa());
                let c = campo_de_amostra(arte, t.clone(), &obst, format!("{}: {p}", antes.trim()), if vazio { Confianca::Media } else { Confianca::Baixa }, Origem::Rotulo(antes.trim().to_string()));
                novos.push(c);
                usados.push(i);
                continue;
            }
        }
        let Some((p, confianca)) = rotulo_de(t) else { continue };
        let (lo, hi) = t.caixa();
        let celula = arte.celula(t.centro());
        let obst: Vec<Caixa> = sem(t.caixa()).into_iter().chain([(lo, hi)]).collect();
        let abaixo = [lo[0] + t.altura * 0.5, lo[1] - 1. - t.altura * 0.4];
        let direita = [hi[0] + 2., (lo[1] + hi[1]) / 2.];
        let vaga = |q: V2, min_w: f64| -> Option<Caixa> {
            if arte.celula(q) != celula {
                return None;
            }
            let (a, b) = arte.area_livre(q, &obst);
            (b[1] - a[1] >= ALTURA_MINIMA + FOLGA && b[0] - a[0] >= min_w).then_some((a, b))
        };
        // já há um valor escrito ali? (texto que não é outro rótulo, na mesma caixa, abaixo ou à direita)
        let valor = arte.textos.iter().enumerate().find(|(j, v)| {
            let q = v.centro();
            *j != i && rotulo_de(v).is_none() && !v.texto.contains(':') && arte.celula(q) == celula && (q[1] < lo[1] && (v.pos[0] - t.pos[0]).abs() < 30. || q[0] > hi[0] && (q[1] - t.centro()[1]).abs() < t.altura)
        });
        let (caixa, amostra, confianca) = if let Some((j, v)) = valor {
            usados.push(j);
            let c = campo_de_amostra(arte, v.clone(), &sem(v.caixa()), p.clone(), Confianca::Baixa, Origem::Manual);
            (c.caixa, c.amostra, Confianca::Baixa)
        } else {
            let area = vaga(abaixo, 6.).map(|(a, b)| ([a[0].max(lo[0] - FOLGA), a[1]], b)).or_else(|| vaga(direita, 8.));
            let Some(area) = area else { continue };
            (area, None, if confianca == Confianca::Alta { Confianca::Media } else { Confianca::Baixa })
        };
        let altura = amostra.as_ref().map_or_else(|| (t.altura * 1.3).max(2.5).min(3.5_f64.max(t.altura)).min(caixa.1[1] - caixa.0[1] - FOLGA), |a| a.altura).max(ALTURA_MINIMA);
        let alinhar = amostra.as_ref().map_or(Alinhamento::Esquerda, |a| a.alinhar);
        novos.push(CampoArte { caixa, propriedade: p, ligado: false, confianca, origem: Origem::Rotulo(t.texto.trim().trim_end_matches(':').to_string()), altura, alinhar, negrito: false, amostra });
    }
    // o rótulo que aponta para o mesmo lugar de um atributo ou marca não vira campo de novo
    let cruza = |a: Caixa, b: Caixa| a.0[0] < b.1[0] - 0.5 && b.0[0] < a.1[0] - 0.5 && a.0[1] < b.1[1] - 0.5 && b.0[1] < a.1[1] - 0.5;
    for n in novos {
        if campos.iter().any(|c: &CampoArte| cruza(c.caixa, n.caixa)) {
            continue;
        }
        campos.push(n);
    }
    let mut k = 0;
    arte.textos.retain(|t| {
        let i = k;
        k += 1;
        // só sai o texto que virou amostra de um campo que ficou
        !usados.contains(&i) || !campos.iter().any(|c| c.amostra.as_ref() == Some(t))
    });
    // com "total de folhas" à parte, "folha" é só o número
    if campos.iter().any(|c| c.propriedade == "{folhas}") {
        for c in campos.iter_mut().filter(|c| c.propriedade == "{folha}/{folhas}") {
            c.propriedade = "{folha}".into();
        }
    }
    campos.sort_by(|a, b| b.caixa.1[1].total_cmp(&a.caixa.1[1]).then(a.caixa.0[0].total_cmp(&b.caixa.0[0])));
    arte.campos = campos;
}

// ---------- importação ----------

/// Como tratar o desenho do arquivo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Modo {
    #[default]
    Auto,
    Folha,
    Carimbo,
}

impl Modo {
    pub const TODOS: [Modo; 3] = [Modo::Auto, Modo::Folha, Modo::Carimbo];
    pub fn label(self) -> &'static str {
        match self {
            Modo::Auto => "Automático",
            Modo::Folha => "Folha inteira",
            Modo::Carimbo => "Só o carimbo",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Opcoes {
    /// milímetros por unidade do arquivo; `None` = a declarada, conferida contra os formatos
    pub escala: Option<f64>,
    pub modo: Modo,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Importado {
    pub modelo: ModeloFolha,
    /// milímetros por unidade usados
    pub escala: f64,
    /// frases traduzíveis com um detalhe
    pub avisos: Vec<(&'static str, String)>,
}

fn amostrar(c: P2, r: f64, ini: f64, fim: f64) -> Vec<P2> {
    let v = (fim - ini).rem_euclid(360.);
    let v = if v < 1e-9 { 360. } else { v };
    let n = ((v / 6.).ceil() as usize).max(2);
    (0..=n).map(|i| (ini + v * i as f64 / n as f64).to_radians()).map(|t| [c[0] + r * t.cos(), c[1] + r * t.sin()]).collect()
}

fn de_boor(grau: usize, ctrl: &[P2], nos: &[f64], u: f64) -> P2 {
    let k = (grau..ctrl.len()).rev().find(|&k| nos[k] <= u).unwrap_or(grau);
    let mut d: Vec<P2> = (0..=grau).map(|j| ctrl[j + k - grau]).collect();
    for r in 1..=grau {
        for j in (r..=grau).rev() {
            let i = j + k - grau;
            let den = nos[i + grau + 1 - r] - nos[i];
            let a = if den.abs() < 1e-12 { 0. } else { (u - nos[i]) / den };
            d[j] = [(1. - a) * d[j - 1][0] + a * d[j][0], (1. - a) * d[j - 1][1] + a * d[j][1]];
        }
    }
    d[grau]
}

/// A entidade como linhas quebradas (textos e hachuras saem por outro caminho).
fn polilinhas(e: &Entidade) -> Vec<Vec<P2>> {
    match e {
        Entidade::Linha(a, b) => vec![vec![*a, *b]],
        Entidade::Arco { centro, raio, ini, fim } => vec![amostrar(*centro, *raio, *ini, *fim)],
        Entidade::Circulo { centro, raio } => vec![amostrar(*centro, *raio, 0., 360.)],
        Entidade::Polilinha { vertices, fechada } => {
            let n = vertices.len();
            let mut pts: Vec<P2> = vec![];
            for i in 0..n {
                let a = vertices[i];
                pts.push(a.p);
                if i + 1 == n && !fechada {
                    break;
                }
                let b = vertices[(i + 1) % n];
                if let Some((c, r, esquerda)) = fenkra_dxf::arco_do_bojo(a.p, b.p, a.bojo) {
                    let ang = |p: P2| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees();
                    let mut miolo = if esquerda { amostrar(c, r, ang(a.p), ang(b.p)) } else { amostrar(c, r, ang(b.p), ang(a.p)) };
                    if !esquerda {
                        miolo.reverse();
                    }
                    if miolo.len() > 2 {
                        pts.extend(&miolo[1..miolo.len() - 1]);
                    }
                }
            }
            if *fechada && n > 1 {
                pts.push(vertices[0].p);
            }
            vec![pts]
        }
        Entidade::Elipse { centro, maior, razao, t0, t1 } => {
            let v = (t1 - t0).rem_euclid(std::f64::consts::TAU);
            let v = if v < 1e-9 { std::f64::consts::TAU } else { v };
            let menor = [-maior[1] * razao, maior[0] * razao];
            vec![(0..=60).map(|i| t0 + v * i as f64 / 60.).map(|t| [centro[0] + maior[0] * t.cos() + menor[0] * t.sin(), centro[1] + maior[1] * t.cos() + menor[1] * t.sin()]).collect()]
        }
        Entidade::Spline { grau, controle, nos, ajuste, fechada, .. } => {
            let g = *grau as usize;
            let mut pts = if !ajuste.is_empty() || nos.len() != controle.len() + g + 1 || controle.len() <= g {
                if ajuste.is_empty() { controle.clone() } else { ajuste.clone() }
            } else {
                let (a, b) = (nos[g], nos[controle.len()]);
                (0..=80).map(|i| de_boor(g, controle, nos, a + (b - a) * i as f64 / 80.)).collect()
            };
            if *fechada && ajuste.len() > 2 {
                pts.push(ajuste[0]);
            }
            vec![pts]
        }
        Entidade::Ponto(_) | Entidade::Texto { .. } | Entidade::Hachura { .. } => vec![],
    }
}

/// Formatos na ordem de preferência: série A primeiro, depois os outros.
fn formatos() -> impl Iterator<Item = (Format, bool, V2)> {
    Format::ALL.into_iter().flat_map(|f| {
        let s = f.size();
        [(f, false, s), (f, true, [s[1], s[0]])]
    })
}

/// Formato de um desenho de `w` × `h` mm: o papel inteiro, ou o papel menos as margens de costume.
/// Devolve o formato, se é em pé e o canto do desenho dentro do papel.
pub fn formato_de(w: f64, h: f64) -> Option<(Format, bool, V2)> {
    let perto = |a: f64, b: f64| (a - b).abs() <= 2.;
    if let Some((f, r, _)) = formatos().find(|(_, _, s)| perto(w, s[0]) && perto(h, s[1])) {
        return Some((f, r, [0., 0.]));
    }
    // moldura interna: (sobra na largura, sobra na altura, margem esquerda)
    for (dw, dh, esq) in [(30., 20., 20.), (20., 20., 10.), (35., 20., 25.), (25., 10., 20.), (10., 10., 5.)] {
        if let Some((f, r, _)) = formatos().find(|(_, _, s)| (w - (s[0] - dw)).abs() <= 1. && (h - (s[1] - dh)).abs() <= 1.) {
            return Some((f, r, [esq, dh / 2.]));
        }
    }
    None
}

/// Lê o DXF (o DWG chega aqui já convertido) e monta o modelo de folha com os campos sugeridos.
pub fn importar(bytes: &[u8], nome: &str, o: &Opcoes) -> Result<Importado, String> {
    let fim = bytes.iter().rposition(|b| !b.is_ascii_whitespace()).map_or(0, |i| i + 1);
    if !fenkra_dxf::e_binario(bytes) && !bytes[..fim].ends_with(b"EOF") {
        return Err("o arquivo está incompleto ou estragado: não termina em EOF".into());
    }
    let d = fenkra_dxf::ler_folha(bytes)?;
    // limites em unidades do arquivo, só com linhas e preenchimentos (o texto é estimado)
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    let mut ponto = |p: P2| {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    };
    for it in &d.itens {
        match &it.entidade {
            Entidade::Texto { pos, .. } => ponto(*pos),
            Entidade::Hachura { lacos } => lacos.iter().flatten().for_each(|p| ponto(*p)),
            e => polilinhas(e).iter().flatten().for_each(|p| ponto(*p)),
        }
    }
    d.atributos.iter().for_each(|a| ponto(a.pos));
    if lo[0] > hi[0] {
        return Err("o arquivo não tem linhas nem textos para o carimbo".into());
    }
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(w.is_finite() && h.is_finite()) || w.max(h) > 1e9 || w.max(h) <= 0. {
        return Err("o arquivo tem coordenadas impossíveis (estragado?)".into());
    }
    let mut avisos = vec![];
    let declarada = d.unidade.em_mm();
    let escala = match o.escala {
        Some(e) if e > 0. && e.is_finite() => e,
        _ => {
            let base = declarada.unwrap_or(1.);
            // desenhado em escala: papel × 10, 50 ou 100 no modelo
            let achada = [base, 1., 25.4, 10., 1000., base / 10., base / 50., base / 100.].into_iter().find(|e| formato_de(w * e, h * e).is_some());
            let e = achada.unwrap_or(base);
            if (e - base).abs() > 1e-9 {
                avisos.push(("Escala deduzida do tamanho de folha (mm por unidade)", format!("{e}")));
            } else if declarada.is_none() {
                avisos.push(("O arquivo não declara a unidade; li como milímetros", String::new()));
            }
            e
        }
    };
    let (w, h) = (w * escala, h * escala);
    if w.max(h) > 5000. || w.max(h) < 20. {
        avisos.push(("Tamanho fora do comum: confira a escala da importação", format!("{w:.0} × {h:.0} mm")));
    }
    // ---------- formato e origem
    let achado = formato_de(w, h);
    let inteira = match o.modo {
        Modo::Folha => true,
        Modo::Carimbo => false,
        Modo::Auto => achado.is_some() || w > 300. || h > 200.,
    };
    let (formato, retrato, canto, tam) = if !inteira {
        // carimbo solto: a menor folha em que ele cabe com folga
        let (f, r, _) = [Format::A4, Format::A3, Format::A2, Format::A1, Format::A0].into_iter().flat_map(|f| [(f, f == Format::A4, if f == Format::A4 { [210., 297.] } else { f.size() })]).find(|(_, _, s)| w <= s[0] - 30. && h <= s[1] - 20.).unwrap_or((Format::A0, false, Format::A0.size()));
        (f, r, [0., 0.], [w, h])
    } else if let Some((f, r, canto)) = achado {
        let s = f.size();
        (f, r, canto, if r { [s[1], s[0]] } else { s })
    } else {
        avisos.push(("Nenhum formato de papel bate com o desenho; centrei na menor folha que o contém", format!("{w:.0} × {h:.0} mm")));
        let cabe = formatos().filter(|(_, _, s)| w <= s[0] + 2. && h <= s[1] + 2.).min_by(|a, b| (a.2[0] * a.2[1]).total_cmp(&(b.2[0] * b.2[1])));
        let (f, r, s) = cabe.unwrap_or_else(|| {
            let f = Format::personalizado(w, h);
            (f, h > w, if h > w { [f.size()[1], f.size()[0]] } else { f.size() })
        });
        (f, r, [(s[0] - w) / 2., (s[1] - h) / 2.], s)
    };
    let p = |q: P2| -> V2 { [(q[0] - lo[0]) * escala + canto[0], (q[1] - lo[1]) * escala + canto[1]] };
    // ---------- conteúdo
    let mut arte = Arte { largura: tam[0], altura: tam[1], inteira, ..Default::default() };
    for c in &d.camadas {
        let mut k = Camada::nova(&c.nome);
        k.estilo.cor = cor_do_indice(c.cor);
        k.estilo.espessura = c.espessura.map(|e| e as f64 / 100.);
        let t = TipoTraco::do_nome_dxf(&c.tipo_linha);
        k.estilo.tipo = (t != TipoTraco::Continua).then_some(t);
        arte.camadas.push(k);
    }
    for it in &d.itens {
        if !arte.camadas.iter().any(|c| c.nome == it.camada) {
            arte.camadas.push(Camada::nova(&it.camada));
        }
        let cor = it.cor.and_then(cor_do_indice);
        match &it.entidade {
            Entidade::Texto { pos, altura, angulo, anexo, texto } => {
                if texto.trim().is_empty() {
                    continue;
                }
                let alinhar = match anexo {
                    Anexo::Esquerda => Alinhamento::Esquerda,
                    Anexo::Centro => Alinhamento::Centro,
                    Anexo::Direita => Alinhamento::Direita,
                };
                let cor = cor.or_else(|| arte.camada(&it.camada).and_then(|c| c.estilo.cor));
                arte.textos.push(TextoArte { pos: p(*pos), altura: (altura * escala).max(0.5), angulo: *angulo, alinhar, texto: texto.clone(), camada: it.camada.clone(), cor });
            }
            Entidade::Hachura { lacos } => arte.cheios.extend(lacos.iter().map(|l| (it.camada.clone(), l.iter().map(|q| p(*q)).collect::<Vec<V2>>()))),
            e => {
                let estilo = Aparencia { cor, espessura: it.espessura.map(|e| e as f64 / 100.), tipo: None };
                for pl in polilinhas(e) {
                    if pl.len() >= 2 {
                        arte.tracos.push(Traco { pts: pl.iter().map(|q| p(*q)).collect(), camada: it.camada.clone(), estilo });
                    }
                }
            }
        }
    }
    arte.camadas.retain(|c| arte.tracos.iter().any(|t| t.camada == c.nome) || arte.textos.iter().any(|t| t.camada == c.nome) || arte.cheios.iter().any(|t| t.0 == c.nome));
    let atributos = d
        .atributos
        .iter()
        .map(|a| {
            let alinhar = match a.anexo {
                Anexo::Esquerda => Alinhamento::Esquerda,
                Anexo::Centro => Alinhamento::Centro,
                Anexo::Direita => Alinhamento::Direita,
            };
            let cor = arte.camada(&a.camada).and_then(|c| c.estilo.cor);
            Atrib { etiqueta: a.etiqueta.clone(), texto: TextoArte { pos: p(a.pos), altura: (a.altura * escala).max(0.5), angulo: a.angulo, alinhar, texto: a.valor.clone(), camada: a.camada.clone(), cor } }
        })
        .collect();
    reconhecer(&mut arte, atributos);
    // ---------- margens e lugar do carimbo
    let margens = if inteira { margens_de(&arte) } else { Margens::default() };
    arte.carimbo = if inteira { carimbo_de(&arte, margens) } else { ([0., 0.], [arte.largura, arte.altura]) };
    if !d.ignorados.is_empty() {
        avisos.push(("Não entrou (tipo e quantidade)", d.ignorados.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join(", ")));
    }
    let bloco = BlocoTitulo::vazio(arte.carimbo.1[0] - arte.carimbo.0[0], arte.carimbo.1[1] - arte.carimbo.0[1]);
    let modelo = ModeloFolha { uid: fenkra_core::formato::novo_uid(), nome: nome.into(), formato, retrato, zonas: false, margens, bloco, arte: Some(arte) };
    Ok(Importado { modelo, escala, avisos })
}

/// Margens da moldura: o menor retângulo fechado por linhas compridas perto das bordas.
fn margens_de(a: &Arte) -> Margens {
    // por eixo e lado: a linha comprida (metade da folha) mais para dentro até 45 mm da borda
    let lado = [a.largura, a.altura];
    let compridas = |k: usize| {
        a.tracos.iter().flat_map(|t| t.pts.windows(2)).filter(move |s| (s[0][k] - s[1][k]).abs() <= 0.05 && (s[0][1 - k] - s[1][1 - k]).abs() >= lado[1 - k] * 0.5)
    };
    // a moldura acaba onde começam as linhas compridas do outro sentido: sem isto, as divisórias de
    // um carimbo de largura inteira passariam por margem
    let mut limite = [0f64; 4];
    for k in 0..2 {
        for s in compridas(1 - k) {
            let (antes, depois) = (s[0][k].min(s[1][k]), lado[k] - s[0][k].max(s[1][k]));
            if antes <= 45. {
                limite[2 * k] = limite[2 * k].max(antes);
            }
            if depois <= 45. {
                limite[2 * k + 1] = limite[2 * k + 1].max(depois);
            }
        }
    }
    let ate = |i: usize| if limite[i] > 0. { limite[i] + 0.5 } else { 45. };
    let mut m = [0f64; 4];
    for k in 0..2 {
        for s in compridas(k) {
            let (antes, depois) = (s[0][k], lado[k] - s[0][k]);
            if antes <= ate(2 * k).min(45.) {
                m[2 * k] = m[2 * k].max(antes);
            }
            if depois <= ate(2 * k + 1).min(45.) {
                m[2 * k + 1] = m[2 * k + 1].max(depois);
            }
        }
    }
    let d = Margens::default();
    let ou = |v: f64, p: f64| if v > 0. { v } else { p };
    Margens { esquerda: ou(m[0], d.esquerda), direita: ou(m[1], d.direita), baixo: ou(m[2], d.baixo), cima: ou(m[3], d.cima) }
}

/// Onde fica o carimbo numa folha inteira: o que há dentro da moldura (sem ela própria), no canto de
/// baixo à direita; sem nada lá, a caixa dos campos.
fn carimbo_de(a: &Arte, m: Margens) -> Caixa {
    let dentro = |p: V2| p[0] > m.esquerda + 0.5 && p[0] < a.largura - m.direita - 0.5 && p[1] > m.baixo + 0.5 && p[1] < a.altura - m.cima - 0.5;
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    let mut junta = |c: Caixa| {
        for k in 0..2 {
            lo[k] = lo[k].min(c.0[k]);
            hi[k] = hi[k].max(c.1[k]);
        }
    };
    let no_canto = |p: V2| p[0] > a.largura * 0.3 && p[1] < a.altura * 0.5;
    for t in &a.tracos {
        for s in t.pts.windows(2) {
            let meio = [(s[0][0] + s[1][0]) / 2., (s[0][1] + s[1][1]) / 2.];
            if dentro(meio) && no_canto(meio) {
                junta(([s[0][0].min(s[1][0]), s[0][1].min(s[1][1])], [s[0][0].max(s[1][0]), s[0][1].max(s[1][1])]));
            }
        }
    }
    for c in &a.campos {
        if no_canto(c.caixa.0) {
            junta(c.caixa);
        }
    }
    if lo[0] > hi[0] {
        // sem carimbo reconhecível: o canto de baixo à direita, sem área
        let p = [a.largura - m.direita, m.baixo];
        return (p, p);
    }
    (lo, hi)
}

#[cfg(test)]
#[path = "carimbo_testes.rs"]
mod testes;
