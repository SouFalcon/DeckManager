Object.assign(paths,{
 premiere:'M3 9h18v11H3z M3 9l-1-4 18-3 1 4z M7 5l3 3m4-4 3 3 M11 12l-3 3 3 3 M8 15h8',
 tray:'M3 13v6a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-6M3 15h5l2 3h4l2-3h5M12 2v10m-4-4 4 4 4-4',
 crypto:'M5 10h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2M7 10V7a5 5 0 0 1 10 0v3M12 15v2',
 info:'M12 22a10 10 0 1 1 0-20 10 10 0 1 1 0 20M12 11v6M12 7v.2',
 squares:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
 rows:'M4 5h1m4 0h11M4 12h1m4 0h11M4 19h1m4 0h11',
 find:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6',
 pin:'M8 3h8l-1 8 4 4H5l4-4z M12 15v7',
 pack:'M3 7l9-5 9 5v10l-9 5-9-5z M3 7l9 5 9-5M12 12v10M8 5l8 5v4',
 convert:'M3 9a9 9 0 0 1 15-3l3 3m0-6v6h-6M21 15a9 9 0 0 1-15 3l-3-3m0 6v-6h6'
})
id('toTray').innerHTML=icon('tray')
const mainTools=['pack','extract','convert','drive','download','upscale','scan','crypto','premiere']
const catalog=[...mainTools,'password','pdf','inspector','player','handbrake','craft']
const defaultsHome=['convert','upscale','scan','password']
const spotlight=[...new Set([...defaultsHome,...catalog])].filter(toolActive).slice(0,4)
const highlights=()=>[...new Set(['password','scan','upscale','convert','craft','pdf','inspector',...catalog])].sort((a,b)=>Number(toolActive(b))-Number(toolActive(a)))
const toolInfo={player:['Player','Player','Reproduza arquivos ou links e confira os codecs de cada arquivo.'],handbrake:['HandBrake','HandBrake','Converta vídeos para MP4, MKV ou WebM com perfis prontos ou personalizados.'],...modes,password:['Gerador de senhas','Gerador de senhas','Gere senhas e guarde suas contas no cofre local.'],pdf:['PDF Tools','PDF Tools','Organizar páginas'],inspector:['Media Inspector','Media Inspector','Analisar vídeo e áudio'],craft:['Estúdio criativo','Estúdio criativo','Powered by ArtCraft']}
const blurbs={player:'Músicas e vídeos em fila',handbrake:'Conversão de vídeo em lote',premiere:'Crie cópias para versões anteriores',crypto:'Proteja ou recupere arquivos',download:'Baixe por link em lote',upscale:'Amplie imagens com IA',scan:'Analise com o ClamAV'}
const formats={player:'MP4   /   MP3   /   WEBM   /   FLAC',handbrake:'MP4   /   MKV   /   WEBM', password:'XCHACHA20   /   SCRYPT',pdf:'PDF',inspector:'FFPROBE',craft:'ARTCRAFT',premiere:'PREMIERE PRO   /   .PRPROJ',crypto:'AGE   /   AES   /   XCHACHA20   /   7Z   /   ZIP',pack:'ZIP   /   7Z   /   TAR   /   WIM',extract:'ZIP   /   RAR   /   7Z',drive:'GOOGLE DRIVE',convert:'MP4   /   MP3   /   PNG   /   ZIP',download:'MP4   /   MP3',upscale:'UPSCAYL   /   1× – 4×',scan:'CLAMAV'}
function registerEditors(){
 for(const [k,[name,label]] of Object.entries(editorsById)){
  if(!installedArts[k])continue
  if(!catalog.includes(k))catalog.splice(catalog.indexOf('craft'),0,k)
  toolInfo[k]=[name,name,label];blurbs[k]=label;formats[k]='ArtCraft'
  paths[k]=paths.craft
 }
}
registerEditors()
const toolIcon=k=>editorsById[k]&&window.craftIcons?.[k]?'<img width="23" height="23" alt="" src="'+window.craftIcons[k]+'">':icon(k)
const artURL=k=>window.craftIcons?.[k]||'http://deckart.localhost/'+k
const thumb=k=>editorsById[k]?'<span class="editorArt" style="--editor:'+editorsById[k][3]+'">'+toolIcon(k)+'</span>':'<img alt="" draggable="false" src="'+artURL(k)+(artURL(k).startsWith('http')?'?active='+toolActive(k):'')+'">'
let featuredTool=spotlight[0]||'craft', browsing=false
prefs.pins=Array.isArray(prefs.pins)?catalog.filter(k=>prefs.pins.includes(k)):['convert','upscale','scan']
function enter(el){
 if(!matchMedia('(prefers-reduced-motion: reduce)').matches)
  el.animate([{opacity:.35,transform:'translateY(7px)'},{opacity:1,transform:'none'}],{duration:270,easing:'cubic-bezier(.16,1,.3,1)'})
}
function banner(k){
 featuredTool=mode==='home'?k:featuredTool
 const hero=document.querySelector('.hero')
 hero.dataset.tool=k
 id('art').src=artURL(k)+(artURL(k).startsWith('http')?'?active='+toolActive(k):'')
 id('tag').innerHTML=icon(k)+formats[k]
 document.querySelector('h1').textContent=tr(toolInfo[k][1])
 txt('desc',tr(toolInfo[k][2]))
 id('heroBtn').innerHTML=tr(toolActive(k)?k==='pack'?'Compactar arquivos':'Abrir ferramenta':'Instalar em Configurações')+icon('arrow')
 id('heroBtn').onclick=()=>tab(k)
 for(const b of id('featured').children)b.setAttribute('aria-pressed',String(b.dataset.tool===k))
 enter(id('art'));enter(hero.querySelector('.copy'))
}
function renderPins(){
 id('pins').innerHTML=prefs.pins.map(k=>'<button title="'+tr(toolInfo[k][0])+'" data-tool="'+k+'" aria-pressed="'+(mode===k)+'">'+toolIcon(k)+'</button>').join('')
 for(const b of id('pins').children)b.onclick=()=>tab(b.dataset.tool)
}
const fold=s=>s.toLowerCase().normalize('NFD').replace(/\p{M}/gu,'')
const searchAliases={player:'player vlc spotify youtube audio musica video tocar ouvir assistir reproduzir',handbrake:'handbrake transcode reduzir video encode x264 x265 hevc av1 mkv webm bitrate nvenc', 
 pack:'compactar compress archive compactar carpeta zip 7z winrar',extract:'extrair descompactar unzip rar zip extract descomprimir',
 password:'cofre vault guardar senhas contraseña clave bóveda gerador password generator',scan:'clamav antivirus vírus virustotal malware verificar proteção protección',
 inspector:'inspecionar mídia analisar codecs fps resolução metadados bitrate media inspector',pdf:'juntar unir girar páginas merge split rotate pdf',
 crypto:'criptografar descriptografar encrypt decrypt cifrar descifrar aes',drive:'google drive nuvem baixar pasta cloud folder carpeta',
 upscale:'upscale upscayl ampliar imagem imagem ia mejorar imagen aumentar resolução enhance',download:'baixar vídeos música youtube audio baixar links descargar',
 convert:'converter formatos conversão convertir convert',premiere:'downgrade prproj adobe premiere',craft:'artcraft studio editores'
}
const normalizeSearch=s=>fold(s).replace(/[^a-z0-9]+/g,' ').trim()
function matchesQuery(){
 const raw=value('findTool').trim(),q=normalizeSearch(raw)
 if(!q)return raw?[]:catalog
 const words=q.split(' ')
 return catalog.map(k=>{
  const names=[k,...toolInfo[k].slice(0,2).map(tr)].map(normalizeSearch)
  const aliases=normalizeSearch([searchAliases[k],formats[k],k==='craft'?creative.filter(([name])=>!installedArts[name.toLowerCase()]).flat().join(' '):''].join(' '))
  const detail=normalizeSearch([tr(toolInfo[k][2]),tr(blurbs[k]||'')].join(' '))
  const hay=[...names,aliases,detail].join(' ')
  if(!words.every(w=>hay.includes(w)))return null
  const rank=names.includes(q)?0:names.some(n=>n.startsWith(q))?1:names.some(n=>n.includes(q))?2:
    words.every(w=>aliases.split(' ').some(t=>t.startsWith(w)))?3:4
  return {k,rank}
 }).filter(Boolean).sort((a,b)=>a.rank-b.rank||Number(toolActive(b.k))-Number(toolActive(a.k))).map(x=>x.k)
}
function gallery(){
 const keys=browsing?catalog:highlights()
 show('noTools',!keys.length)
 id('tiles').classList.toggle('rows',browsing&&!!prefs.listTools)
 for(const k of ['rows','squares'])id(k).setAttribute('aria-pressed',String(!!prefs.listTools===(k==='rows')))
 id('tiles').innerHTML=keys.map(k=>{
  const pinned=prefs.pins.includes(k)
  const pin=browsing?'<button class="pin" title="'+tr(pinned?'Desafixar':'Fixar na barra')+'" aria-pressed="'+pinned+'">'+icon('pin')+'</button>':''
  return '<div class="entry" data-tool="'+k+'"><button class="tile"><span class="scene">'+thumb(k)+'</span><span class="caption"><strong>'+tr(k==='download'?toolInfo[k][1]:k==='scan'?'Verificação de arquivos':toolInfo[k][0])+'</strong><span>'+tr(toolActive(k)?blurbs[k]||toolInfo[k][2]:'Instalar em Configurações')+'</span></span>'+icon(toolActive(k)?'arrow':'tray')+'</button>'+pin+'</div>'
 }).join('')
 for(const entry of id('tiles').children){
  const k=entry.dataset.tool
  entry.firstChild.onclick=()=>tab(k)
  if(browsing)entry.lastChild.onclick=()=>{
   prefs.pins=catalog.filter(t=>prefs.pins.includes(t)!==(k===t))
   save();renderPins();gallery()
   id('tiles').querySelector('[data-tool="'+k+'"] .pin').focus({preventScroll:true})
  }
 }
}
function refreshLauncher(){
 renderPins()
 id('findTool').setAttribute('aria-label',tr('Buscar ferramentas'))
 if(mode==='home')gallery()
}
function launchPage(m){
 browsing=false
 closeResults()
 document.body.classList.remove('library')
 id('start').classList.toggle('active',m==='home')
 id('library').classList.toggle('active',m!=='home')
 for(const k of ['deck','heroBtn','featured'])show(k,m==='home')
 txt('galleryTitle',tr('Ferramentas em destaque'))
 banner(m==='home'?featuredTool:m)
 refreshLauncher()
 enter(document.querySelector(m==='home'?'#deck':'aside'))
}
function library(){
 if(busy||lab?.waiting)return
 closeResults()
 if(mode!=='home')tab('home')
 browsing=true
 document.body.classList.add('library')

 id('start').classList.remove('active')
 id('library').classList.add('active')
 txt('galleryTitle',tr('Ferramentas'))
 document.querySelector('main').scrollTop=0
 gallery()
}
function refreshFeatured(){
 const picks=[...new Set([...defaultsHome,...catalog])].filter(k=>toolActive(k)&&!editorsById[k]).slice(0,4)
 if(!picks.includes(featuredTool))featuredTool=picks[0]||'craft'
 if(mode==='home')banner(featuredTool)
 id('featured').innerHTML=picks.map(k=>'<button data-tool="'+k+'"><span class="scene">'+thumb(k)+'</span>'+toolInfo[k][0]+'</button>').join('')
for(const b of id('featured').children)b.onclick=()=>banner(b.dataset.tool)
}
refreshFeatured()
for(const k of ['rows','squares']){
 id(k).innerHTML=icon(k)
 id(k).onclick=()=>{prefs.listTools=k==='rows';save();gallery();enter(id('tiles'))}
}
id('allTools').insertAdjacentHTML('beforeend',icon('arrow'))
id('finder').insertAdjacentHTML('afterbegin',icon('find'))
// The menu is independent of the gallery and the current task.
const search=id('findTool'),results=document.createElement('div')
results.id='results'
results.hidden=true
results.setAttribute('role','listbox')
document.body.append(results)
search.setAttribute('role','combobox')
search.setAttribute('aria-controls','results')
search.setAttribute('aria-autocomplete','list')
search.setAttribute('aria-expanded','false')
let highlighted=-1
function closeResults(){
 results.hidden=true
 results.replaceChildren()
 highlighted=-1
 search.value=''
 search.setAttribute('aria-expanded','false')
 search.removeAttribute('aria-activedescendant')
}
function positionResults(){
 if(results.hidden)return
 const rect=id('finder').getBoundingClientRect()
 const top=rect.bottom+8
 results.style.top=top+'px'
 results.style.left=Math.max(10,Math.min(innerWidth-results.offsetWidth-10,rect.right-results.offsetWidth))+'px'
 results.style.maxHeight=Math.max(100,innerHeight-top-16)+'px'
}
function highlightResult(index){
 const rows=results.querySelectorAll('button')
 if(!rows.length)return
 highlighted=(index+rows.length)%rows.length
 rows.forEach((b,i)=>b.setAttribute('aria-selected',String(i===highlighted)))
 search.setAttribute('aria-activedescendant',rows[highlighted].id)
 rows[highlighted].scrollIntoView({block:'nearest'})
}
function suggest(){
 if(busy||lab?.waiting||!search.value.trim())return closeResults()
 const keys=matchesQuery(),query=normalizeSearch(search.value)
 results.replaceChildren()
 search.removeAttribute('aria-activedescendant')
 highlighted=-1
 for(const k of keys){
  const b=document.createElement('button')
  b.type='button';b.tabIndex=-1;b.id='suggest-'+k;b.dataset.tool=k
  b.setAttribute('role','option')
  b.innerHTML='<span class="scene">'+thumb(k)+'</span><span><strong></strong><small></small></span>'+icon('arrow')
  const editor=k==='craft'&&creative.find(([name])=>!installedArts[name.toLowerCase()]&&normalizeSearch(name).includes(query))
  b.querySelector('strong').textContent=editor?editor[0]:tr(toolInfo[k][0])
  b.querySelector('small').textContent=!toolActive(k)?tr('Instalar em Configurações'):editor?tr('Estúdio criativo'):tr(blurbs[k]||toolInfo[k][2])
  b.onmousedown=e=>e.preventDefault()
  b.onclick=()=>{
   closeResults();search.blur()
   if(busy||lab?.waiting)return
   if(mode!==k)tab(k)
   if(editor){
    const card=id('editorCards')?.children[creative.indexOf(editor)]
    if(card){card.tabIndex=-1;card.focus();card.scrollIntoView({block:'nearest'})}
   }
  }
  results.append(b)
 }
 if(!keys.length){
  const empty=document.createElement('p')
  empty.setAttribute('role','status')
  empty.textContent=tr('Nenhuma ferramenta encontrada.')
  results.append(empty)
 }
 results.hidden=false
 results.scrollTop=0
 search.setAttribute('aria-expanded','true')
 positionResults();highlightResult(0)
}
window.addEventListener('resize',positionResults)
for(const event of ['pointerdown','focusin'])document.addEventListener(event,e=>{
 if(!e.target.closest('#finder,#results'))closeResults()
})
window.addEventListener('blur',closeResults)
search.oninput=suggest
search.onkeydown=e=>{
 if(e.isComposing)return
 if(e.key==='Escape'){e.preventDefault();closeResults();search.blur();return}
 if(e.key==='Tab'){closeResults();return}
 if(results.hidden)return
 if(e.key==='Enter'){e.preventDefault();results.querySelector('[aria-selected=true]')?.click()}
 if(e.key==='ArrowDown'||e.key==='ArrowUp'){
  e.preventDefault();highlightResult(highlighted+(e.key==='ArrowDown'?1:-1))
 }
}
document.addEventListener('keydown',e=>{
 if(e.ctrlKey&&e.key.toLowerCase()==='k'&&!busy&&!lab?.waiting&&!document.querySelector('dialog[open]')){
  e.preventDefault();search.focus();search.select()
 }
})
