// Build an original contemporary and historical wardrobe on five adult actors.
// Run from any working directory with Node and the AGE CLI. No downloads.
import fs from 'node:fs';
import {resolve,join,basename} from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
const [exe,output,mode]=process.argv.slice(2);
if(!output)throw Error('node age-cast.mjs <age-asset> <new-output> [quick]');
const root=resolve(output),at=n=>join(root,n);
fs.mkdirSync(root);
const app=at(basename(exe));
fs.copyFileSync(exe,app);
const source=fileURLToPath(new URL('../../crates/autographics-prototype/examples/asset3d/human_identity.age3d.at',import.meta.url));
function age(...args){
  return JSON.parse(execFileSync(app,args,{cwd:root,maxBuffer:16<<20,encoding:'utf8',windowsHide:true}));
}
const read=n=>JSON.parse(fs.readFileSync(at(n),'utf8'));
const save=(name,v)=>fs.writeFileSync(at(name),JSON.stringify(v,null,2),{flag:'wx'});
const size=n=>fs.statSync(at(n)).size;
const sha=n=>createHash('sha256').update(fs.readFileSync(at(n))).digest('hex');
function atom(name,v){
  save(name+'.json',v);
  age('convert',name+'.json',name+'.age3d.at');
  return name+'.age3d.at';
}
const captures={};
function check(file,group,base){
  console.log('Render',group);
  const report=age('check',file,group,'--ssaa','2',...(base?['--baseline',base]:[]));
  assert(report.passed);
  captures[group]=report.shots.length;
  return report;
}
age('convert',source,'source.json');
const template=read('source.json');
const X=[1,0,0],Y=[0,1,0],Z=[0,0,1];
function standing(i,robe){
  const tracks=[];
  const key=(bone,axis,value,translation=false)=>tracks.push({bone,axis,kind:translation?'translate_keys':'keyframes',keys:[[0,value],[3.6,value]]});
  const wave=(bone,axis,amplitude)=>tracks.push({bone,axis,amplitude,cycles:1});
  const tilt=[1,-1,1,-1,-1][i];
  key('pelvis',X,0.4);
  key('pelvis',Y,[-3,2,0,-2,2][i]);
  key('pelvis',X,tilt*(robe?0.008:0.018),true);
  key('pelvis',Y,robe?-0.001:-0.004,true);
  key('spine',Z,tilt*(robe?0.5:1.4));
  key('chest',Y,[4,0,-3,3,-5][i]);
  wave('chest',X,0.65);
  key('head',Z,[-2.3,1.6,-1.3,1.9,2.3][i]);
  key('head',Y,[6,1,5,-4,-6][i]);
  key('head',X,[2.7,2.1,2.5,3.1,1.9][i]);
  wave('head',Y,1.8);
  for(const sign of [1,-1]){
    const b=sign>0?'left_':'right_';
    const near=tilt===sign;
    key(b+'clavicle',Z,-sign*(near?3:2));
    key(b+'upper_arm',X,near?7:4);
    key(b+'upper_arm',Z,-sign*(robe?(near?71:70):(near?79:76)));
    key(b+'forearm',Y,-sign*(near?17:11));
    key(b+'forearm',Z,-sign*(near?4:6));
    key(b+'hand',X,sign*(near?13:20));
    for(const [j,d] of ['index','middle','ring','little'].entries()){
      key(b+d+'_proximal',Z,-sign*(8+j*2));
      key(b+d+'_intermediate',Z,-sign*(13+j*4));
      key(b+d+'_distal',Z,-sign*(7+j*2));
    }
    key(b+'thumb_metacarpal',Z,-sign*8);
  }
  return {duration:3.6,tracks,foot_ik:{}};
}
const people=[
 {id:'ning',name:'许宁',sex:'female',height:1.67,seed:201,style:'bob',shape:{slender:0.19,curvy:0.22},frame:0.37,angularity:-0.52,
   face:{width:1.015,jaw:0.94,nose:0.9,eye_spacing:0.062,skin:[0.60,0.336,0.23],smile:0.22},
   features:{cheeks:0.26,chin:-0.26,nose_width:-0.31,bridge:-0.25,brow_ridge:-0.26,jaw_angle:-0.36},
   details:{eye_open:0.24,eye_tilt:0.26,nose_tip:-0.18,mouth_width:0.05,brow_tilt:0.12,lip_fullness:0.3,lip_tint:0.29},
   modern:[[0.32,0.137,0.074],[0.22,0.082,0.038],[0.67,0.48,0.27],[0.74,0.655,0.50],[0.044,0.067,0.092]],
   robe:[[0.30,0.51,0.44],[0.046,0.189,0.15],[0.81,0.571,0.27]]},
 {id:'yan',name:'陈砚',sex:'male',height:1.805,seed:388,style:'part',shape:{athletic:0.33,broad:0.09},frame:0.70,angularity:0.61,
   face:{width:1.035,jaw:1.04,nose:1.02,eye_spacing:0.064,skin:[0.499,0.269,0.172],smile:0.12},
   features:{cheeks:0.15,chin:0.16,nose_width:0.11,bridge:0.22,brow_ridge:0.42,jaw_angle:0.37},
   details:{eye_open:0.03,eye_tilt:0.25,nose_tip:0.06,brow_tilt:0.62,lip_fullness:-0.16,mouth_width:0.20,lip_tint:-0.38},
   modern:[[0.052,0.094,0.128],[0.026,0.047,0.07],[0.5,0.32,0.16],[0.48,0.43,0.35],[0.108,0.088,0.066]],
   robe:[[0.065,0.135,0.183],[0.012,0.033,0.06],[0.63,0.468,0.246]]},
 {id:'he',name:'苏禾',sex:'female',height:1.64,seed:314,style:'bun',shape:{curvy:0.29},frame:0.49,angularity:-0.66,
   face:{width:1.036,jaw:0.92,nose:0.87,eye_spacing:0.063,skin:[0.625,0.35,0.246],smile:0.31},
   features:{cheeks:0.46,chin:-0.25,nose_width:-0.23,bridge:-0.24,brow_ridge:-0.34,jaw_angle:-0.4},
   details:{eye_tilt:0.28,eye_open:0.31,nose_tip:-0.15,lip_fullness:0.29,brow_tilt:0.07,mouth_width:0.01,lip_tint:0.42},
   modern:[[0.31,0.376,0.303],[0.21,0.261,0.187],[0.67,0.44,0.24],[0.675,0.568,0.463],[0.047,0.071,0.10]],
   robe:[[0.761,0.654,0.53],[0.423,0.093,0.074],[0.787,0.532,0.217]]},
 {id:'chuan',name:'顾川',sex:'male',height:1.77,seed:1107,style:'curl',shape:{stocky:0.23,athletic:0.18},frame:0.79,angularity:0.86,
   face:{width:1.067,jaw:1.095,nose:0.97,eye_spacing:0.064,skin:[0.436,0.212,0.13],smile:0.15},
   features:{cheeks:0.12,chin:0.22,nose_width:0.41,bridge:-0.06,brow_ridge:0.55,jaw_angle:0.47},
   details:{eye_tilt:-0.15,eye_open:-0.13,nose_tip:0.15,lip_fullness:0.23,lip_tint:-0.37,mouth_width:0.33,brow_tilt:0.39,stubble:0.46},
   modern:[[0.135,0.177,0.118],[0.082,0.112,0.064],[0.52,0.32,0.156],[0.135,0.119,0.09],[0.042,0.043,0.046]],
   robe:[[0.131,0.108,0.092],[0.029,0.028,0.028],[0.647,0.33,0.105]]},
 {id:'yue',name:'沈月',sex:'female',height:1.705,seed:1286,style:'part',shape:{slender:0.16,athletic:0.085},frame:0.32,angularity:-0.21,
   face:{width:0.986,jaw:0.94,nose:0.94,eye_spacing:0.062,skin:[0.557,0.30,0.211],smile:0.14},
   features:{cheeks:0.23,chin:-0.29,nose_width:-0.4,bridge:0.1,brow_ridge:-0.14,jaw_angle:-0.52},
   details:{eye_tilt:0.57,eye_open:0.10,nose_tip:0.12,lip_fullness:0.12,lip_tint:0.26,mouth_width:-0.08,brow_tilt:0.4},
   modern:[[0.224,0.128,0.123],[0.139,0.069,0.063],[0.66,0.482,0.319],[0.457,0.324,0.242],[0.052,0.054,0.064]],
   robe:[[0.49,0.592,0.721],[0.134,0.19,0.337],[0.70,0.574,0.366]]}
];

function actor(i,robe,subdivide=true){
  const who=people[i],male=who.sex==='male',scale=who.height/1.8;
  const v=structuredClone(template),m=v.meshes.guide;
  delete m.action;delete m.anatomy;
  m.identity={seed:who.seed,body:0,face:0,pigment:0};
  m.body={height:who.height,leg_fraction:male?0.511:0.519,waist:male?1.035:1.006,shoulders:[0.986,1.018,0.975,1.033,1.004][i],depth:male?1:0.976};
  m.base_mesh={kind:'hm08',subdivide};
  m.shapes=who.shape;m.features=who.features;
  m.look={sex:who.sex,hair:robe?(male?'topknot':'half_up'):who.style,frame:who.frame,angularity:who.angularity,robe,...who.details};
  m.face={...who.face,hair:'sweep',hair_color:robe?[0.016,0.010,0.012]:[[0.035,0.016,0.011],[0.009,0.006,0.006],[0.024,0.014,0.013],[0.018,0.012,0.01],[0.027,0.013,0.009]][i],iris:male?[0.072,0.033,0.018]:[0.108,0.05,0.028]};
  m.face.smile=0.065;
  m.features.jaw_angle*=0.42;
  m.face.width*=1.02;
  m.body.shoulders*=0.96;
  m.body.waist*=0.96;
  m.groom={seed:who.seed,density:0.88,volume:1.03,flyaways:0.25,brows:male?1.16:0.93,lashes:male?0.34:0.78};
  m.skin_detail={size:subdivide?2048:1024,seed:who.seed,pores:0.37,freckles:male?0.083:0.058,blush:male?0.22:0.39,roughness:0.92};
  m.complexion={diffusion:0.61,transmission:0.29,cornea:0.74,moisture:0.41,iris_detail:0.88};
  const [color,yoke,trim,layer,pants]=who.modern;
  if(robe){
    delete m.garment;
    m.wardrobe={top_color:who.robe[0],yoke_color:who.robe[1],accent_color:who.robe[2],pants_color:[0.025,0.024,0.027],shoes_color:[0.019,0.017,0.018]};
  }else{
    m.garment={style:i===0||i===3?'vest':'jacket',ease:0.008,thickness:0.003,hem:0.946,color,yoke,trim};
    m.wardrobe={top_color:layer,yoke_color:layer,accent_color:trim,pants_color:pants,shoes_color:male?[0.041,0.032,0.026]:[0.49,0.438,0.387]};
  }
  m.expressions={blink_period:4,blink_duration:0.16,smile:0.051,brow:0.05};
  v.materials.fabric.roughness=0.83;
  v.rigs.guide.clips={relax:standing(i,robe)};
  v.modules.guide.clip='relax';
  v.environment=lighting(1);
  const shot=(name,eye,target,fov,time=0.41)=>({name,eye:eye.map(v=>v*scale),target:target.map(v=>v*scale),fov,time});
  v.shots=[
    shot('face',[0.12,1.687,0.78],[0,robe?1.68:1.645,0.01],robe?37:33),
    shot('body',[0.56,1.17,3.47],[0,0.95,0],35),
    shot('profile',[-0.724,1.679,0.312],[0,1.663,0.00],37)
  ];
  return v;
}

function lighting(r){
 return {density:0,exposure:1.015,shadow_center:[0,1.04,0],shadow_radius:r>1?3.94:1.69,
   sun:[-0.532,0.638,0.63],sun_color:[1,0.877,0.764],sun_energy:1.43,
   lights:[{position:[0.95*r,2.28,-0.62],color:[0.756,0.86,1],energy:4.36*r,distance:4*r},
    {position:[-0.73*r,2.06,1.12],color:[1,0.81,0.69],energy:1.23*r,distance:3*r},
    {position:[0.62*r,1.67,1.62],color:[0.74,0.86,1],energy:1.67*r,distance:3.9*r}]};
}

const samples=[];
for(const [i,person] of people.entries()){
 for(const period of ['city','han']){
  const id=person.id+'-'+period;
  const src=atom(id,actor(i,period==='han'));
  if(mode!=='quick'||(i<3&&period===(i===0?'city':'han'))){
    check(src,id);
  }
  samples.push({id,src});
 }
}
save('people.json',people);
save('counts.json',captures);
