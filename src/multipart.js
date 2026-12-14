let scanRequest=0, scanning=false, scanFailure='', scanInputs=[]
const partRE=/\.(?:\d{3,6}|z\d{2,6}|r\d{2,6})$/i
function clearInspection(){
 scanRequest++;scanning=false;scanFailure='';scanInputs=[]
 show('inspection',false)
}
function inspectSelection(added=[]){
 if(mode!=='extract'||busy)return
 const incoming=added.filter(x=>!x.dir&&(archiveRE.test(x.name)||partRE.test(x.name)))
 if(added.length&&!incoming.length)return alert(tr('Nenhum item novo compatível encontrado.'))
 scanInputs=[...new Set([...scanInputs,...items.map(x=>x.path),...incoming.map(x=>x.path)])]
 if(!scanInputs.length)return
 scanning=true;scanFailure=''
 summary()
 send({action:'inspectParts',request:++scanRequest,inputs:scanInputs,password:added.length?'':value('oldpass')})
}
function acceptInspection(v){
 if(mode!=='extract'||(!v.extractionBlocked&&v.inspected!==scanRequest))return
 if(v.extractionBlocked){
  busy=false;document.body.classList.remove('busy')
  id('passPanel').disabled=id('settings').disabled=false
 }
 scanning=false
 scanFailure=v.scanError||''
 if(!scanFailure){
  const previous=new Map(items.map(item=>[item.path.toLowerCase(),item]))
  const resolved=v.packages.map(row=>({...row,retry:!!(row.locked&&(v.extractionBlocked||value('oldpass'))),on:previous.get(row.path.toLowerCase())?.on??true}))
  items=v.extractionBlocked?[...resolved,...items.filter(x=>!x.on)]:resolved
  scanInputs=items.map(x=>x.path)
 }
 id('search').value='';draw()
 id('partWarnings').scrollTop=0
 if(v.extractionBlocked)id('inspection').scrollIntoView({block:'nearest'})
}
function inspectionStatus(){
 if(mode!=='extract')return
 const active=items.filter(x=>x.on)
 const problem=x=>!!(x.missing?.length||x.possible||x.invalid||x.locked)
 const groups=active.filter(x=>x.multipart||problem(x)).sort((a,b)=>Number(problem(b))-Number(problem(a)))
 show('inspection',!!(scanning||scanFailure||groups.length))
 id('rescan').disabled=scanning
 const list=id('partWarnings')
 list.replaceChildren()
 let blocked=!!scanFailure
 function line(title,body,path,issue=true){
  const row=document.createElement('div'),heading=document.createElement('strong'),text=document.createElement('span')
  if(issue)text.className='issue'
  heading.textContent=title;heading.title=path||title;text.textContent=body
  row.append(heading,text);list.append(row)
 }
 if(scanFailure)line(tr('Não foi possível verificar os arquivos.'),scanFailure)
 for(const x of groups){
  if(x.missing?.length){
   blocked=true
   line(x.name,tr('Partes ausentes')+' · '+x.missing.join(', ')+(x.omitted?' (+'+x.omitted+')':''),x.path)
  }else if(x.possible){
   blocked=true
   line(x.name,tr('Fim inesperado. Verifique se falta a parte indicada ou se o pacote foi danificado.')+' '+x.possible,x.path)
  }else if(x.locked){
   if(!value('oldpass')||x.retry)blocked=true
   line(x.name,tr('Confira a senha de origem e verifique novamente.'),x.path)
  }else if(x.invalid){
   blocked=true
   line(x.name,tr('Arquivo vazio, danificado ou ilegível.'),x.path)
  }else line(x.name,x.parts+' '+tr(x.parts===1?'parte':'partes')+' · '+bytes(x.size),x.path,false)
 }
 const title=scanning?'Conferindo partes…':blocked?'Verifique os arquivos':list.children.length&&groups.some(x=>x.locked)?'Pacote protegido':'Volumes encontrados'
 txt('inspectionTitle',tr(title))
 id('inspection').classList.toggle('partError',blocked&&!scanning)
 if(scanning||blocked){
  id('go').disabled=true
  txt('status',tr(scanning?'Conferindo partes…':'Resolva os avisos ou desmarque o pacote.'))
 }
}
id('rescan').onclick=()=>inspectSelection()
id('oldpass').addEventListener('input',()=>{if(mode==='extract'&&!busy){items.forEach(x=>x.retry=false);summary()}})
id('oldpass').addEventListener('keydown',e=>{if(e.key==='Enter'&&mode==='extract')inspectSelection()})

