"""Visualize the retained first result and the separate, post-review orbital control."""
from argparse import ArgumentParser
from pathlib import Path

import numpy as np
from bake import WORK
from face_v9_camera import pane
from face_v9_surface_review import record
from face_v152_runtime import LAB
from mv_measure import digest, read_json
from verify import require

STYLES = """
body{max-width:1520px;margin:auto;padding:20px 3%;background:#f5f5f0;color:#172e34;font:15px/1.55 system-ui,'Microsoft YaHei',sans-serif}
nav,header,figcaption{display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:6px}
a{color:#00695c}nav{border-bottom:1px solid #c9d6d3;padding:0 0 12px}h1{margin:.6em 0 .2em}h2{font-size:18px}
header{margin:8px 0 20px}header a{text-decoration:none;border:1px solid #c0cecb;border-radius:6px;padding:5px 10px}
section{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:9px}
figure{margin:0;overflow:hidden;border-radius:6px;background:#21363c;color:white}
figure:last-child{background:#00695c}figcaption{padding:8px 10px}
.frame{position:relative;overflow:hidden;aspect-ratio:6/7;background:#3d4249}
.frame i{position:absolute;background-size:100% 100%}p,footer{color:#475f62}footer{padding-top:20px}
@media(max-width:820px){section{grid-template-columns:1fr 1fr}h1{font-size:22px}figcaption{font-size:12px}}
"""


def page(root):
    paired = root/'paired/report.json'
    transfer = read_json(root/'transfer/report.json')
    before = read_json(paired)
    require(transfer['paired_sha256'] == digest(paired) and len(transfer['views']) == 6, 'Changed controls')
    links, groups = [], []
    for row in sorted(transfer['views'], key=lambda item: (item['pose'][4:7] != '081', item['key'])):
        pose, key = row['pose'], row['key']
        ref, = [r for r in before['views'] if r['pose'] == pose and r['key'] == key]
        slug = pose[4:7]+'-'+key
        links.append(f'<a href="#{slug}">{slug}</a>')
        require(digest(root/'transfer'/row['url']) == ref['photo_sha256'], 'Photo drift')
        image = pane(row['url'], row['image_size'], np.array(row['origin']), np.array(row['window']), slug)
        columns = [f'<figure><figcaption>同次实拍 <small>HSRD-100</small></figcaption>{image}</figure>']
        for stage, title in [('v151','V15.1'),('v152','V15.2 初测'),('protected','保留眼周底色')]:
            current = stage == 'protected'
            src = row if current else ref
            url = ('' if current else '../paired/')+pose+'/'+stage+'/'+key+'.png'
            require(digest(root/'transfer'/url) == src['stages'][stage]['frame_sha256'], 'Frame drift')
            start = np.array(row['start'])
            view = pane(url, [1152, 1152], start, np.array(row['end'])-start, title)
            score = src['appearance'][stage]['eye']['zncc']
            columns.append(f'<figure><figcaption>{title}<small>{score:.3f}</small></figcaption>{view}</figure>')
        groups.append(f'<h2 id="{slug}">{slug}</h2><section>{"".join(columns)}</section>')
    return f"""<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>AGE 15.2 · 眼周校色复测</title>
<style>{STYLES}</style><nav><b>AGE HUMAN　/　15.2</b><a href="../index.html">四灯复评</a>
<a href="../paired/index.html">原始回归</a><a href="../layers/report.json">皮肤分项</a><a href="report.json">复测数据</a></nav>
<h1>已校色角色的眼周复测</h1>
<p>第四列沿用照片校色，跳过额外眼周提亮。数字为眼周局部明暗相关性，越高越接近实拍。视线、灯光和几何固定。此项在看到初测退步后追加，仅作开发对照。</p>
<header>{''.join(links)}</header>{''.join(groups)}
<footer>本机研究 · HSRD-100，Digital Reality Lab · CC BY 4.0 · AGE 静态中性脸</footer></html>"""


if __name__ == '__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, default=WORK)
    parser.add_argument('--write', action='store_true')
    args = parser.parse_args()
    base = args.work/LAB
    record(base/'transfer/index.html', page(base).encode(), args.write)
