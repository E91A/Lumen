WORKERS = rb"""<!doctype html><meta charset="utf-8"><title>Worker checks</title>
<style>body{margin:0}div{width:450px;height:71px;background:#a92124}</style>
<div id=copy>Structured messages</div>
<div id=realm>Worker global isolation</div>
<div id=timer>Promise and timer</div>
<div id=stop>Early termination</div>
<div id=guard>Bounded worker execution</div>
<div id=reuse>Clean restart</div>
<script>
const pass=id=>document.getElementById(id).style.background='#208760';
const spawn=(source,name='test')=>{
    const url=URL.createObjectURL(new Blob([source],{type:'text/javascript'}));
    try{return new Worker(url,{name})}finally{URL.revokeObjectURL(url)}
};
globalThis.homeMarker='page';
const cancel=spawn("postMessage('canceled')");
let canceled=true;
cancel.onmessage=()=>canceled=false;
cancel.terminate();
const first=spawn("let denied=0;"+
    "try{eval('1')}catch(e){if(e.name==='EvalError')denied++}"+
    "try{Function('return 1')()}catch(e){if(e.name==='EvalError')denied++}"+
    "self.workerMarker=1;"+
    "const safe=denied===2&&self===globalThis&&name==='test'&&location.protocol==='blob:'&&"+
    "typeof homeMarker==='undefined'&&typeof window==='undefined'&&typeof document==='undefined'&&"+
    "typeof importScripts==='undefined'&&typeof fetch==='undefined'&&typeof __lumen==='undefined'&&"+
    "typeof require==='undefined'&&typeof SharedArrayBuffer==='undefined';"+
    "postMessage({safe});"+
    "addEventListener('message',e=>{const obj=e.data;obj.bytes[1]+=3;"+
    "queueMicrotask(()=>postMessage(obj));"+
    "setTimeout(()=>{postMessage(new TextDecoder().decode(new Uint8Array([79,75])));close()},6)},{once:true});");
first.onmessage=e=>{
    const val=e.data;
    if(val?.safe && typeof workerMarker==='undefined')pass('realm');
    if(val?.cycle===val && val.bytes instanceof Uint8Array && val.bytes[1]===6 &&
       val.map.get(3n)===val.bytes && val.label==='initial' && item.bytes[1]===45)pass('copy');
    if(val==='OK'){
        pass('timer');
        if(canceled)pass('stop');
        first.terminate();
        const runaway=spawn("onmessage=()=>{while(true){}}");
        runaway.onerror=()=>{
            pass('guard');
            const jobs=spawn("let loop=()=>queueMicrotask(loop);loop()");
            jobs.onerror=()=>{
                const large=spawn("new ArrayBuffer(16*1024*1024)");
                large.onerror=()=>{
                    const replies=[];
                    const fresh=spawn("let denied=0;"+
                        "try{postMessage(new Uint8Array(66000))}catch(e){if(e.name==='DataCloneError')denied++}"+
                        "try{postMessage(1,[new ArrayBuffer(1)])}catch(e){if(e.name==='DataCloneError')denied++}"+
                        "if(denied===2)postMessage(typeof workerMarker);"+
                        "onmessage=e=>{postMessage(e.data);if(e.data===3)close()};");
                    fresh.onmessage=e=>{
                        replies.push(e.data);
                        if(replies.join()==='undefined,1,2,3')pass('reuse');
                    };
                    for(let i=1;i<=3;i++)fresh.postMessage(i);
                };
            };
        };
        runaway.postMessage(0);
    }
};
const item={bytes:new Uint8Array([1,3,5]),label:'initial'};
item.cycle=item;
item.map=new Map([[3n,item.bytes]]);
first.postMessage(item);
item.label='changed';
item.bytes[1]=45;
</script>"""

ENCODING = r"""
const exerciseEncoding=()=>{
    const input=('\uFEFFa\u0000c\uD800\uDC00\uDFFFb').repeat(75);
    const expected=input.replace(/\uDFFF/g,'\uFFFD');
    const encoder=new TextEncoder();
    const actual=encoder.encode(input);
    const packed=new Uint8Array(actual.length+12);
    packed.fill(255);
    const dest=packed.subarray(5,5+actual.length);
    const {read,written}=encoder.encodeInto(input,dest);
    if(read!==input.length || written!==actual.length || !actual.every((v,i)=>v===dest[i]))return false;
    const decoder=new TextDecoder('utf-8',{fatal:true});
    if(decoder.decode(dest,{stream:true})!==expected.slice(1)||decoder.decode(dest)!==expected)return false;
    const view=new DataView(packed.buffer,5,actual.length);
    if(decoder.decode(view)!==expected.slice(1))return false;
    if(new TextDecoder('utf-8',{ignoreBOM:true}).decode(view)!==expected)return false;
    const head=decoder.decode(actual.subarray(0,7),{stream:true});
    if(head+decoder.decode(actual.subarray(7))!==expected.slice(1))return false;
    const invalid=actual.slice();
    invalid[3]=0xFF;
    try{decoder.decode(invalid);return false;}catch(error){if(!(error instanceof TypeError))return false;}
    if(new TextDecoder().decode(invalid)!=='\uFFFD'+expected.slice(2))return false;
    return decoder.decode(actual)===expected.slice(1);
};
"""
