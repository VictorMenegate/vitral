//! A licença do dono para o que o próprio Vitral faz a pedido de um chat: abrir um site no
//! navegador embutido e, em `motor/bots.rs`, acordar um bot que roda sem perguntar.
//!
//! As ferramentas `mcp__vitral__*` vão liberadas de antemão para o agente (`--allowedTools`), para
//! a mensagem entre chats não virar um pedido de permissão a cada uso. A primeira versão do
//! navegador herdou isso, e a revisão de 30/11/2026 mostrou o furo: qualquer chat abria qualquer
//! endereço, até da rede de casa, sem perguntar. Aqui o motor pergunta ele mesmo, pelo mesmo
//! cartão das outras permissões (`PedidoPermissao`), para qualquer agente:
//!
//! - o chat em "Sem perguntar" (ou o bot solto) passa direto, como em tudo;
//! - o navegador se libera por SITE: "Permitir" vale para aquela chamada, e "Não perguntar de
//!   novo" guarda a regra `site:<servidor>` na conversa (`modelo::regra_de_permissao`);
//! - o cartão responde por um canal que este módulo escuta: permitido, a ação guardada roda;
//!   negado, o agente recebe a recusa com o que você escreveu.

use super::*;
use crate::navegador::{Pedido, endereco_completo, site_do_endereco, so_do_aparelho};

/// O que fica esperando a sua resposta.
pub(super) enum AcaoGuardada {
    /// Uma ferramenta `navegador_*`: o site de que ela trata e os que o chat já tem liberados
    /// (`None`: o chat roda sem perguntar).
    Navegador { chat: String, chamada: Option<String>, ferramenta: String, argumentos: Value, site: Option<String>, liberados: Option<Vec<String>>, resposta: Sender<Resposta> },
    /// `pedir_ao_bot` de um chat que pergunta para um bot que roda sem perguntar.
    PedirAoBot { chat: String, bot: String, pedido: String, espera: bool, resposta: Sender<Resposta> },
    /// `falar_no_canal` de um chat que pergunta, citando um bot que roda sem perguntar.
    FalarNoCanal { chat: String, canal: String, texto: String, resposta: Sender<Resposta> },
    /// `navegador_pedir_ajuda`: o chat espera você fazer na página o que só você pode (a senha,
    /// o código, o CAPTCHA). O seu "Pronto" devolve a página como ficou.
    AjudaNoNavegador { chat: String, resposta: Sender<Resposta> },
}

/// A ferramenta com que um chat pede para você assumir a página dele (ideia do OpenBot, o
/// "takeover": o que você digita vai direto para a página e não passa pelo modelo).
pub const PEDIR_AJUDA: &str = "mcp__vitral__navegador_pedir_ajuda";

impl AcaoGuardada {
    fn recusar(self, motivo: &str) {
        if let AcaoGuardada::AjudaNoNavegador { resposta, .. } = self {
            let _ = resposta.try_send(Resposta::erro(format!("O usuário não fez o que você pediu na página ({motivo}). Não insista: siga sem isso ou diga a ele o que faltou.")));
            return;
        }
        let (AcaoGuardada::Navegador { resposta, .. } | AcaoGuardada::PedirAoBot { resposta, .. } | AcaoGuardada::FalarNoCanal { resposta, .. } | AcaoGuardada::AjudaNoNavegador { resposta, .. }) = self;
        let _ = resposta.try_send(Resposta::erro(format!("O usuário não permitiu: {motivo}")));
    }
}

/// O que o agente ouve ao tentar usar a aba que você assumiu.
pub const RECUSA_COM_VOCE: &str = "O usuário assumiu a sua aba no navegador do Vitral e está mexendo nela. Não use as \
ferramentas do navegador até ele devolver: termine o turno dizendo o que ia fazer na página, e siga quando ele mandar a \
próxima mensagem.";

/// Os sites que a conversa já liberou (as regras `site:` do "Não perguntar de novo").
pub(super) fn sites_liberados(chat: &Chat) -> Vec<String> {
    chat.permitidas.iter().filter_map(|regra| regra.strip_prefix("site:")).map(str::to_string).collect()
}

impl Motor {
    /// Uma ferramenta `navegador_*` de um chat: roda já se o site está liberado (ou o chat não
    /// pergunta), senão pede a você.
    pub(super) fn ferramenta_do_navegador(&mut self, chat: &Chat, chamada: Chamada, cx: &mut Context<Self>) {
        let Chamada { ferramenta, mut argumentos, resposta, .. } = chamada;
        // Qual chamada da conversa é esta (o quadro da página vai nela).
        let id = argumentos.as_object_mut().and_then(|a| a.remove(mcp::ID_DA_CHAMADA)).and_then(|id| id.as_str().map(str::to_string));
        // Você assumiu a página: o agente não mexe nela até você devolver (como no OpenBot, a
        // ação é recusada, não guardada para depois).
        if self.paginas_com_voce.contains(&chat.id) {
            let _ = resposta.try_send(Resposta::erro(RECUSA_COM_VOCE));
            return;
        }
        if ferramenta == "navegador_pedir_ajuda" {
            self.pedir_ajuda_no_navegador(chat, &argumentos, resposta, cx);
            return;
        }
        // O site de que o pedido trata: o do endereço pedido, ou o da página aberta na aba do chat
        // (cada chat tem a aba dele no navegador).
        let alvo = if ferramenta == "navegador_abrir" {
            match endereco_completo(argumentos["url"].as_str().unwrap_or_default()) {
                Some(url) => url,
                None => {
                    let _ = resposta.try_send(Resposta::erro("Só abro páginas da web (http ou https)."));
                    return;
                }
            }
        } else {
            self.navegador().estado(&chat.id).url
        };
        let site = site_do_endereco(&alvo);
        if site.as_deref().is_some_and(so_do_aparelho) {
            let _ = resposta.try_send(Resposta::erro("Esse endereço é da rede do próprio aparelho: não abro."));
            return;
        }
        let sem_perguntar = self.permissao_de(chat) == "bypassPermissions";
        let liberados = sites_liberados(chat);
        let precisa = !sem_perguntar && site.as_ref().is_some_and(|s| !liberados.contains(s));
        // O que o cartão mostra: os argumentos e o site (que é também de onde sai a regra).
        let mut entrada = argumentos.clone();
        if let Some(campos) = entrada.as_object_mut() {
            if ferramenta == "navegador_abrir" {
                campos.insert("url".into(), json!(alvo));
            }
            if let Some(site) = &site {
                campos.insert("site".into(), json!(site));
            }
        }
        let nome = format!("mcp__vitral__{ferramenta}");
        // A lista ganha o item do navegador enquanto um chat o usa.
        cx.notify();
        let acao = AcaoGuardada::Navegador { chat: chat.id.clone(), chamada: id, ferramenta, argumentos, site, liberados: (!sem_perguntar).then_some(liberados), resposta };
        if precisa {
            self.pedir_licenca(chat, &nome, entrada, acao, cx);
        } else {
            self.fazer(acao, cx);
        }
    }

    /// Você abriu um endereço pelo navegador ao lado da conversa: ele abre na aba do chat (o
    /// navegador é do agente, como no OpenBot), e o site fica liberado para esse chat, que foi
    /// você quem o levou lá. Os da rede do próprio aparelho continuam fora do alcance do agente.
    pub fn abrir_na_aba_do_chat(&mut self, chat: &str, texto: &str, cx: &mut Context<Self>) {
        self.navegador().pedir(chat, Pedido::Abrir(texto.to_string()));
        let site = endereco_completo(texto).and_then(|url| site_do_endereco(&url)).filter(|site| !so_do_aparelho(site));
        if let Some(site) = site.filter(|_| !chat.is_empty()) {
            let regra = format!("site:{site}");
            if self.chat_gravado(chat).is_some_and(|c| !c.permitidas.contains(&regra)) {
                self.mudar_chat(chat, |c| c.permitidas.push(regra), cx);
            }
        }
        cx.notify();
    }

    /// Um link clicado que abre no Vitral ("Links no Vitral"): a página vai para a aba do chat, mas
    /// o site não fica liberado para o agente. O link pode ter sido escrito por ele, e o clique não
    /// é o mesmo que digitar o endereço: para mexer na página, ele pede.
    pub fn abrir_link_na_aba_do_chat(&mut self, chat: &str, url: &str, cx: &mut Context<Self>) {
        self.navegador().pedir(chat, Pedido::Abrir(url.to_string()));
        cx.notify();
    }

    /// A página aberta na aba do chat, para o agente saber dela na próxima mensagem sua (você
    /// pode ter aberto ou mexido nela pelo navegador ao lado). Só o endereço: o título é da
    /// página, texto de terceiros.
    pub(super) fn pagina_na_aba_do_chat(&self, chat: &str) -> Option<String> {
        let url = self.navegador_aberto()?.estado(chat).url;
        (!url.is_empty() && url != "about:blank").then(|| {
            format!("[Vitral] A sua aba no navegador do Vitral está em {url} (o usuário pode ter aberto ou mexido nela). Para ver ou mexer nela, use navegador_ler, navegador_clicar e navegador_digitar.")
        })
    }

    /// `navegador_pedir_ajuda`: o chat pede para você assumir a página aberta na aba dele. Vale
    /// para qualquer chat, até o que roda sem perguntar: não é uma permissão, é um pedido de
    /// ajuda. O turno fica esperando você, e a janela abre o navegador na aba dele.
    fn pedir_ajuda_no_navegador(&mut self, chat: &Chat, argumentos: &Value, resposta: Sender<Resposta>, cx: &mut Context<Self>) {
        let motivo = crate::bots::uma_linha(argumentos["motivo"].as_str().unwrap_or_default(), 240);
        let pagina = self.navegador.as_ref().map(|n| n.estado(&chat.id).url).unwrap_or_default();
        let recusa = if motivo.is_empty() {
            Some("Diga em `motivo` o que o usuário precisa fazer na página.")
        } else if pagina.is_empty() || pagina == "about:blank" {
            Some("Não há página aberta na sua aba: abra a página antes, com navegador_abrir.")
        } else if self.ajuda_no_navegador(&chat.id).is_some() {
            Some("Você já pediu a ajuda do usuário nesta página: espere a resposta dele.")
        } else {
            None
        };
        if let Some(recusa) = recusa {
            let _ = resposta.try_send(Resposta::erro(recusa));
            return;
        }
        self.ajuda_a_mostrar = Some(chat.id.clone());
        let entrada = json!({ "motivo": motivo, "pagina": pagina });
        self.pedir_licenca(chat, PEDIR_AJUDA, entrada, AcaoGuardada::AjudaNoNavegador { chat: chat.id.clone(), resposta }, cx);
    }

    /// Você assume a aba de um chat no navegador (`sim`) ou a devolve: assumida, o agente não
    /// mexe nela.
    pub fn assumir_pagina(&mut self, chat: &str, sim: bool, cx: &mut Context<Self>) {
        let mudou = if sim { self.paginas_com_voce.insert(chat.to_string()) } else { self.paginas_com_voce.remove(chat) };
        if mudou {
            cx.notify();
        }
    }

    /// Devolve aos agentes todas as páginas que você tinha assumido (a tela cheia fechou).
    pub fn devolver_paginas(&mut self, cx: &mut Context<Self>) {
        if !self.paginas_com_voce.is_empty() {
            self.paginas_com_voce.clear();
            cx.notify();
        }
    }

    /// A aba do chat está com você (o "Assumir"), e o agente não mexe nela.
    pub fn pagina_com_voce(&self, chat: &str) -> bool {
        self.paginas_com_voce.contains(chat)
    }

    /// O pedido de ajuda aberto de um chat no navegador: o id do pedido e o que ele pede.
    pub fn ajuda_no_navegador(&self, chat: &str) -> Option<(String, String)> {
        self.permissoes.iter().find(|p| p.chat == chat && p.ferramenta == PEDIR_AJUDA).map(|p| (p.id.clone(), p.entrada["motivo"].as_str().unwrap_or_default().to_string()))
    }

    /// Abre o cartão de permissão do pedido e guarda a ação até você responder.
    pub(super) fn pedir_licenca(&mut self, chat: &Chat, ferramenta: &str, entrada: Value, acao: AcaoGuardada, cx: &mut Context<Self>) {
        let (responder, respondido) = smol::channel::bounded::<Resposta>(1);
        let pedido = texto_do_pedido(ferramenta, &entrada);
        self.permissoes.push(PedidoPermissao { id: novo_id(), chat: chat.id.clone(), ferramenta: ferramenta.to_string(), entrada, motivo_do_hook: None, chamada: None, resposta: responder });
        self.esperar_voce(&chat.id);
        self.registrar("permissao", &chat.id, &chat.id, &pedido);
        if !self.janela_ativa {
            self.notificar(chat, &pedido, Assunto::Pedido);
        }
        cx.spawn(async move |motor, cx| {
            // O cartão responde como responde ao Claude Code: `{"behavior": "allow" | "deny", …}`.
            // Sem resposta (o turno foi parado e o pedido saiu), a ação é recusada.
            let decisao = respondido.recv().await.ok().and_then(|r| serde_json::from_str::<Value>(&r.texto).ok());
            let _ = motor.update(cx, |m, cx| {
                match decisao {
                    Some(d) if d["behavior"] == "allow" => m.fazer(acao.permitida(), cx),
                    Some(d) => acao.recusar(d["message"].as_str().unwrap_or("sem explicação")),
                    None => acao.recusar("o pedido foi cancelado"),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Roda a ação (já permitida, ou que não precisava perguntar).
    fn fazer(&mut self, acao: AcaoGuardada, cx: &mut Context<Self>) {
        match acao {
            AcaoGuardada::PedirAoBot { chat, bot, pedido, espera, resposta } => {
                let feito = match self.chat_mut(&chat).map(Chat::copia_sem_itens) {
                    Some(chat) => self.pedir_ao_bot(&chat, &bot, pedido, espera, cx),
                    None => Resposta::erro("O chat que pediu não existe mais."),
                };
                let _ = resposta.try_send(feito);
            }
            AcaoGuardada::FalarNoCanal { chat, canal, texto, resposta } => {
                let feito = match self.chat_mut(&chat).map(Chat::copia_sem_itens) {
                    Some(chat) => self.falar_no_canal_de_um_chat(&chat, &canal, texto, cx),
                    None => Resposta::erro("O chat que pediu não existe mais."),
                };
                let _ = resposta.try_send(feito);
            }
            AcaoGuardada::AjudaNoNavegador { chat, resposta } => {
                // A página como você a deixou volta para o chat (a senha escrita num campo não
                // sai na leitura). É você quem a entrega: a licença por site não se aplica aqui.
                let responder: crate::navegador::AoResponder = Box::new(move |resultado| {
                    let _ = resposta.try_send(Resposta::ok(match resultado {
                        Ok(texto) => mcp::cortar_resposta(format!("O usuário disse que terminou. A página como ficou:\n\n{texto}")),
                        Err(erro) => format!("O usuário disse que terminou, mas a página não foi lida ({erro}). Use navegador_ler."),
                    }));
                });
                self.navegador().pedir(&chat, Pedido::Ferramenta { nome: "navegador_ler".into(), argumentos: json!({}), liberados: None, responder, quadro: None });
            }
            AcaoGuardada::Navegador { chat, chamada, ferramenta, argumentos, liberados, resposta, .. } => {
                let responder: crate::navegador::AoResponder = Box::new(move |resultado| {
                    let _ = resposta.try_send(match resultado {
                        Ok(texto) => Resposta::ok(mcp::cortar_resposta(texto)),
                        Err(erro) => Resposta::erro(erro),
                    });
                });
                let quadro = self.ao_fotografar_o_passo(&chat, chamada, &ferramenta, cx);
                self.navegador().pedir(&chat, Pedido::Ferramenta { nome: ferramenta, argumentos, liberados, responder, quadro: Some(quadro) });
            }
        }
    }
}

impl Motor {
    /// Quem recebe a foto da página depois de um passo do agente: ela vai para as imagens do chat e
    /// para a chamada dele na conversa, com o nome do que foi clicado no lugar do número (17/12/2026,
    /// "útil para ver o que está fazendo").
    fn ao_fotografar_o_passo(&self, chat: &str, chamada: Option<String>, ferramenta: &str, cx: &mut Context<Self>) -> crate::navegador::AoFotografar {
        let (entrega, chega) = smol::channel::bounded::<crate::navegador::Quadro>(1);
        let (chat, ferramenta) = (chat.to_string(), ferramenta.to_string());
        cx.spawn(async move |motor, cx| {
            // Sem foto (a ação falhou, a página caiu), o canal fecha e não há o que guardar.
            let Ok(quadro) = chega.recv().await else { return };
            let _ = motor.update(cx, |m, cx| m.guardar_o_quadro(&chat, chamada, &ferramenta, quadro, cx));
        })
        .detach();
        Box::new(move |quadro| {
            let _ = entrega.try_send(quadro);
        })
    }

    fn guardar_o_quadro(&mut self, chat: &str, chamada: Option<String>, ferramenta: &str, quadro: crate::navegador::Quadro, cx: &mut Context<Self>) {
        let pasta = self.dados.pasta_imagens(chat);
        let Some(c) = self.chat_mut(chat) else { return };
        let nome = format!("mcp__vitral__{ferramenta}");
        // Só o Claude Code diz qual é a chamada; nos outros, é a última dessa ferramenta.
        let Some(id) = chamada.or_else(|| {
            c.itens.iter().rev().find_map(|item| match item {
                Item::Ferramenta { id, nome: n, .. } if *n == nome => Some(id.clone()),
                _ => None,
            })
        }) else {
            return;
        };
        let imagem = crate::imagens_recebidas::ImagemRecebida { extensao: "jpg", bytes: quadro.jpeg };
        if !crate::imagens_recebidas::guardar_na_chamada(&mut c.itens, &id, &pasta, &[imagem]) {
            return;
        }
        if !quadro.alvo.is_empty()
            && let Some(Item::Ferramenta { resumo, .. }) = c.itens.iter_mut().rev().find(|item| matches!(item, Item::Ferramenta { id: i, .. } if *i == id))
        {
            *resumo = crate::navegacao::com_o_nome_do_alvo(resumo, &quadro.alvo);
        }
        self.chats_sujos.insert(chat.to_string());
        cx.notify();
    }
}

impl AcaoGuardada {
    /// A ação depois do seu "Permitir": o site dela vale para esta chamada.
    fn permitida(self) -> Self {
        match self {
            AcaoGuardada::Navegador { chat, chamada, ferramenta, argumentos, site, liberados, resposta } => {
                let liberados = liberados.map(|mut l| {
                    l.extend(site.clone());
                    l
                });
                AcaoGuardada::Navegador { chat, chamada, ferramenta, argumentos, site, liberados, resposta }
            }
            outra => outra,
        }
    }
}

#[cfg(test)]
mod testes {
    use super::sites_liberados;
    use crate::modelo::{Chat, regra_de_permissao};
    use serde_json::json;
    use std::path::{Path, PathBuf};

    #[test]
    fn o_navegador_se_libera_por_site() {
        let pasta = Path::new("/tmp");
        // Abrir, ler, clicar e escrever no mesmo site caem na mesma regra.
        let regra = |ferramenta: &str, entrada| regra_de_permissao(&format!("mcp__vitral__{ferramenta}"), &entrada, pasta);
        assert_eq!(regra("navegador_abrir", json!({"url": "https://loja.exemplo/a", "site": "loja.exemplo"})).as_deref(), Some("site:loja.exemplo"));
        assert_eq!(regra("navegador_clicar", json!({"alvo": "3", "site": "loja.exemplo"})).as_deref(), Some("site:loja.exemplo"));
        assert_eq!(regra("navegador_ler", json!({"site": "outro.exemplo"})).as_deref(), Some("site:outro.exemplo"));
        // Sem site (a página em branco) não há regra para guardar.
        assert_eq!(regra("navegador_ler", json!({})), None);
        // As outras ferramentas do Vitral continuam com a regra por nome.
        assert_eq!(regra("listar_chats", json!({})).as_deref(), Some("ferramenta:mcp__vitral__listar_chats"));
        let mut chat = Chat::novo("c1".into(), "x", PathBuf::from("/tmp"));
        chat.permitidas = vec!["edicoes".into(), "site:loja.exemplo".into(), "bash:ls".into(), "site:localhost:3000".into()];
        assert_eq!(sites_liberados(&chat), ["loja.exemplo", "localhost:3000"]);
        assert!(chat.permite("mcp__vitral__navegador_clicar", &json!({"alvo": "1", "site": "loja.exemplo"})));
        assert!(!chat.permite("mcp__vitral__navegador_abrir", &json!({"url": "https://x.io/", "site": "x.io"})));
    }
}
