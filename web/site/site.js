import {translations} from './translations.js';

const picker=document.getElementById('language');
const dfdEditor=document.getElementById('dfd-editor');
const nixosGuide=document.getElementById('nixos-guide');
const download=document.getElementById('desktop-download');
const options=document.getElementById('download-options');
const optionsToggle=options.querySelector('summary');

function desktopPlatform({userAgent,platform,maxTouchPoints,userAgentData}){
 const system=userAgentData?.platform||platform||'';
 const device=`${system} ${userAgent}`;
 if(userAgentData?.mobile||/Android|iP(?:ad|hone|od)|CrOS/i.test(device))return null;
 if(/Mac/i.test(system)&&maxTouchPoints>1)return null; // iPadOS can report itself as a Mac.
 if(/Win/i.test(system)||/Windows NT/i.test(userAgent))return 'windows';
 if(/Mac/i.test(system)||/Macintosh/i.test(userAgent))return 'macos';
 if(/Linux/i.test(device)&&!/\b(?:aarch64|arm\w*|i[3-6]86|riscv\w*|ppc\w*|s390x)\b/i.test(device))return 'linux';
 return null;
}

const platform=desktopPlatform(navigator);
if(platform){
 download.href=options.querySelector(`[data-platform="${platform}"]`).href;
 download.dataset.i18n={linux:'downloadLinux',windows:'downloadWindows',macos:'downloadMac'}[platform];
}
document.addEventListener('click',event=>{
 if(options.open&&!options.contains(event.target))options.open=false;
});
document.addEventListener('keydown',event=>{
 if(event.key==='Escape'&&options.open){
  if(options.contains(document.activeElement))optionsToggle.focus();
  options.open=false;
 }
});
function supported(value){return typeof value==='string'&&Object.hasOwn(translations,value.toLowerCase().split('-')[0])?value.toLowerCase().split('-')[0]:null;}
function savedLanguage(){try{return supported(localStorage.getItem('erlu.site.language'));}catch{return null;}}
function render(language){
 const text=translations[language];
 document.documentElement.lang=language;
 document.documentElement.dir=language==='ar'?'rtl':'ltr';
 document.title=text.title;
 document.querySelector('meta[name="description"]').content=text.description;
 for(const node of document.querySelectorAll('[data-i18n]'))node.textContent=text[node.dataset.i18n];
 for(const node of document.querySelectorAll('[data-i18n-aria]'))node.setAttribute('aria-label',text[node.dataset.i18nAria]);
 for(const node of document.querySelectorAll('[data-i18n-alt]'))node.alt=text[node.dataset.i18nAlt];
 picker.value=language;
 const dfdUrl=new URL(dfdEditor.href);
 dfdUrl.searchParams.set('lang',language);
 dfdEditor.href=dfdUrl.href;
 nixosGuide.href=`./nixos/?lang=${language}`;
 for(const link of document.querySelectorAll('a[href*="editor.html"]'))link.href=`./editor.html?lang=${language}`;
}
const url=new URL(location.href);
const preferred=supported(url.searchParams.get('lang'))??savedLanguage()??(navigator.languages??[navigator.language]).map(supported).find(Boolean)??'en';
render(preferred);
picker.addEventListener('change',()=>{
 const language=supported(picker.value)??'en';
 render(language);
 try{localStorage.setItem('erlu.site.language',language);}catch{}
 const next=new URL(location.href);next.searchParams.set('lang',language);history.replaceState(null,'',next);
});
