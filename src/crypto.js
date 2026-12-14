let decrypting=false, cipherChoice='auto'
const cipherNames={dmaes:'AES-256-GCM',dmx:'XChaCha20-Poly1305',age:'age · ChaCha20-Poly1305','7z':'7Z · AES-256',zip:'ZIP · AES-256'}
const cipherDetails={
 dmaes:'O arquivo .dmaes usa AES-256-GCM. Boa opção em PCs com aceleração AES. Detecta alterações e mantém o nome visível. Abra com DeckManager 1.4.4 ou posterior.',
 dmx:'O arquivo .dmx usa XChaCha20-Poly1305. Alternativa para PCs sem aceleração AES. Detecta alterações e mantém o nome visível. Abra com DeckManager 1.4.4 ou posterior.',
 age:'Protege o conteúdo e detecta alterações. Adiciona .age ao nome visível. Ideal para imagens, vídeos e pacotes já compactados.',
 '7z':'Cria um pacote com nomes internos ocultos. O nome externo continua visível. Útil para documentos. Requer um leitor 7Z.',
 zip:'Para compartilhar com quem usa ZIP com AES. Os nomes são visíveis. Exige um leitor compatível e senha sem acentos.'
}
function cryptoMode(decode){
 if(busy)return
 decrypting=decode
 cipherChoice='auto'
 id('secret').value=id('confirmSecret').value=''
 id('encrypt').setAttribute('aria-pressed',String(!decode))
 id('decrypt').setAttribute('aria-pressed',String(decode))
 show('confirmBox',!decode);show('passHint',!decode)
 show('methods',!decode)
 show('decodeHelp',decode)
 if(mode==='crypto')draw()
}
const chosenCipher=item=>cipherChoice==='auto'?item.recommended||'age':cipherChoice
function cryptoLabel(item){
 if(decrypting)return /\.(dmaes|dmx|age|rar|zip|7z)$/i.test(item.name)?item.name.split('.').pop().toUpperCase():tr('Incompatível')
 const k=chosenCipher(item)
 return ['age','dmx','dmaes'].includes(k)?'.'+k:k.toUpperCase()+' · AES'
}
function renderCiphers(){
 if(decrypting)return
 const selected=items.filter(x=>x.on)
 const score=k=>selected.filter(x=>x.recommended===k).length
 const keys=Object.keys(cipherNames).sort((a,b)=>score(b)-score(a))
 const list=id('cipherList')
 const expanded=list.querySelector('[aria-expanded=true]')?.dataset.key
 list.replaceChildren()
 id('automatic').setAttribute('aria-pressed',String(cipherChoice==='auto'))
 for(const k of keys){
  const row=document.createElement('div')
  row.className='cipherRow'
  const chosen=cipherChoice===k
  const count=score(k)
  const title=tr('Sobre o método')+' · '+cipherNames[k]
  row.innerHTML='<button class="method" aria-pressed="'+chosen+'"><span></span><span>'+cipherNames[k]+(count?'<small>'+tr('Recomendado')+' · '+count+'/'+selected.length+'</small>':'')+'</span></button><button type="button" class="help" data-key="'+k+'" title="'+title+'" aria-label="'+title+'" aria-controls="help-'+k+'" aria-expanded="'+(expanded===k)+'">'+icon('info')+'</button><p id="help-'+k+'" '+(expanded===k?'':'hidden')+'>'+tr(cipherDetails[k])+'</p>'
  const [button,help,detail]=row.children
  button.onclick=()=>{cipherChoice=k;draw();id('help-'+k).parentNode.firstChild.focus({preventScroll:true})}
  help.onclick=()=>{detail.hidden=!detail.hidden;help.setAttribute('aria-expanded',String(!detail.hidden))}
  list.append(row)
 }
}
function cryptoStatus(){
 const selected=items.filter(x=>x.on)
 const pass=value('secret')
 let error=''
 if(decrypting&&selected.some(x=>!/\.(dmaes|dmx|age|7z|zip|rar)$/i.test(x.name)))error='Selecione apenas DMAES, DMX, AGE, ZIP, 7Z ou RAR.'
 else if(!pass)error='Digite a senha.'
 else if(!decrypting&&selected.some(x=>chosenCipher(x)==='zip')&&/[^\x20-\x7e]/.test(pass))error='Use uma senha sem acentos no ZIP ou escolha 7Z.'
 else if(!decrypting&&pass!==value('confirmSecret'))error='Digite e confirme a mesma senha.'
 if(selected.length&&error){txt('status',tr(error));id('go').disabled=true}
 id('go').innerHTML=tr(decrypting?'Descriptografar':'Criptografar')+icon('arrow')
}
id('automatic').onclick=()=>{cipherChoice='auto';draw()}
id('encrypt').onclick=()=>cryptoMode(false)
id('decrypt').onclick=()=>cryptoMode(true)
id('secret').oninput=id('confirmSecret').oninput=summary

