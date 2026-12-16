// Drives a headless Firefox (WebDriver BiDi): console, frame rate, capture. Started by run.sh.
import fs from 'fs';
const [,, port, url, out, secs='8', keys=''] = process.argv;
const ws = new WebSocket(`ws://127.0.0.1:${port}/session`);
await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});
let id=0; const wait=new Map();
ws.onmessage=e=>{const m=JSON.parse(e.data); if(m.id){const [r,j]=wait.get(m.id); m.type==='error'?j(new Error(m.message)):r(m.result)} else if(m.method==='log.entryAdded') console.log(`[${m.params.level}]`, (m.params.text||'').replace(/%c|color: [^;]*;?|background: [^;]*;?|font-[^;]*;?/g,'').slice(0,900));};
const send=(method,params={})=>new Promise((r,j)=>{wait.set(++id,[r,j]);ws.send(JSON.stringify({id,method,params}))});
const sleep=s=>new Promise(r=>setTimeout(r,s*1000));
await send('session.new',{capabilities:{}});
await send('session.subscribe',{events:['log.entryAdded']});
const {contexts}=await send('browsingContext.getTree'); const context=contexts[0].context;
await send('browsingContext.setViewport',{context,viewport:{width:1280,height:720}});
await send('browsingContext.navigate',{context,url,wait:'complete'}).catch(e=>console.log('nav',e.message));
await sleep(+secs);
if(keys){ // click, then hold keys 1.5 s
  await send('input.performActions',{context,actions:[{type:'pointer',id:'m',actions:[{type:'pointerMove',x:640,y:360},{type:'pointerDown',button:0},{type:'pointerUp',button:0}]}]});
  await sleep(.5);
  await send('input.performActions',{context,actions:[{type:'key',id:'k',actions:[...[...keys].map(value=>({type:'keyDown',value})),{type:'pause',duration:1500},...[...keys].map(value=>({type:'keyUp',value}))]}]});
  await sleep(.3);
}
const ev=async e=>(await send('script.evaluate',{expression:e,target:{context},awaitPromise:true})).result?.value;
console.log('url', await ev('location.href'), 'gpu', await ev('String(!!navigator.gpu)'), 'fps', await ev('new Promise(r=>{let n=0,t=performance.now();const f=()=>{n++;performance.now()-t>2000?r((n/2).toFixed(1)):requestAnimationFrame(f)};f()})'));
const shot=await send('browsingContext.captureScreenshot',{context}); fs.writeFileSync(out,Buffer.from(shot.data,'base64'));
await send('session.end').catch(()=>{}); process.exit(0);
