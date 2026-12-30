//! A memória do projeto no motor: onde ela está para cada conversa, o que os outros agentes ficam
//! sabendo dela e a arrumação, que é uma conversa em Planejar aberta a pedido. As regras são puras e
//! moram em `crate::memoria_do_projeto`; a tela é o grupo Memória dos Detalhes (`ui/orquestra.rs`).

use super::*;
use crate::memoria_do_projeto::{self as regras, Saude};

impl Motor {
    /// A pasta em que o Claude Code guarda a configuração da conta desta conversa: é dela que sai a
    /// pasta da memória (`regras::pasta`).
    pub fn config_do_claude(&self, chat: &Chat) -> Option<PathBuf> {
        self.conta_para(chat).pasta().or_else(crate::importar::pasta_do_claude)
    }

    /// O que o prompt dos outros agentes diz da memória do projeto. O Claude Code já a lê sozinho, e
    /// quem desligou a memória nas Configurações não quer ninguém lendo.
    pub(super) fn ponteiro_da_memoria(&self, chat: &Chat) -> Option<String> {
        if chat.agente == Agente::Claude || !self.config.memoria_ao_terminar || self.sem_pasta(chat) {
            return None;
        }
        let pasta = regras::pasta(&self.config_do_claude(chat)?, &chat.cwd, dirs::home_dir().as_deref())?;
        Some(regras::ponteiro(&pasta))
    }

    /// "Arrumar", nos Detalhes: uma conversa nova na mesma pasta, em Planejar, com o que a medição
    /// achou e onde ficou a cópia de antes. Ela mostra o plano e só mexe com o seu sim.
    pub fn abrir_arrumacao_da_memoria(&mut self, chat_id: &str, pasta: &Path, copia: &Path, saude: &Saude, cx: &mut Context<Self>) -> Result<String, String> {
        let chat = self.chat_mut(chat_id).map(Chat::copia_sem_itens).ok_or("a conversa não existe mais")?;
        let id = self.novo_chat(Some(&chat.cwd), "memoria", cx)?;
        if let Some(c) = self.chat_mut(&id) {
            c.titulo = crate::tr!("Arrumar a memória").to_string();
            c.titulo_desfeito = true;
            (c.agente, c.modelo, c.esforco, c.economia) = (chat.agente, chat.modelo.clone(), chat.esforco.clone(), chat.economia);
            (c.conta, c.conta_codex) = (chat.conta.clone(), chat.conta_codex.clone());
        }
        self.mudar_chat(&id, |c| c.permissao = Some("plan".into()), cx);
        let entrada = Entrada {
            de: Some("Vitral".into()),
            texto: regras::PEDIDO_DE_ARRUMAR.into(),
            extra: regras::pedido_de_arrumar(pasta, copia, saude),
            ..Entrada::default()
        };
        self.entregar_entrada(&id, entrada, cx);
        Ok(id)
    }
}
