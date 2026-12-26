// SPDX-License-Identifier: LGPL-2.1-or-later
//! B50: o papel da serra e da furadeira de cada item da lista de corte: as faces do perfil abertas
//! uma acima da outra, com os furos cotados desde a ponta inicial (cota de linha de base) e a partir
//! da borda de baixo de cada face. Os dados são os mesmos do arquivo para máquina (`st_dstv`).

use crate::st_dobra_corte::{Camada, Desenho};
use crate::st_dstv::PecaNc;

const TEXTO: f64 = 3.5;
/// Folga entre uma face e a seguinte, fora o espaço das cotas.
const VAO: f64 = 20.;
const PASSO_DA_COTA: f64 = 7.;

fn nome_da_face(c: char) -> &'static str {
    match c {
        'v' => "frente (v)",
        'o' => "topo (o)",
        'u' => "base (u)",
        'h' => "atrás (h)",
        _ => "face",
    }
}

fn mm(v: f64) -> String {
    format!("{:.1}", v).replace('.', ",")
}

/// Desenho de um item.
pub fn desenho_do_membro(p: &PecaNc) -> Desenho {
    let mut d = Desenho { titulo: format!("Item {} · {} · {} un · {} mm · {}", p.item, p.designacao, p.quantidade, mm(p.comprimento), p.material), ..Default::default() };
    let mut faces: Vec<char> = p.contornos.iter().map(|c| c.0).collect();
    for f in &p.furos {
        if !faces.contains(&f.face) {
            faces.push(f.face);
        }
    }
    if faces.is_empty() {
        faces.push('v');
    }
    let altura_nominal = p.dims.first().copied().unwrap_or(10.).max(1.);
    let mut topo = 0.;
    for face in faces {
        let contornos: Vec<&Vec<[f64; 2]>> = p.contornos.iter().filter(|c| c.0 == face).map(|c| &c.1).collect();
        let mut furos: Vec<_> = p.furos.iter().filter(|f| f.face == face).collect();
        furos.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        let altura = contornos.iter().flat_map(|c| c.iter()).map(|q| q[1]).chain(furos.iter().map(|f| f.y + f.diametro / 2.)).fold(0., f64::max);
        let altura = if altura > 0. { altura } else { altura_nominal };
        let base = topo - altura;
        d.texto(Camada::Cota, [0., topo + 3.], TEXTO, nome_da_face(face));
        if contornos.is_empty() {
            d.retangulo(Camada::Corte, 0., base, p.comprimento, topo);
        }
        for c in contornos {
            d.poli(Camada::Corte, c.iter().map(|q| [q[0], base + q[1]]).collect(), true);
        }
        for (k, f) in furos.iter().enumerate() {
            let (cx, cy, r) = (f.x, base + f.y, f.diametro / 2.);
            let circulo = (0..32).map(|i| std::f64::consts::TAU * i as f64 / 32.).map(|t| [cx + r * t.cos(), cy + r * t.sin()]).collect();
            d.poli(Camada::Corte, circulo, true);
            d.linha(Camada::Marcacao, [cx - r - 1., cy], [cx + r + 1., cy], false);
            // linha de base: cada cota um degrau abaixo da anterior, sempre desde a ponta inicial
            let nivel = base - PASSO_DA_COTA * (k + 1) as f64;
            d.linha(Camada::Cota, [cx, cy], [cx, nivel], false);
            d.linha(Camada::Cota, [0., nivel], [cx, nivel], false);
            d.texto(Camada::Cota, [cx + 2., nivel - TEXTO / 2.], TEXTO, format!("{} · y {} · Ø{}", mm(f.x), mm(f.y), mm(f.diametro)));
        }
        let nivel = base - PASSO_DA_COTA * (furos.len() + 1) as f64;
        d.linha(Camada::Cota, [0., base], [0., nivel], false);
        d.linha(Camada::Cota, [p.comprimento, base], [p.comprimento, nivel], false);
        d.linha(Camada::Cota, [0., nivel], [p.comprimento, nivel], false);
        d.texto(Camada::Cota, [p.comprimento / 2., nivel + 1.], TEXTO, mm(p.comprimento));
        topo = nivel - VAO;
    }
    let notas = std::iter::once(format!("cortes (graus): alma {} / {}, aba {} / {}", mm(p.cortes[0]), mm(p.cortes[1]), mm(p.cortes[2]), mm(p.cortes[3])))
        .chain(p.faltas.iter().map(|f| format!("não representado: {f}")));
    for (k, n) in notas.enumerate() {
        d.texto(Camada::Cota, [0., topo - PASSO_DA_COTA * k as f64], TEXTO, n);
    }
    d
}

/// Grava um DXF e um SVG por item. Devolve os arquivos gravados.
pub fn gravar(pecas: &[PecaNc], pasta: &std::path::Path) -> Result<Vec<std::path::PathBuf>, String> {
    if pecas.is_empty() {
        return Err("a peça não tem membros estruturais calculados".into());
    }
    std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
    let mut feitos = vec![];
    for p in pecas {
        let d = desenho_do_membro(p);
        for (ext, texto) in [("dxf", crate::st_dobra_saida::dxf(&d)), ("svg", crate::st_dobra_saida::svg(&d))] {
            let caminho = pasta.join(crate::st_dstv::nome_do_arquivo(p, ext));
            std::fs::write(&caminho, texto).map_err(|e| format!("{}: {e}", caminho.display()))?;
            feitos.push(caminho);
        }
    }
    Ok(feitos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::st_dstv::FuroDstv;

    #[test]
    fn furos_saem_cotados_desde_a_ponta_em_ordem() {
        let p = PecaNc {
            item: 2,
            designacao: "40x3".into(),
            material: "Aço".into(),
            quantidade: 4,
            kind: fenkra_core::SectionKind::TuboQuadrado,
            dims: vec![40., 3.],
            comprimento: 500.,
            kg_m: 0.,
            pintura_m: 0.,
            cortes: [0.; 4],
            furos: vec![FuroDstv { face: 'v', x: 450., y: 20., diametro: 9. }, FuroDstv { face: 'v', x: 30., y: 20., diametro: 9. }],
            contornos: vec![],
            entalhes: vec![],
            faltas: vec![],
            forma: fenkra_kernel::Shape::empty(),
            impede: None,
            dobrado: false,
        };
        let d = desenho_do_membro(&p);
        let cotas: Vec<&str> = d.rotulos.iter().filter(|r| r.texto.contains('Ø')).map(|r| r.texto.as_str()).collect();
        assert_eq!(cotas, ["30,0 · y 20,0 · Ø9,0", "450,0 · y 20,0 · Ø9,0"]);
        // face de 40: de -40 a 0, três degraus de cota de 7 mm abaixo
        assert!((d.caixa().0[1] - (-40. - 21. - VAO)).abs() < 1e-9 || d.caixa().0[1] < -61.);
    }
}
