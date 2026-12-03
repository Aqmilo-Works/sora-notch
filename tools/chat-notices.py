"""Writes THIRD-PARTY-NOTICES.md for a build that carries the chat helpers: the project's own notices, then the full
license text of everything packed into sora-wa.exe, sora-tg.exe and tdjson.dll. Run again after a dependency changes.
Usage: python tools/chat-notices.py <output file>   (needs Go, and the TDLib build folder of telegram/build-tdlib.sh)"""
import os, pathlib, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
local = pathlib.Path(os.environ['LOCALAPPDATA'])
go = str(local / 'Programs/go/bin/go.exe')
go = go if os.path.exists(go) else 'go'
td = local / 'sora-build/td'


def run(args, cwd):
    return subprocess.run(args, cwd=cwd, check=True, capture_output=True, text=True, encoding='utf-8').stdout


def section(title, file):
    return f'\n## {title}\n\n```text\n{pathlib.Path(file).read_text(encoding="utf-8", errors="replace").strip()}\n```\n'


modules = set()
for helper in ('whatsapp', 'telegram'):
    if (root / helper / 'go.mod').is_file():
        listed = run([go, 'list', '-deps', '-f', '{{with .Module}}{{if not .Main}}{{.Path}}|{{.Version}}|{{.Dir}}{{end}}{{end}}', '.'], root / helper)
        modules.update(line for line in listed.splitlines() if line)

out = (root / 'THIRD-PARTY-NOTICES.md').read_text(encoding='utf-8').rstrip() + '\n'
out += ('\n# Chat helpers\n\nsora-wa.exe (source in whatsapp/) contains go.mau.fi/libsignal and is therefore distributed under the GNU GPL '
        'version 3 or later. MPL-2.0 modules are used unmodified; their source is at the module path and version named '
        'below. sora-tg.exe loads tdjson.dll (TDLib, with OpenSSL and zlib linked in).\n')
out += section('Go standard library and runtime', pathlib.Path(run([go, 'env', 'GOROOT'], root).strip()) / 'LICENSE')
for line in sorted(modules):
    path, version, folder = line.split('|')
    found = sorted(f for f in pathlib.Path(folder).iterdir() if f.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE')))
    if not found:
        sys.exit(f'No license file for {path}')
    for f in found:
        out += section(f'{path} {version} ({f.name})', f)
out += section(f'TDLib, commit {run(["git", "rev-parse", "HEAD"], td).strip()}', td / 'LICENSE_1_0.txt')
for name in ('openssl', 'zlib'):
    out += section(name, td / 'vcpkg/installed/x64-windows-static/share' / name / 'copyright')
pathlib.Path(sys.argv[1]).write_text(out, encoding='utf-8', newline='\n')
print(f'{sys.argv[1]}: {len(modules)} Go modules, TDLib, OpenSSL, zlib')
