// SPDX-License-Identifier: LGPL-2.1-or-later
// Filete em camadas (ADR 0156). Parte de fenkra-kernel, incluída por kernel.cpp depois de hybrid.inc.
//
// - `filete_faces_t`: esfera de raio constante que rola entre duas faces que não dividem aresta. Primeiro
//   tira as faces que ficam entre elas e arredonda a aresta que nasce; se não der, monta a seção exata
//   (arco e as duas faces prolongadas) e a varre reto ou em volta do eixo.
// - `filete_preparar_t`: cópia da peça com faces iguais unidas, arestas minúsculas fora e tolerâncias
//   refeitas, para uma segunda tentativa do filete comum.

#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <ShapeFix_Wireframe.hxx>
#include <gp_XY.hxx>
#include <utility>

namespace fenkra {
namespace {

// Faces de `d` que descendem de `f` (a própria, se passou intacta).
void descendentes(BRepAlgoAPI_Defeaturing& d, const TopoDS_Face& f, TopTools_IndexedMapOfShape& m) {
    if (d.IsDeleted(f)) return;
    const TopTools_ListOfShape& l = d.Modified(f);
    if (l.IsEmpty()) m.Add(f);
    for (const TopoDS_Shape& x : l) m.Add(x);
}

// Grupos de faces que ligam `fa` a `fb`: as que encostam nas duas (chanfro do meio, mas também as tampas
// das pontas) e as cadeias que passam por fora delas (degrau, vão). Os menores primeiro.
std::vector<std::vector<int>> grupos_do_meio(const TopoDS_Shape& s, const TopTools_IndexedMapOfShape& faces, int ia, int ib) {
    TopTools_IndexedDataMapOfShapeListOfShape e2f;
    TopExp::MapShapesAndAncestors(s, TopAbs_EDGE, TopAbs_FACE, e2f);
    const int n = faces.Extent();
    std::vector<std::vector<int>> viz(n + 1);
    auto liga = [&](int a, int b) {
        if (a != b && std::find(viz[a].begin(), viz[a].end(), b) == viz[a].end()) viz[a].push_back(b);
    };
    for (int i = 1; i <= e2f.Extent(); ++i) {
        std::vector<int> v;
        for (const TopoDS_Shape& f : e2f(i)) v.push_back(faces.FindIndex(f));
        for (int a : v)
            for (int b : v)
                if (a > 0 && b > 0) liga(a, b);
    }
    auto toca = [&](int i, int alvo) { return std::find(viz[i].begin(), viz[i].end(), alvo) != viz[i].end(); };
    std::vector<std::vector<int>> grupos;
    std::vector<char> visto(n + 1, 0);
    visto[ia] = visto[ib] = 1;
    for (int i = 1; i <= n; ++i)
        if (!visto[i] && toca(i, ia) && toca(i, ib)) {
            visto[i] = 1;
            grupos.push_back({i});
        }
    for (int i = 1; i <= n; ++i) {
        if (visto[i]) continue;
        std::vector<int> g{i};
        visto[i] = 1;
        bool a = false, b = false;
        for (size_t k = 0; k < g.size(); ++k) {
            a = a || toca(g[k], ia);
            b = b || toca(g[k], ib);
            for (int j : viz[g[k]])
                if (!visto[j]) {
                    visto[j] = 1;
                    g.push_back(j);
                }
        }
        if (a && b && g.size() <= 40) grupos.push_back(g);
    }
    std::stable_sort(grupos.begin(), grupos.end(), [](const std::vector<int>& x, const std::vector<int>& y) { return x.size() < y.size(); });
    return grupos;
}

// Tira as faces entre `fa` e `fb` e arredonda a aresta que nasce entre elas. `lado`: 0 tanto faz, 1 só
// filete que soma material (canto para dentro), 2 só o que tira (quina).
bool filete_sem_o_meio(const TopoDS_Shape& s, const TopoDS_Face& fa, const TopoDS_Face& fb, double r, int lado, const std::vector<int>& tags,
                       TopoDS_Shape& res, std::vector<int>& saida, std::string& motivo) {
    TopTools_IndexedMapOfShape faces;
    TopExp::MapShapes(s, TopAbs_FACE, faces);
    const double v0 = volume_de(s), folga = std::max(1e-6 * std::abs(v0), 1e-9);
    for (const std::vector<int>& g : grupos_do_meio(s, faces, faces.FindIndex(fa), faces.FindIndex(fb))) {
        falhar_se_cancelado();
        try {
            BRepAlgoAPI_Defeaturing df;
            df.SetShape(s);
            for (int i : g) df.AddFaceToRemove(faces(i));
            df.SetToFillHistory(true);
            df.Build();
            if (df.HasErrors() || df.Shape().IsNull()) continue;
            bool sairam = true;
            for (int i : g) sairam = sairam && df.IsDeleted(faces(i));
            const TopoDS_Shape limpa = df.Shape();
            if (!sairam || !BRepCheck_Analyzer(limpa).IsValid()) continue;
            TopTools_IndexedMapOfShape da, db, ea, eb;
            descendentes(df, fa, da);
            descendentes(df, fb, db);
            for (int i = 1; i <= da.Extent(); ++i) TopExp::MapShapes(da(i), TopAbs_EDGE, ea);
            for (int i = 1; i <= db.Extent(); ++i) TopExp::MapShapes(db(i), TopAbs_EDGE, eb);
            BRepFilletAPI_MakeFillet mk(limpa);
            int n = 0;
            for (int i = 1; i <= ea.Extent(); ++i) {
                const TopoDS_Edge& e = TopoDS::Edge(ea(i));
                if (!eb.Contains(e) || BRep_Tool::Degenerated(e) || mk.Contour(e) != 0) continue;
                mk.Add(r, e);
                ++n;
            }
            if (n == 0) continue;
            mk.Build();
            if (!mk.IsDone() || !BRepCheck_Analyzer(mk.Shape()).IsValid()) {
                // outro grupo de faces pode já ter dado um motivo de geometria, que diz mais que este
                if (motivo.empty()) motivo = "o raio não cabe entre as duas faces: diminua o raio";
                continue;
            }
            const bool soma = volume_de(mk.Shape()) > volume_de(limpa);
            if ((lado == 1 && !soma) || (lado == 2 && soma)) continue;
            // o contato tem de cair na face que já existia, não no pedaço que ela ganhou ao cobrir o vão
            auto resto = [&](const TopTools_IndexedMapOfShape& m) {
                double a = 0;
                for (int i = 1; i <= m.Extent(); ++i) {
                    if (mk.IsDeleted(m(i))) continue;
                    const TopTools_ListOfShape& l = mk.Modified(m(i));
                    if (l.IsEmpty()) a += area_of(m(i));
                    for (const TopoDS_Shape& x : l) a += area_of(x);
                }
                return a;
            };
            if (resto(da) > area_of(fa) * (1 + 1e-6) || resto(db) > area_of(fb) * (1 + 1e-6)) {
                motivo = "a esfera passa pelo vão sem encostar nas duas faces: aumente o raio";
                continue;
            }
            // a esfera engole o que está no meio, mas não atravessa: canto não perde material, quina não ganha
            BRepAlgoAPI_Cut sobra(soma ? s : mk.Shape(), soma ? mk.Shape() : s);
            if (!sobra.IsDone() || volume_de(sobra.Shape()) > folga) {
                motivo = "a parte da peça entre as duas faces atravessa a esfera: aumente o raio";
                continue;
            }
            const std::vector<int> t1 = carry(s, tags, limpa, [&](const TopoDS_Shape& f) -> const TopTools_ListOfShape& { return df.Modified(f); }, -1);
            saida = carry(limpa, t1, mk.Shape(), [&](const TopoDS_Shape& f) -> const TopTools_ListOfShape& { return mk.Modified(f); }, -1);
            res = mk.Shape();
            return true;
        } catch (const Standard_Failure&) {
        }
    }
    return false;
}

// Traço de uma face na seção: reta (ponto e normal) ou círculo (centro, raio e para onde aponta a normal).
struct Traco {
    bool circulo = false;
    gp_XY p, n;
    double raio = 0, fora = 1;
};

// Plano da seção: origem, x e y. A seção anda por x × y (reta) ou gira em volta de y.
struct Secao {
    bool gira = false;
    gp_Pnt o;
    gp_Dir x, y;
    gp_Dir anda() const { return x.Crossed(y); }
    gp_Pnt em(const gp_XY& q, double t) const {
        if (!gira) return o.Translated(gp_Vec(x) * q.X() + gp_Vec(y) * q.Y() + gp_Vec(anda()) * t);
        // giro positivo em volta de y leva x para y × x
        const gp_Vec e = gp_Vec(x) * std::cos(t) + gp_Vec(y.Crossed(x)) * std::sin(t);
        return o.Translated(e * q.X() + gp_Vec(y) * q.Y());
    }
};

Traco desloca(Traco t, double d) {
    if (t.circulo) t.raio += t.fora * d;
    else t.p += t.n * d;
    return t;
}

gp_XY ponto_no(const Traco& t, const gp_XY& c) {
    if (!t.circulo) return c - t.n * (c - t.p).Dot(t.n);
    const gp_XY v = c - t.p;
    return v.Modulus() < 1e-9 ? t.p : t.p + v * (t.raio / v.Modulus());
}

std::vector<gp_XY> cruza(const Traco& a, const Traco& b) {
    std::vector<gp_XY> v;
    if (!a.circulo && !b.circulo) {
        const double det = a.n.X() * b.n.Y() - a.n.Y() * b.n.X();
        if (std::abs(det) < 1e-6) return v;
        const double ca = a.n.Dot(a.p), cb = b.n.Dot(b.p);
        v.push_back(gp_XY((ca * b.n.Y() - cb * a.n.Y()) / det, (a.n.X() * cb - b.n.X() * ca) / det));
        return v;
    }
    if (a.circulo && b.circulo) {
        const gp_XY d = b.p - a.p;
        const double l = d.Modulus();
        if (l < 1e-9 || a.raio <= 1e-9 || b.raio <= 1e-9) return v;
        const double u = (l * l + a.raio * a.raio - b.raio * b.raio) / (2 * l), h2 = a.raio * a.raio - u * u;
        if (h2 < 0) return v;
        const gp_XY e = d / l, t(-e.Y(), e.X());
        for (double s : {1.0, -1.0}) v.push_back(a.p + e * u + t * (s * std::sqrt(h2)));
        return v;
    }
    const Traco& c = a.circulo ? a : b;
    const Traco& l = a.circulo ? b : a;
    if (c.raio <= 1e-9) return v;
    const double dist = (l.p - c.p).Dot(l.n), h2 = c.raio * c.raio - dist * dist;
    if (h2 < 0) return v;
    const gp_XY t(-l.n.Y(), l.n.X());
    for (double s : {1.0, -1.0}) v.push_back(c.p + l.n * dist + t * (s * std::sqrt(h2)));
    return v;
}

// Ponto da face (no meio dos parâmetros) e a normal que sai do material ali.
bool amostra(const TopoDS_Face& f, gp_Pnt& p, gp_Dir& n) {
    BRepGProp_Face g(f);
    double u1, u2, v1, v2;
    g.Bounds(u1, u2, v1, v2);
    gp_Vec v;
    g.Normal((u1 + u2) / 2, (v1 + v2) / 2, p, v);
    if (v.Magnitude() < 1e-12) return false;
    n = gp_Dir(v);
    return true;
}

// Seção comum das duas faces, quando a solução é exata: plano, cilindro e cone que andam juntos na mesma
// direção ou giram no mesmo eixo.
bool monta_secao(const TopoDS_Face& fa, const TopoDS_Face& fb, Secao& s, Traco& ta, Traco& tb, std::string& motivo) {
    const BRepAdaptor_Surface su[2] = {BRepAdaptor_Surface(fa), BRepAdaptor_Surface(fb)};
    const TopoDS_Face fs[2] = {fa, fb};
    gp_Pnt p[2];
    gp_Dir n[2];
    bool plano[2], cone[2];
    gp_Ax1 eixo[2];
    motivo = "a esfera ainda só rola entre planos, cilindros e cones: escolha outro par de faces";
    for (int i = 0; i < 2; ++i) {
        const GeomAbs_SurfaceType t = su[i].GetType();
        plano[i] = t == GeomAbs_Plane;
        cone[i] = t == GeomAbs_Cone;
        if (!plano[i] && !cone[i] && t != GeomAbs_Cylinder) return false;
        if (!amostra(fs[i], p[i], n[i])) return false;
        if (t == GeomAbs_Cylinder) eixo[i] = su[i].Cylinder().Axis();
        if (cone[i]) eixo[i] = su[i].Cone().Axis();
    }
    const double ang = 1e-6;
    if (plano[0] && plano[1]) {
        if (n[0].IsParallel(n[1], ang)) {
            motivo = "as duas faces são paralelas e não se encontram: não há canto para a esfera; use o arredondamento completo";
            return false;
        }
        s.o = p[0];
        s.x = n[0];
        s.y = n[0].Crossed(n[1]).Crossed(n[0]);
    } else {
        const int c = plano[0] ? 1 : 0;  // a face com eixo
        const gp_Ax1 ax = eixo[c];
        const int d = 1 - c;
        const bool mesmo_eixo = plano[d] ? n[d].IsParallel(ax.Direction(), ang)
                                         : ax.Direction().IsParallel(eixo[d].Direction(), ang) && gp_Lin(ax).Distance(eixo[d].Location()) < 1e-5;
        const bool ao_longo = !cone[c] && !cone[d] && (plano[d] ? n[d].IsNormal(ax.Direction(), ang) : ax.Direction().IsParallel(eixo[d].Direction(), ang));
        if (mesmo_eixo) {
            const gp_Pnt pe = ax.Location().Translated(gp_Vec(ax.Direction()) * gp_Vec(ax.Location(), p[c]).Dot(gp_Vec(ax.Direction())));
            const gp_Vec rad(pe, p[c]);
            if (rad.Magnitude() < 1e-7) return false;
            s.gira = true;
            s.o = ax.Location();
            s.y = ax.Direction();
            // o começo do giro fica do lado oposto da face, para o filete parcial não cruzar o começo
            s.x = gp_Dir(rad.Reversed());
        } else if (ao_longo) {
            s.o = ax.Location();
            const gp_Ax2 a2(s.o, ax.Direction());
            s.x = a2.XDirection();
            s.y = a2.YDirection();
        } else {
            motivo = "estas duas faces não têm eixo nem direção em comum: a esfera ainda não rola entre elas";
            return false;
        }
    }
    Traco* t[2] = {&ta, &tb};
    for (int i = 0; i < 2; ++i) {
        const gp_Vec v(s.o, p[i]);
        if (s.gira) {
            const double z = v.Dot(gp_Vec(s.y));
            const gp_Vec rad = v - gp_Vec(s.y) * z;
            const double rho = rad.Magnitude();
            t[i]->p = gp_XY(rho, z);
            if (plano[i]) t[i]->n = gp_XY(0, n[i].Dot(s.y) > 0 ? 1 : -1);
            else t[i]->n = gp_XY(gp_Vec(n[i]).Dot(rad) / std::max(rho, 1e-12), n[i].Dot(s.y));
        } else if (plano[i]) {
            t[i]->p = gp_XY(v.Dot(gp_Vec(s.x)), v.Dot(gp_Vec(s.y)));
            t[i]->n = gp_XY(n[i].Dot(s.x), n[i].Dot(s.y));
        } else {
            const gp_Vec q(s.o, eixo[i].Location());
            t[i]->circulo = true;
            t[i]->p = gp_XY(q.Dot(gp_Vec(s.x)), q.Dot(gp_Vec(s.y)));
            t[i]->raio = su[i].Cylinder().Radius();
            const gp_XY rad = gp_XY(v.Dot(gp_Vec(s.x)), v.Dot(gp_Vec(s.y))) - t[i]->p;
            t[i]->fora = rad.Dot(gp_XY(n[i].Dot(s.x), n[i].Dot(s.y))) > 0 ? 1 : -1;
        }
        if (!t[i]->circulo) {
            const double m = t[i]->n.Modulus();
            if (m < 1e-9) return false;
            t[i]->n /= m;
        }
    }
    motivo.clear();
    return true;
}

// Caminho do ponto `q` da seção (reta de -L a L ou volta inteira).
TopoDS_Edge caminho(const Secao& s, const gp_XY& q, double L) {
    if (!s.gira) return BRepBuilderAPI_MakeEdge(gp_Lin(s.em(q, 0), s.anda()), -L, L).Edge();
    const gp_Pnt c = s.o.Translated(gp_Vec(s.y) * q.Y());
    return BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(c, s.y, s.x), q.X())).Edge();
}

// Trechos da linha de contato que ficam dentro da face, em ordem e já emendados quando se tocam.
using Trechos = std::vector<std::pair<double, double>>;

Trechos trechos_na_face(const TopoDS_Edge& linha, const TopoDS_Face& f, double passo) {
    Trechos v;
    BRepAlgoAPI_Common c(linha, f);
    if (!c.IsDone() || c.Shape().IsNull()) return v;
    for (TopExp_Explorer e(c.Shape(), TopAbs_EDGE); e.More(); e.Next()) {
        BRepAdaptor_Curve cv(TopoDS::Edge(e.Current()));
        if (cv.LastParameter() - cv.FirstParameter() > 1e-6) v.emplace_back(cv.FirstParameter(), cv.LastParameter());
    }
    std::sort(v.begin(), v.end());
    Trechos junto;
    for (const auto& t : v) {
        if (!junto.empty() && t.first - junto.back().second <= passo) junto.back().second = std::max(junto.back().second, t.second);
        else junto.push_back(t);
    }
    return junto;
}

TopoDS_Edge arco(const Secao& s, const gp_XY& a, const gp_XY& m, const gp_XY& b, double t) {
    GC_MakeArcOfCircle k(s.em(a, t), s.em(m, t), s.em(b, t));
    if (!k.IsDone()) throw std::runtime_error("o arco do filete ficou sem forma: mude o raio");
    return BRepBuilderAPI_MakeEdge(k.Value()).Edge();
}

// Trecho da face entre dois pontos da seção.
TopoDS_Edge pela_face(const Secao& s, const Traco& f, const gp_XY& a, const gp_XY& b, double t) {
    if (!f.circulo) return BRepBuilderAPI_MakeEdge(s.em(a, t), s.em(b, t)).Edge();
    const gp_XY v = (a - f.p) + (b - f.p);
    if (v.Modulus() < 1e-9) throw std::runtime_error("o raio é grande demais para a face cilíndrica");
    return arco(s, a, f.p + v * (f.raio / v.Modulus()), b, t);
}

TopoDS_Shape varre_secao(const Secao& s, const std::vector<TopoDS_Edge>& lados, double t0, double t1, bool volta) {
    BRepBuilderAPI_MakeWire w;
    for (const TopoDS_Edge& e : lados) w.Add(e);
    if (!w.IsDone()) throw std::runtime_error("a seção do filete não fechou");
    BRepBuilderAPI_MakeFace f(w.Wire(), Standard_True);
    if (!f.IsDone()) throw std::runtime_error("a seção do filete não fechou");
    TopoDS_Shape r;
    if (!s.gira) {
        r = BRepPrimAPI_MakePrism(f.Face(), gp_Vec(s.anda()) * (t1 - t0)).Shape();
    } else {
        const gp_Ax1 ax(s.o, s.y);
        r = volta ? BRepPrimAPI_MakeRevol(f.Face(), ax).Shape() : BRepPrimAPI_MakeRevol(f.Face(), ax, t1 - t0).Shape();
    }
    if (volume_de(r) < 0) r.Reverse();
    return r;
}

// Apara o que foi varrido pelos planos das tampas, do lado de `dentro`.
TopoDS_Shape apara(TopoDS_Shape s, const std::vector<gp_Pln>& tampas, const gp_Pnt& dentro, double H) {
    for (const gp_Pln& pl : tampas) {
        const TopoDS_Face f = BRepBuilderAPI_MakeFace(pl, -H, H, -H, H).Face();
        BRepAlgoAPI_Common c(s, BRepPrimAPI_MakeHalfSpace(f, dentro).Solid());
        if (!c.IsDone() || c.Shape().IsNull()) throw std::runtime_error("não foi possível aparar as pontas do filete");
        s = c.Shape();
    }
    return s;
}

// A esfera na seção: centro, contatos e o encontro das duas faces prolongadas.
struct Esfera {
    double lado;  // +1 fora do material (o filete soma), -1 dentro (tira)
    gp_XY c, a, b, x;
};

// `na_borda` volta verdadeiro quando o filete dá a volta inteira e foi aparado na borda da peça.
bool filete_pela_secao(const Shape& s, const TopoDS_Face& fa, const TopoDS_Face& fb, double r, int lado, rust::Slice<const int32_t> tags,
                       rust::Vec<int32_t>& out, std::unique_ptr<Shape>& res, std::string& motivo, bool& na_borda) {
    na_borda = false;
    Secao sec;
    Traco ta, tb;
    if (!monta_secao(fa, fb, sec, ta, tb, motivo)) return false;
    std::vector<Esfera> casos;
    for (double l : {1.0, -1.0}) {
        if ((lado == 1 && l < 0) || (lado == 2 && l > 0)) continue;
        for (const gp_XY& c : cruza(desloca(ta, l * r), desloca(tb, l * r))) {
            Esfera e{l, c, ponto_no(ta, c), ponto_no(tb, c), c};
            double d = 1e300;
            for (const gp_XY& x : cruza(ta, tb))
                if ((x - c).Modulus() < d) {
                    d = (x - c).Modulus();
                    e.x = x;
                }
            if (d > 1e299 || (e.a - e.b).Modulus() < 1e-6 * r || (e.x - e.a).Modulus() < 1e-7 || (e.x - e.b).Modulus() < 1e-7) continue;
            if (std::abs((e.a - c).Modulus() - r) > 1e-6 || std::abs((e.b - c).Modulus() - r) > 1e-6) continue;
            if (sec.gira && std::min({e.a.X(), e.b.X(), e.x.X(), c.X()}) < 1e-7) continue;
            casos.push_back(e);
        }
    }
    motivo = "a esfera deste raio não encosta nas duas faces ao mesmo tempo: mude o raio ou as faces";
    Bnd_Box cx;
    BRepBndLib::Add(s.s, cx);
    if (cx.IsVoid()) return false;
    double x0, y0, z0, x1, y1, z1;
    cx.Get(x0, y0, z0, x1, y1, z1);
    const double diag = gp_Pnt(x0, y0, z0).Distance(gp_Pnt(x1, y1, z1));
    const double L = sec.o.Distance(gp_Pnt((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2)) + diag + r;
    const double v0 = volume_de(s.s);
    bool firme = false;
    for (const Esfera& e : casos) {
        falhar_se_cancelado();
        try {
            const TopoDS_Edge la = caminho(sec, e.a, L), lb = caminho(sec, e.b, L);
            const double passo = sec.gira ? 1e-5 / std::max(e.a.X(), e.b.X()) : 1e-5;
            const Trechos tra = trechos_na_face(la, fa, passo), trb = trechos_na_face(lb, fb, passo);
            const bool na = !tra.empty(), nb = !trb.empty();
            if (!na || !nb) {
                if (firme) continue;
                // de que lado do contato a face está diz se o raio é pequeno ou grande demais
                const BRepExtrema_DistShapeShape dx(caminho(sec, e.x, L), na ? fb : fa);
                const double ate = ((na ? e.b : e.a) - e.x).Modulus();
                motivo = dx.IsDone() && ate < dx.Value() ? "a esfera passa pelo vão sem encostar nas duas faces: aumente o raio"
                                                         : "o raio é grande demais: a esfera encosta fora de uma das faces; diminua o raio";
                continue;
            }
            // daqui para a frente o caso é este: o motivo dele vale mais que o de um lado sem contato
            firme = true;
            const double a0 = tra.front().first, a1 = tra.back().second, b0 = trb.front().first, b1 = trb.back().second;
            const double volta = 2 * M_PI - 1e-6;
            // contato em volta inteira: um trecho só, sem falha no meio
            const bool ia = tra.size() == 1 && a1 - a0 >= volta, ib = trb.size() == 1 && b1 - b0 >= volta;
            // um lado dá a volta e o outro sai da face (pino que encosta na borda da placa): o filete dá a
            // volta inteira e é aparado pelas faces planas onde o contato sai
            const bool aparada = sec.gira && ia != ib;
            const bool inteira = sec.gira && ((ia && ib) || aparada);
            const Trechos& falho = ia ? trb : tra;
            double t0 = std::min(a0, b0), t1 = std::max(a1, b1);
            std::vector<gp_Pln> tampas;
            if (aparada) {
                std::vector<gp_Pnt> fins;
                for (const auto& t : falho)
                    for (const double x : {t.first, t.second})
                        // o começo da volta não é ponta quando o trecho continua do outro lado dele
                        if (!((x < passo && falho.back().second > 2 * M_PI - passo) || (x > 2 * M_PI - passo && falho.front().first < passo)))
                            fins.push_back(sec.em(ia ? e.b : e.a, x));
                std::vector<char> plana(fins.size(), 0);
                for (TopExp_Explorer x(s.s, TopAbs_FACE); x.More(); x.Next()) {
                    const TopoDS_Face f = TopoDS::Face(x.Current());
                    if (f.IsSame(fa) || f.IsSame(fb)) continue;
                    BRepAdaptor_Surface su(f);
                    if (su.GetType() != GeomAbs_Plane) continue;
                    bool usa = false;
                    for (size_t i = 0; i < fins.size(); ++i) {
                        BRepExtrema_DistShapeShape d(f, BRepBuilderAPI_MakeVertex(fins[i]).Vertex());
                        if (d.IsDone() && d.Value() <= 1e-5) plana[i] = usa = true;
                    }
                    if (usa) tampas.push_back(su.Plane());
                }
                if (fins.empty() || std::find(plana.begin(), plana.end(), 0) != plana.end()) {
                    motivo = "o filete sai da peça por uma borda curva: a esfera ainda só para em bordas planas";
                    continue;
                }
                t0 = 0;
                t1 = 2 * M_PI;
            } else if (!inteira && (std::abs(a0 - b0) > passo || std::abs(a1 - b1) > passo)) {
                // pontas em esquadro diferente: varre com sobra e apara pelos planos das tampas
                bool ponta[4] = {false, false, false, false};
                const gp_Pnt fim[4] = {sec.em(e.a, a0), sec.em(e.b, b0), sec.em(e.a, a1), sec.em(e.b, b1)};
                for (TopExp_Explorer x(s.s, TopAbs_FACE); x.More(); x.Next()) {
                    const TopoDS_Face f = TopoDS::Face(x.Current());
                    if (f.IsSame(fa) || f.IsSame(fb)) continue;
                    BRepAdaptor_Surface su(f);
                    if (su.GetType() != GeomAbs_Plane) continue;
                    bool usa = false;
                    for (int i = 0; i < 4; ++i) {
                        BRepExtrema_DistShapeShape d(f, BRepBuilderAPI_MakeVertex(fim[i]).Vertex());
                        if (!d.IsDone() || d.Value() > 1e-5) continue;
                        ponta[i] = usa = true;
                    }
                    if (usa) tampas.push_back(su.Plane());
                }
                if (!((ponta[0] || ponta[1]) && (ponta[2] || ponta[3]))) {
                    motivo = "o filete termina numa face curva: a esfera ainda só para em pontas planas";
                    continue;
                }
                const double sobra = sec.gira ? 0.2 : r + diag * 0.05;
                t0 -= sobra;
                t1 += sobra;
                if (sec.gira && t1 - t0 >= volta) {
                    motivo = "o filete termina em pontas tortas num giro quase inteiro: use a aresta ou divida a face";
                    continue;
                }
            }
            const gp_XY fora = (e.a - e.c) + (e.b - e.c);
            if (fora.Modulus() < 1e-6 * r) continue;
            const gp_XY meio = e.c + fora * (r / fora.Modulus());
            double onde = (std::max(a0, b0) + std::min(a1, b1)) / 2;
            if (aparada) {
                // no meio do maior trecho com contato, longe das bordas
                double maior = 0;
                for (const auto& t : falho)
                    if (t.second - t.first > maior) {
                        maior = t.second - t.first;
                        onde = (t.first + t.second) / 2;
                    }
            }
            const gp_Pnt dentro = sec.em(meio, onde);
            if (aparada) {
                // aparar pelo plano só serve quando todo o contato fica do mesmo lado dele: um rasgo no
                // caminho também tem paredes planas, e o corte levaria o filete do outro lado junto
                auto lado_do_plano = [](const gp_Pln& pl, const gp_Pnt& p) { return gp_Vec(pl.Location(), p).Dot(gp_Vec(pl.Axis().Direction())); };
                bool cabe = true;
                for (const gp_Pln& pl : tampas) {
                    const double s0 = lado_do_plano(pl, dentro) > 0 ? 1 : -1;
                    for (const auto& t : falho)
                        for (int i = 0; i <= 16; ++i) cabe = cabe && s0 * lado_do_plano(pl, sec.em(ia ? e.b : e.a, t.first + (t.second - t.first) * i / 16)) > -1e-5;
                }
                if (!cabe) {
                    motivo = "há um rasgo ou um rebaixo no caminho do filete: faça o filete antes dele";
                    continue;
                }
            }
            const double H = 4 * L;
            auto monta = [&](const std::vector<TopoDS_Edge>& lados) { return apara(varre_secao(sec, lados, t0, t1, inteira), tampas, dentro, H); };
            const TopoDS_Shape canto = monta({arco(sec, e.a, meio, e.b, t0), pela_face(sec, tb, e.b, e.x, t0), pela_face(sec, ta, e.x, e.a, t0)});
            // aparado rente ao pino, o anel fica com espessura zero numa linha e sozinho não é um sólido
            // válido; somado ao pino é, e a peça pronta é conferida logo abaixo
            if (volume_de(canto) < 1e-12 || (!aparada && !BRepCheck_Analyzer(canto).IsValid())) {
                motivo = "a seção do filete não gerou um sólido válido: mude o raio";
                continue;
            }
            if (e.lado > 0) {
                // nada da peça pode estar no caminho da esfera, entre o centro e o arco
                const TopoDS_Shape setor = monta({arco(sec, e.a, meio, e.b, t0), BRepBuilderAPI_MakeEdge(sec.em(e.b, t0), sec.em(e.c, t0)).Edge(),
                                                  BRepBuilderAPI_MakeEdge(sec.em(e.c, t0), sec.em(e.a, t0)).Edge()});
                BRepAlgoAPI_Common bate(s.s, setor);
                if (!bate.IsDone() || volume_de(bate.Shape()) > 1e-5 * volume_de(setor)) {
                    motivo = "a parte da peça entre as duas faces atravessa a esfera: aumente o raio";
                    continue;
                }
            }
            rust::Vec<int32_t> nova, da_ferramenta;
            // só o arco é face nova: as tampas da peça crescem com as do canto e continuam as mesmas
            std::unique_ptr<Shape> feito = booleana_com_etiquetas(s, Shape{canto}, e.lado > 0 ? 0 : 1, tags, nova, da_ferramenta, true);
            const double v = volume_de(feito->s);
            const bool mudou = e.lado > 0 ? v > v0 + 1e-9 * std::abs(v0) : v < v0 - 1e-9 * std::abs(v0);
            if (!mudou || v <= 0 || dominios(feito->s) != dominios(s.s) || !BRepCheck_Analyzer(feito->s).IsValid()) {
                motivo = "o filete entre as faces não deixou um sólido válido: mude o raio";
                continue;
            }
            out = std::move(nova);
            res = std::move(feito);
            na_borda = aparada;
            return true;
        } catch (const Standard_Failure&) {
            motivo = "o kernel não conseguiu fechar o filete entre as faces: mude o raio";
        } catch (const std::runtime_error& x) {
            falhar_se_cancelado();
            motivo = x.what();
        }
    }
    return false;
}

}  // namespace

// Devolve a peça; `como` recebe 1 (tirou as faces do meio), 2 (seção exata somada ou subtraída) ou 3 (idem,
// em volta inteira e aparada na borda da peça).
std::unique_ptr<Shape> filete_faces_t(const Shape& s, double ax, double ay, double az, double bx, double by, double bz, double r, uint8_t lado,
                                      rust::Slice<const int32_t> tags, rust::Vec<int32_t>& out, rust::Vec<int32_t>& como) {
    return guard("filete de face", [&]() -> std::unique_ptr<Shape> {
        if (!(r > 0)) throw std::runtime_error("o raio precisa ser maior que zero");
        const TopoDS_Face fa = face_near(s.s, gp_Pnt(ax, ay, az), kFaceLimit), fb = face_near(s.s, gp_Pnt(bx, by, bz), kFaceLimit);
        if (fa.IsSame(fb)) throw std::runtime_error("escolha duas faces diferentes");
        TopTools_IndexedMapOfShape ea, eb;
        TopExp::MapShapes(fa, TopAbs_EDGE, ea);
        TopExp::MapShapes(fb, TopAbs_EDGE, eb);
        bool vizinhas = false;
        for (int i = 1; i <= ea.Extent(); ++i) vizinhas = vizinhas || eb.Contains(ea(i));
        std::string m1, m2;
        como.clear();
        if (!vizinhas) {
            TopoDS_Shape res;
            std::vector<int> t;
            if (filete_sem_o_meio(s.s, fa, fb, r, lado, to_vec(tags), res, t, m1)) {
                fill(out, t);
                como.push_back(1);
                return wrap(res);
            }
        }
        std::unique_ptr<Shape> res;
        bool na_borda = false;
        if (filete_pela_secao(s, fa, fb, r, lado, tags, out, res, m2, na_borda)) {
            como.push_back(na_borda ? 3 : 2);
            return res;
        }
        const std::string& m = m1.empty() ? m2 : m1;
        throw std::runtime_error(m.empty() ? "não foi possível rolar a esfera entre as duas faces: mude o raio ou o lado" : m);
    });
}

// Etapa A: cópia da peça pronta para tentar o filete de novo. A original não é tocada.
std::unique_ptr<Shape> filete_preparar_t(const Shape& s, double minima, rust::Slice<const int32_t> tags, rust::Vec<int32_t>& out) {
    return guard("preparar para o filete", [&] {
        // a cópia tem as faces na mesma ordem, então as etiquetas valem sem história
        const TopoDS_Shape c = BRepBuilderAPI_Copy(s.s).Shape();
        ShapeUpgrade_UnifySameDomain u(c, Standard_True, Standard_True, Standard_False);
        u.Build();
        const TopoDS_Shape unida = u.Shape();
        Handle(BRepTools_History) h = u.History();
        const std::vector<int> t1 = carry(c, to_vec(tags), unida, [&](const TopoDS_Shape& f) -> const TopTools_ListOfShape& { return h->Modified(f); }, -1);
        ShapeFix_Wireframe w(unida);
        w.SetPrecision(minima);
        w.SetMaxTolerance(minima);
        w.ModeDropSmallEdges() = true;
        w.FixSmallEdges();
        const TopoDS_Shape limpa = w.Shape();
        // a limpeza mexe só em arestas: com o mesmo número de faces, a ordem é a mesma
        TopTools_IndexedMapOfShape f1, f2;
        TopExp::MapShapes(unida, TopAbs_FACE, f1);
        if (!limpa.IsNull()) TopExp::MapShapes(limpa, TopAbs_FACE, f2);
        if (f1.Extent() != f2.Extent()) throw std::runtime_error("a limpeza da peça mudou as faces");
        ShapeFix_ShapeTolerance().LimitTolerance(limpa, 1e-7, 1e-3);
        BRepLib::SameParameter(limpa, 1e-6, true);
        BRepLib::UpdateTolerances(limpa);
        if (!BRepCheck_Analyzer(limpa).IsValid()) throw std::runtime_error("a peça preparada não ficou válida");
        fill(out, t1);
        return wrap(limpa);
    });
}

}  // namespace fenkra
