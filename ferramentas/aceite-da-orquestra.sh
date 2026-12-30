#!/bin/bash
# O aceite da orquestração, de ponta a ponta: abre o Vitral de verdade num compositor sem tela (cage,
# headless), com dados só deste teste e os agentes de mentira (ferramentas/claude-falso), e confere o
# que os testes de unidade não alcançam, porque não há teste que monte o motor inteiro:
#
#   lista     a mensagem que liga o "Até terminar"; o Vitral manda continuar enquanto há item aberto e
#             para, com o porquê, quando as respostas não avançam; a prova que não aconteceu é
#             recusada; a sua mensagem a retoma; outro agente confere, o que faltou volta, e a lista
#             fecha conferida; e a que você reabre recomeça as contas.
#   frentes   a conversa abre duas (uma que escreve, com o combinado, e uma que só lê); as duas fazem a
#             parte delas, a leva volta numa mensagem só, a frente não abre frente e fica fora da lista
#             das conversas; buscar_conversas acha numa conversa o que foi dito na outra, sem a senha;
#             e a que já entregou volta a trabalhar quando a coordenadora pede mais.
#   vez       duas frentes que escrevem na mesma pasta nunca andam juntas, e a de outra pasta anda; a
#             mensagem para a que espera fica guardada e entra depois do pedido dela; a que já acabou e
#             recebe outra mensagem volta para a fila; e o item que a conferência deixou sem veredito é
#             conferido de novo.
#   parada    a frente que você parou: a coordenadora não a religa antes de você falar com ela; a sua
#             mensagem vale mais que a parada, e a lista dela segue quando o resultado chega; e o
#             /clear leva junto o resultado que esperava na fila.
#   queda     o Vitral morto no meio de uma resposta continua sozinho ao abrir de novo, e a mensagem
#             que estava na fila entra, também na conversa que não estava no meio de nada (o resultado
#             das frentes, numa conversa sem lista).
#   parar     o Esc entre duas respostas (a próxima ainda esperando o processo anterior sair) vale
#             para a lista: ela não volta sozinha, e a sua mensagem a retoma. O mesmo no meio de uma
#             resposta e enquanto outro agente confere.
#   plano     no limite do plano, a conversa marca a hora e volta sozinha; fechar a janela enquanto ela
#             espera pergunta antes; sem login, para e diz.
#   janela    com "Seguir com a janela fechada", a lista continua sem a janela, e abrir o Vitral de novo
#             a traz de volta.
#   espera    a conversa que pediu algo a um bot espera a resposta dele; o que chega durante a
#             conferência entra antes de a lista fechar; quem confere não mexe na lista.
#
# Uso: ferramentas/aceite-da-orquestra.sh <binario do vitral> [parte ...]
# Sem as partes, roda todas, três ao mesmo tempo (JUNTAS=<n> muda), cada uma no seu Vitral. Precisa do
# cage, do curl, do wtype e do python3; sem o wlrctl, o que fecha a janela não é conferido, e a saída
# diz. Sai com 0 se tudo passou. Leva uns quatro minutos. FOTOS=<pasta>
# guarda as telas (com o grim), e GUARDAR=1, os dados, que ficam também quando algo falha.
set -u
BIN=${1:?"uso: $0 <binario do vitral> [lista|frentes|vez|parada|queda|parar|plano|janela|espera ...]"}
shift
if [ $# -ne 1 ]; then
  [ $# -eq 0 ] && set -- parar plano parada queda lista frentes espera vez janela
  saidas=$(mktemp -d /tmp/vitral-aceite-saidas-XXXXXX); falhou=0
  for parte in "$@"; do
    while [ "$(jobs -rp | wc -l)" -ge "${JUNTAS:-3}" ]; do sleep 0.5; done
    { "$0" "$BIN" "$parte" > "$saidas/$parte" 2>&1; echo $? > "$saidas/$parte.saida"; } &
  done
  wait
  for parte in "$@"; do echo "== $parte"; cat "$saidas/$parte"; [ "$(cat "$saidas/$parte.saida")" = 0 ] || falhou=1; done
  rm -rf "$saidas"; exit $falhou
fi
PARTE=$1
RAIZ=$(cd "$(dirname "$0")/.." && pwd)
for programa in cage curl wtype; do command -v $programa >/dev/null || { echo "falta o $programa"; exit 2; }; done
T=$(mktemp -d "/tmp/vitral-orquestra-$PARTE-XXXXXX"); RUN=/run/user/$(id -u)/vitral-orq-$PARTE-$$
mkdir -p "$T"/{casa,config/vitral,data/vitral,cache,bin,estado,loja,claude} "$RUN" && chmod 700 "$RUN"
echo '{"claudeAiOauth":{"accessToken":"falso","scopes":["user:inference"]}}' > "$T/claude/.credentials.json"
echo "{\"pasta_de_trabalho\": \"$T/loja\", \"memoria_ao_terminar\": false, \"revisar_edicoes\": false, \"sugerir_resposta\": false}" > "$T/config/vitral/config.json"
[ "$PARTE" = janela ] && sed -i 's/^{/{"segundo_plano": true, /' "$T/config/vitral/config.json"
cat > "$T/ambiente.sh" <<AMBIENTE
for v in \$(env | grep -o '^\(CLAUDE\|VITRAL\|ANTHROPIC\)[A-Z_0-9]*'); do unset "\$v"; done
export HOME=$T/casa PATH="$RAIZ/ferramentas/claude-falso:/usr/bin:/bin" CLAUDE_FALSO=1 CLAUDE_FALSO_VERSAO=2.1.346 CLAUDE_CONFIG_DIR=$T/claude
export XDG_CONFIG_HOME=$T/config XDG_DATA_HOME=$T/data XDG_CACHE_HOME=$T/cache XDG_BIN_HOME=$T/bin XDG_STATE_HOME=$T/estado XDG_RUNTIME_DIR=$RUN
export DENTRO_DA_BANCADA=1 VITRAL_SEM_ATUALIZACAO=1 VITRAL_SEM_ANIMACAO=1
[ "$PARTE" = parar ] && export CLAUDE_FALSO_SAI=4
cd "$RAIZ"
AMBIENTE
[ "$PARTE" = espera ] && echo "{\"bots\": [{\"id\": \"botlev0001\", \"nome\": \"Levantador\", \"instrucoes\": \"Bot de teste.\", \"pasta\": \"$T/loja\", \"agente\": \"claude\", \"solto\": false}]}" > "$T/data/vitral/time.json"
cat > "$T/abrir.sh" <<ABRIR
#!/bin/bash
export WAYLAND_DISPLAY=/run/user/\$(id -u)/\$WAYLAND_DISPLAY
echo "\$WAYLAND_DISPLAY" > "$T/wayland"
. "$T/ambiente.sh"
exec "$BIN" >> "$T/app.log" 2>&1
ABRIR
cat > "$T/comando.sh" <<COMANDO
#!/bin/bash
export WAYLAND_DISPLAY=\$(cat "$T/wayland")
. "$T/ambiente.sh"
exec "$BIN" "\$@"
COMANDO
cat > "$T/subir.sh" <<SUBIR
#!/bin/bash
rm -f "$T/wayland"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 XDG_RUNTIME_DIR=/run/user/$(id -u) setsid cage -- "$T/abrir.sh" >>"$T/cage.log" 2>&1 &
SUBIR
chmod +x "$T"/*.sh
# Pelo SIGKILL: no fim, o driver de vídeo às vezes trava o Vitral que perdeu a tela.
derrubar() { for p in $(pgrep -f "cage -- $T/abrir.sh"); do pkill -KILL -P "$p"; kill -KILL "$p"; done 2>/dev/null; }
trap 's=$?; derrubar; sleep 0.5; rm -rf "$RUN"; if [ "${GUARDAR:-}" = 1 ] || [ $s != 0 ]; then echo "dados em $T"; else rm -rf "$T"; fi' EXIT
"$T/subir.sh"

python3 -I - "$T" "$PARTE" "${FOTOS:-}" <<'PY'
import json, os, re, shutil, signal, subprocess, sys, time

t, parte, fotos = sys.argv[1:4]
falhas = []


def confere(nome, certo, detalhe=""):
    print(("ok    " if certo else "FALHA ") + nome + (("  [" + str(detalhe)[:400] + "]") if not certo and detalhe != "" else ""), flush=True)
    if not certo:
        falhas.append(nome)
    return certo


def ler(caminho, vazio):
    try:
        return json.load(open(caminho))
    except (OSError, ValueError):
        return vazio


def espera(condicao, segundos):
    limite = time.time() + segundos
    while time.time() < limite:
        valor = condicao()
        if valor:
            return valor
        time.sleep(0.3)
    return condicao()


chats = lambda: ler(t + "/data/vitral/estado.json", {}).get("chats", [])
chat = lambda id: next((c for c in chats() if c["id"] == id), {})
itens = lambda id: ler(f"{t}/data/vitral/chats/{id}.json", [])
entregas = lambda id, de: [i["Entrega"]["texto"] for i in itens(id) if "Entrega" in i and i["Entrega"]["de"] == de]
avisos = lambda id: [i["Aviso"]["texto"] for i in itens(id) if "Aviso" in i]
lista = lambda id: chat(id).get("ate_terminar") or {}
estados = lambda id: [i["estado"] for i in lista(id).get("itens", [])]
tela = lambda: dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip())


def foto(nome):
    if fotos:
        os.makedirs(fotos, exist_ok=True)
        subprocess.run(["grim", f"{fotos}/{parte}-{nome}.png"], env=tela())


def nova(mensagem):
    """Uma conversa nova com a mensagem, como você a mandaria. Devolve o id."""
    antes = {c["id"] for c in chats()}
    for _ in range(20):
        r = subprocess.run([t + "/comando.sh", "--nova", t + "/loja", mensagem], capture_output=True, text=True, timeout=20)
        achada = espera(lambda: [c["id"] for c in chats() if c["id"] not in antes and not c.get("frente")], 8)
        if achada:
            return achada[0]
    registro = "".join(open(t + "/" + nome).read()[-1500:] for nome in ("app.log", "cage.log") if os.path.exists(t + "/" + nome))
    raise SystemExit("a conversa não abriu: " + r.stdout + r.stderr + "\n" + registro)


def abrir(pasta):
    """Põe à vista a conversa mais recente da pasta, como `vitral <pasta>`."""
    subprocess.run([t + "/comando.sh", pasta], capture_output=True, timeout=20)
    time.sleep(2)


def teclado():
    """Um teclado virtual que fica até o compositor fechar: sem ele, cada `wtype` liga e desliga o do compositor, e a
    primeira tecla se perde."""
    subprocess.Popen(["wtype", "-s", "3600000"], env=tela(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def tem_wlrctl():
    if not shutil.which("wlrctl"):
        print("--    sem o wlrctl, fechar a janela não foi conferido", flush=True)
        return False
    return True


janelas = lambda: subprocess.run(["wlrctl", "toplevel", "list"], env=tela(), capture_output=True, text=True).stdout.split()


def fechar():
    """O Alt+F4: o compositor pede à janela que feche. Devolve se o Vitral continuou aberto."""
    subprocess.run(["wlrctl", "toplevel", "close"], env=tela())
    return not espera(lambda: subprocess.run(["pgrep", "-f", f"cage -- {t}/abrir.sh"], capture_output=True).returncode != 0, 5)


def escrever(texto):
    """Digita na caixa da conversa à vista e manda."""
    subprocess.run(["wtype", "-d", "2", texto], env=tela())
    time.sleep(0.3)
    subprocess.run(["wtype", "-k", "Return"], env=tela())


def ferramenta(id, nome, argumentos, prazo=20):
    """Chama uma ferramenta do Vitral como o agente daquela conversa. Devolve (texto, é erro)."""
    registro = open(t + "/estado/claude-falso.log").read()
    base, _, senha = re.findall(r"(http://127\.0\.0\.1:\d+)/mcp/([0-9a-f]+)/([0-9a-f]+)", registro)[-1]
    corpo = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": nome, "arguments": argumentos}})
    r = subprocess.run(["curl", "-s", "--max-time", str(prazo), "-X", "POST", f"{base}/mcp/{id}/{senha}", "-H", "content-type: application/json",
                        "-d", corpo], capture_output=True, text=True)
    try:
        resultado = json.loads(r.stdout)["result"]
        return resultado["content"][0]["text"], bool(resultado.get("isError"))
    except (ValueError, KeyError, IndexError):
        return f"sem resposta: {r.stdout[:200]}", True


def marca(nome, argumentos, so_la=False):
    """O que faz o agente de mentira chamar a ferramenta. `so_la`: as marcas de dentro só valem para quem as recebe; sem
    isto, quem manda também finge as ferramentas citadas."""
    texto = json.dumps(argumentos, ensure_ascii=False)
    if so_la:
        texto = texto.replace("[ferramenta", "\\u005bferramenta")
    return f"[mcp {nome} {texto}]"


espera(lambda: os.path.exists(t + "/wayland"), 12)

if parte == "lista":
    a = nova("Faz a página e o teste, e não para até terminar. [ferramenta Bash echo pronto | 1] " + marca("lista_ate_terminar", {"itens": [
        {"texto": "Página [confere-falta]", "pronto_quando": "o arquivo existe"},
        {"texto": "Teste do total", "pronto_quando": "o comando passa"},
        {"texto": "Senha do painel", "estado": "com_voce", "prova": "pôr a senha nova em Configurações, Contas"}]}))
    teclado()
    confere("a sua mensagem liga a lista", espera(lambda: estados(a) == ["falta", "falta", "com_voce"], 20), lista(a))
    espera(lambda: entregas(a, "Vitral"), 15)
    foto("seguindo")
    parou = espera(lambda: lista(a).get("parou"), 60)
    confere("o Vitral manda continuar enquanto há item aberto", entregas(a, "Vitral")[:1] == ["Até terminar: faltam 2 de 3"], entregas(a, "Vitral"))
    confere("sem avançar, para e diz por quê", parou and "não avançaram" in parou and len(entregas(a, "Vitral")) == 3, (parou, entregas(a, "Vitral")))
    foto("parou")
    texto, erro = ferramenta(a, "lista_ate_terminar", {"itens": [{"n": 2, "estado": "feito", "comando": "cargo test nunca-rodou"}]})
    confere("a prova que não aconteceu é recusada", erro and "não achei esse comando" in texto and estados(a)[1] == "falta", texto)
    texto, erro = ferramenta(a, "lista_ate_terminar", {"itens": [{"n": 1, "texto": "Metade da página"}]})
    confere("quem faz não afrouxa o combinado", "só muda quando o usuário pede" in texto or lista(a)["itens"][0]["texto"].startswith("Página"), texto)
    escrever("Continua " + marca("lista_ate_terminar", {"itens": [
        {"n": 1, "estado": "feito", "arquivo": "notas-do-chat.md"}, {"n": 2, "estado": "feito", "comando": "echo pronto"}]}))
    voltou = espera(lambda: any("conferiu: 1 item ainda falta" in x for x in avisos(a)), 40)
    confere("outro agente confere, e o que faltou volta", voltou and estados(a) == ["falta", "feito", "com_voce"], (avisos(a)[-3:], estados(a)))
    confere("o item que volta leva o motivo", "marca do item" in lista(a)["itens"][0].get("motivo", ""), lista(a)["itens"][0])
    espera(lambda: lista(a).get("parou"), 40)
    foto("voltou")
    escrever("Agora vai " + marca("lista_ate_terminar", {"itens": [{"n": 1, "estado": "feito", "arquivo": "notas-do-chat.md"}]}))
    fechou = espera(lambda: lista(a).get("fechou_em"), 40)
    confere("com tudo conferido, a lista fecha", fechou and all(i["conferido"] for i in lista(a)["itens"][:2]), lista(a))
    confere("a conversa diz que fechou", any(x == "Lista fechada: 3 de 3 (1 com você), conferida por outro agente." for x in avisos(a)), avisos(a)[-3:])
    quantas = len(entregas(a, "Vitral"))
    time.sleep(5)
    confere("fechada, ela não continua mais", len(entregas(a, "Vitral")) == quantas, entregas(a, "Vitral")[quantas:])
    foto("fechou")
    antes = lista(a).get("conferencias")
    escrever("O item 1 não ficou bom " + marca("lista_ate_terminar", {"itens": [{"n": 1, "estado": "falta"}]}))
    reabriu = espera(lambda: estados(a)[0] == "falta" and not lista(a).get("fechou_em"), 20)
    confere("a que você reabre recomeça as contas", reabriu and antes and lista(a).get("conferencias") == 0, (antes, lista(a)))

elif parte == "frentes":
    velha = nova("O frete grátis é só acima de 499. A senha do painel é senha: abacaxi123")
    espera(lambda: any("Assistente" in i for i in itens(velha)), 20)
    feito = marca("lista_ate_terminar", {"itens": [{"n": 1, "estado": "feito", "comando": "echo pagina"}]})
    b = nova("Divide em frentes. " + marca("abrir_frente", {
        "titulo": "Página", "pedido": "Escreve a página. [ferramenta Bash echo pagina | 3] " + feito, "pronto_quando": ["a página existe"]}) + " " + marca("abrir_frente", {
            "titulo": "Pesquisa", "pedido": "Acha onde o cupom entra. [ferramenta Read views.py | 3]", "so_ler": True}))
    frentes = lambda: sorted((c for c in chats() if (c.get("frente") or {}).get("de") == b), key=lambda c: c["frente"]["so_ler"])
    confere("a conversa abre as duas frentes", espera(lambda: len(frentes()) == 2, 25), [c["titulo"] for c in chats()])
    pagina, pesquisa = [c["id"] for c in frentes()]
    confere("a que escreve nasce com o combinado", [i["texto"] for i in lista(pagina).get("itens", [])] == ["a página existe"] and not lista(pesquisa), (lista(pagina), lista(pesquisa)))
    time.sleep(1)
    foto("trabalhando")
    texto, erro = ferramenta(pagina, "abrir_frente", {"titulo": "x", "pedido": "x", "so_ler": True})
    confere("frente não abre frente", erro and "não abre outra" in texto, texto)
    leva = espera(lambda: entregas(b, "Frentes"), 60)
    confere("a leva volta numa mensagem só", leva and len(leva) == 1 and leva[0].startswith("2 frentes terminaram."), leva)
    confere("as duas prontas e entregues", [(c["frente"]["estado"], c["frente"]["entregue"]) for c in frentes()] == [("pronta", True)] * 2, [c["frente"] for c in frentes()])
    confere("o combinado foi conferido por outro agente", lista(pagina).get("fechou_em") and lista(pagina)["itens"][0]["conferido"], lista(pagina))
    # O agente de mentira anota vazio o pedido que veio de outra conversa: são os turnos das duas frentes.
    turnos = [v for v in (json.loads(l) for l in open(t + "/estado/claude-falso.log")) if v.get("pedido") == ""]
    modos = sorted(v["args"][v["args"].index("--permission-mode") + 1] for v in turnos)
    confere("a de leitura roda em Planejar, e a outra não", len(modos) == 2 and modos.count("plan") == 1, modos)
    coordenadora = [i for i in itens(b) if "Assistente" in i]
    confere("a coordenadora acorda uma vez com a leva", espera(lambda: len([i for i in itens(b) if "Assistente" in i]) == 2, 20), len(coordenadora))
    texto, _ = ferramenta(b, "listar_chats", {})
    confere("a coordenadora vê as frentes dela", texto.count("sua frente: pronta") == 2, texto)
    texto, _ = ferramenta(velha, "listar_chats", {})
    confere("as outras conversas não as veem", "Pesquisa" not in texto and b in texto, texto)
    texto, erro = ferramenta(b, "buscar_conversas", {"texto": "frete grátis acima de quanto"})
    confere("buscar_conversas acha o que foi dito em outra", not erro and velha in texto and "499" in texto, texto)
    texto, erro = ferramenta(b, "buscar_conversas", {"texto": "senha do painel"})
    confere("a senha dita nela não sai", not erro and velha in texto and "abacaxi123" not in texto, texto)
    texto, erro = ferramenta(b, "buscar_conversas", {"chat": velha, "n": 0})
    confere("e dá para ler em volta", not erro and "499" in texto and "abacaxi123" not in texto, texto)
    time.sleep(1)
    foto("entregue")
    texto, erro = ferramenta(b, "mensagem_para_chat", {"chat": pesquisa, "texto": "E no carrinho? [ferramenta Read carrinho.py | 2]"})
    confere("a que já entregou volta a trabalhar quando a coordenadora pede", not erro and "voltou a trabalhar" in texto, texto)
    leva = espera(lambda: entregas(b, "Frentes")[1:], 40)
    confere("e entrega numa leva nova", leva and leva[0].startswith("1 frente terminou."), leva)

elif parte == "vez":
    outra = nova("Oi")
    espera(lambda: any("Assistente" in i for i in itens(outra)), 20)
    os.makedirs(t + "/fora", exist_ok=True)

    def frente(titulo, segundos, criterio, **mais):
        nome = titulo.lower()
        fecha = marca("lista_ate_terminar", {"itens": [{"n": 1, "estado": "feito", "comando": f"echo {nome}"}]})
        pedido = f"Faz a sua parte. [ferramenta Bash echo {nome} | {segundos}] {fecha}"
        return marca("abrir_frente", {"titulo": titulo, "pedido": pedido, "pronto_quando": [criterio], **mais}, so_la=True)

    b = nova("Divide em frentes. " + " ".join([
        frente("Pagina", 9, "a página existe [confere-pula]"), frente("Rodape", 8, "o rodapé existe"), frente("Cupom", 9, "o cupom vale", pasta=t + "/fora")]))
    frentes = lambda: {c["titulo"]: c for c in chats() if (c.get("frente") or {}).get("de") == b}
    delas = lambda: {titulo: c["frente"]["estado"] for titulo, c in frentes().items()}
    confere("na mesma pasta a segunda espera, e a de outra pasta anda junto",
            espera(lambda: delas() == {"Pagina": "rodando", "Rodape": "esperando", "Cupom": "rodando"}, 25), delas())
    rodape = frentes()["Rodape"]["id"]
    texto, erro = ferramenta(outra, "mensagem_para_chat", {"chat": rodape, "texto": "E a cor do rodapé?"})
    time.sleep(3)
    confere("escrever para a que espera não a faz furar a vez", not erro and delas()["Rodape"] == "esperando" and not any("Assistente" in i for i in itens(rodape)), (texto, delas(), itens(rodape)))
    confere("e a conversa dela diz que espera", espera(lambda: any("espera a vez" in x for x in avisos(rodape)), 6), avisos(rodape))
    foto("esperando")
    ela = lambda titulo: frentes()[titulo]["frente"]
    trocou = espera(lambda: delas()["Pagina"] == "pronta" and delas()["Rodape"] == "rodando", 60)
    confere("a segunda só começou depois de a primeira acabar", trocou and ela("Rodape")["comecou_em"] >= ela("Pagina")["terminou_em"] > 0, (ela("Pagina"), ela("Rodape")))
    texto, erro = ferramenta(outra, "mensagem_para_chat", {"chat": frentes()["Pagina"]["id"], "texto": "E o título? [ferramenta Bash echo titulo | 1]"})
    confere("a que já acabou e recebe outra mensagem volta para a fila", not erro and espera(lambda: delas()["Pagina"] == "esperando", 5) and delas()["Rodape"] == "rodando", (texto, delas()))
    leva = espera(lambda: entregas(b, "Frentes"), 90)
    confere("as três voltam numa mensagem só", leva and len(leva) == 1 and leva[0].startswith("3 frentes terminaram."), (leva, delas()))
    confere("e ela trabalhou de novo só depois da outra", ela("Pagina")["comecou_em"] >= ela("Rodape")["terminou_em"] > 0 and delas()["Pagina"] == "pronta", (ela("Pagina"), ela("Rodape")))
    chegaram = [i["Entrega"]["texto"].split(".")[0] for i in itens(rodape) if "Entrega" in i][:2]
    confere("a mensagem entrou depois do pedido", chegaram == ["Faz a sua parte", "E a cor do rodapé?"], chegaram)
    pagina = frentes()["Pagina"]["id"]
    confere("o item sem veredito foi conferido de novo", lista(pagina).get("conferencias") == 2 and lista(pagina)["itens"][0]["conferido"], (lista(pagina), avisos(pagina)))

elif parte == "parada":
    fora = t + "/fora"
    os.makedirs(fora, exist_ok=True)
    b = nova("Divide em frentes, e não para até terminar. " + marca("lista_ate_terminar", {"itens": [
        {"texto": "Juntar as partes", "pronto_quando": "o arquivo existe"}]}) + " " + marca("abrir_frente", {
            "titulo": "Rodape", "pedido": "Faz o rodapé. [ferramenta Bash echo rodape | 60]", "pronto_quando": ["o rodapé existe"], "pasta": fora}, so_la=True))
    teclado()
    dela = lambda: next((c for c in chats() if (c.get("frente") or {}).get("de") == b), {})
    ela = lambda: dela().get("frente") or {}
    confere("a conversa abre a frente e espera por ela", espera(lambda: ela().get("estado") == "rodando" and dela().get("turno_aberto") and estados(b) == ["falta"], 25), (dela(), lista(b)))
    abrir(fora)
    foto("a-frente")
    subprocess.run(["wtype", "-k", "Escape"], env=tela())
    confere("o Esc nela a para", espera(lambda: ela().get("estado") == "parada", 15), ela())
    pede = lambda texto: ferramenta(b, "mensagem_para_chat", {"chat": dela()["id"], "texto": texto})
    texto, erro = pede("Continua")
    confere("a coordenadora não a religa por conta própria", erro and "O usuário parou esta frente" in texto and ela()["estado"] == "parada", (texto, ela()))
    abrir(t + "/loja")
    escrever("Faz você mesma.")
    respostas = lambda: len([i for i in itens(b) if "Assistente" in i])
    confere("ela responde a você antes de o resultado chegar", espera(lambda: respostas() == 2, 20) and not entregas(b, "Frentes"), (respostas(), entregas(b, "Frentes")))
    # Dois minutos depois da parada, mais a volta da rotina.
    leva = espera(lambda: entregas(b, "Frentes"), 160)
    confere("o resultado chega depois, dizendo que você a parou", leva and leva[0] == "1 frente terminou.\n\nRodape: parada pelo usuário, 0 de 1.", leva)
    seguiu = espera(lambda: entregas(b, "Vitral"), 30)
    confere("e a lista segue: a sua mensagem veio depois da parada", seguiu and not lista(b).get("pausada"), (lista(b), avisos(b)[-3:]))
    espera(lambda: lista(b).get("parou"), 60)
    fecha = marca("lista_ate_terminar", {"itens": [{"n": 1, "estado": "feito", "comando": "echo rodape"}]})
    # A resposta fica 40 s aberta depois do pedido: o resultado chega com ela ainda trabalhando.
    escrever("Pode retomar o rodapé. " + marca("mensagem_para_chat", {"chat": dela()["id"], "texto": "Retoma. [ferramenta Bash echo rodape | 3] " + fecha}, so_la=True)[:-1] + " | 40]")
    confere("com você pedindo, ela a retoma", espera(lambda: ela().get("estado") == "rodando", 25), ela())
    na_fila = lambda: [e.get("de") for e in ler(t + "/data/vitral/estado.json", {}).get("filas", {}).get(b, [])]
    confere("o resultado espera a resposta dela acabar", espera(lambda: "Frentes" in na_fila(), 30), (na_fila(), ela()))
    subprocess.run(["wtype", "-k", "Escape"], env=tela())
    confere("parada por você, ela não o recebe", espera(lambda: "Interrompido." in avisos(b), 15) and "Frentes" in na_fila(), (avisos(b)[-3:], na_fila()))
    escrever("/clear")
    limpou = lambda: len(itens(b)) == 1 and avisos(b)
    if not espera(limpou, 3):
        # O primeiro Enter pode ter só escolhido o comando na lista da caixa.
        subprocess.run(["wtype", "-k", "Return"], env=tela())
    limpa = espera(limpou, 15)
    confere("o /clear limpa a conversa e leva o resultado junto", limpa and limpa[0].startswith("Conversa limpa") and not na_fila(), (itens(b)[-2:], na_fila()))
    confere("e a frente vai para as Arquivadas", dela().get("arquivado") and not lista(b), (dela(), lista(b)))
    foto("limpa")

elif parte == "queda":
    outra = nova("Oi")
    espera(lambda: any("Assistente" in i for i in itens(outra)), 20)
    c = nova("Demora bastante. [ferramenta Bash echo tres | 60]")
    d = nova("Esta também. [ferramenta Bash echo quatro | 60]")
    espera(lambda: chat(c).get("turno_aberto") and chat(d).get("turno_aberto"), 20)
    time.sleep(2)
    um_item = {"itens": [{"texto": "Página", "pronto_quando": "o arquivo existe"}]}
    texto, erro = ferramenta(c, "lista_ate_terminar", um_item)
    ferramenta(d, "lista_ate_terminar", um_item)
    confere("a lista liga no meio da resposta", not erro and espera(lambda: estados(c) == estados(d) == ["falta"], 8), texto)
    for alvo in (c, d):
        texto, erro = ferramenta(outra, "mensagem_para_chat", {"chat": alvo, "texto": "E o rodapé?"})
    na_fila = lambda: ler(t + "/data/vitral/estado.json", {}).get("filas", {})
    confere("a mensagem de outra conversa espera na fila", not erro and espera(lambda: na_fila().get(c) and na_fila().get(d), 8), texto)
    time.sleep(1)
    for p in subprocess.run(["pgrep", "-f", f"cage -- {t}/abrir.sh"], capture_output=True, text=True).stdout.split():
        filhos = subprocess.run(["pgrep", "-P", p], capture_output=True, text=True).stdout.split()
        for morto in filhos + [p]:
            os.kill(int(morto), signal.SIGKILL)
    time.sleep(2)
    # Passa o minuto que a rotina espera antes de acordar a conversa. Uma delas não estava no meio de
    # nada: só tinha a mensagem na fila.
    estado = ler(t + "/data/vitral/estado.json", {})
    for x in estado.get("chats", []):
        x["atualizado_em"] -= 120
        if x["id"] == d:
            x["turno_aberto"] = False
    estado.setdefault("filas", {})[outra] = [{"de": "Frentes", "texto": "1 frente terminou.\n\nRodapé: pronta.", "extra": "Feito: o rodapé."}]
    json.dump(estado, open(t + "/data/vitral/estado.json", "w"), ensure_ascii=False)
    subprocess.run([t + "/subir.sh"])
    seguiu = espera(lambda: [e for e in entregas(c, "Vitral") if "fech" in e.lower()], 60)
    confere("morto no meio, continua sozinho ao abrir", seguiu, (entregas(c, "Vitral"), avisos(c)))
    seguindo = espera(lambda: [e for e in entregas(c, "Vitral") if e.startswith("Até terminar: falta 1 de 1")], 90)
    confere("e volta a seguir a lista", seguindo, (entregas(c, "Vitral"), lista(c)))
    da_outra = lambda id: [i["Entrega"]["texto"] for i in itens(id) if "Entrega" in i and i["Entrega"]["de"].startswith("chat " + outra)]
    confere("a mensagem que estava na fila entra", espera(lambda: da_outra(c) == ["E o rodapé?"], 20), da_outra(c))
    entrou = espera(lambda: da_outra(d) == ["E o rodapé?"] and entregas(d, "Vitral"), 60)
    confere("o resultado das frentes entra, na conversa sem lista", espera(lambda: entregas(outra, "Frentes"), 20) == ["1 frente terminou.\n\nRodapé: pronta."], itens(outra)[-2:])
    confere("também na que não estava no meio de nada, e a lista dela segue", entrou and entregas(d, "Vitral")[0].startswith("Até terminar:"), (da_outra(d), entregas(d, "Vitral")))
    foto("voltou")

elif parte == "parar":
    a = nova("Faz a página, e não para até terminar. " + marca("lista_ate_terminar", {"itens": [
        {"texto": "Página [confere-demora] [ferramenta Bash echo pagina | 5]", "pronto_quando": "o arquivo existe"}]}))
    teclado()
    confere("a lista liga", espera(lambda: estados(a) == ["falta"], 25), lista(a))
    # O processo de mentira leva 4 s para sair: a próxima resposta espera por ele, e o Esc cai aí.
    espera(lambda: any("Assistente" in i for i in itens(a)), 25)
    time.sleep(1.5)
    foto("entre-respostas")
    subprocess.run(["wtype", "-k", "Escape"], env=tela())
    parou = espera(lambda: lista(a).get("pausada"), 10)
    confere("o Esc entre duas respostas para a lista", parou and "Interrompido." in avisos(a), (lista(a), avisos(a), entregas(a, "Vitral")))
    respostas = lambda: len([i for i in itens(a) if "Assistente" in i])
    quantas = respostas()
    foto("parada")
    time.sleep(80)
    confere("parada por você, ela não volta sozinha", respostas() == quantas and not chat(a).get("turno_aberto"), (quantas, respostas(), avisos(a)))
    escrever("Continua")
    confere("a sua mensagem a retoma", espera(lambda: entregas(a, "Vitral") and not lista(a).get("pausada") and respostas() > quantas, 40), (lista(a), entregas(a, "Vitral")))
    espera(lambda: chat(a).get("turno_aberto") and entregas(a, "Vitral"), 20)
    time.sleep(2)
    subprocess.run(["wtype", "-k", "Escape"], env=tela())
    confere("e o Esc no meio de uma resposta também a para", espera(lambda: lista(a).get("pausada") and not chat(a).get("turno_aberto"), 20), lista(a))
    escrever("Fecha " + marca("lista_ate_terminar", {"itens": [{"n": 1, "estado": "feito", "arquivo": "notas-do-chat.md"}]}))
    entrou = espera(lambda: chat(a).get("agente") == "codex" and chat(a).get("turno_aberto"), 40)
    time.sleep(3)
    foto("conferindo")
    subprocess.run(["wtype", "-k", "Escape"], env=tela())
    parou = espera(lambda: lista(a).get("pausada") and chat(a).get("agente", "claude") == "claude", 15)
    time.sleep(6)
    confere("e enquanto outro agente confere", entrou and parou and lista(a).get("pausada") and not lista(a).get("fechou_em"), (entrou, chat(a).get("agente"), lista(a), avisos(a)[-3:]))
    escrever("Pode fechar")
    fechou = espera(lambda: lista(a).get("fechou_em"), 60)
    confere("a sua mensagem retoma, ele confere e a lista fecha", fechou and lista(a)["itens"][0]["conferido"], (lista(a), avisos(a)[-3:]))

elif parte == "plano":
    def conta(como):
        json.dump(como, open(t + "/claude/falso-conta.json", "w"))

    # A primeira resposta fica 6 s aberta depois de escrever a lista: o limite entra para a segunda.
    a = nova("Faz a página, e não para até terminar. " + marca("lista_ate_terminar", {"itens": [
        {"texto": "Página [ferramenta Bash echo pagina | 4]", "pronto_quando": "o arquivo existe"}]})[:-1] + " | 6]")
    teclado()
    confere("a lista liga", espera(lambda: estados(a) == ["falta"], 30), lista(a))
    volta = int(time.time()) + 20
    conta({"limite": "session", "volta": volta})
    marcada = espera(lambda: chat(a).get("continua_em"), 40)
    # Com a folga de um minuto que o Vitral dá ao plano (`FOLGA_DA_VOLTA`).
    confere("no limite do plano, ela marca a hora de voltar", marcada and volta <= marcada <= volta + 90 and not lista(a).get("parou"), (volta, marcada, avisos(a)))
    time.sleep(1)
    foto("no-limite")
    fecha = tem_wlrctl()
    if fecha:
        if not confere("fechar a janela com ela esperando pergunta antes", fechar() and janelas()):
            sys.exit(1)
        foto("fechar")
        subprocess.run(["wtype", "-k", "Escape"], env=tela())
    respostas = lambda: len([i for i in itens(a) if "Assistente" in i])
    quantas = respostas()
    seguiu = espera(lambda: respostas() > quantas and not chat(a).get("continua_em"), 130)
    confere("e volta sozinha quando ele renova", seguiu and "Tentando de novo." in avisos(a), (respostas(), avisos(a)))
    conta({"sem_login": True})
    parou = espera(lambda: lista(a).get("parou"), 40)
    confere("sem login, para e diz por quê", parou == "a conta pede login de novo", (parou, avisos(a)[-3:]))
    foto("sem-login")
    if fecha:
        confere("com ela parada, a janela fecha sem perguntar", not fechar())

elif parte == "janela":
    a = nova("Faz a página, e não para até terminar. " + marca("lista_ate_terminar", {"itens": [
        {"texto": "Página [ferramenta Bash echo pagina | 3]", "pronto_quando": "o arquivo existe"}]}))
    confere("a lista liga", espera(lambda: estados(a) == ["falta"], 30), lista(a))
    if tem_wlrctl():
        confere("a janela fecha sem perguntar, e o Vitral continua", fechar() and not janelas(), janelas())
        respostas = lambda: len([i for i in itens(a) if "Assistente" in i])
        quantas = respostas()
        confere("a lista segue sem a janela", espera(lambda: respostas() >= quantas + 2, 60) and not lista(a).get("parou"), (quantas, respostas(), lista(a)))
        abrir(t + "/loja")
        confere("abrir o Vitral de novo a traz de volta", espera(janelas, 10))
        foto("de-volta")

elif parte == "espera":
    b = nova("Oi")
    espera(lambda: any("Assistente" in i for i in itens(b)), 20)
    a = nova("Faz a página, e não para até terminar. " + marca("lista_ate_terminar", {"itens": [
        {"texto": "Página [confere-demora] [ferramenta Bash echo pagina | 5]", "pronto_quando": "o arquivo existe"}]}) + " " + marca("pedir_ao_bot", {
            "bot": "Levantador", "pedido": "Levanta os números do mês passado, por canal, e diz qual vendeu mais e qual vendeu menos. [ferramenta Bash echo numeros | 8]"}))
    confere("a lista liga", espera(lambda: estados(a) == ["falta"], 25), lista(a))
    de_quem = lambda: [i["Entrega"]["de"] for i in itens(a) if "Entrega" in i]
    espera(lambda: len(de_quem()) >= 2, 60)
    confere("ela espera a resposta do bot antes de seguir", [d.split(" ")[0] for d in de_quem()[:2]] == ["resposta", "Vitral"], de_quem())
    texto, erro = ferramenta(a, "lista_ate_terminar", {"itens": [{"n": 1, "estado": "feito", "arquivo": "notas-do-chat.md"}]})
    confere("o item fecha com o arquivo", not erro and espera(lambda: estados(a) == ["feito"], 8), texto)
    confere("outro agente entra para conferir", espera(lambda: chat(a).get("agente") == "codex" and chat(a).get("turno_aberto"), 30), chat(a).get("agente"))
    texto, erro = ferramenta(a, "lista_ate_terminar", {"itens": [{"n": 1, "estado": "falta"}]})
    confere("quem confere não mexe na lista", erro and "só conferindo" in texto and estados(a) == ["feito"], texto)
    texto, erro = ferramenta(b, "mensagem_para_chat", {"chat": a, "texto": "E o rodapé?"})
    foto("conferindo")
    fechou = espera(lambda: lista(a).get("fechou_em"), 60)
    linhas = [("chat" if "Entrega" in i and i["Entrega"]["de"].startswith("chat " + b) else "fala" if "Assistente" in i
               else "fechou" if "Aviso" in i and i["Aviso"]["texto"].startswith("Lista fechada") else "") for i in itens(a)]
    fim = [x for x in linhas[linhas.index("chat"):] if x] if "chat" in linhas else linhas
    confere("o que chegou na conferência entra antes de a lista fechar", fechou and fim == ["chat", "fala", "fechou"], (fim, erro, texto))
    confere("e a conversa volta ao agente dela", chat(a).get("agente", "claude") == "claude", chat(a).get("agente"))
    foto("fechou")

registro = open(t + "/app.log").read() if os.path.exists(t + "/app.log") else ""
confere("nada de pânico no app", "panicked" not in registro, registro[-600:])
sys.exit(1 if falhas else 0)
PY
