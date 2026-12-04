#!/bin/bash
# O aceite do time de bots, de ponta a ponta: abre o Vitral de verdade num compositor sem tela
# (cage, headless), com dados só deste teste e o agente de mentira (ferramentas/claude-falso), e
# confere o que os testes de unidade não alcançam, porque não há teste que monte o motor inteiro:
#
#   1. o fluxo de duas etapas com hora marcada roda sozinho e termina, com o resultado das duas;
#   2. a passada que ficou "rodando" quando o app fechou vira falha ao abrir;
#   3. listar_bots mostra o time;
#   4. o navegador pede a sua licença: o chat que pergunta fica esperando, e o endereço da rede do
#      próprio aparelho é recusado até para o bot solto;
#   5. pedir a um bot solto, a mando de um chat que pergunta, também fica esperando você;
#   6. a fala de um bot no canal citando outro chega a ele, e a resposta dele volta para o canal;
#   7. a passada que acaba entra no histórico do fluxo;
#   8. um chat cria um bot (que nasce pedindo permissão) e um fluxo (que nasce sem hora);
#   9. o aviso (pedir_ao_bot com espera_resposta false) é entregue sem deixar ninguém esperando;
#  10. a sua fala sem @nome num canal com líder vai só para o líder (digitada na janela, com o
#      wtype; sem ele, esta conferência é pulada).
#  11. navegador_pedir_ajuda: sem página aberta é recusado; com uma página (servida daqui mesmo),
#      o chat fica esperando você e o navegador vem para a frente (pulada sem navegador na
#      máquina; FOTO_DA_AJUDA=<arquivo.png> guarda a tela desse momento, com o grim, e
#      FOTO_DO_CURSOR=<arquivo.png>, a do agente clicando, com o cursor e o contorno dele;
#      FOTO_DOS_BOTS=<arquivo.png>, a da tela do time com a faixa dos bots navegando;
#      FOTO_DO_CELULAR=<arquivo.png>, a da página aberta como celular).
#  12. o fluxo com etapas juntas, campos e condição: as duas juntas rodam ao mesmo tempo, os
#      campos entregues por responder_etapa são conferidos, a etapa cuja condição não vale é
#      pulada e a que vale roda; a etapa que pede campos e não os entrega faz o fluxo falhar;
#  13. `vitral --fluxo <nome> <entrada>` roda o fluxo no app aberto, com a entrada no pedido;
#  14. lembrar e esquecer mexem na memória do bot.
#
# Uso: ferramentas/aceite-do-time.sh <binario do vitral>   (precisa do cage, do curl e do python3)
# Sai com 0 se tudo passou. Leva um minuto e meio.
set -u
BIN=${1:?"uso: $0 <binario do vitral>"}
RAIZ=$(cd "$(dirname "$0")/.." && pwd)
command -v cage >/dev/null || { echo "falta o cage (o compositor sem tela): sudo dnf install cage"; exit 2; }
T=$(mktemp -d /tmp/vitral-aceite-XXXXXX)
mkdir -p "$T"/{config,data/vitral,cache,bin,estado,loja,claude} && RUN=/run/user/$(id -u)/vitral-aceite-$$ && mkdir -p "$RUN" && chmod 700 "$RUN"
python3 -I - "$T" <<'PY'
import json, sys
t = sys.argv[1]
bot = lambda i, nome, solto: {"id": i, "nome": nome, "instrucoes": "Bot de teste.", "pasta": t + "/loja", "agente": "claude", "solto": solto}
time = {
    "bots": [bot("botlev0001", "Levantador", False), bot("botred0002", "Redator", True)],
    "canais": [{"id": "cangeral01", "nome": "Geral", "bots": ["botlev0001", "botred0002"], "lider": "botred0002", "falas": []}],
    "fluxos": [
        {"id": "flurel0001", "nome": "Relatório", "com_hora": True, "horario": {"hora": 0, "minuto": 0},
         "etapas": [{"bot": "botlev0001", "pedido": "Levanta os números."}, {"bot": "botred0002", "pedido": "Escreve o resumo."}]},
        {"id": "flutria003", "nome": "Triagem", "etapas": [
            {"bot": "botlev0001", "pedido": "Levanta. [demora]", "campos": "urgente: sim/não, total: número"},
            {"bot": "botred0002", "pedido": "Confere. [demora]", "junto": True},
            {"bot": "botred0002", "pedido": "Avisa a equipe.", "se": "urgente = sim"},
            {"bot": "botlev0001", "pedido": "Arquiva {{1.total}}.", "se": "total > 100"}]},
        {"id": "flusemc004", "nome": "Sem campos", "etapas": [{"bot": "botred0002", "pedido": "Responde.", "campos": "ok: sim/não"}]},
        {"id": "flucmd0005", "nome": "Pelo comando", "etapas": [{"bot": "botred0002", "pedido": "Trata {{entrada}}."}]},
        {"id": "flumeio002", "nome": "No meio", "etapas": [{"bot": "botlev0001", "pedido": "Confere."}],
         "corrida": {"etapa": 0, "estado": "rodando", "saidas": [], "comecou_em": 1}},
    ],
}
json.dump(time, open(t + "/data/vitral/time.json", "w"), ensure_ascii=False)
# Com uma pasta de trabalho escolhida, a janela não abre nas boas-vindas (que cobririam o canal).
import os
os.makedirs(t + "/config/vitral", exist_ok=True)
json.dump({"pasta_de_trabalho": t + "/loja"}, open(t + "/config/vitral/config.json", "w"))
PY
cat > "$T/abrir.sh" <<ABRIR
#!/bin/bash
for v in \$(env | grep -o '^\(CLAUDE\|VITRAL\|ANTHROPIC\)[A-Z_0-9]*'); do unset "\$v"; done
export WAYLAND_DISPLAY=/run/user/\$(id -u)/\$WAYLAND_DISPLAY
echo "\$WAYLAND_DISPLAY" > "$T/wayland"
export PATH="$RAIZ/ferramentas/claude-falso:\$PATH" CLAUDE_FALSO=1 CLAUDE_FALSO_VERSAO=2.1.328 CLAUDE_CONFIG_DIR=$T/claude
export XDG_CONFIG_HOME=$T/config XDG_DATA_HOME=$T/data XDG_CACHE_HOME=$T/cache XDG_BIN_HOME=$T/bin XDG_STATE_HOME=$T/estado XDG_RUNTIME_DIR=$RUN
export DENTRO_DA_BANCADA=1 VITRAL_SEM_ATUALIZACAO=1 VITRAL_SEM_ANIMACAO=1 VITRAL_TELA=bots:canal
cd "$RAIZ" && exec "$BIN" > "$T/app.log" 2>&1
ABRIR
# O mesmo ambiente, para a segunda chamada do vitral (o gatilho `--fluxo`) achar o app aberto.
# (O abrir.sh já tem os caminhos escritos por extenso: troca-se só o fim da linha do exec.)
sed -e 's|^\(cd .* exec [^>]*\) > .*$|\1 "$@"|' -e '/^echo .*wayland"$/d' "$T/abrir.sh" > "$T/comando.sh" && chmod +x "$T/comando.sh"
chmod +x "$T/abrir.sh"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 XDG_RUNTIME_DIR=/run/user/$(id -u) cage -- "$T/abrir.sh" >"$T/cage.log" 2>&1 &
CAGE=$!
trap 'kill $CAGE 2>/dev/null; sleep 1; rm -rf "$RUN"; [ "${GUARDAR:-}" = 1 ] || rm -rf "$T"' EXIT

python3 -I - "$T" <<'PY'
import json, re, subprocess, sys, time
t = sys.argv[1]
falhas = []
def confere(nome, certo, detalhe=""):
    print(("ok    " if certo else "FALHA ") + nome + (("  [" + str(detalhe)[:200] + "]") if not certo and detalhe else ""))
    if not certo: falhas.append(nome)
def o_time():
    try: return json.load(open(t + "/data/vitral/time.json"))
    except Exception: return {}
def espera(condicao, segundos):
    limite = time.time() + segundos
    while time.time() < limite:
        valor = condicao()
        if valor: return valor
        time.sleep(1)
    return condicao()
fluxo = lambda nome: next((f for f in o_time().get("fluxos", []) if f["nome"] == nome), {})
estado = lambda nome: (fluxo(nome).get("corrida") or {}).get("estado")

# 1 e 2: a hora marcada e a passada que ficou no meio.
espera(lambda: estado("Relatório") == "feita", 75)
confere("o fluxo com hora marcada roda sozinho e termina", estado("Relatório") == "feita", estado("Relatório"))
confere("as duas etapas deixaram resultado", len((fluxo("Relatório").get("corrida") or {}).get("saidas", [])) == 2)
confere("a passada que ficou no meio vira falha ao abrir", isinstance(estado("No meio"), dict) and "falhou" in estado("No meio"), estado("No meio"))

# As ferramentas, chamadas como um chat as chama (o endereço do MCP sai do registro do agente de mentira).
enderecos = re.findall(r'http://127\.0\.0\.1:\d+/mcp/[0-9a-f]+/[0-9a-f]+', open(t + "/estado/claude-falso.log").read()) if espera(lambda: __import__("os").path.exists(t + "/estado/claude-falso.log"), 10) else []
bots = {b["nome"]: b.get("chat") for b in o_time().get("bots", [])}
confere("cada bot ganhou o chat dele", bool(enderecos) and all(bots.values()), bots)
if not enderecos or not all(bots.values()):
    sys.exit(1)
base, senha = enderecos[-1].rsplit("/mcp/", 1)[0], enderecos[-1].rsplit("/", 1)[1]
def chamar(chat, ferramenta, argumentos, prazo):
    corpo = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": ferramenta, "arguments": argumentos}})
    r = subprocess.run(["curl", "-s", "--max-time", str(prazo), "-X", "POST", f"{base}/mcp/{chat}/{senha}", "-H", "content-type: application/json", "-d", corpo], capture_output=True, text=True)
    if r.returncode == 28: return None  # ninguém respondeu no prazo: está esperando você
    try: return json.loads(r.stdout)["result"]
    except Exception: return {"erro": r.stdout[:200]}
texto = lambda r: (r or {}).get("content", [{}])[0].get("text", "") if isinstance(r, dict) else ""
pergunta, solto = bots["Levantador"], bots["Redator"]

import os, shutil
falas = lambda: [f.get("de", "") for f in (o_time().get("canais") or [{}])[0].get("falas", [])]
# 10: o líder do canal. A janela abriu no canal Geral, com o campo de escrever em foco (por isso
# vem antes das outras: um pedido de licença depois traz outro chat para a frente).
if shutil.which("wtype"):
    antes = len(falas())
    ambiente = dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip())
    subprocess.run(["wtype", "bom dia time"], env=ambiente)
    subprocess.run(["wtype", "-k", "Return"], env=ambiente)
    espera(lambda: "Redator" in falas()[antes + 1:], 40)
    time.sleep(8)  # se o Levantador também tivesse recebido, a resposta dele chegaria aqui
    depois = falas()[antes:]
    if not depois and shutil.which("grim"):
        subprocess.run(["grim", "/tmp/vitral-aceite-lider.png"], env=ambiente)
    confere("a fala sem @nome vai só para o líder do canal", depois[:1] == [""] and "Redator" in depois and "Levantador" not in depois, depois or "a fala não entrou no canal")
else:
    print("pulou a fala sem @nome vai só para o líder do canal (falta o wtype)")

# 3: o time.
lista = texto(chamar(solto, "listar_bots", {}, 10))
confere("listar_bots mostra os bots e o canal", "Levantador" in lista and "Redator" in lista and "Geral" in lista, lista)

# 4: a licença do navegador.
# (Sem resposta em 5 s pode ser só a página demorando: o que prova a espera é o chat ficar
# "esperando você", como o listar_chats o mostra aos outros.)
sem_resposta = chamar(pergunta, "navegador_abrir", {"url": "example.com"}, 5) is None
linha = next((l for l in texto(chamar(solto, "listar_chats", {}, 10)).splitlines() if pergunta in l), "")
confere("o navegador espera a sua licença no chat do bot que pede permissão", sem_resposta and "esperando você" in linha, linha)
recusa = chamar(solto, "navegador_abrir", {"url": "http://169.254.169.254/latest/meta-data"}, 10)
confere("o endereço da rede do aparelho é recusado até para o bot solto", bool(recusa) and recusa.get("isError") is True and "aparelho" in texto(recusa), recusa)

# 5: acordar um bot solto a mando de um chat que pergunta.
pedido = chamar(pergunta, "pedir_ao_bot", {"bot": "Redator", "pedido": "Escreve isso."}, 5)
confere("pedir a um bot solto espera a sua licença", pedido is None, pedido)

# 6: o canal entre bots.
do_canal = len(falas())
falou = chamar(solto, "falar_no_canal", {"canal": "Geral", "texto": "@levantador quanto vendeu ontem?"}, 10)
confere("o bot fala no canal", "canal" in texto(falou), falou)
espera(lambda: "Levantador" in falas()[do_canal:], 40)
confere("o citado recebe a fala e a resposta dele volta para o canal", falas()[do_canal:][:1] == ["Redator"] and "Levantador" in falas()[do_canal:], falas()[do_canal:])

# 7: o histórico.
passadas = lambda nome: [p.get("estado") for p in fluxo(nome).get("passadas", [])]
confere("a passada que terminou e a que falhou estão no histórico", passadas("Relatório") == ["feita"] and len(passadas("No meio")) == 1 and "falhou" in passadas("No meio")[0], [passadas("Relatório"), passadas("No meio")])

# 8: o bot e o fluxo criados por um chat.
criou = texto(chamar(solto, "criar_bot", {"nome": "Conferente", "instrucoes": "Confere os números antes de sair."}, 10))
novo = next((b for b in o_time().get("bots", []) if b["nome"] == "Conferente"), None)
confere("um chat cria um bot, que nasce pedindo permissão", "criado" in criou and novo is not None and not novo.get("solto"), [criou, novo])
repetido = chamar(solto, "criar_bot", {"nome": "conferente", "instrucoes": "Outro."}, 10)
confere("o nome de bot repetido é recusado", bool(repetido) and repetido.get("isError") is True, repetido)
etapas = [{"bot": "Levantador", "pedido": "Levanta."}, {"bot": "Conferente", "pedido": "Confere {{1}}.", "aprovar": True}]
criou = texto(chamar(solto, "criar_fluxo", {"nome": "Conferência", "etapas": etapas}, 10))
feito = fluxo("Conferência")
confere("um chat cria um fluxo, que nasce sem hora e sem rodar", "criado" in criou and len(feito.get("etapas", [])) == 2 and not feito.get("com_hora") and not feito.get("corrida") and feito["etapas"][1].get("aprovar") is True, [criou, feito])
sem_bot = chamar(solto, "criar_fluxo", {"nome": "Outro", "etapas": [{"bot": "Ninguém", "pedido": "x"}]}, 10)
confere("o fluxo com um bot que não existe é recusado", bool(sem_bot) and sem_bot.get("isError") is True and not fluxo("Outro"), sem_bot)

# 9: o aviso.
aviso = texto(chamar(solto, "pedir_ao_bot", {"bot": "Conferente", "pedido": "Só para saber: saiu a versão.", "espera_resposta": False}, 10))
confere("o aviso é entregue e nada volta", "Aviso entregue" in aviso, aviso)

# 12: juntas, campos e condição. O Rodar agora é da tela; aqui a passada começa pelo comando.
def comando(*argumentos):
    return subprocess.run([t + "/comando.sh", *argumentos], capture_output=True, text=True, timeout=30, env=dict(os.environ, WAYLAND_DISPLAY=os.path.basename(open(t + "/wayland").read().strip())))
corrida = lambda nome: fluxo(nome).get("corrida") or {}
comando("--fluxo", "Triagem")
espera(lambda: sorted(corrida("Triagem").get("pendentes", [])) == [0, 1], 20)
confere("as duas etapas marcadas rodam juntas", sorted(corrida("Triagem").get("pendentes", [])) == [0, 1], corrida("Triagem"))
recusa = chamar(pergunta, "responder_etapa", {"campos": {"urgente": "talvez", "total": 7}}, 10)
confere("o campo de tipo errado é recusado na hora", bool(recusa) and recusa.get("isError") is True and "sim ou não" in texto(recusa), recusa)
aceito = texto(chamar(pergunta, "responder_etapa", {"campos": {"urgente": "sim", "total": 7}}, 10))
espera(lambda: corrida("Triagem").get("campos", {}).get("0"), 10)  # o time vai ao disco na passada seguinte
confere("os campos certos são guardados", "guardados" in aceito and corrida("Triagem").get("campos", {}).get("0") == {"urgente": True, "total": 7.0}, [aceito, corrida("Triagem").get("campos")])
espera(lambda: estado("Triagem") == "feita", 60)
c = corrida("Triagem")
confere("a etapa cuja condição vale roda e a outra é pulada", estado("Triagem") == "feita" and c.get("puladas") == [3] and len(c.get("saidas", [])) == 4 and c["saidas"][2] and not c["saidas"][3], c)
comando("--fluxo", "Sem campos")
espera(lambda: isinstance(estado("Sem campos"), dict), 30)
confere("a etapa que pede campos e não os entrega faz o fluxo falhar", isinstance(estado("Sem campos"), dict) and "responder_etapa" in estado("Sem campos").get("falhou", ""), estado("Sem campos"))

# 13: o gatilho de fora, com a entrada.
saiu = comando("--fluxo", "pelo comando", "pedido 42")
espera(lambda: estado("Pelo comando") == "feita", 40)
c = corrida("Pelo comando")
# (O agente de mentira só anota o fim da mensagem: o pedido com a entrada se confere no chat do bot.)
import glob
no_pedido = any("Trata pedido 42." in open(a, encoding="utf-8").read() for a in glob.glob(t + "/data/vitral/chats/*.json"))
confere("vitral --fluxo roda o fluxo no app aberto, com a entrada", estado("Pelo comando") == "feita" and c.get("entrada") == "pedido 42" and no_pedido, [saiu.returncode, saiu.stderr[-200:], c.get("entrada"), no_pedido])

# 14: a memória do bot.
guardou = texto(chamar(solto, "lembrar", {"texto": "O dono quer respostas curtas."}, 10))
memoria = lambda: next((b.get("memoria", []) for b in o_time().get("bots", []) if b["nome"] == "Redator"), None)
confere("lembrar guarda na memória do bot", "Guardado" in guardou and memoria() == ["O dono quer respostas curtas."], [guardou, memoria()])
saiu_da_memoria = texto(chamar(solto, "esquecer", {"qual": "respostas curtas"}, 10))
confere("esquecer tira a lembrança", "Saiu" in saiu_da_memoria and memoria() == [], [saiu_da_memoria, memoria()])

# 11: a ajuda no navegador. Fica por último: deixa o chat do Redator esperando você.
sem_pagina = chamar(solto, "navegador_pedir_ajuda", {"motivo": "entrar com a sua conta"}, 10)
confere("pedir ajuda sem página aberta é recusado", bool(sem_pagina) and sem_pagina.get("isError") is True and "navegador_abrir" in texto(sem_pagina), sem_pagina)
import http.server, socketserver, threading
open(t + "/loja/index.html", "w").write("<title>Entrar</title><h1>Entrar na loja</h1><input type='password' placeholder='Senha'><button>Entrar</button>")
class Quieto(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k): super().__init__(*a, directory=t + "/loja", **k)
    def log_message(self, *a): pass
servidor = socketserver.TCPServer(("127.0.0.1", 0), Quieto)
threading.Thread(target=servidor.serve_forever, daemon=True).start()
abriu = chamar(solto, "navegador_abrir", {"url": f"http://localhost:{servidor.server_address[1]}/"}, 100)
if abriu and not abriu.get("isError") and "Entrar na loja" in texto(abriu):
    # FOTO_DOS_BOTS=<arquivo.png>: a tela do time com a faixa dos bots navegando (só a foto).
    foto = os.environ.get("FOTO_DOS_BOTS")
    if foto and shutil.which("grim"):
        time.sleep(2)
        subprocess.run(["grim", foto], env=dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip()))
    parado = chamar(solto, "navegador_pedir_ajuda", {"motivo": "digitar a senha da loja"}, 6) is None
    linha = next((l for l in texto(chamar(pergunta, "listar_chats", {}, 10)).splitlines() if solto in l), "")
    confere("o chat que pede ajuda no navegador fica esperando você", parado and "esperando você" in linha, linha)
    foto = os.environ.get("FOTO_DA_AJUDA")
    if foto and shutil.which("grim"):
        time.sleep(2)
        subprocess.run(["grim", foto], env=dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip()))
    # FOTO_DO_CELULAR=<arquivo.png>: a mesma página aberta como celular, na tela cheia (só a foto).
    foto = os.environ.get("FOTO_DO_CELULAR")
    if foto and shutil.which("grim"):
        chamar(solto, "navegador_abrir", {"url": f"http://localhost:{servidor.server_address[1]}/", "aparelho": "celular"}, 60)
        time.sleep(2)
        subprocess.run(["grim", foto], env=dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip()))
    # FOTO_DO_CURSOR=<arquivo.png>: o agente clica no botão com a página à vista, e a foto sai no
    # meio do clique, com o cursor dele e o contorno do alvo (só a foto: não é conferência).
    foto = os.environ.get("FOTO_DO_CURSOR")
    if foto and shutil.which("grim"):
        time.sleep(2)
        threading.Thread(target=lambda: chamar(solto, "navegador_clicar", {"alvo": "Entrar"}, 20), daemon=True).start()
        time.sleep(0.6)
        subprocess.run(["grim", foto], env=dict(os.environ, WAYLAND_DISPLAY=open(t + "/wayland").read().strip()))
else:
    print("pulou o chat que pede ajuda no navegador fica esperando você (a página não abriu: " + texto(abriu)[:120] + ")")

print()
print("PASSOU" if not falhas else f"FALHOU: {len(falhas)} de {len(falhas)} conferências acima")
sys.exit(1 if falhas else 0)
PY
