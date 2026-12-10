// Own startup end-to-end so failed module downloads cannot silently blank the editor.
const messages={
 en:{loading:'Loading erlu…',compiling:'Preparing the editor…',starting:'Starting the editor…',failed:'The editor could not start.',retry:'Retry',language:'Language',update:'Update available',check:'Check for updates',current:'You have the latest version.',confirm:'Save your model before updating. Reload now?',slow:'The download is taking longer. Keep this tab open.',webgl:'WebGL is unavailable. Check graphics acceleration in your browser.'},
 ru:{loading:'Загрузка erlu…',compiling:'Подготовка редактора…',starting:'Запуск редактора…',failed:'Не удалось запустить редактор.',retry:'Повторить',language:'Язык',update:'Доступно обновление',check:'Проверить обновления',current:'Установлена актуальная версия.',confirm:'Сохраните модель перед обновлением. Перезагрузить сейчас?',slow:'Загрузка занимает больше времени. Оставьте вкладку открытой.',webgl:'WebGL недоступен. Проверьте аппаратное ускорение в браузере.'},
 fr:{loading:'Chargement de erlu…',compiling:'Préparation de l’éditeur…',starting:'Démarrage de l’éditeur…',failed:'Impossible de démarrer l’éditeur.',retry:'Réessayer',language:'Langue',update:'Mise à jour disponible',check:'Vérifier les mises à jour',current:'La version est à jour.',confirm:'Enregistrez votre modèle avant la mise à jour. Recharger maintenant ?',slow:'Le téléchargement prend du temps. Gardez cet onglet ouvert.',webgl:'WebGL est indisponible. Vérifiez l’accélération graphique du navigateur.'},
 es:{loading:'Cargando erlu…',compiling:'Preparando el editor…',starting:'Iniciando el editor…',failed:'No se pudo iniciar el editor.',retry:'Reintentar',language:'Idioma',update:'Actualización disponible',check:'Buscar actualizaciones',current:'La versión está actualizada.',confirm:'Guarda el modelo antes de actualizar. ¿Recargar ahora?',slow:'La descarga está tardando. Mantén esta pestaña abierta.',webgl:'WebGL no está disponible. Revisa la aceleración gráfica del navegador.'},
 ar:{loading:'جار تحميل erlu…',compiling:'جار إعداد المحرر…',starting:'جار تشغيل المحرر…',failed:'تعذر تشغيل المحرر.',retry:'إعادة المحاولة',language:'اللغة',update:'يتوفر تحديث',check:'التحقق من التحديثات',current:'الإصدار الحالي هو الأحدث.',confirm:'احفظ النموذج قبل التحديث. هل تريد إعادة التحميل الآن؟',slow:'يستغرق التنزيل وقتًا أطول. أبقِ علامة التبويب مفتوحة.',webgl:'WebGL غير متاح. تحقق من تسريع الرسومات في المتصفح.'},
 zh:{loading:'正在加载 erlu…',compiling:'正在准备编辑器…',starting:'正在启动编辑器…',failed:'编辑器无法启动。',retry:'重试',language:'语言',update:'有可用更新',check:'检查更新',current:'当前已是最新版本。',confirm:'更新前请保存模型。现在重新加载吗？',slow:'下载时间较长，请保持此标签页打开。',webgl:'WebGL 不可用，请检查浏览器的图形加速设置。'},
 vi:{"loading":"Đang tải erlu…","compiling":"Đang chuẩn bị trình chỉnh sửa…","starting":"Đang khởi động trình chỉnh sửa…","failed":"Không thể khởi động trình chỉnh sửa.","retry":"Thử lại","language":"Ngôn ngữ","update":"Có bản cập nhật","check":"Kiểm tra bản cập nhật","current":"Bạn đang dùng phiên bản mới nhất.","confirm":"Lưu mô hình trước khi cập nhật. Tải lại ngay?","slow":"Tải xuống đang mất nhiều thời gian hơn. Hãy giữ thẻ này mở.","webgl":"WebGL không khả dụng. Hãy kiểm tra chế độ tăng tốc đồ họa của trình duyệt."},
 de:{"loading":"erlu wird geladen…","compiling":"Editor wird vorbereitet…","starting":"Editor wird gestartet…","failed":"Der Editor konnte nicht gestartet werden.","retry":"Erneut versuchen","language":"Sprache","update":"Update verfügbar","check":"Nach Updates suchen","current":"Sie verwenden die neueste Version.","confirm":"Speichern Sie Ihr Modell vor dem Update. Jetzt neu laden?","slow":"Der Download dauert länger. Lassen Sie diesen Tab geöffnet.","webgl":"WebGL ist nicht verfügbar. Prüfen Sie die Grafikbeschleunigung im Browser."},
 ko:{"loading":"erlu 불러오는 중…","compiling":"편집기 준비 중…","starting":"편집기 시작 중…","failed":"편집기를 시작할 수 없습니다.","retry":"다시 시도","language":"언어","update":"업데이트 사용 가능","check":"업데이트 확인","current":"최신 버전을 사용 중입니다.","confirm":"업데이트하기 전에 모델을 저장하세요. 지금 새로 고칠까요?","slow":"다운로드가 오래 걸리고 있습니다. 이 탭을 열어 두세요.","webgl":"WebGL을 사용할 수 없습니다. 브라우저의 그래픽 가속 설정을 확인하세요."},
 ja:{"loading":"erlu を読み込んでいます…","compiling":"エディターを準備しています…","starting":"エディターを起動しています…","failed":"エディターを起動できませんでした。","retry":"再試行","language":"言語","update":"更新があります","check":"更新を確認","current":"最新バージョンを使用しています。","confirm":"更新する前にモデルを保存してください。今すぐ再読み込みしますか？","slow":"ダウンロードに時間がかかっています。このタブを開いたままにしてください。","webgl":"WebGL を利用できません。ブラウザーのグラフィック アクセラレーションを確認してください。"},
 tr:{"loading":"erlu yükleniyor…","compiling":"Düzenleyici hazırlanıyor…","starting":"Düzenleyici başlatılıyor…","failed":"Düzenleyici başlatılamadı.","retry":"Yeniden dene","language":"Dil","update":"Güncelleme mevcut","check":"Güncellemeleri denetle","current":"En son sürümü kullanıyorsunuz.","confirm":"Güncellemeden önce modelinizi kaydedin. Şimdi yeniden yüklensin mi?","slow":"İndirme beklenenden uzun sürüyor. Bu sekmeyi açık tutun.","webgl":"WebGL kullanılamıyor. Tarayıcınızın grafik hızlandırma ayarını kontrol edin."},
 sr:{"loading":"Учитавање erlu-а…","compiling":"Припрема уређивача…","starting":"Покретање уређивача…","failed":"Уређивач није могао да се покрене.","retry":"Покушај поново","language":"Језик","update":"Доступно је ажурирање","check":"Провери ажурирања","current":"Користите најновију верзију.","confirm":"Сачувајте модел пре ажурирања. Поново учитати страницу сада?","slow":"Преузимање траје дуже. Оставите ову картицу отвореном.","webgl":"WebGL није доступан. Проверите графичко убрзање у прегледачу."},
 hr:{"loading":"Učitavanje erlu-a…","compiling":"Priprema uređivača…","starting":"Pokretanje uređivača…","failed":"Uređivač se nije mogao pokrenuti.","retry":"Pokušaj ponovno","language":"Jezik","update":"Dostupno je ažuriranje","check":"Provjeri ažuriranja","current":"Koristite najnoviju verziju.","confirm":"Spremite model prije ažuriranja. Ponovno učitati stranicu sada?","slow":"Preuzimanje traje dulje. Ostavite ovu karticu otvorenom.","webgl":"WebGL nije dostupan. Provjerite grafičko ubrzanje u pregledniku."},
 it:{"loading":"Caricamento di erlu…","compiling":"Preparazione dell’editor…","starting":"Avvio dell’editor…","failed":"Impossibile avviare l’editor.","retry":"Riprova","language":"Lingua","update":"Aggiornamento disponibile","check":"Verifica aggiornamenti","current":"Stai usando la versione più recente.","confirm":"Salva il modello prima di aggiornare. Ricaricare ora?","slow":"Il download richiede più tempo. Lascia aperta questa scheda.","webgl":"WebGL non è disponibile. Controlla l’accelerazione grafica del browser."},
 pt:{"loading":"Carregando erlu…","compiling":"Preparando o editor…","starting":"Iniciando o editor…","failed":"Não foi possível iniciar o editor.","retry":"Tentar novamente","language":"Idioma","update":"Atualização disponível","check":"Verificar atualizações","current":"Você está usando a versão mais recente.","confirm":"Salve o modelo antes de atualizar. Recarregar agora?","slow":"O download está demorando mais. Mantenha esta aba aberta.","webgl":"WebGL não está disponível. Verifique a aceleração gráfica do navegador."},
};
const languages={en:'English',ru:'Русский',fr:'Français',es:'Español',ar:'العربية',zh:'中文',vi:'Tiếng Việt',de:'Deutsch',ko:'한국어',ja:'日本語',tr:'Türkçe',sr:'Српски',hr:'Hrvatski',it:'Italiano',pt:'Português'};
const titles={"en":"erlu IDEF0 editor","ru":"Редактор erlu IDEF0","fr":"Éditeur erlu IDEF0","es":"Editor erlu IDEF0","ar":"محرر erlu IDEF0","zh":"erlu IDEF0 编辑器","vi":"Trình chỉnh sửa erlu IDEF0","de":"erlu IDEF0-Editor","ko":"erlu IDEF0 편집기","ja":"erlu IDEF0 エディター","tr":"erlu IDEF0 düzenleyicisi","sr":"erlu IDEF0 уређивач","hr":"Uređivač erlu IDEF0","it":"Editor erlu IDEF0","pt":"Editor erlu IDEF0"};
function supportedLanguage(value){
 const code=typeof value==='string'?value.toLowerCase().split(/[-_]/)[0]:'';
 return Object.hasOwn(languages,code)?code:null;
}
const requested=new URL(location.href).searchParams.get('lang');
let saved;try{saved=localStorage.getItem('erlu.editor.language');}catch{}
let language=supportedLanguage(requested)??supportedLanguage(saved)??(navigator.languages??[navigator.language]).map(supportedLanguage).find(Boolean)??'en';
const panel=document.getElementById('loading'),caption=document.getElementById('loading-message'),detail=document.getElementById('loading-detail'),progress=document.getElementById('loading-progress'),retry=document.getElementById('retry');
let ready=false,registration,assets;
window.erluReady=false;
const text=key=>messages[language][key];
const controls=document.createElement('aside');controls.id='web-controls';
controls.style.cssText='position:fixed;bottom:4px;right:8px;z-index:8;background:#fff;color:#172b49;border:1px solid #cdd7e6;border-radius:5px;padding:3px 6px;font:14px sans-serif;display:flex;align-items:center;gap:6px;max-width:calc(100% - 30px)';
const picker=document.createElement('select');picker.id='editor-language';picker.style.font='inherit';
for(const [code,name] of Object.entries(languages)){const option=document.createElement('option');option.value=code;option.textContent=name;option.lang=code;picker.append(option);}
picker.value=language;
picker.disabled=true;
const update=document.createElement('button');update.id='editor-update';update.style.font='inherit';
const build=document.createElement('span');build.id='editor-version';build.style.fontSize='11px';
controls.append(picker,update,build);document.body.append(controls);
function labels(){document.documentElement.lang=language;document.title=titles[language];picker.setAttribute('aria-label',text('language'));update.textContent=registration?.waiting?text('update'):text('check');retry.textContent=text('retry');panel.dir=language==='ar'?'rtl':'ltr';}
labels();caption.textContent=text('loading');
retry.onclick=()=>location.reload();
picker.onchange=async()=>{
 const choice=picker.value;
 picker.value=language;
 picker.disabled=true;
 try {
  const result=await window.erluRuntime.call('language_set',{language:choice});
  if(!result.ok)build.textContent=result.error.message;
 } finally {picker.disabled=false;}
};
function showError(error){
 window.erluStartupError=String(error);panel.hidden=false;
 caption.textContent=text('failed');detail.textContent=/webgl/i.test(String(error))?text('webgl'):String(error);
 progress.hidden=true;retry.hidden=false;
}
addEventListener('error',event=>{if(!ready)showError(event.error??event.message);});
addEventListener('unhandledrejection',event=>{if(!ready)showError(event.reason);});
async function reloadUpdated(){
 const state=ready?await window.erluRuntime.call('document_state',{}):null;
 if(state?.response?.dirty&&!confirm(text('confirm')))return;
 if(registration?.waiting){
  navigator.serviceWorker.addEventListener('controllerchange',()=>location.reload(),{once:true});
  registration.waiting.postMessage({type:'activate-update'});
 }else location.reload();
}
update.onclick=async()=>{
 try{
  if(registration?.waiting){await reloadUpdated();return;}
  await registration?.update();
  const response=await fetch('./version.json',{cache:'no-store'});
  if(!response.ok)throw new Error(`HTTP ${response.status}`);
  const latest=await response.json();
  if(registration?.waiting||latest.version!==assets.version)await reloadUpdated();
  else {build.textContent=text('current');setTimeout(()=>{build.textContent=assets.version.slice(0,7);},5000);}
 }catch(error){build.textContent=String(error);}
};
async function configureUpdates(){
 if(!('serviceWorker'in navigator))return;
 try{
  registration=await navigator.serviceWorker.register('./sw.js',{updateViaCache:'none'});
  const waiting=()=>{if(registration.waiting)labels();};waiting();
  registration.addEventListener('updatefound',()=>registration.installing?.addEventListener('statechange',waiting));
  await registration.update();waiting();
 }catch(error){console.warn('Offline cache unavailable',error);}
}
async function initializeWasm(bindings){
 const maxAttempts=3;
 const slow=setTimeout(()=>{caption.textContent=text('slow');},30000);
 try{
  for(let attempt=1;attempt<=maxAttempts;attempt++){
   const abort=new AbortController();
   let loaded=0,idle,downloadError;
   const watchDownload=()=>{
    clearTimeout(idle);
    idle=setTimeout(()=>abort.abort(new DOMException('WASM download stalled','TimeoutError')),30000);
   };
   progress.value=0;
   caption.textContent=text('loading');
   detail.textContent='';
   try{
    // A retry bypasses both the HTTP cache and the service worker's cache.
    watchDownload();
    const response=await fetch(assets.wasm,{signal:abort.signal,cache:attempt===1?'default':'no-store'}).catch(error=>{
     downloadError=error;
     throw error;
    });
    if(!response.ok){
     const error=new Error(`HTTP ${response.status}`);
     if([404,408,429].includes(response.status)||response.status>=500)downloadError=error;
     throw error;
    }
    const reader=response.body.getReader();
    const tracked=new ReadableStream({
     async pull(controller){
      watchDownload();
      try{
       const {done,value}=await reader.read();
       if(done){
        if(loaded!==assets.bytes)throw new Error('Incomplete WASM response');
        controller.close();
        caption.textContent=text('compiling');
        return;
       }
       loaded+=value.byteLength;
       progress.value=Math.min(100,Math.floor(loaded/assets.bytes*100));
       detail.textContent=`${progress.value}% · ${(loaded/1048576).toFixed(1)} / ${(assets.bytes/1048576).toFixed(1)} MB`;
       controller.enqueue(value);
      }catch(error){
       downloadError=error;
       controller.error(error);
      }finally{clearTimeout(idle);}
     },
     cancel(reason){return reader.cancel(reason);},
    });
    await bindings.default({module_or_path:new Response(tracked,{headers:{'Content-Type':'application/wasm'}})});
    return;
   }catch(error){
    if(!downloadError&&!abort.signal.aborted&&error?.name!=='AbortError'){
     throw new Error(`WASM: ${error}`,{cause:error});
    }
    const cause=abort.signal.reason??downloadError??error;
    const failure=new Error(`WASM download (${attempt}/${maxAttempts}, ${loaded}/${assets.bytes} bytes): ${cause}`,{cause});
    if(attempt===maxAttempts)throw failure;
    console.warn(failure);
   }finally{
    clearTimeout(idle);
    abort.abort();
   }
   await new Promise(resolve=>setTimeout(resolve,attempt*500));
  }
 }finally{clearTimeout(slow);}
}
try{
 assets=JSON.parse(document.getElementById('erlu-assets').textContent);
 build.textContent=assets.version.slice(0,7);
 const [{createRuntime},{createLanguagePacks}]=await Promise.all([
  import(assets.runtime),import(assets.languageLoader),
 ]);
 const canvas=document.getElementById('erlu');
 window.erluRuntime=createRuntime(canvas,getHandle=>createLanguagePacks(assets.languagePacks,getHandle));
 const bindings=await import(assets.module);
 await initializeWasm(bindings);
 window.wasmBindings=bindings;
 const handle=new bindings.WebHandle();
 let languageAvailable=true;
 try {
  const pack=window.erluRuntime.prepareLanguage(handle,language);
  if(language!=='en'){
   caption.textContent=text('loading');
   progress.value=0;
   const showPackProgress=()=>{
    const percent=window.erluRuntime._languageState(language);
    if(percent>=0){progress.value=percent;detail.textContent=`${languages[language]} · ${percent}%`;}
   };
   const timer=setInterval(showPackProgress,100);
   try {await pack;} finally {clearInterval(timer);}
  }else await pack;
 }catch(error){
  console.warn('Could not load the requested language',error);
  languageAvailable=false;
  language='en';picker.value=language;labels();
 }
 detail.textContent='';
 caption.textContent=text('starting');
 await handle.start(canvas);
 const result=JSON.parse(handle.call('language_set',JSON.stringify({language}),undefined));
 if(!result.ok)throw new Error(result.error.message);
 if(languageAvailable)try{localStorage.setItem('erlu.editor.language',language);}catch{}
 window.erluRuntime.attach(handle);
 // start() initializes WebGL before the first egui frame and font upload.
 // Keep startup visible until that initial work has actually been painted.
 await new Promise((resolve,reject)=>{
  let deadline=performance.now()+15000;
  function painted(){
   if(document.hidden){deadline=performance.now()+15000;setTimeout(painted,250);return;}
   if(window.erluRuntime.uiSnapshot().frame>=2){requestAnimationFrame(()=>requestAnimationFrame(resolve));return;}
   if(performance.now()>deadline){reject(new Error(text('webgl')));return;}
   setTimeout(painted,25);
  }
  painted();
 });
 document.getElementById('erlu').focus();
 ready=true;window.erluReady=true;panel.hidden=true;picker.disabled=false;
 // The app's language menu and the browser selector stay synchronized.
 const onState=window.erluRuntime.onState;
 window.erluRuntime.onState=json=>{
  onState(json);
  const selected=JSON.parse(json).view.language;
  if(selected===language)return;
  language=selected;picker.value=language;labels();
  const url=new URL(location.href);url.searchParams.set('lang',language);history.replaceState(null,'',url);
  try{localStorage.setItem('erlu.editor.language',language);}catch{}
 };
 await configureUpdates();
}catch(error){showError(error);}
