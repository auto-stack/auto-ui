"""Offline, lossless storage of an AGE GLB or a variant of a shared GLB.

pack   input.glb output.af9 [--base template.af9]
unpack input.af9 output.glb [--base template.af9]

The standalone template includes all geometry, textures and metadata. Patches
are bound to its exact decoded bytes. AGE loads regular GLBs after installation.
Only NumPy and the standard library are required for either direction.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct
import zlib

import numpy as np


MAGIC = b'AGEFACE9'
HEADER = struct.Struct('<8s32s32sI')
LIMIT = 128 * 1024 * 1024
EMPTY = bytes(32)
RAW, COPY, SHUFFLE, MASK, XOR, XOR_MASK = range(6)


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def layout(data):
    """Return header length, actor and packed buffer boundaries/row strides."""
    require(28 <= len(data) <= LIMIT, 'Unexpected GLB length')
    magic, version, length, size, kind = struct.unpack_from('<4sIIII', data)
    start = 28 + size
    require(magic == b'glTF' and version == 2 and kind == 0x4e4f534a and
            start <= len(data) and start <= length <= LIMIT and size <= 1 << 20, 'Bad GLB header')
    binary, kind = struct.unpack_from('<II', data, start-8)
    doc = json.loads(bytes(data[20:20+size]))
    require(kind == 0x004e4942 and length == start+binary and
            doc['buffers'] == [dict(byteLength=binary)], 'Expected one embedded GLB buffer')
    widths = {}
    for acc in doc['accessors']:
        w = {5126:4, 5125:4, 5121:1}[acc['componentType']]
        w *= {'SCALAR':1, 'VEC2':2, 'VEC3':3, 'VEC4':4, 'MAT4':16}[acc['type']]
        key = acc['bufferView']
        require(key not in widths and not acc.get('byteOffset') and not acc.get('sparse')
                and doc['bufferViews'][key]['byteLength'] == acc['count']*w,
                'Only dense, individually packed GLB accessors are supported')
        widths[key] = w
    rows = []
    pos = 0
    for i, view in enumerate(doc['bufferViews']):
        size = view['byteLength']
        require(view['buffer'] == 0 and not view.get('byteStride') and
                view.get('byteOffset', 0) == pos and type(size) is int and size > 0,
                'Unexpected GLB buffer layout')
        end = pos + (size+3)//4*4
        rows.append((start+pos, start+end, widths.get(i, 0) if size % 4 == 0 else 0))
        pos = end
    require(rows and pos == binary, 'Empty or unused GLB buffer')
    return start, doc['nodes'][0]['name'], rows


def base_info(base):
    if base is None:
        return EMPTY, None, []
    _, actor, rows = layout(base)
    require(rows[-1][1] == len(base), 'Wrong template length')
    return sha256(base).digest(), actor, rows


def prior(base, rows, i, width, size):
    if i < len(rows):
        a, b, w = rows[i]
        if w == width:
            return memoryview(base)[a:min(b, a+size)]
    return memoryview(b'')


def residual(matrix, ref):
    if len(ref):
        sub = np.frombuffer(ref, np.uint8).reshape(-1, matrix.shape[1])
        matrix[:len(sub)] ^= sub


def pack(blob, base=None):
    """Transpose each attribute to byte planes. Omit unchanged rows exactly.

    XOR acts on bytes so even signed zeroes and tiny morphs round-trip. The
    presence mask also works for standalone bases, where prior values are 0.
    """
    start, actor, rows = layout(blob)
    signature, name, template = base_info(base)
    require(rows[-1][1] == len(blob) and (not template or name == actor), 'Wrong GLB or template')
    payload = bytearray(blob[:start])
    for i, (a, b, w) in enumerate(rows):
        ref = prior(base, template, i, w, b-a)
        src = memoryview(blob)[a:b]
        if src == ref:
            payload.append(COPY)
        elif not w:  # Keep already compressed texture bytes, including padding.
            payload.append(RAW)
            payload.extend(src)
        else:
            mat = np.frombuffer(src, np.uint8).reshape(-1, w).copy()
            residual(mat, ref)
            take = (mat != 0).any(1)
            # XOR of unrelated rows may cost more than storing raw values.
            if len(ref) and take.mean() > .94:
                residual(mat, ref)
                ref = None
                take = (mat != 0).any(1)
            sparse = take.mean() < .90
            payload.append((XOR if ref else SHUFFLE) + int(sparse))
            if sparse:
                payload.extend(np.packbits(take).tobytes())
                mat = mat[take]
            payload.extend(mat.T.tobytes())
    require(len(payload) <= LIMIT, 'Packed payload too large')
    header = HEADER.pack(MAGIC, signature, sha256(blob).digest(), len(payload))
    return header + zlib.compress(payload, 6)


def unpack(packet, base=None):
    require(HEADER.size < len(packet) < 2*LIMIT, 'Bad AGE face archive size')
    magic, signature, expected, length = HEADER.unpack_from(packet)
    actual, name, template = base_info(base)
    require(magic == MAGIC and signature == actual and length <= LIMIT,
            'Unexpected archive or shared base hash')
    codec = zlib.decompressobj()
    try:
        buf = memoryview(codec.decompress(packet[HEADER.size:], length+1))
    except zlib.error as e:
        raise ValueError('Corrupt compressed face data') from e
    require(codec.eof and not codec.unused_data and len(buf) == length, 'Invalid compressed face data')
    pos, actor, rows = layout(buf)
    require(not template or actor == name, 'Wrong template actor')
    blob = bytearray(buf[:pos])

    def read(n):
        nonlocal pos
        require(0 <= n <= len(buf)-pos, 'Truncated attribute data')
        data = buf[pos:pos+n]
        pos += n
        return data

    for i, (a, b, w) in enumerate(rows):
        mode = read(1)[0]
        ref = prior(base, template, i, w, b-a)
        if mode == COPY:
            require(len(ref) == b-a, 'Missing shared data')
            blob.extend(ref)
        elif mode == RAW:
            blob.extend(read(b-a))
        else:
            require(w and mode in (SHUFFLE, MASK, XOR, XOR_MASK), 'Invalid attribute coding')
            count = (b-a)//w
            if mode in (MASK, XOR_MASK):
                bits = np.frombuffer(read((count+7)//8), np.uint8)
                take = np.unpackbits(bits, count=count).astype(bool)
                mat = np.zeros((count, w), np.uint8)
                mat[take] = np.frombuffer(read(int(take.sum())*w), np.uint8).reshape(w, -1).T
            else:
                mat = np.frombuffer(read(b-a), np.uint8).reshape(w, count).T.copy()
            if mode in (XOR, XOR_MASK):
                require(len(ref) > 0, 'Missing shared rows')
                residual(mat, ref)
            blob.extend(mat.tobytes())
    require(pos == len(buf) and sha256(blob).digest() == expected, 'Reconstructed GLB hash mismatch')
    return bytes(blob)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=['pack', 'unpack'])
    parser.add_argument('source', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--base', type=Path, help='Standalone .af9 or .glb')
    args = parser.parse_args()
    base = args.base.read_bytes() if args.base else None
    if base and base.startswith(MAGIC):
        base = unpack(base)
    source = args.source.read_bytes()
    if args.operation == 'pack':
        data = pack(source, base)
        require(unpack(data, base) == source, 'Round-trip failed')
    else:
        data = unpack(source, base)
    with args.output.open('xb') as f:
        f.write(data)
    print(args.output, len(data), sha256(data).hexdigest())


if __name__ == '__main__':
    main()
