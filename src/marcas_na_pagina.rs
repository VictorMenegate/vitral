//! As marcas que você faz numa página do navegador para o agente mudar (dono, 02/12/2026: "marcar
//! algo na tela pra elas alterarem"): a imagem da página com as marcas numeradas e a mensagem que
//! vai ao chat, com o que achar de cada uma (o seletor, o texto, a posição, os estilos e o seu
//! comentário). Como no Design Mode do Cursor e nas anotações do Codex: o elemento marcado vai com
//! dados para achar o código dele, e a imagem mostra onde está.

use crate::navegador::{Foto, Inspecao};

/// Uma marca pronta para ir: o que a página disse dela, se é uma área e o seu comentário.
pub struct Marca<'a> {
    pub info: &'a Inspecao,
    pub area: bool,
    pub comentario: &'a str,
}

/// A cor das marcas na imagem (o azul de destaque do Vitral).
const COR: [u8; 4] = [77, 124, 255, 255];

/// Os algarismos de 3 por 5 pontos, uma linha de bits por linha do desenho.
const ALGARISMOS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// A foto da página (BGRA) com cada caixa contornada e numerada a partir de 1, em PNG. As caixas
/// estão em px de CSS da página; a foto pode ter outro tamanho (`Foto::pagina`).
pub fn imagem_marcada(foto: &Foto, caixas: &[[f32; 4]]) -> Option<Vec<u8>> {
    let (largura, altura) = (foto.largura as i64, foto.altura as i64);
    let mut rgba = foto.bgra.as_ref().clone();
    rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let escala = foto.largura as f32 / foto.pagina.0.max(1) as f32;
    let mut ponto = |x: i64, y: i64, cor: [u8; 4]| {
        if (0..largura).contains(&x) && (0..altura).contains(&y) {
            let i = ((y * largura + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&cor);
        }
    };
    let espessura = (3. * escala).round().max(2.) as i64;
    for (n, caixa) in caixas.iter().enumerate() {
        let [x, y, l, a] = caixa.map(|v| (v * escala).round() as i64);
        // O contorno, por fora da caixa.
        for d in 1..=espessura {
            for i in (x - d)..=(x + l + d) {
                ponto(i, y - d, COR);
                ponto(i, y + a + d, COR);
            }
            for j in (y - d)..=(y + a + d) {
                ponto(x - d, j, COR);
                ponto(x + l + d, j, COR);
            }
        }
        // O número, num quadrado no canto de cima, à esquerda (dentro da imagem).
        let digitos: Vec<usize> = (n + 1).to_string().bytes().map(|b| (b - b'0') as usize).collect();
        let celula = (3. * escala).round().max(2.) as i64;
        let (largura_num, altura_num) = (digitos.len() as i64 * 4 * celula - celula, 5 * celula);
        let margem = 2 * celula;
        let (lado_l, lado_a) = (largura_num + 2 * margem, altura_num + 2 * margem);
        let (bx, by) = ((x - espessura).clamp(0, (largura - lado_l).max(0)), (y - espessura - lado_a).max(0));
        for j in by..by + lado_a {
            for i in bx..bx + lado_l {
                ponto(i, j, COR);
            }
        }
        for (k, d) in digitos.iter().enumerate() {
            for (linha, bits) in ALGARISMOS[*d].iter().enumerate() {
                for coluna in 0..3 {
                    if bits & (0b100 >> coluna) != 0 {
                        let (ox, oy) = (bx + margem + k as i64 * 4 * celula + coluna * celula, by + margem + linha as i64 * celula);
                        for j in oy..oy + celula {
                            for i in ox..ox + celula {
                                ponto(i, j, [255, 255, 255, 255]);
                            }
                        }
                    }
                }
            }
        }
    }
    let imagem = image::RgbaImage::from_raw(foto.largura, foto.altura, rgba)?;
    let mut png = Vec::new();
    imagem.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

/// A mensagem ao chat com as marcas: a página, e de cada marca o seu comentário e o que achar
/// dela. A imagem vai anexada.
pub fn mensagem(titulo: &str, url: &str, marcas: &[Marca]) -> String {
    let mut texto = format!(
        "[Marcas na página] {titulo} ({url})\nMarquei {} {} nesta página para você mudar. A imagem anexada mostra a página com as marcas numeradas.\n",
        marcas.len(),
        if marcas.len() == 1 { "coisa" } else { "coisas" }
    );
    for (n, marca) in marcas.iter().enumerate() {
        let comentario = marca.comentario.trim();
        texto.push_str(&format!("\n{}. {}\n", n + 1, if comentario.is_empty() { "(sem comentário: veja a marca na imagem)".to_string() } else { format!("\"{comentario}\"") }));
        let [x, y, l, a] = marca.info.caixa.map(|v| v.round() as i64);
        if marca.area {
            texto.push_str(&format!("   Área em x={x}, y={y}, {l}x{a} px"));
            if !marca.info.dentro.is_empty() {
                texto.push_str(&format!("; dentro: {}", marca.info.dentro.join(", ")));
            }
        } else {
            texto.push_str(&format!("   Elemento <{}>", marca.info.tag));
            if !marca.info.texto.is_empty() {
                texto.push_str(&format!(" \"{}\"", marca.info.texto));
            }
            texto.push_str(&format!("; seletor `{}`; em x={x}, y={y}, {l}x{a} px", marca.info.seletor));
            let estilos: Vec<String> = marca.info.estilos.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k} {v}")).collect();
            if !estilos.is_empty() {
                texto.push_str(&format!("; {}", estilos.join(", ")));
            }
        }
        texto.push('\n');
    }
    texto.push_str(
        "\nSe a página é do projeto desta pasta, ache esses elementos no código (pelo texto e pelo seletor) e faça as mudanças. \
Se é um site de fora, faça no navegador do Vitral.",
    );
    texto
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_imagem_sai_com_as_marcas_numeradas() {
        // Uma página de 200x100 em px de CSS, numa foto do mesmo tamanho, toda branca.
        let foto = Foto { versao: 1, largura: 200, altura: 100, pagina: (200, 100), bgra: Arc::new(vec![255; 200 * 100 * 4]) };
        let png = imagem_marcada(&foto, &[[50., 40., 60., 30.]]).expect("o PNG");
        let imagem = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(imagem.dimensions(), (200, 100));
        // O contorno fica por fora da caixa, e o meio dela não muda.
        assert_eq!(imagem.get_pixel(48, 55).0, COR);
        assert_eq!(imagem.get_pixel(80, 55).0, [255, 255, 255, 255]);
        // O número 1 fica num quadrado azul em cima da caixa, com o algarismo em branco.
        let quadrado: Vec<_> = (0..40).flat_map(|y| (40..80).map(move |x| (x, y))).map(|(x, y)| imagem.get_pixel(x, y).0).collect();
        assert!(quadrado.contains(&COR) && quadrado.contains(&[255, 255, 255, 255]));
    }

    #[test]
    fn a_mensagem_diz_o_que_achar_de_cada_marca() {
        let botao = Inspecao {
            tag: "button".into(),
            seletor: "main > button.comprar".into(),
            texto: "Comprar".into(),
            caixa: [100.4, 50., 80., 30.],
            estilos: vec![("font-size".into(), "14px".into()), ("color".into(), "".into())],
            dentro: vec![],
        };
        let area = Inspecao { caixa: [0., 0., 300., 120.], dentro: vec!["h2 \"Ofertas\"".into(), "img".into()], ..Default::default() };
        let texto = mensagem("Loja", "https://loja.exemplo/", &[Marca { info: &botao, area: false, comentario: "maior e verde" }, Marca { info: &area, area: true, comentario: " " }]);
        assert!(texto.starts_with("[Marcas na página] Loja (https://loja.exemplo/)\nMarquei 2 coisas"));
        assert!(texto.contains("1. \"maior e verde\"\n   Elemento <button> \"Comprar\"; seletor `main > button.comprar`; em x=100, y=50, 80x30 px; font-size 14px\n"), "{texto}");
        assert!(texto.contains("2. (sem comentário: veja a marca na imagem)\n   Área em x=0, y=0, 300x120 px; dentro: h2 \"Ofertas\", img\n"), "{texto}");
        assert!(!texto.contains('—'));
    }
}
