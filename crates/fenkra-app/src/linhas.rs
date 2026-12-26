// SPDX-License-Identifier: LGPL-2.1-or-later
//! Linhas do 3D como faixas (B599). `LineList` só desenha 1 px; aqui cada segmento vira um quad de
//! largura em pixel lógico, com a cobertura calculada no fragmento (não depende do MSAA).
//!
//! - arestas e traços soltos: o mesmo buffer `LineVertex` lido como um par por instância;
//! - cópias da montagem: os segmentos do protótipo vêm de um buffer de armazenamento;
//! - contorno das faces curvas: cada triângulo curvo decide no vértice se o contorno passa por ele.
//!
//! Sem buffer de armazenamento no vértice (OpenGL antigo), nada daqui é criado e o desenho volta a
//! ser o de 1 px.

use crate::render::{LineVertex, MeshVertex, DEPTH, FMT};
use eframe::egui_wgpu::wgpu;
use fenkra_core::linhas_cfg::{na_tela, ClasseLinha, EstiloLinhas};

/// Somado à opacidade de um vértice de aresta tangente (o sombreador tira de volta). O desenho antigo
/// de 1 px satura em 1, então a marca não muda nada nele.
pub const MARCA_TANGENTE: f32 = 2.;
/// Floats por triângulo curvo: três posições e três normais intercaladas (p0 n0 p1 n1 p2 n2).
pub const FLOATS_TRI: usize = 18;
/// Alinhamento de um trecho ligado como armazenamento.
pub const ALINHAMENTO: usize = 256;
/// Acima disto de triângulos curvos vezes cópias, o contorno das cópias fica de fora (tempo de quadro).
pub const TETO_CONTORNO: u64 = 1_500_000;

/// Classe de base de um desenho: a posição no uniforme (deslocamento dinâmico).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    /// arestas dos corpos: viva, e tangente quando o vértice traz a marca
    Aresta = 0,
    /// esboços, planos, eixos: e seleção quando a cor é a de realce
    Traco = 1,
    /// contorno das faces curvas
    Silhueta = 2,
    /// arestas escondidas (passada com o teste de profundidade invertido)
    Oculta = 3,
    /// arestas tangentes das cópias (desenho separado, sem marca no vértice)
    Tangente = 4,
}

const BASES: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Par {
    /// largura (px), opacidade, avanço de profundidade (multiplica o da câmera), tracejado
    p: [f32; 4],
    /// rgb, w = 1 usa esta cor no lugar da do vértice
    cor: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforme {
    /// x = base, y = classe da seleção existe; z, w livres
    base: [f32; 4],
    /// base, tangente (arestas), seleção
    par: [Par; 3],
    realce: [f32; 4],
    enchimento: [f32; 32],
}

fn par(e: &EstiloLinhas, c: ClasseLinha, ppp: f32) -> Par {
    let t = e.traco(c);
    let (largura, opacidade) = na_tela(t, ppp);
    let cor = t.cor.map_or([0.; 4], |c| [c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255., 1.]);
    // a linha mais larga precisa ficar mais à frente da face para não ser cortada ao meio
    let avanco = (0.5 + largura * 0.5).max(1.);
    Par { p: [largura, opacidade, avanco, if c == ClasseLinha::Oculta { 1. } else { 0. }], cor }
}

fn uniformes(e: &EstiloLinhas, ppp: f32, realce: [f32; 4]) -> [Uniforme; BASES] {
    use ClasseLinha as C;
    let um = |base: Base, a: ClasseLinha| Uniforme { base: [base as u32 as f32, 0., 0., 0.], par: [par(e, a, ppp), par(e, C::Tangente, ppp), par(e, C::Selecao, ppp)], realce, enchimento: [0.; 32] };
    [um(Base::Aresta, C::Viva), um(Base::Traco, C::Esboco), um(Base::Silhueta, C::Silhueta), um(Base::Oculta, C::Oculta), um(Base::Tangente, C::Tangente)]
}

const SHADER: &str = r#"
struct U {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    params: vec4<f32>,
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
    paper: vec4<f32>,
    tex_scale: array<vec4<f32>, 2>,
    qual: vec4<f32>,
    secao: vec4<f32>,
    secao2: vec4<f32>,
    secao3: vec4<f32>,
    secao_modo: vec4<f32>,
};
struct Par { p: vec4<f32>, cor: vec4<f32> };
struct K { base: vec4<f32>, par: array<Par, 3>, realce: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var<uniform> k: K;
@group(2) @binding(0) var<storage, read> dados: array<f32>;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) col: vec4<f32>,
    @location(1) wp: vec3<f32>,
    // x = distância à linha, y = ao longo dela, z = comprimento (px)
    @location(2) @interpolate(linear) d: vec3<f32>,
    // largura, opacidade, tracejado, ponta redonda
    @location(3) @interpolate(flat) t: vec4<f32>,
};

// o mesmo teste do sombreador das faces, em `render.rs`
fn cortado(p: vec3<f32>) -> bool {
    if (p.x > 1e8 || dot(u.secao.xyz, u.secao.xyz) < 0.5) { return false; }
    let a = dot(u.secao.xyz, p) > u.secao.w;
    let ha2 = dot(u.secao2.xyz, u.secao2.xyz) > 0.5;
    let ha3 = dot(u.secao3.xyz, u.secao3.xyz) > 0.5;
    let b = dot(u.secao2.xyz, p) > u.secao2.w;
    let c = dot(u.secao3.xyz, p) > u.secao3.w;
    if (u.secao_modo.x > 0.5) { return a && (b || !ha2) && (c || !ha3); }
    return a || (ha2 && b) || (ha3 && c);
}

const NADA: vec4<f32> = vec4<f32>(0.0, 0.0, -2.0, 1.0);

fn fita(vi: u32, a: vec3<f32>, b: vec3<f32>, col: vec4<f32>) -> Out {
    var o: Out;
    var c = col;
    // B611: vermelho + 2 marca a linha de peça que o corte 3D não corta
    let inteira = c.r > 1.5;
    if (inteira) { c.r = c.r - 2.0; }
    var p = k.par[0];
    if (c.a > 1.5) { c.a = c.a - 2.0; p = k.par[1]; }
    let base = u32(k.base.x);
    if (base <= 1u && all(abs(c.rgb - k.realce.rgb) < vec3<f32>(0.004))) { p = k.par[2]; }
    let rgb = select(c.rgb, p.cor.rgb, p.cor.w > 0.5);
    // a transparência própria do traço (planos, fantasmas) continua valendo
    o.col = vec4<f32>(rgb, c.a);
    let largura = p.p.x;
    var ca = u.view_proj * vec4<f32>(a, 1.0);
    var cb = u.view_proj * vec4<f32>(b, 1.0);
    // ponta atrás do olho: recorta no plano de perto para a faixa não virar do avesso
    let perto = 1e-4;
    if (ca.w < perto && cb.w < perto) { o.clip = NADA; return o; }
    if (ca.w < perto) { ca = mix(ca, cb, (perto - ca.w) / (cb.w - ca.w)); }
    if (cb.w < perto) { cb = mix(cb, ca, (perto - cb.w) / (ca.w - cb.w)); }
    let tela = max(u.params.yz, vec2<f32>(1.0, 1.0));
    let sa = ca.xy / ca.w * tela * 0.5;
    let sb = cb.xy / cb.w * tela * 0.5;
    var dir = sb - sa;
    let len = length(dir);
    if (len < 1e-5) { dir = vec2<f32>(1.0, 0.0); } else { dir = dir / len; }
    let n = vec2<f32>(-dir.y, dir.x);
    var lado = array<f32, 6>(-1.0, 1.0, 1.0, -1.0, 1.0, -1.0);
    var ponta = array<f32, 6>(0.0, 0.0, 1.0, 0.0, 1.0, 1.0);
    let s = lado[vi % 6u];
    let e = ponta[vi % 6u];
    let meia = largura * 0.5 + 1.0;
    // opaca: ponta redonda fecha a emenda; translúcida: ponta curta para não somar em cima
    let redonda = select(0.0, 1.0, p.p.y >= 0.99);
    let folga = select(0.5, meia, redonda > 0.5);
    var c4 = ca;
    if (e > 0.5) { c4 = cb; }
    let extra = n * s * meia + dir * (e * 2.0 - 1.0) * folga;
    o.clip = vec4<f32>(c4.xy + extra / (tela * 0.5) * c4.w, c4.z - u.params.w * p.p.z, c4.w);
    o.d = vec3<f32>(s * meia, e * len + (e * 2.0 - 1.0) * folga, len);
    o.t = vec4<f32>(largura, p.p.y, p.p.w, redonda);
    o.wp = select(a, b, e > 0.5);
    if (inteira) { o.wp = vec3<f32>(1e9); }
    return o;
}

@fragment fn fs_fita(i: Out) -> @location(0) vec4<f32> {
    if (cortado(i.wp)) { discard; }
    let meia = i.t.x * 0.5;
    var cobre: f32;
    if (i.t.w > 0.5) {
        let fora = max(max(-i.d.y, i.d.y - i.d.z), 0.0);
        cobre = clamp(meia + 0.5 - length(vec2<f32>(i.d.x, fora)), 0.0, 1.0);
    } else {
        cobre = clamp(meia + 0.5 - abs(i.d.x), 0.0, 1.0) * clamp(i.d.y + 0.5, 0.0, 1.0) * clamp(i.d.z - i.d.y + 0.5, 0.0, 1.0);
    }
    if (i.t.z > 0.5 && fract(i.d.y / 7.0) > 0.55) { discard; }
    let a = i.col.a * i.t.y * cobre;
    if (a < 0.004) { discard; }
    return vec4<f32>(i.col.rgb, a);
}

// ---------- traços soltos: um par de `LineVertex` por instância
@vertex fn vs_solta(@builtin(vertex_index) vi: u32, @location(0) a: vec3<f32>, @location(1) ca: vec4<f32>, @location(2) b: vec3<f32>) -> Out {
    return fita(vi, a, b, ca);
}

// ---------- cópias: segmentos do protótipo no armazenamento
struct IIn {
    @location(2) m0: vec4<f32>, @location(3) m1: vec4<f32>, @location(4) m2: vec4<f32>,
    @location(5) col: vec4<f32>, @location(6) mat: vec4<f32>, @location(7) aresta: vec4<f32>,
};
fn posto(i: IIn, p: vec4<f32>) -> vec3<f32> { return vec3<f32>(dot(i.m0, p), dot(i.m1, p), dot(i.m2, p)); }
fn ponto(j: u32) -> vec3<f32> { return vec3<f32>(dados[j], dados[j + 1u], dados[j + 2u]); }
@vertex fn vs_copia(@builtin(vertex_index) vi: u32, i: IIn) -> Out {
    let j = (vi / 6u) * 6u;
    return fita(vi, posto(i, vec4<f32>(ponto(j), 1.0)), posto(i, vec4<f32>(ponto(j + 3u), 1.0)), i.aresta);
}

// ---------- contorno: onde a normal interpolada fica de perfil dentro do triângulo
fn contorno(vi: u32, p: array<vec3<f32>, 3>, n: array<vec3<f32>, 3>, col: vec4<f32>) -> Out {
    var o: Out;
    o.clip = NADA;
    // direção para o olho; na ortográfica (w constante) é a mesma em todo ponto
    let vp = u.view_proj;
    let orto = abs(vp[0][3]) + abs(vp[1][3]) + abs(vp[2][3]) < 1e-9;
    var s: array<f32, 3>;
    var pp = p;
    var nn = n;
    for (var v = 0; v < 3; v++) {
        var olho = u.eye.xyz - pp[v];
        if (orto) { olho = u.eye.xyz; }
        s[v] = dot(nn[v], olho);
        if (s[v] == 0.0) { s[v] = 1e-6; }
    }
    var q: array<vec3<f32>, 2>;
    var achados = 0;
    for (var v = 0; v < 3; v++) {
        let w = (v + 1) % 3;
        if ((s[v] > 0.0) != (s[w] > 0.0) && achados < 2) {
            q[achados] = mix(pp[v], pp[w], s[v] / (s[v] - s[w]));
            achados++;
        }
    }
    if (achados == 2) { return fita(vi, q[0], q[1], col); }
    return o;
}
@vertex fn vs_silhueta(@builtin(vertex_index) vi: u32, @location(0) p0: vec3<f32>, @location(1) n0: vec3<f32>, @location(2) p1: vec3<f32>, @location(3) n1: vec3<f32>, @location(4) p2: vec3<f32>, @location(5) n2: vec3<f32>) -> Out {
    return contorno(vi, array<vec3<f32>, 3>(p0, p1, p2), array<vec3<f32>, 3>(n0, n1, n2), vec4<f32>(k.realce.www, 1.0));
}
@vertex fn vs_silhueta_copia(@builtin(vertex_index) vi: u32, i: IIn) -> Out {
    let j = (vi / 6u) * 18u;
    var p: array<vec3<f32>, 3>;
    var n: array<vec3<f32>, 3>;
    for (var v = 0u; v < 3u; v++) {
        p[v] = posto(i, vec4<f32>(ponto(j + v * 6u), 1.0));
        n[v] = posto(i, vec4<f32>(ponto(j + v * 6u + 3u), 0.0));
    }
    return contorno(vi, p, n, i.aresta);
}
"#;

pub struct Pipes {
    solta: wgpu::RenderPipeline,
    solta_sempre: wgpu::RenderPipeline,
    solta_atras: wgpu::RenderPipeline,
    copia: wgpu::RenderPipeline,
    copia_sempre: wgpu::RenderPipeline,
    copia_atras: wgpu::RenderPipeline,
    silhueta: wgpu::RenderPipeline,
    silhueta_copia: wgpu::RenderPipeline,
}

/// Como o desenho testa a profundidade.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profundidade {
    Normal,
    Sempre,
    /// só o que está atrás de uma face
    Atras,
}

pub struct Fitas {
    module: wgpu::ShaderModule,
    solto: wgpu::PipelineLayout,
    armazem: wgpu::PipelineLayout,
    pub bgl_dados: wgpu::BindGroupLayout,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    pipes: Vec<(u32, Pipes)>,
}

impl Fitas {
    /// `None` quando a placa não lê armazenamento no vértice.
    pub fn novo(dev: &wgpu::Device, quadro: &wgpu::BindGroupLayout) -> Option<Fitas> {
        if dev.limits().max_storage_buffers_per_shader_stage == 0 {
            return None;
        }
        let entrada = |ty, dinamico| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: dinamico, min_binding_size: None },
            count: None,
        };
        let bgl_classe = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[entrada(wgpu::BufferBindingType::Uniform, true)] });
        let mut e = entrada(wgpu::BufferBindingType::Storage { read_only: true }, false);
        e.visibility = wgpu::ShaderStages::VERTEX;
        let bgl_dados = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[e] });
        let layout = |g: &[Option<&wgpu::BindGroupLayout>]| dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: g, ..Default::default() });
        let solto = layout(&[Some(quadro), Some(&bgl_classe)]);
        let armazem = layout(&[Some(quadro), Some(&bgl_classe), Some(&bgl_dados)]);
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("linhas"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let ubuf = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("linhas"), size: (BASES * std::mem::size_of::<Uniforme>()) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl_classe,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &ubuf, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<Uniforme>() as u64) }) }],
        });
        Some(Fitas { module, solto, armazem, bgl_dados, ubuf, bind, pipes: vec![] })
    }

    /// Escreve as classes do quadro. `contorno` é o cinza do contorno das faces da cena plana.
    pub fn escrever(&self, fila: &wgpu::Queue, e: &EstiloLinhas, ppp: f32, realce: [f32; 3], contorno: f32) {
        let u = uniformes(e, ppp, [realce[0], realce[1], realce[2], contorno]);
        fila.write_buffer(&self.ubuf, 0, bytemuck::cast_slice(&u));
    }

    pub fn preparar(&mut self, dev: &wgpu::Device, amostras: u32) {
        if self.pipes.iter().any(|(n, _)| *n == amostras) {
            return;
        }
        use wgpu::CompareFunction as C;
        let alvo = [Some(wgpu::ColorTargetState { format: FMT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
        let cria = |vs: &str, layout: &wgpu::PipelineLayout, buffers: &[Option<wgpu::VertexBufferLayout>], cmp| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: &self.module, entry_point: Some(vs), buffers, compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState { module: &self.module, entry_point: Some("fs_fita"), targets: &alvo, compilation_options: Default::default() }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: Some(false), depth_compare: Some(cmp), stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: amostras, ..Default::default() },
                multiview_mask: None,
                cache: None,
            })
        };
        let lv = std::mem::size_of::<LineVertex>() as u64;
        let par = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        // os dois vértices do segmento, lidos juntos: o segundo começa um `LineVertex` adiante
        let par2 = [par[0], par[1], wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: lv, shader_location: 2 }];
        let solta = [Some(wgpu::VertexBufferLayout { array_stride: 2 * lv, step_mode: wgpu::VertexStepMode::Instance, attributes: &par2 })];
        let tri = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x3, 4 => Float32x3, 5 => Float32x3];
        let tri = [Some(wgpu::VertexBufferLayout { array_stride: (FLOATS_TRI * 4) as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &tri })];
        let ia = wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
        let copia = [Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<crate::instancias::InstanciaGpu>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &ia })];
        let p = Pipes {
            solta: cria("vs_solta", &self.solto, &solta, C::LessEqual),
            solta_sempre: cria("vs_solta", &self.solto, &solta, C::Always),
            solta_atras: cria("vs_solta", &self.solto, &solta, C::Greater),
            copia: cria("vs_copia", &self.armazem, &copia, C::LessEqual),
            copia_sempre: cria("vs_copia", &self.armazem, &copia, C::Always),
            copia_atras: cria("vs_copia", &self.armazem, &copia, C::Greater),
            silhueta: cria("vs_silhueta", &self.solto, &tri, C::LessEqual),
            silhueta_copia: cria("vs_silhueta_copia", &self.armazem, &copia, C::LessEqual),
        };
        self.pipes.push((amostras, p));
    }

    fn pipes(&self, amostras: u32) -> Option<&Pipes> {
        self.pipes.iter().find(|(n, _)| *n == amostras).map(|(_, p)| p)
    }

    fn classe(&self, pass: &mut wgpu::RenderPass<'_>, base: Base) {
        pass.set_bind_group(1, &self.bind, &[(base as usize * std::mem::size_of::<Uniforme>()) as u32]);
    }

    /// Desenha um buffer de `LineVertex` (`vertices` = total; dois por segmento).
    pub fn soltas(&self, pass: &mut wgpu::RenderPass<'_>, amostras: u32, buf: &wgpu::Buffer, vertices: u32, base: Base, z: Profundidade) {
        let Some(p) = self.pipes(amostras) else { return };
        pass.set_pipeline(match z {
            Profundidade::Normal => &p.solta,
            Profundidade::Sempre => &p.solta_sempre,
            Profundidade::Atras => &p.solta_atras,
        });
        self.classe(pass, base);
        pass.set_vertex_buffer(0, buf.slice(..));
        pass.draw(0..6, 0..vertices / 2);
    }

    /// Contorno dos triângulos curvos da cena plana.
    pub fn silhueta(&self, pass: &mut wgpu::RenderPass<'_>, amostras: u32, buf: &wgpu::Buffer, triangulos: u32) {
        let Some(p) = self.pipes(amostras) else { return };
        pass.set_pipeline(&p.silhueta);
        self.classe(pass, Base::Silhueta);
        pass.set_vertex_buffer(0, buf.slice(..));
        pass.draw(0..6, 0..triangulos);
    }

    /// Deixa o pipeline das arestas das cópias pronto; o chamador liga os dados de cada protótipo.
    pub fn iniciar_copias(&self, pass: &mut wgpu::RenderPass<'_>, amostras: u32, base: Base, z: Profundidade) -> bool {
        let Some(p) = self.pipes(amostras) else { return false };
        pass.set_pipeline(match (base, z) {
            (Base::Silhueta, _) => &p.silhueta_copia,
            (_, Profundidade::Normal) => &p.copia,
            (_, Profundidade::Sempre) => &p.copia_sempre,
            (_, Profundidade::Atras) => &p.copia_atras,
        });
        self.classe(pass, base);
        true
    }
}

fn curvo(n: [[f32; 3]; 3]) -> bool {
    let d = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let unit = |a: [f32; 3]| d(a, a).sqrt().max(1e-12);
    let dif = |a, b| d(a, b) / (unit(a) * unit(b)) < 0.99995;
    dif(n[0], n[1]) || dif(n[1], n[2]) || dif(n[2], n[0])
}

/// Triângulos curvos (só neles pode haver contorno), no formato do sombreador.
pub fn triangulos_curvos(indices: &[u32], vertice: impl Fn(usize) -> ([f32; 3], [f32; 3])) -> Vec<f32> {
    let mut v = vec![];
    for t in indices.chunks_exact(3) {
        let p = [vertice(t[0] as usize), vertice(t[1] as usize), vertice(t[2] as usize)];
        if curvo([p[0].1, p[1].1, p[2].1]) {
            for (pos, n) in p {
                v.extend_from_slice(&pos);
                v.extend_from_slice(&n);
            }
        }
    }
    v
}

/// Triângulos curvos da cena plana.
pub fn contorno_da_cena(mesh: &[MeshVertex], indices: &[u32]) -> Vec<f32> {
    triangulos_curvos(indices, |i| (mesh[i].pos, mesh[i].nrm))
}

/// A classe de uma aresta do modelo: é a consulta que o ajuste por clique vai usar.
pub fn classe_da_aresta(m: &fenkra_kernel::Mesh, aresta: usize, selecionada: bool) -> ClasseLinha {
    if selecionada {
        ClasseLinha::Selecao
    } else if m.edge_smooth.get(aresta).is_some_and(|s| *s != 0) {
        ClasseLinha::Tangente
    } else {
        ClasseLinha::Viva
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::linhas_cfg::PredefinidoLinhas;

    #[test]
    fn o_sombreador_passa_na_validacao() {
        let m = wgpu::naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty()).validate(&m).expect("sombreador das linhas inválido");
    }

    #[test]
    fn uniforme_alinhado_para_o_deslocamento_dinamico() {
        assert_eq!(std::mem::size_of::<Uniforme>(), 256);
    }

    #[test]
    fn triangulo_plano_fica_de_fora() {
        let plano = triangulos_curvos(&[0, 1, 2], |i| ([i as f32, 0., 0.], [0., 0., 1.]));
        assert!(plano.is_empty());
        let curvo = triangulos_curvos(&[0, 1, 2], |i| ([i as f32, 0., 0.], [i as f32 * 0.1, 0., 1.]));
        assert_eq!(curvo.len(), FLOATS_TRI);
    }

    #[test]
    fn contorno_classico_tem_a_largura_pedida() {
        let u = uniformes(&PredefinidoLinhas::Classico.estilo(), 1., [0.; 4]);
        assert!((u[Base::Aresta as usize].par[0].p[0] - 1.3).abs() < 1e-6);
        // tangente oculta no padrão
        assert_eq!(u[Base::Aresta as usize].par[1].p[1], 0.);
    }
}
