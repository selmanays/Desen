import test from 'node:test';
import { deepStrictEqual, strictEqual, doesNotThrow } from 'node:assert/strict';
import { encodeMessage, decodeMessage, encodeOutput, decodeOutput } from '../wire.js';

test('typed semantics diff retains relations, custom labels, live task order and protected scrub', () => {
  const node = { id:'screens/access#control', parent:null,index:0,role:'slider',name:'Real name',
    description:'Actual description',value:null,states:[['value-now','2'],['level','3'],['language','en']],
    relations:[['controls',['screens/access#panel']]],actions:['increment','invoke','scroll-into-view'],
    customActions:[{name:'archive',label:'Archive selected note'}],
    nameFromRelation:false,descriptionFromRelation:true,bounds:{x:1,y:2,width:30,height:40},
    live:{politeness:'polite',atomic:true,busy:false},protected:true };
  const semantics={add:[node],update:[],remove:['retired-generation'],focus:null,
    announcements:[{text:'First',politeness:'polite'},{text:'Second',politeness:'assertive'}]};
  const output={type:'tick',frame:null,requests:[],inputs:[],schedule:{due:null,vsync:false},diagnostics:[],semantics};
  deepStrictEqual(decodeOutput(encodeOutput(output)),output,'real output codec must retain the whole diff');
  const malicious={...output,semantics:{...semantics,add:[{...node,value:'must not cross'}]}};
  strictEqual(decodeOutput(encodeOutput(malicious)).semantics.add[0].value,null);
});

test('platform cursor uses its own strict input identity without an Assist focus action', () => {
  for (const node of ['screens/access#control',null]) {
    const input={type:'input',t:7,id:71n,input:{type:'assist-cursor',node}};
    let encoded;
    doesNotThrow(() => { encoded = encodeMessage(input); }, 'typed AT cursor input must be admitted by the public codec');
    deepStrictEqual(decodeMessage(encoded),input);
  }
});
