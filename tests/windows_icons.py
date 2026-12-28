"""Check the x64 executable and its embedded icons in a published Windows ZIP."""

import sys
from pathlib import Path
from struct import unpack_from
from zipfile import ZipFile

with ZipFile(sys.argv[1]) as z:
    exe = z.read('Úklid.exe')
    ico = z.read('art/AppIcon.ico')
assert ico == Path('art/AppIcon.ico').read_bytes()


def unpack(fmt, offset):
    return unpack_from('<' + fmt, exe, offset)


pe = unpack('I', 60)[0]
assert exe[pe:pe + 4] == b'PE\x00\x00'
machine, nsects = unpack('HH', pe + 4)
assert machine == 0x8664
sections = pe + 24 + unpack('H', pe + 20)[0]
headers = range(sections, sections + 40 * nsects, 40)
s = next(i for i in headers if exe[i:i + 6] == b".rsrc\x00")
rva, _, base = unpack('III', s + 12)


def entries(offset):
    at = base + offset
    count = sum(unpack('HH', at + 12))
    pairs = (unpack('II', at + 16 + i * 8) for i in range(count))
    return {key: value & 0x7fffffff for key, value in pairs}


def read(node):
    item = next(iter(entries(node).values()))
    pos, size = unpack('II', base + item)
    start = base + pos - rva
    return exe[start:start + size]


tree = entries(0)
resources = entries(tree[3])
groups = entries(tree[14])
print('x64, RT_ICON', len(resources), 'RT_GROUP_ICON', list(groups))
group = read(groups[min(groups)])
assert group[:6] == ico[:6]
dims = []
for i in range(unpack_from('<H', ico, 4)[0]):
    size, ptr = unpack_from('<II', ico, 6 + 16 * i + 8)
    w, h, _, _, _, _, sz, idx = unpack_from('<BBBBHHIH', group, 6 + 14 * i)
    payload = read(resources[idx])
    assert w == h == ico[6 + 16 * i] == ico[7 + 16 * i]
    assert sz == size and payload == ico[ptr:ptr + size], (i, w, h, sz, size)
    dims.append(w or 256)
print('Embedded icons byte-identical to art/AppIcon.ico at:', dims)
assert len(resources) == len(dims) == 15
