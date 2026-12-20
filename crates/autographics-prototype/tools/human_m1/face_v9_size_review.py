"""Verify the local size experiment and build a static, offline full/LOD viewer."""
from argparse import ArgumentParser
import json
from pathlib import Path

from bake import WORK
from face_v6_views import KEYS, pair
from face_v9_model import ACTORS, CONFIG
from face_v9_size import pack, unpack, require
from face_v9_size_check import difference, save
from face_v9_size_identity import replay
from mv_measure import read_json, digest


def verify(folder, edition='', standalone=False, write=False):
    surface, look = edition == 'surface', edition in ('look', 'native')
    review = folder.parent.parent/'face-v8-review'
    totals = {}
    if edition != 'native':
        identity = read_json(folder/'identity/report.json')
        require(identity['config_sha256'] == digest(CONFIG), 'Changed recipe settings')
        totals = identity['totals']
    records = {}
    def item(name, title, parent, data):
        records[name] = dict(title=title, path=parent, data=data)
    names = dict(f1='F1', m1='M1', a='小巧圆鼻尖', b='宽厚鼻翼', c='高凸下垂鼻尖')
    for pose, key in ([] if surface or look else ACTORS.items()):
        case = identity['cases'][key]
        directory = folder/'identity'/key
        require(case == read_json(directory/'identity.json') and case['pose'] == pose, 'Changed identity')
        full = folder/'fit'/key/'full'
        medium = directory/'medium'
        rec = folder.parent/'fit'/pose/'identity.at'
        for root, level, recipe in ((full, 'full', rec), (medium, 'lod', directory/'medium.at')):
            base = folder/'base'/key/(level+'.af9')
            require(replay(base, recipe) == (root/(key+'.glb')).read_bytes(), 'Invalid reconstruction')
        require(difference(full/'shots', medium/'shots') == case['full_to_medium'], 'Changed comparison')
        item('fit/'+key, pose[3:7]+' · '+names[key], 'fit/'+key,
             dict(read_json(folder/'fit'/key/'size.json'), recipe=case))
    for pose, key in (ACTORS.items() if look else []):
        root = edition+'/'+key
        data = read_json(folder/root/'size.json')
        require(data['levels']['full']['sha256'] == digest(folder.parent/edition/pose/(key+'.glb')),
                'Changed appearance model')
        item(root, pose[3:7]+' · '+names[key], root, data)
    for key in ([] if look else KEYS):
        root = ('surface/' if surface else 'base/')+key
        item(root, ('V9 · ' if surface else 'V8 · ')+names[key], root, read_json(folder/root/'size.json'))
    for record in records.values():
        root, data = folder/record['path'], record['data']
        key = data['key']
        if surface:
            require(data['levels']['full']['sha256'] == digest(folder.parent/'surface/after'/(key+'.glb')),
                    'Changed V9 surface source')
        require(data['exe_sha256'] == read_json(review/'report.json')['renderer_sha256'] and
                data['scene_sha256'] == digest(pair(review, key, True)[1]/(key+'_whole.age3d.at')),
                'Changed renderer or camera')
        earlier = root/'direct/shots' if data['variant'] else review/'whole'/'after'/key
        for level, row in data['levels'].items():
            source = folder/'base'/key/(level+'.af9')
            template = unpack(source.read_bytes()) if data['variant'] else None
            package = root/(level+'.af9')
            glb = root/level/(key+'.glb')
            require(digest(package) == row['af9_sha256'] and digest(glb) == row['sha256'] and
                    package.stat().st_size == row['af9_bytes'] and glb.stat().st_size == row['bytes'] and
                    glb.read_bytes() == unpack(package.read_bytes(), template), 'Invalid GLB reconstruction')
            if standalone and data['variant']:
                dest = folder/'standalone'/(edition or 'fit')/(key+'-'+level+'.af9')
                if write and not dest.exists():
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    save(dest, pack(glb.read_bytes()))
                require(dest.stat().st_size == row['standalone_bytes'] and
                        unpack(dest.read_bytes()) == glb.read_bytes(), 'Invalid standalone archive')
        hi = root/'full/shots'
        require(data['lod_comparison'] == difference(hi, root/'lod/shots') and
                not any(p['mae_rgb_255'] for p in difference(earlier, hi).values()),
                'Invalid replay')
        if edition == 'native':
            record['path'] = key
    return dict(records=records, totals=totals, config=CONFIG.stat().st_size)


HTML = r"""<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>AGE Human · 资产体积与 LOD</title>
<style>
*{box-sizing:border-box}body{font:15px/1.6 system-ui,"Microsoft YaHei",sans-serif;color:#193439;background:#f5f7f5;margin:auto;max-width:1450px;padding:2vw}
header,.bar,nav,figure span{display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:6px}
header{letter-spacing:2px;border-bottom:1px solid #bcd1cb;padding-bottom:8px}a{color:#00665c}
h1{font-size:28px;margin:12px 0}small,p{color:#466368}small{font-size:14px}
button,select{font:inherit;border-radius:5px;border:none;background:#fff;color:inherit;padding:5px 12px;cursor:pointer}
button.chosen{color:white;background:#006655}nav{background:#e3ebe8;padding:6px;margin:0 0 14px;border-radius:6px}
#pair{display:grid;grid-template-columns:1fr 1fr;gap:12px}
figure{margin:0;background:#283637;overflow:hidden;border-radius:8px;color:white}
figure+figure{background:#13574c}figure span{padding:7px 12px}figure a{color:white;text-decoration:none}
img{display:block;width:100%;background:#41464b}
table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums}
td,th{padding:7px 4px;text-align:right;border-bottom:1px solid #bcd1cb}
td:first-child,th:first-child{text-align:left}th{background:#e3ebe8}
@media(max-width:640px){#pair{grid-template-columns:1fr}table{font-size:12px}body{padding:12px}}
</style>
<header><b>AGE HUMAN　/　09</b><small>AGE 实机 · 1024² · SSAA 2×</small></header>
<div class="bar"><h1>资产体积与 LOD</h1><select id="actor" aria-label="样本"></select></div>
<nav><div id="angles"></div><div id="method"></div></nav>
<div id="pair"></div>
<p id="diff"></p><table><thead><tr><th>每人字节数</th><th>高清</th><th>中档</th></tr></thead><tbody id="sizes"></tbody></table>
<p id="summary"></p>
<p>__LODS__压缩档在安装时还原为 GLB，按场景显式选择精度。完整档和中档是两种独立的部署选择。材质、骨架和四路表情均保留。每份展开贴图含多级纹理约 27 MiB，压缩文件大小与显存占用应分别核算。报告不含引擎、编译器、依赖和舞台。</p>
__SOURCE__
<script>
const {records,totals,config}=__DATA__;
const $=id=>document.getElementById(id), n=v=>v.toLocaleString('en-US');
const views={front:"正面",left:"斜面",profile:"侧面",smile:"微笑",open:"张口",blink:"眨眼"};
let angle='front',direct=true;
for(const [k,r] of Object.entries(records)) $('actor').add(new Option(r.title,k));
function buttons(id,labels,chosen,go){
 $(id).replaceChildren();
 for(const [k,title] of Object.entries(labels)){
  const b=document.createElement('button');b.textContent=title;b.classList.toggle('chosen',k===chosen);
  b.onclick=()=>{go(k);show()};$(id).append(b)
 }
}
function show(){
 const {path,data:r}=records[$('actor').value], a=r.levels.full,b=r.levels.lod, rec=r.recipe, use=direct&&rec;
 buttons('angles',views,angle,k=>angle=k);
 buttons('method',rec?{direct:'中档直编',reduce:'高清后减面'}:{},direct?'direct':'reduce',k=>direct=k==='direct');
 const pic=(tag,folder,level)=>{
   const src=folder+'/shots/'+angle+'.png';
   return '<figure><span><b>'+tag+' · '+n(level.triangles)+' 面</b><a href="'+src+'">原图 ↗</a></span><img alt="'+tag+'" src="'+src+'"></figure>'
 };
 $('pair').innerHTML=pic('高清',path+'/full',a)+pic('中档',use?'identity/'+r.key+'/medium':path+'/lod',b);
 const d=(use?rec.full_to_medium:r.lod_comparison)[angle];
 $('diff').textContent='高清解码后与原始 GLB 渲染逐像素一致。中档与高清的 RGB 平均绝对差为 '+d.mae_rgb_255.toFixed(4)+'（0～255）。任意通道差超过 8 的像素占 '+(100*d.fraction_over_8).toFixed(4)+'%。'+
 (use?'中档直编在简化网格上重新计算法线。':'中档保留高清的原顶点法线。');
 let table='';
 function row(title,x,y){table+='<tr><td>'+title+'</td><td>'+n(x)+'</td><td>'+n(y)+'</td></tr>'}
 row('展开 GLB',a.bytes,b.bytes);
 if(use){
   row('含贴图的共享基网',rec.template_full_bytes,rec.template_medium_bytes);
   row('身份 Atom',rec.recipe_full_bytes,rec.recipe_medium_bytes);
   row('两人合计，含公用配置',totals.full,totals.medium);
 }else{
   row('常规 DEFLATE',a.deflate,b.deflate);
   row('独立无损压缩',a.standalone_bytes||a.af9_bytes,b.standalone_bytes||b.af9_bytes);
   if(__PATCH__){row('共享基网',a.base_bytes,b.base_bytes);row('单人增量',a.af9_bytes,b.af9_bytes)}
 }
 $('sizes').innerHTML=table;
 $('summary').innerHTML=(use?'两人合计计入两套基网和两份身份文件，另计共享配置 '+config+' 字节。':__PATCH__?'增量包依赖相同精度、相同散列的共享基网。':'基础模型可独立解包。')+
 ' <a href="'+(use?'identity/'+r.key+'/identity':path+'/size')+'.json">查看原始记录 ↗</a>';
}
$('actor').onchange=show;show();
</script></html>"""


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--folder', type=Path, default=WORK/'face-v9-lab/size')
    parser.add_argument('--write', action='store_true')
    parser.add_argument('--standalone', action='store_true', help='Also verify self-contained .af9 files')
    group = parser.add_mutually_exclusive_group()
    group.add_argument('--surface', action='store_const', const='surface', dest='edition')
    group.add_argument('--look', action='store_const', const='look', dest='edition')
    group.add_argument('--native', action='store_const', const='native', dest='edition',
                       help='V9 fitted models retaining the original mouth shape')
    args = parser.parse_args()
    folder = args.folder.resolve()
    results = verify(folder, args.edition, args.standalone, args.write)
    data = json.dumps(results, allow_nan=False).replace('<', r'\u003c')
    file = folder/'index.html'
    if args.edition == 'surface':
        file = folder/'surface.html'
        note = 'V9 的五组中档表面模型沿用 V7 三角面并保留 V8 睫毛和泪线，减去新增的支撑环、眉毛细丝与眼球加密点。'
        credit = '<p><a href="index.html">实扫拟合与 V8 基网 ↗</a></p>'
    else:
        note = '本页两组实扫拟合与五组基础模型分别测量。'
        if args.edition == 'look':
            file = folder/'look.html'
            note = '两人均含 V9 身份形变、表面与估计肤色。中档保留原有眉片，省略新增眉丝与支撑环。'
        elif args.edition == 'native':
            file = folder/'native'/'index.html'
            note = '两人保留实扫拟合的口唇形状，使用 V9 眼周结构与估计肤色。中档保留眉片，省略新增眉丝与支撑环。'
        credit = '<p>实扫来源为 Digital Reality Lab 的 <a href="https://huggingface.co/datasets/digitalrealitylab/HSRD-100">HSRD-100</a>，依照 <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>，使用扫描与标定照片拟合 AGE 角色。限本地复评。</p>'
    page = (HTML.replace('__DATA__', data).replace('__LODS__', note).replace('__SOURCE__', credit)
            .replace('__PATCH__', 'r.variant' if args.edition else 'rec'))
    if args.write and not file.exists():
        with file.open('x', encoding='utf8') as handle:
            handle.write(page)
    require(file.read_text(encoding='utf8') == page, 'Stale size review')
    print(file)
