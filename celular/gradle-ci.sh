#!/usr/bin/env bash
# O ./gradlew do CI: tenta de novo quando o que falhou foi baixar uma dependência. O Maven Central
# recusa (429) por endereço, e o de uma máquina do GitHub pode ficar recusado por muitos minutos;
# por isso a nova tentativa vai pelo espelho que o Google mantém. Teste ou código que falha, falha
# na hora.
#
# Uso: celular/gradle-ci.sh <tarefa...>
set -uo pipefail

cd "$(dirname "$0")" || exit 1
registro=$(mktemp)
trap 'rm -f "$registro"' EXIT

for espera in 15 60 0; do
  ./gradlew --no-daemon --console=plain "$@" 2>&1 | tee "$registro" && exit 0
  grep -qE 'Could not (GET|HEAD|download)|Received status code (429|5..)|(Read|Connect) timed out|Downloading from .* failed|MavenArtifactFetcher' "$registro" || exit 1
  [ "$espera" -gt 0 ] || exit 1
  export MAVEN_ESPELHO=https://maven-central.storage-download.googleapis.com/maven2/
  echo "::warning::uma dependência do Gradle não baixou; nova tentativa pelo espelho em $espera s"
  sleep "$espera"
done
