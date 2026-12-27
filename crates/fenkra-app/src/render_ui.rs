// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel Render (B157, B586), na ordem em que se trabalha: luz, câmera, material, qualidade e, por
//! fim, imagem ou filme. Vale para a peça e para a montagem. Os cálculos correm fora do fio da
//! interface (`fenkra-render`); aqui ficam o painel, a prévia, a moldura e as luzes na vista.

use crate::app::App;
use crate::i18n::tr;
use crate::render_blender::{self, Execucao};
use crate::render_cena::{self, Modelo};
use crate::render_linha;
use crate::ui_ext::slider;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};
use fenkra_core::cena::AlvoAparencia;
use fenkra_core::render_cfg::*;
use fenkra_core::{Appearance, Finish, Id};
use fenkra_render::filme::{self, Andamento, Formato, Quadro};
use fenkra_render::imagem::{fios, Imagem};
use fenkra_render::saida::{self, Sequencia};
use fenkra_render::trabalho::{medir_ritmo, Pedido, Trabalho};
use fenkra_render::tracador::{Ajustes, Preparada};
use fenkra_render::{Affine3A, Cena, Vec3};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const LARGURA_PREVIA: f32 = 520.;

/// Prévia do filme: quadros pequenos que vão chegando e tocam em laço.
struct PreviaFilme {
    quadros: Arc<Mutex<Vec<Imagem>>>,
    parar: Arc<AtomicBool>,
    total: usize,
    por_segundo: f64,
}

impl Drop for PreviaFilme {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Estado {
    aberto: bool,
    filme: bool,
    trabalho: Option<Trabalho>,
    pronta: Option<Imagem>,
    versao: u32,
    textura: Option<egui::TextureHandle>,
    previa_filme: Option<PreviaFilme>,
    gravacao: Option<(Arc<Andamento>, u32, PathBuf, std::time::Instant)>,
    mensagem: Option<String>,
    escolhendo_foco: bool,
    corpo: Option<Id>,
    luz: usize,
    ritmo: Option<(u64, Arc<Mutex<Option<f64>>>)>,
    miniaturas: Option<Arc<Mutex<Vec<Imagem>>>>,
    tex_miniaturas: Vec<egui::TextureHandle>,
    demo_lido: bool,
    /// B586: escolha no editor da linha do tempo
    linha: render_linha::Edicao,
    /// B183: Blender aberto por nós, e se a imagem dele já foi lida
    cycles: Option<(Execucao, bool)>,
    /// a janela ao lado mostra uma imagem que veio de fora
    externa: bool,
    so_processador: bool,
    /// onde está o Blender; procurado uma vez, ao abrir a seção
    blender: Option<Option<PathBuf>>,
    modelo: Option<(u64, Modelo)>,
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

pub fn abrir() {
    ST.with(|s| s.borrow_mut().aberto = true);
}

pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

fn textura(ctx: &egui::Context, nome: &str, i: &Imagem) -> egui::TextureHandle {
    let c = egui::ColorImage::from_rgba_unmultiplied([i.l as usize, i.a as usize], &i.rgba);
    ctx.load_texture(nome, c, egui::TextureOptions::LINEAR)
}

/// Proporção da vista 3D.
fn proporcao_da_vista(app: &App) -> f32 {
    (app.area_util.width() / app.area_util.height().max(1.)).clamp(0.3, 4.)
}

/// Modelo do que está aberto; refeito só quando o recálculo ou os materiais mudam.
fn modelo(app: &App, cfg: &ConfigRender, st: &mut Estado) -> Modelo {
    let doc = match app.asm.as_ref().filter(|_| app.in_asm()) {
        Some(s) => format!("{}{:?}{}", s.instancias.len(), s.instancias.iter().map(|i| i.posicao.origin).collect::<Vec<_>>(), s.view.as_ref().map_or(0, |v| v.bodies.len())),
        None => format!("{}{:?}", app.result.as_ref().map_or(0., |r| r.elapsed_ms), (&app.open.doc.appearance, &app.open.doc.collectors, app.open.doc.cena.as_ref().map(|c| &c.aparencias), &app.open.doc.name)),
    };
    let chave = format!("{doc}{:?}", cfg.materiais).bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    match &st.modelo {
        Some((k, m)) if *k == chave && !m.objetos.is_empty() => m.clone(),
        _ => {
            let m = render_cena::modelo(app, cfg);
            st.modelo = Some((chave, m.clone()));
            m
        }
    }
}

/// Cena com a câmera da vista de agora.
fn cena_de_agora(app: &App, cfg: &ConfigRender, m: &Modelo) -> Option<Cena> {
    let vista = app.viewport.as_ref()?.camera;
    let c = render_cena::camera(cfg, render_cena::pose(&vista), vista.ortho, proporcao_da_vista(app));
    Some(render_cena::cena(&app.open.doc, m, cfg, c, vista.yaw))
}

// ---------------------------------------------------------------- filme

/// Corpos da montagem ou da peça com o centro da caixa de cada um.
fn centros(m: &Modelo) -> Vec<(u64, Vec3)> {
    let mut chaves: Vec<u64> = m.objetos.iter().map(|o| o.chave).collect();
    chaves.dedup();
    chaves.sort_unstable();
    chaves.dedup();
    chaves
        .into_iter()
        .map(|k| {
            let so = Modelo { objetos: m.objetos.iter().filter(|o| o.chave == k).cloned().collect(), ..Default::default() };
            let (lo, hi) = render_cena::caixa(&so);
            (k, (lo + hi) / 2.)
        })
        .collect()
}

/// Deslocamento de cada corpo na explosão completa.
fn explosao(app: &App, m: &Modelo, fator: f32) -> Vec<(u64, Vec3)> {
    let c = centros(m);
    if let Some(s) = app.asm.as_ref().filter(|_| app.in_asm()) {
        let mapa = c.iter().map(|(k, p)| (fenkra_core::Id(*k), p.to_array().map(|v| v as f64))).collect();
        // a explosão por passos da montagem vence a automática
        let o = match s.asm.explosoes.first() {
            Some(e) => e.offsets(&mapa).into_iter().map(|(i, v)| (i, v.map(|x| x * fator as f64))).collect(),
            None => fenkra_montagem::display::auto_explode(&s.asm, &mapa, fator as f64),
        };
        return o.into_iter().map(|(i, v)| (i.0, Vec3::from(v.map(|x| x as f32)))).collect();
    }
    let meio = c.iter().fold(Vec3::ZERO, |s, x| s + x.1) / c.len().max(1) as f32;
    c.into_iter().map(|(k, p)| (k, (p - meio) * fator)).collect()
}

/// Câmeras guardadas na Cena da peça ou nos estados da montagem.
fn cameras_salvas(app: &App) -> Vec<filme::Pose> {
    match app.asm.as_ref().filter(|_| app.in_asm()) {
        Some(s) => s.asm.display_states.iter().filter_map(|e| e.camera.as_ref()).map(|c| filme::Pose { alvo: Vec3::from(c.target.map(|v| v as f32)), giro: c.yaw as f32, inclinacao: c.pitch as f32, distancia: c.dist as f32 }).collect(),
        None => app.open.doc.views.iter().map(|v| render_cena::pose(&crate::cena_ui::camera_de(v))).collect(),
    }
}

/// Os quadros do filme pedido, a partir da vista de agora.
fn quadros(app: &App, cfg: &ConfigRender, m: &Modelo) -> Result<Vec<Quadro>, String> {
    let vista = app.viewport.as_ref().ok_or("sem vista 3D")?.camera;
    let f = &cfg.filme;
    let n = filme::quadros(f.duracao, f.quadros_por_segundo);
    let base = render_cena::pose(&vista);
    let va = proporcao_da_vista(app);
    let camera = |p: filme::Pose| render_cena::camera(cfg, p, vista.ortho, va);
    let parada = camera(base);
    Ok(match f.tipo {
        TipoFilme::Giro => {
            let ciclo = f.graus.abs() >= 359.;
            (0..n).map(|i| Quadro { camera: camera(filme::giro(base, f.graus, filme::instante(i, n, ciclo, f.suave && !ciclo))), movimentos: vec![] }).collect()
        }
        TipoFilme::Voo => {
            let poses = cameras_salvas(app);
            if poses.len() < 2 {
                return Err(tr("Guarde pelo menos duas câmeras (Cena, Câmeras) para o voo.").into());
            }
            (0..n).map(|i| Quadro { camera: camera(filme::voo(&poses, filme::instante(i, n, false, f.suave)).unwrap_or(base)), movimentos: vec![] }).collect()
        }
        TipoFilme::Explodir => {
            let d = explosao(app, m, f.explosao);
            if d.iter().all(|x| x.1.length() < 0.01) {
                return Err(tr("Nada para explodir: é preciso ter dois ou mais corpos ou componentes separados.").into());
            }
            (0..n)
                .map(|i| {
                    let k = filme::explosao(filme::instante(i, n, true, false));
                    Quadro { camera: parada, movimentos: d.iter().map(|(c, v)| (*c, Affine3A::from_translation((*v * k).into()))).collect() }
                })
                .collect()
        }
        TipoFilme::Junta => {
            let s = app.asm.as_ref().filter(|_| app.in_asm()).ok_or_else(|| tr("O movimento de junta vale para montagem.").to_string())?;
            let j = s.asm.joints.iter().find(|j| Some(j.id) == f.junta).ok_or_else(|| tr("Escolha a junta que vai se mover.").to_string())?;
            let grau = if j.kind.drives().0 { fenkra_montagem::kin::Grau::Giro } else { fenkra_montagem::kin::Grau::Curso };
            let mut a = s.asm.clone();
            (0..n)
                .map(|i| {
                    let v = f.de + (f.ate - f.de) * filme::instante(i, n, false, f.suave);
                    fenkra_montagem::kin::levar_a(&mut a, j.id, grau, v as f64);
                    let movimentos = a
                        .nodes
                        .iter()
                        .filter_map(|no| {
                            let antes = s.asm.nodes.iter().find(|x| x.id == no.id)?;
                            (antes.placement != no.placement).then(|| (no.id.0, render_cena::posicao(&no.placement) * render_cena::posicao(&antes.placement).inverse()))
                        })
                        .collect();
                    Quadro { camera: parada, movimentos }
                })
                .collect()
        }
        TipoFilme::Linha => {
            let afastamento = explosao(app, m, 1.);
            let partida = render_linha::Partida { base, afastamento: &afastamento, montagem: app.asm.as_ref().filter(|_| app.in_asm()).map(|s| &s.asm) };
            render_linha::instantes(f, &partida)?.into_iter().map(|(p, movimentos)| Quadro { camera: camera(p), movimentos }).collect()
        }
    })
}

fn formato(app: &App, cfg: &ConfigRender) -> Formato {
    let (largura, altura) = render_cena::tamanho(cfg, cfg.filme.lado, proporcao_da_vista(app));
    let (amostras, rebatidas) = if cfg.filme.tracada { cfg.qualidade.amostras() } else { (8, 2) };
    Formato { largura, altura, amostras, ajustes: Ajustes { rebatidas, rapido: !cfg.filme.tracada, ..Default::default() }, revelacao: render_cena::revelacao(cfg) }
}

/// Assinatura do filme: mudou algo que aparece, a gravação começa de novo.
fn assinatura(cfg: &ConfigRender, m: &Modelo, q: &[Quadro], f: Formato) -> String {
    let c = |i: usize| format!("{:?}{:?}", q[i].camera, q[i].movimentos);
    format!("{} {} {}x{} {} {:?} {:?} {:?} {:?} {:?} {}{}", m.assinatura, q.len(), f.largura, f.altura, f.amostras, cfg.luzes, cfg.estudio, cfg.chao, f.revelacao, cfg.filme, c(0), c(q.len() / 2))
}

/// GIF e, com o ffmpeg no computador, MP4 dos quadros prontos.
fn montar_filme(s: &Sequencia, por_segundo: u32) -> Result<(), String> {
    s.gif(&s.pasta.join("filme.gif"), por_segundo, 800)?;
    match saida::achar_ffmpeg() {
        Some(x) => s.mp4(&x, &s.pasta.join("filme.mp4"), por_segundo),
        None => Ok(()),
    }
}

fn gravar(app: &App, cfg: &ConfigRender, pasta: PathBuf, st: &mut Estado) -> Result<(), String> {
    let m = modelo(app, cfg, st);
    let q = quadros(app, cfg, &m)?;
    let f = formato(app, cfg);
    let base = cena_de_agora(app, cfg, &m).ok_or("sem vista 3D")?;
    let seq = Sequencia::abrir(&pasta, q.len() as u32, &assinatura(cfg, &m, &q, f))?;
    let (fps, n) = (cfg.filme.quadros_por_segundo, q.len() as u32);
    let a = filme::iniciar(base, q, f, seq, move |s| montar_filme(s, fps));
    st.gravacao = Some((a, n, pasta, std::time::Instant::now()));
    Ok(())
}

/// Prévia do filme inteiro ou, com `instante` em segundos, só do quadro mais perto dele.
fn previa_do_filme(app: &App, cfg: &ConfigRender, st: &mut Estado, instante: Option<f32>) -> Result<(), String> {
    let m = modelo(app, cfg, st);
    let mut q = quadros(app, cfg, &m)?;
    if let Some(s) = instante {
        let i = ((s / cfg.filme.duracao.max(1e-3) * q.len() as f32) as usize).min(q.len() - 1);
        q = vec![q[i].clone()];
    }
    let base = cena_de_agora(app, cfg, &m).ok_or("sem vista 3D")?;
    let (l, a) = render_cena::tamanho(cfg, 320, proporcao_da_vista(app));
    let rev = render_cena::revelacao(cfg);
    let p = PreviaFilme { quadros: Default::default(), parar: Default::default(), total: q.len(), por_segundo: cfg.filme.quadros_por_segundo as f64 };
    let (saida_q, parar) = (p.quadros.clone(), p.parar.clone());
    std::thread::spawn(move || {
        let aj = Ajustes { rapido: true, rebatidas: 2, ..Default::default() };
        for quadro in q {
            if parar.load(Ordering::Relaxed) {
                break;
            }
            let p = Preparada::nova(filme::cena_do_quadro(&base, &quadro));
            saida_q.lock().unwrap().push(fenkra_render::imagem::imagem(&p, &aj, &rev, l, a, 3, fios()));
        }
    });
    st.previa_filme = Some(p);
    st.externa = false;
    st.trabalho = None;
    st.pronta = None;
    Ok(())
}

// ---------------------------------------------------------------- Blender (B140, B183)

/// Pasta própria dentro da escolhida: nada que a pessoa tenha ali é trocado.
const PASTA_CYCLES: &str = "fenkra_cycles";

/// A cena, os quadros (nenhum para imagem) e os ajustes que vão para o script.
fn para_fora(app: &App, cfg: &ConfigRender, st: &mut Estado) -> Result<(Cena, Vec<Quadro>, crate::render_glb::Opcoes), String> {
    let m = modelo(app, cfg, st);
    if m.objetos.is_empty() {
        return Err(tr("Nenhum corpo visível para exportar.").into());
    }
    let cena = cena_de_agora(app, cfg, &m).ok_or("sem vista 3D")?;
    let q = if st.filme { quadros(app, cfg, &m)? } else { vec![] };
    let (largura, altura) = render_cena::tamanho(cfg, if st.filme { cfg.filme.lado } else { cfg.lado }, proporcao_da_vista(app));
    let (amostras, rebatidas) = cfg.qualidade.amostras();
    let tom = match cfg.tom {
        Tom::Filme => "Filme",
        Tom::Suave => "Suave",
        Tom::Linear => "Linear",
    };
    let o = crate::render_glb::Opcoes { largura, altura, amostras, rebatidas, reducao_ruido: cfg.reducao_ruido, exposicao: cfg.exposicao, branco: cfg.branco, tom, usar_placa: !st.so_processador };
    Ok((cena, q, o))
}

fn nome_do_corpo(app: &App) -> impl Fn(u64) -> String {
    let nomes: std::collections::HashMap<u64, String> = corpos(app).into_iter().map(|(i, n)| (i.0, n)).collect();
    move |k| nomes.get(&k).cloned().unwrap_or_else(|| format!("{} {k}", tr("Corpo")))
}

/// Grava os arquivos em `pasta/fenkra_cycles` e devolve essa pasta.
fn gravar_arquivos(app: &App, cfg: &ConfigRender, pasta: &std::path::Path, st: &mut Estado) -> Result<(PathBuf, Vec<Quadro>, crate::render_glb::Opcoes), String> {
    let (cena, q, o) = para_fora(app, cfg, st)?;
    let destino = pasta.join(PASTA_CYCLES);
    crate::render_glb::gravar(&destino, &cena, &q, &o, &nome_do_corpo(app))?;
    Ok((destino, q, o))
}

fn renderizar_no_cycles(app: &App, cfg: &ConfigRender, blender: &std::path::Path, pasta: &std::path::Path, st: &mut Estado) -> Result<(), String> {
    let (destino, q, o) = gravar_arquivos(app, cfg, pasta, st)?;
    let e = if q.is_empty() {
        // imagem de uma vez anterior não pode passar por resultado desta
        let imagem = destino.join(crate::render_glb::ARQUIVO_IMAGEM);
        if imagem.is_file() {
            std::fs::remove_file(&imagem).map_err(|e| e.to_string())?;
        }
        Execucao::iniciar(blender, &destino, move || if imagem.is_file() { Ok(()) } else { Err("O Blender terminou sem gravar a imagem.".into()) })
    } else {
        let m = modelo(app, cfg, st);
        let f = Formato { largura: o.largura, altura: o.altura, amostras: o.amostras, ajustes: Ajustes { rebatidas: o.rebatidas, ..Default::default() }, revelacao: render_cena::revelacao(cfg) };
        // mesma assinatura do filme próprio, com a marca do Cycles: mudou algo, os quadros recomeçam
        let seq = Sequencia::abrir(&destino, q.len() as u32, &format!("cycles {}", assinatura(cfg, &m, &q, f)))?;
        let fps = cfg.filme.quadros_por_segundo;
        Execucao::iniciar(blender, &destino, move || if seq.proximo() == seq.total { montar_filme(&seq, fps) } else { Err("O Blender terminou sem gravar todos os quadros.".into()) })
    };
    st.cycles = Some((e, !q.is_empty()));
    Ok(())
}

/// Imagem do Cycles pronta: vai para a mesma janela da imagem própria, de onde se salva.
fn receber_do_cycles(ctx: &egui::Context, st: &mut Estado) {
    let Some((e, lida)) = st.cycles.as_mut() else { return };
    if *lida || !matches!(e.fim(), Some(Ok(()))) {
        return;
    }
    *lida = true;
    match image::open(e.pasta.join(crate::render_glb::ARQUIVO_IMAGEM)) {
        Ok(i) => {
            let i = i.to_rgba8();
            let i = Imagem { l: i.width(), a: i.height(), rgba: i.into_raw() };
            st.textura = Some(textura(ctx, "render_previa", &reduzida(&i)));
            st.pronta = Some(i);
            st.trabalho = None;
            st.previa_filme = None;
            st.externa = true;
        }
        Err(x) => st.mensagem = Some(x.to_string()),
    }
}

/// Imagem que cabe numa textura: acima de 2048 pontos, pula pontos.
fn reduzida(i: &Imagem) -> Imagem {
    let k = i.l.max(i.a).div_ceil(2048).max(1);
    let (l, a) = (i.l.div_ceil(k), i.a.div_ceil(k));
    let mut rgba = Vec::with_capacity((l * a * 4) as usize);
    for y in 0..a {
        for x in 0..l {
            let o = ((y * k * i.l + x * k) * 4) as usize;
            rgba.extend_from_slice(&i.rgba[o..o + 4]);
        }
    }
    Imagem { l, a, rgba }
}

fn blender_secao(app: &mut App, ui: &mut egui::Ui, c: &ConfigRender, st: &mut Estado) {
    use render_blender::Pedido;
    let achado = st.blender.get_or_insert_with(|| render_blender::achar(&app.settings.blender)).clone();
    let pedido = render_blender::secao(ui, achado.as_deref(), st.cycles.as_ref().map(|x| &x.0), &mut st.so_processador);
    let r = match pedido {
        Pedido::Nada => return,
        Pedido::Escolher(p) => {
            app.settings.blender = p.display().to_string();
            st.blender = None;
            Ok(None)
        }
        Pedido::Glb => match crate::dialogo_dono::novo().add_filter("GLB", &["glb"]).set_file_name("cena.glb").save_file() {
            Some(p) => para_fora(app, c, st).and_then(|(cena, _, o)| crate::render_glb::glb(&cena, o.largura as f32 / o.altura.max(1) as f32, &nome_do_corpo(app))).and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())).map(|()| Some(p)),
            None => return,
        },
        Pedido::Arquivos => match crate::dialogo_dono::novo().pick_folder() {
            Some(p) => gravar_arquivos(app, c, &p, st).map(|x| Some(x.0)),
            None => return,
        },
        Pedido::Renderizar => match (achado, crate::dialogo_dono::novo().pick_folder()) {
            (Some(b), Some(p)) => renderizar_no_cycles(app, c, &b, &p, st).map(|()| None),
            _ => return,
        },
    };
    st.mensagem = None;
    match r {
        Ok(Some(p)) => app.toast(format!("{} {}", tr("Cena gravada em"), p.display()), false),
        Ok(None) => {}
        Err(e) => st.mensagem = Some(crate::i18n::tr_msg(&e).to_string()),
    }
}

// ---------------------------------------------------------------- painel

fn tempo(s: f32) -> String {
    if s < 90. {
        format!("{:.0} s", s.max(1.))
    } else if s < 5400. {
        format!("{:.0} min", s / 60.)
    } else {
        format!("{:.1} h", s / 3600.)
    }
}

fn secao(ui: &mut egui::Ui, nome: &str, aberta: bool, f: impl FnOnce(&mut egui::Ui)) {
    let forcar = std::env::var("FENKRA_DEMO_RENDER").ok().map(|v| nome.to_lowercase().contains(&v));
    egui::CollapsingHeader::new(RichText::new(tr(nome)).strong()).id_salt(nome).default_open(aberta).open(forcar).show(ui, f);
}

/// Cenas das miniaturas dos estúdios: uma esfera de metal e uma de tinta sobre o chão.
fn cenas_de_miniatura() -> Vec<Cena> {
    let esfera = |c: Vec3, r: f32| {
        let (m, n) = (40u32, 20u32);
        let (mut p, mut nr, mut t) = (vec![], vec![], vec![]);
        for j in 0..=n {
            let a = std::f32::consts::PI * j as f32 / n as f32;
            for i in 0..=m {
                let b = std::f32::consts::TAU * i as f32 / m as f32;
                let v = Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos());
                p.push(c + v * r);
                nr.push(v);
            }
        }
        for j in 0..n {
            for i in 0..m {
                let k = j * (m + 1) + i;
                t.push([k, k + m + 1, k + m + 2]);
                t.push([k, k + m + 2, k + 1]);
            }
        }
        fenkra_render::Malha::nova(p, nr, t)
    };
    let mat = |cor: [f32; 3], metal: f32, rugosidade: f32| fenkra_render::Material { cor: Vec3::from(cor), metal, rugosidade, ..Default::default() };
    let m = Modelo {
        objetos: vec![
            fenkra_render::Objeto { malha: esfera(Vec3::new(-9., 0., 10.), 10.), posicao: Affine3A::IDENTITY, material: 0, chave: 1 },
            fenkra_render::Objeto { malha: esfera(Vec3::new(10., -6., 6.), 6.), posicao: Affine3A::IDENTITY, material: 1, chave: 2 },
        ],
        materiais: vec![mat([0.75, 0.76, 0.78], 1., 0.18), mat([0.05, 0.22, 0.65], 0., 0.25)],
        assinatura: 0,
    };
    let doc = fenkra_core::Document::new("miniatura");
    Estudio::TODOS
        .iter()
        .map(|e| {
            let cfg = ConfigRender { estudio: *e, luzes: e.luzes(), focal: 80., ..Default::default() };
            let p = filme::Pose { alvo: Vec3::new(-1., 0., 8.), giro: -1.57, inclinacao: 0.25, distancia: 80. };
            let c = render_cena::camera(&cfg, p, false, 1.5);
            render_cena::cena(&doc, &m, &cfg, c, -1.57)
        })
        .collect()
}

fn luz_secao(ui: &mut egui::Ui, c: &mut ConfigRender, st: &mut Estado) {
    ui.label(RichText::new(tr("Escolha um estúdio e ajuste depois, se quiser. Na vista, arraste os círculos numerados para mover as luzes.")).small().weak());
    let minis = st
        .miniaturas
        .get_or_insert_with(|| {
            let saida = Arc::new(Mutex::new(vec![]));
            let s = saida.clone();
            let cenas = cenas_de_miniatura();
            std::thread::spawn(move || {
                for c in cenas {
                    let i = fenkra_render::imagem::imagem(&Preparada::nova(c), &Ajustes { rebatidas: 4, ..Default::default() }, &Default::default(), 144, 96, 24, fios());
                    s.lock().unwrap().push(i);
                }
            });
            saida
        })
        .clone();
    {
        let m = minis.lock().unwrap();
        for i in st.tex_miniaturas.len()..m.len() {
            st.tex_miniaturas.push(textura(ui.ctx(), &format!("estudio{i}"), &m[i]));
        }
        if m.len() < Estudio::TODOS.len() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    // em colunas: o nome de cada estúdio fica na mesma linha dos vizinhos
    let colunas = ((ui.available_width() / 108.) as usize).clamp(1, Estudio::TODOS.len());
    egui::Grid::new("render_estudios").num_columns(colunas).spacing(Vec2::new(6., 6.)).show(ui, |ui| {
        for (i, e) in Estudio::TODOS.iter().enumerate() {
            if i > 0 && i % colunas == 0 {
                ui.end_row();
            }
            ui.allocate_ui(Vec2::new(98., 86.), |ui| {
                ui.vertical_centered(|ui| {
                    let escolhido = c.estudio == *e;
                    let r = match st.tex_miniaturas.get(i) {
                        Some(t) => ui.add(egui::Button::image((t.id(), Vec2::new(90., 60.))).selected(escolhido)),
                        None => ui.add_sized([96., 64.], egui::Button::new("…").selected(escolhido)),
                    };
                    let r = r.on_hover_text(tr(e.serve()));
                    let n = ui.add(egui::Label::new(RichText::new(tr(e.nome())).small()).sense(egui::Sense::click()));
                    if r.clicked() || n.clicked() {
                        c.estudio = *e;
                        c.luzes = e.luzes();
                        c.chao = if matches!(e, Estudio::Contorno | Estudio::JoiaMetal) { Chao::Piso } else { Chao::Sombra };
                        st.luz = 0;
                    }
                });
            });
        }
    });
    ui.add(slider(&mut c.exposicao, -3.0..=3.0).text(tr("Exposição"))).on_hover_text(tr("Clareia ou escurece a foto toda, em pontos: +1 dobra a luz. Exemplo: 0,5."));
    egui::CollapsingHeader::new(tr("Avançado")).id_salt("render_luz_av").show(ui, |ui| {
        ui.add(slider(&mut c.branco, 3000.0..=10000.0).suffix(" K").text(tr("Balanço de branco"))).on_hover_text(tr("A cor de luz que deve sair branca. Menor esfria a foto; maior esquenta. Exemplo: 6500."));
        ui.horizontal(|ui| {
            ui.label(tr("Tom")).on_hover_text(tr("Como as partes muito claras são comprimidas. Filme é o mais natural."));
            for (t, n) in [(Tom::Filme, "Filme"), (Tom::Suave, "Suave"), (Tom::Linear, "Linear")] {
                ui.selectable_value(&mut c.tom, t, tr(n));
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Chão")).on_hover_text(tr("Só sombra: a peça assenta no fundo. Piso: chão liso que reflete."));
            for (v, n) in [(Chao::Nenhum, "Nenhum"), (Chao::Sombra, "Só sombra"), (Chao::Piso, "Piso")] {
                ui.selectable_value(&mut c.chao, v, tr(n));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for i in 0..c.luzes.len() {
                if ui.selectable_label(st.luz == i, format!("{} {}", i + 1, tr(c.luzes[i].tipo.nome()))).clicked() {
                    st.luz = i;
                }
            }
            if c.luzes.len() < 8 && ui.button("+").on_hover_text(tr("Acrescentar uma luz")).clicked() {
                c.luzes.push(LuzRender::default());
                st.luz = c.luzes.len() - 1;
            }
        });
        let total = c.luzes.len();
        let mut apagar = false;
        if let Some(l) = c.luzes.get_mut(st.luz.min(total.saturating_sub(1))) {
            ui.horizontal(|ui| {
                for t in TipoLuzRender::TODOS {
                    ui.selectable_value(&mut l.tipo, t, tr(t.nome()));
                }
            });
            ui.checkbox(&mut l.ligada, tr("Ligada"));
            ui.add(slider(&mut l.intensidade, 0.0..=3.0).text(tr("Intensidade"))).on_hover_text(tr("1 é a força da luz principal. Exemplo: preenchimento com 0,3."));
            ui.add(slider(&mut l.tamanho, 0.02..=4.0).text(tr("Tamanho"))).on_hover_text(tr("Luz pequena dá sombra dura; grande dá sombra suave. Exemplo: 2."));
            ui.add(slider(&mut l.temperatura, 2000.0..=12000.0).suffix(" K").text(tr("Cor (temperatura)"))).on_hover_text(tr("3000 K é lâmpada amarelada; 6500 K é luz do dia."));
            ui.add(slider(&mut l.azimute, -180.0..=180.0).suffix("°").text(tr("Azimute"))).on_hover_text(tr("Ângulo da luz em volta da peça; 0 é do lado de quem olha."));
            ui.add(slider(&mut l.elevacao, 0.0..=90.0).suffix("°").text(tr("Elevação"))).on_hover_text(tr("Altura da luz: baixa dá sombra comprida."));
            apagar = ui.button(tr("Apagar esta luz")).clicked();
        }
        if apagar {
            c.luzes.remove(st.luz.min(total - 1));
            st.luz = 0;
        }
        if c.luzes.iter().any(|l| l.tipo == TipoLuzRender::Sol) {
            sol_por_hora(ui, c);
        }
    });
}

/// Põe o sol pela latitude, dia e hora (norte = +Y).
fn sol_por_hora(ui: &mut egui::Ui, c: &mut ConfigRender) {
    let id = ui.id().with("sol");
    let (mut lat, mut dia, mut hora) = ui.data_mut(|d| d.get_temp::<(f32, u32, f32)>(id)).unwrap_or((-23., 80, 15.));
    ui.separator();
    ui.label(RichText::new(tr("Sol pela hora")).strong());
    let a = ui.add(slider(&mut lat, -60.0..=60.0).suffix("°").text(tr("Latitude"))).on_hover_text(tr("Do lugar: negativa no sul. Exemplo: -23 (São Paulo)."));
    let b = ui.add(slider(&mut dia, 1..=365).text(tr("Dia do ano"))).on_hover_text(tr("1 é 1º de janeiro. Exemplo: 172 (junho)."));
    let h = ui.add(slider(&mut hora, 5.0..=19.0).suffix(" h").text(tr("Hora solar"))).on_hover_text(tr("12 é o sol mais alto do dia."));
    if a.changed() || b.changed() || h.changed() {
        let (az, alt) = fenkra_render::luz::sol(lat, dia, hora);
        for l in c.luzes.iter_mut().filter(|l| l.tipo == TipoLuzRender::Sol) {
            // azimute solar é a partir do norte para leste; o da luz, a partir da frente padrão (-Y)
            l.azimute = (180. - az + 180.).rem_euclid(360.) - 180.;
            l.elevacao = alt.max(0.);
            l.ligada = alt > 0.;
        }
    }
    ui.data_mut(|d| d.insert_temp(id, (lat, dia, hora)));
}

fn camera_secao(ui: &mut egui::Ui, c: &mut ConfigRender, st: &mut Estado) {
    ui.add(slider(&mut c.focal, 20.0..=200.0).suffix(" mm").text(tr("Distância focal"))).on_hover_text(tr("Curta exagera a perspectiva; longa achata, como foto de catálogo. Exemplo: 70."));
    ui.horizontal(|ui| {
        ui.label(tr("Proporção"));
        egui::ComboBox::from_id_salt("render_prop").selected_text(tr(c.proporcao.nome())).show_ui(ui, |ui| {
            for p in Proporcao::TODAS {
                ui.selectable_value(&mut c.proporcao, p, tr(p.nome()));
            }
        });
    })
    .response
    .on_hover_text(tr("A moldura na vista mostra o que sai na imagem."));
    ui.horizontal(|ui| {
        ui.label(tr("Desfoque")).on_hover_text(tr("Abertura da lente: número menor desfoca mais o que está fora do foco."));
        for (v, n) in [(0., "Nenhum"), (11., "f/11"), (4., "f/4"), (2., "f/2")] {
            ui.selectable_value(&mut c.abertura, v, tr(n));
        }
    });
    if c.abertura > 0. {
        let texto = if st.escolhendo_foco { "Clique na peça…" } else { "Escolher o foco por clique" };
        if ui.selectable_label(st.escolhendo_foco, tr(texto)).on_hover_text(tr("Clique no ponto da peça que deve ficar nítido.")).clicked() {
            st.escolhendo_foco = !st.escolhendo_foco;
        }
    }
    ui.checkbox(&mut c.verticais, tr("Endireitar verticais")).on_hover_text(tr("Linhas em pé ficam paralelas, como em foto de arquitetura."));
}

fn corpos(app: &App) -> Vec<(Id, String)> {
    match app.asm.as_ref().filter(|_| app.in_asm()) {
        Some(s) => s.view_doc.collectors.iter().map(|c| (c.id, c.name.clone())).collect(),
        None => app.open.doc.collectors.iter().filter(|c| app.result.as_ref().is_some_and(|r| r.bodies.iter().any(|b| b.collector == c.id))).map(|c| (c.id, c.name.clone())).collect(),
    }
}

const PRONTOS: [(&str, f32, f32, f32, f32, f32); 6] = [
    ("Metal usinado", 1., 0.32, 0., 0., 0.),
    ("Metal polido", 1., 0.06, 0., 0., 0.),
    ("Pintura com verniz", 0., 0.45, 0., 1., 0.),
    ("Plástico", 0., 0.35, 0., 0., 0.),
    ("Vidro", 0., 0., 1., 0., 0.),
    ("Aceso", 0., 0.6, 0., 0., 3.),
];

fn pronto(i: usize) -> MaterialRender {
    let (_, metal, rugosidade, transparencia, verniz, emissao) = PRONTOS[i];
    MaterialRender { metal, rugosidade, transparencia, verniz, emissao, ..Default::default() }
}

fn material_secao(app: &mut App, ui: &mut egui::Ui, c: &mut ConfigRender, st: &mut Estado) {
    let lista = corpos(app);
    if lista.is_empty() {
        ui.label(tr("Nenhum corpo para receber material."));
        return;
    }
    let id = st.corpo.filter(|i| lista.iter().any(|x| x.0 == *i)).unwrap_or(lista[0].0);
    st.corpo = Some(id);
    egui::ComboBox::from_id_salt("render_corpo").selected_text(lista.iter().find(|x| x.0 == id).map_or("", |x| x.1.as_str())).show_ui(ui, |ui| {
        for (i, n) in &lista {
            ui.selectable_value(&mut st.corpo, Some(*i), n);
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (i, p) in PRONTOS.iter().enumerate() {
            if ui.button(tr(p.0)).on_hover_text(tr("Material físico pronto para este corpo.")).clicked() {
                c.materiais.retain(|m| m.0 != id);
                c.materiais.push((id, pronto(i)));
            }
        }
    });
    if !app.in_asm() {
        let atual = app.open.doc.cena.as_ref().and_then(|x| x.aparencia_do_corpo(id));
        let col = app.open.doc.collectors.iter().find(|x| x.id == id);
        let base = atual.or(app.open.doc.appearance).or(col.map(|x| Appearance { color: x.color, finish: x.finish, texture: x.texture })).unwrap_or(Appearance { color: [180; 3], finish: Finish::Acetinado, texture: None });
        let mut a = base;
        ui.horizontal(|ui| {
            ui.label(tr("Cor"));
            ui.color_edit_button_srgb(&mut a.color).on_hover_text(tr("A cor de apresentação do corpo: vale também na vista."));
        });
        if a != base {
            app.open.doc.cena.get_or_insert_with(Default::default).definir_aparencia(AlvoAparencia::Corpo(id), a);
            app.scene_dirty = true;
        }
    }
    let Some(k) = c.materiais.iter().position(|m| m.0 == id) else {
        ui.label(RichText::new(tr("Usando o acabamento do modelo. Escolha um material pronto para ajustar a física.")).small().weak());
        return;
    };
    let mut voltar = false;
    {
        let m = &mut c.materiais[k].1;
        ui.add(slider(&mut m.rugosidade, 0.0..=1.0).text(tr("Rugosidade"))).on_hover_text(tr("0 é espelho; 1 é fosco. Exemplo: alumínio usinado, 0,3."));
        egui::CollapsingHeader::new(tr("Avançado")).id_salt("render_mat_av").show(ui, |ui| {
            ui.add(slider(&mut m.metal, 0.0..=1.0).text(tr("Metal"))).on_hover_text(tr("1 para metal nu; 0 para plástico e tinta."));
            ui.add(slider(&mut m.transparencia, 0.0..=1.0).text(tr("Transparência"))).on_hover_text(tr("1 é vidro."));
            ui.add(slider(&mut m.indice_refracao, 1.0..=2.5).text(tr("Índice de refração"))).on_hover_text(tr("Quanto o material desvia a luz. Exemplo: vidro 1,5; água 1,33."));
            ui.add(slider(&mut m.verniz, 0.0..=1.0).text(tr("Verniz"))).on_hover_text(tr("Camada brilhante por cima, como na pintura de carro."));
            ui.add(slider(&mut m.emissao, 0.0..=10.0).text(tr("Luz própria"))).on_hover_text(tr("Acima de 0 o corpo brilha e ilumina os vizinhos."));
            ui.horizontal(|ui| {
                ui.label(tr("Textura"));
                ui.add(egui::TextEdit::singleline(&mut m.textura).desired_width(150.)).on_hover_text(tr("Imagem PNG ou JPG repetida sobre o corpo."));
                if ui.button(tr("Escolher…")).clicked() {
                    if let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Imagem"), &["png", "jpg", "jpeg"]).pick_file() {
                        m.textura = p.display().to_string();
                    }
                }
            });
            ui.add(slider(&mut m.escala_textura, 5.0..=1000.0).suffix(" mm").text(tr("Tamanho da textura"))).on_hover_text(tr("Largura de uma repetição da imagem. Exemplo: 200."));
            voltar = ui.button(tr("Voltar ao acabamento do modelo")).clicked();
        });
    }
    if voltar {
        c.materiais.remove(k);
    }
}

fn qualidade_secao(app: &App, ui: &mut egui::Ui, c: &mut ConfigRender, st: &mut Estado, lado: u32) {
    let (l, a) = render_cena::tamanho(c, lado, proporcao_da_vista(app));
    let m = modelo(app, c, st);
    let chave = m.assinatura ^ (c.estudio as u64) << 1 ^ (c.chao as u64) << 4;
    if st.ritmo.as_ref().is_none_or(|r| r.0 != chave) && st.trabalho.as_ref().is_none_or(|t| t.terminou()) && !m.objetos.is_empty() {
        if let Some(cena) = cena_de_agora(app, c, &m) {
            let r = Arc::new(Mutex::new(None));
            let s = r.clone();
            std::thread::spawn(move || *s.lock().unwrap() = Some(medir_ritmo(&Preparada::nova(cena), 6)));
            st.ritmo = Some((chave, r));
        }
    }
    let ritmo = st.ritmo.as_ref().and_then(|r| *r.1.lock().unwrap());
    if ritmo.is_none() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    for q in Qualidade::TODAS {
        let t = ritmo.map_or_else(|| tr("medindo…").to_string(), |r| format!("≈ {}", tempo((l as f64 * a as f64 * q.amostras().0 as f64 / r) as f32)));
        ui.radio_value(&mut c.qualidade, q, format!("{} · {t}", tr(q.nome()))).on_hover_text(tr(q.serve()));
    }
    ui.label(RichText::new(tr(c.qualidade.serve())).small().weak());
    ui.checkbox(&mut c.reducao_ruido, tr("Reduzir o grão")).on_hover_text(tr("Alisa o ruído no fim. Desligue para ver o cálculo cru."));
}

fn imagem_secao(app: &App, ui: &mut egui::Ui, c: &mut ConfigRender, st: &mut Estado) {
    let va = proporcao_da_vista(app);
    ui.horizontal(|ui| {
        ui.label(tr("Tamanho"));
        let atual = TAMANHOS.iter().find(|t| t.1 == c.lado).map_or_else(|| format!("{} px", c.lado), |t| tr(t.0).to_string());
        egui::ComboBox::from_id_salt("render_tam").selected_text(atual).show_ui(ui, |ui| {
            for (n, v) in TAMANHOS {
                ui.selectable_value(&mut c.lado, v, tr(n));
            }
        });
    });
    let (l, a) = render_cena::tamanho(c, c.lado, va);
    ui.label(RichText::new(format!("{l} × {a}")).small().weak());
    ui.horizontal(|ui| {
        ui.selectable_value(&mut c.jpeg, false, "PNG").on_hover_text(tr("Sem perda e com transparência."));
        ui.selectable_value(&mut c.jpeg, true, "JPEG").on_hover_text(tr("Arquivo menor, sem transparência."));
        ui.add_enabled(!c.jpeg, egui::Checkbox::new(&mut c.fundo_transparente, tr("Fundo transparente"))).on_hover_text(tr("Sai só a peça e a sombra, para colar em outro fundo."));
    });
}

/// B601: a ação principal do painel, no rodapé fixo.
fn botao_calcular_imagem(app: &App, ui: &mut egui::Ui, c: &ConfigRender, st: &mut Estado) {
    let (l, a) = render_cena::tamanho(c, c.lado, proporcao_da_vista(app));
    if crate::barra_comando::botao_principal(ui, tr("Calcular imagem").to_string(), 160.).on_hover_text(tr("Calcula com a vista de agora. A prévia vai limpando e dá para pausar ou cancelar.")).clicked() {
        let m = modelo(app, c, st);
        if let Some(cena) = cena_de_agora(app, c, &m) {
            let (amostras, rebatidas) = c.qualidade.amostras();
            let p = Pedido { largura: l, altura: a, amostras, ajustes: Ajustes { rebatidas, ..Default::default() }, revelacao: render_cena::revelacao(c) };
            st.previa_filme = None;
            st.externa = false;
            st.pronta = None;
            st.versao = 0;
            st.textura = None;
            st.trabalho = Some(Trabalho::iniciar(Arc::new(Preparada::nova(cena)), p));
        }
    }
}

/// Juntas que aceitam comando: (id, nome, é de giro).
fn juntas_moveis(a: &fenkra_montagem::Assembly) -> Vec<(Id, String, bool)> {
    a.joints.iter().filter(|j| !j.suppressed && j.kind.drives() != (false, false)).map(|j| (j.id, j.name.clone(), j.kind.drives().0)).collect()
}

fn filme_secao(app: &App, ui: &mut egui::Ui, c: &mut ConfigRender, st: &mut Estado) {
    ui.horizontal_wrapped(|ui| {
        for t in TipoFilme::TODOS {
            ui.selectable_value(&mut c.filme.tipo, t, tr(t.nome()));
        }
    });
    let f = &mut c.filme;
    let mut duracao = f.duracao;
    if ui.add(slider(&mut duracao, 1.0..=60.0).suffix(" s").text(tr("Duração"))).on_hover_text(tr("Tempo do filme. Exemplo: 6.")).changed() {
        render_linha::mudar_duracao(f, duracao);
    }
    let mut ver_instante = false;
    match f.tipo {
        TipoFilme::Linha => {
            let contexto = render_linha::Contexto { vista: app.viewport.as_ref().map(|v| render_cena::pose(&v.camera)), cameras: &cameras_salvas(app), juntas: app.asm.as_ref().filter(|_| app.in_asm()).map(|s| juntas_moveis(&s.asm)) };
            ver_instante = render_linha::editor(ui, f, &mut st.linha, &contexto);
        }
        TipoFilme::Giro => {
            ui.add(slider(&mut f.graus, -360.0..=360.0).suffix("°").text(tr("Volta"))).on_hover_text(tr("360 dá a volta inteira e fecha o laço."));
        }
        TipoFilme::Explodir => {
            ui.add(slider(&mut f.explosao, 0.2..=3.0).text(tr("Afastamento"))).on_hover_text(tr("Quanto as peças se afastam. 1 dobra a distância ao centro."));
        }
        TipoFilme::Junta => match app.asm.as_ref().filter(|_| app.in_asm()) {
            Some(s) => {
                let moveis = juntas_moveis(&s.asm);
                if moveis.is_empty() {
                    ui.label(tr("Esta montagem não tem junta de giro ou de curso."));
                } else {
                    let atual = moveis.iter().find(|j| Some(j.0) == f.junta);
                    egui::ComboBox::from_id_salt("render_junta").selected_text(atual.map_or(tr("Junta"), |j| j.1.as_str())).show_ui(ui, |ui| {
                        for j in &moveis {
                            ui.selectable_value(&mut f.junta, Some(j.0), &j.1);
                        }
                    });
                    let sufixo = if atual.is_none_or(|j| j.2) { "°" } else { " mm" };
                    ui.horizontal(|ui| {
                        ui.label(tr("De"));
                        ui.add(crate::ui_ext::dv(&mut f.de).suffix(sufixo).dica(tr("Valor no começo. Exemplo: 0.")));
                        ui.label(tr("Até"));
                        ui.add(crate::ui_ext::dv(&mut f.ate).suffix(sufixo).dica(tr("Valor no fim. Exemplo: 90.")));
                    });
                }
            }
            None => {
                ui.label(tr("O movimento de junta vale para montagem."));
            }
        },
        TipoFilme::Voo => {
            ui.label(RichText::new(tr("Passa pelas câmeras salvas na Cena, na ordem.")).small().weak());
        }
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut f.tracada, false, tr("Rápida")).on_hover_text(tr("Só a luz direta: segundos por quadro ou menos."));
        ui.selectable_value(&mut f.tracada, true, tr("Traçada")).on_hover_text(tr("A mesma conta da imagem, na qualidade escolhida acima: bonita e demorada."));
    });
    egui::CollapsingHeader::new(tr("Avançado")).id_salt("render_filme_av").show(ui, |ui| {
        ui.add(slider(&mut f.quadros_por_segundo, 8..=60).text(tr("Quadros por segundo"))).on_hover_text(tr("24 é o de cinema; 30 ou 60 ficam mais lisos."));
        ui.add(slider(&mut f.lado, 320..=3840).suffix(" px").text(tr("Lado maior"))).on_hover_text(tr("Tamanho do quadro. Exemplo: 1920."));
        if f.tipo != TipoFilme::Linha {
            ui.checkbox(&mut f.suave, tr("Começar e terminar devagar"));
        }
    });
    let n = filme::quadros(f.duracao, f.quadros_por_segundo);
    ui.label(RichText::new(format!("{n} {}", tr("quadros"))).small().weak());
    let gravando = st.gravacao.as_ref().is_some_and(|g| g.0.fim.lock().unwrap().is_none());
    ui.horizontal(|ui| {
        if ui.button(tr("Prévia")).on_hover_text(tr("Quadros pequenos, tocando em laço na janela ao lado.")).clicked() {
            st.mensagem = previa_do_filme(app, c, st, None).err();
        }
        if ui.add_enabled(!gravando, egui::Button::new(RichText::new(tr("Gravar…")).strong())).on_hover_text(tr("Escolha a pasta. Saem os quadros em PNG, um GIF e, com o ffmpeg instalado, um MP4. Parou no meio? Grave de novo na mesma pasta e continua.")).clicked() {
            if let Some(p) = crate::dialogo_dono::novo().pick_folder() {
                st.mensagem = gravar(app, c, p, st).err();
            }
        }
    });
    if ver_instante {
        let instante = st.linha.instante;
        st.mensagem = previa_do_filme(app, c, st, Some(instante)).err();
    }
    ui.label(RichText::new(if saida::achar_ffmpeg().is_some() { tr("ffmpeg encontrado: o filme sai também em MP4.") } else { tr("Sem ffmpeg no computador: saem PNG e GIF. Para MP4, instale o ffmpeg, deixe-o no PATH e grave de novo na mesma pasta.") }).small().weak());
    if let Some((a, total, pasta, inicio)) = &st.gravacao {
        let feitos = a.feitos.load(Ordering::Relaxed);
        match a.fim.lock().unwrap().as_ref() {
            None => {
                let texto = format!("{feitos}/{total} · {}", tempo(inicio.elapsed().as_secs_f32()));
                ui.add(egui::ProgressBar::new(feitos as f32 / (*total).max(1) as f32).text(texto));
                if ui.button(tr("Parar")).on_hover_text(tr("Os quadros prontos ficam na pasta.")).clicked() {
                    a.cancelar.store(true, Ordering::Relaxed);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            Some(Ok(())) => {
                ui.colored_label(crate::theme::st_ok(), format!("{} {}", tr("Filme gravado em"), pasta.display()));
            }
            Some(Err(e)) => {
                ui.colored_label(crate::theme::st_warn(), format!("{} ({feitos}/{total}): {}", tr("Gravação parada"), crate::i18n::tr_msg(&e).to_string()));
            }
        }
    }
}

/// Janela com a imagem que está sendo calculada ou a prévia do filme.
fn janela_previa(app: &mut App, ctx: &egui::Context, area: Rect, c: &ConfigRender, st: &mut Estado) {
    use crate::paineis::{self, Encaixe, Painel as Cfg};
    receber_do_cycles(ctx, st);
    if st.trabalho.is_none() && st.previa_filme.is_none() && !st.externa {
        return;
    }
    if let Some(t) = &st.trabalho {
        if t.versao() != st.versao {
            st.versao = t.versao();
            if let Some(i) = t.previa() {
                st.textura = Some(textura(ctx, "render_previa", &i));
            }
        }
        if t.terminou() {
            if let Some(i) = t.resultado() {
                st.pronta = Some(i);
            }
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    if let Some(p) = &st.previa_filme {
        let q = p.quadros.lock().unwrap();
        if !q.is_empty() {
            let i = (ctx.input(|i| i.time) * p.por_segundo) as usize % q.len();
            st.textura = Some(textura(ctx, "render_previa", &q[i]));
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(1. / p.por_segundo.max(1.)));
    }
    let cfg = Cfg { nome: "render_previa".into(), titulo: tr("Imagem").to_string(), padrao: Pos2::new(area.left() + 16., area.top() + 16.), largura: LARGURA_PREVIA, redimensiona: true };
    let posicao = app.settings.painel("render_previa", Encaixe::Livre);
    let mut fechar = false;
    let mut salvar = false;
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        if let Some(t) = &st.textura {
            let s = t.size_vec2();
            let k = (ui.available_width().min(LARGURA_PREVIA) / s.x).min(area.height() * 0.6 / s.y);
            let r = ui.add(egui::Image::new((t.id(), s * k)));
            // xadrez não: a moldura mostra onde a imagem transparente acaba
            ui.painter().rect_stroke(r.rect, 0., Stroke::new(1., ui.visuals().weak_text_color()), egui::StrokeKind::Outside);
        }
        if let Some(t) = &st.trabalho {
            if !t.terminou() {
                let resta = t.restante().map_or_else(String::new, |s| format!(" · {} {}", tr("faltam"), tempo(s)));
                ui.add(egui::ProgressBar::new(t.progresso()).text(format!("{:.0}%{resta}", t.progresso() * 100.)));
                ui.horizontal(|ui| {
                    if ui.button(tr(if t.pausado() { "Continuar" } else { "Pausar" })).clicked() {
                        t.pausar(!t.pausado());
                    }
                    fechar = ui.button(tr("Cancelar")).clicked();
                });
            } else {
                ui.label(format!("{} {}", tr("Pronta em"), tempo(t.decorrido())));
                ui.horizontal(|ui| {
                    salvar = ui.add_enabled(st.pronta.is_some(), egui::Button::new(tr("Salvar imagem…"))).clicked();
                    fechar = ui.button(tr("Fechar")).clicked();
                });
            }
        } else if let Some(p) = &st.previa_filme {
            let n = p.quadros.lock().unwrap().len();
            ui.label(format!("{} {n}/{}", tr("Prévia do filme:"), p.total));
            fechar = ui.button(tr("Fechar")).clicked();
        } else {
            ui.label(tr("Imagem calculada no Cycles"));
            ui.horizontal(|ui| {
                salvar = ui.add_enabled(st.pronta.is_some(), egui::Button::new(tr("Salvar imagem…"))).clicked();
                fechar = ui.button(tr("Fechar")).clicked();
            });
        }
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel("render_previa", p);
    }
    if salvar {
        let (ext, nome) = if c.jpeg { ("jpg", "render.jpg") } else { ("png", "render.png") };
        if let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Imagem"), &[ext]).set_file_name(nome).save_file() {
            if let Some(i) = &st.pronta {
                match saida::gravar(i, &p) {
                    Ok(()) => app.toast(format!("{} {}", tr("Imagem salva em"), p.display()), false),
                    Err(e) => app.toast(e, true),
                }
            }
        }
    }
    if fechar {
        st.trabalho = None;
        st.previa_filme = None;
        st.externa = false;
        st.textura = None;
        st.pronta = None;
    }
}

/// Moldura da proporção, luzes arrastáveis e foco por clique, por cima da vista.
fn sobre_a_vista(app: &App, ctx: &egui::Context, c: &mut ConfigRender, st: &mut Estado) {
    let Some(vp) = app.viewport.as_ref() else { return };
    let r = app.area_util;
    let va = proporcao_da_vista(app);
    let a = c.proporcao.valor(va);
    let quadro = Rect::from_center_size(r.center(), if a >= va { Vec2::new(r.width(), r.width() / a) } else { Vec2::new(r.height() * a, r.height()) });
    let pintor = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("render_moldura")));
    let escuro = Color32::from_black_alpha(110);
    if c.proporcao != Proporcao::Vista {
        for f in [Rect::from_min_max(r.min, Pos2::new(r.right(), quadro.top())), Rect::from_min_max(Pos2::new(r.left(), quadro.bottom()), r.max), Rect::from_min_max(Pos2::new(r.left(), quadro.top()), Pos2::new(quadro.left(), quadro.bottom())), Rect::from_min_max(Pos2::new(quadro.right(), quadro.top()), Pos2::new(r.right(), quadro.bottom()))] {
            pintor.rect_filled(f, 0., escuro);
        }
        pintor.rect_stroke(quadro, 0., Stroke::new(1.5, ctx.global_style().visuals.selection.bg_fill), egui::StrokeKind::Inside);
    }
    let cam = vp.camera;
    // luzes: um círculo por luz, na direção dela em volta do alvo
    let raio = cam.dist * 0.2;
    for (i, l) in c.luzes.iter_mut().enumerate().filter(|x| x.1.ligada) {
        let dir = render_cena::direcao(l, cam.yaw);
        let ponto = cam.target + glam::Vec3::from(dir.to_array()) * raio;
        let Some(p) = cam.project(r, ponto) else { continue };
        let p = p.clamp(r.min + Vec2::splat(14.), r.max - Vec2::splat(14.));
        let area = egui::Area::new(egui::Id::new(("render_luz", i))).order(egui::Order::Middle).fixed_pos(p - Vec2::splat(12.));
        area.show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.), egui::Sense::click_and_drag());
            let resp = resp.on_hover_text(format!("{} {} · {}", tr(l.tipo.nome()), i + 1, tr("arraste para mover a luz")));
            let v = ui.visuals();
            let cor = if st.luz == i { v.selection.bg_fill } else { v.window_fill };
            let traco = Stroke::new(1.5, v.text_color());
            for k in 0..8 {
                let d = Vec2::angled(k as f32 * std::f32::consts::TAU / 8.);
                ui.painter().line_segment([rect.center() + d * 9., rect.center() + d * 12.], traco);
            }
            ui.painter().circle(rect.center(), 8., cor, traco);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("{}", i + 1), egui::FontId::proportional(11.), v.strong_text_color());
            if resp.dragged() || resp.clicked() {
                st.luz = i;
                let d = resp.drag_delta();
                l.azimute = (l.azimute + d.x * 0.6 + 180.).rem_euclid(360.) - 180.;
                l.elevacao = (l.elevacao - d.y * 0.4).clamp(0., 90.);
            }
        });
    }
    if st.escolhendo_foco {
        let area = egui::Area::new(egui::Id::new("render_foco")).order(egui::Order::Middle).fixed_pos(quadro.min);
        let mut clique = None;
        area.show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(quadro.size(), egui::Sense::click());
            ui.painter().text(rect.center_top() + Vec2::new(0., 24.), egui::Align2::CENTER_CENTER, tr("Clique no ponto que deve ficar em foco"), egui::FontId::proportional(14.), ui.visuals().strong_text_color());
            if resp.clicked() {
                clique = resp.interact_pointer_pos().map(|p| (p - rect.min) / rect.size());
            }
        });
        if let Some(u) = clique {
            let m = modelo(app, c, st);
            if let Some(cena) = cena_de_agora(app, c, &m) {
                let (l, a) = render_cena::tamanho(c, 1000, va);
                c.foco = Preparada::nova(cena).ponto_em(u.x * l as f32, u.y * a as f32, l, a).map(|p| p.to_array()).or(c.foco);
                st.escolhendo_foco = false;
            }
        }
    }
}

/// Painel do comando Render, mais a prévia e o que se desenha sobre a vista.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Encaixe};
    demo(app, ctx);
    let mut st = ST.with(|s| std::mem::take(&mut *s.borrow_mut()));
    if st.aberto {
        let mut c = render_cena::config(app);
        let posicao = app.settings.painel("render", Encaixe::Direita);
        let mut fechar = false;
        let saida = paineis::mostrar_bancada(ctx, area, "render", tr("Render").to_string(), posicao, |ui, parte| {
            if parte == paineis::Parte::Rodape {
                ui.horizontal(|ui| {
                    if !st.filme {
                        botao_calcular_imagem(app, ui, &c, &mut st);
                    }
                    fechar = ui.button(tr("Fechar")).clicked();
                });
                return;
            }
                if app.result.as_ref().is_none_or(|r| r.bodies.is_empty()) && !app.in_asm() {
                    ui.label(tr("Ainda não há corpo para fotografar. Crie um esboço e uma extrusão, ou abra um exemplo, e volte aqui."));
                }
                secao(ui, "1. Luz", true, |ui| luz_secao(ui, &mut c, &mut st));
                secao(ui, "2. Câmera", false, |ui| camera_secao(ui, &mut c, &mut st));
                secao(ui, "3. Material", false, |ui| material_secao(app, ui, &mut c, &mut st));
                secao(ui, "4. Qualidade", true, |ui| {
                    let lado = if st.filme { c.filme.lado } else { c.lado };
                    qualidade_secao(app, ui, &mut c, &mut st, lado);
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("5. Saída")).strong());
                    ui.selectable_value(&mut st.filme, false, tr("Imagem"));
                    ui.selectable_value(&mut st.filme, true, tr("Filmagem"));
                });
                if st.filme {
                    filme_secao(app, ui, &mut c, &mut st);
                } else {
                    imagem_secao(app, ui, &mut c, &mut st);
                }
                secao(ui, "6. Blender (Cycles)", false, |ui| blender_secao(app, ui, &c, &mut st));
                if let Some(m) = &st.mensagem {
                    ui.colored_label(crate::theme::st_warn(), crate::i18n::tr_msg(&m).to_string());
                }
        });
        if let Some(p) = saida.movido {
            app.settings.guardar_painel("render", p);
        }
        sobre_a_vista(app, ctx, &mut c, &mut st);
        render_cena::guardar(app, c.clone());
        janela_previa(app, ctx, area, &c, &mut st);
        if fechar {
            st.aberto = false;
            st.escolhendo_foco = false;
            st.trabalho = None;
            st.previa_filme = None;
            st.externa = false;
        }
    }
    ST.with(|s| *s.borrow_mut() = st);
}

// ---------------------------------------------------------------- captura sem mouse

/// `FENKRA_DEMO_RENDER=<luz|câmera|material|qualidade|imagem|filme>` abre o painel.
/// `FENKRA_DEMO_RENDER_SAIDA=<png ou pasta>` calcula e grava (com `filme`, grava o filme na pasta),
/// escreve o tempo em `<saída>.txt` e fecha. Ajustes: `_ESTUDIO` (0 a 4), `_QUALIDADE` (0 a 3),
/// `_LADO`, `_PRONTO` (material pronto em todos os corpos), `_COR` (RRGGBB), `_TIPO` (0 a 4; o 4 é a linha
/// do tempo, já com volta completa e explosão).
fn demo(app: &mut App, ctx: &egui::Context) {
    let Ok(modo) = std::env::var("FENKRA_DEMO_RENDER") else { return };
    let pronta = if app.in_asm() { app.asm.as_ref().is_some_and(|s| s.view.is_some() && !s.compondo) } else { app.result.is_some() };
    if ST.with(|s| s.borrow().demo_lido) {
        return;
    }
    ctx.request_repaint();
    // espera o cálculo e o enquadramento
    if !pronta || app.viewport.is_none() || ctx.input(|i| i.time) < 6. {
        return;
    }
    ST.with(|s| {
        let mut e = s.borrow_mut();
        e.demo_lido = true;
        e.aberto = true;
        e.filme = modo == "filme";
    });
    let num = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<usize>().ok());
    let mut c = render_cena::config(app);
    if let Some(e) = num("FENKRA_DEMO_RENDER_ESTUDIO").and_then(|i| Estudio::TODOS.get(i)) {
        c.estudio = *e;
        c.luzes = e.luzes();
        if matches!(e, Estudio::Contorno | Estudio::JoiaMetal) {
            c.chao = Chao::Piso;
        }
    }
    if let Some(q) = num("FENKRA_DEMO_RENDER_QUALIDADE").and_then(|i| Qualidade::TODAS.get(i)) {
        c.qualidade = *q;
    }
    if let Some(l) = num("FENKRA_DEMO_RENDER_LADO") {
        c.lado = l as u32;
        c.filme.lado = l as u32;
    }
    if let Some(t) = num("FENKRA_DEMO_RENDER_TIPO").and_then(|i| TipoFilme::TODOS.get(i)) {
        c.filme.tipo = *t;
        c.filme.duracao = 3.;
        c.filme.quadros_por_segundo = 16;
        c.filme.tracada = true;
        if *t == TipoFilme::Linha {
            let faixa = |tipo, inicio, fim, de, ate| Faixa { inicio, fim, de, ate, ..Faixa::nova(tipo, 3.) };
            c.filme.faixas = vec![faixa(TipoFaixa::Giro, 0., 3., 0., 360.)];
            if corpos(app).len() > 1 {
                c.filme.faixas.extend([faixa(TipoFaixa::Explosao, 0.3, 1.2, 0., 1.), faixa(TipoFaixa::Explosao, 1.8, 2.7, 1., 0.)]);
            }
        }
    }
    if let Some(p) = num("FENKRA_DEMO_RENDER_PRONTO").filter(|p| *p < PRONTOS.len()) {
        c.materiais = corpos(app).into_iter().map(|(i, _)| (i, pronto(p))).collect();
    }
    if let Some(n) = std::env::var("FENKRA_DEMO_RENDER_COR").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()) {
        let a = Appearance { color: [(n >> 16) as u8, (n >> 8) as u8, n as u8], finish: Finish::Acetinado, texture: None };
        for (i, _) in corpos(app) {
            app.open.doc.cena.get_or_insert_with(Default::default).definir_aparencia(AlvoAparencia::Corpo(i), a);
        }
    }
    render_cena::guardar(app, c.clone());
    let Some(destino) = std::env::var_os("FENKRA_DEMO_RENDER_SAIDA").map(PathBuf::from) else { return };
    let inicio = std::time::Instant::now();
    let m = render_cena::modelo(app, &c);
    let tris: usize = m.objetos.iter().map(|o| o.malha.tris.len()).sum();
    let resultado = if modo == "filme" {
        let mut st = Estado::default();
        gravar(app, &c, destino.clone(), &mut st).map(|()| {
            let (a, ..) = st.gravacao.as_ref().unwrap();
            while a.fim.lock().unwrap().is_none() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            format!("{:?}", a.fim.lock().unwrap())
        })
    } else {
        cena_de_agora(app, &c, &m).ok_or_else(|| "sem vista".to_string()).and_then(|cena| {
            let (l, a) = render_cena::tamanho(&c, c.lado, proporcao_da_vista(app));
            let (amostras, rebatidas) = c.qualidade.amostras();
            let p = Preparada::nova(cena);
            let ritmo = medir_ritmo(&p, rebatidas);
            let t = Trabalho::iniciar(Arc::new(p), Pedido { largura: l, altura: a, amostras, ajustes: Ajustes { rebatidas, ..Default::default() }, revelacao: render_cena::revelacao(&c) });
            while !t.terminou() {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let im = t.resultado().ok_or("sem imagem")?;
            saida::gravar(&im, &destino)?;
            Ok(format!("{l}x{a} {amostras} amostras, estimado {:.1} s", l as f64 * a as f64 * amostras as f64 / ritmo))
        })
    };
    let texto = format!("{resultado:?}; {tris} triângulos; {} fios; {:.1} s\n", fios(), inicio.elapsed().as_secs_f32());
    let _ = std::fs::write(destino.with_extension("txt"), texto);
    std::process::exit(0);
}
