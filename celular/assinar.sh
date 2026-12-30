#!/usr/bin/env bash
# Assina o APK do app do celular e confere, pela impressão em pacote/android.sha256, que foi com a
# chave do Vitral: um APK assinado com outra não instala por cima do que já está no celular.
#
# Uso: celular/assinar.sh <sem-assinatura.apk> <saida.apk>
# Precisa do SDK do Android (ANDROID_HOME) e da chave, que nunca entra no repositório:
#   ANDROID_CHAVE  o .jks (padrão: ~/.config/vitral/chaves/android.jks)
#   ANDROID_SENHA  o arquivo com a senha dela (padrão: android.senha, ao lado)
set -euo pipefail
[ $# -eq 2 ] || { echo "uso: assinar.sh <sem-assinatura.apk> <saida.apk>" >&2; exit 2; }

raiz=$(cd "$(dirname "$0")/.." && pwd)
chave=${ANDROID_CHAVE:-$HOME/.config/vitral/chaves/android.jks}
senha=${ANDROID_SENHA:-$(dirname "$chave")/android.senha}
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
ferramentas=$(ls -d "$sdk"/build-tools/* 2>/dev/null | sort -V | tail -1 || true)
[ -x "$ferramentas/apksigner" ] || { echo "assinar.sh: não achei as build-tools (defina ANDROID_HOME)" >&2; exit 1; }

alinhado=$(mktemp --suffix=.apk)
trap 'rm -f "$alinhado"' EXIT
"$ferramentas/zipalign" -P 16 -f 4 "$1" "$alinhado"
"$ferramentas/apksigner" sign --ks "$chave" --ks-key-alias vitral --ks-pass "file:$senha" --v4-signing-enabled false --out "$2" "$alinhado"

impressao=$("$ferramentas/apksigner" verify --print-certs "$2" | sed -n 's/^.*certificate SHA-256 digest: //p' | head -1)
if [ "$impressao" != "$(cat "$raiz/pacote/android.sha256")" ]; then
  rm -f "$2"
  echo "assinar.sh: assinado com outra chave ($impressao)" >&2
  exit 1
fi
echo "$2: $(du -h "$2" | cut -f1), assinado com a chave do Vitral"
