#!/bin/bash
# As imagens do README (docs/imagens/), tiradas do Vitral de verdade num compositor sem tela (cage,
# headless, 1280 x 720), com os dados de ferramentas/demo_readme.py (em inglês) e o agente de
# mentira. Não toca nos seus dados nem na sua sessão.
#
# Uso: ferramentas/prints-readme.sh <binario do vitral> [pasta de saída]   (padrão: docs/imagens)
# Precisa do cage, do grim, do wtype e do python3; o navegador embutido, de um Chromium instalado.
set -u
BIN=$(realpath "${1:?"uso: $0 <binario do vitral> [pasta de saída]"}")
RAIZ=$(cd "$(dirname "$0")/.." && pwd)
SAIDA=$(realpath -m "${2:-$RAIZ/docs/imagens}")
export XDG_RUNTIME_DIR=/run/user/$(id -u)
for p in cage grim wtype python3; do command -v $p >/dev/null || { echo "falta o $p"; exit 2; }; done
mkdir -p "$SAIDA"
# O navegador embutido, achado com a casa de verdade: lá dentro a casa é a da demonstração, e um
# lançador como o ~/.local/bin/helium (que chama "$HOME/...") não acharia o programa.
NAVEGADOR=${VITRAL_NAVEGADOR:-}
[ -z "$NAVEGADOR" ] && [ -x "$HOME/.local/opt/helium/helium-wrapper" ] && NAVEGADOR=$HOME/.local/opt/helium/helium-wrapper
T=$(mktemp -d /tmp/vitral-prints-XXXXXX)
RUN=/run/user/$(id -u)/vitral-prints-$$ && mkdir -p "$RUN" && chmod 700 "$RUN"
trap 'systemctl --user stop vitral-prints 2>/dev/null; kill $SERVIDOR 2>/dev/null; rm -rf "$RUN"; [ "${GUARDAR:-}" = 1 ] || rm -rf "$T"' EXIT

# Uma página de loja para o navegador embutido, servida daqui mesmo.
mkdir -p "$T/site"
cat > "$T/site/index.html" <<'HTML'
<!doctype html><html><head><meta charset="utf-8"><title>Checkout · Acme Shop</title>
<style>
body{margin:0;font-family:system-ui,sans-serif;background:#f6f5f2;color:#1d1d1f}
header{background:#fff;border-bottom:1px solid #e5e3dd;padding:18px 48px;font-weight:700;font-size:20px}
main{display:flex;gap:32px;padding:40px 48px}
section{background:#fff;border:1px solid #e5e3dd;border-radius:14px;padding:28px;flex:1}
h1{font-size:24px;margin:0 0 20px}.l{display:flex;justify-content:space-between;padding:10px 0;border-bottom:1px solid #eee}
.d{color:#1a7f37}input{font-size:16px;padding:10px 12px;border:1px solid #ccc;border-radius:8px;width:60%}
button{font-size:16px;padding:10px 18px;border:0;border-radius:8px;background:#1d1d1f;color:#fff;margin-left:8px}
.t{font-weight:700;font-size:20px}.ok{color:#1a7f37;font-size:14px;margin-top:8px}
</style></head><body><header>Acme Shop</header><main>
<section><h1>Your order</h1>
<div class="l"><span>Ceramic mug set ×2</span><span>$64.00</span></div>
<div class="l"><span>Linen napkins ×1</span><span>$18.00</span></div>
<div class="l d"><span>Discount (FRIDAY15)</span><span>−$12.30</span></div>
<div class="l"><span>Shipping</span><span>Free</span></div>
<div class="l t"><span>Total</span><span>$69.70</span></div></section>
<section><h1>Discount code</h1><input value="FRIDAY15"><button>Apply</button>
<div class="ok">15% off applied to eligible items.</div></section>
</main></body></html>
HTML
PORTA=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
python3 -I -m http.server "$PORTA" --bind 127.0.0.1 --directory "$T/site" >/dev/null 2>&1 &
SERVIDOR=$!

# Abre o Vitral com os dados de demonstração refeitos, espera, roda as teclas e tira a imagem.
# foto <arquivo> <VITRAL_TELA ou ""> <segundos> [teclas...]   (uma tecla: "k:Escape", "c:f" para
# Ctrl+F, "s:ctrl+shift+p", ou um texto para digitar)
foto() {
    local nome=$1 tela=$2 espera=$3; shift 3
    # FOTOS="conversa.png fluxo.png" tira só essas.
    [ -n "${FOTOS:-}" ] && [[ " $FOTOS " != *" $nome "* ]] && return
    rm -rf "$T/demo" && python3 -I "$RAIZ/ferramentas/demo_readme.py" "$T/demo" >/dev/null || exit 1
    cat > "$T/abrir.sh" <<ABRIR
#!/bin/bash
for v in \$(env | grep -o '^\(CLAUDE\|VITRAL\|ANTHROPIC\)[A-Z_0-9]*'); do unset "\$v"; done
echo "\$WAYLAND_DISPLAY" > "$T/wayland"
export WAYLAND_DISPLAY=/run/user/\$(id -u)/\$WAYLAND_DISPLAY
export PATH="$RAIZ/ferramentas/claude-falso:\$PATH" CLAUDE_FALSO=1 CLAUDE_FALSO_VERSAO=2.1.328 CLAUDE_CONFIG_DIR=$T/demo/claude
# A casa é a da demonstração: os caminhos aparecem como ~/projects/shop.
export HOME=$T/demo
export XDG_CONFIG_HOME=$T/demo/config XDG_DATA_HOME=$T/demo/data XDG_CACHE_HOME=$T/demo/cache XDG_BIN_HOME=$T/demo/bin XDG_STATE_HOME=$T/demo/state XDG_RUNTIME_DIR=$RUN
export DENTRO_DA_BANCADA=1 VITRAL_SEM_ATUALIZACAO=1 VITRAL_SEM_ANIMACAO=1 VITRAL_TELA="$tela" CLAUDE_FALSO_EXTRA="${EXTRA:-}"
[ -n "$NAVEGADOR" ] && export VITRAL_NAVEGADOR="$NAVEGADOR"
cd "$T/demo/projects/shop" && exec "$BIN" > "$T/app.log" 2>&1
ABRIR
    chmod +x "$T/abrir.sh"
    rm -f "$T/wayland"
    systemd-run --user --collect --quiet --unit=vitral-prints --setenv=WLR_BACKENDS=headless --setenv=WLR_LIBINPUT_NO_DEVICES=1 \
        --setenv=XDG_RUNTIME_DIR=/run/user/$(id -u) cage -- "$T/abrir.sh"
    sleep "$espera"
    local w; w=$(basename "$(cat "$T/wayland" 2>/dev/null)")
    [ -n "$w" ] || { echo "o Vitral não abriu para $nome"; systemctl --user stop vitral-prints; return; }
    # A primeira tecla de um teclado virtual novo se perde ("heck that the FRIDAY15 code…").
    WAYLAND_DISPLAY=$w wtype -k Shift_L; sleep 0.3
    for tecla in "$@"; do
        case "$tecla" in
            k:*) WAYLAND_DISPLAY=$w wtype -k "${tecla#k:}" ;;
            c:*) WAYLAND_DISPLAY=$w wtype -M ctrl -k "${tecla#c:}" -m ctrl ;;
            s:*) WAYLAND_DISPLAY=$w wtype -M ctrl -M shift -k "${tecla#s:}" -m shift -m ctrl ;;
            p:*) sleep "${tecla#p:}" ;;
            g:*) WAYLAND_DISPLAY=$w grim "$SAIDA/${tecla#g:}" && echo "$SAIDA/${tecla#g:}" ;;
            *) WAYLAND_DISPLAY=$w wtype "$tecla" ;;
        esac
        sleep 0.6
    done
    sleep 1.5
    WAYLAND_DISPLAY=$w grim "$SAIDA/$nome" && echo "$SAIDA/$nome"
    systemctl --user stop vitral-prints
    sleep 1
}

foto conversa.png "" 9
foto busca-na-conversa.png "" 9 c:f discount
foto novo-chat-em-outra-pasta.png "" 9 s:p "another folder" p:1 k:Return
foto bots-canal.png bots:canal 9
foto fluxo.png bots:fluxo 9
# O navegador com um agente nele: o chat aberto pede ao agente de mentira que abra a loja e clique
# no Apply (as chamadas [mcp ...] dele vão ao Vitral de verdade), e o Ctrl+Shift+B mostra a página
# dele em miniatura no painel da direita. Um segundo Ctrl+Shift+B a abre na janela inteira
# (navegador-cheio.png, que o README não usa: é para conferir o desenho).
cat > "$T/extra.txt" <<EXTRA
[mcp navegador_abrir {"url": "http://localhost:$PORTA/"}] [mcp navegador_clicar {"alvo": "Apply"}] [responde .resposta-do-navegador.md]
EXTRA
EXTRA="$T/extra.txt" DEMO_CHAT=cbpesq130 foto navegador.png "" 9 "Check that the FRIDAY15 code works on the checkout page." k:Return p:30 s:b p:3
foto ia-do-bot.png bots:config 9
foto bot-novo.png bots:novo 9
foto configuracoes.png config:4 9
[ -n "${FOTOS:-}" ] && [[ " $FOTOS " == *" navegador-cheio.png "* ]] && \
    EXTRA="$T/extra.txt" DEMO_CHAT=cbpesq130 foto navegador-cheio.png "" 9 "Check that the FRIDAY15 code works on the checkout page." k:Return p:30 s:b p:2 s:b p:5
