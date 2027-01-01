"""Correctness: the Firn result of a case against the reference result."""
import io

from PIL import Image, ImageChops, ImageStat

# Decoders may round the inverse DCT and the chroma upsampling differently.
MAX_MEAN_PIXEL_DIFF = 1.0
# The deflate levels of two libraries are not the same algorithm.
MAX_SIZE_RATIO = 1.15
MAX_ENCODE_LOSS = 0.5


def read(path):
    with open(path, "rb") as f:
        return f.read()


def mean_diff(a, b):
    return max(ImageStat.Stat(ImageChops.difference(a, b)).mean)


def verdict(case, firn_check, ref_check, firn_dump, ref_dump, source):
    """Returns '' when the two agree, else what differs."""
    if case.check == "equal":
        return "" if firn_check == ref_check else "check %d != %d" % (firn_check, ref_check)
    if case.check == "size":
        ratio = firn_check / ref_check
        return "" if 0 < ratio <= MAX_SIZE_RATIO else "compressed %.2fx of the reference" % ratio
    if case.check == "pixels":
        a, b = read(firn_dump), read(ref_dump)
        if len(a) != len(b):
            return "pixel count differs"
        images = [Image.frombytes("RGBA", (len(x) // 4, 1), x) for x in (a, b)]
        diff = mean_diff(*images)
        return "" if diff <= MAX_MEAN_PIXEL_DIFF else "mean pixel difference %.2f" % diff
    original = Image.frombytes("RGBA", tuple(map(int, case.extra)), read(source)).convert("RGB")
    losses = [mean_diff(Image.open(io.BytesIO(read(p))).convert("RGB"), original) for p in (firn_dump, ref_dump)]
    return "" if losses[0] <= losses[1] + MAX_ENCODE_LOSS else "encode loss %.2f vs %.2f" % tuple(losses)
