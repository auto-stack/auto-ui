"""Local face-only preview for two calibrated HSRD-100 holdout cameras.

Each photo remains in the original input directory. CSS only places the
original pixels in the frame. No photos, source meshes or transferable GLB
files are exported. The clay surfaces use measured triangles at native density.
"""
from argparse import ArgumentParser
from pathlib import Path
import shutil
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image

from bake import AGE, WORK, atom, call, write_json
from face_v8_calibration import source, check_inputs, to_world, summary, PAGE, LICENSE
from mv_measure import digest, read_json
from nose_calibrated import camera, SECOND_POSE
from nose_portrait import encode
from surface import normals
from verify import require


# HSR0081 A11 failed the old camera audit. Neither preview camera was fitted.
CAMERAS = {'HSR0028-Body-058': ('A02', 1010, 1940), SECOND_POSE: ('B07',1440,845)}
WINDOW = np.array([1536,1840])
SIZE = np.array([1536,2048])
FOV = 10.
PX = SIZE[1]*.5/np.tan(np.deg2rad(FOV*.5))
CREDIT = ('HSRD-100 by Digital Reality Lab (www.digitalrealitylab.com), '+PAGE+
          ', CC BY 4.0 '+LICENSE+'. Face-only crop, rigid registration, new normals '
          'and untextured clay. Local inspection only.')


def mesh(points, normal, faces):
    buffers, views, accessors = bytearray(), [], []
    for values, component, kind, target in ((points,5126,'VEC3',34962),
                                            (normal,5126,'VEC3',34962),
                                            (faces.ravel(),5125,'SCALAR',34963)):
        views.append(dict(buffer=0,byteOffset=len(buffers),byteLength=values.nbytes,target=target))
        buffers.extend(values.tobytes())
        accessors.append(dict(bufferView=len(views)-1,componentType=component,count=len(values),type=kind))
    accessors[0].update(min=points.min(0).tolist(),max=points.max(0).tolist())
    doc = dict(asset=dict(version='2.0',copyright=CREDIT),scene=0,scenes=[dict(nodes=[0])],
               nodes=[dict(name='scan',mesh=0)],meshes=[dict(primitives=[dict(
                   attributes=dict(POSITION=0,NORMAL=1),indices=2,material=0,mode=4)])],
               materials=[dict(name='Clay',pbrMetallicRoughness=dict(
                   baseColorFactor=[.52,.495,.46,1.],metallicFactor=0.,roughnessFactor=.52))],
               buffers=[{}],accessors=accessors,bufferViews=views)
    return encode(doc,bytes(buffers))


def raster(uv, z, n, f, size, *, depth_only=False):
    """Rasterize projected triangles at pixel centres with a perspective z-buffer.

    Brown3 distorts each vertex before the triangles are rasterized. The shader
    interpolates area-weighted normals and uses only a fixed diffuse light.
    """
    w,h = map(int,size)
    depth = np.zeros(w*h)
    image = np.full(w*h,47,dtype=np.uint8)
    light = np.array([-.57,.49,.66])
    step = 4096 if depth_only else 600
    for start in range(0,len(f),step):
        batch = f[start:start+step]
        t = uv[batch]-.5
        lo = np.maximum(0,np.ceil(t.min(1)).astype(int))
        hi = np.minimum([w-1,h-1],np.floor(t.max(1)).astype(int))
        width,height = np.maximum(0,hi-lo+1).T
        count = width*height
        idx = np.repeat(np.arange(len(t)),count)
        offset = np.arange(len(idx))-np.repeat(count.cumsum()-count,count)
        xy = lo[idx]+np.column_stack([offset%width[idx],offset//width[idx]])
        o,a,b = t[idx].transpose(1,0,2)
        a,b = a-o,b-o
        dx,dy = (xy-o).T
        det = a[:,0]*b[:,1]-a[:,1]*b[:,0]
        denom = np.where(abs(det)>1.e-10,det,1.)
        u = (dx*b[:,1]-dy*b[:,0])/denom
        v = (dy*a[:,0]-dx*a[:,1])/denom
        take = (abs(det)>1.e-10)&(u>=0.)&(v>=0.)&(u+v<=1.)
        faces = batch[idx[take]]
        x,y = xy[take].T
        cells = x+w*y
        weights = np.column_stack([1.-u[take]-v[take],u[take],v[take]])/z[faces]
        d = weights.sum(1)
        np.maximum.at(depth,cells,d)
        if depth_only:
            continue
        front = d==depth[cells]
        chosen = faces[front]
        norm = (n[chosen]*weights[front,:,None]).sum(1)
        norm /= np.maximum(np.linalg.norm(norm,axis=1,keepdims=True),1.e-12)
        lum = 72.+146.*np.clip(norm@light,0.,1.)+18.*np.clip(norm[:,2],0.,1.)
        image[cells[front]] = np.rint(lum).astype(np.uint8)
    if depth_only:
        return depth.reshape(h,w)
    return image.reshape(h,w), depth.reshape(h,w)>0


def render(age, studio, dest, q, f):
    # Express the fixed object in the source camera frame, accounting for roll.
    # Camera +u points right, +v down, +z forward. AGE uses +Y up, -Z forward.
    depth = float(np.median(q[:,2]))
    p = ((q-[0.,0.,depth])*[.001,-.001,-.001]).astype('<f4')
    n = normals(p.astype(float),f).astype('<f4')
    require(np.linalg.norm(n,axis=1).min()>.9,'Degenerate scan normal')
    target = [0.,1.575,0.]
    eye = [0.,1.575,depth*.001]
    env = read_json(studio/'m1.json')['environment']
    scene = dict(version=1,width=int(SIZE[0]),height=int(SIZE[1]),environment=env,
        entities=[dict(id='studio',asset=dict(source='stage.age3d.at')),
                  dict(id='scan',asset=dict(source='scan.glb'),position=target)],
        shots=[dict(name='clay',eye=eye,target=target,fov=FOV,subjects=['scan'])])
    with TemporaryDirectory(prefix='age-',dir=dest) as temp:
        root = Path(temp)
        (root/'scan.glb').write_bytes(mesh(p,n,f.astype('<u4')))
        shutil.copyfile(studio/'stage.age3d.at',root/'stage.age3d.at')
        atom(age,root,'face',scene)
        validated = call(age,root,'validate','face.age3d.at')
        report = call(age,root,'check','face.age3d.at',root/'frames','--ssaa',2,'--masks','subjects')
        shot, = report['shots']
        require(validated['passed'] and report['passed'] and shot['subjects']['scan']>0 and
                report['size']==SIZE.tolist() and report['ssaa']==2,'Incorrect AGE capture')
        with Image.open(root/'frames'/shot['subject_masks']['scan']) as mask:
            observed = np.asarray(mask.convert('L'))>128
        # Check GPU coverage against a separate pinhole raster at identical SSAA pixel centres.
        # A missing axis flip, changing focal length or automatic framing would fail here.
        age_q = (p+np.array(target,np.float32)-np.array(eye,np.float32))*[1000.,-1000.,-1000.]
        screen = SIZE*.5+PX*age_q[:,:2]/age_q[:,2:]
        # Rasterize a tight bound around the mask at native SSAA resolution.
        lo = np.maximum(0,np.floor(screen.min(0)*2).astype(int)-2)
        hi = np.minimum(SIZE*2,np.ceil(screen.max(0)*2).astype(int)+2)
        _,expected = raster(screen*2.-lo,age_q[:,2],n,f,hi-lo)
        intersection = (observed[lo[1]:hi[1],lo[0]:hi[0]]&expected).sum()
        iou = float(intersection/(observed.sum()+expected.sum()-intersection))
        require(iou>.99,'AGE pinhole mask mismatch '+str(iou))
        shutil.copyfile(root/'frames'/shot['file'],dest/'age.png')
        write_json(dest/'age.json',report)
        return n,screen,dict(adapter=report['adapter'],backend=report['backend'],ssaa=2,
            mask_iou=iou,age_size=SIZE.tolist(),eye=eye,target=target,fov_y=FOV,
            image_sha256=digest(dest/'age.png'),scene_sha256=digest(root/'face.age3d.at'),
            stage_sha256=digest(root/'stage.age3d.at'),glb_sha256=digest(root/'scan.glb'))


def case(work,age,out,pose):
    folder,rig,audit,p,f = source(work/'nose-calibration',pose)
    key,x0,y0 = CAMERAS[pose]
    require(key in rig['test_cameras'] and key in audit['qualified_holdout_cameras'],
            'Expected a qualified holdout')
    shift = np.array([x0,y0])
    cam = camera(folder,key)
    require(np.all(shift>=0) and np.all(shift+WINDOW<cam.size),'Photo frame outside source')
    # Only a local head surface is passed to AGE. No neck, torso, UVs or original colors.
    x,y,z = p.T
    keep = (abs(x)<115)&(y>-90)&(y<130)&(z>-152)
    ids,inv = np.unique(f[keep[f].all(1)],return_inverse=True)
    p,f = p[ids],inv.reshape(-1,3)
    world = to_world(p,rig['scan'])
    q = (world-cam.C)@cam.R.T
    require((q[:,2]>0).all(),'Invalid head position')
    dest = out/pose
    dest.mkdir()
    n,screen,stats = render(age,work/'face-v8-review'/'before',dest,q,f)
    photo_uv = cam.project(world)
    brown,coverage = raster((photo_uv-shift)*.5,q[:,2],n,f,WINDOW//2)
    require(coverage.mean()>.45,'Missing projected head')
    Image.fromarray(brown).save(dest/'brown3.png')
    scale = PX/cam.f
    origin = SIZE*.5+(shift-cam.pp)*scale
    require((origin>=0.).all() and (origin+WINDOW*scale<=SIZE).all(),'AGE camera window clipped')
    inside = ((photo_uv>=shift)&(photo_uv<shift+WINDOW)).all(1)
    test = inside&(p[:,2]>-75)&(abs(p[:,0])<65)&(p[:,1]>-65)&(p[:,1]<80)
    delta = np.linalg.norm((screen[test]-origin)/scale-(photo_uv[test]-shift),axis=1)
    stats.update(projection_gap_px=dict(summary(delta),max=float(delta.max())),
        window_origin=origin.tolist(),window_size=(WINDOW*scale).tolist())
    scan = read_json(out.parent/'scan.json')['cases'][pose]['test'][key]
    photo = folder/(key+'.jpg')
    require(digest(photo)==rig['input_sha256'][photo.name],'Photograph changed')
    return dict(age=stats,vertices=len(p),triangles=len(f),pose=pose,camera=key,
        image_size=cam.size,window_origin=shift.tolist(),window_size=WINDOW.tolist(),
        scan=scan,photo_relative='../../../'+photo.relative_to(work).as_posix(),
        photo_sha256=digest(photo),brown3_sha256=digest(dest/'brown3.png'),
        xmp_sha256=digest(folder/(key+'.xmp')),capture=PAGE+'/tree/main/data/'+pose[:7]+'/'+pose)


def pane(url, size, origin, window, title):
    # Background images prevent opening uncropped originals through the preview controls.
    sx,sy = 100.*np.asarray(size)/window
    x,y = 100.*np.asarray(origin)/window
    return (f'<div class="frame" role="img" aria-label="{title}"><i style="'
            f'width:{sx:.9f}%;height:{sy:.9f}%;left:{-x:.9f}%;top:{-y:.9f}%;'
            f'background-image:url({url})"></i></div>')


def section(data):
    pose,cam,age = data['pose'],data['camera'],data['age']
    full = pane(data['photo_relative'],data['image_size'],data['window_origin'],WINDOW,'同次采集面部原照')
    brown = pane(pose+'/brown3.png',WINDOW,[0,0],WINDOW,'Brown3 投影的扫描表面')
    clay = pane(pose+'/age.png',age['age_size'],age['window_origin'],age['window_size'],'AGE 实机渲染的扫描表面')
    gap = age['projection_gap_px']
    contour = data['scan']['contour_abs_px']
    scores = data['scan']['scan_zncc']
    names = dict(eye='眼周',cheek='面颊',nose='鼻部',mouth='口部',chin='下巴',forehead='前额')
    metrics = ''.join(f'<span>{label} <b>{scores[k]["median"]:.3f}</b></span>' for k,label in names.items())
    return f"""
    <section id="{pose}">
      <header><h2>{pose} <em> / {cam}</em></h2>
        <a href="{pose}/info.json">测量记录 ↗</a>
      </header>
      <div class="panels">
       <figure><figcaption>实拍 <small>原始照片 · 仅截取脸部视窗</small></figcaption>{full}</figure>
       <figure><figcaption>标定投影 <small>Brown3 · 漫反射灰模</small></figcaption>{brown}</figure>
       <figure><figcaption>AGE 实机 <small>透视近似 · Vulkan</small></figcaption>{clay}</figure>
      </div>
      <div class="metrics">跨视角相关性 {metrics}</div>
      <p>实拍与扫描的头部轮廓偏差中位数为 <strong>{contour['median']:.2f} px</strong>。
         AGE 与 Brown3 的投影差中位数为 <strong>{gap['median']:.2f} px</strong>，
         95 分位为 <strong>{gap['p95']:.2f} px</strong>。AGE 遮罩与独立透视投影的交并比为 {age['mask_iou']:.5f}。</p>
      <details><summary>滑动对比实拍与 AGE 灰模</summary>
       <div class="curtain">
        <div class="stack">{full}{clay}<div class="line"></div></div>
        <label>左侧为实拍，右侧为 AGE
        <input type="range" min="0" max="100" value="50" aria-label="实拍显示比例"></label>
       </div>
      </details>
    </section>"""


STYLE = """
:root{color-scheme:dark;--accent:#9fdac7;--dim:#a8bac3;background:#10161c;color:#eef4f6;
font:16px/1.65 system-ui,'Microsoft YaHei',sans-serif;font-variant-numeric:tabular-nums}
body{max-width:1350px;margin:auto;padding:3vw 4vw}h1,h2,p,figure{margin:0}
h1{font-size:clamp(24px,2.5vw,34px);letter-spacing:.025em}h2{font-size:21px}
em,small,p,footer{color:var(--dim);font-style:normal}
a,strong,b,summary{color:var(--accent)}a{text-decoration:none}a:hover{text-decoration:underline}
nav{display:flex;flex-wrap:wrap;gap:22px;margin:12px 0;font-size:14px}
header,figcaption,.metrics{display:flex;align-items:center;justify-content:space-between;gap:6px;flex-wrap:wrap}
header{padding:16px 0}header a,footer,details,p{font-size:14px}
section{border-top:1px solid #3c4e57;padding:6px 0 25px}
.panels{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px}
.frame{position:relative;aspect-ratio:1536/1840;overflow:hidden;background:#29333c}
.frame i{position:absolute;display:block;background-size:100% 100%;background-repeat:no-repeat}
figcaption{padding:0 0 8px;font-weight:600}small{font-weight:400}
.metrics{font-size:14px;padding:12px 0;margin-bottom:10px;border-bottom:1px solid #32434d}
.metrics span{white-space:nowrap}.metrics b{margin-left:4px}
summary{cursor:pointer;margin-top:10px}.curtain{margin:20px auto 0;max-width:540px}
.stack{position:relative}.stack .frame+.frame{position:absolute;inset:0;clip-path:inset(0 0 0 var(--cut,50%))}
.line{position:absolute;top:0;bottom:0;width:1px;background:#fff;left:var(--cut,50%)}
label{display:flex;gap:15px;align-items:center;padding:8px 0}
input{flex:1;min-width:80px;accent-color:var(--accent)}
footer{border-top:1px solid #3c4e57;padding:20px 0}footer p{margin:8px 0}
.active .frame:after,.active .frame:before{content:'';position:absolute;z-index:2;background:#68ebceaa;pointer-events:none}
.active .frame:before{width:1px;height:100%;left:var(--x)}.active .frame:after{height:1px;width:100%;top:var(--y)}
.panels .frame{cursor:crosshair}
@media(max-width:740px){.panels{gap:5px}figcaption{font-size:13px}small{display:none}h2{font-size:16px}
.metrics{display:grid;grid-template-columns:repeat(2,1fr)}.metrics:before{content:none}}
"""


def html(cases):
    return f"""<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="referrer" content="no-referrer"><title>AGE V8 · 实拍与三维扫描</title><style>{STYLE}</style>
<body><h1>实拍与三维扫描</h1>
<p>每行来自同一人的同一次中性表情采集。将指针移到面部，可在三张图上同步定位。</p>
<nav><a href="#HSR0028-Body-058">028 · A02</a><a href="#HSR0081-Body-014">081 · B07</a>
<a href="../scan.json">查看全部 7 个保留机位</a></nav>
{''.join(section(data) for data in cases)}
<footer><b>如何读图</b>
<p>灰模来自原始 LOD0 摄影测量扫描，保留原始面片和扫描缺陷。眼睛上的凸起、碎发和口缘噪点可能来自扫描本身。
这两组图用于检查真实参考数据的对齐情况。五个 AGE 角色与扫描者身份不同，需单独评估。</p>
<p>中图按 XMP 标定参数逐顶点投影并数值光栅化。右图使用 AGE 在 {cases[0]['age']['adapter']} 上实机渲染，
保留相机位置和方向，按主点与焦距等比例取景。AGE 透视相机不含 Brown3 径向畸变。
投影差只比较面部窗口内两种投影的几何坐标，按原照片像素计算，不代表扫描与真实面部之间的距离。</p>
<p>轮廓偏差沿鼻尖高度上下约 42 mm 的图像带比较扫描和实拍掩码左右外缘，包括头发。
跨视角相关性为参考相机和保留相机的实拍灰度经扫描表面投影后的局部 ZNCC 中位数，越接近 1 表示纹理相位越一致。
两组各展示一个通过原有校验的机位。081 的 A11 机位有明显错位，全部测量保留在上方记录中。</p>
<p>本地审阅页面仅引用已下载的原始照片，未修改照片。数据来自 <a href="{PAGE}">HSRD-100</a>，
由 <a href="https://www.digitalrealitylab.com/">Digital Reality Lab</a> 提供，采用
<a href="{LICENSE}">CC BY 4.0</a>。处理包括局部取景、刚性对齐、法线重算和灰模渲染。
<a href="{cases[0]['capture']}">028 原始采集</a> · <a href="{cases[1]['capture']}">081 原始采集</a></p></footer>
<script>
for(const control of document.querySelectorAll('input')){{
  control.oninput=()=>control.closest('.curtain').style.setProperty('--cut',control.value+'%')
}}
for(const frame of document.querySelectorAll('.panels .frame')){{
  const group=frame.closest('.panels')
  frame.onpointermove=e=>{{
    const rect=frame.getBoundingClientRect()
    group.style.setProperty('--x',(e.clientX-rect.left)/rect.width*100+'%')
    group.style.setProperty('--y',(e.clientY-rect.top)/rect.height*100+'%')
    group.classList.add('active')
  }}
  frame.onpointerleave=()=>group.classList.remove('active')
}}
</script></body></html>"""


def run(work,age,write):
    out = work/'face-v8-lab'/'calibration'/'preview'
    require(digest(age)==read_json(work/'face-v7-review'/'report.json')['renderer_sha256'],
            'Expected the same renderer as V7')
    check_inputs(work/'nose-calibration')
    if write:
        out.mkdir(exist_ok=True)
    rows = []
    for pose in CAMERAS:
        dest = out/pose
        if write and not dest.exists():
            data = case(work,age,out,pose)
            write_json(dest/'info.json',data)
        else:
            data = read_json(dest/'info.json')
            name = CAMERAS[pose][0]
            original = work/'nose-calibration'/('hsr0081' if pose==SECOND_POSE else '.')/(name+'.jpg')
            require(data['pose']==pose and data['camera']==name and
                    (out/data['photo_relative']).resolve()==original.resolve() and
                    digest(original)==data['photo_sha256'] and digest(dest/'age.png')==data['age']['image_sha256']
                    and digest(dest/'brown3.png')==data['brown3_sha256'] and
                    data['scan']==read_json(out.parent/'scan.json')['cases'][pose]['test'][name],
                    'Changed verification evidence for '+pose)
        rows.append(data)
    filename = out/'index.html'
    if write and not filename.exists():
        filename.write_text(html(rows),encoding='utf8')
    require(filename.read_text(encoding='utf8')==html(rows),'Changed preview')
    print(filename)


if __name__=='__main__':
    cli = ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path,default=AGE)
    cli.add_argument('--write',action='store_true')
    args = cli.parse_args()
    run(args.work.resolve(),args.exe.resolve(),args.write)
