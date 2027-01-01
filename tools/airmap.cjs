// Union official township boundaries into seven AQI zones on a subpixel grid,
// trace the dissolved outlines, and simplify for native D2D. No runtime GIS load.
const fs=require('fs');const data=JSON.parse(fs.readFileSync('.build/towns.json','utf8'));
const groups=[['臺北市','新北市','基隆市','桃園市'],['新竹市','新竹縣','苗栗縣'],['臺中市','彰化縣','南投縣'],['雲林縣','嘉義市','嘉義縣','臺南市'],['高雄市','屏東縣'],['宜蘭縣'],['花蓮縣','臺東縣']];
const S=3,W=600,H=1000,grid=new Uint8Array(W*H);
const project=([x,y])=>[(35+(x-119.9)*69)*S,(57+(25.35-y)*76)*S];
for(const f of data.features){
 const region=groups.findIndex(g=>g.includes(f.properties.COUNTYNAME.replace('台','臺')))+1;if(!region)continue;
 for(const poly of f.geometry.type==='Polygon'?[f.geometry.coordinates]:f.geometry.coordinates){
  const rings=poly.map(r=>r.map(project));const main=rings[0];if(!main?.length)continue;
  const min=Math.max(0,Math.floor(Math.min(...main.map(p=>p[1])))),max=Math.min(H-1,Math.ceil(Math.max(...main.map(p=>p[1]))));
  for(let y=min;y<=max;y++){const hits=[];const yy=y+0.5;
   for(const ring of rings)for(let k=1;k<ring.length;k++){const a=ring[k-1],b=ring[k];if((a[1]>yy)!==(b[1]>yy))hits.push(a[0]+(b[0]-a[0])*(yy-a[1])/(b[1]-a[1]));}
   hits.sort((a,b)=>a-b);
   for(let j=1;j<hits.length;j+=2){const left=Math.max(0,Math.ceil(hits[j-1]-0.5)),right=Math.min(W-1,Math.floor(hits[j]-0.5));for(let x=left;x<=right;x++)grid[y*W+x]=region;}
  }
 }
}
// Close only narrow subpixel gaps left between adjacent source polygons.
const copy=grid.slice();for(let y=1;y<H-1;y++)for(let x=1;x<W-1;x++){const i=y*W+x;if(copy[i])continue;const n=[copy[i-1],copy[i+1],copy[i-W],copy[i+W]];const non=n.filter(Boolean);if(non.length>=3){grid[i]=non.reduce((a,b)=>non.filter(v=>v===a).length>=non.filter(v=>v===b).length?a:b);}}
const V=W+1;let zones=[];
function area(p){let a=0;for(let i=0;i<p.length;i++){const j=(i+1)%p.length;a+=p[i][0]*p[j][1]-p[j][0]*p[i][1]}return Math.abs(a/2)}
function simplify(p){let list=[];for(let i=0;i<p.length;i++){const a=p[(i+p.length-1)%p.length],b=p[i],c=p[(i+1)%p.length];if((b[0]-a[0])*(c[1]-b[1])!==(b[1]-a[1])*(c[0]-b[0]))list.push(b)}let result=[];for(const b of list){let a=result.at(-1);if(!a||Math.hypot(a[0]-b[0],a[1]-b[1])>=0.9*S)result.push(b)}return result.length>=3?result:list}
for(let r=1;r<=7;r++){
 const links=new Map();const add=(a,b)=>{if(!links.has(a))links.set(a,[]);links.get(a).push(b);};
 for(let y=0;y<H;y++)for(let x=0;x<W;x++){let i=y*W+x;if(grid[i]!==r)continue;const a=y*V+x,b=a+1,c=a+V,d=c+1;
  if(y===0||grid[i-W]!==r)add(a,b);if(x===W-1||grid[i+1]!==r)add(b,d);if(y===H-1||grid[i+W]!==r)add(d,c);if(x===0||grid[i-1]!==r)add(c,a);}
 let rings=[];while(links.size){let start=links.keys().next().value,a=start,poly=[];let good=false;while(links.has(a)){poly.push([a%V,Math.floor(a/V)]);let next=links.get(a),b=next.pop();if(!next.length)links.delete(a);a=b;if(a===start){good=true;break;}}if(good&&poly.length>=3&&area(poly)>=2*S*S){let q=simplify(poly);if(q.length>=3)rings.push(q.map(([x,y])=>[x/S,y/S]));}}
 console.log('zone',r,'dissolved outlines',rings.length);zones.push(rings);
}
let body='// Simplified union of official NLSC 2025 township boundaries, by AQI zone.\n// https://data.gov.tw/dataset/7441\npub const REGIONS: &[&[&[(f32,f32)]]] = &[\n';for(const rings of zones){body+='&[\n'+rings.map(p=>'&['+p.map(([x,y])=>'('+x.toFixed(1)+','+y.toFixed(1)+')').join(',')+'],').join('\n')+'\n],\n'}fs.writeFileSync('src/airmap.rs',body+'];\n');