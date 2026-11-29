import os
import struct
import sys
import tarfile

SUBSTITUTES = [b'"', b'\\', b'{', b'}', b'[', b']', b',', b':', b' ', b'\n', b'\t', b'\r', b'0', b'1', b'9',
               b'-', b'+', b'.', b'e', b'E', b't', b'f', b'n', b'u', b'\x00', b'\x1f', b'\x7f', b'\x80',
               b'\xc3', b'\xff']
INSERTS = [b'"', b'\\', b'\n', b' ', b'1', b'.', b'-', b',', b'\x01', b'\xff']

DOCS = [
    b'{"a":1,"b":[true,false,null],"c":{"d":"x\\ny","e":-12.5e+3,"f":0},"g":[],"h":{}}',
    b'[\n  1,\n  2.25,\n\t"three",\r\n  {"k": [ -0, 0.5, 1E5, 1e-5 ]},\n  null\n]\n',
    b'["\\u00e9\\ud83d\\ude00\\ud83dx\\ude00\\u0041\\"\\\\\\/\\b\\f\\n\\r\\t", "plain", "", "\xc3\xa9\xf0\x9f\x98\x80"]',
    b'[0,-0,1,12,123,1234,12345678,123456789012,12345678901234567890,0.1,1.5,12345.6789,0.000001,1e400,-1e400,'
    b'123456789012345678,9007199254740993,1.7976931348623157e308,5e-324,2.2250738585072014e-308]',
    b'{"deep":{"x":{"y":{"z":[1,[2,[3,[4,[5]]]]]}}},"t":true,"f":false,"n":null,"s":"a\\u0000b"}',
    b'   \n\t {"spaced"   :   [ 1 ,\n 2 , 3 ]   ,   "o" : { } }  \n\n',
    b'[[],[[]],[[],[]],{},{"a":{}},{"a":[]},[{}],[{"a":[{}]}]]',
    b'"just a string"',
    b'12345',
    b'-1.5e-3',
    b'true',
    b'null',
]


def nested(depth, leaf=b'1', closing=True):
    return b'[' * depth + leaf + b']' * depth


def nested_obj(depth):
    return b'{"a":' * depth + b'1' + b'}' * depth


EXTRA = [nested(198), nested(199), nested(200), nested(201), nested(202), nested(199, b''), nested(200, b''),
         nested(200, b'[]'), nested_obj(198), nested_obj(199), nested_obj(200), nested_obj(201),
         b'[' * 205, b'{"a":' * 205]


def mutants(doc, full):
    yield doc
    for i in range(len(doc) + 1):
        yield doc[:i]
    step = 1 if full else max(1, len(doc) // 40)
    for i in range(0, len(doc), step):
        yield doc[:i] + doc[i + 1:]
        for b in SUBSTITUTES:
            yield doc[:i] + b + doc[i + 1:]
        for b in INSERTS:
            yield doc[:i] + b + doc[i:]


def suite_docs(tgz):
    out = []
    if not os.path.exists(tgz):
        return out
    with tarfile.open(tgz) as tf:
        for m in tf.getmembers():
            if m.isfile() and m.name.endswith(".json") and "/test_parsing/" in m.name:
                out.append(tf.extractfile(m).read())
    return out


def main():
    out_path = sys.argv[1]
    suite = suite_docs(sys.argv[2]) if len(sys.argv) > 2 else []
    count = 0
    with open(out_path, "wb") as f:
        def emit(d):
            nonlocal count
            f.write(struct.pack("<I", len(d)))
            f.write(d)
            count += 1
        for d in DOCS:
            for m in mutants(d, True):
                emit(m)
        for d in EXTRA:
            for m in mutants(d, False):
                emit(m)
        for d in suite:
            emit(d)
            if len(d) < 400:
                for m in mutants(d, False):
                    emit(m)
    print("documents", count)


main()
