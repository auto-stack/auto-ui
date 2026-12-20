"""Pin the local renderer and the light and actor inputs of the V15.2 study."""
from argparse import ArgumentParser
from pathlib import Path

from bake import AGE, WORK
from face_v9_surface_review import record
from face_v10 import save
from mv_measure import digest, read_json
from verify import require

ROOT = Path(__file__).resolve().parents[2]
SHADER = ROOT/'src/render3d/lighting_env.wgsl'
LAB = 'face-v15-2-lab'
LIGHTS = ('studio', 'left', 'right', 'grazing')
PLAN = Path(__file__).with_name('face_v152.at')


def seal(work, write=False):
    root = work/LAB/'runtime'
    exe = root/'age-asset.exe'
    shader = SHADER.read_text(encoding='utf8')
    require('flags & 262144u' in shader and 'cornea_base' in shader, 'Missing cornea V2 shader')
    if write:
        require(digest(AGE) != digest(work/'face-v14-lab/runtime/age-asset.exe'), 'Please build V15.2')
        record(exe, AGE.read_bytes(), True)
    data = dict(renderer_sha256=digest(exe), shader_sha256=digest(SHADER),
                source={name: digest(ROOT/'src'/name) for name in (
                    'asset3d/import.rs', 'asset3d/world/instance.rs', 'asset3d/world/model_lod.rs',
                    'render3d/lighting_env.rs')})
    save(root/'build.json', data, write)
    return exe


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--write', action='store_true')
    print(seal(**vars(parser.parse_args())))
