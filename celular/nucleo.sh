#!/usr/bin/env bash
# Compila a biblioteca nativa do app Android (celular/nucleo) e a deixa onde o Gradle a procura.
#
# Uso: celular/nucleo.sh [abi...]      (padrão: arm64-v8a armeabi-v7a x86_64)
# Precisa do NDK (ANDROID_NDK_HOME, ou o mais novo de ANDROID_HOME/ndk) e dos alvos do Rust:
#   rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
set -euo pipefail

raiz=$(cd "$(dirname "$0")/.." && pwd)
destino="$raiz/celular/app/src/main/jniLibs"
minimo=26 # o minSdk do app/build.gradle.kts

ndk=${ANDROID_NDK_HOME:-}
if [ -z "$ndk" ]; then
  sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
  ndk=$(ls -d "$sdk"/ndk/* "$sdk"/android-ndk-* 2>/dev/null | sort -V | tail -1 || true)
fi
ferramentas="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
[ -x "$ferramentas/llvm-ar" ] || { echo "nucleo.sh: não achei o NDK (defina ANDROID_NDK_HOME)" >&2; exit 1; }

[ $# -gt 0 ] || set -- arm64-v8a armeabi-v7a x86_64
cd "$raiz"
alvos=()
for abi in "$@"; do
  case "$abi" in
    arm64-v8a)   alvo=aarch64-linux-android;   clang=aarch64-linux-android$minimo-clang ;;
    armeabi-v7a) alvo=armv7-linux-androideabi; clang=armv7a-linux-androideabi$minimo-clang ;;
    x86_64)      alvo=x86_64-linux-android;    clang=x86_64-linux-android$minimo-clang ;;
    *) echo "nucleo.sh: abi desconhecida: $abi" >&2; exit 2 ;;
  esac
  sufixo=${alvo//-/_}
  export "CC_$sufixo=$ferramentas/$clang" "AR_$sufixo=$ferramentas/llvm-ar"
  export "CARGO_TARGET_${sufixo^^}_LINKER=$ferramentas/$clang"
  # Páginas de memória de 16 KB: os Android novos não carregam uma biblioteca alinhada em 4.
  export "CARGO_TARGET_${sufixo^^}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  alvos+=(--target "$alvo")
done
cargo build --locked --profile celular -p vitral-celular-nucleo "${alvos[@]}"

compilado=${CARGO_TARGET_DIR:-$raiz/target}
for abi in "$@"; do
  case "$abi" in
    arm64-v8a) alvo=aarch64-linux-android ;;
    armeabi-v7a) alvo=armv7-linux-androideabi ;;
    x86_64) alvo=x86_64-linux-android ;;
  esac
  mkdir -p "$destino/$abi"
  cp "$compilado/$alvo/celular/libvitral_celular.so" "$destino/$abi/"
  printf '%-12s %s\n' "$abi" "$(du -h "$destino/$abi/libvitral_celular.so" | cut -f1)"
done
