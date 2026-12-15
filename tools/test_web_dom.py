import base64
import hashlib
from html.entities import html5
import json
import shutil
import subprocess
import unittest
from xml.etree import ElementTree

from web_engine import ENGINE, SCRIPTS

NODE = shutil.which("node")
DRIVER = r"""
const fs = require('node:fs');
const {createHash} = require('node:crypto');
const vm = require('node:vm');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
async function test(page) {
    const requests = [], vectors=[];
    let frame, report, clock = 10, pending = [], draws = 0, alarm = 0;
    const timeline = [];
    let compilationBlocked=false;
    const context = vm.createContext({Intl:undefined},{codeGeneration:{strings:!page.restricted,wasm:false}});
    const evaluate = source => vm.runInContext(source, context, {timeout: 2000});
    if (page.timing) context.elapse = ms => { clock += ms; };
    const dynamicResults = [], moduleNames=[];
    function invokeImports(parent) {
        for(const target of page.dynamic||[]){
            const index=dynamicResults.push('pending')-1;
            handler.importModule(parent,target).then(
                namespace=>dynamicResults[index]=namespace.url,
                ()=>dynamicResults[index]='rejected'
            );
        }
    }
    context.__lumen = {
        execute(source,name){
            const result=evaluate(source);
            invokeImports(page.fakeParent || name);
            return result;
        },
        namespace(url){
            if(!moduleNames.includes(url))throw new Error('Unverified namespace');
            return {url};
        },
        character(name) {
            return Object.hasOwn(input.references, name) ? input.references[name] : undefined;
        },
        integrity(text, token) {
            const match=/^(sha256|sha384|sha512)-([\w+/_-]+=*)$/.exec(token);
            return !!match && typeof text==='string' && createHash(match[1]).update(text,'utf8').digest('base64')===match[2].replace(/-/g,'+').replace(/_/g,'/');
        },
        dependencies(text){
            if(text!==page.expectedModule)throw new Error('Unverified dependency list');
            return page.imports||[];
        },
        module(name,url,sources,links){
            if(page.expectedImport && (!Object.hasOwn(sources,page.expectedImport)||!Object.values(links[name]).includes(page.expectedImport)))throw new Error('Dependency missing');
            if(!page.expectedModule || sources[name]!==page.expectedModule)throw new Error('Unverified module');
            moduleNames.push(name);
            return evaluate(sources[name]);
        },
        blockCompilation(){compilationBlocked=true;},
        filterStyles: value=>value,
        stage(id) {
            if (id === 20 && page.styleCost) {
                clock += page.styleCost;
                page.styleCost = 0;
            }
        },
        collect() {},
        now: () => clock,
        imageRoom: () => 0,
        image(data,vector) {
            if(page.image&&vector)vectors.push(data);
            return page.image ? (1<<22)|(15<<11)|15:0;
        },
        bounds: id => page.rects?.[id] || page.rect || null,
        schedule(ms) { alarm = ms; },
        draw(text, batch) {
            const data = JSON.parse(text);
            if (batch) {
                pending.push(...data);
                return true;
            }
            frame = data;
            frame.nodes = pending.concat(frame.nodes || []);
            pending = [];
            draws++;
            return true;
        },
        request(text) {
            if (text.startsWith('REPORT ')) report = text.slice(7).split(' ').map(Number);
            else requests.push(text);
            if(page.denied?.includes(text))return false;
            return !!page.stub || !!page.binary || !!page.serve;
        },
    };
    const handler = evaluate(input.engine);
    const header = ['LOAD', 800, 450, 0, page.mode, 'https://example.org/', page.unprotected?0:1, page.mask, page.nonce, page.allowExternal?1:0, page.external?1:0, page.externalImages?1:0];
    handler(header.join('\t') + '\n' + page.html);
    await new Promise(resolve => setImmediate(resolve));
    handler();
    const waiting = !frame;
    if (page.timing) timeline.push([draws, alarm]);
    if (page.timeout) {
        clock += page.timeout;
        handler('TIMER');
        handler();
    }
    const before = (frame?.nodes||[]).flatMap(n => (n.runs || []).map(r => r.text)).join(' ');
    for (const key of page.keys||[]) {
        if (typeof key==='object' && key.click) {
            let node=frame.nodes.flatMap(b=>b.runs||[]).find(r=>r.node&&r.text===key.click);
            if(!node) {
                let box=frame.nodes.find(b=>b.runs?.some(r=>r.text===key.click));
                for(let depth=0;box&&depth<frame.nodes.length;depth++){
                    if(box.node){node=box;break;}
                    const parent=frame.nodes[box.parent];
                    if(!parent||parent===box)break;
                    box=parent;
                }
            }
            if(!node)throw new Error('Missing click target '+key.click);
            handler('CLICK\t'+node.node);
        } else handler('KEY\t0\n'+key);
        await new Promise(resolve=>setImmediate(resolve));
        handler();
    }
    for (const step of page.steps||[]) {
        if(step.rect)page.rect=step.rect;
        if(step.advance)clock+=step.advance;
        handler(step.event||'TIMER');
        await new Promise(resolve=>setImmediate(resolve));
        handler();
        if (page.timing) timeline.push([draws, alarm]);
    }
    const first=frame?.title;
    const frames=[];
    if(page.serve){
        for(let ticket=1;ticket<=requests.length && ticket<=48;ticket++){
            if (page.advance)clock+=page.advance;
            const item=requests[ticket-1];
            if (page.denied?.includes(item))continue;
            const response=page.serve[item]??(item.startsWith("SCRIPT ")?"void 0":"body{margin:0}");
            handler('RESOURCE\t'+ticket+'\t1\n'+response);
            await new Promise(resolve=>setImmediate(resolve));
            handler();
            frames.push(draws);
            if(ticket===page.tickAfter){
                clock+=400;handler("TIMER");handler();
            }
            if(ticket===page.resizeAfter){
                handler("RESIZE\t720\t405\t0");handler();
            }
        }
    }
    if(page.binary && requests.length===1){
        const body=Number.isSafeInteger(page.binarySize)
            ?evaluate('new ArrayBuffer('+page.binarySize+')')
            :evaluate('new Uint8Array([255,216,255,1,0,9]).buffer');
        handler('BINARY\t1\t'+page.binary+(page.fresh?'\t'+page.fresh+'\t5':''),body);
        await new Promise(resolve=>setImmediate(resolve));
        handler();
    }
    if(page.stub && requests.length===1){
        handler('RESOURCE\t1\t1\n'+page.stub);
        await new Promise(resolve=>setImmediate(resolve));
        handler();
    }
    const text = frame.nodes.flatMap(n => (n.runs || []).map(r => r.text)).join(' ');
    const boxes = frame.nodes.filter(n=> n.css?.size).map(n=>n.css.size);
    const implicit = frame.nodes.filter(n=>n.css?.implicit).map(n=>n.css.implicit);
    const grids = frame.nodes.filter(n => n.css?.columns).map(n => n.css.columns);
    const rows = frame.nodes.filter(n => n.runs?.length).map(n => [n.align,n.runs.map(r=>r.text).join(''),n.runs.map(r=>r.url||'')]);
    const anchored = frame.anchor == null ? null : frame.nodes[frame.anchor]?.runs?.map(r=>r.text).join('');
    const cells = frame.nodes.filter(n=>n.css?.row&&n.css.column).map(n=>[(n.runs||[]).map(r=>r.text).join('').trim(),n.css.row,n.css.column,n.css.padding,n.background]);
    const masks=frame.nodes.filter(n=>n.textures?.[0]?.mask).map(n=>[n.textures[0].mask,n.textures[0].fit,n.textures[0].repeat,n.background]);
    const textures=frame.nodes.filter(n=>n.textures).map(n=>n.textures);
    const groups=frame.nodes.filter(n=>n.css?.display==='flex').map(n=>[n.css.direction,n.css.wrap,n.css.gap]);
    const decorated=frame.nodes.flatMap(n=>n.runs||[]).filter(s=>s.background||s.left||s.right).map(s=>[s.text,s.left,s.right,s.background,s.radius]);
    const tints=frame.nodes.filter(n=>n.picture).map(n=>n.tint??null);
    const paints=frame.nodes.filter(n=>n.runs?.length).map(n=>[n.runs[0].color,n.background??0]);
    const gradients=frame.nodes.filter(n=>n.gradients).map(n=>n.gradients);
    const placements=frame.nodes.filter(n=>n.placement).map(n=>n.placement);
    const ranks=frame.nodes.filter(n=>n.stack!==undefined).map(n=>n.stack);
    const rings=frame.nodes.filter(n=>n.ring).length;
    return {dynamicResults, moduleNames, rings, compilationBlocked, text, groups, rows, decorated, cells, masks, textures, vectors, tints, paints, gradients, placements, ranks, anchored, waiting, draws, frames, timeline, partial: !!frame.partial, before, first, report, requests, boxes, grids, implicit, title: frame.title, password:!!frame.password, nodes:frame.nodes.length};
}
Promise.all(input.pages.map(test)).then(data => process.stdout.write(JSON.stringify(data)));
"""

PROTECTED = r"""
<!doctype html>
<title>Protected page</title>
<div id=grade>Start</div>
<script>window.denied=true</script>
<script nonce="other">window.denied=true</script>
<script nonce="abc123xy" Nonce="other">window.denied=true</script>
<script nonce="abc123xy" title="&lt;link rel">window.denied=true</script>
<script nonce="abc123xy">
const tag=document.currentScript;
const grade=document.getElementById('grade');
const correct=tag.nonce;
window.bits=[];
const add=(mode,key,letter)=>{
   const n=document.createElement('script');
   if(mode==='attr'||mode==='remove')n.setAttribute('nonce',key);
   if(mode==='remove')n.removeAttribute('nonce');
   if(mode==='idl'||mode==='inline'||mode==='clone'||mode==='markup'||mode==='network')n.nonce=key;
   if(mode==='markup')n.setAttribute('data-next','<StYle>');
   const action='window.bits.push("'+letter+'")';
   if(mode==='inline')n.text=action;
   else if(mode==='network')n.src='https://example.org/blocked.js';
   else n.src='data:text/javascript;charset=utf-8,'+encodeURIComponent(action);
   const item=mode==='clone'?n.cloneNode():n;
   document.head.append(item);
   if(item.getAttribute('nonce'))window.denied=true;
};
if(correct!=='abc123xy'||tag.getAttribute('nonce')!=='')window.denied=true;
add('attr',correct,'A');
add('idl',correct,'B');
add('idl','abc123xY','N');
add('none',null,'N');
add('remove',correct,'N');
add('markup',correct,'N');
add('clone',correct,'C');
add('inline',correct,'D');
add('inline','other','N');
add('network',correct,'N');
window.addEventListener('load',()=>{
   grade.textContent=window.denied?'denied':bits.slice().sort().join('');
});
</script>
"""

def evaluate(pages):
    engine = "\n".join(
        (ENGINE / "web" / f"{name}.js").read_text(encoding="utf-8") for name in SCRIPTS
    )
    response = subprocess.run(
        [NODE, "-e", DRIVER],
        input=json.dumps({"engine": engine, "pages": pages, "references": html5}).encode(),
        capture_output=True,
        timeout=15,
    )
    if response.returncode:
        raise AssertionError(response.stderr.decode(errors="replace")[-1200:])
    return json.loads(response.stdout)

@unittest.skipUnless(NODE, "Node is required for JavaScript policy tests")
class DocumentPolicy(unittest.TestCase):
    def check_script(self, html, mask=66):
        page = dict(mode="ACTIVE", mask=mask, nonce="", html=html)
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["report"][:5], [1, 0, 0, 0, 0])
        self.assertEqual(result["title"], "Passed", result)

    def test_character_references_decode_by_context_and_preserve_unknown_names(self):
        self.check_script(
            r"""
            <p id="letters" data-ref="&notit; &amp=b &amp+c &eacute;&Eacute; &Afr;">
              &oplus;&ominus; &NotEqualTilde; &unknown; &constructor; &notit; &notin; &amp&amp;
            </p>
            <script>
            const sample = document.getElementById('letters');
            if (sample.textContent.trim() === '⊕⊖ ≂\u0338 &unknown; &constructor; ¬it; ∉ &&' &&
                sample.getAttribute('data-ref') === '&notit; &amp=b &+c éÉ 𝔄')
                document.title = 'Passed';
            </script>
            """
        )

    def test_numeric_character_references_follow_html_replacement_rules(self):
        self.check_script(
            """
            <p id="sample">&#0;&#xD800;&#1114112; &#x80;&#159; &#X1F642 &#66 &#xzz; &amp;copy;</p>
            <script>
            if (document.getElementById('sample').textContent === '��� €Ÿ 🙂 B &#xzz; &copy;')
                document.title = 'Passed';
            </script>
            """
        )

    def test_removing_focused_button_does_not_outline_the_whole_page(self):
        html = """
        <button>Remove</button><button>Next</button><p>Remain</p>
        <script>
        const button = document.querySelector("button");
        button.onclick = () => button.remove();
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        keys = ["Tab", "Enter", "Tab"]
        before, removed, after = evaluate([dict(case, keys=keys[:i]) for i in [1, 2, 3]])
        self.assertIn("Remove", before["text"])
        self.assertNotIn("Remove", removed["text"])
        self.assertEqual([before["rings"], removed["rings"], after["rings"]], [1, 0, 1])

    def test_labels_toggle_css_with_or_without_script(self):
        html = """
        <style>
        #toggle,nav{display:none}
        #toggle:checked ~ nav{display:block}
        </style>
        <input type=checkbox id=toggle>
        <label for=toggle><span>Menu</span></label>
        <nav>Chapters</nav>"""
        for mode in ("ACTIVE", "STYLED"):
            case = dict(mode=mode, mask=66, nonce="", html=html)
            click = {"click": "Menu"}
            opened, closed = evaluate([dict(case, keys=[click]), dict(case, keys=[click, click])])
            self.assertNotIn("Chapters", opened["before"])
            self.assertIn("Chapters", opened["text"])
            self.assertNotIn("Chapters", closed["text"])
            self.assertEqual(opened["requests"], [])

    def test_wrapped_label_focus_and_checkbox_event_order(self):
        html = """
        <label>Pick<input id=feature type=checkbox></label>
        <input id=field type=search><label for=field>Query</label>
        <output></output>
        <script>
        const box=document.getElementById('feature');
        const field=document.getElementById('field');
        const events=[];
        box.indeterminate=true;
        for(const kind of ['click','input','change'])box.addEventListener(kind,()=>{
            if(box.checked&&!box.indeterminate)events.push(kind);
        });
        field.oninput=()=>{
            if(events.join(',')==='click,input,change'&&document.activeElement===field)
                document.querySelector('output').textContent='Ready '+field.value;
        };
        </script>"""
        result = evaluate(
            [
                dict(
                    mode="ACTIVE",
                    mask=66,
                    nonce="",
                    html=html,
                    keys=[{"click": "Pick"}, {"click": "Query"}, "h", "i"],
                )
            ]
        )[0]
        self.assertIn("Ready hi", result["text"])
        self.assertEqual(result["requests"], [])

    def test_canceled_checkbox_and_label_activation_restores_state(self):
        self.check_script("""
        <label for=x>Toggle</label><input id=x type=checkbox>
        <script>
        const label=document.querySelector('label'), box=label.control;
        box.indeterminate=true;
        let calls=0,events=0;
        box.oninput=box.onchange=()=>events++;
        box.onclick=event=>{
            box.click();
            calls+=box.checked&&!box.indeterminate?1:100;
            event.preventDefault();
        };
        label.click();
        label.onclick=event=>event.preventDefault();
        label.click();
        if(calls===1&&!events&&!box.checked&&box.indeterminate)document.title='Passed';
        </script>""")

    def test_labels_resolve_in_the_same_tree_and_skip_hidden_controls(self):
        self.check_script("""
        <input id=x type=checkbox><div id=host></div>
        <div id=duplicate></div><input id=duplicate type=checkbox>
        <label for=duplicate id=a>Ignore</label>
        <label id=b><input type=hidden><input type=checkbox></label>
        <script>
        const root=document.getElementById('host').attachShadow({mode:'closed'});
        root.innerHTML='<label for=x>Pick</label><input id=x type=checkbox>';
        const label=root.querySelector('label'), box=root.querySelector('input');
        const outer=document.getElementById('x'), wrapped=document.getElementById('b');
        label.click();
        wrapped.click();
        if(!document.getElementById('a').control&&label.control===box&&box.checked&&
            !outer.checked&&wrapped.control.checked)document.title='Passed';
        </script>""")

    def test_radio_activation_is_scoped_and_reversible(self):
        self.check_script("""
        <form><input type=radio name=group id=one checked>
        <input type=radio name=group id=two></form>
        <form><input type=radio name=group id=three checked></form>
        <script>
        const [one,two,three]=document.querySelectorAll('input');
        let changes=0,observed=false;
        two.onchange=()=>changes++;
        two.onclick=event=>{
            observed=!one.checked&&two.checked&&three.checked;
            event.preventDefault();
        };
        two.click();
        const restored=one.checked&&!two.checked&&changes===0;
        two.onclick=null;
        two.click();
        two.click();
        if(observed&&restored&&changes===1&&!one.checked&&two.checked&&three.checked)
            document.title='Passed';
        </script>""")

    def test_labels_do_not_submit_search_forms_or_accept_private_input(self):
        html = """
        <form action=/find><input type=search name=q value=abc>
        <label for=go>Search</label><button id=go>Go</button></form>
        <label for=p>Private</label><input id=p type=password>
        <fieldset disabled><input id=c type=checkbox></fieldset>
        <label for=c>Disabled</label><div></div>
        <script>
        const box=document.getElementById('c'), field=document.getElementById('p');
        box.onchange=field.onfocus=()=>document.title='Unexpected';
        </script>"""
        result = evaluate(
            [
                dict(
                    mode="ACTIVE",
                    mask=66,
                    nonce="",
                    html=html,
                    keys=[{"click": "Search"}, {"click": "Disabled"}, {"click": "Private"}, "a"],
                )
            ]
        )[0]
        self.assertEqual(result["requests"], [])
        self.assertNotEqual(result["title"], "Unexpected")
        self.assertTrue(result["password"])

    def test_control_labels_follow_reassociation_without_crossing_a_shadow_root(self):
        self.check_script("""
        <label id=first for=q>Outside</label>
        <label id=inside><input type=hidden><input id=q></label>
        <div id=host></div>
        <script>
        const q=document.getElementById('q');
        const root=document.getElementById('host').attachShadow({mode:'open'});
        root.innerHTML='<label for=q>Other</label><input id=q>';
        const list=q.labels;
        const initial=list instanceof NodeList&&list.length===2&&list.item(0).id==='first'&&
            list[1].id==='inside'&&root.querySelector('input').labels.length===1;
        list[0].htmlFor='other';
        if(initial&&q.labels===list&&list.length===1&&list[0].id==='inside'&&
           document.querySelector('input[type=hidden]').labels===null) document.title='Passed';
        </script>""")

    def test_fieldset_disables_controls_except_for_the_first_legend(self):
        self.check_script("""
        <fieldset disabled><legend><input id=a type=checkbox></legend>
        <input id=b type=checkbox><legend><input id=c type=checkbox></legend></fieldset>
        <script>
        const [a,b,c]=document.querySelectorAll('input');
        for (const field of [a,b,c]) field.click();
        if(a.checked&&!b.checked&&!c.checked&&a.matches(':enabled')&&
           b.matches(':disabled')&&c.matches(':disabled'))document.title='Passed';
        </script>""")

    def test_keyboard_activates_click_links_with_no_navigation_target(self):
        html = """
        <title>Waiting</title><ul>
        <li><a>Label</a></li><li><a tabindex="-1">Skipped</a></li>
        <li><a data-id="chapter">Read</a></li></ul><article>Draft</article>
        <script>
        for(const a of document.querySelectorAll('ul a[tabindex],ul a[data-id]')){
            a.onclick=async event=>{
                event.preventDefault();
                const path=event.target.dataset.id;
                const response=await fetch(new Request(path+'.txt'));
                document.querySelector('article').innerText=await response.text();
            };
        }
        </script>"""
        case = dict(mode="ACTIVE", mask=320, nonce="", html=html, stub="Finished")
        click, keyboard = evaluate(
            [dict(case, keys=[{"click": "Read"}]), dict(case, keys=["Tab", "Enter"])]
        )
        for page in [click, keyboard]:
            self.assertEqual(page["requests"], ["FETCH https://example.org/chapter.txt"], page)
            self.assertIn("Finished", page["text"])

    def test_inner_text_separates_lines_without_parsing_markup(self):
        self.check_script(
            r"""
        <title>Waiting</title><article>Draft</article><script>
        const box=document.querySelector('article');
        box.innerText='First\r\n\r<x>\nNext\n';
        if(box.querySelectorAll('br').length===4&&box.textContent==='First<x>Next'&&
           box.innerText==='First\n\n<x>\nNext\n'&&!box.querySelector('x'))document.title='Passed';
        </script>""",
            mask=64,
        )

    def test_fresh_binary_response_is_shared_only_while_an_object_url_holds_it(self):
        html = """
        <title>Waiting</title><p>Checks</p><script>
        (async()=>{
            const first=await fetch('a.png');
            const a=URL.createObjectURL(await first.blob());
            const response=await fetch('a.png#part');
            if(response.headers.get('age')!=='5')return;
            const b=URL.createObjectURL(await response.blob());
            if(a===b)return;
            URL.revokeObjectURL(a);
            const bytes=await (await fetch('a.png')).bytes();
            if(bytes[5]!==9)return;
            document.title='Fresh';
            URL.revokeObjectURL(b);
            await fetch('a.png');
            document.title='Incorrect';
        })();
        </script>"""
        case = dict(mode="ACTIVE", mask=330, nonce="", html=html, binary="image/png")
        hit, expired, unknown, invalid = evaluate(
            [dict(case, fresh=9010), dict(case, fresh=9), case, dict(case, fresh=40000)]
        )
        self.assertEqual(hit["title"], "Fresh", hit)
        for page in [expired, unknown, invalid]:
            self.assertEqual(page["title"], "Waiting", page)
        for page in [hit, expired, unknown, invalid]:
            self.assertEqual(page["requests"], ["FETCH https://example.org/a.png"] * 2, page)

    def test_reload_and_no_store_always_require_a_new_request(self):
        html = """
        <title>Waiting</title><p>Checks</p><script>
        (async()=>{
            const first=await fetch('a.jpg',FIRST);
            const a=URL.createObjectURL(await first.blob());
            await fetch('a.jpg',NEXT);
            document.title='Incorrect';
        })();
        </script>"""
        case = dict(mode="ACTIVE", mask=330, nonce="", binary="image/jpeg", fresh=30000)
        results = evaluate(
            [
                dict(case, html=html.replace("FIRST", first).replace("NEXT", next_mode))
                for first, next_mode in [
                    ("{cache:'no-store'}", "{}"),
                    ("{}", "{cache:'no-cache'}"),
                    ("{}", "{cache:'reload'}"),
                    ("{}", "{cache:'no-store'}"),
                ]
            ]
        )
        for page in results:
            self.assertEqual(page["title"], "Waiting", page)
            self.assertEqual(page["requests"], ["FETCH https://example.org/a.jpg"] * 2, page)

    def test_repeated_object_urls_share_the_byte_budget_until_the_last_revocation(self):
        self.check_script(
            """
        <title>Waiting</title><p>Checks</p><script>
        const block=new Uint8Array(256*1024);
        const first=new Blob([block]);
        const a=URL.createObjectURL(first), b=URL.createObjectURL(first);
        const c=URL.createObjectURL(new Blob([block]));
        URL.revokeObjectURL(a);
        let full=false;
        try{URL.createObjectURL(new Blob(['x']))}catch(e){full=e.name==='QuotaExceededError'}
        URL.revokeObjectURL(b);
        const d=URL.createObjectURL(new Blob([block]));
        if(full&&a!==b&&c!==d)document.title='Passed';
        </script>""",
            mask=64,
        )

    def test_request_clone_and_text_response(self):
        html = """
        <title>Waiting</title><article>Draft</article><script>
        (async()=>{
            const original=new Request('./sub/../first.txt#x',{credentials:'omit'});
            const copy=original.clone();
            if(copy.method!=='GET'||copy.credentials!=='omit'||copy.url!=='https://example.org/first.txt#x')return;
            original.headers.set('X-local','old');
            if(copy.headers.has('x-local'))return;
            const response=await fetch(copy);
            if(!response.ok||response.url!=='https://example.org/first.txt')return;
            const duplicate=response.clone();
            try{duplicate.headers.set('a','b');return}catch{}
            if(!duplicate.headers.get('Content-Type').startsWith('text/plain'))return;
            document.querySelector('article').innerText=await duplicate.text();
            if(await response.text()==='Ready')document.title='Passed';
        })();
        </script>"""
        result = evaluate([dict(mode="ACTIVE", mask=320, nonce="", html=html, stub="Ready")])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertIn("Ready", result["text"])
        self.assertEqual(result["requests"], ["FETCH https://example.org/first.txt"])

    def test_request_restrictions_and_cancellation(self):
        html = """
        <title>Waiting</title><p>Checks</p><script>
        (async()=>{
            let failures=0;
            const target=new Request('/protected');
            for(const init of [{method:'POST'},{credentials:'include'},{body:'x'},{headers:{'X-test':'x'}},{signal:AbortSignal.abort()}]){
                try{await fetch(target,init)}catch{failures++}
            }
            try{await fetch(new Request('https://different.example.org/missing'))}catch{failures++}
            const first=new AbortController(),second=new AbortController();
            const r1=fetch('one',{signal:first.signal}).catch(error=>error);
            const r2=fetch(new Request('two',{signal:second.signal})).catch(error=>error);
            const r3=fetch('three');
            first.abort('one');
            second.abort('two');
            if(failures===6&&(await r1)==='one'&&(await r2)==='two'&&await (await r3).text()==='done')document.title='Passed';
        })();
        </script>"""
        page = evaluate(
            [
                dict(
                    mode="ACTIVE",
                    mask=320,
                    nonce="",
                    html=html,
                    serve={"FETCH https://example.org/three": "done"},
                )
            ]
        )[0]
        self.assertEqual(page["title"], "Passed", page)
        self.assertEqual(
            page["requests"], ["FETCH https://example.org/one", "FETCH https://example.org/three"]
        )

    def test_script_headers_validate_and_preserve_local_entries(self):
        self.check_script(
            r"""
        <title>Waiting</title><p>Headers</p><script>
        const headers=new Headers([['x-A','  one'],['X-a','two '],['A','three']]);
        let count=0;
        for(const [key,value] of [['a','ok\nno'],[':x','x'],['k','x'.repeat(8193)],['bad key','x']]){
            try{headers.set(key,value)}catch{count++}
        }
        const keys=Array.from(headers.keys()).join(',');
        const response=new Response('body',{headers});
        headers.delete('X-A');
        if(count===4&&keys==='a,x-a'&&response.headers.get('X-A')==='one, two'&&!headers.has('x-a'))document.title='Passed';
        </script>""",
            mask=64,
        )

    def test_image_fetch_returns_original_bytes_and_revokes_document_urls(self):
        html = """
        <title>Waiting</title><link rel=stylesheet href=""><p>Image</p><img src="">
        <script>
        (async()=>{
            const img=document.querySelector('img');
            try{
                const reply=await fetch('flowers.jpg');
                const clone=reply.clone();
                const data=await reply.blob();
                if(!reply.ok||!reply.bodyUsed||data.size!==6||data.type!=='image/jpeg'||clone.bodyUsed) return;
                const bytes=await clone.bytes();
                if(bytes[4]!==0||bytes[5]!==9)return;
                try{await reply.text();return}catch{}
                const url=URL.createObjectURL(data);
                if(new URL(url).protocol!=='blob:')return;
                img.src=url;
                if(!img.naturalWidth){document.title='Restricted';return}
                const loop=await (await fetch(url)).arrayBuffer();
                if(loop.byteLength!==6)return;
                URL.revokeObjectURL(url);
                try{await fetch(url);return}catch{}
                const copy=document.createElement('img');
                document.body.appendChild(copy);
                copy.src=url;
                if(!copy.naturalWidth&&img.naturalWidth)document.title='Passed';
            }catch(e){document.title='Rejected'}
        })();
        </script>"""
        case = dict(mode="ACTIVE", mask=330, nonce="", html=html, image=True, binary="image/jpeg")
        ok, blocked, bad = evaluate(
            [dict(case, unprotected=True), case, dict(case, binary="text/html")]
        )
        self.assertEqual(ok["title"], "Passed", ok)
        self.assertEqual(blocked["title"], "Restricted", blocked)
        self.assertEqual(bad["title"], "Rejected", bad)
        for page in [ok, blocked, bad]:
            self.assertEqual(page["requests"], ["FETCH https://example.org/flowers.jpg"])

    def test_deny_cross_origin_fetch_and_confine_object_urls(self):
        self.check_script(
            """
        <title>Waiting</title><p>Results</p><script>
        (async()=>{
            const list=[];
            for(let i=0;i<32;i++)list.push(URL.createObjectURL(new Blob(['x'])));
            let blocked=0;
            try{URL.createObjectURL(new Blob())}catch(e){if(e.name==='QuotaExceededError')blocked++}
            URL.revokeObjectURL(list.pop());
            const next=URL.createObjectURL(new Blob());
            try{await fetch(next)}catch{blocked++}
            try{history.pushState(null,'',next)}catch{blocked++}
            try{await fetch('https://different.example.org/b.jpg')}catch{blocked++}
            const reply=new Response(new Uint8Array([68,97,116,97]));
            const text=await reply.clone().text();
            if(blocked===4&&text==='Data'&&(await reply.arrayBuffer()).byteLength===4)document.title='Passed';
        })();
        </script>""",
            mask=330,
        )

    def test_in_memory_blobs_and_named_form_values(self):
        self.check_script(r"""
        <title>Waiting</title><p>Blob</p><script>
        (async()=>{
            const source=new Uint8Array([0,72,105,6]);
            const blob=new Blob([source.subarray(1,3),'!\r\n','\u00e0'],{type:'Text/Plain',endings:'native'});
            source.fill(0);
            const bytes=await blob.bytes();
            bytes.fill(0);
            const form=new FormData();
            form.append('a',blob);
            form.append('a',blob,'welcome.txt');
            const [plain,file]=form.getAll('a');
            const other=new File([blob.slice(-2)],'note.txt',{lastModified:82});
            form.set('a',other);
            history.replaceState({file:other},'');
            const copy=history.state.file;
            if(blob.size===6&&blob.type==='text/plain'&&plain.name==='blob'&&
               file instanceof File&&file.name==='welcome.txt'&&await file.text()==='Hi!\n\u00e0'&&
               new Uint8Array(await blob.slice(0,2).arrayBuffer())[1]===105&&
               new Blob([],{type:'image\nbad'}).type===''&&
               form.get('a')===other&&form.getAll('a').length===1&&copy!==other&&
               copy instanceof File&&copy.name==='note.txt'&&copy.lastModified===82&&await copy.text()==='\u00e0')
               document.title='Passed';
        })();
        </script>
        """)

    def test_blob_limits_precede_allocation(self):
        self.check_script("""
        <title>Waiting</title><p>Limits</p><script>
        let count=0;
        for(const parts of [[new Uint8Array(262145)],Array(1025).fill('a')]){
            try{new Blob(parts);}catch(e){if(e instanceof RangeError)count++;}
        }
        try{history.pushState(new Blob(['x'.repeat(32768)]),'');}catch(e){if(e.code===22)count++;}
        if(count===3&&history.length===1)document.title='Passed';
        </script>
        """)

    def test_page_scoped_storage_is_separate_and_bounded(self):
        self.check_script("""
        <title>Waiting</title><p>Storage</p><script>
        const local=window.localStorage, session=window.sessionStorage;
        if(local.length!==0 || session.length!==0 || !(local instanceof Storage))throw Error();
        local.a=4;
        local.setItem('b',null);
        local.setItem('__proto__','safe');
        local.setItem('length','seven');
        session.a='other';
        if(local.a!=='4'||local.b!=='null'||local.length!==4||session.a!=='other'||
           Object.keys(local).join(',')!=='a,b'||local.key(1)!=='b'||local.key(4)!==null||
           local.getItem('__proto__')!=='safe'||local.getItem('length')!=='seven')throw Error();
        delete local.a;
        local.removeItem('b');
        local.clear();
        local.setItem('k','x'.repeat(8191));
        let errors=0;
        try{local.setItem('k','x'.repeat(8192));}catch(e){if(e.name==='QuotaExceededError')errors++;}
        if(local.k.length!==8191 || session.a!=='other')throw Error();
        local.setItem('k',42);
        for(let i=0;i<127;i++)local[i]=i;
        try{local.x='extra';}catch(e){if(e.code===22)errors++;}
        if(errors===2&&local.k==='42'&&local.length===128&&local.getItem('x')===null)
           document.title='Passed';
        </script>
        """)

    def test_reloading_a_page_does_not_restore_storage(self):
        page = dict(
            mode="ACTIVE",
            mask=66,
            nonce="",
            html="""
        <p>Local</p><script>
        document.title=localStorage.getItem('visit')||'Empty';
        localStorage.setItem('visit','Saved');
        </script>
        """,
        )
        self.assertEqual([p["title"] for p in evaluate([page, page])], ["Empty", "Empty"])

    def test_history_state_and_origin(self):
        self.check_script("""
        <title>Waiting</title><p>History</p><script>
        const link=document.createElement('a');
        link.href='next';
        const first=link.href;
        const state={a:[{name:'a'}],date:new Date(82),raw:new Uint8Array([5,4])};
        state.copy=state;
        const failed=[];
        for (const [value,url] of [[0,'//other.org/x'],[0,'data:text/plain,x'],[document,'/b'],['X'.repeat(20000),'/b']]){
            try{history.pushState(value,'',url);}catch(error){failed.push(error.name);}
        }
        history.scrollRestoration='manual';
        history.replaceState({idx:0},'', '/new/one');
        history.pushState(state,'','?two=2#tags');
        state.raw[0]=6;
        state.a[0].name='b';
        const s=history.state;
        if(history instanceof History&&history.length===2&&history.scrollRestoration==='manual'&&
           s.copy===s&&s.date.getTime()===82&&s.raw[0]===5&&s.a[0].name==='a'&&
           failed.join(' ')==='SecurityError SecurityError DataCloneError QuotaExceededError'&&
           first==='https://example.org/next'&&link.href==='https://example.org/new/next'&&
           document.URL==='https://example.org/new/one?two=2#tags'&&location.href===document.URL)
           document.title='Passed';
        </script>
        """)

    def test_history_traversal_is_local(self):
        html = """
        <title>Waiting</title><p>History</p><script>
        history.replaceState({x:1},'','/initial');
        history.state.x=6;
        history.pushState({x:3},'','#next');
        let previous=0;
        window.addEventListener('popstate',e=>{previous=e.state.x});
        window.addEventListener('hashchange',e=>{
            if(previous===1&&history.state.x===1&&e.oldURL.endsWith('#next')&&
               e.newURL===document.URL&&location.pathname==='/initial'&&location.hash==='')
               document.title='Passed';
        });
        history.back();
        </script>
        """
        result = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html, timeout=10)])[0]
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["title"], "Passed", result)

    def test_styles_and_dynamic_scripts_get_priority_over_queued_images(self):
        images = "".join(f'<img src="/photo{i}.png">' for i in range(12))
        scripts = "".join(f'<script src="/app{i}.js"></script>' for i in range(11))
        html = (
            "<title>Starting</title><p>Document</p>"
            + images
            + '<link rel="stylesheet" href="/page.css">'
            + scripts
        )
        dynamic = "const moduleNode=document.createElement('script');moduleNode.src='/more.js';document.head.append(moduleNode);"
        serve = {
            "SCRIPT https://example.org/app9.js": dynamic,
            "SCRIPT https://example.org/more.js": "document.title='Loaded'",
        }
        page = dict(html=html, mode="ACTIVE", mask=43, nonce="", serve=serve)
        r = evaluate([page])[0]
        self.assertEqual(len(r["requests"]), 24)
        self.assertEqual(r["requests"][0], "CSS https://example.org/page.css")
        self.assertEqual(r["requests"][1], "SCRIPT https://example.org/app0.js")
        self.assertIn("SCRIPT https://example.org/more.js", r["requests"][:14])
        self.assertNotIn("IMAGE https://example.org/photo11.png", r["requests"])
        self.assertEqual(r["title"], "Loaded", r)

    def test_filtered_requests_leave_room_for_permitted_styles_and_scripts(self):
        blocked = "SCRIPT https://example.org/analytics.js"
        final = "SCRIPT https://example.org/main.js"
        html = (
            "<p>Ready</p><script src=/analytics.js></script>"
            + "".join(f"<script src=/part{i}.js></script>" for i in range(23))
            + "<script src=/main.js></script><script src=/extra.js></script>"
        )
        case = dict(
            mode="ACTIVE",
            mask=43,
            nonce="",
            html=html,
            serve={final: "document.title='Complete'"},
            denied=[blocked],
        )
        page = evaluate([case])[0]
        self.assertEqual(len(page["requests"]), 25)
        self.assertEqual(page["requests"][0], blocked)
        self.assertEqual(page["requests"][-1], final)
        self.assertEqual(page["title"], "Complete")

    def test_rejected_resources_still_have_a_hard_limit(self):
        items = [f"/t{i}.js" for i in range(53)]
        html = "<p>Ready</p>" + "".join(f"<script src={q}></script>" for q in items)
        case = dict(
            mode="ACTIVE",
            mask=43,
            nonce="",
            html=html,
            serve={},
            denied=["SCRIPT https://example.org" + q for q in items],
        )
        page = evaluate([case])[0]
        self.assertEqual(len(page["requests"]), 48)

    def test_dynamic_compilation_uses_its_own_policy_bit(self):
        html = """<title>Missing script</title><p>Visible</p>
        <script nonce="allowed">
        try {
            if(eval('7*6')===42)document.title='Allowed';
        } catch(error) {
            if(error instanceof EvalError)document.title='Restricted';
        }
        </script>"""
        case = dict(mode="ACTIVE", mask=2, nonce="allowed", html=html)
        locked, permitted, ordinary, no_script = evaluate(
            [
                dict(case, restricted=True),
                dict(case, mask=514),
                dict(case, unprotected=True),
                dict(case, nonce="", mask=514),
            ]
        )
        self.assertTrue(locked["compilationBlocked"])
        self.assertEqual(locked["title"], "Restricted")
        for page in [permitted, ordinary]:
            self.assertFalse(page["compilationBlocked"])
            self.assertEqual(page["title"], "Allowed")
        self.assertEqual(no_script["title"], "Missing script")

    def test_computational_urls_and_live_search_parameters(self):
        self.check_script("""
        <title>Waiting</title><p>URL test</p><script>
        (async()=>{
            const a=new URL('/hello?z=2#top','http://n:80');
            const b=new URL('https://Example.org:443/path');
            const params=a.searchParams;
            params.append('z','3');
            params.set('x','a b');
            params.delete('z','2');
            params.sort();
            if(a.href!=='http://n/hello?x=a+b&z=3#top'||a.search!=='?x=a+b&z=3')return;
            if(!params.has('x','a b')||params.has('z','2')||b.origin!==location.origin)return;
            a.search='?m=key value';
            if(params!==a.searchParams||params.get('m')!=='key value'||a.href!=='http://n/hello?m=key%20value#top')return;
            a.href='https://example.org/doc?q=ok';
            if(params.get('q')!=='ok'||params.has('m'))return;
            const before=location.href;
            location.searchParams.set('s','new');
            if(location.href!==before||URL.canParse('https://u:pw@example.org'))return;
            try{await fetch('http://example.org/')}catch{document.title='Passed'}
        })()
        </script>
        """)

    def test_intersections_follow_scroll_and_only_report_crossings(self):
        html = """
        <title>Waiting</title><article>Intersections</article>
        <script>
        const box=document.querySelector('article');
        const entries=[];
        const watcher=new IntersectionObserver((records,self)=>{
            const x=records[0];
            if(self!==watcher||records.length!==1||x.target!==box||!(x instanceof IntersectionObserverEntry))return;
            entries.push([x.isIntersecting,x.intersectionRatio,x.boundingClientRect.top]);
            if(entries.length===3&&JSON.stringify(entries)==='[[false,0,480],[true,0.2,430],[true,0.6,390]]'){
                watcher.unobserve(box);
                document.title='Passed';
            }else if(entries.length>3)document.title='Unexpected';
        },{threshold:[1,.5,0]});
        watcher.observe(box);
        watcher.observe(box);
        </script>
        """
        steps = [dict(advance=10)]
        for y in (50, 55, 90, 200):
            steps.extend([dict(event=f"SCROLL\t0\t{y}"), dict(advance=10)])
        page = dict(
            html=html, mode="ACTIVE", mask=66, nonce="", rect=[25, 480, 100, 100], steps=steps
        )
        r = evaluate([page])[0]
        self.assertEqual(r["title"], "Passed", r)

    def test_observer_margins_and_invalid_arguments(self):
        html = """
        <title>Waiting</title><article>Observer</article>
        <script>
        let blocked=0;
        try{new IntersectionObserver(()=>{},{rootMargin:'2em'})}catch(e){if(e.name==='SyntaxError')blocked++}
        try{new IntersectionObserver(()=>{},{threshold:[1.1]})}catch(e){if(e instanceof RangeError)blocked++}
        const watcher=new IntersectionObserver(([e])=>{
            if(blocked===2&&watcher.rootMargin==='10% 12px 10% 12px'&&e.intersectionRatio===.5&&
               e.rootBounds.height===610&&e.rootBounds.x===-12&&watcher.takeRecords().length===0)
               document.title='Passed';
            watcher.disconnect();
        },{rootMargin:'10% 12px'});
        watcher.observe(document.querySelector('article'));
        </script>
        """
        r = evaluate(
            [
                dict(
                    html=html,
                    mode="ACTIVE",
                    mask=66,
                    nonce="",
                    rect=[25, 480, 100, 100],
                    timeout=20,
                )
            ]
        )[0]
        self.assertEqual(r["title"], "Passed", r)

    def test_resize_observations_measure_content_and_border_independently(self):
        html = """
        <title>Waiting</title><article>Resize</article>
        <script>
        const target=document.querySelector('article');
        const content=[],border=[];
        const first=new ResizeObserver(([entry])=>{
           if(entry.target!==target||!(entry instanceof ResizeObserverEntry))return;
           if(entry.contentRect.width!==entry.contentBoxSize[0].inlineSize||entry.contentRect.x!==6)return;
           content.push(entry.contentBoxSize[0].inlineSize);
        });
        const second=new ResizeObserver(([entry])=>{
           border.push(entry.borderBoxSize[0].inlineSize);
           if(border.join(',')==='120,145'&&content.join(',')==='100,125'){
               first.disconnect();
               second.disconnect();
               document.title='Passed';
           }
        });
        first.observe(target);
        second.observe(target,{box:'border-box'});
        </script>
        """
        steps = [
            dict(advance=20),
            dict(event="RESIZE\t900\t525\t0"),
            dict(advance=20),
            dict(event="RESIZE\t1010\t600\t0", rect=[10, 20, 145, 35, 6, 2, 125, 31]),
            dict(advance=20),
        ]
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=66,
            nonce="",
            rect=[10, 20, 120, 35, 6, 2, 100, 31],
            steps=steps,
        )
        r = evaluate([page])[0]
        self.assertEqual(r["title"], "Passed", r)

    def test_native_scroll_keeps_fixed_boxes_and_offsets_stable(self):
        html = """
        <title>Waiting</title><article style="position:fixed">Heading</article><p>Body</p>
        <script>
        const fixed=document.querySelector('article'),p=document.querySelector('p');
        window.addEventListener('scroll',()=>{
            if(scrollY!==210 || pageYOffset!==210 || scrollX!==5 || document.scrollingElement.scrollTop!==210)return;
            if(fixed.getBoundingClientRect().top!==245 || p.getBoundingClientRect().top!==35 || p.offsetTop!==245)return;
            if(p.scrollWidth!==520 || p.scrollHeight!==940)return;
            window.scrollBy({top:40});
            document.title='Passed';
        });
        </script>
        """
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=66,
            nonce="",
            rect=[25, 245, 215, 120, 0, 0, 215, 120, 520, 940],
            steps=[dict(event="SCROLL\t5\t210")],
        )
        r = evaluate([page])[0]
        self.assertEqual(r["requests"], ["SCROLL 0 5 250"])
        self.assertEqual(r["title"], "Passed", r)

    def test_fragment_markers_preserve_hydration_positions_without_painting_text(self):
        html = """<title>Initial</title>
        <main><!--[--><span>Visible</span><!--]--></main>
        <p id=blank><!--marker--></p>
        <script>
        const main = document.querySelector('main');
        const open = main.firstChild, close = main.lastChild;
        const blank = document.getElementById('blank');
        const copy = main.cloneNode(true);
        const child = open.nextSibling;
        if (main.hasChildNodes() && main.childNodes.length === 3 && main.childElementCount === 1 &&
            open.nodeType === 8 && open instanceof Comment && open instanceof CharacterData &&
            open.nodeValue === '[' && close.textContent === ']' && !open.hasChildNodes() &&
            child === main.firstElementChild && child.nextSibling === close &&
            child.matches(':only-child') && copy.isEqualNode(main) &&
            blank.matches(':empty') && blank.hasChildNodes() && blank.textContent === '' &&
            main.textContent === 'Visible') document.title='Passed';
        </script>"""
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="")
        active, styled = evaluate([page, dict(page, mode="STYLED")])
        self.assertEqual(active["title"], "Passed")
        for item in (active, styled):
            self.assertEqual(item["text"].strip(), "Visible")
            self.assertNotIn("marker", item["text"])
            self.assertEqual(item["requests"], [])

    def test_character_data_tracks_edits_splits_and_comment_boundaries(self):
        self.check_script("""
        <section>ABCDEF<!--stop-->End</section>
        <script>
        const section=document.querySelector('section');
        const first=section.firstChild, end=section.lastChild, marker=end.previousSibling;
        const watch=new MutationObserver(()=>{});
        watch.observe(marker,{characterData:true,characterDataOldValue:true});
        marker.replaceData(1,2,'ta');
        const changed=watch.takeRecords();
        const tail=first.splitText(3);
        tail.deleteData(1,1);
        tail.insertData(1,'X');
        tail.appendData('!');
        let errors=0;
        try { first.substringData(-1,2); } catch(e) { if(e.name==='IndexSizeError')errors++ }
        try { tail.splitText(9); } catch(e) { if(e.code===1)errors++ }
        try { marker.appendChild(document.createTextNode('bad')); } catch(e) { errors++ }
        if (first.data==='ABC' && tail.data==='DXF!' && tail.substringData(2,999)==='F!' &&
            tail.wholeText==='ABCDXF!' && first.wholeText===tail.wholeText &&
            end.wholeText==='End' && marker.textContent==='stap' && marker.length===4 &&
            changed.length===1 && changed[0].oldValue==='stop' && errors===3 &&
            section.textContent==='ABCDXF!End' && marker.previousSibling===tail)
            document.title='Passed';
        </script>""")

    def test_element_siblings_ignore_intervening_text(self):
        self.check_script("""
        <title>Waiting</title><article>first<p>A</p>middle<p>B</p>last</article>
        <script>
        const box=document.querySelector('article');
        const a=box.firstElementChild,b=box.lastElementChild;
        const text=a.nextSibling;
        if(box.childElementCount===2&&text.previousElementSibling===a&&text.nextElementSibling===b&&
           box.firstChild.previousElementSibling===null&&box.lastChild.nextElementSibling===null&&
           a.nextElementSibling===b&&b.previousElementSibling===a&&a.matches('p:first-child')&&
           b.matches('p:nth-child(even)')&&box.querySelector('p + p:last-child')===b){
            a.remove();
            if(text.previousElementSibling===null && b.matches('p:only-child'))document.title='Passed';
        }
        </script>
        """)

    def test_subtree_equality_and_identity(self):
        self.check_script("""
        <title>Waiting</title><article id=first lang=en><p>One</p><p>Two</p></article>
        <script>
        const a=document.querySelector('article');
        const b=a.cloneNode(true);
        b.removeAttribute('id');
        b.setAttribute('id','first');
        const copy=a.cloneNode(true);
        copy.lastChild.firstChild.data='Three';
        const svg=document.createElementNS('http://www.w3.org/2000/svg','path');
        const comment=document.createComment('one');
        if(a.isEqualNode(b) && a.isEqualNode(a) && b.isEqualNode(a) &&
           !a.isSameNode(b) && !a.isEqualNode(null) && !a.isEqualNode(a.cloneNode(false)) &&
           !a.isEqualNode(copy) && !svg.isEqualNode(document.createElement('path')) &&
           comment.isEqualNode(comment.cloneNode()) && !comment.isEqualNode(document.createComment('two'))){
            b.setAttribute('lang','fr');
            if(!b.isEqualNode(a))document.title='Passed';
        }
        </script>
        """)

    def test_numeric_locales_currency_rounding_and_plural_selection(self):
        self.check_script("""
        <title>Waiting</title><article>Amounts</article>
        <script>
        const money=Intl.NumberFormat('fr-FR',{style:'currency',currency:'EUR'}).format;
        const percent=new Intl.NumberFormat('en-US',{style:'percent',maximumFractionDigits:2});
        const round=Intl.NumberFormat('en',{minimumFractionDigits:2,maximumFractionDigits:2});
        const amount=1234567890123456789n;
        if(money(1450.25)==='1\\u202f450,25\\u00a0€'&&percent.format(0.1234)==='12.34%'&&
           percent.formatToParts(.2).at(-1).type==='percentSign'&&
           amount.toLocaleString('en-US')==='1,234,567,890,123,456,789'&&
           round.format(9.999)==='10.00'&&round.format(.005)==='0.01'&&round.format(1.005)==='1.01'&&
           round.format(.0000001)==='0.00'&&round.format(-0)==='-0.00'&&
           new Intl.PluralRules('en-US',{type:'ordinal'}).select(23)==='few'&&
           new Intl.PluralRules('fr').select(0)==='one'&&new Intl.PluralRules('fr').select(2)==='other'&&
           new Intl.PluralRules('en').select(0)==='other')document.title='Passed';
        </script>
        """)

    def test_gregorian_dates_utc_and_locale_fallback(self):
        self.check_script("""
        <title>Waiting</title><article>Dates</article>
        <script>
        const date=new Date(Date.UTC(2024,1,29,18,4,3));
        const french=new Intl.DateTimeFormat('fr-FR',{dateStyle:'full',timeZone:'UTC'});
        const clock=Intl.DateTimeFormat('en-GB',{timeStyle:'medium',timeZone:'Etc/UTC'});
        const opts=clock.resolvedOptions();
        let failures=0;
        try{new Intl.DateTimeFormat('en',{timeZone:'Not/AZone'})}catch(e){if(e instanceof RangeError)failures++}
        try{new Intl.NumberFormat('en',{maximumFractionDigits:-1})}catch(e){if(e instanceof RangeError)failures++}
        try{Intl.getCanonicalLocales(['en_US'])}catch(e){if(e instanceof RangeError)failures++}
        if(failures===3 && opts.timeZone==='UTC' && opts.hour12===false &&
           date.toLocaleDateString('en-US')==='2/29/2024'&&clock.format(date)==='18:04:03'&&
           french.format(date)==='jeudi 29 février 2024' && french.formatToParts(date)[0].type==='weekday' &&
           new Intl.Locale('fr-fr').region==='FR' && Intl.getCanonicalLocales(['EN-us','en-US']).join()==='en-US'&&
           Intl.DateTimeFormat.supportedLocalesOf(['de','fr','en']).join()==='fr,en')document.title='Passed';
        </script>
        """)

    def test_localized_lists_relative_times_and_display_names(self):
        self.check_script("""
        <title>Waiting</title><article>Labels</article>
        <script>
        const names=new Intl.DisplayNames('fr',{type:'region'});
        const times=new Intl.RelativeTimeFormat('en-US',{numeric:'auto'});
        if(names.of('GB')==='Royaume-Uni' && names.of('EE')==='EE'&&
           times.format(-1,'day')==='yesterday'&&times.format(-2,'weeks')==='2 weeks ago'&&
           new Intl.ListFormat('fr').format(['A','B','C'])==='A, B et C'&&
           new Intl.ListFormat('en').format(['A','B','C'])==='A, B, and C')document.title='Passed';
        </script>
        """)

    def test_token_lists_and_cookie_disabled_documents(self):
        self.check_script("""
        <title>Waiting</title><article class="first a last">Contents</article>
        <script>
        const link=document.createElement('link'), item=document.querySelector('article');
        link.relList.add('stylesheet','alternate');
        const rel=link.relList;
        link.rel='next';
        document.cookie='test=one';
        item.classList.replace('a','b');
        let refused=0;
        try{item.classList.supports('x')}catch(e){if(e instanceof TypeError)refused++}
        try{item.classList.add('x','invalid token')}catch(e){if(e.name==='InvalidCharacterError')refused++}
        if(rel.contains('next') && rel.supports('STYLESHEET') && !rel.supports('modulepreload') &&
           item.classList instanceof DOMTokenList && item.className==='first b last' && refused===2 &&
           !navigator.cookieEnabled && document.cookie===''&&document.referrer===''&&
           navigator.languages[0]===navigator.language)document.title='Passed';
        </script>
        """)

    def test_dom_classes_and_legacy_events(self):
        self.check_script("""
        <title>Waiting</title><div><label for=q>Keyword</label><input id=q></div>
        <script>
        const label=document.querySelector('label');
        const q=document.getElementById('q');
        const frame=document.createElement('iframe');
        const icon=document.createElementNS('http://www.w3.org/2000/svg','svg');
        const child=document.createElementNS(icon.namespaceURI,'path');
        icon.appendChild(child);
        child.setAttributeNS(null,'fill','red');
        const event=document.createEvent('CustomEvent');
        event.initCustomEvent('identify',true,false,23);
        if(label.compareDocumentPosition(q)===Node.DOCUMENT_POSITION_FOLLOWING &&
           q.compareDocumentPosition(label)===q.DOCUMENT_POSITION_PRECEDING &&
           document.body.compareDocumentPosition(q)===20 && q.compareDocumentPosition(document)===10 &&
           q.compareDocumentPosition(q)===0 && (child.compareDocumentPosition(q)&33)===33 &&
           (q.compareDocumentPosition(icon)^child.compareDocumentPosition(q))===6 &&
           label instanceof HTMLLabelElement && label.control===q &&
           frame instanceof HTMLIFrameElement && frame.contentWindow===null &&
           new Image() instanceof HTMLImageElement && child.ownerSVGElement===icon &&
           icon instanceof SVGSVGElement && child.getAttributeNS(null,'fill')==='red' &&
           child.cloneNode().namespaceURI===icon.namespaceURI &&
           top===window && parent===window && frameElement===null &&
           screen.width===innerWidth && document.domain==='example.org') {
           document.addEventListener('identify',e=>{
              if(e.target===q && e.detail===23)document.title='Passed';
           });
        }
        q.dispatchEvent(event);
        </script>
        """)

    def test_padded_inline_items_and_single_sided_float_rows(self):
        html = """
        <style>
        .links li{display:inline;padding:0 12px}
        .left li{float:left}
        .right li{float:right}
        .clear li:last-child{clear:both}
        .tab a{display:table-cell}
        </style>
        <ul class=links><li>About</li> <li>Contact</li></ul>
        <ul class=left><li>One</li><li>Two</li></ul>
        <ul class=right><li>Three</li><li>Four</li></ul>
        <ul class="left clear"><li>Five</li><li>Six</li></ul>
        <div class=tab><a>One</a><a>Two</a></div>
        <p>Text <span style="padding-left:4px">inside a sentence</span></p>
        """
        result = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertEqual(
            result["groups"],
            [
                [None, "wrap", [0, 4]],
                ["row", "wrap", None],
                ["row-reverse", "wrap", None],
                ["row", "nowrap", None],
            ],
        )

    def test_mixed_float_edges_keep_inline_navigation_in_one_row(self):
        html = """
        <style>
        ul{text-align:right}li{display:inline-block}
        .start{float:left;display:block}.end{float:right;display:block}.clear{clear:both}
        </style>
        <ul><li class=start>Logo</li> <li>Downloads</li> <li>Help</li></ul>
        <div><span class=end>Sign in</span><span class=end>About</span><span class=start>Store</span></div>
        <ul><li class=start>Icon</li><li class=clear>Caption</li></ul>
        <p>Text <span class=start>Float</span></p>
        <div><span class=start>One</span><div>Two</div></div>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate([dict(mode=mode, mask=67, nonce="", html=html)])[0]
            self.assertEqual(len(result["groups"]), 2, result)
            self.assertEqual(result["groups"][0][1:], ["wrap", [0, 4]])
            self.assertEqual(result["boxes"].count([0, 0]), 2)
            self.assertEqual(
                [row[1].strip() for row in result["rows"][:6]],
                ["Logo", "Downloads", "Help", "Store", "About", "Sign in"],
            )
            self.assertIn("Caption", result["text"])

    def test_modal_dialog_focus_cancel_and_local_submission(self):
        self.check_script("""
        <title>Waiting</title>
        <button id=outside>Open</button>
        <dialog><form method=dialog><input><button autofocus value=done>Confirm</button></form></dialog>
        <script>
        const modal=document.querySelector('dialog'), before=document.getElementById('outside');
        const confirm=modal.querySelector('button');
        before.focus();
        modal.showModal();
        let correct=modal instanceof HTMLDialogElement&&modal.matches(':modal:open')&&document.activeElement===confirm;
        before.focus();
        correct&&=document.activeElement===confirm;
        modal.addEventListener('cancel',e=>e.preventDefault(),{once:true});
        modal.requestClose('not-yet');
        correct&&=modal.open&&modal.returnValue==='';
        confirm.click();
        correct&&=!modal.open&&modal.returnValue==='done'&&document.activeElement===before;
        modal.show();
        try{modal.showModal();correct=false}catch(e){correct&&=e.name==='InvalidStateError'}
        modal.close();
        modal.addEventListener('beforetoggle',e=>e.preventDefault(),{once:true});
        modal.showModal();
        correct&&=!modal.open;
        modal.showModal();
        modal.remove();
        before.focus();
        if(correct&&!modal.matches(':modal')&&document.activeElement===before)document.title='Passed';
        </script>""")

    def test_keyboard_cancels_the_top_dialog_and_restores_the_original_focus(self):
        html = """
        <title>Waiting</title><button>Open</button><dialog><p>Inside</p></dialog>
        <script>
        const opener=document.querySelector('button'), overlay=document.querySelector('dialog');
        opener.onclick=()=>overlay.showModal();
        opener.addEventListener('focus',()=>{if(!overlay.open)document.title='Returned'});
        overlay.addEventListener('cancel',()=>document.title='Canceled');
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=["Tab", "Enter"])
        shown, closed = evaluate([case, dict(case, keys=["Tab", "Enter", "Escape"])])
        self.assertIn("Inside", shown["text"])
        self.assertNotIn("Inside", closed["text"])
        self.assertEqual(closed["title"], "Returned")
        self.assertFalse(closed["requests"])

    def test_selector_escapes_remain_part_of_the_compound(self):
        self.check_script(r"""
        <title>Waiting</title>
        <style>.w-1\/2.d\:m {width:50%}.\31 0\+ > .p\~q{color:blue}
        .c\,1[data-message="a+b > c"] {height:29px} .\E9 { padding:7px }</style>
        <div class="10+"><span class="w-1/2 d:m p~q c,1 é" data-message="a+b > c">Example</span></div>
        <script>
        const el=document.querySelector('span'), view=getComputedStyle(el);
        const roundtrip=['w-1/2','p~q','c,1','d:m','é'].every(part=>document.querySelector('.'+CSS.escape(part))===el);
        if(roundtrip && CSS.escape('0a b')==='\\30 a\\ b' && CSS.escape('-')==='\\-' &&
           CSS.escape('\0')==='\uFFFD' && view.color==='blue' && view.height==='29px' &&
           view.width==='50%' && view.paddingTop==='7px' && document.querySelector('.'+CSS.escape('10+')+' > span')===el)
           document.title='Passed';
        </script>""")

    def test_themes_share_the_rule_budget_and_reactivate_when_a_value_changes(self):
        bulk = "<section hidden>" + "<div>node</div>" * 275 + "</section>"
        noise = "[data-palette=other] .label{width:7px}" * 2100
        html = (
            bulk
            + "<style>"
            + noise
            + """
        [data-palette=day] .label{height:25px}
        [data-palette=night] .label{height:36px}
        [data-palette=new] .label{height:47px}
        .label:not([data-palette=unused]){width:100px}
        </style>
        <div id=box data-palette=day><div class=label>Initial</div></div>
        <button id=change>Change</button>
        <script>
        document.getElementById('change').addEventListener('click',()=>{
            document.getElementById('box').setAttribute('data-palette','night');
            const wrapper = document.createElement('div');
            wrapper.innerHTML='<div data-palette=new><div class=label>Inserted</div></div>';
            document.body.appendChild(wrapper);
        });
        </script>
        """
        )
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="")
        day, night = evaluate([page, dict(page, keys=[dict(click="Change")])])
        self.assertIn([100, 25], day["boxes"], day)
        self.assertIn([100, 36], night["boxes"], night)
        self.assertIn([100, 47], night["boxes"], night)
        self.assertNotIn([100, 25], night["boxes"])

    def test_incomplete_attribute_inventory_retains_matching_rules(self):
        bulk = "<section hidden>" + "<div>node</div>" * 275 + "</section>"
        html = (
            bulk
            + "<style>[data-test=last] {height:29px}</style>"
            + "".join(f"<p data-test={i}>Text</p>" for i in range(10))
            + "<p data-test=last>Last</p>"
        )
        result = evaluate([dict(html=html, mode="ACTIVE", mask=66, nonce="")])[0]
        self.assertIn([None, 29], result["boxes"], result)

    def test_closed_shadow_hosts_keep_internal_paths_private_across_nested_slots(self):
        self.check_script("""
        <title>Waiting</title><article><span>Light</span></article>
        <script>
        const outer=document.querySelector('article'),label=outer.firstChild;
        const closed=outer.attachShadow({mode:'closed'});
        closed.innerHTML='<div></div><slot></slot>';
        const middle=closed.firstChild, slot=closed.lastChild;
        const open=middle.attachShadow({mode:'open'});
        open.innerHTML='<button>Private</button>';
        const origin=open.firstChild;
        let outside,inside,light;
        closed.addEventListener('trace',event=>{
            inside=event.target===middle && event.composedPath().includes(origin);
        });
        document.addEventListener('trace',event=>{
            const path=event.composedPath();
            outside=event.target===outer&&path[0]===outer&&
                    ![origin,open,closed,middle].some(node=>path.includes(node));
        });
        document.addEventListener('light',event=>{
            const path=event.composedPath();
            light=event.target===label&&path[0]===label&&path[1]===outer&&!path.includes(slot);
        });
        const e=new CustomEvent('trace',{bubbles:true,composed:true});
        origin.dispatchEvent(e);
        label.dispatchEvent(new CustomEvent('light',{bubbles:true}));
        origin.focus();
        if(inside&&outside&&light&&closed.mode==='closed'&&outer.shadowRoot===null&&
           e.composedPath().length===0&&e.target===outer&&label.assignedSlot===null&&
           slot.assignedNodes()[0]===label&&closed.activeElement===middle&&
           document.activeElement===outer&&open.activeElement===origin)document.title='Passed';
        </script>""")

    def test_declarative_shadow_hosts_keep_style_scopes_and_slot_assignments(self):
        html = r"""
        <title>Waiting</title><style>p{width:93px}</style>
        <article id=card><template shadowrootmode=OPEN>
        <style>:host{display:block;width:381px}p{width:176px}::slotted(.title){height:34px}</style>
        <p id=inside>Card body</p><slot name=heading>Unassigned</slot><slot>Empty slot</slot>
        <div id=nested><template shadowrootmode=open><p>Deep content</p></template></div>
        </template><div class=title slot=heading>Chosen</div>Footer<span slot=unused>Unused</span></article>
        <p id=outside>Outside</p>
        <script>
        const card=document.getElementById('card'), root=card.shadowRoot,inner=root.getElementById('inside');
        if(root.mode==='open'&&inner.isConnected&&root.querySelector('slot').assignedNodes()[0]===card.firstElementChild&&
           root.getElementById('nested').shadowRoot.host.id==='nested'&&root.styleSheets.length===1&&
           !card.querySelector('template')&&!document.getElementById('inside')&&
           getComputedStyle(inner).width==='176px'&&getComputedStyle(card).width==='381px'&&
           getComputedStyle(card.firstElementChild).height==='34px')document.title='Passed';
        </script>"""
        case = dict(mode="ACTIVE", mask=67, nonce="", serve={}, html=html)
        active, quiet, restricted = evaluate(
            [case, dict(case, mode="READ"), dict(case, mode="READ", mask=1)]
        )
        self.assertEqual(active["title"], "Passed", active)
        for page in [active, quiet, restricted]:
            self.assertEqual(page["requests"], [])
            for value in ["Card body", "Chosen", "Footer", "Deep content", "Outside"]:
                self.assertIn(value, page["text"])
            for value in ["Unused", "Unassigned", "Empty slot"]:
                self.assertNotIn(value, page["text"])
        for page in [active, quiet]:
            for size in [[381, None], [176, None], [93, None], [None, 34]]:
                self.assertIn(size, page["boxes"], page)
        self.assertNotIn([176, None], restricted["boxes"])

    def test_shadow_host_conditions_control_descendants_without_crossing_other_scopes(self):
        html = r"""
        <title>Waiting</title>
        <menu-panel class=wide><template shadowrootmode=open>
        <style>
        :host(:not([ready],:focus-within)) slot[name=panel]{display:none}
        :host(.wide) > p{width:181px}
        :host(.wide) section p{width:120px}
        :host(.wide)>section>p{height:25px}
        :host([inactive]) p{display:none}
        :host(.wide) + p{display:none}
        </style>
        <p>Heading</p><section><p>Section</p></section>
        <slot name=button></slot><slot name=panel></slot>
        </template>
        <button id=action slot=button>Show options</button><div slot=panel>More options</div>
        </menu-panel><p>Outside menu</p>
        <script>
        const host=document.querySelector('menu-panel');
        const panel=host.shadowRoot.querySelector('slot[name=panel]');
        const trigger=document.getElementById('action');
        const hidden=()=>getComputedStyle(panel).display==='none';
        const closed=hidden();
        trigger.focus(); const focused=!hidden();
        trigger.blur(); const dismissed=hidden();
        host.setAttribute('ready','');
        if(closed&&focused&&dismissed&&!hidden())document.title='Passed';
        host.removeAttribute('ready');
        </script>"""
        case = dict(mode="ACTIVE", mask=67, nonce="", serve={}, html=html)
        active, quiet, unscoped, open_menu = evaluate(
            [
                case,
                dict(case, mode="READ"),
                dict(case, mode="READ", mask=1),
                dict(case, mode="READ", html=html.replace("class=wide", "ready class=narrow")),
            ]
        )
        self.assertEqual(active["title"], "Passed", active)
        for page in [active, quiet, unscoped, open_menu]:
            for content in ["Heading", "Section", "Show options", "Outside menu"]:
                self.assertIn(content, page["text"])
        for page in [active, quiet]:
            self.assertNotIn("More options", page["text"])
            self.assertIn([181, None], page["boxes"])
            self.assertIn([120, 25], page["boxes"])
        for page in [unscoped, open_menu]:
            self.assertIn("More options", page["text"])
            self.assertNotIn([181, None], page["boxes"])

    def test_keyboard_focus_reveals_and_hides_a_conditional_shadow_slot(self):
        html = """
        <drop-list><template shadowrootmode=closed>
        <style>:host(:not([shown],:focus-within)) > slot[name=items]{display:none}</style>
        <slot></slot><slot name=items></slot></template>
        <button>Choose</button><button slot=items>Option</button></drop-list>
        <button>Close</button>"""
        for mode in ("READ", "ACTIVE"):
            with self.subTest(mode=mode):
                rows = evaluate(
                    [
                        dict(mode=mode, mask=67, nonce="", html=html, keys=["Tab"] * count)
                        for count in range(4)
                    ]
                )
                self.assertEqual(
                    ["Option" in row["text"] for row in rows], [False, True, True, False]
                )
                for row in rows:
                    self.assertIn("Choose", row["text"])
                    self.assertIn("Close", row["text"])

    def test_declarative_shadow_parsing_excludes_fragments_and_inert_templates(self):
        html = r"""
        <title>Waiting</title>
        <div id=host><template shadowrootmode=closed>
            <p id=hidden>Closed content</p><script src="/inactive.js"></script>
            <script>window.unwanted=true</script>
        </template><template shadowrootmode=open id=duplicate><p>Duplicate root</p></template></div>
        <article><template id=bad shadowrootmode=no><p>Invalid mode</p></template></article>
        <template id=source><div><template shadowrootmode=open><p>Not connected</p></template></div></template>
        <script>
        const host=document.getElementById('host'),duplicate=document.getElementById('duplicate');
        const el=document.createElement('div');
        el.innerHTML='<template shadowrootmode=open><b>Fragment</b></template>';
        const detached=new DOMParser().parseFromString('<div><template shadowrootmode=open><p>A</p></template></div>','text/html');
        const source=document.getElementById('source').content.firstElementChild;
        const bad=document.getElementById('bad');
        if(!window.unwanted&&!host.shadowRoot&&!document.getElementById('hidden')&&duplicate.shadowRootMode==='open'&&
           duplicate.content.firstElementChild.textContent==='Duplicate root'&&!el.shadowRoot&&el.firstElementChild.shadowRootMode==='open'&&
           !detached.querySelector('div').shadowRoot&&!source.shadowRoot&&source.firstElementChild.localName==='template'&&
           bad.shadowRootMode===''&&bad.content.firstElementChild.textContent==='Invalid mode')document.title='Passed';
        </script>"""
        result = evaluate([dict(mode="ACTIVE", mask=127, nonce="", html=html, serve={})])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertIn("Closed content", result["text"])
        self.assertEqual(result["requests"], [])
        for value in ["Duplicate root", "Invalid mode", "Not connected"]:
            self.assertNotIn(value, result["text"])

    def test_shadow_template_boundaries_keep_embedded_document_markup_inert(self):
        html = r"""
        <title>Waiting</title><article id=card><template shadowrootmode=open>
        <meta http-equiv=content-security-policy content="default-src 'none'">
        </article><html lang="xx"><head><title>Embedded</title></head><body id=embedded>
        <script src="/inactive.js"></script><script>window.unwanted=true</script>
        <p>Card body</p></body></html></template></article>
        <template/><script>window.unwanted=true</script></template>
        <script>
        const card=document.getElementById('card');
        if(!window.unwanted&&card.shadowRoot.querySelector('p').textContent==='Card body'&&
           !document.body.id&&!document.documentElement.hasAttribute('lang'))document.title='Passed';
        </script>"""
        case = dict(mode="ACTIVE", mask=127, nonce="", html=html, serve={})
        deep = (
            "<div>" * 48
            + '<template><script src="/inert.js"></script><script>document.title="Wrong"</script></template>'
        )
        visible, capped = evaluate([case, dict(case, html=deep)])
        self.assertEqual(visible["title"], "Passed", visible)
        self.assertIn("Card body", visible["text"])
        self.assertEqual(visible["requests"], [])
        self.assertNotEqual(capped["title"], "Wrong", capped)
        self.assertEqual(capped["requests"], [])

    def test_declarative_shadow_metadata_stays_out_of_document_preview(self):
        html = """
        <title>News</title><meta name="description" content="Document description">
        <article><template shadowrootmode=closed>
        <meta name="description" content="Component description">
        <script type=application/ld+json>{"@type":"Article","articleBody":"Template content"}</script>
        </template></article>"""
        case = dict(mode="ACTIVE", mask=67, nonce="", html=html, steps=[dict(advance=2000)])
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Page summary", result)
        self.assertIn("Document description", result["text"])
        self.assertNotIn("Component description", result["text"])
        self.assertNotIn("Template content", result["text"])

    def test_declarative_shadow_can_be_claimed_once_by_the_matching_mode(self):
        html = r"""
        <title>Waiting</title>
        <demo-card><template shadowrootmode=open><b>Original</b></template></demo-card>
        <script>
        const host=document.querySelector('demo-card'),before=host.shadowRoot,old=before.firstElementChild;
        let wrong=false,twice=false;
        try{host.attachShadow({mode:'closed'})}catch(e){wrong=e.name==='NotSupportedError'}
        const current=host.attachShadow({mode:'open'});
        try{host.attachShadow({mode:'open'})}catch(e){twice=e.name==='NotSupportedError'}
        if(wrong&&twice&&before===current&&!current.firstChild&&!old.isConnected&&old.parentNode===null){
            current.innerHTML='<p>Hydrated content</p>';
            document.title='Passed';
        }
        </script>"""
        page = evaluate([dict(mode="ACTIVE", mask=67, nonce="", serve={}, html=html)])[0]
        self.assertEqual(page["title"], "Passed", page)
        self.assertIn("Hydrated content", page["text"])
        self.assertNotIn("Original", page["text"])

    def test_declarative_shadow_links_share_a_request_without_leaking_styles(self):
        html = """
        <article><template shadowrootmode=open><link rel=stylesheet href=/card.css><p>One</p></template></article>
        <section><template shadowrootmode=closed><link rel=stylesheet href=/card.css><p>Two</p></template></section>
        <p>Global</p>"""
        serve = {"CSS https://example.org/card.css": "p{width:181px}"}
        params = dict(mode="READ", mask=3, nonce="", html=html, serve=serve)
        normal, blocked = evaluate([params, dict(params, mask=2)])
        self.assertEqual(normal["requests"], list(serve))
        self.assertEqual(normal["boxes"].count([181, None]), 2, normal)
        self.assertEqual(blocked["requests"], [])
        self.assertNotIn([181, None], blocked["boxes"])

    def test_shadow_hosts_render_named_and_default_slots_with_encapsulated_styles(self):
        html = r"""
        <title>Waiting</title><style>.name{width:93px} p{width:201px}</style>
        <template id="template"><style>:host{display:block;width:380px}
        p{width:167px} ::slotted(.name){height:27px}</style>
        <p id="inside">Internal</p><slot name="heading">Fallback</slot><slot>Empty</slot>
        <slot name="missing">Missing</slot></template>
        <p id="outside">Outer</p><test-card><div class="name" slot="heading">Assigned</div>Other<span slot="unused">Not assigned</span></test-card>
        <script>
        class Card extends HTMLElement {
            constructor(){
                super();
                const root=this.attachShadow({mode:'open'});
                root.append(document.getElementById('template').content.cloneNode(true));
            }
        }
        customElements.define('test-card',Card);
        const host=document.querySelector('test-card'),root=host.shadowRoot;
        const el=root.getElementById('inside'),item=host.firstElementChild;
        const [heading,body,missing]=root.querySelectorAll('slot');
        const validStyles=getComputedStyle(el).width==='167px'&&getComputedStyle(host).width==='380px'&&
            getComputedStyle(document.getElementById('outside')).width==='201px'&&
            getComputedStyle(item).height==='27px'&&getComputedStyle(item).width==='93px';
        if(validStyles&&root instanceof ShadowRoot&&root instanceof DocumentFragment&&root.mode==='open'&&
           root.host===host&&root.parentNode===null&&el.isConnected&&root.isConnected&&
           el.getRootNode()===root&&el.getRootNode({composed:true})===document&&
           document.querySelector('#inside')===null&&host.querySelector('p')===null&&
           item.assignedSlot===heading&&heading instanceof HTMLSlotElement&&heading.name==='heading'&&
           heading.assignedElements()[0]===item&&body.assignedNodes()[0].data==='Other'&&
           missing.assignedNodes().length===0&&missing.assignedNodes({flatten:true})[0].data==='Missing'&&
           item.getRootNode()===document&&root.styleSheets.length===1&&document.styleSheets.length===1)
            document.title='Passed';
        </script>"""
        result = evaluate([dict(html=html, mode="ACTIVE", mask=127, nonce="", serve={})])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertIn([167, None], result["boxes"])
        self.assertIn([201, None], result["boxes"])
        self.assertIn([93, 27], result["boxes"])
        for word in ("Internal", "Outer", "Assigned", "Other", "Missing"):
            self.assertIn(word, result["text"])
        for word in ("Fallback", "Empty", "Not assigned"):
            self.assertNotIn(word, result["text"])
        self.assertEqual(result["requests"], [])

    def test_slot_redistribution_is_live_and_notifications_are_coalesced(self):
        self.check_script("""
        <title>Waiting</title><div id="box"><span>Light</span></div><script>
        const box=document.getElementById('box'), el=box.firstChild;
        const shadow=box.attachShadow({mode:'open'});
        shadow.innerHTML='<slot>Default</slot><slot name="one"></slot><slot name="one"></slot>';
        const [a,b,c]=shadow.querySelectorAll('slot');
        const initial=a.assignedElements().length===1 && el.assignedSlot===a;
        let changes=0,escaped=0;
        shadow.addEventListener('slotchange',()=>changes++);
        document.addEventListener('slotchange',()=>escaped++);
        el.slot='one';el.slot='';el.slot='one';
        const immediate=el.assignedSlot===b&&b.assignedElements()[0]===el&&!c.assignedElements().length;
        Promise.resolve().then(()=>{
            const before=changes;
            b.remove();
            const redistributed=el.assignedSlot===c&&!b.assignedNodes().length&&c.assignedNodes()[0]===el;
            el.remove();
            if(initial&&immediate&&before===2&&redistributed&&el.assignedSlot===null&&escaped===0&&
               a.assignedNodes({flatten:true})[0].data==='Default')document.title='Passed';
        });
        </script>""")

    def test_open_shadow_event_retargeting_focus_and_reconnection(self):
        self.check_script("""
        <title>Waiting</title><div id="container"></div><script>
        const host=document.getElementById('container'),root=host.attachShadow({mode:'open'});
        root.innerHTML='<sample-button>Press</sample-button>';
        const b=root.firstChild;
        const log=[];
        class Button extends HTMLElement{
            connectedCallback(){log.push('on')}
            disconnectedCallback(){log.push('off')}
        }
        customElements.define('sample-button', Button);
        const action=e=>log.push(e.target===host?'host':'inside');
        root.addEventListener('example',action);
        document.addEventListener('example',action);
        let path;
        host.addEventListener('example',e=>path=e.composedPath());
        b.dispatchEvent(new CustomEvent('example',{bubbles:true}));
        b.dispatchEvent(new CustomEvent('example',{bubbles:true,composed:true}));
        b.focus();
        const focus=document.activeElement===host&&root.activeElement===b;
        host.remove();
        const detached=!host.isConnected&&!b.isConnected;
        document.body.appendChild(host);
        if(detached&&focus&&path[0]===b&&path[1]===root&&path[2]===host&&
           b instanceof Button&&log.join(' ')==='on inside inside host off on')
            document.title='Passed';
        </script>""")

    def test_shadow_styles_are_local_and_must_follow_page_policy(self):
        html = r"""
        <title>Waiting</title><p>Visible</p><div id="host"></div><script>
        const host=document.getElementById('host'),root=host.attachShadow({mode:'open'});
        root.innerHTML='<p id="inner">Shadow</p><script>window.denied=true<\/script>';
        const css=new CSSStyleSheet();
        css.replaceSync('p{width:159px}');
        root.adoptedStyleSheets=[css];
        let errors=0;
        for(const invalid of [()=>host.attachShadow({mode:'open'}),()=>root.append(host),
           ()=>root.cloneNode(true),()=>host.append(root),()=>document.adoptNode(root),
           ()=>document.createElement('img').attachShadow({mode:'open'})]){
            try{invalid()}catch{errors++}
        }
        if(!window.denied&&errors===6&&root.adoptedStyleSheets[0]===css&&!document.adoptedStyleSheets.length&&
           root.innerHTML.includes('Shadow'))document.title='Passed';
        </script>"""
        for mask in [127, 64]:
            result = evaluate([dict(html=html, mode="ACTIVE", mask=mask, nonce="", serve={})])[0]
            self.assertEqual(result["title"], "Passed", result)
            self.assertEqual(result["requests"], [])
            self.assertIn("Shadow", result["text"])
            self.assertEqual(result["boxes"].count([159, None]), int(mask == 127))

    def test_custom_elements_upgrade_in_place_and_receive_lifecycle_callbacks(self):
        self.check_script("""
        <title>Waiting</title><article><test-counter count="1"><span>Original</span></test-counter></article>
        <script>
        const host=document.querySelector('article');
        const el=host.firstElementChild, text=el.firstChild;
        const log=[];
        const initial=!el.matches(':defined')&&host.matches(':defined')&&
            typeof customElements.get('test-counter')==='undefined';
        const pending=customElements.whenDefined('test-counter');
        const samePromise=pending===customElements.whenDefined('test-counter');
        class Counter extends HTMLElement {
            #start=23;
            constructor(){ super(); log.push('new'); }
            static get observedAttributes(){return ['count']}
            connectedCallback(){log.push('on'+this.#start)}
            disconnectedCallback(){log.push('off')}
            attributeChangedCallback(name,old,current,ns){
                log.push([name,old,current,ns].join(':'));
            }
        }
        customElements.define('test-counter',Counter);
        el.dataset.note='ignored';
        el.setAttribute('count','2');
        el.removeAttribute('count');
        host.remove();
        document.body.appendChild(host);
        const first=log.join('|');
        const created=document.createElement('TEST-COUNTER');
        const direct=new Counter();
        const clone=el.cloneNode(true);
        pending.then(type=>{
            if(initial&&samePromise&&type===Counter&&customElements.get('test-counter')===Counter&&
                customElements.getName(type)==='test-counter'&&el.matches('test-counter:defined')&&
                host.firstElementChild===el&&el.firstChild===text&&text.textContent==='Original'&&
                [el,created,direct,clone].every(item=>item instanceof Counter&&
                    item.localName==='test-counter'&&item.ownerDocument===document)&&
                first==='new|count::1:|on23|count:1:2:|count:2::|off|on23'&&clone.firstChild!==text&&
                clone.textContent==='Original')document.title='Passed';
        });
        </script>""")

    def test_registration_respects_inactive_documents_and_upgrades_detached_subtrees(self):
        self.check_script("""
        <title>Waiting</title><p>Active page</p><script>
        const inert=new DOMParser().parseFromString('<sample-card>Title</sample-card>','text/html');
        const card=inert.body.firstChild;
        const box=document.createDocumentFragment();
        const item=box.appendChild(document.createElement('sample-card'));
        const log=[];
        class Card extends HTMLElement {
            constructor(){super();log.push('new');}
            connectedCallback(){log.push('on')}
            disconnectedCallback(){log.push('off')}
            adoptedCallback(from,to){log.push(from===document&&to===inert?'out':'in')}
        }
        customElements.define('sample-card',Card);
        customElements.upgrade(inert);
        const inactive=!(item instanceof Card)&&!(card instanceof Card)&&log.length===0;
        customElements.upgrade(box);
        customElements.upgrade(box);
        const detached=item instanceof Card && log.join(' ')==='new';
        document.body.appendChild(box);
        document.body.append(card);
        inert.adoptNode(item);
        document.body.appendChild(item);
        const foreign=document.createElementNS('http://www.w3.org/2000/svg','sample-card');
        if(inactive&&detached&&card instanceof Card&&card.textContent==='Title'&&
           !(foreign instanceof Card)&&log.join(' ')==='new on new on off out in on')
            document.title='Passed';
        </script>""")

    def test_custom_element_registration_rejects_bad_names_duplicates_and_constructor_retries(self):
        self.check_script("""
        <title>Waiting</title><p>Definitions</p><bad-widget></bad-widget><good-item></good-item><script>
        const errors=[];
        const good=document.querySelector('good-item');
        const bad=document.querySelector('bad-widget');
        let failures=0;
        class Valid extends HTMLElement {}
        class Invalid extends HTMLElement { constructor(){super();failures++;throw new Error('test')} }
        customElements.define('bad-widget',Invalid);
        customElements.upgrade(bad);
        document.body.appendChild(bad);
        customElements.define('good-item',Valid);
        for(const [name,type] of [['noHyphen',Valid],['font-face',Invalid],['-first',Valid],
            ['a-B',Valid],['good-item',class extends HTMLElement{}],['other-name',Valid],['x-bad',{}]]){
            try{customElements.define(name,type)}catch(e){errors.push(e.name)}
        }
        customElements.whenDefined('invalid').catch(error=>{
            if(error.name==='SyntaxError'&&failures===1 && !bad.matches(':defined') &&good instanceof Valid&&
                errors.join(',')==='SyntaxError,SyntaxError,SyntaxError,SyntaxError,NotSupportedError,NotSupportedError,TypeError')
                document.title='Passed';
        });
        </script>""")

    def test_separate_html_documents_adopt_and_import_subtrees(self):
        self.check_script("""
        <title>Waiting</title><p>Active page</p>
        <script>
        const impl=document.implementation;
        const doc=impl.createHTMLDocument('Separate');
        const empty=impl.createHTMLDocument();
        doc.body.innerHTML='<form></form><form></form>';
        const content=doc.createElement('section');
        content.innerHTML='<div id="copy">Different</div>';
        doc.body.appendChild(content);
        const duplicate=document.importNode(content,true);
        const span=doc.querySelector('#copy');
        const own=content.ownerDocument===doc&&span.ownerDocument===doc&&
            span.firstChild.ownerDocument===doc&&doc.body.ownerDocument===doc&&
            doc.documentElement.ownerDocument===doc&&doc.doctype.ownerDocument===doc;
        const imported=duplicate!==content &&duplicate.ownerDocument===document&&
            duplicate.firstChild.firstChild.ownerDocument===document;
        const adopted=document.adoptNode(content);
        document.body.appendChild(adopted);
        if(own&&imported&&adopted===content&&span.ownerDocument===document&&
           doc.querySelector('#copy')===null&&document.getElementById('copy')===span&&
           doc.body.childNodes.length===2&&doc.forms.length===2&&document.forms.length===0&&
           doc.defaultView===null&&doc.location===null&&doc.URL==='about:blank'&&doc.ownerDocument===null&&
           impl===document.implementation&&impl instanceof DOMImplementation&&doc instanceof HTMLDocument&&
           doc.doctype.name==='html'&&doc.doctype.nodeType===10&&doc.readyState==='complete'&&
           doc.title==='Separate'&&empty.head.childNodes.length===0)document.title='Passed';
        </script>""")

    def test_html_parser_keeps_styles_scripts_links_and_images_inert_until_adoption(self):
        html = r"""
        <title>Waiting</title><p>Original</p><script>
        const html='<!doctype html><html lang="fr"><head><title>Other</title>'+
            '<style>p{width:169px}</style><link rel="stylesheet" href="/other.css"></head>'+
            '<body><img src="/detached.png"><p id="item">Isolated</p>'+
            '<script src="/other.js"><\/script><script>window.denied=true<\/script></body></html>';
        const parse=new DOMParser();
        const doc=parse.parseFromString(html,'text/html');
        const img=doc.createElement('img');img.src='/created.png';
        doc.body.append(img);
        const template=document.createElement('template');
        template.innerHTML='<img src="/template.png">';
        const copy=doc.importNode(template.content,true);
        const passive=copy.ownerDocument===doc && copy.firstChild.ownerDocument===doc;
        const element=doc.getElementById('item');
        const before=document.querySelectorAll('p').length===1 &&doc.scripts.length===2&&doc.images.length===2;
        for(const node of [...doc.scripts]) document.head.appendChild(node);
        document.body.appendChild(element);
        let invalid=0;
        for(const [text,type] of [['<svg/>','image/svg+xml'],['X'.repeat(160*1024+1),'text/html']]){
            try{parse.parseFromString(text,type)}catch{invalid++}
        }
        if(!window.denied && passive && invalid===2 && before &&doc.title==='Other'&&doc.documentElement.lang==='fr'&&
            element.ownerDocument===document&&doc.body.ownerDocument===doc&&doc.defaultView===null)
            document.title='Passed';
        </script>
        """
        result = evaluate([dict(html=html, mode="ACTIVE", mask=127, nonce="", serve={})])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertIn("Isolated", result["text"])
        self.assertNotIn([169, None], result["boxes"])
        self.assertEqual(result["requests"], [])

    def test_pseudo_class_index_keeps_cascade_order_and_uses_argument_specificity(self):
        html = """
        <style>
        :root {--width:144px}
        :where(:root){--width:99px}
        :where(#one, .ready, [role]){height:39px}
        #one {height:43px}
        :is(#missing, .ready, [role]) {width:var(--width)}
        .ready {width:33px}
        :where(.ready, [role]) {height:25px}
        :link{width:24px}
        </style>
        <div id=one class=ready role=alert>One</div><div role=button>Two</div>
        <div class=ready>Three</div><div>Four</div><a href="/page" style="display:block">Link</a>
        """
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="")
        for result in evaluate([page, dict(page, mode="READ")]):
            self.assertEqual(result["boxes"], [[144, 43], [144, 25], [144, 25], [24, None]], result)

    def test_alternative_selectors_track_state_and_late_classes(self):
        self.check_script("""
        <title>Waiting</title>
        <style>:is(.on, .also, [ready]){height:60px}
        :is(button:focus, #two:hover) {width:199px}
        :not(.on,#nothing){color:purple}
        button{color:green}</style>
        <button id=one>One</button><button id=two>Two</button>
        <script>
        const item = document.getElementById('one');
        const view = getComputedStyle(item);
        if(view.height!=='60px' && view.color==='purple'){
            item.className='on also';
            item.focus();
            if(view.height==='60px' && view.color==='green' && view.width==='199px'){
                item.removeAttribute('class');
                item.setAttribute('ready','');
                if(view.height==='60px' && view.color==='purple')document.title='Passed';
            }
        }
        </script>""")

    def test_parent_and_attribute_selectors_track_cascade_and_class_changes(self):
        self.check_script("""
        <title>Waiting</title><style>
          [data-label]{color:red}
          .box>span{color:blue}
          .large>span{color:green}
          [DATA-STATE='off']>[data-label]{font-size:22px}
          #outer > article > span:nth-child(odd){font-weight:700}
          [hidden] > span{color:white}
        </style>
        <main id=outer><article data-state=off class="box large"><span data-label>X</span></article></main>
        <script>
        const label=document.querySelector('[data-label]');
        const style=getComputedStyle(label);
        if(style.color==='green' && style.fontWeight==='700' && style.fontSize==='22px'){
            label.parentElement.classList.remove('large');
            if(style.color==='blue'){
                label.parentElement.removeAttribute('class');
                if(style.color==='red')document.title='Passed';
            }
        }
        </script>
        """)

    def test_offscreen_clipped_panels_do_not_consume_the_rendering_budget(self):
        html = (
            """
        <style>
        aside {position:fixed;overflow:hidden;left:0;top:0;width:100vw;height:100dvh;transform:translateX(-100%)}
        </style>
        <header style="will-change: transform"><aside>"""
            + ("<div>Hidden item</div>" * 770)
            + """</aside></header><main><p>Article body</p></main>
        """
        )
        p = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertIn("Article body", p["text"])
        self.assertNotIn("Hidden item", p["text"])
        self.assertFalse(p["partial"])

    def test_large_scripted_pages_restore_drawers_when_they_open(self):
        html = (
            """
        <style>aside{position:fixed;overflow:hidden;left:0;top:0;width:100vw;height:100dvh;transform:translateX(-100%)}
        aside.shown{transform:translateX(0)}</style>
        <aside>"""
            + ("<div>Menu item</div>" * 760)
            + """</aside>
        <main>Visible article</main>
        <script>
        const drawer=document.querySelector('aside');
        setTimeout(()=>drawer.className='shown',5);
        setTimeout(()=>drawer.className='',15);
        </script>"""
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        steps = [dict(advance=8), dict(advance=12)]
        closed, opened, again = evaluate([dict(case, steps=steps[:i]) for i in range(3)])
        for page in [closed, again]:
            self.assertIn("Visible article", page["text"])
            self.assertNotIn("Menu item", page["text"])
            self.assertFalse(page["partial"])
        self.assertIn("Menu item", opened["text"])

    def test_only_fully_clipped_passive_panels_are_skipped(self):
        html = """
        <style>aside{position:fixed;overflow:hidden;left:0;transform:translateX(-100%)}</style>
        <aside style="transform:translateX(-93%)">Handle</aside>
        <aside style="left:19px">Inside</aside>
        <aside style="overflow:visible">Spill</aside>
        <div style="transform:translateX(60px)"><aside>Relative</aside></div>
        <aside>Outside</aside>
        <div style="position:fixed;overflow:clip;bottom:0;translate:0 100%">Below</div>
        <p>Body</p>
        """
        a, b = evaluate(
            [dict(mode=mode, mask=66, nonce="", html=html) for mode in ("READ", "ACTIVE")]
        )
        for p in (a, b):
            for value in ("Handle", "Inside", "Spill", "Relative", "Body"):
                self.assertIn(value, p["text"])
        for value in ("Below", "Outside"):
            self.assertNotIn(value, a["text"])
            self.assertIn(value, b["text"])

    def test_passive_box_budget_retains_inline_text_and_hidden_groups(self):
        inline = "<span>test</span>" * 760
        hidden = "<div hidden><p>secret</p></div>" * 400
        blocks = "<p>Paragraph</p>" * 750
        first = dict(
            mode="READ", mask=2, nonce="", html=hidden + f"<main>{inline}</main><p>Last</p>"
        )
        second = {**first, "html": blocks + "<p>Last</p>"}
        a, b = evaluate([first, second])
        self.assertIn("Last", a["text"])
        self.assertNotIn("secret", a["text"])
        self.assertNotIn("Last", b["text"])
        self.assertTrue(b["partial"])
        self.assertEqual(b["nodes"], 704)

    def test_named_grid_areas_span_rows_and_flatten_contents(self):
        html = """
        <style>
        section {display:grid;grid-template-columns: [side-start] 12rem [side-end] 24px [body-start] minmax(0,1fr) [body-end];
        grid-template-areas:'menu . heading' 'menu . story'}
        main {display:contents} h2{grid-area:heading} p{grid-area:story} aside{grid-area:menu}
        footer{grid-column:body-start / body-end;grid-row:3}
        </style>
        <section><main><h2>Heading</h2><p>Story</p></main><aside>Nav</aside><footer>End</footer></section>
        """
        case = dict(mode="READ", mask=2, nonce="", html=html)
        result = evaluate([case])[0]
        self.assertEqual(len(result["grids"][0]), 3)
        rows = {item[0]: item[1:3] for item in result["cells"]}
        self.assertEqual(rows["Heading"], [[1, 1], [3, 1]])
        self.assertEqual(rows["Story"], [[2, 1], [3, 1]])
        self.assertEqual(rows["Nav"], [[1, 2], [1, 1]])
        self.assertEqual(rows["End"], [[3, 0], [3, 1]])

    def test_grid_line_pairs_define_implicit_areas_on_each_axis(self):
        html = """
        <style>
        main{display:grid;grid-template-columns:[page-start] 20px [text-start] repeat(4,1fr) [text-end] 20px [page-end];
        grid-template-rows:[copy-start] 20px 40px [copy-end] auto auto}
        main > * {grid-column:text}
        header{grid-row:1;grid-column:page}
        article{grid-row:copy}
        footer{grid-row:4;grid-column:page;grid-column-start:text-start}
        aside{grid-row:3;grid-column-start:page;grid-column-end:text}
        em{grid-row:4;grid-column:1/-1}
        </style>
        <main><header>Top</header><article>Text</article><footer>Links</footer><aside>Aside</aside><em>End</em></main>"""
        for mode in ("READ", "ACTIVE"):
            page = evaluate([dict(mode=mode, mask=67, nonce="", html=html)])[0]
            cells = {item[0]: item[1:3] for item in page["cells"]}
            self.assertEqual(cells["Top"], [[1, 0], [1, 6]])
            self.assertEqual(cells["Text"], [[1, 2], [2, 4]])
            self.assertEqual(cells["Links"], [[4, 0], [2, 5]])
            self.assertEqual(cells["Aside"], [[3, 0], [1, 5]])
            self.assertEqual(cells["End"], [[4, 0], [1, 6]])

    def test_grid_explicit_area_edges_and_longhands_follow_cascade(self):
        html = """
        <style>
        main{display:grid;grid-template-areas:'menu story story' 'menu extras extras'}
        aside{grid-area:menu}
        article{grid-row:story-start/story-end;grid-column:story-start/story-end}
        footer{grid-column-end: 2 !important;grid-area:2/1/3/4}
        p{grid-area:extras;grid-row-start:1;grid-column:3}
        </style>
        <main><aside>Menu</aside><article>Story</article><footer>Links</footer><p>Info</p></main>"""
        page = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        cells = {item[0]: item[1:3] for item in page["cells"]}
        self.assertEqual(cells["Menu"], [[1, 2], [1, 1]])
        self.assertEqual(cells["Story"], [[1, 1], [2, 2]])
        self.assertEqual(cells["Links"], [[2, 1], [1, 1]])
        self.assertEqual(cells["Info"], [[1, 2], [3, 0]])

    def test_grid_area_rejects_nonrectangles_and_out_of_budget_tracks(self):
        css = """<style>article{display:grid;grid-template-areas:'a a' 'a b'}
            #bad{grid-area:a} #span{grid-area:2/1/4/-1} #last{grid-row:3;grid-column:span 2 / 4}
            article{grid-template-columns:60px 1fr 1fr}</style>"""
        case = dict(
            mode="READ",
            mask=2,
            nonce="",
            html=css
            + """
            <article><div id=bad>Rejected</div><div id=span>Full</div><div id=last>Tail</div></article>""",
        )
        result = evaluate([case])[0]
        rows = {item[0]: item[1:3] for item in result["cells"]}
        self.assertNotIn("Rejected", rows)
        self.assertEqual(rows["Full"], [[2, 2], [1, 3]])
        self.assertEqual(rows["Tail"], [[3, 0], [2, 2]])
        self.check_script("""
        <title>Waiting</title><article>Grid</article><script>
        if(CSS.supports('display','contents') && CSS.supports('grid-template-areas','"main . right"') &&
           !CSS.supports('grid-template-areas','"a a" "a b"')&&
           !CSS.supports('grid-template-areas','"a" "a b"')&&
           !CSS.supports('grid-template-areas','"'+('a '.repeat(33))+'"'))document.title='Passed';
        </script>""")

    def test_select_popup_cancels_or_commits_without_touching_disabled_choices(self):
        html = """
        <title>Waiting</title><p>Select a color</p><select>
        <option value=a>Apple</option><option disabled value=b>Banana</option>
        <option value=c>Cherry</option><option value=d>Date</option></select>
        <script>
        const s=document.querySelector('select');
        s.addEventListener('input',()=>document.title=s.value+' input');
        s.addEventListener('change',()=>document.title+=' change');
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, rect=[25, 130, 220, 36])
        starts = ["Tab", "Enter"]
        opened, cancel, choose, mouse, quick, typed = evaluate(
            [
                {**case, "keys": seq}
                for seq in (
                    starts,
                    starts + ["Down", "Escape"],
                    starts + ["Down", "Enter"],
                    starts + [{"click": "Date"}],
                    ["Tab", "End"],
                    ["Tab", "c"],
                )
            ]
        )
        self.assertIn("Banana", opened["text"])
        self.assertNotIn("Cherry", cancel["text"])
        self.assertEqual(cancel["title"], "Waiting")
        for r, v in ((choose, "c"), (mouse, "d"), (quick, "d"), (typed, "c")):
            self.assertEqual(r["title"], v + " input change")
            self.assertNotIn("Banana", r["text"])

    def test_long_select_can_page_and_escape_does_not_close_the_dialog(self):
        options = "".join(f"<option>Item {n}</option>" for n in range(48))
        html = f"""<title>Pick</title><dialog><select>{options}</select><button>OK</button></dialog>
            <script>document.querySelector('dialog').showModal()</script>"""
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="", rect=[22, 299, 150, 30])
        opened, closed, last = evaluate(
            [
                {**page, "keys": keys}
                for keys in (
                    ["Enter", "End"],
                    ["Enter", "End", "Escape"],
                    ["Enter", "End", "Enter"],
                )
            ]
        )
        self.assertIn("Item 47", opened["text"])
        self.assertNotIn("Item 30", opened["text"])
        self.assertIn("Item 0", closed["text"])
        self.assertIn("OK", closed["text"])
        self.assertIn("Item 47", last["text"])
        self.assertNotIn("Item 0", last["text"])

    def test_select_values_do_not_conflate_duplicate_option_values(self):
        self.check_script("""
        <title>Waiting</title><form><select name=choose id=select>
        <optgroup disabled><option value=z>Disabled</option></optgroup>
        <option value=a>Alpha</option><option value=a selected>Second</option>
        </select></form><script>
        const s=document.querySelector('select');
        const options=s.options;
        let calls=0;
        s.addEventListener('change',()=>calls++);
        const initial=s.type==='select-one'&&s.selectedIndex===2&&options.item(2).selected&&s.value==='a';
        s.value='a';
        const first=s.selectedIndex===1&&s.selectedOptions[0].text==='Alpha';
        s.value='unknown';
        const none=s.selectedIndex===-1&&s.value===''&&!new FormData(s.form).has('choose');
        const next=new Option('  Extra  fruit  ','pear');
        s.add(next);
        next.selected=true;
        const final=next.index===3&&s.length===4&&options.length===4&&s.value==='pear'&&
            new FormData(s.form).get('choose')==='pear'&&s.selectedOptions[0].text==='Extra fruit';
        s.remove(3);
        if(initial&&first&&none&&final&&options.length===3&&s.selectedIndex===2&&!calls)
            document.title='Passed';
        </script>""")

    def test_multiple_select_submits_only_enabled_options_in_tree_order(self):
        self.check_script("""
        <title>Waiting</title><form><select name=colors multiple>
        <option>Red</option><option disabled selected>Black</option>
        <optgroup disabled><option selected>Pink</option></optgroup>
        <option selected>Blue</option></select></form><script>
        const s=document.querySelector('select');
        s.options[0].selected=true;
        const before=new FormData(s.form).getAll('colors').join('|');
        s.options[3].selected=false;
        if(s.type==='select-multiple'&&before==='Red|Blue'&&s.value==='Red'&&s.selectedOptions.length===3&&
            new FormData(s.form).getAll('colors').join('|')==='Red')document.title='Passed';
        </script>""")

    def test_textless_colored_box_and_root_height_survive_resize(self):
        html = """<title>Shapes</title><style>html{height:100%}body{height:inherit;margin:0}
        div{background-color:green;width:50%;height:50%}</style><div></div>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        wide = {**case, "steps": [dict(event="RESIZE\t940\t610\t0")]}
        flat = {**case, "html": html.replace("height:50%", "height:0")}
        initial, resized, empty = evaluate([case, wide, flat])
        self.assertIn([None, 450], initial["boxes"])
        self.assertIn([None, 610], resized["boxes"])
        self.assertIn(["50%", "50%"], initial["boxes"])
        self.assertEqual(initial["title"], "Shapes")
        self.assertEqual(empty["title"], "Page summary")

    def test_calculated_breakpoints_use_initial_font_size_and_validate_units(self):
        html = """
        <title>Waiting</title><style>html{font-size:30px}
        @media (width < calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem)){#narrow{display:none}}
        </style><p id=narrow>Large</p><p>Other</p><script>
        const invalid=['(width < calc(900))','(width < calc(900px + 3%))','(width > calc(2rem / 0))'];
        if(!invalid.some(q=>matchMedia(q).matches) && matchMedia('(width:50rem)').matches &&
            matchMedia('(width >= calc(1rem * 2 + 15rem + 2rem + 31rem))').matches &&
            matchMedia('(max-width: clamp(700px, 52rem, 910px))').matches)
              document.title='Passed';
        </script>"""
        case = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(event="RESIZE\t1120\t440\t0")]
        )
        r = evaluate([case])[0]
        self.assertEqual(r["title"], "Passed")
        self.assertNotIn("Large", r["before"])
        self.assertIn("Large", r["text"])

    def test_nested_style_rules_keep_the_parent_scope_and_source_order(self):
        html = r"""
        <title>Waiting</title><style>
        .section, #special {
            width:301px;
            &.primary {width:302px}
            > .direct{height:45px}
            .item{width:63px;&.enabled{width:99px}}
            & .hide{display:none}
            @media (max-width:1px){display:none}
            @supports (display:grid) { .badge{height:19px} }
            @supports (display:unsupported){display:none}
            height:201px;
        }
        .section .item {width:34px}
        .wrap{width:180px; &{width:221px} width:210px}
        </style>
        <div class="section primary"><div class=direct>Immediate</div>
        <div class=wrap><div class=direct>Nested</div><div class=hide>Hidden text</div></div>
        <p class="item enabled">Enabled item</p><p class=item>Other item</p>
        <p class=badge>Badge</p></div><div id=special>Other root</div>
        <div class=hide>Visible text</div>
        <script>
        const width=s=>getComputedStyle(document.querySelector(s)).width;
        const height=s=>getComputedStyle(document.querySelector(s)).height;
        if(width('.section')==='302px'&&width('.wrap')==='210px'&&height('.wrap .direct')!=='45px'&&
           height('.section')==='201px'&&width('p.item.enabled')==='99px'&&width('p.item:not(.enabled)')==='63px')
           document.title='Passed';
        </script>"""
        case = dict(mode="ACTIVE", mask=67, nonce="", html=html)
        active, passive = evaluate([case, dict(case, mode="READ")])
        self.assertEqual(active["title"], "Passed", active)
        for page in [active, passive]:
            self.assertIn("Visible text", page["text"])
            self.assertNotIn("Hidden text", page["text"])
            self.assertEqual(page["boxes"].count([None, 45]), 1)
            for box in [[302, 201], [301, 201], [210, None], [63, None], [99, None], [None, 19]]:
                self.assertIn(box, page["boxes"], page)

    def test_nested_style_media_and_shadow_selectors_follow_resize(self):
        html = """
        <style>.row { display:block;
            @media (min-width:900px){ & .small{display:none} }
            @media (max-width:899px){ .wide{display:none} }
        }</style>
        <div class=row><p class=small>Compact</p><p class=wide>Expanded</p></div>
        <div class=fold><template shadowrootmode=closed>
            <style>:host(.fold){ & > .inner{display:none} }</style>
            <p class=inner>Private hidden row</p><p>Component</p></template></div>
        <p class=inner>Outer row</p>"""
        case = dict(mode="READ", mask=2, nonce="", html=html)
        small, large = evaluate([case, dict(case, steps=[dict(event="RESIZE\t960\t525\t0")])])
        for page in [small, large]:
            self.assertIn("Outer row", page["text"])
            self.assertIn("Component", page["text"])
            self.assertNotIn("Private hidden row", page["text"])
        self.assertIn("Compact", small["text"])
        self.assertNotIn("Expanded", small["text"])
        self.assertNotIn("Compact", large["text"])
        self.assertIn("Expanded", large["text"])

    def test_nested_style_limits_and_quoted_braces_do_not_swallow_siblings(self):
        base = r"""<style>
        .target {font-family:"escaped }{ and ; quotes";--label:'{}';
          &.off {display:none} width:183px}
        .outside{height:37px}</style>
        <div class=target>Value</div><div class=outside>Final</div>"""
        many = "".join(".a%d{display:none}" % i for i in range(610))
        deep = ".a{" * 8 + "display:none;" + "}" * 8
        case = dict(mode="READ", mask=2, nonce="", html=base)
        normal, capped, nested = evaluate(
            [
                case,
                dict(case, html=base.replace(".outside{", ".target{" + many + "}.outside{")),
                dict(case, html=base.replace(".outside{", ".target{" + deep + "}.outside{")),
            ]
        )
        for page in [normal, capped, nested]:
            self.assertIn("Final", page["text"])
            self.assertIn("Value", page["text"])
            self.assertIn([None, 37], page["boxes"])
            self.assertIn([183, None], page["boxes"])
        self.assertFalse(normal["partial"])
        self.assertTrue(capped["partial"])
        self.assertTrue(nested["partial"])

    def test_inactive_media_do_not_crowd_out_visible_rules(self):
        other = "".join(f".focus{{margin:{i}px}}" for i in range(810))
        html = f"""<style>@media print{{{other}}}.late{{display:none}}</style>
            <p class=focus>Current</p><p class=late>Hidden</p>"""
        case = dict(mode="READ", mask=2, nonce="", html=html)
        result = evaluate([case])[0]
        self.assertIn("Current", result["text"])
        self.assertNotIn("Hidden", result["text"])

    def test_deferred_media_keep_cascade_order_across_resizes(self):
        html = """<style>.wide,.last{display:none}
            @media (min-width:900px){.wide,.first,.last{display:block}.first{display:none}}
            .last{display:none}
            @media (min-width:1000px){.last{display:block}}
            </style><div class=first>Small</div><div class=wide>Wide</div><div class=last>Last</div>"""
        case = dict(mode="READ", mask=2, nonce="", html=html)
        steps = [dict(event=f"RESIZE\t{width}\t430\t0") for width in (960, 1070, 890, 1100)]
        results = evaluate([{**case, "steps": steps[:n]} for n in range(5)])
        self.assertEqual(
            [" ".join(item["text"].split()) for item in results],
            ["Small", "Wide", "Wide Last", "Small", "Wide Last"],
        )

    def test_static_selectors_preserve_interactions_and_late_rules(self):
        unused = "".join(f".box[data-index='{i}'] .detail{{height:10px}}" for i in range(900))
        html = f"""<style>{unused}.detail{{display:none}}details[open] .detail{{display:block}}
            .irrelevant{{display:none}}</style><details class=box data-index=42><summary>More</summary>
            <p class=detail>Shown</p></details><div class=irrelevant>Excluded</div>"""
        case = dict(mode="READ", mask=2, nonce="", html=html, keys=[{"click": "More"}])
        result = evaluate([case])[0]
        self.assertNotIn("Excluded", result["text"])
        self.assertNotIn("Shown", result["before"])
        self.assertIn("Shown", result["text"])

    def test_large_stylesheet_single_class_rules_and_theme_variables(self):
        unused = "".join(f".c{i}{{height:{i}px}}" for i in range(900))
        variables = "".join(f"--token{i}:black;" for i in range(384))
        self.check_script(
            "<title>Waiting</title><style>"
            + unused
            + ":root{"
            + variables
            + "--ink:blue}"
            + """.color{color:var(--ink)}#target{width:24px}.color{width:12px}
            </style><div class=color id=target>text</div><script>
            const current=getComputedStyle(document.getElementById('target'));
            if(current.color==='blue' && current.width==='24px')document.title='Passed';
            </script>"""
        )

    def test_replacing_a_focused_control_refreshes_click_targets(self):
        html = """
        <title>Waiting</title><p>Focus</p><button id=first>One</button>
        <script>
        const old=document.getElementById('first');
        old.addEventListener('click',()=>{
            const next=document.createElement('button');
            next.textContent='Two';
            next.addEventListener('click',()=>{
                if(document.activeElement===next&&!old.isConnected)document.title='Passed';
            });
            old.remove();
            document.body.appendChild(next);
        });
        </script>
        """
        page = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, keys=[{"click": "One"}, {"click": "Two"}]
        )
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Passed")
        self.assertNotIn("One", result["text"])
        self.assertIn("Two", result["text"])

    def test_live_computed_values_refresh_after_ancestor_changes(self):
        self.check_script("""
        <title>Waiting</title><style>
          #sample {color:var(--ink, black)}
          .bright {--ink:tomato}
        </style>
        <div id=holder><span id=sample>Reading styles</span></div>
        <script>
        const holder=document.getElementById('holder');
        const el=document.getElementById('sample');
        const view=getComputedStyle(el);
        const first=view.color;
        holder.className='bright';
        const second=view.getPropertyValue('COLOR');
        const same=getComputedStyle(el);
        const changed=Reflect.set(view,'color','red');
        const still=same.color;
        const token=view.getPropertyValue('--ink');
        holder.className='';
        el.style.fontSize='23px';
        if(first==='black'&&second==='tomato'&&!changed&&still==='tomato'&&token==='tomato'&&
           same.color==='black'&&view.fontSize==='23px'&&view[0]===view.item(0)&&
           'fontSize' in view&&[...view].includes('color'))document.title='Passed';
        </script>
        """)

    def test_style_properties_preserve_case_and_nested_fallbacks(self):
        self.check_script("""
        <title>Waiting</title><article id=sample>Example</article>
        <script>
        const el=document.getElementById('sample');
        el.style.setProperty('--Size','1.25');
        el.style.setProperty('--size','0.5');
        el.style.setProperty('--Next','var(--Next)');
        el.style.fontSize='var(--missing,calc(var(--Size) * 1rem))';
        el.style.color='var(--Next, rgb(5, 6, 7))';
        el.style.border='1px solid red';
        el.style.borderInlineStartWidth='3px';
        el.style.borderStartStartRadius='6px';
        const s=getComputedStyle(el);
        if(s.fontSize==='20px' && s.color==='rgb(5, 6, 7)' &&
           s.borderLeftWidth==='3px' && s.borderRightWidth==='1px' &&
           s.borderTopLeftRadius==='6px' && el.style.getPropertyValue('--Size')==='1.25')
            document.title='Passed';
        </script>
        """)

    def test_form_data_entries_and_private_field_exclusion(self):
        self.check_script("""
        <title>Waiting</title><form>
        <input name=q value=tea><input name=ignore disabled>
        <input type=checkbox name=keep checked><input type=checkbox name=skip>
        <input type=password name=private><input type=file name=file>
        <input name=q value=water>
        <button name=go value=yes>Go</button></form>
        <script>
        const form=document.forms[0];
        let count=0;
        form.addEventListener('formdata',e=>{count++;e.formData.append('n','4');});
        const data = new FormData(form,form.querySelector('button'));
        const ok=data.getAll('q').join('/')==='tea/water' && data.get('go')==='yes';
        data.set('q','apple drink');
        if(ok && count===1 && new URLSearchParams(data).toString()==='q=apple+drink&keep=on&go=yes&n=4')
            document.title='Passed';
        </script>
        """)

    def test_loading_and_permission_messages_do_not_replace_live_dom(self):
        html = '<title>Reports</title><div></div><script src="/app.js"></script>'
        stub = "document.querySelector('div').textContent='Page rendered';"
        pages = [
            dict(mode="ACTIVE", mask=32, nonce="", html=html, stub=stub),
            dict(mode="READ", mask=32, nonce="", html=html, external=True),
            dict(
                mode="ACTIVE",
                mask=32,
                nonce="",
                html=html.replace("/app.js", "https://cdn.example.com/app.js"),
                external=True,
            ),
            dict(mode="STYLED", mask=0, nonce="", html=html),
        ]
        live, quiet, no_assets, restricted = evaluate(pages)
        self.assertEqual(live["first"], "Loading page")
        self.assertEqual(live["text"], "Page rendered")
        self.assertEqual(live["title"], "Reports")
        self.assertIn("Site controls", quiet["text"])
        self.assertIn("Run scripts", quiet["text"])
        self.assertIn("Site controls", no_assets["text"])
        self.assertIn("Load external", no_assets["text"])
        self.assertNotIn("Run scripts", restricted["text"])
        for value in (quiet, no_assets, restricted):
            self.assertEqual(value["title"], "Page summary")
            self.assertEqual(value["requests"], [])

    def test_focusing_the_address_bar_does_not_repaint_an_unfocused_page(self):
        for mode in ("READ", "ACTIVE"):
            case = dict(
                mode=mode,
                mask=66,
                nonce="",
                html="<p>Keep this frame</p>",
                steps=[dict(event="BLUR")],
            )
            page = evaluate([case])[0]
            self.assertEqual(page["draws"], 1)
            self.assertEqual(page["text"], "Keep this frame")

    def test_script_startup_shows_progress_until_render_or_a_bounded_fallback(self):
        html = """<title>Updates</title><div></div><script>
        setTimeout(() => document.querySelector("div").textContent="News loaded",45);
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        stalled = dict(case, html=html.replace("45", "60000"))
        live, empty, pending = evaluate(
            [
                dict(case, steps=[dict(advance=50)]),
                dict(stalled, steps=[dict(advance=2000)]),
                dict(stalled, steps=[dict(advance=350), dict(event="RESIZE\t720\t405\t0")]),
            ]
        )
        self.assertIn("Opening", live["before"])
        self.assertEqual(live["title"], "Updates")
        self.assertEqual(live["text"], "News loaded")
        self.assertEqual(empty["title"], "Page summary")
        self.assertEqual(pending["title"], "Loading page")

    def test_labelled_password_stays_empty_and_control_reset_is_inline(self):
        html = """<style>a{border:0;padding:0;display:inline}</style>
        <p>Click <a href="/news">here</a> for articles.</p>
        <label for=p>Access key</label><input id=p type=password value=hidden>"""
        result = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertTrue(result["password"])
        self.assertNotIn("hidden", result["text"])
        self.assertNotIn("unavailable", result["text"])
        self.assertLessEqual(result["nodes"], 5)

    def test_relative_calculations_wait_for_the_containing_box(self):
        html = """
        <style>
        .outer{width:300px}
        .inner{width:calc(100% + 6px);height:clamp(20px,calc(50% - 1rem),80px)}
        .invalid{width:calc(2% * 8px);height:calc(50% / 0)}
        .absolute{width:calc(1rem + 4px);height:calc(10vh + 4px)}
        </style>
        <div class=outer><div class=inner>Hi</div></div>
        <div class=invalid>Broken</div><div class=absolute>OK</div>
        """
        sizes = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]["boxes"]
        self.assertIn([300, None], sizes)
        self.assertIn(
            [
                {"calc": [[0, 1], [6, 0], "add"]},
                {"calc": [[20, 0], [0, 0.5], [16, 0], "sub", [80, 0], "clamp"]},
            ],
            sizes,
        )
        self.assertIn([20, 49], sizes)
        self.assertEqual(len(sizes), 3)

    def test_single_color_vectors_share_geometry_without_sharing_color(self):
        image = '<svg fill="currentColor" style="vertical-align:middle" width="12" height="12"><path d="M0 0 L10 0 L10 10 Z"/></svg>'
        two = image.replace("/>", ' stroke="#004400"/>')
        html = f'<p>Icons</p><div style="color:#aabbcc">{image}</div><div style="color:#332211">{image}</div><div>{two}</div>'
        page = evaluate([dict(mode="READ", mask=18, nonce="", html=html, image=True)])[0]
        self.assertEqual(len(page["vectors"]), 2)
        self.assertEqual(page["tints"], [0xFFAABBCC, 0xFF332211, None])
        self.assertIn('stroke="#004400"', page["vectors"][1])

    def test_generated_vectors_serialize_current_color_once_and_inherit_the_cascade(self):
        html = """<html><body style="color:#334455"><main></main><style>path.accent{color:#345678}</style><script>
const ns='http://www.w3.org/2000/svg';
const icon=document.createElementNS(ns,'svg');
icon.setAttribute('viewBox','0 0 24 24');
icon.setAttribute('width','16');
icon.setAttribute('height','16');
icon.setAttribute('fill','currentColor');
const stroke=document.createElementNS(ns,'path');
stroke.setAttribute('d','M2 2L22 2L22 22L2 22Z');
icon.appendChild(stroke);
const other=stroke.cloneNode();
other.setAttribute('color','#56789a');
icon.appendChild(other);
const accent=other.cloneNode();
accent.setAttribute('class','accent');
icon.appendChild(accent);
document.querySelector('main').appendChild(icon);
</script></body></html>"""
        active = evaluate([dict(mode="ACTIVE", mask=67, nonce="", html=html, image=True)])[0]
        self.assertTrue(active["vectors"])
        root = ElementTree.fromstring(active["vectors"][-1])
        self.assertEqual(root.attrib["color"], "#334455")
        self.assertEqual(root.attrib["fill"], "currentColor")
        self.assertNotIn("color", root[0].attrib)
        self.assertEqual(root[1].attrib["color"], "#56789a")
        self.assertEqual(root[2].attrib["color"], "#345678")

    def test_css_color_functions_and_calculated_channels(self):
        html = """
        <style>body{--dark:1;--tone:calc(25 + 230 * var(--dark));color:#2468bc}</style>
        <div style="color:rgb(var(--tone),var(--tone),var(--tone));background:royalblue">a</div>
        <div style="color:rgb(100% 0% 50% / 25%);background:hsla(0.5turn,100%,50%,.5)">b</div>
        <div style="color:hwb(120deg 0% 0%);background:cornsilk">c</div>
        <div style="color:oklab(100% 0 0);background:oklch(62.7955% 0.25768 29.234)">d</div>
        <div style="color:color(srgb .5 0 1);background:color(srgb-linear 0.2158605001 0 1)">e</div>
        """
        page = evaluate([dict(mode="READ", mask=3, nonce="", html=html)])[0]
        self.assertEqual(
            page["paints"],
            [
                [0xFFFFFFFF, 0xFF4169E1],
                [0x40FF0080, 0x8000FFFF],
                [0xFF00FF00, 0xFFFFF8DC],
                [0xFFFFFFFF, 0xFFFF0000],
                [0xFF8000FF, 0xFF8000FF],
            ],
        )

    def test_css_color_mixing_and_invalid_inputs(self):
        html = """
        <style>body{color:#2468bc}</style>
        <div style="background:color-mix(in srgb,currentColor 25%,transparent)">a</div>
        <div style="color:color-mix(in srgb,red,blue);background:color-mix(in srgb,red 20%,blue 20%)">b</div>
        <div style="color:color-mix(in srgb,red 90%,blue 90%);background:color-mix(in srgb,red 0%,blue 0%)">c</div>
        <div style="color:rgb(1 2);background:rgb(20px 30 40)">d</div>
        <div style="color:rgb(calc(1/0) 2 3);background:color-mix(in srgb,red 150%,blue)">e</div>
        """
        page = evaluate([dict(mode="READ", mask=3, nonce="", html=html)])[0]
        self.assertEqual(
            page["paints"],
            [
                [0xFF2468BC, 0x402468BC],
                [0xFF800080, 0x66800080],
                [0xFF800080, 0],
                [0xFF2468BC, 0],
                [0xFF2468BC, 0],
            ],
        )

    def test_custom_property_reset_inheritance_and_empty_values(self):
        html = """
        <style>
        body{color:navy;--base:orange}
        div{color:var(--base,red)}
        .light{--base:initial;--dark:1;--tone:calc(25 + 230 * var(--dark));--label:var(--base,rgba(var(--tone),var(--tone),var(--tone),.7));color:var(--label)}
        .inherit{--base:yellow;--base:inherit}
        .clear{--base:INITIAL !important;--base:black}
        .reset{--base:unset}
        .empty{--base:}
        </style>
        <div class=light>one</div>
        <div class=inherit>two</div>
        <div class=clear>three</div>
        <div class=reset>four</div>
        <div class=empty>five</div>
        """
        page = evaluate([dict(mode="READ", mask=3, nonce="", html=html)])[0]
        self.assertEqual(
            [ink for ink, _ in page["paints"]],
            [0xB3FFFFFF, 0xFFFFA500, 0xFFFF0000, 0xFFFFA500, 0xFF000080],
        )

    def test_shared_theme_properties_preserve_cascade_and_inline_scope(self):
        palette = "".join(f"--swatch{i}:navy;" for i in range(600))
        html = (
            "<style>.surface{" + palette + "--x:red;--locked:teal!important}"
            ".tone{--x:green;--locked:blue}.surface span{display:block;color:var(--x)}.base{color:var(--swatch599)}"
            ".surface .key{color:var(--locked)}</style>"
            "<div class='surface tone'><span>A</span><span class='key'>B</span>"
            "<div class='surface base'>C</div><span style='--x:orange'>D</span>"
            "<span style='--x:initial;color:var(--x, purple)'>E</span><span>F</span></div>"
        )
        for mode in ("READ", "ACTIVE"):
            page = evaluate([dict(mode=mode, mask=3, nonce="", html=html)])[0]
            self.assertEqual(
                [ink for ink, _ in page["paints"]],
                [0xFF008000, 0xFF008080, 0xFF000080, 0xFFFFA500, 0xFF800080, 0xFF008000],
            )

    def test_inheritance_uses_computed_color_and_preserves_explicit_mixes(self):
        html = """
        <style>
        body {color:blue}
        .tint {color:color-mix(in srgb,currentColor,red)}
        div {background:color-mix(in srgb,currentColor 50%,transparent)}
        </style>
        <section class=tint>
          <div>a</div><div style="color:inherit">b</div>
          <div class=tint>c</div>
        </section>
        <div>d</div>
        """
        page = evaluate([dict(mode="READ", mask=3, nonce="", html=html)])[0]
        self.assertEqual(
            page["paints"],
            [
                [0xFF800080, 0x80800080],
                [0xFF800080, 0x80800080],
                [0xFFC00040, 0x80C00040],
                [0xFF0000FF, 0x800000FF],
            ],
        )

    def test_gradient_layers_resolve_current_color_direction_and_relative_units(self):
        html = """
        <style>
        body {color:#302055;--sky:#135778}
        .lead {background:radial-gradient(48rem 30rem at 85% 0%,color-mix(in srgb,white 20%,transparent),transparent 70%), linear-gradient(160deg,currentColor,var(--sky) 45%,navy)}
        .edge {background-image:linear-gradient(to top right,red 0 25%,blue 25% 80%)}
        .empty {background:linear-gradient(transparent,transparent)}
        </style>
        <div class=lead>Intro</div><div class=edge>Edge</div><div class=empty>Empty</div>"""
        page = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertEqual(len(page["gradients"]), 2)
        (light, base), (edge,) = page["gradients"]
        self.assertEqual(light["radial"]["position"], ["85%", "0%"])
        self.assertEqual(light["radial"]["size"], [768, 480])
        self.assertEqual(light["stops"], [[0x33FFFFFF, None], [0, "70%"]])
        self.assertEqual(base["angle"], 160)
        self.assertEqual(
            base["stops"], [[0xFF302055, None], [0xFF135778, "45%"], [0xFF000080, None]]
        )
        self.assertEqual(edge["corner"], [1, -1])
        self.assertEqual([x[1] for x in edge["stops"]], [0, "25%", "25%", "80%"])
        self.assertEqual(page["requests"], [])

    def test_gradient_limits_and_image_layer_order(self):
        html = """
        <div style="background-image:linear-gradient(.25turn,red,blue),url(/a.png),linear-gradient(to left,#eef,#ffe)">Layers</div>
        <div style="background-image:linear-gradient(red,blue,red,blue,red,blue,red,blue,red)">Long</div>
        <div style="background-image:radial-gradient(circle -20px,red,blue)">Bad</div>
        <div style="background-image:linear-gradient(to left right,red,blue)">Bad</div>"""
        page = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertEqual(len(page["gradients"]), 1)
        self.assertEqual(
            [(x["angle"], x["index"]) for x in page["gradients"][0]], [(90, 0), (270, 2)]
        )

    def test_multiple_background_positions_share_the_same_resource(self):
        html = """
        <div style="background:url(marker.png) no-repeat 20% center,linear-gradient(red,blue),url(marker.png) no-repeat 80% center;background-size:48px 48px">Banner</div>"""
        case = dict(mode="READ", mask=10, nonce="", html=html, binary="image/png", image=True)
        page = evaluate([case])[0]
        self.assertEqual(page["requests"], ["IMAGE https://example.org/marker.png"])
        left, right = page["textures"][0]
        self.assertEqual(
            [left["index"], page["gradients"][0][0]["index"], right["index"]], [0, 1, 2]
        )
        self.assertEqual(left["image"], right["image"])
        self.assertEqual(left["position"], ["20%", "50%"])
        self.assertEqual(right["position"], ["80%", "50%"])
        self.assertEqual(left["size"], [48, 48])
        self.assertEqual(right["size"], [48, 48])

    def test_vector_paints_resolve_only_color_tokens(self):
        html = """
        <p>Theme</p><div style="--ink:rgb(8,96,226);--unsafe:url(#x);">
          <svg width="20" height="20" color="#ccc">
              <rect width="20" height="20" fill="var(--ink)" stroke="var(--unsafe)"/>
              <path fill="var(--not-set, #040506)" d="M0 0 L1 0"/>
          </svg>
        </div>
        """
        page = evaluate([dict(mode="READ", mask=18, nonce="", html=html, image=True)])[0]
        self.assertEqual(len(page["vectors"]), 1)
        vector = page["vectors"][0]
        self.assertIn('fill="#0860e2"', vector)
        self.assertIn('fill="#040506"', vector)
        self.assertIn('stroke="var(--unsafe)"', vector)
        self.assertNotIn("url(#x)", vector)

    def test_same_origin_masks_share_resources_and_ignore_blocked_images(self):
        html = (
            "<p>Images</p>"
            + "".join(f'<img src="https://elsewhere.org/{i}">' for i in range(16))
            + """
        <div style="background:#318fed;mask-image:url(/icons?name=menu)"></div>
        <div style="background:#6e8df1;mask-image:url(https://example.org/icons?name=menu)"></div>
        """
        )
        yes, no = evaluate(
            [
                dict(mode="READ", mask=m, nonce="", html=html, image=True, stub="PHN2Zy8+")
                for m in (10, 2)
            ]
        )
        self.assertEqual(yes["requests"], ["IMAGE https://example.org/icons?name=menu"])
        self.assertEqual([mask[0] for mask in yes["masks"]], [0xFF318FED, 0xFF6E8DF1])
        self.assertEqual(no["masks"], [])
        self.assertEqual(no["requests"], [])

    def test_alpha_masks_need_data_image_permission_and_a_solid_fill(self):
        html = """
        <p>Icons</p>
        <div style="background:currentColor;color:#246bad;-webkit-mask:url('data:image/svg+xml,%3Csvg%2F%3E') no-repeat center / contain"></div>
        <div style="mask-image:url(https://different.example.org/b.svg);background:#dd4455"></div>
        """
        yes, no = evaluate(
            [dict(mode="READ", mask=m, nonce="", html=html, image=True) for m in (18, 2)]
        )
        self.assertEqual(yes["masks"], [[0xFF246BAD, "contain", "no-repeat", None]])
        self.assertEqual(no["masks"], [])
        self.assertEqual(yes["requests"] + no["requests"], [])

    def test_opening_a_popover_preserves_the_surrounding_control_row(self):
        page = dict(
            mode="READ",
            mask=2,
            nonce="",
            html="""
        <div><button popovertarget=panel>More</button> <button>Options</button>
        <div id=panel popover>Popover</div></div>
        """,
        )
        before, opened, closed = evaluate(
            [
                page,
                dict(page, keys=[{"click": "More"}]),
                dict(page, keys=[{"click": "More"}, "Escape"]),
            ]
        )
        self.assertIn("Popover", opened["text"])
        self.assertEqual(len(before["groups"]), 1)
        self.assertEqual(before["groups"][0], opened["groups"][0])
        self.assertEqual(opened["groups"][1][0], "column")
        self.assertEqual(before["groups"], closed["groups"])

    def test_inline_controls_wrap_in_groups_between_blocks(self):
        html = """
        <button>First</button> <button>Second</button><hr>
        <button>Third</button> <button>Fourth</button>
        <p>Separate</p>
        <button style="display:block">Fifth</button><button>Sixth</button>
        """
        page = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertEqual(len(page["groups"]), 2)
        self.assertIn("Sixth", page["text"])

    def test_open_hint_is_excluded_from_the_invoking_buttons_text(self):
        html = """
        <button popovertarget=tip>Help<span popover=hint id=tip>Hint</span></button>
        """
        opened = evaluate(
            [dict(mode="READ", mask=2, nonce="", html=html, keys=[{"click": "Help"}])]
        )[0]
        self.assertEqual(opened["text"].count("Hint"), 1)
        self.assertIn("Help", opened["text"])

    def test_stack_level_is_limited_to_positioned_boxes_and_flex_or_grid_items(self):
        html = """
        <div style="z-index:90">ordinary</div>
        <div style="position:relative;z-index:+3">raised</div>
        <div style="display:grid"><div style="z-index:-1">grid</div></div>
        <div style="display:flex"><div style="z-index:5">flex</div></div>
        <div style="position:absolute;z-index:4000000000">clamped</div>
        <div style="isolation:isolate">group</div>
        <div style="position:fixed;z-index:auto">fixed</div>
        <div style="position:relative;z-index:1.5">bad</div>
        """
        page = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertEqual(page["ranks"], [3, -1, 5, 2147483646, 0, 0])

    def test_implicit_popover_insets_use_the_triggering_button(self):
        def anchor(style):
            page = dict(
                mode="READ",
                mask=2,
                nonce="",
                keys=[{"click": "More"}],
                html=f"""
                <style>[popover]{{position:absolute;inset:unset;margin:0;{style}}}</style>
                <div><button popovertarget=panel>More</button></div>
                <div id=panel popover>Popover</div>
                """,
            )
            return evaluate([page])[0]["placements"]

        (item,) = anchor("bottom:calc(anchor(top) + 1.25rem);justify-self:anchor-center")
        self.assertGreater(item["source"], 0)
        self.assertEqual(item["x"], {"from": 1, "to": 1, "shift": 0})
        self.assertEqual(item["y"], {"from": 0, "to": 2, "shift": -20})
        (item,) = anchor("left:calc(anchor(right) - 4px);top:anchor(bottom)")
        self.assertEqual(item["x"], {"from": 2, "to": 0, "shift": -4})
        self.assertEqual(item["y"], {"from": 2, "to": 0, "shift": 0})
        for style in [
            "left:anchor(bottom)",
            "top:anchor(bad)",
            "position-anchor:--other;top:anchor(top)",
        ]:
            self.assertEqual(anchor(style), [])

    def test_closed_popovers_and_declarative_controls_work_without_scripts(self):
        html = """
        <p>Page</p>
        <button popovertarget=panel>More</button>
        <div id=panel popover>Extra information</div>
        <div popover=manual>Form sent</div>
        """
        page = dict(mode="READ", mask=2, nonce="", html=html)
        opened, closed, escaped = evaluate(
            [
                dict(page, keys=[{"click": "More"}]),
                dict(page, keys=[{"click": "More"}, {"click": "More"}]),
                dict(page, keys=[{"click": "More"}, "Escape"]),
            ]
        )
        self.assertNotIn("Form sent", opened["text"])
        self.assertNotIn("Extra information", opened["before"])
        self.assertIn("Extra information", opened["text"])
        for result in (closed, escaped):
            self.assertNotIn("Extra information", result["text"])

    def test_popover_modes_and_cancelable_events(self):
        self.check_script("""
        <title>Waiting</title><p>Events</p>
        <div popover=manual id=m>Manual</div>
        <div popover id=a>Auto</div>
        <div popover=hint id=b>Hint</div>
        <script>
        const [m,a,b]=['m','a','b'].map(id=>document.getElementById(id));
        if(m.popover!=='manual'||a.popover!=='auto'||getComputedStyle(b).display!=='none')throw Error();
        m.showPopover();
        a.showPopover();
        b.showPopover();
        if(document.querySelectorAll(':popover-open').length!==3)throw Error();
        b.hidePopover();
        b.addEventListener('beforetoggle',e=>{
            if(e.newState==='open'&&e.oldState==='closed')e.preventDefault();
        });
        if(b.togglePopover(true))throw Error();
        a.popover='manual';
        if(a.matches(':popover-open')||!m.matches(':popover-open'))throw Error();
        m.remove();
        if(!m.matches(':popover-open')&&!document.querySelector(':popover-open'))document.title='Passed';
        </script>
        """)

    def test_percentage_hints_apply_to_whole_columns_once(self):
        html = """
        <table><tr><td width="25%"></td><td><input></td><td width="25%">About</td></tr></table>
        """
        page = evaluate([dict(mode="READ", mask=0, html=html, nonce="")])[0]
        self.assertEqual(page["grids"], [[{"fr": 25}, {"fr": 50}, {"fr": 25}]])

    def test_table_tracks_share_cell_widths_and_honor_spans(self):
        html = """
        <table cellpadding=0 cellspacing=0>
          <caption>Totals</caption>
          <tr><th rowspan=2>Rank<th colspan=2>Details
          <tr><th>Topic<th>Votes
          <tr bgcolor="#ccddff"><td>1<td>A story with a long title<td>24
        </table>
        """
        result = evaluate([dict(mode="REMOTE", mask=0, nonce="", html=html)])[0]
        self.assertEqual(len(result["grids"]), 1)
        self.assertEqual(len(result["grids"][0]), 3)
        self.assertEqual(
            [r[:3] for r in result["cells"]],
            [
                ["Totals", [1, 1], [1, 3]],
                ["Rank", [2, 2], [1, 1]],
                ["Details", [2, 1], [2, 2]],
                ["Topic", [3, 1], [2, 1]],
                ["Votes", [3, 1], [3, 1]],
                ["1", [4, 1], [1, 1]],
                ["A story with a long title", [4, 1], [2, 1]],
                ["24", [4, 1], [3, 1]],
            ],
        )
        self.assertIsNone(result["cells"][-1][3])
        self.assertEqual(result["cells"][-1][4], 0xFFCCDDFF)

    def test_nested_tables_keep_row_groups_and_zero_rowspan_local(self):
        html = """
        <table><tbody><tr><td rowspan=0>A<td><table><tr><td>Inner</table>
        <tr><td>B<tbody><tr><td>C<td>D</table>
        """
        result = evaluate([dict(mode="REMOTE", mask=0, nonce="", html=html)])[0]
        places = {k: (r, c) for k, r, c, *_ in result["cells"] if k}
        self.assertEqual(places["A"], ([1, 2], [1, 1]))
        self.assertEqual(places["Inner"], ([1, 1], [1, 1]))
        self.assertEqual(places["B"], ([2, 1], [2, 1]))
        self.assertEqual(places["C"], ([3, 1], [1, 1]))

    def test_table_size_limits_mark_partial_pages(self):
        html = "<table><tr><td colspan=9999>Clamped<td>Excess</tr></table>"
        result = evaluate([dict(mode="REMOTE", mask=0, nonce="", html=html)])[0]
        self.assertEqual(len(result["grids"][0]), 32)
        self.assertTrue(result["partial"])

    def test_css_implicit_grid_tracks_and_dense_placement(self):
        html = """
        <style>
        nav{display:grid;grid-auto-flow:dense column;grid-auto-columns:minmax(0,1fr);grid-auto-rows:44px 68px}
        article{display:grid;grid-auto-flow:column row;grid-auto-columns:repeat(50,1fr)}
        </style>
        <nav><div>Home</div><div>News</div></nav>
        <article>Invalid</article>
        """
        page = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        (settings,) = page["implicit"]
        self.assertTrue(settings["column"])
        self.assertTrue(settings["dense"])
        self.assertEqual(settings["columns"], [{"min": 0, "fr": 1}])
        self.assertEqual(settings["rows"], [{"min": 44, "max": 44}, {"min": 68, "max": 68}])

    def test_grid_repeat_retains_automatic_groups(self):
        html = """
        <style>
        .grid {display:grid;grid-template-columns:repeat(auto-fill, minmax(200px, 1fr))}
        .mixed {display:grid;grid-template-columns:40px repeat(auto-fit, 30px 60px)}
        </style>
        <div class=grid><div>A</div><div>B</div></div>
        <div class=mixed><div>C</div><div>D</div></div>
        """
        grid, mixed = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]["grids"]
        self.assertEqual(grid, [{"min": 200, "fr": 1, "repeat": {"fit": False, "count": 1}}])
        self.assertEqual([track["min"] for track in mixed], [40, 30, 60])
        self.assertEqual(mixed[1]["repeat"], {"fit": True, "count": 2})

    def test_alternate_or_non_css_links_do_not_replace_the_active_sheet(self):
        html = """
        <link rel=stylesheet href=/main.css>
        <link rel="ALTERNATE stylesheet" href=/other.css title=Alternate>
        <link rel=stylesheet href=/wrong.css type=text/plain>
        <link rel=stylesheet href=/disabled.css disabled>
        <p>Visible</p>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate(
                [dict(mode=mode, mask=67, nonce="", html=html, stub="p{width:128px}")]
            )[0]
            self.assertEqual(result["requests"], ["CSS https://example.org/main.css"])
            self.assertIn([128, None], result["boxes"])

    def test_compact_text_leaves_leave_room_for_the_article(self):
        head = "<nav hidden>" + "<b>Item</b>" * 2350 + "</nav>"
        html = head + "<main><p>Article</p></main>"
        passive = dict(mode="READ", mask=66, nonce="", html=html)
        short, crowded = evaluate([passive, dict(passive, html=html + "<b hidden>more</b>" * 2000)])
        self.assertIn("Article", short["text"])
        self.assertFalse(short["partial"])
        self.assertIn("Article", crowded["text"])
        self.assertTrue(crowded["partial"])

    def test_text_heavy_scripted_documents_keep_late_content_and_a_bounded_dom(self):
        html = "<nav hidden>" + "<i>Item</i>" * 2350 + "</nav>"
        html += """<main>Title</main>
        <script>
        const main=document.querySelector('main');
        main.textContent='Article';
        document.title=main.firstChild.childNodes!==document.querySelector('i').firstChild.childNodes?'Ready':'Aliased';
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        short, long = evaluate([case, dict(case, html=html + "<i hidden>Item</i>" * 1500)])
        self.assertIn("Article", short["text"])
        self.assertEqual(short["title"], "Ready")
        self.assertFalse(short["partial"])
        self.assertTrue(long["partial"])

    def test_fragment_navigation_is_in_page_and_opens_disclosures(self):
        html = """
        <a href="#caf%C3%A9">Section</a>
        <details><summary>More</summary><h2 id="café">Destination</h2></details>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate(
                [dict(mode=mode, mask=66, nonce="", html=html, keys=["Tab", "Enter"])]
            )[0]
            self.assertNotIn("Destination", result["before"])
            self.assertEqual(result["anchored"], "Destination")
            self.assertEqual(result["requests"], [])

    def test_links_expose_their_address_and_follow_attribute_changes(self):
        self.check_script("""
        <a href="/blog/post?id=3#item">Page</a><area href="/about">
        <script>
        const a = document.querySelector('a');
        const area = document.querySelector('area');
        const first = a.origin==='https://example.org' && a.protocol==='https:' &&
            a.host===a.hostname && a.hostname==='example.org' && a.pathname==='/blog/post' &&
            a.search==='?id=3' && a.hash==='#item' && a.port==='' && a.text==='Page' &&
            String(area)==='https://example.org/about';
        a.setAttribute('href','https://docs.example.org:443/path');
        const second=a.hostname==='docs.example.org' && a.pathname==='/path' && a.hash==='';
        a.hostname='example.org';
        a.pathname='/new item?';
        a.search='k=a+b';
        a.hash='new section';
        area.pathname='map';
        const third=String(a)==='https://example.org/new%20item%3F?k=a+b#new%20section' &&
            String(area)==='https://example.org/map';
        const previous=a.href;
        a.host='other.example.org/path';
        a.protocol='http:';
        a.port='88';
        a.password='not-used';
        area.removeAttribute('href');
        if (first && second && third && a.href===previous && a.password==='' &&
            area.href==='' && area.host==='' && area.protocol===':') document.title='Passed';
        </script>""")

    def test_external_or_cancelled_anchors_do_not_jump(self):
        for html in (
            '<a href="https://elsewhere.invalid/#part">Away</a><h2 id=part>Heading</h2>',
            '<a href="#part">Here</a><h2 id=part>Heading</h2><script>document.querySelector("a").onclick=e=>e.preventDefault()</script>',
        ):
            result = evaluate(
                [dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=["Tab", "Enter"])]
            )[0]
            self.assertIsNone(result["anchored"])

    def test_inline_block_link_margins_keep_their_own_box(self):
        html = """
        <style>
        ul{display:flex;list-style-type:none}a{display:inline-block}
        .spaced{margin:4px 12px}
        </style>
        <ul><li><a href="/guide" class=spaced>Guide</a></li><li><a href="/docs" class=spaced>Docs</a></li></ul>
        <p>Open <a href="/plain">plain link</a> here</p>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate([dict(mode=mode, mask=67, nonce="", html=html)])[0]
            self.assertEqual(len(result["groups"]), 3, result)
            self.assertEqual(result["rows"][-1][1], "Open plain link here")
            self.assertIn("Guide", result["text"])
            self.assertIn("Docs", result["text"])

    def test_inline_padding_and_nested_labels_stay_on_the_paragraph_line(self):
        html = """
        <style>
        p{padding:10px;background-color:#f0f0f0}a{padding-right:18px}
        code{padding:0 3px;background-color:#cceeff;border-radius:4px}
        </style>
        <p>Visit <a href="/news">here</a> or use <a href="/docs"><code><em>API</em></code></a>.</p>
        <div><div>Separate</div>About <code>one <b>two</b></code> now.</div>
        """
        result = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        self.assertEqual(result["rows"][0][1], "Visit here or use API.")
        self.assertEqual(
            result["rows"][0][2],
            ["", "https://example.org/news", "", "https://example.org/docs", ""],
        )
        self.assertEqual(
            result["decorated"],
            [
                ["here", None, 18, None, None],
                ["API", 3, 21, 0xFFCCEEFF, 4],
                ["one ", 3, None, 0xFFCCEEFF, 4],
                ["two", None, 3, 0xFFCCEEFF, 4],
            ],
        )
        self.assertEqual(result["rows"][-1][1], "About one two now.")

    def test_inline_links_keep_their_hit_target_without_splitting_the_line(self):
        html = """
        <center>First <a href="/news">link</a> last<p align=right>Right</p>
        <p align=left>Left</p><p style="text-align:right" align=left>Override</p></center>
        """
        result = evaluate([dict(mode="READ", mask=2, nonce="", html=html)])[0]
        rows = result["rows"]
        self.assertEqual(rows[0][:2], ["center", "First link last"])
        self.assertEqual(rows[0][2], ["", "https://example.org/news", ""])
        self.assertEqual([row[0] for row in rows[1:]], ["right", "left", "right"])

    def test_scripted_repaints_refresh_styles_and_inserted_nodes(self):
        html = """
        <style>.wide {width: 223px} .replaced {width: 173px}</style>
        <button>Change</button>
        <div id="a">One</div><div id="b">Two</div>
        <script>
        document.querySelector("button").onclick = () => {
            document.getElementById("a").style.width = "237px";
            document.getElementById("b").className = "wide";
            const node = document.createElement('p');
            node.className = 'replaced';
            node.textContent = 'New';
            document.body.appendChild(node);
        };
        </script>
        """
        page = dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=["Tab", "Enter"])
        result = evaluate([page])[0]
        self.assertNotIn("New", result["before"])
        self.assertIn("New", result["text"])
        for width in (237, 223, 173):
            self.assertIn([width, None], result["boxes"])

    def test_inline_style_only_repaints(self):
        html = """
        <button>Change</button><div id="box">Box</div>
        <script>
        document.querySelector("button").onclick = () => {
            document.getElementById("box").style.width = "250px";
        };
        </script>
        """
        result = evaluate(
            [dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=["Tab", "Enter"])]
        )[0]
        self.assertIn([250, None], result["boxes"])

    def test_stray_quotes_inside_vectors_do_not_consume_the_following_document(self):
        html = """
        <header><svg class="icon"" width="16"><circle r="5" /></svg>
        <svg><path d="M1 1L0 0"" fill="none"/></svg></header>
        <main title = "2 > 1"><h1>Research</h1><p title=un'quoted>Notes</p></main>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate([dict(mode=mode, mask=66, nonce="", html=html)])[0]
            self.assertIn("Research", result["text"])
            self.assertIn("Notes", result["text"])
            self.assertNotIn('1">', result["text"])

    def test_attribute_values_do_not_create_extra_nonces(self):
        html = """
        <title>Before</title>
        <main>Visible content</main>
        <script nonce="abc123xy">document.title='Safe'</script>
        <script data-label=one"nonce=abc123xy>document.title='Denied'</script>
        <script "nonce="abc123xy">document.title='Denied'</script>
        """
        result = evaluate([dict(mode="ACTIVE", mask=2, nonce="abc123xy", html=html)])[0]
        self.assertEqual(result["title"], "Safe")
        self.assertEqual(result["report"][:5], [1, 0, 0, 0, 0])

    def test_duplicate_stylesheets_share_only_equivalent_network_requests(self):
        same = "<link rel=stylesheet href=/base.css>"
        html = (
            same * 36
            + "<style>p{width:7px}</style>"
            + same
            + "<link rel=stylesheet href=/after.css><p>Text</p>"
        )
        serve = {
            "CSS https://example.org/base.css": "p{width:42px}",
            "CSS https://example.org/after.css": "p{height:20px}",
        }
        first, active = evaluate(
            [
                dict(mode=mode, mask=67, nonce="", serve=serve, html=html)
                for mode in ("READ", "ACTIVE")
            ]
        )
        for page in (first, active):
            self.assertEqual(page["requests"], list(serve))
            self.assertIn([42, 20], page["boxes"])
        self.assertEqual(first["report"][5], 3)
        self.assertEqual(active["report"][5], 39)

    def test_repeated_passive_sheets_leave_space_for_later_rules_and_keep_cascade_order(self):
        same = "<link rel=stylesheet href=/theme.css>"
        html = (
            (same + "<style>p{width:7px}</style>") * 4
            + same
            + "<link rel=stylesheet href=/menu.css><p>Text</p><nav>Menu</nav>"
        )
        serve = {
            "CSS https://example.org/theme.css": "p{width:42px}" * 410,
            "CSS https://example.org/menu.css": "nav{display:none}",
        }
        page = evaluate([dict(mode="READ", mask=3, nonce="", serve=serve, html=html)])[0]
        self.assertEqual(page["requests"], list(serve))
        self.assertIn([42, None], page["boxes"])
        self.assertEqual(page["report"][5], 6)
        self.assertIn("Menu", page["before"])
        self.assertNotIn("Menu", page["text"])

    def test_responsive_images_select_one_supported_source_at_the_viewport_width(self):
        html = """
        <picture><source type=image/avif srcset='/unsupported.avif'>
        <source media='(max-width: 760px)' srcset='/narrow.png'>
        <source type=image/webp srcset='/normal.webp 1x, /large.webp 2x'>
        <img src='/default.jpg'></picture>
        <img src='/width.jpg' sizes='(max-width: 760px) 25vw, 50vw'
            srcset='/small.jpg 220w, /medium.jpg 480w, /large.jpg 1920w'>
        <img src='/single.png' srcset='/double.png 2x'>
        <img src='/a.png' srcset='/high.png 3x, /low.png 0.5x, /preferred.png 1x'>
        <img src='/bad.png' srcset='/broken.png 0w, /invalid.png two, /invalid.jpg 1x 2x'>
        """
        page = dict(html=html, mode="READ", mask=11, nonce="", serve={})
        original, resized, blocked = evaluate([page, dict(page, resizeAfter=1), dict(page, mask=3)])
        selected = [
            "IMAGE https://example.org/" + x
            for x in ["normal.webp", "medium.jpg", "single.png", "preferred.png", "bad.png"]
        ]
        self.assertEqual(original["requests"], selected)
        self.assertEqual(
            resized["requests"],
            selected
            + ["IMAGE https://example.org/narrow.png", "IMAGE https://example.org/small.jpg"],
        )
        self.assertFalse(blocked["requests"])

    def test_source_sets_cannot_open_an_external_connection(self):
        html = """
        <picture><source srcset='https://cdn.example.org/a.jpg'>
        <img width=64 height=64 src='/main.png' srcset='//cdn.example.org/b.jpg 1x'></picture>
        <img srcset='https://cdn.example.org/other.webp 1x' width=80 height=60>
        <img srcset='http://example.org/not-secure.jpg 1x, /safe.jpg 2x'>
        """
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=74,
            nonce="",
            serve={},
            allowExternal=True,
            external=True,
            externalImages=True,
        )
        allowed, blocked = evaluate([page, dict(page, mask=66)])
        self.assertEqual(
            allowed["requests"],
            ["IMAGE https://example.org/main.png", "IMAGE https://example.org/safe.jpg"],
        )
        self.assertEqual(blocked["requests"], [])

    def test_source_updates_reject_stale_responses_and_reselect_pictures(self):
        html = """
        <p>Preview</p><picture id=frame><source id=source srcset='/old.png'><img id=item src='/fallback.png'></picture>
        <script>
        const item=document.querySelector('#item'), source=document.querySelector('#source');
        let events=0;
        item.addEventListener('error',()=>{document.title=++events===1?item.currentSrc:'Stale';});
        source.srcset='/replacement.webp';
        source.media='(max-width: 400px)';
        item.srcset='/matched.jpg';
        document.querySelector('#frame').removeChild(source);
        </script>
        """
        page = dict(html=html, mode="ACTIVE", mask=74, nonce="", serve={})
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "https://example.org/matched.jpg", result)
        self.assertEqual(
            result["requests"],
            [
                "IMAGE https://example.org/" + name
                for name in ("old.png", "replacement.webp", "fallback.png", "matched.jpg")
            ],
        )

    def test_direct_raster_files_have_a_separate_budget_from_fetch_and_vectors(self):
        image = """<p>Preview</p><img id=item src="/photo.jpg"><script>
        addEventListener("load",()=>document.title=document.getElementById("item").naturalWidth?"Drawn":"Skipped");
        </script>"""
        fetch = """<p>Preview</p><script>
        fetch("/photo.jpg").then(()=>document.title="Fetched",()=>document.title="Denied")
        </script>"""
        case = dict(mode="ACTIVE", mask=330, nonce="", html=image, binary="image/jpeg", image=True)
        small = 120 * 1024
        max_file = 384 * 1024
        results = evaluate(
            [
                dict(case, binarySize=max_file),
                dict(case, binary="image/png", binarySize=max_file),
                dict(case, binary="image/webp", binarySize=max_file),
                dict(case, binarySize=max_file + 1),
                dict(case, binary="image/svg+xml", binarySize=small + 1),
                dict(case, binary="image/gif", binarySize=small + 1),
                dict(case, html=fetch, binarySize=small),
                dict(case, html=fetch, binarySize=small + 1),
            ]
        )
        self.assertEqual(
            [result["title"] for result in results],
            ["Drawn"] * 3 + ["Skipped"] * 3 + ["Fetched", "Denied"],
        )

    def test_image_density_corrects_dimensions_and_preserves_intrinsic_ratio(self):
        html = """
        <img id=item srcset='/hi.png 2x'><script>
        window.addEventListener('load',()=>{
            const img=document.getElementById('item');
            if(img.complete && img.naturalWidth===8 && img.naturalHeight===8 &&
                img.currentSrc==='https://example.org/hi.png' && img.srcset==='/hi.png 2x')
                document.title='Ready';
        });
        </script>
        """
        page = dict(html=html, mode="ACTIVE", mask=74, nonce="", binary="image/png", image=True)
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Ready", result)
        self.assertIn([8, None], result["boxes"])

    def test_css_auto_replaces_image_dimensions_but_unspecified_sizes_use_html(self):
        html = """
        <style>.logo{display:block;width:auto;height:35px}
        .scale{width:100%;height:auto}.default{width:auto;height:auto}</style>
        <img src='/test.png' width=775 height=199 class=logo>
        <img src='/test.png' width=775 height=199 class=scale>
        <img src='/test.png' width=775 height=199 class=default>
        <img src='/test.png' width=775 height=199>
        <img src='/test.png' height=24>
        <img src='/test.png' width=128 height=96 style='width:0;height:auto'>
        """
        page = dict(mode="READ", mask=11, nonce="", html=html, binary="image/png", image=True)
        allowed, blocked = evaluate([page, dict(page, mask=9)])
        self.assertEqual(
            allowed["boxes"],
            [[35, 35], ["100%", None], [16, None], [775, 199], [24, 24], [0, None]],
        )
        self.assertEqual(blocked["boxes"], [[775, 199]] * 4 + [[24, 24], [128, 96]])

    def test_inline_hash_uses_exact_utf8_text_and_html_newlines(self):
        source = "\ndocument.title='Réussi 🥐';\n"
        html = (
            "<title>Pending</title><p>Demo</p><script>" + source.replace("\n", "\r\n") + "</script>"
        )
        cases = []
        for algorithm in ("sha256", "sha384", "sha512"):
            data = hashlib.new(algorithm, source.encode()).digest()
            proof = algorithm + "-" + base64.b64encode(data).decode()
            page = dict(mode="ACTIVE", mask=1024, nonce=proof, html=html, restricted=True)
            cases.extend(
                [
                    page,
                    dict(page, html=html.replace("Réussi", "Reussi")),
                    dict(page, html=html.replace("<script>", "<script> ")),
                    dict(page, mode="READ"),
                    dict(page, nonce=algorithm + "-" + base64.urlsafe_b64encode(data).decode()),
                ]
            )
        for i, result in enumerate(evaluate(cases)):
            self.assertEqual(result["title"], "Réussi 🥐" if i % 5 in (0, 4) else "Pending", result)
            self.assertEqual(result["requests"], [])

    def test_hash_is_neither_a_nonce_nor_permission_for_handlers_or_urls(self):
        source = "document.title='Signed';"
        proof = "sha256-" + base64.b64encode(hashlib.sha256(source.encode()).digest()).decode()
        html = f"""
        <title>Waiting</title><button onclick="document.title='Handler'">Push</button>
        <script>{source}</script>
        <script nonce="{proof}">document.title='Wrong nonce'</script>
        <script src="data:text/javascript,document.title%3D%27Data%27"></script>
        <script nonce="{proof}" src="/external.js"></script>
        <script>document.title='Wrong source'</script>
        """
        page = dict(mode="ACTIVE", mask=1536, nonce=proof, html=html, keys=[dict(click="Push")])
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Signed", result)
        self.assertEqual(result["report"][:5], [1, 0, 0, 0, 0])
        self.assertEqual(result["requests"], [])

    def test_dynamic_imports_share_one_request_and_resolve_from_the_calling_script(self):
        module = "document.title='Loaded';"
        request = "https://example.org/lib/next.js"
        classic = "SCRIPT https://example.org/lib/app.js"
        source = "<script src='/lib/app.js'></script>"
        page = dict(
            html="<title>Waiting</title><p>Demo</p>" + source,
            mode="ACTIVE",
            mask=32,
            nonce="",
            serve={classic: "void 0", "SCRIPT " + request: module},
            expectedModule=module,
            dynamic=["./next.js", "./nested/../next.js", request],
        )
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Loaded")
        self.assertEqual(result["requests"], [classic, "SCRIPT " + request])
        self.assertEqual(result["moduleNames"], [request])
        self.assertEqual(result["dynamicResults"], [request] * 3)

    def test_dynamic_imports_share_the_document_policy_and_resource_broker(self):
        module = "document.title='Loaded';"
        url = "https://example.org/assets/next.js"
        request = "SCRIPT " + url
        markup = """<title>Waiting</title><p>Demo</p>
        <script type=importmap>{"imports":{"next":"./assets/next.js"}}</script>
        <script>void 0</script>"""
        page = dict(
            html=markup,
            mode="ACTIVE",
            mask=96,
            nonce="",
            serve={request: module},
            expectedModule=module,
            dynamic=["next"],
            external=True,
            allowExternal=True,
        )
        valid, inline_only, denied, inactive, bad, parent, local, foreign = evaluate(
            [
                page,
                dict(page, mask=64),
                dict(page, denied=[request]),
                dict(page, mode="READ"),
                dict(
                    page,
                    dynamic=[
                        "https://other.example.net/lib.js",
                        "//other.example.net/lib.js",
                        "http://example.org/app.js",
                        "x",
                        "next\0test",
                        "data:text/javascript,void%200",
                        "file:///test",
                        "./bad\\path",
                        "https://example.org/" + ("a" * 4096),
                    ],
                ),
                dict(page, fakeParent="lumen:script-99"),
                dict(page, mode="LOCAL"),
                dict(
                    page,
                    html='<p>Demo</p><script src="https://cdn.example.org/file.js"></script>',
                    serve={"XSCRIPT https://cdn.example.org/file.js": "void 0"},
                    dynamic=[url],
                ),
            ]
        )
        self.assertEqual(valid["requests"], [request])
        self.assertEqual(valid["dynamicResults"], [url])
        for item in (inline_only, parent, local):
            self.assertEqual(item["requests"], [])
            self.assertEqual(item["dynamicResults"], ["rejected"])
        self.assertEqual(denied["requests"], [request])
        self.assertEqual(denied["dynamicResults"], ["rejected"])
        self.assertEqual(bad["requests"], [])
        self.assertEqual(bad["dynamicResults"], ["rejected"] * 9)
        self.assertEqual(inactive["dynamicResults"], [])
        self.assertEqual(foreign["requests"], ["XSCRIPT https://cdn.example.org/file.js"])
        self.assertEqual(foreign["dynamicResults"], ["rejected"])
        for item in (inline_only, denied, inactive, bad, parent, local, foreign):
            self.assertEqual(item["moduleNames"], [])

    def test_dynamic_imports_cannot_refill_the_module_budget(self):
        module = "void 0"
        names = [f"https://example.org/p{n}.js" for n in range(18)]
        requests = ["SCRIPT " + name for name in names]
        page = dict(
            html="<title>Waiting</title><p>Demo</p><script>void 0</script>",
            mode="ACTIVE",
            mask=96,
            nonce="",
            expectedModule=module,
            dynamic=names,
            serve=dict.fromkeys(requests, module),
        )
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], requests[:16])
        self.assertEqual(result["moduleNames"], names[:16])
        self.assertEqual(result["dynamicResults"], names[:16] + ["rejected"] * 2)

    def test_external_module_uses_the_script_broker_and_validates_integrity(self):
        src = "https://cdn.example.org/module.js"
        module = "document.title='Loaded';"
        request = "XSCRIPT " + src
        proof = "sha256-" + base64.b64encode(hashlib.sha256(module.encode()).digest()).decode()
        html = f"""<title>Waiting</title><p>Demo</p>
        <script type=module crossorigin=anonymous src="{src}" integrity="{proof}"></script>"""
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=64,
            nonce="",
            external=True,
            allowExternal=True,
            serve={request: module},
            expectedModule=module,
        )
        good, tampered, duplicate, disabled, credentials, fragment, parameters, offline, denied = (
            evaluate(
                [
                    page,
                    dict(page, serve={request: module + " "}, expectedModule=module + " "),
                    dict(page, html=html + html[html.index("<script") :]),
                    dict(page, external=False),
                    dict(page, html=html.replace("anonymous", "use-credentials")),
                    dict(page, html=html.replace(src, src + "#a")),
                    dict(page, html=html.replace(src, src + "?id=x")),
                    dict(page, mode="READ"),
                    dict(page, denied=[request]),
                ]
            )
        )
        for result in (good, duplicate):
            self.assertEqual(result["requests"], [request])
            self.assertEqual(result["title"], "Loaded", result)
        for result in (disabled, credentials, fragment, parameters, offline):
            self.assertEqual(result["requests"], [])
            self.assertEqual(result["title"], "Waiting", result)
        for result in (tampered, denied):
            self.assertEqual(result["requests"], [request])
            self.assertEqual(result["title"], "Waiting", result)

    def test_external_module_imports_must_return_to_the_broker_without_changing_cdn(self):
        root = "https://cdn.example.org/app/main.js"
        child = "https://cdn.example.org/lib/child.js"
        module = "document.title='import ready';"
        html = f'<title>Waiting</title><p>Demo</p><script type=module src="{root}"></script>'
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=64,
            nonce="",
            external=True,
            allowExternal=True,
            serve={"XSCRIPT " + root: module, "XSCRIPT " + child: "void 0"},
            expectedModule=module,
            imports=["../lib/child.js"],
            expectedImport=child,
        )
        good, blocked, other, query, local, disabled = evaluate(
            [
                page,
                dict(page, denied=["XSCRIPT " + child]),
                dict(page, imports=["https://other.example.org/lib.js"]),
                dict(page, imports=["./child.js?track=1"]),
                dict(page, imports=["https://example.org/same.js"]),
                dict(page, allowExternal=False),
            ]
        )
        self.assertEqual(good["title"], "import ready", good)
        self.assertEqual(good["requests"], ["XSCRIPT " + root, "XSCRIPT " + child])
        self.assertEqual(blocked["requests"], good["requests"])
        self.assertEqual(blocked["title"], "Waiting")
        for result in (other, query, local):
            self.assertEqual(result["requests"], ["XSCRIPT " + root])
            self.assertEqual(result["title"], "Waiting")
        self.assertEqual(disabled["requests"], [])

    def test_rejected_oversized_module_leaves_room_for_the_next_module(self):
        html = """<title>Waiting</title><p>Demo</p><script type=module src='/large.js'></script>
        <script type=module src='/small.js'></script>"""
        module = "document.title='Small';"
        page = dict(
            mode="ACTIVE",
            mask=32,
            nonce="",
            html=html,
            expectedModule=module,
            serve={
                "SCRIPT https://example.org/large.js": "x" * (512 * 1024 + 1),
                "SCRIPT https://example.org/small.js": module,
            },
        )
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Small", result)
        self.assertEqual(result["report"][0], 1)

    def test_module_executes_the_same_source_that_passed_its_hash(self):
        source = "document.title='Original';"
        proof = "sha256-" + base64.b64encode(hashlib.sha256(source.encode()).digest()).decode()
        html = (
            "<title>Waiting</title><p>Demo</p><script src='/before.js'></script><script type=module id=m>"
            + source
            + "</script>"
        )
        edits = [
            "m.textContent=\"document.title='Changed'\";",
            'm.src="/replacement.js";',
            'm.textContent="";',
        ]
        page = dict(
            mode="ACTIVE", mask=1056, nonce=proof, html=html, expectedModule=source, restricted=True
        )
        for result in evaluate(
            [
                dict(
                    page,
                    serve={
                        "SCRIPT https://example.org/before.js": "const m = document.getElementById('m');"
                        + edit
                    },
                )
                for edit in edits
            ]
        ):
            self.assertEqual(result["title"], "Original", result)
            self.assertEqual(result["requests"], ["SCRIPT https://example.org/before.js"])
            self.assertEqual(result["report"][:5], [2, 0, 0, 0, 0])

    def test_inline_style_restrictions_remain_effective_when_scripts_run(self):
        html = """
        <title>Waiting</title>
        <style>#initial{width:211px}</style>
        <link id=remote rel=stylesheet href=/blocked.css>
        <link id=embedded rel=stylesheet href='data:text/css,%23initial%7Bwidth%3A612px%7D'>
        <div id=initial>Initial</div><div style="width:312px">Attribute</div>
        <div id=dynamic>Dynamic</div><div id=adopt>Adopted</div>
        <script>
        const initial=document.querySelector('#initial');
        const style=document.createElement('style');
        style.textContent='#dynamic{width:413px}';
        document.head.appendChild(style);
        initial.style.width='515px';
        const sheet=new CSSStyleSheet();
        sheet.replaceSync('#adopt{width:614px}');
        document.adoptedStyleSheets=[sheet];
        const link=document.createElement('link');
        link.rel='stylesheet';
        link.href='also-blocked.css';
        document.head.appendChild(link);
        const expose=()=>document.styleSheets.length||document.querySelector('#remote').sheet||
            document.querySelector('#embedded').sheet||link.sheet;
        if(!expose())link.addEventListener('error',()=>{
            if(!expose())document.title='Restricted';
        });
        </script>
        """
        page = dict(mode="ACTIVE", mask=64, nonce="", html=html)
        restricted, inline = evaluate([page, dict(page, mask=66)])
        self.assertEqual(restricted["requests"], [])
        self.assertEqual(restricted["title"], "Restricted", restricted)
        self.assertEqual(restricted["boxes"], [])
        self.assertEqual(inline["boxes"], [[515, None], [312, None], [413, None], [614, None]])

    def test_same_origin_scripts_and_sheets_can_run_without_inline_content(self):
        html = """
        <title>Waiting</title><p id=t style='width:111px'>Test</p>
        <style>#t{width:222px}</style><link rel=stylesheet href='/style.css'>
        <script>document.title='Unexpected inline script';</script>
        <script src='/test.js'></script>
        """
        page = dict(
            mode="ACTIVE",
            mask=33,
            nonce="",
            html=html,
            restricted=True,
            serve={
                "CSS https://example.org/style.css": "#t{width:333px}",
                "SCRIPT https://example.org/test.js": "if(document.title==='Waiting' && document.styleSheets.length===1)document.title='Passed'",
            },
        )
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertEqual(result["boxes"], [[333, None]])
        self.assertTrue(result["compilationBlocked"])

    def test_external_pictures_have_no_access_to_same_origin_images_or_fetch(self):
        html = """
        <img src='https://cdn.example.org/photo.jpg' width=128 height=96>
        <img src='https://cdn.example.org/small.png' width=1 height=1>
        <img src='https://cdn.example.org/other.png?share=1' width=100 height=100>
        <img src='https://cdn.example.org/hidden.jpg' width=100 height=100 crossorigin=use-credentials>
        <img src='/same-origin.jpg' width=96 height=48>
        <script>fetch('https://cdn.example.org/photo.jpg').catch(()=>{});</script>
        """
        params = dict(
            mode="ACTIVE",
            mask=66,
            nonce="",
            binary="image/jpeg",
            image=True,
            html=html,
            external=True,
        )
        allowed, disabled, unavailable = evaluate(
            [
                dict(**params, allowExternal=True, externalImages=True),
                dict(**params, externalImages=True),
                dict(**params, allowExternal=True),
            ]
        )
        self.assertEqual(allowed["requests"], ["XIMAGE https://cdn.example.org/photo.jpg"])
        self.assertEqual(disabled["requests"], [])
        self.assertEqual(unavailable["requests"], [])

    def test_imports_keep_their_own_base_and_precede_local_rules(self):
        html = """
        <link rel=stylesheet href="/theme/screen.css">
        <p>Title</p><main>Story</main><section>Section</section>
        <script>document.body.setAttribute("class","ready");</script>"""
        serve = {
            "CSS https://example.org/theme/screen.css": """@charset "UTF-8"; @layer theme, widgets;
            @import url('parts/one.css?v=2') screen and (min-width:600px);
            @import "../two.css" supports(display: grid);
            p{width:125px}""",
            "CSS https://example.org/theme/parts/one.css?v=2": """
            @import url(../colors.css); p{width:99px} main{width:97px}""",
            "CSS https://example.org/theme/colors.css": """
            @import url(screen.css); p{height:56px} main{width:10px}""",
            "CSS https://example.org/two.css": "section{width:157px}",
        }
        active = dict(mode="ACTIVE", mask=67, nonce="", serve=serve, html=html)
        for page in evaluate([active, dict(active, mode="READ")]):
            self.assertEqual(page["requests"], list(serve))
            self.assertIn([125, 56], page["boxes"], page)
            self.assertIn([97, None], page["boxes"])
            self.assertIn([157, None], page["boxes"])
            self.assertEqual(page["report"][5], 4)

    def test_imports_have_no_authority_over_other_origins_or_local_files(self):
        html = """
        <style>
        @import "https://cdn.example.org/other.css";
        @import "http://example.org/unsafe.css";
        @import "data:text/css,p%7Bwidth:30px%7D";
        @import url("//cdn.example.org/style.css");
        @import url(deny.css) supports(unknown: invalid);
        @import "print.css" print;
        @import url(please.js);
        @import "allow.css";
        main{height:43px}
        @import "late.css";
        </style>
        <main>Text</main>"""
        serve = {"CSS https://example.org/allow.css": "main{width:284px}"}
        params = dict(
            mode="READ", mask=3, nonce="", serve=serve, html=html, external=True, allowExternal=True
        )
        allowed, off, local, no_inline = evaluate(
            [params, dict(params, mask=2), dict(params, mode="LOCAL"), dict(params, mask=1)]
        )
        self.assertEqual(allowed["requests"], list(serve))
        self.assertIn([284, 43], allowed["boxes"])
        self.assertEqual(off["requests"], [])
        self.assertEqual(local["requests"], [])
        self.assertEqual(no_inline["requests"], [])
        self.assertIn([None, 43], off["boxes"])

    def test_cross_origin_styles_cannot_initiate_imports(self):
        html = '<link rel=stylesheet href="https://cdn.example.org/layout.css"><p>Body</p>'
        serve = {
            "XCSS https://cdn.example.org/layout.css": '@import "https://example.org/site.css"; @import "fonts.css"; p{width:69px}'
        }
        case = dict(
            mode="READ", html=html, mask=3, nonce="", external=True, allowExternal=True, serve=serve
        )
        page = evaluate([case])[0]
        self.assertEqual(page["requests"], list(serve))
        self.assertIn([69, None], page["boxes"])

    def test_import_budget_and_nested_cycles(self):
        def sheet(css):
            return dict(
                mode="READ",
                mask=3,
                nonce="",
                html=f"<style>{css}p{{height:10px}}</style><p>Demo</p>",
                serve={},
            )

        urls = [f"CSS https://example.org/{i}.css" for i in range(12)]
        root = sheet('@import "0.css";')
        root["serve"] = {
            url: f'@import "{i + 1}.css";p{{width:{100 + i}px}}' for i, url in enumerate(urls)
        }
        burst = sheet("".join(f'@import "{i}.css";' for i in range(12)))
        repeated = sheet('@import "0.css";@import "0.css";')
        repeated["serve"] = {urls[0]: '@import "0.css";p{width:88px}'}
        chain, many, repeat = evaluate([root, burst, repeated])
        self.assertEqual(chain["requests"], urls[:3])
        self.assertIn([100, 10], chain["boxes"])
        self.assertEqual(many["requests"], urls[:8])
        self.assertEqual(repeat["requests"], [urls[0]])
        self.assertIn([88, 10], repeat["boxes"])

    def test_external_styles_do_not_grant_script_or_fetch_access(self):
        html = """
        <link rel=stylesheet href="//cdn.example.org/style.css?v=2">
        <link rel=stylesheet crossorigin=use-credentials href="https://cdn.example.org/private.css">
        <script src="https://cdn.example.org/external.js"></script>
        <p>Text</p>"""
        serve = {"XCSS https://cdn.example.org/style.css?v=2": "p{width:93px}"}
        params = dict(mode="ACTIVE", mask=0, nonce="", serve=serve, html=html, unprotected=True)
        allowed, disabled, unavailable = evaluate(
            [
                dict(**params, allowExternal=True, external=True),
                dict(**params, external=True),
                dict(**params, allowExternal=True),
            ]
        )
        self.assertEqual(allowed["requests"], list(serve))
        self.assertIn([93, None], allowed["boxes"])
        self.assertEqual(disabled["requests"], [])
        self.assertEqual(unavailable["requests"], [])

    def test_stylesheet_integrity_cross_origin_and_media_keep_their_own_rules(self):
        html = """
        <link rel=stylesheet href=/base.css media="(min-width:1100px)">
        <link rel=stylesheet href=/base.css media=screen>
        <link rel=stylesheet href=/base.css crossorigin=anonymous>
        <link rel=stylesheet href=/base.css integrity="sha256-invalid">
        <p>Text</p>"""
        serve = {"CSS https://example.org/base.css": "p{width:63px}"}
        page = evaluate([dict(mode="READ", mask=3, nonce="", serve=serve, html=html)])[0]
        self.assertEqual(page["requests"], list(serve) * 3)
        self.assertIn([63, None], page["boxes"])
        self.assertEqual(page["report"][5:7], [3, 1])

    def test_skip_only_passive_stylesheets_exclusive_to_other_media(self):
        html = """
        <link rel=stylesheet href=/a.css media="print, only speech">
        <link rel=stylesheet href=/b.css media="only print and (min-width: 1px)">
        <link rel=stylesheet href=/c.css media="print, screen">
        <link rel=stylesheet href=/d.css media="not print">
        <p>Text</p>"""
        serve = {
            f"CSS https://example.org/{k}.css": f"p{{width:{i}px}}"
            for i, k in enumerate("abcd", 60)
        }
        passive, active = evaluate(
            [
                dict(mode=mode, mask=67, nonce="", serve=serve, html=html)
                for mode in ("READ", "ACTIVE")
            ]
        )
        self.assertEqual(passive["requests"], list(serve)[2:])
        self.assertEqual(active["requests"], list(serve))
        for page in (passive, active):
            self.assertIn([63, None], page["boxes"])

    def test_deferred_declarations_keep_variables_order_and_shared_selectors(self):
        html = """
        <style>p,section{width:var(--size);--size:33px;height:7px}
            @media print {p,section{--size:99px}}
            section {--size:43px!important}
        </style>
        <p>First</p><section>Second</section>"""
        for page in evaluate(
            [dict(mode=mode, mask=67, nonce="", html=html) for mode in ("READ", "ACTIVE")]
        ):
            self.assertIn([33, 7], page["boxes"])
            self.assertIn([43, 7], page["boxes"])

    def test_passive_stylesheet_reaches_late_visibility_rules_within_budget(self):
        base = "p{color:red}" * 900
        tail = "p{width:63px}.menu{display:none}"
        document = lambda css: dict(
            html="<style>" + css + tail + "</style><p>Text</p><div class=menu>Hide me</div>",
            mode="READ",
            mask=3,
            nonce="",
        )
        loaded, capped = evaluate([document(base), document(base * 2)])
        self.assertIn([63, None], loaded["boxes"])
        self.assertNotIn("Hide me", loaded["before"])
        self.assertIn("Hide me", capped["before"])

    def test_slow_stylesheets_show_progress_and_batch_the_rest(self):
        html = (
            "".join(f"<link rel=stylesheet href=/s{i}.css>" for i in range(5))
            + "<p>First</p>"
            + "<i hidden></i>" * 520
        )
        rules = {f"CSS https://example.org/s{i}.css": f"p{{width:{120 + i}px}}" for i in range(5)}
        page = dict(html=html, mode="READ", mask=3, nonce="", serve=rules, timeout=301)
        quick, tick, slow = evaluate([page, dict(page, tickAfter=2), dict(page, advance=310)])
        self.assertIn("First", quick["before"])
        self.assertEqual(quick["frames"], [1, 1, 1, 1, 2])
        self.assertEqual(tick["frames"], [1, 1, 2, 2, 3])
        self.assertGreater(slow["draws"], 2)
        for result in (quick, tick, slow):
            self.assertIn([124, None], result["boxes"])

    def test_slow_callback_paints_before_a_second_timer(self):
        html = """
        <p>Start</p><script>
        const line = document.querySelector("p");
        setTimeout(() => { line.textContent = "First"; elapse(900); }, 1);
        setTimeout(() => { line.textContent += " Second"; }, 1);
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True)
        ticks = [dict(advance=40)] * 3
        first, final = evaluate([dict(case, steps=ticks[:2]), dict(case, steps=ticks)])
        self.assertEqual(first["text"], "First")
        self.assertEqual(final["text"], "First Second")
        self.assertEqual(final["timeline"], [[1, 1], [1, 1], [2, 1], [3, 0]])

    def test_expensive_interval_yields_to_older_timers_and_respects_cancellation(self):
        html = """
        <p>Start</p><script>
        const line = document.querySelector("p");
        const interval = setInterval(() => { line.textContent += " A"; elapse(120); }, 1);
        setTimeout(() => {
            line.textContent += " B";
            clearInterval(interval);
            clearTimeout(cancelled);
            setTimeout(() => { line.textContent += " C"; }, 1);
        }, 1);
        const cancelled = setTimeout(() => { line.textContent += " Cancelled"; }, 1);
        </script>"""
        page = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, timing=True, steps=[dict(advance=40)] * 3
        )
        result = evaluate([page])[0]
        self.assertEqual(result["text"], "Start A B C")
        self.assertEqual(result["timeline"], [[1, 1], [2, 1], [3, 1], [4, 0]])

    def test_interrupted_style_pass_discards_old_nodes_and_viewport_rules(self):
        filler = "".join(f"<p>Line {index}</p>" for index in range(52))
        html = (
            """
        <style>.lead {width:121px} @media(max-width:730px){.lead{width:93px}}</style>
        <div><p class=lead>Old</p>"""
            + filler
            + """</div>
        <script>
        addEventListener("resize", () => {
            document.querySelector("div").innerHTML = "<p class='lead'>New</p><p>Last</p>";
        });
        </script>"""
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True)
        slow = dict(case, styleCost=1300)
        resize = [dict(event="RESIZE\t720\t405\t0")]
        normal, resumed, replaced = evaluate(
            [case, dict(slow, steps=[dict(advance=40)]), dict(slow, steps=resize)]
        )
        self.assertEqual(resumed["timeline"], [[0, 1], [1, 0]])
        for key in ("text", "rows", "boxes", "paints", "partial"):
            self.assertEqual(resumed[key], normal[key])
        self.assertIn([121, None], normal["boxes"])
        self.assertIn([93, None], replaced["boxes"])
        self.assertNotIn([121, None], replaced["boxes"])
        self.assertEqual(replaced["text"], "New Last")
        self.assertEqual(replaced["timeline"], [[0, 1], [1, 0]])

    def test_large_scripts_resume_in_order_before_pending_page_timers(self):
        html = (
            """
        <p>A</p><script>
        const line = document.querySelector("p");
        document.addEventListener("DOMContentLoaded", () => line.textContent += "D");
        setTimeout(() => { line.textContent += "T"; },1);
        for(let i=1;i<64;i++) setTimeout(()=>{},1);
        elapse(650);
        </script>
        <script id="B">void '"""
            + "x" * 66000
            + """';
        line.textContent += document.currentScript.id;
        </script>
        <script>line.textContent += "C";</script>"""
        )
        page = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True)
        ticks = [dict(advance=40)] * 2
        loaded, final = evaluate([dict(page, steps=ticks[:1]), dict(page, steps=ticks)])
        self.assertEqual(loaded["before"], "A")
        self.assertEqual(loaded["text"], "ABCD")
        self.assertEqual(final["text"], "ABCDT")
        self.assertEqual(final["report"][:5], [3, 0, 0, 0, 0])
        self.assertEqual(final["timeline"], [[1, 1], [2, 1], [3, 0]])

    def test_repeated_slow_resizes_cannot_postpone_a_frame_indefinitely(self):
        html = """
        <p>Start</p><script>
        let count = 0;
        addEventListener("resize", () => {
            document.querySelector("p").textContent = String(++count);
            elapse(920);
        });
        </script>"""
        steps = [dict(event=f"RESIZE\t{720 + i}\t405\t0") for i in range(9)]
        page = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True, steps=steps)
        result = evaluate([page])[0]
        self.assertEqual(result["text"], "9")
        self.assertEqual(result["timeline"], [[1, 0]] + [[1, 1]] * 8 + [[2, 0]])

    def test_style_work_can_resume_without_a_new_input_or_duplicate_timers(self):
        html = """
        <style>.box{width:93px;height:7px}</style>
        <p class="box">Here</p><script>
        setTimeout(() => { document.querySelector("p").textContent += " now"; }, 1);
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True, styleCost=1300)
        ticks = [dict(advance=40)] * 2
        first, final = evaluate([dict(case, steps=ticks[:1]), dict(case, steps=ticks)])
        self.assertTrue(first["waiting"])
        self.assertIn([93, 7], first["boxes"])
        self.assertEqual(first["text"], "Here")
        self.assertEqual(final["text"], "Here now")
        self.assertEqual(final["timeline"], [[0, 1], [1, 1], [2, 0]])

    def test_active_image_bursts_coalesce_and_resize_flushes_pending_pictures(self):
        html = "<p>Text</p>" + "".join(f"<img src=/i{i}.png>" for i in range(5))
        page = dict(html=html, mode="ACTIVE", mask=75, nonce="", serve={}, image=True)
        quick, tick, resized = evaluate([page, dict(page, tickAfter=2), dict(page, resizeAfter=1)])
        self.assertEqual(quick["frames"], [1, 1, 1, 1, 2])
        self.assertEqual(tick["frames"], [1, 1, 2, 2, 3])
        self.assertEqual(resized["frames"], [1, 2, 2, 2, 3])

    def test_literal_css_delimiters_preserve_escaped_and_quoted_braces(self):
        html = r"""
        <style>
        .first { --punctuation: "x;y}z"; --size: 39px !IMPORTANT; --size: 75px;
          width: var(--size); height: 8px !imporTant; height: 15px; color: teal }
        .second { --closing: \}; --other: url("s;t,u"); width: 23px; height: 5px }
        .last { width: 42px; height: 13px }
        </style>
        <p class="first">A</p><p class="second">B</p><p class="last">C</p>"""
        for page in evaluate(
            [dict(mode=mode, mask=67, nonce="", html=html) for mode in ("READ", "ACTIVE")]
        ):
            self.assertIn([39, 8], page["boxes"])
            self.assertIn([23, 5], page["boxes"])
            self.assertIn([42, 13], page["boxes"])
            self.assertEqual(page["paints"][0][0], 0xFF008080)

    def test_images_share_paints_and_pending_input_still_updates(self):
        html = "<p>Text</p>" + "".join(f"<img src=/i{i}.png>" for i in range(5))
        page = dict(html=html, mode="READ", mask=11, nonce="", serve={}, image=True)
        quick, tick, resized, broken = evaluate(
            [page, dict(page, tickAfter=2), dict(page, resizeAfter=1), dict(page, image=False)]
        )
        self.assertEqual(quick["frames"], [1, 1, 1, 1, 2])
        self.assertEqual(tick["frames"], [1, 1, 2, 2, 3])
        self.assertEqual(resized["frames"], [1, 2, 2, 2, 3])
        self.assertEqual(broken["draws"], 1)

    def test_large_active_sheets_keep_dynamic_rules_and_follow_viewport_changes(self):
        bulk = "<section hidden>" + "<div>node</div>" * 275 + "</section>"
        noise = "".join(f".unused{i}{{color:red}}" for i in range(2200))
        hidden = "@media(max-width:730px){" + ".title{color:purple}" * 2100 + "}"
        head = (
            "<style>"
            + noise
            + hidden
            + """
        .title{color:blue}
        .live{color:green}
        [data-notice]{color:purple}
        @media(max-width:730px){[data-notice]{color:orange}}
        </style>"""
        )
        body = (
            bulk
            + """<p class=title>Visible</p>
        <script>
        const line=document.querySelector('p');
        setTimeout(()=>{line.className='live'},5);
        setTimeout(()=>{line.setAttribute('data-notice','yes')},15);
        </script>"""
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=head + body)
        steps = [dict(advance=8), dict(advance=12), dict(event="RESIZE\t720\t405\t0")]
        first, live, attribute = evaluate([dict(case, steps=steps[:i]) for i in range(3)])
        self.assertIn(0xFF0000FF, first["paints"][0])
        self.assertIn(0xFF008000, live["paints"][0])
        self.assertIn(0xFF800080, attribute["paints"][0])
        resized = evaluate([dict(case, html=head.replace(hidden, "") + body, steps=steps)])[0]
        self.assertIn(0xFFFFA500, resized["paints"][0])

    def test_large_active_sheets_keep_absent_state_attributes(self):
        bulk = "<section hidden>" + "<div>node</div>" * 275 + "</section>"
        html = (
            bulk
            + """<style>p{color:blue}[open]{color:red}</style>
        <p>Visible</p><script>setTimeout(()=>document.querySelector("p").setAttribute("open",""), 5)</script>"""
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        before, after = evaluate([case, dict(case, steps=[dict(advance=8)])])
        self.assertIn(0xFF0000FF, before["paints"][0])
        self.assertIn(0xFFFF0000, after["paints"][0])

    def test_large_pages_wait_briefly_for_linked_css(self):
        html = "<link rel=stylesheet href=/main.css><p>Visible</p>" + "<i hidden></i>" * 520
        page = dict(mode="READ", mask=3, nonce="", html=html, stub="p{width:128px}")
        fast, slow = evaluate([page, dict(page, timeout=301)])
        for result in (fast, slow):
            self.assertTrue(result["waiting"])
            self.assertIn("Visible", result["text"])
            self.assertIn([128, None], result["boxes"])
        self.assertEqual(fast["draws"], 1)
        self.assertEqual(slow["draws"], 2)
        self.assertIn("Visible", slow["before"])

    def test_disclosure_controls_work_without_scripts(self):
        html = """
        <details name="group"><summary>Info</summary>Extra <p>More news</p></details>
        <details name="group" open><summary>Older</summary><p>Previous</p></details>
        <dialog>Closed modal</dialog>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate(
                [dict(mode=mode, mask=66, nonce="", html=html, keys=["Tab", "Enter"])]
            )[0]
            self.assertIn("Info", result["before"])
            self.assertIn("Previous", result["before"])
            self.assertNotIn("Extra", result["before"])
            self.assertNotIn("More news", result["before"])
            self.assertIn("Extra", result["text"])
            self.assertIn("More news", result["text"])
            self.assertNotIn("Previous", result["text"])
            self.assertNotIn("Closed modal", result["text"])

    def test_inserted_script_nonce(self):
        cases = [
            ("ACTIVE", "abc123xy", "ABCD", 5),
            ("ACTIVE", "nothing", "Start", 0),
            ("READ", "abc123xy", "Start", 0),
            ("ACTIVE", "", "Start", 0),
        ]
        pages = [
            dict(mode=mode, mask=2, nonce=value, html=PROTECTED) for mode, value, _, _ in cases
        ]
        for case, result in zip(cases, evaluate(pages), strict=True):
            with self.subTest(case=case):
                self.assertEqual(result["requests"], [])
                self.assertEqual(result["text"], case[2])
                self.assertEqual(result["report"][:5], [case[3], 0, 0, 0, 0])

if __name__ == "__main__":
    unittest.main()
