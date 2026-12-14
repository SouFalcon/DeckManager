paths.miAudio='M3 10v4m4-8v12m5-15v18m5-15v12m4-8v4'
paths.miVideo='M4 4h16v16H4z M4 8h16 M4 16h16 M9 4v4m6-4v4M9 16v4m6-4v4'
paths.miSub='M3 5h18v14H3z M6 12h4m3 0h5M6 15h12'
paths.miCopy='M9 9h11v12H9z M15 6V3H4v12h2'
paths.miDown='M6 9l6 6 6-6'
function inspectorReceive(v){
 if(v.picked){
  const next=[...new Set([...lab.files,...v.picked])]
  if(next.length>100)v.error='Limite de 100 arquivos.'
  else lab.files=next
 }
 if(v.result){
  const expanded=new Set()
  for(const row of v.result)if(lab.files.includes(row.path)){
   lab.reports.set(row.path,row)
   if(row.data&&expanded.size===0)expanded.add(row.path)
  }
  lab.expanded=expanded
 }
 drawInspector()
 if(v.error)id('miStatus').textContent=tr(v.error)
}
function miDuration(seconds){
 if(!Number.isFinite(+seconds)||seconds==null)return '—'
 const t=Math.round(+seconds)
 return [Math.floor(t/3600),Math.floor(t%3600/60),t%60].map(n=>String(n).padStart(2,'0')).join(':')
}
function miRate(n){
 return +n>0?(+n/(n>=1e6?1e6:1000)).toLocaleString(prefs.lang,{maximumFractionDigits:2})+(n>=1e6?' Mb/s':' kb/s'):'—'
}
function miTrack(a){
 const [n,d]=String(a.avg_frame_rate).split('/').map(Number)
 const kind=a.disposition?.attached_pic?'cover':a.codec_type
 const [symbol,name]=({
  video:['miVideo',ml('Vídeo','Video','Vídeo')],audio:['miAudio',ml('Áudio','Audio','Audio')],
  subtitle:['miSub',ml('Legenda','Subtitle','Subtítulo')],cover:['miVideo',ml('Capa','Cover','Portada')]
 })[kind]||['inspector',ml('Dados','Data','Datos')]
 const language=a.tags?.language
 let lang=language
 if(language&&language!=='und'){
  try{lang=new Intl.DisplayNames(prefs.lang,{type:'language'}).of(language)}catch{}
 }
 const fields=[
  [ml('Resolução','Resolution','Resolución'),a.width&&a.height&&a.width+' × '+a.height],
  ['FPS',n>0&&d>0&&(n/d).toLocaleString(prefs.lang,{maximumFractionDigits:3})],
  [ml('Amostragem','Sample rate','Muestreo'),+a.sample_rate>0&&(+a.sample_rate/1000).toLocaleString(prefs.lang)+' kHz'],
  [ml('Canais','Channels','Canales'),a.channel_layout||a.channels],
  ['Bitrate',+a.bit_rate>0&&miRate(a.bit_rate)],
  [ml('Perfil','Profile','Perfil'),a.profile],
  [ml('Proporção','Aspect ratio','Proporción'),a.display_aspect_ratio],
  [ml('Pixels','Pixel format','Píxeles'),a.pix_fmt],
  [ml('Amostra','Sample format','Muestra'),a.sample_fmt],
  [ml('Profundidade','Bit depth','Profundidad'),+a.bits_per_raw_sample>0&&a.bits_per_raw_sample+' bit'],
  [ml('Espaço de cor','Color space','Espacio de color'),a.color_space],
  [ml('Transferência','Transfer','Transferencia'),a.color_transfer],
  [ml('Primárias','Primaries','Primarias'),a.color_primaries],
  [ml('Faixa de cor','Color range','Rango de color'),a.color_range],
  [ml('Idioma','Language','Idioma'),language!=='und'&&lang],
  [ml('Título','Title','Título'),a.tags?.title],
  [ml('Exibição','Display','Visualización'),a.disposition?.forced===1&&ml('Forçada','Forced','Forzada')]
 ].filter(([,v])=>v&&v!=='unknown'&&v!=='N/A')
 return '<section class="miTrack"><h4>'+icon(symbol)+name+' <small>#'+labSafe(a.index)+'</small><b>'+labSafe(a.codec_name||'—')+'</b>'+
 (a.disposition?.default?'<small>'+ml('Padrão','Default','Predeterminada')+'</small>':'')+'</h4>'+miFields(fields)+'</section>'
}
function miFields(fields){
 return '<dl>'+fields.map(([k,v])=>'<div><dt>'+k+'</dt><dd>'+labSafe(v)+'</dd></div>').join('')+'</dl>'
}
function miCard(path,i){
 const row=lab.reports.get(path),f=row?.data?.format,streams=row?.data?.streams||[]
 const video=streams.find(a=>a.codec_type==='video'&&!a.disposition?.attached_pic)
 const audio=streams.find(a=>a.codec_type==='audio')
 const ext=path.split(/[\\/]/).pop().split('.').pop().toLowerCase()
 const aliases=(f?.format_name||'').split(',')
 const format=(aliases.includes(ext)||!f?ext:aliases[0]).toUpperCase()
 const isAudio=!video&&(audio||/^(mp3|wav|flac|ogg|m4a|aac|opus|wma)$/.test(ext))
 const summary=video?[video.codec_name,video.width&&video.height&&video.width+' × '+video.height]:[audio?.codec_name,audio?.channel_layout]
 const head='<span class="miMark">'+icon(isAudio?'miAudio':'miVideo')+'</span><span class="miName"><strong title="'+labSafe(path)+'">'+labFile(path)+'</strong><small>'+
 labSafe([format.length<=10?format:null,...summary].filter(Boolean).join(' · '))+'</small></span>'
 const remove='<button class="miRemove" data-remove-file="'+i+'" aria-label="'+tr('Remover')+' '+labFile(path)+'">'+icon('close')+'</button>'
 if(!row?.data)return '<div class="miPending">'+head+(row?.error?'<span class="miError">'+labSafe(tr(row.error))+'</span>':'')+remove+'</div>'
 const metrics=[[ml('Duração','Duration','Duración'),miDuration(f?.duration)],[ml('Tamanho','Size','Tamaño'),f?.size?bytes(+f.size):'—'],['Bitrate',miRate(f?.bit_rate)],[ml('Faixas','Streams','Pistas'),streams.length]]
 return '<div class="miCard"><details data-index="'+i+'" '+(lab.expanded.has(path)?'open':'')+'><summary>'+head+'<span class="miArrow">'+icon('miDown')+'</span>'+miFields(metrics)+'</summary>'+
 streams.map(miTrack).join('')+'<button class="miCopy" data-report="'+i+'">'+icon('miCopy')+ml('Copiar relatório','Copy report','Copiar informe')+'</button></details>'+remove+'</div>'
}
function drawInspector(){
 lab.reports??=new Map()
 lab.expanded??=new Set()
 const work=id('toolWork'),opts=id('toolOptions'),count=lab.files.length
 const good=lab.files.map(path=>lab.reports.get(path)?.data).filter(Boolean)
 const total=key=>good.reduce((sum,r)=>sum+(Number(r.format?.[key])||0),0)
 work.innerHTML='<div class="labLine"><button class="primary" onclick="labSend(false)">'+icon('folder')+tr('Adicionar arquivos')+'</button>'+
 (count?'<button id="miClear">'+tr('Limpar')+'</button>':'')+(good.length>1?'<button id="miExpand"></button>':'')+'</div><div id="labResult" class="miList">'+
 (count?lab.files.map(miCard).join(''):'<div class="labFiles empty">'+icon('inspector')+'<h3>'+tr('Arraste arquivos aqui')+'</h3><p>'+tr('Analisar vídeo e áudio')+'</p></div>')+'</div>'
 opts.innerHTML='<p>'+tr('Consulte formato, duração, resolução e codecs de cada faixa. Os arquivos ficam no seu computador.')+'</p>'+
 '<div class="miStats">'+miFields([[ml('Analisados','Analyzed','Analizados'),good.length+' / '+count],[ml('Tamanho analisado','Analyzed size','Tamaño analizado'),total('size')?bytes(total('size')):'—'],[ml('Duração total','Total duration','Duración total'),total('duration')?miDuration(total('duration')):'—']])+'</div>'+
 '<p role="status" id="miStatus"></p><button id="labGo" class="primary" onclick="labSend(null)">'+(count&&lab.reports.size===count?ml('Analisar novamente','Analyze again','Volver a analizar'):tr('Analisar mídia'))+icon('arrow')+'</button>'
 if(count)id('miClear').onclick=()=>{lab.files=[];lab.reports.clear();lab.expanded.clear();drawInspector()}
 work.querySelectorAll('[data-remove-file]').forEach(b=>b.onclick=()=>{
  const [path]=lab.files.splice(+b.dataset.removeFile,1)
  lab.reports.delete(path);lab.expanded.delete(path);drawInspector()
 })
 const cards=[...work.querySelectorAll('details')]
 const sync=()=>{
  if(!work.contains(cards[0]))return
  lab.expanded=new Set(cards.filter(c=>c.open).map(c=>lab.files[c.dataset.index]))
  if(id('miExpand'))id('miExpand').textContent=cards.every(c=>c.open)?ml('Recolher todos','Collapse all','Contraer todo'):ml('Expandir todos','Expand all','Expandir todo')
 }
 cards.forEach(c=>c.ontoggle=sync)
 if(id('miExpand'))id('miExpand').onclick=()=>{const open=!cards.every(c=>c.open);cards.forEach(c=>c.open=open);sync()}
 sync()
 work.querySelectorAll('[data-report]').forEach(b=>b.onclick=async()=>{
  const card=b.closest('details')
  const lines=[card.querySelector('strong').textContent,card.querySelector('.miName small').textContent]
  for(const e of card.querySelectorAll('h4,dt'))lines.push(e.tagName==='DT'?e.textContent+' · '+e.nextElementSibling.textContent:'\n'+e.innerText)
  const field=document.createElement('textarea')
  field.value=lines.join('\n');field.style.cssText='position:fixed;left:-10000px';document.body.append(field)
  let ok=false
  try{field.select();ok=document.execCommand('copy');if(!ok){await navigator.clipboard.writeText(field.value);ok=true}}catch{}finally{field.remove()}
  if(b.isConnected){b.focus({preventScroll:true});id('miStatus').textContent=ok?ml('Relatório copiado.','Report copied.','Informe copiado.'):ml('Falha ao copiar.','Copy failed.','Error al copiar.')}
 })
 labReady()
}
