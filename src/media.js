paths.player='M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0 M10 8l6 4-6 4z'
paths.handbrake='M3 4h18v8 M3 4v16h8 M3 8h18 M8 4v4 M13 4v4 M18 4v4 M7 11l4 3-4 3z M20.5 17a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0 M17 12v2 M17 20v2 M12 17h2 M20 17h2'
let mediaQueue=[],track=-1,mediaBusy=false,hbBatch=null
const ml=(pt,en,es)=>prefs.lang==='en'?en:prefs.lang==='es'?es:pt
const mediaCmd=(op,args={})=>!(window.smoke&&op==='encode')&&send({action:'media',op,id:mediaQueue[track]?.mediaId,...args})
function closeMedia(){
 playbackSerial++
 if(tempTrack){const old=tempTrack;setTimeout(()=>mediaCmd('forget',{ids:[old]}),500)}
 tempTrack=0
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
 track=i;id('mediaStatus').textContent='';if(id('hbBar'))show('hbBar',false)
 const video=id('mediaVideo')
 if(video){
  playItem(mediaQueue[i])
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
  row.title=item.url?item.name:item.path;row.onclick=()=>chooseTrack(i);queue.append(row)
 })
 for(const b of document.querySelectorAll('[data-track]'))b.disabled=track<0||mediaBusy
 if(id('vlcRun'))id('vlcRun').disabled=!mediaQueue[track]?.mediaId||mediaBusy
 id('nowPlaying').textContent=mediaQueue[track]?.name||ml('Adicione ou solte arquivos aqui','Add or drop files here','Añade o arrastra archivos aquí')
}
function mediaState(state){
 if(['probe','compat','youtube'].includes(state.op))return playerResult(state)
 if(!id('mediaStatus'))return
 if(hbBatch&&state.op==='encode'&&!state.error){
  hbBatch.done++
  if(!hbBatch.cancelled&&hbBatch.done<mediaQueue.length){runNextHB();return}
  state.output=ml('Vídeos convertidos','Encoded videos','Vídeos convertidos')+' · '+hbBatch.done+' / '+mediaQueue.length+' · '+state.output
 }
 if(state.op==='encode'||mediaBusy&&state.error&&!state.op){
  hbBatch=null;mediaBusy=busy=false
  for(const el of document.querySelectorAll('#toolWork button,#toolOptions button,#toolOptions select,#hbSettings select,#hbSettings input'))el.disabled=false
  show('hbCancel',false);show('hbBar',!!state.output&&!state.error)
  if(state.output&&!state.error){id('hbProgress').value=100;id('hbPercent').textContent='100%'}
  drawTracks()
 }
 if(id('hbRun')){
  show('hbRun',!!state.cli);show('hbAll',!!state.cli)
 }
 if(id('vlcRun')){show('vlcRun',!!state.vlc);id('vlcRun').disabled=!mediaQueue[track]?.mediaId||mediaBusy;show('vlcGet',!state.vlc)}
 if(state.op!=='state')id('mediaStatus').textContent=state.error||state.output||ml('Pronto','Ready','Listo')
}
function runNextHB(){
 track=hbBatch.done;drawTracks()
 id('hbProgress').removeAttribute('value');id('hbPercent').textContent=''
 id('mediaStatus').textContent=ml('Convertendo','Encoding','Convirtiendo')+' · '+(track+1)+' / '+mediaQueue.length
 mediaCmd('encode',hbBatch.request)
}
function hbTask(all=false){
 if(mediaBusy)return
 const custom=!id('hbCustom').hidden,hb=hbValues()
 if(custom&&!id('hbSettings').validProfile())return
 show('hbBar',true);id('hbProgress').removeAttribute('value');id('hbPercent').textContent=''
 mediaBusy=busy=true
 for(const el of document.querySelectorAll('#toolWork button,#toolOptions button,#toolOptions select,#hbSettings select,#hbSettings input'))el.disabled=el.id!=='hbCancel'
 show('hbCancel',true)
 id('mediaStatus').textContent=ml('Convertendo…','Encoding…','Convirtiendo…')
 const request={preset:custom?'custom':value('hbPreset'),hb,dest}
 if(all){hbBatch={done:0,request};runNextHB()}else mediaCmd('encode',request)
}
function openMedia(k){
 const play=k==='player',work=id('toolWork'),opts=id('toolOptions')
 work.innerHTML='<div class="labLine"><button id="mediaAdd">'+icon('folder')+tr('Adicionar arquivos')+'</button><button id="mediaClear">'+tr('Limpar')+'</button></div>'+
 (play?'<video id="mediaVideo" controls playsinline preload="metadata"></video>':'')+
 '<h3 id="nowPlaying"></h3><p role="status" id="mediaStatus"></p><div id="mediaQueue"></div>'
 id('mediaAdd').onclick=()=>pick('files')
 id('mediaClear').onclick=()=>{closeMedia();openMedia(k)}
 if(play){
  playerUI(work,opts)
 }else{
  opts.innerHTML='<label id="hbPresetLabel">'+ml('Perfil HandBrake','HandBrake preset','Perfil HandBrake')+'<select id="hbPreset"></select></label>'+
   '<div id="hbSummary"></div><div id="hbBar" hidden><progress id="hbProgress" max="100"></progress><output id="hbPercent"></output></div>'+
   '<button id="hbDest"></button><button id="hbRun" data-track class="primary" hidden>'+ml('Converter vídeo selecionado','Encode selected video','Convertir vídeo seleccionado')+'</button>'+
   '<button id="hbAll" data-track hidden>'+ml('Converter toda a fila','Encode entire queue','Convertir toda la cola')+'</button>'+
   '<button id="hbCancel" hidden>'+tr('Cancelar')+'</button>'+
   '<p>'+ml('Motor HandBrake integrado. A conversão é local e preserva os originais.','Built-in HandBrake engine. Encoding runs locally and preserves originals.','Motor HandBrake integrado. La conversión es local y conserva los originales.')+'</p>'+
   '<div class="labOps"><button id="hbSite">HandBrake ↗</button><button id="hbSource">GPLv2 · GitHub ↗</button></div>'
  hbControls(work)
  id('hbDest').textContent=dest||tr('Pasta de origem')
  id('hbDest').onclick=()=>pick('dest')
  const reset=document.createElement('button');reset.id='hbOriginal';reset.textContent=ml('Usar pasta de origem','Use source folder','Usar carpeta de origen')
  reset.onclick=()=>{dest='';id('hbDest').textContent=tr('Pasta de origem')}
  id('hbDest').after(reset)
  id('hbRun').onclick=()=>hbTask()
  id('hbAll').onclick=()=>hbTask(true)
  id('hbCancel').onclick=()=>{if(hbBatch)hbBatch.cancelled=true;send({action:'cancel'})}
  id('hbSite').onclick=()=>openService('handbrake')
  id('hbSource').onclick=()=>openService('hbsource')
 }
 drawTracks()
 if(!window.smoke)mediaCmd('state')
}
const hbProfiles=/*HB_PROFILES*/[]
function hbControls(work){
 const word=ml, source=word('Original','Source','Original'),none=word('Nenhum','None','Ninguno')
 const tracks=['1','2','3','4','5','6','7','8']
 const options=(values,selected)=>values.map(item=>{
  const [v,label]=Array.isArray(item)?item:[item,item]
  return '<option value="'+v+'" '+(v===selected?'selected':'')+'>'+label+'</option>'
 }).join('')
 const select=(key,label,values,selected)=>'<label>'+label+'<select data-hb="'+key+'">'+options(values,selected)+'</select></label>'
 const check=(key,label,on=false)=>'<label class="hbToggle"><input type="checkbox" data-hb="'+key+'" '+(on?'checked':'')+'>'+label+'</label>'
 const presets=id('hbPreset')
 presets.innerHTML=options(hbProfiles)
 const tabs=[word('Vídeo','Video','Vídeo'),word('Dimensões','Dimensions','Dimensiones'),word('Áudio','Audio','Audio'),word('Legendas','Subtitles','Subtítulos'),word('Filtros','Filters','Filtros')]
 const both=word('Formato','Format','Formato')
 const panel=document.createElement('div')
 panel.id='hbSettings';work.append(panel)
 const num=(key,label,min,max,start)=>'<label>'+label+'<input type="number" required data-hb="'+key+'" min="'+min+'" max="'+max+'" value="'+start+'"></label>'
 const auto=['auto',word('Automático','Auto','Automático')]
 tabs.push(word('Trecho','Time range','Fragmento'))
 panel.innerHTML='<div class="hbTabs" id="hbModes">'+[
  ['handbrake',word('Perfis prontos','Presets','Perfiles')],
  ['gear',word('Personalizado simples','Simple custom','Personalizado simple')],
  ['convert',word('Personalizado avançado','Advanced custom','Personalizado avanzado')]
 ].map(([key,title])=>'<button>'+icon(key)+title+'</button>').join('')+'</div>'+
 '<div id="hbQuick"><h3></h3><p>'+word('Escolha um perfil na configuração ou ajuste os parâmetros no modo Personalizado.','Choose a preset in settings or tune parameters in Custom mode.','Elige un perfil en configuración o ajusta los parámetros en el modo personalizado.')+'</p></div>'+
 '<div id="hbCustom" hidden><div id="hbSimple" hidden><h3>'+word('Qual é a prioridade?','What matters most?','¿Qué es lo más importante?')+'</h3><div id="hbIntent" class="hbTabs">'+
 [word('Arquivo menor','Smaller file','Menor tamaño'),word('Equilíbrio','Balanced','Equilibrio'),word('Mais detalhes','More detail','Más detalle')].map((t,i)=>'<button>'+t+'<small>RF '+[28,22,18][i]+'</small></button>').join('')+'</div>'+
 '<div class="hbSimpleGrid"></div><p>'+word('O vídeo mantém a proporção e os FPS originais. A primeira faixa de áudio é convertida em estéreo.','Keeps the original aspect ratio and frame rate. Converts the first audio track to stereo.','Se conservan la proporción y los FPS originales. La primera pista de audio se convierte a estéreo.')+'</p></div>'+
 '<div id="hbAdvanced"><div class="hbTabs" id="hbNav">'+tabs.map(t=>'<button>'+t+'</button>').join('')+'</div>'+
 '<div class="hbPanel">'+select('format',both,[['mp4','MP4'],['mkv','MKV'],['webm','WebM']])+select('video','Codec',[])+
 select('speed',word('Velocidade','Speed','Velocidad'),[['fast',word('Rápida','Fast','Rápida')],['medium',word('Equilibrada','Balanced','Equilibrada')],['slow',word('Lenta','Slow','Lenta')]],'medium')+
 select('fps','FPS',[['source',source],'23.976','24','25','29.97','30','48','50','59.94','60','120'])+
 select('control',word('Controle de taxa','Rate control','Control de tasa'),[['quality',word('Qualidade constante','Constant quality','Calidad constante')],['bitrate',word('Bitrate médio','Average bitrate','Bitrate medio')]])+
 '<label>RF · <output id="hbRF">22</output><input type="range" min="0" max="51" value="22" data-hb="quality"></label>'+
 '<label>kb/s<input type="number" min="100" max="200000" value="4500" required data-hb="kbps"></label>'+
 select('profile',word('Perfil H.264','H.264 profile','Perfil H.264'),[auto,'baseline','main','high'])+
 select('tune',word('Tipo de conteúdo','Content tuning','Tipo de contenido'),[auto,['film',word('Cinema','Film','Cine')],['animation',word('Animação','Animation','Animación')],['grain',word('Preservar grão','Preserve grain','Conservar grano')],['stillimage',word('Imagem fixa','Still image','Imagen fija')],['fastdecode',word('Decodificação rápida','Fast decoding','Decodificación rápida')],['zerolatency',word('Baixa latência','Low latency','Baja latencia')]])+
 '<p class="hbHint" id="hbHint"></p>'+check('turbo',word('1ª passagem rápida','Turbo first pass','Primera pasada rápida'))+
 check('twoPass',word('Duas passagens','Two passes','Dos pasadas'))+check('cfr',word('FPS constante','Constant FPS','FPS constantes'))+check('web',word('Otimizar para web','Web optimized','Optimizar para web'),true)+check('chapters',word('Marcadores de capítulos','Chapter markers','Marcadores de capítulos'),true)+check('meta',word('Copiar metadados','Copy metadata','Copiar metadatos'))+'</div>'+
 '<div class="hbPanel">'+select('height',word('Altura máxima','Maximum height','Altura máxima'),[['source',source],...['2160','1440','1080','720','576','480','360'].map(h=>[h,h+'p'])])+
 select('crop',word('Recorte de bordas','Edge crop','Recorte de bordes'),[['none',word('Sem recorte','No crop','Sin recorte')],['auto',word('Automático','Auto','Automático')],['conservative',word('Conservador','Conservative','Conservador')]])+
 select('angle',word('Rotação','Rotation','Rotación'),['0','90','180','270'].map(x=>[x,x+'°']))+check('flip',word('Espelhar horizontalmente','Flip horizontally','Voltear horizontalmente'))+
 check('limitWidth',word('Limitar largura','Limit width','Limitar ancho'))+num('width',word('Largura máxima','Max width','Ancho máximo')+' · px',32,16384,1920)+
 ['top','bottom','left','right'].map((k,i)=>num(k,[word('Topo','Top','Arriba'),word('Base','Bottom','Abajo'),word('Esquerda','Left','Izquierda'),word('Direita','Right','Derecha')][i]+' · px',0,8192,0)).join('')+
 '<p class="hbHint">'+word('Recorte as bordas em pixels. Os limites de largura e altura preservam a proporção.','Crop edges in pixels. Width and height limits preserve aspect ratio.','Recorta bordes en píxeles. Los límites de tamaño mantienen la proporción.')+'</p></div>'+
 '<div class="hbPanel">'+select('audio',word('Faixa de áudio','Audio track','Pista de audio'),[...tracks,['all',word('Todas','All','Todas')],['none',word('Sem áudio','No audio','Sin audio')]])+select('codec','Codec',[])+
 select('ab','Bitrate · kb/s',['96','128','160','192','256','320','448'],'160')+
 select('mix',word('Canais','Channels','Canales'),[['mono','Mono'],['stereo','Stereo'],['5point1','5.1']],'stereo')+
 select('rate',word('Amostragem','Sample rate','Muestreo')+' · kHz',[auto,'32','44.1','48'])+num('gain',word('Ganho','Gain','Ganancia')+' · dB',-20,20,0)+check('align',word('Alinhar áudio e vídeo','Align audio and video','Alinear audio y vídeo'))+
 '<p class="hbHint">'+word('Confira as faixas no Media Inspector. Escolha um número que exista no vídeo.','Check track numbers in Media Inspector. Choose an existing track.','Comprueba las pistas en Media Inspector y elige una pista existente.')+'</p></div>'+
 '<div class="hbPanel">'+select('sub',word('Faixa de legenda','Subtitle track','Pista de subtítulos'),[['none',none],...tracks])+
 check('burn',word('Gravar na imagem','Burn into video','Incrustar en el vídeo'),true)+check('defaultSub',word('Legenda padrão','Default subtitle','Subtítulo predeterminado'))+
 '<p class="hbHint">'+word('Escolha uma faixa existente no arquivo. No WebM, a legenda é gravada no vídeo. Para alternar a legenda, prefira MKV.','Select an existing track. WebM burns subtitles into the video. Use MKV for switchable subtitles.','Elige una pista existente. WebM incrusta los subtítulos. Usa MKV para poder desactivarlos.')+'</p></div>'+
 '<div class="hbPanel">'+select('noise',word('Reduzir ruído · HQDN3D','Denoise · HQDN3D','Reducir ruido · HQDN3D'),[['none',none],['ultralight',word('Muito leve','Very light','Muy leve')],['light',word('Leve','Light','Leve')],['medium',word('Médio','Medium','Medio')],['strong',word('Forte','Strong','Fuerte')]])+check('decomb',word('Desentrelaçar · Decomb','Deinterlace · Decomb','Desentrelazar · Decomb'))+check('gray',word('Preto e branco','Grayscale','Blanco y negro'))+'</div>'+
 '<div class="hbPanel">'+check('segment',word('Converter só um trecho','Encode a section','Convertir un fragmento'))+num('start',word('Início','Start','Inicio')+' · s',0,604800,0)+num('duration',word('Duração','Duration','Duración')+' · s',1,604800,30)+'<p class="hbHint" id="hbTime"></p></div></div>'+
 '<div class="hbSave"><button id="hbStore">'+icon('check')+word('Salvar perfil','Save profile','Guardar perfil')+'</button><button id="hbLoad">'+word('Usar perfil salvo','Use saved profile','Usar perfil guardado')+'</button><button id="hbReset">'+word('Restaurar padrões','Reset defaults','Restablecer ajustes')+'</button></div></div>'
 const f=k=>panel.querySelector('[data-hb="'+k+'"]')
 f('crop').add(new Option(word('Manual · pixels','Manual · pixels','Manual · píxeles'),'custom'))
 const sharp=f('noise').parentElement.cloneNode(true)
 sharp.firstChild.textContent=word('Nitidez','Sharpness','Nitidez')+' · Unsharp'
 sharp.querySelector('select').dataset.hb='sharp'
 f('noise').parentElement.after(sharp)
 const grid=panel.querySelector('.hbSimpleGrid')
 grid.innerHTML=(select('format',both,[['mp4','MP4 · H.264'],['mkv','MKV · H.265'],['webm','WebM · VP9']])+select('height',word('Altura máxima','Max height','Altura máxima'),[['source',source],'2160','1440','1080','720','480'])+f('speed').parentElement.outerHTML+select('ab',word('Áudio','Audio','Audio')+' · kb/s',['96','128','160','192','256'],'160')).replaceAll('data-hb=','data-simple=')
 const simple=k=>grid.querySelector('[data-simple="'+k+'"]')
 panel.simpleValues=()=>{
  const format=simple('format').value
  return {simple:true,format,video:{mp4:'x264',mkv:'x265',webm:'VP9'}[format],speed:simple('speed').value,control:'quality',quality:Number(id('hbIntent').dataset.rf),height:simple('height').value,fps:'source',crop:'none',angle:'0',noise:'none',web:true,chapters:true,audio:'1',codec:format==='webm'?'opus':'av_aac',mix:'stereo',ab:simple('ab').value,sub:'none'}
 }
 const visible=(k,x)=>f(k).parentElement.hidden=!x
 const choose=(group,i)=>[...id(group).children].forEach((el,j)=>el.setAttribute('aria-pressed',String(i===j)))
 const page=i=>{choose('hbNav',i);panel.querySelectorAll('.hbPanel').forEach((el,j)=>el.hidden=i!==j)}
 panel.validProfile=()=>{
  if(!id('hbSimple').hidden)return true
  for(const input of panel.querySelectorAll('input[type=number]')){
   if(input.parentElement.hidden||input.checkValidity())continue
   page([...panel.querySelectorAll('.hbPanel')].indexOf(input.closest('.hbPanel')))
   input.reportValidity();return false
  }
  return true
 }
 const videoNames={x264:'H.264 · x264',x265:'H.265 · x265',x265_10bit:'H.265 · 10-bit',svt_av1:'AV1 · SVT',svt_av1_10bit:'AV1 · 10-bit',VP9:'VP9',nvenc_h264:'H.264 · NVIDIA NVENC',nvenc_h265:'H.265 · NVIDIA NVENC'}
 const audioNames={av_aac:'AAC',ac3:'AC3',mp3:'MP3',opus:'Opus',flac16:'FLAC 16-bit',vorbis:'Vorbis'}
 function formats(){
  const ext=f('format').value
  const allowed=(k,names,keys)=>{const prev=f(k).value;f(k).innerHTML=options(keys.map(x=>[x,names[x]]),prev)}
  allowed('video',videoNames,ext==='webm'?['VP9','svt_av1','svt_av1_10bit']:Object.keys(videoNames).filter(x=>x!=='VP9'))
  allowed('codec',audioNames,ext==='webm'?['opus','vorbis']:ext==='mp4'?['av_aac','ac3','mp3']:['av_aac','ac3','mp3','opus','flac16'])
 }
 function update(){
  const h=hbValues(),custom=!id('hbCustom').hidden,quality=h.control==='quality'
  if(!h.simple){
  visible('profile',h.video==='x264');visible('tune',h.video==='x264')
  visible('turbo',!quality&&h.twoPass&&h.video.startsWith('x26'))
  visible('width',h.limitWidth)
  for(const k of ['top','bottom','left','right'])visible(k,h.crop==='custom')
  for(const k of ['rate','gain','align'])visible(k,h.audio!=='none')
  visible('defaultSub',h.sub!=='none'&&!h.burn&&h.format!=='webm')
  visible('start',h.segment);visible('duration',h.segment)
  id('hbTime').textContent=h.segment?word('Trecho','Section','Fragmento')+' · '+h.start+' s → '+(h.start+h.duration)+' s · '+word('Aplicado a cada vídeo da fila.','Applied to each queued video.','Se aplica a cada vídeo de la cola.'):word('O vídeo inteiro será convertido.','The entire video will be encoded.','Se convertirá todo el vídeo.')
  visible('quality',quality);visible('kbps',!quality);visible('web',h.format==='mp4')
  visible('twoPass',!quality&&/^(x26|VP9)/.test(h.video))
  visible('burn',h.sub!=='none'&&h.format!=='webm')
  for(const key of ['codec','mix','ab'])visible(key,h.audio!=='none'&&(key!=='ab'||h.codec!=='flac16'))
  id('hbRF').textContent=h.quality
  id('hbHint').textContent=(quality?word('RF menor aumenta a qualidade e tende a criar arquivos maiores.','Lower RF increases quality and usually file size.','Un RF menor aumenta la calidad y normalmente el tamaño.'):word('O bitrate controla o tamanho médio do vídeo.','Bitrate controls average video size.','El bitrate controla el tamaño medio del vídeo.'))+(h.video.startsWith('nvenc')?word(' Exige GPU NVIDIA compatível.',' Requires a compatible NVIDIA GPU.',' Requiere una GPU NVIDIA compatible.'):'')
  }
  const profile=presets.value
  id('hbQuick').querySelector('h3').textContent=profile
  id('hbSummary').textContent=custom?[h.format.toUpperCase(),videoNames[h.video],h.height==='source'?source:h.height+'p',quality?'RF '+h.quality:h.kbps+' kb/s',h.audio==='none'?none:audioNames[h.codec]].join('  ·  '):(profile.includes(' MKV ')?'MKV':'MP4')+'  ·  '+profile
 }
 function modeSelect(i){
  choose('hbModes',i);show('hbQuick',!i);show('hbCustom',!!i);show('hbPresetLabel',!i)
  show('hbSimple',i===1);show('hbAdvanced',i===2);show('hbLoad',!!(i===1?prefs.hbSimple:prefs.hbCustom));update()
 }
 function intent(rf){id('hbIntent').dataset.rf=rf;choose('hbIntent',[28,22,18].indexOf(rf))}
 intent(22)
 panel.querySelectorAll('#hbIntent button').forEach((b,i)=>b.onclick=()=>{intent([28,22,18][i]);update()})
 panel.querySelectorAll('#hbModes button').forEach((b,i)=>b.onclick=()=>modeSelect(i))
 panel.querySelectorAll('#hbNav button').forEach((b,i)=>b.onclick=()=>page(i))
 panel.oninput=e=>{if(e.target===f('format'))formats();update()}
 presets.onchange=update
 show('hbLoad',!!prefs.hbCustom)
 id('hbStore').onclick=()=>{
  if(!panel.validProfile())return
  prefs[id('hbSimple').hidden?'hbCustom':'hbSimple']=hbValues();save();show('hbLoad',true)
  id('mediaStatus').textContent=word('Perfil personalizado salvo neste computador.','Custom profile saved on this computer.','Perfil personalizado guardado en este equipo.')
 }
 id('hbLoad').onclick=()=>{
  if(!id('hbSimple').hidden){
   for(const e of grid.querySelectorAll('select'))e.value=prefs.hbSimple[e.dataset.simple]
   intent(prefs.hbSimple.quality);update();return
  }
  const stored=prefs.hbCustom
  if(!stored)return
  f('format').value=stored.format;formats()
  for(const el of panel.querySelectorAll('[data-hb]')){
   const v=stored[el.dataset.hb]
   if(el.type==='checkbox')el.checked=v===true
   else if(v!=null&&(el.tagName!=='SELECT'||[...el.options].some(o=>o.value===v)))el.value=v
  }
  page(0);update()
 }
 id('hbReset').onclick=()=>{
  if(!id('hbSimple').hidden){for(const e of grid.querySelectorAll('select'))e.value=e.dataset.simple==='ab'?'160':e.dataset.simple==='speed'?'medium':e.options[0].value;intent(22);update();return}
  const savedGrid=[...grid.querySelectorAll('select')].map(e=>e.value),rf=id('hbIntent').dataset.rf
  panel.remove();hbControls(work);id('hbModes').lastChild.click()
  document.querySelectorAll('.hbSimpleGrid select').forEach((e,i)=>e.value=savedGrid[i])
  id('hbIntent').children[[28,22,18].indexOf(Number(rf))].click()
 }
 formats();page(0);modeSelect(0)
}
function hbValues(){
 if(!id('hbSimple').hidden)return id('hbSettings').simpleValues()
 return Object.fromEntries([...document.querySelectorAll('#hbSettings [data-hb]')].map(e=>[e.dataset.hb,e.type==='checkbox'?e.checked:['range','number'].includes(e.type)?Number(e.value):e.value]))
}

let playbackSerial=0,tempTrack=0
function playerLink(raw){
 const u=new URL(raw.trim()),host=u.hostname,parts=u.pathname.split('/').filter(Boolean)
 if(u.protocol!=='https:'||u.username||u.password||u.port)throw Error()
 if(['www.youtube.com','youtube.com','m.youtube.com','music.youtube.com','youtu.be'].includes(host)){
  const key=host==='youtu.be'?parts[0]:['shorts','embed','live'].includes(parts[0])?parts[1]:u.searchParams.get('v')
  if(!/^[\w-]{11}$/.test(key||''))throw Error()
  return {key,name:'YouTube · '+key,path:'youtube:'+key}
 }
 if(host==='open.spotify.com'){
  const m=u.pathname.match(/^\/(?:intl-[a-z]+\/)?(track|episode|playlist|album|show|artist)\/([a-zA-Z0-9]{22})\/?$/)
  if(!m)throw Error()
  return {spotify:'https://open.spotify.com/embed/'+m[1]+'/'+m[2],name:'Spotify · '+m[1],path:u.href}
 }
 return {url:u.href,name:host+' · '+(parts.at(-1)||'Stream'),path:u.href}
}
function playerUI(work,opts){
 const v=id('mediaVideo')
 v.insertAdjacentHTML('beforebegin','<form id="playLink"><input aria-label="URL" type="url" required placeholder="https://…  ·  YouTube, Spotify, MP4, MP3"><button class="primary">'+icon('player')+ml('Reproduzir','Play','Reproducir')+'</button></form><div id="playEmpty">'+icon('player')+'<strong>'+ml('Solte um arquivo ou cole um link','Drop a file or paste a link','Suelta un archivo o pega un enlace')+'</strong><span>HTTPS  ·  MP4  ·  MKV  ·  FLAC  ·  WEBM</span></div><div id="spotifyBox"></div>')
 v.hidden=true;v.setAttribute('referrerpolicy','no-referrer')
 id('playLink').onsubmit=e=>{
  e.preventDefault();if(mediaBusy)return
  const input=e.target.firstChild
  try{
   const item=playerLink(input.value),idx=mediaQueue.findIndex(x=>x.path===item.path)
   if(idx<0)mediaQueue.push(item)
   input.value='';chooseTrack(idx<0?mediaQueue.length-1:idx)
  }catch{id('mediaStatus').textContent=ml('Confira o link HTTPS.','Check the HTTPS link.','Revisa el enlace HTTPS.')}
 }
 const select=(key,label,values)=>'<label>'+label+'<select id="'+key+'">'+values.map(([k,t])=>'<option value="'+k+'">'+t+'</option>').join('')+'</select></label>'
 opts.innerHTML='<div class="labOps"><button data-track id="previous">← '+ml('Anterior','Previous','Anterior')+'</button><button data-track id="next">'+ml('Próximo','Next','Siguiente')+' →</button></div>'+
 select('playMode',ml('Reprodução','Playback','Reproducción'),[['auto',ml('Automática','Automatic','Automática')],['direct',ml('Original','Original','Original')],['compat','FFmpeg · H.264 + AAC'],['audio',ml('Só áudio','Audio only','Solo audio')]])+
 '<div class="playPair">'+select('playSpeed',ml('Velocidade','Speed','Velocidad'),[1,.5,.75,1.25,1.5,1.75,2].map(n=>[n,n+'×']))+select('playFit',ml('Imagem','Picture','Imagen'),[['contain',ml('Ajustar','Fit','Ajustar')],['cover',ml('Preencher','Fill','Llenar')],['fill',ml('Esticar','Stretch','Estirar')]])+'</div>'+
 select('playRepeat',ml('Fila','Queue','Cola'),[['off',ml('Em ordem','In order','En orden')],['one',ml('Repetir faixa','Repeat one','Repetir pista')],['all',ml('Repetir fila','Repeat all','Repetir cola')],['random',ml('Aleatório','Shuffle','Aleatorio')]])+
 '<label hidden id="channelLabel">'+ml('Faixa de áudio','Audio track','Pista de audio')+' · FFmpeg<select id="playChannel"></select></label>'+
 '<div id="playInfo"></div><button hidden id="playStop">'+tr('Cancelar')+'</button><button data-track id="vlcRun" hidden>VLC ↗</button><button id="vlcGet" hidden>VideoLAN · VLC ↗</button><p>'+ml('O DeckManager não insere anúncios. Links dependem da origem. O Spotify usa o player oficial e pode limitar a reprodução a uma prévia.','DeckManager adds no ads. Links depend on the source. Spotify uses its official player and may limit playback to a preview.','DeckManager no añade anuncios. Los enlaces dependen del origen. Spotify usa su reproductor oficial y puede limitar la reproducción a una vista previa.')+'</p>'
 id('playStop').onclick=()=>send({action:'cancel'})
 id('playMode').onchange=()=>{if(track>=0)chooseTrack(track)}
 id('playSpeed').onchange=()=>v.playbackRate=Number(value('playSpeed'))
 id('playFit').onchange=()=>v.style.objectFit=value('playFit')
 id('playChannel').onchange=()=>{mediaQueue[track].channel=+value('playChannel');if(value('playMode')!=='audio')id('playMode').value='compat';chooseTrack(track)}
 id('previous').onclick=()=>chooseTrack((track+mediaQueue.length-1)%mediaQueue.length)
 id('next').onclick=()=>chooseTrack((track+1)%mediaQueue.length)
 id('vlcRun').onclick=()=>mediaCmd('vlc')
 id('vlcGet').onclick=()=>openService('vlc')
 v.onended=()=>{
  const how=value('playRepeat'),n=mediaQueue.length
  if(how==='one')return v.play().catch(()=>{})
  chooseTrack(how==='random'?(track+1+Math.floor(Math.random()*Math.max(1,n-1)))%n:how==='all'?(track+1)%n:track+1)
 }
}
function playItem(item){
 const v=id('mediaVideo'),serial=++playbackSerial,m=value('playMode')
 v.onerror=null;v.pause();v.removeAttribute('src');v.load()
 if(tempTrack){const old=tempTrack;setTimeout(()=>mediaCmd('forget',{ids:[old]}),500)}
 tempTrack=0
 id('spotifyBox').replaceChildren();show('playEmpty',false);show('channelLabel',false)
 id('playInfo').textContent='';v.hidden=true
 for(const k of ['playMode','playFit','playSpeed','playRepeat'])id(k).disabled=!!item.spotify
 for(const opt of id('playMode').options)opt.disabled=!item.mediaId&&(opt.value==='compat'||opt.value==='audio'&&!item.key)
 if(!item.mediaId&&id('playMode').selectedOptions[0].disabled)id('playMode').value='auto'
 if(item.spotify){
  const frame=document.createElement('iframe')
  frame.title='Spotify';frame.allow='encrypted-media; autoplay; fullscreen; picture-in-picture'
  frame.setAttribute('sandbox','allow-scripts allow-same-origin allow-presentation')
  frame.src=item.spotify;id('spotifyBox').append(frame)
  id('mediaStatus').textContent=ml('Spotify controla a reprodução. Avance manualmente na fila.','Spotify controls playback. Advance manually.','Spotify controla la reproducción. Avanza manualmente.')
 }else if(item.key){
  id('mediaStatus').textContent=ml('Buscando transmissão…','Finding stream…','Buscando transmisión…')
  mediaCmd('youtube',{serial,key:item.key,audio:m==='audio'})
 }else if(item.mediaId){
  mediaCmd('probe',{serial})
  if(['compat','audio'].includes(m))preparePlayer(item)
  else startPlayer('http://dmstream.localhost/'+item.mediaId,m==='auto')
 }else startPlayer(item.url,false)
}
function startPlayer(src,fallback){
 const v=id('mediaVideo'),serial=playbackSerial
 v.hidden=false
 v.onerror=()=>{
  if(serial!==playbackSerial||!v.error)return
  v.onerror=null
  if(fallback)return preparePlayer(mediaQueue[track])
  id('mediaStatus').textContent=ml('Não foi possível reproduzir. Confira a origem ou tente outro modo.','Playback failed. Check the source or try another mode.','No se pudo reproducir. Revisa el origen o prueba otro modo.')
 }
 v.src=src;v.playbackRate=Number(value('playSpeed'))
 v.play().catch(e=>{if(serial===playbackSerial&&e.name==='NotAllowedError')id('mediaStatus').textContent=ml('Clique em reproduzir.','Press play.','Pulsa reproducir.')})
}
function preparePlayer(item){
 busy=mediaBusy=true
 for(const el of document.querySelectorAll('#toolWork button,#toolOptions select,#toolOptions button'))el.disabled=el.id!=='playStop'
 show('playStop',true)
 id('mediaVideo').hidden=true
 drawTracks()
 id('mediaStatus').textContent=ml('Preparando cópia temporária com FFmpeg…','Preparing a temporary copy with FFmpeg…','Preparando copia temporal con FFmpeg…')
 mediaCmd('compat',{serial:playbackSerial,channel:item.channel||0,audio:value('playMode')==='audio'})
}
function playerResult({op,data,serial}){
 if(serial!==playbackSerial||!id('playInfo')){
  if(op==='compat'&&data)mediaCmd('forget',{ids:[data]})
  return
 }
 const info=id('playInfo')
 if(op==='probe'){
  if(!data?.streams){info.textContent=ml('Metadados indisponíveis','Metadata unavailable','Metadatos no disponibles');return}
  const a=data.streams.filter(t=>t.codec_type==='audio'),sel=id('playChannel')
  sel.replaceChildren(...a.map((t,i)=>new Option((i+1)+' · '+t.codec_name+' · '+t.channels+' ch',i)))
  sel.value=mediaQueue[track].channel||0
  show('channelLabel',a.length>1)
  info.textContent=[data.format?.format_name?.split(',')[0].toUpperCase(),...data.streams.filter(t=>['audio','video'].includes(t.codec_type)).map(t=>[t.codec_name?.toUpperCase(),t.width?t.width+' × '+t.height:t.sample_rate+' Hz'].join(' · ')),data.format?.bit_rate?Math.round(data.format.bit_rate/1000)+' kb/s':''].filter(Boolean).join('\n')
  return
 }
 if(op==='compat'){
  busy=mediaBusy=false;show('playStop',false)
  for(const el of document.querySelectorAll('#toolWork button,#toolOptions select,#toolOptions button'))el.disabled=false
  drawTracks();tempTrack=data||0
 }
 id('mediaStatus').textContent=data?(op==='compat'?'FFmpeg · '+(value('playMode')==='audio'?'AAC':'MP4'):'YouTube'):ml('Mídia indisponível ou operação cancelada.','Media unavailable or operation cancelled.','Contenido no disponible u operación cancelada.')
 if(data)startPlayer(op==='compat'?'http://dmstream.localhost/'+data:data,false)
}

