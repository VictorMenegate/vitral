//! O círculo da voz: o que aparece no meio da conversa enquanto o microfone ouve (dono,
//! 27/11/2026: "um círculo com barras e o shader"). No miolo, uma esfera ("deixa maior e faz tipo
//! uma esfera"): a malha do botão do menu (a receita do Shader Builder, `malha.rs`) enrolada numa
//! bola, com a luz vindo do alto à esquerda, o brilho dela, a sombra do lado oposto e a beirada
//! acesa; cresce e clareia com o volume. Em volta, as barras do espectro, espelhadas dos dois
//! lados, com os graves no alto.
//!
//! Como o resto que anima aqui (`malha.rs`, os anéis), o desenho é UMA imagem feita na CPU por
//! quadro, e quem a pede é uma vista própria, por cima da conversa: a batida avisa só ela.

use std::f32::consts::TAU;
use std::sync::Arc;

use gpui_kit::*;

use super::malha::{CORES, Quadro, cor_do_campo, tingir, tom_do_destaque};
use crate::voz::{BANDAS, Som};

/// Quantas barras em volta do miolo.
pub const BARRAS: usize = 56;
/// O teto do lado da imagem, em pontos do aparelho: acima disso ela é esticada.
const LADO_MAXIMO: u32 = 440;
/// Quantas imagens por segundo: a esfera é refeita na CPU, e a 30 ela já lê como contínua.
const QUADROS_POR_SEGUNDO: f64 = 30.;

/// O que muda de um quadro para o outro.
#[derive(Clone, Copy)]
pub struct QuadroDoOrbe {
    /// O relógio da malha, em segundos.
    pub fase: f64,
    /// O volume, de 0 a 1.
    pub volume: f32,
    /// O nível de cada faixa do espectro, de 0 a 1.
    pub bandas: [f32; BANDAS],
}

/// As cores: as cinco da malha, a das barras e a da chapa que escurece a conversa atrás.
#[derive(Clone, Copy)]
pub struct CoresDoOrbe {
    pub malha: [[f32; 3]; 5],
    pub barras: [f32; 3],
    pub chapa: [f32; 3],
}

/// A faixa do espectro que a barra `k` mostra: os graves no alto, os agudos embaixo, e o lado
/// esquerdo espelhado no direito.
pub fn banda_da_barra(k: usize) -> usize {
    let do_alto = k.min(BARRAS - k);
    do_alto * (BANDAS - 1) / (BARRAS / 2)
}

/// A imagem do círculo em BGRA, `lado` por `lado`, com o alfa reto (a cor não vem multiplicada).
pub fn pintar_orbe(lado: usize, quadro: &QuadroDoOrbe, cores: &CoresDoOrbe) -> Vec<u8> {
    let raio = lado as f32 / 2.;
    let volume = quadro.volume.clamp(0., 1.);
    // As medidas, em frações do raio da imagem.
    let miolo = raio * 0.40 * (1. + 0.07 * volume);
    let brilho = raio * 0.14;
    let (barra_de, barra_curta, barra_longa) = (raio * 0.54, raio * 0.035, raio * 0.36);
    let espessura = (raio * 0.034).max(2.);
    let passo = TAU / BARRAS as f32;
    let comprimentos: [f32; BARRAS] = std::array::from_fn(|k| barra_curta + quadro.bandas[banda_da_barra(k)].clamp(0., 1.) * barra_longa);
    let campo = Quadro::em(quadro.fase);
    let lado_do_miolo = (miolo * 2.).max(1.);
    let mut bgra = Vec::with_capacity(lado * lado * 4);
    for linha in 0..lado {
        let dy = linha as f32 + 0.5 - raio;
        for coluna in 0..lado {
            let dx = coluna as f32 + 0.5 - raio;
            let r = (dx * dx + dy * dy).sqrt();
            // A chapa: escurece a conversa atrás do círculo e some na beirada.
            let mut cor = cores.chapa;
            let mut alfa = 0.78 * suave(1. - (r - raio * 0.78) / (raio * 0.22));
            if r <= raio {
                // O brilho em volta do miolo, que sobe com o volume.
                let halo = (0.10 + 0.40 * volume) * suave(1. - (r - miolo) / brilho);
                sobre(&mut cor, &mut alfa, cores.barras, if r > miolo { halo } else { 0. });
                // O miolo: a esfera, mais clara com o volume.
                let cobertura = (miolo - r + 0.5).clamp(0., 1.);
                if cobertura > 0. {
                    sobre(&mut cor, &mut alfa, cor_da_esfera(dx / miolo, dy / miolo, &campo, cores, lado_do_miolo, volume), cobertura);
                }
                // As barras: cápsulas ao longo do raio.
                if r >= barra_de - espessura && r <= barra_de + barra_curta + barra_longa + espessura {
                    // O ângulo a partir do alto, no sentido do relógio.
                    let angulo = dx.atan2(-dy).rem_euclid(TAU);
                    let k = (angulo / passo).round() as usize % BARRAS;
                    let desvio = angulo - k as f32 * passo;
                    let desvio = if desvio > TAU / 2. { desvio - TAU } else { desvio };
                    let (ao_longo, de_lado) = (r * desvio.cos(), r * desvio.sin());
                    let no_eixo = ao_longo.clamp(barra_de, barra_de + comprimentos[k]);
                    let distancia = ((ao_longo - no_eixo).powi(2) + de_lado * de_lado).sqrt();
                    let cobertura = (espessura / 2. - distancia + 0.5).clamp(0., 1.);
                    if cobertura > 0. {
                        let nivel = quadro.bandas[banda_da_barra(k)].clamp(0., 1.);
                        let clara = cores.barras.map(|c| c + (1. - c) * 0.30 * nivel);
                        sobre(&mut cor, &mut alfa, clara, cobertura * (0.45 + 0.55 * nivel));
                    }
                }
            }
            let canal = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
            bgra.extend_from_slice(&[canal(cor[2]), canal(cor[1]), canal(cor[0]), canal(alfa)]);
        }
    }
    bgra
}

/// A cor de um ponto da esfera: (`x`, `y`) é o ponto no disco, de -1 a 1, com o y para baixo.
fn cor_da_esfera(x: f32, y: f32, campo: &Quadro, cores: &CoresDoOrbe, lado: f32, volume: f32) -> [f32; 3] {
    let r = (x * x + y * y).sqrt().min(1.);
    // A normal da bola naquele ponto (z vem para quem olha).
    let z = (1. - r * r).sqrt();
    // A malha enrolada na bola: o ângulo no lugar da distância, o que aperta o desenho perto
    // da beirada, como numa bola de verdade.
    let enrolar = if r > 1e-4 { r.asin() / (std::f32::consts::FRAC_PI_2 * r) } else { 2. / std::f32::consts::PI };
    let (u, v) = (x * enrolar, y * enrolar);
    // Um pouco além do quadro da malha, para caberem mais bolhas na bola.
    let (fx, fy) = ((u * 0.85 + 0.5) * lado, (0.5 - v * 0.85) * lado);
    let da_malha = cor_do_campo(&cores.malha, campo, fx, fy, lado);
    // A luz do alto, à esquerda e da frente: difusa, mais um piso para a sombra não fechar.
    const LUZ: [f32; 3] = [-0.42, -0.55, 0.72];
    let difusa = (x * LUZ[0] + y * LUZ[1] + z * LUZ[2]).max(0.);
    let sombra = 0.34 + 0.86 * difusa;
    // O brilho: o reflexo da luz em quem olha de frente.
    let meio = { let (hx, hy, hz) = (LUZ[0], LUZ[1], LUZ[2] + 1.); let n = (hx * hx + hy * hy + hz * hz).sqrt(); [hx / n, hy / n, hz / n] };
    let brilho = (x * meio[0] + y * meio[1] + z * meio[2]).max(0.).powi(48) * 0.55;
    // A beirada acesa na cor das barras (quanto mais de lado se vê a bola, mais ela reflete).
    let beirada = (1. - z).powi(3) * (0.30 + 0.35 * volume);
    let com_volume = 0.86 + 0.34 * volume;
    std::array::from_fn(|i| (da_malha[i] * sombra * com_volume + brilho + cores.barras[i] * beirada).clamp(0., 1.))
}

/// A curva suave de 0 a 1 (3t² − 2t³), com `t` preso a esse trecho.
fn suave(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Põe `de_cima` (com a cobertura `a`) por cima de `cor`/`alfa`, em alfa reto.
fn sobre(cor: &mut [f32; 3], alfa: &mut f32, de_cima: [f32; 3], a: f32) {
    if a <= 0. {
        return;
    }
    let total = a + *alfa * (1. - a);
    for (c, nova) in cor.iter_mut().zip(de_cima) {
        *c = (nova * a + *c * *alfa * (1. - a)) / total.max(1e-6);
    }
    *alfa = total;
}

/// O círculo enchendo a caixa onde está (quadrada), lendo o microfone a cada desenho. `fase` é o
/// relógio da malha. Não pega clique.
pub fn orbe_da_voz(som: Arc<Som>, fase: f64) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |limites, _, window, cx| {
            let lado = limites.size.width.min(limites.size.height).as_f32();
            if lado < 8. {
                return;
            }
            let pontos = ((lado * window.scale_factor().max(0.5)).round() as u32).clamp(8, LADO_MAXIMO);
            // A fase em degraus de um trigésimo de segundo: entre um e outro, a imagem guardada.
            let fase = (fase * QUADROS_POR_SEGUNDO).floor() / QUADROS_POR_SEGUNDO;
            let quadro = QuadroDoOrbe { fase, volume: som.volume(), bandas: som.bandas() };
            let tom = tom_do_destaque();
            let de = |cor: Hsla| {
                let c = Rgba::from(cor);
                [c.r, c.g, c.b]
            };
            let cores = CoresDoOrbe { malha: CORES.map(|c| tingir(c, tom)), barras: de(crate::tema::Cores::destaque()), chapa: de(crate::tema::Cores::preto()) };
            // Uma imagem por quadro: a fase entra no estado, e a de antes sai do atlas.
            super::metal::pintar_imagem_guardada(limites, (pontos, pontos, 0x0b0e), (fase.to_bits(), None, tom.chave()), window, cx, || {
                pintar_orbe(pontos as usize, &quadro, &cores)
            });
        },
    )
    .size_full()
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: o `gpui_kit::*` de lá traz um `test` que toma o lugar do `#[test]`.
    use super::{BANDAS, BARRAS, CORES, CoresDoOrbe, QuadroDoOrbe, TAU, banda_da_barra, pintar_orbe};

    fn cores() -> CoresDoOrbe {
        CoresDoOrbe { malha: CORES, barras: [0.2, 0.5, 1.0], chapa: [0.02, 0.02, 0.03] }
    }

    fn ponto(bgra: &[u8], lado: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * lado + x) * 4;
        [bgra[i], bgra[i + 1], bgra[i + 2], bgra[i + 3]]
    }

    #[test]
    fn as_barras_crescem_com_a_faixa_delas_e_o_canto_fica_vazio() {
        let lado = 200;
        let mudo = QuadroDoOrbe { fase: 0., volume: 0., bandas: [0.; BANDAS] };
        let mut cheio = mudo;
        cheio.bandas = [1.; BANDAS];
        let (a, b) = (pintar_orbe(lado, &mudo, &cores()), pintar_orbe(lado, &cheio, &cores()));
        assert_eq!(a.len(), lado * lado * 4);
        // O canto da imagem fica fora do círculo: transparente.
        assert_eq!(ponto(&a, lado, 0, 0)[3], 0);
        // A barra do alto (a 0) vai do raio 54 ao 57,5 calada e até o 93,5 com a faixa cheia: no
        // raio 80, só a cheia pinta o azul das barras.
        let (calada, falando) = (ponto(&a, lado, 100, 20), ponto(&b, lado, 100, 20));
        assert!(falando[0] > 200, "a barra cheia chega ao raio 80: {falando:?}");
        assert!(calada[0] < 40, "a calada não chega: {calada:?}");
        // Entre duas barras, no mesmo raio, não há barra nem com a faixa cheia.
        let angulo = TAU / BARRAS as f32 / 2.;
        let (x, y) = ((100. + 80. * angulo.sin()) as usize, (100. - 80. * angulo.cos()) as usize);
        assert!(ponto(&b, lado, x, y)[0] < 40);
    }

    #[test]
    fn o_miolo_e_a_malha_e_cresce_com_o_volume() {
        let lado = 200;
        let mut q = QuadroDoOrbe { fase: 1.5, volume: 0., bandas: [0.; BANDAS] };
        let baixo = pintar_orbe(lado, &q, &cores());
        q.volume = 1.;
        let alto = pintar_orbe(lado, &q, &cores());
        // O centro é opaco nos dois.
        assert_eq!(ponto(&baixo, lado, 100, 100)[3], 255);
        // No raio 41,5 (logo fora do miolo calado, de raio 40, e dentro do falando, de 42,8) só
        // o de volume alto tem a malha cheia.
        let fora = ponto(&baixo, lado, 141, 100);
        let dentro = ponto(&alto, lado, 141, 100);
        assert!(dentro[3] == 255 && fora[3] < 255, "{fora:?} {dentro:?}");
    }

    /// Grava o círculo num PNG para olhar (não confere nada): `VITRAL_ORBE=/tmp/orbe.png cargo test
    /// orbe_em_png -- --ignored`.
    #[test]
    #[ignore]
    fn orbe_em_png() {
        let Ok(destino) = std::env::var("VITRAL_ORBE") else { return };
        let lado = 300usize;
        let bandas: [f32; BANDAS] = std::array::from_fn(|i| (0.55 + 0.45 * ((i as f32) * 0.55).sin()) * (1. - i as f32 / BANDAS as f32 * 0.6));
        let cores = CoresDoOrbe { malha: CORES, barras: [0.192, 0.439, 1.0], chapa: [0.031, 0.035, 0.047] };
        let bgra = pintar_orbe(lado, &QuadroDoOrbe { fase: 3.2, volume: 0.7, bandas }, &cores);
        // Por cima de um cartão escuro com faixas claras, como texto atrás.
        let mut rgba = Vec::with_capacity(bgra.len());
        for (i, p) in bgra.chunks(4).enumerate() {
            let y = i / lado;
            let fundo = if y % 22 < 9 { [0.75, 0.76, 0.78] } else { [0.078, 0.086, 0.114] };
            let a = f32::from(p[3]) / 255.;
            for c in 0..3 {
                rgba.push(((f32::from(p[2 - c]) / 255. * a + fundo[c] * (1. - a)) * 255.) as u8);
            }
            rgba.push(255);
        }
        image::save_buffer(destino, &rgba, lado as u32, lado as u32, image::ColorType::Rgba8).unwrap();
    }

    #[test]
    fn a_esfera_tem_luz_no_alto_a_esquerda_e_sombra_do_outro_lado() {
        let campo = super::Quadro::em(2.);
        let luz = |x: f32, y: f32| super::cor_da_esfera(x, y, &campo, &cores(), 200., 0.).iter().sum::<f32>();
        // O mesmo raio, dos dois lados da luz: o de cima à esquerda é bem mais claro.
        assert!(luz(-0.45, -0.45) > luz(0.45, 0.45) * 1.6, "{} {}", luz(-0.45, -0.45), luz(0.45, 0.45));
        // O ponto do brilho é quase branco.
        assert!(super::cor_da_esfera(-0.25, -0.32, &campo, &cores(), 200., 0.).iter().all(|c| *c > 0.55));
    }

    #[test]
    fn os_graves_ficam_no_alto_e_os_lados_se_espelham() {
        assert_eq!(banda_da_barra(0), 0);
        assert_eq!(banda_da_barra(BARRAS / 2), BANDAS - 1);
        for k in 1..BARRAS / 2 {
            assert_eq!(banda_da_barra(k), banda_da_barra(BARRAS - k));
            assert!(banda_da_barra(k) >= banda_da_barra(k - 1));
        }
    }
}
