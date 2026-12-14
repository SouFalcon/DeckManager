let activePhoto=null, zoomFactor=1, panX=0, panY=0, splitAt=50, gesture=null, firstResult=true
const shownPhotos=new Set()
const localMode=()=>['pack','extract','convert','upscale','crypto','premiere'].includes(mode)
function originFolder(){
 if(!localMode())return ''
 return activePhoto?.parent||items.find(x=>x.on)?.parent||items[0]?.parent||''
}
function destinationUI(){
 const auto=!dest&&localMode()
 const parents=new Set(items.filter(x=>x.on).map(x=>x.parent))
 const label=parents.size>1?'Pastas de origem':'Pasta de origem'
 txt('dest',dest||(auto?tr(label):tr('Escolher pasta')))
 id('dest').title=dest||(auto?(parents.size===1?[...parents][0]:tr('Salvar ao lado de cada original.')):tr('Escolher pasta'))
 id('openDest').disabled=auto&&!originFolder()
 id('openDest').title=dest||originFolder()||tr('Abrir destino')
 show('sourceReset',localMode()&&!!dest)
}
function releasePhotos(ids){
 if(ids.length&&window.ipc&&!window.smoke)send({action:'forgetImages',ids})
 for(const k of ids)shownPhotos.delete(k)
}
function clearPhotos(){
 show('upMeter',false)
 if(activePhoto)txt('info','Entrada em PNG, JPG ou WebP. Imagens maiores exigem mais memória da GPU.')
 releasePhotos([...shownPhotos])
 activePhoto=null
 id('viewer').classList.remove('wide')
 for(const k of ['photoBefore','photoAfter']){id(k).onload=id(k).onerror=null;id(k).removeAttribute('src')}
 show('viewer',false)
 document.querySelector('.hero').hidden=false
}
function photoUrl(n){
 shownPhotos.add(n)
 return 'http://dmimage.localhost/'+n
}
function photoCard(item){
 const card=document.createElement('div')
 card.className='card photoCard'+(item.on?' chosen':'')
 card.classList.toggle('viewing',activePhoto===item)
 card.innerHTML='<button class="photoView"><div class="cover"><img loading="lazy" decoding="async" alt=""><span class="compared"></span></div><div class="meta"><div></div><small></small></div></button><button class="tick"></button>'
 const view=card.querySelector('.photoView'),tick=card.querySelector('.tick')
 item.card=card
 view.title=item.path
 view.onclick=()=>selectPhoto(item)
 card.querySelector('img').src=photoUrl(item.image)
 card.querySelector('.meta div').textContent=item.name
 card.querySelector('small').textContent=bytes(item.size)
 tick.title=tr(item.on?'Desmarcar':'Selecionar')
 tick.setAttribute('aria-pressed',String(item.on))
 tick.innerHTML=item.on?icon('check'):''
 tick.onclick=()=>{item.on=!item.on;draw()}
 markResult(item)
 return card
}
function markResult(item){
 const label=item.card?.querySelector('.compared')
 if(label){label.hidden=!item.after;label.textContent=item.after?tr('Comparar'):''}
}
function selectPhoto(item,force=false){
 if(!item||(!force&&activePhoto===item))return
 activePhoto?.card?.classList.remove('viewing')
 activePhoto=item
 item.card?.classList.add('viewing')
 document.querySelector('.hero').hidden=true
 show('viewer',true)
 const pair=!!item.after
 txt('info',tr(pair?'Arraste o divisor para comparar. Use a roda do mouse para ampliar e arraste a imagem para mover.':'Clique na miniatura para visualizar. Marque as imagens que deseja ampliar.'))
 txt('photoName',item.name);id('photoName').title=item.after?.output||item.path
 show('photoMessage',false)
 show('afterTag',pair);show('photoClip',pair);show('divider',pair)
 id('photoStage').classList.toggle('paired',pair)
 id('photoBefore').hidden=true;id('photoAfter').hidden=true
 for(const [key,n,tag,label] of [['photoBefore',item.image,'beforeTag',pair?'Antes':'Original'],['photoAfter',item.after?.image,'afterTag','Depois']]){
  const img=id(key)
  img.onload=img.onerror=null
  img.removeAttribute('src')
  if(!n)continue
  txt(tag,tr(label))
  img.onload=()=>{
   if(item!==activePhoto)return
   const caption=document.createElement('span')
   caption.textContent=label
   id(tag).replaceChildren(caption,document.createTextNode('  ·  '+img.naturalWidth+' × '+img.naturalHeight))
   img.hidden=false
   positionPhoto()
  }
  img.onerror=()=>{txt('photoMessage',tr('Não foi possível carregar a imagem.'));show('photoMessage',true)}
  img.src=photoUrl(n)
 }
 resetPhoto();destinationUI()
}
let progressHide
function imageProgress(percent,index,name,count){
 clearTimeout(progressHide)
 if(percent===100)progressHide=setTimeout(()=>show('upMeter',false),1800)
 show('upMeter',true)
 txt('upFile',(count>1?(index+1)+' / '+count+' · ':'')+name)
 txt('upPct',percent+'%')
 id('upBar').value=percent
}
function beginPhotos(){
 firstResult=true
 for(const item of items.filter(x=>x.on)){
  if(item.after){releasePhotos([item.after.image]);item.after=null;markResult(item)}
 }
 selectPhoto(items.find(x=>x.on),true)
}
function photoResult(result){
 const item=items.find(x=>x.path===result.input)
 if(!item)return
 item.after=result;shownPhotos.add(result.image);markResult(item)
 if(firstResult||activePhoto===item)selectPhoto(item,true)
 firstResult=false
}
function positionPhoto(){
 if(!activePhoto)return
 const area=id('photoStage'),img=id('photoBefore')
 if(!img.naturalWidth||!area.clientWidth)return
 const scale=Math.min(area.clientWidth/img.naturalWidth,area.clientHeight/img.naturalHeight)*zoomFactor
 const w=img.naturalWidth*scale,h=img.naturalHeight*scale
 const limit=(v,d)=>Math.sign(v)*Math.min(Math.abs(v),Math.max(0,d/2))
 panX=limit(panX,w-area.clientWidth);panY=limit(panY,h-area.clientHeight)
 const left=(area.clientWidth-w)/2+panX
 Object.assign(id('photoPlane').style,{width:w+'px',height:h+'px',left:left+'px',top:((area.clientHeight-h)/2+panY)+'px'})
 const cut=area.clientWidth*splitAt/100
 img.style.setProperty('--crop',Math.max(0,w-cut+left)+'px')
 id('photoClip').style.clipPath='inset(0 0 0 '+Math.max(0,cut-left)+'px)'
 id('divider').style.left=splitAt+'%'
 id('divider').setAttribute('aria-valuenow',Math.round(splitAt))
 area.classList.toggle('magnified',zoomFactor>1)
 txt('zoomValue',Math.round(zoomFactor*100)+'%')
 id('zoomOut').disabled=zoomFactor<=1;id('zoomIn').disabled=zoomFactor>=16
}
function resetPhoto(){zoomFactor=1;panX=panY=0;splitAt=50;positionPhoto()}
function zoomPhoto(factor,x=0,y=0){
 const next=Math.min(16,Math.max(1,zoomFactor*factor))
 panX=x+(panX-x)*next/zoomFactor;panY=y+(panY-y)*next/zoomFactor
 zoomFactor=next;positionPhoto()
}
function expandPhoto(){
 const wide=id('viewer').classList.toggle('wide')
 id('expandPhoto').innerHTML=icon(wide?'close':'upscale')
 id('expandPhoto').title=tr(wide?'Fechar':'Tela cheia')
 positionPhoto()
}
const stagePhoto=id('photoStage')
new ResizeObserver(positionPhoto).observe(stagePhoto)
function moveSplit(x){splitAt=Math.max(0,Math.min(100,x));positionPhoto()}
stagePhoto.onpointerdown=e=>{
 if(e.button!==0)return
 const slide=activePhoto?.after&&(zoomFactor===1||e.target.closest('#divider'))
 gesture={slide,x:e.clientX,y:e.clientY,dx:panX,dy:panY}
 stagePhoto.setPointerCapture(e.pointerId)
 stagePhoto.onpointermove(e)
}
stagePhoto.onpointermove=e=>{
 if(!gesture)return
 if(gesture.slide){const rect=stagePhoto.getBoundingClientRect();moveSplit((e.clientX-rect.left)*100/rect.width)}
 else{panX=gesture.dx+e.clientX-gesture.x;panY=gesture.dy+e.clientY-gesture.y;positionPhoto()}
}
stagePhoto.onlostpointercapture=()=>gesture=null
stagePhoto.addEventListener('wheel',e=>{
 e.preventDefault()
 const r=stagePhoto.getBoundingClientRect()
 zoomPhoto(e.deltaY<0?1.2:1/1.2,e.clientX-r.left-r.width/2,e.clientY-r.top-r.height/2)
},{passive:false})
stagePhoto.ondblclick=()=>zoomFactor>1?resetPhoto():zoomPhoto(2)
id('divider').onkeydown=e=>{
 const x={ArrowLeft:splitAt-2,ArrowRight:splitAt+2,Home:0,End:100}[e.key]
 if(x!==undefined){e.preventDefault();moveSplit(x)}
}
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&id('viewer').classList.contains('wide'))expandPhoto()})

