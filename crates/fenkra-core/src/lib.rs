// SPDX-License-Identifier: LGPL-2.1-or-later
//! Núcleo do Fenkra.
//!
//! - [`expr`]: avaliador de expressões dos parâmetros (RF-PAR-002/003).
//! - [`doc`]: documento de peça com árvore fixa (Origem, Referências, Parâmetros,
//!   coletores de corpos, pastas) e linha de tempo de comandos (RF-ARV).
//!
//! Princípio de edição não destrutiva (RF-NUC-020): todo objeto tem um [`Id`] estável;
//! editar altera o objeto no lugar e as referências apontam para o `Id`, nunca para posições.

pub mod aba_unif;
pub mod alivio_serie;
pub mod bspline_grade;
pub mod cam;
pub mod camadas3d;
pub mod carbono;
pub mod torno;
pub mod campo_dados;
pub mod arvore_nivel;
pub mod arvore_soltura;
pub mod cena;
pub mod config;
pub mod config_cota;
pub mod configuracoes;
pub mod doc;
pub mod doc_dominio;
pub mod edicao_direta;
pub mod chapa_materiais;
pub mod estilo_chapa;
pub mod estudo;
pub mod estudo_fisica;
pub mod expr;
pub mod ferramental;
pub mod formato;
pub mod ligacao;
pub mod macros;
pub mod malha;
pub mod materiais;
pub mod laminado;
pub mod medida;
pub mod nomes;
pub mod param_medido;
pub mod parametros;
pub mod pasta_doc;
pub mod gdt;
pub mod pmi;
pub mod pmi_acabamento;
pub mod pmi_alvos;
pub mod pmi_baloes;
pub mod pmi_cotas;
pub mod pmi_feature;
pub mod pmi_leader;
pub mod pmi_infer;
pub mod pmi_snap;
pub mod polos;
pub mod preparo_impressao;
pub mod projecao;
pub mod vinculo;
pub mod qualidade;
pub mod regras;
pub mod regra_plastica;
pub mod recurso_plastico;
pub mod molde;
pub mod linhas_cfg;
pub mod render_cfg;
pub mod requisitos;
pub mod sketch;
pub mod spline;
pub mod sketch_conflito;
pub mod sketch_controle;
pub mod sketch_divide;
pub mod sketch_dominio;
pub mod sketch_elipse;
pub mod sketch_formas;
pub mod sketch_imagem;
pub mod sketch_origem;
pub mod sketch_padrao;
pub mod sketch_sobre;
pub mod sketch_transforma;
pub mod subd;
pub mod subd_ops;
pub mod subd_brep;
pub mod subd_blocos;
pub mod subd_fechar;
pub mod subd_sel;
pub mod subd_vinculo;
pub mod trabalho;

pub use chapa_materiais::{sheet_suggest, SHEET_MATERIALS};
pub use doc::*;
pub use ligacao::{Fixacao, Ligacao, PontaRef, TipoLigacao};
pub use campo_dados::DadosCampo;
pub use arvore_soltura::RecusaSoltura;
pub use edicao_direta::{DirectEdit, OpDireta};
pub use regras::{EstiloRegras, Origem};
pub use qualidade::{Polimento, PresetMalha, PresetStl, QualidadeMalha};
pub use sketch::SketchData;
pub use medida::{ElemMedida, Medida, ModoMedida, RefMedida};
