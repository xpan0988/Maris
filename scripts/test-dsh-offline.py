"""No-quota native acceptance. Usage: python3 scripts/test-dsh-offline.py /absolute/path/to/dsh"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'src-tauri/Cargo.toml'
TEST = 'room_control::runtime_pair_tests::dsh_offline::offline_native_handoff'


class Responses(BaseHTTPRequestHandler):
    """Only the model boundary is scripted. Codex owns tool calls and persistence."""
    def do_POST(self):
        raw = self.rfile.read(int(self.headers['Content-Length']))
        if self.headers.get('Content-Encoding') == 'zstd':
            raw = subprocess.check_output(['zstd', '-dc'], input=raw)
        data = json.loads(raw)
        if self.path.startswith('/v1/messages'):
            from claude_offline import messages
            return messages(self, data)
        items = data['input']
        user = max(i for i, item in enumerate(items) if item.get('role') == 'user')
        prompt = json.dumps(items[user])
        results = [i for i in items[user+1:] if i['type'] == 'function_call_output']
        n = len(results)
        tools = [t.get('name') for t in data['tools']]
        print('Codex model fixture', tools if not n else str(results[-1])[:360], flush=True)
        uid = uuid.uuid4().hex
        def tool(name, **args):
            return dict(type='function_call', name=name, arguments=json.dumps(args), call_id='c_'+uid, id='fc_'+uid)
        def shell(command):
            return tool('exec_command', cmd=command)
        def text(message):
            return dict(type='message', role='assistant', id='msg_'+uid, status='completed',
                        content=[dict(type='output_text', text=message, annotations=[])])
        item = text("OK")
        if 'Take over.' in prompt:
            if n < 2:
                item = tool('read', source='S1', turn=n+1) if 'mcp__maris' in tools else tool('mcp__maris__read', source='S1', turn=n+1)
                if 'mcp__maris' in tools: item['namespace'] = 'mcp__maris'
            elif n == 2 and 'sentinel' in str(results[0]) and 'violet' in str(results[1]):
                item = shell('sh finish.sh')
            else:
                item = text('PASS' if 'TEST_OK' in str(results[-1]) else 'FAILED')
        elif 'Seed:' in prompt and not n:
            item = shell('sh seed.sh')
        elif 'Next round:' in prompt:
            item = shell('sh check.sh') if not n else text('PASS' if 'TEST_OK' in str(results[-1]) else 'FAILED')
        response = dict(id='resp_'+uid, status='completed', output=[item])
        events = [('response.created', dict(response=dict(id=response['id'],status='in_progress'))),
                  ('response.output_item.added',dict(output_index=0,item=item)),
                  ('response.output_item.done',dict(output_index=0,item=item)),
                  ('response.completed',dict(response=response))]
        self.send_response(200)
        self.send_header('Content-Type','text/event-stream')
        self.end_headers()
        for event, fields in events:
            self.wfile.write(('event: '+event+'\ndata: '+json.dumps(dict(type=event,**fields))+'\n\n').encode())


def main():
    dsh = Path(sys.argv[1]).absolute()
    codex = shutil.which('codex')
    claude = shutil.which('claude')
    if not dsh.is_file() or not codex or not claude:
        raise SystemExit('Expected DSH path and installed codex and claude on PATH.')
    if sys.platform != 'darwin':
        raise SystemExit('This runner requires macOS sandbox-exec for outbound isolation.')
    cargo = ['cargo', 'build', '--offline', '--manifest-path', str(MANIFEST), '--bin', 'pastey']
    subprocess.run(cargo,check=True)
    cargo[1]='test'
    out = subprocess.check_output(cargo+['--no-run','--message-format=json-render-diagnostics'],text=True)
    exe = next(a['executable'] for a in map(json.loads,out.splitlines())
               if a.get('executable') and a.get('profile',{}).get('test'))
    with tempfile.TemporaryDirectory(prefix='maris-offline-') as temp, ThreadingHTTPServer(('127.0.0.1',0),Responses) as server:
        threading.Thread(target=server.serve_forever,daemon=True).start()
        root = Path(temp).resolve()
        work = root / 'project'
        work.mkdir()
        server.work = work
        (work/'seed.sh').write_text('for f in a.txt b.txt; do echo "sentinel pending" > "$f"; done\n')
        (work/'finish.sh').write_text('set -e\nfor f in a.txt b.txt; do grep -qx "sentinel pending" "$f"; echo "sentinel violet" > "$f"; done\nsh check.sh\n')
        (work/'check.sh').write_text('set -e\nfor f in a.txt b.txt; do grep -qx "sentinel violet" "$f"; done\necho TEST_OK\n')
        home = root/'codex'
        home.mkdir()
        (home/'config.toml').write_text(f'''model = "gpt-5.4"
model_provider = "fixture"
sandbox_mode = "workspace-write"
approval_policy = "never"
[model_providers.fixture]
name = "Offline fixture"
base_url = "http://127.0.0.1:{server.server_port}/v1"
wire_api = "responses"
[projects."{work}"]
trust_level = "trusted"
''')
        (root/'offline.yml').write_text("- insert:\n    - id: offline-model\n      name: './offline.mjs'\n")
        shutil.copyfile(ROOT/'scripts/dsh-offline.mjs',root/'offline.mjs')
        wrapper = root/'dsh'
        wrapper.write_text('''#!/bin/sh
if [ "$1" = acp ]; then
  shift
  exec "$OFFLINE_DSH" acp --patch "$HOME/offline.yml" "$@" 2>>"$HOME/dsh.log"
fi
exec "$OFFLINE_DSH" "$@"
''')
        wrapper.chmod(0o700)
        config = root/'claude-config'
        config.mkdir()
        (config/'settings.json').write_text(json.dumps({'permissions': {'allow': [
            'Bash(sh seed.sh)', 'Bash(sh finish.sh)', 'Bash(sh check.sh)']}}))
        launcher = root/'claude'
        launcher.write_text('#!/bin/sh\nexec /usr/bin/sandbox-exec -p "$OFFLINE_POLICY" "$OFFLINE_CLAUDE" "$@"\n')
        launcher.chmod(0o700)
        env = dict(OFFLINE_CLAUDE=claude, CLAUDE_CONFIG_DIR=str(config), ANTHROPIC_API_KEY='offline-test',
                   ANTHROPIC_BASE_URL=f'http://127.0.0.1:{server.server_port}',
                   CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC='1',PATH=str(root)+os.pathsep+os.environ['PATH'],HOME=str(root),LANG='en_US.UTF-8',TMPDIR=str(root),
                   CODEX_HOME=str(home),DSH_HOME=str(root/'dsh-home'),MARIS_TEST_CODEX=codex,
                   MARIS_TEST_DSH=str(wrapper),OFFLINE_DSH=str(dsh),MARIS_TEST_FOLDER=str(work),
                   MARIS_OFFLINE_TEST='isolated')
        env["OFFLINE_POLICY"] = '(version 1)(allow default)(deny network-outbound)(allow network-outbound (remote ip "localhost:*") (remote unix-socket))'
        for cli in (codex, wrapper, launcher):
            print(subprocess.check_output([cli, '--version'], env=env, cwd=root,
                                          timeout=20, text=True).strip(), flush=True)
        listed = subprocess.check_output([exe, '--ignored', '--exact', TEST, '--list'],
                                         env=env, cwd=root, text=True)
        if TEST + ': test' not in listed:
            raise SystemExit('Offline acceptance test missing from test binary.')
        result = subprocess.run([exe,'--ignored','--exact',TEST,'--nocapture'],env=env,cwd=root,timeout=420)
        if result.returncode and (root/'dsh.log').exists():
            print((root/'dsh.log').read_text()[-2500:])
        sys.exit(result.returncode)


if __name__ == '__main__':
    main()
