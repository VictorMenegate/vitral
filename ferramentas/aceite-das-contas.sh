#!/bin/bash
# O aceite da troca de conta do Claude, de ponta a ponta: abre o Vitral de verdade num compositor
# sem tela (cage), com um HOME só deste teste, duas contas de mentira (a Principal e a Trabalho,
# ver "Contas de mentira" em ferramentas/claude-falso/claude) e confere o que acontece quando o uso
# acaba, quando o login cai e quando se escolhe uma conta desconectada:
#
#   1. a Principal chega ao limite da semana: o mesmo turno continua na Trabalho, com o aviso;
#   2. o turno seguinte já começa na Trabalho, sem gastar uma tentativa na Principal;
#   3. outro chat, que nunca viu o limite, também começa direto na Trabalho e diz por quê;
#   4. o limite renova: o turno seguinte volta à Principal, com o aviso;
#   5. o limite de novo, agora com a Trabalho sem login: o chat para dizendo que falta entrar nela
#      (e não que "todas as contas chegaram ao limite");
#   6. o botão da faixa abre o login da Trabalho; com o código, o chat continua sozinho nela;
#   7. com as duas no limite, o aviso diz a primeira que volta;
#   8. o chat com a volta agendada continua sozinho depois de fechar e abrir o Vitral;
#   9. o login da Principal cai no meio de um turno: ele continua na Trabalho;
#  10. /conta numa conta sem login não finge que trocou;
#  11. escolher no seletor uma conta sem login abre o login dela, e a troca vale depois dele.
#
# Uso: ferramentas/aceite-das-contas.sh <binario do vitral>   (precisa do cage, do wtype, do curl e
# do python3). FOTOS=<pasta> guarda a tela de cada momento (grim). Sai com 0 se tudo passou.
set -u
BIN=${1:?"uso: $0 <binario do vitral>"}
RAIZ=$(cd "$(dirname "$0")/.." && pwd)
for p in cage wtype curl python3; do command -v $p >/dev/null || { echo "falta o $p"; exit 2; }; done
T=$(mktemp -d /tmp/vitral-contas-XXXXXX)
RUN=/run/user/$(id -u)/vitral-contas-$$
mkdir -p "$T"/{casa/.claude,config/vitral/contas/contax0001,data/vitral,cache,bin,estado,loja} "$RUN" && chmod 700 "$RUN"
python3 -I - "$T" <<'PY'
import json, sys
t = sys.argv[1]
conta = t + "/config/vitral/contas/contax0001"
json.dump({"pasta_de_trabalho": t + "/loja", "memoria_ao_terminar": False, "revisar_edicoes": False, "sugerir_resposta": False}, open(t + "/config/vitral/config.json", "w"))
json.dump([{"id": "contax0001", "nome": "Trabalho", "email": "trabalho@exemplo.test", "plano": "max"}], open(t + "/config/vitral/contas.json", "w"))
# Sem `user:profile`: o Vitral nem tenta buscar o uso destes tokens na Anthropic.
login = {"claudeAiOauth": {"accessToken": "falso", "scopes": ["user:inference"]}}
for pasta, email in ((t + "/casa/.claude", "principal@exemplo.test"), (conta, "trabalho@exemplo.test")):
    json.dump(login, open(pasta + "/.credentials.json", "w"))
    json.dump({"email": email, "plano": "max"}, open(pasta + "/falso-conta.json", "w"))
PY
cat > "$T/ambiente.sh" <<AMBIENTE
for v in \$(env | grep -o '^\(CLAUDE\|VITRAL\|ANTHROPIC\)[A-Z_0-9]*'); do unset "\$v"; done
export HOME=$T/casa PATH="$RAIZ/ferramentas/claude-falso:/usr/bin:/bin" CLAUDE_FALSO=1 CLAUDE_FALSO_VERSAO=2.1.346
export XDG_CONFIG_HOME=$T/config XDG_DATA_HOME=$T/data XDG_CACHE_HOME=$T/cache XDG_BIN_HOME=$T/bin XDG_STATE_HOME=$T/estado XDG_RUNTIME_DIR=$RUN
export DENTRO_DA_BANCADA=1 VITRAL_SEM_ATUALIZACAO=1 VITRAL_SEM_ANIMACAO=1
cd "$RAIZ"
AMBIENTE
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
chmod +x "$T/abrir.sh" "$T/comando.sh"
trap '[ -f "$T/cage.pid" ] && { pkill -KILL -P "$(cat "$T/cage.pid")"; kill -KILL "$(cat "$T/cage.pid")"; } 2>/dev/null; sleep 1; rm -rf "$RUN"; [ "${GUARDAR:-}" = 1 ] && echo "dados em $T" || rm -rf "$T"' EXIT

python3 -I - "$T" <<'PY'
import datetime, glob, json, os, re, shutil, subprocess, sys, time
t = sys.argv[1]
fotos = os.environ.get("FOTOS")
falhas = []
PRINCIPAL, TRABALHO = t + "/casa/.claude", t + "/config/vitral/contas/contax0001"
NOMES = {".claude": "Principal", "contax0001": "Trabalho"}


def confere(nome, certo, detalhe=""):
    print(("ok    " if certo else "FALHA ") + nome + (("  [" + str(detalhe)[:400] + "]") if not certo and detalhe != "" else ""), flush=True)
    if not certo:
        falhas.append(nome)
        foto("falha-" + re.sub(r"\W+", "-", nome.lower())[:50])


def espera(condicao, segundos):
    limite = time.time() + segundos
    while time.time() < limite:
        valor = condicao()
        if valor:
            return valor
        time.sleep(0.5)
    return condicao()


def abrir():
    if os.path.exists(t + "/wayland"):
        os.remove(t + "/wayland")
    ambiente = dict(os.environ, WLR_BACKENDS="headless", WLR_LIBINPUT_NO_DEVICES="1", XDG_RUNTIME_DIR=f"/run/user/{os.getuid()}")
    cage = subprocess.Popen(["cage", "--", t + "/abrir.sh"], stdout=open(t + "/cage.log", "a"), stderr=subprocess.STDOUT, env=ambiente)
    open(t + "/cage.pid", "w").write(str(cage.pid))
    espera(lambda: os.path.exists(t + "/wayland"), 20)
    time.sleep(5)
    # Um teclado virtual que fica: sem ele, cada `wtype` liga e desliga o teclado do compositor, e a
    # primeira tecla depois de abrir se perdia. Ele sai sozinho quando o compositor fecha.
    subprocess.Popen(["wtype", "-s", "3600000"], env=tela(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1)
    return cage


def fechar(cage):
    """Fecha o Vitral como a janela fecharia (o compositor sai junto com ele)."""
    subprocess.run(["pkill", "-TERM", "-P", str(cage.pid)])
    try:
        cage.wait(10)
    except subprocess.TimeoutExpired:
        subprocess.run(["pkill", "-KILL", "-P", str(cage.pid)])
        cage.kill()
        cage.wait(10)


def tela():
    return dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip())


def foto(nome):
    if fotos and shutil.which("grim"):
        os.makedirs(fotos, exist_ok=True)
        subprocess.run(["grim", f"{fotos}/{nome}.png"], env=tela())


def teclas(*passos):
    for p in passos:
        subprocess.run(["wtype", *p], env=tela())
        time.sleep(0.25)


def escrever(texto):
    teclas([texto])


ENTER, ESC, TAB = ["-k", "Return"], ["-k", "Escape"], ["-k", "Tab"]


def conta(pasta, **campos):
    dados = json.load(open(pasta + "/falso-conta.json"))
    for k, v in campos.items():
        if v is None:
            dados.pop(k, None)
        else:
            dados[k] = v
    json.dump(dados, open(pasta + "/falso-conta.json", "w"))


def turnos():
    """Os turnos até aqui: em que conta cada um rodou e o fim do pedido."""
    saida = []
    if not os.path.exists(t + "/estado/claude-falso.log"):
        return saida
    for linha in open(t + "/estado/claude-falso.log", encoding="utf-8"):
        d = json.loads(linha)
        if "conta" in d and "--input-format" in d["args"]:
            saida.append((NOMES.get(d["conta"], d["conta"]), d.get("pedido") or "", d["args"]))
    return saida


def contas_desde(n):
    return [c for c, *_ in turnos()[n:]]


def chats():
    achados = {}
    for arquivo in glob.glob(t + "/data/vitral/chats/*.json"):
        try:
            itens = json.load(open(arquivo, encoding="utf-8"))
        except ValueError:
            continue
        achados[os.path.basename(arquivo)[:-5]] = json.dumps(itens, ensure_ascii=False)
    return achados


def avisos(chat):
    return re.findall(r'"texto": "([^"]*)", "erro"', chats().get(chat, "")) or re.findall(r'"texto": "([^"]*)"', chats().get(chat, ""))


def nova(mensagem):
    antes = set(chats())
    subprocess.run([t + "/comando.sh", "--nova", t + "/loja", mensagem], capture_output=True, timeout=30)
    novo = espera(lambda: set(chats()) - antes, 20)
    return next(iter(novo), None)


def quieto(n, quantos, segundos=30):
    """Espera `quantos` turnos novos e mais um pouco, para ver se vem algum a mais."""
    espera(lambda: len(turnos()) >= n + quantos, segundos)
    time.sleep(4)


def no_estado(chat):
    d = json.load(open(t + "/data/vitral/estado.json", encoding="utf-8"))
    return next((c for c in d["chats"] if c["id"] == chat), {})


cage = abrir()

def ate_o_limite():
    global cage
    # 1: o limite com a outra livre.
    conta(PRINCIPAL, limite="weekly", volta=time.time() + 3 * 86400)
    a = nova("faz o rodapé")
    quieto(0, 2)
    confere("o turno que bate no limite continua na outra conta", contas_desde(0) == ["Principal", "Trabalho"], contas_desde(0))
    confere("o aviso diz de qual para qual", "A conta Principal chegou ao limite do plano; continuando na conta Trabalho." in avisos(a), avisos(a))
    confere("a escolha do chat não mudou", no_estado(a).get("conta") is None, no_estado(a).get("conta"))
    foto("1-trocou-no-limite")

    # 2: o turno seguinte.
    n = len(turnos())
    escrever("agora o topo")
    teclas(ENTER)
    quieto(n, 1)
    confere("o turno seguinte já começa na outra, sem tentar a do limite", contas_desde(n) == ["Trabalho"], contas_desde(n))
    confere("e o aviso não se repete", sum("continuando na conta" in x for x in avisos(a)) == 1, avisos(a))

    # 3: outro chat.
    n = len(turnos())
    b = nova("troca a cor")
    quieto(n, 1)
    confere("outro chat também começa direto na outra conta", contas_desde(n) == ["Trabalho"], contas_desde(n))
    confere("e diz por quê", any("chegou ao limite do plano; continuando" in x for x in avisos(b)), avisos(b))

    # 4: a volta. O plano renova já: a recusa guardada é de daqui a 3 dias, então o que solta a conta é
    # a hora; para não esperar, o limite de mentira seguinte volta em 20 s e vem de uma sessão nova.
    fechar(cage)
    conta(PRINCIPAL, limite="session", volta=int(time.time()) + 45)
    cage = abrir()
    n = len(turnos())
    c = nova("mede o banner")
    quieto(n, 2)
    confere("com o limite da sessão de 5 h, igual", contas_desde(n) == ["Principal", "Trabalho"], contas_desde(n))
    volta = json.load(open(PRINCIPAL + "/falso-conta.json"))["volta"]
    time.sleep(max(0, volta + 3 - time.time()))
    n = len(turnos())
    escrever("e o rodapé")
    teclas(ENTER)
    quieto(n, 1)
    confere("renovado o limite, o chat volta à conta escolhida", contas_desde(n) == ["Principal"], contas_desde(n))
    confere("e avisa a volta", "De volta à conta Principal." in avisos(c), avisos(c))
    foto("4-de-volta")

    # 5: o limite com a outra sem login.
    os.remove(TRABALHO + "/.credentials.json")
    fechar(cage)
    conta(PRINCIPAL, limite="weekly", volta=int(time.time()) + 2 * 86400)
    cage = abrir()
    n = len(turnos())
    d = nova("confere os preços")
    quieto(n, 1)
    confere("com a outra sem login, o chat para", contas_desde(n) == ["Principal"], contas_desde(n))
    confere("e diz que falta entrar nela", "A conta Principal chegou ao limite do plano, e a Trabalho está sem login. Entre nela para continuar." in avisos(d), avisos(d))
    foto("5-falta-entrar")

    # 6: o botão da faixa, o código e a continuação.
    n = len(turnos())
    time.sleep(1)
    teclas(["-M", "ctrl", "-k", "g", "-m", "ctrl"])
    time.sleep(1)
    teclas(ENTER)
    time.sleep(3)
    foto("6-login-da-outra")
    escrever("codigo-da-pagina")
    teclas(ENTER)
    quieto(n, 1)
    confere("entrar na outra continua o chat nela", contas_desde(n) == ["Trabalho"], contas_desde(n))
    confere("o login ficou na pasta dela", os.path.exists(TRABALHO + "/.credentials.json"))
    foto("6-continuou")

    # 7: as duas no limite.
    conta(TRABALHO, limite="session", volta=int(time.time()) + 100)
    n = len(turnos())
    escrever("mais um ajuste")
    teclas(ENTER)
    quieto(n, 1)
    confere("com as duas no limite, uma tentativa só", contas_desde(n) == ["Trabalho"], contas_desde(n))
    confere("o aviso diz a primeira que volta", any(x.startswith("Todas as contas chegaram ao limite do plano; a primeira volta às") for x in avisos(d)), avisos(d))
    foto("7-todas-no-limite")

    # 8: a volta agendada, com o Vitral fechado no meio. O botão "Às HH:MM" vem antes do Tentar de novo.
    teclas(["-M", "ctrl", "-k", "g", "-m", "ctrl"], ["-M", "shift", "-k", "Tab", "-m", "shift"], ENTER)
    espera(lambda: no_estado(d).get("continua_em"), 10)
    agendado = no_estado(d).get("continua_em")
    confere("o botão da faixa agenda a volta, e ela vai gravada no chat", bool(agendado), agendado)
    foto("8-agendada")
    if agendado:
        fechar(cage)
        n = len(turnos())
        cage = abrir()
        time.sleep(2)
        foto("8-agendada-reaberto")
        espera(lambda: len(turnos()) > n, max(10, agendado - time.time() + 70))
        time.sleep(3)
        ultimos = turnos()[n:]
        # A recusa da Principal se perdeu com o Vitral fechado: ela é tentada e o turno segue na Trabalho.
        pediu = espera(lambda: "O que parou a resposta anterior (o limite do plano, ou um erro) já deve ter passado. Continue de onde parou." in chats().get(d, ""), 10)
        confere("reaberto, ele continua sozinho na hora", pediu and [x for x, *_ in ultimos] == ["Principal", "Trabalho"], [x for x, *_ in ultimos])
        confere("e a volta agendada sai do chat", no_estado(d).get("continua_em") is None, no_estado(d).get("continua_em"))


# SO_O_LOGIN=1 pula direto para a parte do login (9 em diante), para repetir rápido.
if not os.environ.get("SO_O_LOGIN"):
    ate_o_limite()

# 9: o login da Principal cai.
conta(PRINCIPAL, limite=None, volta=None, sem_login=True)
conta(TRABALHO, limite=None, volta=None)
fechar(cage)
cage = abrir()
n = len(turnos())
e = nova("ajusta o menu")
quieto(n, 2)
confere("com o login caído, o mesmo turno continua na outra", contas_desde(n) == ["Principal", "Trabalho"], contas_desde(n))
confere("e o aviso diz que ela está sem login", "A conta Principal está sem login; continuando na conta Trabalho." in avisos(e), avisos(e))

# 10: /conta numa sem login.
escrever("/conta principal")
teclas(ENTER)
time.sleep(1)
teclas(ENTER)
espera(lambda: any("Principal está sem login, e esta conversa continua" in x for x in avisos(e)), 15)
confere("/conta numa conta sem login não finge que trocou", no_estado(e).get("conta") is None and any("Principal está sem login, e esta conversa continua" in x for x in avisos(e)), [no_estado(e).get("conta"), avisos(e)])
foto("10-barra-conta")

# 11: o seletor. Ctrl+Shift+M abre os modelos; a busca acha a linha da conta.
teclas(["-M", "ctrl", "-M", "shift", "-k", "m", "-m", "shift", "-m", "ctrl"])
time.sleep(1)
# A linha da conta é a última (quatro modelos e "Outras versões" antes dela); a Principal, a 1ª dela.
teclas(*[["-k", "Down"]] * 6, ENTER)
time.sleep(1)
foto("11-seletor")
teclas(["-k", "Down"], ENTER)
time.sleep(3)
foto("11-login-pela-escolha")
n = len(turnos())
escrever("codigo-da-pagina")
teclas(ENTER)
espera(lambda: no_estado(e).get("conta") == "principal", 15)
confere("escolher uma conta sem login abre o login, e a troca vale depois dele", no_estado(e).get("conta") == "principal", no_estado(e).get("conta"))
foto("11-trocou")
escrever("agora vai")
teclas(ENTER)
quieto(n, 1)
confere("e o turno seguinte roda nela", contas_desde(n) == ["Principal"], contas_desde(n))

print()
print("PASSOU" if not falhas else f"FALHOU: {len(falhas)} das conferências acima")
sys.exit(1 if falhas else 0)
PY
