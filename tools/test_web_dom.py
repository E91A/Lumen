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
