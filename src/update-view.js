// Shared by the running application and the signed Windows installer.
function updateView(host, lang, version, action, standalone=false){
 const t=(pt,en,es)=>lang==='en'?en:lang==='es'?es:pt
 const words=[
 t('Baixar','Download','Descargar'),t('Verificar','Verify','Verificar'),
 t('Instalar','Install','Instalar'),t('Reiniciar','Restart','Reiniciar')]
 const title=t('Atualizando o DeckManager','Updating DeckManager','Actualizando DeckManager')
 const note=t('O aplicativo vai reabrir automaticamente.','The app will reopen automatically.','La aplicación se abrirá de nuevo automáticamente.')
 const cancel=t('Cancelar download','Cancel download','Cancelar descarga')
 const close=t('Fechar','Close','Cerrar')
 host.innerHTML=`<style>
 #dmUpdate{box-sizing:border-box;margin:auto;padding:0;width:min(560px,95vw);max-height:96vh;overflow:auto;border:1px solid #34343b;border-radius:19px;background:#17171d;color:#fafafd;box-shadow:0 24px 80px #0005;font:14px "Segoe UI",sans-serif;text-align:left}
 #dmUpdate::backdrop{background:#050508b8;backdrop-filter:blur(7px)}
 #dmUpdate *{box-sizing:border-box}
 #dmUpdate .duTop,#dmUpdate .duRow,#dmUpdate .duFoot,#dmUpdate .duSteps{display:flex;align-items:center;justify-content:space-between;gap:12px}
 #dmUpdate .duTop{background:#101014;border-bottom:1px solid #ffffff14;padding:18px 26px;cursor:default;user-select:none}
 #dmUpdate .duBrand{display:flex;align-items:center;gap:10px;font-size:18px;letter-spacing:-.65px;font-weight:700}
 #dmUpdate .duVersion{font-weight:600;font-size:13px;font-variant-numeric:tabular-nums;color:#c1c1cc}
 #dmUpdate .duBody{padding:27px 26px 23px}
 #dmUpdate .duTitle{font-size:clamp(21px,4.6vw,27px);line-height:1.15;font-weight:700;letter-spacing:-.85px}
 #dmUpdate .duNote{font-size:14px;line-height:1.5;color:#bbbcc8;margin:9px 0 25px;overflow-wrap:anywhere}
 #dmUpdate .duTrack{position:relative;background:#35353d;border-radius:10px;height:7px;overflow:hidden;margin:12px 0 18px}
 #dmUpdate .duFill{display:block;height:100%;background:linear-gradient(90deg,#dc1733,#ff4a62);border-radius:8px;transition:width .22s}
 #dmUpdate .duSpin{animation:duMove 1.45s ease-in-out infinite;width:39%}
 @keyframes duMove{0%{transform:translateX(-104%)}100%{transform:translateX(265%)}}
 #dmUpdate .duSteps{color:#9898a5;gap:6px;flex-wrap:wrap;font-size:12px}
 #dmUpdate .duSteps span{display:inline-flex;align-items:center;gap:6px}
 #dmUpdate .duSteps i{display:grid;place-items:center;width:19px;height:19px;border-radius:50%;font:600 11px "Segoe UI";background:#30303a}
 #dmUpdate .duSteps .duActive{color:white;font-weight:600}
 #dmUpdate .duActive i{background:#e82141}
 #dmUpdate .duDone i{color:#66e2ac;background:#14362f}
 #dmUpdate .duFoot{border-top:1px solid #ffffff14;margin-top:22px;padding-top:16px;min-height:50px}
 #dmUpdate .duAmount{font-size:13px;font-variant-numeric:tabular-nums;color:#b9bac6}
 #dmUpdate .duPct{font-variant-numeric:tabular-nums}
 #dmUpdate button{font:600 13px "Segoe UI";min-height:36px;height:auto;padding:8px 14px;border:0;border-radius:9px;cursor:pointer;background:#2c2c34;color:#fff}
 #dmUpdate button:hover{background:#3a3a43}
 #dmUpdate button[hidden]{display:none}
 @media(prefers-reduced-motion:reduce){#dmUpdate .duSpin{animation:none}}
 </style><div class="duTop"><div class="duBrand"><svg width="33" height="27" viewBox="0 0 102 80" aria-hidden="true"><path fill="#ff223d" d="M22 0H73C95 0 106 18 98 41S73 79 48 79H0L10 57H64L75 26L56 39L25 25H11Z"/><path fill="#cd0f2b" d="M10 57L25 25L25 57M64 57L75 26L95 42Z"/></svg>DeckManager</div><span class="duVersion"></span></div>
 <div class="duBody"><div class="duTitle" role="heading" aria-level="1"></div><div class="duNote"></div>
 <div class="duRow"><strong class="duStatus" role="status"></strong><strong class="duPct"></strong></div>
 <div class="duTrack" role="progressbar" aria-label="DeckManager"><i class="duFill"></i></div>
 <div class="duSteps"></div><div class="duFoot"><span class="duAmount"></span><button type="button"></button></div></div>`
 const q=s=>host.querySelector('.du'+s),btn=host.querySelector('button')
 q('Version').textContent='v'+version
 q('Title').textContent=title;q('Note').textContent=note
 if(standalone)q('Top').onmousedown=e=>{if(!e.button)action('drag')}
 let stage='start'
 btn.onclick=()=>{if(stage==='download'||stage==='start'){btn.disabled=true;btn.textContent=t('Cancelando…','Canceling…','Cancelando…');action('cancel')}else action('close')}
 return v=>{
 stage=v.phase
 const index={start:0,download:0,verify:1,prepare:2,install:2,commit:2,restart:3,launchFailed:3}[stage]??0
 const failed=['error','launchFailed','canceled','editors'].includes(stage)
 const label={
 start:t('Consultando a versão…','Checking the release…','Consultando la versión…'),
 download:t('Baixando núcleo do DeckManager','Downloading DeckManager core','Descargando el núcleo de DeckManager'),
 verify:t('Verificando o pacote…','Verifying package…','Verificando el paquete…'),
 prepare:t('Preparando arquivos…','Preparing files…','Preparando archivos…'),
 install:t('Atualizando arquivos locais','Updating local files','Actualizando archivos locales'),
 commit:t('Aplicando alterações…','Applying changes…','Aplicando cambios…'),
 restart:t('Reabrindo o DeckManager…','Reopening DeckManager…','Abriendo DeckManager…'),
 canceled:t('Download cancelado','Download canceled','Descarga cancelada'),
 error:t('Não foi possível atualizar','Unable to update','No se pudo actualizar'),
 editors:t('Feche os editores do ArtCraft','Close ArtCraft editors','Cierra los editores de ArtCraft'),
 launchFailed:t('Abra o DeckManager pelo menu Iniciar.','Open DeckManager from Start.','Abre DeckManager desde Inicio.')
 }[stage]
 if(failed||stage==='restart'){
 q('Title').textContent=['restart','launchFailed'].includes(stage)?t('Atualização concluída','Update complete','Actualización completada'):label
 q('Note').textContent=v.error||(stage==='editors'?t('Salve os projetos e tente novamente.','Save your projects and try again.','Guarda los proyectos y vuelve a intentarlo.'):stage==='canceled'?t('Sua versão foi mantida.','Your version is unchanged.','Se conserva tu versión.'):stage==='error'?t('Confira a conexão e procure atualizações novamente.','Check your connection and check for updates again.','Comprueba tu conexión y busca actualizaciones de nuevo.'):label)
 }
 q('Status').textContent=failed||stage==='restart'?'':label
 q('Steps').innerHTML=words.map((w,i)=>'<span class="'+(i<index||stage==='restart'?'duDone':i===index?'duActive':'')+'"><i>'+(i<index||stage==='restart'?'✓':i+1)+'</i>'+w+'</span>').join('')
 const pct=stage==='restart'?100:stage==='commit'?99:v.total?Math.min(stage==='install'?98:100,Math.floor(100*v.done/v.total)):null
 q('Pct').textContent=pct===null?'':pct+'%'
 q('Track').style.display=q('Steps').style.display=failed?'none':''
 q('Fill').classList.toggle('duSpin',pct===null)
 q('Fill').style.width=pct===null?'':pct+'%'
 if(pct===null)q('Track').removeAttribute('aria-valuenow');else q('Track').setAttribute('aria-valuenow',pct)
 const mb=n=>(n/1e6).toLocaleString(lang||'pt-BR',{maximumFractionDigits:1})+' MB'
 q('Amount').textContent=stage==='download'||stage==='install'?mb(v.done)+(v.total?' / '+mb(v.total):''):stage==='verify'?'SHA-256':''
 btn.hidden=!failed&&index!==0
 if(failed){btn.disabled=false;btn.textContent=close}else if(!btn.disabled)btn.textContent=cancel
 }
}

