import base64
import hashlib
from html.entities import html5
import json
import shutil
import subprocess
import unittest
from xml.etree import ElementTree

from script_modules import defer_module_links, reserve_module_flag
from web_engine import SCRIPTS
from web_features import FEATURES, source
from web.fixtures import ENCODING

NODE = shutil.which("node")
DRIVER = r"""
const fs = require('node:fs');
const {createHash} = require('node:crypto');
const vm = require('node:vm');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
async function test(page) {
    const requests = [], vectors=[], canvases=[], features=[];
    let frame, report, clock = 10, pending = [], draws = 0, edits = 0, alarm = 0;
    const timeline = [];
    let compilationBlocked=false, filters=0;
    const context = vm.createContext({Intl:undefined},{codeGeneration:{strings:!page.restricted,wasm:false}});
    const evaluate = source => vm.runInContext(source, context, {timeout: 2000});
    if (page.timing) context.elapse = ms => { clock += ms; };
    const dynamicResults = [], moduleNames=[], prepared=new Map();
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
        feature(name) {
            if (!Object.hasOwn(input.features, name)) throw new TypeError('Unknown feature');
            features.push(name);
            return evaluate(input.features[name]);
        },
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
        moduleDigests(text) {
            return Object.fromEntries(['sha256','sha384','sha512'].map(
                name=>[name,createHash(name).update(text,'utf8').digest('base64')]
            ));
        },
        verifyModule(record, token) {
            const match=/^(sha256|sha384|sha512)-([\w+/_-]+=*)$/.exec(token);
            return !!match && record[match[1]]===match[2];
        },
        prepare(text,name,url){
            if(text!==page.expectedModule && text!==(page.expectedDependencies?.[name]??'void 0'))
                throw new Error('Unverified dependency list');
            prepared.set(name,text);
            return text===page.expectedModule ? page.imports||[] : [];
        },
        module(name,links){
            if(page.expectedImport && (!prepared.has(page.expectedImport)||!Object.values(links[name]).includes(page.expectedImport)))throw new Error('Dependency missing');
            const entry = name === page.libraryEntry && prepared.get(name) === 'void 0';
            if(!entry && (!page.expectedModule || prepared.get(name)!==page.expectedModule))
                throw new Error('Unverified module');
            moduleNames.push(name);
            return evaluate(prepared.get(name));
        },
        blockCompilation(){compilationBlocked=true;},
        filterStyles(value) { filters++; return value; },
        stage(id) {
            if (id === 20 && page.styleCost) {
                clock += page.styleCost;
                page.styleCost = 0;
            }
        },
        collect() { return !!page.pressure; },
        now: () => clock,
        imageRoom: () => 0,
        canvas(slot, width, height, pixels) {
            if (pixels.byteLength !== width * height * 4) throw new RangeError('Bad canvas frame');
            canvases.push([slot, width, height, [...new Uint8Array(pixels, 0, Math.min(24, pixels.byteLength))]]);
            return slot;
        },
        image(data,vector) {
            if((page.image&&vector) || page.traceImages)vectors.push(data);
            return page.image ? (1<<24)|(15<<12)|15:0;
        },
        bounds: id => page.rects?.[id] || page.rect || null,
        schedule(ms) { alarm = ms; },
        draw(text, batch) {
            const data = JSON.parse(text);
            if (batch) {
                if (page.batchCap && pending.length + data.length > page.batchCap) return null;
                pending.push(...data);
                return true;
            }
            if (data.edit) {
                const target = frame?.nodes.find(n=>n.field && n.node===data.edit.node);
                if (page.rejectEdit || !frame?.retain || !target || pending.length) return false;
                Object.assign(target,data.edit);
                edits++;
                draws++;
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
            if(page.approvals && (text==='RELOAD' || text.startsWith('LANG ')))return true;
            return !!page.stub || !!page.binary || !!page.serve;
        },
    };
    const handler = evaluate(input.engine);
    const header = ['LOAD', 800, 450, 0, page.mode, page.address || 'https://example.org/', page.unprotected?0:1, page.mask, page.nonce, page.allowExternal?1:0, page.external?1:0, page.externalImages?1:0, page.french?1:0];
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
        if (typeof key==='object' && (key.click || key.hover)) {
            const label=key.click || key.hover;
            let node=frame.nodes.flatMap(b=>b.runs||[]).find(r=>r.node&&r.text===label);
            if(!node) {
                let box=frame.nodes.find(b=>b.runs?.some(r=>r.text===label));
                for(let depth=0;box&&depth<frame.nodes.length;depth++){
                    if(box.node){node=box;break;}
                    const parent=frame.nodes[box.parent];
                    if(!parent||parent===box)break;
                    box=parent;
                }
            }
            if(!node)throw new Error('Missing pointer target '+label);
            const position=key.point?(key.hover?'\t':'\t\t')+key.point.join('\t'):'';
            handler((key.hover?'HOVER\t':'CLICK\t')+node.node+position);
        } else handler('KEY\t0\n'+key);
        await new Promise(resolve=>setImmediate(resolve));
        handler();
    }
    for (const step of page.steps||[]) {
        if(step.collect)global.gc();
        if(step.rect)page.rect=step.rect;
        if(step.styleCost)page.styleCost=step.styleCost;
        if(step.advance)clock+=step.advance;
        handler(step.event||'TIMER');
        await new Promise(resolve=>setImmediate(resolve));
        handler();
        if (page.timing) timeline.push([draws, alarm]);
    }
    const first=frame?.title;
    const frames=[], windowSizes=[];
    if(page.serve){
        for(let index=1;index<=requests.length && index<=120;index++){
            const ticket=page.requestOrder?.[index-1]??index;
            if(ticket>requests.length)throw new Error('Request not started');
            windowSizes.push(requests.length-index+1);
            if (page.advance)clock+=page.advance;
            if(page.updateProgress)evaluate('document.getElementById("progress").textContent='+ticket);
            const item=requests[ticket-1];
            if (page.denied?.includes(item))continue;
            const response=page.serve[item]??(item.startsWith("SCRIPT ")?"void 0":"body{margin:0}");
            if(page.assetImage===item)
                handler('BINARY\t'+ticket+'\timage/png',evaluate('new ArrayBuffer(16)'));
            else handler('RESOURCE\t'+ticket+'\t1\n'+response);
            await new Promise(resolve=>setImmediate(resolve));
            handler();
            frames.push(draws);
            if(ticket===page.importAfter) {
                if(page.activate)handler('KEY\t0\nEnter');
                invokeImports(page.importParent);
                await new Promise(resolve=>setImmediate(resolve));
                handler();
            }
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
        handler('RESOURCE\t1\t1'+(page.jsonReply?'\tapplication/json':'')+'\n'+page.stub);
        await new Promise(resolve=>setImmediate(resolve));
        handler();
    }
    const text = frame.nodes.flatMap(n => (n.runs || []).map(r => r.text)).join(' ');
    const boxes = frame.nodes.filter(n=> n.css?.size).map(n=>n.css.size);
    const pictureLimits=frame.nodes.filter(n=>n.picture).map(n=>n.css?.max||null);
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
    const objects=frame.nodes.filter(n=>n.object).map(n=>n.object);
    const paints=frame.nodes.filter(n=>n.runs?.length).map(n=>[n.runs[0].color,n.background??0]);
    const type=frame.nodes.flatMap(n=>n.runs||[]).filter(r=>r.spacing||r.font>=17).map(r=>[r.text,r.font,r.spacing]);
    const gradients=frame.nodes.filter(n=>n.gradients).map(n=>n.gradients);
    const shadows=frame.nodes.filter(n=>n.shadows).map(n=>n.shadows);
    const placements=frame.nodes.filter(n=>n.placement).map(n=>n.placement);
    const ranks=frame.nodes.filter(n=>n.stack!==undefined).map(n=>n.stack);
    const rings=frame.nodes.filter(n=>n.ring).length;
    const fields=frame.nodes.filter(n=>n.field&&n.node).map(n=>n.runs[0]?.text);
    const concealed=frame.nodes.flatMap(n=>n.runs||[]).filter(r=>r.concealed).map(r=>r.text);
    const containment=frame.nodes.filter(n=>n.css?.contain_size).map(n=>n.css.size);
    return {features, filters, windowSizes, containment, concealed, pictureLimits, fields, dynamicResults, moduleNames, rings, compilationBlocked, text, type, groups, rows, decorated, cells, masks, textures, vectors, canvases, tints, objects, paints, gradients, shadows, placements, ranks, anchored, waiting, draws, edits, frames, timeline, partial: !!frame.partial, before, first, report, requests, boxes, grids, implicit, title: frame.title, password:!!frame.password, nodes:frame.nodes.length};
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
    engine = source(SCRIPTS)
    features = {key: item.source() for key, item in FEATURES.items()}
    response = subprocess.run(
        [NODE, "--expose-gc", "-e", DRIVER],
        input=json.dumps(
            {"engine": engine, "features": features, "pages": pages, "references": html5}
        ).encode(),
        capture_output=True,
        timeout=15,
    )
    if response.returncode:
        raise AssertionError(response.stderr.decode(errors="replace")[-1200:])
    return json.loads(response.stdout)

class ModuleCompiler(unittest.TestCase):
    def test_patch_rejects_conflicting_flags_and_unexpected_linkage(self):
        flag = b"#define JS_EVAL_FLAG_UNUSED   (1 << 4)\n"
        for source in (b"", flag + flag, flag + b"#define JS_EVAL_FLAG_DEFER_LINK 1\n"):
            with self.assertRaises(ValueError):
                reserve_module_flag(source)
        reserved = reserve_module_flag(flag)
        self.assertIn(b"JS_EVAL_FLAG_DEFER_LINK", reserved)
        with self.assertRaises(ValueError):
            defer_module_links(reserved + b"m->func_obj = fun_obj;\n")

@unittest.skipUnless(NODE, "Node is required for JavaScript policy tests")
class DocumentPolicy(unittest.TestCase):
    def check_script(self, html, mask=66):
        page = dict(mode="ACTIVE", mask=mask, nonce="", html=html)
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["report"][:5], [1, 0, 0, 0, 0])
        self.assertEqual(result["title"], "Passed", result)

    def test_optional_features_are_deferred_and_loaded_once_per_document(self):
        pages = [
            dict(mode="READ", html="<p>News</p>"),
            dict(
                mode="ACTIVE",
                mask=66,
                nonce="",
                html="""
                <p>Waiting</p><canvas width=32 height=16></canvas>
                <script>
                const canvas = document.querySelector('canvas');
                canvas.width = 64;
                if (typeof __lumen === 'undefined' && !canvas.getContext('webgl'))
                    document.title = 'Deferred';
                </script>
                """,
            ),
            dict(
                mode="ACTIVE",
                mask=66,
                nonce="",
                html="""
                <p>Using features</p><canvas width=48 height=16></canvas>
                <script>
                const canvas = document.querySelector('canvas');
                const context = canvas.getContext('2d');
                const classes = [Headers, Request, Response, XMLHttpRequest, ProgressEvent];
                const locale = new Intl.NumberFormat('fr');
                const matrix = new DOMMatrix();
                if (context === canvas.getContext('2d') && context instanceof CanvasRenderingContext2D &&
                    matrix instanceof DOMMatrixReadOnly && matrix.isIdentity &&
                    new Response('ok').headers instanceof Headers &&
                    locale.format(42) === (42).toLocaleString('fr') &&
                    classes.every(c => c === globalThis[c.name]))
                    document.title = 'Ready';
                </script>
                """,
            ),
        ]
        passive, idle, active = evaluate(pages)
        self.assertEqual(passive["features"], [])
        self.assertEqual(idle["features"], [])
        self.assertEqual(idle["title"], "Deferred")
        self.assertEqual(active["title"], "Ready")
        self.assertCountEqual(active["features"], ["drawing", "network", "intl", "matrices"])
        self.assertEqual(active["requests"], [])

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

    def test_platform_and_window_metadata_are_consistent_and_private(self):
        self.check_script("""
        <p>Example</p><script>
        const visible = window.name === '' && window.length === 0 && window.frames === window &&
            window.origin === 'https://example.org' && window.isSecureContext &&
            navigator instanceof Navigator && navigator.platform === 'Lumen' &&
            navigator.userAgent === 'Lumen/0.1' && navigator.appVersion === '0.1' &&
            navigator.appCodeName === 'Mozilla' && navigator.appName === 'Netscape' &&
            navigator.product === 'Gecko' && !navigator.cookieEnabled && !navigator.javaEnabled() &&
            navigator.maxTouchPoints === 0 && navigator.plugins.length === 0 &&
            navigator.plugins.item(42) === null && navigator.mimeTypes.namedItem('test') === null;
        window.name = 'private';
        if (visible && window.name === 'private' && !document.referrer) document.title = 'Passed';
        </script>
        """)

    def test_inline_telemetry_filters_recognize_loaders_without_filtering_related_terms(self):
        html = """
        <p>Example</p>
        <script>
        const host = "https://c.go-mpulse.net/";
        const label = "BOOMR";
        const key = "_boomrl";
        window.ran = document.createElement('iframe').contentWindow || true;
        </script>
        <script>
        const trap = ['gtm.start', 'gtm.js', 'dataLayer', 'www.googletagmanager.com/gtm.js'];
        window.trap = true;
        </script>
        <script>
        const help = 'How to use BOOMR and go-mpulse.net or googletagmanager.com/gtm.js';
        const dataLayer = [];
        if (!window.ran && !window.trap) document.title = 'Passed';
        </script>
        """
        result = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertEqual(result["report"][:5], [1, 2, 0, 0, 0])
        self.assertEqual(result["requests"], [])

    def test_performance_marks_measures_and_entries_are_page_local(self):
        self.check_script("""
        <p>Example</p><script>
        const detail = {request: [3]};
        const start = performance.mark('start', {startTime: 9, detail});
        performance.mark('start', {startTime: 4});
        detail.request[0] = 77;
        const stop = performance.mark('stop', {startTime: 14});
        const a = performance.measure('span', 'start', 'stop');
        const b = performance.measure('span', {end: 'stop', duration: 2, detail});
        const c = performance.measure('span', {start: 2, duration: 13});
        const ordered = performance.getEntriesByName('span', 'measure').map(e => e.startTime);
        const first = performance.getEntriesByType('mark');
        first.length = 0;
        const isolated = new PerformanceMark('outside', {startTime: 21});
        const valid = performance instanceof Performance && performance.timeOrigin > 0 &&
            start instanceof PerformanceMark && start instanceof PerformanceEntry &&
            start.detail !== detail && start.detail.request[0] === 3 && stop.detail === null &&
            a instanceof PerformanceMeasure && a.startTime === 4 && a.duration === 10 &&
            b.startTime === 12 && b.duration === 2 && b.detail.request[0] === 77 &&
            c.duration === 13 && JSON.stringify(ordered) === '[2,4,12]' &&
            performance.getEntriesByType('mark').length === 3 &&
            performance.getEntriesByName('outside').length === 0 &&
            isolated.toJSON().entryType === 'mark' && performance.getEntriesByType('resource').length === 0;
        performance.clearMarks('start');
        performance.clearMeasures('span');
        if (valid && performance.getEntriesByType('measure').length === 0 &&
            performance.getEntriesByType('mark')[0] === stop) document.title = 'Passed';
        </script>
        """)

    def test_invalid_marks_and_measure_options_never_create_entries(self):
        self.check_script("""
        <p>Example</p><script>
        const cases = [
            [() => performance.mark('early', {startTime: -1}), 'TypeError'],
            [() => performance.mark('navigationStart'), 'SyntaxError'],
            [() => performance.mark('x', {detail: document}), 'DataCloneError'],
            [() => performance.mark('x', {detail: 'x'.repeat(4096)}), 'QuotaExceededError'],
            [() => performance.measure('x', 'missing'), 'SyntaxError'],
            [() => performance.measure('x', {duration: 4}), 'TypeError'],
            [() => performance.measure('x', {start: 1, duration: 3, end: 4}), 'TypeError'],
            [() => performance.measure('x', {start: 1}, 'foo'), 'TypeError'],
            [() => performance.measure('x', {start: 1, end: -1}), 'TypeError']
        ];
        const valid = cases.every(([call, name]) => {
            try { call(); return false } catch (e) { return e.name === name }
        });
        if (valid && performance.getEntriesByType('mark').length === 0 &&
            performance.getEntriesByType('measure').length === 0) document.title = 'Passed';
        </script>
        """)

    def test_performance_observers_batch_order_and_detach(self):
        html = """
        <p>Example</p><script>
        performance.mark('first', {startTime: 6});
        const received = [];
        const ob = new PerformanceObserver((list, source) => {
            received.push(list.getEntries().map(e => e.name).join(' '));
            if (source !== ob || !(list instanceof PerformanceObserverEntryList) ||
                list.getEntriesByName('second').length !== 1 ||
                list.getEntriesByType('measure').length !== 1)
                received.push('bad');
            ob.disconnect();
            performance.mark('later');
            document.title = received.join(',');
        });
        ob.observe({type: 'mark', buffered: true});
        ob.observe({type: 'measure'});
        const other = new PerformanceObserver(() => {document.title = 'extra'});
        other.observe({entryTypes: ['mark']});
        performance.mark('second', {startTime: 2});
        performance.measure('between', {start: 4, end: 12});
        if (other.takeRecords().length !== 1 || other.takeRecords().length !== 0 ||
            !PerformanceObserver.supportedEntryTypes.includes('mark')) received.push('bad');
        other.disconnect();
        performance.clearMarks();
        </script>
        """
        page = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, steps=[{"advance": 5}, {"advance": 10}]
        )
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "second between first")
        self.assertEqual(result["requests"], [])

    def test_navigation_events_and_animation_frames_use_document_time(self):
        html = """
        <p>Example</p><script>
        const nav = performance.getEntriesByType('navigation')[0];
        let stamp;
        elapse(8);
        document.addEventListener('DOMContentLoaded', e => {
            stamp = e.timeStamp;
            elapse(3);
        });
        window.addEventListener('load', () => {
            elapse(6);
            requestAnimationFrame(time => {
                if (nav instanceof PerformanceNavigationTiming && nav.type === 'navigate' &&
                    nav.name === 'https://example.org/' && nav.startTime === 0 &&
                    nav.domInteractive === 8 && nav.domContentLoadedEventStart === 8 &&
                    nav.domContentLoadedEventEnd === 11 && stamp === 8 &&
                    nav.loadEventStart === 11 && nav.loadEventEnd === 17 && nav.duration === 17 &&
                    time === performance.now() && time === 37 &&
                    performance.timing.loadEventEnd === Math.floor(performance.timeOrigin + 17))
                    document.title = 'Passed';
            });
        });
        </script>
        """
        page = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, timing=True, steps=[{"advance": 20}]
        )
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Passed")
        self.assertEqual(result["requests"], [])

    def test_retained_input_keeps_events_and_invalidates_on_mutation(self):
        body = """<input><p>Initial</p><script>
        const field = document.querySelector('input');
        field.focus();
        field.addEventListener('beforeinput', e => { if (e.data === 'z') e.preventDefault() });
        field.addEventListener('input', () => {
            if (field.value === 'abc') document.querySelector('p').firstChild.data = 'Updated';
            if (field.value === 'abcd') document.querySelector('p').style.color = 'red';
        });
        </script>"""
        page = dict(mode="ACTIVE", mask=66, nonce="", html=body, keys=list("azbcde") + ["Left"])
        kept, fallback = evaluate([page, dict(page, rejectEdit=True)])
        self.assertEqual(kept["edits"], 4)
        self.assertEqual(fallback["edits"], 0)
        for result in (kept, fallback):
            self.assertIn("abcde", result["text"])
            self.assertIn("Updated", result["text"])
            self.assertIn([0xFFFF0000, 0], result["paints"])

    def test_focused_input_survives_an_interrupted_style_pass(self):
        body = (
            "<div>"
            + "<i>item</i>" * 260
            + """</div>
            <input type=search>
            <script>
            const field = document.querySelector('input');
            field.focus();
            field.addEventListener('input', () => {
                if (field.value === 'p') document.body.className = 'typing';
                document.title = field.value;
            });
            </script>"""
        )
        events = [dict(event=f"KEY\t0\n{ch}") for ch in "poe"]
        case = dict(mode="ACTIVE", mask=66, nonce="", html=body, steps=events)
        slow = [dict(events[0], styleCost=1300), *events[1:], dict(advance=20)]
        for result in evaluate([case, dict(case, steps=slow)]):
            self.assertEqual(result["title"], "poe")
            self.assertEqual(result["fields"], ["poe"])

    def test_large_pages_echo_keys_during_a_delayed_suggestion_update(self):
        html = (
            "<div>"
            + "<i hidden>item</i>" * 550
            + """</div>
            <input type=search><p>Waiting</p>
            <script>
            const field = document.querySelector("input");
            field.focus();
            field.addEventListener("input", () => {
                setTimeout(() => {
                    document.body.className = "active";
                    document.querySelector("p").textContent = field.value;
                }, 12);
            });
            </script>"""
        )
        keys = [
            dict(event="KEY\t0\np"),
            dict(advance=15),
            dict(advance=40, event="KEY\t0\no"),
            dict(advance=40, event="KEY\t0\ne"),
        ]
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True, steps=keys)
        finished = dict(case, steps=keys + [dict(advance=180)])
        fast, full, fallback = evaluate([case, finished, dict(finished, rejectEdit=True)])
        self.assertEqual(fast["edits"], 3)
        self.assertIn("Waiting", fast["text"])
        self.assertEqual(fast["fields"], ["poe"])
        for page in [full, fallback]:
            self.assertEqual(page["fields"], ["poe"])
            self.assertNotIn("Waiting", page["text"])
            self.assertEqual(page["text"].count("poe"), 2)
            self.assertEqual(page["timeline"][-1][1], 0)

    def test_script_leaves_share_a_separate_bounded_node_allowance(self):
        html = """<title>Start</title><p>Start</p><script>
        for (let i=0; i<1024; ++i) {
            document.createTextNode('test');
            document.createComment('marker');
        }
        let count = 0;
        try {
            for (; count < 6100; ++count) document.createTextNode('one');
        } catch (error) {
            if (error instanceof RangeError && count > 5000 && count <= 5120)
                document.querySelector("title").firstChild.data = 'Passed';
        }
        </script>"""
        self.check_script(html)

    def test_only_collected_nodes_release_quota_between_interactions(self):
        html = """
        <title>Start</title><button>Build</button><input id=field><p>Demo</p>
        <script>
        const keep = [];
        document.querySelector("button").onclick = () => {
            for (let i = 0; i < 3800; ++i) {
                const node = document.createElement('span');
                if (PRESERVE) keep.push(node);
            }
            document.getElementById('field').focus();
        };
        document.oninput = () => {
            let count = 0;
            try {
                for (; count < 4500; count++) keep.push(document.createElement('div'));
            } catch (e) {
                if (!(e instanceof RangeError)) throw e;
            }
            document.querySelector("title").firstChild.data = count >= 3000 && count <= 3400 ? "Released" :
                count >= 1200 && count <= 1320 ? "Retained" : "Unexpected " + count;
        };
        </script>"""
        case = dict(
            mode="ACTIVE",
            mask=66,
            nonce="",
            keys=[dict(click="Build")],
            steps=[dict(collect=True, advance=250, event="KEY\t0\na"), dict(advance=300)],
        )
        kept, released = evaluate(
            [dict(case, html=html.replace("PRESERVE", value)) for value in ("true", "false")]
        )
        self.assertEqual(kept["title"], "Retained")
        self.assertEqual(released["title"], "Released")

    def test_restyle_keeps_scoped_rules_and_discards_old_ancestor_matches(self):
        body = (
            """<style>.active .note { width:82px } .idle .note { width:115px }</style>
            <section class=active><div class=note>Main</div><div class=note>Second</div></section>
            <x-item><template shadowrootmode=open>
              <style>:host(.on) .note { width:111px }</style>
              <p class=note>Inside</p></template></x-item>
            <input>
            <script>
            const field = document.querySelector('input');
            field.focus();
            field.addEventListener('input', () => {
                document.querySelector('section').className = 'idle';
                document.querySelector('x-item').className = 'on';
            });
            </script>"""
            + "<i hidden>item</i>" * 270
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=body)
        before, after = evaluate([case, dict(case, keys=["a", "b"])])
        self.assertEqual(before["boxes"].count([82, None]), 2)
        self.assertNotIn([111, None], before["boxes"])
        self.assertEqual(after["boxes"].count([115, None]), 2)
        self.assertNotIn([82, None], after["boxes"])
        self.assertIn([111, None], after["boxes"])
        self.assertEqual(after["fields"], ["ab"])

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

    def test_pointer_input_maps_coordinates_and_orders_focus_events(self):
        html = """
        <input id=old><button>Open</button><p id=output></p>
        <script>
        const field = document.getElementById('old');
        const button = document.querySelector('button');
        const log = [];
        field.focus();
        for (const kind of ['pointerdown','mousedown','focusout','focusin','pointerup','mouseup','click']) {
            document.addEventListener(kind, e => {
                if (kind.startsWith('focus')) {
                    const related = e.target === button ? field : button;
                    if (!(e instanceof FocusEvent) || e.relatedTarget !== related) log.push('bad-focus');
                } else {
                    if (!(e instanceof MouseEvent) || e.clientX !== 46 || e.clientY !== 18)
                        log.push('bad-position');
                    if ((kind.startsWith('pointer') || kind === 'click') &&
                        (!(e instanceof PointerEvent) || !e.isPrimary || e.pointerType !== 'mouse'))
                        log.push('bad-pointer');
                    if (e.buttons !== Number(kind.endsWith('down'))) log.push('bad-buttons');
                }
                log.push(kind);
                document.getElementById('output').textContent = log.join(' ');
            });
        }
        </script>"""
        case = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, keys=[dict(click="Open", point=[46, 18])]
        )
        result = evaluate([case])[0]
        self.assertIn(
            "pointerdown mousedown focusout focusin pointerup mouseup click", result["text"]
        )

    def test_cancelled_pointer_skips_mouse_compatibility_and_releases_capture(self):
        html = """
        <button>Choose</button><p id=output></p><script>
        const button = document.querySelector('button');
        const log = [];
        button.onpointerdown = e => {
            e.preventDefault();
            button.setPointerCapture(e.pointerId);
            if (button.hasPointerCapture(e.pointerId)) log.push('pressed');
        };
        for (const kind of ['mousedown','focus','mouseup','pointerup','gotpointercapture','lostpointercapture']) {
            button.addEventListener(kind, () => log.push(kind));
        }
        button.onclick = e => {
            if (!button.hasPointerCapture(e.pointerId) && e.pointerId === 1) log.push('click');
            document.getElementById('output').textContent = log.join(' ');
        };
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=[dict(click="Choose")])
        self.assertIn(
            "pressed gotpointercapture pointerup lostpointercapture click",
            evaluate([case])[0]["text"],
        )

    def test_script_click_and_removed_pointer_target_cannot_synthesize_another_press(self):
        html = """
        <p>Click target</p><button>Open</button><script>
        const button = document.querySelector('button');
        button.onclick = e => {
            document.title = e.pointerId === -1 && e.detail === 0 ? 'Script' : 'Unexpected';
        };
        button.onpointerdown = () => {
            if (document.title === 'Script') document.title = 'Removed';
            button.remove();
        };
        button.click();
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=[dict(click="Open")])
        self.assertEqual(evaluate([case])[0]["title"], "Removed")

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

    def test_framework_boolean_setters_are_on_the_matching_html_interfaces(self):
        self.check_script("""
        <button disabled=false>Save</button>
        <input required readonly>
        <textarea disabled></textarea>
        <select multiple><optgroup disabled><option>Item</option></optgroup></select>
        <script>
        function apply(el,key,value) {
            for(let p=el;p&&p!==Element.prototype;p=Object.getPrototypeOf(p)) {
                if(Object.getOwnPropertyDescriptor(p,key)?.set){el[key]=value;return;}
            }
            el.setAttribute(key,value);
        }
        const button=document.querySelector('button'), input=document.querySelector('input');
        const textarea=document.querySelector('textarea'), select=document.querySelector('select');
        const group=document.querySelector('optgroup');
        let count=0;
        button.onclick=()=>count++;
        button.click();
        const blocked=button.disabled && button.matches(':disabled') && count===0;
        apply(button,'disabled',false);
        apply(input,'readOnly',false);
        apply(textarea,'disabled',false);
        apply(select,'multiple',false);
        apply(group,'disabled',false);
        button.click();
        const enabled=button.matches(':enabled') && !button.hasAttribute('disabled');
        apply(button,'disabled',true);
        button.click();
        if(blocked && enabled && count===1 && button.disabled && !textarea.disabled &&
            !group.disabled && !input.readOnly && input.required && !select.multiple &&
            group instanceof HTMLOptGroupElement && !('disabled' in document.body) &&
            !('defer' in select) && !('required' in button)) document.title='Passed';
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

    def test_xhr_uses_the_fetch_policy_and_dispatches_progress_in_order(self):
        html = """
        <p>Example</p><script>
        const xhr = new XMLHttpRequest();
        const events = [];
        xhr.addEventListener('readystatechange', () => events.push(xhr.readyState));
        xhr.onloadstart = () => events.push('start');
        xhr.onprogress = e => {
            if (e instanceof ProgressEvent && e.loaded === 11 && e.total === 11 && e.lengthComputable)
                events.push('progress');
        };
        xhr.onload = () => {
            if (xhr.response.ok && xhr.status === 200 && xhr.responseURL === 'https://example.org/a.json' &&
                xhr.readyState === XMLHttpRequest.DONE && xhr.DONE === 4 &&
                xhr.getResponseHeader('Content-Type') === 'application/json' &&
                xhr.getResponseHeader('set-cookie') === null &&
                xhr.getAllResponseHeaders().includes('content-type: application/json')) {
                try { xhr.responseText } catch (e) {
                    if (e.name === 'InvalidStateError') events.push('locked')
                }
            }
        };
        xhr.onloadend = () => { document.title = events.join(',') };
        xhr.open('get', './a.json#id');
        xhr.responseType = 'json';
        xhr.send();
        </script>
        """
        page = dict(
            mode="ACTIVE", mask=320, nonce="", html=html, stub='{"ok":true}', jsonReply=True
        )
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], ["FETCH https://example.org/a.json"])
        self.assertEqual(result["title"], "1,start,2,3,progress,4,locked")

    def test_xhr_aborts_queued_requests_ignores_old_replies_and_honors_timeout(self):
        html = """
        <p>Example</p><script>
        const events = [];
        const xhr = new XMLHttpRequest();
        xhr.onabort = () => events.push('abort'+xhr.readyState);
        xhr.onload = () => events.push('stale');
        xhr.ontimeout = () => events.push('timeout'+xhr.status);
        xhr.onloadend = () => { document.title = events.join(',') };
        xhr.open('GET', '/old');
        xhr.send();
        xhr.open('GET', '/cancelled');
        xhr.send();
        xhr.abort();
        if (xhr.readyState === xhr.UNSENT) events.push('reset');
        xhr.open('GET', '/timeout');
        xhr.timeout = 8;
        xhr.send();
        </script>
        """
        page = dict(
            mode="ACTIVE", mask=320, nonce="", html=html, stub="late", steps=[{"advance": 10}]
        )
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], ["FETCH https://example.org/old"])
        self.assertEqual(result["title"], "abort4,reset,timeout0")

    def test_xhr_rejects_credentials_writes_headers_and_nonlocal_urls(self):
        html = """
        <p>Example</p><script>
        const xhr = new XMLHttpRequest();
        let failures = 0;
        for (const action of [
            () => xhr.send(),
            () => xhr.open('POST', '/pay'),
            () => xhr.open('DELETE', '/test'),
            () => xhr.open('GET', '/sync', false),
            () => xhr.open('GET', '/x', true, 'user', 'pw'),
            () => xhr.open('GET', 'http://example.org/link'),
            () => xhr.open('GET', 'https://elsewhere.example.org/info'),
            () => xhr.open('GET', 'file:///local'),
            () => xhr.withCredentials = true,
        ]) { try { action() } catch { failures++ } }
        xhr.open('GET', '/blocked');
        try { xhr.setRequestHeader('Authorization', 'Bearer example') } catch { failures++ }
        try { xhr.send('body') } catch { failures++ }
        xhr.onerror = () => {
            if (!xhr.withCredentials && xhr.status === 0 && !xhr.responseURL && failures === 11)
                document.title = 'Denied';
        };
        xhr.send();
        </script>
        """
        page = dict(mode="ACTIVE", mask=64, nonce="", html=html)
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["title"], "Denied")

    def test_xhr_text_binary_and_reentrant_abort(self):
        html = """
        <p>Example</p><script>
        const xhr = new XMLHttpRequest();
        xhr.open('GET', '/one');
        xhr.onreadystatechange = () => {
            if (xhr.readyState === 2) {
                xhr.abort();
                xhr.onreadystatechange = null;
                xhr.open('GET', '/two');
                xhr.send();
            }
        };
        xhr.onload = () => {
            if (xhr.responseText === 'é😊' && xhr.response === xhr.responseText) document.title = 'Passed';
        };
        xhr.send();
        </script>
        """
        serve = {"FETCH https://example.org/one": "first", "FETCH https://example.org/two": "é😊"}
        binary = """
        <p>Example</p><script>
        const xhr = new XMLHttpRequest();
        xhr.open('GET', '/pic');
        xhr.responseType = 'arraybuffer';
        xhr.onload = () => {
            if (xhr.response.byteLength === 6 && new Uint8Array(xhr.response)[0] === 255 &&
                xhr.getResponseHeader('Content-type') === 'image/jpeg') document.title = 'Passed';
        };
        xhr.send();
        </script>
        """
        result = evaluate(
            [
                dict(mode="ACTIVE", mask=320, nonce="", html=html, serve=serve),
                dict(mode="ACTIVE", mask=320, nonce="", html=binary, binary="image/jpeg"),
            ]
        )
        self.assertEqual(result[0]["requests"], list(serve))
        self.assertEqual(result[1]["requests"], ["FETCH https://example.org/pic"])
        self.assertEqual([r["title"] for r in result], ["Passed", "Passed"])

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

    def test_unicode_encoder_and_streaming_decoder_respect_offsets_bom_and_invalid_input(self):
        self.check_script(
            r"""
        <title>Waiting</title><p>Unicode</p><script>
        """
            + ENCODING
            + """
        if(exerciseEncoding())document.title='Passed';
        </script>
        """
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

    def test_immutable_text_blobs_share_storage_within_the_object_url_limit(self):
        html = r"""
        <title>Waiting</title><p>Text resources</p><script>
        (async()=>{
            const source='abcd'.repeat(131072);
            const blob=new Blob([source], {type:'TEXT/PLAIN'});
            const file=new File([blob],'test.txt');
            const left=URL.createObjectURL(blob), right=URL.createObjectURL(blob);
            URL.revokeObjectURL(left);
            let rejected=0;
            try { URL.createObjectURL(new Blob(['x'])); }
            catch(e) { if(e.name==='QuotaExceededError') rejected++; }
            for (const parts of [[source+'x'],[source,'x'],['é'.repeat(140000)]]) {
                try { new Blob(parts); } catch(e) { if(e instanceof RangeError) rejected++; }
            }
            const bytes=await blob.bytes();
            bytes[0]=0;
            const mixed=new Blob([blob.slice(0,2048),new Uint8Array([33]),'é']);
            const response=await fetch(right);
            URL.revokeObjectURL(right);
            const again=URL.createObjectURL(file);
            URL.revokeObjectURL(again);
            if(blob.size===524288 && blob.type==='text/plain' && rejected===4 &&
               (await response.text())===source && await file.slice(-3).text()==='bcd' &&
               (await blob.text())===source && (await mixed.text())===source.slice(0,2048)+'!é' &&
               (await blob.slice(0,4).bytes())[0]===97) document.title='Passed';
        })();
        </script>"""
        case = dict(mode="ACTIVE", mask=330, nonce="", html=html, unprotected=True)
        result = evaluate([case])[0]
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["title"], "Passed", result)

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

    def test_collapsed_absolute_menus_yield_space_to_visible_content(self):
        menu = (
            '<section style="position:absolute;visibility:hidden">'
            + "<div>X</div>" * 80
            + "</section>"
        )
        html = "<nav>" + menu * 17 + "</nav><main><a href='/open'>Welcome</a></main>"
        result = evaluate([dict(html=html, mode="ACTIVE", mask=66, nonce="")])[0]
        self.assertIn("Welcome", result["text"])
        self.assertIn("/open", str(result["rows"]))
        self.assertTrue(result["partial"])
        self.assertLessEqual(result["nodes"], 1280)

    def test_deferred_geometry_preserves_overrides_flow_and_measurement(self):
        html = """
        <aside style="position:absolute;visibility:hidden">
          <div style="width:99px;height:53px">Closed</div>
        </aside>
        <aside style="position:fixed;visibility:hidden">
          <div style="position:absolute;visibility:hidden">
            <a href="/visit" style="visibility:visible">Visit</a>
          </div>
        </aside>
        <div style="visibility:hidden;width:77px;height:41px"></div>
        """
        crowded = html + "<div>Additional</div>" * 710
        short = html + "<i hidden></i>" * 710
        long, measured = evaluate(
            [dict(html=case, mode="ACTIVE", mask=66, nonce="") for case in [crowded, short]]
        )
        self.assertIn("/visit", str(long["rows"]))
        self.assertIn([77, 41], long["boxes"])
        self.assertIn([99, 53], measured["boxes"])
        self.assertFalse(measured["partial"])

    def test_visibility_reserves_geometry_and_allows_visible_children(self):
        html = """
        <div style="width:280px;height:53px;visibility:hidden">
          <a href="/unused">Hidden</a><a href="/show" style="visibility:visible">Visible</a>
        </div><div style="display:none;width:319px;height:57px">Not measured</div>
        """
        result = evaluate([dict(html=html, mode="ACTIVE", mask=66, nonce="")])[0]
        self.assertIn([280, 53], result["boxes"])
        self.assertNotIn([319, 57], result["boxes"])
        self.assertIn("Hidden", result["concealed"])
        self.assertNotIn("Visible", result["concealed"])
        self.assertNotIn("/unused", str(result["rows"]))
        self.assertIn("/show", str(result["rows"]))

    def test_matrix_aliases_initializers_and_read_only_results(self):
        self.check_script("""
        <p>Coordinates</p>
        <script>
        const read = DOMMatrixReadOnly.fromMatrix({e:8, m12:2, b:2});
        const data = read.toFloat32Array();
        const copy = DOMMatrix.fromFloat32Array(data);
        data[12] = 900;
        copy.a = 0;
        copy.m42 = 4;
        const first = read.m41===8 && read.is2D && !read.isIdentity &&
            read.a===1 && read.b===2 && copy.f===4 && copy.m11===0 &&
            copy.e===8 && !copy.is2D && copy.toFloat64Array().length===16;
        copy.m13=1;
        copy.m13=0;
        let rejected=0;
        for(const bad of [()=>new DOMMatrix([1,2]),()=>DOMMatrix.fromMatrix({a:5,m11:6}),
            ()=>DOMMatrix.fromMatrix({is2D:true,m31:1}),()=>DOMMatrix.fromFloat64Array(data)]){
            try {bad()} catch(e){if(e instanceof TypeError)rejected++}
        }
        const json = read.toJSON();
        if(first && !copy.is2D && rejected===4 && json.e===json.m41 && json.is2D &&
            Object.prototype.toString.call(read)==='[object DOMMatrixReadOnly]' &&
            new DOMMatrix('none').isIdentity && new DOMMatrix('').is2D)
            document.title='Passed';
        </script>""")

    def test_matrix_composition_inverse_and_points(self):
        self.check_script("""
        <p>Coordinates</p>
        <script>
        const m = new DOMMatrixReadOnly([1,0,0,1,7,5]);
        const t = m.scale(2,3).rotate(90);
        const point = DOMPointReadOnly.fromPoint({x:4,y:3});
        const p = point.matrixTransform(t);
        const near=(a,b)=>Math.abs(a-b)<1e-8;
        const q=t.inverse().transformPoint(p);
        const r=new DOMMatrix().translateSelf(2,1).preMultiplySelf({a:3,d:4});
        const s=new DOMMatrix().scaleSelf(1,0).invertSelf();
        const z=new DOMMatrix().rotateAxisAngleSelf(0,1,0,90).transformPoint({x:5});
        if(m.a===1 && m.f===5 && t instanceof DOMMatrix &&
            p instanceof DOMPoint && near(p.x,1) && near(p.y,17) && near(q.x,4) && near(q.y,3) &&
            p.w===1 && p.z===0 && r.e===6 && r.f===4 && near(z.z,-5) &&
            !s.is2D && s.toFloat64Array().every(Number.isNaN)) document.title='Passed';
        </script>""")

    def test_transform_lists_resolve_absolute_lengths_and_reject_invalid_units(self):
        self.check_script("""
        <p>Coordinates</p>
        <script>
        const t = new DOMMatrix('translate(1in, 6pt) scale(2, 3)');
        const p = new DOMMatrix('rotate(.25turn) translateX(3px)').transformPoint();
        const rot = new DOMMatrix('rotateX(0deg)');
        let blocked=0;
        for(const input of ['matrix(1,2,3)','rotate(45)','translate(4rem)','translate(70%)',
            'none scale(2)','matrix(1,0,0,1,0,0)x','scale(0x10)','rotate(1turn)'.repeat(80)]){
            try {t.setMatrixValue(input)} catch(e){if(e.name==='SyntaxError')blocked++}
        }
        if(t.is2D && t.toString()==='matrix(2, 0, 0, 3, 96, 8)' && blocked===8 &&
           Math.abs(p.x)<1e-8 && Math.abs(p.y-3)<1e-8 &&
           !rot.is2D && rot.isIdentity && rot.toString().startsWith('matrix3d('))
            document.title='Passed';
        </script>""")

    def test_computed_transform_resolves_relative_offsets_and_unitless_scale(self):
        self.check_script("""
        <p>Coordinates</p>
        <div style="font-size:20px;transform:translateX(2em) scale(2)"></div>
        <script>
        const el=document.querySelector('div');
        const live=getComputedStyle(el);
        const text=live.getPropertyValue('transform');
        const t=new DOMMatrix(text);
        el.style.transform='matrix(1,0,0,1,9,3)';
        if(text.startsWith('matrix(') && t.a===2 && t.e===40 && t.f===0 &&
            new DOMMatrix(live.transform).e===9 && getComputedStyle(document.body).transform==='none')
            document.title='Passed';
        </script>""")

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

    def test_short_hydration_markers_have_a_separate_bounded_budget(self):
        body = """<title>Initial</title><main>{}</main><p id=output>Loaded</p>
        <script>
        const nodes = document.querySelector('main').childNodes;
        if (nodes.length === 6000 && nodes[5998].data === '[' && nodes[5999].data === ']')
            document.getElementById('output').textContent = 'Hydrated';
        </script>"""
        page = dict(mode="ACTIVE", mask=66, nonce="")
        compact, long, overflow = evaluate(
            [
                dict(page, html=body.format("<!--[--><!--]-->" * 3000)),
                dict(page, html=body.format("<!--longer than sixteen-->" * 6000)),
                dict(page, html=body.format("<!---->" * 12000)),
            ]
        )
        self.assertIn("Hydrated", compact["text"])
        for result in (long, overflow):
            self.assertNotIn("Loaded", result["text"])
            self.assertNotIn("Hydrated", result["text"])

    def test_tree_walker_skips_wrappers_and_prunes_rejected_subtrees(self):
        self.check_script("""
        <main><div><b>A</b><i>B</i></div><aside><b>Skip</b></aside><strong>C</strong><!></main>
        <script>
        const root=document.querySelector("main");
        const filter={acceptNode(n){
            if(n.localName==="aside")return NodeFilter.FILTER_REJECT;
            if(n.localName==="div")return NodeFilter.FILTER_SKIP;
            return NodeFilter.FILTER_ACCEPT;
        }};
        const tree=document.createTreeWalker(root,NodeFilter.SHOW_ELEMENT,filter);
        const forward=[tree.firstChild(),tree.nextSibling(),tree.nextNode()];
        const backward=[tree.previousNode(),tree.previousSibling(),tree.parentNode()];
        const comments=document.createTreeWalker(root,NodeFilter.SHOW_COMMENT);
        if (tree instanceof TreeWalker && tree.root===root && tree.filter===filter &&
            forward.map(n=>n.textContent).join("")==="ABC" &&
            backward[0]===forward[1] && backward[1]===forward[0] && backward[2]===root &&
            tree.previousNode()===null && tree.lastChild()===forward[2] &&
            comments.nextNode().data==="" && comments.nextNode()===null)
            document.title="Passed";
        </script>""")

    def test_node_iterator_tracks_removed_nodes_and_reentrant_filters(self):
        self.check_script("""
        <main><div>A</div><b>B</b><i>C</i></main>
        <script>
        const root=document.querySelector("main");
        const all=document.createNodeIterator(root,NodeFilter.SHOW_ALL,
            n=>n.nodeType===3?NodeFilter.FILTER_ACCEPT:NodeFilter.FILTER_REJECT);
        const a=all.nextNode();
        a.parentNode.remove();
        const b=all.nextNode();
        if(all.previousNode()!==b||!all.pointerBeforeReferenceNode)throw new Error();
        b.parentNode.remove();
        const c=all.nextNode();
        const tree=document.createTreeWalker(root,NodeFilter.SHOW_ELEMENT,n=>{
            try { tree.nextNode() } catch (e) {
                if(e.name==="InvalidStateError")return NodeFilter.FILTER_ACCEPT;
            }
            return NodeFilter.FILTER_REJECT;
        });
        const visible=tree.nextNode();
        root.replaceChildren(document.createTextNode("D"));
        if(all instanceof NodeIterator && a.data+b.data+c.data==="ABC" &&
            visible===c.parentNode && all.referenceNode===root && all.nextNode().data==="D")
            document.title="Passed";
        </script>""")

    def test_worker_permission_type_revocation_and_queue_limits(self):
        html = """<title>Missing script</title><p>Workers</p>
        <script nonce="allowed">
        const make = type => URL.createObjectURL(new Blob(['postMessage(1)'],{type}));
        const source = make('text/javascript;charset=utf-8');
        const rejected = make('text/plain');
        const revoked = make('application/javascript');
        URL.revokeObjectURL(revoked);
        let count = 0;
        function refuse(callback, name='SecurityError'){
            try{callback()}catch(e){if(e.name===name)count++}
        }
        for(const target of ['https://example.org/a.js','blob:https://example.org/1',
            'data:text/javascript,close()',rejected,revoked])refuse(()=>new Worker(target));
        if(count===5)document.title='Restricted';
        const first=new Worker(source);
        const second=new Worker(source);
        refuse(()=>new Worker(source),'QuotaExceededError');
        refuse(()=>new Worker(source,{type:'module'}),'NotSupportedError');
        refuse(()=>first.postMessage({a:new Blob(['test'])}),'DataCloneError');
        refuse(()=>first.postMessage(0,[new ArrayBuffer(8)]),'DataCloneError');
        refuse(()=>structuredClone(first),'DataCloneError');
        for(let i=0;i<8;i++)first.postMessage(i);
        refuse(()=>first.postMessage(8),'QuotaExceededError');
        first.terminate();
        first.terminate();
        second.terminate();
        if(count===11)document.title='Allowed';
        </script>"""
        case = dict(mode="ACTIVE", mask=2, nonce="allowed", html=html, timeout=16)
        locked, permitted, ordinary, disabled = evaluate(
            [
                case,
                dict(case, mask=2050),
                dict(case, unprotected=True),
                dict(case, mode="READ", mask=2050),
            ]
        )
        self.assertEqual(locked["title"], "Restricted", locked)
        for page in [permitted, ordinary]:
            self.assertEqual(page["title"], "Allowed", page)
        self.assertEqual(disabled["title"], "Missing script", disabled)
        for page in [locked, permitted, ordinary, disabled]:
            self.assertEqual(page["requests"], [])

    def test_ports_enable_delivery_in_order_and_copy_cyclic_values(self):
        html = """<title>Waiting</title><p>Ports</p><script>
        const {port1:a,port2:b}=new MessageChannel();
        const data={label:'first'};data.ref=data;
        let passed=0, failed=false;
        try{new MessagePort();failed=true}catch(e){if(!(e instanceof TypeError))failed=true}
        try{structuredClone(a);failed=true}catch(e){if(e.name!=='DataCloneError')failed=true}
        a.postMessage(data);
        data.label='second';
        a.postMessage(data);
        b.addEventListener('message',e=>{
            if(e.target!==b || e.source!==null || e.origin!=='' || e.data.ref!==e.data)failed=true;
            if(e.data.label!==['first','second'][passed])failed=true;
            if(++passed===2)b.postMessage('done');
        });
        a.onmessage=({data})=>{
            a.close();
            b.postMessage('late');
            b.close();
            if(data==='done'&&passed===2&&!failed)document.title='Passed';
            else document.title='Unexpected';
        };
        setTimeout(()=>{if(passed)failed=true;b.start();b.start()},5);
        </script>"""
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="", steps=[{"advance": 16}] * 6)
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["features"], ["ports"])

    def test_ports_ignore_empty_handlers_and_release_closed_channels(self):
        html = """<title>Start</title><p>Ports</p><script>
        for(let i=0;i<48;i++){
            const channel=new MessageChannel();
            channel.port1.close();
            channel.port2.close();
        }
        const {port1,port2}=new MessageChannel();
        const seen=[];
        port2.onmessage=null;
        port2.addEventListener('message',e=>seen.push(e.data));
        port1.postMessage(1);
        setTimeout(()=>{
            if(seen.length!==0)return;
            port2.start();
            setTimeout(()=>{
                port1.close();
                port1.postMessage(2);
                setTimeout(()=>{if(seen.join()==='1')document.title='Passed'},1);
            },4);
        },4);
        </script>"""
        case = dict(html=html, mode="ACTIVE", mask=66, nonce="", steps=[dict(advance=10)] * 5)
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertEqual(result["requests"], [])

    def test_ports_limit_pending_messages_and_reject_transfers(self):
        html = """<title>Start</title><p>Ports</p><script>
        let count=0;
        const {port1,port2}=new MessageChannel();
        try{port1.postMessage(1,{transfer:[port2]})}catch(e){if(e.name==='DataCloneError')count++}
        for(let i=0;i<16;i++)port1.postMessage(i);
        try{port1.postMessage(16)}catch(e){if(e.name==='QuotaExceededError')count++}
        port2.onmessage=({data})=>{if(data===0&&count===2)document.title='Passed'};
        </script>"""
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="", timeout=16)
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertEqual(result["requests"], [])

    def test_broadcasts_are_page_local_ordered_and_cloned_for_each_listener(self):
        html = """<title>Start</title><p>Channel</p><script>
        const writer=new BroadcastChannel("theme");
        const a=new BroadcastChannel("theme");
        const b=new BroadcastChannel("theme");
        const closed=new BroadcastChannel("theme");
        const unrelated=new BroadcastChannel("other");
        let failed=false,log=[];
        for(const target of [writer,closed,unrelated])target.onmessage=()=>failed=true;
        const original={theme:"light"};original.self=original;
        a.onmessage=({data})=>{log.push(data.theme);data.theme="changed"};
        b.addEventListener("message",e=>{
            if(e.origin!==location.origin||e.data.self!==e.data)failed=true;
            log.push(e.data.theme);
            if(log.join() === "light,light,dark,dark"&&!failed)document.title="Passed";
        });
        writer.postMessage(original);
        closed.close();
        closed.close();
        original.theme="dark";
        writer.postMessage(original);
        original.theme="again";
        writer.close();
        try {writer.postMessage(0);failed=true}catch(e){if(e.name!=="InvalidStateError")failed=true}
        try {structuredClone(document.body);failed=true}catch(e){if(e.name!=="DataCloneError")failed=true}
        if(log.length)failed=true;
        </script>"""
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="", timeout=32)
        listener = dict(
            page,
            html="""<title>Separate</title><p>Other</p><script>
            new BroadcastChannel("theme").onmessage=()=>document.title="Unexpected";
            </script>""",
        )
        first, second = evaluate([page, listener])
        self.assertEqual(first["title"], "Passed", first)
        self.assertEqual(second["title"], "Separate", second)
        self.assertEqual(first["requests"] + second["requests"], [])

    def test_idle_deadlines_are_bounded_and_cancelled_callbacks_do_not_run(self):
        html = """<title>Start</title><p>Idle</p><script>
        let count=0;
        const cancelled=requestIdleCallback(()=>count++);
        cancelIdleCallback(cancelled);
        requestIdleCallback(d=>{if(!d.didTimeout&&d.timeRemaining()<=16)count++});
        requestIdleCallback(d=>{if(d.didTimeout&&d.timeRemaining()===0&&count===1)
            document.title="Passed"}, {timeout:8});
        </script>"""
        page = dict(html=html, mode="ACTIVE", mask=66, nonce="", timeout=32)
        self.assertEqual(evaluate([page])[0]["title"], "Passed")

    def test_page_console_is_extensible_but_has_no_host_transport(self):
        self.check_script("""
        <p>Console</p><script>
        'use strict';
        const previous=console.error;
        let seen;
        console.error=x=>{seen=x;previous(x)};
        console.error("test");
        const link=document.createElementNS("http://www.w3.org/2000/svg","a");
        link.setAttribute("href","#fragment");
        if (seen==="test"&&link instanceof SVGAElement&&link.href.baseVal==="#fragment")
            document.title="Passed";
        </script>""")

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

    def test_reload_needs_real_input_and_cannot_repeat_an_approved_language_choice(self):
        html = """
        <button id=refresh>Reload</button><button id=locale>French</button>
        <script>
        const refresh=document.getElementById('refresh'), locale=document.getElementById('locale');
        let refused=0;
        function attempt(){
            try {location.reload()} catch(e){if(e.name==='SecurityError')refused++}
        }
        refresh.onclick=()=>{attempt();attempt()};
        locale.onclick=()=>{
            document.cookie='locale=fr; Path=/';
            setTimeout(()=>location.reload(),0);
            document.cookie='lang=de';
        };
        attempt();
        refresh.click();
        if(refused===3)document.title='Passed';
        </script>"""
        case = dict(
            mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=20)], approvals=True
        )
        idle, active, selected, local = evaluate(
            [
                case,
                dict(case, keys=[dict(click="Reload")]),
                dict(case, keys=[dict(click="French")]),
                dict(case, keys=[dict(click="Reload")], mode="LOCAL"),
            ]
        )
        self.assertEqual(idle["requests"], [])
        self.assertEqual(active["requests"], ["RELOAD"])
        self.assertEqual(selected["requests"], ["LANG locale fr"])
        self.assertEqual(local["requests"], [])
        for result in [idle, active, selected, local]:
            self.assertEqual(result["title"], "Passed", result)

    def test_language_requests_require_a_native_gesture_and_discard_other_fields(self):
        html = """
        <button id=choose>Apply</button>
        <script>
        const choice=document.getElementById('choose');
        document.cookie='locale=fr';
        choice.onclick=()=>{
            document.cookie='session=fr';
            document.cookie='locale=fr&device=123';
            document.cookie='lang=fr%0d%0aevil';
            document.cookie='lang=%zz';
            document.cookie='lang=fr; Path=/; Secure';
            Promise.resolve().then(()=>{document.cookie='lang=de'});
            setTimeout(()=>{document.cookie='lang=it'},1);
            if(!navigator.cookieEnabled&&document.cookie==='')document.title='Passed';
        };
        choice.click();
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=20)])
        clicked = dict(case, keys=[dict(click="Apply")])
        idle, active, local = evaluate([case, clicked, dict(clicked, mode="LOCAL")])
        self.assertEqual(idle["requests"], [])
        self.assertEqual(active["requests"], ["LANG lang fr"])
        self.assertEqual(active["title"], "Passed")
        self.assertEqual(local["requests"], [])

    def test_regional_cookie_cannot_supply_non_default_data_or_an_extra_identifier(self):
        html = """
        <button id=save>Save</button>
        <script>
        document.getElementById('save').onclick=()=>{
            const regional = {country:'US',language:'fr',currency:'USD'};
            for(const changes of [{device:'abc'},{currency:'EUR'},{country:'FR'},{language:'fr;id=x'},{}]){
                const encoded=encodeURIComponent(JSON.stringify({...regional,...changes}));
                document.cookie='g2g_regional='+encoded+'; Path=/; Secure';
            }
        };
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=[dict(click="Save")])
        ordinary, allowed, subdomain = evaluate(
            [
                case,
                dict(case, address="https://www.g2g.com/"),
                dict(case, address="https://cdn.g2g.com/"),
            ]
        )
        self.assertEqual(ordinary["requests"], [])
        self.assertEqual(allowed["requests"], ["LANG g2g_regional fr"])
        self.assertEqual(subdomain["requests"], [])

    def test_caption_metadata_and_disabled_cues_are_live_and_inert(self):
        html = """
        <p>Film</p><video><track id=fr src=/captions.vtt srclang=fr label=French kind=CAPTIONS></video>
        <script>
        const video=document.querySelector('video'), element=document.querySelector('track');
        const tracks=video.textTracks, track=element.track;
        const initial=tracks instanceof TextTrackList && tracks.length===1 && tracks[0]===track &&
            tracks.getTrackById('fr')===track && track===element.track &&
            element instanceof HTMLTrackElement && track instanceof TextTrack &&
            element.readyState===HTMLTrackElement.NONE && track.kind==='captions' &&
            track.label==='French' && track.language==='fr' && track.id==='fr' &&
            element.src==='https://example.org/captions.vtt' &&
            track.mode==='disabled' && track.cues===null && track.activeCues===null;
        element.remove();
        const removed=tracks.length===0 && tracks.getTrackById('fr')===null;
        video.append(element);
        element.label='Test';
        element.kind='unknown';
        element.default=true;
        const next=document.createElement('track');
        video.append(next);
        if(initial&&removed&&track.label==='Test'&&track.kind==='metadata'&&
           next.kind==='subtitles'&&next.track===tracks[1]&&element.hasAttribute('default')&&
           tracks.length===2&&tracks===video.textTracks&&Array.from(tracks)[0]===track)
            document.title='Passed';
        </script>"""
        result = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])[0]
        self.assertEqual(result["title"], "Passed")
        self.assertEqual(result["requests"], [])
        self.assertEqual(result["features"].count("tracks"), 1)

    def test_caption_changes_preserve_the_media_network_boundary(self):
        html = """
        <p>Film</p><video><track src=https://media.example.net/transcript.vtt></video>
        <script>
        const element=document.querySelector('track'), track=element.track;
        const tracks=document.querySelector('video').textTracks;
        let changes=0, failures=0;
        tracks.addEventListener('change',()=>changes++);
        element.addEventListener('error',()=>failures++);
        track.mode='hidden';
        const list=track.cues;
        track.mode='showing';
        track.mode='unknown';
        setTimeout(()=>{
            if(changes===1 && failures===1 && track.mode==='showing' && track.cues===list &&
                list instanceof TextTrackCueList && list.length===0 && list.getCueById('a')===null &&
                element.readyState===HTMLTrackElement.ERROR && track.activeCues.length===0)
                document.title='Passed';
        },5);
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=20)])
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Passed")
        self.assertEqual(result["requests"], [])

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

    def test_web_language_and_default_formatting_use_the_saved_preference(self):
        html = """
        <p>Language</p><script>
        document.title = [
            navigator.language, navigator.languages[1],
            new Intl.NumberFormat().format(1.5),
            new Intl.NumberFormat('en-US').format(1.5)
        ].join('|');
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        english, french = evaluate([case, dict(case, french=True)])
        self.assertEqual(english["title"], "en-US|en|1.5|1.5")
        self.assertEqual(french["title"], "fr-FR|fr|1,5|1.5")

    def test_animation_timing_updates_computed_values_and_preserves_inline_styles(self):
        html = """
        <p style="width: 20px; opacity: 1">Box</p>
        <script>
        const box = document.querySelector('p');
        const animation = box.animate(
            [{width:'10px', opacity:0}, {width:'30px', opacity:1}],
            {duration:100, fill:'forwards', id:'open'}
        );
        let valid = animation instanceof Animation && animation.effect instanceof KeyframeEffect &&
            animation.effect.target === box && animation.playState === 'running' &&
            box.getAnimations()[0] === animation && document.getAnimations()[0] === animation;
        const style = getComputedStyle(box);
        valid &&= style.width === '10px' && style.opacity === '0';
        setTimeout(() => {
            valid &&= style.opacity === '0.5' && style.width === '20px';
            valid &&= animation.effect.getComputedTiming().progress === 0.5;
        }, 50);
        animation.finished.then(a => { valid &&= a === animation; });
        animation.onfinish = () => {
            valid &&= animation.playState === 'finished' && style.width === '30px';
            valid &&= box.style.width === '20px' && animation.id === 'open';
            animation.commitStyles();
            animation.cancel();
            if (valid && !box.getAnimations().length && style.width === '30px')
                document.title = 'Passed';
        };
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=50)] * 2)
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Passed", result)

    def test_animation_cancellation_reverse_bounds_and_empty_transition(self):
        html = """
        <div>Sample</div><script>
        const el = document.querySelector('div');
        const a = el.animate({opacity:[0, 0.5, 1]}, {duration:100, fill:'both'});
        let valid = a.effect.getKeyframes().length === 3;
        a.pause();
        a.currentTime = 50;
        valid &&= a.playState === 'paused' && getComputedStyle(el).opacity === '0.5';
        a.reverse();
        a.finish();
        valid &&= getComputedStyle(el).opacity === '0' && a.playbackRate === -1;
        a.cancel();
        try { el.animate(new Array(257), 200); valid = false; }
        catch (error) { valid &&= error.name === 'QuotaExceededError'; }
        try { el.animate([{offset:0.8},{offset:0.3}], 200); valid = false; }
        catch (error) { valid &&= error instanceof TypeError; }
        const effect = a.effect;
        a.effect = null;
        const next = new Animation(effect);
        valid &&= a.effect === null && next.effect === effect;
        const b = el.animate([], 80);
        let canceled = false;
        b.finished.catch(e => { canceled = e.name === 'AbortError'; });
        b.cancel();
        const c = el.animate([], 0);
        c.onfinish = () => {
            if (valid && canceled && !el.getAnimations().length && c.currentTime === 0)
                document.title = 'Passed';
        };
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=10)])
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Passed", result)

    def test_scene_limits_count_utf8_bytes_and_keep_whole_code_points(self):
        samples = [("\u732b" * 14999, 44997), ("\u732b" * 14998 + "\u00e9", 45000)]
        for prefix, length in samples:
            html = "<p>" + prefix + "\U0001f600more</p>"
            case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
            result = evaluate([case])[0]
            self.assertTrue(result["partial"])
            self.assertEqual(len(result["text"].encode("utf-8")), length)
            self.assertNotIn("\ufffd", result["text"])

    def test_scene_replaces_unpaired_surrogates_without_changing_dom_text(self):
        html = r"""<p></p><input>
        <script>
        const label = '\ud800-\udc00\ud83d\ude00';
        document.querySelector('p').textContent = label;
        document.querySelector('input').value = label;
        if (document.querySelector('p').textContent === label)
            document.title = 't'.repeat(31) + '\ud83d\ude00';
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "t" * 31)
        self.assertEqual(result["fields"], ["\ufffd-\ufffd\U0001f600"])
        self.assertIn("\ufffd-\ufffd\U0001f600", result["rows"][0][1])

    def test_late_dialogs_keep_their_controls_when_the_page_is_truncated(self):
        modal = """
        <section><div style="position:fixed;inset:0">
        <div role=dialog aria-modal=true><input placeholder=Search></div></div></section>
        <script>document.querySelector('input').focus()</script>"""
        dialog = """
        <dialog><input placeholder=Search></dialog>
        <script>document.querySelector('dialog').showModal()</script>"""
        pages = [
            dict(mode="ACTIVE", mask=66, nonce="", html=body + overlay)
            for body in ("<p>row</p>" * 1000, ("<p>" + "x" * 2000 + "</p>") * 25)
            for overlay in (modal, dialog)
        ]
        for result in evaluate(pages):
            self.assertEqual(result["fields"], ["Search"])
            self.assertLessEqual(result["nodes"], 960)
            self.assertTrue(result["partial"])

    def test_fixed_menu_owned_by_a_dialog_can_accept_input_after_truncation(self):
        modal = """
        <div role=dialog aria-modal=true style="position:fixed;inset:0">
        <button role=combobox aria-expanded=true aria-controls=list>Choose</button></div>
        <div style="position:fixed;top:80px">
          <div id=list><input placeholder=Filter><button>Apply</button></div>
          <a href="/elsewhere">Unrelated</a>
        </div>
        <script>
        document.querySelector('button').focus();
        document.querySelector('#list button').onclick=()=>{
            document.title = document.querySelector('input').value;
        };
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html="<p>row</p>" * 1000 + modal)
        visible, closed = evaluate(
            [
                dict(case, keys=["Tab", "a", "b", dict(click="Apply")]),
                dict(case, html=case["html"].replace("aria-expanded=true", "aria-expanded=false")),
            ]
        )
        self.assertIn("Unrelated", visible["text"])
        self.assertNotIn("/elsewhere", str(visible["rows"]))
        self.assertEqual(visible["title"], "ab")
        self.assertTrue(visible["partial"])
        self.assertLessEqual(visible["nodes"], 960)
        self.assertEqual(closed["fields"], [])

    def test_delegated_choices_and_strictly_contained_lists(self):
        html = """
        <style>.list {contain:strict;width:224px;height:176px}</style>
        <div class=list role=listbox>
          <div role=option>First</div><div role=option>Second</div>
        </div>
        <div style="width:201px;contain:layout size"></div>
        <div style="width:202px;contain:inline-size"></div>
        <script>
        document.addEventListener('click', event => {
            if (event.target.matches('[role=option]')) document.title = event.target.textContent;
        });
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=[dict(click="Second")])
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Second", result)
        self.assertEqual(result["containment"], [[224, 176], [201, None]])

    def test_hover_crossings_dispatch_only_for_entered_and_exited_controls(self):
        html = """
        <section><button id=a>One</button><button id=b>Two</button></section>
        <p id=output></p><script>
        const log = [];
        const group = document.querySelector('section');
        const a = document.getElementById('a');
        const b = document.getElementById('b');
        group.onpointerenter = e => log.push('group');
        group.onpointerleave = e => log.push('unexpected');
        a.onpointerout = e => {
            if (e.relatedTarget === b && e.clientX === 72 && e.clientY === 34 &&
                e.button === -1 && e.bubbles && e.composed) log.push('out');
        };
        a.onpointerleave = e => {
            if (!e.bubbles && !e.cancelable && !e.composed) log.push('leave');
        };
        b.onpointerover = e => { if (e.relatedTarget === a) log.push('over'); };
        b.onpointerenter = e => log.push('enter');
        b.onmouseover = e => { if (e instanceof MouseEvent && e.button === 0) log.push('compat'); };
        document.addEventListener('mouseenter', e => {
            if (e.target === b) log.push('capture');
        }, true);
        b.onpointermove = e => {
            if (e.detail === 0 && e.isPrimary && !e.buttons && !e.relatedTarget) log.push('move');
        };
        b.onmousemove = () => {
            log.push('end');
            document.getElementById('output').textContent = log.join(' ');
        };
        </script>"""
        keys = [dict(hover="One"), dict(hover="Two", point=[72, 34]), dict(hover="Two")]
        result = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=keys)])[0]
        self.assertIn("group out leave over enter compat capture move end", result["text"])
        self.assertNotIn("unexpected", result["text"])
        self.assertEqual(result["text"].count("move"), 1)

    def test_hover_keeps_a_closed_shadow_transition_private(self):
        html = """
        <div id=host></div><button id=outside>Outside</button><p id=out></p>
        <script>
        const host = document.getElementById('host');
        const root = host.attachShadow({mode:'closed'});
        root.innerHTML = '<button>One</button><button>Two</button>';
        const log = [];
        document.onpointerover = e => log.push(
            e.target === host ? 'in' : e.relatedTarget === host ? 'outside' : 'leaked'
        );
        document.onpointerout = e => log.push(e.target === host ? 'out' : 'leaked');
        document.getElementById('outside').onmousemove = () => {
            document.getElementById('out').textContent = log.join(' ');
        };
        </script>"""
        keys = [dict(hover=name) for name in ("One", "Two", "Outside")]
        result = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html, keys=keys)])[0]
        self.assertIn("in out outside", result["text"])
        self.assertNotIn("leaked", result["text"])

    def test_hover_reuses_an_unchanged_frame_and_updates_a_descendant(self):
        markup = """
        <style>.hot:hover span {color:#116abc} .cold:hover {cursor:pointer}</style>
        <button class=cold>Static</button><button class=hot><span>Changes</span></button>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=markup)
        moves = [dict(hover="Static"), dict(hover="Changes"), dict(hover="Static")]
        quiet, active, reset = evaluate([dict(case, keys=moves[:n]) for n in (1, 2, 3)])
        self.assertEqual(quiet["draws"], 1)
        self.assertEqual(active["draws"], 2)
        self.assertEqual(reset["draws"], 3)
        self.assertIn(0xFF116ABC, [color for color, _ in active["paints"]])
        self.assertEqual(reset["paints"], quiet["paints"])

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

    def test_equal_component_styles_follow_each_host_and_refresh_independently(self):
        html = r"""
        <title>Waiting</title>
        <x-card class=on><b>First</b></x-card><x-card><b>Second</b></x-card>
        <script>
        const cards = Array.from(document.querySelectorAll('x-card'));
        const shared = new CSSStyleSheet();
        shared.replaceSync('::slotted(b){height:39px}:host(.on) > p{width:125px}');
        for(const card of cards){
            const root = card.attachShadow({mode:'open'});
            root.innerHTML = '<style>p{width:77px}:host(.on) section p{width:135px}</style>' +
                '<p>A</p><section><p>B</p></section><slot></slot>';
            root.adoptedStyleSheets = [shared];
        }
        const widths = () => cards.map(c=>Array.from(c.shadowRoot.querySelectorAll('p'),
            p=>getComputedStyle(p).width).join(' ')).join('/');
        const initial = widths();
        cards[0].className = '';
        cards[1].className = 'on';
        const moved = widths();
        cards[0].shadowRoot.querySelector('style').textContent = 'p{width:55px}';
        const changed = widths();
        shared.replaceSync('::slotted(b){height:47px}:host(.on) > p{width:173px}');
        if(initial==='125px 135px/77px 77px'&&moved==='77px 77px/125px 135px'&&
           changed==='55px 55px/125px 135px'&&widths()==='55px 55px/173px 135px')
            document.title='Passed';
        </script>"""
        case = dict(mode="ACTIVE", mask=67, nonce="", serve={}, html=html)
        result = evaluate([case])[0]
        self.assertEqual(result["title"], "Passed", result)
        self.assertEqual(result["boxes"].count([None, 47]), 2)
        self.assertNotIn([None, 39], result["boxes"])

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

    def test_dom_interface_tags_survive_component_option_merging(self):
        self.check_script("""
        <section><div class=rail><span>First</span></div></section>
        <script>
        const tag = value => Object.prototype.toString.call(value).slice(8,-1);
        function merge(value) {
            if (tag(value)!=="Object") return value;
            const result = {};
            for (const key of Object.keys(value)) result[key]=merge(value[key]);
            return result;
        }
        const rail=document.querySelector(".rail");
        const copy=merge({element:rail});
        const shadow=document.querySelector("section").attachShadow({mode:"open"});
        shadow.innerHTML="<slot></slot>";
        const vector=document.createElementNS("http://www.w3.org/2000/svg","svg");
        const desc=Object.getOwnPropertyDescriptor(HTMLDivElement.prototype,Symbol.toStringTag);
        if (copy.element===rail && [...copy.element.children][0].textContent==="First" &&
            desc.value==="HTMLDivElement" && !desc.enumerable && !desc.writable && desc.configurable &&
            tag(document)==="HTMLDocument" && tag(rail.firstChild)==="HTMLSpanElement" &&
            tag(document.createTextNode(""))==="Text" && tag(shadow)==="ShadowRoot" &&
            tag(shadow.firstChild)==="HTMLSlotElement" && tag(document.querySelectorAll("span"))==="NodeList" &&
            vector instanceof Element && !(vector instanceof HTMLElement) &&
            document.body instanceof HTMLElement && HTMLElement!==Element)
            document.title="Passed";
        </script>""")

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

    def test_selector_chains_backtrack_and_resolve_scope_for_queries(self):
        html = """
        <main><div class="nest"><span><div class="nest"><i>one</i></div></span></div></main>
        <section><i id="start"></i><b></b><small></small><b></b><em>two</em></section>
        <style>
        main > .nest i {color:green}
        #start + b ~ em {color:blue}
        </style>
        <script>
        const outer=document.querySelector('main');
        const last=document.querySelector('em');
        if(outer.querySelectorAll(':scope > .nest').length===1 &&
           outer.querySelector('main > .nest i')?.textContent==='one' &&
           last.matches(':scope:is(:not(b), :where(i))') &&
           last.matches('#start + b ~ em') &&
           document.querySelector(':scope > body')===document.body &&
           !CSS.supports('selector(p >)') && !CSS.supports('selector(> p)'))
            document.title='Backtracked';
        </script>"""
        page = evaluate([dict(mode="ACTIVE", mask=255, nonce="", html=html)])[0]
        self.assertEqual(page["title"], "Backtracked")
        self.assertEqual([ink for ink, _ in page["paints"]], [0xFF008000, 0xFF0000FF])

    def test_relational_and_positional_selectors_use_the_live_tree(self):
        html = """
        <section><span class="item">1</span><!--gap--><b></b>
        <span class="item">2</span><span class="item">3</span><span>4</span></section>
        <aside><div><i data-x=")">5</i></div></aside>
        <style>
        section span{display:block}
        section:has(> b + .item) > span:nth-child(-n + 2 of .item){color:purple}
        section:has(+ aside i) > span:nth-last-of-type(2){color:blue}
        aside:has(:is(div > [data-x=")"])) i{color:green}
        </style>
        <script>
        const s=document.querySelector('section');
        const b=s.querySelector('b');
        const items=s.querySelectorAll('span');
        const saved=items[0].classList;
        const valid=items[0].matches(':first-of-type:has(~ span)') &&
          b.matches(':only-of-type') && !s.matches(':has(> i)') &&
          items[3].matches(':last-of-type:nth-of-type(2n+2)') &&
          items[1].matches(':nth-last-child(3)') && !CSS.supports('selector(:has(:has(i)))') &&
          !CSS.supports('selector(:nth-child(foo))') && s.matches(':has(.item)');
        items[0].removeAttribute('class');
        if(valid && !saved.length && items[1].classList.contains('item')) document.title='Live';
        items[0].className='item';
        </script>"""
        page = evaluate([dict(mode="ACTIVE", mask=255, nonce="", html=html)])[0]
        self.assertEqual(page["title"], "Live")
        self.assertEqual(
            [ink for ink, _ in page["paints"]],
            [0xFF800080, 0xFF800080, 0xFF0000FF, 0xFF20242A, 0xFF008000],
        )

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

    def test_a_full_stream_keeps_the_first_frame_interactive_and_recovers_on_a_smaller_update(self):
        html = (
            """
        <button>First</button><main>"""
            + "<p>Body</p>" * 128
            + """<p>Last</p></main>
        <script>
        document.querySelector("button").onclick = () => {
            document.querySelector("main").textContent = "Recovered";
            document.title = "Reached";
        };
        </script>"""
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, batchCap=64)
        first, next_frame = evaluate([case, dict(case, keys=[dict(click="First")])])
        self.assertEqual(first["nodes"], 64)
        self.assertIn("First", first["text"])
        self.assertNotIn("Last", first["text"])
        self.assertTrue(first["partial"])
        self.assertEqual(next_frame["title"], "Reached")
        self.assertIn("Recovered", next_frame["text"])
        self.assertFalse(next_frame["partial"])

    def test_compact_scripted_layouts_reach_late_controls_and_still_stop_at_the_limit(self):
        rows = "<div><div><div>Row</div></div></div>" * 410
        footer = """<button>Last</button>
        <script>document.querySelector("button").onclick=()=>document.title="Reached"</script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=rows + footer)
        short, long = evaluate(
            [dict(case, keys=[dict(click="Last")]), dict(case, html=rows * 2 + footer)]
        )
        self.assertEqual(short["title"], "Reached")
        self.assertFalse(short["partial"])
        self.assertTrue(long["partial"])
        self.assertEqual(long["nodes"], 1280)
        self.assertNotIn("Last", long["text"])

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

    def test_selected_options_tracks_selection_as_well_as_added_children(self):
        self.check_script("""
        <select><option id=first>A</option><option id=second>B</option></select>
        <script>
        const s=document.querySelector('select');
        const list=s.selectedOptions;
        const initial=list.length===1 && list.first===s.options[0];
        s.selectedIndex=1;
        const changed=list.second===s.options[1] && list.item(0)===list.second && !('first' in list);
        s.selectedIndex=-1;
        const empty=list.length===0 && !(0 in list);
        s.add(new Option('C','c'));
        s.value='c';
        if(initial&&changed&&empty&&s.selectedOptions===list&&list[0]===s.options[2])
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

    def test_inline_important_priorities_survive_a_modal_style_restore(self):
        self.check_script("""
        <body style="color:red ! important"><main>Text</main><script>
        const s=document.body.style;
        const before=[s.getPropertyValue("color"),s.getPropertyPriority("color")];
        s.setProperty("color","blue","IMPORTANT");
        s.setProperty("color","yellow","invalid");
        const changed=s.color==="blue" && s.getPropertyPriority("color")==="important";
        const removed=s.removeProperty("color");
        s.setProperty("color",...before);
        s.setProperty("overflow","hidden");
        s.setProperty("overflow","");
        if(changed && removed==="blue" && !s.overflow && s.color==="red" &&
            s.getPropertyPriority("color")==="important" &&
            getComputedStyle(document.body).getPropertyPriority("color")==="")
            document.title="Passed";
        </script>""")

    def test_inline_styles_are_live_and_keep_one_declaration_across_attribute_changes(self):
        self.check_script("""
        <p>Inline</p><script>
        const p=document.querySelector("p"), s=p.style;
        if(!p.hasAttribute("style") && s instanceof CSSStyleDeclaration) {
            p.setAttribute("style", "color: red !important; color: black; padding-left: 4px");
            const exact=s[0]==="color" && s.length===2 && s.color==="red" &&
                s.getPropertyValue("COLOR")==="red" && s.item(1)==="padding-left";
            p.removeAttribute("style");
            const reset=s.length===0 && p.style===s;
            s.backgroundColor="blue";
            if(exact && reset && p.getAttribute("style")==="background-color: blue;" &&
                [...s].join()==="background-color")document.title="Passed";
        }
        </script>""")

    def test_dataset_reuses_the_interface_without_sharing_values(self):
        self.check_script("""
        <p data-active-item=one>One</p><p data-active-item=two>Two</p><script>
        const [p,q]=document.querySelectorAll("p");
        const a=p.dataset,b=q.dataset;
        a.activeItem="first";
        delete b.activeItem;
        b.nextItem=7;
        if(a===p.dataset && p.getAttribute('data-active-item')==="first" &&
            Object.keys(a).join()==="activeItem" && !("activeItem" in b) &&
            b.nextItem==="7" && !("nextItem" in a))document.title="Passed";
        </script>""")

    def test_new_and_parsed_elements_keep_independent_attribute_sets(self):
        self.check_script("""
        <p>Checks</p><div></div><div></div><script>
        const [a,b]=document.querySelectorAll("div");
        const c=document.createElement("DiV");
        const vector=document.createElementNS("http://www.w3.org/2000/svg","linearGradient");
        b.setAttribute("hidden","");
        c.setAttribute("data-flag","set");
        const d=c.cloneNode();
        c.removeAttribute("data-flag");
        if(!a.hidden && b.hidden && a.tagName===c.nodeName && c.tagName==="DIV" &&
            c.nodeType===1 && c.localName==="div" && vector.tagName==="linearGradient" &&
            !c.hasAttribute("data-flag") && d.getAttribute("data-flag")==="set" &&
            !a.hasAttribute("data-flag"))document.title="Passed";
        </script>""")

    def test_box_shadows_preserve_order_color_and_negative_spread(self):
        html = """<style>
        header{color:#f00;--cast:rgb(0 0 0 / 25%);box-shadow:0 2px 6px -1px var(--cast),currentColor -1px 0}
        button{box-shadow:0 0 #0000,inset 0 2px blue,0 1px 2px rgba(0,0,0,.2)}
        footer{box-shadow:0 2px -2px red}
        </style><header>Top</header><button>Search</button><footer>End</footer>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        result = evaluate([case])[0]
        self.assertEqual(
            result["shadows"],
            [
                [
                    {"color": 0x40000000, "offset": [0, 2], "blur": 6, "spread": -1},
                    {"color": 0xFFFF0000, "offset": [-1, 0], "blur": 0, "spread": 0},
                ],
                [{"color": 0x33000000, "offset": [0, 1], "blur": 2, "spread": 0}],
            ],
        )

    def test_empty_app_shells_show_metadata_until_javascript_paints_content(self):
        html = """<title>Catalog</title><meta name=description content="Available products">
        <style>body,main{background:#0b1528}main{height:100vh}</style>
        <main><div style="opacity:0">Hidden</div></main>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        script = """<script>setTimeout(() => {
            document.querySelector("main").textContent="Product list";
        }, 2800)</script>"""
        first, ready = evaluate(
            [
                case,
                dict(
                    case,
                    html=html + script,
                    steps=[
                        dict(advance=2100),
                        dict(advance=1000),
                    ],
                ),
            ]
        )
        self.assertEqual(first["title"], "Page summary")
        self.assertIn("Available products", first["text"])
        self.assertNotIn("Hidden", first["text"])
        self.assertEqual(ready["title"], "Catalog")
        self.assertEqual(ready["text"], "Product list")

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

    def test_large_active_page_reuses_styles_without_stale_inline_ancestor_or_viewport_values(self):
        html = (
            """
        <style>
        html{font-size:15px}html.large{font-size:20px}
        article{--size:7px}article.large{--size:13px}
        section{width:3rem;height:var(--size)}
        main{width:10vw;height:18px}
        </style>
        <article><section>Test</section><main>View</main>
        <div style="width: 20px; height: 8px">A</div>
        <div style="width: 20px; height: 8px">B</div></article>
        <button id=change>Change</button>
        <script>
        document.querySelector('#change').onclick=()=>{
            document.documentElement.className='large';
            document.querySelector('article').className='large';
            document.querySelector('div').style.width='37px';
        }
        </script>
        """
            + "<aside hidden>"
            + "<i>Other</i>" * 265
            + "</aside>"
        )
        case = dict(mode="ACTIVE", mask=67, nonce="", html=html)
        before, changed, resized = evaluate(
            [
                case,
                dict(case, keys=[dict(click="Change")]),
                dict(case, keys=[dict(click="Change")], steps=[{"event": "RESIZE\t640\t413\t0"}]),
            ]
        )
        self.assertIn([45, 7], before["boxes"])
        self.assertIn([80, 18], before["boxes"])
        self.assertIn([60, 13], changed["boxes"])
        self.assertIn([20, 8], changed["boxes"])
        self.assertIn([37, 8], changed["boxes"])
        self.assertIn([64, 18], resized["boxes"])
        self.assertNotIn([80, 18], resized["boxes"])

    def test_computed_font_reads_do_not_compound_root_units_across_mutations(self):
        bulk = "<div hidden>" + "<i>Other</i>" * 265 + "</div>"
        html = """<style>
        html {font-size:1.25rem}
        html.large {font-size:1.5rem}
        p {font-size:2rem}
        </style>
        <p>Text</p><script>
        const line = document.querySelector("p");
        const style = getComputedStyle(line);
        const sizes = [style.fontSize];
        for (const kind of ["plain", "other", "large", "plain"]) {
            document.documentElement.className = kind;
            sizes.push(style.fontSize);
        }
        document.title = sizes.join(" ");
        </script>"""
        for extra in ["", bulk]:
            (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=extra + html)])
            self.assertEqual(result["title"], "40px 40px 40px 48px 40px")

    def test_read_cache_observes_inline_and_inherited_cascade_changes_in_one_turn(self):
        bulk = "<div hidden>" + "<i>Other</i>" * 265 + "</div>"
        self.check_script(
            bulk
            + """
            <style>div{--ink:blue}div.accent{--ink:green}p{color:var(--ink)}</style>
            <div><p>Text</p></div><script>
            const line = document.querySelector("p");
            const box = line.parentNode;
            const style = getComputedStyle(line);
            const colors = [style.color];
            box.className = "accent";
            colors.push(style.color);
            line.style.color = "orange";
            colors.push(style.color);
            line.style.removeProperty("color");
            colors.push(style.color);
            box.className = "";
            colors.push(style.color);
            document.querySelector("style").textContent = "p{color:purple}";
            colors.push(style.color);
            if (colors.join(" ") === "blue green orange green blue purple")
                document.title = "Passed";
            </script>"""
        )

    def test_sheet_reuse_keeps_specificity_order_and_registered_property_changes(self):
        html = (
            """
        <style>
        @property --size{syntax:'*';inherits:false;initial-value:11px}
        #test{width:187px}.card{width:139px}section{height:var(--size)}
        </style>
        <section id=test class=card>Card</section>
        <script>
        const sheet=document.querySelector('style');
        const dimensions='section{height:var(--size)}';
        const defaults=size=>"@property --size{syntax:'*';inherits:false;initial-value:"+size+"px}";
        setTimeout(() => sheet.textContent=defaults(11)+
            'section{width:187px}.card{width:139px}'+dimensions, 10);
        setTimeout(() => sheet.textContent=defaults(19)+
            'section{width:187px}.card{width:139px}'+dimensions, 20);
        setTimeout(() => sheet.textContent=defaults(19)+
            '.card{width:139px}.card{width:187px}'+dimensions, 30);
        </script>"""
            + "<aside hidden>"
            + "<i>Other</i>" * 265
            + "</aside>"
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        pages = evaluate([dict(case, steps=[dict(advance=10)] * i) for i in range(4)])
        for page, size in zip(pages, [[187, 11], [139, 11], [139, 19], [187, 19]]):
            self.assertIn(size, page["boxes"])

    def test_repeated_component_styles_respect_media_dimensions_and_scopes(self):
        html = (
            """
        <style>p{width:12vw;height:20px}</style>
        <div></div><p>Outside</p>
        <script>
        const root = document.querySelector("div").attachShadow({mode:"open"});
        root.innerHTML="<style>p{width:12vw;height:20px}</style><p>Inside</p>";
        setTimeout(() => {
            root.querySelector("style").textContent += "p{height:26px}";
        },10);
        </script>"""
            + "<aside hidden>"
            + "<i>Other</i>" * 265
            + "</aside>"
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        changed = dict(advance=10)
        before, after, resized = evaluate(
            [
                case,
                dict(case, steps=[changed]),
                dict(case, steps=[changed, dict(event="RESIZE\t500\t415\t0")]),
            ]
        )
        self.assertEqual(before["boxes"].count([96, 20]), 2)
        self.assertIn([96, 26], after["boxes"])
        self.assertIn([96, 20], after["boxes"])
        self.assertIn([60, 26], resized["boxes"])
        self.assertIn([60, 20], resized["boxes"])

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

    def test_repeated_vector_paths_and_failed_data_images_decode_once(self):
        path = "M0 0 " + "L15 16 L0 0 " * 205
        logo = f'<svg width="16" height="16"><path d="{path}"/></svg>'
        invalid = '<img src="data:image/gif;base64,QQ==" alt="x">'
        cases = [
            dict(mode="READ", mask=18, nonce="", html="<p>Images</p>" + logo * 5, image=True),
            dict(
                mode="READ", mask=18, nonce="", html="<p>Images</p>" + invalid * 7, traceImages=True
            ),
        ]
        repeated, rejected = evaluate(cases)
        self.assertEqual(len(repeated["vectors"]), 1)
        self.assertEqual(rejected["vectors"], ["QQ=="])

    def test_single_color_vectors_share_geometry_without_sharing_color(self):
        image = '<svg fill="currentColor" style="vertical-align:middle" width="12" height="12"><path d="M0 0 L10 0 L10 10 Z"/></svg>'
        two = image.replace("/>", ' stroke="#004400"/>')
        html = f'<p>Icons</p><div style="color:#aabbcc">{image}</div><div style="color:#332211">{image}</div><div>{two}</div>'
        page = evaluate([dict(mode="READ", mask=18, nonce="", html=html, image=True)])[0]
        self.assertEqual(len(page["vectors"]), 2)
        self.assertEqual(page["tints"], [0xFFAABBCC, 0xFF332211, None])
        self.assertIn('stroke="#004400"', page["vectors"][1])

    def test_inline_svg_nodes_preserve_hydration_positions_without_running_embedded_scripts(self):
        html = """<title>Start</title><p>Icons</p>
        <svg viewBox="0 0 16 16"><!--[--><path d="M1 1L14 12"/><!--]--></svg>
        <svg><script>window.unexpected=true</script><image href="/never.png"/></svg>
        <script>
        const svg=document.querySelector('svg');
        const path=svg.firstChild.nextSibling;
        if(!window.unexpected && path instanceof SVGElement &&
            svg.firstChild.data==="[" && path.nextSibling.data==="]" &&
            path.ownerSVGElement===svg && svg.querySelector('path')===path){
            path.setAttribute('d','M2 3L12 10');
            document.title="Ready";
        }
        </script>"""
        page = dict(mode="ACTIVE", mask=74, nonce="", html=html, image=True)
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Ready", result)
        self.assertEqual(result["requests"], [])
        self.assertTrue(any("M2 3L12 10" in markup for markup in result["vectors"]))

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

    def test_canvas_2d_composites_clips_and_exposes_only_its_pixels(self):
        html = """
        <canvas height="1" width="3">Fallback</canvas>
        <script>
        const c = document.querySelector('canvas'), ctx = c.getContext('2d');
        if (ctx.canvas !== c || c.getContext('2d') !== ctx || c.getContext('webgl') !== null)
            throw new Error('Bad context');
        ctx.fillStyle = '#ff0000';
        ctx.fillRect(-2, 0, 5, 1);
        ctx.save();
        ctx.globalAlpha = 0.5;
        ctx.fillStyle = 'blue';
        ctx.fillRect(2, 1, -1, -1);
        ctx.restore();
        ctx.clearRect(2, 0, 1, 200);
        const photo = ctx.getImageData(-1, 0, 4, 1);
        if (photo.data[3] || photo.data[7] !== 255 || photo.data[15]) throw Error('Clipping');
        photo.data[4] = 9;
        if (ctx.getImageData(0,0,1,1).data[0] !== 255) throw Error('Aliased result');
        if (ctx.fillStyle === '#ff0000' && ctx.globalAlpha === 1) document.title = 'Painted';
        </script>"""
        page = evaluate([dict(mode="ACTIVE", mask=255, nonce="", html=html)])[0]
        self.assertEqual(page["title"], "Painted")
        self.assertNotIn("Fallback", page["text"])
        self.assertEqual(
            page["canvases"], [[1, 3, 1, [255, 0, 0, 255, 127, 0, 128, 255, 0, 0, 0, 0]]]
        )
        self.assertEqual(page["requests"], [])

    def test_canvas_resize_resets_state_and_limits_are_page_local(self):
        html = """
        <canvas></canvas><script>
        const c = document.querySelector('canvas');
        const ctx = c.getContext('2d',{alpha:false});
        if(c.width !== 300 || c.height !== 150) throw Error('Dimensions');
        ctx.fillStyle = 'red';
        ctx.fillRect(0,0,1,1);
        c.width = c.width;
        if (ctx.getImageData(0,0,1,1).data[0] || ctx.fillStyle !== '#000000') throw Error('Reset');
        c.width = 2;
        c.height = 1;
        const image = new ImageData(new Uint8ClampedArray([1,2,3,111,12,23,34,123]), 2);
        ctx.putImageData(image, -1, 0);
        const spare = ctx.createImageData(image);
        if (spare.width !== 2 || spare.height !== 1 || spare.data.some(Boolean)) throw Error('Blank');
        const offscreen = document.createElement('canvas');
        offscreen.width = offscreen.height = 9000;
        offscreen.getContext('2d').fillRect(0,0,9000,9000);
        try { ctx.getImageData(0,0,9000,9000); }
        catch(e) { if(e.name === 'IndexSizeError') document.title = 'Limited'; }
        </script>"""
        page = dict(mode="ACTIVE", mask=255, nonce="", html=html)
        for result in evaluate([page, page]):
            self.assertEqual(result["title"], "Limited")
            self.assertEqual(result["canvases"], [[1, 2, 1, [12, 23, 34, 255, 0, 0, 0, 255]]])

    def test_lab_and_oklab_feature_queries_keep_interactive_overlays_translucent(self):
        html = """
        <style>
        body{color:#232629}
        .overlay{background-color:currentColor}
        @supports (color: color-mix(in lab, red, red)) {
            .overlay{background-color:color-mix(in oklab,currentColor 15%,transparent)}
        }
        </style>
        <div class="overlay">label</div>
        <div style="background:color-mix(in oklab,red,blue)">mix</div>
        <div style="color:lab(100% 0 0);background:lch(0% 0 30deg)">a</div>
        <div style="color:color-mix(in lab,black,white);background:lab(50 0 0)">b</div>
        <div style="color:color-mix(in srgb-linear,black,white);background:color-mix(in bad,red,blue)">c</div>
        <div style="color:lab(0 0 0 / 40%);background:color-mix(in lab,red 10%,blue 10%)">d</div>
        """
        page = evaluate([dict(mode="READ", mask=3, nonce="", html=html)])[0]
        self.assertEqual(
            page["paints"],
            [
                [0xFF232629, 0x26232629],
                [0xFF232629, 0xFF8C53A2],
                [0xFFFFFFFF, 0xFF000000],
                [0xFF777777, 0xFF777777],
                [0xFFBCBCBC, 0],
                [0x66000000, 0x33C10088],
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

    def test_registered_custom_properties_supply_defaults_and_respect_inheritance(self):
        html = """
        <style>
        @property --base {syntax:'*';inherits:false;initial-value:navy}
        @property --cast {syntax:"*";inherits:false;initial-value:0 0 #0000}
        @property --tone {syntax:'*';inherits:true;initial-value:#eee}
        @property --bad {syntax:'*';initial-value:0}
        main{--base:orange;--tone:teal;--cast:0 2px 6px black}
        p{color:var(--base);background-color:var(--tone)}
        .inherit{--base:inherit}
        .unset{--base:unset}
        .reset{--tone:initial}
        .local{--base:purple;box-shadow:var(--cast),0 3px 4px var(--bad,red)}
        </style>
        <main><p>one</p><p class=inherit>two</p><p class=unset>three</p>
        <p class=reset>four</p><p class=local>five</p></main>
        """
        for mode in ("READ", "ACTIVE"):
            result = evaluate([dict(mode=mode, mask=3, nonce="", html=html)])[0]
            self.assertEqual(
                result["paints"],
                [
                    [0xFF000080, 0xFF008080],
                    [0xFFFFA500, 0xFF008080],
                    [0xFF000080, 0xFF008080],
                    [0xFF000080, 0xFFEEEEEE],
                    [0xFF800080, 0xFF008080],
                ],
            )
            self.assertEqual(
                result["shadows"],
                [
                    [
                        {"color": 0xFFFF0000, "offset": [0, 3], "blur": 4, "spread": 0},
                    ]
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

    def test_inherited_references_are_resolved_where_they_are_declared(self):
        html = """
        <style>
        main{--tone:teal;--size:41px;--ink:var(--tone);--chosen:var(--size)}
        section{--tone:navy;--size:var(--chosen);color:var(--ink);width:var(--size)}
        aside{--tone:blue;--ink:var(--tone);color:var(--ink)}
        </style>
        <main><section>first</section><aside>second</aside></main>
        <script>
        const view=getComputedStyle(document.querySelector("section"));
        const inline=document.querySelector("main").style;
        const first=view.getPropertyValue("--ink");
        inline.setProperty("--tone","orange");
        const second=view.getPropertyValue("--ink");
        inline.removeProperty("--tone");
        document.title=[first,second,view.getPropertyValue("--ink")].join(" ");
        </script>"""
        for mode in ("READ", "ACTIVE"):
            result = evaluate([dict(mode=mode, mask=66, nonce="", html=html)])[0]
            self.assertIn([41, None], result["boxes"])
            self.assertEqual([ink for ink, _ in result["paints"]], [0xFF008080, 0xFF0000FF])
            if mode == "ACTIVE":
                self.assertEqual(result["title"], "teal orange teal")

    def test_fallbacks_do_not_turn_cyclic_properties_into_valid_values(self):
        html = """
        <style>
        main{--x:var(--y, navy);--y:var(--x, purple);--z:var(--missing,var(--x,red))}
        p{color:var(--x,green)}
        div{--a:var(--a, teal);color:var(--a,orange)}
        aside{color:var(--z)}
        article{--good:purple;--a:var(--good,var(--b));--b:var(--a);color:var(--a,navy)}
        </style>
        <main><p>one</p><div>two</div><aside>three</aside><article>four</article></main>"""
        result = evaluate([dict(mode="READ", mask=3, nonce="", html=html)])[0]
        self.assertEqual(
            [ink for ink, _ in result["paints"]], [0xFF008000, 0xFFFFA500, 0xFFFF0000, 0xFF000080]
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

    def test_same_origin_svg_masks_remain_bounded_and_do_not_compete_with_photos(self):
        photos = "".join(f'<img src="/photo{i}.png">' for i in range(12))
        icons = "".join(
            f'<div style="background:#318fed;mask-image:url(/icon{i}.svg)"></div>'
            for i in range(16)
        )
        html = f"<p>Icons</p>{photos}{icons}{icons}"
        page = dict(mode="ACTIVE", mask=74, nonce="", html=html, image=True, serve={"a": "x"})
        good, blocked = evaluate([page, dict(page, mask=66)])
        self.assertEqual(
            good["requests"],
            [
                *(f"IMAGE https://example.org/photo{i}.png" for i in range(12)),
                *(f"ICON https://example.org/icon{i}.svg" for i in range(12)),
            ],
        )
        self.assertEqual(blocked["requests"], [])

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

    def test_legacy_array_replacements_cannot_erase_table_tracks_or_class_names(self):
        html = """
        <style>.price{color:red}</style>
        <table><tr><td class="price total">Total<td>42</table>
        <script>
        Array.from = values => Array.prototype.slice.call(values);
        if (document.querySelector('.price.total')) document.title = 'Found';
        </script>"""
        result = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])[0]
        self.assertEqual(result["title"], "Found")
        self.assertEqual(len(result["grids"][0]), 2)
        self.assertTrue(all(isinstance(track, dict) for track in result["grids"][0]))
        self.assertIn([0xFFFF0000, 0], result["paints"])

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

    def test_alternate_languages_reflect_attributes_on_links_and_anchors(self):
        self.check_script("""
        <link rel=alternate href="/fr/" hreflang="fr-FR">
        <a href="/it/" hreflang="it-IT">Italiano</a>
        <script>
        const [link,a]=document.querySelectorAll('[hreflang]');
        const matches=link.hreflang.split('-')[1]==='FR' && a.hreflang==='it-IT';
        a.setAttribute('hreflang','fr');
        link.hreflang='en-GB';
        const updated=a.hreflang==='fr' && link.getAttribute('hreflang')==='en-GB';
        a.removeAttribute('hreflang');
        if(matches && updated && a.hreflang==='' && !('hreflang' in document.body))
            document.title='Passed';
        </script>""")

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

    def test_native_keyboard_events_report_scan_position_modifiers_and_repeats(self):
        html = """
        <p>Keyboard</p>
        <script>
        const line = document.querySelector("p");
        document.addEventListener("keydown", event => {
            if (event.key === "q" && event.code === "KeyA" && event.keyCode === 81 &&
                event.which === 81 && event.repeat && event.getModifierState("CapsLock") &&
                event.getModifierState("Shift") && !event.metaKey && !event.isComposing)
                line.textContent += " letter";
            if (event.key === "/" && event.code === "Slash" && event.keyCode === 191 &&
                event.location === KeyboardEvent.DOM_KEY_LOCATION_STANDARD)
                line.textContent += " slash";
            if (event.code === "NumpadEnter" && event.which === 13 &&
                event.location === event.DOM_KEY_LOCATION_NUMPAD)
                line.textContent += " enter";
        });
        document.addEventListener("keyup", event => {
            if (event.code === "KeyA" && !event.repeat) line.textContent += " up";
        });
        </script>"""
        events = ["KEY\t13\t30\nq", "KEY\t0\t53\n/", "KEY\t0\t156\nEnter"]
        steps = [dict(event=event) for event in events]
        (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=steps)])
        self.assertEqual(result["text"], "Keyboard letter up slash enter")

    def test_keyboard_and_input_constructors_keep_standard_defaults(self):
        html = """
        <p>Events</p><script>
        const key = new KeyboardEvent("keydown", {
            key: "a", code:"KeyA", metaKey:true, ctrlKey:true, modifierAltGraph:true
        });
        const input = new InputEvent("input", {data: "a", isComposing:true});
        const mouse = new MouseEvent("click", {shiftKey:true, altKey:true});
        if (key.code === "KeyA" && !key.repeat && key.which===0 && key.charCode===0 &&
            key.getModifierState("Meta") && key.getModifierState("Control") &&
            key.getModifierState("AltGraph") && !key.getModifierState("ctrl") &&
            input.isComposing && input.data === "a" && input.dataTransfer===null &&
            !new InputEvent("input").isComposing && mouse.getModifierState("Shift") &&
            mouse.getModifierState("Alt") && !mouse.getModifierState("Control"))
            document.title = "Passed";
        </script>"""
        (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])
        self.assertEqual(result["title"], "Passed")

    def test_node_value_and_document_text_follow_their_node_types(self):
        html = """
        <p>Start</p>
        <script>
        const line = document.querySelector("p");
        const text = line.firstChild;
        const comment = new Comment("comment");
        const fragment = document.createDocumentFragment();
        const value = Object.getOwnPropertyDescriptor(Node.prototype, "nodeValue");
        for (const n of [document, line, fragment]) {
            value.set.call(n, "ignored");
            if (n.nodeValue !== null || value.get.call(n) !== null) throw Error();
        }
        document.textContent = "ignored";
        if (document.textContent !== null || text.parentNode !== line) throw Error();
        value.set.call(comment, null);
        value.set.call(text, value.get.call(text) + comment.data + " passed");
        </script>"""
        (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])
        self.assertEqual(result["text"], "Start passed")

    def test_normalizing_merges_only_contiguous_text_and_preserves_live_iterators(self):
        html = """
        <p></p><script>
        const line = document.querySelector("p");
        const x = document.createElement("span");
        const a = new Text("A"), b = new Text("B"), c = new Comment("separator");
        x.append("", "C", "D", "");
        line.append("", a, b, "", c, "E", x, "");
        const iter = document.createNodeIterator(line, NodeFilter.SHOW_TEXT);
        iter.nextNode(); iter.nextNode(); iter.nextNode();
        line.normalize();
        if (line.childNodes.length === 4 && line.firstChild === a && a.data === "AB" &&
            c.parentNode === line && b.parentNode === null && x.childNodes.length === 1 &&
            x.firstChild.data === "CD" && iter.nextNode()?.data === "E")
            document.title = "Passed";
        </script>"""
        (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])
        self.assertEqual(result["title"], "Passed")

    def test_resource_hints_do_not_repaint_the_visible_page(self):
        html = """
        <p>Page</p>
        <script>
        let count = 0;
        new MutationObserver(list => count += list.length)
            .observe(document.head, {childList:true});
        setTimeout(() => {
            for (const rel of ["preload", "modulepreload", "dns-prefetch", "preconnect"]) {
                const hint = document.createElement('link');
                hint.rel=rel;
                hint.href="/bundle.js";
                document.head.append(hint);
            }
        },10);
        setTimeout(() => document.querySelector("p").textContent += " " + count, 20);
        </script>"""
        case = dict(mode="ACTIVE", mask=98, nonce="", html=html, timing=True)
        (result,) = evaluate([dict(case, steps=[dict(advance=10)] * 2)])
        self.assertEqual(result["text"], "Page 4")
        self.assertEqual(result["requests"], [])
        self.assertEqual([frame for frame, _ in result["timeline"]], [1, 1, 2])

    def test_resource_hints_can_still_affect_relational_selectors(self):
        html = """
        <style>
        html:has(head link[rel=modulepreload]) p{width:172px}
        head:has(link) + body p{height:55px}
        </style>
        <p>Page</p><script>
        setTimeout(() => {
            const hint=document.createElement("link");
            hint.rel="modulepreload";
            hint.href="/later.js";
            document.head.appendChild(hint);
        },10);
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html)
        before, after = evaluate([case, dict(case, steps=[dict(advance=10)])])
        self.assertNotIn([172, 55], before["boxes"])
        self.assertIn([172, 55], after["boxes"])

    def test_child_mutations_keep_sibling_order_and_static_node_lists(self):
        self.check_script("""
        <section><i>Start</i><b>End</b></section><script>
        const box = document.querySelector("section");
        const first = box.firstChild, last = box.lastChild;
        const middle = document.createElement('span');
        const observer = new MutationObserver(() => {});
        observer.observe(box, {childList:true});
        box.insertBefore(middle, last);
        middle.remove();
        box.append(middle);
        const [add,del,tail] = observer.takeRecords();
        let blocked = 0;
        try { middle.append(middle); } catch {blocked++}
        try { middle.append(box); } catch {blocked++}
        if (blocked === 2 && add.previousSibling === first && add.nextSibling === last &&
            del.previousSibling === first && del.nextSibling === last &&
            add.addedNodes[0] === middle && !add.removedNodes.length &&
            del.removedNodes.item(0) === middle && !del.addedNodes.length &&
            tail.previousSibling === last && tail.nextSibling === null &&
            tail.addedNodes.item(0) === middle && box.lastChild === middle)
            document.title = "Passed";
        </script>""")

    def test_detached_and_unchanged_mutations_notify_without_repainting(self):
        html = """
        <p data-mode="ready">Ready</p>
        <script>
        const line = document.querySelector("p");
        const draft = document.createElement("section");
        const changes = [];
        const observer = new MutationObserver(list => {
            for (const entry of list) changes.push(entry.attributeName || entry.type);
        });
        observer.observe(line, { attributes: true });
        observer.observe(draft, { attributes: true, childList: true });
        setTimeout(() => {
            draft.setAttribute("class", "preview");
            draft.appendChild(document.createTextNode("Draft"));
        }, 10);
        setTimeout(() => line.setAttribute("data-mode", "ready"), 20);
        setTimeout(() => line.textContent = changes.join(","), 30);
        </script>"""
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True)
        (result,) = evaluate([dict(case, steps=[dict(advance=10)] * 3)])
        self.assertEqual(result["text"], "class,childList,data-mode")
        self.assertEqual([frame for frame, _ in result["timeline"]], [1, 1, 1, 2])

    def test_reattached_subtree_rechecks_styles_and_images(self):
        html = """
        <style>.shown{width:181px}.hidden{display:none}</style>
        <section class="hidden"><p>Old</p></section>
        <script>
        const card = document.querySelector("section");
        setTimeout(() => card.remove(), 10);
        setTimeout(() => {
            card.className = "shown";
            card.textContent = "Visible";
            const icon = document.createElement("img");
            icon.src = "/test.png";
            card.append(icon);
        }, 20);
        setTimeout(() => document.body.append(card), 30);
        </script>"""
        case = dict(mode="ACTIVE", mask=75, nonce="", html=html, timing=True, stub=True)
        (result,) = evaluate([dict(case, steps=[dict(advance=10)] * 3)])
        self.assertEqual(result["text"], "Visible")
        self.assertEqual(result["requests"], ["IMAGE https://example.org/test.png"])
        self.assertIn([181, None], result["boxes"])
        self.assertEqual([frame for frame, _ in result["timeline"]], [1, 2, 2, 3])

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

    def test_stylesheets_load_together_but_apply_in_document_order(self):
        names = [f"theme{n}.css" for n in range(5)]
        sheets = "".join(f"<link rel=stylesheet href=/{name}>" for name in names)
        replies = {
            "CSS https://example.org/" + name: f"p{{width:{n * 25}px}}"
            for n, name in enumerate(names, 1)
        }
        page = dict(
            html=sheets + "<p>Example</p>",
            mode="READ",
            mask=3,
            nonce="",
            serve=replies,
            requestOrder=[3, 2, 1, 5, 4],
        )
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], list(replies))
        self.assertEqual(max(result["windowSizes"]), 3)
        self.assertIn([125, None], result["boxes"])
        self.assertEqual(result["report"][5], 5)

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

    def test_video_posters_use_image_policy_without_loading_media(self):
        html = """
        <video poster="/hero.webp" src="/movie.mp4" autoplay
            style="width:320px;height:120px;object-fit:cover;object-position:75% center">
            <source src="audio.mp3">Hidden fallback
        </video>
        <video poster="https://elsewhere.org/p.png" width=32 height=32>External</video>
        <video src="never.webm">No poster</video>
        <script>
        const video = document.querySelector('video');
        if (video instanceof HTMLVideoElement && video instanceof HTMLMediaElement && video.paused &&
            video.canPlayType("video/mp4")==="" && video.poster === 'https://example.org/hero.webp')
            document.title = 'Poster';
        video.onload = video.onerror = () => document.title = 'Media event';
        </script>"""
        page = dict(html=html, mode="ACTIVE", mask=74, nonce="", binary="image/webp", image=True)
        active, plain, blocked = evaluate(
            [
                page,
                dict(page, mode="STYLED"),
                dict(page, mask=66),
            ]
        )
        self.assertEqual(active["title"], "Poster")
        for result in (active, plain):
            self.assertEqual(result["requests"], ["IMAGE https://example.org/hero.webp"])
            self.assertNotIn("fallback", result["text"])
            self.assertIn([320, 120], result["boxes"])
            self.assertEqual(
                result["objects"], [dict(fit="cover", natural=[16, 16], position=["75%", "50%"])]
            )
        self.assertEqual(blocked["requests"], [])
        self.assertEqual(blocked["objects"], [])

    def test_posters_and_high_priority_images_precede_ordinary_thumbnails(self):
        body = """<img src="/thumb.png"><video poster="/hero.webp"></video>
        <img src="/logo.png" fetchpriority="high">"""
        page = dict(mode="ACTIVE", mask=74, nonce="", html=body, serve={})
        result = evaluate([page])[0]
        self.assertEqual(
            result["requests"],
            [
                "IMAGE https://example.org/hero.webp",
                "IMAGE https://example.org/logo.png",
                "IMAGE https://example.org/thumb.png",
            ],
        )

    def test_dynamic_posters_and_images_share_decoder_and_keep_distinct_positions(self):
        html = """
        <img src="/logo.png" style="object-fit:scale-down;object-position:right top">
        <script>
        const video = document.createElement('video');
        video.src = '/movie.mp4';
        video.style.objectFit = 'contain';
        document.body.append(video);
        video.poster = '/logo.png';
        </script>"""
        result = evaluate(
            [dict(html=html, mode="ACTIVE", mask=74, nonce="", binary="image/png", image=True)]
        )[0]
        self.assertEqual(result["requests"], ["IMAGE https://example.org/logo.png"])
        self.assertEqual(
            result["objects"],
            [
                dict(fit="scale-down", natural=[16, 16], position=["100%", 0]),
                dict(fit="contain", natural=[16, 16], position=["50%", "50%"]),
            ],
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

    def test_positioned_covers_keep_their_height_and_honor_explicit_maxima(self):
        html = """
        <p>Gallery</p>
        <img src="/photo.jpg" style="position:absolute;height:100%;width:auto;object-fit:cover">
        <img src="/photo.jpg" style="position:fixed;max-width:95%;bottom:0">
        <img src="/photo.jpg">
        <img src="/photo.jpg" style="max-width:none">
        """
        page = dict(mode="READ", mask=11, nonce="", html=html, binary="image/jpeg", image=True)
        result = evaluate([page])[0]
        self.assertEqual(result["pictureLimits"], [None, ["95%", None], ["100%", None], None])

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

    def test_custom_hierarchical_urls_have_no_network_or_navigation_privileges(self):
        html = """<title>Start</title><a href="router-cache://app/path">Visit</a>
        <img src="router-cache://app/image.png">
        <script>
        const base=new URL("router-cache://");
        const next=new URL("./dir/test",base);
        const hash=new URL("#top",next);
        const opaque=new URL("r:");
        if (base.origin==="null"&&base.href==="router-cache://"&&
            opaque.href==="r:"&&opaque.origin==="null"&&!URL.canParse("./file",opaque)&&
            new URL("#route",opaque).href==="r:#route"&&
            next.href==="router-cache:///dir/test"&&hash.href===next.href+"#top"&&
            !URL.canParse("https://")&&!URL.canParse("file:///data")&&
            !document.querySelector("a").href)
            fetch(next).then(()=>document.title="Unexpected",()=>document.title="Blocked");
        </script>"""
        result = evaluate([dict(html=html, mode="ACTIVE", mask=255, nonce="", external=True)])[0]
        self.assertEqual(result["title"], "Blocked", result)
        self.assertEqual(result["requests"], [])

    def test_container_queries_use_nearest_named_container_and_width_constraints(self):
        html = """<style>
        main{container:layout / inline-size;width:100%;max-width:640px;box-sizing:border-box;padding:20px}
        section{container-type:inline-size;width:50%}
        @container (width >= 400px){.small{display:none}}
        @container layout (min-inline-size: 590px){.large{width:63px}}
        .inner{@container (290px < width <= 305px){height:37px;width:1.2e2px}}
        @container other (width >= 0px){.small{display:none}}
        @container (width > 600px){.large{display:none}}
        </style><main><section><p class=small>Small</p><p class=inner>Nested</p></section>
        <p class=large>Outer</p></main>"""
        result = evaluate([dict(html=html, mode="ACTIVE", mask=255, nonce="")])[0]
        self.assertIn("Small", result["text"])
        self.assertIn([120, 37], result["boxes"])
        self.assertIn([63, None], result["boxes"])

    def test_composite_buttons_keep_their_layout_and_still_handle_activation(self):
        html = """<title>Start</title><button style="display:inline-flex">
        <span style="display:flex;justify-content:space-between;width:100%;height:40px">
        <span>Find</span><kbd>/</kbd></span></button>
        <script>document.querySelector('button').onclick=()=>document.title='Pressed'</script>"""
        page = dict(html=html, mode="ACTIVE", mask=255, nonce="", keys=[{"click": "Find"}])
        result = evaluate([page])[0]
        self.assertEqual(result["title"], "Pressed", result)
        self.assertTrue(any(height == 40 for _, height in result["boxes"]))
        self.assertIn("/", result["text"])

    def test_large_type_preserves_inherited_tracking_and_font_weight(self):
        html = """<div style="font-size:60px;font-weight:500;letter-spacing:-.05em">Head<span>line</span></div>
        <p style="font-size:24px">Body</p><p style="font-size:48px;letter-spacing:-20px">Wide</p>
        <div style="font-size:32px;letter-spacing:30px">End</div>"""
        result = evaluate([dict(html=html, mode="ACTIVE", mask=255, nonce="")])[0]
        self.assertEqual(
            result["type"],
            [
                ["Head", 20, -12],
                ["line", 20, -12],
                ["Body", 17, None],
                ["Wide", 19, -16],
                ["End", 18, 64],
            ],
        )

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

    def test_import_siblings_accept_out_of_order_replies_without_mixing_scripts(self):
        imports = [f"./part{n}.js" for n in range(7)]
        scripts = {f"https://example.org/part{n}.js": f"void {n}" for n in range(7)}
        responses = {"MODULE " + url: source for url, source in scripts.items()}
        module = "document.title='ready';"
        page = dict(
            html=f"<title>Waiting</title><p>Demo</p><script type=module>{module}</script>",
            mode="ACTIVE",
            mask=96,
            nonce="",
            expectedModule=module,
            expectedDependencies=scripts,
            imports=imports,
            serve=responses,
            requestOrder=[3, 2, 1, 5, 6, 4, 7],
        )
        wrong = dict(responses)
        first, second = list(wrong)[:2]
        wrong[first], wrong[second] = wrong[second], wrong[first]
        good, bad = evaluate([page, dict(page, serve=wrong, requestOrder=[3, 2, 1])])
        self.assertEqual(good["title"], "ready")
        self.assertEqual(good["requests"], list(responses))
        self.assertEqual(max(good["windowSizes"]), 3)
        self.assertEqual(bad["title"], "Waiting")
        self.assertEqual(bad["moduleNames"], [])

    def test_large_module_bursts_combine_repaints_and_respect_the_deadline(self):
        names = [f"./part{n}.js" for n in range(10)]
        requests = [f"MODULE https://example.org/{name[2:]}" for name in names]
        module = "document.title='ready';"
        html = (
            "<title>Waiting</title><p id=progress>Start</p>"
            + "<i hidden>item</i>" * 550
            + f"<script type=module>{module}</script>"
        )
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=96,
            nonce="",
            expectedModule=module,
            imports=names,
            serve=dict.fromkeys(requests, "void 0"),
            updateProgress=True,
        )
        fast, slow, active = evaluate(
            [
                dict(page, advance=10),
                dict(page, advance=100),
                dict(page, advance=10, keys=["Enter"]),
            ]
        )
        for result in (fast, slow, active):
            self.assertEqual(result["title"], "ready")
            self.assertIn("10", result["text"])
        self.assertLess(fast["draws"], slow["draws"])
        self.assertLess(slow["draws"], active["draws"])
        self.assertLessEqual(fast["draws"], 4)

    def test_static_module_graph_shares_dependencies_without_consuming_the_image_budget(self):
        names = [f"./part{n}.js" for n in range(94)]
        requests = [f"MODULE https://example.org/{name[2:]}" for name in names]
        module = "document.title='import ready';"
        page = dict(
            html=f"<title>Waiting</title><p>Demo</p><script type=module>{module}</script>",
            mode="ACTIVE",
            mask=96,
            nonce="",
            expectedModule=module,
            imports=names + names[:3],
            serve=dict.fromkeys(requests, "void 0"),
        )
        good, denied, excess, query, foreign = evaluate(
            [
                page,
                dict(page, denied=requests[25:26]),
                dict(
                    page,
                    imports=[f"./part{n}.js" for n in range(99)],
                    serve={f"MODULE https://example.org/part{n}.js": "void 0" for n in range(99)},
                ),
                dict(
                    page,
                    imports=["./file.js?item=1"],
                    serve={"SCRIPT https://example.org/file.js?item=1": "void 0"},
                ),
                dict(page, imports=["https://other.example.com/file.js"]),
            ]
        )
        self.assertEqual(good["requests"], requests)
        self.assertEqual(good["title"], "import ready")
        self.assertEqual(good["report"][10:], [1, 0, 0])
        self.assertEqual(denied["requests"], requests[:26])
        self.assertEqual(len(excess["requests"]), 96)
        self.assertEqual(query["requests"], ["SCRIPT https://example.org/file.js?item=1"])
        self.assertEqual(foreign["requests"], [])
        for failed in (denied, excess, foreign):
            self.assertEqual(failed["title"], "Waiting")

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

    def test_repeated_module_checks_integrity_after_releasing_the_source(self):
        url = "https://cdn.example.org/module.js"
        module = "document.title+='x';" + " " * 580
        request = "XSCRIPT " + url
        tags = [f'<script type="module" src="{url}"></script>']
        for name in ("sha256", "sha384", "sha512"):
            for data in (module, module + "x"):
                digest = hashlib.new(name, data.encode()).digest()
                proof = name + "-" + base64.b64encode(digest).decode()
                tags.append(f'<script type="module" src="{url}" integrity="{proof}"></script>')
        page = dict(
            html="<title>Once</title><p>Demo</p>" + "".join(tags),
            mode="ACTIVE",
            mask=64,
            nonce="",
            external=True,
            allowExternal=True,
            serve={request: module},
            expectedModule=module,
        )
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], [request])
        self.assertEqual(result["title"], "Oncex")
        self.assertEqual(result["report"][:5], [4, 0, 0, 3, 0])

    def test_public_catalog_is_bounded_and_only_returns_json_to_cors_requests(self):
        image = "https://assets.example.org/icon.png"
        main = "https://example.org/main.js"
        locale = "https://assets.example.org/locales/fr.json?v=1780821234000"
        catalog = "https://api.example.org/v3/categories?language=fr&version=2"
        module = f"""
        addEventListener('load', async () => {{
            const denied = [
                ['{catalog}', {{mode:'same-origin'}}],
                ['{catalog}', {{mode:'no-cors'}}],
                ['{catalog}', {{credentials:'include'}}],
                ['{catalog}&id=456'],
                ['https://api.other.org/v3/categories'],
                ['https://api.example.org/v3/order/account'],
                ['https://assets.example.org/locales/settings.json'],
            ];
            for (const [url, options] of denied) {{
                try {{ await fetch(url, options); document.title = 'Unsafe'; return; }}
                catch {{}}
            }}
            let checked = false;
            try {{
                const a = await fetch('{locale}');
                const b = await fetch('{catalog}');
                if (a.type !== 'cors' || a.headers.get('content-type') !== 'application/json' ||
                    (await a.json()).name !== 'fr' || (await b.json()).count !== 3) return;
                checked = true;
                await fetch('{catalog}');
                document.title = 'Over budget';
            }} catch (e) {{ document.title = checked ? 'Complete' : 'Blocked'; }}
        }});
        """
        page = dict(
            html=f'<p>Test</p><img width=32 height=32 src="{image}"><script type=module src="{main}"></script>',
            mode="ACTIVE",
            mask=362,
            nonce="",
            external=True,
            externalImages=True,
            allowExternal=True,
            image=True,
            assetImage="XIMAGE " + image,
            expectedModule=module,
            imports=["./dep.js"],
            serve={
                "SCRIPT " + main: module,
                "MODULE https://example.org/dep.js": "void 0",
                "XCATALOG " + locale: '{"name":"fr"}',
                "XCATALOG " + catalog: '{"count":3}',
            },
        )
        good, missing, restricted, inactive = evaluate(
            [page, dict(page, assetImage=None), dict(page, mask=106), dict(page, external=False)]
        )
        self.assertEqual(good["title"], "Complete", good)
        self.assertEqual(
            [x for x in good["requests"] if x.startswith("XCATALOG ")],
            ["XCATALOG " + locale, "XCATALOG " + catalog],
        )
        for item in (missing, restricted, inactive):
            self.assertFalse(any(x.startswith("XCATALOG ") for x in item["requests"]))

    def test_region_catalogs_require_user_input_and_reject_arbitrary_query_parameters(self):
        image = "https://assets.example.org/icon.png"
        main = "https://example.org/main.js"
        path = "https://api.example.org/locale/"
        lists = ["country?include_inactive=0", "languages.json", "currencies", "countries"]
        module = f"""
        addEventListener('load', async () => {{
            for (const name of ['country?uid=1', 'language?include_inactive=2',
                'currencies?include_inactive=0&id=7', 'country?include_inactive=1#id',
                'country?include_inactive=%31', 'profile']) {{
                try {{ await fetch('{path}' + name); document.title = 'Unsafe'; return; }}
                catch {{}}
            }}
            let count = 0;
            try {{
                for (const name of {json.dumps(lists + ["language"])}) {{
                    const response = await fetch('{path}' + name);
                    if ((await response.json()).ok) count++;
                }}
            }} catch {{}}
            document.title = 'Lists ' + count;
        }});
        """
        page = dict(
            html=f'<p>Test</p><img width=32 height=32 src="{image}"><script type=module src="{main}"></script>',
            mode="ACTIVE",
            mask=362,
            nonce="",
            external=True,
            externalImages=True,
            allowExternal=True,
            image=True,
            assetImage="XIMAGE " + image,
            expectedModule=module,
            imports=["./dep.js"],
            serve={
                "SCRIPT " + main: module,
                "MODULE https://example.org/dep.js": "void 0",
                **{"XCATALOG " + path + name: '{"ok":true}' for name in lists},
            },
        )
        hovered = dict(
            page,
            html=page["html"].replace("<p>Test</p>", "<button>Test</button>"),
            keys=[dict(hover="Test", point=[10, 12])],
        )
        blocked, moved, active = evaluate([page, hovered, dict(page, keys=["Enter"])])
        for result in (blocked, moved):
            self.assertEqual(result["title"], "Lists 0", result)
            self.assertFalse(any(x.startswith("XCATALOG ") for x in result["requests"]))
        self.assertEqual(active["title"], "Lists 4", active)
        self.assertEqual(
            [x for x in active["requests"] if x.startswith("XCATALOG ")],
            ["XCATALOG " + path + name for name in lists],
        )

    def test_component_requires_a_real_input_and_an_accepted_asset_on_a_related_host(self):
        main = "https://example.org/main.js"
        module = "document.title='Ready'"
        image = "https://assets.example.org/icon.png"
        entry = "https://assets.example.org/lib/controls/remoteEntry.js?v=1760140173000"
        html = f'<p>Test</p><img width=32 height=32 src="{image}"><script type=module src="{main}"></script>'
        page = dict(
            html=html,
            mode="ACTIVE",
            mask=106,
            nonce="",
            external=True,
            externalImages=True,
            allowExternal=True,
            image=True,
            assetImage="XIMAGE " + image,
            activate=True,
            expectedModule=module,
            imports=["./dep.js"],
            importParent=main,
            importAfter=3,
            libraryEntry=entry,
            dynamic=[entry],
            serve={
                "SCRIPT " + main: module,
                "MODULE https://example.org/dep.js": "void 0",
                "XMODULE " + entry: "void 0",
            },
        )
        permitted, *denied = evaluate(
            [
                page,
                dict(page, activate=False),
                dict(page, assetImage=None),
                dict(page, dynamic=[entry.replace("assets.", "cdn.")]),
                dict(page, dynamic=[entry.replace("v=", "id=")]),
                dict(page, dynamic=[entry.replace("remoteEntry", "analytics")]),
                dict(page, importParent="lumen:unknown"),
            ]
        )
        self.assertIn("XMODULE " + entry, permitted["requests"])
        self.assertEqual(permitted["dynamicResults"], [entry])
        self.assertTrue(all(r["dynamicResults"] == ["rejected"] for r in denied))
        self.assertTrue(
            all(not any(op.startswith("XMODULE") for op in r["requests"]) for r in denied)
        )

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

    def test_vector_icon_in_a_fixed_size_picture_wrapper(self):
        html = """
        <div style="width: 20px; height: 20px;"><div><div><picture>
        <img src="https://cdn.example.net/icon.svg" alt="EN" style="object-fit: cover;">
        </picture></div></div></div>"""
        page = dict(
            mode="ACTIVE",
            mask=74,
            nonce="",
            external=True,
            allowExternal=True,
            externalImages=True,
            image=True,
            serve={},
        )
        samples = [
            html,
            html.replace("20px", "1px"),
            html.replace("20px", "20%"),
            html.replace("alt=", "height=2 alt="),
            html.replace("svg", "jpg"),
            html.replace("object-fit: cover", "display:none"),
            html.replace("<div><picture>", "<div><div><picture>"),
        ]
        allowed, *denied = evaluate([dict(page, html=markup) for markup in samples])
        self.assertEqual(allowed["requests"], ["XIMAGE https://cdn.example.net/icon.svg"])
        self.assertTrue(all(not case["requests"] for case in denied))

    def test_decorative_pictures_need_a_verified_host_and_a_fixed_css_box(self):
        image = "https://assets.example.org/logo.png"
        icon = "https://assets.example.org/images/flower.webp"
        markup = f"""
        <style>.thumb{{width:48px;height:48px}}</style>
        <img width=32 height=32 src="{image}">
        <div class=thumb><div><picture>
        <img decoding=async src="{icon}" alt="" style="object-fit:cover">
        </picture></div></div>"""
        case = dict(
            html=markup,
            mode="ACTIVE",
            mask=362,
            nonce="",
            external=True,
            externalImages=True,
            allowExternal=True,
            image=True,
            assetImage="XIMAGE " + image,
            serve={},
        )
        variants = [
            markup.replace("48px", "1px"),
            markup.replace("48px", "48%"),
            markup.replace("height:48px", "height:24px"),
            markup.replace("height:48px", "display:none;height:48px"),
            markup.replace("flower.webp", "flower.webp?user=42"),
            markup.replace("/images/", "/private/"),
            markup.replace("assets.example.org/images", "assets.other.org/images"),
            markup.replace("decoding=async", "crossorigin=use-credentials decoding=async"),
            markup.replace('alt=""', 'width="1" alt=""'),
        ]
        allowed, *denied = evaluate(
            [
                case,
                dict(case, assetImage=None),
                dict(case, allowExternal=False),
                dict(case, externalImages=False),
                *(dict(case, html=value) for value in variants),
            ]
        )
        self.assertEqual(allowed["requests"], ["XIMAGE " + image, "XTHUMB " + icon])
        for page in denied:
            self.assertFalse(any(q.startswith("XTHUMB ") for q in page["requests"]))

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

    def test_module_styles_can_use_only_the_bounded_static_asset_slots(self):
        module = """
        const imported = document.createElement('link');
        imported.rel = 'stylesheet';
        imported.href = '/component.css';
        imported.onload = () => document.title = 'Ready';
        document.head.append(imported);
        for(const href of ['/component.css?id=1', '/data', '/blocked%2e.css', 'https://other.example.org/app.css']) {
            const extra=document.createElement('link');
            extra.rel='stylesheet';
            extra.href=href;
            document.head.append(extra);
        }
        """
        styles = [f"CSS https://example.org/theme{i}.css" for i in range(24)]
        head = "".join(f'<link rel="stylesheet" href="{url[4:]}">' for url in styles)
        dep = "MODULE https://example.org/ui.js"
        component = "STYLE https://example.org/component.css"
        active = dict(
            mode="ACTIVE",
            mask=99,
            nonce="",
            html=f"{head}<p>Test</p><script type=module>{module}</script>",
            expectedModule=module,
            imports=["./ui.js"],
            serve={dep: "void 0", component: "p{width:93px}"},
            allowExternal=True,
            external=True,
        )
        page, regular = evaluate([active, dict(active, imports=[])])
        self.assertEqual(page["requests"], styles + [dep, component])
        self.assertIn([93, None], page["boxes"])
        self.assertEqual(page["title"], "Ready")
        self.assertEqual(regular["requests"], styles)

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

    def test_long_style_pass_keeps_yielding_after_eight_busy_turns(self):
        html = "<style>p{width:93px}</style>" + "<div></div>" * 420 + "<p>Done</p>"
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, timing=True)
        ticks = [dict(advance=1, styleCost=1300)] * 10 + [dict(advance=1)] * 2
        normal, resumed = evaluate([case, dict(case, styleCost=1300, steps=ticks)])
        self.assertEqual(resumed["timeline"], [[0, 1]] * 11 + [[1, 0]] * 2)
        self.assertIn([93, None], resumed["boxes"])
        self.assertEqual(resumed["text"], "Done")
        self.assertEqual(resumed["boxes"], normal["boxes"])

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

    def test_current_script_is_read_only_scoped_and_restored_after_nested_calls(self):
        html = """
        <p></p><script id="A">
        const show=()=>document.querySelector('p').textContent+=document.currentScript?.id||'-';
        const s=document.createElement('script');
        s.id='B';
        s.textContent='show()';
        document.currentScript=null;
        show();
        document.body.appendChild(s);
        show();
        document.addEventListener('DOMContentLoaded', show);
        Object.defineProperty(document, 'currentScript', { configurable:true, get(){throw Error('shadowed')} });
        </script>
        <script id="C">
        const active=Object.getOwnPropertyDescriptor(Document.prototype,'currentScript').get;
        document.querySelector('p').textContent+=active.call(document).id;
        delete document.currentScript;
        </script>"""
        (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])
        self.assertEqual(result["text"], "ABAC-")
        self.assertEqual(result["report"][:5], [3, 0, 0, 0, 0])

    def test_parser_fallback_scripts_keep_order_and_use_the_page_policy(self):
        html = r"""
        <p>Start</p><script id="load">
        const line=document.querySelector('p');
        document.write('<script src="/static/lib.js"><\/script>');
        document.writeln('<script type="text/javascript" src="/static/extra.js"><\/script>');
        document.addEventListener('DOMContentLoaded',()=>{
            document.write('<script src="/late.js"><\/script>');
            line.textContent+='D';
        });
        </script>
        <script>line.textContent+='C'</script>
        """
        lib = "SCRIPT https://example.org/static/lib.js"
        extra = "SCRIPT https://example.org/static/extra.js"
        serve = {
            lib: "if(document.currentScript.previousSibling.id==='load') line.textContent+='A'",
            extra: "if(document.currentScript.previousSibling.src.endsWith('lib.js')) line.textContent+='B'",
        }
        page = dict(mode="ACTIVE", mask=98, nonce="", html=html, serve=serve)
        allowed, denied = evaluate([page, dict(page, mask=66)])
        self.assertEqual(allowed["requests"], [lib, extra])
        self.assertEqual(allowed["text"], "StartABCD")
        self.assertEqual(allowed["report"][:5], [4, 0, 0, 0, 0])
        self.assertEqual(denied["requests"], [])
        self.assertEqual(denied["text"], "StartCD")

    def test_written_fallback_scripts_require_a_safe_source_and_valid_integrity(self):
        html = r"""
        <p>Start</p><script>
        for(const src of ['//elsewhere.invalid/file.js','http://example.org/file.js','/api?id=1',
            '/file.js?token=abc','data:text/javascript,alert(1)','blob:test','/styles.css'])
            document.write('<script src="'+src+'"><\/script>');
        document.write('<script>document.title="bad"<\/script>');
        document.write('<script src="/bad.js" onload="alert(1)"><\/script>');
        document.write('<script src="/bad.js" src="/other.js"><\/script>');
        document.write('<script src="/lib.js" integrity="sha256-AAAA"><\/script>');
        document.write('<p>ignored</p>');
        </script>"""
        lib = "SCRIPT https://example.org/lib.js"
        page = dict(
            mode="ACTIVE", mask=98, nonce="", html=html, serve={lib: "document.title='bad'"}
        )
        result = evaluate([page])[0]
        self.assertEqual(result["requests"], [lib])
        self.assertEqual(result["report"][:5], [1, 1, 0, 0, 0])
        self.assertNotEqual(result["title"], "bad")
        self.assertEqual(result["text"], "Start")

    def test_written_fallback_scripts_have_a_separate_count_limit(self):
        html = r"""
        <p>Start</p><script>
        for(let i=0;i<16;++i)
            document.write('<script src="/file'+i+'.js"><\/script>');
        </script>"""
        page = dict(mode="ACTIVE", mask=98, nonce="", html=html, serve={})
        self.assertEqual(len(evaluate([page])[0]["requests"]), 8)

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

    def test_broken_pictures_only_repaint_if_the_error_handler_changes_the_page(self):
        html = "<p>Text</p><img src=/missing.png>"
        page = dict(mode="ACTIVE", mask=75, nonce="", serve={}, image=False)
        handler = "<script>document.images[0].onerror=()=>document.querySelector('p').textContent='Missing'</script>"
        plain, altered = evaluate([dict(page, html=html), dict(page, html=html + handler)])
        self.assertEqual(plain["draws"], 1)
        self.assertEqual(altered["draws"], 2)
        self.assertEqual(altered["text"], "Missing")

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

    def test_existing_selector_keys_keep_the_cascade_during_dom_changes(self):
        bulk = "<div hidden>" + "<i>Other</i>" * 265 + "</div>"
        rules = "".join(f".unused{i}{{height:{i}px}}" for i in range(220))
        html = (
            "<style>"
            + rules
            + ".first{color:blue}.second{color:green}.new{color:red}</style>"
            + bulk
            + """
            <p class="first second">Text</p><script>
            const line = document.querySelector("p");
            const style = getComputedStyle(line);
            const colors = [style.color];
            for (const name of ["first", "second first", "first second", "new", "first"]) {
                line.className = name;
                colors.push(style.color);
            }
            document.title = colors.join(" ");
            </script>"""
        )
        (result,) = evaluate([dict(mode="ACTIVE", mask=66, nonce="", html=html)])
        self.assertEqual(result["title"], "green blue green green red blue")
        self.assertLessEqual(result["filters"], 3)

    def test_new_selector_keys_and_data_values_reactivate_styles(self):
        bulk = "<div hidden>" + "<i>Other</i>" * 265 + "</div>"
        self.check_script(
            "<style>.first{color:green}.next[data-status=ready]{color:red}"
            "article .first{color:blue}#later{width:53px}</style>"
            + bulk
            + """
            <p class=first data-status=waiting>Text</p><script>
            const line = document.querySelector("p");
            const style = getComputedStyle(line);
            const before = style.color;
            const section = document.createElement('article');
            section.append(line);
            document.body.append(section);
            const nested = style.color;
            line.id = "later";
            line.className = "next";
            const width = style.width;
            line.dataset.status = "ready";
            const ready = style.color;
            line.dataset.status = "complete";
            const extra = document.createElement('style');
            extra.textContent = "[data-status=complete]{color:purple}";
            document.head.append(extra);
            if (before === "green" && nested === "blue" && width === "53px" &&
                ready === "red" && style.color === "purple") document.title = "Passed";
            </script>"""
        )

    def test_document_lookups_stay_in_order_while_the_head_grows(self):
        bulk = "<div hidden>" + "<i>Other</i>" * 265 + "</div>"
        html = (
            """
        <head><link rel=preload id=first></head>
        <body><p>Page</p><div><link rel=preload id=last data-query=yes></div>
        """
            + bulk
            + """
        <script>
        const links = document.getElementsByTagName('link');
        const last = document.getElementById('last');
        const initial = document.querySelectorAll('link');
        const exists = document.querySelector('[data-query]') === last;
        const middle = document.createElement('link');
        middle.rel = 'preload';
        document.head.append(middle);
        const inserted = links.length === 3 && links[1] === middle && links[2] === last;
        middle.dataset.query = "yes";
        const head = document.querySelector('[data-query]') === middle;
        middle.remove();
        last.removeAttribute('data-query');
        const removed = document.querySelector('[data-query]') === null;
        last.dataset.query = 'back';
        const updated = document.querySelector('[data-query]') === last;
        document.head.prepend(last);
        const moved = document.querySelector('link') === last && links.length === 2;
        if (exists && inserted && head && removed && updated && moved &&
            initial.length === 2 && initial[1] === last) document.title = "Passed";
        </script>"""
        )
        self.check_script(html)

    def test_cached_queries_recheck_descendants_and_do_not_enter_shadow_roots(self):
        bulk = "<div hidden>" + "<i>Other</i>" * 265 + "</div>"
        html = (
            bulk
            + """
        <section><span data-item=ok>First</span></section>
        <article></article>
        <script>
        const area = document.querySelector("section");
        const item = area.querySelector("span");
        const list = document.querySelectorAll("section span");
        const texts = () => document.querySelectorAll("section span").map(n => n.textContent).join();
        const host = document.querySelector("article");
        const root = host.attachShadow({mode:'closed'});
        root.innerHTML = "<span data-item=ok>Shadow</span>";
        const scoped = document.querySelectorAll("span[data-item=ok]").length === 1;
        item.replaceWith(document.createElement('span'));
        const before = texts();
        area.appendChild(item);
        const after = texts();
        item.remove();
        const detached = document.querySelectorAll("[data-item]").length === 0;
        if (list.length === 1 && list[0] === item && scoped && before === '' &&
            after === ',First' && detached) document.title = "Passed";
        </script>"""
        )
        self.check_script(html)

    def test_children_are_same_object_live_across_document_and_detached_changes(self):
        self.check_script(r"""
        <div id=outer>text<p id=a>A</p><p id=b>B</p></div><script>
        const outer=document.getElementById('outer'), items=outer.children;
        if(items!==outer.children || Array.isArray(items) || !(items instanceof HTMLCollection) ||
           Object.prototype.toString.call(items)!=='[object HTMLCollection]' ||
           items.length!==2 || items.item(0)!==items.a || items.item(2)!==null ||
           items.item(1.5)!==items.b || !(1 in items) || items.namedItem('')!==null) throw 'initial';
        const fragment=document.createDocumentFragment(), draft=fragment.children;
        fragment.append(outer);
        if(draft.length!==1 || draft[0]!==outer || draft!==fragment.children)throw 'fragment';
        const span=document.createElement('span');
        span.id='first';
        outer.prepend(span);
        if(Object.keys(items).join()!=='0,1,2' || Array.from(items,x=>x.id).join()!=='first,a,b')
            throw 'order';
        outer.lastElementChild.remove();
        if(2 in items || items.b!==undefined || 'b' in items || items[0]!==span) throw 'remove';
        if(Reflect.set(items,0,null) || Reflect.set(items,'length',0) || Reflect.deleteProperty(items,0) ||
           Reflect.defineProperty(items,1,{value:null}) || items.length!==2 || items[0]!==span)throw 'readonly';
        document.body.append(fragment);
        if(!draft.length && items===outer.children && document.children.item(0)===document.documentElement)
            document.title='Passed';
        </script>""")

    def test_named_collection_keys_keep_tree_order_and_prototype_members(self):
        self.check_script(r"""
        <section><i name=match>First</i><b id=match>Second</b><u id=item></u><p id=length></p>
        <div id=01></div><em name=""></em><svg name=foreign id=vector></svg></section>
        <script>
        const root=document.querySelector('section');
        const items=root.children, all=root.getElementsByTagName('*');
        for(const list of [items,all]){
            const d=Object.getOwnPropertyDescriptor(list,'match');
            if(!d || d.enumerable || d.writable || d.value!==list[0] || list.match!==list[0] ||
               list.namedItem('match')!==list[0] || list.namedItem('')!==null ||
               list.namedItem('item')!==list[2] || list.item(3)!==list.namedItem('length') ||
               list['01']!==list[4] || list.vector!==list[6] || list.namedItem('foreign')!==null ||
               Object.getOwnPropertyNames(list).filter(k=>k==='match').length!==1)throw 'key';
        }
        items[0].setAttribute('name','updated');
        if(items.updated!==items[0] || items.match!==items[1] || !('updated' in all))throw 'rename';
        const removed=items[0];
        removed.remove();
        if(!('updated' in items)&&items.match===items[0]&&all.match===items[0])
            document.title='Passed';
        </script>""")

    def test_live_collections_see_detached_nodes_and_nonvisual_links(self):
        html = """
        <p>Page</p><script>
        const draft = document.createElement("section");
        const items = draft.getElementsByClassName("item");
        const doc = document.getElementsByTagName("link");
        const count = doc.length;
        const empty = !items.length;
        const item = draft.appendChild(document.createElement("div"));
        item.className = "item";
        const added = items[0] === item;
        item.remove();
        setTimeout(() => {
            const link = document.createElement("link");
            link.rel = "preconnect";
            link.href = "https://example.org/";
            document.head.append(link);
            if (empty && added && !items.length && doc.length === count + 1 &&
                doc[count] === link) document.title = "Passed";
        }, 10);
        </script>"""
        (result,) = evaluate(
            [dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=10)])]
        )
        self.assertEqual(result["title"], "Passed")

    def test_style_cache_release_under_memory_pressure_preserves_the_next_frame(self):
        bulk = "<section hidden>" + "<div>node</div>" * 275 + "</section>"
        html = (
            bulk
            + """
        <style>
            article {--notice: #882244}
            article.ready {--notice: #117744}
            article p {color: var(--notice);width:139px}
            article.ready p {width:231px}
        </style>
        <article><p>First</p><p>Second</p></article>
        <script>
        setTimeout(() => {
            const panel=document.querySelector('article');
            panel.className='ready';
            panel.lastChild.textContent='Updated';
        },5);
        </script>"""
        )
        case = dict(mode="ACTIVE", mask=66, nonce="", html=html, steps=[dict(advance=10)])
        normal, compact = evaluate([case, dict(case, pressure=True)])
        self.assertIn([231, None], normal["boxes"])
        self.assertIn(0xFF117744, compact["paints"][0])
        self.assertEqual(compact["text"], "First Updated")
        for key in ("draws", "rows", "boxes", "paints", "partial"):
            self.assertEqual(compact[key], normal[key])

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
