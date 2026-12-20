"""Local V15.1 appearance controls for the two registered HSRD neutral captures.

Replay V10 geometry and materials on frozen V14 AGE. The source photos stay in
their original directories. The clay GLB only exists in memory or a scratch
directory during rendering. No vertex, UV, camera, light or exposure fitting.
"""
from argparse import ArgumentParser
from hashlib import sha256
from os.path import relpath
from pathlib import Path
import re
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image
from scipy.ndimage import map_coordinates

from bake import WORK
from face_v8_calibration import (BOXES, LICENSE, PAGE, check_inputs, correlation, photo,
                                 raster, regions, source, to_world)
from face_v9_camera import FOCAL, SIDE, camera, pane, viewport
from face_v9_inputs import ACTORS
from face_v9_surface_review import record
from face_v10 import save
from face_v10_camera import geometry, render, transform
from mv_measure import digest, read_json
from nose_v5_mesh import channel, parse, repack
from verify import require

AGE_SHA = read_json(Path(__file__).with_name('face_v14.at'))['age14_sha256']
CAMERA_SHA = 'c1b91758ce16aae4e7d4cb38cdf52e00a676149c9df5f322cbc269b2738f5502'
MODEL_SHA = {
    '028': 'aaff002101064e737032a43712b0875211e286acd5d34ef1d466986bc565cefc',
    '081': '2829617f1fab2c9729e2d6504f8a7b86c947fb95b1fd30e8791a1226d17ef536',
}
STAGES = ('color', 'bare', 'clay')
NAMES = dict(photo='原始照片', color='完整造型', bare='去发型', clay='去发型 · 灰模')
LABELS = dict(eye='眼周', cheek='脸颊', nose='鼻部', mouth='口唇', chin='下巴', forehead='前额')


def clay(blob):
    """Neutralize the one-material head. Preserve all geometric and rig streams."""
    doc, buf = parse(blob)
    mesh, = doc['meshes']
    prim, = mesh['primitives']
    require(len(doc['materials']) == 1 and prim['material'] == 0, 'Expected one head material')
    color = prim['attributes']['COLOR_0']
    colors = channel(doc, buf, color)
    require(colors.dtype == np.float32, 'Expected float vertex colors')
    doc['materials'] = [dict(name='Clay', pbrMetallicRoughness=dict(
        baseColorFactor=[.52, .52, .52, 1.], metallicFactor=0., roughnessFactor=.7))]
    return repack(doc, buf, {color: np.ones_like(colors)})


def controls(work, pose):
    """Check V10 base is the styled head before adding hair, including UVs."""
    key = pose[4:7]
    folder = work/'face-v10-lab'/'actors'/key
    require(digest(folder/'model.json') == MODEL_SHA[key], 'Changed V10 model manifest')
    meta = read_json(folder/'model.json')
    color, bare = folder/(ACTORS[pose]+'.glb'), folder/'base.glb'
    require(digest(color) == meta['glb'] and digest(bare) == meta['base']
            and not meta['gray'] and not meta['planar'], 'Expected registered color head')
    doc, buf = parse(color.read_bytes())
    base = bare.read_bytes()
    src, data = parse(base)
    face = src['meshes'][0]['primitives'][0]
    full = doc['meshes'][0]['primitives'][0]
    require(src['materials'] == doc['materials'], 'Changed head material')
    for name, idx in dict(face['attributes'], indices=face['indices']).items():
        target = full['indices'] if name == 'indices' else full['attributes'][name]
        original = channel(src, data, idx)
        require(np.array_equal(channel(doc, buf, target)[:len(original)], original),
                'Hair changed the head stream '+name)
    return dict(color=color, bare=bare, clay=clay(base))


def response(reference, rendered, valid, masks):
    """Compare unadjusted 8-bit code values. Patches never shift to seek a match."""
    result = {}
    for name, region in masks.items():
        mask = region & valid
        difference = rendered[mask].astype(float) - reference[mask]
        score = correlation(reference, rendered, mask)
        require(score['n'] > 0, 'No visible patches in '+name)
        result[name] = dict(mae=float(np.mean(abs(difference))), bias=float(difference.mean()),
                            zncc=score['median'], samples=len(difference), patches=score['n'])
    return result


def appearance(folder, key, scan, grid, points, images):
    """Use the frozen 1 mm scan lattice and coarse 2 mm visibility test from V8."""
    cam, sample, visible, _ = photo(folder, key, scan, grid, points)
    reference = sample(grid).astype(float)
    q = (to_world(grid, scan)-cam.C) @ cam.R.T
    # AGE's pixel centres are at i+.5. The photo sampler follows the V8 Brown3 convention.
    xy = SIDE*.5 + FOCAL*q[..., :2]/q[..., 2:] - .5
    coords = np.moveaxis(xy, -1, 0)[::-1]
    valid = visible & np.isfinite(reference) & (q[..., 2] > 0)
    masks = regions(grid)
    result = {}
    for stage, path in images.items():
        with Image.open(path) as im:
            require(im.size == (SIDE, SIDE), 'Unexpected native AGE size')
            gray = np.asarray(im.convert('L'), dtype=float)
        values = map_coordinates(gray, coords, order=1, cval=np.nan)
        require(np.isfinite(values[valid & np.logical_or.reduce(list(masks.values()))]).all(),
                'Reference outside the AGE image')
        result[stage] = response(reference, values, valid, masks)
    return result


def capture(studio, age, cam, scan, rec, frame, src, path, write, replay, *, renderer_sha=AGE_SHA):
    """Archive or verify a native frame. All stages use the same scene asset name."""
    require(digest(age) == renderer_sha, 'Unregistered AGE renderer')
    meta = path.with_suffix('.json')
    exists = meta.is_file()
    require(write or exists, 'Missing frame '+str(path))
    raw = src if isinstance(src, bytes) else Path(src).read_bytes()
    model_hash = sha256(raw).hexdigest()
    if not exists or replay:
        path.parent.mkdir(exist_ok=True, parents=True)
        with TemporaryDirectory(dir=path.parent, prefix='capture-') as tmp:
            glb = Path(tmp)/(rec['actor']+'.glb')
            glb.write_bytes(raw)
            png = Path(tmp)/'neutral.png'
            geo = geometry(glb, rec['actor'])
            stats = render(studio, age, cam, scan, rec, frame, glb, geo, png)
            record(path, png.read_bytes(), write and not exists)
            save(meta, dict(renderer_sha256=renderer_sha, **stats), write and not exists)
    result = read_json(meta)
    pos, rot = transform(rec, cam, scan, frame[0])
    require(result['renderer_sha256'] == renderer_sha and result['glb_sha256'] == model_hash
            and result['frame_sha256'] == digest(path) and result['mask_iou'] > .995
            and result['position'] == pos.tolist() and result['rotation'] == rot.tolist(),
            'Changed camera, renderer, mesh or frame '+str(path))
    return result


def render_controls(work, age, pose, variants, dest, write=False, replay=False, rec=None, *,
                    renderer_sha=AGE_SHA):
    """Return one row per registered camera, write dest/<pose>/<stage>/<key>.png.

    variants maps stage names to GLB paths or bytes. Each needs a neutral first
    probe sample and the original actor coordinate frame. rec optionally supplies
    a single rigid registration for this pose, shared across all stages and views.
    The default is the frozen V14 binary. Later studies must pin their own build.
    """
    work, age, dest = Path(work).resolve(), Path(age).resolve(), Path(dest).resolve()
    require(pose in ACTORS and variants and all(re.fullmatch(r'[A-Za-z0-9_-]+', k) for k in variants),
            'Invalid pose or stage')
    old = work/'face-v10-lab/camera/report.json'
    require(digest(age) == renderer_sha and digest(old) == CAMERA_SHA, 'Changed AGE or V10 camera audit')
    refs = read_json(old)
    recipe = work/'face-v9-lab'/'fit'/pose/'identity.at'
    require(digest(recipe) == refs['inputs'][pose]['identity_sha256'], 'Changed V9 registration')
    original = rec is None
    if original:
        rec = read_json(recipe)
    require(rec['pose'] == pose and rec['actor'] == ACTORS[pose], 'Mismatched pose or actor')
    studio = work/'face-v8-review/before'
    folder, rig, audit, points, faces = source(work/'nose-calibration', pose)
    grid = raster(points, faces)
    rows = []
    prior = [r for r in refs['views'] if r['pose'] == pose]
    require([r['key'] for r in prior] == audit['qualified_holdout_cameras'], 'Camera split changed')
    for ref in prior:
        key = ref['key']
        cam = camera(folder, key)
        frame = viewport(cam, rig['scan'])
        fields = ('origin', 'window', 'start', 'end')
        require(key in rig['test_cameras'] and audit['cameras'][key]['status'] == 'ok'
                and digest(folder/(key+'.jpg')) == ref['photo_sha256']
                and digest(folder/(key+'.xmp')) == ref['xmp_sha256']
                and digest(studio/'stage.age3d.at') == ref['studio_sha256']
                and [a.tolist() for a in frame[1:]] == [ref[k] for k in fields], 'Camera inputs changed')
        row = {k: ref[k] for k in (*fields, 'pose', 'key', 'image_size', 'photo_sha256',
                                    'xmp_sha256', 'studio_sha256', 'focal', 'principal')}
        row['url'] = Path(relpath(folder/(key+'.jpg'), dest)).as_posix()
        images = {stage: dest/pose/stage/(key+'.png') for stage in variants}
        stages = {stage: capture(studio, age, cam, rig['scan'], rec, frame, src, images[stage], write, replay,
                                 renderer_sha=renderer_sha)
                  for stage, src in variants.items()}
        require(len({r['scene_sha256'] for r in stages.values()}) == 1, 'Inconsistent light or pose')
        if original:
            require(next(iter(stages.values()))['scene_sha256'] == ref['stages']['v10']['render']['scene_sha256'],
                    'Studio or registration differs from V10')
        row['stages'] = stages
        row['appearance'] = appearance(folder, key, rig['scan'], grid, points, images)
        rows.append(row)
        print(pose, key, 'min IoU', min(r['mask_iou'] for r in stages.values()), flush=True)
    require(digest(age) == renderer_sha, 'Renderer changed during capture')
    return rows


def summarize(rows):
    """Weight each of the six windows equally, then weight each camera equally."""
    return {stage: {metric: float(np.mean([r['appearance'][stage][region][metric]
                                          for r in rows for region in BOXES]))
                    for metric in ('mae', 'bias', 'zncc')}
            for stage in rows[0]['stages']}


def table(items):
    lines = []
    for region, scores in items:
        cells = ''.join(f'<td><span class="mae">{scores[s]["mae"]:.2f}</span>'
                        f'<span class="bias">{scores[s]["bias"]:+.2f}</span>'
                        f'<span class="zncc">{scores[s]["zncc"]:.3f}</span></td>' for s in STAGES)
        lines.append(f'<tr><th scope="row">{region}</th>{cells}</tr>')
    labels = ''.join(f'<th scope="col">{NAMES[s]}</th>' for s in STAGES)
    return ('<table><thead><tr><th scope="col">范围</th>'+labels+'</tr></thead>'
            '<tbody>'+''.join(lines)+'</tbody></table>')


def panel(row, stage):
    title = NAMES[stage]
    if stage == 'photo':
        url, size = row['url'], row['image_size']
        start, extent = np.array(row['origin']), np.array(row['window'])
        source_name = 'HSRD-100'
    else:
        url = f'{row["pose"]}/{stage}/{row["key"]}.png'
        size = [SIDE, SIDE]
        start = np.array(row['start'])
        extent = np.array(row['end'])-start
        source_name = 'AGE · V10'
    content = pane(url, size, start, extent, title)
    return (f'<figure><figcaption>{title}<small>{source_name}</small></figcaption>'
            f'<div class="clip">{content}</div></figure>')


def page(data):
    links, sections = [], []
    for row in data['views']:
        pose, key = row['pose'], row['key']
        slug = pose+'-'+key
        links.append(f'<a href="#{slug}">{pose[4:7]} · {key}</a>')
        frames = ''.join(panel(row, stage) for stage in ('photo', *STAGES))
        scores = [(name, {s: row['appearance'][s][region] for s in STAGES})
                  for region, name in LABELS.items()]
        scores.append(('本机位', summarize([row])))
        stats = row['stages'].values()
        iou = min(v['mask_iou'] for v in stats)
        gap = max(v['projection_gap_px']['p95'] for v in stats)
        sections.append(f'<section hidden id="{slug}"><div class="frames">{frames}</div>'
                        f'<p class="line"><b>{pose} · {key}</b> <span>AGE 遮罩最低交并比 {iou:.5f}</span>'
                        f'<span>针孔与 Brown3 的最大 P95 差距 {gap:.2f} 原图像素</span></p>'
                        f'<div class="metrics">{table(scores)}<article></article></div></section>')
    summary = table([(p[4:7], data['by_pose'][p]) for p in ACTORS]+[('全部机位', data['summary'])])
    template = Path(__file__).with_suffix('.html').read_text(encoding='utf8')
    return (template.replace('@@links@@', ''.join(links)).replace('@@sections@@', ''.join(sections))
            .replace('@@summary@@', summary).replace('@@source@@', PAGE).replace('@@license@@', LICENSE))


def run(work, write=False, replay=False):
    work = work.resolve()
    age = work/'face-v14-lab/runtime/age-asset.exe'
    dest = work/'face-v15-lab/appearance'
    check_inputs(work/'nose-calibration')
    rows = []
    for pose in ACTORS:
        rows.extend(render_controls(work, age, pose, controls(work, pose), dest, write, replay))
    require(len(rows) == 6, 'Expected the six calibrated cameras')
    for row in rows:
        stages = row['stages']
        require(stages['color']['vertices'] > stages['bare']['vertices'] and
                all(stages['bare'][k] == stages['clay'][k] for k in
                    ('vertices', 'faces', 'targets', 'projection_gap_px', 'mask_iou')),
                'Control geometry drift')
    result = dict(version='15.1', renderer_sha256=AGE_SHA, camera_report_sha256=CAMERA_SHA,
                  model_manifests=MODEL_SHA, source=PAGE, license=LICENSE,
                  credit='HSRD-100 by Digital Reality Lab. Registered local V10 heads, original photos.',
                  protocol='Neutral AGE V14, V10 styled and bare color, same bare head in neutral clay. '
                           'Uncorrected 8-bit luma on a 1 mm scan grid, V8 coarse visibility. '
                           'Bias is AGE minus photo. Median 7 mm local ZNCC at 3 mm stride. '
                           'Equal weight per region then per camera. Photo lighting is unmatched. '
                           'Known calibration views, no evidence of generalization or identity accuracy.',
                  boxes_mm=BOXES, views=rows, summary=summarize(rows),
                  by_pose={p: summarize([r for r in rows if r['pose'] == p]) for p in ACTORS})
    save(dest/'report.json', result, write)
    record(dest/'index.html', page(result).encode('utf8'), write)
    print(dest/'report.json', result['summary'], flush=True)
    return result


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument('--write', action='store_true', help='Create missing evidence without overwriting')
    actions.add_argument('--replay', action='store_true', help='Re-render and verify all native frames')
    run(**vars(parser.parse_args()))
