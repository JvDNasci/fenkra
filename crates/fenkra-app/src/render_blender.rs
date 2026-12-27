// SPDX-License-Identifier: LGPL-2.1-or-later
//! B183: render no Cycles pelo Blender que a pessoa tiver instalado, como programa à parte (ADR 0137).
//! Acha o Blender, roda o script gerado por `render_glb`, lê o andamento e encerra, se pedirem, só o
//! processo que abriu aqui.

use crate::i18n::tr;
use eframe::egui::{self, RichText};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NOME: &str = if cfg!(windows) { "blender.exe" } else { "blender" };

/// Números da versão no nome da pasta: "Blender 4.4" vira [4, 4].
fn versao(nome: &str) -> Vec<u32> {
    nome.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect()
}

/// O Blender mais novo entre as pastas `Blender X.Y` de `raiz`.
fn mais_novo(raiz: &Path) -> Option<PathBuf> {
    let mut v: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(raiz).ok()?.flatten().map(|e| (versao(&e.file_name().to_string_lossy()), e.path().join(NOME))).filter(|x| x.1.is_file()).collect();
    v.sort();
    v.pop().map(|x| x.1)
}

/// O Blender deste computador: o escolhido pela pessoa, o instalado nos lugares de costume ou o do PATH.
pub fn achar(escolhido: &str) -> Option<PathBuf> {
    let e = PathBuf::from(escolhido.trim());
    if e.is_absolute() && e.is_file() {
        return Some(e);
    }
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
    for raiz in ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|n| var(n)) {
        let achado = mais_novo(&raiz.join("Blender Foundation")).or_else(|| Some(raiz.join("Steam/steamapps/common/Blender").join(NOME)).filter(|p| p.is_file()));
        if achado.is_some() {
            return achado;
        }
    }
    let mac = PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender");
    if cfg!(target_os = "macos") && mac.is_file() {
        return Some(mac);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|p| p.is_absolute()).map(|p| p.join(NOME)).find(|p| p.is_file())
}

/// Onde o trabalho está, pelo que o Blender escreveu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Andado {
    pub quadro: u32,
    pub total: u32,
    /// fração do quadro atual
    pub fracao: f32,
    /// placa ou processador que está calculando
    pub aparelho: String,
    pub erro: Option<String>,
}

impl Andado {
    /// Fração do trabalho todo.
    pub fn progresso(&self) -> f32 {
        ((self.quadro as f32 + self.fracao) / self.total.max(1) as f32).clamp(0., 1.)
    }

    /// Lê uma linha da saída: as do nosso script começam com `FENKRA`; o Cycles conta as amostras em
    /// `Sample 12/96`.
    pub fn ler(&mut self, linha: &str) {
        if let Some(r) = linha.trim().strip_prefix("FENKRA ") {
            let (tipo, resto) = r.split_once(' ').unwrap_or((r, ""));
            match tipo {
                "quadro" => {
                    let mut n = resto.split_whitespace().filter_map(|x| x.parse::<u32>().ok());
                    if let (Some(q), Some(t)) = (n.next(), n.next()) {
                        (self.quadro, self.total, self.fracao) = (q, t, 0.);
                    }
                }
                "aparelho" => self.aparelho = resto.to_string(),
                "erro" => self.erro = Some(resto.to_string()),
                _ => {}
            }
        } else if let Some(i) = linha.rfind("Sample ") {
            let mut n = linha[i + 7..].split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse::<f32>().ok());
            if let (Some(a), Some(t)) = (n.next(), n.next()) {
                if t > 0. && self.quadro < self.total {
                    self.fracao = (a / t).clamp(0., 1.);
                }
            }
        }
    }
}

#[derive(Default)]
struct Comum {
    cancelar: AtomicBool,
    andado: Mutex<Andado>,
    fim: Mutex<Option<Result<(), String>>>,
}

/// Um Blender aberto por nós, acompanhado em outro fio.
pub struct Execucao {
    comum: Arc<Comum>,
    inicio: Instant,
    pub pasta: PathBuf,
}

impl Execucao {
    /// Abre o Blender com o script da pasta. `depois` roda quando ele termina bem.
    pub fn iniciar(blender: &Path, pasta: &Path, depois: impl FnOnce() -> Result<(), String> + Send + 'static) -> Execucao {
        let mut c = Command::new(blender);
        c.args(["--background", "--factory-startup", "--python-exit-code", "3", "--python"]).arg(pasta.join(crate::render_glb::ARQUIVO_SCRIPT)).current_dir(pasta);
        Execucao::com(c, pasta, depois)
    }

    fn com(comando: Command, pasta: &Path, depois: impl FnOnce() -> Result<(), String> + Send + 'static) -> Execucao {
        let comum = Arc::new(Comum::default());
        let (c, p) = (comum.clone(), pasta.to_path_buf());
        std::thread::spawn(move || {
            let r = rodar(comando, &p, &c).and_then(|()| depois());
            *c.fim.lock().unwrap() = Some(r);
        });
        Execucao { comum, inicio: Instant::now(), pasta: pasta.to_path_buf() }
    }

    pub fn andado(&self) -> Andado {
        self.comum.andado.lock().unwrap().clone()
    }
    pub fn fim(&self) -> Option<Result<(), String>> {
        self.comum.fim.lock().unwrap().clone()
    }
    pub fn cancelar(&self) {
        self.comum.cancelar.store(true, Ordering::Relaxed);
    }
    fn decorrido(&self) -> f32 {
        self.inicio.elapsed().as_secs_f32()
    }
}

impl Drop for Execucao {
    fn drop(&mut self) {
        self.cancelar();
    }
}

/// Encerra o filho pelo identificador que o sistema nos deu ao abri-lo; nenhum outro Blender é tocado.
fn encerrar(filho: &mut Child) {
    let _ = filho.kill();
    let _ = filho.wait();
}

fn rodar(mut comando: Command, pasta: &Path, c: &Comum) -> Result<(), String> {
    let registro = std::fs::File::create(pasta.join("blender.log")).map_err(|e| e.to_string())?;
    // a entrada fica aberta enquanto o Fenkra viver: se ele fechar, o script percebe e encerra o Blender
    comando.env("FENKRA_VIGIA", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(registro);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        comando.creation_flags(0x0800_0000); // sem janela de console
    }
    let mut filho = comando.spawn().map_err(|e| format!("{}: {e}", tr("Não foi possível abrir o Blender")))?;
    let vigia = filho.stdin.take();
    let Some(saida) = filho.stdout.take() else {
        encerrar(&mut filho);
        return Err(tr("Não foi possível abrir o Blender").into());
    };
    let ultimas = std::thread::scope(|escopo| {
        let leitor = escopo.spawn(move || {
            let (mut leitor, mut linha, mut ultimas) = (BufReader::new(saida), vec![], VecDeque::new());
            while leitor.read_until(b'\n', &mut linha).is_ok_and(|n| n > 0) {
                let texto = String::from_utf8_lossy(&linha).trim().to_string();
                linha.clear();
                if texto.is_empty() {
                    continue;
                }
                c.andado.lock().unwrap().ler(&texto);
                ultimas.push_back(texto);
                if ultimas.len() > 6 {
                    ultimas.pop_front();
                }
            }
            ultimas
        });
        let estado = loop {
            if c.cancelar.load(Ordering::Relaxed) {
                encerrar(&mut filho);
                break Err("cancelado".to_string());
            }
            match filho.try_wait() {
                Ok(Some(s)) => break Ok(s),
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => {
                    encerrar(&mut filho);
                    break Err(e.to_string());
                }
            }
        };
        let ultimas = leitor.join().unwrap_or_default();
        estado.map(|s| (s, ultimas))
    });
    drop(vigia);
    let (estado, ultimas) = ultimas?;
    if estado.success() {
        return Ok(());
    }
    let motivo = c.andado.lock().unwrap().erro.clone().unwrap_or_else(|| ultimas.into_iter().collect::<Vec<_>>().join(" | "));
    Err(format!("{} {motivo}", tr("O Blender parou com erro. Veja blender.log na pasta.")))
}

// ---------------------------------------------------------------- painel

/// O que a pessoa pediu na seção do Blender.
#[derive(Debug, PartialEq)]
pub enum Pedido {
    Nada,
    /// só o GLB, num arquivo
    Glb,
    /// GLB, panorama e script numa pasta
    Arquivos,
    Renderizar,
    Escolher(PathBuf),
}

fn duracao(s: f32) -> String {
    if s < 90. { format!("{s:.0} s") } else { format!("{:.0} min", s / 60.) }
}

pub fn secao(ui: &mut egui::Ui, blender: Option<&Path>, exec: Option<&Execucao>, so_processador: &mut bool) -> Pedido {
    let mut pedido = Pedido::Nada;
    ui.label(RichText::new(tr("Leva a cena para o Blender e calcula no Cycles, que usa a placa de vídeo. O Blender é um programa livre à parte.")).small().weak());
    match blender {
        Some(p) => {
            ui.label(RichText::new(format!("{} {}", tr("Blender encontrado em"), p.display())).small().weak());
        }
        None => {
            ui.label(tr("Blender não encontrado neste computador. Grave os arquivos e rode o script onde ele estiver, ou aponte o programa."));
        }
    }
    let rodando = exec.is_some_and(|e| e.fim().is_none());
    ui.horizontal_wrapped(|ui| {
        let r = ui.add_enabled(blender.is_some() && !rodando, egui::Button::new(RichText::new(tr("Renderizar no Cycles…")).strong()));
        if r.on_hover_text(tr("Escolha a pasta. Usa a luz, a câmera, a qualidade e o filme deste painel.")).on_disabled_hover_text(tr("Precisa do Blender instalado e de nenhum outro cálculo do Cycles em andamento.")).clicked() {
            pedido = Pedido::Renderizar;
        }
        if ui.add_enabled(!rodando, egui::Button::new(tr("Gravar os arquivos…"))).on_hover_text(tr("Grava a cena em GLB, o panorama da luz e o script do Blender numa pasta, sem renderizar.")).clicked() {
            pedido = Pedido::Arquivos;
        }
        if ui.button(tr("Só o GLB…")).on_hover_text(tr("Um arquivo com corpos, materiais, luzes e câmera, para qualquer programa que leia glTF.")).clicked() {
            pedido = Pedido::Glb;
        }
        if ui.button(tr("Apontar o Blender…")).on_hover_text(tr("Escolha o programa quando ele não está na pasta de costume.")).clicked() {
            if let Some(p) = crate::dialogo_dono::novo().pick_file() {
                pedido = Pedido::Escolher(p);
            }
        }
    });
    ui.checkbox(so_processador, tr("Só o processador")).on_hover_text(tr("Não usa a placa de vídeo. Mais lento, mas serve para cena maior que a memória da placa."));
    if let Some(e) = exec {
        let a = e.andado();
        match e.fim() {
            None => {
                let quadro = if a.total > 1 { format!(" · {}/{}", (a.quadro + 1).min(a.total), a.total) } else { String::new() };
                let texto = if a.total == 0 { tr("Abrindo o Blender…").to_string() } else { format!("{:.0}%{quadro} · {}", a.progresso() * 100., duracao(e.decorrido())) };
                ui.add(egui::ProgressBar::new(a.progresso()).text(texto));
                if !a.aparelho.is_empty() {
                    ui.label(RichText::new(format!("{} {}", tr("Calculando em"), a.aparelho)).small().weak());
                }
                if ui.button(tr("Cancelar")).on_hover_text(tr("Encerra só o Blender que o Fenkra abriu. Os quadros prontos ficam na pasta.")).clicked() {
                    e.cancelar();
                }
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            Some(Ok(())) => {
                ui.colored_label(crate::theme::st_ok(), format!("{} {}", tr("Render do Cycles gravado em"), e.pasta.display()));
            }
            Some(Err(m)) => {
                ui.colored_label(crate::theme::st_warn(), format!("{}: {}", tr("Render do Cycles parado"), crate::i18n::tr_msg(&m).to_string()));
            }
        }
    }
    pedido
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Terceiro de quatro quadros, com 24 de 96 amostras: (2 + 0,25) / 4 = 56,25%.
    #[test]
    fn le_o_andamento_da_saida() {
        let mut a = Andado::default();
        a.ler("FENKRA aparelho OPTIX: placa de teste");
        a.ler("Fra:1 Mem:82.92M (Peak 82.93M) | Time:00:00.01 | Scene, ViewLayer | Sample 5/96");
        assert_eq!(a.progresso(), 0.);
        a.ler("FENKRA quadro 2 4\r");
        a.ler("Fra:1 Mem:82.92M (Peak 82.93M) | Time:00:00.01 | Remaining:00:00.50 | Scene, ViewLayer | Sample 24/96");
        assert_eq!((a.progresso(), a.aparelho.as_str()), (0.5625, "OPTIX: placa de teste"));
        a.ler("Sample sem número");
        a.ler("FENKRA quadro 4 4");
        a.ler("Sample 96/96");
        assert_eq!(a.progresso(), 1.);
        a.ler("FENKRA erro objetos ausentes no GLB: [1]");
        assert_eq!(a.erro.as_deref(), Some("objetos ausentes no GLB: [1]"));
    }

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("fenkra_blender_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Versão 4.10 é mais nova que 4.4, e pasta sem o programa não conta.
    #[test]
    fn escolhe_o_blender_mais_novo() {
        let p = pasta("versoes");
        for v in ["Blender 4.4", "Blender 4.10", "Blender 3.6"] {
            std::fs::create_dir_all(p.join(v)).unwrap();
            std::fs::write(p.join(v).join(NOME), b"").unwrap();
        }
        std::fs::create_dir_all(p.join("Blender 9.0")).unwrap();
        assert_eq!(mais_novo(&p), Some(p.join("Blender 4.10").join(NOME)));
        assert_eq!(achar(&p.join("Blender 3.6").join(NOME).to_string_lossy()), Some(p.join("Blender 3.6").join(NOME)));
        assert_eq!(mais_novo(&p.join("nada")), None);
        let _ = std::fs::remove_dir_all(&p);
    }

    /// Programa que demora 30 s: cancelar o encerra na hora, e o que viria depois não roda.
    #[test]
    fn cancelar_encerra_o_processo_que_abrimos() {
        let p = pasta("cancelar");
        let mut c = if cfg!(windows) { Command::new("ping") } else { Command::new("sleep") };
        if cfg!(windows) {
            c.args(["-n", "30", "127.0.0.1"]);
        } else {
            c.arg("30");
        }
        let depois = Arc::new(AtomicBool::new(false));
        let d = depois.clone();
        let e = Execucao::com(c, &p, move || {
            d.store(true, Ordering::Relaxed);
            Ok(())
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(e.fim().is_none());
        e.cancelar();
        let t = Instant::now();
        while e.fim().is_none() && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(e.fim(), Some(Err("cancelado".into())));
        assert!(!depois.load(Ordering::Relaxed));
        drop(e);
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn programa_ausente_vira_mensagem() {
        let p = pasta("ausente");
        let e = Execucao::iniciar(&p.join("nao-existe"), &p, || Ok(()));
        let t = Instant::now();
        while e.fim().is_none() && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(e.fim().unwrap().unwrap_err().contains("Blender"));
        let _ = std::fs::remove_dir_all(&p);
    }

    /// Sem Blender o painel avisa e continua oferecendo os arquivos.
    #[test]
    fn painel_sem_blender_desenha() {
        let ctx = egui::Context::default();
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(secao(ui, None, None, &mut false), Pedido::Nada);
        });
        saida.textures_delta.clear();
    }
}
