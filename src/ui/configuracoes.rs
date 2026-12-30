//! As Configurações: valem para as conversas que não escolheram outra coisa e gravam na hora. A
//! coluna da esquerda tem as partes e a busca; o lado direito, os grupos de linhas da parte à vista
//! (o texto à esquerda e o controle à direita; no diálogo estreito, os largos descem). As Animações,
//! o zoom e as Atualizações valem para o app todo (ficam em `interface.json` e em
//! `atualizacoes.json`).
//!
//! O que cada parte mostra está em `partes`, a busca em `busca`, os atalhos em `teclas`, o que volta
//! ao padrão e o que se leva a outro computador em `padrao`. Aqui ficam a janela, as Cores, a Revisão
//! e as contas e versões das IAs.

use std::rc::Rc;

use gpui_kit::component::{
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    input::{InputEvent, InputState, Paste},
    slider::{Slider, SliderEvent, SliderState},
    Disableable as _, Icon, Size, Sizable as _, WindowExt as _, h_flex,
    menu::{DropdownMenu, PopupMenuItem},
    spinner::Spinner,
    tooltip::{ManagedTooltipExt as _, Tooltip},
    v_flex,
};
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{
    atalhos::{self, ParaACaixa},
    busca_conversa::BuscarNaConversa,
    componentes::{
        Chip, Contador, GatilhoChip, GrupoDeOpcoes, LinhaDeOpcao, Marca, Simbolo, TamanhoBotao, TamanhoChip, botao_fantasma, botao_icone,
        campo_de_busca_pequeno, item_descrito,
    },
    dialogos::estreito,
    movimento::{self, Animacoes},
    zoom,
};
use crate::{
    atualizacao::{self, Acompanhando, Atualizacoes},
    claude::{self, Atualizacao, Versao},
    modelo::{Agente, Config},
    motor::{self, Motor},
    paleta::{Cor, FundoVivo, PERSONALIZADO, Paleta, TEMAS},
    tema::{Cores, Lucide, dentro_da_borda, esp, linear, r, raio, tam},
    versoes_agentes::{self, Publicadas},
};

mod agentes_fora;
mod busca;
mod celular;
mod instrucoes;
mod padrao;
mod partes;
mod teclas;

use partes::{Bloco, Parte, Tela, linha, opcoes_de_modelo};

/// "100%": o rótulo de um tamanho em relação ao resto.
const SUFIXO_DE_PORCENTO: &str = "%";

/// O que a linha do grupo Claude Code diz, e se o Atualizar dá para clicar.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LinhaDoClaude {
    /// A primeira linha: a versão instalada, ou o que está acontecendo agora.
    pub texto: String,
    /// O spinner antes do texto.
    pub andando: bool,
    /// O que o `claude update` respondeu, linha por linha.
    pub resposta: Vec<String>,
    /// A resposta foi de erro: ela vai em âmbar.
    pub falhou: bool,
    /// Por que o Atualizar não dá para clicar agora (`None`: dá).
    pub espera: Option<String>,
}

/// Por que o Atualizar não dá para clicar agora (`None`: dá): ele já está rodando, ou há chats do
/// agente trabalhando (a atualização troca o binário no disco).
pub(super) fn espera_da_atualizacao(andando: bool, a_caminho: usize) -> Option<String> {
    if andando {
        Some(tr!("A atualização está rodando").to_string())
    } else if a_caminho > 0 {
        Some(if a_caminho == 1 {
            tr!("1 conversa está trabalhando ou com mensagem na fila: o Atualizar espera terminar").to_string()
        } else {
            tr!("{n} conversas estão trabalhando ou com mensagem na fila: o Atualizar espera terminarem", n = a_caminho).to_string()
        })
    } else {
        None
    }
}

/// Se o agente está com login: o Vitral sabe do Claude (as contas), do Codex (o `codex login
/// status`) e do Gemini (o uso lido); dos ACP, não.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Login {
    Com,
    Sem,
    NaoSabe,
}

/// O estado de uma IA na lista de Agentes: o texto curto e se pede atenção (azul-claro).
struct EstadoDaIa {
    instalada: bool,
    texto: String,
    atencao: bool,
}

/// "Versão 2.1.328 · com login · nova 2.1.330", "Instalado · sem login", "Não instalado". No
/// jeito do painel de providers do T3 Code ("Authenticated", "Not authenticated", "Update
/// available"), em uma linha: o que falta para usar (o login) pede atenção; a versão nova, não
/// (o Atualizar está na parte do agente).
fn texto_do_estado(instalada: bool, versao: Option<Versao>, login: Login, nova: Option<Versao>) -> EstadoDaIa {
    if !instalada {
        return EstadoDaIa { instalada, texto: tr!("Não instalado").to_string(), atencao: false };
    }
    let mut partes = vec![match versao {
        Some(v) => tr!("Versão {versao}", versao = versoes_agentes::texto(v)).to_string(),
        None => tr!("Instalado").to_string(),
    }];
    match login {
        Login::Com => partes.push(tr!("com login").to_string()),
        Login::Sem => partes.push(tr!("sem login").to_string()),
        Login::NaoSabe => {}
    }
    if let Some(n) = nova {
        partes.push(tr!("nova {versao}", versao = versoes_agentes::texto(n)).to_string());
    }
    EstadoDaIa { instalada, texto: partes.join(" · "), atencao: login == Login::Sem }
}

/// O estado de uma IA lido do motor e das versões publicadas.
fn estado_da_ia(motor: &Motor, agente: Agente, publicadas: Publicadas) -> EstadoDaIa {
    let login = match motor.login_do_agente(agente) {
        Some(true) => Login::Com,
        Some(false) => Login::Sem,
        None => Login::NaoSabe,
    };
    match agente {
        Agente::Claude => {
            let instalada = motor.versao_claude.is_some() || crate::claude::binario_claude().is_file();
            texto_do_estado(instalada, motor.versao_claude, login, versoes_agentes::nova(motor.versao_claude, publicadas.claude))
        }
        Agente::Codex => {
            let versao = motor.cli(agente).versao.flatten();
            texto_do_estado(agente.instalado(), versao, login, versoes_agentes::nova(versao, publicadas.codex))
        }
        Agente::Gemini => texto_do_estado(agente.instalado(), motor.cli(agente).versao.flatten(), login, None),
        outro => texto_do_estado(outro.instalado(), motor.versoes_acp.get(&outro).copied().flatten(), login, None),
    }
}

/// A linha do Claude Code: a versão que os turnos abrem e o estado do `claude update`. O botão
/// espera os chats porque a atualização troca o binário no disco (e no Windows ela nem roda com o
/// `claude.exe` em uso); quem está no meio de um turno continua no processo que já abriu.
pub(super) fn linha_do_claude(
    versao: Option<Versao>,
    a_caminho: usize,
    andando: bool,
    resposta: Option<&Atualizacao>,
) -> LinhaDoClaude {
    let texto = match (andando, versao) {
        (true, _) => tr!("Rodando o claude update…").to_string(),
        (false, Some(v)) => tr!("{versao} · a versão usada nas respostas", versao = motor::texto_da_versao(v)).to_string(),
        // Sem a versão o Atualizar continua valendo: ele abre o mesmo `claude` dos turnos.
        (false, None) => tr!("Não deu para ler a versão instalada").to_string(),
    };
    let mut linhas: Vec<String> = resposta.map(|r| r.linhas.clone()).unwrap_or_default();
    if resposta.is_some_and(claude::instalou_versao_nova) {
        linhas.push(tr!("A versão nova vale na próxima resposta, sem reiniciar o Vitral.").to_string());
    }
    let espera = espera_da_atualizacao(andando, a_caminho);
    LinhaDoClaude { texto, andando, resposta: linhas, falhou: resposta.is_some_and(|r| !r.ok), espera }
}

/// A altura do corpo das Configurações, a 100%: a coluna das partes fica parada e só o lado
/// direito rola, sem o diálogo mudar de tamanho a cada parte.
const ALTURA_DAS_CONFIGURACOES: f32 = 620.;
/// O que o diálogo gasta fora do corpo (o cabeçalho, o respiro de baixo e a margem até a borda da
/// janela), a 100%: o corpo nunca passa da janela menos isto.
const FOLGA_DO_DIALOGO: f32 = 80.;
/// O corpo não fica menor que isto (a 100%), por menor que seja a janela.
const MENOR_CORPO: f32 = 240.;

/// A altura do corpo das Configurações, em pixels: a de sempre (`cheia`), ou, com a janela baixa
/// (a 150% o corpo de 520 passava da altura dela, e a roda rolava o diálogo inteiro), o que sobra
/// da janela depois da `folga`; nunca menos que `minimo`. Com o corpo menor que o conteúdo, só a
/// coluna da parte rola.
fn altura_do_corpo(janela: f32, cheia: f32, folga: f32, minimo: f32) -> f32 {
    cheia.min(janela - folga).max(minimo)
}
/// A largura do diálogo, a 100%: mais largo que o G, com a coluna das partes e as opções lado a lado.
pub(super) const LARGURA_DAS_CONFIGURACOES: f32 = 860.;
/// Uma linha da coluna das partes e o vão entre duas turmas, a 100%.
const ALTURA_DA_PARTE: f32 = 26.;
const VAO_DAS_TURMAS: f32 = 8.;
/// Por quanto tempo o Restaurar oferece o Desfazer.
const TEMPO_DE_DESFAZER: std::time::Duration = std::time::Duration::from_secs(10);

thread_local! {
    /// A última parte à vista: as Configurações reabrem nela, até o Vitral fechar.
    static ULTIMA_PARTE: std::cell::Cell<Parte> = const { std::cell::Cell::new(Parte::Geral) };
}

/// Os dados do navegador do Vitral (os logins, os cookies): guardados, ou o Apagar em andamento.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DadosDoNavegador {
    Guardados,
    Apagando,
    Apagados,
}

/// O que o Restaurar (ou o Importar) trocou há pouco, para o Desfazer.
struct Volta {
    /// A parte restaurada; `None`, todas.
    onde: Option<Parte>,
    antes: Config,
}

pub struct Configuracoes {
    motor: Entity<Motor>,
    /// A janela, para o que abre fora daqui: o seletor da pasta dos chats novos e a lista dos
    /// servidores MCP (os dois saíram do menu do logo em 24/11/2026 e moram aqui).
    janela: WeakEntity<super::Janela>,
    parte: Parte,
    /// A parte dos Bots (a lista e os campos), feita quando ela abre a primeira vez, e o bot que
    /// vem escolhido (quem abriu as Configurações por um bot).
    bots: Option<Entity<super::bots::TelaDoTime>>,
    bot_pedido: Option<String>,
    /// As versões mais novas publicadas, quando a consulta responde.
    publicadas: Publicadas,
    /// O que o Testar da notificação deu, depois do clique.
    teste_da_notificacao: Option<Result<(), String>>,
    /// Os microfones do sistema, quando a leitura de fundo responde (perguntar aos drivers pode
    /// demorar). Só onde o Vitral escolhe a entrada.
    microfones: Vec<crate::voz::EntradaDeAudio>,
    /// O diagnóstico acabou de ser copiado.
    diagnostico_copiado: bool,
    /// O que se busca: com texto, os achados tomam o lugar da parte.
    busca: Entity<InputState>,
    /// No diálogo estreito, onde a coluna só tem os ícones, a lupa troca o título pelo campo.
    busca_aberta: bool,
    /// O foco de quem clicou no vazio: o Ctrl+F e o Esc continuam sendo daqui.
    foco: FocusHandle,
    instalados: partes::Instalados,
    /// O atalho que espera uma tecla.
    captura: Option<teclas::Captura>,
    volta: Option<Volta>,
    geracao_da_volta: u32,
    /// O que o Copiar ou o Importar das configurações deu, depois do clique.
    aviso_da_copia: Option<Result<SharedString, SharedString>>,
    dados_do_navegador: DadosDoNavegador,
    celular: Entity<crate::celular::Celular>,
    tela_do_celular: celular::TelaDoCelular,
    /// A parte acabou de trocar: ela entra deslizando do lado para onde se foi (o desenho seguinte
    /// leva, e zera).
    entra_de: Option<movimento::De>,
    _observa: [Subscription; 4],
    _atualizacoes: Subscription,
    /// Aberta, o download conta o progresso (no máximo 2 vezes por segundo).
    _acompanhando: Option<Acompanhando>,
    /// Os seletores de cor e as faixas de contraste das Cores, feitos na primeira vez que a
    /// Aparência abre (o seletor precisa da janela).
    cores: Option<ControlesDeCor>,
    /// O que o Copiar ou o Importar do tema acabou de fazer (some em 2,5 s).
    aviso_do_tema: Option<SharedString>,
    geracao_do_aviso: u32,
}

/// Os controles das Cores que têm estado.
struct ControlesDeCor {
    destaque: Entity<ColorPickerState>,
    fundo: Entity<ColorPickerState>,
    lista_destaque: Entity<ColorPickerState>,
    lista_fundo: Entity<ColorPickerState>,
    contraste: Entity<SliderState>,
    lista_contraste: Entity<SliderState>,
    _assinaturas: Vec<Subscription>,
}

/// Qual das quatro cores um seletor muda.
#[derive(Clone, Copy)]
enum CampoDeCor {
    Destaque,
    Fundo,
    ListaDestaque,
    ListaFundo,
}

impl CampoDeCor {
    fn em(self, p: &mut Paleta) -> &mut Cor {
        match self {
            CampoDeCor::Destaque => &mut p.destaque,
            CampoDeCor::Fundo => &mut p.fundo,
            CampoDeCor::ListaDestaque => &mut p.lista.destaque,
            CampoDeCor::ListaFundo => &mut p.lista.fundo,
        }
    }
}

fn hsla_de(cor: Cor) -> Hsla {
    rgb(cor.0).into()
}

fn cor_de(cor: Hsla) -> Cor {
    let c = Rgba::from(cor);
    let canal = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    Cor((canal(c.r) << 16) | (canal(c.g) << 8) | canal(c.b))
}

/// A gravação do tema que espera o arrasto parar: só a última grava.
static GRAVACAO_DO_TEMA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

impl Configuracoes {
    pub fn new(
        motor: Entity<Motor>,
        celular: Entity<crate::celular::Celular>,
        janela: WeakEntity<super::Janela>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let busca = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar")));
        let _observa = [
            cx.observe(&motor, |_, _, cx| cx.notify()),
            cx.observe(&celular, |_, _, cx| cx.notify()),
            // O código da tela só vale com ela aberta.
            cx.on_release(|este, cx| este.sair_do_celular(cx)),
            cx.subscribe_in(&busca, window, |este, busca, evento, window, cx| match evento {
                InputEvent::Change => {
                    este.captura = None;
                    cx.notify();
                }
                // O Enter vai à parte de nome procurado.
                InputEvent::PressEnter { .. } => {
                    let termos = busca::palavras(&busca.read(cx).value());
                    if let Some(parte) = Parte::procuraveis().find(|p| busca::pelo_nome(*p, &termos)) {
                        este.ir_para(parte, window, cx);
                    }
                }
                _ => {}
            }),
        ];
        let _atualizacoes = cx.observe_global::<Atualizacoes>(|_, cx| cx.notify());
        let _acompanhando = atualizacao::acompanhar_progresso(cx);
        // A linha do Claude Code mostra a versão instalada: ela pode ter mudado por fora (ou pelo
        // próprio Atualizar, numa abertura anterior) desde a leitura da abertura do app.
        motor.update(cx, |m, cx| m.reler_versao_claude(cx));
        if crate::voz::ESCOLHE_A_ENTRADA {
            cx.spawn(async move |vista, cx| {
                let microfones = cx.background_spawn(async { crate::voz::entradas() }).await;
                let _ = vista.update(cx, |vista, cx| {
                    vista.microfones = microfones;
                    cx.notify();
                });
            })
            .detach();
        }
        Self {
            motor,
            janela,
            parte: ULTIMA_PARTE.get(),
            bots: None,
            bot_pedido: None,
            publicadas: versoes_agentes::guardadas().unwrap_or_default(),
            teste_da_notificacao: None,
            microfones: Vec::new(),
            diagnostico_copiado: false,
            busca,
            busca_aberta: false,
            foco: cx.focus_handle(),
            instalados: partes::Instalados::ler(),
            captura: None,
            volta: None,
            geracao_da_volta: 0,
            aviso_da_copia: None,
            dados_do_navegador: DadosDoNavegador::Guardados,
            celular,
            tela_do_celular: celular::TelaDoCelular::default(),
            entra_de: None,
            _observa,
            _atualizacoes,
            _acompanhando,
            cores: None,
            aviso_do_tema: None,
            geracao_do_aviso: 0,
        }
    }

    /// As Configurações abertas na parte dos Bots, com `bot` escolhido (ou o primeiro).
    pub(super) fn nos_bots(mut self, bot: Option<String>) -> Self {
        (self.parte, self.bot_pedido) = (Parte::Bots, bot);
        self
    }

    /// Na parte de um agente (o aviso da caixa: "O Codex está sem login").
    pub(super) fn na_ia(mut self, agente: Agente) -> Self {
        self.parte = Parte::da_ia(agente);
        self
    }

    /// Na parte de posição `n` da coluna (a bancada: `VITRAL_TELA=config:3`).
    pub(super) fn na_parte(mut self, n: usize) -> Self {
        self.parte = Parte::da_coluna().nth(n).unwrap_or(self.parte);
        self
    }

    /// Aberta, já dá para digitar o que se procura. No diálogo estreito a coluna não tem o campo.
    pub(super) fn focar_ao_abrir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if estreito(window, LARGURA_DAS_CONFIGURACOES) {
            window.focus(&self.foco, cx);
        } else {
            self.focar_a_busca(window, cx);
        }
    }

    fn focar_a_busca(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busca_aberta = true;
        self.busca.update(cx, |b, cx| {
            b.focus(window, cx);
            b.select_all(window, cx);
        });
        cx.notify();
    }

    /// Já procurando `texto` (a última linha da paleta).
    pub(super) fn buscar(&mut self, texto: String, window: &mut Window, cx: &mut Context<Self>) {
        self.busca.update(cx, |b, cx| b.set_value(texto, window, cx));
        self.focar_a_busca(window, cx);
    }

    /// Digitar em qualquer ponto procura, com a regra da caixa da conversa. Num campo a letra é dele,
    /// e num menu aberto também não sai dali.
    fn tecla_para_a_busca(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let de_outro = window.context_stack().iter().any(|c| c.contains("Input") || c.contains("PopupMenu"));
        let Some(acao) = atalhos::tecla_para_a_caixa(&ev.keystroke).filter(|_| !de_outro) else { return };
        cx.stop_propagation();
        self.focar_a_busca(window, cx);
        match acao {
            ParaACaixa::Letra(letra) => self.busca.update(cx, |b, cx| b.insert(letra, window, cx)),
            ParaACaixa::Colar => window.dispatch_action(Box::new(Paste), cx),
        }
    }

    fn limpar_a_busca(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busca_aberta = false;
        if !self.busca.read(cx).value().is_empty() {
            self.busca.update(cx, |b, cx| b.set_value("", window, cx));
        }
        cx.notify();
    }

    /// Troca a configuração inteira (o Restaurar, o Desfazer, o Importar) e acerta o que não a lê a
    /// cada desenho: os seletores das cores e o programa do navegador já aberto.
    fn por_config(&mut self, nova: Config, window: &mut Window, cx: &mut Context<Self>) {
        let atual = &self.motor.read(cx).config;
        let (cores, programa) = (nova.paleta != atual.paleta, nova.navegador_programa != atual.navegador_programa);
        self.captura = None;
        self.motor.update(cx, |m, cx| m.mudar_config(|c| *c = nova, cx));
        if cores {
            self.acertar_os_controles_de_cor(window, cx);
        }
        if programa {
            self.reiniciar_o_navegador(cx);
        }
        cx.notify();
    }

    /// Volta ao padrão a parte `onde`, ou todas, e oferece o Desfazer.
    fn restaurar(&mut self, onde: Option<Parte>, window: &mut Window, cx: &mut Context<Self>) {
        let antes = self.motor.read(cx).config.clone();
        let nova = match onde {
            Some(parte) => padrao::de_fabrica(&antes, parte.campos().iter().copied()),
            None => padrao::de_fabrica(&antes, padrao::todos_os_campos()),
        };
        self.por_config(nova, window, cx);
        self.guardar_a_volta(onde, antes, cx);
    }

    /// O ↺ de uma linha: os campos dela de volta ao padrão.
    fn restaurar_a_linha(&mut self, campos: &'static [&'static str], window: &mut Window, cx: &mut Context<Self>) {
        let nova = padrao::de_fabrica(&self.motor.read(cx).config, campos.iter().copied());
        self.por_config(nova, window, cx);
    }

    fn guardar_a_volta(&mut self, onde: Option<Parte>, antes: Config, cx: &mut Context<Self>) {
        self.volta = Some(Volta { onde, antes });
        self.geracao_da_volta += 1;
        let geracao = self.geracao_da_volta;
        cx.spawn(async move |vista, cx| {
            cx.background_executor().timer(TEMPO_DE_DESFAZER).await;
            let _ = vista.update(cx, |este, cx| {
                if este.geracao_da_volta == geracao {
                    este.volta = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn desfazer_a_volta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Volta { onde, antes }) = self.volta.take() else { return };
        let atual = &self.motor.read(cx).config;
        let nova = match onde {
            Some(parte) => padrao::como_antes(atual, &antes, parte.campos().iter().copied()),
            None => padrao::como_antes(atual, &antes, padrao::campos_da_copia()),
        };
        self.por_config(nova, window, cx);
    }

    /// Os seletores e as faixas das Cores, com a paleta de agora.
    fn preparar_cores(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cores.is_some() {
            return;
        }
        let p = self.motor.read(cx).config.paleta.clone();
        let mut assinaturas = Vec::new();
        let mut seletor = |campo: CampoDeCor, cor: Cor, window: &mut Window, cx: &mut Context<Self>| {
            let estado = cx.new(|cx| ColorPickerState::new(window, cx).default_value(hsla_de(cor)));
            assinaturas.push(cx.subscribe(&estado, move |este, _, evento: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(Some(nova)) = evento else { return };
                let nova = cor_de(*nova);
                este.mudar_paleta(false, move |p| {
                    *campo.em(p) = nova;
                    p.nome = PERSONALIZADO.into();
                }, cx);
            }));
            estado
        };
        let destaque = seletor(CampoDeCor::Destaque, p.destaque, window, cx);
        let fundo = seletor(CampoDeCor::Fundo, p.fundo, window, cx);
        let lista_destaque = seletor(CampoDeCor::ListaDestaque, p.lista.destaque, window, cx);
        let lista_fundo = seletor(CampoDeCor::ListaFundo, p.lista.fundo, window, cx);
        let mut faixa = |da_lista: bool, valor: u8, cx: &mut Context<Self>| {
            let estado = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(f32::from(valor)));
            assinaturas.push(cx.subscribe(&estado, move |este, _, evento: &SliderEvent, cx| {
                let (valor, soltou) = match evento {
                    SliderEvent::Change(v) => (v.end(), false),
                    SliderEvent::Release(v) => (v.end(), true),
                };
                let valor = valor.round().clamp(0., 100.) as u8;
                este.mudar_paleta(soltou, move |p| {
                    if da_lista { p.lista.contraste = valor } else { p.contraste = valor }
                    p.nome = PERSONALIZADO.into();
                }, cx);
            }));
            estado
        };
        let contraste = faixa(false, p.contraste, cx);
        let lista_contraste = faixa(true, p.lista.contraste, cx);
        self.cores = Some(ControlesDeCor {
            destaque,
            fundo,
            lista_destaque,
            lista_fundo,
            contraste,
            lista_contraste,
            _assinaturas: assinaturas,
        });
    }

    /// Muda a paleta da configuração. Um arrasto (cor, contraste) muda a cada passo e grava quando
    /// para (`gravar_ja` falso: 400 ms depois do último passo); o resto grava na hora.
    fn mudar_paleta(&mut self, gravar_ja: bool, f: impl FnOnce(&mut Paleta), cx: &mut Context<Self>) {
        let geracao = GRAVACAO_DO_TEMA.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        self.motor.update(cx, |m, cx| {
            if gravar_ja { m.mudar_config(|c| f(&mut c.paleta), cx) } else { m.mudar_config_sem_gravar(|c| f(&mut c.paleta), cx) }
        });
        if !gravar_ja {
            let motor = self.motor.clone();
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                if GRAVACAO_DO_TEMA.load(std::sync::atomic::Ordering::Relaxed) == geracao {
                    let _ = motor.read_with(cx, |m, _| m.gravar_a_config());
                }
            })
            .detach();
        }
    }

    /// Uma paleta inteira nova (tema pronto, Importar): grava e acerta os seletores e as faixas.
    fn trocar_paleta(&mut self, nova: Paleta, window: &mut Window, cx: &mut Context<Self>) {
        self.mudar_paleta(true, move |atual| *atual = nova, cx);
        self.acertar_os_controles_de_cor(window, cx);
    }

    /// Os seletores e as faixas na paleta de agora (eles têm o valor deles).
    fn acertar_os_controles_de_cor(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &self.cores else { return };
        let p = self.motor.read(cx).config.paleta.clone();
        for (estado, cor) in [(&c.destaque, p.destaque), (&c.fundo, p.fundo), (&c.lista_destaque, p.lista.destaque), (&c.lista_fundo, p.lista.fundo)] {
            estado.update(cx, |e, cx| e.set_value(hsla_de(cor), window, cx));
        }
        for (estado, valor) in [(&c.contraste, p.contraste), (&c.lista_contraste, p.lista.contraste)] {
            estado.update(cx, |e, cx| e.set_value(f32::from(valor), window, cx));
        }
    }

    fn escolher_tema(&mut self, nome: &str, window: &mut Window, cx: &mut Context<Self>) {
        let atual = self.motor.read(cx).config.paleta.clone();
        match atual.com_tema(nome) {
            Some(nova) => self.trocar_paleta(nova, window, cx),
            None => self.mudar_paleta(true, |p| p.nome = PERSONALIZADO.into(), cx),
        }
    }

    fn copiar_tema(&mut self, cx: &mut Context<Self>) {
        let texto = self.motor.read(cx).config.paleta.para_compartilhar();
        cx.write_to_clipboard(ClipboardItem::new_string(texto));
        self.avisar_do_tema(tr!("Tema copiado"), cx);
    }

    /// O Importar lê o tema copiado (daqui ou do protótipo) da área de transferência.
    fn importar_tema(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        let atual = self.motor.read(cx).config.paleta.clone();
        match atual.importada(&texto) {
            Some(nova) => {
                self.trocar_paleta(nova, window, cx);
                self.avisar_do_tema(tr!("Tema importado"), cx);
            }
            None => self.avisar_do_tema(tr!("Copie um tema do Vitral antes."), cx),
        }
    }

    fn avisar_do_tema(&mut self, texto: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.aviso_do_tema = Some(texto.into());
        self.geracao_do_aviso += 1;
        let geracao = self.geracao_do_aviso;
        cx.notify();
        cx.spawn(async move |vista, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(2500)).await;
            let _ = vista.update(cx, |vista, cx| {
                if vista.geracao_do_aviso == geracao {
                    vista.aviso_do_tema = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// As Cores da Aparência, como a janela de Aparência do protótipo: o tema e as três cores dele;
    /// as cores próprias da lista; o fundo animado; as bordas finas; o Importar e o Copiar.
    fn grupos_das_cores(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let Some(c) = &self.cores else { return Vec::new() };
        let (p, window, ancora) = (&t.config.paleta, t.window, Anchor::TopRight);
        let vista = cx.entity();

        let mut temas: Vec<Opcao> = TEMAS.iter().map(|(valor, nome)| Opcao::new(*valor, *nome)).collect();
        temas.push(Opcao::new(PERSONALIZADO, tr!("Personalizado")));
        let v = vista.clone();
        let tema = GrupoDeOpcoes::new(Some(tr!("Cores")))
            .linha(
                LinhaDeOpcao::new("cfg-tema", tr!("Tema")).cabeca().controle(menu_escolha("cfg-tema", ancora, temas, &p.nome, &p.nome, move |valor, window, cx| {
                    v.update(cx, |este, cx| este.escolher_tema(&valor, window, cx));
                }, window, cx)),
            )
            .linha(LinhaDeOpcao::new("cfg-destaque", tr!("Destaque")).secundaria().controle(pilula_de_cor(&c.destaque, ancora, window)))
            .linha(LinhaDeOpcao::new("cfg-fundo", tr!("Fundo")).secundaria().controle(pilula_de_cor(&c.fundo, ancora, window)))
            .linha(LinhaDeOpcao::new("cfg-contraste", tr!("Contraste")).secundaria().controle(faixa_de_contraste(&c.contraste, p.contraste)));

        let v = vista.clone();
        let mut lista = GrupoDeOpcoes::new(None).linha(
            LinhaDeOpcao::new("cfg-cores-lista", tr!("Colorir a lista")).cabeca().interruptor(p.lista.ligada, move |ligado, _, cx| {
                v.update(cx, |este, cx| {
                    este.mudar_paleta(true, move |p| {
                        p.lista.ligada = ligado;
                        p.nome = PERSONALIZADO.into();
                    }, cx)
                });
            }),
        );
        if p.lista.ligada {
            lista = lista
                .linha(LinhaDeOpcao::new("cfg-lista-destaque", tr!("Destaque")).secundaria().controle(pilula_de_cor(&c.lista_destaque, ancora, window)))
                .linha(LinhaDeOpcao::new("cfg-lista-fundo", tr!("Fundo")).secundaria().controle(pilula_de_cor(&c.lista_fundo, ancora, window)))
                .linha(LinhaDeOpcao::new("cfg-lista-contraste", tr!("Contraste")).secundaria().controle(faixa_de_contraste(&c.lista_contraste, p.lista.contraste)));
        }

        let vivo = match p.fundo_vivo {
            FundoVivo::Smoke => "smoke",
            FundoVivo::Mesh => "mesh",
            FundoVivo::Desligado => "desligado",
        };
        let v1 = vista.clone();
        let fundo = GrupoDeOpcoes::new(None)
            .linha(
                LinhaDeOpcao::new("cfg-fundo-vivo", tr!("Fundo animado")).cabeca().controle(menu_escolha(
                    "cfg-fundo-vivo",
                    ancora,
                    vec![Opcao::new("smoke", "Smoke"), Opcao::new("mesh", "Mesh drift"), Opcao::new("desligado", tr!("Desligado"))],
                    vivo,
                    vivo,
                    move |valor, _, cx| {
                        let novo = match valor.as_str() {
                            "mesh" => FundoVivo::Mesh,
                            "desligado" => FundoVivo::Desligado,
                            _ => FundoVivo::Smoke,
                        };
                        v1.update(cx, |este, cx| este.mudar_paleta(true, move |p| p.fundo_vivo = novo, cx));
                    },
                    window,
                    cx,
                )),
            );
        // Sem o "Cores do fundo" (dono, 27/11/2026: "tira essa opção aqui"): vale o que estiver
        // gravado em `Paleta::cores_do_fundo`, que de fábrica é o do tema.

        let v = vista.clone();
        let bordas = GrupoDeOpcoes::new(None).linha(
            LinhaDeOpcao::new("cfg-bordas", tr!("Bordas finas")).cabeca().interruptor(p.bordas, move |ligado, _, cx| {
                v.update(cx, |este, cx| este.mudar_paleta(true, move |p| p.bordas = ligado, cx));
            }),
        );

        let compartilhar = GrupoDeOpcoes::new(None).linha(
            LinhaDeOpcao::new("cfg-compartilhar", tr!("Compartilhar")).cabeca().controle(
                h_flex()
                    .gap(esp::E6)
                    .child(botao_cfg("cfg-tema-importar", tr!("Importar…"), window, cx).on_click(cx.listener(|este, _, window, cx| este.importar_tema(window, cx))))
                    .child(botao_cfg("cfg-tema-copiar", tr!("Copiar"), window, cx).on_click(cx.listener(|este, _, _, cx| este.copiar_tema(cx)))),
            ),
        );

        let mut grupos: Vec<Bloco> = vec![tema.into(), lista.into(), fundo.into(), bordas.into(), compartilhar.into()];
        if let Some(aviso) = self.aviso_do_tema.clone() {
            grupos.push(div().px(linear::AVISO_LADO).text_size(r(12.)).text_color(Cores::destaque_texto()).child(aviso).into_any_element().into());
        }
        grupos
    }

    /// A parte de um agente ACP novo: onde está o programa (com o Instalar, ou o Atualizar no
    /// terminal), a conta (o Entrar, que abre o login dele) e o que ele é.
    fn grupo_da_ia_acp(&self, agente: Agente, window: &Window, cx: &Context<Self>) -> GrupoDeOpcoes {
        let Some(perfil) = crate::agente_acp::perfil(agente) else {
            return GrupoDeOpcoes::new(None);
        };
        let id = agente.nome().to_lowercase();
        let instalado = perfil.instalado();
        let programa = if instalado {
            let caminho = crate::ui::dialogos::com_til(&perfil.binario());
            LinhaDeOpcao::new(SharedString::from(format!("cfg-acp-programa-{id}")), tr!("Programa")).descricao(caminho).controle(
                botao_cfg(SharedString::from(format!("cfg-acp-atualizar-{id}")), tr!("Atualizar"), window, cx).on_click(move |_, _, _| {
                    if let Some(perfil) = crate::agente_acp::perfil(agente) {
                        perfil.atualizar_no_terminal();
                    }
                }),
            )
        } else {
            LinhaDeOpcao::new(SharedString::from(format!("cfg-acp-programa-{id}")), tr!("Programa")).descricao(tr!("Não está instalado neste computador")).controle(
                botao_cfg(SharedString::from(format!("cfg-acp-instalar-{id}")), tr!("Instalar…"), window, cx).on_click(move |_, _, _| super::uso_plano::instalar(agente)),
            )
        };
        let como = perfil.login_no_tui.map_or_else(|| perfil.login.to_string(), |dentro| tr!("{dentro} no {agente}", dentro = dentro, agente = agente.nome()).to_string());
        let conta = LinhaDeOpcao::new(SharedString::from(format!("cfg-acp-conta-{id}")), tr!("Conta"))
            .descricao(tr!("Pelo terminal: {como}", como = como))
            .controle(botao_cfg(SharedString::from(format!("cfg-acp-entrar-{id}")), tr!("Entrar…"), window, cx).on_click(move |_, _, _| {
                if let Some(perfil) = crate::agente_acp::perfil(agente) {
                    perfil.entrar();
                }
            }));
        GrupoDeOpcoes::new(Some(agente.programa().into()))
            .linha(programa)
            .when(instalado, |g| g.linha(conta))
            .linha(
                LinhaDeOpcao::new(SharedString::from(format!("cfg-acp-sobre-{id}")), tr!("Sobre"))
                    .descricao(perfil.descricao)
                    .info(tr!("O Vitral conversa com ele pelo ACP (Agent Client Protocol): o modelo e o esforço vêm da própria sessão dele, e os pedidos de permissão aparecem na conversa. O uso do plano ainda não aparece.")),
            )
    }

    /// A lista das IAs, no alto de Agentes, em dois grupos (o painel de providers do T3 Code,
    /// estudado em 18/12/2026): **Neste computador**, as instaladas, cada uma com a versão, se está
    /// com login (quando o Vitral sabe) e a versão nova publicada; e **Para instalar**, as que
    /// faltam, com o Instalar. Era um grupo só, com as instaladas e as que faltam misturadas e só
    /// "Instalado" nos ACP. A linha abre a parte de cada uma (a conta, o Atualizar, os servidores MCP).
    fn grupos_das_ias(&self, window: &Window, cx: &Context<Self>) -> Vec<GrupoDeOpcoes> {
        let motor = self.motor.read(cx);
        let mut neste = GrupoDeOpcoes::new(Some(tr!("Neste computador")));
        let mut faltam = GrupoDeOpcoes::new(Some(tr!("Para instalar")));
        let (mut tem_neste, mut tem_faltam) = (false, false);
        for agente in Agente::TODOS {
            let estado = estado_da_ia(motor, agente, self.publicadas);
            let id = agente.nome().to_lowercase();
            let instalar = (!estado.instalada).then(|| {
                botao_cfg(SharedString::from(format!("cfg-ia-instalar-{id}")), tr!("Instalar…"), window, cx)
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        super::uso_plano::instalar(agente)
                    })
            });
            let abrir = botao_icone(
                SharedString::from(format!("cfg-ia-abrir-{id}")),
                Lucide::ChevronRight,
                tr!("Abrir o {agente}: conta, versão e servidores MCP", agente = agente.nome()),
                TamanhoBotao::Barra,
                window,
                cx,
            )
            .on_click(cx.listener(move |este, _, window, cx| {
                cx.stop_propagation();
                este.ir_para(Parte::da_ia(agente), window, cx)
            }));
            let controle = h_flex().gap(esp::E4).children(instalar).child(abrir);
            let cor = if !estado.instalada {
                Cores::apagado()
            } else if estado.atencao {
                Cores::espera()
            } else {
                Cores::tenue()
            };
            let linha = LinhaDeOpcao::new(SharedString::from(format!("cfg-ia-{id}")), Parte::da_ia(agente).nome())
                .marca(Marca::do_agente(agente))
                .descricao(div().text_color(cor).child(estado.texto))
                .abrir({
                    let vista = cx.entity().downgrade();
                    move |window, cx| {
                        let _ = vista.update(cx, |este, cx| este.ir_para(Parte::da_ia(agente), window, cx));
                    }
                })
                .controle(controle);
            if estado.instalada {
                neste = neste.linha(linha);
                tem_neste = true;
            } else {
                faltam = faltam.linha(linha);
                tem_faltam = true;
            }
        }
        [(tem_neste, neste), (tem_faltam, faltam)].into_iter().filter(|(tem, _)| *tem).map(|(_, g)| g).collect()
    }

    fn ir_para(&mut self, parte: Parte, window: &mut Window, cx: &mut Context<Self>) {
        self.captura = None;
        self.limpar_a_busca(window, cx);
        if parte != self.parte {
            // A parte de uma IA fica logo depois de Agentes: entrar nela vem da direita, voltar,
            // da esquerda.
            let posicao = |p: Parte| {
                let na_coluna = Parte::da_coluna().position(|q| q == p.na_coluna()).unwrap_or(0) * 2;
                if p.na_coluna() == p { na_coluna } else { na_coluna + 1 }
            };
            self.entra_de = Some(movimento::lado_da_navegacao(posicao(self.parte), posicao(parte)));
            self.sair_do_celular(cx);
        }
        self.parte = parte;
        ULTIMA_PARTE.set(parte);
        self.ler_da_parte(cx);
        cx.notify();
    }

    /// Lê o que a parte de agora mostra: as versões instaladas e publicadas, a conta do Codex, o
    /// uso do Gemini. Ao entrar nela e ao abrir as Configurações direto nela.
    pub(super) fn ler_da_parte(&mut self, cx: &mut Context<Self>) {
        let parte = self.parte;
        // As partes dos agentes dizem a versão instalada e a nova, quando há.
        if matches!(parte, Parte::Agentes | Parte::ClaudeCode | Parte::Codex | Parte::Gemini) {
            self.ler_os_instalados(false, cx);
        }
        match parte {
            // A lista das IAs mostra a versão de cada uma.
            Parte::Agentes => self.motor.update(cx, |m, cx| {
                m.reler_versao_claude(cx);
                m.reler_cli(Agente::Codex, cx);
                m.reler_cli(Agente::Gemini, cx);
                m.reler_versoes_acp(cx);
            }),
            Parte::Codex => self.motor.update(cx, |m, cx| m.reler_cli(Agente::Codex, cx)),
            Parte::Gemini => self.motor.update(cx, |m, cx| {
                m.reler_cli(Agente::Gemini, cx);
                m.reler_uso_gemini(cx);
            }),
            _ => {}
        }
        cx.notify();
    }

    /// As versões mais novas publicadas, em segundo plano, quando uma parte que as mostra abre: a
    /// consulta vai à rede (guardada por uma hora). Com "Só pelo botão", abrir a parte lê só a
    /// última consulta guardada; a rede só é consultada com `pelo_botao` (`opcoes::consulta_a_rede`).
    fn ler_os_instalados(&mut self, pelo_botao: bool, cx: &mut Context<Self>) {
        let consultar = crate::opcoes::consulta_a_rede(self.motor.read(cx).config.consultar_versoes, pelo_botao);
        cx.spawn(async move |vista, cx| {
            let publicadas = cx
                .background_spawn(async move {
                    if consultar { versoes_agentes::consultar() } else { versoes_agentes::guardadas().unwrap_or_default() }
                })
                .await;
            let _ = vista.update(cx, |vista, cx| {
                vista.publicadas = publicadas;
                cx.notify();
            });
        })
        .detach();
    }

    /// O grupo Claude Code das Configurações: a versão que os turnos abrem e o Atualizar.
    fn grupo_do_claude(&self, window: &Window, cx: &Context<Self>) -> GrupoDeOpcoes {
        let motor = self.motor.read(cx);
        let linha = linha_do_claude(
            motor.versao_claude,
            motor.turnos_a_caminho(),
            motor.atualizando_claude,
            motor.resposta_do_claude.as_ref(),
        );
        let falhou = linha.falhou;
        // Depois de um Atualizar que respondeu, quem fala é a resposta dele.
        let nova = versoes_agentes::frase_da_nova_do_claude(motor.versao_claude, self.publicadas.claude)
            .filter(|_| !linha.andando && linha.resposta.is_empty());
        let descricao = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(6.))
                    .when(linha.andando, |d| {
                        d.child(Spinner::new().with_size(Size::Size(tam(window, 12.))).color(Cores::tenue()))
                    })
                    .child(linha.texto.clone()),
            )
            .children(nova.map(|frase| div().text_color(Cores::texto()).child(frase)))
            .children(linha.resposta.iter().map(|t| {
                div()
                    .when(falhou, |d| d.text_color(Cores::ambar()))
                    .child(t.clone())
            }));
        // Sem o Claude Code, a linha diz isso e o botão instala (como nas páginas do Codex e do
        // Gemini); o Atualizar respondia "não deu para abrir o claude" (dono, 01/12/2026).
        if motor.versao_claude.is_none() && !crate::modelo::Agente::Claude.instalado() {
            let instalar = botao_cfg("cfg-claude-instalar", tr!("Instalar"), window, cx).on_click(|_, _, _| super::uso_plano::instalar(crate::modelo::Agente::Claude));
            let opcao = LinhaDeOpcao::new("cfg-claude", tr!("Versão")).descricao(div().child(tr!("Não está instalado")));
            return GrupoDeOpcoes::new(Some(tr!("Claude Code"))).linha(opcao.controle(instalar));
        }
        let motor_e = self.motor.clone();
        let botao = botao_cfg("cfg-claude-atualizar", tr!("Atualizar"), window, cx)
        // Na caixa escura dos outros controles: solto, parecia texto (revisão de design, 23/11/2026).
        .when_some(linha.espera.clone(), |b, motivo| b.disabled(true).opacity(0.45).tooltip(motivo))
        .on_click(move |_, _, cx| motor_e.update(cx, |m, cx| m.atualizar_claude(cx)));
        let opcao = LinhaDeOpcao::new("cfg-claude", tr!("Versão"))
            .info(
                tr!("O Vitral usa o claude que encontra no PATH ou em ~/.local/bin. O Atualizar roda `claude update` e mostra a resposta; a versão nova vale na próxima resposta."),
            )
            .descricao(descricao);
        // O motivo de o botão esperar também fica à vista, em âmbar, sem precisar da dica.
        let opcao = match linha.espera.filter(|_| !linha.andando) {
            Some(motivo) => opcao.aviso(motivo),
            None => opcao,
        };
        GrupoDeOpcoes::new(Some(tr!("Claude Code"))).linha(opcao.controle(botao))
    }

    /// O texto do diagnóstico de agora, já coberto (`crate::diagnostico`).
    fn diagnostico(&self, cx: &App) -> String {
        let motor = self.motor.read(cx);
        let c = &motor.config;
        let (animacoes, _) = movimento::animacoes(cx);
        // As opções trocadas vão todas numa linha, pelo nome do campo; antes dela, o que não é opção
        // ou muda o que se vê de um problema.
        let opcoes = vec![
            ("Quem responde".to_string(), c.agente_padrao.nome().to_string()),
            ("Modelo do Claude".to_string(), if c.modelo_chats.is_empty() { "padrão".to_string() } else { c.modelo_chats.clone() }),
            ("Modo de permissão".to_string(), c.permissao.clone()),
            ("Opções trocadas".to_string(), padrao::resumo(c)),
            ("Memória da equipe".to_string(), if c.memoria_da_equipe.is_empty() { "desligada" } else { "ligada" }.to_string()),
            ("Suas instruções".to_string(), format!("{} caracteres", c.instrucoes.trim().chars().count())),
            ("Perfis".to_string(), c.perfis.len().to_string()),
            ("Zoom".to_string(), format!("{}%", zoom::porcentagem(cx))),
            ("Animações".to_string(), if animacoes == Animacoes::Desligadas { "desligadas" } else { "seguem o sistema" }.to_string()),
            ("Pasta de trabalho".to_string(), c.pasta_de_trabalho.as_ref().map_or_else(|| "nenhuma".to_string(), |p| p.display().to_string())),
        ];
        let pasta = motor.dados.pasta.clone();
        crate::diagnostico::texto(&crate::diagnostico::Entrada {
            vitral: format!("{} · {} · {}", atualizacao::VERSAO, atualizacao::origem(), atualizacao::plataforma()),
            sistema: crate::diagnostico::sistema(),
            claude: motor.versao_claude.map(motor::texto_da_versao),
            codex: motor.cli_codex.versao.flatten().map(motor::texto_da_versao).or_else(|| {
                crate::agente_codex::instalado().then(|| "instalado".to_string())
            }),
            gemini: motor.cli_gemini.versao.flatten().map(motor::texto_da_versao).or_else(|| {
                crate::agente_gemini::instalado().then(|| "instalado".to_string())
            }),
            quedas: std::fs::read_to_string(pasta.join("queda.log")).ok(),
            voz: crate::voz::registro(),
            dados: pasta,
            config: motor.dados.config.clone(),
            cache: motor.dados.cache.clone(),
            chats: motor.chats.len(),
            opcoes,
            casa: dirs::home_dir(),
        })
    }
}

/// Uma opção de um menu de escolha: o valor gravado, o nome e, se houver, a descrição e o
/// símbolo (que também vai no chip).
pub(super) struct Opcao {
    pub valor: String,
    pub nome: SharedString,
    pub descricao: Option<SharedString>,
    pub simbolo: Option<Simbolo>,
    /// O título do grupo da opção no menu: as seguidas com o mesmo grupo ficam embaixo dele.
    pub grupo: Option<SharedString>,
    /// O que o chip mostra quando a opção está escolhida, se não é o nome ("Codex · Padrão").
    pub no_chip: Option<SharedString>,
}

impl Opcao {
    pub(super) fn new(valor: impl Into<String>, nome: impl Into<SharedString>) -> Self {
        Opcao { valor: valor.into(), nome: nome.into(), descricao: None, simbolo: None, grupo: None, no_chip: None }
    }

    pub(super) fn grupo(mut self, g: impl Into<SharedString>) -> Self {
        self.grupo = Some(g.into());
        self
    }

    pub(super) fn no_chip(mut self, texto: impl Into<SharedString>) -> Self {
        self.no_chip = Some(texto.into());
        self
    }

    pub(super) fn descricao(mut self, d: impl Into<SharedString>) -> Self {
        self.descricao = Some(d.into());
        self
    }

    pub(super) fn simbolo(mut self, s: Simbolo) -> Self {
        self.simbolo = Some(s);
        self
    }
}

/// Chip médio com a escolha atual que abre o menu das opções. O rótulo fica tênue no padrão da
/// pasta e claro quando mudou; com descrição, os itens têm duas linhas e o menu 400 de largura.
/// A âncora segue o lado do chip (à direita na linha, à esquerda embaixo do texto).
pub(super) fn menu_escolha(
    id: impl Into<ElementId>,
    ancora: Anchor,
    opcoes: Vec<Opcao>,
    atual: &str,
    padrao: &str,
    escolher: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> AnyElement {
    menu_escolha_com(id, ancora, opcoes, atual, padrao, escolher, false, window, cx)
}

/// O mesmo menu do tamanho do que mostra (a IA de um bot, o líder do canal, a pasta das Ideias):
/// fora das linhas das Configurações, a largura fixa deixava um vazio ao lado do nome.
#[allow(clippy::too_many_arguments)]
pub(super) fn menu_escolha_campo(
    id: impl Into<ElementId>,
    ancora: Anchor,
    opcoes: Vec<Opcao>,
    atual: &str,
    escolher: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> AnyElement {
    menu_escolha_com(id, ancora, opcoes, atual, atual, escolher, true, window, cx)
}

#[allow(clippy::too_many_arguments)]
fn menu_escolha_com(
    id: impl Into<ElementId>,
    ancora: Anchor,
    opcoes: Vec<Opcao>,
    atual: &str,
    padrao: &str,
    escolher: impl Fn(String, &mut Window, &mut App) + 'static,
    campo: bool,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let id: ElementId = id.into();
    let escolhida = opcoes.iter().find(|o| o.valor == atual);
    let nome: SharedString = escolhida.map(|o| o.no_chip.clone().unwrap_or_else(|| o.nome.clone())).unwrap_or_else(|| {
        if atual.is_empty() { tr!("Escolher") } else { atual.to_string().into() }
    });
    let simbolo = escolhida.and_then(|o| o.simbolo.as_ref());
    let chip = |aberto: bool| {
        let chip = Chip::new(id.clone(), nome.clone())
            .tamanho(TamanhoChip::Caixa)
            .mudado(atual != padrao)
            .seta(true)
            .letra(12.)
            .aberto(aberto);
        let chip = if campo { chip } else { chip.cheio() };
        match simbolo.and_then(Simbolo::copia) {
            Some(s) => chip.simbolo(s),
            None => chip,
        }
        .construir(window, cx)
        // No preto, como os outros controles das Configurações (protótipo Linear, 25/11/2026).
        .bg(Cores::preto())
        .px(linear::SECAO_LADO)
        .text_color(Cores::texto())
        .when(!campo, |chip| chip.min_w(r(170.)))
    };
    let gatilho = GatilhoChip::new(chip(false), chip(true));
    let (opcoes, atual, escolher) = (Rc::new(opcoes), atual.to_string(), Rc::new(escolher));
    gatilho
        .dropdown_menu_with_anchor(ancora, move |mut menu, window, _| {
            let com_descricao = opcoes.iter().any(|o| o.descricao.is_some());
            let com_grupos = opcoes.iter().any(|o| o.grupo.is_some());
            let mut grupo_de_antes: Option<&SharedString> = None;
            for opcao in opcoes.iter() {
                // Um grupo novo: a linha que separa (menos no primeiro) e o título dele.
                if let Some(grupo) = opcao.grupo.as_ref().filter(|g| Some(*g) != grupo_de_antes) {
                    if grupo_de_antes.is_some() {
                        menu = menu.separator();
                    }
                    menu = menu.label(grupo.clone());
                    grupo_de_antes = Some(grupo);
                }
                let marcado = opcao.valor == atual;
                let simbolo = opcao.simbolo.as_ref().and_then(Simbolo::copia);
                let item = match (&opcao.descricao, simbolo) {
                    (Some(d), simbolo) => item_descrito(simbolo, opcao.nome.clone(), d.clone(), marcado),
                    (None, Some(simbolo)) => {
                        let nome = opcao.nome.clone();
                        PopupMenuItem::element(move |window, _| {
                            div()
                                .flex()
                                .items_center()
                                .gap(r(8.))
                                .children(simbolo.copia().map(|s| s.desenhar(16., window)))
                                .child(nome.clone())
                        })
                        .checked(marcado)
                    }
                    (None, None) => PopupMenuItem::new(opcao.nome.clone()).checked(marcado),
                };
                let (escolher, valor) = (escolher.clone(), opcao.valor.clone());
                menu = menu.item(item.on_click(move |_, window, cx| escolher(valor.clone(), window, cx)));
            }
            // Com grupos (a escolha da IA: os modelos de cada agente) ou muitas opções, a lista rola.
            let menu = if com_grupos || opcoes.len() > 12 { menu.max_h(window.viewport_size().height * 0.7).scrollable(true) } else { menu };
            if com_descricao {
                menu.min_w(tam(window, 400.)).max_w(tam(window, 400.))
            } else {
                menu.min_w(tam(window, 220.))
            }
        })
        .into_any_element()
}

/// O botão de uma linha das Configurações no jeito do protótipo Linear (25/11/2026): 26 de altura,
/// no preto, só o texto em 11,5.
pub(super) fn botao_cfg(id: impl Into<ElementId>, rotulo: impl Into<SharedString>, window: &Window, cx: &App) -> gpui_kit::component::button::Button {
    botao_fantasma(id, None, rotulo, TamanhoBotao::Caixa, window, cx)
        .h(r(26.))
        .px(linear::SECAO_LADO)
        .rounded(raio::de(26.))
        .bg(Cores::preto())
        .text_size(r(11.5))
        .text_color(Cores::texto_da_fala())
}

/// A letra que se lê sobre `fundo`: a escura ou a clara, a de maior contraste (WCAG). Pelo brilho
/// simples, o azul do destaque (#709AFF) ficava com a letra branca, a 2,7:1.
fn letra_sobre(fundo: Hsla) -> Hsla {
    let luz = |cor: Hsla| {
        let c = Rgba::from(cor);
        let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let contraste = |a: Hsla, b: Hsla| {
        let (a, b) = (luz(a), luz(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    let escura: Hsla = rgb(0x0d0f13).into();
    if contraste(escura, fundo) >= contraste(Cores::forte(), fundo) { escura } else { Cores::forte() }
}

/// A cor de um seletor, como a pílula do protótipo: a própria cor de fundo, o conta-gotas e o hex
/// em mono (o texto escuro sobre uma cor clara). O clique abre o seletor do kit.
fn pilula_de_cor(estado: &Entity<ColorPickerState>, ancora: Anchor, window: &Window) -> AnyElement {
    let icone = tam(window, 16.);
    ColorPicker::new(estado)
        .anchor(ancora)
        .w(r(220.))
        .gatilho(move |cor, _| {
            let cor = cor.unwrap_or_else(Cores::preto);
            let texto = letra_sobre(cor);
            let hex = cor_de(cor).hex().to_uppercase();
            h_flex()
                .h(r(26.))
                .px(esp::E12)
                .gap(esp::E8)
                .rounded(raio::de(26.))
                .bg(cor)
                .cursor_pointer()
                .text_color(texto)
                .font_family(crate::tema::FONTE_MONO)
                .text_size(r(12.))
                .child(Icon::new(Lucide::Pipette).with_size(icone).text_color(texto))
                .child(div().flex_1().child(hex))
                .into_any_element()
        })
        .into_any_element()
}

/// O contraste: a faixa no azul, com o trilho apagado (o claro do protótipo parecia a parte
/// cheia), e o número.
fn faixa_de_contraste(estado: &Entity<SliderState>, valor: u8) -> AnyElement {
    h_flex()
        .w(r(220.))
        .gap(esp::E12)
        .items_center()
        .child(Slider::new(estado).flex_1().bg(Cores::destaque()).text_color(Cores::destaque()).trilho(Cores::forte().opacity(0.16)))
        .child(div().flex_none().w(r(26.)).text_right().text_size(r(12.5)).text_color(Cores::texto()).child(valor.to_string()))
        .into_any_element()
}

/// As chips do foco do revisor: ligadas no azul do escolhido, as outras no preto.
const FOCOS_DA_REVISAO: [&str; 5] = ["Bugs", "Segurança", "Testes", "Desempenho", "Estilo"];

impl Configuracoes {
    /// Revisão (protótipo Linear, 25/11/2026): a automática (ligada, quando, o mínimo de linhas e
    /// o Planejar), a conferência do "Até terminar", o revisor (o foco e as suas instruções) e o
    /// resultado.
    fn grupos_da_revisao(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let c = t.config;
        let quando = match c.revisao_quando.as_str() {
            "todo" => 1,
            "botao" => 2,
            _ => 0,
        };
        // Desligada, as opções dela somem: um "Com edições" aceso embaixo do desligado dizia que
        // ela ainda corria. No Manual, o mínimo e o Planejar também não valem.
        let (ligada, sozinha) = (c.revisar_edicoes, quando != 2);
        let mut automatica = GrupoDeOpcoes::new(Some(tr!("Revisão automática"))).linha(t.liga(
            linha("cfg-revisar-edicoes", tr!("Ligada"), &["revisar_edicoes"])
                .info(tr!("Outra IA (ou a escolhida em Revisor) confere o que mudou, sem editar. Os achados viram um cartão que você manda para a conversa. Gasta o plano dessa IA a cada resposta revisada.")),
            ligada,
            |c, v| c.revisar_edicoes = v,
        ));
        if ligada {
            automatica = automatica.linha(t.uma_de(
                linha("cfg-revisao-quando", tr!("Quando"), &["revisao_quando"])
                    .info(tr!("“Com edições”: respostas que mudaram o mínimo de linhas. “Toda resposta”: qualquer uma que terminou bem. “Manual”: só pelo “Revisar com…”.")),
                vec![tr!("Com edições"), tr!("Toda resposta"), tr!("Manual")],
                quando,
                t.mudar(|c, i: usize| c.revisao_quando = ["edicoes", "todo", "botao"][i].to_string()),
            ));
        }
        if ligada && quando == 0 {
            automatica = automatica.linha(
                linha("cfg-revisao-minimo", tr!("Mínimo de linhas"), &["revisao_minimo"])
                    .controle(contador("cfg-revisao-minimo", &[5, 10, 20, 40, 80, 150], c.revisao_minimo, t.motor.clone(), |c, v| c.revisao_minimo = v)),
            );
        }
        if ligada && sozinha {
            automatica = automatica.linha(t.liga(
                linha("cfg-revisao-planejar", tr!("Pular modo Planejar"), &["revisao_pula_planejar"]),
                c.revisao_pula_planejar,
                |c, v| c.revisao_pula_planejar = v,
            ));
        }
        // O foco: cada chip liga e desliga um assunto no pedido do revisor.
        let chips = FOCOS_DA_REVISAO.iter().map(|foco| {
            let ligado = c.revisao_foco.iter().any(|f| f == foco);
            let motor = t.motor.clone();
            Chip::new(SharedString::from(format!("cfg-foco-{foco}")), crate::i18n::traduzir(foco))
                .tamanho(TamanhoChip::Pequeno)
                .letra(11.5)
                .alternavel(ligado)
                .on_click(move |_, _, cx| {
                    motor.update(cx, |m, cx| {
                        m.mudar_config(
                            |c| {
                                if ligado {
                                    c.revisao_foco.retain(|f| f != foco);
                                } else {
                                    c.revisao_foco.push(foco.to_string());
                                }
                            },
                            cx,
                        )
                    })
                })
                .construir(t.window, cx)
        });
        let chips = h_flex().flex_wrap().when(!t.estreito, |d| d.justify_end()).gap(esp::E4).children(chips);
        // A IA que revisa e o modelo dela, e só (dono, 27/11/2026: "tinha que ter como só escolher
        // a IA e o modelo, aí até em um chat dessa mesma IA ser ela"). A lista traz as instaladas,
        // com o logo, sem descrição.
        let escolhida = self.motor.read(cx).revisor_escolhido();
        let quem = Agente::TODOS
            .into_iter()
            .filter(|a| a.instalado() || *a == escolhida)
            .map(|a| Opcao::new(a.nome().to_lowercase(), a.nome()).simbolo(Simbolo::Glifo(Marca::do_agente(a))))
            .collect();
        let chave = escolhida.nome().to_lowercase();
        let do_revisor = c.revisao_modelos.get(&chave).cloned().unwrap_or_default();
        let do_escolhido = chave.clone();
        let modelo = LinhaDeOpcao::new("cfg-revisao-modelo", tr!("Modelo"));
        let modelo = t.com_volta(modelo, !do_revisor.is_empty(), move |c| por_ou_tirar(&mut c.revisao_modelos, do_escolhido.clone(), String::new()));
        let (motor, da_chave) = (t.motor.clone(), chave.clone());
        let modelos = menu_escolha(
            modelo.id(),
            Anchor::TopRight,
            opcoes_de_modelo(escolhida, Opcao::new("", tr!("Padrão")), &do_revisor),
            &do_revisor,
            &do_revisor,
            move |valor, _, cx| {
                let chave = da_chave.clone();
                motor.update(cx, |m, cx| m.mudar_config(|c| por_ou_tirar(&mut c.revisao_modelos, chave, valor), cx))
            },
            t.window,
            cx,
        );
        let da_lista = GrupoDeOpcoes::new(Some(tr!("Até terminar"))).linha(t.liga(
            linha("cfg-conferir-lista", tr!("Conferir no fim"), &["conferir_a_lista"])
                .chaves(tr!("conferência lista prova"))
                .info(tr!("Com a lista toda fechada, o revisor confere item por item antes de a conversa parar, só lendo. Gasta o plano dele.")),
            c.conferir_a_lista,
            |c, v| c.conferir_a_lista = v,
        ));
        let motor = t.motor.clone();
        let revisor = GrupoDeOpcoes::new(Some(tr!("Revisor")))
            .linha(t.menu(linha("cfg-revisao-agente", tr!("IA"), &["revisao_agente"]).chaves("claude codex gemini"), quem, &chave, |c, v| c.revisao_agente = v))
            .linha(modelo.controle(modelos))
            .linha(t.largo(linha("cfg-revisao-foco", tr!("Foco"), &["revisao_foco"]).chaves(tr!("bugs segurança testes desempenho estilo")), chips))
            .linha(t.botao(
                LinhaDeOpcao::new("cfg-revisao-instrucoes", tr!("Instruções")).info(tr!("O que o revisor recebe a mais, no fim do pedido de revisão.")),
                if c.revisao_instrucoes.trim().is_empty() { tr!("Escrever…") } else { tr!("Editar…") },
                move |window, cx| instrucoes::abrir_da_revisao(motor.clone(), window, cx),
            ));
        let resultado = GrupoDeOpcoes::new(Some(tr!("Resultado")))
            .linha(t.liga(
                linha("cfg-revisao-sozinha", tr!("Enviar achados direto"), &["revisao_manda_sozinha"])
                    .info(tr!("O que o revisor achar vai direto para a conversa, sem você clicar em “Mandar ao…”.")),
                c.revisao_manda_sozinha,
                |c, v| c.revisao_manda_sozinha = v,
            ))
            .linha(t.liga(linha("cfg-revisao-nada", tr!("Avisar sem achados"), &["revisao_mostra_nada"]), c.revisao_mostra_nada, |c, v| c.revisao_mostra_nada = v));
        vec![automatica.into(), da_lista.into(), revisor.into(), resultado.into()]
    }

    /// As contas do Codex (26/11/2026, no jeito do Zerosub): cada uma com o login (ou o Entrar), a
    /// escolha da padrão dos chats novos, o Tirar das extras e o Adicionar conta, que abre o login
    /// da nova no terminal.
    fn grupo_das_contas_codex(&self, window: &Window, cx: &Context<Self>) -> GrupoDeOpcoes {
        let motor = self.motor.read(cx);
        let padrao = if motor.config.conta_codex.is_empty() { crate::contas_codex::PRINCIPAL.to_string() } else { motor.config.conta_codex.clone() };
        let mut grupo = GrupoDeOpcoes::new(Some(tr!("Contas do Codex")));
        for conta in &motor.contas_codex {
            let (id, logada) = (conta.id.clone(), conta.logada());
            let principal = id == crate::contas_codex::PRINCIPAL;
            let mut botoes: Vec<AnyElement> = Vec::new();
            // Sem login, o botão é o Entrar: usá-la nos novos só daria erro.
            if padrao != id && logada {
                let (motor_e, valor) = (self.motor.clone(), if principal { String::new() } else { id.clone() });
                botoes.push(
                    botao_cfg(SharedString::from(format!("cfg-codex-padrao-{id}")), tr!("Usar nas novas"), window, cx)
                        .on_click(move |_, _, cx| {
                            let valor = valor.clone();
                            motor_e.update(cx, |m, cx| m.mudar_config(|c| c.conta_codex = valor, cx))
                        })
                        .into_any_element(),
                );
            }
            if !logada || !principal {
                let (motor_e, conta_id) = (self.motor.clone(), id.clone());
                botoes.push(
                    botao_cfg(SharedString::from(format!("cfg-codex-entrar-{id}")), if logada { tr!("Entrar de novo…") } else { tr!("Entrar…") }, window, cx)
                        .on_click(move |_, _, cx| motor_e.read(cx).entrar_conta_codex(&conta_id))
                        .into_any_element(),
                );
            }
            if !principal {
                let (motor_e, conta_id) = (self.motor.clone(), id.clone());
                botoes.push(
                    botao_icone(SharedString::from(format!("cfg-codex-tirar-{id}")), Lucide::Trash, tr!("Tirar esta conta (o login dela some)"), TamanhoBotao::Barra, window, cx)
                        .on_click(move |_, _, cx| motor_e.update(cx, |m, cx| m.remover_conta_codex(&conta_id, cx)))
                        .into_any_element(),
                );
            }
            let descricao = match (logada, padrao == id) {
                (true, true) => tr!("Com login · padrão das novas conversas"),
                (true, false) => tr!("Com login"),
                (false, _) => tr!("Sem login"),
            };
            grupo = grupo.linha(
                LinhaDeOpcao::new(SharedString::from(format!("cfg-codex-conta-{id}")), conta.nome.clone())
                    .descricao(div().text_color(if logada { Cores::tenue() } else { Cores::ambar() }).child(descricao))
                    .controle(h_flex().gap(esp::E4).children(botoes)),
            );
        }
        let motor_e = self.motor.clone();
        grupo.linha(
            LinhaDeOpcao::new("cfg-codex-adicionar", tr!("Outra conta do Codex"))
                .info(
                    tr!("Cada conta guarda só o próprio login; a configuração e as conversas são as da principal. Trocar a conta de uma conversa em andamento começa uma sessão nova, e o histórico vai junto na próxima mensagem."),
                )
                .controle(botao_cfg("cfg-codex-adicionar", tr!("Adicionar…"), window, cx).on_click(move |_, window, cx| {
                    if let Err(erro) = motor_e.update(cx, |m, cx| m.adicionar_conta_codex(cx)) {
                        window.push_notification(super::componentes::aviso(super::componentes::Tom::Erro, tr!("Não deu para criar a conta: {erro}", erro = erro)), cx);
                    }
                })),
        )
    }

    /// Contas do Claude: a padrão das conversas (a automática, a com mais folga, ou uma delas) e o
    /// entrar com outra.
    fn grupos_das_contas(&self, t: &Tela, cx: &Context<Self>) -> [Bloco; 2] {
        let window = t.window;
        let motor = self.motor.read(cx);
        let escolha = if motor.config.conta.is_empty() { crate::contas::PRINCIPAL.to_string() } else { motor.config.conta.clone() };
        let radio = |marcado: bool| {
            div()
                .flex_none()
                .size(r(16.))
                .rounded_full()
                .border_2()
                .border_color(if marcado { Cores::destaque() } else { Cores::tenue() })
                .flex()
                .items_center()
                .justify_center()
                .when(marcado, |d| d.child(div().size(r(7.)).rounded_full().bg(Cores::destaque())))
        };
        let mut linhas: Vec<(String, String, Option<String>)> = vec![(crate::contas::AUTOMATICA.into(), tr!("Automática").into(), Some(tr!("A com mais folga").into()))];
        for conta in &motor.contas {
            let uso = motor.uso_da_conta(&conta.id);
            let porcento = |f: Option<f64>| f.map_or("–".to_string(), |f| format!("{}%", (f * 100.).round() as u32));
            let detalhe = if motor.conta_desconectada(&conta.id) {
                tr!("sem login").to_string()
            } else if uso.bloqueado {
                super::painel_contas::limite_atingido(motor.limite_vence(&conta.id))
            } else {
                tr!("5 h {cinco} · semana {semana}", cinco = porcento(uso.cinco_horas), semana = porcento(uso.semana)).to_string()
            };
            linhas.push((conta.id.clone(), conta.nome.clone(), Some(detalhe)));
        }
        let padrao = linhas.into_iter().fold(GrupoDeOpcoes::new(Some(tr!("Conta padrão"))), |g, (id, nome, detalhe)| {
            let marcado = escolha == id;
            let (motor_e, janela) = (self.motor.clone(), self.janela.clone());
            // Toda conta de verdade se desconecta aqui, a principal também (dono, 27/11/2026: "tem
            // que dar pra desconectar a conta que tá usando ... aqui também").
            let sair = (id != crate::contas::AUTOMATICA).then(|| {
                let (motor_s, id_s) = (self.motor.clone(), id.clone());
                botao_icone(SharedString::from(format!("cfg-conta-sair-{id}")), Lucide::Unplug, tr!("Desconectar…"), TamanhoBotao::Linha, window, cx)
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        super::painel_contas::confirmar_desconectar(motor_s.clone(), id_s.clone(), window, cx);
                    })
            });
            g.linha(
                div()
                    .id(SharedString::from(format!("cfg-conta-{id}")))
                    .cursor_pointer()
                    .child(
                        LinhaDeOpcao::new(SharedString::from(format!("cfg-conta-linha-{id}")), nome)
                            .descricao(detalhe.unwrap_or_default())
                            .controle(h_flex().gap(esp::E8).items_center().children(sair).child(radio(marcado))),
                    )
                    .on_click(move |_, window, cx| {
                        // Sem login, as Configurações saem para o login dela entrar no lugar.
                        if motor_e.read(cx).conta_sem_login(&id) {
                            window.close_dialog(cx);
                        }
                        super::escolha_de_conta::escolher(&janela, &motor_e, super::escolha_de_conta::Alvo::Padrao, &id, window, cx)
                    }),
            )
        });
        let janela = self.janela.clone();
        let outra = GrupoDeOpcoes::new(None).linha(LinhaDeOpcao::new("cfg-outra-conta", tr!("Outra conta")).controle(
            botao_cfg("cfg-outra-conta", tr!("Entrar…"), window, cx).on_click(move |_, window, cx| {
                window.close_dialog(cx);
                let _ = janela.update(cx, |this, cx| this.abrir_contas(true, window, cx));
            }),
        ));
        // A troca sozinha no limite, também na conta escolhida à mão (26/11/2026).
        let outra = outra.linha(t.liga(
            linha("cfg-trocar-no-limite", tr!("Trocar sozinho no limite"), &["trocar_conta_no_limite"])
                .info(tr!("No limite do plano, a conversa passa para a conta com mais folga e volta quando o limite renova. Desligado, só a Automática troca; nas outras aparece o “Continuar na…”.")),
            t.config.trocar_conta_no_limite,
            |c, v| c.trocar_conta_no_limite = v,
        ));
        [padrao.into(), outra.into()]
    }
}

/// O modelo de um agente num mapa por nome: vazio é o padrão dele, e a chave sai.
fn por_ou_tirar(mapa: &mut std::collections::BTreeMap<String, String>, chave: String, valor: String) {
    if valor.is_empty() {
        mapa.remove(&chave);
    } else {
        mapa.insert(chave, valor);
    }
}

/// Valores vizinhos de `atual` na lista (o de baixo e o de cima), mesmo se `atual` não estiver nela.
fn vizinhos(lista: &[u32], atual: u32) -> (Option<u32>, Option<u32>) {
    (lista.iter().rev().find(|v| **v < atual).copied(), lista.iter().find(|v| **v > atual).copied())
}

/// − número +, andando pelos valores da lista; cada botão desliga na ponta.
fn contador(
    id: &'static str,
    lista: &'static [u32],
    atual: u32,
    motor: Entity<Motor>,
    aplicar: fn(&mut Config, u32),
) -> Contador {
    let (menor, maior) = (lista[0].min(atual), lista[lista.len() - 1].max(atual));
    Contador::new(id, atual, menor..=maior, move |novo, _, cx| {
        let (abaixo, acima) = vizinhos(lista, atual);
        if let Some(valor) = if novo < atual { abaixo } else { acima } {
            motor.update(cx, |m, cx| m.mudar_config(|c| aplicar(c, valor), cx));
        }
    })
}

impl Configuracoes {
    /// A linha com o ↺, se o valor dela não é o de fábrica. O interruptor não precisa: um clique
    /// nele já é a volta.
    fn com_o_voltar(&self, linha: LinhaDeOpcao, atual: &serde_json::Map<String, serde_json::Value>, cx: &Context<Self>) -> LinhaDeOpcao {
        let campos = linha.campos_que_muda();
        if linha.de_interruptor() || !padrao::mudou(atual, campos) {
            return linha;
        }
        let vista = cx.entity().downgrade();
        linha.voltar(move |window, cx| {
            let _ = vista.update(cx, |este, cx| este.restaurar_a_linha(campos, window, cx));
        })
    }

    /// O que a busca achou: as partes pelo nome e as opções, cada grupo com o caminho dele no
    /// título, que leva à parte.
    fn achados(&self, termos: &[String], t: &Tela, atual: &serde_json::Map<String, serde_json::Value>, cx: &Context<Self>) -> Vec<AnyElement> {
        let busca::Achados { partes, grupos } = busca::procurar(termos, Parte::procuraveis().map(|p| (p, self.blocos(p, t, cx))));
        if partes.is_empty() && grupos.is_empty() {
            let buscado = self.busca.read(cx).value().trim().to_string();
            return vec![
                div()
                    .py(esp::E24)
                    .flex()
                    .justify_center()
                    .text_size(r(12.5))
                    .text_color(Cores::tenue())
                    .child(tr!("Nada com “{busca}”", busca = buscado))
                    .into_any_element(),
            ];
        }
        let mut achados = Vec::new();
        if !partes.is_empty() {
            let linhas = partes.into_iter().map(|parte| {
                div()
                    .id(SharedString::from(format!("cfg-ir-{}", parte.nome())))
                    .h(r(36.))
                    .flex()
                    .items_center()
                    .gap(esp::E8)
                    .pl(dentro_da_borda(12.))
                    .pr(linear::ITEM_LADO)
                    .cursor_pointer()
                    .hover(|s| s.bg(Cores::hover()))
                    .text_color(Cores::tenue())
                    .child(parte.simbolo().desenhar(14., t.window))
                    .child(div().flex_1().text_size(r(12.5)).font_weight(FontWeight::MEDIUM).text_color(Cores::texto()).child(parte.na_tela()))
                    .child(Icon::new(Lucide::ChevronRight).with_size(tam(t.window, 14.)))
                    .on_click(cx.listener(move |este, _, window, cx| este.ir_para(parte, window, cx)))
            });
            achados.push(linhas.fold(GrupoDeOpcoes::new(None), |g, l| g.linha(l)).into_any_element());
        }
        achados.extend(grupos.into_iter().enumerate().map(|(i, (parte, grupo))| {
            let da_parte = parte.na_tela();
            let titulo = match grupo.titulo() {
                Some(do_grupo) if *do_grupo != da_parte => SharedString::from(format!("{da_parte} › {do_grupo}")),
                _ => da_parte,
            };
            let vista = cx.entity().downgrade();
            let grupo = grupo.cada_opcao(|l| self.com_o_voltar(l, atual, cx)).com_titulo(titulo, move |window, cx| {
                let _ = vista.update(cx, |este, cx| este.ir_para(parte, window, cx));
            });
            div().id(("cfg-achado", i)).child(grupo).into_any_element()
        }));
        achados
    }

    /// A coluna da esquerda: o título, a busca e as partes em turmas, com a escolhida no azul do
    /// escolhido, que desliza. No diálogo estreito, só os ícones, com o nome na dica.
    fn coluna(&self, estreito: bool, buscando: bool, window: &Window, cx: &Context<Self>) -> Div {
        let atual = self.parte.na_coluna();
        let mut partes: Vec<AnyElement> = Vec::new();
        let (mut altura, mut marcada) = (0., None);
        for turma in partes::TURMAS {
            if !partes.is_empty() {
                partes.push(div().flex_none().h(r(VAO_DAS_TURMAS)).into_any_element());
                altura += VAO_DAS_TURMAS;
            }
            for parte in turma.iter().copied() {
                // Buscando, o que está à vista não é de uma parte só.
                let escolhida = parte == atual && !buscando;
                if escolhida {
                    marcada = Some(altura as usize);
                }
                altura += ALTURA_DA_PARTE;
                let item = div()
                    .id(SharedString::from(format!("cfg-parte-{}", parte.nome())))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(linear::PASSO_VAO)
                    .h(r(ALTURA_DA_PARTE))
                    .px(esp::E8)
                    .rounded(raio::CONTROLE)
                    .cursor_pointer()
                    .text_size(r(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if escolhida { Cores::texto() } else { Cores::texto_da_lista() })
                    // O fundo do escolhido é o marcador da coluna, que desliza (abaixo).
                    .when(!escolhida, |s| s.hover(|s| s.bg(Cores::hover()).text_color(Cores::texto())))
                    .child(div().flex_none().text_color(if escolhida { Cores::texto() } else { Cores::tenue_da_lista() }).child(parte.simbolo().desenhar(14., window)))
                    .map(|s| {
                        if estreito {
                            s.dica_no_ponteiro(move |window, cx| Tooltip::new(parte.na_tela()).build(window, cx))
                        } else {
                            s.child(div().flex_1().min_w_0().truncate().child(parte.na_tela()))
                        }
                    })
                    .on_click(cx.listener(move |este, _, window, cx| este.ir_para(parte, window, cx)));
                partes.push(item.into_any_element());
            }
        }
        // O passo de 1: a posição já vem em pontos, porque o vão entre as turmas quebra a conta por
        // linhas.
        let marcador = movimento::marcador("marcador-das-configuracoes", marcada, 0., 1., ALTURA_DA_PARTE, Cores::selecao(), raio::controle());
        let titulo = div()
            .flex_none()
            .h(r(26.))
            .px(esp::E8)
            .flex()
            .items_center()
            .text_size(r(14.))
            .font_weight(FontWeight::BOLD)
            .text_color(Cores::texto())
            .child(tr!("Configurações"));
        v_flex()
            .flex_none()
            .w(if estreito { r(40.) } else { r(184.) })
            .h_full()
            .pt(esp::E8)
            .px(linear::CAIXA_BAIXO)
            .gap(esp::E8)
            .when(!estreito, |d| d.child(titulo).child(campo_de_busca_pequeno("cfg-busca", &self.busca, window, cx).flex_none().bg(Cores::caixa_preta())))
            .child(
                div().id("cfg-partes").flex_1().min_h_0().overflow_y_scroll().pb(esp::E8).child(
                    v_flex()
                        .relative()
                        .child(div().absolute().top_0().left_0().right_0().bottom_0().child(marcador))
                        .children(partes),
                ),
            )
    }

    /// O alto do lado direito: o nome da parte, o Restaurar (só com algo trocado nela) e o Fechar.
    fn cabeca(&self, estreito: bool, buscando: bool, trocada: bool, window: &Window, cx: &Context<Self>) -> Div {
        let atual = self.parte;
        let botao = |id: &'static str, rotulo: SharedString| {
            botao_fantasma(id, None, rotulo, TamanhoBotao::Caixa, window, cx).h(r(26.)).text_size(r(11.5)).text_color(Cores::tenue())
        };
        let restaurar = if self.volta.as_ref().is_some_and(|v| v.onde.is_none_or(|onde| onde == atual)) {
            Some(botao("cfg-desfazer", tr!("Desfazer")).on_click(cx.listener(|este, _, window, cx| este.desfazer_a_volta(window, cx))))
        } else {
            trocada.then(|| {
                botao("cfg-restaurar", tr!("Restaurar"))
                    .tooltip(tr!("Voltar esta parte ao padrão"))
                    .on_click(cx.listener(move |este, _, window, cx| este.restaurar(Some(atual), window, cx)))
            })
        };
        let lupa = (estreito && !self.busca_aberta).then(|| {
            botao_icone("cfg-lupa", Lucide::Search, tr!("Buscar"), TamanhoBotao::Caixa, window, cx).on_click(cx.listener(|este, _, window, cx| este.focar_a_busca(window, cx)))
        });
        // Na parte de uma IA, a seta volta à lista das IAs, em Agentes.
        let voltar = (!buscando && atual.na_coluna() != atual).then(|| {
            botao_icone("cfg-voltar", Lucide::ArrowLeft, tr!("Voltar a Agentes"), TamanhoBotao::Caixa, window, cx)
                .on_click(cx.listener(|este, _, window, cx| este.ir_para(Parte::Agentes, window, cx)))
        });
        let titulo = if estreito && self.busca_aberta {
            div().flex_1().min_w_0().child(campo_de_busca_pequeno("cfg-busca", &self.busca, window, cx).h(r(26.)).bg(Cores::caixa_preta()))
        } else {
            let nome = if buscando { tr!("Resultados") } else { atual.na_tela() };
            div().flex_1().min_w_0().truncate().text_size(r(14.)).font_weight(FontWeight::BOLD).text_color(Cores::texto()).child(nome)
        };
        h_flex()
            .flex_none()
            .h(r(26.))
            // Na coluna dos títulos das linhas; com a seta de voltar, ela é que começa na margem.
            .pl(if voltar.is_some() { esp::E4 } else { dentro_da_borda(12.) })
            .gap(esp::E4)
            .children(voltar)
            .child(titulo)
            .children(restaurar.filter(|_| !buscando))
            .children(lupa)
            .child(botao_icone("cfg-fechar", Lucide::X, tr!("Fechar (Esc)"), TamanhoBotao::Caixa, window, cx).on_click(|_, window, cx| window.close_dialog(cx)))
    }
}

impl Render for Configuracoes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let termos = busca::palavras(&self.busca.read(cx).value());
        let buscando = !termos.is_empty();
        if self.parte == Parte::Bots && !buscando && self.bots.is_none() {
            let (motor, janela, bot) = (self.motor.clone(), self.janela.clone(), self.bot_pedido.take().map(super::bots::Escolha::Bot));
            self.bots = Some(cx.new(|cx| super::bots::TelaDoTime::new(motor, janela, super::bots::Modo::Configurar, bot, window, cx)));
        }
        if self.parte == Parte::Aparencia || buscando {
            self.preparar_cores(window, cx);
        }
        let entra_de = self.entra_de.take();
        let estreito = estreito(window, LARGURA_DAS_CONFIGURACOES);
        let altura = altura_do_corpo(
            f32::from(window.viewport_size().height),
            f32::from(tam(window, ALTURA_DAS_CONFIGURACOES)),
            f32::from(tam(window, FOLGA_DO_DIALOGO)),
            f32::from(tam(window, MENOR_CORPO)),
        );
        let config = self.motor.read(cx).config.clone();
        let em_json = padrao::em_json(&config);
        let (window, cx): (&Window, &Context<Self>) = (window, cx);
        let atual = self.parte;
        let tela = Tela { motor: self.motor.clone(), config: &config, estreito, window, cx };
        let mostra: Vec<AnyElement> = if buscando {
            self.achados(&termos, &tela, &em_json, cx)
        } else {
            self.blocos(atual, &tela, cx)
                .into_iter()
                .enumerate()
                .map(|(i, bloco)| match bloco {
                    Bloco::Grupo(grupo) => {
                        // O nome da parte já está no alto (a parte de uma IA).
                        let repete = i == 0 && grupo.titulo() == Some(&atual.na_tela());
                        let grupo = if repete { grupo.sem_titulo() } else { grupo };
                        grupo.cada_opcao(|l| self.com_o_voltar(l, &em_json, cx)).into_any_element()
                    }
                    Bloco::Peca(peca) => peca,
                })
                .collect()
        };
        let qual = if buscando { "busca" } else { atual.nome() };
        // A parte escolhida entra com fade e desliza do lado para onde se foi (de baixo descendo na
        // coluna, de cima subindo); abrir as Configurações não anima aqui (o diálogo já entra).
        let mostra = movimento::entrada_em(
            SharedString::from(format!("cfg-mostra-{qual}")),
            entra_de.is_some(),
            entra_de.unwrap_or(movimento::De::Parado),
            movimento::PAINEL,
            v_flex().w_full().gap(esp::E8).children(mostra),
        );
        div()
            .track_focus(&self.foco)
            .on_action(cx.listener(|este, _: &BuscarNaConversa, window, cx| este.focar_a_busca(window, cx)))
            // O Esc limpa a busca antes de fechar, e o Enter dela não fecha o diálogo.
            .on_action(cx.listener(move |este, _: &Cancel, window, cx| {
                if este.busca.read(cx).value().is_empty() && !(estreito && este.busca_aberta) {
                    return cx.propagate();
                }
                este.limpar_a_busca(window, cx);
                if estreito {
                    window.focus(&este.foco, cx);
                }
            }))
            .on_action(|_: &Confirm, _, _| {})
            .on_key_down(cx.listener(Self::tecla_para_a_busca))
            .flex()
            .h(px(altura))
            .child(self.coluna(estreito, buscando, window, cx))
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(esp::E8)
                    .px(linear::SECAO_LADO)
                    .child(self.cabeca(estreito, buscando, padrao::mudou(&em_json, atual.campos()), window, cx))
                    .child(
                        div()
                            // Uma rolagem para cada parte: com uma só, a próxima abria no meio.
                            .id(SharedString::from(format!("cfg-rola-{qual}")))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .pt(linear::CONTEXTO_VAO)
                            .pb(esp::E24)
                            .child(mostra),
                    )
                    // O pé esmaece na folga do fim: a linha que passa da borda não fica cortada a seco.
                    .child(div().absolute().left_0().right_0().bottom_0().h(esp::E24).rounded_br(raio::PECA).bg(crate::tema::gradiente_do_pe(Cores::preto()))),
            )
    }
}

#[cfg(test)]
mod testes {
    use super::{Atualizacao, Login, altura_do_corpo, letra_sobre, linha_do_claude, texto_do_estado, vizinhos};

    #[test]
    fn o_estado_da_ia_diz_versao_login_e_a_nova() {
        let e = texto_do_estado(true, Some((2, 1, 328)), Login::Com, Some((2, 1, 330)));
        assert_eq!((e.texto.as_str(), e.atencao), ("Versão 2.1.328 · com login · nova 2.1.330", false));
        // Sem login pede atenção; sem a versão lida, só "Instalado".
        let e = texto_do_estado(true, None, Login::Sem, None);
        assert_eq!((e.texto.as_str(), e.atencao), ("Instalado · sem login", true));
        // Dos ACP o Vitral não sabe o login: não inventa.
        assert_eq!(texto_do_estado(true, Some((1, 0, 3)), Login::NaoSabe, None).texto, "Versão 1.0.3");
        let fora = texto_do_estado(false, Some((1, 0, 0)), Login::Sem, None);
        assert_eq!((fora.instalada, fora.texto.as_str(), fora.atencao), (false, "Não instalado", false));
    }

    #[test]
    fn a_letra_da_pilula_de_cor_e_a_que_se_le() {
        let escura = |cor: u32| letra_sobre(gpui_kit::rgb(cor).into()).l < 0.5;
        // O azul do destaque parece escuro, mas a letra clara dava 2,7:1 nele.
        assert!(escura(0x709AFF));
        assert!(escura(0xD9E4FF));
        assert!(!escura(0x0C1118));
        assert!(!escura(0x041A59));
    }

    #[test]
    fn o_corpo_das_configuracoes_nunca_passa_da_janela() {
        // Janela alta: a altura de sempre.
        assert_eq!(altura_do_corpo(1200., 520., 150., 240.), 520.);
        // 150%: o corpo de 780 não cabe numa janela de 920 com a folga de 225.
        assert_eq!(altura_do_corpo(920., 780., 225., 360.), 695.);
        // Janela minúscula: o piso.
        assert_eq!(altura_do_corpo(300., 780., 225., 360.), 360.);
    }

    #[test]
    fn o_zoom_das_configuracoes_anda_na_mesma_faixa_dos_atalhos() {
        assert_eq!(super::zoom::FAIXA, 70..=200);
    }

    #[test]
    fn contador_anda_pela_lista_e_para_nas_pontas() {
        let lista = [1, 2, 3, 4, 6, 8];
        assert_eq!(vizinhos(&lista, 4), (Some(3), Some(6)));
        assert_eq!(vizinhos(&lista, 1), (None, Some(2)));
        assert_eq!(vizinhos(&lista, 8), (Some(6), None));
        // Valor que não está na lista (editado à mão): anda para o vizinho mais perto.
        assert_eq!(vizinhos(&lista, 5), (Some(4), Some(6)));
        assert_eq!(vizinhos(&lista, 20), (Some(8), None));
    }

    fn resposta(ok: bool, linhas: &[&str]) -> Atualizacao {
        Atualizacao { ok, linhas: linhas.iter().map(|l| l.to_string()).collect() }
    }

    #[test]
    fn a_linha_do_claude_code_diz_a_versao_e_o_que_esta_acontecendo() {
        let parada = linha_do_claude(Some((2, 1, 318)), 0, false, None);
        assert_eq!(parada.texto, "2.1.318 · a versão usada nas respostas");
        assert!(parada.espera.is_none() && parada.resposta.is_empty() && !parada.falhou);
        // Sem conseguir ler a versão, o Atualizar continua valendo.
        assert_eq!(linha_do_claude(None, 0, false, None).texto, "Não deu para ler a versão instalada");
        assert!(linha_do_claude(None, 0, false, None).espera.is_none());
        let rodando = linha_do_claude(Some((2, 1, 318)), 0, true, None);
        assert_eq!(rodando.texto, "Rodando o claude update…");
        assert!(rodando.andando && rodando.espera.is_some());
    }

    #[test]
    fn o_atualizar_espera_os_chats() {
        let um = linha_do_claude(Some((2, 1, 318)), 1, false, None).espera.unwrap();
        assert_eq!(um, "1 conversa está trabalhando ou com mensagem na fila: o Atualizar espera terminar");
        let tres = linha_do_claude(Some((2, 1, 318)), 3, false, None).espera.unwrap();
        assert_eq!(tres, "3 conversas estão trabalhando ou com mensagem na fila: o Atualizar espera terminarem");
    }

    #[test]
    fn a_resposta_do_claude_update_vai_inteira_na_linha() {
        // Em dia: o que ele imprimiu, sem a nota da próxima resposta (nada foi instalado).
        let em_dia = resposta(true, &["Current version: 2.1.318", "Claude Code is up to date (2.1.318)"]);
        let linha = linha_do_claude(Some((2, 1, 318)), 0, false, Some(&em_dia));
        assert_eq!(linha.resposta, em_dia.linhas);
        assert!(!linha.falhou);
        // Instalou: a nota entra, porque a versão nova só vale na próxima resposta.
        let nova = resposta(true, &["Successfully updated from 2.1.318 to version 2.1.320"]);
        let linha = linha_do_claude(Some((2, 1, 320)), 0, false, Some(&nova));
        assert_eq!(linha.resposta.len(), 2);
        assert!(linha.resposta[1].starts_with("A versão nova vale na próxima resposta"));
        assert!(!linha.falhou);
        // Falhou: o texto dele é o que explica (pasta sem permissão, npm, sem rede), em âmbar.
        let erro = resposta(false, &["Error: Failed to install native update", "Try running \"claude doctor\""]);
        let linha = linha_do_claude(Some((2, 1, 318)), 0, false, Some(&erro));
        assert!(linha.falhou && linha.resposta == erro.linhas && linha.espera.is_none());
    }

}
