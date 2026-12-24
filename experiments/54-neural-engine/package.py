import json
import struct
import subprocess
from pathlib import Path

HALF, INT, BOOL, STRING = 10, 23, 1, 2


def varint(n):
    n &= (1 << 64) - 1
    out = bytearray()
    while n > 127:
        out.append(n & 127 | 128)
        n >>= 7
    out.append(n)
    return bytes(out)


def number(field, n):
    return varint(field << 3) + varint(n)


def block(field, data):
    data = data.encode() if isinstance(data, str) else data
    return varint(field << 3 | 2) + varint(len(data)) + data


def entry(field, key, data):
    return block(field, block(1, key) + block(2, data))


def tensor_type(kind, shape):
    dimensions = b"".join(block(3, block(1, number(1, n))) for n in shape)
    return block(1, number(1, kind) + number(2, len(shape)) + dimensions)


def value(kind, shape, items):
    if kind == HALF:
        data = block(7, block(1, struct.pack(f"<{len(items)}e", *items)))
    elif kind == INT:
        data = block(2, block(1, b"".join(varint(n) for n in items)))
    elif kind == BOOL:
        data = block(3, block(1, b"".join(varint(n) for n in items)))
    else:
        data = block(4, b"".join(block(1, text) for text in items))
    return block(2, tensor_type(kind, shape)) + block(3, block(1, data))


class Model:
    def __init__(self):
        self.operations, self.inputs, self.outputs, self.shapes, self.count, self.known = [], [], [], {}, {}, {}

    def input(self, name, shape):
        self.shapes[name] = shape
        self.inputs.append(name)
        return name

    def constant(self, kind, shape, items):
        key = (kind, tuple(shape), tuple(items))
        if key not in self.known:
            name = self.known[key] = f"c{len(self.known)}"
            attributes = entry(5, "name", value(STRING, [], [name])) + entry(5, "val", value(kind, shape, items))
            self.operations.append(block(1, "const") + block(3, block(1, name) + block(2, tensor_type(kind, shape))) + attributes)
        return self.known[key]

    def half(self, item):
        return self.constant(HALF, [], [item])

    def add(self, kind, shape, result=HALF, name=None, **arguments):
        self.count[kind] = self.count.get(kind, 0) + 1
        name = name or f"v{sum(self.count.values())}"
        data = block(1, kind)
        for key, names in arguments.items():
            names = names if isinstance(names, list) else [names]
            data += entry(2, key, b"".join(block(1, block(1, one)) for one in names))
        data += block(3, block(1, name) + block(2, tensor_type(result, shape))) + entry(5, "name", value(STRING, [], [name]))
        self.operations.append(data)
        self.shapes[name] = shape
        return name

    def conv(self, x, weights, bias, name=None):
        n, _, h, w = self.shapes[x]
        flat = [item for row in weights for item in row]
        return self.add(
            "conv", [n, len(weights), h, w], name=name, x=x,
            weight=self.constant(HALF, [len(weights), len(weights[0]), 1, 1], flat),
            bias=self.constant(HALF, [len(bias)], bias),
            strides=self.constant(INT, [2], [1, 1]), dilations=self.constant(INT, [2], [1, 1]),
            pad=self.constant(INT, [4], [0, 0, 0, 0]), groups=self.constant(INT, [], [1]),
            pad_type=self.constant(STRING, [], ["valid"]),
        )

    def features(self, names):
        kind = lambda name: block(5, block(1, b"".join(varint(n) for n in self.shapes[name])) + number(2, 65552))
        return [block(1, name) + block(3, kind(name)) for name in names]

    def write(self, folder):
        inputs = b"".join(block(1, block(1, name) + block(2, tensor_type(HALF, self.shapes[name]))) for name in self.inputs)
        body = b"".join(block(2, name) for name in self.outputs) + b"".join(block(3, one) for one in self.operations)
        function = inputs + block(2, "CoreML7") + entry(3, "CoreML7", body)
        program = number(1, 1) + entry(2, "main", function)
        described = b"".join(block(1, one) for one in self.features(self.inputs)) + b"".join(block(10, one) for one in self.features(self.outputs))
        folder = Path(folder)
        data = folder / "Data" / "com.apple.CoreML"
        data.mkdir(parents=True, exist_ok=True)
        (data / "model.mlmodel").write_bytes(number(1, 8) + block(2, described) + block(502, program))
        identifier = "00000000-0000-0000-0000-000000000054"
        item = {"author": "com.apple.CoreML", "description": "", "name": "model.mlmodel", "path": "com.apple.CoreML/model.mlmodel"}
        manifest = {"fileFormatVersion": "1.0.0", "itemInfoEntries": {identifier: item}, "rootModelIdentifier": identifier}
        (folder / "Manifest.json").write_text(json.dumps(manifest))

    def compile(self, folder):
        self.write(folder)
        subprocess.run(["xcrun", "coremlcompiler", "compile", folder, str(Path(folder).parent)], check=True, stdout=subprocess.DEVNULL)
