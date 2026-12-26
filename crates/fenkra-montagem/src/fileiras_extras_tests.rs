// SPDX-License-Identifier: LGPL-2.1-or-later
//! Estágios, guias, estações, conferência e grupos (B621, ADR 0151).
use super::*;
use fenkra_core::HoleKind;

fn refaz(a: &mut Assembly, cache: &mut PartCache, dir: &Path) {
    let r = sincronizar(a, cache, Some(dir), publica());
    assert!(r.erros.is_empty(), "{r:?}");
}

/// Pele de 1,6 e reforço de 2,0 no cilindro de raio 500, com duas nervuras de mesa 20 × 2 por baixo, de
/// z = 90 a 110 e de 190 a 210. Uma linha de rebite embutido, passo pedido de 30.
fn com_nervuras(nome: &str, meia_reforco: f64) -> (PathBuf, Assembly, PartCache, [Id; 4], Id) {
    let dir = pasta(nome);
    let mut a = Assembly::new("Painel");
    let pele = por(&mut a, &dir, "pele.fkp", &painel(R, PELE, H, MEIA), Default::default());
    let reforco = por(&mut a, &dir, "reforco.fkp", &painel(R - PELE, REFORCO, H, meia_reforco), Default::default());
    let mesa = painel(R - PELE - REFORCO, 2., 20., MEIA);
    let n1 = por(&mut a, &dir, "nervura1.fkp", &mesa, Placement { origin: [0., 0., 90.], ..Default::default() });
    let n2 = por(&mut a, &dir, "nervura2.fkp", &mesa, Placement { origin: [0., 0., 190.], ..Default::default() });
    let mut cache = PartCache::default();
    let mut f = fileira(&a, &mut cache, &dir, pele, [R, 0., H / 2.], [(R * R - MEIA * MEIA).sqrt(), MEIA, H / 2.], "an426", "AN426-4");
    f.distancia = "12".into();
    f.divisao = Divisao::Passo { passo: "30".into(), centrar: true };
    (f.folga_ini, f.folga_fim) = ("20".into(), "20".into());
    f.estacoes = [n1, n2].map(|c| Estacao { alvo: AlvoEstacao::Peca(c), afastamento: "0".into() }).to_vec();
    let id = a.add_fileira(f);
    refaz(&mut a, &mut cache, &dir);
    (dir, a, cache, [pele, reforco, n1, n2], id)
}

/// Alturas esperadas à mão. Meio das mesas em 100 e 200; pontas em 20 e 280.
/// 20 a 100: 80/30 = 2,67, 3 vãos de 26,667. 100 a 200: 100/30 = 3,33, 4 vãos de 25. 200 a 280: como o primeiro.
fn alturas() -> Vec<f64> {
    let t = 80. / 3.;
    vec![20., 20. + t, 20. + 2. * t, 100., 125., 150., 175., 200., 200. + t, 200. + 2. * t, 280.]
}

fn zs(f: &Fileira) -> Vec<f64> {
    let mut v: Vec<f64> = f.pontos.iter().map(|p| p.p[2]).collect();
    v.sort_by(f64::total_cmp);
    v
}

fn iguais(a: &[f64], b: &[f64], tol: f64) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < tol), "{a:?} contra {b:?}");
}

#[test]
fn estacoes_na_chapa_curva_borda_na_peca_certa_e_troca_de_diametro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // o reforço termina em y = 195, 5 mm antes da pele
    let (dir, mut a, mut cache, [_, _, n1, _], id) = com_nervuras("estacoes", 195.);
    let f = a.fileira(id).unwrap().clone();
    iguais(&zs(&f), &alturas(), 0.01);
    // todos a 12 mm de arco da borda da pele
    let t = (MEIA / R).asin() - 12. / R;
    assert!(f.pontos.iter().all(|p| (p.p[0] - R * t.cos()).abs() < 1e-4 && (p.p[1] - R * t.sin()).abs() < 1e-4));
    // nas estações a pilha é 1,6 + 2 + 2 = 5,6, e L ≥ 5,6 + 4,7625 = 10,3625: 11,112; fora delas 3,6 e 9,525
    for p in &f.pontos {
        let (pega, l) = if p.estacao.is_some() { (5.6, 11.112) } else { (3.6, 9.525) };
        assert!((p.pega() - pega).abs() < 1e-6 && p.comprimento == l, "{p:?}");
    }
    assert_eq!(f.pontos.iter().filter(|p| p.estacao == Some(0)).map(|p| p.trechos.last().unwrap().comp).collect::<Vec<_>>(), vec![n1]);

    // borda no reforço: na face de fora dele (raio 498,4) a borda está em asen(195/498,4) = 0,401992 rad, e o
    // furo em asen(0,4) − 12/500 = 0,387517: 498,4 × 0,014475 = 7,21 mm, menos que 2,5 × 3,175 = 7,94.
    // Na pele são 12 mm, e ela não é acusada. As nervuras vão até y = 200 e também passam
    let borda: Vec<&Aviso> = f.avisos.iter().filter(|x| x.texto.contains("mm da borda")).collect();
    assert!(borda.len() == 1 && borda[0].texto.starts_with("reforco: 11 prendedores a 7.21 mm da borda; a regra prática pede 7.94 mm"), "{:?}", f.avisos);
    assert_eq!(borda[0].pontos.len(), 11);

    // trocar o diâmetro: mesmas posições, furos e prendedores novos
    furar(&mut a, &dir, &mut cache);
    let tab = |cache: &mut PartCache, n: &str| hole_table(&cache.get(&dir.join(n), true).unwrap().doc);
    assert!(tab(&mut cache, "pele.fkp").iter().all(|h| h.diameter == 3.226));
    a.fileira_mut(id).unwrap().tamanho = "AN426-5".into();
    refaz(&mut a, &mut cache, &dir);
    furar(&mut a, &dir, &mut cache);
    let g = a.fileira(id).unwrap().clone();
    iguais(&zs(&g), &alturas(), 0.01);
    assert!(g.pontos.iter().all(|p| (p.corpo - 3.969).abs() < 1e-3 && p.furo > 3.969));
    for (n, quantos) in [("pele.fkp", 11), ("reforco.fkp", 11), ("nervura1.fkp", 1), ("nervura2.fkp", 1)] {
        let t = tab(&mut cache, n);
        assert!(t.len() == quantos && t.iter().all(|h| h.diameter == g.pontos[0].furo), "{n}: {t:?}");
    }
    for p in &g.pecas {
        let Some(NodeKind::Part { path }) = a.node(p.id).map(|n| n.kind.clone()) else { panic!() };
        assert!(path.contains("AN426-5"), "{path}");
    }

    // a nervura anda 10 mm: a estação vai atrás
    a.node_mut(n1).unwrap().placement.origin[2] = 100.;
    refaz(&mut a, &mut cache, &dir);
    assert!(zs(a.fileira(id).unwrap()).iter().any(|z| (z - 110.).abs() < 0.01), "{:?}", zs(a.fileira(id).unwrap()));
    // apagar a nervura tira a estação
    a.delete(n1);
    refaz(&mut a, &mut cache, &dir);
    assert_eq!(a.fileira(id).unwrap().estacoes.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn piloto_numa_peca_e_final_na_outra() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, [pele, reforco], id) = caso_do_aceite("piloto");
    a.fileira_mut(id).unwrap().definir_estagio(reforco, Estagio::Piloto);
    refaz(&mut a, &mut cache, &dir);
    furar(&mut a, &dir, &mut cache);
    confere(&a.fileira(id).unwrap().eixos(&a).unwrap(), &esperado(), 1e-4);
    let tab = |cache: &mut PartCache, n: &str| hole_table(&cache.get(&dir.join(n), true).unwrap().doc);
    // sugestão do programa: 0,75 × 3,175 = 2,38, arredondado a 2,4
    assert!(tab(&mut cache, "reforco.fkp").iter().all(|h| h.diameter == 2.4 && h.forma == FormaFuro::Reto));
    assert!(tab(&mut cache, "pele.fkp").iter().all(|h| h.diameter == 3.226 && h.forma == FormaFuro::Escareado));
    // a pele também, com medida própria: sem escareado
    let f = a.fileira_mut(id).unwrap();
    f.definir_estagio(pele, Estagio::Piloto);
    f.piloto = "2.5".into();
    refaz(&mut a, &mut cache, &dir);
    furar(&mut a, &dir, &mut cache);
    for n in ["pele.fkp", "reforco.fkp"] {
        let t = tab(&mut cache, n);
        assert!(t.len() == 27 && t.iter().all(|h| h.diameter == 2.5 && h.forma == FormaFuro::Reto), "{n}");
        confere(&t.iter().map(|h| (h.pos, h.dir)).collect::<Vec<_>>().iter().map(|(p, d)| if n == "pele.fkp" { (*p, *d) } else { (soma(*p, *d, -PELE), *d) }).collect::<Vec<_>>(), &esperado(), 1e-4);
    }
    // piloto maior que o furo: erro que diz o limite
    a.fileira_mut(id).unwrap().piloto = "4".into();
    let r = sincronizar(&mut a, &mut cache, Some(&dir), publica());
    assert!(r.erros.len() == 1 && r.erros[0].contains("menor que o furo final, de 3.226 mm"), "{r:?}");
    // de volta ao final
    let f = a.fileira_mut(id).unwrap();
    f.estagio_pecas.clear();
    f.piloto.clear();
    refaz(&mut a, &mut cache, &dir);
    assert!(a.fileira(id).unwrap().furos_da_peca(&a, pele).iter().all(|h| matches!(h.kind, HoleKind::Escareado { .. })));
    let _ = std::fs::remove_dir_all(&dir);
}

fn guia_em(a: &Assembly, cache: &mut PartCache, dir: &Path, comp: Id, p: V3) -> Guia {
    let Some(NodeKind::Part { path }) = a.node(comp).map(|n| n.kind.clone()) else { panic!() };
    Guia::Arestas(vec![(p, releitura::viva_da_aresta(cache.get(&dir.join(path), true).unwrap(), p))])
}

#[test]
fn entre_duas_bordas_e_com_outra_guia() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // chapa curva: de borda a borda são 2 × 500 × asen(0,4) = 411,517 de arco. Com 12 de cada lado e três
    // linhas, a do meio cai em 205,758: o plano y = 0
    let (dir, mut a, mut cache, [pele, _], id) = caso_do_aceite("bordas");
    let oposta = guia_em(&a, &mut cache, &dir, pele, [(R * R - MEIA * MEIA).sqrt(), -MEIA, H / 2.]);
    let f = a.fileira_mut(id).unwrap();
    (f.linhas, f.alternada) = ("3".into(), false);
    f.divisao = Divisao::Quantidade { n: "3".into() };
    f.segunda = Some(SegundaBorda { guia: oposta, distancia: "12".into() });
    refaz(&mut a, &mut cache, &dir);
    let f = a.fileira(id).unwrap();
    assert_eq!(f.pontos.len(), 9, "{:?}", f.avisos);
    let y = R * ((MEIA / R).asin() - 12. / R).sin();
    for p in &f.pontos {
        assert!((p.p[1] - [y, 0., -y][p.linha as usize]).abs() < 1e-3, "{p:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);

    // chapa plana de 200 × 60 com a borda x = 0 como segunda guia, a 8 mm
    let dir = pasta("guias");
    let mut a = Assembly::new("Guias");
    let c = por(&mut a, &dir, "chapa.fkp", &chapa(200., 60., 2.), Default::default());
    let mut cache = PartCache::default();
    let mut f = fileira(&a, &mut cache, &dir, c, [100., 30., 2.], [100., 0., 2.], "an470", "AN470-4");
    f.distancia = "10".into();
    f.divisao = Divisao::Quantidade { n: "3".into() };
    (f.folga_ini, f.folga_fim) = ("20".into(), "20".into());
    f.guias_extras = vec![GuiaExtra { guia: guia_em(&a, &mut cache, &dir, c, [0., 30., 2.]), distancia: "8".into(), outro_lado: false }];
    let id = a.add_fileira(f);
    refaz(&mut a, &mut cache, &dir);
    let f = a.fileira(id).unwrap();
    let da = |l: u16, k: usize| {
        let mut v: Vec<f64> = f.pontos.iter().filter(|p| p.linha == l).map(|p| p.p[k]).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    iguais(&da(0, 0), &[20., 100., 180.], 1e-6);
    iguais(&da(0, 1), &[10.; 3], 1e-6);
    // a chave da segunda guia começa em 50: mudar as linhas da primeira não a renumera
    iguais(&da(LINHAS_POR_GUIA, 0), &[8.; 3], 1e-6);
    iguais(&da(LINHAS_POR_GUIA, 1), &[20., 30., 40.], 1e-6);
    assert_eq!((rotulo(0, 0), rotulo(LINHAS_POR_GUIA + 1, 4)), ("1.01".to_string(), "G2-2.05".to_string()));
    // as bordas distam 60: 40 + 40 não cabem, e o aviso diz isso
    let oposta = guia_em(&a, &mut cache, &dir, c, [100., 60., 2.]);
    let f = a.fileira_mut(id).unwrap();
    f.distancia = "40".into();
    f.segunda = Some(SegundaBorda { guia: oposta, distancia: "40".into() });
    refaz(&mut a, &mut cache, &dir);
    let f = a.fileira(id).unwrap();
    assert!(f.avisos.iter().any(|x| x.texto == "3 prendedores sem largura entre as duas bordas"), "{:?}", f.avisos);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn colisao_e_ferramenta_dizem_a_peca_e_o_prendedor() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = pasta("acesso");
    let mut a = Assembly::new("Acesso");
    let c = por(&mut a, &dir, "chapa.fkp", &chapa(200., 60., 2.), Default::default());
    // alma de 2 mm por baixo da chapa, de x = 94 a 96: a 4 mm do rebite de x = 100
    let alma = por(&mut a, &dir, "alma.fkp", &chapa(2., 60., 30.), Placement { origin: [94., 0., -30.], ..Default::default() });
    let mut cache = PartCache::default();
    let mut f = fileira(&a, &mut cache, &dir, c, [100., 30., 2.], [100., 0., 2.], "an470", "AN470-4");
    f.distancia = "10".into();
    f.divisao = Divisao::Quantidade { n: "5".into() };
    (f.folga_ini, f.folga_fim) = ("20".into(), "20".into());
    f.acesso = Some(Acesso { diametro: "12".into(), altura: "20".into(), cabeca: true, ponta: true });
    let id = a.add_fileira(f);
    refaz(&mut a, &mut cache, &dir);
    let erros = |a: &Assembly| a.fileira(id).unwrap().avisos.iter().filter(|x| x.erro).cloned().collect::<Vec<_>>();
    // raio 6 passa dos 4 mm; o rebite, de raio 1,59, não encosta
    let e = erros(&a);
    assert_eq!(e, vec![Aviso { erro: true, texto: "alma: 1 prendedor sem espaço para a ferramenta do lado da ponta".into(), pontos: vec![(0, 2)] }]);
    // ferramenta de 7 mm cabe
    a.fileira_mut(id).unwrap().acesso.as_mut().unwrap().diametro = "7".into();
    refaz(&mut a, &mut cache, &dir);
    assert!(erros(&a).is_empty(), "{:?}", erros(&a));
    // alma a 1 mm do eixo: agora a ponta do rebite bate nela
    a.node_mut(alma).unwrap().placement.origin[0] = 97.;
    refaz(&mut a, &mut cache, &dir);
    assert!(erros(&a).iter().any(|x| x.texto == "alma: 1 prendedor batendo nesta peça do lado da ponta" && x.pontos == vec![(0, 2)]), "{:?}", erros(&a));
    // comprimento preso maior que o necessário: pega 2, L ≥ 6,7625, basta 7,938
    a.fileira_mut(id).unwrap().comprimento = Some(12.7);
    refaz(&mut a, &mut cache, &dir);
    assert!(a.fileira(id).unwrap().avisos.iter().any(|x| !x.erro && x.texto == "5 prendedores com comprimento longo: para esta espessura basta L 7.938"), "{:?}", a.fileira(id).unwrap().avisos);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editar_por_grupo_leva_furo_e_prendedor() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (dir, mut a, mut cache, _, id) = com_nervuras("grupos", MEIA);
    let f = a.fileira_mut(id).unwrap();
    f.definir_grupo(AlvoGrupo::Estacao(0), AcaoGrupo::Faz(Acao::Pular));
    f.definir_grupo(AlvoGrupo::Trecho(1), AcaoGrupo::Faz(Acao::Trocar { familia: "an470".into(), tamanho: "AN470-5".into() }));
    refaz(&mut a, &mut cache, &dir);
    furar(&mut a, &dir, &mut cache);
    let f = a.fileira(id).unwrap().clone();
    // sem o de z = 100; os três entre as nervuras (125, 150 e 175) mudam de tipo
    assert_eq!((f.pontos.len(), f.vagas.len(), f.pecas.len()), (10, 1, 10));
    let mut t: Vec<f64> = f.pontos.iter().filter(|p| p.tamanho == "AN470-5").map(|p| p.p[2]).collect();
    t.sort_by(f64::total_cmp);
    iguais(&t, &[125., 150., 175.], 0.01);
    let tab = hole_table(&cache.get(&dir.join("pele.fkp"), true).unwrap().doc);
    assert_eq!((tab.len(), tab.iter().filter(|h| h.diameter == 4.029).count()), (10, 3));
    // passo próprio de 20 no trecho do meio: 100/20 = 5 vãos, 4 prendedores dentro; o resto fica
    a.fileira_mut(id).unwrap().definir_grupo(AlvoGrupo::Trecho(1), AcaoGrupo::Passo("20".into()));
    refaz(&mut a, &mut cache, &dir);
    let f = a.fileira(id).unwrap();
    assert_eq!((f.pontos.len(), f.pontos.iter().filter(|p| p.tamanho == "AN470-5").count()), (11, 4));
    // salvar e abrir devolve tudo
    assert_eq!(Assembly::from_json(&a.to_json()).unwrap(), a);
    // tirar os grupos volta à regra
    a.fileira_mut(id).unwrap().grupos.clear();
    refaz(&mut a, &mut cache, &dir);
    iguais(&zs(a.fileira(id).unwrap()), &alturas(), 0.01);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn divisao_com_estacoes_a_mao() {
    let sem = |_: u16| Ok(None);
    let s = |v: &[estacoes::Lugar]| v.iter().map(|l| l.s).collect::<Vec<_>>();
    // guia de 300, pontas em 20 e 280, um par a 8 mm do eixo em 100: 72/30 pede 3 vãos de 24; o par fica com
    // o meio livre; 172/30 pede 6 vãos de 28,667
    let r = estacoes::com_estacoes(300., false, 20., 20., 30., &[(92., 0, 16.), (108., 0, 16.)], &sem).unwrap();
    let k = 172. / 6.;
    iguais(&s(&r.pontos), &[20., 44., 68., 92., 108., 108. + k, 108. + 2. * k, 108. + 3. * k, 108. + 4. * k, 108. + 5. * k, 280.], 1e-9);
    // a linha alternada não põe nada em cima da alma
    assert!(r.meios.len() == 9 && r.meios.iter().all(|m| (m.s - 100.).abs() > 8.));
    assert_eq!((r.pontos[1].trecho, r.pontos[5].trecho, r.pontos[3].estacao), (0, 1, Some(0)));
    // estação a 5 mm da ponta: a ponta cede, porque 5 é menos que meio passo
    let r = estacoes::com_estacoes(300., false, 20., 20., 30., &[(25., 0, 0.)], &sem).unwrap();
    assert!((r.pontos[0].s - 25.).abs() < 1e-9 && r.pontos.len() == 10 && r.pontos[1].trecho == 1, "{:?}", s(&r.pontos));
    // laço de 100 com uma estação em 10: 4 vãos de 25
    let r = estacoes::com_estacoes(100., true, 0., 0., 30., &[(10., 0, 0.)], &sem).unwrap();
    iguais(&s(&r.pontos), &[10., 35., 60., 85.], 1e-9);
}

/// O kernel devolve a aresta para todo ponto a menos de 1e-7 rad dela: 5e-5 mm no raio 500. O caminho chega
/// onde a conta manda, na borda do painel e na costura do tubo, e continua acabando fora da face.
#[test]
fn caminho_termina_junto_da_borda_e_da_costura() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let face = |d: &Document| {
        let forma = fenkra_solidos::final_shape(d).unwrap().face_copy([R, 0., H / 2.]).unwrap();
        let sinal = forma.surface_near([R, 0., H / 2.]).unwrap().1[0].signum();
        Face { forma, sinal }
    };
    let em = |ang: f64| [R * ang.cos(), R * ang.sin(), H / 2.];
    let confere = |f: &Face, alvo: f64, perto: &[f64]| {
        for (s, ini) in [(1., alvo - 0.02), (-1., alvo + 0.02)] {
            for d in perto {
                let Ok((q, n)) = f.perto(em(ini)) else { panic!() };
                let m = [-s * ini.sin(), s * ini.cos(), 0.];
                let fim = andar(f, q, n, m, 0.02 * R + d).unwrap().unwrap_or_else(|| panic!("saiu da face a {d:e} de {alvo}")).0;
                assert!(norm(sub(fim, em(ini + s * (0.02 + d / R)))) < 2e-7, "{d:e}: {fim:?}");
            }
        }
    };
    // costura do cilindro, no eixo X, e a emenda do outro lado, onde não há aresta
    let tubo = face(&tubo(R, PELE, H));
    for alvo in [0., PI] {
        confere(&tubo, alvo, &[-1e-3, -4e-5, -1e-6, 0., 1e-6, 4e-5, 1e-3]);
    }
    // painel: a borda fica em asen(0,4)
    let p = face(&painel(R, PELE, H, MEIA));
    let borda = (MEIA / R).asin();
    let (q, n) = p.perto(em(borda - 0.02)).unwrap();
    let m = [-(borda - 0.02).sin(), (borda - 0.02).cos(), 0.];
    for d in [-1e-3, -6e-5, -4e-5, -1e-5, -1e-6] {
        let fim = andar(&p, q, n, m, 0.02 * R + d).unwrap().expect("antes da borda").0;
        assert!(norm(sub(fim, em(borda + d / R))) < 2e-7, "{d:e}: {fim:?}");
    }
    assert!(andar(&p, q, n, m, 0.02 * R + 0.01).unwrap().is_none(), "passou da borda");
}
