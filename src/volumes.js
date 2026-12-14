let byCount=false, estimateKey='', estimateRequest=0, estimateTimer
const estimatedSizes=new Map()
const countEnabled=()=>mode==='pack'&&id('split').checked&&byCount
function volumeCount(){
 if(!countEnabled())return 0
 const raw=value('partCount').trim()
 return /^\d{1,3}$/.test(raw)&&+raw>=2?+raw:null
}
function volumeMode(count){
 byCount=count
 show('sizeOptions',!count)
 show('countOptions',count)
 id('byCount').setAttribute('aria-pressed',String(count))
 id('bySize').setAttribute('aria-pressed',String(!count))
}
function revealVolumes(){
 if(id('split').checked){
  const area=id('settings')
  const controls=id('parts').getBoundingClientRect()
  const bounds=area.getBoundingClientRect()
  if(controls.bottom>bounds.bottom||controls.top<bounds.top)
   area.scrollTop+=controls.top-bounds.top
 }
}
id('byCount').onclick=()=>{volumeMode(true);summary();revealVolumes()}
id('bySize').onclick=()=>{volumeMode(false);summary();revealVolumes()}
for(const b of id('countOptions').querySelectorAll('button')){
 b.onclick=()=>{
  const number=Math.min(999,Math.max(2,(volumeCount()||2)+Number(b.dataset.step)))
  id('partCount').value=number;summary()
 }
}
function formatVolume(size){
 const binary=!byCount&&value('volumeUnit').includes('i')
 const base=binary?1024:1000,units=binary?['B','KiB','MiB','GiB','TiB']:['B','KB','MB','GB','TB']
 let i=0
 while(size>=base&&i<4){i++;size/=base}
 return size.toLocaleString(prefs.lang,{maximumFractionDigits:2})+' '+units[i]
}
function describeVolumes(size,limit,count){
 const parts=count||Math.ceil(size/limit)
 if(count&&size<count)return tr('O pacote pode ser pequeno demais para essa quantidade.')
 const last=size%limit
 const detail=count?formatVolume(size/count)+' '+tr('por parte'):
  parts===1?formatVolume(size):!last?formatVolume(limit)+' '+tr('por parte'):
  (parts-1).toLocaleString(prefs.lang)+' × '+formatVolume(limit)+' + '+formatVolume(last)
 return parts.toLocaleString(prefs.lang)+' '+tr(parts===1?'parte':'partes')+' · '+detail
}
function estimateRow(item){
 const size=estimatedSizes.get(item.path)
 const row=document.createElement('div')
 const name=document.createElement('span'),total=document.createElement('b'),detail=document.createElement('span')
 name.textContent=item.name;name.title=item.path
 total.textContent=size?'≈ '+formatVolume(size):''
 detail.textContent=size===undefined?tr('Calculando…'):size===null?tr('Estimativa indisponível'):describeVolumes(size,volumeLimit(),volumeCount())
 row.append(name,total,detail)
 return row
}
const estimateRows=new Map()
function showEstimates(enabled){
 const selected=enabled?items.filter(x=>x.on):[]
 show('estimates',selected.length>0)
 const options={inputs:selected.map(x=>x.path),fmt:value('fmt'),level:value('level'),private:id('private').checked,encrypted:!id('security').hidden&&id('secure').checked}
 const key=selected.length?JSON.stringify(options):''
 if(key!==estimateKey){
  estimateKey=key;estimateRequest++;clearTimeout(estimateTimer);estimatedSizes.clear()
  if(!window.smoke)estimateTimer=setTimeout(()=>send({action:'volumePreview',request:estimateRequest,...options}),key?140:0)
 }
 estimateRows.clear()
 const list=id('estimateList')
 list.replaceChildren()
 for(const item of selected){
  const row=estimateRow(item)
  estimateRows.set(item.path,{item,row});list.append(row)
 }
}
function estimated(v){
 if(v.volumePreview!==estimateRequest||busy)return
 const ref=estimateRows.get(v.path)
 if(!ref)return
 estimatedSizes.set(v.path,v.size)
 const row=estimateRow(ref.item)
 ref.row.replaceWith(row);ref.row=row
}
function checkVolumes(){
 const count=volumeCount()
 const enabled=mode==='pack'&&id('split').checked
 show('splitMode',mode==='pack')
 if(countEnabled()){
  id('partCount').setAttribute('aria-invalid',String(count===null))
  id('minusPart').disabled=count===2
  id('plusPart').disabled=count===999
  txt('partTip',tr(count===null?'Escolha de 2 a 999 partes.':'Mantenha todas as partes juntas e abra a .001 para extrair.'))
  if(count===null){
   id('go').disabled=true
   txt('status',tr('Escolha de 2 a 999 partes.'))
  }
 }
 showEstimates(enabled&&count!==null&&volumeLimit()!==null)
}
