#!/usr/bin/env python3
"""Gera os desenhos do app Android a partir dos do Vitral do computador, em res/drawable: os ícones
(Lucide, os mesmos da janela), as marcas dos agentes (assets/marcas) e o V do logo, que é também o
ícone do app e o da notificação. Rode de novo quando um deles mudar; o resultado é versionado.

Uso: celular/desenhos.py <pasta com os .svg do Lucide>
     (no cache do cargo: ~/.cargo/registry/src/*/gpui-kit-assets-*/assets/icons)
Precisa do Pillow, só para o ícone do app."""
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
RES = RAIZ / 'celular/app/src/main/res'

ICONES = """arrow-left plus search settings x arrow-up square paperclip image camera chevron-right
chevron-down check copy pin pin-off archive archive-restore pencil mail ellipsis-vertical scan-line
clipboard-paste monitor unplug triangle-alert shield-question-mark circle-question-mark list-checks
folder shield-check rotate-ccw bell trash download file clock external-link bot users-round
circle-check gauge corner-down-right""".split()

# Quantos números cada comando de um caminho leva.
QUANTOS = {'m': 2, 'l': 2, 'h': 1, 'v': 1, 'c': 6, 's': 4, 'q': 4, 't': 2, 'a': 7, 'z': 0}
NUMERO = re.compile(r'[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?')


def curto(n):
    return ('%.3f' % n).rstrip('0').rstrip('.') or '0'


def caminho(d):
    """O caminho com um espaço entre os números: o Android não entende as marcas do arco coladas
    ("a1 1 0 01.5.5"), que o SVG aceita."""
    i, saida, comando = 0, [], None
    while i < len(d):
        c = d[i]
        if c.isspace() or c == ',':
            i += 1
            continue
        if c.isalpha():
            comando = c
            i += 1
            if comando in 'zZ':
                saida.append('Z')
                continue
        args = []
        while len(args) < QUANTOS[comando.lower()]:
            while d[i].isspace() or d[i] == ',':
                i += 1
            if comando in 'aA' and len(args) in (3, 4):
                args.append(d[i])
                i += 1
                continue
            m = NUMERO.match(d, i)
            args.append(curto(float(m.group())))
            i = m.end()
        # O "m" que abre um caminho é absoluto mesmo minúsculo; num desenho de vários caminhos num só,
        # ele partiria de onde o anterior parou.
        saida.append(('M' if comando == 'm' and not saida else comando) + ' '.join(args))
        # Os pares que sobram depois de um "m" são linhas.
        comando = {'m': 'l', 'M': 'L'}.get(comando, comando)
    return ''.join(saida)


def sem_ns(tag):
    return tag.split('}')[-1]


def caminho_da_forma(e):
    a = lambda n, p=0.0: float(e.get(n, p))
    tag = sem_ns(e.tag)
    if tag == 'path':
        return caminho(e.get('d'))
    if tag == 'line':
        return f"M{curto(a('x1'))} {curto(a('y1'))}L{curto(a('x2'))} {curto(a('y2'))}"
    if tag in ('polyline', 'polygon'):
        n = [curto(float(v)) for v in NUMERO.findall(e.get('points'))]
        pontos = [f'{x} {y}' for x, y in zip(n[::2], n[1::2])]
        return 'M' + 'L'.join(pontos) + ('Z' if tag == 'polygon' else '')
    if tag in ('circle', 'ellipse'):
        rx, ry = (a('r'), a('r')) if tag == 'circle' else (a('rx'), a('ry'))
        cx, cy, rx, ry, dois = curto(a('cx') - rx), curto(a('cy')), curto(rx), curto(ry), curto(2 * rx)
        return f'M{cx} {cy}a{rx} {ry} 0 1 0 {dois} 0a{rx} {ry} 0 1 0 -{dois} 0Z'
    if tag == 'rect':
        x, y, w, h = a('x'), a('y'), a('width'), a('height')
        r = min(a('rx', a('ry')), w / 2, h / 2)
        canto = lambda dx, dy: f'a{curto(r)} {curto(r)} 0 0 1 {curto(dx)} {curto(dy)}' if r else ''
        return (f'M{curto(x + r)} {curto(y)}h{curto(w - 2 * r)}{canto(r, r)}v{curto(h - 2 * r)}{canto(-r, r)}'
                f'h{curto(2 * r - w)}{canto(-r, -r)}v{curto(2 * r - h)}{canto(r, -r)}Z')
    raise ValueError(tag)


def vetor(miolo, lado=24, tamanho=24, extra=''):
    return ('<!-- Gerado por celular/desenhos.py. -->\n'
            f'<vector xmlns:android="http://schemas.android.com/apk/res/android"{extra}\n'
            f'    android:width="{tamanho}dp"\n    android:height="{tamanho}dp"\n'
            f'    android:viewportWidth="{lado}"\n    android:viewportHeight="{lado}">\n{miolo}</vector>\n')


def icone(svg):
    formas = [e for e in ET.parse(svg).getroot().iter() if sem_ns(e.tag) in ('path', 'line', 'polyline', 'polygon', 'circle', 'ellipse', 'rect')]
    dados = ''.join(caminho_da_forma(e) for e in formas)
    return vetor(f'    <path\n        android:pathData="{dados}"\n        android:strokeWidth="2"\n        android:strokeColor="#FFFFFFFF"\n'
                 '        android:strokeLineCap="round"\n        android:strokeLineJoin="round" />\n')


def marca(svg):
    raiz = ET.parse(svg).getroot()
    degrade = next((e for e in raiz.iter() if sem_ns(e.tag) == 'linearGradient'), None)
    miolo, extra = '', ''

    def andar(e, fill, regra):
        nonlocal miolo, extra
        fill, regra = e.get('fill', fill), e.get('fill-rule', regra)
        if sem_ns(e.tag) == 'path':
            tipo = '\n        android:fillType="evenOdd"' if regra == 'evenodd' else ''
            dados = caminho(e.get('d'))
            if fill.startswith('url'):
                extra = '\n    xmlns:aapt="http://schemas.android.com/aapt"'
                p = lambda n: curto(24 * float(degrade.get(n)))
                paradas = ''.join(f'                <item\n                    android:color="{s.get("stop-color")}"\n                    android:offset="{s.get("offset")}" />\n' for s in degrade)
                miolo += (f'    <path\n        android:pathData="{dados}"{tipo}>\n        <aapt:attr name="android:fillColor">\n'
                          f'            <gradient\n                android:endX="{p("x2")}"\n                android:endY="{p("y2")}"\n'
                          f'                android:startX="{p("x1")}"\n                android:startY="{p("y1")}"\n                android:type="linear">\n'
                          f'{paradas}            </gradient>\n        </aapt:attr>\n    </path>\n')
            else:
                miolo += f'    <path\n        android:fillColor="{fill}"{tipo}\n        android:pathData="{dados}" />\n'
        for filho in e:
            if sem_ns(filho.tag) != 'defs':
                andar(filho, fill, regra)

    andar(raiz, '#000000', 'nonzero')
    return vetor(miolo, extra=extra)


# ---------- o V ----------

def contorno_do_v():
    """O contorno do V (o branco de assets/vitral-v.png), em unidades de 256: segue a beirada do
    desenho ampliado e guarda só os pontos que mudam a curva."""
    from PIL import Image
    K = 4
    v = Image.open(RAIZ / 'assets/vitral-v.png').convert('RGBA')
    v = v.resize((v.width * K, v.height * K), Image.LANCZOS)
    dentro = {(i % v.width, i // v.width) for i, (r, g, b, a) in enumerate(v.getdata()) if a > 127 and r > 243}
    # Anda pela beirada com o lado de dentro à direita.
    inicio = min(dentro, key=lambda p: (p[1], p[0]))
    ponto, direcao, contorno = inicio, (1, 0), []
    while True:
        contorno.append(ponto)
        x, y = ponto
        dx, dy = direcao
        # Os dois quadradinhos à frente: o da direita e o da esquerda de quem anda.
        frente = {(1, 0): ((x, y), (x, y - 1)), (0, 1): ((x - 1, y), (x, y)), (-1, 0): ((x - 1, y - 1), (x - 1, y)), (0, -1): ((x, y - 1), (x - 1, y - 1))}[direcao]
        direita, esquerda = (p in dentro for p in frente)
        if not direita:
            direcao = (-dy, dx)
        elif esquerda:
            direcao = (dy, -dx)
        ponto = (x + direcao[0], y + direcao[1])
        if ponto == inicio:
            break
    # Suaviza os degraus dos pixels e tira os pontos que sobram.
    n, meia = len(contorno), 6
    liso = [(sum(contorno[(i + j) % n][0] for j in range(-meia, meia + 1)) / (2 * meia + 1), sum(contorno[(i + j) % n][1] for j in range(-meia, meia + 1)) / (2 * meia + 1)) for i in range(n)]

    def enxugar(p, folga):
        (x1, y1), (x2, y2) = p[0], p[-1]
        lado = ((x2 - x1) ** 2 + (y2 - y1) ** 2) ** 0.5 or 1
        longe, onde = max(((abs((x2 - x1) * (y1 - y) - (x1 - x) * (y2 - y1)) / lado, i) for i, (x, y) in enumerate(p)), default=(0, 0))
        if longe <= folga:
            return [p[0], p[-1]]
        return enxugar(p[:onde + 1], folga)[:-1] + enxugar(p[onde:], folga)

    meio = n // 2
    pontos = enxugar(liso[:meio + 1], 0.28)[:-1] + enxugar(liso[meio:] + liso[:1], 0.28)[:-1]
    return [(x / K, y / K) for x, y in pontos]


def v_em(contorno, escala, dx, dy):
    return 'M' + 'L'.join(f'{curto(x * escala + dx)} {curto(y * escala + dy)}' for x, y in contorno) + 'Z'


def main():
    lucide = Path(sys.argv[1])
    desenhos = RES / 'drawable'
    desenhos.mkdir(parents=True, exist_ok=True)
    for nome in ICONES:
        (desenhos / f"ic_{nome.replace('-', '_')}.xml").write_text(icone(lucide / f'{nome}.svg'), encoding='utf-8')
    for svg in sorted((RAIZ / 'assets/marcas').glob('*-glifo.svg')):
        (desenhos / f"marca_{svg.stem.removesuffix('-glifo')}.xml").write_text(marca(svg), encoding='utf-8')

    v = contorno_do_v()
    x0, x1 = min(x for x, _ in v), max(x for x, _ in v)
    y0, y1 = min(y for _, y in v), max(y for _, y in v)
    branco = lambda dados: f'    <path\n        android:fillColor="#FFFFFFFF"\n        android:pathData="{dados}" />\n'
    # Solto, ele enche o quadrado de 24 com a margem dos ícones.
    escala = 20 / max(x1 - x0, y1 - y0)
    solto = v_em(v, escala, 12 - escala * (x0 + x1) / 2, 12 - escala * (y0 + y1) / 2)
    (desenhos / 'vitral_v.xml').write_text(vetor(branco(solto)), encoding='utf-8')
    (desenhos / 'vitral_aviso.xml').write_text(vetor(branco(solto)), encoding='utf-8')
    # No ícone do app, o quadro tem 108 e aparecem os 72 do meio: o ícone do computador, inteiro.
    escala = 72 / 256
    (desenhos / 'ic_launcher_frente.xml').write_text(vetor(branco(v_em(v, escala, 18, 18)), 108, 108), encoding='utf-8')

    sys.path.insert(0, str(RAIZ / 'ferramentas/logo'))
    sys.dont_write_bytecode = True
    from PIL import Image
    import previa
    fundo = previa.quadro(432, 4.0).convert('RGB').resize((432, 432), Image.LANCZOS)
    (RES / 'drawable-nodpi').mkdir(exist_ok=True)
    fundo.save(RES / 'drawable-nodpi/ic_launcher_fundo.webp', quality=88, method=6)
    (RES / 'mipmap-anydpi-v26').mkdir(exist_ok=True)
    (RES / 'mipmap-anydpi-v26/ic_launcher.xml').write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@drawable/ic_launcher_fundo" />\n    <foreground android:drawable="@drawable/ic_launcher_frente" />\n'
        '    <monochrome android:drawable="@drawable/ic_launcher_frente" />\n</adaptive-icon>\n', encoding='utf-8')
    print(len(v), 'pontos no V;', sum(1 for _ in desenhos.iterdir()), 'desenhos')


if __name__ == '__main__':
    main()
