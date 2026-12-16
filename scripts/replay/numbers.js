// SPDX-License-Identifier: Apache-2.0
const c=require("crypto");const f=new Float64Array(4096),g=new Float32Array(4096);let s=0;
for(let r=0;r<300;r++)for(let i=0;i<4096;i++){f[i]=Math.sin(i*r)/((i%7)-3)+(i%11==0?0/0:0)-(i%13==0?Infinity*0:0);g[i]=f[i]*1.1;if(f[i]===f[i])s+=Math.fround(g[i])%3}
const nans=new BigUint64Array(f.buffer);
console.log(c.createHash("sha256").update(new Uint8Array(f.buffer)).digest("hex"),c.createHash("sha256").update(new Uint8Array(g.buffer)).digest("hex"),s,nans[0].toString(16),Date.now(),Math.random());
let n=6,o=[];for(let i=0;i<6;i++)c.pbkdf2("p","s"+i,20000,32,"sha256",(e,k)=>{o.push(i+k.toString("hex").slice(0,6));if(!--n)console.log(o.join())});
