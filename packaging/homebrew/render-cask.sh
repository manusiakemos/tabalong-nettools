#!/usr/bin/env bash
# Prints the Homebrew cask for a published (or draft) GitHub release.
#
#   render-cask.sh <owner/repo> <release-id> <tag> <unsigned: true|false>
#
# Needs `gh` authenticated for <owner/repo>. Downloads both macOS DMGs to hash
# them, so the cask always matches the files users get.
set -euo pipefail

repo="$1" id="$2" tag="$3" unsigned="${4:-false}"
version="${tag#v}"
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

gh api "repos/$repo/releases/$id" > "$work/release.json"

asset() { # <arch suffix> -> "name<TAB>api url"
  jq -r --arg a "_$1.dmg" '.assets[] | select(.name | endswith($a)) | "\(.name)\t\(.url)"' "$work/release.json" | head -n1
}
arm=$(asset aarch64)
intel=$(asset x64)
[ -n "$arm" ] && [ -n "$intel" ] || { echo "release $tag has no aarch64 and x64 DMG" >&2; exit 1; }

sha_of() { # <api url>
  gh api -H 'Accept: application/octet-stream' "$1" > "$work/file.dmg"
  shasum -a 256 "$work/file.dmg" | cut -d' ' -f1
}
sha_arm=$(sha_of "${arm#*$'\t'}")
sha_intel=$(sha_of "${intel#*$'\t'}")

# "Tabalong.NetTools_0.1.0_aarch64.dmg" -> "Tabalong.NetTools_#{version}_#{arch}.dmg"
arm_name="${arm%%$'\t'*}"
intel_name="${intel%%$'\t'*}"
v_re="${version//./\\.}"
pattern=$(printf '%s' "$arm_name" | sed "s/_${v_re}_aarch64\.dmg\$/_#{version}_#{arch}.dmg/")
expected_intel=$(printf '%s' "$pattern" | sed "s/#{version}_#{arch}/${version}_x64/")
[ "$pattern" != "$arm_name" ] && [ "$expected_intel" = "$intel_name" ] || {
  echo "DMG names do not share one pattern: $arm_name / $intel_name" >&2
  exit 1
}

caveats=""
if [ "$unsigned" = "true" ]; then
  caveats=$(cat <<'EOF'

  caveats <<~EOS
    This build is not notarized by Apple yet, so macOS blocks it the first time.
    Open the app once, then go to System Settings > Privacy & Security and
    click "Open Anyway" next to Tabalong NetTools.

    Build ini belum dinotarisasi Apple, jadi macOS memblokirnya saat pertama dibuka.
    Buka aplikasinya sekali, lalu buka Pengaturan Sistem > Privasi & Keamanan dan
    klik "Tetap Buka" di samping Tabalong NetTools.
  EOS
EOF
)
fi

python3 - "$here/tabalong-nettools.rb.in" "$version" "$sha_arm" "$sha_intel" "$repo" "$pattern" "$caveats" <<'PY'
import sys
tpl, version, sha_arm, sha_intel, repo, pattern, caveats = sys.argv[1:]
s = open(tpl).read()
for k, v in {"@VERSION@": version, "@SHA_ARM@": sha_arm, "@SHA_INTEL@": sha_intel,
             "@REPO@": repo, "@FILE_PATTERN@": pattern}.items():
    s = s.replace(k, v)
s = s.replace("@CAVEATS@", (caveats.rstrip("\n") + "\n") if caveats else "")
sys.stdout.write(s)
PY
