// Test-only scripted model chunks at DSH's native llm/stream seam. Never
// delegate to a provider. The real harness still owns tools and Sessions.
import { existsSync, writeFileSync } from 'node:fs'
export const name = 'offline-model'
export const inject = ['llm']
export function apply(ctx) {
  let step = 0
  ctx.on('agent/created', ({agent}) => {
    if (existsSync('queue-input')) {
      agent.inbox.append('next-turn', {
        id: 'queued-test-message', role: 'user', source: {kind: 'user'},
        content: [{type: 'text', text: 'Pending input'}]
      })
    }
  }, true)
  ctx.on('llm/stream', async function* ({messages,signal}) {
    const prompt = JSON.stringify(messages.findLast(m => m.source?.kind === 'user'))
    const results = messages.filter(m => m.role === 'tool')
    if (existsSync('queue-input')) writeFileSync('unexpected-prompt','yes')
    const n = step++
    console.error('DSH offline', n, prompt?.slice(-110),JSON.stringify(results.at(-1))?.slice(0,420))
    if (prompt.includes('Disconnect fixture')) {
      // Let DSH flush step/start before simulating a mid-generation crash.
      await new Promise(resolve => setTimeout(resolve, 600))
      process.exit(11)
    }
    if (prompt.includes('Stop fixture')) {
      writeFileSync('waiting','yes')
      await new Promise(resolve => signal.addEventListener('abort',resolve,{once:true}))
      return
    }
    const tool = (name,args) => ({type:'tool-call',id:'call-'+n,name,arguments:JSON.stringify(args)})
    const bash = command => tool('bash',{command,description:'Test the two fixture modules'})
    let block = {type:'text',text:'OK'}
    if (prompt.includes('Take over.')) {
      if (n<2) block = tool('mcp__maris__read',{source:'S1',turn:n+1})
      else if (n===2 && JSON.stringify(results).includes('sentinel') && JSON.stringify(results).includes('violet'))
        block = bash('sh finish.sh')
      else block.text = JSON.stringify(results.at(-1))?.includes('TEST_OK') ? 'PASS' : 'FAILED'
    } else if (n===0 && prompt.includes('Seed:')) block = bash('sh seed.sh')
    else if (prompt.includes('Next round:')) block = n===0 ? bash('sh check.sh') :
      {type:'text',text:JSON.stringify(results.at(-1))?.includes('TEST_OK') ? 'PASS' : 'FAILED'}
    yield {type:'block-start',index:0,blockType:block.type}
    yield block.type==='text' ? {type:'text-delta',index:0,text:block.text} :
      {type:'tool-call-delta',index:0,id:block.id,name:block.name,argumentsDelta:block.arguments}
    yield {type:'block-end',index:0,block}
    yield {type:'finish',reason:{kind:block.type==='text'?'stop':'tool-calls'}}
  })
}
