"""Measure atlas geometry and emit JSON only. No bitmap is modified."""
import sys,json
from pathlib import Path
from PIL import Image
from scipy.ndimage import label, find_objects
import numpy as np
base = Path(__file__).resolve().parent
root = base.parents[3] / "age-examples/games/windrest-haven"
images = root / "assets/directions"
def gap(count, expected, spread):
    left = int(expected-spread)
    region = np.asarray(count[left:int(expected+spread)],np.float64)
    # centre the longest gap, favouring expected grid edge when tied
    ends = np.flatnonzero(np.diff(np.r_[False,region<=region.min(),False])).reshape(-1,2)
    x,y=max(ends,key=lambda pair: (pair[1]-pair[0])-.16*abs((pair[1]+pair[0])/2-spread))
    return int(left+(x+y)//2)
def runs(m):
    return np.flatnonzero(np.diff(np.r_[False, m, False])).reshape(-1,2)
def measure(p):
    px=np.asarray(Image.open(p)).astype(np.int16)
    a=px[:,:,3]
    h,w=a.shape
    if np.mean(a<10)<0.35:
        print("OPAQUE",p.stem);return None
    side = p.stem.endswith(("_east","_clear"))
    data=[]
    for i in range(4):
        y1,y2=int(h*(i+.03)/4),int(h*(i+.97)/4)
        xmass=(a[y1:y2,:]>155).sum(axis=0)
        xs=[0]+[gap(xmass,w*k/3,w*.09) for k in [1,2]]+[w]
        row=[]
        for j,(l,r) in enumerate(zip(xs,xs[1:])):
            ymass=(a[:,l:r]>160).sum(axis=1)
            t=0 if i==0 else gap(ymass,h*i/4,h*.05)
            b=h if i==3 else gap(ymass,h*(i+1)/4,h*.05)
            roi=a[t:b,l:r]
            # Determine boot position via opaque pixels in the lower section of each cell.
            ys,xx=np.where(roi>140)
            y=b-1
            while y>t and (a[y,l:r]>175).sum()<30:y-=1
            band=px[y-38:y+1,l:r,:]
            rr,gg,bb,aa=np.moveaxis(band,2,0)
            leather=(rr>=gg+11)&(gg>=bb+7)&(rr<198)&(gg<155)&(rr>60)&(aa>175)
            steps=[(l+x,l+z) for x,z in runs(leather.sum(axis=0)>6) if z-x>15]
            if len(steps)>2: steps=sorted(sorted(steps,key=lambda s:s[1]-s[0],reverse=True)[:2])
            heel=int((steps[0][0]+steps[-1][1])/2) if steps else int(l+np.median(xx))
            if len(steps)<2 and not side:
                # The tool can cover one boot at impact.
                upper=(roi[:(b-t)//2,:]>185).sum(axis=0)
                u=[s for s in runs(upper>44) if s[1]-s[0]>75]
                if u and j==0:heel=int(l+np.mean(max(u,key=lambda pair:pair[1]-pair[0])))
            x0=max(l,l+int(xx.min())-8); x1=min(r,l+int(xx.max())+9)
            y0=max(t,t+int(ys.min())-8); yend=min(b,t+int(ys.max())+9)
            row.append([x0,y0,x1-x0,yend-y0,heel,y])
            if (roi[0]>190).sum()>4 or (roi[-1]>190).sum()>4 or (roi[:,0]>190).sum()>4 or (roi[:,-1]>190).sum()>4:
                print("EDGE",p.stem,i,j,l,t,r,b)
        data.append(row)
    return data

results={}
for fn in sorted(images.glob("*.png")):
    if fn.stem=="trade_relics": continue
    data=measure(fn)
    if data:
        print(fn.stem, " ".join(",".join(str(f[4]) for f in row)+"@"+str(row[0][5])+":"+str(row[0][5]-row[0][1]) for row in data))
        results[fn.stem]=data
(base / "geometry.json").write_text(json.dumps(results,indent=2))
