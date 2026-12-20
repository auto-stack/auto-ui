"""Build a bounded linear-sRGB prior from NIST M38597. No sample images are used."""
import ast
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from mv_measure import digest
from verify import require

DATA={'nist.txt':'ce9aac735d9d83b4b874b98d45f1ebda682cdc0e652f804efe00ab2fce0c25d9',
      'colour_science-0.4.7-py3-none-any.whl':'fe2383d86e507fc11a4b5206ff31a7399031e0dce527e22ec06eeb491d45d9a7'}
XYZ_RGB=np.array([[3.2404542,-1.5371385,-.4985314],[-.969266,1.8760108,.041556],
                  [.0556434,-.2040259,1.0572252]])


def table(z,file,name,label):
    """Read data literals from the pinned colour-science wheel without importing it."""
    for node in ast.parse(z.read('colour/colorimetry/datasets/'+file+'.py').decode()).body:
        if isinstance(node,ast.AnnAssign) and getattr(node.target,'id','')==name:
            return ast.literal_eval(node.value)[label]
    raise ValueError('Missing standard colour table '+name)


def illuminant(folder):
    with ZipFile(Path(folder)/list(DATA)[1]) as z:
        cmf=table(z,'cmfs','DATA_CMFS_STANDARD_OBSERVER','CIE 1931 2 Degree Standard Observer')
        d65=table(z,'illuminants/sds','DATA_ILLUMINANTS_CIE','D65')
    wl=np.arange(380,781)
    power=np.interp(wl,list(d65),list(d65.values()))
    weights=power[:,None]*np.array([cmf[i] for i in wl])
    weights/=weights[:,1].sum()
    require(np.max(abs(XYZ_RGB@weights.sum(0)-1.))<.003,'D65 reference white drift')
    return wl,weights


def population(folder):
    for filename,sha in DATA.items():
        require(digest(Path(folder)/filename)==sha,'Changed table '+filename)
    # 100 subjects, three repetitions and their mean. Last CSV columns are blank.
    rows=np.loadtxt(Path(folder)/'nist.txt',delimiter=',',skiprows=8,usecols=range(401),encoding='latin1')
    require(rows.shape==(751,401) and np.all(np.diff(rows[:,0])==3.),'Bad NIST sample grid')
    wl,weights=illuminant(folder)
    spectra=np.array([np.interp(wl,rows[:,0],s) for s in rows[:,1:].T])
    require(np.isfinite(spectra).all() and spectra.min()>=0. and spectra.max()<=1.,'Invalid spectra')
    xyz=(spectra@weights).reshape(100,4,3)
    require(np.max(abs(xyz[:,:3].mean(1)-xyz[:,3]))<.001,'NIST triplet mismatch')
    return xyz


def palette(xyz,target_y):
    require(type(target_y) in (int,float) and .15<=target_y<=.48,'Unsupported reflectance target')
    sel=np.argsort(np.abs(xyz[:,3,1]-target_y),kind='stable')[:12]
    selected=xyz[sel,3]
    rgb=selected@XYZ_RGB.T
    # A robust local colour prior, not an absolute diffuse/specular separation.
    mean=np.median(rgb,axis=0)
    require((mean>0.).all() and (mean<1.).all(),'Out-of-gamut reflectance')
    return dict(requested_y=target_y,subjects=len(sel),linear_rgb=mean.tolist(),
                mean_y=float(selected[:,1].mean()),std_y=float(selected[:,1].std()),
                repeated_y_sd=float(xyz[sel,:3,1].std(axis=1).mean()))
