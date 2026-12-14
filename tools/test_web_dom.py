import json
import shutil
import subprocess
import unittest

from web_engine import ENGINE, SCRIPTS

NODE = shutil.which("node")
DRIVER = r"""
const fs = require('node:fs');
const vm = require('node:vm');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
async function test(page) {
    const requests = [];
    let frame, report;
    const context = vm.createContext({});
    const evaluate = source => vm.runInContext(source, context, {timeout: 2000});
    context.__lumen = {
        execute: evaluate,
        stage() {},
        collect() {},
        now: () => 10,
        image: () => 0,
        bounds: () => null,
        schedule() {},
        draw(text) {
            frame = JSON.parse(text);
            return true;
        },
        request(text) {
            if (text.startsWith('REPORT ')) report = text.slice(7).split(' ').map(Number);
            else requests.push(text);
            return false;
        },
    };
    const handler = evaluate(input.engine);
    const header = ['LOAD', 800, 450, 0, page.mode, 'https://example.org/', 1, page.mask, page.nonce, 0];
    handler(header.join('\t') + '\n' + page.html);
    await new Promise(resolve => setImmediate(resolve));
    handler();
    const text = frame.nodes.flatMap(n => (n.runs || []).map(r => r.text)).join(' ');
    return {text, report, requests, title: frame.title};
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
        input=json.dumps({"engine": engine, "pages": pages}).encode(),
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
