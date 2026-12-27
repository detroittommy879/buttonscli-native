#!/usr/bin/env bash
# Prints every bundled font's license text as one file. The fonts are inside
# the exe, and their licenses must travel with each package.
set -euo pipefail
cd "$(dirname "$0")/../assets/fonts"
for file in NOTICE.md LICENSE_OFL.txt LICENSE.md OFL-Noto-Sans-CJK.txt \
  LICENSE_POWERLINE_EXTRA.txt monof_tt.txt "s.a.x. Software License.txt"; do
  printf '\n==================== %s ====================\n\n' "$file"
  cat "$file"
  echo
done
