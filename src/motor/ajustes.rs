//! O que as Configurações pedem ao motor além de gravar uma opção: mandar a notificação de teste e
//! dizer que o Vitral continua com a janela fechada.

use super::*;

/// O título e o corpo da notificação de teste.
pub const TITULO_DO_TESTE: &str = "Vitral";
pub const CORPO_DO_TESTE: &str = "Se você está vendo isto, as notificações do sistema funcionam.";

/// Os argumentos do `notify-send` da notificação de teste: os mesmos da de verdade (o nome, o
/// ícone e a entrada do Vitral), sem a ação nem a espera pelo clique, e sem urgência.
#[cfg_attr(windows, allow(dead_code))]
pub fn argumentos_do_teste() -> Vec<String> {
    ["-a", "Vitral", "-i", "vitral", "-h", "string:desktop-entry:vitral", TITULO_DO_TESTE, CORPO_DO_TESTE].map(String::from).to_vec()
}

/// O botão do aviso de que o Vitral continua, e a marca dele no Windows (a dos outros avisos é o id
/// do chat).
pub const ENCERRAR: &str = "encerrar";
#[cfg_attr(not(windows), allow(dead_code))]
pub const MARCA_SEM_JANELA: &str = "vitral-sem-janela";

/// Os argumentos do `notify-send` do aviso de que o Vitral continua: o clique abre a janela, o botão
/// encerra.
#[cfg_attr(windows, allow(dead_code))]
fn argumentos_de_que_continua(titulo: &str, corpo: &str, abrir: &str, encerrar: &str) -> Vec<String> {
    ["-a", "Vitral", "-i", "vitral", "-h", "string:desktop-entry:vitral", "-A"]
        .into_iter()
        .map(String::from)
        .chain([format!("default={abrir}"), "-A".into(), format!("{ENCERRAR}={encerrar}"), titulo.into(), corpo.into()])
        .collect()
}

impl Motor {
    /// A janela fechou e o Vitral continua (`crate::sem_janela`): nada mais está à vista. Na
    /// primeira vez em cada abertura do app, um aviso do sistema diz que ele não encerrou.
    pub fn janela_fechou(&mut self) {
        self.sem_a_janela();
        self.usuario_saiu();
        if !std::mem::replace(&mut self.avisou_que_continua, true) {
            self.avisar_que_continua();
        }
    }

    /// Ninguém está olhando: as conversas que terminam ou pedem algo avisam pelo sistema.
    pub fn sem_a_janela(&mut self) {
        self.janela_ativa = false;
        self.visiveis.clear();
    }

    fn avisar_que_continua(&self) {
        let titulo = tr!("O Vitral continua aberto");
        let corpo = if self.config.celular && self.config.celular_sem_janela {
            tr!("O celular segue achando este computador.")
        } else {
            tr!("As conversas seguem trabalhando.")
        };
        #[cfg(windows)]
        {
            let aviso = gpui_kit::SystemNotification {
                tag: MARCA_SEM_JANELA.into(),
                title: titulo,
                body: corpo,
                actions: vec![gpui_kit::SystemNotificationAction { id: ENCERRAR.into(), label: tr!("Encerrar") }],
            };
            let _ = self.sinais.try_send(Sinal::Aviso(aviso));
        }
        #[cfg(not(windows))]
        {
            let (sinais, abrir, encerrar) = (self.sinais.clone(), tr!("Abrir"), tr!("Encerrar"));
            std::thread::spawn(move || {
                let saida = crate::processos::novo_comando("notify-send")
                    .args(argumentos_de_que_continua(&titulo, &corpo, &abrir, &encerrar))
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .output();
                // Sem clique, ele sai calado quando o aviso some.
                let clicou = saida.map(|s| String::from_utf8_lossy(&s.stdout).trim().to_string()).unwrap_or_default();
                if !clicou.is_empty() {
                    let _ = sinais.send_blocking(Sinal::SemJanela(clicou == ENCERRAR));
                }
            });
        }
    }

    /// Manda agora uma notificação do sistema, com a janela na frente ou não, para conferir que
    /// elas chegam. O erro é o que mostrar na linha das Configurações.
    pub fn testar_notificacao(&self) -> Result<(), String> {
        #[cfg(windows)]
        {
            let aviso = gpui_kit::SystemNotification {
                tag: "vitral-teste".into(),
                title: TITULO_DO_TESTE.into(),
                body: CORPO_DO_TESTE.into(),
                actions: Vec::new(),
            };
            self.sinais.try_send(Sinal::Aviso(aviso)).map_err(|_| "Não consegui mandar a notificação".to_string())
        }
        #[cfg(not(windows))]
        {
            crate::processos::novo_comando("notify-send")
                .args(argumentos_do_teste())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map(|mut filho| {
                    // Sem a ação, ele sai logo: a thread só recolhe o processo.
                    std::thread::spawn(move || {
                        let _ = filho.wait();
                    });
                })
                .map_err(|erro| match erro.kind() {
                    std::io::ErrorKind::NotFound => "Não achei o notify-send neste computador (pacote libnotify)".to_string(),
                    _ => format!("Não consegui mandar a notificação: {erro}"),
                })
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_notificacao_de_teste_sai_como_as_do_vitral_sem_esperar_clique() {
        let args = argumentos_do_teste();
        // O nome, o ícone e a entrada do app, como nas de verdade: é o que o sistema usa para
        // decidir se mostra (as notificações do Vitral desligadas calam o teste também).
        let de_verdade = argumentos_do_aviso("t", "c", None, false, None);
        for par in [["-a", "Vitral"], ["-i", "vitral"], ["-h", "string:desktop-entry:vitral"]] {
            assert!(args.windows(2).any(|w| w == par), "{par:?}");
            assert!(de_verdade.windows(2).any(|w| w == par), "{par:?}");
        }
        // Sem ação e sem `-p`, o notify-send não fica esperando; sem urgência, some sozinha.
        assert!(!args.iter().any(|a| a == "-A" || a == "-p" || a == "-u"));
        assert_eq!(&args[args.len() - 2..], ["Vitral", "Se você está vendo isto, as notificações do sistema funcionam."]);
    }

    #[test]
    fn o_aviso_de_que_continua_abre_no_clique_e_encerra_no_botao() {
        let args = argumentos_de_que_continua("O Vitral continua aberto", "O celular segue.", "Abrir", "Encerrar");
        let acoes: Vec<_> = args.windows(2).filter(|w| w[0] == "-A").map(|w| w[1].as_str()).collect();
        assert_eq!(acoes, ["default=Abrir", "encerrar=Encerrar"]);
        assert_eq!(&args[args.len() - 2..], ["O Vitral continua aberto", "O celular segue."]);
    }
}
