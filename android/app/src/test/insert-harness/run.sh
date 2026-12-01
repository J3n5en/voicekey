#!/usr/bin/env bash
# 编译真实 Inject.kt 与隔离桩，跑上屏路径的确定性测试；不依赖 Android SDK，也不代表设备集成测试。
#
# Compile the real Inject.kt with isolated fakes and run deterministic insertion tests.
# Needs no Android SDK and does not constitute device integration testing.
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

sources=("$dir/../../main/java/j3/voicekey/Inject.kt")
while IFS= read -r f; do sources+=("$f"); done < <(find "$dir" -name '*.kt' | sort)
while IFS= read -r f; do javac_sources+=("$f"); done < <(find "$dir" -name '*.java' | sort)

"${bin}javac" -d "$tmp/classes" "${javac_sources[@]}"
"$kc" -no-reflect -classpath "$tmp/classes" -d "$tmp/classes" "${sources[@]}"
"${bin}java" -cp "$tmp/classes:$lib/kotlin-stdlib.jar" j3.voicekey.InsertHarnessKt
