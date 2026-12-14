let vaultNonce=0,vaultTimer,hideSecret,vaultRev=null,vaultPending='',vaultRows=[],vaultWaiting=false
function closeVault(){
 const box=id('vaultDialog')
 ++vaultNonce;vaultRev=null;vaultWaiting=false;vaultPending='';vaultRows=[]
 clearTimeout(vaultTimer);clearTimeout(hideSecret)
 if(box.open)box.close()
 box.replaceChildren()
 send({action:'vault',op:'lock'})
}
function vaultCall(op,params={}){
 if(vaultWaiting)return
 vaultWaiting=true
 id('vaultDialog').querySelectorAll('button:not(.closePanel),input').forEach(x=>x.disabled=true)
 id('vaultStatus').textContent=tr('Aguarde…')
 send({action:'vault',op,nonce:++vaultNonce,revision:vaultRev,...params})
}
function vaultPage(body){
 const box=id('vaultDialog')
 box.innerHTML=topPanel('Cofre de senhas','password')+'<div class="extraBody">'+body+'<p role="status" id="vaultStatus"></p></div>'
 box.querySelector('.closePanel').onclick=closeVault
 box.oncancel=e=>{e.preventDefault();closeVault()}
}
function openVault(secret=''){
 if(!toolActive('password'))return openSettings('tools')
 if(id('generated')?.type==='text')id('reveal').click()
 vaultPending=secret
 vaultPage('')
 id('vaultDialog').showModal()
 vaultCall('status')
}
let vaultHint='',canRecover=false
function vaultGate(exists,op=exists?'unlock':'create'){
 const issue=op==='issue',reset=op==='reset',fresh=reset||!exists
 const field=(k,label,type='password',required=true)=>'<label for="'+k+'">'+tr(label)+'</label><input id="'+k+'" type="'+type+'" maxlength="'+(k==='vaultHint'?120:256)+'" '+(required?'required':'')+' spellcheck="false" autocomplete="off">'
 const title={unlock:'Desbloquear',create:'Criar cofre',issue:'Gerar novo código',reset:'Redefinir senha mestra'}[op]
 vaultPage('<form autocomplete="off" id="vaultForm">'+
 (reset?field('recoveryCode','Código de recuperação'):'')+
 (fresh||issue?field('vaultHint','Dica da senha mestra (opcional)','text',false)+'<p>'+tr('A dica fica visível sem desbloquear. Não inclua a senha nem o código.')+'</p>':'')+
 (issue?'<p>'+tr('O novo código substitui o anterior. Confirme a senha mestra atual.')+'</p>':'')+
 (fresh?'<p>'+tr('Use pelo menos 12 caracteres.')+'</p>':'')+
 field('master',reset?'Nova senha mestra':'Senha mestra')+
 (fresh?field('masterAgain','Confirme a senha mestra'):'')+
 '<button class="primary">'+tr(title)+'</button></form>'+
 (op==='unlock'?'<button id="forgot">'+tr('Esqueci a senha mestra')+'</button><div id="reminder" hidden></div>':exists?'<button id="gateBack">'+tr('Voltar')+'</button>':''))
 if(id('vaultHint'))id('vaultHint').value=vaultHint
 if(id('gateBack'))id('gateBack').onclick=()=>issue?vaultList():vaultGate(true)
 if(id('forgot'))id('forgot').onclick=()=>{
  const area=id('reminder');area.hidden=false
  area.textContent=vaultHint?tr('Dica')+' · '+vaultHint:tr('Nenhuma dica cadastrada.')
  if(canRecover){
   const b=document.createElement('button');b.textContent=tr('Usar código de recuperação');b.onclick=()=>vaultGate(true,'reset');area.append(b)
  }else area.append(document.createElement('br'),tr('Sem código, é preciso lembrar a senha mestra. Configure a recuperação após desbloquear.'))
 }
 id(reset?'recoveryCode':'master').focus()
 id('vaultForm').onsubmit=e=>{
  e.preventDefault()
  const master=value('master'),hint=id('vaultHint')?.value.trim()||'',code=id('recoveryCode')?.value.trim()||''
  if(fresh&&[...master.trim()].length<12){txt('vaultStatus',tr('Use pelo menos 12 caracteres.'));return}
  if(fresh&&master!==value('masterAgain')){txt('vaultStatus',tr('As senhas não coincidem.'));return}
  if(hint&&hint.toLowerCase().includes(master.trim().toLowerCase())){txt('vaultStatus',tr('Não inclua a senha na dica.'));return}
  id('master').value=''
  if(fresh)id('masterAgain').value=''
  if(reset)id('recoveryCode').value=''
  vaultCall(op,{master,hint,code})
 }
}
function recoveryPage(code){
 vaultPage('<h3>'+tr('Código de recuperação')+'</h3><p>'+tr('Guarde este código fora do computador. Ele permite redefinir a senha mestra e abrir todas as contas. Esta é a única exibição.')+'</p><code id="recoveryValue"></code><button class="primary" id="savedCode">'+tr('Já guardei o código')+'</button>')
 txt('recoveryValue',code)
 id('savedCode').onclick=()=>vaultContinue(false)
}
function vaultContinue(changed){
 if(vaultPending){vaultEdit(null,vaultPending);vaultPending='';return}
 vaultList()
 if(changed)txt('vaultStatus',tr('Cofre atualizado.'))
}
function vaultList(){
 vaultPage('<div class="labLine"><button class="primary" id="vaultNew">'+icon('plus')+tr('Adicionar senha')+'</button><button onclick="closeVault()">'+icon('crypto')+tr('Bloquear')+'</button></div><p>'+tr('Cofre local criptografado. Bloqueio automático após 2 minutos sem consultar ou salvar.')+'</p>'+
 '<div class="labFiles">'+vaultRows.map(([name,user],i)=>'<div><span><strong>'+labSafe(name)+'</strong><br><small>'+labSafe(user)+'</small></span><button class="access" onclick="vaultCall(\'reveal\',{index:'+i+'})">'+tr('Abrir')+'</button></div>').join('')+'</div>')
 const setup=document.createElement('button')
 setup.textContent=tr('Dica e recuperação');setup.onclick=()=>vaultGate(true,'issue')
 id('vaultNew').parentElement.append(setup)
 id('vaultNew').onclick=()=>vaultEdit(null,'')
 if(!vaultRows.length)txt('vaultStatus',tr('Nenhuma senha guardada.'))
}
function vaultEdit(index,secret){
 clearTimeout(hideSecret)
 const row=vaultRows[index]||['','']
 vaultPage('<form autocomplete="off" id="vaultForm">'+
 '<label for="service">'+tr('Serviço ou site')+'</label><input id="service" required maxlength="120" spellcheck="false">'+
 '<label for="account">'+tr('Usuário ou e-mail (opcional)')+'</label><input id="account" maxlength="250" spellcheck="false">'+
 '<label for="vaultSecret">'+tr('Senha')+'</label><div class="passLine"><input id="vaultSecret" type="password" autocomplete="off" spellcheck="false" maxlength="2048" required><button type="button" id="showSecret">'+tr('Mostrar')+'</button></div>'+
 '<div class="labLine"><button class="primary">'+tr('Guardar senha')+'</button><button type="button" id="vaultBack">'+tr('Voltar')+'</button>'+(index===null?'':'<button type="button" id="vaultDelete">'+tr('Excluir')+'</button>')+'</div></form>')
 id('service').value=row[0];id('account').value=row[1];id('vaultSecret').value=secret
 id('service').focus()
 const mask=()=>{if(id('vaultSecret')){id('vaultSecret').type='password';txt('showSecret',tr('Mostrar'))}}
 id('showSecret').onclick=()=>{
 if(id('vaultSecret').type==='text')return mask()
 id('vaultSecret').type='text';txt('showSecret',tr('Ocultar'));clearTimeout(hideSecret);hideSecret=setTimeout(mask,15000)
 }
 id('vaultBack').onclick=vaultList
 if(index!==null)id('vaultDelete').onclick=()=>{if(confirm(tr('Excluir esta senha do cofre?')))vaultCall('delete',{index})}
 id('vaultForm').onsubmit=e=>{
 e.preventDefault()
 if(!value('service').trim()){txt('vaultStatus',tr('Confira os campos.'));return}
 mask();vaultCall('save',{index,name:value('service'),login:value('account'),secret:value('vaultSecret')})
 }
}
function vaultReceive(v){
 if(v.nonce!==vaultNonce||!id('vaultDialog').open)return
 vaultWaiting=false
 const r=v.vault
 if(r.error){
 if(r.error==='Cofre bloqueado.')return closeVault()
 id('vaultDialog').querySelectorAll('button,input').forEach(x=>x.disabled=false)
 txt('vaultStatus',tr(r.error));return
 }
 clearTimeout(vaultTimer);vaultTimer=setTimeout(closeVault,120000)
 if('exists' in r){vaultHint=r.hint||'';canRecover=!!r.recoverable;return vaultGate(r.exists)}
 if('secret' in r)return vaultEdit(r.index,r.secret)
 const changed=!!vaultRev
 vaultRows=r.rows;vaultRev=r.revision
 if(r.recovery){vaultHint=id('vaultHint')?.value.trim()||'';canRecover=true;return recoveryPage(r.recovery)}
 vaultContinue(changed)
}
document.addEventListener('visibilitychange',()=>{if(document.hidden&&id('vaultDialog').open)closeVault()})

