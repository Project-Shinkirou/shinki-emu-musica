from pathlib import Path
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from playwright.sync_api import sync_playwright
import threading, shutil
import argparse
import tempfile

parser = argparse.ArgumentParser(
    description="Exercise the built Web core with the Manager loader and a private Worker."
)
parser.add_argument("web", type=Path, help="Producer web directory containing out/")
parser.add_argument("loader", type=Path, help="Manager candidate core-loader.js")
parser.add_argument("--opfs", action="store_true", help="Use OPFS instead of IndexedDB")
args = parser.parse_args()
root = args.web.resolve()
with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)
    shutil.copy(Path(__file__).with_name("plain_worker.mjs"), out / "test.mjs")
    shutil.copy(root / "out/core_bg.wasm", out / "core.wasm")
    shutil.copy(root / "out/core.js", out / "module.mjs")
    shutil.copy(root / "adapter.js", out / "adapter.js")
    shutil.copy(args.loader, out / "loader.mjs")
    (out / "index.html").write_text("<!doctype html><link rel=icon href=data:,>")
    SimpleHTTPRequestHandler.extensions_map[".mjs"] = "text/javascript"
    with ThreadingHTTPServer(
        ("127.0.0.1", 0), partial(SimpleHTTPRequestHandler, directory=str(out))
    ) as server, sync_playwright() as pw:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        b = pw.chromium.launch(channel="chrome")
        print(b.version)
        page = b.new_page()
        page.on("console", lambda msg: print(msg.text[:500]))
        page.goto("http://127.0.0.1:%d/" % server.server_port)
        result = page.evaluate(
            """suffix => new Promise((resolve,reject)=>{
          const w=new Worker('./test.mjs#manager'+suffix,{type:'module'})
          w.onerror=e=>reject(Error(e.message))
          w.onmessage=e=>{
            if(e.data.type==='async-text'){
              const rows=e.data.batch.items
              console.log(JSON.stringify(rows))
              e.ports[0].postMessage(Object.fromEntries(rows.map(row=>[row.id,row.text])))
            }
            if(typeof e.data==='string') resolve(e.data)
          }
          setTimeout(()=>reject(Error('timeout')),90000)
        })""",
            "-opfs" if args.opfs else "",
        )
        print(result)
        b.close()
        server.shutdown()
        assert result == "PASS"
