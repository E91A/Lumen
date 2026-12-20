import base64
import hashlib
from html.entities import html5
import json
from pathlib import Path
import re
import tempfile
import time

from PIL import Image
from guard import image_digest
from optical import ISO
from paths import OUT
from vm import Guest
from web_expect import HOME_FOCUS, pixel
from web.fixtures import ENCODING, WORKERS
from volume_fixture import prepare
from volume_test import open_tools

PAGE = b"""<!DOCTYPE html>
<html><head><title>DOM and layout</title><style>
:root { --ink: #912048 }
body { margin: 0; background: #f7f8fb; }
main {
    display: grid;
    grid-template-columns: [sample-start] 2fr [sample-end label-start] 1fr [label-end];
    gap: 12px;
}
#swatch {
    grid-column: sample;
    grid-row: 1;
    height: 110px;
    background: var(--ink);
    @media (min-width: 700px) { &.ready { background: rgb(7,109,66) } }
    &.entered { background: #2464be }
}
#info { grid-row: 1; grid-column: label; padding: 18px; font-size: 15px }
input { width: 250px; height: 42px; margin: 12px; }
</style></head>
<body><main><div id="info">Scripts are off</div><div id="swatch"></div></main>
<form method="get" action="/find"><input name="q" id="value" maxlength="6" aria-label="Number" placeholder="Enter a number">
<button hidden type="submit" id="lookup">Search</button></form>
<div style="display:flex;gap:12px">
<img alt="PNG" width="72" height="48" src="preview:PNG">
<img alt="JPEG" width="72" height="48" src="preview:JPEG">
<svg width="72" height="48" viewBox="0 0 36 24">
<path fill="#f3a927" d="M0 0 H36 V24 H0Z"/><script>window.svgRan=true</script></svg>
<div style="width:72px;height:48px;filter:invert(100%);background-image:linear-gradient(transparent,transparent),url('data:image/svg+xml,%3Csvg%20viewBox%3D%220%200%2072%2096%22%3E%3Crect%20width%3D%2272%22%20height%3D%2296%22%20fill%3D%22red%22%2F%3E%3Csvg%20y%3D%2248%22%20width%3D%2272%22%20height%3D%2248%22%20viewBox%3D%220%200%2036%2024%22%3E%3Crect%20width%3D%2236%22%20height%3D%2224%22%20fill%3D%22%23b98b66%22%2F%3E%3C%2Fsvg%3E%3C%2Fsvg%3E');background-position:0 -48px;background-repeat:no-repeat"></div>
<img alt="Lossless" width="72" height="48" src="data:image/webp;base64,UklGRhgAAABXRUJQVlA4TAwAAAAvA8AAAChkQxre/wA=">
<img alt="Lossy" width="72" height="48" src="preview:Lossy">
<img alt="Palette" width="72" height="48" src="data:image/gif;base64,R0lGODlhAQABAIAAABG7iAAAACwAAAAAAQABAAACAkQBADs=">
<img alt="Unsupported" width="72" height="48" src="data:image/png;base64,YmFk">
</div>
<noscript><div style="background:#5b37a0;height:26px">No page scripts</div></noscript>
<div style="height:600px"><template shadowrootmode="closed">
<style>div{width:384px;height:32px;background:radial-gradient(circle 12px at 50% 50%,#11bb88 80%,transparent),linear-gradient(to right, #d42c42 35%,#375cbf 65%)}</style><div></div></template></div>
<button type="button" id="check" style="width:160px;height:40px">Check selection</button>
<status-check hidden value="7"><template shadowrootmode="open"><slot></slot></template>Test</status-check>
<script nomodule>window.nomoduleRan=true</script>
<template><script>window.templateRan=true</script></template>
<script type="importmap">
{"imports":{"math":"data:text/javascript,export%20const%20seven%20%3D%207%3B"}}
</script>
<script type="module">
import { seven } from 'math';
import { eight } from 'data:application/javascript,export%20const%20eight%20%3D%208%3B';
const literal = "import text from './not-an-import.js'";
const decoy = "import('file:///not-an-import')";
const privateNumber = await Promise.resolve(seven * eight);
export const answer = privateNumber;
window.moduleReady = this === undefined && document.currentScript === null &&
    document.readyState === 'interactive' && import.meta.url === document.URL &&
    window.classicRan && answer === 56;
</script>
<script type="module">import './disallowed.js';window.badModuleRan=true</script>
<script type="module">import 'https://example.org/cross.js';window.badModuleRan=true</script>
<script>
window.classicRan = true;
const data = new Map([['numbers', [4,8]]]);
const tile = document.querySelector('#swatch');
const info = document.getElementById('info');
const input = document.getElementById('value');
document.addEventListener('DOMContentLoaded', async function () {
    const stage = new DOMParser().parseFromString('<title>Detached</title><p>Ready</p>','text/html');
    const marker = document.createElement('span');
    marker.innerHTML = referencesSource;
    if (marker.textContent !== referencesValue) return;
    for (const size of [0,1,7,8,9,15,16,17,31,32,63,64,127,255,256,257]) {
        const bytes = Uint8Array.from({ length: size + 12 }, (_, i) => (i * 13 + 19) & 255);
        const copy = new Uint8Array(bytes.length).fill(0xa5);
        copy.set(bytes.subarray(5, 5 + size), 3);
        if (copy[2] !== 0xa5 || copy[size + 3] !== 0xa5) return;
        copy.copyWithin(6, 3, 3 + size);
        for (let i = 0; i < size; i++) if (copy[i + 6] !== bytes[i + 5]) return;
        copy.copyWithin(1, 6, 6 + size);
        for (let i = 0; i < size; i++) if (copy[i + 1] !== bytes[i + 5]) return;
        if (copy[0] !== 0xa5 || copy[size + 6] !== 0xa5) return;
    }
    const before = document.querySelector('status-check');
    const original = before.shadowRoot;
    if (!original || original.querySelector('slot').assignedNodes()[0] !== before.firstChild) return;
    const ready = customElements.whenDefined('status-check');
    class Check extends HTMLElement {
        #state = 0;
        constructor() {
            super();
            const root = this.attachShadow({mode:'open'});
            root.innerHTML='<style>p{width:107px}</style><p id="component"><slot></slot></p>';
        }
        static get observedAttributes() { return ['value']; }
        attributeChangedCallback(_, old, value) { this.#state = Number(value); }
        connectedCallback() { this.result = this.#state; }
    }
    customElements.define('status-check',Check);
    if (await ready !== Check || before.result !== 7 || !(before instanceof Check) ||
        before.firstChild.data !== 'Test' || !before.matches(':defined') ||
        before.shadowRoot !== original || original.querySelectorAll('slot').length !== 1 ||
        stage.defaultView !== null || stage.title !== 'Detached' ||
        document.importNode(stage.body.firstChild,true).textContent !== 'Ready') return;
    const inner = before.shadowRoot.getElementById('component');
    let target = null;
    before.addEventListener('probe',e=>target=e.target);
    inner.dispatchEvent(new CustomEvent('probe',{bubbles:true,composed:true}));
    if (target!==before || document.getElementById('component')!==null ||
        inner.firstChild.assignedNodes()[0]!==before.firstChild ||
        getComputedStyle(inner).width!=='107px') return;
    const n = await Promise.resolve(data.get('numbers').map(n => n ** 2).reduce((a,b) => a+b));
    sessionStorage.setItem('sample', n);
    localStorage.sample='local';
    if (sessionStorage.sample!=='80'||localStorage.getItem('sample')!=='local') return;
    const blob=new Blob(['AB',new Uint8Array([67])],{type:'TEXT/PLAIN'});
    const formFiles=new FormData();
    formFiles.append('sample',blob,'letters.txt');
    history.replaceState({answer:n,file:formFiles.get('sample')},'');
    const record=history.state;
    if (record.answer!==80 || !(record.file instanceof File) || record.file.name!=='letters.txt' ||
        record.file.type!=='text/plain' || await record.file.slice(1).text()!=='BC') return;
    if (!window.moduleReady || window.nomoduleRan || window.badModuleRan ||
        typeof privateNumber !== 'undefined' || window.templateRan) return;
    if (!matchMedia('screen and (40em < width <= 64rem)').matches ||
        matchMedia('(width > 1024px)').matches || !matchMedia('(1000px >= width)').matches ||
        matchMedia('(height > 0fish)').matches || !matchMedia('(resolution: 96dpi)').matches) return;
    if (n !== 80 || window.svgRan || typeof __lumen !== 'undefined') return;
    const pictures=document.querySelectorAll('img');
    if (pictures[0].naturalWidth!==640 || pictures[1].naturalHeight!==624 ||
        document.querySelector('img[alt=Lossless]').naturalWidth!==4 ||
        document.querySelector('img[alt=Lossy]').naturalHeight!==432 ||
        document.querySelector('img[alt=Palette]').naturalWidth!==1 ||
        document.querySelector('img[alt=Unsupported]').naturalWidth!==0) return;
    try {
        await fetch('https://www.iana.org/');
        return;
    } catch (error) {
        setTimeout(() => requestAnimationFrame(() => {
            tile.classList.add('ready');
            info.textContent = 'Ready';
        }), 50);
    }
});
const record = [];
let submitted = false;
input.form.addEventListener('submit', event => {
    event.preventDefault();
    submitted = event instanceof SubmitEvent && event.cancelable && event.bubbles &&
        event.defaultPrevented && event.target === document.forms[0] &&
        event.submitter === document.getElementById('lookup') && input.value === '5';
});
input.onbeforeinput = event => {
    if (event.data === 'z') event.preventDefault();
};
input.oninput = event => {
    if (event instanceof InputEvent) record.push([input.value,input.selectionStart,input.selectionEnd]);
    if (input.value === '42') tile.classList.add('entered');
};
document.getElementById('check').onclick=()=>{
    if (submitted && record.map(r=>r.join(':')).join('|')==='4:1:1|42:2:2|92:1:1|9:1:1|29:1:1|x:1:1|5:1:1') {
        tile.style.backgroundColor = '#6930b4';
        input.setSelectionRange(0,1);
    }
};
</script></body></html>"""

MUTATION = (
    r"""<!doctype html><meta charset="UTF-8"><title>Browser API test</title>
<link rel=stylesheet integrity="sha256-1kCiHb3sV/1Fjay7EBC0AesMIAxRi0VzFr9PVMs0Q28=" href="data:text/css;base64,cCB7Y29sb3I6cmVkfQ==">
<link rel=stylesheet integrity="sha256-1kCiHb3sV/1Fjay7EBC0AesMIAxRi0VzFr9PVMs0Q28=" href="data:text/css,p%20%7Bcolor%3Ablack%7D">
<style>body{margin:0} #state{height:92px;background:#a92124;padding:1em} </style>
<div id=state>Initial document</div><p>Color from an embedded stylesheet</p>
<template id=model><span id=copy>Inert copy</span><script>window.leaked=true</script></template>
<script integrity="sha384-jIHLmPmoP0n3PD10Qj1U3WX6pTaql8jUtaLMlhMjGAF0FZoJ625TUISpEMfU+1lz" src="data:application/x-javascript; charset=utf-8;base64,d2luZG93LmNvZGVkPXRydWU="></script>
<script integrity="sha512-mS4UtRXitHL/jrFA6ktgzueyYzYehmMebLLfuz+3wiIQIeVKZnf0Pi/x2zqspoy5iIMjwW1FtFiR1V+03Xr8dA==" src="data:text/javascript,window.bad%3D1"></script>
<script>
const statusNode=document.getElementById('state');
const locals=Array.from({length:336},(_,i)=>'n'+i).join(',');
const descend=Function('return function call(depth,'+locals+'){return depth?1+call(depth-1):0}')();
if(descend(56)!==56) throw new Error('call stack');
let limited=false;
try { descend(280); } catch (e) { limited=e instanceof RangeError; }
if(!limited || descend(8)!==8) throw new Error('stack recovery');
const payload='class A { name() { return "東京"; } }'+ ' '.repeat(19000)
    +'globalThis.reflected=()=>[A,A.prototype.name,()=>5];';
(0,eval)(payload);
const [refClass,method,short]=reflected();
if (String(refClass)!=='class A { name() { return "東京"; } }' ||
    String(method)!=='name() { return "東京"; }' || String(short)!=='()=>5' ||
    new refClass().name()!=='東京') throw new Error('shared script text');
let failures=0;
for (let i=0;i<8;i++) {
    try { (0,eval)(payload+'{'); } catch (e) { if(e instanceof SyntaxError) failures++; }
}
if(failures!==8 || String(short)!=='()=>5') throw new Error('parse failure cleanup');
for(let pass=0;pass<3;pass++){
    for(let n=0;n<40;n++){
        const obj=pass===0?Object.create(null):pass===1?{}:[n];
        for(let i=0;i<n;i++) obj['p'+i]=n+i;
        Object.defineProperty(obj,'read',{get(){return this.p0},configurable:true});
        if(obj.read!==(n||undefined)) throw new Error('shape accessor');
        for(let i=0;i<n;i+=2) delete obj['p'+i];
        for(let i=0;i<n;i+=2) obj['p'+i]=n+i;
        const copy=Object.assign({},obj);
        Object.freeze(obj);
        if(Reflect.set(obj,'fresh',0)||Object.keys(copy).length!==n+(pass===2?1:0))
            throw new Error('shape enumeration');
        for(let i=0;i<n;i++) if(copy['p'+i]!==n+i) throw new Error('shape slots');
        if(pass===2 && (obj.length!==1||copy[0]!==n)) throw new Error('array length');
    }
}
for(let keep=0;keep<=2;keep++){
    const obj={};
    for(let i=0;i<8+keep;i++) obj['p'+i]=i;
    for(let i=0;i<8;i++) delete obj['p'+i];
    for(let i=0;i<32;i++) obj['q'+i]=2*i;
    if(Object.keys(obj).length!==32+keep||obj.q31!==62||'p7' in obj)
        throw new Error('shape compaction');
    for(let i=0;i<keep;i++) if(obj['p'+(8+i)]!==8+i) throw new Error('retained property');
}
const old=document.scripts;
const count=old.length;
let ready=false;
const observer=new MutationObserver(records=>{
    observer.disconnect();
    const item=records.find(r=>r.type==='attributes' && r.attributeName==='data-value');
    if (!ready || !item || item.oldValue!=='first' || item.target.dataset.value!=='other') return;
    if (records.filter(r=>r.type==='childList').length<2) return;
    const style=document.createElement('style');
    document.head.append(style);
    style.textContent='@supports (display:grid) and (height:clamp(20px, 2em, 60px)) { #state { background:#a92124; height:calc(20px * 4 + 12px); color:var(--Test); --Test:white } }';
    style.sheet.insertRule('#state {padding-inline:26px}',0);
    if (getComputedStyle(statusNode).color!=='white') return;
    setTimeout(()=>{
        const area=statusNode.getBoundingClientRect();
        const rect=DOMRect.fromRect({x:20,y:10,width:-4,height:3});
        if(!(area instanceof DOMRect) || area.width!==statusNode.offsetWidth ||
            area.width<400 || area.height<92 || area.top!==0 ||
            statusNode.getClientRects().item(0).right!==area.right ||
            rect.left!==16 || rect.bottom!==13 ||
            document.documentElement.clientWidth!==innerWidth ||
            document.createElement('div').getClientRects().length!==0) return;
        const icon=document.createElementNS('http://www.w3.org/2000/svg','svg');
        icon.setAttribute('viewBox','0 0 8 8');
        icon.style.cssText='display:block;position:absolute;left:710px;top:35px;width:40px;height:40px;--accent:#375cbf;color:#7838a4';
        icon.setAttribute('fill','currentColor');
        const inset=document.createElementNS(icon.namespaceURI,'path');
        inset.setAttribute('d','M0 0 H2 V2 H0 Z');
        icon.appendChild(inset);
        const ring=document.createElementNS(icon.namespaceURI,'circle');
        ring.setAttribute('r','3');
        ring.setAttribute('cx','4');
        ring.setAttribute('cy','4');
        ring.setAttribute('fill','var(--accent)');
        icon.appendChild(ring);
        document.body.appendChild(icon);
        if(statusNode.compareDocumentPosition(ring)!==Node.DOCUMENT_POSITION_FOLLOWING ||
            ring.compareDocumentPosition(icon)!==10 || icon.compareDocumentPosition(ring)!==20) return;
        const message=document.createEvent('MessageEvent');
        message.initMessageEvent('message',false,false,53,'https://example.org','test');
        if(!(message instanceof MessageEvent) || message.data!==53 || message.lastEventId!=='test') return;
        statusNode.style.backgroundColor='#208760';
        statusNode.textContent='Dynamic DOM and styles passed';
    }, 20);
});
const stages=[];
const controller=new AbortController();
const capture=e=>{if(e.composedPath()[0]===statusNode) stages.push(e.eventPhase);};
document.addEventListener('check',capture,{capture:true,once:true});
document.addEventListener('check',capture,{signal:controller.signal});
statusNode.addEventListener('check',e=>{stages.push(e.eventPhase);e.preventDefault();},{passive:true});
const testEvent=new Event('check',{bubbles:true,cancelable:true});
statusNode.dispatchEvent(testEvent);
controller.abort();
statusNode.dispatchEvent(testEvent);
if (stages.join()!=='1,2,3,2' || testEvent.defaultPrevented || testEvent.composedPath().length)
    throw new Error('capture, once, passive and signal');
const map=statusNode.dataset;
map.ajaxToken='test';
if (!(map instanceof DOMStringMap) || !('ajaxToken' in map) ||
    !Object.keys(map).includes('ajaxToken') || statusNode.getAttribute('data-ajax-token')!=='test')
    throw new Error('DOMStringMap reflection');
delete map.ajaxToken;
if (statusNode.hasAttribute('data-ajax-token') || new URL(old[0].src).origin!=='null')
    throw new Error('dataset or embedded script URL');
statusNode.dataset.value='first';
observer.observe(statusNode,{subtree:true,attributes:true,childList:true,attributeOldValue:true});
statusNode.dataset.value='other';
statusNode.innerHTML='<script>window.leaked=true<\/script>';
statusNode.append(document.getElementById('model').content.cloneNode(true));
const script=document.createElement('script');
script.text='window.scriptInsert=(window.scriptInsert||0)+1';
document.head.appendChild(script);
script.remove();
document.head.appendChild(script);
"""
    + ENCODING
    + r"""
const input='東京 café \u{1F499}';
const decoder=new TextDecoder();
const bytes=new TextEncoder().encode(input);
const decoded=decoder.decode(bytes.slice(0,1),{stream:true})+decoder.decode(bytes.slice(1));
ready=!!window.coded && !window.bad && !window.leaked && window.scriptInsert===1 &&
    getComputedStyle(document.querySelector('p')).color==='red' &&
    old.length===count+3 && old.item(0) instanceof HTMLScriptElement &&
    statusNode.getAttributeNode('data-value').value==='other' &&
    document.currentScript instanceof HTMLScriptElement &&
    atob(btoa('lumen'))==='lumen' && decoded===input && exerciseEncoding();
</script>"""
).encode("utf-8")

STYLESHEET = (
    b"<!doctype html><title>Stylesheet</title><style>body{margin:0}"
    + b"".join(
        f".unused{n}{{padding:14px;color:#ff2211;display:grid}}".encode() for n in range(2500)
    )
    + b"@media screen and (700px <= width < 1000px){main > .field{background:#1a755d;height:120px}}"
    b"@media (width > 1000px){main > .field{background:red}}"
    b"</style><main><div class='field'></div></main>"
)
OBSERVE = b"""<!doctype html><meta charset="utf-8"><title>Measured elements</title>
<style>
body { margin:0 }
#indicator { padding:8px; height:88px; background:#a92124; color:white; box-sizing:border-box }
#panel { overflow-y:auto; width:300px; height:120px }
#nested { height:60px; background:#d99142 }
#target { height:84px; background:#918aff }
</style>
<div id="indicator">Waiting for the viewport</div>
<div id="panel"><div style="height:320px">Scrollable panel</div><div id="nested">End of panel</div></div>
<div style="height:390px">Space before target</div>
<div id="target">Visible after Page Down</div><div style="height:590px">After target</div>
<script>
const localDate=new Intl.DateTimeFormat('en-GB',{timeZone:'UTC'}).format(Date.UTC(2024,1,29));
const currency=Intl.NumberFormat('en-US',{style:'currency',currency:'USD'}).format(9.999);
if(localDate!=='29/02/2024'||currency!=='$10.00'||new Intl.PluralRules('fr').select(0)!=='one'
    ||Intl.NumberFormat('en').format(12345)!=='12,345')throw Error('Locale formatting failed');
const status=document.getElementById('indicator');
const panel=document.getElementById('panel');
const target=document.getElementById('target');
const nested=document.getElementById('nested');
let measured=false,seen=false,hidden=false,inside=false;
function paint(){
    if(!measured||!inside||!hidden)return;
    if(seen&&scrollY===0){
        status.textContent='Scroll and observation passed';
        status.style.backgroundColor='#208760';
    }else if(!seen){
        status.textContent='Ready for Page Down';
        status.style.backgroundColor='#2464be';
    }
}
const sizes=new ResizeObserver(([e])=>{
    measured=e.contentRect.height===72&&e.borderBoxSize[0].blockSize===88;
    sizes.disconnect();
    paint();
});
sizes.observe(status);
const within=new IntersectionObserver(([e])=>{
    if(!e.isIntersecting){
        panel.scrollTop=500;
    }else if(panel.scrollTop>0&&e.intersectionRatio>=0.95){
        inside=true;
        within.disconnect();
        paint();
    }
},{root:panel,threshold:0.95});
within.observe(nested);
const visible=new IntersectionObserver(([e])=>{
    if(!e.isIntersecting){hidden=true;paint();}
    if(e.intersectionRatio>=0.95&&scrollY>0&&pageYOffset===scrollY&&e.boundingClientRect.top===target.offsetTop-scrollY){
        seen=true;
        visible.disconnect();
        window.scrollTo({top:0});
    }
},{threshold:0.95});
visible.observe(target);
window.addEventListener('scroll',paint);
</script>"""

LABELS = b"""<!doctype html><meta charset="utf-8"><title>Control labels</title>
<style>
body{margin:0}
label{display:block;width:220px;height:60px;background:#d7e3ef;color:#152940}
input{display:none}
nav{display:block;width:320px;height:95px;background:#a92124}
#menu:checked ~ nav{background:#208760}
</style>
<input type=checkbox id=menu>
<label for=menu><span>Menu</span></label>
<nav></nav>
<script>
const box=document.getElementById('menu');
const title=document.querySelector('label');
const events=[];
box.addEventListener('click',()=>events.push(box.checked?'open':'closed'));
box.addEventListener('input',()=>events.push('input'));
box.addEventListener('change',()=>{
    events.push('change');
    if(events.join(',')==='open,input,change,closed,input,change')
        title.style.backgroundColor='#2464be';
});
</script>"""

def cached_imports():
    source = b"globalThis.checked=(globalThis.checked||0)+1;export default '" + b"x" * 520 + b"';"
    url = b"data:text/javascript;base64," + base64.b64encode(source)
    tags = []
    for name, body in ((b"first", None), (b"same", source), (b"different", source + b" ")):
        proof = b""
        if body is not None:
            digest = base64.b64encode(hashlib.sha384(body).digest())
            proof = b' integrity="sha384-' + digest + b'"'
        tags.append(
            b'<script type="module" id="' + name + b'" src="' + url + b'"' + proof + b"></script>"
        )
    return b"".join(tags)

IMPORTS = (
    rb"""<!doctype html><meta charset="utf-8"><title>Import checks</title>
<style>body{margin:0}div{width:450px;height:71px;background:#a92124}</style>
<div id=shared>Shared namespace</div>
<div id=bindings>Live exports</div>
<div id=policy>Blocked imports</div>
<div id=valid>Valid import after errors</div>
<div id=integrity>Late module integrity checks</div>
<div id=accessors>Reactive component properties</div>
<script>
{
    let selected='first';
    const options={
        get value(){ return selected; },
        set value(next){ selected=next; },
        get readOnly(){ return 12; },
        set writeOnly(v){ selected=v; },
        index:42
    };
    const forward=source=>new Proxy({},{
        getOwnPropertyDescriptor(_,key){
            return Object.getOwnPropertyDescriptor(source,key);
        }
    });
    const nested=forward(forward(options));
    const read=key=>Reflect.getOwnPropertyDescriptor(nested,key);
    const binding=read('value'), index=read('index');
    if (binding?.get && binding?.set && !('value' in binding) && !('writable' in binding) &&
        binding.configurable && binding.enumerable && read('readOnly').set===undefined &&
        read('readOnly').get()===12 && read('writeOnly').get===undefined &&
        index.value===42 && index.writable && !('get' in index) && !read('absent')) {
        read('writeOnly').set('next');
        if (binding.get()==='next') binding.set('chosen');
        if (selected==='chosen') document.getElementById('accessors').style.backgroundColor='#208760';
    }
}
</script>
"""
    + cached_imports()
    + rb"""
<script>
const verified=document.getElementById('same');
const damaged=document.getElementById('different');
let passed=false;
verified.addEventListener('load',()=>{passed=true});
damaged.addEventListener('error',()=>{
    if(passed && globalThis.checked===1)
        document.getElementById('integrity').style.backgroundColor='#208760';
});
</script>
<canvas id=plot width="112" height="90" style="position:absolute;left:500px;top:80px"></canvas>
<script type="importmap">
{"imports":{
    "counter":"data:text/javascript,globalThis.runs%2B%2B%3Bexport%20let%20n%3D0%3Bexport%20const%20add%3D()%3D%3En%2B%2B%3Bexport%20const%20url%3Dimport.meta.url",
    "nested":"data:application/javascript,export%20default%20(await%20import(%27counter%27))",
    "cycleA":"data:text/javascript,import%20%7Bb%7D%20from%20%27cycleB%27%3Bexport%20function%20a()%7Breturn%20b()%7D%3Bexport%20const%20n%3D7",
    "cycleB":"data:text/javascript,import%20%7Bn%7D%20from%20%27cycleA%27%3Bexport%20function%20b()%7Breturn%20n%2B1%7D",
    "invalid":"data:text/javascript,import%20%7Bmissing%7D%20from%20%27counter%27%3BglobalThis.invalid%3Dtrue",
    "bad":"data:text/javascript,throw%20new%20TypeError(%27broken%27)"
}}
</script>
<script>
globalThis.runs=0;
globalThis.first=Promise.all([import('counter'),import('counter')]);
</script>
<script type="module">
const mark=id=>document.getElementById(id).style.backgroundColor='#208760';
const [a,b]=await first;
const next=await import('nested');
if(a===b && next.default===a && a.url.startsWith('data:text/javascript,') && runs===1)
    mark('shared');
a.add();
const c=await import('counter');
const [left,right]=await Promise.all([import('cycleA'),import('cycleB')]);
if(b.n===1 && c.n===1 && runs===1 && left.a()===8 && right.b()===8) mark('bindings');
const denied=await Promise.allSettled([
    import('file:///blocked.js'),
    import('https://example.org/blocked.js'),
    import('counter\u0000suffix'),
    import('x'.repeat(4097)),
    import('bad'),
    import('invalid'),
    import('data:text/javascript,import%20%27file:///blocked.js%27%3BglobalThis.invalid%3Dtrue'),
    import('counter',{with:{type:'json'}})
]);
if(denied.every(r=>r.status==='rejected') && !globalThis.invalid) mark('policy');
const retry=await import('data:text/javascript,export%20default%2042');
let ticks=0;
const burst=new Promise(done=>{
    function advance() {
        if(++ticks<600) queueMicrotask(advance);
        else done();
    }
    queueMicrotask(advance);
});
await burst;
if(retry.default===42 && ticks===600) mark('valid');
const ctx=document.querySelector('#plot').getContext('2d');
ctx.fillStyle='#09642a';
ctx.fillRect(0,0,112,90);
ctx.save();
ctx.fillStyle='#d8290b';
ctx.fillRect(65,0,47,90);
ctx.restore();
ctx.clearRect(12,60,90,20);
const pixels=ctx.getImageData(70,0,20,20);
ctx.putImageData(pixels,20,20);
</script>
<script type="module">import 'counter\u0000suffix';document.getElementById('policy').remove()</script>"""
)

LOOP = b"""<!doctype html><title>Time limit</title><p>Script disabled.</p>
<script>let i=0; for (;;) { i = (i + 1) & 255; }</script>"""

TIMER_LOOP = b"""<!doctype html><title>Timer limit</title><p>Script disabled.</p>
<script>setTimeout(() => { let n = 0; for (;;) { n = (n + 1) & 255; } }, 1);</script>"""

class Pointer:
    def __init__(self, guest):
        self.guest = guest
        self.x, self.y = 1153, 655

    def click(self, x, y):
        self.guest.move(x - self.x, y - self.y)
        self.x, self.y = x, y
        time.sleep(0.35)
        self.guest.click()
        time.sleep(0.45)

def home(g, pointer):
    g.wait("SETUP page=Welcome", timeout=140)
    g.key("down")
    g.key("ret")
    g.wait("DESKTOP ready", timeout=90)
    for trial in range(3):
        mark = len(g.log())
        g.key("ctrl", "b")
        g.wait("WEB frame=1 ", after=mark, timeout=30)
        time.sleep(0.7)
        if trial == 0:
            g.capture("web-start")
            pointer.click(405, 288)
            g.capture("web-filter")
            marker = len(g.log())
            pointer.click(436, 345)
            g.wait("WEB frame=1 ", after=marker, timeout=30)
            time.sleep(0.7)
            g.capture("web-convert")
            pointer.click(468, 296)
            pointer.click(416, 393)
            g.key("0")
            time.sleep(0.65)
            g.capture("web-temperature")
            pointer.click(675, 393)
            time.sleep(0.5)
            g.capture("web-reverse")
        else:
            for name, point, color in HOME_FOCUS:
                g.key("tab")
                if trial == 1:
                    pixel(g, "web-focus-" + name, point, color)
            marker = len(g.log())
            g.key("ret")
            g.wait("WEB frame=1 ", after=marker, timeout=30)
            check = "web-keyboard-navigation" if trial == 1 else "web-rapid-navigation"
            pixel(g, check, (930, 390), (36, 36, 39))
            print(f"PASS  {check} opened the converter via five Tabs and Enter", flush=True)
        g.key("alt", "f4")
        g.wait("WEB closed", after=mark)
        time.sleep(0.5)
    workers = [int(k) for k in re.findall(r"WEB frame=1 .+?worker_kib=(\d+)", g.log())]
    if len(workers) != 6 or max(workers) > 3 * 1024:
        raise AssertionError(f"Unexpected start page or converter working set (KiB) {workers}")
    print(f"PASS  page worker memory in KiB {workers}", flush=True)
    closed = re.findall(r"WEB closed pool_kib=(\d+)", g.log())
    if len(closed) != 6 or len(set(closed)) != 1:
        raise AssertionError(
            "Page memory was not reclaimed or a navigation was lost.\n" + g.log()[-1100:]
        )
    if "WEB page stopped" in g.log() or "KERNEL PANIC" in g.log():
        raise AssertionError(g.log()[-1200:])
    print(
        f"PASS  three page activations and three navigations, pool returns to {closed[0]} KiB",
        flush=True,
    )

def local(g, p, total):
    open_tools(g, total)
    g.key("spc")
    g.wait("FILES text ready")
    if "WEB start" in g.log():
        raise AssertionError("Source preview created a page process")
    g.key("esc")
    g.key("ret")
    g.wait("FILES local page ready")
    g.wait("WEB frame=1 ", timeout=35)
    pixel(g, "web-file-static", (361, 233), (145, 32, 72))
    pixel(g, "web-file-grid", (849, 233), (247, 248, 251))
    with Image.open(OUT / "web-file-grid.png") as screen:
        for point, expected in [
            ((261, 377), (125, 170, 230)),
            ((345, 377), (202, 57, 79)),
            ((429, 377), (243, 169, 39)),
            ((513, 377), (70, 116, 153)),
            ((597, 377), (33, 144, 225)),
            ((681, 377), (113, 183, 235)),
            ((765, 377), (17, 187, 136)),
            ((550, 414), (91, 55, 160)),
            ((269, 444), (212, 44, 66)),
            ((429, 444), (17, 187, 136)),
            ((565, 444), (55, 92, 191)),
        ]:
            actual = screen.getpixel(point)[:3]
            if max(abs(a - b) for a, b in zip(actual, expected)) > 3:
                raise AssertionError(
                    f"Image or noscript paint at {point} expected {expected}, got {actual}"
                )
    print(
        "PASS  isolated PNG alpha, JPEG, lossless and lossy WebP, GIF, inline SVG and inverted nested sprite crop, gradient layers inside a closed declarative shadow root, invalid image fallback and noscript paint",
        flush=True,
    )
    p.click(895, 649)
    pixel(g, "web-file-active", (361, 233), (7, 109, 66))
    releases = re.findall(r"WEB temporary_kib=(\d+) retained_kib=(\d+)", g.log())
    if ("WEB heap_kib=" in g.log() or releases) and len(releases) < 6:
        raise AssertionError("Expected temporary PNG, JPEG and WebP pools in both page processes")
    if releases:
        print("PASS  image buffers reclaimed before closing the page", releases, flush=True)
    p.click(309, 320)
    g.type_text("42")
    pixel(g, "web-file-input", (361, 233), (36, 100, 190))

    for keys in [
        ("left",),
        ("shift", "left"),
        ("9",),
        ("delete",),
        ("home",),
        ("2",),
        ("home",),
        ("shift", "end"),
        ("x",),
        ("ctrl", "a"),
        ("5",),
        ("z",),
        ("ret",),
    ]:
        g.key(*keys)
        time.sleep(0.12)
    g.key("tab")
    time.sleep(0.8)
    g.capture("web-keyboard-scroll")
    g.key("ret")
    time.sleep(0.4)
    g.key("shift", "tab")
    time.sleep(0.6)
    g.key("esc")
    time.sleep(0.6)
    g.key("home")
    pixel(g, "web-file-edited", (361, 233), (105, 48, 180))
    print(
        "PASS  form caret, selection, deletion, beforeinput, canceled form submission, Shift-Tab and Enter",
        flush=True,
    )
    print(
        "PASS  named grid lines, nested media and state rules, cascade, event, promise, timer, animation frame, typed input and local network denial",
        flush=True,
    )
    print(
        "PASS  deferred ES modules, two imports, import map, top-level await and blocked external modules",
        flush=True,
    )
    next_document(g)
    pixel(g, "web-large-sheet", (361, 233), (26, 117, 93))
    print("PASS  matched a late media rule after 2,500 unrelated CSS selectors", flush=True)
    next_document(g)
    pixel(g, "web-dynamic-off", (291, 260), (169, 33, 36))
    p.click(895, 649)
    pixel(g, "web-dynamic-on", (291, 260), (32, 135, 96))
    pixel(g, "web-dynamic-svg", (967, 233), (55, 92, 191))
    pixel(g, "web-dynamic-color", (951, 217), (120, 56, 164))
    print(
        "PASS  resource integrity, live DOM order, styles, dynamic SVG, source reflection and UTF-8",
        flush=True,
    )
    next_document(g)
    pixel(g, "web-observe-off", (361, 233), (169, 33, 36))
    p.click(895, 649)
    pixel(g, "web-observe-panel", (361, 233), (36, 100, 190))
    g.key("pgdn")
    pixel(g, "web-observe-return", (361, 233), (32, 135, 96))
    print(
        "PASS  measured content and border boxes, nested intersections, Page Down and script scroll",
        flush=True,
    )
    check_labels(g, p)
    check_imports(g, p)
    next_document(g)
    check_workers(g, p)
    check_watchdog(g, p, background_app=False)
    check_watchdog(g, p, background_app=True)

def next_document(g):
    mark = len(g.log())
    g.key("alt", "f4")
    g.wait("focus=Some(Files)", after=mark)
    time.sleep(0.4)
    g.key("down")
    g.key("ret")
    g.wait("WEB frame=1 ", after=mark, timeout=35)

def check_labels(g, p):
    next_document(g)
    for mode in ("styled", "active"):
        if mode == "active":
            mark = len(g.log())
            p.click(895, 649)
            g.wait("WEB frame=1 ", after=mark, timeout=30)
        step = "web-label-" + mode
        pixel(g, step + "-start", (298, 282), (169, 33, 36))
        p.click(254, 188)
        pixel(g, step + "-open", (298, 282), (32, 135, 96))
        p.click(254, 188)
        pixel(g, step + "-closed", (298, 282), (169, 33, 36))
    pixel(g, "web-label-events", (419, 221), (36, 100, 190))
    print("PASS  CSS and scripted label toggles, click, input and change event order", flush=True)

def check_imports(g, p):
    next_document(g)
    pixel(g, "web-import-disabled", (618, 238), (169, 33, 36))
    mark = len(g.log())
    p.click(895, 649)
    g.wait("WEB frame=1 ", after=mark, timeout=30)
    names = ("shared", "bindings", "policy", "valid", "integrity", "accessors")
    for index, name in enumerate(names):
        pixel(g, "web-import-" + name, (618, 238 + 71 * index), (32, 135, 96))
    pixel(g, "web-canvas-fill", (743, 268), (9, 100, 42))
    pixel(g, "web-canvas-copy", (767, 287), (216, 41, 11))
    pixel(g, "web-canvas-clear", (777, 328), (255, 255, 255))
    if "WEB subresource=" in g.log()[mark:]:
        raise AssertionError("A local dynamic import reached the network")
    print(
        "PASS  cached integrity, cyclic modules, live exports, proxy accessors, microtasks and canvas",
        flush=True,
    )

def check_workers(g, p):
    pixel(g, "web-worker-disabled", (618, 238), (169, 33, 36))
    mark = len(g.log())
    p.click(895, 649)
    g.wait("WEB frame=1 ", after=mark, timeout=30)
    for index, name in enumerate(("copy", "realm", "timer", "stop", "guard", "reuse")):
        pixel(g, "web-worker-" + name, (618, 238 + 71 * index), (32, 135, 96))
    if "WEB subresource=" in g.log()[mark:] or "WEB page stopped" in g.log()[mark:]:
        raise AssertionError("A local worker requested a resource or stopped its parent page")
    print(
        "PASS  worker isolation, ordering, message snapshots, timers, memory limits and watchdog",
        flush=True,
    )

def check_watchdog(g, p, *, background_app):
    next_document(g)
    time.sleep(0.6)
    mark = len(g.log())
    p.click(895, 649)
    g.wait("WEB start isolated=true", after=mark)
    if background_app:
        g.key("ctrl", "t")
        g.wait("focus=Some(Terminal)", after=mark, timeout=8)
        g.type_text("hello.exe\n")
        g.wait("APP exit=hello.exe code=0", after=mark, timeout=20)
    g.wait("WEB page stopped", after=mark, timeout=35)
    time.sleep(0.4)
    log = g.log()
    if any(marker in log for marker in ("KERNEL PANIC", "WEB renderer fault", "WEB subresource=")):
        raise AssertionError(log[-1200:])
    if background_app:
        print(
            "PASS  another process ran during a runaway script and the page was stopped", flush=True
        )
    else:
        print("PASS  the page watchdog interrupted an endless timer callback", flush=True)

def preview_page():
    from base64 import b64encode
    from io import BytesIO

    samples = (
        (b"PNG", "PNG", (640, 480), (3, 92, 209, 128)),
        (b"JPEG", "JPEG", (864, 624), (202, 57, 79)),
        (b"Lossy", "WEBP", (800, 432), (33, 144, 225, 160)),
    )
    source = "|".join("&" + key for key in html5)
    value = "|".join(html5.values())
    references = f"const referencesSource={json.dumps(source)},referencesValue={json.dumps(value)};"
    page = PAGE.replace(
        b"window.classicRan = true;", references.encode("ascii") + b"window.classicRan = true;"
    )
    for label, kind, size, color in samples:
        data = BytesIO()
        mode = "RGB" if kind == "JPEG" else "RGBA"
        Image.new(mode, size, color).save(data, format=kind, quality=95)
        url = (
            b"data:image/" + kind.lower().encode("ascii") + b";base64," + b64encode(data.getvalue())
        )
        page = page.replace(b"preview:" + label, url)
    return page

def run():
    with Guest(image=ISO, sound="off") as guest:
        home(guest, Pointer(guest))
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        disk = Path(directory) / "web-test.img"
        files = [
            (b"DEMO    HTM", "Browser test.html", preview_page()),
            (b"LAYOUT  HTM", "Layout test.html", STYLESHEET),
            (b"MUTATE  HTM", "Live styles.html", MUTATION),
            (b"OBSERVE HTM", "Measured elements.html", OBSERVE),
            (b"LABELS  HTM", None, LABELS),
            (b"IMPORTS HTM", None, IMPORTS),
            (b"WORKERS HTM", None, WORKERS),
            (b"DELAY   HTM", None, TIMER_LOOP),
            (b"LOOP    HTM", None, LOOP),
        ]
        prepare(disk, files=files)
        before = image_digest(disk)
        with Guest(image=ISO, sound="off", system=disk) as guest:
            try:
                local(guest, Pointer(guest), len(files))
            except Exception:
                if guest.process.poll() is None:
                    guest.capture("web-local-failure")
                    print(guest.log()[-1250:])
                raise
        if image_digest(disk) != before:
            raise AssertionError("External document volume changed")

if __name__ == "__main__":
    run()
