#!/usr/bin/env python3
"""Telas do celular lado a lado numa imagem só, com os cantos redondos e o fundo transparente: é a
docs/imagens/celular.png dos READMEs. As telas saem do celular virtual (`adb exec-out screencap -p`),
com o app conectado a um Vitral aberto nos dados de ferramentas/demo_readme.py.

Uso: python3 -I ferramentas/juntar-telas.py <saida.png> <tela.png> [tela.png...]
"""

import sys

from PIL import Image, ImageDraw

LARGURA = 400
VAO = 36
CANTO = 34


def tela(caminho):
    original = Image.open(caminho).convert("RGB")
    imagem = original.resize((LARGURA, round(original.height * LARGURA / original.width)), Image.LANCZOS).convert("RGBA")
    # O canto desenhado maior e reduzido sai liso.
    quatro = Image.new("L", (imagem.width * 4, imagem.height * 4), 0)
    ImageDraw.Draw(quatro).rounded_rectangle((0, 0, quatro.width - 1, quatro.height - 1), CANTO * 4, fill=255)
    imagem.putalpha(quatro.resize(imagem.size, Image.LANCZOS))
    # O aro separa a tela preta de uma página escura.
    aro = Image.new("RGBA", quatro.size, (0, 0, 0, 0))
    ImageDraw.Draw(aro).rounded_rectangle((4, 4, aro.width - 5, aro.height - 5), CANTO * 4, outline=(255, 255, 255, 46), width=8)
    imagem.alpha_composite(aro.resize(imagem.size, Image.LANCZOS))
    return imagem


def main(saida, caminhos):
    telas = [tela(c) for c in caminhos]
    junta = Image.new("RGBA", (sum(t.width for t in telas) + VAO * (len(telas) - 1), max(t.height for t in telas)), (0, 0, 0, 0))
    x = 0
    for t in telas:
        junta.alpha_composite(t, (x, 0))
        x += t.width + VAO
    junta.save(saida, optimize=True)
    print(saida, junta.size)


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2:])
