//! O diff de uma edição aberto na trilha da conversa: só o que mudou, com 3 linhas de contexto, o
//! fundo tingido na linha que saiu e na que entrou, a palavra trocada mais forte, e o código com as
//! cores da linguagem, as mesmas do arquivo aberto ao lado. Antes a linha inteira era vermelha ou
//! verde, e o código não se lia (dono, 17/12/2026: "foca na parte de como aparece as coisas no
//! chat"); no cartão de permissão o texto já era neutro.

use std::{ops::Range, path::Path, sync::Arc};

use gpui_kit::component::{ActiveTheme as _, highlighter::highlight_code, scroll::ScrollableElement as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    super::{
        componentes::BotaoCopiar,
        edicao::{self, LinhaDoDiff},
        movimento,
        painel_arquivo::{cores_por_linha, linguagem},
    },
    contagem, fundo_do_trecho, fundo_entra, fundo_sai,
};
use crate::tema::{Cores, Tipo as _, esp, r, raio};

/// Quantas linhas do pedido de uma chamada aparecem; o resto vira "… mais N linhas".
const LINHAS_DO_PEDIDO: usize = 600;

type Faixas = Vec<(Range<usize>, HighlightStyle)>;

/// O código de um diff para colorir: o lado que saiu e o que ficou, cada um com as linhas de
/// contexto (misturados, um texto aberto num lado pintaria o outro).
#[derive(Clone, PartialEq, Eq, Hash)]
struct Codigo {
    linguagem: String,
    antes: Vec<SharedString>,
    depois: Vec<SharedString>,
}

impl Codigo {
    fn do_diff(diff: &[LinhaDoDiff], linguagem: String) -> Self {
        let (mut antes, mut depois) = (Vec::new(), Vec::new());
        for linha in diff.iter().take(LINHAS_DO_PEDIDO) {
            match linha {
                LinhaDoDiff::Igual(texto) => {
                    antes.push(texto.clone().into());
                    depois.push(texto.clone().into());
                }
                LinhaDoDiff::Sai(texto, _) => antes.push(texto.clone().into()),
                LinhaDoDiff::Entra(texto, _) => depois.push(texto.clone().into()),
                LinhaDoDiff::Pulo(_) | LinhaDoDiff::Nota(_) => {}
            }
        }
        Codigo { linguagem, antes, depois }
    }
}

/// As cores de cada linha dos dois lados, calculadas fora da thread da interface e guardadas.
enum CoresDoDiff {}

impl Asset for CoresDoDiff {
    type Source = Codigo;
    type Output = Arc<(Vec<Faixas>, Vec<Faixas>)>;

    fn load(codigo: Codigo, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let tema = cx.theme().highlight_theme.clone();
        async move {
            let colorir = |linhas: &[SharedString]| {
                let texto = linhas.iter().map(|l| l.as_ref()).collect::<Vec<&str>>().join("\n");
                cores_por_linha(linhas, highlight_code(&codigo.linguagem, &texto, tema.as_ref()))
            };
            Arc::new((colorir(&codigo.antes), colorir(&codigo.depois)))
        }
    }
}

/// O cartão do diff: o poço preto das caixas de código, com o Copiar no canto só com o ponteiro em
/// cima. Sem cabeçalho: ele repetia o nome do arquivo, que já está na linha logo acima, e deixava o
/// Copiar sempre à vista (nas outras caixas ele só aparece no hover).
pub(super) fn cartao_de_edicao(chave: &str, pedido: &str, arquivo: Option<&str>) -> Div {
    let grupo = SharedString::from(format!("diff-{chave}"));
    // Só o que mudou, com contexto e a palavra trocada marcada; o Copiar leva o que a tela mostra.
    let diff = edicao::diff_da_trilha(pedido);
    let copiar = if diff.is_empty() { pedido.to_string() } else { edicao::texto_do_diff(&diff) };
    let corpo = if diff.is_empty() {
        pedido_como_veio(pedido).into_any_element()
    } else {
        let linguagem = arquivo.map(|a| linguagem(Path::new(a))).unwrap_or_default();
        movimento::com_estado(move |window, cx| {
            let codigo = Codigo::do_diff(&diff, linguagem);
            let cores = window.use_asset::<CoresDoDiff>(&codigo, cx);
            caixa_que_rola(linhas_do_diff(&diff, cores.as_deref()), diff.len()).into_any_element()
        })
        .into_any_element()
    };
    div()
        .relative()
        .group(grupo.clone())
        .w_full()
        .rounded(raio::CARTAO)
        // O traço fica, na cor do fundo: chapado como a caixa de código (27/11/2026).
        .border_1()
        .border_color(Cores::preto())
        .bg(Cores::preto())
        .overflow_hidden()
        .child(corpo)
        .child(
            // Opaco: fica por cima do começo da primeira linha longa.
            div()
                .absolute()
                .top(esp::E4)
                .right(esp::E4)
                .rounded(raio::CONTROLE)
                .bg(Cores::preto())
                .invisible()
                .group_hover(grupo, |s| s.visible())
                .child(BotaoCopiar::new(SharedString::from(format!("copiar-diff-{chave}")), copiar).dica(crate::tr!("Copiar o diff"))),
        )
}

/// As linhas do diff: o sinal numa coluna, na cor dele, e o código ao lado. A palavra trocada
/// ganha o fundo mais forte por cima das cores da linguagem.
fn linhas_do_diff(diff: &[LinhaDoDiff], cores: Option<&(Vec<Faixas>, Vec<Faixas>)>) -> Vec<Div> {
    let (mut antes, mut depois) = (0, 0);
    let do_lado = |lado: Option<&Vec<Faixas>>, i: usize| lado.and_then(|l| l.get(i)).cloned().unwrap_or_default();
    let mudou = |sinal: &'static str, cor: Hsla, fundo: Hsla, texto: &str, cores: Faixas, trechos: &[Range<usize>], entra: bool| {
        let marcas = trechos.iter().map(|t| (t.clone(), fundo_do_trecho(entra))).collect::<Faixas>();
        let estilos = if marcas.is_empty() { cores } else { combine_highlights(cores, marcas).collect() };
        linha(sinal, cor, Some(fundo), texto, Cores::texto(), estilos)
    };
    diff.iter()
        .take(LINHAS_DO_PEDIDO)
        .map(|l| match l {
            LinhaDoDiff::Igual(texto) => {
                (antes, depois) = (antes + 1, depois + 1);
                linha("", Cores::apagado(), None, texto, Cores::tenue(), Vec::new())
            }
            LinhaDoDiff::Sai(texto, trechos) => {
                antes += 1;
                mudou("−", Cores::vermelho(), fundo_sai(), texto, do_lado(cores.map(|c| &c.0), antes - 1), trechos, false)
            }
            LinhaDoDiff::Entra(texto, trechos) => {
                depois += 1;
                mudou("+", Cores::verde(), fundo_entra(), texto, do_lado(cores.map(|c| &c.1), depois - 1), trechos, true)
            }
            LinhaDoDiff::Pulo(0) => linha("", Cores::apagado(), None, "…", Cores::apagado(), Vec::new()),
            LinhaDoDiff::Pulo(n) => {
                let quantas = format!("… {}", contagem(*n, &crate::tr!("linha igual"), &crate::tr!("linhas iguais")));
                linha("", Cores::apagado(), None, &quantas, Cores::apagado(), Vec::new())
            }
            LinhaDoDiff::Nota(texto) => linha("", Cores::apagado(), None, texto, Cores::apagado(), Vec::new()),
        })
        .collect()
}

fn linha(sinal: &'static str, cor_do_sinal: Hsla, fundo: Option<Hsla>, texto: &str, cor: Hsla, estilos: Faixas) -> Div {
    let quebra = crate::escolhas::na_tela().quebrar_codigo;
    div()
        .flex()
        .px(esp::E12)
        .when(!quebra, |s| s.whitespace_nowrap())
        .text_color(cor)
        .when_some(fundo, |s, fundo| s.bg(fundo))
        .child(div().flex_none().w(r(16.)).text_color(cor_do_sinal).child(sinal))
        // A linha vazia mantém a altura.
        .child(div().map(|s| if quebra { s.flex_1().min_w_0() } else { s.flex_none() }).child(StyledText::new(if texto.is_empty() { SharedString::from(" ") } else { SharedString::from(texto.to_string()) }).with_highlights(estilos)))
}

/// O que não é diff (o comando, o que o Write gravou numa conversa antiga) sai linha a linha, como
/// veio, com a cor do sinal que ela tiver.
fn pedido_como_veio(pedido: &str) -> impl IntoElement + use<> {
    let linhas = pedido.lines().take(LINHAS_DO_PEDIDO).map(|texto| {
        let (cor, fundo) = match texto.as_bytes().first() {
            Some(b'+') => (Cores::verde(), Some(fundo_entra())),
            Some(b'-') => (Cores::vermelho(), Some(fundo_sai())),
            Some(b'$') => (Cores::texto(), None),
            _ => (Cores::tenue(), None),
        };
        div()
            .px(esp::E12)
            .when(!crate::escolhas::na_tela().quebrar_codigo, |s| s.whitespace_nowrap())
            .text_color(cor)
            .when_some(fundo, |s, fundo| s.bg(fundo))
            .child(if texto.is_empty() { SharedString::from(" ") } else { SharedString::from(texto.to_string()) })
    });
    caixa_que_rola(linhas.collect(), pedido.lines().count())
}

/// A caixa em mono, que rola para os dois lados.
fn caixa_que_rola(linhas: Vec<Div>, total: usize) -> impl IntoElement + use<> {
    // O miolo tem a largura da linha mais longa (e ao menos a da caixa), e o fundo verde ou
    // vermelho de cada linha vai até o fim dele: antes a linha era cortada na beirada, sem como
    // ver o resto (dono, 17/11/2026: "tá bem zuado essas partes").
    // Com "Quebrar linhas", o miolo é da largura da caixa.
    let quebra = crate::escolhas::na_tela().quebrar_codigo;
    let miolo = div().map(|s| if quebra { s.w_full().min_w_0() } else { s.flex_none().min_w_full() }).flex().flex_col().py(esp::E8).children(linhas).when(total > LINHAS_DO_PEDIDO, |s| {
        s.child(div().px(esp::E12).text_color(Cores::apagado()).child(crate::tr!("… mais {n} linhas", n = total - LINHAS_DO_PEDIDO)))
    });
    // Sem fundo nem raio próprios: quem desenha a caixa é o cartão em volta (era uma caixa cinza
    // dentro da preta).
    div().id("pedido-da-chamada").w_full().max_h(r(300.)).mono_pequeno().flex().child(miolo).overflow_scrollbar()
}

#[cfg(test)]
mod testes {
    use super::{Codigo, LinhaDoDiff, edicao};
    use gpui_kit::SharedString;

    #[test]
    fn cada_lado_do_diff_e_colorido_com_o_contexto_dele() {
        let diff = edicao::diff_da_trilha("- fn a() {\n-     1\n- }\n+ fn a() {\n+     2\n+ }");
        let codigo = Codigo::do_diff(&diff, "rs".into());
        assert_eq!(codigo.antes, ["fn a() {", "    1", "}"].map(SharedString::from));
        assert_eq!(codigo.depois, ["fn a() {", "    2", "}"].map(SharedString::from));
        // As linhas de "…" e as notas não são código.
        let notas = [LinhaDoDiff::Pulo(3), LinhaDoDiff::Nota("… (cortado)".into())];
        assert!(Codigo::do_diff(&notas, String::new()).antes.is_empty());
    }
}
