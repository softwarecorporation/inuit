"""Run with Python 3 to rebuild the four original red/blue square fonts here."""

import gzip
from pathlib import Path
from struct import pack
from zlib import crc32, compress


def be(fmt, *values):
    return pack('>' + fmt, *values)


def checksum(data):
    return sum(int.from_bytes(data[i:i+4], 'big') for i in range(0, len(data), 4)) & 0xffffffff


def sfnt(tables):
    n = len(tables)
    selector = n.bit_length() - 1
    search = 16 << selector
    directory = be('I4H', 0x10000, n, search, selector, 16*n - search)
    body = b''
    for tag, data in sorted(tables.items()):
        offset = 12 + 16*n + len(body)
        if tag == 'head':
            adjustment = offset + 8
        directory += be('4sIII', tag.encode(), checksum(data), offset, len(data))
        body += data + bytes(-len(data) % 4)
    font = bytearray(directory + body)
    font[adjustment:adjustment+4] = be('I', (0xb1b0afba - checksum(font)) & 0xffffffff)
    return font


def names(kind):
    family = 'Inuit Test ' + kind.upper()
    full = family + ' Regular'
    strings = [family, 'Regular', full + ' 1.0', full, 'Version 1.0', full.replace(' ', '')]
    records = be('3H', 0, len(strings), 6 + 12*len(strings))
    storage = b''
    for index, value in enumerate(strings, 1):
        data = value.encode('utf-16-be')
        records += be('6H', 3, 1, 0x409, index, len(data), len(storage))
        storage += data
    return records + storage


def font(kind, code, colour, layers=()):
    # Empty .notdef and base glyph; only COLR references additional glyphs.
    glyphs = (b'', b'') + layers
    n = len(glyphs)
    loca = [0]
    for glyph in glyphs:
        loca.append(loca[-1] + len(glyph) // 2)
    em = 1024
    timestamp = 3786912000  # 2024-01-01, seconds since 1904
    cmap = be('7H', 4, 32, 0, 4, 4, 1, 0) + be('9H', code, 65535, 0, code, 65535,
                                              65537-code, 1, 0, 0)
    os2 = (be('5H', 4, em, 400, 5, 0) + bytes(32) + be('4I', 0, 1 << 28, 0, 0)
           + b'INUT' + be('8H', 0xc0, code, code, em, 0, 0, em, 0)
           + bytes(8) + be('5H', 0, em, 0, 32, 1))
    return sfnt({
        'head': be('4I2H2Q4h5H', 0x10000, 0x10000, 0, 0x5f0f3cf5, 3, em, timestamp,
                   timestamp, 0, 0, em, em, 0, 8, 2, 0, 0),
        'hhea': be('I16H', 0x10000, em, 0, 0, em, 0, 0, em, 1, 0, 0, 0, 0, 0, 0, 0, n),
        'hmtx': b''.join(be('HH', em, 512 if i == 3 else 0) for i in range(n)),
        'maxp': be('I6H', 0x10000, n, 4, 1, 0, 0, 1) + bytes(16),
        'name': names(kind),
        'post': be('IIhh', 0x30000, 0, -100, 50) + bytes(20),
        'OS/2': os2,
        'cmap': be('4HI', 0, 1, 3, 1, 12) + cmap,
        'glyf': b''.join(glyphs) or b'\0',
        'loca': be(f'{n+1}H', *loca),
        **colour,
    })


def rectangle(x):
    # Clockwise corners, all on curve, with signed 16-bit coordinate deltas.
    return (be('7H', 1, x, 0, x+512, 1024, 3, 0) + bytes([1]*4)
            + be('8h', x, 0, 512, 0, 0, 1024, 0, -1024))


def png():
    def chunk(tag, data):
        return be('I', len(data)) + tag + data + be('I', crc32(tag + data))
    row = b'\0' + b'\xff\0\0\xff'*32 + b'\0\0\xff\xff'*32
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', be('II5B', 64, 64, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', compress(row*64, 9)) + chunk(b'IEND', b''))


def jpeg():
    # Baseline JFIF. Each constant 8x8 block needs only a DC difference and
    # an end-of-block code. Quantizer 8 cancels the DCT's DC scale factor.
    def segment(marker, data):
        return be('BBH', 255, marker, len(data)+2) + data
    header = (b'\xff\xd8' + segment(0xe0, b'JFIF\0\x01\x01\0\0\x01\0\x01\0\0')
              + segment(0xdb, b'\0' + bytes([8])*64)
              + segment(0xc0, be('BHHB', 8, 64, 64, 3) + bytes([1,17,0, 2,17,0, 3,17,0]))
              + segment(0xc4, bytes([0,0,0,0,9]) + bytes(12) + bytes(range(9))
                        + bytes([16,1]) + bytes(16))
              + segment(0xda, bytes([3, 1,0, 2,0, 3,0, 0,63,0])))
    previous = (128, 128, 128)
    bits = ''
    for pixel in ([(76, 85, 255)]*4 + [(29, 255, 107)]*4)*8:
        for value, old in zip(pixel, previous):
            delta = value - old
            size = delta.bit_length()
            bits += f'{size:04b}'
            if size:
                magnitude = delta if delta > 0 else delta + (1 << size) - 1
                bits += f'{magnitude:0{size}b}'
            bits += '0'
        previous = pixel
    bits += '1' * (-len(bits) % 8)
    scan = int(bits, 2).to_bytes(len(bits)//8, 'big').replace(b'\xff', b'\xff\0')
    return header + scan + b'\xff\xd9'


def build():
    yield 'colr', 0xe001, {
        'COLR': be('HHIIH', 0, 1, 14, 20, 2) + be('7H', 1, 0, 2, 2, 0, 3, 1),
        'CPAL': be('4HIH', 0, 2, 1, 2, 14, 0) + bytes([0,0,255,255, 255,0,0,255]),
    }, (rectangle(0), rectangle(512))

    image = png()
    record = be('5BI', 64, 64, 0, 64, 64, len(image)) + image
    metrics = be('3B', 64, 0, 64) + bytes(4) + be('B', 64) + bytes(4)
    yield 'cbdt', 0xe002, {
        'CBDT': be('I', 0x30000) + record,
        'CBLC': (be('6I', 0x30000, 1, 56, 24, 1, 0) + metrics + bytes(12)
                 + be('2H4B', 1, 1, 64, 64, 32, 1) + be('HHI', 1, 1, 8)
                 + be('HHIII', 1, 17, 4, 0, len(record))),
    }

    svg = (b'<svg xmlns="http://www.w3.org/2000/svg"><g id="glyph1">'
           b'<rect y="-1024" width="512" height="1024" fill="red"/>'
           b'<rect x="512" y="-1024" width="512" height="1024" fill="blue"/></g></svg>')
    svg = gzip.compress(svg, mtime=0)
    yield 'svg', 0xe003, {'SVG ': be('HII3HII', 0, 10, 0, 1, 1, 1, 14, len(svg)) + svg}

    record = bytes(4) + b'jpg ' + jpeg()
    yield 'sbix', 0xe004, {
        'sbix': be('HHIIHHIII', 1, 1, 1, 12, 64, 72, 16, 16, 16+len(record)) + record,
    }


if __name__ == '__main__':
    for args in build():
        Path(__file__).with_name(args[0] + '.ttf').write_bytes(font(*args))
