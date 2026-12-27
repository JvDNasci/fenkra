// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ponte Rust ⇄ C++ (cxx). Mantenha tipos simples: o C++ é só uma fachada sobre o OCCT.

#[cxx::bridge(namespace = "fenkra")]
pub mod bridge {
    /// Sistema de coordenadas de um plano de sketch.
    #[derive(Clone, Copy, Debug)]
    struct Frame {
        ox: f64,
        oy: f64,
        oz: f64,
        xx: f64,
        xy: f64,
        xz: f64,
        nx: f64,
        ny: f64,
        nz: f64,
    }

    /// Segmento 2D de um perfil. kind: 0 = linha (p1→p2), 1 = arco por 3 pontos (p1, p2 meio, p3),
    /// 2 = círculo (centro p1, raio x2).
    #[derive(Clone, Copy, Debug)]
    struct Seg {
        kind: u8,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x3: f64,
        y3: f64,
    }

    struct MeshData {
        /// xyz por vértice
        positions: Vec<f32>,
        normals: Vec<f32>,
        /// curvaturas principais (máxima, mínima) por vértice, em 1/mm
        curvature: Vec<f32>,
        indices: Vec<u32>,
        /// pares de pontos (segmentos de linha) das arestas
        edges: Vec<f32>,
        /// início (em `indices`) dos triângulos de cada face, na ordem das etiquetas
        face_ranges: Vec<u32>,
        /// início (em segmentos de `edges`) de cada aresta, na ordem do kernel
        edge_ranges: Vec<u32>,
        /// ponto médio (xyz) de cada aresta — assinatura para referência persistente
        edge_mids: Vec<f32>,
        edge_geom: Vec<f64>,
        /// 1 = aresta suave (tangência entre faces, ex.: fim de um raio); 0 = aresta viva
        edge_smooth: Vec<u8>,
        /// posição (xyz) de cada vértice
        vertices: Vec<f32>,
        /// as duas faces vizinhas de cada aresta (índices na ordem de `face_ranges`; u32::MAX = nenhuma)
        edge_faces: Vec<u32>,
        /// assinatura de cada face, 8 valores: tipo, nx, ny, nz, área, px, py, pz
        face_info: Vec<f64>,
    }

    /// Ocorrência de um produto dentro de uma montagem.
    struct XdeInst {
        product: u32,
        name: String,
        /// matriz 3x4 por linhas; vazia na gravação vale identidade
        m: Vec<f64>,
        /// rgba da ocorrência; vazio = sem cor própria
        rgba: Vec<f32>,
    }

    /// Definição de um produto: montagem (com `comps`) ou peça (com forma, lida à parte).
    struct XdeProduct {
        name: String,
        is_assembly: bool,
        rgba: Vec<f32>,
        layers: Vec<String>,
        /// faces com cor própria, na ordem de `TopExp::MapShapes`; `face_rgba` tem 4 valores por face
        face_ids: Vec<u32>,
        face_rgba: Vec<f32>,
        comps: Vec<XdeInst>,
    }

    struct XdeInfo {
        schema: String,
        units: String,
        roots: Vec<u32>,
        /// tipo de cada entidade que a leitura deixou para trás (só IGES)
        skipped: Vec<String>,
        dims: u32,
        tols: u32,
        datums: u32,
    }

    struct XdeReadOpts {
        colors: bool,
        names: bool,
        layers: bool,
        gdt: bool,
    }

    /// schema: 0 AP203, 1 AP214, 2 AP242. unit: 0 mm, 1 polegada, 2 metro.
    struct XdeWriteOpts {
        schema: u8,
        unit: u8,
        colors: bool,
        names: bool,
        layers: bool,
        gdt: bool,
    }

    /// unit: 0 mm, 1 polegada, 2 metro. brep: topologia (186/514) em vez de faces soltas (144).
    struct XdeIgesOpts {
        brep: bool,
        unit: u8,
        colors: bool,
        names: bool,
        layers: bool,
    }

    /// kind: 0 face inválida, 1 aresta livre, 2 face solta. `segs`: 6 números por segmento do traço.
    struct XdeDefect {
        kind: u8,
        index: u32,
        segs: Vec<f64>,
    }

    /// Uma anotação semântica do XCAF (B191). `kind`: 0 dimensão, 1 tolerância geométrica, 2 datum.
    /// `ty` é o enum do OCCT do tipo (`XCAFDimTolObjects_DimensionType` ou `..._GeomToleranceType`).
    /// `faces`/`faces2` são índices na ordem de `TopExp::MapShapes` do produto; vazios = o corpo todo.
    /// Datums vão antes na lista; `id` é o número do datum e `datums` lista os ids de uma tolerância.
    struct XdePmi {
        kind: u8,
        product: u32,
        name: String,
        ty: u32,
        value: f64,
        lower: f64,
        upper: f64,
        has_tol: bool,
        faces: Vec<u32>,
        faces2: Vec<u32>,
        zone: u32,
        mat: u32,
        zone_mod: u32,
        zone_val: f64,
        mods: Vec<u32>,
        datums: Vec<u32>,
        id: u32,
        position: u32,
        target: bool,
        target_type: u32,
        target_number: u32,
        target_length: f64,
        target_width: f64,
        /// PMI gráfico (B191): segmentos da apresentação, 6 números cada (x1 y1 z1 x2 y2 z2); vazio = sem
        /// apresentação. `kind` 3 é só gráfico (rótulo comum, sem faces nem semântica).
        prs: Vec<f64>,
        prs_name: String,
        /// plano da anotação: origem, normal e direção x (9 números); vazio = sem plano
        plane: Vec<f64>,
        /// ponto de ancoragem do texto (3 números); vazio = sem
        text_at: Vec<f64>,
    }

    /// Vista salva (B191): câmera e as anotações que aparecem nela. `shown` indexa as anotações na ordem
    /// em que entraram com `xde_pmi_add` (ou na ordem de `xde_pmi_read`, na leitura).
    struct XdeView {
        name: String,
        /// ponto de projeção (olho), direção de visada e direção para cima
        eye: [f64; 3],
        dir: [f64; 3],
        up: [f64; 3],
        ortho: bool,
        /// distância do olho ao plano de vista e tamanho da janela, em mm
        zoom: f64,
        width: f64,
        height: f64,
        shown: Vec<u32>,
    }

    unsafe extern "C++" {
        include!("kernel.h");

        type Shape;

        fn shape_clone(s: &Shape) -> UniquePtr<Shape>;
        fn shape_is_null(s: &Shape) -> bool;
        fn shape_empty() -> UniquePtr<Shape>;

        /// Perfil plano a partir de laços fechados; `loop_ends[i]` = índice final (exclusivo) do laço i.
        fn make_face(frame: &Frame, segs: &[Seg], loop_ends: &[u32]) -> Result<UniquePtr<Shape>>;
        /// Extrusão do perfil ao longo da normal do frame, de -back até +front. `roles` = papel de cada
        /// face do resultado: 0 tampa inicial, 1 tampa final, 2+i lateral da aresta i do perfil, -1 desconhecido.
        fn extrude(face: &Shape, dx: f64, dy: f64, dz: f64, front: f64, back: f64, roles: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn revolve(
            face: &Shape, ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, angle_deg: f64, start_deg: f64, roles: &mut Vec<i32>,
        ) -> Result<UniquePtr<Shape>>;
        /// op: 0 = unir, 1 = subtrair, 2 = interseção
        fn boolean(a: &Shape, b: &Shape, op: u8) -> Result<UniquePtr<Shape>>;
        /// B590: comum e corte do mesmo par com uma interseção só, num composto de dois (`parte_do_par`).
        fn dividir(a: &Shape, b: &Shape) -> Result<UniquePtr<Shape>>;
        fn parte_do_par(par: &Shape, i: u32) -> Result<UniquePtr<Shape>>;
        /// Interseção sem unificar as faces e sem mexer nas entradas; `copiar` trabalha numa cópia
        /// profunda das duas, para rodar em threads (B394).
        fn comum_medida(a: &Shape, b: &Shape, copiar: bool) -> Result<UniquePtr<Shape>>;
        /// Cópia profunda (topologia e geometria, sem a malha): nada dela é dividido com a original.
        fn copia_profunda(s: &Shape) -> UniquePtr<Shape>;
        /// Ferramenta de furo (sólido a subtrair) com eixo (o, d) entrando no material.
        fn hole_tool(
            ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64,
            diameter: f64, depth: f64, kind: u8, d2: f64, p2: f64,
        ) -> Result<UniquePtr<Shape>>;
        fn fillet_all(s: &Shape, radius: f64) -> Result<UniquePtr<Shape>>;
        fn chamfer_all(s: &Shape, dist: f64) -> Result<UniquePtr<Shape>>;
        fn compound(a: &Shape, b: &Shape) -> UniquePtr<Shape>;
        /// Versões com etiquetas: `tags` = dono de cada face de `a`; `out` = dono de cada face do
        /// resultado (-1 = face criada pela operação).
        /// `out_b` = índice da face da ferramenta `b` de onde vem cada face do resultado (-1 = nenhuma).
        fn boolean_t(a: &Shape, b: &Shape, op: u8, tags: &[i32], out: &mut Vec<i32>, out_b: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// B579: une a aba que contorna a chapa por costura das arestas, sem booleana (`boolean_t` com as mesmas etiquetas).
        fn costura_t(a: &Shape, b: &Shape, tol: f64, refaz: bool, tags: &[i32], out: &mut Vec<i32>, out_b: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn fillet_all_t(s: &Shape, r: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn fillet_sel_t(s: &Shape, r: f64, mids: &[f64], tol: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn chamfer_sel_t(s: &Shape, d: f64, mids: &[f64], tol: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// Ferramenta de rosca modelada (sulco helicoidal em V) a partir de `o`, ao longo de `d`.
        fn thread_tool(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, major_d: f64, pitch: f64, length: f64, angle_deg: f64)
            -> Result<UniquePtr<Shape>>;
        /// Extrusão do perfil na direção d até o plano (o, n), com comprimento máximo `len`.
        fn extrude_until(face: &Shape, dx: f64, dy: f64, dz: f64, len: f64, ox: f64, oy: f64, oz: f64, nx: f64, ny: f64, nz: f64)
            -> Result<UniquePtr<Shape>>;
        fn chamfer_all_t(s: &Shape, d: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;

        /// kind: 0 translação (dx,dy,dz), 1 rotação (o, d, graus), 2 espelho (o, normal), 3 escala (o, fator)
        fn transform_shape(s: &Shape, kind: u8, p: &[f64]) -> Result<UniquePtr<Shape>>;
        fn move_shape(s: &Shape, kind: u8, p: &[f64]) -> Result<UniquePtr<Shape>>;
        fn transform_t(s: &Shape, kind: u8, p: &[f64], tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// Varre o perfil (face) ao longo da polilinha `spine` (xyz…); modo 0 Frenet corrigido, 1 fixo, 2 Frenet.
        fn sweep_tool(face: &Shape, spine: &[f64], mode: u8) -> Result<UniquePtr<Shape>>;
        /// Multi-seções pelas faces do composto (na ordem).
        fn loft_tool(sections: &Shape, ruled: bool, closed: bool, alinhar: bool) -> Result<UniquePtr<Shape>>;
        /// 0 caixa, 1 cilindro, 2 esfera, 3 cone, 4 toro, 5 cunha, 6 prisma poligonal
        fn primitive(kind: u8, frame: &Frame, p: &[f64]) -> Result<UniquePtr<Shape>>;
        fn shell_t(s: &Shape, pts: &[f64], thickness: f64, outward: bool, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn shell_faces_t(s: &Shape, pts: &[f64], thickness: f64, outward: bool, fpts: &[f64], vals: &[f64], tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn draft_t(
            s: &Shape, pts: &[f64], dx: f64, dy: f64, dz: f64, angle_deg: f64, ox: f64, oy: f64, oz: f64, nx: f64, ny: f64, nz: f64,
            tags: &[i32], out: &mut Vec<i32>,
        ) -> Result<UniquePtr<Shape>>;
        /// Prismas das faces planas escolhidas, deslocados ao longo da normal externa (valor negativo = para dentro).
        fn faces_offset_tool(s: &Shape, pts: &[f64], value: f64) -> Result<UniquePtr<Shape>>;
        fn shape_valid(s: &Shape) -> bool;
        /// Filete variável com pontos de controle: raio inicial, final e pares (posição 0 a 1, raio).
        fn fillet_var_t(s: &Shape, r0: f64, r1: f64, ctrl: &[f64], smooth: bool, mids: &[f64], tol: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// Edição direta: apaga as faces e as vizinhas se estendem (cura).
        fn fillet_features(s: &Shape, mids: &[f64], r: f64, out: &mut Vec<f64>) -> Result<UniquePtr<Shape>>;
        fn defeature_t(s: &Shape, pts: &[f64], tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// Edição direta: desloca as faces pela distância ao longo da normal.
        fn face_offset_t(s: &Shape, pts: &[f64], value: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn extrude_taper(face: &Shape, dx: f64, dy: f64, dz: f64, len: f64, angle_deg: f64) -> Result<UniquePtr<Shape>>;
        /// Perfil de parede fina (espessura t centrada no contorno).
        fn thin_profile(face: &Shape, t: f64) -> Result<UniquePtr<Shape>>;
        /// Face engrossada a partir de segmentos (pares de pontos xyz) no plano de normal n.
        fn thick_segments(segs: &[f64], nx: f64, ny: f64, nz: f64, t: f64) -> Result<UniquePtr<Shape>>;
        /// modo 0 filete variável (r1→r2), 1 chanfro duas distâncias, 2 chanfro distância + ângulo
        fn edges_mode_t(s: &Shape, mode: u8, v1: f64, v2: f64, mids: &[f64], flips: &[u8], tol: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// [ox, oy, oz, dx, dy, dz, raio, h0, h1, interna]
        fn cylinder_at(s: &Shape, px: f64, py: f64, pz: f64) -> Result<Vec<f64>>;
        fn thread_tool_ext(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, major_d: f64, pitch: f64, length: f64, angle_deg: f64)
            -> Result<UniquePtr<Shape>>;
        /// Como as duas ferramentas de rosca, com a direção onde a hélice começa (ângulo 0); nula = padrão.
        fn thread_tool_x(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, major_d: f64, pitch: f64, length: f64, angle_deg: f64, xx: f64, xy: f64, xz: f64)
            -> Result<UniquePtr<Shape>>;
        fn thread_tool_ext_x(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, major_d: f64, pitch: f64, length: f64, angle_deg: f64, xx: f64, xy: f64, xz: f64)
            -> Result<UniquePtr<Shape>>;
        /// Cópia da face mais próxima do ponto.
        fn face_copy(s: &Shape, px: f64, py: f64, pz: f64) -> Result<UniquePtr<Shape>>;
        fn offset_surface(s: &Shape, d: f64) -> Result<UniquePtr<Shape>>;
        fn offset_surface_j(s: &Shape, d: f64, join: u8) -> Result<UniquePtr<Shape>>;
        /// Casco costurado da superfície, com a tolerância que o deslocamento e o engrossar usam (B518).
        fn shell_of(s: &Shape) -> Result<UniquePtr<Shape>>;
        /// Superfície que preenche o contorno das curvas (polilinhas; `ends` = fim de cada uma, em pontos).
        fn fill_surface(flat: &[f64], ends: &[u32]) -> Result<UniquePtr<Shape>>;
        fn fill_surface_x(flat: &[f64], ends: &[u32], orders: &[i32], weights: &[f64], support: &Shape, pts: &[f64], errs: &mut Vec<f64>) -> Result<UniquePtr<Shape>>;
        fn curve_shape(pts: &[f64]) -> Result<UniquePtr<Shape>>;
        fn bezier_faces(poles: &[f64]) -> Result<UniquePtr<Shape>>;
        /// Face B-spline: polos com u por fora e nós com repetição (`n + grau + 1` em cada direção).
        fn bspline_face(poles: &[f64], nu: u32, nv: u32, gu: u32, gv: u32, ku: &[f64], kv: &[f64]) -> Result<UniquePtr<Shape>>;
        fn sew_report(s: &Shape) -> Result<Vec<f64>>;
        fn clip_surface(s: &Shape, cutter: &Shape, px: f64, py: f64, pz: f64, extend: bool) -> Result<UniquePtr<Shape>>;
        fn edge_pts_at(s: &Shape, px: f64, py: f64, pz: f64) -> Result<Vec<f64>>;
        fn edge_curve_at(s: &Shape, px: f64, py: f64, pz: f64) -> Result<Vec<f64>>;
        fn edge_types(s: &Shape) -> Vec<u32>;
        fn edge_plane_pts(s: &Shape, px: f64, py: f64, pz: f64, ox: f64, oy: f64, oz: f64, nx: f64, ny: f64, nz: f64) -> Result<Vec<f64>>;
        fn free_edge_pts(s: &Shape, ends: &mut Vec<u32>) -> Result<Vec<f64>>;
        fn face_propagate(s: &Shape, px: f64, py: f64, pz: f64, prop: i32, complement: bool, counts: &mut Vec<u32>) -> Result<UniquePtr<Shape>>;
        fn extrude_curve(pts: &[f64], dx: f64, dy: f64, dz: f64, len: f64) -> Result<UniquePtr<Shape>>;
        fn revolve_curve(pts: &[f64], ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, angle_deg: f64) -> Result<UniquePtr<Shape>>;
        /// [qx, qy, qz, nx, ny, nz]: ponto mais próximo na forma e normal da face
        fn surface_near(s: &Shape, px: f64, py: f64, pz: f64) -> Result<Vec<f64>>;
        /// [área, tipo, nx, ny, nz, ox, oy, oz, raio]
        fn face_props(s: &Shape, px: f64, py: f64, pz: f64) -> Result<Vec<f64>>;
        fn extrude_to_next(face: &Shape, dx: f64, dy: f64, dz: f64, len: f64, body: &Shape) -> Result<UniquePtr<Shape>>;
        fn clip_until(tool: &Shape, cutter: &Shape, px: f64, py: f64, pz: f64, extend: bool) -> Result<UniquePtr<Shape>>;
        fn plane_face(ox: f64, oy: f64, oz: f64, nx: f64, ny: f64, nz: f64, half: f64) -> Result<UniquePtr<Shape>>;
        fn sphere_surface(cx: f64, cy: f64, cz: f64, r: f64) -> Result<UniquePtr<Shape>>;
        fn cylinder_surface(ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, r: f64, h0: f64, h1: f64) -> Result<UniquePtr<Shape>>;
        fn sweep_surface(profile: &[f64], spine: &[f64], mode: u8) -> Result<UniquePtr<Shape>>;
        fn loft_surface(flat: &[f64], ends: &[u32], ruled: bool, closed: bool, guide: &[f64]) -> Result<UniquePtr<Shape>>;
        /// Superfície que passa pela grade de `nu` × `nv` pontos (linha a linha).
        fn grid_surface(flat: &[f64], nu: u32, nv: u32) -> Result<UniquePtr<Shape>>;
        /// Amostras da junção de `a` com `b`, 7 números por amostra: x, y, z, folga, ângulo em graus e
        /// as curvaturas de cada lado na direção que atravessa a borda.
        fn connect_check(a: &Shape, b: &Shape, samples: u32, max_gap: f64) -> Result<Vec<f64>>;
        /// Distância com sinal de cada ponto até a forma: positiva do lado da normal.
        fn signed_distances(s: &Shape, flat: &[f64]) -> Result<Vec<f64>>;
        /// Isocurvas das faces: `n` por direção; `ends` marca o fim de cada uma, em pontos.
        fn iso_curves(s: &Shape, n: u32, ends: &mut Vec<u32>) -> Result<Vec<f64>>;
        fn sew_shapes(s: &Shape, tol: f64) -> Result<UniquePtr<Shape>>;
        fn heal_shape(s: &Shape, tol: f64) -> Result<UniquePtr<Shape>>;
        fn split_side(s: &Shape, tool: &Shape, keep_pos: bool, extend: bool) -> Result<UniquePtr<Shape>>;
        fn split_regions(s: &Shape, tool: &Shape, extend: bool) -> Result<UniquePtr<Shape>>;
        fn child_count(s: &Shape) -> u32;
        fn nth_child(s: &Shape, i: u32) -> Result<UniquePtr<Shape>>;
        fn nth_face(s: &Shape, i: u32) -> Result<UniquePtr<Shape>>;
        fn untrim_face(s: &Shape) -> Result<UniquePtr<Shape>>;
        fn extrapolate_face(s: &Shape, px: f64, py: f64, pz: f64, len: f64, cont: i32) -> Result<UniquePtr<Shape>>;
        fn boundary_pts(s: &Shape, ends: &mut Vec<u32>) -> Result<Vec<f64>>;
        fn section_pts(a: &Shape, b: &Shape, ends: &mut Vec<u32>) -> Result<Vec<f64>>;
        fn thicken(s: &Shape, t1: f64, t2: f64) -> Result<UniquePtr<Shape>>;
        /// Engrossar numa direção: prisma da superfície costurada, t1 no sentido e t2 no oposto (B536).
        fn thicken_dir(s: &Shape, dx: f64, dy: f64, dz: f64, t1: f64, t2: f64) -> Result<UniquePtr<Shape>>;
        /// Filete entre duas superfícies: corte mútuo, lados escolhidos, filete na junta (B517).
        fn corta_estendida(s: &Shape, outra: &Shape, pos: bool, qual: u8) -> Result<UniquePtr<Shape>>;
        fn costura_da_junta(a: &Shape, b: &Shape) -> Result<UniquePtr<Shape>>;
        fn surf_fillet(a: &Shape, b: &Shape, keep_a_pos: bool, keep_b_pos: bool, r: f64, r2: f64) -> Result<UniquePtr<Shape>>;
        fn close_surface(s: &Shape, tol: f64) -> Result<UniquePtr<Shape>>;
        fn volume_cells(s: &Shape, exclude: &[f64]) -> Result<UniquePtr<Shape>>;
        fn mesh_shape(tris: &[f64], solid: bool) -> Result<UniquePtr<Shape>>;
        // B211: B-rep ⇄ fluxo NURBS do 3DM (cpp/nurbs.inc; formato em fenkra-3dm/src/lib.rs)
        fn brep_de_fluxo(fluxo: &[f64], tolerancia: f64) -> Result<UniquePtr<Shape>>;
        fn fluxo_de_brep(s: &Shape) -> Result<Vec<f64>>;
        fn volume_preciso(s: &Shape, eps: f64) -> f64;
        fn mesh_hybrid(vertices: &[f64], facetas: &[u32], regioes: &[f64], lacos: &[i64], tol: f64, solid: bool) -> Result<UniquePtr<Shape>>;
        fn face_types(s: &Shape) -> Vec<u32>;
        fn is_solid(s: &Shape) -> bool;
        fn affinity(
            s: &Shape, ox: f64, oy: f64, oz: f64, xx: f64, xy: f64, xz: f64, nx: f64, ny: f64, nz: f64, fx: f64, fy: f64, fz: f64,
        ) -> Result<UniquePtr<Shape>>;
        fn to_brep(s: &Shape) -> Result<String>;
        fn hlr_project(
            s: &Shape, dx: f64, dy: f64, dz: f64, xx: f64, xy: f64, xz: f64, hidden: bool, ends: &mut Vec<u32>, kinds: &mut Vec<u8>,
        ) -> Result<Vec<f64>>;
        fn forma_para_bin(s: &Shape) -> Result<Vec<u8>>;
        fn forma_de_bin(dados: &[u8]) -> Result<UniquePtr<Shape>>;
        fn forma_mesma(a: &Shape, b: &Shape) -> bool;
        type HlrTrabalho;
        fn hlr_trabalho_novo(
            s: &Shape, dx: f64, dy: f64, dz: f64, xx: f64, xy: f64, xz: f64, hidden: bool, copiar: bool, poligonal: f64,
        ) -> Result<UniquePtr<HlrTrabalho>>;
        fn hlr_trabalho_rodar(t: Pin<&mut HlrTrabalho>);
        fn hlr_trabalho_resultado(t: &HlrTrabalho, ends: &mut Vec<u32>, kinds: &mut Vec<u8>) -> Result<Vec<f64>>;
        fn section_loops(s: &Shape, ox: f64, oy: f64, oz: f64, nx: f64, ny: f64, nz: f64, half: f64, ends: &mut Vec<u32>) -> Result<Vec<f64>>;
        fn offset_face(face: &Shape, d: f64) -> Result<UniquePtr<Shape>>;
        fn box_tool(
            ox: f64, oy: f64, oz: f64, xx: f64, xy: f64, xz: f64, zx: f64, zy: f64, zz: f64, lx: f64, ly: f64, lz: f64,
        ) -> Result<UniquePtr<Shape>>;
        fn section_edges(s: &Shape, ox: f64, oy: f64, oz: f64, nx: f64, ny: f64, nz: f64, half: f64, ends: &mut Vec<u32>) -> Result<Vec<f64>>;
        fn enchimento_de_fresta(peca: &Shape, corpo: &Shape, max: f64) -> Result<UniquePtr<Shape>>;
        fn enrola_dobra(s: &Shape, d: &[f64]) -> Result<UniquePtr<Shape>>;
        fn poly_prism(pts: &[f64], dx: f64, dy: f64, dz: f64) -> Result<UniquePtr<Shape>>;
        fn sm_flange(
            body: &Shape, px: f64, py: f64, pz: f64, t: f64, r: f64, angle_deg: f64, length: f64,
            off1: f64, off2: f64, flip: bool, flat: bool, k: f64, info: &mut Vec<f64>,
        ) -> Result<UniquePtr<Shape>>;
        fn sm_chain_sweep(face: &Shape, pts: &[f64], nx: f64, ny: f64, nz: f64) -> Result<UniquePtr<Shape>>;
        fn diag_fusao(a: &Shape, b: &Shape) -> String;
        fn revolve_until(face: &Shape, ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, alvo: &Shape, modo: u8) -> Result<UniquePtr<Shape>>;
        fn curva_ao_longo(v: &[f64], s: &[f64]) -> Result<Vec<f64>>;
        fn curva_projeta(v: &[f64], pts: &[f64]) -> Result<Vec<f64>>;
        fn curva_aparada(v: &[f64], ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64) -> Result<Vec<f64>>;
        fn curva_deslocada(v: &[f64], nx: f64, ny: f64, nz: f64, d: f64) -> Result<Vec<f64>>;
        fn face_curva(v: &[f64]) -> Result<UniquePtr<Shape>>;
        fn from_brep(text: &str) -> Result<UniquePtr<Shape>>;
        fn hole_tool_ext(
            ox: f64, oy: f64, oz: f64, dx: f64, dy: f64, dz: f64, diameter: f64, depth: f64,
            kind: u8, d2: f64, p2: f64, a3: f64, tip: f64, taper: f64, costura: f64,
        ) -> Result<UniquePtr<Shape>>;
        fn ray_hit(s: &Shape, px: f64, py: f64, pz: f64, dx: f64, dy: f64, dz: f64) -> Result<Vec<f64>>;
        fn ray_hits(s: &Shape, px: f64, py: f64, pz: f64, dx: f64, dy: f64, dz: f64) -> Result<Vec<f64>>;
        fn same_face(s: &Shape, ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64) -> Result<bool>;
        #[allow(clippy::too_many_arguments)]
        fn full_round_t(s: &Shape, mx: f64, my: f64, mz: f64, ax: f64, ay: f64, az: f64, cx: f64, cy: f64, cz: f64, width: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        fn face_face_fillet_t(
            s: &Shape, ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64, r: f64, tags: &[i32], out: &mut Vec<i32>,
        ) -> Result<UniquePtr<Shape>>;
        /// ADR 0156: esfera entre duas faces sem aresta comum. `lado`: 0 automático, 1 soma, 2 tira.
        #[allow(clippy::too_many_arguments)]
        fn filete_faces_t(
            s: &Shape, ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64, r: f64, lado: u8, tags: &[i32], out: &mut Vec<i32>, como: &mut Vec<i32>,
        ) -> Result<UniquePtr<Shape>>;
        fn filete_preparar_t(s: &Shape, minima: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// ADR 0165: une só as faces divididas no caminho do filete destas arestas.
        fn filete_unir_emendas_t(s: &Shape, mids: &[f64], tol: f64, tags: &[i32], out: &mut Vec<i32>) -> Result<UniquePtr<Shape>>;
        /// ADR 0165: 0 = o filete confere; os outros números são o defeito.
        fn filete_conferir_t(antes: &Shape, depois: &Shape, r0: f64, r1: f64, mids: &[f64], tol: f64, livre: bool) -> Result<i32>;

        /// Índice da face mais próxima do ponto (ordem de `face_ranges`); -1 se estiver além de `limit`.
        fn face_index(s: &Shape, px: f64, py: f64, pz: f64, limit: f64) -> Result<i32>;
        fn edges_through(s: &Shape, px: f64, py: f64, pz: f64, limit: f64) -> Result<Vec<u32>>;
        /// Topologia sem malha: assinatura das faces (8 por face), ponto médio das arestas (3) e faces vizinhas (2).
        fn topology(s: &Shape, face_info: &mut Vec<f64>, edge_mids: &mut Vec<f64>, edge_faces: &mut Vec<u32>) -> Result<()>;
        /// `angle`: desvio angular máximo entre normais vizinhas, em radianos.
        fn tessellate(s: &Shape, deflection: f64, angle: f64) -> Result<MeshData>;
        /// Malha só para a tela: sai de uma cópia, sem tocar na malha guardada na forma. `curv_tol` > 0
        /// divide as arestas internas onde a curvatura interpolada erra mais que essa fração.
        fn tessellate_view(s: &Shape, deflection: f64, angle: f64, curv_tol: f64, k_ref: f64) -> Result<MeshData>;
        /// Apaga a malha guardada nas faces da forma, inclusive as divididas com outras versões.
        fn discard_mesh(s: &Shape) -> Result<()>;
        /// Teto de fios do malhador; 0 volta ao padrão.
        fn set_mesh_threads(n: i32);
        /// Registra o endereço de uma bandeira de cancelamento (0 limpa) para a thread atual (B259).
        fn set_cancel_flag(p: usize);
        /// Limite de tempo da thread atual, em segundos a partir de agora; negativo limpa (B337).
        fn set_deadline(segundos: f64);
        /// Teto de fios em vigor.
        fn mesh_threads() -> i32;
        /// Booleana em vários fios, no pool do malhador.
        fn set_parallel_boolean(on: bool);
        fn parallel_boolean() -> bool;
        /// Algoritmo do malhador (só medição, B235): 0 padrão, 1 Delabella.
        fn set_mesh_algo(a: i32);
        fn mesh_algo() -> i32;
        /// Fios que o pool do OpenCASCADE tem agora; acompanha o teto na malha seguinte.
        fn mesh_pool_threads() -> i32;
        /// Cópia sem a triangulação.
        fn sem_malha(s: &Shape) -> UniquePtr<Shape>;
        /// [xmin, ymin, zmin, xmax, ymax, zmax]
        fn bounding_box(s: &Shape) -> Vec<f64>;
        /// A mesma caixa medida na geometria exata, sem a folga da malha nem das tolerâncias
        fn bounding_box_justa(s: &Shape) -> Vec<f64>;
        /// [volume, área, cx, cy, cz]
        fn mass_props(s: &Shape) -> Vec<f64>;
        /// [xx, yy, zz, xy, xz, yz, I1, I2, I3, eixo1 (3), eixo2 (3), eixo3 (3)]; vazio sem volume
        fn inertia_props(s: &Shape) -> Vec<f64>;
        fn count_faces(s: &Shape) -> u32;
        fn export_step(s: &Shape, path: &str) -> Result<()>;
        fn export_stl(s: &Shape, path: &str, deflection: f64, angle: f64) -> Result<()>;
        fn import_step(path: &str, info: &mut Vec<String>) -> Result<UniquePtr<Shape>>;
        type XdeDoc;
        fn xde_new() -> Result<UniquePtr<XdeDoc>>;
        fn xde_read(path: &str, o: &XdeReadOpts) -> Result<UniquePtr<XdeDoc>>;
        fn xde_read_iges(path: &str, o: &XdeReadOpts) -> Result<UniquePtr<XdeDoc>>;
        fn xde_info(d: &XdeDoc) -> XdeInfo;
        fn xde_products(d: &XdeDoc) -> Result<Vec<XdeProduct>>;
        fn xde_shape(d: &XdeDoc, i: u32) -> Result<UniquePtr<Shape>>;
        fn xde_add(d: Pin<&mut XdeDoc>, p: &XdeProduct, s: &Shape) -> Result<u32>;
        fn xde_add_component(d: Pin<&mut XdeDoc>, assembly: u32, c: &XdeInst) -> Result<()>;
        fn xde_write(d: Pin<&mut XdeDoc>, path: &str, o: &XdeWriteOpts) -> Result<()>;
        fn xde_pmi_add(d: Pin<&mut XdeDoc>, m: &XdePmi) -> Result<()>;
        fn xde_pmi_read(d: &XdeDoc) -> Result<Vec<XdePmi>>;
        fn xde_view_add(d: Pin<&mut XdeDoc>, v: &XdeView) -> Result<()>;
        fn xde_views_read(d: &XdeDoc) -> Result<Vec<XdeView>>;
        fn xde_write_iges(d: Pin<&mut XdeDoc>, path: &str, o: &XdeIgesOpts) -> Result<()>;
        /// `m`: matriz 3x4 por linhas
        fn xde_moved(s: &Shape, m: &[f64]) -> Result<UniquePtr<Shape>>;
        fn xde_solid_count(s: &Shape) -> u32;
        fn xde_solid_at(s: &Shape, i: u32) -> Result<UniquePtr<Shape>>;
        /// `stats`: ver `xde_heal` em cpp/xde.inc
        fn xde_heal(s: &Shape, level: u8, tol: f64, stats: &mut Vec<f64>) -> Result<UniquePtr<Shape>>;
        fn xde_defects(s: &Shape, limit: u32) -> Result<Vec<XdeDefect>>;
        fn occt_version() -> String;
    }
}
