#!/usr/bin/env python3
"""Os dados de demonstração das imagens do README (docs/imagens/): monta do zero, numa pasta, as
pastas XDG de um Vitral em inglês com uma loja de exemplo, chats com conversas de verdade (pedido,
trilha de ferramentas, resposta com código), bots, um canal e um fluxo com histórico.

Uso: python3 -I ferramentas/demo_readme.py <pasta>     (a pasta é apagada e refeita)

Quem tira as imagens é o ferramentas/prints-readme.sh, que chama este e abre o Vitral sem tela.
As datas são relativas a agora: gere de novo antes de cada rodada. Os textos ficam em inglês
porque o README principal é em inglês.
"""

import json
import os
import shutil
import subprocess
import sys
import time
import uuid

AGORA = int(time.time())
MIN = 60
HORA = 3600
DIA = 86400


def gravar(caminho, conteudo):
    os.makedirs(os.path.dirname(caminho), exist_ok=True)
    with open(caminho, "w", encoding="utf-8") as f:
        if isinstance(conteudo, str):
            f.write(conteudo)
        else:
            json.dump(conteudo, f, ensure_ascii=False, indent=1)


# ---------------------------------------------------------------- os projetos

CARRINHO = '''from decimal import Decimal

from .discounts import apply_discount


class Cart:
    def __init__(self):
        self.items = []
        self.discount = None

    def add(self, product, quantity=1):
        self.items.append((product, quantity))

    def subtotal(self):
        return sum(p.price * q for p, q in self.items)

    def total(self):
        subtotal = self.subtotal()
        if self.discount:
            return apply_discount(subtotal, self.discount)
        return subtotal
'''

DESCONTOS = '''from dataclasses import dataclass
from datetime import date
from decimal import Decimal


class InvalidDiscount(Exception):
    pass


@dataclass
class Discount:
    code: str
    percent: Decimal | None = None
    amount: Decimal | None = None
    expires: date | None = None
    uses_left: int | None = None


def apply_discount(subtotal, discount):
    if discount.expires and discount.expires < date.today():
        raise InvalidDiscount("This code has expired.")
    if discount.uses_left == 0:
        raise InvalidDiscount("This code was already used.")
    if discount.percent:
        return (subtotal * (1 - discount.percent / 100)).quantize(Decimal("0.01"))
    return max(subtotal - discount.amount, Decimal("0"))
'''


def projetos(raiz):
    """Três projetos com git: a loja, o site e o app."""
    pastas = {}
    for nome, arquivos in {
        "shop": {
            "README.md": "# Acme Shop\n\nThe online store.\n",
            "shop/cart.py": CARRINHO,
            "shop/discounts.py": DESCONTOS,
            "shop/__init__.py": "",
            "tests/test_discounts.py": "def test_percent():\n    assert True\n",
            "templates/checkout.html": "<form method='post'>\n  <input name='code'>\n  <button>Apply</button>\n</form>\n",
        },
        "site": {"index.html": "<!doctype html>\n<title>Acme</title>\n<h1>Acme</h1>\n", "css/site.css": "body { font-family: system-ui; }\n"},
        "mobile": {"package.json": '{ "name": "acme-mobile", "version": "1.4.0" }\n', "src/App.tsx": "export default function App() { return null }\n"},
    }.items():
        pasta = os.path.join(raiz, nome)
        for caminho, texto in arquivos.items():
            gravar(os.path.join(pasta, caminho), texto)
        git = lambda *a: subprocess.run(["git", "-C", pasta, *a], check=True, capture_output=True)
        git("init", "-q", "-b", "main")
        git("add", "-A")
        git("-c", "user.name=Demo", "-c", "user.email=demo@example.com", "commit", "-q", "-m", "First version")
        pastas[nome] = pasta
    # A resposta do pesquisador na foto do navegador (o [responde] do agente de mentira).
    gravar(os.path.join(pastas["shop"], ".resposta-do-navegador.md"),
           "The code works. On the checkout page I applied **FRIDAY15** and the order summary shows the discount as its own line:\n\n"
           "- Discount (FRIDAY15): **15% off** the eligible items\n- Shipping: free\n- Total: **$69.70**\n\n"
           "The message “15% off applied to eligible items.” shows next to the field.")
    # Uma mudança ainda sem commit na loja, para o painel "In the folder".
    with open(os.path.join(pastas["shop"], "shop/cart.py"), "a", encoding="utf-8") as f:
        f.write("\n    def clear(self):\n        self.items.clear()\n        self.discount = None\n")
    return pastas


# ---------------------------------------------------------------- as conversas

def usuario(texto, em):
    return {"Usuario": {"texto": texto, "anexos": [], "em": em}}


def assistente(texto, em):
    return {"Assistente": {"texto": texto, "em": em}}


def ferramenta(nome, resumo, resultado, em, durou=3, detalhe=None, arquivo=None, mudanca=None, erro=False):
    item = {"id": "toolu_demo" + uuid.uuid4().hex[:16], "nome": nome, "resumo": resumo, "resultado": resultado, "erro": erro, "em": em, "durou": durou}
    if detalhe:
        item["detalhe"] = detalhe
    if arquivo:
        item["arquivo"] = arquivo
    if mudanca:
        item["mudanca"] = mudanca
    return {"Ferramenta": item}


def pensando(texto, em, milis):
    return {"Raciocinio": {"texto": texto, "milis": milis, "em": em}}


def conversa_do_cupom(pasta, t):
    """A conversa das imagens: pedir, a trilha do turno, a resposta com código."""
    p = lambda nome: os.path.join(pasta, nome)
    itens = [
        usuario(
            "Add discount codes to the checkout. A code can be a percentage or a fixed amount, expires on a date "
            "and can be used a limited number of times. Show the error next to the field when the code is invalid.",
            t,
        ),
        pensando("The cart already has a total(); the discount fits there, with the rules in their own module so the checkout view only catches one exception.", t + 4, 6200),
        ferramenta("Read", "Read · cart.py", CARRINHO, t + 12, arquivo=p("shop/cart.py")),
        ferramenta("Grep", "Grep · def total", "shop/cart.py:18:    def total(self):", t + 20),
        ferramenta("Read", "Read · checkout.html", "<form method='post'>\n  <input name='code'>\n  <button>Apply</button>\n</form>", t + 26, arquivo=p("templates/checkout.html")),
        ferramenta("Write", "Write · discounts.py", "File created successfully at: " + p("shop/discounts.py"), t + 70, arquivo=p("shop/discounts.py"), mudanca={"entram": 26, "saem": 0, "novo": True}),
        ferramenta("Edit", "Edit · cart.py", "The file shop/cart.py has been updated.", t + 95, arquivo=p("shop/cart.py"), mudanca={"entram": 6, "saem": 1}),
        ferramenta("Edit", "Edit · checkout.html", "The file templates/checkout.html has been updated.", t + 130, arquivo=p("templates/checkout.html"), mudanca={"entram": 9, "saem": 2}),
        ferramenta("Write", "Write · test_discounts.py", "File created successfully at: " + p("tests/test_discounts.py"), t + 190, arquivo=p("tests/test_discounts.py"), mudanca={"entram": 48, "saem": 0, "novo": True}),
        ferramenta("Bash", "Bash · pytest tests/test_discounts.py", "........                                                     [100%]\n8 passed in 0.41s", t + 240, durou=9, detalhe="pytest tests/test_discounts.py"),
        assistente(
            "Discount codes are in. The rules live in `shop/discounts.py`, and the cart applies them in `total()`:\n\n"
            "- **Percentage or fixed amount**, never below zero.\n"
            "- **Expiry date and a usage limit**: an expired or used-up code raises `InvalidDiscount`.\n"
            "- **The error shows next to the field** on the checkout, without reloading what the customer typed.\n\n"
            "The heart of it:\n\n"
            "```python\ndef apply_discount(subtotal, discount):\n    if discount.expires and discount.expires < date.today():\n"
            "        raise InvalidDiscount(\"This code has expired.\")\n    if discount.percent:\n"
            "        return (subtotal * (1 - discount.percent / 100)).quantize(Decimal(\"0.01\"))\n"
            "    return max(subtotal - discount.amount, Decimal(\"0\"))\n```\n\n"
            "All 8 tests in `tests/test_discounts.py` pass. Do you want codes to stack with items that are already on sale, or should a sale item ignore the code?",
            t + 262,
        ),
    ]
    return itens


def conversa_curta(pedido, resposta, t):
    return [usuario(pedido, t), assistente(resposta, t + 95)]


def chat(cid, titulo, pasta, t, agente="claude", lido=True, fixado=False, bot=None):
    entrada = {
        "id": cid, "titulo": titulo, "agente": agente, "sessao": str(uuid.uuid4()), "sessao_criada": True, "cwd": pasta,
        "modelo": None, "permissao": None, "permitidas": ["edicoes"], "esforco": None, "conta": None, "contexto": 24000,
        "janela": 200000, "comandos": ["clear", "compact"], "criado_em": t - HORA, "atualizado_em": t, "custo_usd": 0.0,
        "fixado": fixado, "arquivado": False, "lido_em": t if lido else t - 10, "turno_aberto": False,
    }
    if bot:
        entrada["bot"] = bot
    return entrada


def montar(raiz):
    if os.path.exists(raiz):
        if not os.path.exists(os.path.join(raiz, ".demo-do-readme")):
            sys.exit(f"{raiz} existe e não é uma demonstração: não apago.")
        shutil.rmtree(raiz)
    os.makedirs(raiz)
    gravar(os.path.join(raiz, ".demo-do-readme"), "")
    pastas = projetos(os.path.join(raiz, "projects"))
    loja, site, app = pastas["shop"], pastas["site"], pastas["mobile"]
    dados = os.path.join(raiz, "data", "vitral")

    chats, itens = [], {}

    def novo(cid, titulo, pasta, t, conversa, **kw):
        chats.append(chat(cid, titulo, pasta, t, **kw))
        itens[cid] = conversa

    t0 = AGORA - 9 * MIN
    novo("c0cupom001", "Discount codes at checkout", loja, t0 + 505, conversa_do_cupom(loja, t0))
    novo("c0frete002", "Free shipping over $50", loja, AGORA - 14 * MIN, conversa_curta(
        "Give free shipping on orders over $50, except for oversized items.",
        "Free shipping now kicks in at $50 in `shipping.py`, and oversized items keep their own rate. The banner on the cart says how much is left to reach it.",
        AGORA - 16 * MIN), lido=False)
    novo("c0vitri003", "Product page loads slowly on mobile", site, AGORA - 38 * MIN, conversa_curta(
        "The product page takes 4 s to show on a phone. Find out why.",
        "Two things hold it back: the hero image is 2.4 MB and blocks the first paint, and the reviews widget loads in the head. I resized the image, set it to load eagerly with a width, and moved the widget to after the page shows. Largest Contentful Paint went from 4.1 s to 1.6 s in the lab test.",
        AGORA - 41 * MIN), agente="codex")
    novo("c0login004", "Sign in with Apple", app, AGORA - 2 * HORA, conversa_curta(
        "Add Sign in with Apple next to Google on the login screen.",
        "The button is on the login screen, under Google, and the token is checked on the server before the account is created. It needs the Apple key in the environment to work outside the simulator.",
        AGORA - 2 * HORA - 3 * MIN), fixado=True)
    novo("c0export005", "Export orders to CSV", loja, AGORA - 5 * HORA, conversa_curta(
        "Let the admin export the orders of a period to CSV.",
        "The orders page in the admin has an **Export CSV** button that takes the filter you are seeing (dates, status). Big periods stream the file instead of building it in memory.",
        AGORA - 5 * HORA - 4 * MIN), agente="gemini")
    novo("c0dark006", "Dark mode for the site", site, AGORA - 9 * HORA, conversa_curta(
        "Make the site follow the system's dark mode.",
        "The site follows the system setting through `prefers-color-scheme`, with the colors in CSS variables, and the logo has a light version for the dark background.",
        AGORA - 9 * HORA - 6 * MIN))
    novo("c0push007", "Push notifications for order status", app, AGORA - 1 * DIA, conversa_curta(
        "Send a push notification when an order ships.",
        "When an order changes to shipped, the server sends a push with the tracking link. Customers who turned notifications off get an e-mail instead.",
        AGORA - 1 * DIA - 5 * MIN))
    novo("c0seo008", "SEO for category pages", site, AGORA - 2 * DIA, conversa_curta(
        "Improve the titles and descriptions of the category pages.",
        "Each category page now has its own title and description built from the category name and the number of products, plus the structured data for the breadcrumbs.",
        AGORA - 2 * DIA - 4 * MIN))
    novo("c0deps009", "Update the dependencies", app, AGORA - 4 * DIA, conversa_curta(
        "Update the app dependencies and tell me what breaks.",
        "Everything updated except the navigation library, whose new major version changes how deep links are declared. I left it on the old version and listed the changes it needs.",
        AGORA - 4 * DIA - 7 * MIN), agente="codex")

    # Os bots, com o chat de cada um (o rosto e o estado aparecem na aba dos bots).
    bots = [
        {"id": "botpesq130", "nome": "Researcher", "papel": "Research", "cor": 0.666, "instrucoes": "You find out how things are: read the code, the logs and the web, and report the facts with where they came from.", "pasta": loja, "agente": "claude", "modelo": "sonnet", "reservas": [{"agente": "codex"}], "solto": True, "memoria": ["The shop runs on Python 3.12 with PostgreSQL.", "Prices are always in USD with two decimals."]},
        {"id": "botescr102", "nome": "Writer", "papel": "Copy", "cor": 0.0, "instrucoes": "You write the copy customers read: short, friendly, no jargon.", "pasta": site, "agente": "gemini", "reservas": [{"agente": "claude", "modelo": "haiku"}], "solto": False},
        {"id": "botrevi017", "nome": "Reviewer", "papel": "Review", "cor": 0.333, "instrucoes": "You review changes before they ship: tests, edge cases and anything that could break checkout.", "pasta": loja, "agente": "codex", "reservas": [{"agente": "claude", "modelo": "opus"}]},
    ]
    for b in bots:
        cid = "cb" + b["id"][3:]
        b["chat"] = cid
        novo(cid, b["nome"], b["pasta"], AGORA - 20 * MIN, conversa_curta("What is on your list today?", "Nothing pending.", AGORA - 25 * MIN), agente=b["agente"], bot=b["id"])
    canal = {
        "id": "canlanc001", "nome": "Launch", "bots": [b["id"] for b in bots], "lider": "botpesq130",
        "falas": [
            {"de": "", "texto": "We launch discount codes on Friday. What is still missing?", "quando": AGORA - 30 * MIN},
            {"de": "Researcher", "texto": "The code works and the 10 tests pass. Missing: the e-mail that announces it and a last review of the checkout. @Writer can you draft the e-mail? @Reviewer can you check the checkout?", "quando": AGORA - 28 * MIN},
            {"de": "Writer", "texto": "Draft is ready: \"Your next order, 15% off. Use code FRIDAY15 at checkout until Sunday.\" Short subject line: \"15% off, this weekend only\".", "quando": AGORA - 24 * MIN},
            {"de": "Reviewer", "texto": "Checkout reviewed. One fix before launch: an expired code showed a server error instead of the message; it now shows \"This code has expired.\" next to the field. Good to go.", "quando": AGORA - 19 * MIN},
            {"de": "", "texto": "Great. @Writer schedule the e-mail for Friday 9 am.", "quando": AGORA - 12 * MIN},
            {"de": "Writer", "texto": "Scheduled for Friday at 9:00, to everyone who bought in the last 6 months.", "quando": AGORA - 11 * MIN},
        ],
    }
    passada = lambda dias, estado, etapa, resumo, dura: {"comecou_em": AGORA - dias * DIA, "terminou_em": AGORA - dias * DIA + dura, "estado": estado, "etapa": etapa, "resumo": resumo}
    fluxo = {
        "id": "flusem0001", "nome": "Weekly sales report", "com_hora": True,
        # Já rodou hoje: abrir o app não começa outra passada.
        "dia_da_ultima": [time.localtime(AGORA).tm_year, time.localtime(AGORA).tm_yday],
        "horario": {"hora": 8, "minuto": 0, "dias": [0]},
        "etapas": [
            {"bot": "botpesq130", "pedido": "Pull last week's orders, revenue and the top 10 products, compared with the week before.", "campos": "revenue: number, orders: number, alert: yes/no"},
            {"bot": "botrevi017", "pedido": "Check the numbers in {{1}} against the payments report and point out anything that does not match.", "junto": True},
            {"bot": "botescr102", "pedido": "Write the report for the team in five short lines, starting with revenue: {{1.revenue}}.", "aprovar": True},
            {"bot": "botescr102", "pedido": "Write a separate note explaining the drop, with what to look at first.", "se": "alert = yes"},
        ],
        "corrida": {"etapa": 3, "estado": "feita", "comecou_em": AGORA - 2 * DIA, "saidas": [
            "Revenue $48,210 (+12%), 1,312 orders (+9%). Top product: the ceramic mug set.",
            "Orders and payments match. Two refunds from Sunday are still pending at the bank.",
            "Revenue $48,210, up 12% on the week before. 1,312 orders. The mug set led again. Two refunds are pending at the bank. Discount codes launch on Friday.",
            "",
        ], "puladas": [3], "campos": {"0": {"revenue": 48210.0, "orders": 1312.0, "alert": False}}},
        "passadas": [
            passada(23, "feita", 3, "Revenue $41,870 (+4%), 1,150 orders.", 260),
            passada(16, {"falhou": "the payments report was not ready"}, 1, "", 95),
            passada(9, "feita", 3, "Revenue $43,020 (+3%), 1,204 orders.", 248),
            passada(2, "feita", 3, "Revenue $48,210, up 12% on the week before.", 272),
        ],
    }
    gravar(os.path.join(dados, "time.json"), {"bots": bots, "canais": [canal], "fluxos": [fluxo]})

    gravar(os.path.join(dados, "estado.json"), {"versao": 3, "chats": chats, "filas": {}, "ocorrencias": [], "visto_em": AGORA,
                                                "claude_code": {"importadas": [], "pendente": False, "ultima_vez": AGORA}})
    for cid, conversa in itens.items():
        gravar(os.path.join(dados, "chats", cid + ".json"), conversa)
    gravar(os.path.join(dados, "formato"), "3")
    gravar(os.path.join(dados, "migracao.json"), {"concluida_em": AGORA, "raizes": []})

    # DEMO_CHAT escolhe o chat aberto (o do bot pesquisador, cbpesq130, na foto do navegador).
    aberto = os.environ.get("DEMO_CHAT", "c0cupom001")
    config = os.path.join(raiz, "config", "vitral")
    gravar(os.path.join(config, "config.json"), {"lingua": "en", "pasta_de_trabalho": loja, "avisos_no_app": False, "sugerir_resposta": False})
    gravar(os.path.join(config, "interface.json"), {
        "zoom": 1.0, "ultimo_chat": aberto, "painel": False,
        "arranjo": {"paineis": [{"abas": [aberto] if aberto.startswith("cb") else ["c0cupom001", "c0frete002", "c0vitri003"], "chat": aberto}], "ativo": 0, "lista_recolhida": False,
                    "largura_lista": 250.0, "largura_direita": 260.0, "conversas": [], "divisoes": [], "maximizada": True},
        "rascunhos": {},
    })
    # O Claude com login (de mentira) e o uso do plano: sem ele, a caixa avisa "Claude is signed
    # out". Sem a permissão de ler o uso no token, o Vitral não vai à rede.
    iso = lambda quando: time.strftime("%Y-%m-%dT%H:%M:%S+00:00", time.gmtime(quando))
    gravar(os.path.join(raiz, ".claude", ".credentials.json"), {"claudeAiOauth": {"accessToken": "falso", "scopes": ["user:inference"]}})
    gravar(os.path.join(raiz, ".claude.json"), {
        "oauthAccount": {"planDisplayName": "Max 5x"},
        "cachedUsageUtilization": {"fetchedAtMs": AGORA * 1000, "utilization": {
            "five_hour": {"utilization": 42, "resets_at": iso(AGORA + 2 * HORA + 10 * MIN)},
            "seven_day": {"utilization": 23, "resets_at": iso(AGORA + 4 * DIA)},
        }},
    })
    for pasta in ("cache", "bin", "state", "claude"):
        os.makedirs(os.path.join(raiz, pasta), exist_ok=True)
    print(raiz)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    montar(os.path.abspath(sys.argv[1]))
