"use strict";
/* Modo cliente (B604). A página de engenharia continua igual; aqui ficam a capa, os botões grandes e
   os modos simples. Todo texto do projeto entra por textContent (el() só cria nós de texto). */
(function(){
const C = window.FKV_CLIENTE;
if (!C) return;
const L = {
 pt:{ ver:"Ver o projeto", abrindo:"Abrindo…", enviado:"Enviado por {n}", projeto:"Projeto",
  g1:"Girar", g1t:"Arraste com um dedo ou com o botão do mouse", g2:"Aproximar", g2t:"Abra ou junte dois dedos, ou use a rodinha", g3:"Mover", g3t:"Arraste com dois dedos ou com o botão direito",
  inicio:"Início", pecas:"Peças", separar:"Separar", montar:"Montagem", dentro:"Ver por dentro", medir:"Medir", desenhos:"Desenhos", fundo:"Fundo", ajuda:"Ajuda", fechar:"Fechar",
  separar_t:"Arraste para afastar as peças umas das outras.", montar_t:"Veja como as peças se encaixam, uma etapa de cada vez.", passo:"Etapa {i} de {n}", solto:"Peças separadas, antes de montar", pronto:"Montagem completa", coloca:"Encaixa: {p}",
  tocar:"Reproduzir", parar:"Pausar", antes:"Voltar", depois:"Avançar",
  dentro_t:"Um corte imaginário: a peça não muda.", largura:"Largura", fundo_c:"Profundidade", altura:"Altura", outro_lado:"Outro lado",
  medir_t:"Toque em dois pontos para saber a distância entre eles.",
  toque_peca:"Toque num nome para achar a peça no desenho 3D.", peca:"Peça", qtd:"Quantidade", codigo:"Código", material:"Material", tamanho:"Tamanho (mm)", peso:"Peso (kg)",
  so_esta:"Mostrar só esta", todas:"Mostrar todas", voltar3d:"Voltar ao 3D", ajustar:"Ver a folha inteira", folha_t:"Desenho técnico: as medidas estão em milímetros.",
  instrucoes:"Instruções", numeros:"Números", estados:"Situações", estados_t:"Toque numa situação para ver o conjunto como ela foi preparada.", original:"Como foi enviado", imagem:"Foto",
  feito:"Funciona sem internet. Nada é enviado para fora do seu aparelho.",
  f_forja:"Grafite", f_prancheta:"Papel", f_ceu:"Céu", f_noite:"Noite", f_estudio:"Estúdio", f_proprio:"Do projeto" },
 en:{ ver:"View the project", abrindo:"Opening…", enviado:"Sent by {n}", projeto:"Project",
  g1:"Rotate", g1t:"Drag with one finger or the mouse button", g2:"Zoom", g2t:"Spread or pinch two fingers, or use the wheel", g3:"Move", g3t:"Drag with two fingers or the right button",
  inicio:"Home", pecas:"Parts", separar:"Separate", montar:"Assembly", dentro:"See inside", medir:"Measure", desenhos:"Drawings", fundo:"Background", ajuda:"Help", fechar:"Close",
  separar_t:"Drag to pull the parts away from each other.", montar_t:"See how the parts fit together, one step at a time.", passo:"Step {i} of {n}", solto:"Parts apart, before assembly", pronto:"Fully assembled", coloca:"Fit in: {p}",
  tocar:"Play", parar:"Pause", antes:"Back", depois:"Next",
  dentro_t:"An imaginary cut: the part does not change.", largura:"Width", fundo_c:"Depth", altura:"Height", outro_lado:"Other side",
  medir_t:"Tap two points to get the distance between them.",
  toque_peca:"Tap a name to find the part in the 3D view.", peca:"Part", qtd:"Quantity", codigo:"Part number", material:"Material", tamanho:"Size (mm)", peso:"Weight (kg)",
  so_esta:"Show only this one", todas:"Show all", voltar3d:"Back to 3D", ajustar:"Show the whole sheet", folha_t:"Technical drawing: sizes are in millimetres.",
  instrucoes:"Instructions", numeros:"Numbers", estados:"States", estados_t:"Tap a state to see the assembly as it was prepared.", original:"As sent", imagem:"Picture",
  feito:"Works offline. Nothing leaves your device.",
  f_forja:"Graphite", f_prancheta:"Paper", f_ceu:"Sky", f_noite:"Night", f_estudio:"Studio", f_proprio:"Project's" }
};
const t = k => L[IDIOMA][k] ?? L.pt[k] ?? k;
const calmo = matchMedia("(prefers-reduced-motion: reduce)");

/* ---------------- ícones: traço fino, uma cor do texto e uma do destaque ---------------- */
const IC = {
  girar:'<path d="M8 17c0-7 5-11 16-11s16 4 16 11" class="d"/><path d="m36 14 4 4 3-5" class="d"/><g class="gesto-1"><circle cx="20" cy="29" r="5"/><path d="M20 34v9"/></g>',
  zoom:'<g class="gesto-2"><circle cx="17" cy="31" r="5"/><circle cx="31" cy="17" r="5"/></g><path d="M12 20V12h8M36 28v8h-8" class="d"/>',
  mover:'<path d="M24 7v34M7 24h34M24 7l-4 5m4-5 4 5M24 41l-4-5m4 5 4-5M7 24l5-4m-5 4 5 4M41 24l-5-4m5 4-5 4" class="d"/><g class="gesto-3"><circle cx="19" cy="31" r="4"/><circle cx="31" cy="31" r="4"/></g>',
  inicio:'<path d="M5 12V5h7M20 5h7v7M27 20v7h-7M12 27H5v-7"/><path d="m16 10 6 3.500v6L16 23l-6-3.500v-6zM10 13.500l6 3.500 6-3.500M16 17v6" class="d"/>',
  pecas:'<path d="M13 8h15M13 16h15M13 24h15"/><path d="M4 6h4v4H4zM4 14h4v4H4zM4 22h4v4H4z" class="d"/>',
  separar:'<path d="m16 4 7 4-7 4-7-4zM9 8v4l7 4 7-4V8" class="d"/><path d="m16 20 7 4-7 4-7-4zM5 17l-2 0m26 0-2 0M16 15v3"/>',
  montar:'<path d="M5 27h7v-6h7v-6h7V7" /><path d="m12 4 9 5-9 5z" class="d"/>',
  dentro:'<path d="m16 4 11 6v12l-11 6-11-6V10z"/><path d="m16 16 11-6M16 16v12M16 16 5 10" class="d"/><path d="m18 19 7-4m-7 9 7-4" class="d"/>',
  medir:'<path d="M3 22 22 3l7 7L10 29z"/><path d="m9 16 4 4m1-9 3 3m2-8 4 4" class="d"/>',
  desenhos:'<path d="M7 3h13l6 6v20H7zM20 3v6h6"/><path d="M11 15h11v9H11zM11 19h11" class="d"/>',
  instrucoes:'<path d="M6 4h20v24H6z"/><path d="M10 10h3M10 16h3M10 22h3" class="d"/><path d="M16 10h6M16 16h6M16 22h6"/>',
  estados:'<path d="M4 9h16v14H4z"/><path d="M10 9V5h18v14h-8" class="d"/>',
  imagem:'<path d="M4 9h6l2-3h8l2 3h6v17H4z"/><circle cx="16" cy="17" r="5" class="d"/>',
  fundo:'<circle cx="16" cy="16" r="12"/><path d="M16 4a12 12 0 0 1 0 24zM19 9l6 6m-6 0 7 7" class="d"/>',
};
function icone(n, grande){
  const s = document.createElementNS("http://www.w3.org/2000/svg","svg");
  s.setAttribute("viewBox", grande ? "0 0 48 48" : "0 0 32 32"); s.setAttribute("class","ic"); s.setAttribute("aria-hidden","true");
  s.innerHTML = IC[n]; return s;
}

/* ---------------- fundos (paletas dos conceitos da marca) ---------------- */
const ESCURO = {texto:"#ede5da",suave:"#b3ada8",janela:"#2a2826",faixa:"#3a3633",linha:"#4a4541",campo:"#1c1b19",aresta:"#0f0e0d",papel:"#2a2826",tinta:"#ede5da",sombra:"rgba(0,0,0,.45)"};
const CLARO = {texto:"#192f42",suave:"#4f6376",janela:"#fffefa",faixa:"#e9eefa",linha:"#cfd6de",campo:"#ffffff",aresta:"#192f42",papel:"#ffffff",tinta:"#192f42",sombra:"rgba(25,47,66,.18)"};
const FUNDOS = {
  forja:{base:ESCURO,tema:"escuro",topo:"#3a3531",fim:"#171614",destaque:"#f0773c",sobre:"#1c1b19"},
  prancheta:{base:CLARO,tema:"claro",topo:"#fdfcf7",fim:"#e4e6e2",destaque:"#245eea",sobre:"#ffffff"},
  ceu:{base:CLARO,tema:"claro",topo:"#eef5ff",fim:"#a9c1e3",destaque:"#245eea",sobre:"#ffffff"},
  noite:{base:{...ESCURO,janela:"#192f42",faixa:"#244058",linha:"#36536d",campo:"#101d2b",suave:"#a9bccd",papel:"#192f42"},tema:"escuro",topo:"#2d4a66",fim:"#0d1825",destaque:"#f46139",sobre:"#101d2b"},
  estudio:{base:CLARO,tema:"claro",topo:"#ffffff",fim:"#cfcbc5",destaque:"#c2410c",sobre:"#ffffff"},
};
/* "#rrggbb,#rrggbb" da configuração vira um fundo próprio; o resto do tema segue a luminosidade */
const proprio = String(C.fundo||"").match(/^(#[0-9a-f]{6}),(#[0-9a-f]{6})$/i);
if (proprio){
  const lum = h => { const n=parseInt(h.slice(1),16); return (0.2126*(n>>16&255)+0.7152*(n>>8&255)+0.0722*(n&255))/255; };
  const claro = (lum(proprio[1])+lum(proprio[2]))/2 > 0.5;
  FUNDOS.proprio = {...FUNDOS[claro?"prancheta":"forja"], topo:proprio[1], fim:proprio[2]};
}
const padrao = proprio ? "proprio" : (Object.hasOwn(FUNDOS,C.fundo) ? C.fundo : "forja");
let fundo = padrao;
function aplicarFundo(n){
  const f = FUNDOS[n]; fundo = n;
  const r = document.documentElement.style, v = {...f.base,"vp-topo":f.topo,"vp-base":f.fim,fundo:f.fim,destaque:f.destaque};
  for (const [k,x] of Object.entries(v)) if (k!=="tema") r.setProperty("--"+k, x);
  document.body.style.setProperty("--sobre-destaque", f.sobre);
  document.documentElement.dataset.tema = f.tema;
  if (V3.pronto) V3.tema();
  if (Folha.svg) Folha.desenhar();
  realcar(S.realce, S.opaco);
}

/* ---------------- estado ---------------- */
const S = { instr:0, numeros:false, estado:-1, pronto:false, erro:false, modo:null, realce:null, sel:null, explode:0, passo:0, tocando:0, anim:0 };
const simples = !!C.simplificado;
const logo = /^data:image\/(png|jpeg|webp|svg\+xml);base64,[A-Za-z0-9+/=]+$/.test(C.logo||"") ? C.logo : null;
const titulo = () => C.titulo || (P.m && P.m.nome) || t("projeto");
const quem = () => C.remetente ? t("enviado").replace("{n}", C.remetente) : "";

const pecas = () => unidades().filter(e=>e.obj);
function itens(){
  const u = pecas(), lista = (P.m.lista||[]).map(r=>({nome:r.nome, qtd:r.quantidade, us:u.filter(e=>e.arquivo===r.arquivo)})).filter(i=>i.us.length);
  return lista.length ? lista : u.map(e=>({nome:e.nome, qtd:1, us:[e]}));
}
const passos = () => ((P.m.passos||[])[0]||{}).passos || [];

/* ---------------- realce: a peça escolhida acesa, o resto transparente ---------------- */
function realcar(ids, opaco){
  S.realce = ids; S.opaco = !!opaco;
  if (!V3.pronto) return;
  const dentro = e => !ids || ids.some(i => e.id===i || e.id.startsWith(i+"/"));
  for (const e of P.entradas.values()){
    const o = e.malhaObj; if (!o) continue;
    const aceso = dentro(e), sim = opaco || aceso, m = o.material;
    V3.pintar(e);
    if (ids && aceso){ m.emissive.set(corCSS("--destaque")); m.emissiveIntensity = 0.45; }
    m.transparent = !sim; m.opacity = sim?1:0.13; m.depthWrite = sim; m.needsUpdate = true;
    const a = o.userData.arestas; if (a){ a.material.transparent = !sim; a.material.opacity = sim?1:0.08; a.material.needsUpdate = true; }
  }
  V3.precisa = true;
}

/* ---------------- movimento ---------------- */
/* coloca cada nó na posição montada mais o deslocamento pedido */
function mover(desl){
  for (const e of P.entradas.values()){
    if (!e.obj || !e.obj.userData.base) continue;
    e.obj.matrix.copy(e.obj.userData.base);
    const d = desl.get(e.id); if (d) e.obj.matrix.premultiply(new THREE.Matrix4().makeTranslation(d[0],d[1],d[2]));
  }
  V3.grupo.updateMatrixWorld(true); V3.precisa = true; S.desl = desl;
}
function animar(ate, ms, fim){
  cancelAnimationFrame(S.anim);
  const de = S.desl || new Map(), ids = new Set([...de.keys(),...ate.keys()]), t0 = performance.now(), z=[0,0,0];
  const quadro = () => {
    let k = calmo.matches||!ms ? 1 : Math.min(1,(performance.now()-t0)/ms); const s = k*k*(3-2*k);
    mover(new Map([...ids].map(i=>{ const a=de.get(i)||z, b=ate.get(i)||z; return [i,[0,1,2].map(j=>a[j]+(b[j]-a[j])*s)]; })));
    if (k<1) S.anim = requestAnimationFrame(quadro); else fim && fim();
  };
  quadro();
}
/* sem passos gravados: cada peça sai do centro do conjunto na direção em que já está */
let radial = null;
function separacao(k){
  if (!radial){
    const guarda = S.desl; mover(new Map());
    const todo = V3.caixa(false).getCenter(new THREE.Vector3());
    radial = pecas().map(e=>{ const c = caixaDe(e).getCenter(new THREE.Vector3()).sub(todo); return [e.id,[c.x,c.y,c.z]]; });
    mover(guarda||new Map());
  }
  return new Map(radial.map(([i,c])=>[i,c.map(v=>v*k*1.3)]));
}
/* área livre do 3D: o que sobra do topo, da barra de baixo e da folha aberta */
function margens(){
  const f = $("#cl-folha"), aberta = f.style.display==="flex", estreita = V3.w<=760;
  const baixo = estreita && aberta ? f.offsetHeight : $("#cl-base").offsetHeight;
  return {cima:64, baixo, direita: !estreita && aberta ? f.offsetWidth+10 : 0};
}
function enquadrar(){ V3.ajustar(!calmo.matches); }
/* a câmera mira o meio da área livre, sem cortar o desenho nas bordas dela */
function centralizar(){
  const m = margens(); document.body.style.setProperty("--cl-baixo", m.baixo+"px"); V3.c.setViewOffset(V3.w, V3.h, m.direita/2, (m.baixo-m.cima)/2, V3.w, V3.h); V3.precisa = true;
}

/* ---------------- modos ---------------- */
function sair(){
  clearTimeout(S.tocando); S.tocando = 0; cancelAnimationFrame(S.anim);
  const m = S.modo; S.modo = null;
  $("#cl-modo").style.display = "none"; $("#cl-modo").replaceChildren(); $("#cl-folha").style.display = "none";
  V3.pronto && centralizar();
  if (m==="separar"||m==="montar"){ animar(new Map(),300,enquadrar); }
  if (m==="dentro"){ V3.corte.on=false; V3.corteAplicar(); }
  if (m==="medir"){ V3.medindo=false; V3.pts=[]; V3.medidaAtualizar(); Folha.medindo=false; Folha.pts=[]; if (Folha.ativo) Folha.medida(); }
  P.baloesDe = null;
  if (m==="instrucoes"){ visBase(); aplicarVisibilidade(); animar(new Map(),300,enquadrar); }
  if (m==="estados") verEstado(-1);
  if (m==="pecas"){ S.sel=null; P.isolado=null; aplicarVisibilidade(); }
  realcar(null);
  if (m==="desenhos" && P.m.cena){ definirModo("3d"); }
  marcar();
}
function marcar(){ document.querySelectorAll("#cl-barra button[data-m]").forEach(b=>b.setAttribute("aria-pressed",String(b.dataset.m===S.modo))); }
function entrar(m){
  if (S.modo===m){ sair(); return; }
  const na_folha = Folha.ativo;
  sair(); S.modo = m; marcar();
  if (m!=="desenhos" && m!=="medir" && m!=="fundo" && na_folha && P.m.cena) definirModo("3d");
  ({pecas:modoPecas, separar:modoSeparar, montar:modoMontar, dentro:modoDentro, medir:modoMedir, desenhos:modoDesenhos, fundo:modoFundo, instrucoes:modoInstrucoes, estados:modoEstados})[m]();
}
const caixaModo = (...f) => { const c = $("#cl-modo"); c.replaceChildren(...f.filter(Boolean)); c.style.display = "flex"; V3.pronto && centralizar(); };
const texto = (a, b) => el("p",{}, a, b?el("small",{},b):null);
function folhaLateral(nome, ...f){
  $("#cl-folha").replaceChildren(el("div",{}, el("h2",{},nome), el("button",{class:"cl-redondo","aria-label":t("fechar"),onclick:sair},"✕")), el("div",{id:"cl-corpo"},...f));
  $("#cl-folha").style.display = "flex";
  V3.pronto && centralizar();
}

function modoPecas(){
  const lista = itens();
  const cartao = () => {
    const i = lista.find(x=>x.us.some(e=>e.id===S.sel)); if (!i) return null;
    const a = i.us[0].atributos || {}, linhas = [[t("qtd"), i.qtd]];
    if (a.pn) linhas.push([t("codigo"), a.pn]);
    if (a.material) linhas.push([t("material"), a.material]);
    if (a.dimensoes_mm) linhas.push([t("tamanho"), a.dimensoes_mm.map(x=>num(x,1)).join(" × ")]);
    if (a.massa_kg) linhas.push([t("peso"), num(a.massa_kg,3)]);
    return el("div",{id:"cl-dados"}, el("b",{},i.nome), el("dl",{}, linhas.flatMap(([k,v])=>[el("dt",{},k), el("dd",{},String(v))])),
      el("button",{"aria-pressed":String(!!P.isolado),onclick:()=>{
        if (P.isolado){ P.isolado=null; aplicarVisibilidade(); } else { P.isolado=S.sel; aplicarVisibilidade(); realcar(null); }
        if (!P.isolado) realcar(i.us.map(e=>e.id));
        modoPecas(); enquadrar();
      }}, P.isolado?t("todas"):t("so_esta")));
  };
  folhaLateral(t("pecas"), cartao() || el("p",{style:"color:var(--suave)"},t("toque_peca")),
    ...lista.map(i=>el("button",{class:"cl-peca","aria-pressed":String(i.us.some(e=>e.id===S.sel)),onclick:()=>escolher(i.us[0].id)},
      el("i",{style:"background:rgb("+((i.us[0].filhos[0]||i.us[0]).cor||[178,180,226]).map(Number).join(",")+")"}), el("span",{},i.nome), el("em",{},"× "+i.qtd))));
}
function escolher(id){
  const lista = itens(), i = id && lista.find(x=>x.us.some(e=>e.id===id));
  if (P.isolado){ P.isolado=null; aplicarVisibilidade(); enquadrar(); }
  if (!i || S.sel===id){ S.sel=null; realcar(null); }
  else { S.sel=id; realcar(i.us.map(e=>e.id)); }
  if (S.modo==="pecas"){ modoPecas(); $("#cl-corpo").scrollTop = 0; }
}

function modoSeparar(){
  const r = el("input",{type:"range",min:0,max:100,value:0,"aria-label":t("separar"),oninput:ev=>{ cancelAnimationFrame(S.anim); mover(separacao(ev.target.value/100)); },onchange:enquadrar});
  caixaModo(texto(t("separar_t")), r);
  r.value = 70; animar(separacao(0.7), 600, enquadrar);
}

/* a montagem anda ao contrário da explosão: começa com tudo solto e cada etapa devolve um grupo */
const estadoDe = j => { const p = passos(), k = p.length-j; return new Map(k>0 ? p[k-1].deslocamentos.map(x=>[x.id,x.d]) : []); };
function irPasso(j, ms){
  const p = passos(), n = p.length; S.passo = Math.max(0,Math.min(n,j));
  const feito = S.passo>0 ? p[n-S.passo] : null;
  animar(estadoDe(S.passo), ms, ()=>{ if (S.passo===0||S.passo===n) enquadrar(); });
  const nomes = feito ? (feito.lista||[]).map(r=>r.nome+(r.quantidade>1?" ×"+r.quantidade:"")).join(", ") : "";
  realcar(feito && S.passo<n ? feito.movidas : null, true);
  const b = (rot, txt, fn) => el("button",{"aria-label":rot,title:rot,onclick:fn},txt);
  caixaModo(texto(t("passo").replace("{i}",S.passo).replace("{n}",n), S.passo===0?t("solto"):(S.passo===n?t("pronto")+(nomes?" · ":""):"")+(nomes?t("coloca").replace("{p}",nomes):"")),
    b(t("antes"),"◀",()=>{ parar(); irPasso(S.passo-1,600); }),
    el("button",{id:"cl-tocar","aria-pressed":String(!!S.tocando),onclick:()=>{ if (S.tocando){ parar(); irPasso(S.passo,0); } else tocar(); }}, S.tocando?"❚❚ "+t("parar"):"▶ "+t("tocar")),
    b(t("depois"),"▶",()=>{ parar(); irPasso(S.passo+1,600); }),
    /* os números são do passo com as peças ainda soltas: montadas, mostram a lista do conjunto */
    numeros(()=>irPasso(S.passo,0)));
  P.baloesDe = S.numeros ? (S.passo<n ? p[n-1-S.passo].baloes : P.m.baloes||[]) : null;
  V3.precisa = true;
}
const numeros = refaz => el("button",{"aria-pressed":String(S.numeros),onclick:()=>{ S.numeros=!S.numeros; refaz(); }},t("numeros"));

/* ---------------- instruções escritas por quem projetou, passo a passo (B156) ---------------- */
function visBase(){ for (const [k,v] of P.base) P.entradas.get(k).vis = v; }
function irInstrucao(j, ms){
  const l = instrucoesDe(), i = S.instr = Math.max(0,Math.min(l.length-1,j)), p = l[i];
  visBase(); p.ocultas.forEach(id=>{ const e=P.entradas.get(id); if (e) e.vis=false; }); aplicarVisibilidade();
  animar(new Map(p.deslocamentos.map(x=>[x.id,x.d])), ms, ()=>{ if (p.camera) aplicarCamera(p.camera,!calmo.matches); else enquadrar(); });
  realcar(p.novas, true);
  P.baloesDe = S.numeros ? p.baloes : null;
  const b = (rot, txt, fn, fora) => el("button",{"aria-label":rot,title:rot,disabled:fora,onclick:fn},txt);
  const lista = p.lista.map(r=>r.quantidade+" × "+r.nome).join(" · ");
  caixaModo(el("p",{class:"cl-instrucao"}, el("b",{},t("passo").replace("{i}",i+1).replace("{n}",l.length)+(p.nome?" · "+p.nome:"")), p.texto?el("span",{},p.texto):null, lista?el("small",{},lista):null),
    b(t("antes"),"◀",()=>irInstrucao(i-1,600),i===0), b(t("depois"),"▶",()=>irInstrucao(i+1,600),i===l.length-1), numeros(()=>irInstrucao(S.instr,0)));
}
function modoInstrucoes(){ irInstrucao(0,500); }

/* ---------------- estados de exibição preparados no projeto ---------------- */
function verEstado(i){
  cancelAnimationFrame(S.anim); S.estado = i;
  if (i<0){ restaurar(); S.desl = new Map(); }
  else { aplicarEstado(i); S.desl = new Map(P.m.estados[i].deslocamentos.map(x=>[x.id,x.d])); }
  P.pmiFiltro = new Set();
  if (i<0 || !P.m.estados[i].camera) enquadrar();
}
function modoEstados(){
  const linha = (nome, i) => el("button",{class:"cl-peca","aria-pressed":String(S.estado===i),onclick:()=>{ verEstado(i); modoEstados(); }}, el("span",{},nome));
  folhaLateral(t("estados"), el("p",{style:"color:var(--suave)"},t("estados_t")), linha(t("original"),-1), ...P.m.estados.map((s,i)=>linha(s.nome,i)));
}
function parar(){ clearTimeout(S.tocando); S.tocando = 0; }
function tocar(){
  const n = passos().length;
  if (S.passo>=n) irPasso(0,400);
  const avanca = () => { if (S.passo>=n-1) parar(); else S.tocando = setTimeout(avanca, 1600); irPasso(S.passo+1,800); };
  S.tocando = setTimeout(avanca, 900);
  irPasso(S.passo,500);
}
function modoMontar(){
  S.passo = 0; if (!passos().length) return;
  /* a câmera se ajusta ao conjunto todo solto, que é o maior */
  const antes = S.desl || new Map(); mover(estadoDe(0)); enquadrar(); mover(antes);
  tocar();
}

function modoDentro(){
  const c = V3.corte; enquadrar();
  if (c.inv===false && !S.cortou){ c.inv = true; S.cortou = true; }   /* começa tirando a parte de cima */
  const b = V3.caixa(true); c.min=[b.min.x,b.min.y,b.min.z]; c.max=[b.max.x,b.max.y,b.max.z]; c.on = true;
  const montar = eixo => {
    c.eixo = eixo; c.valor = (c.min[eixo]+c.max[eixo])/2; V3.corteAplicar(); desenhar();
  };
  const desenhar = () => caixaModo(texto(t("dentro_t")),
    ...["largura","fundo_c","altura"].map((k,i)=>el("button",{"aria-pressed":String(c.eixo===i),onclick:()=>montar(i)},t(k))),
    el("input",{type:"range","aria-label":t("dentro"),min:c.min[c.eixo],max:c.max[c.eixo],step:(c.max[c.eixo]-c.min[c.eixo])/500||1,value:c.valor,oninput:ev=>{c.valor=+ev.target.value;V3.corteAplicar();}}),
    el("button",{onclick:()=>{c.inv=!c.inv;V3.corteAplicar();}},t("outro_lado")));
  montar(c.eixo);
}
function modoMedir(){
  if (Folha.ativo){ Folha.medindo=true; Folha.pts=[]; Folha.medida(); }
  else { V3.medindo=true; V3.pts=[]; V3.medidaAtualizar(); }
  caixaModo(texto(t("medir_t")));
}
async function modoDesenhos(){
  await definirModo("folha");
  if (S.modo!=="desenhos") return;
  caixaModo(texto(t("folha_t")),
    P.m.folhas.length>1 ? el("select",{"aria-label":t("desenhos"),onchange:ev=>Folha.abrir(+ev.target.value)}, P.m.folhas.map((f,i)=>el("option",{value:i,selected:i===Folha.i},f.nome))) : null,
    el("button",{onclick:()=>Folha.ajustar()},t("ajustar")),
    P.m.cena ? el("button",{onclick:sair},t("voltar3d")) : null);
  Folha.ajustar();
}
function modoFundo(){
  folhaLateral(t("fundo"), el("div",{class:"cl-fundos"}, Object.entries(FUNDOS).map(([n,f])=>
    el("button",{"aria-pressed":String(n===fundo),style:`background:linear-gradient(180deg,${f.topo},${f.fim});color:${f.base.texto};border-color:${f.destaque}`,
      onclick:()=>{ aplicarFundo(n); try{localStorage.setItem("fkv-fundo",n);}catch(_){} modoFundo(); }}, t("f_"+n)))));
}

/* ---------------- capa, topo e barra ---------------- */
const idiomas = () => el("div",{class:"cl-idioma",role:"group","aria-label":"Idioma / Language"},
  [["pt","Português"],["en","English"]].map(([k,n])=>el("button",{"aria-pressed":String(IDIOMA===k),lang:k,onclick:()=>{ IDIOMA=k; if (S.pronto) sair(); montarTela(); }},n)));
function capa(){
  const c = $("#cl-capa");
  const gesto = (ic,k) => el("div",{}, icone(ic,true), el("b",{},t(k)), t(k+"t"));
  c.replaceChildren(el("div",{class:"miolo"},
    logo ? el("div",{class:"logo"}, el("img",{src:logo,alt:C.remetente||""})) : null,
    quem() ? el("p",{class:"quem"},quem()) : null,
    el("h1",{},titulo()),
    C.mensagem ? el("p",{class:"recado"},C.mensagem) : null,
    el("div",{id:"cl-gestos"}, gesto("girar","g1"), gesto("zoom","g2"), gesto("mover","g3")),
    el("button",{id:"cl-ver",disabled:!S.pronto,onclick:()=>{ c.classList.add("fora"); V3.pronto && (V3.tamanho(), enquadrar()); }}, S.pronto?t("ver"):t("abrindo")),
    el("div",{}, idiomas()),
    el("span",{class:"cl-feito"},t("feito"))));
}
function barra(){
  const b = $("#cl-barra"), tem3d = !!P.m.cena;
  const bt = (ic, k, fn, modo) => el("button",{"data-m":modo,"aria-pressed":modo?String(S.modo===modo):null,onclick:fn||(()=>entrar(modo))}, icone(ic), el("span",{},t(k)));
  b.replaceChildren(...[
    bt("inicio","inicio",()=>{ sair(); V3.pronto && (V3.cam.yaw=-0.785, V3.cam.pitch=0.6, mostrarTudo()); Folha.ativo && Folha.ajustar(); }),
    tem3d && !simples && pecas().length>1 ? bt("pecas","pecas",null,"pecas") : null,
    tem3d && !simples && pecas().length>1 ? bt("separar","separar",null,"separar") : null,
    tem3d && !simples && passos().length ? bt("montar","montar",null,"montar") : null,
    tem3d && !simples && instrucoesDe().length ? bt("instrucoes","instrucoes",null,"instrucoes") : null,
    tem3d && !simples && (P.m.estados||[]).length ? bt("estados","estados",null,"estados") : null,
    tem3d && !simples ? bt("dentro","dentro",null,"dentro") : null,
    bt("medir","medir",null,"medir"),
    tem3d && P.m.folhas.length ? bt("desenhos","desenhos",null,"desenhos") : null,
    tem3d ? bt("imagem","imagem",()=>{ Folha.ativo ? definirModo("3d").then(salvarImagem) : salvarImagem(); }) : null,
    bt("fundo","fundo",null,"fundo")].filter(Boolean));
}
function montarTela(){
  document.documentElement.lang = IDIOMA==="en"?"en":"pt-BR";
  document.title = titulo() + (C.remetente ? " · "+C.remetente : "");
  capa();
  if (!S.pronto) return;
  $("#cl-topo").replaceChildren(...[
    logo ? el("img",{src:logo,alt:""}) : null,
    el("div",{id:"cl-nomes"}, el("b",{},titulo()), el("span",{},quem())),
    el("button",{class:"cl-redondo","aria-label":IDIOMA==="pt"?"English":"Português",onclick:()=>{ IDIOMA = IDIOMA==="pt"?"en":"pt"; sair(); montarTela(); }}, IDIOMA==="pt"?"EN":"PT"),
    el("button",{class:"cl-redondo","aria-label":t("ajuda"),title:t("ajuda"),onclick:()=>$("#cl-capa").classList.remove("fora")},"?")].filter(Boolean));
  barra();
}

document.body.classList.add("cliente");
if (C.idioma==="pt"||C.idioma==="en") IDIOMA = C.idioma;
document.body.append(el("div",{id:"cl-capa",role:"dialog","aria-label":titulo()}));
$("#palco").append(el("div",{id:"cl-topo"}), el("div",{id:"cl-folha",class:"cl-caixa"}),
  el("div",{id:"cl-base"}, el("div",{id:"cl-modo",class:"cl-caixa"}), el("div",{id:"cl-barra",class:"cl-caixa",role:"toolbar"})));
try{ const g = localStorage.getItem("fkv-fundo"); if (g && Object.hasOwn(FUNDOS,g)) fundo = g; }catch(_){}
aplicarFundo(fundo);
montarTela();

function iniciar(){
  S.pronto = true;
  $("#main").classList.remove("com-painel");
  P.pmiFiltro = new Set();   /* anotações de engenharia ficam fora da tela do cliente */
  if (V3.pronto){
    /* um toque escolhe a peça; o painel de engenharia não existe aqui */
    selecionar = id => { if (simples || pecas().length<2) return; if (S.modo!=="pecas"){ if (!id) return; entrar("pecas"); } escolher(id); };
    const cameraBase = V3.cameraAtualizar.bind(V3);
    V3.cameraAtualizar = () => { cameraBase(); centralizar(); };
    /* enquadra o conjunto inteiro na área livre, também em tela em pé */
    V3.ajustar = function(animar=true){
      const b = this.caixa(true); if (b.isEmpty()) return;
      const c = b.getCenter(new THREE.Vector3()), m = margens();
      this.raio = Math.max(0.5*b.getSize(new THREE.Vector3()).length(),1);
      this.irPara({alvo:[c.x,c.y,c.z], yaw:this.cam.yaw, pitch:this.cam.pitch, dist:this.distPara(b, this.w-m.direita-32, this.h-m.cima-m.baixo-16), orto:this.cam.orto}, animar);
    };
    /* na medida: bolinhas pequenas e um número só, com uma casa */
    const medidaBase = V3.medidaAtualizar.bind(V3);
    const tela = document.createElement("canvas"); tela.width = tela.height = 64;
    const g = tela.getContext("2d"); g.fillStyle = "#fff"; g.arc(32,32,30,0,7); g.fill();
    const bola = new THREE.CanvasTexture(tela);
    V3.medidaAtualizar = () => {
      medidaBase();
      for (const o of V3.mark.children) if (o.isSprite){ o.material.map = bola; o.material.needsUpdate = true; o.scale.set(9/V3.h, 9/V3.h, 1); }
      const u = window.__ultimaMedida;
      if (V3.medindo && V3.pts.length===2 && u) $("#medida").replaceChildren(el("strong",{}, T("dist")+": "+(u.exato?"":"≈ ")+num(u.dist,1)+" mm"));
    };
    Folha.papelBranco = true;
    if (calmo.matches){ const ir = V3.irPara.bind(V3); V3.irPara = c => ir(c,false); }
    V3.anotar(); V3.tema(); V3.tamanho(); V3.ajustar(false);
  }
  montarTela();
  /* o que o teste da página e a medição de fluidez consultam */
  window.__cliente = { S, entrar, sair, irPasso, escolher, irInstrucao, verEstado };
}
if (window.__fkvPronto) iniciar(); else addEventListener("fkv-carregado", iniciar, {once:true});
addEventListener("fkv-erro", ()=>$("#cl-capa").classList.add("fora"), {once:true});
addEventListener("keydown", e=>{ if (e.key==="Escape" && S.modo) sair(); });
})();
