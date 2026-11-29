// Transport and storage adapters. All document edits execute in Rust.
const PROTOCOL = 'erlu.ai.v1';
const MAX_MESSAGE = 4 * 1024 * 1024;
export function createRuntime() {
  const recoveryKey = 'current-dfd';
  let handle, enabled = false, allowedOrigin = '', dirty = false, pendingCheckpoint, checkpointTimer;
  let recoveryChecked=false,recoveryPending=false;
  let uiFrame=0, uiTargets=Object.create(null);
  const ports = new Set();
  const database = new Promise((resolve, reject) => {
    const request = indexedDB.open('erlu', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('recovery');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  database.catch(console.error);
  const uiText=text=>handle?.translate(text)??text;
  function refreshRecovery(){const panel=document.getElementById('recovery');if(!panel)return;panel.dir=JSON.parse(handle.call('document_state','{}',undefined)).response.result.view.language==='ar'?'rtl':'ltr';for(const node of panel.querySelectorAll('[data-i18n]'))node.textContent=uiText(node.dataset.i18n);}
  function failure(code,message) { return {ok:false,error:{code,message}}; }
  function revoke() {for (const port of ports) {port.postMessage({protocol:PROTOCOL,type:'revoked'});port.close();}ports.clear();}
  async function call(name,args={},revision) {
    if (!handle) return failure('not_ready','Editor is not ready');
    return JSON.parse(handle.call(name,JSON.stringify(args),revision===undefined?undefined:BigInt(revision)));
  }
  function checkpoint(json) {
    pendingCheckpoint=json;clearTimeout(checkpointTimer);
    checkpointTimer=setTimeout(()=>flushCheckpoint(),200);
  }
  async function flushCheckpoint(){if(!recoveryChecked||recoveryPending||!pendingCheckpoint)return;const value=pendingCheckpoint;pendingCheckpoint=null;try{const db=await database;const tx=db.transaction('recovery','readwrite');tx.objectStore('recovery').put(value,recoveryKey);}catch(error){console.error('Recovery unavailable',error);}}
  function configureAI(next,origin) {
    // Require an exact origin. No wildcard, opaque origin, or insecure remote origin.
    let valid=false;
    try{const url=new URL(origin);valid=url.origin===origin&&(url.protocol==='https:'||['localhost','127.0.0.1'].includes(url.hostname));}catch{}
    const newEnabled=Boolean(next&&valid);
    if(enabled!==newEnabled||allowedOrigin!==origin)revoke();enabled=newEnabled;allowedOrigin=origin;
  }
  addEventListener('message',event=>{
    if(!enabled||event.origin!==allowedOrigin||!event.source||event.data?.protocol!==PROTOCOL||event.data?.type!=='connect'||event.ports.length!==1)return;
    const port=event.ports[0],session=crypto.randomUUID();ports.add(port);
    port.onmessage=async message=>{
      const request=message.data;
      if(!ports.has(port)||!enabled||request?.protocol!==PROTOCOL||request.session!==session)return;
      try {
        if(JSON.stringify(request).length>MAX_MESSAGE)throw new Error('Message exceeds 4 MiB');
        const result=request.type==='actions'?{ok:true,response:{actions:actionSpecs()}}:await call(request.action,request.arguments,request.expected_revision);
        if(ports.has(port))port.postMessage({protocol:PROTOCOL,type:'result',id:request.id,...result});
      }catch(error){if(ports.has(port))port.postMessage({protocol:PROTOCOL,type:'result',id:request?.id,...failure('connector_error',String(error))});}
    };
    port.start();port.postMessage({protocol:PROTOCOL,type:'connected',session,version:1});
  });

  function actionSpecs(){return handle ? JSON.parse(handle.actions()) : [];}
  function onState(json){const state=JSON.parse(json);document.documentElement.lang=state.view.language;refreshRecovery();for(const port of ports)port.postMessage({protocol:PROTOCOL,type:'state',state});}
  addEventListener('beforeunload',event=>{flushCheckpoint();if(dirty){event.preventDefault();event.returnValue='';}});
  document.addEventListener('visibilitychange',()=>{if(document.hidden)flushCheckpoint();});
  async function recovery() {
    try {
      const db = await database;
      const tx = db.transaction('recovery', 'readwrite');
      const store = tx.objectStore('recovery');
      const legacy = store.get('current');
      const current = store.get(recoveryKey);
      let saved;
      current.onsuccess = () => {
        saved = JSON.parse(current.result ?? 'null');
        if (!legacy.result) return;
        const old = JSON.parse(legacy.result);
        if (old.document?.format !== 'erlu-dfd') return;
        if (!saved) {
          store.put(legacy.result, recoveryKey);
          saved = old;
        }
        store.delete('current');
      };
      await new Promise((resolve, reject) => {
        tx.oncomplete = resolve;
        tx.onabort = () => reject(tx.error);
      });
      recoveryChecked = true;
      if (!saved?.dirty) {
        flushCheckpoint();
        return;
      }
      recoveryPending = true;
      const panel = document.createElement('div');
      panel.id = 'recovery';
      const caption = document.createElement('span');
      caption.dataset.i18n = 'An unsaved document is available.';
      panel.append(caption);
      for (const [label, restore] of [['Restore', true], ['Discard', false]]) {
        const button = document.createElement('button');
        button.dataset.i18n = label;
        button.textContent = uiText(label);
        button.onclick = () => {
          if (restore) {
            const result = JSON.parse(handle.restore(JSON.stringify(saved)));
            if (!result.ok) {
              alert(result.error.message);
              return;
            }
          } else {
            db.transaction('recovery', 'readwrite').objectStore('recovery').delete(recoveryKey);
          }
          recoveryPending = false;
          pendingCheckpoint = null;
          clearTimeout(checkpointTimer);
          panel.remove();
        };
        panel.append(button);
      }
      document.body.append(panel);
      refreshRecovery();
    } catch (error) {
      console.error(error);
    }
  }
  return {
    _beginUiFrame(){uiFrame++;uiTargets=Object.create(null);},
    _recordUiTarget(json){const target=JSON.parse(json);uiTargets[target.id]=target;},
    uiSnapshot(){return {frame:uiFrame,targets:Object.fromEntries(Object.entries(uiTargets).map(([id,target])=>[id,{...target}]))};},
    connectionStatus(){return {enabled,origin:allowedOrigin};},
    translate:uiText,
    attach(value){handle=value;recovery();},
    checkpoint,configureAI,onState,call,actionSpecs,
    setDirty(value){dirty=value;},
  };
}
