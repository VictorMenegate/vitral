//! Processos que o Vitral abre. Os que ele precisa conseguir parar por inteiro (o claude) saem de
//! [`comando`] e rodam com [`abrir`], que devolve o processo e o
//! [`Escopo`] dele: parar o escopo derruba também o que ele abriu, até os shells que o claude separa
//! (servidores, testes, cargo), e tudo morre se o Vitral morrer.
//!
//! - No Linux (`unix.rs`), um escopo do systemd do usuário; sem systemd, um grupo de processos.
//! - No Windows (`windows.rs`), um Job Object: encerrá-lo derruba a árvore inteira, e ele se encerra
//!   sozinho quando o último handle fecha (o Vitral morrer fecha todos).
//!
//! Os outros (git, gio, gsettings, notify-send) saem de [`novo_comando`]: no Windows, um
//! `Command::new` direto abriria uma janela de console a cada git. O teste `todo_processo_sai_daqui`
//! barra o `Command::new` fora desta pasta.

use std::{
    ffi::OsStr,
    ops::{Deref, DerefMut},
    process::Command,
};
#[cfg(test)]
use std::{
    process::{Child, ExitStatus},
    time::{Duration, Instant},
};

mod entrada;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as plataforma;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as plataforma;

pub use entrada::EntradaDeFundo;

/// Encerra sem pressa um processo que já deu o que se queria dele: espera ele sair sozinho (até
/// `prazo`; a entrada fechada é o que faz o `claude -p` sair), depois pede (SIGTERM, 5 s) e só então
/// derruba (SIGKILL). Derrubar de cara podia pegar o Claude Code no meio da renovação do login: o
/// servidor já tinha trocado o refresh token e o novo não chegava ao arquivo, e a conta amanhecia
/// sem login (dono, 11/12/2026: "tem como não ter que todo dia entrar na conta de novo?").
pub fn encerrar_com_calma(filho: &mut std::process::Child, escopo: &Escopo, prazo: std::time::Duration) {
    let saiu = |filho: &mut std::process::Child, prazo: std::time::Duration| {
        let comeco = std::time::Instant::now();
        loop {
            if !matches!(filho.try_wait(), Ok(None)) {
                return true;
            }
            if comeco.elapsed() >= prazo {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    if saiu(filho, prazo) {
        return;
    }
    escopo.parar();
    if saiu(filho, std::time::Duration::from_secs(5)) {
        return;
    }
    escopo.matar();
    let _ = filho.wait();
}
pub use plataforma::{Escopo, abrir, codigo_de_saida, colher, comando, comando_leve, encerrar_todos, limpar_sobras, soltar_na_queda};

/// Como [`comando`], para o processo de um agente num turno (o claude, o codex, os ACP). Numa queda
/// do Vitral ([`soltar_na_queda`]) só ele sai, e o que ele abriu continua: o navegador de um
/// atendimento ao vivo, um servidor (relato do PC do João, 11/12/2026: o Chrome de um atendimento
/// com a Amazon fechava junto com o Vitral). No Linux, o escopo dele leva "agente" no nome, não fica
/// preso à unidade do Vitral (`BindsTo`), e a abertura depois de uma queda não o derruba
/// (`limpar_sobras`).
pub fn comando_de_agente(programa: impl AsRef<OsStr>, tipo: &str) -> Comando {
    plataforma::comando_de_agente(programa, &format!("{PREFIXO_DE_AGENTE}{tipo}"))
}

/// O começo do tipo do escopo de um agente (`vitral-<pid>-agenteclaude-<n>.scope`).
const PREFIXO_DE_AGENTE: &str = "agente";

/// A queda já soltou os agentes (`soltar_na_queda`): daqui em diante, nada derruba o que eles
/// abriram. No Linux o pânico desmonta o app, e o `Drop` de cada processo parava o escopo do agente
/// inteiro antes de o Vitral sair (visto no ensaio de 11/12/2026, com um pânico de verdade).
static SOLTOS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn soltos() -> bool {
    SOLTOS.load(std::sync::atomic::Ordering::SeqCst)
}

fn marcar_soltos() {
    SOLTOS.store(true, std::sync::atomic::Ordering::SeqCst);
}
#[cfg(unix)]
pub use unix::passar_canos;

/// Um processo pronto para [`abrir`]: argumentos, pasta, ambiente e pipes vão no `Command` de
/// dentro (pelo `DerefMut`), como num `Command` comum. Só o `abrir` põe para rodar.
pub struct Comando {
    comando: Command,
    /// O processo de um agente (`comando_de_agente`): numa queda, só ele sai.
    agente: bool,
    /// O escopo do systemd onde ele vai rodar (None: o grupo de processos próprio).
    #[cfg(unix)]
    unidade: Option<String>,
}

impl Deref for Comando {
    type Target = Command;

    fn deref(&self) -> &Command {
        &self.comando
    }
}

impl DerefMut for Comando {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.comando
    }
}

/// O `Command` de todo processo do Vitral.
#[cfg(unix)]
pub fn novo_comando(programa: impl AsRef<OsStr>) -> Command {
    Command::new(programa)
}

/// O `Command` de todo processo do Vitral, sem janela de console (`CREATE_NO_WINDOW`): o Vitral não
/// tem console, e cada git, claude ou bash abriria uma janela preta piscando. A marca da reabertura
/// (`instancia::REABRINDO`) e o caminho do lançador que abriu este Vitral (`VITRAL_LANCADOR`) não
/// passam adiante: um Vitral de desenvolvimento aberto no terminal de um chat não é o instalado.
#[cfg(windows)]
pub fn novo_comando(programa: impl AsRef<OsStr>) -> Command {
    use std::os::windows::process::CommandExt as _;
    let mut comando = Command::new(programa);
    comando
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
        .env_remove(crate::instancia::REABRINDO)
        .env_remove("VITRAL_LANCADOR");
    comando
}

/// Espera o processo terminar até o prazo; estourado, para tudo e dá 2 s antes de matar. No fim
/// derruba o que ficou rodando em segundo plano e colhe. None quando estourou o prazo. Só os testes
/// do `parar` esperam assim.
#[cfg(test)]
pub fn esperar(filho: &mut Child, escopo: &Escopo, prazo: Duration) -> Option<ExitStatus> {
    let limite = Instant::now() + prazo;
    let mut estourou = false;
    while !escopo.terminou() {
        if Instant::now() > limite {
            estourou = true;
            escopo.parar();
            let folga = Instant::now() + Duration::from_secs(2);
            while !escopo.terminou() && Instant::now() < folga {
                std::thread::sleep(Duration::from_millis(100));
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    escopo.matar();
    let status = filho.wait().ok();
    if estourou { None } else { status }
}

#[cfg(test)]
mod testes {
    use std::path::Path;

    /// Todo processo sai de `novo_comando` (ou de `comando`). O `Command` da lista com busca do kit
    /// (`gpui_kit::component::command`) não é processo: vale no arquivo que importa ele e não usa o
    /// `std::process`.
    #[test]
    fn todo_processo_sai_daqui() {
        let raiz = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
        let mut erros = Vec::new();
        for caminho in crate::tema::testes::arquivos_rs(raiz) {
            let relativo = caminho.strip_prefix(raiz).unwrap();
            if relativo.starts_with("processos") {
                continue;
            }
            let texto = std::fs::read_to_string(&caminho).unwrap();
            let paleta_do_kit = texto.contains("command::{") && !texto.contains("process::");
            for (numero, linha) in texto.lines().enumerate() {
                if linha.contains("Command::new") && !paleta_do_kit {
                    erros.push(format!("{}:{}: {}", relativo.display(), numero + 1, linha.trim()));
                }
            }
        }
        assert!(erros.is_empty(), "processo aberto fora de processos::novo_comando:\n{}", erros.join("\n"));
    }

    /// O que sai sozinho ao fechar a entrada sai inteiro, sem sinal nenhum: aqui ele grava um
    /// arquivo depois de a entrada fechar, como o Claude Code grava o token renovado.
    #[cfg(unix)]
    #[test]
    fn encerrar_com_calma_deixa_terminar_o_que_ja_ia_sair() {
        use std::io::Write as _;
        let pasta = std::env::temp_dir().join(format!("vitral-calma-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("gravado");
        let mut comando = super::comando("sh", "teste");
        comando.arg("-c").arg(format!("cat >/dev/null; sleep 0.4; echo ok > {}", arquivo.display())).stdin(std::process::Stdio::piped());
        let (mut filho, escopo) = super::abrir(comando).unwrap();
        let mut entrada = filho.stdin.take().unwrap();
        let _ = writeln!(entrada, "oi");
        drop(entrada);
        super::encerrar_com_calma(&mut filho, &escopo, std::time::Duration::from_secs(5));
        assert_eq!(std::fs::read_to_string(&arquivo).unwrap().trim(), "ok");
        // O que não sai no prazo é derrubado.
        let mut comando = super::comando("sh", "teste");
        comando.arg("-c").arg("sleep 30");
        let (mut filho, escopo) = super::abrir(comando).unwrap();
        let comeco = std::time::Instant::now();
        super::encerrar_com_calma(&mut filho, &escopo, std::time::Duration::from_millis(200));
        assert!(comeco.elapsed() < std::time::Duration::from_secs(6), "{:?}", comeco.elapsed());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
