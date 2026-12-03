#!/bin/bash
# O processador que o Vitral gasta numa situação: abre o binário num cage sem tela com os dados da
# demonstração (ferramentas/demo_readme.py) e o agente de mentira, roda as teclas, mede a linha
# principal e as outras por <segundos> e mostra as linhas do VITRAL_QUADROS.
#
# Uso: ferramentas/medir-processador.sh <binario> <rótulo> <segundos> [teclas...]
#   teclas: "k:Return", "c:k" (Ctrl+K), "p:2" (espera 2 s) ou um texto para digitar.
#   Variáveis: CONFIG_EXTRA (JSON fundido no config.json, por exemplo
#   '{"paleta":{"fundo_vivo":"desligado"}}'), EXTRA (arquivo com as marcas do agente de mentira:
#   com "[ttft 200]" o turno fica 200 s rodando), DEMO_CHAT (o chat aberto), TELA (VITRAL_TELA),
#   ALONGAR (repete os itens do chat aberto N vezes: uma conversa longa, como as de verdade),
#   DURANTE (teclas mandadas enquanto mede, uma a cada 0,25 s, separadas por espaço: "k:Page_Up k:Page_Up"),
#   FOTO (arquivo PNG: a tela de quando a medida começa).
# Exemplo (um chat trabalhando à vista):
#   printf '[ttft 200]' > /tmp/ttft; EXTRA=/tmp/ttft ferramentas/medir-processador.sh <bin> "trabalhando" 10 "Oi" k:Return p:2
set -u
BIN=$(realpath "$1"); ROT=$2; SEG=$3; shift 3
RAIZ=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d /tmp/vitral-medir-XXXXXX)
RUN=/run/user/$(id -u)/vitral-medir-$$ && mkdir -p "$RUN" && chmod 700 "$RUN"
python3 -I "$RAIZ/ferramentas/demo_readme.py" "$T/demo" >/dev/null || exit 1
if [ -n "${ALONGAR:-}" ]; then
  python3 -I - "$T/demo/data/vitral/chats/${DEMO_CHAT:-c0cupom001}.json" "$ALONGAR" <<'PY'
import json,sys
p=sys.argv[1]; itens=json.load(open(p)); json.dump(itens*int(sys.argv[2]),open(p,'w'))
PY
fi
if [ -n "${CONFIG_EXTRA:-}" ]; then
  python3 -I - "$T/demo/config/vitral/config.json" "$CONFIG_EXTRA" <<'PY'
import json,sys
p=sys.argv[1]; d=json.load(open(p)); d.update(json.loads(sys.argv[2])); json.dump(d,open(p,'w'))
PY
fi
cat > "$T/abrir.sh" <<ABRIR
#!/bin/bash
for v in \$(env | grep -o '^\(CLAUDE\|VITRAL\|ANTHROPIC\)[A-Z_0-9]*'); do unset "\$v"; done
echo "\$WAYLAND_DISPLAY" > "$T/wayland"
export WAYLAND_DISPLAY=/run/user/\$(id -u)/\$WAYLAND_DISPLAY
export PATH="$RAIZ/ferramentas/claude-falso:\$PATH" CLAUDE_FALSO=1 CLAUDE_FALSO_VERSAO=2.1.328 CLAUDE_CONFIG_DIR=$T/demo/claude
export HOME=$T/demo XDG_CONFIG_HOME=$T/demo/config XDG_DATA_HOME=$T/demo/data XDG_CACHE_HOME=$T/demo/cache XDG_STATE_HOME=$T/demo/state XDG_RUNTIME_DIR=$RUN
export DENTRO_DA_BANCADA=1 VITRAL_SEM_ATUALIZACAO=1 VITRAL_QUADROS=1 ${TELA:+VITRAL_TELA=$TELA} CLAUDE_FALSO_EXTRA="${EXTRA:-}"
cd "$T/demo/projects/shop" && exec "$BIN" > "$T/app.log" 2>&1
ABRIR
chmod +x "$T/abrir.sh"
systemd-run --user --collect --quiet --unit=vitral-medir --setenv=WLR_BACKENDS=headless --setenv=WLR_LIBINPUT_NO_DEVICES=1 \
    --setenv=XDG_RUNTIME_DIR=/run/user/$(id -u) --setenv=DEMO_CHAT=${DEMO_CHAT:-c0cupom001} cage -- "$T/abrir.sh"
sleep 9
w=$(basename "$(cat "$T/wayland" 2>/dev/null)")
for tecla in "$@"; do
  case "$tecla" in
    k:*) WAYLAND_DISPLAY=$w wtype -k "${tecla#k:}" ;;
    c:*) WAYLAND_DISPLAY=$w wtype -M ctrl -k "${tecla#c:}" -m ctrl ;;
    p:*) sleep "${tecla#p:}" ;;
    *) WAYLAND_DISPLAY=$w wtype "$tecla" ;;
  esac
  sleep 0.5
done
sleep 3
# FOTO=<arquivo.png>: a tela de quando a medida começa, com o grim.
[ -n "${FOTO:-}" ] && command -v grim >/dev/null && WAYLAND_DISPLAY=$w grim "$FOTO"
PID=$(pgrep -n -f "^$BIN")
le() { for t in /proc/$PID/task/*; do echo "$(cat $t/comm 2>/dev/null) $(awk '{print $14+$15}' $t/stat 2>/dev/null)"; done; }
le > "$T/a"; L0=$(wc -l < "$T/app.log")
# DURANTE: teclas mandadas enquanto mede (a rolagem, a digitação), uma a cada 0,25 s.
if [ -n "${DURANTE:-}" ]; then
  inicio=$(date +%s.%N)
  for tecla in $DURANTE; do
    case "$tecla" in
      k:*) WAYLAND_DISPLAY=$w wtype -k "${tecla#k:}" ;;
      *) WAYLAND_DISPLAY=$w wtype "$tecla" ;;
    esac
    sleep 0.25
  done
  falta=$(python3 -I -c "import sys; print(max(0.0, $SEG - ($(date +%s.%N) - $inicio)))")
  sleep "$falta"
else
  sleep "$SEG"
fi
le > "$T/b"
python3 -I - "$T/a" "$T/b" "$SEG" "$ROT" <<'PY'
import sys
def ler(p):
    d={}
    for l in open(p):
        partes=l.split()
        if len(partes)==2: d[partes[0]]=d.get(partes[0],0)+int(partes[1])
    return d
a,b=ler(sys.argv[1]),ler(sys.argv[2]); s=float(sys.argv[3])
princ=(b.get('vitral',0)-a.get('vitral',0))/s
resto=sum(b.get(k,0)-a.get(k,0) for k in b if k!='vitral')/s
print(f"{sys.argv[4]}: linha principal {princ:.0f}% · outras {resto:.0f}%")
PY
tail -n +$((L0+1)) "$T/app.log" | grep "quadros/s" | tail -${LINHAS:-3}
systemctl --user stop vitral-medir
rm -rf "$T" "$RUN"
