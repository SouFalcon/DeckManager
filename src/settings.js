Object.assign(paths,{
 bell:'M5 10a7 7 0 0 1 14 0v5l2 3H3l2-3Z M10 21h4 M12 2V1',
 gear:'M10 2H14L15 5 18 6 21 6 23 10 20 12 21 16 19 19 15 19 14 22H10L9 19 5 19 3 16 4 12 1 10 3 6 6 6 9 5Z M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0',
 close:'M6 6L18 18 M6 18L18 6',update:'M20 5V11H14 M4 19V13H10 M20 11A8 8 0 0 0 5 8 M4 13A8 8 0 0 0 19 16',upgrade:'M12 17V3M6 9L12 3 18 9M4 17V21H20V17',error:'M12 8V13M12 17V17.1 M2 12a10 10 0 1 1 20 0 10 10 0 1 1-20 0'
})
paths.app=paths.upgrade
paths.readNote='M19 12a7 7 0 1 1-14 0 7 7 0 1 1 14 0'
paths.readAll='M2 12l5 5L17 7M11 15l2 2L23 7'
const defaults={background:false,nativeAlerts:true,feed:window.defaultFeed||'',lang:'pt-BR',theme:'dark',compact:false,enabled:true,jobs:true,downloads:true,security:true,updates:true,errors:true,banners:true,interval:6}
const saved=window.saved||{}
let prefs={...defaults,...saved.prefs},notes=(saved.notes||[]).slice(0,60),last=saved.last||null,checking=false,selectedPage='general',unreadOnly=false,toastTimer,maintenance='',timer
if(!prefs.feedDisabled && /^https:\/\/deckmanager\.erupsy\.com(?:\/updates)?(?:\/latest\.json|\/)?$/i.test(prefs.feed))prefs.feed=window.defaultFeed
if(!prefs.feed&&!prefs.feedDisabled)prefs.feed=window.defaultFeed||'';let lastProbe=Date.now();
const osTheme=matchMedia('(prefers-color-scheme:light)')
function save(){if(window.ipc&&!window.smoke)send({action:'save',state:{prefs,notes,last}})}
function appearance(){document.body.classList.toggle('light',prefs.theme==='light'||prefs.theme==='system'&&osTheme.matches);document.body.classList.toggle('compactUI',prefs.compact);document.documentElement.lang=prefs.lang}
osTheme.addEventListener('change',appearance)
function change(key,val){
 prefs[key]=val
 if(!prefs.enabled||!prefs.banners)id('toast').hidden=true
 save();appearance();if(key==='lang'&&typeof refreshLauncher==='function'){refreshLauncher();if(mode==='crypto'&&!busy)draw();if(mode==='pack'&&!busy)checkVolumes();if(mode==='extract'&&!busy)inspectionStatus()}renderSettings();renderFeed();localize()
 if(key==='interval')schedule(true)
}
const setting=(title,desc,control)=>'<div class="setting"><div><strong>'+tr(title)+'</strong><p>'+tr(desc)+'</p></div>'+control+'</div>'
function toggle(key,title,desc,disable=false){
 return setting(title,desc,'<input data-pref="'+key+'" type="checkbox" role="switch" aria-label="'+tr(title)+'" '+(prefs[key]?'checked ':'')+(disable?'disabled ':'')+'onchange="change(\''+key+'\',this.checked)">')
}
function picker(key,title,desc,opts){
 return setting(title,desc,'<select aria-label="'+tr(title)+'" onchange="change(\''+key+'\','+(key==='interval'?'+':'')+'this.value)">'+opts.map(([k,label])=>'<option value="'+k+'" '+(prefs[key]===k?'selected':'')+'>'+tr(label)+'</option>').join('')+'</select>')
}
function topPanel(name,k){
 return '<div class="top row"><h2 class="row">'+icon(k)+tr(name)+'</h2><button class="compact closePanel" title="'+tr('Fechar')+'" aria-label="'+tr('Fechar')+'" onclick="this.closest(&quot;dialog&quot;).close()">'+icon('close')+'</button></div>'
}
let addingTool='',removingTool=''
function removeLabel(k){
 return k==='password'?ml('Desativar','Disable','Desactivar'):ml('Desinstalar','Uninstall','Desinstalar')
}
function removeButton(k){
 const lock=busy||addingTool||craftWork||openingEditor||lab?.waiting||checking||restartSet.has(k)
 return '<button class="removeTool" data-remove="'+k+'" '+(lock?'disabled':'')+'>'+icon('trash')+(removingTool===k?'…':removeLabel(k))+'</button>'
}
function requestRemoval(k){
 if(busy||addingTool||craftWork||openingEditor||lab?.waiting||checking||restartSet.has(k))return
 const dlg=document.createElement('dialog')
 dlg.className='panel removeConfirm'
 dlg.innerHTML='<h2></h2><p></p><div><button>'+tr('Cancelar')+'</button><button class="primary">'+removeLabel(k)+'</button></div>'
 dlg.querySelector('h2').textContent=removeLabel(k)+' '+tr(toolInfo[k][0])+'?'
 const msg=editorsById[k]?ml('Feche os editores e salve os projetos fora da pasta de instalação. Todas as versões locais deste editor serão removidas.','Close editors and save projects outside the install folder. All local versions of this editor will be removed.','Cierra los editores y guarda los proyectos fuera de la carpeta de instalación. Se eliminarán todas las versiones locales de este editor.'):
 k==='password'?ml('O cofre e as senhas serão preservados. Você pode reativar esta ferramenta quando quiser.','Your vault and passwords will be kept. You can enable this tool again at any time.','Se conservarán la bóveda y las contraseñas. Puedes reactivar esta herramienta cuando quieras.'):
 ml('Os componentes compartilhados ainda em uso serão mantidos. Você pode reinstalar a ferramenta nesta tela.','Shared components still in use will be kept. You can reinstall this tool here.','Los componentes compartidos en uso se conservarán. Puedes reinstalar la herramienta aquí.')
 dlg.querySelector('p').textContent=msg
 dlg.querySelector('button').onclick=()=>dlg.close()
 dlg.querySelector('.primary').onclick=()=>{
  dlg.close()
  if(busy||addingTool||craftWork||checking||window.smoke)return
  removingTool=addingTool=k
  renderSettings()
  send({action:'removeTool',tool:k})
 }
 dlg.onclose=()=>dlg.remove()
 document.body.append(dlg);dlg.showModal()
}
function finishRemoval(k){
 if(mode===k)tab('home')
 if(editorsById[k]){
  delete installedArts[k];delete releases[k];restartSet.delete(k)
  const i=catalog.indexOf(k);if(i>=0)catalog.splice(i,1)
  notes=notes.filter(n=>n.art!==k)
 }
 prefs.pins=prefs.pins.filter(x=>x!==k);save()
 closeResults();refreshFeatured();renderFeed()
}
function toolActive(k){return k==='craft'||!!window.craftInstalled?.[k]||window.smoke||!window.toolState||window.toolState.tools[k]?.active===true}
function addTool(k){
 if(busy||addingTool||craftWork)return
 addingTool=k;renderSettings();send({action:'addTool',tool:k})
}
function openSettings(page='general'){
 selectedPage=page;renderSettings();if(!id('preferences').open)id('preferences').showModal()
}
let startupPending=false
function setStartup(enabled){
 if(startupPending)return
 startupPending=true
 id('autoStartSwitch')?.setAttribute('disabled','')
 send({action:'startup',enabled})
}
function startupResponse(actual){
 startupPending=false
 if(typeof actual==='boolean')window.autoStart=actual
 if(id('preferences').open)renderSettings()
 if(actual===null)alert(tr('Não foi possível alterar a inicialização no Windows.'))
}
function restoreDefaults(){if(confirm(tr('Restaurar as preferências padrão?'))){if(window.autoStart)setStartup(false);prefs={...defaults};change('interval',6)}}
function renderSettings(){
 const prev=id('feedUrl')?.value
 const pages={general:'Geral',tools:'Ferramentas',notifications:'Notificações',versions:'Atualizações'}
 let html=topPanel('Configurações','gear')+'<div class="bar">'+Object.entries(pages).map(([k,t])=>'<button class="quiet '+(selectedPage===k?'selected':'')+'" onclick="openSettings(\''+k+'\')">'+tr(t)+'</button>').join('')+'</div><div id="prefContent">'
 if(selectedPage==='general'){
 const startup=setting('Iniciar com o Windows','Abrir o DeckManager ao entrar na sua conta do Windows.','<input id="autoStartSwitch" type="checkbox" role="switch" aria-label="'+tr('Iniciar com o Windows')+'" '+(window.autoStart?'checked ':'')+(startupPending?'disabled ':'')+'onchange="setStartup(this.checked)">')
 html+='<div class="box">'+startup+toggle('background','Continuar em segundo plano ao fechar','O X envia o app para a bandeja do Windows. Clique no ícone para voltar ou use o botão direito e Sair para encerrar.')+'</div>'
 html+='<h3>'+tr('Tema')+'</h3><div class="themes">'+[['dark','Escuro'],['light','Claro'],['system','Sistema']].map(([key,title])=>'<button class="themeChoice '+(prefs.theme===key?'selected':'')+'" onclick="change(\'theme\',\''+key+'\')"><span class="mini '+key+'"></span><div>'+tr(title)+(prefs.theme===key?icon('check'):'')+'</div></button>').join('')+'</div><div class="box">'+picker('lang','Idioma','Aplicado imediatamente em todo o app.',[['pt-BR','Português (Brasil)'],['en','English'],['es','Español']])+toggle('compact','Visualização compacta','Mostre mais itens por linha na biblioteca.')+'</div>'
 }else if(selectedPage==='tools'){
 html+='<p>'+tr('Instale as ferramentas que faltam. Componentes compartilhados são baixados uma única vez.')+'</p><div class="box">'
 for(const k of [...mainTools,'pdf','inspector','player','handbrake']){
 if(k==='player'){html+=setting('Player',ml('Temporariamente indisponível','Temporarily unavailable','Temporalmente no disponible'),icon('clock'));continue}
 const t=window.toolState?.tools[k]
 const bytes=(t?.groups||[]).reduce((n,g)=>{const a=window.toolState.groups[g];return n+(a.ready?0:a.length)},0)
 const desc=toolActive(k)?tr('Instalada'):bytes?(bytes<1e6?Math.ceil(bytes/1000)+' KB':Math.ceil(bytes/1e6)+' MB')+' · '+tr('Download'):tr('Disponível no computador')
 html+=setting(modes[k]?.[0]||labNames[k],desc,toolActive(k)?removeButton(k):'<button data-install="'+k+'" class="primary" '+(busy||addingTool?'disabled':'')+' onclick="addTool(\''+k+'\')">'+tr(addingTool===k?'Instalando…':bytes?'Baixar':'Ativar')+'</button>')
 }
 html+=setting('Gerador de senhas','',toolActive('password')?removeButton('password'):'<button class="primary" data-install="password" onclick="addTool(\'password\')">'+tr('Ativar')+'</button>')+
 Object.keys(editorsById).filter(k=>installedArts[k]).map(k=>setting(editorsById[k][0],'Powered by ArtCraft',removeButton(k))).join('')+
 setting('Estúdio criativo','Powered by ArtCraft','<button onclick="openStudio()">'+tr('Gerenciar editores')+'</button>')+'</div><p role="status" id="toolMessage"></p>'
 }else if(selectedPage==='notifications'){
 html+='<div class="box">'+toggle('enabled','Receber notificações','Registre novos avisos na central do DeckManager.')+toggle('nativeAlerts','Avisos na bandeja','Mostre notificações do Windows quando o aplicativo estiver na bandeja.',!prefs.enabled)+toggle('banners','Mostrar banners','Exiba um aviso temporário dentro do app.',!prefs.enabled)+'</div><h3>'+tr('Tipos de aviso')+'</h3><div class="box">'
 for(const [k,t,d] of [['jobs','Arquivos e imagens','Compactação, extração, conversão e Upscayl.'],['downloads','Downloads','Vídeo, áudio e importações do Drive.'],['security','Verificações','Resultados de análises do ClamAV.'],['updates','Atualizações','Novas versões do motor e das bases.'],['errors','Falhas e cancelamentos','Mostre tarefas interrompidas ou com erro.']])html+=toggle(k,t,d,!prefs.enabled)
 html+='</div>'
 }else{
 html+='<div class="box">'+picker('interval','Buscar atualizações','Bases e motor. O app consulta novas versões a cada 5 minutos, exceto no modo manual.',[[0,'Manualmente'],[1,'A cada hora'],[6,'A cada 6 horas'],[24,'Diariamente']])+
 setting('DeckManager · '+window.appVersion,tr(!prefs.feed?'Hospedagem não configurada':last?.app?.status==='failed'?'Não foi possível consultar a hospedagem.':'Atualizações assinadas')+(prefs.feed&&last?.appCheckedAt?' · '+new Date(last.appCheckedAt).toLocaleString(prefs.lang):''),updateButton('app'))+
 setting('ClamAV + FreshClam',last?.local?'ClamAV '+last.local+' · FreshClam '+(last.fresh||'—'):'—',updateButton('upgrade'))+
 setting('Bases de ameaças',last?.db?'Daily '+last.db[1]+' · Main '+last.db[0]+' · Bytecode '+last.db[2]:'—',updateButton('update'))+'</div>'
 html+='<div class="setting"><div><strong>'+tr(checking?'Consultando…':!last?.online?'Consulta pendente':(toolActive('scan')&&(!last.latest||!last.definitions))||last.app?.status==='failed'?'Consulta incompleta':last.refresh||last.upgrade||last.app?.available?'Atualização disponível':'Tudo atualizado')+'</strong><p>'+(last?.at?new Date(last.at).toLocaleString(prefs.lang):'')+'</p></div><button class="primary" onclick="checkNow(true)" '+(checking||busy?'disabled':'')+'>'+icon('update')+tr('Verificar agora')+'</button></div><p>'+tr('O FreshClam atualiza as bases. O pacote para Windows atualiza os dois programas. A instalação só começa ao clicar em Atualizar.')+'</p>'
 }
 if(selectedPage==='versions')html+='<button onclick="openService(\'github\')">Open Source · GPL-3.0-or-later · GitHub ↗</button>'+
 '<h3 style="margin-top:22px">'+tr('Hospedagem do DeckManager')+'</h3><div class="row"><input id="feedUrl" type="url" autocomplete="off" placeholder="https://example.com/deckmanager/"><button onclick="setFeed()">'+tr('Salvar endereço')+'</button></div><p>'+tr('Use a pasta HTTPS que contém latest.json. Deixe em branco para desativar.')+'</p>'
 id('preferences').innerHTML=html+'</div><footer><small>'+icon('check')+tr('Preferências salvas automaticamente')+'</small><button class="quiet" onclick="restoreDefaults()">'+tr('Restaurar padrões')+'</button></footer>'
 for(const b of id('preferences').querySelectorAll('[data-remove]'))b.onclick=()=>requestRemoval(b.dataset.remove)
 if(id('feedUrl')){id('feedUrl').value=prev??prefs.feed;id('feedUrl').nextElementSibling.disabled=checking||busy}
}
function setFeed(){
 let url=value('feedUrl').trim()
 if(url){try{let u=new URL(url);if(u.protocol!=='https:'||u.username||u.password||u.search||u.hash)throw Error();url=u.href}catch{return alert(tr('Use um endereço HTTPS sem parâmetros.'))}}
 if(checking||busy)return
 prefs.feed=url;prefs.feedDisabled=!url;notes=notes.filter(n=>n.action!=='app');if(last)last.app=null;save();renderFeed();renderSettings();if(url)checkNow(true)
}
function available(k){if(k!=='app'&&!toolActive('scan'))return false;if(k==='app')return !!last?.app?.available&&!!prefs.feed;return k==='update'?last?.refresh:last?.upgrade}
function updateButton(k){
 if(k!=='app'&&!toolActive('scan'))return '<small>'+tr('Não instalada')+'</small>'
 if(k==='app'&&!available(k))return '<small>'+tr(prefs.feed&&last?.app?.status==='ok'?'Atualizado':'Não verificado')+'</small>'
 if(!available(k))return '<small>'+tr((k==='update'?last?.definitions:last?.latest)?'Atualizado':'Não verificado')+'</small>'
 return '<button class="primary" '+(busy||checking?'disabled':'')+' onclick="install(\''+k+'\')">'+tr('Atualizar')+(k==='app'?' '+last.app.version:k==='upgrade'?' '+last.latest:'')+'</button>'
}
function checkNow(online){
 if(checking||busy||!window.ipc||window.smoke)return
 if(online)craftCheck()
 checking=true;renderSettings();send({action:'check',online,feed:prefs.feed})
}
function schedule(instant){
 clearInterval(timer)
 if(prefs.interval){timer=setInterval(()=>checkNow(true),prefs.interval*3600000);if(instant)checkNow(true)}
 else if(!last)checkNow(false)
}
function pollUpdates(){
 if(!prefs.interval||checking||window.smoke)return
 const now=Date.now(),elapsed=now-(last?.at||0)
 if(!busy&&(elapsed<0||elapsed>=prefs.interval*3600000)){checkNow(true);return}
 const delay=last?.app?.status==='failed'?60000:300000
 if(prefs.feed&&(now<lastProbe||now-lastProbe>=delay)){
  lastProbe=now
  send({action:'checkApp',feed:prefs.feed})
 }
}
function report(v,appOnly=false){
 checking=false
 lastProbe=Date.now()
 last={...v,at:appOnly?(last?.at||0):lastProbe,appCheckedAt:['ok','failed'].includes(v.app?.status)?lastProbe:0}
 for(const k of appOnly?['app']:['update','upgrade','app']){
 let key=k==='app'?v.app?.version:k==='update'?v.definitions?.join('.'):v.latest
 if(key)notes=notes.filter(x=>x.action!==k||(available(k)&&x.key===key))
 if(key&&available(k)&&!notes.some(x=>x.action===k&&x.key===key))notify({category:'updates',kind:k,action:k,key})
 }
 save();renderSettings();renderFeed()
}
let paintUpdate
function startAppUpdate(){
 const d=document.createElement('dialog')
 d.id='dmUpdate';d.setAttribute('aria-label','DeckManager')
 document.body.appendChild(d);d.oncancel=e=>e.preventDefault()
 paintUpdate=updateView(d,prefs.lang,last.app.version,action=>{
  if(action==='cancel'&&!window.smoke)send({action:'cancel'})
  if(action==='close'){d.close();d.remove();paintUpdate=null}
 })
 busy=true;paintUpdate({phase:'start'});d.showModal()
 if(!window.smoke)send({action:'selfUpdate',feed:prefs.feed,version:last.app.version})
}
function install(k){
 if(craftWork||addingTool)return
 if(busy||checking){if(checking)openSettings("versions");return}
 if(k==='upgrade'&&!last?.upgrade)return
 for(const d of ['preferences','inbox'])id(d).close()
 if(k==='app'){if(available(k)&&!paintUpdate)startAppUpdate();return}
 if(mode==='home')tab('scan')
 maintenance=k
 busy=true;total=1;document.body.classList.add('busy');id('settings').disabled=true;id('go').disabled=false;txt('go','Cancelar')
 let title=tr(k==='upgrade'?'Atualizando ClamAV e FreshClam…':'Atualizando bases…')
 txt('status',title)
 window.ipc.postMessage(JSON.stringify({action:'run',mode:k,version:last?.latest,inputs:[title]}))
}
function finished(v){
 let kind=maintenance||mode
 const category=v.fail||v.stop?'errors':maintenance?'updates':mode==='scan'?'security':['drive','download'].includes(mode)?'downloads':'jobs'
 if(maintenance&&v.success){notes=notes.filter(n=>n.action!==kind);if(last)last[kind==='upgrade'?'upgrade':'refresh']=false;save()}
 notify({kind,category,ok:v.success,fail:v.fail,stop:v.stop})
 if(maintenance){maintenance='';checkNow(!!prefs.interval)}
 renderFeed();renderSettings()
}
function notify(n){
 if(!prefs.enabled||!prefs[n.category])return
 n.at=Date.now();n.read=false;notes.unshift(n);notes=notes.slice(0,60);save();renderFeed()
 if(prefs.nativeAlerts&&window.ipc&&!window.smoke){let summary=document.createElement('div');summary.innerHTML=noteBody(n,false);send({action:'native',message:summary.querySelector('strong').textContent+' · '+summary.querySelector('p').textContent})}
 if(prefs.banners&&!document.querySelector('dialog[open]')){
 let t=id('toast');t.hidden=false;t.innerHTML=noteBody(n,false);t.className='note '+(n.fail||n.stop||n.action?'':'ok')
 clearTimeout(toastTimer);toastTimer=setTimeout(()=>t.hidden=true,5500)
 }
}
function noteBody(n,full){
 const craftId=n.art||n.editor
 if(craftId&&Object.hasOwn(editorsById,craftId)){
 const title=editorsById[craftId][0]
 const desc=tr(n.art?'Atualização disponível':n.reboot&&restartSet.size?'Reinício necessário':'Ferramenta instalada.')
 const action=full?(n.art?'<button class="primary" onclick="installArt(\''+craftId+'\')">'+tr('Atualizar')+'</button>':n.reboot&&restartSet.size?'<button class="primary" onclick="restartDM()">'+tr('Reiniciar')+'</button>':''):''
 return '<span>'+icon('craft')+'</span><div><strong>'+title+'</strong><p>'+desc+'</p>'+action+'</div>'
 }
 let label=n.kind==='app'?'DeckManager':n.kind==='upgrade'?'ClamAV + FreshClam':n.kind==='update'?tr('Bases de ameaças'):tr(modes[n.kind]?.[0]||'Atividade')
 let desc=n.updated?tr('Concluído')+' · v'+String(n.updated).replace(/[^0-9.]/g,''):n.action?tr('Atualização disponível')+(['upgrade','app'].includes(n.kind)?' · '+n.key:''):n.stop?tr('Cancelado'):n.fail?tr('Falhas')+' · '+n.fail+' / '+(n.ok+n.fail):tr('Concluído')+' · '+n.ok
 return '<span>'+icon(n.fail||n.stop?'error':n.kind)+'</span><div><strong>'+label+'</strong><p>'+desc+'</p>'+(full?'<small>'+new Date(n.at).toLocaleTimeString(prefs.lang,{hour:'2-digit',minute:'2-digit'})+'</small>'+(n.action?updateButton(n.kind):''):'')+'</div>'
}
function testSettings(){
 change('lang','en');change('theme','light');openSettings('notifications')
 if(!document.body.classList.contains('light')||!id('preferences').textContent.includes('Notifications'))return false
 id('preferences').close();change('lang','es');finished({success:2,fail:0,stop:false})
 if(!id('feed').textContent.includes('Completado'))return false
 change('enabled',false);finished({success:1,fail:0,stop:false})
 if(notes.length!==1)return false
 change('enabled',true);change('background',true);if(!prefs.background)return false;prefs.feed='https://example.org/';report({online:true,app:{version:'3.0.0',available:true,status:'ok'},local:'1.0.0',latest:'1.0.1',upgrade:true,definitions:[63,99,3],refresh:true,db:[63,95,3]})
 openSettings('versions');return id('feed').querySelectorAll('button.primary').length===3&&id('preferences').textContent.includes('Actualizar')
}

