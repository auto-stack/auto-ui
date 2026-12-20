"""Silent F1/M1 proof reel from native AGE check captures, with no frame synthesis."""
from argparse import ArgumentParser
from functools import lru_cache
from os import environ
from pathlib import Path
import json

import numpy as np
from PIL import Image,ImageDraw,ImageFont

from bake import WORK,atom,call
from mv_measure import digest,read_json
from verify import require

FPS=20
SIZE=512
DURATION=226
HOLD=162
BATCH=32  # AGE world limit
ACTORS=('f1','m1')
MODES=('v10','v11')
NAME='age-v11-motion'
CONFIG=read_json(Path(__file__).with_name('face_v11.at'))


def record(path,raw,write):
    if write and not path.exists():
        path.write_bytes(raw)
    require(path.read_bytes()==raw,'Stale capture input or manifest '+str(path))


def manifest(path,value,write):
    raw=(json.dumps(value,indent=2,sort_keys=True,allow_nan=False)+'\n').encode()
    record(path,raw,write)


def actor_frames(work,mode,key,exe,write):
    lab=work/'face-v11-lab'
    old=work/'face-v10-lab'/'actors'/key
    dest=lab/'movie'/mode/key
    if write:
        dest.mkdir(parents=True,exist_ok=True)
    source=old if mode=='v10' else lab/'actors'/key/'styled'
    file=key+'.glb'
    actor=CONFIG['people'][key]
    if mode=='v10':
        expected=actor['full']
        require(digest(exe)==CONFIG['v10_renderer'],'Not the frozen V10 renderer')
    else:
        expected=read_json(source.parent/'build.json')['assets']['styled']['sha256']
    require(digest(source/file)==expected and digest(old/'portrait.json')==actor['rig'],
            'Actor or camera drift')
    require(digest(old/'stage.age3d.at')==digest(source/'stage.age3d.at'),'Lighting stage drift')
    for name in (file,'stage.age3d.at'):
        record(dest/name,(source/name).read_bytes(),write)
    config=read_json(old/'portrait.json')
    camera=next(s for s in config['shots'] if s['name']=='front')
    config.update(width=SIZE,height=SIZE)
    inputs=dict(renderer=digest(exe),source=expected,rig=actor['rig'],stage=digest(dest/'stage.age3d.at'),
                fps=FPS,size=SIZE,ssaa=2)
    manifest(dest/'input.json',inputs,write)
    # Frame 0 is neutral. V10 holds this exact render starting at 8.10 seconds,
    # avoiding a loop on the left while V11 demonstrates its four additional keys.
    count=HOLD if mode=='v10' else DURATION
    files=[]
    batches=[]
    for start in range(0,count,BATCH):
        base=f'batch_{start:03d}'
        frames=dest/base
        config['shots']=[dict(camera,name=f'f{i:03d}',time=i/FPS)
                         for i in range(start,min(start+BATCH,count))]
        scene=base+'.age3d.at'
        if write and not (dest/scene).exists():
            atom(exe,dest,base,config)
        require(read_json(dest/(base+'.json'))==config,'Frame timing drift')
        if write and not (frames/'report.json').is_file():
            call(exe,dest,'check',scene,frames,'--ssaa',2)
        report=read_json(frames/'report.json')
        require(report['passed'] and report['size']==[SIZE,SIZE] and report['ssaa']==2 and
                len(report['shots'])==len(config['shots']),'Invalid render batch '+base)
        hashes=[]
        for shot,row in zip(config['shots'],report['shots']):
            require(row['name']==shot['name'] and row['file']==shot['name']+'.png'
                    and abs(row['time']-shot['time'])<1.e-5 and row['subjects'][key]>0 and
                    not row['inspection']['failures'],'Bad native frame '+str(row['file']))
            path=frames/row['file']
            files.append(path)
            hashes.append(digest(path))
        batches.append(dict(start=start,adapter=report['adapter'],backend=report['backend'],
                            scene=digest(dest/scene),report=digest(frames/'report.json'),png=hashes))
        print(mode,key,len(files),'/',count,flush=True)
    require(len(files)==count and len({digest(files[i]) for i in (0,36,48,60,84,105,114,130,136)})==9,
            'Missing jaw, blink, smile, gaze or speech frames')
    if mode=='v11':
        require(len({digest(files[i]) for i in (0,170,186,202,218)})==5,'Missing lip motion')
    manifest(dest/'capture.json',dict(**inputs,batches=batches),write)
    return files


WIDTH=2*SIZE+32
HEIGHT=2*SIZE+144
LABEL=44
CUES=((0,'转头'),(12,'张口'),(44,'眨眼'),(51,'微笑'),(72,'侧视'),
      (96,'俯视与仰视'),(121,'连续口型'),(153,'眨眼'),(162,'左侧嘴角'),
      (178,'右侧嘴角'),(194,'上唇提起'),(210,'下唇下降'))


@lru_cache(maxsize=8)
def font(name,size):
    path=Path(environ.get('WINDIR','C:/Windows'))/'Fonts'/name
    return ImageFont.truetype(str(path),size)


def tiles(videos,i):
    for r,actor in enumerate(ACTORS):
        for c,mode in enumerate(MODES):
            x=12+c*(SIZE+8)
            y=LABEL+r*(SIZE+LABEL)
            index=0 if i>=HOLD and mode=='v10' else i
            yield x,y,actor,mode,videos[mode,actor][index]


def frame(videos,i):
    # All labels and progress marks are in the margins. Copy every pixel
    # of each original AGE panel at a 1:1 ratio before H.264 compression.
    canvas=Image.new('RGB',(WIDTH,HEIGHT),'#141a21')
    pen=ImageDraw.Draw(canvas)
    white='#f5f8fb'
    accent='#80e1ce'
    muted='#b7c4d4'
    title=font('segoeuib.ttf',23)
    text=font('msyhbd.ttc',19)
    stamp=font('consola.ttf',20)
    for x,y,actor,mode,file in tiles(videos,i):
        c=accent if mode=='v11' else muted
        pen.text((x+5,y-22),actor.upper(),font=title,anchor='lm',fill=white)
        pen.line((x+51,y-30,x+51,y-13),fill='#526173',width=2)
        pen.text((x+70,y-22),mode.upper(),font=title,anchor='lm',fill=c)
        if i>=HOLD:
            tag='新增动作' if mode=='v11' else '中性停帧'
            pen.text((x+SIZE-5,y-22),tag,font=text,anchor='rm',fill=c)
        with Image.open(file) as panel:
            require(panel.size==(SIZE,SIZE),'Frame size changed')
            canvas.paste(panel.convert('RGB'),(x,y))
    action=next(s for start,s in reversed(CUES) if start<=i)
    pen.text((17,HEIGHT-31),'AGE 3D',font=title,anchor='lm',fill=muted)
    pen.text((WIDTH//2,HEIGHT-31),action,font=text,anchor='mm',fill=white)
    pen.text((WIDTH-17,HEIGHT-31),f'{i/FPS:05.2f} / {DURATION/FPS:05.2f} s',
             font=stamp,anchor='rm',fill=muted)
    pos=12+int((WIDTH-24)*(i+1)/DURATION)
    pen.line((12,HEIGHT-7,WIDTH-12,HEIGHT-7),fill='#46505f',width=3)
    pen.line((12,HEIGHT-7,pos,HEIGHT-7),fill=accent,width=3)
    return np.asarray(canvas)


def encode(path,videos):
    import av
    converter=av.video.reformatter.VideoReformatter()
    with av.open(str(path),'w',options={'movflags':'+faststart'}) as mux:
        mux.metadata['title']='AGE 3D   F1 + M1   V10 / V11'
        stream=mux.add_stream('libx264',rate=FPS,options={'crf':'15','preset':'fast'})
        stream.width,stream.height=WIDTH,HEIGHT
        stream.pix_fmt='yuv420p'
        codec=stream.codec_context
        codec.colorspace=codec.color_primaries=codec.color_trc=1  # BT.709
        for i in range(DURATION):
            panel=av.VideoFrame.from_ndarray(frame(videos,i),format='rgb24')
            video=converter.reformat(panel,format='yuv420p',dst_colorspace='ITU709',threads=2)
            video.pts=i
            mux.mux(stream.encode(video))
        mux.mux(stream.encode())


def inspect(path,videos):
    import av
    count=0
    error=[]
    with av.open(str(path)) as src:
        require(len(src.streams)==1 and len(src.streams.video)==1,'Expected one silent video stream')
        stream=src.streams.video[0]
        require(stream.average_rate==FPS and (stream.width,stream.height)==(WIDTH,HEIGHT)
                and stream.duration*stream.time_base*FPS==DURATION,'Duration or playback rate drift')
        for i,decoded in enumerate(src.decode(video=0)):
            require(decoded.pts*decoded.time_base*FPS==i,'Frame dropped')
            count+=1
            if i not in (0,36,48,60,84,105,136,162,170,186,202,218,DURATION-1):
                continue
            pix=decoded.to_ndarray(format='rgb24',src_colorspace='ITU709')
            for x,y,actor,mode,file in tiles(videos,i):
                panel=pix[y:y+SIZE,x:x+SIZE].astype(np.int16)
                with Image.open(file) as png:
                    err=float(abs(panel-np.asarray(png.convert('RGB'))).mean())
                require(err<4.,f'MP4 panel mismatch {mode} {actor} {i} RGB {err}')
                error.append(err)
    require(count==DURATION,'Truncated video')
    print('Decoded',count,'frames,',len(error),'panel checks. Worst RGB MAE',max(error))
    return len(error)


def compose(root,videos,write):
    path=root/(NAME+'.mp4')
    if write and not path.exists():
        temp=root/(NAME+'.partial.mp4')
        encode(temp,videos)
        tested=inspect(temp,videos)
        temp.rename(path)
    else:
        tested=inspect(path,videos)
    captures={mode+'/'+actor:digest(root/mode/actor/'capture.json') for mode,actor in videos}
    info=dict(movie=path.name,sha256=digest(path),fps=FPS,frames=DURATION,audio=False,
              size=[WIDTH,HEIGHT],duration_s=DURATION/FPS,columns=MODES,rows=ACTORS,
              native_frames=sum(map(len,videos.values())),panels_checked=tested,
              v10_hold_neutral_s=HOLD/FPS,captures=captures)
    manifest(root/'manifest.json',info,write)
    print(path,info['sha256'])


def main():
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('action',choices=(*MODES,'encode','verify'))
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--exe',type=Path,help='V11 runtime, if different from face-v11-lab/runtime')
    args=cli.parse_args()
    work=args.work.resolve()
    videos={}
    for mode in MODES:
        if args.action in MODES and args.action!=mode:
            continue
        exe=work/('face-'+mode+'-lab')/'runtime/age-asset.exe'
        if mode=='v11' and args.exe:
            exe=args.exe.resolve()
        for key in ACTORS:
            videos[mode,key]=actor_frames(work,mode,key,exe,args.action==mode)
    if args.action in ('encode','verify'):
        compose(work/'face-v11-lab/movie',videos,args.action=='encode')


if __name__=='__main__':
    main()
