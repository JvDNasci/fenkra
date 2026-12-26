// SPDX-License-Identifier: LGPL-2.1-or-later
//! B140: a cena do Render para fora do Fenkra. GLB com materiais, luzes e câmera, panorama do ambiente e
//! o script que monta tudo no Blender (ADR 0137).
//!
//! Unidades: o Fenkra trabalha em milímetro com Z para cima; o GLB sai em metro com Y para cima, como o
//! formato pede, e o script em metro com Z para cima, como o Blender.

use fenkra_render::amostra::{kelvin, para_tela};
use fenkra_render::filme::Quadro;
use fenkra_render::luz::{Ambiente, Luz};
use fenkra_render::{Affine3A, Camera, Cena, Fundo, Malha, Material, Piso, Textura, Vec3};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::sync::Arc;

const MM: f32 = 0.001;

/// Direção do Fenkra (Z para cima) no sistema do GLB (Y para cima).
fn eixo(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, -v.y)
}

/// Matriz 4×4 por colunas de um nó do GLB, a partir dos eixos e da posição no Fenkra.
fn matriz_no(x: Vec3, y: Vec3, z: Vec3, pos: Vec3) -> Vec<f32> {
    let (x, y, z, p) = (eixo(x), eixo(y), eixo(z), eixo(pos) * MM);
    vec![x.x, x.y, x.z, 0., y.x, y.y, y.z, 0., z.x, z.y, z.z, 0., p.x, p.y, p.z, 1.]
}

/// Matriz 3×4 por linhas, em metros, para o script.
fn matriz_script(a: &Affine3A) -> Vec<f32> {
    let (m, t) = (a.matrix3, a.translation * MM);
    let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
    vec![x.x, y.x, z.x, t.x, x.y, y.y, z.y, t.y, x.z, y.z, z.z, t.z]
}

/// Cor com o maior canal em 1 e a força separada.
fn separar(c: Vec3) -> (Vec3, f32) {
    let f = c.max_element();
    if f > 0. { (c.max(Vec3::ZERO) / f, f) } else { (Vec3::ONE, 0.) }
}

#[derive(Default)]
struct Binario {
    bytes: Vec<u8>,
    vistas: Vec<Value>,
    acessores: Vec<Value>,
}

impl Binario {
    fn vista(&mut self, dados: &[u8], alvo: Option<u32>) -> usize {
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        let mut v = json!({"buffer": 0, "byteOffset": self.bytes.len(), "byteLength": dados.len()});
        if let Some(a) = alvo {
            v["target"] = json!(a);
        }
        self.bytes.extend_from_slice(dados);
        self.vistas.push(v);
        self.vistas.len() - 1
    }
    fn vetores(&mut self, v: &[Vec3], limites: bool) -> usize {
        let b: Vec<u8> = v.iter().flat_map(|p| p.to_array()).flat_map(f32::to_le_bytes).collect();
        let vista = self.vista(&b, Some(34962));
        let mut a = json!({"bufferView": vista, "componentType": 5126, "count": v.len(), "type": "VEC3"});
        if limites {
            let (lo, hi) = v.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
            a["min"] = json!(lo.to_array());
            a["max"] = json!(hi.to_array());
        }
        self.acessores.push(a);
        self.acessores.len() - 1
    }
    fn uv(&mut self, v: &[[f32; 2]]) -> usize {
        let b: Vec<u8> = v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
        let vista = self.vista(&b, Some(34962));
        self.acessores.push(json!({"bufferView": vista, "componentType": 5126, "count": v.len(), "type": "VEC2"}));
        self.acessores.len() - 1
    }
    fn indices(&mut self, t: &[[u32; 3]]) -> usize {
        let b: Vec<u8> = t.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
        let vista = self.vista(&b, Some(34963));
        self.acessores.push(json!({"bufferView": vista, "componentType": 5125, "count": t.len() * 3, "type": "SCALAR"}));
        self.acessores.len() - 1
    }
}

fn png(t: &Textura) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = t.rgb.iter().flatten().map(|c| (para_tela(*c) * 255. + 0.5) as u8).collect();
    let im = image::RgbImage::from_raw(t.largura as u32, t.altura as u32, bytes).ok_or("textura vazia")?;
    let mut saida = std::io::Cursor::new(vec![]);
    im.write_to(&mut saida, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(saida.into_inner())
}

fn material(m: &Material, nome: String, textura: Option<usize>) -> Value {
    // no vidro o Fenkra tinge com cor^(1/4) por superfície e o Cycles com a raiz da cor base
    let vidro = m.transparencia.clamp(0., 1.) * (1. - m.metal.clamp(0., 1.));
    let cor = m.cor.clamp(Vec3::ZERO, Vec3::ONE);
    let cor = cor.lerp(cor.powf(0.5), vidro);
    let mut pbr = json!({"baseColorFactor": [cor.x, cor.y, cor.z, 1.], "metallicFactor": m.metal.clamp(0., 1.), "roughnessFactor": m.rugosidade.clamp(0., 1.)});
    if let Some(t) = textura {
        pbr["baseColorTexture"] = json!({"index": t});
    }
    let mut ext = Map::new();
    ext.insert("KHR_materials_ior".into(), json!({"ior": m.ior}));
    if m.especular != 1. {
        ext.insert("KHR_materials_specular".into(), json!({"specularFactor": m.especular.clamp(0., 1.)}));
    }
    if vidro > 0. {
        ext.insert("KHR_materials_transmission".into(), json!({"transmissionFactor": vidro}));
    }
    if m.verniz > 0. {
        ext.insert("KHR_materials_clearcoat".into(), json!({"clearcoatFactor": m.verniz.clamp(0., 1.), "clearcoatRoughnessFactor": 0.1}));
    }
    let (emite, forca) = separar(m.emissao);
    let mut v = json!({"name": nome, "pbrMetallicRoughness": pbr, "doubleSided": true});
    if forca > 0. {
        v["emissiveFactor"] = json!(emite.to_array());
        ext.insert("KHR_materials_emissive_strength".into(), json!({"emissiveStrength": forca}));
    }
    v["extensions"] = Value::Object(ext);
    v
}

/// Triângulos com a mesma orientação das normais, que é quem diz o lado de fora.
fn triangulos(m: &Malha) -> Vec<[u32; 3]> {
    m.tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| i as usize);
            let g = (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]);
            if !m.nrm.is_empty() && g.dot(m.nrm[a] + m.nrm[b] + m.nrm[c]) < 0. { [t[0], t[2], t[1]] } else { *t }
        })
        .collect()
}

/// Luzes do padrão KHR_lights_punctual. Painel não existe nele: sai como foco aberto com a mesma luz no
/// eixo. A escala é a do Fenkra (radiométrica), e não lux e candela.
fn luz_pontual(l: &Luz) -> (Value, Vec3, Vec3) {
    let v = |tipo: &str, c: Vec3| {
        let (cor, forca) = separar(c);
        json!({"type": tipo, "color": cor.to_array(), "intensity": forca})
    };
    let m2 = MM * MM;
    match l {
        Luz::Sol { direcao, irradiancia, .. } => (v("directional", *irradiancia), Vec3::ZERO, -*direcao),
        Luz::Ponto { pos, intensidade, .. } => (v("point", *intensidade * m2), *pos, Vec3::NEG_Z),
        Luz::Foco { pos, eixo, intensidade, cos_dentro, cos_fora, .. } => {
            let mut j = v("spot", *intensidade * m2);
            j["spot"] = json!({"innerConeAngle": cos_dentro.acos(), "outerConeAngle": cos_fora.acos()});
            (j, *pos, *eixo)
        }
        Luz::Area { centro, u, v: w, radiancia } => {
            let n = u.cross(*w);
            let mut j = v("spot", *radiancia * (4. * n.length() * m2));
            j["spot"] = json!({"innerConeAngle": 0.6, "outerConeAngle": 1.5});
            (j, *centro, n.normalize_or(Vec3::NEG_Z))
        }
    }
}

/// A cena como GLB. `nome` dá o nome do corpo ou componente de cada chave.
pub fn glb(cena: &Cena, proporcao: f32, nome: &dyn Fn(u64) -> String) -> Result<Vec<u8>, String> {
    if cena.objetos.is_empty() {
        return Err("Nenhum corpo visível para exportar.".into());
    }
    let mut b = Binario::default();
    // texturas repetidas entram uma vez
    let (mut imagens, mut texturas) = (vec![], vec![]);
    let mut vistas_tex: HashMap<*const Textura, usize> = HashMap::new();
    let mut materiais = vec![];
    for (i, m) in cena.materiais.iter().enumerate() {
        let t = match &m.textura {
            Some(t) => Some(match vistas_tex.get(&Arc::as_ptr(t)) {
                Some(k) => *k,
                None => {
                    let vista = b.vista(&png(t)?, None);
                    imagens.push(json!({"bufferView": vista, "mimeType": "image/png", "name": format!("textura_{}", imagens.len() + 1)}));
                    texturas.push(json!({"source": imagens.len() - 1, "sampler": 0}));
                    vistas_tex.insert(Arc::as_ptr(t), texturas.len() - 1);
                    texturas.len() - 1
                }
            }),
            None => None,
        };
        materiais.push(material(m, format!("material_{}", i + 1), t));
    }
    let (mut malhas, mut nos) = (vec![], vec![]);
    let mut prontas: HashMap<(*const Malha, usize), usize> = HashMap::new();
    for (i, o) in cena.objetos.iter().enumerate() {
        let mat = &cena.materiais[o.material];
        let chave = (Arc::as_ptr(&o.malha), o.material);
        let malha = match prontas.get(&chave).filter(|_| mat.textura.is_none()) {
            Some(k) => *k,
            None => {
                let (m, t) = (&*o.malha, triangulos(&o.malha));
                let para = |v: &[Vec3], k: f32| v.iter().map(|p| eixo(*p) * k).collect::<Vec<_>>();
                let mut atr = Map::new();
                let ind = if mat.textura.is_some() {
                    // a textura é projetada pelas três direções: cada triângulo fica com a do eixo mais alinhado
                    let (mut pos, mut nrm, mut uv) = (vec![], vec![], vec![]);
                    for t in &t {
                        let p = t.map(|k| m.pos[k as usize]);
                        let g = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
                        let n = o.posicao.transform_vector3(g).abs();
                        for (k, p) in t.iter().zip(p) {
                            pos.push(p);
                            nrm.push(m.nrm.get(*k as usize).copied().unwrap_or(g).normalize_or(g));
                            let q = o.posicao.transform_point3(p) / mat.escala_textura.max(1e-3);
                            uv.push(if n.x >= n.y && n.x >= n.z { [q.y, q.z] } else if n.y >= n.z { [q.x, q.z] } else { [q.x, q.y] });
                        }
                    }
                    atr.insert("POSITION".into(), json!(b.vetores(&para(&pos, MM), true)));
                    atr.insert("NORMAL".into(), json!(b.vetores(&para(&nrm, 1.), false)));
                    atr.insert("TEXCOORD_0".into(), json!(b.uv(&uv)));
                    b.indices(&(0..t.len() as u32).map(|k| [k * 3, k * 3 + 1, k * 3 + 2]).collect::<Vec<_>>())
                } else {
                    atr.insert("POSITION".into(), json!(b.vetores(&para(&m.pos, MM), true)));
                    if !m.nrm.is_empty() {
                        let n: Vec<Vec3> = m.nrm.iter().map(|n| n.normalize_or(Vec3::Z)).collect();
                        atr.insert("NORMAL".into(), json!(b.vetores(&para(&n, 1.), false)));
                    }
                    b.indices(&t)
                };
                malhas.push(json!({"name": nome(o.chave), "primitives": [{"attributes": atr, "indices": ind, "material": o.material, "mode": 4}]}));
                prontas.insert(chave, malhas.len() - 1);
                malhas.len() - 1
            }
        };
        let p = &o.posicao;
        let e = |v: Vec3| p.transform_vector3(v);
        nos.push(json!({
            "name": nome(o.chave), "mesh": malha,
            "matrix": matriz_no(e(Vec3::X), e(Vec3::Z), e(Vec3::NEG_Y), p.translation.into()),
            "extras": {"fenkra_id": o.chave.to_string(), "fenkra_objeto": i}
        }));
    }
    let mut luzes = vec![];
    for (i, l) in cena.luzes.iter().enumerate() {
        let (mut j, pos, dir) = luz_pontual(l);
        j["name"] = json!(format!("Luz {}", i + 1));
        luzes.push(j);
        let (x, y) = dir.any_orthonormal_pair();
        // x × y = direção; a luz olha para −Z, então o terceiro eixo é o oposto e x troca de lado
        nos.push(json!({"name": format!("Luz {}", i + 1), "matrix": matriz_no(-x, y, -dir, pos), "extensions": {"KHR_lights_punctual": {"light": i}}}));
    }
    let c = &cena.camera;
    let (perto, longe) = alcance(cena, c);
    let optica = if c.orto {
        json!({"type": "orthographic", "orthographic": {"xmag": c.meia_altura * proporcao * MM, "ymag": c.meia_altura * MM, "znear": perto, "zfar": longe}})
    } else {
        json!({"type": "perspective", "perspective": {"yfov": 2. * c.meia_altura.atan(), "aspectRatio": proporcao, "znear": perto, "zfar": longe}})
    };
    nos.push(json!({"name": "Câmera", "camera": 0, "matrix": matriz_no(c.direita, c.cima, -c.frente, c.olho)}));
    let mut j = json!({
        "asset": {"version": "2.0", "generator": "Fenkra"},
        "scene": 0,
        "scenes": [{"name": "Cena", "nodes": (0..nos.len()).collect::<Vec<_>>()}],
        "nodes": nos, "meshes": malhas, "materials": materiais, "cameras": [optica]
    });
    let mut usadas: Vec<String> = materiais.iter().filter_map(|m| m["extensions"].as_object()).flat_map(|e| e.keys().cloned()).collect();
    if !luzes.is_empty() {
        usadas.push("KHR_lights_punctual".into());
        j["extensions"] = json!({"KHR_lights_punctual": {"lights": luzes}});
    }
    usadas.sort();
    usadas.dedup();
    j["extensionsUsed"] = json!(usadas);
    if !imagens.is_empty() {
        j["images"] = json!(imagens);
        j["textures"] = json!(texturas);
        j["samplers"] = json!([{"wrapS": 10497, "wrapT": 10497, "magFilter": 9729, "minFilter": 9987}]);
    }
    while !b.bytes.len().is_multiple_of(4) {
        b.bytes.push(0);
    }
    j["bufferViews"] = json!(b.vistas);
    j["accessors"] = json!(b.acessores);
    j["buffers"] = json!([{"byteLength": b.bytes.len()}]);
    Ok(fenkra_pacote::glb::montar(&j, b.bytes))
}

/// Planos de corte da câmera, em metros, com folga para a explosão.
fn alcance(cena: &Cena, c: &Camera) -> (f32, f32) {
    let (lo, hi) = cena.caixa().unwrap_or((Vec3::splat(-1.), Vec3::ONE));
    let d = (c.olho - (lo + hi) / 2.).length() + (hi - lo).length();
    (d * 1e-3 * MM, d * 10. * MM)
}

/// Panorama do ambiente em Radiance HDR (RGBE sem compressão), na orientação que o Blender espera.
pub fn hdr(amb: &Ambiente, ganho: Vec3) -> Vec<u8> {
    let (l, a) = match amb {
        Ambiente::Imagem { l, a, .. } => (*l, *a),
        _ => (256, 128),
    };
    let mut s = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {a} +X {l}\n").into_bytes();
    for y in 0..a {
        let t = (y as f32 + 0.5) / a as f32 * PI;
        for x in 0..l {
            let f = (0.5 - (x as f32 + 0.5) / l as f32) * TAU;
            let c = amb.radiancia(Vec3::new(t.sin() * f.cos(), t.sin() * f.sin(), t.cos())) * ganho;
            s.extend(rgbe(c));
        }
    }
    s
}

fn rgbe(c: Vec3) -> [u8; 4] {
    let v = c.max_element();
    if v.is_nan() || v < 1e-30 {
        return [0; 4];
    }
    // v = m · 2^e com m entre 0,5 e 1
    let e = v.log2().floor() as i32 + 1;
    let k = 256. / 2f32.powi(e);
    let q = |x: f32| (x * k).clamp(0., 255.) as u8;
    [q(c.x), q(c.y), q(c.z), (e + 128).clamp(0, 255) as u8]
}

/// O que o script precisa além da cena.
#[derive(Clone, Debug)]
pub struct Opcoes {
    pub largura: u32,
    pub altura: u32,
    pub amostras: u32,
    pub rebatidas: u32,
    pub reducao_ruido: bool,
    pub exposicao: f32,
    /// temperatura que deve sair branca
    pub branco: f32,
    pub tom: &'static str,
    pub usar_placa: bool,
}

pub const ARQUIVO_GLB: &str = "cena.glb";
pub const ARQUIVO_SCRIPT: &str = "render_cena.py";
pub const ARQUIVO_AMBIENTE: &str = "ambiente.hdr";
/// Imagem única que o script grava; filme sai em `quadro_00001.png` em diante.
pub const ARQUIVO_IMAGEM: &str = "imagem_cycles.png";

fn ganho_do_branco(o: &Opcoes) -> Vec3 {
    kelvin(6500.) / kelvin(o.branco)
}

fn camera_script(cena: &Cena, c: &Camera) -> Value {
    let m = Affine3A::from_cols(c.direita.into(), c.cima.into(), (-c.frente).into(), c.olho.into());
    let (perto, longe) = alcance(cena, c);
    json!({
        "matriz": matriz_script(&m), "orto": c.orto, "meia_altura": if c.orto { c.meia_altura * MM } else { c.meia_altura },
        "lente": if c.orto { 0. } else { c.lente * MM }, "foco": c.foco * MM, "desvio": c.desvio_vertical, "perto": perto, "longe": longe
    })
}

/// Luz com a potência em watts do Blender: ponto e foco emitem 4π × intensidade; painel, π × radiância ×
/// área; sol é a irradiância. Conferido no Blender 4.4 contra a irradiância pedida.
fn luz_script(l: &Luz, ganho: Vec3) -> Value {
    let m2 = MM * MM;
    let cor = |c: Vec3| separar(c * ganho);
    match l {
        Luz::Sol { direcao, meio_angulo, irradiancia } => {
            let (c, f) = cor(*irradiancia);
            json!({"tipo": "sol", "cor": c.to_array(), "potencia": f, "pos": [0., 0., 0.], "direcao": (-*direcao).to_array(), "meio_angulo": meio_angulo})
        }
        Luz::Ponto { pos, intensidade, raio } => {
            let (c, f) = cor(*intensidade);
            json!({"tipo": "ponto", "cor": c.to_array(), "potencia": f * m2 * 4. * PI, "pos": (*pos * MM).to_array(), "direcao": [0., 0., -1.], "raio": raio * MM})
        }
        Luz::Foco { pos, eixo, intensidade, raio, cos_dentro, cos_fora } => {
            let (c, f) = cor(*intensidade);
            let (dentro, fora) = (cos_dentro.acos(), cos_fora.acos().max(1e-3));
            json!({"tipo": "foco", "cor": c.to_array(), "potencia": f * m2 * 4. * PI, "pos": (*pos * MM).to_array(), "direcao": eixo.to_array(), "raio": raio * MM, "abertura": fora, "borda": (1. - dentro / fora).clamp(0., 1.)})
        }
        Luz::Area { centro, u, v, radiancia } => {
            let (c, f) = cor(*radiancia);
            let n = u.cross(*v);
            json!({"tipo": "area", "cor": c.to_array(), "potencia": f * PI * 4. * n.length() * m2, "pos": (*centro * MM).to_array(), "direcao": n.normalize_or(Vec3::NEG_Z).to_array(), "u": (*u * MM).to_array(), "v": (*v * MM).to_array()})
        }
    }
}

/// Os dados da cena como o script os lê. `quadros` vazio pede uma imagem só.
pub fn descricao(cena: &Cena, quadros: &[Quadro], o: &Opcoes) -> Value {
    let ganho = ganho_do_branco(o);
    let (lo, hi) = cena.caixa().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let raio = ((hi - lo).length() / 2.).max(1.);
    let chao = |tipo: &str, z: f32, cor: Vec3, rugosidade: f32| json!({"tipo": tipo, "z": z * MM, "lado": raio * 40. * MM, "centro": [(lo.x + hi.x) / 2. * MM, (lo.y + hi.y) / 2. * MM], "cor": cor.to_array(), "rugosidade": rugosidade});
    let movimentos = |q: &Quadro| -> Vec<Value> {
        cena.objetos.iter().enumerate().filter_map(|(i, ob)| q.movimentos.iter().find(|m| m.0 == ob.chave).map(|m| json!([i, matriz_script(&m.1)]))).collect()
    };
    json!({
        "glb": ARQUIVO_GLB, "ambiente": ARQUIVO_AMBIENTE, "saida": ARQUIVO_IMAGEM,
        "largura": o.largura, "altura": o.altura, "amostras": o.amostras, "rebatidas": o.rebatidas,
        "reducao_ruido": o.reducao_ruido, "exposicao": o.exposicao, "tom": o.tom, "usar_placa": o.usar_placa,
        "fundo": match cena.fundo {
            Fundo::Ambiente => json!({"tipo": "ambiente"}),
            Fundo::Transparente => json!({"tipo": "transparente"}),
            Fundo::Degrade(baixo, cima) => json!({"tipo": "degrade", "baixo": baixo, "cima": cima}),
        },
        "piso": match cena.piso {
            Piso::Nenhum => json!({"tipo": "nenhum"}),
            Piso::Sombra { z } => chao("sombra", z, Vec3::ONE, 1.),
            Piso::Liso { z, cor, rugosidade } => chao("liso", z, cor, rugosidade),
        },
        "camera": camera_script(cena, &cena.camera),
        "luzes": cena.luzes.iter().map(|l| luz_script(l, ganho)).collect::<Vec<_>>(),
        "objetos": cena.objetos.iter().map(|ob| matriz_script(&ob.posicao)).collect::<Vec<_>>(),
        "quadros": quadros.iter().map(|q| json!({"camera": camera_script(cena, &q.camera), "movimentos": movimentos(q)})).collect::<Vec<_>>()
    })
}

/// O script do Blender com os dados dentro, um campo por linha.
pub fn script(d: &Value) -> String {
    let campos: Vec<String> = d.as_object().into_iter().flatten().map(|(k, v)| format!("{}: {v}", json!(k))).collect();
    include_str!("render_blender.py").replacen("__CENA__", &format!("{{\n{}\n}}", campos.join(",\n")), 1)
}

/// Grava GLB, panorama e script na pasta, que passa a renderizar sozinha no Blender.
pub fn gravar(pasta: &Path, cena: &Cena, quadros: &[Quadro], o: &Opcoes, nome: &dyn Fn(u64) -> String) -> Result<(), String> {
    let modelo = glb(cena, o.largura as f32 / o.altura.max(1) as f32, nome)?;
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let por = |n: &str, b: &[u8]| std::fs::write(pasta.join(n), b).map_err(|e| format!("{n}: {e}"));
    por(ARQUIVO_GLB, &modelo)?;
    por(ARQUIVO_AMBIENTE, &hdr(&cena.ambiente, ganho_do_branco(o)))?;
    por(ARQUIVO_SCRIPT, script(&descricao(cena, quadros, o)).as_bytes())
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_render::Objeto;

    fn opcoes() -> Opcoes {
        Opcoes { largura: 1920, altura: 1080, amostras: 96, rebatidas: 6, reducao_ruido: true, exposicao: 0.5, branco: 6500., tom: "Filme", usar_placa: true }
    }

    /// Um triângulo no chão (normal para cima, vértices na ordem contrária), deslocado 100 mm em X e
    /// 50 mm em Z, com vidro, luzes de cada tipo e câmera olhando para +Y.
    fn cena() -> Cena {
        let m = Malha::nova(vec![Vec3::ZERO, Vec3::Y * 20., Vec3::X * 10.], vec![Vec3::Z; 3], vec![[0, 1, 2]]);
        let posicao = Affine3A::from_translation(Vec3::new(100., 0., 50.));
        let vidro = Material { cor: Vec3::splat(0.25), transparencia: 1., ior: 1.45, verniz: 0.5, ..Default::default() };
        let aceso = Material { emissao: Vec3::new(4., 2., 0.), ..Default::default() };
        Cena {
            objetos: vec![Objeto { malha: m.clone(), posicao, material: 0, chave: 7 }, Objeto { malha: m, posicao: Affine3A::IDENTITY, material: 1, chave: 9 }],
            materiais: vec![vidro, aceso],
            luzes: vec![
                Luz::Sol { direcao: Vec3::Z, meio_angulo: 0.01, irradiancia: Vec3::splat(2.5) },
                Luz::Ponto { pos: Vec3::Z * 1000., intensidade: Vec3::splat(1e6), raio: 10. },
                Luz::Foco { pos: Vec3::Z * 1000., eixo: Vec3::NEG_Z, intensidade: Vec3::splat(2e6), raio: 10., cos_dentro: 0.9, cos_fora: 0.8 },
                Luz::Area { centro: Vec3::Z * 500., u: Vec3::X * 100., v: Vec3::NEG_Y * 100., radiancia: Vec3::splat(3.) },
            ],
            piso: Piso::Sombra { z: 0. },
            fundo: Fundo::Degrade([1., 0., 0.], [0., 0., 1.]),
            camera: Camera::olhando(Vec3::new(0., -1000., 0.), Vec3::ZERO, Vec3::Z, 0.6),
            ..Default::default()
        }
    }

    fn json_do(b: &[u8]) -> (Value, Vec<u8>) {
        let (j, tam) = fenkra_pacote::glb::ler_json(b).unwrap();
        (j, b[b.len() - tam..].to_vec())
    }

    /// Metro e Y para cima: (100, 0, 50) mm vira (0,1; 0,05; 0) m. O vértice (0, 20, 0) mm vira
    /// (0; 0; −0,02). O índice sai com a volta trocada, para a frente acompanhar a normal.
    #[test]
    fn glb_tem_corpos_materiais_luzes_e_camera() {
        let c = cena();
        let (j, bin) = json_do(&glb(&c, 16. / 9., &|k| format!("corpo {k}")).unwrap());
        assert_eq!(j["buffers"][0]["byteLength"].as_u64().unwrap() as usize, bin.len());
        let nos = j["nodes"].as_array().unwrap();
        assert_eq!(nos.len(), 2 + 4 + 1);
        assert_eq!(nos[0]["name"], "corpo 7");
        assert_eq!((nos[0]["extras"]["fenkra_id"].as_str(), nos[1]["extras"]["fenkra_objeto"].as_u64()), (Some("7"), Some(1)));
        let f = |v: &Value| v.as_f64().unwrap();
        let m: Vec<f64> = nos[0]["matrix"].as_array().unwrap().iter().map(f).collect();
        let esperada = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0.1, 0.05, 0., 1.];
        assert!(m.iter().zip(esperada).all(|(a, b)| (a - b).abs() < 1e-6), "{m:?}");
        // dados binários do primeiro corpo
        let ler = |ac: usize, n: usize| {
            let v = &j["bufferViews"][j["accessors"][ac]["bufferView"].as_u64().unwrap() as usize];
            let o = v["byteOffset"].as_u64().unwrap() as usize;
            bin[o..o + n * 4].chunks_exact(4).map(|b| [b[0], b[1], b[2], b[3]]).collect::<Vec<_>>()
        };
        let p = &j["meshes"][0]["primitives"][0];
        let pos: Vec<f32> = ler(p["attributes"]["POSITION"].as_u64().unwrap() as usize, 9).into_iter().map(f32::from_le_bytes).collect();
        assert!((pos[5] + 0.02).abs() < 1e-7 && (pos[6] - 0.01).abs() < 1e-7, "{pos:?}");
        let ind: Vec<u32> = ler(p["indices"].as_u64().unwrap() as usize, 3).into_iter().map(u32::from_le_bytes).collect();
        assert_eq!(ind, [0, 2, 1]);
        // materiais: vidro com índice, verniz e a cor corrigida (√0,25 = 0,5); o aceso com força 4
        let e = &j["materials"][0]["extensions"];
        assert_eq!(f(&e["KHR_materials_transmission"]["transmissionFactor"]), 1.);
        assert!((f(&e["KHR_materials_ior"]["ior"]) - 1.45).abs() < 1e-6 && (f(&e["KHR_materials_clearcoat"]["clearcoatFactor"]) - 0.5).abs() < 1e-6);
        assert!((f(&j["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"][0]) - 0.5).abs() < 1e-6);
        assert_eq!(f(&j["materials"][1]["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"]), 4.);
        assert_eq!(f(&j["materials"][1]["emissiveFactor"][1]), 0.5);
        // luzes: 1e6 por ângulo sólido em mm² = 1 em m²; painel 0,2 × 0,2 m com radiância 3 = 0,12
        let l = j["extensions"]["KHR_lights_punctual"]["lights"].as_array().unwrap();
        assert_eq!(l.iter().map(|x| x["type"].as_str().unwrap()).collect::<Vec<_>>(), ["directional", "point", "spot", "spot"]);
        for (x, v) in l.iter().zip([2.5, 1., 2., 0.12]) {
            assert!((f(&x["intensity"]) - v).abs() < 1e-5, "{x}");
        }
        // toda luz aqui aponta para baixo: o eixo Z do nó (terceira coluna) é +Y no GLB
        for no in &nos[2..6] {
            assert!((f(&no["matrix"][9]) - 1.).abs() < 1e-6, "{no}");
        }
        // câmera em (0, −1000, 0) mm = (0, 0, 1) m, abertura vertical 0,6 rad
        let cam = &nos[6];
        assert!((f(&cam["matrix"][14]) - 1.).abs() < 1e-6 && (f(&cam["matrix"][10]) - 1.).abs() < 1e-6);
        assert!((f(&j["cameras"][0]["perspective"]["yfov"]) - 0.6).abs() < 1e-6);
        // toda extensão usada está declarada
        let usadas = j["extensionsUsed"].as_array().unwrap();
        for x in ["KHR_lights_punctual", "KHR_materials_clearcoat", "KHR_materials_emissive_strength", "KHR_materials_ior", "KHR_materials_transmission"] {
            assert!(usadas.iter().any(|u| u == x), "{x}");
        }
    }

    /// Textura de 100 mm num triângulo deitado: usa X e Y do mundo. O vértice (10, 0) deslocado 100 mm fica
    /// em u = 1,1; a imagem vai dentro do GLB em PNG.
    #[test]
    fn textura_vai_dentro_com_as_coordenadas() {
        let mut c = cena();
        c.materiais[0].textura = Some(Textura::de_rgba(2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]));
        let (j, bin) = json_do(&glb(&c, 1., &|_| "x".into()).unwrap());
        let v = &j["bufferViews"][j["images"][0]["bufferView"].as_u64().unwrap() as usize];
        let o = v["byteOffset"].as_u64().unwrap() as usize;
        assert_eq!(&bin[o + 1..o + 4], b"PNG");
        let a = &j["accessors"][j["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].as_u64().unwrap() as usize];
        let o = j["bufferViews"][a["bufferView"].as_u64().unwrap() as usize]["byteOffset"].as_u64().unwrap() as usize;
        let u: Vec<f32> = bin[o..o + 24].chunks_exact(8).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        assert!(u.iter().any(|x| (x - 1.1).abs() < 1e-5) && u.iter().filter(|x| (**x - 1.).abs() < 1e-5).count() == 2, "{u:?}");
        assert!(glb(&Cena::default(), 1., &|_| String::new()).is_err());
    }

    /// Potências do Blender: sol 2,5; ponto 4π × 1; foco 4π × 2; painel π × 3 × 0,04 m².
    #[test]
    fn script_descreve_a_cena() {
        let c = cena();
        let sobe = Quadro { camera: c.camera, movimentos: vec![(7, Affine3A::from_translation(Vec3::Z * 30.))] };
        let d = descricao(&c, &[sobe], &opcoes());
        let f = |v: &Value| v.as_f64().unwrap() as f32;
        for (l, v) in d["luzes"].as_array().unwrap().iter().zip([2.5, 4. * PI, 8. * PI, 0.12 * PI]) {
            assert!((f(&l["potencia"]) / v - 1.).abs() < 1e-3, "{l}");
        }
        assert!((f(&d["objetos"][0][3]) - 0.1).abs() < 1e-7 && (f(&d["objetos"][0][11]) - 0.05).abs() < 1e-7);
        // só o corpo 7 (objeto 0) se move, 0,03 m para cima
        let m = d["quadros"][0]["movimentos"].as_array().unwrap();
        assert!(m.len() == 1 && m[0][0] == 0 && (f(&m[0][1][11]) - 0.03).abs() < 1e-7);
        assert_eq!(d["fundo"]["tipo"], "degrade");
        assert_eq!(d["piso"]["tipo"], "sombra");
        // o texto do script guarda os mesmos dados, entre as três aspas
        let s = script(&d);
        let dentro = s.split("r\"\"\"").nth(1).unwrap().split("\"\"\"").next().unwrap();
        let volta: Value = serde_json::from_str(dentro).unwrap();
        assert_eq!(volta["amostras"], 96);
        assert_eq!(volta["quadros"].as_array().unwrap().len(), 1);
        for trecho in ["import bpy", "import_scene.gltf", "CYCLES", "is_shadow_catcher"] {
            assert!(s.contains(trecho), "{trecho}");
        }
    }

    /// Panorama: +Y fica a um quarto da largura e −Y a três quartos; o céu fica nas linhas de cima.
    /// 3,0 em RGBE: expoente 2 (130) e mantissa 3/4 × 256 = 192.
    #[test]
    fn panorama_na_orientacao_do_blender() {
        assert_eq!(rgbe(Vec3::splat(3.)), [192, 192, 192, 130]);
        assert_eq!(rgbe(Vec3::new(1., 0.5, 0.)), [128, 64, 0, 129]);
        assert_eq!(rgbe(Vec3::ZERO), [0; 4]);
        let b = hdr(&Ambiente::Ceu { chao: Vec3::X, horizonte: Vec3::X, zenite: Vec3::Z }, Vec3::ONE);
        let i = b.windows(12).position(|w| w == b"-Y 128 +X 25").unwrap() + 14;
        assert_eq!(b.len() - i, 256 * 128 * 4);
        assert!(b[i + 2] >= 127 && b[b.len() - 4] >= 128 && b[b.len() - 2] == 0);
        // azimute claro só em volta de +Y (90°): a coluna 6 de 8 vai de 90° a 135°; no Blender a conta
        // corre ao contrário e ela é a segunda
        let amb = Ambiente::imagem(8, 4, (0..32).map(|k| if k % 8 == 6 { Vec3::ONE } else { Vec3::ZERO }).collect(), 0.);
        let b = hdr(&amb, Vec3::ONE);
        let dados = &b[b.len() - 8 * 4 * 4..];
        assert_eq!((0..8).map(|x| dados[x * 4 + 3] > 0).collect::<Vec<_>>(), [false, true, false, false, false, false, false, false]);
    }

    #[test]
    fn grava_os_tres_arquivos() {
        let p = std::env::temp_dir().join(format!("fenkra_cycles_{}", std::process::id()));
        gravar(&p, &cena(), &[], &opcoes(), &|k| format!("peça \"{k}\"")).unwrap();
        for n in [ARQUIVO_GLB, ARQUIVO_AMBIENTE, ARQUIVO_SCRIPT] {
            assert!(std::fs::metadata(p.join(n)).unwrap().len() > 100, "{n}");
        }
        let _ = std::fs::remove_dir_all(&p);
    }
}
