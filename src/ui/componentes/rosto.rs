//! O rosto de um bot (dono, 30/11/2026: "os bots têm que ter um rostinho, tipo algo bem simples
//! como uns olhos e shaders diferentes e o formato do logo"): o mesmo quadrado de cantos redondos
//! do botão do logo, com a mesma malha que deriva (`malha.rs`), só que cada bot tem a cor dele (o
//! matiz da receita girado) e o desenho dele (outro instante da malha), e no lugar da marca, dois
//! olhos. Tudo sai do id do bot: o mesmo bot tem sempre o mesmo rosto.
//!
//! Os olhos dizem como ele está: parados, olhando para baixo e apertados quando trabalha,
//! redondos e para cima quando espera você, e fechados num traço quando o turno dele deu erro. O rosto é uma imagem feita uma vez por bot, tamanho e
//! olhar (`metal::pintar_imagem_guardada`): não anima.

use gpui_kit::*;

use super::malha::{TomDoDestaque, cobertura_do_canto, pintar_malha};
use crate::tema::r;

/// Para onde o bot olha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Olhar {
    Parado,
    Trabalhando,
    EsperandoVoce,
    /// O último turno dele acabou em erro: os olhos fechados, num traço.
    ComErro,
}

/// O que o id do bot decide do rosto dele.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feicao {
    /// Quanto o matiz da receita gira (de 0 a 1): a cor do bot.
    pub giro: f32,
    /// O instante da malha: o desenho das manchas.
    pub fase: f64,
    /// Meio caminho entre os olhos, a largura e a altura de cada um, em fração do lado.
    afastamento: f32,
    largura: f32,
    altura: f32,
    /// O número do rosto, para a chave da imagem guardada.
    pub chave: u32,
}

/// O rosto que sai de uma semente (o id do bot).
pub fn feicao(semente: &str) -> Feicao {
    // FNV-1a: o mesmo texto dá sempre o mesmo número, em qualquer máquina.
    let numero = semente.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let parte = |deslocamento: u32| ((numero.rotate_left(deslocamento) & 0xff) as f32) / 255.;
    // O matiz espalhado pela roda inteira (a razão áurea): ids parecidos não dão cores vizinhas.
    let giro = (numero.wrapping_mul(0x9E37_79B1) >> 8) as f32 / (1u32 << 24) as f32;
    Feicao { giro, fase: 4. + f64::from(parte(8)) * 60., afastamento: 0.15 + 0.05 * parte(16), largura: 0.11 + 0.04 * parte(24), altura: 0.21 + 0.09 * parte(4), chave: numero | 1 }
}

/// O rosto em BGRA, `lado` por `lado`, com o canto arredondado no alfa.
pub fn pintar_rosto(lado: usize, feicao: &Feicao, olhar: Olhar) -> Vec<u8> {
    let l = lado as f32;
    let mut bgra = pintar_malha(feicao.fase, l, l, l, l, l * 0.30, None, TomDoDestaque { giro: feicao.giro, saturacao: 1., luz: 1. });
    // Os olhos: duas cápsulas claras. Trabalhando, mais baixas, apertadas e um pouco para o lado;
    // esperando você, redondas e para cima.
    let (meia_largura, meia_altura, centro_y, de_lado) = match olhar {
        Olhar::Parado => (feicao.largura / 2., feicao.altura / 2., 0.48, 0.),
        Olhar::Trabalhando => (feicao.largura / 2., feicao.altura * 0.31, 0.56, 0.03),
        Olhar::EsperandoVoce => (feicao.largura * 0.62, feicao.largura * 0.74, 0.44, 0.),
        Olhar::ComErro => (feicao.largura * 0.66, feicao.largura * 0.17, 0.52, 0.),
    };
    let (meia_largura, meia_altura) = (meia_largura * l, meia_altura * l);
    for centro_x in [0.5 - feicao.afastamento + de_lado, 0.5 + feicao.afastamento + de_lado] {
        let (esquerda, topo) = (centro_x * l - meia_largura, centro_y * l - meia_altura);
        let (de_x, ate_x) = (esquerda.floor().max(0.) as usize, ((esquerda + meia_largura * 2.).ceil() as usize).min(lado));
        let (de_y, ate_y) = (topo.floor().max(0.) as usize, ((topo + meia_altura * 2.).ceil() as usize).min(lado));
        for linha in de_y..ate_y {
            for coluna in de_x..ate_x {
                let cobertura = cobertura_do_canto(coluna as f32 + 0.5 - esquerda, linha as f32 + 0.5 - topo, meia_largura * 2., meia_altura * 2., meia_largura.min(meia_altura), 1.);
                if cobertura > 0. {
                    let ponto = &mut bgra[(linha * lado + coluna) * 4..(linha * lado + coluna) * 4 + 3];
                    // Branco quase cheio por cima da malha.
                    ponto.iter_mut().for_each(|canal| *canal = (f32::from(*canal) + (247. - f32::from(*canal)) * cobertura) as u8);
                }
            }
        }
    }
    bgra
}

/// A feição com a cor escolhida no lugar da que sai do id (a chave da imagem muda junto).
pub fn com_cor(mut feicao: Feicao, cor: Option<f32>) -> Feicao {
    if let Some(giro) = cor {
        feicao.giro = giro.rem_euclid(1.);
        feicao.chave ^= ((giro.rem_euclid(1.) * 4096.) as u32).wrapping_mul(0x9E37_79B1) | 1;
    }
    feicao
}

/// A cor da lista mais perto do giro `vale`, dando a volta na roda (0,99 é vizinho do 0).
pub fn cor_mais_perto(vale: f32) -> usize {
    let distancia = |giro: f32| {
        let d = (giro - vale).rem_euclid(1.);
        d.min(1. - d)
    };
    (0..CORES_DO_ROSTO.len()).min_by(|a, b| distancia(CORES_DO_ROSTO[*a]).total_cmp(&distancia(CORES_DO_ROSTO[*b]))).unwrap_or(0)
}

/// As cores que a tela oferece para o rosto: o giro do matiz, a roda inteira em passos iguais.
pub const CORES_DO_ROSTO: [f32; 12] = [0., 0.083, 0.166, 0.25, 0.333, 0.416, 0.5, 0.583, 0.666, 0.75, 0.833, 0.916];

/// O rosto de um bot, com a cor dele.
pub fn rosto(bot: &crate::bots::Bot, lado: f32, olhar: Olhar) -> impl IntoElement {
    rosto_com(&bot.id, bot.cor, lado, olhar)
}

/// O rosto da semente, com a cor escolhida (ou a do id).
pub fn rosto_com(semente: &str, cor: Option<f32>, lado: f32, olhar: Olhar) -> impl IntoElement {
    rosto_de(com_cor(feicao(semente), cor), lado, olhar)
}

fn rosto_de(feicao: Feicao, lado: f32, olhar: Olhar) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |limites, _, window, cx| {
            let pontos = ((limites.size.width.as_f32() * window.scale_factor().max(0.5)).round() as u32).clamp(8, 192);
            // Uma imagem por bot e tamanho; o olhar entra no estado (trocar de olhar a refaz).
            super::metal::pintar_imagem_guardada(limites, (pontos, pontos, feicao.chave), (olhar as u64, None, 0), window, cx, || pintar_rosto(pontos as usize, &feicao, olhar));
        },
    )
    .flex_none()
    .size(r(lado))
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: o `gpui_kit::*` de lá traz um `test` que toma o lugar do `#[test]`.
    use super::{CORES_DO_ROSTO, Olhar, cor_mais_perto, feicao, pintar_rosto};

    /// A luz (0 a 255) do ponto (fração do lado) e o alfa dele.
    fn ponto(bgra: &[u8], lado: usize, fx: f32, fy: f32) -> (u32, u8) {
        let i = (((fy * lado as f32) as usize).min(lado - 1) * lado + ((fx * lado as f32) as usize).min(lado - 1)) * 4;
        ((u32::from(bgra[i]) + u32::from(bgra[i + 1]) + u32::from(bgra[i + 2])) / 3, bgra[i + 3])
    }

    #[test]
    fn a_cor_em_vigor_marca_a_ficha_mais_perto_dando_a_volta_na_roda() {
        for (i, giro) in CORES_DO_ROSTO.iter().enumerate() {
            assert_eq!(cor_mais_perto(*giro), i);
        }
        assert_eq!(cor_mais_perto(0.26), 3);
        // Do fim da roda, a mais perto é a primeira.
        assert_eq!(cor_mais_perto(0.98), 0);
    }

    #[test]
    fn cada_bot_tem_o_rosto_dele_e_sempre_o_mesmo() {
        let (a, b) = (feicao("botlev0001"), feicao("botred0002"));
        assert_eq!(a, feicao("botlev0001"));
        assert!(a != b && a.chave != b.chave);
        let lado = 64;
        let (rosto_a, rosto_b) = (pintar_rosto(lado, &a, Olhar::Parado), pintar_rosto(lado, &b, Olhar::Parado));
        assert_eq!(rosto_a.len(), lado * lado * 4);
        assert_eq!(rosto_a, pintar_rosto(lado, &a, Olhar::Parado));
        assert!(rosto_a != rosto_b);
        // O formato do logo: o canto de fora é transparente e o meio é cheio.
        assert_eq!(ponto(&rosto_a, lado, 0.01, 0.01).1, 0);
        assert_eq!(ponto(&rosto_a, lado, 0.5, 0.9).1, 255);
        // Os dois olhos, claros, um de cada lado do meio; entre eles, a malha.
        let (esquerdo, direito, meio) = (ponto(&rosto_a, lado, 0.5 - a.afastamento, 0.48).0, ponto(&rosto_a, lado, 0.5 + a.afastamento, 0.48).0, ponto(&rosto_a, lado, 0.5, 0.48).0);
        assert!(esquerdo > 235 && direito > 235 && meio < 215, "{esquerdo} {direito} {meio}");
        // Trabalhando, os olhos descem: onde havia olho, a malha; e os três olhares diferem.
        let trabalhando = pintar_rosto(lado, &a, Olhar::Trabalhando);
        assert!(ponto(&trabalhando, lado, 0.5 - a.afastamento, 0.48 - a.altura * 0.4).0 < 215);
        assert!(trabalhando != rosto_a && pintar_rosto(lado, &a, Olhar::EsperandoVoce) != rosto_a);
        // Com erro, os olhos fecham num traço: claro no meio do olho, a malha logo acima e abaixo.
        let fechado = pintar_rosto(lado, &a, Olhar::ComErro);
        assert!(ponto(&fechado, lado, 0.5 - a.afastamento, 0.52).0 > 235);
        assert!(ponto(&fechado, lado, 0.5 - a.afastamento, 0.52 - a.altura * 0.45).0 < 215 && ponto(&fechado, lado, 0.5 - a.afastamento, 0.52 + a.altura * 0.45).0 < 215);
    }

    /// Grava uma folha de rostos num PNG para olhar: `VITRAL_ROSTOS=/tmp/rostos.png cargo test
    /// rostos_em_png -- --ignored`. Seis bots, os quatro olhares de cada um.
    #[test]
    #[ignore]
    fn rostos_em_png() {
        let Ok(destino) = std::env::var("VITRAL_ROSTOS") else { return };
        let (lado, vao) = (96usize, 16usize);
        let sementes = ["botlev0001", "botred0002", "a1b2c3d4e5", "revisor", "0f9e8d7c6b", "testador-de-tela"];
        let (largura, altura) = (sementes.len() * (lado + vao) + vao, 4 * (lado + vao) + vao);
        let mut rgba = vec![20u8; largura * altura * 4];
        rgba.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[13, 14, 20, 255]));
        for (coluna, semente) in sementes.iter().enumerate() {
            for (linha, olhar) in [Olhar::Parado, Olhar::Trabalhando, Olhar::EsperandoVoce, Olhar::ComErro].into_iter().enumerate() {
                let rosto = pintar_rosto(lado, &feicao(semente), olhar);
                for (i, p) in rosto.chunks_exact(4).enumerate() {
                    let (x, y) = (vao + coluna * (lado + vao) + i % lado, vao + linha * (lado + vao) + i / lado);
                    let (j, a) = ((y * largura + x) * 4, f32::from(p[3]) / 255.);
                    for c in 0..3 {
                        rgba[j + c] = (f32::from(p[2 - c]) * a + f32::from(rgba[j + c]) * (1. - a)) as u8;
                    }
                }
            }
        }
        image::save_buffer(destino, &rgba, largura as u32, altura as u32, image::ColorType::Rgba8).unwrap();
    }
}
