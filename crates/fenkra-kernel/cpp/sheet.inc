// SPDX-License-Identifier: LGPL-2.1-or-later
// Chapa metálica: aba de aresta (dobra + parede reta) e sua versão planificada.
// Incluído no fim de kernel.cpp, depois de hybrid.inc.

#include <Geom_Circle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <BRepBuilderAPI_TransitionMode.hxx>
#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BOPAlgo_CheckResult.hxx>
#include <BRepCheck_Result.hxx>
#include <GC_MakeSegment.hxx>
#include <TColStd_HArray1OfBoolean.hxx>
#include <TColgp_Array1OfVec.hxx>
#include <BRepCheck_ListOfStatus.hxx>
#include <ShapeAnalysis_ShapeTolerance.hxx>
#include <ShapeFix_Shell.hxx>
#include <BRepFill.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>

namespace fenkra {

namespace {

// Ponto girado em torno do eixo (origem o, direção unitária k) pelo ângulo a (rad).
gp_Pnt rot_pt(const gp_Pnt& p, const gp_Pnt& o, const gp_Dir& k, double a) {
    gp_Trsf t;
    t.SetRotation(gp_Ax1(o, k), a);
    return p.Transformed(t);
}

TopoDS_Face quad(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c, const gp_Pnt& d) {
    BRepBuilderAPI_MakePolygon pg(a, b, c, d, Standard_True);
    return BRepBuilderAPI_MakeFace(pg.Wire(), Standard_True).Face();
}

// B432: a varredura por um caminho em spline sai com arestas gêmeas: duas faces vizinhas (a da dobra
// e a da parede) terminam na mesma posição, até 1e-15, mas cada uma com a sua aresta, e a casca fica
// aberta (22 arestas livres no caso da nervura de asa). O volume e a malha saem certos, mas o
// `BRepCheck` reprova e o sólido derruba as booleanas seguintes. Costurar as faces pela tolerância
// do kernel junta as gêmeas; o `ShapeFix_Solid` arruma o sentido da casca.
TopoDS_Shape costura_fechada(const TopoDS_Shape& s) {
    BRepBuilderAPI_Sewing sw(1e-4);
    for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) sw.Add(e.Current());
    sw.Perform();
    TopExp_Explorer sh(sw.SewedShape(), TopAbs_SHELL);
    if (!sh.More()) return s;
    BRepBuilderAPI_MakeSolid ms(TopoDS::Shell(sh.Current()));
    if (!ms.IsDone()) return s;
    Handle(ShapeFix_Solid) fx = new ShapeFix_Solid(ms.Solid());
    fx->Perform();
    TopoDS_Shape r = fx->Solid();
    return BRepCheck_Analyzer(r).IsValid() ? r : s;
}

}  // namespace

// Aba na aresta reta mais próxima de p. A dobra vai para o lado da face grande que contém a
// aresta (`flip` inverte). Parâmetros: espessura t, raio interno r, ângulo (graus), comprimento
// reto depois da dobra, recuos laterais off1/off2 a partir de cada ponta. `flat`: devolve a tira
// planificada (comprimento desenvolvido = ângulo × (r + k·t) + reto). Saída `info`:
// [comprimento da aresta usado, espessura medida, nx, ny, nz (normal da face), ux, uy, uz (para fora)].
std::unique_ptr<Shape> sm_flange(const Shape& body, double px, double py, double pz, double t, double r, double angle_deg, double length,
                                 double off1, double off2, bool flip, bool flat, double k, rust::Vec<double>& info) {
    return guard("aba", [&] {
        if (t <= 0) throw std::runtime_error("espessura da chapa precisa ser positiva");
        if (r <= 0) r = 1e-3;
        gp_Pnt p(px, py, pz);
        TopTools_IndexedDataMapOfShapeListOfShape m;
        TopExp::MapShapesAndAncestors(body.s, TopAbs_EDGE, TopAbs_FACE, m);
        TopoDS_Vertex v = BRepBuilderAPI_MakeVertex(p).Vertex();
        int best = 0;
        double bd = 1e300;
        for (int i = 1; i <= m.Extent(); ++i) {
            BRepExtrema_DistShapeShape d(m.FindKey(i), v);
            if (d.IsDone() && d.Value() < bd) bd = d.Value(), best = i;
        }
        if (best == 0) throw std::runtime_error("nenhuma aresta perto do ponto");
        TopoDS_Edge e = TopoDS::Edge(m.FindKey(best));
        BRepAdaptor_Curve ce(e);
        if (ce.GetType() != GeomAbs_Line) throw std::runtime_error("a aba precisa de uma aresta reta");
        const TopTools_ListOfShape& fs = m.FindFromIndex(best);
        if (fs.Extent() != 2) throw std::runtime_error("aresta sem duas faces vizinhas");
        TopoDS_Face fa = TopoDS::Face(fs.First()), fb = TopoDS::Face(fs.Last());
        if (area_of(fa) < area_of(fb)) std::swap(fa, fb);
        // ponta de uma dobra (aba sobre aba): a face plana é a ponta (espessura da chapa) e a
        // face curva é a superfície da dobra; a referência passa a ser a curva, na própria aresta
        const bool plane_a = BRepAdaptor_Surface(fa).GetType() == GeomAbs_Plane, plane_b = BRepAdaptor_Surface(fb).GetType() == GeomAbs_Plane;
        if (plane_a != plane_b && plane_a) std::swap(fa, fb);
        const bool tip = !(plane_a && plane_b);
        gp_Pnt emid = ce.Value((ce.FirstParameter() + ce.LastParameter()) / 2);
        auto normal_of = [&](const TopoDS_Face& f, bool at_edge) {
            BRepAdaptor_Surface s(f);
            double u1, u2, v1, v2;
            BRepTools::UVBounds(f, u1, u2, v1, v2);
            double uc = (u1 + u2) / 2, vc = (v1 + v2) / 2;
            if (at_edge) {
                GeomAPI_ProjectPointOnSurf pr(emid, BRep_Tool::Surface(f));
                if (!pr.IsDone() || pr.NbPoints() < 1) throw std::runtime_error("a aba não achou a superfície da dobra na aresta");
                pr.LowerDistanceParameters(uc, vc);
            } else if (s.GetType() != GeomAbs_Plane) {
                throw std::runtime_error("a aba precisa de faces planas na aresta (parede de chapa)");
            }
            gp_Pnt q;
            gp_Vec n;
            BRepGProp_Face(f).Normal(uc, vc, q, n);
            n.Normalize();
            return n;
        };
        if (tip) {
            // só vale se a face curva for cilíndrica (dobra de chapa) e a outra, a ponta plana
            if (BRepAdaptor_Surface(fa).GetType() != GeomAbs_Cylinder || !(plane_a || plane_b))
                throw std::runtime_error("a aba precisa de faces planas na aresta (parede de chapa)");
        }
        gp_Vec n = normal_of(fa, tip), u = normal_of(fb, false);
        gp_Pnt p0 = BRep_Tool::Pnt(TopExp::FirstVertex(e)), p1 = BRep_Tool::Pnt(TopExp::LastVertex(e));
        gp_Vec ev(p0, p1);
        double L = ev.Magnitude();
        ev.Normalize();
        double l = L - off1 - off2;
        if (l <= 1e-6) throw std::runtime_error("os recuos laterais são maiores que a aresta");
        gp_Pnt c0 = p0.Translated(ev * off1), c1 = p1.Translated(ev * -off2);
        if (flip) {
            // dobra para o lado oposto: a referência passa a ser a outra face da chapa
            c0.Translate(n * -t);
            c1.Translate(n * -t);
            n.Reverse();
        }
        // tira lateral (seção da chapa na aresta): da face de referência até a oposta
        gp_Pnt b0 = c0.Translated(n * -t), b1 = c1.Translated(n * -t);
        TopoDS_Face strip = quad(c0, c1, b1, b0);
        // espessura medida: quanto a face lateral desce da face de referência (independe da entrada)
        double thick = 0;
        for (TopExp_Explorer vx(fb, TopAbs_VERTEX); vx.More(); vx.Next())
            thick = std::max(thick, gp_Vec(BRep_Tool::Pnt(TopoDS::Vertex(vx.Current())), emid).Dot(flip ? -n : n));
        for (double x : {l, thick, n.X(), n.Y(), n.Z(), u.X(), u.Y(), u.Z(), c0.X(), c0.Y(), c0.Z(), c1.X(), c1.Y(), c1.Z()}) info.push_back(x);
        double a = angle_deg * M_PI / 180.0;
        if (flat) {
            double dev = a * (r + k * t) + length;
            if (dev <= 1e-9) throw std::runtime_error("comprimento desenvolvido nulo");
            return wrap(BRepPrimAPI_MakePrism(strip, u * dev).Shape());
        }
        // dobra: a tira gira em torno do eixo no lado interno (raio r a partir da face de referência)
        gp_Dir axis(u.Crossed(n));
        gp_Pnt o = c0.Translated(n * r);
        TopoDS_Shape bend = BRepPrimAPI_MakeRevol(strip, gp_Ax1(o, axis), a).Shape();
        TopoDS_Shape tool = bend;
        if (length > 1e-9) {
            TopoDS_Face end = quad(rot_pt(c0, o, axis, a), rot_pt(c1, o, axis, a), rot_pt(b1, o, axis, a), rot_pt(b0, o, axis, a));
            gp_Vec d = u;
            gp_Trsf rt;
            rt.SetRotation(gp_Ax1(o, axis), a);
            d.Transform(rt);
            tool = BRepAlgoAPI_Fuse(bend, BRepPrimAPI_MakePrism(end, d * length).Shape()).Shape();
        }
        return wrap(tool);
    });
}

namespace {
// Trecho do caminho de uma aba em cadeia. Spline: `a` e `b` são o primeiro e o último ponto dela; reta e arco: -1.
struct TrechoCadeia {
    Handle(Geom_Curve) c;
    int a, b;
};

// Spline pelos pontos `a` a `b`; tangente nula deixa a ponta livre.
Handle(Geom_Curve) spline_da_cadeia(const std::vector<gp_Pnt>& p, int a, int b, const gp_Vec& ta, const gp_Vec& tb) {
    const int n = b - a + 1;
    Handle(TColgp_HArray1OfPnt) arr = new TColgp_HArray1OfPnt(1, n);
    for (int j = a; j <= b; ++j) arr->SetValue(j - a + 1, p[j]);
    GeomAPI_Interpolate ip(arr, Standard_False, 1e-6);
    const bool na_a = ta.Magnitude() > 1e-9, na_b = tb.Magnitude() > 1e-9;
    if (na_a || na_b) {
        TColgp_Array1OfVec tg(1, n);
        Handle(TColStd_HArray1OfBoolean) usa = new TColStd_HArray1OfBoolean(1, n, Standard_False);
        tg.Init(gp_Vec(1, 0, 0));
        if (na_a) tg.SetValue(1, ta), usa->SetValue(1, Standard_True);
        if (na_b) tg.SetValue(n, tb), usa->SetValue(n, Standard_True);
        ip.Load(tg, usa, Standard_True);
    }
    ip.Perform();
    if (!ip.IsDone()) throw std::runtime_error("não foi possível ajustar a curva da aresta");
    return ip.Curve();
}

// B579: cada spline do caminho nasce com as pontas livres, e na emenda com o trecho vizinho sobrava um cotovelo (0,6° e
// 1,7° na nervura de 2000 mm). A varredura vira a seção nele: de um lado abre um leque, do outro as duas metades da aba
// se sobrepõem (0,02 mm a 2 mm da linha), e o corpo, aprovado face a face, saía inválido ao juntar as faces do
// mesmo plano. Emenda com menos de 5° é lisa: a spline toma a tangente da reta ou do arco vizinho. Entre duas splines
// vale a do trecho com o passo mais longo na emenda: girar a ponta de um passo L em θ embarriga a curva L·θ·4/27, que é
// 0,4 mm num passo de 70 mm com 2,2° e 1 µm num de 0,3 mm. Acima de 5° é canto da peça e fica.
void alisar_emendas(const std::vector<gp_Pnt>& p, std::vector<TrechoCadeia>& t, bool fechada) {
    const size_t n = t.size();
    auto ponta = [](const TrechoCadeia& x, bool fim) {
        gp_Pnt q;
        gp_Vec d;
        x.c->D1(fim ? x.c->LastParameter() : x.c->FirstParameter(), q, d);
        return d.Magnitude() > 1e-12 ? d.Normalized() : gp_Vec();
    };
    std::vector<gp_Vec> ini(n), fim(n);
    for (size_t i = 0; i < n; ++i) {
        const size_t j = (i + 1) % n;
        if (j == i || (j == 0 && !fechada) || (t[i].a < 0 && t[j].a < 0)) continue;
        const gp_Vec u = ponta(t[i], true), v = ponta(t[j], false);
        if (u.Magnitude() < 0.5 || v.Magnitude() < 0.5 || u.Angle(v) > 5.0 * M_PI / 180.0) continue;
        const bool do_primeiro = t[i].a < 0 || (t[j].a >= 0 && p[t[i].b - 1].Distance(p[t[i].b]) > p[t[j].a].Distance(p[t[j].a + 1]));
        fim[i] = ini[j] = do_primeiro ? u : v;
    }
    for (size_t i = 0; i < n; ++i)
        if (t[i].a >= 0 && (ini[i].Magnitude() > 0.5 || fim[i].Magnitude() > 0.5)) t[i].c = spline_da_cadeia(p, t[i].a, t[i].b, ini[i], fim[i]);
}
}  // namespace

// Varre a seção `face` ao longo de uma cadeia plana de pontos (arestas retas e curvas em sequência,
// tangentes entre si). A polilinha é segmentada: vértices com desvio de direção menor que ~0,5°
// são reta; um trecho de vértices com desvio maior é a curva (arco, se os pontos caem num círculo,
// senão spline tangente aos trechos vizinhos). O caminho vira um fio de arestas exatas, e a
// varredura usa a normal da chapa como binormal fixa, o que mantém a seção em prumo mesmo nas
// retas (a spline única por todos os pontos oscilava na emenda reta-curva e arruinava o sólido).
std::unique_ptr<Shape> sm_chain_sweep(const Shape& face, rust::Slice<const double> pts, double nx, double ny, double nz) {
    return guard("aba em cadeia", [&] {
        // B559: cadeia exata (arestas do modelo, curva do sketch): o fio vem pronto, uma aresta por
        // trecho, sem refazer a curva a partir de amostras
        TopoDS_Wire caminho;
        bool fechada = false;
        if (e_curva_codificada(pts)) {
            caminho = wire_curva(pts);
            TopoDS_Vertex va, vb;
            TopExp::Vertices(caminho, va, vb);
            fechada = BRep_Tool::Pnt(va).Distance(BRep_Tool::Pnt(vb)) < 1e-6;
        } else {
        std::vector<gp_Pnt> p;
        for (size_t i = 0; i + 2 < pts.size(); i += 3) {
            gp_Pnt q(pts[i], pts[i + 1], pts[i + 2]);
            if (p.empty() || p.back().Distance(q) > 1e-6) p.push_back(q);
        }
        const int n = static_cast<int>(p.size());
        if (n < 2) throw std::runtime_error("cadeia com menos de dois pontos");
        std::vector<char> curved(n, 0);
        for (int i = 1; i + 1 < n; ++i) curved[i] = gp_Vec(p[i - 1], p[i]).Angle(gp_Vec(p[i], p[i + 1])) > 0.0087;
        BRepBuilderAPI_MakeWire w;
        std::vector<TrechoCadeia> trechos;
        auto interpola = [&](int a, int b) { trechos.push_back({spline_da_cadeia(p, a, b, gp_Vec(), gp_Vec()), a, b}); };
        // B566: um trecho de vértices "retos" (desvio de direção < 0,5° em cada um) só vira uma reta se
        // todos os pontos dele ficam a 1 µm dela. O desvio por vértice depende do passo da amostragem:
        // uma curva suave de raio grande amostrada fino passa em todos, e a reta da primeira à última
        // amostra ficava milímetros fora da curva. Senão é curva lisa pelos pontos.
        auto add_line = [&](int a, int b) {
            if (p[a].Distance(p[b]) <= 1e-6) return;
            const gp_Lin lin(p[a], gp_Dir(gp_Vec(p[a], p[b])));
            double pior = 0;
            for (int j = a + 1; j < b; ++j) pior = std::max(pior, lin.Distance(p[j]));
            if (pior < 1e-3) trechos.push_back({GC_MakeSegment(p[a], p[b]).Value(), -1, -1});
            else interpola(a, b);
        };
        // B579: cadeia fechada lisa (todos os vértices viram, a costura também): o caminho é a curva fechada inteira, não
        // "reta de um passo + curva + reta de um passo". Essas duas retas nas pontas dobram 3° na costura, para o lado
        // do centro; uma seção que fica desse lado (a aba para dentro de um furo) se sobrepõe nesse canto e a varredura
        // volta "command not done". Circunferência: dois arcos (um arco de ~360° também não varre); outra curva: spline
        // periódica pelos pontos.
        bool lisa_fechada = false;
        if (n >= 8 && p.front().Distance(p.back()) < 1e-6) {
            lisa_fechada = gp_Vec(p[n - 2], p[0]).Angle(gp_Vec(p[0], p[1])) > 0.0087;
            for (int j = 1; j + 1 < n && lisa_fechada; ++j) lisa_fechada = curved[j];
            // trechos retos longos entre pontos densos (o retângulo de cantos arredondados: lados de 80 mm e arcos de 1,5 mm):
            // a spline periódica pelos pontos ondularia nas retas; esses seguem o caminho de retas e curvas de baixo
            if (lisa_fechada) {
                std::vector<double> seg;
                for (int j = 0; j + 1 < n; ++j) seg.push_back(p[j].Distance(p[j + 1]));
                std::vector<double> ord = seg;
                std::nth_element(ord.begin(), ord.begin() + ord.size() / 2, ord.end());
                const double mediana = ord[ord.size() / 2];
                for (double d : seg) if (d > 8.0 * mediana) lisa_fechada = false;
            }
        }
        if (lisa_fechada) {
            const int m = (n - 1) / 2;
            bool circular = false;
            {
                GC_MakeCircle mc(p[0], p[m], p[(3 * (n - 1)) / 4]);
                if (mc.IsDone()) {
                    const gp_Circ c = mc.Value()->Circ();
                    double worst = 0;
                    for (int j = 0; j < n; ++j) worst = std::max(worst, std::abs(c.Distance(p[j])));
                    circular = worst < 1e-3;
                }
            }
            if (circular) {
                GC_MakeArcOfCircle a1(p[0], p[m / 2], p[m]), a2(p[m], p[(m + n - 1) / 2], p[n - 1]);
                if (!a1.IsDone() || !a2.IsDone()) throw std::runtime_error("não foi possível ajustar a circunferência da aresta");
                w.Add(BRepBuilderAPI_MakeEdge(a1.Value()).Edge());
                w.Add(BRepBuilderAPI_MakeEdge(a2.Value()).Edge());
            } else {
                Handle(TColgp_HArray1OfPnt) arr = new TColgp_HArray1OfPnt(1, n - 1);
                for (int j = 0; j + 1 < n; ++j) arr->SetValue(j + 1, p[j]);
                GeomAPI_Interpolate ip(arr, Standard_True, 1e-6);
                ip.Perform();
                if (!ip.IsDone()) throw std::runtime_error("não foi possível ajustar a curva fechada da aresta");
                w.Add(BRepBuilderAPI_MakeEdge(ip.Curve()).Edge());
            }
        }
        int i = lisa_fechada ? n : 0;  // ponto onde o próximo trecho começa
        while (i + 1 < n) {
            int c0 = i + 1;
            while (c0 < n - 1 && !curved[c0]) ++c0;
            if (c0 >= n - 1) {  // só retas até o fim
                add_line(i, n - 1);
                break;
            }
            int c1 = c0;
            while (c1 + 1 < n - 1 && curved[c1 + 1]) ++c1;
            if (c1 == c0) {  // quina isolada: duas retas se encontram
                add_line(i, c0);
                i = c0;
                continue;
            }
            add_line(i, c0);
            // curva de p[c0] a p[c1]
            bool ok = false;
            const int m = (c0 + c1) / 2;
            GC_MakeArcOfCircle arc(p[c0], p[m], p[c1]);
            if (arc.IsDone()) {
                Handle(Geom_TrimmedCurve) tc = arc.Value();
                Handle(Geom_Circle) circ = Handle(Geom_Circle)::DownCast(tc->BasisCurve());
                if (!circ.IsNull()) {
                    double rad = circ->Radius(), worst = 0;
                    for (int j = c0; j <= c1; ++j) worst = std::max(worst, std::abs(circ->Circ().Distance(p[j])));
                    // B566: erro absoluto (1 µm), nunca relativo ao raio: 0,2 % do raio aceitava
                    // pontos a mais de 1 mm do arco em raio grande
                    ok = worst < 1e-3;
                }
                if (ok) {
                    // B579: arco de mais de 180° (um furo redondo: a cadeia fechada é uma circunferência quase inteira) vai em
                    // dois arcos; a varredura de uma seção por um único arco de ~360° volta "command not done"
                    if (tc->LastParameter() - tc->FirstParameter() > M_PI && c1 - c0 >= 4) {
                        const int q1 = (c0 + m) / 2, q2 = (m + c1) / 2;
                        GC_MakeArcOfCircle a1(p[c0], p[q1], p[m]), a2(p[m], p[q2], p[c1]);
                        if (a1.IsDone() && a2.IsDone()) {
                            trechos.push_back({a1.Value(), -1, -1});
                            trechos.push_back({a2.Value(), -1, -1});
                        } else {
                            trechos.push_back({tc, -1, -1});
                        }
                    } else {
                        trechos.push_back({tc, -1, -1});
                    }
                }
            }
            if (!ok) interpola(c0, c1);
            i = c1;
        }
        fechada = p.front().Distance(p.back()) < 1e-6;
        alisar_emendas(p, trechos, fechada);
        for (const TrechoCadeia& t : trechos) w.Add(BRepBuilderAPI_MakeEdge(t.c).Edge());
        if (!w.IsDone()) throw std::runtime_error("cadeia de arestas inválida");
        caminho = w.Wire();
        }
        BRepOffsetAPI_MakePipeShell ps(caminho);
        ps.SetMode(gp_Dir(nx, ny, nz));
        ps.SetTransitionMode(BRepBuilderAPI_RoundCorner);
        // paredes retas de uma cadeia fechada saíam com 0,5 mm de ondulação com a tolerância padrão
        // (só na cadeia fechada: numa spline aberta a tolerância apertada fazia a varredura falhar, B529)
        if (fechada) {
            ps.SetTolerance(1e-6, 1e-6, 1e-4);
            ps.SetMaxDegree(8);
            ps.SetMaxSegments(300);
        }
        TopoDS_Wire prof;
        for (TopExp_Explorer ex(face.s, TopAbs_WIRE); ex.More(); ex.Next()) prof = TopoDS::Wire(ex.Current());
        if (prof.IsNull()) throw std::runtime_error("seção da aba sem contorno");
        ps.Add(prof);
        ps.Build();
        if (!ps.IsDone() || !ps.MakeSolid()) throw std::runtime_error("não foi possível varrer a seção ao longo da cadeia");
        TopoDS_Shape s = ps.Shape();
        if (!BRepCheck_Analyzer(s).IsValid()) s = costura_fechada(s);
        GProp_GProps props;
        BRepGProp::VolumeProperties(s, props);
        if (props.Mass() < 0) s.Reverse();
        return wrap(s);
    });
}

// Perfil plano deslocado para fora (d > 0) ou para dentro (d < 0).
std::unique_ptr<Shape> offset_face(const Shape& face, double d) {
    return guard("deslocar perfil", [&] {
        TopoDS_Shape result;
        for (TopExp_Explorer fe(face.s, TopAbs_FACE); fe.More(); fe.Next()) {
            BRepOffsetAPI_MakeOffset mo(TopoDS::Face(fe.Current()), GeomAbs_Arc);
            mo.Perform(d);
            if (!mo.IsDone()) throw std::runtime_error("não foi possível deslocar o perfil");
            TopoDS_Shape f = face_from_wires(mo.Shape());
            result = result.IsNull() ? f : BRepAlgoAPI_Fuse(result, f).Shape();
        }
        if (result.IsNull()) throw std::runtime_error("perfil vazio");
        return wrap(result);
    });
}

// Caixa com canto em o, eixo x (comprimento lx), normal z (lz); y = z × x (ly).
std::unique_ptr<Shape> box_tool(double ox, double oy, double oz, double xx, double xy, double xz, double zx, double zy, double zz, double lx, double ly, double lz) {
    return guard("caixa", [&] {
        gp_Ax2 ax(gp_Pnt(ox, oy, oz), gp_Dir(zx, zy, zz), gp_Dir(xx, xy, xz));
        return wrap(BRepPrimAPI_MakeBox(ax, lx, ly, lz).Shape());
    });
}

// Prisma de um polígono plano (pontos 3D achatados) ao longo do vetor (dx, dy, dz).
std::unique_ptr<Shape> poly_prism(rust::Slice<const double> pts, double dx, double dy, double dz) {
    return guard("prisma", [&] {
        BRepBuilderAPI_MakePolygon pg;
        for (size_t i = 0; i + 2 < pts.size(); i += 3) pg.Add(gp_Pnt(pts[i], pts[i + 1], pts[i + 2]));
        pg.Close();
        TopoDS_Face f = BRepBuilderAPI_MakeFace(pg.Wire(), Standard_True).Face();
        return wrap(BRepPrimAPI_MakePrism(f, gp_Vec(dx, dy, dz)).Shape());
    });
}

namespace {

// Trecho do contorno de uma tampa, no plano da chapa: x ao longo do desenvolvido, y ao longo da dobra.
struct TrechoPlano {
    Handle(Geom2d_BSplineCurve) c;
    gp_Pnt2d a, b;
};

Handle(Geom2d_BSplineCurve) no_plano_xy(const Handle(Geom_BSplineCurve)& g) {
    TColgp_Array1OfPnt2d p(1, g->NbPoles());
    TColStd_Array1OfReal w(1, g->NbPoles()), k(1, g->NbKnots());
    TColStd_Array1OfInteger m(1, g->NbKnots());
    for (int i = 1; i <= g->NbPoles(); ++i) {
        p(i) = gp_Pnt2d(g->Pole(i).X(), g->Pole(i).Y());
        w(i) = g->Weight(i);
    }
    for (int i = 1; i <= g->NbKnots(); ++i) {
        k(i) = g->Knot(i);
        m(i) = g->Multiplicity(i);
    }
    return new Geom2d_BSplineCurve(p, w, k, m, g->Degree(), Standard_False);
}

std::vector<TrechoPlano> trechos_do_laco(const TopoDS_Wire& w, const TopoDS_Face& f) {
    std::vector<TrechoPlano> v;
    for (BRepTools_WireExplorer x(w, f); x.More(); x.Next()) {
        double a, b;
        Handle(Geom_Curve) c = BRep_Tool::Curve(x.Current(), a, b);
        if (c.IsNull()) throw std::runtime_error("contorno sem curva");
        Handle(Geom_BSplineCurve) g = GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(c, a, b));
        if (g->IsPeriodic()) g->SetNotPeriodic();
        const bool volta = x.Orientation() == TopAbs_REVERSED;
        // curva fechada em si mesma vira duas: a face lateral de uma volta inteira teria costura
        const bool fecha = g->StartPoint().Distance(g->EndPoint()) < 1e-7;
        std::vector<Handle(Geom_BSplineCurve)> partes;
        if (fecha) {
            const double i = g->FirstParameter(), e = g->LastParameter(), meio = (i + e) / 2.;
            Handle(Geom_BSplineCurve) h = Handle(Geom_BSplineCurve)::DownCast(g->Copy());
            g->Segment(i, meio);
            h->Segment(meio, e);
            partes = {g, h};
        } else {
            partes = {g};
        }
        if (volta) std::reverse(partes.begin(), partes.end());
        for (auto& q : partes) {
            if (volta) q->Reverse();
            Handle(Geom2d_BSplineCurve) d = no_plano_xy(q);
            v.push_back({d, d->StartPoint(), d->EndPoint()});
        }
    }
    if (v.empty()) throw std::runtime_error("contorno vazio");
    return v;
}

// Enrola um sólido reto (no referencial da dobra: x desenvolvido, y ao longo da dobra, z a normal da
// chapa, com a face interna em z = 0). A fibra neutra mantém o comprimento: fi = x / ro, raio = r_in - z.
// Lança se o sólido não for um prisma ao longo de z: aí a conta do contorno não descreve a forma.
TopoDS_Shape enrola_prisma(const TopoDS_Shape& solido, double r_in, double ro) {
    const TopoDS_Shape s = unify(solido);
    Bnd_Box bb;
    BRepBndLib::AddOptimal(s, bb, Standard_False, Standard_False);
    double x0, y0, z0, x1, y1, z1;
    bb.Get(x0, y0, z0, x1, y1, z1);
    std::vector<TopoDS_Face> topo, base;
    for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) {
        const TopoDS_Face f = TopoDS::Face(e.Current());
        BRepAdaptor_Surface a(f);
        if (a.GetType() != GeomAbs_Plane || std::abs(std::abs(a.Plane().Axis().Direction().Z()) - 1.) > 1e-9) continue;
        const double z = a.Plane().Location().Z();
        if (std::abs(z - z1) < 1e-5) topo.push_back(f);
        if (std::abs(z - z0) < 1e-5) base.push_back(f);
    }
    if (topo.size() != 1 || base.size() != 1) throw std::runtime_error("a peça não é um prisma na zona da dobra");
    GProp_GProps gt, gb, gv;
    BRepGProp::SurfaceProperties(topo[0], gt);
    BRepGProp::SurfaceProperties(base[0], gb);
    BRepGProp::VolumeProperties(s, gv);
    const double area = std::abs(gt.Mass()), h = z1 - z0;
    const gp_Pnt ct = gt.CentreOfMass(), cb = gb.CentreOfMass();
    if (std::abs(area - std::abs(gb.Mass())) > 1e-5 * area + 1e-7 || std::hypot(ct.X() - cb.X(), ct.Y() - cb.Y()) > 1e-4 ||
        std::abs(std::abs(gv.Mass()) - area * h) > 1e-5 * area * h + 1e-7)
        throw std::runtime_error("a peça não é um prisma na zona da dobra");

    const double re = r_in - z0, ri = r_in - z1;
    if (ri <= 1e-6) throw std::runtime_error("a peça passa do eixo da dobra");
    const double fm = (x0 + x1) / 2. / ro;
    // a costura do cilindro fica do lado oposto ao da peça
    const gp_Ax3 eixo(gp_Pnt(0., 0., r_in), gp_Dir(0., -1., 0.), gp_Dir(-std::sin(fm), 0., std::cos(fm)));
    const auto u_de = [&](double x) { return x / ro - fm + M_PI; };
    const double raios[2] = {re, ri};
    Handle(Geom_CylindricalSurface) cil[2] = {new Geom_CylindricalSurface(eixo, re), new Geom_CylindricalSurface(eixo, ri)};

    BRepBuilderAPI_Sewing cose(1e-5);
    BRep_Builder bb3;
    std::vector<TopoDS_Wire> lacos;
    const TopoDS_Wire fora = BRepTools::OuterWire(topo[0]);
    lacos.push_back(fora);
    for (TopExp_Explorer e(topo[0], TopAbs_WIRE); e.More(); e.Next())
        if (!e.Current().IsSame(fora)) lacos.push_back(TopoDS::Wire(e.Current()));
    std::vector<TopoDS_Wire> contorno[2];
    for (const auto& laco : lacos) {
        const auto trechos = trechos_do_laco(laco, topo[0]);
        BRepBuilderAPI_MakeWire mw[2];
        for (const auto& t : trechos) {
            // reta ao longo da dobra ou do desenvolvido: reta e arco exatos; o resto acompanha o cilindro
            const bool reto = t.c->Degree() == 1 && t.c->NbPoles() == 2;
            const bool x_fixo = reto && std::abs(t.a.X() - t.b.X()) < 1e-9, y_fixo = reto && std::abs(t.a.Y() - t.b.Y()) < 1e-9;
            TopoDS_Edge e[2];
            for (int k = 0; k < 2; ++k) {
                if (x_fixo || y_fixo) {
                    double p0 = x_fixo ? -t.a.Y() : u_de(t.a.X()), p1 = x_fixo ? -t.b.Y() : u_de(t.b.X());
                    if (p0 > p1) std::swap(p0, p1);
                    Handle(Geom2d_Line) l = x_fixo ? new Geom2d_Line(gp_Pnt2d(u_de(t.a.X()), 0.), gp_Dir2d(0., 1.)) : new Geom2d_Line(gp_Pnt2d(0., -t.a.Y()), gp_Dir2d(1., 0.));
                    e[k] = BRepBuilderAPI_MakeEdge(l, cil[k], p0, p1).Edge();
                    Handle(Geom_Curve) c3 = x_fixo ? cil[k]->UIso(u_de(t.a.X())) : cil[k]->VIso(-t.a.Y());
                    bb3.UpdateEdge(e[k], c3, 1e-7);
                    bb3.Range(e[k], p0, p1);
                } else {
                    Handle(Geom2d_BSplineCurve) c = Handle(Geom2d_BSplineCurve)::DownCast(t.c->Copy());
                    for (int i = 1; i <= c->NbPoles(); ++i) c->SetPole(i, gp_Pnt2d(u_de(c->Pole(i).X()), -c->Pole(i).Y()));
                    e[k] = BRepBuilderAPI_MakeEdge(c, cil[k]).Edge();
                    if (!BRepLib::BuildCurve3d(e[k], 1e-6)) throw std::runtime_error("curva da dobra não calculada");
                }
                mw[k].Add(e[k]);
                if (!mw[k].IsDone()) throw std::runtime_error("contorno da dobra aberto");
            }
            const auto ponto = [&](const gp_Pnt2d& p, int k) { return cil[k]->Value(u_de(p.X()), -p.Y()); };
            if (x_fixo) {
                cose.Add(quad(ponto(t.a, 0), ponto(t.b, 0), ponto(t.b, 1), ponto(t.a, 1)));
            } else if (y_fixo) {
                BRepBuilderAPI_MakeWire q(e[0], BRepBuilderAPI_MakeEdge(ponto(t.b, 0), ponto(t.b, 1)).Edge(), e[1], BRepBuilderAPI_MakeEdge(ponto(t.a, 1), ponto(t.a, 0)).Edge());
                cose.Add(BRepBuilderAPI_MakeFace(gp_Pln(ponto(t.a, 0), gp_Dir(0., 1., 0.)), q.Wire(), Standard_True).Face());
            } else {
                cose.Add(BRepFill::Face(e[0], e[1]));
            }
        }
        for (int k = 0; k < 2; ++k) contorno[k].push_back(mw[k].Wire());
    }
    for (int k = 0; k < 2; ++k) {
        BRepBuilderAPI_MakeFace mf(cil[k], contorno[k][0], Standard_True);
        for (size_t i = 1; i < contorno[k].size(); ++i) mf.Add(contorno[k][i]);
        ShapeFix_Face fx(mf.Face());
        fx.FixOrientation();
        cose.Add(fx.Face());
    }
    cose.Perform();
    TopExp_Explorer casca(cose.SewedShape(), TopAbs_SHELL);
    if (!casca.More()) throw std::runtime_error("a peça enrolada não fechou");
    TopoDS_Solid r = BRepBuilderAPI_MakeSolid(TopoDS::Shell(casca.Current())).Solid();
    BRepLib::OrientClosedSolid(r);
    // integração adaptativa: a padrão erra 0,2% na lateral regrada de um semicírculo
    GProp_GProps gr;
    BRepGProp::VolumeProperties(r, gr, 1e-6);
    const double esperado = area / ro * (raios[0] * raios[0] - raios[1] * raios[1]) / 2.;
    if (std::abs(gr.Mass() - esperado) > 1e-4 * esperado + 1e-6 || !BRepCheck_Analyzer(r).IsValid()) {
        throw std::runtime_error("a peça enrolada não confere");
    }
    return r;
}

}  // namespace

// Leva ao arco da dobra uma peça que está sobre a zona da dobra planificada, com a geometria exata
// (cilindros, planos e regradas), em vez de fatias. `d`: origem, direção do desenvolvido e normal (9
// números), raio interno e raio neutro.
std::unique_ptr<Shape> enrola_dobra(const Shape& s, rust::Slice<const double> d) {
    return guard("enrolar na dobra", [&] {
        if (d.size() != 11) throw std::runtime_error("dados da dobra incompletos");
        const gp_Ax3 ref(gp_Pnt(d[0], d[1], d[2]), gp_Dir(d[6], d[7], d[8]), gp_Dir(d[3], d[4], d[5]));
        gp_Trsf t;
        t.SetTransformation(ref);
        const TopoDS_Shape local = BRepBuilderAPI_Transform(s.s, t, Standard_True).Shape();
        TopoDS_Compound c;
        BRep_Builder b;
        b.MakeCompound(c);
        TopoDS_Shape unico;
        int n = 0;
        for (TopExp_Explorer e(local, TopAbs_SOLID); e.More(); e.Next(), ++n) {
            unico = enrola_prisma(e.Current(), d[9], d[10]);
            b.Add(c, unico);
        }
        if (n == 0) throw std::runtime_error("nada para enrolar");
        return wrap(BRepBuilderAPI_Transform(n == 1 ? unico : TopoDS_Shape(c), t.Inverted(), Standard_True).Shape());
    });
}

// Enchimento das frestas entre `peca` e `corpo`: para cada face plana de `peca` virada para uma face paralela
// de `corpo` a menos de `max`, o prisma que vai de uma à outra. Vazio quando não há fresta.
std::unique_ptr<Shape> enchimento_de_fresta(const Shape& peca, const Shape& corpo, double max) {
    return guard("fechar fresta", [&] {
        struct Lado {
            TopoDS_Face f;
            gp_Pnt p;
            gp_Dir n;
            Bnd_Box b;
        };
        const auto planas = [](const TopoDS_Shape& s) {
            std::vector<Lado> v;
            for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) {
                const TopoDS_Face f = TopoDS::Face(e.Current());
                BRepAdaptor_Surface a(f);
                if (a.GetType() != GeomAbs_Plane) continue;
                gp_Dir n = a.Plane().Axis().Direction();
                if (!a.Plane().Direct()) n.Reverse();
                if (f.Orientation() == TopAbs_REVERSED) n.Reverse();
                Lado l{f, a.Plane().Location(), n, {}};
                BRepBndLib::AddOptimal(f, l.b, Standard_False, Standard_False);
                v.push_back(l);
            }
            return v;
        };
        TopoDS_Compound c;
        BRep_Builder bb;
        bb.MakeCompound(c);
        const auto do_corpo = planas(corpo.s);
        for (const auto& a : planas(peca.s)) {
            double g = 0.;
            for (const auto& b : do_corpo) {
                if (a.n.Dot(b.n) > -1. + 1e-9) continue;
                const double d = gp_Vec(a.p, b.p).Dot(gp_Vec(a.n));
                if (d <= 1e-7 || d > max || d <= g) continue;
                // as duas caixas precisam se encarar numa área, não só numa quina
                double p[6], q[6];
                a.b.Get(p[0], p[1], p[2], p[3], p[4], p[5]);
                b.b.Get(q[0], q[1], q[2], q[3], q[4], q[5]);
                int comum = 0;
                bool longe = false;
                for (int i = 0; i < 3; ++i) {
                    const double w = std::min(p[i + 3], q[i + 3]) - std::max(p[i], q[i]);
                    comum += w > 1e-2;
                    longe |= w < -2. * max;
                }
                if (!longe && comum >= 2) g = d;
            }
            if (g > 0.) bb.Add(c, BRepPrimAPI_MakePrism(a.f, gp_Vec(a.n) * g).Shape());
        }
        return wrap(c);
    });
}

// B566: curva exata de um trecho só aparada entre os pontos dela mais perto de (a) e de (b), no
// sentido de (a) para (b). Serve para a linha de dobra da aba por superfície seguir a aresta exata da web
// só no trecho das amostras.
rust::Vec<double> curva_aparada(rust::Slice<const double> v, double ax, double ay, double az, double bx, double by, double bz) {
    return guard("aparar curva", [&] {
        TopoDS_Wire w = wire_curva(v);
        TopoDS_Edge e;
        int n = 0;
        for (TopExp_Explorer x(w, TopAbs_EDGE); x.More(); x.Next(), ++n) e = TopoDS::Edge(x.Current());
        if (n != 1) throw std::runtime_error("a curva a aparar precisa ter um trecho só");
        double f, l;
        Handle(Geom_Curve) g = BRep_Tool::Curve(e, f, l);
        if (g.IsNull()) throw std::runtime_error("trecho sem curva 3D");
        auto param = [&](const gp_Pnt& p) {
            GeomAPI_ProjectPointOnCurve pr(p, g, f, l);
            if (pr.NbPoints() == 0) throw std::runtime_error("o ponto não projeta na curva");
            return pr.LowerDistanceParameter();
        };
        double u0 = param(gp_Pnt(ax, ay, az)), u1 = param(gp_Pnt(bx, by, bz));
        if (std::abs(u1 - u0) < 1e-12) throw std::runtime_error("trecho aparado nulo");
        TopoDS_Edge t = BRepBuilderAPI_MakeEdge(g, std::min(u0, u1), std::max(u0, u1)).Edge();
        rust::Vec<double> out;
        codifica_aresta(t, out);
        return out;
    });
}

// B566: cada ponto (x, y, z em sequência) levado ao ponto mais perto da curva (de todos os trechos). Ponto
// além de uma ponta (sem projeção ortogonal no trecho) vai para a ponta mais perto: antes ficava onde
// estava, fora da curva, e uma amostra da OML um pouco além do canto da web virava zigue-zague na linha de
// dobra (a planificada da corda 10 saía com 1/4 do volume, válida e sem erro).
// Comprimento da curva e, para cada distância `s` do começo dela, o ponto e a tangente unitária.
rust::Vec<double> curva_ao_longo(rust::Slice<const double> v, rust::Slice<const double> s) {
    return guard("andar pela curva", [&] {
        const std::vector<TopoDS_Edge> es = arestas_da_curva(v);
        if (es.empty()) throw std::runtime_error("curva vazia");
        std::vector<double> comp;
        double total = 0;
        for (const TopoDS_Edge& e : es) {
            BRepAdaptor_Curve c(e);
            comp.push_back(GCPnts_AbscissaPoint::Length(c, 1e-7));
            total += comp.back();
        }
        if (total < 1e-9) throw std::runtime_error("curva de comprimento zero");
        rust::Vec<double> out;
        out.push_back(total);
        for (double x : s) {
            size_t k = 0;
            while (k + 1 < es.size() && x >= comp[k] - 1e-7) x -= comp[k], ++k;
            x = std::min(std::max(x, 0.0), comp[k]);
            BRepAdaptor_Curve c(es[k]);
            const bool rev = es[k].Orientation() == TopAbs_REVERSED;
            GCPnts_AbscissaPoint ap(1e-7, c, rev ? -x : x, rev ? c.LastParameter() : c.FirstParameter());
            if (!ap.IsDone()) throw std::runtime_error("não foi possível medir a distância na curva");
            gp_Pnt p;
            gp_Vec d;
            c.D1(ap.Parameter(), p, d);
            if (d.Magnitude() < 1e-12) throw std::runtime_error("a curva não tem direção num dos pontos");
            if (rev) d.Reverse();
            d.Normalize();
            for (double q : {p.X(), p.Y(), p.Z(), d.X(), d.Y(), d.Z()}) out.push_back(q);
        }
        return out;
    });
}

rust::Vec<double> curva_projeta(rust::Slice<const double> v, rust::Slice<const double> pts) {
    return guard("projetar na curva", [&] {
        std::vector<TopoDS_Edge> es = arestas_da_curva(v);
        if (es.empty()) throw std::runtime_error("curva vazia");
        struct Trecho {
            Handle(Geom_Curve) g;
            double f, l;
        };
        std::vector<Trecho> ts;
        for (const TopoDS_Edge& e : es) {
            double f, l;
            TopLoc_Location loc;
            Handle(Geom_Curve) g0 = BRep_Tool::Curve(e, loc, f, l);
            if (g0.IsNull()) throw std::runtime_error("trecho sem curva 3D");
            ts.push_back(Trecho{Handle(Geom_Curve)::DownCast(g0->Transformed(loc.Transformation())), f, l});
        }
        std::vector<GeomAPI_ProjectPointOnCurve> prs(ts.size());
        for (size_t k = 0; k < ts.size(); ++k) prs[k].Init(ts[k].g, ts[k].f, ts[k].l);
        rust::Vec<double> out;
        for (size_t i = 0; i + 2 < pts.size(); i += 3) {
            const gp_Pnt p(pts[i], pts[i + 1], pts[i + 2]);
            gp_Pnt best = p;
            double dmin = std::numeric_limits<double>::max();
            for (size_t k = 0; k < ts.size(); ++k) {
                prs[k].Perform(p);
                if (prs[k].NbPoints() > 0 && prs[k].LowerDistance() < dmin) dmin = prs[k].LowerDistance(), best = prs[k].NearestPoint();
                for (double u : {ts[k].f, ts[k].l}) {
                    const gp_Pnt q = ts[k].g->Value(u);
                    if (q.Distance(p) < dmin) dmin = q.Distance(p), best = q;
                }
            }
            out.push_back(best.X());
            out.push_back(best.Y());
            out.push_back(best.Z());
        }
        return out;
    });
}

namespace {
// B566: o deslocamento exato de um trecho (Geom_OffsetCurve) aproximado por B-spline. A tolerância é
// relativa ao comprimento (1e-9 dele, nunca menos que 1e-7 mm): pedir 1e-7 mm numa curva de 2 m já é pedir
// 5e-11 do tamanho, a aproximação desistia, a curva recuada sumia em peça grande e a aba voltava à
// polilinha (7,6 % de volume a menos na aba da corda de 10 m). A continuidade pedida é a que o deslocamento
// tem: o de uma B-spline cúbica C2 é só C1 (a normal depende da derivada), e pedir C2 obrigava a
// aproximação a alisar cada nó, com erro que cresce com a peça. Reta deslocada é a reta transladada.
Handle(Geom_Curve) aproxima_deslocamento(const Handle(Geom_OffsetCurve)& oc, const Handle(Geom_TrimmedCurve)& base) {
    GeomAdaptor_Curve ab(base);
    if (ab.GetType() == GeomAbs_Line) {
        const double u = base->FirstParameter();
        return Handle(Geom_Curve)::DownCast(base->Translated(base->Value(u), oc->Value(u)));
    }
    const double comp = GCPnts_AbscissaPoint::Length(ab);
    const double tol = std::max(1e-7, 1e-9 * comp), aceita = std::max(1e-5, 1e-8 * comp);
    int nos = 1;
    if (Handle(Geom_BSplineCurve) bs = Handle(Geom_BSplineCurve)::DownCast(base->BasisCurve())) nos = bs->NbKnots();
    const int segmentos = std::max(200, 8 * nos);
    std::vector<GeomAbs_Shape> conts;
    const GeomAbs_Shape c0 = base->BasisCurve()->Continuity();
    if (c0 >= GeomAbs_C3) conts.push_back(GeomAbs_C2);
    if (c0 >= GeomAbs_C2) conts.push_back(GeomAbs_C1);
    conts.push_back(GeomAbs_C0);
    double pior = -1;
    for (GeomAbs_Shape c : conts) {
        GeomConvert_ApproxCurve ap(oc, tol, c, segmentos, 9);
        if (!ap.HasResult()) continue;
        if (ap.MaxError() <= aceita) return ap.Curve();
        pior = ap.MaxError();
    }
    std::ostringstream m;
    m << "o deslocamento da curva saiu impreciso (erro " << pior << " mm em " << comp << " mm de curva)";
    throw std::runtime_error(m.str());
}
}  // namespace

// B566: cada trecho da curva (plana, no plano de normal n) deslocado de d no plano, para o lado de
// tangente × n (d > 0) ou o oposto (d < 0). O deslocamento de uma curva é a Geom_OffsetCurve; ela vira
// B-spline por aproximação (aproxima_deslocamento; a codificação da ponte só leva retas, cônicas e
// B-splines). As pontas do trecho deslocado são as pontas deslocadas na normal: a aproximação as mantém.
//
// Cadeia de vários trechos: onde dois trechos não são exatamente tangentes, os deslocamentos não se
// encontram. Do lado de fora do canto sobra uma fresta, fechada por um arco de raio |d| com centro no canto
// (é o que o deslocamento de verdade faz: os pontos a |d| do canto) e tangente aos dois; do lado de dentro os
// dois se cruzam e cada um é aparado no cruzamento. A cadeia deslocada sai contínua, sem voltar à polilinha.
rust::Vec<double> curva_deslocada(rust::Slice<const double> v, double nx, double ny, double nz, double d) {
    return guard("deslocar curva no plano", [&] {
        std::vector<TopoDS_Edge> es = arestas_da_curva(v);
        if (es.empty()) throw std::runtime_error("curva vazia");
        const gp_Dir n(nx, ny, nz);
        struct Desl {
            Handle(Geom_Curve) c;
            double f, l;
            gp_Vec tan_fim;
        };
        std::vector<Desl> ds;
        for (const TopoDS_Edge& e : es) {
            double f, l;
            TopLoc_Location loc;
            Handle(Geom_Curve) g0 = BRep_Tool::Curve(e, loc, f, l);
            if (g0.IsNull()) throw std::runtime_error("trecho sem curva 3D");
            Handle(Geom_Curve) g = Handle(Geom_Curve)::DownCast(g0->Transformed(loc.Transformation()));
            Handle(Geom_TrimmedCurve) tc = new Geom_TrimmedCurve(g, f, l);
            if (e.Orientation() == TopAbs_REVERSED) tc->Reverse();
            Handle(Geom_OffsetCurve) oc = new Geom_OffsetCurve(tc, d, n);
            // o lado do deslocamento é conferido no começo do trecho (o comentário do cabeçalho fala em
            // n × tangente; o medido no 8.0.1 é tangente × n): o contrato desta função é tangente × n
            {
                gp_Pnt p0;
                gp_Vec t0;
                tc->D1(tc->FirstParameter(), p0, t0);
                gp_Vec lado = t0.Crossed(gp_Vec(n));
                if (lado.Magnitude() < 1e-12) throw std::runtime_error("a curva não está no plano do deslocamento");
                gp_Pnt quer = p0.Translated(lado.Normalized() * d);
                if (oc->Value(tc->FirstParameter()).Distance(quer) > 0.5 * std::abs(d)) oc = new Geom_OffsetCurve(tc, -d, n);
            }
            Handle(Geom_Curve) ap = aproxima_deslocamento(oc, tc);
            gp_Pnt p1;
            gp_Vec t1;
            tc->D1(tc->LastParameter(), p1, t1);
            ds.push_back(Desl{ap, ap->FirstParameter(), ap->LastParameter(), t1.Normalized()});
        }
        // emendas: fresta vira arco; cruzamento apara os dois
        std::vector<std::pair<Handle(Geom_Curve), std::pair<double, double>>> pecas;
        const double junta = std::max(1e-7, 1e-9 * std::abs(d));
        for (size_t i = 0; i < ds.size(); ++i) {
            if (i + 1 < ds.size()) {
                Desl &a = ds[i], &b = ds[i + 1];
                const gp_Pnt e = a.c->Value(a.l), s0 = b.c->Value(b.f);
                if (e.Distance(s0) > junta) {
                    if (gp_Vec(e, s0).Dot(a.tan_fim) > 0) {
                        // fresta do lado de fora do canto: arco tangente ao fim de a, até o começo de b
                        GC_MakeArcOfCircle arc(e, a.tan_fim, s0);
                        if (!arc.IsDone()) throw std::runtime_error("não foi possível fechar a emenda da curva deslocada");
                        Handle(Geom_TrimmedCurve) ac = arc.Value();
                        pecas.push_back({a.c, {a.f, a.l}});
                        pecas.push_back({ac, {ac->FirstParameter(), ac->LastParameter()}});
                        continue;
                    }
                    // cruzamento do lado de dentro: os dois trechos são aparados onde se encontram
                    GeomAPI_ExtremaCurveCurve ex(a.c, b.c, a.f, a.l, b.f, b.l);
                    double ua = -1, ub = -1, melhor = std::numeric_limits<double>::max();
                    for (int k = 1; k <= ex.NbExtrema(); ++k) {
                        double u1, u2;
                        ex.Parameters(k, u1, u2);
                        if (ex.Distance(k) < melhor) melhor = ex.Distance(k), ua = u1, ub = u2;
                    }
                    if (melhor > std::max(1e-6, 1e-8 * std::abs(d)) || ua <= a.f || ub >= b.l)
                        throw std::runtime_error("os trechos deslocados da cadeia não se encontram: o deslocamento é maior que a curva perto do canto");
                    a.l = ua;
                    b.f = ub;
                }
            }
            pecas.push_back({ds[i].c, {ds[i].f, ds[i].l}});
        }
        rust::Vec<double> out;
        out.push_back(std::numeric_limits<double>::quiet_NaN());
        out.push_back(static_cast<double>(pecas.size()));
        for (auto& pc : pecas) {
            TopoDS_Edge t = BRepBuilderAPI_MakeEdge(pc.first, pc.second.first, pc.second.second).Edge();
            rust::Vec<double> um;
            codifica_aresta(t, um);
            // pula o cabeçalho [NaN, 1] de cada trecho
            for (size_t i = 2; i < um.size(); ++i) out.push_back(um[i]);
        }
        return out;
    });
}

// B566: face plana limitada por uma curva fechada (trechos exatos encadeados).
std::unique_ptr<Shape> face_curva(rust::Slice<const double> v) {
    return guard("face pela curva", [&] {
        TopoDS_Wire w = wire_curva(v);
        if (!w.Closed()) throw std::runtime_error("a curva da face não fecha");
        BRepBuilderAPI_MakeFace mf(w, Standard_True);
        if (!mf.IsDone()) throw std::runtime_error("a curva da face não é plana");
        TopoDS_Face fc = mf.Face();
        ShapeFix_Face sf(fc);
        sf.Perform();
        return wrap(sf.Face());
    });
}

// ---------------------------------------------------------------- B566: diagnóstico de fusão
namespace {
void diag_forma(std::ostringstream& o, const char* nome, const TopoDS_Shape& s) {
    BRepCheck_Analyzer an(s);
    int nf = 0, ne = 0, nv = 0, nso = 0, nsh = 0;
    for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) ++nf;
    for (TopExp_Explorer e(s, TopAbs_EDGE); e.More(); e.Next()) ++ne;
    for (TopExp_Explorer e(s, TopAbs_VERTEX); e.More(); e.Next()) ++nv;
    for (TopExp_Explorer e(s, TopAbs_SOLID); e.More(); e.Next()) ++nso;
    for (TopExp_Explorer e(s, TopAbs_SHELL); e.More(); e.Next()) ++nsh;
    ShapeAnalysis_ShapeTolerance st;
    GProp_GProps g;
    BRepGProp::VolumeProperties(s, g);
    o << nome << ": tipo " << int(s.ShapeType()) << " valida " << an.IsValid() << " solidos " << nso << " cascas " << nsh << " faces " << nf << " arestas " << ne
      << " vertices " << nv << " tolmax " << st.Tolerance(s, 1) << " tolmed " << st.Tolerance(s, 0) << " volume " << g.Mass() << "\n";
    // faces por tipo de superfície (código do GeomAbs_SurfaceType × quantidade)
    int tipos[12] = {0};
    for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) tipos[std::min(int(BRepAdaptor_Surface(TopoDS::Face(e.Current())).GetType()), 11)]++;
    o << "  tipos de superficie:";
    for (int j = 0; j < 12; ++j)
        if (tipos[j]) o << " " << j << "x" << tipos[j];
    o << "\n";
    if (an.IsValid()) return;
    int listados = 0;
    for (TopAbs_ShapeEnum t : {TopAbs_SOLID, TopAbs_SHELL, TopAbs_FACE, TopAbs_WIRE, TopAbs_EDGE, TopAbs_VERTEX}) {
        TopTools_IndexedMapOfShape m;
        TopExp::MapShapes(s, t, m);
        for (int i = 1; i <= m.Extent() && listados < 40; ++i) {
            Handle(BRepCheck_Result) r = an.Result(m(i));
            if (r.IsNull()) continue;
            std::ostringstream st2;
            for (BRepCheck_ListIteratorOfListOfStatus it(r->Status()); it.More(); it.Next())
                if (it.Value() != BRepCheck_NoError) st2 << " " << int(it.Value());
            for (r->InitContextIterator(); r->MoreShapeInContext(); r->NextShapeInContext())
                for (BRepCheck_ListIteratorOfListOfStatus it(r->StatusOnShape()); it.More(); it.Next())
                    if (it.Value() != BRepCheck_NoError) st2 << " c" << int(it.Value());
            if (st2.str().empty()) continue;
            ++listados;
            o << "  sub tipo " << int(t) << " #" << i << ":" << st2.str();
            if (t == TopAbs_FACE) o << " superficie " << int(BRepAdaptor_Surface(TopoDS::Face(m(i))).GetType());
            if (t == TopAbs_EDGE) {
                const TopoDS_Edge& e = TopoDS::Edge(m(i));
                o << " tol " << BRep_Tool::Tolerance(e) << " curva " << int(BRepAdaptor_Curve(e).GetType());
                TopoDS_Vertex va, vb;
                TopExp::Vertices(e, va, vb);
                if (!va.IsNull()) {
                    gp_Pnt p = BRep_Tool::Pnt(va);
                    o << " em (" << p.X() << ", " << p.Y() << ", " << p.Z() << ")";
                }
            }
            if (t == TopAbs_VERTEX) {
                gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(m(i)));
                o << " tol " << BRep_Tool::Tolerance(TopoDS::Vertex(m(i))) << " em (" << p.X() << ", " << p.Y() << ", " << p.Z() << ")";
            }
            o << "\n";
        }
    }
}
}  // namespace

// Relatório de uma fusão que falha: a análise de cada argumento (tipo, validade, tolerâncias e as
// subformas reprovadas com o código do `BRepCheck`), o analisador de argumentos da booleana e a fusão
// repetida com tolerância difusa crescente. Só para diagnóstico (testes e investigação).
rust::String diag_fusao(const Shape& a, const Shape& b) {
    std::ostringstream o;
    o.precision(6);
    try {
        diag_forma(o, "A", a.s);
        diag_forma(o, "B", b.s);
        BOPAlgo_ArgumentAnalyzer aa;
        aa.SetShape1(a.s);
        aa.SetShape2(b.s);
        aa.OperationType() = BOPAlgo_FUSE;
        aa.ArgumentTypeMode() = Standard_True;
        aa.SelfInterMode() = Standard_True;
        aa.SmallEdgeMode() = Standard_True;
        aa.RebuildFaceMode() = Standard_True;
        aa.TangentMode() = Standard_True;
        aa.MergeVertexMode() = Standard_True;
        aa.MergeEdgeMode() = Standard_True;
        aa.ContinuityMode() = Standard_True;
        aa.CurveOnSurfaceMode() = Standard_True;
        aa.Perform();
        o << "analisador: falhas " << aa.HasFaulty() << "\n";
        int n = 0;
        for (const BOPAlgo_CheckResult& c : aa.GetCheckResult()) {
            if (++n > 30) break;
            o << "  estado " << int(c.GetCheckStatus()) << " dist1 " << c.GetMaxDistance1() << " dist2 " << c.GetMaxDistance2() << " formas1 " << c.GetFaultyShapes1().Extent()
              << " formas2 " << c.GetFaultyShapes2().Extent() << "\n";
        }
        for (double fz : {0.0, 1e-4, 1e-3, 1e-2}) {
            TopTools_ListOfShape args, tools;
            args.Append(a.s);
            tools.Append(b.s);
            BRepAlgoAPI_Fuse f;
            f.SetArguments(args);
            f.SetTools(tools);
            f.SetNonDestructive(Standard_True);
            if (fz > 0) f.SetFuzzyValue(fz);
            f.Build();
            o << "fusao difusa " << fz << ": erros " << f.HasErrors() << " avisos " << f.HasWarnings();
            if (f.HasWarnings()) {
                std::ostringstream w;
                f.DumpWarnings(w);
                std::string ws = w.str();
                for (char& ch : ws)
                    if (ch == '\n') ch = '|';
                o << " [" << ws.substr(0, 400) << "]";
            }
            o << "\n";
            if (!f.HasErrors()) {
                diag_forma(o, "  resultado", f.Shape());
                diag_forma(o, "  unificado", unify(f.Shape()));
            }
        }
    } catch (const Standard_Failure& e) {
        o << "excecao " << e.GetMessageString() << "\n";
    }
    return rust::String(o.str());
}

}  // namespace fenkra

namespace fenkra {

namespace {

// Pontos de uma face a 30-70 % da caixa UV e dentro do contorno (uma grade 3 x 3): onde a face encosta noutra
// forma, todos eles encostam; nas bordas a face de uma dobra sempre toca a vizinha, por isso ficam de fora.
std::vector<gp_Pnt> amostras_internas(const TopoDS_Face& f) {
    std::vector<gp_Pnt> v;
    double u1, u2, v1, v2;
    BRepTools::UVBounds(f, u1, u2, v1, v2);
    BRepAdaptor_Surface su(f);
    for (double a : {0.3, 0.5, 0.7})
        for (double b : {0.3, 0.5, 0.7}) {
            const double u = u1 + (u2 - u1) * a, w = v1 + (v2 - v1) * b;
            if (BRepClass_FaceClassifier(f, gp_Pnt2d(u, w), 1e-6).State() == TopAbs_IN) v.push_back(su.Value(u, w));
        }
    return v;
}

// A face encosta em `alvo` (a menos de `tol`) em todos os pontos internos?
bool encosta(const TopoDS_Face& f, const TopoDS_Shape& alvo, double tol) {
    const std::vector<gp_Pnt> pts = amostras_internas(f);
    if (pts.empty()) return false;
    for (const gp_Pnt& p : pts) {
        BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(p).Vertex(), alvo);
        if (!d.IsDone() || d.Value() > tol) return false;
    }
    return true;
}

// B589: une sem costurar. A borda da chapa e o caminho da dobra são duas aproximações da mesma curva; quando a
// chapa é a seção de um loft elas se afastam mais que a malha fina aceita, e a aresta costurada com essa folga
// tessela errado. Aqui as faces planas da chapa são refeitas com as próprias arestas da aba no lugar da borda
// antiga: as duas peças passam a dividir a mesma aresta e não sobra folga. `a_sai` e `b_liga` são as faces que
// somem. `img_a` recebe a face que ficou no lugar de cada face da chapa. Devolve nulo quando não se aplica (borda
// trocada só em parte, face que não é plana, laço da aba aberto ou fora do plano, mais de `tol` entre as bordas).
TopoDS_Shape refaz_borda(const TopTools_IndexedMapOfShape& am, const std::vector<bool>& a_sai, const TopTools_IndexedMapOfShape& bm, const std::vector<bool>& b_liga, double tol, std::vector<TopoDS_Shape>& img_a) {
    // arestas livres da aba: uma vez só nas faces que ficam (a emenda de uma face periódica aparece duas)
    TopTools_IndexedMapOfShape arestas;
    std::vector<int> vezes(1, 0);
    for (int i = 1; i <= bm.Extent(); ++i) {
        if (b_liga[i]) continue;
        for (TopExp_Explorer e(bm(i), TopAbs_EDGE); e.More(); e.Next()) {
            if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) continue;
            const int k = arestas.Add(e.Current());
            if (k >= static_cast<int>(vezes.size())) vezes.resize(k + 1, 0);
            ++vezes[k];
        }
    }
    Handle(TopTools_HSequenceOfShape) livres = new TopTools_HSequenceOfShape, lacos;
    for (int k = 1; k <= arestas.Extent(); ++k)
        if (vezes[k] == 1) livres->Append(arestas(k));
    if (livres->IsEmpty()) return TopoDS_Shape();
    ShapeAnalysis_FreeBounds::ConnectEdgesToWires(livres, 1e-6, Standard_True, lacos);
    if (lacos.IsNull()) return TopoDS_Shape();
    // maior distância do laço ao plano, em 33 pontos por aresta
    auto fora_do_plano = [](const TopoDS_Shape& laco, const gp_Pln& pl) {
        double pior = 0;
        for (TopExp_Explorer e(laco, TopAbs_EDGE); e.More(); e.Next()) {
            BRepAdaptor_Curve c(TopoDS::Edge(e.Current()));
            for (int j = 0; j <= 32; ++j) pior = std::max(pior, pl.Distance(c.Value(c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * j / 32)));
        }
        return pior;
    };
    TopTools_IndexedMapOfShape da_lateral;
    for (int i = 1; i <= am.Extent(); ++i)
        if (a_sai[i]) TopExp::MapShapes(am(i), TopAbs_EDGE, da_lateral);
    BRep_Builder bb;
    TopoDS_Shell casco;
    bb.MakeShell(casco);
    int trocados = 0;
    for (int i = 1; i <= am.Extent(); ++i) {
        if (a_sai[i]) continue;
        const TopoDS_Face f = TopoDS::Face(am(i));
        TopoDS_Wire antigo;
        std::vector<TopoDS_Wire> ficam;
        for (TopExp_Explorer w(f, TopAbs_WIRE); w.More(); w.Next()) {
            int dentro = 0, total = 0;
            for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next(), ++total)
                if (da_lateral.Contains(e.Current())) ++dentro;
            if (dentro == 0) {
                ficam.push_back(TopoDS::Wire(w.Current()));
            } else if (dentro == total && antigo.IsNull()) {
                antigo = TopoDS::Wire(w.Current());
            } else {
                return TopoDS_Shape();
            }
        }
        if (antigo.IsNull()) {
            img_a[i] = f;
            bb.Add(casco, f);
            continue;
        }
        BRepAdaptor_Surface su(f);
        if (su.GetType() != GeomAbs_Plane) return TopoDS_Shape();
        const gp_Pln pl = su.Plane();
        TopoDS_Wire novo;
        double folga = 0;
        for (int k = 1; k <= lacos->Length(); ++k) {
            const TopoDS_Wire w = TopoDS::Wire(lacos->Value(k));
            const double d = fora_do_plano(w, pl);
            if (d > std::min(tol, 0.02) || !BRep_Tool::IsClosed(w)) continue;
            if (!novo.IsNull()) return TopoDS_Shape();
            novo = w;
            folga = d;
        }
        if (novo.IsNull()) return TopoDS_Shape();
        for (TopExp_Explorer e(novo, TopAbs_EDGE); e.More(); e.Next()) {
            const TopoDS_Edge ed = TopoDS::Edge(e.Current());
            BRepAdaptor_Curve c(ed);
            for (int j = 0; j < 8; ++j) {
                BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(c.Value(c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * (j + 0.5) / 8)).Vertex(), antigo);
                if (!d.IsDone() || d.Value() > tol) return TopoDS_Shape();
            }
            // a varredura deixa a aresta a menos de 1 µm do plano; a tolerância dela cobre o que sobrar
            const double te = std::max(BRep_Tool::Tolerance(ed), folga * 1.5 + 1e-7);
            bb.UpdateEdge(ed, te);
            for (TopExp_Explorer v(ed, TopAbs_VERTEX); v.More(); v.Next())
                bb.UpdateVertex(TopoDS::Vertex(v.Current()), std::max(BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())), te));
        }
        const bool por_fora = antigo.IsSame(BRepTools::OuterWire(f));
        BRepBuilderAPI_MakeFace mf(pl, por_fora ? novo : BRepTools::OuterWire(f), Standard_True);
        if (!mf.IsDone()) return TopoDS_Shape();
        if (!por_fora) mf.Add(novo);
        for (const TopoDS_Wire& w : ficam)
            if (!w.IsSame(BRepTools::OuterWire(f))) mf.Add(w);
        ShapeFix_Face sf(mf.Face());
        sf.FixOrientation();
        img_a[i] = sf.Face();
        bb.Add(casco, sf.Face());
        ++trocados;
    }
    // as duas faces da chapa (a de cima e a de baixo) trocam a borda
    if (trocados != 2) return TopoDS_Shape();
    for (int i = 1; i <= bm.Extent(); ++i)
        if (!b_liga[i]) bb.Add(casco, bm(i));
    ShapeFix_Shell fs;
    fs.FixFaceOrientation(casco);
    TopoDS_Shell sh = fs.Shell();
    if (sh.IsNull()) sh = casco;
    if (!BRep_Tool::IsClosed(sh)) return TopoDS_Shape();
    sh.Closed(Standard_True);
    BRepBuilderAPI_MakeSolid ms(sh);
    if (!ms.IsDone()) return TopoDS_Shape();
    TopoDS_Solid s = ms.Solid();
    if (!BRepLib::OrientClosedSolid(s) || !BRepCheck_Analyzer(s).IsValid()) return TopoDS_Shape();
    return s;
}

}  // namespace

// B579: uniao por costura de uma aba que contorna a chapa inteira (perfil fechado). `a` e a chapa, `b` a aba
// (solido que so encosta na chapa, sem entrar nela): as faces de `b` que encostam na chapa (a face de ligacao
// da secao varrida) e as faces da chapa que encostam nela (a lateral da borda) saem, e o resto vira um casco
// so pela costura das arestas livres que sobram (a borda de cima e a de baixo da chapa com o comeco e o fim da
// dobra). Nao ha intersecao de superficie com superficie: a booleana geral gasta minutos quando a lateral da
// chapa e uma B-spline longa (nervura de aerofolio) e a dobra encosta nela quase tangente. As arestas costuradas
// ficam com a tolerancia da folga entre a borda da chapa e o caminho da varredura (ate `tol`).
// Com `refaz` (B589) a chapa é refeita com as arestas da aba (`refaz_borda`), sem costura nenhuma.
// `tags`/`out`/`out_b` seguem o contrato de `boolean_t`.
std::unique_ptr<Shape> costura_t(const Shape& a, const Shape& b, double tol, bool refaz, rust::Slice<const int32_t> tags, rust::Vec<int32_t>& out, rust::Vec<int32_t>& out_b) {
    return guard("costura da aba", [&] {
        TopTools_IndexedMapOfShape am, bm;
        TopExp::MapShapes(a.s, TopAbs_FACE, am);
        // `refaz_borda` ajusta a tolerância das arestas da aba: trabalha numa cópia (mesma ordem de faces)
        const TopoDS_Shape aba = refaz ? BRepBuilderAPI_Copy(b.s).Shape() : b.s;
        TopExp::MapShapes(aba, TopAbs_FACE, bm);
        // faces de `b` que encostam na chapa
        std::vector<bool> b_liga(bm.Extent() + 1, false);
        TopoDS_Compound ligacao;
        BRep_Builder bb;
        bb.MakeCompound(ligacao);
        int n_liga = 0;
        for (int i = 1; i <= bm.Extent(); ++i) {
            if (encosta(TopoDS::Face(bm(i)), a.s, tol)) {
                b_liga[i] = true;
                bb.Add(ligacao, bm(i));
                ++n_liga;
            }
        }
        if (n_liga == 0) throw std::runtime_error("a aba não encosta na chapa");
        BRepBuilderAPI_Sewing sw(tol, Standard_True, Standard_True, Standard_True, Standard_False);
        std::vector<int> a_usadas, b_usadas;
        std::vector<bool> a_sai(am.Extent() + 1, false);
        for (int i = 1; i <= am.Extent(); ++i) a_sai[i] = encosta(TopoDS::Face(am(i)), ligacao, tol);
        if (refaz) {
            std::vector<TopoDS_Shape> img_a(am.Extent() + 1);
            const TopoDS_Shape r = refaz_borda(am, a_sai, bm, b_liga, tol, img_a);
            if (r.IsNull()) throw std::runtime_error("a borda da chapa não pôde ser refeita com as arestas da aba");
            TopTools_IndexedMapOfShape rm;
            TopExp::MapShapes(r, TopAbs_FACE, rm);
            std::vector<int> t1(rm.Extent(), -1), t2(rm.Extent(), -1);
            for (int i = 1; i <= am.Extent(); ++i) {
                const int k = img_a[i].IsNull() ? 0 : rm.FindIndex(img_a[i]);
                if (k > 0) t1[k - 1] = i - 1 < static_cast<int>(tags.size()) ? tags[i - 1] : -1;
            }
            for (int i = 1; i <= bm.Extent(); ++i) {
                const int k = b_liga[i] ? 0 : rm.FindIndex(bm(i));
                if (k > 0) t2[k - 1] = i - 1;
            }
            fill(out, t1);
            fill(out_b, t2);
            return wrap(r);
        }
        for (int i = 1; i <= am.Extent(); ++i) {
            if (a_sai[i]) continue;
            sw.Add(am(i));
            a_usadas.push_back(i);
        }
        for (int i = 1; i <= bm.Extent(); ++i) {
            if (b_liga[i]) continue;
            sw.Add(bm(i));
            b_usadas.push_back(i);
        }
        sw.Perform();
        const TopoDS_Shape sewn = sw.SewedShape();
        TopExp_Explorer se(sewn, TopAbs_SHELL);
        if (!se.More()) throw std::runtime_error("a costura não formou casco");
        TopoDS_Shell sh = TopoDS::Shell(se.Current());
        if (!BRep_Tool::IsClosed(sh)) throw std::runtime_error("a costura da aba deixou bordas livres: a borda da chapa e o caminho da dobra estão a mais de " + std::to_string(tol) + " mm");
        BRepBuilderAPI_MakeSolid ms(sh);
        if (!ms.IsDone()) throw std::runtime_error("o casco da aba não fecha um volume");
        Handle(ShapeFix_Solid) fx = new ShapeFix_Solid(ms.Solid());
        fx->Perform();
        TopoDS_Shape r = fx->Solid();
        GProp_GProps g;
        BRepGProp::VolumeProperties(r, g);
        if (g.Mass() < 0) r.Reverse();
        // etiquetas: cada face de saída vem da face de `a` (dono) ou de `b` (índice) que a costura deu
        TopTools_IndexedMapOfShape rm;
        TopExp::MapShapes(r, TopAbs_FACE, rm);
        std::vector<int> t1(rm.Extent(), -1), t2(rm.Extent(), -1);
        auto destino = [&](const TopoDS_Shape& f) {
            TopoDS_Shape img = sw.IsModified(f) ? sw.Modified(f) : f;
            return rm.FindIndex(img);
        };
        for (int i : a_usadas) {
            const int k = destino(am(i));
            if (k > 0) t1[k - 1] = i - 1 < static_cast<int>(tags.size()) ? tags[i - 1] : -1;
        }
        for (int i : b_usadas) {
            const int k = destino(bm(i));
            if (k > 0) t2[k - 1] = i - 1;
        }
        fill(out, t1);
        fill(out_b, t2);
        return wrap(r);
    });
}

}  // namespace fenkra
