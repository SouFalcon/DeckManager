// Optional tools live outside the file-processing queue.
const creative=[
 ['PhotoCraft','Edição de fotos','Ph','#7399ff'],['VectorCraft','Ilustração vetorial','Ve','#ff9563'],
 ['FilmCraft','Edição de vídeo','Fi','#b395ff'],['PDFCraft','Organização e edição de PDFs','Pd','#ff6974'],
 ['EffectCraft','Composição e efeitos visuais','Ef','#bc97ff'],['AniCraft','Animação vetorial 2D','An','#ff975c'],
 ['SoundCraft','Gravação e mixagem de áudio','So','#5fd7b4'],['WordCraft','Documentos de texto','Wo','#69acff'],
 ['DeckCraft','Apresentações','De','#ff8065'],['GridCraft','Planilhas e análise de dados','Gr','#67d8a2']
]
const editorsById=Object.fromEntries(creative.map(a=>[a[0].toLowerCase(),a]))
const installedArts=(window.craftInstalled??={}), releases={}, restartSet=new Set()
let craftWork='',openingEditor='',craftQuery=false
paths.password='M13 9a5 5 0 1 1 4 5L12 19H9V22H3V16L12 7 M17 7h.1'
paths.craft='M3 4h8v8H3z M14 4h7v7h-7z M3 15h7v6H3z M14 14h7v7h-7z'
function isWorkspace(k){return ['pdf','inspector','password','player','handbrake'].includes(k)}
function passwordTool(){
 if(busy)return
 if(!toolActive('password'))return openSettings('tools')
 const box=id('toolWork')
 box.innerHTML=
 '<div class="extraBody"><div class="passLine"><input autocomplete="off" spellcheck="false" type="password" id="generated" readonly aria-label="'+tr('Senha')+'"><button id="reveal">'+tr('Mostrar')+'</button></div>'+
 '<div class="passMeta"><span id="strength"></span><span id="passCount"></span></div><div class="strengthTrack"><i></i></div>'+
 '<div id="levels">'+[[16,'Forte'],[24,'Muito forte'],[40,'Máxima']].map(([n,t])=>'<button data-value="'+n+'">'+tr(t)+' · '+n+'</button>').join('')+'</div>'+
 '<label for="passLength">'+tr('Comprimento')+'</label><input id="passLength" type="range" min="12" max="128" value="24">'+
 '<div id="classes">'+['Maiúsculas','Minúsculas','Números','Símbolos','Evitar caracteres parecidos'].map((t,i)=>'<label><input type="checkbox" '+(i<4?'checked':'')+'>'+tr(t)+'</label>').join('')+'</div>'+
 '<p>'+tr('A senha só é salva se você escolher Guardar senha. O histórico da área de transferência pode guardar cópias.')+'</p>'+
 '<div class="extraActions"><button id="newPass">'+tr('Gerar outra')+'</button><button class="primary" id="copyPass">'+tr('Copiar senha')+'</button></div><div class="vaultActions"><button id="vaultOpen">'+icon('password')+tr('Cofre de senhas')+'</button><button id="vaultSave">'+tr('Guardar senha')+icon('arrow')+'</button></div></div>'
 const options=id('toolOptions')
 const content=box.firstElementChild
 options.append(id('levels'),content.querySelector('label'),id('passLength'),id('classes'),content.querySelector('p'))
 box.replaceChildren(...content.children)
 const field=id('generated'),range=id('passLength'),copy=id('copyPass')
 function generate(){
  const flags=Array.from(id('classes').querySelectorAll('input'),b=>b.checked)
  const sets=['ABCDEFGHIJKLMNOPQRSTUVWXYZ','abcdefghijklmnopqrstuvwxyz','0123456789','!@#$%&*+-_=?.,:;<>/()[]{}~'].filter((_,i)=>flags[i]).map(s=>flags[4]?s.replace(/[01IlOo|]/g,''):s)
  const chars=sets.join(''),n=+range.value
  id('vaultSave').disabled=copy.disabled=!sets.length;copy.textContent=tr('Copiar senha');field.value=''
  for(const b of id('levels').children)b.setAttribute('aria-pressed',String(+b.dataset.value===n))
  id('passCount').textContent=n+' '+tr('caracteres')
  // Rejection sampling for a uniform alphabet and at least one of each selected set.
  const bits=chars.length?Math.floor(n*Math.log2(chars.length)):0
  id('strength').textContent=tr(!bits?'Escolha um grupo.':bits>=150?'Muito forte':bits>=96?'Forte':bits>=70?'Moderada':'Baixa')
  const indicator=box.querySelector('.strengthTrack i')
  indicator.style.width=Math.min(100,bits/1.6)+'%';indicator.style.background=bits>=96?'#36bf92':bits>=70?'#eea951':'var(--accent)'
  if(!chars.length)return
  const buffer=new Uint8Array(256)
  let result
  do{
   result=''
   while(result.length<n){
    crypto.getRandomValues(buffer)
    for(const x of buffer){
     if(x<256-256%chars.length)result+=chars[x%chars.length]
     if(result.length===n)break
    }
   }
  }while(sets.some(set=>![...result].some(c=>set.includes(c))))
  buffer.fill(0);field.value=result
 }
 for(const b of id('levels').children)b.onclick=()=>{range.value=b.dataset.value;generate()}
 id('newPass').onclick=range.oninput=id('classes').onchange=generate
 id('reveal').onclick=()=>{field.type=field.type==='password'?'text':'password';id('reveal').textContent=tr(field.type==='text'?'Ocultar':'Mostrar')}
 copy.onclick=async()=>{
  try{
   if(navigator.clipboard?.writeText)await navigator.clipboard.writeText(field.value)
   else {const type=field.type;field.type='text';field.select();let ok;try{ok=document.execCommand('copy')}finally{field.type=type;field.blur()}if(!ok)throw Error()}
   copy.textContent=tr('Copiada')
  }catch{copy.textContent=tr('Selecione e copie');field.type='text';field.select()}
 }
 id('vaultOpen').onclick=()=>openVault()
 id('vaultSave').onclick=()=>openVault(field.value)
 generate()
}
function craftCheck(all=false){
 if(window.smoke||craftQuery||!window.ipc)return
 if(!all&&!Object.keys(installedArts).length)return
 craftQuery=true;send({action:'craftCheck',all});renderStudio()
}
function openStudio(){
 for(const d of ['preferences','inbox'])id(d).close()
 const box=id('studioDialog')
 if(!box.open)box.showModal()
 renderStudio()
}
function renderStudio(){
 const box=id('studioDialog')
 if(!box?.open)return
 const prev=box.scrollTop
 const disable=craftWork||busy||addingTool||openingEditor?' disabled':''
 box.innerHTML=topPanel('Estúdio criativo','craft')+'<div class="extraBody"><div class="credit"><b>Powered by ArtCraft</b><button onclick="openService(\'artcraft\')">getartcraft.com ↗</button></div>'+
 '<p>'+tr('Editores independentes da ArtCraft Team. Versões em desenvolvimento podem ter falhas. Salve uma cópia dos projetos. Integração não oficial.')+'</p>'+
 '<div class="extraActions"><label>'+tr('Janela do editor')+' <select id="dockMode">'+['Encaixar no DeckManager (experimental)','Janela separada','Janela maximizada'].map((x,i)=>'<option value="'+i+'">'+tr(x)+'</option>').join('')+'</select></label><button '+(craftQuery?'disabled':'')+' onclick="craftCheck(true)">'+tr(craftQuery?'Consultando…':'Verificar versões')+'</button></div>'+
 (restartSet.size?'<button class="primary" onclick="restartDM()">'+tr('Reiniciar o DeckManager')+'</button>':'')+
 '<div id="editorCards">'+Object.entries(editorsById).map(([k,[name,label,glyph,tone]])=>{
 const ver=installedArts[k],r=releases[k],pending=restartSet.has(k)
 const stage=['photocraft','pdfcraft','anicraft'].includes(k)?'Alfa inicial':'Em desenvolvimento'
 const state=pending?'Reinício necessário':r?.offline?'Consulta indisponível':r?.update?'Atualização disponível':ver?'Instalada':'Disponível'
 const btn=(fn,t,dis=disable)=>'<button'+dis+' onclick="'+fn+'(\''+k+'\')">'+tr(t)+'</button>'
 return '<article style="--tint:'+tone+'"><div class="craftName">'+(window.craftIcons?.[k]?'<img width="44" height="44" alt="" src="'+window.craftIcons[k]+'">':'<b>'+glyph+'</b>')+'<div><strong>'+name+'</strong><small>'+tr(label)+'</small></div></div><p>'+tr(stage)+(r?.fixes?' · '+tr('Versão com correções'):'')+'</p><small>'+tr(state)+(ver?' · v'+ver:'')+(r?.size&&(!ver||r.update)?' · '+Math.ceil(r.size/1e6)+' MB':'')+'</small><div class="artButtons">'+
 (craftWork===k?'<span id="craftMeter">'+tr('Instalando…')+'</span><button onclick="send({action:\'craftCancel\'})">'+tr('Cancelar')+'</button>':pending?btn('restartDM','Reiniciar'):(ver?btn('launchArt',openingEditor===k?'Abrindo…':'Abrir',restartSet.size?' disabled':disable):'')+(!ver||r?.update?btn('installArt',ver?'Atualizar':'Instalar'):''))+'</div></article>'
 }).join('')+'</div><p>'+tr('Os downloads vêm das releases oficiais no GitHub. Os créditos e as licenças acompanham cada editor. Após atualizar, feche os editores e reinicie o DeckManager.')+'</p></div>'
 id('dockMode').value=prefs.maxCraft?'2':prefs.embedCraft===false?'1':'0'
 id('dockMode').onchange=e=>{prefs.embedCraft=e.target.value==='0';prefs.maxCraft=e.target.value==='2';save()}
 box.scrollTop=prev
}
function installArt(k){
 if(!editorsById[k]||busy||addingTool||craftWork||openingEditor)return
 if(!confirm(editorsById[k][0]+' · '+tr('Baixar o pacote oficial para Windows? Atualizações exigem reiniciar o DeckManager.')))return
 craftWork=k;openStudio();send({action:'craftInstall',id:k,version:releases[k]?.version||''})
}
function launchArt(k){
 if(!installedArts[k]||craftWork||busy||openingEditor||restartSet.size)return
 openingEditor=k;renderStudio();send({action:'craftLaunch',id:k,embed:!prefs.maxCraft&&prefs.embedCraft!==false,maximize:!!prefs.maxCraft})
}
function restartDM(){
 if(confirm(tr('Salve o trabalho e feche os editores. Reiniciar o DeckManager agora?')))send({action:'craftRestart'})
}
function artMessage(v){
 if(v.craftLatest){
 const k=v.craftLatest
 if(!editorsById[k])return
 releases[k]=v
 if(v.update&&!restartSet.has(k)&&!notes.some(n=>n.art===k&&n.key===v.version)){
 notes=notes.filter(n=>n.art!==k)
 notify({action:'art',art:k,kind:'craft',category:'updates',key:v.version})
 }
 }else if(v.craftChecked)craftQuery=false
 else if(v.craftProgress){
 const el=id('craftMeter');if(el)el.textContent=Math.floor(100*v.doneBytes/v.totalBytes)+'%';return
 }else if(v.craftDone){
 const k=v.craftDone;craftWork='';installedArts[k]=v.version;delete releases[k]
 notes=notes.filter(n=>n.art!==k)
 if(v.restart)restartSet.add(k)
 registerEditors();refreshLauncher()
 notify({kind:'craft',category:'updates',ok:1,editor:k,reboot:v.restart})
 save();renderFeed()
 }else if(v.craftError){craftWork='';openingEditor='';alert(tr(v.craftError))}
 else if(v.craftExternal){openingEditor='';if(v.fallback)alert(tr('Não foi possível encaixar o editor. Confira a janela externa.'))}
 else if(v.craftDocked){
 openingEditor='';id('studioDialog').close()
 id('dockBar').hidden=false;id('dockTitle').textContent=editorsById[v.craftDocked][0]+' · Powered by ArtCraft'
 }else if(v.craftDetached){id('dockBar').hidden=true;openStudio()}
 else return
 renderStudio()
}

const labNames={player:"Player",handbrake:"HandBrake",pdf:'PDF Tools',inspector:'Media Inspector'}
paths.pdf='M5 3h10l4 4v14H5z M14 3v6h5 M8 13h8 M8 17h5'
paths.inspector='M3 9v6 M7 5v14 M11 8v7 M15 5v3 M19 6v2 M20 15a4 4 0 1 1-8 0 4 4 0 0 1 8 0 M19 18l3 3'
let lab
const labSafe=x=>String(x??'—').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const labFile=x=>labSafe(x.split(/[\\/]/).pop())
function openLab(k){
 if(!toolActive(k))return openSettings('tools')
 if(busy||craftWork||addingTool)return
 lab={tool:k,files:[],dest:'',op:'merge',range:'',angle:'90',waiting:false}
 drawLab()
}
function drawLab(){
 const pdf=lab.tool==='pdf',ops={merge:'Juntar PDFs',extract:'Extrair páginas',rotate:'Girar páginas',optimize:'Otimizar PDF'}
 const help=pdf?{merge:'Adicione dois ou mais PDFs e ajuste a ordem pelas setas.',extract:'Escolha um PDF e informe as páginas desejadas.',rotate:'Gire todas as páginas de um PDF no sentido horário.',optimize:'Reorganiza os dados sem reduzir a resolução. O tamanho pode aumentar.'}[lab.op]:'Consulte formato, duração, resolução e codecs de cada faixa. Os arquivos ficam no seu computador.'
 const d=id('toolWork'),options=id('toolOptions')
 d.innerHTML='<div class="extraBody">'+
 (pdf?'<div class="labOps">'+Object.entries(ops).map(([k,t])=>'<button aria-pressed="'+(k===lab.op)+'" onclick="lab.op=\''+k+'\';drawLab()">'+tr(t)+'</button>').join('')+'</div>':'')+
 '<p>'+tr(help)+'</p><div class="labLine"><button onclick="labSend(false)">'+icon('folder')+tr('Adicionar arquivos')+'</button>'+
 (pdf&&lab.op==='extract'?'<input id="labRange" aria-label="'+tr('Extrair páginas')+'" placeholder="1-3,5,8" maxlength="256" oninput="lab.range=this.value;labReady()">':'')+
 (pdf&&lab.op==='rotate'?'<select aria-label="'+tr('Girar páginas')+'" onchange="lab.angle=this.value">'+[90,180,270].map(x=>'<option value="'+x+'" '+(lab.angle==x?'selected':'')+'>'+x+'°</option>').join('')+'</select>':'')+
 (lab.files.length?'<button onclick="lab.files=[];drawLab()">'+tr('Limpar')+'</button>':'')+'</div>'+
 '<div class="labFiles">'+lab.files.map((f,i)=>'<div><small>'+(i+1)+'</small><span title="'+labSafe(f)+'">'+labFile(f)+'</span>'+
 (pdf&&lab.op==='merge'?[[-1,'↑','Mover para cima'],[1,'↓','Mover para baixo']].map(([n,a,t])=>'<button aria-label="'+tr(t)+'" '+(lab.files[i+n]?'':'disabled')+' onclick="lab.files.splice('+(i+n)+',0,lab.files.splice('+i+',1)[0]);drawLab()">'+a+'</button>').join(''):'')+
 '<button aria-label="'+tr('Remover')+'" onclick="lab.files.splice('+i+',1);drawLab()">×</button></div>').join('')+'</div>'+
 (pdf?'<div class="labLine"><button onclick="labSend(true)">'+tr('Destino')+'</button><small>'+labSafe(lab.dest||tr('Pasta do primeiro PDF'))+'</small>'+(lab.dest?'<button onclick="lab.dest=\'\';drawLab()">×</button>':'')+'</div><p>'+tr('Uma nova cópia será criada. Os originais serão preservados.')+'</p>':'')+
 '<button id="labGo" class="primary" onclick="labSend(null)">'+tr(pdf?ops[lab.op]:'Analisar mídia')+icon('arrow')+'</button><div id="labResult" role="status"></div></div>'
 const content=d.firstElementChild,bar=content.querySelector('.labLine'),files=content.querySelector('.labFiles')
 const pick=bar.querySelector('button')
 pick.className='primary'
 const tools=document.createElement('div')
 tools.className='labLine'
 tools.append(pick)
 const clear=bar.querySelector('button')
 if(clear)tools.append(clear)
 if(!bar.children.length)bar.remove()
 if(!lab.files.length){
  files.classList.add('empty')
  files.innerHTML=icon(lab.tool)+'<h3>'+tr('Arraste arquivos aqui')+'</h3><p>'+tr(pdf?'PDF':'Analisar vídeo e áudio')+'</p>'
 }
 const result=id('labResult')
 d.append(tools,files,result)
 const count=document.createElement('strong')
 count.className='labCount'
 count.textContent=lab.files.length+' '+tr(lab.files.length===1?'item':'itens')
 content.querySelector('#labGo').before(count)
 options.replaceChildren(...content.children)
 content.remove()
 if(id('labRange'))id('labRange').value=lab.range
 labReady()
}
function labReady(){
 id('labGo').disabled=lab.waiting||!lab.files.length||(lab.tool==='pdf'&&(lab.op==='merge'?lab.files.length<2:lab.files.length!==1||lab.op==='extract'&&!lab.range.trim()))
}
function labSend(folder){
 if(lab.waiting)return
 lab.waiting=true
 document.querySelectorAll('#toolOptions button,#toolWork button,#toolOptions select,#toolOptions input').forEach(e=>e.disabled=true)
 id('labResult').textContent=tr('Aguarde…')
 send(folder===null?{...lab,range:lab.range.replace(/\s/g,''),action:'labRun'}:{action:'labPick',folder})
}
function labReceive(v){
 if(!lab)return
 lab.waiting=false
 if(v.picked?.length){
 if(v.folder)lab.dest=v.picked[0]
 else{
 const files=v.picked.filter(x=>lab.tool!=='pdf'||/\.pdf$/i.test(x))
 if(files.length!==v.picked.length)v.error='Selecione apenas PDFs.'
 else if(lab.files.length+files.length>100)v.error='Limite de 100 arquivos.'
 else lab.files.push(...files)
 }
 }
 drawLab()
 const box=id('labResult')
 if(v.error||v.result)requestAnimationFrame(()=>box.scrollIntoView({block:'nearest'}))
 if(v.error){box.textContent=tr(v.error);return}
 const r=v.result
 if(!r)return
 if(lab.tool==='pdf'){box.innerHTML='<strong>'+tr('PDF criado')+' · '+r.pages+' '+tr('páginas')+' · '+bytes(r.size)+'</strong><p>'+labSafe(r.path)+'</p>';return}
 const rate=n=>+n?Math.round(n/1000)+' kb/s':'—'
 box.innerHTML=r.map(({path,data,error})=>{
 if(error)return '<p>'+labFile(path)+' · '+labSafe(error)+'</p>'
 const f=data.format||{},time=Math.round(+f.duration)
 const duration=Number.isFinite(time)?[Math.floor(time/3600),Math.floor(time%3600/60),time%60].map(n=>String(n).padStart(2,'0')).join(':'):'—'
 return '<article><strong>'+labFile(path)+'</strong><p>'+labSafe(f.format_name)+' · '+bytes(+f.size||0)+' · '+duration+' · '+rate(f.bit_rate)+'</p>'+
 (data.streams||[]).map(a=>{
 const [n,d]=String(a.avg_frame_rate).split('/')
 const info=[a.codec_name,a.profile,a.width&&a.height?a.width+' × '+a.height:null,+d&&+n?+(n/d).toFixed(3)+' fps':null,a.pix_fmt,a.color_space,a.color_transfer,a.sample_rate?a.sample_rate+' Hz':null,a.channel_layout||a.channels,a.bit_rate?rate(a.bit_rate):null,a.tags?.language]
 return '<div><b>#'+labSafe(a.index)+' '+labSafe(a.codec_type)+'</b><span>'+info.filter(Boolean).map(labSafe).join(' · ')+'</span></div>'
 }).join('')+'</article>'
 }).join('')
}

