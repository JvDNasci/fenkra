// SPDX-License-Identifier: LGPL-2.1-or-later
// Conferência do filete (ADR 0165). Parte de fenkra-kernel, incluída por kernel.cpp depois de filete.inc.
//
// - `filete_conferir_t`: compara a peça antes e depois de um filete e diz o que está errado. Só olha as
//   faces que mudaram, então custa pouco perto do filete.
// - `filete_unir_emendas_t`: une só as faces divididas no caminho do filete (mesma superfície dos dois lados
//   de uma aresta). Com a emenda chegando ao canto, o kernel fecha a ponta com um remendo de forma livre no
//   lugar de prolongar o filete até a face da ponta, e o volume sai errado sem erro nenhum.

#include <gp_Cone.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <limits>

namespace fenkra {
namespace {

// O que a conferência acha. Os números vão para o Rust (`filete_camadas::Defeito`).
enum : int32_t { kFileteBom = 0, kFileteAberto = 1, kFileteInvalido = 2, kFileteIgual = 3, kFileteVolume = 4, kFileteRaio = 5, kFileteTangencia = 6, kFileteSobra = 7 };

// A face olha para fora da superfície (1) ou para dentro (-1), contada pela posição da superfície.
int lado_da_face(const TopoDS_Face& f, const gp_Ax3& p) { return (p.Direct() ? 1 : -1) * (f.Orientation() == TopAbs_REVERSED ? -1 : 1); }

bool mesmo_eixo(const gp_Ax1& a, const gp_Ax1& b) {
    return a.Direction().IsParallel(b.Direction(), 1e-6) && gp_Lin(a).Distance(b.Location()) < 1e-5;
}

// 1: as duas faces estão na mesma superfície e olham para o mesmo lado; -1: mesma superfície, lados
// opostos; 0: superfícies diferentes.
int mesma_superficie(const TopoDS_Face& fa, const TopoDS_Face& fb) {
    const BRepAdaptor_Surface a(fa, Standard_False), b(fb, Standard_False);
    if (a.GetType() != b.GetType()) return 0;
    const double tol = 1e-5;
    switch (a.GetType()) {
        case GeomAbs_Plane: {
            const gp_Pln p = a.Plane(), q = b.Plane();
            if (!p.Axis().Direction().IsParallel(q.Axis().Direction(), 1e-6) || p.Distance(q.Location()) > tol) return 0;
            const int alinhado = p.Axis().Direction().Dot(q.Axis().Direction()) > 0 ? 1 : -1;
            return lado_da_face(fa, p.Position()) * lado_da_face(fb, q.Position()) * alinhado;
        }
        case GeomAbs_Cylinder: {
            const gp_Cylinder p = a.Cylinder(), q = b.Cylinder();
            if (std::abs(p.Radius() - q.Radius()) > tol || !mesmo_eixo(p.Axis(), q.Axis())) return 0;
            return lado_da_face(fa, p.Position()) * lado_da_face(fb, q.Position());
        }
        case GeomAbs_Cone: {
            const gp_Cone p = a.Cone(), q = b.Cone();
            if (std::abs(std::abs(p.SemiAngle()) - std::abs(q.SemiAngle())) > 1e-6 || !mesmo_eixo(p.Axis(), q.Axis())) return 0;
            if (p.Apex().Distance(q.Apex()) > 1e-4) return 0;
            return lado_da_face(fa, p.Position()) * lado_da_face(fb, q.Position());
        }
        case GeomAbs_Sphere: {
            const gp_Sphere p = a.Sphere(), q = b.Sphere();
            if (std::abs(p.Radius() - q.Radius()) > tol || p.Location().Distance(q.Location()) > tol) return 0;
            return lado_da_face(fa, p.Position()) * lado_da_face(fb, q.Position());
        }
        case GeomAbs_Torus: {
            const gp_Torus p = a.Torus(), q = b.Torus();
            if (std::abs(p.MajorRadius() - q.MajorRadius()) > tol || std::abs(p.MinorRadius() - q.MinorRadius()) > tol) return 0;
            if (!mesmo_eixo(p.Axis(), q.Axis()) || p.Location().Distance(q.Location()) > tol) return 0;
            return lado_da_face(fa, p.Position()) * lado_da_face(fb, q.Position());
        }
        default: {
            // forma livre: a operação aproveita a mesma superfície
            TopLoc_Location la, lb;
            const Handle(Geom_Surface) sa = BRep_Tool::Surface(fa, la), sb = BRep_Tool::Surface(fb, lb);
            if (sa != sb || !(la == lb)) return 0;
            return fa.Orientation() == fb.Orientation() ? 1 : -1;
        }
    }
}

// Pontos (u, v) de uma grade que caem dentro da face.
std::vector<gp_Pnt2d> pontos_da_face(const TopoDS_Face& f) {
    double u0, u1, v0, v1;
    BRepTools::UVBounds(f, u0, u1, v0, v1);
    BRepTopAdaptor_FClass2d dentro(f, 1e-7);
    std::vector<gp_Pnt2d> v;
    const int n = 5;
    for (int i = 0; i < n; ++i)
        for (int j = 0; j < n; ++j) {
            const gp_Pnt2d p(u0 + (u1 - u0) * (i + 0.47) / n, v0 + (v1 - v0) * (j + 0.53) / n);
            if (dentro.Perform(p) == TopAbs_IN) v.push_back(p);
        }
    return v;
}

// A superfície é a de uma esfera de raio `r` que rola? Toda superfície assim tem, em cada ponto, uma das
// curvaturas principais igual a 1/r. Na forma livre o kernel aproxima a superfície a 1e-4 mm: medidas em
// cilindros cruzados, as curvaturas saem a até 1,2% de 1/r, e as de um remendo de canto erram 11% na metade
// dos pontos. O limite fica em 2%, com uma folga para raio pequeno, em sete de cada dez pontos.
bool rola_com_raio(const TopoDS_Face& f, double r) {
    const BRepAdaptor_Surface s(f, Standard_False);
    const double tol = std::max(1e-3 * r, 1e-6);
    switch (s.GetType()) {
        case GeomAbs_Plane:
        case GeomAbs_Cone: return false;
        case GeomAbs_Cylinder: return std::abs(s.Cylinder().Radius() - r) <= tol;
        case GeomAbs_Sphere: return std::abs(s.Sphere().Radius() - r) <= tol;
        case GeomAbs_Torus: return std::abs(s.Torus().MinorRadius() - r) <= tol;
        default: break;
    }
    const Handle(Geom_Surface) g = BRep_Tool::Surface(f);
    const double folga = 0.02 + 0.002 / r;
    int medidos = 0, bons = 0;
    for (const gp_Pnt2d& p : pontos_da_face(f)) {
        GeomLProp_SLProps sl(g, p.X(), p.Y(), 2, 1e-9);
        if (!sl.IsCurvatureDefined()) continue;
        ++medidos;
        const double a = std::abs(std::abs(sl.MaxCurvature()) * r - 1), b = std::abs(std::abs(sl.MinCurvature()) * r - 1);
        if (std::min(a, b) <= folga) ++bons;
    }
    return 10 * bons >= 7 * medidos;
}

// A face de forma livre está em cima de alguma das superfícies de origem? A união de faces pode trocar o
// objeto da superfície sem trocar a forma.
bool em_cima_de(const TopoDS_Face& f, const std::vector<TopoDS_Face>& origem) {
    const std::vector<gp_Pnt2d> pts = pontos_da_face(f);
    if (pts.empty()) return false;
    const Handle(Geom_Surface) g = BRep_Tool::Surface(f);
    for (const TopoDS_Face& o : origem) {
        const Handle(Geom_Surface) so = BRep_Tool::Surface(o);
        bool todos = true;
        for (size_t i = 0; i < pts.size() && todos; i += std::max<size_t>(1, pts.size() / 4)) {
            GeomAPI_ProjectPointOnSurf pr(g->Value(pts[i].X(), pts[i].Y()), so);
            todos = pr.NbPoints() > 0 && pr.LowerDistance() < 1e-4;
        }
        if (todos) return true;
    }
    return false;
}

// Normal que sai do material no ponto da aresta de parâmetro `t`, e o (u, v) dele na face.
bool normal_na_aresta(const TopoDS_Edge& e, const TopoDS_Face& f, double t, gp_Pnt2d& uv, gp_Dir& n) {
    double a, b;
    const Handle(Geom2d_Curve) pc = BRep_Tool::CurveOnSurface(e, f, a, b);
    if (pc.IsNull()) return false;
    uv = pc->Value(std::min(std::max(t, a), b));
    gp_Pnt p;
    gp_Vec v;
    BRepGProp_Face(f).Normal(uv.X(), uv.Y(), p, v);
    if (v.Magnitude() < 1e-12) return false;
    n = gp_Dir(v);
    return true;
}

double maior_curvatura(const TopoDS_Face& f, const gp_Pnt2d& uv) {
    if (BRepAdaptor_Surface(f, Standard_False).GetType() == GeomAbs_Plane) return 0;
    GeomLProp_SLProps sl(BRep_Tool::Surface(f), uv.X(), uv.Y(), 2, 1e-9);
    if (!sl.IsCurvatureDefined()) return std::numeric_limits<double>::infinity();
    return std::max(std::abs(sl.MaxCurvature()), std::abs(sl.MinCurvature()));
}

// Arestas que o kernel arredonda para estes pontos médios: as escolhidas e as que seguem tangentes.
std::vector<TopoDS_Edge> cadeia_do_filete(const TopoDS_Shape& s, rust::Slice<const double> mids, double tol) {
    std::vector<TopoDS_Edge> v;
    if (mids.size() < 3) return v;
    TopTools_IndexedMapOfShape edges;
    TopExp::MapShapes(s, TopAbs_EDGE, edges);
    std::vector<gp_Pnt> meio(edges.Extent() + 1);
    std::vector<char> usa(edges.Extent() + 1, 0);
    for (int i = 1; i <= edges.Extent(); ++i) {
        const TopoDS_Edge& e = TopoDS::Edge(edges(i));
        if (BRep_Tool::Degenerated(e)) continue;
        const BRepAdaptor_Curve c(e);
        meio[i] = c.Value((c.FirstParameter() + c.LastParameter()) / 2);
        usa[i] = 1;
    }
    BRepFilletAPI_MakeFillet mk(s);
    for (size_t k = 0; k + 2 < mids.size(); k += 3) {
        const gp_Pnt ref(mids[k], mids[k + 1], mids[k + 2]);
        int melhor = 0;
        double bd = tol;
        for (int i = 1; i <= edges.Extent(); ++i)
            if (usa[i] && meio[i].Distance(ref) <= bd) {
                bd = meio[i].Distance(ref);
                melhor = i;
            }
        if (melhor == 0) continue;
        const TopoDS_Edge& e = TopoDS::Edge(edges(melhor));
        if (mk.Contour(e) == 0) mk.Add(1.0, e);
        // sem contorno (faces já tangentes), fica a própria aresta
        if (mk.Contour(e) == 0) v.push_back(e);
    }
    for (int i = 1; i <= mk.NbContours(); ++i)
        for (int j = 1; j <= mk.NbEdges(i); ++j) v.push_back(mk.Edge(i, j));
    return v;
}

// Cada aresta tem de ser percorrida uma vez em cada sentido: o que sobra é um buraco no casco.
bool casco_fechado(const TopoDS_Shape& s) {
    TopTools_IndexedMapOfShape m;
    std::vector<int> soma(1, 0);
    for (TopExp_Explorer f(s, TopAbs_FACE); f.More(); f.Next())
        for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
            if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) continue;
            const int i = m.Add(e.Current());
            if (i >= static_cast<int>(soma.size())) soma.resize(i + 1, 0);
            if (e.Current().Orientation() == TopAbs_FORWARD) ++soma[i];
            else if (e.Current().Orientation() == TopAbs_REVERSED) --soma[i];
        }
    return std::all_of(soma.begin(), soma.end(), [](int x) { return x == 0; });
}

// Uma ponta de aresta da cadeia num canto da peça: qual aresta, qual ponta e a direção que sai do canto.
struct Ponta {
    int aresta = 0;
    bool fim = false;
    gp_Dir sai;
};

// O canto da peça onde a cadeia passa ou termina.
struct CantoDaPeca {
    std::vector<Ponta> pontas;
    int vivas = 0;       // arestas de verdade que chegam aqui, sem contar as emendas
    bool suave = false;  // alguma delas liga faces tangentes
    // Com mais de um filete, quatro arestas ou uma aresta suave, a forma do canto não é única e o kernel
    // fecha com um remendo. Fora disso o filete só se prolonga até a face da ponta, e remendo é erro.
    bool aceita_remendo() const { return pontas.size() >= 2 || vivas >= 4 || suave; }
};

// Peça de antes, com a cadeia do filete e os cantos dela.
struct Entorno {
    std::vector<TopoDS_Edge> cadeia;
    TopTools_IndexedDataMapOfShapeListOfShape e2f, v2e, v2f;
    TopTools_IndexedMapOfShape vertices;  // os da cadeia, na ordem de `cantos`
    std::vector<CantoDaPeca> cantos;

    std::vector<TopoDS_Face> faces_de(const TopTools_IndexedDataMapOfShapeListOfShape& m, const TopoDS_Shape& x) const {
        std::vector<TopoDS_Face> v;
        if (m.Contains(x))
            for (const TopoDS_Shape& f : m.FindFromKey(x)) v.push_back(TopoDS::Face(f));
        return v;
    }
};

void montar_entorno(const TopoDS_Shape& s, std::vector<TopoDS_Edge> cadeia, Entorno& en) {
    en.cadeia = std::move(cadeia);
    if (en.cadeia.empty()) return;
    TopExp::MapShapesAndUniqueAncestors(s, TopAbs_EDGE, TopAbs_FACE, en.e2f);
    TopExp::MapShapesAndUniqueAncestors(s, TopAbs_VERTEX, TopAbs_EDGE, en.v2e);
    TopExp::MapShapesAndUniqueAncestors(s, TopAbs_VERTEX, TopAbs_FACE, en.v2f);
    for (size_t i = 0; i < en.cadeia.size(); ++i) {
        const TopoDS_Edge& e = en.cadeia[i];
        const BRepAdaptor_Curve c(e);
        for (const bool fim : {false, true}) {
            const TopoDS_Vertex v = fim ? TopExp::LastVertex(e) : TopExp::FirstVertex(e);
            if (v.IsNull()) continue;
            const int k = en.vertices.Add(v);
            if (k > static_cast<int>(en.cantos.size())) en.cantos.resize(k);
            gp_Pnt p;
            gp_Vec d;
            c.D1(fim ? c.LastParameter() : c.FirstParameter(), p, d);
            if (d.Magnitude() < 1e-12) continue;
            Ponta q;
            q.aresta = static_cast<int>(i);
            q.fim = fim;
            q.sai = gp_Dir(fim ? d.Reversed() : d);
            en.cantos[k - 1].pontas.push_back(q);
        }
    }
    for (int k = 1; k <= en.vertices.Extent(); ++k) {
        CantoDaPeca& canto = en.cantos[k - 1];
        for (const TopoDS_Shape& x : en.v2e.FindFromKey(en.vertices(k))) {
            const TopoDS_Edge& e = TopoDS::Edge(x);
            const std::vector<TopoDS_Face> f = en.faces_de(en.e2f, e);
            if (BRep_Tool::Degenerated(e) || f.size() != 2 || mesma_superficie(f[0], f[1]) == 1) continue;
            ++canto.vivas;
            const BRepAdaptor_Curve c(e);
            const double meio = (c.FirstParameter() + c.LastParameter()) / 2;
            gp_Pnt2d uv;
            gp_Dir a, b;
            if (normal_na_aresta(e, f[0], meio, uv, a) && normal_na_aresta(e, f[1], meio, uv, b) && a.Angle(b) < 2 * M_PI / 180) canto.suave = true;
        }
    }
}

// Quanto o volume pode ter mudado (com sinal: soma é positivo) e, quando dá, o valor exato.
struct ContaDoFilete {
    bool tem = false, exata = false;
    double lo = 0, hi = 0;           // faixa aceita
    double lo_q = 0, hi_q = 0;       // idem, com outra face no caminho: até o quadrado r·T entre os contatos
    double valor = 0, tamanho = 0;   // soma com sinal e soma dos módulos
    double comprimento = 0;
    std::vector<TopoDS_Face> conhecidas;  // laterais e pontas: só elas mudam num filete sem nada no caminho
};

// Conta local do filete. No plano normal à aresta, com 2β o giro entre as normais das duas faces, o contato
// fica a T = r·tan β da aresta e a área entre o canto e o arco é r²(tan β − β); a 90° é r²(1 − π/4).
//
// - Aresta reta entre planos que termina num plano: a conta é exata. A ponta inclinada muda o comprimento
//   medido no centro de gravidade da seção.
// - Aresta ou face curva, de curvatura k: com x = k·max(r, T), o arco da esfera cresce ou encolhe por
//   1/(1 ∓ x) e a área, por até o cubo disso. Esse é o tamanho da faixa.
// - Ponta com mais de um filete ou inclinada: o comprimento ganha ou perde até o alcance de T naquele canto.
ContaDoFilete conta_do_filete(const Entorno& en, double r0, double r1) {
    const double inf = std::numeric_limits<double>::infinity();
    ContaDoFilete r;
    if (en.cadeia.empty() || !(r1 > 0)) return r;
    r.exata = r1 - r0 <= 1e-9 * r1;
    const bool constante = r.exata;
    for (size_t i = 0; i < en.cadeia.size(); ++i) {
        const TopoDS_Edge& e = en.cadeia[i];
        const std::vector<TopoDS_Face> f = en.faces_de(en.e2f, e);
        if (f.size() != 2) return r;
        r.conhecidas.push_back(f[0]);
        r.conhecidas.push_back(f[1]);
        TopAbs_Orientation ori = TopAbs_FORWARD;
        for (TopExp_Explorer x(f[0], TopAbs_EDGE); x.More(); x.Next())
            if (x.Current().IsSame(e)) ori = x.Current().Orientation();
        const BRepAdaptor_Curve c(e);
        const bool planos = BRepAdaptor_Surface(f[0], Standard_False).GetType() == GeomAbs_Plane && BRepAdaptor_Surface(f[1], Standard_False).GetType() == GeomAbs_Plane;
        const bool reta = c.GetType() == GeomAbs_Line;
        const int n = reta && planos ? 1 : 8;
        const double t0 = c.FirstParameter(), dt = (c.LastParameter() - t0) / n;
        double L = 0, lo = 0, hi = 0, area = 0, T = 0, quadrado = 0;
        int sinal = 0;
        gp_Vec g(0, 0, 0);  // da aresta ao centro de gravidade da seção (só na conta exata)
        for (int k = 0; k < n; ++k) {
            const double t = t0 + dt * (k + 0.5);
            gp_Pnt p;
            gp_Vec d1, d2;
            c.D2(t, p, d1, d2);
            gp_Pnt2d ua, ub;
            gp_Dir na, nb;
            if (d1.Magnitude() < 1e-12 || !normal_na_aresta(e, f[0], t, ua, na) || !normal_na_aresta(e, f[1], t, ub, nb)) return r;
            gp_Vec u = d1.Normalized();
            if (ori == TopAbs_REVERSED) u.Reverse();
            const double beta = na.Angle(nb) / 2, ds = d1.Magnitude() * std::abs(dt);
            // a face fica à esquerda da aresta: se a outra normal aponta para dentro dela, o canto é interno
            const int s = gp_Vec(nb).Dot(gp_Vec(na).Crossed(u)) > 0 ? 1 : -1;
            if (sinal != 0 && s != sinal && beta > 0.02) return r;  // a aresta troca de lado no meio: sem conta
            if (sinal == 0 || beta > 0.02) sinal = s;
            L += ds;
            if (beta > 80 * M_PI / 180) {
                // quina quase fechada: o contato vai longe e só o sinal ainda diz algo
                hi = inf;
                r.exata = false;
                continue;
            }
            const double fator = std::tan(beta) - beta;
            T = std::max(T, r1 * std::tan(beta));
            area = r1 * r1 * fator;
            quadrado += r1 * r1 * std::tan(beta) * ds;
            const double k_aresta = d1.Crossed(d2).Magnitude() / std::pow(d1.Magnitude(), 3);
            const double x = std::max(r1, T) * std::max({k_aresta, maior_curvatura(f[0], ua), maior_curvatura(f[1], ub)});
            lo += r0 * r0 * fator * std::pow(1 + x, -3) * ds;
            hi += x < 0.95 ? area * std::pow(1 - x, -3) * ds : inf;
            if (n == 1 && beta > 1e-3) {
                const double D = r1 / std::cos(beta), h = T * std::sin(beta), setor = r1 * r1 * beta;
                const double cg = (r1 * T * (D + h) / 3 - setor * (D - 2 * r1 * std::sin(beta) / (3 * beta))) / area;
                g = (gp_Vec(na) + gp_Vec(nb)).Normalized() * (cg * sinal);
            }
        }
        if (L < 1e-9) return r;
        double folga_menos = 0, folga_mais = 0, exato = L;
        bool ponta_exata = n == 1;
        for (const bool fim : {false, true}) {
            const TopoDS_Vertex v = fim ? TopExp::LastVertex(e) : TopExp::FirstVertex(e);
            const int kv = v.IsNull() ? 0 : en.vertices.FindIndex(v);
            if (kv == 0) return r;
            const CantoDaPeca& canto = en.cantos[kv - 1];
            const Ponta* eu = nullptr;
            for (const Ponta& q : canto.pontas)
                if (q.aresta == static_cast<int>(i) && q.fim == fim) eu = &q;
            if (!eu) return r;
            const gp_Vec fora = gp_Vec(eu->sai).Reversed();
            // faces da ponta: as que passam pelo canto e não são continuação das laterais
            double menos = 0, mais = 0, exato_aqui = 0;
            bool uma_so = true;
            TopoDS_Face tampa;
            for (const TopoDS_Face& o : en.faces_de(en.v2f, v)) {
                if (mesma_superficie(o, f[0]) == 1 || mesma_superficie(o, f[1]) == 1) continue;
                r.conhecidas.push_back(o);
                const gp_Pnt2d uv = BRep_Tool::Parameters(v, o);
                gp_Pnt p;
                gp_Vec m;
                BRepGProp_Face(o).Normal(uv.X(), uv.Y(), p, m);
                const double cosseno = m.Magnitude() < 1e-12 ? 0 : std::min(1.0, std::abs(fora.Dot(m.Normalized())));
                const double alcance = cosseno < 0.1 ? inf : T * std::sqrt(1 - cosseno * cosseno) / cosseno;
                menos = std::max(menos, alcance);
                mais = std::max(mais, alcance);
                uma_so = uma_so && cosseno >= 0.1 && BRepAdaptor_Surface(o, Standard_False).GetType() == GeomAbs_Plane && (tampa.IsNull() || mesma_superficie(o, tampa) == 1);
                if (uma_so) exato_aqui = -g.Dot(m) / fora.Dot(m);
                tampa = o;
            }
            bool segue_reto = canto.pontas.size() == 2 && canto.vivas == 2 && tampa.IsNull();
            for (const Ponta& q : canto.pontas) {
                if (&q == eu) continue;
                const double alfa = eu->sai.Angle(q.sai);
                if (alfa > 175 * M_PI / 180) {
                    segue_reto = segue_reto && alfa > M_PI - 1e-6;
                    continue;
                }
                segue_reto = false;
                menos += T * std::max(1.0, 1 / std::tan(std::max(alfa, 1e-3) / 2));
                mais += T;
            }
            if (canto.vivas >= 4) {
                menos += 2 * T;
                mais += 2 * T;
            }
            folga_menos += menos;
            folga_mais += mais;
            exato += exato_aqui;
            ponta_exata = ponta_exata && (segue_reto || (canto.pontas.size() == 1 && canto.vivas == 3 && uma_so && !tampa.IsNull()));
        }
        r.exata = r.exata && ponta_exata && exato > 0;
        r.valor += sinal * area * exato;
        r.tamanho += area * std::abs(exato);
        r.comprimento += L;
        // 10% para a soma por pontos; no raio variável, a lei suave pode passar dos raios dados
        lo *= std::max(0.0, 1 - folga_menos / L) * (constante ? 0.9 : 0.5);
        const double sobe = (1 + folga_mais / L) * (constante ? 1.1 : 2.0);
        const double hi_q = std::max(hi, quadrado) * sobe;
        hi *= sobe;
        r.lo += sinal > 0 ? lo : -hi;
        r.hi += sinal > 0 ? hi : -lo;
        // um furo ou um ressalto pode deixar quase nada para o filete tirar: ali o piso é zero
        if (sinal > 0) r.hi_q += hi_q;
        else r.lo_q -= hi_q;
    }
    r.tem = true;
    return r;
}

}  // namespace

// Confere um filete: 0 está bom; os outros números dizem o defeito. `mids` são os pontos médios das arestas
// pedidas (vazio: sem conta de volume), `r0` e `r1` o menor e o maior raio. `livre` aceita remendos em
// qualquer canto e faces viradas: é para quando não se sabe quais arestas entraram ("todas") ou quando o
// filete liga faces que não dividem aresta.
int32_t filete_conferir_t(const Shape& antes, const Shape& depois, double r0, double r1, rust::Slice<const double> mids, double tol, bool livre) {
    return guard("conferir o filete", [&]() -> int32_t {
        if (antes.s.IsNull() || depois.s.IsNull()) return kFileteAberto;
        TopTools_IndexedMapOfShape fa, fd;
        TopExp::MapShapes(antes.s, TopAbs_FACE, fa);
        TopExp::MapShapes(depois.s, TopAbs_FACE, fd);
        std::vector<TopoDS_Face> sairam, novas;
        TopoDS_Compound diferenca, so_novas, so_velhas;
        BRep_Builder bb;
        bb.MakeCompound(diferenca);
        bb.MakeCompound(so_novas);
        bb.MakeCompound(so_velhas);
        for (int i = 1; i <= fa.Extent(); ++i)
            if (!fd.Contains(fa(i))) {
                sairam.push_back(TopoDS::Face(fa(i)));
                bb.Add(diferenca, fa(i).Reversed());
                bb.Add(so_velhas, fa(i));
            }
        for (int i = 1; i <= fd.Extent(); ++i)
            if (!fa.Contains(fd(i))) {
                novas.push_back(TopoDS::Face(fd(i)));
                bb.Add(diferenca, fd(i));
                bb.Add(so_novas, fd(i));
            }
        if (novas.empty() || sairam.empty()) return kFileteIgual;
        const bool fechado = casco_fechado(antes.s);
        if (fechado && !casco_fechado(depois.s)) return kFileteAberto;
        // face que já vinha com defeito não é culpa do filete
        if (!BRepCheck_Analyzer(so_novas).IsValid() && BRepCheck_Analyzer(so_velhas).IsValid()) return kFileteInvalido;

        // as faces novas com as que saíram, estas viradas, fecham um volume: é o que o filete somou ou tirou
        const double dv = volume_de(diferenca);
        Entorno en;
        montar_entorno(antes.s, cadeia_do_filete(antes.s, mids, tol), en);
        ContaDoFilete conta = conta_do_filete(en, std::min(r0, r1), std::max(r0, r1));
        // mudou alguma face além das laterais e das pontas: há furo, ressalto ou outra face no caminho
        const bool limpo = std::all_of(sairam.begin(), sairam.end(), [&](const TopoDS_Face& f) {
            return conta.conhecidas.empty() ||
                   std::any_of(conta.conhecidas.begin(), conta.conhecidas.end(), [&](const TopoDS_Face& c) { return mesma_superficie(f, c) == 1; });
        });
        // numa superfície aberta as pontas do filete não têm tampa, e não há volume para comparar
        if (fechado && std::abs(dv) < 1e-12) return kFileteIgual;
        if (fechado && conta.tem) {
            const double piso = 1e-3 * r1 * r1 * conta.comprimento;
            if (conta.exata && limpo) {
                // plano e cilindro integram sem erro que se veja: 0,1% separa a conta certa da errada
                if (std::abs(dv - conta.valor) > 1e-3 * conta.tamanho + 1e-9) return kFileteVolume;
            } else {
                const double lo = limpo ? conta.lo : conta.lo_q, hi = limpo ? conta.hi : conta.hi_q;
                if (dv < lo - piso || dv > hi + piso) return kFileteVolume;
            }
        }

        std::vector<TopoDS_Face> rolantes;
        const bool constante = std::abs(r1 - r0) <= 1e-9 * std::max(r0, r1);
        for (const TopoDS_Face& f : novas) {
            int mesma = 0;
            for (size_t i = 0; i < sairam.size() && mesma != 1; ++i) {
                const int m = mesma_superficie(f, sairam[i]);
                if (m != 0) mesma = m;
            }
            if (mesma == 1) continue;
            if (mesma == -1) {
                // parede nova de costas para a original: material pendurado para fora da face
                if (livre) continue;
                return kFileteSobra;
            }
            if (!constante) continue;
            if (rola_com_raio(f, r1)) {
                rolantes.push_back(f);
                continue;
            }
            const GeomAbs_SurfaceType t = BRepAdaptor_Surface(f, Standard_False).GetType();
            const bool forma_livre = t != GeomAbs_Plane && t != GeomAbs_Cylinder && t != GeomAbs_Cone && t != GeomAbs_Sphere && t != GeomAbs_Torus;
            if (livre || (forma_livre && em_cima_de(f, sairam))) continue;
            // cilindro e toro só saem de um filete com o raio dele: outro raio é erro em qualquer lugar
            if (t == GeomAbs_Cylinder || t == GeomAbs_Torus) return kFileteRaio;
            // sobra o remendo de canto: vale onde o canto não tem forma única
            GProp_GProps g;
            BRepGProp::SurfaceProperties(f, g);
            int perto = 0;
            double d = 1e300;
            for (int k = 1; k <= en.vertices.Extent(); ++k) {
                const double x = BRep_Tool::Pnt(TopoDS::Vertex(en.vertices(k))).Distance(g.CentreOfMass());
                if (x < d) {
                    d = x;
                    perto = k;
                }
            }
            if (perto == 0 || !en.cantos[perto - 1].aceita_remendo()) return kFileteRaio;
        }

        // cada face do filete encosta sem quina nas vizinhas dos dois lados; as outras bordas são as pontas
        if (!rolantes.empty()) {
            TopTools_IndexedDataMapOfShapeListOfShape e2f;
            TopExp::MapShapesAndUniqueAncestors(so_novas, TopAbs_EDGE, TopAbs_FACE, e2f);
            for (const TopoDS_Face& f : rolantes) {
                TopTools_IndexedMapOfShape bordas;
                TopExp::MapShapes(f, TopAbs_EDGE, bordas);
                int tangentes = 0;
                for (int i = 1; i <= bordas.Extent(); ++i) {
                    const TopoDS_Edge& e = TopoDS::Edge(bordas(i));
                    // no polo da esfera a face fecha num ponto
                    if (BRep_Tool::Degenerated(e)) {
                        ++tangentes;
                        continue;
                    }
                    if (!e2f.Contains(e)) continue;
                    double a, b;
                    BRep_Tool::Range(e, a, b);
                    for (const TopoDS_Shape& x : e2f.FindFromKey(e)) {
                        if (x.IsSame(f)) continue;
                        gp_Pnt2d uv;
                        gp_Dir n1, n2;
                        // 2° é o limite com que o desenho chama uma aresta de suave
                        if (normal_na_aresta(e, f, (a + b) / 2, uv, n1) && normal_na_aresta(e, TopoDS::Face(x), (a + b) / 2, uv, n2) && n1.Angle(n2) < 2 * M_PI / 180)
                            ++tangentes;
                    }
                }
                if (tangentes < (limpo && !conta.conhecidas.empty() ? 2 : 1)) return kFileteTangencia;
            }
        }
        return kFileteBom;
    });
}

// Une as faces divididas no caminho do filete e deixa o resto da peça como está. Erro se não há emenda ali.
std::unique_ptr<Shape> filete_unir_emendas_t(const Shape& s, rust::Slice<const double> mids, double tol, rust::Slice<const int32_t> tags, rust::Vec<int32_t>& out) {
    return guard("unir faces divididas", [&] {
        const std::vector<TopoDS_Edge> cadeia = cadeia_do_filete(s.s, mids, tol);
        TopTools_IndexedDataMapOfShapeListOfShape e2f, v2f;
        TopExp::MapShapesAndUniqueAncestors(s.s, TopAbs_EDGE, TopAbs_FACE, e2f);
        TopExp::MapShapesAndUniqueAncestors(s.s, TopAbs_VERTEX, TopAbs_FACE, v2f);
        // começa nas faces que tocam a cadeia e segue de emenda em emenda até a face inteira
        TopTools_IndexedMapOfShape alcance, emendas;
        for (const TopoDS_Edge& e : cadeia)
            for (TopExp_Explorer v(e, TopAbs_VERTEX); v.More(); v.Next())
                if (v2f.Contains(v.Current()))
                    for (const TopoDS_Shape& f : v2f.FindFromKey(v.Current())) alcance.Add(f);
        for (int i = 1; i <= alcance.Extent(); ++i) {
            const TopoDS_Face f = TopoDS::Face(alcance(i));
            for (TopExp_Explorer x(f, TopAbs_EDGE); x.More(); x.Next()) {
                const TopTools_ListOfShape& l = e2f.FindFromKey(x.Current());
                if (l.Extent() != 2 || BRep_Tool::Degenerated(TopoDS::Edge(x.Current()))) continue;
                const TopoDS_Face outra = TopoDS::Face(l.First().IsSame(f) ? l.Last() : l.First());
                if (mesma_superficie(f, outra) != 1) continue;
                emendas.Add(x.Current());
                alcance.Add(outra);
            }
        }
        if (emendas.IsEmpty()) throw std::runtime_error("não há faces divididas no caminho do filete");
        TopTools_IndexedMapOfShape soltos;  // pontas das emendas: ali duas arestas em linha podem virar uma
        for (int i = 1; i <= emendas.Extent(); ++i) TopExp::MapShapes(emendas(i), TopAbs_VERTEX, soltos);
        ShapeUpgrade_UnifySameDomain u(s.s, Standard_True, Standard_True, Standard_False);
        for (int i = 1; i <= e2f.Extent(); ++i)
            if (!emendas.Contains(e2f.FindKey(i))) u.KeepShape(e2f.FindKey(i));
        for (int i = 1; i <= v2f.Extent(); ++i)
            if (!soltos.Contains(v2f.FindKey(i))) u.KeepShape(v2f.FindKey(i));
        u.Build();
        Handle(BRepTools_History) h = u.History();
        fill(out, carry(s.s, to_vec(tags), u.Shape(), [&](const TopoDS_Shape& f) -> const TopTools_ListOfShape& { return h->Modified(f); }, -1));
        return wrap(u.Shape());
    });
}

}  // namespace fenkra
