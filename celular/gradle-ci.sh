#!/usr/bin/env bash
# O ./gradlew do CI: tenta de novo quando o que falhou foi baixar uma dependência (o Maven Central
# recusa com 429 quando recebe pedidos demais). Teste ou código que falha, falha na hora.
#
# Uso: celular/gradle-ci.sh <tarefa...>
set -uo pipefail

cd "$(dirname "$0")" || exit 1
registro=$(mktemp)
trap 'rm -f "$registro"' EXIT

for espera in 45 120 240 0; do
  ./gradlew --no-daemon --console=plain "$@" 2>&1 | tee "$registro" && exit 0
  grep -qE 'Could not (GET|HEAD|download)|Received status code (429|5..)|(Read|Connect) timed out|Downloading from .* failed|MavenArtifactFetcher' "$registro" || exit 1
  if [ "$espera" -gt 0 ]; then
    echo "::warning::uma dependência do Gradle não baixou; nova tentativa em $espera s"
    sleep "$espera"
  fi
done
exit 1
