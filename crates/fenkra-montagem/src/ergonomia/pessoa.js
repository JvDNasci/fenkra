(()=>{const cv=document.getElementById('cena'),g=cv.getContext('2d'),r=document.getElementById('tempo'),b=document.getElementById('toca'),h=document.getElementById('hora'),ac=document.getElementById('acao');
const n=D.c.length,fim=(n-1)*D.dt;let t=0,toca=false,antes=0,az=-0.75,el=0.42,zoom=1;
let lo=[1e9,1e9,1e9],hi=[-1e9,-1e9,-1e9];for(const q of D.c)for(let i=0;i<q.length;i++){const k=i%3;lo[k]=Math.min(lo[k],q[i]);hi[k]=Math.max(hi[k],q[i])}
const c=[0,1,2].map(i=>(lo[i]+hi[i])/2),tam=Math.max(hi[0]-lo[0],hi[1]-lo[1],hi[2]-lo[2],1500);
const lados=[[0,1,26],[1,2,12]];for(const s of [3,12])lados.push([1,s,14],[s,s+1,13],[s+1,s+2,11],[s+2,s+3,9],[0,s+4,18],[s+4,s+5,19],[s+5,s+6,14],[s+6,s+7,9],[s+7,s+8,9],[s+6,s+8,9]);
function pj(x,y,z){x-=c[0];y-=c[1];z-=c[2];const a=x*Math.cos(az)+y*Math.sin(az),p=-x*Math.sin(az)+y*Math.cos(az),k=cv.width*0.62/tam*zoom;return[cv.width/2+a*k,cv.height/2-(z*Math.cos(el)+p*Math.sin(el))*k]}
function desenha(){const f=Math.min(t/D.dt,n-1),i=Math.floor(f),j=Math.min(i+1,n-1),u=f-i;g.clearRect(0,0,cv.width,cv.height);g.lineCap='round';g.strokeStyle='#8b96a1';g.lineWidth=1;
for(const p of D.p){const m=p.l[Math.min(Math.round(f),p.l.length-1)],w=(x,y,z)=>pj(m[0]+(x*m[3]+y*m[6]+z*m[9])/1e4,m[1]+(x*m[4]+y*m[7]+z*m[10])/1e4,m[2]+(x*m[5]+y*m[8]+z*m[11])/1e4);
g.strokeStyle=p.l.length>1?'#b45309':'#8b96a1';g.lineWidth=p.l.length>1?2:1;g.beginPath();for(let k=0;k<p.f.length;k+=6){const a=w(p.f[k],p.f[k+1],p.f[k+2]),e=w(p.f[k+3],p.f[k+4],p.f[k+5]);g.moveTo(a[0],a[1]);g.lineTo(e[0],e[1])}
const d=[Math.sin(az)*Math.cos(el),-Math.cos(az)*Math.cos(el),Math.sin(el)],o=[0,3,6].map(k=>m[3+k]*d[0]+m[4+k]*d[1]+m[5+k]*d[2]),s=p.s;
for(let k=0;k<s.length;k+=12)if((s[k+6]*o[0]+s[k+7]*o[1]+s[k+8]*o[2]>0)!==(s[k+9]*o[0]+s[k+10]*o[1]+s[k+11]*o[2]>0)){const a=w(s[k],s[k+1],s[k+2]),e=w(s[k+3],s[k+4],s[k+5]);g.moveTo(a[0],a[1]);g.lineTo(e[0],e[1])}g.stroke()}
const q=[];for(let k=0;k<D.c[i].length;k+=3)q.push(pj(...[0,1,2].map(d=>D.c[i][k+d]*(1-u)+D.c[j][k+d]*u)));
const e=cv.width/1200*zoom*5200/tam;for(const[a,d,l]of lados){g.strokeStyle=a>=12||d>=12?'#174f83':'#1f6fb2';g.lineWidth=l*e;g.beginPath();g.moveTo(...q[a]);g.lineTo(...q[d]);g.stroke()}
g.fillStyle='#1f6fb2';g.beginPath();g.arc(q[2][0],q[2][1],13*e,0,7);g.fill();
h.textContent=t.toFixed(1)+' s';r.value=fim>0?t/fim*1000:0;let nome='';for(const x of D.a)if(x[0]<=t+1e-6)nome=x[1];ac.textContent=nome}
function anda(x){if(!toca)return;t+=(x-antes)/1000;antes=x;if(t>=fim){t=fim;toca=false;b.textContent='▶'}desenha();requestAnimationFrame(anda)}
b.onclick=()=>{toca=!toca;b.textContent=toca?'❚❚':'▶';if(toca){if(t>=fim)t=0;antes=performance.now();requestAnimationFrame(anda)}};
r.oninput=()=>{t=r.value/1000*fim;desenha()};
let de=null;cv.onpointerdown=e=>{de=[e.clientX,e.clientY];cv.setPointerCapture(e.pointerId)};cv.onpointerup=()=>de=null;
cv.onpointermove=e=>{if(!de)return;az-=(e.clientX-de[0])*0.008;el=Math.max(-0.2,Math.min(1.5,el+(e.clientY-de[1])*0.008));de=[e.clientX,e.clientY];desenha()};
cv.addEventListener('wheel',e=>{e.preventDefault();zoom=Math.max(0.3,Math.min(8,zoom*Math.exp(-e.deltaY*0.001)));desenha()},{passive:false});
desenha()})();
