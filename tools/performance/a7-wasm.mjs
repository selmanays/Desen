// Replay the focused real native trace through the actual final shipping Wasm.
import { readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { strict as assert } from 'node:assert';
import { Engine } from '../../crates/desen-shell-web/web/engine.js';
import { WIRE_VERSION, decodeMessage, decodeOutput, encodeMessage } from '../../crates/desen-shell-web/web/wire.js';
const [wasmPath,tracePath,outputPath]=process.argv.slice(2);
assert(wasmPath&&tracePath&&outputPath,'a7-wasm.mjs <actual.wasm> <native-trace.json> <new-result.json>');
const [wasm,traceBytes]=await Promise.all([readFile(wasmPath),readFile(tracePath)]);
const trace=JSON.parse(traceBytes);const hash=b=>createHash('sha256').update(b).digest('hex');
assert.equal(trace.format,1);assert.equal(trace.wireVersion,WIRE_VERSION);assert.equal(trace.seed,7);
assert.deepEqual(trace.cases.map(c=>c.design),['font-image','media']);
const module=await WebAssembly.compile(wasm);const instance=await WebAssembly.instantiate(module,{});
const result={success:false,wasmSha256:hash(wasm),nativeTraceSha256:hash(traceBytes),wireVersion:WIRE_VERSION,cases:[],scope:trace.scope};
try {
  for(const c of trace.cases){
    const engine=new Engine(instance);let raw=null;const output=engine.output.bind(engine);
    engine.output=len=>{raw=engine.bytesAt(engine.x.desen_output_ptr(engine.handle),len).slice();return output(len);};
    let media=0;let retired=0;let painted=0;const issuedLeases=new Map();
    try {
      for(const [index,step] of c.steps.entries()){
        const context=`${c.design} step${index} ${step.stage}`;raw=null;
        if(typeof step.input==='string'){
          const bytes=Buffer.from(step.input,'hex');const message=decodeMessage(bytes);
          assert.deepEqual(Buffer.from(encodeMessage(message)),bytes,context+' exact input codec');
          if(message.type==='load')assert.equal(hash(message.archive),c.archiveSha256);
          const reply=engine.send(message);
          assert.notEqual(reply.type,'rejected',context);
          if(reply.diagnostics)assert.equal(reply.diagnostics.length,0,context);
          if(reply.type==='tick'&&reply.frame)painted++;
        }else{
          const m=step.input;assert.equal(m.operation,'media');const id=BigInt(m.id);const rgba=new Uint8Array(Buffer.from(m.rgba,'hex'));
          if(m.retired){
            // Public stale callbacks stop before ABI; do not call prior bytes a receipt.
            const staleLease=issuedLeases.get(id);assert.equal(typeof staleLease,'bigint',context+' previously issued actual lease');
            const stale=engine.media(id,staleLease,m.width,m.height,rgba);
            assert.deepEqual(stale,{type:'media',frame:null},context+' stale public lease');
            assert.equal(raw,null,context+' stale lease makes no ABI call');
            // Independently prove actual retired-ID rejection inside the real ABI.
            const ptr=engine.write(rgba);const len=engine.x.desen_media(engine.handle,Number(id&0xffffffffn),Number(id>>32n),m.width,m.height,ptr,rgba.length);
            const reply=engine.output(len);assert.deepEqual(reply,{type:'media',frame:null},context+' actual retired ID');retired++;
          }else{
            const lease=engine.mediaLeases.get(id);assert.equal(typeof lease,'bigint',context+' actual output-issued lease');
            issuedLeases.set(id,lease);
            const reply=engine.media(id,lease,m.width,m.height,rgba);assert.equal(reply.type,'media');assert(reply.frame,context+' actual admitted surface');media++;
          }
        }
        assert(raw,context+' actual ABI bytes');assert.equal(Buffer.from(raw).toString('hex'),step.output,context+' exact native wire');
        const decoded=decodeOutput(raw);assert.notEqual(decoded.type,'rejected',context);
        if(step.pixels!==null){const pixels=engine.pixels(step.pixels.width,step.pixels.height);assert(pixels,context+' full actual pixel buffer');assert.equal(hash(pixels),step.pixels.sha256,context+' exact full native pixels');}
      }
      if(c.design==='media'){assert.equal(media,2);assert.equal(retired,2);}else assert.equal(painted,3);
      result.cases.push({design:c.design,steps:c.steps.length,painted,admittedMediaFrames:media,retiredActualIDs:retired,completeWireAndPixelsEqual:true});
    }finally{engine.x.desen_destroy(engine.handle);}
  }
  result.success=true;
}finally{await writeFile(outputPath,JSON.stringify(result,null,2)+'\n',{flag:'wx'});}
