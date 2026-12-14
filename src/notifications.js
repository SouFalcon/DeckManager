function positionFeed(){
 const box=id('inbox'),bell=id('bell').getBoundingClientRect()
 box.style.left=Math.max(10,Math.min(innerWidth-16-box.offsetWidth,bell.right-box.offsetWidth+44))+'px'
 box.style.top=Math.max(8,Math.min(bell.bottom+12,innerHeight-box.offsetHeight-10))+'px'
}
function openFeed(){
 id('toast').hidden=true
 const box=id('inbox')
 if(box.open){box.close();return}
 unreadOnly=false
 renderFeed()
 box.showModal()
 id('bell').setAttribute('aria-expanded','true')
 positionFeed()
}
function setFilter(only){unreadOnly=only;renderFeed()}
function readAll(){notes.forEach(n=>n.read=true);save();renderFeed()}
function clearFeed(){notes=[];unreadOnly=false;save();renderFeed()}
function dismissNote(index){notes.splice(index,1);save();renderFeed()}
function toggleRead(index){notes[index].read=!notes[index].read;save();renderFeed()}
function notificationSettings(){id('inbox').close();openSettings('notifications')}
function feedButton(iconKey,title,handler,extra=''){
 const label=tr(title)
 return '<button class="feedTool '+extra+'" aria-label="'+label+'" title="'+label+'" onclick="'+handler+'">'+icon(iconKey)+'</button>'
}
function renderFeed(){
 const unread=notes.filter(n=>!n.read).length
 const box=id('inbox'),bell=id('bell')
 id('badge').hidden=!unread
 const title=tr('Notificações')+(unread?' · '+tr('Não lidas')+' ('+unread+')':'')
 bell.setAttribute('aria-label',title);bell.title=title
 const scroll=id('feed')?.scrollTop||0
 let rows='',day=''
 const today=new Date(),yesterday=new Date()
 yesterday.setDate(today.getDate()-1)
 notes.forEach((note,index)=>{
   if(unreadOnly&&note.read)return
   const date=new Date(note.at),key=date.toDateString()
   if(key!==day){
     day=key
     const caption=key===today.toDateString()?tr('Hoje'):key===yesterday.toDateString()?tr('Ontem'):date.toLocaleDateString(prefs.lang)
     rows+='<h3 class="feedDay">'+caption+'</h3>'
   }
   rows+='<article class="note '+(note.read?'':'unread ')+(note.fail||note.stop?'problem':note.action?'pending':'ok')+'">'+
     noteBody(note,true)+'<div class="noteTools">'+
     feedButton('readNote',note.read?'Marcar como não lida':'Marcar como lida','toggleRead('+index+')','readToggle')+
     feedButton('close','Remover aviso','dismissNote('+index+')')+'</div></article>'
 })
 const emptyTitle=!prefs.enabled?'Notificações desativadas':unreadOnly?'Tudo em dia':'Nenhuma notificação'
 const emptyText=!prefs.enabled?'Ative os avisos nas configurações.':unreadOnly?'Você já leu todos os avisos.':'Downloads, tarefas e atualizações aparecerão aqui.'
 const empty='<div class="noNotes">'+icon(unreadOnly?'readAll':'bell')+'<h3>'+tr(emptyTitle)+'</h3><p>'+tr(emptyText)+'</p></div>'
 const actions=feedButton('gear','Configurações','notificationSettings()','feedSettings')+
   feedButton('close','Fechar','this.closest(&quot;dialog&quot;).close()','closePanel')
 const filters='<div class="feedFilters"><button aria-pressed="'+!unreadOnly+'" onclick="setFilter(false)">'+tr('Todas')+'</button>'+
   '<button aria-pressed="'+unreadOnly+'" onclick="setFilter(true)">'+tr('Não lidas')+(unread?' <b>'+unread+'</b>':'')+'</button>'+
   (unread?feedButton('readAll','Marcar como lidas','readAll()','markAll'):'')+'</div>'
 box.innerHTML='<div class="feedTitle"><h2 id="inboxTitle">'+tr('Notificações')+'</h2>'+actions+'</div>'+
  (notes.length?filters:'')+'<div id="feed">'+(rows||empty)+'</div>'+
  (notes.length&&!unreadOnly?'<footer><button class="quiet" onclick="clearFeed()">'+icon('trash')+tr('Limpar tudo')+'</button></footer>':'')
 id('feed').scrollTop=scroll
 if(box.open)positionFeed()
}
function bindDialogs(){
 const box=id('inbox')
 box.addEventListener('close',()=>id('bell').setAttribute('aria-expanded',String(box.open)))
 window.addEventListener('resize',()=>{if(box.open)positionFeed()})
 for(const dialog of document.querySelectorAll('dialog')){
   const outside=e=>{
     const r=dialog.getBoundingClientRect()
     return e.target===dialog&&(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)
   }
   let backdrop=false
   dialog.addEventListener('pointerdown',e=>{backdrop=outside(e)})
   dialog.addEventListener('click',e=>{if(backdrop&&outside(e))dialog.close();backdrop=false})
 }
}

