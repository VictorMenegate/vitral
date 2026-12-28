//! Uso dos planos no pé do trilho: um botão por serviço (Claude e Codex), o disco da marca com o
//! anel da janela de 5 h por fora e o da semana por dentro. O clique abre o popover com os
//! detalhes; no do Claude também se escolhe a conta padrão, entra com outra ou desconecta uma.
//! Cada botão só aparece com a conta daquele serviço conectada (`aneis_a_mostrar`): o do Claude
//! com uma conta com login guardado e não perdido (`Motor::claude_conectado`), o do Codex com o
//! `auth.json` dele e uso lido. Sem conta, o "Entrar" e o "Instalar o Codex…" seguem no menu do
//! logo, e a fileira do painel da direita não guarda lugar para anel nenhum.

use gpui_kit::component::{
    Icon, Selectable, StyledExt as _, h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    popover::PopoverState,
    tooltip::{ManagedTooltipExt as _, Tooltip},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    Janela,
    componentes::{
        Alerta, Anel, AnelDeUso, CabecalhoDeSecao, CabecalhoPopover, CartaoDeLista, CorpoPopover, EstadoVazio, GRUPO_DO_CARTAO,
        LarguraPopover, Marca, Selo, Simbolo, TamanhoBotao, Tom, botao_fantasma, botao_icone, botao_primario,
        cor_da_faixa, icone, popover, resumo_uso,
    },
    escolha_de_conta::{self, Alvo},
    painel_contas::{confirmar_desconectar, limite_atingido},
};
use crate::{
    agente_gemini::{GrupoDoGemini, UsoGemini},
    codex::Codex,
    contas::{self, Conta, Creditos, Parada, Plano, previsao::Previsao},
    modelo::{agora, com_maiuscula},
    motor::{Motor, Uso},
    sistema,
    tema::{Cores, Lucide, Tipo as _, esp, halo_foco, r},
};

/// Instalador oficial (vai para `~/.local/bin`, que o Vitral aberto pelo GNOME enxerga) só se
/// ainda não houver um `codex`, e depois o login com a conta do ChatGPT. Roda no `bash -lc` do
/// terminal; cada falha (rede, endereço, binário fora do PATH) deixa uma mensagem.
const INSTALAR_CODEX: &str = "set -o pipefail; export PATH=\"$HOME/.local/bin:$PATH\"; \
    if ! command -v codex >/dev/null; then \
    echo 'Instalando o Codex pelo instalador oficial da OpenAI...'; \
    curl -fsSL https://chatgpt.com/codex/install.sh | sh \
    || echo 'Não deu para instalar o Codex (veja o erro acima).'; fi; \
    if command -v codex >/dev/null; then codex login; \
    else echo 'O Codex não foi encontrado no PATH depois da instalação.'; fi";

/// O mesmo para o Gemini: o instalador oficial do Antigravity CLI (`agy`, em `~/.local/bin`) só se
/// ainda não houver um, e depois o login com a conta Google (`agy acp --login`, que entra e sai).
const INSTALAR_GEMINI: &str = "set -o pipefail; export PATH=\"$HOME/.local/bin:$PATH\"; \
    if ! command -v agy >/dev/null; then \
    echo 'Instalando o Antigravity CLI (o Gemini) pelo instalador oficial do Google...'; \
    curl -fsSL https://antigravity.google/cli/install.sh | bash \
    || echo 'Não deu para instalar o Antigravity CLI (veja o erro acima).'; fi; \
    if command -v agy >/dev/null; then echo 'Entre com a sua conta Google:'; agy acp --login; \
    else echo 'O agy não foi encontrado no PATH depois da instalação.'; fi";

/// No Windows: o instalador oficial do Codex em PowerShell (`install.ps1`, que põe o `codex.exe` em
/// `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`) só se ainda não houver um, e o login.
const INSTALAR_CODEX_WINDOWS: &str = "$codex = (Get-Command codex -ErrorAction SilentlyContinue).Source; \
    if (-not $codex) { $codex = Join-Path $env:LOCALAPPDATA 'Programs\\OpenAI\\Codex\\bin\\codex.exe' }; \
    if (-not (Test-Path $codex)) { Write-Host 'Instalando o Codex pelo instalador oficial da OpenAI...'; \
    try { irm https://chatgpt.com/codex/install.ps1 | iex } catch { Write-Host \"Não deu para instalar o Codex: $_\" } }; \
    if (Test-Path $codex) { & $codex login } else { Write-Host 'O Codex não foi encontrado depois da instalação.' }";

/// O mesmo para o Gemini no Windows: o `install.ps1` do Antigravity CLI (põe o `agy.exe` em
/// `%LOCALAPPDATA%\agy\bin`) e o login com a conta Google.
const INSTALAR_GEMINI_WINDOWS: &str = "$agy = (Get-Command agy -ErrorAction SilentlyContinue).Source; \
    if (-not $agy) { $agy = Join-Path $env:LOCALAPPDATA 'agy\\bin\\agy.exe' }; \
    if (-not (Test-Path $agy)) { Write-Host 'Instalando o Antigravity CLI (o Gemini) pelo instalador oficial do Google...'; \
    try { irm https://antigravity.google/cli/install.ps1 | iex } catch { Write-Host \"Não deu para instalar o Antigravity CLI: $_\" } }; \
    if (Test-Path $agy) { Write-Host 'Entre com a sua conta Google:'; & $agy acp --login } else { Write-Host 'O agy não foi encontrado depois da instalação.' }";

/// O Claude Code pelo instalador oficial da Anthropic (põe o `claude` em `~/.local/bin`), só se
/// ainda não houver um. A conta se escolhe depois, nas Contas do Claude do Vitral.
const INSTALAR_CLAUDE: &str = "set -o pipefail; export PATH=\"$HOME/.local/bin:$PATH\"; \
    if command -v claude >/dev/null; then echo 'O Claude Code já está instalado.'; else \
    echo 'Instalando o Claude Code pelo instalador oficial da Anthropic...'; \
    curl -fsSL https://claude.ai/install.sh | bash \
    || echo 'Não deu para instalar o Claude Code (veja o erro acima).'; fi; \
    if command -v claude >/dev/null; then echo 'Pronto. Entre com a sua conta em Configurações, Agentes, Claude Code, no Vitral.'; \
    else echo 'O claude não foi encontrado no PATH depois da instalação.'; fi";

/// O mesmo no Windows: o `install.ps1` oficial (põe o `claude.exe` em `~\.local\bin`).
const INSTALAR_CLAUDE_WINDOWS: &str = "$claude = (Get-Command claude -ErrorAction SilentlyContinue).Source; \
    if (-not $claude) { $claude = Join-Path $env:USERPROFILE '.local\\bin\\claude.exe' }; \
    if (Test-Path $claude) { Write-Host 'O Claude Code já está instalado.' } else { \
    Write-Host 'Instalando o Claude Code pelo instalador oficial da Anthropic...'; \
    try { irm https://claude.ai/install.ps1 | iex } catch { Write-Host \"Não deu para instalar o Claude Code: $_\" } }; \
    if (Test-Path $claude) { Write-Host 'Pronto. Entre com a sua conta em Configurações, Agentes, Claude Code, no Vitral.' } \
    else { Write-Host 'O Claude Code não foi encontrado depois da instalação.' }";


/// Abre o terminal com o instalador (se faltar) e o login de qualquer agente.
pub(super) fn instalar(agente: crate::modelo::Agente) {
    match agente {
        crate::modelo::Agente::Claude => instalar_claude(),
        crate::modelo::Agente::Codex => instalar_codex(),
        crate::modelo::Agente::Gemini => instalar_gemini(),
        outro => {
            if let Some(perfil) = crate::agente_acp::perfil(outro) {
                perfil.instalar();
            }
        }
    }
}

/// Abre o terminal do usuário com a instalação do Claude Code (se faltar).
pub(super) fn instalar_claude() {
    if let Some(casa) = dirs::home_dir() {
        if cfg!(windows) {
            sistema::abrir_powershell(&casa, INSTALAR_CLAUDE_WINDOWS);
        } else {
            sistema::abrir_terminal(&casa, Some(INSTALAR_CLAUDE));
        }
    }
}

/// Abre o terminal do usuário com a instalação do Gemini (se faltar) e o login da conta Google.
pub(super) fn instalar_gemini() {
    if let Some(casa) = dirs::home_dir() {
        if cfg!(windows) {
            sistema::abrir_powershell(&casa, INSTALAR_GEMINI_WINDOWS);
        } else {
            sistema::abrir_terminal(&casa, Some(INSTALAR_GEMINI));
        }
    }
}

/// Abre o terminal do usuário com a instalação (se faltar) e o login do Codex.
pub(super) fn instalar_codex() {
    if let Some(casa) = dirs::home_dir() {
        if cfg!(windows) {
            sistema::abrir_powershell(&casa, INSTALAR_CODEX_WINDOWS);
        } else {
            sistema::abrir_terminal(&casa, Some(INSTALAR_CODEX));
        }
    }
}

impl Janela {
    /// Os anéis de uso flutuando no canto de CIMA, à direita, da janela, logo abaixo do × de
    /// fechar, um em cima do outro (dono, 13/11/2026; em 12/11 ele os tinha pedido embaixo). Em
    /// 16/11/2026 eles foram para o cabeçalho e voltaram no mesmo dia ("o de uso tem que ficar
    /// onde eu tinha falado, embaixo do ×"), sem a folga que a conversa guardava para eles: cada
    /// anel tem o disco opaco da peça, com o fio de 1 px e uma sombra curta, como um botão
    /// flutuante, para não sumir no texto que passa por baixo. Os popovers abrem para baixo. Somem
    /// com a opção "Mostrar o uso do plano no canto da janela" desligada.
    pub(super) fn uso_no_canto(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let motor = self.motor.as_ref()?;
        if !motor.read(cx).config.uso_no_canto {
            return None;
        }
        let botoes = self.botoes_uso(cx);
        if botoes.is_empty() {
            return None;
        }
        let desloca = self.deslocamento_trilho;
        let arrastando = self.arrasto_trilho.is_some();
        Some(
            div()
                .absolute()
                .right(r(USO_DA_BORDA))
                .top(r(USO_DO_TOPO))
                // Os dois numa peça só, a cápsula opaca de fio fino e sombra curta: eram duas moedas
            // soltas por cima da conversa (dono, 18/11/2026: "melhora o design dessa parte").
            // No Linear (25/11/2026) ela se arrasta para qualquer lugar (o modo foco é onde ela
            // aparece) e fica onde foi deixada.
            // Entra 80 ms depois da lista sair, vindo da direita (o `trilho-entra` do protótipo).
            .child(super::movimento::entrar_depois_em(
                div().relative().child(
                v_flex()
                    .id("trilho-de-uso")
                    .relative()
                    .left(desloca.x)
                    .top(desloca.y)
                    .p(esp::E4)
                    .gap(esp::E4)
                    .rounded(crate::tema::raio::de(DIAMETRO_NO_CANTO + 8.))
                    .bg(Cores::preto())
                    .cursor(if arrastando { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            this.comecar_arrasto_do_trilho(ev.position, None);
                            cx.notify();
                        }),
                    )
                    .children(botoes),
                ),
                "trilho-de-uso-entra",
                super::movimento::De::Direita,
                std::time::Duration::from_millis(80),
                super::movimento::DESLIZAR,
            ))
                .into_any_element(),
        )
    }

    /// O botão apertado no trilho (num agente ou na cápsula): ainda não é arrasto nem clique.
    pub(super) fn comecar_arrasto_do_trilho(&mut self, ini: Point<Pixels>, agente: Option<Marca>) {
        self.arrasto_trilho = Some(ArrastoTrilho { ini, base: self.deslocamento_trilho, moveu: false, agente });
    }

    /// Soltou num agente sem arrastar: abre o detalhe dele, ou fecha se já estava aberto. O clique
    /// fora do detalhe (no próprio botão) já o fechou no apertar; esse soltar não o reabre.
    pub(super) fn clique_no_agente(&mut self, marca: Marca) {
        let acabou_de_fechar = self
            .uso_fechado
            .is_some_and(|(m, quando)| m == marca && quando.elapsed() < std::time::Duration::from_millis(400));
        self.uso_aberto = if self.uso_aberto == Some(marca) || acabou_de_fechar { None } else { Some(marca) };
        self.uso_fechado = None;
    }

    /// Quanto a fileira de cima do painel da direita (o último à direita) deixa livre na ponta para
    /// os anéis do canto não ficarem por cima dela; `None` com os anéis desligados. Só as fileiras
    /// de cabeçalho guardam o lugar, não o conteúdo (dono, 16/11/2026: o fim do cabeçalho do
    /// arquivo e a primeira linha do código ficavam por baixo dos anéis). A folga conta da borda
    /// da direita da janela: a distância dos anéis até ela, o diâmetro e 8 de respiro.
    pub(super) fn reserva_dos_aneis(&self, window: &Window, cx: &App) -> Option<Pixels> {
        // Fora do modo foco o uso está na barra de baixo, e nada flutua no canto (`uso_no_canto`):
        // a reserva sobrava como um vão de 58 px à direita do arquivo e da busca.
        if self.lista {
            return None;
        }
        // Sem anel (nenhuma conta conectada), não há o que guardar.
        let ligado = self.motor.as_ref().is_some_and(|m| {
            let m = m.read(cx);
            let (claude, codex) = aneis_a_mostrar(m.claude_conectado(), m.codex_conectado(), &leitura_codex(m.codex.as_ref(), m.codex_lido));
            let aneis = crate::opcoes::aneis_escolhidos(
                [claude, codex, leitura_gemini(m.gemini.as_ref()).em_uso()],
                [m.config.anel_claude, m.config.anel_codex, m.config.anel_gemini],
            );
            m.config.uso_no_canto && aneis.contains(&true)
        });
        // A cápsula soma 4 de cada lado e o fio.
        ligado.then(|| crate::tema::tam(window, USO_DA_BORDA + DIAMETRO_NO_CANTO + 10. + 8.))
    }

    fn botoes_uso(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(motor) = self.motor.clone() else {
            return Vec::new();
        };
        let janela = cx.entity().downgrade();
        let (claude, codex, gemini, [com_claude, com_codex, com_gemini]) = {
            let m = motor.read(cx);
            let conta = m.conta_padrao();
            // Com uma conta só não há o que distinguir: sem selo e sem a conta na dica.
            let varias = (m.contas.len() > 1).then_some(&conta);
            (
                leitura_claude(
                    &m.uso_da_conta(&conta.id),
                    varias,
                    m.config.conta == contas::AUTOMATICA,
                    m.limite_vence(&conta.id),
                    m.previsao_da_conta(&conta.id).cinco_horas.estoura(),
                ),
                leitura_codex(m.codex.as_ref(), m.codex_lido),
                leitura_gemini(m.gemini.as_ref()),
                {
                    let (claude, codex) =
                        aneis_a_mostrar(m.claude_conectado(), m.codex_conectado(), &leitura_codex(m.codex.as_ref(), m.codex_lido));
                    // Só os anéis que as Configurações deixam à vista.
                    crate::opcoes::aneis_escolhidos(
                        [claude, codex, leitura_gemini(m.gemini.as_ref()).em_uso()],
                        [m.config.anel_claude, m.config.anel_codex, m.config.anel_gemini],
                    )
                },
            )
        };
        // Cada anel só com a conta do serviço conectada; o do Codex, também com uso lido. Sem
        // conta, o "Entrar" e o "Instalar o Codex…" ficam no menu do logo.
        let mut botoes = Vec::new();
        let aberto = self.uso_aberto;
        if com_claude {
            botoes.push(popover_uso(Marca::Claude, claude, aberto, motor.clone(), janela.clone()).into_any_element());
        }
        if com_codex {
            botoes.push(popover_uso(Marca::Codex, codex, aberto, motor.clone(), janela.clone()).into_any_element());
        }
        // O do Gemini só com o agy entrando e a cota lida (`agente_gemini::ler_uso`).
        if com_gemini {
            botoes.push(popover_uso(Marca::Gemini, gemini, aberto, motor, janela).into_any_element());
        }
        botoes
    }
}

/// O diâmetro dos anéis no canto da janela.
const DIAMETRO_NO_CANTO: f32 = 30.;
/// A distância dos anéis do canto até a borda da direita da janela (a conversa encosta nela).
const USO_DA_BORDA: f32 = 10.;
/// A distância do topo da janela: a fileira do alto da conversa (onde fica o ×; a conversa
/// encosta no topo) e um respiro.
const USO_DO_TOPO: f32 = 58.;

/// O arrasto do trilho de uso em curso: onde o ponteiro desceu, o deslocamento de então, se já
/// passou dos 4 px que fazem dele um arrasto e, se desceu num agente, qual (soltar sem arrastar
/// abre o detalhe dele, como no protótipo).
#[derive(Clone, Copy, Debug)]
pub(super) struct ArrastoTrilho {
    pub ini: Point<Pixels>,
    pub base: Point<Pixels>,
    pub moveu: bool,
    pub agente: Option<Marca>,
}

/// Botão do serviço e o popover com os detalhes, que abre para cima da cápsula do canto, alinhado
/// à direita do botão. O popover é controlado pela Janela (`uso_aberto`): o apertar no botão começa
/// o arrasto do trilho, e só o soltar sem arrastar abre o detalhe (dono, 26/11/2026: "quando tento
/// arrastar ele abre").
fn popover_uso(
    marca: Marca,
    leitura: Leitura,
    aberto: Option<Marca>,
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
) -> impl IntoElement + use<> {
    let ao_mudar = janela.clone();
    popover(("uso-popover", marca.indice()))
        .anchor(Anchor::TopRight)
        .offset(px(8.))
        .arrow(true)
        .open(aberto == Some(marca))
        .on_open_change(move |abriu, _, cx| {
            let abriu = *abriu;
            let _ = ao_mudar.update(cx, |this, cx| {
                if abriu {
                    this.uso_aberto = Some(marca);
                } else if this.uso_aberto == Some(marca) {
                    this.uso_aberto = None;
                    this.uso_fechado = Some((marca, std::time::Instant::now()));
                }
                cx.notify();
            });
        })
        .trigger(BotaoUso {
            marca,
            leitura,
            diametro: DIAMETRO_NO_CANTO,
            aberto: false,
            janela: janela.clone(),
        })
        .content(move |_, window, cx| {
            let popover = cx.entity();
            if marca == Marca::Claude {
                vigiar_uso(&motor, window, cx);
            }
            // Abre do canto de cima para baixo: sem teto, o rodapé (a hora e as ações) passava da
            // borda da janela (relatório de design, 17/11/2026).
            let teto = window.viewport_size().height - px(USO_DO_TOPO + 80.);
            div()
                .id("uso-rolagem")
                .max_h(teto)
                .overflow_y_scroll()
                .child(detalhes(marca, motor.clone(), janela.clone(), popover, window, cx))
        })
}

/// A marca de que o popover do uso do Claude está na tela: vive no estado do conteúdo, nasce a
/// cada abertura e some com ele (até quando o popover sai sem fechar direito, com o trilho
/// escondido no meio). Ao nascer, pede a busca de agora; enquanto vive, o motor busca de minuto
/// em minuto.
struct UsoEmVista;

fn vigiar_uso(motor: &Entity<Motor>, window: &mut Window, cx: &mut App) {
    let motor = motor.clone();
    window.use_keyed_state("uso-em-vista", cx, move |_, cx: &mut Context<UsoEmVista>| {
        let vista = cx.weak_entity().into();
        motor.update(cx, |m, cx| m.uso_em_vista(vista, cx));
        UsoEmVista
    });
}

/// Botão redondo de um serviço: o disco da marca com os dois anéis do uso sobre um disco preto,
/// para a cor da marca saltar, que clareia no hover. É o gatilho do popover, por isso guarda o
/// estado "aberto".
#[derive(IntoElement)]
struct BotaoUso {
    marca: Marca,
    leitura: Leitura,
    diametro: f32,
    aberto: bool,
    janela: WeakEntity<Janela>,
}

impl Selectable for BotaoUso {
    fn selected(mut self, selected: bool) -> Self {
        self.aberto = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.aberto
    }
}

impl RenderOnce for BotaoUso {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let l = self.leitura;
        let dica = SharedString::from(l.dica);
        let id = self.marca.indice();
        let (marca, janela) = (self.marca, self.janela);
        div()
            .id(("uso-botao", id))
            // O apertar é do trilho (pode virar arrasto): para aqui, antes do popover, que abriria
            // no apertar.
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let _ = janela.update(cx, |this, cx| {
                    this.comecar_arrasto_do_trilho(ev.position, Some(marca));
                    cx.notify();
                });
            })
            .relative()
            .flex_none()
            .size(r(self.diametro))
            .rounded_full()
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(|s| s.shadow(halo_foco()))
            // A cápsula em volta é que flutua (`uso_no_canto`); aqui só o realce do ponteiro.
            .when(self.aberto, |s| s.bg(Cores::pressionado()))
            .when(!self.aberto, |s| {
                s.hover(|s| s.bg(Cores::hover()))
                    .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
            })
            .child(
                AnelDeUso::new(("uso-anel", id), self.marca, l.fora.map(|f| f as f32))
                    .encher()
                    .semana(l.dentro.map(|f| f as f32))
                    .diametro(self.diametro)
                    .bloqueado(l.bloqueado)
                    .apagado(l.apagado)
                    .atencao(l.atencao),
            )
            .when_some(l.selo, |s, letra| s.child(inicial_da_conta(letra, self.diametro <= 24.)))
    }
}

/// Inicial da conta em uso, pequena no canto de baixo do botão (menor no anel de 24).
fn inicial_da_conta(letra: String, pequena: bool) -> impl IntoElement + use<> {
    div()
        .absolute()
        .right(r(-2.))
        .bottom(r(-2.))
        .size(r(if pequena { 11. } else { 13. }))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        // Recortado na cápsula: o fio é da cor dela, e não um aro claro.
        .border_1()
        .border_color(Cores::cartao_opaco())
        .bg(Cores::flutuante())
        .text_color(Cores::texto())
        .text_size(r(if pequena { 7. } else { 8. }))
        .line_height(r(10.))
        .font_semibold()
        .child(letra)
}

/// O que o botão de um serviço mostra: o anel de fora, o de dentro, a dica, se está no limite,
/// se está apagado (sem o serviço ou ainda sem leitura), no Claude com várias contas, a inicial
/// da conta em uso e, quando o ritmo de agora estoura as 5 h antes de renovar, a atenção (âmbar).
#[derive(Clone, Debug, PartialEq)]
struct Leitura {
    fora: Option<f64>,
    dentro: Option<f64>,
    dica: String,
    selo: Option<String>,
    bloqueado: bool,
    apagado: bool,
    atencao: bool,
    /// No limite, quando volta (segundos): o "até 12:30" da pílula da barra de baixo.
    volta: Option<u64>,
}

impl Leitura {
    /// O número curto da pílula da barra de baixo: "42%", "até 12:30" (ou "até 19/12") no limite,
    /// vazio sem leitura (o "Claude –" de antes parecia um valor que faltava; o nome apagado já diz).
    fn curto(&self) -> String {
        if self.bloqueado {
            return match self.volta {
                // Noutro dia, a data: "até 09:00" de um limite que volta depois de amanhã enganava.
                Some(v) if crate::modelo::dia_local(v) == crate::modelo::dia_local(crate::modelo::agora()) => tr!("até {hora}", hora = crate::modelo::hora_local(v)).to_string(),
                Some(v) => tr!("até {hora}", hora = crate::modelo::data_curta(v)).to_string(),
                None => tr!("no limite").to_string(),
            };
        }
        match self.fora.or(self.dentro) {
            Some(f) => format!("{}%", porcentagem(f)),
            None => String::new(),
        }
    }

    /// Há o que mostrar: o serviço instalado e algum uso lido.
    fn em_uso(&self) -> bool {
        !self.apagado && (self.fora.is_some() || self.dentro.is_some())
    }
}

/// Quais anéis aparecem, o do Claude e o do Codex: cada um só com a conta daquele serviço
/// conectada (dono, 23/11/2026: "faz isso só aparecer quando tem a conta conectada"). O do Codex
/// continua pedindo também o uso lido. Sem conta, o "Entrar" e o "Instalar o Codex…" seguem no
/// menu do logo.
fn aneis_a_mostrar(claude_conectado: bool, codex_logado: bool, codex: &Leitura) -> (bool, bool) {
    (claude_conectado, codex_logado && codex.em_uso())
}

/// Claude: 5 h fora e semana dentro. Com `conta` (há mais de uma), a dica diz qual está em uso
/// e o botão ganha o selo com a inicial dela. No limite, a dica diz quando ela volta. `estoura`
/// é a hora em que as 5 h chegam a 100% no ritmo de agora, quando isso cai antes da renovação:
/// o anel fica âmbar e a dica diz a hora.
fn leitura_claude(uso: &Uso, conta: Option<&Conta>, automatica: bool, volta: Option<u64>, estoura: Option<i64>) -> Leitura {
    let estoura = estoura.filter(|_| !uso.bloqueado);
    let nome = match conta {
        Some(c) if automatica => tr!("{marca} · conta {conta} (automática)", marca = Marca::Claude.nome(), conta = c.nome).to_string(),
        Some(c) => tr!("{marca} · conta {conta}", marca = Marca::Claude.nome(), conta = c.nome).to_string(),
        None => Marca::Claude.nome().to_string(),
    };
    Leitura {
        fora: uso.cinco_horas,
        dentro: uso.semana,
        dica: if uso.bloqueado {
            format!("{nome} · {}", limite_atingido(volta))
        } else if let Some(hora) = estoura {
            let agora = agora() as i64;
            tr!("{dica} · no ritmo de agora, 100% {quando}", dica = dica_janelas(&nome, uso), quando = quando(local(hora), local(agora).0)).to_string()
        } else {
            dica_janelas(&nome, uso)
        },
        selo: conta.map(inicial),
        bloqueado: uso.bloqueado,
        apagado: false,
        atencao: estoura.is_some(),
        volta,
    }
}

/// Codex: como o Claude, mas sem 5 h nem semana a maior das outras janelas (diária, mensal) vai
/// no anel de fora; e a dica diz quando ainda está lendo, não instalado ou sem limites.
fn leitura_codex(codex: Option<&Codex>, lido: bool) -> Leitura {
    let nome = Marca::Codex.nome();
    let so_dica = |dica: String, apagado: bool| Leitura {
        fora: None,
        dentro: None,
        dica,
        selo: None,
        bloqueado: false,
        apagado,
        atencao: false,
        volta: None,
    };
    let Some(codex) = codex else {
        return so_dica(
            if lido { tr!("{nome} · não instalado", nome = nome).to_string() } else { tr!("{nome} · lendo o uso…", nome = nome).to_string() },
            true,
        );
    };
    let uso = &codex.uso;
    if uso.cinco_horas.is_none() && uso.semana.is_none() {
        if let Some((rotulo, fracao, _)) = codex.outras.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            return Leitura {
                fora: Some(*fracao),
                dentro: None,
                dica: format!("{nome} · {} {}%", rotulo.to_lowercase(), porcentagem(*fracao)),
                selo: None,
                bloqueado: uso.bloqueado,
                apagado: false,
                atencao: false,
                volta: None,
            };
        }
        if codex.sem_limites {
            return so_dica(tr!("{nome} · sem limites do plano", nome = nome).to_string(), false);
        }
    }
    Leitura {
        fora: uso.cinco_horas,
        dentro: uso.semana,
        dica: dica_janelas(nome, uso),
        selo: None,
        bloqueado: uso.bloqueado,
        apagado: false,
        atencao: false,
        volta: None,
    }
}

/// Gemini: a semana dos modelos do Gemini fora e a do outro grupo do Antigravity (Claude e GPT)
/// dentro, as duas semanais. Sem leitura (sem agy, sem login), apagado: o anel não aparece.
fn leitura_gemini(uso: Option<&UsoGemini>) -> Leitura {
    let nome = Marca::Gemini.nome();
    let Some(uso) = uso else {
        return Leitura { fora: None, dentro: None, dica: tr!("{nome} · sem leitura da cota", nome = nome).to_string(), selo: None, bloqueado: false, apagado: true, atencao: false, volta: None };
    };
    let (gemini, outros) = (uso.do_gemini(), uso.dos_outros());
    let parte = |g: &GrupoDoGemini| g.fracao.map(|f| format!("{} {}%", g.nome, porcentagem(f)));
    let partes: Vec<String> = [gemini, outros].into_iter().flatten().filter_map(parte).collect();
    Leitura {
        fora: gemini.and_then(|g| g.fracao),
        dentro: outros.and_then(|g| g.fracao),
        dica: if partes.is_empty() { tr!("{nome} · sem leitura da cota", nome = nome).to_string() } else { tr!("{nome} · semana: {partes}", nome = nome, partes = partes.join(" · ")).to_string() },
        selo: None,
        bloqueado: uso.bloqueado(),
        apagado: false,
        atencao: false,
        volta: None,
    }
}

/// Dica curta das duas janelas: "Claude · 5 h 7% · semana 38%".
fn dica_janelas(nome: &str, uso: &Uso) -> String {
    let numero = |f: Option<f64>| f.map_or("–".to_string(), |f| format!("{}%", porcentagem(f)));
    match (uso.cinco_horas, uso.semana) {
        (None, None) => tr!("{nome} · sem leitura do uso", nome = nome).to_string(),
        (None, Some(_)) => tr!("{nome} · semana {semana}", nome = nome, semana = numero(uso.semana)).to_string(),
        _ => tr!("{nome} · 5 h {cinco} · semana {semana}", nome = nome, cinco = numero(uso.cinco_horas), semana = numero(uso.semana)).to_string(),
    }
}

/// "5 h 7% · semana 38%": o uso de uma conta na linha dela, com o texto do menu de conta (a
/// janela sem leitura fica de fora).
fn resumo_conta(uso: &Uso) -> String {
    resumo_uso(uso.cinco_horas.map(|f| f as f32), uso.semana.map(|f| f as f32))
}

/// O conteúdo do popover, lido do motor a cada desenho (acompanha as releituras).
fn detalhes(
    marca: Marca,
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: Entity<PopoverState>,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let agora = agora() as i64;
    let popover = popover.downgrade();
    match marca {
        Marca::Claude => detalhes_claude(&motor, janela, popover, agora, window, cx).into_any_element(),
        Marca::Codex => detalhes_codex(&motor, janela, popover, agora, window, cx).into_any_element(),
        Marca::Gemini => detalhes_gemini(&motor, janela, popover, agora, window, cx).into_any_element(),
        // O Linear não tem plano de uso.
        Marca::Linear | Marca::Agente(_) => div().into_any_element(),
    }
}

/// Conta padrão em detalhe (janelas, limites por modelo, créditos) e as contas, onde se troca
/// a conta padrão, entra com outra ou desconecta uma.
fn detalhes_claude(
    entidade: &Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: WeakEntity<PopoverState>,
    agora: i64,
    window: &Window,
    cx: &App,
) -> CorpoPopover {
    let motor = entidade.read(cx);
    let base = Marca::Claude.cor();
    let conta = motor.conta_padrao();
    let uso = motor.uso_da_conta(&conta.id);
    let volta = motor.limite_vence(&conta.id);
    // No limite, o alerta já diz tudo: a previsão some.
    let previsoes = if uso.bloqueado { Default::default() } else { motor.previsao_da_conta(&conta.id) };
    let plano = motor.plano_da_conta(&conta.id).cloned().unwrap_or_default();
    let plano_em_uso = nome_do_plano(Some(&plano), &conta);
    let contexto = if motor.config.conta == contas::AUTOMATICA {
        tr!("Conta {nome} · automática", nome = conta.nome).to_string()
    } else if motor.escolhida_padrao().desvio.is_some() {
        // A padrão está sem login ou no limite: o uso mostrado é o da que roda no lugar dela.
        tr!("Conta {nome} · no lugar da {padrao}", nome = conta.nome, padrao = motor.nome_da_conta(motor.escolha_padrao())).to_string()
    } else {
        tr!("Conta {nome}", nome = conta.nome).to_string()
    };
    let ids: Vec<&str> = motor.contas.iter().map(|c| c.id.as_str()).collect();
    let marcada = linha_marcada(&motor.config.conta, &ids);
    let linhas: Vec<LinhaConta> = motor
        .contas
        .iter()
        .map(|c| LinhaConta {
            id: c.id.clone(),
            rotulo: if c.email.is_empty() { c.nome.clone() } else { c.email.clone() },
            uso: motor.uso_da_conta(&c.id),
            volta: motor.limite_vence(&c.id),
            sem_login: motor.conta_desconectada(&c.id),
        })
        .collect();
    let medido_em = uso.medido_em;
    let sem_atualizar = motor.uso_sem_atualizar(&conta.id);
    let secao = secao_contas(linhas, marcada, entidade.clone(), janela.clone(), popover.clone(), window, cx);
    // 400, e não 360: o e-mail da conta inteiro numa linha.
    CorpoPopover::new(LarguraPopover::P400)
        .cabecalho(CabecalhoPopover::Objeto {
            simbolo: Simbolo::Marca(Marca::Claude),
            nome: Marca::Claude.nome().into(),
            detalhe: Some(contexto.into()),
            selo: plano_em_uso.map(Selo::neutro),
        })
        .when(uso.bloqueado, |s| s.child(Alerta::new(Tom::Erro, com_maiuscula(&limite_atingido(volta)))))
        // Sem leitura nenhuma, uma frase só, e não duas janelas dizendo "Sem leitura".
        .map(|s| {
            if uso.cinco_horas.is_none() && uso.semana.is_none() && !uso.bloqueado {
                return s.child(texto(tr!("O uso do plano aparece aqui depois da primeira leitura.")));
            }
            s.child(linha_janela(tr!("Sessão de 5 h").into(), uso.cinco_horas, uso.renova_5h, previsoes.cinco_horas, base, agora))
                .child(linha_janela(tr!("Semana").into(), uso.semana, uso.renova_semana, previsoes.semana, base, agora))
        })
        .children(plano.por_modelo.into_iter().map(move |(modelo, fracao, renova)| {
            // A mesma regra do `Uso::juntar`: o limite que já renovou volta a zero.
            let fracao = if renova.is_some_and(|r| r <= agora) { 0.0 } else { fracao };
            linha_janela(tr!("Semana · {modelo}", modelo = modelo), Some(fracao), renova, Previsao::SemDado, base, agora)
        }))
        .when_some(plano.creditos, |s, creditos| s.child(linha_creditos(&creditos)))
        .child(separador())
        .child(secao)
        .rodape(rodape(Marca::Claude, medido_em, sem_atualizar, agora, entidade.clone(), janela, popover, window, cx))
}

/// Codex: as janelas da última resposta neste computador ou, sem dados, o que falta fazer.
fn detalhes_codex(
    entidade: &Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: WeakEntity<PopoverState>,
    agora: i64,
    window: &Window,
    cx: &App,
) -> CorpoPopover {
    let motor = entidade.read(cx);
    let base = Marca::Codex.cor();
    let cabecalho = |plano: Option<String>, contexto: SharedString| CabecalhoPopover::Objeto {
        simbolo: Simbolo::Marca(Marca::Codex),
        nome: Marca::Codex.nome().into(),
        detalhe: Some(contexto.into()),
        selo: plano.map(Selo::neutro),
    };
    let medido_em = motor.codex.as_ref().and_then(|c| c.uso.medido_em);
    let pe = rodape(Marca::Codex, medido_em, false, agora, entidade.clone(), janela, popover.clone(), window, cx);
    let corpo = CorpoPopover::new(LarguraPopover::P360).rodape(pe);
    let Some(codex) = motor.codex.clone() else {
        if !motor.codex_lido {
            return corpo.cabecalho(cabecalho(None, tr!("Lendo o uso neste computador…")));
        }
        let vazio = EstadoVazio::new(Lucide::Download, tr!("Codex não instalado")).texto(
            tr!("Instale o Codex da OpenAI e entre com a conta do ChatGPT. O uso do plano \
             aparece aqui depois da primeira resposta."),
        );
        // O instalador oficial: o script do sh no Linux e no Mac, o install.ps1 no Windows (`instalar_codex`).
        let vazio = vazio.acao(botao_instalar(tr!("Instalar e entrar"), popover, window, cx));
        return corpo.cabecalho(cabecalho(None, tr!("Não instalado neste computador"))).child(vazio);
    };
    let sem_dado = codex.uso.cinco_horas.is_none() && codex.uso.semana.is_none() && codex.outras.is_empty();
    let uso = codex.uso;
    corpo
        .cabecalho(cabecalho(codex.plano.clone(), tr!("Último uso neste computador")))
        .when(codex.sem_limites, |s| s.child(texto(tr!("Login com chave de API: sem limites do plano."))))
        .when(sem_dado && !codex.sem_limites, |s| {
            s.child(texto(
                tr!("Ainda sem leitura. O uso aparece depois da próxima resposta do Codex neste \
                 computador; se ainda não entrou, entre com a conta do ChatGPT."),
            ))
            .when(!codex.logado, |s| {
                s.child(h_flex().justify_end().child(botao_instalar(tr!("Entrar"), popover.clone(), window, cx)))
            })
        })
        .when(uso.bloqueado, |s| s.child(Alerta::new(Tom::Erro, tr!("Limite atingido"))))
        .when_some(uso.cinco_horas, |s, fracao| {
            s.child(linha_janela(tr!("Sessão de 5 h").into(), Some(fracao), uso.renova_5h, Previsao::SemDado, base, agora))
        })
        .when_some(uso.semana, |s, fracao| {
            s.child(linha_janela(tr!("Semana").into(), Some(fracao), uso.renova_semana, Previsao::SemDado, base, agora))
        })
        .children(
            codex
                .outras
                .into_iter()
                .map(move |(rotulo, fracao, renova)| linha_janela(rotulo.into(), Some(fracao), renova, Previsao::SemDado, base, agora)),
        )
        .when(!sem_dado, |s| {
            s.child(texto(
                tr!("Uso feito em outro computador ou no Codex na web só aparece aqui depois da \
                 próxima resposta neste computador."),
            ))
        })
}

/// A cota do Gemini no Antigravity: uma janela por grupo de modelos, com quando renova.
fn detalhes_gemini(
    entidade: &Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: WeakEntity<PopoverState>,
    agora: i64,
    window: &Window,
    cx: &App,
) -> CorpoPopover {
    let motor = entidade.read(cx);
    let base = Marca::Gemini.cor();
    let uso = motor.gemini.clone().unwrap_or_default();
    let pe = rodape(Marca::Gemini, uso.medido_em, false, agora, entidade.clone(), janela, popover, window, cx);
    CorpoPopover::new(LarguraPopover::P360)
        .rodape(pe)
        .cabecalho(CabecalhoPopover::Objeto {
            simbolo: Simbolo::Marca(Marca::Gemini),
            nome: Marca::Gemini.nome().into(),
            detalhe: Some("Antigravity".into()),
            selo: None,
        })
        .when(uso.bloqueado(), |s| s.child(Alerta::new(Tom::Erro, tr!("Limite do Gemini atingido"))))
        .children(uso.grupos.into_iter().map(move |g| {
            let rotulo: SharedString = if g.janela.eq_ignore_ascii_case("weekly") { tr!("Semana · {modelo}", modelo = g.nome) } else { g.nome.clone().into() };
            linha_janela(rotulo, g.fracao, g.renova, Previsao::SemDado, base, agora)
        }))
        .child(texto(
            tr!("Cada grupo de modelos tem a sua cota da semana no Antigravity, e ela gasta na proporção \
             do custo dos tokens."),
        ))
}

/// Barra de 6, pílula, na trilha da borda.
fn barra(fracao: f64, cor: Hsla) -> Div {
    div()
        .h(r(6.))
        .w_full()
        .rounded_full()
        .bg(Cores::traco())
        .child(div().h_full().w(relative(fracao.clamp(0., 1.) as f32)).rounded_full().bg(cor))
}

/// Uma janela no popover: o anel com fenda de 44 (enche de 0 ao abrir) com a porcentagem no
/// meio (em âmbar ou vermelho a partir de 70%, como o arco) e, à direita, o rótulo e quando
/// renova. Sem dado, só o rótulo e "Sem leitura": o anel vazio diria 0%. Com a previsão, mais uma
/// linha embaixo da renovação: a hora em que chega a 100% no ritmo de agora (em âmbar) ou "Dá até
/// a renovação".
fn linha_janela(
    rotulo: SharedString,
    fracao: Option<f64>,
    renova: Option<i64>,
    previsao: Previsao,
    base: Hsla,
    agora: i64,
) -> impl IntoElement + use<> {
    let cor = cor_da_faixa(fracao.unwrap_or(0.) as f32, base);
    let anel = fracao.map(|f| {
        let p = porcentagem(f);
        Anel::new(SharedString::from(format!("uso-janela-{rotulo}")), f as f32)
            .diametro(44.)
            .cor(cor)
            .encher()
            .centro(
                div()
                    .text_size(r(12.))
                    .line_height(r(14.))
                    .font_semibold()
                    .tabular()
                    .text_color(if p >= 70 { cor } else { Cores::forte() })
                    .child(format!("{p}%")),
            )
    });
    h_flex()
        .gap(esp::E12)
        .children(anel)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(esp::E2)
                .child(div().rotulo().text_color(Cores::texto()).child(rotulo))
                .when(fracao.is_none(), |s| s.child(div().metadado().text_color(Cores::apagado()).child(tr!("Sem leitura"))))
                .when_some(texto_renovacao(renova, agora), |s, t| {
                    s.child(div().metadado().text_color(Cores::tenue()).child(com_maiuscula(&t)))
                })
                .when_some(texto_previsao(previsao, agora), |s, t| {
                    let cor = if previsao.estoura().is_some() { Cores::ambar() } else { Cores::tenue() };
                    s.child(div().metadado().text_color(cor).child(t))
                }),
        )
}

/// Créditos extras usados no mês, com a barra quando há limite; esgotados (limite do mês
/// atingido, sem créditos), a barra fica cheia e em vermelho.
fn linha_creditos(creditos: &Creditos) -> impl IntoElement + use<> {
    let usados = dinheiro(creditos.usados, creditos.casas, &creditos.moeda);
    let (fracao, legenda, esgotado) = legenda_creditos(creditos);
    v_flex()
        .gap(r(4.))
        .child(
            h_flex()
                .justify_between()
                .items_baseline()
                .gap(r(8.))
                .child(div().rotulo().text_color(Cores::texto()).child(tr!("Créditos extras")))
                .child(
                    div()
                        .text_size(r(13.))
                        .font_semibold()
                        .text_color(if esgotado { Cores::vermelho() } else { Cores::forte() })
                        .child(usados),
                ),
        )
        .when_some(fracao, |s, fracao| {
            let cor = if esgotado { Cores::vermelho() } else { cor_da_faixa(fracao as f32, Marca::Claude.cor()) };
            s.child(barra(fracao, cor))
        })
        .child(
            div()
                .metadado()
                .text_color(if esgotado { Cores::vermelho() } else { Cores::tenue() })
                .child(com_maiuscula(&legenda)),
        )
}

/// Fração da barra (`None`: sem barra), a legenda embaixo e se os créditos se esgotaram.
fn legenda_creditos(creditos: &Creditos) -> (Option<f64>, String, bool) {
    let valor = |v: i64| dinheiro(v, creditos.casas, &creditos.moeda);
    let limite = creditos.limite.filter(|l| *l > 0);
    match (creditos.parada, limite) {
        (Some(Parada::LimiteDoMes), Some(l)) => {
            (Some(1.0), tr!("limite do mês de {valor} atingido", valor = valor(l)).to_string(), true)
        }
        (Some(Parada::LimiteDoMes), None) => (Some(1.0), tr!("limite do mês atingido").into(), true),
        (Some(Parada::SemCreditos), _) => (Some(1.0), tr!("sem créditos").into(), true),
        (Some(Parada::Desligados), _) => (None, tr!("usados no mês · desligados agora").into(), false),
        (None, Some(l)) => {
            let fracao = creditos.usados as f64 / l as f64;
            let texto = tr!("{porcento}% do limite do mês de {valor}", porcento = porcentagem(fracao), valor = valor(l)).to_string();
            (Some(fracao), texto, false)
        }
        (None, None) => (None, tr!("usados no mês · sem limite").into(), false),
    }
}

/// Uma conta na lista do popover.
struct LinhaConta {
    id: String,
    /// E-mail ou, sem ele (a principal antes do `auth status`), o nome.
    rotulo: String,
    uso: Uso,
    /// Quando ela sai do limite (só com `uso.bloqueado`).
    volta: Option<u64>,
    /// Desconectada: o clique abre o login dela.
    sem_login: bool,
}

/// "Conta padrão": a automática e uma linha por conta, com o check na escolhida. Clicar numa
/// linha a torna a padrão da pasta; embaixo, entrar com outra conta.
fn secao_contas(
    linhas: Vec<LinhaConta>,
    marcada: Option<String>,
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: WeakEntity<PopoverState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let automatica = marcada.as_deref() == Some(contas::AUTOMATICA);
    let escolher = (janela.clone(), motor.clone());
    let entrar = popover.clone();
    // Como os itens de menu do kit: o realce do hover a 8 da borda, e o símbolo e o texto na guia
    // de 16 do cabeçalho (o "Entrar com outra conta…" também, pelo padding dele).
    v_flex()
        .mx(r(-8.))
        .gap(r(2.))
        .child(CabecalhoDeSecao::new(tr!("Conta padrão")).primeira(true))
        .child(
            CartaoDeLista::new("uso-conta-automatica", tr!("Automática"))
                .simbolo(Simbolo::Elemento(circulo_automatica(window)))
                .subtitulo(tr!("A de menor uso em cada resposta"))
                .acao_fixa(marca(automatica))
                .on_click(move |_, window, cx| escolha_de_conta::escolher(&escolher.0, &escolher.1, Alvo::Padrao, contas::AUTOMATICA, window, cx)),
        )
        .children(linhas.into_iter().map(|linha| {
            let escolhida = marcada.as_deref() == Some(linha.id.as_str());
            linha_conta(linha, escolhida, motor.clone(), janela.clone(), popover.clone(), window, cx)
        }))
        .child(
            h_flex().pt(r(4.)).child(
                botao_fantasma("uso-entrar-conta", Some(Lucide::Plus.into()), tr!("Entrar com outra conta…"), TamanhoBotao::Linha, window, cx)
                    .on_click(move |_, window, cx| {
                        let _ = entrar.update(cx, |p, cx| p.dismiss(window, cx));
                        let _ = janela.update(cx, |this, cx| this.dialogo_entrar_conta(window, cx));
                    }),
            ),
        )
}

/// O símbolo da Automática, do tamanho do anel das contas.
fn circulo_automatica(window: &Window) -> AnyElement {
    div()
        .flex_none()
        .size(r(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(crate::tema::raio::de(30.))
        .bg(Cores::hover())
        .text_color(Cores::tenue())
        .child(icone(Lucide::Shuffle, 15., window))
        .into_any_element()
}

/// Uma conta: o disco da marca com os anéis de 5 h e da semana (o desenho do trilho), o e-mail
/// inteiro em cima (cortado no meio só se não couber) e o uso (ou quando volta do limite)
/// embaixo, o "…" das extras e o check na escolhida.
fn linha_conta(
    linha: LinhaConta,
    escolhida: bool,
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: WeakEntity<PopoverState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let id = linha.id.clone();
    let escolher = (janela, motor.clone(), popover.clone());
    let uso = linha.uso;
    let anel = AnelDeUso::new(SharedString::from(format!("uso-conta-anel-{}", linha.id)), Marca::Claude, uso.cinco_horas.map(|f| f as f32))
        .semana(uso.semana.map(|f| f as f32))
        .diametro(30.)
        .bloqueado(uso.bloqueado);
    let meta = if linha.sem_login {
        div().text_color(Cores::espera()).child(tr!("Sem login"))
    } else if uso.bloqueado {
        div().text_color(Cores::vermelho()).child(com_maiuscula(&limite_atingido(linha.volta)))
    } else {
        div().child(com_maiuscula(&resumo_conta(&uso)))
    };
    // Toda conta se desconecta, a principal também: com uma só, é o jeito de trocar (dono,
    // 27/11/2026: "tem que dar pra desconectar a conta que tá usando").
    let menu = Some(menu_conta(linha.id.clone(), motor, popover, window, cx));
    CartaoDeLista::new(SharedString::from(format!("uso-conta-{}", linha.id)), linha.rotulo)
        .titulo_no_meio()
        .simbolo(Simbolo::Elemento(anel.into_any_element()))
        .subtitulo(meta)
        .acao_fixa(
            h_flex()
                .gap(r(2.))
                .children(menu.map(|m| {
                    // O "…" aparece no hover do cartão; com opacidade, o menu aberto não some
                    // quando o ponteiro sai dele.
                    div().opacity(0.).group_hover(GRUPO_DO_CARTAO, |s| s.opacity(1.)).child(m)
                }))
                .child(marca(escolhida)),
        )
        .on_click(move |_, window, cx| {
            let (janela, motor, popover) = &escolher;
            // Sem login, o popover sai para o login entrar no lugar.
            if motor.read(cx).conta_sem_login(&id) {
                let _ = popover.update(cx, |p, cx| p.dismiss(window, cx));
            }
            escolha_de_conta::escolher(janela, motor, Alvo::Padrao, &id, window, cx)
        })
}

/// O "…" de uma conta extra: desconectar (com a confirmação). Abre para cima, por dentro do
/// popover: um clique fora dele fecharia o popover junto.
fn menu_conta(
    id: String,
    motor: Entity<Motor>,
    popover: WeakEntity<PopoverState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    botao_icone(SharedString::from(format!("uso-conta-menu-{id}")), Lucide::Ellipsis, tr!("Mais opções da conta"), TamanhoBotao::Linha, window, cx)
        .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
            let (sair, id_sair, popover) = (motor.clone(), id.clone(), popover.clone());
            menu.item(
                PopupMenuItem::new(tr!("Desconectar…"))
                    .icon(Lucide::Unplug)
                    .danger(true)
                    .on_click(move |_, window, cx| {
                        let _ = popover.update(cx, |p, cx| p.dismiss(window, cx));
                        confirmar_desconectar(sair.clone(), id_sair.clone(), window, cx);
                    }),
            )
        })
}

/// O check à direita (o espaço fica reservado nas outras linhas).
fn marca(escolhida: bool) -> impl IntoElement + use<> {
    div().w(r(16.)).flex_none().when(escolhida, |s| {
        s.child(Icon::new(Lucide::Check).size(r(14.)).text_color(Cores::destaque_texto()))
    })
}

/// Qual linha leva a marca para a conta guardada na config ("" é a principal). Uma escolha que
/// não existe mais não marca nenhuma: o motor cai na de menor uso, mas sem trocar no limite.
fn linha_marcada(config: &str, ids: &[&str]) -> Option<String> {
    let escolha = if config.is_empty() { contas::PRINCIPAL } else { config };
    (escolha == contas::AUTOMATICA || ids.contains(&escolha)).then(|| escolha.to_string())
}

/// Inicial do e-mail ou, sem ele, do nome.
fn inicial(conta: &Conta) -> String {
    conta
        .email
        .chars()
        .chain(conta.nome.chars())
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into())
}

/// Nome do plano lido do uso ("Max 20x") ou, sem ele, o do `auth status`.
fn nome_do_plano(plano: Option<&Plano>, conta: &Conta) -> Option<String> {
    plano
        .and_then(|p| p.nome.clone())
        .or_else(|| (!conta.plano.is_empty()).then(|| com_maiuscula(&conta.plano)))
}

/// "Atualizado há 3 min" (ou que a última busca falhou, com a idade do número na dica), o botão de
/// atualizar agora e, no do Claude, o diálogo das contas. Uma linha só: eram duas, apertadas ao
/// lado dos botões. Sem leitura nenhuma, quem diz é o corpo. No Claude, "Atualizar" relê o cache e
/// busca na Anthropic; no Codex, relê os arquivos dele.
fn rodape(
    marca: Marca,
    medido_em: Option<i64>,
    sem_atualizar: bool,
    agora: i64,
    motor: Entity<Motor>,
    janela: WeakEntity<Janela>,
    popover: WeakEntity<PopoverState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let idade = medido_em.map(|_| com_maiuscula(&atualizado(medido_em, agora)));
    let (texto, dica) = if sem_atualizar { (Some(tr!("Não deu para atualizar").to_string()), idade) } else { (idade, None) };
    h_flex()
        .gap(r(4.))
        .child(div().flex_1().min_w_0().children(texto.map(|texto| {
            div()
                .id(("uso-idade", marca.indice()))
                .truncate()
                .metadado()
                .text_color(Cores::apagado())
                .child(texto)
                .when_some(dica, |s, dica| s.dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx)))
        })))
        .child(
            botao_fantasma(("uso-atualizar", marca.indice()), Some(Lucide::RotateCw.into()), tr!("Atualizar"), TamanhoBotao::Barra, window, cx)
                .on_click(move |_, _, cx| {
                    motor.update(cx, |m, cx| match marca {
                        Marca::Claude => m.atualizar_uso(cx),
                        Marca::Codex => m.reler_uso(cx),
                        Marca::Gemini => m.reler_uso_gemini(cx),
                        Marca::Linear | Marca::Agente(_) => {}
                    })
                }),
        )
        .when(marca == Marca::Claude, |s| {
            s.child(
                botao_fantasma("uso-contas", Some(Lucide::CircleUserRound.into()), tr!("Contas…"), TamanhoBotao::Barra, window, cx)
                    .on_click(move |_, window, cx| {
                        let _ = popover.update(cx, |p, cx| p.dismiss(window, cx));
                        let _ = janela.update(cx, |this, cx| this.dialogo_contas(window, cx));
                    }),
            )
        })
}

/// Abre o terminal com a instalação (se faltar) e o login do Codex.
fn botao_instalar(
    rotulo: SharedString,
    popover: WeakEntity<PopoverState>,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    botao_primario("uso-instalar-codex", Some(Lucide::Download.into()), rotulo, TamanhoBotao::Controle, window, cx)
        .on_click(move |_, window, cx| {
            let _ = popover.update(cx, |p, cx| p.dismiss(window, cx));
            instalar_codex();
        })
}

fn texto(conteudo: SharedString) -> impl IntoElement + use<> {
    div().metadado().text_color(Cores::tenue()).child(conteudo)
}

/// O que separa dois blocos do popover: só o vão em dobro, sem linha (os menus do dono não têm).
fn separador() -> impl IntoElement + use<> {
    div().flex_none().h(px(0.))
}

/// Porcentagem inteira mostrada (a cor da faixa segue o mesmo número).
fn porcentagem(fracao: f64) -> u32 {
    (fracao * 100.0).round().max(0.0) as u32
}

/// "renova em 2 h 13 min · 15:59", "renova em 2 dias 4 h · seg. às 03:59" ou "renovou às 12:59".
fn texto_renovacao(renova: Option<i64>, agora: i64) -> Option<String> {
    let renova = renova?;
    let hoje = local(agora).0;
    let instante = local(renova);
    if renova <= agora {
        return Some(tr!("renovou {quando}", quando = quando(instante, hoje)).to_string());
    }
    let horario = if instante.0 == hoje {
        format!("{:02}:{:02}", instante.2, instante.3)
    } else {
        quando(instante, hoje)
    };
    Some(tr!("renova em {duracao} · {horario}", duracao = duracao(renova.saturating_sub(agora)), horario = horario).to_string())
}

/// "No ritmo de agora, chega a 100% às 15:10" (ou "qui. às 09:40", na semana) quando isso cai
/// antes da renovação; "Dá até a renovação" quando não; nada sem leituras bastantes.
fn texto_previsao(previsao: Previsao, agora: i64) -> Option<String> {
    match previsao {
        Previsao::SemDado => None,
        Previsao::AteRenovar => Some(tr!("Dá até a renovação").into()),
        Previsao::Estoura(hora) => {
            Some(tr!("No ritmo de agora, chega a 100% {quando}", quando = quando(local(hora), local(agora).0)).to_string())
        }
    }
}

/// Tempo até renovar, arredondado para cima no minuto: "42 min", "2 h 13 min", "1 dia 15 h".
fn duracao(segundos: i64) -> String {
    let minutos = segundos.max(0).saturating_add(59) / 60;
    match minutos {
        m if m < 60 => format!("{m} min"),
        m if m < 24 * 60 => match m % 60 {
            0 => format!("{} h", m / 60),
            resto => format!("{} h {resto} min", m / 60),
        },
        m => {
            let (dias, horas) = (m / 1440, m % 1440 / 60);
            let dias = if dias == 1 { tr!("1 dia").to_string() } else { tr!("{dias} dias", dias = dias).to_string() };
            if horas == 0 { dias } else { format!("{dias} {horas} h") }
        }
    }
}

/// Valor em unidades mínimas no jeito brasileiro: 4232 em BRL com 2 casas vira "R$ 42,32".
fn dinheiro(minimo: i64, casas: u32, moeda: &str) -> String {
    let casas = casas.min(6);
    let base = 10_u64.pow(casas);
    // `unsigned_abs`: o `abs` de `i64::MIN` estoura.
    let (inteiro, fracao) = (minimo.unsigned_abs() / base, minimo.unsigned_abs() % base);
    let digitos = inteiro.to_string();
    let mut numero = String::new();
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i) % 3 == 0 {
            numero.push('.');
        }
        numero.push(c);
    }
    if casas > 0 {
        numero.push_str(&format!(",{fracao:0largura$}", largura = casas as usize));
    }
    let sinal = if minimo < 0 { "-" } else { "" };
    match moeda.to_ascii_uppercase().as_str() {
        "BRL" => format!("{sinal}R$ {numero}"),
        "USD" => format!("{sinal}US$ {numero}"),
        "EUR" => format!("{sinal}€ {numero}"),
        "GBP" => format!("{sinal}£ {numero}"),
        outra => format!("{sinal}{numero} {outra}"),
    }
}

/// Há quanto tempo o número foi medido (pelo `fetchedAtMs`, pelo último evento do Claude Code
/// ou pela linha do Codex).
fn atualizado(medido_em: Option<i64>, agora: i64) -> String {
    let Some(medido_em) = medido_em else {
        return tr!("ainda sem leitura do plano").into();
    };
    match agora.saturating_sub(medido_em).max(0) {
        s if s < 60 => tr!("atualizado agora").into(),
        s if s < 3600 => tr!("atualizado há {n} min", n = s / 60).to_string(),
        s if s < 86_400 => tr!("atualizado há {n} h", n = s / 3600).to_string(),
        s if s < 2 * 86_400 => tr!("atualizado há 1 dia").into(),
        s => tr!("atualizado há {n} dias", n = s / 86_400).to_string(),
    }
}

/// Dia (contado no fuso local desde 1970), dia da semana, hora e minuto de um instante Unix.
pub(super) fn local(segundos: i64) -> (i64, usize, i32, i32) {
    use chrono::{Datelike as _, Timelike as _};
    let local = crate::modelo::no_fuso_local(segundos);
    let dia = segundos.saturating_add(i64::from(local.offset().local_minus_utc())).div_euclid(86_400);
    (dia, local.weekday().num_days_from_sunday() as usize % 7, local.hour() as i32, local.minute() as i32)
}

/// "às 12:59", "amanhã às 12:59" ou "dom. às 03:59", visto do dia `hoje`.
pub(super) fn quando((dia, semana, hora, minuto): (i64, usize, i32, i32), hoje: i64) -> String {
    let horario = tr!("às {hora}", hora = format!("{hora:02}:{minuto:02}")).to_string();
    match dia - hoje {
        0 => horario,
        1 => tr!("amanhã {horario}", horario = horario).to_string(),
        -1 => tr!("ontem {horario}", horario = horario).to_string(),
        _ => format!("{} {horario}", crate::i18n::traduzir(crate::modelo::DIAS_CURTOS[(semana + 6) % 7])),
    }
}

#[cfg(test)]
mod testes {
    // Sem `use super::*`: o `gpui_kit::*` traz um `test` próprio que encobriria o da biblioteca.
    use super::{
        aneis_a_mostrar, atualizado, dinheiro, duracao, inicial, legenda_creditos, leitura_claude, leitura_codex,
        linha_marcada, nome_do_plano, porcentagem, quando, resumo_conta, texto_previsao, texto_renovacao,
    };
    use crate::{
        codex::Codex,
        contas::{self, Conta, Creditos, Parada, Plano, previsao::Previsao},
        motor::Uso,
        ui::painel_contas::valor_da_config,
    };

    fn conta(id: &str, nome: &str, email: &str, plano: &str) -> Conta {
        Conta {
            id: id.into(),
            nome: nome.into(),
            email: email.into(),
            plano: plano.into(),
        }
    }

    #[test]
    fn horario_de_renovacao_visto_de_hoje() {
        assert_eq!(quando((100, 6, 12, 59), 100), "às 12:59");
        assert_eq!(quando((101, 0, 3, 5), 100), "amanhã às 03:05");
        assert_eq!(quando((102, 1, 3, 59), 100), "seg. às 03:59");
        assert_eq!(quando((99, 5, 23, 0), 100), "ontem às 23:00");
        assert_eq!(duracao(42 * 60), "42 min");
        assert_eq!(duracao(2 * 3600 + 13 * 60 - 30), "2 h 13 min");
        assert_eq!(duracao(3 * 3600), "3 h");
        assert_eq!(duracao(39 * 3600), "1 dia 15 h");
        assert_eq!(duracao(2 * 86_400), "2 dias");
        assert_eq!(texto_renovacao(None, 0), None);
        let texto = texto_renovacao(Some(1_000_000 + 2 * 3600 + 13 * 60), 1_000_000).unwrap();
        assert!(texto.starts_with("renova em 2 h 13 min · "), "{texto}");
        assert!(texto_renovacao(Some(50), 100).unwrap().starts_with("renovou "));
    }

    #[test]
    fn textos_do_botao_e_da_lista() {
        let uso = Uso {
            cinco_horas: Some(0.07),
            semana: Some(0.38),
            ..Uso::default()
        };
        assert_eq!(porcentagem(0.07), 7);
        assert_eq!(leitura_claude(&uso, None, false, None, None).dica, "Claude · 5 h 7% · semana 38%");
        assert_eq!(resumo_conta(&uso), "5 h 7% · semana 38%");
        // A janela sem leitura fica de fora, como no menu de conta.
        assert_eq!(resumo_conta(&Uso { semana: Some(0.73), ..Uso::default() }), "semana 73%");
        assert_eq!(resumo_conta(&Uso::default()), "uso ainda não lido");
        // Cada anel só com a conta do serviço conectada (item 5 da rodada de 23/11).
        let com_uso = leitura_codex(Some(&Codex { uso: Uso { semana: Some(0.5), ..Uso::default() }, ..Codex::default() }), true);
        assert!(com_uso.em_uso());
        assert_eq!(aneis_a_mostrar(true, true, &com_uso), (true, true));
        assert_eq!(aneis_a_mostrar(false, true, &com_uso), (false, true), "sem conta do Claude, o anel dele some");
        assert_eq!(aneis_a_mostrar(true, false, &com_uso), (true, false), "uso lido de antes, mas sem conta do Codex");
        assert_eq!(aneis_a_mostrar(false, false, &com_uso), (false, false), "sem conta nenhuma, sem anel (e sem reserva)");
        assert_eq!(aneis_a_mostrar(true, true, &leitura_codex(None, true)), (true, false), "o Codex sem uso lido continua de fora");
        // O Codex sem instalar (ou ainda sendo lido) fica apagado, mas aparece.
        let ausente = leitura_codex(None, true);
        assert_eq!(ausente.dica, "Codex · não instalado");
        assert!(ausente.apagado);
        assert!(leitura_codex(None, false).apagado);
        assert_eq!(leitura_codex(None, false).dica, "Codex · lendo o uso…");
        let vazio = Codex::default();
        assert_eq!(leitura_codex(Some(&vazio), true).dica, "Codex · sem leitura do uso");
        assert!(!leitura_codex(Some(&vazio), true).apagado);
        let so_semana = Codex {
            uso: Uso { semana: Some(0.75), ..Uso::default() },
            ..Codex::default()
        };
        assert_eq!(leitura_codex(Some(&so_semana), true).dica, "Codex · semana 75%");
        // Só janelas diária e mensal: a maior vai no anel de fora e na dica.
        let outras = Codex {
            outras: vec![("Mês".into(), 0.3, None), ("Dia".into(), 0.8, None)],
            ..Codex::default()
        };
        let leitura = leitura_codex(Some(&outras), true);
        assert_eq!((leitura.fora, leitura.dentro), (Some(0.8), None));
        assert_eq!(leitura.dica, "Codex · dia 80%");
        let sem_limites = Codex { sem_limites: true, ..Codex::default() };
        assert_eq!(leitura_codex(Some(&sem_limites), true).dica, "Codex · sem limites do plano");
        assert_eq!(atualizado(None, 100), "ainda sem leitura do plano");
        assert_eq!(atualizado(Some(1000), 1030), "atualizado agora");
        assert_eq!(atualizado(Some(1000), 1000 + 3 * 60 + 10), "atualizado há 3 min");
        assert_eq!(atualizado(Some(0), 2 * 3600), "atualizado há 2 h");
    }

    #[test]
    fn no_limite_o_anel_fica_cheio_e_a_dica_diz_quando_volta() {
        let uso = Uso {
            cinco_horas: Some(1.0),
            bloqueado: true,
            ..Uso::default()
        };
        let leitura = leitura_claude(&uso, None, false, None, None);
        assert!(leitura.bloqueado);
        assert_eq!(leitura.dica, "Claude · limite atingido");
        let volta = leitura_claude(&uso, None, false, Some(crate::modelo::agora()), None);
        assert!(volta.dica.starts_with("Claude · limite atingido, volta às "), "{}", volta.dica);
    }

    #[test]
    fn previsao_na_dica_do_anel_e_na_linha_da_janela() {
        let uso = Uso {
            cinco_horas: Some(0.45),
            semana: Some(0.38),
            ..Uso::default()
        };
        // Sem previsão de estouro, o anel e a dica ficam como sempre.
        let calmo = leitura_claude(&uso, None, false, None, None);
        assert!(!calmo.atencao);
        assert_eq!(calmo.dica, "Claude · 5 h 45% · semana 38%");
        // Estoura antes de renovar: âmbar mesmo em 45%, e a dica diz a hora.
        let agora = crate::modelo::agora() as i64;
        let aperto = leitura_claude(&uso, None, false, None, Some(agora + 600));
        assert!(aperto.atencao);
        assert!(aperto.dica.starts_with("Claude · 5 h 45% · semana 38% · no ritmo de agora, 100% "), "{}", aperto.dica);
        // No limite, quem fala é o limite.
        let cheio = Uso { bloqueado: true, ..uso };
        let leitura = leitura_claude(&cheio, None, false, None, Some(agora + 600));
        assert!(!leitura.atencao);
        assert_eq!(leitura.dica, "Claude · limite atingido");
        assert_eq!(texto_previsao(Previsao::SemDado, 100), None);
        assert_eq!(texto_previsao(Previsao::AteRenovar, 100).as_deref(), Some("Dá até a renovação"));
        let texto = texto_previsao(Previsao::Estoura(1_000_000 + 1800), 1_000_000).unwrap();
        assert!(texto.starts_with("No ritmo de agora, chega a 100% "), "{texto}");
        assert!(texto.contains("às "), "{texto}");
    }

    #[test]
    fn linha_marcada_para_cada_config() {
        let ids = [contas::PRINCIPAL, "extra1", "extra2"];
        // Vazio é a principal; "auto" marca a automática; um id marca a própria conta.
        assert_eq!(linha_marcada("", &ids).as_deref(), Some(contas::PRINCIPAL));
        assert_eq!(linha_marcada(contas::PRINCIPAL, &ids).as_deref(), Some(contas::PRINCIPAL));
        assert_eq!(linha_marcada(contas::AUTOMATICA, &ids).as_deref(), Some(contas::AUTOMATICA));
        assert_eq!(linha_marcada("extra2", &ids).as_deref(), Some("extra2"));
        // Conta que saiu do cadastro: nenhuma linha marcada.
        assert_eq!(linha_marcada("sumiu", &ids), None);
        // Escolher uma linha grava um valor que volta a marcar a mesma linha.
        for id in ids.iter().copied().chain([contas::AUTOMATICA]) {
            assert_eq!(linha_marcada(&valor_da_config(id), &ids).as_deref(), Some(id));
        }
    }

    #[test]
    fn selo_e_dica_da_conta_em_uso() {
        let uso = Uso {
            cinco_horas: Some(0.07),
            semana: Some(0.38),
            ..Uso::default()
        };
        let principal = conta(contas::PRINCIPAL, "Principal", "", "");
        let extra = conta("x1", "victor", "victor@exemplo.com", "max");
        // Uma conta só: nem selo nem conta na dica.
        assert_eq!(leitura_claude(&uso, None, false, None, None).selo, None);
        let leitura = leitura_claude(&uso, Some(&principal), false, None, None);
        assert_eq!(leitura.dica, "Claude · conta Principal · 5 h 7% · semana 38%");
        assert_eq!(leitura.selo.as_deref(), Some("P"));
        let leitura = leitura_claude(&uso, Some(&extra), true, None, None);
        assert_eq!(leitura.dica, "Claude · conta victor (automática) · 5 h 7% · semana 38%");
        assert_eq!(leitura.selo.as_deref(), Some("V"));
        assert_eq!(inicial(&conta("x2", "", "", "")), "?");
        assert_eq!(inicial(&conta("x3", "Conta 3", "_ana@exemplo.com", "")), "A");
        // O plano lido do uso vale mais que o do `auth status`.
        let lido = Plano { nome: Some("Max 20x".into()), ..Plano::default() };
        assert_eq!(nome_do_plano(Some(&lido), &extra).as_deref(), Some("Max 20x"));
        assert_eq!(nome_do_plano(None, &extra).as_deref(), Some("Max"));
        assert_eq!(nome_do_plano(Some(&Plano::default()), &principal), None);
    }

    #[test]
    fn dinheiro_com_a_moeda_certa() {
        assert_eq!(dinheiro(4232, 2, "BRL"), "R$ 42,32");
        assert_eq!(dinheiro(123_456_789, 2, "BRL"), "R$ 1.234.567,89");
        assert_eq!(dinheiro(5, 2, "usd"), "US$ 0,05");
        assert_eq!(dinheiro(1000, 0, "JPY"), "1.000 JPY");
        assert_eq!(dinheiro(-150, 2, "EUR"), "-€ 1,50");
        // Valor absurdo não derruba o desenho.
        assert_eq!(dinheiro(i64::MIN, 2, "BRL"), "-R$ 92.233.720.368.547.758,08");
        assert_eq!(atualizado(Some(i64::MIN), 100), "atualizado há 106751991167300 dias");
        assert_eq!(duracao(i64::MAX), "106751991167300 dias 15 h");
    }

    #[test]
    fn creditos_no_limite_e_sem_creditos() {
        let creditos = |limite: Option<i64>, parada: Option<Parada>| Creditos {
            usados: 10_000,
            limite,
            moeda: "BRL".into(),
            casas: 2,
            parada,
        };
        let no_limite = legenda_creditos(&creditos(Some(10_000), Some(Parada::LimiteDoMes)));
        assert_eq!(no_limite, (Some(1.0), "limite do mês de R$ 100,00 atingido".into(), true));
        let sem_limite = legenda_creditos(&creditos(None, Some(Parada::LimiteDoMes)));
        assert_eq!(sem_limite, (Some(1.0), "limite do mês atingido".into(), true));
        let acabou = legenda_creditos(&creditos(None, Some(Parada::SemCreditos)));
        assert_eq!(acabou, (Some(1.0), "sem créditos".into(), true));
        let desligados = legenda_creditos(&creditos(Some(20_000), Some(Parada::Desligados)));
        assert_eq!(desligados, (None, "usados no mês · desligados agora".into(), false));
        let metade = legenda_creditos(&creditos(Some(20_000), None));
        assert_eq!(metade, (Some(0.5), "50% do limite do mês de R$ 200,00".into(), false));
        let livre = legenda_creditos(&creditos(None, None));
        assert_eq!(livre, (None, "usados no mês · sem limite".into(), false));
    }

    #[test]
    fn junta_ficando_com_a_medicao_mais_recente() {
        let guardado = Uso {
            cinco_horas: Some(0.07),
            semana: Some(0.38),
            renova_5h: Some(5000),
            renova_semana: Some(9000),
            medido_em: Some(1000),
            ..Uso::default()
        };
        let evento = Uso {
            cinco_horas: Some(0.10),
            renova_5h: Some(5000),
            medido_em: Some(2000),
            bloqueado: true,
            ..Uso::default()
        };
        // O evento é mais novo: a janela de 5 h vem dele e a semana fica a do arquivo.
        let junto = guardado.juntar(evento, 2000);
        assert_eq!(junto.cinco_horas, Some(0.10));
        assert_eq!(junto.semana, Some(0.38));
        assert_eq!(junto.renova_semana, Some(9000));
        assert_eq!(junto.medido_em, Some(2000));
        assert!(!junto.bloqueado);
        // Uma leitura mais velha do arquivo não desfaz o que veio depois.
        assert_eq!(junto.juntar(guardado, 2000), junto);
        // Passou a hora de renovar: a janela de 5 h volta a zero.
        let renovado = junto.juntar(Uso::default(), 6000);
        assert_eq!(renovado.cinco_horas, Some(0.0));
        assert_eq!(renovado.semana, Some(0.38));
    }
}

impl Janela {
    /// O uso na barra de baixo (Linear, 25/11/2026): cada agente numa pílula com o anel, o nome e
    /// o número curto ("Claude 42%", "Codex até 12:30"); o popover é o mesmo do canto e abre para
    /// cima. Os mesmos agentes que os anéis do canto mostrariam.
    pub(super) fn pilulas_de_uso(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(motor) = self.motor.clone() else {
            return Vec::new();
        };
        let janela = cx.entity().downgrade();
        let (claude, codex, gemini, [com_claude, com_codex, com_gemini]) = {
            let m = motor.read(cx);
            let conta = m.conta_padrao();
            let varias = (m.contas.len() > 1).then_some(&conta);
            (
                leitura_claude(
                    &m.uso_da_conta(&conta.id),
                    varias,
                    m.config.conta == contas::AUTOMATICA,
                    m.limite_vence(&conta.id),
                    m.previsao_da_conta(&conta.id).cinco_horas.estoura(),
                ),
                leitura_codex(m.codex.as_ref(), m.codex_lido),
                leitura_gemini(m.gemini.as_ref()),
                {
                    let (claude, codex) =
                        aneis_a_mostrar(m.claude_conectado(), m.codex_conectado(), &leitura_codex(m.codex.as_ref(), m.codex_lido));
                    crate::opcoes::aneis_escolhidos(
                        [claude, codex, leitura_gemini(m.gemini.as_ref()).em_uso()],
                        [m.config.anel_claude, m.config.anel_codex, m.config.anel_gemini],
                    )
                },
            )
        };
        let mut pilulas = Vec::new();
        for (marca, leitura, mostrar) in [(Marca::Claude, claude, com_claude), (Marca::Codex, codex, com_codex), (Marca::Gemini, gemini, com_gemini)] {
            if mostrar {
                pilulas.push(popover_pilula(marca, leitura, motor.clone(), janela.clone()).into_any_element());
            }
        }
        pilulas
    }

    /// "Limite até 12:30" quando o agente está no limite do plano (o grupo Revisão dos Detalhes).
    pub(super) fn limite_do_agente(&self, agente: crate::modelo::Agente, cx: &App) -> Option<String> {
        let m = self.motor.as_ref()?.read(cx);
        let leitura = match agente {
            crate::modelo::Agente::Claude => {
                let conta = m.conta_padrao();
                leitura_claude(&m.uso_da_conta(&conta.id), None, false, m.limite_vence(&conta.id), None)
            }
            crate::modelo::Agente::Codex => leitura_codex(m.codex.as_ref(), m.codex_lido),
            crate::modelo::Agente::Gemini => leitura_gemini(m.gemini.as_ref()),
            // Os ACP novos não dizem a cota do plano.
            _ => return None,
        };
        leitura.bloqueado.then(|| match leitura.curto() {
            c if c.starts_with("até") => format!("Limite {c}"),
            _ => "No limite do plano".to_string(),
        })
    }

    /// O contexto do chat aberto na barra de baixo: o anel e "Contexto 50%". O clique abre o uso
    /// da conversa (o custo, o modelo e o Compactar), o mesmo popover que o anel da caixa abria:
    /// com a barra à vista, a caixa não repete o número (dono, 27/11/2026: "faz o de baixo ser
    /// clicável").
    pub(super) fn pilula_do_contexto(&self, m: &Motor, cx: &Context<Self>) -> Option<AnyElement> {
        // Com as Ideias ou os Bots na frente não há conversa à vista de quem ser o contexto.
        if self.tela_na_frente() {
            return None;
        }
        let chat = self.selecionado.as_deref().and_then(|id| m.chat(id))?;
        let usados = chat.contexto?;
        let (fracao, numero, janela) = super::composer::uso_do_contexto(usados, chat.janela, chat.modelo_atual.as_deref());
        let dica: SharedString = tr!(
            "Contexto da conversa aberta: {usados} de {janela}",
            usados = super::composer::milhares(usados),
            janela = super::composer::tokens(janela)
        );
        let pilula = PilulaDoContexto { fracao, numero, dica, aberto: false };
        // O Compactar age no painel que mostra o chat; sem painel com ele, a pílula só informa.
        match self.paineis.iter().find(|p| p.chat.as_deref() == Some(chat.id.as_str())) {
            Some(painel) => Some(self.popover_do_contexto("pop-contexto-barra", Anchor::BottomLeft, pilula, chat.id.clone(), painel.id, cx)),
            None => Some(pilula.into_any_element()),
        }
    }
}

/// A pílula "Contexto 50%" da barra de baixo, gatilho do popover do uso da conversa.
#[derive(IntoElement)]
struct PilulaDoContexto {
    fracao: f32,
    numero: u32,
    dica: SharedString,
    aberto: bool,
}

impl Selectable for PilulaDoContexto {
    fn selected(mut self, selected: bool) -> Self {
        self.aberto = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.aberto
    }
}

impl RenderOnce for PilulaDoContexto {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let dica = self.dica;
        h_flex()
            .id("barra-contexto")
            .flex_none()
            .h(r(24.))
            // A pílula do protótipo Linear (25/11/2026): no preto, 8 e 10 dos lados, 7 entre
            // as partes.
            .pl(esp::E8)
            .pr(crate::tema::linear::USO_DIREITA)
            .gap(crate::tema::linear::USO_VAO)
            .rounded(crate::tema::raio::de(24.))
            .cursor_pointer()
            .text_size(r(12.))
            .bg(Cores::preto())
            .when(self.aberto, |s| s.bg(Cores::preto().blend(Cores::forte().opacity(0.10))))
            .when(!self.aberto, |s| {
                s.hover(|s| s.bg(Cores::preto().blend(Cores::forte().opacity(0.05))))
                    .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
            })
            .child(Anel::new("barra-contexto-anel", self.fracao).diametro(14.).espessura(2.).inteiro().cor(Cores::destaque_texto()))
            .child(div().text_color(Cores::texto_da_fala()).child(tr!("Contexto")))
            .child(div().tabular().text_color(Cores::tenue()).child(format!("{}%", self.numero)))
    }
}

/// A pílula de uso da barra de baixo e o popover com os detalhes, que abre para cima.
fn popover_pilula(marca: Marca, leitura: Leitura, motor: Entity<Motor>, janela: WeakEntity<Janela>) -> impl IntoElement + use<> {
    popover(("uso-pilula-popover", marca.indice()))
        .anchor(Anchor::BottomLeft)
        .offset(px(8.))
        .trigger(PilulaDeUso { marca, leitura, aberto: false })
        .content(move |_, window, cx| {
            let popover = cx.entity();
            if marca == Marca::Claude {
                vigiar_uso(&motor, window, cx);
            }
            let teto = window.viewport_size().height - px(120.);
            div()
                .id("uso-pilula-rolagem")
                .max_h(teto)
                .overflow_y_scroll()
                .child(detalhes(marca, motor.clone(), janela.clone(), popover, window, cx))
        })
}

#[derive(IntoElement)]
struct PilulaDeUso {
    marca: Marca,
    leitura: Leitura,
    aberto: bool,
}

impl Selectable for PilulaDeUso {
    fn selected(mut self, selected: bool) -> Self {
        self.aberto = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.aberto
    }
}

impl RenderOnce for PilulaDeUso {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let l = self.leitura;
        let curto = l.curto();
        let dica = SharedString::from(l.dica.clone());
        let id = self.marca.indice();
        h_flex()
            .id(("uso-pilula", id))
            .flex_none()
            .h(r(24.))
            // A pílula do protótipo Linear (25/11/2026): no preto, 8 e 10 dos lados, 7 entre as
            // partes.
            .pl(esp::E8)
            .pr(crate::tema::linear::USO_DIREITA)
            .gap(crate::tema::linear::USO_VAO)
            .rounded(crate::tema::raio::de(24.))
            .cursor_pointer()
            .text_size(r(12.))
            .bg(Cores::preto())
            .when(self.aberto, |s| s.bg(Cores::preto().blend(Cores::forte().opacity(0.10))))
            .when(!self.aberto, |s| {
                s.hover(|s| s.bg(Cores::preto().blend(Cores::forte().opacity(0.05))))
                    .dica_no_ponteiro(move |window, cx| Tooltip::new(dica.clone()).build(window, cx))
            })
            // Sem leitura, só o nome apagado: o anel vazio dizia "0%".
            .when(!curto.is_empty(), |s| {
                s.child(
                    AnelDeUso::new(("uso-pilula-anel", id), self.marca, l.fora.map(|f| f as f32))
                        .semana(l.dentro.map(|f| f as f32))
                        .diametro(14.)
                        .sem_marca()
                        .bloqueado(l.bloqueado)
                        .apagado(l.apagado)
                        .atencao(l.atencao),
                )
            })
            .child(div().text_color(if curto.is_empty() { Cores::apagado() } else { Cores::texto_da_fala() }).child(self.marca.nome()))
            .when(!curto.is_empty(), |s| s.child(div().tabular().text_color(if l.bloqueado { Cores::ambar() } else { Cores::tenue() }).child(curto)))
    }
}
