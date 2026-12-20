"""Build the original Relay service unit and energy prism. Run with Python 3.10+.

No asset inputs, add-ons or external programs. Dimensions in mm, +Y up, +Z front.
"""
import json
from math import cos, sin, sqrt, pi, tau, radians
from pathlib import Path
import struct
import zlib

OUT = Path(__file__).resolve().parents[1] / "assets"
X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)


def add(p, v):
    return tuple(a + b for a, b in zip(p, v))


def mul(p, k):
    return tuple(a * k for a in p)


def cross(a, b):
    return tuple(a[i - 2] * b[i - 1] - b[i - 2] * a[i - 1] for i in range(3))


def unit(v):
    return mul(v, 1 / sqrt(sum(a * a for a in v)))


def png(n, sample):
    """RGB8, no metadata. Horizontal differencing keeps flat colour fields small."""
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    rows = bytearray()
    for y in range(n):
        prev = (0, 0, 0)
        rows.append(1)
        for x in range(n):
            pixel = tuple(max(0, min(255, int(v))) for v in sample(x, y))
            rows.extend((a - b) & 255 for a, b in zip(pixel, prev))
            prev = pixel
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


# Sixteen hand-authored swatches. RGB is sRGB, roughness and metallic are linear.
IVORY, ORANGE, INK, SLATE, GLASS, CYAN, PEARL, AMBER = range(8)
RUBBER, ALLOY, STRIPE, BATTERY, VENT, CROSS, TEAL, RED = range(8, 16)
SWATCHES = [
    (231, 230, 217, 100, 30), (248, 105, 26, 98, 44), (24, 34, 43, 128, 70),
    (72, 91, 103, 117, 150), (9, 34, 48, 49, 47), (70, 250, 252, 60, 0),
    (228, 255, 247, 95, 0), (255, 175, 34, 86, 0), (27, 33, 37, 213, 0),
    (169, 188, 191, 75, 197), (33, 39, 45, 129, 43), (27, 44, 55, 127, 66),
    (48, 68, 79, 143, 110), (247, 98, 23, 121, 51), (13, 148, 158, 116, 40),
    (252, 64, 22, 135, 11),
]


def atlas(channel):
    def texel(x, y):
        tile = y // 64 * 4 + x // 64
        u, v = (x % 64 - 32) / 26, (y % 64 - 32) / 26
        a, b = abs(u), abs(v)
        if tile == STRIPE and (x + y) % 24 < 12:
            tile = ORANGE
        elif tile == VENT and a < .82 and b < .82 and y % 10 < 5:
            tile = INK
        elif tile == CROSS and min(a, b) < .19 and max(a, b) < .62:
            tile = IVORY
        elif tile == BATTERY:
            if .74 < u < .88 and b < .16 or a < .75 and b < .43 and (a > .66 or b > .35):
                tile = IVORY
            if b < .26 and a < .57 and (x - 17) % 8 < 6:
                tile = CYAN if u < .28 else SLATE
        r, g, blue, rough, metal = SWATCHES[tile]
        wear = 0
        if tile in (IVORY, ORANGE, ALLOY, SLATE, RUBBER):
            if .87 < max(a, b) < .94:
                wear = 12
            if (x * 71 + y * 41 + x * y * 7) % 263 < 7:
                wear += 19
        if channel == "orm":
            return 255, rough + wear, metal
        if channel == "glow":
            return (r, g, blue) if tile in (CYAN, PEARL, AMBER, RED) else (0, 0, 0)
        if tile == GLASS:
            sheen = 7 * (1 - v) + 7 * max(0, 1 - abs(u - v + .49) * 6)
            return r, g + sheen, blue + sheen
        return r - wear, g - wear, blue - wear

    return png(256, texel)


class Mesh:
    def __init__(self):
        self.pos, self.norm, self.uv, self.indices, self.joints = [], [], [], [], []
        self.bone = 0

    def vertex(self, p, n, uv, tile):
        self.pos.append(mul(p, .001))
        self.norm.append(n)
        if tile is not None:
            uv = tuple((a + .09 + .82 * t) / 4 for a, t in zip((tile % 4, tile // 4), uv))
        self.uv.append(uv)
        self.joints.append((self.bone, 0, 0, 0))

    def box(self, center, size, tile, radius=0):
        half = mul(size, .5)
        core = [h - radius for h in half]
        assert min(core) > 0
        for axis in range(3):
            j, k = (axis + 1) % 3, (axis + 2) % 3
            for sign in (-1, 1):
                steps = (0, 1, 2, 3) if radius else (0, 3)
                for y in steps:
                    for x in steps:
                        p = [0, 0, 0]
                        p[axis] = sign * half[axis]
                        p[j] = sign * (-half[j], -core[j], core[j], half[j])[x]
                        p[k] = (-half[k], -core[k], core[k], half[k])[y]
                        uv = .5 + sign * p[j] / size[j], .5 - p[k] / size[k]
                        n = mul((X, Y, Z)[axis], sign)
                        if radius:
                            q = [max(-h, min(a, h)) for a, h in zip(p, core)]
                            n = unit(add(p, mul(q, -1)))
                            p = add(q, mul(n, radius))
                        i = len(self.pos)
                        self.vertex(add(center, p), n, uv, tile)
                        if x != 3 and y != 3:
                            b = i + len(steps)
                            self.indices.extend((i, i+1, b+1, i, b+1, b))

    def drum(self, center, axis, radius, length, tile, sides=16):
        d = (X, Y, Z)[axis]
        a, b = (X, Y, Z)[(axis+1) % 3], (X, Y, Z)[(axis+2) % 3]
        for sign in (-1, 1):
            cap = add(center, mul(d, sign * length / 2))
            start = len(self.pos)
            for k in range(sides + 1):
                angle = (k % sides) * tau / sides
                radial = add(mul(a, cos(angle)), mul(b, sin(angle)))
                self.vertex(add(cap, mul(radial, radius)), radial, (k / sides, (1-sign)/2), tile)
                if sign == 1 and k < sides:
                    i = start + k
                    j = i - sides - 1
                    self.indices.extend((j, j+1, i+1, j, i+1, i))
        for sign in (-1, 1):
            cap = add(center, mul(d, sign * length / 2))
            n = mul(d, sign)
            i = len(self.pos)
            self.vertex(cap, n, (.5, .5), tile)
            for k in range(sides):
                angle = k * tau / sides
                x, y = cos(angle), sin(angle) * sign
                self.vertex(add(cap, add(mul(a, radius*x), mul(b, radius*y))), n,
                            (.5+.5*x, .5-.5*y), tile)
                self.indices.extend((i, i+1+k, i+1+(k+1) % sides))


# Named pivots in bind space. The mesh carries no node transform.
BONES = [
    ("base", None, (0, 0, 0)), ("chest", 0, (0, 515, 0)), ("head", 1, (0, 1145, 0)),
    ("arm", 1, (350, 995, 0)), ("forearm", 3, (350, 788, 20)), ("hand", 4, (350, 550, 90)),
    ("arm_r", 1, (-350, 995, 0)), ("forearm_r", 6, (-350, 788, 20)), ("hand_r", 7, (-350, 550, 90)),
]


def charger():
    m = Mesh()
    box, drum = m.box, m.drum
    # Twin drive pods, a sprung waist and two charging contacts.
    box((0, 245, 0), (394, 285, 416), INK, 55)
    box((0, 359, 0), (486, 138, 451), IVORY, 40)
    box((0, 319, 218), (314, 48, 35), INK)
    for side in (-1, 1):
        x = side * 237
        drum((x, 184, 0), 0, 184, 131, RUBBER, 24)
        drum((side * 303, 184, 0), 0, 136, 15, SLATE)
        drum((side * 313, 184, 0), 0, 102, 14, ORANGE)
        drum((side * 323, 184, 0), 0, 61, 12, INK)
        drum((side * 330, 184, 0), 0, 31, 8, CYAN)
        box((side * 105, 320, 239), (74, 20, 12), AMBER)
        box((side * 128, 192, 200), (48, 58, 28), ALLOY)
    for i in range(5):
        drum((0, 431 + 25*i, 0), 1, 141 if i % 2 else 161, 27, SLATE if i % 2 else INK)
    m.bone = 1
    box((0, 631, 0), (365, 212, 360), ORANGE, 50)
    box((0, 685, 166), (236, 73, 45), STRIPE)
    box((0, 883, -138), (341, 411, 236), SLATE, 53)
    box((0, 878, -256), (247, 240, 19), VENT)
    box((0, 911, 0), (516, 386, 405), IVORY, 59)
    box((0, 922, 191), (404, 242, 69), ORANGE, 30)
    box((0, 941, 229), (245, 132, 18), BATTERY)
    for s in (-1, 1):
        box((152*s, 934, 229), (24, 102, 14), SLATE)
        box((61*s, 806, 218), (72, 11, 23), CYAN)
        box((224*s, 785, 99), (59, 104, 156), INK, 15)
    drum((0, 1118, 0), 1, 152, 71, INK)
    drum((0, 1124, 0), 1, 156, 19, CYAN)
    m.bone = 2
    box((0, 1346, 0), (554, 368, 424), IVORY, 78)
    box((0, 1366, 175), (521, 288, 136), INK, 60)
    box((0, 1366, 218), (484, 254, 82), GLASS, 40)
    box((0, 1202, 168), (263, 63, 91), SLATE, 22)
    box((0, 1200, 215), (144, 25, 11), VENT)
    box((0, 1529, 5), (216, 40, 108), INK, 16)
    box((0, 1570, 5), (164, 60, 88), AMBER, 23)
    for s in (-1, 1):
        box((s*102, 1379, 261), (58, 112, 19), CYAN, 9)
        box((s*102, 1405, 272), (31, 24, 6), PEARL)
        box((s*28, 1302, 261), (51, 12, 11), CYAN)
        box((s*57, 1311, 261), (13, 19, 11), CYAN)
        drum((s*274, 1347, 0), 0, 105, 36, INK)
        drum((s*296, 1347, 0), 0, 85, 26, ORANGE)
        drum((s*311, 1347, 0), 0, 53, 12, IVORY)
    for s in (-1, 1):
        x = s * 350
        m.bone = 3 if s > 0 else 6
        drum((s*318, 995, 0), 0, 98, 179, SLATE)
        box((x, 976, 0), (200, 218, 238), ORANGE, 55)
        box((x, 1000, 116), (112, 93, 15), CROSS)
        box((x, 853, 16), (118, 144, 127), INK, 31)
        m.bone += 1
        drum((x, 788, 20), 0, 83, 174, ALLOY)
        drum((s*442, 788, 20), 0, 53, 14, INK)
        box((x, 677, 52), (184, 169, 183), IVORY, 38)
        box((x, 674, 142), (114, 66, 11), TEAL)
        box((x, 674, 150), (57, 13, 8), CYAN)
        drum((x, 582, 84), 1, 71, 61, INK)
        m.bone += 1
        box((x, 536, 90), (148, 96, 154), SLATE, 31)
        for dx in (-47, 47):
            box((x+dx, 464, 111), (46, 104, 92), ORANGE, 16)
            box((x+dx, 441, 151), (40, 54, 27), RUBBER)
        box((x-69*s, 516, 162), (49, 76, 50), INK, 19)
    return m


def crystal():
    mesh = Mesh()
    # Facet normals and an alternating atlas offset give the two faces of each
    # cut different caustic bands. The tips are single triangles, never quads.
    def face(a, b, c, band):
        normal = unit(cross(add(b, mul(a,-1)), add(c, mul(a,-1))))
        start = len(mesh.pos)
        for p in (a,b,c):
            mesh.vertex(p,normal,(band/4+.125+p[0]/1400, .96-.92*p[1]/500),None)
        mesh.indices.extend((start,start+1,start+2))

    def ring(i, radius, height, shift=0):
        angle = (i+shift)*tau/7
        return (radius*cos(angle), height, -radius*sin(angle))

    for i in range(7):
        a,b = ring(i,91,96),ring(i+1,91,96)
        c,d = ring(i,111,340,.35),ring(i+1,111,340,.35)
        face((0,0,0),b,a,i%4)
        face(a,b,c,i%4)
        face(b,d,c,(i+1)%4)
        face(c,d,(0,500,0),(i+2)%4)
    return mesh


def prism_color(x, y):
    u, v = (x%32)/32, y/128
    f = (.62, .25, .88, .36)[x//32] + .11*sin(11*u+6*v)
    f += .36*max(0,1-abs(v-.32+.29*u)*30) + .35*(1-v)
    return (max(0, f-.9)*470, 77+150*f, 137+123*f)


class Gltf:
    def __init__(self, mesh, name, skin=False):
        self.bin = bytearray()
        self.doc = {
            "asset": {"version": "2.0", "generator": "Relay / make_assets.py"},
            "scene": 0, "scenes": [{"name":name, "nodes":[0]}],
            "nodes": [{"name":name, "mesh":0}], "bufferViews":[], "accessors":[],
            "images":[], "textures":[],
            "samplers":[{"magFilter":9729, "minFilter":9987, "wrapS":33071, "wrapT":33071}],
        }
        attrs = {
            "POSITION": self.attr(mesh.pos, "VEC3", bounds=True, target=34962),
            "NORMAL": self.attr(mesh.norm, "VEC3", target=34962),
            "TEXCOORD_0": self.attr(mesh.uv, "VEC2", target=34962),
        }
        if skin:
            attrs["JOINTS_0"] = self.attr(mesh.joints, "VEC4", "B", target=34962)
            attrs["WEIGHTS_0"] = self.attr([(255,0,0,0)]*len(mesh.pos), "VEC4", "B", target=34962)
            self.doc["accessors"][-1]["normalized"] = True
            self.rig()
        indices = self.attr([(i,) for i in mesh.indices], "SCALAR", "H", target=34963)
        self.doc["meshes"] = [{"name": name, "primitives":[
            {"attributes":attrs, "indices":indices, "material":0, "mode":4}
        ]}]
        if skin:
            albedo, mr, emit = [self.texture(atlas(k)) for k in ("color", "orm", "glow")]
            pbr = {"baseColorTexture":albedo, "metallicRoughnessTexture":mr}
        else:
            emit = self.texture(png(128, prism_color), "crystal.png")
            pbr = {"baseColorTexture":emit, "metallicFactor":.15, "roughnessFactor":.19}
        self.doc["materials"] = [{"name": name+" Finish", "pbrMetallicRoughness":pbr,
            "emissiveTexture":emit, "emissiveFactor":[1,1,1] if skin else [.24,.85,1.]}]

    def view(self, data, target=None):
        self.bin.extend(bytes(-len(self.bin)%4))
        view = {"buffer":0, "byteOffset":len(self.bin), "byteLength":len(data)}
        if target:
            view["target"] = target
        self.doc["bufferViews"].append(view)
        self.bin.extend(data)
        return len(self.doc["bufferViews"])-1

    def attr(self, rows, shape, fmt="f", bounds=False, target=None):
        packer = struct.Struct("<"+fmt*len(rows[0]))
        raw = b"".join(packer.pack(*row) for row in rows)
        a = {"bufferView":self.view(raw,target), "type":shape, "count":len(rows),
             "componentType":{"B":5121, "H":5123, "f":5126}[fmt]}
        if bounds:
            # Bounds must describe the actual packed float32 values.
            cols = list(zip(*packer.iter_unpack(raw)))
            a.update(min=list(map(min,cols)), max=list(map(max,cols)))
        self.doc["accessors"].append(a)
        return len(self.doc["accessors"])-1

    def texture(self, data, file=None):
        if file:
            (OUT/file).write_bytes(data)
            image = {"uri":file}
        else:
            image = {"bufferView":self.view(data), "mimeType":"image/png"}
        i = len(self.doc["images"])
        self.doc["images"].append(image)
        self.doc["textures"].append({"sampler":0,"source":i})
        return {"index":i}

    def rig(self):
        nodes = self.doc["nodes"]
        nodes[0]["skin"]=0
        self.doc["scenes"][0]["nodes"].append(1)
        inverse = []
        for j, (name, parent, point) in enumerate(BONES):
            local = point
            if parent is not None:
                local = add(point, mul(BONES[parent][2], -1))
                nodes[parent+1].setdefault("children",[]).append(j+1)
            nodes.append({"name":name, "translation":mul(local,.001)})
            inverse.append((1,0,0,0, 0,1,0,0, 0,0,1,0, *mul(point,-.001), 1))
        self.doc["skins"] = [{"name":"Service linkage", "skeleton":1,
            "joints":list(range(1,len(nodes))), "inverseBindMatrices":self.attr(inverse,"MAT4")}]
        self.doc["animations"]=[]
        self.clip("idle",3.2,[
            ("chest",Y,[0,3,1,-3,0]), ("head",Y,[0,10,3,-13,0]),
            ("head",X,[0,2,-3,1,0]), ("forearm",X,[0,-7,-2,-4,0]),
            ("forearm_r",X,[0,-3,-6,-2,0]),
        ])
        self.clip("wave",2.4,[
            ("chest",Y,[0,-4,-8,-7,-6,-7,-6,-2,0]),
            ("arm",Z,[0,38,81,79,78,80,80,38,0]),
            ("forearm",Z,[0,42,73,117,72,119,78,42,0]),
            ("hand",Z,[0,12,3,18,-11,18,-9,4,0]),
            ("head",Z,[0,-2,-7,-8,-3,-8,-7,-2,0]),
            ("forearm_r",X,[0,-3,-7,-9,-8,-10,-8,-4,0]),
        ])

    def clip(self, name, duration, rotations):
        # LINEAR quaternion curves, composed per node before export. Endpoints
        # coincide so the host can play the clip repeatedly with no pose jump.
        count=len(rotations[0][2])
        time=self.attr([(i*duration/(count-1),) for i in range(count)],"SCALAR",bounds=True)
        def compose(p,q):
            a,b,c,d=p
            x,y,z,w=q
            return d*x+a*w+b*z-c*y, d*y-a*z+b*w+c*x, d*z+a*y-b*x+c*w, d*w-a*x-b*y-c*z

        tracks={}
        for bone,axis,degrees in rotations:
            track=tracks.setdefault(bone,[(0,0,0,1)]*count)
            assert len(degrees)==count and degrees[0]==degrees[-1]
            for i,degree in enumerate(degrees):
                t=radians(degree)*.5
                track[i]=compose(track[i],(*mul(axis,sin(t)),cos(t)))
        channels,samplers=[],[]
        for bone,values in tracks.items():
            node=next(i for i,n in enumerate(self.doc["nodes"]) if n["name"]==bone)
            channels.append({"sampler":len(samplers),"target":{"node":node,"path":"rotation"}})
            samplers.append({"input":time,"output":self.attr(values,"VEC4"),"interpolation":"LINEAR"})
        self.doc["animations"].append({"name":name,"channels":channels,"samplers":samplers})

    def save(self, name, glb):
        self.doc["buffers"]=[{"byteLength":len(self.bin)}]
        if not glb:
            self.doc["buffers"][0]["uri"]=name+".bin"
            (OUT/(name+".bin")).write_bytes(self.bin)
            (OUT/(name+".gltf")).write_text(json.dumps(self.doc,indent=2),encoding="utf8")
            return
        payload=json.dumps(self.doc,separators=(",",":")).encode("utf8")
        payload+=b" "*(-len(payload)%4)
        self.bin.extend(bytes(-len(self.bin)%4))
        header=struct.pack("<4sIIII",b"glTF",2,28+len(payload)+len(self.bin),len(payload),0x4E4F534A)
        (OUT/(name+".glb")).write_bytes(header+payload+struct.pack("<I4s",len(self.bin),b"BIN\0")+self.bin)


if __name__=="__main__":
    OUT.mkdir(exist_ok=True)
    for file,mesh,skin in [("charger",charger(),True),("crystal",crystal(),False)]:
        for i in range(0,len(mesh.indices),3):
            tri=mesh.indices[i:i+3]
            a,b,c=[mesh.pos[j] for j in tri]
            n=cross(add(b,mul(a,-1)),add(c,mul(a,-1)))
            assert all(sum(x*y for x,y in zip(n,mesh.norm[j]))>0 for j in tri)
        Gltf(mesh,file,skin).save(file,skin)
        print(file,len(mesh.pos),"vertices",len(mesh.indices)//3,"triangles",
              [(round(min(d),4),round(max(d),4)) for d in zip(*mesh.pos)])
