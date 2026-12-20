"""Matched silent comparison of two existing V11 reels and two new AGE V12 captures."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw
from bake import WORK,call
from face_v11_video import (ACTORS,BATCH,CUES,DURATION,FPS,HEIGHT,LABEL,SIZE,WIDTH,
                            actor_frames,font,manifest,record)
from face_v12_projection import PLAN
from mv_measure import digest,read_json
from verify import require

MODES=('v11','v12')


def capture(work,k,write):
    """Replay the original V11 Atom batches and verify paired camera samples."""
    old=work/'face-v11-lab'
    lab=work/'face-v12-lab'
    source=lab/'actors'/k/'styled'
    prior=old/'movie/v11'/k
    dest=lab/'movie/v12'/k
    exe=lab/'runtime/age-asset.exe'
    layout=read_json(prior/'capture.json')
    model=k+'.glb'
    expected=read_json(source.parent/'build.json')['assets']['styled']['sha256']
    require(digest(exe)==PLAN['age12_sha256'] and digest(source/model)==expected,
            'Frozen V12 actor or runtime changed')
    require(layout['stage']==digest(source/'stage.age3d.at'),'V12 stage drift')
    if write:
        dest.mkdir(parents=True,exist_ok=True)
    for name in (model,'stage.age3d.at'):
        record(dest/name,(source/name).read_bytes(),write)
    inputs=dict(renderer=digest(exe),source=expected,prior=digest(prior/'capture.json'),
                stage=layout['stage'],fps=FPS,size=SIZE,ssaa=2)
    manifest(dest/'input.json',inputs,write)
    files=[]
    batches=[]
    for start,base in zip(range(0,DURATION,BATCH),layout['batches'],strict=True):
        batch=f'batch_{start:03d}'
        scene=batch+'.age3d.at'
        record(dest/scene,(prior/scene).read_bytes(),write)
        require(base['start']==start and base['scene']==digest(dest/scene),'Changed V11 camera')
        frames=dest/batch
        if write and not (frames/'report.json').exists():
            call(exe,dest,'check',scene,frames,'--ssaa',2)
        report=read_json(frames/'report.json')
        require(report['passed'] and report['size']==[SIZE,SIZE] and report['ssaa']==2 and
                len(report['shots'])==len(base['png']),'Bad AGE batch')
        png=[]
        for row in report['shots']:
            i=len(files)
            require(row['name']==f'f{i:03d}' and row['file']==f'f{i:03d}.png' and
                    abs(row['time']-i/FPS)<1.e-5 and row['subjects'][k]>0 and
                    not row['inspection']['failures'],'Mismatched or empty V12 shot')
            files.append(frames/row['file'])
            png.append(digest(files[-1]))
        batches.append(dict(start=start,scene=base['scene'],report=digest(frames/'report.json'),
                            adapter=report['adapter'],backend=report['backend'],png=png))
        print('V12',k,len(files),'/',DURATION,flush=True)
    require(len(files)==DURATION and len({digest(files[i]) for i in
            (0,36,48,60,84,105,114,130,136,170,186,202,218)})==13,'Missing expressions')
    manifest(dest/'capture.json',dict(**inputs,batches=batches),write)
    return files


def tiles(videos,index):
    for row,k in enumerate(ACTORS):
        for column,mode in enumerate(MODES):
            yield 12+column*(SIZE+8),LABEL+row*(SIZE+LABEL),k,mode,videos[mode,k][index]


def frame(videos,i):
    """Use all four native panels 1:1. Labels and progress stay outside them."""
    canvas=Image.new('RGB',(WIDTH,HEIGHT),'#12191f')
    pen=ImageDraw.Draw(canvas)
    accent='#9de8dc'
    paper='#e9eef1'
    muted='#bac4d0'
    title=font('segoeuib.ttf',22)
    text=font('msyhbd.ttc',18)
    stamp=font('consola.ttf',20)
    for x,y,k,mode,file in tiles(videos,i):
        colour=accent if mode=='v12' else muted
        pen.text((x+5,y-22),k.upper(),font=title,anchor='lm',fill=paper)
        pen.line((x+52,y-30,x+52,y-14),fill='#526173',width=2)
        pen.text((x+69,y-22),mode.upper(),font=title,anchor='lm',fill=colour)
        with Image.open(file) as panel:
            require(panel.size==(SIZE,SIZE),'Frame size changed')
            canvas.paste(panel.convert('RGB'),(x,y))
    cue=next(s for start,s in reversed(CUES) if start<=i)
    pen.text((17,HEIGHT-31),'AGE 3D',font=title,anchor='lm',fill=muted)
    pen.text((WIDTH//2,HEIGHT-31),cue,font=text,anchor='mm',fill=paper)
    pen.text((WIDTH-17,HEIGHT-31),f'{i/FPS:05.2f} / {DURATION/FPS:05.2f} s',
             font=stamp,anchor='rm',fill=muted)
    pen.line((12,HEIGHT-7,WIDTH-12,HEIGHT-7),fill='#46505f',width=3)
    pen.line((12,HEIGHT-7,12+int((WIDTH-24)*(i+1)/DURATION),HEIGHT-7),fill=accent,width=3)
    return np.asarray(canvas)


def encode(path,videos):
    import av
    converter=av.video.reformatter.VideoReformatter()
    with av.open(str(path),'w',options={'movflags':'+faststart'}) as mux:
        mux.metadata['title']='AGE 3D | F1 + M1 | V11 / V12'
        stream=mux.add_stream('libx264',rate=FPS,options={'crf':'15','preset':'fast'})
        stream.width,stream.height=WIDTH,HEIGHT
        stream.pix_fmt='yuv420p'
        codec=stream.codec_context
        codec.colorspace=codec.color_primaries=codec.color_trc=1
        for i in range(DURATION):
            panel=av.VideoFrame.from_ndarray(frame(videos,i),format='rgb24')
            video=converter.reformat(panel,format='yuv420p',dst_colorspace='ITU709',threads=2)
            video.pts=i
            mux.mux(stream.encode(video))
        mux.mux(stream.encode())


def inspect(path,videos):
    import av
    errors=[]
    with av.open(str(path)) as src:
        require(len(src.streams)==len(src.streams.video)==1,'Expected one silent video stream')
        stream=src.streams.video[0]
        require(stream.average_rate==FPS and (stream.width,stream.height)==(WIDTH,HEIGHT)
                and stream.duration*stream.time_base*FPS==DURATION,'Duration or playback rate drift')
        for i,decoded in enumerate(src.decode(video=0)):
            require(i<DURATION and decoded.pts*decoded.time_base*FPS==i,'Frame dropped or duplicated')
            pixels=decoded.to_ndarray(format='rgb24',src_colorspace='ITU709')
            for x,y,k,mode,file in tiles(videos,i):
                panel=pixels[y:y+SIZE,x:x+SIZE].astype(np.int16)
                with Image.open(file) as png:
                    err=float(abs(panel-np.asarray(png.convert('RGB'))).mean())
                require(err<4.,f'MP4 panel mismatch {mode} {k} {i} RGB {err}')
                errors.append(err)
    require(len(errors)==DURATION*len(videos),'Truncated video')
    print('Decoded',len(errors),'panels. Worst RGB MAE',max(errors))
    return dict(panels_checked=len(errors),max_panel_mae=round(max(errors),5))


def compose(work,write):
    old=work/'face-v11-lab'
    root=work/'face-v12-lab/movie'
    videos={}
    captures={}
    for k in ACTORS:
        # V11 retains all 226 native frames, including its final four
        # expressions. The original historical source remains read only.
        videos['v11',k]=actor_frames(work,'v11',k,old/'runtime/age-asset.exe',False)
        captures['v11/'+k]=digest(old/'movie/v11'/k/'capture.json')
        require(captures['v11/'+k]==read_json(old/'movie/manifest.json')['captures']['v11/'+k],
                'Changed V11 video evidence')
        videos['v12',k]=capture(work,k,write)
        captures['v12/'+k]=digest(root/'v12'/k/'capture.json')
    path=root/'comparison.mp4'
    if write and not path.exists():
        temp=root/'comparison.partial.mp4'
        encode(temp,videos)
        checked=inspect(temp,videos)
        temp.rename(path)
    else:
        checked=inspect(path,videos)
    info=dict(movie=path.name,sha256=digest(path),fps=FPS,frames=DURATION,audio=False,
              size=[WIDTH,HEIGHT],duration_s=DURATION/FPS,columns=MODES,rows=ACTORS,
              native_frames=sum(map(len,videos.values())),captures=captures,**checked)
    manifest(root/'manifest.json',info,write)
    print(path,info['sha256'])


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    args=cli.parse_args()
    compose(args.work.resolve(),args.write)
