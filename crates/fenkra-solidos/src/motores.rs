// SPDX-License-Identifier: LGPL-2.1-or-later
//! Motores de catálogo (B150): elétrico NEMA com face C ou com pés e motor de passo NEMA.
//!
//! **Convenção** (a dos fixadores): eixo em Z, face dianteira (ombro do eixo) em `z = 0`, carcaça
//! para `-Z` e eixo de saída para `+Z`. Nos motores com pés a base fica do lado `-Y`, a `D` do eixo.
//!
//! **O que é medida da norma** (campos da família, em duas fontes): furação, ressalto, eixo e altura
//! de eixo. **O que é simplificação nossa** e não está na família: o Ø e a forma da carcaça, a altura
//! do ressalto, o Ø dos furos dos pés e do motor de passo, o comprimento do eixo do motor de passo e a
//! espessura da base. O comprimento `L` da carcaça muda de fabricante para fabricante: a pessoa
//! escolhe na série ou digita.

use crate::biblioteca::{Familia, Tamanho};
use crate::fixadores::Montador;
use crate::pneumatica::plano_em;
use fenkra_core::*;

fn param(m: &mut Montador, fam: &Familia, t: &Tamanho, c: &str) -> Result<f64, String> {
    let v = t.valor(c).ok_or_else(|| format!("{} {}: falta '{c}'", fam.id, t.designacao))?;
    m.param(c, &v.to_string())?;
    Ok(v)
}

/// Motor NEMA de face C: carcaça cilíndrica, ressalto Ø `AK`, quatro furos `BF` no círculo `AJ`.
pub(crate) fn face_c(m: &mut Montador, fam: &Familia, t: &Tamanho, l: f64) -> Result<(), String> {
    let (alt, u, aj, ak, bf) = (param(m, fam, t, "D")?, param(m, fam, t, "U")?, param(m, fam, t, "AJ")?, param(m, fam, t, "AK")?, param(m, fam, t, "BF")?);
    param(m, fam, t, "NW")?;
    let carcaca = 1.9 * alt;
    // nas carcaças pequenas os furos ficam fora do ressalto (AJ > AK); da 182TC em diante, dentro dele
    if !(carcaca >= (aj + bf).max(ak) && (aj - ak).abs() > bf && aj > u + bf && ak > u && l > 2. * bf) {
        return Err(format!("{} {}: medidas incoerentes (furos dentro da carcaça, sem cortar a borda do ressalto nem o eixo, e L > 2 BF)", fam.id, t.designacao));
    }
    m.param("L", &l.to_string())?;
    m.param("carcaca", "1.9*D")?;
    m.param("ressalto", "4")?;
    m.param("eixo", "NW")?;
    let base = m.plano("Plano_traseiro", "-L")?;
    let frente = PlaneRef::Origin(OriginPlane::XY);
    m.prim("Carcaça", PrimKind::Cilindro, base, ["carcaca/2", "L", "0", "0"], BoolOp::Add)?;
    m.prim("Ressalto", PrimKind::Cilindro, frente.clone(), ["AK/2", "ressalto", "0", "0"], BoolOp::Add)?;
    m.prim("Eixo de saída", PrimKind::Cilindro, frente, ["U/2", "eixo", "0", "0"], BoolOp::Add)?;
    // quatro furos a 45 graus: 2 BF abaixo da face e atravessando o ressalto quando caem nele
    for (i, (sx, sy)) in [(1, 1), (-1, 1), (-1, -1), (1, -1)].into_iter().enumerate() {
        let (x, y) = (format!("{sx}*AJ*sqrt(2)/4"), format!("{sy}*AJ*sqrt(2)/4"));
        let p = plano_em(m, &format!("Plano_furo_{}", i + 1), &x, &y, "-2*BF")?;
        m.prim(&format!("Furo {}", i + 1), PrimKind::Cilindro, p, ["BF/2", "2*BF+ressalto+1", "0", "0"], BoolOp::Cut)?;
    }
    m.doc.props.material = "Aço".into();
    Ok(())
}

/// Motor NEMA com pés (carcaça T): furos a `±E` do eixo, o primeiro par a `BA` do ombro e o segundo
/// `F` atrás; a base fica a `D` abaixo do eixo.
pub(crate) fn com_pes(m: &mut Montador, fam: &Familia, t: &Tamanho, l: f64) -> Result<(), String> {
    let (alt, e, f) = (param(m, fam, t, "D")?, param(m, fam, t, "E")?, param(m, fam, t, "F")?);
    let (ba, u) = (param(m, fam, t, "BA")?, param(m, fam, t, "U")?);
    param(m, fam, t, "NW")?;
    let furo = alt / 10.;
    if !(e > furo && u < alt && l >= ba + f + 2. * furo) {
        return Err(format!("{} {}: a carcaça precisa de L ≥ {} mm para cobrir os pés", fam.id, t.designacao, ba + f + 2. * furo));
    }
    m.param("L", &l.to_string())?;
    m.param("carcaca", "1.8*D")?;
    m.param("furo", "D/10")?;
    m.param("base", "D/8")?;
    m.param("eixo", "NW")?;
    let tras = m.plano("Plano_traseiro", "-L")?;
    m.prim("Carcaça", PrimKind::Cilindro, tras, ["carcaca/2", "L", "0", "0"], BoolOp::Add)?;
    m.prim("Eixo de saída", PrimKind::Cilindro, PlaneRef::Origin(OriginPlane::XY), ["U/2", "eixo", "0", "0"], BoolOp::Add)?;
    let chapa = plano_em(m, "Plano_base", "0", "-D+base/2", "-BA-F-2*furo")?;
    m.prim("Base", PrimKind::Caixa, chapa, ["2*E+4*furo", "base", "F+4*furo", "0"], BoolOp::Add)?;
    let pescoco = plano_em(m, "Plano_pescoco", "0", "-D/2-D/4+base/2", "-BA-F-2*furo")?;
    m.prim("Apoio", PrimKind::Caixa, pescoco, ["D", "D/2-base/2", "F+4*furo", "0"], BoolOp::Add)?;
    // o plano XZ tem a normal em -Y: deslocar D - base - 1 começa o furo 1 mm acima da base
    let id = m.doc.add_offset_plane(PlaneRef::Origin(OriginPlane::XZ), "D-base-1");
    let r = m.doc.references.iter_mut().find(|r| r.id == id).ok_or("plano não criado")?;
    r.name = "Plano_furos_pes".into();
    r.visible = false;
    for (i, (x, z)) in [("E", "-BA"), ("-E", "-BA"), ("E", "-BA-F"), ("-E", "-BA-F")].into_iter().enumerate() {
        m.prim(&format!("Furo do pé {}", i + 1), PrimKind::Cilindro, PlaneRef::Datum(id), ["furo/2", "base+2", x, z], BoolOp::Cut)?;
    }
    m.doc.props.material = "Aço".into();
    Ok(())
}

/// Motor de passo NEMA: corpo quadrado `E × E × L`, ressalto Ø `P`, eixo Ø `U` e quatro furos no
/// quadrado de lado `S`.
pub(crate) fn passo(m: &mut Montador, fam: &Familia, t: &Tamanho, l: f64) -> Result<(), String> {
    let (e, s, p, u) = (param(m, fam, t, "E")?, param(m, fam, t, "S")?, param(m, fam, t, "P")?, param(m, fam, t, "U")?);
    let furo: f64 = if e > 50. { 5. } else { 3. };
    if !(e > s + furo && s * std::f64::consts::SQRT_2 > p + furo && p > u && l > 6.) {
        return Err(format!("{} {}: medidas incoerentes (furos dentro da face e fora do ressalto, P > U e L > 6)", fam.id, t.designacao));
    }
    m.param("L", &l.to_string())?;
    m.param("furo", &furo.to_string())?;
    m.param("ressalto", "2")?;
    m.param("eixo", "4*U")?;
    let tras = m.plano("Plano_traseiro", "-L")?;
    let frente = PlaneRef::Origin(OriginPlane::XY);
    m.prim("Corpo", PrimKind::Caixa, tras, ["E", "E", "L", "0"], BoolOp::Add)?;
    m.prim("Ressalto", PrimKind::Cilindro, frente.clone(), ["P/2", "ressalto", "0", "0"], BoolOp::Add)?;
    m.prim("Eixo de saída", PrimKind::Cilindro, frente, ["U/2", "eixo", "0", "0"], BoolOp::Add)?;
    for (i, (sx, sy)) in [(1, 1), (-1, 1), (-1, -1), (1, -1)].into_iter().enumerate() {
        let p = plano_em(m, &format!("Plano_furo_{}", i + 1), &format!("{sx}*S/2"), &format!("{sy}*S/2"), "-4.5")?;
        m.prim(&format!("Furo {}", i + 1), PrimKind::Cilindro, p, ["furo/2", "5.5", "0", "0"], BoolOp::Cut)?;
    }
    m.doc.props.material = "Aço".into();
    Ok(())
}

#[cfg(test)]
#[path = "motores_tests.rs"]
mod tests;
