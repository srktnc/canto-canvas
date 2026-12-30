// Run with a local Playwright installation and a Chromium headless shell.
const assert = require('node:assert/strict');
const {chromium, webkit, firefox} = require('playwright');
const mode = process.argv[3] || 'software';
assert(['software','chrome','webkit','firefox'].includes(mode));
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const root = path.resolve(process.argv[2] || 'target/orbit-web');
const mime = new Map([['/', 'text/html'], ['/portable.js','text/javascript'], ['/portable_bg.wasm','application/wasm']]);
const server = http.createServer((req,res)=>{
  if (!mime.has(req.url)) {res.writeHead(404);res.end();return;}
  res.writeHead(200,{'Content-Type':mime.get(req.url)});
  fs.createReadStream(path.join(root,req.url==='/'?'index.html':req.url.slice(1))).pipe(res);
});
server.listen(0,'127.0.0.1',async()=>{
  let browser;
  try {
    const engine = ({webkit,firefox})[mode] || chromium;
    browser=await engine.launch({headless:true, ...(mode==='chrome'?{channel:'chrome'}:{}),args:mode==='software'?['--enable-unsafe-webgpu','--use-angle=swiftshader','--use-webgpu-adapter=swiftshader','--enable-unsafe-swiftshader']:[]});
    const page=await browser.newPage({viewport:{width:900,height:620}});
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto('http://127.0.0.1:'+server.address().port);
    const canvas=page.locator('canvas');
    await canvas.focus();
    const expectCount=async n=>page.waitForFunction(value=>document.querySelector('output')?.textContent===String(value), n,{timeout:6000});
    await page.waitForFunction(()=>document.querySelector('canvas')?.getContext('webgpu')?.getConfiguration()?.device, null,{timeout:15000});
    const info=await page.evaluate(()=>{
      const device=document.querySelector("canvas").getContext("webgpu").getConfiguration().device;
      const a=device.adapterInfo;
      return a && {vendor:a.vendor,architecture:a.architecture,description:a.description,fallback:a.isFallbackAdapter};
    });
    console.log(mode,info);
    if(mode==='chrome') {
      assert(info && info.fallback===false && !/swiftshader|llvmpipe/i.test(JSON.stringify(info)), 'hardware adapter unconfirmed');
    }
    const before=await canvas.screenshot();
    await page.keyboard.press('ArrowRight');
    await expectCount(1);
    await page.mouse.click(505,446);
    await expectCount(2);
    await page.setViewportSize({width:440,height:600});
    await page.waitForFunction(()=>document.querySelector('canvas').width===440,null,{timeout:5000});
    await page.keyboard.press('ArrowLeft');
    await expectCount(1);
    await page.setViewportSize({width:900,height:620});
    await page.waitForFunction(()=>document.querySelector('canvas').width===900,null,{timeout:5000});
    const after=await canvas.screenshot();
    assert(!before.equals(after));
    assert.deepEqual(errors,[]);
    console.log('WebGPU counter 0 → 1 → 2 → 1, resize 900 → 440 → 900');
  } catch(e){console.error(e);process.exitCode=1}
  finally{if(browser)await browser.close();server.close()}
});
