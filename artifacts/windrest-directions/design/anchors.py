"""Record art-directed shoe pivots separately from tool bounds."""
from pathlib import Path
import json
here=Path(__file__).resolve().parent
root=here.parents[3]/'age-examples/games/windrest-haven'
g=json.loads((here/'geometry.json').read_bytes())
# Each quadrant is independent. Correct the frames where a tool extends past
# both boots, the player kneels, or a blade partially hides the shoes.
pivots={
 "lumber_north":(198,527,844),"lumber_south":(217,543,878),
 "mining_north":(197,525,834),"mining_south":(215,542,871),
 "fruit_north":(143,511,860),"fruit_south":(212,527,869),
 "herbs_north":(194,500,881),"herbs_south":(211,534,867),
 "shore_north":(196,485,872),"shore_south":(215,529,880),
}
for name, pos in pivots.items():
    for row in g[name]:
        for col,px in enumerate(pos):
            row[col][4]=px
        # The lowered picker or axe tip can extend beyond the grounded feet.
        py=sorted(f[5] for f in row)[1]
        if name=='fruit_south':py=row[1][5]
        for f in row:f[5]=py
for i,x in enumerate([517,517,525,525]):g['gather_east'][i][1][4]=x
for i,x in enumerate([922,922,922,922]):g['forest_east'][i][2][4]=x if i>1 else g['forest_east'][i][2][4]
ppu=dict(fruit_north=141,fruit_south=163,combat_south=168,cook_south=169,
          fishing_north=150,fishing_south=158,shore_north=158)
text=['"""Original sprite sheet cells [x, y, width, height, foot_x, foot_y] in pixels.',
      'Each entry contains the scale in pixels per tile and four rows of three poses.',
      'The foot position is absolute within the atlas and independent of tool size.',
      '"""','','FRAMES = {']
for name,rows in sorted(g.items()):
    scale=ppu.get(name,148 if name.endswith('east') else 161 if name.endswith('north') else 170)
    text.append(f'    "{name}": ({scale}, [')
    for row in rows:
        text.append('        '+repr(row)+',')
    text.append('    ]),')
text.append('}')
assert len(g)==20
(root/'tools/trade_frames.py').write_text('\n'.join(text)+'\n',encoding='utf-8')
