# SPDX-License-Identifier: MPL-2.0
"""Questions about a screenshot that more than one check asks."""
import numpy as np

# below this spread per channel a picture is one flat colour: nothing was painted
BLANK_SPREAD = 2.0


def is_blank(image):
    pixels = np.asarray(image.convert("RGB")).reshape(-1, 3)
    return bool(pixels.std(axis=0).max() < BLANK_SPREAD)
