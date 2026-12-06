#!/usr/bin/env bash
# 编译真实 Session、Prefs、时机模型与上屏标点档位及隔离桩，执行确定性状态/时钟测试；不依赖 Android SDK，也不代表设备集成测试。
#
# Compile the real Session, Prefs, timing model, and punctuation modes with isolated fakes and run deterministic
# state/clock tests. Needs no Android SDK and does not constitute device integration testing.
set -euo pipefail

dir=$(cd "$(dirname "$0")" && pwd)
kc=${KOTLINC:-$(command -v kotlinc || true)}
if [ -z "$kc" ]; then
    echo "需要 kotlinc（可用 KOTLINC=/path/to/kotlinc 指定）" >&2
    exit 1
fi
# macOS 的 readlink 没有 -f，这里自己拼绝对路径
case $kc in
/*) ;;
*) kc=$(cd "$(dirname "$kc")" && pwd)/$(basename "$kc") ;;
esac
lib=$(cd "$(dirname "$kc")/../lib" && pwd)
bin=${JAVA_HOME:+$JAVA_HOME/bin/}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/classes"

sources=()
for f in Session.kt Prefs.kt JevSelectionTiming.kt PunctuationMode.kt; do sources+=("$dir/../../main/java/j3/voicekey/$f"); done
while IFS= read -r f; do sources+=("$f"); done < <(find "$dir" -name '*.kt' | sort)
javac_sources=()
while IFS= read -r f; do javac_sources+=("$f"); done < <(find "$dir" -name '*.java' | sort)

if [ ${#javac_sources[@]} -gt 0 ]; then "${bin}javac" -d "$tmp/classes" "${javac_sources[@]}"; fi
"$kc" -no-reflect -classpath "$tmp/classes" -d "$tmp/classes" "${sources[@]}"
"${bin}java" -cp "$tmp/classes:$lib/kotlin-stdlib.jar" j3.voicekey.SessionHarnessKt
