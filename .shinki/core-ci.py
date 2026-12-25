"""Build the tested cdylib and leave staging to CoreKit."""
import argparse
import os
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--target", required=True)
parser.add_argument("--mode", choices=("standalone", "signed-input"), required=True)
parser.add_argument("--out", required=True, type=Path)
args = parser.parse_args()
# Keep the workspace and Web builds on the reviewed checkout.
kit = Path("../CoreKit")
checkout = Path("../corekit")
if checkout.is_dir():
    if not kit.exists():
        kit.symlink_to("corekit", target_is_directory=True)
    if not kit.samefile(checkout):
        parser.error("CoreKit sibling does not match the workflow checkout")
target = args.target
ios = "-apple-ios" in target
android = target.endswith("-linux-android")
if ios != (args.mode == "signed-input"):
    parser.error("iOS requires a signed input; OpenHarmony uses first-party-ohos.yml")
library = "shinki-emu-core-shinki-emu-musica"
os.environ["CARGO_INCREMENTAL"] = "0"
if target.endswith("-apple-darwin"):
    os.environ["MACOSX_DEPLOYMENT_TARGET"] = "13.0"
if not (ios or android):
    subprocess.run(['cargo', 'test', '--locked', '-p', 'shinki-emu-musica', '--lib', '--target', target, 'paz::tests::'], check=True)
    subprocess.run(['cargo', 'test', '--locked', '-p', 'shinki-emu-musica', '--lib', '--target', target, 'query_has_one_native_table_and_rejects_other_versions'], check=True)
    subprocess.run(['cargo', 'test', '--locked', '-p', 'shinki-emu-musica', '--test', 'patch_transform', '--target', target], check=True)
    subprocess.run(['cargo', 'test', '--locked', '-p', 'shinki-emu-musica-cli', '--target', target], check=True)
args.out.mkdir(parents=True, exist_ok=True)
command = ["cargo", "build", "--locked", "--release", "--lib", "-p", library,
           "--target", target, "--message-format=json-render-diagnostics"]
if ios:
    command[1] = "rustc"
    command.extend(["--crate-type", "cdylib", "--", "-C",
                    "link-arg=-Wl,-install_name,@rpath/shinki.emu.musica.framework/shinki.emu.musica"])
with (args.out / "cargo.jsonl").open("wb") as output:
    subprocess.run(command, stdout=output, check=True)
