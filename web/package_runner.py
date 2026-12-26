"""Prepare input for CoreKit stage_web.py using the Manager packager."""
import argparse
import sys
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("manager", type=Path)
parser.add_argument("output", type=Path)
args = parser.parse_args()
sys.path.insert(0, str(args.manager.resolve() / "Platforms/Web"))
from web import package_core

here = Path(__file__).resolve().parent
args.output.mkdir(parents=True, exist_ok=True)
package_core(here.parent, here / "web.json", here / "out", args.output, "")
