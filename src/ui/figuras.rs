//! As imagens da conversa em tamanho de ver: as que a resposta aponta, as que uma chamada leu ou
//! trouxe (o print do navegador) e as que você mandou. Eram uma pílula de 24 px, e só o clique
//! dizia o que havia nela (dono, 17/12/2026: "melhorias na forma de ver as imagens... mais
//! integrado à interface e útil para ver o que está fazendo").
//!
//! Cada figura reserva a caixa dela antes de a imagem chegar (as medidas saem do cabeçalho do
//! arquivo: `imagens::anexo`), então a conversa não pula. O que vai à tela é uma miniatura do
//! tamanho exato da caixa, reduzida fora da thread da interface: o print inteiro encolhido pela
//! placa saía serrilhado e ocupava a memória do tamanho cheio. O clique abre o visor; com o
//! ponteiro em cima, Copiar e Mostrar na pasta; o botão direito tem o resto.

use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::component::{
    WindowExt as _,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    tooltip::{ManagedTooltipExt as _, Tooltip},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{ChaveAviso as _, TamanhoBotao, Tom, aviso, botao_icone, imagem_na_moldura},
    imagens, movimento,
};
use crate::tema::{Cores, Lucide, Tipo as _, esp, r, raio};

/// Onde a figura aparece: cada lugar tem a altura dela, e uma imagem sozinha ganha mais que várias.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lugar {
    /// As imagens que a resposta aponta em `![](…)`.
    Resposta,
    /// As que uma chamada leu ou trouxe, embaixo da linha dela.
    Chamada,
    /// As que você mandou, no balão.
    Balao,
}

impl Lugar {
    /// A altura e a largura máxima de cada figura (a 100%), com `quantas` no mesmo lugar.
    fn medidas(self, quantas: usize) -> (f32, f32) {
        match (self, quantas) {
            (Lugar::Resposta, 1) => (320., 520.),
            (Lugar::Resposta, _) => (160., 300.),
            (Lugar::Chamada, 1) => (150., 270.),
            (Lugar::Chamada, _) => (112., 200.),
            (Lugar::Balao, _) => (72., 160.),
        }
    }

    /// Quantas cabem antes do "+N".
    fn maximo(self) -> usize {
        match self {
            Lugar::Resposta | Lugar::Chamada => 6,
            Lugar::Balao => 12,
        }
    }
}

/// A fileira de um recolhido (o grupo, o turno): figuras iguais, numa linha só.
const FILEIRA: (f32, f32) = (104., 65.);
const NA_FILEIRA: usize = 5;

/// A proporção que a caixa aceita: um print de celular inteiro viraria uma tira, e um panorama, um
/// risco. Fora disso a figura mostra o pedaço que cabe (o de cima, no que é alto).
const PROPORCAO: (f32, f32) = (0.6, 2.6);

/// O tamanho da caixa de uma figura: na proporção da imagem, até `altura` por `largura_max`, sem
/// nunca aumentar uma pequena (que fica centrada numa caixa de pelo menos 56).
pub(super) fn caixa_da_figura(medidas: Option<(u32, u32)>, altura: f32, largura_max: f32) -> (f32, f32) {
    let minimo = imagens::LADO_MINIMO_MINIATURA.min(altura);
    let Some((largura, alta)) = medidas.filter(|(l, a)| *l > 0 && *a > 0) else {
        return ((altura * 1.4).min(largura_max).round(), altura);
    };
    let (largura, alta) = (largura as f32, alta as f32);
    let proporcao = (largura / alta).clamp(PROPORCAO.0, PROPORCAO.1);
    let mut h = altura.min(alta);
    let mut w = h * proporcao;
    if w > largura_max {
        (w, h) = (largura_max, largura_max / proporcao);
    }
    // A imagem não passa do tamanho dela também na largura.
    if w > largura {
        (w, h) = (largura, h.min(largura / proporcao));
    }
    (w.round().max(minimo), h.round().max(minimo))
}

/// O pedaço da imagem (x, y, largura e altura, em px dela) que enche uma caixa da proporção
/// `caixa`: centrado no que é largo e o de cima no que é alto, onde está o começo da página.
fn recorte((largura, altura): (u32, u32), caixa: (u32, u32)) -> (u32, u32, u32, u32) {
    let (l, a) = (largura.max(1) as f64, altura.max(1) as f64);
    let alvo = caixa.0.max(1) as f64 / caixa.1.max(1) as f64;
    if l / a > alvo {
        let w = ((a * alvo).round() as u32).clamp(1, largura.max(1));
        ((largura - w) / 2, 0, w, altura.max(1))
    } else {
        let h = ((l / alvo).round() as u32).clamp(1, altura.max(1));
        (0, 0, largura.max(1), h)
    }
}

/// Uma miniatura no tamanho exato da tela, feita uma vez e guardada pelo GPUI.
#[derive(Clone, PartialEq, Eq)]
struct Pedido {
    caminho: Arc<Path>,
    largura: u32,
    altura: u32,
}

impl Hash for Pedido {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.caminho.hash(h);
        (self.largura, self.altura).hash(h);
    }
}

enum Miniaturas {}

impl Asset for Miniaturas {
    type Source = Pedido;
    type Output = Option<Arc<RenderImage>>;

    fn load(pedido: Pedido, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { reduzir(&pedido.caminho, pedido.largura, pedido.altura) }
    }
}

/// A imagem recortada e reduzida à caixa, em BGRA. `None` se o arquivo sumiu ou não abre.
fn reduzir(caminho: &Path, largura: u32, altura: u32) -> Option<Arc<RenderImage>> {
    let bytes = std::fs::read(caminho).ok()?;
    let inteira = image::load_from_memory(&bytes).ok()?;
    let (x, y, l, a) = recorte((inteira.width(), inteira.height()), (largura, altura));
    let (largura, altura) = (largura.clamp(1, l.max(1)), altura.clamp(1, a.max(1)));
    // `thumbnail_exact` soma os pixels da origem: é rápido e não serrilha o texto de um print.
    let mut pronta = inteira.crop_imm(x, y, l, a).thumbnail_exact(largura, altura).to_rgba8();
    for p in pronta.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pronta)])))
}

/// A imagem desenhada dentro da caixa de `largura` por `altura` (a 100%) que a contém. O GIF e o
/// SVG vão pelo caminho do GPUI: um se mexe, o outro se desenha no tamanho que for.
pub(super) fn imagem(caminho: &Path, largura: f32, altura: f32, canto: impl Into<AbsoluteLength>) -> AnyElement {
    let canto: AbsoluteLength = canto.into();
    let como_vem = caminho.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif") || e.eq_ignore_ascii_case("svg"));
    let quebrada = || div().size_full().flex().items_center().justify_center().text_color(Cores::apagado()).child(super::mensagens::icone_de(Lucide::ImageOff, 16.)).into_any_element();
    if como_vem {
        return imagem_na_moldura(caminho.to_path_buf()).rounded(canto).object_fit(ObjectFit::Cover).with_fallback(quebrada).into_any_element();
    }
    let caminho: Arc<Path> = caminho.into();
    let fonte = ImageSource::Custom(Arc::new(move |window, cx| {
        let real = |lado: f32| (r(lado).to_pixels(window.rem_size()).as_f32() * window.scale_factor()).round().max(1.) as u32;
        let pedido = Pedido { caminho: caminho.clone(), largura: real(largura), altura: real(altura) };
        window.use_asset::<Miniaturas>(&pedido, cx).map(|feita| feita.ok_or_else(|| ImageCacheError::Other(Arc::new(anyhow::anyhow!("a imagem não abriu")))))
    }));
    imagem_na_moldura(fonte).rounded(canto).object_fit(ObjectFit::Cover).with_fallback(quebrada).into_any_element()
}

/// Uma figura da conversa, na caixa de `largura` por `altura`: a borda fina da casa, o clique no
/// visor, as ações com o ponteiro em cima (na que tem lugar para elas) e o menu do botão direito.
/// `sobra` é o "+3" por cima da última, quando há mais do que as mostradas.
pub(super) fn figura(id: impl Into<SharedString>, caminho: &Path, (largura, altura): (f32, f32), chat: &str, sobra: usize, cx: &Context<Janela>) -> AnyElement {
    let id: SharedString = id.into();
    let lido = imagens::anexo(caminho);
    let (nome, detalhe) = (imagens::nome_do_arquivo(caminho), lido.detalhe());
    let dica = SharedString::from(if detalhe.is_empty() { nome } else { format!("{nome}\n{detalhe}") });
    let grupo = SharedString::from(format!("figura-{id}"));
    let canto = if altura >= 100. { raio::CARTAO } else { raio::CONTROLE };
    let (chat, alvo) = (chat.to_string(), caminho.to_path_buf());
    let para_o_menu = alvo.clone();
    let com_acoes = sobra == 0 && largura >= 110. && altura >= 60.;
    // A imagem menor que a caixa fica no tamanho dela, no meio.
    let (w, h) = match lido.medidas {
        Some((l, a)) if (l as f32) < largura && (a as f32) < altura => (l as f32, a as f32),
        _ => (largura, altura),
    };
    div()
        .id(id.clone())
        .group(grupo.clone())
        .relative()
        .flex_none()
        .w(r(largura))
        .h(r(altura))
        .max_w_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(canto)
        .bg(imagens::fundo_da_imagem(caminho))
        .overflow_hidden()
        .cursor_pointer()
        .child(div().relative().flex_none().w(r(w)).h(r(h)).max_w_full().child(imagem(caminho, w, h, canto)))
        // O fio por cima da imagem: por baixo, a imagem o cobria nos cantos.
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(canto)
                .border_1()
                .border_color(Cores::borda())
                .group_hover(grupo.clone(), |s| s.border_color(Cores::borda_forte())),
        )
        .when(sobra > 0, |s| {
            s.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(canto)
                    .bg(Cores::preto().opacity(0.62))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rotulo()
                    .text_color(Cores::forte())
                    .child(format!("+{sobra}")),
            )
        })
        .when(com_acoes, |s| {
            let (copiar, pasta) = (alvo.clone(), alvo.clone());
            s.child(
                div()
                    .absolute()
                    .top(esp::E4)
                    .right(esp::E4)
                    .flex()
                    .gap(esp::E2)
                    .p(esp::E2)
                    .rounded(raio::de(28.))
                    .bg(Cores::preto().opacity(0.78))
                    .invisible()
                    .group_hover(grupo.clone(), |s| s.visible())
                    .child(acao(format!("copiar-{id}"), Lucide::Copy, tr!("Copiar imagem"), move |window, cx| copiar_imagem(&copiar, window, cx)))
                    .child(acao(format!("pasta-{id}"), Lucide::FolderOpen, tr!("Mostrar na pasta"), move |_, cx| abrir_a_pasta(&pasta, cx))),
            )
        })
        .on_click(cx.listener(move |this, _, window, cx| this.abrir_visor(&chat, &alvo, window, cx)))
        .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
        .context_menu(move |menu, _, _| menu_da_imagem(menu, para_o_menu.clone()))
        .into_any_element()
}

/// Um botão das ações por cima da figura: o clique não chega à figura (que abriria o visor).
fn acao(id: String, icone: Lucide, dica: SharedString, fazer: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    movimento::com_estado(move |window, cx| {
        botao_icone(SharedString::from(id.clone()), icone, dica.clone(), TamanhoBotao::Linha, window, cx)
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                fazer(window, cx);
            })
            .into_any_element()
    })
}

/// A página como ficou depois de um passo do agente no navegador: uma miniatura na ponta da linha
/// dele. Com o ponteiro em cima, ela em tamanho de ler; o clique abre o visor, onde as setas andam
/// pelos passos.
pub(super) fn quadro_na_linha(id: impl Into<SharedString>, caminho: &Path, chat: &str, cx: &Context<Janela>) -> AnyElement {
    const NA_LINHA: (f32, f32) = (30., 19.);
    // Metade do canto dos controles: no padrão, uma página deste tamanho virava uma pílula.
    let canto = raio::de(NA_LINHA.1 / 2.);
    let (chat, alvo, para_a_dica) = (chat.to_string(), caminho.to_path_buf(), caminho.to_path_buf());
    let (w, h) = caixa_da_figura(imagens::anexo(caminho).medidas, 270., 432.);
    div()
        .id(id.into())
        .relative()
        .flex_none()
        .w(r(NA_LINHA.0))
        .h(r(NA_LINHA.1))
        .rounded(canto)
        .bg(Cores::preto())
        .cursor_pointer()
        .child(imagem(caminho, NA_LINHA.0, NA_LINHA.1, canto))
        .child(div().absolute().inset_0().rounded(canto).border_1().border_color(Cores::borda_forte()).hover(|s| s.border_color(Cores::destaque())))
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.abrir_visor(&chat, &alvo, window, cx);
        }))
        .dica_no_ponteiro(move |window, cx| {
            let caminho = para_a_dica.clone();
            Tooltip::element(move |_, _| div().relative().w(r(w)).h(r(h)).child(imagem(&caminho, w, h, raio::CONTROLE))).build(window, cx)
        })
        .into_any_element()
}

/// As figuras de um lugar, lado a lado: todas da mesma altura, quebrando de linha, com o "+N" por
/// cima da última quando passam do que ele mostra.
pub(super) fn figuras(id: &str, lista: &[PathBuf], lugar: Lugar, chat: &str, cx: &Context<Janela>) -> AnyElement {
    let mostradas = lista.len().min(lugar.maximo());
    let (altura, largura_max) = lugar.medidas(mostradas);
    div()
        .flex()
        .flex_wrap()
        .gap(esp::E6)
        .max_w_full()
        .children(lista.iter().take(mostradas).enumerate().map(|(i, caminho)| {
            let caixa = caixa_da_figura(imagens::anexo(caminho).medidas, altura, largura_max);
            let sobra = if i + 1 == mostradas { lista.len() - mostradas } else { 0 };
            figura(format!("{id}:{i}"), caminho, caixa, chat, sobra, cx)
        }))
        .into_any_element()
}

/// As figuras no ponto da resposta em que o texto as cita, cada uma com a legenda dela embaixo (o
/// texto alternativo do markdown, quando diz algo).
pub(super) fn figuras_com_legenda(id: &str, lista: &[(PathBuf, String)], chat: &str, cx: &Context<Janela>) -> AnyElement {
    let (altura, largura_max) = Lugar::Resposta.medidas(lista.len());
    let legendas = imagens::legendas_da_fileira(lista);
    div()
        .flex()
        .flex_wrap()
        .gap(esp::E8)
        .max_w_full()
        .children(lista.iter().zip(legendas).enumerate().map(|(i, ((caminho, _), legenda))| {
            let caixa = caixa_da_figura(imagens::anexo(caminho).medidas, altura, largura_max);
            div()
                .flex()
                .flex_col()
                .gap(esp::E4)
                .max_w_full()
                .child(figura(format!("{id}:{i}"), caminho, caixa, chat, 0, cx))
                .children(legenda.map(|legenda| {
                    div().w(r(caixa.0.max(160.))).max_w_full().metadado().text_color(Cores::tenue()).line_clamp(2).child(legenda)
                }))
        }))
        .into_any_element()
}

/// As imagens de um recolhido, numa linha só de figuras iguais: com larguras diferentes, quebravam
/// em várias linhas e a conversa virava um mural (dono, 16/11/2026: "tinha que ser mais
/// organizado"). O que não cabe no painel estreito some cortado na ponta.
pub(super) fn fileira(id: &str, lista: &[PathBuf], estreita: bool, chat: &str, cx: &Context<Janela>) -> AnyElement {
    let mostradas = lista.len().min(if estreita { 3 } else { NA_FILEIRA });
    // As últimas: é como as coisas ficaram. As de antes vão no "+N" da primeira, e o visor anda
    // por todas.
    let antes = lista.len() - mostradas;
    div()
        .flex()
        .gap(esp::E6)
        .w_full()
        .overflow_hidden()
        .children(lista.iter().skip(antes).enumerate().map(|(i, caminho)| {
            figura(format!("{id}:{}", antes + i), caminho, FILEIRA, chat, if i == 0 { antes } else { 0 }, cx)
        }))
        .into_any_element()
}

/// O menu do botão direito numa imagem.
fn menu_da_imagem(menu: PopupMenu, caminho: PathBuf) -> PopupMenu {
    let (copiar, texto, fora, pasta) = (caminho.clone(), caminho.clone(), caminho.clone(), caminho);
    menu.item(PopupMenuItem::new(tr!("Copiar imagem")).icon(Lucide::Copy).on_click(move |_, window, cx| copiar_imagem(&copiar, window, cx)))
        .item(PopupMenuItem::new(tr!("Copiar o caminho")).icon(Lucide::Link).on_click(move |_, window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(texto.display().to_string()));
            window.push_notification(aviso(Tom::Pronto, tr!("Caminho copiado")), cx);
        }))
        .separator()
        .item(PopupMenuItem::new(tr!("Abrir no aplicativo")).icon(Lucide::ExternalLink).external().on_click(move |_, _, cx| crate::sistema::abrir_fora(&fora, cx)))
        .item(PopupMenuItem::new(tr!("Mostrar na pasta")).icon(Lucide::FolderOpen).external().on_click(move |_, _, cx| abrir_a_pasta(&pasta, cx)))
}

/// A pasta em que a imagem está (com o arquivo, o sistema abriria o próprio arquivo).
pub(super) fn abrir_a_pasta(caminho: &Path, cx: &App) {
    crate::sistema::abrir_pasta(&caminho.parent().map(Path::to_path_buf).unwrap_or_else(|| caminho.to_path_buf()), cx);
}

/// Põe a imagem na área de transferência, para colar em outro lugar, e diz se deu.
pub(super) fn copiar_imagem(caminho: &Path, window: &mut Window, cx: &mut App) {
    let formato = match caminho.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("png") => Some(ImageFormat::Png),
        Some("jpg" | "jpeg") => Some(ImageFormat::Jpeg),
        Some("gif") => Some(ImageFormat::Gif),
        Some("webp") => Some(ImageFormat::Webp),
        Some("bmp") => Some(ImageFormat::Bmp),
        Some("svg") => Some(ImageFormat::Svg),
        _ => None,
    };
    let copiou = match (formato, std::fs::read(caminho)) {
        (Some(formato), Ok(bytes)) => {
            cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(formato, bytes)));
            true
        }
        _ => false,
    };
    let (tom, texto) = if copiou { (Tom::Pronto, tr!("Imagem copiada")) } else { (Tom::Erro, tr!("Não copiou a imagem. Use “Mostrar na pasta”")) };
    window.push_notification(aviso(tom, texto).chave("imagem-copiar"), cx);
}

#[cfg(test)]
mod testes {
    use super::{caixa_da_figura, recorte, reduzir};

    #[test]
    fn a_caixa_segue_a_imagem_sem_esticar_nem_virar_tira() {
        // Um print de computador: a altura manda e a largura sai da proporção.
        assert_eq!(caixa_da_figura(Some((1280, 800)), 150., 270.), (240., 150.));
        // Largo demais para o lugar: a largura manda.
        assert_eq!(caixa_da_figura(Some((1920, 900)), 320., 520.), (520., 244.));
        // Um print de celular inteiro não vira uma tira, e um panorama não vira um risco.
        assert_eq!(caixa_da_figura(Some((390, 4000)), 150., 270.), (90., 150.));
        assert_eq!(caixa_da_figura(Some((4000, 300)), 150., 270.), (270., 104.));
        // A pequena fica do tamanho dela, numa caixa que dá para clicar.
        assert_eq!(caixa_da_figura(Some((24, 24)), 150., 270.), (56., 56.));
        assert_eq!(caixa_da_figura(Some((200, 100)), 320., 520.), (200., 100.));
        // Sem medidas, uma caixa deitada na altura do lugar.
        assert_eq!(caixa_da_figura(None, 150., 270.), (210., 150.));
    }

    #[test]
    fn o_recorte_enche_a_caixa_pelo_alto() {
        // Alta demais: o começo da página.
        assert_eq!(recorte((390, 4000), (90, 150)), (0, 0, 390, 650));
        // Larga demais: o meio.
        assert_eq!(recorte((4000, 300), (270, 104)), (1610, 0, 779, 300));
        // Na proporção: inteira.
        assert_eq!(recorte((1280, 800), (240, 150)), (0, 0, 1280, 800));
    }

    #[test]
    fn a_miniatura_sai_do_tamanho_pedido_em_bgra() {
        let pasta = std::env::temp_dir().join(format!("vitral-fig-{}", crate::modelo::novo_id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("a.png");
        image::RgbaImage::from_pixel(400, 200, image::Rgba([255, 0, 10, 255])).save(&caminho).unwrap();
        let mini = reduzir(&caminho, 100, 50).unwrap();
        assert_eq!((mini.size(0).width.0, mini.size(0).height.0), (100, 50));
        assert_eq!(&mini.as_bytes(0).unwrap()[..4], &[10, 0, 255, 255]);
        // Nunca maior que a imagem, e nada do que não abre.
        assert_eq!(reduzir(&caminho, 4000, 2000).unwrap().size(0).width.0, 400);
        std::fs::write(&caminho, b"nada disso").unwrap();
        assert!(reduzir(&caminho, 100, 50).is_none());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
