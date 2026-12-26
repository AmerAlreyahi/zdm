"""Collects the licences of everything that is inside of ZDM into one file, and refuses what doesn't go with MIT.

    python3 packaging/notices.py [file]     without a file it only checks
"""
import json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OURS = ('zdm-desktop', 'zdm-cli', 'zdm-server')
# MPL-2.0 asks that changes to its own files are published: ZDM changes none.
GOOD = {'MIT', 'MIT-0', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'BSD-1-Clause', '0BSD', 'ISC', 'Zlib', 'BSL-1.0',
        'Unicode-3.0', 'Unlicense', 'CC0-1.0', 'MPL-2.0', 'CDLA-Permissive-2.0'}
FILES = re.compile(r'(licen[cs]e|copying|notice|copyright|unlicense)', re.I)


def allowed(licence):
    """`A OR B` needs one of them, `A AND B` both. An old `/` means OR."""
    words = re.findall(r'[()]|[\w.+-]+', re.sub(r'\s+WITH\s+[\w.-]+', '', licence.replace('/', ' OR ')))
    asks = ' '.join(w.lower() if w in ('OR', 'AND') else w if w in '()' else str(w in GOOD) for w in words)
    return bool(words) and eval(asks, {'__builtins__': {}})


def parts():
    """What is built in on any system. Not what is only used for building or testing."""
    told = subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked'], cwd=ROOT, capture_output=True, check=True)
    told = json.loads(told.stdout)
    packages = {p['id']: p for p in told['packages']}
    needs = {n['id']: [d['pkg'] for d in n['deps'] if any(k['kind'] is None for k in d['dep_kinds'])] for n in told['resolve']['nodes']}
    left, seen = [i for i, p in packages.items() if p['name'] in OURS and not p['source']], set()
    while left:
        one = left.pop()
        if one not in seen:
            seen.add(one)
            left += needs[one]
    return sorted((packages[i] for i in seen), key=lambda p: (p['name'], p['version']))


def texts(package):
    folder = pathlib.Path(package['manifest_path']).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and FILES.search(f.name) and f.suffix not in ('.rs', '.toml', '.json'))
    return [f.read_text('utf-8', 'replace').replace('\r\n', '\n').strip() for f in files]


def main():
    all_ = [p for p in parts() if p['source'] or 'vendor' in pathlib.Path(p['manifest_path']).parts]
    bad = [f"{p['name']} {p['version']}: {p['license']}" for p in all_ if not allowed(p['license'] or '')]
    if bad:
        sys.exit('These don\'t go with MIT, or say nothing:\n' + '\n'.join(bad))
    by_text, without = {}, []
    for p in all_:
        found = texts(p)
        for text in found:
            by_text.setdefault(text, []).append(p)
        if not found:
            without.append(p)
    out = ['Zero Download Manager is made with the work of many others. These are their licences.\n']
    line = '=' * 80
    for text, some in sorted(by_text.items(), key=lambda x: (x[1][0]['name'], x[0])):
        out.append(f"{line}\n{', '.join(p['name'] + ' ' + p['version'] for p in some)}\n{line}\n\n{text}\n")
    if without:
        out.append(f'{line}\nThese name their licence without its text\n{line}\n')
        for p in without:
            by = re.sub(r'\s*<[^>]*>', '', ', '.join(p['authors'])) or 'its authors'
            out.append(f"{p['name']} {p['version']}: {p['license']}. Copyright (c) {by}. {p['repository'] or ''}")
        mit = (ROOT / 'LICENSE').read_text('utf-8')
        out.append('\nThe text of MIT for them. The other texts stand above.\n\n' + mit[mit.index('Permission is hereby'):].strip() + '\n')
    mozilla = [p for p in all_ if 'MPL' in p['license'] and ' OR ' not in p['license'].replace('/', ' OR ')]
    if mozilla:
        out.append(f'{line}\nUnder the Mozilla Public License 2.0, used unchanged. Their source\n{line}\n')
        out += [f"{p['name']} {p['version']}: https://crates.io/crates/{p['name']}/{p['version']}" for p in mozilla]
    for font in sorted((ROOT / 'design/fonts').glob('OFL-*.txt')):
        out.append(f"\n{line}\nFont: {font.stem[4:]}\n{line}\n\n{font.read_text('utf-8').strip()}\n")
    words = '\n'.join(out)
    print(f'{len(all_)} parts, {len(by_text)} texts, {len(without)} without one, {len(words) // 1000} KB')
    if len(sys.argv) > 1:
        file = pathlib.Path(sys.argv[1])
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(words, 'utf-8', newline='\n')


if __name__ == '__main__':
    assert allowed('MIT OR GPL-3.0') and allowed('(MIT OR Apache-2.0) AND Unicode-3.0') and allowed('Apache-2.0 WITH LLVM-exception')
    assert not allowed('GPL-3.0') and not allowed('MIT AND LGPL-2.1') and not allowed('')
    main()
