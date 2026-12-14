paths.player='M3 5h18v14H3z M10 8l6 4-6 4z'
paths.handbrake='M3 4h18v16H3z M7 10h10l-3-3 M17 14H7l3 3'
let mediaQueue=[],track=-1,mediaBusy=false
const ml=(pt,en,es)=>prefs.lang==='en'?en:prefs.lang==='es'?es:pt
const mediaCmd=(op,args={})=>send({action:'media',op,id:mediaQueue[track]?.mediaId,...args})
function closeMedia(){
 const video=id('mediaVideo')
 if(video){video.onerror=null;video.pause();video.removeAttribute('src');video.load()}
 if(mediaQueue.length)mediaCmd('forget',{ids:mediaQueue.map(x=>x.mediaId)})
 mediaQueue=[];track=-1
}
function mediaAdd(v){
 const accept=['player','handbrake'].includes(mode)&&(v.mode===mode||v.mode==='drop')&&!mediaBusy
 const seen=new Set(mediaQueue.map(x=>x.path)),skip=[]
 for(const x of v.items){
  if(!x.mediaId)continue
  if(!accept||seen.has(x.path)){skip.push(x.mediaId);continue}
  seen.add(x.path);mediaQueue.push(x)
 }
 if(skip.length)mediaCmd('forget',{ids:skip})
 if(!accept)return
 if(track<0&&mediaQueue.length)chooseTrack(0)
 else drawTracks()
}
function chooseTrack(i){
 if(!mediaQueue[i]||mediaBusy)return
 track=i;id('mediaStatus').textContent=''
 const video=id('mediaVideo')
 if(video){
  video.src='http://dmstream.localhost/'+mediaQueue[i].mediaId
  video.play().catch(()=>{})
 }
 drawTracks()
}
function drawTracks(){
 const queue=id('mediaQueue')
 queue.replaceChildren()
 mediaQueue.forEach((item,i)=>{
  const row=document.createElement('button')
  row.setAttribute('aria-pressed',String(track===i))
  row.textContent=(i+1)+'   '+item.name
  row.title=item.path;row.onclick=()=>chooseTrack(i);queue.append(row)
 })
 for(const b of document.querySelectorAll('[data-track]'))b.disabled=track<0||mediaBusy
 id('nowPlaying').textContent=mediaQueue[track]?.name||ml('Adicione ou solte arquivos aqui','Add or drop files here','Añade o arrastra archivos aquí')
}
function mediaState(state){
 if(!id('mediaStatus'))return
 if(['install','encode'].includes(state.op)||mediaBusy&&state.error&&!state.op){
  mediaBusy=busy=false
  for(const el of document.querySelectorAll('#toolWork button,#toolOptions button,#toolOptions select'))el.disabled=false
  show('hbCancel',false);drawTracks()
 }
 if(id('hbRun')){
  show('hbRun',!!state.cli);show('hbInstall',!state.cli);show('hbGUI',!!state.gui)
 }
 if(id('vlcRun')){show('vlcRun',!!state.vlc);show('vlcGet',!state.vlc)}
 if(state.op!=='state')id('mediaStatus').textContent=state.error||state.output||ml('Pronto','Ready','Listo')
}
function hbTask(op){
 if(mediaBusy)return
 mediaBusy=busy=true
 for(const el of document.querySelectorAll('#toolWork button,#toolOptions button,#toolOptions select'))el.disabled=el.id!=='hbCancel'
 show('hbCancel',true)
 id('mediaStatus').textContent=op==='encode'?ml('Convertendo…','Encoding…','Convirtiendo…'):ml('Baixando e verificando…','Downloading and verifying…','Descargando y verificando…')
 mediaCmd(op,{preset:value('hbPreset'),dest})
}
function openMedia(k){
 const play=k==='player',work=id('toolWork'),opts=id('toolOptions')
 work.innerHTML='<div class="labLine"><button id="mediaAdd">'+icon('folder')+tr('Adicionar arquivos')+'</button><button id="mediaClear">'+tr('Limpar')+'</button></div>'+
 (play?'<video id="mediaVideo" controls playsinline preload="metadata"></video>':'')+
 '<h3 id="nowPlaying"></h3><p role="status" id="mediaStatus"></p><div id="mediaQueue"></div>'
 id('mediaAdd').onclick=()=>pick('files')
 id('mediaClear').onclick=()=>{closeMedia();openMedia(k)}
 if(play){
  opts.innerHTML='<div class="labOps"><button data-track id="previous">← '+ml('Anterior','Previous','Anterior')+'</button><button data-track id="next">'+ml('Próximo','Next','Siguiente')+' →</button></div>'+
  '<button data-track id="vlcRun" hidden>VLC ↗</button><button id="vlcGet" hidden>VideoLAN · VLC ↗</button>'+
  '<p>'+ml('A compatibilidade depende dos codecs do Windows. Para outros formatos, use o VLC.','Codec support depends on Windows. Use VLC for other formats.','La compatibilidad depende de los códecs de Windows. Usa VLC para otros formatos.')+'</p>'+
  '<h3>'+ml('Serviços oficiais','Official services','Servicios oficiales')+'</h3><div class="labOps"><button id="toYT">YouTube ↗</button><button id="toSpotify">Spotify ↗</button></div><p>'+ml('Abrem no navegador com as regras e anúncios de cada serviço.','Opens in your browser with each service’s own rules and ads.','Se abren en el navegador con las reglas y anuncios de cada servicio.')+'</p>'
  id('mediaVideo').onended=()=>chooseTrack(track+1)
  id('mediaVideo').onerror=()=>{if(track>=0)id('mediaStatus').textContent=ml('Formato incompatível ou arquivo indisponível. Tente o VLC.','Unsupported or missing file. Try VLC.','Formato incompatible o archivo no disponible. Prueba VLC.')}
  id('previous').onclick=()=>chooseTrack((track+mediaQueue.length-1)%mediaQueue.length)
  id('next').onclick=()=>chooseTrack((track+1)%mediaQueue.length)
  id('vlcRun').onclick=()=>mediaCmd('vlc')
  id('vlcGet').onclick=()=>openService('vlc')
  id('toYT').onclick=()=>openService('youtube')
  id('toSpotify').onclick=()=>openService('spotify')
 }else{
  opts.innerHTML='<label>MP4 · H.264<select id="hbPreset"><option>Fast 1080p30</option><option>Fast 720p30</option><option>HQ 1080p30 Surround</option></select></label>'+
   '<button id="hbDest"></button><button id="hbRun" data-track class="primary" hidden>'+ml('Converter vídeo selecionado','Encode selected video','Convertir vídeo seleccionado')+'</button>'+
   '<button id="hbInstall" hidden class="primary">'+ml('Baixar','Download','Descargar')+' HandBrakeCLI · 26 MB</button><button id="hbCancel" hidden>'+tr('Cancelar')+'</button>'+
   '<button id="hbGUI" data-track hidden>'+ml('Abrir no HandBrake','Open in HandBrake','Abrir en HandBrake')+' ↗</button>'+
   '<p>'+ml('Integração independente. O componente opcional vem do projeto oficial. O original é preservado.','Independent integration. Optional component from the official project. Originals are preserved.','Integración independiente. Componente opcional del proyecto oficial. Se conserva el original.')+'</p>'+
   '<div class="labOps"><button id="hbSite">HandBrake ↗</button><button id="hbSource">GPLv2 · GitHub ↗</button></div>'
  id('hbDest').textContent=dest||tr('Pasta de origem')
  id('hbDest').onclick=()=>pick('dest')
  id('hbRun').onclick=()=>hbTask('encode')
  id('hbInstall').onclick=()=>hbTask('install')
  id('hbCancel').onclick=()=>send({action:'cancel'})
  id('hbGUI').onclick=()=>mediaCmd('gui')
  id('hbSite').onclick=()=>openService('handbrake')
  id('hbSource').onclick=()=>openService('hbsource')
 }
 drawTracks()
 if(!window.smoke)mediaCmd('state')
}