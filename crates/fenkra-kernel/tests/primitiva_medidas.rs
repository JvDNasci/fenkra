// SPDX-License-Identifier: LGPL-2.1-or-later
//! Medida de topo das primitivas: zero vale (cone com ponta), negativa é erro e não vira zero.

use fenkra_kernel::*;

const F: Frame = Frame { origin: [0., 0., 0.], x: [1., 0., 0.], normal: [0., 0., 1.] };

#[test]
fn cone_com_ponta_vale_e_topo_negativo_da_erro() {
    if !AVAILABLE {
        return;
    }
    let v = Shape::primitive(3, &F, &[10., 0., 30.]).unwrap().mass().volume;
    assert!((v - std::f64::consts::PI * 100. * 30. / 3.).abs() < 1e-6 * v, "{v}");
    let e = Shape::primitive(3, &F, &[10., -2., 30.]).err().expect("raio negativo não pode passar");
    assert!(e.0.contains("não pode ser negativa"), "{}", e.0);
}

#[test]
fn cunha_com_topo_negativo_da_erro() {
    if !AVAILABLE {
        return;
    }
    let v = Shape::primitive(5, &F, &[20., 10., 30., 0.]).unwrap().mass().volume;
    assert!((v - 3000.).abs() < 1e-6, "{v}");
    assert!(Shape::primitive(5, &F, &[20., 10., 30., -1.]).is_err());
}
