//! As partes das Configurações: a coluna da esquerda e o que cada uma mostra.
//!
//! Uma parte devolve blocos: grupos de linhas, que a busca (`busca`) filtra e o "voltar ao padrão"
//! (`padrao`) marca, e as peças de outro feitio (a lista dos bots). Toda linha de opção diz os campos
//! do `Config` que muda (`LinhaDeOpcao::campos`), e a parte, os de todas as linhas dela
//! (`Parte::campos`): é deles que saem o ↺ da linha e o Restaurar do alto.

use gpui_kit::component::{Size, Sizable as _, h_flex};
use gpui_kit::*;

use super::{Configuracoes, DadosDoNavegador, Opcao, SUFIXO_DE_PORCENTO, botao_cfg, contador, instrucoes, menu_escolha, menu_escolha_campo, padrao, por_ou_tirar};
use crate::{
    escolhas::{Aparelho, Buscador, Escolha},
    modelo::{Agente, Config},
    motor::Motor,
    opcoes,
    tema::{Cores, Lucide, esp, r},
    ui::{
        composer::{DESCRICOES_DE_MODELO, ESFORCOS, MODELOS, MODOS},
        componentes::{
            Confirmacao, Contador, ControleSegmentado, GrupoDeOpcoes, LinhaDeOpcao, Marca, Segmento, Simbolo, Tom, TomConfirmacao, aviso,
            confirmar, icone_do_modo,
        },
        movimento::{self, Animacoes},
        zoom,
    },
};

/// As partes das Configurações, na coluna da esquerda (dono, 23/11/2026: "faz ser uma coluna na
/// esquerda com as configurações separadas em cada parte").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Parte {
    Geral,
    Aparencia,
    Notificacoes,
    Atalhos,
    Conversas,
    Lista,
    Arquivos,
    Navegador,
    Agentes,
    /// Os bots do time: a lista e os campos de cada um (`ui::bots`, no modo de configurar).
    Bots,
    Revisao,
    Memoria,
    /// As conversas daqui no app do Android (`celular`).
    Celular,
    Atualizacoes,
    ClaudeCode,
    Codex,
    Gemini,
    /// Um agente ACP novo (`agente_acp`), aberto pela lista das IAs.
    OutraIa(Agente),
}

/// As turmas da coluna, separadas por um vão: o app, a conversa e o que fica em volta dela, as IAs,
/// e o que liga para fora (30/12/2026: eram dez partes seguidas, e a "Conversas" juntava a lista, a
/// caixa, as abas, a voz e os arquivos).
///
/// O Claude Code, o Codex e o Gemini moram dentro de Agentes, que junta todas as IAs, com a versão, o
/// Instalar e o Atualizar de cada uma (dono, 26/11/2026: "melhora nas configurações pra ter uma aba
/// que junte todas"); a parte de cada uma abre por lá.
pub(super) const TURMAS: [&[Parte]; 4] = [
    &[Parte::Geral, Parte::Aparencia, Parte::Notificacoes, Parte::Atalhos],
    &[Parte::Conversas, Parte::Lista, Parte::Arquivos, Parte::Navegador],
    &[Parte::Agentes, Parte::Bots, Parte::Revisao, Parte::Memoria],
    &[Parte::Celular, Parte::Atualizacoes],
];

impl Parte {
    /// As partes da coluna, de cima para baixo.
    pub(super) fn da_coluna() -> impl Iterator<Item = Parte> {
        TURMAS.into_iter().flatten().copied()
    }

    /// As da coluna e as de cada IA, onde a busca procura.
    pub(super) fn procuraveis() -> impl Iterator<Item = Parte> {
        Self::da_coluna().chain([Parte::ClaudeCode, Parte::Codex, Parte::Gemini])
    }

    /// A parte da coluna que fica acesa: a de cada IA mora dentro de Agentes.
    pub(super) fn na_coluna(self) -> Parte {
        match self {
            Parte::ClaudeCode | Parte::Codex | Parte::Gemini | Parte::OutraIa(_) => Parte::Agentes,
            outra => outra,
        }
    }

    /// A parte de uma IA, aberta pela lista de Agentes.
    pub(super) fn da_ia(agente: Agente) -> Parte {
        match agente {
            Agente::Claude => Parte::ClaudeCode,
            Agente::Codex => Parte::Codex,
            Agente::Gemini => Parte::Gemini,
            outro => Parte::OutraIa(outro),
        }
    }

    pub(super) fn nome(self) -> &'static str {
        match self {
            Parte::Geral => "Geral",
            Parte::Aparencia => "Aparência",
            Parte::Notificacoes => "Notificações",
            Parte::Atalhos => "Atalhos",
            Parte::Conversas => "Conversas",
            Parte::Lista => "Lista",
            Parte::Arquivos => "Arquivos",
            Parte::Navegador => "Navegador",
            Parte::Agentes => "Agentes",
            Parte::Bots => "Bots",
            Parte::Revisao => "Revisão",
            Parte::Memoria => "Memória",
            Parte::Celular => "Celular",
            Parte::Atualizacoes => "Atualizações",
            Parte::ClaudeCode => "Claude Code",
            Parte::Codex => "Codex",
            Parte::Gemini => "Gemini",
            Parte::OutraIa(a) => a.programa(),
        }
    }

    /// O nome na língua de agora.
    pub(super) fn na_tela(self) -> SharedString {
        crate::i18n::traduzir(self.nome()).into()
    }

    /// O que vai à esquerda do nome na coluna: a marca do agente, o ícone do resto.
    pub(super) fn simbolo(self) -> Simbolo {
        Simbolo::icone(match self {
            Parte::Geral => Lucide::Settings,
            Parte::Aparencia => Lucide::Sun,
            Parte::Notificacoes => Lucide::Bell,
            Parte::Atalhos => Lucide::Keyboard,
            Parte::Conversas => Lucide::MessagesSquare,
            Parte::Lista => Lucide::Rows3,
            Parte::Arquivos => Lucide::Files,
            Parte::Navegador => Lucide::Compass,
            Parte::Agentes => Lucide::UsersRound,
            Parte::Bots => Lucide::Bot,
            Parte::Revisao => Lucide::Eye,
            Parte::Memoria => Lucide::Brain,
            Parte::Celular => Lucide::Smartphone,
            Parte::Atualizacoes => Lucide::RefreshCw,
            Parte::ClaudeCode => return Simbolo::Marca(Marca::Claude),
            Parte::Codex => return Simbolo::Marca(Marca::Codex),
            Parte::Gemini => return Simbolo::Marca(Marca::Gemini),
            Parte::OutraIa(a) => return Simbolo::Marca(Marca::do_agente(a)),
        })
    }

    /// Os campos do `Config` que a parte muda: o Restaurar dela os volta ao padrão. Um teste
    /// (`padrao`) cobra que todo campo novo entre aqui ou fique de fora de propósito.
    pub(super) fn campos(self) -> &'static [&'static str] {
        match self {
            Parte::Geral => &["lingua", "relogio", "ao_abrir", "segundo_plano", "confirmar_ao_fechar", "editor", "terminal"],
            Parte::Aparencia => &["letra_da_conversa", "letra_na_caixa", "paleta", "transparencia"],
            Parte::Notificacoes => &[
                "avisos_no_app",
                "avisar_fim",
                "avisar_fim_apos",
                "avisar_pedidos",
                "avisar_erros",
                "avisar_bots",
                "som_dos_avisos",
                "nao_perturbe",
                "nao_perturbe_de",
                "nao_perturbe_ate",
            ],
            Parte::Atalhos => &["atalhos"],
            Parte::Conversas => &[
                "largura_da_conversa",
                "imagens_na_conversa",
                "hora_sempre",
                "mensagem_presa",
                "quebrar_codigo",
                "trabalho_aberto",
                "pensamento",
                "saida_de_comando",
                "diffs_abertos",
                "enviar_com",
                "enter_na_fila",
                "esc_para",
                "seta_acima_percorre",
                "linhas_da_caixa",
                "colar_formatado",
                "sugerir_resposta",
                "voz_envia",
                "titulo_pelo_claude",
                "titulo_agente",
                "titulo_modelo",
                "chat_chamado_abre_aba",
                "fechar_aba_para_o_chat",
            ],
            Parte::Lista => &[
                "lista_agrupar",
                "lista_ordem",
                "lista_densidade",
                "lista_tempo",
                "numeros_so_com_ctrl",
                "novas_no_alto",
                "arquivar_apos_dias",
                "uso_no_canto",
                "anel_claude",
                "anel_codex",
                "anel_gemini",
            ],
            Parte::Arquivos => &["salvar_sozinho", "editor_quebra_linha", "contexto_do_diff", "lembrar_arquivos"],
            Parte::Navegador => &[
                "links_no_vitral",
                "paginas_pelo_navegador",
                "previa_do_navegador",
                "buscador",
                "aparelho_do_navegador",
                "navegador_descansa_min",
                "navegador_programa",
            ],
            Parte::Agentes => &[
                "agente_padrao",
                "modelo_chats",
                "modelos_padrao",
                "esforco_padrao",
                "agentes_do_ultracode",
                "frentes_por_vez",
                "aviso_sem_sinal_min",
                "consultar_versoes",
            ],
            Parte::Revisao => &[
                "revisar_edicoes",
                "revisao_quando",
                "revisao_minimo",
                "revisao_pula_planejar",
                "conferir_a_lista",
                "revisao_agente",
                "revisao_modelos",
                "revisao_foco",
                "revisao_manda_sozinha",
                "revisao_mostra_nada",
            ],
            Parte::Memoria => &["memoria_ao_terminar"],
            Parte::ClaudeCode => &["mcp_trabalhadores", "trocar_conta_no_limite"],
            Parte::Bots | Parte::Celular | Parte::Atualizacoes | Parte::Codex | Parte::Gemini | Parte::OutraIa(_) => &[],
        }
    }
}

/// O que uma parte mostra: um grupo de linhas, que a busca e o "voltar ao padrão" leem, ou uma peça
/// de outro feitio.
pub(super) enum Bloco {
    Grupo(GrupoDeOpcoes),
    Peca(AnyElement),
}

impl From<GrupoDeOpcoes> for Bloco {
    fn from(grupo: GrupoDeOpcoes) -> Self {
        Bloco::Grupo(grupo)
    }
}

impl From<AnyElement> for Bloco {
    fn from(peca: AnyElement) -> Self {
        Bloco::Peca(peca)
    }
}

/// O que uma linha precisa para nascer: o motor que grava, a configuração de agora e o espaço que há.
pub(super) struct Tela<'a> {
    pub motor: Entity<Motor>,
    pub config: &'a Config,
    /// O diálogo não coube na largura dele: o controle desce para baixo do texto.
    pub estreito: bool,
    pub window: &'a Window,
    pub cx: &'a App,
}

/// As opções de uma escolha cabem lado a lado? A conta é por alto, a 100%: as letras em 11,5 e as
/// margens de cada segmento. A que não cabe vira menu, então a mesma escolha pode ser uma coisa numa
/// língua e outra noutra.
fn cabe_lado_a_lado(nomes: &[SharedString], estreito: bool) -> bool {
    let largura: f32 = nomes.iter().map(|n| n.chars().count() as f32 * 6.3 + 24.).sum();
    largura <= if estreito { 300. } else { 340. }
}

/// Em quantos dias uma conversa parada se arquiva sozinha (0 = nunca).
const PRAZOS_ARQUIVAR: [u32; 4] = [0, 3, 7, 30];

impl Tela<'_> {
    /// O controle largo (os segmentados, os chips): no diálogo estreito, a linha de baixo inteira é
    /// dele.
    pub(super) fn largo(&self, linha: LinhaDeOpcao, controle: impl IntoElement) -> LinhaDeOpcao {
        if self.estreito { linha.campo(controle) } else { linha.controle(controle) }
    }

    /// Grava na hora o que `f` muda.
    pub(super) fn mudar<T: 'static>(&self, f: fn(&mut Config, T)) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let motor = self.motor.clone();
        move |valor, _, cx| motor.update(cx, |m, cx| m.mudar_config(|c| f(c, valor), cx))
    }

    /// Uma opção que liga e desliga.
    pub(super) fn liga(&self, linha: LinhaDeOpcao, ligado: bool, f: fn(&mut Config, bool)) -> LinhaDeOpcao {
        linha.interruptor(ligado, self.mudar(f))
    }

    /// Dois jeitos com nome para um sim ou não ("Corrigir" ou "Histórico"); `segundo` acende o da
    /// direita.
    pub(super) fn lados(&self, linha: LinhaDeOpcao, nomes: [SharedString; 2], segundo: bool, f: fn(&mut Config, bool)) -> LinhaDeOpcao {
        let mudar = self.mudar(f);
        self.uma_de(linha, nomes.into(), usize::from(segundo), move |i, window, cx| mudar(i == 1, window, cx))
    }

    /// Uma escolha fechada (`escolhas`).
    pub(super) fn escolha<E: Escolha>(&self, linha: LinhaDeOpcao, atual: E, f: fn(&mut Config, E)) -> LinhaDeOpcao {
        let mudar = self.mudar(f);
        let nomes = E::TODAS.iter().map(|e| crate::i18n::traduzir(e.nome()).into()).collect();
        self.uma_de(linha, nomes, atual.posicao(), move |i, window, cx| mudar(E::TODAS[i], window, cx))
    }

    /// Um número de uma lista curta, com o nome de cada um. O valor de fora dela (escrito à mão no
    /// arquivo) aparece no fim.
    pub(super) fn valores(&self, linha: LinhaDeOpcao, lista: &'static [u32], atual: u32, nome: fn(u32) -> SharedString, f: fn(&mut Config, u32)) -> LinhaDeOpcao {
        let mudar = self.mudar(f);
        let mut valores = lista.to_vec();
        if !valores.contains(&atual) {
            valores.push(atual);
        }
        let posicao = valores.iter().position(|v| *v == atual).unwrap_or(0);
        self.uma_de(linha, valores.iter().map(|v| nome(*v)).collect(), posicao, move |i, window, cx| mudar(valores[i], window, cx))
    }

    /// Uma entre as de `nomes`: lado a lado, ou num menu quando não cabem.
    pub(super) fn uma_de(&self, linha: LinhaDeOpcao, nomes: Vec<SharedString>, atual: usize, ao_mudar: impl Fn(usize, &mut Window, &mut App) + 'static) -> LinhaDeOpcao {
        let id = linha.id();
        if cabe_lado_a_lado(&nomes, self.estreito) {
            let controle = ControleSegmentado::new(id, nomes.into_iter().map(Segmento::new), atual, ao_mudar)
                .with_size(Size::Small)
                .chapado(true)
                .largura_total(self.estreito);
            return self.largo(linha, controle);
        }
        let atual = atual.to_string();
        let opcoes = nomes.into_iter().enumerate().map(|(i, nome)| Opcao::new(i.to_string(), nome)).collect();
        linha.controle(menu_escolha(id, Anchor::TopRight, opcoes, &atual, &atual, move |i, window, cx| ao_mudar(i.parse().unwrap_or(0), window, cx), self.window, self.cx))
    }

    /// Uma opção de texto, num menu.
    pub(super) fn menu(&self, linha: LinhaDeOpcao, opcoes: Vec<Opcao>, atual: &str, f: fn(&mut Config, String)) -> LinhaDeOpcao {
        let menu = menu_escolha(linha.id(), Anchor::TopRight, opcoes, atual, atual, self.mudar(f), self.window, self.cx);
        linha.controle(menu)
    }

    /// O ↺ da linha que mostra um valor entre vários do mesmo campo (o modelo de cada agente):
    /// volta só o que está à vista. O dos `campos` da linha voltaria todos.
    pub(super) fn com_volta(&self, linha: LinhaDeOpcao, trocada: bool, voltar: impl Fn(&mut Config) + 'static) -> LinhaDeOpcao {
        if !trocada {
            return linha;
        }
        let motor = self.motor.clone();
        linha.voltar(move |_, cx| motor.update(cx, |m, cx| m.mudar_config(|c| voltar(c), cx)))
    }

    /// O botão de uma linha, no lugar do controle.
    pub(super) fn botao(&self, linha: LinhaDeOpcao, rotulo: SharedString, ao_clicar: impl Fn(&mut Window, &mut App) + 'static) -> LinhaDeOpcao {
        let botao = botao_cfg(linha.id(), rotulo, self.window, self.cx).on_click(move |_, window, cx| ao_clicar(window, cx));
        linha.controle(botao)
    }
}

/// Uma linha que muda `campos` do `Config`.
pub(super) fn linha(id: &'static str, titulo: SharedString, campos: &'static [&'static str]) -> LinhaDeOpcao {
    LinhaDeOpcao::new(id, titulo).campos(campos)
}

/// "5 min", "1 h"; o zero é o nunca.
fn em_minutos(minutos: u32) -> SharedString {
    match minutos {
        0 => tr!("Nunca"),
        m if m.is_multiple_of(60) => format!("{} h", m / 60).into(),
        m => format!("{m} min").into(),
    }
}

/// Os modelos de `agente` para um menu, depois do `padrao`. O escolhido antes, que o catálogo de agora
/// não traz, continua na lista.
pub(super) fn opcoes_de_modelo(agente: Agente, padrao: Opcao, atual: &str) -> Vec<Opcao> {
    let mut opcoes = vec![padrao];
    match agente {
        Agente::Claude => opcoes.extend(MODELOS[1..].iter().zip(DESCRICOES_DE_MODELO).map(|((valor, nome), descricao)| {
            Opcao::new(*valor, SharedString::from(crate::i18n::traduzir(nome))).descricao(SharedString::from(crate::i18n::traduzir(descricao)))
        })),
        Agente::Codex => opcoes.extend(crate::agente_codex::modelos().into_iter().map(|m| Opcao::new(m.slug, m.nome))),
        outro => opcoes.extend(crate::agente_gemini::modelos_de(outro).into_iter().map(|m| Opcao::new(m.valor, m.nome))),
    }
    if !atual.is_empty() && !opcoes.iter().any(|o| o.valor == atual) {
        opcoes.push(Opcao::new(atual, atual.to_string()));
    }
    opcoes
}

/// Os programas de fora que este computador tem, lidos do disco uma vez, quando as Configurações abrem.
pub(super) struct Instalados {
    editores: Vec<(&'static str, &'static str)>,
    terminais: Vec<(&'static str, &'static str)>,
    navegadores: Vec<(&'static str, &'static str)>,
}

impl Instalados {
    pub(super) fn ler() -> Self {
        use crate::sistema::programas;
        Instalados {
            editores: programas::editores_instalados().into_iter().map(|e| (e.id, e.nome)).collect(),
            terminais: programas::terminais_instalados(),
            navegadores: crate::navegador::programas_instalados().into_iter().map(|p| (p.id, p.nome)).collect(),
        }
    }

    /// As opções de um menu: o automático (o primeiro da lista), os instalados e o escolhido que não
    /// está mais aqui.
    fn opcoes(lista: &[(&'static str, &'static str)], escolhido: &str) -> Vec<Opcao> {
        let automatico = lista.first().map_or_else(|| tr!("Nenhum instalado"), |(_, nome)| SharedString::from(*nome));
        let mut opcoes = vec![Opcao::new("", tr!("Automático")).descricao(automatico)];
        opcoes.extend(lista.iter().map(|(id, nome)| Opcao::new(*id, *nome)));
        if !escolhido.is_empty() && !lista.iter().any(|(id, _)| *id == escolhido) {
            opcoes.push(Opcao::new(escolhido, escolhido.to_string()).descricao(tr!("Não está instalado")));
        }
        opcoes
    }
}

impl Configuracoes {
    /// Os blocos de uma parte, na ordem da tela.
    pub(super) fn blocos(&self, parte: Parte, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let (estreito, window) = (t.estreito, t.window);
        match parte {
            Parte::Geral => self.geral(t, cx),
            Parte::Aparencia => self.aparencia(t, cx),
            Parte::Notificacoes => self.notificacoes(t, cx),
            Parte::Atalhos => self.atalhos(t, cx),
            Parte::Conversas => self.conversas(t),
            Parte::Lista => lista(t),
            Parte::Arquivos => vec![arquivos(t).into()],
            Parte::Navegador => self.navegador(t, cx),
            Parte::Agentes => self.agentes(t, cx),
            // Os bots: a lista e os campos do escolhido (dono, 30/11/2026: "as configurações têm
            // que ficar na parte de configurações").
            Parte::Bots => self.bots.clone().map(|b| b.into_any_element().into()).into_iter().collect(),
            Parte::Revisao => self.grupos_da_revisao(t, cx),
            Parte::Memoria => memoria(t),
            Parte::Celular => self.grupos_do_celular(estreito, window, cx),
            Parte::Atualizacoes => self.atualizacoes(t, cx),
            Parte::ClaudeCode => std::iter::once(self.claude_code(t, cx).into()).chain(self.grupos_das_contas(t, cx)).collect(),
            Parte::Codex => vec![self.grupo_do_agente(Agente::Codex, window, cx).into(), self.grupo_das_contas_codex(window, cx).into()],
            Parte::Gemini => vec![self.grupo_do_agente(Agente::Gemini, window, cx).into()],
            Parte::OutraIa(agente) => vec![self.grupo_da_ia_acp(agente, window, cx).into()],
        }
    }

    /// Geral: a língua, o que acontece ao abrir e ao fechar, os programas de fora e levar tudo isto
    /// para outro computador.
    fn geral(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let c = t.config;
        // A língua da interface: a do sistema (o padrão) ou uma das três, que vale na hora.
        let mut linguas = vec![Opcao::new("", tr!("Do sistema")).descricao(crate::i18n::do_sistema().nome())];
        linguas.extend(crate::i18n::Lingua::TODAS.into_iter().map(|l| Opcao::new(l.codigo(), l.nome())));
        let interface = GrupoDeOpcoes::new(None)
            .linha(t.menu(
                linha("cfg-lingua", tr!("Idioma"), &["lingua"])
                    .chaves(tr!("língua português inglês espanhol language"))
                    .info(tr!("Os textos do Vitral nesta língua. O agente também passa a responder nela; os pedidos que o Vitral manda a ele seguem em português.")),
                linguas,
                &c.lingua,
                |c, v| c.lingua = v,
            ))
            .linha(t.escolha(linha("cfg-relogio", tr!("Relógio"), &["relogio"]).chaves(tr!("hora am pm")), c.relogio, |c, v| c.relogio = v));

        let segue = crate::sem_janela::segue(self.motor.read(cx));
        let mut janela = GrupoDeOpcoes::new(Some(tr!("Janela")))
            .linha(t.escolha(
                linha("cfg-ao-abrir", tr!("Ao abrir"), &["ao_abrir"])
                    .chaves(tr!("iniciar começar abas painéis"))
                    .info(tr!("“Como estava” volta com as abas e os painéis de quando o Vitral fechou.")),
                c.ao_abrir,
                |c, v| c.ao_abrir = v,
            ))
            .linha(t.liga(
                linha("cfg-segundo-plano", tr!("Seguir com a janela fechada"), &["segundo_plano"])
                    .chaves(tr!("segundo plano bandeja minimizar encerrar"))
                    .info(tr!("As conversas e os bots seguem trabalhando depois que a janela fecha. Abra o Vitral de novo para vê-la; para encerrar de vez, use o botão do aviso que sai ao fechar.")),
                c.segundo_plano,
                |c, v| c.segundo_plano = v,
            ));
        // Seguindo com a janela fechada, fechar não para nada: não há o que perguntar.
        if !segue {
            janela = janela.linha(t.liga(
                linha("cfg-confirmar-fechar", tr!("Perguntar ao fechar"), &["confirmar_ao_fechar"])
                    .info(tr!("Só com conversa por terminar. Um arquivo com texto não salvo pergunta sempre.")),
                c.confirmar_ao_fechar,
                |c, v| c.confirmar_ao_fechar = v,
            ));
        }

        let mut fora = GrupoDeOpcoes::new(Some(tr!("Abrir com"))).linha(t.menu(
            linha("cfg-editor", tr!("Editor"), &["editor"]).chaves("vs code cursor zed sublime").info(tr!("Onde abrem os arquivos e as pastas do “Abrir no editor”.")),
            Instalados::opcoes(&self.instalados.editores, &c.editor),
            &c.editor,
            |c, v| c.editor = v,
        ));
        if !self.instalados.terminais.is_empty() {
            fora = fora.linha(t.menu(
                linha("cfg-terminal", tr!("Terminal"), &["terminal"]).chaves("console shell").info(tr!("Onde abrem os logins e as instalações dos agentes.")),
                Instalados::opcoes(&self.instalados.terminais, &c.terminal),
                &c.terminal,
                |c, v| c.terminal = v,
            ));
        }

        let levar = LinhaDeOpcao::new("cfg-levar", tr!("Levar para outro computador"))
            .chaves(tr!("exportar importar copiar backup"))
            .info(tr!("Copia as opções que você mudou e as suas instruções. No outro computador, abra esta mesma tela e clique em Importar. As contas, as pastas, o celular e o modo de permissão ficam de fora."))
            .descricao(match &self.aviso_da_copia {
                Some(Ok(texto)) => div().child(texto.clone()),
                Some(Err(texto)) => div().text_color(Cores::ambar()).child(texto.clone()),
                None => div().child(tr!("Pela área de transferência.")),
            });
        let configuracoes = GrupoDeOpcoes::new(Some(tr!("Suas opções")))
            .linha(
                levar.controle(
                    h_flex()
                        .gap(esp::E6)
                        .child(botao_cfg("cfg-importar", tr!("Importar"), t.window, cx).on_click(cx.listener(|este, _, window, cx| este.importar(window, cx))))
                        .child(botao_cfg("cfg-copiar", tr!("Copiar"), t.window, cx).on_click(cx.listener(|este, _, _, cx| este.copiar(cx)))),
                ),
            )
            .linha({
                let vista = cx.entity().downgrade();
                t.botao(LinhaDeOpcao::new("cfg-voltar-tudo", tr!("Voltar tudo ao padrão")).chaves(tr!("resetar restaurar zerar limpar")), tr!("Restaurar…"), move |window, cx| {
                    let vista = vista.clone();
                    confirmar(
                        Confirmacao {
                            tom: TomConfirmacao::Atencao,
                            icone: Lucide::RotateCcw.into(),
                            titulo: tr!("Voltar tudo ao padrão?"),
                            texto: tr!("As opções, as cores e os atalhos voltam a como vieram."),
                            detalhes: vec![
                                (Lucide::Check.into(), tr!("As conversas, as contas, os bots e as suas instruções ficam."), false),
                                (Lucide::Check.into(), tr!("O modo de permissão, o zoom e as animações também."), false),
                            ],
                            ok: tr!("Restaurar"),
                            cancelar: tr!("Cancelar"),
                            ok_perigo: false,
                        },
                        move |window, cx| {
                            let _ = vista.update(cx, |este, cx| este.restaurar(None, window, cx));
                        },
                        None,
                        window,
                        cx,
                    );
                })
            });
        vec![interface.into(), janela.into(), fora.into(), configuracoes.into()]
    }

    /// Aparência: o tamanho, as cores e o movimento.
    fn aparencia(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let c = t.config;
        let de_agora = zoom::porcentagem(cx);
        let tamanho = GrupoDeOpcoes::new(Some(tr!("Tamanho")))
            .linha(
                LinhaDeOpcao::new("cfg-zoom", tr!("Zoom"))
                    .chaves(tr!("escala fonte maior menor"))
                    .info(tr!("O mesmo zoom do Ctrl+roda: a lista, a caixa de mensagem, os menus e as conversas."))
                    .controle(Contador::new("cfg-zoom", de_agora, zoom::FAIXA, move |novo, _, cx| zoom::mudar(if novo > de_agora { 1 } else { -1 }, cx)).sufixo(SUFIXO_DE_PORCENTO)),
            )
            .linha(
                linha("cfg-letra", tr!("Letra"), &["letra_da_conversa"])
                    .chaves(tr!("fonte texto tamanho"))
                    .info(tr!("Muda só as mensagens: o texto, o código e os cartões delas. A lista, a caixa de mensagem e os menus seguem o zoom."))
                    .controle(contador("cfg-letra", &crate::tema::LETRAS_DA_CONVERSA, c.letra_da_conversa, t.motor.clone(), |c, v| c.letra_da_conversa = v).sufixo(SUFIXO_DE_PORCENTO)),
            )
            .linha(t.liga(
                linha("cfg-letra-caixa", tr!("Também na caixa"), &["letra_na_caixa"]).info(tr!("A caixa de mensagem usa o mesmo tamanho de letra das mensagens.")),
                c.letra_na_caixa,
                |c, v| c.letra_na_caixa = v,
            ));

        let (animacoes, sistema_sem) = movimento::animacoes(cx);
        let mut animar = LinhaDeOpcao::new("cfg-animacoes", tr!("Animações")).chaves(tr!("movimento transição")).info(tr!(
            "Desligadas, os popovers, os menus, as mensagens novas, a pílula dos segmentados e os anéis \
             aparecem direto no lugar, e o spinner fica parado. Vale para o app todo."
        ));
        if animacoes == Animacoes::SeguirGnome && sistema_sem {
            animar = animar.descricao(SharedString::from(crate::i18n::traduzir(movimento::SISTEMA_SEM_ANIMACOES)));
        }
        let mudar = t.mudar(|c: &mut Config, v: usize| c.transparencia = v as u8);
        let interface = GrupoDeOpcoes::new(Some(tr!("Interface")))
            .linha(t.uma_de(animar, vec![tr!("Do sistema"), tr!("Não")], usize::from(animacoes == Animacoes::Desligadas), |i, _, cx| {
                movimento::escolher_animacoes(if i == 1 { Animacoes::Desligadas } else { Animacoes::SeguirGnome }, cx);
            }))
            .linha(t.uma_de(
                linha("cfg-transparencia", tr!("Transparência"), &["transparencia"]).chaves(tr!("vidro opaco desfoque fundo")).info(tr!(
                    "Quanto o fundo azul da lista e o cinza da conversa deixam ver o que está atrás da janela. \
                     Com papel de parede claro, os níveis de cima deixam o texto mais fraco difícil de ler."
                )),
                crate::tema::NOMES_DA_TRANSPARENCIA.iter().map(|n| crate::i18n::traduzir(n).into()).collect(),
                usize::from(c.transparencia.min(3)),
                mudar,
            ));
        std::iter::once(tamanho.into()).chain(self.grupos_das_cores(t, cx)).chain([interface.into()]).collect()
    }

    /// Notificações: o aviso dentro do app, o que avisa pelo sistema e as horas de sossego.
    fn notificacoes(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let c = t.config;
        // Rodada de uso, item 3.1 (dono, 16/11/2026).
        let no_app = GrupoDeOpcoes::new(Some(tr!("No app"))).linha(t.liga(
            linha("cfg-avisos-no-app", tr!("Avisar no canto da janela"), &["avisos_no_app"])
                .info(tr!("Só para conversa fora de vista e só para o que trava trabalho: pedido de permissão, plano para aprovar e falha. O aviso fica até ser respondido e nunca pega o foco da caixa.")),
            c.avisos_no_app,
            |c, v| c.avisos_no_app = v,
        ));

        let mut no_sistema = GrupoDeOpcoes::new(Some(tr!("No sistema"))).linha(t.liga(
            linha("cfg-avisar-fim", tr!("Quando termina"), &["avisar_fim"])
                .chaves(tr!("notificação resposta pronta"))
                .info(tr!("Com a janela atrás ou a conversa fora de vista. Clicar na notificação abre a conversa.")),
            c.avisar_fim,
            |c, v| c.avisar_fim = v,
        ));
        if c.avisar_fim {
            no_sistema = no_sistema.linha(t.valores(
                linha("cfg-avisar-fim-apos", tr!("Só se demorar"), &["avisar_fim_apos"]).secundaria().info(tr!("Uma resposta mais rápida que isso termina sem aviso.")),
                &opcoes::ESPERAS_DO_FIM,
                c.avisar_fim_apos,
                |s| match s {
                    0 => tr!("Não"),
                    s if s < 60 => format!("{s} s").into(),
                    s => em_minutos(s / 60),
                },
                |c, v| c.avisar_fim_apos = v,
            ));
        }
        let testar = LinhaDeOpcao::new("cfg-notificacao", tr!("Testar o aviso"));
        let testar = match &self.teste_da_notificacao {
            Some(Ok(())) => testar.descricao(tr!("Enviada. Não apareceu? Veja o Não perturbe do sistema.")),
            Some(Err(erro)) => testar.aviso(erro.clone()),
            None => testar,
        };
        let vista = cx.entity().downgrade();
        let no_sistema = no_sistema
            .linha(t.liga(
                linha("cfg-avisar-pedidos", tr!("Pedidos"), &["avisar_pedidos"])
                    .chaves(tr!("permissão plano pergunta aprovar"))
                    .info(tr!("Uma permissão, um plano para aprovar ou uma pergunta. Fica na tela até o clique, e se responde dentro do app.")),
                c.avisar_pedidos,
                |c, v| c.avisar_pedidos = v,
            ))
            .linha(t.liga(
                linha("cfg-avisar-erros", tr!("Falhas"), &["avisar_erros"]).chaves(tr!("erro queda limite")).info(tr!("A conversa parou com erro ou bateu no limite do plano.")),
                c.avisar_erros,
                |c, v| c.avisar_erros = v,
            ))
            .linha(t.liga(
                linha("cfg-avisar-bots", tr!("Bots"), &["avisar_bots"]).chaves(tr!("fluxo etapa agendado")).info(tr!("Um fluxo que terminou, falhou ou espera você.")),
                c.avisar_bots,
                |c, v| c.avisar_bots = v,
            ))
            .linha(t.escolha(
                linha("cfg-som", tr!("Som"), &["som_dos_avisos"])
                    .chaves(tr!("barulho tocar silêncio"))
                    .info(tr!("“Quando precisa” toca só com o que espera você. No Windows, quem decide é o sistema.")),
                c.som_dos_avisos,
                |c, v| c.som_dos_avisos = v,
            ))
            .linha(t.botao(testar, tr!("Testar"), move |_, cx| {
                let _ = vista.update(cx, |este, cx| {
                    este.teste_da_notificacao = Some(este.motor.read(cx).testar_notificacao());
                    cx.notify();
                });
            }));

        let mut sossego = GrupoDeOpcoes::new(Some(tr!("Não perturbe"))).linha(t.liga(
            linha("cfg-nao-perturbe", tr!("Silenciar em um horário"), &["nao_perturbe"])
                .chaves(tr!("silêncio noite dormir"))
                .info(tr!("Nesse horário, só o que espera você ou falhou avisa, e sem som.")),
            c.nao_perturbe,
            |c, v| c.nao_perturbe = v,
        ));
        if c.nao_perturbe {
            let hora = |h: u32| -> SharedString { opcoes::texto_da_hora(h, 0, t.config.relogio).into() };
            // As horas de sempre de cada ponta; a de fora delas (escrita à mão) entra na lista.
            let menu = |id: &'static str, das: &[u32], atual: u32, f: fn(&mut Config, String)| {
                let mut horas = das.to_vec();
                if !horas.contains(&atual) {
                    horas.push(atual);
                }
                let atual = atual.to_string();
                menu_escolha_campo(id, Anchor::TopRight, horas.into_iter().map(|h| Opcao::new(h.to_string(), hora(h))).collect(), &atual, t.mudar(f), t.window, t.cx)
            };
            let horario = linha("cfg-nao-perturbe-horas", tr!("Horário"), &["nao_perturbe_de", "nao_perturbe_ate"]).secundaria();
            sossego = sossego.linha(
                horario.controle(
                    h_flex()
                        .gap(esp::E6)
                        .text_size(r(11.5))
                        .text_color(Cores::tenue())
                        .child(menu("cfg-nao-perturbe-de", &[12, 17, 18, 19, 20, 21, 22, 23, 0, 1], c.nao_perturbe_de, |c, v| c.nao_perturbe_de = v.parse().unwrap_or(22)))
                        .child(tr!("às"))
                        .child(menu("cfg-nao-perturbe-ate", &[5, 6, 7, 8, 9, 10, 11, 12, 13, 14], c.nao_perturbe_ate, |c, v| c.nao_perturbe_ate = v.parse().unwrap_or(7))),
                ),
            );
        }
        vec![no_app.into(), no_sistema.into(), sossego.into()]
    }

    /// Conversas: como se lê, quanto do trabalho aparece, a caixa de mensagem, a voz, o título e as abas.
    fn conversas(&self, t: &Tela) -> Vec<Bloco> {
        let c = t.config;
        // A pasta em que o "+" cria os chats (era "Escolher a pasta de trabalho…" no menu do logo).
        let escolhida = c.pasta_de_trabalho.as_deref();
        let janela = self.janela.clone();
        let pasta = GrupoDeOpcoes::new(None).linha(t.botao(
            LinhaDeOpcao::new("cfg-pasta-trabalho", tr!("Pasta das novas conversas"))
                .chaves(tr!("projeto diretório"))
                .info(tr!("O + e o Nova conversa usam esta pasta. As conversas que já existem ficam onde estão; para outra pasta, use “Conversa em outra pasta…”, no menu do logo."))
                .descricao(escolhida.map_or_else(|| tr!("Nenhuma escolhida").to_string(), crate::ui::dialogos::com_til)),
            if escolhida.is_some() { tr!("Trocar…") } else { tr!("Escolher…") },
            move |window, cx| {
                let _ = janela.update(cx, |este, cx| este.trocar_pasta_de_trabalho(window, cx));
            },
        ));

        let leitura = GrupoDeOpcoes::new(Some(tr!("Leitura")))
            .linha(t.escolha(
                linha("cfg-largura", tr!("Largura"), &["largura_da_conversa"]).chaves(tr!("coluna margem")).info(tr!("A coluna das mensagens e a caixa. “Cheia” ocupa o painel inteiro.")),
                c.largura_da_conversa,
                |c, v| c.largura_da_conversa = v,
            ))
            .linha(t.escolha(linha("cfg-imagens", tr!("Imagens"), &["imagens_na_conversa"]).chaves(tr!("foto print tamanho")), c.imagens_na_conversa, |c, v| {
                c.imagens_na_conversa = v
            }))
            .linha(t.lados(linha("cfg-hora", tr!("Hora das mensagens"), &["hora_sempre"]), [tr!("Ao apontar"), tr!("Sempre")], c.hora_sempre, |c, v| c.hora_sempre = v))
            .linha(t.liga(
                linha("cfg-mensagem-presa", tr!("Sua mensagem no alto"), &["mensagem_presa"]).info(tr!("O que você mandou fica preso no alto enquanto você lê a resposta.")),
                c.mensagem_presa,
                |c, v| c.mensagem_presa = v,
            ))
            .linha(t.liga(
                linha("cfg-quebrar-codigo", tr!("Quebrar linhas de código"), &["quebrar_codigo"]).info(tr!("O código, os diffs e as saídas quebram a linha em vez de rolar para o lado.")),
                c.quebrar_codigo,
                |c, v| c.quebrar_codigo = v,
            ));

        let trabalho = GrupoDeOpcoes::new(Some(tr!("Trabalho do agente")))
            .linha(t.liga(
                linha("cfg-trabalho-aberto", tr!("Passos abertos"), &["trabalho_aberto"])
                    .chaves(tr!("ferramentas detalhes"))
                    .info(tr!("O que o agente fez continua à vista depois que a resposta termina, sem recolher.")),
                c.trabalho_aberto,
                |c, v| c.trabalho_aberto = v,
            ))
            .linha(t.escolha(linha("cfg-pensamento", tr!("Pensamento"), &["pensamento"]).chaves(tr!("raciocínio")), c.pensamento, |c, v| c.pensamento = v))
            .linha(t.escolha(linha("cfg-saida", tr!("Saída dos comandos"), &["saida_de_comando"]).chaves("terminal bash"), c.saida_de_comando, |c, v| c.saida_de_comando = v))
            .linha(t.liga(linha("cfg-diffs-abertos", tr!("Diffs abertos"), &["diffs_abertos"]).chaves(tr!("edição mudança")), c.diffs_abertos, |c, v| c.diffs_abertos = v));

        let no_outro = |texto: SharedString| crate::ui::composer::na_tecla_do_outro(texto, c.enviar_com);
        let caixa = GrupoDeOpcoes::new(Some(tr!("Caixa de mensagem")))
            .linha(t.escolha(
                linha("cfg-enviar-com", tr!("Enviar com"), &["enviar_com"])
                    .chaves(tr!("enter quebrar linha tecla"))
                    .info(tr!("Com Ctrl+Enter, o Enter quebra a linha.")),
                c.enviar_com,
                |c, v| c.enviar_com = v,
            ))
            .linha(t.lados(
                linha("cfg-enter-turno", tr!("Enter durante resposta"), &["enter_na_fila"]).chaves(tr!("fila interromper")).info(no_outro(tr!(
                    "“Enviar já” entra na resposta em andamento; “Na fila” espera terminar. Ctrl+Enter faz o contrário. Num pedido de permissão ou pergunta, o Enter responde."
                ))),
                [tr!("Enviar já"), tr!("Na fila")],
                c.enter_na_fila,
                |c, v| c.enter_na_fila = v,
            ))
            .linha(t.escolha(
                linha("cfg-esc", tr!("Esc para parar"), &["esc_para"])
                    .chaves(tr!("interromper cancelar"))
                    .info(tr!("No automático, um Esc para a resposta; se ela tem agentes trabalhando, ele pede o segundo.")),
                c.esc_para,
                |c, v| c.esc_para = v,
            ))
            .linha(t.lados(
                linha("cfg-seta-acima", tr!("Seta ↑"), &["seta_acima_percorre"])
                    .info(tr!("“Histórico” traz de volta as mensagens já enviadas nesta conversa, uma por vez; ↓ avança. Para corrigir, use o lápis da mensagem.")),
                [tr!("Corrigir"), tr!("Histórico")],
                c.seta_acima_percorre,
                |c, v| c.seta_acima_percorre = v,
            ))
            .linha(t.valores(
                linha("cfg-linhas-caixa", tr!("Altura em linhas"), &["linhas_da_caixa"]).chaves(tr!("tamanho crescer")).info(tr!("Até onde a caixa cresce antes de rolar.")),
                &opcoes::LINHAS_DA_CAIXA,
                c.linhas_da_caixa,
                |n| n.to_string().into(),
                |c, v| c.linhas_da_caixa = v,
            ))
            .linha(t.liga(
                linha("cfg-colar", tr!("Colar com formatação"), &["colar_formatado"]).chaves("markdown html").info(tr!("Títulos, listas, links e tabelas copiados de uma página entram como Markdown.")),
                c.colar_formatado,
                |c, v| c.colar_formatado = v,
            ))
            .linha(t.liga(
                linha("cfg-sugerir", tr!("Sugerir mensagem"), &["sugerir_resposta"]).chaves(tr!("sugestão próxima tab")).info(tr!(
                    "Depois de cada resposta do Claude, o Claude Code adivinha o que você escreveria em seguida \
                     (“roda os testes”, “commita”). A sugestão aparece apagada na caixa vazia, e o Tab a põe na \
                     caixa. Quando o próximo passo não é óbvio, ele não sugere nada. É uma chamada curta, que \
                     reaproveita o cache da conversa."
                )),
                c.sugerir_resposta,
                |c, v| c.sugerir_resposta = v,
            ));

        let voz = GrupoDeOpcoes::new(Some(tr!("Voz")));
        // Qual microfone ouve. O escolhido que não está ligado agora continua na lista.
        let voz = if crate::voz::ESCOLHE_A_ENTRADA {
            let mut entradas = vec![Opcao::new("", tr!("O do sistema"))];
            entradas.extend(self.microfones.iter().map(|m| Opcao::new(m.id.clone(), m.nome.clone())));
            if !c.microfone.is_empty() && !self.microfones.iter().any(|m| m.id == c.microfone) {
                entradas.push(Opcao::new(c.microfone.clone(), tr!("Um que não está ligado")));
            }
            voz.linha(t.menu(
                LinhaDeOpcao::new("cfg-microfone", tr!("Microfone"))
                    .chaves(tr!("áudio gravar ditar"))
                    .info(tr!("O que o botão do microfone da caixa ouve. Se o escolhido não estiver ligado, vale o do sistema. A fala vira texto neste computador: o áudio não sai dele.")),
                entradas,
                &c.microfone,
                |c, v| c.microfone = v,
            ))
        } else {
            voz
        };
        let voz = voz.linha(t.liga(
            linha("cfg-voz-envia", tr!("Enviar ao terminar de falar"), &["voz_envia"]).chaves(tr!("ditar áudio microfone")).info(tr!("A fala vira mensagem enviada, sem passar pela caixa.")),
            c.voz_envia,
            |c, v| c.voz_envia = v,
        ));

        // As abas: o chat que outro chat põe para trabalhar e o fechar (dono, 24/11/2026).
        let abas = GrupoDeOpcoes::new(Some(tr!("Abas")))
            .linha(t.liga(
                linha("cfg-chat-chamado", tr!("Conversa chamada em aba"), &["chat_chamado_abre_aba"])
                    .info(tr!("Quando uma conversa abre ou chama outra, a outra entra numa aba ao fundo, sem tirar você do que está lendo.")),
                c.chat_chamado_abre_aba,
                |c, v| c.chat_chamado_abre_aba = v,
            ))
            .linha(t.liga(
                linha("cfg-fechar-aba", tr!("Parar ao fechar"), &["fechar_aba_para_o_chat"])
                    .info(tr!("Fechar a aba de uma conversa que está trabalhando também para a resposta. Se houver agentes em segundo plano, o Vitral pergunta antes.")),
                c.fechar_aba_para_o_chat,
                |c, v| c.fechar_aba_para_o_chat = v,
            ));
        vec![pasta.into(), leitura.into(), trabalho.into(), caixa.into(), voz.into(), titulo(t).into(), abas.into()]
    }

    /// Navegador: por onde os links e as páginas abrem, o que a conversa mostra e o programa.
    fn navegador(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let c = t.config;
        let paginas = GrupoDeOpcoes::new(None)
            .linha(t.liga(
                linha("cfg-links", tr!("Abrir links no Vitral"), &["links_no_vitral"])
                    .info(tr!("O link clicado numa conversa abre ao lado dela, no navegador do Vitral. Com Ctrl, abre no navegador do computador.")),
                c.links_no_vitral,
                |c, v| c.links_no_vitral = v,
            ))
            .linha(t.liga(
                linha("cfg-paginas-navegador", tr!("Páginas pelo navegador"), &["paginas_pelo_navegador"])
                    .chaves("webfetch")
                    .info(tr!("O navegador do Vitral abre num perfil próprio, sem os seus logins. O que pede login a IA pede para você fazer na página."))
                    .descricao(if c.paginas_pelo_navegador {
                        tr!("Ligado, as IAs abrem as páginas no navegador do Vitral, e você acompanha.")
                    } else {
                        tr!("Desligado, o Claude também lê páginas pelo WebFetch, sem você ver.")
                    }),
                c.paginas_pelo_navegador,
                |c, v| c.paginas_pelo_navegador = v,
            ))
            .linha(t.escolha(
                linha("cfg-previa", tr!("Prévia na conversa"), &["previa_do_navegador"]).chaves(tr!("vídeo página")).info(tr!("O que a conversa mostra enquanto a IA usa o navegador.")),
                c.previa_do_navegador,
                |c, v| c.previa_do_navegador = v,
            ))
            .linha(t.escolha::<Buscador>(
                linha("cfg-buscador", tr!("Buscador"), &["buscador"]).info(tr!("Para onde vai o que você digita na barra e não é endereço.")),
                c.buscador,
                |c, v| c.buscador = v,
            ))
            .linha(t.escolha::<Aparelho>(
                linha("cfg-aparelho", tr!("Tela de celular"), &["aparelho_do_navegador"]).chaves("mobile viewport").info(tr!("O tamanho que o navegador imita quando a IA abre uma página como celular.")),
                c.aparelho_do_navegador,
                |c, v| c.aparelho_do_navegador = v,
            ));

        let instalados = Instalados::opcoes(&self.instalados.navegadores, &c.navegador_programa);
        let vista = cx.entity().downgrade();
        let trocar = move |id: String, _: &mut Window, cx: &mut App| {
            let _ = vista.update(cx, |este, cx| {
                este.motor.update(cx, |m, cx| m.mudar_config(|c| c.navegador_programa = id, cx));
                este.reiniciar_o_navegador(cx);
            });
        };
        let programa = linha("cfg-navegador-programa", tr!("Programa"), &["navegador_programa"])
            .chaves("chrome chromium brave edge")
            .info(tr!("Cada um guarda os logins dele: ao trocar, as páginas abertas no navegador do Vitral fecham."));
        let menu = menu_escolha(programa.id(), Anchor::TopRight, instalados, &c.navegador_programa, &c.navegador_programa, trocar, t.window, t.cx);
        let vista = cx.entity().downgrade();
        let funcionamento = GrupoDeOpcoes::new(Some(tr!("Funcionamento")))
            .linha(programa.controle(menu))
            .linha(t.valores(
                linha("cfg-descansa", tr!("Fechar aba parada"), &["navegador_descansa_min"]).chaves(tr!("memória descansar")).info(tr!("A aba que ninguém usa nem olha libera a memória; ao voltar, a página abre de novo.")),
                &opcoes::DESCANSOS_DA_ABA,
                c.navegador_descansa_min,
                em_minutos,
                |c, v| c.navegador_descansa_min = v,
            ))
            .linha(t.botao(
                LinhaDeOpcao::new("cfg-navegador-dados", tr!("Dados das páginas")).chaves(tr!("cookies cache limpar logins histórico")).descricao(match self.dados_do_navegador {
                    DadosDoNavegador::Apagando => tr!("Apagando…"),
                    DadosDoNavegador::Apagados => tr!("Apagados."),
                    DadosDoNavegador::Guardados => tr!("Os logins, os cookies e o cache do navegador do Vitral."),
                }),
                tr!("Apagar…"),
                move |window, cx| {
                    let vista = vista.clone();
                    confirmar(
                        Confirmacao {
                            tom: TomConfirmacao::Perigo,
                            icone: Lucide::Trash.into(),
                            titulo: tr!("Apagar os dados das páginas?"),
                            texto: tr!("O navegador do Vitral fecha e sai de todos os sites em que você entrou por ele. O navegador do computador não muda."),
                            detalhes: Vec::new(),
                            ok: tr!("Apagar"),
                            cancelar: tr!("Cancelar"),
                            ok_perigo: true,
                        },
                        move |window, cx| {
                            let _ = vista.update(cx, |este, cx| este.apagar_dados_do_navegador(window, cx));
                        },
                        None,
                        window,
                        cx,
                    );
                },
            ));
        vec![paginas.into(), funcionamento.into()]
    }

    /// Agentes: a lista das IAs, como nasce uma conversa nova, o trabalho em paralelo e as versões.
    fn agentes(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let c = t.config;
        let agente = c.agente_padrao;
        // Os três de antes sempre; os ACP novos só instalados (a lista não fica com seis linhas de
        // "não achei").
        let agentes = Agente::TODOS
            .into_iter()
            .filter(|a| !a.acp() || *a == Agente::Gemini || a.instalado())
            .map(|a| {
                let descricao: SharedString = match a {
                    Agente::Claude => tr!("Claude Code"),
                    Agente::Codex if crate::agente_codex::instalado() => tr!("Codex, da OpenAI"),
                    Agente::Codex => tr!("Não achei o Codex neste computador"),
                    Agente::Gemini if crate::agente_gemini::instalado() => tr!("Gemini, do Google, pelo Antigravity CLI"),
                    Agente::Gemini => tr!("Não achei o Antigravity CLI (agy) neste computador"),
                    outro => outro.programa().into(),
                };
                Opcao::new(a.nome().to_lowercase(), a.nome()).descricao(descricao).simbolo(Simbolo::Marca(Marca::do_agente(a)))
            })
            .collect();
        let linha_do_agente = t.menu(
            linha("cfg-agente", tr!("Agente"), &["agente_padrao"])
                .chaves("claude codex gemini")
                .info(tr!("O Codex é o agente de código da OpenAI, e o Gemini, o do Google (pelo Antigravity CLI). Cada um usa o login e o plano dele, e precisa estar instalado neste computador.")),
            agentes,
            &agente.nome().to_lowercase(),
            |c, v| c.agente_padrao = Agente::TODOS.into_iter().find(|a| a.nome().eq_ignore_ascii_case(&v)).unwrap_or_default(),
        );

        // O modelo é o do agente escolhido acima: o do Claude mora no `modelo_chats`, e o de cada um
        // dos outros, no `modelos_padrao`.
        let modelo = LinhaDeOpcao::new("cfg-modelo-trab", tr!("Modelo")).info(tr!(
            "Padrão é o modelo que o próprio agente escolher. As versões exatas e as contas ficam no seletor de modelo da caixa."
        ));
        let linha_do_modelo = if agente == Agente::Claude {
            let padrao = Opcao::new("", tr!("Padrão")).descricao(tr!("O do seu Claude Code"));
            let modelo = t.com_volta(modelo, !c.modelo_chats.is_empty(), |c| c.modelo_chats.clear());
            t.menu(modelo, opcoes_de_modelo(agente, padrao, &c.modelo_chats), &c.modelo_chats, |c, v| c.modelo_chats = v)
        } else {
            let atual = c.modelos_padrao.get(&agente.nome().to_lowercase()).cloned().unwrap_or_default();
            let padrao = Opcao::new("", tr!("Padrão")).descricao(tr!("O modelo padrão do agente"));
            let modelo = t.com_volta(modelo, !atual.is_empty(), move |c| por_ou_tirar(&mut c.modelos_padrao, agente.nome().to_lowercase(), String::new()));
            t.menu(modelo, opcoes_de_modelo(agente, padrao, &atual), &atual, |c, v| {
                let agente = c.agente_padrao.nome().to_lowercase();
                por_ou_tirar(&mut c.modelos_padrao, agente, v);
            })
        };

        let esforcos = ESFORCOS.iter().map(|(_, nome)| crate::i18n::traduzir(nome).into()).collect();
        let mudar_esforco = t.mudar(|c: &mut Config, i: usize| c.esforco_padrao = ESFORCOS[i].0.to_string());
        let modos = MODOS
            .iter()
            .map(|(valor, nome, descricao)| {
                let (icone, cor) = icone_do_modo(valor);
                Opcao::new(*valor, SharedString::from(crate::i18n::traduzir(nome)))
                    .descricao(SharedString::from(crate::i18n::traduzir(descricao)))
                    .simbolo(Simbolo::Icone(icone, Some(cor)))
            })
            .collect();
        let novas = GrupoDeOpcoes::new(Some(tr!("Novas conversas")))
            .linha(linha_do_agente)
            .linha(linha_do_modelo)
            .linha(t.uma_de(
                linha("cfg-esforco", tr!("Esforço"), &["esforco_padrao"]).chaves(tr!("raciocínio pensar")).info(tr!("Quanto o modelo pensa antes de agir. No Auto, vale o padrão dele.")),
                esforcos,
                crate::ui::composer::indice_esforco(&c.esforco_padrao),
                mudar_esforco,
            ))
            .linha(t.menu(
                // Sem o ↺: o modo de fábrica é o que não pergunta nada, e só se escolhe pelo nome.
                LinhaDeOpcao::new("cfg-modo", tr!("Modo"))
                    .chaves(tr!("permissão perguntar planejar"))
                    .info(tr!("“Sem perguntar” é o mesmo do seu VS Code. Nos outros, os pedidos de permissão aparecem na conversa.")),
                modos,
                &c.permissao,
                |c, v| c.permissao = v,
            ));

        let trabalho = GrupoDeOpcoes::new(Some(tr!("Trabalho longo")))
            .linha(
                linha("cfg-agentes-por-vez", tr!("Agentes por vez"), &["agentes_do_ultracode"])
                    .chaves("ultracode")
                    .info(tr!("Quantos agentes um fluxo do Ultracode roda ao mesmo tempo. Mais agentes terminam antes, e gastam o plano e a memória do computador mais depressa."))
                    .controle(contador("cfg-agentes-por-vez", &opcoes::AGENTES_POR_VEZ, c.agentes_do_ultracode, t.motor.clone(), |c, v| c.agentes_do_ultracode = v)),
            )
            .linha(
                linha("cfg-frentes-por-vez", tr!("Frentes por vez"), &["frentes_por_vez"])
                    .chaves(tr!("dividir paralelo orquestrar"))
                    .info(tr!("Quando uma conversa divide o trabalho, quantas partes andam ao mesmo tempo. Duas que mexem na mesma pasta sempre esperam a vez."))
                    .controle(contador("cfg-frentes-por-vez", &opcoes::FRENTES_POR_VEZ, c.frentes_por_vez, t.motor.clone(), |c, v| c.frentes_por_vez = v)),
            )
            .linha(t.valores(
                linha("cfg-sem-sinal", tr!("Avisar sem sinal"), &["aviso_sem_sinal_min"]).chaves(tr!("travado parado demora")).info(tr!("Quanto tempo o agente fica calado até a conversa avisar que ele pode ter travado.")),
                &opcoes::SEM_SINAL,
                c.aviso_sem_sinal_min,
                em_minutos,
                |c, v| c.aviso_sem_sinal_min = v,
            ));

        // A versão nova dos agentes: consulta sozinha ao abrir a parte, ou só pelo botão.
        let mut versoes = GrupoDeOpcoes::new(Some(tr!("Versões"))).linha(t.lados(
            linha("cfg-consultar-versoes", tr!("Buscar versão nova"), &["consultar_versoes"])
                .chaves(tr!("atualizar"))
                .info(tr!("No automático, o Vitral avisa quando há versão nova do Claude Code ou do Codex. No manual, só quando você clica em “Consultar agora”.")),
            [tr!("Automático"), tr!("Manual")],
            !c.consultar_versoes,
            |c, manual| c.consultar_versoes = !manual,
        ));
        if !c.consultar_versoes {
            let vista = cx.entity().downgrade();
            versoes = versoes.linha(t.botao(LinhaDeOpcao::new("cfg-consultar-agora", tr!("Ver se há versão nova")), tr!("Consultar agora"), move |_, cx| {
                let _ = vista.update(cx, |este, cx| este.ler_os_instalados(true, cx));
            }));
        }
        self.grupos_das_ias(t.window, cx).into_iter().chain([novas, trabalho, versoes]).map(Bloco::from).collect()
    }

    /// Atualizações: a versão do Vitral e o que ajuda a pedir ajuda.
    fn atualizacoes(&self, t: &Tela, cx: &Context<Self>) -> Vec<Bloco> {
        let trabalhando = self.motor.read(cx).trabalhando();
        let versao = crate::ui::atualizacao::Vista::da_global(cx).map(|vista| crate::ui::atualizacao::grupo(&vista, trabalhando, t.window, cx));
        // A pasta de dados (era "Abrir a pasta de dados" no menu do logo).
        let pasta = self.motor.read(cx).dados.pasta.clone();
        let vista = cx.entity().downgrade();
        let ajuda = GrupoDeOpcoes::new(Some(tr!("Ajuda")))
            .linha(t.botao(
                LinhaDeOpcao::new("cfg-pasta-dados", tr!("Pasta de dados")).descricao(crate::ui::dialogos::com_til(&pasta)),
                tr!("Abrir"),
                move |_, cx| crate::sistema::abrir_pasta(&pasta, cx),
            ))
            .linha(t.botao(
                LinhaDeOpcao::new("cfg-diagnostico", tr!("Diagnóstico"))
                    .chaves(tr!("suporte problema relatório"))
                    .info(tr!(
                        "Um texto com a versão do Vitral, do Claude Code e do Codex, o sistema, onde ficam os dados, as \
                         opções ligadas e as últimas 40 linhas do registro de quedas. O que tem cara de chave ou token é \
                         coberto, a pasta pessoal vira ~, e nenhuma conversa entra."
                    ))
                    .descricao(if self.diagnostico_copiado {
                        tr!("Copiado. Cole no pedido de ajuda.")
                    } else {
                        tr!("Versões, sistema, caminhos e quedas. Sem chaves nem conversas.")
                    }),
                tr!("Copiar"),
                move |_, cx| {
                    let _ = vista.update(cx, |este, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(este.diagnostico(cx)));
                        este.diagnostico_copiado = true;
                        cx.notify();
                    });
                },
            ));
        versao.into_iter().chain([ajuda]).map(Bloco::from).collect()
    }

    /// A parte do Claude Code: a versão dele e os servidores MCP num cartão só, como as outras IAs.
    fn claude_code(&self, t: &Tela, cx: &Context<Self>) -> GrupoDeOpcoes {
        let ligado = t.config.mcp_trabalhadores;
        let janela = self.janela.clone();
        self.grupo_do_claude(t.window, cx)
            .linha(t.liga(
                linha("cfg-mcp", tr!("Servidores MCP"), &["mcp_trabalhadores"])
                    .info(tr!("No Haiku, muitos servidores MCP estouram o contexto."))
                    // A descrição acompanha o estado, como a da Memória da equipe: ligado, ela só
                    // falava do desligado.
                    .descricao(if ligado {
                        tr!("Ligado, as conversas usam também os servidores do seu Claude Code.")
                    } else {
                        tr!("Desligado, só as ferramentas do Vitral.")
                    }),
                ligado,
                |c, v| c.mcp_trabalhadores = v,
            ))
            // A lista dos servidores (era "Servidores MCP" no menu do logo).
            .linha(t.botao(LinhaDeOpcao::new("cfg-mcp-lista", tr!("Lista dos servidores MCP")), tr!("Ver…"), move |window, cx| {
                let _ = janela.update(cx, |este, cx| este.abrir_mcp(window, cx));
            }))
    }

    // ---------- o que os botões daqui fazem ----------

    fn copiar(&mut self, cx: &mut Context<Self>) {
        let texto = padrao::para_levar(&self.motor.read(cx).config);
        cx.write_to_clipboard(ClipboardItem::new_string(texto));
        self.aviso_da_copia = Some(Ok(tr!("Copiadas. No outro computador, clique em Importar.")));
        cx.notify();
    }

    fn importar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        let atual = self.motor.read(cx).config.clone();
        self.aviso_da_copia = Some(match padrao::trazer(&atual, &texto) {
            Some(nova) => {
                self.por_config(nova, window, cx);
                self.guardar_a_volta(None, atual, cx);
                Ok(tr!("Importadas."))
            }
            None => Err(tr!("Copie as configurações no outro computador antes.")),
        });
        cx.notify();
    }

    /// O navegador do Vitral abre com o programa de agora.
    pub(super) fn reiniciar_o_navegador(&self, cx: &App) {
        // Fora da tela: fechar o Chromium espera o processo sair.
        if let Some(navegador) = self.motor.read(cx).navegador_aberto() {
            cx.background_spawn(async move { navegador.reiniciar() }).detach();
        }
    }

    fn apagar_dados_do_navegador(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let navegador = self.motor.update(cx, |m, _| m.navegador());
        self.dados_do_navegador = DadosDoNavegador::Apagando;
        cx.notify();
        cx.spawn_in(window, async move |vista, cx| {
            let resultado = cx.background_spawn(async move { navegador.apagar_dados() }).await;
            let _ = vista.update_in(cx, |este, window, cx| {
                este.dados_do_navegador = match resultado {
                    Ok(()) => DadosDoNavegador::Apagados,
                    Err(erro) => {
                        use gpui_kit::component::WindowExt as _;
                        window.push_notification(aviso(Tom::Erro, tr!("Não deu para apagar: {erro}", erro = erro)), cx);
                        DadosDoNavegador::Guardados
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }
}

/// Lista: as seções, a ordem, o que cada linha mostra e o uso do plano embaixo dela.
fn lista(t: &Tela) -> Vec<Bloco> {
    let c = t.config;
    let conversas = GrupoDeOpcoes::new(None)
        .linha(t.escolha(linha("cfg-agrupar", tr!("Agrupar por"), &["lista_agrupar"]).chaves(tr!("seção projeto")), c.lista_agrupar, |c, v| c.lista_agrupar = v))
        .linha(t.escolha(linha("cfg-ordem", tr!("Ordenar por"), &["lista_ordem"]).chaves(tr!("ordem alfabética recente")), c.lista_ordem, |c, v| c.lista_ordem = v))
        .linha(t.escolha(linha("cfg-densidade", tr!("Altura das linhas"), &["lista_densidade"]).chaves(tr!("compacta espaço")), c.lista_densidade, |c, v| c.lista_densidade = v))
        .linha(t.escolha(linha("cfg-tempo", tr!("Tempo"), &["lista_tempo"]).chaves(tr!("hora data")), c.lista_tempo, |c, v| c.lista_tempo = v))
        .linha(t.lados(
            linha("cfg-numeros", tr!("Números"), &["numeros_so_com_ctrl"])
                .info(tr!("Os números ligam a aba à conversa na lista (e valem para o Alt+1 a 4). “Com Ctrl” mostra só enquanto você segura o Ctrl.")),
            [tr!("Sempre"), tr!("Com Ctrl")],
            c.numeros_so_com_ctrl,
            |c, v| c.numeros_so_com_ctrl = v,
        ))
        .linha(t.liga(
            linha("cfg-novas-no-alto", tr!("Respostas novas no alto"), &["novas_no_alto"]).chaves(tr!("não lida novidade")).info(tr!("As conversas que você ainda não leu ficam numa seção no alto da lista.")),
            c.novas_no_alto,
            |c, v| c.novas_no_alto = v,
        ))
        .linha(t.valores(
            linha("cfg-arquivar", tr!("Arquivar inativas"), &["arquivar_apos_dias"])
                .info(tr!("Vale para conversas sem novidade há esse tempo, já lidas, sem fila e sem pedido aberto. As fixadas ficam.")),
            &PRAZOS_ARQUIVAR,
            c.arquivar_apos_dias,
            |dias| if dias == 0 { tr!("Nunca") } else { tr!("{n} dias", n = dias) },
            |c, v| c.arquivar_apos_dias = v,
        ));
    // Os anéis voltaram para baixo do × no mesmo dia em que foram ao cabeçalho (dono, 16/11/2026).
    let mut uso = GrupoDeOpcoes::new(Some(tr!("Uso do plano"))).linha(t.liga(
        linha("cfg-uso-no-canto", tr!("Mostrar embaixo da lista"), &["uso_no_canto"])
            .chaves(tr!("anel limite cota"))
            .info(tr!("Cada anel é a janela de 5 horas por fora e a da semana por dentro. O clique abre os detalhes e as contas.")),
        c.uso_no_canto,
        |c, v| c.uso_no_canto = v,
    ));
    if c.uso_no_canto {
        uso = uso
            .linha(t.liga(linha("cfg-anel-claude", Agente::Claude.nome().into(), &["anel_claude"]).chaves(tr!("anel")).secundaria(), c.anel_claude, |c, v| c.anel_claude = v))
            .linha(t.liga(linha("cfg-anel-codex", Agente::Codex.nome().into(), &["anel_codex"]).chaves(tr!("anel")).secundaria(), c.anel_codex, |c, v| c.anel_codex = v))
            .linha(t.liga(linha("cfg-anel-gemini", Agente::Gemini.nome().into(), &["anel_gemini"]).chaves(tr!("anel")).secundaria(), c.anel_gemini, |c, v| c.anel_gemini = v));
    }
    vec![conversas.into(), uso.into()]
}

/// Arquivos: o editor da direita e os diffs.
fn arquivos(t: &Tela) -> GrupoDeOpcoes {
    let c = t.config;
    GrupoDeOpcoes::new(None)
        .linha(t.liga(
            linha("cfg-salvar-sozinho", tr!("Salvar sozinho"), &["salvar_sozinho"]).chaves(tr!("gravar automático")).info(tr!("Desligado, o arquivo grava no Ctrl+S e ao sair dele.")),
            c.salvar_sozinho,
            |c, v| c.salvar_sozinho = v,
        ))
        .linha(t.liga(linha("cfg-editor-quebra", tr!("Quebrar linhas ao editar"), &["editor_quebra_linha"]), c.editor_quebra_linha, |c, v| c.editor_quebra_linha = v))
        .linha(t.valores(
            linha("cfg-contexto-diff", tr!("Linhas em volta no diff"), &["contexto_do_diff"]).chaves(tr!("contexto mudança")).info(tr!("Quanto do arquivo aparece antes e depois de cada mudança.")),
            &opcoes::CONTEXTOS_DO_DIFF,
            c.contexto_do_diff,
            |n| if n == 0 { tr!("O arquivo todo") } else { n.to_string().into() },
            |c, v| c.contexto_do_diff = v,
        ))
        .linha(t.liga(
            linha("cfg-lembrar-arquivos", tr!("Lembrar filtros"), &["lembrar_arquivos"]).info(tr!("Mantém “Mostrar ignorados” e “Ignorar espaço em branco” como você deixou ao reabrir o Vitral.")),
            c.lembrar_arquivos,
            |c, v| c.lembrar_arquivos = v,
        ))
}

/// Quem dá o título das conversas e com que modelo (dono, 27/11/2026: "pode fazer", o título pelo
/// modelo escolhido). O automático é o de antes: o Claude Code no chat dele, o Haiku nos outros.
fn titulo(t: &Tela) -> GrupoDeOpcoes {
    let c = t.config;
    let mut grupo = GrupoDeOpcoes::new(Some(tr!("Título"))).linha(t.liga(
        linha("cfg-titulo-claude", tr!("Título automático"), &["titulo_pelo_claude"])
            .chaves(tr!("nome renomear"))
            .info(tr!("Depois da primeira mensagem, uma IA dá o título. Nomes que você deu ficam como estão; o clique direito volta ao título anterior.")),
        c.titulo_pelo_claude,
        |c, v| c.titulo_pelo_claude = v,
    ));
    if !c.titulo_pelo_claude {
        return grupo;
    }
    let mut titulador = vec![Opcao::new("", tr!("Automático")).descricao(tr!("O Claude Code na conversa do Claude, o Haiku nas outras"))];
    titulador.extend(crate::titulo::TITULADORES.into_iter().map(|a| {
        Opcao::new(a.nome().to_lowercase(), a.nome()).descricao(if a.instalado() { tr!("Em toda conversa") } else { tr!("Não instalado") })
    }));
    grupo = grupo.linha(t.menu(linha("cfg-titulo-agente", tr!("IA do título"), &["titulo_agente"]).secundaria(), titulador, &c.titulo_agente, |c, v| {
        // Outro agente, outro catálogo: o modelo volta ao padrão dele.
        c.titulo_agente = v;
        c.titulo_modelo.clear();
    }));
    let Some(agente) = crate::titulo::TITULADORES.into_iter().find(|a| a.nome().eq_ignore_ascii_case(c.titulo_agente.trim())) else {
        return grupo;
    };
    let padrao = Opcao::new("", tr!("Padrão")).descricao(match crate::titulo::modelo_padrao(agente) {
        Some(_) => tr!("O Haiku, o mais rápido e barato"),
        None => tr!("O modelo padrão do agente"),
    });
    grupo.linha(t.menu(
        linha("cfg-titulo-modelo", tr!("Modelo do título"), &["titulo_modelo"]).secundaria(),
        opcoes_de_modelo(agente, padrao, &c.titulo_modelo),
        &c.titulo_modelo,
        |c, v| c.titulo_modelo = v,
    ))
}

/// Memória: o que as conversas sabem de saída e o que guardam ao terminar.
fn memoria(t: &Tela) -> Vec<Bloco> {
    let c = t.config;
    let abrir = t.motor.clone();
    let vazio = c.instrucoes.trim().is_empty();
    let instrucoes = GrupoDeOpcoes::new(Some(tr!("Instruções"))).linha(t.botao(
        LinhaDeOpcao::new("cfg-instrucoes", tr!("Para todas as conversas"))
            .chaves(tr!("prompt regras preferências"))
            .info(tr!("O texto entra no fim do prompt de sistema de cada conversa, do Claude e do Codex, depois do que o Vitral já manda (a pasta da conversa e as regras dela). Vale a partir da próxima mensagem."))
            .descricao(div().line_clamp(2).child(crate::prompts::resumo_das_instrucoes(&c.instrucoes))),
        if vazio { tr!("Escrever…") } else { tr!("Editar…") },
        move |window, cx| instrucoes::abrir(abrir.clone(), window, cx),
    ));
    let ligada = !c.memoria_da_equipe.is_empty();
    let abrir = t.motor.clone();
    let memoria = GrupoDeOpcoes::new(Some(tr!("Memória")))
        .linha(t.liga(
            linha("cfg-memoria", tr!("Guardar aprendizados"), &["memoria_ao_terminar"])
                .info(tr!("Depois de mexer em arquivos, o agente avalia uma vez se há algo a guardar na memória ou nas instruções do projeto.")),
            c.memoria_ao_terminar,
            |c, v| c.memoria_ao_terminar = v,
        ))
        .linha(t.botao(
            LinhaDeOpcao::new("cfg-memoria-equipe", tr!("Memória da equipe"))
                .chaves("ai-memory")
                .info(tr!("Servidor ai-memory da empresa: as conversas do Claude consultam e registram o que vale para a equipe. O que você digita e a saída das ferramentas não saem deste computador."))
                .descricao(if ligada { tr!("Ligada a {servidor}", servidor = c.memoria_da_equipe) } else { tr!("Desligada") }),
            if ligada { tr!("Trocar…") } else { tr!("Ligar…") },
            move |window, cx| crate::ui::memoria_equipe::abrir(abrir.clone(), window, cx),
        ));
    vec![instrucoes.into(), memoria.into()]
}

#[cfg(test)]
mod testes {
    // Sem `super::*`: o `gpui_kit::*` lá de cima traz um `test` que troca o `#[test]`.
    use super::{Instalados, Parte, SharedString, TURMAS, cabe_lado_a_lado, em_minutos};
    use crate::i18n::Lingua;

    #[test]
    fn as_partes_da_coluna_vem_em_turmas() {
        let nomes: Vec<Vec<&str>> = TURMAS.iter().map(|t| t.iter().map(|p| p.nome()).collect()).collect();
        assert_eq!(
            nomes,
            [
                vec!["Geral", "Aparência", "Notificações", "Atalhos"],
                vec!["Conversas", "Lista", "Arquivos", "Navegador"],
                vec!["Agentes", "Bots", "Revisão", "Memória"],
                vec!["Celular", "Atualizações"],
            ]
        );
        // As IAs (Claude Code, Codex, Gemini) moram dentro de Agentes desde 26/11/2026, e a busca as acha.
        for ia in [Parte::ClaudeCode, Parte::Codex, Parte::Gemini] {
            assert_eq!(ia.na_coluna(), Parte::Agentes);
            assert!(Parte::da_coluna().all(|p| p != ia) && Parte::procuraveis().any(|p| p == ia));
        }
    }

    #[test]
    fn todo_nome_de_parte_tem_traducao() {
        for parte in Parte::procuraveis() {
            // As marcas não se traduzem.
            if !matches!(parte, Parte::ClaudeCode | Parte::Codex | Parte::Gemini | Parte::Bots) {
                for lingua in [Lingua::Ingles, Lingua::Espanhol] {
                    assert!(crate::i18n::tem_traducao(lingua, parte.nome()), "sem tradução: {}", parte.nome());
                }
            }
        }
    }

    #[test]
    fn a_escolha_que_nao_cabe_vira_menu() {
        let nomes = |lista: &[&'static str]| lista.iter().map(|n| SharedString::from(*n)).collect::<Vec<_>>();
        assert!(cabe_lado_a_lado(&nomes(&["Data", "Pasta", "Agente", "Nada"]), false));
        assert!(cabe_lado_a_lado(&nomes(&["Auto", "Baixo", "Médio", "Alto", "Extra", "Máximo"]), false));
        // Cinco buscadores não cabem ao lado do nome da linha; os seis esforços, no diálogo estreito, também não.
        assert!(!cabe_lado_a_lado(&nomes(&["DuckDuckGo", "Google", "Bing", "Brave Search", "Startpage"]), false));
        assert!(!cabe_lado_a_lado(&nomes(&["Auto", "Baixo", "Médio", "Alto", "Extra", "Máximo"]), true));
        assert!(cabe_lado_a_lado(&nomes(&["Data", "Pasta", "Agente", "Nada"]), true));
    }

    #[test]
    fn o_prazo_se_le_em_minutos_e_horas() {
        assert_eq!([5, 60, 120, 90].map(|m| em_minutos(m).to_string()), ["5 min", "1 h", "2 h", "90 min"]);
        assert_eq!(em_minutos(0), "Nunca");
    }

    #[test]
    fn o_menu_dos_programas_diz_qual_e_o_automatico() {
        let opcoes = Instalados::opcoes(&[("code", "VS Code"), ("zed", "Zed")], "cursor");
        let nomes: Vec<(&str, Option<String>)> = opcoes.iter().map(|o| (o.valor.as_str(), o.descricao.as_ref().map(|d| d.to_string()))).collect();
        assert_eq!(nomes, [("", Some("VS Code".into())), ("code", None), ("zed", None), ("cursor", Some("Não está instalado".into()))]);
        assert_eq!(Instalados::opcoes(&[], "").len(), 1);
    }
}
