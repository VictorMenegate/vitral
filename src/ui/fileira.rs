//! O que cabe na fileira dos controles da caixa. O modo, o modelo, o esforço e os botões ficam
//! sempre; o nome do modelo, o relógio da resposta, as pílulas e o que o agente faz agora entram
//! nesta ordem, conforme a largura medida da fileira. Antes cada peça decidia a sua parte, por níveis
//! de largura do painel: num painel médio, com a conversa rolada para cima, o texto do que o agente
//! fazia empurrava o parar e o enviar para fora do cartão, e nos estreitos o relógio e a pílula
//! tiravam o modelo e o esforço da fileira durante a resposta (28/12/2026).

use gpui_kit::*;

use crate::tema::{TABULAR, tam};

/// O vão entre as peças (`linear::CONTROLES_VAO`), já contado em cada largura.
pub(super) const VAO: f32 = 1.;

/// Um controle só com o ícone: o modo, a marca do modelo, o esforço, o "…", a voz.
pub(super) const ICONE: f32 = 26. + VAO;

/// O que sobra de propósito: as larguras vêm do texto medido, e o arredondamento de cada peça para
/// o pixel cheio somaria até uns 3.
const FOLGA: f32 = 4.;

/// O texto do que o agente faz: com menos que isto ele não diz nada; mais que isto, ele pesa.
const ATIVIDADE: std::ops::RangeInclusive<f32> = 110.0..=220.0;

/// As larguras do que disputa a fileira, em px a 100% e com o vão de cada uma.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pecas {
    /// O que nunca sai: o modo, a marca do modelo, o esforço e os botões da direita.
    pub fixas: f32,
    /// O nome do modelo, ao lado da marca.
    pub nome: f32,
    /// O relógio da resposta, ou o anel do que roda por baixo.
    pub relogio: Option<f32>,
    pub passos: Option<f32>,
    pub mudancas: Option<f32>,
    /// Quantos arquivos, antes do "+40 −12".
    pub arquivos: Option<f32>,
    /// Há o que escrever ao lado do relógio.
    pub atividade: bool,
}

/// O que entra na fileira.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Cabe {
    pub nome: bool,
    pub relogio: bool,
    pub passos: bool,
    pub mudancas: bool,
    pub arquivos: bool,
    /// A largura que o texto do que o agente faz pode ter.
    pub atividade: Option<f32>,
}

impl Pecas {
    /// O que cabe em `largura`, da peça que mais importa para a que menos. O que não cabe sai
    /// inteiro. Sem medida ainda (o primeiro quadro de um painel), só o que nunca sai.
    pub(super) fn na_largura(&self, largura: f32) -> Cabe {
        let mut livre = largura - self.fixas - FOLGA;
        let mut entra = |peca: Option<f32>| match peca {
            Some(quanto) if quanto <= livre => {
                livre -= quanto;
                true
            }
            _ => false,
        };
        let nome = entra(Some(self.nome));
        let relogio = entra(self.relogio);
        let passos = entra(self.passos);
        let mudancas = entra(self.mudancas);
        let arquivos = mudancas && entra(self.arquivos);
        let atividade = (relogio && self.atividade && livre >= *ATIVIDADE.start()).then(|| livre.min(*ATIVIDADE.end()));
        Cabe { nome, relogio, passos, mudancas, arquivos, atividade }
    }
}

/// A largura de um texto da fileira, em px a 100%. `tabular`: com os dígitos de largura igual, como
/// o `metadado` os desenha.
pub(super) fn largura_do_texto(window: &Window, texto: &str, tamanho: f32, peso: FontWeight, tabular: bool) -> f32 {
    let mut fonte = window.text_style().font();
    fonte.weight = peso;
    if tabular {
        fonte.features = TABULAR.clone();
    }
    let corrida = TextRun { len: texto.len(), font: fonte, color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
    let largura = window.text_system().shape_line(SharedString::from(texto.to_string()), tam(window, tamanho), &[corrida], None).width;
    largura / tam(window, 1.)
}

#[cfg(test)]
mod testes {
    use super::{ATIVIDADE, Cabe, ICONE, Pecas};

    /// A fileira de uma resposta rodando com tudo: os passos, o que mudou e a conversa rolada para
    /// cima (as larguras medidas na bancada, a 100%).
    fn tudo() -> Pecas {
        Pecas {
            fixas: 26. + 2. * ICONE + 2. * ICONE + 27.7 + ICONE,
            nome: 39.,
            relogio: Some(42.),
            passos: Some(53.),
            mudancas: Some(100.),
            arquivos: Some(62.),
            atividade: true,
        }
    }

    /// Quanto a fileira ocupa com o que entrou.
    fn ocupa(p: &Pecas, c: Cabe) -> f32 {
        let peca = |entra: bool, quanto: Option<f32>| if entra { quanto.unwrap_or_default() } else { 0. };
        p.fixas
            + peca(c.nome, Some(p.nome))
            + peca(c.relogio, p.relogio)
            + peca(c.passos, p.passos)
            + peca(c.mudancas, p.mudancas)
            + peca(c.arquivos, p.arquivos)
            + c.atividade.unwrap_or_default()
    }

    /// O parar e o enviar moram no fim da fileira: nada do que entra pode empurrá-los para fora.
    #[test]
    fn nada_empurra_os_botoes_para_fora_em_largura_nenhuma() {
        let p = tudo();
        for largura in 200..1000 {
            let largura = largura as f32;
            let c = p.na_largura(largura);
            assert!(ocupa(&p, c) <= largura.max(p.fixas), "{largura}: {c:?}");
        }
    }

    #[test]
    fn entra_primeiro_o_que_mais_importa() {
        let p = tudo();
        // Sem medida ainda, só o que nunca sai.
        assert_eq!(p.na_largura(0.), Cabe::default());
        // O painel estreito (343 de cartão, 309 de fileira): o nome do modelo e o relógio ficam, e as
        // pílulas esperam a resposta acabar.
        let estreito = p.na_largura(309.);
        assert!(estreito.nome && estreito.relogio && !estreito.passos && !estreito.mudancas, "{estreito:?}");
        // Num painel médio, os passos também; no largo, tudo.
        let medio = p.na_largura(404.);
        assert!(medio.passos && !medio.mudancas && medio.atividade.is_none(), "{medio:?}");
        let largo = p.na_largura(524.);
        assert!(largo.passos && largo.mudancas && largo.arquivos && largo.atividade.is_none(), "{largo:?}");
        // O que o agente faz, só com sobra de verdade, e sem passar do teto.
        assert!(p.na_largura(640.).atividade.is_some_and(|a| ATIVIDADE.contains(&a)));
        assert_eq!(p.na_largura(1200.).atividade, Some(*ATIVIDADE.end()));
        // Com a conversa no fim (ou sem relógio), não há texto nenhum.
        assert_eq!(Pecas { atividade: false, ..p.clone() }.na_largura(1200.).atividade, None);
        assert_eq!(Pecas { relogio: None, ..p }.na_largura(1200.).atividade, None);
    }
}
