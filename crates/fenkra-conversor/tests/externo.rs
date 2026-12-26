// SPDX-License-Identifier: LGPL-2.1-or-later
//! B212: conversor externo opcional. O programa de teste é um script que ignora a entrada e entrega um
//! STEP pronto: aqui se confere a chamada, o relatório e os erros, não a conversão.

use fenkra_conversor::externo::{self, Estado};
use fenkra_conversor::{Formato, ModeloNeutro, OpcoesExportar, OpcoesImportar, Registro, NOTAS};
use fenkra_kernel::Shape;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn escrever_script(pasta: &Path, nome: &str, windows: &str, unix: &str) -> PathBuf {
    if cfg!(windows) {
        let p = pasta.join(format!("{nome}.cmd"));
        std::fs::write(&p, windows).unwrap();
        p
    } else {
        let p = pasta.join(format!("{nome}.sh"));
        std::fs::write(&p, unix).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }
}

/// Pasta com as fichas, uma vez por processo: a variável de ambiente vale para todos os testes.
fn pasta() -> &'static PathBuf {
    static P: OnceLock<PathBuf> = OnceLock::new();
    P.get_or_init(|| {
        let p = std::env::temp_dir().join(format!("fenkra_teste_externo_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        // o STEP já convertido fica ao lado do script: o programa de teste só o entrega
        let pronto = p.join("pronto.step");
        if fenkra_kernel::AVAILABLE {
            let forma = Shape::box_tool([0.; 3], [1., 0., 0.], [0., 0., 1.], [30., 20., 10.]).unwrap();
            Registro::default().gravar(&ModeloNeutro::de_forma(Formato::Step, "Bloco", forma), &pronto, &OpcoesExportar::default()).unwrap();
        }
        let copia = escrever_script(&p, "copia", "@copy /y \"%~dp0pronto.step\" \"%~2\" >nul\r\n", "#!/bin/sh\ncp \"$(dirname \"$0\")/pronto.step\" \"$2\"\n");
        let falha = escrever_script(&p, "falha", "@echo versao nao aceita 1>&2\r\n@exit /b 3\r\n", "#!/bin/sh\necho versao nao aceita >&2\nexit 3\n");
        let ficha = |nome: &str, programa: &Path, le: &str| serde_json::json!({ "nome": nome, "programa": programa, "argumentos": ["{entrada}", "{saida}"], "le": [le], "saida": "step", "origem": "programa de teste", "limitacao": "sem cores" }).to_string();
        std::fs::write(p.join("a.json"), ficha("Copiador", &copia, "fechado1")).unwrap();
        std::fs::write(p.join("b.json"), ficha("Falhador", &falha, "fechado2")).unwrap();
        std::fs::write(p.join("c.json"), ficha("Sumido", &p.join("sumiu.exe"), "fechado3")).unwrap();
        std::fs::write(p.join("d.json"), "{ nao e json").unwrap();
        std::env::set_var(externo::VARIAVEL, &p);
        p
    })
}

fn arquivo(ext: &str) -> PathBuf {
    let a = pasta().join(format!("peça ç.{ext}"));
    std::fs::write(&a, b"\x01conteudo de formato fechado").unwrap();
    a
}

#[test]
fn fichas_mostram_a_situacao_de_cada_uma() {
    pasta();
    let v = externo::conversores();
    assert_eq!(v.len(), 4);
    assert!(matches!(v[0].estado, Estado::Pronto(_)));
    assert_eq!(v[2].estado, Estado::SemPrograma);
    assert!(v[3].ficha.is_none() && matches!(v[3].estado, Estado::Invalida(_)));
    // só quem está pronto entra no seletor
    assert_eq!(externo::extensoes(), ["fechado1", "fechado2"]);
}

#[test]
fn arquivo_fechado_entra_com_origem_e_limitacao_no_relatorio() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let a = arquivo("fechado1");
    let i = Registro::default().importar(&a, &OpcoesImportar::default()).unwrap();
    let r = &i.relatorio;
    // 30 x 20 x 10
    assert!((r.volume - 6000.).abs() < 1e-6, "{}", r.volume);
    assert_eq!(r.medidas().unwrap().map(|v| v.round()), [30., 20., 10.]);
    assert_eq!((r.arquivo.as_str(), r.provedor.as_str()), ("peça ç.fechado1", "Copiador (externo)"));
    assert_eq!(r.tamanho, std::fs::metadata(&a).unwrap().len());
    let n = r.avisos.iter().find(|n| n.args.iter().any(|t| t == "programa de teste")).unwrap();
    assert!(n.args.iter().any(|t| t == "sem cores"));
    assert!(r.avisos.iter().chain(&r.nao_carrega).all(|n| NOTAS.contains(&n.modelo.as_str())));
    assert_eq!(i.doc.name, "peça ç");
    // o documento guarda o mesmo relatório, e nenhum caminho da pasta temporária
    let selo = i.doc.origem.as_ref().unwrap();
    assert_eq!(selo.nome, "peça ç.fechado1");
    assert!(selo.relatorio.as_ref().unwrap().contains("Copiador (externo)"));
    assert!(!i.doc.to_json().contains("fenkra_externo_"));
}

#[test]
fn falha_do_programa_e_programa_ausente_dizem_o_que_houve() {
    pasta();
    let e = Registro::default().importar(&arquivo("fechado2"), &OpcoesImportar::default()).err().unwrap();
    assert!(e.to_string().contains("Falhador") && e.to_string().contains("versao nao aceita"), "{e}");
    let e = Registro::default().importar(&arquivo("fechado3"), &OpcoesImportar::default()).err().unwrap();
    assert!(e.to_string().contains("Sumido") && e.to_string().contains("não encontrado"), "{e}");
}

#[test]
fn sem_ficha_a_orientacao_continua_sendo_exportar_step() {
    pasta();
    let e = Registro::default().importar(&arquivo("fechado9"), &OpcoesImportar::default()).err().unwrap();
    assert!(e.to_string().contains("STEP AP214") && e.to_string().contains("conversor"), "{e}");
}
