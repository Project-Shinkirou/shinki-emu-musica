"""Build the cooperative Musica synthetic host. Use an activated Emscripten SDK."""
import shutil
import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parent
kit = root.parent / "CoreKit" / "Source"
browser = kit / "SDK/shinki-emu-browser"
out = here / "out"
out.mkdir(exist_ok=True)
subprocess.run(["em++", "-std=c++17", "-fwasm-exceptions", "-O2",
    "-I"+str(kit/"FamilyApi/shinki-emu-abi/include"),str(browser/"session.cpp"),
    str(here/"host.cpp"),
    "--no-entry","-sMODULARIZE=1","-sEXPORT_ES6=1","-sEXPORT_NAME=createCore",
    "-sALLOW_MEMORY_GROWTH=1","-sSTACK_SIZE=8388608","-sINITIAL_MEMORY=100663296",
    "-sEXPORTED_RUNTIME_METHODS=FS,HEAPU8,UTF8ToString","-sASSERTIONS=0",
    "-sEXPORTED_FUNCTIONS=_malloc,_free,_shinki_musica_pcm,_shinki_emu_query",
    "-sFORCE_FILESYSTEM=1","-o","core.mjs"],cwd=out,check=True)
(out/"core.js").write_text((out/"core.mjs").read_text("utf8").replace("export default createCore;","")+"\n"+
    (browser/"bindings.js").read_text("utf8")+"\n"+(here/"audio.js").read_text("utf8"),"utf8")
shutil.copyfile(out/"core.wasm",out/"core_bg.wasm")
