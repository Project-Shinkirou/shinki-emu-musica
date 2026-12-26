from pathlib import Path
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from playwright.sync_api import sync_playwright
import threading, subprocess, shutil
import argparse
import tempfile

parser = argparse.ArgumentParser(
    description="Link a local test producer and check Musica with a Manager loader in a private Worker."
)
parser.add_argument(
    "sdk", type=Path, help="CoreKit Source/SDK/shinki-emu-browser directory"
)
parser.add_argument("archive", type=Path, help="Test-only libshinki_emu_musica.a")
parser.add_argument("loader", type=Path, help="Manager candidate core-loader.js")
parser.add_argument("--opfs", action="store_true", help="Use OPFS instead of IndexedDB")
args = parser.parse_args()
root = args.sdk.resolve()
with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)
    shutil.copy(Path(__file__).with_name("plain_worker.mjs"), out / "test.mjs")
    subprocess.run(
        [
            "em++",
            "-std=c++17",
            "-I../../FamilyApi/shinki-emu-abi/include",
            "session.cpp",
            str(args.archive.resolve()),
            "-fwasm-exceptions",
            "--no-entry",
            "-sMODULARIZE",
            "-sEXPORT_NAME=createCore",
            "-sENVIRONMENT=worker",
            "-sALLOW_MEMORY_GROWTH=1",
            "-sSTACK_SIZE=8388608",
            "-sINITIAL_MEMORY=134217728",
            "-sEXPORTED_FUNCTIONS=_malloc,_free,_shinki_emu_query",
            "-sEXPORTED_RUNTIME_METHODS=UTF8ToString,HEAPU8",
            "-o",
            str(out / "core.js"),
        ],
        cwd=root,
        check=True,
    )
    (out / "module.mjs").write_bytes(
        b"\n".join(
            p.read_bytes()
            for p in (out / "core.js", root / "bindings.js", root / "portable.js")
        )
    )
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
          w.onmessage=e=>{if(typeof e.data==='string') resolve(e.data)}
          setTimeout(()=>reject(Error('timeout')),90000)
        })""",
            "-opfs" if args.opfs else "",
        )
        print(result)
        b.close()
        server.shutdown()
        assert result == "PASS"
