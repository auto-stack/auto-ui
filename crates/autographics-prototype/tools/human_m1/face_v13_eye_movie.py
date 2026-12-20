"""Matched silent comparison of two existing V12 reels and two new AGE V13 captures."""
from argparse import ArgumentParser
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw
from bake import WORK,call
from face_v11_video import (ACTORS,BATCH,CUES,DURATION,FPS,LABEL,SIZE,
                            font,manifest,record)
from face_v12_projection import PLAN
import face_v13_eye_motion as motion
from mv_measure import digest,read_json
from verify import require

MODES=('v12','v13')


def capture(work,k,write):
    """Replay the original V12 Atom batches and verify paired camera samples."""
    old=work/'face-v12-lab'
    lab=work/'face-v13-lab'
    source=lab/'actors'/k/'styled'
    prior=old/'movie/v12'/k
    dest=lab/'movie/v13'/k
    exe=lab/'runtime/age-asset.exe'
    layout=read_json(prior/'capture.json')
    model=k+'.glb'
    expected=read_json(source.parent/'build.json')['assets']['styled']['sha256']
    require(digest(exe)==PLAN['age12_sha256'] and digest(source/model)==expected,
            'Frozen V13 actor or runtime changed')
    require(layout['stage']==digest(source/'stage.age3d.at'),'V13 stage drift')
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
        require(base['start']==start and base['scene']==digest(dest/scene),'Changed V12 camera')
        frames=dest/batch
        if write and (not (frames/'report.json').exists() or read_json(frames/'report.json').get('status')=='pending'):
            call(exe,dest,'check',scene,frames,'--ssaa',2)
        report=read_json(frames/'report.json')
        require(report['passed'] and report['size']==[SIZE,SIZE] and report['ssaa']==2 and
                len(report['shots'])==len(base['png']),'Bad AGE batch')
        png=[]
        for row in report['shots']:
            i=len(files)
            require(row['name']==f'f{i:03d}' and row['file']==f'f{i:03d}.png' and
                    abs(row['time']-i/FPS)<1.e-5 and row['subjects'][k]>0 and
                    not row['inspection']['failures'],'Mismatched or empty V13 shot')
            files.append(frames/row['file'])
            png.append(digest(files[-1]))
        batches.append(dict(start=start,scene=base['scene'],report=digest(frames/'report.json'),
                            adapter=report['adapter'],backend=report['backend'],png=png))
        print('V13',k,len(files),'/',DURATION,flush=True)
    require(len(files)==DURATION and len({digest(files[i]) for i in
            (0,36,48,60,84,105,114,130,136,170,186,202,218)})==13,'Missing expressions')
    manifest(dest/'capture.json',dict(**inputs,batches=batches),write)
    return files


def baseline(work,k):
    old=work/'face-v12-lab'
    prior=old/'movie/v12'/k
    capture=prior/'capture.json'
    info=read_json(capture)
    require(digest(capture)==read_json(old/'movie/manifest.json')['captures']['v12/'+k] and
            info['renderer']==PLAN['age12_sha256'] and info['size']==SIZE and info['fps']==FPS and
            info['source']==digest(old/'actors'/k/'styled'/(k+'.glb')),'Changed V12 video evidence')
    files=[]
    for batch in info['batches']:
        path=prior/f"batch_{batch['start']:03d}"
        require(digest(path/'report.json')==batch['report'],'Changed V12 video batch')
        for h in batch['png']:
            png=path/f"f{len(files):03d}.png"
            require(digest(png)==h,'Changed V12 video image')
            files.append(png)
    require(len(files)==DURATION,'Missing baseline frames')
    return files


class Sequence:
    def __init__(self,work,exercise):
        self.root=work/'face-v13-lab'/('eye' if exercise else 'movie')
        self.exercise=exercise
        if exercise:
            self.width,self.height=motion.SIZE
            self.fps,self.count,self.cues=motion.FPS,motion.COUNT,motion.CUES
        else:
            self.width=self.height=SIZE
            self.fps,self.count,self.cues=FPS,DURATION,CUES
        self.w=2*self.width+32
        self.h=2*self.height+144
        self.path=self.root/('motion.mp4' if exercise else 'comparison.mp4')
        self.panels={}
        self.captures={}

    def load(self,work,write):
        for k in ACTORS:
            for mode in MODES:
                if self.exercise:
                    folder=self.root/'saccade'
                    frames=motion.sample(work,folder,k,mode,write)
                elif mode=='v12':
                    folder=work/'face-v12-lab/movie'
                    frames=baseline(work,k)
                else:
                    folder=self.root
                    frames=capture(work,k,write)
                self.panels[mode,k]=frames
                self.captures[mode+'/'+k]=digest(folder/mode/k/'capture.json')
            if self.exercise:
                a,b=[read_json(folder/m/k/'capture.json')['batches'] for m in MODES]
                require([x['scene'] for x in a]==[x['scene'] for x in b],'Lighting/camera mismatch')

    def tiles(self,index):
        for row,k in enumerate(ACTORS):
            for column,mode in enumerate(MODES):
                yield 12+column*(self.width+8),LABEL+row*(self.height+LABEL),k,mode,self.panels[mode,k][index]


    def frame(self,i):
        """Use all four native panels 1:1. Labels and progress stay outside them."""
        canvas=Image.new('RGB',(self.w,self.h),'#12191f')
        pen=ImageDraw.Draw(canvas)
        accent='#9de8dc'
        paper='#e9eef1'
        muted='#bac4d0'
        title=font('segoeuib.ttf',22)
        text=font('msyhbd.ttc',18)
        stamp=font('consola.ttf',20)
        for x,y,k,mode,file in self.tiles(i):
            colour=accent if mode=='v13' else muted
            pen.text((x+5,y-22),k.upper(),font=title,anchor='lm',fill=paper)
            pen.line((x+52,y-30,x+52,y-14),fill='#526173',width=2)
            pen.text((x+69,y-22),mode.upper(),font=title,anchor='lm',fill=colour)
            with Image.open(file) as panel:
                require(panel.size==(self.width,self.height),'Frame size changed')
                canvas.paste(panel.convert('RGB'),(x,y))
        cue=next(s for start,s in reversed(self.cues) if start<=i)
        pen.text((17,self.h-31),'AGE 3D',font=title,anchor='lm',fill=muted)
        pen.text((self.w//2,self.h-31),cue,font=text,anchor='mm',fill=paper)
        pen.text((self.w-17,self.h-31),f'{i/self.fps:05.2f} / {self.count/self.fps:05.2f} s',
                 font=stamp,anchor='rm',fill=muted)
        pen.line((12,self.h-7,self.w-12,self.h-7),fill='#46505f',width=3)
        pen.line((12,self.h-7,12+int((self.w-24)*(i+1)/self.count),self.h-7),fill=accent,width=3)
        return np.asarray(canvas)


    def encode(self,path):
        import av
        converter=av.video.reformatter.VideoReformatter()
        with av.open(str(path),'w',options={'movflags':'+faststart'}) as mux:
            mux.metadata['title']='AGE 3D | F1 + M1 | V12 / V13'
            stream=mux.add_stream('libx264',rate=self.fps,options={'crf':'15','preset':'fast'})
            stream.width,stream.height=self.w,self.h
            stream.pix_fmt='yuv420p'
            codec=stream.codec_context
            codec.colorspace=codec.color_primaries=codec.color_trc=1
            for i in range(self.count):
                panel=av.VideoFrame.from_ndarray(self.frame(i),format='rgb24')
                video=converter.reformat(panel,format='yuv420p',dst_colorspace='ITU709',threads=2)
                video.pts=i
                mux.mux(stream.encode(video))
            mux.mux(stream.encode())


    def inspect(self,path):
        import av
        errors=[]
        with av.open(str(path)) as src:
            require(len(src.streams)==len(src.streams.video)==1,'Expected one silent video stream')
            stream=src.streams.video[0]
            require(stream.average_rate==self.fps and (stream.width,stream.height)==(self.w,self.h)
                    and stream.duration*stream.time_base*self.fps==self.count,'Duration or playback rate drift')
            for i,decoded in enumerate(src.decode(video=0)):
                require(i<self.count and decoded.pts*decoded.time_base*self.fps==i,'Frame dropped or duplicated')
                pixels=decoded.to_ndarray(format='rgb24',src_colorspace='ITU709')
                for x,y,k,mode,file in self.tiles(i):
                    panel=pixels[y:y+self.height,x:x+self.width].astype(np.int16)
                    with Image.open(file) as png:
                        err=float(abs(panel-np.asarray(png.convert('RGB'))).mean())
                    require(err<4.,f'MP4 panel mismatch {mode} {k} {i} RGB {err}')
                    errors.append(err)
        require(len(errors)==self.count*len(self.panels),'Truncated video')
        print('Decoded',len(errors),'panels. Worst RGB MAE',max(errors))
        return dict(panels_checked=len(errors),max_panel_mae=round(max(errors),5))


    def finish(self,write):
        path=self.path
        if write and not path.exists():
            tmp=path.with_suffix('.partial.mp4')
            self.encode(tmp)
            checked=self.inspect(tmp)
            tmp.rename(path)
        else:
            checked=self.inspect(path)
        info=dict(movie=path.name,sha256=digest(path),fps=self.fps,frames=self.count,audio=False,
                  size=[self.w,self.h],duration_s=self.count/self.fps,columns=MODES,rows=ACTORS,
                  native_frames=sum(map(len,self.panels.values())),captures=self.captures,**checked)
        manifest(self.root/('motion.json' if self.exercise else 'manifest.json'),info,write)
        print(path,info['sha256'],flush=True)


if __name__=='__main__':
    cli=ArgumentParser(description=__doc__)
    cli.add_argument('--work',type=Path,default=WORK)
    cli.add_argument('--write',action='store_true')
    cli.add_argument('--only',choices=('main','exercise'))
    args=cli.parse_args()
    work=args.work.resolve()
    for kind in ['main','exercise'] if not args.only else [args.only]:
        run=Sequence(work,kind=='exercise')
        run.load(work,args.write)
        run.finish(args.write)
