#!/usr/bin/env bash
# Negative cases of tools/diff_c0c1.sh that cannot live in the repository:
# their sources are not UTF-8 on purpose. Usage: diff_c0c1_bytes.sh <dir>
set -euo pipefail
out=$1
mkdir -p "$out/broken"
printf '// diff: neg\n// \377\nfn main() -> i32 { return 0 }\n' > "$out/neg_utf8_root.fi"
printf 'fn helper() -> i32 { return 0 } // \300\257\n' > "$out/broken/bytes.fi"
printf '// diff: neg\nimport broken.bytes\nfn main() -> i32 { return bytes.helper() }\n' > "$out/neg_utf8_module.fi"
