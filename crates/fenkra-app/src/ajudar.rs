// SPDX-License-Identifier: LGPL-2.1-or-later
//! "Ajudar a corrigir" (B677): quando quem falha é o programa, e não o uso, a pessoa pode montar um
//! relato, abrir a issue já preenchida no navegador ou levar um roteiro para o assistente de IA dela.
//!
//! Nada sai do computador sozinho: este módulo não abre conexão. O navegador só abre no clique, com o
//! texto à vista, e quem envia é a pessoa, na página. O relato passa por [`sanear`] antes de aparecer e
//! de novo antes de sair da janela: sem nome de usuário, caminho, nome de projeto, de item ou posição.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{self, RichText};

pub const REPOSITORIO: &str = "https://github.com/jvdnasci/fenkra";
/// Acima disso o navegador ou o servidor podem recusar o endereço.
const LIMITE_DO_ENDERECO: usize = 7000;

/// Que tipo de falha do programa a mensagem conta.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Motor,
    Conta,
    Queda,
    Solido,
    Interno,
}

impl Tipo {
    fn explicacao(self) -> &'static str {
        match self {
            Tipo::Motor => "O motor que calcula os sólidos não conseguiu terminar esta operação.",
            Tipo::Conta => "Uma conta do programa não chegou a um resultado.",
            Tipo::Queda => "O programa fechou sozinho.",
            Tipo::Solido => "A operação terminou, mas o sólido saiu com defeito.",
            Tipo::Interno => "Uma parte do programa parou por um erro interno.",
        }
    }
}

/// Falha do programa, ou `None` quando é erro de uso ("falta escolher uma face", valor fora da faixa).
/// Aceita a mensagem em português ou já traduzida. Na dúvida, não oferece.
pub fn classificar(mensagem: &str) -> Option<Tipo> {
    // nomes de exceção do motor geométrico: com maiúsculas como ele escreve
    const EXCECOES: &[&str] = &["Standard_", "StdFail", "BRep_", "BRepAlgoAPI", "BRepOffset", "BOPAlgo", "Geom_", "TopoDS_", "NCollection_", "command not done"];
    if EXCECOES.iter().any(|x| mensagem.contains(x)) {
        return Some(Tipo::Motor);
    }
    let m = mensagem.to_lowercase();
    let tem = |lista: &[&str]| lista.iter().any(|x| m.contains(x));
    if tem(&["erro geométrico do kernel", "o kernel não conseguiu seguir"]) {
        Some(Tipo::Motor)
    } else if tem(&["erro interno", "internal error", "falha interna"]) {
        Some(Tipo::Interno)
    } else if tem(&["divergiu", "diverged", "não convergiu", "did not converge", "ficou instável", "became unstable", "parou sem respo", "stopped without an answer"]) {
        Some(Tipo::Conta)
    } else if tem(&["sólido inválido depois deste comando", "invalid solid after this command"]) {
        Some(Tipo::Solido)
    } else {
        None
    }
}

/// Troca as ocorrências de `alvo` (sem diferenciar maiúsculas) por `marca`.
fn trocar(texto: &str, alvo: &str, marca: &str, palavra_inteira: bool) -> String {
    let baixa = |c: char| c.to_lowercase().next().unwrap_or(c);
    let t: Vec<char> = texto.chars().collect();
    let a: Vec<char> = alvo.chars().map(baixa).collect();
    if a.is_empty() {
        return texto.to_string();
    }
    let mut saida = String::new();
    let mut i = 0;
    while i < t.len() {
        let fim = i + a.len();
        let igual = fim <= t.len() && t[i..fim].iter().zip(&a).all(|(x, y)| baixa(*x) == *y);
        let solta = !palavra_inteira || ((i == 0 || !t[i - 1].is_alphanumeric()) && (fim >= t.len() || !t[fim].is_alphanumeric()));
        if igual && solta {
            saida.push_str(marca);
            i = fim;
        } else {
            saida.push(t[i]);
            i += 1;
        }
    }
    saida
}

/// Caminhos absolutos, de rede e de pasta pessoal. Pasta tem espaço no nome, então leva o resto do
/// trecho até aspas, `:` ou fim da linha: tirar texto a mais é melhor que deixar o nome de um projeto.
fn tirar_caminhos(texto: &str) -> String {
    let t: Vec<char> = texto.chars().collect();
    let comeca = |i: usize, p: &str| p.chars().enumerate().all(|(k, c)| t.get(i + k) == Some(&c));
    let mut saida = String::new();
    let mut i = 0;
    while i < t.len() {
        let letra_de_disco = t[i].is_ascii_alphabetic() && t.get(i + 1) == Some(&':') && matches!(t.get(i + 2), Some('\\' | '/')) && (i == 0 || !t[i - 1].is_alphanumeric());
        let prefixo = if letra_de_disco {
            3
        } else {
            ["\\\\", "/home/", "/Users/", "/mnt/", "~/", "<usuario>"].iter().find(|p| comeca(i, p)).map_or(0, |p| p.chars().count())
        };
        if prefixo == 0 {
            saida.push(t[i]);
            i += 1;
            continue;
        }
        let mut j = i + prefixo;
        while j < t.len() {
            let c = t[j];
            // apóstrofo dentro de um nome de pasta não encerra o caminho
            let fecha_aspas = c == '\'' && !t.get(j + 1).is_some_and(|x| x.is_alphanumeric());
            if fecha_aspas || matches!(c, '"' | '|' | '<' | '>' | '*' | '?' | ':' | '\n' | '\r') {
                break;
            }
            j += 1;
        }
        saida.push_str("<caminho>");
        i = j;
    }
    saida
}

/// Nome de arquivo solto, caminho relativo e e-mail. Os arquivos `.rs` do próprio programa ficam,
/// porque dizem onde a falha aconteceu.
fn tirar_arquivos(texto: &str) -> String {
    const EXTENSOES: &[&str] = &["fkp", "fka", "fkd", "fkv", "fkx", "fkm", "fenkra", "step", "stp", "iges", "igs", "brep", "stl", "3mf", "3dm", "obj", "ply", "dxf", "dwg", "pdf", "svg", "csv", "json", "jsonl", "txt", "png", "jpg", "jpeg", "html", "zip", "ifc"];
    let arquivo = |s: &str| {
        let s = s.trim_end_matches(|c: char| !c.is_alphanumeric());
        s.rsplit_once('.').is_some_and(|(nome, e)| !nome.is_empty() && EXTENSOES.iter().any(|x| e.eq_ignore_ascii_case(x)))
    };
    // entre aspas o nome pode ter espaços: sai inteiro
    let mut t = texto.to_string();
    for aspas in ['"', '\''] {
        let partes: Vec<&str> = t.split(aspas).collect();
        if partes.len() > 2 {
            let n = partes.len();
            t = partes.iter().enumerate().map(|(i, p)| if i % 2 == 1 && i + 1 < n && !p.contains('\n') && arquivo(p) { "<arquivo>" } else { *p }).collect::<Vec<_>>().join(&aspas.to_string());
        }
    }
    let palavra = |p: &str| -> String {
        let limpa = p.trim_end_matches(['\r', ' ', '\t', '\n']);
        let resto = &p[limpa.len()..];
        let email = limpa.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'));
        let relativo = (limpa.contains('\\') || limpa.matches('/').count() >= 2) && !limpa.contains(".rs") && !limpa.starts_with("http");
        let marca = if email {
            "<email>"
        } else if relativo {
            "<caminho>"
        } else if arquivo(limpa) {
            "<arquivo>"
        } else {
            return p.to_string();
        };
        format!("{marca}{resto}")
    };
    t.split_inclusive([' ', '\t', '\n']).map(palavra).collect()
}

/// Posições e listas de números entre parênteses ou colchetes são geometria do modelo.
fn tirar_posicoes(texto: &str) -> String {
    let mut saida = String::new();
    let mut resto = texto;
    while let Some(i) = resto.find(['(', '[']) {
        let fecha = if resto[i..].starts_with('(') { ')' } else { ']' };
        let dentro = &resto[i + 1..];
        let fim = dentro.find(fecha).filter(|f| {
            let d = &dentro[..*f];
            d.contains([',', ';']) && d.chars().any(|c| c.is_ascii_digit()) && d.chars().all(|c| c.is_ascii_digit() || " .,;-+e".contains(c))
        });
        saida.push_str(&resto[..i]);
        match fim {
            Some(f) => {
                saida.push_str("(<posição>)");
                resto = &dentro[f + 1..];
            }
            None => {
                saida.push_str(&resto[i..i + 1]);
                resto = dentro;
            }
        }
    }
    saida.push_str(resto);
    saida
}

/// Limpeza pura (sem olhar o ambiente): `conta` é o nome do usuário do sistema e `nomes`, o que a
/// pessoa nomeou no documento e no projeto.
pub fn limpar(texto: &str, conta: &str, nomes: &[String]) -> String {
    let mut t = tirar_posicoes(&tirar_arquivos(&tirar_caminhos(texto)));
    let mut nomes: Vec<&str> = nomes.iter().map(|n| n.trim()).filter(|n| n.chars().count() >= 3).collect();
    nomes.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for n in nomes {
        t = trocar(&t, n, "<item>", true);
    }
    if conta.chars().count() >= 3 {
        t = trocar(&t, conta, "<conta>", false);
    }
    t
}

fn conta_do_sistema() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
}

pub fn sanear(texto: &str, nomes: &[String]) -> String {
    // os caminhos saem antes: o marcador `<conta>` no meio de um caminho deixaria o resto para trás
    crate::relatorio::sanear(&limpar(texto, &conta_do_sistema(), nomes))
}

/// O relato que a pessoa revisa. `comando` é o tipo do comando, nunca o nome que ela deu ao item.
pub fn relato(tipo: Tipo, comando: &str, mensagem: &str, nomes: &[String]) -> String {
    format!(
        "## {}\n{}\n\n## {}\n{comando}\n\n## {}\n{}\n\n## {}\nFenkra {}, {} {}\n\n## {}\n1. \n2. \n3. \n\n## {}\n\n",
        tr("O que aconteceu"),
        tr(tipo.explicacao()),
        tr("Comando que falhou"),
        tr("Mensagem"),
        sanear(mensagem, nomes),
        tr("Versão e sistema"),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        tr("Passos para reproduzir"),
        tr("O que eu esperava"),
    )
}

fn codificar(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Endereço da issue nova já preenchida; relato longo demais vai cortado, com o aviso para colar.
pub fn endereco_da_issue(titulo: &str, corpo: &str) -> String {
    let base = format!("{REPOSITORIO}/issues/new?template=falha.md&title={}&body=", codificar(titulo));
    let inteiro = codificar(corpo);
    if base.len() + inteiro.len() <= LIMITE_DO_ENDERECO {
        return base + &inteiro;
    }
    let aviso = codificar(&format!("\n\n{}", tr("(relato cortado: cole o resto com o botão Copiar o relato)")));
    let sobra = LIMITE_DO_ENDERECO.saturating_sub(base.len() + aviso.len());
    let mut cortado = String::new();
    for c in corpo.chars() {
        let x = codificar(c.encode_utf8(&mut [0; 4]));
        if cortado.len() + x.len() > sobra {
            break;
        }
        cortado.push_str(&x);
    }
    base + &cortado + &aviso
}

/// Texto para colar no assistente de IA da pessoa.
pub fn roteiro_para_ia(relato: &str) -> String {
    format!("{}\n\n---\n\n{relato}", tr(ROTEIRO).replace("{repo}", REPOSITORIO))
}

pub(crate) const ROTEIRO: &str = "Quero corrigir uma falha do Fenkra (CAD 3D paramétrico em Rust, licença LGPL-2.1-or-later). Siga os passos e me pergunte o que faltar.\n\
1. Rode git clone {repo}.git, entre na pasta e use a branch develop.\n\
2. Leia AGENTS.md (em português: AGENTS.pt-BR.md) e CONTRIBUTING.md.\n\
3. Ache onde mora o comando: git grep -n \"NOME_DO_COMANDO\" crates. O recálculo fica em crates/fenkra-solidos, a tela em crates/fenkra-app e o motor geométrico em crates/fenkra-kernel. Numa queda, comece pelo arquivo e pela linha do relato.\n\
4. Reproduza sem a interface, com uma peça mínima feita do zero: cargo run -p fenkra-cli -- recalcular peca.fkx (a ajuda sai com cargo run -p fenkra-cli -- ajuda).\n\
5. Escreva um teste que falha, corrija a causa e rode cargo test -p CRATE FILTRO.\n\
6. Abra o pull request para develop: conte a causa, diga que usou IA e inclua a frase de aceite do CLA.md. Não copie código GPL nem cite marcas proprietárias. Não envie arquivos meus.";

/// Pedido do botão até a janela, e o estado dela. Ficam na memória do egui: o `App` não ganha campo.
#[derive(Clone)]
struct Pedido {
    tipo: Tipo,
    comando: String,
    mensagem: String,
}

#[derive(Clone)]
struct Janela {
    tipo: Tipo,
    comando: String,
    texto: String,
    copiado: bool,
}

fn id_pedido() -> egui::Id {
    egui::Id::new("ajudar_pedido")
}
fn id_janela() -> egui::Id {
    egui::Id::new("ajudar_janela")
}
fn id_oculto() -> egui::Id {
    egui::Id::new("ajudar_oculto")
}

/// O atalho discreto. Só aparece quando a mensagem é falha do programa e a opção está ligada.
pub fn botao(ui: &mut egui::Ui, comando: &str, mensagem: &str) {
    let Some(tipo) = classificar(mensagem) else { return };
    botao_do_tipo(ui, tipo, comando, mensagem);
}

/// Para quem já sabe o tipo da falha (queda recuperada).
pub fn botao_do_tipo(ui: &mut egui::Ui, tipo: Tipo, comando: &str, mensagem: &str) {
    if ui.ctx().data(|d| d.get_temp::<bool>(id_oculto())).unwrap_or(false) {
        return;
    }
    let dica = tr("Monta um relato sem dados seus, para abrir uma issue ou corrigir com ajuda de IA. Nada é enviado sozinho.");
    if ui.link(RichText::new(tr("Ajudar a corrigir")).small()).on_hover_text(dica).clicked() {
        let p = Pedido { tipo, comando: comando.to_string(), mensagem: mensagem.to_string() };
        ui.ctx().data_mut(|d| d.insert_temp(id_pedido(), p));
    }
}

impl App {
    /// O que a pessoa nomeou e não pode sair no relato.
    fn nomes_a_esconder(&self) -> Vec<String> {
        let d = &self.open.doc;
        let mut n = vec![d.name.clone()];
        n.extend(d.features.iter().map(|x| x.name.clone()));
        n.extend(d.references.iter().map(|x| x.name.clone()));
        n.extend(d.params.iter().map(|x| x.name.clone()));
        n.extend(d.collectors.iter().map(|x| x.name.clone()));
        n.extend(d.folders.iter().map(|x| x.name.clone()));
        if let Some(f) = &self.open.file {
            n.extend(f.file_stem().map(|s| s.to_string_lossy().to_string()));
            n.extend(f.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()));
        }
        n
    }

    /// A janela "Ajudar a corrigir".
    pub(crate) fn ajudar_ui(&mut self, ctx: &egui::Context) {
        let oculto = !self.settings.ajudar_corrigir;
        ctx.data_mut(|d| d.insert_temp(id_oculto(), oculto));
        // captura sem mouse: `FENKRA_DEMO_AJUDAR=<mensagem>` abre a janela com essa falha
        static DEMO: std::sync::Once = std::sync::Once::new();
        DEMO.call_once(|| {
            if let Ok(m) = std::env::var("FENKRA_DEMO_AJUDAR") {
                let p = Pedido { tipo: classificar(&m).unwrap_or(Tipo::Queda), comando: tr("Filete").to_string(), mensagem: m };
                ctx.data_mut(|d| d.insert_temp(id_pedido(), p));
            }
        });
        if let Some(p) = ctx.data(|d| d.get_temp::<Pedido>(id_pedido())) {
            ctx.data_mut(|d| d.remove::<Pedido>(id_pedido()));
            let texto = relato(p.tipo, &p.comando, &p.mensagem, &self.nomes_a_esconder());
            ctx.data_mut(|d| d.insert_temp(id_janela(), Janela { tipo: p.tipo, comando: p.comando, texto, copiado: false }));
        }
        let Some(mut j) = ctx.data(|d| d.get_temp::<Janela>(id_janela())) else { return };
        let mut aberta = true;
        let mut nao_mostrar = oculto;
        egui::Window::new(tr("Ajudar a corrigir")).open(&mut aberta).collapsible(false).resizable(true).default_width(560.).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
            ui.label(RichText::new(tr(j.tipo.explicacao())).strong());
            ui.label(tr("Quer contribuir com o código para resolver essa falha? Quem não programa também ajuda, contando o que fazia."));
            ui.label(RichText::new(tr("Revise o relato antes de usar. Ele é montado sem nome de usuário, caminho, projeto ou geometria, e nada é enviado sozinho.")).small().weak());
            ui.add_space(4.);
            egui::ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut j.texto).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
            });
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if crate::barra_comando::botao_principal(ui, tr("Abrir a issue no navegador").to_string(), 0.).on_hover_text(tr("Abre a página de issue nova já preenchida. Você revisa e envia lá.")).clicked() {
                    let titulo = format!("[{}] {}", tr("falha"), j.comando);
                    ui.ctx().open_url(egui::OpenUrl::new_tab(endereco_da_issue(&titulo, &sanear(&j.texto, &[]))));
                }
                if ui.button(tr("Copiar o relato")).on_hover_text(tr("copia o texto para você colar onde quiser, por sua conta")).clicked() {
                    ui.ctx().copy_text(sanear(&j.texto, &[]));
                    j.copiado = true;
                }
                if ui.button(tr("Copiar o roteiro para IA")).on_hover_text(tr("Copia o passo a passo, com o relato, para você colar no seu assistente de IA.")).clicked() {
                    ui.ctx().copy_text(roteiro_para_ia(&sanear(&j.texto, &[])));
                    j.copiado = true;
                }
            });
            if j.copiado {
                ui.label(RichText::new(tr("Copiado.")).small().weak());
            }
            ui.add_space(4.);
            ui.checkbox(&mut nao_mostrar, tr("Não mostrar mais")).on_hover_text(tr("Para voltar, ligue em Configurações, na aparência, em Dicas."));
        });
        if nao_mostrar != oculto {
            self.settings.ajudar_corrigir = !nao_mostrar;
            self.settings.save();
        }
        ctx.data_mut(|d| {
            if aberta {
                d.insert_temp(id_janela(), j);
            } else {
                d.remove::<Janela>(id_janela());
            }
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn relato_nao_leva_caminho_usuario_projeto_nem_posicao() {
        let nomes = vec!["Suporte ACME".to_string(), "Ponte Norte".to_string()];
        let sujo = "falha em C:\\Users\\maria.silva\\Clientes ACME\\Ponte Norte.fkp: erro geométrico do kernel\n\
            /home/maria.silva/obra/base.step e \\\\servidor\\obra secreta\\a.fka\n\
            arquivo 'Peça do cliente.step', projetos\\cliente\\eixo.dxf, maria@exemplo.com\n\
            item Suporte ACME passava perto de (12.50, 3.00, -4.00), usuário MARIA.SILVA";
        let t = limpar(sujo, "maria.silva", &nomes);
        for proibido in ["maria", "MARIA", "ACME", "Ponte Norte", "Clientes", "obra", "cliente\\", "Peça do", "eixo.dxf", "exemplo.com", "12.50"] {
            assert!(!t.contains(proibido), "{proibido} em {t}");
        }
        assert!(t.contains("erro geométrico do kernel"), "{t}");
        assert!(t.contains("<caminho>") && t.contains("<posição>") && t.contains("<item>"), "{t}");
    }

    #[test]
    fn relato_completo_tira_o_caminho_e_leva_a_versao() {
        let r = relato(Tipo::Motor, "Filete", "não leu D:/trabalho/cliente x/peca.fkp", &[]);
        assert!(!r.contains("trabalho") && !r.contains("cliente x"), "{r}");
        assert!(r.contains(env!("CARGO_PKG_VERSION")) && r.contains("Filete"));
    }

    #[test]
    fn local_do_codigo_fica_no_relato_de_queda() {
        let t = limpar("Local: crates\\fenkra-app\\src\\x.rs:10", "ana", &[]);
        assert!(t.contains("x.rs:10"), "{t}");
    }

    #[test]
    fn so_falha_do_programa_oferece_ajuda() {
        for uso in ["escolha pelo menos uma face na viewport", "o 'raio' precisa ser positivo", "referência perdida: filete", "'Perfil' é aberta: precisa de contorno fechado", "a face escolhida não existe mais"] {
            assert_eq!(classificar(uso), None, "{uso}");
        }
        assert_eq!(classificar("filete: erro geométrico do kernel"), Some(Tipo::Motor));
        assert_eq!(classificar("casca: BRep_API: command not done"), Some(Tipo::Motor));
        assert_eq!(classificar("a conta divergiu em 0.200 s; use um passo menor"), Some(Tipo::Conta));
        assert_eq!(classificar("a conta parou por um erro interno"), Some(Tipo::Interno));
        assert_eq!(classificar(fenkra_solidos::validade::AVISO), Some(Tipo::Solido));
    }

    #[test]
    fn endereco_vem_codificado_e_com_tamanho_limitado() {
        let u = endereco_da_issue("[falha] Filete", "a b&c\nção");
        assert!(u.starts_with(REPOSITORIO) && u.ends_with("body=a%20b%26c%0A%C3%A7%C3%A3o"), "{u}");
        assert!(endereco_da_issue("t", &"ç".repeat(20_000)).len() <= LIMITE_DO_ENDERECO);
    }
}
