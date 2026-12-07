"""indice.py <pasta>: monta o index.html a partir dos .json e .gif do protótipo.

Os arquivos saem do teste `proto_movimento`, que só existe no commit 58f19c8 (o
protótipo saiu quando o movimento aprovado entrou no card).
"""
import glob, json, os, sys

d = sys.argv[1]
ORDER = ['Suave', 'Deslizar da barra', 'Subir', 'Descer', 'Estourar', 'Zoom', 'Esmaecer', 'Nenhuma']
VEL = ['rápida', 'normal', 'lenta']
data = {}
for f in glob.glob(os.path.join(d, '*.json')):
    j = json.load(open(f, encoding='utf-8'))
    j['base'] = os.path.splitext(os.path.basename(f))[0]
    data.setdefault(j['estilo'], {})[j['vel']] = j
styles = [s for s in ORDER if s in data]
rows = []
for s in styles:
    for v in VEL:
        j = data[s][v]
        r = lambda i: ('%.2f×' % (j['depois'][i] / j['antes'][i])) if j['antes'][i] else 'na hora'
        ms = lambda x: '%d' % round(x * 1000)
        rows.append('<tr><th scope="row">%s</th><td>%s</td><td>%s</td><td>%s</td><td>%s</td><td>%s</td><td>%s</td><td>%s</td></tr>' % (
            s, v, ms(j['antes'][0]), ms(j['depois'][0]), r(0), ms(j['antes'][1]), ms(j['depois'][1]), r(1)))
html = '''<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Movimento do card: antes e depois</title>
<style>
:root{--bg:#f4f4f2;--surface:#fcfcfb;--ink:#0b0b0b;--ink2:#52514e;--grid:#e3e2de;--axis:#b9b8b2;--a:#2a78d6;--b:#eb6834}
@media (prefers-color-scheme:dark){:root{--bg:#111110;--surface:#1a1a19;--ink:#f0efec;--ink2:#c3c2b7;--grid:#2c2c2a;--axis:#55544f;--a:#3987e5;--b:#d95926}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 "Segoe UI",system-ui,sans-serif}
main{max-width:1180px;margin:0 auto;padding:24px 16px 80px}h1{font-size:26px;margin:0 0 8px}h2{font-size:20px;margin:0}
p{max-width:75ch;color:var(--ink2);margin:6px 0}section{background:var(--surface);border:1px solid var(--grid);border-radius:10px;padding:18px;margin:22px 0}
.head{display:flex;flex-wrap:wrap;gap:12px;align-items:center;justify-content:space-between;margin-bottom:12px}
.tabs{display:flex;gap:4px}.tabs button{font:inherit;padding:5px 14px;border:1px solid var(--axis);background:none;color:var(--ink);border-radius:6px;cursor:pointer}
.tabs button[aria-pressed=true]{background:var(--ink);color:var(--surface)}
img{max-width:100%;border-radius:8px;display:block;margin:0 auto}.legend{display:flex;gap:18px;font-size:13px;color:var(--ink2);margin:14px 0 4px}
.legend i{display:inline-block;width:18px;height:3px;border-radius:2px;margin-right:6px;vertical-align:middle}
.chart{position:relative;margin-top:8px}.chart h3{font-size:13px;font-weight:600;margin:10px 0 0}.chart svg{display:block;width:100%;height:auto;touch-action:none}
.tip{position:absolute;pointer-events:none;background:var(--surface);border:1px solid var(--axis);border-radius:6px;padding:5px 9px;font-size:12px;white-space:nowrap;display:none;font-variant-numeric:tabular-nums}
.wrap{overflow-x:auto}table{border-collapse:collapse;font-size:13px;width:100%;font-variant-numeric:tabular-nums}td,th{padding:5px 10px;border-bottom:1px solid var(--grid);text-align:right;white-space:nowrap}
th[scope=row],th:first-child,td:nth-child(2),th:nth-child(2){text-align:left}
nav{display:flex;flex-wrap:wrap;gap:10px;margin:12px 0}nav a{color:var(--a)}
</style></head><body><main>
<h1>Movimento do card: antes e depois</h1>
<p>Cada animação mostra à esquerda o que há hoje e à direita a proposta, uma mola por canal, com os mesmos cliques: abrir, fechar, <b>abrir e fechar no meio</b>, <b>fechar e reabrir no meio</b>. A 50 quadros por segundo (o limite do GIF): no app são os quadros do monitor. Os GIFs são o card de verdade, desenhado pelo app, com distâncias reais.</p>
<p>Nos gráficos, as linhas verticais são os cliques, e a curva some onde o card está invisível. O que olhar: nos cliques do meio, a curva de antes faz uma quina (troca de velocidade na hora) e a nova faz uma volta.</p>
<p><b>O que decidir:</b> aprovar, ajustar ou recusar, estilo por estilo.</p>
<nav>%NAV%</nav>
<div id="secs"></div>
<section><h2>Do clique até parar, em milissegundos</h2><p>"Parar" é assentar aberto ou sumir. O limite combinado é 1,25× a duração de hoje. Números calculados pelo código da proposta (a conta da mola), não cronometrados na tela.</p>
<div class="wrap"><table><thead><tr><th>Estilo</th><th>Velocidade</th><th>Abrir, hoje</th><th>Abrir, novo</th><th></th><th>Fechar, hoje</th><th>Fechar, novo</th><th></th></tr></thead><tbody>%ROWS%</tbody></table></div></section>
</main><script>
const D=%DATA%,ORDER=%ORDER%,VEL=%VEL%;
const CH=[['dy','Deslocamento (px, para baixo é positivo)'],['esc','Escala'],['op','Opacidade']];
const NS='http://www.w3.org/2000/svg';
function el(n,a,p){const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);p&&p.appendChild(e);return e}
function chart(box,j,key,label){
 if(key==='op'&&j.estilo.startsWith('Deslizar'))return;
 const on=[0,1].map(k=>j.op[k].map((o,i)=>o>0&&(!i||j.op[k][i-1]>=0)));
 const W=1100,H=170,L=46,R=64,T=10,B=24,s=j[key],all=s[0].filter((_,i)=>key==='op'||on[0][i]).concat(s[1].filter((_,i)=>key==='op'||on[1][i]));let lo=Math.min(...all),hi=Math.max(...all);
 if(hi-lo<1e-4)return;
 const pad=(hi-lo)*.06;lo-=pad;hi+=pad;const t1=j.t[j.t.length-1];
 const X=t=>L+(W-L-R)*t/t1,Y=v=>T+(H-T-B)*(1-(v-lo)/(hi-lo));
 const c=document.createElement('div');c.className='chart';c.innerHTML='<h3>'+label+'</h3>';box.appendChild(c);
 const g=el('svg',{viewBox:`0 0 ${W} ${H}`,role:'img','aria-label':label},c);
 for(const v of new Set([lo+pad,key==='dy'?0:1,hi-pad])){if(v<lo||v>hi)continue;el('line',{x1:L,x2:W-R,y1:Y(v),y2:Y(v),stroke:'var(--grid)'},g);
  const x=el('text',{x:L-6,y:Y(v)+4,'text-anchor':'end','font-size':11,fill:'var(--ink2)'},g);x.textContent=key=='dy'?v.toFixed(0):v.toFixed(2)}
 for(let t=0;t<=t1;t+=.5){const x=el('text',{x:X(t),y:H-7,'text-anchor':'middle','font-size':11,fill:'var(--ink2)'},g);x.textContent=t.toFixed(1)+' s'}
 j.cliques.slice(0,-1).forEach(e=>{el('line',{x1:X(e[0]),x2:X(e[0]),y1:T,y2:H-B,stroke:'var(--axis)','stroke-width':1},g)});
 const path=(a,k)=>{let d='',pen=0;a.forEach((v,i)=>{if(key!=='op'&&!on[k][i]){pen=0;return}d+=(pen?'L':'M')+X(j.t[i]).toFixed(1)+' '+Y(v).toFixed(1);pen=1});return d};
 el('path',{d:path(s[0],0),fill:'none',stroke:'var(--a)','stroke-width':2,'stroke-linejoin':'round'},g);
 el('path',{d:path(s[1],1),fill:'none',stroke:'var(--b)','stroke-width':2,'stroke-linejoin':'round'},g);
 const cr=el('line',{y1:T,y2:H-B,stroke:'var(--ink2)','stroke-width':1,visibility:'hidden'},g);
 const tip=document.createElement('div');tip.className='tip';c.appendChild(tip);
 g.addEventListener('pointermove',ev=>{const r=g.getBoundingClientRect(),x=(ev.clientX-r.left)*W/r.width;
  const i=Math.max(0,Math.min(j.t.length-1,Math.round((x-L)/(W-L-R)*(j.t.length-1))));
  cr.setAttribute('x1',X(j.t[i]));cr.setAttribute('x2',X(j.t[i]));cr.setAttribute('visibility','visible');
  const f=v=>key=='dy'?v.toFixed(1)+' px':v.toFixed(3);tip.style.display='block';
  const q=k=>key==='op'||on[k][i]?f(s[k][i]):'invisível';tip.innerHTML=`${(j.t[i]*1000).toFixed(0)} ms<br>hoje ${q(0)}<br>proposta ${q(1)}`;
  const left=X(j.t[i])*r.width/W+12;tip.style.left=Math.min(left,r.width-120)+'px';tip.style.top='30px'});
 g.addEventListener('pointerleave',()=>{cr.setAttribute('visibility','hidden');tip.style.display='none'});
}
ORDER.forEach(name=>{
 const sec=document.createElement('section');sec.id=name.replace(/ /g,'-');
 sec.innerHTML=`<div class="head"><h2>${name}</h2><div class="tabs" role="group" aria-label="Velocidade"></div></div><div class="body"></div>`;
 document.getElementById('secs').appendChild(sec);
 const tabs=sec.querySelector('.tabs'),body=sec.querySelector('.body');
 const opts=VEL.map(v=>[v,v,'']);if(D[name].normal.lenta_gif)opts.push(['câmera lenta','normal',D[name].normal.lenta_gif]);
 const show=(o)=>{const j=D[name][o[1]];body.innerHTML='';const im=new Image();im.alt=`${name}, ${o[0]}: hoje à esquerda, proposta à direita`;im.loading='lazy';im.src=o[2]||j.base+'.gif';body.appendChild(im);
  if(name==='Nenhuma'){const p=document.createElement('p');p.textContent='Continua seco: aparece e some na hora, igual a hoje.';body.appendChild(p)}
  else{body.insertAdjacentHTML('beforeend','<div class="legend"><span><i style="background:var(--a)"></i>hoje</span><span><i style="background:var(--b)"></i>proposta</span></div>');CH.forEach(c=>chart(body,j,c[0],c[1]))}
  [...tabs.children].forEach(b=>b.setAttribute('aria-pressed',b.textContent===o[0]))};
 opts.forEach(o=>{const b=document.createElement('button');b.textContent=o[0];b.onclick=()=>show(o);tabs.appendChild(b)});
 show(opts[1]);
});
</script></body></html>'''
for s in styles:
    j = data[s]['normal']
    lg = j['base'] + '-camera-lenta.gif'
    j['lenta_gif'] = lg if os.path.exists(os.path.join(d, lg)) else ''
html = html.replace('%NAV%', ''.join('<a href="#%s">%s</a>' % (s.replace(' ', '-'), s) for s in styles)).replace('%ROWS%', ''.join(rows))
html = html.replace('%DATA%', json.dumps(data, ensure_ascii=False)).replace('%ORDER%', json.dumps(styles, ensure_ascii=False)).replace('%VEL%', json.dumps(VEL, ensure_ascii=False))
open(os.path.join(d, 'index.html'), 'w', encoding='utf-8').write(html)
print('ok', len(styles), 'estilos')
