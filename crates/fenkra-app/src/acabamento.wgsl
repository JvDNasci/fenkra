// SPDX-License-Identifier: LGPL-2.1-or-later
// B609: acabamento do 3D de trabalho. Juntado ao sombreador principal por `render::fonte_shader`.
// `u.qual.z` = 1 liga tudo; 0 (modo leve, nível Rápido, análises) mantém o desenho anterior.

// caixa de luz de estúdio: mancha suave em torno de uma direção, mais larga quanto mais áspera a face
fn caixa_de_luz(d: vec3<f32>, centro: vec3<f32>, abertura: f32, rough: f32) -> f32 {
    let largura = abertura + rough * rough * 0.9;
    let k = smoothstep(1.0 - largura, 1.0 - largura * 0.35, dot(d, centro));
    // a mesma energia espalhada numa área maior brilha menos
    return k * abertura / largura;
}

// ambiente refletido: céu e chão tingidos pelo fundo do tema mais duas caixas de luz presas à câmera,
// para o metal ter o que refletir em qualquer tema
fn ambiente_estudio(rf: vec3<f32>, v: vec3<f32>, right: vec3<f32>, up: vec3<f32>, rough: f32) -> vec3<f32> {
    let ceu_t = mix(vec3<f32>(0.62, 0.68, 0.80), to_linear(u.bg_top.rgb), 0.3);
    let chao_t = mix(vec3<f32>(0.18, 0.17, 0.16), to_linear(u.bg_bottom.rgb), 0.25);
    var env = mix(chao_t, ceu_t, smoothstep(-0.25 - rough * 0.4, 0.35 + rough * 0.4, rf.z));
    env = env * mix(1.0, 0.6, rough);
    let a = normalize(v * 0.35 - right * 0.75 + up * 0.55);
    let b = normalize(-v * 0.15 + right * 0.95 + up * 0.20);
    env = env + vec3<f32>(1.0, 0.98, 0.95) * caixa_de_luz(rf, a, 0.22, rough) * 1.6;
    env = env + vec3<f32>(0.90, 0.94, 1.0) * caixa_de_luz(rf, b, 0.10, rough) * 0.9;
    return env;
}

// compressão de tons: nada muda até 0,8; dali em diante o pico se aproxima de 1 sem estourar, e os três
// canais descem juntos, então a cor da peça não muda de matiz (inclinação 1 no ponto de emenda)
fn comprimir(c: vec3<f32>) -> vec3<f32> {
    let pico = max(c.r, max(c.g, c.b));
    if (pico <= 0.8) { return c; }
    let novo = 0.8 + 0.2 * (1.0 - exp(-(pico - 0.8) / 0.2));
    return c * (novo / pico);
}

// linear para a tela
fn revelar(c: vec3<f32>) -> vec3<f32> {
    if (u.qual.z > 0.5) { return to_display(comprimir(c)); }
    return to_display(c);
}

// ruído fixo de meio tom de 8 bits, pela posição do pixel: acaba com as faixas do degradê
fn pontilhar(c: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    if (u.qual.z < 0.5) { return c; }
    let r = fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
    return c + vec3<f32>((r - 0.5) / 255.0);
}

// ---------- sombra de contato: mancha suave num retângulo arredondado sob a caixa da peça
struct KOut { @builtin(position) clip: vec4<f32>, @location(0) p: vec2<f32> };
@vertex fn vs_contato(@builtin(vertex_index) i: u32) -> KOut {
    var q = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    var o: KOut;
    let meio = u.contato.zw + vec2<f32>(u.contato2.y);
    o.p = q[i] * meio;
    o.clip = u.view_proj * vec4<f32>(u.contato.xy + o.p, u.contato2.x, 1.0);
    return o;
}
@fragment fn fs_contato(i: KOut) -> @location(0) vec4<f32> {
    let borda = max(u.contato2.y, 1e-3);
    let canto = min(min(u.contato.z, u.contato.w), borda);
    let q = abs(i.p) - (u.contato.zw - vec2<f32>(canto));
    let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - canto;
    let forma = 1.0 - smoothstep(-borda * 0.6, borda, d);
    // no fundo escuro a mancha precisa ser mais densa para aparecer
    let fundo = dot(u.bg_bottom.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let a = mix(0.45, 0.24, clamp(fundo, 0.0, 1.0)) * forma * forma;
    if (a < 0.003) { discard; }
    return vec4<f32>(0.0, 0.0, 0.0, a);
}
