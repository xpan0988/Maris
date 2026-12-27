"""Local Messages API for the isolated native CLI acceptance runner."""
import json
import uuid


def messages(handler, data):
    if handler.path.startswith('/v1/messages/count_tokens'):
        handler.send_response(200)
        handler.send_header('Content-Type', 'application/json')
        handler.end_headers()
        handler.wfile.write(b'{"input_tokens":1}')
        return
    uid = uuid.uuid4().hex
    turns = data['messages']
    start = max(i for i, m in enumerate(turns) if m['role'] == 'user'
                and 'tool_result' not in str(m['content']))
    prompt = str(turns[start]['content'])
    if 'Hold for cancellation' in prompt:
        (handler.server.work/'claude-waiting').touch()
        handler.connection.settimeout(25)
        handler.connection.recv(1)
        return
    results = [str(m['content']) for m in turns[start+1:] if m['role'] == 'user']
    n = len(results)
    print('Claude offline', prompt[-90:], n, results[-1][:260] if n else '', flush=True)

    def tool(name, **args):
        return dict(type='tool_use', id='toolu_'+uid, name=name, input=args)

    block = dict(type='text', text='OK')
    if 'Take over.' in prompt:
        if n < 2:
            block = tool('mcp__maris__read', source='S1', turn=n+1)
        elif n == 2 and 'sentinel' in results[0] and 'violet' in results[1]:
            block = tool('Bash', command='sh finish.sh')
        else:
            block['text'] = 'PASS' if 'TEST_OK' in results[-1] else 'FAILED'
    elif 'Seed:' in prompt and not n:
        block = tool('Bash', command='sh seed.sh')
    elif 'Next round:' in prompt:
        block = tool('Bash', command='sh check.sh') if not n else dict(
            type='text', text='PASS' if 'TEST_OK' in results[-1] else 'FAILED')
    use = block['type'] == 'tool_use'
    reason = 'tool_use' if use else 'end_turn'
    msg = dict(id='msg_'+uid, type='message', role='assistant', model=data['model'],
               content=[], stop_reason=None, stop_sequence=None, usage=dict(input_tokens=1, output_tokens=1))
    handler.send_response(200)
    if not data.get('stream'):
        handler.send_header('Content-Type', 'application/json')
        handler.end_headers()
        handler.wfile.write(json.dumps(dict(msg, content=[block], stop_reason=reason)).encode())
        return
    handler.send_header('Content-Type', 'text/event-stream')
    handler.end_headers()

    def event(kind, **fields):
        handler.wfile.write(f'event: {kind}\ndata: {json.dumps(dict(type=kind, **fields))}\n\n'.encode())

    event('message_start', message=msg)
    event('content_block_start', index=0, content_block=dict(block, input={}) if use else dict(type='text', text=''))
    event('content_block_delta', index=0, delta=dict(type='input_json_delta', partial_json=json.dumps(block['input']))
          if use else dict(type='text_delta', text=block['text']))
    event('content_block_stop', index=0)
    event('message_delta', delta=dict(stop_reason=reason, stop_sequence=None), usage=dict(output_tokens=1))
    event('message_stop')
