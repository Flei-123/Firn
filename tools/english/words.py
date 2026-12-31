"""Word lists shared by the checkers in this folder."""
import os

HERE = os.path.dirname(os.path.abspath(__file__))


def words(name):
    """One word per line; `#` starts a comment line."""
    path = os.path.join(HERE, name)
    if not os.path.exists(path):
        return set()
    with open(path, encoding='utf-8') as f:
        return {z.strip() for z in f if z.strip() and not z.startswith('#')}
