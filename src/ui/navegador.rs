//! O navegador embutido, no jeito do OpenBot (dono, 30/11/2026: "melhora o jeito que mostra o
//! navegador, tem que ser igual no openbot"). Duas vistas:
//!
//! - **No painel da direita** (a aba Navegador, ao lado da conversa): as páginas abertas em
//!   miniatura, a do chat à vista primeiro, cada uma com o rosto de quem a abriu, o título e o que
//!   o agente faz nela agora. Um clique abre a página.
//! - **Na janela inteira** (`TelaDoNavegador`, por cima de tudo, como o navegador do OpenBot): as
//!   abas em cima com o "Voltar ao chat", voltar, avançar, recarregar e o endereço, e a página no
//!   espaço todo, no tamanho dele (a aba passa a ter esse tamanho: `Pedido::Tamanho`). Embaixo,
//!   flutuando, a caixa de falar com o agente dono da aba; em cima, o que ele faz agora.
//!
//! O navegador é do agente: a aba de cada chat é a mesma em que as ferramentas `navegador_*` dele
//! agem, e o endereço que você abre nela ele fica sabendo na próxima mensagem. Era a página
//! encolhida na largura do painel, com um vazio embaixo.
//!
//! A página é a foto que `crate::navegador` tira do Chromium sem janela. O clique, a roda e o
//! teclado de quem está com o foco nela vão para a página, no ponto certo.

use std::{
    cell::{Cell, RefCell},
    hash::{Hash as _, Hasher as _},
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui_kit::component::{
    Disableable as _, Sizable as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    movimento::{self, Curva},
    componentes::{
        TamanhoBotao, botao_fantasma, botao_icone, botao_primario, metal,
        rosto::{Olhar, rosto},
    },
};
use crate::{
    motor::Motor,
    navegador::{Acao, Estado, Foto, Inspecao, Navegador, Pedido, TipoDeAcao},
    tema::{Cores, Lucide, Tipo as _, esp, r, raio},
};

/// De quanto em quanto tempo a tela confere se há foto nova: o vídeo da página chega a até 20
/// quadros por segundo (era 200 ms com a foto a cada meio segundo).
const CONFERIR_A_CADA: Duration = Duration::from_millis(50);
/// Quanto o contorno do alvo do agente fica na página depois da ação.
const CONTORNO_DEPOIS: Duration = Duration::from_millis(1500);

/// O que a tela mostrou por último: quando muda, ela redesenha.
#[derive(Clone, Default, PartialEq)]
struct Vista {
    foto: u64,
    url: String,
    titulo: String,
    erro: Option<String>,
    carregando: bool,
    donos: Vec<String>,
    /// O pedido de ajuda aberto na aba à vista (o chat espera você fazer algo na página).
    ajuda: Option<String>,
    /// A ação do agente na aba (a linha "clicando em…" acompanha).
    acao: Option<Acao>,
    /// O contorno do alvo do agente está na página (some um pouco depois da ação).
    contorno: bool,
    passos: usize,
    /// Você assumiu a aba (o agente não mexe nela até você devolver).
    com_voce: bool,
    /// O chat dono da aba está trabalhando, e a hora da última resposta dele.
    rodando: bool,
    resposta: u64,
}

/// Para que uma inspeção da página foi pedida.
#[derive(Clone, Copy, PartialEq)]
enum Proposito {
    /// O que está debaixo do mouse (o contorno que acompanha).
    Mouse,
    /// O elemento clicado vira uma marca.
    Marcar,
    /// A área arrastada vira uma marca.
    Area,
}

/// Marcar na página o que o agente deve mudar (02/12/2026, "marcar algo na tela pra elas
/// alterarem"): a página fica parada na foto de quando começou, o mouse contorna o elemento, o
/// clique marca o elemento e o arrasto marca uma área; cada marca leva um comentário seu.
struct Marcacao {
    foto: Foto,
    marcas: Vec<MarcaFeita>,
    sob_o_mouse: Option<Inspecao>,
    /// O arrasto em curso: onde começou e onde está (na janela).
    arrasto: Option<(Point<Pixels>, Point<Pixels>)>,
    /// Quando o contorno do mouse foi pedido por último (no máximo um a cada 80 ms).
    pedido_em: Instant,
    /// As respostas da página, que chegam pela thread da aba.
    chegadas: Arc<Mutex<Vec<(Proposito, Option<Inspecao>)>>>,
    /// A página já estava com você antes de marcar (ao sair, ela continua com você).
    ja_era_sua: bool,
}

struct MarcaFeita {
    info: Inspecao,
    area: bool,
    comentario: Entity<InputState>,
}

pub(super) struct TelaDoNavegador {
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    navegador: Arc<Navegador>,
    /// A aba à vista: a de um chat ("" é a sua).
    dono: String,
    endereco: Entity<InputState>,
    /// A caixa de falar com o agente dono da aba sem sair da página (a doca do OpenBot).
    mensagem: Entity<InputState>,
    /// O foco da página: com ele, o teclado vai para ela.
    foco: FocusHandle,
    vista: Vista,
    /// Onde a foto foi pintada no último quadro: leva o clique ao ponto certo da página.
    area: Rc<Cell<Bounds<Pixels>>>,
    /// Onde começa o espaço da página (o canto dele) no último quadro: o cursor e o contorno do
    /// agente se posicionam a partir dele.
    base: Rc<Cell<Point<Pixels>>>,
    /// A lista de passos do agente, à direita da página.
    passos_abertos: bool,
    /// A resposta do agente que você fechou na doca (a hora dela).
    resposta_fechada: u64,
    /// Marcando na página o que o agente deve mudar.
    marcacao: Option<Marcacao>,
    /// O tamanho pedido por último para a aba (o dono, a largura e a altura): o pedido sai uma
    /// vez por tamanho novo, não a cada quadro.
    tamanho_pedido: Rc<RefCell<(String, u32, u32)>>,
    _assinaturas: Vec<Subscription>,
    _relogio: Task<()>,
}

/// O ponto da página (em px de CSS) debaixo de `posicao`, se o ponteiro está em cima da foto.
/// A foto tem o tamanho da página (a escala do aparelho dela é 1).
fn ponto_da_pagina(area: Bounds<Pixels>, posicao: Point<Pixels>, pagina: (u32, u32)) -> Option<(f32, f32)> {
    let (largura, altura) = (area.size.width.as_f32(), area.size.height.as_f32());
    if largura <= 1. || altura <= 1. {
        return None;
    }
    let (x, y) = ((posicao.x - area.origin.x).as_f32() / largura, (posicao.y - area.origin.y).as_f32() / altura);
    ((0. ..=1.).contains(&x) && (0. ..=1.).contains(&y)).then_some((x * pagina.0 as f32, y * pagina.1 as f32))
}

/// A tecla que não escreve letra, como a página a espera: o nome e o código.
fn tecla_especial(tecla: &str) -> Option<(&'static str, i64)> {
    Some(match tecla {
        "enter" => ("Enter", 13),
        "backspace" => ("Backspace", 8),
        "tab" => ("Tab", 9),
        "escape" => ("Escape", 27),
        "delete" => ("Delete", 46),
        "left" => ("ArrowLeft", 37),
        "up" => ("ArrowUp", 38),
        "right" => ("ArrowRight", 39),
        "down" => ("ArrowDown", 40),
        "pageup" => ("PageUp", 33),
        "pagedown" => ("PageDown", 34),
        "home" => ("Home", 36),
        "end" => ("End", 35),
        _ => return None,
    })
}

/// A página que vale mostrar: com endereço e fora do branco.
pub(super) fn tem_pagina(estado: &Estado) -> bool {
    !estado.url.is_empty() && estado.url != "about:blank"
}

/// O título de uma página para mostrar: o dela, ou o site.
pub(super) fn titulo_da_pagina(estado: &Estado) -> String {
    if estado.titulo.trim().is_empty() { crate::navegador::site_do_endereco(&estado.url).unwrap_or_else(|| estado.url.clone()) } else { estado.titulo.clone() }
}

/// O que o agente faz agora na página, curto ("clicando em “Apply”…").
pub(super) fn acao_curta(acao: &Acao) -> SharedString {
    match acao.tipo {
        TipoDeAcao::Abrir => tr!("abrindo a página…"),
        TipoDeAcao::Ler => tr!("lendo a página…"),
        TipoDeAcao::Clicar => tr!("clicando em “{alvo}”…", alvo = crate::bots::uma_linha(&acao.alvo, 40)),
        TipoDeAcao::Digitar => tr!("escrevendo em “{alvo}”…", alvo = crate::bots::uma_linha(&acao.alvo, 40)),
        TipoDeAcao::Foto => tr!("tirando uma foto…"),
    }
}

/// O alvo da ação do agente a contornar na página: durante a ação e um pouco depois dela.
pub(super) fn alvo_a_mostrar(acao: &Acao) -> Option<[f32; 4]> {
    let caixa = acao.caixa?;
    (acao.em_curso || acao.terminou.is_some_and(|t| t.elapsed() < CONTORNO_DEPOIS)).then_some(caixa)
}

/// Um passo do agente na lista, no passado ou em curso.
pub(super) fn texto_do_passo(acao: &Acao) -> SharedString {
    let alvo = crate::bots::uma_linha(&acao.alvo, 48);
    match (acao.tipo, acao.em_curso) {
        (TipoDeAcao::Abrir, true) => tr!("Abrindo {alvo}", alvo = alvo),
        (TipoDeAcao::Abrir, false) => tr!("Abriu {alvo}", alvo = alvo),
        (TipoDeAcao::Ler, true) => tr!("Lendo a página"),
        (TipoDeAcao::Ler, false) => tr!("Leu a página"),
        (TipoDeAcao::Clicar, true) => tr!("Clicando em “{alvo}”", alvo = alvo),
        (TipoDeAcao::Clicar, false) => tr!("Clicou em “{alvo}”", alvo = alvo),
        (TipoDeAcao::Digitar, true) => tr!("Escrevendo em “{alvo}”", alvo = alvo),
        (TipoDeAcao::Digitar, false) => tr!("Escreveu em “{alvo}”", alvo = alvo),
        (TipoDeAcao::Foto, _) => tr!("Tirou uma foto da página"),
    }
}

/// O símbolo de cada tipo de passo.
fn icone_do_passo(tipo: TipoDeAcao) -> Lucide {
    match tipo {
        TipoDeAcao::Abrir => Lucide::Compass,
        TipoDeAcao::Ler => Lucide::Eye,
        TipoDeAcao::Clicar => Lucide::MousePointerClick,
        TipoDeAcao::Digitar => Lucide::Keyboard,
        TipoDeAcao::Foto => Lucide::Camera,
    }
}

/// Há quanto tempo, curto ("agora", "há 3 min").
fn ha_quanto(quando: u64) -> SharedString {
    let segundos = crate::modelo::agora().saturating_sub(quando);
    match segundos {
        0..60 => tr!("agora"),
        60..3600 => tr!("há {n} min", n = segundos / 60),
        _ => tr!("há {n} h", n = segundos / 3600),
    }
}

/// O cursor do agente e o contorno do alvo, por cima da página (02/12/2026, "ver o que estão
/// fazendo"): desenhados pelo Vitral, não entram nas fotos que o agente recebe. O cursor anda do
/// alvo de antes até o de agora. `area` é onde a foto foi pintada e `base`, o canto do espaço da
/// página (as duas do último quadro).
pub(super) fn cursor_sobre_a_pagina(area: Bounds<Pixels>, base: Point<Pixels>, dono: &str, caixa: [f32; 4], pagina: (u32, u32), window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    if area.size.width.as_f32() <= 1. {
        return None;
    }
    let escala = area.size.width.as_f32() / pagina.0.max(1) as f32;
    let (ox, oy) = ((area.origin.x - base.x).as_f32(), (area.origin.y - base.y).as_f32());
    let [x, y, largura, altura] = caixa;
    let chave = chave_da_miniatura(dono) as usize;
    let alvo = (ox + (x + largura / 2.) * escala, oy + (y + altura / 2.) * escala);
    let cursor_x = movimento::valor(("cursor-do-agente-x", chave), alvo.0, movimento::PASSO, Curva::Mover, window, cx);
    let cursor_y = movimento::valor(("cursor-do-agente-y", chave), alvo.1, movimento::PASSO, Curva::Mover, window, cx);
    let cor = Cores::destaque();
    let lado = if escala < 0.6 { 16. } else { 22. };
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .left(px(ox + x * escala - 3.))
                    .top(px(oy + y * escala - 3.))
                    .w(px(largura * escala + 6.))
                    .h(px(altura * escala + 6.))
                    .rounded(raio::de(6.))
                    .border_2()
                    .border_color(cor)
                    .bg(cor.opacity(0.1)),
            )
            .child(div().absolute().left(px(cursor_x - 2.)).top(px(cursor_y - 2.)).text_color(cor).child(super::componentes::icone(Lucide::MousePointer2, lado, window)))
            .into_any_element(),
    )
}

/// A última resposta do chat ao que você mandou por último (a hora e o texto): a doca do
/// navegador a mostra, para você ver o que o agente disse sem voltar ao chat (02/12/2026).
fn ultima_resposta(motor: &Motor, chat: &str) -> Option<(u64, String)> {
    let chat = motor.chat(chat)?;
    chat.itens.iter().rev().take_while(|i| !matches!(i, crate::modelo::Item::Usuario { .. })).find_map(|i| match i {
        crate::modelo::Item::Assistente { texto, em } if !texto.trim().is_empty() => Some((*em, texto.clone())),
        _ => None,
    })
}

/// O nome e o bot de quem é dono de uma aba ("" é você).
pub(super) fn quem_e(motor: &Motor, dono: &str) -> (SharedString, Option<crate::bots::Bot>) {
    if dono.is_empty() {
        return (tr!("Você"), None);
    }
    let chat = motor.chat(dono);
    let bot = chat.and_then(|c| motor.bot_do_chat(c)).cloned();
    let nome = bot.as_ref().map(|b| b.nome.clone()).or_else(|| chat.map(|c| c.titulo.clone())).unwrap_or_else(|| dono.to_string());
    (nome.into(), bot)
}

/// A marca de quem é dono de uma aba: o rosto do bot, ou o símbolo do chat (ou o seu).
pub(super) fn marca_do_dono(bot: Option<&crate::bots::Bot>, dono: &str, lado: f32, window: &Window) -> AnyElement {
    match bot {
        Some(b) => rosto(b, lado, Olhar::Parado).into_any_element(),
        None => div().flex_none().text_color(Cores::tenue()).child(super::componentes::icone(if dono.is_empty() { Lucide::Compass } else { Lucide::MessageCircle }, lado - 2., window)).into_any_element(),
    }
}

/// A chave de cada miniatura na guarda de imagens (uma por aba, para não trocarem entre si).
pub(super) fn chave_da_miniatura(dono: &str) -> u32 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    dono.hash(&mut h);
    0x0c00_0000 | (h.finish() as u32 & 0xffff)
}

impl TelaDoNavegador {
    fn new(motor: Entity<Motor>, janela: WeakEntity<Janela>, dono: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let navegador = motor.update(cx, |m, _| m.navegador());
        navegador.olhar(Some(&dono));
        navegador.pedir(&dono, Pedido::Acordar);
        let endereco = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Endereço ou busca (Enter abre)")));
        let ao_enter = cx.subscribe_in(&endereco, window, |this, campo, evento: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = evento {
                let texto = campo.read(cx).value().to_string();
                let dono = this.dono.clone();
                this.motor.update(cx, |m, cx| m.abrir_na_aba_do_chat(&dono, &texto, cx));
                // O foco passa para a página: o teclado segue nela, e o campo mostra onde ela parou.
                window.focus(&this.foco, cx);
                this.vista.url.clear();
            }
        });
        let mensagem = cx.new(|cx| InputState::new(window, cx));
        let ao_mandar = cx.subscribe_in(&mensagem, window, |this, campo, evento: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = evento {
                let texto = campo.read(cx).value().to_string();
                if !texto.trim().is_empty() && !this.dono.is_empty() {
                    let chat = this.dono.clone();
                    this.motor.update(cx, |m, cx| m.enviar_do_usuario(&chat, texto, Vec::new(), crate::modelo::Reforco::default(), cx));
                    campo.update(cx, |c, cx| c.set_value("", window, cx));
                }
            }
        });
        let relogio = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(CONFERIR_A_CADA).await;
                if this.update_in(cx, |tela, window, cx| tela.conferir(window, cx)).is_err() {
                    break;
                }
            }
        });
        let mut tela = TelaDoNavegador {
            motor,
            janela,
            navegador,
            dono: String::new(),
            endereco,
            mensagem,
            foco: cx.focus_handle(),
            vista: Vista::default(),
            area: Rc::new(Cell::new(Bounds::default())),
            base: Rc::new(Cell::new(Point::default())),
            passos_abertos: true,
            resposta_fechada: 0,
            marcacao: None,
            tamanho_pedido: Rc::new(RefCell::new((String::new(), 0, 0))),
            _assinaturas: vec![ao_enter, ao_mandar],
            _relogio: relogio,
        };
        tela.ver(dono, window, cx);
        tela
    }

    /// Há foto nova, a página mudou de endereço ou uma aba abriu ou fechou: a tela redesenha, e o
    /// campo do endereço acompanha (menos com você escrevendo nele).
    fn conferir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.receber_inspecoes(window, cx) {
            cx.notify();
        }
        let estado = self.navegador.estado(&self.dono);
        let agora = Vista {
            foto: estado.foto.as_ref().map_or(0, |f| f.versao),
            url: estado.url,
            titulo: estado.titulo,
            erro: estado.erro,
            carregando: estado.carregando,
            donos: self.navegador.donos(),
            ajuda: self.motor.read(cx).ajuda_no_navegador(&self.dono).map(|(pedido, _)| pedido),
            contorno: estado.acao.as_ref().and_then(alvo_a_mostrar).is_some(),
            com_voce: self.motor.read(cx).pagina_com_voce(&self.dono),
            rodando: !self.dono.is_empty() && self.motor.read(cx).execucao(&self.dono).rodando(),
            resposta: ultima_resposta(self.motor.read(cx), &self.dono).map_or(0, |(em, _)| em),
            passos: estado.passos.len(),
            acao: estado.acao,
        };
        if agora == self.vista {
            return;
        }
        // Com o foco no campo e algo escrito nele, é você escrevendo: o endereço não entra por cima.
        let escrevendo = self.endereco.read(cx).focus_handle(cx).is_focused(window) && !self.endereco.read(cx).value().is_empty();
        if agora.url != self.vista.url && !escrevendo && agora.url != "about:blank" {
            let url = agora.url.clone();
            self.endereco.update(cx, |campo, cx| campo.set_value(url, window, cx));
        }
        self.vista = agora;
        cx.notify();
    }

    /// A faixa do pedido de ajuda: o chat da aba à vista espera você fazer algo na página (a
    /// senha, o código, o CAPTCHA). "Pronto" devolve a página a ele; o que você digitou não vai.
    fn faixa_da_ajuda(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let motor = self.motor.read(cx);
        let (pedido, motivo) = motor.ajuda_no_navegador(&self.dono)?;
        let quem = motor.chat(&self.dono).map(|c| c.titulo.clone()).unwrap_or_default();
        let responder = |permitir: bool| {
            let (motor, pedido) = (self.motor.clone(), pedido.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| motor.update(cx, |m, cx| m.responder_permissao(&pedido, permitir, None, cx))
        };
        Some(
            h_flex()
                .flex_none()
                .mx(esp::E12)
                .mb(esp::E8)
                .px(esp::E12)
                .py(esp::E8)
                .gap(esp::E8)
                .rounded(raio::controle())
                .bg(Cores::cartao_elevado())
                .child(div().flex_1().min_w_0().text_size(r(13.)).line_height(r(19.)).text_color(Cores::texto()).child(tr!("{quem} pede você nesta página: {motivo}", quem = quem, motivo = motivo)))
                .child(botao_fantasma("ajuda-nao-vou", None, tr!("Não vou fazer"), TamanhoBotao::Linha, window, cx).on_click(responder(false)))
                .child(botao_primario("ajuda-pronto", None, tr!("Pronto"), TamanhoBotao::Linha, window, cx).on_click(responder(true)))
                .into_any_element(),
        )
    }

    /// Começa a marcar: a página para na foto de agora e fica com você (o agente não mexe nela
    /// enquanto você marca).
    fn marcar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(foto) = self.navegador.estado(&self.dono).foto else {
            return;
        };
        let dono = self.dono.clone();
        let ja_era_sua = self.motor.read(cx).pagina_com_voce(&dono);
        self.motor.update(cx, |m, cx| m.assumir_pagina(&dono, true, cx));
        self.marcacao = Some(Marcacao { foto, marcas: Vec::new(), sob_o_mouse: None, arrasto: None, pedido_em: Instant::now(), chegadas: Arc::default(), ja_era_sua });
        window.focus(&self.foco, cx);
        cx.notify();
    }

    /// A bancada (`VITRAL_TELA=marcar:<endereço>`): começa a marcar com uma marca no meio da
    /// página, assim que ela tem foto. Diz se já começou.
    pub(super) fn marcar_para_a_bancada(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(foto) = self.navegador.estado(&self.dono).foto.filter(|_| self.marcacao.is_none()) else {
            return self.marcacao.is_some();
        };
        self.marcar(window, cx);
        let (x, y) = (foto.pagina.0 as f32 / 2., foto.pagina.1 as f32 / 3.);
        self.inspecionar(Proposito::Marcar, [x, y, 0., 0.]);
        true
    }

    /// Sai de marcar sem mandar nada (Cancelar ou Esc).
    fn parar_de_marcar(&mut self, cx: &mut Context<Self>) {
        if let Some(marcacao) = self.marcacao.take()
            && !marcacao.ja_era_sua
        {
            let dono = self.dono.clone();
            self.motor.update(cx, |m, cx| m.assumir_pagina(&dono, false, cx));
        }
        cx.notify();
    }

    /// Pede à página o que há num ponto (ou numa área) dela, em px de CSS.
    fn inspecionar(&self, proposito: Proposito, caixa: [f32; 4]) {
        let Some(marcacao) = &self.marcacao else {
            return;
        };
        let chegadas = marcacao.chegadas.clone();
        let responder: crate::navegador::AoInspecionar = Box::new(move |achado| chegadas.lock().unwrap_or_else(|e| e.into_inner()).push((proposito, achado)));
        let [x, y, largura, altura] = caixa;
        let pedido = if proposito == Proposito::Area { Pedido::InspecionarArea { caixa, responder } } else { Pedido::Inspecionar { x: x + largura / 2., y: y + altura / 2., responder } };
        self.navegador.pedir(&self.dono, pedido);
    }

    /// As respostas da página que chegaram: o contorno do mouse e as marcas novas. Diz se mudou algo.
    fn receber_inspecoes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(marcacao) = self.marcacao.as_mut() else {
            return false;
        };
        let chegadas = std::mem::take(&mut *marcacao.chegadas.lock().unwrap_or_else(|e| e.into_inner()));
        let mudou = !chegadas.is_empty();
        for (proposito, achado) in chegadas {
            match (proposito, achado) {
                (Proposito::Mouse, achado) => marcacao.sob_o_mouse = achado,
                (Proposito::Marcar | Proposito::Area, Some(info)) => {
                    let comentario = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("O que mudar aqui?")));
                    let foco = comentario.read(cx).focus_handle(cx);
                    marcacao.marcas.push(MarcaFeita { info, area: proposito == Proposito::Area, comentario });
                    window.focus(&foco, cx);
                }
                _ => {}
            }
        }
        mudou
    }

    /// O ponto da página debaixo de `posicao`, na foto parada da marcação.
    fn ponto_marcado(&self, posicao: Point<Pixels>) -> Option<(f32, f32)> {
        let marcacao = self.marcacao.as_ref()?;
        ponto_da_pagina(self.area.get(), posicao, marcacao.foto.pagina)
    }

    fn mouse_ao_marcar(&mut self, posicao: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(marcacao) = self.marcacao.as_mut() else {
            return;
        };
        if let Some((inicio, _)) = marcacao.arrasto {
            marcacao.arrasto = Some((inicio, posicao));
            cx.notify();
            return;
        }
        if marcacao.pedido_em.elapsed() < Duration::from_millis(80) {
            return;
        }
        marcacao.pedido_em = Instant::now();
        if let Some((x, y)) = self.ponto_marcado(posicao) {
            self.inspecionar(Proposito::Mouse, [x, y, 0., 0.]);
        }
    }

    fn soltar_ao_marcar(&mut self, posicao: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((inicio, _)) = self.marcacao.as_mut().and_then(|m| m.arrasto.take()) else {
            return;
        };
        let (a, b) = (self.ponto_marcado(inicio), self.ponto_marcado(posicao));
        let longe = (posicao.x - inicio.x).abs().as_f32().max((posicao.y - inicio.y).abs().as_f32()) > 8.;
        match (a, b) {
            (Some((x0, y0)), Some((x1, y1))) if longe => self.inspecionar(Proposito::Area, [x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()]),
            (_, Some((x, y))) => self.inspecionar(Proposito::Marcar, [x, y, 0., 0.]),
            _ => {}
        }
        cx.notify();
    }

    /// Manda as marcas ao chat dono da aba: a mensagem com cada uma e a imagem marcada.
    fn enviar_marcas(&mut self, cx: &mut Context<Self>) {
        let Some(marcacao) = self.marcacao.as_ref().filter(|m| !m.marcas.is_empty()) else {
            return;
        };
        let estado = self.navegador.estado(&self.dono);
        let comentarios: Vec<String> = marcacao.marcas.iter().map(|m| m.comentario.read(cx).value().to_string()).collect();
        let marcas: Vec<crate::marcas_na_pagina::Marca> =
            marcacao.marcas.iter().zip(&comentarios).map(|(m, c)| crate::marcas_na_pagina::Marca { info: &m.info, area: m.area, comentario: c }).collect();
        let texto = crate::marcas_na_pagina::mensagem(&titulo_da_pagina(&estado), &estado.url, &marcas);
        let caixas: Vec<[f32; 4]> = marcacao.marcas.iter().map(|m| m.info.caixa).collect();
        let pasta = self.navegador.pasta_das_capturas();
        let arquivo = pasta.join(format!("marcas-{}.png", crate::modelo::agora()));
        let anexos = crate::marcas_na_pagina::imagem_marcada(&marcacao.foto, &caixas)
            .filter(|png| std::fs::create_dir_all(&pasta).is_ok() && std::fs::write(&arquivo, png).is_ok())
            .map(|_| vec![arquivo])
            .unwrap_or_default();
        let chat = self.dono.clone();
        self.motor.update(cx, |m, cx| m.enviar_do_usuario(&chat, texto, anexos, crate::modelo::Reforco::default(), cx));
        self.parar_de_marcar(cx);
    }

    /// As marcas por cima da página parada: o contorno do que está debaixo do mouse, as marcas
    /// numeradas e a área sendo arrastada.
    fn camada_das_marcas(&self, marcacao: &Marcacao) -> Option<AnyElement> {
        let (area, base) = (self.area.get(), self.base.get());
        if area.size.width.as_f32() <= 1. {
            return None;
        }
        let escala = area.size.width.as_f32() / marcacao.foto.pagina.0.max(1) as f32;
        let (ox, oy) = ((area.origin.x - base.x).as_f32(), (area.origin.y - base.y).as_f32());
        let cor = Cores::destaque();
        let retangulo = |[x, y, l, a]: [f32; 4], forte: bool| {
            div()
                .absolute()
                .left(px(ox + x * escala - 2.))
                .top(px(oy + y * escala - 2.))
                .w(px(l * escala + 4.))
                .h(px(a * escala + 4.))
                .rounded(raio::de(4.))
                .border_2()
                .border_color(if forte { cor } else { cor.opacity(0.6) })
                .bg(cor.opacity(if forte { 0.12 } else { 0.06 }))
        };
        let mut camada = div().absolute().inset_0();
        if let Some(info) = marcacao.sob_o_mouse.as_ref().filter(|_| marcacao.arrasto.is_none()) {
            camada = camada.child(retangulo(info.caixa, false));
        }
        for (n, marca) in marcacao.marcas.iter().enumerate() {
            let [x, y, ..] = marca.info.caixa;
            camada = camada.child(retangulo(marca.info.caixa, true)).child(
                div()
                    .absolute()
                    .left(px(ox + x * escala - 10.))
                    .top(px(oy + y * escala - 10.))
                    .size(r(20.))
                    .rounded_full()
                    .bg(cor)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(r(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui_kit::white())
                    .child(format!("{}", n + 1)),
            );
        }
        if let Some((inicio, fim)) = marcacao.arrasto {
            let (x0, y0) = ((inicio.x.min(fim.x) - base.x).as_f32(), (inicio.y.min(fim.y) - base.y).as_f32());
            let (l, a) = ((fim.x - inicio.x).abs().as_f32(), (fim.y - inicio.y).abs().as_f32());
            camada = camada.child(div().absolute().left(px(x0)).top(px(y0)).w(px(l)).h(px(a)).rounded(raio::de(4.)).border_2().border_color(cor).bg(cor.opacity(0.1)));
        }
        Some(camada.into_any_element())
    }

    /// A coluna das marcas, no lugar da dos passos enquanto você marca: o número, o que é, o seu
    /// comentário e tirar; embaixo, Cancelar e Enviar.
    fn coluna_das_marcas(&self, marcacao: &Marcacao, window: &Window, cx: &Context<Self>) -> AnyElement {
        let (quem, _) = quem_e(self.motor.read(cx), &self.dono);
        let itens: Vec<AnyElement> = marcacao
            .marcas
            .iter()
            .enumerate()
            .map(|(n, marca)| {
                let descricao: SharedString = if marca.area {
                    tr!("Área")
                } else if marca.info.texto.is_empty() {
                    format!("<{}>", marca.info.tag).into()
                } else {
                    format!("<{}> {}", marca.info.tag, crate::bots::uma_linha(&marca.info.texto, 40)).into()
                };
                v_flex()
                    .gap(esp::E4)
                    .py(esp::E8)
                    .child(
                        h_flex()
                            .gap(esp::E8)
                            .child(div().flex_none().size(r(18.)).rounded_full().bg(Cores::destaque()).flex().items_center().justify_center().text_size(r(10.5)).font_weight(FontWeight::BOLD).text_color(gpui_kit::white()).child(format!("{}", n + 1)))
                            .child(div().flex_1().min_w_0().truncate().text_size(r(12.5)).text_color(Cores::texto()).child(descricao))
                            .child(botao_icone(("tirar-marca", n), Lucide::X, tr!("Tirar a marca"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(m) = this.marcacao.as_mut()
                                    && n < m.marcas.len()
                                {
                                    m.marcas.remove(n);
                                }
                                cx.notify();
                            }))),
                    )
                    .child(div().rounded(raio::controle()).bg(Cores::caixa_preta()).px(esp::E8).child(Input::new(&marca.comentario).small().appearance(false)))
                    .into_any_element()
            })
            .collect();
        let vazio = marcacao.marcas.is_empty();
        v_flex()
            .flex_none()
            .w(r(280.))
            .h_full()
            .border_l_1()
            .border_color(Cores::linha())
            .child(h_flex().flex_none().h(r(36.)).px(esp::E12).child(div().flex_1().min_w_0().truncate().rotulo().text_color(Cores::tenue()).child(tr!("Marcas para {quem}", quem = quem))))
            .child(
                div()
                    .id("marcas-na-pagina")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(esp::E12)
                    .when(vazio, |d| d.child(div().pt(esp::E8).text_size(r(12.5)).line_height(r(19.)).text_color(Cores::tenue()).child(tr!("Clique num elemento da página para marcá-lo, ou arraste para marcar uma área. Esc sai."))))
                    .child(v_flex().children(itens)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .p(esp::E12)
                    .gap(esp::E8)
                    .justify_end()
                    .border_t_1()
                    .border_color(Cores::linha())
                    .child(botao_fantasma("cancelar-marcas", None, tr!("Cancelar"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, _, cx| this.parar_de_marcar(cx))))
                    .child(botao_primario("enviar-marcas", Some(Lucide::Send.into()), tr!("Enviar"), TamanhoBotao::Linha, window, cx).disabled(vazio).on_click(cx.listener(|this, _, _, cx| this.enviar_marcas(cx)))),
            )
            .into_any_element()
    }

    /// A faixa de quando você assumiu a página: o agente espera, e o Devolver a solta.
    fn faixa_do_controle(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let motor = self.motor.read(cx);
        if self.dono.is_empty() || self.marcacao.is_some() || !motor.pagina_com_voce(&self.dono) || motor.ajuda_no_navegador(&self.dono).is_some() {
            return None;
        }
        let (quem, _) = quem_e(motor, &self.dono);
        let (motor, dono) = (self.motor.clone(), self.dono.clone());
        Some(
            h_flex()
                .flex_none()
                .mx(esp::E12)
                .mb(esp::E8)
                .px(esp::E12)
                .py(esp::E8)
                .gap(esp::E8)
                .rounded(raio::controle())
                .bg(Cores::cartao_elevado())
                .child(div().flex_none().text_color(Cores::destaque_texto()).child(super::componentes::icone(Lucide::HandGrab, 16., window)))
                .child(div().flex_1().min_w_0().text_size(r(13.)).line_height(r(19.)).text_color(Cores::texto()).child(tr!("Você está mexendo nesta página. {quem} espera você devolver.", quem = quem)))
                .child(botao_primario("devolver-pagina", None, tr!("Devolver"), TamanhoBotao::Linha, window, cx).on_click(move |_, _, cx| motor.update(cx, |m, cx| m.assumir_pagina(&dono, false, cx))))
                .into_any_element(),
        )
    }

    /// Passa a mostrar a aba de `dono`. Sem página nela, o foco vai para o endereço; com página,
    /// para ela. A aba que você tinha assumido volta para o agente.
    pub(super) fn ver(&mut self, dono: String, window: &mut Window, cx: &mut Context<Self>) {
        if dono != self.dono {
            let antes = self.dono.clone();
            self.motor.update(cx, |m, cx| m.assumir_pagina(&antes, false, cx));
        }
        self.navegador.olhar(Some(&dono));
        self.dono = dono;
        self.vista = Vista::default();
        let estado = self.navegador.estado(&self.dono);
        let url = if tem_pagina(&estado) { estado.url.clone() } else { String::new() };
        self.endereco.update(cx, |campo, cx| campo.set_value(url, window, cx));
        let (nome, _) = quem_e(self.motor.read(cx), &self.dono);
        self.mensagem.update(cx, |c, cx| c.set_placeholder(tr!("Mensagem para {nome}", nome = nome), window, cx));
        if tem_pagina(&estado) {
            window.focus(&self.foco, cx);
        } else {
            let foco = self.endereco.read(cx).focus_handle(cx);
            window.focus(&foco, cx);
        }
        cx.notify();
    }

    /// Abre um endereço na aba à vista (o `VITRAL_TELA=navegador:<endereço>` da bancada).
    pub(super) fn abrir(&mut self, endereco: &str) {
        self.navegador.pedir(&self.dono, Pedido::Abrir(endereco.to_string()));
    }

    /// A página vai para a janela flutuante, e a conversa volta.
    fn flutuar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dono = self.dono.clone();
        let _ = self.janela.update(cx, |j, cx| {
            j.abrir_flutuante(dono, window, cx);
            j.fechar_navegador_cheio(window, cx);
        });
    }

    fn voltar_ao_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self.janela.update(cx, |j, cx| j.fechar_navegador_cheio(window, cx));
    }

    fn tecla(&mut self, evento: &KeyDownEvent, cx: &mut Context<Self>) {
        let tecla = &evento.keystroke;
        // Marcando, o teclado não vai para a página; o Esc sai.
        if self.marcacao.is_some() {
            if tecla.key == "escape" {
                self.parar_de_marcar(cx);
                cx.stop_propagation();
            }
            return;
        }
        let pedir = |pedido: Pedido| self.navegador.pedir(&self.dono, pedido);
        // Ctrl+A e Ctrl+V valem na página; o resto com Ctrl, Alt ou a tecla do sistema é atalho
        // do Vitral e passa adiante.
        if tecla.modifiers.control && !tecla.modifiers.alt && !tecla.modifiers.shift {
            match tecla.key.as_str() {
                "a" => pedir(Pedido::SelecionarTudo),
                "v" => match cx.read_from_clipboard().and_then(|item| item.text()) {
                    Some(texto) if !texto.is_empty() => pedir(Pedido::Texto(texto)),
                    _ => return,
                },
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if tecla.modifiers.control || tecla.modifiers.alt || tecla.modifiers.platform {
            return;
        }
        if let Some((nome, codigo)) = tecla_especial(&tecla.key) {
            // O Shift vai junto (Shift+Tab volta um campo).
            pedir(Pedido::Tecla { nome, codigo, modificadores: if tecla.modifiers.shift { 8 } else { 0 } });
            cx.stop_propagation();
            return;
        }
        let texto = tecla.key_char.clone().or_else(|| (tecla.key == "space").then(|| " ".to_string()));
        if let Some(texto) = texto.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
            pedir(Pedido::Texto(texto));
            cx.stop_propagation();
        }
    }

    /// As abas em cima: a de cada chat com página aberta (e a à vista, mesmo em branco), com o
    /// rosto do bot (ou o símbolo do chat) e o título da página.
    fn abas(&self, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let motor = self.motor.read(cx);
        let mut donos: Vec<String> = self.navegador.donos().into_iter().filter(|d| *d == self.dono || tem_pagina(&self.navegador.estado(d))).collect();
        if !donos.contains(&self.dono) {
            donos.insert(0, self.dono.clone());
        }
        donos
            .into_iter()
            .map(|dono| {
                let escolhida = dono == self.dono;
                let (nome, bot) = quem_e(motor, &dono);
                let estado = self.navegador.estado(&dono);
                let titulo: SharedString = if tem_pagina(&estado) { titulo_da_pagina(&estado).into() } else { nome.clone() };
                let para_ver = dono.clone();
                h_flex()
                    .id(SharedString::from(format!("aba-do-navegador-{dono}")))
                    .flex_none()
                    .max_w(r(240.))
                    .h(r(30.))
                    .px(esp::E8)
                    .gap(esp::E8)
                    .rounded(raio::controle())
                    .cursor_pointer()
                    .when(escolhida, |s| s.bg(Cores::cartao_elevado()))
                    .when(!escolhida, |s| s.hover(|s| s.bg(Cores::hover())))
                    .child(marca_do_dono(bot.as_ref(), &dono, 16., window))
                    .child(div().min_w_0().truncate().text_size(r(12.5)).font_weight(FontWeight::MEDIUM).text_color(if escolhida { Cores::forte() } else { Cores::tenue() }).child(titulo))
                    .on_click(cx.listener(move |this, _, window, cx| this.ver(para_ver.clone(), window, cx)))
                    .into_any_element()
            })
            .collect()
    }

    /// O que o agente faz agora na aba, flutuando no alto da página (some 20 s depois da ação).
    fn pilula_da_acao(&self, acao: &Acao, cx: &Context<Self>) -> Option<AnyElement> {
        if self.dono.is_empty() || (!acao.em_curso && crate::modelo::agora().saturating_sub(acao.quando) > 20) {
            return None;
        }
        let (quem, bot) = quem_e(self.motor.read(cx), &self.dono);
        let alvo = crate::bots::uma_linha(&acao.alvo, 60);
        let texto = match (acao.tipo, acao.em_curso) {
            (TipoDeAcao::Abrir, true) => tr!("{quem} está abrindo {alvo}", quem = quem, alvo = alvo),
            (TipoDeAcao::Abrir, false) => tr!("{quem} abriu {alvo}", quem = quem, alvo = alvo),
            (TipoDeAcao::Ler, true) => tr!("{quem} está lendo a página", quem = quem),
            (TipoDeAcao::Ler, false) => tr!("{quem} leu a página", quem = quem),
            (TipoDeAcao::Clicar, true) => tr!("{quem} está clicando em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Clicar, false) => tr!("{quem} clicou em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Digitar, true) => tr!("{quem} está escrevendo em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Digitar, false) => tr!("{quem} escreveu em “{alvo}”", quem = quem, alvo = alvo),
            (TipoDeAcao::Foto, _) => tr!("{quem} tirou uma foto da página", quem = quem),
        };
        Some(
            div()
                .absolute()
                .top(esp::E12)
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .id("acao-no-navegador")
                        .occlude()
                        .max_w(r(560.))
                        .h(r(32.))
                        .pl(esp::E8)
                        .pr(esp::E12)
                        .gap(esp::E8)
                        .rounded(raio::de(32.))
                        .bg(Cores::flutuante())
                        .border_1()
                        .border_color(Cores::linha())
                        .shadow_lg()
                        .children(bot.as_ref().map(|b| rosto(b, 20., if acao.em_curso { Olhar::Trabalhando } else { Olhar::Parado })))
                        .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(if acao.em_curso { Cores::destaque_texto() } else { Cores::tenue() }).child(texto)),
                )
                .into_any_element(),
        )
    }
}

impl TelaDoNavegador {
    fn cursor_do_agente(&self, caixa: [f32; 4], pagina: (u32, u32), window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        cursor_sobre_a_pagina(self.area.get(), self.base.get(), &self.dono, caixa, pagina, window, cx)
    }

    /// A lista de passos do agente dono da aba, à direita da página: o que ele fez nela, o mais
    /// novo em cima.
    fn coluna_de_passos(&self, estado: &Estado, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        if self.dono.is_empty() || estado.passos.is_empty() || !self.passos_abertos {
            return None;
        }
        let itens: Vec<AnyElement> = estado
            .passos
            .iter()
            .rev()
            .map(|passo| {
                h_flex()
                    .items_start()
                    .gap(esp::E8)
                    .py(esp::E6)
                    .child(div().flex_none().pt(r(2.)).text_color(if passo.em_curso { Cores::destaque_texto() } else { Cores::tenue() }).child(super::componentes::icone(icone_do_passo(passo.tipo), 14., window)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(r(12.5)).line_height(r(18.)).text_color(if passo.em_curso { Cores::destaque_texto() } else { Cores::texto() }).child(texto_do_passo(passo)))
                            .child(div().metadado().text_color(Cores::apagado()).child(ha_quanto(passo.quando))),
                    )
                    .into_any_element()
            })
            .collect();
        Some(
            v_flex()
                .flex_none()
                .w(r(248.))
                .h_full()
                .border_l_1()
                .border_color(Cores::linha())
                .child(
                    h_flex()
                        .flex_none()
                        .h(r(36.))
                        .pl(esp::E12)
                        .pr(esp::E4)
                        .child(div().flex_1().rotulo().text_color(Cores::tenue()).child(tr!("Passos")))
                        .child(botao_icone("fechar-passos", Lucide::X, tr!("Esconder os passos"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, _, cx| {
                            this.passos_abertos = false;
                            cx.notify();
                        }))),
                )
                .child(div().id("passos-do-agente").flex_1().min_h_0().overflow_y_scroll().px(esp::E12).child(v_flex().children(itens)))
                .into_any_element(),
        )
    }
}

impl Drop for TelaDoNavegador {
    fn drop(&mut self) {
        // Sem tela, nenhuma aba tira fotos (os agentes continuam podendo usá-las).
        self.navegador.olhar(None);
    }
}

impl Render for TelaDoNavegador {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let estado = self.navegador.estado(&self.dono);
        let pedir = |pedido: fn() -> Pedido| {
            let (navegador, dono) = (self.navegador.clone(), self.dono.clone());
            move |_: &ClickEvent, _: &mut Window, _: &mut App| navegador.pedir(&dono, pedido())
        };
        let (_, bot) = quem_e(self.motor.read(cx), &self.dono);
        let com_voce = !self.dono.is_empty() && self.motor.read(cx).pagina_com_voce(&self.dono);
        // Em cima, como no OpenBot: as abas e o "Voltar ao chat".
        let topo = h_flex()
            .flex_none()
            .h(r(44.))
            .px(esp::E8)
            .gap(esp::E8)
            .child(h_flex().id("abas-do-navegador").flex_1().min_w_0().gap(esp::E4).overflow_x_scroll().children(self.abas(window, cx)))
            .child(
                botao_icone("flutuar-pagina", Lucide::PictureInPicture2, tr!("Deixar flutuando"), TamanhoBotao::Controle, window, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.flutuar(window, cx))),
            )
            .child(
                botao_fantasma("voltar-ao-chat", Some(Lucide::ArrowLeft.into()), tr!("Voltar ao chat"), TamanhoBotao::Controle, window, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.voltar_ao_chat(window, cx))),
            );
        let barra = h_flex()
            .flex_none()
            .h(r(40.))
            .px(esp::E8)
            .gap(esp::E4)
            .child(botao_icone("navegador-voltar", Lucide::ChevronLeft, tr!("Voltar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Voltar)))
            .child(botao_icone("navegador-avancar", Lucide::ChevronRight, tr!("Avançar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Avancar)))
            .child(botao_icone("navegador-recarregar", Lucide::RotateCcw, tr!("Recarregar"), TamanhoBotao::Linha, window, cx).on_click(pedir(|| Pedido::Recarregar)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h(r(30.))
                    .gap(esp::E6)
                    .pl(esp::E8)
                    .rounded(raio::de(30.))
                    .bg(Cores::caixa_preta())
                    // O rosto do bot dono da aba, dentro do endereço: a página é dele.
                    .children(bot.as_ref().map(|b| rosto(b, 18., Olhar::Parado).into_any_element()))
                    .child(div().flex_none().text_color(Cores::tenue()).child(super::componentes::icone(if estado.url.starts_with("https://") { Lucide::LockKeyholeOpen } else { Lucide::Compass }, 13., window)))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.endereco).small().appearance(false))),
            )
            .children(estado.carregando.then(|| div().flex_none().px(esp::E8).metadado().text_color(Cores::tenue()).child(tr!("Abrindo…"))))
            // Marcar: o que o agente deve mudar na página (some enquanto você marca).
            .when(!self.dono.is_empty() && self.marcacao.is_none() && estado.foto.is_some(), |barra| {
                barra.child(
                    botao_fantasma("marcar-na-pagina", Some(Lucide::SquareDashedMousePointer.into()), tr!("Marcar"), TamanhoBotao::Linha, window, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.marcar(window, cx))),
                )
            })
            // Assumir: você mexe na página, e o agente espera (some com ela já assumida).
            .when(!self.dono.is_empty() && !com_voce, |barra| {
                let (motor, dono) = (self.motor.clone(), self.dono.clone());
                barra.child(
                    botao_fantasma("assumir-pagina", Some(Lucide::HandGrab.into()), tr!("Assumir"), TamanhoBotao::Linha, window, cx)
                        .on_click(move |_, _, cx| motor.update(cx, |m, cx| m.assumir_pagina(&dono, true, cx))),
                )
            });
        let aviso = |texto: SharedString, erro: bool| {
            v_flex().absolute().inset_0().items_center().justify_center().p(esp::E24).child(div().max_w(r(460.)).text_center().text_size(r(13.)).line_height(r(20.)).text_color(if erro { Cores::vermelho() } else { Cores::tenue() }).child(texto))
        };
        // O erro de uma ação (um endereço que não abre) fica numa linha em cima da página que já
        // estava aberta; sem página ainda, no meio.
        let linha_de_erro = estado.foto.as_ref().and(estado.erro.clone()).map(|erro| div().flex_none().px(esp::E16).pb(esp::E6).metadado().text_color(Cores::vermelho()).child(erro));
        let aviso_no_meio = match (&estado.foto, &estado.erro) {
            (None, Some(erro)) => Some(aviso(erro.clone().into(), true)),
            // A primeira página leva alguns segundos (o navegador sobe junto): a tela diz que está
            // abrindo, em vez de continuar pedindo um endereço.
            (None, None) if estado.carregando => Some(aviso(tr!("Abrindo a página…"), false)),
            (None, None) if self.dono.is_empty() => Some(aviso(tr!("Escreva um endereço acima. Os chats e os bots também abrem páginas aqui."), false)),
            (None, None) => Some(aviso(tr!("Esta é a aba deste chat: peça para ele abrir uma página ou escreva o endereço acima."), false)),
            _ => None,
        };
        // A página no espaço todo: a aba passa a ter o tamanho dele (uma vez por tamanho novo) e,
        // até a foto nova chegar, a de antes aparece inteira, sem deformar.
        let pintura = {
            // Marcando, a página fica parada na foto de quando começou.
            // E o tamanho dela não muda (a coluna das marcas estreita o espaço): o que a página diz
            // estar debaixo do mouse tem de bater com a foto parada.
            let marcando = self.marcacao.is_some();
            let foto = self.marcacao.as_ref().map(|m| m.foto.clone()).or_else(|| estado.foto.clone());
            let (area, base, navegador, dono, pedido) = (self.area.clone(), self.base.clone(), self.navegador.clone(), self.dono.clone(), self.tamanho_pedido.clone());
            canvas(
                |_, _, _| {},
                move |limites, _, window, cx| {
                    base.set(limites.origin);
                    let (largura, altura) = (limites.size.width.as_f32().round() as u32, limites.size.height.as_f32().round() as u32);
                    if !marcando && largura >= 320 && altura >= 240 && foto.as_ref().map(|f| f.pagina) != Some((largura, altura)) {
                        let mut ultimo = pedido.borrow_mut();
                        if *ultimo != (dono.clone(), largura, altura) {
                            navegador.pedir(&dono, Pedido::Tamanho { largura, altura });
                            *ultimo = (dono.clone(), largura, altura);
                        }
                    }
                    let Some(foto) = &foto else {
                        area.set(Bounds::default());
                        return;
                    };
                    let (pagina_l, pagina_a) = (foto.pagina.0.max(1) as f32, foto.pagina.1.max(1) as f32);
                    let escala = (limites.size.width.as_f32() / pagina_l).min(limites.size.height.as_f32() / pagina_a);
                    let tamanho = size(px(pagina_l * escala), px(pagina_a * escala));
                    let onde = Bounds { origin: point(limites.origin.x + (limites.size.width - tamanho.width) / 2., limites.origin.y), size: tamanho };
                    area.set(onde);
                    // A cópia da foto para o atlas só acontece quando a versão muda, e a versão
                    // só muda quando a página muda.
                    metal::pintar_imagem_guardada(onde, (foto.largura, foto.altura, 0x0b07), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                },
            )
            .absolute()
            .inset_0()
        };
        let pagina = div()
            .id("pagina-do-navegador")
            .absolute()
            .inset_0()
            .track_focus(&self.foco)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, evento: &MouseDownEvent, window, cx| {
                    window.focus(&this.foco, cx);
                    if let Some(marcacao) = this.marcacao.as_mut() {
                        marcacao.arrasto = Some((evento.position, evento.position));
                        return;
                    }
                    let tamanho = this.navegador.estado(&this.dono).foto.map(|f| f.pagina);
                    if let Some((x, y)) = tamanho.and_then(|t| ponto_da_pagina(this.area.get(), evento.position, t)) {
                        this.navegador.pedir(&this.dono, Pedido::Clique { x, y });
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, evento: &MouseMoveEvent, _, cx| this.mouse_ao_marcar(evento.position, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, evento: &MouseUpEvent, _, cx| this.soltar_ao_marcar(evento.position, cx)))
            .on_scroll(cx.listener(|this, evento: &ScrollEvent, window, _| {
                if this.marcacao.is_some() {
                    return;
                }
                let dy = -evento.delta.pixel_delta(window.line_height()).y.as_f32();
                let tamanho = this.navegador.estado(&this.dono).foto.map(|f| f.pagina);
                if let Some((x, y)) = tamanho.and_then(|t| ponto_da_pagina(this.area.get(), evento.position, t)) {
                    this.navegador.pedir(&this.dono, Pedido::Rolar { x, y, dy });
                }
            }))
            .on_key_down(cx.listener(|this, evento: &KeyDownEvent, _, cx| this.tecla(evento, cx)))
            .child(pintura)
            .children(aviso_no_meio);
        // A caixa de falar com o agente dono da aba, flutuando embaixo da página (a doca do OpenBot),
        // com a última resposta dele em cima (fecha no X) e o rosto trabalhando enquanto ele roda.
        let rodando = !self.dono.is_empty() && self.motor.read(cx).execucao(&self.dono).rodando();
        let resposta = ultima_resposta(self.motor.read(cx), &self.dono).filter(|(em, _)| *em != self.resposta_fechada && crate::modelo::agora().saturating_sub(*em) < 30 * 60);
        let cartao_da_resposta = resposta.map(|(em, texto)| {
            let (quem, _) = quem_e(self.motor.read(cx), &self.dono);
            h_flex()
                .id("resposta-na-doca")
                .occlude()
                .w_full()
                .max_w(r(560.))
                .mx(esp::E16)
                .mb(esp::E8)
                .pl(esp::E12)
                .pr(esp::E4)
                .py(esp::E8)
                .gap(esp::E8)
                .items_start()
                .rounded(raio::cartao())
                .bg(Cores::flutuante())
                .border_1()
                .border_color(Cores::linha())
                .shadow_lg()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(esp::E2)
                        .child(div().metadado().text_color(Cores::tenue()).child(tr!("{quem} respondeu", quem = quem)))
                        .child(div().text_size(r(13.)).line_height(r(19.)).text_color(Cores::texto()).line_clamp(4).child(crate::bots::uma_linha(&texto, 600))),
                )
                .child(
                    v_flex()
                        .flex_none()
                        .child(botao_icone("fechar-resposta-na-doca", Lucide::X, tr!("Fechar"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                            this.resposta_fechada = em;
                            cx.notify();
                        })))
                        .child(botao_icone("resposta-no-chat", Lucide::MessageCircle, tr!("Ver no chat"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, window, cx| this.voltar_ao_chat(window, cx)))),
                )
        });
        let caixa = (!self.dono.is_empty()).then(|| {
            v_flex().absolute().bottom(esp::E16).left_0().right_0().items_center().children(cartao_da_resposta).child(
                h_flex()
                    .id("doca-do-navegador")
                    .occlude()
                    .w_full()
                    .max_w(r(560.))
                    .mx(esp::E16)
                    .h(r(44.))
                    .pl(esp::E12)
                    .pr(esp::E6)
                    .gap(esp::E8)
                    .rounded(raio::de(44.))
                    .bg(Cores::flutuante())
                    .border_1()
                    .border_color(Cores::linha())
                    .shadow_lg()
                    .children(bot.as_ref().map(|b| rosto(b, 22., if rodando { Olhar::Trabalhando } else { Olhar::Parado })))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.mensagem).appearance(false)))
                    .when(rodando, |d| d.child(div().flex_none().pr(esp::E8).metadado().text_color(Cores::destaque_texto()).child(tr!("trabalhando…")))),
            )
        });
        let acao = estado.acao.as_ref().and_then(|a| self.pilula_da_acao(a, cx));
        let marcando = self.marcacao.is_some();
        let cursor = match &self.marcacao {
            Some(marcacao) => self.camada_das_marcas(marcacao),
            None => estado.acao.as_ref().and_then(alvo_a_mostrar).zip(estado.foto.as_ref()).and_then(|(caixa, foto)| self.cursor_do_agente(caixa, foto.pagina, window, cx)),
        };
        let passos = match &self.marcacao {
            Some(marcacao) => Some(self.coluna_das_marcas(marcacao, window, cx)),
            None => self.coluna_de_passos(&estado, window, cx),
        };
        let (acao, caixa) = if marcando { (None, None) } else { (acao, caixa) };
        v_flex()
            .size_full()
            .child(topo)
            .child(barra)
            .children(self.faixa_da_ajuda(window, cx))
            .children(self.faixa_do_controle(window, cx))
            .children(linha_de_erro)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(Cores::preto())
                            .child(pagina)
                            .children(cursor)
                            // Com a página assumida, uma moldura diz que o controle é seu.
                            .when(com_voce, |d| d.child(div().absolute().inset_0().border_2().border_color(Cores::destaque())))
                            .children(acao)
                            .children(caixa),
                    )
                    .children(passos),
            )
    }
}

impl Janela {
    /// O Ctrl+Shift+B, a bússola dos Bots e a aba Navegador: com o navegador na janela inteira,
    /// volta ao chat; com as páginas já à vista na direita, abre a do chat na janela inteira;
    /// senão, mostra as páginas na direita.
    pub(super) fn abrir_navegador(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.navegador.is_some() {
            self.fechar_navegador_cheio(window, cx);
            return;
        }
        let a_vista = self.navegador_no_painel
            && self.aba_direita == super::abas_direita::AbaDireita::Navegador
            && (self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita));
        if a_vista {
            let dono = self.chat_ao_lado_do_navegador(cx).unwrap_or_default();
            self.abrir_navegador_cheio(dono, window, cx);
            return;
        }
        self.mostrar_paginas(window, cx);
    }

    /// A aba Navegador do painel da direita, com as páginas abertas.
    pub(super) fn mostrar_paginas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navegador_no_painel = true;
        self.aba_direita = super::abas_direita::AbaDireita::Navegador;
        if !(self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita)) {
            self.mostrar_direita(window, cx);
        }
        cx.notify();
    }

    /// O navegador na janela inteira, na aba de `dono` (o id de um chat; "" é a sua). O Chromium
    /// sobe junto, se ainda não subiu.
    pub(super) fn abrir_navegador_cheio(&mut self, dono: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        match self.navegador.clone() {
            Some(tela) => tela.update(cx, |t, cx| {
                if t.dono != dono {
                    t.ver(dono, window, cx);
                }
            }),
            None => {
                let janela = cx.entity().downgrade();
                self.navegador = Some(cx.new(|cx| TelaDoNavegador::new(motor, janela, dono, window, cx)));
            }
        }
        cx.notify();
    }

    /// O "Voltar ao chat": o navegador sai da janela inteira e a conversa volta. A página que
    /// você tinha assumido volta para o agente.
    ///
    /// Não lê a tela: o "Voltar ao chat" e o "Deixar flutuando" chamam daqui de dentro dela, e
    /// ler a tela no meio da atualização dela derrubava o app (02/12/2026). Só se assume página
    /// pela tela cheia, então fechar devolve todas.
    pub(super) fn fechar_navegador_cheio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navegador = None;
        if let Some(motor) = self.motor.clone() {
            motor.update(cx, |m, cx| m.devolver_paginas(cx));
        }
        self.focar_composer(window, cx);
        cx.notify();
    }

    /// Fecha o navegador: a aba dele sai da direita, que volta para "Este chat".
    pub(super) fn fechar_navegador(&mut self, cx: &mut Context<Self>) {
        if let Some(motor) = self.motor.clone() {
            motor.update(cx, |m, cx| m.devolver_paginas(cx));
        }
        (self.navegador, self.navegador_no_painel) = (None, false);
        if self.aba_direita == super::abas_direita::AbaDireita::Navegador {
            self.aba_direita = super::abas_direita::AbaDireita::Chat;
        }
        cx.notify();
    }

    /// As miniaturas do painel da direita ao vivo: diz ao navegador quais abas estão à vista nele
    /// (elas mandam um vídeo menor) e refaz o painel quando o vídeo de alguma mudou.
    pub(super) fn acompanhar_miniaturas(&mut self, cx: &mut Context<Self>) {
        let Some(motor) = self.motor.clone() else {
            return;
        };
        let Some(navegador) = motor.read(cx).navegador_aberto() else {
            return;
        };
        // A página de um chat abriu ou fechou (a aba parada fecha sozinha em 15 min, sem avisar
        // ninguém): os cartões dos painéis e a janela se refazem (revisão do Codex, 04/12/2026: a
        // bússola da caixa ficava à vista depois de a aba fechar, e o clique abria uma vazia).
        let com_pagina = navegador.donos_com_pagina();
        if com_pagina != self.paginas_abertas {
            self.paginas_abertas = com_pagina;
            for painel in &self.paineis {
                painel.cartao.update(cx, |_, cx| cx.notify());
            }
            cx.notify();
        }
        let visivel = self.navegador.is_none()
            && self.navegador_no_painel
            && self.aba_visivel(motor.read(cx)) == super::abas_direita::AbaDireita::Navegador
            && (self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita));
        let mut donos: Vec<String> = if visivel { navegador.donos() } else { Vec::new() };
        let marca = donos.iter().map(|d| navegador.versao_da_foto(d)).fold(0u64, u64::wrapping_add);
        // Com o time à vista, as páginas dos bots também (a faixa "Navegando agora").
        let do_time: Vec<String> = if self.time.is_some() && self.navegador.is_none() { bots_com_pagina(motor.read(cx)).into_iter().map(|(d, _)| d).collect() } else { Vec::new() };
        let marca_do_time = do_time.iter().map(|d| navegador.versao_da_foto(d)).fold(0u64, u64::wrapping_add);
        if marca_do_time != self.marca_do_time {
            self.marca_do_time = marca_do_time;
            if let Some(time) = self.time.clone() {
                time.update(cx, |_, cx| cx.notify());
            }
        }
        donos.extend(do_time.into_iter().filter(|d| !donos.contains(d)).collect::<Vec<_>>());
        // A aba da janela flutuante também manda vídeo (o painel não se refaz por ela).
        let flutuante = self.aba_flutuante(cx);
        donos.extend(flutuante.filter(|d| !donos.contains(d)));
        navegador.miniaturas(donos);
        if marca != self.marca_das_miniaturas {
            self.marca_das_miniaturas = marca;
            self.vista_da_direita.update(cx, |_, cx| cx.notify());
        }
    }

    /// O chat cuja aba vem primeiro: o da conversa à vista; com o time no lugar das conversas, o
    /// do bot que mexeu numa página por último (02/12/2026: a bússola dos Bots abria a sua aba);
    /// com as Ideias, nenhum.
    pub(super) fn chat_ao_lado_do_navegador(&self, cx: &App) -> Option<String> {
        if self.quadro.is_some() {
            return None;
        }
        if self.time.is_some() {
            let motor = self.motor.as_ref()?.read(cx);
            let navegador = motor.navegador_aberto()?;
            return navegador
                .donos()
                .into_iter()
                .filter(|d| motor.chat(d).is_some_and(|c| motor.bot_do_chat(c).is_some()))
                .map(|d| {
                    let estado = navegador.estado(&d);
                    (estado.acao.as_ref().map_or(0, |a| a.quando), tem_pagina(&estado), d)
                })
                .filter(|(_, pagina, _)| *pagina)
                .max_by_key(|(quando, _, _)| *quando)
                .map(|(_, _, d)| d);
        }
        self.selecionado.clone()
    }

    /// O navegador na janela inteira, por cima de tudo.
    pub(super) fn navegador_por_cima(&self) -> Option<AnyElement> {
        let tela = self.navegador.clone()?;
        Some(div().id("navegador-por-cima").absolute().inset_0().occlude().bg(Cores::cartao_opaco()).child(tela).into_any_element())
    }

    /// A aba Navegador da direita (como o painel do navegador do OpenBot): as páginas abertas em
    /// miniatura, a do chat à vista primeiro. Um clique abre a página na janela inteira.
    pub(super) fn painel_do_navegador(&mut self, motor: &Entity<Motor>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let cabecalho = self.barra_de_abas(motor.read(cx), super::abas_direita::AbaDireita::Navegador, false, "arrastar-navegador", window, cx);
        let m = motor.read(cx);
        let ao_lado = self.chat_ao_lado_do_navegador(cx);
        let mut paginas: Vec<(String, Estado)> = m
            .navegador_aberto()
            .map(|n| n.donos().into_iter().map(|d| { let e = n.estado(&d); (d, e) }).filter(|(_, e)| tem_pagina(e)).collect())
            .unwrap_or_default();
        paginas.sort_by_key(|(d, _)| Some(d) != ao_lado.as_ref());
        let primeira = paginas.first().map(|(d, _)| d.clone());
        let cartoes: Vec<AnyElement> = paginas
            .into_iter()
            .enumerate()
            .map(|(i, (dono, estado))| {
                let (nome, bot) = quem_e(m, &dono);
                let miniatura = match estado.foto.clone() {
                    Some(foto) => miniatura(foto, chave_da_miniatura(&dono)),
                    None => div().w_full().aspect_ratio(1.6).flex().items_center().justify_center().text_color(Cores::apagado()).child(super::componentes::icone(Lucide::Compass, 24., window)).into_any_element(),
                };
                let embaixo: SharedString = match estado.acao.as_ref().filter(|a| a.em_curso) {
                    Some(acao) => acao_curta(acao),
                    None => format!("{nome} · {}", crate::navegador::site_do_endereco(&estado.url).unwrap_or_default()).into(),
                };
                let em_curso = estado.acao.as_ref().is_some_and(|a| a.em_curso);
                let para_ver = dono.clone();
                v_flex()
                    .id(("pagina-no-painel", i))
                    .w_full()
                    .p(esp::E8)
                    .gap(esp::E8)
                    .rounded(raio::cartao())
                    .cursor_pointer()
                    .hover(|d| d.bg(Cores::hover()))
                    .child(div().w_full().rounded(raio::controle()).overflow_hidden().border_1().border_color(Cores::borda()).bg(Cores::preto()).child(miniatura))
                    .child(
                        h_flex()
                            .gap(esp::E8)
                            .child(marca_do_dono(bot.as_ref(), &dono, 20., window))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().min_w_0().truncate().rotulo().text_color(Cores::forte()).child(titulo_da_pagina(&estado)))
                                    .child(div().min_w_0().truncate().metadado().text_color(if em_curso { Cores::destaque_texto() } else { Cores::tenue() }).child(embaixo)),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if para_ver.is_empty() {
                            this.abrir_navegador_cheio(String::new(), window, cx);
                        } else {
                            this.ver_pagina_do_chat(&para_ver.clone(), window, cx);
                        }
                    }))
                    .into_any_element()
            })
            .collect();
        let dono_novo = ao_lado.clone().unwrap_or_default();
        let para_flutuar = primeira.clone();
        let acoes = h_flex()
            .flex_none()
            .px(esp::E16)
            .pt(esp::E8)
            .gap(esp::E4)
            .child(div().flex_1().rotulo().text_color(Cores::tenue()).child(tr!("Páginas abertas")))
            .when_some(para_flutuar, |linha, dono| {
                linha.child(botao_icone("flutuar-do-painel", Lucide::PictureInPicture2, tr!("Deixar flutuando"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| this.abrir_flutuante(dono.clone(), window, cx))))
            })
            .child(botao_icone("abrir-navegador-cheio", Lucide::Maximize, tr!("Abrir o navegador (Ctrl+Shift+B)"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| this.abrir_navegador_cheio(dono_novo.clone(), window, cx))))
            .child(botao_icone("fechar-navegador", Lucide::X, tr!("Fechar o navegador"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(|this, _, _, cx| this.fechar_navegador(cx))));
        let corpo = if cartoes.is_empty() {
            let dono_vazio = ao_lado.unwrap_or_default();
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(esp::E12)
                .p(esp::E24)
                .child(div().text_color(Cores::apagado()).child(super::componentes::icone(Lucide::Compass, 28., window)))
                .child(div().rotulo().text_color(Cores::forte()).child(tr!("Nenhuma página aberta")))
                .child(div().max_w(r(280.)).text_center().metadado().text_color(Cores::tenue()).child(tr!("Peça a um chat para abrir uma página, ou abra uma você.")))
                .child(botao_fantasma("abrir-uma-pagina", Some(Lucide::Compass.into()), tr!("Abrir o navegador"), TamanhoBotao::Controle, window, cx).on_click(cx.listener(move |this, _, window, cx| this.abrir_navegador_cheio(dono_vazio.clone(), window, cx))))
                .into_any_element()
        } else {
            div().id("paginas-do-navegador").flex_1().min_h_0().overflow_y_scroll().child(v_flex().px(esp::E8).py(esp::E8).gap(esp::E4).children(cartoes)).into_any_element()
        };
        v_flex().size_full().child(cabecalho).child(acoes).child(corpo).into_any_element()
    }

    /// A faixa em cima da caixa de um chat que abriu uma página no navegador (estudo do OpenBot,
    /// 30/11/2026: lá a conversa avisa "abriu tal página", com Abrir e Ocultar): a miniatura da
    /// página, o título, o que o agente faz nela agora, e o Ver, que abre o navegador na aba dele.
    pub(super) fn faixa_do_navegador(&self, motor: &Motor, chat: &str, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        // Com as páginas já à vista na direita, a faixa não repete.
        if self.navegador_no_painel && self.aba_visivel(motor) == super::abas_direita::AbaDireita::Navegador && (self.direita_visivel() || self.gaveta == Some(super::Gaveta::Direita)) {
            return None;
        }
        let navegador = motor.navegador_aberto()?;
        if !navegador.donos().iter().any(|d| d == chat) {
            return None;
        }
        let estado = navegador.estado(chat);
        if estado.url.is_empty() || estado.url == "about:blank" {
            return None;
        }
        let chave = format!("{chat}|{}", estado.url);
        if self.faixas_do_navegador_fechadas.contains(&chave) {
            return None;
        }
        let titulo = if estado.titulo.trim().is_empty() { crate::navegador::site_do_endereco(&estado.url).unwrap_or_else(|| estado.url.clone()) } else { estado.titulo.clone() };
        let agora: Option<SharedString> = estado.acao.as_ref().filter(|a| a.em_curso).map(|a| match a.tipo {
            TipoDeAcao::Abrir => tr!("abrindo a página…"),
            TipoDeAcao::Ler => tr!("lendo a página…"),
            TipoDeAcao::Clicar => tr!("clicando em “{alvo}”…", alvo = crate::bots::uma_linha(&a.alvo, 40)),
            TipoDeAcao::Digitar => tr!("escrevendo em “{alvo}”…", alvo = crate::bots::uma_linha(&a.alvo, 40)),
            TipoDeAcao::Foto => tr!("tirando uma foto…"),
        });
        let miniatura = estado.foto.clone().map(|foto| {
            canvas(
                |_, _, _| {},
                move |limites, _, window, cx| {
                    metal::pintar_imagem_guardada(limites, (foto.largura, foto.altura, 0x0b08), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                },
            )
            .flex_none()
            .w(r(48.))
            .h(r(30.))
            .rounded(raio::de(12.))
        });
        let (para_ver, para_flutuar, para_fechar) = (chat.to_string(), chat.to_string(), chave);
        Some(
            h_flex()
                .flex_none()
                .mx(esp::E16)
                .mb(esp::E6)
                .px(esp::E8)
                .py(esp::E6)
                .gap(esp::E8)
                .rounded(raio::cartao())
                .bg(Cores::cartao_elevado())
                .children(miniatura)
                .children(estado.foto.is_none().then(|| div().flex_none().text_color(Cores::tenue()).child(super::componentes::icone(Lucide::Compass, 16., window))))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().min_w_0().truncate().text_size(r(12.5)).text_color(Cores::texto()).child(tr!("{titulo} aberta no navegador", titulo = titulo)))
                        .children(agora.map(|a| div().min_w_0().truncate().text_size(r(12.)).text_color(Cores::destaque_texto()).child(a))),
                )
                .child(botao_fantasma("ver-pagina-do-chat", Some(Lucide::Compass.into()), tr!("Ver"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| this.ver_pagina_do_chat(&para_ver.clone(), window, cx))))
                .child(botao_icone("flutuar-pagina-do-chat", Lucide::PictureInPicture2, tr!("Deixar flutuando"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, window, cx| this.abrir_flutuante(para_flutuar.clone(), window, cx))))
                .child(botao_icone("fechar-faixa-do-navegador", Lucide::X, tr!("Ocultar"), TamanhoBotao::Linha, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                    this.faixas_do_navegador_fechadas.insert(para_fechar.clone());
                    cx.notify();
                })))
                .into_any_element(),
        )
    }

    /// Abre a página de um chat no navegador da janela inteira (o Ver da faixa, uma miniatura, ou
    /// um chat que pede para você assumir a página: `navegador_pedir_ajuda`). A conversa dele fica
    /// selecionada embaixo, para o "Voltar ao chat" cair nela.
    pub(super) fn ver_pagina_do_chat(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecionado.as_deref() != Some(chat) {
            self.selecionar(Some(chat.to_string()), window, cx);
        }
        self.abrir_navegador_cheio(chat.to_string(), window, cx);
    }
}

/// As abas dos bots que têm página aberta, a que mexeu por último primeiro.
pub(super) fn bots_com_pagina(motor: &Motor) -> Vec<(String, Estado)> {
    let Some(navegador) = motor.navegador_aberto() else {
        return Vec::new();
    };
    let mut abas: Vec<(String, Estado)> = navegador
        .donos()
        .into_iter()
        .filter(|d| motor.chat(d).is_some_and(|c| motor.bot_do_chat(c).is_some()))
        .map(|d| {
            let estado = navegador.estado(&d);
            (d, estado)
        })
        .filter(|(_, e)| tem_pagina(e))
        .collect();
    abas.sort_by_key(|(_, e)| std::cmp::Reverse(e.acao.as_ref().map_or(0, |a| a.quando)));
    abas
}

/// A faixa dos bots navegando, em cima da tela do time (02/12/2026): a página de cada um ao vivo,
/// com o rosto e o que ele faz nela; o clique abre a página na tela cheia, com a caixa de pedir
/// ao bot embaixo.
pub(super) fn faixa_dos_bots_navegando(motor: &Motor, janela: WeakEntity<Janela>, window: &Window) -> Option<AnyElement> {
    let abas = bots_com_pagina(motor);
    if abas.is_empty() {
        return None;
    }
    let cartoes: Vec<AnyElement> = abas
        .into_iter()
        .enumerate()
        .map(|(i, (dono, estado))| {
            let (nome, bot) = quem_e(motor, &dono);
            let em_curso = estado.acao.as_ref().filter(|a| a.em_curso);
            let linha: SharedString = em_curso.map(acao_curta).unwrap_or_else(|| titulo_da_pagina(&estado).into());
            let quadro = match estado.foto.clone() {
                Some(foto) => miniatura(foto, chave_da_miniatura(&dono) ^ 0x0200_0000),
                None => div().w_full().aspect_ratio(1.6).into_any_element(),
            };
            let janela = janela.clone();
            v_flex()
                .id(("bot-navegando", i))
                .flex_none()
                .w(r(176.))
                .p(esp::E6)
                .gap(esp::E6)
                .rounded(raio::cartao())
                .cursor_pointer()
                .hover(|d| d.bg(Cores::hover()))
                .child(div().w_full().rounded(raio::controle()).overflow_hidden().border_1().border_color(Cores::borda()).bg(Cores::preto()).child(quadro))
                .child(
                    h_flex()
                        .gap(esp::E6)
                        .children(bot.as_ref().map(|b| rosto(b, 18., if em_curso.is_some() { Olhar::Trabalhando } else { Olhar::Parado })))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().min_w_0().truncate().text_size(r(12.)).font_weight(FontWeight::MEDIUM).text_color(Cores::forte()).child(nome))
                                .child(div().min_w_0().truncate().text_size(r(11.5)).text_color(if em_curso.is_some() { Cores::destaque_texto() } else { Cores::tenue() }).child(linha)),
                        ),
                )
                .on_click(move |_, window, cx| {
                    let _ = janela.update(cx, |j, cx| j.ver_pagina_do_chat(&dono, window, cx));
                })
                .into_any_element()
        })
        .collect();
    Some(
        v_flex()
            .flex_none()
            .px(esp::E16)
            .pt(esp::E12)
            .gap(esp::E4)
            .child(h_flex().gap(esp::E6).text_color(Cores::tenue()).child(super::componentes::icone(Lucide::Compass, 14., window)).child(div().rotulo().child(tr!("Navegando agora"))))
            .child(h_flex().id("bots-navegando").gap(esp::E8).overflow_x_scroll().children(cartoes))
            .into_any_element(),
    )
}

/// A miniatura de uma página: a foto na largura do cartão, na proporção da página.
fn miniatura(foto: Foto, chave: u32) -> AnyElement {
    let proporcao = foto.pagina.0 as f32 / foto.pagina.1.max(1) as f32;
    div()
        .w_full()
        .aspect_ratio(proporcao)
        .child(
            canvas(
                |_, _, _| {},
                move |limites, _, window, cx| {
                    metal::pintar_imagem_guardada(limites, (foto.largura, foto.altura, chave), (foto.versao, None, 0), window, cx, || foto.bgra.as_ref().clone());
                },
            )
            .size_full(),
        )
        .into_any_element()
}

#[cfg(test)]
mod testes {
    use super::{ponto_da_pagina, tecla_especial};
    use crate::navegador::{ALTURA, LARGURA};
    const PAGINA: (u32, u32) = (LARGURA, ALTURA);
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn o_clique_na_foto_vai_ao_ponto_certo_da_pagina() {
        // A foto pintada pela metade do tamanho, a partir de (100, 50).
        let area = Bounds { origin: point(px(100.), px(50.)), size: size(px(640.), px(400.)) };
        assert_eq!(ponto_da_pagina(area, point(px(100.), px(50.)), PAGINA), Some((0., 0.)));
        assert_eq!(ponto_da_pagina(area, point(px(420.), px(250.)), PAGINA), Some((LARGURA as f32 / 2., ALTURA as f32 / 2.)));
        // Fora da foto (a faixa ao lado dela) não é clique na página.
        assert_eq!(ponto_da_pagina(area, point(px(90.), px(60.)), PAGINA), None);
        assert_eq!(ponto_da_pagina(area, point(px(300.), px(500.)), PAGINA), None);
        assert_eq!(ponto_da_pagina(Bounds::default(), point(px(0.), px(0.)), PAGINA), None);
        assert_eq!(tecla_especial("enter"), Some(("Enter", 13)));
        assert_eq!(tecla_especial("a"), None);
    }
}
